//! Ideal waveform synthesis for simulator signal blocks.
//!
//! This crate owns signal-code dispatch, nominal parameter lookup, code-specific
//! synthesis input, and L1 C/A waveform generation. It does not own runtime signal inventory, providers,
//! engine execution, output, or CLI configuration.

use core::fmt;

use klingsor_domain::{
    BlockSpec, Constellation, RfChannelSpec, SignalBlockState, SignalCode, SignalSpec,
};
use num_complex::Complex32;

mod catalog;
mod code_input;
mod code_input_provider;
mod l1ca;

pub use catalog::{lookup_nominal_parameters, NominalSignalParameters};
pub use code_input::{CodeSynthesisInput, L1CaSynthesisInput};
pub use code_input_provider::{CodeSynthesisInputError, CodeSynthesisInputProvider};

/// Live object that synthesizes waveform blocks from static signal identity and
/// block-local receive state.
#[derive(Debug, Clone)]
pub struct WaveformSynthesizer {
    block_spec: BlockSpec,
    rf_channel: RfChannelSpec,
}

impl WaveformSynthesizer {
    /// Creates a waveform synthesizer for a run-level block grid and RF channel.
    #[must_use]
    pub const fn new(block_spec: BlockSpec, rf_channel: RfChannelSpec) -> Self {
        Self {
            block_spec,
            rf_channel,
        }
    }

    /// Synthesizes one signal block into `out`.
    ///
    /// The carrier is generated at the IF frequency
    /// `nominal signal frequency - lo_frequency_hz + doppler_hz`, and the code
    /// runs at the nominal rate scaled by `1 + doppler_hz / nominal signal frequency`.
    pub fn synthesize_block(
        &mut self,
        spec: &SignalSpec,
        state: &SignalBlockState,
        code_input: &CodeSynthesisInput,
        out: &mut [Complex32],
    ) -> Result<(), WaveformSynthesisError> {
        let expected = self.block_spec.block_samples();
        let actual = out.len();
        if actual != expected {
            return Err(WaveformSynthesisError::OutputBufferLengthMismatch { expected, actual });
        }

        let parameters = catalog::lookup_nominal_parameters(spec.code);
        let carrier_hz = self.if_carrier_hz(parameters.carrier_hz, state.doppler_hz)?;

        match (spec.code, code_input) {
            (SignalCode::L1CA, CodeSynthesisInput::L1Ca(input)) => {
                let assignment = l1ca::L1CaAssignment::for_satellite(spec.satellite)
                    .ok_or_else(|| unsupported_assignment(spec))?;
                l1ca::synthesize_block(
                    self.block_spec,
                    assignment,
                    parameters,
                    state,
                    input,
                    carrier_hz,
                    out,
                )
            }
        }
    }

    /// Returns the IF carrier frequency, rejecting values outside the complex
    /// Nyquist range.
    fn if_carrier_hz(
        &self,
        nominal_carrier_hz: f64,
        doppler_hz: f64,
    ) -> Result<f64, WaveformSynthesisError> {
        let carrier_hz = nominal_carrier_hz - self.rf_channel.lo_frequency_hz() + doppler_hz;
        let sample_rate_hz = self.block_spec.sample_rate_hz().get();
        let nyquist_hz = sample_rate_hz as f64 / 2.0;

        if carrier_hz.is_nan() || carrier_hz.abs() >= nyquist_hz {
            return Err(WaveformSynthesisError::CarrierOutsideNyquistRange {
                carrier_hz,
                sample_rate_hz,
            });
        }

        Ok(carrier_hz)
    }
}

fn unsupported_assignment(spec: &SignalSpec) -> WaveformSynthesisError {
    WaveformSynthesisError::UnsupportedSignalAssignment {
        constellation: spec.satellite.constellation,
        satellite_number: spec.satellite.number,
        code: spec.code,
    }
}

