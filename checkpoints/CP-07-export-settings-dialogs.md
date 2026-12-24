# CP-07 — Export flows, settings, dialogs

**Status:** Complete
**Blocked by:** CP-06

## Goal

Everything between "I have assignments" and "the patch is on disk", plus persistence — with the Python GUI-coupled export validation moved into core (fix-forward item 5).

## Scope

### Core additions (pure, tested without GUI)

- `validate_assignments` port [1526–1556]: no-actions check; inactive-target-plugin warning list (10-item preview truncation); keyword-plugin verification (`fallout4.esm` exempt), 8-item preview truncation. Returns required prompts, not side effects.
- `prepare_export` port [1642–1695]: runs audit, applies choice (`safe` drops all flagged; `replace` drops broad-flagged and collects `keywordsToRemove`; `all` keeps everything + one more confirm; `cancel` aborts), replace-mode RobCo-INI re-add warning, removal re-add risk prompts, empty-plan check. Prompt requirements returned as data.
- Decision-matrix tests: every choice × exact/broad finding combinations; truncation previews; empty-result abort.

### GUI export flows

- Audit dialog [1571–1640]: read-only viewer + export 4-choice mode; status labels verbatim (`Potential overlap`, `Already assigned`, `Different profile`, `Clear`).
- Save RobCo INI as… [1697–1718]: rfd save dialog, default filename `VoiceFX_Patcher_Studio.ini`, parent dir creation, OSError dialog, status string verbatim.
- Create MO2-ready patch mod [1720–1766]: mods-root resolution (instance → `mods` detection → folder dialog), name sanitize (`/` and `\` → `_`), overwrite confirm, writes `F4SE/Plugins/RobCo_Patcher/armor/VoiceFX_Patcher_Studio.ini` + `README.txt` (content verbatim [1748–1754]), "Open this folder?" via the `open` crate.
- Scan-warnings dialog: first 15 + `…and {n} more warnings.` [1294–1298].
- Custom profile dialog [1504–1524]: field prompts, 1–6 hex FormID validation, error text verbatim.
- Help dialog [1768–1781]: text verbatim.

### Settings

- Exact paths [1123–1129]: Windows `%APPDATA%\VoiceFX Patcher Studio\settings.json`; Linux `~/.config/voicefx-patcher-studio/settings.json` (same dir names as Python so existing users' settings survive).
- Keys: `mo2_instance`, `game_path`, `extra_path`, `profile`, `active_only`; save on change, restore on start with profile refresh [1131–1157].
- Round-trip test + a test that a Python-written settings file loads unchanged (migration).

## Verification

```bash
cd rust && cargo test --workspace
```

Manual smoke of both export paths against the synthetic MO2 fixture; exported INI diffed against CP-05 parity output.

## Completion log

**Completed 2026-12-24.**

- **Core (`export.rs`, fix-forward #5):** `validate_assignments` + `prepare_export` as pure functions — Python's GUI-inline message-box logic now returns data (`ExportPlan::{Blocked, Cancelled, Ready}` + ordered `Confirmation`s with titles/messages verbatim). Preview truncation formats match Python (`a, b, … and N more`, 10-item inactive cap, 8-item keyword cap, 12-bullet re-add preview). Audit choices Safe/Replace/All applied exactly as Python's `_prepare_export`; RobCo-INI-sourced exact findings trigger the replace confirmation.
- **Python bug found by the new decision-matrix tests:** RobCo-INI-sourced exact audit findings never matched assignment keys whose FormID contains a hex letter A–F — Python keyed them fully casefolded but looked up with the assignment key's uppercase hex (`p.esl|00080b` ≠ `p.esl|00080B`). The plugin-source path was unaffected. Fixed in `audit.rs` by lowercasing both map sides; regression-covered by the export tests (the ported Python audit test used the unaffected path, which is why 20 Python tests missed it).
- **GUI export flows:** audit dialog gained the export mode (four choices + Cancel, X-close = Cancel, choice table from the CP-06 polish); Save RobCo INI as… (rfd dialog, Python default filename + filters, parent mkdir, status + info strings verbatim); Create MO2-ready patch mod (mods-root resolution incl. picker fallback, name prompt with Python default "VoiceFX Patcher Studio - Generated", `/`→`_` sanitization, overwrite confirm, `F4SE/Plugins/RobCo_Patcher/armor/VoiceFX_Patcher_Studio.ini` + verbatim README.txt, open-folder offer via the `open` crate). All prompts render as egui windows with deferred actions.
- **Settings (`settings.rs`):** Python-exact paths (`%APPDATA%\VoiceFX Patcher Studio\settings.json` / `~/.config/voicefx-patcher-studio/settings.json`), same five keys, `serde(default)` per-key tolerance = Python's `data.get(key, default)`. Restored on startup (+ profile refresh); saved on browse, profile change, and scan start (Python's triggers). Tests: round-trip, Python-written file migration, missing-key/file defaults.
- **Deviations:** scan-warnings dialog shows the full scrollable list instead of Python's 15-item cap (pre-approved in scan §8 #13); export blocked/info popups replace Python's modal message boxes one-to-one as egui windows.

**Verification:** `cargo test --workspace` ✅ **112 tests** (102 core incl. 10 new export decision-matrix tests + 7 gui state-op + 3 settings), 0 failures · parity ✅ byte-identical · clippy ✅ 0 warnings · smoke run ✅ no panic. **Visual sign-off of the export flows is yours** — the dialog chain (audit choices → confirmations → file dialogs) is interactive by nature.

**Deviations from scope:** none beyond those logged above.
