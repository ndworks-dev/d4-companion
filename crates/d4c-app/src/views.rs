use std::collections::{HashMap, HashSet};

use d4c_core::{BuildItem, Profile, Rarity, SkillNodeKind, Slot, humanize_id, i18n::t, tr};
use d4c_data::GameData;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};

use crate::icons;
use crate::icons::FrameKind;
use crate::theme::{self, BLOOD, GREATER, LINE2, LINE3, MUTED, PANEL, TEXT, TEXT2};
use crate::tooltip::{Mark, Tip, Tone};

const SECOND_ASPECT: Color32 = Color32::from_rgb(0x4F, 0xC9, 0xA4);
const RED_LIT: Color32 = Color32::from_rgb(0xD8, 0x2E, 0x2E);

/// Selections that persist while switching tabs.
#[derive(Default)]
pub struct ViewState {
    pub skill_step: usize,
    paragon_step: Option<usize>,
    /// Index into the profile's items (charms share a slot).
    selected_item: Option<usize>,
    skill_camera: Camera,
    paragon_camera: Camera,
    mercenary_camera: Camera,
    /// Index into the profile's War Plan trees.
    war_plan: usize,
    war_plan_camera: Camera,
}

// ---------------------------------------------------------------- shared

/// Pan and zoom over a canvas whose content is fitted to the view at zoom 1.
#[derive(Clone, Copy)]
pub struct Camera {
    zoom: f32,
    pan: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }
}

impl Camera {
    /// Scroll zooms around the pointer, drag pans, double click resets.
    fn interact(&mut self, ui: &egui::Ui, response: &egui::Response) {
        if response.double_clicked() {
            *self = Self::default();
            return;
        }
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        if let Some(pointer) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y + i.zoom_delta().ln() * 200.0);
            if scroll != 0.0 {
                let new_zoom = (self.zoom * (scroll * 0.002).exp()).clamp(0.5, 8.0);
                let center = response.rect.center();
                let anchor = pointer - center - self.pan;
                self.pan += anchor - anchor * (new_zoom / self.zoom);
                self.zoom = new_zoom;
            }
        }
    }
}

/// Maps content coordinates to the screen: fit, then the camera.
struct View {
    center: Pos2,
    content_center: Pos2,
    scale: f32,
    pan: Vec2,
    zoom: f32,
}

impl View {
    fn new(screen: Rect, content: Rect, camera: Camera) -> Self {
        let span = content.size().max(Vec2::splat(1.0));
        let fit = (screen.width() / span.x).min(screen.height() / span.y);
        Self {
            center: screen.center(),
            content_center: content.center(),
            scale: fit * camera.zoom,
            pan: camera.pan,
            zoom: camera.zoom,
        }
    }

    fn to_screen(&self, p: Pos2) -> Pos2 {
        self.center + (p - self.content_center) * self.scale + self.pan
    }

    /// A size in screen pixels that grows with zoom, but slower than the content.
    fn px(&self, base: f32) -> f32 {
        base * self.zoom.sqrt()
    }
}

/// Draws a game image; returns false while it is still loading.
fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Option<u64>, tint: Color32) -> bool {
    match icon.and_then(icons::icon) {
        Some(texture) => {
            // Fit inside `rect` keeping the image's proportions (no stretching).
            let size = texture.size_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
            painter.image(
                texture.id(),
                Rect::from_center_size(rect.center(), size * scale),
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                tint,
            );
            true
        }
        None => false,
    }
}

fn hint_text(ui: &mut egui::Ui, text: &str) {
    ui.label(theme::muted(text));
}

// ---------------------------------------------------------------- items

fn rarity_color(r: Rarity) -> Color32 {
    match r {
        Rarity::Legendary => theme::LEGENDARY,
        Rarity::Unique => theme::UNIQUE,
        Rarity::Mythic => theme::MYTHIC,
        Rarity::Set => theme::SET,
        Rarity::Other => Color32::from_rgb(0xE0, 0xD2, 0x5A),
    }
}

fn rarity_fill(r: Rarity) -> Color32 {
    match r {
        Rarity::Legendary => Color32::from_rgb(0x33, 0x20, 0x10),
        Rarity::Unique => Color32::from_rgb(0x2E, 0x25, 0x17),
        Rarity::Mythic => Color32::from_rgb(0x2A, 0x20, 0x40),
        Rarity::Set => Color32::from_rgb(0x16, 0x2E, 0x1F),
        Rarity::Other => PANEL,
    }
}

fn rarity_label(r: Rarity) -> &'static str {
    match r {
        Rarity::Legendary => "Legendary",
        Rarity::Unique => "Unique",
        Rarity::Mythic => "Mythic Unique",
        Rarity::Set => "Set",
        Rarity::Other => "",
    }
}

/// Item type as the game names it, from the item id prefix (`1HMace_...` → Mace).
fn item_type(item: &BuildItem) -> String {
    const TYPES: &[(&str, &str)] = &[
        ("Helm", "Helm"),
        ("Chest", "Chest Armor"),
        ("Gloves", "Gloves"),
        ("Pants", "Pants"),
        ("Boots", "Boots"),
        ("Amulet", "Amulet"),
        ("Ring", "Ring"),
        ("1HMace", "Mace"),
        ("1HSword", "Sword"),
        ("1HAxe", "Axe"),
        ("1HDagger", "Dagger"),
        ("1HWand", "Wand"),
        ("1HFocus", "Focus"),
        ("1HShield", "Shield"),
        ("1HTotem", "Totem"),
        ("1HScythe", "Scythe"),
        ("1HFlail", "Flail"),
        ("2HMace", "Two-Handed Mace"),
        ("2HSword", "Two-Handed Sword"),
        ("2HAxe", "Two-Handed Axe"),
        ("2HScythe", "Two-Handed Scythe"),
        ("2HStaff", "Staff"),
        ("2HPolearm", "Polearm"),
        ("2HBow", "Bow"),
        ("2HCrossbow", "Crossbow"),
        ("2HGlaive", "Glaive"),
        ("2HQuarterstaff", "Quarterstaff"),
        ("Talisman_Seal", "Seal"),
        ("Talisman_Charm", "Charm"),
        ("S15_Charm", "Charm"),
    ];
    TYPES
        .iter()
        .find(|(prefix, _)| item.game_id.starts_with(prefix))
        .map_or_else(|| item.slot.label(), |(_, name)| name.to_string())
}

