use std::sync::Arc;

use klingsor_domain::{BlockEpoch, BlockSpec, GpstTime, RfChannelSpec, SignalBlockState};
use klingsor_nav::BroadcastNavigationData;
use klingsor_waveform::{CodeSynthesisInput, CodeSynthesisInputProvider, WaveformSynthesizer};
use num_complex::Complex32;

use crate::effects::{Effects, EffectsSpec};
use crate::output::OutputRunnerState;
use crate::runtime::{EngineError, NavigationMessageSpec, RuntimeScenario};
use crate::state_provider::{
    BroadcastEphemerisSignalBlockStateProvider, BroadcastEphemerisWarning,
    ExplicitSignalBlockStateProvider, RuntimeSignalBlockStateProvider, SignalBlockStateProvider,
    SignalBlockStateProviderSpec,
};
use crate::topology::ProviderTopology;

/// Mutable state for reusable one-block composite synthesis.
#[derive(Debug, Clone)]
pub struct BlockLoopState<P>
where
    P: SignalBlockStateProvider,
{
    block_spec: BlockSpec,
    topology: ProviderTopology,
    provider: P,
    code_input_provider: CodeSynthesisInputProvider,
    waveform_synthesizer: WaveformSynthesizer,
    provider_states: Vec<SignalBlockState>,
    tx_times: Vec<Option<GpstTime>>,
    code_inputs: Vec<CodeSynthesisInput>,
    signal_iq: Vec<Complex32>,
    effects: Effects,
}

impl<P> BlockLoopState<P>
where
    P: SignalBlockStateProvider,
{
    /// Creates reusable block loop state.
    ///
    /// Without `navigation_message`, signals carry a constant data sign of `+1`.
    pub fn new(
        block_spec: BlockSpec,
        rf_channel: RfChannelSpec,
        topology: ProviderTopology,
        provider: P,
        navigation_message: Option<Arc<BroadcastNavigationData>>,
    ) -> Result<Self, EngineError> {
        let specs: Vec<_> = topology.signals.iter().map(|signal| signal.spec).collect();
        let code_input_provider =
            CodeSynthesisInputProvider::new(&specs, navigation_message, block_spec)
                .map_err(|source| EngineError::CodeSynthesisInput { source })?;
        Ok(Self {
            block_spec,
            provider_states: vec![SignalBlockState::default(); topology.len()],
            tx_times: vec![None; topology.len()],
            code_inputs: vec![CodeSynthesisInput::default(); topology.len()],
            code_input_provider,
            signal_iq: vec![Complex32::new(0.0, 0.0); block_spec.block_samples()],
            waveform_synthesizer: WaveformSynthesizer::new(block_spec, rf_channel),
            topology,
            provider,
            effects: Effects::new(EffectsSpec::default()),
        })
    }

    /// Synthesizes one composite IQ block into `out`.
    pub fn synthesize_composite_block(
        &mut self,
        block_index: u64,
        out: &mut [Complex32],
    ) -> Result<(), EngineError> {
        let expected = self.block_spec.block_samples();
        let actual = out.len();
        if actual != expected {
            return Err(EngineError::CompositeOutputBufferLengthMismatch { expected, actual });
        }

        let epoch = BlockEpoch::for_block(self.block_spec, block_index)
            .map_err(|source| EngineError::BlockEpoch { source })?;

        self.provider
            .fill_block_states(epoch, &mut self.provider_states, &mut self.tx_times)?;
        self.code_input_provider
            .fill_block_inputs(
                epoch,
                &self.provider_states,
                &self.tx_times,
                &mut self.code_inputs,
            )
            .map_err(|source| EngineError::CodeSynthesisInput { source })?;

        out.fill(Complex32::new(0.0, 0.0));

        for ((signal, state), code_input) in self
            .topology
            .signals
            .iter()
            .zip(&self.provider_states)
            .zip(&self.code_inputs)
        {
            self.waveform_synthesizer
                .synthesize_block(&signal.spec, state, code_input, &mut self.signal_iq)
                .map_err(|source| EngineError::WaveformSynthesis { source })?;

            for (composite_sample, signal_sample) in out.iter_mut().zip(&self.signal_iq) {
                *composite_sample += *signal_sample;
            }
        }

        self.effects.apply(epoch.first_sample_index(), out);

        Ok(())
    }
}

