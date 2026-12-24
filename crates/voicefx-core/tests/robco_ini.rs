// SPDX-License-Identifier: GPL-3.0-only

//! RobCo INI parsing, audit, and INI-emission tests: the eight ported
//! Python tests plus the new coverage from CP-05's scope. Byte parity with
//! the Python emitter lives in `tests/parity.rs`.

mod common;

use std::collections::HashMap;

use common::{concat, make_plugin_bytes, record, subrecord};
use voicefx_core::audit::{find_existing_assignments, find_removal_readd_risks, AuditKind};
use voicefx_core::constants::ESL_HEADER_FLAG;
use voicefx_core::ini::build_ini;
use voicefx_core::plugin::{parse_plugin, PluginRecord, PluginSource};
use voicefx_core::profiles::{builtin_profiles, load_profiles, ArmorItem, Profile};
use voicefx_core::robco::{collect_robco_armor_configs, is_robco_armor_ini, parse_robco_armor_ini};

type Assignments = HashMap<String, (ArmorItem, Profile)>;

fn armor_item() -> ArmorItem {
    ArmorItem {
        plugin: "NCRArmourPack.esl".to_owned(),
        form_id: "00080B".to_owned(),
        name: "NCR Helmet".to_owned(),
        editor_id: "armo_NCRHelmet".to_owned(),
        source: PluginSource::Mo2,
        mod_name: "NCR Outfit Pack".to_owned(),
        active: Some(true),
        suggestion: None,
        record: PluginRecord {
            signature: "ARMO".to_owned(),
            raw_form_id: 0x0100_080B,
            local_form_id: "00080B".to_owned(),
            editor_id: "armo_NCRHelmet".to_owned(),
            display_name: "NCR Helmet".to_owned(),
        },
    }
}

fn profile_by_edid(profiles: &[Profile], edid: &str) -> Profile {
    profiles
        .iter()
        .find(|p| p.edid == edid)
        .unwrap_or_else(|| panic!("missing profile {edid}"))
        .clone()
}

fn assignments(entries: Vec<(ArmorItem, Profile)>) -> Assignments {
    entries
        .into_iter()
        .map(|(armor, profile)| (armor.key(), (armor, profile)))
        .collect()
}

/// Ported: `test_robco_ini_discovery_requires_plugins_subdirectory`.
#[test]
fn robco_ini_discovery_requires_plugins_subdirectory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let actual = root.join("F4SE/Plugins/RobCo_Patcher/armor/voicefx.ini");
    let legacy_wrong = root.join("F4SE/RobCo_Patcher/armor/voicefx.ini");
    std::fs::create_dir_all(actual.parent().unwrap()).unwrap();
    std::fs::create_dir_all(legacy_wrong.parent().unwrap()).unwrap();
    assert!(is_robco_armor_ini(&actual));
    assert!(!is_robco_armor_ini(&legacy_wrong));
}

/// Ported: `test_existing_robco_ini_exact_and_broad_rules`.
#[test]
fn existing_robco_ini_exact_and_broad_rules() {
    let dir = tempfile::tempdir().unwrap();
    let ini = dir
        .path()
        .join("F4SE/Plugins/RobCo_Patcher/armor/existing.ini");
    std::fs::create_dir_all(ini.parent().unwrap()).unwrap();
    std::fs::write(
        &ini,
        "filterByArmors=NCRArmourPack.esl|00080B:keywordsToAdd=VoiceFXFramework.esp|00100B\n\
         filterByModNames=Some Mod:keywordsToAdd=VoiceFXFramework.esp|001007\n",
    )
    .unwrap();
    let rules = parse_robco_armor_ini(&ini, PluginSource::Mo2, "Existing Patch", Some(true));
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].armor_refs, ["NCRArmourPack.esl|00080B"]);
    assert!(!rules[0].broad);
    assert!(rules[1].broad);
}

/// Ported: `test_generated_ini_documents_correct_robco_path` (also covered
/// by the empty-plan unit test in `src/ini.rs`).
#[test]
fn generated_ini_documents_correct_robco_path() {
    let ini = build_ini(&HashMap::new(), &HashMap::new(), &HashMap::new(), None);
    assert!(ini.contains("Data/F4SE/Plugins/RobCo_Patcher/armor/"));
    assert!(!ini.contains("Data/F4SE/RobCo_Patcher/armor/"));
}

