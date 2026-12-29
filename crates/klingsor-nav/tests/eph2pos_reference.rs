//! Compares broadcast ephemeris evaluation with MRTKLIB `eph2pos` reference values.
//!
//! `tools/mrtklib-fixtures/generate.sh` generates the fixture.

use klingsor_domain::{Constellation, GpstDuration, GpstTime, SatelliteId, SignalCode, SignalSpec};
use klingsor_nav::{
    select_ephemeris, BroadcastNavigationData, LnavEphemeris, SatelliteState, SelectedEphemeris,
};

const FIXTURE: &str = include_str!("fixtures/eph2pos.csv");

// Both sides use the same equations, so only `f64` rounding differs: mainly the
// node angle (some 20 rad, one ulp is ~0.15 um at the QZSS radius) and the clock
// bias (up to 2.4e-4 s).
const POSITION_TOLERANCE_M: f64 = 2e-7;
const CLOCK_TOLERANCE_S: f64 = 1e-19;
// Central-difference truncation error grows with the step squared, and rounding
// error grows as the step shrinks; at 0.125 s both stay below 1e-6 m/s.
const DERIVATIVE_STEP: GpstDuration = GpstDuration::from_milliseconds(125);
const VELOCITY_TOLERANCE_M_PER_S: f64 = 2e-6;
const CLOCK_DRIFT_TOLERANCE_S_PER_S: f64 = 5e-19;

struct Case {
    row: &'static str,
    eph: LnavEphemeris,
    selected: SelectedEphemeris,
    time: GpstTime,
    position_m: [f64; 3],
    clock_bias_s: f64,
}

fn cases() -> Vec<Case> {
    let rows = FIXTURE.lines().filter(|line| !line.starts_with('#'));
    let cases: Vec<Case> = rows.skip(1).map(parse_case).collect();
    assert!(!cases.is_empty(), "fixture has no cases");
    cases
}

fn parse_case(row: &'static str) -> Case {
    let mut cols = row.split(',');
    let mut next = || {
        cols.next()
            .unwrap_or_else(|| panic!("unexpected column count: {row}"))
    };
    let constellation = match next() {
        "gps" => Constellation::Gps,
        "qzss" => Constellation::Qzss,
        other => panic!("unknown constellation: {other}"),
    };
    let prn: u16 = next().parse().unwrap();
    let iode: u8 = next().parse().unwrap();
    let iodc: u16 = next().parse().unwrap();
    let toe_week: u32 = next().parse().unwrap();
    let toes: f64 = next().parse().unwrap();
    let toc_week: u32 = next().parse().unwrap();
    let toc_s: f64 = next().parse().unwrap();
    let values: Vec<f64> = cols.map(|v| v.parse().unwrap()).collect();
    let [a, e, i0, omg0, omg, m0, deln, omgd, idot, crc, crs, cuc, cus, cic, cis, f0, f1, f2, tgd, offset_s, x_m, y_m, z_m, clock_bias_s] =
        values[..]
    else {
        panic!("unexpected column count: {row}");
    };
    // MRTKLIB numbers QZSS satellites by PRN.
    let sat = SatelliteId::new(constellation, prn);
    let toe = GpstTime::from_week_seconds(toe_week, toes).unwrap();
    let eph = LnavEphemeris {
        sat,
        iode,
        iodc,
        sva: 0,
        svh: 0,
        code: 0,
        flag: None,
        toe,
        toc: GpstTime::from_week_seconds(toc_week, toc_s).unwrap(),
        ttr: None,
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
        fit: None,
        f0,
        f1,
        f2,
        tgd: Some(tgd),
    };
    let (data, _) = BroadcastNavigationData::from_lnav([eph]).unwrap();
    Case {
        row,
        eph,
        selected: select_ephemeris(&data, SignalSpec::new(sat, SignalCode::L1CA), toe).unwrap(),
        time: toe + GpstDuration::try_from_seconds_f64(offset_s).unwrap(),
        position_m: [x_m, y_m, z_m],
        clock_bias_s,
    }
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let [x, y, z] = core::array::from_fn(|i| a[i] - b[i]);
    f64::hypot(f64::hypot(x, y), z)
}

#[test]
fn fixture_retains_orbit_and_clock_coverage() {
    let cases = cases();
    for system in [Constellation::Gps, Constellation::Qzss] {
        let rows = || cases.iter().filter(|c| c.eph.sat.constellation == system);
        assert!(
            rows().any(|c| c.time < c.eph.toe),
            "missing {system:?} before toe"
        );
        assert!(
            rows().any(|c| c.time == c.eph.toe),
            "missing {system:?} at toe"
        );
        assert!(
            rows().any(|c| c.time > c.eph.toe),
            "missing {system:?} after toe"
        );
    }
    assert!(
        cases.iter().any(|c| c.eph.toe != c.eph.toc),
        "missing distinct toe and toc"
    );
    // A nonzero f2 sampled only at toc would not exercise the quadratic term.
    assert!(
        cases.iter().any(|c| {
            let dt = (c.time - c.eph.toc).as_seconds_f64();
            (c.eph.f2 * dt * dt).abs() > CLOCK_TOLERANCE_S
        }),
        "missing a measurable quadratic clock correction"
    );
    assert!(
        cases
            .iter()
            .any(|c| { c.time.to_week_tow().unwrap().0 != c.eph.toe.to_week_tow().unwrap().0 }),
        "missing a sample across a GPS week boundary"
    );
}

#[test]
fn position_and_clock_match_mrtklib() {
    for case in cases() {
        let state = case.selected.evaluate(case.time).unwrap();
        let position_error = distance(state.position().meters(), case.position_m);
        let clock_error = state.clock_bias_seconds() - case.clock_bias_s;
        assert!(
            position_error <= POSITION_TOLERANCE_M,
            "position error {position_error} m: {}",
            case.row
        );
        assert!(
            clock_error.abs() <= CLOCK_TOLERANCE_S,
            "clock error {clock_error} s: {}",
            case.row
        );
    }
}

#[test]
fn velocity_and_clock_drift_match_central_differences() {
    let span_s = 2.0 * DERIVATIVE_STEP.as_seconds_f64();
    for case in cases() {
        let at = |time: GpstTime| -> SatelliteState { case.selected.evaluate(time).unwrap() };
        let before = at(case.time - DERIVATIVE_STEP);
        let state = at(case.time);
        let after = at(case.time + DERIVATIVE_STEP);
        let velocity: [f64; 3] = core::array::from_fn(|i| {
            (after.position().meters()[i] - before.position().meters()[i]) / span_s
        });
        let drift = (after.clock_bias_seconds() - before.clock_bias_seconds()) / span_s;

        let velocity_error = distance(state.velocity().meters_per_second(), velocity);
        let drift_error = state.clock_drift_seconds_per_second() - drift;
        assert!(
            velocity_error <= VELOCITY_TOLERANCE_M_PER_S,
            "velocity error {velocity_error} m/s: {}",
            case.row
        );
        assert!(
            drift_error.abs() <= CLOCK_DRIFT_TOLERANCE_S_PER_S,
            "clock drift error {drift_error} s/s: {}",
            case.row
        );
    }
}
