# AGENTS.md

This file defines the durable working rules for development in this repository.

## Scope

The current working directory is the repository root.

Use only files available under this repository unless the user explicitly provides additional context.

Do not rely on unstated assumptions or external migration context.

## Primary task

Develop the repository through small, working, tested changes that preserve the documented architecture boundaries.

Prefer a working, tested baseline over speculative abstraction.

## Edit scope

Allowed to edit:

- `Cargo.toml`
- `Cargo.lock`
- `crates/**`
- `tests/**`
- `examples/**`
- `tools/**` for reference validation tools and fixture generators
- `docs/**` alongside changes that settle or refine documented behavior
- `.gitignore`
- `AGENTS.md` when improving durable repository instructions

Do not edit:

- Git metadata
- generated cache directories
- `.rumdl_cache/**`
- unrelated editor settings
- files outside the allowed scope unless the user explicitly asks

Do not commit or push unless the user explicitly asks.

## Workflow (GitHub Issues and PRs)

Use GitHub Issues, Milestones, Labels, and Pull Requests to manage work:

- Track concrete design or dependency proposals with the `proposal` label.
- Record proposal decisions in issue comments; accepted proposals receive the `proposal-accepted` label and continue tracking implementation.
- Split multi-PR proposals or large features into sub-issues when needed; link single-PR completions with `Closes #<issue>`.
- Use descriptive Milestone names (such as `Minimum Positioning Simulator`) rather than custom shorthand identifiers (such as `M1` or stage codes) to group work toward concrete targets.
- Keep open questions, library evaluations, and task checklists in GitHub Issues rather than duplicating them in Markdown files.
- Update relevant `docs/` files in the same PR when settled architecture or behavior changes.

## Documentation authority

When implementation requirements are unclear, read `docs/` and relevant GitHub Issues first.

Authority order follows `docs/index.md`:

1. `docs/architecture/`
2. `docs/conventions/`
3. `docs/implementation/`

Exceptions:

- Document splitting, file naming, and document ownership follow `docs/conventions/document_conventions.md`.
- Naming follows `docs/conventions/naming_conventions.md`.
- `docs/architecture/principles.md` defines top-level architecture principles and must not be contradicted.

Keep `docs/` focused on settled design intent, invariants, and external contracts. Do not mirror struct fields, function signatures, or file layouts in Markdown when code and Rustdoc are the source of truth.

## Architecture boundaries

Preserve the crate responsibilities in `docs/architecture/crate_mapping.md`:

- `klingsor-domain` must not depend on internal crates.
- `klingsor-nav` must depend only on `klingsor-domain` among internal crates.
- `klingsor-nav` owns frames, time scales, Earth orientation, normalized broadcast navigation data, broadcast ephemeris evaluation, and LNAV message generation (independent of external file formats).
- `klingsor-rinex` must depend only on `klingsor-nav` and `klingsor-domain` among internal crates, and owns RINEX 3.x/4.x parsing, writing, and conversion to/from `klingsor-nav` models.
- `klingsor-waveform` must not depend on `klingsor-engine` or `klingsor-rinex`.
- `klingsor-engine` must not depend on `klingsor-cli` or `klingsor-rinex`.
- `klingsor-cli` owns user-facing config parsing, external navigation file loading via `klingsor-rinex`, and command wiring.
- `klingsor-waveform` owns waveform algorithms and must not require runtime inventory types.
- `klingsor-engine` owns runtime assembly, provider topology, block loop, effects, output, and observe boundary.

## Naming rules

Follow `docs/conventions/naming_conventions.md`.

Important names include:

- `RuntimeSignalId`
- `RuntimeSignalEntry`
- `SignalBlockStateProvider`
- `ExplicitProviderSpec`
- `ExplicitInitialStateEntry`
- `ExplicitSignalBlockStateProvider`
- `WaveformSynthesizer`

Do not introduce deprecated or ambiguous alternatives without resolving the naming change in a GitHub Issue.

## Rust implementation rules

- Use safe Rust unless there is a documented reason not to.
- Keep public APIs minimal.
- Do not add dependencies unless they are needed for the current change; document the rationale in the relevant issue or PR.
- Prefer explicit validation errors over silent normalization.
- Do not hide invariant violations by defaulting values.
- Before adding constants, unit conversions, or shared domain helpers, check existing lower-layer crates (`klingsor-domain`, `klingsor-nav`) and reuse them—or extract pure shared operations to the owning crate—instead of re-implementing them.
- Keep tests close to the crate that owns the behavior.

## Reference validation

Use MRTKLIB as the independent reference implementation for RINEX Navigation, satellite position/clock, and LNAV validation.
Do not use RTKLIB as the reference.

MRTKLIB is a test oracle only:

- Do not add MRTKLIB as a build or runtime dependency of any workspace crate.
- `cargo test` must not require building or linking MRTKLIB.
- Store MRTKLIB-derived values as fixtures that Rust tests compare against, and record the MRTKLIB version/commit used.
- Keep fixture generators and MRTKLIB round-trip validation tools under `tools/`.

Use PocketSDR for PRN/IQ format compatibility and end-to-end acquisition, tracking, navigation decoding, and positioning verification.

## Validation

After edits, run available checks:

```sh
cargo fmt --check
cargo test
```

If Markdown files were edited, also run:

```sh
rumdl check docs
```

## Done criteria

A change is ready for review when:

- the workspace compiles cleanly
- relevant tests exist and pass for implemented behavior
- architecture crate boundaries remain intact
- public names follow `docs/conventions/naming_conventions.md`
- relevant documentation under `docs/` stays consistent with settled behavior
