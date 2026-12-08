//! Look of the app, after Flood: graphite ground, one mint accent, IBM Plex
//! type. Game colors (item rarity, skill tree) stay as the game shows them.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText,
    Shadow, Stroke, TextStyle,
};

pub const BG: Color32 = Color32::from_rgb(0x0E, 0x10, 0x13);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x12, 0x14, 0x18);
pub const PANEL: Color32 = Color32::from_rgb(0x16, 0x19, 0x1E);
pub const PANEL_HOVER: Color32 = Color32::from_rgb(0x1A, 0x1E, 0x24);
pub const WELL: Color32 = Color32::from_rgb(0x0B, 0x0D, 0x10);
pub const LINE: Color32 = Color32::from_rgb(0x23, 0x27, 0x2E);
pub const LINE2: Color32 = Color32::from_rgb(0x2C, 0x31, 0x3A);
pub const LINE3: Color32 = Color32::from_rgb(0x3A, 0x40, 0x4A);
pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xED);
pub const TEXT2: Color32 = Color32::from_rgb(0xB4, 0xBA, 0xC4);
pub const MUTED: Color32 = Color32::from_rgb(0x9A, 0xA1, 0xAC);
pub const ACCENT: Color32 = Color32::from_rgb(0x5E, 0xE6, 0xA8);
pub const ACCENT_BG: Color32 = Color32::from_rgb(0x1D, 0x2A, 0x25);
pub const ACCENT_BORDER: Color32 = Color32::from_rgb(0x3E, 0x8F, 0x6B);
pub const WARN: Color32 = Color32::from_rgb(0xF2, 0xB0, 0x4A);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x9C, 0x85);

/// Game colors.
pub const LEGENDARY: Color32 = Color32::from_rgb(0xF0, 0x8A, 0x2E);
pub const UNIQUE: Color32 = Color32::from_rgb(0xC8, 0xA8, 0x6A);
pub const MYTHIC: Color32 = Color32::from_rgb(0xC9, 0x8B, 0xF0);
pub const SET: Color32 = Color32::from_rgb(0x55, 0xD0, 0x7A);
pub const GREATER: Color32 = Color32::from_rgb(0xEB, 0xBE, 0x5A);
pub const TEMPERED: Color32 = Color32::from_rgb(0x6E, 0xAA, 0xEB);
pub const BLOOD: Color32 = Color32::from_rgb(0xB0, 0x22, 0x22);

const SEMIBOLD: &str = "semibold";

/// Font families of the game-like tooltips. The game's own fonts are put in
/// front of them once downloaded (see `icons`); until then a system serif
/// stands in.
pub const D4_BODY: &str = "d4-body";
pub const D4_ITALIC: &str = "d4-italic";
/// Item names (Exocet).
pub const D4_TITLE: &str = "d4-title";
/// Header bars like EQUIPPED.
pub const D4_HEADER: &str = "d4-header";

pub fn semibold() -> FontFamily {
    FontFamily::Name(SEMIBOLD.into())
}

pub fn d4(family: &str) -> FontFamily {
    FontFamily::Name(family.into())
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        (
            "plex",
            &include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf")[..],
        ),
        (
            SEMIBOLD,
            &include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf")[..],
        ),
        (
            "plex-mono",
            &include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    // Keep egui's fonts after Plex for symbols Plex lacks (◆, ✔, ★...).
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "plex".into());
    fonts
        .families
        .get_mut(&FontFamily::Monospace)
        .unwrap()
        .insert(0, "plex-mono".into());
    fonts.families.insert(
        semibold(),
        std::iter::once(SEMIBOLD.to_string())
            .chain(fallback.clone())
            .collect(),
    );
    // Stand-ins for the game fonts, read from the system (not shipped):
    // Palatino is closest, Georgia next, Plex last.
    let fonts_dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("Fonts");
    for (name, files) in [
        ("sys-serif", ["pala.ttf", "georgia.ttf"]),
        ("sys-serif-bold", ["palab.ttf", "georgiab.ttf"]),
        ("sys-serif-italic", ["palai.ttf", "georgiai.ttf"]),
    ] {
        if let Some(bytes) = files
            .iter()
            .find_map(|file| std::fs::read(fonts_dir.join(file)).ok())
        {
            fonts
                .font_data
                .insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        }
    }
    for (family, stand_in) in [
        (D4_BODY, "sys-serif"),
        (D4_ITALIC, "sys-serif-italic"),
        (D4_TITLE, "sys-serif-bold"),
        (D4_HEADER, "sys-serif"),
    ] {
        let first = if fonts.font_data.contains_key(stand_in) {
            stand_in
        } else {
            "plex"
        };
        fonts.families.insert(
            d4(family),
            std::iter::once(first.to_string())
                .chain(fallback.iter().cloned())
                .collect(),
        );
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);

    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
            (TextStyle::Heading, FontId::new(22.0, semibold())),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.combo_width = 180.0;

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = None;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE2);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_shadow = Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(120),
        };
        v.popup_shadow = v.window_shadow;
        v.extreme_bg_color = WELL;
        v.text_edit_bg_color = Some(BG);
        v.faint_bg_color = PANEL;
        v.code_bg_color = WELL;
        v.hyperlink_color = ACCENT;
        v.warn_fg_color = WARN;
        v.error_fg_color = DANGER;
        v.selection.bg_fill = ACCENT_BG;
        v.selection.stroke = Stroke::new(1.0, ACCENT);

        let radius = CornerRadius::same(8);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = PANEL;
        w.noninteractive.weak_bg_fill = PANEL;
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT2);
        w.noninteractive.corner_radius = radius;
        w.inactive.bg_fill = PANEL;
        w.inactive.weak_bg_fill = PANEL;
        w.inactive.bg_stroke = Stroke::new(1.0, LINE2);
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.corner_radius = radius;
        w.hovered.bg_fill = PANEL_HOVER;
        w.hovered.weak_bg_fill = Color32::from_rgb(0x1C, 0x20, 0x26);
        w.hovered.bg_stroke = Stroke::new(1.0, LINE3);
        w.hovered.fg_stroke = Stroke::new(1.0, TEXT);
        w.hovered.corner_radius = radius;
        w.hovered.expansion = 0.0;
        w.active.bg_fill = ACCENT_BG;
        w.active.weak_bg_fill = ACCENT_BG;
        w.active.bg_stroke = Stroke::new(1.0, ACCENT_BORDER);
        w.active.fg_stroke = Stroke::new(1.0, TEXT);
        w.active.corner_radius = radius;
        w.active.expansion = 0.0;
        w.open.bg_fill = PANEL_HOVER;
        w.open.weak_bg_fill = PANEL_HOVER;
        w.open.bg_stroke = Stroke::new(1.0, LINE3);
        w.open.fg_stroke = Stroke::new(1.0, TEXT);
        w.open.corner_radius = radius;
    });
}

