use core::fmt;

use klingsor_domain::{Constellation, GpstTime, SatelliteId, ATTOSECONDS_PER_SECOND};

use crate::lnav::parity::{encode_word, encode_word_with_zero_tail};
use crate::lnav::quantization::{
    quantize, LSB_ANGLE, LSB_C_METERS, LSB_C_RAD, LSB_ECC, LSB_F0, LSB_F1, LSB_F2, LSB_RATE,
    LSB_SQRT_A, LSB_TGD,
};
use crate::lnav::{frame_start_lnav, LnavEphemeris, LnavFitInterval};
use crate::time::WeekTowDisplay;

/// Number of bits in one 30 s LNAV frame.
pub const LNAV_FRAME_BITS: usize = 1500;

const WORD_BITS: usize = 30;
const WORDS_PER_SUBFRAME: usize = 10;

const TLM_PREAMBLE: u32 = 0x8B;
const SUBFRAME_SECONDS: u32 = 6;
const TOW_COUNTS_PER_WEEK: u32 = 100_800;
/// LSB of `toc` and `toe` [s].
const EPOCH_LSB_SECONDS: i128 = 16;
/// AODO marking the navigation message correction table as unavailable.
const AODO_UNAVAILABLE: u32 = 0x1F;
/// QZSS `T_GD` bit pattern marking the group delay as unavailable.
const TGD_UNAVAILABLE: u32 = 0x80;
const GPS_NOMINAL_FIT_HOURS: f64 = 4.0;

/// Error returned when an ephemeris record cannot be represented in an LNAV frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LnavEncodingError {
    /// The frame start is not a 30 s boundary of a representable GPS week.
    InvalidFrameStart { time: GpstTime },
    /// A GPS record lacks a field that has no defined "unavailable" value.
    MissingField {
        sat: SatelliteId,
        field: &'static str,
    },
    /// The value, rounded to its LSB, does not fit the bit width of the field.
    FieldOutOfRange {
        sat: SatelliteId,
        field: &'static str,
        value: f64,
    },
    /// `toc` or `toe` is not a multiple of 16 s in its GPS week.
    EpochOffGrid {
        sat: SatelliteId,
        field: &'static str,
        time: GpstTime,
    },
}

impl fmt::Display for LnavEncodingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFrameStart { time } => write!(
                f,
                "LNAV frame start must be a 30 s boundary of the GPS week: {}",
                WeekTowDisplay(*time)
            ),
            Self::MissingField { sat, field } => write!(
                f,
                "{:?} PRN {}: LNAV encoding requires `{field}`",
                sat.constellation, sat.number
            ),
            Self::FieldOutOfRange { sat, field, value } => write!(
                f,
                "{:?} PRN {}: `{field}` = {value} exceeds its LNAV bit width",
                sat.constellation, sat.number
            ),
            Self::EpochOffGrid { sat, field, time } => write!(
                f,
                "{:?} PRN {}: `{field}` is not on the 16 s LNAV grid: {}",
                sat.constellation,
                sat.number,
                WeekTowDisplay(*time)
            ),
        }
    }
}

impl std::error::Error for LnavEncodingError {}

/// One encoded 30 s LNAV frame (subframes 1 to 5) with parity.
///
/// Every subframe starts from `D29* = D30* = 0`, so frames are independent of each other.
#[derive(Debug, Clone, PartialEq)]
pub struct LnavFrame {
    start: GpstTime,
    words: [[u32; WORDS_PER_SUBFRAME]; 5],
}

impl LnavFrame {
    /// Encodes the frame starting at `frame_start` (a 30 s boundary of the GPS week).
    ///
    /// Subframes 1 to 3 carry `eph`, subframes 4 and 5 dummy pages. The week number is
    /// that of `frame_start`. Real values are rounded to the nearest LSB; angles are not
    /// wrapped into the two's-complement range. Whether `eph` is valid at `frame_start` is
    /// not checked (see [`super::select_lnav_ephemeris`]).
    pub fn encode(eph: &LnavEphemeris, frame_start: GpstTime) -> Result<Self, LnavEncodingError> {
        let invalid_start = LnavEncodingError::InvalidFrameStart { time: frame_start };
        if frame_start_lnav(frame_start) != Some(frame_start) {
            return Err(invalid_start);
        }
        let (week, tow) = frame_start.to_week_tow().ok_or(invalid_start)?;
        // Below 604_800 by the definition of the time of week.
        let tow_s = (tow.as_attoseconds() / ATTOSECONDS_PER_SECOND) as u32;
        let first_tow_count = tow_s / SUBFRAME_SECONDS;

        let subframes = [
            (1, subframe1_data(eph, week)?),
            (2, subframe2_data(eph)?),
            (3, subframe3_data(eph)?),
            (4, dummy_page_data(eph.sat.constellation)),
            (5, dummy_page_data(eph.sat.constellation)),
        ];
        Ok(Self {
            start: frame_start,
            words: subframes.map(|(id, data)| {
                let next_tow_count = (first_tow_count + id) % TOW_COUNTS_PER_WEEK;
                encode_subframe(next_tow_count, id, data)
            }),
        })
    }

