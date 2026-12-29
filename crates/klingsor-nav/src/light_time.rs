use core::fmt;

use klingsor_domain::{GpstDuration, GpstTime};

use crate::constants::SPEED_OF_LIGHT_M_PER_S;
use crate::frame::{Inertial, Position, Velocity};

const RESIDUAL_TOLERANCE_S: f64 = 1e-16;
const MAX_ITERATIONS: usize = 10;

fn is_finite_vector(vector: &nalgebra::Vector3<f64>) -> bool {
    vector.iter().all(|component| component.is_finite())
}

/// Geometric light-time solution in vacuum (excludes clock, group, and atmospheric delays).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightTimeSolution {
    transmission_time: GpstTime,
    light_time_seconds: f64,
    range_meters: f64,
    range_rate_meters_per_second: f64,
}

impl LightTimeSolution {
    #[must_use]
    pub const fn transmission_time(&self) -> GpstTime {
        self.transmission_time
    }

    #[must_use]
    pub const fn light_time_seconds(&self) -> f64 {
        self.light_time_seconds
    }

    #[must_use]
    pub const fn range_meters(&self) -> f64 {
        self.range_meters
    }

    /// Derivative `d(range)/d(t_rx)`, positive while the range grows.
    #[must_use]
    pub const fn range_rate_meters_per_second(&self) -> f64 {
        self.range_rate_meters_per_second
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightTimeError<E> {
    TransmitterState(E),
    NonFiniteGeometry,
    CoincidentPositions,
    TransmissionTimeOutOfRange,
    NotConverged,
}

impl<E: fmt::Display> fmt::Display for LightTimeError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TransmitterState(error) => {
                write!(f, "transmitter state evaluation failed: {error}")
            }
            Self::NonFiniteGeometry => write!(f, "light-time geometry must be finite"),
            Self::CoincidentPositions => {
                write!(f, "transmitter and receiver positions must not coincide")
            }
            Self::TransmissionTimeOutOfRange => write!(f, "transmission time out of range"),
            Self::NotConverged => write!(
                f,
                "light-time equation did not converge in {MAX_ITERATIONS} iterations"
            ),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for LightTimeError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::TransmitterState(error) => Some(error),
            _ => None,
        }
    }
}

/// Solves `t_rx - t_tx = |r_rx(t_rx) - r_tx(t_tx)| / c` for the geometric transmission time.
///
/// `transmitter_state` is evaluated starting at `reception_time` and must return
/// the transmitter inertial `(position, velocity)` at the requested GPST. All states
/// must share one [`EarthOrientation`](crate::EarthOrientation), so Earth rotation
/// during propagation is already included without a separate Sagnac correction.
pub fn solve_light_time<E>(
    reception_time: GpstTime,
    receiver_position: Position<Inertial>,
    receiver_velocity: Velocity<Inertial>,
    mut transmitter_state: impl FnMut(GpstTime) -> Result<(Position<Inertial>, Velocity<Inertial>), E>,
) -> Result<LightTimeSolution, LightTimeError<E>> {
    if !is_finite_vector(receiver_position.vector())
        || !is_finite_vector(receiver_velocity.vector())
    {
        return Err(LightTimeError::NonFiniteGeometry);
    }

    let mut transmission_time = reception_time;

    for _ in 0..MAX_ITERATIONS {
        let (position, velocity) =
            transmitter_state(transmission_time).map_err(LightTimeError::TransmitterState)?;
        if !is_finite_vector(position.vector()) || !is_finite_vector(velocity.vector()) {
            return Err(LightTimeError::NonFiniteGeometry);
        }

        let line_of_sight = position.vector() - receiver_position.vector();
        let range_meters = line_of_sight.norm();
        if !range_meters.is_finite() {
            return Err(LightTimeError::NonFiniteGeometry);
        }
        if range_meters == 0.0 {
            return Err(LightTimeError::CoincidentPositions);
        }

        let computed_light_time_seconds = range_meters / SPEED_OF_LIGHT_M_PER_S;
        let current_light_time_seconds = reception_time
            .checked_duration_since(transmission_time)
            .ok_or(LightTimeError::TransmissionTimeOutOfRange)?
            .as_seconds_f64();

        if (current_light_time_seconds - computed_light_time_seconds).abs() <= RESIDUAL_TOLERANCE_S
        {
            let direction = line_of_sight / range_meters;
            let relative_velocity = velocity.vector() - receiver_velocity.vector();
            // Differentiating wrt t_rx gives range_rate = u . (v_tx * (1 - range_rate / c) - v_rx).
            let range_rate_meters_per_second = direction.dot(&relative_velocity)
                / (1.0 + direction.dot(velocity.vector()) / SPEED_OF_LIGHT_M_PER_S);
            if !range_rate_meters_per_second.is_finite() {
                return Err(LightTimeError::NonFiniteGeometry);
            }

            return Ok(LightTimeSolution {
                transmission_time,
                light_time_seconds: computed_light_time_seconds,
                range_meters,
                range_rate_meters_per_second,
            });
        }

        transmission_time = GpstDuration::try_from_seconds_f64(computed_light_time_seconds)
            .ok()
            .and_then(|light_time| reception_time.checked_sub(light_time))
            .ok_or(LightTimeError::TransmissionTimeOutOfRange)?;
    }

    Err(LightTimeError::NotConverged)
}