fn item_subtitle(item: &BuildItem) -> String {
    format!("{} {}", rarity_label(item.rarity), item_type(item))
        .trim()
        .to_string()
}

/// Title lines of an item: the unique's name, or a legendary's aspects.
fn item_titles(item: &BuildItem) -> Vec<(String, Color32)> {
    if item.rarity == Rarity::Legendary && !item.aspects.is_empty() {
        return item
            .aspects
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let name = a
                    .name
                    .clone()
                    .unwrap_or_else(|| tr!("aspect {}", "aspecto {}", a.id));
                let color = if i == 0 {
                    theme::LEGENDARY
                } else {
                    SECOND_ASPECT
                };
                (name, color)
            })
            .collect();
    }
    let name = item
        .name
        .clone()
        .unwrap_or_else(|| humanize_id(&item.game_id));
    vec![(name, rarity_color(item.rarity))]
}

const THUMB: Vec2 = vec2(46.0, 66.0);
/// Seal and charm icons are square: a tall thumbnail would stretch them.
const TALISMAN_THUMB: Vec2 = vec2(50.0, 50.0);
/// The equipment list reads best as two close columns, like the game.
const EQUIPMENT_WIDTH: f32 = 820.0;

fn item_thumbnail(painter: &egui::Painter, rect: Rect, item: &BuildItem, data: &GameData) {
    let color = rarity_color(item.rarity);
    painter.rect(
        rect,
        CornerRadius::same(4),
        rarity_fill(item.rarity),
        Stroke::new(1.0, color.gamma_multiply(0.7)),
        StrokeKind::Inside,
    );
    let image = data.item_image(&item.game_id);
    let inner = rect.shrink(4.0);
    if !paint_icon(painter, inner, image, Color32::WHITE) {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            item.slot.label().chars().next().unwrap_or('?'),
            FontId::proportional(20.0),
            color.gamma_multiply(0.6),
        );
    }
}

/// One entry of the equipment list; `mirror` puts the thumbnail on the right.
fn item_entry(
    ui: &mut egui::Ui,
    item: &BuildItem,
    data: &GameData,
    mirror: bool,
    selected: bool,
    thumb_size: Vec2,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, thumb_size.y + 12.0), Sense::click());
    let painter = ui.painter_at(rect);
    let fill = if selected {
        theme::PANEL_HOVER
    } else if response.hovered() {
        Color32::from_rgb(0x18, 0x1B, 0x20)
    } else {
        Color32::TRANSPARENT
    };
    painter.rect(
        rect,
        CornerRadius::same(10),
        fill,
        if selected {
            Stroke::new(1.0, theme::ACCENT_BORDER)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );
    let thumb = if mirror {
        Rect::from_min_size(
            pos2(rect.right() - 6.0 - thumb_size.x, rect.top() + 6.0),
            thumb_size,
        )
    } else {
        Rect::from_min_size(rect.min + vec2(6.0, 6.0), thumb_size)
    };
    item_thumbnail(&painter, thumb, item, data);

    let (x, align) = if mirror {
        (thumb.left() - 12.0, Align2::RIGHT_TOP)
    } else {
        (thumb.right() + 12.0, Align2::LEFT_TOP)
    };
    let titles = item_titles(item);
    let lines = titles.len() as f32 + 1.0;
    let mut y = rect.center().y - lines * 9.5;
    for (text, color) in titles {
        let galley = painter.layout_no_wrap(text, FontId::new(15.0, theme::semibold()), color);
        let pos = align
            .align_size_within_rect(galley.size(), Rect::from_min_size(pos2(x, y), Vec2::ZERO))
            .min;
        painter.galley(pos, galley, color);
        y += 19.0;
    }
    painter.text(
        pos2(x, y),
        align,
        item_subtitle(item),
        FontId::proportional(12.0),
        MUTED,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn items(ui: &mut egui::Ui, profile: &Profile, data: &GameData, state: &mut ViewState) {
    let left_slots = [
        Slot::Helm,
        Slot::Chest,
        Slot::Gloves,
        Slot::Pants,
        Slot::Boots,
        Slot::MainHand,
        Slot::TwoHand,
    ];
    let right_slots = [
        Slot::Amulet,
        Slot::Ring1,
        Slot::Ring2,
        Slot::OffHand,
        Slot::Ranged,
    ];
    let pick = |slots: &[Slot]| -> Vec<&BuildItem> {
        slots
            .iter()
            .filter_map(|s| profile.items.iter().find(|i| i.slot == *s))
            .collect()
    };
    let left = pick(&left_slots);
    let right = pick(&right_slots);
    let talismans: Vec<&BuildItem> = profile
        .items
        .iter()
        .filter(|i| !left_slots.contains(&i.slot) && !right_slots.contains(&i.slot))
        .collect();

    // Debug builds accept `D4C_ITEM=<index>` to open on an item (screenshots).
    if state.selected_item.is_none() && cfg!(debug_assertions) {
        state.selected_item = std::env::var("D4C_ITEM").ok().and_then(|i| i.parse().ok());
    }
    if state.selected_item.is_none_or(|i| i >= profile.items.len()) {
        state.selected_item = (!profile.items.is_empty()).then_some(0);
    }

    // Equipment, then the selected item right next to it (no gap between them).
    let avail = ui.available_width();
    let equipment_width = EQUIPMENT_WIDTH.min(avail - DETAIL_MIN - GAP).max(420.0);
    let detail_width = (avail - equipment_width - GAP).clamp(DETAIL_MIN.min(avail), DETAIL_MAX);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.vertical(|ui| {
            ui.set_width(equipment_width);
            egui::ScrollArea::vertical()
                .id_salt("equipment")
                .show(ui, |ui| {
                    equipment(ui, &profile.items, &left, &right, &talismans, data, state)
                });
        });
        ui.vertical(|ui| {
            ui.set_width(detail_width);
            egui::ScrollArea::vertical()
                .id_salt("item_detail")
                .show(ui, |ui| {
                    if let Some(item) = state.selected_item.and_then(|i| profile.items.get(i)) {
                        item_details(ui, item, data);
                    }
                });
        });
    });
}

