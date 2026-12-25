use core::f64::consts::TAU;

use klingsor_domain::{BlockSpec, SignalBlockState};
use num_complex::Complex32;

use crate::catalog::NominalSignalParameters;
use crate::code_input::L1CaSynthesisInput;
use crate::l1ca::assignment::L1CaAssignment;
use crate::l1ca::chip_counter::{ChipCounter, CHIPS_PER_LNAV_BIT, CODE_EPOCHS_PER_LNAV_BIT};
use crate::l1ca::code::{l1ca_chip, L1CA_CODE_CHIPS};
use crate::WaveformSynthesisError;

/// Synthesizes one L1 C/A block at the given IF carrier frequency.
pub(crate) fn synthesize_block(
    block_spec: BlockSpec,
    assignment: L1CaAssignment,
    parameters: NominalSignalParameters,
    state: &SignalBlockState,
    input: &L1CaSynthesisInput,
    carrier_hz: f64,
    out: &mut [Complex32],
) -> Result<(), WaveformSynthesisError> {
    if !state.code_phase_chips.is_finite() {
        return Err(invalid_code_phase(state));
    }

    match input {
        L1CaSynthesisInput::Constant(sign) => {
            let counter = ChipCounter::new(block_spec, parameters, state, 0);
            modulate(
                block_spec,
                assignment,
                state,
                counter,
                carrier_hz,
                |_| *sign,
                out,
            );
        }
        L1CaSynthesisInput::LnavBits {
            initial_code_epoch_in_bit,
            bit_signs,
        } => {
            if *initial_code_epoch_in_bit >= CODE_EPOCHS_PER_LNAV_BIT {
                return Err(WaveformSynthesisError::InitialCodeEpochOutOfRange {
                    initial_code_epoch_in_bit: *initial_code_epoch_in_bit,
                });
            }
            let counter =
                ChipCounter::new(block_spec, parameters, state, *initial_code_epoch_in_bit);
            check_bit_coverage(block_spec, state, counter, bit_signs)?;
            modulate(
                block_spec,
                assignment,
                state,
                counter,
                carrier_hz,
                |whole_chips| bit_signs[(whole_chips / CHIPS_PER_LNAV_BIT) as usize],
                out,
            );
        }
    }
    Ok(())
}

/// Checks that every sample of the block falls on one of `bit_signs`.
///
/// The chip count is monotonic, so the first and last samples bound all others.
fn check_bit_coverage(
    block_spec: BlockSpec,
    state: &SignalBlockState,
    counter: ChipCounter,
    bit_signs: &[f32],
) -> Result<(), WaveformSynthesisError> {
    let first = counter.bit_index_at(0);
    let last = counter.bit_index_at(block_spec.block_samples() - 1);
    if first.min(last) < 0 {
        return Err(invalid_code_phase(state));
    }
    let required = first.max(last).saturating_add(1) as usize;
    if bit_signs.len() < required {
        return Err(WaveformSynthesisError::InsufficientBitSigns {
            required,
            actual: bit_signs.len(),
        });
    }
    Ok(())
}

fn invalid_code_phase(state: &SignalBlockState) -> WaveformSynthesisError {
    WaveformSynthesisError::InvalidCodePhase {
        code_phase_chips: state.code_phase_chips,
    }
}

fn modulate(
    block_spec: BlockSpec,
    assignment: L1CaAssignment,
    state: &SignalBlockState,
    counter: ChipCounter,
    carrier_hz: f64,
    data_sign: impl Fn(i64) -> f32,
    out: &mut [Complex32],
) {
    let carrier_step_cycles = carrier_hz / block_spec.sample_rate_hz().get() as f64;

    for (sample_index, sample) in out.iter_mut().enumerate() {
        let whole_chips = counter.whole_chips_at(sample_index);
        let chip_index = whole_chips.rem_euclid(L1CA_CODE_CHIPS as i64) as usize;
        let carrier_phase_cycles =
            state.carrier_phase_cycles + (sample_index as f64 * carrier_step_cycles);
        let carrier_phase_radians = carrier_phase_cycles.rem_euclid(1.0) * TAU;
        let carrier = Complex32::new(
            carrier_phase_radians.cos() as f32,
            carrier_phase_radians.sin() as f32,
        );
        let code_sign = data_sign(whole_chips) * l1ca_chip(assignment, chip_index);

        *sample = carrier * (state.amplitude * code_sign);
    }
}

