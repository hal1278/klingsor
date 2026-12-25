//! Validation and normalization of a [`FileConfig`] into a `RuntimeScenario`.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use klingsor_domain::{
    BlockSpec, Constellation, RfChannelSpec, SampleRateHz, SatelliteId, SignalBlockState,
    SignalCode, SignalSpec,
};
use klingsor_engine::{
    tag_path, AwgnSpec, BroadcastEphemerisProviderSpec, EffectsSpec, EngineError,
    ExplicitInitialStateEntry, ExplicitProviderSpec, NavigationMessageSpec, OutputCodecSpec,
    OutputSpec, PacketizationSpec, ReceiverSpec, RuntimeScenario, RuntimeSignalEntry,
    RuntimeSignalId, SignalBlockStateProviderSpec, TransportSpec,
};
use klingsor_nav::{BroadcastNavigationData, EarthOrientationSpec};
use klingsor_rinex::nav::RinexNavWarning;

use crate::config::{
    self, ConstellationConfig, EarthOrientationConfig, EffectsConfig, ExplicitInitialStateConfig,
    FileConfig, NavigationConfig, OutputCodecConfig, OutputConfig, ReceiverConfig,
    ReceiverFrameConfig, SignalBlockStateProviderConfig, SignalCodeConfig, SignalConfig,
    TransportConfig,
};
use crate::error::CliError;
use crate::time::{parse_duration, parse_start_time};

/// A validated scenario and the warnings raised while loading its inputs.
#[derive(Debug)]
pub struct LoadedScenario {
    pub scenario: RuntimeScenario,
    pub warnings: Vec<RinexNavWarning>,
}

/// Reads, validates, and normalizes a config file, including the navigation
/// file it names. Relative paths in the config start at its directory.
pub fn load_scenario(config_path: &Path) -> Result<LoadedScenario, CliError> {
    let text = std::fs::read_to_string(config_path).map_err(|source| CliError::ReadConfig {
        path: config_path.to_path_buf(),
        source,
    })?;
    let config = config::parse(&text).map_err(|message| CliError::ParseConfig {
        path: config_path.to_path_buf(),
        message,
    })?;
    let base_dir = config_path.parent().unwrap_or(Path::new(""));
    let loaded = normalize(&config, base_dir)?;

    let rinex_nav = config
        .navigation
        .as_ref()
        .map(|navigation| base_dir.join(&navigation.rinex_nav));
    let inputs = [
        Some(("the config file", config_path)),
        rinex_nav
            .as_deref()
            .map(|path| ("`navigation.rinex_nav`", path)),
    ];
    check_output_spares_inputs(
        &loaded.scenario.output().transport,
        inputs.into_iter().flatten(),
    )?;
    Ok(loaded)
}

/// Rejects an output file or sidecar that a run would truncate or remove while
/// it is one of the inputs.
fn check_output_spares_inputs<'a>(
    transport: &TransportSpec,
    inputs: impl Iterator<Item = (&'static str, &'a Path)>,
) -> Result<(), CliError> {
    let TransportSpec::File { path } = transport else {
        return Ok(());
    };
    let sidecar = tag_path(path);
    for (name, input) in inputs {
        for output in [path, &sidecar] {
            if is_same_file(output, input) {
                return Err(CliError::field(
                    "output.transport.path",
                    format!("`{}` would overwrite {name}", output.display()),
                ));
            }
        }
    }
    Ok(())
}

/// Whether both paths name one existing file, through any kind of link.
#[cfg(unix)]
fn is_same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    let identity = |path| std::fs::metadata(path).map(|file| (file.dev(), file.ino()));
    matches!((identity(a), identity(b)), (Ok(a), Ok(b)) if a == b)
}