    /// GPST at the leading edge of the first bit, in SV transmission time.
    #[must_use]
    pub fn start(&self) -> GpstTime {
        self.start
    }

    /// Returns bit `index` in transmission order.
    ///
    /// # Panics
    ///
    /// Panics if `index >= LNAV_FRAME_BITS`.
    #[must_use]
    pub fn bit(&self, index: usize) -> bool {
        let word_index = index / WORD_BITS;
        let word = self.words[word_index / WORDS_PER_SUBFRAME][word_index % WORDS_PER_SUBFRAME];
        (word >> (WORD_BITS - 1 - index % WORD_BITS)) & 1 == 1
    }

    /// Transmitted words by subframe, right-aligned with `D1` in bit 29 and `D30` in bit 0.
    #[must_use]
    pub fn words(&self) -> &[[u32; WORDS_PER_SUBFRAME]; 5] {
        &self.words
    }
}

/// Source data of words 3 to 10: 24 bits each, except 22 information bits in word 10.
type SubframeData = [u32; 8];

fn encode_subframe(
    next_tow_count: u32,
    subframe_id: u32,
    data: SubframeData,
) -> [u32; WORDS_PER_SUBFRAME] {
    let mut words = [0; WORDS_PER_SUBFRAME];
    words[0] = encode_word(TLM_PREAMBLE << 16, 0);
    // Alert and anti-spoof flags (bits 18 and 19) are zero.
    words[1] = encode_word_with_zero_tail((next_tow_count << 5) | subframe_id, words[0]);
    for (i, &word_data) in data[..7].iter().enumerate() {
        words[i + 2] = encode_word(word_data, words[i + 1]);
    }
    words[9] = encode_word_with_zero_tail(data[7], words[8]);
    words
}

/// Clock parameters and SV status (IS-GPS-200 Figure 20-1, sheet 1).
fn subframe1_data(eph: &LnavEphemeris, week: u32) -> Result<SubframeData, LnavEncodingError> {
    let gps = eph.sat.constellation == Constellation::Gps;
    let field = |name, value, bits| unsigned(eph.sat, name, value, 1.0, bits);

    let code = field("code", f64::from(eph.code), 2)?;
    let sva = field("sva", f64::from(eph.sva), 4)?;
    let svh = field("svh", f64::from(eph.svh), 6)?;
    let iodc = field("iodc", f64::from(eph.iodc), 10)?;
    let flag = match eph.flag {
        None if gps => return Err(missing(eph.sat, "flag")),
        // IS-QZSS-PNT-006 Section 4.1.2.3 (6) fixes the QZSS flag to 1.
        flag => u32::from(flag.unwrap_or(true)),
    };
    let tgd = match eph.tgd {
        None if gps => return Err(missing(eph.sat, "tgd")),
        None => TGD_UNAVAILABLE,
        Some(value) => {
            let tgd = signed(eph.sat, "tgd", value, LSB_TGD, 8)?;
            if !gps && tgd == TGD_UNAVAILABLE {
                return Err(LnavEncodingError::FieldOutOfRange {
                    sat: eph.sat,
                    field: "tgd",
                    value,
                });
            }
            tgd
        }
    };
    let toc = epoch(eph.sat, "toc", eph.toc)?;
    let f2 = signed(eph.sat, "f2", eph.f2, LSB_F2, 8)?;
    let f1 = signed(eph.sat, "f1", eph.f1, LSB_F1, 16)?;
    let f0 = signed(eph.sat, "f0", eph.f0, LSB_F0, 22)?;

    Ok([
        ((week % 1024) << 14) | (code << 12) | (sva << 8) | (svh << 2) | (iodc >> 8),
        flag << 23,
        0,
        0,
        tgd,
        ((iodc & 0xFF) << 16) | toc,
        (f2 << 16) | f1,
        f0,
    ])
}

