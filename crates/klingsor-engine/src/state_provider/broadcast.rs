use core::fmt;
use std::sync::Arc;

use klingsor_domain::{
    BlockEpoch, BlockSpec, GpstDuration, GpstTime, RfChannelSpec, SatelliteId, SignalBlockState,
    SignalSpec, ATTOSECONDS_PER_SECOND,
};
use klingsor_nav::{
    elevation_radians, ephemeris_schedule, select_ephemeris, solve_light_time,
    BroadcastNavigationData, EarthOrientation, EarthOrientationSpec, Ecef, LightTimeError,
    Position, SelectedEphemeris, Velocity,
};
use klingsor_waveform::{lookup_nominal_parameters, NominalSignalParameters};

use super::{validate_output_lengths, BroadcastEphemerisProviderSpec, SignalBlockStateProvider};
use crate::runtime::EngineError;
use crate::topology::ProviderTopology;

/// Upper bound of the light time and clock offset between reception and SV transmission time.
const MAX_TRANSMISSION_LEAD: GpstDuration = GpstDuration::from_seconds(1);

/// Condition of a broadcast-ephemeris run that does not stop it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BroadcastEphemerisWarning {
    /// The selected record reports an unhealthy satellite from SV transmission time `from`.
    UnhealthySatellite {
        satellite: SatelliteId,
        sv_health: u8,
        from: GpstTime,
    },
    /// The selected record has no group delay from SV transmission time `from`; it is taken as zero.
    GroupDelayUnavailable {
        satellite: SatelliteId,
        from: GpstTime,
    },
    /// The satellite is below the horizon at reception time `at`, where its amplitude is zero.
    ///
    /// Only the first and the last block of the run are checked.
    BelowHorizon {
        satellite: SatelliteId,
        at: GpstTime,
    },
}

impl fmt::Display for BroadcastEphemerisWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::UnhealthySatellite {
            satellite,
            from: time,
            ..
        }
        | Self::GroupDelayUnavailable {
            satellite,
            from: time,
        }
        | Self::BelowHorizon {
            satellite,
            at: time,
        }) = self;
        write!(
            f,
            "{:?} PRN {}: ",
            satellite.constellation, satellite.number
        )?;
        match self {
            Self::UnhealthySatellite { sv_health, .. } => {
                write!(f, "broadcast SV health is {sv_health}")?;
            }
            Self::GroupDelayUnavailable { .. } => {
                f.write_str("broadcast group delay is unavailable and taken as zero")?;
            }
            Self::BelowHorizon { .. } => f.write_str("below the horizon, amplitude is zero")?,
        }
        match time.to_week_tow() {
            Some((week, tow)) => write!(f, " (week {week}, tow {:.3} s)", tow.as_seconds_f64()),
            None => Ok(()),
        }
    }
}

/// Signal state generated from broadcast ephemerides for a fixed receiver.
///
/// Assumes no receiver clock error, atmospheric delay, or multipath. The state
/// of a block does not depend on which blocks were filled before it.
///
/// Every signal of the topology gets the amplitude `1 / signal count` while its
/// satellite is above the horizon at the block start and `0` otherwise, so the
/// composite stays within the output full scale.
#[derive(Debug, Clone)]
pub struct BroadcastEphemerisSignalBlockStateProvider {
    model: Model,
    signals: Vec<SignalState>,
    amplitude: f32,
    warnings: Vec<BroadcastEphemerisWarning>,
}

#[derive(Debug, Clone)]
struct SignalState {
    spec: SignalSpec,
    parameters: NominalSignalParameters,
    /// Block end evaluated last, which is the start of the following block.
    block_end: Option<(u64, SelectedEphemeris, Observation)>,
}

impl BroadcastEphemerisSignalBlockStateProvider {
    /// Constructs a broadcast-ephemeris provider for a run of `run_block_count` blocks.
    ///
    /// Fails unless every signal has an eligible broadcast record throughout the run.
    pub fn new(
        topology: &ProviderTopology,
        spec: &BroadcastEphemerisProviderSpec,
        start_time: GpstTime,
        block_spec: BlockSpec,
        rf_channel: RfChannelSpec,
        earth_orientation: EarthOrientationSpec,
        run_block_count: u64,
    ) -> Result<Self, EngineError> {
        let receiver = spec.receiver;
        let model = Model {
            navigation_data: Arc::clone(&spec.navigation_data),
            receiver: Position::from_meters([
                receiver.ecef_x_m(),
                receiver.ecef_y_m(),
                receiver.ecef_z_m(),
            ]),
            earth_orientation: EarthOrientation::new(earth_orientation, start_time),
            start_time,
            block_spec,
            rf_channel,
        };
        let last_block = block_epoch(block_spec, run_block_count.saturating_sub(1))?;

        let mut signals = Vec::with_capacity(topology.len());
        let mut warnings = Vec::new();
        for signal in &topology.signals {
            let spec = signal.spec;
            let parameters = lookup_nominal_parameters(&spec)
                .map_err(|source| EngineError::WaveformSynthesis { source })?;
            model.check_run(spec, last_block.first_sample_index(), &mut warnings)?;
            signals.push(SignalState {
                spec,
                parameters,
                block_end: None,
            });
        }

        Ok(Self {
            model,
            amplitude: 1.0 / signals.len() as f32,
            signals,
            warnings,
        })
    }

