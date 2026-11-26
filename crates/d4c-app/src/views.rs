use std::collections::HashMap;

use d4c_core::{BuildItem, Profile, Rarity, SkillNodeKind, humanize_id};
use d4c_data::GameData;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

const GREATER: Color32 = Color32::from_rgb(235, 190, 90);
const DIM: Color32 = Color32::from_rgb(120, 120, 120);
const TEMPERED: Color32 = Color32::from_rgb(110, 170, 235);
const ASPECT: Color32 = Color32::from_rgb(230, 140, 60);

/// Selections that persist while switching tabs.
#[derive(Default)]
pub struct ViewState {
    skill_step: usize,
    paragon_step: Option<usize>,
    paragon_board: usize,
}

fn rarity_color(r: Rarity) -> Color32 {
    match r {
        Rarity::Legendary => Color32::from_rgb(230, 120, 50),
        Rarity::Unique => Color32::from_rgb(200, 180, 120),
        Rarity::Mythic => Color32::from_rgb(170, 140, 240),
        Rarity::Set => Color32::from_rgb(90, 200, 90),
        Rarity::Other => Color32::from_rgb(220, 210, 90),
    }
}

// ---------------------------------------------------------------- items

pub fn items(ui: &mut egui::Ui, profile: &Profile) {
    ui.label(
        RichText::new(
            "Afixos em ordem de prioridade do planner. Os 4 primeiros são os ideais; \
             os demais (apagados) são alternativas aceitáveis. ◆ = greater affix.",
        )
        .small()
        .color(DIM),
    );
    ui.add_space(4.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        // Frames don't wrap inside `horizontal_wrapped`, so lay out rows by hand.
        let card_width = CARD_WIDTH + 2.0 * 8.0 + 8.0;
        let per_row = ((ui.available_width() / card_width).floor() as usize).max(1);
        for row in profile.items.chunks(per_row) {
            ui.horizontal_top(|ui| {
                for item in row {
                    item_card(ui, item);
                }
            });
        }
    });
}

const CARD_WIDTH: f32 = 290.0;
const GREATER_MARK: &str = "◆ ";

fn item_card(ui: &mut egui::Ui, item: &BuildItem) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(CARD_WIDTH);
        ui.set_min_height(150.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(item.slot.label()).small().color(DIM));
            let name = item
                .name
                .clone()
                .unwrap_or_else(|| humanize_id(&item.game_id));
            ui.label(
                RichText::new(name)
                    .strong()
                    .color(rarity_color(item.rarity)),
            );
            ui.add_space(2.0);

            // Uniques have fixed affixes; legendaries pick 4 of the listed ones.
            let ideal = if item.rarity == Rarity::Legendary {
                4
            } else {
                usize::MAX
            };
            for (i, a) in item.affixes.iter().enumerate() {
                let text = a
                    .text
                    .clone()
                    .unwrap_or_else(|| format!("? afixo {}", a.id));
                let (prefix, color) = match (a.greater, i < ideal) {
                    (true, true) => (GREATER_MARK, GREATER),
                    (true, false) => (GREATER_MARK, DIM),
                    (false, true) => ("• ", ui.visuals().text_color()),
                    (false, false) => ("• ", DIM),
                };
                ui.label(RichText::new(format!("{prefix}{text}")).color(color));
            }
            for t in &item.tempered {
                let text = t
                    .text
                    .clone()
                    .unwrap_or_else(|| format!("? afixo {}", t.id));
                let star = if t.greater { GREATER_MARK } else { "" };
                ui.label(RichText::new(format!("⚒ {star}{text}")).color(TEMPERED));
            }
            for asp in &item.aspects {
                let name = asp
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("? aspecto {}", asp.id));
                let label = ui.label(RichText::new(format!("» {name}")).color(ASPECT));
                if let Some(desc) = &asp.description {
                    label.on_hover_text(desc);
                }
            }
            if !item.sockets.is_empty() {
                ui.label(RichText::new(format!("◇ {}", item.sockets.join(", "))).color(DIM));
            }
        });
    });
}

// ---------------------------------------------------------------- skills

