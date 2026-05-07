# Runtime Binding

この文書は engine assembly と block-loop binding を定義する.

architecture concept の意味は `../architecture/` が定義する.
この文書は implementation がそれらをどう接続するかを定義する.

## Runtime Assembly

`klingsor-cli` は validated config から `RuntimeScenario` を構築し, `klingsor-engine` に渡す.

runtime assembly order は次である.

1. scenario start time を構築する.
2. `BlockSpec` を構築する.
3. receiver coordinate を normalize する.
4. RINEX Navigation source を normalize する.
5. `SignalConfig` を `SignalSpec` へ normalize する.
6. deterministic order で `RuntimeSignalId` を採番する.
7. `RuntimeSignalEntry` の vector を構築する.
8. `SignalBlockStateProviderSpec` を構築する.
9. navigation data bit generation spec を構築する.
10. `OutputSpec` を構築する.
11. effects parameter を runtime parameter として構築する.
12. `RuntimeScenario` を構築する.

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

`BroadcastEphemerisSignalBlockStateProvider` construction は次である.

1. `ProviderTopology` を受け取る.
2. `BroadcastEphemerisProviderSpec` を受け取る.
3. scenario start time and `BlockSpec` を受け取る.
4. RINEX Navigation source を normalized broadcast navigation records へ変換する.
5. provider topology の signal に対して supported navigation data が存在することを検査する.
6. run start に必要な ephemeris selection state を構築する.

unsupported constellation, unsupported signal code, missing broadcast navigation record, unhealthy satellite policy violation, and non-finite navigation value は explicit validation error とする.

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
5. block time and signal identity から code-specific synthesis input を取得する.
6. `WaveformSynthesizer::synthesize_block(spec, state, code_input, signal_out)` を呼ぶ.
7. `signal_out` を composite IQ block に加算する.
8. effects を composite IQ block に適用する.
9. codec が bytes に変換する.
10. packetization が output unit に区切る.
11. transport が output unit を送る.
12. observe event または snapshot を発行する.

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

output-backed runtime execution は `BlockLoopState` に file I/O を埋め込まない.

`BlockLoopState` は in-memory `Complex32` composite IQ block producer のままとする.
output runner は `BlockLoopState` から post-effects block を受け取り, codec, packetization, transport に渡す.

minimum output-backed runtime execution は次を満たす.

- provider path は `BroadcastEphemeris` を使う.
- signal synthesis は L1 C/A LNAV data bit simulation を使う.
- AWGN は使わない.
- observe event は出さない.
- output codec は PocketSDR `INT8X2` compatibility profile とする.
- transport は file とする.
- RF channel count は 1 とする.
- `.tag` sidecar は file output artifact として扱う.

PocketSDR compatibility validation order は次とする.

1. `.bin` byte-level fixture test.
2. `.tag` text fixture test.
3. PocketSDR Python reader level validation.
4. acquisition / tracking validation.
5. LNAV decode validation.
6. PVT validation.

`pocket_sdr.py` が 1 RF channel input を拒否する場合のみ, 2CH identical, second-channel blank, or PocketSDR patch を検討する.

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
- missing or unsupported RINEX Navigation record
- unsupported navigation message type
- LNAV word generation failure
- output sidecar write failure

silent fallback は使わない.
