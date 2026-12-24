# VoiceFX Patcher Studio — Repository Scan for Rust Rewrite

Scan date: 2026-12-24 · Scope: full repository at commit `7a79959` ("Initial commit"), `main` branch.

## 1. Executive summary

VoiceFX Patcher Studio is a **single-file Python 3.10+ desktop application** (Tkinter GUI, stdlib only — zero pip dependencies) that scans Fallout 4 plugin files (ESP/ESL/ESM), lets the user assign or remove VoiceFX Framework audio-profile keywords on armor records, audits existing VoiceFX/RobCo Patcher assignments for conflicts, and exports RobCo Patcher INI files as standalone files or ready-made MO2 mods.

- **Size:** ~1,786 lines of application code, ~354 lines of tests (20 tests, all passing), ~2,470 lines total including docs/build scripts.
- **Architecture:** one module containing (a) binary ESP parsing, (b) MO2 virtual-filesystem emulation, (c) RobCo INI parsing/emission, (d) conflict audit, (e) the entire Tkinter GUI — all in `voicefx_patcher_studio.py`.
- **Rewrite difficulty:** the core logic is compact, deterministic, and well-covered by tests that build synthetic plugins from raw bytes — this ports cleanly. The GUI is the bulk of the code (lines ~952–1786) and is the main design decision (toolkit choice).
- **License:** GPL-3.0-only. The Rust rewrite inherits it.
- **State:** repo is clean except for an uncommitted `.gitignore` change (adds `PUBLISHING_GUIDE.md` and `NEXUS_PAGE_DRAFT.md` to ignores).

## 2. Repository inventory

| File | Lines | Role |
|---|---|---|
| `voicefx_patcher_studio.py` | 1,786 | Entire application: parsing, MO2 logic, audit, GUI |
| `test_core.py` | 354 | 20 unit tests (core logic only; no GUI tests) |
| `README.md` | 142 | User + developer documentation (fairly complete) |
| `CHANGELOG.md` | 15 | 1.0.0 first-release notes |
| `requirements.txt` | 2 | Documentation only — no third-party runtime deps |
| `requirements-build.txt` | 2 | `pyinstaller==6.22.3` (build only) |
| `run.sh` | 4 | Linux launcher (`python3 voicefx_patcher_studio.py`) |
| `build_windows.bat` | 31 | Windows dev build: pip install → tests → PyInstaller onefile |
| `windows_version_info.txt` | 27 | PyInstaller EXE version resource (v1.0.0) |
| `.github/workflows/build-windows.yml` | 107 | Tag-triggered CI: tests → PyInstaller → ZIP + SHA256 → draft GitHub Release + source ZIP |
| `AI_DISCLOSURE.md`, `PUBLISHING_GUIDE.md`, `NEXUS_PAGE_DRAFT.md` | — | Distribution/compliance docs (not code) |
| `LICENSE` | — | GPL-3.0-only |

No sample `.esp/.esl/.esm` files are in the repo; all tests construct synthetic plugin binaries in-memory.

## 3. Feature surface (what a rewrite must reproduce)

