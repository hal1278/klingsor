# Naming Conventions

この文書は, repo 内の architecture-level symbol に対する命名規則を定義する.
この文書は個別 symbol の rename 表ではない. 新しい symbol を作るとき, または既存 symbol の妥当性を判断するときの基準を定義する.

## 1. Purpose

この文書の目的は次である.

- architecture の責務境界を symbol 名に反映する.
- symbol に使用する語の意味を固定する.
- architecture 上で未確定の事項を名前で確定しない.
- 新規 symbol の命名と既存 symbol の採用判断を一貫させる.

## 2. Scope

この規則の対象は次である.

- public type
- public enum
- public enum variant
- trait
- architecture-level internal type
- crate name
- module name
- config/schema key
- error type の architecture-level name
- document 内で使う architecture term

次は弱適用または対象外である.

- local variable
- private helper function
- test 内だけの短命な fixture name
- - 一時的な prototype name

ただし, local symbol であっても architecture concept を表す場合は, この規則に従う.

## 3. General style

文書本文は日本語で書く.
code identifier は英語表記を維持する.
独自の日本語訳語は作らない.

Rust symbol は, 原則として Rust の一般的な命名規則に従う.

| 対象                      | 規則                   |
| ------------------------- | ---------------------- |
| type / trait / enum       | `UpperCamelCase`       |
| function / method / field | `snake_case`           |
| constant                  | `SCREAMING_SNAKE_CASE` |
| crate/package             | `kebab-case`           |
| module                    | `snake_case`           |

