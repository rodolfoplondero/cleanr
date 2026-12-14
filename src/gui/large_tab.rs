use super::modals::{confirm_modal, ConfirmAction};
use super::theme::{
    feature_banner, headline, open_in_explorer, pick_folder, signal, size_bytes_label, sort_header,
    Col, Sort,
};
use super::treemap::{treemap, TreemapItem};
use crate::cleaner::human_size;
use crate::large_files::{self, LargeFile};
use eframe::egui::{self, RichText};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

pub struct LargeReport {
    pub root: PathBuf,
    pub min_mb: u64,
    pub files: Vec<LargeFile>,
}

pub fn scan_large_report(
    root: PathBuf,
    min_mb: u64,
    min_days: u64,
    cancel: &AtomicBool,
) -> LargeReport {
    let min_bytes = min_mb.saturating_mul(1024 * 1024);
    let files = large_files::scan_large_files_cancellable(&root, min_bytes, min_days, cancel);
    LargeReport {
        root,
        min_mb,
        files,
    }
}

#[derive(Clone, Copy)]
pub struct LargeRemoveSummary {
    pub bytes: u64,
    pub removed: usize,
    pub failed: usize,
}

pub enum LargeAction {
    None,
    Scan,
    Remove,
}

pub struct LargeState {
    pub root: String,
    pub min_mb: u64,
    pub min_days: u64,
    pub filter: String,
    pub use_recycle_bin: bool,
    pub report: Option<LargeReport>,
    pub selected: HashSet<PathBuf>,
    pub confirm_remove: bool,
    pub summary: Option<LargeRemoveSummary>,
    pub sort: Sort,
}

impl Default for LargeState {
    fn default() -> Self {
        Self {
            root: large_files::default_root().display().to_string(),
            min_mb: 100,
            min_days: 0,
            filter: String::new(),
            use_recycle_bin: true,
            report: None,
            selected: HashSet::new(),
            confirm_remove: false,
            summary: None,
            sort: Sort {
                col: Col::Size,
                desc: true,
            },
        }
    }
}

