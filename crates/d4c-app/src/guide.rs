//! In-game guide: a click-through, always-on-top window with a page for
//! skills, one per paragon board, then mercenaries. Toggled and paged with
//! global hotkeys so it works while the game has focus.

use d4c_core::{Profile, SkillNodeKind, i18n::t, tr};
use d4c_data::GameData;
use eframe::egui::{self, Color32, RichText};

use crate::app::Tab;
use crate::views;

const WIDTH: f32 = 430.0;
const HEIGHT: f32 = 600.0;
/// The skills page has both the point list and the tree.
const SKILLS_HEIGHT: f32 = 860.0;
const DIM: Color32 = Color32::from_gray(150);

#[derive(Default)]
pub struct Guide {
    pub visible: bool,
    page: usize,
}

enum Page<'a> {
    Board(usize, &'a d4c_core::ParagonBoard),
    Skills,
    Mercenaries,
}

fn pages(profile: &Profile) -> Vec<Page<'_>> {
    let mut pages = vec![Page::Skills];
    let boards = profile
        .paragon_steps
        .last()
        .into_iter()
        .flat_map(|s| &s.boards);
    pages.extend(boards.enumerate().map(|(i, b)| Page::Board(i, b)));
    if profile.mercenary.is_some() {
        pages.push(Page::Mercenaries);
    }
    pages
}

/// Page for an app tab: `current` if it already fits, else the first that does.
fn page_for_tab(tab: Tab, profile: &Profile, current: usize) -> Option<usize> {
    let pages = pages(profile);
    let fits = |p: &Page| {
        matches!(
            (tab, p),
            (Tab::Skills, Page::Skills)
                | (Tab::Paragon, Page::Board(..))
                | (Tab::Mercenaries, Page::Mercenaries)
        )
    };
    if pages.get(current).is_some_and(fits) {
        return Some(current);
    }
    pages.iter().position(fits)
}

impl Guide {
    /// Shows or hides the guide. It opens on the page of the app's current tab;
    /// tabs without a page keep the last one shown.
    pub fn toggle(&mut self, tab: Tab, profile: Option<&Profile>) {
        self.visible = !self.visible;
        if !self.visible {
            return;
        }
        if let Some(page) = profile.and_then(|p| page_for_tab(tab, p, self.page)) {
            self.page = page;
        }
    }

    pub fn next_page(&mut self) {
        self.visible = true;
        self.page += 1;
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        profile: Option<&Profile>,
        data: Option<&GameData>,
        class_tree: &str,
        skill_step: usize,
        keys: (&str, &str),
    ) {
        let (Some(profile), Some(data), true) = (profile, data, self.visible) else {
            return;
        };
        let pages = pages(profile);
        self.page %= pages.len().max(1);
        let page = &pages[self.page];
        let (toggle_key, next_key) = keys;
        let height = match page {
            Page::Skills => SKILLS_HEIGHT,
            _ => HEIGHT,
        };

        let builder = egui::ViewportBuilder::default()
            .with_title(t("D4 Companion — guide", "D4 Companion — guia"))
            .with_decorations(false)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_position(egui::pos2(12.0, 110.0))
            .with_inner_size([WIDTH, height]);
        let page_count = pages.len();
        let index = self.page;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("guide_overlay"),
            builder,
            |ui, _| {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(18, 16, 14, 235))
                            .inner_margin(10.0),
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t("Guide", "Guia"))
                                    .strong()
                                    .color(Color32::from_rgb(230, 190, 70)),
                            );
                            ui.label(
                                RichText::new(tr!(
                                    "{}/{page_count} · {next_key} next · {toggle_key} closes",
                                    "{}/{page_count} · {next_key} próxima · {toggle_key} fecha",
                                    index + 1
                                ))
                                .small()
                                .color(DIM),
                            );
                        });
                        ui.separator();
                        match page {
                            Page::Board(i, board) => board_page(ui, *i, board, data),
                            Page::Skills => skills_page(ui, profile, skill_step, class_tree, data),
                            Page::Mercenaries => views::mercenaries(ui, profile, data, None),
                        }
                    });
            },
        );
    }
}

