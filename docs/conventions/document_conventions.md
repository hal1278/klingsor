# Document Conventions

この文書は `docs/` 配下の文書分割, 文書名, 責務 owner を定義する.

## Directory roles

- `architecture/`: 既存実装に依存しない architecture specification
- `implementation/`: architecture を実装するための guide
- `conventions/`: 横断規則

## File naming

- `index.md`: directory entry point
- `principles.md`: 最上位原則
- `models/*_model.md`: model 単位の文書
- `*_mapping.md`: 抽象概念間の対応
- `*_binding.md`: 外部 interface との結合
- `*_removal.md`: 削除方針

提案, 未確定事項, 実装計画, 完了チェックリストは Markdown ファイルではなく GitHub Issues / Milestones で管理する.

## Ownership rule

各概念は 1 つの owner document で定義する.
他文書では再定義せず, 参照または適用のみを書く.
