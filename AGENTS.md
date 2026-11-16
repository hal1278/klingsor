# AGENTS.md

This file defines the working rules for Codex sessions launched from this repository root.

## Scope

The current working directory is the repository root.

Use only files available under this repository unless the user explicitly provides additional context.

Do not rely on prior chat history, external assumptions, or unstated migration context.

## Primary task

Implement the repository according to the canonical documentation under `docs/`.

The implementation should be robust enough to preserve the documented architecture boundaries, but should progress in small working slices.

Prefer a working, tested baseline over speculative abstraction.

## Edit scope

Allowed to edit:

- `Cargo.toml`
- `Cargo.lock`
- `crates/**`
- `tests/**`
- `examples/**`
- `tools/**` for reference validation tools and fixture generators
- `docs/**` only when implementation reveals a necessary documentation correction
- `.gitignore`
- `.codex/progress.md`
- `AGENTS.md` only when improving durable Codex instructions for this repository

Do not edit:

- Git metadata
- generated cache directories
- `.rumdl_cache/**`
- unrelated editor settings
- files outside the allowed scope unless the user explicitly asks

Do not commit or push.

## Documentation authority

When implementation requirements are unclear, read the documentation first.

Authority order follows `docs/index.md`.

Current general authority order:

1. `docs/architecture/`
2. `docs/conventions/`
3. `docs/implementation/`

Exceptions:

- Document splitting, file naming, and document ownership follow `docs/conventions/document_conventions.md`.
- Naming follows `docs/conventions/naming_conventions.md`.
- `docs/architecture/principles.md` defines top-level architecture principles and must not be contradicted.

## Implementation order

Follow `docs/implementation/plan.md`.

Default implementation order:

1. Workspace and crate skeleton
2. `klingsor-domain`
3. `klingsor-nav`
4. `klingsor-waveform`
5. `klingsor-engine`
6. `klingsor-cli`
7. crate-level tests and end-to-end tests
8. documentation and examples review

Do not skip ahead to higher-level crates before lower-level public surfaces compile and have tests.

## Architecture boundaries

Preserve the crate responsibilities in `docs/architecture/crate_mapping.md` and `docs/implementation/crate_layout.md`.

Important boundaries:

- `klingsor-domain` must not depend on internal crates.
- `klingsor-nav` must depend only on `klingsor-domain` among internal crates.
- `klingsor-nav` owns frames, time scales, Earth orientation, navigation data, broadcast ephemeris evaluation, and LNAV message generation.
- `klingsor-waveform` must not depend on `klingsor-engine`.
- `klingsor-engine` must not depend on `klingsor-cli`.
- `klingsor-cli` owns user-facing config parsing and command wiring.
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

Do not introduce deprecated or ambiguous alternatives unless documenting an unresolved naming issue in `docs/issues.md`.

## Rust implementation rules

Use safe Rust unless there is a documented reason not to.

Keep public APIs minimal.

Do not add dependencies unless they are needed for the current implementation slice.

If adding a dependency, record the reason in `.codex/progress.md`.

Prefer explicit validation errors over silent normalization.

Do not hide invariant violations by defaulting values.

Keep tests close to the crate that owns the behavior.

## Reference validation

Use MRTKLIB as the independent reference implementation for RINEX Navigation, satellite position/clock, and LNAV validation.
Do not use RTKLIB as the reference.

MRTKLIB is a test oracle only:

- Do not add MRTKLIB as a build or runtime dependency of any workspace crate.
- `cargo test` must not require building or linking MRTKLIB.
- Store MRTKLIB-derived values as fixtures that Rust tests compare against, and record the MRTKLIB version used.
- Keep fixture generators and MRTKLIB round-trip validation tools under `tools/`.

See `docs/implementation/runtime_binding.md` for the validation list.

## Issue handling

Use `docs/issues.md` only for intrinsic unresolved design or implementation issues.

Do not record task provenance, migration notes, source comparison notes, or session logs in `docs/issues.md`.

Use `.codex/progress.md` for session progress, validation logs, assumptions, and next actions.

If an issue is non-blocking for the current slice, document the assumption in `.codex/progress.md` and continue.

Ask the user only when the issue blocks useful work across the current implementation slice or would force broad caveats throughout the implementation.

## Validation

After implementation edits, run available checks.

Preferred checks:

```sh
cargo fmt --check
cargo test
```

If Markdown files were edited, also run:

```sh
rumdl check docs
```

If a tool is unavailable, record that explicitly in `.codex/progress.md`.

## Done criteria

A session is done only when:

- the current implementation slice compiles or the compile failure is explicitly recorded
- relevant tests exist for implemented behavior
- architecture crate boundaries remain intact
- public names follow `docs/conventions/naming_conventions.md`
- `.codex/progress.md` records completed work, validation status, remaining work, and blocking questions
