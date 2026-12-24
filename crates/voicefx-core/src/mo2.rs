// SPDX-License-Identifier: GPL-3.0-only

//! MO2 integration: profile file parsing, path resolution, plugin candidate
//! collection, and virtual-Data winner selection.
//!
//! Ports Python lines 305–517 (`parse_plugins_txt` through
//! `collect_plugin_candidates`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use walkdir::WalkDir;

use crate::constants::is_plugin_extension;
use crate::plugin::{
    parse_plugin_file, PluginInfo, PluginParseError, PluginReadError, PluginSource,
};
use crate::text::decode_utf8_bom_lossy;

/// Directories never searched for plugins (Python `walk_plugins` ignore set).
const WALK_IGNORED_DIRS: [&str; 5] = [".git", "__pycache__", "downloads", "cache", "overwrite"];

/// `~` expansion via `HOME`, falling back to `USERPROFILE`
/// (Python `Path.expanduser` semantics for the platforms we target).
fn expanduser(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        if text == "~" {
            return PathBuf::from(home);
        }
        if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
            return PathBuf::from(&home).join(rest);
        }
    }
    path.to_owned()
}

/// The enabled-plugin set of an MO2 profile (`plugins.txt`). `None` means
/// the file is missing — activation status is *unknown*, not empty.
pub fn parse_plugins_txt(path: &Path) -> Option<HashSet<String>> {
    if !path.is_file() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let mut enabled = HashSet::new();
    for raw in decode_utf8_bom_lossy(&bytes).lines() {
        let line = raw.trim();
        if let Some(name) = line.strip_prefix('*') {
            enabled.insert(name.trim().to_lowercase());
        }
    }
    Some(enabled)
}

/// Parsed `modlist.txt`: left-pane priority (line index) per mod and the
/// enabled (`+`) set. Missing file → empty (Python returned empty too).
#[derive(Debug, Default, Clone)]
pub struct ModList {
    pub priorities: HashMap<String, i64>,
    pub enabled: HashSet<String>,
}

pub fn parse_modlist(path: &Path) -> ModList {
    let mut list = ModList::default();
    if !path.is_file() {
        return list;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return list;
    };
    for (index, raw) in decode_utf8_bom_lossy(&bytes).lines().enumerate() {
        let line = raw.trim();
        let mut chars = line.chars();
        let (Some(sign), Some(_)) = (chars.next(), chars.next()) else {
            continue;
        };
        if sign != '+' && sign != '-' {
            continue;
        }
        let name = line[1..].trim().to_lowercase();
        list.priorities.insert(name.clone(), index as i64);
        if sign == '+' {
            list.enabled.insert(name);
        }
    }
    list
}

/// Return `(mods directory, profiles directory)` from either an instance or
/// mods path (Python `resolve_mo2_paths`, lines 338–348).
pub fn resolve_mo2_paths(selected: &Path) -> (PathBuf, PathBuf) {
    let selected = expanduser(selected);
    if selected
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("mods"))
    {
        let profiles = selected
            .parent()
            .map(|parent| parent.join("profiles"))
            .unwrap_or_else(|| PathBuf::from("profiles"));
        return (selected, profiles);
    }
    let mods = selected.join("mods");
    let profiles = selected.join("profiles");
    if mods.is_dir() || profiles.is_dir() {
        let mods_root = if mods.is_dir() {
            mods
        } else {
            selected.clone()
        };
        return (mods_root, profiles);
    }
    // A user may select the actual mods folder even when it has a
    // nonstandard name.
    let profiles = selected
        .parent()
        .map(|parent| parent.join("profiles"))
        .unwrap_or_else(|| PathBuf::from("profiles"));
    (selected, profiles)
}

/// Sorted profile directories of an MO2 instance (case-insensitive order).
pub fn discover_mo2_profiles(instance: &Path) -> Vec<PathBuf> {
    let (_mods, profiles) = resolve_mo2_paths(instance);
    if !profiles.is_dir() {
        return Vec::new();
    }
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(profiles)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    dirs
}

