//! Item tooltips drawn like the game's: dark umber ground, bronze frame with
//! corner pieces, rarity-colored header, serif text with the values in white,
//! roll ranges in gray and power numbers in blue.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Margin, Mesh, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, pos2, text::LayoutJob, vec2,
};

use crate::{icons, theme};

pub const BG: Color32 = Color32::from_rgb(0x24, 0x20, 0x1C);
const BG_BOTTOM: Color32 = Color32::from_rgb(0x1A, 0x17, 0x14);
const EDGE: Color32 = Color32::from_rgb(0x05, 0x04, 0x03);
const BORDER: Color32 = Color32::from_rgb(0x8A, 0x71, 0x53);
const BORDER_INNER: Color32 = Color32::from_rgb(0x3E, 0x33, 0x28);
const ORNAMENT: Color32 = Color32::from_rgb(0xC4, 0xA2, 0x78);
const RULE: Color32 = Color32::from_rgb(0x52, 0x46, 0x39);

/// Affix text, the rolled value and the `[min - max]` range, as the game colors them.
const TEXT: Color32 = Color32::from_rgb(0xC9, 0xC4, 0xBB);
const VALUE: Color32 = Color32::from_rgb(0xF4, 0xF0, 0xE8);
const RANGE: Color32 = Color32::from_rgb(0x96, 0x91, 0x8A);
const POWER_VALUE: Color32 = Color32::from_rgb(0x9A, 0xA0, 0xFF);
const BULLET: Color32 = Color32::from_rgb(0x9E, 0x96, 0x8A);

pub const BODY: Color32 = TEXT;
pub const DIM: Color32 = Color32::from_rgb(0x74, 0x6F, 0x68);
pub const POWER: Color32 = Color32::from_rgb(0xE0, 0xA4, 0x62);
pub const GOOD: Color32 = Color32::from_rgb(0x7E, 0xD8, 0x6C);
const GOOD_TEXT: Color32 = Color32::from_rgb(0xB2, 0xE6, 0xA2);
pub const PARTIAL: Color32 = Color32::from_rgb(0xDA, 0xC2, 0x6C);
pub const BAD: Color32 = Color32::from_rgb(0xE8, 0x6A, 0x5A);
const RARE: Color32 = Color32::from_rgb(0xF0, 0xDC, 0x50);
const MAGIC: Color32 = Color32::from_rgb(0x80, 0x90, 0xFF);

const TEXT_SIZE: f32 = 18.5;
const GUTTER: f32 = 20.0;
const IMAGE_W: f32 = 70.0;
const IMAGE_H: f32 = 104.0;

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
        VALUE
    }
}

fn serif(size: f32) -> FontId {
    FontId::new(size, theme::serif())
}

fn format(size: f32, color: Color32) -> egui::TextFormat {
    egui::TextFormat {
        font_id: serif(size),
        color,
        ..Default::default()
    }
}

/// The frame, with the header faintly tinted by the item's rarity.
pub fn frame<R>(ui: &mut Ui, accent: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let background = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::NONE
        .inner_margin(Margin {
            left: 16,
            right: 16,
            top: 14,
            bottom: 14,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            add(ui)
        });
    let rect = inner.response.rect;
    let glow = Rect::from_min_size(rect.min, vec2(rect.width(), rect.height().min(120.0)));
    let mut shapes = vec![
        gradient(rect, BG, BG_BOTTOM),
        gradient(glow.shrink(3.0), accent.gamma_multiply(0.10), Color32::TRANSPARENT),
        Shape::rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, EDGE), StrokeKind::Inside),
        Shape::rect_stroke(
            rect.shrink(1.0),
            CornerRadius::ZERO,
            Stroke::new(1.5, BORDER),
            StrokeKind::Inside,
        ),
        Shape::rect_stroke(
            rect.shrink(5.0),
            CornerRadius::ZERO,
            Stroke::new(1.0, BORDER_INNER),
            StrokeKind::Inside,
        ),
    ];
    corner_pieces(&mut shapes, rect.shrink(2.0));
    ui.painter().set(background, Shape::Vec(shapes));
    inner.inner
}

