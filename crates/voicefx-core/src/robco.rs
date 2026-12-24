// SPDX-License-Identifier: GPL-3.0-only

//! RobCo Patcher armor INI discovery, rule parsing, and effective-layer
//! selection — Python lines 520–575 and 578–664.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use regex::Regex;

use crate::mo2::{parse_modlist, resolve_game_data, resolve_mo2_paths, ModList};
use crate::plugin::PluginSource;
use crate::text::decode_utf8_bom_lossy;

/// True when `path` sits under `F4SE/Plugins/RobCo_Patcher/armor` (at any
/// depth, case-insensitive) and is an `.ini` file (Python
/// `_is_robco_armor_ini`, lines 520–525).
pub fn is_robco_armor_ini(path: &Path) -> bool {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    if parts.len() < 4 {
        return false;
    }
    for i in 0..=parts.len() - 4 {
        if parts[i..i + 4] == ["f4se", "plugins", "robco_patcher", "armor"] {
            return path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ini"));
        }
    }
    false
}

/// Normalize a `plugin|FormID` reference: strip whitespace and a `0X`/`0x`
/// prefix (Python strips one prefix itself and `int(..., 16)` tolerates a
/// second), zero-pad to six hex digits. Invalid → empty string (Python
/// `_normalize_form_ref`, lines 528–536).
pub fn normalize_form_ref(value: &str) -> String {
    let value = value.trim();
    let Some((plugin, form_id)) = value.split_once('|') else {
        return String::new();
    };
    let form = form_id.trim().to_uppercase();
    let form = form.strip_prefix("0X").unwrap_or(&form);
    let form = form.strip_prefix("0X").unwrap_or(form);
    match u32::from_str_radix(form, 16) {
        Ok(id) => format!("{}|{:06X}", plugin.trim(), id),
        Err(_) => String::new(),
    }
}

/// Comma-separated reference list → normalized refs, invalid parts dropped
/// (Python `_ini_form_list`).
pub fn ini_form_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(normalize_form_ref)
        .filter(|normalized| !normalized.is_empty())
        .collect()
}

/// One armor rule read from a RobCo INI (Python `ExistingRobCoRule`,
/// lines 153–168).
#[derive(Debug, Clone)]
pub struct ExistingRobCoRule {
    pub path: PathBuf,
    pub source: PluginSource,
    pub mod_name: String,
    pub active: Option<bool>,
    pub line_number: usize,
    pub armor_refs: Vec<String>,
    pub profile_refs: Vec<String>,
    /// Rule adds VoiceFX keywords without naming armor FormIDs — its targets
    /// cannot be proven, so it is treated as a potential conflict.
    pub broad: bool,
    pub raw_line: String,
}

impl ExistingRobCoRule {
    /// `mod/file.ini:line` display label (Python `label`).
    pub fn label(&self) -> String {
        let prefix = if self.mod_name.is_empty() {
            String::new()
        } else {
            format!("{}/", self.mod_name)
        };
        format!(
            "{}{}:{}",
            prefix,
            self.path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            self.line_number
        )
    }
}

static KEYWORDS_TO_ADD: std::sync::LazyLock<Regex> =
    std::sync::LazyLock::new(|| Regex::new(r"(?i)\bkeywordsToAdd\s*=\s*([^:]+)").unwrap());
static FILTER_BY_ARMORS: std::sync::LazyLock<Regex> =
    std::sync::LazyLock::new(|| Regex::new(r"(?i)\bfilterByArmors\s*=\s*([^:]+)").unwrap());

/// Read RobCo armor rules from one INI (Python `parse_robco_armor_ini`,
/// lines 548–575). Comment prefixes `;`, `#`, `//`; `keywordsToAdd` is
/// required, `filterByArmors` optional; a rule without explicit armor refs
/// is a broad rule.
pub fn parse_robco_armor_ini(
    path: &Path,
    source: PluginSource,
    mod_name: &str,
    active: Option<bool>,
) -> Vec<ExistingRobCoRule> {
    let mut rules = Vec::new();
    let Ok(bytes) = std::fs::read(path) else {
        return rules;
    };
    for (index, raw) in decode_utf8_bom_lossy(&bytes).lines().enumerate() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with(';')
            || line.starts_with('#')
            || line.starts_with("//")
        {
            continue;
        }
        let Some(add_match) = KEYWORDS_TO_ADD.captures(line) else {
            continue;
        };
        let profile_refs = ini_form_list(&add_match[1]);
        if profile_refs.is_empty() {
            continue;
        }
        let armor_refs = FILTER_BY_ARMORS
            .captures(line)
            .map(|m| ini_form_list(&m[1]))
            .unwrap_or_default();
        let broad = armor_refs.is_empty();
        rules.push(ExistingRobCoRule {
            path: path.to_owned(),
            source,
            mod_name: mod_name.to_owned(),
            active,
            line_number: index + 1,
            armor_refs,
            profile_refs,
            broad,
            raw_line: line.to_owned(),
        });
    }
    rules
}

/// One INI file found in a scan layer, before winner selection.
struct DiscoveredIni {
    path: PathBuf,
    source: PluginSource,
    mod_name: String,
    active: Option<bool>,
    relative: String,
}