impl BlockLoopState<RuntimeSignalBlockStateProvider> {
    /// Builds live provider-dispatch block loop state from a runtime scenario.
    pub fn from_runtime_scenario(scenario: &RuntimeScenario) -> Result<Self, EngineError> {
        let topology = ProviderTopology::from_runtime_scenario(scenario);
        let navigation_message = match scenario.navigation_message() {
            NavigationMessageSpec::None => None,
            NavigationMessageSpec::Broadcast(data) => Some(Arc::clone(data)),
        };
        let provider = match scenario.state_provider() {
            SignalBlockStateProviderSpec::Explicit(explicit_spec) => {
                if navigation_message.is_some() {
                    return Err(EngineError::ExplicitProviderWithBroadcastNavigationMessage);
                }
                RuntimeSignalBlockStateProvider::Explicit(ExplicitSignalBlockStateProvider::new(
                    &topology,
                    explicit_spec,
                )?)
            }
            SignalBlockStateProviderSpec::BroadcastEphemeris(broadcast_spec) => {
                RuntimeSignalBlockStateProvider::BroadcastEphemeris(
                    BroadcastEphemerisSignalBlockStateProvider::new(
                        &topology,
                        broadcast_spec,
                        scenario.start_time(),
                        scenario.block_spec(),
                        scenario.rf_channel(),
                        scenario.earth_orientation(),
                        scenario.run_block_count(),
                    )?,
                )
            }
        };

        let mut block_loop = Self::new(
            scenario.block_spec(),
            scenario.rf_channel(),
            topology,
            provider,
            navigation_message,
        )?;
        block_loop.effects = Effects::new(scenario.effects());

        Ok(block_loop)
    }
}

/// Result of a completed output-backed run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSummary {
    /// Number of blocks written to the output.
    pub block_count: u64,
    /// Number of I/Q components that exceeded the codec full scale.
    pub saturated_component_count: u64,
    /// Conditions reported by the state provider that did not stop the run.
    pub warnings: Vec<BroadcastEphemerisWarning>,
}

