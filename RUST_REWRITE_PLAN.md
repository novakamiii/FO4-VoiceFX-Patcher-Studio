# Rust Rewrite Plan — VoiceFX Patcher Studio

Companion to [`RUST_REWRITE_SCAN.md`](RUST_REWRITE_SCAN.md) (the repository scan that motivates this plan).
Status: **approved for execution, one checkpoint at a time.**

## 1. Ground rules

1. **Parity first.** Port the Python behavior, including warning strings, INI output bytes, and suggestion results, before improving anything. The 20 Python tests in `test_core.py` are the contract; they are ported before any GUI exists.
2. **Byte-parity gate on `build_ini`.** For a shared fixture corpus, the Rust INI emitter must produce byte-identical output to the Python `build_ini` (checkpoint CP-05).
3. **Fix-forward list** (Python defects from the scan §8) are fixed *in the Rust version*, not ported:
   - Dead scan cancellation → real cancellation token (CP-06).
   - Whole-file heap parsing → `&[u8]` core API behind a thin file-reading wrapper, mmap-ready (CP-02).
   - Duplicated zlib logic → one `decode_record_payload` helper (CP-01).
   - String-keyed domain (`"plugin|FORMID"` casefolded everywhere) → typed `FormRef` keys with one normalization point (CP-01).
   - GUI-coupled export validation (`_validate_assignments` / `_prepare_export`) → pure core functions, GUI only prompts (CP-07).
   - Version strings scattered → single source `CARGO_PKG_VERSION` (CP-00 onward, enforced CP-08).
4. **Out of scope for v1 parity** (do not add): localized `FULL` name resolution via `Strings/` files, new features, UI redesign. Parity first; improvements are separate decisions after CP-08.
5. **No commits or pushes without your say-so.** Suggested cadence: one commit per completed checkpoint, on your go-ahead.
6. The workspace lives at the **repository root** (moved from `rust/` after CP-07; the 1.0.0 Python edition is archived under `python/` and deprecated).

## 2. Target layout

```
├── Cargo.toml                  # workspace (repository root)
├── checkpoints/                # CP-00 … CP-08 markdown files (status + logs live here)
├── crates/
│   ├── voicefx-core/           # parsing, MO2 logic, profiles, audit, INI emit — no GUI deps
│   │   └── tests/              # ported fixtures + tests; parity harness
│   └── voicefx-gui/            # egui/eframe frontend, settings, dialogs
├── tools/                      # parity_dump.py (byte-parity harness)
└── python/                     # deprecated 1.0.0 Python edition (reference)
```

Toolchain: stable Rust (1.94.1 verified on this machine, Linux host). **The release Windows EXE is cross-compiled locally** (`x86_64-pc-windows-gnu` via mingw-w64, one `pacman` install away — see CP-08), motivated by Nexus Mods false-flagging the PyInstaller binary: a native Rust PE with plain system-DLL imports and no packer is the whole point of the rewrite's packaging story. CI builds on `windows-latest` are a verification canary only, not the release source.

## 3. Conventions

- Every `.rs` file starts with `// SPDX-License-Identifier: GPL-3.0-only` (matches the project's Python convention). GPL-3.0-only carries over.
- Edition 2021, rustfmt defaults, clippy clean for `voicefx-core`.
- Parsing never panics on malformed input: errors are `Result` values (`thiserror` enums in core). Warnings are collected strings, preserved **verbatim** from Python (list per checkpoint).
- Tri-state "active/unknown" is `Option<bool>` or an explicit enum — never conflated.
- One normalization point for plugin|FormID keys (`FormRef::key()`), used everywhere Python used `casefold()`-ed strings.

## 4. Checkpoints

Each checkpoint has its own file in `checkpoints/` with scope, tasks, exact verification commands, and a completion log. **I stop and report after each completed checkpoint.**

| CP | File | Scope | Key verification |
|---|---|---|---|
| 00 | [CP-00-workspace-bootstrap.md](checkpoints/CP-00-workspace-bootstrap.md) | Cargo workspace, crate skeletons, gitignore, rust/README | `cargo build && cargo test` green |
| 01 | [CP-01-core-primitives.md](checkpoints/CP-01-core-primitives.md) | Constants, text decode, subrecord iterator (XXXX), zlib payloads, TES4 header, FormID ownership/resolution, fixture builders | Unit tests for each primitive |
| 02 | [CP-02-plugin-parsing.md](checkpoints/CP-02-plugin-parsing.md) | `parse_plugin` full port: GRUP walk, ARMO/KYWD, KWDA, deleted-record skip | Ported Python tests + new malformed/compressed tests |
| 03 | [CP-03-mo2-layer.md](checkpoints/CP-03-mo2-layer.md) | plugins.txt/modlist.txt, path resolution, candidate collection, virtual-Data winner | MO2 priority matrix (5 tests) + warning strings verbatim |
| 04 | [CP-04-profiles-suggestions.md](checkpoints/CP-04-profiles-suggestions.md) | Profile model, 18 built-ins, discovery, headwear heuristics | Suggestion corpus tests, identical outputs |
| 05 | [CP-05-robco-ini-audit.md](checkpoints/CP-05-robco-ini-audit.md) | RobCo INI scan/parse, `build_ini`, audit, re-add risks | **Byte-identical INI parity harness** |
| 06 | [CP-06-gui-shell.md](checkpoints/CP-06-gui-shell.md) | egui shell, scan thread + real cancellation, table, picker, assignment state | State-op unit tests + manual smoke test |
| 07 | [CP-07-export-settings-dialogs.md](checkpoints/CP-07-export-settings-dialogs.md) | Export flows, audit dialog choices, settings JSON, MO2 mod creation, help | Export decision matrix tests |
| 08 | [CP-08-packaging-ci.md](checkpoints/CP-08-packaging-ci.md) | **Local Windows cross-compile as release path** (Nexus false-flag avoidance), binary hygiene, CI as canary, README cutover | GNU-target build + DLL import check + wine smoke + scan §9.5 checklist |

Dependency order: 00 → 01 → 02 → 03 → 04 → 05 are strictly sequential (core). 06–07 build on 05. 08 last.

## 5. Open decisions

| Decision | Default | When it blocks |
|---|---|---|
| GUI toolkit | **egui/eframe + rfd** (per scan §9.2) | Before CP-06 starts — say so anytime before then |
| Windows release build | **Local cross-compile, `x86_64-pc-windows-gnu`** (mingw-w64); `cargo-xwin`/MSVC only as fallback; CI is a canary | CP-08 (rationale: Nexus AV false-flagged the PyInstaller EXE) |
| Rust release version number | Your call at cutover (2.0.0 suggested) | CP-08 |
| Repo/branch | Same repo, workspace at root, work on `main` locally | Now — object if you want a branch/repo |
| Commit cadence | I don't commit; you say "commit" at checkpoints | Ongoing |

## 6. Execution protocol (per checkpoint)

1. Read the checkpoint file; implement exactly its scope (no drive-by scope creep).
2. Run its verification commands; read the output.
3. Update the checkpoint file: status → Complete, fill the completion log (what landed, test counts, deviations).
4. Report back here and **stop** for your review before starting the next checkpoint.
