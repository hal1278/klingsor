use core::fmt;

use klingsor_domain::GpstTime;
use nalgebra::{Rotation3, Vector3};

use crate::frame::{Ecef, Inertial, Position, Velocity};

// WGS84
const EARTH_ROTATION_RATE_RAD_PER_S: f64 = 7.292_115_146_7e-5;

const EARTH_ROTATION_VECTOR_RAD_PER_S: Vector3<f64> =
    Vector3::new(0.0, 0.0, EARTH_ROTATION_RATE_RAD_PER_S);

/// Model for converting between [`Ecef`] and [`Inertial`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EarthOrientationSpec {
    /// Earth rotation angle only, aligned with [`Ecef`] at scenario start (not GCRS).
    RotationOnly,
}

impl EarthOrientationSpec {
    /// Rejects inertial-native inputs (e.g. TLE, TEME) when the realized frame is not GCRS.
    pub const fn validate_inertial_native_input(self) -> Result<(), EarthOrientationError> {
        match self {
            Self::RotationOnly => {
                Err(EarthOrientationError::InertialNativeInputUnsupported { spec: self })
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EarthOrientationError {
    InertialNativeInputUnsupported { spec: EarthOrientationSpec },
}

impl fmt::Display for EarthOrientationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InertialNativeInputUnsupported { spec } => write!(
                f,
                "inertial-native input is not supported by Earth orientation model {spec:?}"
            ),
        }
    }
}

impl std::error::Error for EarthOrientationError {}

/// Conversion between [`Ecef`] and [`Inertial`] for one run.
///
/// [`Inertial`] values from instances with different specs or reference epochs
/// are not comparable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EarthOrientation {
    spec: EarthOrientationSpec,
    reference_epoch: GpstTime,
}

impl EarthOrientation {
    /// Uses `scenario_start_time` as the axis-alignment epoch for `RotationOnly`.
    #[must_use]
    pub const fn new(spec: EarthOrientationSpec, scenario_start_time: GpstTime) -> Self {
        Self {
            spec,
            reference_epoch: scenario_start_time,
        }
    }

    /// Converts an ECEF state at `time` to [`Inertial`].
    ///
    /// # Panics
    ///
    /// Panics if `time - scenario_start_time` overflows `GpstDuration`.
    #[must_use]
    pub fn ecef_to_inertial(
        &self,
        time: GpstTime,
        position: Position<Ecef>,
        velocity: Velocity<Ecef>,
    ) -> (Position<Inertial>, Velocity<Inertial>) {
        let rotation = self.inertial_from_ecef(time);
        let earth_rotation_velocity = EARTH_ROTATION_VECTOR_RAD_PER_S.cross(position.vector());

        (
            Position::from_vector(rotation * position.vector()),
            Velocity::from_vector(rotation * (velocity.vector() + earth_rotation_velocity)),
        )
    }

    /// Converts an [`Inertial`] state at `time` to [`Ecef`].
    ///
    /// # Panics
    ///
    /// Panics if `time - scenario_start_time` overflows `GpstDuration`.
    #[must_use]
    pub fn inertial_to_ecef(
        &self,
        time: GpstTime,
        position: Position<Inertial>,
        velocity: Velocity<Inertial>,
    ) -> (Position<Ecef>, Velocity<Ecef>) {
        let rotation = self.inertial_from_ecef(time).inverse();
        let ecef_position = rotation * position.vector();
        let earth_rotation_velocity = EARTH_ROTATION_VECTOR_RAD_PER_S.cross(&ecef_position);

        (
            Position::from_vector(ecef_position),
            Velocity::from_vector(rotation * velocity.vector() - earth_rotation_velocity),
        )
    }

