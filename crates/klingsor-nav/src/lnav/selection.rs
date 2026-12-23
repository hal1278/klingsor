use core::cmp::Reverse;

use klingsor_domain::{Constellation, GpstDuration, GpstTime, SatelliteId, ATTOSECONDS_PER_SECOND};

use crate::broadcast::BroadcastNavigationData;
use crate::ephemeris::EphemerisSelectionError;
use crate::lnav::{LnavEphemeris, LnavFitInterval};

const FRAME_ATTOSECONDS: i128 = 30 * ATTOSECONDS_PER_SECOND;

/// Half validity windows of records without a fit interval, or with the QZSS extended flag.
const GPS_NOMINAL_HALF_WINDOW_S: f64 = 7_200.0;
const QZSS_NOMINAL_HALF_WINDOW_S: f64 = 3_600.0;
const QZSS_EXTENDED_HALF_WINDOW_S: f64 = 7_200.0;

/// Rank of `ttr` among records with the same `toe`; variants are in ascending preference.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum TtrRank {
    Absent,
    /// Transmitted after the selection time; earlier is preferred.
    Later(Reverse<GpstTime>),
    /// Transmitted by the selection time; later is preferred.
    Sent(GpstTime),
}

/// Returns the start of the 30 s LNAV frame containing `time`.
///
/// Returns `None` if `time` has no GPS week representation.
#[must_use]
pub fn frame_start_lnav(time: GpstTime) -> Option<GpstTime> {
    let (_, tow) = time.to_week_tow()?;
    time.checked_sub(GpstDuration::from_attoseconds(
        tow.as_attoseconds() % FRAME_ATTOSECONDS,
    ))
}

pub(crate) fn next_frame_start_lnav(time: GpstTime) -> Option<GpstTime> {
    frame_start_lnav(time)?.checked_add(GpstDuration::from_attoseconds(FRAME_ATTOSECONDS))
}

/// Selects the LNAV record of `sat` for the frame containing the SV transmission time.
///
/// Records are eligible within half their fit interval of `toe` (inclusive) and
/// ranked by `|t_sel - toe|`, later `toe`, `ttr`, `iodc`, then `iode`. SV health
/// is not considered.
pub fn select_lnav_ephemeris(
    data: &BroadcastNavigationData,
    sat: SatelliteId,
    sv_transmission_time: GpstTime,
) -> Result<&LnavEphemeris, EphemerisSelectionError> {
    let selection_time =
        frame_start_lnav(sv_transmission_time).ok_or(EphemerisSelectionError::TimeOutOfRange {
            time: sv_transmission_time,
        })?;
    let records = data.lnav_ephemerides_for(sat);
    if records.is_empty() {
        return Err(EphemerisSelectionError::NoRecord { sat });
    }

    records
        .iter()
        .filter_map(|eph| {
            let distance = selection_time
                .attoseconds_since_epoch()
                .abs_diff(eph.toe.attoseconds_since_epoch());
            (distance <= half_window_attoseconds(eph)).then_some((distance, eph))
        })
        .max_by_key(|&(distance, eph)| {
            let ttr_rank = match eph.ttr {
                None => TtrRank::Absent,
                Some(ttr) if ttr <= selection_time => TtrRank::Sent(ttr),
                Some(ttr) => TtrRank::Later(Reverse(ttr)),
            };
            (Reverse(distance), eph.toe, ttr_rank, eph.iodc, eph.iode)
        })
        .map(|(_, eph)| eph)
        .ok_or(EphemerisSelectionError::NoEligibleRecord {
            sat,
            selection_time,
        })
}