/// Resolve the effective game `Data` folder: the folder itself when named
/// `Data`, `<root>/Data` when present, else the folder when it directly
/// contains plugin files (Python `resolve_game_data`, lines 358–368).
pub fn resolve_game_data(game_path: &Path) -> Option<PathBuf> {
    let game_path = expanduser(game_path);
    if !game_path.is_dir() {
        return None;
    }
    if game_path
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("data"))
    {
        return Some(game_path);
    }
    let data = game_path.join("Data");
    if data.is_dir() {
        return Some(data);
    }
    let has_plugins = std::fs::read_dir(&game_path)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().is_file())
        .any(|entry| {
            Path::new(&entry.file_name())
                .extension()
                .is_some_and(|ext| is_plugin_extension(&format!(".{}", ext.to_string_lossy())))
        });
    has_plugins.then_some(game_path)
}

/// All plugin files under `root`, depth-first, pruning the ignore
/// directories at every level (Python `walk_plugins`, lines 371–377).
pub fn walk_plugins(root: &Path) -> impl Iterator<Item = PathBuf> {
    WalkDir::new(root)
        .into_iter()
        .filter_entry(|entry| {
            // The root itself (depth 0) is always walked — a folder may be
            // *named* "overwrite" and passed as an explicit scan root.
            entry.depth() == 0
                || !entry.file_type().is_dir()
                || !WALK_IGNORED_DIRS
                    .contains(&entry.file_name().to_string_lossy().to_lowercase().as_str())
        })
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|ext| is_plugin_extension(&format!(".{}", ext.to_string_lossy())))
        })
        .map(|entry| entry.path().to_owned())
}

/// One physical copy of a plugin file found in a scan root
/// (Python `PluginCandidate`, lines 380–388).
#[derive(Debug, Clone)]
pub struct PluginCandidate {
    pub path: PathBuf,
    pub source: PluginSource,
    pub mod_name: String,
    pub priority: i64,
    pub active: Option<bool>,
    pub mod_enabled: Option<bool>,
}

/// The collected scan result: parsed plugins plus warnings, mirroring the
/// Python tuple return of `collect_plugin_candidates`.
pub struct CollectedPlugins {
    pub infos: Vec<PluginInfo>,
    pub warnings: Vec<String>,
}

struct RootScan<'a> {
    candidates: &'a mut HashMap<String, Vec<PluginCandidate>>,
    warnings: &'a mut Vec<String>,
    enabled_mods: &'a HashSet<String>,
    mod_priorities: &'a HashMap<String, i64>,
    modlist_available: bool,
    active_plugins: Option<&'a HashSet<String>>,
    progress: Option<&'a dyn Fn(&str)>,
    cancel: Option<&'a AtomicBool>,
}

impl RootScan<'_> {
    fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|c| c.load(Ordering::Relaxed))
    }

    fn add_root(
        &mut self,
        root: &Path,
        source: PluginSource,
        mo2: bool,
        mod_enabled_override: Option<bool>,
    ) {
        if !root.is_dir() {
            if source == PluginSource::Mo2 {
                self.warnings
                    .push(format!("MO2 mods folder not found: {}", root.display()));
            }
            return;
        }
        if let Some(progress) = self.progress {
            progress(&format!("Finding plugins in {} ...", root.display()));
        }
        for path in walk_plugins(root) {
            if self.cancelled() {
                return;
            }
            let mod_name = if mo2 {
                match path.strip_prefix(root) {
                    Ok(relative) => {
                        let mut parts = relative.components();
                        let first = parts.next();
                        if parts.next().is_some() {
                            first
                                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                                .unwrap_or_default()
                        } else {
                            // A file directly in the mods root: attribute it
                            // to the root directory itself (Python used
                            // `root.name`).
                            root.file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        }
                    }
                    Err(_) => path
                        .parent()
                        .and_then(Path::file_name)
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                }
            } else if source == PluginSource::Mo2Overwrite {
                "Overwrite".to_owned()
            } else {
                String::new()
            };

            let (mod_enabled, priority) = if mo2 {
                let lowered = mod_name.to_lowercase();
                let enabled = if self.modlist_available {
                    Some(self.enabled_mods.contains(&lowered))
                } else {
                    None
                };
                let priority = self.mod_priorities.get(&lowered).copied().unwrap_or(-1);
                (enabled, priority)
            } else {
                let priority = if source == PluginSource::Mo2Overwrite {
                    self.mod_priorities.values().copied().max().unwrap_or(-1) + 1
                } else {
                    -1
                };
                (mod_enabled_override, priority)
            };

            let mut active = self.active_plugins.map(|active| {
                active.contains(
                    &path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .unwrap_or_default(),
                )
            });
            if mod_enabled == Some(false) {
                active = Some(false);
            }

            let key = path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            self.candidates
                .entry(key)
                .or_default()
                .push(PluginCandidate {
                    path,
                    source,
                    mod_name,
                    priority,
                    active,
                    mod_enabled,
                });
        }
    }
}

