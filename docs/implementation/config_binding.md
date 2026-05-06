# Config Binding

この文書は user-facing config shape, validation, normalization を定義する.

architecture concept の意味は `../architecture/` が定義する.
この文書は config field を runtime model へ対応付ける.

## Root Shape

root config type は `FileConfig` とする.

minimum config shape は次である.

```yaml
duration: 10ms
sample_rate: 4092000

block:
  samples: 1023

signals:
  - constellation: gps
    satellite: 1
    code: l1ca

state_provider:
  kind: explicit
  explicit:
    states:
      - constellation: gps
        satellite: 1
        code: l1ca
        doppler_hz: 500.0
        code_phase_chips: 0.0
        carrier_phase_cycles: 0.0
        amplitude: 1.0

output:
  codec: pocketsdr_iq8
  packet_samples: 4092
  transport:
    kind: file
    path: out.iq

effects:
  awgn_sigma: 0.0
  awgn_seed: 12345
```

`signals` と `state_provider` は分離する.
`signals` は static signal identity を表す.
`state_provider` は provider family と初期条件を表す.

## Config Types

`klingsor-cli::config` は少なくとも次の user-facing config type を持つ.

- `FileConfig`
- `SignalConfig`
- `BlockConfig`
- `SignalBlockStateProviderConfig`
- `ExplicitProviderConfig`
- `ExplicitInitialStateConfig`
- `OutputConfig`
- `TransportConfig`
- `EffectsConfig`

`Config` suffix は user-facing file/schema shape にだけ使う.
validation / normalization 後の engine-facing model には `Spec` または `Runtime` を使う.

## Field Mapping

config field mapping は次である.

| config field | runtime target |
| --- | --- |
| `duration` | `RuntimeScenario.duration` |
| `sample_rate` | `BlockSpec.sample_rate_hz` |
| `block.samples` | `BlockSpec.block_samples` |
| `signals[*]` | `RuntimeSignalEntry.spec` |
| normalized signal order | `RuntimeScenario.signals` order |
| generated id | `RuntimeSignalEntry.id` |
| `state_provider.kind: explicit` | `SignalBlockStateProviderSpec::Explicit` |
| `state_provider.explicit.states[*]` | `ExplicitInitialStateEntry` |
| `output.codec` | `OutputCodecSpec` |
| `output.packet_samples` | `PacketizationSpec.packet_samples` |
| `output.transport` | `TransportSpec` |
| `effects.awgn_sigma` | AWGN effect parameter |
| `effects.awgn_seed` | AWGN deterministic seed |

`satellite` は `SatelliteId.number` へ対応する.
その値の constellation-specific な意味論は `../issues.md` で扱う.

## Signal Normalization

`SignalConfig` は `SignalSpec` へ normalize する.

normalization rules は次である.

- `constellation: gps` は `Constellation::Gps` へ対応する.
- `constellation: qzss` は `Constellation::Qzss` へ対応する.
- `code: l1ca` は `SignalCode::L1CA` へ対応する.
- `satellite` は accepted config domain における正の satellite number でなければならない.
- duplicate `SignalSpec` は validation error とする.

`RuntimeSignalId` は normalization 中に採番する.
`RuntimeSignalId` は config に書かせない.

assignment order は deterministic でなければならない.
選択された order は `RuntimeScenario.signals` order と provider dense order になる.

## Explicit Provider Normalization

`state_provider.kind` は current scope では `explicit` を受け付ける.

`state_provider.explicit.states` は signal identity によって `signals` と照合する.
normalize 後の結果は `ExplicitProviderSpec` である.

validation rules は次である.

- すべての signal は exactly one の explicit initial state を持たなければならない.
- unknown signal に対する explicit initial state は validation error とする.
- 同一 signal に対する duplicate explicit initial state は validation error とする.
- missing explicit initial state は validation error とする.
- `doppler_hz`, `code_phase_chips`, `carrier_phase_cycles`, `amplitude` は finite value として parse できなければならない.

`ExplicitInitialStateEntry.id` は normalized `RuntimeSignalId` を使う.
explicit initial state は `RuntimeSignalEntry` や `ProviderTopology` へ copy しない.

## Block And Duration Validation

`sample_rate` は integer Hz へ normalize でき, non-zero でなければならない.
`block.samples` は positive sample count へ normalize できなければならない.

`duration` は選択された discrete sample grid 上で表現できなければならない.
run loop が必要とする whole number of samples または blocks へ対応付けられない場合, validation は明示的に失敗する.

`BlockSpec` は run 全体で固定する.
config は 1 run 内の block size change を表現しない.

## Output Validation

`output.codec: pocketsdr_iq8` は `OutputCodecSpec::PocketSdrIq8` へ対応する.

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

`effects.awgn_seed` は optional である.
AWGN が enabled で seed が省略された場合, implementation は deterministic run parameter を選択して報告するか, validation error を返さなければならない.
silent nondeterminism は許容しない.
