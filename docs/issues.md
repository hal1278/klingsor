# Open Issues

## Architecture

- `SatelliteId.number` の constellation 別意味論.
  PRN, SVID, RINEX satellite id, space vehicle number は全 constellation で同一とは限らない.

- L5I, E5aI など, I/Q で別の wave を生成する signal code を同一 sample representation として扱うか.

- `PocketSdrIq8` compatibility profile の byte-level contract と, general IQ format 名をどう分離するか.

- nominal signal parameter catalog / helper の public API.

- `ProviderTopology` に追加 metadata が必要になるか.

- `WaveformSynthesizer` が保持する scratch/cache の具体構造.

- 将来並列化する場合の `WaveformSynthesizer` 所有モデル.

- `ExplicitSignalBlockStateProvider` に interactive control handle を追加する場合の API.

- run 中の topology mutation または block-local active view の API.

- 将来 code-specific runtime state が必要になった場合の signal synthesis surface.

## Implementation

## Conventions
