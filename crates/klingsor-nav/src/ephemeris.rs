//! Satellite state for a signal from broadcast navigation data.
//!
//! [`select_ephemeris`] resolves the navigation message of a signal and selects
//! one record; [`SelectedEphemeris::evaluate`] computes the satellite state from
//! it at any time. Callers never see the orbit format.

use core::fmt;

use klingsor_domain::{GpstTime, SatelliteId, SignalCode, SignalSpec};

use crate::broadcast::BroadcastNavigationData;
use crate::frame::{Ecef, Position, Velocity};
use crate::lnav::{evaluate_lnav, next_frame_start_lnav, select_lnav_ephemeris, LnavEphemeris};
use crate::time::WeekTowDisplay;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EphemerisSelectionError {
    /// The navigation data holds no record for the satellite.
    NoRecord { sat: SatelliteId },
    /// No record of the satellite is valid at the selection time.
    NoEligibleRecord {
        sat: SatelliteId,
        selection_time: GpstTime,
    },
    /// The time has no GPS week representation.
    TimeOutOfRange { time: GpstTime },
}

impl fmt::Display for EphemerisSelectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRecord { sat } => write!(
                f,
                "{:?} PRN {}: no broadcast navigation record",
                sat.constellation, sat.number
            ),
            Self::NoEligibleRecord {
                sat,
                selection_time,
            } => write!(
                f,
                "{:?} PRN {}: no broadcast navigation record is valid at {}",
                sat.constellation,
                sat.number,
                WeekTowDisplay(*selection_time)
            ),
            Self::TimeOutOfRange { time } => write!(
                f,
                "ephemeris selection time out of range: {} as",
                time.attoseconds_since_epoch()
            ),
        }
    }
}

impl std::error::Error for EphemerisSelectionError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EphemerisEvaluationError {
    /// The evaluation time is too far from the reference times to be represented.
    TimeOutOfRange,
    KeplerNotConverged,
    NonFiniteState,
}

impl fmt::Display for EphemerisEvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TimeOutOfRange => write!(f, "ephemeris evaluation time out of range"),
            Self::KeplerNotConverged => write!(f, "Kepler equation did not converge"),
            Self::NonFiniteState => write!(f, "satellite state must be finite"),
        }
    }
}

impl std::error::Error for EphemerisEvaluationError {}

/// Satellite position, velocity, and clock at one time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SatelliteState {
    pub(crate) position: Position<Ecef>,
    pub(crate) velocity: Velocity<Ecef>,
    pub(crate) clock_bias_seconds: f64,
    pub(crate) clock_drift_seconds_per_second: f64,
}

impl SatelliteState {
    #[must_use]
    pub const fn position(&self) -> Position<Ecef> {
        self.position
    }

    /// Velocity relative to the rotating [`Ecef`] axes.
    #[must_use]
    pub const fn velocity(&self) -> Velocity<Ecef> {
        self.velocity
    }

    /// Satellite clock bias including the relativistic correction, without group delay.
    #[must_use]
    pub const fn clock_bias_seconds(&self) -> f64 {
        self.clock_bias_seconds
    }

    /// Time derivative of [`Self::clock_bias_seconds`].
    #[must_use]
    pub const fn clock_drift_seconds_per_second(&self) -> f64 {
        self.clock_drift_seconds_per_second
    }
}

/// Broadcast ephemeris selected for one signal.
///
/// Values compare equal when they were selected from the same record for the
/// same group delay, so a change of value marks an ephemeris switch.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectedEphemeris {
    record: LnavEphemeris,
    group_delay_seconds: Option<f64>,
}

impl SelectedEphemeris {
    /// Computes the satellite state at `time`.
    ///
    /// The fit interval restricts selection only, so `time` may lie outside it.
    pub fn evaluate(&self, time: GpstTime) -> Result<SatelliteState, EphemerisEvaluationError> {
        evaluate_lnav(&self.record, time)
    }

    /// Group delay of the selected signal, or `None` when the record provides none.
    #[must_use]
    pub const fn group_delay_seconds(&self) -> Option<f64> {
        self.group_delay_seconds
    }

    /// Broadcast SV health, `0` = healthy. Selection does not filter on it.
    #[must_use]
    pub const fn sv_health(&self) -> u8 {
        self.record.svh
    }
}

/// Selects the broadcast ephemeris that applies to `signal` at the SV transmission time.
pub fn select_ephemeris(
    data: &BroadcastNavigationData,
    signal: SignalSpec,
    sv_transmission_time: GpstTime,
) -> Result<SelectedEphemeris, EphemerisSelectionError> {
    match signal.code {
        SignalCode::L1CA => {
            let record = select_lnav_ephemeris(data, signal.satellite, sv_transmission_time)?;
            Ok(SelectedEphemeris {
                record: *record,
                group_delay_seconds: record.tgd,
            })
        }
    }
}

