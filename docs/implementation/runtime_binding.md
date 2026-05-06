# Runtime Binding

この文書は engine assembly と block-loop binding を定義する.

architecture concept の意味は `../architecture/` が定義する.
この文書は implementation がそれらをどう接続するかを定義する.

## Runtime Assembly

`klingsor-cli` は validated config から `RuntimeScenario` を構築し, `klingsor-engine` に渡す.

runtime assembly order は次である.

1. `BlockSpec` を構築する.
2. `SignalConfig` を `SignalSpec` へ normalize する.
3. deterministic order で `RuntimeSignalId` を採番する.
4. `RuntimeSignalEntry` の vector を構築する.
5. `ExplicitProviderSpec` を構築する.
6. `OutputSpec` を構築する.
7. effects parameter を runtime parameter として構築する.
8. `RuntimeScenario` を構築する.

`RuntimeSignalEntry` は current mutable state を持たない.
explicit initial state は `ExplicitProviderSpec` にだけ置く.

## Provider Construction

engine run start 時に `RuntimeScenario.signals` から `ProviderTopology` を構築する.

`ProviderTopology.signals` は runtime signal inventory と同じ deterministic order を持つ.

`ExplicitSignalBlockStateProvider` construction は次である.

1. `ProviderTopology` を受け取る.
2. `ExplicitProviderSpec` を受け取る.
3. `RuntimeSignalId` coverage を検査する.
4. private `RuntimeSignalId` to dense index map を構築する.
5. dense order に対応する initial `SignalBlockState` storage を構築する.

private dense index map は provider 内部の lookup table である.
semantic identity として外へ出さない.

## Waveform Synthesizer Construction

engine run start 時に `WaveformSynthesizer::new(runtime.block_spec)` を 1 回呼ぶ.

`WaveformSynthesizer` は run 中に再利用する.
block ごとに fresh instance を作る前提にしない.

`WaveformSynthesizer` は active signal set, runtime signal inventory, provider topology を所有しない.

## Buffers

engine は hot path allocation を避けるため, run start 時に reusable buffers を用意する.

minimum buffers は次である.

- provider output 用の `Vec<SignalBlockState>`
- per-signal synthesis output 用の `Vec<Complex32>`
- composite IQ block 用の `Vec<Complex32>`
- output packet buffer

`Vec<SignalBlockState>` の order は `ProviderTopology.signals` と一致する.
`RuntimeSignalId` を dense array index として使わない.

## Block Loop

block loop order は次である.

1. `BlockEpoch` を構築する.
2. `SignalBlockStateProvider::fill_block_states(epoch, states)` を呼ぶ.
3. composite IQ block を clear する.
4. `RuntimeSignalEntry` と dense-order `SignalBlockState` を pair にする.
5. `WaveformSynthesizer::synthesize_block(spec, state, signal_out)` を呼ぶ.
6. `signal_out` を composite IQ block に加算する.
7. effects を composite IQ block に適用する.
8. codec が bytes に変換する.
9. packetization が output unit に区切る.
10. transport が output unit を送る.
11. observe event または snapshot を発行する.

engine は signal code ごとの synth implementation を直接分岐しない.
engine は config model を block loop に持ち込まない.

## Effects Binding

effects は waveform synthesis 後, output codec 前に適用する.

AWGN は absolute sample index と seed から deterministic に決まる contract を守る.
block boundary と packet boundary が変わっても, 同じ absolute sample index の noise value は同一である.

## Output Binding

output は codec, packetization, transport の順に適用する.

`PacketizationSpec.packet_samples` は validation 済みであり, `BlockSpec.block_samples` の正の整数倍である.

codec implementation は packetization や transport の種類で contract を変えない.
transport implementation は byte stream または frame を外部へ送るだけであり, sample value を変更しない.

## Observe Binding

observe は block-level event または snapshot を扱う.

minimum events は次である.

- run start
- run end
- block start
- block complete
- signal state snapshot
- output frame emitted

observe は provider object, synthesizer scratch, transport buffer への mutable access を公開しない.
per-sample callback は current scope 外である.

## Error Handling

known failure condition は explicit error として返す.

minimum error cases は次である.

- provider spec coverage mismatch
- provider output buffer length mismatch
- waveform output buffer length mismatch
- invalid packetization
- transport open failure
- transport write failure
- non-finite config numeric value

silent fallback は使わない.
