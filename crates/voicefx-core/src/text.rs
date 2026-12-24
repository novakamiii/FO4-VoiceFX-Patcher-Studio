// SPDX-License-Identifier: GPL-3.0-only

//! Game-text decoding, ported from `decode_text` (Python lines 65–74):
//! truncate at the first NUL, decode as UTF-8, else CP1252, else map each
//! byte as Latin-1; leading/trailing whitespace is trimmed.

/// Bytes that are undefined in CP1252; Python's `cp1252` codec rejects them
/// and falls through to the Latin-1 branch.
const CP1252_UNDEFINED: [u8; 5] = [0x81, 0x8D, 0x8F, 0x90, 0x9D];

/// CP1252 characters for `0x80..=0x9F` — the only range that differs from
/// Latin-1. Slots for the undefined bytes are unreachable (checked first)
/// and filled with the corresponding control characters.
#[rustfmt::skip]
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}',
    '\u{2020}', '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}',
    '\u{0152}', '\u{8D}', '\u{017D}', '\u{8F}', '\u{90}', '\u{2018}',
    '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{9D}',
    '\u{017E}', '\u{0178}',
];

/// Decode a NUL-terminated game string with the Python fallback chain.
pub fn decode_text(raw: &[u8]) -> String {
    let raw = match raw.iter().position(|&b| b == 0) {
        Some(nul) => &raw[..nul],
        None => raw,
    };
    if raw.is_empty() {
        return String::new();
    }
    if let Ok(text) = std::str::from_utf8(raw) {
        return text.trim().to_owned();
    }
    if let Some(text) = decode_cp1252(raw) {
        return text.trim().to_owned();
    }
    // Latin-1 fallback: every byte maps to the same Unicode scalar, so
    // nothing is ever "replaced" (Python's errors="replace" never fires).
    let text: String = raw.iter().map(|&b| b as char).collect();
    text.trim().to_owned()
}

/// Decode MO2 profile/config text: strip a UTF-8 BOM, replace invalid bytes
/// — Python's `encoding="utf-8-sig", errors="replace"` combination.
pub fn decode_utf8_bom_lossy(bytes: &[u8]) -> String {
    let bytes = bytes
        .strip_prefix([0xEF, 0xBB, 0xBF].as_slice())
        .unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

/// Strict CP1252 decode: `None` when any byte is undefined in the codec,
/// matching Python's `bytes.decode("cp1252")` failure behavior.
fn decode_cp1252(raw: &[u8]) -> Option<String> {
    raw.iter()
        .map(|&b| match b {
            0x00..=0x7F => Some(b as char),
            0x80..=0x9F => {
                if CP1252_UNDEFINED.contains(&b) {
                    None
                } else {
                    Some(CP1252_HIGH[b as usize - 0x80])
                }
            }
            _ => Some(b as char),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_truncates_at_nul() {
        assert_eq!(decode_text(b"caf\xC3\xA9\x00rest"), "café");
    }

    #[test]
    fn utf8_without_nul() {
        assert_eq!(decode_text("Helmet".as_bytes()), "Helmet");
    }

    #[test]
    fn cp1252_high_bytes_decode() {
        // 0x92 = U+2019 right single quotation mark.
        assert_eq!(decode_text(b"caf\x92"), "caf\u{2019}");
        // 0x99 = U+2122 trademark sign.
        assert_eq!(decode_text(b"Ranger\x99"), "Ranger\u{2122}");
    }

    #[test]
    fn cp1252_undefined_byte_falls_back_to_latin1() {
        // 0x81 is undefined in CP1252; Python raises and decodes as Latin-1.
        assert_eq!(decode_text(b"a\x81b"), "a\u{81}b");
    }

    #[test]
    fn latin1_passthrough() {
        assert_eq!(decode_text(b"\xE9\xE8"), "\u{E9}\u{E8}");
    }

    #[test]
    fn trims_surrounding_whitespace() {
        assert_eq!(decode_text(b"  spaced \x00"), "spaced");
    }

    #[test]
    fn empty_and_nul_only() {
        assert_eq!(decode_text(b""), "");
        assert_eq!(decode_text(b"\x00tail"), "");
    }

    #[test]
    fn bom_is_stripped_and_invalid_bytes_replaced() {
        assert_eq!(decode_utf8_bom_lossy(b"\xEF\xBB\xBF*Mod\r\n"), "*Mod\r\n");
        assert_eq!(decode_utf8_bom_lossy(b"a\xFFb"), "a\u{FFFD}b");
        assert_eq!(decode_utf8_bom_lossy(b"plain"), "plain");
    }
}
