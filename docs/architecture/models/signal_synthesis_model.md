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

pub enum L1CaSynthesisInput {
    Constant(f32),
    LnavBits {
        initial_code_epoch_in_bit: u8, // 0..20
        bit_signs: Vec<f32>,
    },
}
```

`WaveformSynthesizer` は run-level の `BlockSpec` と `RfChannelSpec` を保持する.

## Code Synthesis Input Provider

`CodeSynthesisInputProvider` は block ごとに code-specific synthesis input を供給する live object である.

構築時には dense order の `signals: &[SignalSpec]`, 任意の共有 `BroadcastNavigationData`, および `BlockSpec` を受け取り, どの signal にどの code-specific synthesis input が必要かを内部で解決する.
`CodeSynthesisInputProvider` は `RuntimeSignalEntry` や `ProviderTopology` を受け取らない.
engine は `CodeSynthesisInputProvider` と input buffer を所有し, block ごとに `BlockEpoch`, dense order の `SignalBlockState` slice, dense order の `tx_times` (`Option<GpstTime>`) slice を渡して `out` (`CodeSynthesisInput` slice) を更新させる.
engine は code-specific synthesis input の内容を解釈しない.

navigation message の内容, つまり LNAV subframe and word の生成および ephemeris selection の契約は `navigation_data_model.md` が所有する.
`CodeSynthesisInputProvider` は `SignalBlockState` と各信号の SV transmission timing (`tx_times` の対応要素) から, 該当 block が覆う連続 LNAV ビット符号列 (浮動小数点境界での配列外を防ぐための上限側 1 ビットの安全余裕を含む) を `out` へ in-place で詰める.
`code_phase_chips` と `tx_times` の対応要素は同一時刻を表さなければならない.
コードエポック境界の近傍では丸めにより両者が境界の異なる側に落ち得るため, `code_phase_chips` を正とし, これと最も近くなるコードエポックを `tx_times` から選ぶ.
選んだエポックで残る差が 0.001 chip (約 1 ns) を超える場合は丸めではなく不整合とみなし, explicit error とする.
余裕の 1 ビットだけが生成できない 30 秒フレーム (有効な放送暦がない場合等) に属するときは, そのビットを補わずに省く. block 内のビットを生成できない場合は explicit error とする.
信号ごとの現在 30 秒フレームキャッシュと `bit_signs` 領域の再利用により, 定常 block loop でヒープ確保を行わない.

`NavigationMessageSpec::None` の run (`Explicit` またはデータなし幾何テストの `BroadcastEphemeris`) では, data bit を固定した input (`+1.0`) を供給する.
`NavigationMessageSpec::Broadcast` などで航法メッセージ生成が有効であるにもかかわらず, 該当信号の `tx_times` 要素が `None` の場合 (`Explicit` provider との組合せ等) は explicit error とする.

`CodeSynthesisInputProvider` は block ごとに input を差し替えられる boundary である.
将来の navigation message 差し替え, data bit error injection, interactive control は, この provider の variant として追加する.
`WaveformSynthesizer` の API は変更しない.

`CodeSynthesisInputProvider` は waveform synthesis を行わない.
`states.len()`, `tx_times.len()`, and `out.len()` はいずれも `signals.len()` (dense signal order) と一致しなければならない.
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
1 block が 20 ms の LNAV bit boundary (および 6 s subframe / 30 s frame boundary) をまたぐ場合でも, block 全体に単一 data bit を仮定しない.
PRN chip index と LNAV data bit index は同一の連続コードチップカウンタ (コードドップラー込み) から導出し, コードエポック境界とビット境界の乖離を防ぐ.
`initial_code_epoch_in_bit` が `0..20` の範囲外の場合, または `bit_signs` が block の最終 sample まで覆わない場合は synthesis error とする.
`CodeSynthesisInputProvider` はブロック上限の境界丸めに対応できるよう 1 ビットの余裕 (生成できる場合) を含めて連続ビット列を供給する.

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
