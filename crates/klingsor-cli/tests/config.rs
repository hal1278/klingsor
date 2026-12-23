//! Config validation and the three commands.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use klingsor_cli::{load_scenario, CliError};
use klingsor_engine::{NavigationMessageSpec, SignalBlockStateProviderSpec, TransportSpec};

const EXPLICIT: &str = r#"
start_time = "2026-01-01T00:00:00 GPST"
duration = "0.005s"
sample_rate = 4092000
earth_orientation = "rotation_only"
signals = [{ constellation = "gps", satellite = 1, code = "l1ca" }]

[block]
samples = 1023

[rf_channel]
lo_frequency_hz = 1575420000

[receiver]
frame = "ecef"
position_m = [0.0, 0.0, 0.0]
clock_bias_s = 0.0
clock_drift_s_per_s = 0.0

[state_provider]
kind = "explicit"

[[state_provider.explicit.states]]
constellation = "gps"
satellite = 1
code = "l1ca"
doppler_hz = 1000.0
code_phase_chips = 0.0
carrier_phase_cycles = 0.0
amplitude = 0.5

[output]
codec = "pocketsdr_int8x2"
packet_samples = 4092
transport = { kind = "file", path = "out.bin" }
"#;

/// The minimum shape of `config_binding.md`, with a fixture as its source.
const BROADCAST: &str = r#"
start_time = "2026-07-15T04:00:00 GPST"
duration = "90s"
sample_rate = 4092000
earth_orientation = "rotation_only"
signals = [{ constellation = "gps", satellite = 4, code = "l1ca" }]

[block]
samples = 1023

[rf_channel]
lo_frequency_hz = 1575420000

[receiver]
frame = "ecef"
position_m = [0.0, 0.0, 0.0]
clock_bias_s = 0.0
clock_drift_s_per_s = 0.0

[navigation]
rinex_nav = "scenario.nav"
messages = ["lnav"]

[state_provider]
kind = "broadcast_ephemeris"

[output]
codec = "pocketsdr_int8x2"
packet_samples = 4092
transport = { kind = "file", path = "out.iq" }

[effects]
awgn_sigma = 0.0
awgn_seed = 12345
"#;

const RINEX_304: &str = include_str!("../../klingsor-rinex/tests/fixtures/rinex_nav_304.rnx");

/// A directory holding `config.toml` and `scenario.nav`.
struct TestDir(PathBuf);

impl TestDir {
    fn new(config: &str) -> Self {
        Self::with_nav(config, RINEX_304)
    }

    fn with_nav(config: &str, nav: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "klingsor-cli-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("config.toml"), config).unwrap();
        fs::write(path.join("scenario.nav"), nav).unwrap();
        Self(path)
    }