1. **Scan sources** — MO2 instance (or its `mods/` folder), Fallout 4 game root (or `Data/`), one additional plugin folder. Optional "active plugins only" mode.
2. **Plugin parsing** — reads TES4 headers (masters, flags, ESL bit), walks GRUP tree, extracts plugin-owned `ARMO` and `KYWD` records with EDID/FULL names, plus `KWDA` keyword arrays on ARMO records.
3. **MO2 virtual Data resolution** — for each plugin filename found in multiple places, picks the effective file: Overwrite dir → highest-priority *enabled* mod per `modlist.txt` → physical `Data/` → additional folder. Uses profile `plugins.txt` for active/inactive status; warns when `modlist.txt` is missing.
4. **Profile discovery** — 18 built-in profiles hardcoded (`BUILTIN_PROFILES`, lines 43–62), plus discovery of `VoiceFX_*` (excluding `VoiceFXFramework`) and `ma_*_helmet` keywords in scanned plugins; user-added custom keyword profiles.
5. **Headwear heuristic suggestions** — regex-based (`suggest_profile`, lines 751–812): only headgear-named records; dedicated power-armor helmet mapping (T-45/51/60, X-01, Raider) before generic helmet/mask/respirator/cloth chains. Deliberately conservative (documented anti-false-positive rules).
6. **Assignment model** — assign profile to selected records; remove one selected profile; remove *all* known VoiceFX profiles; clear actions. Assignments/removals survive re-scans via rebinding by key.
7. **Conflict audit** — exact matches (loaded plugin KWDA on the same armor FormID; explicit `filterByArmors` RobCo rules) and "broad" matches (RobCo rules adding VoiceFX keywords without naming armors). Pre-export modal offers: export non-conflicting only / replace exact assignments (emits `keywordsToRemove`) / export all anyway / cancel. Separate check warns when other RobCo INIs may re-add a removed profile.
8. **Export** — (a) Save INI via file dialog; (b) create an MO2 mod folder `F4SE/Plugins/RobCo_Patcher/armor/VoiceFX_Patcher_Studio.ini` + `README.txt`, then optionally open the folder in the OS file manager.
9. **UI extras** — search/filter of armor table (incl. "Helmet-like only" toggle), searchable + category-filtered profile picker with detail pane, settings persistence (JSON), status bar + progress, About/Help dialog, scan-warnings dialog.
10. **Explicit non-goals** (per README/help): never edits ESP/ESL/ESM files, no network access, no ESP/ESL output — INI only.

## 4. Architecture map (current code)

All in `voicefx_patcher_studio.py`. Line numbers are anchors for porting.

### 4.1 Pure logic (ports 1:1)

| Concern | Functions | Lines |
|---|---|---|
| Text decoding (NUL-terminated; UTF-8 → CP1252 → Latin-1-replace) | `decode_text` | 65–74 |
| Subrecord iteration incl. `XXXX` extended-size | `iter_subrecords` | 77–98 |
| Record payload decode (zlib when flag `0x00040000`; EDID + non-localized FULL) | `decode_record_fields`, `decode_subrecords` | 101–118, 232–240 |
| TES4 header (flags, MAST list) | `parse_plugin_header` | 192–204 |
| Plugin-ownership rule for FormIDs (normal + ESL 12-bit rule) | `is_plugin_owned` | 207–216 |
| FormID → `plugin|FORMID` resolution via masters | `resolve_plugin_form_reference` | 219–229 |
| ARMO `KWDA` keyword-ref extraction | `parse_armor_keyword_refs` | 243–254 |
| Full plugin parse (recursive GRUP walk; skips deleted records via flag `0x20`) | `parse_plugin` | 257–302 |
| `plugins.txt` / `modlist.txt` parsing (`*` prefix / `+`/`-` prefix, BOM-tolerant) | `parse_plugins_txt`, `parse_modlist` | 305–335 |
| MO2 path/profile discovery, game Data resolution, plugin walking | `resolve_mo2_paths`, `discover_mo2_profiles`, `resolve_game_data`, `walk_plugins` | 338–377 |
| Candidate collection + virtual-Data winner selection | `collect_plugin_candidates` | 390–517 |
| RobCo INI path check (`…/F4SE/Plugins/RobCo_Patcher/armor/*.ini`, any depth) | `_is_robco_armor_ini` | 520–525 |
| Form-ref normalization (`0X` stripping, 6-digit hex) | `_normalize_form_ref`, `_ini_form_list` | 528–545 |
| RobCo rule parsing (`keywordsToAdd` / `filterByArmors` on one line; broad-rule detection) | `parse_robco_armor_ini` | 548–575 |
| Effective RobCo INI layer selection (same winner rules as plugins, per relative path) | `collect_robco_armor_configs` | 578–664 |
| Profile model, built-ins, discovery | `Profile`, `load_profiles` | 678–727 |
| Headwear suggestion heuristics | `suggest_profile` | 751–812 |
| INI emission (grouped by plugin, sorted by FormID; `keywordsToRemove`/`keywordsToAdd`; remove-only takes precedence) | `build_ini` | 815–860 |
| Audit + removal re-add risk | `find_existing_assignments`, `find_removal_readd_risks` | 863–949 |

