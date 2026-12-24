// SPDX-License-Identifier: GPL-3.0-only

//! Export decision logic — pure ports of the Python GUI methods
//! `_validate_assignments` (lines 1526–1556) and `_prepare_export`
//! (lines 1642–1695). The Python code drove message boxes inline; here every
//! prompt is returned as data and the GUI renders it, so the whole decision
//! matrix is testable without a window.

use std::collections::{HashMap, HashSet};

use crate::audit::{find_existing_assignments, find_removal_readd_risks, AuditKind};
use crate::plugin::PluginInfo;
use crate::profiles::{ArmorItem, Profile};
use crate::robco::ExistingRobCoRule;

/// How to handle flagged targets when findings exist (Python's audit-dialog
/// export choices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditChoice {
    /// Drop every flagged target.
    Safe,
    /// Drop broad-flagged targets; remove known exact-existing profiles and
    /// add the new one.
    Replace,
    /// Keep everything; runtime precedence decides.
    All,
}

/// One ordered yes/no prompt the GUI must show before exporting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmation {
    /// Dialog title; `None` means the app name (Python used `APP_NAME`).
    pub title: Option<String>,
    pub message: String,
}

/// Outcome of the pre-export decision sequence.
#[derive(Debug, Clone)]
pub enum ExportPlan {
    /// A blocking warning; no export (nothing queued, or conflict handling
    /// left nothing).
    Blocked(String),
    /// The user cancelled the audit-choice dialog (findings existed but no
    /// choice was made).
    Cancelled,
    /// Export after showing `confirmations` in order — every answer must be
    /// "yes" to continue (Python aborted on the first "no").
    Ready {
        confirmations: Vec<Confirmation>,
        assignments: HashMap<String, (ArmorItem, Profile)>,
        removals: HashMap<String, Vec<Profile>>,
        removal_targets: HashMap<String, (ArmorItem, Vec<Profile>)>,
    },
}

/// First gate (Python `_validate_assignments`): nothing-queued check,
/// inactive target plugins, unverified keyword plugins. Returns the
/// confirmations to ask, or `Err(blocking message)`.
pub fn validate_assignments(
    assignments: &HashMap<String, (ArmorItem, Profile)>,
    removal_targets: &HashMap<String, (ArmorItem, Vec<Profile>)>,
    plugin_infos: &[PluginInfo],
) -> Result<Vec<Confirmation>, String> {
    if assignments.is_empty() && removal_targets.is_empty() {
        return Err("No profile assignments or removal actions are queued.".to_owned());
    }
    let mut confirmations = Vec::new();
    let mut inactive: HashSet<&String> = HashSet::new();
    for (armor, _) in assignments.values() {
        if armor.active == Some(false) {
            inactive.insert(&armor.plugin);
        }
    }
    for (armor, _) in removal_targets.values() {
        if armor.active == Some(false) {
            inactive.insert(&armor.plugin);
        }
    }
    if !inactive.is_empty() {
        let mut ordered: Vec<&String> = inactive.into_iter().collect();
        ordered.sort_by_key(|plugin| plugin.to_lowercase());
        confirmations.push(Confirmation {
            title: Some("Inactive plugin references".to_owned()),
            message: format!(
                "These target plugins are not enabled in the selected MO2 profile: {}\n\nRobCo will not find their records until those plugins are enabled. Export anyway?",
                truncate_preview(ordered.iter().map(|s| s.as_str()).collect(), 10)
            ),
        });
    }

    let keyword_status: HashMap<String, Option<bool>> = plugin_infos
        .iter()
        .map(|p| (p.name.to_lowercase(), p.active))
        .collect();
    let mut keyword_problems: HashSet<String> = HashSet::new();
    for (_, profile) in assignments.values() {
        let key = profile.plugin.to_lowercase();
        if key == "fallout4.esm" {
            continue; // Base game master is assumed present.
        }
        match keyword_status.get(key.as_str()) {
            None => {
                keyword_problems
                    .insert(format!("{} (not found in scanned folders)", profile.plugin));
            }
            Some(Some(false)) => {
                keyword_problems.insert(format!(
                    "{} (inactive in selected MO2 profile)",
                    profile.plugin
                ));
            }
            _ => {}
        }
    }
    if !keyword_problems.is_empty() {
        let mut ordered: Vec<&String> = keyword_problems.iter().collect();
        ordered.sort_by_key(|problem| problem.to_lowercase());
        confirmations.push(Confirmation {
            title: Some("Keyword plugin not verified".to_owned()),
            message: format!(
                "The selected profile keyword plugin(s) could not be verified as active: {}\n\nRobCo cannot add a keyword that is not loaded. Verify these plugin references before using the patch. Export anyway?",
                truncate_preview(ordered.iter().map(|s| s.as_str()).collect(), 8)
            ),
        });
    }
    Ok(confirmations)
}