/// Whether both paths resolve to one existing file. Hard links are not detected.
#[cfg(not(unix))]
fn is_same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn normalize(config: &FileConfig, base_dir: &Path) -> Result<LoadedScenario, CliError> {
    let start_time = parse_start_time(&config.start_time)
        .map_err(|reason| CliError::field("start_time", reason))?;
    let duration =
        parse_duration(&config.duration).map_err(|reason| CliError::field("duration", reason))?;
    let block_spec = block_spec(config)?;
    let rf_channel = RfChannelSpec::new(config.rf_channel.lo_frequency_hz)
        .map_err(|error| CliError::field("rf_channel.lo_frequency_hz", error))?;
    let earth_orientation = match config.earth_orientation {
        EarthOrientationConfig::RotationOnly => EarthOrientationSpec::RotationOnly,
    };
    let receiver = receiver(&config.receiver)?;
    let effects = effects(config.effects.as_ref())?;

    let signals = signals(&config.signals)?;
    check_intermediate_frequencies(&signals, block_spec, rf_channel)?;

    let mut warnings = Vec::new();
    let (state_provider, navigation_message) = match &config.state_provider {
        SignalBlockStateProviderConfig::Explicit { explicit } => {
            if config.navigation.is_some() {
                return Err(CliError::field(
                    "navigation",
                    "not allowed with `state_provider.kind: explicit`",
                ));
            }
            let states = explicit_states(&explicit.states, &signals)?;
            (
                SignalBlockStateProviderSpec::Explicit(ExplicitProviderSpec::new(states)),
                NavigationMessageSpec::None,
            )
        }
        SignalBlockStateProviderConfig::BroadcastEphemeris(_) => {
            let navigation = config.navigation.as_ref().ok_or_else(|| {
                CliError::field(
                    "navigation",
                    "required by `state_provider.kind: broadcast_ephemeris`",
                )
            })?;
            let (data, nav_warnings) = navigation_data(navigation, base_dir, &signals)?;
            warnings = nav_warnings;
            (
                SignalBlockStateProviderSpec::BroadcastEphemeris(
                    BroadcastEphemerisProviderSpec::new(receiver, Arc::clone(&data)),
                ),
                NavigationMessageSpec::Broadcast(data),
            )
        }
    };

    let output = output(&config.output, block_spec, base_dir)?;
    let scenario = RuntimeScenario::new(
        start_time,
        duration,
        block_spec,
        rf_channel,
        earth_orientation,
        signals,
        state_provider,
        navigation_message,
        output,
    )
    // Signals and packetization are already validated.
    .map_err(|error| {
        let field = match error {
            EngineError::BlockBufferTooLarge { .. } => "block.samples",
            EngineError::PacketBufferTooLarge { .. } => "output.packet_samples",
            _ => "duration",
        };
        CliError::field(field, error)
    })?
    .with_effects(effects);

    Ok(LoadedScenario { scenario, warnings })
}

fn block_spec(config: &FileConfig) -> Result<BlockSpec, CliError> {
    let sample_rate = SampleRateHz::new(config.sample_rate)
        .map_err(|error| CliError::field("sample_rate", error))?;
    BlockSpec::new(sample_rate, config.block.samples)
        .map_err(|error| CliError::field("block.samples", error))
}

fn receiver(config: &ReceiverConfig) -> Result<ReceiverSpec, CliError> {
    match config.frame {
        ReceiverFrameConfig::Ecef => {}
    }
    // `ReceiverSpec` holds a position only, so a clock error would be dropped.
    for (field, value) in [
        ("receiver.clock_bias_s", config.clock_bias_s),
        ("receiver.clock_drift_s_per_s", config.clock_drift_s_per_s),
    ] {
        if value != 0.0 {
            return Err(CliError::field(
                field,
                format!("only 0 is supported, got {value}"),
            ));
        }
    }
    let &[x, y, z] = config.position_m.as_slice() else {
        return Err(CliError::field(
            "receiver.position_m",
            format!("expected 3 coordinates, got {}", config.position_m.len()),
        ));
    };
    ReceiverSpec::from_ecef_meters(x, y, z)
        .map_err(|error| CliError::field("receiver.position_m", error))
}