/// Error returned by waveform synthesis.
#[derive(Debug, Clone, PartialEq)]
pub enum WaveformSynthesisError {
    /// Output buffer length must match `BlockSpec.block_samples()`.
    OutputBufferLengthMismatch { expected: usize, actual: usize },
    /// The signal code is known to the domain but has no synthesis
    /// implementation.
    UnsupportedSignalCode { code: SignalCode },
    /// No code assignment is available for this constellation/satellite.
    UnsupportedSignalAssignment {
        constellation: Constellation,
        satellite_number: u16,
        code: SignalCode,
    },
    /// IF carrier frequency must satisfy `|carrier_hz| < sample_rate_hz / 2`.
    CarrierOutsideNyquistRange {
        carrier_hz: f64,
        sample_rate_hz: u64,
    },
    /// Code phase must be finite and, with LNAV bits, not precede the first bit.
    InvalidCodePhase { code_phase_chips: f64 },
    /// The initial code epoch must lie within one LNAV bit (`0..20`).
    InitialCodeEpochOutOfRange { initial_code_epoch_in_bit: u8 },
    /// The LNAV bit signs end before the last sample of the block.
    InsufficientBitSigns { required: usize, actual: usize },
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
            Self::CarrierOutsideNyquistRange {
                carrier_hz,
                sample_rate_hz,
            } => write!(
                f,
                "IF carrier frequency is outside the Nyquist range: carrier_hz={carrier_hz}, sample_rate_hz={sample_rate_hz}"
            ),
            Self::InvalidCodePhase { code_phase_chips } => {
                write!(f, "invalid code phase: {code_phase_chips} chips")
            }
            Self::InitialCodeEpochOutOfRange {
                initial_code_epoch_in_bit,
            } => write!(
                f,
                "initial code epoch must be less than 20: {initial_code_epoch_in_bit}"
            ),
            Self::InsufficientBitSigns { required, actual } => write!(
                f,
                "block needs {required} LNAV bit signs, got {actual}"
            ),
        }
    }
}

impl std::error::Error for WaveformSynthesisError {}

#[cfg(test)]
mod tests {
    use super::*;
    use klingsor_domain::{SampleRateHz, SatelliteId};

    const L1_HZ: f64 = 1_575_420_000.0;
    const SAMPLE_RATE_HZ: u64 = 4_092_000;

    fn block_spec() -> BlockSpec {
        BlockSpec::new(SampleRateHz::new(SAMPLE_RATE_HZ).unwrap(), 16).unwrap()
    }

    /// LO 10 kHz below L1, giving a 10 kHz IF before Doppler.
    fn rf_channel() -> RfChannelSpec {
        RfChannelSpec::new(L1_HZ - 10_000.0).unwrap()
    }

    fn synthesizer() -> WaveformSynthesizer {
        WaveformSynthesizer::new(block_spec(), rf_channel())
    }

    fn state(
        doppler_hz: f64,
        code_phase_chips: f64,
        carrier_phase_cycles: f64,
        amplitude: f32,
    ) -> SignalBlockState {
        SignalBlockState {
            doppler_hz,
            code_phase_chips,
            carrier_phase_cycles,
            amplitude,
        }
    }

    fn default_state() -> SignalBlockState {
        state(500.0, 12.25, 0.125, 0.75)
    }

    fn gps(number: u16) -> SignalSpec {
        SignalSpec::new(
            SatelliteId::new(Constellation::Gps, number),
            SignalCode::L1CA,
        )
    }

    fn qzss(number: u16) -> SignalSpec {
        SignalSpec::new(
            SatelliteId::new(Constellation::Qzss, number),
            SignalCode::L1CA,
        )
    }

    fn output() -> Vec<Complex32> {
        vec![Complex32::new(0.0, 0.0); block_spec().block_samples()]
    }

    fn synthesize(
        synthesizer: &mut WaveformSynthesizer,
        spec: SignalSpec,
        state: SignalBlockState,
    ) -> Result<Vec<Complex32>, WaveformSynthesisError> {
        let mut out = output();
        synthesizer.synthesize_block(&spec, &state, &CodeSynthesisInput::default(), &mut out)?;
        Ok(out)
    }

    #[test]
    fn gps_l1ca_synthesis_succeeds_from_signal_spec_and_signal_block_state() {
        let out = synthesize(&mut synthesizer(), gps(1), default_state()).unwrap();

        assert!(out.iter().any(|sample| sample.norm_sqr() > 0.0));
    }

    #[test]
    fn qzss_l1ca_synthesis_succeeds_from_signal_spec_and_signal_block_state() {
        let out = synthesize(&mut synthesizer(), qzss(193), default_state()).unwrap();

        assert!(out.iter().any(|sample| sample.norm_sqr() > 0.0));
    }

