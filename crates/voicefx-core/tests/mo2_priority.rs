// SPDX-License-Identifier: GPL-3.0-only

//! MO2 virtual-Data priority matrix: the five ported `MO2PriorityTests` from
//! `test_core.py` plus the two new cases from CP-03's scope (exact
//! no-modlist warning text, `active_only` fallback filtering).

mod common;

use std::path::Path;

use common::{concat, make_plugin, record, subrecord};
use voicefx_core::mo2::{collect_plugin_candidates, resolve_mo2_paths};
use voicefx_core::plugin::PluginSource;

/// The Python suite's `_write_plugin` helper (creates parents, same bytes).
fn write_plugin(path: &Path, local_id: u32, label: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let armor = record(
        "ARMO",
        0x0100_0000 | local_id,
        &concat(&[
            subrecord("EDID", format!("armo_{label}Helmet\x00").as_bytes()),
            subrecord("FULL", format!("{label} Helmet\x00").as_bytes()),
        ]),
        0,
    );
    make_plugin(path, 0, &["Fallout4.esm"], &[armor]);
}

/// Ported: `test_enabled_mo2_left_pane_priority_wins_without_duplicate_warning`.
#[test]
fn enabled_mo2_left_pane_priority_wins_without_duplicate_warning() {
    let td = tempfile::tempdir().unwrap();
    let root = td.path().join("Instance");
    std::fs::create_dir_all(root.join("mods/Mod A")).unwrap();
    std::fs::create_dir_all(root.join("mods/Mod B")).unwrap();
    let profile = root.join("profiles/Default");
    std::fs::create_dir_all(&profile).unwrap();
    write_plugin(&root.join("mods/Mod A/Shared.esp"), 0x101, "Lower");
    write_plugin(&root.join("mods/Mod B/Shared.esp"), 0x102, "Winner");
    std::fs::write(profile.join("modlist.txt"), b"+Mod A\n+Mod B\n").unwrap();
    std::fs::write(profile.join("plugins.txt"), b"*Shared.esp\n").unwrap();

    let collected =
        collect_plugin_candidates(Some(&root), Some(&profile), None, None, true, None, None);
    assert_eq!(collected.infos.len(), 1);
    assert_eq!(collected.infos[0].mod_name, "Mod B");
    assert_eq!(collected.infos[0].records[0].display_name, "Winner Helmet");
    assert!(!collected
        .warnings
        .iter()
        .any(|w| w.contains("Duplicate plugin filename")));
}

/// Ported: `test_disabled_mo2_copy_does_not_shadow_physical_data`.
#[test]
fn disabled_mo2_copy_does_not_shadow_physical_data() {
    let td = tempfile::tempdir().unwrap();
    let root = td.path().join("Instance");
    std::fs::create_dir_all(root.join("mods/Disabled Mod")).unwrap();
    let profile = root.join("profiles/Default");
    std::fs::create_dir_all(&profile).unwrap();
    let game = td.path().join("Fallout 4");
    std::fs::create_dir_all(game.join("Data")).unwrap();
    write_plugin(
        &root.join("mods/Disabled Mod/Shared.esp"),
        0x101,
        "Disabled",
    );
    write_plugin(&game.join("Data/Shared.esp"), 0x102, "VanillaData");
    std::fs::write(profile.join("modlist.txt"), b"-Disabled Mod\n").unwrap();
    std::fs::write(profile.join("plugins.txt"), b"*Shared.esp\n").unwrap();

    let collected = collect_plugin_candidates(
        Some(&root),
        Some(&profile),
        Some(&game),
        None,
        true,
        None,
        None,
    );
    assert_eq!(collected.infos.len(), 1);
    assert_eq!(collected.infos[0].source, PluginSource::Fallout4Data);
    assert_eq!(
        collected.infos[0].records[0].display_name,
        "VanillaData Helmet"
    );
}

/// Ported: `test_mo2_overwrite_wins_over_enabled_left_pane_mod`.
#[test]
fn mo2_overwrite_wins_over_enabled_left_pane_mod() {
    let td = tempfile::tempdir().unwrap();
    let root = td.path().join("Instance");
    std::fs::create_dir_all(root.join("mods/Armor Mod")).unwrap();
    let profile = root.join("profiles/Default");
    std::fs::create_dir_all(&profile).unwrap();
    write_plugin(&root.join("mods/Armor Mod/Shared.esp"), 0x101, "ModFile");
    write_plugin(&root.join("overwrite/Shared.esp"), 0x102, "OverwriteFile");
    std::fs::write(profile.join("modlist.txt"), b"+Armor Mod\n").unwrap();
    std::fs::write(profile.join("plugins.txt"), b"*Shared.esp\n").unwrap();

    let collected =
        collect_plugin_candidates(Some(&root), Some(&profile), None, None, true, None, None);
    assert_eq!(collected.infos.len(), 1);
    assert_eq!(collected.infos[0].source, PluginSource::Mo2Overwrite);
    assert_eq!(
        collected.infos[0].records[0].display_name,
        "OverwriteFile Helmet"
    );
}

