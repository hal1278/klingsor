//! LNAV modulation from navigation data through the public API.

use std::sync::Arc;

use klingsor_domain::{
    BlockEpoch, BlockSpec, Constellation, GpstDuration, GpstTime, RfChannelSpec, SampleRateHz,
    SatelliteId, SignalBlockState, SignalCode, SignalSpec, ATTOSECONDS_PER_SECOND,
};
use klingsor_nav::lnav::LnavFrame;
use klingsor_nav::{BroadcastNavigationData, EphemerisSelectionError, LnavEphemeris};
use klingsor_waveform::{
    CodeSynthesisInput, CodeSynthesisInputError, CodeSynthesisInputProvider, L1CaSynthesisInput,
    WaveformSynthesizer,
};
use num_complex::Complex32;

const L1_HZ: f64 = 1_575_420_000.0;
const GPS: SatelliteId = SatelliteId::new(Constellation::Gps, 5);
const ATTOSECOND: GpstDuration = GpstDuration::from_attoseconds(1);
const MILLISECOND_AS: i128 = ATTOSECONDS_PER_SECOND / 1_000;

fn at(milliseconds: i64) -> GpstTime {
    GpstTime::from_week_seconds(2427, 0.0).unwrap() + GpstDuration::from_milliseconds(milliseconds)
}

/// Record with `toe` at `toe_s` into week 2427, valid within 2 h of it.
fn record(toe_s: i64, iodc: u16) -> LnavEphemeris {
    LnavEphemeris {
        sat: GPS,
        iode: (iodc & 0xFF) as u8,
        iodc,
        sva: 0,
        svh: 0,
        code: 1,
        flag: Some(false),
        toe: at(toe_s * 1_000),
        toc: at(toe_s * 1_000),
        ttr: None,
        a: 26_560_000.0,
        e: 0.01,
        i0: 0.96,
        omg0: 1.5,
        omg: -1.25,
        m0: -0.125,
        deln: 4e-9,
        omgd: -8e-9,
        idot: -1e-10,
        crc: 200.0,
        crs: -50.0,
        cuc: -2e-6,
        cus: 3e-6,
        cic: 1e-7,
        cis: 2e-7,
        fit: None,
        f0: 1e-4,
        f1: 2e-12,
        f2: 0.0,
        tgd: Some(-4e-9),
    }
}

fn navigation(records: &[LnavEphemeris]) -> Arc<BroadcastNavigationData> {
    let (data, _) = BroadcastNavigationData::from_lnav(records.iter().copied()).unwrap();
    Arc::new(data)
}

fn block_spec(sample_rate_hz: u64, samples: usize) -> BlockSpec {
    BlockSpec::new(SampleRateHz::new(sample_rate_hz).unwrap(), samples).unwrap()
}

/// Provider for one satellite and blocks of `milliseconds` sampled at 1 kHz.
fn provider(records: &[LnavEphemeris], milliseconds: usize) -> CodeSynthesisInputProvider {
    CodeSynthesisInputProvider::new(
        &[SignalSpec::new(GPS, SignalCode::L1CA)],
        Some(navigation(records)),
        block_spec(1_000, milliseconds),
    )
    .unwrap()
}

fn state(doppler_hz: f64, code_phase_chips: f64) -> SignalBlockState {
    SignalBlockState {
        doppler_hz,
        code_phase_chips,
        carrier_phase_cycles: 0.0,
        amplitude: 1.0,
    }
}

/// Code phase of a transmission time.
fn code_phase(time: GpstTime) -> f64 {
    time.attoseconds_since_epoch().rem_euclid(MILLISECOND_AS) as f64 / MILLISECOND_AS as f64
        * 1023.0
}

fn epoch() -> BlockEpoch {
    BlockEpoch::for_block(block_spec(1_000, 1), 0).unwrap()
}

fn fill(
    provider: &mut CodeSynthesisInputProvider,
    state: SignalBlockState,
    tx_time: GpstTime,
) -> Result<(u8, Vec<f32>), CodeSynthesisInputError> {
    let mut out = [CodeSynthesisInput::default()];
    provider.fill_block_inputs(epoch(), &[state], &[Some(tx_time)], &mut out)?;
    match out {
        [CodeSynthesisInput::L1Ca(L1CaSynthesisInput::LnavBits {
            initial_code_epoch_in_bit,
            bit_signs,
        })] => Ok((initial_code_epoch_in_bit, bit_signs)),
        other => panic!("expected LNAV bits: {other:?}"),
    }
}

