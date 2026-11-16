# Crate Mapping

この文書は architecture model と crate 責務の対応を定義する.

この文書は実装順序, file layout, module layout を定義しない.

## Crate Set

workspace member は次の crate で構成する.

- `klingsor-domain`
- `klingsor-nav`
- `klingsor-waveform`
- `klingsor-engine`
- `klingsor-cli`

## Dependency Direction

crate dependency は次の方向に限定する.

```text
klingsor-cli
  ├─ klingsor-engine
  ├─ klingsor-waveform
  ├─ klingsor-nav
  └─ klingsor-domain

klingsor-engine
  ├─ klingsor-waveform
  ├─ klingsor-nav
  └─ klingsor-domain

klingsor-waveform
  ├─ klingsor-nav
  └─ klingsor-domain

klingsor-nav
  └─ klingsor-domain

klingsor-domain
  └─ (no internal dependency)
```

`klingsor-domain` は最下層である.
`klingsor-nav` は `klingsor-waveform` と `klingsor-engine` に依存しない.
`klingsor-waveform` は `klingsor-engine` に依存しない.
`klingsor-engine` は `klingsor-cli` に依存しない.

## Model Ownership By Crate

| crate | 主な責務 | 主な architecture model |
| --- | --- | --- |
| `klingsor-domain` | shared value model, identity, block/time value, generic state value | domain model, execution model の block value, state model の `SignalBlockState` |
| `klingsor-nav` | coordinate frame, time scale, Earth orientation, navigation source normalization, broadcast ephemeris evaluation, navigation message generation | frame model, navigation data |
| `klingsor-waveform` | ideal waveform synthesis, signal code dispatch, nominal signal parameter lookup | signal synthesis model |
| `klingsor-engine` | run loop, runtime inventory, dense layout, provider construction, provider execution, signal composition, effects, output, observe | execution model, state model, output model |
| `klingsor-cli` | CLI parsing, config load, validation, normalization, engine startup | config/runtime binding surface |

## `klingsor-domain`

`klingsor-domain` は共有 value type の安定面である.

`klingsor-domain` に置く概念は次である.

- `Constellation`
- `SatelliteId`
- `SignalCode`
- `SignalSpec`
- `GpstTime`
- `GpstDuration`
- `SampleRateHz`
- `BlockSpec`
- `BlockEpoch`
- `RfChannelSpec`
- `SignalBlockState`

`klingsor-domain` は provider, waveform implementation, engine runtime object, output backend, CLI config shape を所有しない.

## `klingsor-nav`

`klingsor-nav` は provider と signal synthesis が共有する navigation data と geometry を担当する.

`klingsor-nav` に置く概念は次である.

- `Inertial`, `Ecef` などの frame-tagged position and velocity
- `EarthOrientationSpec` and frame conversion
- GPST から他 time scale への変換
- light-time equation and geometry computation
- RINEX Navigation parsing and normalization
- `BroadcastNavigationData` and normalized broadcast navigation record
- broadcast ephemeris evaluation, つまり satellite position, velocity, and clock
- LNAV subframe and word generation

`klingsor-nav` は provider, `WaveformSynthesizer`, runtime signal inventory, output, CLI config shape を所有しない.
`klingsor-nav` は `SignalBlockState` を生成しない.
`SignalBlockState` への変換は provider の責務である.

## `klingsor-waveform`

`klingsor-waveform` は ideal waveform synthesis を担当する.

`klingsor-waveform` に置く概念は次である.

- `WaveformSynthesizer`
- L1 C/A code generation
- L1 C/A block synthesis
- signal code dispatch
- GPS/QZSS assignment handling
- nominal signal parameter catalog / lookup
- `CodeSynthesisInputProvider`

`klingsor-waveform` は `RuntimeScenario`, `RuntimeSignalEntry`, `ProviderTopology`, `SignalBlockStateProvider`, CLI config shape, output backend を所有しない.

## `klingsor-engine`

`klingsor-engine` は run loop と system composition を担当する.

`klingsor-engine` に置く概念は次である.

- `RuntimeSignalId`
- `RuntimeSignalEntry`
- dense layout
- `RuntimeScenario`
- `ProviderTopology`
- `ProviderSignalEntry`
- `SignalBlockStateProviderSpec`
- `SignalBlockStateProvider`
- `ExplicitProviderSpec`
- `ExplicitInitialStateEntry`
- `ExplicitSignalBlockStateProvider`
- signal composition
- effects
- observe
- output implementation

output implementation は codec, packetization, transport の責務を内部で分ける.
current scope では output を独立 crate にしない.

## `klingsor-cli`

`klingsor-cli` は thin entry point である.

`klingsor-cli` の責務は次である.

- CLI argument parsing
- file config loading
- validation
- normalization
- `RuntimeScenario` construction
- `RuntimeSignalId` assignment
- `ProviderTopology` construction
- output validation
- engine startup

`klingsor-cli` は block loop, waveform algorithm, provider execution, effects implementation, output backend implementation を所有しない.

## Boundary Constraints

`klingsor-waveform` は `SignalSpec` と `SignalBlockState` だけを受け取り, `RuntimeSignalEntry` 全体を受け取らない.

`klingsor-engine` は `SignalCode` ごとの synth implementation を直接分岐しない.

`klingsor-domain` は engine-facing runtime model を読まない.

`klingsor-cli` は user-facing config model と engine-facing runtime model の変換を担当するが, hot path の orchestration は持たない.
