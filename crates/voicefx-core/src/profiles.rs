// SPDX-License-Identifier: GPL-3.0-only

//! VoiceFX profile model, the 18 built-in profiles, keyword discovery, and
//! the armor item model (Python lines 43–62, 678–748, 701–727).

use std::collections::HashMap;

use regex::Regex;

use crate::plugin::{PluginInfo, PluginRecord, PluginSource};

/// One VoiceFX profile: an armor keyword plus its owning plugin
/// (Python `Profile`, lines 678–698).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub edid: String,
    pub plugin: String,
    /// Six-digit uppercase hex of the keyword's plugin-local FormID.
    pub form_id: String,
    pub category: String,
    pub description: String,
    /// True when found by scanning rather than from the built-in table.
    pub discovered: bool,
}

impl Profile {
    /// Normalized identity key — lowercase plugin, `|`, uppercase FormID
    /// (Python `key`). Same format as [`crate::formid::FormRef::key`].
    pub fn key(&self) -> String {
        format!(
            "{}|{}",
            self.plugin.to_lowercase(),
            self.form_id.to_uppercase()
        )
    }

    /// Non-lowercased `plugin|FORMID` for INI emission (Python `reference`).
    pub fn reference(&self) -> String {
        format!("{}|{}", self.plugin, self.form_id.to_uppercase())
    }

    /// Picker display string (Python `display` — note the double space).
    pub fn display(&self) -> String {
        format!(
            "{}  [{}|{}]",
            self.name,
            self.plugin,
            self.form_id.to_uppercase()
        )
    }
}

/// One armor record shown in the main table (Python `ArmorItem`, 730–748).
#[derive(Debug, Clone)]
pub struct ArmorItem {
    pub plugin: String,
    pub form_id: String,
    pub name: String,
    pub editor_id: String,
    pub source: PluginSource,
    pub mod_name: String,
    pub active: Option<bool>,
    /// Suggested profile key, if any.
    pub suggestion: Option<String>,
    pub record: PluginRecord,
}

impl ArmorItem {
    pub fn key(&self) -> String {
        format!(
            "{}|{}",
            self.plugin.to_lowercase(),
            self.form_id.to_uppercase()
        )
    }

    /// Casefolded search text: name, editor id, plugin, mod name.
    pub fn searchable(&self) -> String {
        format!(
            "{} {} {} {}",
            self.name, self.editor_id, self.plugin, self.mod_name
        )
        .to_lowercase()
    }
}

/// The official VoiceFX Framework profile table, transcribed verbatim from
/// Python `BUILTIN_PROFILES` (lines 44–61).
const BUILTIN_PROFILE_TABLE: [(&str, &str, &str, &str, &str, &str); 18] = [
    (
        "Cloth",
        "VoiceFX_Cloth",
        "VoiceFXFramework.esp",
        "001001",
        "Headwear",
        "Bandana, scarf, or light cloth wrap; gentle muffling.",
    ),
    (
        "Thick Cloth",
        "VoiceFX_Cloth_Thick",
        "VoiceFXFramework.esp",
        "001002",
        "Headwear",
        "Heavy fabric or padded wrap; noticeably smothered.",
    ),
    (
        "Low Quality Gas Mask",
        "VoiceFX_GasMask_LowQuality",
        "VoiceFXFramework.esp",
        "001003",
        "Gas masks",
        "Heavily muffled gas mask without a voice diaphragm.",
    ),
    (
        "Low Quality Gas Mask (VPU)",
        "VoiceFX_GasMask_LowQuality_VPU",
        "VoiceFXFramework.esp",
        "001004",
        "Gas masks",
        "Low-quality gas mask with voice projection unit.",
    ),
    (
        "High Quality Gas Mask",
        "VoiceFX_GasMask_HighQuality",
        "VoiceFXFramework.esp",
        "001005",
        "Gas masks",
        "Well-made gas mask with a clear cavity tone.",
    ),
    (
        "High Quality Gas Mask (VPU)",
        "VoiceFX_GasMask_HighQuality_VPU",
        "VoiceFXFramework.esp",
        "001006",
        "Gas masks",
        "High-grade mask with electronics; most intelligible mask chain.",
    ),
    (
        "Helmet",
        "VoiceFX_Helmet",
        "VoiceFXFramework.esp",
        "001007",
        "Headwear",
        "Light helmet covering the mouth; boxed-in resonance.",
    ),
    (
        "Flight Helmet",
        "VoiceFX_FlightHelmet",
        "VoiceFXFramework.esp",
        "001008",
        "Headwear",
        "Enclosed, padded helmet sound.",
    ),
    (
        "Fish Bowl",
        "VoiceFX_FishBowl",
        "VoiceFXFramework.esp",
        "001009",
        "Headwear",
        "Sealed glass or dome helmet; hollow and resonant.",
    ),
    (
        "Box",
        "VoiceFX_Box",
        "VoiceFXFramework.esp",
        "00100A",
        "Headwear",
        "Improvised box or covering; boxy, blunt sound.",
    ),
    (
        "Metal Helmet",
        "VoiceFX_Helmet_Metal",
        "VoiceFXFramework.esp",
        "00100B",
        "Headwear",
        "Metal helmet; harder, more ringing cavity.",
    ),
    (
        "Mask",
        "VoiceFX_Mask",
        "VoiceFXFramework.esp",
        "00100C",
        "Masks",
        "Generic rigid face covering; safe default.",
    ),
    (
        "Respirator",
        "VoiceFX_Respirator",
        "VoiceFXFramework.esp",
        "00100D",
        "Masks",
        "Half-face respirator covering mouth and nose.",
    ),
    (
        "T-51 Power Armor",
        "ma_T51_Helmet",
        "Fallout4.esm",
        "176ABF",
        "Power armor",
        "Dedicated T-51 power-armor helmet effect.",
    ),
    (
        "T-60 Power Armor",
        "ma_T60_Helmet",
        "Fallout4.esm",
        "180FD8",
        "Power armor",
        "Dedicated T-60 power-armor helmet effect.",
    ),
    (
        "X-01 Power Armor",
        "ma_X01_Helmet",
        "Fallout4.esm",
        "183194",
        "Power armor",
        "Dedicated X-01 power-armor helmet effect.",
    ),
    (
        "Raider Power Armor",
        "ma_PA_Raider_Helmet",
        "Fallout4.esm",
        "18417D",
        "Power armor",
        "Dedicated Raider power-armor helmet effect.",
    ),
    (
        "T-45 Power Armor",
        "ma_T45_Helmet",
        "Fallout4.esm",
        "197DEF",
        "Power armor",
        "Dedicated T-45 power-armor helmet effect.",
    ),
];

