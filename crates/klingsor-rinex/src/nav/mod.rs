mod lnav;

use core::fmt;
use std::path::Path;

use klingsor_domain::{GpstTimeConversionError, SatelliteId};
use klingsor_nav::{
    BroadcastNavigationBuilder, BroadcastNavigationData, BroadcastNavigationError,
    BroadcastNavigationWarning, LnavEphemeris,
};

use crate::field::parse_satellite_id;
use crate::framing::{frame_nav_records, parse_header, FramedNavRecord, FramingError};

#[derive(Debug, Clone, PartialEq)]
pub enum RinexNavWarning {
    Rinex302QzssAmbiguousFitInterval {
        line: usize,
        sat: SatelliteId,
        value: f64,
    },
    Navigation {
        line: usize,
        warning: BroadcastNavigationWarning,
    },
}

impl fmt::Display for RinexNavWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rinex302QzssAmbiguousFitInterval { line, sat, value } => write!(
                f,
                "line {line}: RINEX 3.02 QZSS PRN {} has ambiguous fit interval {value}, treating as unknown",
                sat.number
            ),
            Self::Navigation { line, warning } => write!(f, "line {line}: {warning}"),
        }
    }
}

#[derive(Debug)]
pub enum RinexNavError {
    Io(std::io::Error),
    MissingVersionHeader,
    InvalidVersionHeader {
        line: usize,
        detail: String,
    },
    UnsupportedVersion {
        major: u8,
        minor: u8,
    },
    UnsupportedFileType {
        file_type: char,
    },
    MissingEndOfHeader,
    UnexpectedEof {
        line: usize,
        context: &'static str,
    },
    MalformedRecord {
        line: usize,
        detail: String,
    },
    InvalidSatelliteId {
        line: usize,
        raw: String,
    },
    InvalidTimestamp {
        line: usize,
        source: GpstTimeConversionError,
    },
    MissingRequiredField {
        line: usize,
        field: &'static str,
    },
    InvalidFieldValue {
        line: usize,
        field: &'static str,
        detail: String,
    },
    TimeConsistency {
        line: usize,
        detail: String,
    },
    Navigation {
        line: usize,
        source: BroadcastNavigationError,
    },
}

impl From<FramingError> for RinexNavError {
    fn from(err: FramingError) -> Self {
        match err {
            FramingError::MissingVersionHeader => Self::MissingVersionHeader,
            FramingError::InvalidVersionHeader { line, detail } => {
                Self::InvalidVersionHeader { line, detail }
            }
            FramingError::UnsupportedVersion { major, minor } => {
                Self::UnsupportedVersion { major, minor }
            }
            FramingError::MissingEndOfHeader => Self::MissingEndOfHeader,
            FramingError::MalformedRecord { line, detail } => {
                Self::MalformedRecord { line, detail }
            }
        }
    }
}

impl fmt::Display for RinexNavError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "failed to read RINEX navigation file: {err}"),
            Self::MissingVersionHeader => {
                write!(f, "missing `RINEX VERSION / TYPE` header line")
            }
            Self::InvalidVersionHeader { line, detail } => {
                write!(f, "line {line}: invalid RINEX version header: {detail}")
            }
            Self::UnsupportedVersion { major, minor } => {
                write!(f, "unsupported RINEX navigation version {major}.{minor:02}")
            }
            Self::UnsupportedFileType { file_type } => {
                write!(
                    f,
                    "unsupported RINEX file type `{file_type}` (expected `N`)"
                )
            }
            Self::MissingEndOfHeader => write!(f, "missing `END OF HEADER` in RINEX file"),
            Self::UnexpectedEof { line, context } => {
                write!(
                    f,
                    "line {line}: unexpected end of file while reading {context}"
                )
            }
            Self::MalformedRecord { line, detail } => {
                write!(f, "line {line}: malformed RINEX record: {detail}")
            }
            Self::InvalidSatelliteId { line, raw } => {
                write!(
                    f,
                    "line {line}: invalid GPS/QZSS RINEX satellite id `{raw}`"
                )
            }
            Self::InvalidTimestamp { line, source } => {
                write!(f, "line {line}: invalid RINEX timestamp: {source}")
            }
            Self::MissingRequiredField { line, field } => {
                write!(f, "line {line}: missing required RINEX field `{field}`")
            }
            Self::InvalidFieldValue {
                line,
                field,
                detail,
            } => write!(f, "line {line}: invalid RINEX field `{field}`: {detail}"),
            Self::TimeConsistency { line, detail } => {
                write!(f, "line {line}: RINEX time consistency error: {detail}")
            }
            Self::Navigation { line, source } => write!(f, "line {line}: {source}"),
        }
    }
}