const GAP: f32 = 16.0;
const DETAIL_MIN: f32 = 380.0;
const DETAIL_MAX: f32 = 440.0;

fn equipment(
    ui: &mut egui::Ui,
    items: &[BuildItem],
    left: &[&BuildItem],
    right: &[&BuildItem],
    talismans: &[&BuildItem],
    data: &GameData,
    state: &mut ViewState,
) {
    let index = |item: &BuildItem| items.iter().position(|i| std::ptr::eq(i, item));
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.columns(2, |cols| {
            for item in left {
                let on = state.selected_item == index(item);
                if item_entry(&mut cols[0], item, data, false, on, THUMB).clicked() {
                    state.selected_item = index(item);
                }
            }
            for item in right {
                let on = state.selected_item == index(item);
                if item_entry(&mut cols[1], item, data, true, on, THUMB).clicked() {
                    state.selected_item = index(item);
                }
            }
        });
    });
    if !talismans.is_empty() {
        ui.add_space(12.0);
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::eyebrow(t("Talisman", "Talismã")));
            ui.add_space(4.0);
            ui.columns(2, |cols| {
                for (i, item) in talismans.iter().enumerate() {
                    let col = &mut cols[i % 2];
                    let on = state.selected_item == index(item);
                    if item_entry(col, item, data, false, on, TALISMAN_THUMB).clicked() {
                        state.selected_item = index(item);
                    }
                }
            });
        });
    }
    ui.add_space(8.0);
    hint_text(
        ui,
        t(
            "Affixes in the planner's priority order: the first 4 are the ideal ones, the \
             others (dimmed) are alternatives. ◆ = greater affix, ⚒ = tempering.",
            "Afixos em ordem de prioridade do planner: os 4 primeiros são os ideais, os demais \
             (apagados) são alternativas. ◆ = greater affix, ⚒ = tempering.",
        ),
    );
}

/// The selected build item, drawn as a game tooltip.
fn item_details(ui: &mut egui::Ui, item: &BuildItem, data: &GameData) {
    let kind = match item.rarity {
        Rarity::Legendary => FrameKind::Legendary,
        Rarity::Unique => FrameKind::Unique,
        Rarity::Mythic => FrameKind::Mythic,
        Rarity::Set => FrameKind::Set,
        Rarity::Other => FrameKind::Common,
    };
    let fit = Tip::fitting(kind, ui.available_width());
    let tip = Tip::new(kind, fit.em.clamp(14.0, 20.0));
    let name = item_titles(item)
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>()
        .join(" ");
    let mut stats = Vec::new();
    if item.rarity == Rarity::Legendary
        && let Some(base) = &item.name
    {
        stats.push((base.clone(), TEXT));
    }
    tip.frame(ui, |ui| {
        tip.header(
            ui,
            &name,
            &item_subtitle(item),
            &stats,
            data.item_image(&item.game_id),
            item.affixes.iter().filter(|a| a.greater).count(),
        );
        tip.separator(ui);

        // Uniques have fixed affixes; legendaries pick 4 of the listed ones.
        let ideal = if item.rarity == Rarity::Legendary {
            4
        } else {
            usize::MAX
        };
        for (i, a) in item.affixes.iter().enumerate() {
            if i == ideal {
                tip.section(ui, t("Alternatives", "Alternativas"));
            }
            let text = a
                .text
                .clone()
                .unwrap_or_else(|| tr!("? affix {}", "? afixo {}", a.id));
            let mark = if a.greater {
                Mark::Greater
            } else {
                Mark::Bullet
            };
            let tone = if i < ideal { Tone::Normal } else { Tone::Dim };
            tip.line(ui, mark, tone, &text, &[]);
        }
        if !item.tempered.is_empty() {
            tip.section(ui, "Tempering");
            for t in &item.tempered {
                let text = t
                    .text
                    .clone()
                    .unwrap_or_else(|| tr!("? affix {}", "? afixo {}", t.id));
                tip.line(ui, Mark::Tempered, Tone::Normal, &text, &[]);
            }
        }
        for asp in &item.aspects {
            let name = asp
                .name
                .clone()
                .unwrap_or_else(|| tr!("? aspect {}", "? aspecto {}", asp.id));
            let text = match &asp.description {
                Some(desc) => format!("{name}: {desc}"),
                None => name,
            };
            tip.line(ui, Mark::Power, Tone::Power, &text, &[]);
        }
        for (i, socket) in item.sockets.iter().enumerate() {
            let image = item.socket_ids.get(i).and_then(|id| data.item_image(id));
            let mark = image.map_or(Mark::Socket, Mark::Icon);
            tip.line(ui, mark, Tone::Normal, socket, &[]);
        }
    });
}

// ---------------------------------------------------------------- skills

/// Name and rank of the nodes with points in a step, by node id.
pub fn taken_nodes(step: &d4c_core::SkillStep) -> HashMap<u32, (&str, u32)> {
    step.nodes
        .iter()
        .filter(|n| n.rank > 0)
        .map(|n| (n.node_id, (n.name.as_str(), n.rank)))
        .collect()
}

/// A row of skill icons (skill bar, enchantments) with names on hover.
fn icon_row(ui: &mut egui::Ui, powers: &[d4c_core::Named], data: &GameData, size: f32) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for p in powers {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(4), theme::WELL);
            if !paint_icon(painter, rect, data.power_icon(&p.id), Color32::WHITE) {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    p.name.chars().next().unwrap_or('?'),
                    FontId::proportional(16.0),
                    TEXT2,
                );
            }
            painter.rect_stroke(
                rect,
                CornerRadius::same(4),
                Stroke::new(1.0, LINE3),
                StrokeKind::Inside,
            );
            response.on_hover_text(&p.name);
        }
    });
}

