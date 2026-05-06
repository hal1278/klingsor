# Implementation Plan

この文書は implementation order を定義する.

crate layout は `crate_layout.md` が定義する.
config/runtime binding は `config_binding.md` と `runtime_binding.md` が定義する.
completion criteria は `criteria.md` が定義する.

## Order

implementation は次の順に進める.

1. Workspace と crate skeleton を確定する.
2. `klingsor-domain` の shared value type を実装する.
3. `klingsor-waveform` の L1 C/A synthesis path を実装する.
4. `klingsor-engine` の runtime assembly と direct runtime execution を実装する.
5. `klingsor-cli` の config binding と command surface を実装する.
6. crate-level tests と end-to-end tests を整える.
7. documentation と examples を実装結果に合わせて確認する.

この順序は dependency direction に従う.
上位 crate は下位 crate の public surface が成立してから実装する.

## Step 1: Workspace And Skeleton

workspace member は `klingsor-domain`, `klingsor-waveform`, `klingsor-engine`, `klingsor-cli` とする.

最初に package name, crate directory, dependency direction, test target の skeleton を確定する.

この step で確認すること:

- package name が crate mapping と一致する.
- `klingsor-domain` が他 internal crate に依存しない.
- `klingsor-waveform` が `klingsor-engine` に依存しない.
- `klingsor-engine` が `klingsor-cli` に依存しない.
- workspace-level build が crate skeleton の状態で通る.

## Step 2: `klingsor-domain`

`klingsor-domain` では architecture value type を実装する.

対象は次である.

- time value
- block value
- signal identity
- generic signal block state value

この step の完了条件:

- `GpstTime` と `GpstDuration` が domain value として使える.
- `BlockSpec` と `BlockEpoch` の invariant を test できる.
- `SignalSpec` が `Constellation`, `SatelliteId`, `SignalCode` から構成される.
- `SignalBlockState` が signal-code-specific field を持たない.

## Step 3: `klingsor-waveform`

`klingsor-waveform` では `WaveformSynthesizer` と L1 C/A synthesis path を実装する.

この step の完了条件:

- `WaveformSynthesizer::new(block_spec)` が run-level `BlockSpec` を保持する.
- `WaveformSynthesizer::synthesize_block(...)` が `SignalSpec` と `SignalBlockState` だけを受け取る.
- `out.len()` が `BlockSpec.block_samples` と異なる場合は error になる.
- GPS/QZSS L1 C/A assignment の差異が `klingsor-waveform` 内に閉じる.
- `data_bit` が generic `SignalBlockState` に入らない.

## Step 4: `klingsor-engine`

`klingsor-engine` では runtime inventory, provider construction, block loop, effects, output, observe を実装する.

この step の完了条件:

- `RuntimeSignalId` と `RuntimeSignalEntry` が engine runtime model として使える.
- `ProviderTopology` が runtime signal inventory から構築される.
- `ExplicitProviderSpec` と `ProviderTopology` から `ExplicitSignalBlockStateProvider` を構築できる.
- provider output の dense order が `ProviderTopology.signals` の order と一致する.
- `WaveformSynthesizer` が engine run ごとに生成され, run 中に再利用される.
- file transport と `PocketSdrIq8` codec で minimum scenario を direct runtime execution できる.
- AWGN を使う場合, deterministic contract を満たす.
- observe は block-level event または snapshot のみを出す.

## Step 5: `klingsor-cli`

`klingsor-cli` では user-facing config を load, validate, normalize し, `RuntimeScenario` を構築する.

command surface は少なくとも次を持つ.

- `run`
- `validate`
- `describe`

この step の完了条件:

- `FileConfig` を parse できる.
- validation error を config boundary で明示できる.
- `RuntimeSignalId` が normalization 中に deterministic に採番される.
- `ProviderTopology` を構築できる.
- `RuntimeScenario` を engine に渡して実行できる.

## Step 6: Tests

crate-level tests と end-to-end tests を整える.

minimum end-to-end scenario は次を含む.

- GPS G01 L1 C/A
- explicit fixed `SignalBlockState`
- no noise
- optional AWGN
- file output
- `PocketSdrIq8`

## Step 7: Documentation And Examples

implementation によって public behavior が変わる場合は, 対応する documentation と examples を同じ変更単位で確認する.

documentation は architecture ownership を維持する.
implementation document で architecture concept を再定義しない.
