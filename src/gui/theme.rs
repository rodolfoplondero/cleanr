use crate::cleaner::human_size;
use eframe::egui::{self, Color32, RichText};
use std::path::PathBuf;

/// Column a table is sorted by, and whether descending.
#[derive(Clone, Copy, PartialEq)]
pub enum Col {
    Name,
    Size,
    Status,
}

#[derive(Clone, Copy)]
pub struct Sort {
    pub col: Col,
    pub desc: bool,
}

impl Sort {
    /// Click on a header: flip direction on the active column; otherwise start with the
    /// natural direction (names A to Z, sizes largest first, status unused first).
    pub fn click(&mut self, col: Col) {
        if self.col == col {
            self.desc = !self.desc;
        } else {
            *self = Sort {
                col,
                desc: col == Col::Size,
            };
        }
    }
}

/// Clickable column title; the active column gets a drawn arrow (the default font has no
/// triangle glyphs). Returns true when clicked.
pub fn sort_header(ui: &mut egui::Ui, title: &str, col: Col, sort: Sort) -> bool {
    let active = sort.col == col;
    let label = if active {
        format!("{title}    ")
    } else {
        title.to_string()
    };
    let resp = ui
        .add(egui::Button::new(RichText::new(label).strong()).frame(false))
        .on_hover_text("Click to sort");
    if active {
        let c = resp.rect.right_center() - egui::vec2(12.0, 0.0);
        let (dy, h) = if sort.desc { (-2.5, 5.0) } else { (2.5, -5.0) };
        let pts = vec![
            c + egui::vec2(-4.0, dy),
            c + egui::vec2(4.0, dy),
            c + egui::vec2(0.0, dy + h),
        ];
        ui.painter().add(egui::Shape::convex_polygon(
            pts,
            ui.visuals().strong_text_color(),
            egui::Stroke::NONE,
        ));
    }
    resp.clicked()
}

/// Pick a dark-mode or light-mode RGB colour.
pub fn pick_color(dark: bool, d: (u8, u8, u8), l: (u8, u8, u8)) -> Color32 {
    let (r, g, b) = if dark { d } else { l };
    Color32::from_rgb(r, g, b)
}

/// The one signal colour: reserved for what is about to be deleted.
pub fn signal(ui: &egui::Ui) -> Color32 {
    pick_color(ui.visuals().dark_mode, (244, 120, 76), (196, 64, 24))
}

/// Cold slate look in both themes; sizes, spacing and corners tuned for a dense table.
pub fn apply_theme(ctx: &egui::Context) {
    use egui::{vec2, CornerRadius, FontId, Stroke, TextStyle};
    ctx.all_styles_mut(|style| {
        let dark = style.visuals.dark_mode;
        let c = |d, l| pick_color(dark, d, l);
        let v = &mut style.visuals;
        v.panel_fill = c((20, 24, 30), (238, 241, 245));
        v.window_fill = c((27, 32, 40), (250, 251, 252));
        v.extreme_bg_color = c((14, 17, 22), (255, 255, 255));
        v.faint_bg_color = c((25, 30, 37), (231, 235, 240));
        v.window_stroke = Stroke::new(1.0, c((52, 61, 76), (204, 211, 221)));
        v.window_corner_radius = CornerRadius::same(10);
        v.selection.bg_fill = c((52, 72, 104), (190, 208, 234));
        v.selection.stroke = Stroke::new(1.0, c((150, 180, 226), (40, 80, 150)));
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c((40, 47, 58), (212, 218, 226)));
        v.widgets.noninteractive.fg_stroke.color = c((190, 198, 210), (52, 60, 74));
        v.widgets.inactive.bg_fill = c((36, 43, 54), (224, 229, 236));
        v.widgets.inactive.weak_bg_fill = v.widgets.inactive.bg_fill;
        v.widgets.inactive.fg_stroke.color = c((214, 220, 229), (34, 40, 52));
        v.widgets.hovered.bg_fill = c((46, 55, 69), (212, 219, 229));
        v.widgets.hovered.weak_bg_fill = v.widgets.hovered.bg_fill;
        v.widgets.active.bg_fill = c((56, 67, 84), (200, 209, 221));
        v.widgets.active.weak_bg_fill = v.widgets.active.bg_fill;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(6);
        }
        style.spacing.item_spacing = vec2(10.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(20.0));
    });
}

/// Headline number (in the signal colour when non-zero) with a title and a detail line beside it.
pub fn headline(ui: &mut egui::Ui, bytes: u64, title: String, detail: String) {
    let color = if bytes > 0 {
        signal(ui)
    } else {
        ui.visuals().weak_text_color()
    };
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(human_size(bytes))
                .size(32.0)
                .strong()
                .monospace()
                .color(color),
        );
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(2.0);
            ui.label(RichText::new(title).strong());
            ui.label(RichText::new(detail).weak());
        });
    });
}

/// Right-aligned size in tabular figures; `accent` tints it (used for rows that will be deleted).
pub fn size_bytes_label(ui: &mut egui::Ui, bytes: u64, accent: Option<Color32>) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let text = RichText::new(human_size(bytes)).monospace();
        ui.label(match accent {
            Some(c) => text.color(c),
            None => text,
        });
    });
}

/// Compact top banner explaining what a tab does and how to use it safely.
pub fn feature_banner(ui: &mut egui::Ui, summary: &str, guidance: &str) {
    let frame = egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(12, 9));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(summary).size(15.0).strong());
        ui.add_space(2.0);
        ui.label(RichText::new(guidance).size(13.5).weak());
    });
    ui.add_space(6.0);
}

/// Open a native folder picker starting at `current` (if it exists).
pub fn pick_folder(current: &str) -> Option<String> {
    let mut dlg = rfd::FileDialog::new();
    let p = std::path::Path::new(current.trim());
    if p.is_dir() {
        dlg = dlg.set_directory(p);
    } else if let Some(parent) = p.parent().filter(|p| p.is_dir()) {
        dlg = dlg.set_directory(parent);
    }
    dlg.pick_folder().map(|p| p.display().to_string())
}

/// Open a native file picker starting at `current` (or its parent folder).
pub fn pick_file(current: &str) -> Option<String> {
    let mut dlg = rfd::FileDialog::new();
    let p = std::path::Path::new(current.trim());
    if p.is_dir() {
        dlg = dlg.set_directory(p);
    } else if let Some(parent) = p.parent().filter(|p| p.is_dir()) {
        dlg = dlg.set_directory(parent);
    }
    dlg.pick_file().map(|p| p.display().to_string())
}

/// Reveal a file or folder in Windows Explorer.
pub fn open_in_explorer(path: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.creation_flags(0x0800_0000);
        if path.is_file() {
            cmd.arg(format!("/select,{}", path.display()));
        } else {
            cmd.arg(path);
        }
        let _ = cmd.spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

/// First path, with a "(+N)" count and every path on hover.
pub fn paths_label(ui: &mut egui::Ui, paths: &[PathBuf]) {
    let all = if paths.is_empty() {
        "(native command only)".to_string()
    } else {
        paths
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let first = all.lines().next().unwrap_or("").to_string();
    let more = paths.len().saturating_sub(1);
    let shown = if more > 0 {
        format!("{first}  (+{more})")
    } else {
        first
    };
    ui.label(RichText::new(shown).weak()).on_hover_text(all);
}
