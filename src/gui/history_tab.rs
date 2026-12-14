use super::theme::{feature_banner, headline, size_bytes_label};
use crate::history::{self, HistoryEntry};
use crate::schedule::{self, ScheduleStatus};
use eframe::egui::{self, RichText};

pub enum HistoryAction {
    None,
    Refresh,
    ClearHistory,
    EnableSchedule,
    DisableSchedule,
}

pub struct HistoryState {
    pub entries: Vec<HistoryEntry>,
    pub schedule: ScheduleStatus,
    pub schedule_time: String,
    pub schedule_msg: Option<String>,
}

impl Default for HistoryState {
    fn default() -> Self {
        Self {
            entries: history::load(),
            schedule: schedule::query_schedule(),
            schedule_time: "09:00".to_string(),
            schedule_msg: None,
        }
    }
}

impl HistoryState {
    pub fn total_reclaimed(&self) -> u64 {
        self.entries.iter().map(|e| e.bytes_reclaimed).sum()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> HistoryAction {
        let mut action = HistoryAction::None;

        feature_banner(
            ui,
            "Track lifetime disk space reclaimed by cleanr and configure automatic daily cleanup via Windows Task Scheduler.",
            "Scheduled cleanup runs `cleanr clean --all --except browsers,recyclebin --unattended --force` silently at the chosen time.",
        );

        // --- Schedule Section ---
        ui.heading("Automatic Daily Cleanup");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.schedule.detail).strong());
            ui.separator();
            ui.label("Time (HH:MM):");
            ui.add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut self.schedule_time).desired_width(64.0),
            );
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(if self.schedule.enabled {
                        "Update schedule"
                    } else {
                        "Enable daily"
                    }),
                )
                .clicked()
            {
                action = HistoryAction::EnableSchedule;
            }
            if self.schedule.enabled
                && ui
                    .add_enabled(!busy, egui::Button::new("Disable"))
                    .clicked()
            {
                action = HistoryAction::DisableSchedule;
            }
        });
        if let Some(msg) = &self.schedule_msg {
            ui.label(RichText::new(msg).weak());
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // --- History Section ---
        let total = self.total_reclaimed();
        headline(
            ui,
            total,
            "Lifetime space reclaimed".to_string(),
            format!("Recorded across {} cleanup run(s).", self.entries.len()),
        );
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new("Refresh")).clicked() {
                action = HistoryAction::Refresh;
            }
            if ui
                .add_enabled(
                    !busy && !self.entries.is_empty(),
                    egui::Button::new("Clear history"),
                )
                .clicked()
            {
                action = HistoryAction::ClearHistory;
            }
        });
        ui.add_space(4.0);

        if self.entries.is_empty() {
            ui.label(RichText::new("No cleanup history recorded yet.").weak());
        } else {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("history_grid")
                        .striped(true)
                        .num_columns(4)
                        .spacing([16.0, 4.0])
                        .show(ui, |ui| {
                            ui.strong("When");
                            ui.strong("Action");
                            ui.strong("Reclaimed");
                            ui.strong("Detail");
                            ui.end_row();

                            for e in self.entries.iter().rev() {
                                ui.label(
                                    RichText::new(history::format_timestamp(e.timestamp_secs))
                                        .weak()
                                        .monospace(),
                                );
                                ui.label(&e.action);
                                size_bytes_label(ui, e.bytes_reclaimed, None);
                                ui.label(RichText::new(&e.detail).weak());
                                ui.end_row();
                            }
                        });
                });
        }

        action
    }
}