#[cfg(test)]
mod tests {
    use klingsor_domain::{
        Constellation, RfChannelSpec, SampleRateHz, SatelliteId, SignalCode, SignalSpec,
    };

    use super::*;
    use crate::{CodeSynthesisInput, WaveformSynthesizer};

    const L1_HZ: f64 = 1_575_420_000.0;
    const SAMPLE_RATE_HZ: u64 = 5_000_000;
    const GPS: SatelliteId = SatelliteId::new(Constellation::Gps, 7);

    /// Synthesizes at zero IF and zero carrier phase, so the real part is `data * chip`.
    fn synthesize(
        samples: usize,
        doppler_hz: f64,
        code_phase_chips: f64,
        input: L1CaSynthesisInput,
    ) -> Result<Vec<f32>, WaveformSynthesisError> {
        synthesize_at(SAMPLE_RATE_HZ, samples, doppler_hz, code_phase_chips, input)
    }

    fn synthesize_at(
        sample_rate_hz: u64,
        samples: usize,
        doppler_hz: f64,
        code_phase_chips: f64,
        input: L1CaSynthesisInput,
    ) -> Result<Vec<f32>, WaveformSynthesisError> {
        let block_spec =
            BlockSpec::new(SampleRateHz::new(sample_rate_hz).unwrap(), samples).unwrap();
        let rf_channel = RfChannelSpec::new(L1_HZ + doppler_hz).unwrap();
        let state = SignalBlockState {
            doppler_hz,
            code_phase_chips,
            carrier_phase_cycles: 0.0,
            amplitude: 1.0,
        };
        let mut out = vec![Complex32::new(0.0, 0.0); samples];
        WaveformSynthesizer::new(block_spec, rf_channel).synthesize_block(
            &SignalSpec::new(GPS, SignalCode::L1CA),
            &state,
            &CodeSynthesisInput::L1Ca(input),
            &mut out,
        )?;
        Ok(out.iter().map(|sample| sample.re).collect())
    }

    fn lnav_bits(initial_code_epoch_in_bit: u8, bit_signs: &[f32]) -> L1CaSynthesisInput {
        L1CaSynthesisInput::LnavBits {
            initial_code_epoch_in_bit,
            bit_signs: bit_signs.to_vec(),
        }
    }

    #[test]
    fn chips_and_bits_follow_the_doppler_scaled_code_rate() {
        // 65 ms from 1/3 chip past chip 1000 of the last code epoch in a bit.
        const SAMPLES: usize = 325_000;
        const START_THIRDS: i128 = (19 * 1023 + 1000) * 3 + 1;
        let bit_signs = [1.0, -1.0, -1.0, 1.0, -1.0];
        let assignment = L1CaAssignment::for_satellite(GPS).unwrap();

        // Doppler of -1, 0, and +1 times f_L1 / 2^15 (about 48 kHz). The chip
        // count is evaluated exactly in units of 1 / (3 * 2^15 * f_s) chip.
        for direction in [-1_i128, 0, 1] {
            let out = synthesize(
                SAMPLES,
                direction as f64 * L1_HZ / 32_768.0,
                1_000.0 + 1.0 / 3.0,
                lnav_bits(19, &bit_signs),
            )
            .unwrap();

            let units_per_third = 32_768 * i128::from(SAMPLE_RATE_HZ);
            let units_per_sample = 3 * 1_023_000 * (32_768 + direction);
            for (index, &actual) in out.iter().enumerate() {
                let units = START_THIRDS * units_per_third + index as i128 * units_per_sample;
                let chips = (units / (3 * units_per_third)) as usize;
                let expected = bit_signs[chips / 20_460] * l1ca_chip(assignment, chips % 1023);
                assert_eq!(actual, expected, "direction {direction}, sample {index}");
            }
        }
    }