/// Signs of the bits of `frames`, one after the other.
fn frame_signs(frames: &[(&LnavEphemeris, i64)]) -> Vec<f32> {
    frames
        .iter()
        .flat_map(|&(eph, start_s)| {
            let frame = LnavFrame::encode(eph, at(start_s * 1_000)).unwrap();
            (0..1500).map(move |index| if frame.bit(index) { -1.0 } else { 1.0 })
        })
        .collect()
}

#[test]
fn preamble_follows_every_subframe_frame_and_week_boundary() {
    // TLM preamble 10001011.
    const PREAMBLE: [f32; 8] = [-1.0, 1.0, 1.0, 1.0, -1.0, 1.0, -1.0, -1.0];
    let records = [record(0, 1), record(604_800, 2)];

    for boundary_s in [6, 24, 30, 3_600, 604_800] {
        // 300 ms from the 13th code epoch of the fifth bit before the boundary.
        let time = at(boundary_s * 1_000 - 100 + 13);
        let (code_epoch, signs) =
            fill(&mut provider(&records, 300), state(0.0, 0.0), time).unwrap();

        assert_eq!(code_epoch, 13);
        assert_eq!(signs[5..13], PREAMBLE, "boundary {boundary_s} s");
        // The last sample is 312 ms into the first bit, and one bit follows.
        assert_eq!(signs.len(), 17);
    }
}

#[test]
fn covers_the_last_sample_and_one_more_bit() {
    let records = [record(0, 1)];
    // 20 samples 1 ms apart end exactly at the edge or one epoch before it,
    // and Doppler moves the last sample across the edge.
    for (start_ms, doppler_hz, bits) in [
        (0, 0.0, 2),
        (1, 0.0, 3),
        (1, -1_000.0, 2),
        (0, 1_000.0, 2),
        (0, L1_HZ / 16.0, 3),
    ] {
        let (_, signs) = fill(
            &mut provider(&records, 20),
            state(doppler_hz, 0.0),
            at(start_ms),
        )
        .unwrap();
        assert_eq!(signs.len(), bits, "start {start_ms} ms, {doppler_hz} Hz");
    }
}

#[test]
fn switches_ephemeris_at_the_frame_boundary_inside_a_block() {
    // Equidistant at 3600 s, where the later `toe` is preferred.
    let (old, new) = (record(0, 1), record(7_200, 2));
    let expected = frame_signs(&[(&old, 3_570), (&new, 3_600)]);
    assert_ne!(expected[1500..], frame_signs(&[(&old, 3_600)]));

    // From 2 s before the boundary to 20 s after it.
    let mut provider = provider(&[old, new], 22_000);
    let (code_epoch, signs) = fill(&mut provider, state(0.0, 0.0), at(3_598_000)).unwrap();

    assert_eq!(code_epoch, 0);
    assert_eq!(signs, expected[1400..1400 + 1_100 + 1]);
}

#[test]
fn a_block_may_cover_several_whole_frames() {
    let eph = record(0, 1);
    let expected = frame_signs(&[(&eph, 0), (&eph, 30), (&eph, 60), (&eph, 90)]);
    let (_, signs) = fill(&mut provider(&[eph], 80_000), state(0.0, 0.0), at(20_000)).unwrap();
    assert_eq!(signs, expected[1_000..1_000 + 4_000 + 1]);
}

#[test]
fn code_phase_decides_the_epoch_when_rounding_splits_a_boundary() {
    let eph = record(0, 1);
    // Bits 1499 and 1500 lie on either side of the frame boundary at 30 s.
    let expected = frame_signs(&[(&eph, 0), (&eph, 30)]);
    let mut provider = provider(&[eph], 1);

    let bit = at(30_000);
    let epoch = at(30_007);
    let before = 1023.0 - 1e-7;
    for (time, code_phase_chips, code_epoch, first_bit) in [
        (bit, 0.0, 0, 1500),
        (bit, before, 19, 1499),
        (bit, 1023.0, 19, 1499),
        (bit - ATTOSECOND, 0.0, 0, 1500),
        (bit - ATTOSECOND, before, 19, 1499),
        (bit - ATTOSECOND, 1023.0, 19, 1499),
        (epoch, 0.0, 7, 1500),
        (epoch, before, 6, 1500),
        (epoch - ATTOSECOND, 0.0, 7, 1500),
        (epoch - ATTOSECOND, 1023.0, 6, 1500),
    ] {
        let (actual_epoch, signs) =
            fill(&mut provider, state(0.0, code_phase_chips), time).unwrap();
        assert_eq!(actual_epoch, code_epoch, "{time:?} {code_phase_chips}");
        assert_eq!(
            signs[..2],
            expected[first_bit..first_bit + 2],
            "{time:?} {code_phase_chips}"
        );
    }
}

