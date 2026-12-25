//! Text forms of GPST instants and durations, converted without floating point.

use klingsor_domain::{GpstCalendarTime, GpstDuration, GpstTime, ATTOSECONDS_PER_SECOND};

const ATTOSECOND_DIGITS: usize = 18;

/// Parses `YYYY-MM-DDTHH:MM:SS[.fraction] GPST`.
pub(crate) fn parse_start_time(text: &str) -> Result<GpstTime, String> {
    let malformed = || format!("expected `YYYY-MM-DDTHH:MM:SS[.fraction] GPST`, got `{text}`");

    let timestamp = text.strip_suffix(" GPST").ok_or_else(malformed)?;
    let (whole, fraction) = split_fraction(timestamp).ok_or_else(malformed)?;
    let layout_matches = whole.len() == 19
        && whole.bytes().enumerate().all(|(i, byte)| match i {
            4 | 7 => byte == b'-',
            10 => byte == b'T',
            13 | 16 => byte == b':',
            _ => byte.is_ascii_digit(),
        });
    if !layout_matches {
        return Err(malformed());
    }

    let two_digits = |at: usize| whole[at..at + 2].parse::<u8>().map_err(|_| malformed());
    GpstTime::from_calendar_time(GpstCalendarTime {
        year: whole[..4].parse().map_err(|_| malformed())?,
        month: two_digits(5)?,
        day: two_digits(8)?,
        hour: two_digits(11)?,
        minute: two_digits(14)?,
        second: two_digits(17)?,
        attosecond: fraction,
    })
    .map_err(|error| error.to_string())
}

/// Parses decimal seconds with an `s` suffix, such as `90s` or `0.001s`.
pub(crate) fn parse_duration(text: &str) -> Result<GpstDuration, String> {
    let malformed = || format!("expected seconds such as `90s` or `0.5s`, got `{text}`");

    let seconds = text.strip_suffix('s').ok_or_else(malformed)?;
    let (whole, fraction) = split_fraction(seconds).ok_or_else(malformed)?;
    if !is_digits(whole) {
        return Err(malformed());
    }
    whole
        .parse::<i128>()
        .ok()
        .and_then(|whole| whole.checked_mul(ATTOSECONDS_PER_SECOND))
        .and_then(|whole| whole.checked_add(i128::from(fraction)))
        .map(GpstDuration::from_attoseconds)
        .ok_or_else(|| format!("duration is out of range: `{text}`"))
}

/// Splits an optional decimal fraction off, returning it in attoseconds.
fn split_fraction(text: &str) -> Option<(&str, u64)> {
    let Some((whole, digits)) = text.split_once('.') else {
        return Some((text, 0));
    };
    if !is_digits(digits) || digits.len() > ATTOSECOND_DIGITS {
        return None;
    }
    let attoseconds = format!("{digits:0<ATTOSECOND_DIGITS$}").parse().ok()?;
    Some((whole, attoseconds))
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Formats a parsed start time; `None` outside the calendar range.
pub(crate) fn format_start_time(time: GpstTime) -> Option<String> {
    let calendar = time.to_calendar_time()?;
    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{} GPST",
        calendar.year,
        calendar.month,
        calendar.day,
        calendar.hour,
        calendar.minute,
        calendar.second,
        format_fraction(u128::from(calendar.attosecond)),
    ))
}

/// Formats a non-negative duration.
pub(crate) fn format_duration(duration: GpstDuration) -> String {
    let attoseconds = duration.as_attoseconds().unsigned_abs();
    let per_second = ATTOSECONDS_PER_SECOND.unsigned_abs();
    format!(
        "{}{}s",
        attoseconds / per_second,
        format_fraction(attoseconds % per_second)
    )
}

fn format_fraction(attoseconds: u128) -> String {
    if attoseconds == 0 {
        return String::new();
    }
    let digits = format!("{attoseconds:0ATTOSECOND_DIGITS$}");
    format!(".{}", digits.trim_end_matches('0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-01-01 is 16 797 days after 1980-01-06.
    const NEW_YEAR_2026_S: i64 = 16_797 * 86_400;

    #[test]
    fn start_time_is_exact_to_the_attosecond() {
        assert_eq!(
            parse_start_time("2026-01-01T00:00:00 GPST"),
            Ok(GpstTime::from_seconds_since_epoch(NEW_YEAR_2026_S))
        );
        let time = parse_start_time("2026-01-01T00:00:00.000000000000000001 GPST").unwrap();
        assert_eq!(
            time.attoseconds_since_epoch(),
            i128::from(NEW_YEAR_2026_S) * ATTOSECONDS_PER_SECOND + 1
        );
        assert_eq!(
            format_start_time(time).unwrap(),
            "2026-01-01T00:00:00.000000000000000001 GPST"
        );
    }

    #[test]
    fn start_time_rejects_other_forms() {
        for text in [
            "2026-01-01T00:00:00",
            "2026-01-01T00:00:00 UTC",
            "2026-01-01T00:00:00Z",
            "2026-01-01 00:00:00 GPST",
            "2026-1-1T00:00:00 GPST",
            "+026-01-01T00:00:00 GPST",
            "2026-02-29T00:00:00 GPST",
            "2026-01-01T24:00:00 GPST",
            "2026-01-01T00:00:00. GPST",
            "2026-01-01T00:00:00.0000000000000000001 GPST",
        ] {
            assert!(parse_start_time(text).is_err(), "{text}");
        }
    }

    #[test]
    fn duration_is_exact_to_the_attosecond() {
        assert_eq!(parse_duration("90s"), Ok(GpstDuration::from_seconds(90)));
        assert_eq!(
            parse_duration("0.001s"),
            Ok(GpstDuration::from_milliseconds(1))
        );
        assert_eq!(
            parse_duration("90.000000000000000001s"),
            Ok(GpstDuration::from_attoseconds(
                90 * ATTOSECONDS_PER_SECOND + 1
            ))
        );
        assert_eq!(
            format_duration(GpstDuration::from_milliseconds(1_500)),
            "1.5s"
        );
    }

    #[test]
    fn duration_rejects_other_forms() {
        for text in [
            "90",
            "90 s",
            "-1s",
            "+1s",
            "1e3s",
            "90ms",
            ".5s",
            "1.s",
            "0.0000000000000000001s",
            "999999999999999999999999999999s",
        ] {
            assert!(parse_duration(text).is_err(), "{text}");
        }
    }
}
