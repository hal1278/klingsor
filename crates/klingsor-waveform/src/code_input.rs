/// Code-specific input for synthesizing one signal block.
#[derive(Debug, Clone, PartialEq)]
pub enum CodeSynthesisInput {
    L1Ca(L1CaSynthesisInput),
}

impl Default for CodeSynthesisInput {
    /// Returns an input without data modulation (`+1.0`).
    fn default() -> Self {
        Self::L1Ca(L1CaSynthesisInput::Constant(1.0))
    }
}

/// Data modulation of one L1 C/A block.
#[derive(Debug, Clone, PartialEq)]
pub enum L1CaSynthesisInput {
    /// One data sign for the whole block.
    Constant(f32),
    /// Consecutive 20 ms LNAV bits.
    LnavBits {
        /// Code epoch (`0..20`) within the first bit to which `code_phase_chips` is relative.
        initial_code_epoch_in_bit: u8,
        /// Bit signs (`+1.0` for logic 0) from the bit containing that code
        /// epoch, covering at least the last sample of the block.
        bit_signs: Vec<f32>,
    },
}
