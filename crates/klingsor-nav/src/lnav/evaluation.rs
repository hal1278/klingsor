//! IS-GPS-200 broadcast orbit and clock equations for GPS/QZSS LNAV.

use klingsor_domain::GpstTime;

use crate::constants::{
    EARTH_ROTATION_RATE_RAD_PER_S, GPS_GRAVITATIONAL_CONSTANT_M3_PER_S2 as GM,
    SPEED_OF_LIGHT_M_PER_S,
};
use crate::ephemeris::{EphemerisEvaluationError, SatelliteState};
use crate::frame::{Position, Velocity};
use crate::lnav::LnavEphemeris;

const KEPLER_TOLERANCE_RAD: f64 = 1e-13;
const KEPLER_MAX_ITERATIONS: usize = 30;

pub(crate) fn evaluate_lnav(
    eph: &LnavEphemeris,
    time: GpstTime,
) -> Result<SatelliteState, EphemerisEvaluationError> {
    let seconds_since = |reference: GpstTime| {
        time.checked_duration_since(reference)
            .map(|duration| duration.as_seconds_f64())
            .ok_or(EphemerisEvaluationError::TimeOutOfRange)
    };
    let tk = seconds_since(eph.toe)?;
    let tc = seconds_since(eph.toc)?;
    let toes = eph
        .toe_tow()
        .ok_or(EphemerisEvaluationError::TimeOutOfRange)?
        .as_seconds_f64();

    let (a, e) = (eph.a, eph.e);
    let n = (GM / (a * a * a)).sqrt() + eph.deln;
    let ecc_anomaly = eccentric_anomaly(eph.m0 + n * tk, e)?;
    let (sin_e, cos_e) = ecc_anomaly.sin_cos();
    let denom = 1.0 - e * cos_e;
    let ecc_anomaly_rate = n / denom;
    let beta = (1.0 - e * e).sqrt();

    // Argument of latitude, radius, and inclination with their harmonic corrections.
    let phi = (beta * sin_e).atan2(cos_e - e) + eph.omg;
    let phi_rate = beta * ecc_anomaly_rate / denom;
    let (sin_2phi, cos_2phi) = (2.0 * phi).sin_cos();
    let u = phi + eph.cus * sin_2phi + eph.cuc * cos_2phi;
    let r = a * denom + eph.crs * sin_2phi + eph.crc * cos_2phi;
    let i = eph.i0 + eph.idot * tk + eph.cis * sin_2phi + eph.cic * cos_2phi;
    let u_rate = phi_rate * (1.0 + 2.0 * (eph.cus * cos_2phi - eph.cuc * sin_2phi));
    let r_rate = a * e * sin_e * ecc_anomaly_rate
        + 2.0 * phi_rate * (eph.crs * cos_2phi - eph.crc * sin_2phi);
    let i_rate = eph.idot + 2.0 * phi_rate * (eph.cis * cos_2phi - eph.cic * sin_2phi);

    // Position and velocity in the orbital plane.
    let (sin_u, cos_u) = u.sin_cos();
    let (x, y) = (r * cos_u, r * sin_u);
    let x_rate = r_rate * cos_u - y * u_rate;
    let y_rate = r_rate * sin_u + x * u_rate;

    // Longitude of the ascending node in the Earth-fixed frame.
    let node = eph.omg0 + (eph.omgd - EARTH_ROTATION_RATE_RAD_PER_S) * tk
        - EARTH_ROTATION_RATE_RAD_PER_S * toes;
    let node_rate = eph.omgd - EARTH_ROTATION_RATE_RAD_PER_S;
    let (sin_n, cos_n) = node.sin_cos();
    let (sin_i, cos_i) = i.sin_cos();

    let position = [
        x * cos_n - y * cos_i * sin_n,
        x * sin_n + y * cos_i * cos_n,
        y * sin_i,
    ];
    let velocity = [
        x_rate * cos_n - y_rate * cos_i * sin_n + y * sin_i * i_rate * sin_n
            - position[1] * node_rate,
        x_rate * sin_n + y_rate * cos_i * cos_n - y * sin_i * i_rate * cos_n
            + position[0] * node_rate,
        y_rate * sin_i + y * cos_i * i_rate,
    ];

    let relativistic =
        -2.0 * (GM * a).sqrt() * e / (SPEED_OF_LIGHT_M_PER_S * SPEED_OF_LIGHT_M_PER_S);
    let clock_bias_seconds = eph.f0 + eph.f1 * tc + eph.f2 * tc * tc + relativistic * sin_e;
    let clock_drift_seconds_per_second =
        eph.f1 + 2.0 * eph.f2 * tc + relativistic * cos_e * ecc_anomaly_rate;

    let finite = position
        .iter()
        .chain(&velocity)
        .chain([&clock_bias_seconds, &clock_drift_seconds_per_second])
        .all(|value| value.is_finite());
    if !finite {
        return Err(EphemerisEvaluationError::NonFiniteState);
    }

    Ok(SatelliteState {
        position: Position::from_meters(position),
        velocity: Velocity::from_meters_per_second(velocity),
        clock_bias_seconds,
        clock_drift_seconds_per_second,
    })
}

/// Solves `M = E - e sin E` by Newton iteration.
fn eccentric_anomaly(mean_anomaly: f64, e: f64) -> Result<f64, EphemerisEvaluationError> {
    if !mean_anomaly.is_finite() {
        return Err(EphemerisEvaluationError::NonFiniteState);
    }
    let mut anomaly = mean_anomaly;
    for _ in 0..KEPLER_MAX_ITERATIONS {
        let (sin_e, cos_e) = anomaly.sin_cos();
        let step = (anomaly - e * sin_e - mean_anomaly) / (1.0 - e * cos_e);
        anomaly -= step;
        if step.abs() <= KEPLER_TOLERANCE_RAD {
            return Ok(anomaly);
        }
    }
    Err(EphemerisEvaluationError::KeplerNotConverged)
}