    /// Conditions found at construction for the whole run, each reported once per signal.
    #[must_use]
    pub fn warnings(&self) -> &[BroadcastEphemerisWarning] {
        &self.warnings
    }
}

impl SignalBlockStateProvider for BroadcastEphemerisSignalBlockStateProvider {
    fn fill_block_states(
        &mut self,
        epoch: BlockEpoch,
        states: &mut [SignalBlockState],
        tx_times: &mut [Option<GpstTime>],
    ) -> Result<(), EngineError> {
        validate_output_lengths(self.signals.len(), states, tx_times)?;

        let model = &self.model;
        let start_sample = epoch.first_sample_index();
        let end_sample = block_epoch(model.block_spec, epoch.block_index().saturating_add(1))?
            .first_sample_index();
        let sample_rate_hz = model.block_spec.sample_rate_hz().get();
        let block_seconds = model.block_spec.block_samples() as f64 / sample_rate_hz as f64;

        for ((signal, state), tx_time) in self.signals.iter_mut().zip(states).zip(tx_times) {
            let carrier_hz = signal.parameters.carrier_hz;
            let (ephemeris, start) =
                model.observe_selected(signal.spec, start_sample, signal.block_end.as_ref())?;
            // The same record at both ends keeps an ephemeris switch out of the Doppler.
            let end = model.observe(signal.spec, &ephemeris, end_sample)?;

            let if_cycles = nominal_if_cycles(
                carrier_hz - model.rf_channel.lo_frequency_hz(),
                start_sample,
                sample_rate_hz,
            );
            let delay_cycles = (carrier_hz * start.carrier_delay_seconds).fract();
            *state = SignalBlockState {
                doppler_hz: -carrier_hz * (end.carrier_delay_seconds - start.carrier_delay_seconds)
                    / block_seconds,
                code_phase_chips: code_phase_chips(start.sv_transmission_time, &signal.parameters),
                carrier_phase_cycles: (if_cycles - delay_cycles).rem_euclid(1.0),
                amplitude: if start.above_horizon {
                    self.amplitude
                } else {
                    0.0
                },
            };
            *tx_time = Some(start.sv_transmission_time);
            signal.block_end = Some((end_sample, ephemeris, end));
        }

        Ok(())
    }
}

/// One satellite signal as received at one time, computed from one ephemeris.
#[derive(Debug, Clone, Copy)]
struct Observation {
    /// Geometric light time minus satellite clock bias, without group delay.
    carrier_delay_seconds: f64,
    /// SV transmission time of the code, including group delay.
    sv_transmission_time: GpstTime,
    above_horizon: bool,
}

/// Run-level inputs that determine every observation.
#[derive(Debug, Clone)]
struct Model {
    navigation_data: Arc<BroadcastNavigationData>,
    receiver: Position<Ecef>,
    earth_orientation: EarthOrientation,
    start_time: GpstTime,
    block_spec: BlockSpec,
    rf_channel: RfChannelSpec,
}

impl Model {
    fn reception_time(&self, sample: u64) -> GpstTime {
        // Cannot overflow: selection rejects a start time without a GPS week.
        self.start_time + self.block_spec.sample_rate_hz().duration_of_samples(sample)
    }

