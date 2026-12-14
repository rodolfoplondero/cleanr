use super::modals::{confirm_modal, ConfirmAction};
use super::theme::{feature_banner, open_in_explorer, signal, size_bytes_label};
use crate::cleaner::human_size;
use crate::docker::DockerReport;
use crate::models::AiModel;
use eframe::egui::{self, RichText};
use std::collections::HashSet;

pub struct ModelsDockerReport {
    pub models: Vec<AiModel>,
    pub docker: DockerReport,
}

pub enum ModelsDockerAction {
    None,
    Scan,
    RemoveModels,
    PruneDockerBuildCache,
    RemoveDockerSelected,
}

#[derive(Default)]
pub struct ModelsDockerState {
    pub report: Option<ModelsDockerReport>,
    pub selected_models: HashSet<usize>,
    pub selected_images: HashSet<String>,
    pub selected_volumes: HashSet<String>,
    pub confirm_models: bool,
    pub confirm_docker: bool,
    pub status_msg: Option<String>,
}

impl ModelsDockerState {
    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> ModelsDockerAction {
        let mut action = ModelsDockerAction::None;

        feature_banner(
            ui,
            "Selectively remove local AI models (Ollama, HuggingFace, PyTorch) and Docker build cache, images, or volumes.",
            "Unlike `docker system prune`, you choose exact models, images, or volumes to remove. Active containers using an image/volume prevent removal.",
        );

        ui.horizontal(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new("Scan Models & Docker"))
                .clicked()
            {
                action = ModelsDockerAction::Scan;
            }
            if let Some(msg) = &self.status_msg {
                ui.label(RichText::new(msg).weak());
            }
        });
        ui.add_space(6.0);

        let Some(report) = &self.report else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label("Click 'Scan Models & Docker' to inspect local AI weights and Docker resources.");
            });
            return action;
        };

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // --- AI Models ---
                let models_total: u64 = report.models.iter().map(|m| m.size_bytes).sum();
                ui.horizontal(|ui| {
                    ui.heading(format!(
                        "AI Models ({} · {})",
                        report.models.len(),
                        human_size(models_total)
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let sel = self.selected_models.len();
                        if ui
                            .add_enabled(
                                !busy && sel > 0,
                                egui::Button::new(
                                    RichText::new(format!("Remove {sel} model(s)…")).strong(),
                                ),
                            )
                            .clicked()
                        {
                            self.confirm_models = true;
                        }
                    });
                });
                ui.add_space(4.0);

                if report.models.is_empty() {
                    ui.label(RichText::new("No local Ollama, HuggingFace, or PyTorch models found.").weak());
                } else {
                    egui::Grid::new("ai_models_grid")
                        .striped(true)
                        .num_columns(5)
                        .spacing([14.0, 4.0])
                        .show(ui, |ui| {
                            ui.label("");
                            ui.strong("Source");
                            ui.strong("Model");
                            ui.strong("Size");
                            ui.label("");
                            ui.end_row();

                            for (i, m) in report.models.iter().enumerate() {
                                let mut checked = self.selected_models.contains(&i);
                                if ui
                                    .add_enabled(!busy, egui::Checkbox::without_text(&mut checked))
                                    .changed()
                                {
                                    if checked {
                                        self.selected_models.insert(i);
                                    } else {
                                        self.selected_models.remove(&i);
                                    }
                                }
                                ui.label(RichText::new(m.source.label()).weak());
                                ui.label(&m.name);
                                size_bytes_label(ui, m.size_bytes, checked.then(|| signal(ui)));
                                if let Some(p) = &m.path {
                                    if ui
                                        .small_button("Open")
                                        .on_hover_text("Reveal in Explorer")
                                        .clicked()
                                    {
                                        open_in_explorer(p);
                                    }
                                } else {
                                    ui.label("");
                                }
                                ui.end_row();
                            }
                        });
                }

                ui.add_space(16.0);
                ui.separator();
                ui.add_space(8.0);

                // --- Docker ---
                ui.heading("Docker");
                if !report.docker.available {
                    ui.label(
                        RichText::new("Docker is not installed or the daemon is not running.")
                            .weak(),
                    );
                } else {
                    ui.horizontal(|ui| {
                        let cache_str = if report.docker.build_cache_str.is_empty() {
                            "0B".to_string()
                        } else {
                            report.docker.build_cache_str.clone()
                        };
                        ui.label(format!("Build cache reclaimable: {cache_str}"));
                        if ui
                            .add_enabled(
                                !busy && report.docker.build_cache_reclaimable > 0,
                                egui::Button::new("Prune Build Cache"),
                            )
                            .clicked()
                        {
                            action = ModelsDockerAction::PruneDockerBuildCache;
                        }
                        let sel_docker =
                            self.selected_images.len() + self.selected_volumes.len();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !busy && sel_docker > 0,
                                    egui::Button::new(
                                        RichText::new(format!(
                                            "Remove {sel_docker} Docker item(s)…"
                                        ))
                                        .strong(),
                                    ),
                                )
                                .clicked()
                            {
                                self.confirm_docker = true;
                            }
                        });
                    });
                    ui.add_space(6.0);

                    if !report.docker.images.is_empty() {
                        ui.label(RichText::new(format!("Images ({})", report.docker.images.len())).strong());
                        egui::Grid::new("docker_images_grid")
                            .striped(true)
                            .num_columns(4)
                            .spacing([14.0, 4.0])
                            .show(ui, |ui| {
                                ui.label("");
                                ui.strong("Repository:Tag");
                                ui.strong("ID");
                                ui.strong("Size");
                                ui.end_row();

                                for img in &report.docker.images {
                                    let mut checked = self.selected_images.contains(&img.id);
                                    if ui
                                        .add_enabled(
                                            !busy,
                                            egui::Checkbox::without_text(&mut checked),
                                        )
                                        .changed()
                                    {
                                        if checked {
                                            self.selected_images.insert(img.id.clone());
                                        } else {
                                            self.selected_images.remove(&img.id);
                                        }
                                    }
                                    ui.label(&img.repo_tag);
                                    ui.label(RichText::new(&img.id).weak().monospace());
                                    size_bytes_label(
                                        ui,
                                        img.size_bytes,
                                        checked.then(|| signal(ui)),
                                    );
                                    ui.end_row();
                                }
                            });
                        ui.add_space(8.0);
                    }

                    if !report.docker.volumes.is_empty() {
                        ui.label(
                            RichText::new(format!("Volumes ({})", report.docker.volumes.len()))
                                .strong(),
                        );
                        egui::Grid::new("docker_volumes_grid")
                            .striped(true)
                            .num_columns(3)
                            .spacing([14.0, 4.0])
                            .show(ui, |ui| {
                                ui.label("");
                                ui.strong("Volume");
                                ui.strong("Driver");
                                ui.end_row();

                                for v in &report.docker.volumes {
                                    let mut checked = self.selected_volumes.contains(&v.name);
                                    if ui
                                        .add_enabled(
                                            !busy,
                                            egui::Checkbox::without_text(&mut checked),
                                        )
                                        .changed()
                                    {
                                        if checked {
                                            self.selected_volumes.insert(v.name.clone());
                                        } else {
                                            self.selected_volumes.remove(&v.name);
                                        }
                                    }
                                    ui.label(&v.name);
                                    ui.label(RichText::new(&v.driver).weak());
                                    ui.end_row();
                                }
                            });
                    }
                }
            });

        action
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) -> ModelsDockerAction {
        if self.confirm_models {
            let count = self.selected_models.len();
            return match confirm_modal(
                ctx,
                "confirm_models_remove",
                440.0,
                "Remove selected AI models?",
                "Remove",
                |ui| {
                    ui.label(format!("This removes {count} local AI model(s)."));
                    ui.label(RichText::new("You can re-download them later if needed.").weak());
                },
            ) {
                ConfirmAction::Confirm => {
                    self.confirm_models = false;
                    ModelsDockerAction::RemoveModels
                }
                ConfirmAction::Cancel => {
                    self.confirm_models = false;
                    ModelsDockerAction::None
                }
                ConfirmAction::None => ModelsDockerAction::None,
            };
        }

        if self.confirm_docker {
            let imgs = self.selected_images.len();
            let vols = self.selected_volumes.len();
            return match confirm_modal(
                ctx,
                "confirm_docker_remove",
                440.0,
                "Remove selected Docker resources?",
                "Remove",
                |ui| {
                    ui.label(format!("This removes {imgs} image(s) and {vols} volume(s)."));
                    if vols > 0 {
                        ui.label(
                            RichText::new("Removing volumes permanently deletes their stored data.")
                                .color(ui.visuals().warn_fg_color),
                        );
                    }
                },
            ) {
                ConfirmAction::Confirm => {
                    self.confirm_docker = false;
                    ModelsDockerAction::RemoveDockerSelected
                }
                ConfirmAction::Cancel => {
                    self.confirm_docker = false;
                    ModelsDockerAction::None
                }
                ConfirmAction::None => ModelsDockerAction::None,
            };
        }

        ModelsDockerAction::None
    }
}
