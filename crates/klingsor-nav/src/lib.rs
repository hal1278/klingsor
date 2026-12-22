//! Coordinate frames, time scales, and navigation data shared by providers and
//! signal synthesis.
//!
//! This crate owns frame conversion, light-time geometry, navigation source
//! normalization, broadcast ephemeris evaluation, and navigation message
//! generation. It does not own providers, waveform synthesis, runtime signal
//! inventory, output, or CLI configuration.

mod earth_orientation;
mod frame;
mod light_time;

pub use earth_orientation::{EarthOrientation, EarthOrientationError, EarthOrientationSpec};
pub use frame::{Ecef, Inertial, Position, Velocity};
pub use light_time::{solve_light_time, LightTimeError, LightTimeSolution};
