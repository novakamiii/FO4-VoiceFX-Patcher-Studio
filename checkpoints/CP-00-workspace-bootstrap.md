# CP-00 — Workspace bootstrap

**Status:** Complete
**Blocked by:** nothing (first checkpoint)

## Goal

A compiling, testing Cargo workspace with both crate skeletons and no logic — the frame everything else hangs on.

## Scope

1. `Cargo.toml` — workspace with members `crates/voicefx-core`, `crates/voicefx-gui`; workspace-level `edition = "2021"` and shared `[workspace.package]` version tied to the app version (source of truth for later checkpoints).
2. `crates/voicefx-core` — library crate. `src/lib.rs` with module stubs (`constants`, `text`, `subrecord`, `formid`, `plugin`…) as `pub mod` placeholders with `// CP-01` markers. SPDX header. Dependency: `thiserror` (declared now, used CP-01).
3. `crates/voicefx-gui` — binary crate with a `main` that prints a stub line (GUI framework arrives CP-06; no egui dependency yet).
4. Root `.gitignore`: add `target/` and `checkpoints/*.bak` style entries (keep minimal: `target/`).
5. `rust/README.md` — build/test/run commands, layout note, pointer to `RUST_REWRITE_PLAN.md`.

## Out of scope

Any ported logic, GUI framework, CI.

## Verification

```bash
cd rust && cargo build && cargo test
```

- Both commands exit 0 (`cargo test` may report 0 tests).
- `cargo clippy --workspace` no errors (warnings acceptable at this stage).

## Completion log

**Completed 2026-12-24.**

- Workspace `Cargo.toml`: members `voicefx-core` + `voicefx-gui`; `[workspace.package]` version `2.0.0` (marked for confirmation at CP-08), edition 2021, license GPL-3.0-only; `[workspace.dependencies]` pins `thiserror = "2"` (resolved to 2.0.24).
- `voicefx-core`: lib crate with 11 scaffold modules (`constants`, `text`, `subrecord`, `formid`, `plugin`, `mo2`, `profiles`, `suggest`, `robco`, `ini`, `audit`), each an SPDX-headed stub with its owning checkpoint noted in the doc comment.
- `voicefx-gui`: bin crate, stub `main` printing app + version; no egui dependency yet (arrives CP-06). `[[bin]]` name deliberately unset until CP-08 (`VoiceFX_Patcher_Studio`).
- `.gitignore`: appended `target/` (the user's uncommitted entries for the two publishing docs were preserved untouched).
- `rust/README.md`: layout + commands + pointers to plan/scan docs.
- `Cargo.lock` generated at `rust/` and intentionally **not** ignored (application workspace — lockfile gets committed).

**Verification:** `cargo build` ✅ clean · `cargo test` ✅ 0 tests, ok · `cargo clippy --workspace --all-targets` ✅ no warnings · `cargo run -p voicefx-gui` ✅ prints `VoiceFX Patcher Studio 2.0.0 — scaffold build.`

**Deviations from scope:** none.
