# CP-05 — RobCo INI, audit & emission (parity gate)

**Status:** Complete
**Blocked by:** CP-04

## Goal

Port the RobCo layer and finish the core. This checkpoint carries the **byte-parity gate**: Rust `build_ini` output must be byte-identical to Python's for the shared fixture corpus.

## Scope (port exactly)

- `_is_robco_armor_ini` [520–525]: last-four-component `F4SE/Plugins/RobCo_Patcher/armor` match at any depth, `.ini` suffix, case-insensitive.
- `_normalize_form_ref` / `_ini_form_list` [528–545]: `0X` prefix strip, 6-hex normalization, invalid → skipped.
- `parse_robco_armor_ini` [548–575]: comment prefixes `;`, `#`, `//`; case-insensitive `keywordsToAdd` (required) + optional `filterByArmors`; refs up to `:`; **no explicit armor refs ⇒ broad rule**; raw line + line number retained.
- `collect_robco_armor_configs` [578–664]: same winner precedence as plugins, per relative INI path; extras (additional folder) always appended; warning string `MO2 priority could not be verified for duplicate RobCo INI '{relative}' because the selected profile has no modlist.txt.` verbatim.
- `build_ini` [815–860]: header comments (incl. app name + version — use the workspace version const), grouping `; <Plugin>`, per-record comment `; <name> (<EDID|'no EDID'>)` with CR/LF stripped, sort casefolded plugin then numeric form id, `filterByArmors=…[:keywordsToRemove=…][:keywordsToAdd=…]`, remove-only precedence over assignment, trailing `"\n".rstrip() + "\n"`.
- `find_existing_assignments` [863–923] (exact from active plugin KWDA + explicit rules; broad keyed `*`; `same_profile` flag) and `find_removal_readd_risks` [926–949].
- `AuditFinding` model [667–675].

## Tests — ported

- `test_robco_ini_discovery_requires_plugins_subdirectory`
- `test_generated_ini_documents_correct_robco_path`
- `test_existing_robco_ini_exact_and_broad_rules`
- `test_audit_finds_exact_existing_assignment`
- `test_remove_only_ini_removes_one_selected_voicefx_profile`
- `test_remove_only_ini_removes_all_known_profiles`
- `test_removal_audit_warns_if_another_robco_rule_may_readd_profile`
- `test_voicefx_profile_and_robco_output` (final INI assertion completes here)

## Tests — new (Python gap: replace-mode `removals` never tested)

- `build_ini` with assignments + removals (replace mode): `keywordsToRemove` of old + `keywordsToAdd` of new on one rule.
- Grouping/sort order; CR/LF sanitized display names; remove-only overrides assignment for same key.

## Parity harness

`crates/voicefx-core/tests/parity/`:
1. `python3 tools/parity_dump.py > expected/…` — small script (new, under `tools/`) importing `voicefx_patcher_studio.build_ini` and dumping INIs for a fixed corpus built from the same synthetic fixtures (script reconstructs fixture bytes identically to `test_core.py`).
2. Rust test dumps the same corpus and diffs against `expected/` — **byte-identical or the checkpoint fails.**

## Verification

```bash
cd rust && cargo test -p voicefx-core
python3 tools/parity_dump.py --check   # regenerates + compares; must exit 0
```

## Completion log

**Completed 2026-12-24.**

- `robco.rs`: `is_robco_armor_ini` (4-component window at any depth), `normalize_form_ref` (Python's double `0X`-prefix tolerance replicated: strip + uppercase handles the first, `int(...,16)`-style tolerance the second), `ini_form_list`, `parse_robco_armor_ini` (`;`/`#`/`//` comments, case-insensitive regexes, broad-rule detection), `collect_robco_armor_configs` (same winner precedence + verbatim duplicate-INI warning; Python's first-max tie-break preserved via the CP-03 reverse trick).
- `ini.rs`: `build_ini` full port — header with `CARGO_PKG_VERSION`, group sort case-insensitive (with a deterministic exact-name tie-break where Python used dict insertion order — logged edge deviation, unreachable for distinct plugin filenames), numeric FormID sort, CR/LF sanitization, remove-only precedence, empty-list truthiness fallback to builtins, reference dedup + casefolded sort.
- `audit.rs`: `AuditFinding`/`AuditKind`, `find_existing_assignments` (exact from active plugin KWDA + explicit rules; broad findings attached to every proposed target; label strings verbatim incl. "Plugin record: … (MO2 / mod)" formatting), `find_removal_readd_risks` (sorted-dedup profile summary, "broad rule: " prefix).
- **Parity gate: PASSED.** `tools/parity_dump.py` generates 8 scenarios from the Python implementation (version injected from the Rust workspace Cargo.toml — single version source); `tests/parity.rs` compares Rust output byte-for-byte. `--check` mode re-verifies. Result: `parity ok: 8 scenarios byte-identical`.
- `constants.rs`: `APP_NAME` + `app_version()` (single version source, read by the parity script).

**Verification:** `cargo test -p voicefx-core` ✅ **89 tests across 8 suites**, 0 failures · parity harness ✅ byte-identical · `cargo clippy --workspace --all-targets` ✅ 0 warnings · formatted.

**Ported tests (8):** INI path depth, generated-INI path documentation, exact/broad rule parsing, audit exact match, remove-only single/all, re-add risk, duplicate-INI left-pane priority, profile+INI output. **New (5):** replace-mode emission, grouping/sort order, CRLF sanitization, remove-only-overrides-assignment, empty-list fallback.

**Caught during verification:** two case-sensitivity bugs in `audit.rs` — Python casefolds the *entire* `plugin|FORMID` key (hex digits included) for profile lookups; my first pass only lowercased the plugin part, so `|00100B` never matched `|00100b`. The ported audit tests caught both. One sloppy new-test assertion (CRLF) also fixed.