    /// Checks record coverage from sample 0 to `last_sample` and collects warnings.
    fn check_run(
        &self,
        signal: SignalSpec,
        last_sample: u64,
        warnings: &mut Vec<BroadcastEphemerisWarning>,
    ) -> Result<(), EngineError> {
        let satellite = signal.satellite;
        let (_, first) = self.observe_selected(signal, 0, None)?;
        let (_, last) = self.observe_selected(signal, last_sample, None)?;
        let schedule = ephemeris_schedule(
            &self.navigation_data,
            signal,
            first.sv_transmission_time,
            last.sv_transmission_time,
        )
        .map_err(|source| EngineError::EphemerisSelection { source })?;

        let mut previous: Option<&SelectedEphemeris> = None;
        for (from, selected) in &schedule {
            let sv_health = selected.sv_health();
            if sv_health != 0 && previous.is_none_or(|p| p.sv_health() != sv_health) {
                warnings.push(BroadcastEphemerisWarning::UnhealthySatellite {
                    satellite,
                    sv_health,
                    from: *from,
                });
            }
            if selected.group_delay_seconds().is_none()
                && previous.is_none_or(|p| p.group_delay_seconds().is_some())
            {
                warnings.push(BroadcastEphemerisWarning::GroupDelayUnavailable {
                    satellite,
                    from: *from,
                });
            }
            previous = Some(selected);
        }
        if let Some((_, sample)) = [(first, 0), (last, last_sample)]
            .into_iter()
            .find(|(observation, _)| !observation.above_horizon)
        {
            warnings.push(BroadcastEphemerisWarning::BelowHorizon {
                satellite,
                at: self.reception_time(sample),
            });
        }
        Ok(())
    }

    /// Selects the ephemeris that applies at `sample` and observes the signal with it.
    ///
    /// `known` only saves the evaluation it holds and does not affect the result.
    fn observe_selected(
        &self,
        signal: SignalSpec,
        sample: u64,
        known: Option<&(u64, SelectedEphemeris, Observation)>,
    ) -> Result<(SelectedEphemeris, Observation), EngineError> {
        let select = |time| {
            select_ephemeris(&self.navigation_data, signal, time)
                .map_err(|source| EngineError::EphemerisSelection { source })
        };
        let observe = |ephemeris: &SelectedEphemeris| match known {
            Some((known_sample, known_ephemeris, observation))
                if *known_sample == sample && known_ephemeris == ephemeris =>
            {
                Ok(*observation)
            }
            _ => self.observe(signal, ephemeris, sample),
        };

        // The SV transmission time decides the selection but needs an ephemeris
        // itself. Shortly after the last record expires at the reception time,
        // that record can still apply at the transmission time.
        let reception_time = self.reception_time(sample);
        let initial = select(reception_time).or_else(|error| {
            reception_time
                .checked_sub(MAX_TRANSMISSION_LEAD)
                .and_then(|time| select(time).ok())
                .ok_or(error)
        })?;
        let observation = observe(&initial)?;
        let selected = select(observation.sv_transmission_time)?;
        if selected == initial {
            return Ok((initial, observation));
        }
        let observation = observe(&selected)?;
        Ok((selected, observation))
    }

    fn observe(
        &self,
        signal: SignalSpec,
        ephemeris: &SelectedEphemeris,
        sample: u64,
    ) -> Result<Observation, EngineError> {
        let light_time_error = |source| EngineError::LightTime {
            spec: signal,
            source,
        };
        let reception_time = self.reception_time(sample);
        let (receiver_position, receiver_velocity) = self.earth_orientation.ecef_to_inertial(
            reception_time,
            self.receiver,
            Velocity::from_meters_per_second([0.0; 3]),
        );
        let solution = solve_light_time(
            reception_time,
            receiver_position,
            receiver_velocity,
            |time| {
                ephemeris.evaluate(time).map(|satellite| {
                    self.earth_orientation.ecef_to_inertial(
                        time,
                        satellite.position(),
                        satellite.velocity(),
                    )
                })
            },
        )
        .map_err(light_time_error)?;
        let satellite = ephemeris
            .evaluate(solution.transmission_time())
            .map_err(LightTimeError::TransmitterState)
            .map_err(light_time_error)?;

        let clock_bias_seconds = satellite.clock_bias_seconds();
        // A missing group delay is reported as a warning at construction.
        let group_delay_seconds = ephemeris.group_delay_seconds().unwrap_or(0.0);
        let sv_transmission_time =
            GpstDuration::try_from_seconds_f64(clock_bias_seconds - group_delay_seconds)
                .ok()
                .and_then(|offset| solution.transmission_time().checked_add(offset))
                .ok_or(LightTimeError::TransmissionTimeOutOfRange)
                .map_err(light_time_error)?;

        Ok(Observation {
            carrier_delay_seconds: solution.light_time_seconds() - clock_bias_seconds,
            sv_transmission_time,
            // Earth rotation during the light time changes the elevation by less than 1e-5 rad.
            above_horizon: elevation_radians(self.receiver, satellite.position()) >= 0.0,
        })
    }
}

fn block_epoch(block_spec: BlockSpec, block_index: u64) -> Result<BlockEpoch, EngineError> {
    BlockEpoch::for_block(block_spec, block_index)
        .map_err(|source| EngineError::BlockEpoch { source })
}