/// Synthesizes `blocks` blocks from `start` at a transmission rate of
/// `1 + rate_ppm * 1e-6`, with state evaluated exactly at every block start.
fn synthesize_run(
    provider: &mut CodeSynthesisInputProvider,
    block_spec: BlockSpec,
    start: GpstTime,
    rate_ppm: i128,
    blocks: usize,
    code_phase_at: impl Fn(GpstTime) -> f64,
) -> Vec<Complex32> {
    const IF_HZ: f64 = 12_345.0;
    let sample_rate_hz = i128::from(block_spec.sample_rate_hz().get());
    let doppler_hz = L1_HZ * rate_ppm as f64 * 1e-6;
    let rf_channel = RfChannelSpec::new(L1_HZ + doppler_hz - IF_HZ).unwrap();
    let mut synthesizer = WaveformSynthesizer::new(block_spec, rf_channel);
    let mut inputs = [CodeSynthesisInput::default()];
    let mut out = vec![Complex32::new(0.0, 0.0); blocks * block_spec.block_samples()];

    for (index, block) in out.chunks_exact_mut(block_spec.block_samples()).enumerate() {
        let first_sample = (index * block_spec.block_samples()) as i128;
        let elapsed_as =
            first_sample * (ATTOSECONDS_PER_SECOND / 1_000_000) * (1_000_000 + rate_ppm)
                / sample_rate_hz;
        let tx_time = start + GpstDuration::from_attoseconds(elapsed_as);
        let state = SignalBlockState {
            doppler_hz,
            code_phase_chips: code_phase_at(tx_time),
            carrier_phase_cycles: (first_sample as f64 * IF_HZ / sample_rate_hz as f64).fract(),
            amplitude: 1.0,
        };
        let epoch = BlockEpoch::for_block(block_spec, index as u64).unwrap();
        provider
            .fill_block_inputs(epoch, &[state], &[Some(tx_time)], &mut inputs)
            .unwrap();
        synthesizer
            .synthesize_block(
                &SignalSpec::new(GPS, SignalCode::L1CA),
                &state,
                &inputs[0],
                block,
            )
            .unwrap();
    }
    out
}

fn max_difference(a: &[Complex32], b: &[Complex32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).norm())
        .fold(0.0, f32::max)
}

#[test]
fn split_blocks_and_one_long_block_give_the_same_samples() {
    // 600 ms across the frame boundary at 3600 s, where the ephemeris changes.
    const SAMPLE_RATE_HZ: u64 = 1_100_000;
    const SAMPLES: usize = 660_000;
    let navigation = navigation(&[record(0, 1), record(7_200, 2)]);
    let start = at(3_599_700) + GpstDuration::from_nanoseconds(123_456);

    for rate_ppm in [-5, 0, 5] {
        let run = |block_samples: usize| {
            let block_spec = block_spec(SAMPLE_RATE_HZ, block_samples);
            let mut provider = CodeSynthesisInputProvider::new(
                &[SignalSpec::new(GPS, SignalCode::L1CA)],
                Some(Arc::clone(&navigation)),
                block_spec,
            )
            .unwrap();
            let blocks = SAMPLES / block_samples;
            synthesize_run(
                &mut provider,
                block_spec,
                start,
                rate_ppm,
                blocks,
                code_phase,
            )
        };
        let long = run(SAMPLES);
        // Blocks of 0.91, 10 and 30 ms.
        for block_samples in [1_000, 11_000, 33_000] {
            let difference = max_difference(&run(block_samples), &long);
            // A sample with another chip or bit would differ by 2.
            assert!(
                difference < 1e-6,
                "{rate_ppm} ppm, {block_samples} samples: {difference}"
            );
        }
    }
}

