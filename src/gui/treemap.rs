use super::theme::{pick_color, signal};
use crate::cleaner::human_size;
use eframe::egui::{self, Color32};

/// One item in the treemap.
pub struct TreemapItem {
    /// Caller's index for this item, returned when its square is clicked.
    pub id: usize,
    pub name: String,
    pub bytes: u64,
    /// Will be deleted: painted in the signal colour.
    pub flagged: bool,
}

struct TreemapCell {
    name: String,
    bytes: u64,
    flagged: bool,
    is_group: bool,
    id: Option<usize>,
}

/// Squarified treemap layout: one rectangle per area (sorted largest first), filling `r`.
fn squarify(areas: &[f32], mut r: egui::Rect) -> Vec<egui::Rect> {
    use egui::{pos2, vec2, Rect};
    let mut out = Vec::with_capacity(areas.len());
    let mut i = 0;
    while i < areas.len() {
        let side = r.width().min(r.height()).max(1.0);
        let worst = |row: &[f32]| {
            let sum: f32 = row.iter().sum();
            let max = row.iter().cloned().fold(0.0, f32::max);
            let min = row.iter().cloned().fold(f32::MAX, f32::min);
            (side * side * max / (sum * sum)).max(sum * sum / (side * side * min))
        };
        let mut j = i + 1;
        while j < areas.len() && worst(&areas[i..j + 1]) <= worst(&areas[i..j]) {
            j += 1;
        }
        let row = &areas[i..j];
        let sum: f32 = row.iter().sum();
        if r.width() >= r.height() {
            let w = sum / r.height();
            let mut y = r.top();
            for a in row {
                let h = a / w;
                out.push(Rect::from_min_size(pos2(r.left(), y), vec2(w, h)));
                y += h;
            }
            r.min.x += w;
        } else {
            let h = sum / r.width();
            let mut x = r.left();
            for a in row {
                let w = a / h;
                out.push(Rect::from_min_size(pos2(x, r.top()), vec2(w, h)));
                x += w;
            }
            r.min.y += h;
        }
        i = j;
    }
    out
}

/// WizTree-style treemap: each square is one item, its area proportional to its size. Items
/// under 0.5% are grouped (deleted and kept apart). Hover for name and size; clicking a square
/// returns its `id` so the caller can toggle that item.
pub fn treemap(ui: &mut egui::Ui, mut items: Vec<TreemapItem>) -> Option<usize> {
    use egui::{vec2, Align2, CornerRadius, FontId, Sense, Stroke, StrokeKind};
    items.retain(|s| s.bytes > 0);
    let total: u64 = items.iter().map(|s| s.bytes).sum();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(4), ui.visuals().extreme_bg_color);
    if total == 0 {
        return None;
    }

    let threshold = total / 200;
    let (mut cells_data, mut small_del, mut small_keep) = (vec![], (0u64, 0usize), (0u64, 0usize));
    for s in items {
        if s.bytes >= threshold {
            cells_data.push(TreemapCell {
                name: s.name,
                bytes: s.bytes,
                flagged: s.flagged,
                is_group: false,
                id: Some(s.id),
            });
        } else {
            let bucket = if s.flagged {
                &mut small_del
            } else {
                &mut small_keep
            };
            bucket.0 += s.bytes;
            bucket.1 += 1;
        }
    }
    for (bucket, flagged) in [(small_keep, false), (small_del, true)] {
        if bucket.1 > 0 {
            cells_data.push(TreemapCell {
                name: format!("{} smaller items", bucket.1),
                bytes: bucket.0,
                flagged,
                is_group: true,
                id: None,
            });
        }
    }
    cells_data.sort_by_key(|it| std::cmp::Reverse(it.bytes));

    let dark = ui.visuals().dark_mode;
    let pick = |d, l| pick_color(dark, d, l);
    let tones = [
        pick((66, 80, 100), (150, 162, 182)),
        pick((84, 100, 124), (170, 182, 200)),
    ];
    let grouped = pick((50, 60, 76), (190, 198, 210));
    let accent = signal(ui);
    let ink = pick((236, 240, 246), (20, 26, 36));
    let ink_on_signal = if dark {
        Color32::from_rgb(24, 16, 12)
    } else {
        Color32::WHITE
    };

    let area = rect.width() * rect.height();
    let areas: Vec<f32> = cells_data
        .iter()
        .map(|it| it.bytes as f32 / total as f32 * area)
        .collect();
    let rects = squarify(&areas, rect);
    let hover = resp.hover_pos();
    let mut hovered = None;
    let mut clicked = None;
    for (i, (item, cell)) in cells_data.iter().zip(&rects).enumerate() {
        let sq = cell.shrink(1.0);
        if sq.width() < 1.0 || sq.height() < 1.0 {
            continue;
        }
        let fill = if item.flagged {
            accent
        } else if item.is_group {
            grouped
        } else {
            tones[i % 2]
        };
        painter.rect_filled(sq, CornerRadius::same(2), fill);
        if sq.width() > 64.0 && sq.height() > 34.0 {
            let clip = painter.with_clip_rect(sq.shrink(1.0));
            let color = if item.flagged { ink_on_signal } else { ink };
            clip.text(
                sq.left_top() + vec2(6.0, 5.0),
                Align2::LEFT_TOP,
                &item.name,
                FontId::proportional(12.0),
                color,
            );
            clip.text(
                sq.left_top() + vec2(6.0, 21.0),
                Align2::LEFT_TOP,
                human_size(item.bytes),
                FontId::monospace(11.0),
                color,
            );
        }
        if hover.is_some_and(|p| sq.contains(p)) {
            painter.rect_stroke(
                sq,
                CornerRadius::same(2),
                Stroke::new(2.0, ui.visuals().strong_text_color()),
                StrokeKind::Inside,
            );
            if resp.clicked() {
                clicked = item.id;
            }
            let mut text = format!(
                "{}\n{}{}",
                item.name,
                human_size(item.bytes),
                if item.flagged { " · will be deleted" } else { "" }
            );
            if item.id.is_some() {
                text.push_str("\nClick to select in the table");
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            hovered = Some(text);
        }
    }
    if let Some(text) = hovered {
        resp.on_hover_text(text);
    }
    clicked
}
