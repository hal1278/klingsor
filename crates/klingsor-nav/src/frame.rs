use core::marker::PhantomData;

use nalgebra::Vector3;

/// WGS84 Earth-centered, Earth-fixed frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ecef {}

/// Canonical Earth-centered inertial frame, realized by [`EarthOrientationSpec`](crate::EarthOrientationSpec).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Inertial {}

/// Position `[x, y, z]` in frame `F`, in meters.
///
/// Only [`Ecef`] can be constructed from raw coordinates; [`Inertial`] values
/// come from [`EarthOrientation`](crate::EarthOrientation).
///
/// ```compile_fail,E0599
/// use klingsor_nav::{Inertial, Position};
///
/// let position = Position::<Inertial>::from_meters([7.0e6, 0.0, 0.0]);
/// ```
///
/// ```compile_fail,E0308
/// use klingsor_nav::{Ecef, Inertial, Position};
///
/// let ecef = Position::<Ecef>::from_meters([7.0e6, 0.0, 0.0]);
/// let inertial: Position<Inertial> = ecef;
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position<F> {
    meters: Vector3<f64>,
    frame: PhantomData<F>,
}

impl<F> Position<F> {
    pub(crate) const fn from_vector(meters: Vector3<f64>) -> Self {
        Self {
            meters,
            frame: PhantomData,
        }
    }

    pub(crate) const fn vector(&self) -> &Vector3<f64> {
        &self.meters
    }

    #[must_use]
    pub fn meters(&self) -> [f64; 3] {
        self.meters.into()
    }
}

impl Position<Ecef> {
    #[must_use]
    pub fn from_meters(meters: [f64; 3]) -> Self {
        Self::from_vector(meters.into())
    }
}

/// Velocity `[vx, vy, vz]` relative to the axes of frame `F`, in meters per second.
///
/// An Earth-fixed point has zero [`Ecef`] velocity and nonzero [`Inertial`]
/// velocity away from the rotation axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Velocity<F> {
    meters_per_second: Vector3<f64>,
    frame: PhantomData<F>,
}

impl<F> Velocity<F> {
    pub(crate) const fn from_vector(meters_per_second: Vector3<f64>) -> Self {
        Self {
            meters_per_second,
            frame: PhantomData,
        }
    }

    pub(crate) const fn vector(&self) -> &Vector3<f64> {
        &self.meters_per_second
    }

    #[must_use]
    pub fn meters_per_second(&self) -> [f64; 3] {
        self.meters_per_second.into()
    }
}

impl Velocity<Ecef> {
    #[must_use]
    pub fn from_meters_per_second(meters_per_second: [f64; 3]) -> Self {
        Self::from_vector(meters_per_second.into())
    }
}