/// Runs every block of a scenario and writes it to the configured output.
pub fn run_scenario(scenario: &RuntimeScenario) -> Result<RunSummary, EngineError> {
    let mut block_loop = BlockLoopState::from_runtime_scenario(scenario)?;
    let mut output = OutputRunnerState::open(scenario)?;
    let mut block = vec![Complex32::new(0.0, 0.0); scenario.block_spec().block_samples()];

    for block_index in 0..scenario.run_block_count() {
        block_loop.synthesize_composite_block(block_index, &mut block)?;
        output.accept_post_effects_block(&block)?;
    }
    let summary = output.finish()?;
    Ok(RunSummary {
        block_count: summary.block_count,
        saturated_component_count: summary.saturated_component_count,
        warnings: block_loop.provider.warnings().to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use klingsor_nav::{
        BroadcastNavigationData, EarthOrientationSpec, EphemerisSelectionError, LnavEphemeris,
    };
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use klingsor_domain::{
        BlockEpoch, BlockSpec, Constellation, GpstDuration, GpstTime, SampleRateHz, SatelliteId,
        SignalBlockState, SignalCode, SignalSpec,
    };
    use klingsor_waveform::WaveformSynthesisError;

    use std::path::PathBuf;

    use super::*;
    use crate::runtime::test_ephemeris;
    use crate::{
        BroadcastEphemerisProviderSpec, ExplicitInitialStateEntry, ExplicitProviderSpec,
        ExplicitSignalBlockStateProvider, NavigationMessageSpec, OutputCodecSpec, OutputSpec,
        PacketizationSpec, ProviderTopology, ReceiverSpec, RuntimeSignalEntry, RuntimeSignalId,
        TransportSpec,
    };

    fn block_spec() -> BlockSpec {
        BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), 32).unwrap()
    }

    /// LO 10 kHz below GPS L1, keeping the IF well inside the Nyquist range.
    fn rf_channel() -> klingsor_domain::RfChannelSpec {
        klingsor_domain::RfChannelSpec::new(1_575_420_000.0 - 10_000.0).unwrap()
    }

    fn gps_signal(number: u16) -> SignalSpec {
        SignalSpec::new(
            SatelliteId::new(Constellation::Gps, number),
            SignalCode::L1CA,
        )
    }

    fn qzss_signal(number: u16) -> SignalSpec {
        SignalSpec::new(
            SatelliteId::new(Constellation::Qzss, number),
            SignalCode::L1CA,
        )
    }

    fn state(amplitude: f32) -> SignalBlockState {
        SignalBlockState {
            doppler_hz: 0.0,
            code_phase_chips: 0.0,
            carrier_phase_cycles: 0.0,
            amplitude,
        }
    }

    fn valid_scenario_duration() -> GpstDuration {
        GpstDuration::from_milliseconds(8)
    }

    fn start_time() -> GpstTime {
        GpstTime::from_nanoseconds_since_epoch(123_456_789)
    }

    fn topology(entries: &[(u32, SignalSpec)]) -> ProviderTopology {
        let signals: Vec<_> = entries
            .iter()
            .map(|(id, spec)| RuntimeSignalEntry::new(RuntimeSignalId::new(*id), *spec))
            .collect();
        ProviderTopology::from_runtime_signals(&signals).unwrap()
    }

    fn explicit_provider(
        topology: &ProviderTopology,
        states: &[(u32, SignalBlockState)],
    ) -> ExplicitSignalBlockStateProvider {
        let spec = ExplicitProviderSpec::new(
            states
                .iter()
                .map(|(id, state)| {
                    ExplicitInitialStateEntry::new(RuntimeSignalId::new(*id), *state)
                })
                .collect(),
        );
        ExplicitSignalBlockStateProvider::new(topology, &spec).unwrap()
    }

    fn output_with_file_path(path: &str) -> OutputSpec {
        OutputSpec::new(
            OutputCodecSpec::PocketSdrInt8x2,
            PacketizationSpec::new(block_spec(), block_spec().block_samples()).unwrap(),
            TransportSpec::File {
                path: PathBuf::from(path),
            },
        )
    }

    fn explicit_state_provider_spec(
        states: &[(u32, SignalBlockState)],
    ) -> SignalBlockStateProviderSpec {
        SignalBlockStateProviderSpec::Explicit(ExplicitProviderSpec::new(
            states
                .iter()
                .map(|(id, state)| {
                    ExplicitInitialStateEntry::new(RuntimeSignalId::new(*id), *state)
                })
                .collect(),
        ))
    }

    fn scenario(
        entries: &[(u32, SignalSpec)],
        states: &[(u32, SignalBlockState)],
    ) -> RuntimeScenario {
        RuntimeScenario::new(
            start_time(),
            valid_scenario_duration(),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            entries
                .iter()
                .map(|(id, spec)| RuntimeSignalEntry::new(RuntimeSignalId::new(*id), *spec))
                .collect(),
            explicit_state_provider_spec(states),
            NavigationMessageSpec::None,
            output_with_file_path("out.iq"),
        )
        .unwrap()
    }

    fn synthesize(
        entries: &[(u32, SignalSpec)],
        states: &[(u32, SignalBlockState)],
    ) -> Vec<Complex32> {
        let topology = topology(entries);
        let provider = explicit_provider(&topology, states);
        let mut block_loop =
            BlockLoopState::new(block_spec(), rf_channel(), topology, provider, None).unwrap();
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        block_loop.synthesize_composite_block(0, &mut out).unwrap();
        out
    }

    #[test]
    fn one_signal_block_synthesis_produces_nonzero_composite_iq_for_nonzero_amplitude() {
        let out = synthesize(&[(1, gps_signal(1))], &[(1, state(1.0))]);

        assert!(out.iter().any(|sample| sample.norm_sqr() > 0.0));
    }

    #[test]
    fn two_signals_are_added_into_one_composite_iq_block() {
        let first = synthesize(&[(1, gps_signal(1))], &[(1, state(0.5))]);
        let second = synthesize(&[(2, gps_signal(2))], &[(2, state(0.25))]);
        let combined = synthesize(
            &[(1, gps_signal(1)), (2, gps_signal(2))],
            &[(1, state(0.5)), (2, state(0.25))],
        );
        let expected: Vec<_> = first
            .iter()
            .zip(&second)
            .map(|(first, second)| *first + *second)
            .collect();

        assert_eq!(combined, expected);
    }

    #[test]
    fn zero_amplitude_signal_contributes_zero() {
        let out = synthesize(&[(1, gps_signal(1))], &[(1, state(0.0))]);

        assert!(out.iter().all(|sample| *sample == Complex32::new(0.0, 0.0)));
    }

    #[test]
    fn provider_output_order_follows_provider_topology_signals() {
        let ordered = synthesize(
            &[(42, gps_signal(1)), (7, gps_signal(2))],
            &[(7, state(0.7)), (42, state(0.42))],
        );
        let expected = synthesize(
            &[(42, gps_signal(1)), (7, gps_signal(2))],
            &[(42, state(0.42)), (7, state(0.7))],
        );

        assert_eq!(ordered, expected);
    }

    #[test]
    fn composite_output_buffer_length_mismatch_is_rejected() {
        let topology = topology(&[(1, gps_signal(1))]);
        let provider = explicit_provider(&topology, &[(1, state(1.0))]);
        let mut block_loop =
            BlockLoopState::new(block_spec(), rf_channel(), topology, provider, None).unwrap();
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples() - 1];

        assert_eq!(
            block_loop.synthesize_composite_block(0, &mut out),
            Err(EngineError::CompositeOutputBufferLengthMismatch {
                expected: block_spec().block_samples(),
                actual: block_spec().block_samples() - 1,
            })
        );
    }

    #[derive(Debug, Clone)]
    struct FailingProvider;

    impl SignalBlockStateProvider for FailingProvider {
        fn fill_block_states(
            &mut self,
            _epoch: BlockEpoch,
            _states: &mut [SignalBlockState],
            _tx_times: &mut [Option<GpstTime>],
        ) -> Result<(), EngineError> {
            Err(EngineError::ProviderOutputBufferLengthMismatch {
                expected: 1,
                actual: 0,
            })
        }
    }

    #[test]
    fn provider_error_is_propagated() {
        let topology = topology(&[(1, gps_signal(1))]);
        let mut block_loop =
            BlockLoopState::new(block_spec(), rf_channel(), topology, FailingProvider, None)
                .unwrap();
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        assert_eq!(
            block_loop.synthesize_composite_block(0, &mut out),
            Err(EngineError::ProviderOutputBufferLengthMismatch {
                expected: 1,
                actual: 0,
            })
        );
    }

    #[test]
    fn waveform_synthesis_error_is_propagated() {
        let topology = topology(&[(1, gps_signal(99))]);
        let provider = explicit_provider(&topology, &[(1, state(1.0))]);
        let mut block_loop =
            BlockLoopState::new(block_spec(), rf_channel(), topology, provider, None).unwrap();
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        assert_eq!(
            block_loop.synthesize_composite_block(0, &mut out),
            Err(EngineError::WaveformSynthesis {
                source: WaveformSynthesisError::UnsupportedSignalAssignment {
                    constellation: Constellation::Gps,
                    satellite_number: 99,
                    code: SignalCode::L1CA,
                },
            })
        );
    }

    #[test]
    fn reused_block_loop_state_is_deterministic_for_same_input() {
        let topology = topology(&[(1, gps_signal(1))]);
        let provider = explicit_provider(&topology, &[(1, state(1.0))]);
        let mut block_loop =
            BlockLoopState::new(block_spec(), rf_channel(), topology, provider, None).unwrap();
        let mut first = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];
        let mut second = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        block_loop
            .synthesize_composite_block(3, &mut first)
            .unwrap();
        block_loop
            .synthesize_composite_block(3, &mut second)
            .unwrap();

        assert_eq!(first, second);
    }

    #[derive(Debug, Clone)]
    struct RecordingProvider {
        seen_block_index: Rc<RefCell<Option<u64>>>,
        state: SignalBlockState,
    }

    impl SignalBlockStateProvider for RecordingProvider {
        fn fill_block_states(
            &mut self,
            epoch: BlockEpoch,
            states: &mut [SignalBlockState],
            tx_times: &mut [Option<GpstTime>],
        ) -> Result<(), EngineError> {
            *self.seen_block_index.borrow_mut() = Some(epoch.block_index());
            states.fill(self.state);
            tx_times.fill(None);
            Ok(())
        }
    }

    #[test]
    fn provider_receives_block_epoch_with_requested_block_index() {
        let topology = topology(&[(1, gps_signal(1))]);
        let seen_block_index = Rc::new(RefCell::new(None));
        let provider = RecordingProvider {
            seen_block_index: Rc::clone(&seen_block_index),
            state: state(1.0),
        };
        let mut block_loop =
            BlockLoopState::new(block_spec(), rf_channel(), topology, provider, None).unwrap();
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        block_loop.synthesize_composite_block(9, &mut out).unwrap();

        assert_eq!(*seen_block_index.borrow(), Some(9));
    }

    #[test]
    fn klingsor_engine_delegates_signal_code_dispatch_to_waveform_synthesizer() {
        let out = synthesize(&[(1, qzss_signal(193))], &[(1, state(1.0))]);

        assert!(out.iter().any(|sample| sample.norm_sqr() > 0.0));
    }

    #[test]
    fn scenario_to_block_loop_assembly_constructs_live_explicit_provider() {
        let scenario = scenario(&[(1, gps_signal(1))], &[(1, state(1.0))]);

        let mut block_loop = BlockLoopState::from_runtime_scenario(&scenario).unwrap();
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        block_loop.synthesize_composite_block(0, &mut out).unwrap();

        assert!(out.iter().any(|sample| sample.norm_sqr() > 0.0));
    }

    #[test]
    fn scenario_to_block_loop_assembly_preserves_runtime_signal_order_as_provider_dense_order() {
        let assembled = scenario(
            &[(42, gps_signal(1)), (7, gps_signal(2))],
            &[(7, state(0.7)), (42, state(0.42))],
        );
        let expected = synthesize(
            &[(42, gps_signal(1)), (7, gps_signal(2))],
            &[(42, state(0.42)), (7, state(0.7))],
        );
        let mut block_loop = BlockLoopState::from_runtime_scenario(&assembled).unwrap();
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        block_loop.synthesize_composite_block(0, &mut out).unwrap();

        assert_eq!(out, expected);
    }

    #[test]
    fn missing_explicit_provider_state_is_rejected_during_live_assembly() {
        let scenario = scenario(
            &[(42, gps_signal(1)), (7, gps_signal(2))],
            &[(42, state(0.42))],
        );

        assert!(matches!(
            BlockLoopState::from_runtime_scenario(&scenario),
            Err(EngineError::MissingExplicitInitialState { id })
                if id == RuntimeSignalId::new(7)
        ));
    }

    #[test]
    fn extra_explicit_provider_state_is_rejected_during_live_assembly() {
        let scenario = scenario(
            &[(42, gps_signal(1)), (7, gps_signal(2))],
            &[(42, state(0.42)), (7, state(0.7)), (100, state(1.0))],
        );

        assert!(matches!(
            BlockLoopState::from_runtime_scenario(&scenario),
            Err(EngineError::ExtraExplicitInitialState { id })
                if id == RuntimeSignalId::new(100)
        ));
    }

    #[test]
    fn duplicate_explicit_provider_state_is_rejected_during_live_assembly() {
        let scenario = scenario(
            &[(42, gps_signal(1)), (7, gps_signal(2))],
            &[(42, state(0.42)), (42, state(0.5)), (7, state(0.7))],
        );

        assert!(matches!(
            BlockLoopState::from_runtime_scenario(&scenario),
            Err(EngineError::DuplicateExplicitInitialState { id })
                if id == RuntimeSignalId::new(42)
        ));
    }

    #[test]
    fn scenario_assembly_does_not_open_file_paths_or_bind_tcp_sockets() {
        let file_scenario = RuntimeScenario::new(
            start_time(),
            valid_scenario_duration(),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            vec![RuntimeSignalEntry::new(
                RuntimeSignalId::new(1),
                gps_signal(1),
            )],
            explicit_state_provider_spec(&[(1, state(1.0))]),
            NavigationMessageSpec::None,
            output_with_file_path("no/such/directory/out.iq"),
        )
        .unwrap();
        let tcp_scenario = RuntimeScenario::new(
            start_time(),
            valid_scenario_duration(),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            vec![RuntimeSignalEntry::new(
                RuntimeSignalId::new(1),
                gps_signal(1),
            )],
            explicit_state_provider_spec(&[(1, state(1.0))]),
            NavigationMessageSpec::None,
            OutputSpec::new(
                OutputCodecSpec::PocketSdrInt8x2,
                PacketizationSpec::new(block_spec(), block_spec().block_samples()).unwrap(),
                TransportSpec::Tcp {
                    bind: "127.0.0.1:1".parse().unwrap(),
                },
            ),
        )
        .unwrap();

        BlockLoopState::from_runtime_scenario(&file_scenario).unwrap();
        BlockLoopState::from_runtime_scenario(&tcp_scenario).unwrap();
    }

    #[test]
    fn scenario_assembly_rejects_explicit_provider_with_broadcast_navigation_message() {
        let navigation_data = Arc::new(BroadcastNavigationData::empty());
        let with_broadcast = RuntimeScenario::new(
            start_time(),
            valid_scenario_duration(),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            vec![RuntimeSignalEntry::new(
                RuntimeSignalId::new(1),
                gps_signal(1),
            )],
            explicit_state_provider_spec(&[(1, state(1.0))]),
            NavigationMessageSpec::Broadcast(navigation_data),
            output_with_file_path("out.iq"),
        )
        .unwrap();

        assert_eq!(
            BlockLoopState::from_runtime_scenario(&with_broadcast).unwrap_err(),
            EngineError::ExplicitProviderWithBroadcastNavigationMessage
        );

        let with_none = scenario(&[(1, gps_signal(1))], &[(1, state(1.0))]);
        assert!(BlockLoopState::from_runtime_scenario(&with_none).is_ok());
    }

    /// Scenario of GPS PRN 4 starting at the `toe` of its only record.
    fn broadcast_scenario(navigation_data: BroadcastNavigationData, path: &str) -> RuntimeScenario {
        // Under the satellite at the start time.
        let receiver = ReceiverSpec::from_ecef_meters(0.0, -6_250_000.0, 1_290_000.0).unwrap();
        RuntimeScenario::new(
            test_ephemeris().toe,
            valid_scenario_duration(),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            vec![RuntimeSignalEntry::new(
                RuntimeSignalId::new(1),
                gps_signal(4),
            )],
            SignalBlockStateProviderSpec::BroadcastEphemeris(BroadcastEphemerisProviderSpec::new(
                receiver,
                Arc::new(navigation_data),
            )),
            NavigationMessageSpec::None,
            output_with_file_path(path),
        )
        .unwrap()
    }

    #[test]
    fn scenario_assembly_rejects_missing_broadcast_ephemeris() {
        let scenario = broadcast_scenario(BroadcastNavigationData::empty(), "out.iq");

        assert_eq!(
            BlockLoopState::from_runtime_scenario(&scenario).unwrap_err(),
            EngineError::EphemerisSelection {
                source: EphemerisSelectionError::NoRecord {
                    sat: gps_signal(4).satellite,
                },
            }
        );
    }

    #[test]
    fn broadcast_ephemeris_run_reports_provider_warnings() {
        let unhealthy = LnavEphemeris {
            svh: 1,
            ..test_ephemeris()
        };
        let (navigation_data, _) = BroadcastNavigationData::from_lnav([unhealthy]).unwrap();
        let path =
            std::env::temp_dir().join(format!("klingsor-engine-warnings-{}", std::process::id()));
        let scenario = broadcast_scenario(navigation_data, path.to_str().unwrap());

        let summary = run_scenario(&scenario).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(path.with_extension("tag")).unwrap();

        assert!(bytes.iter().any(|byte| *byte != 0));
        assert_eq!(summary.saturated_component_count, 0);
        assert!(matches!(
            summary.warnings[..],
            [BroadcastEphemerisWarning::UnhealthySatellite { sv_health: 1, .. }]
        ));
    }

    #[test]
    fn scenario_assembly_does_not_encode_complex32_samples_to_bytes() {
        let scenario = scenario(&[(1, gps_signal(1))], &[(1, state(1.0))]);
        let mut block_loop = BlockLoopState::from_runtime_scenario(&scenario).unwrap();
        let mut out: Vec<Complex32> = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        block_loop.synthesize_composite_block(0, &mut out).unwrap();

        assert_eq!(out.len(), block_spec().block_samples());
        assert!(out.iter().any(|sample| sample.norm_sqr() > 0.0));
    }
}
