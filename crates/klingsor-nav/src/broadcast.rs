use core::fmt;
use std::collections::BTreeMap;

use klingsor_domain::{GpstTime, SatelliteId, ATTOSECONDS_PER_SECOND};

use crate::lnav::{validate_and_insert_lnav, LnavEphemeris};

fn format_toe(toe: GpstTime) -> String {
    match toe.to_week_tow() {
        Some((week, tow)) => {
            let as_val = tow.as_attoseconds();
            let whole_s = as_val / ATTOSECONDS_PER_SECOND;
            let rem_as = as_val % ATTOSECONDS_PER_SECOND;
            if rem_as == 0 {
                format!("week {week}, tow {whole_s} s")
            } else {
                format!("week {week}, tow {whole_s}.{rem_as:018} s")
            }
        }
        None => format!("{} as", toe.attoseconds_since_epoch()),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum BroadcastNavigationWarning {
    DuplicateQuantizationDifference {
        sat: SatelliteId,
        toe: GpstTime,
        iode: u8,
        iodc: u16,
        field: &'static str,
    },
    DuplicateOptionalMetadataMerged {
        sat: SatelliteId,
        toe: GpstTime,
        iode: u8,
        iodc: u16,
        field: &'static str,
    },
}

impl fmt::Display for BroadcastNavigationWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateQuantizationDifference {
                sat,
                toe,
                iode,
                iodc,
                field,
            } => write!(
                f,
                "duplicate {:?} PRN {} ({}, iode={iode}, iodc={iodc}) differs in `{field}` but quantizes to the same LNAV integer",
                sat.constellation,
                sat.number,
                format_toe(*toe)
            ),
            Self::DuplicateOptionalMetadataMerged {
                sat,
                toe,
                iode,
                iodc,
                field,
            } => write!(
                f,
                "duplicate {:?} PRN {} ({}, iode={iode}, iodc={iodc}) merged optional `{field}` metadata",
                sat.constellation,
                sat.number,
                format_toe(*toe)
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum BroadcastNavigationError {
    InvalidSatelliteId {
        sat: SatelliteId,
    },
    MissingRequiredField {
        sat: SatelliteId,
        field: &'static str,
    },
    InvalidFieldValue {
        sat: SatelliteId,
        field: &'static str,
        detail: String,
    },
    TimeConsistency {
        sat: SatelliteId,
        detail: String,
    },
    IodMismatch {
        sat: SatelliteId,
        iode: u8,
        iodc: u16,
    },
    ConflictingDuplicate {
        sat: SatelliteId,
        toe: GpstTime,
        iode: u8,
        iodc: u16,
        field: &'static str,
    },
}

impl fmt::Display for BroadcastNavigationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSatelliteId { sat } => write!(
                f,
                "invalid GPS/QZSS satellite id: {:?} PRN {}",
                sat.constellation, sat.number
            ),
            Self::MissingRequiredField { sat, field } => write!(
                f,
                "{:?} PRN {}: missing required field `{field}`",
                sat.constellation, sat.number
            ),
            Self::InvalidFieldValue { sat, field, detail } => write!(
                f,
                "{:?} PRN {}: invalid field `{field}`: {detail}",
                sat.constellation, sat.number
            ),
            Self::TimeConsistency { sat, detail } => write!(
                f,
                "{:?} PRN {}: time consistency error: {detail}",
                sat.constellation, sat.number
            ),
            Self::IodMismatch { sat, iode, iodc } => write!(
                f,
                "{:?} PRN {}: IODC low 8 bits ({}) do not match IODE ({iode})",
                sat.constellation,
                sat.number,
                iodc & 0xFF
            ),
            Self::ConflictingDuplicate {
                sat,
                toe,
                iode,
                iodc,
                field,
            } => write!(
                f,
                "conflicting duplicate {:?} PRN {} ({}, iode={iode}, iodc={iodc}) in `{field}`",
                sat.constellation,
                sat.number,
                format_toe(*toe)
            ),
        }
    }
}

impl std::error::Error for BroadcastNavigationError {}

#[derive(Debug, Clone, Default)]
pub struct BroadcastNavigationBuilder {
    lnav_ephemerides: BTreeMap<(SatelliteId, GpstTime, u8, u16), LnavEphemeris>,
}

impl BroadcastNavigationBuilder {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            lnav_ephemerides: BTreeMap::new(),
        }
    }

    pub fn push_lnav(
        &mut self,
        eph: LnavEphemeris,
    ) -> Result<Vec<BroadcastNavigationWarning>, BroadcastNavigationError> {
        validate_and_insert_lnav(&mut self.lnav_ephemerides, eph)
    }

    #[must_use]
    pub fn build(self) -> BroadcastNavigationData {
        BroadcastNavigationData {
            lnav_ephemerides: self.lnav_ephemerides.into_values().collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BroadcastNavigationData {
    lnav_ephemerides: Vec<LnavEphemeris>,
}

impl BroadcastNavigationData {
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            lnav_ephemerides: Vec::new(),
        }
    }

    #[must_use]
    pub const fn builder() -> BroadcastNavigationBuilder {
        BroadcastNavigationBuilder::new()
    }

    /// Validates, deduplicates, and sorts GPS/QZSS LNAV records by `(sat, toe, iode, iodc)`.
    pub fn from_lnav(
        records: impl IntoIterator<Item = LnavEphemeris>,
    ) -> Result<(Self, Vec<BroadcastNavigationWarning>), BroadcastNavigationError> {
        let mut builder = Self::builder();
        let mut warnings = Vec::new();
        for eph in records {
            warnings.extend(builder.push_lnav(eph)?);
        }
        Ok((builder.build(), warnings))
    }

    #[must_use]
    pub fn lnav_ephemerides(&self) -> &[LnavEphemeris] {
        &self.lnav_ephemerides
    }

    #[must_use]
    pub fn lnav_ephemerides_for(&self, sat: SatelliteId) -> &[LnavEphemeris] {
        let start = self.lnav_ephemerides.partition_point(|eph| eph.sat < sat);
        let end = self.lnav_ephemerides.partition_point(|eph| eph.sat <= sat);
        &self.lnav_ephemerides[start..end]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klingsor_domain::{GpstDuration, SECONDS_PER_WEEK};

    #[test]
    fn format_toe_preserves_exact_integer_and_sub_second_attoseconds() {
        assert_eq!(
            format_toe(GpstTime::from_week_seconds(2427, 273_600.0).unwrap()),
            "week 2427, tow 273600 s"
        );
        let just_before_week_boundary = GpstTime::from_seconds_since_epoch(SECONDS_PER_WEEK)
            - GpstDuration::from_attoseconds(1);
        assert_eq!(
            format_toe(just_before_week_boundary),
            "week 0, tow 604799.999999999999999999 s"
        );
        assert_eq!(
            format_toe(GpstTime::from_attoseconds_since_epoch(-1)),
            "-1 as"
        );
    }
}
