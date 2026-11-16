use super::assignment::L1CaAssignment;

pub(crate) const L1CA_CODE_CHIPS: usize = 1023;

/// G1 feedback taps (1-based register stages) from IS-GPS-200.
const G1_FEEDBACK_TAPS: &[usize] = &[3, 10];
/// G2 feedback taps (1-based register stages) from IS-GPS-200.
const G2_FEEDBACK_TAPS: &[usize] = &[2, 3, 6, 8, 9, 10];

/// G1 output sequence, computed once at compile time.
const G1: [bool; L1CA_CODE_CHIPS] = lfsr_sequence(G1_FEEDBACK_TAPS);
/// G2 output sequence, computed once at compile time.
const G2: [bool; L1CA_CODE_CHIPS] = lfsr_sequence(G2_FEEDBACK_TAPS);

/// Returns the L1 C/A chip value at `chip_index` as `+1.0` or `-1.0`.
///
/// Logic `1` of `G1 xor G2(t - delay)` maps to `-1.0`.
pub(crate) fn l1ca_chip(assignment: L1CaAssignment, chip_index: usize) -> f32 {
    let delayed_index =
        (chip_index + L1CA_CODE_CHIPS - assignment.g2_delay_chips()) % L1CA_CODE_CHIPS;
    if G1[chip_index] ^ G2[delayed_index] {
        -1.0
    } else {
        1.0
    }
}

/// Generates the output sequence of a 10-stage LFSR initialized to all ones.
const fn lfsr_sequence(feedback_taps: &[usize]) -> [bool; L1CA_CODE_CHIPS] {
    let mut register = [true; 10];
    let mut sequence = [false; L1CA_CODE_CHIPS];

    let mut chip_index = 0;
    while chip_index < L1CA_CODE_CHIPS {
        sequence[chip_index] = register[9];

        let mut feedback = false;
        let mut tap_index = 0;
        while tap_index < feedback_taps.len() {
            feedback ^= register[feedback_taps[tap_index] - 1];
            tap_index += 1;
        }

        let mut stage = 9;
        while stage > 0 {
            register[stage] = register[stage - 1];
            stage -= 1;
        }
        register[0] = feedback;

        chip_index += 1;
    }

    sequence
}

#[cfg(test)]
mod tests {
    use klingsor_domain::{Constellation, SatelliteId};

    use super::*;

    fn gps(prn: u16) -> L1CaAssignment {
        L1CaAssignment::for_satellite(SatelliteId::new(Constellation::Gps, prn)).unwrap()
    }

    fn logic_bit(assignment: L1CaAssignment, chip_index: usize) -> bool {
        l1ca_chip(assignment, chip_index) < 0.0
    }

    /// IS-GPS-200 Table 3-Ia code phase selection (G2 taps) for PRN 1-32.
    const GPS_G2_PHASE_SELECTION: [(usize, usize); 32] = [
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

    /// IS-GPS-200 Table 3-Ia first 10 chips (octal) for PRN 1-32.
    const GPS_FIRST_TEN_CHIPS_OCTAL: [u16; 32] = [
        0o1440, 0o1620, 0o1710, 0o1744, 0o1133, 0o1455, 0o1131, 0o1454, 0o1626, 0o1504, 0o1642,
        0o1750, 0o1764, 0o1772, 0o1775, 0o1776, 0o1156, 0o1467, 0o1633, 0o1715, 0o1746, 0o1763,
        0o1063, 0o1706, 0o1743, 0o1761, 0o1770, 0o1774, 0o1127, 0o1453, 0o1625, 0o1712,
    ];

    /// Reference G2i generation by phase selection, independent of G2 delay.
    fn g2_phase_selection_output(tap1: usize, tap2: usize) -> [bool; L1CA_CODE_CHIPS] {
        let mut register = [true; 10];
        let mut sequence = [false; L1CA_CODE_CHIPS];
        for bit in &mut sequence {
            *bit = register[tap1 - 1] ^ register[tap2 - 1];
            let feedback = G2_FEEDBACK_TAPS
                .iter()
                .fold(false, |acc, tap| acc ^ register[tap - 1]);
            register.rotate_right(1);
            register[0] = feedback;
        }
        sequence
    }

    #[test]
    fn gps_g2_delay_matches_phase_selection_for_all_prns() {
        for (index, &(tap1, tap2)) in GPS_G2_PHASE_SELECTION.iter().enumerate() {
            let prn = u16::try_from(index + 1).unwrap();
            let assignment = gps(prn);
            let g2i = g2_phase_selection_output(tap1, tap2);

            for (chip_index, g2i_bit) in g2i.iter().enumerate() {
                assert_eq!(
                    logic_bit(assignment, chip_index),
                    G1[chip_index] ^ g2i_bit,
                    "PRN {prn} chip {chip_index}"
                );
            }
        }
    }

    #[test]
    fn gps_first_ten_chips_match_is_gps_200() {
        for (index, &expected) in GPS_FIRST_TEN_CHIPS_OCTAL.iter().enumerate() {
            let prn = u16::try_from(index + 1).unwrap();
            let assignment = gps(prn);
            let actual = (0..10).fold(0_u16, |acc, chip_index| {
                (acc << 1) | u16::from(logic_bit(assignment, chip_index))
            });

            assert_eq!(actual, expected, "PRN {prn}");
        }
    }
}
