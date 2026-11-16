use klingsor_domain::BlockSpec;
use num_complex::Complex32;

use crate::runtime::{EngineError, RuntimeScenario};

use super::OutputSpec;

/// Mutable output boundary for post-effects composite IQ blocks.
#[derive(Debug, Clone)]
pub struct OutputRunnerState {
    block_spec: BlockSpec,
    output: OutputSpec,
    accepted_block_count: u64,
}

impl OutputRunnerState {
    /// Creates output runner state from validated declarative output values.
    #[must_use]
    pub const fn new(block_spec: BlockSpec, output: OutputSpec) -> Self {
        Self {
            block_spec,
            output,
            accepted_block_count: 0,
        }
    }

    /// Creates output runner state from a runtime scenario.
    #[must_use]
    pub fn from_runtime_scenario(scenario: &RuntimeScenario) -> Self {
        Self::new(scenario.block_spec(), scenario.output().clone())
    }

    /// Returns the block grid expected by this output runner.
    #[must_use]
    pub const fn block_spec(&self) -> BlockSpec {
        self.block_spec
    }

    /// Returns the preserved declarative output specification.
    #[must_use]
    pub const fn output(&self) -> &OutputSpec {
        &self.output
    }

    /// Returns how many correctly sized blocks this runner has accepted.
    #[must_use]
    pub const fn accepted_block_count(&self) -> u64 {
        self.accepted_block_count
    }

    /// Accepts one post-effects complex block at the output boundary.
    pub fn accept_post_effects_block(&mut self, block: &[Complex32]) -> Result<(), EngineError> {
        let expected = self.block_spec.block_samples();
        let actual = block.len();

        if actual != expected {
            return Err(EngineError::OutputBlockLengthMismatch { expected, actual });
        }

        self.accepted_block_count += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use klingsor_nav::EarthOrientationSpec;
    use std::path::PathBuf;

    use klingsor_domain::{
        BlockSpec, Constellation, GpstDuration, GpstTime, SampleRateHz, SatelliteId,
        SignalBlockState, SignalCode, SignalSpec,
    };

    use super::*;
    use crate::{
        ExplicitInitialStateEntry, ExplicitProviderSpec, NavigationDataSpec, OutputCodecSpec,
        PacketizationSpec, RuntimeSignalEntry, RuntimeSignalId, SignalBlockStateProviderSpec,
        TransportSpec,
    };

    fn block_spec() -> BlockSpec {
        BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), 32).unwrap()
    }

    /// LO 10 kHz below GPS L1, keeping the IF well inside the Nyquist range.
    fn rf_channel() -> klingsor_domain::RfChannelSpec {
        klingsor_domain::RfChannelSpec::new(1_575_420_000.0 - 10_000.0).unwrap()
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

    fn gps_signal(number: u16) -> SignalSpec {
        SignalSpec::new(
            SatelliteId::new(Constellation::Gps, number),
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

    fn explicit_state_provider_spec() -> SignalBlockStateProviderSpec {
        SignalBlockStateProviderSpec::Explicit(ExplicitProviderSpec::new(vec![
            ExplicitInitialStateEntry::new(RuntimeSignalId::new(1), state(1.0)),
        ]))
    }

    fn runtime_scenario(output: OutputSpec) -> RuntimeScenario {
        RuntimeScenario::new(
            GpstTime::from_nanoseconds_since_epoch(123_456_789),
            GpstDuration::from_nanoseconds(8_000_000),
            block_spec(),
            rf_channel(),
            EarthOrientationSpec::RotationOnly,
            vec![RuntimeSignalEntry::new(
                RuntimeSignalId::new(1),
                gps_signal(1),
            )],
            explicit_state_provider_spec(),
            NavigationDataSpec::None,
            output,
        )
        .unwrap()
    }

    #[test]
    fn output_runner_preserves_output_spec() {
        let output = output_with_file_path("out.iq");
        let runner = OutputRunnerState::new(block_spec(), output.clone());

        assert_eq!(runner.output(), &output);
        assert_eq!(runner.output().codec, OutputCodecSpec::PocketSdrInt8x2);
    }

    #[test]
    fn output_runner_construction_does_not_open_file_paths_or_bind_tcp_sockets() {
        let file_runner = OutputRunnerState::new(
            block_spec(),
            output_with_file_path("no/such/directory/out.iq"),
        );
        let tcp_runner = OutputRunnerState::new(
            block_spec(),
            OutputSpec::new(
                OutputCodecSpec::PocketSdrInt8x2,
                PacketizationSpec::new(block_spec(), block_spec().block_samples()).unwrap(),
                TransportSpec::Tcp {
                    bind: "127.0.0.1:1".parse().unwrap(),
                },
            ),
        );

        assert_eq!(file_runner.block_spec(), block_spec());
        assert_eq!(tcp_runner.block_spec(), block_spec());
    }

    #[test]
    fn output_runner_from_runtime_scenario_preserves_output_spec_without_io() {
        let output = output_with_file_path("no/such/directory/out.iq");
        let scenario = runtime_scenario(output.clone());
        let runner = OutputRunnerState::from_runtime_scenario(&scenario);

        assert_eq!(runner.output(), &output);
    }

    #[test]
    fn output_runner_accepts_correctly_sized_complex32_block() {
        let mut runner = OutputRunnerState::new(block_spec(), output_with_file_path("out.iq"));
        let block = vec![Complex32::new(1.0, -1.0); block_spec().block_samples()];

        runner.accept_post_effects_block(&block).unwrap();

        assert_eq!(runner.accepted_block_count(), 1);
    }

    #[test]
    fn output_runner_rejects_incorrectly_sized_complex32_block() {
        let mut runner = OutputRunnerState::new(block_spec(), output_with_file_path("out.iq"));
        let block = vec![Complex32::new(1.0, -1.0); block_spec().block_samples() - 1];

        assert_eq!(
            runner.accept_post_effects_block(&block),
            Err(EngineError::OutputBlockLengthMismatch {
                expected: block_spec().block_samples(),
                actual: block_spec().block_samples() - 1,
            })
        );
        assert_eq!(runner.accepted_block_count(), 0);
    }
}
