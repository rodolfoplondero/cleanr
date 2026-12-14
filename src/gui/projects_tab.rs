use super::modals::{confirm_modal, ConfirmAction};
use super::theme::{
    feature_banner, headline, open_in_explorer, pick_folder, signal, size_bytes_label, sort_header,
    Col, Sort,
};
use super::treemap::{treemap, TreemapItem};
use crate::cleaner::human_size;
use crate::projects::{self, ProjectArtifact};
use eframe::egui::{self, RichText};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

pub struct ProjectsReport {
    pub root: PathBuf,
    pub artifacts: Vec<ProjectArtifact>,
}

pub fn scan_projects_report(root: PathBuf, cancel: &AtomicBool) -> ProjectsReport {
    let artifacts = projects::scan_project_artifacts_cancellable(&root, cancel);
    ProjectsReport { root, artifacts }
}

#[derive(Clone, Copy)]
pub struct ProjectsRemoveSummary {
    pub bytes: u64,
    pub skipped: u64,
    pub count: usize,
}

pub enum ProjectsAction {
    None,
    Scan,
    Remove,
}

pub struct ProjectsState {
    pub root: String,
    pub filter: String,
    pub report: Option<ProjectsReport>,
    pub min_days: u64,
    pub selected: HashSet<PathBuf>,
    pub confirm_remove: bool,
    pub summary: Option<ProjectsRemoveSummary>,
    pub sort: Sort,
}

