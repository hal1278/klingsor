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

    /// Returns whether `number` lies in the constellation's PRN range
    /// (GPS `1..=32`, QZSS `193..=202`).
    #[must_use]
    pub const fn is_valid(self) -> bool {
        match self.constellation {
            Constellation::Gps => matches!(self.number, 1..=32),
            Constellation::Qzss => matches!(self.number, 193..=202),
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
///
/// The default value is an all-zero state, which contributes no signal.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SignalBlockState {
    pub doppler_hz: f64,
    pub code_phase_chips: f64,
    pub carrier_phase_cycles: f64,
    pub amplitude: f32,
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
        let spec = SignalSpec::new(SatelliteId::new(Constellation::Qzss, 193), SignalCode::L1CA);

        assert_eq!(spec.satellite.constellation, Constellation::Qzss);
        assert_eq!(spec.satellite.number, 193);
        assert_eq!(spec.code, SignalCode::L1CA);
    }

    #[test]
    fn satellite_id_is_valid_checks_constellation_prn_ranges() {
        for prn in [1, 32] {
            assert!(SatelliteId::new(Constellation::Gps, prn).is_valid());
        }
        for prn in [0, 33, 193] {
            assert!(!SatelliteId::new(Constellation::Gps, prn).is_valid());
        }
        for prn in [193, 202] {
            assert!(SatelliteId::new(Constellation::Qzss, prn).is_valid());
        }
        for prn in [0, 1, 192, 203] {
            assert!(!SatelliteId::new(Constellation::Qzss, prn).is_valid());
        }
    }

    #[test]
    fn signal_block_state_contains_only_generic_non_signal_code_specific_fields() {
        let state = SignalBlockState {
            doppler_hz: 125.0,
            code_phase_chips: 42.5,
            carrier_phase_cycles: 0.25,
            amplitude: 0.75,
        };

        assert_eq!(state.doppler_hz, 125.0);
        assert_eq!(state.code_phase_chips, 42.5);
        assert_eq!(state.carrier_phase_cycles, 0.25);
        assert_eq!(state.amplitude, 0.75);
    }
}