/// Scan the effective RobCo INI layer using MO2 priority where available
/// (Python `collect_robco_armor_configs`, lines 578–664). Winner precedence
/// matches the plugin layer: Overwrite → highest-priority enabled mod →
/// physical Data; additional-folder INIs are always appended.
pub fn collect_robco_armor_configs(
    mo2_instance: Option<&Path>,
    profile_dir: Option<&Path>,
    game_path: Option<&Path>,
    extra_folder: Option<&Path>,
) -> (Vec<ExistingRobCoRule>, Vec<String>) {
    let mut discovered: Vec<DiscoveredIni> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let modlist_path = profile_dir.map(|dir| dir.join("modlist.txt"));
    let modlist_available = modlist_path.as_deref().is_some_and(Path::is_file);
    let modlist: ModList = modlist_path
        .as_deref()
        .filter(|_| modlist_available)
        .map(parse_modlist)
        .unwrap_or_default();

    if let Some(instance) = mo2_instance {
        let (mods_root, _profiles) = resolve_mo2_paths(instance);
        if mods_root.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&mods_root) {
                for mod_dir in entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
                    let active = if modlist_available {
                        Some(modlist.enabled.contains(&mod_name_lower(&mod_dir)))
                    } else {
                        None
                    };
                    let mod_name = mod_dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    collect_inis_under(&mod_dir, &mut |ini, relative| {
                        discovered.push(DiscoveredIni {
                            path: ini,
                            source: PluginSource::Mo2,
                            mod_name: mod_name.clone(),
                            active,
                            relative,
                        });
                    });
                }
            }
            let overwrite = mods_root.parent().map(|parent| parent.join("overwrite"));
            if overwrite.as_deref().is_some_and(Path::is_dir) {
                collect_inis_under(overwrite.as_deref().unwrap(), &mut |ini, relative| {
                    discovered.push(DiscoveredIni {
                        path: ini,
                        source: PluginSource::Mo2Overwrite,
                        mod_name: "Overwrite".to_owned(),
                        active: Some(true),
                        relative,
                    });
                });
            }
        }
    }

    let game_data = game_path.and_then(resolve_game_data);
    if let Some(game_data) = &game_data {
        collect_inis_under(game_data, &mut |ini, relative| {
            discovered.push(DiscoveredIni {
                path: ini,
                source: PluginSource::Fallout4Data,
                mod_name: String::new(),
                active: Some(true),
                relative,
            });
        });
    }

    if let Some(extra) = extra_folder {
        if extra.is_dir() {
            collect_inis_under(extra, &mut |ini, relative| {
                discovered.push(DiscoveredIni {
                    path: ini,
                    source: PluginSource::AdditionalFolder,
                    mod_name: String::new(),
                    active: None,
                    relative,
                });
            });
        }
    }

    // Pick one effective VFS provider per relative INI path. Disabled mods
    // do not shadow Data.
    let mut grouped: HashMap<String, Vec<&DiscoveredIni>> = HashMap::new();
    let mut extras: Vec<&DiscoveredIni> = Vec::new();
    for ini in &discovered {
        if ini.source == PluginSource::AdditionalFolder {
            extras.push(ini);
        } else {
            grouped.entry(ini.relative.clone()).or_default().push(ini);
        }
    }

    let path_key = |ini: &DiscoveredIni| ini.path.to_string_lossy().to_lowercase();
    let mut selected: Vec<&DiscoveredIni> = Vec::new();
    for (relative, group) in &grouped {
        let overwrite_items: Vec<&&DiscoveredIni> = group
            .iter()
            .filter(|ini| ini.source == PluginSource::Mo2Overwrite)
            .collect();
        let mo2_items: Vec<&&DiscoveredIni> = group
            .iter()
            .filter(|ini| ini.source == PluginSource::Mo2)
            .collect();
        let data_items: Vec<&&DiscoveredIni> = group
            .iter()
            .filter(|ini| ini.source == PluginSource::Fallout4Data)
            .collect();

        let winner = if !overwrite_items.is_empty() {
            overwrite_items
                .iter()
                .min_by_key(|ini| path_key(ini))
                .copied()
        } else {
            let mounted: Vec<&&DiscoveredIni> = if modlist_available {
                mo2_items
                    .iter()
                    .filter(|ini| ini.active == Some(true))
                    .copied()
                    .collect()
            } else {
                mo2_items.clone()
            };
            if !mounted.is_empty() {
                // Python max() keeps the first of equal keys; reverse to match.
                mounted
                    .iter()
                    .rev()
                    .max_by_key(|ini| {
                        (
                            modlist
                                .priorities
                                .get(&ini.mod_name.to_lowercase())
                                .copied()
                                .unwrap_or(-1),
                            path_key(ini),
                        )
                    })
                    .copied()
            } else if !data_items.is_empty() {
                data_items.iter().min_by_key(|ini| path_key(ini)).copied()
            } else if !modlist_available && !mo2_items.is_empty() {
                mo2_items
                    .iter()
                    .rev()
                    .max_by_key(|ini| {
                        (
                            modlist
                                .priorities
                                .get(&ini.mod_name.to_lowercase())
                                .copied()
                                .unwrap_or(-1),
                            path_key(ini),
                        )
                    })
                    .copied()
            } else {
                None
            }
        };

        if let Some(winner) = winner {
            selected.push(winner);
            if group.len() > 1 && !mo2_items.is_empty() && !modlist_available {
                warnings.push(format!(
                    "MO2 priority could not be verified for duplicate RobCo INI '{relative}' because the selected profile has no modlist.txt."
                ));
            }
        }
    }
    selected.extend(extras);

    let mut rules = Vec::new();
    for ini in &selected {
        rules.extend(parse_robco_armor_ini(
            &ini.path,
            ini.source,
            &ini.mod_name,
            ini.active,
        ));
    }
    (rules, warnings)
}

fn mod_name_lower(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Walk `root` recursively for `.ini` files that pass
/// [`is_robco_armor_ini`], invoking `emit` with the path and its
/// root-relative, casefolded path key.
fn collect_inis_under(root: &Path, emit: &mut dyn FnMut(PathBuf, String)) {
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path();
        if !is_robco_armor_ini(path) {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map(|rel| rel.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        emit(path.to_owned(), relative);
    }
}