    fn inertial_from_ecef(&self, time: GpstTime) -> Rotation3<f64> {
        match self.spec {
            EarthOrientationSpec::RotationOnly => {
                let elapsed_s = (time - self.reference_epoch).as_seconds_f64();
                Rotation3::from_axis_angle(
                    &Vector3::z_axis(),
                    EARTH_ROTATION_RATE_RAD_PER_S * elapsed_s,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klingsor_domain::GpstDuration;

    const START_TIME: GpstTime = GpstTime::from_seconds_since_epoch(1_450_000_000);
    const RECEIVER_M: [f64; 3] = [-3_961_905.0, 3_348_994.0, 3_698_212.0];
    const SATELLITE_M: [f64; 3] = [15_600_000.0, -7_540_000.0, 20_140_000.0];
    const SATELLITE_M_PER_S: [f64; 3] = [-1_200.0, 2_300.0, 900.0];

    fn earth_orientation() -> EarthOrientation {
        EarthOrientation::new(EarthOrientationSpec::RotationOnly, START_TIME)
    }

    fn assert_close(actual: [f64; 3], expected: [f64; 3], tolerance: f64) {
        for (a, e) in actual.into_iter().zip(expected) {
            assert!(
                (a - e).abs() <= tolerance,
                "{actual:?} != {expected:?} within {tolerance}"
            );
        }
    }

    #[test]
    fn frames_coincide_at_scenario_start_time() {
        let (position, velocity) = earth_orientation().ecef_to_inertial(
            START_TIME,
            Position::from_meters(SATELLITE_M),
            Velocity::from_meters_per_second(SATELLITE_M_PER_S),
        );

        assert_eq!(position.meters(), SATELLITE_M);
        let [x, y, _] = SATELLITE_M;
        let [vx, vy, vz] = SATELLITE_M_PER_S;
        assert_close(
            velocity.meters_per_second(),
            [
                vx - EARTH_ROTATION_RATE_RAD_PER_S * y,
                vy + EARTH_ROTATION_RATE_RAD_PER_S * x,
                vz,
            ],
            1e-9,
        );
    }

    #[test]
    fn round_trip_preserves_position_and_velocity() {
        for elapsed_s in [-86_400, -1, 0, 1, 30, 3_600, 86_400, 604_800] {
            let time = START_TIME + GpstDuration::from_seconds(elapsed_s);
            let (position, velocity) = earth_orientation().ecef_to_inertial(
                time,
                Position::from_meters(SATELLITE_M),
                Velocity::from_meters_per_second(SATELLITE_M_PER_S),
            );
            let (position, velocity) =
                earth_orientation().inertial_to_ecef(time, position, velocity);

            assert_close(position.meters(), SATELLITE_M, 1e-7);
            assert_close(velocity.meters_per_second(), SATELLITE_M_PER_S, 1e-10);
        }
    }

    #[test]
    fn earth_fixed_point_rotates_eastward_in_inertial_frame() {
        let radius_m = 6_378_137.0;
        let speed_m_per_s = radius_m * EARTH_ROTATION_RATE_RAD_PER_S;
        let quarter_turn = GpstDuration::try_from_seconds_f64(
            core::f64::consts::FRAC_PI_2 / EARTH_ROTATION_RATE_RAD_PER_S,
        )
        .unwrap();

        let (position, velocity) = earth_orientation().ecef_to_inertial(
            START_TIME + quarter_turn,
            Position::from_meters([radius_m, 0.0, 0.0]),
            Velocity::from_meters_per_second([0.0; 3]),
        );

        assert_close(position.meters(), [0.0, radius_m, 0.0], 1e-7);
        assert_close(
            velocity.meters_per_second(),
            [-speed_m_per_s, 0.0, 0.0],
            1e-10,
        );
    }

    #[test]
    fn earth_rotation_rate_matches_stellar_day() {
        // IERS stellar day (s).
        let stellar_day = GpstDuration::try_from_seconds_f64(86_164.098_903_691).unwrap();
        let equator_m = [6_378_137.0, 0.0, 0.0];

        let (position, velocity) = earth_orientation().ecef_to_inertial(
            START_TIME + stellar_day,
            Position::from_meters(equator_m),
            Velocity::from_meters_per_second([0.0; 3]),
        );

        // A rate rounded to 7.292115e-5 rad/s would miss by about 0.08 m.
        assert_close(position.meters(), equator_m, 1e-3);
        assert_close(velocity.meters_per_second(), [0.0, 465.1011, 0.0], 1e-4);
    }

    #[test]
    fn inertial_velocity_is_time_derivative_of_inertial_position() {
        let time = START_TIME + GpstDuration::from_seconds(5_000);
        let inertial_at = |offset_s: i64| {
            let position =
                core::array::from_fn(|i| SATELLITE_M[i] + SATELLITE_M_PER_S[i] * offset_s as f64);
            earth_orientation().ecef_to_inertial(
                time + GpstDuration::from_seconds(offset_s),
                Position::from_meters(position),
                Velocity::from_meters_per_second(SATELLITE_M_PER_S),
            )
        };

        let (before, _) = inertial_at(-1);
        let (_, velocity) = inertial_at(0);
        let (after, _) = inertial_at(1);
        let derivative = core::array::from_fn(|i| (after.meters()[i] - before.meters()[i]) / 2.0);

        // Central-difference truncation is at most omega^3 * |r| / 6 + omega^2 * |v| / 2,
        // about 1e-5 m/s here.
        assert_close(velocity.meters_per_second(), derivative, 1e-4);
    }

    #[test]
    fn earth_fixed_receiver_keeps_radius_and_height_above_equator() {
        let (position, velocity) = earth_orientation().ecef_to_inertial(
            START_TIME + GpstDuration::from_seconds(12_345),
            Position::from_meters(RECEIVER_M),
            Velocity::from_meters_per_second([0.0; 3]),
        );
        let [x, y, z] = position.meters();
        let [vx, vy, vz] = velocity.meters_per_second();
        let axis_distance_m = RECEIVER_M[0].hypot(RECEIVER_M[1]);

        assert!((x.hypot(y) - axis_distance_m).abs() < 1e-7);
        assert_eq!(z, RECEIVER_M[2]);
        assert!((vx.hypot(vy) - EARTH_ROTATION_RATE_RAD_PER_S * axis_distance_m).abs() < 1e-10);
        assert_eq!(vz, 0.0);
    }

    #[test]
    fn rotation_only_rejects_inertial_native_input() {
        assert_eq!(
            EarthOrientationSpec::RotationOnly.validate_inertial_native_input(),
            Err(EarthOrientationError::InertialNativeInputUnsupported {
                spec: EarthOrientationSpec::RotationOnly,
            })
        );
    }
}
