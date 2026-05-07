# Implementation Criteria

この文書は completion criteria と validation matrix を定義する.

architecture concept の意味は `../architecture/` が定義する.
この文書は implementation が満たすべき checks を列挙する.

## Completion Criteria

implementation は次を満たす.

1. workspace member が `klingsor-domain`, `klingsor-waveform`, `klingsor-engine`, `klingsor-cli` である.
2. `klingsor-domain` が internal crate に依存しない.
3. `klingsor-waveform` が `klingsor-engine` に依存しない.
4. `klingsor-engine` が `klingsor-cli` に依存しない.
5. `FileConfig` から `RuntimeScenario` を構築できる.
6. `RuntimeSignalId` が normalization 中に deterministic に採番される.
7. duplicate `SignalSpec` が validation error になる.
8. `ExplicitProviderSpec` coverage mismatch が validation error になる.
9. `ProviderTopology` が provider-family-specific 初期条件を持たない.
10. `ExplicitSignalBlockStateProvider` が dense order で `SignalBlockState` を埋める.
11. `WaveformSynthesizer` が run ごとに 1 個生成され, run 中に再利用される.
12. `WaveformSynthesizer` が active signal set や runtime signal inventory を所有しない.
13. internal IQ representation が current scope では `Complex32` である.
14. sample type 可変性を public API 全体へ伝播させない.
15. `BlockSpec.sample_rate_hz` が整数 Hz かつ non-zero であることを validation する.
16. `PacketizationSpec.packet_samples` が `BlockSpec.block_samples` の正の整数倍であることを validation する.
17. `BroadcastEphemeris` provider が scenario start time, fixed receiver coordinate, and RINEX Navigation source から `SignalBlockState` を供給できる.
18. GPS/QZSS L1 C/A LNAV data bit simulation が generic `SignalBlockState` に data bit を追加せずに動く.
19. `PocketSdrInt8x2` codec が output codec として使える.
20. PocketSDR `.tag` sidecar を file output artifact として生成できる.
21. AWGN deterministic contract が `BlockSpec` と `PacketizationSpec` の違いに不変である.
22. observe が block-level event または snapshot boundary である.
23. per-sample callback, dynamic plugin mechanism, general event queue を current scope に導入しない.

## `klingsor-domain` Tests

minimum tests は次である.

- `SampleRateHz` が zero を拒否する.
- `BlockSpec.block_samples` が zero を拒否する.
- `BlockEpoch.first_sample_index` が `block_index * block_samples` と整合する.
- `SignalSpec` が GPS L1 C/A を表現できる.
- `SignalSpec` が QZSS L1 C/A を表現できる.
- `SignalBlockState` が signal-code-specific field を持たない.

## `klingsor-waveform` Tests

minimum tests は次である.

- L1 C/A code generation が deterministic である.
- L1 C/A LNAV data bit transition が block 内で扱える.
- GPS L1 C/A synthesis が `SignalSpec + SignalBlockState` から成功する.
- QZSS L1 C/A synthesis が `SignalSpec + SignalBlockState` から成功する.
- `WaveformSynthesizer::synthesize_block` が不正な output buffer length を拒否する.
- fresh `WaveformSynthesizer` と reused `WaveformSynthesizer` が同じ input に対して同じ output を生成する.
- `klingsor-waveform` public API が `RuntimeSignalEntry` を要求しない.

## `klingsor-engine` Tests

minimum tests は次である.

- `ProviderTopology` が runtime signal inventory order から構築される.
- `ExplicitSignalBlockStateProvider` が dense order で state を埋める.
- explicit initial state missing entry が validation error になる.
- explicit initial state extra entry が validation error になる.
- explicit initial state duplicate entry が validation error になる.
- provider output buffer length mismatch が error になる.
- engine block loop が `SignalSpec` と `SignalBlockState` で `WaveformSynthesizer` を呼ぶ.
- `BroadcastEphemeris` provider が missing RINEX Navigation record を拒否する.
- `BroadcastEphemeris` provider が supported signal に対して finite `SignalBlockState` を供給する.
- AWGN off path が deterministic である.
- AWGN on path が同じ seed に対して deterministic である.
- AWGN noise value が block boundary と packet boundary の変更に対して不変である.
- output packet length が `PacketizationSpec` に従う.
- observe が block-level event または snapshot だけを発行する.

## `klingsor-cli` Tests

minimum tests は次である.

- minimum broadcast-ephemeris config example の parse が成功する.
- valid config に対して `validate` が成功する.
- duplicate `SignalSpec` に対して `validate` が失敗する.
- missing explicit initial state に対して `validate` が失敗する.
- extra explicit initial state に対して `validate` が失敗する.
- duplicate explicit initial state に対して `validate` が失敗する.
- non-integer または zero の `sample_rate` に対して `validate` が失敗する.
- `output.packet_samples` が `N * BlockSpec.block_samples` でない場合に `validate` が失敗する.
- `describe` が normalized runtime signal inventory を報告する.
- `run` が minimum end-to-end scenario を実行する.

## End-To-End Cases

minimum end-to-end cases は次である.

- GPS G01 L1 C/A, fixed receiver, RINEX Nav LNAV, no AWGN, PocketSDR file output.
- QZSS J01 L1 C/A, fixed receiver, RINEX Nav LNAV, no AWGN, PocketSDR file output.
- GPS G01 L1 C/A, fixed receiver, RINEX Nav LNAV, AWGN, PocketSDR file output.
- packet size equal to one block.
- packet size equal to multiple blocks.

## Documentation Criteria

documentation completion criteria は次である.

- `docs/architecture/` が architecture concept を定義している.
- `docs/implementation/` が architecture concept を再定義せずに適用している.
- config example が `BroadcastEphemeris` provider naming を使っている for measurement-capable first target.
- explicit-provider examples, if present, are marked as synthetic waveform tests, not positioning scenarios.
- implementation docs が deprecated architecture name を使っていない.
- `PocketSdrIq8` is not used as the first output codec name after rename.
- unresolved intrinsic issue が `../issues.md` に記録されている.