/// Ported: `test_voicefx_profile_and_robco_output`.
#[test]
fn voicefx_profile_and_robco_output() {
    let data = make_plugin_bytes(
        ESL_HEADER_FLAG,
        &["NCRArmourPack.esl"],
        &[record(
            "ARMO",
            0x0100_080B,
            &concat(&[
                subrecord("EDID", b"armo_RangerCombatHelmet_GT\x00"),
                subrecord("FULL", b"Ranger Combat Helmet GT\x00"),
            ]),
            0,
        )],
    );
    let parsed = parse_plugin(&data, "RangerEnhanced.esp", PluginSource::Folder, "", None).unwrap();
    let profiles = load_profiles(std::slice::from_ref(&parsed));
    let armor_record = &parsed.records[0];
    let suggestion =
        voicefx_core::suggest::suggest_profile(armor_record, &profiles).expect("suggestion");
    let selected = profile_by_edid(&profiles, {
        let key = suggestion.as_str();
        // Resolve the suggested key back to its EDID via the profile table.
        profiles
            .iter()
            .find(|p| p.key() == key)
            .map(|p| p.edid.as_str())
            .unwrap()
    });
    let armor = ArmorItem {
        plugin: "RangerEnhanced.esp".to_owned(),
        form_id: armor_record.local_form_id.clone(),
        name: armor_record.label().to_owned(),
        editor_id: armor_record.editor_id.clone(),
        source: PluginSource::Mo2,
        mod_name: "Ranger Armor Enhanced".to_owned(),
        active: Some(true),
        suggestion: Some(suggestion.clone()),
        record: armor_record.clone(),
    };
    let ini = build_ini(
        &assignments(vec![(armor, selected)]),
        &HashMap::new(),
        &HashMap::new(),
        None,
    );
    assert!(ini.contains(
        "filterByArmors=RangerEnhanced.esp|00080B:keywordsToAdd=VoiceFXFramework.esp|00100B"
    ));
}

/// Ported: `test_audit_finds_exact_existing_assignment`.
#[test]
fn audit_finds_exact_existing_assignment() {
    let data = make_plugin_bytes(
        0,
        &["VoiceFXFramework.esp"],
        &[record(
            "ARMO",
            0x0100_0010,
            &concat(&[
                subrecord("EDID", b"armo_TestHelmet\x00"),
                subrecord("FULL", b"Test Helmet\x00"),
                subrecord("KWDA", &0x0000_100Bu32.to_le_bytes()),
            ]),
            0,
        )],
    );
    let mut parsed = parse_plugin(&data, "Patch.esp", PluginSource::Folder, "", None).unwrap();
    parsed.active = Some(true);
    for reference in &mut parsed.armor_keyword_refs {
        reference.active = Some(true);
    }
    let profiles = load_profiles(std::slice::from_ref(&parsed));
    let armor_record = parsed
        .records
        .iter()
        .find(|r| r.signature == "ARMO")
        .unwrap();
    let item = ArmorItem {
        plugin: "Patch.esp".to_owned(),
        form_id: armor_record.local_form_id.clone(),
        name: armor_record.label().to_owned(),
        editor_id: armor_record.editor_id.clone(),
        source: PluginSource::Mo2,
        mod_name: "Patch Mod".to_owned(),
        active: Some(true),
        suggestion: None,
        record: armor_record.clone(),
    };
    let metal = profile_by_edid(&profiles, "VoiceFX_Helmet_Metal");
    let mut proposed = HashMap::new();
    proposed.insert(item.key(), (item, metal));
    let findings = find_existing_assignments(&proposed, &[parsed], &profiles, &[]);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].kind, AuditKind::Exact);
    assert_eq!(
        findings[0].existing_profile.as_ref().unwrap().edid,
        "VoiceFX_Helmet_Metal"
    );
}

/// Ported: `test_remove_only_ini_removes_one_selected_voicefx_profile`.
#[test]
fn remove_only_ini_removes_one_selected_voicefx_profile() {
    let armor = armor_item();
    let profiles = builtin_profiles();
    let metal = profile_by_edid(&profiles, "VoiceFX_Helmet_Metal");
    let mut removal_targets = HashMap::new();
    removal_targets.insert(armor.key(), (armor, vec![metal]));
    let ini = build_ini(
        &HashMap::new(),
        &HashMap::new(),
        &removal_targets,
        Some(&profiles),
    );
    assert!(ini.contains(
        "filterByArmors=NCRArmourPack.esl|00080B:keywordsToRemove=VoiceFXFramework.esp|00100B"
    ));
    assert!(!ini.contains(":keywordsToAdd="));
}

