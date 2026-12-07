//! Item tooltips drawn like the game's: near-black ground, bronze frame,
//! rarity-tinted header, serif type and ornamental separators.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Mesh, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui, pos2, text::LayoutJob, vec2,
};

use crate::{icons, theme};

pub const BG: Color32 = Color32::from_rgb(0x0D, 0x0B, 0x0A);
const BORDER: Color32 = Color32::from_rgb(0x5E, 0x4D, 0x3A);
const BORDER_INNER: Color32 = Color32::from_rgb(0x2A, 0x23, 0x1C);
const ORNAMENT: Color32 = Color32::from_rgb(0x8A, 0x74, 0x58);
pub const BODY: Color32 = Color32::from_rgb(0xCF, 0xCA, 0xC0);
pub const DIM: Color32 = Color32::from_rgb(0x7A, 0x74, 0x6B);
pub const POWER: Color32 = Color32::from_rgb(0xDB, 0xA2, 0x5E);
pub const GOOD: Color32 = Color32::from_rgb(0x80, 0xD8, 0x70);
pub const PARTIAL: Color32 = Color32::from_rgb(0xDA, 0xC2, 0x6C);
pub const BAD: Color32 = Color32::from_rgb(0xE2, 0x6E, 0x5E);
const RARE: Color32 = Color32::from_rgb(0xE8, 0xDA, 0x4E);
const MAGIC: Color32 = Color32::from_rgb(0x80, 0x90, 0xFF);

const TEXT_SIZE: f32 = 15.0;
const IMAGE: f32 = 64.0;

/// Name color from the type line (`Ancestral Unique Mace`).
pub fn rarity_color(type_line: &str) -> Color32 {
    let t = type_line.to_lowercase();
    if t.contains("mythic") {
        theme::MYTHIC
    } else if t.contains("unique") {
        theme::UNIQUE
    } else if t.contains("legendary") {
        theme::LEGENDARY
    } else if t.contains("rare") {
        RARE
    } else if t.contains("magic") {
        MAGIC
    } else {
        BODY
    }
}

fn serif(size: f32) -> FontId {
    FontId::new(size, theme::serif())
}

/// The bronze frame, with the header tinted by the item's rarity.
pub fn frame<R>(ui: &mut Ui, accent: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let background = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::NONE
        .inner_margin(Margin {
            left: 18,
            right: 18,
            top: 14,
            bottom: 14,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            add(ui)
        });
    let rect = inner.response.rect;
    let glow = Rect::from_min_size(rect.min, vec2(rect.width(), rect.height().min(96.0)));
    let mut shapes = vec![
        Shape::rect_filled(rect, CornerRadius::same(2), BG),
        gradient(glow.shrink(1.0), accent.gamma_multiply(0.16), Color32::TRANSPARENT),
        Shape::rect_stroke(
            rect,
            CornerRadius::same(2),
            Stroke::new(1.0, BORDER),
            StrokeKind::Inside,
        ),
        Shape::rect_stroke(
            rect.shrink(4.0),
            CornerRadius::ZERO,
            Stroke::new(1.0, BORDER_INNER),
            StrokeKind::Inside,
        ),
    ];
    let inset = rect.shrink(4.0);
    for corner in [
        inset.left_top(),
        inset.right_top(),
        inset.left_bottom(),
        inset.right_bottom(),
    ] {
        shapes.push(diamond(corner, 3.5, ORNAMENT));
    }
    ui.painter().set(background, Shape::Vec(shapes));
    inner.inner
}