/// Bracket-shaped ornaments at the four corners.
fn corner_pieces(shapes: &mut Vec<Shape>, rect: Rect) {
    let len = 16.0;
    let stroke = Stroke::new(2.0, ORNAMENT);
    for (corner, dx, dy) in [
        (rect.left_top(), 1.0, 1.0),
        (rect.right_top(), -1.0, 1.0),
        (rect.left_bottom(), 1.0, -1.0),
        (rect.right_bottom(), -1.0, -1.0),
    ] {
        shapes.push(Shape::line(
            vec![
                corner + vec2(dx * len, 0.0),
                corner,
                corner + vec2(0.0, dy * len),
            ],
            stroke,
        ));
        shapes.push(diamond(corner + vec2(dx * 6.0, dy * 6.0), 2.5, ORNAMENT));
    }
}

/// Name (with the rarity sigil), type line, item power and the artwork.
pub fn header(
    ui: &mut Ui,
    name: &str,
    type_line: &str,
    stats: &[String],
    accent: Color32,
    image: Option<u64>,
) {
    let width = ui.available_width();
    let unique = {
        let t = type_line.to_lowercase();
        t.contains("unique") || t.contains("mythic")
    };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let text_width = if image.is_some() {
            width - IMAGE_W - 8.0
        } else {
            width
        };
        ui.vertical(|ui| {
            ui.set_width(text_width);
            ui.spacing_mut().item_spacing.y = 1.0;
            let mut job = LayoutJob::default();
            if unique {
                // Room for the sigil painted below.
                job.append("    ", 0.0, format(22.0, accent));
            }
            job.append(
                &name.to_uppercase(),
                0.0,
                egui::TextFormat {
                    font_id: FontId::new(24.0, theme::serif_bold()),
                    color: accent,
                    extra_letter_spacing: 1.5,
                    ..Default::default()
                },
            );
            job.wrap.max_width = text_width;
            let response = ui.add(egui::Label::new(job).wrap());
            if unique {
                let c = pos2(response.rect.left() + 9.0, response.rect.top() + 15.0);
                let painter = ui.painter();
                painter.circle_stroke(c, 7.5, Stroke::new(1.8, accent));
                painter.line_segment([c - vec2(0.0, 7.5), c + vec2(0.0, 7.5)], Stroke::new(1.5, accent));
                painter.line_segment([c - vec2(7.5, 0.0), c + vec2(7.5, 0.0)], Stroke::new(1.5, accent));
            }
            if !type_line.is_empty() {
                ui.label(
                    egui::RichText::new(type_line)
                        .font(serif(TEXT_SIZE))
                        .color(accent.gamma_multiply(0.82)),
                );
            }
            for s in stats {
                ui.label(egui::RichText::new(s).font(serif(TEXT_SIZE)).color(VALUE));
            }
        });
        if let Some(id) = image {
            let (slot, _) =
                ui.allocate_exact_size(vec2(IMAGE_W, IMAGE_H), Sense::hover());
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

/// Thin rule with the pair of small diamonds the game puts near its end.
pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
    let painter = ui.painter();
    let y = rect.center().y;
    let x = rect.left() + rect.width() * 0.72;
    painter.line_segment([pos2(rect.left(), y), pos2(x - 9.0, y)], Stroke::new(1.0, RULE));
    painter.line_segment([pos2(x + 9.0, y), pos2(rect.right(), y)], Stroke::new(1.0, RULE));
    for dx in [-4.5, 4.5] {
        painter.add(diamond_outline(pos2(x + dx, y), 3.5, Stroke::new(1.0, BORDER)));
    }
}

/// The big damage line of weapons.
pub fn headline(ui: &mut Ui, text: &str, note: Option<(String, Color32)>) {
    let mut job = LayoutJob::default();
    job.append(text, 0.0, format(21.5, VALUE));
    if let Some((note, color)) = note {
        job.append(&note, 8.0, format(17.0, color));
    }
    ui.label(job);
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

/// How a line relates to the build.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// As the game shows it.
    Normal,
    /// Wanted by the build.
    Wanted,
    /// Wanted, but not among the ideal ones.
    Partial,
    /// Not wanted: faded.
    Dim,
    /// The build tempers this affix.
    Tempered,
    /// The build wants it and the item lacks it.
    Missing,
    /// Aspect or unique power.
    Power,
}

/// Gutter marks, drawn as shapes so they look the same with any font.
#[derive(Clone, Copy)]
pub enum Mark {
    Bullet,
    /// Wanted by the build, with its priority.
    Priority(usize),
    Greater,
    Socket,
    Cross,
    Partial,
    Tempered,
    Power,
}

/// One tooltip line: the mark in the gutter, then the text colored like the
/// game (value in white, range in gray), shifted by the tone.
pub fn line(ui: &mut Ui, mark: Mark, tone: Tone, text: &str, tags: &[(String, Color32)]) {
    let width = ui.available_width();
    let (base, value, range, mark_color) = match tone {
        Tone::Normal => (TEXT, VALUE, RANGE, BULLET),
        Tone::Wanted => (GOOD_TEXT, VALUE, RANGE, GOOD),
        Tone::Partial => (PARTIAL, VALUE, RANGE, PARTIAL),
        Tone::Dim => (DIM, DIM, DIM.gamma_multiply(0.8), DIM),
        Tone::Tempered => (TEXT, VALUE, RANGE, theme::TEMPERED),
        Tone::Missing => (BAD, BAD, BAD.gamma_multiply(0.75), BAD),
        Tone::Power => (POWER, POWER_VALUE, RANGE, POWER),
    };
    let mark_color = match mark {
        Mark::Greater if tone == Tone::Tempered => theme::TEMPERED,
        Mark::Greater => theme::GREATER,
        _ => mark_color,
    };
    let background = ui.painter().add(Shape::Noop);
    let response = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let (gutter, _) = ui.allocate_exact_size(vec2(GUTTER, TEXT_SIZE + 5.0), Sense::hover());
        paint_mark(ui.painter(), gutter.center(), mark, mark_color);
        let mut job = styled(text, base, value, range, tone == Tone::Power);
        for (tag, tag_color) in tags {
            job.append(
                tag,
                8.0,
                egui::TextFormat {
                    font_id: FontId::new(12.0, theme::semibold()),
                    color: *tag_color,
                    valign: Align::Center,
                    ..Default::default()
                },
            );
        }
        job.wrap.max_width = width - GUTTER - 2.0;
        ui.add(egui::Label::new(job).wrap());
    });
    if tone == Tone::Wanted {
        // A soft band behind the lines the build wants.
        let band = response.response.rect.expand2(vec2(6.0, 1.0));
        ui.painter().set(
            background,
            Shape::rect_filled(band, CornerRadius::same(2), GOOD.gamma_multiply(0.07)),
        );
    }
}

