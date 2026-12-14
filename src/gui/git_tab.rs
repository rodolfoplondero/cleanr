use super::modals::{confirm_modal, ConfirmAction};
use super::theme::{
    feature_banner, headline, open_in_explorer, pick_folder, signal, size_bytes_label, sort_header,
    Col, Sort,
};
use super::treemap::{treemap, TreemapItem};
use crate::cleaner::human_size;
use crate::git::{self, GcOutcome, GitRepo};
use eframe::egui::{self, RichText};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

pub struct GitReport {
    pub root: PathBuf,
    pub git_available: bool,
    pub repos: Vec<GitRepo>,
}

pub fn scan_git_report(root: PathBuf, cancel: &AtomicBool) -> GitReport {
    let git_available = git::git_installed();
    let repos = git::scan_git_repos_cancellable(&root, cancel);
    GitReport {
        root,
        git_available,
        repos,
    }
}

#[derive(Clone, Copy)]
pub struct GcSummary {
    pub reclaimed_bytes: u64,
    pub processed: usize,
    pub skipped: usize,
    pub failed: usize,
}

pub enum GitAction {
    None,
    Scan,
    Compact { aggressive: bool },
}

pub struct GitState {
    pub root: String,
    pub filter: String,
    pub report: Option<GitReport>,
    /// Repo paths ticked for GC.
    pub selected: HashSet<PathBuf>,
    pub aggressive: bool,
    pub confirm_gc: bool,
    pub results: HashMap<PathBuf, GcOutcome>,
    pub summary: Option<GcSummary>,
    pub sort: Sort,
}

impl Default for GitState {
    fn default() -> Self {
        Self {
            root: dirs::home_dir().unwrap_or_default().display().to_string(),
            filter: String::new(),
            report: None,
            selected: HashSet::new(),
            aggressive: false,
            confirm_gc: false,
            results: HashMap::new(),
            summary: None,
            sort: Sort {
                col: Col::Size,
                desc: true,
            },
        }
    }
}