### 4.2 State model (dataclasses → Rust structs)

- `PluginRecord` — signature, raw_form_id (u32), local FormID (6-hex string), EDID, FULL name.
- `PluginInfo` — path, source, mod_name, header_flags, masters, records, armor_keyword_refs, active (tri-state `bool | None`), warning.
- `ExistingArmorKeyword` — armor `plugin|form`, resolved keyword ref, source mod, active.
- `ExistingRobCoRule` — file, source, mod, active, line number, armor_refs, profile_refs, `broad` flag, raw line.
- `Profile` — name, edid, plugin, form_id, category, description, `discovered`; key = `plugin.casefold()|FORMID`.
- `ArmorItem` — plugin, local form_id, name, EDID, source, mod_name, active, suggestion, backing record.
- `AuditFinding` — armor key, proposed vs existing profile, source label, kind (`exact`|`broad`), `same_profile`.
- **Keys everywhere are lowercase-plugin + uppercase 6-hex FormID strings** (`"plugin|00080B"`). In Rust, prefer a typed `FormRef { plugin: String, form_id: u32 }` with a `CaseInsensitive`-keyed map or normalized ASCII-lowercase key — the string keys work but invite collisions/bugs.
- **Tri-state `bool | None` for "active/unknown"** appears throughout — maps to `Option<bool>` / a three-variant enum.

### 4.3 GUI (`VoiceFXStudio(tk.Tk)`, lines 952–1786)

- Single window 1280×820 (min 980×640), ttk "clam" theme. Panes: scan-source panel; armor table (Treeview, 6 columns); action bar (assign / auto-assign / remove selected / remove all / clear); profile picker (search + category combo + listbox + detail text); export panel; status bar with indeterminate progress + counts.
- Threading: scan runs in a daemon thread posting `("progress"|"done"|"error", …)` tuples into a `queue.Queue`, polled from the Tk main loop via `after(120ms)`.
- Settings: JSON at `%APPDATA%/VoiceFX Patcher Studio/settings.json` (Windows) or `~/.config/voicefx-patcher-studio/settings.json` (Linux); keys: `mo2_instance`, `game_path`, `extra_path`, `profile`, `active_only`.
- Modal dialogs: audit viewer (read-only or 4-choice export mode), scan-warnings (first 15), several `askyesno`/`askstring` confirmations, folder/file pickers, help text block.
- OS integration: `os.startfile` (Windows) with `xdg-open` fallback (Linux) to open the generated mod folder.

## 5. Domain-critical details a rewrite must preserve exactly

These are the load-bearing behaviors; getting them wrong silently corrupts generated patches.

