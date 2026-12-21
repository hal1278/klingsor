use core::fmt;
use core::ops::{Add, Neg, Sub};

pub(crate) const ATTOSECONDS_PER_SECOND: i128 = 1_000_000_000_000_000_000;
const ATTOSECONDS_PER_MILLISECOND: i128 = 1_000_000_000_000_000;
const ATTOSECONDS_PER_NANOSECOND: i128 = 1_000_000_000;
const MAX_WHOLE_SECONDS: i128 = i128::MAX / ATTOSECONDS_PER_SECOND;

/// Error returned when converting a floating-point duration into [`GpstDuration`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GpstDurationError {
    /// Floating-point seconds value must be finite.
    NonFinite { value: f64 },
    /// Duration exceeds the representable [`GpstDuration`] range.
    OutOfRange { value: f64 },
}

impl fmt::Display for GpstDurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite { value } => {
                write!(f, "GPST duration seconds must be finite: {value}")
            }
            Self::OutOfRange { value } => {
                write!(f, "GPST duration seconds out of range: {value}")
            }
        }
    }
}

impl std::error::Error for GpstDurationError {}

/// Absolute GPS time epoch represented internally at attosecond ($10^{-18}$ s) resolution.
///
/// The epoch origin is intentionally not interpreted by `klingsor-domain`; higher
/// layers own config parsing and scenario semantics.
///
/// Direct conversion to `f64` seconds is intentionally omitted to avoid silent
/// precision loss on absolute epochs. Compute an exact [`GpstDuration`] via
/// subtraction before converting a relative offset to `f64` seconds.
///
/// The `Add<GpstDuration>` and `Sub` operators panic on overflow; callers needing
/// fallible behavior should use the `checked_*` methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GpstTime {
    attoseconds_since_epoch: i128,
}

impl GpstTime {
    /// Creates a GPST time value from attoseconds relative to the GPST epoch.
    #[must_use]
    pub const fn from_attoseconds_since_epoch(attoseconds_since_epoch: i128) -> Self {
        Self {
            attoseconds_since_epoch,
        }
    }

    /// Creates a GPST time value from integer seconds relative to the GPST epoch.
    #[must_use]
    pub const fn from_seconds_since_epoch(seconds: i64) -> Self {
        Self {
            attoseconds_since_epoch: (seconds as i128) * ATTOSECONDS_PER_SECOND,
        }
    }

    /// Creates a GPST time value from integer milliseconds relative to the GPST epoch.
    #[must_use]
    pub const fn from_milliseconds_since_epoch(milliseconds: i64) -> Self {
        Self {
            attoseconds_since_epoch: (milliseconds as i128) * ATTOSECONDS_PER_MILLISECOND,
        }
    }

    /// Creates a GPST time value from integer nanoseconds relative to the GPST epoch.
    #[must_use]
    pub const fn from_nanoseconds_since_epoch(nanoseconds: i64) -> Self {
        Self {
            attoseconds_since_epoch: (nanoseconds as i128) * ATTOSECONDS_PER_NANOSECOND,
        }
    }

    /// Returns attoseconds relative to the GPST epoch.
    #[must_use]
    pub const fn attoseconds_since_epoch(self) -> i128 {
        self.attoseconds_since_epoch
    }

    /// Computes `self - other` as an exact [`GpstDuration`], returning `None` on overflow.
    #[must_use]
    pub const fn checked_duration_since(self, other: Self) -> Option<GpstDuration> {
        match self
            .attoseconds_since_epoch
            .checked_sub(other.attoseconds_since_epoch)
        {
            Some(attoseconds) => Some(GpstDuration { attoseconds }),
            None => None,
        }
    }

    /// Adds a [`GpstDuration`] to this epoch, returning `None` on overflow.
    #[must_use]
    pub const fn checked_add(self, duration: GpstDuration) -> Option<Self> {
        match self
            .attoseconds_since_epoch
            .checked_add(duration.attoseconds)
        {
            Some(attoseconds_since_epoch) => Some(Self {
                attoseconds_since_epoch,
            }),
            None => None,
        }
    }

    /// Subtracts a [`GpstDuration`] from this epoch, returning `None` on overflow.
    #[must_use]
    pub const fn checked_sub(self, duration: GpstDuration) -> Option<Self> {
        match self
            .attoseconds_since_epoch
            .checked_sub(duration.attoseconds)
        {
            Some(attoseconds_since_epoch) => Some(Self {
                attoseconds_since_epoch,
            }),
            None => None,
        }
    }
}

