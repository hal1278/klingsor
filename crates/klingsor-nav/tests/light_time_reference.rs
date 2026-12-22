//! Compares the light-time solver with MRTKLIB reference values.
//!
//! `tools/mrtklib-fixtures/generate.sh` generates the fixture.

use core::convert::Infallible;

use klingsor_domain::{GpstDuration, GpstTime};
use klingsor_nav::{solve_light_time, EarthOrientation, EarthOrientationSpec, Position, Velocity};

const FIXTURE: &str = include_str!("fixtures/light_time.csv");

// MRTKLIB `geodist` applies first-order Sagnac; the second-order term is ~0.1 mm (GPS) / ~0.3 mm (QZSS).
const RANGE_TOLERANCE_M: f64 = 5e-4;
// Covers second-order Sagnac rate and central-difference error.
const RANGE_RATE_TOLERANCE_M_PER_S: f64 = 1e-6;

#[test]
fn range_and_range_rate_match_mrtklib() {
    let start_time = GpstTime::from_seconds_since_epoch(1_450_000_000);
    let earth_orientation = EarthOrientation::new(EarthOrientationSpec::RotationOnly, start_time);

    let mut cases = 0;
    let rows = FIXTURE.lines().filter(|line| !line.starts_with('#'));
    for row in rows.skip(1) {
        let values: Vec<f64> = row.split(',').map(|v| v.parse().unwrap()).collect();
        let [rx_x, rx_y, rx_z, tx_x, tx_y, tx_z, tx_vx, tx_vy, tx_vz, range_m, range_rate_m_per_s] =
            values[..]
        else {
            panic!("unexpected column count: {row}");
        };
        let tx_velocity = [tx_vx, tx_vy, tx_vz];

        // Must be invariant to accumulated frame rotation.
        for elapsed_s in [0, 12_345] {
            let reception_time = start_time + GpstDuration::from_seconds(elapsed_s);
            let (rx_position, rx_velocity) = earth_orientation.ecef_to_inertial(
                reception_time,
                Position::from_meters([rx_x, rx_y, rx_z]),
                Velocity::from_meters_per_second([0.0; 3]),
            );
            let solution = solve_light_time(reception_time, rx_position, rx_velocity, |time| {
                let offset_s = (time - reception_time).as_seconds_f64();
                let [vx, vy, vz] = tx_velocity;
                Ok::<_, Infallible>(earth_orientation.ecef_to_inertial(
                    time,
                    Position::from_meters([
                        tx_x + vx * offset_s,
                        tx_y + vy * offset_s,
                        tx_z + vz * offset_s,
                    ]),
                    Velocity::from_meters_per_second(tx_velocity),
                ))
            })
            .unwrap();

            let range_error = solution.range_meters() - range_m;
            let range_rate_error = solution.range_rate_meters_per_second() - range_rate_m_per_s;
            assert!(
                range_error.abs() <= RANGE_TOLERANCE_M,
                "range error {range_error} m: {row}"
            );
            assert!(
                range_rate_error.abs() <= RANGE_RATE_TOLERANCE_M_PER_S,
                "range rate error {range_rate_error} m/s: {row}"
            );
        }
        cases += 1;
    }
    assert!(cases > 0, "fixture has no cases");
}
