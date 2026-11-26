use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use d4c_core::Build;
use d4c_data::GameData;
use eframe::egui;

use crate::hotkeys::{self, Action, Hotkeys};
use crate::{guide, scanner, views};

const KEY_LAST_INPUT: &str = "last_input";
const KEY_LAST_PROFILE: &str = "last_profile";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Items,
    Skills,
    Paragon,
    Mercenaries,
    Scan,
}

struct Imported {
    data: Arc<GameData>,
    build: Build,
    default_profile: usize,
}

pub struct CompanionApp {
    input: String,
    data: Option<Arc<GameData>>,
    build: Option<Build>,
    profile: usize,
    tab: Tab,
    loading: Option<Receiver<anyhow::Result<Imported>>>,
    error: Option<String>,
    /// Profile name to restore after the first import of a session.
    restore_profile: Option<String>,
    pub views: views::ViewState,
    scanner: scanner::Scanner,
    hotkeys: Hotkeys,
    rebinding: Option<Action>,
    guide: guide::Guide,
}

impl CompanionApp {
    pub fn new(cc: &eframe::CreationContext<'_>, link: Option<String>) -> Self {
        let storage = cc.storage;
        let input = link
            .or_else(|| storage.and_then(|s| eframe::get_value::<String>(s, KEY_LAST_INPUT)))
            .unwrap_or_default();
        let restore_profile = storage.and_then(|s| eframe::get_value(s, KEY_LAST_PROFILE));
        let mut app = Self {
            input,
            data: None,
            build: None,
            profile: 0,
            tab: initial_tab(),
            loading: None,
            error: None,
            restore_profile,
            views: views::ViewState::default(),
            scanner: scanner::Scanner::default(),
            hotkeys: Hotkeys::new(&cc.egui_ctx, |a| {
                storage.and_then(|s| eframe::get_value(s, a.storage_key()))
            }),
            rebinding: None,
            guide: guide::Guide::debug_initial(),
        };
        if !app.input.trim().is_empty() {
            app.start_import(&cc.egui_ctx);
        }
        app
    }

    fn start_import(&mut self, ctx: &egui::Context) {
        let input = self.input.trim().to_string();
        let cached = self.data.clone();
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let data = match cached {
                    Some(d) => d,
                    None => Arc::new(GameData::load(&d4c_data::default_cache_dir(), false)?),
                };
                let client = d4c_data::http_client()?;
                let (build, default_profile) = d4c_d4builds::import_link(&input, &data, &client)?;
                Ok(Imported {
                    data,
                    build,
                    default_profile,
                })
            })();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.loading = Some(rx);
        self.error = None;
    }

    fn poll_import(&mut self) {
        let Some(rx) = &self.loading else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.loading = None;
        match result {
            Ok(imported) => {
                let restored = self
                    .restore_profile
                    .take()
                    .and_then(|name| imported.build.profiles.iter().position(|p| p.name == name));
                self.profile = restored.unwrap_or(imported.default_profile);
                self.data = Some(imported.data);
                self.build = Some(imported.build);
                self.views = views::ViewState::default();
            }
            Err(err) => self.error = Some(format!("{err:#}")),
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Build:");
            let field = egui::TextEdit::singleline(&mut self.input)
                .hint_text("link do Maxroll (planner ou guia) ou do d4builds")
                .desired_width(520.0);
            let response = ui.add(field);
            let submitted = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let busy = self.loading.is_some();
            if (ui
                .add_enabled(!busy, egui::Button::new("Importar"))
                .clicked()
                || submitted)
                && !busy
                && !self.input.trim().is_empty()
            {
                self.start_import(ui.ctx());
            }
            if busy {
                ui.spinner();
                ui.label(if d4c_d4builds::is_d4builds_url(&self.input) {
                    "abrindo o d4builds (leva cerca de 1 minuto)…"
                } else {
                    "carregando…"
                });
            }

            if let Some(build) = &self.build {
                ui.separator();
                let current = build
                    .profiles
                    .get(self.profile)
                    .map_or("", |p| p.name.as_str());
                egui::ComboBox::from_id_salt("profile")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for (i, p) in build.profiles.iter().enumerate() {
                            ui.selectable_value(&mut self.profile, i, &p.name);
                        }
                    });
            }
        });
        if let Some(err) = &self.error {
            ui.colored_label(egui::Color32::from_rgb(230, 90, 80), err);
        }
        if let Some(build) = &self.build {
            ui.horizontal(|ui| {
                ui.heading(&build.name);
                ui.label(format!("({})", build.class));
                let site = if build.source.provider == "d4builds" {
                    "d4builds"
                } else {
                    "Maxroll"
                };
                ui.hyperlink_to(format!("abrir no {site}"), &build.source.url);
            });
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Items, "Itens");
            ui.selectable_value(&mut self.tab, Tab::Skills, "Skills");
            ui.selectable_value(&mut self.tab, Tab::Paragon, "Paragon");
            ui.selectable_value(&mut self.tab, Tab::Mercenaries, "Mercenários");
            ui.selectable_value(&mut self.tab, Tab::Scan, "Leitura de itens");
        });
    }

    fn hotkey_settings(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Atalhos globais").strong());
        for action in Action::ALL {
            ui.horizontal(|ui| {
                ui.label(format!("{}:", action.label()));
                if self.rebinding == Some(action) {
                    ui.label(
                        egui::RichText::new("pressione a nova tecla… (Esc cancela)")
                            .color(egui::Color32::YELLOW),
                    );
                    let pressed = ui.input(|i| {
                        i.events.iter().find_map(|e| match e {
                            egui::Event::Key {
                                key,
                                pressed: true,
                                modifiers,
                                ..
                            } => Some((*key, *modifiers)),
                            _ => None,
                        })
                    });
                    match pressed {
                        Some((egui::Key::Escape, _)) => self.rebinding = None,
                        Some((key, mods)) => {
                            self.rebinding = None;
                            self.hotkeys.error = match hotkeys::spec_from_egui(key, mods) {
                                Some(spec) => self
                                    .hotkeys
                                    .set(action, &spec)
                                    .err()
                                    .map(|e| format!("{e:#}")),
                                None => Some(format!(
                                    "a tecla {} não pode ser usada como atalho",
                                    key.name()
                                )),
                            };
                        }
                        None => {}
                    }
                } else {
                    ui.monospace(self.hotkeys.spec(action));
                    if ui.small_button("alterar").clicked() {
                        self.rebinding = Some(action);
                    }
                    if self.hotkeys.spec(action) != action.default_spec()
                        && ui.small_button("padrão").clicked()
                    {
                        self.hotkeys.error = self
                            .hotkeys
                            .set(action, action.default_spec())
                            .err()
                            .map(|e| format!("{e:#}"));
                    }
                }
            });
        }
        if let Some(err) = &self.hotkeys.error {
            ui.colored_label(egui::Color32::from_rgb(230, 90, 80), err);
        }
    }

    fn scan_tab(&mut self, ui: &mut egui::Ui) {
        self.hotkey_settings(ui);
        ui.separator();
        ui.label(format!(
            "No jogo, passe o mouse sobre um item e aperte {}. O resultado aparece ao lado do \
             tooltip por alguns segundos e fica guardado aqui.",
            self.hotkeys.spec(Action::Scan)
        ));
        ui.label(
            egui::RichText::new(
                "Use o modo de tela cheia sem bordas (borderless) e ative \"Advanced Tooltip \
                 Information\" nas opções do jogo para ver as faixas de valores.",
            )
            .small()
            .color(egui::Color32::GRAY),
        );
        if self.scanner.is_running() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("lendo o item…");
            });
        }
        if let Some(err) = &self.scanner.error {
            ui.colored_label(egui::Color32::from_rgb(230, 90, 80), err);
        }
        if let Some((r, _)) = &self.scanner.last {
            ui.label(
                egui::RichText::new(format!("última leitura em {:.1}s", r.elapsed.as_secs_f32()))
                    .small()
                    .color(egui::Color32::GRAY),
            );
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, e) in self.scanner.history.iter().enumerate() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width().min(520.0));
                    ui.push_id(i, |ui| scanner::evaluation_ui(ui, e));
                });
                ui.add_space(6.0);
            }
        });
    }
}