/// The built-in profiles (Python iterated `BUILTIN_PROFILES` dicts).
pub fn builtin_profiles() -> Vec<Profile> {
    BUILTIN_PROFILE_TABLE
        .iter()
        .map(
            |(name, edid, plugin, form_id, category, description)| Profile {
                name: (*name).to_owned(),
                edid: (*edid).to_owned(),
                plugin: (*plugin).to_owned(),
                form_id: (*form_id).to_owned(),
                category: (*category).to_owned(),
                description: (*description).to_owned(),
                discovered: false,
            },
        )
        .collect()
}

/// Python `str.capitalize`: first character uppercased, the rest lowercased.
fn capitalize(part: &str) -> String {
    let mut chars = part.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
        None => String::new(),
    }
}

/// Built-in profiles plus keywords discovered in scanned plugins
/// (Python `load_profiles`, lines 701–727). Discovered profiles replace
/// built-ins on key collision, exactly like the Python dict insert.
pub fn load_profiles(plugin_infos: &[PluginInfo]) -> Vec<Profile> {
    let mut profiles: HashMap<String, Profile> = HashMap::new();
    for profile in builtin_profiles() {
        profiles.insert(profile.key(), profile);
    }
    let helmet_match = Regex::new(r"\Ama_.+_helmet\z").unwrap();
    for plugin in plugin_infos {
        for record in &plugin.records {
            if record.signature != "KYWD" || record.editor_id.is_empty() {
                continue;
            }
            let edid = &record.editor_id;
            let low = edid.to_lowercase();
            if low.starts_with("voicefx_") {
                if edid == "VoiceFXFramework" {
                    continue;
                }
                // Dynamic VoiceFX keyword: discovered from the actual plugin
                // file. Name: strip prefix, underscores to spaces, capitalize
                // each word.
                let name = edid
                    .replace("VoiceFX_", "")
                    .replace('_', " ")
                    .split_whitespace()
                    .map(capitalize)
                    .collect::<Vec<_>>()
                    .join(" ");
                let name = if name.is_empty() { edid.clone() } else { name };
                let profile = Profile {
                    name,
                    edid: edid.clone(),
                    plugin: plugin.name.clone(),
                    form_id: record.local_form_id.clone(),
                    category: "Custom VoiceFX".to_owned(),
                    description: "Discovered VoiceFX keyword in scanned plugin.".to_owned(),
                    discovered: true,
                };
                profiles.insert(profile.key(), profile);
            } else if helmet_match.is_match(&low) {
                let middle = edid
                    .get(3..edid.len().saturating_sub(7))
                    .unwrap_or_default()
                    .replace('_', " ");
                let name = format!("{} Power Armor", middle.trim().to_uppercase());
                let profile = Profile {
                    name,
                    edid: edid.clone(),
                    plugin: plugin.name.clone(),
                    form_id: record.local_form_id.clone(),
                    category: "Power armor".to_owned(),
                    description: "Discovered power-armor helmet keyword in scanned plugin."
                        .to_owned(),
                    discovered: true,
                };
                profiles.insert(profile.key(), profile);
            }
        }
    }
    let mut list: Vec<Profile> = profiles.into_values().collect();
    list.sort_by(|a, b| {
        (
            a.category.to_lowercase(),
            a.name.to_lowercase(),
            a.plugin.to_lowercase(),
        )
            .cmp(&(
                b.category.to_lowercase(),
                b.name.to_lowercase(),
                b.plugin.to_lowercase(),
            ))
    });
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_key_reference_display() {
        let profile = Profile {
            name: "Metal Helmet".to_owned(),
            edid: "VoiceFX_Helmet_Metal".to_owned(),
            plugin: "VoiceFXFramework.esp".to_owned(),
            form_id: "00100b".to_owned(),
            category: "Headwear".to_owned(),
            description: String::new(),
            discovered: false,
        };
        assert_eq!(profile.key(), "voicefxframework.esp|00100B");
        assert_eq!(profile.reference(), "VoiceFXFramework.esp|00100B");
        assert_eq!(
            profile.display(),
            "Metal Helmet  [VoiceFXFramework.esp|00100B]"
        );
    }

    #[test]
    fn capitalize_matches_python() {
        assert_eq!(capitalize("cyber"), "Cyber");
        assert_eq!(capitalize("CYBER"), "Cyber");
        assert_eq!(capitalize(""), "");
    }
}
