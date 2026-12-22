# Execution Model

この文書は block-based execution, runtime signal inventory, dense layout, block pipeline, effects placement, observe boundary を定義する.

この文書は static signal identity, time-varying receive state, waveform synthesis API, output codec contract を再定義しない.

## Block-Based Execution

execution は block-based とする.

`BlockSpec` は run-level の discrete sample grid を表す.
`BlockSpec` は run 開始時に確定し, run 中は不変である.

```rust
use core::num::{NonZeroU64, NonZeroUsize};

pub struct SampleRateHz(pub NonZeroU64);

pub struct BlockSpec {
    pub sample_rate_hz: SampleRateHz,
    pub block_samples: NonZeroUsize,
}

pub struct BlockEpoch {
    pub block_index: u64,
    pub first_sample_index: u64,
}

pub struct GpstTime {
    // 表現は implementation 側で決める.
}

pub struct GpstDuration {
    // 表現は implementation 側で決める.
}
```

`BlockSpec.sample_rate_hz` は整数 Hz とする.
`BlockSpec.block_samples` は正の sample count とする.

block duration は `sample_rate_hz` と `block_samples` から導出する.
別の source of truth として `block_duration` を保持しない.

`BlockEpoch` は block sequence 上の位置を表す.
`BlockEpoch.first_sample_index` は絶対 sample index であり, `block_index * block_spec.block_samples` と整合しなければならない.
floating-point の time value を primary block position として使わない.

## RF Channel

`RfChannelSpec` は run-level の output RF channel を表す.
`RfChannelSpec` は run 開始時に確定し, run 中は不変である.

```rust
pub struct RfChannelSpec {
    pub lo_frequency_hz: f64,
}
```

`RfChannelSpec.lo_frequency_hz` は generated complex IF samples の基準となる local oscillator frequency である.
finite かつ positive でなければならない.

`lo_frequency_hz` は利用者が明示指定する.
implementation は default value を補完しない.

signal ごとの IF frequency は `nominal signal frequency - lo_frequency_hz` と定義する.
この定義は PocketSDR が `.tag` の `F_LO` から IF frequency を導出する規則と一致する.

current scope の RF channel count は 1 とする.
同じ `RfChannelSpec` を waveform synthesis と output sidecar の両方が参照する.
別の source of truth として LO frequency を output 側に重複保持しない.

## Runtime Signal Inventory

runtime signal inventory は run 内で処理対象となる configured signal の manifest である.

```rust
pub struct RuntimeSignalId(pub u32);

pub struct RuntimeSignalEntry {
    pub id: RuntimeSignalId,
    pub spec: SignalSpec,
}
```

`RuntimeSignalEntry` は次だけを持つ.

- `id`: run 内で安定した semantic identifier
- `spec`: static signal identity

`RuntimeSignalEntry` は current mutable state を持たない.
provider-family-specific 初期条件も持たない.

current scope では, 1 つの runtime signal inventory 内で次を禁止する.

- `RuntimeSignalId` の重複
- `SignalSpec` の重複

`RuntimeSignalId` は dense array index ではない.
dense index は hot path 上の buffer, dense vector, state array の位置であり, semantic identity ではない.

## Runtime Scenario

`RuntimeScenario` は engine-facing runtime model である.

概念的には次を保持する.

```rust
pub struct RuntimeScenario {
    pub start_time: GpstTime,
    pub duration: GpstDuration,
    pub block_spec: BlockSpec,
    pub rf_channel: RfChannelSpec,
    pub earth_orientation: EarthOrientationSpec,
    pub signals: Vec<RuntimeSignalEntry>,
    pub state_provider: SignalBlockStateProviderSpec,
    pub navigation_message: NavigationMessageSpec,
    pub output: OutputSpec,
}
```