impl LargeState {
    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> LargeAction {
        let mut action = LargeAction::None;

        feature_banner(
            ui,
            "Finds oversized or old files (installers, ISOs, archives, videos, crash dumps) starting from Downloads or any folder.",
            "Right-click or click Open to inspect a file in Explorer. 'Move to Recycle Bin' is enabled by default for safer recovery.",
        );

        ui.horizontal(|ui| {
            ui.label("Root folder:");
            ui.add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut self.root).desired_width(270.0),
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
                    .range(1..=100_000)
                    .speed(10.0),
            );
            ui.label("Min days:");
            ui.add_enabled(
                !busy,
                egui::DragValue::new(&mut self.min_days)
                    .range(0..=3650)
                    .speed(1.0),
            );
            if ui.add_enabled(!busy, egui::Button::new("Scan")).clicked() {
                action = LargeAction::Scan;
            }
        });
        ui.add_space(4.0);

        let Some(report) = &self.report else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    "Scan Downloads or any folder to find large/old files (.iso, .msi, .zip, installers, videos).",
                );
            });
            return action;
        };

        if report.files.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(format!(
                    "No files >= {} MB found under {}.",
                    report.min_mb,
                    report.root.display()
                ));
            });
            return action;
        }

        let total_bytes: u64 = report.files.iter().map(|f| f.size_bytes).sum();
        let selected_bytes: u64 = report
            .files
            .iter()
            .filter(|f| self.selected.contains(&f.path))
            .map(|f| f.size_bytes)
            .sum();
        let selected_count = report
            .files
            .iter()
            .filter(|f| self.selected.contains(&f.path))
            .count();

        headline(
            ui,
            selected_bytes,
            format!("{selected_count} file(s) selected to delete"),
            format!(
                "{} across {} large file(s) under {}.",
                human_size(total_bytes),
                report.files.len(),
                report.root.display()
            ),
        );

        let clicked = treemap(
            ui,
            report
                .files
                .iter()
                .enumerate()
                .map(|(i, f)| TreemapItem {
                    id: i,
                    name: f.name.clone(),
                    bytes: f.size_bytes,
                    flagged: self.selected.contains(&f.path),
                })
                .collect(),
        );
        if let (Some(i), false) = (clicked, busy) {
            let p = &report.files[i].path;
            if !self.selected.remove(p) {
                self.selected.insert(p.clone());
            }
        }
        ui.add_space(2.0);

        ui.horizontal(|ui| {
            ui.label("Select:");
            if ui.add_enabled(!busy, egui::Button::new("All")).clicked() {
                self.selected = report.files.iter().map(|f| f.path.clone()).collect();
            }
            if ui.add_enabled(!busy, egui::Button::new("Older than 30d")).clicked() {
                self.selected = report
                    .files
                    .iter()
                    .filter(|f| f.age_days >= 30)
                    .map(|f| f.path.clone())
                    .collect();
            }
            if ui.add_enabled(!busy, egui::Button::new("None")).clicked() {
                self.selected.clear();
            }
            ui.separator();
            ui.label("Filter:");
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .desired_width(150.0)
                    .hint_text("name or ext…"),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.use_recycle_bin, "Move to Recycle Bin");
            });
        });
        ui.add_space(4.0);

        egui::Panel::bottom("large_actions").show(ui, |ui| {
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
                        "Deleted {} across {} file(s) ({} failed/in use)",
                        human_size(s.bytes),
                        s.removed,
                        s.failed
                    ))
                    .weak(),
                );
            }
            ui.add_space(6.0);
        });

        let sort = self.sort;
        let query = self.filter.trim().to_lowercase();
        let mut sorted: Vec<&LargeFile> = report
            .files
            .iter()
            .filter(|f| {
                query.is_empty()
                    || f.name.to_lowercase().contains(&query)
                    || f.path.display().to_string().to_lowercase().contains(&query)
            })
            .collect();
        sorted.sort_by(|a, b| {
            let ord = match sort.col {
                Col::Size => a.size_bytes.cmp(&b.size_bytes),
                Col::Status => a.age_days.cmp(&b.age_days).then(a.size_bytes.cmp(&b.size_bytes)),
                Col::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };
            if sort.desc { ord.reverse() } else { ord }
        });

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("large_files_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        if sort_header(ui, "File", Col::Name, self.sort) {
                            self.sort.click(Col::Name);
                        }
                        if sort_header(ui, "Size", Col::Size, self.sort) {
                            self.sort.click(Col::Size);
                        }
                        if sort_header(ui, "Age", Col::Status, self.sort) {
                            self.sort.click(Col::Status);
                        }
                        ui.label("");
                        ui.strong("Path");
                        ui.end_row();

                        for f in sorted {
                            let mut checked = self.selected.contains(&f.path);
                            if ui
                                .add_enabled(!busy, egui::Checkbox::without_text(&mut checked))
                                .changed()
                            {
                                if checked {
                                    self.selected.insert(f.path.clone());
                                } else {
                                    self.selected.remove(&f.path);
                                }
                            }
                            ui.label(&f.name);
                            size_bytes_label(ui, f.size_bytes, checked.then(|| signal(ui)));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(RichText::new(format!("{}d", f.age_days)).monospace());
                                },
                            );
                            if ui.small_button("Open").on_hover_text("Reveal in Explorer").clicked() {
                                open_in_explorer(&f.path);
                            }
                            let p = f.path.display().to_string();
                            ui.label(RichText::new(&p).weak()).on_hover_text(p);
                            ui.end_row();
                        }
                    });
            });

        action
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) -> LargeAction {
        if !self.confirm_remove {
            return LargeAction::None;
        }
        let Some(report) = &self.report else {
            self.confirm_remove = false;
            return LargeAction::None;
        };
        let count = report
            .files
            .iter()
            .filter(|f| self.selected.contains(&f.path))
            .count();
        let total: u64 = report
            .files
            .iter()
            .filter(|f| self.selected.contains(&f.path))
            .map(|f| f.size_bytes)
            .sum();

        let use_trash = self.use_recycle_bin;
        let (title, verb) = if use_trash {
            ("Move selected files to Recycle Bin?", "Move to Recycle Bin")
        } else {
            ("Permanently delete selected files?", "Delete")
        };

        match confirm_modal(
            ctx,
            "confirm_large_delete",
            460.0,
            title,
            verb,
            |ui| {
                ui.label(format!(
                    "This {} {count} file(s), about {}.",
                    if use_trash { "moves to the Recycle Bin" } else { "permanently deletes" },
                    human_size(total)
                ));
                ui.add_space(4.0);
                if use_trash {
                    ui.label(
                        RichText::new("You can restore them from the Windows Recycle Bin if needed.")
                            .weak(),
                    );
                } else {
                    ui.label(
                        RichText::new("Deleted files do not go to the Recycle Bin.")
                            .color(ui.visuals().warn_fg_color),
                    );
                }
            },
        ) {
            ConfirmAction::Confirm => {
                self.confirm_remove = false;
                LargeAction::Remove
            }
            ConfirmAction::Cancel => {
                self.confirm_remove = false;
                LargeAction::None
            }
            ConfirmAction::None => LargeAction::None,
        }
    }
}
