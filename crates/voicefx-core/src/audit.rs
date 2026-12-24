// SPDX-License-Identifier: GPL-3.0-only

//! Existing VoiceFX assignment audit and removal re-add risk checks —
//! Python lines 667–675, 863–949.

use std::collections::HashMap;

use crate::plugin::PluginInfo;
use crate::profiles::{ArmorItem, Profile};
use crate::robco::ExistingRobCoRule;

/// Whether a finding is a proven exact conflict or a potential broad-rule
/// overlap (Python stored the strings "exact"/"broad").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditKind {
    Exact,
    Broad,
}

impl AuditKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AuditKind::Exact => "exact",
            AuditKind::Broad => "broad",
        }
    }
}

/// One conflict-audit result (Python `AuditFinding`, lines 667–675).
#[derive(Debug, Clone)]
pub struct AuditFinding {
    pub armor_key: String,
    pub armor_name: String,
    pub proposed_profile: Profile,
    /// None only when the existing profile could not be resolved to a known
    /// profile — the GUI prints "Unknown" (kept for parity).
    pub existing_profile: Option<Profile>,
    pub source_label: String,
    pub kind: AuditKind,
    pub same_profile: bool,
}

/// Compare proposed targets with VoiceFX keywords already added by active
/// plugins and RobCo INIs (Python `find_existing_assignments`, lines
/// 863–923).
///
/// Exact findings come from loaded plugin keyword arrays and explicit
/// `filterByArmors` rules; broad findings come from RobCo rules that add
/// VoiceFX keywords without naming armor FormIDs, attached to every proposed
/// target (Python keyed those under `"*"`).
pub fn find_existing_assignments(
    assignments: &HashMap<String, (ArmorItem, Profile)>,
    plugin_infos: &[PluginInfo],
    profiles: &[Profile],
    robco_rules: &[ExistingRobCoRule],
) -> Vec<AuditFinding> {
    let profile_by_ref: HashMap<String, &Profile> = profiles
        .iter()
        .map(|p| (p.key().to_lowercase(), p))
        .collect();
    let mut exact: HashMap<String, Vec<(Profile, String)>> = HashMap::new();
    let mut broad: Vec<(Profile, String)> = Vec::new();

    for plugin in plugin_infos {
        if plugin.active == Some(false) {
            continue;
        }
        for existing in &plugin.armor_keyword_refs {
            if existing.active == Some(false) {
                continue;
            }
            // keyword_ref is already resolved at parse time, so no INI-style
            // normalization is needed here (unlike Python) — but the full
            // key, hex digits included, is casefolded for lookup.
            let Some(profile) = profile_by_ref
                .get(&existing.keyword_ref.key().to_lowercase())
                .copied()
            else {
                continue;
            };
            let label = format!(
                "Plugin record: {} ({}{}",
                existing.patch_plugin,
                existing.source.label(),
                if existing.mod_name.is_empty() {
                    String::new()
                } else {
                    format!(" / {}", existing.mod_name)
                }
            ) + ")";
            exact
                .entry(existing.armor.key().to_lowercase())
                .or_default()
                .push((profile.clone(), label));
        }
    }

    for rule in robco_rules {
        if rule.active == Some(false) {
            continue;
        }
        let matched_profiles: Vec<&Profile> = rule
            .profile_refs
            .iter()
            .filter_map(|reference| profile_by_ref.get(&reference.to_lowercase()).copied())
            .collect();
        if matched_profiles.is_empty() {
            continue;
        }
        if !rule.armor_refs.is_empty() {
            for armor_ref in &rule.armor_refs {
                let normalized = crate::robco::normalize_form_ref(armor_ref);
                if normalized.is_empty() {
                    continue;
                }
                for profile in &matched_profiles {
                    exact
                        .entry(normalized.to_lowercase())
                        .or_default()
                        .push(((*profile).clone(), format!("RobCo INI: {}", rule.label())));
                }
            }
        } else {
            for profile in &matched_profiles {
                broad.push((
                    (*profile).clone(),
                    format!("Potential broad RobCo INI rule: {}", rule.label()),
                ));
            }
        }
    }

    let mut findings = Vec::new();
    // Both map sides are fully lowercased (hex digits included). Python
    // casefolded the RobCo-side keys but looked up with the assignment key's
    // uppercase hex, so RobCo-INI exact conflicts were silently missed for
    // any FormID containing A–F — fixed here, regression-tested in
    // export.rs.
    for (key, (armor, proposed)) in assignments {
        if let Some(list) = exact.get(&key.to_lowercase()) {
            for (existing_profile, source_label) in list {
                findings.push(AuditFinding {
                    armor_key: key.clone(),
                    armor_name: format!("{} ({}|{})", armor.name, armor.plugin, armor.form_id),
                    proposed_profile: proposed.clone(),
                    existing_profile: Some(existing_profile.clone()),
                    source_label: source_label.clone(),
                    kind: AuditKind::Exact,
                    same_profile: existing_profile.key() == proposed.key(),
                });
            }
        }
        for (existing_profile, source_label) in &broad {
            findings.push(AuditFinding {
                armor_key: key.clone(),
                armor_name: format!("{} ({}|{})", armor.name, armor.plugin, armor.form_id),
                proposed_profile: proposed.clone(),
                existing_profile: Some(existing_profile.clone()),
                source_label: source_label.clone(),
                kind: AuditKind::Broad,
                same_profile: existing_profile.key() == proposed.key(),
            });
        }
    }
    findings
}

/// Find existing RobCo INIs that may add a profile back after a remove-only
/// rule (Python `find_removal_readd_risks`, lines 926–949). Returns
/// (armor, conflicting rule, profile summary) triples.
pub fn find_removal_readd_risks(
    removal_targets: &HashMap<String, (ArmorItem, Vec<Profile>)>,
    robco_rules: &[ExistingRobCoRule],
    profiles: &[Profile],
) -> Vec<(ArmorItem, ExistingRobCoRule, String)> {
    let profile_keys: HashMap<String, &Profile> = profiles
        .iter()
        .map(|p| (p.key().to_lowercase(), p))
        .collect();
    let mut risks = Vec::new();
    for (armor, _removing) in removal_targets.values() {
        for rule in robco_rules {
            if rule.active == Some(false) {
                continue;
            }
            let active_profiles: Vec<&Profile> = rule
                .profile_refs
                .iter()
                .filter_map(|reference| profile_keys.get(&reference.to_lowercase()).copied())
                .collect();
            if active_profiles.is_empty() {
                continue;
            }
            let names: Vec<String> = {
                let mut names: Vec<String> =
                    active_profiles.iter().map(|p| p.name.clone()).collect();
                names.sort();
                names.dedup();
                names
            };
            let summary = names.join(", ");
            let exact_match = rule.armor_refs.iter().any(|reference| {
                crate::robco::normalize_form_ref(reference).to_lowercase()
                    == armor.key().to_lowercase()
            });
            if exact_match {
                risks.push((armor.clone(), rule.clone(), summary));
            } else if rule.broad {
                risks.push((
                    armor.clone(),
                    rule.clone(),
                    format!("broad rule: {summary}"),
                ));
            }
        }
    }
    risks
}
