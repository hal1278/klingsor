## Scope

The current working directory is the repository root.

Use only files available under this repository unless the user explicitly provides additional context. Do not rely on unstated assumptions or external migration context.

## Primary task

Develop the repository through small, working, tested changes that preserve the documented architecture boundaries. Prefer a working, tested baseline over speculative abstraction.

## Edit scope

Allowed to edit:

- `Cargo.toml`, `Cargo.lock`
- `crates/**`, `tests/**`, `examples/**`
- `tools/**` for reference validation tools and fixture generators
- `docs/**` alongside changes that settle or refine documented behavior
- `.gitignore`
- `AGENTS.md` when improving durable repository instructions

Do not edit Git metadata, generated cache directories (`.rumdl_cache/**`), unrelated editor settings, or files outside the allowed scope unless the user explicitly asks.

Do not commit or push unless the user explicitly asks.

## Workflow (GitHub Issues and PRs)

- Track concrete design or dependency proposals with the `proposal` label; record decisions in issue comments, apply `proposal-accepted` once approved, and continue tracking implementation there.
- Split large features into sub-issues when needed; link single-PR completions with `Closes #<issue>`.
- Use descriptive Milestone names (such as `Minimum Positioning Simulator`) rather than custom shorthand identifiers (such as `M1` or stage codes).
- Keep open questions, library evaluations, and task checklists in GitHub Issues rather than duplicating them in Markdown files.
- Update relevant `docs/` files in the same PR when settled architecture or behavior changes.

## Documentation authority

When implementation requirements are unclear, read `docs/` and relevant GitHub Issues first. Follow the authority order and conventions in `docs/index.md` (`docs/architecture/` > `docs/conventions/` > `docs/implementation/`, with `docs/architecture/principles.md`, `docs/conventions/document_conventions.md`, and `docs/conventions/naming_conventions.md` as authoritative for their areas).

Keep `docs/` focused on settled design intent, invariants, and external contracts; do not mirror struct fields, function signatures, or file layouts when code and Rustdoc are the source of truth.

Report any inconsistencies you discover within or between design documents, or between the documented design and the implementation, with references to the conflicting sources. Confirm before proceeding if an inconsistency affects a decision in the current task; otherwise report it without blocking work.

## Architecture and naming boundaries

Preserve the crate boundaries in `docs/architecture/crate_mapping.md` and the naming rules in `docs/conventions/naming_conventions.md`:

- Internal dependency direction: `klingsor-domain` <- `klingsor-nav` <- `klingsor-rinex`; `klingsor-waveform` depends only on `klingsor-domain` and `klingsor-nav`; `klingsor-engine` depends only on `klingsor-domain`, `klingsor-nav`, and `klingsor-waveform`; `klingsor-cli` wires `klingsor-engine` and `klingsor-rinex`.
- Keep `klingsor-nav` and `klingsor-engine` independent of external navigation file formats (such as RINEX), and keep `klingsor-waveform` independent of runtime inventory types.
- Do not introduce deprecated or ambiguous alternatives to documented names without resolving the change in a GitHub Issue.

## Rust implementation rules

- Use safe Rust unless there is a documented reason not to.
- Keep public APIs minimal.
- Do not add dependencies unless they are needed for the current change; document the rationale in the relevant issue or PR.
- Verify external format and signal-standard edge cases against primary specifications rather than assuming stricter rules.
- Prefer explicit validation errors over silent normalization; do not hide invariant violations by defaulting values.
- Before adding constants, unit conversions, or shared domain helpers, check existing lower-layer crates (`klingsor-domain`, `klingsor-nav`) and reuse them—or extract pure shared operations to the owning crate—instead of re-implementing them.
- Keep tests close to the crate that owns the behavior.

## Reference validation

Use MRTKLIB (not RTKLIB) as the independent test oracle for RINEX Navigation, satellite position/clock, and LNAV validation, and PocketSDR for PRN/IQ format compatibility and end-to-end verification:

- Do not add MRTKLIB as a build or runtime dependency of any workspace crate, and keep `cargo test` independent of building or linking MRTKLIB.
- Keep fixture generators and validation tools under `tools/`, and store MRTKLIB-derived values as checked-in fixtures with the MRTKLIB commit recorded (see `docs/implementation/runtime_binding.md`).

## Validation

After edits, run available checks:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets
cargo test
```

If Markdown files were edited, also run:

```sh
rumdl check .
```
