use core::fmt;
use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use klingsor_domain::{
    BlockEpochError, BlockSpec, ExactSampleCountError, GpstDuration, GpstTime, RfChannelSpec,
    SignalSpec,
};
use klingsor_nav::{
    BroadcastNavigationData, EarthOrientationSpec, EphemerisEvaluationError,
    EphemerisSelectionError, LightTimeError,
};
use klingsor_waveform::{CodeSynthesisInputError, WaveformSynthesisError};
use num_complex::Complex32;

use crate::effects::EffectsSpec;
use crate::output::{OutputCodecSpec, OutputSpec, PacketizationSpec};
use crate::state_provider::SignalBlockStateProviderSpec;

/// Semantic signal identifier that is stable within one run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuntimeSignalId(u32);

impl RuntimeSignalId {
    /// Creates a runtime signal identifier.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the raw identifier value.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Runtime signal inventory entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuntimeSignalEntry {
    pub id: RuntimeSignalId,
    pub spec: SignalSpec,
}

impl RuntimeSignalEntry {
    /// Creates a runtime signal inventory entry.
    #[must_use]
    pub const fn new(id: RuntimeSignalId, spec: SignalSpec) -> Self {
        Self { id, spec }
    }
}

/// Validates runtime signal inventory invariants.
pub(crate) fn validate_runtime_signal_inventory(
    signals: &[RuntimeSignalEntry],
) -> Result<(), EngineError> {
    let mut ids = HashSet::with_capacity(signals.len());
    let mut specs = HashSet::with_capacity(signals.len());

    for signal in signals {
        if !ids.insert(signal.id) {
            return Err(EngineError::DuplicateRuntimeSignalId { id: signal.id });
        }
        if !specs.insert(signal.spec) {
            return Err(EngineError::DuplicateSignalSpec { spec: signal.spec });
        }
    }

    Ok(())
}

/// Engine-facing declarative runtime scenario.
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeScenario {
    start_time: GpstTime,
    duration: GpstDuration,
    block_spec: BlockSpec,
    rf_channel: RfChannelSpec,
    earth_orientation: EarthOrientationSpec,
    signals: Vec<RuntimeSignalEntry>,
    state_provider: SignalBlockStateProviderSpec,
    navigation_message: NavigationMessageSpec,
    output: OutputSpec,
    run_block_count: u64,
    effects: EffectsSpec,
}

impl RuntimeScenario {
    /// Creates a runtime scenario and validates run-level invariants.
    ///
    /// The runtime signal inventory is validated here once; later consumers
    /// such as provider topology rely on this validation.
    // The arguments mirror the execution model's `RuntimeScenario` fields.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        start_time: GpstTime,
        duration: GpstDuration,
        block_spec: BlockSpec,
        rf_channel: RfChannelSpec,
        earth_orientation: EarthOrientationSpec,
        signals: Vec<RuntimeSignalEntry>,
        state_provider: SignalBlockStateProviderSpec,
        navigation_message: NavigationMessageSpec,
        output: OutputSpec,
    ) -> Result<Self, EngineError> {
        validate_runtime_signal_inventory(&signals)?;
        let run_block_count = validate_run_duration(duration, block_spec)?;
        // The packetization may have been built for another block grid.
        PacketizationSpec::new(block_spec, output.packetization.packet_samples())?;
        validate_buffer_sizes(block_spec, output.packetization)?;

        Ok(Self {
            start_time,
            duration,
            block_spec,
            rf_channel,
            earth_orientation,
            signals,
            state_provider,
            navigation_message,
            output,
            run_block_count,
            effects: EffectsSpec::default(),
        })
    }

    /// Replaces the effects, which default to none.
    #[must_use]
    pub fn with_effects(mut self, effects: EffectsSpec) -> Self {
        self.effects = effects;
        self
    }

    /// Returns the effects applied to the composite block.
    #[must_use]
    pub const fn effects(&self) -> EffectsSpec {
        self.effects
    }

    /// Returns the scenario start time.
    #[must_use]
    pub const fn start_time(&self) -> GpstTime {
        self.start_time
    }

    /// Returns the validated run duration.
    #[must_use]
    pub const fn duration(&self) -> GpstDuration {
        self.duration
    }

    /// Returns the run-level block specification.
    #[must_use]
    pub const fn block_spec(&self) -> BlockSpec {
        self.block_spec
    }

    /// Returns the run-level RF channel.
    #[must_use]
    pub const fn rf_channel(&self) -> RfChannelSpec {
        self.rf_channel
    }

    /// Returns the Earth orientation model used in this run.
    #[must_use]
    pub const fn earth_orientation(&self) -> EarthOrientationSpec {
        self.earth_orientation
    }

    /// Returns the runtime signal inventory in deterministic dense order.
    #[must_use]
    pub fn signals(&self) -> &[RuntimeSignalEntry] {
        &self.signals
    }

    /// Returns the declarative state provider specification.
    #[must_use]
    pub const fn state_provider(&self) -> &SignalBlockStateProviderSpec {
        &self.state_provider
    }

    /// Returns the declarative navigation-message specification.
    #[must_use]
    pub const fn navigation_message(&self) -> &NavigationMessageSpec {
        &self.navigation_message
    }

    /// Returns the declarative output specification.
    #[must_use]
    pub const fn output(&self) -> &OutputSpec {
        &self.output
    }

    /// Returns the validated number of blocks in this run.
    #[must_use]
    pub const fn run_block_count(&self) -> u64 {
        self.run_block_count
    }
}