/// Resolve duplicate plugin files using MO2's virtual Data priority
/// (Python `collect_plugin_candidates`, lines 390–517).
///
/// Winner precedence: MO2 Overwrite, then the highest-priority *enabled*
/// left-pane mod, then the physical Fallout 4 Data file, then an additional
/// folder. Disabled MO2 mods are not treated as mounted when modlist.txt is
/// available. Parse failures become warnings, not errors.
pub fn collect_plugin_candidates(
    mo2_instance: Option<&Path>,
    profile_dir: Option<&Path>,
    game_path: Option<&Path>,
    extra_folder: Option<&Path>,
    active_only: bool,
    progress: Option<&dyn Fn(&str)>,
    cancel: Option<&AtomicBool>,
) -> CollectedPlugins {
    let mut candidates: HashMap<String, Vec<PluginCandidate>> = HashMap::new();
    let mut warnings: Vec<String> = Vec::new();
    let active_plugins: Option<HashSet<String>> =
        profile_dir.and_then(|dir| parse_plugins_txt(&dir.join("plugins.txt")));
    let modlist_path = profile_dir.map(|dir| dir.join("modlist.txt"));
    let modlist_available = modlist_path.as_deref().is_some_and(Path::is_file);
    let modlist = modlist_path
        .as_deref()
        .filter(|_| modlist_available)
        .map(parse_modlist)
        .unwrap_or_default();

    let mut scan = RootScan {
        candidates: &mut candidates,
        warnings: &mut warnings,
        enabled_mods: &modlist.enabled,
        mod_priorities: &modlist.priorities,
        modlist_available,
        active_plugins: active_plugins.as_ref(),
        progress,
        cancel,
    };

    if let Some(instance) = mo2_instance {
        let (mods_root, _profiles) = resolve_mo2_paths(instance);
        scan.add_root(&mods_root, PluginSource::Mo2, true, None);
        let overwrite_root = mods_root.parent().map(|parent| parent.join("overwrite"));
        if overwrite_root.as_deref().is_some_and(Path::is_dir) {
            scan.add_root(
                overwrite_root.as_deref().unwrap(),
                PluginSource::Mo2Overwrite,
                false,
                Some(true),
            );
        }
    }
    let mut missing_data_warning: Option<String> = None;
    if let Some(game) = game_path {
        match resolve_game_data(game) {
            Some(data_root) => scan.add_root(&data_root, PluginSource::Fallout4Data, false, None),
            None => {
                missing_data_warning = Some(format!(
                    "Could not find a Data folder under: {}",
                    game.display()
                ))
            }
        }
    }
    if let Some(extra) = extra_folder {
        scan.add_root(extra, PluginSource::AdditionalFolder, false, None);
    }
    if let Some(message) = missing_data_warning {
        warnings.push(message);
    }

    let path_key = |candidate: &PluginCandidate| candidate.path.to_string_lossy().to_lowercase();
    let cancelled = || cancel.is_some_and(|c| c.load(Ordering::Relaxed));
    let mut selected: Vec<PluginCandidate> = Vec::new();
    for group in candidates.values() {
        if cancelled() {
            return CollectedPlugins {
                infos: Vec::new(),
                warnings,
            };
        }
        let overwrite: Vec<&PluginCandidate> = group
            .iter()
            .filter(|c| c.source == PluginSource::Mo2Overwrite)
            .collect();
        let mo2_group: Vec<&PluginCandidate> = group
            .iter()
            .filter(|c| c.source == PluginSource::Mo2)
            .collect();
        let data_group: Vec<&PluginCandidate> = group
            .iter()
            .filter(|c| c.source == PluginSource::Fallout4Data)
            .collect();
        let extra_group: Vec<&PluginCandidate> = group
            .iter()
            .filter(|c| c.source == PluginSource::AdditionalFolder)
            .collect();

        let winner = if !overwrite.is_empty() {
            overwrite.iter().min_by_key(|c| path_key(c)).copied()
        } else if !mo2_group.is_empty() {
            // A modlist is the source of truth for whether a left-pane mod is
            // mounted. Do not use disabled copies to shadow the physical Data file.
            let mounted: Vec<&PluginCandidate> = if modlist_available {
                mo2_group
                    .iter()
                    .filter(|c| c.mod_enabled == Some(true))
                    .copied()
                    .collect()
            } else {
                mo2_group.clone()
            };
            if !mounted.is_empty() {
                // Python's max() keeps the first of equal keys; Rust's
                // max_by_key() keeps the last — reverse to preserve the
                // Python tie-break.
                mounted
                    .iter()
                    .rev()
                    .max_by_key(|c| (c.priority, path_key(c)))
                    .copied()
            } else if !data_group.is_empty() {
                data_group.iter().min_by_key(|c| path_key(c)).copied()
            } else if !active_only {
                // No mounted/base copy exists. Keep one disabled candidate
                // visible for reference, but label it inactive and never
                // treat it as active.
                mo2_group
                    .iter()
                    .rev()
                    .max_by_key(|c| (c.priority, path_key(c)))
                    .copied()
            } else {
                None
            }
        } else if !data_group.is_empty() {
            data_group.iter().min_by_key(|c| path_key(c)).copied()
        } else if !extra_group.is_empty() {
            extra_group.iter().min_by_key(|c| path_key(c)).copied()
        } else {
            None
        };

        let Some(winner) = winner else { continue };
        if active_only && winner.active == Some(false) {
            continue;
        }
        // Identical plugin filenames in enabled MO2 mods are ordinary MO2
        // file conflicts. The left-pane priority winner is the one in the
        // virtual Data folder, so lower copies are silently shadowed instead
        // of reported as errors.
        if group.len() > 1 && !mo2_group.is_empty() && !modlist_available {
            warnings.push(format!(
                "MO2 priority could not be verified for duplicate plugin '{}' because the selected profile has no modlist.txt. Fallback selected: {}",
                winner
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                winner.path.display(),
            ));
        }
        selected.push(winner.clone());
    }

    selected.sort_by_key(|c| {
        c.path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    let total = selected.len();
    let mut infos = Vec::with_capacity(total);
    for (index, candidate) in selected.iter().enumerate() {
        if cancelled() {
            return CollectedPlugins { infos, warnings };
        }
        if let Some(progress) = progress {
            let name = candidate
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            progress(&format!("Reading plugin {}/{}: {}", index + 1, total, name));
        }
        match parse_plugin_file(
            &candidate.path,
            candidate.source,
            &candidate.mod_name,
            cancel,
        ) {
            Ok(mut info) => {
                info.active = candidate.active;
                for reference in &mut info.armor_keyword_refs {
                    reference.active = candidate.active;
                }
                infos.push(info);
            }
            Err(PluginReadError::Parse(PluginParseError::Cancelled)) if cancelled() => {
                // Scan was cancelled mid-parse — stop silently.
                return CollectedPlugins { infos, warnings };
            }
            Err(err) => warnings.push(format!(
                "Could not read {}: {}",
                candidate.path.display(),
                err
            )),
        }
    }
    CollectedPlugins { infos, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugins_txt_parses_enabled_with_bom_and_crlf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plugins.txt");
        std::fs::write(
            &path,
            b"\xEF\xBB\xBF*Fallout4.esm\r\n; comment\r\n*SomeMod.esp\r\nOtherMod.esp\r\n\r\n",
        )
        .unwrap();
        let enabled = parse_plugins_txt(&path).unwrap();
        assert_eq!(
            enabled,
            ["fallout4.esm", "somemod.esp"]
                .into_iter()
                .map(str::to_owned)
                .collect::<HashSet<_>>()
        );
    }

    #[test]
    fn missing_plugins_txt_is_unknown_not_empty() {
        assert_eq!(
            parse_plugins_txt(Path::new("/nonexistent/plugins.txt")),
            None
        );
    }

    #[test]
    fn modlist_priorities_use_line_indexes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("modlist.txt");
        std::fs::write(&path, b"# comment\n+Mod A\n-Mod B\n\njunkline\n+Mod C\n").unwrap();
        let list = parse_modlist(&path);
        assert_eq!(list.priorities.get("mod a"), Some(&1));
        assert_eq!(list.priorities.get("mod b"), Some(&2));
        assert_eq!(list.priorities.get("mod c"), Some(&5));
        assert!(list.enabled.contains("mod a"));
        assert!(list.enabled.contains("mod c"));
        assert!(!list.enabled.contains("mod b"));
    }

    #[test]
    fn resolve_mo2_paths_handles_instance_mods_and_custom() {
        let dir = tempfile::tempdir().unwrap();
        let instance = dir.path().join("Instance");
        std::fs::create_dir_all(instance.join("mods")).unwrap();
        std::fs::create_dir_all(instance.join("profiles")).unwrap();
        let (mods, profiles) = resolve_mo2_paths(&instance);
        assert_eq!(mods, instance.join("mods"));
        assert_eq!(profiles, instance.join("profiles"));

        let (mods, profiles) = resolve_mo2_paths(&instance.join("mods"));
        assert_eq!(mods, instance.join("mods"));
        assert_eq!(profiles, instance.join("profiles"));

        let custom = dir.path().join("MyMods");
        std::fs::create_dir_all(&custom).unwrap();
        let (mods, profiles) = resolve_mo2_paths(&custom);
        assert_eq!(mods, custom);
        assert_eq!(profiles, dir.path().join("profiles"));
    }

    #[test]
    fn resolve_game_data_finds_data_layouts() {
        let dir = tempfile::tempdir().unwrap();
        // A game root with a Data subfolder.
        let data = dir.path().join("GameData").join("Data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("Mod.esp"), b"").unwrap();
        assert_eq!(
            resolve_game_data(data.parent().unwrap()),
            Some(data.clone())
        );
        // A folder named Data itself.
        assert_eq!(resolve_game_data(&data), Some(data.clone()));
        // A flat folder with plugin files but no Data subfolder.
        let flat = dir.path().join("Flat");
        std::fs::create_dir_all(&flat).unwrap();
        std::fs::write(flat.join("Mod.esp"), b"").unwrap();
        assert_eq!(resolve_game_data(&flat), Some(flat.clone()));
        // A folder with neither.
        let empty = dir.path().join("Empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert_eq!(resolve_game_data(&empty), None);
    }

    #[test]
    fn discover_mo2_profiles_lists_sorted_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let profiles = dir.path().join("Instance").join("profiles");
        std::fs::create_dir_all(profiles.join("Zeta")).unwrap();
        std::fs::create_dir_all(profiles.join("alpha")).unwrap();
        std::fs::write(profiles.join("File.txt"), b"").unwrap();
        let found = discover_mo2_profiles(&dir.path().join("Instance"));
        assert_eq!(found, vec![profiles.join("alpha"), profiles.join("Zeta")]);
    }

    #[test]
    fn walk_plugins_skips_ignored_dirs_but_keeps_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("overwrite"); // root may be named "overwrite"
        std::fs::create_dir_all(root.join("cache")).unwrap();
        std::fs::create_dir_all(root.join("Sub")).unwrap();
        std::fs::write(root.join("A.esp"), b"").unwrap();
        std::fs::write(root.join("cache/B.esp"), b"").unwrap();
        std::fs::write(root.join("cache/C.ini"), b"").unwrap();
        std::fs::write(root.join("Sub/D.esm"), b"").unwrap();
        let mut found: Vec<String> = walk_plugins(&root)
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        // walkdir yields readdir order — not guaranteed to be sorted.
        found.sort();
        assert_eq!(found, ["A.esp", "D.esm"]);
    }
}