pub fn skills(
    ui: &mut egui::Ui,
    profile: &Profile,
    class_tree: &str,
    data: &GameData,
    state: &mut ViewState,
) {
    if profile.skill_steps.is_empty() {
        hint_text(
            ui,
            t(
                "This profile has no skill tree.",
                "Este perfil não tem árvore de skills.",
            ),
        );
        return;
    }
    state.skill_step = state.skill_step.min(profile.skill_steps.len() - 1);

    egui::Panel::left("skills_list")
        .resizable(true)
        .default_size(320.0)
        .frame(egui::Frame::NONE.inner_margin(egui::Margin {
            right: 12,
            ..Default::default()
        }))
        .show(ui, |ui| {
            let names: Vec<&str> = profile
                .skill_steps
                .iter()
                .map(|s| s.name.as_str())
                .collect();
            // The header already picks the profile; steps inside it (e.g. by
            // level) only exist in some planners.
            if names.len() > 1 {
                let before = state.skill_step;
                egui::ComboBox::from_id_salt("skill_step")
                    .selected_text(names[state.skill_step])
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for (i, n) in names.iter().enumerate() {
                            ui.selectable_value(&mut state.skill_step, i, *n);
                        }
                    });
                if before != state.skill_step {
                    state.skill_camera = Camera::default();
                }
                ui.add_space(8.0);
            }
            ui.label(theme::eyebrow(t("Skill bar", "Barra de skills")));
            icon_row(ui, &profile.skill_bar, data, 44.0);
            if !profile.enchantments.is_empty() {
                ui.add_space(6.0);
                ui.label(theme::eyebrow("Enchantments"));
                icon_row(ui, &profile.enchantments, data, 36.0);
            }
            ui.add_space(8.0);

            let step = &profile.skill_steps[state.skill_step];
            let taken: Vec<_> = step.nodes.iter().filter(|n| n.rank > 0).collect();
            let total: u32 = taken.iter().map(|n| n.rank).sum();
            ui.label(theme::eyebrow(tr!("{total} points", "{total} pontos")));
            egui::ScrollArea::vertical().show(ui, |ui| {
                for skill in taken.iter().filter(|n| n.kind == SkillNodeKind::Skill) {
                    node_row(
                        ui,
                        skill,
                        data,
                        28.0,
                        theme::strong(&skill.name).color(TEXT),
                    );
                    for up in taken
                        .iter()
                        .filter(|m| m.kind == SkillNodeKind::Upgrade && m.power == skill.power)
                    {
                        ui.horizontal(|ui| {
                            ui.add_space(20.0);
                            node_row(ui, up, data, 20.0, RichText::new(&up.name).color(TEXT2));
                        });
                    }
                    ui.add_space(2.0);
                }
                let passives: Vec<_> = taken
                    .iter()
                    .filter(|n| matches!(n.kind, SkillNodeKind::Passive | SkillNodeKind::Other))
                    .collect();
                if !passives.is_empty() {
                    ui.add_space(6.0);
                    ui.label(theme::eyebrow(t("Passives", "Passivas")));
                    for p in passives {
                        node_row(ui, p, data, 22.0, RichText::new(&p.name).color(TEXT2));
                    }
                }
            });
        });

    let step = &profile.skill_steps[state.skill_step];
    tree_canvas(
        ui,
        class_tree,
        data,
        &taken_nodes(step),
        Some(&mut state.skill_camera),
        CLASS_TREE,
    );
}

fn node_row(
    ui: &mut egui::Ui,
    node: &d4c_core::SkillNode,
    data: &GameData,
    size: f32,
    label: RichText,
) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let icon = node.reward_id.as_deref().and_then(|r| data.reward_icon(r));
        let round = node.kind != SkillNodeKind::Skill;
        let radius = if round {
            CornerRadius::same((size / 2.0) as u8)
        } else {
            CornerRadius::same(3)
        };
        ui.painter().rect_filled(rect, radius, theme::WELL);
        paint_icon(ui.painter(), rect, icon, Color32::WHITE);
        ui.label(label);
        let max = node
            .reward_id
            .as_deref()
            .and_then(|r| data.skill_reward(r))
            .map_or(0, |r| r.ranks);
        let rank = if max > 1 {
            format!("{}/{max}", node.rank)
        } else {
            String::new()
        };
        ui.label(theme::muted(rank));
    });
}

/// The skill tree, for the guide overlay (no pan or zoom).
pub fn skill_tree_canvas(
    ui: &mut egui::Ui,
    tree: &str,
    data: &GameData,
    taken: &HashMap<u32, (&str, u32)>,
) {
    tree_canvas(ui, tree, data, taken, None, CLASS_TREE);
}

/// Proportions that differ between the class, mercenary and War Plan trees.
#[derive(Clone, Copy)]
struct TreeLook {
    /// Vertical spread of the layout (the mercenary layout is squat).
    stretch_y: f32,
    /// Hub diamond size, relative to the node spacing.
    hub: f32,
}

const CLASS_TREE: TreeLook = TreeLook {
    stretch_y: 1.0,
    hub: 0.75,
};
const MERCENARY_TREE: TreeLook = TreeLook {
    stretch_y: 1.45,
    hub: 0.4,
};
const WAR_PLAN_TREE: TreeLook = TreeLook {
    stretch_y: 1.0,
    hub: 0.4,
};

