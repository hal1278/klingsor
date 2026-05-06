use klingsor_domain::{Constellation, SignalCode, SignalSpec};

use crate::WaveformSynthesisError;

/// L1 C/A code assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum L1CaAssignment {
    GpsG2Taps { tap1: usize, tap2: usize },
    G2Delay { delay_chips: usize },
}

impl L1CaAssignment {
    pub(crate) fn for_signal_spec(spec: &SignalSpec) -> Result<Self, WaveformSynthesisError> {
        if spec.code != SignalCode::L1CA {
            return Err(WaveformSynthesisError::UnsupportedSignalCode { code: spec.code });
        }

        match spec.satellite.constellation {
            Constellation::Gps => Self::for_gps_satellite_number(spec.satellite.number),
            Constellation::Qzss => Self::for_qzss_satellite_number(spec.satellite.number),
        }
        .ok_or(WaveformSynthesisError::UnsupportedSignalAssignment {
            constellation: spec.satellite.constellation,
            satellite_number: spec.satellite.number,
            code: spec.code,
        })
    }

    pub(crate) fn for_gps_satellite_number(number: u16) -> Option<Self> {
        let index = usize::from(number.checked_sub(1)?);
        GPS_G2_TAPS
            .get(index)
            .map(|&(tap1, tap2)| Self::GpsG2Taps { tap1, tap2 })
    }

    fn for_qzss_satellite_number(number: u16) -> Option<Self> {
        let prn = match number {
            1..=10 => 192 + number,
            193..=202 => number,
            _ => return None,
        };
        let index = usize::from(prn - 193);
        QZSS_G2_DELAYS
            .get(index)
            .map(|&delay_chips| Self::G2Delay { delay_chips })
    }
}

const GPS_G2_TAPS: [(usize, usize); 32] = [
    (2, 6),
    (3, 7),
    (4, 8),
    (5, 9),
    (1, 9),
    (2, 10),
    (1, 8),
    (2, 9),
    (3, 10),
    (2, 3),
    (3, 4),
    (5, 6),
    (6, 7),
    (7, 8),
    (8, 9),
    (9, 10),
    (1, 4),
    (2, 5),
    (3, 6),
    (4, 7),
    (5, 8),
    (6, 9),
    (1, 3),
    (4, 6),
    (5, 7),
    (6, 8),
    (7, 9),
    (8, 10),
    (1, 6),
    (2, 7),
    (3, 8),
    (4, 9),
];

const QZSS_G2_DELAYS: [usize; 10] = [339, 208, 711, 189, 263, 537, 663, 942, 173, 900];
