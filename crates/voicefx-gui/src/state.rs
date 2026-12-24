// SPDX-License-Identifier: GPL-3.0-only

//! UI-derived pure logic, extracted for unit testing (CP-06): table row
//! derivation, helmet filtering, profile-picker visibility, and the
//! rescan-rebinding of assignments/removals (Python `_refresh_table`,
//! `_is_helmet_candidate`, `_refresh_profiles_list`, `_finish_scan`).

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use voicefx_core::plugin::PluginInfo;
use voicefx_core::profiles::{ArmorItem, Profile};

/// Python `_is_helmet_candidate` (line 1301).
static HELMET_FILTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:helm(?:et)?|headgear|mask|respirator|bandana|scarf|visor|faceplate)\b")
        .unwrap()
});

pub fn helmet_candidate(item: &ArmorItem) -> bool {
    HELMET_FILTER.is_match(&item.searchable())
}

/// One row of the armor table (Python's Treeview row values).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArmorRow {
    /// Armor identity key — the selection id.
    pub key: String,
    /// Display name falling back to the editor id (Python table col 1).
    pub name: String,
    pub plugin: String,
    pub form_id: String,
    /// "REMOVE all VoiceFX" / "REMOVE: …" / profile name / "Suggested: X" / "—".
    pub profile_text: String,
    /// "Enabled" / "Inactive" / "Unknown".
    pub status: &'static str,
    /// Source label plus mod name when present.
    pub source: String,
}

/// Derive the table rows for the current items and action state
/// (Python `_refresh_table` row logic, lines 1316–1338).
pub fn derive_rows(
    items: &[ArmorItem],
    assignments: &HashMap<String, (ArmorItem, Profile)>,
    removal_targets: &HashMap<String, (ArmorItem, Vec<Profile>)>,
    profiles: &[Profile],
) -> Vec<ArmorRow> {
    items
        .iter()
        .map(|item| {
            let profile_text = if let Some((_, removing)) = removal_targets.get(&item.key()) {
                if removing.len() >= profiles.len() {
                    "REMOVE all VoiceFX".to_owned()
                } else {
                    let names: Vec<&str> = removing.iter().map(|p| p.name.as_str()).collect();
                    format!("REMOVE: {}", names.join(", "))
                }
            } else if let Some((_, profile)) = assignments.get(&item.key()) {
                profile.name.clone()
            } else if let Some(suggestion) = &item.suggestion {
                match profiles.iter().find(|p| &p.key() == suggestion) {
                    Some(profile) => format!("Suggested: {}", profile.name),
                    None => "Suggested".to_owned(),
                }
            } else {
                "—".to_owned()
            };
            let status = match item.active {
                Some(true) => "Enabled",
                Some(false) => "Inactive",
                None => "Unknown",
            };
            let source = if item.mod_name.is_empty() {
                item.source.label().to_owned()
            } else {
                format!("{}: {}", item.source.label(), item.mod_name)
            };
            ArmorRow {
                key: item.key(),
                name: if item.name.is_empty() {
                    item.editor_id.clone()
                } else {
                    item.name.clone()
                },
                plugin: item.plugin.clone(),
                form_id: item.form_id.clone(),
                profile_text,
                status,
                source,
            }
        })
        .collect()
}

/// Search + helmet filter (Python `_refresh_table` checks, lines 1311–1315).
pub fn row_visible(item: &ArmorItem, search: &str, helmet_only: bool) -> bool {
    if helmet_only && !helmet_candidate(item) {
        return false;
    }
    let needle = search.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    item.searchable().contains(&needle) || item.form_id.to_lowercase().contains(&needle)
}

/// Indices into `profiles` matching the picker's search text and category
/// (Python `_refresh_profiles_list`, lines 1351–1370).
pub fn visible_profiles(profiles: &[Profile], search: &str, category: &str) -> Vec<usize> {
    let needle = search.trim().to_lowercase();
    profiles
        .iter()
        .enumerate()
        .filter(|(_, profile)| category == "All categories" || profile.category == category)
        .filter(|(_, profile)| {
            needle.is_empty()
                || [
                    &profile.name,
                    &profile.edid,
                    &profile.plugin,
                    &profile.description,
                    &profile.category,
                ]
                .iter()
                .any(|field| field.to_lowercase().contains(&needle))
        })
        .map(|(index, _)| index)
        .collect()
}

/// Fresh `ArmorItem`s from scanned plugins (ARMO records only), suggestions
/// not yet attached (Python `_finish_scan` items loop, lines 1263–1273).
pub fn rebuild_armor_items(plugin_infos: &[PluginInfo]) -> Vec<ArmorItem> {
    plugin_infos
        .iter()
        .flat_map(|plugin| {
            plugin.records.iter().filter_map(move |record| {
                (record.signature == "ARMO").then_some(ArmorItem {
                    plugin: plugin.name.clone(),
                    form_id: record.local_form_id.clone(),
                    name: record.label().to_owned(),
                    editor_id: record.editor_id.clone(),
                    source: plugin.source,
                    mod_name: plugin.mod_name.clone(),
                    active: plugin.active,
                    suggestion: None,
                    record: record.clone(),
                })
            })
        })
        .collect()
}

