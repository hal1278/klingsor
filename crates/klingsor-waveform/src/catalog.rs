use klingsor_domain::{SignalCode, SignalSpec};

use crate::WaveformSynthesisError;

/// Nominal parameters needed by L1 C/A synthesis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NominalSignalParameters {
    pub carrier_hz: f64,
    pub code_rate_chips_per_second: f64,
}

pub(crate) fn lookup_nominal_parameters(
    spec: &SignalSpec,
) -> Result<NominalSignalParameters, WaveformSynthesisError> {
    match spec.code {
        SignalCode::L1CA => Ok(NominalSignalParameters {
            carrier_hz: 1_575_420_000.0,
            code_rate_chips_per_second: 1_023_000.0,
        }),
    }
}
