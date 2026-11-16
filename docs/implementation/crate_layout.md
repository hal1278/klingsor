# Crate Layout

この文書は crate/module/file placement を定義する.

architecture-level crate responsibility は `../architecture/crate_mapping.md` が定義する.
この文書はその責務を physical layout へ適用する.

## Workspace Members

workspace member は次の path に置く.

```text
crates/klingsor-domain
crates/klingsor-nav
crates/klingsor-waveform
crates/klingsor-engine
crates/klingsor-cli
```

dependency direction は `../architecture/crate_mapping.md` に従う.

## `klingsor-domain`

`klingsor-domain` の file layout は次とする.

```text
crates/klingsor-domain/
  Cargo.toml
  src/
    lib.rs
    time.rs
    block.rs
    rf_channel.rs
    signal.rs
```

module responsibility は次である.

- `time.rs`: `GpstTime`, `GpstDuration`
- `block.rs`: `SampleRateHz`, `BlockSpec`, `BlockEpoch`
- `rf_channel.rs`: `RfChannelSpec`
- `signal.rs`: `Constellation`, `SatelliteId`, `SignalCode`, `SignalSpec`, `SignalBlockState`
- `lib.rs`: public re-export と crate-level documentation

`klingsor-domain` は provider implementation, waveform implementation, runtime orchestration, output backend, CLI config type を置かない.

## `klingsor-nav`

`klingsor-nav` の file layout は次とする.

```text
crates/klingsor-nav/
  Cargo.toml
  src/
    lib.rs
    frame.rs
    earth_orientation.rs
    time_scale.rs
    geometry.rs
    rinex.rs
    broadcast.rs
    lnav.rs
```

module responsibility は次である.

- `frame.rs`: `Inertial`, `Ecef` など frame-tagged position and velocity
- `earth_orientation.rs`: `EarthOrientationSpec` and frame conversion
- `time_scale.rs`: GPST から他 time scale への変換
- `geometry.rs`: light-time equation, geometric range, and range rate
- `rinex.rs`: RINEX Navigation parsing and normalization
- `broadcast.rs`: `BroadcastNavigationData`, normalized broadcast navigation record, broadcast ephemeris evaluation
- `lnav.rs`: LNAV subframe and word generation
- `lib.rs`: public re-export と crate-level documentation

frame 間変換は `earth_orientation.rs` だけが実装する.

## `klingsor-waveform`

`klingsor-waveform` の file layout は次とする.

```text
crates/klingsor-waveform/
  Cargo.toml
  src/
    lib.rs
    catalog.rs
    input_provider.rs
    l1ca/
      mod.rs
      assignment.rs
      code.rs
      synth.rs
```

module responsibility は次である.

- `lib.rs`: `WaveformSynthesizer` の public surface
- `catalog.rs`: nominal signal parameter lookup
- `input_provider.rs`: `CodeSynthesisInputProvider`
- `l1ca/assignment.rs`: GPS/QZSS L1 C/A assignment
- `l1ca/code.rs`: C/A code generation
- `l1ca/synth.rs`: L1 C/A block synthesis
- `l1ca/mod.rs`: L1 C/A internal module boundary

`klingsor-waveform` は `klingsor-engine` に依存しない.
`klingsor-waveform` は `RuntimeScenario`, `RuntimeSignalEntry`, `ProviderTopology`, provider spec, CLI config type, output backend を置かない.

## `klingsor-engine`

`klingsor-engine` の file layout は次とする.

```text
crates/klingsor-engine/
  Cargo.toml
  src/
    lib.rs
    runtime.rs
    topology.rs
    state_provider.rs
    run.rs
    effects/
      mod.rs
      awgn.rs
      gain.rs
    output/
      mod.rs
      codec.rs
      packetization.rs
      transport.rs
    observe.rs
```

module responsibility は次である.

- `runtime.rs`: `RuntimeSignalId`, `RuntimeSignalEntry`, `RuntimeScenario`
- `topology.rs`: `ProviderSignalEntry`, `ProviderTopology`
- `state_provider.rs`: `SignalBlockStateProviderSpec`, `SignalBlockStateProvider`, `ExplicitProviderSpec`, `ExplicitInitialStateEntry`, `ExplicitSignalBlockStateProvider`
- `run.rs`: engine run loop and runtime assembly
- `effects/awgn.rs`: deterministic AWGN
- `effects/gain.rs`: gain effect
- `output/codec.rs`: `OutputCodecSpec` implementation
- `output/packetization.rs`: packet boundary handling
- `output/transport.rs`: file/TCP transport implementation
- `observe.rs`: block-level event/snapshot boundary
- `lib.rs`: public engine API and re-exports needed by `klingsor-cli`

`ProviderTopology` は runtime signal order を保持する.
`ExplicitSignalBlockStateProvider` は construction 中に private `RuntimeSignalId` to dense index map を構築してよい.
private map は implementation detail であり, semantic identity ではない.

## `klingsor-cli`

`klingsor-cli` の file layout は次とする.

```text
crates/klingsor-cli/
  Cargo.toml
  src/
    main.rs
    lib.rs
    config.rs
    commands.rs
```

module responsibility は次である.

- `main.rs`: process entry point
- `lib.rs`: command wiring reusable by integration tests
- `config.rs`: `FileConfig`, validation, normalization
- `commands.rs`: `run`, `validate`, `describe`

`klingsor-cli` は block loop, waveform algorithm, provider execution, effects implementation, output backend implementation を置かない.

## Public Surface

crate public surface は必要最小限にする.

`klingsor-cli` から直接必要な runtime construction type は `klingsor-engine` から公開してよい.
`klingsor-waveform` の internal L1 C/A module は public API にしない.
`klingsor-engine` の output internals は, test に必要な unit boundary を除き crate private に保つ.
