use super::modals::{confirm_modal, open_apps_modal, ConfirmAction, OpenAppsModalAction};
use super::theme::{
    feature_banner, headline, paths_label, signal, size_bytes_label, sort_header, Col, Sort,
};
use super::treemap::{treemap, TreemapItem};
use crate::cleaner::{human_size, running_processes, OpenAppAction, Target};
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;

pub struct TargetRow {
    pub target: &'static Target,
    pub detected: bool,
    pub size_bytes: u64,
    pub paths: Vec<PathBuf>,
    pub selected: bool,
    pub result: Option<String>,
}

impl TargetRow {
    pub fn default_selected(target: &'static Target, detected: bool) -> bool {
        detected && target.in_all && target.report_only.is_none()
    }
}

/// A target the user is about to clean whose files an open app is using.
pub struct OpenAppChoice {
    pub target: &'static Target,
    pub apps: Vec<&'static str>,
    pub action: OpenAppAction,
}

/// Selected targets with apps open right now, defaulting each to asking the app to close.
pub fn open_app_choices(targets: &[&'static Target]) -> Vec<OpenAppChoice> {
    let running = running_processes();
    targets
        .iter()
        .filter_map(|t| {
            let apps = t.open_apps(&running);
            (!apps.is_empty()).then_some(OpenAppChoice {
                target: t,
                apps,
                action: OpenAppAction::Close,
            })
        })
        .collect()
}

#[derive(Clone, Copy)]
pub struct CleanSummary {
    pub bytes: u64,
    pub skipped: u64,
    pub forced: bool,
}

pub enum CachesAction {
    None,
    Scan,
    DryRun,
    Clean(Vec<OpenAppChoice>),
}

pub struct CachesState {
    pub rows: Vec<TargetRow>,
    pub sort: Sort,
    pub filter: String,
    pub confirm_clean: bool,
    /// Set after the delete confirmation when some targets' apps are open: what to do about each.
    pub open_apps: Option<Vec<OpenAppChoice>>,
    pub clean_summary: Option<CleanSummary>,
}

impl Default for CachesState {
    fn default() -> Self {
        Self {
            rows: vec![],
            sort: Sort {
                col: Col::Size,
                desc: true,
            },
            filter: String::new(),
            confirm_clean: false,
            open_apps: None,
            clean_summary: None,
        }
    }
}

fn target_name(row: &TargetRow) -> RichText {
    let name = RichText::new(row.target.name);
    if row.detected { name } else { name.weak() }
}

fn target_size_label(ui: &mut egui::Ui, row: &TargetRow, accent: Option<Color32>) {
    if row.detected {
        size_bytes_label(ui, row.size_bytes, accent);
    } else {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("not found").weak());
        });
    }
}