/// Draws a skill (or mercenary) tree like the game: hubs on a trunk, skills as
/// framed squares, passives as round icons, upgrades as small diamonds, and the
/// path taken in red.
fn tree_canvas(
    ui: &mut egui::Ui,
    tree: &str,
    data: &GameData,
    taken: &HashMap<u32, (&str, u32)>,
    camera: Option<&mut Camera>,
    look: TreeLook,
) {
    let Some(nodes) = data.skill_tree(tree) else {
        hint_text(
            ui,
            t("Tree layout unavailable.", "Layout da árvore indisponível."),
        );
        return;
    };
    let edges = data.skill_tree_edges(tree);
    let content = nodes.values().fold(Rect::NOTHING, |r, n| {
        r.union(Rect::from_center_size(
            pos2(n.x as f32, n.y as f32 * look.stretch_y),
            Vec2::ZERO,
        ))
    });
    let sense = if camera.is_some() {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (response, painter) = ui.allocate_painter(ui.available_size(), sense);
    painter.rect_filled(response.rect, CornerRadius::same(14), theme::WELL);
    let cam = match camera {
        Some(c) => {
            c.interact(ui, &response);
            *c
        }
        None => Camera::default(),
    };
    let view = View::new(response.rect.shrink(40.0), content, cam);
    let painter = painter.with_clip_rect(response.rect);
    let at = |x: f64, y: f64| view.to_screen(pos2(x as f32, y as f32 * look.stretch_y));

    // Node sizes follow how dense the tree is on screen.
    let spacing = nearest_spacing(
        nodes
            .values()
            .filter(|n| n.reward_id.is_some())
            .map(|n| pos2(n.x as f32, n.y as f32 * look.stretch_y)),
    );
    let unit = (spacing * view.scale).clamp(8.0, 64.0);
    let (lit, hubs, reached) = lit_path(nodes, edges, taken);

    // Trunk between the hubs, in unlock order.
    for (i, pair) in hubs.windows(2).enumerate() {
        let (a, b) = (&nodes[&pair[0]], &nodes[&pair[1]]);
        let on = reached.is_some_and(|r| i < r);
        let stroke = if on {
            Stroke::new(
                (unit * 0.32).clamp(3.0, 12.0),
                Color32::from_rgb(0x8E, 0x16, 0x16),
            )
        } else {
            Stroke::new((unit * 0.25).clamp(2.0, 9.0), Color32::from_gray(48))
        };
        painter.line_segment([at(a.x, a.y), at(b.x, b.y)], stroke);
    }

    for edge in edges {
        let (Some(a), Some(b)) = (nodes.get(&edge.from), nodes.get(&edge.to)) else {
            continue;
        };
        let on = lit.contains(&edge.from) && lit.contains(&edge.to);
        let stroke = if on {
            Stroke::new((unit * 0.12).clamp(1.5, 5.0), RED_LIT)
        } else {
            Stroke::new((unit * 0.06).clamp(1.0, 2.5), Color32::from_gray(62))
        };
        let mut points = vec![at(a.x, a.y)];
        points.extend(edge.corners.iter().map(|&(x, y)| at(x, y)));
        points.push(at(b.x, b.y));
        painter.add(Shape::line(points, stroke));
    }

    let pointer = response.hover_pos();
    let mut hovered: Option<String> = None;
    let mut badges = Vec::new();
    for node in nodes.values() {
        let pos = at(node.x, node.y);
        let on = lit.contains(&node.id);
        let frame = if on { RED_LIT } else { LINE3 };
        let Some(reward_id) = node.reward_id.as_deref() else {
            if node.root == 1 {
                // Hub: the big emblem on the trunk.
                let half = unit * look.hub;
                let fill = if on { BLOOD } else { Color32::from_gray(38) };
                painter.add(diamond(pos, half, fill, Stroke::new(2.0, frame)));
                painter.add(diamond(
                    pos,
                    half * 0.45,
                    Color32::from_gray(14),
                    Stroke::NONE,
                ));
            } else {
                let color = if on { RED_LIT } else { Color32::from_gray(62) };
                painter.circle_filled(pos, (unit * 0.08).clamp(1.5, 4.0), color);
            }
            continue;
        };
        let reward = data.skill_reward(reward_id);
        let kind = reward.map_or(SkillNodeKind::Other, |r| {
            SkillNodeKind::from_reward_type(r.kind)
        });
        let icon = data.reward_icon(reward_id);
        let tint = if on {
            Color32::WHITE
        } else {
            Color32::from_gray(90)
        };
        let half = match kind {
            SkillNodeKind::Skill => unit * 0.6,
            SkillNodeKind::Passive => unit * 0.36,
            _ => unit * 0.3,
        };
        let rect = Rect::from_center_size(pos, Vec2::splat(half * 2.0));
        match kind {
            SkillNodeKind::Skill => {
                painter.rect_filled(rect, CornerRadius::same(3), Color32::from_gray(20));
                paint_icon(&painter, rect.shrink(1.0), icon, tint);
                painter.rect_stroke(
                    rect.expand(1.0),
                    CornerRadius::same(3),
                    Stroke::new(if on { 2.5 } else { 1.5 }, frame),
                    StrokeKind::Outside,
                );
            }
            SkillNodeKind::Upgrade => {
                painter.add(diamond(
                    pos,
                    half * 1.3,
                    Color32::from_gray(22),
                    Stroke::new(1.5, frame),
                ));
                let inner = Rect::from_center_size(pos, Vec2::splat(half * 1.3));
                paint_icon(&painter, inner, icon, tint);
            }
            _ => {
                painter.circle_filled(pos, half, Color32::from_gray(22));
                paint_icon(&painter, rect, icon, tint);
                painter.circle_stroke(pos, half + 0.5, Stroke::new(1.5, frame));
            }
        }

        let points = taken.get(&node.id);
        let max = reward.map_or(1, |r| r.ranks);
        if let (Some((_, rank)), SkillNodeKind::Skill, true) = (points, kind, max > 1) {
            badges.push((pos2(pos.x, rect.bottom() + 3.0), format!("{rank}/{max}")));
        }
        if pointer.is_some_and(|p| p.distance(pos) <= half + 3.0) {
            hovered = Some(match points {
                Some((name, rank)) => format!("{name} — {rank}/{max}"),
                None => tr!("{} (unused)", "{} (não usado)", humanize_id(reward_id)),
            });
        }
    }
    let badge_font = FontId::new(view.px(10.5).clamp(9.5, 14.0), theme::semibold());
    for (pos, text) in badges {
        let galley = painter.layout_no_wrap(text, badge_font.clone(), TEXT);
        let rect = Align2::CENTER_TOP.anchor_size(pos, galley.size() + vec2(6.0, 0.0));
        painter.rect_filled(rect, CornerRadius::same(3), Color32::from_black_alpha(210));
        painter.galley(rect.min + vec2(3.0, 0.0), galley, TEXT);
    }
    if camera_hint(&painter, response.rect, sense) {
        response.clone().on_hover_cursor(egui::CursorIcon::Grab);
    }
    if let Some(text) = hovered {
        response.on_hover_text_at_pointer(text);
    }
}

/// What to draw in red: the nodes with points, the junctions on the way to
/// them, and the hubs reached. Also returns the hubs in unlock order and the
/// index of the deepest hub reached.
fn lit_path(
    nodes: &HashMap<u32, d4c_data::SkillTreeNode>,
    edges: &[d4c_data::SkillTreeEdge],
    taken: &HashMap<u32, (&str, u32)>,
) -> (HashSet<u32>, Vec<u32>, Option<usize>) {
    let mut neighbours: HashMap<u32, Vec<u32>> = HashMap::new();
    for e in edges {
        neighbours.entry(e.from).or_default().push(e.to);
        neighbours.entry(e.to).or_default().push(e.from);
    }
    let is_hub = |id: &u32| {
        nodes
            .get(id)
            .is_some_and(|n| n.reward_id.is_none() && n.root == 1)
    };
    let is_junction = |id: &u32| {
        nodes
            .get(id)
            .is_some_and(|n| n.reward_id.is_none() && n.root != 1)
    };

    let mut lit: HashSet<u32> = taken.keys().copied().collect();
    // From each node with points, walk through junctions to every node with
    // points or hub they lead to, and light the way.
    for &start in taken.keys() {
        let mut came_from: HashMap<u32, u32> = HashMap::new();
        let mut queue = std::collections::VecDeque::from([start]);
        let mut found = Vec::new();
        while let Some(id) = queue.pop_front() {
            if id != start {
                if taken.contains_key(&id) || is_hub(&id) {
                    found.push(id);
                    continue;
                }
                if !is_junction(&id) {
                    continue;
                }
            }
            for &next in neighbours.get(&id).map(Vec::as_slice).unwrap_or_default() {
                if next != start && !came_from.contains_key(&next) {
                    came_from.insert(next, id);
                    queue.push_back(next);
                }
            }
        }
        for target in found {
            let mut cursor = Some(target);
            while let Some(id) = cursor.filter(|&id| id != start) {
                lit.insert(id);
                cursor = came_from.get(&id).copied();
            }
        }
    }

    let mut hubs: Vec<u32> = nodes.keys().copied().filter(|id| is_hub(id)).collect();
    hubs.sort_by_key(|id| (nodes[id].required_level, *id));
    let reached = hubs.iter().rposition(|h| lit.contains(h));
    if let Some(r) = reached {
        lit.extend(&hubs[..=r]);
    }
    (lit, hubs, reached)
}

fn diamond(center: Pos2, half: f32, fill: Color32, stroke: Stroke) -> Shape {
    Shape::convex_polygon(
        vec![
            center + vec2(0.0, -half),
            center + vec2(half, 0.0),
            center + vec2(0.0, half),
            center + vec2(-half, 0.0),
        ],
        fill,
        stroke,
    )
}

/// Typical distance between neighbouring nodes (median of nearest distances).
fn nearest_spacing(points: impl Iterator<Item = Pos2>) -> f32 {
    let points: Vec<Pos2> = points.collect();
    let mut nearest: Vec<f32> = points
        .iter()
        .enumerate()
        .map(|(i, a)| {
            points
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, b)| a.distance(*b))
                .fold(f32::MAX, f32::min)
        })
        .filter(|d| d.is_finite() && *d > 0.0)
        .collect();
    if nearest.is_empty() {
        return 1.0;
    }
    nearest.sort_by(f32::total_cmp);
    nearest[nearest.len() / 2]
}