/// Ported: `test_remove_only_ini_removes_all_known_profiles`.
#[test]
fn remove_only_ini_removes_all_known_profiles() {
    let armor = armor_item();
    let profiles = builtin_profiles();
    let mut removal_targets = HashMap::new();
    removal_targets.insert(armor.key(), (armor, profiles.clone()));
    let ini = build_ini(
        &HashMap::new(),
        &HashMap::new(),
        &removal_targets,
        Some(&profiles),
    );
    assert!(ini.contains("keywordsToRemove="));
    assert!(ini.contains("VoiceFXFramework.esp|001001"));
    assert!(ini.contains("Fallout4.esm|183194"));
    assert!(!ini.contains(":keywordsToAdd="));
}

/// Ported: `test_removal_audit_warns_if_another_robco_rule_may_readd_profile`.
#[test]
fn removal_audit_warns_if_another_robco_rule_may_readd_profile() {
    let dir = tempfile::tempdir().unwrap();
    let ini_path = dir
        .path()
        .join("F4SE/Plugins/RobCo_Patcher/armor/existing.ini");
    std::fs::create_dir_all(ini_path.parent().unwrap()).unwrap();
    std::fs::write(
        &ini_path,
        "filterByArmors=NCRArmourPack.esl|00080B:keywordsToAdd=VoiceFXFramework.esp|00100B\n",
    )
    .unwrap();
    let rules = parse_robco_armor_ini(&ini_path, PluginSource::Mo2, "Existing Patch", Some(true));
    let armor = armor_item();
    let profiles = builtin_profiles();
    let metal = profile_by_edid(&profiles, "VoiceFX_Helmet_Metal");
    let mut removal_targets = HashMap::new();
    removal_targets.insert(armor.key(), (armor, vec![metal]));
    let risks = find_removal_readd_risks(&removal_targets, &rules, &profiles);
    assert_eq!(risks.len(), 1);
    assert_eq!(risks[0].1.mod_name, "Existing Patch");
}

/// Ported: `test_duplicate_robco_ini_uses_left_pane_priority` (from the
/// Python MO2PriorityTests class — it exercises the INI layer).
#[test]
fn duplicate_robco_ini_uses_left_pane_priority() {
    let td = tempfile::tempdir().unwrap();
    let root = td.path().join("Instance");
    let profile = root.join("profiles/Default");
    std::fs::create_dir_all(&profile).unwrap();
    for (mod_name, keyword) in [
        ("Low Priority", "VoiceFXFramework.esp|001007"),
        ("High Priority", "VoiceFXFramework.esp|00100B"),
    ] {
        let ini = root
            .join("mods")
            .join(mod_name)
            .join("F4SE/Plugins/RobCo_Patcher/armor/shared.ini");
        std::fs::create_dir_all(ini.parent().unwrap()).unwrap();
        std::fs::write(
            &ini,
            format!("filterByArmors=Shared.esp|000101:keywordsToAdd={keyword}\n"),
        )
        .unwrap();
    }
    std::fs::write(
        profile.join("modlist.txt"),
        b"+Low Priority\n+High Priority\n",
    )
    .unwrap();
    let (rules, warnings) = collect_robco_armor_configs(Some(&root), Some(&profile), None, None);
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].mod_name, "High Priority");
    assert_eq!(rules[0].profile_refs, ["VoiceFXFramework.esp|00100B"]);
    assert!(warnings.is_empty());
}

/// New: replace mode — old profiles removed (new one excluded), new added.
#[test]
fn replace_mode_removes_old_adds_new() {
    let armor = armor_item();
    let profiles = builtin_profiles();
    let helmet = profile_by_edid(&profiles, "VoiceFX_Helmet");
    let metal = profile_by_edid(&profiles, "VoiceFX_Helmet_Metal");
    let respirator = profile_by_edid(&profiles, "VoiceFX_Respirator");
    let mut removals = HashMap::new();
    removals.insert(armor.key(), vec![metal, respirator, helmet.clone()]);
    let ini = build_ini(
        &assignments(vec![(armor, helmet)]),
        &removals,
        &HashMap::new(),
        None,
    );
    assert!(ini.contains(
        "filterByArmors=NCRArmourPack.esl|00080B:keywordsToRemove=VoiceFXFramework.esp|00100B,VoiceFXFramework.esp|00100D:keywordsToAdd=VoiceFXFramework.esp|001007"
    ));
}

