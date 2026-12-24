// SPDX-License-Identifier: GPL-3.0-only

//! VoiceFX Patcher Studio GUI — egui/eframe port of the Tkinter app
//! (`VoiceFXStudio`, Python lines 952–1786), with working scan cancellation
//! (the Python `_cancel_scan` flag was dead code).

mod settings;
mod state;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use std::time::Duration;

use eframe::egui;
use voicefx_core::audit::find_existing_assignments;
use voicefx_core::constants::{app_version, robco_armor_relative, APP_NAME};
use voicefx_core::mo2::{collect_plugin_candidates, discover_mo2_profiles, resolve_mo2_paths};
use voicefx_core::plugin::PluginInfo;
use voicefx_core::profiles::{builtin_profiles, load_profiles, ArmorItem, Profile};
use voicefx_core::robco::{collect_robco_armor_configs, ExistingRobCoRule};

use crate::state::{derive_rows, rebind_state, rebuild_armor_items, row_visible, visible_profiles};

enum ScanMessage {
    Progress(String),
    Done {
        infos: Vec<PluginInfo>,
        warnings: Vec<String>,
        robco_rules: Vec<ExistingRobCoRule>,
    },
}

struct App {
    // Scan sources
    mo2_instance: String,
    game_path: String,
    extra_path: String,
    profile: String,
    mo2_profile_names: Vec<String>,
    active_only: bool,

    // Data
    plugin_infos: Vec<PluginInfo>,
    armor_items: Vec<ArmorItem>,
    profiles: Vec<Profile>,
    assignments: HashMap<String, (ArmorItem, Profile)>,
    removal_targets: HashMap<String, (ArmorItem, Vec<Profile>)>,
    robco_rules: Vec<ExistingRobCoRule>,
    warnings: Vec<String>,
    audit_findings: Vec<voicefx_core::audit::AuditFinding>,

    // UI state
    search: String,
    helmet_only: bool,
    profile_search: String,
    profile_category: String,
    selected_armor: HashSet<String>,
    selected_profile: Option<usize>,
    status: String,
    counts: String,
    scan_running: bool,
    cancel: Arc<AtomicBool>,
    receiver: Option<mpsc::Receiver<ScanMessage>>,
    worker: Option<JoinHandle<()>>,
    show_help: bool,
    show_warnings: bool,
    show_audit: bool,
    confirm_clear: bool,
    show_custom: bool,
    custom_name: String,
    custom_plugin: String,
    custom_form: String,
    custom_category: String,
    custom_edid: String,
    custom_error: String,

    // Export flow (CP-07): validation/audit choices → confirmations → write.
    pending_export: Option<PendingExport>,
    audit_export_mode: bool,
    pending_export_kind: Option<ExportKind>,
    export_blocked_msg: Option<String>,
    export_info_msg: Option<String>,
    mo2_name_dialog: bool,
    mo2_mod_name_input: String,
    mo2_target_root: Option<PathBuf>,
    mo2_overwrite_confirm: Option<PathBuf>,
    mo2_open_confirm: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportKind {
    Ini,
    Mo2Mod,
}

/// An export held open across confirmation dialogs until every prompt is
/// answered "yes" (Python asked them inline as message boxes).
#[derive(Debug, Clone)]
struct PendingExport {
    kind: ExportKind,
    confirmations: Vec<voicefx_core::export::Confirmation>,
    assignments: HashMap<String, (ArmorItem, Profile)>,
    removals: HashMap<String, Vec<Profile>>,
    removal_targets: HashMap<String, (ArmorItem, Vec<Profile>)>,
}

impl App {
    fn new() -> Self {
        let mut app = Self {
            mo2_instance: String::new(),
            game_path: String::new(),
            extra_path: String::new(),
            profile: String::new(),
            mo2_profile_names: Vec::new(),
            active_only: false,
            plugin_infos: Vec::new(),
            armor_items: Vec::new(),
            profiles: builtin_profiles(),
            assignments: HashMap::new(),
            removal_targets: HashMap::new(),
            robco_rules: Vec::new(),
            warnings: Vec::new(),
            audit_findings: Vec::new(),
            search: String::new(),
            helmet_only: true,
            profile_search: String::new(),
            profile_category: "All categories".to_owned(),
            selected_armor: HashSet::new(),
            selected_profile: None,
            status: "Choose an MO2 instance and/or Fallout 4 folder, then scan.".to_owned(),
            counts: "No plugins scanned".to_owned(),
            scan_running: false,
            cancel: Arc::new(AtomicBool::new(false)),
            receiver: None,
            worker: None,
            show_help: false,
            show_warnings: false,
            show_audit: false,
            confirm_clear: false,
            show_custom: false,
            custom_name: String::new(),
            custom_plugin: String::new(),
            custom_form: String::new(),
            custom_category: "Custom VoiceFX".to_owned(),
            custom_edid: "CustomKeyword".to_owned(),
            custom_error: String::new(),
            pending_export: None,
            audit_export_mode: false,
            pending_export_kind: None,
            export_blocked_msg: None,
            export_info_msg: None,
            mo2_name_dialog: false,
            mo2_mod_name_input: String::new(),
            mo2_target_root: None,
            mo2_overwrite_confirm: None,
            mo2_open_confirm: None,
        };
        app.restore_settings();
        app
    }

    fn refresh_mo2_profiles(&mut self) {
        let text = self.mo2_instance.trim().to_owned();
        self.mo2_profile_names = if text.is_empty() {
            Vec::new()
        } else {
            discover_mo2_profiles(Path::new(&text))
                .iter()
                .map(|p| {
                    p.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                })
                .collect()
        };
        if !self.mo2_profile_names.contains(&self.profile) {
            self.profile = self.mo2_profile_names.first().cloned().unwrap_or_default();
        }
        if self.mo2_profile_names.is_empty() && !text.is_empty() {
            self.status = "No MO2 profiles/ folder found. You can still scan the selected folders."
                .to_owned();
        }
    }