`RuntimeScenario.start_time` は scenario start time を表す.
`RuntimeScenario.duration` は run duration を表す.
duration validation は `BlockSpec` と同じ discrete sample grid を基準に行う.
block time は `start_time`, `BlockSpec`, and `BlockEpoch.first_sample_index` から導出する.

`RuntimeScenario.earth_orientation` は run 内で使う Earth orientation model である.
意味は frame model が定義する.

`RuntimeScenario.signals` は `RuntimeSignalId` 採番済みの runtime signal inventory である.
その順序は deterministic order として確定する.

`RuntimeScenario.state_provider` は live provider 実体ではない.
どの `SignalBlockStateProvider` をどう構築するかを表す declarative specification である.
live provider は run 開始時に `ProviderTopology` と provider-family-specific spec から構築する.

`RuntimeScenario.navigation_message` は waveform-specific navigation data bit generation に使う declarative specification である.
first target は GPS/QZSS L1 C/A LNAV data bit simulation である.
broadcast navigation data, ephemeris selection, LNAV message generation の契約は `navigation_data_model.md` が定義する.

user-facing config model と `RuntimeScenario` は型として分離する.
shorthand, default, human-facing representation は validation / normalization 後に runtime model へ変換する.

## Dense Layout

engine は runtime signal inventory から dense layout を構成してよい.

current scope では, `SignalBlockStateProvider` は runtime signal inventory の deterministic order に従って `SignalBlockState` array を埋めてよい.
不可視または非寄与の signal は `amplitude = 0.0` で表現してよい.

この制約は active signal set が run 中不変であることを要求しない.
将来 block-local active view を導入する場合も, persistent identity は `RuntimeSignalId` とする.

control/update path が必要な場合, 更新キーは raw dense position ではなく `RuntimeSignalId` とする.

## Block Pipeline

block ごとの data flow は次の順序を持つ.

1. engine が `BlockEpoch` を進める.
2. `SignalBlockStateProvider` が block の `SignalBlockState` と, 並列出力の per-signal SV transmission timing (`Option<GpstTime>`) を供給する.
3. `CodeSynthesisInputProvider` が `SignalBlockState` と transmission timing から block の code-specific synthesis input を dense order で供給する.
4. engine が `RuntimeSignalEntry.spec`, 対応する `SignalBlockState`, and 対応する code-specific synthesis input を `WaveformSynthesizer` に渡す.
5. `WaveformSynthesizer` が signal ごとの IQ block を生成する.
6. engine が複数 signal を composite IQ block へ合成する.
7. engine が effects を適用する.
8. output model が codec, packetization, transport の順に外部出力へ渡す.
9. observe boundary が block-level event または snapshot を発行する.

engine は signal code ごとの waveform algorithm detail を知らない.
engine は code-specific synthesis input の内容を解釈しない.
engine は LNAV bit layout を direct block-loop logic として実装しない.
engine は config file を hot path で解釈しない.

## Effects Placement

effects は engine の block pipeline 内で扱う.

current scope で扱う effects は次である.

- `gain`
- `awgn`

multipath, atmospheric delay, frontend non-idealities は current scope 外である.
Broadcast-ephemeris-derived geometric range and range rate for a fixed receiver are current scope.

AWGN の deterministic contract は absolute sample index を基準にする.
同一 signal timeline, seed, effect parameter に対して, block boundary や packet boundary が変わっても, 同じ absolute sample index の noise value は同一でなければならない.

AWGN の意味論を block boundary や packet boundary に依存した逐次 RNG 消費順へ結びつけない.

## Observe Boundary

observe は raw mutable engine state の公開境界ではない.

observe は block-level event または snapshot の narrow boundary とする.
current scope では少なくとも次を扱えればよい.

- run start
- run end
- block start
- block complete
- signal ごとの `SignalBlockState` snapshot
- output frame emitted

per-sample observability は current scope 外である.
provider 実体, synthesizer scratch, transport 内部 buffer への直接アクセスを observe surface にしない.
