# State Model

この文書は time-varying receive state と provider boundary を定義する.

この文書は static signal identity, runtime signal inventory, waveform synthesis, output contract を再定義しない.

## Signal Block State

`SignalBlockState` は signal ごとの block 粒度 receive state である.

```rust
pub struct SignalBlockState {
    pub doppler_hz: f64,
    pub code_phase_chips: f64,
    pub carrier_phase_cycles: f64,
    pub amplitude: f32,
}
```

`SignalBlockState` は time-varying state である.
`SignalSpec` や `RuntimeSignalEntry` へ入れない.

`SignalBlockState` は generic core で意味が保たれる field だけを持つ.
signal-code-specific detail は signal synthesis model の責務である.

次は `SignalBlockState` に入れない.

- data bit
- pilot/data distinction
- secondary code
- waveform family 固有の補助 state

## Provider Boundary

time-varying receive state は `SignalBlockStateProvider` が block ごとに供給する.

`SignalBlockStateProvider` は live object である.
`SignalBlockStateProvider` は waveform synthesis を行わない.

`SignalBlockState` へ送信時刻を入れず generic RF receive state のまま保つため, `SignalBlockStateProvider` は `BlockEpoch` に対して dense order の `SignalBlockState` と並列に per-signal SV transmission timing (`Option<GpstTime>`) も供給する (`BroadcastEphemeris` は $t_{\mathrm{sv,L1}}$, `Explicit` は `None`).
これにより `CodeSynthesisInputProvider` は幾何計算を重複させずに LNAV ビット位置を解決できる.
両出力の要素数は `ProviderTopology.signals` の長さと一致しなければならず, 不一致は explicit error とする.
2 つの mutable slice で受けるか参照ラッパ構造体で束ねるかといった具体的な Rust signature は実装側で決める.

provider family には explicit input, physical simulation, scripted state generation, interactive control などがあり得る.
current scope では explicitly specified input に基づく provider family を `Explicit` と呼ぶ.
測位可能な IQ 生成に使う broadcast navigation source 由来の provider family を `BroadcastEphemeris` と呼ぶ.

## Provider Topology

`ProviderTopology` は provider construction に使う topology である.
`ProviderTopology` は live provider ではない.

```rust
pub struct ProviderSignalEntry {
    pub id: RuntimeSignalId,
    pub spec: SignalSpec,
}

pub struct ProviderTopology {
    pub signals: Vec<ProviderSignalEntry>,
}
```

`ProviderTopology` は runtime signal inventory に基づいて構築する.
`ProviderTopology` は provider-family-specific 初期条件を持たない.

`ProviderSignalEntry` は provider construction 用の entry であり, current mutable state を持たない.

## Provider Specification

provider spec は live provider をどう構築するかを表す declarative specification である.
provider spec は mutable runtime state を持たない.

current scope の provider family は `Explicit` と `BroadcastEphemeris` である.

```rust
pub enum SignalBlockStateProviderSpec {
    Explicit(ExplicitProviderSpec),
    BroadcastEphemeris(BroadcastEphemerisProviderSpec),
}

pub struct ExplicitProviderSpec {
    pub states: Vec<ExplicitInitialStateEntry>,
}

pub struct ExplicitInitialStateEntry {
    pub id: RuntimeSignalId,
    pub initial_block_state: SignalBlockState,
}

pub struct BroadcastEphemerisProviderSpec {
    pub receiver: ReceiverSpec,
    pub navigation_data: Arc<BroadcastNavigationData>,
}

pub struct ReceiverSpec {
    // Fixed receiver coordinate in the `Ecef` boundary frame.
    // Field representation is defined by implementation.
}
```

`ExplicitInitialStateEntry` は explicit provider の初期条件 entry である.
`ExplicitInitialStateEntry.initial_block_state` は provider 初期条件であり, `RuntimeSignalEntry` や `ProviderTopology` に複製しない.

## Broadcast Ephemeris Provider

`BroadcastEphemerisSignalBlockStateProvider` は broadcast navigation source と fixed receiver coordinate から block ごとの `SignalBlockState` を計算する provider である.

`BroadcastEphemerisSignalBlockStateProvider` は construction 時に次を受け取る.

- `ProviderTopology`
- `BroadcastEphemerisProviderSpec`
- scenario start time
- `BlockSpec`
- `RfChannelSpec` (carrier phase の IF 項に使う)
- `EarthOrientationSpec`
- run の block 数 (run 全体で有効な放送暦があることの検査に使う)

この provider は次を計算してよい.

- ephemeris selection
- satellite clock correction
- satellite position and velocity
- geometric range and range rate
- Doppler
- code phase
- carrier phase
- amplitude

geometric range and range rate は frame model の geometry computation に従い, canonical frame `Inertial` で計算する.
`ReceiverSpec` の `Ecef` coordinate は frame model の Earth orientation で `Inertial` へ変換する.
ephemeris selection, satellite clock, $T_{GD}$, and block-average Doppler の契約は `navigation_data_model.md` に従う.

block の `SignalBlockState` は `BlockEpoch` だけで決まり, それまでに供給した block やその順序に依存しない.

current scope の `amplitude` は, 衛星が block 先頭で受信点の地平線以上にあれば全 signal 共通の `1 / (topology の signal 数)`, 地平線下なら `0.0` とする.
これにより composite の I/Q は full scale `1.0` を超えない.
地平線は WGS84 楕円体の法線に垂直な面とする.

実行を止めない条件 (`svh != 0`, $T_{GD}$ の欠損, run の先頭または最終 block で地平線下) は construction 時に run 全体について調べ, provider が警告の値として保持し, 実行結果とともに返す.

この provider は waveform synthesis を行わない.
この provider は LNAV word layout や data bit modulation を所有しない.
LNAV data bit generation は signal synthesis model 側の code-specific input で扱う.

first implementation may assume static receiver, zero receiver clock bias, zero receiver clock drift, no atmospheric delay, no multipath, and no frontend non-idealities.
These assumptions must be explicit runtime or validation assumptions, not silent fallback.

## Explicit Provider

`ExplicitSignalBlockStateProvider` は `SignalBlockStateProvider` の concrete provider である.

`ExplicitSignalBlockStateProvider` は construction 時に次を受け取る.

- `ProviderTopology`
- `ExplicitProviderSpec`

current scope では, `ExplicitSignalBlockStateProvider` は signal ごとに指定された `SignalBlockState` を block ごとに返してよい.
将来 interactive control を追加する場合でも, update key は `RuntimeSignalId` とする.

## Validation Rules

`ExplicitProviderSpec` は `ProviderTopology` と照合される.

current scope では, explicit initial state は runtime signal inventory の全 signal に対して必須である.
次は validation error とする.

- 欠落した explicit initial state
- 余剰の explicit initial state
- 重複した explicit initial state
- 不明な `RuntimeSignalId` を参照する explicit initial state

`ProviderTopology` の signal order は provider output の dense order と一致する.
ただし, dense order は semantic identity ではない.

## Future Provider Families

full physical simulation や scripted state generation は, `SignalBlockStateProvider` の provider family として追加する.

`BroadcastEphemeris` は current scope の limited provider family であり, full physical simulation model ではない.
scripted provider は block sequence に基づく scripted state を供給してよい.

いずれの場合も, waveform synthesis は provider family を知らない.
