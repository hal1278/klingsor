# docs

この文書群は, repo の settled architecture, conventions, and implementation guidance を定義する canonical documentation である.

提案, 未確定事項, 調査タスク, 実装計画は GitHub Issues と Milestones で管理する.
設計や挙動が確定・変更された場合は, 対応する PR でこの文書群を更新する.

## Authoritative language

この文書群の authoritative language は日本語である.
code identifier は英語表記を維持する.
独自の日本語訳語は作らない.

## Document groups

- `architecture/`: architecture specification
- `implementation/`: architecture を repo に実装するための guide
- `conventions/`: architecture と implementation の両方に適用する横断規則

## Authority order

文書間で矛盾がある場合, 次の順に優先する.

1. `architecture/`
2. `conventions/`
3. `implementation/`

ただし, 文書分割・文書名に関する事項は `conventions/document_conventions.md` を優先する.
命名規則に関する事項は `conventions/naming_conventions.md` を優先する.
