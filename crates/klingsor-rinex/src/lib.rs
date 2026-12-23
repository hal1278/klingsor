//! RINEX 3.0x and 4.0x parsing and conversion to/from `klingsor-nav` models.
//!
//! This crate owns RINEX header/record framing, version-specific decoding, and
//! external file I/O. Domain validation, deduplication, ephemeris evaluation,
//! and navigation message generation remain owned by `klingsor-nav`.

mod field;
mod framing;
pub mod nav;
