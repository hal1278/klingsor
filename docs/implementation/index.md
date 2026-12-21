# Implementation

この directory は, architecture を repo に実装するための guide を定義する.

implementation 文書は architecture concept を再定義しない.
architecture で定義済みの concept は, 対応する architecture 文書を正本として参照する.

個別のタスク管理, 調査, 進捗は GitHub Issues と Milestones で管理する.
コードや Rustdoc から直接読み取れる詳細（全 field 一覧や細部レイアウト）は重複記載せず, 外部契約・横断的な検証基準を中心に維持する.

## Documents

- `config_binding.md`: config schema と runtime normalization
- `runtime_binding.md`: engine assembly と block-loop binding

## Reading Order

1. `../architecture/principles.md`
2. `../architecture/index.md`
3. `config_binding.md`
4. `runtime_binding.md`

## Boundary

この directory は implementation guide である.

crate responsibility, runtime signal inventory, provider boundary, waveform synthesis boundary, output model の意味論は `../architecture/` が定義する.
この directory はそれらを具体的な crate, module, validation, test へ適用する.
