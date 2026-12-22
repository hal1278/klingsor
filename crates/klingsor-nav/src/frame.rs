use core::marker::PhantomData;

use nalgebra::Vector3;

/// WGS84 Earth-centered, Earth-fixed frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ecef {}

/// Canonical Earth-centered inertial frame.
///
/// Its realization is chosen by [`EarthOrientationSpec`](crate::EarthOrientationSpec).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Inertial {}

/// Position in frame `F`, in meters.
///
/// Only [`Ecef`] positions can be created from raw coordinates. [`Inertial`]
/// positions come from [`EarthOrientation`](crate::EarthOrientation), so every
/// inertial value is tied to a realization of the frame:
///
/// ```compile_fail,E0599
/// use klingsor_nav::{Inertial, Position};
///
/// let position = Position::<Inertial>::from_meters([7.0e6, 0.0, 0.0]);
/// ```
///
/// Positions in different frames are distinct types:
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

    /// Returns the `[x, y, z]` coordinates in meters.
    #[must_use]
    pub fn meters(&self) -> [f64; 3] {
        self.meters.into()
    }
}

impl Position<Ecef> {
    /// Creates an ECEF position from `[x, y, z]` coordinates in meters.
    #[must_use]
    pub fn from_meters(meters: [f64; 3]) -> Self {
        Self::from_vector(meters.into())
    }
}

/// Velocity relative to the axes of frame `F`, in meters per second.
///
/// An Earth-fixed point has zero [`Ecef`] velocity and, away from the rotation
/// axis, nonzero [`Inertial`] velocity. As with [`Position`], only [`Ecef`] velocities can be created from
/// raw components.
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

    /// Returns the `[x, y, z]` components in meters per second.
    #[must_use]
    pub fn meters_per_second(&self) -> [f64; 3] {
        self.meters_per_second.into()
    }
}

impl Velocity<Ecef> {
    /// Creates an ECEF velocity from `[x, y, z]` components in meters per second.
    #[must_use]
    pub fn from_meters_per_second(meters_per_second: [f64; 3]) -> Self {
        Self::from_vector(meters_per_second.into())
    }
}