/// Python preview format: `a, b, … and 2 more` past `limit` items.
fn truncate_preview(mut items: Vec<&str>, limit: usize) -> String {
    items.sort_by_key(|item| item.to_lowercase());
    if items.len() <= limit {
        return items.join(", ");
    }
    let shown: Vec<&str> = items.drain(..limit).collect();
    format!("{} and {} more", shown.join(", "), items.len())
}

/// Full pre-export sequence (Python `_prepare_export`): validation, audit
/// application per the user's choice, and the removal re-add risk check.
/// `choice` is `None` when no audit dialog was shown.
pub fn prepare_export(
    assignments: &HashMap<String, (ArmorItem, Profile)>,
    removal_targets: &HashMap<String, (ArmorItem, Vec<Profile>)>,
    plugin_infos: &[PluginInfo],
    profiles: &[Profile],
    robco_rules: &[ExistingRobCoRule],
    choice: Option<AuditChoice>,
) -> ExportPlan {
    let mut confirmations = match validate_assignments(assignments, removal_targets, plugin_infos) {
        Ok(confirmations) => confirmations,
        Err(blocking) => return ExportPlan::Blocked(blocking),
    };

    let mut filtered = assignments.clone();
    let mut removals: HashMap<String, Vec<Profile>> = HashMap::new();

    if !assignments.is_empty() {
        let findings = find_existing_assignments(assignments, plugin_infos, profiles, robco_rules);
        if !findings.is_empty() {
            let Some(choice) = choice else {
                return ExportPlan::Cancelled;
            };
            let flagged: HashSet<&String> = findings.iter().map(|f| &f.armor_key).collect();
            let broad_keys: HashSet<&String> = findings
                .iter()
                .filter(|f| f.kind == AuditKind::Broad)
                .map(|f| &f.armor_key)
                .collect();
            let mut exact_by_key: HashMap<&String, Vec<Profile>> = HashMap::new();
            for finding in &findings {
                if finding.kind == AuditKind::Exact {
                    if let Some(existing) = &finding.existing_profile {
                        exact_by_key
                            .entry(&finding.armor_key)
                            .or_default()
                            .push(existing.clone());
                    }
                }
            }
            match choice {
                AuditChoice::Safe => {
                    filtered.retain(|key, _| !flagged.contains(key));
                }
                AuditChoice::Replace => {
                    filtered.retain(|key, _| !broad_keys.contains(key));
                    removals = exact_by_key
                        .iter()
                        .filter(|(key, _)| filtered.contains_key(key.as_str()))
                        .map(|(key, existing)| ((*key).clone(), existing.clone()))
                        .collect();
                    if findings.iter().any(|f| {
                        f.kind == AuditKind::Exact && f.source_label.contains("RobCo INI:")
                    }) {
                        confirmations.push(Confirmation {
                            title: None,
                            message: "Some existing assignments come from other RobCo INIs. This patch will add keywordsToRemove for the known old profiles, but another INI that runs later could add them again. Disable the old patch for a guaranteed single profile. Continue?".to_owned(),
                        });
                    }
                }
                AuditChoice::All => {
                    confirmations.push(Confirmation {
                        title: None,
                        message: "This export retains existing assignments alongside your new keywords. If profiles differ, VoiceFX runtime precedence may be ambiguous. Export anyway?".to_owned(),
                    });
                }
            }
        }
    }

    // A remove-only action removes every known VoiceFX keyword. Another
    // existing RobCo INI may add one back depending on RobCo's INI processing
    // order.
    let removal_risks = find_removal_readd_risks(removal_targets, robco_rules, profiles);
    if !removal_risks.is_empty() {
        let mut preview_items: Vec<String> = removal_risks
            .iter()
            .map(|(armor, rule, detail)| format!("• {}: {} ({})", armor.name, rule.label(), detail))
            .collect();
        let overflow = preview_items.len().saturating_sub(12);
        preview_items.truncate(12);
        let mut preview = preview_items.join("\n");
        if overflow > 0 {
            preview.push_str(&format!("\n…and {overflow} more."));
        }
        confirmations.push(Confirmation {
            title: Some("Existing RobCo rules may re-add VoiceFX".to_owned()),
            message: format!(
                "The following active RobCo configurations also add VoiceFX profiles to selected armor. Your removal rule will remove known profiles, but a separately processed INI may add them again. For a guaranteed result, disable or edit the listed source patches.\n\n{preview}\n\nExport the removal rules anyway?"
            ),
        });
    }

    if filtered.is_empty() && removal_targets.is_empty() {
        return ExportPlan::Blocked(
            "Conflict handling left no actions to export. No file was created.".to_owned(),
        );
    }
    ExportPlan::Ready {
        confirmations,
        assignments: filtered,
        removals,
        removal_targets: removal_targets.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{PluginRecord, PluginSource};
    use crate::profiles::builtin_profiles;
    use std::path::PathBuf;

    fn armor(plugin: &str, form_id: &str, active: Option<bool>) -> ArmorItem {
        ArmorItem {
            plugin: plugin.to_owned(),
            form_id: form_id.to_owned(),
            name: format!("{plugin} item"),
            editor_id: "armo_X".to_owned(),
            source: PluginSource::Mo2,
            mod_name: String::new(),
            active,
            suggestion: None,
            record: PluginRecord {
                signature: "ARMO".to_owned(),
                raw_form_id: 0x0100_0000,
                local_form_id: form_id.to_owned(),
                editor_id: "armo_X".to_owned(),
                display_name: String::new(),
            },
        }
    }

    fn assignment_map(entries: Vec<(ArmorItem, Profile)>) -> HashMap<String, (ArmorItem, Profile)> {
        entries
            .into_iter()
            .map(|(armor, profile)| (armor.key(), (armor, profile)))
            .collect()
    }

    fn removal_map(
        entries: Vec<(ArmorItem, Vec<Profile>)>,
    ) -> HashMap<String, (ArmorItem, Vec<Profile>)> {
        entries
            .into_iter()
            .map(|(armor, profiles)| (armor.key(), (armor, profiles)))
            .collect()
    }

    fn plugin_info(name: &str, active: Option<bool>) -> PluginInfo {
        PluginInfo {
            name: name.to_owned(),
            source: PluginSource::Mo2,
            mod_name: String::new(),
            header_flags: 0,
            masters: Vec::new(),
            records: Vec::new(),
            armor_keyword_refs: Vec::new(),
            active,
        }
    }

    fn rule(armor_refs: Vec<&str>, profile_refs: Vec<&str>, line: usize) -> ExistingRobCoRule {
        let broad = armor_refs.is_empty();
        ExistingRobCoRule {
            path: PathBuf::from("existing.ini"),
            source: PluginSource::Mo2,
            mod_name: "Existing Patch".to_owned(),
            active: Some(true),
            line_number: line,
            armor_refs: armor_refs.into_iter().map(str::to_owned).collect(),
            profile_refs: profile_refs.into_iter().map(str::to_owned).collect(),
            broad,
            raw_line: String::new(),
        }
    }

    fn builtin(edid: &str) -> Profile {
        builtin_profiles()
            .into_iter()
            .find(|p| p.edid == edid)
            .unwrap()
    }

    #[test]
    fn nothing_queued_is_blocked() {
        let plan = prepare_export(&HashMap::new(), &HashMap::new(), &[], &[], &[], None);
        assert!(
            matches!(plan, ExportPlan::Blocked(ref msg) if msg.contains("No profile assignments"))
        );
    }

    #[test]
    fn inactive_target_plugins_prompt_with_truncation() {
        let entries: Vec<(ArmorItem, Profile)> = (0..11)
            .map(|i| {
                let plugin = format!("M{i:02}.esp");
                (
                    armor(&plugin, &format!("{i:06X}"), Some(false)),
                    builtin("VoiceFX_Helmet"),
                )
            })
            .collect();
        let assignments = assignment_map(entries);
        // The keyword plugin is scanned and active, so only the inactive
        // prompt fires.
        let scanned = vec![plugin_info("VoiceFXFramework.esp", Some(true))];
        let confirmations = validate_assignments(&assignments, &HashMap::new(), &scanned).unwrap();
        assert_eq!(confirmations.len(), 1);
        assert_eq!(
            confirmations[0].title.as_deref(),
            Some("Inactive plugin references")
        );
        assert!(confirmations[0].message.contains(" and 1 more"));
        assert!(confirmations[0].message.ends_with("Export anyway?"));
    }

    #[test]
    fn keyword_problems_detected_and_fallout4_exempt() {
        let mut custom = builtin_profiles();
        custom.push(Profile {
            name: "Custom".to_owned(),
            edid: "VoiceFX_Custom".to_owned(),
            plugin: "Missing.esp".to_owned(),
            form_id: "000001".to_owned(),
            category: "Custom".to_owned(),
            description: String::new(),
            discovered: true,
        });
        custom.push(Profile {
            name: "Ghosted".to_owned(),
            edid: "VoiceFX_Ghosted".to_owned(),
            plugin: "Ghost.esp".to_owned(),
            form_id: "000002".to_owned(),
            category: "Custom".to_owned(),
            description: String::new(),
            discovered: true,
        });
        let missing = custom
            .iter()
            .find(|p| p.edid == "VoiceFX_Custom")
            .unwrap()
            .clone();
        let ghost = custom
            .iter()
            .find(|p| p.edid == "VoiceFX_Ghosted")
            .unwrap()
            .clone();
        let assignments = assignment_map(vec![
            (armor("P.esl", "000001", Some(true)), missing),
            (armor("P.esl", "000002", Some(true)), ghost),
            (
                armor("P.esl", "000003", Some(true)),
                builtin("ma_T45_Helmet"),
            ), // Fallout4.esm — exempt
        ]);
        let scanned = vec![
            plugin_info("P.esl", Some(true)),
            plugin_info("Ghost.esp", Some(false)),
        ];
        let confirmations = validate_assignments(&assignments, &HashMap::new(), &scanned).unwrap();
        assert_eq!(confirmations.len(), 1);
        assert_eq!(
            confirmations[0].title.as_deref(),
            Some("Keyword plugin not verified")
        );
        assert!(confirmations[0]
            .message
            .contains("Missing.esp (not found in scanned folders)"));
        assert!(confirmations[0]
            .message
            .contains("Ghost.esp (inactive in selected MO2 profile)"));
        assert!(!confirmations[0].message.contains("Fallout4.esm"));
        assert!(confirmations[0].message.ends_with("Export anyway?"));
    }

    fn two_assignment_setup() -> (
        HashMap<String, (ArmorItem, Profile)>,
        Vec<ExistingRobCoRule>,
    ) {
        // One exact rule targeting P.esl only; Q.esl stays unflagged.
        let assignments = assignment_map(vec![
            (
                armor("P.esl", "00080B", Some(true)),
                builtin("VoiceFX_Helmet"),
            ),
            (
                armor("Q.esl", "000001", Some(true)),
                builtin("VoiceFX_Helmet_Metal"),
            ),
        ]);
        let rules = vec![rule(
            vec!["P.esl|00080B"],
            vec!["VoiceFXFramework.esp|00100B"],
            1,
        )];
        (assignments, rules)
    }

    /// Broad findings attach to *every* proposed target (Python keyed them
    /// under "*"), so Safe drops everything when a broad rule exists.
    #[test]
    fn safe_with_broad_rule_blocks_when_nothing_survives() {
        let (assignments, mut rules) = two_assignment_setup();
        rules.push(rule(vec![], vec!["VoiceFXFramework.esp|00100B"], 2));
        let plan = prepare_export(
            &assignments,
            &HashMap::new(),
            &[],
            &builtin_profiles(),
            &rules,
            Some(AuditChoice::Safe),
        );
        assert!(
            matches!(plan, ExportPlan::Blocked(ref msg) if msg.contains("Conflict handling left no actions"))
        );
    }

    #[test]
    fn safe_drops_the_flagged_target_only() {
        let (assignments, rules) = two_assignment_setup();
        let plan = prepare_export(
            &assignments,
            &HashMap::new(),
            &[],
            &builtin_profiles(),
            &rules,
            Some(AuditChoice::Safe),
        );
        let ExportPlan::Ready {
            assignments: filtered,
            ..
        } = plan
        else {
            panic!("expected ready, got {plan:?}");
        };
        assert!(!filtered.contains_key("p.esl|00080b"));
        assert!(filtered.contains_key("q.esl|000001"));
    }

    #[test]
    fn replace_drops_broad_and_collects_removals() {
        let (assignments, rules) = two_assignment_setup();
        let plan = prepare_export(
            &assignments,
            &HashMap::new(),
            &[],
            &builtin_profiles(),
            &rules,
            Some(AuditChoice::Replace),
        );
        let ExportPlan::Ready {
            confirmations,
            assignments: filtered,
            removals,
            removal_targets,
        } = plan
        else {
            panic!("expected ready, got {plan:?}");
        };
        assert_eq!(filtered.len(), 2);
        // Removal keys use the assignment-key format (lowercase plugin,
        // uppercase hex) exactly like Python.
        assert_eq!(removals.get("p.esl|00080B").map(Vec::len), Some(1));
        assert_eq!(removals["p.esl|00080B"][0].edid, "VoiceFX_Helmet_Metal");
        assert!(removal_targets.is_empty());
        assert!(confirmations.iter().any(|c| c
            .message
            .contains("Some existing assignments come from other RobCo INIs")));
    }

    #[test]
    fn all_keeps_everything_and_confirms() {
        let (assignments, rules) = two_assignment_setup();
        let plan = prepare_export(
            &assignments,
            &HashMap::new(),
            &[],
            &builtin_profiles(),
            &rules,
            Some(AuditChoice::All),
        );
        let ExportPlan::Ready {
            confirmations,
            assignments: filtered,
            removals,
            ..
        } = plan
        else {
            panic!("expected ready, got {plan:?}");
        };
        assert_eq!(filtered.len(), 2);
        assert!(removals.is_empty());
        assert!(confirmations.iter().any(|c| c
            .message
            .contains("This export retains existing assignments")));
    }

    #[test]
    fn missing_choice_with_findings_is_cancelled() {
        let (assignments, rules) = two_assignment_setup();
        let plan = prepare_export(
            &assignments,
            &HashMap::new(),
            &[],
            &builtin_profiles(),
            &rules,
            None,
        );
        assert!(matches!(plan, ExportPlan::Cancelled));
    }

    #[test]
    fn readd_risks_prompt_with_bullet_preview_and_truncation() {
        let armor = armor("P.esl", "00080B", Some(true));
        let metal = builtin("VoiceFX_Helmet_Metal");
        let removal_targets = removal_map(vec![(armor, vec![metal])]);
        let rules: Vec<ExistingRobCoRule> = (0..13)
            .map(|i| {
                rule(
                    vec!["P.esl|00080B"],
                    vec!["VoiceFXFramework.esp|00100B"],
                    i + 1,
                )
            })
            .collect();
        let plan = prepare_export(
            &HashMap::new(),
            &removal_targets,
            &[],
            &builtin_profiles(),
            &rules,
            None,
        );
        let ExportPlan::Ready { confirmations, .. } = plan else {
            panic!("expected ready, got {plan:?}");
        };
        let readd = confirmations
            .iter()
            .find(|c| c.title.as_deref() == Some("Existing RobCo rules may re-add VoiceFX"))
            .expect("re-add prompt");
        assert_eq!(readd.message.matches('•').count(), 12);
        assert!(readd.message.contains("…and 1 more."));
        assert!(readd.message.ends_with("Export the removal rules anyway?"));
    }

    #[test]
    fn no_findings_exports_directly() {
        let assignments = assignment_map(vec![(
            armor("P.esl", "00080B", Some(true)),
            builtin("VoiceFX_Helmet"),
        )]);
        let scanned = vec![plugin_info("VoiceFXFramework.esp", Some(true))];
        let plan = prepare_export(
            &assignments,
            &HashMap::new(),
            &scanned,
            &builtin_profiles(),
            &[],
            Some(AuditChoice::Safe),
        );
        let ExportPlan::Ready {
            confirmations,
            assignments: filtered,
            ..
        } = plan
        else {
            panic!("expected ready, got {plan:?}");
        };
        assert!(confirmations.is_empty());
        assert_eq!(filtered.len(), 1);
    }
}
