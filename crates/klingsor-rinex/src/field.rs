use core::str::FromStr;

use klingsor_domain::{Constellation, GpstTime, SatelliteId};

use crate::framing::ascii_slice;
use crate::nav::RinexNavError;

/// RINEX numbers QZSS satellites `J01`..`J10`, mapped to PRN `193`..`202`.
const QZSS_PRN_OFFSET: u16 = 192;

pub(crate) fn parse_satellite_id(raw: &str, line: usize) -> Result<SatelliteId, RinexNavError> {
    let invalid = || RinexNavError::InvalidSatelliteId {
        line,
        raw: raw.to_string(),
    };
    let bytes = raw.as_bytes();
    if bytes.len() != 3 {
        return Err(invalid());
    }
    let constellation = match bytes[0] {
        b'G' => Constellation::Gps,
        b'J' => Constellation::Qzss,
        _ => return Err(invalid()),
    };
    let num: u16 = match (bytes[1], bytes[2]) {
        (b'0'..=b'9', b'0'..=b'9') => u16::from(bytes[1] - b'0') * 10 + u16::from(bytes[2] - b'0'),
        (b' ', b'0'..=b'9') => u16::from(bytes[2] - b'0'),
        _ => return Err(invalid()),
    };
    let prn = match constellation {
        Constellation::Gps => num,
        Constellation::Qzss => QZSS_PRN_OFFSET.checked_add(num).ok_or_else(invalid)?,
    };
    let sat = SatelliteId::new(constellation, prn);
    if sat.is_valid() {
        Ok(sat)
    } else {
        Err(invalid())
    }
}

pub(crate) fn parse_epoch_line_timestamp(
    line: &str,
    line_no: usize,
) -> Result<GpstTime, RinexNavError> {
    let bytes = line.as_bytes();
    if bytes.len() < 23 {
        return Err(RinexNavError::MalformedRecord {
            line: line_no,
            detail: "truncated SV / EPOCH / SV CLK line".to_string(),
        });
    }
    for sep in [3, 8, 11, 14, 17, 20] {
        if bytes[sep] != b' ' {
            return Err(RinexNavError::MalformedRecord {
                line: line_no,
                detail: format!("expected space separator at column {}", sep + 1),
            });
        }
    }

    let year = i32::from(parse_uint_field::<u16>(&line[4..8], line_no, "toc.year")?);
    let month = parse_uint_field::<u8>(&line[9..11], line_no, "toc.month")?;
    let day = parse_uint_field::<u8>(&line[12..14], line_no, "toc.day")?;
    let hour = parse_uint_field::<u8>(&line[15..17], line_no, "toc.hour")?;
    let minute = parse_uint_field::<u8>(&line[18..20], line_no, "toc.minute")?;
    let second = parse_uint_field::<u8>(&line[21..23], line_no, "toc.second")?;

    GpstTime::from_calendar(year, month, day, hour, minute, second).map_err(|source| {
        RinexNavError::InvalidTimestamp {
            line: line_no,
            source,
        }
    })
}

fn parse_uint_field<T: FromStr>(
    raw: &str,
    line: usize,
    field: &'static str,
) -> Result<T, RinexNavError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(RinexNavError::InvalidFieldValue {
            line,
            field,
            detail: format!("expected unsigned integer, got `{raw}`"),
        });
    }
    trimmed
        .parse::<T>()
        .map_err(|_| RinexNavError::InvalidFieldValue {
            line,
            field,
            detail: format!("integer out of range: `{raw}`"),
        })
}

pub(crate) fn parse_optional_f64(
    line: &str,
    start: usize,
    end: usize,
    line_no: usize,
    field: &'static str,
) -> Result<Option<f64>, RinexNavError> {
    let raw = ascii_slice(line, start, end).trim();
    if raw.is_empty() {
        return Ok(None);
    }
    if raw.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err(RinexNavError::InvalidFieldValue {
            line: line_no,
            field,
            detail: format!("unexpected whitespace inside numeric field `{raw}`"),
        });
    }
    let normalized = if raw.contains(['D', 'd']) {
        std::borrow::Cow::Owned(raw.replace(['D', 'd'], "E"))
    } else if raw.contains('e') {
        std::borrow::Cow::Owned(raw.replace('e', "E"))
    } else {
        std::borrow::Cow::Borrowed(raw)
    };
    if let Some((_, exp)) = normalized.split_once('E') {
        if !matches!(exp.as_bytes(), [b'+' | b'-', b'0'..=b'9', b'0'..=b'9']) {
            return Err(RinexNavError::InvalidFieldValue {
                line: line_no,
                field,
                detail: format!("invalid or truncated exponent in numeric field `{raw}`"),
            });
        }
    } else if line.len() < end {
        return Err(RinexNavError::InvalidFieldValue {
            line: line_no,
            field,
            detail: format!("truncated numeric field `{raw}`"),
        });
    }
    let value: f64 = normalized
        .parse()
        .map_err(|_| RinexNavError::InvalidFieldValue {
            line: line_no,
            field,
            detail: format!("cannot parse float `{raw}`"),
        })?;
    if !value.is_finite() {
        return Err(RinexNavError::InvalidFieldValue {
            line: line_no,
            field,
            detail: format!("value must be finite, got `{raw}`"),
        });
    }
    Ok(Some(value))
}

pub(crate) fn parse_required_f64(
    line: &str,
    start: usize,
    end: usize,
    line_no: usize,
    field: &'static str,
) -> Result<f64, RinexNavError> {
    parse_optional_f64(line, start, end, line_no, field)?.ok_or(
        RinexNavError::MissingRequiredField {
            line: line_no,
            field,
        },
    )
}

pub(crate) fn parse_required_int_range(
    line: &str,
    start: usize,
    end: usize,
    line_no: usize,
    field: &'static str,
    min: u64,
    max: u64,
) -> Result<u64, RinexNavError> {
    let value = parse_required_f64(line, start, end, line_no, field)?;
    exact_int_in_range(value, min, max).ok_or_else(|| RinexNavError::InvalidFieldValue {
        line: line_no,
        field,
        detail: format!("expected exact integer in {min}..={max}, got {value}"),
    })
}

pub(crate) fn exact_int_in_range(value: f64, min: u64, max: u64) -> Option<u64> {
    if !value.is_finite() || value.fract() != 0.0 || value < (min as f64) || value > (max as f64) {
        return None;
    }
    let int_val = value as u64;
    // Callers pass bounds <= u32::MAX; confirm exact round-trip and range.
    if (int_val as f64) != value || int_val < min || int_val > max {
        return None;
    }
    Some(int_val)
}