    fn config(&self) -> PathBuf {
        self.0.join("config.toml")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn edited(config: &str, from: &str, to: &str) -> String {
    assert_eq!(config.matches(from).count(), 1, "ambiguous edit: {from}");
    config.replace(from, to)
}

/// Loads an edited config and checks that the error names `expected`.
#[track_caller]
fn rejected(config: &str, from: &str, to: &str, expected: &str) {
    rejected_text(&edited(config, from, to), RINEX_304, expected);
}

#[track_caller]
fn rejected_text(config: &str, nav: &str, expected: &str) {
    let dir = TestDir::with_nav(config, nav);
    let message = match load_scenario(&dir.config()) {
        Ok(_) => panic!("config was accepted"),
        Err(error) => error.to_string(),
    };
    assert!(message.contains(expected), "`{expected}` not in: {message}");
}

#[test]
fn minimum_explicit_config_is_normalized() {
    let dir = TestDir::new(EXPLICIT);
    let loaded = load_scenario(&dir.config()).unwrap();

    assert_eq!(loaded.scenario.run_block_count(), 20);
    assert_eq!(
        loaded.scenario.navigation_message(),
        &NavigationMessageSpec::None
    );
    assert_eq!(
        loaded.scenario.output().transport,
        TransportSpec::File {
            path: dir.0.join("out.bin")
        }
    );
}

#[test]
fn minimum_broadcast_config_shares_one_navigation_data() {
    let dir = TestDir::new(BROADCAST);
    let loaded = load_scenario(&dir.config()).unwrap();

    let SignalBlockStateProviderSpec::BroadcastEphemeris(provider) =
        loaded.scenario.state_provider()
    else {
        panic!("wrong provider");
    };
    let NavigationMessageSpec::Broadcast(message) = loaded.scenario.navigation_message() else {
        panic!("wrong navigation message");
    };
    assert!(Arc::ptr_eq(&provider.navigation_data, message));
    // 90 s * 4.092 MHz / 1023.
    assert_eq!(loaded.scenario.run_block_count(), 360_000);
}

#[test]
fn signal_ids_follow_the_configured_order() {
    let config = edited(
        BROADCAST,
        r#"signals = [{ constellation = "gps", satellite = 4, code = "l1ca" }]"#,
        r#"signals = [{ constellation = "qzss", satellite = 199, code = "l1ca" }, { constellation = "gps", satellite = 4, code = "l1ca" }]"#,
    );
    let dir = TestDir::new(&config);
    let loaded = load_scenario(&dir.config()).unwrap();

    let order: Vec<_> = loaded
        .scenario
        .signals()
        .iter()
        .map(|signal| (signal.id.get(), signal.spec.satellite.number))
        .collect();
    assert_eq!(order, [(1, 199), (2, 4)]);
}

#[test]
fn examples_are_valid() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["explicit.toml", "broadcast.toml"] {
        load_scenario(&examples.join(name)).unwrap();
    }
}

#[test]
fn unreadable_config_is_rejected() {
    assert!(matches!(
        load_scenario(Path::new("no/such/config.toml")),
        Err(CliError::ReadConfig { .. })
    ));
}

macro_rules! rejections {
    ($config:ident: $($name:ident: $from:expr => $to:expr, $expected:expr;)*) => {
        $(
            #[test]
            fn $name() {
                rejected($config, $from, $to, $expected);
            }
        )*
    };
}

mod explicit_config {
    use super::*;

