use klingsor_domain::{Constellation, GpstTime, SatelliteId, SECONDS_PER_WEEK};
use klingsor_nav::adjust_week;
use klingsor_nav::lnav::{ura_index_from_meters, LnavEphemeris, LnavFitInterval};

use crate::field::{
    exact_int_in_range, parse_epoch_line_timestamp, parse_optional_f64, parse_required_f64,
    parse_required_int_range, parse_satellite_id,
};
use crate::framing::{ascii_slice, RinexVersion};
use crate::nav::{RinexNavError, RinexNavWarning};

/// RINEX "transmission time not known" sentinels:
/// - `0.9999E9` / `.9999E+09` (RINEX 3.02–3.04, 4.00–4.01)
/// - `.999999999999E+09` (RINEX 3.05, 4.02)
const TTR_UNKNOWN_SENTINEL_SHORT: f64 = 999_900_000.0;
const TTR_UNKNOWN_SENTINEL_LONG: f64 = 999_999_999.999;

const LNAV_RECORD_LINES: usize = 8;

pub(crate) fn decode_block(
    lines: &[&str],
    start_line: usize,
    at_eof: bool,
    version: RinexVersion,
    expected_sat: Option<SatelliteId>,
    eof_context: &'static str,
    warnings: &mut Vec<RinexNavWarning>,
) -> Result<LnavEphemeris, RinexNavError> {
    if lines.len() < LNAV_RECORD_LINES {
        if at_eof {
            return Err(RinexNavError::UnexpectedEof {
                line: start_line,
                context: eof_context,
            });
        }
        return Err(RinexNavError::MalformedRecord {
            line: start_line,
            detail: format!("truncated {eof_context}"),
        });
    }
    if lines.len() > LNAV_RECORD_LINES {
        if let Some((offset, _)) = lines
            .iter()
            .enumerate()
            .skip(LNAV_RECORD_LINES)
            .find(|(_, line)| !line.trim().is_empty())
        {
            return Err(RinexNavError::MalformedRecord {
                line: start_line + offset,
                detail: "unexpected trailing line in LNAV record".to_string(),
            });
        }
    }
    let block = &lines[..LNAV_RECORD_LINES];

    for (offset, line) in block.iter().enumerate() {
        if !line.is_ascii() {
            return Err(RinexNavError::MalformedRecord {
                line: start_line + offset,
                detail: "LNAV record line must be ASCII".to_string(),
            });
        }
    }

    let line0 = block[0];
    let sat_raw = ascii_slice(line0, 0, 3);
    let sat = parse_satellite_id(sat_raw, start_line)?;
    if let Some(expected) = expected_sat {
        if sat != expected {
            return Err(RinexNavError::MalformedRecord {
                line: start_line,
                detail: format!(
                    "satellite id `{sat_raw}` does not match record header {:?} PRN {}",
                    expected.constellation, expected.number
                ),
            });
        }
    }

    let toc = parse_epoch_line_timestamp(line0, start_line)?;
    let f0 = parse_required_f64(line0, 23, 42, start_line, "f0")?;
    let f1 = parse_required_f64(line0, 42, 61, start_line, "f1")?;
    let f2 = parse_required_f64(line0, 61, 80, start_line, "f2")?;

    for (offset, orbit_line) in block.iter().enumerate().skip(1) {
        let prefix = ascii_slice(orbit_line, 0, 4);
        if !prefix.bytes().all(|b| b == b' ') {
            return Err(RinexNavError::MalformedRecord {
                line: start_line + offset,
                detail: format!("broadcast orbit line {offset} must begin with 4 leading spaces"),
            });
        }
    }

    // BROADCAST ORBIT - 1
    let l1 = start_line + 1;
    let iode = parse_required_int_range(block[1], 4, 23, l1, "iode", 0, 255)? as u8;
    let crs = parse_required_f64(block[1], 23, 42, l1, "crs")?;
    let deln = parse_required_f64(block[1], 42, 61, l1, "deln")?;
    let m0 = parse_required_f64(block[1], 61, 80, l1, "m0")?;

    // BROADCAST ORBIT - 2
    let l2 = start_line + 2;
    let cuc = parse_required_f64(block[2], 4, 23, l2, "cuc")?;
    let e = parse_required_f64(block[2], 23, 42, l2, "e")?;
    let cus = parse_required_f64(block[2], 42, 61, l2, "cus")?;
    let sqrt_a = parse_required_f64(block[2], 61, 80, l2, "sqrt_a")?;
    // Check sign before squaring because (-x)^2 would appear positive to domain validation.
    if sqrt_a <= 0.0 {
        return Err(RinexNavError::InvalidFieldValue {
            line: l2,
            field: "sqrt_a",
            detail: format!("sqrt(A) must be positive, got {sqrt_a}"),
        });
    }
    let a = sqrt_a * sqrt_a;
    if !a.is_finite() || a <= 0.0 {
        return Err(RinexNavError::InvalidFieldValue {
            line: l2,
            field: "a",
            detail: format!("semi-major axis (sqrt_a)^2 is out of range for sqrt_a={sqrt_a}"),
        });
    }

    // BROADCAST ORBIT - 3
    let l3 = start_line + 3;
    let toes = parse_required_f64(block[3], 4, 23, l3, "toes")?;
    if !(0.0..(SECONDS_PER_WEEK as f64)).contains(&toes) {
        return Err(RinexNavError::InvalidFieldValue {
            line: l3,
            field: "toes",
            detail: format!("toe_s must be in [0, 604800), got {toes}"),
        });
    }
    let cic = parse_required_f64(block[3], 23, 42, l3, "cic")?;
    let omg0 = parse_required_f64(block[3], 42, 61, l3, "omg0")?;
    let cis = parse_required_f64(block[3], 61, 80, l3, "cis")?;

    // BROADCAST ORBIT - 4
    let l4 = start_line + 4;
    let i0 = parse_required_f64(block[4], 4, 23, l4, "i0")?;
    let crc = parse_required_f64(block[4], 23, 42, l4, "crc")?;
    let omg = parse_required_f64(block[4], 42, 61, l4, "omg")?;
    let omgd = parse_required_f64(block[4], 61, 80, l4, "omgd")?;

    // BROADCAST ORBIT - 5
    let l5 = start_line + 5;
    let idot = parse_required_f64(block[5], 4, 23, l5, "idot")?;
    let code = parse_required_int_range(block[5], 23, 42, l5, "code", 0, 3)? as u8;
    let gps_week =
        parse_required_int_range(block[5], 42, 61, l5, "gps_week", 0, u64::from(u32::MAX))? as u32;
    let flag = match parse_optional_f64(block[5], 61, 80, l5, "flag")? {
        None => None,
        Some(v) => match exact_int_in_range(v, 0, 1) {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => {
                return Err(RinexNavError::InvalidFieldValue {
                    line: l5,
                    field: "flag",
                    detail: format!("L2 P data flag must be blank, 0, or 1, got {v}"),
                });
            }
        },
    };

    // BROADCAST ORBIT - 6
    let l6 = start_line + 6;
    let sv_accuracy = parse_required_f64(block[6], 4, 23, l6, "sv_accuracy")?;
    let sva =
        ura_index_from_meters(sv_accuracy).ok_or_else(|| RinexNavError::InvalidFieldValue {
            line: l6,
            field: "sv_accuracy",
            detail: format!("SV accuracy must be non-negative finite, got {sv_accuracy}"),
        })?;
    let svh = parse_required_int_range(block[6], 23, 42, l6, "svh", 0, 63)? as u8;
    let tgd = parse_optional_f64(block[6], 42, 61, l6, "tgd")?;
    let iodc = parse_required_int_range(block[6], 61, 80, l6, "iodc", 0, 1023)? as u16;

    let toe = GpstTime::from_week_seconds(gps_week, toes)
        .map_err(|source| RinexNavError::InvalidTimestamp { line: l5, source })?;

    // BROADCAST ORBIT - 7
    let l7 = start_line + 7;
    let ttr_raw = ascii_slice(block[7], 4, 23).trim();
    let ttr = if ttr_raw.is_empty() || is_short_unknown_ttr_sentinel(ttr_raw) {
        None
    } else {
        match parse_optional_f64(block[7], 4, 23, l7, "ttr")? {
            None => None,
            Some(v) if is_unknown_ttr_sentinel(v) => None,
            Some(ttr_s) => {
                let min_ttr = -(SECONDS_PER_WEEK as f64);
                let max_ttr = (2 * SECONDS_PER_WEEK) as f64;
                if !(min_ttr..max_ttr).contains(&ttr_s) {
                    return Err(RinexNavError::InvalidFieldValue {
                        line: l7,
                        field: "ttr",
                        detail: format!("ttr_s must be in [-604800, 1209600), got {ttr_s}"),
                    });
                }
                let raw_ttr = GpstTime::from_week_seconds(gps_week, ttr_s)
                    .map_err(|source| RinexNavError::InvalidTimestamp { line: l7, source })?;
                let resolved =
                    adjust_week(raw_ttr, toe).ok_or_else(|| RinexNavError::TimeConsistency {
                        line: l7,
                        detail: "ttr week adjustment overflowed".to_string(),
                    })?;
                Some(resolved)
            }
        }
    };

    let fit = parse_fit_interval(block[7], l7, version, sat, warnings)?;

    Ok(LnavEphemeris {
        sat,
        iode,
        iodc,
        sva,
        svh,
        code,
        flag,
        toe,
        toc,
        ttr,
        a,
        e,
        i0,
        omg0,
        omg,
        m0,
        deln,
        omgd,
        idot,
        crc,
        crs,
        cuc,
        cus,
        cic,
        cis,
        fit,
        f0,
        f1,
        f2,
        tgd,
    })
}

