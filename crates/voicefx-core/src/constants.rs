// SPDX-License-Identifier: GPL-3.0-only

//! Shared byte-format constants for Fallout 4 plugin parsing.
//!
//! Ported from the module constants of `voicefx_patcher_studio.py`
//! (lines 33–40).

use std::path::PathBuf;

/// Plugin file extensions treated as load-order plugins.
pub const PLUGIN_EXTENSIONS: [&str; 3] = [".esp", ".esl", ".esm"];

/// True when `extension` (leading dot, compared case-insensitively) is a
/// plugin extension — Python compared `suffix.casefold()` against the set.
pub fn is_plugin_extension(extension: &str) -> bool {
    let lowered = extension.to_ascii_lowercase();
    PLUGIN_EXTENSIONS.contains(&lowered.as_str())
}

/// Size of a TES4 record header on disk, in bytes.
pub const RECORD_HEADER_SIZE: usize = 24;

/// Size of a GRUP header on disk, in bytes.
pub const GROUP_HEADER_SIZE: usize = 24;

/// Record header flag: the payload is a zlib-compressed block preceded by a
/// 4-byte little-endian uncompressed-size prefix.
pub const COMPRESSED_RECORD_FLAG: u32 = 0x0004_0000;

/// TES4 header flag: the plugin is an ESL (light plugin).
pub const ESL_HEADER_FLAG: u32 = 0x0000_0200;

/// Record header flag: the record is deleted and must be skipped entirely
/// (Python checked the literal `0x20` in the GRUP walk).
pub const DELETED_RECORD_FLAG: u32 = 0x20;

/// `F4SE/Plugins/RobCo_Patcher/armor` relative path, assembled from
/// components so separators are platform-correct.
pub fn robco_armor_relative() -> PathBuf {
    ["F4SE", "Plugins", "RobCo_Patcher", "armor"]
        .into_iter()
        .collect()
}

/// Application display name (Python `APP_NAME`).
pub const APP_NAME: &str = "VoiceFX Patcher Studio";

/// Application version, single-sourced from the workspace version
/// (Python's `APP_VERSION` constant).
pub fn app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_extension_match_is_case_insensitive() {
        assert!(is_plugin_extension(".esp"));
        assert!(is_plugin_extension(".ESL"));
        assert!(is_plugin_extension(".Esm"));
        assert!(!is_plugin_extension(".ini"));
        assert!(!is_plugin_extension("esp"));
        assert!(!is_plugin_extension(".esm "));
    }

    #[test]
    fn robco_armor_relative_matches_python_path() {
        // Component-wise comparison: separators render differently per
        // platform (Python's pathlib renders the same way).
        let expected: PathBuf = ["F4SE", "Plugins", "RobCo_Patcher", "armor"]
            .into_iter()
            .collect();
        assert_eq!(robco_armor_relative(), expected);
    }
}