/// First part of the ephemeris (IS-GPS-200 Figure 20-1, sheet 2).
fn subframe2_data(eph: &LnavEphemeris) -> Result<SubframeData, LnavEncodingError> {
    let iode = u32::from(eph.iode);
    let crs = signed(eph.sat, "crs", eph.crs, LSB_C_METERS, 16)?;
    let deln = signed(eph.sat, "deln", eph.deln, LSB_RATE, 16)?;
    let m0 = signed(eph.sat, "m0", eph.m0, LSB_ANGLE, 32)?;
    let cuc = signed(eph.sat, "cuc", eph.cuc, LSB_C_RAD, 16)?;
    let e = unsigned(eph.sat, "e", eph.e, LSB_ECC, 32)?;
    let cus = signed(eph.sat, "cus", eph.cus, LSB_C_RAD, 16)?;
    let sqrt_a = unsigned(eph.sat, "sqrt_a", eph.sqrt_a(), LSB_SQRT_A, 32)?;
    let toe = epoch(eph.sat, "toe", eph.toe)?;
    let extended_fit = match eph.fit {
        None => false,
        Some(LnavFitInterval::Hours(hours)) => hours > GPS_NOMINAL_FIT_HOURS,
        Some(LnavFitInterval::Flag(flag)) => flag,
    };

    Ok([
        (iode << 16) | crs,
        (deln << 8) | (m0 >> 24),
        m0 & 0xFF_FFFF,
        (cuc << 8) | (e >> 24),
        e & 0xFF_FFFF,
        (cus << 8) | (sqrt_a >> 24),
        sqrt_a & 0xFF_FFFF,
        (toe << 6) | (u32::from(extended_fit) << 5) | AODO_UNAVAILABLE,
    ])
}

/// Second part of the ephemeris (IS-GPS-200 Figure 20-1, sheet 3).
fn subframe3_data(eph: &LnavEphemeris) -> Result<SubframeData, LnavEncodingError> {
    let cic = signed(eph.sat, "cic", eph.cic, LSB_C_RAD, 16)?;
    let omg0 = signed(eph.sat, "omg0", eph.omg0, LSB_ANGLE, 32)?;
    let cis = signed(eph.sat, "cis", eph.cis, LSB_C_RAD, 16)?;
    let i0 = signed(eph.sat, "i0", eph.i0, LSB_ANGLE, 32)?;
    let crc = signed(eph.sat, "crc", eph.crc, LSB_C_METERS, 16)?;
    let omg = signed(eph.sat, "omg", eph.omg, LSB_ANGLE, 32)?;
    let omgd = signed(eph.sat, "omgd", eph.omgd, LSB_RATE, 24)?;
    let idot = signed(eph.sat, "idot", eph.idot, LSB_RATE, 14)?;

    Ok([
        (cic << 8) | (omg0 >> 24),
        omg0 & 0xFF_FFFF,
        (cis << 8) | (i0 >> 24),
        i0 & 0xFF_FFFF,
        (crc << 8) | (omg >> 24),
        omg & 0xFF_FFFF,
        omgd,
        (u32::from(eph.iode) << 14) | idot,
    ])
}

/// Page without almanac, ionosphere, or UTC data: SV ID 0 and alternating bits.
///
/// GPS sends a dummy SV page with data ID 1 (IS-GPS-200 Section 20.3.3.5.1). QZSS defines
/// only data ID 3, for which SV ID 0 marks a subframe in test mode that users must ignore
/// (IS-QZSS-PNT-006 Table 4.1.2-2).
const fn dummy_page_data(constellation: Constellation) -> SubframeData {
    const ALTERNATING: u32 = 0xAA_AAAA;
    let data_id = match constellation {
        Constellation::Gps => 0b01,
        Constellation::Qzss => 0b11,
    };
    [
        (data_id << 22) | (ALTERNATING >> 8),
        ALTERNATING,
        ALTERNATING,
        ALTERNATING,
        ALTERNATING,
        ALTERNATING,
        ALTERNATING,
        ALTERNATING >> 2,
    ]
}

