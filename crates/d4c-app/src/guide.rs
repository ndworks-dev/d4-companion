//! In-game guide: a click-through, always-on-top window with one page per
//! paragon board, then skills, then mercenaries. Toggled and paged with
//! global hotkeys so it works while the game has focus.

use d4c_core::{Profile, SkillNodeKind};
use d4c_data::GameData;
use eframe::egui::{self, Color32, RichText};

use crate::views;

const WIDTH: f32 = 430.0;
const HEIGHT: f32 = 600.0;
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
    let mut pages: Vec<Page> = profile
        .paragon_steps
        .last()
        .into_iter()
        .flat_map(|s| s.boards.iter().enumerate())
        .map(|(i, b)| Page::Board(i, b))
        .collect();
    pages.push(Page::Skills);
    if profile.mercenary.is_some() {
        pages.push(Page::Mercenaries);
    }
    pages
}

impl Guide {
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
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
        keys: (&str, &str),
    ) {
        let (Some(profile), Some(data), true) = (profile, data, self.visible) else {
            return;
        };
        let pages = pages(profile);
        self.page %= pages.len().max(1);
        let page = &pages[self.page];
        let (toggle_key, next_key) = keys;

        let builder = egui::ViewportBuilder::default()
            .with_title("D4 Companion — guia")
            .with_decorations(false)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_position(egui::pos2(12.0, 110.0))
            .with_inner_size([WIDTH, HEIGHT]);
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
                                RichText::new("Guia")
                                    .strong()
                                    .color(Color32::from_rgb(230, 190, 70)),
                            );
                            ui.label(
                                RichText::new(format!(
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
                            Page::Skills => skills_page(ui, profile),
                            Page::Mercenaries => views::mercenaries(ui, profile),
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
        .map(|g| format!("glifo {}", g.name))
        .unwrap_or_else(|| "sem glifo".into());
    ui.label(
        RichText::new(format!(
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

fn skills_page(ui: &mut egui::Ui, profile: &Profile) {
    ui.label(RichText::new("Skills").size(17.0).strong());
    let bar: Vec<&str> = profile.skill_bar.iter().map(|n| n.name.as_str()).collect();
    ui.label(format!("Barra: {}", bar.join(", ")));
    if !profile.enchantments.is_empty() {
        let ench: Vec<&str> = profile
            .enchantments
            .iter()
            .map(|n| n.name.as_str())
            .collect();
        ui.label(format!("Encantamentos: {}", ench.join(", ")));
    }
    let Some(step) = profile.skill_steps.last() else {
        return;
    };
    ui.add_space(6.0);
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
        ui.label(RichText::new(format!("Passivas: {}", passives.join(", "))).small());
    }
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