    rejections! { EXPLICIT:
        omitted_start_time: "start_time = \"2026-01-01T00:00:00 GPST\"" => "", "start_time";
        start_time_without_gpst: "00:00 GPST" => "00:00", "start_time";
        omitted_duration: "duration = \"0.005s\"" => "", "duration";
        duration_without_unit: "0.005s" => "0.005", "duration";
        zero_duration: "0.005s" => "0s", "duration";
        duration_between_samples: "0.005s" => "0.0050000001s", "not representable as an integer sample count";
        omitted_sample_rate: "sample_rate = 4092000" => "", "sample_rate";
        zero_sample_rate: "sample_rate = 4092000" => "sample_rate = 0", "sample_rate";
        negative_sample_rate: "sample_rate = 4092000" => "sample_rate = -1", "sample_rate";
        fractional_sample_rate: "sample_rate = 4092000" => "sample_rate = 4092000.5", "sample_rate";
        omitted_block_samples: "samples = 1023" => "", "samples";
        zero_block_samples: "samples = 1023" => "samples = 0", "block.samples";
        omitted_lo_frequency: "lo_frequency_hz = 1575420000" => "", "lo_frequency_hz";
        zero_lo_frequency: "1575420000" => "0", "rf_channel.lo_frequency_hz";
        non_finite_lo_frequency: "1575420000" => "nan", "rf_channel.lo_frequency_hz";
        // IF = 1575.42 MHz - LO = +2.046 MHz, exactly half the sample rate.
        if_at_nyquist: "1575420000" => "1573374000", "outside the Nyquist range";
        omitted_earth_orientation: "earth_orientation = \"rotation_only\"" => "", "earth_orientation";
        unknown_earth_orientation: "rotation_only" => "full", "earth_orientation";
        omitted_receiver_frame: "frame = \"ecef\"" => "", "frame";
        unsupported_receiver_frame: "\"ecef\"" => "\"enu\"", "frame";
        short_receiver_position: "[0.0, 0.0, 0.0]" => "[0.0, 0.0]", "position_m";
        long_receiver_position: "[0.0, 0.0, 0.0]" => "[0.0, 0.0, 0.0, 0.0]", "position_m";
        non_finite_receiver_position: "[0.0, 0.0, 0.0]" => "[inf, 0.0, 0.0]", "receiver.position_m";
        receiver_clock_bias: "clock_bias_s = 0.0" => "clock_bias_s = 1e-3", "receiver.clock_bias_s";
        receiver_clock_drift: "per_s = 0.0" => "per_s = 1e-9", "receiver.clock_drift_s_per_s";
        no_signals: "signals = [{ constellation = \"gps\", satellite = 1, code = \"l1ca\" }]" => "signals = []", "signals: at least one";
        unsupported_constellation: "[{ constellation = \"gps\"" => "[{ constellation = \"galileo\"", "galileo";
        unsupported_code: "code = \"l1ca\" }]" => "code = \"l5\" }]", "l5";
        gps_prn_zero: "satellite = 1, code" => "satellite = 0, code", "signals[0].satellite";
        gps_prn_above_range: "satellite = 1, code" => "satellite = 33, code", "signals[0].satellite";
        duplicate_signal: "code = \"l1ca\" }]" => "code = \"l1ca\" }, { constellation = \"gps\", satellite = 1, code = \"l1ca\" }]", "signals[1]: duplicates signals[0]";
        unknown_root_field: "[block]" => "extra = 1\n[block]", "extra";
        unknown_block_field: "samples = 1023" => "samples = 1023\nextra = 1", "extra";
        unknown_provider_field: "kind = \"explicit\"" => "kind = \"explicit\"\nextra = 1", "extra";
        unknown_transport_field: "path = \"out.bin\"" => "path = \"out.bin\", extra = 1", "extra";
        unknown_provider_kind: "kind = \"explicit\"" => "kind = \"scripted\"", "scripted";
        navigation_with_explicit: "[state_provider]" => "[navigation]\nrinex_nav = \"scenario.nav\"\nmessages = [\"lnav\"]\n[state_provider]", "navigation: not allowed";
        state_for_unknown_signal: "satellite = 1\n" => "satellite = 2\n", "states[0]: does not match";
        state_with_invalid_prn: "satellite = 1\n" => "satellite = 99\n", "states[0].satellite";
        omitted_state_field: "amplitude = 0.5" => "", "amplitude";
        non_finite_doppler: "doppler_hz = 1000.0" => "doppler_hz = nan", "states[0].doppler_hz";
        non_finite_code_phase: "code_phase_chips = 0.0" => "code_phase_chips = inf", "states[0].code_phase_chips";
        non_finite_carrier_phase: "carrier_phase_cycles = 0.0" => "carrier_phase_cycles = -inf", "states[0].carrier_phase_cycles";
        non_finite_amplitude: "amplitude = 0.5" => "amplitude = 1e300", "states[0].amplitude";
        compatibility_codec_alias: "pocketsdr_int8x2" => "pocketsdr_iq8", "pocketsdr_iq8";
        zero_packet_samples: "packet_samples = 4092" => "packet_samples = 0", "output.packet_samples";
        packet_samples_between_blocks: "packet_samples = 4092" => "packet_samples = 1024", "output.packet_samples";
        unknown_transport_kind: "kind = \"file\"" => "kind = \"udp\"", "udp";
        file_transport_without_path: ", path = \"out.bin\"" => "", "path";
        empty_output_path: "\"out.bin\"" => "\"\"", "output.transport.path";
        tcp_without_bind: "kind = \"file\", path = \"out.bin\"" => "kind = \"tcp\"", "bind";
        tcp_bind_not_an_address: "kind = \"file\", path = \"out.bin\"" => "kind = \"tcp\", bind = \"localhost\"", "output.transport.bind";
    }

    #[test]
    fn missing_initial_state() {
        let start = EXPLICIT.find("[[state_provider").unwrap();
        let end = EXPLICIT.find("[output]").unwrap();
        let config = format!(
            "{}[state_provider.explicit]\nstates = []\n{}",
            &EXPLICIT[..start],
            &EXPLICIT[end..]
        );
        rejected_text(&config, RINEX_304, "no initial state for signals[0]");
    }

    #[test]
    fn duplicate_initial_state() {
        let start = EXPLICIT.find("[[state_provider").unwrap();
        let end = EXPLICIT.find("[output]").unwrap();
        let config = edited(
            EXPLICIT,
            "[output]",
            &format!("{}[output]", &EXPLICIT[start..end]),
        );
        rejected_text(&config, RINEX_304, "states[1]: second initial state");
    }

    #[test]
    fn duration_between_blocks() {
        // 0.005 s is 20 460 samples, 20.46 blocks of 1000. Every whole sample
        // count of a 1023-sample grid at this rate fills whole blocks.
        let config = edited(EXPLICIT, "samples = 1023", "samples = 1000")
            .replace("packet_samples = 4092", "packet_samples = 4000");
        rejected_text(
            &config,
            RINEX_304,
            "duration: run duration sample count must be a multiple of block samples",
        );
    }