pub fn skills(
    ui: &mut egui::Ui,
    profile: &Profile,
    class_tree: &str,
    data: &GameData,
    state: &mut ViewState,
) {
    if profile.skill_steps.is_empty() {
        ui.label("Este perfil não tem árvore de skills.");
        return;
    }
    state.skill_step = state.skill_step.min(profile.skill_steps.len() - 1);

    egui::Panel::left("skills_list")
        .resizable(true)
        .default_size(330.0)
        .show(ui, |ui| {
            let names: Vec<&str> = profile
                .skill_steps
                .iter()
                .map(|s| s.name.as_str())
                .collect();
            egui::ComboBox::from_id_salt("skill_step")
                .selected_text(names[state.skill_step])
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut state.skill_step, i, *n);
                    }
                });
            ui.add_space(6.0);
            let bar: Vec<&str> = profile.skill_bar.iter().map(|s| s.name.as_str()).collect();
            ui.label(RichText::new("Barra de skills").strong());
            ui.label(bar.join(", "));
            if !profile.enchantments.is_empty() {
                let ench: Vec<&str> = profile
                    .enchantments
                    .iter()
                    .map(|s| s.name.as_str())
                    .collect();
                ui.label(RichText::new("Enchantments").strong());
                ui.label(ench.join(", "));
            }
            ui.separator();

            let step = &profile.skill_steps[state.skill_step];
            let taken: Vec<_> = step.nodes.iter().filter(|n| n.rank > 0).collect();
            let total: u32 = taken.iter().map(|n| n.rank).sum();
            ui.label(RichText::new(format!("{total} pontos")).color(DIM));
            egui::ScrollArea::vertical().show(ui, |ui| {
                for skill in taken.iter().filter(|n| n.kind == SkillNodeKind::Skill) {
                    ui.label(
                        RichText::new(format!("{} ({}x)", skill.name, skill.rank))
                            .strong()
                            .color(SKILL_COLOR),
                    );
                    for up in taken
                        .iter()
                        .filter(|m| m.kind == SkillNodeKind::Upgrade && m.power == skill.power)
                    {
                        ui.label(RichText::new(format!("   ↳ {}", up.name)).color(UPGRADE_COLOR));
                    }
                }
                let passives: Vec<_> = taken
                    .iter()
                    .filter(|n| matches!(n.kind, SkillNodeKind::Passive | SkillNodeKind::Other))
                    .collect();
                if !passives.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Passivas").strong());
                    for p in passives {
                        ui.label(
                            RichText::new(format!("{} ({}x)", p.name, p.rank)).color(PASSIVE_COLOR),
                        );
                    }
                }
            });
        });

    let step = &profile.skill_steps[state.skill_step];
    let taken: HashMap<u32, (&str, u32)> = step
        .nodes
        .iter()
        .filter(|n| n.rank > 0)
        .map(|n| (n.node_id, (n.name.as_str(), n.rank)))
        .collect();
    skill_tree_canvas(ui, class_tree, data, &taken);
}

const SKILL_COLOR: Color32 = Color32::from_rgb(230, 90, 60);
const UPGRADE_COLOR: Color32 = Color32::from_rgb(110, 170, 235);
const PASSIVE_COLOR: Color32 = Color32::from_rgb(220, 190, 90);

