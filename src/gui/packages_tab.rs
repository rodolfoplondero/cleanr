use super::modals::{confirm_modal, ConfirmAction};
use super::theme::{
    feature_banner, headline, pick_folder, signal, size_bytes_label, sort_header, Col, Sort,
};
use super::treemap::{treemap, TreemapItem};
use crate::cleaner::human_size;
use crate::packages::{self, CacheUsageStatus, CachedPackage, PackageUsage};
use eframe::egui::{self, RichText};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

pub struct PackageReport {
    pub root: PathBuf,
    pub usages: Vec<PackageUsage>,
    pub nuget_dir: PathBuf,
    /// `None` when no `.nuget\packages` cache exists.
    pub cache: Option<Vec<(CachedPackage, CacheUsageStatus)>>,
}

pub fn scan_package_report(root: PathBuf, cancel: &AtomicBool) -> PackageReport {
    let usages = packages::scan_packages_cancellable(&root, cancel);
    let nuget_dir = dirs::home_dir()
        .unwrap_or_default()
        .join(".nuget")
        .join("packages");
    let cache = nuget_dir.exists().then(|| {
        let used_index = packages::used_version_index(&usages);
        let mut cached = packages::scan_nuget_cache(&nuget_dir);
        cached.sort_by_key(|p| std::cmp::Reverse(p.size_bytes));
        cached
            .into_iter()
            .map(|p| {
                let status = packages::cache_status(&p, &used_index);
                (p, status)
            })
            .collect()
    });
    PackageReport {
        root,
        usages,
        nuget_dir,
        cache,
    }
}

#[derive(Clone, Copy)]
pub struct RemoveSummary {
    pub bytes: u64,
    pub skipped: u64,
}

pub enum PackagesAction {
    None,
    Scan,
    Remove,
}

pub struct PackagesState {
    pub root: String,
    pub filter: String,
    pub report: Option<PackageReport>,
    pub only_reclaimable: bool,
    /// Ids of cached NuGet packages ticked for removal.
    pub selected: HashSet<String>,
    pub confirm_remove: bool,
    pub remove_summary: Option<RemoveSummary>,
    pub sort: Sort,
}

impl Default for PackagesState {
    fn default() -> Self {
        Self {
            root: dirs::home_dir().unwrap_or_default().display().to_string(),
            filter: String::new(),
            report: None,
            only_reclaimable: false,
            selected: HashSet::new(),
            confirm_remove: false,
            remove_summary: None,
            sort: Sort {
                col: Col::Size,
                desc: true,
            },
        }
    }
}

