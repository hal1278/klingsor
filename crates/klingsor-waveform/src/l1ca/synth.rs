use core::f64::consts::TAU;

use num_complex::Complex32;
use klingsor_domain::{BlockSpec, SignalBlockState, SignalSpec};

use crate::catalog::NominalSignalParameters;
use crate::l1ca::assignment::L1CaAssignment;
use crate::l1ca::code::{generate_l1ca_code, L1CA_CODE_CHIPS};
use crate::WaveformSynthesisError;

pub(crate) fn synthesize_block(
    block_spec: BlockSpec,
    spec: &SignalSpec,
    state: &SignalBlockState,
    parameters: NominalSignalParameters,
    out: &mut [Complex32],
) -> Result<(), WaveformSynthesisError> {
    let assignment = L1CaAssignment::for_signal_spec(spec)?;
    let code = generate_l1ca_code(assignment);
    let sample_rate_hz = block_spec.sample_rate_hz().get() as f64;
    let carrier_step_cycles = (parameters.carrier_hz + state.doppler_hz) / sample_rate_hz;
    let code_step_chips = parameters.code_rate_chips_per_second / sample_rate_hz;
    let amplitude = state.amplitude;

    for (sample_index, sample) in out.iter_mut().enumerate() {
        let code_phase = state.code_phase_chips + (sample_index as f64 * code_step_chips);
        let code_index = code_phase.rem_euclid(L1CA_CODE_CHIPS as f64).floor() as usize;
        let carrier_phase_cycles =
            state.carrier_phase_cycles + (sample_index as f64 * carrier_step_cycles);
        let carrier_phase_radians = carrier_phase_cycles.rem_euclid(1.0) * TAU;
        let carrier = Complex32::new(
            carrier_phase_radians.cos() as f32,
            carrier_phase_radians.sin() as f32,
        );

        *sample = carrier * (amplitude * code[code_index]);
    }

    Ok(())
}