impl CachesState {
    pub fn selected_targets(&self) -> Vec<&'static Target> {
        self.rows
            .iter()
            .filter(|r| r.selected)
            .map(|r| r.target)
            .collect()
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, busy: bool) -> bool {
        let mut scan_clicked = false;
        ui.horizontal(|ui| {
            let label = if self.rows.is_empty() { "Scan" } else { "Rescan" };
            if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                scan_clicked = true;
            }
            ui.separator();
            ui.label("Select:");
            if ui.add_enabled(!busy, egui::Button::new("Defaults")).clicked() {
                for r in &mut self.rows {
                    r.selected = TargetRow::default_selected(r.target, r.detected);
                }
            }
            if ui.add_enabled(!busy, egui::Button::new("None")).clicked() {
                for r in &mut self.rows {
                    r.selected = false;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .desired_width(160.0)
                        .hint_text("filter target…"),
                );
                ui.label("Filter:");
            });
        });
        scan_clicked
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> CachesAction {
        feature_banner(
            ui,
            "Measures and clears caches from browsers, IDEs, package managers, desktop apps, and Windows temp folders.",
            "Defaults are safe to delete and recreated on demand. Opt-in targets (Docker, WinSxS, Maven, Playwright, etc.) stay unchecked; open apps are prompted or skipped.",
        );

        if self.rows.is_empty() {
            let scan = self.toolbar(ui, busy);
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label("Click Scan to measure every known cache and temp folder.");
            });
            return if scan {
                CachesAction::Scan
            } else {
                CachesAction::None
            };
        }

        let deletable = |r: &&TargetRow| r.detected && r.target.report_only.is_none();
        let found_bytes: u64 = self.rows.iter().filter(deletable).map(|r| r.size_bytes).sum();
        let found_count = self.rows.iter().filter(deletable).count();
        let selected_bytes: u64 = self
            .rows
            .iter()
            .filter(|r| r.selected)
            .map(|r| r.size_bytes)
            .sum();
        let selected_count = self.rows.iter().filter(|r| r.selected).count();

        headline(
            ui,
            selected_bytes,
            format!("{selected_count} of {found_count} targets selected to delete"),
            format!(
                "{} found in total. Manual-only items are not counted.",
                human_size(found_bytes)
            ),
        );
        let clicked = treemap(
            ui,
            self.rows
                .iter()
                .enumerate()
                .filter(|(_, r)| deletable(r))
                .map(|(i, r)| TreemapItem {
                    id: i,
                    name: r.target.name.to_string(),
                    bytes: r.size_bytes,
                    flagged: r.selected,
                })
                .collect(),
        );
        if let (Some(i), false) = (clicked, busy) {
            self.rows[i].selected = !self.rows[i].selected;
        }
        ui.add_space(2.0);
        let mut action = if self.toolbar(ui, busy) {
            CachesAction::Scan
        } else {
            CachesAction::None
        };
        ui.add_space(4.0);

        egui::Panel::bottom("caches_actions").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{selected_count} selected · {}",
                    human_size(selected_bytes)
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_act = !busy && selected_count > 0;
                    if ui
                        .add_enabled(
                            can_act,
                            egui::Button::new(RichText::new("Clean selected…").strong()),
                        )
                        .clicked()
                    {
                        self.confirm_clean = true;
                    }
                    if ui.add_enabled(can_act, egui::Button::new("Dry run")).clicked() {
                        action = CachesAction::DryRun;
                    }
                });
            });
            if let Some(summary) = self.clean_summary {
                let text = if summary.forced {
                    format!(
                        "Reclaimed {} ({} files skipped, in use)",
                        human_size(summary.bytes),
                        summary.skipped
                    )
                } else {
                    format!("Dry-run: {} would be reclaimed", human_size(summary.bytes))
                };
                ui.label(RichText::new(text).weak());
            }
            ui.add_space(6.0);
        });

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("targets")
                    .striped(true)
                    .num_columns(5)
                    .spacing([16.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("");
                        if sort_header(ui, "Target", Col::Name, self.sort) {
                            self.sort.click(Col::Name);
                        }
                        if sort_header(ui, "Size", Col::Size, self.sort) {
                            self.sort.click(Col::Size);
                        }
                        ui.strong("Result");
                        ui.strong("Path");
                        ui.end_row();

                        let sort = self.sort;
                        let query = self.filter.trim().to_lowercase();
                        let mut order: Vec<usize> = (0..self.rows.len())
                            .filter(|&i| {
                                self.rows[i].target.report_only.is_none()
                                    && (query.is_empty()
                                        || self.rows[i]
                                            .target
                                            .name
                                            .to_lowercase()
                                            .contains(&query))
                            })
                            .collect();
                        order.sort_by(|&a, &b| {
                            let (ra, rb) = (&self.rows[a], &self.rows[b]);
                            let ord = match sort.col {
                                Col::Size => ra.size_bytes.cmp(&rb.size_bytes),
                                _ => ra
                                    .target
                                    .name
                                    .to_lowercase()
                                    .cmp(&rb.target.name.to_lowercase()),
                            };
                            if sort.desc { ord.reverse() } else { ord }
                        });

                        for i in order {
                            let row = &mut self.rows[i];
                            ui.add_enabled(
                                row.detected && !busy,
                                egui::Checkbox::without_text(&mut row.selected),
                            );

                            let name_resp = ui.label(target_name(row));
                            if !row.target.in_all {
                                name_resp.on_hover_text("Opt-in: not included in --all / defaults.");
                            }

                            target_size_label(ui, row, row.selected.then(|| signal(ui)));
                            ui.label(row.result.as_deref().unwrap_or(""));
                            paths_label(ui, &row.paths);
                            ui.end_row();
                        }
                    });

                // Targets cleanr only measures: they need their own tool or a manual step to free space.
                ui.add_space(12.0);
                ui.separator();
                ui.strong("Remove manually (needs a dedicated command)");
                ui.label(
                    RichText::new("cleanr only measures these; it never deletes them.").weak(),
                );
                ui.add_space(4.0);
                egui::Grid::new("manual_targets")
                    .striped(true)
                    .num_columns(4)
                    .spacing([16.0, 6.0])
                    .show(ui, |ui| {
                        ui.strong("Target");
                        ui.strong("Size");
                        ui.strong("How to remove");
                        ui.strong("Path");
                        ui.end_row();

                        for row in self.rows.iter().filter(|r| r.target.report_only.is_some()) {
                            ui.label(target_name(row));
                            target_size_label(ui, row, None);
                            ui.label(row.target.report_only.unwrap_or(""));
                            paths_label(ui, &row.paths);
                            ui.end_row();
                        }
                    });
            });

        action
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) -> CachesAction {
        if self.confirm_clean {
            let selected: Vec<&TargetRow> = self.rows.iter().filter(|r| r.selected).collect();
            let total: u64 = selected.iter().map(|r| r.size_bytes).sum();
            let names: Vec<&str> = selected.iter().map(|r| r.target.name).collect();
            let has_opt_in = selected.iter().any(|r| !r.target.in_all);
            let count = selected.len();

            match confirm_modal(
                ctx,
                "confirm_clean",
                420.0,
                "Delete cache files?",
                "Delete",
                |ui| {
                    ui.label(format!(
                        "This permanently deletes about {} from {count} target(s). It cannot be undone.",
                        human_size(total),
                    ));
                    ui.add_space(4.0);
                    ui.label(RichText::new(names.join(", ")).weak());
                    if has_opt_in {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Includes opt-in targets that hold more than plain cache.")
                                .color(ui.visuals().warn_fg_color),
                        );
                    }
                },
            ) {
                ConfirmAction::Confirm => {
                    self.confirm_clean = false;
                    let open = open_app_choices(&self.selected_targets());
                    if open.is_empty() {
                        return CachesAction::Clean(open);
                    }
                    self.open_apps = Some(open);
                }
                ConfirmAction::Cancel => self.confirm_clean = false,
                ConfirmAction::None => {}
            }
        }

        if let Some(choices) = &mut self.open_apps {
            match open_apps_modal(ctx, choices) {
                OpenAppsModalAction::Continue => {
                    let open = self.open_apps.take().unwrap_or_default();
                    return CachesAction::Clean(open);
                }
                OpenAppsModalAction::Recheck => {
                    let old = self.open_apps.take().unwrap_or_default();
                    let mut fresh = open_app_choices(&self.selected_targets());
                    // Keep the choices already made for targets that still have apps open.
                    for c in &mut fresh {
                        if let Some(prev) = old.iter().find(|o| o.target.name == c.target.name) {
                            c.action = prev.action;
                        }
                    }
                    if fresh.is_empty() {
                        return CachesAction::Clean(fresh);
                    }
                    self.open_apps = Some(fresh);
                }
                OpenAppsModalAction::Cancel => self.open_apps = None,
                OpenAppsModalAction::None => {}
            }
        }

        CachesAction::None
    }
}
