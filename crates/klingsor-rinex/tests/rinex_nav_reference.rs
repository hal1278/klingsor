//! Verifies RINEX Navigation 3.04 / 4.01 normalization against MRTKLIB reference fixtures.
//!
//! `tools/mrtklib-fixtures/generate.sh` generates `fixtures/rinex_nav_reference.csv`.

use std::path::Path;

use klingsor_domain::{Constellation, GpstDuration, GpstTime, SatelliteId};
use klingsor_nav::LnavFitInterval;
use klingsor_rinex::nav::{self, RinexNavError};

const RINEX_304: &str = include_str!("fixtures/rinex_nav_304.rnx");
const RINEX_401: &str = include_str!("fixtures/rinex_nav_401.rnx");
const REFERENCE_CSV: &str = include_str!("fixtures/rinex_nav_reference.csv");

#[test]
fn rinex_304_and_401_normalize_to_identical_records() {
    let (data_304, warnings_304) = nav::parse(RINEX_304).unwrap();
    let (data_401, warnings_401) = nav::parse(RINEX_401).unwrap();

    assert!(
        warnings_304.is_empty(),
        "unexpected 3.04 warnings: {warnings_304:?}"
    );
    assert!(
        warnings_401.is_empty(),
        "unexpected 4.01 warnings: {warnings_401:?}"
    );
    assert_eq!(data_304, data_401);
    assert_eq!(data_304.lnav_ephemerides().len(), 7);

    let sats: Vec<SatelliteId> = data_304.lnav_ephemerides().iter().map(|e| e.sat).collect();
    assert_eq!(
        sats,
        vec![
            SatelliteId::new(Constellation::Gps, 4),
            SatelliteId::new(Constellation::Gps, 5),
            SatelliteId::new(Constellation::Gps, 6),
            SatelliteId::new(Constellation::Qzss, 194),
            SatelliteId::new(Constellation::Qzss, 195),
            SatelliteId::new(Constellation::Qzss, 199),
            SatelliteId::new(Constellation::Qzss, 199),
        ]
    );
    assert_eq!(
        data_304
            .lnav_ephemerides_for(SatelliteId::new(Constellation::Qzss, 194))
            .len(),
        1
    );
    let j07 = data_304.lnav_ephemerides_for(SatelliteId::new(Constellation::Qzss, 199));
    assert_eq!(j07.len(), 2);
    assert!(j07[0].toe < j07[1].toe);
    assert_eq!(j07[1].fit, Some(LnavFitInterval::Flag(true)));
    let g06 = data_304.lnav_ephemerides_for(SatelliteId::new(Constellation::Gps, 6));
    assert_eq!(g06.len(), 1);
    assert_eq!(g06[0].sva, 15);
    assert_eq!(g06[0].f2, 1.110223024625e-16);
    assert_eq!(g06[0].toc - g06[0].toe, GpstDuration::from_seconds(16));
    assert_eq!(
        g06[0].toe - g06[0].ttr.unwrap(),
        GpstDuration::from_seconds(60)
    );
    assert!(data_304
        .lnav_ephemerides_for(SatelliteId::new(Constellation::Gps, 1))
        .is_empty());
}

