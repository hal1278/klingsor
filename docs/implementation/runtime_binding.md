# Runtime Binding

この文書は engine assembly と block-loop binding を定義する.

architecture concept の意味は `../architecture/` が定義する.
この文書は implementation がそれらをどう接続するかを定義する.

## Runtime Assembly

`klingsor-cli` は validated config から `RuntimeScenario` を構築し, `klingsor-engine` に渡す.

runtime assembly order は次である.

1. scenario start time を構築する.
2. `BlockSpec` を構築する.
3. `RfChannelSpec` を構築する.
4. `EarthOrientationSpec` を構築する.
5. receiver coordinate を normalize する.
6. `klingsor-rinex` で RINEX Navigation source を `Arc<BroadcastNavigationData>` へ読み込み・正規化する.
7. `SignalConfig` を `SignalSpec` へ normalize する.
8. configured signal ごとに IF frequency が Nyquist range 内であることを検査する.
9. deterministic order で `RuntimeSignalId` を採番する.
10. `RuntimeSignalEntry` の vector を構築する.
11. `SignalBlockStateProviderSpec` を構築する.
12. navigation data bit generation spec を構築する.
13. `OutputSpec` を構築する.
14. effects parameter を runtime parameter として構築する.
15. `RuntimeScenario` を構築する.

`RuntimeSignalEntry` は current mutable state を持たない.
explicit initial state は `ExplicitProviderSpec` にだけ置く.

## Provider Construction

engine run start 時に `RuntimeScenario.signals` から `ProviderTopology` を構築する.

runtime signal inventory の uniqueness validation は `RuntimeScenario` construction で 1 回だけ行う.
`ProviderTopology` は validated inventory から構築し, 再検証しない.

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
2. `BroadcastEphemerisProviderSpec` (正規化済み `Arc<BroadcastNavigationData>` を含む) を受け取る.
3. scenario start time, `BlockSpec`, `RfChannelSpec`, `EarthOrientationSpec`, and run の block 数を受け取る.
4. provider topology の各 signal について, run の先頭から最終 block までの全 LNAV フレームに有効な放送暦があることを検査する.
5. 同じ走査で, 実行を止めない条件を signal ごとに警告として集める.

unsupported constellation, unsupported signal code, no eligible broadcast navigation record (対象衛星のレコード不在または全レコードが有効区間外), and non-finite navigation value は explicit validation error とする.
`sv_health != 0` の扱いは `../architecture/models/navigation_data_model.md` に従い, current scope では警告を出してそのまま軌道・時計評価および LNAV 符号化を行う.

## Code Synthesis Input Provider Construction

engine run start 時に `CodeSynthesisInputProvider` を 1 回構築する.

1. `RuntimeScenario.signals` から dense order の `SignalSpec` slice を作る.
2. `RuntimeScenario.navigation_message` (`NavigationMessageSpec::Broadcast(Arc<BroadcastNavigationData>)` 等) に基づいて `CodeSynthesisInputProvider` を構築する (`Explicit` provider と `NavigationMessageSpec::Broadcast` の組合せは構築時に explicit error とする).
3. 内部に信号ごとの現在 30 秒フレームキャッシュを持ち, `bit_signs` 領域を in-place 再利用して定常 block loop のヒープ確保を避ける.

`BroadcastEphemerisSignalBlockStateProvider` と `CodeSynthesisInputProvider` が同じ航法ソースを使う場合, `klingsor-cli` 等の呼び出し側が 1 回だけ正規化した `Arc<BroadcastNavigationData>` を両仕様へ渡して共有する (`klingsor-engine` 自体は RINEX I/O を行わない).

## Waveform Synthesizer Construction

engine run start 時に `WaveformSynthesizer::new(runtime.block_spec, runtime.rf_channel)` を 1 回呼ぶ.

`WaveformSynthesizer` は run 中に再利用する.
block ごとに fresh instance を作る前提にしない.

`WaveformSynthesizer` は active signal set, runtime signal inventory, provider topology を所有しない.

## Buffers

engine は hot path allocation を避けるため, run start 時に reusable buffers を用意する.

minimum buffers は次である.