impl GitState {
    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> GitAction {
        let mut action = GitAction::None;

        feature_banner(
            ui,
            "Finds standalone Git repositories and runs `git gc` to pack loose objects, compress refs, and shrink `.git` folders.",
            "Commits, branches, and Git's 2-week prune grace period are preserved. Worktrees, submodules, and busy repos (locks/merge/rebase) are skipped automatically.",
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
                action = GitAction::Scan;
            }
        });
        ui.add_space(4.0);

        let Some(report) = &self.report else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    "Scan a folder for Git repositories to inspect .git sizes and run garbage collection.",
                );
            });
            return action;
        };

        if !report.git_available {
            ui.label(
                RichText::new("git was not found on PATH. Install Git to compact repositories.")
                    .color(ui.visuals().warn_fg_color),
            );
            ui.add_space(4.0);
        }

        if report.repos.is_empty() {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(format!(
                    "No Git repositories found under {}.",
                    report.root.display()
                ));
            });
            return action;
        }

        let total_git: u64 = report.repos.iter().map(|r| r.git_size_bytes).sum();
        let total_loose: u64 = report.repos.iter().map(|r| r.loose_bytes).sum();
        let selected_bytes: u64 = report
            .repos
            .iter()
            .filter(|r| self.selected.contains(&r.path))
            .map(|r| r.git_size_bytes)
            .sum();
        let selected_count = report
            .repos
            .iter()
            .filter(|r| self.selected.contains(&r.path))
            .count();

        headline(
            ui,
            selected_bytes,
            format!("{selected_count} repositories selected to compact"),
            format!(
                "{} in .git across {} repositories ({} loose objects).",
                human_size(total_git),
                report.repos.len(),
                human_size(total_loose)
            ),
        );

        let clicked = treemap(
            ui,
            report
                .repos
                .iter()
                .enumerate()
                .map(|(i, r)| TreemapItem {
                    id: i,
                    name: r.name.clone(),
                    bytes: r.git_size_bytes,
                    flagged: self.selected.contains(&r.path),
                })
                .collect(),
        );
        if let (Some(i), false) = (clicked, busy) {
            let repo = &report.repos[i];
            if repo.busy_reason.is_none() && !self.selected.remove(&repo.path) {
                self.selected.insert(repo.path.clone());
            }
        }
        ui.add_space(2.0);

        ui.horizontal(|ui| {
            ui.label("Select:");
            let mut select = |pred: fn(&GitRepo) -> bool| {
                self.selected = report
                    .repos
                    .iter()
                    .filter(|r| r.busy_reason.is_none() && pred(r))
                    .map(|r| r.path.clone())
                    .collect();
            };
            if ui.add_enabled(!busy, egui::Button::new("All")).clicked() {
                select(|_| true);
            }
            if ui
                .add_enabled(!busy, egui::Button::new("With loose objects"))
                .clicked()
            {
                select(|r| r.loose_bytes > 0 || r.loose_count > 0);
            }
            if ui.add_enabled(!busy, egui::Button::new("None")).clicked() {
                select(|_| false);
            }
            ui.separator();
            ui.label("Filter:");
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .desired_width(140.0)
                    .hint_text("repo name…"),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled(
                    !busy,
                    egui::Checkbox::new(&mut self.aggressive, "Aggressive (--aggressive)"),
                )
                .on_hover_text(
                    "Recalculates delta compression for smaller packs (slower, higher CPU/RAM).",
                );
            });
        });
        ui.add_space(4.0);

        egui::Panel::bottom("git_actions").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{selected_count} selected · {} in .git",
                    human_size(selected_bytes)
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let can_compact = !busy && report.git_available && selected_count > 0;
                    if ui
                        .add_enabled(
                            can_compact,
                            egui::Button::new(RichText::new("Compact selected…").strong()),
                        )
                        .clicked()
                    {
                        self.confirm_gc = true;
                    }
                });
            });
            if let Some(summary) = self.summary {
                ui.label(
                    RichText::new(format!(
                        "Reclaimed {} across {} repositories ({} skipped, {} failed)",
                        human_size(summary.reclaimed_bytes),
                        summary.processed,
                        summary.skipped,
                        summary.failed
                    ))
                    .weak(),
                );
            }
            ui.add_space(6.0);
        });

        let warn = ui.visuals().warn_fg_color;
        let sort = self.sort;
        let query = self.filter.trim().to_lowercase();
        let mut sorted: Vec<&GitRepo> = report
            .repos
            .iter()
            .filter(|r| {
                query.is_empty()
                    || r.name.to_lowercase().contains(&query)
                    || r.path.display().to_string().to_lowercase().contains(&query)
            })
            .collect();
        sorted.sort_by(|a, b| {
            let status_rank = |r: &GitRepo| -> u8 {
                if r.busy_reason.is_some() {
                    2
                } else if r.loose_bytes > 0 {
                    0
                } else {
                    1
                }
            };
            let ord = match sort.col {
                Col::Size => a.git_size_bytes.cmp(&b.git_size_bytes),
                Col::Status => status_rank(a)
                    .cmp(&status_rank(b))
                    .then(b.git_size_bytes.cmp(&a.git_size_bytes)),
                Col::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };
            if sort.desc { ord.reverse() } else { ord }
        });

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("git_repos")
                    .striped(true)
                    .num_columns(7)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        if sort_header(ui, "Repository", Col::Name, self.sort) {
                            self.sort.click(Col::Name);
                        }
                        if sort_header(ui, ".git Size", Col::Size, self.sort) {
                            self.sort.click(Col::Size);
                        }
                        ui.strong("Loose");
                        if sort_header(ui, "Status / Result", Col::Status, self.sort) {
                            self.sort.click(Col::Status);
                        }
                        ui.label("");
                        ui.strong("Path");
                        ui.end_row();

                        for repo in sorted {
                            let is_busy = repo.busy_reason.is_some();
                            let mut checked = !is_busy && self.selected.contains(&repo.path);
                            let resp = ui.add_enabled(
                                !busy && !is_busy,
                                egui::Checkbox::without_text(&mut checked),
                            );
                            if resp.changed() {
                                if checked {
                                    self.selected.insert(repo.path.clone());
                                } else {
                                    self.selected.remove(&repo.path);
                                }
                            }

                            ui.label(&repo.name);
                            size_bytes_label(
                                ui,
                                repo.git_size_bytes,
                                checked.then(|| signal(ui)),
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if repo.loose_bytes > 0 {
                                        ui.label(
                                            RichText::new(human_size(repo.loose_bytes)).monospace(),
                                        );
                                    } else {
                                        ui.label(RichText::new("-").weak().monospace());
                                    }
                                },
                            );

                            if let Some(outcome) = self.results.get(&repo.path) {
                                let text = RichText::new(outcome.describe());
                                ui.label(match outcome {
                                    GcOutcome::Success { .. } => text,
                                    GcOutcome::Skipped { .. } | GcOutcome::Failed { .. } => {
                                        text.color(warn)
                                    }
                                });
                            } else if let Some(reason) = &repo.busy_reason {
                                ui.label(RichText::new(format!("busy ({reason})")).color(warn));
                            } else {
                                ui.label(RichText::new("ready").weak());
                            }

                            if ui.small_button("Open").on_hover_text("Open folder in Explorer").clicked() {
                                open_in_explorer(&repo.path);
                            }
                            let path_str = repo.path.display().to_string();
                            ui.label(RichText::new(&path_str).weak())
                                .on_hover_text(path_str);
                            ui.end_row();
                        }
                    });
            });

        action
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) -> GitAction {
        if !self.confirm_gc {
            return GitAction::None;
        }
        let Some(report) = &self.report else {
            self.confirm_gc = false;
            return GitAction::None;
        };
        let count = report
            .repos
            .iter()
            .filter(|r| self.selected.contains(&r.path) && r.busy_reason.is_none())
            .count();
        let total: u64 = report
            .repos
            .iter()
            .filter(|r| self.selected.contains(&r.path) && r.busy_reason.is_none())
            .map(|r| r.git_size_bytes)
            .sum();
        let aggressive = self.aggressive;
        let cmd_label = if aggressive {
            "git gc --aggressive"
        } else {
            "git gc"
        };

        match confirm_modal(
            ctx,
            "confirm_git_gc",
            460.0,
            "Compact Git repositories?",
            "Compact",
            |ui| {
                ui.label(format!(
                    "This runs `{cmd_label}` on {count} repository(ies) ({} currently in .git).",
                    human_size(total)
                ));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Commits and branches are preserved, along with Git's default 2-week \
                         prune grace period. Repositories with active locks or merges/rebases \
                         are skipped automatically.",
                    )
                    .weak(),
                );
                if aggressive {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Aggressive mode recalculates all delta compression and can take \
                             several minutes on large repositories.",
                        )
                        .color(ui.visuals().warn_fg_color),
                    );
                }
            },
        ) {
            ConfirmAction::Confirm => {
                self.confirm_gc = false;
                GitAction::Compact { aggressive }
            }
            ConfirmAction::Cancel => {
                self.confirm_gc = false;
                GitAction::None
            }
            ConfirmAction::None => GitAction::None,
        }
    }
}