fn skill_tree_canvas(
    ui: &mut egui::Ui,
    tree: &str,
    data: &GameData,
    taken: &HashMap<u32, (&str, u32)>,
) {
    let Some(nodes) = data.skill_tree(tree) else {
        ui.label("Layout da árvore indisponível.");
        return;
    };
    let (min, max) = nodes.values().fold(
        (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN)),
        |(lo, hi), n| {
            let p = Pos2::new(n.x as f32, n.y as f32);
            (lo.min(p), hi.max(p))
        },
    );
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let canvas = response.rect.shrink(24.0);
    let span = (max - min).max(Vec2::splat(1.0));
    let scale = (canvas.width() / span.x).min(canvas.height() / span.y);
    let offset = canvas.center() - (min.to_vec2() + span / 2.0) * scale;
    let to_screen = |x: f64, y: f64| Pos2::new(x as f32, y as f32) * scale + offset.to_vec2();

    for edge in data.skill_tree_edges(tree) {
        let (Some(a), Some(b)) = (nodes.get(&edge.from), nodes.get(&edge.to)) else {
            continue;
        };
        let both = taken.contains_key(&edge.from) && taken.contains_key(&edge.to);
        let stroke = if both {
            Stroke::new(2.5, Color32::from_rgb(180, 40, 40))
        } else {
            Stroke::new(1.0, Color32::from_gray(60))
        };
        let mut points = vec![to_screen(a.x, a.y)];
        points.extend(edge.corners.iter().map(|&(x, y)| to_screen(x, y)));
        points.push(to_screen(b.x, b.y));
        painter.add(egui::Shape::line(points, stroke));
    }

    let mut hovered: Option<String> = None;
    let pointer = response.hover_pos();
    for node in nodes.values() {
        let pos = to_screen(node.x, node.y);
        let reward = node.reward_id.as_deref().and_then(|r| data.skill_reward(r));
        let kind = reward.map_or(SkillNodeKind::Other, |r| {
            SkillNodeKind::from_reward_type(r.kind)
        });
        let radius = match (kind, node.reward_id.is_some()) {
            (SkillNodeKind::Skill, _) => 9.0,
            (_, false) => 5.0,
            _ => 6.0,
        };
        let color = match kind {
            SkillNodeKind::Skill => SKILL_COLOR,
            SkillNodeKind::Upgrade => UPGRADE_COLOR,
            SkillNodeKind::Passive => PASSIVE_COLOR,
            SkillNodeKind::Other => Color32::from_gray(150),
        };
        match taken.get(&node.id) {
            Some(&(name, rank)) => {
                painter.circle(pos, radius, color, Stroke::new(1.5, Color32::WHITE));
                if kind == SkillNodeKind::Skill || rank > 1 {
                    painter.text(
                        pos + Vec2::new(radius + 2.0, -radius),
                        egui::Align2::LEFT_BOTTOM,
                        rank.to_string(),
                        egui::FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                }
                if pointer.is_some_and(|p| p.distance(pos) <= radius + 3.0) {
                    hovered = Some(format!("{name} — {rank} ponto(s)"));
                }
            }
            None => {
                painter.circle(
                    pos,
                    radius,
                    Color32::from_gray(35),
                    Stroke::new(1.0, color.gamma_multiply(0.4)),
                );
                if pointer.is_some_and(|p| p.distance(pos) <= radius + 3.0) {
                    let name = node
                        .reward_id
                        .as_deref()
                        .map(humanize_id)
                        .unwrap_or_default();
                    hovered = Some(format!("{name} (não usado)"));
                }
            }
        }
    }
    if let Some(text) = hovered {
        response.on_hover_text_at_pointer(text);
    }
}

// ---------------------------------------------------------------- paragon

pub fn paragon(ui: &mut egui::Ui, profile: &Profile, data: &GameData, state: &mut ViewState) {
    if profile.paragon_steps.is_empty() {
        ui.label("Este perfil não tem paragon.");
        return;
    }
    let last = profile.paragon_steps.len() - 1;
    let step_index = state.paragon_step.unwrap_or(last).min(last);

    egui::Panel::left("paragon_list")
        .resizable(true)
        .default_size(330.0)
        .show(ui, |ui| {
            let mut selected = step_index;
            egui::ComboBox::from_id_salt("paragon_step")
                .selected_text(&profile.paragon_steps[selected].name)
                .show_ui(ui, |ui| {
                    for (i, s) in profile.paragon_steps.iter().enumerate() {
                        ui.selectable_value(&mut selected, i, &s.name);
                    }
                });
            if selected != step_index {
                state.paragon_step = Some(selected);
            }
            ui.add_space(6.0);
            let step = &profile.paragon_steps[selected];
            let total: usize = step.boards.iter().map(|b| b.nodes.len()).sum();
            ui.label(RichText::new(format!("{total} nós no total")).color(DIM));
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (i, b) in step.boards.iter().enumerate() {
                    let title = format!(
                        "{}. {}  ({} nós, rot {}°)",
                        i + 1,
                        b.name,
                        b.nodes.len(),
                        b.rotation
                    );
                    ui.selectable_value(&mut state.paragon_board, i, RichText::new(title).strong());
                    if let Some(g) = &b.glyph {
                        ui.label(
                            RichText::new(match g.level {
                                0 => format!("   glifo {}", g.name),
                                l => format!("   glifo {} (nível {l})", g.name),
                            })
                            .color(GREATER),
                        );
                    }
                    let notable: Vec<&str> = b
                        .notable_nodes
                        .iter()
                        .filter(|n| !n.id.contains("Socket"))
                        .map(|n| n.name.as_str())
                        .collect();
                    if !notable.is_empty() {
                        ui.label(
                            RichText::new(format!("   {}", notable.join(", ")))
                                .small()
                                .color(DIM),
                        );
                    }
                    ui.add_space(4.0);
                }
            });
        });

    let step = &profile.paragon_steps[step_index];
    state.paragon_board = state.paragon_board.min(step.boards.len().saturating_sub(1));
    if let Some(board) = step.boards.get(state.paragon_board) {
        paragon_canvas(ui, board, data);
    }
}

