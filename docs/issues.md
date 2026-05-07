# Open Issues

## Architecture

- `SatelliteId.number` の constellation 別意味論.
  PRN, SVID, RINEX satellite id, space vehicle number は全 constellation で同一とは限らない.

- L5I, E5aI など, I/Q で別の wave を生成する signal code を同一 sample representation として扱うか.

- `PocketSdrIq8` naming cleanup.
  PocketSDR IQ interleaved signed-byte file format is `INT8X2`.
  Rename the first compatibility profile to `PocketSdrInt8x2` before implementing the encoder.

- PocketSDR `.tag` compatibility validation.
  Validate accepted key set, one-channel field lists, `BITS` semantics, and `TIME` time-system semantics against PocketSDR.

- PocketSDR file input one-channel compatibility.
  Start with one RF channel. Add 2CH identical or blank-channel compatibility mode only if PocketSDR rejects one-channel input.

- IF / LO contract for file output.
  Define how generated complex IF samples map to `F_LO` and signal RF frequency before claiming PocketSDR file compatibility.

- RINEX Navigation support boundary.
  First target is GPS/QZSS LNAV. RINEX version coverage and QZSS-specific record details must be validated during implementation.

- LNAV word and parity generation validation source.
  Select test vectors or independent validation references before accepting decoded navigation data as correct.

- nominal signal parameter catalog / helper の public API.

- `ProviderTopology` に追加 metadata が必要になるか.

- `WaveformSynthesizer` が保持する scratch/cache の具体構造.

- 将来並列化する場合の `WaveformSynthesizer` 所有モデル.

- `ExplicitSignalBlockStateProvider` に interactive control handle を追加する場合の API.

- run 中の topology mutation または block-local active view の API.

- 将来 code-specific runtime state が必要になった場合の signal synthesis surface.

## Implementation

## Conventions