/// Lists the ephemerides that [`select_ephemeris`] applies to `signal` from SV
/// transmission time `first` to `last`, each with the time from which it applies.
///
/// Fails if any time in the interval has no eligible record.
pub fn ephemeris_schedule(
    data: &BroadcastNavigationData,
    signal: SignalSpec,
    first: GpstTime,
    last: GpstTime,
) -> Result<Vec<(GpstTime, SelectedEphemeris)>, EphemerisSelectionError> {
    let mut time = first;
    let mut schedule = vec![(time, select_ephemeris(data, signal, time)?)];
    loop {
        let next = match signal.code {
            SignalCode::L1CA => next_frame_start_lnav(time),
        };
        time = next.ok_or(EphemerisSelectionError::TimeOutOfRange { time })?;
        if time > last {
            return Ok(schedule);
        }
        let selected = select_ephemeris(data, signal, time)?;
        if schedule
            .last()
            .is_some_and(|(_, current)| *current != selected)
        {
            schedule.push((time, selected));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::EARTH_ROTATION_RATE_RAD_PER_S;
    use crate::lnav::test_ephemeris;
    use crate::{solve_light_time, EarthOrientation, EarthOrientationSpec};
    use klingsor_domain::{Constellation, GpstDuration};

    const GPS: SatelliteId = SatelliteId::new(Constellation::Gps, 5);
    const QZSS: SatelliteId = SatelliteId::new(Constellation::Qzss, 194);

    fn toe() -> GpstTime {
        GpstTime::from_week_seconds(2427, 0.0).unwrap()
    }

    fn select(eph: LnavEphemeris) -> SelectedEphemeris {
        let (data, _) = BroadcastNavigationData::from_lnav([eph]).unwrap();
        let signal = SignalSpec::new(eph.sat, SignalCode::L1CA);
        select_ephemeris(&data, signal, eph.toe).unwrap()
    }

    #[test]
    fn selection_provides_group_delay_and_health() {
        let gps = select(LnavEphemeris {
            svh: 63,
            ..test_ephemeris(GPS, toe())
        });
        assert_eq!(gps.group_delay_seconds(), Some(-4e-9));
        assert_eq!(gps.sv_health(), 63);

        let qzss = select(test_ephemeris(QZSS, toe()));
        assert_eq!(qzss.group_delay_seconds(), None);
        assert_eq!(qzss.sv_health(), 0);
    }

    #[test]
    fn selections_compare_by_record() {
        let eph = test_ephemeris(GPS, toe());
        assert_eq!(select(eph), select(eph));
        assert_ne!(
            select(eph),
            select(LnavEphemeris {
                iode: 2,
                iodc: 2,
                ..eph
            })
        );
    }

    #[test]
    fn schedule_lists_switches_and_rejects_gaps() {
        let at = |seconds| toe() + GpstDuration::from_seconds(seconds);
        let first = test_ephemeris(GPS, toe());
        let second = LnavEphemeris {
            iode: 2,
            iodc: 2,
            ..test_ephemeris(GPS, at(7_200))
        };
        let signal = SignalSpec::new(GPS, SignalCode::L1CA);
        let (data, _) = BroadcastNavigationData::from_lnav([first, second]).unwrap();
        let schedule = |from, to| ephemeris_schedule(&data, signal, at(from), at(to));

        // Equal distance to both `toe` at 3600 s prefers the later one.
        assert_eq!(
            schedule(3_565, 3_665),
            Ok(vec![
                (at(3_565), select(first)),
                (at(3_600), select(second))
            ])
        );
        assert_eq!(schedule(3_565, 3_599), Ok(vec![(at(3_565), select(first))]));
        assert_eq!(schedule(3_605, 3_605).unwrap().len(), 1);

        // The nominal window of the second record ends 7200 s after its `toe`.
        assert!(schedule(14_000, 14_429).is_ok());
        assert_eq!(
            schedule(14_000, 14_430),
            Err(EphemerisSelectionError::NoEligibleRecord {
                sat: GPS,
                selection_time: at(14_430),
            })
        );
    }

    #[test]
    fn group_delay_is_not_part_of_the_clock() {
        let eph = test_ephemeris(GPS, toe());
        let delayed = LnavEphemeris {
            tgd: Some(1e-6),
            ..eph
        };
        assert_eq!(select(eph).evaluate(toe()), select(delayed).evaluate(toe()));
    }

    #[test]
    fn evaluation_crosses_the_week_boundary() {
        // The same orbit referenced to mid-week, where no boundary is nearby.
        let shift_s = 302_400;
        let at_boundary = test_ephemeris(GPS, toe());
        let mid_week = LnavEphemeris {
            toe: toe() + GpstDuration::from_seconds(shift_s),
            toc: toe() + GpstDuration::from_seconds(shift_s),
            omg0: at_boundary.omg0 + EARTH_ROTATION_RATE_RAD_PER_S * shift_s as f64,
            ..at_boundary
        };
        let at_boundary = select(at_boundary);
        let mid_week = select(mid_week);

        for offset_s in [-7_200, -1, 0, 1, 7_200] {
            let offset = GpstDuration::from_seconds(offset_s);
            let expected = mid_week
                .evaluate(toe() + GpstDuration::from_seconds(shift_s) + offset)
                .unwrap();
            let actual = at_boundary.evaluate(toe() + offset).unwrap();
            for (a, e) in actual
                .position()
                .meters()
                .into_iter()
                .zip(expected.position().meters())
            {
                assert!((a - e).abs() <= 1e-6, "{offset_s} s: {a} != {e}");
            }
            assert_eq!(actual.clock_bias_seconds(), expected.clock_bias_seconds());
        }
    }

    #[test]
    fn evaluates_outside_the_fit_interval() {
        let selected = select(test_ephemeris(GPS, toe()));
        for offset_s in [-86_400, 86_400] {
            selected
                .evaluate(toe() + GpstDuration::from_seconds(offset_s))
                .unwrap();
        }
    }

    #[test]
    fn evaluation_reports_errors() {
        let eph = test_ephemeris(GPS, toe());
        assert_eq!(
            select(eph).evaluate(GpstTime::from_attoseconds_since_epoch(i128::MIN)),
            Err(EphemerisEvaluationError::TimeOutOfRange)
        );
        // Newton iteration from `E = M` cycles for this eccentricity and mean anomaly.
        let eccentric = LnavEphemeris {
            e: 0.99,
            m0: 0.08,
            ..eph
        };
        assert_eq!(
            select(eccentric).evaluate(toe()),
            Err(EphemerisEvaluationError::KeplerNotConverged)
        );
        for non_finite in [
            LnavEphemeris { a: 1e-300, ..eph },
            LnavEphemeris {
                f0: 1e308,
                f1: 1e308,
                ..eph
            },
        ] {
            assert_eq!(
                select(non_finite).evaluate(toe() + GpstDuration::from_seconds(10)),
                Err(EphemerisEvaluationError::NonFiniteState)
            );
        }
    }

    #[test]
    fn serves_as_light_time_transmitter_state() {
        let selected = select(test_ephemeris(GPS, toe()));
        let earth_orientation = EarthOrientation::new(EarthOrientationSpec::RotationOnly, toe());
        // Fixed receiver below the satellite at `toe`.
        let [x, y, z] = selected.evaluate(toe()).unwrap().position().meters();
        let scale = 6_378_137.0 / (x * x + y * y + z * z).sqrt();
        let receiver = Position::from_meters([x * scale, y * scale, z * scale]);

        let solve = |reception_time: GpstTime| {
            let (position, velocity) = earth_orientation.ecef_to_inertial(
                reception_time,
                receiver,
                Velocity::from_meters_per_second([0.0; 3]),
            );
            solve_light_time(reception_time, position, velocity, |time| {
                selected.evaluate(time).map(|state| {
                    earth_orientation.ecef_to_inertial(time, state.position(), state.velocity())
                })
            })
            .unwrap()
        };

        // A reception just after rollover was transmitted in the previous week.
        // Reconstruct the range in the ECEF axes at transmission, keeping the
        // receiver at its reception event.
        let arrival = toe() + GpstDuration::from_milliseconds(10);
        let crossing = solve(arrival);
        let emission = crossing.transmission_time();
        assert!(emission < toe());
        let (rx, velocity) = earth_orientation.ecef_to_inertial(
            arrival,
            receiver,
            Velocity::from_meters_per_second([0.0; 3]),
        );
        let (rx_at_tx, _) = earth_orientation.inertial_to_ecef(emission, rx, velocity);
        let tx = selected.evaluate(emission).unwrap().position();
        let range = (tx.vector() - rx_at_tx.vector()).norm();
        assert!((crossing.range_meters() - range).abs() <= 3e-8);

        let reception_time = toe() + GpstDuration::from_seconds(600);
        let step = GpstDuration::from_milliseconds(100);
        let derivative = (solve(reception_time + step).range_meters()
            - solve(reception_time - step).range_meters())
            / (2.0 * step.as_seconds_f64());
        let solution = solve(reception_time);

        assert!((1.9e7..2.7e7).contains(&solution.range_meters()));
        assert!((solution.range_rate_meters_per_second() - derivative).abs() <= 1e-6);
    }
}
