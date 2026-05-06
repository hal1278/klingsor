//! Ideal waveform synthesis for simulator signal blocks.
//!
//! This crate owns signal-code dispatch, nominal parameter lookup, and L1 C/A
//! waveform generation. It does not own runtime signal inventory, providers,
//! engine execution, output, or CLI configuration.

use core::fmt;

use num_complex::Complex32;
use klingsor_domain::{BlockSpec, Constellation, SignalBlockState, SignalCode, SignalSpec};

mod catalog;
mod l1ca;

/// Live object that synthesizes waveform blocks from static signal identity and
/// block-local receive state.
#[derive(Debug, Clone)]
pub struct WaveformSynthesizer {
    block_spec: BlockSpec,
}

impl WaveformSynthesizer {
    /// Creates a waveform synthesizer for a run-level block specification.
    #[must_use]
    pub const fn new(block_spec: BlockSpec) -> Self {
        Self { block_spec }
    }

    /// Synthesizes one signal block into `out`.
    pub fn synthesize_block(
        &mut self,
        spec: &SignalSpec,
        state: &SignalBlockState,
        out: &mut [Complex32],
    ) -> Result<(), WaveformSynthesisError> {
        let expected = self.block_spec.block_samples();
        let actual = out.len();
        if actual != expected {
            return Err(WaveformSynthesisError::OutputBufferLengthMismatch { expected, actual });
        }

        match spec.code {
            SignalCode::L1CA => {
                let parameters = catalog::lookup_nominal_parameters(spec)?;
                l1ca::synthesize_block(self.block_spec, spec, state, parameters, out)
            }
        }
    }
}

/// Error returned by waveform synthesis.
#[derive(Debug, Clone, PartialEq)]
pub enum WaveformSynthesisError {
    /// Output buffer length must match `BlockSpec.block_samples()`.
    OutputBufferLengthMismatch { expected: usize, actual: usize },
    /// The signal code is not supported by this synthesis slice.
    UnsupportedSignalCode { code: SignalCode },
    /// No L1 C/A assignment is available for this constellation/satellite.
    UnsupportedSignalAssignment {
        constellation: Constellation,
        satellite_number: u16,
        code: SignalCode,
    },
}

impl fmt::Display for WaveformSynthesisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutputBufferLengthMismatch { expected, actual } => write!(
                f,
                "output buffer length mismatch: expected {expected}, got {actual}"
            ),
            Self::UnsupportedSignalCode { code } => {
                write!(f, "unsupported signal code: {code:?}")
            }
            Self::UnsupportedSignalAssignment {
                constellation,
                satellite_number,
                code,
            } => write!(
                f,
                "unsupported signal assignment: {constellation:?} satellite {satellite_number} {code:?}"
            ),
        }
    }
}

impl std::error::Error for WaveformSynthesisError {}

#[cfg(test)]
mod tests {
    use super::*;
    use klingsor_domain::{SampleRateHz, SatelliteId};

    fn block_spec() -> BlockSpec {
        let sample_rate_hz = SampleRateHz::new(4_092_000).unwrap();
        BlockSpec::new(sample_rate_hz, 16).unwrap()
    }

    fn state() -> SignalBlockState {
        SignalBlockState::new(500.0, 12.25, 0.125, 0.75)
    }

