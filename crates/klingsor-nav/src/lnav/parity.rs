/// Source bits `d1..d24` (`d1` = bit 23) entering `D25..D30` (IS-GPS-200 Table 20-XIV).
const PARITY_MASKS: [u32; 6] = [
    0xEC_7CD2, 0x76_3E69, 0xBB_1F34, 0x5D_8F9A, 0xAE_C7CD, 0x2D_EA27,
];

/// Encodes 24 source bits (`d1` = bit 23) into the transmitted 30-bit word (`D1` = bit 29).
///
/// `previous` is the preceding transmitted word, whose last two bits are `D29*` and `D30*`.
pub(crate) fn encode_word(data: u32, previous: u32) -> u32 {
    let d29 = (previous >> 1) & 1;
    let d30 = previous & 1;
    let stars = [d29, d30, d29, d30, d30, d29];
    let parity = PARITY_MASKS
        .iter()
        .zip(stars)
        .fold(0, |parity, (mask, star)| {
            (parity << 1) | (((data & mask).count_ones() & 1) ^ star)
        });
    let transmitted = if d30 == 1 { data ^ 0xFF_FFFF } else { data };
    (transmitted << 6) | parity
}

/// Encodes 22 information bits (`d1` = bit 21), solving `d23` and `d24` so that `D29 = D30 = 0`.
pub(crate) fn encode_word_with_zero_tail(information: u32, previous: u32) -> u32 {
    let data = information << 2;
    let unsolved = encode_word(data, previous);
    // `d24` enters both D29 and D30, `d23` only D30.
    let d24 = (unsolved >> 1) & 1;
    let d23 = (unsolved & 1) ^ d24;
    encode_word(data | (d23 << 1) | d24, previous)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Subscripts of `d` in the rows `D25..D30` of IS-GPS-200 Table 20-XIV.
    const TABLE_20_XIV: [&[u32]; 6] = [
        &[1, 2, 3, 5, 6, 10, 11, 12, 13, 14, 17, 18, 20, 23],
        &[2, 3, 4, 6, 7, 11, 12, 13, 14, 15, 18, 19, 21, 24],
        &[1, 3, 4, 5, 7, 8, 12, 13, 14, 15, 16, 19, 20, 22],
        &[2, 4, 5, 6, 8, 9, 13, 14, 15, 16, 17, 20, 21, 23],
        &[1, 3, 5, 6, 7, 9, 10, 14, 15, 16, 17, 18, 21, 22, 24],
        &[3, 5, 6, 8, 9, 10, 11, 13, 15, 19, 22, 23, 24],
    ];

    #[test]
    fn single_source_bits_reach_the_parity_bits_of_table_20_xiv() {
        for d in 1..=24 {
            let word = encode_word(1 << (24 - d), 0);
            assert_eq!(word >> 6, 1 << (24 - d));
            for (row, subscripts) in TABLE_20_XIV.iter().enumerate() {
                let parity_bit = (word >> (5 - row)) & 1;
                assert_eq!(parity_bit == 1, subscripts.contains(&d), "d{d} row {row}");
            }
        }
    }

    #[test]
    fn previous_word_tail_complements_data_and_enters_parity() {
        // D29* enters D25, D27, D30; D30* enters D26, D28, D29 and complements D1..D24.
        assert_eq!(encode_word(0, 0b10), 0b10_1001);
        assert_eq!(encode_word(0, 0b01), (0xFF_FFFF << 6) | 0b01_0110);
        assert_eq!(encode_word(0, 0b11), (0xFF_FFFF << 6) | 0b11_1111);
    }

    #[test]
    fn zero_tail_words_preserve_information_bits() {
        for previous in 0..4 {
            for information in [0, 1, 2, 0x2A_AAAA, 0x15_5555, 0x3F_FFFF] {
                let word = encode_word_with_zero_tail(information, previous);
                assert_eq!(word & 0b11, 0);
                let complement = if previous & 1 == 1 { 0x3F_FFFF } else { 0 };
                assert_eq!((word >> 8) ^ complement, information);
            }
        }
    }
}
