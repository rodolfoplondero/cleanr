use super::modals::{confirm_modal, ConfirmAction};
use super::theme::{feature_banner, headline, open_in_explorer, pick_folder, signal};
use crate::cleaner::human_size;
use crate::duplicates::{self, DuplicateGroup};
use eframe::egui::{self, RichText};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

pub struct DuplicatesReport {
    pub root: PathBuf,
    pub min_mb: u64,
    pub groups: Vec<DuplicateGroup>,
}

pub fn scan_duplicates_report(
    root: PathBuf,
    min_mb: u64,
    cancel: &AtomicBool,
) -> DuplicatesReport {
    let min_bytes = min_mb.saturating_mul(1024 * 1024);
    let groups = duplicates::scan_duplicates_cancellable(&root, min_bytes, cancel);
    DuplicatesReport {
        root,
        min_mb,
        groups,
    }
}

#[derive(Clone, Copy)]
pub struct DuplicatesRemoveSummary {
    pub bytes: u64,
    pub removed: usize,
    pub failed: usize,
}

pub enum DuplicatesAction {
    None,
    Scan,
    Remove,
}

pub struct DuplicatesState {
    pub root: String,
    pub min_mb: u64,
    pub use_recycle_bin: bool,
    pub report: Option<DuplicatesReport>,
    pub selected: HashSet<PathBuf>,
    pub confirm_remove: bool,
    pub summary: Option<DuplicatesRemoveSummary>,
}

impl Default for DuplicatesState {
    fn default() -> Self {
        Self {
            root: duplicates::default_root().display().to_string(),
            min_mb: 1,
            use_recycle_bin: true,
            report: None,
            selected: HashSet::new(),
            confirm_remove: false,
            summary: None,
        }
    }
}

