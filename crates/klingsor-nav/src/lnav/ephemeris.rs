use klingsor_domain::{GpstDuration, GpstTime, SatelliteId};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LnavFitInterval {
    /// GPS fit interval duration in hours (strictly positive finite).
    Hours(f64),
    /// QZSS 1-bit fit interval flag (`false` = nominal 2 h, `true` = >2 h).
    Flag(bool),
}

/// Normalized GPS/QZSS LNAV broadcast ephemeris record aligned with MRTKLIB `eph_t`.
///
/// Continuous GPS week and time-of-week `toes` are derived from [`Self::toe`]
/// rather than stored redundantly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LnavEphemeris {
    /// Satellite identity (`eph_t.sat`).
    pub sat: SatelliteId,
    /// Issue of Data, Ephemeris (`eph_t.iode`).
    pub iode: u8,
    /// Issue of Data, Clock (`eph_t.iodc`).
    pub iodc: u16,
    /// 4-bit URA index `0..=15` (`eph_t.sva`).
    pub sva: u8,
    /// 6-bit SV health, `0` = healthy (`eph_t.svh`).
    pub svh: u8,
    /// 2-bit Codes on L2 channel (`eph_t.code`).
    pub code: u8,
    /// Optional 1-bit L2 P data flag (`eph_t.flag`).
    pub flag: Option<bool>,
    /// Time of ephemeris in GPST (`eph_t.toe`).
    pub toe: GpstTime,
    /// Time of clock in GPST (`eph_t.toc`).
    pub toc: GpstTime,
    /// Optional message transmission time in GPST (`eph_t.ttr`).
    pub ttr: Option<GpstTime>,
    /// Semi-major axis [m] (`eph_t.A`).
    pub a: f64,
    /// Eccentricity (`eph_t.e`).
    pub e: f64,
    /// Inclination at reference time [rad] (`eph_t.i0`).
    pub i0: f64,
    /// Longitude of ascending node at weekly epoch [rad] (`eph_t.OMG0`).
    pub omg0: f64,
    /// Argument of perigee [rad] (`eph_t.omg`).
    pub omg: f64,
    /// Mean anomaly at reference time [rad] (`eph_t.M0`).
    pub m0: f64,
    /// Mean motion difference [rad/s] (`eph_t.deln`).
    pub deln: f64,
    /// Rate of right ascension [rad/s] (`eph_t.OMGd`).
    pub omgd: f64,
    /// Rate of inclination [rad/s] (`eph_t.idot`).
    pub idot: f64,
    /// Orbit radius cosine correction [m] (`eph_t.crc`).
    pub crc: f64,
    /// Orbit radius sine correction [m] (`eph_t.crs`).
    pub crs: f64,
    /// Argument of latitude cosine correction [rad] (`eph_t.cuc`).
    pub cuc: f64,
    /// Argument of latitude sine correction [rad] (`eph_t.cus`).
    pub cus: f64,
    /// Inclination cosine correction [rad] (`eph_t.cic`).
    pub cic: f64,
    /// Inclination sine correction [rad] (`eph_t.cis`).
    pub cis: f64,
    /// Optional fit interval metadata (`eph_t.fit`).
    pub fit: Option<LnavFitInterval>,
    /// Clock bias `af0` [s] (`eph_t.f0`).
    pub f0: f64,
    /// Clock drift `af1` [s/s] (`eph_t.f1`).
    pub f1: f64,
    /// Clock drift rate `af2` [s/s^2] (`eph_t.f2`).
    pub f2: f64,
    /// Optional L1/L2 group delay `T_GD` [s] (`eph_t.tgd[0]`; `None` for QZSS unavailable `10000000`).
    pub tgd: Option<f64>,
}

impl LnavEphemeris {
    #[must_use]
    pub fn gps_week(&self) -> Option<u32> {
        self.toe.to_week_tow().map(|(week, _)| week)
    }

    /// Time of ephemeris within the GPS week (`[0, 604800 s)`).
    #[must_use]
    pub fn toe_tow(&self) -> Option<GpstDuration> {
        self.toe.to_week_tow().map(|(_, tow)| tow)
    }

    #[must_use]
    pub fn sqrt_a(&self) -> f64 {
        self.a.sqrt()
    }

    pub(crate) const fn identity_key(&self) -> (SatelliteId, GpstTime, u8, u16) {
        (self.sat, self.toe, self.iode, self.iodc)
    }
}
