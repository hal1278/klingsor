use klingsor_domain::{SignalCode, SignalSpec};

use crate::l1ca::L1CA_CODE_CHIPS;
use crate::WaveformSynthesisError;

/// Nominal parameters of a signal at the satellite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NominalSignalParameters {
    pub carrier_hz: f64,
    pub code_rate_chips_per_second: f64,
    /// Primary code length; a whole number of code periods fits in one second.
    pub code_length_chips: usize,
}

/// Looks up the nominal parameters of `spec`.
pub fn lookup_nominal_parameters(
    spec: &SignalSpec,
) -> Result<NominalSignalParameters, WaveformSynthesisError> {
    match spec.code {
        SignalCode::L1CA => Ok(NominalSignalParameters {
            carrier_hz: 1_575_420_000.0,
            code_rate_chips_per_second: 1_023_000.0,
            code_length_chips: L1CA_CODE_CHIPS,
        }),
    }
}