/// Name, type line, item power and the artwork at the right, as in the game.
pub fn header(
    ui: &mut Ui,
    name: &str,
    type_line: &str,
    stats: &[String],
    accent: Color32,
    image: Option<u64>,
) {
    let width = ui.available_width();
    ui.horizontal_top(|ui| {
        let text_width = if image.is_some() {
            width - IMAGE - 10.0
        } else {
            width
        };
        ui.vertical(|ui| {
            ui.set_width(text_width);
            let mut job = LayoutJob::default();
            job.append(
                &name.to_uppercase(),
                0.0,
                egui::TextFormat {
                    font_id: FontId::new(21.0, theme::serif_bold()),
                    color: accent,
                    extra_letter_spacing: 1.0,
                    ..Default::default()
                },
            );
            job.wrap.max_width = text_width;
            ui.add(egui::Label::new(job).wrap());
            if !type_line.is_empty() {
                ui.label(egui::RichText::new(type_line).font(serif(TEXT_SIZE)).color(accent));
            }
            for s in stats {
                ui.label(egui::RichText::new(s).font(serif(TEXT_SIZE)).color(BODY));
            }
        });
        if let Some(id) = image {
            let (slot, _) = ui.allocate_exact_size(vec2(IMAGE, IMAGE * 1.3), Sense::hover());
            if let Some(texture) = icons::icon(id) {
                // Keep the artwork's proportions inside the slot.
                let size = texture.size_vec2();
                let scale = (slot.width() / size.x).min(slot.height() / size.y);
                let rect = Align2::CENTER_TOP.anchor_size(slot.center_top(), size * scale);
                ui.painter().image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
    });
}

/// Thin bronze rule with a diamond in the middle.
pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
    let painter = ui.painter();
    let y = rect.center().y;
    let mid = rect.center().x;
    painter.line_segment(
        [pos2(rect.left(), y), pos2(mid - 8.0, y)],
        Stroke::new(1.0, BORDER),
    );
    painter.line_segment(
        [pos2(mid + 8.0, y), pos2(rect.right(), y)],
        Stroke::new(1.0, BORDER),
    );
    painter.add(diamond(pos2(mid, y), 3.5, ORNAMENT));
}

/// Small spaced capitals over a group of lines.
pub fn section(ui: &mut Ui, text: &str) {
    let mut job = LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        egui::TextFormat {
            font_id: FontId::new(11.5, theme::semibold()),
            color: DIM,
            extra_letter_spacing: 1.2,
            ..Default::default()
        },
    );
    ui.label(job);
}

/// One affix line: a mark in the gutter, the text, and an optional tag after it.
pub fn line(
    ui: &mut Ui,
    mark: Mark,
    mark_color: Color32,
    text: &str,
    color: Color32,
    tags: &[(String, Color32)],
) {
    let width = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let (gutter, _) = ui.allocate_exact_size(vec2(18.0, TEXT_SIZE + 4.0), Sense::hover());
        paint_mark(ui.painter(), gutter.center(), mark, mark_color);
        let mut job = LayoutJob::default();
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: serif(TEXT_SIZE),
                color,
                ..Default::default()
            },
        );
        for (tag, tag_color) in tags {
            job.append(
                tag,
                8.0,
                egui::TextFormat {
                    font_id: FontId::new(12.0, theme::semibold()),
                    color: *tag_color,
                    valign: egui::Align::Center,
                    ..Default::default()
                },
            );
        }
        job.wrap.max_width = width - 22.0;
        ui.add(egui::Label::new(job).wrap());
    });
}

/// Wrapped serif paragraph (unique power, notes).
pub fn paragraph(ui: &mut Ui, text: &str, color: Color32, size: f32) {
    ui.add(egui::Label::new(egui::RichText::new(text).font(serif(size)).color(color)).wrap());
}