#[cfg(test)]
mod tests {
    use core::convert::Infallible;

    use super::*;
    use crate::{EarthOrientation, EarthOrientationSpec, Ecef};

    const START_TIME: GpstTime = GpstTime::from_seconds_since_epoch(1_450_000_000);
    const RECEIVER_M: [f64; 3] = [-3_961_905.0, 3_348_994.0, 3_698_212.0];

    type InertialState = (Position<Inertial>, Velocity<Inertial>);

    fn inertial(time: GpstTime, position: [f64; 3], velocity: [f64; 3]) -> InertialState {
        EarthOrientation::new(EarthOrientationSpec::RotationOnly, START_TIME).ecef_to_inertial(
            time,
            Position::<Ecef>::from_meters(position),
            Velocity::<Ecef>::from_meters_per_second(velocity),
        )
    }

    // Circular GPS-like orbit visible from `RECEIVER_M`.
    fn satellite(time: GpstTime) -> InertialState {
        const RADIUS_M: f64 = 26_560_000.0;
        const RATE_RAD_PER_S: f64 = 1.458_5e-4;
        let (sin_i, cos_i) = 55.0_f64.to_radians().sin_cos();
        let (sin_n, cos_n) = 110.0_f64.to_radians().sin_cos();
        let elapsed_s = (time - START_TIME).as_seconds_f64();
        let (sin_u, cos_u) = (0.4 + RATE_RAD_PER_S * elapsed_s).sin_cos();

        let to_frame = |x: f64, y: f64| {
            nalgebra::Vector3::new(
                x * cos_n - y * cos_i * sin_n,
                x * sin_n + y * cos_i * cos_n,
                y * sin_i,
            ) * RADIUS_M
        };
        (
            Position::from_vector(to_frame(cos_u, sin_u)),
            Velocity::from_vector(to_frame(-sin_u, cos_u) * RATE_RAD_PER_S),
        )
    }

    fn solve_satellite(reception_time: GpstTime) -> LightTimeSolution {
        let (position, velocity) = inertial(reception_time, RECEIVER_M, [0.0; 3]);
        solve_light_time(reception_time, position, velocity, |time| {
            Ok::<_, Infallible>(satellite(time))
        })
        .unwrap()
    }

    #[test]
    fn solution_satisfies_light_time_equation() {
        for elapsed_s in [0, 1, 600, 3_600] {
            let reception_time = START_TIME + GpstDuration::from_seconds(elapsed_s);
            let solution = solve_satellite(reception_time);

            let (receiver, _) = inertial(reception_time, RECEIVER_M, [0.0; 3]);
            let (transmitter, _) = satellite(solution.transmission_time());
            let range_m = (transmitter.vector() - receiver.vector()).norm();
            let light_time_s = (reception_time - solution.transmission_time()).as_seconds_f64();

            assert!((2.0e7..2.7e7).contains(&range_m), "{range_m}");
            assert!((light_time_s - range_m / SPEED_OF_LIGHT_M_PER_S).abs() <= 1e-16);
            assert!((light_time_s - solution.light_time_seconds()).abs() <= 1e-16);
            assert!((solution.range_meters() - range_m).abs() <= 3e-8);
        }
    }

    #[test]
    fn range_rate_is_derivative_with_respect_to_reception_time() {
        for elapsed_s in [0, 600, 3_600] {
            let reception_time = START_TIME + GpstDuration::from_seconds(elapsed_s);
            let step = GpstDuration::from_milliseconds(100);
            let derivative = (solve_satellite(reception_time + step).range_meters()
                - solve_satellite(reception_time - step).range_meters())
                / (2.0 * step.as_seconds_f64());

            // Tighter than the mm/s difference from line-of-sight velocity.
            let range_rate = solve_satellite(reception_time).range_rate_meters_per_second();
            assert!(
                (range_rate - derivative).abs() <= 1e-6,
                "{range_rate} != {derivative}"
            );
        }
    }

