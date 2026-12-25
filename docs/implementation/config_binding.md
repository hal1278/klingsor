# Config Binding

この文書は user-facing config shape, validation, normalization を定義する.

architecture concept の意味は `../architecture/` が定義する.
この文書は config field を runtime model へ対応付ける.

## Root Shape

root config type は `FileConfig` とする.

config file の形式は TOML とする.

minimum config shape は次である.

```toml
start_time = "2026-01-01T00:00:00 GPST"
duration = "90s"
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
```

config file 内の相対 path (`navigation.rinex_nav`, `output.transport.path`) は, config file がある directory を起点に解決する.

`signals` と `state_provider` は分離する.
`signals` は static signal identity を表す.
`state_provider` は provider family と初期条件または navigation-derived state source を表す.

## Config Types

`klingsor-cli::config` は少なくとも次の user-facing config type を持つ.

- `FileConfig`
- `SignalConfig`
- `BlockConfig`
- `RfChannelConfig`
- `EarthOrientationConfig`
- `ReceiverConfig`
- `NavigationConfig`
- `SignalBlockStateProviderConfig`
- `ExplicitProviderConfig`
- `ExplicitInitialStateConfig`
- `BroadcastEphemerisProviderConfig`
- `OutputConfig`
- `TransportConfig`
- `EffectsConfig`

`Config` suffix は user-facing file/schema shape にだけ使う.
validation / normalization 後の engine-facing model には `Spec` または `Runtime` を使う.

## Field Mapping

config field mapping は次である.

| config field | runtime target |
| --- | --- |
| `start_time` | `RuntimeScenario.start_time` |
| `duration` | `RuntimeScenario.duration` |
| `sample_rate` | `BlockSpec.sample_rate_hz` |
| `block.samples` | `BlockSpec.block_samples` |
| `rf_channel.lo_frequency_hz` | `RfChannelSpec.lo_frequency_hz` |
| `earth_orientation: rotation_only` | `EarthOrientationSpec::RotationOnly` |
| `receiver` | `ReceiverSpec` |
| `navigation.rinex_nav` | `klingsor-rinex` で正規化した `Arc<BroadcastNavigationData>` を `BroadcastEphemerisProviderSpec.navigation_data` と `NavigationMessageSpec::Broadcast` へ共有供給 |
| `navigation.messages` | navigation message filter |
| `signals[*]` | `RuntimeSignalEntry.spec` |
| normalized signal order | `RuntimeScenario.signals` order |
| generated id | `RuntimeSignalEntry.id` |
| `state_provider.kind: explicit` | `SignalBlockStateProviderSpec::Explicit` |
| `state_provider.explicit.states[*]` | `ExplicitInitialStateEntry` |
| `state_provider.kind: broadcast_ephemeris` | `SignalBlockStateProviderSpec::BroadcastEphemeris` |
| `output.codec` | `OutputCodecSpec` |
| `output.packet_samples` | `PacketizationSpec.packet_samples` |
| `output.transport` | `TransportSpec` |
| `effects.awgn_sigma` | AWGN effect parameter |
| `effects.awgn_seed` | AWGN deterministic seed |

`satellite` は `SatelliteId.number` へ対応し, PRN number として解釈する.
PRN の定義は `../architecture/models/domain_model.md` に従う.

## Signal Normalization

`SignalConfig` は `SignalSpec` へ normalize する.

normalization rules は次である.

- `constellation: gps` は `Constellation::Gps` へ対応する.
- `constellation: qzss` は `Constellation::Qzss` へ対応する.
- `code: l1ca` は `SignalCode::L1CA` へ対応する.
- `satellite` は constellation ごとの PRN range 内でなければならない.
  GPS は `1` から `32`, QZSS は `193` から `202` とする.
- QZSS の `satellite: 1` のような RINEX satellite number は PRN として補正せず validation error とする.
- duplicate `SignalSpec` は validation error とする.
- 空の `signals` は validation error とする.

`RuntimeSignalId` は normalization 中に採番する.
`RuntimeSignalId` は config に書かせない.

assignment order は deterministic でなければならない.
選択された order は `RuntimeScenario.signals` order と provider dense order になる.

## Explicit Provider Normalization

`state_provider.kind` は current scope では `explicit` と `broadcast_ephemeris` を受け付ける.

`state_provider.explicit.states` は signal identity によって `signals` と照合する.
各 entry は signal identity (`constellation`, `satellite`, `code`) と `doppler_hz`, `code_phase_chips`, `carrier_phase_cycles`, `amplitude` を持つ.
normalize 後の結果は `ExplicitProviderSpec` である.

validation rules は次である.