- provider output 用の `Vec<SignalBlockState>`
- provider transmission timing 用の `Vec<Option<GpstTime>>`
- code-specific synthesis input 用の `Vec<CodeSynthesisInput>` (in-place 再利用)
- per-signal synthesis output 用の `Vec<Complex32>`
- composite IQ block 用の `Vec<Complex32>`
- output packet buffer

`Vec<SignalBlockState>`, `Vec<Option<GpstTime>>`, and `Vec<CodeSynthesisInput>` の order は `ProviderTopology.signals` と一致する.
`RuntimeSignalId` を dense array index として使わない.

## Block Loop

block loop order は次である.

1. `BlockEpoch` を構築する.
2. `SignalBlockStateProvider` で `states` と `tx_times` を埋める.
3. `CodeSynthesisInputProvider::fill_block_inputs(epoch, states, tx_times, inputs)` を呼ぶ.
4. composite IQ block を clear する.
5. `RuntimeSignalEntry`, dense-order `SignalBlockState`, and dense-order code-specific synthesis input を組にする.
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

各 sample は `gain * composite + noise` とする. `gain` は線形の振幅倍率であり, noise には掛けない.
AWGN の sigma は I と Q の各 component の標準偏差であり, internal IQ の full scale `1.0` を単位とする.
effects の既定は適用なしであり, その場合の sample は bit 単位で変わらない.

AWGN は absolute sample index と seed から deterministic に決まる contract を守る.
block boundary と packet boundary が変わっても, 同じ absolute sample index の noise value は同一である.
absolute sample index は run の先頭 sample を 0 とし, scenario の開始時刻には依存しない.

noise は seed を little-endian で先頭に置き残りを 0 とした key の ChaCha8 keystream から, sample `n` が 32-bit word `2n` と `2n + 1` を使い, Box-Muller 変換で作る.
sample あたりの消費数が固定なので, 任意の sample へ直接 seek できる.
変換は実行環境の math library を使うため, 異なる platform 間の bit 一致は保証しない.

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
- `.tag` の `F_LO` は `RuntimeScenario.rf_channel` から出力する.

PocketSDR compatibility validation order は次とする.

1. `.bin` byte-level fixture test.
2. `.tag` text fixture test.
3. PocketSDR Python reader level validation.
4. acquisition / tracking validation.
5. LNAV decode validation.
6. PVT validation.

PocketSDR の `INT8X2` は 1 RF channel format であるため, 2CH identical や second-channel blank の compatibility mode は導入しない.

## Reference Implementation Validation

independent reference implementation として MRTKLIB を使う.
RTKLIB は reference として使わない.

MRTKLIB は validation 用の test oracle であり, workspace crate の build dependency や runtime dependency にしない.
`cargo test` は MRTKLIB の build や link を要求しない.

MRTKLIB を使う validation は次である.

- satellite position and clock: MRTKLIB `eph2pos` で計算した値を fixture として保存し, Rust test は fixture と比較する.
- geometric range and range rate: MRTKLIB `geodist` から計算した値を fixture として保存し, Rust test は fixture と比較する. 比較方法と許容誤差は frame model に従う.
- RINEX Navigation normalization: MRTKLIB の RINEX reader が読んだ ephemeris を fixture として保存し, RINEX 3.0x と 4.0x の normalization 結果と比較する.
- LNAV word and parity: simulator が生成した subframe を MRTKLIB `decode_word` で parity check する.
- LNAV content: simulator が生成した subframe を MRTKLIB `decode_frame` で decode し, source RINEX Navigation record と比較する.

fixture を生成する tool と LNAV round-trip validation tool は `tools/` 配下に置く.
これらの script は共通の MRTKLIB commit を固定し, その commit だけを repo 外の cache へ shallow fetch して再利用する. 既存の checkout を指定することもでき, いずれの場合も clean かつ固定 commit であることを検査する.
fixture には生成に使った MRTKLIB version を記録する.
LNAV round-trip validation は fixture を残さず, encoder の出力をその場で decode して RINEX record と比較する (`tools/lnav-roundtrip/run.sh`). encoder を変更したときに手動で実行する.

LNAV の独立した最終確認は PocketSDR `pocket_trk` の navigation data decode で行う.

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
