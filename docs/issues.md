# Open Issues

## Architecture

- L5I, E5aI など, I/Q で別の wave を生成する signal code を同一 sample representation として扱うか.

- nominal signal parameter catalog / helper の public API.

- `ProviderTopology` に追加 metadata が必要になるか.

- `WaveformSynthesizer` が保持する scratch/cache の具体構造.

- 将来並列化する場合の `WaveformSynthesizer` 所有モデル.

- `ExplicitSignalBlockStateProvider` に interactive control handle を追加する場合の API.

- run 中の topology mutation または block-local active view の API.

- 将来 code-specific runtime state が必要になった場合の signal synthesis surface.

- `CodeSynthesisInput` の block 内 data bit 表現, つまり block が複数の data bit boundary をまたぐ場合の segment 表現.

- navigation data の model 文書. 現在は normalized broadcast navigation record, ephemeris selection, and LNAV generation の意味論が state model, signal synthesis model, and implementation 文書に分散している.

- `Inertial` を GCRS として realize する Earth orientation model の追加時期, IAU model の選択, and Earth orientation parameter の入手元.

- onboard receiver の body frame, orbital frame, attitude, and antenna pattern の表現.

- moving receiver と LEO transmitter の trajectory source を provider family にするか, frame model 側の trajectory source にするか.

## Implementation

## Conventions
