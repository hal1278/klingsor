use klingsor_domain::SignalCode;

use crate::l1ca::L1CA_CODE_CHIPS;

/// Nominal parameters of a signal at the satellite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NominalSignalParameters {
    pub carrier_hz: f64,
    pub code_rate_chips_per_second: f64,
    /// Primary code length; a whole number of code periods fits in one second.
    pub code_length_chips: usize,
}

pub const fn lookup_nominal_parameters(code: SignalCode) -> NominalSignalParameters {
    match code {
        SignalCode::L1CA => NominalSignalParameters {
            carrier_hz: 1_575_420_000.0,
            code_rate_chips_per_second: 1_023_000.0,
            code_length_chips: L1CA_CODE_CHIPS,
        },
    }
}
