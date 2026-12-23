use klingsor_domain::{BlockSpec, SignalBlockState};

use crate::catalog::NominalSignalParameters;
use crate::l1ca::code::L1CA_CODE_CHIPS;

/// Code periods in one 20 ms LNAV bit (IS-GPS-200 3.3.3).
pub(crate) const CODE_EPOCHS_PER_LNAV_BIT: u8 = 20;
pub(crate) const CHIPS_PER_LNAV_BIT: i64 = CODE_EPOCHS_PER_LNAV_BIT as i64 * L1CA_CODE_CHIPS as i64;

/// Received chip count over one block, starting from the first chip of the LNAV
/// bit in which the block begins.
///
/// The PRN chip and the LNAV bit are both derived from this count, so code
/// epochs and bit edges always coincide.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChipCounter {
    start_chips: f64,
    chips_per_sample: f64,
}

impl ChipCounter {
    pub(crate) fn new(
        block_spec: BlockSpec,
        parameters: NominalSignalParameters,
        state: &SignalBlockState,
        initial_code_epoch_in_bit: u8,
    ) -> Self {
        let received_code_rate = parameters.code_rate_chips_per_second
            * (1.0 + state.doppler_hz / parameters.carrier_hz);
        let epoch_chips = f64::from(initial_code_epoch_in_bit) * L1CA_CODE_CHIPS as f64;
        Self {
            start_chips: epoch_chips + state.code_phase_chips,
            chips_per_sample: received_code_rate / block_spec.sample_rate_hz().get() as f64,
        }
    }

    /// Returns the number of whole chips elapsed at `sample_index`.
    pub(crate) fn whole_chips_at(self, sample_index: usize) -> i64 {
        (self.start_chips + sample_index as f64 * self.chips_per_sample).floor() as i64
    }

    /// Returns the LNAV bit at `sample_index`, relative to the bit in which the block begins.
    pub(crate) fn bit_index_at(self, sample_index: usize) -> i64 {
        self.whole_chips_at(sample_index)
            .div_euclid(CHIPS_PER_LNAV_BIT)
    }
}
