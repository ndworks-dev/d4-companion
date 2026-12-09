use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use d4c_core::Build;
use d4c_data::GameData;
use eframe::egui;

use crate::hotkeys::{self, Action, Hotkeys};
use crate::{guide, scanner, theme, update, views};

const KEY_LAST_INPUT: &str = "last_input";
const KEY_LAST_PROFILE: &str = "last_profile";
const KEY_LEVELING: &str = "leveling_mode";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Items,
    Skills,
    Paragon,
    Mercenaries,
    WarPlans,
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
    update: Updater,
}

/// How often the app looks for a new release while open.
const UPDATE_CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

/// The in-app updater: checks in the background, installs on request.
#[derive(Default)]
struct Updater {
    latest: Option<update::Release>,
    last_check: Option<std::time::Instant>,
    checking: Option<Receiver<Result<update::Release, String>>>,
    installing: Option<Receiver<Result<std::path::PathBuf, String>>>,
    /// The last error, shown only when the user asked (a check or an install).
    error: Option<String>,
    manual: bool,
}

impl Updater {
    fn check(&mut self, ctx: &egui::Context, manual: bool) {
        if self.checking.is_some() || self.installing.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::latest_release());
            ctx.request_repaint();
        });
        self.checking = Some(rx);
        self.last_check = Some(std::time::Instant::now());
        self.manual = manual;
        if manual {
            self.error = None;
        }
    }

    fn install(&mut self, ctx: &egui::Context) {
        let Some(release) = self.newer().cloned() else {
            return;
        };
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::install(&release));
            ctx.request_repaint();
        });
        self.installing = Some(rx);
        self.error = None;
    }

    fn newer(&self) -> Option<&update::Release> {
        self.latest
            .as_ref()
            .filter(|r| update::is_newer(&r.version))
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.checking
            && let Ok(result) = rx.try_recv()
        {
            self.checking = None;
            match result {
                Ok(release) => self.latest = Some(release),
                // Offline or no release yet: say so only when asked.
                Err(e) if self.manual => self.error = Some(e),
                Err(_) => {}
            }
        }
        if let Some(rx) = &self.installing
            && let Ok(result) = rx.try_recv()
        {
            self.installing = None;
            match result {
                Ok(exe) => {
                    update::restart_into(exe);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => self.error = Some(e),
            }
        }
        if self
            .last_check
            .is_none_or(|t| t.elapsed() >= UPDATE_CHECK_EVERY)
        {
            self.check(ctx, false);
        }
    }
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
            scanner: scanner::Scanner::new(
                storage
                    .and_then(|s| eframe::get_value(s, KEY_LEVELING))
                    .unwrap_or(true),
            ),
            hotkeys: Hotkeys::new(&cc.egui_ctx, |a| {
                storage.and_then(|s| eframe::get_value(s, a.storage_key()))
            }),
            rebinding: None,
            guide: guide::Guide::debug_initial(),
            update: Updater::default(),
        };
        update::clean_up();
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

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(theme::strong("D4 Companion").size(17.0).color(theme::TEXT));
        });
        ui.add_space(18.0);
        for (tab, icon, label) in [
            (Tab::Items, "⚔", "Itens"),
            (Tab::Skills, "⚡", "Skills"),
            (Tab::Paragon, "▦", "Paragon"),
            (Tab::Mercenaries, "👤", "Mercenários"),
            (Tab::WarPlans, "🗺", "War Plans"),
            (Tab::Scan, "🔍", "Leitura de itens"),
        ] {
            if theme::nav_item(ui, icon, label, self.tab == tab).clicked() {
                self.tab = tab;
            }
            ui.add_space(2.0);
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(14.0);
            // Bottom-up: the last line first.
            self.update_status(ui);
            ui.add_space(14.0);
            for action in Action::ALL.iter().rev() {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(self.hotkeys.spec(*action))
                            .monospace()
                            .size(12.0)
                            .color(theme::ACCENT),
                    );
                    ui.label(theme::muted(action.label()));
                });
            }
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(theme::eyebrow("Atalhos"));
            });
        });
    }

    /// Version, and the update button when a newer release exists. Drawn in
    /// the sidebar's bottom-up layout, so the lines go bottom first.
    fn update_status(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let u = &mut self.update;
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(theme::muted(format!("v{}", update::CURRENT)).size(12.0));
            if u.installing.is_some() {
                ui.spinner();
                ui.label(theme::muted("Atualizando…").size(12.0));
            } else if u.checking.is_some() {
                ui.spinner();
            } else if u.newer().is_none() {
                let check = ui.add(
                    egui::Label::new(
                        theme::muted("verificar atualizações")
                            .size(12.0)
                            .underline(),
                    )
                    .sense(egui::Sense::click()),
                );
                if check
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    u.check(&ctx, true);
                }
            }
        });
        if let Some(error) = &u.error {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(egui::RichText::new(error).size(11.0).color(theme::DANGER))
                        .wrap(),
                );
            });
        } else if u.manual && u.checking.is_none() && u.latest.is_some() && u.newer().is_none() {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(theme::muted("Você está na versão mais recente.").size(11.0));
            });
        }
        if let Some(release) = u.newer().cloned()
            && u.installing.is_none()
        {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                let button = egui::Button::new(
                    egui::RichText::new(format!("Atualizar para v{}", release.version))
                        .strong()
                        .color(theme::BG),
                )
                .fill(theme::ACCENT)
                .corner_radius(8.0);
                if ui
                    .add(button)
                    .on_hover_text("Baixa a nova versão, confere o checksum e reinicia o app.")
                    .clicked()
                {
                    u.install(&ctx);
                }
                if !release.page.is_empty() {
                    ui.hyperlink_to(theme::muted("novidades").size(12.0), &release.page);
                }
            });
        }
    }

    fn import_bar(&mut self, ui: &mut egui::Ui) {
        let busy = self.loading.is_some();
        ui.horizontal(|ui| {
            let button_width = 110.0;
            let field = egui::TextEdit::singleline(&mut self.input)
                .hint_text("Link do Maxroll (planner ou guia), do d4builds ou do Mobalytics")
                .margin(egui::Margin::symmetric(10, 8))
                .desired_width(ui.available_width() - button_width - 12.0);
            let response = ui.add(field);
            let submitted = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui
                .add_enabled(
                    !busy,
                    theme::primary_button("Importar").min_size(egui::vec2(button_width, 36.0)),
                )
                .clicked();
            if (clicked || submitted) && !busy && !self.input.trim().is_empty() {
                self.start_import(ui.ctx());
            }
        });
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(theme::muted(
                    if d4c_d4builds::is_d4builds_url(&self.input) {
                        "abrindo o d4builds (leva cerca de 1 minuto)…"
                    } else if d4c_d4builds::mobalytics::is_mobalytics_url(&self.input) {
                        "abrindo o Mobalytics numa janela do navegador (se aparecer uma \
                         verificação do Cloudflare, clique nela)…"
                    } else {
                        "carregando…"
                    },
                ));
            });
        }
        if let Some(err) = &self.error {
            ui.colored_label(theme::DANGER, err);
        }
    }

    fn page_header(&mut self, ui: &mut egui::Ui) {
        let Some(build) = &self.build else { return };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                let site = match build.source.provider.as_str() {
                    "d4builds" => "d4builds",
                    "mobalytics" => "Mobalytics",
                    _ => "Maxroll",
                };
                theme::page_header(ui, &format!("{} · {site}", build.class), &build.name);
                ui.hyperlink_to(
                    egui::RichText::new(format!("abrir no {site} ↗")).size(12.0),
                    &build.source.url,
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let names: Vec<&str> = build.profiles.iter().map(|p| p.name.as_str()).collect();
                theme::segmented(ui, &names, &mut self.profile);
            });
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
        ui.checkbox(&mut self.scanner.leveling, "Modo leveling")
            .on_hover_text(
                "Compara o item com o que está equipado (DPS ou Item Power e afixos úteis) em vez \
                 de exigir os afixos ideais da build. Desligue no endgame.",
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
        let profile = self
            .build
            .as_ref()
            .and_then(|b| b.profiles.get(self.profile));
        let data = self.data.as_deref();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.with_layout(
                egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true),
                |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(16.0, 16.0);
                    for (i, e) in self.scanner.history.iter().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(390.0);
                                let image = scanner::build_image(e, profile, data);
                                scanner::evaluation_tooltip(ui, e, image, 390.0 / 21.5);
                            });
                        });
                    }
                },
            );
        });
    }
}