/// Encodes `value` as a two's-complement field of `bits` bits.
fn signed(
    sat: SatelliteId,
    field: &'static str,
    value: f64,
    lsb: f64,
    bits: u32,
) -> Result<u32, LnavEncodingError> {
    let half_range = (1_u64 << (bits - 1)) as f64;
    let quantized = quantize(value, lsb);
    if !(-half_range..half_range).contains(&quantized) {
        return Err(LnavEncodingError::FieldOutOfRange { sat, field, value });
    }
    Ok(((quantized as i64) & ((1 << bits) - 1)) as u32)
}

fn unsigned(
    sat: SatelliteId,
    field: &'static str,
    value: f64,
    lsb: f64,
    bits: u32,
) -> Result<u32, LnavEncodingError> {
    let range = (1_u64 << bits) as f64;
    let quantized = quantize(value, lsb);
    if !(0.0..range).contains(&quantized) {
        return Err(LnavEncodingError::FieldOutOfRange { sat, field, value });
    }
    Ok(quantized as u32)
}

/// Encodes the time of week of `time` in 16 s units.
fn epoch(sat: SatelliteId, field: &'static str, time: GpstTime) -> Result<u32, LnavEncodingError> {
    const LSB: i128 = EPOCH_LSB_SECONDS * ATTOSECONDS_PER_SECOND;
    match time.to_week_tow() {
        Some((_, tow)) if tow.as_attoseconds() % LSB == 0 => {
            Ok((tow.as_attoseconds() / LSB) as u32)
        }
        _ => Err(LnavEncodingError::EpochOffGrid { sat, field, time }),
    }
}