/// Rebind surviving assignments/removals onto freshly scanned items and
/// profiles (Python `_finish_scan` rebinding, lines 1275–1286). Assignments
/// survive only when both armor and profile keys still exist; removals
/// survive when the armor key exists, with vanished profile keys dropped.
/// Rebound action maps: assignments and removal targets after a rescan.
pub type ReboundState = (
    HashMap<String, (ArmorItem, Profile)>,
    HashMap<String, (ArmorItem, Vec<Profile>)>,
);

pub fn rebind_state(
    previous_assignments: &HashMap<String, String>,
    previous_removals: &HashMap<String, Vec<String>>,
    armor_items: &[ArmorItem],
    profiles: &[Profile],
) -> ReboundState {
    let armor_by_key: HashMap<String, &ArmorItem> =
        armor_items.iter().map(|i| (i.key(), i)).collect();
    let profile_by_key: HashMap<String, &Profile> = profiles.iter().map(|p| (p.key(), p)).collect();

    let mut assignments = HashMap::new();
    for (key, profile_key) in previous_assignments {
        if let (Some(item), Some(profile)) = (
            armor_by_key.get(key.as_str()),
            profile_by_key.get(profile_key.as_str()),
        ) {
            assignments.insert(key.clone(), ((*item).clone(), (*profile).clone()));
        }
    }
    let mut removals: HashMap<String, (ArmorItem, Vec<Profile>)> = HashMap::new();
    for (key, profile_keys) in previous_removals {
        if let Some(item) = armor_by_key.get(key.as_str()) {
            let list: Vec<Profile> = profile_keys
                .iter()
                .filter_map(|profile_key| {
                    profile_by_key
                        .get(profile_key.as_str())
                        .map(|p| (*p).clone())
                })
                .collect();
            removals.insert(key.clone(), ((*item).clone(), list));
        }
    }
    (assignments, removals)
}

