use klingsor_domain::{
    BlockSpec, GpstDuration, GpstTime, SatelliteId, SignalBlockState, ATTOSECONDS_PER_SECOND,
};
use klingsor_nav::lnav::{frame_start_lnav, select_lnav_ephemeris, LnavFrame, LNAV_FRAME_BITS};
use klingsor_nav::{BroadcastNavigationData, EphemerisSelectionError};

use crate::catalog::NominalSignalParameters;
use crate::code_input::L1CaSynthesisInput;
use crate::code_input_provider::CodeSynthesisInputError;
use crate::l1ca::chip_counter::{ChipCounter, CHIPS_PER_LNAV_BIT, CODE_EPOCHS_PER_LNAV_BIT};
use crate::l1ca::code::L1CA_CODE_CHIPS;

const CODE_EPOCH_ATTOSECONDS: i128 = ATTOSECONDS_PER_SECOND / 1_000;
const LNAV_BIT_ATTOSECONDS: i128 = CODE_EPOCHS_PER_LNAV_BIT as i128 * CODE_EPOCH_ATTOSECONDS;
const LNAV_FRAME_DURATION: GpstDuration =
    GpstDuration::from_attoseconds(LNAV_FRAME_BITS as i128 * LNAV_BIT_ATTOSECONDS);

/// Largest difference between the code phase and the transmission time (about
/// 1 ns) that is attributed to rounding.
const MAX_CODE_PHASE_RESIDUAL_CHIPS: f64 = 1e-3;

/// Source of the LNAV bits transmitted by one satellite.
#[derive(Debug, Clone)]
pub(crate) struct LnavBitSource {
    satellite: SatelliteId,
    /// The current frame and, near its end, the next one.
    frames: [Option<LnavFrame>; 2],
}

impl LnavBitSource {
    pub(crate) const fn new(satellite: SatelliteId) -> Self {
        Self {
            satellite,
            frames: [None, None],
        }
    }

    /// Writes the bits covering one block into `out`, reusing its storage.
    ///
    /// One more bit follows unless it begins a frame that cannot be generated.
    pub(crate) fn fill(
        &mut self,
        navigation: &BroadcastNavigationData,
        block_spec: BlockSpec,
        parameters: NominalSignalParameters,
        state: &SignalBlockState,
        tx_time: Option<GpstTime>,
        out: &mut L1CaSynthesisInput,
    ) -> Result<(), CodeSynthesisInputError> {
        let tx_time = tx_time.ok_or(CodeSynthesisInputError::MissingTransmissionTime {
            satellite: self.satellite,
        })?;
        // At or below -f_L1 the received code would stand still or run backwards.
        if state.doppler_hz.is_nan() || state.doppler_hz.abs() >= parameters.carrier_hz {
            return Err(CodeSynthesisInputError::InvalidDoppler {
                satellite: self.satellite,
                doppler_hz: state.doppler_hz,
            });
        }
        let code_epoch = self.code_epoch(state.code_phase_chips, tx_time)?;
        let epochs_per_bit = i128::from(CODE_EPOCHS_PER_LNAV_BIT);
        let epoch_in_bit = code_epoch.rem_euclid(epochs_per_bit) as u8;
        let first_bit_start = code_epoch
            .div_euclid(epochs_per_bit)
            .checked_mul(LNAV_BIT_ATTOSECONDS)
            .map(GpstTime::from_attoseconds_since_epoch)
            .ok_or(EphemerisSelectionError::TimeOutOfRange { time: tx_time })?;

        let counter = ChipCounter::new(block_spec, parameters, state, epoch_in_bit);
        let last_bit = counter.bit_index_at(block_spec.block_samples() - 1) as usize;
        let bit_signs = reset(out, epoch_in_bit);
        bit_signs.reserve(max_bits(block_spec, parameters));
        self.push_bit_signs(navigation, first_bit_start, last_bit + 1, bit_signs)
    }

