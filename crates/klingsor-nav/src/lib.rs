//! Coordinate frames, time scales, and navigation data shared by providers and
//! signal synthesis.
//!
//! This crate owns frame conversion, navigation source normalization,
//! broadcast ephemeris evaluation, and navigation message generation. It does
//! not own providers, waveform synthesis, runtime signal inventory, output, or
//! CLI configuration.

mod earth_orientation;
mod frame;

pub use earth_orientation::{EarthOrientation, EarthOrientationError, EarthOrientationSpec};
pub use frame::{Ecef, Inertial, Position, Velocity};