/// The bar above the tooltip, like the game's EQUIPPED header.
pub fn banner(ui: &mut Ui, text: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), Color32::from_rgb(0x17, 0x14, 0x11));
    painter.add(gradient(
        rect.shrink(1.0),
        color.gamma_multiply(0.12),
        Color32::TRANSPARENT,
    ));
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    let mut job = LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        egui::TextFormat {
            font_id: FontId::new(17.0, theme::serif_bold()),
            color,
            extra_letter_spacing: 2.0,
            ..Default::default()
        },
    );
    let galley = painter.layout_job(job);
    let text_rect = Align2::CENTER_CENTER.anchor_size(rect.center(), galley.size());
    painter.galley(text_rect.min, galley, color);
    let y = rect.center().y;
    for (from, to) in [
        (rect.left() + 10.0, text_rect.left() - 12.0),
        (text_rect.right() + 12.0, rect.right() - 10.0),
    ] {
        if to - from > 10.0 {
            painter.line_segment([pos2(from, y), pos2(to, y)], Stroke::new(1.0, BORDER));
            painter.add(diamond(pos2(from, y), 3.0, ORNAMENT));
            painter.add(diamond(pos2(to, y), 3.0, ORNAMENT));
        }
    }
}

/// Gutter marks, drawn as shapes so they look the same with any font.
#[derive(Clone, Copy)]
pub enum Mark {
    Bullet,
    Greater,
    Socket,
    Check,
    Cross,
    Partial,
    Tempered,
    Power,
}

fn paint_mark(painter: &egui::Painter, center: Pos2, mark: Mark, color: Color32) {
    let s = Stroke::new(2.0, color);
    match mark {
        Mark::Bullet => {
            painter.add(diamond(center, 2.5, color));
        }
        Mark::Greater => {
            painter.add(diamond(center, 5.0, color));
        }
        Mark::Socket => {
            painter.circle_stroke(center, 5.0, Stroke::new(1.5, color));
        }
        Mark::Check => {
            painter.add(Shape::line(
                vec![
                    center + vec2(-5.0, 0.0),
                    center + vec2(-1.5, 3.5),
                    center + vec2(5.0, -4.0),
                ],
                s,
            ));
        }
        Mark::Cross => {
            painter.line_segment([center + vec2(-4.0, -4.0), center + vec2(4.0, 4.0)], s);
            painter.line_segment([center + vec2(-4.0, 4.0), center + vec2(4.0, -4.0)], s);
        }
        Mark::Partial => {
            painter.line_segment([center + vec2(-5.0, 0.0), center + vec2(5.0, 0.0)], s);
        }
        Mark::Tempered => {
            painter.add(Shape::convex_polygon(
                vec![
                    center + vec2(0.0, -5.0),
                    center + vec2(5.0, 0.0),
                    center + vec2(0.0, 5.0),
                    center + vec2(-5.0, 0.0),
                ],
                Color32::TRANSPARENT,
                Stroke::new(1.5, color),
            ));
        }
        Mark::Power => {
            // Four-pointed star: two thin diamonds.
            for (a, b) in [(vec2(0.0, 6.5), vec2(2.0, 0.0)), (vec2(6.5, 0.0), vec2(0.0, 2.0))] {
                painter.add(Shape::convex_polygon(
                    vec![center - a, center + b, center + a, center - b],
                    color,
                    Stroke::NONE,
                ));
            }
        }
    }
}

fn diamond(center: Pos2, half: f32, fill: Color32) -> Shape {
    Shape::convex_polygon(
        vec![
            center + vec2(0.0, -half),
            center + vec2(half, 0.0),
            center + vec2(0.0, half),
            center + vec2(-half, 0.0),
        ],
        fill,
        Stroke::NONE,
    )
}

/// Vertical gradient from `top` to `bottom`.
fn gradient(rect: Rect, top: Color32, bottom: Color32) -> Shape {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    Shape::mesh(mesh)
}

/// `1883.4` -> `1,883`, as the game prints numbers.
pub fn thousands(value: f64) -> String {
    let digits = format!("{:.0}", value.abs());
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if value < 0.0 { format!("-{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_thousands() {
        assert_eq!(thousands(1883.4), "1,883");
        assert_eq!(thousands(144927.0), "144,927");
        assert_eq!(thousands(900.0), "900");
        assert_eq!(thousands(-1234.0), "-1,234");
    }
}