/// Attach suggestion keys to items (Python `_finish_scan`, lines 1287–1289).
pub fn attach_suggestions(items: &mut [ArmorItem], profiles: &[Profile]) {
    let suggestions: Vec<Option<String>> = items
        .iter()
        .map(|item| voicefx_core::suggest::suggest_profile(&item.record, profiles))
        .collect();
    for (item, suggestion) in items.iter_mut().zip(suggestions) {
        item.suggestion = suggestion;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use voicefx_core::plugin::{PluginRecord, PluginSource};
    use voicefx_core::profiles::builtin_profiles;

    fn item(plugin: &str, form_id: &str, name: &str, edid: &str) -> ArmorItem {
        ArmorItem {
            plugin: plugin.to_owned(),
            form_id: form_id.to_owned(),
            name: name.to_owned(),
            editor_id: edid.to_owned(),
            source: PluginSource::Mo2,
            mod_name: "Some Mod".to_owned(),
            active: Some(true),
            suggestion: None,
            record: PluginRecord {
                signature: "ARMO".to_owned(),
                raw_form_id: 0x0100_0001,
                local_form_id: form_id.to_owned(),
                editor_id: edid.to_owned(),
                display_name: name.to_owned(),
            },
        }
    }

    fn helmet_profile() -> Profile {
        builtin_profiles()
            .into_iter()
            .find(|p| p.edid == "VoiceFX_Helmet")
            .unwrap()
    }

    #[test]
    fn rows_derive_all_profile_text_variants() {
        let profiles = builtin_profiles();
        let helmet = helmet_profile();
        let a = item("A.esp", "000001", "Helmet A", "armo_A");
        let b = item("A.esp", "000002", "Helmet B", "armo_B");
        let c = item("A.esp", "000003", "Helmet C", "armo_C");
        let d = item("A.esp", "000004", "Helmet D", "armo_D");
        let mut suggestion_item = item("A.esp", "000005", "Helmet E", "armo_E");
        suggestion_item.suggestion = Some(helmet.key());
        let items = vec![a.clone(), b.clone(), c.clone(), d.clone(), suggestion_item];

        let mut assignments = HashMap::new();
        assignments.insert(a.key(), (a.clone(), helmet.clone()));
        let mut removal_targets = HashMap::new();
        removal_targets.insert(b.key(), (b.clone(), profiles.clone()));
        removal_targets.insert(c.key(), (c.clone(), vec![helmet.clone()]));

        let rows = derive_rows(&items, &assignments, &removal_targets, &profiles);
        assert_eq!(rows[0].profile_text, "Helmet"); // assigned profile name
        assert_eq!(rows[1].profile_text, "REMOVE all VoiceFX");
        assert_eq!(rows[2].profile_text, "REMOVE: Helmet");
        assert_eq!(rows[3].profile_text, "—");
        assert_eq!(rows[4].profile_text, "Suggested: Helmet");
        assert_eq!(rows[0].status, "Enabled");
        assert_eq!(rows[0].source, "MO2: Some Mod");
        assert_eq!(rows[0].key, "a.esp|000001");
    }

    #[test]
    fn status_column_covers_tri_state() {
        let profiles = builtin_profiles();
        let mut unknown = item("A.esp", "000001", "H", "armo_H");
        unknown.active = None;
        let mut inactive = item("A.esp", "000002", "H", "armo_H2");
        inactive.active = Some(false);
        let rows = derive_rows(
            &[unknown, inactive],
            &HashMap::new(),
            &HashMap::new(),
            &profiles,
        );
        assert_eq!(rows[0].status, "Unknown");
        assert_eq!(rows[1].status, "Inactive");
    }

    #[test]
    fn helmet_filter_matches_python_words() {
        assert!(helmet_candidate(&item("A.esp", "1", "Combat Helmet", "x")));
        assert!(helmet_candidate(&item("A.esp", "1", "Great Helm", "x")));
        assert!(helmet_candidate(&item("A.esp", "1", "Faceplate", "x")));
        assert!(!helmet_candidate(&item("A.esp", "1", "Chestplate", "x")));
        assert!(!helmet_candidate(&item("A.esp", "1", "Legs", "x")));
    }

    #[test]
    fn search_matches_name_editorid_plugin_mod_and_formid() {
        let it = item("MyMod.esp", "00080B", "NCR Helmet", "armo_NCRHelmet");
        assert!(row_visible(&it, "ncr", false));
        assert!(row_visible(&it, "mymod", false));
        assert!(row_visible(&it, "00080B", false));
        assert!(row_visible(&it, "00080b", false));
        assert!(row_visible(&it, "some mod", false));
        assert!(!row_visible(&it, "raider", false));
    }

    #[test]
    fn profile_picker_filters_by_category_and_search() {
        let profiles = builtin_profiles();
        let all = visible_profiles(&profiles, "", "All categories");
        assert_eq!(all.len(), profiles.len());
        let masks = visible_profiles(&profiles, "", "Masks");
        assert!(profiles[masks[0]].category == "Masks");
        let searched = visible_profiles(&profiles, "respirator", "All categories");
        assert_eq!(searched.len(), 1);
        assert!(visible_profiles(&profiles, "zzzz", "All categories").is_empty());
    }

    #[test]
    fn rebind_keeps_surviving_entries_and_drops_dead_ones() {
        let profiles = builtin_profiles();
        let helmet = helmet_profile();
        let metal = profiles
            .iter()
            .find(|p| p.edid == "VoiceFX_Helmet_Metal")
            .unwrap();

        let mut previous_assignments = HashMap::new();
        previous_assignments.insert("a.esp|000001".to_owned(), helmet.key()); // survives
        previous_assignments.insert("a.esp|000099".to_owned(), helmet.key()); // dead armor
        previous_assignments.insert("a.esp|000002".to_owned(), "gone.esp|000001".to_owned()); // dead profile

        let mut previous_removals = HashMap::new();
        previous_removals.insert(
            "a.esp|000001".to_owned(),
            vec![helmet.key(), "gone.esp|000001".to_owned()], // dead profile dropped
        );
        previous_removals.insert("a.esp|000099".to_owned(), vec![metal.key()]); // dead armor

        let items = vec![
            item("A.esp", "000001", "H", "armo_H"),
            item("A.esp", "000002", "H2", "armo_H2"),
        ];
        let (assignments, removals) =
            rebind_state(&previous_assignments, &previous_removals, &items, &profiles);

        assert_eq!(assignments.len(), 1);
        assert!(assignments.contains_key("a.esp|000001"));
        assert_eq!(removals.len(), 1);
        let (_, list) = &removals["a.esp|000001"];
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].edid, "VoiceFX_Helmet");
    }

    #[test]
    fn suggestions_attach_after_rebuild() {
        let info = PluginInfo {
            name: "A.esp".to_owned(),
            source: PluginSource::Folder,
            mod_name: String::new(),
            header_flags: 0,
            masters: vec!["Fallout4.esm".to_owned()],
            records: vec![PluginRecord {
                signature: "ARMO".to_owned(),
                raw_form_id: 0x0100_0001,
                local_form_id: "000001".to_owned(),
                editor_id: "armo_RangerHelmet_GT".to_owned(),
                display_name: "Ranger Helmet GT".to_owned(),
            }],
            armor_keyword_refs: Vec::new(),
            active: Some(true),
        };
        let mut items = rebuild_armor_items(&[info]);
        assert_eq!(items.len(), 1);
        assert!(items[0].suggestion.is_none());
        let profiles = builtin_profiles();
        attach_suggestions(&mut items, &profiles);
        let key = items[0].suggestion.clone().expect("ranger helmet suggests");
        let profile = profiles.iter().find(|p| p.key() == key).unwrap();
        assert_eq!(profile.edid, "VoiceFX_Helmet_Metal");
    }
}