    fn selected_profile_dir(&self) -> Option<PathBuf> {
        let instance = self.mo2_instance.trim();
        let profile = self.profile.trim();
        if instance.is_empty() || profile.is_empty() {
            return None;
        }
        let (_mods, profiles) = resolve_mo2_paths(Path::new(instance));
        let candidate = profiles.join(profile);
        candidate.is_dir().then_some(candidate)
    }

    fn save_settings(&mut self) {
        // Python swallowed OSError in _save_settings; so do we.
        let _ = settings::save(&settings::Settings {
            mo2_instance: self.mo2_instance.clone(),
            game_path: self.game_path.clone(),
            extra_path: self.extra_path.clone(),
            profile: self.profile.clone(),
            active_only: self.active_only,
        });
    }

    fn restore_settings(&mut self) {
        let settings = settings::load();
        self.mo2_instance = settings.mo2_instance;
        self.game_path = settings.game_path;
        self.extra_path = settings.extra_path;
        self.profile = settings.profile;
        self.active_only = settings.active_only;
        self.refresh_mo2_profiles();
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        if self.scan_running {
            // Real cancellation — the Python `_cancel_scan` flag was never read.
            self.cancel.store(true, Ordering::Relaxed);
            self.status = "Cancelling current scan…".to_owned();
            return;
        }
        if self.mo2_instance.trim().is_empty()
            && self.game_path.trim().is_empty()
            && self.extra_path.trim().is_empty()
        {
            self.status = "Choose at least one scan source first.".to_owned();
            return;
        }
        self.cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        self.scan_running = true;
        self.save_settings();
        self.status = "Scanning plugin folders…".to_owned();
        self.counts = "Working…".to_owned();

        let mo2 = non_empty_path(&self.mo2_instance);
        let profile_dir = self.selected_profile_dir();
        let game = non_empty_path(&self.game_path);
        let extra = non_empty_path(&self.extra_path);
        let active_only = self.active_only;
        let cancel = self.cancel.clone();

        self.worker = Some(std::thread::spawn(move || {
            let progress = |message: &str| {
                if !cancel.load(Ordering::Relaxed) {
                    let _ = sender.send(ScanMessage::Progress(message.to_owned()));
                }
            };
            let collected = collect_plugin_candidates(
                mo2.as_deref(),
                profile_dir.as_deref(),
                game.as_deref(),
                extra.as_deref(),
                active_only,
                Some(&progress),
                Some(&cancel),
            );
            let (infos, mut warnings) = (collected.infos, collected.warnings);
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let (robco_rules, robco_warnings) = collect_robco_armor_configs(
                mo2.as_deref(),
                profile_dir.as_deref(),
                game.as_deref(),
                extra.as_deref(),
            );
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            warnings.extend(robco_warnings);
            let _ = sender.send(ScanMessage::Done {
                infos,
                warnings,
                robco_rules,
            });
        }));
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn poll_scan(&mut self, ctx: &egui::Context) {
        let Some(receiver) = &self.receiver else {
            return;
        };
        let mut done = None;
        loop {
            match receiver.try_recv() {
                Ok(ScanMessage::Progress(message)) => self.status = message,
                Ok(ScanMessage::Done {
                    infos,
                    warnings,
                    robco_rules,
                }) => {
                    done = Some((infos, warnings, robco_rules));
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.receiver = None;
                    break;
                }
            }
        }
        if let Some((infos, warnings, robco_rules)) = done {
            self.apply_scan_result(infos, warnings, robco_rules);
        }
        if self.scan_running {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Python `_finish_scan` (lines 1259–1298): rebuild items and profiles,
    /// rebind surviving actions, attach suggestions, update status.
    fn apply_scan_result(
        &mut self,
        infos: Vec<PluginInfo>,
        warnings: Vec<String>,
        robco_rules: Vec<ExistingRobCoRule>,
    ) {
        let previous_assignments: HashMap<String, String> = self
            .assignments
            .iter()
            .map(|(key, (_, profile))| (key.clone(), profile.key()))
            .collect();
        let previous_removals: HashMap<String, Vec<String>> = self
            .removal_targets
            .iter()
            .map(|(key, (_, profiles))| (key.clone(), profiles.iter().map(|p| p.key()).collect()))
            .collect();

        self.plugin_infos = infos;
        self.warnings = warnings;
        self.robco_rules = robco_rules;
        self.armor_items = rebuild_armor_items(&self.plugin_infos);
        self.profiles = load_profiles(&self.plugin_infos);

        let (assignments, removal_targets) = rebind_state(
            &previous_assignments,
            &previous_removals,
            &self.armor_items,
            &self.profiles,
        );
        self.assignments = assignments;
        self.removal_targets = removal_targets;

        state::attach_suggestions(&mut self.armor_items, &self.profiles);

        self.scan_running = false;
        self.counts = format!(
            "{} plugins · {} ARMO · {} existing RobCo rules",
            self.plugin_infos.len(),
            self.armor_items.len(),
            self.robco_rules.len()
        );
        self.status = format!(
            "Scan complete. {} plugins, {} plugin-owned armor records, and {} existing VoiceFX-capable RobCo rules found.",
            self.plugin_infos.len(),
            self.armor_items.len(),
            self.robco_rules.len()
        );
        if !self.warnings.is_empty() {
            self.show_warnings = true;
        }
    }

    fn do_assign(&mut self) {
        let Some(index) = self.selected_profile else {
            self.status = "Choose a VoiceFX profile in the right-hand picker first.".to_owned();
            return;
        };
        if self.selected_armor.is_empty() {
            self.status = "Select one or more armor records first.".to_owned();
            return;
        }
        let profile = self.profiles[index].clone();
        let mut assigned = 0;
        for key in self.selected_armor.clone() {
            self.removal_targets.remove(&key);
            if let Some(item) = self.armor_items.iter().find(|i| i.key() == key) {
                self.assignments
                    .insert(key, (item.clone(), profile.clone()));
                assigned += 1;
            }
        }
        self.status = format!(
            "Assigned {} to {} selected armor record(s).",
            profile.name, assigned
        );
    }

    fn do_auto_assign(&mut self) {
        let mut assigned = 0;
        for item in &self.armor_items {
            if let Some(suggestion) = &item.suggestion {
                if let Some(profile) = self.profiles.iter().find(|p| &p.key() == suggestion) {
                    self.removal_targets.remove(&item.key());
                    self.assignments
                        .insert(item.key(), (item.clone(), profile.clone()));
                    assigned += 1;
                }
            }
        }
        self.status =
            format!("Applied {assigned} automatic suggestions. Review them before exporting.");
        if assigned == 0 {
            self.status = "No confident profile suggestions were found. Use the profile picker to assign records manually.".to_owned();
        }
    }

    fn queue_removal(&mut self, items: &[String], profiles: Vec<Profile>) {
        if items.is_empty() || profiles.is_empty() {
            return;
        }
        for key in items {
            self.assignments.remove(key);
            if let Some(item) = self.armor_items.iter().find(|i| i.key() == *key) {
                self.removal_targets
                    .insert(key.clone(), (item.clone(), profiles.clone()));
            }
        }
        let label = if profiles.len() >= self.profiles.len() {
            "all known VoiceFX profiles".to_owned()
        } else {
            profiles
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
                .join(", ")
        };
        self.status = format!(
            "Queued removal of {label} from {} armor record(s).",
            items.len()
        );
    }

    fn do_remove_selected_profile(&mut self) {
        let keys: Vec<String> = self.selected_armor.iter().cloned().collect();
        if keys.is_empty() {
            self.status = "Select one or more armor records first.".to_owned();
        } else if let Some(index) = self.selected_profile {
            let profile = self.profiles[index].clone();
            self.queue_removal(&keys, vec![profile]);
        } else {
            self.status =
                "Choose the VoiceFX profile to remove in the profile picker first.".to_owned();
        }
    }

    fn do_remove_all(&mut self) {
        let keys: Vec<String> = self.selected_armor.iter().cloned().collect();
        if keys.is_empty() {
            self.status = "Select one or more armor records first.".to_owned();
        } else if self.profiles.is_empty() {
            self.status =
                "No VoiceFX profiles are known yet. Scan the framework/profile plugins first."
                    .to_owned();
        } else {
            self.queue_removal(&keys, self.profiles.clone());
        }
    }

    fn top_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading(APP_NAME);
                ui.weak(format!(
                    "Fallout 4 · MO2 · RobCo Patcher · v{}",
                    app_version()
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("About / Help").clicked() {
                        self.show_help = !self.show_help;
                    }
                });
            });
            ui.add_space(4.0);
        });
    }

    fn sources_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("sources").show(ctx, |ui| {
            ui.group(|ui| {
                ui.label("Scan sources");
                egui::Grid::new("sources_grid")
                    .num_columns(3)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("MO2 instance:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.mo2_instance)
                                .hint_text("Folder containing mods/ and profiles/")
                                .desired_width(f32::INFINITY),
                        );
                        if ui.button("Browse…").clicked() {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                self.mo2_instance = path.display().to_string();
                                self.refresh_mo2_profiles();
                                self.save_settings();
                            }
                        }
                        ui.end_row();

                        ui.label("MO2 profile:");
                        let before = self.profile.clone();
                        egui::ComboBox::from_id_salt("profile_combo")
                            .selected_text(if self.profile.is_empty() {
                                "(none)"
                            } else {
                                &self.profile
                            })
                            .width(260.0)
                            .show_ui(ui, |ui| {
                                for name in &self.mo2_profile_names {
                                    ui.selectable_value(&mut self.profile, name.clone(), name);
                                }
                            });
                        if ui.button("Refresh profiles").clicked() {
                            self.refresh_mo2_profiles();
                        }
                        if before != self.profile {
                            self.save_settings();
                        }
                        ui.end_row();

                        ui.label("Fallout 4 folder:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.game_path)
                                .hint_text("Game root or Data folder")
                                .desired_width(f32::INFINITY),
                        );
                        if ui.button("Browse…").clicked() {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                self.game_path = path.display().to_string();
                                self.save_settings();
                            }
                        }
                        ui.end_row();

                        ui.label("Additional plugin folder:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.extra_path)
                                .hint_text("Folder with ESP/ESL/ESM files")
                                .desired_width(f32::INFINITY),
                        );
                        if ui.button("Browse…").clicked() {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                self.extra_path = path.display().to_string();
                                self.save_settings();
                            }
                        }
                        ui.end_row();
                    });
                ui.horizontal(|ui| {
                    ui.checkbox(
                        &mut self.active_only,
                        "Only scan plugins enabled in the selected MO2 profile",
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if self.scan_running {
                            "Cancel scan"
                        } else {
                            "Scan plugins"
                        };
                        if ui.button(label).clicked() {
                            self.start_scan(ui.ctx());
                        }
                    });
                });
            });
            ui.add_space(4.0);
        });
    }

    fn armor_table(&mut self, ui: &mut egui::Ui) {
        let visible_items: Vec<ArmorItem> = self
            .armor_items
            .iter()
            .filter(|item| row_visible(item, &self.search, self.helmet_only))
            .cloned()
            .collect();
        let rows = derive_rows(
            &visible_items,
            &self.assignments,
            &self.removal_targets,
            &self.profiles,
        );

        egui::ScrollArea::both().show(ui, |ui| {
            egui_extras::TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .column(egui_extras::Column::initial(270.0).resizable(true))
                .column(egui_extras::Column::initial(180.0).resizable(true))
                .column(egui_extras::Column::initial(90.0).resizable(true))
                .column(egui_extras::Column::initial(190.0).resizable(true))
                .column(egui_extras::Column::initial(85.0).resizable(true))
                .column(egui_extras::Column::remainder())
                .header(22.0, |mut header| {
                    for title in [
                        "Armor / EditorID",
                        "Plugin",
                        "Local FormID",
                        "VoiceFX profile",
                        "Plugin status",
                        "Source",
                    ] {
                        header.col(|ui| {
                            ui.strong(title);
                        });
                    }
                })
                .body(|mut body| {
                    for (item, row) in visible_items.iter().zip(&rows) {
                        body.row(22.0, |mut row_ui| {
                            let selected = self.selected_armor.contains(&row.key);
                            let texts = [
                                row.name.clone(),
                                row.plugin.clone(),
                                row.form_id.clone(),
                                row.profile_text.clone(),
                                row.status.to_owned(),
                                row.source.clone(),
                            ];
                            for text in texts {
                                row_ui.col(|ui| {
                                    let response = ui.selectable_label(selected, &text);
                                    if response.clicked() {
                                        if ui.input(|i| i.modifiers.ctrl) {
                                            if selected {
                                                self.selected_armor.remove(&row.key);
                                            } else {
                                                self.selected_armor.insert(row.key.clone());
                                            }
                                        } else {
                                            self.selected_armor.clear();
                                            self.selected_armor.insert(row.key.clone());
                                        }
                                    }
                                    if response.double_clicked() {
                                        self.jump_to_suggestion(item);
                                    }
                                });
                            }
                        });
                    }
                    if rows.is_empty() {
                        body.row(22.0, |mut row_ui| {
                            row_ui.col(|ui| {
                                ui.weak(if self.armor_items.is_empty() {
                                    "No armor records scanned yet."
                                } else {
                                    "No records match the current filters."
                                });
                            });
                        });
                    }
                });
        });
    }

    fn jump_to_suggestion(&mut self, item: &ArmorItem) {
        let Some(key) = &item.suggestion else { return };
        if let Some(index) = self.profiles.iter().position(|p| &p.key() == key) {
            self.selected_profile = Some(index);
        }
    }

    fn action_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("Assign selected to profile →").clicked() {
                self.do_assign();
            }
            if ui.button("Auto-assign suggestions").clicked() {
                self.do_auto_assign();
            }
            if ui.button("Remove selected profile").clicked() {
                self.do_remove_selected_profile();
            }
            if ui.button("Remove all VoiceFX").clicked() {
                self.do_remove_all();
            }
            if ui.button("Clear action").clicked() {
                if !self.selected_armor.is_empty() {
                    for key in self.selected_armor.clone() {
                        self.assignments.remove(&key);
                        self.removal_targets.remove(&key);
                    }
                } else if !self.assignments.is_empty() || !self.removal_targets.is_empty() {
                    self.confirm_clear = true;
                }
            }
        });
        ui.add_space(2.0);
    }

    fn profile_picker(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.label("VoiceFX profile picker");
            ui.add(
                egui::TextEdit::singleline(&mut self.profile_search)
                    .hint_text("Search profiles (type to filter)"),
            );
            let categories = {
                let mut names: Vec<String> = self
                    .profiles
                    .iter()
                    .map(|p| p.category.clone())
                    .collect();
                names.sort_by_key(|c| c.to_lowercase());
                names.dedup();
                let mut all = vec!["All categories".to_owned()];
                all.extend(names);
                all
            };
            if !categories.contains(&self.profile_category) {
                self.profile_category = "All categories".to_owned();
            }
            egui::ComboBox::from_id_salt("category_combo")
                .selected_text(&self.profile_category)
                .show_ui(ui, |ui| {
                    for category in &categories {
                        ui.selectable_value(
                            &mut self.profile_category,
                            category.clone(),
                            category,
                        );
                    }
                });
            let visible = visible_profiles(&self.profiles, &self.profile_search, &self.profile_category);
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                for index in &visible {
                    let profile = &self.profiles[*index];
                    let selected = self.selected_profile == Some(*index);
                    let marker = if profile.discovered { "◆ " } else { "  " };
                    let label = format!("{}{} — {}", marker, profile.name, profile.category);
                    if ui.selectable_label(selected, label).clicked() {
                        self.selected_profile = Some(*index);
                    }
                    if selected {
                        ui.scroll_to_cursor(Some(egui::Align::Center));
                    }
                }
            });
            if let Some(index) = self.selected_profile {
                if let Some(profile) = self.profiles.get(index) {
                    ui.separator();
                    ui.label(&profile.description);
                    ui.label(format!("Keyword: {}", profile.edid));
                    ui.label(format!("Form: {}", profile.reference()));
                    ui.label(format!("Category: {}", profile.category));
                }
            } else {
                ui.separator();
                ui.weak("Choose a profile above. Search works across profile names, keywords, plugins, and descriptions.");
            }
            if ui.button("Add custom keyword profile…").clicked() {
                self.show_custom = true;
                self.custom_error.clear();
            }
        });
    }

    fn export_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.group(|ui| {
            ui.label("Export");
            ui.label(format!(
                "{} profile assignments · {} removals queued",
                self.assignments.len(),
                self.removal_targets.len()
            ));
            if ui.button("Audit existing VoiceFX patches…").clicked() {
                if self.assignments.is_empty() {
                    self.status = "Assign VoiceFX profiles first, then run the audit.".to_owned();
                } else {
                    self.audit_findings = find_existing_assignments(
                        &self.assignments,
                        &self.plugin_infos,
                        &self.profiles,
                        &self.robco_rules,
                    );
                    self.show_audit = true;
                }
            }
            if ui.button("Create MO2-ready patch mod…").clicked() {
                self.begin_export(ExportKind::Mo2Mod);
            }
            if ui.button("Save RobCo INI as…").clicked() {
                self.begin_export(ExportKind::Ini);
            }
            ui.weak("Output path: Data/F4SE/Plugins/RobCo_Patcher/armor/");
        });
    }

    /// Small footer under the export section: project links, no more.
    fn links_footer(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.group(|ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.small("Like the tool?");
                ui.hyperlink_to("Star on GitHub", GH_REPO_URL);
                ui.separator();
                ui.hyperlink_to("Kudos on Nexus Mods", NEXUS_PROFILE_URL);
            });
        });
    }

    fn begin_export(&mut self, kind: ExportKind) {
        // The pre-export audit only runs when there are assignments to check
        // (Python `_prepare_export` audited `if self.assignments`).
        if !self.assignments.is_empty() {
            self.audit_findings = find_existing_assignments(
                &self.assignments,
                &self.plugin_infos,
                &self.profiles,
                &self.robco_rules,
            );
            if !self.audit_findings.is_empty() {
                self.audit_export_mode = true;
                self.pending_export_kind = Some(kind);
                self.show_audit = true;
                return;
            }
        }
        self.run_export_plan(kind, None);
    }

    fn run_export_plan(
        &mut self,
        kind: ExportKind,
        choice: Option<voicefx_core::export::AuditChoice>,
    ) {
        let plan = voicefx_core::export::prepare_export(
            &self.assignments,
            &self.removal_targets,
            &self.plugin_infos,
            &self.profiles,
            &self.robco_rules,
            choice,
        );
        match plan {
            voicefx_core::export::ExportPlan::Blocked(message) => {
                self.export_blocked_msg = Some(message);
            }
            voicefx_core::export::ExportPlan::Cancelled => {}
            voicefx_core::export::ExportPlan::Ready {
                confirmations,
                assignments,
                removals,
                removal_targets,
            } => {
                if confirmations.is_empty() {
                    self.finalize_export(kind, assignments, removals, removal_targets);
                } else {
                    self.pending_export = Some(PendingExport {
                        kind,
                        confirmations,
                        assignments,
                        removals,
                        removal_targets,
                    });
                }
            }
        }
    }

    fn finalize_export(
        &mut self,
        kind: ExportKind,
        assignments: HashMap<String, (ArmorItem, Profile)>,
        removals: HashMap<String, Vec<Profile>>,
        removal_targets: HashMap<String, (ArmorItem, Vec<Profile>)>,
    ) {
        match kind {
            ExportKind::Ini => self.save_ini_as(assignments, removals, removal_targets),
            ExportKind::Mo2Mod => self.begin_mo2_mod(assignments, removals, removal_targets),
        }
    }

    /// Python `_export_ini` → `_write_ini` (lines 1697–1718).
    fn save_ini_as(
        &mut self,
        assignments: HashMap<String, (ArmorItem, Profile)>,
        removals: HashMap<String, Vec<Profile>>,
        removal_targets: HashMap<String, (ArmorItem, Vec<Profile>)>,
    ) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Save RobCo Patcher INI")
            .set_file_name("VoiceFX_Patcher_Studio.ini")
            .add_filter("INI configuration", &["ini"])
            .add_filter("All files", &["*"])
            .save_file()
        else {
            return;
        };
        let ini = voicefx_core::ini::build_ini(
            &assignments,
            &removals,
            &removal_targets,
            Some(&self.profiles),
        );
        match std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))
            .and_then(|_| std::fs::write(&path, ini))
        {
            Ok(()) => {
                self.status = format!(
                    "Saved {} assignments and {} removals to {}",
                    assignments.len(),
                    removal_targets.len(),
                    path.display()
                );
                self.export_info_msg = Some(format!(
                    "RobCo INI saved:\n{}\nAssignments: {}\nRemovals: {}",
                    path.display(),
                    assignments.len(),
                    removal_targets.len()
                ));
            }
            Err(err) => {
                self.export_blocked_msg = Some(format!("Could not write INI:\n{err}"));
            }
        }
    }

    /// Python `_export_mo2_mod` (lines 1720–1766): resolve the mods root,
    /// ask for a mod name, confirm overwrites, then write the INI + README.
    fn begin_mo2_mod(
        &mut self,
        assignments: HashMap<String, (ArmorItem, Profile)>,
        removals: HashMap<String, Vec<Profile>>,
        removal_targets: HashMap<String, (ArmorItem, Vec<Profile>)>,
    ) {
        self.pending_export = Some(PendingExport {
            kind: ExportKind::Mo2Mod,
            confirmations: Vec::new(),
            assignments,
            removals,
            removal_targets,
        });
        match self.resolve_mo2_mods_root() {
            Some(root) => {
                self.mo2_target_root = Some(root);
                self.mo2_mod_name_input = "VoiceFX Patcher Studio - Generated".to_owned();
                self.mo2_name_dialog = true;
            }
            None => self.pending_export = None,
        }
    }

    /// Python `_export_mo2_mod` mods-root resolution, including the
    /// folder-picker fallback.
    fn resolve_mo2_mods_root(&self) -> Option<PathBuf> {
        let instance_text = self.mo2_instance.trim().to_owned();
        if !instance_text.is_empty() {
            let instance = Path::new(&instance_text);
            if instance.is_dir()
                && instance
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("mods"))
            {
                return Some(instance.to_owned());
            }
            let mods = instance.join("mods");
            if mods.is_dir() {
                return Some(mods);
            }
        }
        rfd::FileDialog::new()
            .set_title("Select the MO2 mods folder where the generated patch mod should be created")
            .pick_folder()
    }

    fn write_mo2_mod(&mut self, target: PathBuf) {
        let Some(pending) = self.pending_export.take() else {
            return;
        };
        let result = (|| -> Result<(), String> {
            let ini_dir = target.join(robco_armor_relative());
            std::fs::create_dir_all(&ini_dir).map_err(|err| err.to_string())?;
            let ini = voicefx_core::ini::build_ini(
                &pending.assignments,
                &pending.removals,
                &pending.removal_targets,
                Some(&self.profiles),
            );
            std::fs::write(ini_dir.join("VoiceFX_Patcher_Studio.ini"), ini)
                .map_err(|err| err.to_string())?;
            let readme = "VoiceFX Patcher Studio - Generated MO2 mod\n\n\
                Enable this mod in the MO2 left pane. It contains a RobCo Patcher INI only; no ESP/ESL is created.\n\
                Requirements: VoiceFX Framework and RobCo Patcher.\n\
                The INI is located at F4SE/Plugins/RobCo_Patcher/armor/VoiceFX_Patcher_Studio.ini.\n\
                Review the INI if you change or remove any referenced armor or keyword plugin.\n";
            std::fs::write(target.join("README.txt"), readme).map_err(|err| err.to_string())?;
            Ok(())
        })();
        match result {
            Ok(()) => {
                self.status = format!(
                    "Created MO2 mod: {} ({} assignments, {} removals)",
                    target.display(),
                    pending.assignments.len(),
                    pending.removal_targets.len()
                );
                self.mo2_open_confirm = Some(target);
            }
            Err(err) => {
                self.export_blocked_msg = Some(format!("Could not create MO2 patch mod:\n{err}"));
            }
        }
    }

    /// The CP-07 export dialog chain: ordered confirmations, MO2 mod-name
    /// prompt, overwrite/open confirmations, and blocked/info messages.
    /// Python rendered these as sequential modal message boxes; each window
    /// defers its action until after it closes.
    fn export_dialogs(&mut self, ctx: &egui::Context) {
        // 1. Ordered yes/no confirmations from the export plan.
        let confirmations_pending = self
            .pending_export
            .as_ref()
            .is_some_and(|pending| !pending.confirmations.is_empty());
        if confirmations_pending {
            let confirmation = self
                .pending_export
                .as_ref()
                .unwrap()
                .confirmations
                .first()
                .cloned();
            if let Some(confirmation) = confirmation {
                let mut answered: Option<bool> = None;
                egui::Window::new(
                    confirmation
                        .title
                        .clone()
                        .unwrap_or_else(|| APP_NAME.to_owned()),
                )
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(&confirmation.message);
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            answered = Some(true);
                        }
                        if ui.button("No").clicked() {
                            answered = Some(false);
                        }
                    });
                });
                match answered {
                    Some(true) => {
                        let pending = self.pending_export.as_mut().unwrap();
                        pending.confirmations.remove(0);
                        if pending.confirmations.is_empty() {
                            let pending = self.pending_export.take().unwrap();
                            self.finalize_export(
                                pending.kind,
                                pending.assignments,
                                pending.removals,
                                pending.removal_targets,
                            );
                        }
                    }
                    Some(false) => self.pending_export = None, // Python aborted on the first "no".
                    None => {}
                }
            }
        }

        // 2. MO2 mod-name prompt (Python simpledialog.askstring).
        if self.mo2_name_dialog {
            let mut action: Option<Option<String>> = None;
            egui::Window::new("Create MO2 mod")
                .open(&mut self.mo2_name_dialog)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("New mod folder name:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.mo2_mod_name_input)
                            .desired_width(320.0),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            action = Some(Some(self.mo2_mod_name_input.clone()));
                        }
                        if ui.button("Cancel").clicked() {
                            action = Some(None);
                        }
                    });
                });
            if !self.mo2_name_dialog {
                // X-closed.
                action = Some(None);
            }
            match action {
                Some(Some(name)) => {
                    self.mo2_name_dialog = false;
                    let safe_name = name.trim().replace(['/', '\\'], "_");
                    if let Some(root) = self.mo2_target_root.clone() {
                        let target = root.join(safe_name);
                        if target.exists() {
                            self.mo2_overwrite_confirm = Some(target);
                        } else {
                            self.write_mo2_mod(target);
                        }
                    }
                }
                Some(None) => {
                    self.mo2_name_dialog = false;
                    self.pending_export = None;
                }
                None => {}
            }
        }

        // 3. Overwrite confirmation (X-close counts as No).
        if self.mo2_overwrite_confirm.is_some() {
            let target = self.mo2_overwrite_confirm.clone().unwrap();
            let mut open_flag = true;
            let mut overwrite = false;
            let mut cancel = false;
            egui::Window::new(APP_NAME)
                .open(&mut open_flag)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "{} already exists. Replace its F4SE/Plugins/RobCo_Patcher/armor INI? Other files will be left untouched.",
                        target.display()
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            overwrite = true;
                        }
                        if ui.button("No").clicked() {
                            cancel = true;
                        }
                    });
                });
            if overwrite {
                self.mo2_overwrite_confirm = None;
                self.write_mo2_mod(target);
            } else if cancel || !open_flag {
                self.mo2_overwrite_confirm = None;
                self.pending_export = None;
            }
        }

        // 4. Open-folder offer after a successful mod creation.
        if self.mo2_open_confirm.is_some() {
            let target = self.mo2_open_confirm.clone().unwrap();
            let mut open_flag = true;
            let mut open_it = false;
            egui::Window::new(APP_NAME)
                .open(&mut open_flag)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Created MO2 patch mod:\n{}\n\nOpen this folder?",
                        target.display()
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            open_it = true;
                        }
                    });
                });
            if open_it {
                let _ = open::that(&target);
                self.mo2_open_confirm = None;
            } else if !open_flag {
                self.mo2_open_confirm = None;
            }
        }

        // 5. Blocking warnings and info popups (Python showwarning/showinfo).
        if self.export_blocked_msg.is_some() || self.export_info_msg.is_some() {
            let message = self
                .export_blocked_msg
                .clone()
                .or_else(|| self.export_info_msg.clone())
                .unwrap_or_default();
            let mut open_flag = true;
            let mut dismissed = false;
            egui::Window::new(APP_NAME)
                .open(&mut open_flag)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(&message);
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            dismissed = true;
                        }
                    });
                });
            if dismissed || !open_flag {
                self.export_blocked_msg = None;
                self.export_info_msg = None;
            }
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.scan_running {
                        ui.spinner();
                    }
                    ui.label(&self.counts);
                });
            });
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.show_help {
            egui::Window::new("About / Help")
                .open(&mut self.show_help)
                .default_width(560.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(HELP_TEXT).weak());
                            ui.separator();
                            ui.strong("Credits");
                            ui.horizontal_wrapped(|ui| {
                                ui.label("VoiceFX Framework by");
                                ui.hyperlink_to("cwmlolzlz", VOICEFX_AUTHOR_URL);
                                ui.label("— armor audio profiles:");
                                ui.hyperlink_to("Nexus Mods", VOICEFX_MOD_URL);
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label("RobCo Patcher by");
                                ui.hyperlink_to("Zzyxzz", ROBCO_AUTHOR_URL);
                                ui.label("— runtime rule engine:");
                                ui.hyperlink_to("Nexus Mods", ROBCO_MOD_URL);
                            });
                        });
                });
        }
        if self.show_warnings {
            egui::Window::new("Scan warnings")
                .open(&mut self.show_warnings)
                .default_width(560.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for warning in &self.warnings {
                                ui.label(warning);
                                ui.separator();
                            }
                        });
                });
        }
        let mut audit_choice: Option<Option<voicefx_core::export::AuditChoice>> = None;
        if self.show_audit {
            egui::Window::new("VoiceFX conflict audit")
                .open(&mut self.show_audit)
                .default_width(980.0)
                .show(ctx, |ui| {
                    let exact = self
                        .audit_findings
                        .iter()
                        .filter(|f| f.kind == voicefx_core::audit::AuditKind::Exact)
                        .count();
                    let broad = self.audit_findings.len() - exact;
                    ui.strong(format!(
                        "{exact} exact existing assignment(s) · {broad} potential broad-rule overlap(s)"
                    ));
                    ui.add_space(4.0);
                    ui.label(
                        "Exact matches come from loaded ESP/ESL/ESM armor keywords or explicit \
                         filterByArmors RobCo rules. Broad rules add a VoiceFX keyword but do not \
                         name a specific armor FormID, so their affected targets cannot be proven \
                         here.",
                    );
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        egui_extras::TableBuilder::new(ui)
                            .striped(true)
                            .column(egui_extras::Column::initial(135.0).resizable(true))
                            .column(egui_extras::Column::initial(250.0).resizable(true))
                            .column(egui_extras::Column::initial(145.0).resizable(true))
                            .column(egui_extras::Column::initial(145.0).resizable(true))
                            .column(egui_extras::Column::remainder().resizable(true))
                            .header(22.0, |mut header| {
                                for title in [
                                    "Finding",
                                    "Armor target",
                                    "Your profile",
                                    "Existing profile",
                                    "Existing source",
                                ] {
                                    header.col(|ui| {
                                        ui.strong(title);
                                    });
                                }
                            })
                            .body(|mut body| {
                                if self.audit_findings.is_empty() {
                                    body.row(22.0, |mut row| {
                                        row.col(|ui| {
                                            ui.label("Clear");
                                        });
                                        row.col(|ui| {
                                            ui.label("No existing assignment found");
                                        });
                                        for _ in 0..3 {
                                            row.col(|_ui| {});
                                        }
                                    });
                                }
                                for finding in &self.audit_findings {
                                    let status = match finding.kind {
                                        voicefx_core::audit::AuditKind::Broad => "Potential overlap",
                                        _ if finding.same_profile => "Already assigned",
                                        _ => "Different profile",
                                    };
                                    let existing = finding
                                        .existing_profile
                                        .as_ref()
                                        .map(|p| p.name.clone())
                                        .unwrap_or_else(|| "Unknown".to_owned());
                                    let texts = [
                                        status.to_owned(),
                                        finding.armor_name.clone(),
                                        finding.proposed_profile.name.clone(),
                                        existing,
                                        finding.source_label.clone(),
                                    ];
                                    body.row(22.0, |mut row| {
                                        for text in texts {
                                            row.col(|ui| {
                                                ui.label(&text);
                                            });
                                        }
                                    });
                                }
                            });
                    });
                    ui.add_space(6.0);
                    if self.audit_export_mode {
                        // Python's export-mode dialog: four choices, Cancel
                        // aborts the whole export. Mutations are deferred to
                        // after the window closes.
                        use voicefx_core::export::AuditChoice;
                        ui.label("Choose how to handle flagged armor records:");
                        ui.horizontal(|ui| {
                            if ui.button("Export non-conflicting only").clicked() {
                                audit_choice = Some(Some(AuditChoice::Safe));
                            }
                            if ui.button("Replace exact assignments").clicked() {
                                audit_choice = Some(Some(AuditChoice::Replace));
                            }
                            if ui.button("Export all anyway").clicked() {
                                audit_choice = Some(Some(AuditChoice::All));
                            }
                            if ui.button("Cancel").clicked() {
                                audit_choice = Some(None);
                            }
                        });
                        ui.weak(
                            "Safe: skips every flagged target. Replace: removes known existing \
                             VoiceFX keywords and adds yours, but skips broad-rule overlaps. All: \
                             keeps both assignments; runtime order may decide which profile wins.",
                        );
                    }
                });
        }
        // Resolve the audit outcome after the window closed (X-close in
        // export mode counts as Cancel).
        if let Some(maybe_choice) = audit_choice {
            self.audit_export_mode = false;
            if let Some(choice) = maybe_choice {
                if let Some(kind) = self.pending_export_kind.take() {
                    self.run_export_plan(kind, Some(choice));
                }
            } else {
                self.pending_export_kind = None;
            }
        }
        if self.confirm_clear {
            let mut open = self.confirm_clear;
            let mut action = None;
            egui::Window::new("Clear actions")
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label("Clear every assignment and removal action?");
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            action = Some(true);
                        }
                        if ui.button("No").clicked() {
                            action = Some(false);
                        }
                    });
                });
            if action == Some(true) {
                self.assignments.clear();
                self.removal_targets.clear();
                open = false;
            }
            self.confirm_clear = open;
        }
        self.export_dialogs(ctx);
        if self.show_custom {
            let mut open = self.show_custom;
            let mut add_requested = false;
            let mut cancelled = false;
            egui::Window::new("Add custom profile")
                .open(&mut open)
                .collapsible(false)
                .show(ctx, |ui| {
                    egui::Grid::new("custom_grid")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label("Display name:");
                            ui.text_edit_singleline(&mut self.custom_name);
                            ui.end_row();
                            ui.label("Keyword plugin filename:");
                            ui.text_edit_singleline(&mut self.custom_plugin);
                            ui.end_row();
                            ui.label("Keyword FormID (six-digit local ID):");
                            ui.text_edit_singleline(&mut self.custom_form);
                            ui.end_row();
                            ui.label("Category:");
                            ui.text_edit_singleline(&mut self.custom_category);
                            ui.end_row();
                            ui.label("EditorID (optional):");
                            ui.text_edit_singleline(&mut self.custom_edid);
                            ui.end_row();
                        });
                    if !self.custom_error.is_empty() {
                        ui.colored_label(egui::Color32::RED, &self.custom_error);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Add").clicked() {
                            add_requested = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancelled = true;
                        }
                    });
                });
            if cancelled {
                open = false;
            }
            if add_requested && self.add_custom_profile() {
                open = false;
            }
            self.show_custom = open;
        }
    }

    /// Python `_add_custom_profile` (lines 1504–1524). Returns true when the
    /// profile was added (the dialog closes).
    fn add_custom_profile(&mut self) -> bool {
        let name = self.custom_name.trim().to_owned();
        let plugin = self.custom_plugin.trim().to_owned();
        let category = self.custom_category.trim().to_owned();
        let category = if category.is_empty() {
            "Custom VoiceFX".to_owned()
        } else {
            category
        };
        let edid = self.custom_edid.trim().to_owned();
        let edid = if edid.is_empty() {
            "CustomKeyword".to_owned()
        } else {
            edid
        };
        let form = self.custom_form.trim().to_uppercase().replace("0X", "");
        if name.is_empty() || plugin.is_empty() {
            self.custom_error = "Display name and plugin filename are required.".to_owned();
            return false;
        }
        if !regex::Regex::new(r"^[0-9A-F]{1,6}$")
            .unwrap()
            .is_match(&form)
        {
            self.custom_error = "FormID must be 1 to 6 hexadecimal digits.".to_owned();
            return false;
        }
        let form = format!("{form:0>6}");
        let profile = Profile {
            name,
            edid,
            plugin,
            form_id: form,
            category,
            description: "User-added keyword profile.".to_owned(),
            discovered: true,
        };
        let key = profile.key();
        self.profiles.retain(|p| p.key() != key);
        self.profiles.push(profile.clone());
        self.profiles.sort_by(|a, b| {
            (a.category.to_lowercase(), a.name.to_lowercase())
                .cmp(&(b.category.to_lowercase(), b.name.to_lowercase()))
        });
        self.selected_profile = Some(
            self.profiles
                .iter()
                .position(|p| p.key() == key)
                .unwrap_or_default(),
        );
        self.status = format!("Added custom profile: {}", profile.display());
        self.custom_error.clear();
        true
    }
}