    #[test]
    fn synthesize_block_rejects_invalid_output_buffer_length() {
        let mut out = vec![Complex32::new(0.0, 0.0); block_spec().block_samples() - 1];

        assert_eq!(
            synthesizer().synthesize_block(
                &gps(1),
                &default_state(),
                &CodeSynthesisInput::default(),
                &mut out
            ),
            Err(WaveformSynthesisError::OutputBufferLengthMismatch {
                expected: block_spec().block_samples(),
                actual: block_spec().block_samples() - 1,
            })
        );
    }

    #[test]
    fn synthesize_block_rejects_unsupported_signal_assignment() {
        assert_eq!(
            synthesize(&mut synthesizer(), gps(99), default_state()),
            Err(WaveformSynthesisError::UnsupportedSignalAssignment {
                constellation: Constellation::Gps,
                satellite_number: 99,
                code: SignalCode::L1CA,
            })
        );
    }

    #[test]
    fn qzss_rinex_satellite_number_is_rejected() {
        assert_eq!(
            synthesize(&mut synthesizer(), qzss(1), default_state()),
            Err(WaveformSynthesisError::UnsupportedSignalAssignment {
                constellation: Constellation::Qzss,
                satellite_number: 1,
                code: SignalCode::L1CA,
            })
        );
    }

    #[test]
    fn synthesized_carrier_frequency_is_nominal_minus_lo_plus_doppler() {
        let doppler_hz = 500.0;
        let out = synthesize(&mut synthesizer(), gps(1), state(doppler_hz, 0.0, 0.0, 1.0)).unwrap();
        let expected_step_radians =
            core::f64::consts::TAU * (10_000.0 + doppler_hz) / SAMPLE_RATE_HZ as f64;

        // Squaring removes the +/-1 code chip sign between adjacent samples.
        for pair in out.windows(2) {
            let ratio = pair[1] / pair[0];
            let step_radians = f64::from((ratio * ratio).arg()) / 2.0;
            assert!(
                (step_radians - expected_step_radians).abs() < 1e-5,
                "step {step_radians}, expected {expected_step_radians}"
            );
        }
    }

    #[test]
    fn carrier_outside_nyquist_range_is_rejected() {
        let lo_hz = L1_HZ - 3_000_000.0;
        let mut synthesizer =
            WaveformSynthesizer::new(block_spec(), RfChannelSpec::new(lo_hz).unwrap());

        assert_eq!(
            synthesize(&mut synthesizer, gps(1), state(0.0, 0.0, 0.0, 1.0)),
            Err(WaveformSynthesisError::CarrierOutsideNyquistRange {
                carrier_hz: L1_HZ - lo_hz,
                sample_rate_hz: SAMPLE_RATE_HZ,
            })
        );
    }

    #[test]
    fn non_finite_doppler_is_rejected_as_out_of_nyquist_range() {
        assert!(matches!(
            synthesize(&mut synthesizer(), gps(1), state(f64::NAN, 0.0, 0.0, 1.0)),
            Err(WaveformSynthesisError::CarrierOutsideNyquistRange { .. })
        ));
    }

    #[test]
    fn fresh_and_reused_waveform_synthesizer_generate_same_output_for_same_input() {
        let mut reused = synthesizer();
        synthesize(&mut reused, gps(1), default_state()).unwrap();
        let reused_second = synthesize(&mut reused, gps(1), default_state()).unwrap();
        let fresh = synthesize(&mut synthesizer(), gps(1), default_state()).unwrap();

        assert_eq!(reused_second, fresh);
    }

    #[test]
    fn signal_block_state_fields_are_reflected_in_synthesized_samples() {
        let mut synthesizer = synthesizer();
        let mut run = |state| synthesize(&mut synthesizer, gps(1), state).unwrap();
        let reference = run(state(0.0, 0.0, 0.0, 1.0));
        let zero_amplitude = run(state(0.0, 0.0, 0.0, 0.0));
        let shifted_code = run(state(0.0, 1.0, 0.0, 1.0));
        let shifted_carrier = run(state(0.0, 0.0, 0.25, 1.0));
        let shifted_doppler = run(state(1_000.0, 0.0, 0.0, 1.0));

        assert!(zero_amplitude
            .iter()
            .all(|sample| *sample == Complex32::new(0.0, 0.0)));
        assert_ne!(reference, shifted_code);
        assert_ne!(reference[0], shifted_carrier[0]);
        assert_ne!(reference[1], shifted_doppler[1]);
    }
}
