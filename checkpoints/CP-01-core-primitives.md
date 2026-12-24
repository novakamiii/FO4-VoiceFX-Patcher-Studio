# CP-01 — Core primitives & test fixtures

**Status:** Complete
**Blocked by:** CP-00

## Goal

Port the byte-level primitives of `voicefx_patcher_studio.py` (Python line refs in brackets) with unit tests, plus the synthetic-plugin fixture builders every later checkpoint reuses.

## Scope (port exactly)

- Constants [33–40]: `PLUGIN_EXTENSIONS` (esp/esl/esm), `RECORD_HEADER_SIZE = 24`, `GROUP_HEADER_SIZE = 24`, `COMPRESSED_RECORD_FLAG = 0x00040000`, `ESL_HEADER_FLAG = 0x00000200`, `ROBCO_ARMOR_RELATIVE` path (`F4SE/Plugins/RobCo_Patcher/armor`).
- `decode_text` [65–74]: strip at NUL, try UTF-8 → CP1252 → Latin-1-with-replacement, then trim. (Needs `encoding_rs`.)
- `iter_subrecords` [77–98]: 4-byte sig + u16 LE size; `XXXX` subrecord switches next payload to u32 LE size; error on truncated XXXX or subrecord crossing boundary; **leniency rule:** trailing bytes are tolerated iff all zero.
- Record payload decode [101–108 / 232–240 unified — fix-forward]: when flag `0x00040000`, payload = 4-byte LE uncompressed size + zlib stream; decompressed length must equal the prefix exactly.
- `parse_plugin_header` [192–204]: `TES4` magic, u32 LE header size + flags, MAST subrecords; error on short/invalid header or size overrun.
- `FormRef` typed key + `is_plugin_owned` [207–216] + `resolve_plugin_form_reference` [219–229]: owner byte == master count ⇒ this plugin; ESL additionally requires local id in `0x800..=0xFFF`; owner byte > master count ⇒ unresolvable. Normalized key = lowercase plugin + `|` + uppercase 6-hex FormID (single normalization point).
- Fixture builders (in `crates/voicefx-core/tests/common/mod.rs`): Rust ports of `subrecord`, `record`, `make_plugin` from `test_core.py` [16–30].

## Tests (new, not ports — Python tested these only via `parse_plugin`)

- Ownership: normal plugin (owner byte == master count, incl. override exclusion), ESL rule incl. boundaries `0x800` / `0xFFF` / `0x7FF`.
- Resolution: master index, self index, out-of-range → None.
- Subrecords: basic, XXXX extended size, truncated XXXX error, boundary overrun error, all-zero trailing tolerated / nonzero trailing rejected.
- Payload decode: uncompressed passthrough; compressed round-trip; size-mismatch error; missing-prefix error.
- `decode_text`: utf-8, cp1252-only bytes, NUL truncation, empty.
- Header: valid, wrong magic, size overrun.

## Verification

```bash
cd rust && cargo test -p voicefx-core
```

All tests green. Count expected: ~20+ new unit tests.

## Completion log

**Completed 2026-12-24.**

- `constants.rs`: all six constants ported (incl. `is_plugin_extension` helper and `robco_armor_relative()` built from components for platform-correct separators).
- `text.rs`: `decode_text` with the exact Python fallback chain. **Deviation (improvement):** `encoding_rs` was *not* needed — CP1252 is implemented as a 32-entry table + the 5-undefined-bytes check (`0x81 8D 8F 90 9D` fall through to Latin-1 exactly as Python's strict codec does). One fewer dependency; semantics identical.
- `subrecord.rs`: `iter_subrecords` (XXXX extended sizes, zero-padding leniency) + `record_payload` — the unified decompression replacing Python's duplicated logic. Callers keep the returned `Cow<[u8]>` alive and pass it to `iter_subrecords` (same two-step shape as Python; avoids a self-referential return type).
- `formid.rs`: `FormRef` typed key (`resolve`, `key()`, `local_id()`, Display) + `is_plugin_owned`. `key()` uses `to_lowercase` ≙ Python `casefold()` for the ASCII filename domain.
- `plugin.rs`: TES4 header parser with Python error strings ("not a valid TES4 plugin", "invalid TES4 header size"). Error Display uses `sig_text` (ASCII-safe) rather than Python's bytes-`repr` — internal parse errors, not a parity surface.
- `tests/common/mod.rs` + `tests/fixtures.rs`: `subrecord`/`record`/`make_plugin` fixture ports, sanity-checked against the real header parser (round-trip + tempdir file write).
- Workspace: added `resolver = "2"` (virtual workspaces don't inherit it from member editions); `flate2 = "1"` runtime dep, `tempfile = "3"` dev-dep.

**Verification:** `cargo test -p voicefx-core` ✅ **30 tests** (28 unit + 2 integration), 0 failures · `cargo clippy --workspace --all-targets` ✅ 0 warnings · `cargo fmt` applied.

**Caught during verification:** the test-side TES4 builder initially wrote a 20-byte record header (missing the version-control `u32` the Python fixture has); the parser correctly rejected it — fixed in the test, parser untouched.

**Deviations from scope:** encoding_rs dropped (see above); everything else as specified.
