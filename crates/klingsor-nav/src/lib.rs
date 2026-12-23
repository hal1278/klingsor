//! Coordinate frames, time scales, and navigation data shared by providers and
//! signal synthesis.
//!
//! This crate owns frame conversion, light-time geometry, normalized broadcast
//! navigation data, broadcast ephemeris evaluation, and navigation message
//! generation. It does not own external file format I/O (such as RINEX),
//! providers, waveform synthesis, runtime signal inventory, output, or CLI
//! configuration.

mod broadcast;
pub(crate) mod constants;
mod earth_orientation;
mod elevation;
mod ephemeris;
mod frame;
mod light_time;
pub mod lnav;
mod time;

pub use broadcast::{
    BroadcastNavigationBuilder, BroadcastNavigationData, BroadcastNavigationError,
    BroadcastNavigationWarning,
};
pub use earth_orientation::{EarthOrientation, EarthOrientationError, EarthOrientationSpec};
pub use elevation::elevation_radians;
pub use ephemeris::{
    ephemeris_schedule, select_ephemeris, EphemerisEvaluationError, EphemerisSelectionError,
    SatelliteState, SelectedEphemeris,
};
pub use frame::{Ecef, Inertial, Position, Velocity};
pub use light_time::{solve_light_time, LightTimeError, LightTimeSolution};
pub use lnav::{LnavEphemeris, LnavFitInterval};
pub use time::adjust_week;
