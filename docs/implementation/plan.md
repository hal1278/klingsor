# Implementation Plan

この文書は implementation order を定義する.

crate layout は `crate_layout.md` が定義する.
config/runtime binding は `config_binding.md` と `runtime_binding.md` が定義する.
completion criteria は `criteria.md` が定義する.

## Order

implementation は次の順に進める.

1. Workspace と crate skeleton を確定する.
2. `klingsor-domain` の shared value type を実装する.
3. `klingsor-nav` の frame, time scale, navigation data を実装する.
4. `klingsor-waveform` の L1 C/A synthesis path を実装する.
5. `klingsor-engine` の runtime assembly と direct runtime execution を実装する.
6. `klingsor-cli` の config binding と command surface を実装する.
7. crate-level tests と end-to-end tests を整える.
8. documentation と examples を実装結果に合わせて確認する.

この順序は dependency direction に従う.
上位 crate は下位 crate の public surface が成立してから実装する.

## Step 1: Workspace And Skeleton

workspace member は `klingsor-domain`, `klingsor-nav`, `klingsor-waveform`, `klingsor-engine`, `klingsor-cli` とする.

最初に package name, crate directory, dependency direction, test target の skeleton を確定する.

この step で確認すること:

- package name が crate mapping と一致する.
- `klingsor-domain` が他 internal crate に依存しない.
- `klingsor-nav` が `klingsor-waveform` と `klingsor-engine` に依存しない.
- `klingsor-waveform` が `klingsor-engine` に依存しない.
- `klingsor-engine` が `klingsor-cli` に依存しない.
- workspace-level build が crate skeleton の状態で通る.

## Step 2: `klingsor-domain`

`klingsor-domain` では architecture value type を実装する.

対象は次である.

- time value
- block value
- RF channel value
- signal identity
- generic signal block state value

この step の完了条件:

- `GpstTime` と `GpstDuration` が domain value として使える.
- `BlockSpec` と `BlockEpoch` の invariant を test できる.
- `RfChannelSpec` が non-finite または non-positive の LO frequency を拒否する.
- `SignalSpec` が `Constellation`, `SatelliteId`, `SignalCode` から構成される.
- `SatelliteId.number` が PRN number として扱われる.
- `SignalBlockState` が signal-code-specific field を持たない.

## Step 3: `klingsor-nav`

`klingsor-nav` では frame model と navigation data を実装する.

この step の完了条件:

- position and velocity が frame を型で区別する.
- `EarthOrientationSpec::RotationOnly` で `Ecef` と `Inertial` を相互変換でき, 基準 epoch で両者が一致する.
- `Ecef` から `Inertial` へ変換して戻した値が元の値と一致する.
- light-time equation を `Inertial` で解き, geometric range and range rate を求められる.
- RINEX Navigation 3.0x と 4.0x の GPS/QZSS LNAV record を同じ normalized broadcast navigation record へ変換できる.
- satellite position and clock が MRTKLIB 由来 fixture と `Ecef` で一致する.
- 生成した LNAV subframe が MRTKLIB `decode_word` と `decode_frame` の round-trip validation を通る.

## Step 4: `klingsor-waveform`

`klingsor-waveform` では `WaveformSynthesizer` と L1 C/A synthesis path を実装する.

この step の完了条件:

- `WaveformSynthesizer::new(block_spec, rf_channel)` が run-level `BlockSpec` と `RfChannelSpec` を保持する.
- carrier frequency が `nominal signal frequency - lo_frequency_hz + doppler_hz` で合成される.
- Nyquist range 外の carrier frequency が synthesis error になる.
- `WaveformSynthesizer::synthesize_block(...)` が `SignalSpec`, `SignalBlockState`, and code-specific synthesis input だけを受け取る.
- `CodeSynthesisInputProvider` が dense order で code-specific synthesis input を供給する.
- GPS/QZSS L1 C/A LNAV data bit simulation ができる.
- `out.len()` が `BlockSpec.block_samples` と異なる場合は error になる.
- GPS/QZSS L1 C/A assignment の差異が `klingsor-waveform` 内に閉じる.
- QZSS L1 C/A assignment が PRN 193 から 202 だけを受け付ける.
- `data_bit` が generic `SignalBlockState` に入らない.