impl eframe::App for CompanionApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_import();
        self.update.poll(ctx);
        crate::icons::install_fonts(ctx);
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
                    Action::Guide => self.guide.toggle(self.tab, profile),
                    Action::GuideNext => self.guide.next_page(),
                }
            }
        }
        self.scanner.poll(ctx, profile);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::left("sidebar")
            .exact_size(232.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(theme::SIDEBAR)
                    .stroke(egui::Stroke::new(1.0, theme::LINE))
                    .inner_margin(egui::Margin::symmetric(12, 0)),
            )
            .show(ui, |ui| self.sidebar(ui));

        let profile = self
            .build
            .as_ref()
            .and_then(|b| b.profiles.get(self.profile));
        self.scanner
            .overlay(ui.ctx(), profile, self.data.as_deref());
        self.guide.show(
            ui.ctx(),
            profile,
            self.data.as_deref(),
            self.build.as_ref().map_or("", |b| b.class.as_str()),
            self.views.skill_step,
            (
                self.hotkeys.spec(Action::Guide),
                self.hotkeys.spec(Action::GuideNext),
            ),
        );

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(28, 20)),
            )
            .show(ui, |ui| {
                self.import_bar(ui);
                ui.add_space(14.0);
                if self.tab == Tab::Scan {
                    theme::page_header(ui, "Leitura de itens", "Comparar com a build");
                    ui.add_space(10.0);
                    self.scan_tab(ui);
                    return;
                }
                self.page_header(ui);
                ui.add_space(14.0);
                let (Some(build), Some(data)) = (&self.build, &self.data) else {
                    ui.centered_and_justified(|ui| {
                        ui.label(theme::muted(
                            "Cole o link de uma build do Maxroll, do d4builds ou do Mobalytics e clique em \
                             Importar.",
                        ));
                    });
                    return;
                };
                let Some(profile) = build.profiles.get(self.profile) else {
                    return;
                };
                match self.tab {
                    Tab::Items => {
                        if build.source.provider == "mobalytics" {
                            theme::notice(
                                ui,
                                "Os guias do Mobalytics não informam os valores dos afixos, \
                                 só quais afixos usar. Por isso aparecem apenas os nomes.",
                            );
                            ui.add_space(10.0);
                        }
                        views::items(ui, profile, data, &mut self.views)
                    }
                    Tab::Skills => views::skills(ui, profile, &build.class, data, &mut self.views),
                    Tab::Paragon => views::paragon(ui, profile, data, &mut self.views),
                    Tab::Mercenaries => {
                        views::mercenaries(ui, profile, data, Some(&mut self.views))
                    }
                    Tab::WarPlans => views::war_plans(ui, profile, data, &mut self.views),
                    Tab::Scan => {}
                }
            });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, KEY_LAST_INPUT, &self.input);
        eframe::set_value(storage, KEY_LEVELING, &self.scanner.leveling);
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
        Ok("warplans") => Tab::WarPlans,
        Ok("scan") => Tab::Scan,
        _ => Tab::Items,
    }
}
