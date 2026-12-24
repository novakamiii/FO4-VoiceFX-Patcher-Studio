# CP-06 — GUI shell (egui/eframe) + real scan cancellation

**Status:** Complete
**Blocked by:** CP-05
**Requires:** GUI toolkit decision confirmed (default: egui/eframe + rfd — see plan §5)

## Goal

The full main window over the completed core, with the Python cancellation defect fixed (scan §8 finding 1: `_cancel_scan` was dead code).

## Scope

### Window & panels (layout parity with `VoiceFXStudio._build_ui` [993–1121])

- Main window 1280×820, min 980×640, title `VoiceFX Patcher Studio {version}`.
- Scan-sources panel: MO2 instance path + Browse, MO2 profile combo + Refresh profiles, Fallout 4 folder + Browse, additional plugin folder + Browse, "Only scan plugins enabled in the selected MO2 profile" checkbox, **Scan plugins** button.
- Filter bar: search entry, "Helmet-like only" (default ON), Select visible / Clear selection.
- Armor table, 6 columns with Python widths (armor 270, plugin 180, formid 90, profile 190, status 85, source 105); multi-select.
- Action bar: Assign selected to profile → / Auto-assign suggestions / Remove selected profile / Remove all VoiceFX / Clear action.
- Profile picker: search entry, category combo ("All categories" + discovered), list with `◆ ` prefix for discovered profiles, detail pane (description / Keyword / Form / Category), "Add custom keyword profile…" button.
- Export panel: assignment-count label, Audit… / Create MO2-ready patch mod… / Save RobCo INI as… buttons, output-path hint line.
- Status bar: status text, record counts, progress indicator.

### Scan worker

- OS thread + mpsc (`progress` | `done` | `error` messages), same as Python [1224–1257].
- **Fix-forward:** `AtomicBool` cancellation token, checked inside `collect_plugin_candidates` and the GRUP walk/parse loop; second Scan click sets it and the scan actually stops (Python set it but never read it).
- Progress strings verbatim: `Finding plugins in {root} ...`, `Reading plugin {i}/{n}: {name}`.

### State ops (port of [1400–1502])

Assign, auto-assign, remove selected profile, remove all known VoiceFX, clear action (with confirm when nothing selected), double-click jumps to suggested profile, status-line messages verbatim, rescan rebinding of surviving assignments/removals (`_finish_scan` logic [1259–1298]).

### Pure-logic extraction (unit-testable)

- Row derivation: profile-column text incl. `REMOVE all VoiceFX`, `REMOVE: …`, `Suggested: …`, `—`; status column `Enabled`/`Inactive`/`Unknown`; helmet-filter regex [1300–1301].
- Rescan rebind: pure function over (old assignments, new items, new profiles).
- Cancellation: `collect_plugin_candidates` accepts a cancel token — integration test scans a deep synthetic tree, cancels mid-scan, asserts early stop.

## Verification

```bash
cd rust && cargo test -p voicefx-gui && cargo test -p voicefx-core
```

Manual smoke: `cargo run -p voicefx-gui` against a synthetic MO2 fixture tree. This machine is headless — I will verify layout via `xvfb-run` + screenshot if available; otherwise the visual check is yours to confirm. `wine` is installed for the CP-08 Windows smoke test.

## Completion log

**Completed 2026-12-24.** Built across the forked session: the pre-fork work landed the bulk of the GUI; this session fixed the reported action-bar defect and closed the checkpoint.

- **Shell (pre-fork work, verified intact):** top header, scan-sources panel (paths + Browse + profile combo + active-only checkbox + Scan/Cancel button), filter bar with Select visible / Clear selection, armor table (`egui_extras` TableBuilder, 6 columns at Python widths, ctrl/normal multi-select, double-click jumps to the suggested profile), profile picker (search + category filter + `◆ ` discovered prefix + detail pane + add-custom), export panel, About/Help and confirmation dialogs. GUI is headless-free `voicefx-gui`; `[[bin]]` rename to `VoiceFX_Patcher_Studio` stays with CP-08.
- **Real scan cancellation (fix-forward #1):** `AtomicBool` threaded through `parse_plugin`'s GRUP walk *and* `collect_plugin_candidates` (core: `PluginParseError::Cancelled` + silent stop; three new core tests: walk abort, immediate stop, mid-scan stop via progress callback). GUI: worker thread + mpsc (`Progress`/`Done`/`Error`), second Scan click becomes "Cancel scan", status strings verbatim ("Cancelling current scan…", "Scanning plugin folders…", "Finding plugins in …", "Reading plugin i/n: name").
- **State ops:** assign, auto-assign, remove selected profile, remove all VoiceFX, clear (with confirm dialog when nothing selected), rescan rebinding via `rebind_state`, suggestions attached post-rebuild — 7 unit tests in `state.rs` covering row derivation, tri-state status column, helmet filter, search, picker filtering, rebind survival, suggestion attachment.
- **Defect fixed (user-reported):** the five action-bar buttons were invisible once armor records loaded. Cause: `armor_table` wraps the table in a `egui::ScrollArea::both()`, which greedily fills all remaining CentralPanel height — the `action_bar` rendered after it landed below the visible area (and `status_bar`, a bottom panel added *after* the CentralPanel, suffered the same squeeze). Fix: `update()` now adds all panels before the CentralPanel — status bar first (outermost bottom), then a dedicated bottom `action_bar` panel (docking above the status bar, matching the Python order table → action bar → status) — and the CentralPanel ends with the table, so the ScrollArea filling the remainder is now correct behavior.
- **Smoke test:** app runs under the live X display for 6 s without panicking (one brief window flash on the user's screen — this machine has `DISPLAY=:1`, so the "headless" assumption in the scope note above was wrong).

**Verification:** `cargo test --workspace` ✅ **99 tests passed, 0 failed** (92 core incl. 3 new cancellation tests + 7 gui state-op tests) · parity harness ✅ byte-identical · clippy ✅ 0 warnings · formatted · smoke run ✅ no panic.

**Deviations from scope:** the action bar lives in a docked bottom panel rather than inline under the table (egui has no "everything except X" fill; docking preserves the Python visual order exactly). The "Helmet-like only" default and all other UI text verified against the Python strings during the pre-fork build. **Visual sign-off of the restored action bar is still yours** — run `cargo run -p voicefx-gui` and confirm the five buttons sit between the table and the status bar.