impl PackagesState {
    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> PackagesAction {
        let mut action = PackagesAction::None;

        feature_banner(
            ui,
            "Scans a folder for UiPath project.json manifests and audits your local NuGet cache (~/.nuget/packages).",
            "Unused packages are not referenced by any scanned project; stale means another version is pinned. Removed packages re-download automatically on restore.",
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
                action = PackagesAction::Scan;
            }
        });
        ui.add_space(4.0);

        let Some(report) = &self.report else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label("Scan a folder for UiPath project.json files and audit the NuGet cache.");
            });
            return action;
        };

        let Some(cache) = &report.cache else {
            ui.label(format!(
                "No .nuget\\packages cache found at {}.",
                report.nuget_dir.display()
            ));
            return action;
        };

        // Keep selection in sync with the filter so hidden `Used` packages can't be removed.
        if self.only_reclaimable {
            let used_ids: HashSet<&str> = cache
                .iter()
                .filter(|(_, s)| matches!(s, CacheUsageStatus::Used))
                .map(|(p, _)| p.id.as_str())
                .collect();
            self.selected.retain(|id| !used_ids.contains(id.as_str()));
        }

        let visible: Vec<(usize, &(CachedPackage, CacheUsageStatus))> = cache
            .iter()
            .enumerate()
            .filter(|(_, (_, s))| !self.only_reclaimable || !matches!(s, CacheUsageStatus::Used))
            .collect();

        let visible_bytes: u64 = visible.iter().map(|(_, (p, _))| p.size_bytes).sum();
        let selected_bytes: u64 = visible
            .iter()
            .filter(|(_, (p, _))| self.selected.contains(&p.id))
            .map(|(_, (p, _))| p.size_bytes)
            .sum();
        let selected_count = visible
            .iter()
            .filter(|(_, (p, _))| self.selected.contains(&p.id))
            .count();

        let (unused_count, unused_bytes) = cache
            .iter()
            .filter(|(_, s)| matches!(s, CacheUsageStatus::Unused))
            .fold((0, 0u64), |(n, b), (p, _)| (n + 1, b + p.size_bytes));

        let detail = if self.only_reclaimable {
            format!(
                "{} shown across {} unused/stale packages ({unused_count} unused, {} reclaimable).",
                human_size(visible_bytes),
                visible.len(),
                human_size(unused_bytes)
            )
        } else {
            format!(
                "{} cached across {} packages ({unused_count} unused, {} reclaimable).",
                human_size(visible_bytes),
                visible.len(),
                human_size(unused_bytes)
            )
        };

        headline(
            ui,
            selected_bytes,
            format!("{selected_count} packages selected to remove"),
            detail,
        );

        let clicked = treemap(
            ui,
            visible
                .iter()
                .map(|&(i, (p, _))| TreemapItem {
                    id: i,
                    name: p.id.clone(),
                    bytes: p.size_bytes,
                    flagged: self.selected.contains(&p.id),
                })
                .collect(),
        );
        if let (Some(i), false) = (clicked, busy) {
            let id = &cache[i].0.id;
            if !self.selected.remove(id) {
                self.selected.insert(id.clone());
            }
        }
        ui.add_space(2.0);

        ui.horizontal(|ui| {
            ui.label("Select:");
            let mut select = |pred: fn(&CacheUsageStatus) -> bool| {
                self.selected = cache
                    .iter()
                    .filter(|(_, s)| pred(s))
                    .map(|(p, _)| p.id.clone())
                    .collect();
            };
            if ui.add_enabled(!busy, egui::Button::new("Unused")).clicked() {
                select(|s| matches!(s, CacheUsageStatus::Unused));
            }
            if ui
                .add_enabled(!busy, egui::Button::new("Unused + stale"))
                .clicked()
            {
                select(|s| !matches!(s, CacheUsageStatus::Used));
            }
            if ui.add_enabled(!busy, egui::Button::new("None")).clicked() {
                select(|_| false);
            }
            ui.separator();
            ui.label("Filter:");
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .desired_width(150.0)
                    .hint_text("package id…"),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.only_reclaimable, "Only unused / stale");
            });
        });
        ui.add_space(4.0);

        egui::Panel::bottom("packages_actions").show(ui, |ui| {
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
            if let Some(summary) = self.remove_summary {
                ui.label(
                    RichText::new(format!(
                        "Removed {} ({} files skipped, in use)",
                        human_size(summary.bytes),
                        summary.skipped
                    ))
                    .weak(),
                );
            }
            ui.add_space(6.0);
        });

        let warn = ui.visuals().warn_fg_color;
        let plain = ui.visuals().text_color();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("nuget_cache")
                    .striped(true)
                    .num_columns(5)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("");
                        if sort_header(ui, "Package", Col::Name, self.sort) {
                            self.sort.click(Col::Name);
                        }
                        if sort_header(ui, "Size", Col::Size, self.sort) {
                            self.sort.click(Col::Size);
                        }
                        if sort_header(ui, "Status", Col::Status, self.sort) {
                            self.sort.click(Col::Status);
                        }
                        ui.strong("Versions cached");
                        ui.end_row();

                        let sort = self.sort;
                        let rank = |s: &CacheUsageStatus| match s {
                            CacheUsageStatus::Unused => 0,
                            CacheUsageStatus::StaleVersion => 1,
                            CacheUsageStatus::Used => 2,
                        };
                        let query = self.filter.trim().to_lowercase();
                        let mut sorted: Vec<&(CachedPackage, CacheUsageStatus)> = visible
                            .iter()
                            .map(|(_, item)| *item)
                            .filter(|(p, _)| {
                                query.is_empty() || p.id.to_lowercase().contains(&query)
                            })
                            .collect();
                        sorted.sort_by(|a, b| {
                            let ord = match sort.col {
                                Col::Size => a.0.size_bytes.cmp(&b.0.size_bytes),
                                Col::Status => rank(&a.1)
                                    .cmp(&rank(&b.1))
                                    .then(b.0.size_bytes.cmp(&a.0.size_bytes)),
                                Col::Name => a.0.id.to_lowercase().cmp(&b.0.id.to_lowercase()),
                            };
                            if sort.desc { ord.reverse() } else { ord }
                        });

                        for (pkg, status) in sorted {
                            let (label, color) = match status {
                                CacheUsageStatus::Used => ("used", None),
                                CacheUsageStatus::StaleVersion => ("stale", Some(plain)),
                                CacheUsageStatus::Unused => ("unused", Some(warn)),
                            };
                            let mut checked = self.selected.contains(&pkg.id);
                            let resp =
                                ui.add_enabled(!busy, egui::Checkbox::without_text(&mut checked));
                            if resp.changed() {
                                if checked {
                                    self.selected.insert(pkg.id.clone());
                                } else {
                                    self.selected.remove(&pkg.id);
                                }
                            }
                            ui.label(&pkg.id);
                            size_bytes_label(ui, pkg.size_bytes, checked.then(|| signal(ui)));
                            let text = RichText::new(label);
                            ui.label(match color {
                                Some(c) => text.color(c),
                                None => text.weak(),
                            });
                            ui.label(pkg.versions.join(", "));
                            ui.end_row();
                        }
                    });

                ui.add_space(12.0);
                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "NuGet cache: {} · 'stale' = package used, but not the cached version.",
                        report.nuget_dir.display()
                    ))
                    .weak(),
                );
                ui.add_space(4.0);
                egui::CollapsingHeader::new(
                    RichText::new(format!(
                        "Project dependencies — {} distinct packages under {}",
                        report.usages.len(),
                        report.root.display()
                    ))
                    .strong(),
                )
                .default_open(false)
                .show(ui, |ui| {
                    if report.usages.is_empty() {
                        ui.label("No UiPath project.json dependencies found.");
                    }
                    for u in &report.usages {
                        egui::CollapsingHeader::new(format!(
                            "{}  ({} projects)",
                            u.name,
                            u.projects.len()
                        ))
                        .id_salt(&u.name)
                        .show(ui, |ui| {
                            let mut versions: Vec<(&String, &u32)> =
                                u.version_counts.iter().collect();
                            versions.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
                            egui::Grid::new(("versions", &u.name))
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.strong("Version");
                                    ui.strong("Projects");
                                    ui.end_row();
                                    for (v, c) in versions {
                                        ui.label(v);
                                        ui.label(c.to_string());
                                        ui.end_row();
                                    }
                                });
                            egui::CollapsingHeader::new("Projects")
                                .id_salt(("projects", &u.name))
                                .show(ui, |ui| {
                                    for p in &u.projects {
                                        ui.label(RichText::new(p.display().to_string()).weak());
                                    }
                                });
                        });
                    }
                });
            });

        action
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) -> PackagesAction {
        if !self.confirm_remove {
            return PackagesAction::None;
        }
        let Some(cache) = self.report.as_ref().and_then(|r| r.cache.as_ref()) else {
            self.confirm_remove = false;
            return PackagesAction::None;
        };
        let selected: Vec<&(CachedPackage, CacheUsageStatus)> = cache
            .iter()
            .filter(|(p, _)| self.selected.contains(&p.id))
            .collect();
        let total: u64 = selected.iter().map(|(p, _)| p.size_bytes).sum();
        let includes_used = selected
            .iter()
            .any(|(_, s)| matches!(s, CacheUsageStatus::Used));
        let count = selected.len();

        match confirm_modal(
            ctx,
            "confirm_pkg_remove",
            460.0,
            "Remove cached packages?",
            "Remove",
            |ui| {
                ui.label(format!(
                    "This deletes every cached version of {count} package(s), about {}, from the NuGet cache.",
                    human_size(total)
                ));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Packages are downloaded again on the next restore. Projects outside the \
                         scanned folder, or non-UiPath .NET projects, may still use them.",
                    )
                    .weak(),
                );
                if includes_used {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Includes packages that scanned projects use right now.")
                            .color(ui.visuals().warn_fg_color),
                    );
                }
            },
        ) {
            ConfirmAction::Confirm => {
                self.confirm_remove = false;
                PackagesAction::Remove
            }
            ConfirmAction::Cancel => {
                self.confirm_remove = false;
                PackagesAction::None
            }
            ConfirmAction::None => PackagesAction::None,
        }
    }
}
