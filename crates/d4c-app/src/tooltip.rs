//! Item tooltips drawn the way the game (and Maxroll's planner) draws them:
//! the game's tooltip textures as 9-slices, its fonts (Exocet for names,
//! DiabloSerif for text), its list bullets and colors. Sizes are in `em`, with
//! the tooltip 20.3em wide, as in Maxroll's stylesheet.
//!
//! The art and fonts arrive in the background (see `icons`); until then the
//! tooltip is drawn with plain shapes and a system serif.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Margin, Mesh, Rect, Sense, Shape, Stroke,
    StrokeKind, TextureHandle, Ui, pos2, text::LayoutJob, vec2,
};

use crate::icons::{self, FrameKind, UiAsset};
use crate::theme::{self, D4_BODY, D4_HEADER, D4_TITLE};

/// Tooltip width in em.
pub const WIDTH_EM: f32 = 20.3;
/// How far the ornate border reaches outside the tooltip, in em.
const OUTSET_EM: f32 = 0.6;

// Colors from Maxroll's stylesheet (`d4-color-*`).
const TEXT: Color32 = Color32::from_rgb(0xB8, 0xAF, 0xA1);
const WHITE: Color32 = Color32::from_rgb(0xE3, 0xE0, 0xD9);
const RANGE: Color32 = Color32::from_rgb(0x88, 0x88, 0x88);
const BLUE: Color32 = Color32::from_rgb(0x7C, 0x7C, 0xFB);
const UNIQUE: Color32 = Color32::from_rgb(0xDC, 0xA7, 0x79);
const MYTHIC: Color32 = Color32::from_rgb(0xDC, 0x9B, 0xF2);
const LEGENDARY: Color32 = Color32::from_rgb(0xFF, 0x80, 0x00);
const RARE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0x00);
const SET: Color32 = Color32::from_rgb(0x00, 0xFF, 0x00);
const BG: Color32 = Color32::from_rgb(0x1E, 0x1B, 0x18);

// Our marks on top of the game's look.
pub const DIM: Color32 = Color32::from_rgb(0x6A, 0x65, 0x60);
pub const GOOD: Color32 = Color32::from_rgb(0x7E, 0xD8, 0x6C);
const GOOD_TEXT: Color32 = Color32::from_rgb(0xC8, 0xE6, 0xBC);
pub const PARTIAL: Color32 = Color32::from_rgb(0xDA, 0xC2, 0x6C);
pub const BAD: Color32 = Color32::from_rgb(0xE8, 0x6A, 0x5A);
pub const BODY: Color32 = TEXT;

/// The frame kind from a type line (`Ancestral Unique Mace`).
pub fn kind_of(type_line: &str) -> FrameKind {
    let has = |w: &str| {
        type_line
            .split_whitespace()
            .any(|t| t.eq_ignore_ascii_case(w))
    };
    if has("mythic") {
        FrameKind::Mythic
    } else if has("unique") {
        FrameKind::Unique
    } else if has("legendary") {
        FrameKind::Legendary
    } else if has("rare") {
        FrameKind::Rare
    } else if has("magic") {
        FrameKind::Magic
    } else if has("set") {
        FrameKind::Set
    } else {
        FrameKind::Common
    }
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
    /// The build wants it and the item lacks it.
    Missing,
    /// Aspect or unique power.
    Power,
}

/// What goes in front of a line.
#[derive(Clone, Copy)]
pub enum Mark {
    /// The game's affix bullet.
    Bullet,
    Greater,
    Tempered,
    /// Aspect or unique power.
    Power,
    Socket,
    /// A socket with its gem or rune, drawn with the game image (falls back to [`Mark::Socket`]).
    Icon(u64),
    /// Wanted by the build, with its priority.
    Priority(usize),
    Cross,
    Partial,
}

/// One tooltip's look: its rarity and its text size.
#[derive(Clone, Copy)]
pub struct Tip {
    pub kind: FrameKind,
    /// Text size in points; everything else scales with it.
    pub em: f32,
}

