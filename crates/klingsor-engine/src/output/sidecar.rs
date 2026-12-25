use std::path::{Path, PathBuf};

use klingsor_domain::{BlockSpec, GpstTime, RfChannelSpec, ATTOSECONDS_PER_SECOND};

use crate::runtime::EngineError;

use super::OutputCodecSpec;

/// Returns the PocketSDR sidecar path `<path>.tag`.
#[must_use]
pub fn tag_path(path: &Path) -> PathBuf {
    path.with_added_extension("tag")
}

/// Formats the PocketSDR `.tag` text for one output file.
///
/// Keys follow PocketSDR `sdr_tag_write()`. Frequencies use the shortest decimal
/// that round-trips the MHz value instead of its `%.9g`. `TIME` is truncated to
/// milliseconds. The trailing `#` line is ignored by the PocketSDR reader, which
/// only matches keys at the line start.
pub(crate) fn tag_text(
    codec: OutputCodecSpec,
    start_time: GpstTime,
    block_spec: BlockSpec,
    rf_channel: RfChannelSpec,
) -> Result<String, EngineError> {
    let (format, channel_count, iq, bits) = match codec {
        OutputCodecSpec::PocketSdrInt8x2 => ("INT8X2", 1, 2, 8),
    };
    let sample_rate_mhz = block_spec.sample_rate_hz().get() as f64 / 1e6;
    let lo_frequency_mhz = rf_channel.lo_frequency_hz() / 1e6;
    let version = env!("CARGO_PKG_VERSION");

    let time = start_time
        .to_calendar_time()
        .filter(|time| (0..=9999).contains(&time.year))
        .ok_or(EngineError::StartTimeOutOfCalendarRange)?;
    let time = format!(
        "{:04}/{:02}/{:02} {:02}:{:02}:{:02}.{:03}",
        time.year,
        time.month,
        time.day,
        time.hour,
        time.minute,
        time.second,
        i128::from(time.attosecond) * 1_000 / ATTOSECONDS_PER_SECOND
    );

    Ok(format!(
        "PROG = klingsor\n\
         TIME = {time}\n\
         FMT  = {format}\n\
         NCH  = {channel_count}\n\
         F_S  = {sample_rate_mhz}\n\
         F_LO = {lo_frequency_mhz}\n\
         IQ   = {iq}\n\
         BITS = {bits}\n\
         # generator: klingsor {version}\n"
    ))
}

#[cfg(test)]
mod tests {
    use klingsor_domain::{GpstDuration, SampleRateHz};

    use super::*;

    /// 1 ns before the end of 2023-06-15 GPST.
    fn start_time() -> GpstTime {
        let next_day = GpstTime::from_calendar(2023, 6, 16, 0, 0, 0).unwrap();
        next_day - GpstDuration::from_nanoseconds(1)
    }

    fn tag(sample_rate_hz: u64, lo_frequency_hz: f64) -> String {
        tag_text(
            OutputCodecSpec::PocketSdrInt8x2,
            start_time(),
            BlockSpec::new(SampleRateHz::new(sample_rate_hz).unwrap(), 1).unwrap(),
            RfChannelSpec::new(lo_frequency_hz).unwrap(),
        )
        .unwrap()
    }

    fn read_mhz(tag: &str, key: &str) -> f64 {
        let line = tag.lines().find(|line| line.starts_with(key)).unwrap();
        line.split_once('=').unwrap().1.trim().parse().unwrap()
    }

    #[test]
    fn tag_path_appends_the_extension_to_the_full_file_name() {
        assert_eq!(tag_path(Path::new("dir/a.bin")), Path::new("dir/a.bin.tag"));
        assert_eq!(tag_path(Path::new("a")), Path::new("a.tag"));
    }

    #[test]
    fn tag_text_matches_fixture() {
        assert_eq!(
            tag(4_092_000, 1_575_420_000.0),
            format!(
                "PROG = klingsor\nTIME = 2023/06/15 23:59:59.999\nFMT  = INT8X2\nNCH  = 1\nF_S  = 4.092\nF_LO = 1575.42\n\
                 IQ   = 2\nBITS = 8\n# generator: klingsor {}\n",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    #[test]
    fn frequencies_round_trip_beyond_nine_significant_digits() {
        // `%.9g` would write 1234.56789 and 1575.42012.
        let tag = tag(1_234_567_891, 1_575_420_123.456);
        assert_eq!(read_mhz(&tag, "F_S"), 1_234_567_891.0 / 1e6);
        assert_eq!(read_mhz(&tag, "F_LO"), 1_575_420_123.456 / 1e6);
    }

    #[test]
    fn start_times_outside_four_digit_years_are_rejected() {
        let block_spec = BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), 1).unwrap();
        let rf_channel = RfChannelSpec::new(1_575_420_000.0).unwrap();
        let format_time = |time| {
            tag_text(
                OutputCodecSpec::PocketSdrInt8x2,
                time,
                block_spec,
                rf_channel,
            )
        };

        for time in [
            GpstTime::from_calendar(-1, 12, 31, 23, 59, 59).unwrap(),
            GpstTime::from_calendar(10_000, 1, 1, 0, 0, 0).unwrap(),
            GpstTime::from_attoseconds_since_epoch(i128::MAX),
        ] {
            assert_eq!(
                format_time(time),
                Err(EngineError::StartTimeOutOfCalendarRange)
            );
        }

        assert!(
            format_time(GpstTime::from_calendar(0, 1, 1, 0, 0, 0).unwrap())
                .unwrap()
                .contains("TIME = 0000/01/01 00:00:00.000\n")
        );
        assert!(
            format_time(GpstTime::from_calendar(9_999, 12, 31, 23, 59, 59).unwrap())
                .unwrap()
                .contains("TIME = 9999/12/31 23:59:59.000\n")
        );
    }
}