/// Ported: `test_no_enabled_mo2_mod_uses_data_instead_of_arbitrary_mod_copy`.
#[test]
fn no_enabled_mo2_mod_uses_data_instead_of_arbitrary_mod_copy() {
    let td = tempfile::tempdir().unwrap();
    let root = td.path().join("Instance");
    std::fs::create_dir_all(root.join("mods/Disabled A")).unwrap();
    std::fs::create_dir_all(root.join("mods/Disabled B")).unwrap();
    let profile = root.join("profiles/Default");
    std::fs::create_dir_all(&profile).unwrap();
    let game = td.path().join("Fallout 4");
    std::fs::create_dir_all(game.join("Data")).unwrap();
    write_plugin(&root.join("mods/Disabled A/Shared.esp"), 0x101, "DisabledA");
    write_plugin(&root.join("mods/Disabled B/Shared.esp"), 0x102, "DisabledB");
    write_plugin(&game.join("Data/Shared.esp"), 0x103, "DataWinner");
    std::fs::write(profile.join("modlist.txt"), b"-Disabled A\n-Disabled B\n").unwrap();
    std::fs::write(profile.join("plugins.txt"), b"*Shared.esp\n").unwrap();

    let collected = collect_plugin_candidates(
        Some(&root),
        Some(&profile),
        Some(&game),
        None,
        false,
        None,
        None,
    );
    assert_eq!(collected.infos.len(), 1);
    assert_eq!(collected.infos[0].source, PluginSource::Fallout4Data);
    assert_eq!(
        collected.infos[0].records[0].display_name,
        "DataWinner Helmet"
    );
}

/// Ported: `test_mo2_profile_active_status_and_mods_folder_selection`.
#[test]
fn mo2_profile_active_status_and_mods_folder_selection() {
    let td = tempfile::tempdir().unwrap();
    let instance = td.path().join("Instance");
    let mod_dir = instance.join("mods/Test Armor Mod");
    let profile_dir = instance.join("profiles/Default");
    std::fs::create_dir_all(&mod_dir).unwrap();
    std::fs::create_dir_all(&profile_dir).unwrap();
    let plugin = mod_dir.join("TestArmor.esp");
    let rec = record(
        "ARMO",
        0x0100_0123,
        &subrecord("EDID", b"armo_TestHelmet\x00"),
        0,
    );
    make_plugin(&plugin, 0, &["Fallout4.esm"], &[rec]);
    std::fs::write(profile_dir.join("plugins.txt"), b"*TestArmor.esp\n").unwrap();
    std::fs::write(profile_dir.join("modlist.txt"), b"+Test Armor Mod\n").unwrap();

    let collected = collect_plugin_candidates(
        Some(&instance.join("mods")),
        Some(&profile_dir),
        None,
        None,
        true,
        None,
        None,
    );

    assert!(collected.warnings.is_empty());
    assert_eq!(collected.infos.len(), 1);
    assert_eq!(collected.infos[0].name, "TestArmor.esp");
    assert_eq!(collected.infos[0].active, Some(true));
    assert_eq!(collected.infos[0].mod_name, "Test Armor Mod");
    assert_eq!(
        resolve_mo2_paths(&instance.join("mods")).1,
        instance.join("profiles")
    );
}

/// New: without modlist.txt the duplicate-plugin warning is emitted with the
/// exact Python wording, and the highest-priority copy still wins by path.
#[test]
fn no_modlist_duplicate_emits_exact_warning() {
    let td = tempfile::tempdir().unwrap();
    let root = td.path().join("Instance");
    std::fs::create_dir_all(root.join("mods/Mod A")).unwrap();
    std::fs::create_dir_all(root.join("mods/Mod B")).unwrap();
    let profile = root.join("profiles/Default");
    std::fs::create_dir_all(&profile).unwrap();
    write_plugin(&root.join("mods/Mod A/Shared.esp"), 0x101, "Lower");
    write_plugin(&root.join("mods/Mod B/Shared.esp"), 0x102, "Winner");
    std::fs::write(profile.join("plugins.txt"), b"*Shared.esp\n").unwrap();

    let collected =
        collect_plugin_candidates(Some(&root), Some(&profile), None, None, false, None, None);
    assert_eq!(collected.infos.len(), 1);
    assert_eq!(collected.infos[0].mod_name, "Mod B");
    // Component-wise join: a single string keeps '/' separators on Windows,
    // which would not match the walked path's rendering.
    let winner_path = root.join("mods").join("Mod B").join("Shared.esp");
    assert_eq!(
        collected.warnings,
        vec![format!(
            "MO2 priority could not be verified for duplicate plugin 'Shared.esp' because the selected profile has no modlist.txt. Fallback selected: {}",
            winner_path.display()
        )]
    );
}

