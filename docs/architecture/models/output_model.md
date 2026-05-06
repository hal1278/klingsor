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
    PocketSdrIq8,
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

current scope の official output codec contract の一つとして `OutputCodecSpec::PocketSdrIq8` を定義する.

`PocketSdrIq8` は PocketSDR compatibility profile を表す.
general IQ8 format の名前として扱わない.

codec contract は少なくとも次を固定する.

- signed / unsigned
- interleaved / planar
- I/Q order
- I/Q sign convention
- scaling
- clipping / saturation
- packet boundary との関係

`Complex32` は current scope の internal IQ representation である.
codec は internal sample representation を external byte representation へ変換する boundary である.

## Packetization

`PacketizationSpec.packet_samples` は output packet に含まれる sample count を表す.

current scope では, `packet_samples` は `BlockSpec.block_samples` の正の整数倍でなければならない.
違反は validation error とする.

packetization は sample value を変更しない.
packetization は output unit への区切りだけを扱う.

## Transport

transport は external destination を扱う.

current scope では少なくとも次を表現する.

- file output
- TCP output

transport は codec contract を変更しない.
同一 codec は複数 transport で共有できる.

## Boundary Rules

output model は waveform synthesis を行わない.
output model は provider から state を取得しない.
output model は runtime signal identity を解決しない.

output の内部責務は分けるが, current scope では独立 crate を要求しない.