    #[test]
    fn range_rate_accounts_for_transmission_time_rate() {
        // 1D recession: range = d + v * t_tx, so d(range)/d(t_rx) = v / (1 + v / c).
        let speed = 3_000.0;
        let solution = solve_light_time(
            START_TIME,
            Position::from_vector([0.0; 3].into()),
            Velocity::from_vector([0.0; 3].into()),
            |time| {
                let elapsed_s = (time - START_TIME).as_seconds_f64();
                Ok::<_, Infallible>((
                    Position::from_vector([2.0e7 + speed * elapsed_s, 0.0, 0.0].into()),
                    Velocity::from_vector([speed, 0.0, 0.0].into()),
                ))
            },
        )
        .unwrap();

        let scale = 1.0 + speed / SPEED_OF_LIGHT_M_PER_S;
        assert!((solution.range_meters() - 2.0e7 / scale).abs() <= 1e-8);
        assert!((solution.range_rate_meters_per_second() - speed / scale).abs() <= 1e-9);
    }

    #[test]
    fn rejects_non_finite_states() {
        let finite = [7.0e6, 0.0, 0.0];
        let nan = [f64::NAN, 0.0, 0.0];
        let infinite = [f64::INFINITY, 0.0, 0.0];
        let satellite_m = [2.6e7, 0.0, 0.0];
        let cases = [
            (nan, [0.0; 3], satellite_m, [0.0; 3]),
            (infinite, [0.0; 3], satellite_m, [0.0; 3]),
            (finite, nan, satellite_m, [0.0; 3]),
            (finite, [0.0; 3], nan, [0.0; 3]),
            (finite, [0.0; 3], infinite, [0.0; 3]),
            (finite, [0.0; 3], satellite_m, nan),
            (finite, [0.0; 3], satellite_m, infinite),
            // Both endpoints are finite, but their separation overflows.
            (
                [-f64::MAX, 0.0, 0.0],
                [0.0; 3],
                [f64::MAX, 0.0, 0.0],
                [0.0; 3],
            ),
        ];
        for (rx_position, rx_velocity, tx_position, tx_velocity) in cases {
            let result = solve_light_time(
                START_TIME,
                Position::from_vector(rx_position.into()),
                Velocity::from_vector(rx_velocity.into()),
                |_| {
                    Ok::<_, Infallible>((
                        Position::from_vector(tx_position.into()),
                        Velocity::from_vector(tx_velocity.into()),
                    ))
                },
            );
            assert_eq!(result, Err(LightTimeError::NonFiniteGeometry));
        }
    }

    #[test]
    fn rejects_unsolvable_geometry() {
        let (position, velocity) = inertial(START_TIME, RECEIVER_M, [0.0; 3]);
        assert_eq!(
            solve_light_time(START_TIME, position, velocity, |_| Ok::<_, Infallible>((
                position, velocity
            ))),
            Err(LightTimeError::CoincidentPositions)
        );

        assert_eq!(
            solve_light_time(
                GpstTime::from_attoseconds_since_epoch(i128::MIN),
                position,
                velocity,
                |_| Ok::<_, Infallible>(satellite(START_TIME)),
            ),
            Err(LightTimeError::TransmissionTimeOutOfRange)
        );

        let mut calls = 0;
        assert_eq!(
            solve_light_time(START_TIME, position, velocity, |_| {
                calls += 1;
                Ok::<_, Infallible>(satellite(START_TIME + GpstDuration::from_seconds(calls)))
            }),
            Err(LightTimeError::NotConverged)
        );
        assert_eq!(calls, MAX_ITERATIONS as i64);
    }

