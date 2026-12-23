use core::fmt;
use core::ops::{Add, Neg, Sub};

pub const ATTOSECONDS_PER_SECOND: i128 = 1_000_000_000_000_000_000;
pub const SECONDS_PER_WEEK: i64 = 604_800;

const ATTOSECONDS_PER_MILLISECOND: i128 = 1_000_000_000_000_000;
const ATTOSECONDS_PER_NANOSECOND: i128 = 1_000_000_000;
const SECONDS_PER_DAY: i64 = 86_400;
const ATTOSECONDS_PER_WEEK: i128 = (SECONDS_PER_WEEK as i128) * ATTOSECONDS_PER_SECOND;
const MAX_WHOLE_SECONDS: i128 = i128::MAX / ATTOSECONDS_PER_SECOND;
/// Days from Unix epoch (`1970-01-01`) to GPST epoch (`1980-01-06`).
const GPST_EPOCH_UNIX_DAYS: i64 = 3_657;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GpstCalendarTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// Sub-second remainder in `[0, 10^18)` attoseconds (exact, unrounded).
    pub attosecond: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GpstTimeConversionError {
    InvalidCalendarDate {
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
        attosecond: u64,
    },
    NonFiniteTow {
        tow_seconds: f64,
    },
    OutOfRange,
}

impl fmt::Display for GpstTimeConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCalendarDate {
                year,
                month,
                day,
                hour,
                minute,
                second,
                attosecond,
            } => write!(
                f,
                "invalid GPST calendar timestamp: {year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} (+{attosecond} as)"
            ),
            Self::NonFiniteTow { tow_seconds } => {
                write!(f, "GPST time of week must be finite: {tow_seconds}")
            }
            Self::OutOfRange => write!(f, "GPST time conversion out of range"),
        }
    }
}

