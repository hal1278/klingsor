use core::f64::consts::TAU;

use klingsor_domain::{BlockSpec, SignalBlockState};
use num_complex::Complex32;

use crate::l1ca::assignment::L1CaAssignment;
use crate::l1ca::code::{l1ca_chip, L1CA_CODE_CHIPS};

/// Synthesizes one L1 C/A block at the given IF carrier frequency.
pub(crate) fn synthesize_block(
    block_spec: BlockSpec,
    assignment: L1CaAssignment,
    state: &SignalBlockState,
    carrier_hz: f64,
    code_rate_chips_per_second: f64,
    out: &mut [Complex32],
) {
    let sample_rate_hz = block_spec.sample_rate_hz().get() as f64;
    let carrier_step_cycles = carrier_hz / sample_rate_hz;
    let code_step_chips = code_rate_chips_per_second / sample_rate_hz;
    let amplitude = state.amplitude;

    for (sample_index, sample) in out.iter_mut().enumerate() {
        let code_phase = state.code_phase_chips + (sample_index as f64 * code_step_chips);
        // `rem_euclid` may round up to the divisor itself, so wrap the index again.
        let chip_index =
            (code_phase.rem_euclid(L1CA_CODE_CHIPS as f64).floor() as usize) % L1CA_CODE_CHIPS;
        let carrier_phase_cycles =
            state.carrier_phase_cycles + (sample_index as f64 * carrier_step_cycles);
        let carrier_phase_radians = carrier_phase_cycles.rem_euclid(1.0) * TAU;
        let carrier = Complex32::new(
            carrier_phase_radians.cos() as f32,
            carrier_phase_radians.sin() as f32,
        );

        *sample = carrier * (amplitude * l1ca_chip(assignment, chip_index));
    }
}