/// Draws the pan/zoom hint on interactive canvases.
fn camera_hint(painter: &egui::Painter, rect: Rect, sense: Sense) -> bool {
    if !sense.senses_drag() {
        return false;
    }
    painter.text(
        rect.right_bottom() - vec2(12.0, 10.0),
        Align2::RIGHT_BOTTOM,
        t(
            "wheel: zoom · drag: move · double click: fit",
            "roda: zoom · arrastar: mover · duplo clique: enquadrar",
        ),
        FontId::proportional(11.0),
        MUTED,
    );
    true
}

// ---------------------------------------------------------------- paragon

pub fn paragon(ui: &mut egui::Ui, profile: &Profile, data: &GameData, state: &mut ViewState) {
    if profile.paragon_steps.is_empty() {
        hint_text(
            ui,
            t(
                "This profile has no paragon.",
                "Este perfil não tem paragon.",
            ),
        );
        return;
    }
    let last = profile.paragon_steps.len() - 1;
    let step_index = state.paragon_step.unwrap_or(last).min(last);

    egui::Panel::left("paragon_list")
        .resizable(true)
        .default_size(300.0)
        .frame(egui::Frame::NONE.inner_margin(egui::Margin {
            right: 12,
            ..Default::default()
        }))
        .show(ui, |ui| {
            let mut selected = step_index;
            // Same as skills: only planners with several steps get a picker.
            if profile.paragon_steps.len() > 1 {
                egui::ComboBox::from_id_salt("paragon_step")
                    .selected_text(&profile.paragon_steps[selected].name)
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for (i, s) in profile.paragon_steps.iter().enumerate() {
                            ui.selectable_value(&mut selected, i, &s.name);
                        }
                    });
                if selected != step_index {
                    state.paragon_step = Some(selected);
                }
                ui.add_space(8.0);
            }
            let step = &profile.paragon_steps[selected];
            let total: usize = step.boards.iter().map(|b| b.nodes.len()).sum();
            ui.label(theme::eyebrow(tr!("{total} nodes", "{total} nós")));
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (i, b) in step.boards.iter().enumerate() {
                    theme::card()
                        .inner_margin(egui::Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(theme::strong(format!("{}. {}", i + 1, b.name)).color(TEXT));
                            ui.label(theme::muted(tr!(
                                "{} nodes · rotation {}°",
                                "{} nós · rotação {}°",
                                b.nodes.len(),
                                b.rotation
                            )));
                            if let Some(g) = &b.glyph {
                                let text = match g.level {
                                    0 => tr!("Glyph {}", "Glifo {}", g.name),
                                    l => {
                                        tr!("Glyph {} · level {l}", "Glifo {} · nível {l}", g.name)
                                    }
                                };
                                ui.label(RichText::new(text).color(GREATER));
                            }
                            let notable: Vec<&str> = b
                                .notable_nodes
                                .iter()
                                .filter(|n| !n.id.contains("Socket"))
                                .map(|n| n.name.as_str())
                                .collect();
                            if !notable.is_empty() {
                                ui.label(RichText::new(notable.join(", ")).size(12.0).color(TEXT2));
                            }
                        });
                    ui.add_space(6.0);
                }
            });
        });

    let step = &profile.paragon_steps[step_index];
    let boards: Vec<&d4c_core::ParagonBoard> = step.boards.iter().collect();
    paragon_boards_canvas(ui, &boards, data, Some(&mut state.paragon_camera));
}