    #[test]
    fn edges_on_a_sample_are_exact_at_zero_doppler() {
        // At 4 MHz every bit edge falls on a sample, such as 240_000 for the third.
        const SAMPLES: usize = 250_000;
        let bit_signs = [1.0, -1.0, 1.0, -1.0];
        let assignment = L1CaAssignment::for_satellite(GPS).unwrap();
        let out = synthesize_at(4_000_000, SAMPLES, 0.0, 0.0, lnav_bits(0, &bit_signs)).unwrap();

        for (index, &actual) in out.iter().enumerate() {
            let chips = index * 1_023 / 4_000;
            let expected = bit_signs[chips / 20_460] * l1ca_chip(assignment, chips % 1023);
            assert_eq!(actual, expected, "sample {index}");
        }
    }

    #[test]
    fn code_phase_just_below_a_bit_edge_stays_in_the_bit() {
        // Added to 19 code epochs, this phase rounds up to a full bit.
        let code_phase_chips = 1_022.999_999_999_999;
        assert_eq!(19.0 * 1_023.0 + code_phase_chips, 20_460.0);
        let assignment = L1CaAssignment::for_satellite(GPS).unwrap();

        // One of the two signs differs from the sample of the next bit.
        for sign in [-1.0, 1.0] {
            let out = synthesize(2, 0.0, code_phase_chips, lnav_bits(19, &[sign, 1.0])).unwrap();
            assert_eq!(
                out,
                [sign * l1ca_chip(assignment, 1022), l1ca_chip(assignment, 0)]
            );
        }
    }

    #[test]
    fn constant_input_scales_every_sample() {
        let plus = synthesize(5_000, 1_000.0, 3.5, L1CaSynthesisInput::Constant(1.0)).unwrap();
        let minus = synthesize(5_000, 1_000.0, 3.5, L1CaSynthesisInput::Constant(-1.0)).unwrap();
        let bits = synthesize(5_000, 1_000.0, 3.5, lnav_bits(0, &[-1.0])).unwrap();

        assert!(plus.iter().zip(&minus).all(|(a, b)| *a == -*b));
        assert_eq!(minus, bits);
    }

    #[test]
    fn full_code_phase_at_the_last_epoch_starts_in_the_second_bit() {
        let constant = synthesize(100, 0.0, 0.0, L1CaSynthesisInput::Constant(1.0)).unwrap();
        assert_eq!(
            synthesize(100, 0.0, 1023.0, lnav_bits(19, &[-1.0, 1.0])).unwrap(),
            constant
        );
    }

    #[test]
    fn rejects_bit_signs_ending_before_the_last_sample() {
        // 5 samples per microsecond; the bit edge is at sample 5000 from epoch 19.
        assert!(synthesize(5_000, 0.0, 0.0, lnav_bits(19, &[1.0])).is_ok());
        assert_eq!(
            synthesize(5_001, 0.0, 0.0, lnav_bits(19, &[1.0])),
            Err(WaveformSynthesisError::InsufficientBitSigns {
                required: 2,
                actual: 1
            })
        );
        assert_eq!(
            synthesize(1, 0.0, 0.0, lnav_bits(0, &[])),
            Err(WaveformSynthesisError::InsufficientBitSigns {
                required: 1,
                actual: 0
            })
        );
    }

    #[test]
    fn rejects_code_epoch_outside_a_bit() {
        assert_eq!(
            synthesize(1, 0.0, 0.0, lnav_bits(20, &[1.0, 1.0])),
            Err(WaveformSynthesisError::InitialCodeEpochOutOfRange {
                initial_code_epoch_in_bit: 20
            })
        );
    }

    #[test]
    fn rejects_code_phase_without_a_chip_or_bit() {
        assert_eq!(
            synthesize(1, 0.0, -0.5, lnav_bits(0, &[1.0])),
            Err(WaveformSynthesisError::InvalidCodePhase {
                code_phase_chips: -0.5
            })
        );
        for input in [L1CaSynthesisInput::Constant(1.0), lnav_bits(0, &[1.0])] {
            assert!(matches!(
                synthesize(1, 0.0, f64::NAN, input),
                Err(WaveformSynthesisError::InvalidCodePhase { .. })
            ));
        }
    }
}
