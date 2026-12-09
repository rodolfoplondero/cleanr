use super::caches_tab::OpenAppChoice;
use super::theme::signal;
use crate::cleaner::OpenAppAction;
use crate::targets::app_label;
use eframe::egui::{self, Color32, RichText};

pub enum ConfirmAction {
    None,
    Confirm,
    Cancel,
}

/// Shared modal skeleton for destructive confirmations (signal-coloured confirm button + Cancel).
pub fn confirm_modal(
    ctx: &egui::Context,
    id: &str,
    max_width: f32,
    heading: &str,
    confirm_label: &str,
    body: impl FnOnce(&mut egui::Ui),
) -> ConfirmAction {
    let mut go = false;
    let mut cancel = false;

    let modal = egui::Modal::new(egui::Id::new(id)).show(ctx, |ui| {
        ui.set_max_width(max_width);
        ui.heading(heading);
        ui.add_space(6.0);
        body(ui);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let confirm = egui::Button::new(RichText::new(confirm_label).color(Color32::WHITE))
                .fill(signal(ui));
            if ui.add(confirm).clicked() {
                go = true;
            }
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        });
    });

    if go {
        ConfirmAction::Confirm
    } else if cancel || modal.should_close() {
        ConfirmAction::Cancel
    } else {
        ConfirmAction::None
    }
}

pub enum OpenAppsModalAction {
    None,
    Continue,
    Recheck,
    Cancel,
}

/// Ask, per target, whether to close the apps using its files, clean anyway, or skip it.
pub fn open_apps_modal(
    ctx: &egui::Context,
    choices: &mut [OpenAppChoice],
) -> OpenAppsModalAction {
    let mut go = false;
    let mut recheck = false;
    let mut cancel = false;

    let modal = egui::Modal::new(egui::Id::new("open_apps")).show(ctx, |ui| {
        ui.set_max_width(640.0);
        ui.heading("Close apps first?");
        ui.add_space(6.0);
        ui.label(
            "These apps are open and use files cleanr is about to delete. \
             Files they hold open can't be deleted.",
        );
        ui.add_space(8.0);
        egui::Grid::new("open_apps_grid")
            .striped(true)
            .num_columns(3)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                for c in choices.iter_mut() {
                    ui.strong(c.target.name);
                    let labels: Vec<&str> = c.apps.iter().map(|a| app_label(a)).collect();
                    ui.label(labels.join(", "));
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut c.action, OpenAppAction::Close, "Close")
                            .on_hover_text("Ask the app to close, as if you clicked X.");
                        ui.radio_value(&mut c.action, OpenAppAction::ForceClose, "Force close")
                            .on_hover_text(
                                "End the app right away. Use it for apps that stay in the \
                                 tray. Unsaved work is lost.",
                            );
                        ui.radio_value(&mut c.action, OpenAppAction::Ignore, "Ignore")
                            .on_hover_text("Clean anyway; files the app holds open are skipped.");
                        ui.radio_value(&mut c.action, OpenAppAction::Skip, "Skip")
                            .on_hover_text("Leave this target alone.");
                    });
                    ui.end_row();
                }
            });
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "If an app doesn't close (for example, it minimises to the tray), the target \
                 is skipped. Closed it yourself? Click Check again.",
            )
            .weak(),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button(RichText::new("Continue").strong()).clicked() {
                go = true;
            }
            if ui.button("Check again").clicked() {
                recheck = true;
            }
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        });
    });

    if go {
        OpenAppsModalAction::Continue
    } else if recheck {
        OpenAppsModalAction::Recheck
    } else if cancel || modal.should_close() {
        OpenAppsModalAction::Cancel
    } else {
        OpenAppsModalAction::None
    }
}
