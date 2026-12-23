# Architecture Principles

この文書は, repo の architecture における最上位原則を定義する.

この文書は具体的な struct field, module path, crate layout, 実装順序を定義しない.
それらは対応する architecture model 文書または implementation 文書で扱う.

## Scope

この文書は, architecture 全体に共通する責務境界と判断基準を定義する.

この文書が扱うもの:

- static specification と time-varying state の分離
- state generation と signal synthesis の分離
- signal identity, runtime identity, dense index の分離
- config model と runtime model の分離
- output の責務分離
- block-based execution
- scenario time, receiver coordinate, and broadcast navigation source
- canonical coordinate frame
- hot path の単純性
- current non-goals

この文書が扱わないもの:

- crate/module/file layout
- 実装順序
- 個別 struct の完全な field 定義
- config schema の詳細
- 削除手順
- test matrix の詳細

## Non-dependence on implementation

この architecture は実装から導出しない.

実装のみに含まれる概念は, 必要性が確認され, architecture 上の責務境界に従って再定義された場合のみ文書化する.

## Static specification and time-varying state

static specification と time-varying state を分離する.

`SignalSpec` は static signal identity を表す.

`SignalBlockState` は block ごとの time-varying receive state を表す.

次のような時変量は `SignalSpec` に入れない.

- Doppler
- code phase
- carrier phase
- amplitude

static identity と receive state を同じ型に入れない.

## State is supplied by providers

time-varying state は provider が供給する.

`SignalBlockStateProvider` は block ごとに `SignalBlockState` を供給する live object である.

explicit input, interactive control, physical simulation, scripted state generation は provider family の違いとして扱う.

現時点で明示指定された入力に基づく provider family には `Explicit` を使う.
`Manual` は将来の interactive manual control 用に予約する.

時変量の流入点は provider であり, runtime signal inventory entry に時変量を直書きしない.

## Signal identity, runtime identity, and dense index

signal identity, runtime identity, dense index を分離する.

`SignalSpec` は static signal identity を表す.

`RuntimeSignalId` は run 内で安定した semantic identifier を表す.

dense index は hot path 上の配列, buffer, dense vector の位置を表す.

`Id` と `Index` を混同しない.

`RuntimeSignalId` を dense array index として扱わない.

dense index を stable semantic identifier として保存しない.

runtime signal inventory の要素は `RuntimeSignalEntry` とする.

`RuntimeSignalEntry` は run 内で処理対象となる configured signal の entry であり, current mutable state を持たない.

## State generation and signal synthesis

state generation と signal synthesis を分離する.

`SignalBlockStateProvider` は `SignalBlockState` を生成または供給する.

`WaveformSynthesizer` は `SignalSpec` と `SignalBlockState` から waveform/sample block を生成する.

`WaveformSynthesizer` は provider, config, runtime scenario, active signal inventory を所有しない.

`WaveformSynthesizer` は evolving per-signal state を保持しない.

`WaveformSynthesizer` が保持してよいものは, signal synthesis に必要な immutable constants, nominal parameter lookup, dispatch, 最小限の scratch/cache に限る.

## Generic core and waveform-specific details

generic core には, signal code をまたいで意味が保たれる情報だけを置く.

signal-code-specific detail は signal synthesis model 側に閉じる.

次のような signal-code-specific detail は generic state に入れない.

- data bit
- pilot/data distinction
- secondary code
- waveform family 固有の補助 state

L1 C/A の navigation data bit は signal synthesis 側の code-specific input として扱う.
`SignalBlockState` に data bit を追加しない.

将来 code-specific state が必要になった場合でも, まず signal synthesis model 側の局所的な surface として検討する.

## Signal-code dispatch

signal-code dispatch は signal synthesis 側に閉じる.

ここでの dispatch は waveform algorithm の選択を指す. 信号に対応する航法メッセージ種別と群遅延の解決は navigation data model が定義し, `klingsor-nav` が行う.

engine は `SignalCode` ごとの waveform algorithm detail を知らない.

engine は signal code ごとの synth implementation を直接 `match` しない.

engine は `SignalSpec` と `SignalBlockState` を `WaveformSynthesizer` へ渡し, signal-code-specific dispatch は `WaveformSynthesizer` 側で行う.