impl Sub<GpstTime> for GpstTime {
    type Output = GpstDuration;

    fn sub(self, rhs: GpstTime) -> Self::Output {
        self.checked_duration_since(rhs)
            .expect("GpstTime subtraction overflow")
    }
}

impl Add<GpstDuration> for GpstTime {
    type Output = GpstTime;

    fn add(self, rhs: GpstDuration) -> Self::Output {
        self.checked_add(rhs).expect("GpstTime addition overflow")
    }
}

impl Sub<GpstDuration> for GpstTime {
    type Output = GpstTime;

    fn sub(self, rhs: GpstDuration) -> Self::Output {
        self.checked_sub(rhs)
            .expect("GpstTime subtraction overflow")
    }
}

/// Signed GPST duration represented internally at attosecond ($10^{-18}$ s) resolution.
///
/// The `Add`, `Sub`, and `Neg` operators panic on overflow; callers needing
/// fallible behavior should use the `checked_*` methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GpstDuration {
    attoseconds: i128,
}

impl GpstDuration {
    /// Zero duration.
    pub const ZERO: Self = Self { attoseconds: 0 };

    /// Creates a duration from attoseconds.
    #[must_use]
    pub const fn from_attoseconds(attoseconds: i128) -> Self {
        Self { attoseconds }
    }

    /// Creates a duration from integer seconds.
    #[must_use]
    pub const fn from_seconds(seconds: i64) -> Self {
        Self {
            attoseconds: (seconds as i128) * ATTOSECONDS_PER_SECOND,
        }
    }

    /// Creates a duration from integer milliseconds.
    #[must_use]
    pub const fn from_milliseconds(milliseconds: i64) -> Self {
        Self {
            attoseconds: (milliseconds as i128) * ATTOSECONDS_PER_MILLISECOND,
        }
    }

    /// Creates a duration from integer nanoseconds.
    #[must_use]
    pub const fn from_nanoseconds(nanoseconds: i64) -> Self {
        Self {
            attoseconds: (nanoseconds as i128) * ATTOSECONDS_PER_NANOSECOND,
        }
    }

    /// Creates a duration from `f64` seconds, rejecting non-finite or out-of-range values.
    ///
    /// The conversion is approximate: the input is an IEEE 754 `f64`, and the
    /// fractional part is scaled to attoseconds and rounded, so the result is
    /// subject to `f64` representation and scaling rounding. Use the integer
    /// constructors when an exact value is required.
    pub fn try_from_seconds_f64(seconds: f64) -> Result<Self, GpstDurationError> {
        if !seconds.is_finite() {
            return Err(GpstDurationError::NonFinite { value: seconds });
        }

        let whole = seconds.trunc();
        if whole.abs() >= (MAX_WHOLE_SECONDS as f64) {
            return Err(GpstDurationError::OutOfRange { value: seconds });
        }

        let frac = seconds - whole;
        let whole_seconds = whole as i128;
        let frac_attoseconds = (frac * (ATTOSECONDS_PER_SECOND as f64)).round() as i128;

        let attoseconds = whole_seconds
            .checked_mul(ATTOSECONDS_PER_SECOND)
            .and_then(|s| s.checked_add(frac_attoseconds))
            .ok_or(GpstDurationError::OutOfRange { value: seconds })?;

        Ok(Self { attoseconds })
    }

    /// Returns the duration in attoseconds.
    #[must_use]
    pub const fn as_attoseconds(self) -> i128 {
        self.attoseconds
    }

    /// Converts this relative duration to `f64` seconds, splitting whole seconds
    /// and remainder attoseconds to preserve floating-point precision.
    #[must_use]
    pub fn as_seconds_f64(self) -> f64 {
        let whole_seconds = self.attoseconds / ATTOSECONDS_PER_SECOND;
        let rem_attoseconds = self.attoseconds % ATTOSECONDS_PER_SECOND;
        (whole_seconds as f64) + (rem_attoseconds as f64) / (ATTOSECONDS_PER_SECOND as f64)
    }