/// Fixed receiver specification in ECEF meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReceiverSpec {
    ecef_x_m: f64,
    ecef_y_m: f64,
    ecef_z_m: f64,
}

impl ReceiverSpec {
    /// Creates a fixed ECEF receiver specification and validates finite values.
    pub fn from_ecef_meters(
        ecef_x_m: f64,
        ecef_y_m: f64,
        ecef_z_m: f64,
    ) -> Result<Self, EngineError> {
        validate_finite_receiver_coordinate("ecef_x_m", ecef_x_m)?;
        validate_finite_receiver_coordinate("ecef_y_m", ecef_y_m)?;
        validate_finite_receiver_coordinate("ecef_z_m", ecef_z_m)?;

        Ok(Self {
            ecef_x_m,
            ecef_y_m,
            ecef_z_m,
        })
    }

    /// Returns the ECEF X coordinate in meters.
    #[must_use]
    pub const fn ecef_x_m(self) -> f64 {
        self.ecef_x_m
    }

    /// Returns the ECEF Y coordinate in meters.
    #[must_use]
    pub const fn ecef_y_m(self) -> f64 {
        self.ecef_y_m
    }

    /// Returns the ECEF Z coordinate in meters.
    #[must_use]
    pub const fn ecef_z_m(self) -> f64 {
        self.ecef_z_m
    }
}

fn validate_finite_receiver_coordinate(
    component: &'static str,
    value: f64,
) -> Result<(), EngineError> {
    if !value.is_finite() {
        return Err(EngineError::NonFiniteReceiverCoordinate { component, value });
    }

    Ok(())
}

/// Declarative navigation-message specification for signal synthesis.
#[derive(Debug, Clone, PartialEq)]
pub enum NavigationMessageSpec {
    None,
    Broadcast(Arc<BroadcastNavigationData>),
}

/// Rejects sample counts whose buffers exceed the `isize::MAX` byte limit of
/// one allocation. Smaller buffers can still exhaust memory.
fn validate_buffer_sizes(
    block_spec: BlockSpec,
    packetization: PacketizationSpec,
) -> Result<(), EngineError> {
    let fits = |samples: usize, bytes_per_sample: usize| {
        samples <= isize::MAX.unsigned_abs() / bytes_per_sample
    };

    let block_samples = block_spec.block_samples();
    if !fits(block_samples, size_of::<Complex32>()) {
        return Err(EngineError::BlockBufferTooLarge { block_samples });
    }
    let packet_samples = packetization.packet_samples();
    if !fits(packet_samples, OutputCodecSpec::BYTES_PER_SAMPLE) {
        return Err(EngineError::PacketBufferTooLarge { packet_samples });
    }
    Ok(())
}

fn validate_run_duration(
    duration: GpstDuration,
    block_spec: BlockSpec,
) -> Result<u64, EngineError> {
    if duration <= GpstDuration::ZERO {
        return Err(EngineError::NonPositiveRunDuration { duration });
    }

    let sample_rate_hz = block_spec.sample_rate_hz().get();
    let total_samples = block_spec
        .sample_rate_hz()
        .exact_sample_count(duration)
        .map_err(|err| match err {
            ExactSampleCountError::NotIntegerSampleCount => {
                EngineError::RunDurationNotIntegerSampleCount {
                    duration,
                    sample_rate_hz,
                }
            }
            ExactSampleCountError::Overflow => EngineError::RunDurationSampleCountOutOfRange {
                duration,
                sample_rate_hz,
            },
        })?;

    let sample_count = u64::try_from(total_samples).map_err(|_| {
        EngineError::RunDurationSampleCountOutOfRange {
            duration,
            sample_rate_hz,
        }
    })?;

    let block_samples = block_spec.block_samples();
    if u128::from(sample_count) % block_samples as u128 != 0 {
        return Err(EngineError::RunDurationNotBlockMultiple {
            sample_count,
            block_samples,
        });
    }

    let block_samples_u64 = u64::try_from(block_samples).map_err(|_| {
        EngineError::RunDurationSampleCountOutOfRange {
            duration,
            sample_rate_hz,
        }
    })?;

    Ok(sample_count / block_samples_u64)
}

