// SPDX-License-Identifier: GPL-3.0-only

//! Conservative headwear profile suggestion heuristics — Python
//! `suggest_profile` (lines 751–812).
//!
//! This is order-sensitive, regression-pinned logic (the Python suite encodes
//! real bug fixes: "patriot" must not read as "riot", torso pieces must not
//! receive helmet profiles). Port rule-for-rule; do not reorder.

use std::sync::LazyLock;

use regex::Regex;

use crate::plugin::PluginRecord;
use crate::profiles::Profile;

static HEADWEAR: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"\bhelmet\b",
        r"\bhelm\b",
        r"\bheadgear\b",
        r"\bhood\b",
        r"\bmask\b",
        r"\brespirator\b",
        r"\bbalaclava\b",
        r"\bbandana\b",
        r"\bscarf\b",
        r"\bvisor\b",
        r"\bgoggles\b",
        r"\bhat\b",
        r"\bcap\b",
        r"\bface\s*cover(?:ing)?\b",
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});

/// Dedicated power-armor helmet profiles, resolved before generic headwear.
static PA_PATTERNS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"\b(?:t\s*[- ]?51|t51)\b", "ma_T51_Helmet"),
        (r"\b(?:t\s*[- ]?60|t60)\b", "ma_T60_Helmet"),
        (r"\b(?:t\s*[- ]?45|t45)\b", "ma_T45_Helmet"),
        (
            r"\b(?:x\s*[- ]?01|x01|apa|remnants|advanced\s+power\s+armor)\b",
            "ma_X01_Helmet",
        ),
        (r"\braider\b", "ma_PA_Raider_Helmet"),
    ]
    .iter()
    .map(|(pattern, edid)| (Regex::new(pattern).unwrap(), *edid))
    .collect()
});

static PA_DETECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:t\s*[- ]?45|t\s*[- ]?51|t\s*[- ]?60|x\s*[- ]?01)\b").unwrap()
});

/// Substring checks for the PA branch (Python used `x in s`).
static PA_SUBSTRINGS: [&str; 5] = [
    "power armor",
    "power armour",
    "powerarmor",
    "apa",
    "remnants",
];

static RESPIRATOR: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [r"\brespirator\b", r"\bhalf\s+mask\b"]
        .iter()
        .map(|p| Regex::new(p).unwrap())
        .collect()
});
static GAS_MASK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bgas\s*mask\b").unwrap());
static CLOTH: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [r"\bbandana\b", r"\bscarf\b", r"\bcloth\s+wrap\b"]
        .iter()
        .map(|p| Regex::new(p).unwrap())
        .collect()
});
static MASK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bmask\b").unwrap());
static FLIGHT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bflight\s+helmet\b").unwrap());
static FISH_BOWL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bfish\s*bowl\b").unwrap());
static BOX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bbox\s+helmet\b").unwrap());
static METAL: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [r"\bmetal\b", r"\briot\b", r"\branger\b"]
        .iter()
        .map(|p| Regex::new(p).unwrap())
        .collect()
});

fn find(profiles: &[Profile], edid: &str) -> Option<String> {
    profiles
        .iter()
        .find(|p| p.edid.to_lowercase() == edid.to_lowercase())
        .map(|p| p.key())
}