impl std::error::Error for RinexNavError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::InvalidTimestamp { source, .. } => Some(source),
            Self::Navigation { source, .. } => Some(source),
            _ => None,
        }
    }
}

fn push_decoded(
    builder: &mut BroadcastNavigationBuilder,
    eph: LnavEphemeris,
    line: usize,
    warnings: &mut Vec<RinexNavWarning>,
) -> Result<(), RinexNavError> {
    let nav_warnings = builder
        .push_lnav(eph)
        .map_err(|source| RinexNavError::Navigation { line, source })?;
    warnings.extend(
        nav_warnings
            .into_iter()
            .map(|warning| RinexNavWarning::Navigation { line, warning }),
    );
    Ok(())
}

/// Parses and normalizes a RINEX Navigation 3.0x or 4.0x text document.
pub fn parse(
    input: &str,
) -> Result<(BroadcastNavigationData, Vec<RinexNavWarning>), RinexNavError> {
    let lines: Vec<&str> = input.lines().collect();
    let (header, body_start) = parse_header(&lines)?;
    if header.file_type != 'N' {
        return Err(RinexNavError::UnsupportedFileType {
            file_type: header.file_type,
        });
    }

    let framed = frame_nav_records(&lines, body_start, header.version)?;
    let mut warnings = Vec::new();
    let mut builder = BroadcastNavigationData::builder();

    for record in framed {
        match record {
            FramedNavRecord::V3 {
                start_line,
                system: 'G' | 'J',
                lines: block,
                at_eof,
            } => {
                let eph = lnav::decode_block(
                    block,
                    start_line,
                    at_eof,
                    header.version,
                    None,
                    "RINEX 3.0x LNAV record (expected 8 lines)",
                    &mut warnings,
                )?;
                push_decoded(&mut builder, eph, start_line, &mut warnings)?;
            }
            FramedNavRecord::V3 { .. } => {}
            FramedNavRecord::V4Eph {
                header_line,
                sat_raw,
                msg_type,
                body_start_line,
                lines: block,
                at_eof,
            } if matches!(sat_raw.as_bytes().first(), Some(b'G' | b'J')) => match msg_type {
                "LNAV" => {
                    let expected_sat = parse_satellite_id(sat_raw, header_line)?;
                    let eph = lnav::decode_block(
                        block,
                        body_start_line,
                        at_eof,
                        header.version,
                        Some(expected_sat),
                        "RINEX 4.0x LNAV record (expected 8 lines)",
                        &mut warnings,
                    )?;
                    push_decoded(&mut builder, eph, body_start_line, &mut warnings)?;
                }
                "CNAV" | "CNV2" => {}
                _ => {
                    return Err(RinexNavError::MalformedRecord {
                        line: header_line,
                        detail: format!(
                            "unknown or truncated GPS/QZSS EPH message type `{msg_type}`"
                        ),
                    });
                }
            },
            FramedNavRecord::V4Eph { .. } => {}
        }
    }

    Ok((builder.build(), warnings))
}