/// New: `active_only` drops the disabled fallback candidate entirely; without
/// it the candidate stays visible but inactive.
#[test]
fn active_only_drops_disabled_fallback() {
    let td = tempfile::tempdir().unwrap();
    let root = td.path().join("Instance");
    std::fs::create_dir_all(root.join("mods/Disabled Mod")).unwrap();
    let profile = root.join("profiles/Default");
    std::fs::create_dir_all(&profile).unwrap();
    write_plugin(
        &root.join("mods/Disabled Mod/Shared.esp"),
        0x101,
        "Disabled",
    );
    std::fs::write(profile.join("modlist.txt"), b"-Disabled Mod\n").unwrap();
    std::fs::write(profile.join("plugins.txt"), b"*Other.esp\n").unwrap();

    let collected =
        collect_plugin_candidates(Some(&root), Some(&profile), None, None, true, None, None);
    assert!(collected.infos.is_empty());

    let collected =
        collect_plugin_candidates(Some(&root), Some(&profile), None, None, false, None, None);
    assert_eq!(collected.infos.len(), 1);
    assert_eq!(collected.infos[0].active, Some(false));
}

/// New: progress messages flow in the Python order and wording.
#[test]
fn progress_messages_flow() {
    let td = tempfile::tempdir().unwrap();
    let instance = td.path().join("Instance");
    let mod_dir = instance.join("mods/Test Armor Mod");
    let profile_dir = instance.join("profiles/Default");
    std::fs::create_dir_all(&mod_dir).unwrap();
    std::fs::create_dir_all(&profile_dir).unwrap();
    write_plugin(&mod_dir.join("TestArmor.esp"), 0x123, "Test");
    std::fs::write(profile_dir.join("plugins.txt"), b"*TestArmor.esp\n").unwrap();
    std::fs::write(profile_dir.join("modlist.txt"), b"+Test Armor Mod\n").unwrap();

    let messages: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());
    let _collected = collect_plugin_candidates(
        Some(&instance.join("mods")),
        Some(&profile_dir),
        None,
        None,
        true,
        Some(&|message| messages.borrow_mut().push(message.to_owned())),
        None,
    );
    let messages = messages.into_inner();
    assert!(messages
        .iter()
        .any(|m| m.starts_with("Finding plugins in ")));
    assert!(messages
        .iter()
        .any(|m| m == "Reading plugin 1/1: TestArmor.esp"));
}

/// New (CP-06): a pre-set cancel token stops collection before any work.
#[test]
fn cancel_token_stops_collection_immediately() {
    let td = tempfile::tempdir().unwrap();
    let root = td.path().join("Instance");
    std::fs::create_dir_all(root.join("mods/Mod A")).unwrap();
    let profile = root.join("profiles/Default");
    std::fs::create_dir_all(&profile).unwrap();
    write_plugin(&root.join("mods/Mod A/Shared.esp"), 0x101, "X");
    std::fs::write(profile.join("modlist.txt"), b"+Mod A\n").unwrap();
    std::fs::write(profile.join("plugins.txt"), b"*Shared.esp\n").unwrap();

    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let collected = collect_plugin_candidates(
        Some(&root),
        Some(&profile),
        None,
        None,
        false,
        None,
        Some(&cancel),
    );
    assert!(collected.infos.is_empty());
}

/// New (CP-06): cancelling mid-scan via a progress callback stops before
/// parsing completes and yields no infos.
#[test]
fn cancel_token_stops_mid_scan() {
    let td = tempfile::tempdir().unwrap();
    let root = td.path().join("Instance");
    std::fs::create_dir_all(root.join("mods/Mod A")).unwrap();
    let profile = root.join("profiles/Default");
    std::fs::create_dir_all(&profile).unwrap();
    write_plugin(&root.join("mods/Mod A/Shared.esp"), 0x101, "X");
    std::fs::write(profile.join("modlist.txt"), b"+Mod A\n").unwrap();
    std::fs::write(profile.join("plugins.txt"), b"*Shared.esp\n").unwrap();

    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let cancel_for_progress = cancel.clone();
    let progress = move |_message: &str| {
        // Cancel as soon as the first progress message arrives.
        cancel_for_progress.store(true, std::sync::atomic::Ordering::Relaxed);
    };
    let collected = collect_plugin_candidates(
        Some(&root),
        Some(&profile),
        None,
        None,
        false,
        Some(&progress),
        Some(&cancel),
    );
    assert!(collected.infos.is_empty());
}