## Step 5: `klingsor-engine`

`klingsor-engine` では runtime inventory, provider construction, block loop, effects, output, observe を実装する.

この step の完了条件:

- `RuntimeSignalId` と `RuntimeSignalEntry` が engine runtime model として使える.
- `ProviderTopology` が runtime signal inventory から構築される.
- `ExplicitProviderSpec` と `ProviderTopology` から `ExplicitSignalBlockStateProvider` を構築できる.
- provider output の dense order が `ProviderTopology.signals` の order と一致する.
- `WaveformSynthesizer` が engine run ごとに生成され, run 中に再利用される.
- output runner boundary が `BlockLoopState` と codec/packetization/transport を分離する.
- scenario start time, fixed receiver coordinate, and RINEX Navigation source から `BroadcastEphemeris` provider を構築できる.
- engine block loop が `CodeSynthesisInputProvider` の input の内容を解釈せずに `WaveformSynthesizer` へ渡す.
- file transport と `PocketSdrInt8x2` codec で no-AWGN minimum scenario を direct runtime execution できる.
- PocketSDR `.tag` sidecar を file output artifact として生成できる.
- `.tag` の `F_LO` が `RfChannelSpec.lo_frequency_hz` と一致する.
- AWGN を使う場合, deterministic contract を満たす.
- observe は block-level event または snapshot のみを出す.

### Step 5 decision order

output-backed runtime execution に入る前の decision order は次とする.

1. output runner boundary を確定する.
2. `PocketSdrIq8` ではなく PocketSDR `INT8X2` compatibility profile を first target として確定する.
3. scenario start time, receiver coordinate, RINEX Navigation source, and LNAV data bit simulation を current scope に入れる.
4. `BroadcastEphemeris` provider と L1 C/A code-specific synthesis input を file output より前に実装する.
5. no-AWGN 1CH PocketSDR file output を最初の output-backed scenario とする.
6. AWGN, observe, realtime stream, and RF TX は first PocketSDR file compatibility validation の後に扱う.

## Step 6: `klingsor-cli`

`klingsor-cli` では user-facing config を load, validate, normalize し, `RuntimeScenario` を構築する.

command surface は少なくとも次を持つ.

- `run`
- `validate`
- `describe`

この step の完了条件:

- `FileConfig` を parse できる.
- `rf_channel.lo_frequency_hz` の省略が validation error になる.
- validation error を config boundary で明示できる.
- `RuntimeSignalId` が normalization 中に deterministic に採番される.
- `ProviderTopology` を構築できる.
- `RuntimeScenario` を engine に渡して実行できる.

## Step 7: Tests

crate-level tests と end-to-end tests を整える.

minimum end-to-end scenario は次を含む.

- scenario start time
- fixed receiver coordinate
- RINEX Navigation source containing GPS/QZSS LNAV records
- GPS or QZSS L1 C/A
- LNAV data bit simulation
- no noise
- file output
- PocketSDR `.bin + .tag`
- `PocketSdrInt8x2`
- user-specified `rf_channel.lo_frequency_hz`

reference validation は `runtime_binding.md` の Reference Implementation Validation に従う.
MRTKLIB 由来の fixture は `cargo test` で比較できる形で保存する.
MRTKLIB を必要とする round-trip validation は `tools/` 配下の validation tool として `cargo test` から分離する.

## Step 8: Documentation And Examples

implementation によって public behavior が変わる場合は, 対応する documentation と examples を同じ変更単位で確認する.

documentation は architecture ownership を維持する.
implementation document で architecture concept を再定義しない.