/// Returns `if_hz * sample / sample_rate_hz` modulo whole cycles.
///
/// Whole hertz are reduced in integer arithmetic, so precision does not degrade
/// with the sample index.
fn nominal_if_cycles(if_hz: f64, sample: u64, sample_rate_hz: u64) -> f64 {
    let whole_hz = if_hz.trunc();
    let sample_rate = u128::from(sample_rate_hz);
    let whole_hz_residue = (whole_hz as i128)
        .rem_euclid(i128::from(sample_rate_hz))
        .unsigned_abs();
    let whole_hz_phase = whole_hz_residue * (u128::from(sample) % sample_rate) % sample_rate;

    whole_hz_phase as f64 / sample_rate_hz as f64
        + (if_hz - whole_hz) * (sample as f64 / sample_rate_hz as f64)
}

/// Code phase in `[0, code length)` at `sv_transmission_time`.
///
/// Code periods are aligned with the GPS week.
fn code_phase_chips(sv_transmission_time: GpstTime, parameters: &NominalSignalParameters) -> f64 {
    let length = parameters.code_length_chips as i128;
    let rate = parameters.code_rate_chips_per_second as i128;
    let period_attoseconds = length * ATTOSECONDS_PER_SECOND / rate;
    let elapsed_attoseconds = sv_transmission_time
        .attoseconds_since_epoch()
        .rem_euclid(period_attoseconds);

    elapsed_attoseconds as f64 / period_attoseconds as f64 * length as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{test_ephemeris, ReceiverSpec, RuntimeSignalEntry, RuntimeSignalId};
    use klingsor_domain::{Constellation, SampleRateHz, SignalCode};
    use klingsor_nav::{EphemerisSelectionError, LnavEphemeris};

    const L1_HZ: f64 = 1_575_420_000.0;
    const LO_HZ: f64 = 1_575_410_000.25;
    const SAMPLE_RATE_HZ: u64 = 4_092_000;
    const SPEED_OF_LIGHT_M_PER_S: f64 = 299_792_458.0;
    /// Allows for `f64` rounding of the satellite longitude, which moves the range
    /// by up to some 0.2 um, or 1e-6 cycles.
    const PHASE_TOLERANCE_CYCLES: f64 = 1e-5;

    fn seconds(value: i64) -> GpstDuration {
        GpstDuration::from_seconds(value)
    }

    /// Follows the orbit and clock of `eph` with `toe` and `toc` later by `offset_s`
    /// (exact only for unchanged harmonic corrections, inclination, and week).
    fn next_record(eph: LnavEphemeris, offset_s: i64) -> LnavEphemeris {
        const GM: f64 = 3.986_005e14;
        let offset = offset_s as f64;
        LnavEphemeris {
            iode: eph.iode + 1,
            iodc: eph.iodc + 1,
            toe: eph.toe + seconds(offset_s),
            toc: eph.toc + seconds(offset_s),
            ttr: None,
            m0: eph.m0 + ((GM / eph.a.powi(3)).sqrt() + eph.deln) * offset,
            i0: eph.i0 + eph.idot * offset,
            omg0: eph.omg0 + eph.omgd * offset,
            f0: eph.f0 + eph.f1 * offset,
            ..eph
        }
    }

    /// Point on a sphere of the equatorial radius, `east_deg` of longitude east of
    /// the point below the satellite of `eph` at its `toe`.
    fn receiver(eph: &LnavEphemeris, east_deg: f64) -> ReceiverSpec {
        let (data, _) = BroadcastNavigationData::from_lnav([*eph]).unwrap();
        let signal = SignalSpec::new(eph.sat, SignalCode::L1CA);
        let state = select_ephemeris(&data, signal, eph.toe)
            .unwrap()
            .evaluate(eph.toe)
            .unwrap();
        let [x, y, z] = state.position().meters();
        let scale = 6_378_137.0 / (x * x + y * y + z * z).sqrt();
        let (sin, cos) = east_deg.to_radians().sin_cos();
        ReceiverSpec::from_ecef_meters(
            (x * cos - y * sin) * scale,
            (x * sin + y * cos) * scale,
            z * scale,
        )
        .unwrap()
    }

    #[derive(Clone)]
    struct Setup {
        records: Vec<LnavEphemeris>,
        satellites: Vec<SatelliteId>,
        receiver: ReceiverSpec,
        start_time: GpstTime,
        block_samples: usize,
        run_block_count: u64,
    }

    impl Setup {
        /// Ten 1 ms blocks from the `toe` of `eph`.
        fn new(eph: LnavEphemeris) -> Self {
            Self {
                records: vec![eph],
                satellites: vec![eph.sat],
                receiver: receiver(&eph, 40.0),
                start_time: eph.toe,
                block_samples: 4_092,
                run_block_count: 10,
            }
        }

        fn block_spec(&self) -> BlockSpec {
            BlockSpec::new(
                SampleRateHz::new(SAMPLE_RATE_HZ).unwrap(),
                self.block_samples,
            )
            .unwrap()
        }

        fn block_seconds(&self) -> f64 {
            self.block_samples as f64 / SAMPLE_RATE_HZ as f64
        }

        fn provider(&self) -> Result<BroadcastEphemerisSignalBlockStateProvider, EngineError> {
            let signals: Vec<_> = (1..)
                .zip(&self.satellites)
                .map(|(id, satellite)| {
                    RuntimeSignalEntry::new(
                        RuntimeSignalId::new(id),
                        SignalSpec::new(*satellite, SignalCode::L1CA),
                    )
                })
                .collect();
            let (data, _) = BroadcastNavigationData::from_lnav(self.records.clone()).unwrap();
            BroadcastEphemerisSignalBlockStateProvider::new(
                &ProviderTopology::from_runtime_signals(&signals).unwrap(),
                &BroadcastEphemerisProviderSpec::new(self.receiver, Arc::new(data)),
                self.start_time,
                self.block_spec(),
                RfChannelSpec::new(LO_HZ).unwrap(),
                EarthOrientationSpec::RotationOnly,
                self.run_block_count,
            )
        }

        fn fill(
            &self,
            provider: &mut BroadcastEphemerisSignalBlockStateProvider,
            block_index: u64,
        ) -> (Vec<SignalBlockState>, Vec<GpstTime>) {
            let count = self.satellites.len();
            let mut states = vec![SignalBlockState::default(); count];
            let mut tx_times = vec![None; count];
            let epoch = BlockEpoch::for_block(self.block_spec(), block_index).unwrap();
            provider
                .fill_block_states(epoch, &mut states, &mut tx_times)
                .unwrap();
            (states, tx_times.into_iter().map(Option::unwrap).collect())
        }

        /// States of the first signal in the given block order.
        fn run(
            &self,
            blocks: impl IntoIterator<Item = u64>,
        ) -> Vec<(u64, SignalBlockState, GpstTime)> {
            let mut provider = self.provider().unwrap();
            blocks
                .into_iter()
                .map(|index| {
                    let (states, tx_times) = self.fill(&mut provider, index);
                    (index, states[0], tx_times[0])
                })
                .collect()
        }

        /// Carrier phase of `next` minus that extrapolated to the end of `state`.
        fn carrier_step(&self, state: &SignalBlockState, next: &SignalBlockState) -> f64 {
            let extrapolated = state.carrier_phase_cycles
                + (L1_HZ - LO_HZ + state.doppler_hz) * self.block_seconds();
            wrap(next.carrier_phase_cycles - extrapolated, 1.0)
        }

        /// Code phase of `next` minus that extrapolated to the end of `state`.
        fn code_step(&self, state: &SignalBlockState, next: &SignalBlockState) -> f64 {
            let extrapolated = state.code_phase_chips
                + 1_023_000.0 * (1.0 + state.doppler_hz / L1_HZ) * self.block_seconds();
            wrap(next.code_phase_chips - extrapolated, 1_023.0)
        }
    }

    /// Reduces `value` to `[-period / 2, period / 2)`.
    fn wrap(value: f64, period: f64) -> f64 {
        (value + period / 2.0).rem_euclid(period) - period / 2.0
    }

    #[test]
    fn states_match_an_extended_precision_evaluation() {
        let setup = Setup {
            receiver: ReceiverSpec::from_ecef_meters(3.0e6, -5.0e6, 2.6e6).unwrap(),
            run_block_count: 1_234_568,
            ..Setup::new(test_ephemeris())
        };
        // IS-GPS-200 orbit and clock, light time, and the phase definitions of the
        // navigation data model, evaluated separately with 50 decimal digits.
        let expected = [
            (
                0,
                0.654_002_815_650_961,
                991.084_409_171_343,
                -913.759_301_416,
                -71_031_198_036_000_642,
            ),
            (
                1_234_567,
                0.446_866_370_345_277,
                998.001_574_504_82,
                -1_601.095_853_520,
                1_234_494_975_563_611_441_662,
            ),
        ];

        for ((index, state, tx_time), (_, carrier, code, doppler_hz, since_toe)) in setup
            .run(expected.map(|(index, ..)| index))
            .into_iter()
            .zip(expected)
        {
            let carrier_error = wrap(state.carrier_phase_cycles - carrier, 1.0);
            assert!(
                carrier_error.abs() <= PHASE_TOLERANCE_CYCLES,
                "block {index}: {carrier_error} cycles"
            );
            let code_error = state.code_phase_chips - code;
            assert!(code_error.abs() <= 1e-8, "block {index}: {code_error}");
            let doppler_error = state.doppler_hz - doppler_hz;
            assert!(
                doppler_error.abs() <= 1e-3,
                "block {index}: {doppler_error}"
            );
            let tx_error = (tx_time - setup.start_time).as_attoseconds() - since_toe;
            assert!(tx_error.abs() <= 10_000, "block {index}: {tx_error} as");
            assert_eq!(state.amplitude, 1.0);
        }
    }

    #[test]
    fn phases_are_continuous_within_one_record() {
        for block_samples in [32, 4_092, 81_840] {
            let setup = Setup {
                block_samples,
                run_block_count: 200,
                ..Setup::new(test_ephemeris())
            };
            for pair in setup.run(0..200).windows(2) {
                let carrier_step = setup.carrier_step(&pair[0].1, &pair[1].1);
                let code_step = setup.code_step(&pair[0].1, &pair[1].1);
                assert!(carrier_step.abs() <= 1e-7, "{carrier_step} cycles");
                assert!(code_step.abs() <= 1e-9, "{code_step} chips");
            }
        }
    }

    const CLOCK_STEP_S: f64 = 2e-10;
    const GROUP_DELAY_STEP_S: f64 = 5e-9;

    /// Two records of one orbit whose clocks and group delays differ, with a run
    /// that switches between them halfway.
    fn switching_setup() -> Setup {
        let old = test_ephemeris();
        let following = next_record(old, 7_200);
        let new = LnavEphemeris {
            f0: following.f0 + CLOCK_STEP_S,
            tgd: old.tgd.map(|tgd| tgd + GROUP_DELAY_STEP_S),
            ..following
        };
        Setup {
            records: vec![old, new],
            // Both records are equally distant from the frame starting here.
            start_time: old.toe + seconds(3_600),
            run_block_count: 150,
            ..Setup::new(old)
        }
    }

    #[test]
    fn ephemeris_switch_steps_the_phase_at_one_block_start() {
        let setup = switching_setup();
        let old_only = Setup {
            records: setup.records[..1].to_vec(),
            ..setup.clone()
        };
        let states = setup.run(0..150);
        let old_states = old_only.run(0..150);
        // The light time of some 70 ms delays the switch after the reception frame.
        let switch = old_states
            .iter()
            .position(|(_, _, tx_time)| *tx_time >= setup.start_time)
            .unwrap();
        assert!((65..90).contains(&switch), "{switch}");

        // No block before the switch, including its Doppler, depends on the new record.
        assert_eq!(states[..switch], old_states[..switch]);

        let (_, before, _) = states[switch - 1];
        let (_, after, tx_time) = states[switch];
        // The clock-corrected delay shrinks by the clock step; the group delay enters the code only.
        let carrier_error = setup.carrier_step(&before, &after) - L1_HZ * CLOCK_STEP_S;
        assert!(
            carrier_error.abs() <= PHASE_TOLERANCE_CYCLES,
            "{carrier_error}"
        );
        let code_error =
            setup.code_step(&before, &after) - 1_023_000.0 * (CLOCK_STEP_S - GROUP_DELAY_STEP_S);
        assert!(code_error.abs() <= 1e-8, "{code_error}");
        let tx_step = (tx_time - old_states[switch].2).as_seconds_f64();
        assert!((tx_step - (CLOCK_STEP_S - GROUP_DELAY_STEP_S)).abs() <= 1e-14);

        for (state, old_state) in states[switch..].iter().zip(&old_states[switch..]) {
            assert!((state.1.doppler_hz - old_state.1.doppler_hz).abs() <= 1e-3);
        }
        for pair in states[switch..].windows(2) {
            assert!(setup.carrier_step(&pair[0].1, &pair[1].1).abs() <= 1e-7);
        }
    }

    #[test]
    fn states_do_not_depend_on_the_fill_order() {
        let setup = switching_setup();
        let sequential = setup.run(0..150);
        // 67 is coprime to 150, so every block is visited, each twice in a row.
        let shuffled = setup.run((0..150).flat_map(|i| [i * 67 % 150; 2]));
        let reversed = setup.run((0..150).rev());

        for (index, state, tx_time) in shuffled.into_iter().chain(reversed) {
            assert_eq!((index, state, tx_time), sequential[index as usize]);
        }
    }

    #[test]
    fn doppler_is_range_rate_and_clock_drift_at_the_block_center() {
        let eph = test_ephemeris();
        for east_deg in [-60.0, -5.0, 40.0] {
            let setup = Setup {
                receiver: receiver(&eph, east_deg),
                block_samples: 81_840,
                ..Setup::new(eph)
            };
            let provider = setup.provider().unwrap();
            let model = &provider.model;
            let selected =
                select_ephemeris(&model.navigation_data, provider.signals[0].spec, eph.toe)
                    .unwrap();
            let to_inertial = |time, position, velocity| {
                model
                    .earth_orientation
                    .ecef_to_inertial(time, position, velocity)
            };

            for (index, state, _) in setup.run([0, 9]) {
                let center = eph.toe + GpstDuration::from_milliseconds(20 * index as i64 + 10);
                let at_rest = Velocity::from_meters_per_second([0.0; 3]);
                let (position, velocity) = to_inertial(center, model.receiver, at_rest);
                let solution = solve_light_time(center, position, velocity, |time| {
                    selected
                        .evaluate(time)
                        .map(|state| to_inertial(time, state.position(), state.velocity()))
                })
                .unwrap();
                let clock_drift = selected
                    .evaluate(solution.transmission_time())
                    .unwrap()
                    .clock_drift_seconds_per_second();
                let delay_rate = solution.range_rate_meters_per_second() / SPEED_OF_LIGHT_M_PER_S;
                let expected_hz = -L1_HZ * (delay_rate - clock_drift * (1.0 - delay_rate));

                assert!(
                    (state.doppler_hz - expected_hz).abs() <= 1e-4,
                    "{} != {expected_hz}",
                    state.doppler_hz
                );
            }
        }
    }

    #[test]
    fn states_continue_across_the_week_boundary() {
        const EARTH_ROTATION_RATE_RAD_PER_S: f64 = 7.292_115_146_7e-5;
        const TOE_S: f64 = 273_600.0;
        let mid_week = test_ephemeris();
        let week_start = GpstTime::from_week_seconds(2428, 0.0).unwrap();
        let shift = week_start - mid_week.toe;
        // The same orbit referenced to the start of the following week.
        let at_boundary = LnavEphemeris {
            toe: week_start,
            toc: week_start,
            ttr: None,
            omg0: mid_week.omg0 - EARTH_ROTATION_RATE_RAD_PER_S * TOE_S,
            ..mid_week
        };
        // The boundary passes at the receiver after 10 blocks and at the satellite some 70 later.
        let run = |eph: LnavEphemeris| {
            let setup = Setup {
                start_time: eph.toe - GpstDuration::from_milliseconds(10),
                run_block_count: 100,
                ..Setup::new(eph)
            };
            setup.run(0..100)
        };
        let actual = run(at_boundary);
        assert!(actual[0].2 < week_start && actual[99].2 > week_start);

        for ((_, actual, actual_tx), (_, expected, expected_tx)) in
            actual.into_iter().zip(run(mid_week))
        {
            let carrier_error = actual.carrier_phase_cycles - expected.carrier_phase_cycles;
            assert!(wrap(carrier_error, 1.0).abs() <= PHASE_TOLERANCE_CYCLES);
            let code_error = actual.code_phase_chips - expected.code_phase_chips;
            assert!(wrap(code_error, 1_023.0).abs() <= 1e-8);
            assert!((actual.doppler_hz - expected.doppler_hz).abs() <= 1e-3);
            let tx_error = (actual_tx - expected_tx) - shift;
            assert!(tx_error.as_seconds_f64().abs() <= 1e-14);
        }
    }

    #[test]
    fn missing_and_expiring_records_are_rejected_at_construction() {
        let eph = test_ephemeris();
        let other = SatelliteId::new(Constellation::Gps, 5);
        let missing = Setup {
            satellites: vec![eph.sat, other],
            ..Setup::new(eph)
        };
        assert_eq!(
            missing.provider().unwrap_err(),
            EngineError::EphemerisSelection {
                source: EphemerisSelectionError::NoRecord { sat: other },
            }
        );

        // The last eligible frame starts 2 h after `toe`, and its end is received
        // some 70 ms after the frame.
        let expired = EngineError::EphemerisSelection {
            source: EphemerisSelectionError::NoEligibleRecord {
                sat: eph.sat,
                selection_time: eph.toe + seconds(7_230),
            },
        };
        let expiring = |run_block_count| Setup {
            start_time: eph.toe + seconds(7_230),
            run_block_count,
            ..Setup::new(eph)
        };
        assert_eq!(expiring(50).run(0..50).len(), 50);
        assert_eq!(expiring(200).provider().unwrap_err(), expired);

        // Both ends of the run are covered, but not the time between the two records.
        let gap = Setup {
            records: vec![eph, next_record(eph, 4 * 7_200)],
            start_time: eph.toe + seconds(7_200),
            block_samples: SAMPLE_RATE_HZ as usize,
            run_block_count: 4 * 7_200,
            ..Setup::new(eph)
        };
        assert_eq!(gap.provider().unwrap_err(), expired);
    }

    #[test]
    fn unhealthy_satellite_is_simulated_with_one_warning() {
        let healthy = test_ephemeris();
        let unhealthy = |offset_s| LnavEphemeris {
            svh: 1,
            ..next_record(healthy, offset_s)
        };
        let setup = Setup {
            records: vec![healthy, unhealthy(7_200), unhealthy(14_400)],
            block_samples: SAMPLE_RATE_HZ as usize,
            run_block_count: 14_400,
            ..Setup::new(healthy)
        };
        let provider = setup.provider().unwrap();
        let health_warnings: Vec<_> = provider
            .warnings()
            .iter()
            .filter(|warning| {
                matches!(
                    warning,
                    BroadcastEphemerisWarning::UnhealthySatellite { .. }
                )
            })
            .collect();

        let [warning] = health_warnings[..] else {
            panic!("{health_warnings:?}");
        };
        assert_eq!(
            *warning,
            BroadcastEphemerisWarning::UnhealthySatellite {
                satellite: healthy.sat,
                sv_health: 1,
                from: healthy.toe + seconds(3_600),
            }
        );
        assert_eq!(
            warning.to_string(),
            "Gps PRN 4: broadcast SV health is 1 (week 2427, tow 277200.000 s)"
        );
        assert_eq!(setup.run([3_700])[0].1.amplitude, 1.0);
    }

    #[test]
    fn unavailable_group_delay_is_zero_with_a_warning() {
        let zero = Setup::new(LnavEphemeris {
            sat: SatelliteId::new(Constellation::Qzss, 194),
            fit: None,
            tgd: Some(0.0),
            ..test_ephemeris()
        });
        let mut unavailable = zero.clone();
        unavailable.records[0].tgd = None;

        assert_eq!(unavailable.run(0..10), zero.run(0..10));
        assert_eq!(zero.provider().unwrap().warnings(), []);
        assert!(matches!(
            unavailable.provider().unwrap().warnings(),
            [BroadcastEphemerisWarning::GroupDelayUnavailable { .. }]
        ));
    }

    #[test]
    fn amplitude_shares_full_scale_and_is_zero_below_the_horizon() {
        let eph = test_ephemeris();
        let with_prn = |number, m0| LnavEphemeris {
            sat: SatelliteId::new(Constellation::Gps, number),
            m0,
            ..eph
        };
        let records = vec![
            eph,
            with_prn(5, eph.m0 + core::f64::consts::PI),
            with_prn(6, eph.m0 + 0.1),
        ];
        let setup = Setup {
            satellites: records.iter().map(|record| record.sat).collect(),
            records,
            ..Setup::new(eph)
        };
        let mut provider = setup.provider().unwrap();
        let (states, _) = setup.fill(&mut provider, 0);

        let amplitudes: Vec<_> = states.iter().map(|state| state.amplitude).collect();
        assert_eq!(amplitudes, [1.0 / 3.0, 0.0, 1.0 / 3.0]);
        assert_eq!(
            provider.warnings(),
            [BroadcastEphemerisWarning::BelowHorizon {
                satellite: setup.satellites[1],
                at: eph.toe,
            }]
        );
    }

    #[test]
    fn nominal_if_phase_stays_exact_over_long_runs() {
        // Compared with integer arithmetic in quarter hertz, up to one year.
        for sample in [1, 4_091_999, SAMPLE_RATE_HZ * 86_400 * 365 + 1_234_567] {
            for (if_hz, quarter_hz) in [(9_999.75, 39_999), (-9_999.75, -39_999)] {
                let divisor = 4 * i128::from(SAMPLE_RATE_HZ);
                let expected =
                    (quarter_hz * i128::from(sample)).rem_euclid(divisor) as f64 / divisor as f64;
                let actual = nominal_if_cycles(if_hz, sample, SAMPLE_RATE_HZ);
                assert!(wrap(actual - expected, 1.0).abs() <= 1e-8);
            }
        }
    }

    #[test]
    fn code_phase_stays_within_one_period() {
        let spec = SignalSpec::new(test_ephemeris().sat, SignalCode::L1CA);
        let parameters = lookup_nominal_parameters(&spec).unwrap();
        let chips = |time| code_phase_chips(time, &parameters);
        let epoch = GpstTime::from_seconds_since_epoch(1_450_000_000);

        assert_eq!(chips(epoch), 0.0);
        assert_eq!(
            chips(epoch + GpstDuration::from_nanoseconds(500_000)),
            511.5
        );
        let end = chips(epoch - GpstDuration::from_attoseconds(1));
        assert!((1_022.999_999..1_023.0).contains(&end), "{end}");
    }
}