impl Tip {
    pub fn new(kind: FrameKind, em: f32) -> Self {
        Self { kind, em }
    }

    /// The tip whose frame (with the ornate border) fits `width`.
    pub fn fitting(kind: FrameKind, width: f32) -> Self {
        Self::new(kind, width / (WIDTH_EM + 2.0 * OUTSET_EM))
    }

    /// Width taken by the tooltip, its ornate border included.
    pub fn outer_width(&self) -> f32 {
        (WIDTH_EM + 2.0 * OUTSET_EM) * self.em
    }

    pub fn name_color(&self) -> Color32 {
        match self.kind {
            FrameKind::Common => WHITE,
            FrameKind::Magic => BLUE,
            FrameKind::Rare => RARE,
            FrameKind::Legendary => LEGENDARY,
            FrameKind::Unique => UNIQUE,
            FrameKind::Mythic => MYTHIC,
            FrameKind::Set => SET,
        }
    }

    fn font(&self, family: &str, size_em: f32) -> FontId {
        FontId::new(self.em * size_em, theme::d4(family))
    }

    fn format(&self, color: Color32) -> egui::TextFormat {
        egui::TextFormat {
            font_id: self.font(D4_BODY, 1.0),
            color,
            ..Default::default()
        }
    }

    /// The tooltip: game ground, rarity frame, content, then the ornate border.
    pub fn frame<R>(&self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        let em = self.em;
        let outset = OUTSET_EM * em;
        let width = WIDTH_EM * em;
        let ground = ui.painter().add(Shape::Noop);
        let inner = egui::Frame::NONE
            .inner_margin(Margin::same(outset.round() as i8))
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(Margin {
                        left: (1.2 * em) as i8,
                        right: (1.2 * em) as i8,
                        top: (1.3 * em) as i8,
                        bottom: (1.1 * em) as i8,
                    })
                    .show(ui, |ui| {
                        ui.set_width(width - 2.4 * em);
                        ui.spacing_mut().item_spacing.y = 0.15 * em;
                        add(ui)
                    })
            })
            .inner;
        let rect = inner.response.rect;

        let mut shapes = Vec::new();
        match icons::ui(UiAsset::TooltipBase) {
            Some(t) => shapes.extend(nine_slice(&t, rect, 76.0, 1.9 * em, true)),
            None => shapes.push(Shape::rect_filled(rect, CornerRadius::ZERO, BG)),
        }
        if let Some(t) = icons::ui(UiAsset::Frame(self.kind)) {
            shapes.extend(nine_slice(&t, rect, 128.0, 3.2 * em, true));
        }
        ui.painter().set(ground, Shape::Vec(shapes));
        match icons::ui(UiAsset::TooltipFrame) {
            Some(t) => {
                for shape in nine_slice(&t, rect.expand(outset), 124.0, 3.1 * em, false) {
                    ui.painter().add(shape);
                }
            }
            None => {
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.5, Color32::from_rgb(0x8A, 0x71, 0x53)),
                    StrokeKind::Inside,
                );
            }
        }
        inner.inner
    }

    /// Name, type line and stats, with the artwork at the top right.
    pub fn header(
        &self,
        ui: &mut Ui,
        name: &str,
        type_line: &str,
        stats: &[(String, Color32)],
        image: Option<u64>,
        greater: usize,
    ) {
        let em = self.em;
        let width = ui.available_width();
        let image_size = vec2(3.6 * em, 4.6 * em);
        let color = self.name_color();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.3 * em;
            let text_width = if image.is_some() {
                width - image_size.x - 0.3 * em
            } else {
                width
            };
            ui.vertical(|ui| {
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y = 0.05 * em;
                let mut job = LayoutJob::default();
                job.append(
                    // The game writes names in capitals (Exocet's lowercase is odd: "m").
                    &name.to_uppercase(),
                    0.0,
                    egui::TextFormat {
                        font_id: self.font(D4_TITLE, 1.2),
                        color,
                        extra_letter_spacing: -0.06 * 1.2 * em,
                        ..Default::default()
                    },
                );
                job.wrap.max_width = text_width;
                let galley = ui.painter().layout_job(job);
                let last_row = galley.rows.last().map(|r| r.rect());
                let response = ui.add(egui::Label::new(galley));
                // The game puts one greater-affix burst after the name per GA.
                if greater > 0 {
                    let size = 0.9 * em;
                    let step = size + 0.15 * em;
                    let icons_w = greater as f32 * step;
                    let start = match last_row {
                        Some(row) if row.right() + 0.3 * em + icons_w <= text_width => pos2(
                            response.rect.left() + row.right() + 0.3 * em,
                            response.rect.top() + row.center().y - size / 2.0,
                        ),
                        _ => {
                            let (slot, _) =
                                ui.allocate_exact_size(vec2(icons_w, size), Sense::hover());
                            slot.min
                        }
                    };
                    for i in 0..greater {
                        let cell = Rect::from_min_size(
                            start + vec2(i as f32 * step, 0.0),
                            vec2(size, size),
                        );
                        self.paint_mark(ui.painter(), cell, Mark::Greater, Tone::Normal);
                    }
                }
                if !type_line.is_empty() {
                    ui.label(
                        egui::RichText::new(type_line)
                            .font(self.font(D4_BODY, 1.0))
                            .color(color.gamma_multiply(0.75)),
                    );
                }
                for (text, c) in stats {
                    ui.label(
                        egui::RichText::new(text)
                            .font(self.font(D4_BODY, 1.0))
                            .color(*c),
                    );
                }
            });
            if let Some(id) = image {
                let (slot, _) = ui.allocate_exact_size(image_size, Sense::hover());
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

    /// The game's separator rule.
    pub fn separator(&self, ui: &mut Ui) {
        let em = self.em;
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 1.1 * em), Sense::hover());
        let w = (17.9 * em).min(rect.width());
        let line = Rect::from_center_size(rect.center(), vec2(w, 0.5 * em));
        match icons::ui(UiAsset::Headers) {
            Some(t) => {
                let h = t.size_vec2().y;
                ui.painter().image(
                    t.id(),
                    line,
                    Rect::from_min_max(pos2(0.0, 32.0 / h), pos2(1.0, 42.0 / h)),
                    Color32::WHITE,
                );
            }
            None => {
                ui.painter().line_segment(
                    [line.left_center(), line.right_center()],
                    Stroke::new(1.0, Color32::from_rgb(0x52, 0x46, 0x39)),
                );
            }
        }
    }

    /// The bar above the tooltip, like the game's EQUIPPED header.
    pub fn banner(&self, ui: &mut Ui, text: &str, color: Color32) {
        let em = self.em;
        let outset = OUTSET_EM * em;
        let (slot, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 1.9 * em), Sense::hover());
        let rect = slot.shrink2(vec2(outset, 0.0));
        let painter = ui.painter();
        match icons::ui(UiAsset::Headers) {
            Some(t) => {
                let h = t.size_vec2().y;
                painter.image(
                    t.id(),
                    rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 32.0 / h)),
                    Color32::WHITE,
                );
            }
            None => {
                painter.rect_filled(
                    rect,
                    CornerRadius::ZERO,
                    Color32::from_rgb(0x2C, 0x29, 0x25),
                );
            }
        }
        let mut job = LayoutJob::default();
        job.append(
            &text.to_uppercase(),
            0.0,
            egui::TextFormat {
                font_id: self.font(D4_HEADER, 0.95),
                color,
                extra_letter_spacing: 0.08 * em,
                ..Default::default()
            },
        );
        let galley = painter.layout_job(job);
        let pos = Align2::CENTER_CENTER
            .anchor_size(rect.center(), galley.size())
            .min;
        painter.galley(pos, galley, color);
    }

    /// The big damage line of weapons.
    pub fn headline(&self, ui: &mut Ui, text: &str, note: Option<(String, Color32)>) {
        let mut job = LayoutJob::default();
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: self.font(D4_BODY, 1.1),
                color: Color32::WHITE,
                ..Default::default()
            },
        );
        if let Some((note, color)) = note {
            job.append(&note, 0.4 * self.em, self.format(color));
        }
        ui.label(job);
    }

    /// Small capitals over a group of lines.
    pub fn section(&self, ui: &mut Ui, text: &str) {
        let mut job = LayoutJob::default();
        job.append(
            &text.to_uppercase(),
            0.0,
            egui::TextFormat {
                font_id: self.font(D4_HEADER, 0.75),
                color: DIM,
                extra_letter_spacing: 0.06 * self.em,
                ..Default::default()
            },
        );
        ui.label(job);
    }

    /// One list line: the bullet, then the text colored like the game (value
    /// in white, range in gray, power numbers in blue), shifted by the tone.
    pub fn line(
        &self,
        ui: &mut Ui,
        mark: Mark,
        tone: Tone,
        text: &str,
        tags: &[(String, Color32)],
    ) {
        let em = self.em;
        let width = ui.available_width();
        let (base, value, range) = match tone {
            Tone::Normal => (TEXT, WHITE, RANGE),
            Tone::Wanted => (GOOD_TEXT, WHITE, RANGE),
            Tone::Partial => (PARTIAL, WHITE, RANGE),
            Tone::Dim => (DIM, DIM, DIM.gamma_multiply(0.8)),
            Tone::Missing => (BAD, BAD, BAD.gamma_multiply(0.75)),
            Tone::Power => (UNIQUE, BLUE, RANGE),
        };
        let band = ui.painter().add(Shape::Noop);
        let gutter_w = 1.4 * em;
        let response = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (gutter, _) = ui.allocate_exact_size(vec2(gutter_w, 1.25 * em), Sense::hover());
            let cell = Rect::from_min_size(
                pos2(gutter.left() + 0.1 * em, gutter.top() + 0.1 * em),
                vec2(1.2 * em, 1.2 * em),
            );
            self.paint_mark(ui.painter(), cell, mark, tone);
            let mut job = styled(text, self.format(base), value, range, tone == Tone::Power);
            for (tag, color) in tags {
                job.append(
                    tag,
                    0.4 * em,
                    egui::TextFormat {
                        font_id: FontId::new(0.62 * em, theme::semibold()),
                        color: *color,
                        valign: Align::Center,
                        ..Default::default()
                    },
                );
            }
            job.wrap.max_width = width - gutter_w;
            ui.add(egui::Label::new(job).wrap());
        });
        if tone == Tone::Wanted {
            // A soft band behind the lines the build wants.
            let rect = response.response.rect.expand2(vec2(0.3 * em, 0.05 * em));
            ui.painter().set(
                band,
                Shape::rect_filled(rect, CornerRadius::same(2), GOOD.gamma_multiply(0.08)),
            );
        }
    }

    fn paint_mark(&self, painter: &egui::Painter, cell: Rect, mark: Mark, tone: Tone) {
        let center = cell.center();
        let em = self.em;
        let mark = match mark {
            Mark::Icon(id) => match icons::icon(id) {
                Some(t) => {
                    let rect = Rect::from_center_size(center, cell.size() * 1.15);
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    painter.image(t.id(), rect, uv, Color32::WHITE);
                    return;
                }
                None => Mark::Socket,
            },
            other => other,
        };
        // Cells of the game's bullet sprite (11 x 2).
        let sprite_cell = match mark {
            Mark::Bullet => Some((1, 0)),
            // The burst the game puts on greater affixes.
            Mark::Greater => Some((1, 1)),
            Mark::Tempered => Some((2, 1)),
            Mark::Power => Some(match self.kind {
                FrameKind::Legendary => (2, 0),
                _ => (10, 1),
            }),
            _ => None,
        };
        if let Some((col, row)) = sprite_cell
            && let Some(t) = icons::ui(UiAsset::Bullets)
        {
            let tint = if tone == Tone::Dim {
                Color32::from_gray(110)
            } else {
                Color32::WHITE
            };
            let (cw, ch) = (1.0 / 11.0, 0.5);
            let uv = Rect::from_min_size(pos2(col as f32 * cw, row as f32 * ch), vec2(cw, ch));
            painter.image(t.id(), cell, uv, tint);
            return;
        }
        let color = match (mark, tone) {
            (Mark::Priority(_), _) => GOOD,
            (Mark::Partial, _) => PARTIAL,
            (_, Tone::Missing) => BAD,
            (Mark::Greater, _) => theme::GREATER,
            (Mark::Tempered, _) => theme::TEMPERED,
            (Mark::Power, _) => UNIQUE,
            (_, Tone::Dim) => DIM,
            _ => TEXT,
        };
        let s = Stroke::new((0.1 * em).max(1.5), color);
        let r = 0.42 * em;
        match mark {
            Mark::Priority(n) => {
                painter.circle_filled(center, r, color.gamma_multiply(0.22));
                painter.circle_stroke(center, r, Stroke::new(1.2, color));
                painter.text(
                    center + vec2(0.0, 0.03 * em),
                    Align2::CENTER_CENTER,
                    n.to_string(),
                    FontId::new(0.6 * em, theme::semibold()),
                    color,
                );
            }
            Mark::Cross => {
                let d = 0.22 * em;
                painter.line_segment([center + vec2(-d, -d), center + vec2(d, d)], s);
                painter.line_segment([center + vec2(-d, d), center + vec2(d, -d)], s);
            }
            Mark::Partial => {
                painter.line_segment(
                    [center - vec2(0.25 * em, 0.0), center + vec2(0.25 * em, 0.0)],
                    s,
                );
            }
            Mark::Socket | Mark::Icon(_) => {
                painter.circle_filled(center, 0.4 * em, Color32::BLACK);
                painter.circle_stroke(center, 0.4 * em, Stroke::new(1.2, RANGE));
            }
            Mark::Bullet | Mark::Greater | Mark::Tempered | Mark::Power => {
                let half = if matches!(mark, Mark::Bullet) {
                    0.15
                } else {
                    0.28
                } * em;
                painter.add(Shape::convex_polygon(
                    vec![
                        center + vec2(0.0, -half),
                        center + vec2(half, 0.0),
                        center + vec2(0.0, half),
                        center + vec2(-half, 0.0),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        }
    }

    /// Right-aligned lines at the bottom, like the game's requirements block.
    pub fn footer(&self, ui: &mut Ui, lines: &[(String, Color32)]) {
        ui.with_layout(egui::Layout::top_down(Align::Max), |ui| {
            ui.spacing_mut().item_spacing.y = 0.05 * self.em;
            for (text, color) in lines {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text)
                            .font(self.font(D4_BODY, 0.9))
                            .color(*color),
                    )
                    .wrap(),
                );
            }
        });
    }
}

