# Output Model

この文書は output model の責務を定義する.

この文書は block execution, waveform synthesis, provider model, config schema を再定義しない.

## Responsibility Split

output は次の責務に分離する.

- codec
- packetization
- transport

codec は internal sample representation から external byte representation への変換を扱う.
packetization は output unit への区切りを扱う.
transport は file, TCP などの外部転送先を扱う.

file output と TCP output は transport の違いであり, codec contract と混同しない.

## Output Specification

`OutputSpec` は runtime model から参照される output の declarative specification である.

```rust
pub enum OutputCodecSpec {
    PocketSdrInt8x2,
}

pub struct PacketizationSpec {
    pub packet_samples: core::num::NonZeroUsize,
}

pub enum TransportSpec {
    File { path: std::path::PathBuf },
    Tcp { bind: std::net::SocketAddr },
}

pub struct OutputSpec {
    pub codec: OutputCodecSpec,
    pub packetization: PacketizationSpec,
    pub transport: TransportSpec,
}
```

`OutputSpec` は live transport object ではない.
`OutputSpec` は output をどう構築するかを表す declarative specification である.

## Codec Contract

current scope の first official output codec contract として `OutputCodecSpec::PocketSdrInt8x2` を定義する.

`PocketSdrInt8x2` は PocketSDR `INT8X2` compatibility profile を表す.
PocketSDR `INT8` I-only format とは分離する.
general IQ8 format の名前として扱わない.
既存の `PocketSdrIq8` name は実装前に rename する.

codec contract は少なくとも次を固定する.

- signed / unsigned
- interleaved / planar
- I/Q order
- I/Q sign convention
- scaling
- clipping / saturation
- effective quantization bits
- packet boundary との関係
- PocketSDR `.tag` sidecar との関係

`Complex32` は current scope の internal IQ representation である.
codec は internal sample representation を external byte representation へ変換する boundary である.

## PocketSdrInt8x2 Contract

`PocketSdrInt8x2` は 1 complex sample を 2 signed bytes として表す.

- byte order は sample-major interleaved `[I, Q]` とする.
- `I` は signed int8 である.
- `Q` は signed int8 である.
- PocketSDR reader が IQ stream を `I - jQ` として解釈することに合わせる.
- internal `Complex32 { re, im }` と PocketSDR reader-side complex value を一致させる場合, encoder は `Q = quantize(-im)` を出力する.
- finite でない input sample は codec error とする.
- internal IQ の I/Q component `1.0` を full scale とし, int8 の `127` へ対応付ける. 端数は最も近い整数へ, 中間値は 0 から遠い側へ丸める.
- full scale を超える component は `±127` に飽和させ, 飽和した component 数を run の結果として報告する.
- packetization と transport の設定によって scaling を変えない. 自動正規化は行わない.
- packetization と transport は sample value を変更しない.

internal IQ の full scale は codec の量子化 bit 数に依存しない. 他の codec は, 同じ `1.0` を自身の最大値へ対応付ける.

first compatibility profile は 1 RF channel, IQ sampling, no AWGN, file output とする.
multi-RF-channel output は first file compatibility validation の後に扱う.

## PocketSDR File Sidecar

PocketSDR `.tag` file は codec ではない.
`.tag` は file transport に付随する sidecar metadata artifact である.

PocketSDR sidecar は PocketSDR `sdr_tag_write()` と同じ key set を同じ順で表す.

- `PROG`
- `TIME`
- `FMT`
- `NCH`
- `F_S`
- `F_LO`
- `IQ`
- `BITS`

first target の values は次とする.

- `PROG` は simulator 名とする.
- `TIME` は scenario start time を GPST の `yyyy/mm/dd hh:mm:ss.sss` 形式で出力する. ミリ秒未満は切り捨てる.
- `FMT = INT8X2`
- `NCH = 1`
- `F_S` は `BlockSpec.sample_rate_hz` を MHz 単位で出力する.
- `F_LO` は `RfChannelSpec.lo_frequency_hz` を MHz 単位で出力する.
- `IQ = 2`
- `BITS = 8`

PocketSDR の reader 挙動として次を前提にする.

- `INT8X2` は 1 RF channel の format であり, 1 RF channel file をそのまま受け付ける.
- `INT8X2` では reader が `BITS` を参照せず 8 bit として扱う.
- `pocket_acq` と `pocket_trk` は `TIME` を参照しない.
  `TIME` は metadata であり, receiver time は navigation data decode から確定する.
- `pocket_trk` は input sample を scaling した後に内部表現の `±7` へ clip する.
  `-SCALE` option を指定しない場合, 最初の 1000 cycle は scale 1 で clip し, その後に自動 scaling へ移る.
  そのため codec の scaling は int8 range 内で saturation を避けることを優先する.
- `pocket_acq` は scaling も clip も行わず, `±7` を超える sample は 4 bit への格納時に桁あふれする.
  `pocket_acq` で読む file は, 振幅を `±7` 以内に収める必要がある.
- 行頭が既知の key でない行は無視する.

PocketSDR の reader は `F_S` と `F_LO` を `%lf` で読む.
`F_S` と `F_LO` は, MHz 単位の f64 値を復元できる最短の十進表記で出力する.
PocketSDR writer の `%.9g` 書式に揃えるために値を丸めない.
reader が行う `1e6` 倍の丸め誤差は残り得るが, 表記の桁数では除けない.

標準 key の後に, 生成 program の version を `#` で始まる comment 行として出力する.
comment 行は 255 byte 未満とし, 生成日時や出力 path など, 同じ scenario から異なる内容になる情報を含めない.

`.tag` generation は `.bin` byte stream generation を変更してはならない.
`.tag` write failure は file output artifact failure として扱う.

## Packetization

`PacketizationSpec.packet_samples` は output packet に含まれる sample count を表す.

current scope では, `packet_samples` は `BlockSpec.block_samples` の正の整数倍でなければならない.
違反は validation error とする.

run の block 数が packet の整数倍でない場合, 残りの block は短い最終 packet として出力する.

packetization は sample value を変更しない.
packetization は output unit への区切りだけを扱う.

## Transport

transport は external destination を扱う.

current scope では少なくとも次を表現する.

- file output
- TCP output

TCP output は未実装であり, 選択された場合は run 開始時に explicit error とする.

transport は codec contract を変更しない.
同一 codec は複数 transport で共有できる.

file transport may produce sidecar artifacts such as PocketSDR `.tag` when the selected output profile requires them.
sidecar generation belongs to file output artifact assembly, not to waveform synthesis.

## Boundary Rules

output model は waveform synthesis を行わない.
output model は provider から state を取得しない.
output model は runtime signal identity を解決しない.

output の内部責務は分けるが, current scope では独立 crate を要求しない.
