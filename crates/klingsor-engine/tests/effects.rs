use std::fs;
use std::path::PathBuf;

use klingsor_domain::{
    BlockSpec, Constellation, GpstDuration, GpstTime, RfChannelSpec, SampleRateHz, SatelliteId,
    SignalBlockState, SignalCode, SignalSpec,
};
use klingsor_engine::{
    run_scenario, AwgnSpec, EffectsSpec, ExplicitInitialStateEntry, ExplicitProviderSpec,
    NavigationMessageSpec, OutputCodecSpec, OutputSpec, PacketizationSpec, RunSummary,
    RuntimeScenario, RuntimeSignalEntry, RuntimeSignalId, SignalBlockStateProviderSpec,
    TransportSpec,
};
use klingsor_nav::EarthOrientationSpec;

/// Runs 4 ms at 4.096 Msps with one signal and returns the file contents.
fn run(
    name: &str,
    block_samples: usize,
    packet_samples: usize,
    amplitude: f32,
    effects: Option<EffectsSpec>,
) -> (Vec<u8>, RunSummary) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("effects-{name}.iq"));
    let block_spec = BlockSpec::new(SampleRateHz::new(4_096_000).unwrap(), block_samples).unwrap();
    let id = RuntimeSignalId::new(1);
    let state = SignalBlockState {
        doppler_hz: 0.0,
        code_phase_chips: 0.0,
        carrier_phase_cycles: 0.0,
        amplitude,
    };
    let mut scenario = RuntimeScenario::new(
        GpstTime::from_nanoseconds_since_epoch(0),
        GpstDuration::from_milliseconds(4),
        block_spec,
        RfChannelSpec::new(1_575_420_000.0).unwrap(),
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
            PacketizationSpec::new(block_spec, packet_samples).unwrap(),
            TransportSpec::File { path: path.clone() },
        ),
    )
    .unwrap();
    if let Some(effects) = effects {
        scenario = scenario.with_effects(effects);
    }

    let summary = run_scenario(&scenario).unwrap();
    (fs::read(path).unwrap(), summary)
}

fn awgn(sigma: f32) -> EffectsSpec {
    EffectsSpec::new(1.0, Some(AwgnSpec { sigma, seed: 42 })).unwrap()
}

/// A zero-amplitude signal isolates the noise, because the explicit provider restarts
/// signal phases at every block.
#[test]
fn noise_output_is_invariant_to_block_and_packet_size() {
    let (reference, reference_summary) = run("reference", 4096, 4096, 0.0, Some(awgn(0.5)));
    assert_eq!(reference.len(), 2 * 16_384);
    // P(|n| > 1) = 4.55 % at sigma 0.5, so about 1491 of 32768 components saturate.
    assert!((1300..1700).contains(&reference_summary.saturated_component_count));

    for (name, block_samples, packet_samples) in [
        ("short-block", 512, 512),
        ("long-block", 8192, 16_384),
        ("long-packet", 1024, 8192),
    ] {
        let (bytes, summary) = run(name, block_samples, packet_samples, 0.0, Some(awgn(0.5)));
        assert_eq!(bytes, reference, "{name}");
        assert_eq!(
            summary.saturated_component_count, reference_summary.saturated_component_count,
            "{name}"
        );
    }
}

#[test]
fn scenario_without_effects_is_unchanged_and_noise_changes_it() {
    let (plain, _) = run("plain", 4096, 4096, 0.5, None);
    let (default, _) = run("default", 4096, 4096, 0.5, Some(EffectsSpec::default()));
    let (noisy, _) = run("noisy", 4096, 4096, 0.5, Some(awgn(0.1)));

    assert_eq!(default, plain);
    assert_ne!(noisy, plain);
}
