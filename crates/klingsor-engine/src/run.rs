use num_complex::Complex32;
use klingsor_domain::{BlockEpoch, BlockSpec, SignalBlockState};
use klingsor_waveform::WaveformSynthesizer;

use crate::runtime::EngineError;
use crate::state_provider::SignalBlockStateProvider;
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
    waveform_synthesizer: WaveformSynthesizer,
    provider_states: Vec<SignalBlockState>,
    signal_iq: Vec<Complex32>,
    composite_iq: Vec<Complex32>,
}

impl<P> BlockLoopState<P>
where
    P: SignalBlockStateProvider,
{
    /// Creates reusable block loop state.
    pub fn new(block_spec: BlockSpec, topology: ProviderTopology, provider: P) -> Self {
        let block_samples = block_spec.block_samples();
        let provider_states = vec![SignalBlockState::new(0.0, 0.0, 0.0, 0.0); topology.len()];
        let signal_iq = vec![Complex32::new(0.0, 0.0); block_samples];
        let composite_iq = vec![Complex32::new(0.0, 0.0); block_samples];
        let waveform_synthesizer = WaveformSynthesizer::new(block_spec);

        Self {
            block_spec,
            topology,
            provider,
            waveform_synthesizer,
            provider_states,
            signal_iq,
            composite_iq,
        }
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
            .fill_block_states(epoch, &mut self.provider_states)?;

        self.composite_iq.fill(Complex32::new(0.0, 0.0));

        for (signal, state) in self.topology.signals.iter().zip(&self.provider_states) {
            self.signal_iq.fill(Complex32::new(0.0, 0.0));
            self.waveform_synthesizer
                .synthesize_block(&signal.spec, state, &mut self.signal_iq)
                .map_err(|source| EngineError::WaveformSynthesis { source })?;

            for (composite_sample, signal_sample) in
                self.composite_iq.iter_mut().zip(&self.signal_iq)
            {
                *composite_sample += *signal_sample;
            }
        }

        out.copy_from_slice(&self.composite_iq);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use klingsor_domain::{
        BlockEpoch, BlockSpec, Constellation, SampleRateHz, SatelliteId, SignalBlockState,
        SignalCode, SignalSpec,
    };
    use klingsor_waveform::WaveformSynthesisError;

    use super::*;
    use crate::{
        ExplicitInitialStateEntry, ExplicitProviderSpec, ExplicitSignalBlockStateProvider,
        ProviderTopology, RuntimeSignalEntry, RuntimeSignalId,
    };

    fn block_spec() -> BlockSpec {
        BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), 32).unwrap()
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
        SignalBlockState::new(0.0, 0.0, 0.0, amplitude)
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
        ExplicitSignalBlockStateProvider::new(topology, spec).unwrap()
    }

    fn synthesize(
        entries: &[(u32, SignalSpec)],
        states: &[(u32, SignalBlockState)],
    ) -> Vec<Complex32> {
        let topology = topology(entries);
        let provider = explicit_provider(&topology, states);
        let mut block_loop = BlockLoopState::new(block_spec(), topology, provider);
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
        let mut block_loop = BlockLoopState::new(block_spec(), topology, provider);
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
            _out: &mut [SignalBlockState],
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
        let mut block_loop = BlockLoopState::new(block_spec(), topology, FailingProvider);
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
        let mut block_loop = BlockLoopState::new(block_spec(), topology, provider);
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
        let mut block_loop = BlockLoopState::new(block_spec(), topology, provider);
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
            out: &mut [SignalBlockState],
        ) -> Result<(), EngineError> {
            *self.seen_block_index.borrow_mut() = Some(epoch.block_index());
            out.fill(self.state);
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
        let mut block_loop = BlockLoopState::new(block_spec(), topology, provider);
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        block_loop.synthesize_composite_block(9, &mut out).unwrap();

        assert_eq!(*seen_block_index.borrow(), Some(9));
    }

    #[test]
    fn klingsor_engine_delegates_signal_code_dispatch_to_waveform_synthesizer() {
        let out = synthesize(&[(1, qzss_signal(1))], &[(1, state(1.0))]);

        assert!(out.iter().any(|sample| sample.norm_sqr() > 0.0));
    }
}