/// Suggest a VoiceFX profile key only for records that look like actual
/// headwear. Python's unused `plugin_name` parameter was dropped.
pub fn suggest_profile(record: &PluginRecord, profiles: &[Profile]) -> Option<String> {
    let s = record.searchable();

    // VoiceFX works from worn armor keywords, but a helmet profile belongs on
    // face/head-covering records, not on every piece in an armor set.
    if !HEADWEAR.iter().any(|re| re.is_match(&s)) {
        return None;
    }

    // Resolve dedicated power-armor helmet profiles before generic headwear.
    let is_pa = PA_SUBSTRINGS.iter().any(|token| s.contains(token)) || PA_DETECT.is_match(&s);
    if is_pa {
        for (pattern, edid) in PA_PATTERNS.iter() {
            if pattern.is_match(&s) {
                return find(profiles, edid);
            }
        }
        // A headwear record clearly belonging to a PA set but with no known
        // generation is safer without an automatic profile suggestion.
        return None;
    }

    if RESPIRATOR.iter().any(|re| re.is_match(&s)) {
        return find(profiles, "VoiceFX_Respirator");
    }
    if GAS_MASK.is_match(&s) {
        return if ["high quality", "premium", "m45"]
            .iter()
            .any(|token| s.contains(token))
        {
            find(profiles, "VoiceFX_GasMask_HighQuality")
        } else {
            find(profiles, "VoiceFX_GasMask_LowQuality")
        };
    }
    if CLOTH.iter().any(|re| re.is_match(&s)) {
        return find(profiles, "VoiceFX_Cloth");
    }
    if MASK.is_match(&s) {
        return find(profiles, "VoiceFX_Mask");
    }
    if FLIGHT.is_match(&s) {
        return find(profiles, "VoiceFX_FlightHelmet");
    }
    if FISH_BOWL.is_match(&s) {
        return find(profiles, "VoiceFX_FishBowl");
    }
    if BOX.is_match(&s) {
        return find(profiles, "VoiceFX_Box");
    }
    if METAL.iter().any(|re| re.is_match(&s)) {
        return find(profiles, "VoiceFX_Helmet_Metal");
    }
    find(profiles, "VoiceFX_Helmet")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(edid: &str, name: &str) -> PluginRecord {
        PluginRecord {
            signature: "ARMO".to_owned(),
            raw_form_id: 0x0100_0001,
            local_form_id: "000001".to_owned(),
            editor_id: edid.to_owned(),
            display_name: name.to_owned(),
        }
    }

    /// Ported: `test_auto_suggestions_do_not_tag_non_headwear_or_patriot_ring`.
    #[test]
    fn no_suggestions_for_non_headwear_or_patriot_ring() {
        let profiles = crate::profiles::load_profiles(&[]);
        let cases = [
            ("f3DNPC_Armor_PatriotRing", "Championship Ring"),
            ("Armor_Riot_Torso", "Riot Armor Chestplate"),
            (
                "armo_RangerCombatArmor_GT",
                "Ranger Combat Armor Enhanced GT",
            ),
            ("armo_RiotGearArmor_GT", "Riot Gear Enhanced GT"),
            ("00_Armor_Power_APA_Torso", "APA Mk. 1 Torso"),
        ];
        for (edid, name) in cases {
            assert_eq!(
                suggest_profile(&rec(edid, name), &profiles),
                None,
                "unexpected suggestion for {name}"
            );
        }
    }

    /// Ported: `test_auto_suggestions_keep_riot_helmet_as_metal_helmet`.
    #[test]
    fn riot_helmet_suggests_metal_helmet() {
        let profiles = crate::profiles::load_profiles(&[]);
        let suggestion =
            suggest_profile(&rec("armo_RiotHelmet_GT", "Riot Gear Helmet GT"), &profiles)
                .expect("riot helmet should suggest a profile");
        let profile = profiles
            .iter()
            .find(|p| p.key() == suggestion)
            .expect("suggestion must resolve to a known profile");
        assert_eq!(profile.edid, "VoiceFX_Helmet_Metal");
    }

    #[test]
    fn gas_mask_quality_split_and_respirator() {
        let profiles = crate::profiles::load_profiles(&[]);
        let premium = suggest_profile(&rec("armo_M45", "Premium High Quality Gas Mask"), &profiles);
        assert_eq!(
            profiles
                .iter()
                .find(|p| Some(p.key().as_str()) == premium.as_deref())
                .unwrap()
                .edid,
            "VoiceFX_GasMask_HighQuality"
        );
        let cheap = suggest_profile(&rec("armo_GasMask", "Worn Gas Mask"), &profiles);
        assert_eq!(
            profiles
                .iter()
                .find(|p| Some(p.key().as_str()) == cheap.as_deref())
                .unwrap()
                .edid,
            "VoiceFX_GasMask_LowQuality"
        );
        let resp = suggest_profile(&rec("armo_Resp", "Half Mask Respirator"), &profiles);
        assert_eq!(
            profiles
                .iter()
                .find(|p| Some(p.key().as_str()) == resp.as_deref())
                .unwrap()
                .edid,
            "VoiceFX_Respirator"
        );
    }
}