#[test]
fn rounding_at_a_bit_boundary_changes_no_sample_after_the_first() {
    let eph = record(0, 1);
    let block_spec = block_spec(5_000_000, 150_000);
    let run = |start: GpstTime, code_phase_chips: f64| {
        let mut provider = CodeSynthesisInputProvider::new(
            &[SignalSpec::new(GPS, SignalCode::L1CA)],
            Some(navigation(&[eph])),
            block_spec,
        )
        .unwrap();
        synthesize_run(&mut provider, block_spec, start, 1, 1, |_| code_phase_chips)
    };

    // The preamble begins with the bits 1, 0.
    let boundary = at(30_000);
    let reference = run(boundary, 0.0);
    for (time, code_phase_chips) in [
        (boundary, 1023.0 - 1e-7),
        (boundary, 1023.0),
        (boundary - ATTOSECOND, 0.0),
        (boundary - ATTOSECOND, 1023.0 - 1e-7),
    ] {
        let actual = run(time, code_phase_chips);
        assert!(max_difference(&actual[1..], &reference[1..]) < 1e-6);
    }
}

#[test]
fn inputs_are_unmodulated_without_navigation_data() {
    let signals = [5, 7].map(|number| {
        SignalSpec::new(
            SatelliteId::new(Constellation::Gps, number),
            SignalCode::L1CA,
        )
    });
    let mut provider =
        CodeSynthesisInputProvider::new(&signals, None, block_spec(1_000, 1)).unwrap();
    let previous = CodeSynthesisInput::L1Ca(L1CaSynthesisInput::Constant(-1.0));
    let mut out = [previous.clone(), previous];

    provider
        .fill_block_inputs(
            epoch(),
            &[SignalBlockState::default(); 2],
            &[None, Some(at(0))],
            &mut out,
        )
        .unwrap();
    assert_eq!(
        out,
        [1.0, 1.0].map(|sign| CodeSynthesisInput::L1Ca(L1CaSynthesisInput::Constant(sign)))
    );
}

#[test]
fn inputs_follow_dense_signal_order() {
    let other = LnavEphemeris {
        sat: SatelliteId::new(Constellation::Gps, 3),
        ..record(0, 2)
    };
    let own = record(0, 1);
    let mut provider = CodeSynthesisInputProvider::new(
        &[own.sat, other.sat].map(|sat| SignalSpec::new(sat, SignalCode::L1CA)),
        Some(navigation(&[own, other])),
        block_spec(1_000, 30_000),
    )
    .unwrap();
    let mut out = [CodeSynthesisInput::default(), CodeSynthesisInput::default()];
    provider
        .fill_block_inputs(
            epoch(),
            &[state(0.0, 0.0); 2],
            &[Some(at(0)), Some(at(6_005))],
            &mut out,
        )
        .unwrap();

    for (input, eph, first_bit, code_epoch) in [(&out[0], &own, 0, 0), (&out[1], &other, 300, 5)] {
        let CodeSynthesisInput::L1Ca(L1CaSynthesisInput::LnavBits {
            initial_code_epoch_in_bit,
            bit_signs,
        }) = input
        else {
            panic!("expected LNAV bits: {input:?}");
        };
        assert_eq!(*initial_code_epoch_in_bit, code_epoch);
        let expected = frame_signs(&[(eph, 0), (eph, 30)]);
        assert_eq!(*bit_signs, expected[first_bit..first_bit + bit_signs.len()]);
    }
}

#[test]
fn bit_sign_storage_is_reused_across_blocks() {
    let mut provider = provider(&[record(0, 1), record(7_200, 2)], 1_000);
    let mut out = [CodeSynthesisInput::default()];
    let mut storage = None;
    // Every start within a bit, on both sides of the ephemeris switch, from the
    // lowest to the highest accepted Doppler.
    for index in 0..60_i64 {
        let time = at(3_598_500 + 51 * index);
        let state = state(L1_HZ * (index - 30) as f64 / 30.001, 0.0);
        provider
            .fill_block_inputs(epoch(), &[state], &[Some(time)], &mut out)
            .unwrap();
        let [CodeSynthesisInput::L1Ca(L1CaSynthesisInput::LnavBits { bit_signs, .. })] = &out
        else {
            panic!("expected LNAV bits: {out:?}");
        };
        let current = (bit_signs.as_ptr(), bit_signs.capacity());
        assert_eq!(*storage.get_or_insert(current), current);
    }
}

