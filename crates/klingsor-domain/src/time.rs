/// GPS time value represented as nanoseconds from this crate's GPST epoch.
///
/// The epoch origin is intentionally not interpreted by `klingsor-domain`; higher
/// layers own config parsing and scenario semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GpstTime {
    nanoseconds_since_epoch: i128,
}

impl GpstTime {
    /// Creates a GPST time value from nanoseconds relative to the GPST epoch.
    #[must_use]
    pub const fn from_nanoseconds_since_epoch(nanoseconds_since_epoch: i128) -> Self {
        Self {
            nanoseconds_since_epoch,
        }
    }

    /// Returns nanoseconds relative to the GPST epoch.
    #[must_use]
    pub const fn nanoseconds_since_epoch(self) -> i128 {
        self.nanoseconds_since_epoch
    }
}

/// Duration in GPST nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GpstDuration {
    nanoseconds: i128,
}

impl GpstDuration {
    /// Creates a duration from nanoseconds.
    #[must_use]
    pub const fn from_nanoseconds(nanoseconds: i128) -> Self {
        Self { nanoseconds }
    }

    /// Returns the duration in nanoseconds.
    #[must_use]
    pub const fn nanoseconds(self) -> i128 {
        self.nanoseconds
    }
}