/// Error returned by `klingsor-engine` runtime and provider construction.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineError {
    /// Runtime signal inventory contains a duplicate runtime signal id.
    DuplicateRuntimeSignalId { id: RuntimeSignalId },
    /// Runtime signal inventory contains a duplicate static signal identity.
    DuplicateSignalSpec { spec: SignalSpec },
    /// Explicit provider spec contains duplicate initial state for one id.
    DuplicateExplicitInitialState { id: RuntimeSignalId },
    /// Explicit provider spec is missing state for a topology signal id.
    MissingExplicitInitialState { id: RuntimeSignalId },
    /// Explicit provider spec references an id that is not in the topology.
    ExtraExplicitInitialState { id: RuntimeSignalId },
    /// Provider output buffer length must match provider topology length.
    ProviderOutputBufferLengthMismatch { expected: usize, actual: usize },
    /// Composite output buffer length must match `BlockSpec.block_samples()`.
    CompositeOutputBufferLengthMismatch { expected: usize, actual: usize },
    /// Output runner input block length must match `BlockSpec.block_samples()`.
    OutputBlockLengthMismatch { expected: usize, actual: usize },
    /// Packet sample count must be non-zero.
    ZeroPacketSamples,
    /// Packet sample count must be a positive integer multiple of block samples.
    PacketSamplesNotBlockMultiple {
        packet_samples: usize,
        block_samples: usize,
    },
    /// One block of samples cannot be allocated.
    BlockBufferTooLarge { block_samples: usize },
    /// One output packet cannot be allocated.
    PacketBufferTooLarge { packet_samples: usize },
    /// Output codec input sample must be finite.
    NonFiniteOutputSample { re: f32, im: f32 },
    /// TCP output transport has no implementation yet.
    TcpOutputNotImplemented,
    /// Output file could not be created.
    OutputTransportOpen { path: PathBuf, kind: io::ErrorKind },
    /// Encoded output could not be written to the transport.
    OutputTransportWrite { kind: io::ErrorKind },
    /// Scenario start time is outside the 4-digit GPST calendar range (`0000..=9999`).
    StartTimeOutOfCalendarRange,
    /// Output sidecar file could not be written.
    OutputSidecarWrite { path: PathBuf, kind: io::ErrorKind },
    /// Run duration must be strictly positive.
    NonPositiveRunDuration { duration: GpstDuration },
    /// Run duration must map to an integer sample count.
    RunDurationNotIntegerSampleCount {
        duration: GpstDuration,
        sample_rate_hz: u64,
    },
    /// Run duration sample count must fit the engine block/sample index domain.
    RunDurationSampleCountOutOfRange {
        duration: GpstDuration,
        sample_rate_hz: u64,
    },
    /// Run duration must span a whole number of blocks.
    RunDurationNotBlockMultiple {
        sample_count: u64,
        block_samples: usize,
    },
    /// Receiver coordinate value must be finite.
    NonFiniteReceiverCoordinate { component: &'static str, value: f64 },
    /// Explicit provider cannot be combined with a broadcast navigation message.
    ExplicitProviderWithBroadcastNavigationMessage,
    /// Broadcast-ephemeris provider does not support a configured signal.
    UnsupportedBroadcastEphemerisSignal { spec: SignalSpec },
    /// Effect gain must be finite and non-negative.
    InvalidEffectGain { gain: f32 },
    /// AWGN sigma must be finite and non-negative.
    InvalidAwgnSigma { sigma: f32 },
    /// No broadcast ephemeris applies to a configured signal.
    EphemerisSelection { source: EphemerisSelectionError },
    /// Signal propagation from the satellite could not be solved.
    LightTime {
        spec: SignalSpec,
        source: LightTimeError<EphemerisEvaluationError>,
    },
    /// Block epoch construction failed.
    BlockEpoch { source: BlockEpochError },
    /// Waveform synthesis failed.
    WaveformSynthesis { source: WaveformSynthesisError },
    /// Code-specific synthesis input could not be derived.
    CodeSynthesisInput { source: CodeSynthesisInputError },
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateRuntimeSignalId { id } => {
                write!(f, "duplicate runtime signal id: {}", id.get())
            }
            Self::DuplicateSignalSpec { spec } => {
                write!(f, "duplicate signal spec: {spec:?}")
            }
            Self::DuplicateExplicitInitialState { id } => {
                write!(f, "duplicate explicit initial state for id {}", id.get())
            }
            Self::MissingExplicitInitialState { id } => {
                write!(f, "missing explicit initial state for id {}", id.get())
            }
            Self::ExtraExplicitInitialState { id } => {
                write!(f, "extra explicit initial state for id {}", id.get())
            }
            Self::ProviderOutputBufferLengthMismatch { expected, actual } => write!(
                f,
                "provider output buffer length mismatch: expected {expected}, got {actual}"
            ),
            Self::CompositeOutputBufferLengthMismatch { expected, actual } => write!(
                f,
                "composite output buffer length mismatch: expected {expected}, got {actual}"
            ),
            Self::OutputBlockLengthMismatch { expected, actual } => write!(
                f,
                "output block length mismatch: expected {expected}, got {actual}"
            ),
            Self::ZeroPacketSamples => f.write_str("packet sample count must be non-zero"),
            Self::PacketSamplesNotBlockMultiple {
                packet_samples,
                block_samples,
            } => write!(
                f,
                "packet sample count must be a multiple of block samples: packet_samples={packet_samples}, block_samples={block_samples}"
            ),
            Self::BlockBufferTooLarge { block_samples } => {
                write!(f, "block buffer is too large: block_samples={block_samples}")
            }
            Self::PacketBufferTooLarge { packet_samples } => {
                write!(f, "packet buffer is too large: packet_samples={packet_samples}")
            }
            Self::NonFiniteOutputSample { re, im } => {
                write!(f, "output sample must be finite: re={re}, im={im}")
            }
            Self::TcpOutputNotImplemented => {
                f.write_str("TCP output transport is not implemented")
            }
            Self::OutputTransportOpen { path, kind } => {
                write!(f, "failed to create output file {}: {kind}", path.display())
            }
            Self::OutputTransportWrite { kind } => {
                write!(f, "failed to write output: {kind}")
            }
            Self::StartTimeOutOfCalendarRange => {
                f.write_str("scenario start time is outside the 4-digit GPST calendar range")
            }
            Self::OutputSidecarWrite { path, kind } => {
                write!(f, "failed to write output sidecar {}: {kind}", path.display())
            }
            Self::NonPositiveRunDuration { duration } => write!(
                f,
                "run duration must be positive: duration_attoseconds={}",
                duration.as_attoseconds()
            ),
            Self::RunDurationNotIntegerSampleCount {
                duration,
                sample_rate_hz,
            } => write!(
                f,
                "run duration is not representable as an integer sample count: duration_attoseconds={}, sample_rate_hz={sample_rate_hz}",
                duration.as_attoseconds()
            ),
            Self::RunDurationSampleCountOutOfRange {
                duration,
                sample_rate_hz,
            } => write!(
                f,
                "run duration sample count is out of range: duration_attoseconds={}, sample_rate_hz={sample_rate_hz}",
                duration.as_attoseconds()
            ),
            Self::RunDurationNotBlockMultiple {
                sample_count,
                block_samples,
            } => write!(
                f,
                "run duration sample count must be a multiple of block samples: sample_count={sample_count}, block_samples={block_samples}"
            ),
            Self::NonFiniteReceiverCoordinate { component, value } => write!(
                f,
                "receiver coordinate must be finite: component={component}, value={value}"
            ),
            Self::ExplicitProviderWithBroadcastNavigationMessage => f.write_str(
                "explicit state provider cannot be combined with broadcast navigation message",
            ),
            Self::UnsupportedBroadcastEphemerisSignal { spec } => {
                write!(f, "unsupported broadcast-ephemeris signal: {spec:?}")
            }
            Self::EphemerisSelection { source } => {
                write!(f, "broadcast ephemeris selection failed: {source}")
            }
            Self::InvalidEffectGain { gain } => {
                write!(f, "effect gain must be finite and non-negative: {gain}")
            }
            Self::InvalidAwgnSigma { sigma } => {
                write!(f, "AWGN sigma must be finite and non-negative: {sigma}")
            }
            Self::LightTime { spec, source } => write!(
                f,
                "{:?} PRN {}: light-time solution failed: {source}",
                spec.satellite.constellation, spec.satellite.number
            ),
            Self::BlockEpoch { source } => {
                write!(f, "block epoch construction failed: {source}")
            }
            Self::CodeSynthesisInput { source } => {
                write!(f, "code synthesis input failed: {source}")
            }
            Self::WaveformSynthesis { source } => {
                write!(f, "waveform synthesis failed: {source}")
            }
        }
    }
}