fn effects(config: Option<&EffectsConfig>) -> Result<EffectsSpec, CliError> {
    const GAIN: f32 = 1.0;
    let Some(config) = config else {
        return Ok(EffectsSpec::default());
    };
    let awgn = match (config.awgn_sigma, config.awgn_seed) {
        (None, _) => None,
        (Some(sigma), Some(seed)) => Some(AwgnSpec {
            sigma: sigma as f32,
            seed,
        }),
        (Some(0.0), None) => None,
        (Some(sigma), None) => {
            // Report an invalid sigma before the missing seed.
            EffectsSpec::new(
                GAIN,
                Some(AwgnSpec {
                    sigma: sigma as f32,
                    seed: 0,
                }),
            )
            .map_err(|error| CliError::field("effects.awgn_sigma", error))?;
            return Err(CliError::field(
                "effects.awgn_seed",
                "required when AWGN is enabled",
            ));
        }
    };
    EffectsSpec::new(GAIN, awgn).map_err(|error| CliError::field("effects.awgn_sigma", error))
}

fn signal_spec(
    constellation: ConstellationConfig,
    satellite: u16,
    code: SignalCodeConfig,
    path: &str,
) -> Result<SignalSpec, CliError> {
    let constellation = match constellation {
        ConstellationConfig::Gps => Constellation::Gps,
        ConstellationConfig::Qzss => Constellation::Qzss,
    };
    let satellite = SatelliteId::new(constellation, satellite);
    if !satellite.is_valid() {
        return Err(CliError::field(
            format!("{path}.satellite"),
            format!(
                "{} is outside the {constellation:?} PRN range",
                satellite.number
            ),
        ));
    }
    let code = match code {
        SignalCodeConfig::L1ca => SignalCode::L1CA,
    };
    Ok(SignalSpec::new(satellite, code))
}

/// Keeps the configured order and numbers the signals from 1.
fn signals(configs: &[SignalConfig]) -> Result<Vec<RuntimeSignalEntry>, CliError> {
    if configs.is_empty() {
        return Err(CliError::field(
            "signals",
            "at least one signal is required",
        ));
    }
    let mut entries: Vec<RuntimeSignalEntry> = Vec::with_capacity(configs.len());
    for (config, id) in configs.iter().zip(1_u32..) {
        let path = format!("signals[{}]", entries.len());
        let spec = signal_spec(config.constellation, config.satellite, config.code, &path)?;
        if let Some(first) = entries.iter().position(|entry| entry.spec == spec) {
            return Err(CliError::field(
                path,
                format!("duplicates signals[{first}]"),
            ));
        }
        entries.push(RuntimeSignalEntry::new(RuntimeSignalId::new(id), spec));
    }
    Ok(entries)
}

fn check_intermediate_frequencies(
    signals: &[RuntimeSignalEntry],
    block_spec: BlockSpec,
    rf_channel: RfChannelSpec,
) -> Result<(), CliError> {
    let nyquist_hz = block_spec.sample_rate_hz().get() as f64 / 2.0;
    for (index, signal) in signals.iter().enumerate() {
        let if_hz = intermediate_frequency_hz(&signal.spec, rf_channel);
        if if_hz.abs() >= nyquist_hz {
            return Err(CliError::field(
                "rf_channel.lo_frequency_hz",
                format!(
                    "IF {if_hz} Hz of signals[{index}] is outside the Nyquist range (+/-{nyquist_hz} Hz)"
                ),
            ));
        }
    }
    Ok(())
}

pub(crate) fn intermediate_frequency_hz(spec: &SignalSpec, rf_channel: RfChannelSpec) -> f64 {
    klingsor_waveform::lookup_nominal_parameters(spec.code).carrier_hz
        - rf_channel.lo_frequency_hz()
}