fn non_empty_path(text: &str) -> Option<PathBuf> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

const GH_REPO_URL: &str = "https://github.com/novakamiii/FO4-VoiceFX-Patcher-Studio";
const NEXUS_PROFILE_URL: &str = "https://www.nexusmods.com/profile/novakamiii";
const VOICEFX_MOD_URL: &str = "https://www.nexusmods.com/fallout4/mods/108637";
const ROBCO_MOD_URL: &str = "https://www.nexusmods.com/fallout4/mods/69798";
const VOICEFX_AUTHOR_URL: &str = "https://www.nexusmods.com/profile/cwmlolzlz";
const ROBCO_AUTHOR_URL: &str = "https://www.nexusmods.com/profile/Zzyxzz";

const HELP_TEXT: &str = "\
Workflow

1. Select your MO2 instance folder (the folder containing mods/ and profiles/) or its mods/ folder.
2. Select an MO2 profile. Optionally choose the Fallout 4 game root or Data folder too.
3. Scan plugins. The app reads plugin-owned ARMO records from ESP/ESL/ESM files.
4. Search the armor list. Uncheck 'Helmet-like only' to browse every armor record.
5. Choose a VoiceFX profile on the right and assign it to selected armor, remove that selected profile, or remove all known VoiceFX profiles.
6. Review suggestions and create an MO2-ready patch mod. The pre-export audit checks existing RobCo INIs and plugin armor keywords for duplicate or conflicting VoiceFX assignments.