impl eframe::App for CompanionApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_import();
        let profile = self
            .build
            .as_ref()
            .and_then(|b| b.profiles.get(self.profile));
        // While rebinding, the old key must not fire.
        let actions = self.hotkeys.drain();
        if self.rebinding.is_none() {
            for action in actions {
                match action {
                    Action::Scan => self.scanner.trigger(ctx, profile),
                    Action::Guide => self.guide.toggle(),
                    Action::GuideNext => self.guide.next_page(),
                }
            }
        }
        self.scanner.poll(ctx, profile);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(2.0);
        });

        self.scanner.overlay(ui.ctx());
        let profile = self
            .build
            .as_ref()
            .and_then(|b| b.profiles.get(self.profile));
        self.guide.show(
            ui.ctx(),
            profile,
            self.data.as_deref(),
            (
                self.hotkeys.spec(Action::Guide),
                self.hotkeys.spec(Action::GuideNext),
            ),
        );

        egui::CentralPanel::default().show(ui, |ui| {
            if self.tab == Tab::Scan {
                self.scan_tab(ui);
                return;
            }
            let (Some(build), Some(data)) = (&self.build, &self.data) else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        "Cole o link de uma build do Maxroll ou do d4builds e clique em Importar.",
                    );
                });
                return;
            };
            let Some(profile) = build.profiles.get(self.profile) else {
                return;
            };
            match self.tab {
                Tab::Items => views::items(ui, profile),
                Tab::Skills => views::skills(ui, profile, &build.class, data, &mut self.views),
                Tab::Paragon => views::paragon(ui, profile, data, &mut self.views),
                Tab::Mercenaries => views::mercenaries(ui, profile),
                Tab::Scan => {}
            }
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, KEY_LAST_INPUT, &self.input);
        if let Some(p) = self
            .build
            .as_ref()
            .and_then(|b| b.profiles.get(self.profile))
        {
            eframe::set_value(storage, KEY_LAST_PROFILE, &p.name);
        }
        for action in Action::ALL {
            eframe::set_value(
                storage,
                action.storage_key(),
                &self.hotkeys.spec(action).to_string(),
            );
        }
    }
}

/// Debug builds accept `D4C_TAB=skills|paragon|mercenaries` to open on a tab
/// (handy for screenshots); release builds always start on Items.
fn initial_tab() -> Tab {
    if !cfg!(debug_assertions) {
        return Tab::Items;
    }
    match std::env::var("D4C_TAB").as_deref() {
        Ok("skills") => Tab::Skills,
        Ok("paragon") => Tab::Paragon,
        Ok("mercenaries") => Tab::Mercenaries,
        Ok("scan") => Tab::Scan,
        _ => Tab::Items,
    }
}