    #[test]
    fn enforces_residual_tolerance_beyond_coarse_step() {
        // Fast 0.01c recession: a 1e-12 s step still leaves ~1e-14 s residual.
        let speed = 0.01 * SPEED_OF_LIGHT_M_PER_S;
        let initial_range = 2.0e7;
        let solution = solve_light_time(
            START_TIME,
            Position::from_vector([0.0; 3].into()),
            Velocity::from_vector([0.0; 3].into()),
            |time| {
                let elapsed_s = (time - START_TIME).as_seconds_f64();
                Ok::<_, Infallible>((
                    Position::from_vector([initial_range + speed * elapsed_s, 0.0, 0.0].into()),
                    Velocity::from_vector([speed, 0.0, 0.0].into()),
                ))
            },
        )
        .unwrap();

        let elapsed_s = (START_TIME - solution.transmission_time()).as_seconds_f64();
        let range_m = initial_range - speed * elapsed_s;
        assert!((elapsed_s - range_m / SPEED_OF_LIGHT_M_PER_S).abs() <= RESIDUAL_TOLERANCE_S);
        assert!((solution.range_meters() - range_m).abs() <= 1e-8);

        // Two-cycle with 5e-13 s step must fail because its residual exceeds 1e-16 s.
        let nominal_tau_s = 0.08;
        let step_s = 5e-13;
        let result = solve_light_time(
            START_TIME,
            Position::from_vector([0.0; 3].into()),
            Velocity::from_vector([0.0; 3].into()),
            |time| {
                let tau_s = (START_TIME - time).as_seconds_f64();
                let target_tau_s = if tau_s <= nominal_tau_s {
                    nominal_tau_s + step_s
                } else {
                    nominal_tau_s
                };
                Ok::<_, Infallible>((
                    Position::from_vector([target_tau_s * SPEED_OF_LIGHT_M_PER_S, 0.0, 0.0].into()),
                    Velocity::from_vector([0.0; 3].into()),
                ))
            },
        );
        assert_eq!(result, Err(LightTimeError::NotConverged));
    }

    #[test]
    fn moving_receiver_range_rate_matches_derivative() {
        let rx_vel_ecef = [120.0, -85.0, 40.0];
        let solve_moving = |reception_time: GpstTime| {
            let elapsed_s = (reception_time - START_TIME).as_seconds_f64();
            let rx_pos_ecef = core::array::from_fn(|i| RECEIVER_M[i] + rx_vel_ecef[i] * elapsed_s);
            let (position, velocity) = inertial(reception_time, rx_pos_ecef, rx_vel_ecef);
            solve_light_time(reception_time, position, velocity, |time| {
                Ok::<_, Infallible>(satellite(time))
            })
            .unwrap()
        };

        let reception_time = START_TIME + GpstDuration::from_seconds(300);
        let step = GpstDuration::from_milliseconds(100);
        let derivative = (solve_moving(reception_time + step).range_meters()
            - solve_moving(reception_time - step).range_meters())
            / (2.0 * step.as_seconds_f64());

        let range_rate = solve_moving(reception_time).range_rate_meters_per_second();
        assert!(
            (range_rate - derivative).abs() <= 1e-6,
            "{range_rate} != {derivative}"
        );
    }

    #[test]
    fn rejects_intermediate_non_finite_velocity_and_singular_denominator() {
        let mut calls = 0;
        let result = solve_light_time(
            START_TIME,
            Position::from_vector([0.0; 3].into()),
            Velocity::from_vector([0.0; 3].into()),
            |_| {
                calls += 1;
                let vx = if calls == 1 { f64::NAN } else { 0.0 };
                Ok::<_, Infallible>((
                    Position::from_vector([2.0e7, 0.0, 0.0].into()),
                    Velocity::from_vector([vx, 0.0, 0.0].into()),
                ))
            },
        );
        assert_eq!(result, Err(LightTimeError::NonFiniteGeometry));
        assert_eq!(calls, 1);

        // u . v_tx = -c makes the range-rate denominator 1 + u . v_tx / c zero.
        let result = solve_light_time(
            START_TIME,
            Position::from_vector([0.0; 3].into()),
            Velocity::from_vector([0.0; 3].into()),
            |_| {
                Ok::<_, Infallible>((
                    Position::from_vector([2.0e7, 0.0, 0.0].into()),
                    Velocity::from_vector([-SPEED_OF_LIGHT_M_PER_S, 0.0, 0.0].into()),
                ))
            },
        );
        assert_eq!(result, Err(LightTimeError::NonFiniteGeometry));
    }

    #[test]
    fn propagates_transmitter_state_error() {
        let (position, velocity) = inertial(START_TIME, RECEIVER_M, [0.0; 3]);
        assert_eq!(
            solve_light_time(START_TIME, position, velocity, |_| Err("no ephemeris")),
            Err(LightTimeError::TransmitterState("no ephemeris"))
        );

        let mut calls = 0;
        assert_eq!(
            solve_light_time(START_TIME, position, velocity, |time| {
                calls += 1;
                if calls == 2 {
                    Err("second call failed")
                } else {
                    Ok(satellite(time))
                }
            }),
            Err(LightTimeError::TransmitterState("second call failed"))
        );
    }
}