fn missing(sat: SatelliteId, field: &'static str) -> LnavEncodingError {
    LnavEncodingError::MissingField { sat, field }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lnav::quantization::GPS_PI;
    use crate::lnav::test_ephemeris;

    const GPS: SatelliteId = SatelliteId::new(Constellation::Gps, 5);
    const QZSS: SatelliteId = SatelliteId::new(Constellation::Qzss, 194);

    fn gpst(week: u32, tow_s: f64) -> GpstTime {
        GpstTime::from_week_seconds(week, tow_s).unwrap()
    }

    fn gps_ephemeris() -> LnavEphemeris {
        LnavEphemeris {
            flag: Some(false),
            ..test_ephemeris(GPS, gpst(2427, 273_600.0))
        }
    }

    fn encode(eph: &LnavEphemeris) -> LnavFrame {
        LnavFrame::encode(eph, gpst(2427, 273_600.0)).unwrap()
    }

    /// Reads source data at 1-based subframe bit positions, as numbered in Figure 20-1.
    fn read(frame: &LnavFrame, subframe: usize, parts: &[(usize, usize)]) -> u32 {
        let bit = |number: usize| frame.bit((subframe - 1) * 300 + number - 1);
        let mut value = 0;
        for &(first, length) in parts {
            for number in first..first + length {
                let word_start = (number - 1) / 30 * 30;
                let complemented = word_start > 0 && bit(word_start);
                value = (value << 1) | u32::from(bit(number) ^ complemented);
            }
        }
        value
    }

    #[test]
    fn fields_occupy_the_positions_of_figure_20_1() {
        let eph = LnavEphemeris {
            iode: 0xA7,
            iodc: 0x2A7,
            sva: 9,
            svh: 0x2B,
            code: 2,
            flag: Some(true),
            toe: gpst(2427, 604_784.0),
            toc: gpst(2427, 16.0),
            a: (0x8123_4567_u32 as f64 * LSB_SQRT_A).powi(2),
            e: 0xFEDC_BA98_u32 as f64 * LSB_ECC,
            i0: 0x1234_5678 as f64 * LSB_ANGLE,
            omg0: 0x7FFF_FFFF as f64 * LSB_ANGLE,
            omg: -LSB_ANGLE,
            m0: -GPS_PI,
            deln: -32_768.0 * LSB_RATE,
            omgd: -8_388_608.0 * LSB_RATE,
            idot: -8_192.0 * LSB_RATE,
            crc: 32_767.0 * LSB_C_METERS,
            crs: -2.0 * LSB_C_METERS,
            cuc: -32_768.0 * LSB_C_RAD,
            cus: 0x1234 as f64 * LSB_C_RAD,
            cic: -3.0 * LSB_C_RAD,
            cis: 32_767.0 * LSB_C_RAD,
            fit: Some(LnavFitInterval::Hours(6.0)),
            f0: -2_097_152.0 * LSB_F0,
            f1: 32_767.0 * LSB_F1,
            f2: -128.0 * LSB_F2,
            tgd: Some(-127.0 * LSB_TGD),
            ..gps_ephemeris()
        };
        let frame = encode(&eph);

        for (name, subframe, parts, expected) in [
            ("wn", 1, &[(61, 10)][..], 2427 - 2048),
            ("code", 1, &[(71, 2)], 2),
            ("sva", 1, &[(73, 4)], 9),
            ("svh", 1, &[(77, 6)], 0x2B),
            ("iodc", 1, &[(83, 2), (211, 8)], 0x2A7),
            ("flag", 1, &[(91, 1)], 1),
            ("reserved w4", 1, &[(92, 23)], 0),
            ("reserved w5", 1, &[(121, 24)], 0),
            ("reserved w6", 1, &[(151, 24)], 0),
            ("reserved w7", 1, &[(181, 16)], 0),
            ("tgd", 1, &[(197, 8)], 0x81),
            ("toc", 1, &[(219, 16)], 1),
            ("f2", 1, &[(241, 8)], 0x80),
            ("f1", 1, &[(249, 16)], 0x7FFF),
            ("f0", 1, &[(271, 22)], 0x20_0000),
            ("iode", 2, &[(61, 8)], 0xA7),
            ("crs", 2, &[(69, 16)], 0xFFFE),
            ("deln", 2, &[(91, 16)], 0x8000),
            ("m0", 2, &[(107, 8), (121, 24)], 0x8000_0000),
            ("cuc", 2, &[(151, 16)], 0x8000),
            ("e", 2, &[(167, 8), (181, 24)], 0xFEDC_BA98),
            ("cus", 2, &[(211, 16)], 0x1234),
            ("sqrt_a", 2, &[(227, 8), (241, 24)], 0x8123_4567),
            ("toe", 2, &[(271, 16)], 37_799),
            ("fit", 2, &[(287, 1)], 1),
            ("aodo", 2, &[(288, 5)], 0x1F),
            ("cic", 3, &[(61, 16)], 0xFFFD),
            ("omg0", 3, &[(77, 8), (91, 24)], 0x7FFF_FFFF),
            ("cis", 3, &[(121, 16)], 0x7FFF),
            ("i0", 3, &[(137, 8), (151, 24)], 0x1234_5678),
            ("crc", 3, &[(181, 16)], 0x7FFF),
            ("omg", 3, &[(197, 8), (211, 24)], 0xFFFF_FFFF),
            ("omgd", 3, &[(241, 24)], 0x80_0000),
            ("iode", 3, &[(271, 8)], 0xA7),
            ("idot", 3, &[(279, 14)], 0x2000),
        ] {
            assert_eq!(
                read(&frame, subframe, parts),
                expected,
                "SF{subframe} {name}"
            );
        }
    }

    #[test]
    fn every_subframe_has_tlm_how_and_zero_tails() {
        let start = gpst(2427, 273_600.0);
        let frame = LnavFrame::encode(&gps_ephemeris(), start).unwrap();
        assert_eq!(frame.start(), start);

        for subframe in 1..=5 {
            assert_eq!(read(&frame, subframe, &[(1, 8)]), 0b1000_1011);
            assert_eq!(read(&frame, subframe, &[(9, 16)]), 0);
            assert_eq!(
                read(&frame, subframe, &[(31, 17)]),
                273_600 / 6 + subframe as u32
            );
            assert_eq!(read(&frame, subframe, &[(48, 2)]), 0);
            assert_eq!(read(&frame, subframe, &[(50, 3)]), subframe as u32);
            for word in [2, 10] {
                assert_eq!(frame.words()[subframe - 1][word - 1] & 0b11, 0);
            }
        }
    }

    #[test]
    fn bits_follow_words_in_transmission_order() {
        let frame = encode(&gps_ephemeris());
        let from_words: Vec<bool> = frame
            .words()
            .iter()
            .flatten()
            .flat_map(|word| (0..30).rev().map(move |shift| (word >> shift) & 1 == 1))
            .collect();
        let from_bits: Vec<bool> = (0..LNAV_FRAME_BITS).map(|i| frame.bit(i)).collect();
        assert_eq!(from_bits, from_words);
    }

    #[test]
    fn week_and_tow_count_follow_the_frame_across_rollovers() {
        // Week 2048 starts a new 1024-week cycle.
        let eph = LnavEphemeris {
            toe: gpst(2048, 0.0),
            toc: gpst(2048, 0.0),
            ..gps_ephemeris()
        };
        let last = LnavFrame::encode(&eph, gpst(2047, 604_770.0)).unwrap();
        assert_eq!(read(&last, 1, &[(61, 10)]), 1023);
        let tow_counts =
            |frame: &LnavFrame| [1, 2, 3, 4, 5].map(|subframe| read(frame, subframe, &[(31, 17)]));
        assert_eq!(tow_counts(&last), [100_796, 100_797, 100_798, 100_799, 0]);

        let first = LnavFrame::encode(&eph, gpst(2048, 0.0)).unwrap();
        assert_eq!(read(&first, 1, &[(61, 10)]), 0);
        assert_eq!(tow_counts(&first), [1, 2, 3, 4, 5]);
        assert_eq!(read(&last, 2, &[(271, 16)]), read(&first, 2, &[(271, 16)]));
    }

    #[test]
    fn schedule_selection_and_message_switch_together_at_week_rollover() {
        use crate::lnav::{evaluate_lnav, select_lnav_ephemeris};
        use crate::{ephemeris_schedule, select_ephemeris, BroadcastNavigationData};
        use klingsor_domain::{GpstDuration, SignalCode, SignalSpec};

        let rollover = gpst(2048, 0.0);
        let tick = GpstDuration::from_attoseconds(1);
        let first = rollover - tick;
        let last = rollover + tick;
        // Two eligible records tie at the first frame of the new week.
        let offset = GpstDuration::from_seconds(1_920);
        for sat in [GPS, QZSS] {
            let old = LnavEphemeris {
                flag: (sat == GPS).then_some(false),
                ..test_ephemeris(sat, rollover - offset)
            };
            let new = LnavEphemeris {
                iode: 2,
                iodc: 258,
                flag: old.flag,
                ..test_ephemeris(sat, rollover + offset)
            };
            let (data, _) = BroadcastNavigationData::from_lnav([new, old]).unwrap();
            let signal = SignalSpec::new(sat, SignalCode::L1CA);
            let select = |time| select_ephemeris(&data, signal, time).unwrap();
            let schedule = ephemeris_schedule(&data, signal, first, last).unwrap();
            assert_eq!(
                schedule,
                [(first, select(first)), (rollover, select(rollover))]
            );

            for (time, expected, week) in [(first, old, 1023), (rollover, new, 0), (last, new, 0)] {
                let record = select_lnav_ephemeris(&data, sat, time).unwrap();
                assert_eq!(*record, expected);
                assert_eq!(
                    select(time).evaluate(time).unwrap(),
                    evaluate_lnav(record, time).unwrap()
                );

                let frame = LnavFrame::encode(record, frame_start_lnav(time).unwrap()).unwrap();
                assert_eq!(read(&frame, 1, &[(61, 10)]), week);
                assert_eq!(
                    read(&frame, 1, &[(83, 2), (211, 8)]),
                    u32::from(expected.iodc)
                );
                assert_eq!(read(&frame, 2, &[(61, 8)]), u32::from(expected.iode));
                assert_eq!(read(&frame, 3, &[(271, 8)]), u32::from(expected.iode));
            }
        }
    }

    #[test]
    fn subframes_4_and_5_are_dummy_pages() {
        let gps = encode(&gps_ephemeris());
        let qzss = encode(&test_ephemeris(QZSS, gpst(2427, 273_600.0)));
        for (frame, subframe, data_id) in [
            (&gps, 4, 0b01),
            (&gps, 5, 0b01),
            (&qzss, 4, 0b11),
            (&qzss, 5, 0b11),
        ] {
            assert_eq!(read(frame, subframe, &[(61, 2)]), data_id);
            assert_eq!(read(frame, subframe, &[(63, 6)]), 0);
            assert_eq!(read(frame, subframe, &[(69, 16)]), 0xAAAA);
            for word_start in [91, 121, 151, 181, 211, 241] {
                assert_eq!(read(frame, subframe, &[(word_start, 24)]), 0xAA_AAAA);
            }
            assert_eq!(read(frame, subframe, &[(271, 22)]), 0x2A_AAAA);
        }
    }

    #[test]
    fn missing_metadata_is_encoded_for_qzss_and_rejected_for_gps() {
        let qzss = test_ephemeris(QZSS, gpst(2427, 273_600.0));
        let frame = encode(&qzss);
        assert_eq!(read(&frame, 1, &[(91, 1)]), 1);
        assert_eq!(read(&frame, 1, &[(197, 8)]), 0b1000_0000);
        assert_eq!(read(&frame, 2, &[(287, 1)]), 0);

        let error = |eph| LnavFrame::encode(&eph, gpst(2427, 273_600.0)).unwrap_err();
        assert_eq!(
            error(LnavEphemeris {
                flag: None,
                ..gps_ephemeris()
            }),
            missing(GPS, "flag")
        );
        assert_eq!(
            error(LnavEphemeris {
                tgd: None,
                ..gps_ephemeris()
            }),
            missing(GPS, "tgd")
        );
    }

    #[test]
    fn fit_flag_marks_intervals_longer_than_nominal() {
        for (sat, fit, expected) in [
            (GPS, None, 0),
            (GPS, Some(LnavFitInterval::Hours(4.0)), 0),
            (GPS, Some(LnavFitInterval::Hours(6.0)), 1),
            (QZSS, Some(LnavFitInterval::Flag(false)), 0),
            (QZSS, Some(LnavFitInterval::Flag(true)), 1),
        ] {
            let eph = LnavEphemeris {
                sat,
                fit,
                ..gps_ephemeris()
            };
            assert_eq!(read(&encode(&eph), 2, &[(287, 1)]), expected, "{fit:?}");
        }
    }

    #[test]
    fn values_beyond_the_bit_width_are_rejected() {
        let encode_error =
            |eph: LnavEphemeris, name| match LnavFrame::encode(&eph, gpst(2427, 273_600.0)) {
                Err(LnavEncodingError::FieldOutOfRange { field, .. }) => assert_eq!(field, name),
                other => panic!("{name}: {other:?}"),
            };
        let base = gps_ephemeris();

        // +pi is one LSB beyond the largest encodable angle; so is anything that rounds to it.
        for m0 in [GPS_PI, GPS_PI - 0.4 * LSB_ANGLE, -GPS_PI - 0.6 * LSB_ANGLE] {
            encode_error(LnavEphemeris { m0, ..base }, "m0");
        }
        encode_error(LnavEphemeris { omg0: 4.0, ..base }, "omg0");
        encode_error(LnavEphemeris { e: 0.5, ..base }, "e");
        encode_error(LnavEphemeris { f0: 1e-3, ..base }, "f0");
        encode_error(
            LnavEphemeris {
                crs: f64::NAN,
                ..base
            },
            "crs",
        );
        encode_error(LnavEphemeris { svh: 64, ..base }, "svh");
        encode_error(LnavEphemeris { iodc: 1024, ..base }, "iodc");

        // The most negative GPS group delay is a value, the QZSS one means "unavailable".
        let tgd = Some(-128.0 * LSB_TGD);
        let frame = encode(&LnavEphemeris { tgd, ..base });
        assert_eq!(read(&frame, 1, &[(197, 8)]), 0x80);
        encode_error(
            LnavEphemeris {
                sat: QZSS,
                tgd,
                ..base
            },
            "tgd",
        );
    }

    #[test]
    fn epochs_and_frame_starts_off_their_grids_are_rejected() {
        let start = gpst(2427, 273_600.0);
        let off_grid = gpst(2427, 273_608.0);
        assert_eq!(
            LnavFrame::encode(
                &LnavEphemeris {
                    toc: off_grid,
                    ..gps_ephemeris()
                },
                start
            ),
            Err(LnavEncodingError::EpochOffGrid {
                sat: GPS,
                field: "toc",
                time: off_grid
            })
        );
        for time in [
            gpst(2427, 273_606.0),
            GpstTime::from_seconds_since_epoch(-30),
        ] {
            assert_eq!(
                LnavFrame::encode(&gps_ephemeris(), time),
                Err(LnavEncodingError::InvalidFrameStart { time })
            );
        }
    }
}