impl DuplicatesState {
    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> DuplicatesAction {
        let mut action = DuplicatesAction::None;

        feature_banner(
            ui,
            "Detects byte-identical files using 3-stage verification (file size -> 4 KB head/tail -> full SHA-256 hash).",
            "The shortest path in each group is marked KEEP. Use 'All extra copies' to safely select only duplicates while keeping one original.",
        );

        ui.horizontal(|ui| {
            ui.label("Root folder:");
            ui.add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut self.root).desired_width(310.0),
            );
            if ui.add_enabled(!busy, egui::Button::new("Browse…")).clicked() {
                if let Some(dir) = pick_folder(&self.root) {
                    self.root = dir;
                }
            }
            ui.label("Min MB:");
            ui.add_enabled(
                !busy,
                egui::DragValue::new(&mut self.min_mb)
                    .range(1..=10_000)
                    .speed(1.0),
            );
            if ui.add_enabled(!busy, egui::Button::new("Scan")).clicked() {
                action = DuplicatesAction::Scan;
            }
        });
        ui.add_space(4.0);

        let Some(report) = &self.report else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label("Scan a folder for byte-identical duplicate files using size + SHA-256.");
            });
            return action;
        };

        if report.groups.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(format!(
                    "No duplicate files >= {} MB found under {}.",
                    report.min_mb,
                    report.root.display()
                ));
            });
            return action;
        }

        let total_reclaimable: u64 = report.groups.iter().map(|g| g.reclaimable_bytes()).sum();
        let mut selected_bytes = 0u64;
        let mut selected_count = 0usize;
        for g in &report.groups {
            for p in &g.paths {
                if self.selected.contains(p) {
                    selected_bytes += g.size_bytes;
                    selected_count += 1;
                }
            }
        }

        headline(
            ui,
            selected_bytes,
            format!("{selected_count} duplicate copy(ies) selected to delete"),
            format!(
                "{} reclaimable across {} duplicate group(s) under {}.",
                human_size(total_reclaimable),
                report.groups.len(),
                report.root.display()
            ),
        );
        ui.add_space(2.0);

        ui.horizontal(|ui| {
            ui.label("Select:");
            if ui
                .add_enabled(!busy, egui::Button::new("All extra copies"))
                .clicked()
            {
                self.selected = report
                    .groups
                    .iter()
                    .flat_map(|g| g.paths.iter().skip(1).cloned())
                    .collect();
            }
            if ui.add_enabled(!busy, egui::Button::new("None")).clicked() {
                self.selected.clear();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.use_recycle_bin, "Move to Recycle Bin");
            });
        });
        ui.add_space(4.0);

        egui::Panel::bottom("duplicates_actions").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{selected_count} selected · {}",
                    human_size(selected_bytes)
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_remove = !busy && selected_count > 0;
                    if ui
                        .add_enabled(
                            can_remove,
                            egui::Button::new(RichText::new("Delete selected…").strong()),
                        )
                        .clicked()
                    {
                        self.confirm_remove = true;
                    }
                });
            });
            if let Some(s) = self.summary {
                ui.label(
                    RichText::new(format!(
                        "Deleted {} across {} duplicate file(s) ({} failed/in use)",
                        human_size(s.bytes),
                        s.removed,
                        s.failed
                    ))
                    .weak(),
                );
            }
            ui.add_space(6.0);
        });

        let sig = signal(ui);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for g in &report.groups {
                    let header = format!(
                        "{} each · {} copies · {} reclaimable  [{}]",
                        human_size(g.size_bytes),
                        g.paths.len(),
                        human_size(g.reclaimable_bytes()),
                        g.hash_short
                    );
                    egui::CollapsingHeader::new(RichText::new(header).strong())
                        .id_salt(&g.hash_short)
                        .default_open(true)
                        .show(ui, |ui| {
                            for (idx, p) in g.paths.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    let mut checked = self.selected.contains(p);
                                    if ui
                                        .add_enabled(
                                            !busy,
                                            egui::Checkbox::without_text(&mut checked),
                                        )
                                        .changed()
                                    {
                                        if checked {
                                            self.selected.insert(p.clone());
                                        } else {
                                            self.selected.remove(p);
                                        }
                                    }
                                    if idx == 0 {
                                        ui.label(RichText::new("KEEP").weak().monospace());
                                    } else {
                                        ui.label(RichText::new("DUPE").color(sig).monospace());
                                    }
                                    if ui
                                        .small_button("Open")
                                        .on_hover_text("Reveal in Explorer")
                                        .clicked()
                                    {
                                        open_in_explorer(p);
                                    }
                                    ui.label(p.display().to_string());
                                });
                            }
                        });
                    ui.add_space(4.0);
                }
            });

        action
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) -> DuplicatesAction {
        if !self.confirm_remove {
            return DuplicatesAction::None;
        }
        let Some(report) = &self.report else {
            self.confirm_remove = false;
            return DuplicatesAction::None;
        };
        let mut count = 0usize;
        let mut total = 0u64;
        let mut removes_whole_group = false;
        for g in &report.groups {
            let group_sel = g.paths.iter().filter(|p| self.selected.contains(*p)).count();
            if group_sel == g.paths.len() {
                removes_whole_group = true;
            }
            count += group_sel;
            total += g.size_bytes * group_sel as u64;
        }

        let use_trash = self.use_recycle_bin;
        match confirm_modal(
            ctx,
            "confirm_dupes_delete",
            460.0,
            if use_trash {
                "Move duplicate files to Recycle Bin?"
            } else {
                "Delete selected duplicate files?"
            },
            if use_trash { "Move to Recycle Bin" } else { "Delete" },
            |ui| {
                ui.label(format!(
                    "This {} {count} file(s), about {}.",
                    if use_trash { "moves to the Recycle Bin" } else { "permanently deletes" },
                    human_size(total)
                ));
                if removes_whole_group {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Warning: every copy in at least one group is selected — no original will remain!",
                        )
                        .color(ui.visuals().warn_fg_color),
                    );
                }
            },
        ) {
            ConfirmAction::Confirm => {
                self.confirm_remove = false;
                DuplicatesAction::Remove
            }
            ConfirmAction::Cancel => {
                self.confirm_remove = false;
                DuplicatesAction::None
            }
            ConfirmAction::None => DuplicatesAction::None,
        }
    }
}
