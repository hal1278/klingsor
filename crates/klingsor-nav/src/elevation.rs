use nalgebra::Vector3;

use crate::constants::WGS84_FLATTENING;
use crate::frame::{Ecef, Position};

/// Elevation of `target` above the local horizontal plane at `receiver`, in radians.
///
/// The plane is perpendicular to the WGS 84 ellipsoid normal. The normal is
/// exact on the ellipsoid and within `1e-5 rad` up to 10 km from it.
#[must_use]
pub fn elevation_radians(receiver: Position<Ecef>, target: Position<Ecef>) -> f64 {
    let [x, y, z] = receiver.meters();
    let axis_ratio = 1.0 - WGS84_FLATTENING;
    let up = Vector3::new(x, y, z / (axis_ratio * axis_ratio));
    let line_of_sight = target.vector() - receiver.vector();

    up.dot(&line_of_sight)
        .atan2(up.cross(&line_of_sight).norm())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_is_measured_from_the_ellipsoid_tangent_plane() {
        const SEMI_MAJOR_AXIS_M: f64 = 6_378_137.0;
        const ECCENTRICITY_SQUARED: f64 = 6.694_379_990_14e-3;
        const RANGE_M: f64 = 2.2e7;

        for latitude_deg in [-90.0_f64, -35.0, 0.0, 45.0] {
            let (sin_lat, cos_lat) = latitude_deg.to_radians().sin_cos();
            let normal_radius =
                SEMI_MAJOR_AXIS_M / (1.0 - ECCENTRICITY_SQUARED * sin_lat * sin_lat).sqrt();
            let receiver = [
                normal_radius * cos_lat,
                0.0,
                normal_radius * (1.0 - ECCENTRICITY_SQUARED) * sin_lat,
            ];
            for elevation_deg in [-60.0_f64, -0.01, 0.01, 30.0, 90.0] {
                // North is (-sin, 0, cos) and up is (cos, 0, sin) on the prime meridian.
                let (sin_el, cos_el) = elevation_deg.to_radians().sin_cos();
                let target = [
                    receiver[0] + RANGE_M * (sin_el * cos_lat - cos_el * sin_lat),
                    0.0,
                    receiver[2] + RANGE_M * (sin_el * sin_lat + cos_el * cos_lat),
                ];

                let actual = elevation_radians(
                    Position::from_meters(receiver),
                    Position::from_meters(target),
                );
                assert!(
                    (actual - elevation_deg.to_radians()).abs() <= 1e-9,
                    "latitude {latitude_deg}, elevation {elevation_deg}: {actual}"
                );
            }
        }
    }
}
