# Architecture

この directory は, repo の architecture を定義する.

## Scope

この directory は, repo が満たすべき責務境界, modelを定義する.

実装順序, module layout, 削除手順は扱わない.

## Documents

- `principles.md`: 最上位設計原則
- `models/domain_model.md`: domain model
- `models/execution_model.md`: execution model
- `models/state_model.md`: state model
- `models/signal_synthesis_model.md`: signal synthesis model
- `models/output_model.md`: output model
- `models/frame_model.md`: coordinate frame and time scale model
- `models/navigation_data_model.md`: broadcast navigation data, selection, timing, and LNAV generation model
- `crate_mapping.md`: architecture model と crate 責務の対応