fn paragon_node_color(id: &str) -> Color32 {
    if id.contains("Legendary") {
        Color32::from_rgb(230, 120, 50)
    } else if id.contains("Rare") {
        Color32::from_rgb(225, 200, 70)
    } else if id.contains("Magic") {
        Color32::from_rgb(80, 130, 230)
    } else if id.contains("Socket") {
        Color32::from_rgb(190, 90, 220)
    } else if id.contains("Gate") || id.contains("Start") {
        Color32::from_rgb(90, 200, 120)
    } else {
        Color32::from_gray(170)
    }
}

pub fn paragon_canvas(ui: &mut egui::Ui, board: &d4c_core::ParagonBoard, data: &GameData) {
    let Some(layout) = data.paragon_layout(&board.board_id) else {
        ui.label("Layout do tabuleiro indisponível.");
        return;
    };
    let width = layout.width.max(1) as usize;
    let height = layout.nodes.len().div_ceil(width);
    let taken: std::collections::HashSet<u32> = board.nodes.iter().copied().collect();
    let names: HashMap<&str, &str> = board
        .notable_nodes
        .iter()
        .map(|n| (n.id.as_str(), n.name.as_str()))
        .collect();

    // Rotate (col, row) clockwise by the board rotation, as shown in game.
    let quarter_turns = (board.rotation / 90) % 4;
    let (cols, rows) = if quarter_turns % 2 == 1 {
        (height, width)
    } else {
        (width, height)
    };
    let rotate = |c: usize, r: usize| match quarter_turns {
        1 => (height - 1 - r, c),
        2 => (width - 1 - c, height - 1 - r),
        3 => (r, width - 1 - c),
        _ => (c, r),
    };

    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::hover());
    let area = response.rect.shrink(16.0);
    let cell = (area.width() / cols as f32).min(area.height() / rows as f32);
    let origin = area.center() - Vec2::new(cols as f32, rows as f32) * cell / 2.0;
    let pointer = response.hover_pos();
    let mut hovered = None;

    for (index, node) in layout.nodes.iter().enumerate() {
        let Some(id) = node else { continue };
        let (c, r) = rotate(index % width, index / width);
        let rect = Rect::from_min_size(
            origin + Vec2::new(c as f32, r as f32) * cell,
            Vec2::splat(cell),
        )
        .shrink(cell * 0.12);
        let color = paragon_node_color(id);
        let is_taken = taken.contains(&(index as u32));
        if is_taken {
            painter.rect_filled(rect, 3.0, color);
            painter.rect_stroke(
                rect,
                3.0,
                Stroke::new(1.5, Color32::WHITE),
                egui::StrokeKind::Inside,
            );
        } else {
            painter.rect_filled(rect, 3.0, color.gamma_multiply(0.18));
        }
        if pointer.is_some_and(|p| rect.contains(p)) {
            let name = names
                .get(id.as_str())
                .map_or_else(|| humanize_id(id), |n| n.to_string());
            let status = if is_taken { "pegar" } else { "não usado" };
            hovered = Some(format!("{name} ({status})"));
        }
    }
    painter.text(
        response.rect.left_top() + Vec2::new(4.0, 2.0),
        egui::Align2::LEFT_TOP,
        format!("{} — rotação {}°", board.name, board.rotation),
        egui::FontId::proportional(14.0),
        ui.visuals().text_color(),
    );
    if let Some(text) = hovered {
        response.on_hover_text_at_pointer(text);
    }
}

// ---------------------------------------------------------------- mercenaries

pub fn mercenaries(ui: &mut egui::Ui, profile: &Profile) {
    let Some(m) = &profile.mercenary else {
        ui.label("Este perfil não define mercenários.");
        return;
    };
    ui.label(RichText::new("Mercenário principal").small().color(DIM));
    ui.heading(&m.main.name);
    ui.label(RichText::new("Habilidades a escolher na árvore:").color(DIM));
    for s in &m.main_skills {
        let kind = match s.kind {
            SkillNodeKind::Skill => "skill",
            SkillNodeKind::Passive => "passiva",
            _ => "",
        };
        ui.label(format!("• {}  {}", s.name, kind));
    }
    ui.add_space(12.0);
    if let Some(r) = &m.reinforcement {
        ui.label(RichText::new("Reforço").small().color(DIM));
        ui.heading(&r.name);
        if let Some(s) = &m.reinforcement_skill {
            ui.label(format!("Habilidade: {}", s.name));
        }
    }
}
