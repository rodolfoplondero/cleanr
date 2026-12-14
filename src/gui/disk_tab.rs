use super::modals::{confirm_modal, ConfirmAction};
use super::theme::{feature_banner, pick_file, pick_folder, signal, size_bytes_label};
use crate::cleaner::human_size;
use crate::disk::{self, DiskOutcome, VhdxInfo};
use eframe::egui::{self, RichText};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub struct VhdxReport {
    pub is_admin: bool,
    pub disks: Vec<VhdxInfo>,
}

pub fn scan_vhdx_report() -> VhdxReport {
    VhdxReport {
        is_admin: disk::is_admin(),
        disks: disk::scan_vhdx(),
    }
}

pub struct NtfsMeasurement {
    pub path: PathBuf,
    pub logical_bytes: u64,
    pub on_disk_bytes: u64,
}

pub enum DiskAction {
    None,
    ScanVhdx,
    CompactVhdx,
    MeasureNtfs,
    CompactNtfs { uncompact: bool },
}

pub struct DiskState {
    pub vhdx_report: Option<VhdxReport>,
    pub vhdx_selected: HashSet<PathBuf>,
    pub vhdx_results: HashMap<PathBuf, DiskOutcome>,
    pub confirm_vhdx: bool,

    pub ntfs_path: String,
    pub ntfs_measurement: Option<NtfsMeasurement>,
    pub ntfs_result: Option<DiskOutcome>,
}

impl Default for DiskState {
    fn default() -> Self {
        Self {
            vhdx_report: None,
            vhdx_selected: HashSet::new(),
            vhdx_results: HashMap::new(),
            confirm_vhdx: false,
            ntfs_path: String::new(),
            ntfs_measurement: None,
            ntfs_result: None,
        }
    }
}

