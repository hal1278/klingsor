# Domain Model

この文書は static GNSS domain identity と `SignalSpec` の責務を定義する.

この文書は runtime identity, dense index, time-varying receive state, waveform algorithm, config schema を定義しない.

## Scope

domain model は, signal が何であるかを表す.

current scope では少なくとも次を自然に表現できることを要求する.

- GPS L1 C/A
- QZSS L1 C/A

GPS L1 C/A と QZSS L1 C/A は, 同じ `SignalCode::L1CA` を持つ近縁 signal として扱う.
constellation と satellite の差異は `SignalSpec` 内の identity で表す.

## Static Signal Identity

`SignalSpec` は static signal identity の owner type である.

```rust
pub enum Constellation {
    Gps,
    Qzss,
}

pub struct SatelliteId {
    pub constellation: Constellation,
    pub number: u16,
}

pub enum SignalCode {
    L1CA,
}

pub struct SignalSpec {
    pub satellite: SatelliteId,
    pub code: SignalCode,
}
```

`SignalSpec` は次を表す.

- どの constellation に属するか
- どの satellite か
- どの signal code か

`SignalSpec` は run 内での処理対象 entry ではない.
run 内で処理対象となる signal entry は `RuntimeSignalEntry` として execution model が定義する.

## Excluded State

`SignalSpec` に time-varying receive state を入れない.

次の field は `SignalSpec` の責務外である.

- `doppler_hz`
- `code_phase_chips`
- `carrier_phase_cycles`
- `amplitude`

これらは `SignalBlockState` として state model が定義し, `SignalBlockStateProvider` が block ごとに供給する.

## Nominal Parameters

`SignalSpec` は `carrier_hz` や `code_rate_hz` を stored field として持たない.

nominal signal parameter は `SignalSpec` から導出される property である.
導出には `SignalCode` だけでなく, constellation, satellite assignment, frequency channel などの static identity が必要になり得る.

nominal signal parameter catalog と lookup は signal synthesis model の責務である.
generic domain model は catalog を所有しない.

## Signal Code

public signal identity は `SignalCode` で表す.

`SignalCode` enum variant は GNSS signal code 表記を優先し, `SignalCode::L1CA` のように書く.
この例外は `SignalCode` に限定する.

family grouping が必要な場合でも, それは signal synthesis model 内の内部表現とする.
generic domain model の public identity として `SignalFamily` を導入しない.

## Validation Boundary

`SignalSpec` は単体では runtime uniqueness を保証しない.

current scope では, 1 つの runtime signal inventory 内で同一 `SignalSpec` が重複する場合は validation error とする.
この制約は execution model が定義する runtime inventory の制約である.

同一 physical signal の複数 component, multipath, 複数 RF chain, 複数 antenna を扱う場合は, `SignalSpec` を重複させず, 追加 identity を導入して表現する.

## Satellite Number

current scope では `SatelliteId.number` は PRN number とする.

- GPS は PRN 1 から 32 とする.
- QZSS は PRN 193 から 202 とする.

この規則は MRTKLIB と PocketSDR の内部 satellite numbering と一致する.

RINEX satellite id (`G01`, `J01` など) は external text representation であり, `SatelliteId.number` ではない.
RINEX satellite id から PRN への変換は navigation source normalization が行う.
QZSS では `Jnn` を PRN `192 + nn` へ変換する.

QZSS の `1` から `10` のような RINEX satellite number を `SatelliteId.number` として受け付けない.
PRN range 外の値は validation error とする.

GPS/QZSS 以外の constellation で PRN, SVID, slot number などが一致しない場合の意味論は, その constellation を scope に入れるときに定義する.
