# Naming Conventions

この文書は, repo 内の architecture-level symbol に対する命名規則を定義する.
この文書は個別 symbol の rename 表ではない. 新しい symbol を作るとき, または既存 symbol の妥当性を判断するときの基準を定義する.

## Purpose

この文書の目的は次である.

- architecture の責務境界を symbol 名に反映する.
- symbol に使用する語の意味を固定する.
- architecture 上で未確定の事項を名前で確定しない.
- 新規 symbol の命名と既存 symbol の採用判断を一貫させる.

## Scope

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
- 一時的な prototype name

ただし, local symbol であっても architecture concept を表す場合は, この規則に従う.

## General style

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
詳細は [GNSS signal code exception](#gnss-signal-code-exception) で定義する.

## Layered naming model

architecture-level type 名は, 原則として次の語順で構成する.

```text
[ContextModifier*] + [SubjectTerm] + [RoleSuffix]
```

この形式は, すべての symbol に 3 層を必ず含めるという意味ではない. 必要な層だけを使う.

例:

```text
SignalBlockState
ExplicitProviderSpec
RuntimeSignalEntry
WaveformSynthesizer
OutputSpec
RuntimeSignalId
ExplicitInitialStateEntry
SignalBlockStateProvider
ExplicitSignalBlockStateProvider
```

RoleSuffix は末尾の語で判定する.

RoleSuffix 語彙に含まれる語であっても, 末尾でない場合は SubjectTerm または glossary term の一部として使ってよい. その場合, その語は primary role を表さない.

例:

```text
ExplicitProviderSpec
```

この名前の primary role は Spec である. Provider は provider を subject として表す語であり, この型が live provider であることを意味しない.

例:

```text
SignalBlockStateProvider
```

この名前の primary role は Provider である. SignalBlockState は供給対象を表す subject term である.

層境界は \_, -, 特殊な capitalization 等で表現しない.
層境界は, 語順, 末尾 RoleSuffix, controlled vocabulary, glossary によって表す.

multi-word term は project glossary 上の atomic term として扱う.

名前が長くなりすぎる場合は, separator や略語で解決しない.
責務分割が過密でないかを先に確認する.

### ContextModifier

`ContextModifier` は, lifecycle, source, phase, normalization stage などを表す修飾語である.

`ContextModifier` は少数に限定する. architecture role や domain subject を表す語を `ContextModifier` として使わない.

当面使用する `ContextModifier` は次である.

| ContextModifier | 意味 |
| --- | --- |
| `Initial`       | 初期条件 |
| `Explicit`      | physical/scripted/interactive model ではなく, 明示指定された入力に基づくもの |
| `Runtime`       | file/config から正規化され, run 内で意味を持つもの |

`Provider`, `Topology`, `Block`, `Signal`, `Output`, `Waveform` は `ContextModifier` ではない.
これらは `SubjectTerm`, glossary term, または末尾に現れる `RoleSuffix` として扱う.

#### `Explicit`

`Explicit` は, physical/scripted/interactive model ではなく, 明示指定された入力に基づく provider family またはその構成要素に使う.

妥当な例:

```text
ExplicitProviderSpec
ExplicitInitialStateEntry
ExplicitSignalBlockStateProvider
```

`Manual` は使わない. `Manual` は将来の interactive manual control 用に予約する.

#### `Initial`

`Initial` は初期条件にだけ使う.

妥当な例:

```text
ExplicitInitialStateEntry
```

毎 block 更新される state には `Initial` を付けない.

#### `Runtime`

`Runtime` は, file/config から正規化され, run 内で意味を持つものに使う.

妥当な例:

```text
RuntimeScenario
RuntimeSignalEntry
```

`Runtime` は乱用しない.
単に実行時に使われるというだけでは `Runtime` を付けない.

### SubjectTerm

`SubjectTerm` は, 名前が扱う中心対象を表す語または語列である.

`SubjectTerm` は単一 word とは限らない. `SignalBlockState`, `RuntimeSignal`, `ProviderTopology` のような multi-word term は, 必要に応じて glossary term として扱う.

当面使用する主要な `SubjectTerm` または glossary term は次である.

| SubjectTerm | 意味 |
| --- | --- |
| `Block` | fixed-size execution unit. |
| `Codec` | sample representation への符号化. |
| `CodeSynthesisInput` | signal code ごとの synthesis input. 内容は signal synthesis model が定義する. |
| `EarthOrientation` | `Ecef` と `Inertial` の変換 model. 定義は frame model が所有する. |
| `Epoch` | block sequence 上の時点または番号. |
| `Output` | 生成 sample を外部へ出すための output model. |
| `Packetization` | output unit への区切り. |
| `Provider` | state を供給する provider model. |
| `RfChannel` | output RF channel. LO frequency など run-level の RF channel 属性を表す. |
| `ProviderTopology` | provider construction に使う topology. |
| `RuntimeSignal` | runtime signal inventory 内の signal. |
| `Satellite` | constellation 内の satellite identity を表す domain term. |
| `Scenario` | simulation run の構成. |
| `Signal` | GNSS signal. |
| `SignalBlockState` | signal ごとの block 粒度 receive state. |
| `Transport` | file/TCP 等の外部転送先. |
| `Waveform` | signal synthesis の対象となる waveform. |

`Satellite` は現時点の domain term として採用する.
current scope では `SatelliteId.number` は PRN number を表す.
定義は `../architecture/models/domain_model.md` が所有する.
GPS/QZSS 以外の constellation を追加するときは, PRN, SVID, slot number などとの関係を再確認する.

### RoleSuffix

`RoleSuffix` は architecture 上の primary role を表し, type 名の末尾に置く.

`RoleSuffix` は末尾の語で判定する.
`RoleSuffix` 語彙に含まれる語であっても, 末尾でない場合は `SubjectTerm` または glossary term の一部として扱う.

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

現時点では `Entry` は `RuntimeSignalId` をキーに持つ mapping entry に使用している.
単独で意味を持つ domain record (例: `LnavEphemeris`) には付けない.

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
SignalBlockStateProvider
ExplicitSignalBlockStateProvider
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
RuntimeSignalId を dense array index として使う.
ProviderSignalIndex を stable semantic id として保存する.
```

`ProviderTopology` / `ProviderSignalEntry` が dense index mapping を明示的に所有するか,
`Vec` order から導出するかは未確定であり, GitHub Issues で扱う.

##### `Id`

`Id` は意味論的に安定した識別子を表す.

例:

```text
RuntimeSignalId
SatelliteId
```

`Id` を dense vector / buffer / array の位置として使わない.

##### `Index`

`Index` は dense vector, buffer, array の位置を表す.

`Index` を stable semantic identifier として使わない.

`Id` と `Index` は厳密に区別する.

## GNSS signal code exception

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

## Acronym and initialism policy

通常の Rust symbol では, acronym / initialism も `UpperCamelCase` の 1 word として扱う.

原則として, type / enum / trait 名で全大文字 acronym は使わない.

例:

| prose | Rust identifier |
| ----- | --------------- |
| GNSS  | `Gnss`          |
| PRN   | `Prn`           |
| SVID  | `Svid`          |
| IQ    | `Iq`            |
| RF    | `Rf`            |
| TCP   | `Tcp`           |
| UDP   | `Udp`           |

この規則は Rust identifier に対するものである.
本文, comment, 外部仕様名では `GNSS`, `PRN`, `SVID`, `IQ`, `TCP`, `UDP` と書いてよい.

`SignalCode` enum variant はこの規則の例外である.

## Codec and compatibility-profile naming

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

`PocketSdrInt8x2` は, PocketSDR `INT8X2` compatibility profile を意味する名前として使用する.
`PocketSdrIq8` は first PocketSDR codec profile 名として使わない.
PocketSDR `INT8X2` を general IQ8 format 名として扱わない.

より general な codec 名を導入する場合は, `SignedInterleavedIq8` のように contract が読める名前を使う.

PocketSDR compatibility profile と general codec 名の分離は確定事項である.

## Ambiguity rules

名前が複数の責務に読める場合は避ける.

特に次を禁止する.

- live object に見える名前を `Spec` に使う.
- output data と output specification を混同する.
- provider 初期条件を provider state と呼ぶ.
- dense index と runtime id を混同する.
- signal identity と signal state を混同する.
- interactive control を意味し得る語を non-interactive explicit input に使う.

曖昧な名前が必要に見える場合は, 先に責務分割を確認する.

次の読み替え規則を用いる.

- 末尾の `RoleSuffix` が primary role を決める.
- `RoleSuffix` 語彙に含まれる語が末尾以外に現れる場合, それは `SubjectTerm` または glossary term の一部として扱う.
- `ContextModifier` として使える語は限定する.
- `Provider`, `Topology`, `Block` を `ContextModifier` として使わない.

## Length rules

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

この場合, `ExplicitInitialStateEntry` の field として `RuntimeSignalId` と `SignalBlockState` を持たせる方が自然である.

## Current naming decisions

現時点の確定事項は次である.

- RoleSuffix は `Config`, `Spec`, `State`, `Provider`, `Topology`, `Entry`, `Id`, `Index`, `Synthesizer` とする.
- type 名は, 原則として `[ContextModifier*] + [SubjectTerm] + [RoleSuffix]` として読む.
- primary role は末尾の `RoleSuffix` で判定する.
- 明示指定 provider family には `Manual` ではなく `Explicit` を使う.
- `Manual` は将来の interactive manual control 用に予約する.
- runtime signal inventory の要素は `RuntimeSignalEntry` とする.
- signal block state を供給する live object は `SignalBlockStateProvider` とする.
- explicit input に基づく signal block state provider は `ExplicitSignalBlockStateProvider` とする.
- first PocketSDR codec profile は `PocketSdrInt8x2` とする.
- run-level output RF channel の declarative specification は `RfChannelSpec` とする.
- `SatelliteId.number` は current scope では PRN number を表す.
- `SignalCode::L1CA` のように, `SignalCode` enum variant は GNSS 仕様表記を優先する.
- 通常の acronym / initialism は Rust style に従い, `Iq8`, `Tcp`, `Gnss` のように扱う.

## Open naming issues

以下は未確定である.

- future general codec/profile naming beyond `PocketSdrInt8x2`.

未確定事項の詳細議論は GitHub Issues で扱う. この文書では, 命名規則に影響する未確定事項として列挙する.
