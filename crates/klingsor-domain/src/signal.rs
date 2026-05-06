/// GNSS constellation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Constellation {
    /// GPS constellation.
    Gps,
    /// QZSS constellation.
    Qzss,
}

/// Satellite identity scoped by constellation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SatelliteId {
    pub constellation: Constellation,
    pub number: u16,
}

impl SatelliteId {
    /// Creates a satellite identity.
    #[must_use]
    pub const fn new(constellation: Constellation, number: u16) -> Self {
        Self {
            constellation,
            number,
        }
    }
}

/// GNSS signal code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SignalCode {
    /// L1 C/A.
    L1CA,
}

/// Static signal identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SignalSpec {
    pub satellite: SatelliteId,
    pub code: SignalCode,
}

impl SignalSpec {
    /// Creates a static signal identity.
    #[must_use]
    pub const fn new(satellite: SatelliteId, code: SignalCode) -> Self {
        Self { satellite, code }
    }
}

/// Generic block-granularity receive state for one signal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignalBlockState {
    pub doppler_hz: f64,
    pub code_phase_chips: f64,
    pub carrier_phase_cycles: f64,
    pub amplitude: f32,
}

impl SignalBlockState {
    /// Creates generic signal block state.
    #[must_use]
    pub const fn new(
        doppler_hz: f64,
        code_phase_chips: f64,
        carrier_phase_cycles: f64,
        amplitude: f32,
    ) -> Self {
        Self {
            doppler_hz,
            code_phase_chips,
            carrier_phase_cycles,
            amplitude,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_spec_represents_gps_l1ca() {
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Gps, 1), SignalCode::L1CA);

        assert_eq!(spec.satellite.constellation, Constellation::Gps);
        assert_eq!(spec.satellite.number, 1);
        assert_eq!(spec.code, SignalCode::L1CA);
    }

    #[test]
    fn signal_spec_represents_qzss_l1ca() {
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Qzss, 1), SignalCode::L1CA);

        assert_eq!(spec.satellite.constellation, Constellation::Qzss);
        assert_eq!(spec.satellite.number, 1);
        assert_eq!(spec.code, SignalCode::L1CA);
    }

    #[test]
    fn signal_block_state_contains_only_generic_non_signal_code_specific_fields() {
        let state = SignalBlockState::new(125.0, 42.5, 0.25, 0.75);

        assert_eq!(state.doppler_hz, 125.0);
        assert_eq!(state.code_phase_chips, 42.5);
        assert_eq!(state.carrier_phase_cycles, 0.25);
        assert_eq!(state.amplitude, 0.75);
    }
}