1. **Constants** (lines 33–40): `RECORD_HEADER_SIZE = 24`, `GROUP_HEADER_SIZE = 24`, compressed-record flag `0x00040000`, ESL header flag `0x00000200`, plugin extensions `{.esp, .esl, .esm}`, output path `F4SE/Plugins/RobCo_Patcher/armor/`.
2. **Plugin ownership rule** (`is_plugin_owned`): a record is "owned" when `raw_form_id >> 24 == master_count`; for ESL-flagged plugins additionally `0x800 <= (form_id & 0xFFFFFF) <= 0xFFF`. Overrides of master records (owner index < master count) must be excluded from the editable list.
3. **FormID resolution** (`resolve_plugin_form_reference`): owner index byte indexes the masters list; index == master count means this plugin; index > master count is unresolvable → skipped. Output format `PluginName|NNNNNN` (6 hex digits).
4. **Compressed records**: 4-byte little-endian uncompressed size prefix, then zlib stream; size must match exactly.
5. **FULL handling**: a 4-byte `FULL` payload is a localized string-table ID and is skipped (name falls back to EDID — documented limitation).
6. **Deleted records**: flag `0x20` on a record → skip entirely (both record lists and KWDA extraction).
7. **MO2 winner precedence** (plugins *and* INIs, same rules): Overwrite → highest-priority **enabled** left-pane mod (only when `modlist.txt` exists; otherwise any MO2 copy is a fallback) → physical `Data/` → additional folder. Disabled mods must **not** shadow Data. Duplicate filenames are conflicts, not errors. When `modlist.txt` is absent, emit the specific "priority could not be verified" warning strings.
8. **RobCo INI grammar** (as consumed): one rule per line, `filterByArmors=<refs>:keywordsToAdd=<refs>` and/or `keywordsToRemove=<refs>`; comma-separated refs; comments start with `;`, `#`, or `//`; `keywordsToAdd` without `filterByArmors` (or any rule relying on other filters) ⇒ **broad rule**. Scanner only treats `F4SE/Plugins/RobCo_Patcher/armor/*.ini` (case-insensitive, at any path depth) as armor rules.
9. **Generated INI format** (`build_ini`): header comments naming `VoiceFX Patcher Studio 1.0.0` and install path; rules grouped under `; <PluginName>` comments, sorted case-insensitively by plugin then numerically by FormID; `; <display name> (<EDID or 'no EDID'>)` comment per record (CR/LF stripped); rule = `filterByArmors=PLUGIN|FORMID[:keywordsToRemove=…][:keywordsToAdd=…]`; remove-only actions take precedence over assignments for the same key. This exact text is a compatibility surface — RobCo and users parse/inspect it.
10. **Audit semantics**: exact findings come from (a) active plugins' KWDA arrays resolved against known profiles and (b) explicit `filterByArmors` RobCo rules; broad findings are per-rule, keyed `"*"`, and attached to every proposed target. Export choices: safe (drop all flagged), replace (drop broad-flagged; add `keywordsToRemove` for exact-existing profiles), all (keep both + one more confirmation). Re-add risk check cross-references removal targets against *other* active RobCo rules.
11. **Suggestion heuristics** (`suggest_profile`): headwear gate regex list, then PA chain before generic chain; the ordering and the negative rules ("patriot"≠"riot", torso pieces excluded) are covered by dedicated tests and were clearly bug-fixed into existence — port the rules and the tests together.
12. **Encoding**: plugin/INI text is decoded UTF-8 first, then CP1252, else Latin-1-with-replacement; `plugins.txt`/`modlist.txt` read with `utf-8-sig` (BOM tolerated). Filenames/keys are matched ASCII-case-insensitively (`casefold`).

## 6. Test suite (porting asset)

20 tests in `test_core.py`, all passing (`python3 -m unittest`, ~0.02 s). They are pure-logic and build synthetic plugin bytes via `subrecord`/`record`/`make_plugin` helpers — these helpers are the blueprint for Rust fixtures.

Coverage:
- ESL/normal ownership + override filtering (2 tests)
- Suggestion negatives (patriot/riot-torso/ranger-torso/APA-torso) and positives (riot helmet → metal; APA → X-01) (3)
- Profile discovery from KYWD + INI output content check (2)
- KWDA extraction with master resolution (1)
- RobCo path depth rule + generated-INI path documentation (2)
- RobCo rule parsing exact/broad (1)
- Audit exact match (1)
- MO2 active status + mods-folder selection (1)
- Remove-only INI (single profile / all profiles) (2)
- Removal re-add risk (1)
- MO2 priority matrix: left-pane winner without duplicate warning; disabled copy doesn't shadow Data; Overwrite wins; no-enabled-mod falls to Data; duplicate INI priority (5)

**Gaps (untested in Python; design for testability in Rust):** GUI entirely; settings load/save; `build_ini` replace-mode (`removals` on assignments); export choice filtering (`_prepare_export`); `walk_plugins` ignore-list; `resolve_game_data` fallback via plugin-suffix detection; `XXXX` extended-size subrecords; compressed-record paths; malformed-plugin error paths.

## 7. Build, release, packaging

