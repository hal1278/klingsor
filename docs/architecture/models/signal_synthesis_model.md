# Signal Synthesis Model

この文書は waveform synthesis と signal-code dispatch の責務を定義する.

この文書は provider, runtime scenario, output, config schema を再定義しない.

## Responsibility

signal synthesis model は ideal waveform synthesis を担当する.

主な責務は次である.

- `SignalSpec`, `SignalBlockState`, and code-specific synthesis input から signal ごとの IQ block を生成する.
- `SignalCode` ごとの dispatch を閉じ込める.
- constellation-specific assignment を解決する.
- nominal signal parameter catalog を参照する.
- signal-code-specific algorithm を所有する.

engine は signal code ごとの algorithm detail を知らない.
provider は waveform synthesis を行わない.

## Waveform Synthesizer

`WaveformSynthesizer` は signal synthesis の live object である.

```rust
pub struct WaveformSynthesizer {
    block_spec: BlockSpec,
    rf_channel: RfChannelSpec,
}

impl WaveformSynthesizer {
    pub fn new(block_spec: BlockSpec, rf_channel: RfChannelSpec) -> Self;

    pub fn synthesize_block(
        &mut self,
        spec: &SignalSpec,
        state: &SignalBlockState,
        code_input: &CodeSynthesisInput,
        out: &mut [num_complex::Complex32],
    ) -> anyhow::Result<()>;
}

pub enum CodeSynthesisInput {
    L1Ca(L1CaSynthesisInput),
}

pub struct L1CaSynthesisInput {
    // Supplies LNAV data sign as a function of absolute sample index or segment.
}
```

`WaveformSynthesizer` は run-level の `BlockSpec` と `RfChannelSpec` を保持する.

## Code Synthesis Input Provider

`CodeSynthesisInputProvider` は block ごとに code-specific synthesis input を供給する live object である.

```rust
impl CodeSynthesisInputProvider {
    pub fn new(
        signals: &[SignalSpec],
        navigation_data: Option<&BroadcastNavigationData>,
        start_time: GpstTime,
        block_spec: BlockSpec,
    ) -> anyhow::Result<Self>;

    pub fn fill_block_inputs(
        &mut self,
        epoch: BlockEpoch,
        out: &mut [CodeSynthesisInput],
    ) -> anyhow::Result<()>;
}
```

`signals` の順序は runtime signal inventory の dense order と一致する.
`CodeSynthesisInputProvider` は `RuntimeSignalEntry` や `ProviderTopology` を受け取らない.

どの signal にどの code-specific synthesis input が必要かは, construction 時に `CodeSynthesisInputProvider` 内で解決する.
engine は `CodeSynthesisInputProvider` と input buffer を所有し, block ごとに呼ぶ.
engine は code-specific synthesis input の内容を解釈しない.

navigation message の内容, つまり LNAV subframe and word の生成は navigation data の責務である.
`CodeSynthesisInputProvider` は navigation message bit を signal ごとの synthesis input へ対応付ける.
`BroadcastNavigationData` は navigation data が定義する normalized broadcast navigation record の集合である.

`navigation_data` が無い run は synthetic waveform test であり, data bit を固定した input を供給する.
measurement-capable scenario では `navigation_data` を必須とする.

`CodeSynthesisInputProvider` は block ごとに input を差し替えられる boundary である.
将来の navigation message 差し替え, data bit error injection, interactive control は, この provider の variant として追加する.
`WaveformSynthesizer` の API は変更しない.

`CodeSynthesisInputProvider` は waveform synthesis を行わない.
`out.len()` は `block_spec.block_samples` と一致しなければならない.
一致しない場合は error とする.

## IF Carrier

`WaveformSynthesizer` は RF frequency の carrier を直接 sample しない.
signal ごとの carrier frequency は次で定義する.

```text
carrier_hz = (nominal signal frequency - rf_channel.lo_frequency_hz) + SignalBlockState.doppler_hz
```

IF frequency の定義は execution model の `RfChannelSpec` に従う.

complex IQ sampling では `|carrier_hz| < sample_rate_hz / 2` でなければならない.
違反は aliasing として silent に扱わず, synthesis error とする.

current scope の internal IQ representation は `Complex32` とする.
sample type 可変性を public API 全体へ型パラメータとして持ち込まない.

## Allowed Internal State

`WaveformSynthesizer` が保持してよいものは次に限る.

- `BlockSpec`
- `RfChannelSpec`
- signal-code dispatch
- nominal signal catalog への参照または lookup table
- immutable per-family constants
- 最小限の reusable scratch/cache

`WaveformSynthesizer` は次を所有しない.

- runtime signal inventory
- active signal set
- `ProviderTopology`
- `SignalBlockStateProvider`
- `RuntimeScenario`
- `RuntimeSignalId` から dense index への mapping
- `CodeSynthesisInputProvider`
- provider-derived evolving per-signal state
- RINEX Navigation file parser state

`WaveformSynthesizer` は code phase, carrier phase, Doppler, amplitude を内部の evolving per-signal state として保持しない.
これらは block ごとに `SignalBlockState` として渡される.

## Dispatch Boundary

`SignalCode` ごとの差異は `WaveformSynthesizer` 内で dispatch する.

engine は `SignalCode` ごとの synth implementation を直接 `match` しない.
engine は `RuntimeSignalEntry` を分解し, `SignalSpec`, `SignalBlockState`, and `CodeSynthesisInputProvider` が供給した code-specific synthesis input を `WaveformSynthesizer` へ渡す.
engine は signal code ごとの waveform algorithm detail を直接実装しない.

current scope の synthesis target は `SignalCode::L1CA` である.
GPS L1 C/A と QZSS L1 C/A は同じ signal code implementation で扱い, constellation-specific assignment は synthesis model 内で解決する.

## Generic Core Boundary

generic core には, signal code をまたいで意味が保たれる state だけを置く.

L1 C/A の data sign は current scope では LNAV data bit simulation によって決まる.
public generic `SignalBlockState` へ data bit を追加しない.

L1 C/A synthesis は block 内で data bit transition が起きる場合を扱う.
1 block が 20 ms の LNAV bit boundary をまたぐ場合でも, block 全体に単一 data bit を仮定しない.

LNAV data bit source は signal synthesis model 側の code-specific input である.
RINEX Navigation file の parsing and broadcast ephemeris normalization は signal synthesis model の責務ではない.

将来, pilot/data distinction, secondary code, code-specific runtime state が必要になった場合は, signal synthesis model の局所的な surface として追加する.
その場合でも, generic `SignalBlockState` へ signal-code-specific field を追加しない.

## Nominal Signal Parameters

nominal signal parameter catalog は signal synthesis model が所有する.

`SignalSpec` は `carrier_hz` や `code_rate_hz` を stored field として持たない.
`WaveformSynthesizer` または補助 lookup は `SignalSpec` から synthesis に必要な nominal parameter を解決する.

この lookup は `SignalCode` だけから導出できるとは限らない.
constellation, satellite assignment, frequency channel などを含む static identity を参照してよい.

## Hot Path Constraints

hot path では不要な抽象を避ける.

current scope では次を導入しない.

- dynamic plugin mechanism
- per-sample callback
- block loop 内の不要な allocation
- signal code 追加のための過剰な trait object
- active signal set を synthesizer が所有する構成
- per-sample callback for navigation bit lookup
