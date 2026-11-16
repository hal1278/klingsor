use klingsor_domain::{Constellation, SatelliteId};

/// L1 C/A code assignment expressed as a G2 delay in chips.
///
/// GPS and QZSS both define L1 C/A PRN codes by G2 delay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct L1CaAssignment {
    g2_delay_chips: usize,
}

impl L1CaAssignment {
    /// Resolves the assignment for a satellite, or `None` if the PRN has no
    /// L1 C/A assignment.
    pub(crate) fn for_satellite(satellite: SatelliteId) -> Option<Self> {
        let (first_prn, delays): (u16, &[usize]) = match satellite.constellation {
            Constellation::Gps => (GPS_FIRST_PRN, &GPS_G2_DELAYS),
            Constellation::Qzss => (QZSS_FIRST_PRN, &QZSS_G2_DELAYS),
        };
        let index = satellite.number.checked_sub(first_prn)?;

        delays
            .get(usize::from(index))
            .map(|&g2_delay_chips| Self { g2_delay_chips })
    }

    /// Returns the G2 delay in chips.
    pub(crate) const fn g2_delay_chips(self) -> usize {
        self.g2_delay_chips
    }
}

const GPS_FIRST_PRN: u16 = 1;

/// IS-GPS-200 Table 3-Ia G2 delay in chips for PRN 1-32.
const GPS_G2_DELAYS: [usize; 32] = [
    5, 6, 7, 8, 17, 18, 139, 140, 141, 251, 252, 254, 255, 256, 257, 258, 469, 470, 471, 472, 473,
    474, 509, 512, 513, 514, 515, 516, 859, 860, 861, 862,
];

const QZSS_FIRST_PRN: u16 = 193;

/// IS-QZSS-PNT G2 delay in chips for PRN 193-202.
const QZSS_G2_DELAYS: [usize; 10] = [339, 208, 711, 189, 263, 537, 663, 942, 173, 900];

#[cfg(test)]
mod tests {
    use super::*;

    fn assignment(constellation: Constellation, number: u16) -> Option<L1CaAssignment> {
        L1CaAssignment::for_satellite(SatelliteId::new(constellation, number))
    }

    #[test]
    fn gps_assignment_accepts_prn_1_to_32_only() {
        assert!(assignment(Constellation::Gps, 0).is_none());
        assert!(assignment(Constellation::Gps, 1).is_some());
        assert!(assignment(Constellation::Gps, 32).is_some());
        assert!(assignment(Constellation::Gps, 33).is_none());
    }

    #[test]
    fn qzss_assignment_accepts_prn_193_to_202_only() {
        assert!(assignment(Constellation::Qzss, 192).is_none());
        assert_eq!(
            assignment(Constellation::Qzss, 193).map(L1CaAssignment::g2_delay_chips),
            Some(339)
        );
        assert_eq!(
            assignment(Constellation::Qzss, 202).map(L1CaAssignment::g2_delay_chips),
            Some(900)
        );
        assert!(assignment(Constellation::Qzss, 203).is_none());
    }

    #[test]
    fn qzss_assignment_rejects_rinex_satellite_numbers() {
        for number in 1..=10 {
            assert!(assignment(Constellation::Qzss, number).is_none());
        }
    }
}
