//! Physical and geodetic constants shared across `klingsor-nav`.

/// Speed of light in vacuum [m/s] (exact by SI definition, BIPM SI Brochure 9th ed.).
pub const SPEED_OF_LIGHT_M_PER_S: f64 = 299_792_458.0;

/// Nominal mean angular velocity of the Earth [rad/s] (WGS 84, NGA.STND.0036_1.0.0_WGS84).
pub const EARTH_ROTATION_RATE_RAD_PER_S: f64 = 7.292_115_146_7e-5;
