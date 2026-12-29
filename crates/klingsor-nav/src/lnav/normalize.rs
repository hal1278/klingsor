use std::collections::BTreeMap;

use klingsor_domain::{Constellation, GpstDuration, GpstTime, SatelliteId};

use crate::broadcast::{BroadcastNavigationError, BroadcastNavigationWarning};
use crate::lnav::quantization::{
    compare_quantized, QuantizedComparison, LSB_ANGLE, LSB_C_METERS, LSB_C_RAD, LSB_ECC, LSB_F0,
    LSB_F1, LSB_F2, LSB_RATE, LSB_SQRT_A, LSB_TGD,
};
use crate::lnav::{LnavEphemeris, LnavFitInterval};
use crate::time::HALF_WEEK_SECONDS;

pub(crate) fn validate_and_insert_lnav(
    deduplicated: &mut BTreeMap<(SatelliteId, GpstTime, u8, u16), LnavEphemeris>,
    eph: LnavEphemeris,
) -> Result<Vec<BroadcastNavigationWarning>, BroadcastNavigationError> {
    validate_lnav(&eph)?;
    let mut warnings = Vec::new();
    insert_or_merge(deduplicated, eph, &mut warnings)?;
    Ok(warnings)
}

fn validate_lnav(eph: &LnavEphemeris) -> Result<(), BroadcastNavigationError> {
    let sat = eph.sat;
    if !sat.is_valid() {
        return Err(BroadcastNavigationError::InvalidSatelliteId { sat });
    }

    if eph.toe.to_week_tow().is_none() {
        return Err(BroadcastNavigationError::TimeConsistency {
            sat,
            detail: "toe must be non-negative GPST within u32 week range".to_string(),
        });
    }

    let toe_toc_diff = eph.toe.checked_duration_since(eph.toc).ok_or_else(|| {
        BroadcastNavigationError::TimeConsistency {
            sat,
            detail: "toe - toc overflowed GPST duration".to_string(),
        }
    })?;
    let half_week = GpstDuration::from_seconds(HALF_WEEK_SECONDS);
    if toe_toc_diff < -half_week || toe_toc_diff > half_week {
        return Err(BroadcastNavigationError::TimeConsistency {
            sat,
            detail: format!(
                "|toe - toc| exceeds half GPS week (302400 s): {} s",
                toe_toc_diff.as_seconds_f64()
            ),
        });
    }

    if let Some(ttr) = eph.ttr {
        let ttr_toe_diff = ttr.checked_duration_since(eph.toe).ok_or_else(|| {
            BroadcastNavigationError::TimeConsistency {
                sat,
                detail: "ttr - toe overflowed GPST duration".to_string(),
            }
        })?;
        if ttr_toe_diff < -half_week || ttr_toe_diff > half_week {
            return Err(BroadcastNavigationError::TimeConsistency {
                sat,
                detail: format!(
                    "|ttr - toe| exceeds half GPS week (302400 s): {} s",
                    ttr_toe_diff.as_seconds_f64()
                ),
            });
        }
    }

    if eph.sva > 15 {
        return Err(BroadcastNavigationError::InvalidFieldValue {
            sat,
            field: "sva",
            detail: format!("URA index must be in 0..=15, got {}", eph.sva),
        });
    }
    if eph.svh > 63 {
        return Err(BroadcastNavigationError::InvalidFieldValue {
            sat,
            field: "svh",
            detail: format!("SV health must be in 0..=63, got {}", eph.svh),
        });
    }
    if eph.code > 3 {
        return Err(BroadcastNavigationError::InvalidFieldValue {
            sat,
            field: "code",
            detail: format!("L2 code must be in 0..=3, got {}", eph.code),
        });
    }
    if eph.iodc > 1023 {
        return Err(BroadcastNavigationError::InvalidFieldValue {
            sat,
            field: "iodc",
            detail: format!("IODC must be in 0..=1023, got {}", eph.iodc),
        });
    }
    if (eph.iodc & 0xFF) != u16::from(eph.iode) {
        return Err(BroadcastNavigationError::IodMismatch {
            sat,
            iode: eph.iode,
            iodc: eph.iodc,
        });
    }

    let finite_fields: [(&'static str, f64); 18] = [
        ("f0", eph.f0),
        ("f1", eph.f1),
        ("f2", eph.f2),
        ("a", eph.a),
        ("e", eph.e),
        ("i0", eph.i0),
        ("omg0", eph.omg0),
        ("omg", eph.omg),
        ("m0", eph.m0),
        ("deln", eph.deln),
        ("omgd", eph.omgd),
        ("idot", eph.idot),
        ("crc", eph.crc),
        ("crs", eph.crs),
        ("cuc", eph.cuc),
        ("cus", eph.cus),
        ("cic", eph.cic),
        ("cis", eph.cis),
    ];
    for (field, value) in finite_fields {
        if !value.is_finite() {
            return Err(BroadcastNavigationError::InvalidFieldValue {
                sat,
                field,
                detail: format!("value must be finite, got {value}"),
            });
        }
    }

    if eph.a <= 0.0 {
        return Err(BroadcastNavigationError::InvalidFieldValue {
            sat,
            field: "a",
            detail: format!("semi-major axis must be positive, got {}", eph.a),
        });
    }
    if !(0.0..1.0).contains(&eph.e) {
        return Err(BroadcastNavigationError::InvalidFieldValue {
            sat,
            field: "e",
            detail: format!("eccentricity must be in [0, 1), got {}", eph.e),
        });
    }

    match (sat.constellation, eph.tgd) {
        (Constellation::Gps, None) => {
            return Err(BroadcastNavigationError::MissingRequiredField { sat, field: "tgd" });
        }
        (_, Some(tgd)) if !tgd.is_finite() => {
            return Err(BroadcastNavigationError::InvalidFieldValue {
                sat,
                field: "tgd",
                detail: format!("value must be finite, got {tgd}"),
            });
        }
        _ => {}
    }

    match (sat.constellation, eph.fit) {
        (_, None) => {}
        (Constellation::Gps, Some(LnavFitInterval::Hours(hours)))
            if hours.is_finite() && hours > 0.0 => {}
        (Constellation::Gps, Some(other)) => {
            return Err(BroadcastNavigationError::InvalidFieldValue {
                sat,
                field: "fit",
                detail: format!("GPS fit interval must be positive finite hours, got {other:?}"),
            });
        }
        (Constellation::Qzss, Some(LnavFitInterval::Flag(_))) => {}
        (Constellation::Qzss, Some(other)) => {
            return Err(BroadcastNavigationError::InvalidFieldValue {
                sat,
                field: "fit",
                detail: format!("QZSS fit interval must be a 1-bit flag, got {other:?}"),
            });
        }
    }

    Ok(())
}

fn insert_or_merge(
    records: &mut BTreeMap<(SatelliteId, GpstTime, u8, u16), LnavEphemeris>,
    incoming: LnavEphemeris,
    warnings: &mut Vec<BroadcastNavigationWarning>,
) -> Result<(), BroadcastNavigationError> {
    let key = incoming.identity_key();
    let Some(existing) = records.get_mut(&key) else {
        records.insert(key, incoming);
        return Ok(());
    };

    let (sat, toe, iode, iodc) = key;
    let conflict = |field| BroadcastNavigationError::ConflictingDuplicate {
        sat,
        toe,
        iode,
        iodc,
        field,
    };

    if existing.toc != incoming.toc {
        return Err(conflict("toc"));
    }
    if existing.svh != incoming.svh {
        return Err(conflict("svh"));
    }
    if existing.sva != incoming.sva {
        return Err(conflict("sva"));
    }
    if existing.code != incoming.code {
        return Err(conflict("code"));
    }

    let real_checks: [(&'static str, f64, f64, f64); 18] = [
        ("f0", existing.f0, incoming.f0, LSB_F0),
        ("f1", existing.f1, incoming.f1, LSB_F1),
        ("f2", existing.f2, incoming.f2, LSB_F2),
        ("a", existing.sqrt_a(), incoming.sqrt_a(), LSB_SQRT_A),
        ("e", existing.e, incoming.e, LSB_ECC),
        ("i0", existing.i0, incoming.i0, LSB_ANGLE),
        ("omg0", existing.omg0, incoming.omg0, LSB_ANGLE),
        ("omg", existing.omg, incoming.omg, LSB_ANGLE),
        ("m0", existing.m0, incoming.m0, LSB_ANGLE),
        ("deln", existing.deln, incoming.deln, LSB_RATE),
        ("omgd", existing.omgd, incoming.omgd, LSB_RATE),
        ("idot", existing.idot, incoming.idot, LSB_RATE),
        ("crc", existing.crc, incoming.crc, LSB_C_METERS),
        ("crs", existing.crs, incoming.crs, LSB_C_METERS),
        ("cuc", existing.cuc, incoming.cuc, LSB_C_RAD),
        ("cus", existing.cus, incoming.cus, LSB_C_RAD),
        ("cic", existing.cic, incoming.cic, LSB_C_RAD),
        ("cis", existing.cis, incoming.cis, LSB_C_RAD),
    ];

    for (field, a_val, b_val, lsb) in real_checks {
        check_real_equivalence(a_val, b_val, lsb, field, key, warnings)?;
    }

    match (existing.tgd, incoming.tgd) {
        (None, None) => {}
        (Some(a_val), Some(b_val)) => {
            check_real_equivalence(a_val, b_val, LSB_TGD, "tgd", key, warnings)?;
        }
        (Some(_), None) | (None, Some(_)) => return Err(conflict("tgd")),
    }

    let merged_flag = merge_optional(existing.flag, incoming.flag, "flag", key, warnings)?;
    let merged_fit = merge_optional(existing.fit, incoming.fit, "fit", key, warnings)?;

    let prefer_incoming = match (existing.ttr, incoming.ttr) {
        (None, Some(_)) => true,
        (Some(existing_ttr), Some(incoming_ttr)) => incoming_ttr < existing_ttr,
        _ => false,
    };

    if prefer_incoming {
        *existing = incoming;
    }
    existing.flag = merged_flag;
    existing.fit = merged_fit;
    Ok(())
}

fn check_real_equivalence(
    a_val: f64,
    b_val: f64,
    lsb: f64,
    field: &'static str,
    key: (SatelliteId, GpstTime, u8, u16),
    warnings: &mut Vec<BroadcastNavigationWarning>,
) -> Result<(), BroadcastNavigationError> {
    let (sat, toe, iode, iodc) = key;
    match compare_quantized(a_val, b_val, lsb) {
        QuantizedComparison::Identical => Ok(()),
        QuantizedComparison::SameBin => {
            warnings.push(
                BroadcastNavigationWarning::DuplicateQuantizationDifference {
                    sat,
                    toe,
                    iode,
                    iodc,
                    field,
                },
            );
            Ok(())
        }
        QuantizedComparison::DifferentBin => Err(BroadcastNavigationError::ConflictingDuplicate {
            sat,
            toe,
            iode,
            iodc,
            field,
        }),
    }
}

fn merge_optional<T: Copy + PartialEq>(
    existing: Option<T>,
    incoming: Option<T>,
    field: &'static str,
    key: (SatelliteId, GpstTime, u8, u16),
    warnings: &mut Vec<BroadcastNavigationWarning>,
) -> Result<Option<T>, BroadcastNavigationError> {
    let (sat, toe, iode, iodc) = key;
    match (existing, incoming) {
        (None, None) => Ok(None),
        (Some(a), Some(b)) if a == b => Ok(Some(a)),
        (Some(_), Some(_)) => Err(BroadcastNavigationError::ConflictingDuplicate {
            sat,
            toe,
            iode,
            iodc,
            field,
        }),
        (Some(v), None) | (None, Some(v)) => {
            warnings.push(
                BroadcastNavigationWarning::DuplicateOptionalMetadataMerged {
                    sat,
                    toe,
                    iode,
                    iodc,
                    field,
                },
            );
            Ok(Some(v))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broadcast::BroadcastNavigationData;
    use klingsor_domain::SECONDS_PER_WEEK;

    fn sample_gps() -> LnavEphemeris {
        let toe = GpstTime::from_week_seconds(2427, 273_600.0).unwrap();
        let toc = toe;
        let ttr = Some(GpstTime::from_week_seconds(2427, 266_418.0).unwrap());
        LnavEphemeris {
            sat: SatelliteId::new(Constellation::Gps, 4),
            iode: 167,
            iodc: 423,
            sva: 0,
            svh: 0,
            code: 1,
            flag: Some(false),
            toe,
            toc,
            ttr,
            a: 5_153.685_520_172_f64.powi(2),
            e: 3.795_596_887_358e-3,
            i0: 9.725_226_247_624e-1,
            omg0: 2.814_728_215_060,
            omg: -2.898_299_130_729,
            m0: -4.866_662_817_526e-1,
            deln: 4.032_667_976_808e-9,
            omgd: -7.921_401_386_735e-9,
            idot: -1.103_617_398_666e-10,
            crc: 223.6875,
            crs: -146.5,
            cuc: -7.599_592_208_862e-6,
            cus: 8.244_067_430_496e-6,
            cic: 6.519_258_022_308e-8,
            cis: 3.725_290_298_462e-8,
            fit: Some(LnavFitInterval::Hours(4.0)),
            f0: 6.236_229_091_883e-5,
            f1: 7.958_078_640_513e-13,
            f2: 0.0,
            tgd: Some(-4.656_612_873_077e-9),
        }
    }

    fn sample_qzss() -> LnavEphemeris {
        let toe = GpstTime::from_week_seconds(2427, 270_000.0).unwrap();
        let toc = toe;
        let ttr = Some(GpstTime::from_week_seconds(2427, 266_418.0).unwrap());
        LnavEphemeris {
            sat: SatelliteId::new(Constellation::Qzss, 194),
            iode: 73,
            iodc: 841,
            sva: 1,
            svh: 1,
            code: 2,
            flag: Some(true),
            toe,
            toc,
            ttr,
            a: 6_493.266_794_205_f64.powi(2),
            e: 7.560_057_227_965e-2,
            i0: 6.869_632_978_416e-1,
            omg0: -8.207_926_690_350e-1,
            omg: -1.581_774_466_364,
            m0: -5.566_999_635_537e-1,
            deln: 3.685_153_501_435e-9,
            omgd: -3.778_371_670_060e-9,
            idot: -1.055_758_262_284e-9,
            crc: -11.125,
            crs: -230.0,
            cuc: -8.240_342_140_198e-6,
            cus: 5.358_830_094_337e-6,
            cic: -3.576_278_686_523e-7,
            cis: 2.235_174_179_077e-7,
            fit: Some(LnavFitInterval::Flag(false)),
            f0: -9.452_924_132_347e-7,
            f1: -2.273_736_754_432e-13,
            f2: 0.0,
            tgd: Some(1.396_983_861_923e-9),
        }
    }

    #[test]
    fn empty_collection_has_no_lnav_ephemerides() {
        let data = BroadcastNavigationData::empty();
        assert!(data.lnav_ephemerides().is_empty());
        assert!(data
            .lnav_ephemerides_for(SatelliteId::new(Constellation::Gps, 4))
            .is_empty());
    }

    #[test]
    fn validates_lnav_domain_invariants() {
        for bad_sat in [
            SatelliteId::new(Constellation::Gps, 0),
            SatelliteId::new(Constellation::Gps, 33),
            SatelliteId::new(Constellation::Qzss, 2),
            SatelliteId::new(Constellation::Qzss, 203),
        ] {
            let mut eph = sample_gps();
            eph.sat = bad_sat;
            assert!(matches!(
                BroadcastNavigationData::from_lnav([eph]),
                Err(BroadcastNavigationError::InvalidSatelliteId { sat }) if sat == bad_sat
            ));
        }

        let mut eph = sample_gps();
        eph.toe = GpstTime::from_seconds_since_epoch(-1);
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::TimeConsistency { .. })
        ));

        let mut eph = sample_gps();
        let half_week = GpstDuration::from_seconds(HALF_WEEK_SECONDS);
        let tick = GpstDuration::from_attoseconds(1);
        for limit in [-half_week, half_week] {
            eph.toc = eph.toe + limit;
            assert!(BroadcastNavigationData::from_lnav([eph]).is_ok());
        }
        for offset in [-half_week - tick, half_week + tick] {
            eph.toc = eph.toe + offset;
            assert!(matches!(
                BroadcastNavigationData::from_lnav([eph]),
                Err(BroadcastNavigationError::TimeConsistency { .. })
            ));
        }
        eph.toc = GpstTime::from_attoseconds_since_epoch(i128::MIN);
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::TimeConsistency { .. })
        ));

        let mut eph = sample_gps();
        eph.sva = 16;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "sva", .. })
        ));

        let mut eph = sample_gps();
        eph.svh = 64;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "svh", .. })
        ));

        let mut eph = sample_gps();
        eph.code = 4;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "code", .. })
        ));

        let mut eph = sample_gps();
        eph.iodc = 424;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::IodMismatch {
                iode: 167,
                iodc: 424,
                ..
            })
        ));

        let mut eph = sample_gps();
        eph.iode = 0;
        eph.iodc = 1024;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "iodc", .. })
        ));

        let mut eph = sample_gps();
        eph.ttr = Some(eph.toe + GpstDuration::from_seconds(HALF_WEEK_SECONDS + 1));
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::TimeConsistency { .. })
        ));

        let mut eph = sample_gps();
        eph.ttr = Some(eph.toe - GpstDuration::from_seconds(HALF_WEEK_SECONDS + 1));
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::TimeConsistency { .. })
        ));

        let mut eph = sample_gps();
        eph.ttr = Some(GpstTime::from_attoseconds_since_epoch(i128::MIN));
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::TimeConsistency { .. })
        ));

        let mut eph = sample_gps();
        eph.ttr = Some(eph.toe + GpstDuration::from_seconds(HALF_WEEK_SECONDS));
        assert!(BroadcastNavigationData::from_lnav([eph]).is_ok());

        let mut eph = sample_gps();
        eph.ttr = Some(eph.toe - GpstDuration::from_seconds(HALF_WEEK_SECONDS));
        assert!(BroadcastNavigationData::from_lnav([eph]).is_ok());

        let mut eph = sample_gps();
        eph.a = 0.0;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "a", .. })
        ));

        let mut eph = sample_gps();
        eph.e = 1.0;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "e", .. })
        ));

        let mut eph = sample_gps();
        eph.f0 = f64::NAN;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "f0", .. })
        ));

        let mut eph = sample_gps();
        eph.tgd = None;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::MissingRequiredField { field: "tgd", .. })
        ));

        let mut qzss = sample_qzss();
        qzss.tgd = None;
        assert!(BroadcastNavigationData::from_lnav([qzss]).is_ok());

        let mut qzss = sample_qzss();
        qzss.tgd = Some(f64::INFINITY);
        assert!(matches!(
            BroadcastNavigationData::from_lnav([qzss]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "tgd", .. })
        ));

        let mut eph = sample_gps();
        eph.fit = Some(LnavFitInterval::Flag(false));
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "fit", .. })
        ));

        let mut eph = sample_gps();
        eph.fit = Some(LnavFitInterval::Hours(0.0));
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "fit", .. })
        ));

        let mut eph = sample_gps();
        eph.fit = Some(LnavFitInterval::Hours(f64::NAN));
        assert!(matches!(
            BroadcastNavigationData::from_lnav([eph]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "fit", .. })
        ));

        let mut qzss = sample_qzss();
        qzss.fit = Some(LnavFitInterval::Hours(2.0));
        assert!(matches!(
            BroadcastNavigationData::from_lnav([qzss]),
            Err(BroadcastNavigationError::InvalidFieldValue { field: "fit", .. })
        ));
    }

    #[test]
    fn deduplicates_sorts_merges_metadata_and_picks_earliest_ttr() {
        let mut rec_none_ttr = sample_gps();
        rec_none_ttr.ttr = None;
        rec_none_ttr.flag = None;
        rec_none_ttr.fit = Some(LnavFitInterval::Hours(4.0));

        let mut rec_later = sample_gps();
        rec_later.ttr = Some(GpstTime::from_week_seconds(2427, 266_500.0).unwrap());
        rec_later.flag = Some(false);
        rec_later.fit = None;

        let mut rec_earliest = sample_gps();
        rec_earliest.ttr = Some(GpstTime::from_week_seconds(2427, 266_418.0).unwrap());
        rec_earliest.flag = None;
        rec_earliest.fit = None;

        let qzss = sample_qzss();
        let (data, warnings) =
            BroadcastNavigationData::from_lnav([qzss, rec_none_ttr, rec_later, rec_earliest])
                .unwrap();

        assert_eq!(data.lnav_ephemerides().len(), 2);
        assert_eq!(data.lnav_ephemerides()[0].sat, rec_earliest.sat);
        assert_eq!(data.lnav_ephemerides()[1].sat, qzss.sat);
        assert_eq!(data.lnav_ephemerides()[0].ttr, rec_earliest.ttr);
        assert_eq!(data.lnav_ephemerides()[0].flag, Some(false));
        assert_eq!(
            data.lnav_ephemerides()[0].fit,
            Some(LnavFitInterval::Hours(4.0))
        );
        assert_eq!(warnings.len(), 4);
        assert!(warnings.iter().all(|w| matches!(
            w,
            BroadcastNavigationWarning::DuplicateOptionalMetadataMerged { .. }
        )));

        // Tie on earliest ttr keeps the first record.
        let mut first = sample_gps();
        first.f0 += 1e-13;
        let second = sample_gps();
        let (data, warnings) = BroadcastNavigationData::from_lnav([first, second]).unwrap();
        assert_eq!(data.lnav_ephemerides()[0].f0, first.f0);
        assert!(matches!(
            warnings.as_slice(),
            [BroadcastNavigationWarning::DuplicateQuantizationDifference { field: "f0", .. }]
        ));
    }

    #[test]
    fn rejects_conflicting_duplicates() {
        let base = sample_gps();

        let mut f0_conflict = base;
        f0_conflict.f0 += 1e-9;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([base, f0_conflict]),
            Err(BroadcastNavigationError::ConflictingDuplicate { field: "f0", .. })
        ));

        let mut toc_conflict = base;
        toc_conflict.toc = toc_conflict.toc + GpstDuration::from_seconds(16);
        assert!(matches!(
            BroadcastNavigationData::from_lnav([base, toc_conflict]),
            Err(BroadcastNavigationError::ConflictingDuplicate { field: "toc", .. })
        ));

        for (expected, other) in [
            ("svh", LnavEphemeris { svh: 1, ..base }),
            ("sva", LnavEphemeris { sva: 1, ..base }),
            ("code", LnavEphemeris { code: 2, ..base }),
        ] {
            assert!(matches!(
                BroadcastNavigationData::from_lnav([base, other]),
                Err(BroadcastNavigationError::ConflictingDuplicate { field, .. })
                    if field == expected
            ));
        }

        let mut fit_conflict = base;
        fit_conflict.fit = Some(LnavFitInterval::Hours(6.0));
        assert!(matches!(
            BroadcastNavigationData::from_lnav([base, fit_conflict]),
            Err(BroadcastNavigationError::ConflictingDuplicate { field: "fit", .. })
        ));

        let q_base = sample_qzss();
        let mut q_none_tgd = q_base;
        q_none_tgd.tgd = None;
        let (merged, _) = BroadcastNavigationData::from_lnav([q_none_tgd, q_none_tgd]).unwrap();
        assert_eq!(merged.lnav_ephemerides().len(), 1);
        assert_eq!(merged.lnav_ephemerides()[0].tgd, None);
        assert!(matches!(
            BroadcastNavigationData::from_lnav([q_base, q_none_tgd]),
            Err(BroadcastNavigationError::ConflictingDuplicate { field: "tgd", .. })
        ));

        let mut next_toe = base;
        next_toe.toe = GpstTime::from_week_seconds(2427, 273_600.0 + 7_200.0).unwrap();
        next_toe.toc = next_toe.toe;
        assert_eq!(
            next_toe.toe_tow().unwrap() - base.toe_tow().unwrap(),
            GpstDuration::from_seconds(7_200)
        );
        assert!(next_toe.toe_tow().unwrap() < GpstDuration::from_seconds(SECONDS_PER_WEEK));
        let (data, warnings) = BroadcastNavigationData::from_lnav([base, next_toe]).unwrap();
        assert_eq!(data.lnav_ephemerides().len(), 2);
        assert!(warnings.is_empty());

        let mut pre_epoch = base;
        pre_epoch.toe = GpstTime::from_attoseconds_since_epoch(-1);
        assert_eq!(pre_epoch.gps_week(), None);
        assert_eq!(pre_epoch.toe_tow(), None);

        let end_of_week_minus_1as = GpstTime::from_seconds_since_epoch(SECONDS_PER_WEEK)
            - GpstDuration::from_attoseconds(1);
        let mut eow = base;
        eow.toe = end_of_week_minus_1as;
        assert_eq!(eow.gps_week(), Some(0));
        assert_eq!(
            eow.toe_tow(),
            Some(GpstDuration::from_seconds(SECONDS_PER_WEEK) - GpstDuration::from_attoseconds(1))
        );
    }

    #[test]
    fn checks_quantized_equivalence_and_conflicts_across_orbital_and_tgd_fields() {
        let base = sample_gps();

        let sqrt_a_base = base.sqrt_a();
        let mut sqrt_a_same = base;
        sqrt_a_same.a = (sqrt_a_base + 0.1 * LSB_SQRT_A).powi(2);
        let (_, w) = BroadcastNavigationData::from_lnav([base, sqrt_a_same]).unwrap();
        assert!(matches!(
            w.as_slice(),
            [BroadcastNavigationWarning::DuplicateQuantizationDifference { field: "a", .. }]
        ));
        let mut sqrt_a_diff = base;
        sqrt_a_diff.a = (sqrt_a_base + 2.0 * LSB_SQRT_A).powi(2);
        assert!(matches!(
            BroadcastNavigationData::from_lnav([base, sqrt_a_diff]),
            Err(BroadcastNavigationError::ConflictingDuplicate { field: "a", .. })
        ));

        let mut m0_same = base;
        m0_same.m0 += 0.1 * LSB_ANGLE;
        let (_, w) = BroadcastNavigationData::from_lnav([base, m0_same]).unwrap();
        assert!(matches!(
            w.as_slice(),
            [BroadcastNavigationWarning::DuplicateQuantizationDifference { field: "m0", .. }]
        ));
        let mut m0_diff = base;
        m0_diff.m0 += 2.0 * LSB_ANGLE;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([base, m0_diff]),
            Err(BroadcastNavigationError::ConflictingDuplicate { field: "m0", .. })
        ));

        let mut deln_same = base;
        deln_same.deln += 0.1 * LSB_RATE;
        let (_, w) = BroadcastNavigationData::from_lnav([base, deln_same]).unwrap();
        assert!(matches!(
            w.as_slice(),
            [BroadcastNavigationWarning::DuplicateQuantizationDifference { field: "deln", .. }]
        ));
        let mut deln_diff = base;
        deln_diff.deln += 2.0 * LSB_RATE;
        assert!(matches!(
            BroadcastNavigationData::from_lnav([base, deln_diff]),
            Err(BroadcastNavigationError::ConflictingDuplicate { field: "deln", .. })
        ));

        let mut tgd_same = base;
        tgd_same.tgd = Some(base.tgd.unwrap() + 0.1 * LSB_TGD);
        let (_, w) = BroadcastNavigationData::from_lnav([base, tgd_same]).unwrap();
        assert!(matches!(
            w.as_slice(),
            [BroadcastNavigationWarning::DuplicateQuantizationDifference { field: "tgd", .. }]
        ));
        let mut tgd_diff = base;
        tgd_diff.tgd = Some(base.tgd.unwrap() + 2.0 * LSB_TGD);
        assert!(matches!(
            BroadcastNavigationData::from_lnav([base, tgd_diff]),
            Err(BroadcastNavigationError::ConflictingDuplicate { field: "tgd", .. })
        ));
    }

    #[test]
    fn three_way_duplicate_merge_is_order_independent() {
        let mut a = sample_gps();
        a.ttr = None;
        a.flag = Some(false);
        a.fit = None;

        let mut b = sample_gps();
        b.ttr = Some(GpstTime::from_week_seconds(2427, 266_500.0).unwrap());
        b.flag = None;
        b.fit = Some(LnavFitInterval::Hours(4.0));

        let mut c = sample_gps();
        c.ttr = Some(GpstTime::from_week_seconds(2427, 266_418.0).unwrap());
        c.flag = None;
        c.fit = None;

        let permutations = [
            [a, b, c],
            [a, c, b],
            [b, a, c],
            [b, c, a],
            [c, a, b],
            [c, b, a],
        ];
        for recs in permutations {
            let (data, _) = BroadcastNavigationData::from_lnav(recs).unwrap();
            assert_eq!(data.lnav_ephemerides().len(), 1);
            let merged = &data.lnav_ephemerides()[0];
            assert_eq!(merged.ttr, c.ttr);
            assert_eq!(merged.flag, Some(false));
            assert_eq!(merged.fit, Some(LnavFitInterval::Hours(4.0)));
        }
    }
}
