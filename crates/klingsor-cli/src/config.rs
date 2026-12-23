//! User-facing config file shape.
//!
//! These types only mirror the file. Validation rules beyond the shape are
//! applied by normalization.

use std::path::PathBuf;

use serde::Deserialize;

/// Root of a config file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    /// `YYYY-MM-DDTHH:MM:SS[.fraction] GPST`.
    pub start_time: String,
    /// Decimal seconds with an `s` suffix.
    pub duration: String,
    /// Sample rate in Hz.
    pub sample_rate: u64,
    pub block: BlockConfig,
    pub rf_channel: RfChannelConfig,
    pub earth_orientation: EarthOrientationConfig,
    pub receiver: ReceiverConfig,
    /// Required by `broadcast_ephemeris` and rejected by `explicit`.
    pub navigation: Option<NavigationConfig>,
    pub signals: Vec<SignalConfig>,
    pub state_provider: SignalBlockStateProviderConfig,
    pub output: OutputConfig,
    pub effects: Option<EffectsConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockConfig {
    pub samples: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RfChannelConfig {
    pub lo_frequency_hz: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EarthOrientationConfig {
    RotationOnly,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiverConfig {
    pub frame: ReceiverFrameConfig,
    /// `[x, y, z]`. Not an array type: `toml` ignores surplus array elements.
    pub position_m: Vec<f64>,
    pub clock_bias_s: f64,
    pub clock_drift_s_per_s: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiverFrameConfig {
    Ecef,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavigationConfig {
    /// Relative paths start at the config file's directory.
    pub rinex_nav: PathBuf,
    pub messages: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignalConfig {
    pub constellation: ConstellationConfig,
    /// PRN number.
    pub satellite: u16,
    pub code: SignalCodeConfig,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstellationConfig {
    Gps,
    Qzss,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalCodeConfig {
    L1ca,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SignalBlockStateProviderConfig {
    Explicit { explicit: ExplicitProviderConfig },
    BroadcastEphemeris(BroadcastEphemerisProviderConfig),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExplicitProviderConfig {
    pub states: Vec<ExplicitInitialStateConfig>,
}

/// Initial state of the signal identified by the first three fields.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExplicitInitialStateConfig {
    pub constellation: ConstellationConfig,
    pub satellite: u16,
    pub code: SignalCodeConfig,
    pub doppler_hz: f64,
    pub code_phase_chips: f64,
    pub carrier_phase_cycles: f64,
    pub amplitude: f32,
}

/// The broadcast-ephemeris provider takes no settings of its own.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BroadcastEphemerisProviderConfig {}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputConfig {
    pub codec: OutputCodecConfig,
    pub packet_samples: usize,
    pub transport: TransportConfig,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub enum OutputCodecConfig {
    #[serde(rename = "pocketsdr_int8x2")]
    PocketSdrInt8x2,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransportConfig {
    /// Relative paths start at the config file's directory.
    File {
        path: PathBuf,
    },
    Tcp {
        bind: String,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectsConfig {
    pub awgn_sigma: Option<f64>,
    pub awgn_seed: Option<u64>,
}

/// Parses config text. This is the only place that depends on the file format.
pub(crate) fn parse(text: &str) -> Result<FileConfig, String> {
    toml::from_str(text).map_err(|error| error.to_string())
}