    #[test]
    fn unallocatable_block_is_rejected() {
        // 2^61 samples in one block of one second.
        let huge = "2305843009213693952";
        let config = edited(EXPLICIT, "0.005s", "1s")
            .replace("4092000", huge)
            .replace("samples = 1023", &format!("samples = {huge}"))
            .replace(
                "packet_samples = 4092\n",
                &format!("packet_samples = {huge}\n"),
            );
        rejected_text(
            &config,
            RINEX_304,
            "block.samples: block buffer is too large",
        );
    }

    #[test]
    fn tcp_transport_is_a_valid_config() {
        let config = edited(
            EXPLICIT,
            "kind = \"file\", path = \"out.bin\"",
            "kind = \"tcp\", bind = \"127.0.0.1:5000\"",
        );
        let dir = TestDir::new(&config);
        load_scenario(&dir.config()).unwrap();
    }
}

mod broadcast_config {
    use super::*;

    rejections! { BROADCAST:
        // RINEX satellite numbers are not PRN numbers.
        qzss_rinex_number_low: "\"gps\", satellite = 4" => "\"qzss\", satellite = 1", "signals[0].satellite";
        qzss_rinex_number_high: "\"gps\", satellite = 4" => "\"qzss\", satellite = 10", "signals[0].satellite";
        qzss_prn_above_range: "\"gps\", satellite = 4" => "\"qzss\", satellite = 203", "signals[0].satellite";
        omitted_navigation: "[navigation]\nrinex_nav = \"scenario.nav\"\nmessages = [\"lnav\"]" => "", "navigation: required";
        omitted_rinex_nav: "rinex_nav = \"scenario.nav\"" => "", "rinex_nav";
        missing_rinex_file: "scenario.nav" => "absent.nav", "navigation.rinex_nav";
        omitted_messages: "messages = [\"lnav\"]" => "", "messages";
        empty_messages: "[\"lnav\"]" => "[]", "navigation.messages";
        unsupported_message: "[\"lnav\"]" => "[\"cnav\"]", "navigation.messages";
        explicit_table_with_broadcast: "kind = \"broadcast_ephemeris\"" => "kind = \"broadcast_ephemeris\"\nexplicit = { states = [] }", "explicit";
        satellite_without_record: "satellite = 4" => "satellite = 32", "no LNAV record for Gps PRN 32";
        negative_awgn_sigma: "awgn_sigma = 0.0" => "awgn_sigma = -1.0", "effects.awgn_sigma";
        non_finite_awgn_sigma: "awgn_sigma = 0.0" => "awgn_sigma = nan", "effects.awgn_sigma";
        enabled_awgn: "awgn_sigma = 0.0" => "awgn_sigma = 0.1", "AWGN is not implemented";
        unknown_effects_field: "awgn_seed = 12345" => "seed = 12345", "seed";
    }

    #[test]
    fn unsupported_rinex_version() {
        let nav = RINEX_304.replacen("3.04", "2.11", 1);
        rejected_text(BROADCAST, &nav, "unsupported RINEX navigation version 2.11");
    }

    #[test]
    fn non_finite_navigation_value() {
        let nav = RINEX_304.replacen("6.236229091883E-05", "               inf", 1);
        rejected_text(BROADCAST, &nav, "navigation.rinex_nav");
    }
}

#[cfg(unix)]
#[test]
fn outputs_that_would_destroy_an_input_are_rejected() {
    // (output path, link to create as (link, target, symbolic))
    let cases = [
        ("config.toml", None),
        ("./config.toml", None),
        ("scenario.nav", None),
        ("out.iq", Some(("out.iq", "scenario.nav", true))),
        ("out.iq", Some(("out.iq", "config.toml", false))),
        ("out.iq", Some(("out.iq.tag", "scenario.nav", true))),
        ("out.iq", Some(("out.iq.tag", "config.toml", false))),
    ];
    for (output_path, link) in cases {
        let config = edited(BROADCAST, "\"out.iq\"", &format!("\"{output_path}\""));
        let dir = TestDir::new(&config);
        if let Some((link, target, symbolic)) = link {
            let (link, target) = (dir.0.join(link), dir.0.join(target));
            if symbolic {
                std::os::unix::fs::symlink(target, link).unwrap();
            } else {
                fs::hard_link(target, link).unwrap();
            }
        }

        let output = klingsor("run", &dir.config());

        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.starts_with("error: output.transport.path: "),
            "{output_path} {link:?}: {stderr}"
        );
        assert_eq!(fs::read_to_string(dir.config()).unwrap(), config);
        assert_eq!(
            fs::read_to_string(dir.0.join("scenario.nav")).unwrap(),
            RINEX_304
        );
    }
}