Remove selected profile queues keywordsToRemove for only the selected profile. Remove all VoiceFX queues removal for every known built-in and discovered VoiceFX profile, including Power Armor helmet profiles. These are RobCo INI operations; they do not edit source ESP/ESL files.

The profile list contains the published VoiceFX profiles and detects additional VoiceFX_* and ma_*_Helmet keywords in scanned plugins. You can also add a custom keyword profile manually.

MO2 support: the scanner reads the selected profile's plugins.txt and modlist.txt. Duplicate plugin filenames are resolved using MO2's effective virtual Data layer: Overwrite first, then the highest-priority enabled left-pane mod, then the physical Fallout 4 Data file. Lower-priority copies are treated as overwritten files, not duplicate-plugin errors. If modlist.txt is missing, the app warns that the winner cannot be verified.

Only plugin-owned records are listed. An override record keeps the FormID of the original owning plugin; patch that original plugin/FormID instead.";

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_scan(ctx);
        self.top_panel(ctx);
        self.sources_panel(ctx);
        // Bottom panels must be added before the CentralPanel: each takes
        // space from what remains, and the table's ScrollArea greedily fills
        // whatever is left. Order: action bar above the status bar, matching
        // the Python layout (table → action bar → status).
        self.status_bar(ctx);
        egui::TopBottomPanel::bottom("action_bar").show(ctx, |ui| {
            self.action_bar(ui);
        });
        egui::SidePanel::right("right_pane")
            .default_width(340.0)
            .resizable(true)
            .show(ctx, |ui| {
                self.profile_picker(ui);
                self.export_panel(ui);
                self.links_footer(ui);
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Armor records");
                ui.label("Search:");
                ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(240.0));
                ui.checkbox(&mut self.helmet_only, "Helmet-like only");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Select visible").clicked() {
                        self.armor_items
                            .iter()
                            .filter(|item| row_visible(item, &self.search, self.helmet_only))
                            .for_each(|item| {
                                self.selected_armor.insert(item.key());
                            });
                    }
                    if ui.button("Clear selection").clicked() {
                        self.selected_armor.clear();
                    }
                });
            });
            self.armor_table(ui);
        });
        self.dialogs(ctx);
    }
}

fn main() -> eframe::Result<()> {
    // Window/taskbar icon. The .exe resource icon is separate (CP-08,
    // winresource) and needs an .ico conversion of this same PNG.
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../ranger-icon.png"))
        .expect("embedded ranger-icon.png should decode");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("{APP_NAME} {}", app_version()))
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([980.0, 640.0])
            .with_icon(std::sync::Arc::new(icon)),
        ..Default::default()
    };
    eframe::run_native(
        &format!("{APP_NAME} {}", app_version()),
        options,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}