fn half_window_attoseconds(eph: &LnavEphemeris) -> u128 {
    let seconds = match (eph.sat.constellation, eph.fit) {
        (Constellation::Gps, Some(LnavFitInterval::Hours(hours))) => hours * 1_800.0,
        (Constellation::Gps, None) => GPS_NOMINAL_HALF_WINDOW_S,
        (Constellation::Qzss, Some(LnavFitInterval::Flag(false)) | None) => {
            QZSS_NOMINAL_HALF_WINDOW_S
        }
        (Constellation::Qzss, Some(LnavFitInterval::Flag(true))) => QZSS_EXTENDED_HALF_WINDOW_S,
        (Constellation::Gps, Some(LnavFitInterval::Flag(_)))
        | (Constellation::Qzss, Some(LnavFitInterval::Hours(_))) => {
            unreachable!("normalization rejects a fit interval of the other constellation")
        }
    };
    // A window too long to represent covers every time.
    GpstDuration::try_from_seconds_f64(seconds)
        .map_or(u128::MAX, |window| window.as_attoseconds().unsigned_abs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lnav::test_ephemeris;

    const GPS: SatelliteId = SatelliteId::new(Constellation::Gps, 5);
    const QZSS: SatelliteId = SatelliteId::new(Constellation::Qzss, 194);

    fn at(seconds: i64) -> GpstTime {
        GpstTime::from_week_seconds(2427, 0.0).unwrap() + GpstDuration::from_seconds(seconds)
    }

    /// Record with `toe` at `seconds` into week 2427, identified by `iodc`.
    fn record(seconds: i64, iodc: u16) -> LnavEphemeris {
        LnavEphemeris {
            iode: (iodc & 0xFF) as u8,
            iodc,
            ..test_ephemeris(GPS, at(seconds))
        }
    }

    fn sent(seconds: i64, iodc: u16, ttr: Option<i64>) -> LnavEphemeris {
        LnavEphemeris {
            ttr: ttr.map(at),
            ..record(seconds, iodc)
        }
    }

    /// Selects from `records` in both input orders and returns the chosen `iodc`.
    fn selected_iodc(records: &[LnavEphemeris], time: GpstTime) -> u16 {
        let select = |records: Vec<LnavEphemeris>| {
            let (data, _) = BroadcastNavigationData::from_lnav(records).unwrap();
            select_lnav_ephemeris(&data, GPS, time).unwrap().iodc
        };
        let iodc = select(records.to_vec());
        assert_eq!(select(records.iter().rev().copied().collect()), iodc);
        iodc
    }

    #[test]
    fn frame_start_floors_to_30_seconds_of_the_week() {
        let attosecond = GpstDuration::from_attoseconds(1);
        for seconds in [0, 30, 604_770] {
            let start = at(seconds);
            let end = start + GpstDuration::from_seconds(30);
            assert_eq!(frame_start_lnav(start), Some(start));
            assert_eq!(frame_start_lnav(end - attosecond), Some(start));
            assert_eq!(frame_start_lnav(end), Some(end));
        }
        assert_eq!(frame_start_lnav(at(0) - attosecond), Some(at(-30)));
        assert_eq!(
            frame_start_lnav(GpstTime::from_attoseconds_since_epoch(-1)),
            None
        );
    }

    #[test]
    fn half_window_is_inclusive_at_the_frame_start() {
        let cases = [
            (GPS, Some(LnavFitInterval::Hours(4.0)), 7_200),
            (GPS, Some(LnavFitInterval::Hours(6.0)), 10_800),
            (GPS, None, 7_200),
            (QZSS, Some(LnavFitInterval::Flag(false)), 3_600),
            (QZSS, None, 3_600),
            (QZSS, Some(LnavFitInterval::Flag(true)), 7_200),
        ];
        let toe_s = 259_200;
        let attosecond = GpstDuration::from_attoseconds(1);
        for (sat, fit, half) in cases {
            let eph = LnavEphemeris {
                fit,
                ..test_ephemeris(sat, at(toe_s))
            };
            let (data, _) = BroadcastNavigationData::from_lnav([eph]).unwrap();
            let select = |time| select_lnav_ephemeris(&data, sat, time).map(|eph| eph.toe);

            // The frame starting at the upper limit stays eligible until it ends.
            let next_frame = at(toe_s + half + 30);
            for time in [at(toe_s - half), at(toe_s + half), next_frame - attosecond] {
                assert_eq!(select(time), Ok(at(toe_s)), "{fit:?}");
            }
            for (time, selection_time) in [
                (at(toe_s - half) - attosecond, at(toe_s - half - 30)),
                (next_frame, next_frame),
            ] {
                assert_eq!(
                    select(time),
                    Err(EphemerisSelectionError::NoEligibleRecord {
                        sat,
                        selection_time
                    }),
                    "{fit:?}"
                );
            }
        }
    }

    #[test]
    fn window_too_long_to_represent_covers_every_time() {
        let eph = LnavEphemeris {
            fit: Some(LnavFitInterval::Hours(f64::MAX)),
            ..record(0, 1)
        };
        assert_eq!(selected_iodc(&[eph], at(100 * 604_800)), 1);
    }

    #[test]
    fn prefers_nearest_then_later_toe() {
        let records = [record(0, 3), record(7_200, 2)];
        assert_eq!(selected_iodc(&records, at(3_570)), 3);
        // Equidistant from both `toe`, including anywhere within that frame.
        assert_eq!(selected_iodc(&records, at(3_600)), 2);
        assert_eq!(selected_iodc(&records, at(3_629)), 2);
        assert_eq!(selected_iodc(&records, at(3_630)), 2);
    }

    #[test]
    fn evaluates_distance_at_the_frame_start() {
        // `toe` 3600 and 3630 are equidistant from 3615, inside the frame at 3600.
        let records = [record(3_600, 2), record(3_630, 1)];
        assert_eq!(selected_iodc(&records, at(3_629)), 2);
    }

    #[test]
    fn ranks_equal_toe_records_by_ttr() {
        let time = at(600);
        // Latest transmission by the selection time wins over later ones.
        let records = [
            sent(0, 4, Some(300)),
            sent(0, 1, Some(600)),
            sent(0, 3, Some(630)),
            sent(0, 5, None),
        ];
        assert_eq!(selected_iodc(&records, time), 1);
        // Otherwise the earliest known transmission wins.
        let records = [
            sent(0, 4, Some(900)),
            sent(0, 1, Some(630)),
            sent(0, 5, None),
        ];
        assert_eq!(selected_iodc(&records, time), 1);
        assert_eq!(
            selected_iodc(&[sent(0, 1, Some(900)), sent(0, 5, None)], time),
            1
        );
    }

    #[test]
    fn ttr_does_not_outrank_distance() {
        let records = [sent(0, 2, Some(-30)), sent(600, 1, Some(900))];
        assert_eq!(selected_iodc(&records, at(600)), 1);
    }

    #[test]
    fn breaks_remaining_ties_by_iodc() {
        for ttr in [None, Some(0), Some(900)] {
            let records = [sent(0, 1, ttr), sent(0, 258, ttr), sent(0, 2, ttr)];
            assert_eq!(selected_iodc(&records, at(600)), 258);
        }
    }

    #[test]
    fn does_not_fall_back_to_a_healthy_record() {
        let unhealthy = LnavEphemeris {
            svh: 1,
            ..record(7_200, 2)
        };
        assert_eq!(selected_iodc(&[record(0, 1), unhealthy], at(5_400)), 2);
    }

    #[test]
    fn distinguishes_missing_satellite_from_invalid_time() {
        let (data, _) = BroadcastNavigationData::from_lnav([record(0, 1)]).unwrap();
        assert_eq!(
            select_lnav_ephemeris(&data, QZSS, at(0)),
            Err(EphemerisSelectionError::NoRecord { sat: QZSS })
        );
        let pre_epoch = GpstTime::from_attoseconds_since_epoch(-1);
        assert_eq!(
            select_lnav_ephemeris(&data, GPS, pre_epoch),
            Err(EphemerisSelectionError::TimeOutOfRange { time: pre_epoch })
        );
    }
}