#[test]
fn rejects_inconsistent_block_state() {
    let mut provider = provider(&[record(0, 1)], 1);
    let time = at(1_000);
    for code_phase_chips in [-1e-9, 1023.1, f64::NAN] {
        assert!(matches!(
            fill(&mut provider, state(0.0, code_phase_chips), time),
            Err(CodeSynthesisInputError::InvalidCodePhase { satellite: GPS, .. })
        ));
    }
    for doppler_hz in [f64::NAN, f64::INFINITY, -L1_HZ] {
        assert!(matches!(
            fill(&mut provider, state(doppler_hz, 0.0), time),
            Err(CodeSynthesisInputError::InvalidDoppler { satellite: GPS, .. })
        ));
    }
    // A code phase that leaves out a group delay of 4 ns, and one half a code period off.
    for code_phase_chips in [4e-9 * 1.023e6, 1023.0 - 4e-9 * 1.023e6, 511.5] {
        assert!(matches!(
            fill(&mut provider, state(0.0, code_phase_chips), time),
            Err(CodeSynthesisInputError::CodePhaseTimeMismatch { satellite: GPS, .. })
        ));
    }
}

#[test]
fn rejects_mismatched_buffers_and_missing_transmission_time() {
    let mut provider = provider(&[record(0, 1)], 1);
    let states = [state(0.0, 0.0); 2];
    let times = [Some(at(0)); 2];
    for (buffer, states_len, times_len, out_len) in
        [("states", 2, 1, 1), ("tx_times", 1, 0, 1), ("out", 1, 1, 2)]
    {
        let mut out = vec![CodeSynthesisInput::default(); out_len];
        assert_eq!(
            provider.fill_block_inputs(
                epoch(),
                &states[..states_len],
                &times[..times_len],
                &mut out
            ),
            Err(CodeSynthesisInputError::BufferLengthMismatch {
                buffer,
                expected: 1,
                actual: [states_len, times_len, out_len]
                    .into_iter()
                    .find(|&len| len != 1)
                    .unwrap(),
            })
        );
    }
    assert_eq!(
        provider.fill_block_inputs(
            epoch(),
            &states[..1],
            &[None],
            &mut [CodeSynthesisInput::default()]
        ),
        Err(CodeSynthesisInputError::MissingTransmissionTime { satellite: GPS })
    );
}

#[test]
fn rejects_times_without_a_gps_week() {
    let mut provider = provider(&[record(0, 1)], 1);
    for attoseconds in [i128::MIN, -1, i128::MAX] {
        let time = GpstTime::from_attoseconds_since_epoch(attoseconds);
        let error = fill(&mut provider, state(0.0, code_phase(time)), time).unwrap_err();
        assert!(matches!(
            error,
            CodeSynthesisInputError::EphemerisSelection {
                source: EphemerisSelectionError::TimeOutOfRange { .. }
            }
        ));
        assert!(std::error::Error::source(&error).is_some());
    }
}

#[test]
fn rejects_satellites_and_times_without_an_ephemeris() {
    let missing = SatelliteId::new(Constellation::Gps, 6);
    assert_eq!(
        CodeSynthesisInputProvider::new(
            &[SignalSpec::new(missing, SignalCode::L1CA)],
            Some(navigation(&[record(0, 1)])),
            block_spec(1_000, 1),
        )
        .err(),
        Some(EphemerisSelectionError::NoRecord { sat: missing }.into())
    );

    // The last frame with an eligible record starts 7200 s after `toe`.
    let eph = record(0, 1);
    let last_frame = frame_signs(&[(&eph, 7_200)]);
    let no_record = Err(EphemerisSelectionError::NoEligibleRecord {
        sat: GPS,
        selection_time: at(7_230_000),
    }
    .into());
    // Blocks of 10 ms, up to the last one that ends within the frame.
    let mut provider = provider(&[eph], 10);
    for (start_ms, expected) in [
        (7_229_960, Ok((0, last_frame[1498..].to_vec()))),
        (7_229_980, Ok((0, last_frame[1499..].to_vec()))),
        (7_229_990, Ok((10, last_frame[1499..].to_vec()))),
        (7_229_991, no_record.clone()),
        (7_230_000, no_record),
    ] {
        let actual = fill(&mut provider, state(0.0, 0.0), at(start_ms));
        assert_eq!(actual, expected, "start {start_ms} ms");
    }
}