fn board_page(ui: &mut egui::Ui, index: usize, board: &d4c_core::ParagonBoard, data: &GameData) {
    ui.label(
        RichText::new(format!("Board {} — {}", index + 1, board.name))
            .size(17.0)
            .strong(),
    );
    let glyph = board
        .glyph
        .as_ref()
        .map(|g| tr!("glyph {}", "glifo {}", g.name))
        .unwrap_or_else(|| t("no glyph", "sem glifo").into());
    ui.label(
        RichText::new(tr!(
            "rotation {}° · {} nodes · {glyph}",
            "rotação {}° · {} nós · {glyph}",
            board.rotation,
            board.nodes.len()
        ))
        .color(Color32::from_rgb(230, 190, 70)),
    );
    let notable: Vec<&str> = board
        .notable_nodes
        .iter()
        .map(|n| n.name.as_str())
        .filter(|n| *n != "Glyph Socket")
        .collect();
    if !notable.is_empty() {
        ui.label(RichText::new(notable.join(", ")).small().color(DIM));
    }
    views::paragon_canvas(ui, board, data);
}

fn skills_page(
    ui: &mut egui::Ui,
    profile: &Profile,
    step: usize,
    class_tree: &str,
    data: &GameData,
) {
    ui.label(RichText::new("Skills").size(17.0).strong());
    let bar: Vec<&str> = profile.skill_bar.iter().map(|n| n.name.as_str()).collect();
    ui.label(tr!("Bar: {}", "Barra: {}", bar.join(", ")));
    if !profile.enchantments.is_empty() {
        let ench: Vec<&str> = profile
            .enchantments
            .iter()
            .map(|n| n.name.as_str())
            .collect();
        ui.label(tr!(
            "Enchantments: {}",
            "Encantamentos: {}",
            ench.join(", ")
        ));
    }
    let Some(step) = profile.skill_steps.get(step).or(profile.skill_steps.last()) else {
        return;
    };
    ui.add_space(6.0);
    ui.label(RichText::new(tr!("Step: {}", "Etapa: {}", step.name)).color(DIM));
    let taken: Vec<_> = step.nodes.iter().filter(|n| n.rank > 0).collect();
    for skill in taken.iter().filter(|n| n.kind == SkillNodeKind::Skill) {
        let upgrades: Vec<&str> = taken
            .iter()
            .filter(|m| m.kind != SkillNodeKind::Skill && m.power == skill.power)
            .map(|m| m.name.as_str())
            .collect();
        ui.label(RichText::new(format!("{}x {}", skill.rank, skill.name)).strong());
        if !upgrades.is_empty() {
            ui.label(
                RichText::new(format!("   {}", upgrades.join(" · ")))
                    .small()
                    .color(DIM),
            );
        }
    }
    let passives: Vec<String> = taken
        .iter()
        .filter(|n| n.kind != SkillNodeKind::Skill && n.power.is_none())
        .map(|n| format!("{}x {}", n.rank, n.name))
        .collect();
    if !passives.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(tr!("Passives: {}", "Passivas: {}", passives.join(", "))).small());
    }
    views::skill_tree_canvas(ui, class_tree, data, &views::taken_nodes(step));
}

impl Guide {
    /// Debug builds: `D4C_GUIDE=<page>` opens the guide on that page at startup.
    pub fn debug_initial() -> Self {
        let page = cfg!(debug_assertions)
            .then(|| std::env::var("D4C_GUIDE").ok()?.parse().ok())
            .flatten();
        Self {
            visible: page.is_some(),
            page: page.unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_on_the_tab_page() {
        let board = || d4c_core::ParagonBoard {
            board_id: String::new(),
            name: String::new(),
            rotation: 0,
            glyph: None,
            nodes: Vec::new(),
            width: None,
            position: None,
            notable_nodes: Vec::new(),
        };
        let profile = Profile {
            name: String::new(),
            level: 70,
            items: Vec::new(),
            skill_bar: Vec::new(),
            enchantments: Vec::new(),
            skill_steps: Vec::new(),
            paragon_steps: vec![d4c_core::ParagonStep {
                name: String::new(),
                boards: vec![board(), board()],
            }],
            mercenary: None,
            war_plans: Vec::new(),
        };
        let mut guide = Guide::default();
        guide.toggle(Tab::Skills, Some(&profile));
        assert_eq!((guide.visible, guide.page), (true, 0));
        // Closing keeps the page; reopening on Paragon goes to the first board.
        guide.toggle(Tab::Paragon, Some(&profile));
        assert!(!guide.visible);
        guide.toggle(Tab::Paragon, Some(&profile));
        assert_eq!(guide.page, 1);
        // Other tabs keep the last page.
        guide.page = 2;
        guide.visible = false;
        guide.toggle(Tab::Items, Some(&profile));
        assert_eq!(guide.page, 2);
    }
}