- Windows EXE: PyInstaller 6.22.3 onefile/windowed with version resource; CI (`.github/workflows/build-windows.yml`) runs tests, builds, packages Windows ZIP + SHA256 + Linux source ZIP, drafts a GitHub Release on `v*` tags. A Rust rewrite replaces this with `cargo build --release` on a `windows-latest` runner (and optionally Linux/macOS for free) — simpler, faster, no PyInstaller pinning.
- Linux: `run.sh` (Python + Tkinter requirement disappears).
- Known distribution friction the rewrite removes: Tkinter availability on Linux (`sudo pacman -S tk` guidance), unsigned-EXE SmartScreen warnings (still unsigned either way), PyInstaller AV false-positive risk.

## 8. Findings, quirks, and risks (numbered)

Severity: 🔴 must-address in rewrite · 🟡 should know · 🟢 observation.

1. 🔴 **Dead cancellation path** — `_cancel_scan` (line 985) is set on a second Scan click but **never read** by the worker or `collect_plugin_candidates`. Scans cannot actually be cancelled; the UI says "Cancelling…" and does nothing. The Rust version needs a real cancellation token checked in the walk/parse loops (cheap to do with `AtomicBool` + periodic checks).
2. 🟡 **Whole-file parsing cost** — `parse_plugin` reads the entire file into memory and walks every GRUP/record (`path.read_bytes()`, line 258). Fine for ESPs; masters like `Fallout4.esm` are hundreds of MB, so a scan reads them fully byte-by-byte into Python heap. Rust should use `memmap2` + seek-based parsing, or at minimum a streaming reader; also parse only ARMO/KYWD-relevant groups where the GRUP label permits.
3. 🟡 **UI/core coupling** — GUI and logic share one module; tests import the module, which raises `SystemExit` if Tkinter is missing (tests need Tkinter installed even though they never touch the GUI). The Rust split (core crate + GUI crate) fixes this structurally; keep `voicefx-core` GUI-free.
4. 🟡 **O(n) table rebuild per keystroke** — `_refresh_table` (line 1303) deletes and reinserts every visible row on each keypress and each checkbox toggle; with large mod lists (thousands of ARMO records) Tk becomes sluggish. Immediate-mode Rust GUIs make this free; retained-mode ones need a filtered index instead of full rebuilds.
5. 🟡 **String-keyed domain** — armor/profile identity flows through `casefold()`-ed `"plugin|FORMID"` strings (e.g. `armor_key`, `profile.key`, `searchable`). Porting these verbatim works but is the most likely source of subtle bugs; prefer typed keys + one normalization function.
6. 🟡 **Suggestion heuristics are regression-tested order-sensitive logic** — the `is_pa` substring test (`"apa"`, `"remnants"` via `x in s`) and the pattern ordering encode real bug fixes. Port with its tests; do not "improve" ordering without re-deriving the test expectations.
7. 🟢 **Dead bounds check** — `if block_size < 0` (line 272) can never fire: the size is unpacked unsigned (`<I`). Cosmetic.
8. 🟢 **Duplicated zlib handling** — `decode_record_fields` and `decode_subrecords` repeat the decompress+size-check logic. Unify in the Rust version.
9. 🟢 **Trailing-garbage tolerance** — `iter_subrecords` (line 97) and `walk` (line 298) raise on nonzero trailing bytes but silently accept zero padding. This is lenient-parser behavior; keep it or document the change.
10. 🟢 **Uncommitted change** — `.gitignore` has an uncommitted edit (ignoring the two publishing docs). Commit or revert before starting the rewrite branch.
11. 🟢 **Version strings are baked in several places** — `APP_VERSION` appears in the window title, generated INI header, release ZIP names, `windows_version_info.txt`, and CI release body (hardcoded "1.0.0" in the workflow and ZIP names, not templated). In Rust, use a single `env!("CARGO_PKG_VERSION")` source of truth and template the workflow.
12. 🟢 **`os.startfile` fallback** — works but is incidental (`AttributeError`-based platform detection). Rust: `open` crate or `std::process::Command` with per-OS handling.
13. 🟢 **Warnings dialog truncates at 15** — by design, but the rewrite may prefer a scrollable list; the string formats are worth keeping for parity in any logs.
14. 🟢 **Localized plugins** — names fall back to EDID when `FULL` is a string-table ID (documented limitation). A rewrite *could* read `Strings/` files, but that is new scope; parity first.
15. 🟢 **No telemetry/network anywhere** — pure file-system tool; keeps the rewrite simple and audit-friendly.