/// Splits `text` into the game's colors: the leading value (or, in powers,
/// every number) in `value`, `[min - max]` ranges in `range`, the rest in `base`.
fn styled(text: &str, base: Color32, value: Color32, range: Color32, numbers: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut first = true;
    let mut plain = |job: &mut LayoutJob, s: &str| {
        for token in s.split_inclusive(' ') {
            let has_digit = token.chars().any(|c| c.is_ascii_digit());
            let color = if has_digit && (numbers || first) {
                value
            } else {
                base
            };
            if !token.trim().is_empty() {
                first = false;
            }
            job.append(token, 0.0, format(TEXT_SIZE, color));
        }
    };
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        plain(&mut job, &rest[..start]);
        let mut end = rest[start..].find(']').map_or(rest.len(), |e| start + e + 1);
        if rest[end..].starts_with('%') {
            end += 1;
        }
        job.append(&rest[start..end], 0.0, format(TEXT_SIZE, range));
        rest = &rest[end..];
    }
    plain(&mut job, rest);
    job
}

/// Right-aligned lines at the bottom, like the game's requirements block.
pub fn footer(ui: &mut Ui, lines: &[(String, Color32)]) {
    ui.with_layout(egui::Layout::top_down(Align::Max), |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        for (text, color) in lines {
            ui.add(
                egui::Label::new(egui::RichText::new(text).font(serif(17.0)).color(*color))
                    .wrap(),
            );
        }
    });
}