/// Splits `text` into the game's colors: the leading value (or, in powers,
/// every number) in `value`, `[min - max]` ranges in `range`, the rest in the
/// base format's color.
fn styled(
    text: &str,
    base: egui::TextFormat,
    value: Color32,
    range: Color32,
    numbers: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let with = |color: Color32| egui::TextFormat {
        color,
        ..base.clone()
    };
    let mut first = true;
    let mut plain = |job: &mut LayoutJob, s: &str| {
        for token in s.split_inclusive(' ') {
            let has_digit = token.chars().any(|c| c.is_ascii_digit());
            let color = if has_digit && (numbers || first) {
                value
            } else {
                base.color
            };
            if !token.trim().is_empty() {
                first = false;
            }
            job.append(token, 0.0, with(color));
        }
    };
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        plain(&mut job, &rest[..start]);
        let mut end = rest[start..]
            .find(']')
            .map_or(rest.len(), |e| start + e + 1);
        if rest[end..].starts_with('%') {
            end += 1;
        }
        job.append(&rest[start..end], 0.0, with(range));
        rest = &rest[end..];
    }
    plain(&mut job, rest);
    job
}

/// CSS `border-image` with `stretch`: corners of `slice` texture pixels drawn
/// `border` points wide, edges stretched, and the center when `fill`.
fn nine_slice(
    texture: &TextureHandle,
    rect: Rect,
    slice: f32,
    border: f32,
    fill: bool,
) -> Vec<Shape> {
    let size = texture.size_vec2();
    let b = border.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let xs = [rect.left(), rect.left() + b, rect.right() - b, rect.right()];
    let ys = [rect.top(), rect.top() + b, rect.bottom() - b, rect.bottom()];
    let us = [0.0, slice / size.x, 1.0 - slice / size.x, 1.0];
    let vs = [0.0, slice / size.y, 1.0 - slice / size.y, 1.0];
    let mut mesh = Mesh::with_texture(texture.id());
    for row in 0..3 {
        for col in 0..3 {
            if row == 1 && col == 1 && !fill {
                continue;
            }
            mesh.add_rect_with_uv(
                Rect::from_min_max(pos2(xs[col], ys[row]), pos2(xs[col + 1], ys[row + 1])),
                Rect::from_min_max(pos2(us[col], vs[row]), pos2(us[col + 1], vs[row + 1])),
                Color32::WHITE,
            );
        }
    }
    vec![Shape::mesh(mesh)]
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

    fn parts(job: &LayoutJob) -> Vec<(&str, Color32)> {
        job.sections
            .iter()
            .map(|s| {
                (
                    &job.text[s.byte_range.start.0..s.byte_range.end.0],
                    s.format.color,
                )
            })
            .collect()
    }

    #[test]
    fn formats_thousands() {
        assert_eq!(thousands(1883.4), "1,883");
        assert_eq!(thousands(144927.0), "144,927");
        assert_eq!(thousands(900.0), "900");
        assert_eq!(thousands(-1234.0), "-1,234");
    }

    #[test]
    fn colors_value_range_and_text() {
        let base = egui::TextFormat {
            color: TEXT,
            ..Default::default()
        };
        let job = styled(
            "+169 Intelligence +[150 - 180]",
            base.clone(),
            WHITE,
            RANGE,
            false,
        );
        let p = parts(&job);
        assert_eq!(p[0], ("+169 ", WHITE));
        // Neighbours with the same format are merged by egui.
        assert_eq!(p[1], ("Intelligence +", TEXT));
        assert_eq!(p[2], ("[150 - 180]", RANGE));

        let job = styled(
            "you deal 21.0%[x] [15.0 - 25.0]% more",
            base,
            BLUE,
            RANGE,
            true,
        );
        let blue: Vec<&str> = parts(&job)
            .into_iter()
            .filter(|(_, c)| *c == BLUE)
            .map(|(t, _)| t)
            .collect();
        assert_eq!(blue, ["21.0%"]);
    }

    #[test]
    fn frame_kind_from_type_line() {
        assert!(matches!(
            kind_of("Ancestral Unique Mace"),
            FrameKind::Unique
        ));
        assert!(matches!(kind_of("Mythic Unique Helm"), FrameKind::Mythic));
        assert!(matches!(
            kind_of("Ancestral Legendary Ring"),
            FrameKind::Legendary
        ));
        assert!(matches!(kind_of("Ancestral Rare Sword"), FrameKind::Rare));
        assert!(matches!(kind_of("Boots"), FrameKind::Common));
    }
}