fn parse_fit_interval(
    line: &str,
    line_no: usize,
    version: RinexVersion,
    sat: SatelliteId,
    warnings: &mut Vec<RinexNavWarning>,
) -> Result<Option<LnavFitInterval>, RinexNavError> {
    let raw = parse_optional_f64(line, 23, 42, line_no, "fit")?;
    match sat.constellation {
        Constellation::Gps => match raw {
            None | Some(0.0) => Ok(None),
            Some(v) if v > 0.0 => {
                // RINEX 3.02 encoded GPS fit flag 1 as 6 h instead of duration in hours.
                if version.is_302() && v == 1.0 {
                    Ok(Some(LnavFitInterval::Hours(6.0)))
                } else {
                    Ok(Some(LnavFitInterval::Hours(v)))
                }
            }
            Some(v) => Err(RinexNavError::InvalidFieldValue {
                line: line_no,
                field: "fit",
                detail: format!("GPS fit interval must be non-negative, got {v}"),
            }),
        },
        Constellation::Qzss => match raw {
            None => Ok(None),
            Some(v) => match exact_int_in_range(v, 0, 1) {
                Some(0) => Ok(Some(LnavFitInterval::Flag(false))),
                Some(1) => Ok(Some(LnavFitInterval::Flag(true))),
                // RINEX 3.02 QZSS fit values other than 0/1 are ambiguous; warn and drop.
                _ if version.is_302() && v > 0.0 => {
                    warnings.push(RinexNavWarning::Rinex302QzssAmbiguousFitInterval {
                        line: line_no,
                        sat,
                        value: v,
                    });
                    Ok(None)
                }
                _ => Err(RinexNavError::InvalidFieldValue {
                    line: line_no,
                    field: "fit",
                    detail: format!("QZSS fit interval flag must be blank, 0, or 1, got {v}"),
                }),
            },
        },
    }
}

fn is_short_unknown_ttr_sentinel(raw: &str) -> bool {
    matches!(
        raw.as_bytes(),
        b"0.9999E9"
            | b"0.9999e9"
            | b"0.9999D9"
            | b"0.9999d9"
            | b".9999E9"
            | b".9999e9"
            | b".9999D9"
            | b".9999d9"
    )
}

fn is_unknown_ttr_sentinel(value: f64) -> bool {
    value == TTR_UNKNOWN_SENTINEL_SHORT || value == TTR_UNKNOWN_SENTINEL_LONG
}