## Scenario time, receiver coordinate, and navigation source

測位可能な IQ 生成を current scope に含める.

minimum scope は次である.

- scenario start time
- fixed receiver coordinate
- GPS/QZSS L1 C/A
- RINEX Navigation file 由来の broadcast navigation data
- LNAV data bit simulation
- no AWGN
- file output

scenario start time は navigation message timing, ephemeris selection, and block time derivation の source of truth である.
receiver coordinate は code phase, carrier phase, Doppler, and visibility calculation の input である.

simulation 内部の canonical frame は地心慣性系とする.
ECEF は broadcast ephemeris, fixed receiver coordinate, environment, and reference validation の boundary representation とする.
frame and time scale の詳細は frame model が定義する.
RINEX Navigation file は broadcast ephemeris and clock parameters の source であり, raw navigation bit stream そのものとして扱わない.

broadcast navigation source から receive state を計算する責務は provider family に置く.
LNAV data bit generation は signal-code-specific synthesis input として扱う.
output codec, packetization, and transport は navigation data semantics を知らない.

## Config model and runtime model

user-facing config model と engine-facing runtime model は型として分離する.

`Config` suffix を持つ型は user-facing file/schema shape を表す.

`Spec` suffix を持つ型は validation / normalization 後の declarative specification を表す.

config file の shorthand, default, human-facing representation を hot path に持ち込まない.

validation, normalization, runtime identity assignment は config model から runtime model への変換時に行う.

## Output responsibility separation

output は次の責務に分離する.

- codec
- packetization
- transport

codec は internal sample representation から external byte representation への変換を扱う.

packetization は output unit への区切りを扱う.

transport は file, TCP など外部転送先を扱う.

file output と TCP output は transport の違いであり, codec contract と混同しない.

PocketSDR compatibility profile は general IQ format として扱わない.
first target は PocketSDR `INT8X2` compatibility profile である.

## Block-based execution

execution は block-based とする.

`BlockSpec` は run-level の discrete sample grid を表す.

`BlockSpec` は run 中不変である.

`BlockSpec.sample_rate_hz` は整数 Hz とする.

`BlockSpec.block_samples` は正の sample count とする.

block duration は `sample_rate_hz` と `block_samples` から導出される値であり, 別の source of truth として保持しない.

`BlockEpoch` は block sequence 上の位置を表す.

floating-point の time value を primary block position として使わない.

## Hot-path simplicity

hot path では不要な抽象を避ける.

少なくとも次は current scope では導入しない.

- per-sample callback
- dynamic plugin mechanism
- general event queue
- event-driven active-set update mechanism
- block loop 内の不要な allocation
- sample representation の可変性を public API 全体へ伝播させる generic design
- signal identity 解決のための block loop 内 map lookup

block loop は単純な data flow と dense layout に基づいて構成する.

ただし, dense layout は semantic identity ではない.

## Observability boundary

observe は raw mutable engine state の公開境界ではない.

observe は block-level event または snapshot の narrow boundary とする.

current scope では per-sample observability を導入しない.

provider 実体, synthesizer scratch, transport 内部 buffer への直接アクセスを observe surface にしない.

## Current non-goals

以下は current scope 外である.

- full physical simulation model beyond broadcast-ephemeris-derived static receiver simulation
- 3D environment の実装
- finer-than-block control
- event-driven active-set architecture
- advanced multipath
- atmospheric delay
- frontend non-idealities
- realtime stream output before first PocketSDR file compatibility validation
- RF TX before first PocketSDR file compatibility validation
- GUI 実装
- plugin / ABI stability
- multi-language documentation maintenance

これらは将来拡張を妨げないようにするが, current architecture surface へ不要な抽象として先取りしない.

## Decision priority

判断に迷う場合は, 次の優先順位で整合性を確認する.

- static specification と time-varying state を分離する.
- time-varying state は provider から供給する.
- signal identity, runtime identity, dense index を分離する.
- provider-family-specific 初期条件を runtime signal inventory や topology に混ぜない.
- signal synthesis は spec/state だけを見る.
- signal-code-specific detail を generic core に混ぜない.
- signal-code dispatch は signal synthesis 側に閉じる.
- block 粒度と hot path の単純さを守る.