/// New: plugins grouped case-insensitively; records sorted by FormID.
#[test]
fn grouping_and_sort_order() {
    let profiles = builtin_profiles();
    let metal = profile_by_edid(&profiles, "VoiceFX_Helmet_Metal");
    let helmet = profile_by_edid(&profiles, "VoiceFX_Helmet");
    let respirator = profile_by_edid(&profiles, "VoiceFX_Respirator");
    let make = |plugin: &str, form_id: &str, name: &str, edid: &str| ArmorItem {
        plugin: plugin.to_owned(),
        form_id: form_id.to_owned(),
        name: name.to_owned(),
        editor_id: edid.to_owned(),
        source: PluginSource::Mo2,
        mod_name: String::new(),
        active: Some(true),
        suggestion: None,
        record: PluginRecord {
            signature: "ARMO".to_owned(),
            raw_form_id: 0x0100_0000,
            local_form_id: form_id.to_owned(),
            editor_id: edid.to_owned(),
            display_name: name.to_owned(),
        },
    };
    let ini = build_ini(
        &assignments(vec![
            (make("B.esp", "000002", "B Two", "armo_BTwo"), metal),
            (make("B.esp", "000001", "B One", "armo_BOne"), helmet),
            (
                make("a.esp", "000003", "A Three", "armo_AThree"),
                respirator,
            ),
        ]),
        &HashMap::new(),
        &HashMap::new(),
        None,
    );
    let a_pos = ini.find("; a.esp").expect("a.esp group");
    let b_pos = ini.find("; B.esp").expect("B.esp group");
    assert!(a_pos < b_pos, "case-insensitive plugin group order");
    let one_pos = ini.find("armo_BOne").unwrap();
    let two_pos = ini.find("armo_BTwo").unwrap();
    assert!(one_pos < two_pos, "numeric FormID order within group");
}

/// New: CR/LF in display names becomes spaces in the comment.
#[test]
fn crlf_sanitized_in_comments() {
    let profiles = builtin_profiles();
    let metal = profile_by_edid(&profiles, "VoiceFX_Helmet_Metal");
    let mut armor = armor_item();
    armor.name = "Bad\r\nName".to_owned();
    let ini = build_ini(
        &assignments(vec![(armor, metal)]),
        &HashMap::new(),
        &HashMap::new(),
        None,
    );
    assert!(ini.contains("; Bad  Name (armo_NCRHelmet)"));
    // Raw carriage returns must not survive anywhere (newlines are the
    // line separators themselves).
    assert!(!ini.contains('\r'));
}

/// New: a remove-only action overrides an assignment for the same key.
#[test]
fn remove_only_overrides_assignment() {
    let armor = armor_item();
    let profiles = builtin_profiles();
    let helmet = profile_by_edid(&profiles, "VoiceFX_Helmet");
    let metal = profile_by_edid(&profiles, "VoiceFX_Helmet_Metal");
    let mut removal_targets = HashMap::new();
    removal_targets.insert(armor.key(), (armor.clone(), vec![metal]));
    let ini = build_ini(
        &assignments(vec![(armor, helmet)]),
        &HashMap::new(),
        &removal_targets,
        None,
    );
    assert!(ini.contains("keywordsToRemove=VoiceFXFramework.esp|00100B"));
    assert!(!ini.contains(":keywordsToAdd="));
}

/// New: an empty profile list (or empty all_profiles) falls back to all
/// built-ins, matching Python's truthiness.
#[test]
fn empty_profile_lists_fall_back_to_builtins() {
    let armor = armor_item();
    let mut removal_targets = HashMap::new();
    removal_targets.insert(armor.key(), (armor, Vec::new()));
    let ini = build_ini(
        &HashMap::new(),
        &HashMap::new(),
        &removal_targets,
        Some(&[]),
    );
    assert!(ini.contains("Fallout4.esm|183194"));
    assert!(ini.contains("VoiceFXFramework.esp|001001"));
}