    #[test]
    fn gps_l1ca_synthesis_succeeds_from_signal_spec_and_signal_block_state() {
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Gps, 1), SignalCode::L1CA);
        let mut synthesizer = WaveformSynthesizer::new(block_spec());
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        synthesizer
            .synthesize_block(&spec, &state(), &mut out)
            .unwrap();

        assert!(out.iter().any(|sample| sample.norm_sqr() > 0.0));
    }

    #[test]
    fn qzss_l1ca_synthesis_succeeds_from_signal_spec_and_signal_block_state() {
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Qzss, 1), SignalCode::L1CA);
        let mut synthesizer = WaveformSynthesizer::new(block_spec());
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        synthesizer
            .synthesize_block(&spec, &state(), &mut out)
            .unwrap();

        assert!(out.iter().any(|sample| sample.norm_sqr() > 0.0));
    }

    #[test]
    fn synthesize_block_rejects_invalid_output_buffer_length() {
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Gps, 1), SignalCode::L1CA);
        let mut synthesizer = WaveformSynthesizer::new(block_spec());
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples() - 1];

        assert_eq!(
            synthesizer.synthesize_block(&spec, &state(), &mut out),
            Err(WaveformSynthesisError::OutputBufferLengthMismatch {
                expected: block_spec().block_samples(),
                actual: block_spec().block_samples() - 1,
            })
        );
    }

    #[test]
    fn synthesize_block_rejects_unsupported_signal_assignment() {
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Gps, 99), SignalCode::L1CA);
        let mut synthesizer = WaveformSynthesizer::new(block_spec());
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        assert_eq!(
            synthesizer.synthesize_block(&spec, &state(), &mut out),
            Err(WaveformSynthesisError::UnsupportedSignalAssignment {
                constellation: Constellation::Gps,
                satellite_number: 99,
                code: SignalCode::L1CA,
            })
        );
    }

    #[test]
    fn fresh_and_reused_waveform_synthesizer_generate_same_output_for_same_input() {
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Gps, 1), SignalCode::L1CA);
        let mut reused = WaveformSynthesizer::new(block_spec());
        let mut fresh = WaveformSynthesizer::new(block_spec());
        let mut reused_first = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];
        let mut reused_second = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];
        let mut fresh_out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        reused
            .synthesize_block(&spec, &state(), &mut reused_first)
            .unwrap();
        reused
            .synthesize_block(&spec, &state(), &mut reused_second)
            .unwrap();
        fresh
            .synthesize_block(&spec, &state(), &mut fresh_out)
            .unwrap();

        assert_eq!(reused_second, fresh_out);
    }

    #[test]
    fn klingsor_waveform_public_api_does_not_require_runtime_signal_entry() {
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Gps, 1), SignalCode::L1CA);
        let mut synthesizer = WaveformSynthesizer::new(block_spec());
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];

        synthesizer
            .synthesize_block(&spec, &state(), &mut out)
            .unwrap();
    }

    #[test]
    fn signal_block_state_fields_are_reflected_in_synthesized_samples() {
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Gps, 1), SignalCode::L1CA);
        let mut synthesizer = WaveformSynthesizer::new(block_spec());
        let mut reference = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];
        let mut zero_amplitude = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];
        let mut shifted_code = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];
        let mut shifted_carrier = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];
        let mut shifted_doppler = vec![Complex32::new(0.0, 0.0); block_spec().block_samples()];
        let base = SignalBlockState::new(0.0, 0.0, 0.0, 1.0);

        synthesizer
            .synthesize_block(&spec, &base, &mut reference)
            .unwrap();
        synthesizer
            .synthesize_block(
                &spec,
                &SignalBlockState::new(0.0, 0.0, 0.0, 0.0),
                &mut zero_amplitude,
            )
            .unwrap();
        synthesizer
            .synthesize_block(
                &spec,
                &SignalBlockState::new(0.0, 1.0, 0.0, 1.0),
                &mut shifted_code,
            )
            .unwrap();
        synthesizer
            .synthesize_block(
                &spec,
                &SignalBlockState::new(0.0, 0.0, 0.25, 1.0),
                &mut shifted_carrier,
            )
            .unwrap();
        synthesizer
            .synthesize_block(
                &spec,
                &SignalBlockState::new(1_000.0, 0.0, 0.0, 1.0),
                &mut shifted_doppler,
            )
            .unwrap();

        assert!(zero_amplitude
            .iter()
            .all(|sample| *sample == Complex32::new(0.0, 0.0)));
        assert_ne!(reference, shifted_code);
        assert_ne!(reference[0], shifted_carrier[0]);
        assert_ne!(reference[1], shifted_doppler[1]);
    }
}