impl DiskState {
    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> DiskAction {
        let mut action = DiskAction::None;
        let warn = ui.visuals().warn_fg_color;

        feature_banner(
            ui,
            "Reclaims space at the disk and filesystem level: compacts WSL2/Docker .vhdx disks and applies transparent NTFS LZX compression.",
            "VHDX compaction requires Administrator privileges and briefly stops WSL/Docker. NTFS compression never deletes files — apps read them normally.",
        );

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // --- Section 1: VHDX Compaction ---
                ui.horizontal(|ui| {
                    ui.heading("WSL2 / Docker Virtual Disks (.vhdx)");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(!busy, egui::Button::new("Scan VHDX")).clicked() {
                            action = DiskAction::ScanVhdx;
                        }
                    });
                });
                ui.label(
                    RichText::new(
                        "Virtual disks grow as you install packages/images and never shrink automatically. \
                         Compacting runs `wsl --shutdown` and `diskpart compact vdisk` (requires Administrator).",
                    )
                    .weak(),
                );
                ui.add_space(6.0);

                if let Some(report) = &self.vhdx_report {
                    if !report.is_admin {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(
                                    "Running without Administrator privileges — restart as admin to compact .vhdx disks.",
                                )
                                .color(warn),
                            );
                            if ui
                                .add_enabled(!busy, egui::Button::new("Restart as Administrator"))
                                .clicked()
                                && disk::relaunch_as_admin()
                            {
                                std::process::exit(0);
                            }
                        });
                        ui.add_space(4.0);
                    }
                    if report.disks.is_empty() {
                        ui.label("No WSL2 or Docker Desktop .vhdx files found.");
                    } else {
                        egui::Grid::new("vhdx_grid")
                            .striped(true)
                            .num_columns(4)
                            .spacing([16.0, 4.0])
                            .show(ui, |ui| {
                                ui.label("");
                                ui.strong("Disk");
                                ui.strong("Size");
                                ui.strong("Path / Result");
                                ui.end_row();

                                for d in &report.disks {
                                    let mut checked = self.vhdx_selected.contains(&d.path);
                                    if ui
                                        .add_enabled(
                                            !busy && report.is_admin,
                                            egui::Checkbox::without_text(&mut checked),
                                        )
                                        .changed()
                                    {
                                        if checked {
                                            self.vhdx_selected.insert(d.path.clone());
                                        } else {
                                            self.vhdx_selected.remove(&d.path);
                                        }
                                    }
                                    ui.label(&d.name);
                                    size_bytes_label(ui, d.size_bytes, checked.then(|| signal(ui)));
                                    if let Some(res) = self.vhdx_results.get(&d.path) {
                                        let txt = RichText::new(res.describe());
                                        ui.label(match res {
                                            DiskOutcome::Success { .. } => txt,
                                            _ => txt.color(warn),
                                        });
                                    } else {
                                        let p = d.path.display().to_string();
                                        ui.label(RichText::new(&p).weak()).on_hover_text(p);
                                    }
                                    ui.end_row();
                                }
                            });

                        ui.add_space(6.0);
                        let sel_count = report
                            .disks
                            .iter()
                            .filter(|d| self.vhdx_selected.contains(&d.path))
                            .count();
                        if ui
                            .add_enabled(
                                !busy && report.is_admin && sel_count > 0,
                                egui::Button::new(
                                    RichText::new(format!("Compact {sel_count} selected VHDX…"))
                                        .strong(),
                                ),
                            )
                            .clicked()
                        {
                            self.confirm_vhdx = true;
                        }
                    }
                } else {
                    ui.label(RichText::new("Click 'Scan VHDX' to detect WSL2 and Docker disks.").weak());
                }

                ui.add_space(16.0);
                ui.separator();
                ui.add_space(8.0);

                // --- Section 2: NTFS Transparent Compression ---
                ui.heading("NTFS Transparent Compression (LZX)");
                ui.label(
                    RichText::new(
                        "Uses Windows `compact.exe /c /exe:lzx` to shrink cold folders (old projects, logs, archives) \
                         by 30–60% on disk without deleting any files. Apps read them transparently.",
                    )
                    .weak(),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label("Folder / File:");
                    ui.add_enabled(
                        !busy,
                        egui::TextEdit::singleline(&mut self.ntfs_path).desired_width(340.0),
                    );
                    if ui.add_enabled(!busy, egui::Button::new("Folder…")).clicked() {
                        if let Some(dir) = pick_folder(&self.ntfs_path) {
                            self.ntfs_path = dir;
                        }
                    }
                    if ui.add_enabled(!busy, egui::Button::new("File…")).clicked() {
                        if let Some(file) = pick_file(&self.ntfs_path) {
                            self.ntfs_path = file;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let has_path = !self.ntfs_path.trim().is_empty();
                    if ui
                        .add_enabled(!busy && has_path, egui::Button::new("Measure"))
                        .clicked()
                    {
                        action = DiskAction::MeasureNtfs;
                    }
                    if ui
                        .add_enabled(
                            !busy && has_path,
                            egui::Button::new(RichText::new("Compress (LZX)").strong()),
                        )
                        .clicked()
                    {
                        action = DiskAction::CompactNtfs { uncompact: false };
                    }
                    if ui
                        .add_enabled(!busy && has_path, egui::Button::new("Decompress"))
                        .clicked()
                    {
                        action = DiskAction::CompactNtfs { uncompact: true };
                    }
                });

                if let Some(m) = &self.ntfs_measurement {
                    ui.add_space(6.0);
                    let saved = m.logical_bytes.saturating_sub(m.on_disk_bytes);
                    ui.label(format!(
                        "{}: logical {} · on disk {} ({} saved by compression)",
                        m.path.display(),
                        human_size(m.logical_bytes),
                        human_size(m.on_disk_bytes),
                        human_size(saved)
                    ));
                }

                if let Some(res) = &self.ntfs_result {
                    ui.add_space(4.0);
                    let txt = RichText::new(format!("Result: {}", res.describe()));
                    ui.label(match res {
                        DiskOutcome::Success { .. } => txt,
                        _ => txt.color(warn),
                    });
                }
            });

        action
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) -> DiskAction {
        if !self.confirm_vhdx {
            return DiskAction::None;
        }
        let count = self.vhdx_selected.len();
        match confirm_modal(
            ctx,
            "confirm_vhdx_compact",
            460.0,
            "Compact selected .vhdx disks?",
            "Compact",
            |ui| {
                ui.label(format!(
                    "This runs `wsl --shutdown` and compacts {count} virtual disk(s) with diskpart."
                ));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Running WSL terminals and Docker Desktop containers will be stopped while compacting.",
                    )
                    .color(ui.visuals().warn_fg_color),
                );
            },
        ) {
            ConfirmAction::Confirm => {
                self.confirm_vhdx = false;
                DiskAction::CompactVhdx
            }
            ConfirmAction::Cancel => {
                self.confirm_vhdx = false;
                DiskAction::None
            }
            ConfirmAction::None => DiskAction::None,
        }
    }
}
