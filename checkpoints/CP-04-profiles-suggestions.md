# CP-04 — Profiles & headwear suggestions

**Status:** Complete
**Blocked by:** CP-03 (needs parsed plugin inputs for discovery)

## Goal

Port the profile model, built-in table, discovery, and the order-sensitive suggestion heuristics (scan §8 finding 6: these encode bug fixes — port rules and tests together, change nothing).

## Scope (port exactly)

- `Profile` [678–698]: key = lowercase plugin|uppercase FormID; `reference` = non-lowercased plugin; `display` format.
- `BUILTIN_PROFILES` [43–62]: all 18 entries verbatim (name, edid, plugin, form_id, category, description) as a static table.
- `load_profiles` [701–727]: built-ins first; discovery from scanned `KYWD` records — `VoiceFX_*` EDIDs (excluding `VoiceFXFramework`) → category "Custom VoiceFX", name derived by underscores→spaces + capitalize; `ma_.+_helmet` fullmatch → "{NAME} Power Armor"; sort by (category, name, plugin) casefolded.
- `ArmorItem` [730–748] with `key`/`searchable` semantics.
- `suggest_profile` [751–812]: headwear gate regex set → PA detection (substring set incl. `apa`, `remnants`) → PA chain (T51/T60/T45/X01/Raider) → generic chain (respirator → gas mask quality split → cloth → mask → flight helmet → fish bowl → box → metal/riot/ranger → default helmet). Returns profile *key* or None.

## Tests — ported

- `test_auto_suggestions_do_not_tag_non_headwear_or_patriot_ring` (5 negative cases)
- `test_auto_suggestions_keep_riot_helmet_as_metal_helmet`
- `test_profile_discovery_and_armor_suggestions` (discovery form-id + APA → `ma_X01_Helmet`)

## Tests — new

- Built-in table sanity: 18 entries, unique keys, every form_id is 6-hex.
- Sort order of `load_profiles` stable per Python comparator.
- Discovery name derivation: `VoiceFX_Cyber_Respirator` → "Cyber Respirator".

## Verification

```bash
cd rust && cargo test -p voicefx-core
```

All green; suggestion outputs identical to Python on the ported corpus.

## Completion log

**Completed 2026-12-24.**

- `Profile` with `key()`/`reference()`/`display()` (double-space display format preserved); `form_id` stays a hex **string** (builtins and user input arrive as strings) — same key format as `FormRef::key()`.
- `ArmorItem` with `key()`/`searchable()`; `source` uses the CP-02 `PluginSource` enum instead of Python's string.
- `builtin_profiles()`: all 18 entries transcribed verbatim from Python lines 44–61.
- `load_profiles`: dict-keyed insert so discovered profiles **replace** built-ins on key collision (pinned by a test); `VoiceFXFramework` excluded by exact compare; name derivation matches Python exactly (`VoiceFX_` strip → `_`→space → split → `str.capitalize`-equivalent → join, fallback to raw EDID); `ma_.+_helmet` as an anchored regex (Python `fullmatch`); middle extraction `edid[3..len-7]` via safe `get`; sort by (category, name, plugin) casefolded.
- `suggest_profile`: all pattern tables as `LazyLock` statics; PA branch before generic chain; PA substring set (`x in s` ≙ `contains`); gas-mask quality split; full generic chain order preserved. **Deviation:** Python's dead `plugin_name` parameter dropped (body never used it — verified).
- Python-suite gaps covered (scan §6): builtin table sanity (18 unique keys, 6-hex form ids), sort-order test, discovery name derivation, key-collision replacement.

**Verification:** `cargo test -p voicefx-core` ✅ **73 tests** (42 unit + 2 fixtures + 15 plugin-parse + 8 MO2 + 6 profiles), 0 failures · `cargo clippy --workspace --all-targets` ✅ 0 warnings · formatted.

**Ported tests (3):** suggestion negatives (patriot/riot-torso/ranger-torso/APA-torso), riot-helmet→metal, discovery+APA→X-01. **New (6 across files):** gas-mask/respirator chain, builtin sanity, sort order, derivation/exclusions, key-collision replace, ArmorItem keys.

**Deviations from scope:** dead `plugin_name` param (above); nothing else. The heuristics were ported without any reordering — the regression corpus passes unchanged.