impl std::error::Error for EngineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::EphemerisSelection { source } => Some(source),
            Self::LightTime { source, .. } => Some(source),
            Self::BlockEpoch { source } => Some(source),
            Self::WaveformSynthesis { source } => Some(source),
            Self::CodeSynthesisInput { source } => Some(source),
            _ => None,
        }
    }
}

/// GPS PRN 4 record of the `klingsor-rinex` navigation fixtures.
#[cfg(test)]
pub(crate) fn test_ephemeris() -> klingsor_nav::LnavEphemeris {
    let toe = GpstTime::from_week_seconds(2427, 273_600.0).unwrap();
    klingsor_nav::LnavEphemeris {
        sat: klingsor_domain::SatelliteId::new(klingsor_domain::Constellation::Gps, 4),
        iode: 167,
        iodc: 423,
        sva: 0,
        svh: 0,
        code: 1,
        flag: Some(false),
        toe,
        toc: toe,
        ttr: Some(GpstTime::from_week_seconds(2427, 266_418.0).unwrap()),
        a: 5_153.685_520_172_f64.powi(2),
        e: 3.795_596_887_358e-3,
        i0: 9.725_226_247_624e-1,
        omg0: 2.814_728_215_060,
        omg: -2.898_299_130_729,
        m0: -4.866_662_817_526e-1,
        deln: 4.032_667_976_808e-9,
        omgd: -7.921_401_386_735e-9,
        idot: -1.103_617_398_666e-10,
        crc: 223.6875,
        crs: -146.5,
        cuc: -7.599_592_208_862e-6,
        cus: 8.244_067_430_496e-6,
        cic: 6.519_258_022_308e-8,
        cis: 3.725_290_298_462e-8,
        fit: Some(klingsor_nav::LnavFitInterval::Hours(4.0)),
        f0: 6.236_229_091_883e-5,
        f1: 7.958_078_640_513e-13,
        f2: 0.0,
        tgd: Some(-4.656_612_873_077e-9),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klingsor_nav::EarthOrientationSpec;
    use std::path::PathBuf;

    use klingsor_domain::{
        BlockSpec, Constellation, SampleRateHz, SatelliteId, SignalBlockState, SignalCode,
        SignalSpec,
    };

    use crate::{
        ExplicitInitialStateEntry, ExplicitProviderSpec, OutputCodecSpec, PacketizationSpec,
        TransportSpec,
    };

    fn signal(number: u16) -> SignalSpec {
        SignalSpec::new(
            SatelliteId::new(Constellation::Gps, number),
            SignalCode::L1CA,
        )
    }

    fn block_spec() -> BlockSpec {
        BlockSpec::new(SampleRateHz::new(1_000).unwrap(), 10).unwrap()
    }

    /// LO 10 kHz below GPS L1, keeping the IF well inside the Nyquist range.
    fn rf_channel() -> klingsor_domain::RfChannelSpec {
        klingsor_domain::RfChannelSpec::new(1_575_420_000.0 - 10_000.0).unwrap()
    }

    fn start_time() -> GpstTime {
        GpstTime::from_nanoseconds_since_epoch(123_456_789)
    }

    fn duration_for_samples(samples: i64) -> GpstDuration {
        GpstDuration::from_milliseconds(samples)
    }

    fn state(amplitude: f32) -> SignalBlockState {
        SignalBlockState {
            doppler_hz: 0.0,
            code_phase_chips: 0.0,
            carrier_phase_cycles: 0.0,
            amplitude,
        }
    }

    fn signals() -> Vec<RuntimeSignalEntry> {
        vec![
            RuntimeSignalEntry::new(RuntimeSignalId::new(42), signal(1)),
            RuntimeSignalEntry::new(RuntimeSignalId::new(7), signal(2)),
        ]
    }

    fn state_provider() -> SignalBlockStateProviderSpec {
        SignalBlockStateProviderSpec::Explicit(ExplicitProviderSpec::new(vec![
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(42), state(0.42)),
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(7), state(0.7)),
        ]))
    }

    fn navigation_message() -> NavigationMessageSpec {
        NavigationMessageSpec::None
    }

    fn output_for(block_spec: BlockSpec) -> OutputSpec {
        OutputSpec::new(
            OutputCodecSpec::PocketSdrInt8x2,
            PacketizationSpec::new(block_spec, block_spec.block_samples()).unwrap(),
            TransportSpec::File {
                path: PathBuf::from("out.iq"),
            },
        )
    }

    #[test]
    fn runtime_scenario_preserves_declarative_values() {
        let duration = duration_for_samples(20);
        let start_time = start_time();
        let block_spec = block_spec();
        let signals = signals();
        let state_provider = state_provider();
        let navigation_message = navigation_message();
        let output = output_for(block_spec);

        let scenario = RuntimeScenario::new(
            start_time,
            duration,
            block_spec,
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals.clone(),
            state_provider.clone(),
            navigation_message.clone(),
            output.clone(),
        )
        .unwrap();

        assert_eq!(scenario.start_time(), start_time);
        assert_eq!(scenario.duration(), duration);
        assert_eq!(scenario.block_spec(), block_spec);
        assert_eq!(scenario.signals(), signals);
        assert_eq!(scenario.state_provider(), &state_provider);
        assert_eq!(scenario.navigation_message(), &navigation_message);
        assert_eq!(scenario.output(), &output);
        assert_eq!(scenario.run_block_count(), 2);
    }

    #[test]
    fn packetization_for_another_block_grid_is_rejected() {
        let other_grid = BlockSpec::new(SampleRateHz::new(1_000).unwrap(), 3).unwrap();
        let mut output = output_for(block_spec());
        output.packetization = PacketizationSpec::new(other_grid, 6).unwrap();

        assert_eq!(
            RuntimeScenario::new(
                start_time(),
                duration_for_samples(10),
                block_spec(),
                rf_channel(),
                EarthOrientationSpec::RotationOnly,
                signals(),
                state_provider(),
                NavigationMessageSpec::None,
                output,
            ),
            Err(EngineError::PacketSamplesNotBlockMultiple {
                packet_samples: 6,
                block_samples: 10,
            })
        );
    }

    #[test]
    fn runtime_scenario_preserves_navigation_message_spec() {
        let navigation_message =
            NavigationMessageSpec::Broadcast(Arc::new(BroadcastNavigationData::empty()));

        let scenario = RuntimeScenario::new(
            start_time(),
            duration_for_samples(10),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message.clone(),
            output_for(block_spec()),
        )
        .unwrap();

        assert_eq!(scenario.navigation_message(), &navigation_message);
    }

    #[test]
    fn runtime_scenario_shares_non_empty_broadcast_navigation_data_arc() {
        let (nav_data, warnings) = BroadcastNavigationData::from_lnav([test_ephemeris()]).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(nav_data.lnav_ephemerides().len(), 1);
        let nav_arc = Arc::new(nav_data);

        let receiver = ReceiverSpec::from_ecef_meters(1.0, 2.0, 3.0).unwrap();
        let scenario = RuntimeScenario::new(
            start_time(),
            duration_for_samples(10),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            SignalBlockStateProviderSpec::BroadcastEphemeris(
                crate::BroadcastEphemerisProviderSpec::new(receiver, Arc::clone(&nav_arc)),
            ),
            NavigationMessageSpec::Broadcast(Arc::clone(&nav_arc)),
            output_for(block_spec()),
        )
        .unwrap();

        let SignalBlockStateProviderSpec::BroadcastEphemeris(provider_spec) =
            scenario.state_provider()
        else {
            panic!("expected broadcast ephemeris provider spec");
        };
        let NavigationMessageSpec::Broadcast(message_arc) = scenario.navigation_message() else {
            panic!("expected broadcast navigation message spec");
        };
        assert!(Arc::ptr_eq(&provider_spec.navigation_data, &nav_arc));
        assert!(Arc::ptr_eq(message_arc, &nav_arc));
    }

    #[test]
    fn fixed_receiver_coordinate_accepts_finite_ecef_coordinates() {
        let receiver = ReceiverSpec::from_ecef_meters(1.0, -2.0, 3.5).unwrap();

        assert_eq!(receiver.ecef_x_m(), 1.0);
        assert_eq!(receiver.ecef_y_m(), -2.0);
        assert_eq!(receiver.ecef_z_m(), 3.5);
    }

    #[test]
    fn fixed_receiver_coordinate_rejects_non_finite_coordinate_values() {
        assert!(matches!(
            ReceiverSpec::from_ecef_meters(1.0, f64::NAN, 3.0),
            Err(EngineError::NonFiniteReceiverCoordinate {
                component: "ecef_y_m",
                value,
            }) if value.is_nan()
        ));
        assert_eq!(
            ReceiverSpec::from_ecef_meters(f64::INFINITY, 2.0, 3.0),
            Err(EngineError::NonFiniteReceiverCoordinate {
                component: "ecef_x_m",
                value: f64::INFINITY,
            })
        );
    }

    #[test]
    fn duplicate_runtime_signal_id_is_validation_error() {
        let signals = [
            RuntimeSignalEntry::new(RuntimeSignalId::new(7), signal(1)),
            RuntimeSignalEntry::new(RuntimeSignalId::new(7), signal(2)),
        ];

        assert_eq!(
            validate_runtime_signal_inventory(&signals),
            Err(EngineError::DuplicateRuntimeSignalId {
                id: RuntimeSignalId::new(7),
            })
        );
    }

    #[test]
    fn duplicate_signal_spec_is_validation_error() {
        let duplicate_spec = signal(1);
        let signals = [
            RuntimeSignalEntry::new(RuntimeSignalId::new(1), duplicate_spec),
            RuntimeSignalEntry::new(RuntimeSignalId::new(2), duplicate_spec),
        ];

        assert_eq!(
            validate_runtime_signal_inventory(&signals),
            Err(EngineError::DuplicateSignalSpec {
                spec: duplicate_spec,
            })
        );
    }

    #[test]
    fn runtime_scenario_rejects_duplicate_runtime_signal_ids() {
        let result = RuntimeScenario::new(
            start_time(),
            duration_for_samples(10),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            vec![
                RuntimeSignalEntry::new(RuntimeSignalId::new(7), signal(1)),
                RuntimeSignalEntry::new(RuntimeSignalId::new(7), signal(2)),
            ],
            state_provider(),
            navigation_message(),
            output_for(block_spec()),
        );

        assert_eq!(
            result,
            Err(EngineError::DuplicateRuntimeSignalId {
                id: RuntimeSignalId::new(7),
            })
        );
    }

    #[test]
    fn runtime_scenario_rejects_duplicate_signal_specs() {
        let duplicate_spec = signal(1);
        let result = RuntimeScenario::new(
            start_time(),
            duration_for_samples(10),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            vec![
                RuntimeSignalEntry::new(RuntimeSignalId::new(1), duplicate_spec),
                RuntimeSignalEntry::new(RuntimeSignalId::new(2), duplicate_spec),
            ],
            state_provider(),
            navigation_message(),
            output_for(block_spec()),
        );

        assert_eq!(
            result,
            Err(EngineError::DuplicateSignalSpec {
                spec: duplicate_spec,
            })
        );
    }

    #[test]
    fn duration_not_representable_as_integer_sample_count_is_rejected() {
        let block_spec = BlockSpec::new(SampleRateHz::new(4).unwrap(), 1).unwrap();
        let duration = GpstDuration::from_milliseconds(125);
        let result = RuntimeScenario::new(
            start_time(),
            duration,
            block_spec,
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            output_for(block_spec),
        );

        assert_eq!(
            result,
            Err(EngineError::RunDurationNotIntegerSampleCount {
                duration,
                sample_rate_hz: 4,
            })
        );
    }

    #[test]
    fn non_positive_duration_is_rejected() {
        let duration = GpstDuration::ZERO;
        let result = RuntimeScenario::new(
            start_time(),
            duration,
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            output_for(block_spec()),
        );

        assert_eq!(
            result,
            Err(EngineError::NonPositiveRunDuration { duration })
        );
    }

    #[test]
    fn negative_duration_is_rejected() {
        let duration = GpstDuration::from_milliseconds(-10);
        let result = RuntimeScenario::new(
            start_time(),
            duration,
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            output_for(block_spec()),
        );

        assert_eq!(
            result,
            Err(EngineError::NonPositiveRunDuration { duration })
        );
    }

    #[test]
    fn duration_sample_count_of_exactly_u64_max_is_accepted() {
        // 1 s at u64::MAX Hz is exactly u64::MAX samples; with one sample per block
        // that is u64::MAX blocks.
        let block_spec = BlockSpec::new(SampleRateHz::new(u64::MAX).unwrap(), 1).unwrap();
        let scenario = RuntimeScenario::new(
            start_time(),
            GpstDuration::from_seconds(1),
            block_spec,
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            output_for(block_spec),
        )
        .unwrap();

        assert_eq!(scenario.run_block_count(), u64::MAX);
    }

    #[test]
    fn duration_sample_count_of_u64_max_plus_one_is_rejected() {
        // 2 s at 2^63 Hz is exactly 2^64 = u64::MAX + 1 samples.
        let sample_rate_hz = 1_u64 << 63;
        let block_spec = BlockSpec::new(SampleRateHz::new(sample_rate_hz).unwrap(), 1).unwrap();
        let duration = GpstDuration::from_seconds(2);
        let result = RuntimeScenario::new(
            start_time(),
            duration,
            block_spec,
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            output_for(block_spec),
        );

        assert_eq!(
            result,
            Err(EngineError::RunDurationSampleCountOutOfRange {
                duration,
                sample_rate_hz,
            })
        );
    }

    #[test]
    fn duration_sample_count_out_of_range_is_rejected() {
        let duration = GpstDuration::from_seconds(i64::MAX);
        let result = RuntimeScenario::new(
            start_time(),
            duration,
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            output_for(block_spec()),
        );

        assert_eq!(
            result,
            Err(EngineError::RunDurationSampleCountOutOfRange {
                duration,
                sample_rate_hz: 1_000,
            })
        );
    }

    #[test]
    fn duration_not_spanning_integer_number_of_blocks_is_rejected() {
        let result = RuntimeScenario::new(
            start_time(),
            duration_for_samples(15),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            output_for(block_spec()),
        );

        assert_eq!(
            result,
            Err(EngineError::RunDurationNotBlockMultiple {
                sample_count: 15,
                block_samples: 10,
            })
        );
    }

    #[test]
    fn duration_spanning_exactly_one_block_is_accepted() {
        let scenario = RuntimeScenario::new(
            start_time(),
            duration_for_samples(10),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            output_for(block_spec()),
        )
        .unwrap();

        assert_eq!(scenario.duration(), duration_for_samples(10));
        assert_eq!(scenario.run_block_count(), 1);
    }

    #[test]
    fn duration_spanning_multiple_blocks_is_accepted() {
        let scenario = RuntimeScenario::new(
            start_time(),
            duration_for_samples(30),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            output_for(block_spec()),
        )
        .unwrap();

        assert_eq!(scenario.duration(), duration_for_samples(30));
        assert_eq!(scenario.run_block_count(), 3);
    }

    #[test]
    fn runtime_scenario_construction_does_not_instantiate_live_state_provider() {
        let provider_with_missing_state =
            SignalBlockStateProviderSpec::Explicit(ExplicitProviderSpec::new(Vec::new()));

        let scenario = RuntimeScenario::new(
            start_time(),
            duration_for_samples(10),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            provider_with_missing_state,
            navigation_message(),
            output_for(block_spec()),
        );

        assert!(scenario.is_ok());
    }

    #[test]
    fn runtime_scenario_construction_does_not_open_files_or_sockets() {
        let file_output = OutputSpec::new(
            OutputCodecSpec::PocketSdrInt8x2,
            PacketizationSpec::new(block_spec(), 10).unwrap(),
            TransportSpec::File {
                path: PathBuf::from("no/such/directory/out.iq"),
            },
        );
        let tcp_output = OutputSpec::new(
            OutputCodecSpec::PocketSdrInt8x2,
            PacketizationSpec::new(block_spec(), 10).unwrap(),
            TransportSpec::Tcp {
                bind: "127.0.0.1:1".parse().unwrap(),
            },
        );

        RuntimeScenario::new(
            start_time(),
            duration_for_samples(10),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            file_output,
        )
        .unwrap();
        RuntimeScenario::new(
            start_time(),
            duration_for_samples(10),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            signals(),
            state_provider(),
            navigation_message(),
            tcp_output,
        )
        .unwrap();
    }

    #[test]
    fn unallocatable_block_and_packet_buffers_are_rejected() {
        let largest_block = isize::MAX.unsigned_abs() / 8;
        let largest_packet = isize::MAX.unsigned_abs() / 2;
        let check = |block_samples, packet_samples| {
            let block_spec =
                BlockSpec::new(SampleRateHz::new(1_000).unwrap(), block_samples).unwrap();
            validate_buffer_sizes(
                block_spec,
                PacketizationSpec::new(block_spec, packet_samples).unwrap(),
            )
        };

        assert_eq!(check(largest_block, largest_block), Ok(()));
        assert_eq!(
            check(largest_block + 1, largest_block + 1),
            Err(EngineError::BlockBufferTooLarge {
                block_samples: largest_block + 1
            })
        );
        assert_eq!(check(1, largest_packet), Ok(()));
        assert_eq!(
            check(1, largest_packet + 1),
            Err(EngineError::PacketBufferTooLarge {
                packet_samples: largest_packet + 1
            })
        );
    }
}
