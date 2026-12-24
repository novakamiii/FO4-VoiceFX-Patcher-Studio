# CP-03 — MO2 virtual-Data layer

**Status:** Complete
**Blocked by:** CP-02

## Goal

Port the MO2 filesystem emulation — the highest-risk domain logic in the app (scan §5 item 7).

## Scope (port exactly)

- `parse_plugins_txt` [305–316]: `plugins.txt`, `utf-8-sig` (BOM stripped), `*` prefix ⇒ enabled, casefolded set; missing file ⇒ `None` (unknown), not empty.
- `parse_modlist` [319–335]: `+`/`-` prefixes, line index = priority, casefolded; missing file ⇒ empty.
- `resolve_mo2_paths` [338–348] (instance vs mods-folder selection), `discover_mo2_profiles` [351–355], `resolve_game_data` [358–368] (Data folder, `<root>/Data`, plugin-suffix fallback), `walk_plugins` [371–377] (ignore list: `.git`, `__pycache__`, `downloads`, `cache`, `overwrite`; case-insensitive suffix match).
- `PluginCandidate` + `collect_plugin_candidates` [380–517]: candidate registry keyed by casefolded filename; winner precedence Overwrite → highest-priority *enabled* mod (only when modlist exists; else any MO2 copy) → physical Data → additional folder; disabled mods never shadow Data; `active_only` filtering; tri-state active propagation; warnings collected.

## Warning strings (byte-identical)

- `MO2 mods folder not found: {root}`
- `Could not find a Data folder under: {game_path}`
- `MO2 priority could not be verified for duplicate plugin '{name}' because the selected profile has no modlist.txt. Fallback selected: {path}`
- `Could not read {path}: {err}`

## Tests — ported (all of `MO2PriorityTests` + related)

- `test_enabled_mo2_left_pane_priority_wins_without_duplicate_warning`
- `test_disabled_mo2_copy_does_not_shadow_physical_data`
- `test_mo2_overwrite_wins_over_enabled_left_pane_mod`
- `test_no_enabled_mo2_mod_uses_data_instead_of_arbitrary_mod_copy`
- `test_mo2_profile_active_status_and_mods_folder_selection`

## Tests — new

- No-modlist duplicate-plugin warning emitted with exact string.
- `active_only = true` drops the disabled fallback candidate.

## Verification

```bash
cd rust && cargo test -p voicefx-core
```

All green.

## Completion log

**Completed 2026-12-24.**

- `parse_plugins_txt` (BOM + CRLF, missing file ⇒ `None` = unknown), `parse_modlist` (line-index priorities, `+`/`-` sets), `resolve_mo2_paths` (instance / mods folder / nonstandard-name fallbacks), `discover_mo2_profiles` (case-insensitive sort), `resolve_game_data` (Data folder / `<root>/Data` / plugin-suffix fallback), `walk_plugins` (ignore list incl. depth-0 escape so an `overwrite/` root can still be scanned explicitly).
- `collect_plugin_candidates` full port: candidate registry keyed by casefolded filename; winner precedence Overwrite → highest-priority *enabled* mod (only when modlist exists) → physical Data → additional folder; disabled mods never shadow Data; `active_only` filtering; tri-state active propagation to plugin info *and* every armor keyword ref; sorted output by filename.
- **Warning strings byte-identical**, including the full no-modlist duplicate-plugin sentence (pinned by an exact-string test) and `Could not read {path}: {err}`.
- **Tie-break parity:** Python `max()` keeps the first of equal keys, Rust `max_by_key()` the last — handled with a reverse before `max_by_key` (commented in code). `sorted(...)[0]` ≙ `min_by_key` (first-minimum, matching by default).
- `walkdir` replaces `os.walk`; `expanduser` is a small `HOME`/`USERPROFILE` helper.
- **API adjustment to CP-02 code (logged):** `PluginFileError` (path-carrying Read/Parse) → `PluginReadError { Io, Parse }` — the path lived in the caller's warning format, so the old type would have printed "Could not read X: could not read X: …". CP-02's missing-file test updated to match.
- Progress plumbing ported (`Finding plugins in …`, `Reading plugin i/n: name`) with a `Option<&dyn Fn(&str)>` callback; covered by a new test using `RefCell`.
- New unit tests for the profile-file parsers (BOM, CRLF, missing-file semantics, line-index priorities) and path resolution — Python-suite gaps per scan §6.

**Verification:** `cargo test -p voicefx-core` ✅ **62 tests** (37 unit + 2 fixtures + 15 plugin-parse + 8 MO2 priority), 0 failures · `cargo clippy --workspace --all-targets` ✅ 0 warnings · formatted.

**Deviations from scope:** `parse_modlist` returns a `ModList` struct instead of a tuple (internal type, clearer); `resolve_game_data` returns `None` on unreadable directory instead of raising (more graceful, same meaning); both noted here.