/// Matches initial states to signals by identity, in signal order.
fn explicit_states(
    configs: &[ExplicitInitialStateConfig],
    signals: &[RuntimeSignalEntry],
) -> Result<Vec<ExplicitInitialStateEntry>, CliError> {
    let mut states = vec![None; signals.len()];
    for (index, config) in configs.iter().enumerate() {
        let path = format!("state_provider.explicit.states[{index}]");
        let spec = signal_spec(config.constellation, config.satellite, config.code, &path)?;
        let position = signals
            .iter()
            .position(|signal| signal.spec == spec)
            .ok_or_else(|| CliError::field(&path, "does not match any entry of `signals`"))?;
        for (name, value) in [
            ("doppler_hz", config.doppler_hz),
            ("code_phase_chips", config.code_phase_chips),
            ("carrier_phase_cycles", config.carrier_phase_cycles),
            ("amplitude", f64::from(config.amplitude)),
        ] {
            if !value.is_finite() {
                return Err(CliError::field(
                    format!("{path}.{name}"),
                    format!("must be finite, got {value}"),
                ));
            }
        }
        let entry = ExplicitInitialStateEntry::new(
            signals[position].id,
            SignalBlockState {
                doppler_hz: config.doppler_hz,
                code_phase_chips: config.code_phase_chips,
                carrier_phase_cycles: config.carrier_phase_cycles,
                amplitude: config.amplitude,
            },
        );
        if states[position].replace(entry).is_some() {
            return Err(CliError::field(
                path,
                format!("second initial state for signals[{position}]"),
            ));
        }
    }
    states
        .into_iter()
        .enumerate()
        .map(|(index, state)| {
            state.ok_or_else(|| {
                CliError::field(
                    "state_provider.explicit.states",
                    format!("no initial state for signals[{index}]"),
                )
            })
        })
        .collect()
}

type NavigationLoad = (Arc<BroadcastNavigationData>, Vec<RinexNavWarning>);

fn navigation_data(
    config: &NavigationConfig,
    base_dir: &Path,
    signals: &[RuntimeSignalEntry],
) -> Result<NavigationLoad, CliError> {
    if config.messages != ["lnav"] {
        return Err(CliError::field(
            "navigation.messages",
            format!("only [\"lnav\"] is supported, got {:?}", config.messages),
        ));
    }
    let path = resolve(base_dir, &config.rinex_nav, "navigation.rinex_nav")?;
    let (data, warnings) =
        klingsor_rinex::nav::read(&path).map_err(|source| CliError::RinexNav { path, source })?;
    for (index, signal) in signals.iter().enumerate() {
        // Whether a record is valid at a given time is the provider's decision.
        if data.lnav_ephemerides_for(signal.spec.satellite).is_empty() {
            return Err(CliError::field(
                format!("signals[{index}]"),
                format!(
                    "`navigation.rinex_nav` has no LNAV record for {:?} PRN {}",
                    signal.spec.satellite.constellation, signal.spec.satellite.number
                ),
            ));
        }
    }
    Ok((Arc::new(data), warnings))
}

fn resolve(base_dir: &Path, path: &Path, field: &str) -> Result<PathBuf, CliError> {
    if path.as_os_str().is_empty() {
        return Err(CliError::field(field, "path must not be empty"));
    }
    Ok(base_dir.join(path))
}

fn output(
    config: &OutputConfig,
    block_spec: BlockSpec,
    base_dir: &Path,
) -> Result<OutputSpec, CliError> {
    let codec = match config.codec {
        OutputCodecConfig::PocketSdrInt8x2 => OutputCodecSpec::PocketSdrInt8x2,
    };
    let packetization = PacketizationSpec::new(block_spec, config.packet_samples)
        .map_err(|error: EngineError| CliError::field("output.packet_samples", error))?;
    let transport = match &config.transport {
        TransportConfig::File { path } => TransportSpec::File {
            path: resolve(base_dir, path, "output.transport.path")?,
        },
        TransportConfig::Tcp { bind } => TransportSpec::Tcp {
            bind: bind.parse::<SocketAddr>().map_err(|error| {
                CliError::field("output.transport.bind", format!("{error}: `{bind}`"))
            })?,
        },
    };
    Ok(OutputSpec::new(codec, packetization, transport))
}