fn paragon_node_color(id: &str) -> Color32 {
    if id.contains("Legendary") {
        Color32::from_rgb(0xE6, 0x78, 0x32)
    } else if id.contains("Rare") {
        Color32::from_rgb(0xE1, 0xC8, 0x46)
    } else if id.contains("Magic") {
        Color32::from_rgb(0x50, 0x82, 0xE6)
    } else if id.contains("Socket") {
        Color32::from_rgb(0xBE, 0x5A, 0xDC)
    } else if id.contains("Gate") || id.contains("Start") {
        Color32::from_rgb(0x5A, 0xC8, 0x78)
    } else {
        Color32::from_gray(170)
    }
}

/// One board, for the guide overlay.
pub fn paragon_canvas(ui: &mut egui::Ui, board: &d4c_core::ParagonBoard, data: &GameData) {
    let alone = d4c_core::ParagonBoard {
        position: Some((0, 0)),
        ..board.clone()
    };
    paragon_boards_canvas(ui, &[&alone], data, None);
}

/// Board tiles on the shared canvas, rotated as in game. Yields (index, cell).
fn board_cells(
    board: &d4c_core::ParagonBoard,
    width: usize,
    height: usize,
    origin: Pos2,
) -> impl Fn(usize) -> Pos2 {
    let quarter_turns = (board.rotation / 90) % 4;
    move |index| {
        let (c, r) = (index % width, index / width);
        let (c, r) = match quarter_turns {
            1 => (height - 1 - r, c),
            2 => (width - 1 - c, height - 1 - r),
            3 => (r, width - 1 - c),
            _ => (c, r),
        };
        origin + vec2(c as f32, r as f32)
    }
}

/// All boards of a step laid out where the planner puts them.
fn paragon_boards_canvas(
    ui: &mut egui::Ui,
    boards: &[&d4c_core::ParagonBoard],
    data: &GameData,
    camera: Option<&mut Camera>,
) {
    const BOARD: f32 = 21.0;
    const GAP: f32 = 2.5;
    // Boards without a planner position are stacked upwards from the start board.
    let place = |i: usize, b: &d4c_core::ParagonBoard| {
        let (x, y) = b.position.unwrap_or((0, -(i as i32)));
        pos2(x as f32, y as f32) * (BOARD + GAP)
    };
    let content = boards.iter().enumerate().fold(Rect::NOTHING, |r, (i, b)| {
        r.union(Rect::from_min_size(place(i, b), Vec2::splat(BOARD)))
    });
    if !content.is_positive() {
        hint_text(
            ui,
            t(
                "Board layout unavailable.",
                "Layout do tabuleiro indisponível.",
            ),
        );
        return;
    }
    let sense = if camera.is_some() {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (response, painter) = ui.allocate_painter(ui.available_size(), sense);
    painter.rect_filled(response.rect, CornerRadius::same(14), theme::WELL);
    let cam = match camera {
        Some(c) => {
            c.interact(ui, &response);
            *c
        }
        None => Camera::default(),
    };
    let top_margin = 28.0;
    let screen = Rect::from_min_max(
        response.rect.min + vec2(16.0, top_margin),
        response.rect.max - vec2(16.0, 16.0),
    );
    let view = View::new(screen, content, cam);
    let painter = painter.with_clip_rect(response.rect);
    let cell = view.scale;
    let pointer = response.hover_pos();
    let mut hovered = None;
    let mut labels = Vec::new();

    for (i, board) in boards.iter().enumerate() {
        let Some(layout) = data.paragon_layout(&board.board_id) else {
            continue;
        };
        let width = layout.width.max(1) as usize;
        let height = layout.nodes.len().div_ceil(width);
        let origin = place(i, board);
        let cell_at = board_cells(board, width, height, origin);
        let taken: HashSet<u32> = board.nodes.iter().copied().collect();
        let names: HashMap<&str, &str> = board
            .notable_nodes
            .iter()
            .map(|n| (n.id.as_str(), n.name.as_str()))
            .collect();

        let frame = Rect::from_min_max(
            view.to_screen(origin),
            view.to_screen(origin + Vec2::splat(BOARD)),
        );
        painter.rect(
            frame.expand(cell * 0.3),
            CornerRadius::same(6),
            Color32::from_rgb(0x14, 0x16, 0x1A),
            Stroke::new(1.0, LINE2),
            StrokeKind::Inside,
        );

        for (index, node) in layout.nodes.iter().enumerate() {
            let Some(id) = node else { continue };
            let rect = Rect::from_min_size(view.to_screen(cell_at(index)), Vec2::splat(cell))
                .shrink(cell * 0.12);
            let color = paragon_node_color(id);
            let is_taken = taken.contains(&(index as u32));
            let notable = d4c_maxroll::is_notable(id);
            if is_taken {
                painter.rect_filled(rect, CornerRadius::same(2), color);
                if notable && cell > 9.0 {
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(2),
                        Stroke::new(1.5, Color32::WHITE),
                        StrokeKind::Inside,
                    );
                }
            } else {
                painter.rect_filled(rect, CornerRadius::same(2), color.gamma_multiply(0.14));
            }
            if pointer.is_some_and(|p| rect.contains(p)) {
                let name = names
                    .get(id.as_str())
                    .map_or_else(|| humanize_id(id), |n| n.to_string());
                let status = if is_taken {
                    t("take", "pegar")
                } else {
                    t("unused", "não usado")
                };
                hovered = Some(format!("{name} ({status})"));
            }
        }
        let glyph = board.glyph.as_ref().map(|g| g.name.as_str());
        labels.push((frame.left_top(), i + 1, board.name.as_str(), glyph));
    }

    // Board names above each board, readable at any zoom.
    for (pos, n, name, glyph) in labels {
        let text = match glyph {
            Some(g) => format!("{n}. {name} · {g}"),
            None => format!("{n}. {name}"),
        };
        let galley = painter.layout_no_wrap(text, FontId::new(12.5, theme::semibold()), TEXT);
        let rect = Align2::LEFT_BOTTOM.anchor_size(
            pos - vec2(0.0, cell * 0.4 + 2.0),
            galley.size() + vec2(10.0, 4.0),
        );
        painter.rect_filled(rect, CornerRadius::same(5), Color32::from_black_alpha(190));
        painter.galley(rect.min + vec2(5.0, 2.0), galley, GREATER);
    }
    camera_hint(&painter, response.rect, sense);
    if let Some(text) = hovered {
        response.on_hover_text_at_pointer(text);
    }
}

