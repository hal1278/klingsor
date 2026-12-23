//! Physical and geodetic constants shared across `klingsor-nav`.

/// Speed of light in vacuum [m/s] (exact by SI definition, BIPM SI Brochure 9th ed.).
pub const SPEED_OF_LIGHT_M_PER_S: f64 = 299_792_458.0;

/// Nominal mean angular velocity of the Earth [rad/s] (WGS 84, NGA.STND.0036_1.0.0_WGS84).
pub const EARTH_ROTATION_RATE_RAD_PER_S: f64 = 7.292_115_146_7e-5;

/// Earth's gravitational constant for GPS and QZSS broadcast orbits [m^3/s^2] (IS-GPS-200).
pub const GPS_GRAVITATIONAL_CONSTANT_M3_PER_S2: f64 = 3.986_005e14;

/// WGS 84 ellipsoid flattening (NGA.STND.0036_1.0.0_WGS84).
pub const WGS84_FLATTENING: f64 = 1.0 / 298.257_223_563;
