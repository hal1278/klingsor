use core::fmt;
use std::sync::Arc;

use klingsor_domain::{
    BlockEpoch, BlockSpec, GpstTime, SatelliteId, SignalBlockState, SignalCode, SignalSpec,
};
use klingsor_nav::lnav::LnavEncodingError;
use klingsor_nav::{BroadcastNavigationData, EphemerisSelectionError};

use crate::catalog;
use crate::code_input::CodeSynthesisInput;
use crate::l1ca::LnavBitSource;

/// Live object that supplies the code synthesis input of every signal for each block.
#[derive(Debug, Clone)]
pub struct CodeSynthesisInputProvider {
    block_spec: BlockSpec,
    navigation: Option<Arc<BroadcastNavigationData>>,
    lnav_sources: Vec<LnavBitSource>,
}

impl CodeSynthesisInputProvider {
    /// Creates a provider for `signals` in dense order.
    ///
    /// Without `navigation` every signal is unmodulated. With it, every satellite
    /// must have at least one record.
    pub fn new(
        signals: &[SignalSpec],
        navigation: Option<Arc<BroadcastNavigationData>>,
        block_spec: BlockSpec,
    ) -> Result<Self, CodeSynthesisInputError> {
        let mut lnav_sources = Vec::with_capacity(signals.len());
        for signal in signals {
            match signal.code {
                SignalCode::L1CA => {
                    let sat = signal.satellite;
                    if let Some(navigation) = &navigation {
                        if navigation.lnav_ephemerides_for(sat).is_empty() {
                            return Err(EphemerisSelectionError::NoRecord { sat }.into());
                        }
                    }
                    lnav_sources.push(LnavBitSource::new(sat));
                }
            }
        }
        Ok(Self {
            block_spec,
            navigation,
            lnav_sources,
        })
    }

    /// Writes the input of every signal for one block into `out`.
    ///
    /// All slices are in the dense order given at construction. `tx_times` holds
    /// the SV transmission time of the first sample, which must represent the same
    /// instant as `code_phase_chips`; it is required with navigation data.
    ///
    /// Passing the same `out` for every block reuses its storage.
    pub fn fill_block_inputs(
        &mut self,
        _epoch: BlockEpoch,
        states: &[SignalBlockState],
        tx_times: &[Option<GpstTime>],
        out: &mut [CodeSynthesisInput],
    ) -> Result<(), CodeSynthesisInputError> {
        let expected = self.lnav_sources.len();
        for (buffer, actual) in [
            ("states", states.len()),
            ("tx_times", tx_times.len()),
            ("out", out.len()),
        ] {
            if actual != expected {
                return Err(CodeSynthesisInputError::BufferLengthMismatch {
                    buffer,
                    expected,
                    actual,
                });
            }
        }

        let Some(navigation) = &self.navigation else {
            out.fill(CodeSynthesisInput::default());
            return Ok(());
        };
        let parameters = catalog::lookup_nominal_parameters(SignalCode::L1CA);
        for (((source, state), tx_time), input) in self
            .lnav_sources
            .iter_mut()
            .zip(states)
            .zip(tx_times)
            .zip(out)
        {
            let CodeSynthesisInput::L1Ca(input) = input;
            source.fill(
                navigation,
                self.block_spec,
                parameters,
                state,
                *tx_time,
                input,
            )?;
        }
        Ok(())
    }
}

/// Error returned by [`CodeSynthesisInputProvider`].
#[derive(Debug, Clone, PartialEq)]
pub enum CodeSynthesisInputError {
    /// Every slice must hold one element per signal.
    BufferLengthMismatch {
        buffer: &'static str,
        expected: usize,
        actual: usize,
    },
    /// Data modulation needs the SV transmission time.
    MissingTransmissionTime { satellite: SatelliteId },
    /// Code phase must lie in `[0, 1023]` chips.
    InvalidCodePhase {
        satellite: SatelliteId,
        code_phase_chips: f64,
    },
    /// The magnitude of Doppler must be below the nominal carrier frequency.
    InvalidDoppler {
        satellite: SatelliteId,
        doppler_hz: f64,
    },
    /// Code phase and SV transmission time do not represent the same instant.
    CodePhaseTimeMismatch {
        satellite: SatelliteId,
        code_phase_chips: f64,
        /// Code phase of the transmission time minus `code_phase_chips`.
        residual_chips: f64,
    },
    /// No ephemeris can be transmitted in a frame covered by the block.
    EphemerisSelection { source: EphemerisSelectionError },
    /// The selected ephemeris cannot be encoded as LNAV.
    LnavEncoding { source: LnavEncodingError },
}

impl fmt::Display for CodeSynthesisInputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferLengthMismatch {
                buffer,
                expected,
                actual,
            } => write!(
                f,
                "`{buffer}` length mismatch: expected {expected}, got {actual}"
            ),
            Self::MissingTransmissionTime { satellite } => write!(
                f,
                "{:?} PRN {}: data modulation needs the SV transmission time",
                satellite.constellation, satellite.number
            ),
            Self::InvalidCodePhase {
                satellite,
                code_phase_chips,
            } => write!(
                f,
                "{:?} PRN {}: code phase is outside [0, 1023] chips: {code_phase_chips}",
                satellite.constellation, satellite.number
            ),
            Self::InvalidDoppler {
                satellite,
                doppler_hz,
            } => write!(
                f,
                "{:?} PRN {}: invalid Doppler: {doppler_hz} Hz",
                satellite.constellation, satellite.number
            ),
            Self::CodePhaseTimeMismatch {
                satellite,
                code_phase_chips,
                residual_chips,
            } => write!(
                f,
                "{:?} PRN {}: code phase {code_phase_chips} differs from the SV transmission time by {residual_chips} chips",
                satellite.constellation, satellite.number
            ),
            Self::EphemerisSelection { source } => {
                write!(f, "ephemeris selection failed: {source}")
            }
            Self::LnavEncoding { source } => write!(f, "LNAV encoding failed: {source}"),
        }
    }
}

impl std::error::Error for CodeSynthesisInputError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::EphemerisSelection { source } => Some(source),
            Self::LnavEncoding { source } => Some(source),
            _ => None,
        }
    }
}

impl From<EphemerisSelectionError> for CodeSynthesisInputError {
    fn from(source: EphemerisSelectionError) -> Self {
        Self::EphemerisSelection { source }
    }
}

impl From<LnavEncodingError> for CodeSynthesisInputError {
    fn from(source: LnavEncodingError) -> Self {
        Self::LnavEncoding { source }
    }
}