impl std::error::Error for GpstTimeConversionError {}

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
/// The epoch origin is `1980-01-06T00:00:00 GPST` (continuous GPS week 0, TOW 0).
/// Calendar and week/TOW representations live here without leap-second tables or
/// text formatting; conversions to other time scales (UTC, TT, UT1) belong in
/// higher layers.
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

    /// Converts a Gregorian calendar timestamp in GPST (zero sub-second remainder) to [`GpstTime`].
    pub fn from_calendar(
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
    ) -> Result<Self, GpstTimeConversionError> {
        Self::from_calendar_time(GpstCalendarTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
            attosecond: 0,
        })
    }

    /// Converts a Gregorian [`GpstCalendarTime`] (including exact attosecond remainder) to [`GpstTime`].
    pub fn from_calendar_time(calendar: GpstCalendarTime) -> Result<Self, GpstTimeConversionError> {
        let GpstCalendarTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
            attosecond,
        } = calendar;
        let invalid = || GpstTimeConversionError::InvalidCalendarDate {
            year,
            month,
            day,
            hour,
            minute,
            second,
            attosecond,
        };

        if !(1..=12).contains(&month)
            || hour >= 24
            || minute >= 60
            || second >= 60
            || i128::from(attosecond) >= ATTOSECONDS_PER_SECOND
        {
            return Err(invalid());
        }
        let max_day = days_in_month(year, month);
        if day < 1 || day > max_day {
            return Err(invalid());
        }

        let days_since_gpst_epoch = days_from_civil(year, month, day) - GPST_EPOCH_UNIX_DAYS;
        let whole_seconds = i128::from(days_since_gpst_epoch)
            .checked_mul(i128::from(SECONDS_PER_DAY))
            .and_then(|s| s.checked_add(i128::from(hour) * 3_600))
            .and_then(|s| s.checked_add(i128::from(minute) * 60))
            .and_then(|s| s.checked_add(i128::from(second)))
            .ok_or(GpstTimeConversionError::OutOfRange)?;
        let attoseconds_since_epoch = whole_seconds
            .checked_mul(ATTOSECONDS_PER_SECOND)
            .and_then(|a| a.checked_add(i128::from(attosecond)))
            .ok_or(GpstTimeConversionError::OutOfRange)?;

        Ok(Self {
            attoseconds_since_epoch,
        })
    }

    /// Decomposes this [`GpstTime`] into a Gregorian [`GpstCalendarTime`] with exact unrounded attoseconds.
    ///
    /// Supports pre-epoch times (`< 1980-01-06T00:00:00 GPST`). Returns `None` only if the
    /// resulting calendar year overflows `i32`.
    #[must_use]
    pub fn to_calendar_time(self) -> Option<GpstCalendarTime> {
        let whole_seconds = self
            .attoseconds_since_epoch
            .div_euclid(ATTOSECONDS_PER_SECOND);
        let attosecond = self
            .attoseconds_since_epoch
            .rem_euclid(ATTOSECONDS_PER_SECOND) as u64;

        let days_since_gpst_epoch =
            i64::try_from(whole_seconds.div_euclid(i128::from(SECONDS_PER_DAY))).ok()?;
        let sec_of_day = whole_seconds.rem_euclid(i128::from(SECONDS_PER_DAY)) as u32;
        let days_since_unix_epoch = days_since_gpst_epoch.checked_add(GPST_EPOCH_UNIX_DAYS)?;
        let (year, month, day) = civil_from_days(days_since_unix_epoch)?;

        let hour = (sec_of_day / 3_600) as u8;
        let minute = ((sec_of_day % 3_600) / 60) as u8;
        let second = (sec_of_day % 60) as u8;

        Some(GpstCalendarTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
            attosecond,
        })
    }

    /// Converts a continuous GPS week and seconds-of-week offset to [`GpstTime`].
    ///
    /// `tow_seconds` may lie outside `[0, 604800)` (for example, negative RINEX
    /// transmission times referring to the previous week).
    pub fn from_week_seconds(week: u32, tow_seconds: f64) -> Result<Self, GpstTimeConversionError> {
        if !tow_seconds.is_finite() {
            return Err(GpstTimeConversionError::NonFiniteTow { tow_seconds });
        }
        let week_start_seconds = i64::from(week)
            .checked_mul(SECONDS_PER_WEEK)
            .ok_or(GpstTimeConversionError::OutOfRange)?;
        let week_start = Self::from_seconds_since_epoch(week_start_seconds);
        let offset = GpstDuration::try_from_seconds_f64(tow_seconds)
            .map_err(|_| GpstTimeConversionError::OutOfRange)?;

        week_start
            .checked_add(offset)
            .ok_or(GpstTimeConversionError::OutOfRange)
    }

    /// Decomposes a non-negative [`GpstTime`] into `(continuous_gps_week, tow)`.
    ///
    /// Returns `None` if `self` precedes `1980-01-06T00:00:00 GPST` or the week exceeds `u32::MAX`.
    #[must_use]
    pub fn to_week_tow(self) -> Option<(u32, GpstDuration)> {
        if self.attoseconds_since_epoch < 0 {
            return None;
        }
        let week = self.attoseconds_since_epoch / ATTOSECONDS_PER_WEEK;
        let rem = self.attoseconds_since_epoch % ATTOSECONDS_PER_WEEK;
        let week = u32::try_from(week).ok()?;
        Some((week, GpstDuration::from_attoseconds(rem)))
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

const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Howard Hinnant's civil-to-days algorithm: days since `1970-01-01`.
const fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = (year as i64) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + (day as i64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Howard Hinnant's days-to-civil algorithm: inverse of [`days_from_civil`].
fn civil_from_days(days_since_unix_epoch: i64) -> Option<(i32, u8, u8)> {
    let z = days_since_unix_epoch.checked_add(719_468)?;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = i32::try_from(y + i64::from(m <= 2)).ok()?;
    Some((year, m as u8, d as u8))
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

    #[test]
    fn gpst_epoch_maps_to_zero_and_round_trips() {
        let epoch = GpstTime::from_calendar(1980, 1, 6, 0, 0, 0).unwrap();
        assert_eq!(epoch, GpstTime::from_seconds_since_epoch(0));
        assert_eq!(epoch.to_week_tow(), Some((0, GpstDuration::ZERO)));
        assert_eq!(
            epoch.to_calendar_time(),
            Some(GpstCalendarTime {
                year: 1980,
                month: 1,
                day: 6,
                hour: 0,
                minute: 0,
                second: 0,
                attosecond: 0,
            })
        );
    }

    #[test]
    fn known_calendar_dates_match_gps_week_tow_and_round_trip() {
        let cases = [
            // First 10-bit rollover (week 1024, tow 0)
            ((1999, 8, 22, 0, 0, 0), 1024, 0),
            // Second 10-bit rollover (week 2048, tow 0)
            ((2019, 4, 7, 0, 0, 0), 2048, 0),
            // 2025-01-01 00:00:00 GPST (Wednesday -> week 2347, tow 259200 s)
            ((2025, 1, 1, 0, 0, 0), 2347, 259_200),
            // Week boundary: Saturday 23:59:59 -> Sunday 00:00:00
            ((2026, 7, 11, 23, 59, 59), 2426, SECONDS_PER_WEEK - 1),
            ((2026, 7, 12, 0, 0, 0), 2427, 0),
        ];

        for ((year, month, day, hour, minute, second), expected_week, expected_tow_s) in cases {
            let t = GpstTime::from_calendar(year, month, day, hour, minute, second).unwrap();
            assert_eq!(
                t.to_week_tow(),
                Some((expected_week, GpstDuration::from_seconds(expected_tow_s)))
            );
            assert_eq!(
                GpstTime::from_week_seconds(expected_week, expected_tow_s as f64).unwrap(),
                t
            );
            assert_eq!(
                t.to_calendar_time(),
                Some(GpstCalendarTime {
                    year,
                    month,
                    day,
                    hour,
                    minute,
                    second,
                    attosecond: 0,
                })
            );
        }
    }

    #[test]
    fn calendar_round_trip_preserves_exact_unrounded_attoseconds() {
        let samples = [
            GpstCalendarTime {
                year: 2026,
                month: 7,
                day: 15,
                hour: 4,
                minute: 0,
                second: 0,
                attosecond: 1,
            },
            GpstCalendarTime {
                year: 2024,
                month: 2,
                day: 29,
                hour: 23,
                minute: 59,
                second: 59,
                attosecond: (ATTOSECONDS_PER_SECOND - 1) as u64,
            },
            GpstCalendarTime {
                year: 2000,
                month: 2,
                day: 29,
                hour: 12,
                minute: 34,
                second: 56,
                attosecond: 999_500_000_000_000_000,
            },
            // Week rollover boundary with sub-second remainder
            GpstCalendarTime {
                year: 2026,
                month: 7,
                day: 11,
                hour: 23,
                minute: 59,
                second: 59,
                attosecond: 999_999_999_999_999_999,
            },
        ];

        for cal in samples {
            let t = GpstTime::from_calendar_time(cal).unwrap();
            assert_eq!(t.to_calendar_time(), Some(cal));
        }

        // Adding 1 attosecond across a week boundary rolls to the next week cleanly.
        let before = GpstTime::from_calendar_time(samples[3]).unwrap();
        let after = before + GpstDuration::from_attoseconds(1);
        assert_eq!(after.to_week_tow(), Some((2427, GpstDuration::ZERO)));
        assert_eq!(
            after.to_calendar_time(),
            Some(GpstCalendarTime {
                year: 2026,
                month: 7,
                day: 12,
                hour: 0,
                minute: 0,
                second: 0,
                attosecond: 0,
            })
        );
    }

    #[test]
    fn pre_epoch_times_round_trip_calendar_and_reject_week_tow() {
        let one_as_before = GpstTime::from_attoseconds_since_epoch(-1);
        assert_eq!(one_as_before.to_week_tow(), None);
        let cal = one_as_before.to_calendar_time().unwrap();
        assert_eq!(
            cal,
            GpstCalendarTime {
                year: 1980,
                month: 1,
                day: 5,
                hour: 23,
                minute: 59,
                second: 59,
                attosecond: (ATTOSECONDS_PER_SECOND - 1) as u64,
            }
        );
        assert_eq!(GpstTime::from_calendar_time(cal).unwrap(), one_as_before);

        let unix_epoch = GpstTime::from_calendar(1970, 1, 1, 0, 0, 0).unwrap();
        assert_eq!(unix_epoch.to_week_tow(), None);
        assert_eq!(
            unix_epoch.to_calendar_time(),
            Some(GpstCalendarTime {
                year: 1970,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0,
                attosecond: 0,
            })
        );
    }

    #[test]
    fn calendar_validation_handles_leap_years_and_invalid_components() {
        for (y, m, d) in [(2000, 2, 29), (2024, 2, 29), (2024, 3, 1)] {
            let t = GpstTime::from_calendar(y, m, d, 0, 0, 0).unwrap();
            let cal = t.to_calendar_time().unwrap();
            assert_eq!((cal.year, cal.month, cal.day), (y, m, d));
        }

        // Leap day + 1 day -> March 1; non-leap Feb 28 + 1 day -> March 1.
        let feb29_2024 = GpstTime::from_calendar(2024, 2, 29, 0, 0, 0).unwrap();
        assert_eq!(
            feb29_2024 + GpstDuration::from_seconds(SECONDS_PER_DAY),
            GpstTime::from_calendar(2024, 3, 1, 0, 0, 0).unwrap()
        );
        let feb28_2100 = GpstTime::from_calendar(2100, 2, 28, 0, 0, 0).unwrap();
        assert_eq!(
            feb28_2100 + GpstDuration::from_seconds(SECONDS_PER_DAY),
            GpstTime::from_calendar(2100, 3, 1, 0, 0, 0).unwrap()
        );

        assert!(GpstTime::from_calendar(2023, 2, 29, 0, 0, 0).is_err());
        assert!(GpstTime::from_calendar(2100, 2, 29, 0, 0, 0).is_err());
        assert!(GpstTime::from_calendar(2025, 4, 31, 0, 0, 0).is_err());
        assert!(GpstTime::from_calendar(2025, 0, 1, 0, 0, 0).is_err());
        assert!(GpstTime::from_calendar(2025, 13, 1, 0, 0, 0).is_err());
        assert!(GpstTime::from_calendar(2025, 1, 1, 24, 0, 0).is_err());
        assert!(GpstTime::from_calendar(2025, 1, 1, 0, 60, 0).is_err());
        assert!(GpstTime::from_calendar(2025, 1, 1, 0, 0, 60).is_err());
        assert!(GpstTime::from_calendar_time(GpstCalendarTime {
            year: 2025,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            attosecond: ATTOSECONDS_PER_SECOND as u64,
        })
        .is_err());
    }

    #[test]
    fn week_seconds_supports_negative_and_next_week_offsets() {
        let week_start = GpstTime::from_week_seconds(2347, 0.0).unwrap();
        let before = GpstTime::from_week_seconds(2347, -60.0).unwrap();
        assert_eq!(week_start - before, GpstDuration::from_seconds(60));

        let after = GpstTime::from_week_seconds(2347, 604_860.0).unwrap();
        assert_eq!(after - week_start, GpstDuration::from_seconds(604_860));

        assert!(matches!(
            GpstTime::from_week_seconds(2347, f64::NAN),
            Err(GpstTimeConversionError::NonFiniteTow { .. })
        ));
        for non_finite in [f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                GpstTime::from_week_seconds(2347, non_finite),
                Err(GpstTimeConversionError::NonFiniteTow { tow_seconds })
                    if tow_seconds == non_finite
            ));
        }
        for out_of_range in [1e25, -1e25] {
            assert_eq!(
                GpstTime::from_week_seconds(2347, out_of_range),
                Err(GpstTimeConversionError::OutOfRange)
            );
        }
    }

    #[test]
    fn calendar_handles_year_zero_negative_years_and_extreme_bounds() {
        for (y, m, d) in [(0, 2, 29), (-1, 2, 28), (-400, 2, 29), (-4, 12, 31)] {
            let t = GpstTime::from_calendar(y, m, d, 12, 30, 45).unwrap();
            assert_eq!(t.to_week_tow(), None);
            assert_eq!(
                t.to_calendar_time(),
                Some(GpstCalendarTime {
                    year: y,
                    month: m,
                    day: d,
                    hour: 12,
                    minute: 30,
                    second: 45,
                    attosecond: 0,
                })
            );
        }
        assert!(GpstTime::from_calendar(-1, 2, 29, 0, 0, 0).is_err());

        for (y, m, d) in [(i32::MIN, 1, 1), (i32::MAX, 12, 31)] {
            let t = GpstTime::from_calendar(y, m, d, 0, 0, 0).unwrap();
            assert_eq!(
                t.to_calendar_time(),
                Some(GpstCalendarTime {
                    year: y,
                    month: m,
                    day: d,
                    hour: 0,
                    minute: 0,
                    second: 0,
                    attosecond: 0,
                })
            );
        }

        assert_eq!(
            GpstTime::from_attoseconds_since_epoch(i128::MIN).to_calendar_time(),
            None
        );
        assert_eq!(
            GpstTime::from_attoseconds_since_epoch(i128::MAX).to_calendar_time(),
            None
        );
    }

    #[test]
    fn week_tow_enforces_u32_week_bounds() {
        let last_week_end = (u128::from(u32::MAX) + 1) * (ATTOSECONDS_PER_WEEK as u128) - 1;
        let last = GpstTime::from_attoseconds_since_epoch(last_week_end as i128);
        assert_eq!(
            last.to_week_tow(),
            Some((
                u32::MAX,
                GpstDuration::from_attoseconds(ATTOSECONDS_PER_WEEK - 1)
            ))
        );

        let first_unrepresentable =
            GpstTime::from_attoseconds_since_epoch((last_week_end + 1) as i128);
        assert_eq!(first_unrepresentable.to_week_tow(), None);
    }
}
