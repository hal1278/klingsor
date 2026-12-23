#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RinexVersion {
    pub major: u8,
    pub minor: u8,
}

impl RinexVersion {
    pub(crate) const fn is_302(self) -> bool {
        self.major == 3 && self.minor == 2
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RinexHeader {
    pub version: RinexVersion,
    pub file_type: char,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FramingError {
    MissingVersionHeader,
    InvalidVersionHeader { line: usize, detail: String },
    UnsupportedVersion { major: u8, minor: u8 },
    MissingEndOfHeader,
    MalformedRecord { line: usize, detail: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FramedNavRecord<'a> {
    V3 {
        start_line: usize,
        system: char,
        lines: &'a [&'a str],
        at_eof: bool,
    },
    V4Eph {
        header_line: usize,
        sat_raw: &'a str,
        msg_type: &'a str,
        body_start_line: usize,
        lines: &'a [&'a str],
        at_eof: bool,
    },
}

pub(crate) fn ascii_slice(line: &str, start: usize, end: usize) -> &str {
    if start >= line.len() {
        ""
    } else {
        &line[start..end.min(line.len())]
    }
}

fn header_label(line: &str) -> &str {
    match line.char_indices().nth(60) {
        Some((byte_idx, _)) => line[byte_idx..].trim(),
        None => "",
    }
}

pub(crate) fn parse_header(lines: &[&str]) -> Result<(RinexHeader, usize), FramingError> {
    let first = lines.first().ok_or(FramingError::MissingVersionHeader)?;
    if header_label(first) != "RINEX VERSION / TYPE" {
        return Err(FramingError::MissingVersionHeader);
    }
    if !first.is_ascii() {
        return Err(FramingError::InvalidVersionHeader {
            line: 1,
            detail: "header line must be ASCII".to_string(),
        });
    }

    let version = parse_version(ascii_slice(first, 0, 9).trim(), 1)?;
    if !matches!((version.major, version.minor), (3, 0..=5) | (4, 0..=2)) {
        return Err(FramingError::UnsupportedVersion {
            major: version.major,
            minor: version.minor,
        });
    }

    let file_type = first
        .as_bytes()
        .get(20)
        .copied()
        .map(char::from)
        .ok_or_else(|| FramingError::InvalidVersionHeader {
            line: 1,
            detail: "missing file type column".to_string(),
        })?;

    for (idx, line) in lines.iter().enumerate().skip(1) {
        if header_label(line) == "END OF HEADER" {
            return Ok((RinexHeader { version, file_type }, idx + 1));
        }
    }

    Err(FramingError::MissingEndOfHeader)
}

fn parse_version(raw: &str, line: usize) -> Result<RinexVersion, FramingError> {
    let invalid = || FramingError::InvalidVersionHeader {
        line,
        detail: format!("cannot parse version `{raw}`"),
    };
    let (major_str, minor_str) = raw.split_once('.').ok_or_else(invalid)?;
    if major_str.is_empty()
        || !major_str.bytes().all(|b| b.is_ascii_digit())
        || minor_str.is_empty()
        || minor_str.len() > 2
        || !minor_str.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(invalid());
    }
    let major: u8 = major_str.parse().map_err(|_| invalid())?;
    let minor: u8 = if minor_str.len() == 1 {
        if minor_str == "0" {
            0
        } else {
            return Err(invalid());
        }
    } else {
        minor_str.parse().map_err(|_| invalid())?
    };
    Ok(RinexVersion { major, minor })
}

pub(crate) fn frame_nav_records<'a>(
    lines: &'a [&'a str],
    start: usize,
    version: RinexVersion,
) -> Result<Vec<FramedNavRecord<'a>>, FramingError> {
    match version.major {
        3 => frame_v3_nav_records(lines, start),
        4 => frame_v4_nav_records(lines, start),
        _ => unreachable!("header validation restricts major version to 3 or 4"),
    }
}

fn frame_v3_nav_records<'a>(
    lines: &'a [&'a str],
    start: usize,
) -> Result<Vec<FramedNavRecord<'a>>, FramingError> {
    let mut records = Vec::new();
    let mut i = start;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        let line_no = i + 1;
        let first_byte = line.as_bytes()[0];
        match first_byte {
            b'G' | b'J' | b'R' | b'E' | b'C' | b'S' | b'I' => {
                let record_start = i;
                i += 1;
                while i < lines.len() && lines[i].starts_with(' ') {
                    i += 1;
                }
                records.push(FramedNavRecord::V3 {
                    start_line: line_no,
                    system: first_byte as char,
                    lines: &lines[record_start..i],
                    at_eof: lines[i..].iter().all(|l| l.trim().is_empty()),
                });
            }
            _ => {
                return Err(FramingError::MalformedRecord {
                    line: line_no,
                    detail: format!(
                        "unexpected RINEX 3.0x record start `{}`",
                        line.chars().next().unwrap_or(' ')
                    ),
                });
            }
        }
    }
    Ok(records)
}

fn frame_v4_nav_records<'a>(
    lines: &'a [&'a str],
    start: usize,
) -> Result<Vec<FramedNavRecord<'a>>, FramingError> {
    let mut records = Vec::new();
    let mut i = start;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        let header_line = i + 1;
        if !line.starts_with('>') {
            return Err(FramingError::MalformedRecord {
                line: header_line,
                detail: "expected RINEX 4.0x record header starting with `>`".to_string(),
            });
        }
        if !line.is_ascii() {
            return Err(FramingError::MalformedRecord {
                line: header_line,
                detail: "RINEX 4.0x record header must be ASCII".to_string(),
            });
        }
        let bytes = line.as_bytes();
        if bytes.len() < 5 || bytes[1] != b' ' {
            return Err(FramingError::MalformedRecord {
                line: header_line,
                detail: "truncated RINEX 4.0x record header".to_string(),
            });
        }
        let record_type = ascii_slice(line, 2, 5).trim();
        let body_start = i + 1;
        i = body_start;
        while i < lines.len() && !lines[i].starts_with('>') {
            i += 1;
        }
        if record_type == "EPH" {
            if bytes.len() < 11 || bytes[5] != b' ' || bytes[9] != b' ' {
                return Err(FramingError::MalformedRecord {
                    line: header_line,
                    detail: "malformed RINEX 4.0x EPH record header".to_string(),
                });
            }
            let msg_type = ascii_slice(line, 10, 14).trim();
            if msg_type.is_empty() {
                return Err(FramingError::MalformedRecord {
                    line: header_line,
                    detail: "missing message type in RINEX 4.0x EPH record header".to_string(),
                });
            }
            records.push(FramedNavRecord::V4Eph {
                header_line,
                sat_raw: ascii_slice(line, 6, 9),
                msg_type,
                body_start_line: body_start + 1,
                lines: &lines[body_start..i],
                at_eof: lines[i..].iter().all(|l| l.trim().is_empty()),
            });
        }
    }
    Ok(records)
}
