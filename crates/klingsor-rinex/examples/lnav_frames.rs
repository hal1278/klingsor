//! Prints LNAV frames encoded from every GPS/QZSS LNAV record of a RINEX Navigation file.
//!
//! Each line is `sat,toe_week,toe_s,iodc,frame_week,frame_s` followed by the 50 transmitted words
//! in hexadecimal. `tools/lnav-roundtrip/run.sh` decodes the output with MRTKLIB.

use std::error::Error;

use klingsor_domain::{GpstDuration, GpstTime};
use klingsor_nav::lnav::{frame_start_lnav, LnavFrame};
use klingsor_rinex::nav;

/// Offsets from the frame containing `toe`: the edges of a 2 h fit interval and the frames
/// adjacent to `toe`, which cross the week boundary for the first and last `toe` of a week.
const FRAME_OFFSETS_S: [i64; 5] = [-3_600, -30, 0, 30, 3_600];

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("usage: lnav_frames <rinex-nav-file>")?;
    let (data, _) = nav::parse(&std::fs::read_to_string(path)?)?;

    for eph in data.lnav_ephemerides() {
        let toe_frame = frame_start_lnav(eph.toe).ok_or("toe has no GPS week")?;
        for offset in FRAME_OFFSETS_S {
            let frame = LnavFrame::encode(eph, toe_frame + GpstDuration::from_seconds(offset))?;
            print!(
                "{:?}{},{},{},{}",
                eph.sat.constellation,
                eph.sat.number,
                week_seconds(eph.toe)?,
                eph.iodc,
                week_seconds(frame.start())?
            );
            for word in frame.words().iter().flatten() {
                print!(",{word:08x}");
            }
            println!();
        }
    }
    Ok(())
}

fn week_seconds(time: GpstTime) -> Result<String, &'static str> {
    let (week, tow) = time.to_week_tow().ok_or("time has no GPS week")?;
    Ok(format!("{week},{}", tow.as_seconds_f64()))
}