impl Default for ProjectsState {
    fn default() -> Self {
        Self {
            root: dirs::home_dir().unwrap_or_default().display().to_string(),
            filter: String::new(),
            report: None,
            min_days: 30,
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

impl ProjectsState {
    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> ProjectsAction {
        let mut action = ProjectsAction::None;

        feature_banner(
            ui,
            "Locates heavy build and dependency folders (node_modules, target, .venv, bin/obj, .next, __pycache__, .terraform) per project.",
            "Filter by inactivity (>7d, >30d, >90d) to clean idle projects without touching active work. Removed folders are recreated on the next install or build.",
        );

        ui.horizontal(|ui| {
            ui.label("Root folder:");
            ui.add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut self.root).desired_width(380.0),
            );
            if ui.add_enabled(!busy, egui::Button::new("Browse…")).clicked() {
                if let Some(dir) = pick_folder(&self.root) {
                    self.root = dir;
                }
            }
            if ui.add_enabled(!busy, egui::Button::new("Scan")).clicked() {
                action = ProjectsAction::Scan;
            }
        });
        ui.add_space(4.0);

        let Some(report) = &self.report else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    "Scan for stale project folders (node_modules, target, .venv, bin/obj, .next, __pycache__, .terraform).",
                );
            });
            return action;
        };

        let visible: Vec<(usize, &ProjectArtifact)> = report
            .artifacts
            .iter()
            .enumerate()
            .filter(|(_, a)| a.days_inactive >= self.min_days)
            .collect();

        // Keep selection in sync with inactivity filter so hidden items aren't deleted.
        let visible_paths: HashSet<&PathBuf> = visible.iter().map(|(_, a)| &a.path).collect();
        self.selected.retain(|p| visible_paths.contains(p));

        let visible_bytes: u64 = visible.iter().map(|(_, a)| a.size_bytes).sum();
        let selected_bytes: u64 = visible
            .iter()
            .filter(|(_, a)| self.selected.contains(&a.path))
            .map(|(_, a)| a.size_bytes)
            .sum();
        let selected_count = visible
            .iter()
            .filter(|(_, a)| self.selected.contains(&a.path))
            .count();

        headline(
            ui,
            selected_bytes,
            format!("{selected_count} project folders selected to remove"),
            format!(
                "{} shown across {} artifact(s) under {} (inactive >= {}d).",
                human_size(visible_bytes),
                visible.len(),
                report.root.display(),
                self.min_days
            ),
        );

        let clicked = treemap(
            ui,
            visible
                .iter()
                .map(|&(i, a)| TreemapItem {
                    id: i,
                    name: format!("{}/{}", a.project_name, a.kind),
                    bytes: a.size_bytes,
                    flagged: self.selected.contains(&a.path),
                })
                .collect(),
        );
        if let (Some(i), false) = (clicked, busy) {
            let path = &report.artifacts[i].path;
            if !self.selected.remove(path) {
                self.selected.insert(path.clone());
            }
        }
        ui.add_space(2.0);

        ui.horizontal(|ui| {
            ui.label("Select:");
            if ui.add_enabled(!busy, egui::Button::new("All shown")).clicked() {
                self.selected = visible.iter().map(|(_, a)| a.path.clone()).collect();
            }
            if ui.add_enabled(!busy, egui::Button::new("None")).clicked() {
                self.selected.clear();
            }
            ui.separator();
            ui.label("Filter:");
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .desired_width(140.0)
                    .hint_text("project or kind…"),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.selectable_value(&mut self.min_days, 90, "> 90d");
                ui.selectable_value(&mut self.min_days, 30, "> 30d");
                ui.selectable_value(&mut self.min_days, 7, "> 7d");
                ui.selectable_value(&mut self.min_days, 0, "All");
                ui.label("Inactive:");
            });
        });
        ui.add_space(4.0);

        egui::Panel::bottom("projects_actions").show(ui, |ui| {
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
                            egui::Button::new(RichText::new("Remove selected…").strong()),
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
                        "Removed {} across {} folder(s) ({} files skipped in use)",
                        human_size(s.bytes),
                        s.count,
                        s.skipped
                    ))
                    .weak(),
                );
            }
            ui.add_space(6.0);
        });

        let sort = self.sort;
        let query = self.filter.trim().to_lowercase();
        let mut sorted: Vec<&ProjectArtifact> = visible
            .iter()
            .map(|(_, a)| *a)
            .filter(|a| {
                query.is_empty()
                    || a.project_name.to_lowercase().contains(&query)
                    || a.kind.to_lowercase().contains(&query)
            })
            .collect();
        sorted.sort_by(|a, b| {
            let ord = match sort.col {
                Col::Size => a.size_bytes.cmp(&b.size_bytes),
                Col::Status => a
                    .days_inactive
                    .cmp(&b.days_inactive)
                    .then(a.size_bytes.cmp(&b.size_bytes)),
                Col::Name => a
                    .project_name
                    .to_lowercase()
                    .cmp(&b.project_name.to_lowercase()),
            };
            if sort.desc { ord.reverse() } else { ord }
        });

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("projects_grid")
                    .striped(true)
                    .num_columns(7)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        if sort_header(ui, "Project", Col::Name, self.sort) {
                            self.sort.click(Col::Name);
                        }
                        ui.strong("Kind");
                        if sort_header(ui, "Size", Col::Size, self.sort) {
                            self.sort.click(Col::Size);
                        }
                        if sort_header(ui, "Inactive", Col::Status, self.sort) {
                            self.sort.click(Col::Status);
                        }
                        ui.label("");
                        ui.strong("Path");
                        ui.end_row();

                        for a in sorted {
                            let mut checked = self.selected.contains(&a.path);
                            if ui
                                .add_enabled(!busy, egui::Checkbox::without_text(&mut checked))
                                .changed()
                            {
                                if checked {
                                    self.selected.insert(a.path.clone());
                                } else {
                                    self.selected.remove(&a.path);
                                }
                            }
                            ui.label(&a.project_name);
                            ui.label(RichText::new(a.kind).weak());
                            size_bytes_label(ui, a.size_bytes, checked.then(|| signal(ui)));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(RichText::new(format!("{}d", a.days_inactive)).monospace());
                                },
                            );
                            if ui.small_button("Open").on_hover_text("Open folder in Explorer").clicked() {
                                open_in_explorer(&a.path);
                            }
                            let p = a.path.display().to_string();
                            ui.label(RichText::new(&p).weak()).on_hover_text(p);
                            ui.end_row();
                        }
                    });
            });

        action
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) -> ProjectsAction {
        if !self.confirm_remove {
            return ProjectsAction::None;
        }
        let Some(report) = &self.report else {
            self.confirm_remove = false;
            return ProjectsAction::None;
        };
        let count = report
            .artifacts
            .iter()
            .filter(|a| self.selected.contains(&a.path))
            .count();
        let total: u64 = report
            .artifacts
            .iter()
            .filter(|a| self.selected.contains(&a.path))
            .map(|a| a.size_bytes)
            .sum();

        match confirm_modal(
            ctx,
            "confirm_projects_remove",
            460.0,
            "Remove project artifact folders?",
            "Remove",
            |ui| {
                ui.label(format!(
                    "This deletes {count} folder(s), about {}.",
                    human_size(total)
                ));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Build outputs and dependency folders are recreated on the next build \
                         or install (`npm install`, `cargo build`, `uv sync`, etc.).",
                    )
                    .weak(),
                );
            },
        ) {
            ConfirmAction::Confirm => {
                self.confirm_remove = false;
                ProjectsAction::Remove
            }
            ConfirmAction::Cancel => {
                self.confirm_remove = false;
                ProjectsAction::None
            }
            ConfirmAction::None => ProjectsAction::None,
        }
    }
}