// ---------------------------------------------------------------- mercenaries

fn portrait(ui: &mut egui::Ui, name: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), theme::WELL);
    match icons::portrait(name) {
        Some((texture, uv)) => {
            painter.image(texture.id(), rect.shrink(2.0), uv, Color32::WHITE);
        }
        None => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                name.chars().next().unwrap_or('?'),
                FontId::new(size * 0.45, theme::semibold()),
                TEXT2,
            );
        }
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, LINE3),
        StrokeKind::Inside,
    );
}

fn mercenary_card(ui: &mut egui::Ui, role: &str, name: &str) {
    theme::card()
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(120.0);
            ui.vertical_centered(|ui| {
                ui.label(theme::eyebrow(role));
                ui.add_space(2.0);
                portrait(ui, name, 64.0);
                ui.label(theme::strong(name).size(15.0).color(TEXT));
            });
        });
}

pub fn mercenaries(
    ui: &mut egui::Ui,
    profile: &Profile,
    data: &GameData,
    state: Option<&mut ViewState>,
) {
    let Some(m) = &profile.mercenary else {
        hint_text(
            ui,
            t(
                "This profile sets no mercenaries.",
                "Este perfil não define mercenários.",
            ),
        );
        return;
    };
    ui.horizontal(|ui| {
        mercenary_card(ui, t("Hired", "Contratado"), &m.main.name);
        if let Some(r) = &m.reinforcement {
            mercenary_card(ui, t("Reinforcement", "Reforço"), &r.name);
            if let Some(skill) = &m.reinforcement_skill {
                ui.vertical(|ui| {
                    ui.add_space(22.0);
                    ui.label(theme::eyebrow(t(
                        "Reinforcement skill",
                        "Habilidade do reforço",
                    )));
                    ui.horizontal(|ui| {
                        icon_row(ui, std::slice::from_ref(skill), data, 40.0);
                        ui.label(theme::strong(&skill.name).color(TEXT));
                    });
                });
            }
        }
    });
    ui.add_space(8.0);
    let taken: HashMap<u32, (&str, u32)> = m
        .main_skills
        .iter()
        .map(|s| (s.node_id, (s.name.as_str(), s.rank.max(1))))
        .collect();
    let tree = data.mercenary(&m.main.id).and_then(|i| i.tree.clone());
    match tree {
        Some(tree) => {
            let camera = state.map(|s| &mut s.mercenary_camera);
            tree_canvas(ui, &tree, data, &taken, camera, MERCENARY_TREE);
        }
        None => {
            for s in &m.main_skills {
                ui.label(format!("• {}", s.name));
            }
        }
    }
}

// ---------------------------------------------------------------- war plans

pub fn war_plans(ui: &mut egui::Ui, profile: &Profile, data: &GameData, state: &mut ViewState) {
    if profile.war_plans.is_empty() {
        hint_text(
            ui,
            t(
                "This profile sets no War Plans.",
                "Este perfil não define War Plans.",
            ),
        );
        return;
    }
    state.war_plan = state.war_plan.min(profile.war_plans.len() - 1);

    egui::Panel::left("war_plans_list")
        .resizable(true)
        .default_size(320.0)
        .frame(egui::Frame::NONE.inner_margin(egui::Margin {
            right: 12,
            ..Default::default()
        }))
        .show(ui, |ui| {
            for (i, plan) in profile.war_plans.iter().enumerate() {
                let points: u32 = plan.nodes.iter().map(|n| n.rank).sum();
                let selected = state.war_plan == i;
                let text = RichText::new(format!("{}  ·  {points}", plan.name))
                    .color(if selected { TEXT } else { TEXT2 });
                let row = egui::Button::selectable(selected, text)
                    .min_size(vec2(ui.available_width(), 26.0));
                if ui
                    .with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                        ui.add(row)
                    })
                    .inner
                    .clicked()
                    && !selected
                {
                    state.war_plan = i;
                    state.war_plan_camera = Camera::default();
                }
            }
            ui.add_space(10.0);
            let plan = &profile.war_plans[state.war_plan];
            ui.label(theme::eyebrow(t("Point order", "Ordem dos pontos")));
            egui::ScrollArea::vertical().show(ui, |ui| {
                for node in &plan.nodes {
                    node_row(ui, node, data, 24.0, RichText::new(&node.name).color(TEXT2));
                }
            });
        });

    let plan = &profile.war_plans[state.war_plan];
    let taken: HashMap<u32, (&str, u32)> = plan
        .nodes
        .iter()
        .map(|n| (n.node_id, (n.name.as_str(), n.rank)))
        .collect();
    tree_canvas(
        ui,
        &plan.tree,
        data,
        &taken,
        Some(&mut state.war_plan_camera),
        WAR_PLAN_TREE,
    );
}
