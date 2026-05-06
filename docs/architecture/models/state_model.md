# State Model

この文書は time-varying receive state と provider boundary を定義する.

この文書は static signal identity, runtime signal inventory, waveform synthesis, output contract を再定義しない.

## Signal Block State

`SignalBlockState` は signal ごとの block 粒度 receive state である.

```rust
pub struct SignalBlockState {
    pub doppler_hz: f64,
    pub code_phase_chips: f64,
    pub carrier_phase_cycles: f64,
    pub amplitude: f32,
}
```

`SignalBlockState` は time-varying state である.
`SignalSpec` や `RuntimeSignalEntry` へ入れない.

`SignalBlockState` は generic core で意味が保たれる field だけを持つ.
signal-code-specific detail は signal synthesis model の責務である.

次は `SignalBlockState` に入れない.

- data bit
- pilot/data distinction
- secondary code
- waveform family 固有の補助 state

## Provider Boundary

time-varying receive state は `SignalBlockStateProvider` が block ごとに供給する.

```rust
pub trait SignalBlockStateProvider {
    fn fill_block_states(
        &mut self,
        epoch: BlockEpoch,
        out: &mut [SignalBlockState],
    ) -> anyhow::Result<()>;
}
```

`SignalBlockStateProvider` は live object である.
`SignalBlockStateProvider` は waveform synthesis を行わない.

provider family には explicit input, physical simulation, scripted state generation, interactive control などがあり得る.
current scope では explicitly specified input に基づく provider family を `Explicit` と呼ぶ.

## Provider Topology

`ProviderTopology` は provider construction に使う topology である.
`ProviderTopology` は live provider ではない.

```rust
pub struct ProviderSignalEntry {
    pub id: RuntimeSignalId,
    pub spec: SignalSpec,
}

pub struct ProviderTopology {
    pub signals: Vec<ProviderSignalEntry>,
}
```

`ProviderTopology` は runtime signal inventory に基づいて構築する.
`ProviderTopology` は provider-family-specific 初期条件を持たない.

`ProviderSignalEntry` は provider construction 用の entry であり, current mutable state を持たない.

## Provider Specification

provider spec は live provider をどう構築するかを表す declarative specification である.
provider spec は mutable runtime state を持たない.

current scope の provider family は `Explicit` である.

```rust
pub enum SignalBlockStateProviderSpec {
    Explicit(ExplicitProviderSpec),
}

pub struct ExplicitProviderSpec {
    pub states: Vec<ExplicitInitialStateEntry>,
}

pub struct ExplicitInitialStateEntry {
    pub id: RuntimeSignalId,
    pub initial_block_state: SignalBlockState,
}
```

`ExplicitInitialStateEntry` は explicit provider の初期条件 entry である.
`ExplicitInitialStateEntry.initial_block_state` は provider 初期条件であり, `RuntimeSignalEntry` や `ProviderTopology` に複製しない.

## Explicit Provider

`ExplicitSignalBlockStateProvider` は `SignalBlockStateProvider` の concrete provider である.

`ExplicitSignalBlockStateProvider` は construction 時に次を受け取る.

- `ProviderTopology`
- `ExplicitProviderSpec`

current scope では, `ExplicitSignalBlockStateProvider` は signal ごとに指定された `SignalBlockState` を block ごとに返してよい.
将来 interactive control を追加する場合でも, update key は `RuntimeSignalId` とする.

## Validation Rules

`ExplicitProviderSpec` は `ProviderTopology` と照合される.

current scope では, explicit initial state は runtime signal inventory の全 signal に対して必須である.
次は validation error とする.

- 欠落した explicit initial state
- 余剰の explicit initial state
- 重複した explicit initial state
- 不明な `RuntimeSignalId` を参照する explicit initial state

`ProviderTopology` の signal order は provider output の dense order と一致する.
ただし, dense order は semantic identity ではない.

## Future Provider Families

physical simulation や scripted state generation は, `SignalBlockStateProvider` の provider family として追加する.

physical provider は ephemeris, receiver state, time model などから `SignalBlockState` を計算してよい.
scripted provider は block sequence に基づく scripted state を供給してよい.

いずれの場合も, waveform synthesis は provider family を知らない.