#[test]
fn normalized_records_match_mrtklib_reference() {
    let (data, warnings) = nav::parse(RINEX_304).unwrap();
    assert!(warnings.is_empty());

    let rows: Vec<&str> = REFERENCE_CSV
        .lines()
        .filter(|line| !line.starts_with('#'))
        .skip(1)
        .collect();
    assert_eq!(rows.len(), data.lnav_ephemerides().len());

    for (eph, row) in data.lnav_ephemerides().iter().zip(rows) {
        let cols: Vec<&str> = row.split(',').collect();
        assert_eq!(cols.len(), 34, "unexpected column count: {row}");

        let expected_constellation = match cols[0] {
            "gps" => Constellation::Gps,
            "qzss" => Constellation::Qzss,
            other => panic!("unexpected constellation: {other}"),
        };
        let expected_sat = SatelliteId::new(expected_constellation, cols[1].parse().unwrap());
        assert_eq!(eph.sat, expected_sat);
        assert_eq!(eph.iode, cols[2].parse::<u8>().unwrap());
        assert_eq!(eph.iodc, cols[3].parse::<u16>().unwrap());
        assert_eq!(eph.sva, cols[4].parse::<u8>().unwrap());
        assert_eq!(eph.svh, cols[5].parse::<u8>().unwrap());
        assert_eq!(eph.code, cols[6].parse::<u8>().unwrap());
        let expected_flag = match cols[7] {
            "0" => false,
            "1" => true,
            other => panic!("unexpected L2 P flag value: {other}"),
        };
        assert_eq!(eph.flag, Some(expected_flag));

        let toe_week: u32 = cols[8].parse().unwrap();
        let toes: f64 = cols[9].parse().unwrap();
        let toc_week: u32 = cols[10].parse().unwrap();
        let toc_s: f64 = cols[11].parse().unwrap();
        let ttr_week: u32 = cols[12].parse().unwrap();
        let ttr_s: f64 = cols[13].parse().unwrap();

        assert_eq!(eph.gps_week(), Some(toe_week));
        assert_eq!(
            eph.toe_tow(),
            Some(GpstDuration::try_from_seconds_f64(toes).unwrap())
        );
        assert_eq!(
            eph.toe,
            GpstTime::from_week_seconds(toe_week, toes).unwrap()
        );
        assert_eq!(
            eph.toc,
            GpstTime::from_week_seconds(toc_week, toc_s).unwrap()
        );
        assert_eq!(
            eph.ttr,
            Some(GpstTime::from_week_seconds(ttr_week, ttr_s).unwrap())
        );

        let f = |idx: usize| cols[idx].parse::<f64>().unwrap();
        assert_eq!(eph.a, f(14));
        assert_eq!(eph.e, f(15));
        assert_eq!(eph.i0, f(16));
        assert_eq!(eph.omg0, f(17));
        assert_eq!(eph.omg, f(18));
        assert_eq!(eph.m0, f(19));
        assert_eq!(eph.deln, f(20));
        assert_eq!(eph.omgd, f(21));
        assert_eq!(eph.idot, f(22));
        assert_eq!(eph.crc, f(23));
        assert_eq!(eph.crs, f(24));
        assert_eq!(eph.cuc, f(25));
        assert_eq!(eph.cus, f(26));
        assert_eq!(eph.cic, f(27));
        assert_eq!(eph.cis, f(28));

        let mrtk_fit = f(29);
        match eph.sat.constellation {
            Constellation::Gps => assert_eq!(eph.fit, Some(LnavFitInterval::Hours(mrtk_fit))),
            Constellation::Qzss => {
                // MRTKLIB maps QZSS fit flag 0 -> 1.0 and 1 -> 2.0.
                let expected_flag = match mrtk_fit {
                    1.0 => false,
                    2.0 => true,
                    other => panic!("unexpected QZSS MRTKLIB fit value: {other}"),
                };
                assert_eq!(eph.fit, Some(LnavFitInterval::Flag(expected_flag)));
            }
        }

        assert_eq!(eph.f0, f(30));
        assert_eq!(eph.f1, f(31));
        assert_eq!(eph.f2, f(32));
        assert_eq!(eph.tgd, Some(f(33)));
    }
}

#[test]
fn read_loads_fixture_and_reports_io_error() {
    let fixture_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rinex_nav_304.rnx");
    let (from_file, warnings) = nav::read(&fixture_path).unwrap();
    let (from_str, _) = nav::parse(RINEX_304).unwrap();
    assert!(warnings.is_empty());
    assert_eq!(from_file, from_str);

    let missing = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/does_not_exist.rnx");
    assert!(matches!(nav::read(&missing), Err(RinexNavError::Io(_))));
}
