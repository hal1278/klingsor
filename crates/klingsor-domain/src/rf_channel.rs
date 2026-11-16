use core::fmt;

/// Run-level output RF channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RfChannelSpec {
    lo_frequency_hz: f64,
}

impl RfChannelSpec {
    /// Creates an RF channel specification, rejecting non-finite or
    /// non-positive local oscillator frequencies.
    pub fn new(lo_frequency_hz: f64) -> Result<Self, RfChannelSpecError> {
        if !lo_frequency_hz.is_finite() {
            return Err(RfChannelSpecError::NonFiniteLoFrequency { lo_frequency_hz });
        }
        if lo_frequency_hz <= 0.0 {
            return Err(RfChannelSpecError::NonPositiveLoFrequency { lo_frequency_hz });
        }

        Ok(Self { lo_frequency_hz })
    }

    /// Returns the local oscillator frequency in Hz.
    #[must_use]
    pub const fn lo_frequency_hz(self) -> f64 {
        self.lo_frequency_hz
    }
}

/// Error returned when constructing [`RfChannelSpec`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RfChannelSpecError {
    /// LO frequency must be finite.
    NonFiniteLoFrequency { lo_frequency_hz: f64 },
    /// LO frequency must be strictly positive.
    NonPositiveLoFrequency { lo_frequency_hz: f64 },
}

impl fmt::Display for RfChannelSpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFiniteLoFrequency { lo_frequency_hz } => {
                write!(f, "LO frequency must be finite: {lo_frequency_hz}")
            }
            Self::NonPositiveLoFrequency { lo_frequency_hz } => {
                write!(f, "LO frequency must be positive: {lo_frequency_hz}")
            }
        }
    }
}

impl std::error::Error for RfChannelSpecError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rf_channel_spec_accepts_finite_positive_lo_frequency() {
        let spec = RfChannelSpec::new(1_575_420_000.0).unwrap();

        assert_eq!(spec.lo_frequency_hz(), 1_575_420_000.0);
    }

    #[test]
    fn rf_channel_spec_rejects_non_finite_lo_frequency() {
        assert!(matches!(
            RfChannelSpec::new(f64::NAN),
            Err(RfChannelSpecError::NonFiniteLoFrequency { .. })
        ));
        assert_eq!(
            RfChannelSpec::new(f64::INFINITY),
            Err(RfChannelSpecError::NonFiniteLoFrequency {
                lo_frequency_hz: f64::INFINITY
            })
        );
    }

    #[test]
    fn rf_channel_spec_rejects_zero_and_negative_lo_frequency() {
        assert_eq!(
            RfChannelSpec::new(0.0),
            Err(RfChannelSpecError::NonPositiveLoFrequency {
                lo_frequency_hz: 0.0
            })
        );
        assert_eq!(
            RfChannelSpec::new(-1.0),
            Err(RfChannelSpecError::NonPositiveLoFrequency {
                lo_frequency_hz: -1.0
            })
        );
    }
}
