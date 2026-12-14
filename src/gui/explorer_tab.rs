use super::theme::{feature_banner, headline, open_in_explorer, pick_folder, size_bytes_label};
use super::treemap::{treemap, TreemapItem};
use crate::explorer::DirNode;
use eframe::egui::{self, RichText};

pub enum ExplorerAction {
    None,
    Scan,
}

pub struct ExplorerState {
    pub root: String,
    pub tree: Option<DirNode>,
    /// Chain of child indices from `tree` to the currently viewed directory.
    pub nav: Vec<usize>,
}

impl Default for ExplorerState {
    fn default() -> Self {
        Self {
            root: dirs::home_dir().unwrap_or_default().display().to_string(),
            tree: None,
            nav: Vec::new(),
        }
    }
}

impl ExplorerState {
    pub fn ui(&mut self, ui: &mut egui::Ui, busy: bool) -> ExplorerAction {
        let mut action = ExplorerAction::None;

        feature_banner(
            ui,
            "Interactive disk space analyzer (WizTree-style): inspect where disk space is going folder by folder.",
            "Click any treemap block or folder row to drill down; use the breadcrumb bar to go back, or click Open to reveal in Explorer.",
        );

        ui.horizontal(|ui| {
            ui.label("Folder / Drive:");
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
                action = ExplorerAction::Scan;
            }
        });
        ui.add_space(4.0);

        let Some(root_node) = &self.tree else {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label("Choose a folder or drive (e.g. C:\\Users\\...) and click Scan.");
            });
            return action;
        };

        // Breadcrumb bar
        let mut jump_to: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.nav.is_empty(), egui::Button::new("Up"))
                .clicked()
            {
                jump_to = Some(self.nav.len().saturating_sub(1));
            }
            if ui.button(&root_node.name).clicked() {
                jump_to = Some(0);
            }
            let mut cur = root_node;
            for (depth, &idx) in self.nav.iter().enumerate() {
                if let Some(child) = cur.children.get(idx) {
                    ui.label(RichText::new("/").weak());
                    if ui.button(&child.name).clicked() {
                        jump_to = Some(depth + 1);
                    }
                    cur = child;
                }
            }
        });
        if let Some(len) = jump_to {
            self.nav.truncate(len);
        }

        let current = root_node.get_path(&self.nav);
        headline(
            ui,
            current.size_bytes,
            current.path.display().to_string(),
            format!(
                "{} direct item(s). Click a folder to drill down.",
                current.children.len()
            ),
        );

        let clicked = treemap(
            ui,
            current
                .children
                .iter()
                .enumerate()
                .take(40)
                .map(|(i, c)| TreemapItem {
                    id: i,
                    name: c.name.clone(),
                    bytes: c.size_bytes,
                    flagged: false,
                })
                .collect(),
        );
        let mut drill: Option<usize> = None;
        if let Some(i) = clicked {
            if current.children.get(i).is_some_and(|c| c.is_dir && !c.children.is_empty()) {
                drill = Some(i);
            }
        }
        ui.add_space(4.0);

        let total = current.size_bytes.max(1);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("explorer_grid")
                    .striped(true)
                    .num_columns(5)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        ui.strong("Name");
                        ui.strong("Type");
                        ui.strong("Size");
                        ui.strong("Share");
                        ui.label("");
                        ui.end_row();

                        for (i, c) in current.children.iter().enumerate() {
                            if c.is_dir && !c.children.is_empty() {
                                if ui.link(&c.name).clicked() {
                                    drill = Some(i);
                                }
                            } else {
                                ui.label(&c.name);
                            }
                            ui.label(RichText::new(if c.is_dir { "folder" } else { "file" }).weak());
                            size_bytes_label(ui, c.size_bytes, None);
                            let pct = (c.size_bytes as f64 / total as f64) * 100.0;
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(RichText::new(format!("{pct:.1}%")).weak().monospace());
                                },
                            );
                            if ui
                                .small_button("Open")
                                .on_hover_text("Reveal in Explorer")
                                .clicked()
                            {
                                open_in_explorer(&c.path);
                            }
                            ui.end_row();
                        }
                    });
            });

        if let Some(i) = drill {
            self.nav.push(i);
        }

        action
    }
}