    /// Returns the code epoch, counted from the GPST epoch, to which
    /// `code_phase_chips` is relative.
    ///
    /// Near an epoch boundary, rounding can put the code phase and `tx_time` on
    /// different sides of it. The code phase selects the transmitted chip, so the
    /// epoch is chosen to agree with the code phase.
    fn code_epoch(
        &self,
        code_phase_chips: f64,
        tx_time: GpstTime,
    ) -> Result<i128, CodeSynthesisInputError> {
        let code_length = L1CA_CODE_CHIPS as f64;
        // The upper limit is included because reducing a phase modulo the code
        // length can round up to it.
        if !(0.0..=code_length).contains(&code_phase_chips) {
            return Err(CodeSynthesisInputError::InvalidCodePhase {
                satellite: self.satellite,
                code_phase_chips,
            });
        }

        let time = tx_time.attoseconds_since_epoch();
        let phase_of_time = time.rem_euclid(CODE_EPOCH_ATTOSECONDS) as f64
            / CODE_EPOCH_ATTOSECONDS as f64
            * code_length;
        let difference = phase_of_time - code_phase_chips;
        let epoch_offset = (difference / code_length).round();
        let residual_chips = difference - epoch_offset * code_length;
        if residual_chips.abs() > MAX_CODE_PHASE_RESIDUAL_CHIPS {
            return Err(CodeSynthesisInputError::CodePhaseTimeMismatch {
                satellite: self.satellite,
                code_phase_chips,
                residual_chips,
            });
        }
        Ok(time.div_euclid(CODE_EPOCH_ATTOSECONDS) + epoch_offset as i128)
    }

    /// Appends `required_bits` bits and, where its frame is available, one more.
    fn push_bit_signs(
        &mut self,
        navigation: &BroadcastNavigationData,
        first_bit_start: GpstTime,
        required_bits: usize,
        bit_signs: &mut Vec<f32>,
    ) -> Result<(), CodeSynthesisInputError> {
        let mut frame_start =
            frame_start_lnav(first_bit_start).ok_or(EphemerisSelectionError::TimeOutOfRange {
                time: first_bit_start,
            })?;
        let mut bit_index =
            ((first_bit_start - frame_start).as_attoseconds() / LNAV_BIT_ATTOSECONDS) as usize;

        let bit_count = required_bits + 1;
        while bit_signs.len() < bit_count {
            let frame = match self.frame(navigation, frame_start) {
                Ok(frame) => frame,
                Err(_) if bit_signs.len() >= required_bits => break,
                Err(error) => return Err(error),
            };
            let end = LNAV_FRAME_BITS.min(bit_index + bit_count - bit_signs.len());
            bit_signs
                .extend((bit_index..end).map(|index| if frame.bit(index) { -1.0 } else { 1.0 }));
            bit_index = 0;
            frame_start = frame_start + LNAV_FRAME_DURATION;
        }
        Ok(())
    }

    /// Returns the frame starting at `frame_start`, replacing the older cached one if needed.
    fn frame(
        &mut self,
        navigation: &BroadcastNavigationData,
        frame_start: GpstTime,
    ) -> Result<&LnavFrame, CodeSynthesisInputError> {
        let starts = self
            .frames
            .each_ref()
            .map(|frame| frame.as_ref().map(LnavFrame::start));
        let slot = match starts.iter().position(|&start| start == Some(frame_start)) {
            Some(slot) => slot,
            None => {
                let ephemeris = select_lnav_ephemeris(navigation, self.satellite, frame_start)?;
                let slot = usize::from(starts[1] < starts[0]);
                self.frames[slot] = Some(LnavFrame::encode(ephemeris, frame_start)?);
                slot
            }
        };
        Ok(self.frames[slot].as_ref().expect("slot holds the frame"))
    }
}

/// Upper limit of the bits written per block for any accepted state.
///
/// Doppler below the carrier frequency keeps the code rate below twice the
/// nominal rate. The block can begin up to one full bit after the start of the
/// first bit, and one bit follows the last sample.
fn max_bits(block_spec: BlockSpec, parameters: NominalSignalParameters) -> usize {
    let block_chips =
        block_spec.block_samples() as f64 * 2.0 * parameters.code_rate_chips_per_second
            / block_spec.sample_rate_hz().get() as f64;
    (block_chips / CHIPS_PER_LNAV_BIT as f64) as usize + 3
}

/// Makes `out` an empty LNAV bit sequence and returns its sign buffer.
fn reset(out: &mut L1CaSynthesisInput, epoch_in_bit: u8) -> &mut Vec<f32> {
    if matches!(out, L1CaSynthesisInput::Constant(_)) {
        *out = L1CaSynthesisInput::LnavBits {
            initial_code_epoch_in_bit: epoch_in_bit,
            bit_signs: Vec::new(),
        };
    }
    match out {
        L1CaSynthesisInput::LnavBits {
            initial_code_epoch_in_bit,
            bit_signs,
        } => {
            *initial_code_epoch_in_bit = epoch_in_bit;
            bit_signs.clear();
            bit_signs
        }
        L1CaSynthesisInput::Constant(_) => unreachable!("replaced above"),
    }
}
