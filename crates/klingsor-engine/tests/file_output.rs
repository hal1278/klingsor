//! End-to-end file output of a no-AWGN single-channel scenario.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use klingsor_domain::{
    BlockSpec, Constellation, GpstDuration, GpstTime, RfChannelSpec, SampleRateHz, SatelliteId,
    SignalBlockState, SignalCode, SignalSpec,
};
use klingsor_engine::{
    run_scenario, BlockLoopState, EngineError, ExplicitInitialStateEntry, ExplicitProviderSpec,
    NavigationMessageSpec, OutputCodecSpec, OutputSpec, PacketizationSpec, RunSummary,
    RuntimeScenario, RuntimeSignalEntry, RuntimeSignalId, SignalBlockStateProviderSpec,
    TransportSpec,
};
use klingsor_nav::EarthOrientationSpec;
use num_complex::Complex32;

const BLOCK_COUNT: u64 = 5;

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("klingsor-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scenario(transport: TransportSpec, packet_blocks: usize, amplitude: f32) -> RuntimeScenario {
    scenario_at(
        GpstTime::from_calendar(2026, 1, 1, 0, 0, 0).unwrap(),
        transport,
        packet_blocks,
        amplitude,
    )
}

fn scenario_at(
    start_time: GpstTime,
    transport: TransportSpec,
    packet_blocks: usize,
    amplitude: f32,
) -> RuntimeScenario {
    let block_spec = BlockSpec::new(SampleRateHz::new(4_092_000).unwrap(), 4_092).unwrap();
    let id = RuntimeSignalId::new(1);
    let state = SignalBlockState {
        doppler_hz: 3_000.0,
        code_phase_chips: 100.25,
        carrier_phase_cycles: 0.125,
        amplitude,
    };

    RuntimeScenario::new(
        start_time,
        GpstDuration::from_milliseconds(BLOCK_COUNT as i64),
        block_spec,
        RfChannelSpec::new(1_575_410_000.0).unwrap(),
        EarthOrientationSpec::RotationOnly,
        vec![RuntimeSignalEntry::new(
            id,
            SignalSpec::new(SatelliteId::new(Constellation::Gps, 1), SignalCode::L1CA),
        )],
        SignalBlockStateProviderSpec::Explicit(ExplicitProviderSpec::new(vec![
            ExplicitInitialStateEntry::new(id, state),
        ])),
        NavigationMessageSpec::None,
        OutputSpec::new(
            OutputCodecSpec::PocketSdrInt8x2,
            PacketizationSpec::new(block_spec, packet_blocks * block_spec.block_samples()).unwrap(),
            transport,
        ),
    )
    .unwrap()
}

fn file(path: &Path) -> TransportSpec {
    TransportSpec::File {
        path: path.to_path_buf(),
    }
}

#[test]
fn run_writes_every_block_and_the_sidecar() {
    let dir = TestDir::new("run");
    let path = dir.0.join("out.bin");
    let scenario = scenario(file(&path), 2, 0.5);

    assert_eq!(
        run_scenario(&scenario),
        Ok(RunSummary {
            block_count: BLOCK_COUNT,
            saturated_component_count: 0,
            warnings: Vec::new(),
        })
    );

    let bytes = fs::read(&path).unwrap();
    let mut block_loop = BlockLoopState::from_runtime_scenario(&scenario).unwrap();
    let mut block = vec![Complex32::new(0.0, 0.0); 4_092];
    let (pairs, remainder) = bytes.as_chunks::<2>();
    assert!(remainder.is_empty());
    let mut decoded = pairs.iter();
    for block_index in 0..BLOCK_COUNT {
        block_loop
            .synthesize_composite_block(block_index, &mut block)
            .unwrap();
        for sample in &block {
            // PocketSDR reads each byte pair as I - jQ.
            let pair = decoded.next().unwrap();
            let read = Complex32::new(
                f32::from(pair[0].cast_signed()),
                -f32::from(pair[1].cast_signed()),
            ) / 127.0;
            assert!((read - sample).re.abs() <= 0.501 / 127.0);
            assert!((read - sample).im.abs() <= 0.501 / 127.0);
        }
    }
    assert!(decoded.next().is_none());

    let tag = fs::read_to_string(dir.0.join("out.bin.tag")).unwrap();
    assert!(tag.contains("TIME = 2026/01/01 00:00:00.000\n"));
    assert!(tag.contains("F_S  = 4.092\nF_LO = 1575.41\n"));
}

#[test]
fn run_reports_saturation() {
    let dir = TestDir::new("saturation");
    let summary = run_scenario(&scenario(file(&dir.0.join("out.bin")), 1, 2.0)).unwrap();

    assert!(summary.saturated_component_count > 0);
}

#[test]
fn unavailable_outputs_are_errors() {
    let dir = TestDir::new("errors");

    let missing = dir.0.join("missing/out.bin");
    assert_eq!(
        run_scenario(&scenario(file(&missing), 1, 0.5)),
        Err(EngineError::OutputTransportOpen {
            path: missing,
            kind: ErrorKind::NotFound,
        })
    );

    let blocked = dir.0.join("blocked.bin");
    let blocked_tag = dir.0.join("blocked.bin.tag");
    fs::create_dir(&blocked_tag).unwrap();
    assert!(matches!(
        run_scenario(&scenario(file(&blocked), 1, 0.5)),
        Err(EngineError::OutputSidecarWrite { path, .. }) if path == blocked_tag
    ));

    let tcp = TransportSpec::Tcp {
        bind: "127.0.0.1:0".parse().unwrap(),
    };
    assert_eq!(
        run_scenario(&scenario(tcp, 1, 0.5)),
        Err(EngineError::TcpOutputNotImplemented)
    );

    let out_of_range = dir.0.join("out_of_range.bin");
    let invalid_time = scenario_at(
        GpstTime::from_attoseconds_since_epoch(i128::MAX),
        file(&out_of_range),
        1,
        0.5,
    );
    assert_eq!(
        run_scenario(&invalid_time),
        Err(EngineError::StartTimeOutOfCalendarRange)
    );
    assert!(!out_of_range.exists());
    assert!(!dir.0.join("out_of_range.bin.tag").exists());

    let non_finite = dir.0.join("non_finite.bin");
    let non_finite_tag = dir.0.join("non_finite.bin.tag");
    assert!(matches!(
        run_scenario(&scenario(file(&non_finite), 1, f32::NAN)),
        Err(EngineError::NonFiniteOutputSample { .. })
    ));
    assert!(!non_finite_tag.exists());

    // A failed rerun must not leave stale metadata from an earlier run.
    let rerun = dir.0.join("rerun.bin");
    let rerun_tag = dir.0.join("rerun.bin.tag");
    run_scenario(&scenario(file(&rerun), 1, 0.5)).unwrap();
    assert!(rerun_tag.exists());
    assert!(matches!(
        run_scenario(&scenario(file(&rerun), 1, f32::NAN)),
        Err(EngineError::NonFiniteOutputSample { .. })
    ));
    assert!(!rerun_tag.exists());
}
