# Implementation

この directory は, architecture を repo に実装するための guide を定義する.

implementation 文書は architecture concept を再定義しない.
architecture で定義済みの concept は, 対応する architecture 文書を正本として参照する.

## Documents

- `plan.md`: implementation order
- `crate_layout.md`: crate/module/file placement
- `config_binding.md`: config schema と runtime normalization
- `runtime_binding.md`: engine assembly と block-loop binding
- `criteria.md`: completion criteria と validation matrix

## Reading Order

1. `../architecture/principles.md`
2. `../architecture/index.md`
3. `plan.md`
4. `crate_layout.md`
5. `config_binding.md`
6. `runtime_binding.md`
7. `criteria.md`

## Boundary

この directory は implementation guide である.

crate responsibility, runtime signal inventory, provider boundary, waveform synthesis boundary, output model の意味論は `../architecture/` が定義する.
この directory はそれらを具体的な crate, module, validation, test へ適用する.
