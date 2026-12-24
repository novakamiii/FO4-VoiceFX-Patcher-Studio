# CP-02 — Plugin parsing (`parse_plugin`)

**Status:** Complete
**Blocked by:** CP-01

## Goal

Full port of `parse_plugin` [257–302] and the record models, passing the ported Python integration tests.

## Scope (port exactly)

- Data models [121–190]: `PluginRecord` (signature, raw form id u32, local 6-hex id, EDID, display name), `PluginInfo` (path, source, mod_name, header_flags, masters, records, `armor_keyword_refs`, `active: Option<bool>`), `ExistingArmorKeyword`.
- `decode_record_fields` [101–118]: first EDID; FULL skipped when payload length == 4 (localized string-table id).
- `parse_armor_keyword_refs` [243–254]: `KWDA` u32 LE refs, truncated tail (len % 4) ignored, each ref resolved via masters (unresolvable → skipped silently).
- GRUP `walk` [262–301]: recursive group descent (group label/type bytes not interpreted — same as Python), records parsed for `ARMO`/`KYWD` only when deleted-flag `0x20` is clear, bounds checks with `bad GRUP bounds` / `exceeds its group` error semantics, trailing-nonzero-bytes leniency rule.
- `parse_plugin` [257–302]: **API shape fix-forward** — core function takes `&[u8]` + display name; thin wrapper reads the file. (No mmap yet; the seam exists for it.)
- Plugin source enum: `Folder` default; `"MO2"`, `"MO2 Overwrite"`, `"Fallout 4 Data"`, `"Additional folder"` used by CP-03.

## Tests — ported from `test_core.py`

- `test_esl_owned_form_and_override_filter` (ESL owned `00080B`, override excluded, FULL name kept)
- `test_full_plugin_owned_form_detection` (normal plugin ownership)
- `test_existing_voicefx_keyword_in_plugin_armor_record` (KWDA → `VoiceFXFramework.esp|00100B` with master resolution)

## Tests — new (Python suite gaps, scan §6)

- Compressed ARMO record (zlib flag) parses; corrupted size prefix errors.
- XXXX-extended ARMO/KYWD record parses.
- Deleted (`0x20`) record excluded from both records and KWDA extraction.
- Unresolvable KWDA ref (owner byte > master count) skipped without error.
- Malformed GRUP bounds errors carry the Python-style messages.

## Verification

```bash
cd rust && cargo test -p voicefx-core
```

All green, including the 3 ported tests.

## Completion log

**Completed 2026-12-24.**

- Models: `PluginRecord` (with `searchable()`/`label()`), `ExistingArmorKeyword`, `PluginInfo`, `PluginSource` enum with exact Python labels (`"MO2"`, `"MO2 Overwrite"`, `"Fallout 4 Data"`, `"Additional folder"`).
- `decode_record_fields` (first EDID; 4-byte localized FULL skipped) and `parse_armor_keyword_refs` (u32 KWDA refs, `chunks_exact` ≙ Python's `len - len % 4`, unresolvable refs skipped) — both go through the CP-01 unified `record_payload` decompression.
- GRUP walk: recursive descent, deleted-flag `0x20` skip (both lists), bounds checks with Python error strings ("bad GRUP bounds at 0x…", "record … exceeds its group at 0x…", "unexpected trailing data at 0x…"), zero-padding leniency. Python's dead `block_size < 0` check (unsigned unpack) intentionally not ported.
- **Type deviations (logged, deliberate):** `ExistingArmorKeyword.armor` and `keyword_ref` are typed `FormRef`s instead of split/format strings (`armor_key` semantics ≙ `FormRef::key()`); `PluginInfo` stores `name: String` instead of `path: PathBuf` (nothing ever used the full path — the file wrapper takes the path, candidates carry it in CP-03). Python's dead `is_light` property and `PluginInfo.warning` field (both defined, never used — verified by grep) were not ported.
- KWDA-on-override behavior pinned by a dedicated test: override ARMOs still contribute keyword references attributed to the *original owning plugin* — subtle and load-bearing for the audit.

**Verification:** `cargo test -p voicefx-core` ✅ **46 tests** (29 unit + 2 fixtures + 15 plugin-parse), 0 failures · `cargo clippy --workspace --all-targets` ✅ 0 warnings · formatted.

**Ported tests (3):** ESL owned/override filter, full-plugin ownership, KWDA keyword extraction. **New (12):** override attribution, compressed round-trip, corrupted size prefix, XXXX-extended KYWD, deleted-record skip, unresolvable KWDA skip, nested groups, three malformed-bounds message tests, file wrapper, missing-file error.

**Caught during verification:** three fixture-math bugs in my new tests (missing u16 in a hand-rolled XXXX subrecord, a short record header tripping the group-bound check first, a zero-master plugin whose records could never be owned). In every case the parser was right and the test was wrong.