/// The bar above the tooltip, like the game's EQUIPPED header.
pub fn banner(ui: &mut Ui, text: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let painter = ui.painter();
    painter.add(gradient(
        rect,
        Color32::from_rgb(0x3A, 0x36, 0x31),
        Color32::from_rgb(0x22, 0x20, 0x1D),
    ));
    painter.rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    painter.rect_stroke(
        rect.shrink(1.0),
        CornerRadius::ZERO,
        Stroke::new(1.0, Color32::from_rgb(0x5E, 0x57, 0x4E)),
        StrokeKind::Inside,
    );
    let mut job = LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        egui::TextFormat {
            font_id: FontId::new(18.0, theme::serif()),
            color,
            extra_letter_spacing: 2.5,
            ..Default::default()
        },
    );
    let galley = painter.layout_job(job);
    let text_rect = Align2::CENTER_CENTER.anchor_size(rect.center(), galley.size());
    painter.galley(text_rect.min, galley, color);
    let y = rect.center().y;
    let grey = Color32::from_rgb(0x8E, 0x86, 0x7B);
    painter.add(diamond(pos2(rect.left() + 12.0, y), 3.5, grey));
    painter.add(diamond(pos2(rect.right() - 12.0, y), 3.5, grey));
}

fn paint_mark(painter: &egui::Painter, center: Pos2, mark: Mark, color: Color32) {
    let s = Stroke::new(2.0, color);
    match mark {
        Mark::Bullet => {
            painter.add(diamond(center, 3.0, color));
        }
        Mark::Priority(n) => {
            painter.circle_filled(center, 8.5, color.gamma_multiply(0.22));
            painter.circle_stroke(center, 8.5, Stroke::new(1.2, color));
            painter.text(
                center + vec2(0.0, 0.5),
                Align2::CENTER_CENTER,
                n.to_string(),
                FontId::new(11.5, theme::semibold()),
                color,
            );
        }
        Mark::Greater => {
            painter.add(diamond(center, 5.5, color));
        }
        Mark::Socket => {
            painter.circle_filled(center, 7.0, Color32::BLACK);
            painter.circle_stroke(center, 7.0, Stroke::new(1.2, color));
        }
        Mark::Cross => {
            painter.line_segment([center + vec2(-4.0, -4.0), center + vec2(4.0, 4.0)], s);
            painter.line_segment([center + vec2(-4.0, 4.0), center + vec2(4.0, -4.0)], s);
        }
        Mark::Partial => {
            painter.line_segment([center + vec2(-5.0, 0.0), center + vec2(5.0, 0.0)], s);
        }
        Mark::Tempered => {
            painter.add(diamond_outline(center, 5.0, Stroke::new(1.5, color)));
        }
        Mark::Power => {
            // Four-pointed star: two thin diamonds.
            for (a, b) in [
                (vec2(0.0, 6.5), vec2(2.0, 0.0)),
                (vec2(6.5, 0.0), vec2(0.0, 2.0)),
            ] {
                painter.add(Shape::convex_polygon(
                    vec![center - a, center + b, center + a, center - b],
                    color,
                    Stroke::NONE,
                ));
            }
        }
    }
}

fn diamond_points(center: Pos2, half: f32) -> Vec<Pos2> {
    vec![
        center + vec2(0.0, -half),
        center + vec2(half, 0.0),
        center + vec2(0.0, half),
        center + vec2(-half, 0.0),
    ]
}

fn diamond(center: Pos2, half: f32, fill: Color32) -> Shape {
    Shape::convex_polygon(diamond_points(center, half), fill, Stroke::NONE)
}

fn diamond_outline(center: Pos2, half: f32, stroke: Stroke) -> Shape {
    Shape::closed_line(diamond_points(center, half), stroke)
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

    #[test]
    fn colors_value_range_and_text() {
        let job = styled("+169 Intelligence +[150 - 180]", TEXT, VALUE, RANGE, false);
        let parts: Vec<(&str, Color32)> = job
            .sections
            .iter()
            .map(|s| (&job.text[s.byte_range.start.0..s.byte_range.end.0], s.format.color))
            .collect();
        assert_eq!(parts[0], ("+169 ", VALUE));
        // Neighbours with the same format are merged by egui.
        assert_eq!(parts[1], ("Intelligence +", TEXT));
        assert_eq!(parts[2], ("[150 - 180]", RANGE));

        let job = styled("you deal 21.0%[x] [15.0 - 25.0]% more", POWER, POWER_VALUE, RANGE, true);
        let blue: Vec<&str> = job
            .sections
            .iter()
            .filter(|s| s.format.color == POWER_VALUE)
            .map(|s| &job.text[s.byte_range.start.0..s.byte_range.end.0])
            .collect();
        assert_eq!(blue, ["21.0%"]);
    }
}