## 9. Rust rewrite recommendations

### 9.1 Suggested layout

```
voicefx-studio/
├── crates/
│   ├── voicefx-core/        # parsing, MO2 logic, audit, INI emit — no GUI deps
│   │   └── tests/           # ported synthetic-plugin fixtures + MO2 matrix
│   └── voicefx-gui/         # toolkit frontend; settings, dialogs
└── .github/workflows/       # cargo build/test + release packaging
```

A two-crate workspace is enough; don't over-split (core is ~800 lines of logic).

### 9.2 Dependency mapping

| Python facility | Rust crate (suggestion) |
|---|---|
| Tkinter GUI | `egui`/`eframe` (fastest to ship, immediate mode suits the filter/table UX) — or `iced`/`slint` if retained-mode is preferred; `rfd` for native file/message dialogs |
| `struct.unpack_from` | plain byte reads / `byteorder` (little-endian u16/u32) |
| `zlib.decompress` | `flate2` |
| `re` heuristics | `regex` (or hand-rolled ASCII token matching) |
| `cp1252`/latin-1 decode | `encoding_rs` (or std Latin-1 loop) |
| `os.walk` | `walkdir` (with the same ignore-list: `.git`, `__pycache__`, `downloads`, `cache`, `overwrite`) |
| threading + queue | `std::thread` + `std::sync::mpsc` (or crossbeam) + `AtomicBool` cancel |
| `os.startfile`/`xdg-open` | `open` crate |
| settings JSON | `serde` + `serde_json` |
| large-file parsing | `memmap2` |

### 9.3 Threading model

Scan → worker thread publishing progress/`done`/`error` events over a channel, GUI polls or receives via event loop; cancellation token checked inside `collect_plugin_candidates` and the GRUP walk (fixes Finding #1). Parsing is embarrassingly parallel per plugin — `rayon` is available but probably unnecessary; measure first.

### 9.4 Porting order (suggested)

1. `voicefx-core`: constants → `decode_text` → subrecord/record iterators + plugin parse (port `test_core.py` fixture builders and all 20 tests first; they compile green before any GUI exists).
2. MO2 candidate resolution + RobCo INI scan/parse (the priority-matrix tests port directly).
3. `build_ini` + audit + risk checks — byte-diff generated INIs against the Python output for identical inputs (strong parity gate).
4. GUI shell over the core: table + picker + assignment state (the state model in §4.2 is the contract).
5. Export flows, settings, dialogs, help text.
6. CI: `cargo test` + Windows/Linux builds replacing the PyInstaller workflow.

### 9.5 Parity checklist (definition of done)

- [ ] All 20 Python tests have Rust equivalents, plus the §6 gap list covered in core.
- [ ] For a fixed set of synthetic inputs, `build_ini` output is byte-identical to the Python output (including header comments and sort order).
- [ ] MO2 winner matrix (§5 item 7) passes with the same warnings emitted verbatim.
- [ ] Suggestions produce identical profile keys for the tested EDID/name corpus.
- [ ] Scan cancellation actually aborts an in-progress scan.
- [ ] Settings JSON round-trips at the same paths (keep the exact directory names for user migration).
- [ ] Windows/Linux binaries build in CI from a tag; ZIP + SHA256 release artifacts preserved.
- [ ] README/help-text behavioral claims re-verified against the new build.

## 10. Bottom line

The tool's value is concentrated in ~800 lines of deterministic, well-tested file-format and MO2-priority logic that ports to Rust almost mechanically, plus an INI-emission format that must stay byte-compatible. The GUI is the open design decision (recommend `egui`/`eframe` + `rfd` for a single small cross-platform binary). The rewrite is low-risk domain-wise because the tests build plugins from raw bytes and encode the hard-won heuristics — port them first, keep the INI output byte-identical, and fix the two real defects (dead cancellation, whole-file memory parsing) along the way.
