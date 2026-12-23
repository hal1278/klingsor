use core::fmt;

use klingsor_domain::{GpstTime, ATTOSECONDS_PER_SECOND, SECONDS_PER_WEEK};

pub(crate) struct WeekTowDisplay(pub(crate) GpstTime);

impl fmt::Display for WeekTowDisplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.to_week_tow() {
            Some((week, tow)) => {
                let as_val = tow.as_attoseconds();
                let whole_s = as_val / ATTOSECONDS_PER_SECOND;
                let rem_as = as_val % ATTOSECONDS_PER_SECOND;
                if rem_as == 0 {
                    write!(f, "week {week}, tow {whole_s} s")
                } else {
                    write!(f, "week {week}, tow {whole_s}.{rem_as:018} s")
                }
            }
            None => write!(f, "{} as", self.0.attoseconds_since_epoch()),
        }
    }
}

pub(crate) const HALF_WEEK_SECONDS: i64 = SECONDS_PER_WEEK / 2;
const FULL_WEEK_AS: u128 = (SECONDS_PER_WEEK as u128) * (ATTOSECONDS_PER_SECOND as u128);
const HALF_WEEK_AS: u128 = (HALF_WEEK_SECONDS as u128) * (ATTOSECONDS_PER_SECOND as u128);

/// Resolves `time` by integer GPS weeks so that `|result - reference| <= 302_400 s`,
/// matching MRTKLIB `adjweek` across week boundaries.
#[must_use]
pub fn adjust_week(time: GpstTime, reference: GpstTime) -> Option<GpstTime> {
    let diff = time.checked_duration_since(reference)?;
    let raw = diff.as_attoseconds();
    let mag = raw.unsigned_abs();
    if mag <= HALF_WEEK_AS {
        return Some(time);
    }

    let weeks = (mag - HALF_WEEK_AS - 1) / FULL_WEEK_AS + 1;
    let shift = weeks.checked_mul(FULL_WEEK_AS)?;
    let adjusted = if raw > 0 {
        time.attoseconds_since_epoch().checked_sub_unsigned(shift)?
    } else {
        time.attoseconds_since_epoch().checked_add_unsigned(shift)?
    };
    Some(GpstTime::from_attoseconds_since_epoch(adjusted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use klingsor_domain::GpstDuration;

    #[test]
    fn adjust_week_resolves_cross_week_rollovers() {
        let toe_start = GpstTime::from_week_seconds(2347, 0.0).unwrap();
        let unadjusted_prev = GpstTime::from_week_seconds(2347, 604_740.0).unwrap();
        assert_eq!(
            adjust_week(unadjusted_prev, toe_start),
            Some(toe_start - GpstDuration::from_seconds(60))
        );

        let toe_end = GpstTime::from_week_seconds(2347, 604_740.0).unwrap();
        let unadjusted_next = GpstTime::from_week_seconds(2347, 60.0).unwrap();
        assert_eq!(
            adjust_week(unadjusted_next, toe_end),
            Some(toe_end + GpstDuration::from_seconds(120))
        );

        let already_adjusted = GpstTime::from_week_seconds(2347, -60.0).unwrap();
        assert_eq!(
            adjust_week(already_adjusted, toe_start),
            Some(already_adjusted)
        );
    }

    #[test]
    fn adjust_week_handles_exact_half_week_multi_week_and_overflow() {
        let reference = GpstTime::from_week_seconds(2347, 100_000.0).unwrap();
        let half_week = GpstDuration::from_seconds(HALF_WEEK_SECONDS);
        let one_as = GpstDuration::from_attoseconds(1);
        let full_week = GpstDuration::from_seconds(SECONDS_PER_WEEK);

        let plus_half = reference + half_week;
        let minus_half = reference - half_week;
        assert_eq!(adjust_week(plus_half, reference), Some(plus_half));
        assert_eq!(adjust_week(minus_half, reference), Some(minus_half));

        let plus_over = plus_half + one_as;
        let minus_over = minus_half - one_as;
        assert_eq!(
            adjust_week(plus_over, reference),
            Some(plus_over - full_week)
        );
        assert_eq!(
            adjust_week(minus_over, reference),
            Some(minus_over + full_week)
        );

        let far_future = reference + GpstDuration::from_seconds(10_000 * SECONDS_PER_WEEK + 123);
        let far_past = reference - GpstDuration::from_seconds(10_000 * SECONDS_PER_WEEK + 456);
        assert_eq!(
            adjust_week(far_future, reference),
            Some(reference + GpstDuration::from_seconds(123))
        );
        assert_eq!(
            adjust_week(far_past, reference),
            Some(reference - GpstDuration::from_seconds(456))
        );

        let min_t = GpstTime::from_attoseconds_since_epoch(i128::MIN);
        let max_t = GpstTime::from_attoseconds_since_epoch(i128::MAX);
        let zero = GpstTime::from_attoseconds_since_epoch(0);

        assert_eq!(adjust_week(min_t, max_t), None);
        assert_eq!(adjust_week(max_t, min_t), None);
        let min_adjusted = adjust_week(min_t, zero).unwrap();
        let min_diff = min_adjusted.checked_duration_since(zero).unwrap();
        assert!(min_diff >= -half_week && min_diff <= half_week);
        let max_adjusted = adjust_week(max_t, zero).unwrap();
        let max_diff = max_adjusted.checked_duration_since(zero).unwrap();
        assert!(max_diff >= -half_week && max_diff <= half_week);
    }

    #[test]
    fn week_tow_display_preserves_exact_integer_and_sub_second_attoseconds() {
        assert_eq!(
            WeekTowDisplay(GpstTime::from_week_seconds(2427, 273_600.0).unwrap()).to_string(),
            "week 2427, tow 273600 s"
        );
        let just_before_week_boundary = GpstTime::from_seconds_since_epoch(SECONDS_PER_WEEK)
            - GpstDuration::from_attoseconds(1);
        assert_eq!(
            WeekTowDisplay(just_before_week_boundary).to_string(),
            "week 0, tow 604799.999999999999999999 s"
        );
        assert_eq!(
            WeekTowDisplay(GpstTime::from_attoseconds_since_epoch(-1)).to_string(),
            "-1 as"
        );
    }
}