- すべての signal は exactly one の explicit initial state を持たなければならない.
- unknown signal に対する explicit initial state は validation error とする.
- 同一 signal に対する duplicate explicit initial state は validation error とする.
- missing explicit initial state は validation error とする.
- `state_provider.kind: explicit` で `navigation` が省略された場合, `RuntimeScenario.navigation_message` は `NavigationMessageSpec::None` とする. `explicit` で `navigation` を指定した場合は validation error とする.
- `doppler_hz`, `code_phase_chips`, `carrier_phase_cycles`, `amplitude` は finite value として parse できなければならない.

`ExplicitInitialStateEntry.id` は normalized `RuntimeSignalId` を使う.
explicit initial state は `RuntimeSignalEntry` や `ProviderTopology` へ copy しない.

## Broadcast Ephemeris Provider Normalization

`state_provider.kind: broadcast_ephemeris` は `BroadcastEphemerisProviderSpec` へ対応する.

validation rules は次である.

- `start_time` は supported time representation から GPST へ normalize できなければならない.
- `receiver` は supported coordinate frame から `ReceiverSpec` へ normalize できなければならない.
- `navigation.rinex_nav` は `klingsor-rinex` で読み込み・正規化し, 生成した `Arc<BroadcastNavigationData>` を `BroadcastEphemerisProviderSpec.navigation_data` と `NavigationMessageSpec::Broadcast` の両方へ共有して渡す.
- `navigation.messages` は required であり, first target では `[lnav]` だけを受け付ける (省略・空・未対応値は validation error).
- accepted RINEX Navigation version は 3.0x と 4.0x である.
  それ以外の version は validation error とする.
- RINEX 3.0x では GPS (`G`) と QZSS (`J`) の navigation record を LNAV record として読む.
- RINEX 4.0x では `EPH Gxx LNAV` と `EPH Jxx LNAV` record を読む.
  他の message type の record は selection 対象外として読み飛ばす.
- RINEX satellite id は PRN へ変換する.
  QZSS の `Jnn` は PRN `192 + nn` とする.
- RINEX 3.0x と 4.0x の record は同じ normalized broadcast navigation record へ変換する.
- configured signal は GPS/QZSS L1 C/A でなければならない.
- missing RINEX Navigation record は validation error とする.
- non-finite broadcast navigation value は validation error とする.

first implementation may reject moving receivers, non-zero receiver clock drift, unsupported RINEX versions, unsupported navigation message types, and constellations other than GPS/QZSS.
rejection must be explicit.
`sv_health != 0` の扱いは `../architecture/models/navigation_data_model.md` に従い, current scope では警告を出してそのまま放送する.

`receiver.clock_bias_s` と `receiver.clock_drift_s_per_s` は, runtime model に対応する field がないため, current scope では `0` だけを受け付ける.

## Earth Orientation Validation

`earth_orientation` は required である.
省略は validation error とし, default value を補完しない.

current scope で受け付ける値は `rotation_only` だけである.
意味は `../architecture/models/frame_model.md` に従う.

`receiver.frame` は boundary frame の指定であり, `earth_orientation` とは別の key である.
current scope で受け付ける `receiver.frame` は `ecef` だけである.

## RF Channel Validation

`rf_channel.lo_frequency_hz` は required である.
省略は validation error とし, default value を補完しない.

`rf_channel.lo_frequency_hz` は finite かつ positive でなければならない.

各 configured signal について, IF frequency `nominal signal frequency - lo_frequency_hz` の絶対値は `sample_rate / 2` 未満でなければならない.
違反は validation error とする.

Doppler を加えた carrier frequency が Nyquist range を超える場合は, run 中の synthesis error とする.

## Block And Duration Validation

`sample_rate` は integer Hz へ normalize でき, non-zero でなければならない.
`block.samples` は positive sample count へ normalize できなければならない.

`duration` は選択された discrete sample grid 上で表現できなければならない.
run loop が必要とする whole number of samples または blocks へ対応付けられない場合, validation は明示的に失敗する.

`BlockSpec` は run 全体で固定する.
config は 1 run 内の block size change を表現しない.

## Output Validation

`output.codec: pocketsdr_int8x2` は `OutputCodecSpec::PocketSdrInt8x2` へ対応する.

`output.codec: pocketsdr_iq8` は accepted compatibility alias として扱わない.
既存名が残っている場合は implementation 前に rename する.

`output.packet_samples` は `BlockSpec.block_samples` の正の整数倍でなければならない.
違反は validation error とする.

`output.transport.kind` は少なくとも次を受け付ける.

- `file`
- `tcp`

file transport は `path` を要求する.
TCP transport は bind address configuration を要求する.

## Effects Validation

`effects.awgn_sigma` は optional である.
指定する場合は finite かつ non-negative でなければならない.
値は I と Q の各 component の標準偏差を full scale 単位で表し, `0` は noise を加えない.

`effects.awgn_seed` は optional である.
AWGN が enabled で seed が省略された場合, implementation は deterministic run parameter を選択して報告するか, validation error を返さなければならない.
silent nondeterminism は許容しない.