    /// Adds two durations, returning `None` on overflow.
    #[must_use]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        match self.attoseconds.checked_add(rhs.attoseconds) {
            Some(attoseconds) => Some(Self { attoseconds }),
            None => None,
        }
    }

    /// Subtracts two durations, returning `None` on overflow.
    #[must_use]
    pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
        match self.attoseconds.checked_sub(rhs.attoseconds) {
            Some(attoseconds) => Some(Self { attoseconds }),
            None => None,
        }
    }

    /// Negates this duration, returning `None` on overflow.
    #[must_use]
    pub const fn checked_neg(self) -> Option<Self> {
        match self.attoseconds.checked_neg() {
            Some(attoseconds) => Some(Self { attoseconds }),
            None => None,
        }
    }
}

impl Add<GpstDuration> for GpstDuration {
    type Output = GpstDuration;

    fn add(self, rhs: GpstDuration) -> Self::Output {
        self.checked_add(rhs)
            .expect("GpstDuration addition overflow")
    }
}

impl Sub<GpstDuration> for GpstDuration {
    type Output = GpstDuration;

    fn sub(self, rhs: GpstDuration) -> Self::Output {
        self.checked_sub(rhs)
            .expect("GpstDuration subtraction overflow")
    }
}

impl Neg for GpstDuration {
    type Output = GpstDuration;