#[test]
fn sidecar_named_like_an_input_is_rejected() {
    let config = edited(BROADCAST, "\"scenario.nav\"", "\"out.iq.tag\"");
    let dir = TestDir::new(&config);
    fs::write(dir.0.join("out.iq.tag"), RINEX_304).unwrap();

    let output = klingsor("run", &dir.config());

    assert!(String::from_utf8_lossy(&output.stderr).contains("overwrite `navigation.rinex_nav`"));
    assert_eq!(
        fs::read_to_string(dir.0.join("out.iq.tag")).unwrap(),
        RINEX_304
    );
}

fn klingsor(command: &str, config: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_klingsor"))
        .arg(command)
        .arg(config)
        .output()
        .unwrap()
}

#[test]
fn validate_reports_success_and_failure() {
    let dir = TestDir::new(EXPLICIT);
    let output = klingsor("validate", &dir.config());
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).ends_with("config.toml: valid\n"));
    assert!(!dir.0.join("out.bin").exists());

    let dir = TestDir::new(&edited(
        EXPLICIT,
        "packet_samples = 4092",
        "packet_samples = 1",
    ));
    let output = klingsor("validate", &dir.config());
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("error: output.packet_samples: "));
}

#[test]
fn describe_lists_the_normalized_scenario() {
    let dir = TestDir::new(EXPLICIT);
    let output = klingsor("describe", &dir.config());

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!(
            "start_time: 2026-01-01T00:00:00 GPST\n\
             duration: 0.005s\n\
             sample_rate_hz: 4092000\n\
             block_samples: 1023\n\
             block_count: 20\n\
             lo_frequency_hz: 1575420000\n\
             earth_orientation: rotation_only\n\
             signals:\n  \
             id=1 Gps PRN 1 L1CA if_hz=0\n\
             state_provider: explicit\n  \
             id=1 doppler_hz=1000 code_phase_chips=0 carrier_phase_cycles=0 amplitude=0.5\n\
             navigation_message: none\n\
             output_codec: pocketsdr_int8x2\n\
             packet_samples: 4092\n\
             transport: file {}\n",
            dir.0.join("out.bin").display()
        )
    );
}

#[test]
fn describe_prints_navigation_warnings_to_stderr() {
    // A second copy of the G04 record that differs below LNAV quantization.
    let record = RINEX_304
        .lines()
        .skip_while(|line| !line.starts_with("G04"))
        .take(8)
        .collect::<Vec<_>>()
        .join("\n");
    let duplicate = record.replacen("6.236229091883E-05", "6.236229091884E-05", 1);
    let nav = format!("{RINEX_304}{duplicate}\n");
    let dir = TestDir::with_nav(BROADCAST, &nav);

    let output = klingsor("describe", &dir.config());

    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("warning: line "));
    assert!(String::from_utf8_lossy(&output.stdout).contains("state_provider: broadcast_ephemeris"));
}

#[test]
fn run_writes_the_output_of_an_explicit_scenario() {
    let dir = TestDir::new(EXPLICIT);
    let output = klingsor("run", &dir.config());

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "blocks: 20\nsaturated_components: 0\n"
    );
    // 20 blocks * 1023 samples * 2 bytes.
    assert_eq!(fs::read(dir.0.join("out.bin")).unwrap().len(), 40_920);
    assert!(dir.0.join("out.bin.tag").exists());
}

#[test]
#[ignore = "the broadcast-ephemeris provider of klingsor-engine is not implemented yet"]
fn run_writes_the_output_of_a_broadcast_scenario() {
    let dir = TestDir::new(&edited(BROADCAST, "90s", "0.005s"));
    let output = klingsor("run", &dir.config());

    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read(dir.0.join("out.iq")).unwrap().len(), 40_920);
}