/// Rounded panel with a hairline border.
pub fn card() -> egui::Frame {
    egui::Frame::NONE
        .fill(PANEL)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
}

/// One-line notice in the warning color, e.g. what an imported guide lacks.
pub fn notice(ui: &mut egui::Ui, text: &str) {
    egui::Frame::NONE
        .fill(WARN.gamma_multiply(0.08))
        .stroke(Stroke::new(1.0, WARN.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).size(12.5).color(WARN));
        });
}

/// Small uppercase-style label above a section.
pub fn eyebrow(text: impl Into<String>) -> RichText {
    RichText::new(text.into().to_uppercase())
        .size(11.0)
        .color(MUTED)
        .extra_letter_spacing(1.0)
}

pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).family(semibold())
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(MUTED)
}

/// Page title with its eyebrow, like Flood's page header.
pub fn page_header(ui: &mut egui::Ui, eyebrow_text: &str, title: &str) {
    ui.label(eyebrow(eyebrow_text));
    ui.label(
        RichText::new(title)
            .family(semibold())
            .size(26.0)
            .color(TEXT),
    );
}

/// A navigation entry of the sidebar.
pub fn nav_item(ui: &mut egui::Ui, icon: &str, label: &str, active: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 40.0), egui::Sense::click());
    let fill = if active {
        ACCENT_BG
    } else if response.hovered() {
        Color32::from_rgb(0x18, 0x1B, 0x20)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), fill);
    painter.text(
        rect.left_center() + egui::vec2(14.0, 0.0),
        egui::Align2::LEFT_CENTER,
        icon,
        FontId::proportional(16.0),
        if active { ACCENT } else { TEXT2 },
    );
    painter.text(
        rect.left_center() + egui::vec2(42.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::new(
            14.0,
            if active {
                semibold()
            } else {
                FontFamily::Proportional
            },
        ),
        if active { TEXT } else { TEXT2 },
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One choice out of a few, as joined buttons (Flood's `Segmented`).
pub fn segmented(ui: &mut egui::Ui, options: &[&str], selected: &mut usize) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(BG)
        .stroke(Stroke::new(1.0, LINE2))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            // In a right-to-left parent, lay out from the end so the order reads left to right.
            let rtl = ui.layout().prefer_right_to_left();
            ui.horizontal(|ui| {
                let mut order: Vec<(usize, &&str)> = options.iter().enumerate().collect();
                if rtl {
                    order.reverse();
                }
                for (i, option) in order {
                    let on = i == *selected;
                    let text =
                        RichText::new(*option)
                            .size(13.0)
                            .color(if on { TEXT } else { TEXT2 });
                    let button = egui::Button::new(text)
                        .fill(if on { ACCENT_BG } else { Color32::TRANSPARENT })
                        .stroke(if on {
                            Stroke::new(1.0, ACCENT_BORDER)
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius(CornerRadius::same(7))
                        .min_size(egui::vec2(0.0, 28.0));
                    if ui.add(button).clicked() && !on {
                        *selected = i;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Primary (mint) button.
pub fn primary_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).family(semibold()).color(BG))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10))
        .min_size(egui::vec2(0.0, 36.0))
}