/// Reads, parses, and normalizes a RINEX Navigation 3.0x or 4.0x file.
pub fn read(
    path: impl AsRef<Path>,
) -> Result<(BroadcastNavigationData, Vec<RinexNavWarning>), RinexNavError> {
    let content = std::fs::read_to_string(path).map_err(RinexNavError::Io)?;
    parse(&content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use klingsor_domain::{Constellation, GpstTime};
    use klingsor_nav::{BroadcastNavigationError, BroadcastNavigationWarning, LnavFitInterval};

    fn header_v3(version: &str) -> String {
        format!(
            "{version:>9}           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE\n\
             klingsor-test                           20260715 041523 UTC PGM / RUN BY / DATE \n\
             {:60}END OF HEADER       \n",
            ""
        )
    }

    fn header_v4(version: &str) -> String {
        format!(
            "{version:>9}           NAVIGATION DATA     M                   RINEX VERSION / TYPE\n\
             {:60}END OF HEADER       \n",
            ""
        )
    }

    fn sample_gps_block() -> [&'static str; 8] {
        [
            "G04 2026 07 15 04 00 00 6.236229091883E-05 7.958078640513E-13 0.000000000000E+00",
            "     1.670000000000E+02-1.465000000000E+02 4.032667976808E-09-4.866662817526E-01",
            "    -7.599592208862E-06 3.795596887358E-03 8.244067430496E-06 5.153685520172E+03",
            "     2.736000000000E+05 6.519258022308E-08 2.814728215060E+00 3.725290298462E-08",
            "     9.725226247624E-01 2.236875000000E+02-2.898299130729E+00-7.921401386735E-09",
            "    -1.103617398666E-10 1.000000000000E+00 2.427000000000E+03 0.000000000000E+00",
            "     2.000000000000E+00 0.000000000000E+00-4.656612873077E-09 4.230000000000E+02",
            "     2.664180000000E+05 4.000000000000E+00",
        ]
    }

    fn sample_qzss_block() -> [&'static str; 8] {
        [
            "J02 2026 07 15 03 00 00-9.452924132347E-07-2.273736754432E-13 0.000000000000E+00",
            "     7.300000000000E+01-2.300000000000E+02 3.685153501435E-09-5.566999635537E-01",
            "    -8.240342140198E-06 7.560057227965E-02 5.358830094337E-06 6.493266794205E+03",
            "     2.700000000000E+05-3.576278686523E-07-8.207926690350E-01 2.235174179077E-07",
            "     6.869632978416E-01-1.112500000000E+01-1.581774466364E+00-3.778371670060E-09",
            "    -1.055758262284E-09 2.000000000000E+00 2.427000000000E+03 1.000000000000E+00",
            "     2.800000000000E+00 1.000000000000E+00 1.396983861923E-09 8.410000000000E+02",
            "     2.664180000000E+05 0.000000000000E+00",
        ]
    }

    fn join_block(lines: &[&str; 8]) -> String {
        let mut out = lines.join("\n");
        out.push('\n');
        out
    }

    #[test]
    fn rejects_unsupported_versions_and_file_types() {
        for bad_ver in ["2.11", "3.06", "3.99", "4.03", "4.10", "5.00"] {
            let doc = format!("{}{}", header_v3(bad_ver), join_block(&sample_gps_block()));
            assert!(
                matches!(parse(&doc), Err(RinexNavError::UnsupportedVersion { .. })),
                "version {bad_ver} must be rejected"
            );
        }

        let obs_header = format!(
            "     3.04           OBSERVATION DATA    M: MIXED            RINEX VERSION / TYPE\n\
             {:60}END OF HEADER       \n",
            ""
        );
        assert!(matches!(
            parse(&obs_header),
            Err(RinexNavError::UnsupportedFileType { file_type: 'O' })
        ));

        assert!(matches!(
            parse(""),
            Err(RinexNavError::MissingVersionHeader)
        ));
        assert!(matches!(
            parse(
                "     3.04           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE\n"
            ),
            Err(RinexNavError::MissingEndOfHeader)
        ));
    }

    #[test]
    fn accepts_supported_versions_crlf_and_fortran_d_exponents() {
        let body_d = join_block(&sample_gps_block()).replace('E', "D");
        let body_lower_d = join_block(&sample_gps_block()).replace('E', "d");
        for ver in ["3.00", "3.01", "3.02", "3.03", "3.04", "3.05"] {
            let doc = format!("{}{body_d}", header_v3(ver)).replace('\n', "\r\n");
            let (data, warnings) = parse(&doc).unwrap();
            assert_eq!(data.lnav_ephemerides().len(), 1, "version {ver}");
            assert!(warnings.is_empty());
        }
        for ver in ["4.00", "4.01", "4.02"] {
            let doc = format!("{}> EPH G04 LNAV\n{body_lower_d}", header_v4(ver));
            let (data, warnings) = parse(&doc).unwrap();
            assert_eq!(data.lnav_ephemerides().len(), 1, "version {ver}");
            assert!(warnings.is_empty());
        }
    }

    #[test]
    fn satellite_id_accepts_space_padded_and_rejects_out_of_range() {
        let mut gps = sample_gps_block();
        gps[0] = "G 4 2026 07 15 04 00 00 6.236229091883E-05 7.958078640513E-13 0.000000000000E+00";
        let mut qzss = sample_qzss_block();
        qzss[0] =
            "J 2 2026 07 15 03 00 00-9.452924132347E-07-2.273736754432E-13 0.000000000000E+00";

        let doc = format!(
            "{}{}{}",
            header_v3("3.04"),
            join_block(&gps),
            join_block(&qzss)
        );
        let (data, _) = parse(&doc).unwrap();
        assert_eq!(
            data.lnav_ephemerides()[0].sat,
            SatelliteId::new(Constellation::Gps, 4)
        );
        assert_eq!(
            data.lnav_ephemerides()[1].sat,
            SatelliteId::new(Constellation::Qzss, 194)
        );

        for bad_id in ["G00", "G33", "J00", "J11", "G4 ", "J2 "] {
            let mut block = sample_gps_block();
            let line0 = format!("{bad_id}{}", &block[0][3..]);
            block[0] = &line0;
            let doc = format!("{}{}", header_v3("3.04"), join_block(&block));
            assert!(
                matches!(parse(&doc), Err(RinexNavError::InvalidSatelliteId { .. })),
                "satellite id `{bad_id}` must be rejected"
            );
        }

        let mismatch = format!(
            "{}> EPH G05 LNAV\n{}",
            header_v4("4.01"),
            join_block(&sample_gps_block())
        );
        assert!(matches!(
            parse(&mismatch),
            Err(RinexNavError::MalformedRecord { .. })
        ));
    }

    #[test]
    fn distinguishes_blank_from_zero_and_handles_ttr_sentinels() {
        let mut qzss = sample_qzss_block();
        qzss[5] = "    -1.055758262284E-09 2.000000000000E+00 2.427000000000E+03";
        qzss[6] =
            "     2.800000000000E+00 1.000000000000E+00                    8.410000000000E+02";
        qzss[7] = "    ";
        let doc = format!("{}{}", header_v3("3.04"), join_block(&qzss));
        let (data, warnings) = parse(&doc).unwrap();
        assert!(warnings.is_empty());
        let eph = &data.lnav_ephemerides()[0];
        assert_eq!(eph.flag, None);
        assert_eq!(eph.tgd, None);
        assert_eq!(eph.ttr, None);
        assert_eq!(eph.fit, None);

        let mut gps = sample_gps_block();
        gps[6] = "     2.000000000000E+00 0.000000000000E+00                    4.230000000000E+02";
        let doc = format!("{}{}", header_v3("3.04"), join_block(&gps));
        assert!(matches!(
            parse(&doc),
            Err(RinexNavError::Navigation {
                line: 4,
                source: BroadcastNavigationError::MissingRequiredField { field: "tgd", .. }
            })
        ));

        for sentinel in [
            " 0.999900000000E+09",
            "  .999999999999E+09",
            "           0.9999E9",
            "            .9999E9",
            "           0.9999d9",
            "            .9999D9",
        ] {
            let mut gps = sample_gps_block();
            let line7 = format!("    {sentinel} 4.000000000000E+00");
            gps[7] = &line7;
            let doc = format!("{}{}", header_v3("3.05"), join_block(&gps));
            let (data, _) = parse(&doc).unwrap();
            assert_eq!(data.lnav_ephemerides()[0].ttr, None);
        }
    }

    #[test]
    fn handles_version_specific_fit_interval_rules() {
        let mut gps = sample_gps_block();
        gps[7] = "     2.664180000000E+05 1.000000000000E+00";
        let (data_302, w_302) =
            parse(&format!("{}{}", header_v3("3.02"), join_block(&gps))).unwrap();
        assert!(w_302.is_empty());
        assert_eq!(
            data_302.lnav_ephemerides()[0].fit,
            Some(LnavFitInterval::Hours(6.0))
        );

        gps[7] = "     2.664180000000E+05 0.000000000000E+00";
        let (data_zero, _) = parse(&format!("{}{}", header_v3("3.04"), join_block(&gps))).unwrap();
        assert_eq!(data_zero.lnav_ephemerides()[0].fit, None);

        let mut qzss = sample_qzss_block();
        qzss[7] = "     2.664180000000E+05 4.000000000000E+00";
        let (data_q302, w_q302) =
            parse(&format!("{}{}", header_v3("3.02"), join_block(&qzss))).unwrap();
        assert_eq!(data_q302.lnav_ephemerides()[0].fit, None);
        assert!(matches!(
            w_q302.as_slice(),
            [RinexNavWarning::Rinex302QzssAmbiguousFitInterval { value, .. }] if *value == 4.0
        ));

        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.03"), join_block(&qzss))),
            Err(RinexNavError::InvalidFieldValue { field: "fit", .. })
        ));
    }

    #[test]
    fn rejects_fractional_and_out_of_range_discrete_and_time_fields() {
        let mut gps = sample_gps_block();
        gps[5] = "    -1.103617398666E-10 1.000000000000E+00 2.427400000000E+03 0.000000000000E+00";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&gps))),
            Err(RinexNavError::InvalidFieldValue {
                field: "gps_week",
                ..
            })
        ));

        // 10-bit wrapped week (2427 - 2048 = 379) caught by |toe - toc| <= 302400 s
        gps[5] = "    -1.103617398666E-10 1.000000000000E+00 3.790000000000E+02 0.000000000000E+00";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&gps))),
            Err(RinexNavError::Navigation {
                line: 4,
                source: BroadcastNavigationError::TimeConsistency { .. }
            })
        ));

        let mut gps = sample_gps_block();
        gps[6] = "     2.000000000000E+00 1.500000000000E+00-4.656612873077E-09 4.230000000000E+02";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&gps))),
            Err(RinexNavError::InvalidFieldValue { field: "svh", .. })
        ));

        let mut gps = sample_gps_block();
        gps[6] = "     2.000000000000E+00 0.000000000000E+00-4.656612873077E-09 4.240000000000E+02";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&gps))),
            Err(RinexNavError::Navigation {
                line: 4,
                source: BroadcastNavigationError::IodMismatch {
                    iode: 167,
                    iodc: 424,
                    ..
                }
            })
        ));

        let mut gps = sample_gps_block();
        gps[5] = "    -1.103617398666E-10 1.000000000000E+00 2.427000000000E+03 2.000000000000E+00";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&gps))),
            Err(RinexNavError::InvalidFieldValue { field: "flag", .. })
        ));
    }

    #[test]
    fn deduplicates_merges_optional_metadata_and_detects_conflicts() {
        let mut rec1 = sample_gps_block();
        rec1[5] = "    -1.103617398666E-10 1.000000000000E+00 2.427000000000E+03";
        rec1[7] = "     2.665000000000E+05 4.000000000000E+00";

        let mut rec2 = sample_gps_block();
        rec2[7] = "     2.664180000000E+05";

        let doc = format!(
            "{}{}{}",
            header_v3("3.04"),
            join_block(&rec1),
            join_block(&rec2)
        );
        let (data, warnings) = parse(&doc).unwrap();
        assert_eq!(data.lnav_ephemerides().len(), 1);
        let eph = &data.lnav_ephemerides()[0];
        assert_eq!(
            eph.ttr,
            Some(GpstTime::from_week_seconds(2427, 266_418.0).unwrap())
        );
        assert_eq!(eph.flag, Some(false));
        assert_eq!(eph.fit, Some(LnavFitInterval::Hours(4.0)));
        assert_eq!(warnings.len(), 2);

        let mut within_lsb = sample_gps_block();
        within_lsb[0] =
            "G04 2026 07 15 04 00 00 6.236229101883E-05 7.958078640513E-13 0.000000000000E+00";
        let doc = format!(
            "{}{}{}",
            header_v3("3.04"),
            join_block(&sample_gps_block()),
            join_block(&within_lsb)
        );
        let (data, warnings) = parse(&doc).unwrap();
        assert_eq!(data.lnav_ephemerides().len(), 1);
        assert!(matches!(
            warnings.as_slice(),
            [RinexNavWarning::Navigation {
                line: 12,
                warning: BroadcastNavigationWarning::DuplicateQuantizationDifference {
                    field: "f0",
                    ..
                }
            }]
        ));

        let mut beyond_lsb = sample_gps_block();
        beyond_lsb[0] =
            "G04 2026 07 15 04 00 00 6.236329091883E-05 7.958078640513E-13 0.000000000000E+00";
        let doc = format!(
            "{}{}{}",
            header_v3("3.04"),
            join_block(&sample_gps_block()),
            join_block(&beyond_lsb)
        );
        assert!(matches!(
            parse(&doc),
            Err(RinexNavError::Navigation {
                line: 12,
                source: BroadcastNavigationError::ConflictingDuplicate { field: "f0", .. }
            })
        ));

        let mut q_none = sample_qzss_block();
        q_none[6] =
            "     2.800000000000E+00 1.000000000000E+00                    8.410000000000E+02";
        let doc = format!(
            "{}{}{}",
            header_v3("3.04"),
            join_block(&sample_qzss_block()),
            join_block(&q_none)
        );
        assert!(matches!(
            parse(&doc),
            Err(RinexNavError::Navigation {
                line: 12,
                source: BroadcastNavigationError::ConflictingDuplicate { field: "tgd", .. }
            })
        ));
    }

    #[test]
    fn resolves_week_boundary_ttr_consistently() {
        let mut gps = sample_gps_block();
        gps[0] = "G04 2026 07 12 00 00 00 6.236229091883E-05 7.958078640513E-13 0.000000000000E+00";
        gps[3] = "     0.000000000000E+00 6.519258022308E-08 2.814728215060E+00 3.725290298462E-08";
        gps[7] = "     6.047400000000E+05 4.000000000000E+00";
        let (data_unadj, _) = parse(&format!("{}{}", header_v3("3.04"), join_block(&gps))).unwrap();

        gps[7] = "    -6.000000000000E+01 4.000000000000E+00";
        let (data_adj, _) = parse(&format!("{}{}", header_v3("3.04"), join_block(&gps))).unwrap();

        assert_eq!(data_unadj, data_adj);
        let eph = &data_adj.lnav_ephemerides()[0];
        assert_eq!(
            eph.toe - eph.ttr.unwrap(),
            klingsor_domain::GpstDuration::from_seconds(60)
        );
    }

    #[test]
    fn skips_rinex_305_four_orbit_glonass_and_rejects_truncated_and_trailing_records() {
        let glo_4 = concat!(
            "R01 2026 07 15 02 15 00 1.773824915290E-04 9.094947017729E-13 2.664000000000E+05\n",
            "    -1.197140625000E+04 7.413244247437E-01-5.587935447693E-09 0.000000000000E+00\n",
            "     8.089236816406E+03-2.784346580505E+00 1.862645149231E-09 1.000000000000E+00\n",
            "     2.101220507812E+04 1.495327949524E+00 0.000000000000E+00 0.000000000000E+00\n",
            "     0.000000000000E+00 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00\n",
        );
        let doc = format!(
            "{}{glo_4}{}",
            header_v3("3.05"),
            join_block(&sample_gps_block())
        );
        let (data, _) = parse(&doc).unwrap();
        assert_eq!(data.lnav_ephemerides().len(), 1);

        let truncated = format!(
            "{}{}\n{}\n",
            header_v3("3.04"),
            sample_gps_block()[0],
            sample_gps_block()[1]
        );
        assert!(matches!(
            parse(&truncated),
            Err(RinexNavError::UnexpectedEof { line: 4, .. })
        ));

        let truncated_blank_tail = format!(
            "{}{}\n{}\n\n  \n",
            header_v3("3.04"),
            sample_gps_block()[0],
            sample_gps_block()[1]
        );
        assert!(matches!(
            parse(&truncated_blank_tail),
            Err(RinexNavError::UnexpectedEof { line: 4, .. })
        ));

        let truncated_before_next_v3 = format!(
            "{}{}\n{}\n{}",
            header_v3("3.04"),
            sample_gps_block()[0],
            sample_gps_block()[1],
            join_block(&sample_qzss_block())
        );
        assert!(matches!(
            parse(&truncated_before_next_v3),
            Err(RinexNavError::MalformedRecord { line: 4, .. })
        ));

        let truncated_before_next_v4 = format!(
            "{}> EPH G04 LNAV\n{}\n{}\n> EPH J02 LNAV\n{}",
            header_v4("4.01"),
            sample_gps_block()[0],
            sample_gps_block()[1],
            join_block(&sample_qzss_block())
        );
        assert!(matches!(
            parse(&truncated_before_next_v4),
            Err(RinexNavError::MalformedRecord { line: 4, .. })
        ));

        let trailing = format!(
            "{}> EPH G04 LNAV\n{}     0.000000000000E+00\n",
            header_v4("4.01"),
            join_block(&sample_gps_block())
        );
        assert!(matches!(
            parse(&trailing),
            Err(RinexNavError::MalformedRecord { .. })
        ));
    }

    #[test]
    fn accepts_short_skipped_v4_eph_header_and_space_padded_qzss_header() {
        let mut qzss = sample_qzss_block();
        qzss[0] =
            "J 2 2026 07 15 03 00 00-9.452924132347E-07-2.273736754432E-13 0.000000000000E+00";
        let doc = format!(
            "{}> EPH C01 D1\n\
             C01 2026 07 15 03 00 00 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00\n\
             > EPH G04 CNAV\n\
             G04 2026 07 15 04 00 00 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00\n\
             > EPH J 2 LNAV\n{}",
            header_v4("4.01"),
            join_block(&qzss)
        );
        let (data, warnings) = parse(&doc).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(data.lnav_ephemerides().len(), 1);
        assert_eq!(
            data.lnav_ephemerides()[0].sat,
            SatelliteId::new(Constellation::Qzss, 194)
        );
    }

    #[test]
    fn rejects_empty_or_truncated_v4_gps_qzss_eph_message_types() {
        for bad_header in [
            "> EPH G04 LNA",
            "> EPH G04 LN",
            "> EPH J02 L",
            "> EPH G04    ",
        ] {
            let doc = format!(
                "{}{bad_header}\n{}> EPH G04 LNAV\n{}",
                header_v4("4.01"),
                join_block(&sample_qzss_block()),
                join_block(&sample_gps_block())
            );
            assert!(
                matches!(
                    parse(&doc),
                    Err(RinexNavError::MalformedRecord { line: 3, .. })
                ),
                "header `{bad_header}` must be rejected"
            );
        }
    }

    #[test]
    fn rejects_short_ttr_sentinel_in_ordinary_numeric_fields() {
        for sentinel in ["           0.9999E9", "            .9999E9"] {
            let mut f0_block = sample_gps_block();
            let l0 =
                format!("G04 2026 07 15 04 00 00{sentinel} 7.958078640513E-13 0.000000000000E+00");
            f0_block[0] = &l0;
            assert!(matches!(
                parse(&format!("{}{}", header_v3("3.04"), join_block(&f0_block))),
                Err(RinexNavError::InvalidFieldValue { field: "f0", .. })
            ));

            let mut crs_block = sample_gps_block();
            let l1 =
                format!("     1.670000000000E+02{sentinel} 4.032667976808E-09-4.866662817526E-01");
            crs_block[1] = &l1;
            assert!(matches!(
                parse(&format!("{}{}", header_v3("3.04"), join_block(&crs_block))),
                Err(RinexNavError::InvalidFieldValue { field: "crs", .. })
            ));

            let mut tgd_block = sample_gps_block();
            let l6 =
                format!("     2.000000000000E+00 0.000000000000E+00{sentinel} 4.230000000000E+02");
            tgd_block[6] = &l6;
            assert!(matches!(
                parse(&format!("{}{}", header_v3("3.04"), join_block(&tgd_block))),
                Err(RinexNavError::InvalidFieldValue { field: "tgd", .. })
            ));

            let mut fit_block = sample_gps_block();
            let l7 = format!("     2.664180000000E+05{sentinel}");
            fit_block[7] = &l7;
            assert!(matches!(
                parse(&format!("{}{}", header_v3("3.04"), join_block(&fit_block))),
                Err(RinexNavError::InvalidFieldValue { field: "fit", .. })
            ));
        }
    }

    #[test]
    fn rejects_truncated_exponents_and_truncated_mantissas() {
        // Truncated exponent in clock field (f0).
        let mut clock_exp = sample_gps_block();
        clock_exp[0] =
            "G04 2026 07 15 04 00 00 6.236229091883E-0  7.958078640513E-13 0.000000000000E+00";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&clock_exp))),
            Err(RinexNavError::InvalidFieldValue { field: "f0", .. })
        ));

        // Truncated mantissa in clock field (short line ends before exponent).
        let mut clock_mant = sample_gps_block();
        clock_mant[0] = "G04 2026 07 15 04 00 00 6.23622909";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&clock_mant))),
            Err(RinexNavError::InvalidFieldValue { field: "f0", .. })
        ));

        // Truncated exponent in orbital field (crs).
        let mut orb_exp = sample_gps_block();
        orb_exp[1] =
            "     1.670000000000E+02-1.465000000000E+0  4.032667976808E-09-4.866662817526E-01";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&orb_exp))),
            Err(RinexNavError::InvalidFieldValue { field: "crs", .. })
        ));

        // Truncated mantissa in orbital field (cuc, short line ends before exponent).
        let mut orb_mant = sample_gps_block();
        orb_mant[2] = "    -7.5995922";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&orb_mant))),
            Err(RinexNavError::InvalidFieldValue { field: "cuc", .. })
        ));

        // Truncated exponent in optional field (tgd).
        let mut opt_tgd = sample_gps_block();
        opt_tgd[6] =
            "     2.000000000000E+00 0.000000000000E+00-4.656612873077E-0  4.230000000000E+02";
        assert!(matches!(
            parse(&format!("{}{}", header_v3("3.04"), join_block(&opt_tgd))),
            Err(RinexNavError::InvalidFieldValue { field: "tgd", .. })
        ));

        // Truncated exponent in optional field (fit).
        let mut opt_fit_exp = sample_gps_block();
        opt_fit_exp[7] = "     2.664180000000E+05 4.000000000000E+0";
        assert!(matches!(
            parse(&format!(
                "{}{}",
                header_v3("3.04"),
                join_block(&opt_fit_exp)
            )),
            Err(RinexNavError::InvalidFieldValue { field: "fit", .. })
        ));

        // Truncated mantissa in optional field (fit, short line ends before exponent).
        let mut opt_fit_mant = sample_gps_block();
        opt_fit_mant[7] = "     2.664180000000E+05 4.0000";
        assert!(matches!(
            parse(&format!(
                "{}{}",
                header_v3("3.04"),
                join_block(&opt_fit_mant)
            )),
            Err(RinexNavError::InvalidFieldValue { field: "fit", .. })
        ));

        // Non-sentinel single-digit exponent in ttr must be rejected.
        let mut bad_ttr_exp = sample_gps_block();
        bad_ttr_exp[7] = "               0.9999E8 4.000000000000E+00";
        assert!(matches!(
            parse(&format!(
                "{}{}",
                header_v3("3.04"),
                join_block(&bad_ttr_exp)
            )),
            Err(RinexNavError::InvalidFieldValue { field: "ttr", .. })
        ));
    }
}
