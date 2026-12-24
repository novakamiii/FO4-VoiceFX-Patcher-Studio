// SPDX-License-Identifier: GPL-3.0-only

//! Profile discovery and built-in table tests. The suggestion heuristics
//! live as unit tests in `src/suggest.rs`; these cover the pieces that need
//! parsed plugin fixtures.

mod common;

use std::collections::HashSet;

use common::{concat, make_plugin_bytes, record, subrecord};
use regex::Regex;
use voicefx_core::plugin::{parse_plugin, PluginRecord, PluginSource};
use voicefx_core::profiles::{builtin_profiles, load_profiles, ArmorItem};

#[test]
fn builtin_table_is_sane() {
    let builtins = builtin_profiles();
    assert_eq!(builtins.len(), 18);
    let keys: HashSet<_> = builtins.iter().map(|p| p.key()).collect();
    assert_eq!(keys.len(), 18, "built-in keys must be unique");
    let hex = Regex::new(r"^[0-9A-F]{6}$").unwrap();
    for profile in &builtins {
        assert!(hex.is_match(&profile.form_id), "{}", profile.form_id);
        assert!(!profile.discovered);
    }
    let metal = builtins
        .iter()
        .find(|p| p.edid == "VoiceFX_Helmet_Metal")
        .unwrap();
    assert_eq!(metal.key(), "voicefxframework.esp|00100B");
    let x01 = builtins.iter().find(|p| p.edid == "ma_X01_Helmet").unwrap();
    assert_eq!(x01.plugin, "Fallout4.esm");
    assert_eq!(x01.form_id, "183194");
    assert_eq!(x01.category, "Power armor");
}

#[test]
fn load_profiles_sorts_by_category_name_plugin() {
    let profiles = load_profiles(&[]);
    let keys: Vec<_> = profiles
        .iter()
        .map(|p| {
            (
                p.category.to_lowercase(),
                p.name.to_lowercase(),
                p.plugin.to_lowercase(),
            )
        })
        .collect();
    let mut sorted_keys = keys.clone();
    sorted_keys.sort();
    assert_eq!(keys, sorted_keys);
}

/// Ported: the discovery half of
/// `test_profile_discovery_and_armor_suggestions`, extended with the
/// exclusion and derivation rules.
#[test]
fn discovery_derives_names_and_excludes_framework() {
    let kws = [
        record(
            "KYWD",
            0x0100_1020,
            &subrecord("EDID", b"VoiceFX_Cyber_Respirator\x00"),
            0,
        ),
        record(
            "KYWD",
            0x0100_1021,
            &subrecord("EDID", b"VoiceFXFramework\x00"),
            0,
        ),
        record(
            "KYWD",
            0x0100_1022,
            &subrecord("EDID", b"ma_Bear_Helmet\x00"),
            0,
        ),
        record(
            "KYWD",
            0x0100_1023,
            &subrecord("EDID", b"Unrelated_Keyword\x00"),
            0,
        ),
    ];
    let data = make_plugin_bytes(0, &["Fallout4.esm"], &kws);
    let parsed = parse_plugin(&data, "MoreFX.esp", PluginSource::Folder, "", None).unwrap();
    let profiles = load_profiles(&[parsed]);

    let cyber = profiles
        .iter()
        .find(|p| p.edid == "VoiceFX_Cyber_Respirator")
        .expect("VoiceFX keyword should be discovered");
    assert_eq!(cyber.name, "Cyber Respirator");
    assert_eq!(cyber.category, "Custom VoiceFX");
    assert_eq!(cyber.plugin, "MoreFX.esp");
    assert_eq!(cyber.form_id, "001020");
    assert!(cyber.discovered);

    assert!(!profiles.iter().any(|p| p.edid == "VoiceFXFramework"));

    let bear = profiles
        .iter()
        .find(|p| p.edid == "ma_Bear_Helmet")
        .expect("ma_*_helmet keyword should be discovered");
    assert_eq!(bear.name, "BEAR Power Armor");
    assert_eq!(bear.category, "Power armor");
    assert!(bear.discovered);

    assert!(!profiles.iter().any(|p| p.edid == "Unrelated_Keyword"));
}

/// A discovered keyword colliding with a built-in key replaces it, exactly
/// like the Python dict insert.
#[test]
fn discovered_profile_with_same_key_replaces_builtin() {
    let kw = record(
        "KYWD",
        0x0100_1007,
        &subrecord("EDID", b"VoiceFX_Helmet\x00"),
        0,
    );
    let data = make_plugin_bytes(0, &["Fallout4.esm"], &[kw]);
    let parsed = parse_plugin(
        &data,
        "VoiceFXFramework.esp",
        PluginSource::Folder,
        "",
        None,
    )
    .unwrap();
    let profiles = load_profiles(&[parsed]);
    let helmet = profiles
        .iter()
        .find(|p| p.edid == "VoiceFX_Helmet")
        .expect("Helmet profile must exist");
    assert!(
        helmet.discovered,
        "built-in entry should have been replaced"
    );
    assert_eq!(helmet.plugin, "VoiceFXFramework.esp");
}

/// Ported: the armor-suggestion half of
/// `test_profile_discovery_and_armor_suggestions` (APA → X-01).
#[test]
fn apa_helmet_suggests_x01() {
    let kw = record(
        "KYWD",
        0x0100_1020,
        &subrecord("EDID", b"VoiceFX_Cyber_Respirator\x00"),
        0,
    );
    let fx = parse_plugin(
        &make_plugin_bytes(0, &["Fallout4.esm"], &[kw]),
        "VoiceFXFramework.esp",
        PluginSource::Folder,
        "",
        None,
    )
    .unwrap();
    let profiles = load_profiles(&[fx]);

    let pa = record(
        "ARMO",
        0x0100_080A,
        &concat(&[
            subrecord("EDID", b"armo_APA_Mk1_Helm\x00"),
            subrecord("FULL", b"APA Mk. 1 Helm\x00"),
        ]),
        0,
    );
    let armor_info = parse_plugin(
        &make_plugin_bytes(
            voicefx_core::constants::ESL_HEADER_FLAG,
            &["Fallout4.esm"],
            &[pa],
        ),
        "Remnants.esp",
        PluginSource::Folder,
        "",
        None,
    )
    .unwrap();
    let armor_record = &armor_info.records[0];
    let suggestion = voicefx_core::suggest::suggest_profile(armor_record, &profiles)
        .expect("APA helmet suggests");
    let profile = profiles.iter().find(|p| p.key() == suggestion).unwrap();
    assert_eq!(profile.edid, "ma_X01_Helmet");
}

#[test]
fn armor_item_keys_and_searchable() {
    let record = PluginRecord {
        signature: "ARMO".to_owned(),
        raw_form_id: 0x0100_080B,
        local_form_id: "00080B".to_owned(),
        editor_id: "armo_NCRHelmet".to_owned(),
        display_name: "NCR Helmet".to_owned(),
    };
    let item = ArmorItem {
        plugin: "My Mod.ESP".to_owned(),
        form_id: "00080B".to_owned(),
        name: "NCR Helmet".to_owned(),
        editor_id: "armo_NCRHelmet".to_owned(),
        source: voicefx_core::plugin::PluginSource::Mo2,
        mod_name: "NCR Pack".to_owned(),
        active: Some(true),
        suggestion: None,
        record,
    };
    assert_eq!(item.key(), "my mod.esp|00080B");
    assert!(item.searchable().contains("ncr helmet"));
    assert!(item.searchable().contains("ncr pack"));
}