ただし, `SignalCode` enum variant は GNSS 仕様表記を優先するため例外とする.
詳細は [5. GNSS signal code exception](#5-gnss-signal-code-exception) で定義する.

## 4. Layered naming model

architecture-level type 名は, 原則として次の語順で構成する.

```text
[Qualifier*] + [DomainTerm] + [RoleSuffix]
```

この形式は, すべての symbol に 3 層を必ず含めるという意味ではない. 必要な層だけを使う.

例:

```text
SignalBlockState
ExplicitProviderSpec
ProviderSignalEntry
WaveformSynthesizer
OutputSpec
SignalRuntimeId
ExplicitInitialStateEntry
RuntimeSignalEntry
```

層境界は `_`, `-`, 特殊な capitalization 等で表現せず, 固定語彙, 語順, `RoleSuffix` によって表す.

multi-word term は project glossary 上の atomic term として扱う.

名前が長くなりすぎる場合は, separator や略語で解決しない.
責務分割が過密でないかを先に確認する.

### 4.1. Qualifier

`Qualifier` は, 時間性, 生成段階, 由来, 適用範囲を表す語である.

当面使用する qualifier は次である.

| Qualifier  | 意味                                                                         |
| ---------- | ---------------------------------------------------------------------------- |
| `Block`    | block 粒度                                                                   |
| `Explicit` | physical/scripted/interactive model ではなく, 明示指定された入力に基づくもの |
| `Initial`  | 初期条件                                                                     |
| `Provider` | provider 側のcontext                                                         |
| `Runtime`  | file/config から正規化され, run 内で使われるもの                             |

#### `Block`

`Block` は block 粒度を表す.

妥当な例:

```text
SignalBlockState
BlockEpoch
BlockSpec
```

#### `Explicit`

`Explicit` は, physical/scripted/interactive model ではなく, 明示指定された入力に基づく provider family またはその構成要素に使う.

妥当な例:

```text
ExplicitProviderSpec
ExplicitInitialStateEntry
ExplicitBlockStateProvider
```

`Manual` は使わない. `Manual` は将来の interactive manual control 用に予約する.

#### `Initial`

`Initial` は初期条件にだけ使う.

妥当な例:

```text

```

毎 block 更新される state には `Initial` を付けない.

#### `Runtime`

`Runtime` は, file/config から正規化され, run 内で意味を持つものに使う.

妥当な例:

```text

```

`Runtime` は乱用しない.
単に実行時に使われるというだけでは `Runtime` を付けない.

### 4.2. DomainTerm

`DomainTerm` は, GNSS または simulator domain 上の対象を表す語である.

当面使用する domain term は次である.

| DomainTerm      | 意味                                                          |
| --------------- | ------------------------------------------------------------- |
| `Block`         | fixed-size execution unit.                                    |
| `Codec`         | sample representation への符号化.                             |
| `Epoch`         | block sequence 上の時点または番号.                            |
| `Output`        | 生成 sample を外部へ出すための output model.                  |
| `Packetization` | output unit への区切り.                                       |
| `Provider`      | state を供給する provider.                                    |
| `Satellite`     | constellation 内の space vehicle identity を表す domain term. |
| `Scenario`      | simulation run の構成.                                        |
| `Signal`        | GNSS signal.                                                  |
| `Topology`      | provider construction に使う関係構造.                         |
| `Transport`     | file/TCP 等の外部転送先.                                      |
| `Waveform`      | signal synthesis の対象となる waveform.                       |

`Satellite` は現時点の domain term として採用する.
ただし, `SatelliteId::number` の意味論は全 constellation に対する最終 model ではない.
PRN, SVID, RINEX satellite id, space vehicle number が全 constellation で同一とは限らないため,
詳細は `architecture/open_issues.md` で扱う.

### 4.3. RoleSuffix

`RoleSuffix` は architecture 上の主分類を表し, type 名の末尾に置く.

architecture-level type の primary role suffix は, 当面次の集合に制限する.

```text
Config
Entry
Id
Index
Provider
Spec
State
Synthesizer
Topology
```

この集合は, 無条件に永続固定ではない.
追加が必要な場合は, 次の条件を満たす必要がある.

- 既存 suffix では意味が歪む
- 複数 symbol で再利用される
- architecture responsibility を表す
- 単なる実装都合または一時的 helper ではない

#### `Entry`

`Entry` は collection 内の 1 要素を表す.

どの collection の entry かが名前から分かるようにする.

例:

```text
RuntimeSignalEntry
ProviderSignalEntry
ExplicitInitialStateEntry
```

#### `Config` / `Spec` / `State` boundary

`Config`, `Spec`, `State` は明確に分離する.

| suffix   | 境界                                                       |
| -------- | ---------------------------------------------------------- |
| `Config` | user-facing file/schema shape.                             |
| `Spec`   | validation / normalization 後の declarative specification. |
| `State`  | block ごと, または実行中に変化する値.                      |

例:

```text
FileConfig               // Config
ExplicitProviderSpec     // Spec
SignalBlockState         // State
```

`Config` を engine-facing normalized model として使わない.

`Spec` を live object として使わない.

`State` を static identity として使わない.

##### `Config`

`Config` は user-facing file/schema shape を表す.

parse 入力または schema に近い構造に用いる.

例:

```text
FileConfig
SignalConfig
OutputConfig
```

##### `Spec`

`Spec` は正規化済みの宣言的仕様を表す.

`Spec` は live object ではない. mutable runtime state も持たない.

例:

```text
SignalSpec
ExplicitProviderSpec
OutputSpec
PacketizationSpec
TransportSpec
```

##### `State`

`State` は時変値または mutable state を表す.

例:

```text
SignalBlockState
```

#### `Provider` / `Synthesizer` / `Topology` boundary

`Provider`, `Synthesizer`, `Topology` は責務が異なる.

| suffix        | 責務                                                     |
| ------------- | -------------------------------------------------------- |
| `Provider`    | block ごとに state などの値を供給する live object.       |
| `Synthesizer` | spec/state から waveform/sample block を生成する object. |
| `Topology`    | provider construction に使う関係構造.                    |

`Provider` は waveform synthesis を行わない.

`Synthesizer` は state generation を行わない.

`Topology` は live provider ではない.

##### `Provider`

`Provider` は live object として値を供給するものを表す.

例:

```text
BlockStateProvider
ExplicitBlockStateProvider
```

##### `Synthesizer`

`Synthesizer` は, 与えられた specification と state から waveform/sample block を生成する object を表す.

例:

```text
WaveformSynthesizer
```

`Synthesizer` は state generation を行わない.

##### `Topology`

`Topology` は, 構築時に使う関係構造, mapping, 接続情報を表す.

例:

```text
ProviderTopology
```

`Topology` は live provider ではない. provider construction に必要な構造を表す.

#### `Id` / `Index` boundary

`Id` と `Index` は混同しない.

`Id` は意味論的識別子である. run 内または domain 内で安定した identity を表す.

`Index` は配列・buffer・dense vector の位置である. 性能や contiguous storage のための表現であり, 意味論的 identity ではない.

禁止例:

```text
SignalRuntimeId を dense array index として使う.
ProviderSignalIndex を stable semantic id として保存する.
```

`ProviderTopology` / `ProviderSignalEntry` が dense index mapping を明示的に所有するか,
`Vec` order から導出するかは未確定であり, `architecture/open_issues.md` で扱う.

##### `Id`

`Id` は意味論的に安定した識別子を表す.

例:

```text
SignalRuntimeId
SatelliteId
```

`Id` を dense vector / buffer / array の位置として使わない.

##### `Index`

`Index` は dense vector, buffer, array の位置を表す.

`Index` を stable semantic identifier として使わない.

`Id` と `Index` は厳密に区別する.

## 5. GNSS signal code exception

`SignalCode` enum variant は, Rust の通常の acronym normalization の例外とする.
`SignalCode` enum variant は, GNSS 仕様書, ICD, または一般的な signal code 表記に準拠する.

Rust identifier として使用できない `/`, `-`, 空白などの記号は除去する.

連続 capital は許可する.

仕様上小文字が意味を持つ場合は小文字も許可する.

例:

```rust
SignalCode::L1CA
SignalCode::L2C
SignalCode::L5I
SignalCode::E1B
SignalCode::E5aI
```

記号除去後に衝突する場合は個別に決定する.

この例外は `SignalCode` に限定する. 他の enum に同様の例外を導入する場合は, その enum ごとに明示的に定義する.

## 6. Acronym and initialism policy

通常の Rust symbol では, acronym / initialism も `UpperCamelCase` の 1 word として扱う.

原則として, type / enum / trait 名で全大文字 acronym は使わない.

例:

| prose | Rust identifier |
| ----- | --------------- |
| GNSS  | `Gnss`          |
| PRN   | `Prn`           |
| SVID  | `Svid`          |
| IQ    | `Iq`            |
| TCP   | `Tcp`           |
| UDP   | `Udp`           |

この規則は Rust identifier に対するものである.
本文, comment, 外部仕様名では `GNSS`, `PRN`, `SVID`, `IQ`, `TCP`, `UDP` と書いてよい.

`SignalCode` enum variant はこの規則の例外である.

## 7. Codec and compatibility-profile naming

codec 名は, contract が一意に定まる範囲で具体的にする.

general format と compatibility profile を混同しない.

`Iq8` のような短い名前は, 次の仕様が一意に定まらない場合には避ける.

- signed / unsigned
- interleaved / planar
- byte order
- I/Q order
- I/Q sign convention
- scaling
- clipping / saturation
- packet boundary

`PocketSdrIq8` は, PocketSDR compatibility profile を意味する名前としては使用可能である.
ただし, general IQ8 format 名としては使わない.

より general な codec 名を導入する場合は, `SignedInterleavedIq8` のように contract が読める名前を使う.

`PocketSdrIq8` を compatibility profile として維持するか, general codec 名と分けるかは未確定事項として `issues.md` で扱う.

## 8. Ambiguity rules

名前が複数の責務に読める場合は避ける.

特に次を禁止する.

- live object に見える名前を `Spec` に使う.
- output data と output specification を混同する.
- provider 初期条件を provider state と呼ぶ.
- dense index と runtime id を混同する.
- signal identity と signal state を混同する.
- interactive control を意味し得る語を non-interactive explicit input に使う.

曖昧な名前が必要に見える場合は, 先に責務分割を確認する.

## 9. Length rules

名前が長くなりすぎる場合, separator を導入しない.

略語を乱用しない.

次を確認する.

- 1 つの型に複数責務が入っていないか.
- collection entry とその field を分けられないか.
- project glossary に atomic term として登録すべき multi-word term ではないか.
- 既存の `RoleSuffix` で責務を表現できるか.

例えば, 次のような名前が必要になる場合は, 構造を再検討する.

```text
ExplicitProviderSignalInitialBlockStateEntry
```

この場合, `ExplicitInitialStateEntry` の field として `RuntimeSignalId` と `BlockSignalState` を持たせる方が自然である.

## 10. Current naming decisions

現時点の確定事項は次である.

- RoleSuffix は `Config`, `Spec`, `State`, `Provider`, `Topology`, `Entry`, `Id`, `Index`, `Synthesizer` とする.
- 明示指定 provider family には `Manual` ではなく `Explicit` を使う.
- `Manual` は将来の interactive manual control 用に予約する.
- runtime signal inventory の要素は `RuntimeSignalEntry` とする.
- `SignalCode::L1CA` のように, `SignalCode` enum variant は GNSS 仕様表記を優先する.
- 通常の acronym / initialism は Rust style に従い, `Iq8`, `Tcp`, `Gnss` のように扱う.
- `WaveformRegistry` ではなく `WaveformSynthesizer` を使う.

## 11. Open naming issues

以下は未確定である.

- `OutputSpec`, `RuntimeOutputSpec`, `RuntimeOutput` のどれを採用するか.
- `PocketSdrIq8` を compatibility profile として維持するか, general codec 名と分けるか.
- `ProviderTopology` / `ProviderSignalEntry` の dense index ownership.
- `SatelliteId::number` の意味論.
- `Iq8`, `PocketSdrIq8`, `SignedInterleavedIq8` など codec/profile 名の最終整理.

未確定事項の詳細議論は `issues.md` で扱う. この文書では, 命名規則に影響する未確定事項として列挙する.