    fn neg(self) -> Self::Output {
        self.checked_neg().expect("GpstDuration negation overflow")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_constructors_match_attosecond_scale() {
        assert_eq!(GpstDuration::ZERO.as_attoseconds(), 0);
        assert_eq!(
            GpstDuration::from_seconds(2).as_attoseconds(),
            2 * ATTOSECONDS_PER_SECOND
        );
        assert_eq!(
            GpstDuration::from_milliseconds(-5).as_attoseconds(),
            -5 * ATTOSECONDS_PER_MILLISECOND
        );
        assert_eq!(
            GpstDuration::from_nanoseconds(123).as_attoseconds(),
            123 * ATTOSECONDS_PER_NANOSECOND
        );
        assert_eq!(
            GpstTime::from_seconds_since_epoch(604_800).attoseconds_since_epoch(),
            604_800 * ATTOSECONDS_PER_SECOND
        );
        assert_eq!(
            GpstTime::from_milliseconds_since_epoch(42).attoseconds_since_epoch(),
            42 * ATTOSECONDS_PER_MILLISECOND
        );
        assert_eq!(
            GpstTime::from_nanoseconds_since_epoch(123_456_789).attoseconds_since_epoch(),
            123_456_789 * ATTOSECONDS_PER_NANOSECOND
        );
    }

    #[test]
    fn affine_time_and_duration_operations_preserve_attosecond_precision() {
        // ~46 years after GPST epoch (~1.45e9 s)
        let t0 = GpstTime::from_seconds_since_epoch(1_450_000_000);
        let dt = GpstDuration::from_attoseconds(75_123_456_789_012_345);
        let t1 = t0 + dt;

        assert_eq!(t1 - t0, dt);
        assert_eq!(t1 - dt, t0);
        assert_eq!(t0 - t1, -dt);
        assert_eq!(dt + (-dt), GpstDuration::ZERO);
    }

    #[test]
    fn duration_seconds_f64_round_trip_preserves_sub_picosecond_precision() {
        let tau = 0.075_123_456_789_012_34_f64;
        let d = GpstDuration::try_from_seconds_f64(tau).unwrap();
        assert!((d.as_seconds_f64() - tau).abs() < 1e-17);

        let neg = -1.25_f64;
        let d_neg = GpstDuration::try_from_seconds_f64(neg).unwrap();
        assert_eq!(
            d_neg.as_attoseconds(),
            -ATTOSECONDS_PER_SECOND - (ATTOSECONDS_PER_SECOND / 4)
        );
        assert_eq!(d_neg.as_seconds_f64(), neg);
    }

    #[test]
    fn duration_try_from_seconds_f64_rejects_non_finite_and_out_of_range() {
        assert!(matches!(
            GpstDuration::try_from_seconds_f64(f64::NAN),
            Err(GpstDurationError::NonFinite { value }) if value.is_nan()
        ));
        assert_eq!(
            GpstDuration::try_from_seconds_f64(f64::INFINITY),
            Err(GpstDurationError::NonFinite {
                value: f64::INFINITY
            })
        );
        assert_eq!(
            GpstDuration::try_from_seconds_f64(1e25),
            Err(GpstDurationError::OutOfRange { value: 1e25 })
        );
        assert_eq!(
            GpstDuration::try_from_seconds_f64(-1e25),
            Err(GpstDurationError::OutOfRange { value: -1e25 })
        );
    }

    #[test]
    fn checked_arithmetic_reports_overflow() {
        let max_t = GpstTime::from_attoseconds_since_epoch(i128::MAX);
        assert_eq!(max_t.checked_add(GpstDuration::from_attoseconds(1)), None);
        assert_eq!(
            GpstDuration::from_attoseconds(i128::MIN).checked_neg(),
            None
        );
    }

    #[test]
    fn duration_try_from_seconds_f64_enforces_range_limits() {
        let limit = MAX_WHOLE_SECONDS as f64;

        for sign in [1.0, -1.0] {
            let inside = sign * limit.next_down();
            let at_limit = sign * limit;
            let outside = sign * limit.next_up();

            let duration = GpstDuration::try_from_seconds_f64(inside).unwrap();
            assert_eq!(duration.as_attoseconds().signum(), sign as i128);
            assert!(duration.as_attoseconds().abs() < i128::MAX);

            assert_eq!(
                GpstDuration::try_from_seconds_f64(at_limit),
                Err(GpstDurationError::OutOfRange { value: at_limit })
            );
            assert_eq!(
                GpstDuration::try_from_seconds_f64(outside),
                Err(GpstDurationError::OutOfRange { value: outside })
            );
        }
    }

    #[test]
    fn duration_try_from_seconds_f64_rounds_fractions_symmetrically() {
        let cases: [(f64, i128); 6] = [
            (4e-19, 0),
            (5e-19, 1),
            (1e-18, 1),
            (1.5e-18, 2),
            // Largest f64 below / smallest above one second.
            (1.0_f64.next_down(), 999_999_999_999_999_872),
            (1.0_f64.next_up(), 1_000_000_000_000_000_222),
        ];
        for (seconds, attoseconds) in cases {
            assert_eq!(
                GpstDuration::try_from_seconds_f64(seconds)
                    .unwrap()
                    .as_attoseconds(),
                attoseconds,
                "positive {seconds:e}"
            );
            assert_eq!(
                GpstDuration::try_from_seconds_f64(-seconds)
                    .unwrap()
                    .as_attoseconds(),
                -attoseconds,
                "negative {seconds:e}"
            );
        }

        // Exact whole seconds convert without rounding error.
        assert_eq!(
            GpstDuration::try_from_seconds_f64(-3.0).unwrap(),
            GpstDuration::from_seconds(-3)
        );
    }

    #[test]
    fn checked_time_and_duration_operations_report_overflow() {
        let max_t = GpstTime::from_attoseconds_since_epoch(i128::MAX);
        let min_t = GpstTime::from_attoseconds_since_epoch(i128::MIN);
        let one = GpstDuration::from_attoseconds(1);
        let max_d = GpstDuration::from_attoseconds(i128::MAX);
        let min_d = GpstDuration::from_attoseconds(i128::MIN);

        // GpstTime::checked_duration_since
        assert_eq!(max_t.checked_duration_since(min_t), None);
        assert_eq!(min_t.checked_duration_since(max_t), None);
        assert_eq!(
            max_t.checked_duration_since(GpstTime::from_attoseconds_since_epoch(0)),
            Some(max_d)
        );

        // GpstTime::checked_sub
        assert_eq!(min_t.checked_sub(one), None);
        assert_eq!(max_t.checked_sub(min_d), None);
        assert_eq!(
            max_t.checked_sub(one).map(|t| t.attoseconds_since_epoch()),
            Some(i128::MAX - 1)
        );

        // GpstDuration::checked_add
        assert_eq!(max_d.checked_add(one), None);
        assert_eq!(min_d.checked_add(GpstDuration::from_attoseconds(-1)), None);
        assert_eq!(
            max_d.checked_add(min_d),
            Some(GpstDuration::from_attoseconds(-1))
        );

        // GpstDuration::checked_sub
        assert_eq!(min_d.checked_sub(one), None);
        assert_eq!(max_d.checked_sub(GpstDuration::from_attoseconds(-1)), None);
        assert_eq!(max_d.checked_sub(max_d), Some(GpstDuration::ZERO));
    }
}
