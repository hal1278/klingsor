//! GPS/QZSS LNAV broadcast ephemeris model, selection, and message encoding.

mod ephemeris;
mod evaluation;
mod message;
mod normalize;
mod parity;
pub(crate) mod quantization;
mod selection;

pub use ephemeris::{LnavEphemeris, LnavFitInterval};
pub(crate) use evaluation::evaluate_lnav;
pub use message::{LnavEncodingError, LnavFrame, LNAV_FRAME_BITS};
pub(crate) use normalize::validate_and_insert_lnav;
pub use quantization::ura_index_from_meters;
pub(crate) use selection::next_frame_start_lnav;
pub use selection::{frame_start_lnav, select_lnav_ephemeris};

/// Healthy near-circular record with `toc = toe` and no optional metadata but the GPS `tgd`.
#[cfg(test)]
pub(crate) fn test_ephemeris(
    sat: klingsor_domain::SatelliteId,
    toe: klingsor_domain::GpstTime,
) -> LnavEphemeris {
    LnavEphemeris {
        sat,
        iode: 1,
        iodc: 1,
        sva: 0,
        svh: 0,
        code: 1,
        flag: None,
        toe,
        toc: toe,
        ttr: None,
        a: 26_560_000.0,
        e: 0.01,
        i0: 0.96,
        omg0: 1.5,
        omg: -1.25,
        m0: -0.125,
        deln: 4e-9,
        omgd: -8e-9,
        idot: -1e-10,
        crc: 200.0,
        crs: -50.0,
        cuc: -2e-6,
        cus: 3e-6,
        cic: 1e-7,
        cis: 2e-7,
        fit: None,
        f0: 1e-4,
        f1: 2e-12,
        f2: 1e-16,
        tgd: (sat.constellation == klingsor_domain::Constellation::Gps).then_some(-4e-9),
    }
}
