//! Global hotkeys (work while the game has focus), configurable at runtime.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use d4c_core::{i18n::t, tr};
use eframe::egui;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Action {
    /// Read the hovered item tooltip.
    Scan,
    /// Show/hide the paragon/mercenary guide overlay.
    Guide,
    /// Next page of the guide (paragon boards, skills, mercenaries).
    GuideNext,
}

impl Action {
    pub const ALL: [Action; 3] = [Action::Scan, Action::Guide, Action::GuideNext];

    pub fn default_spec(self) -> &'static str {
        match self {
            Action::Scan => "F8",
            Action::Guide => "F7",
            Action::GuideNext => "F6",
        }
    }

    pub fn storage_key(self) -> &'static str {
        match self {
            Action::Scan => "hotkey_scan",
            Action::Guide => "hotkey_guide",
            Action::GuideNext => "hotkey_guide_next",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::Scan => t("Scan item", "Ler item"),
            Action::Guide => t("Show/hide guide", "Mostrar/ocultar guia"),
            Action::GuideNext => t("Next guide page", "Próxima página do guia"),
        }
    }
}

pub struct Hotkeys {
    manager: Option<GlobalHotKeyManager>,
    bindings: HashMap<Action, (HotKey, String)>,
    ids: Arc<Mutex<HashMap<u32, Action>>>,
    pressed: Receiver<Action>,
    pub error: Option<String>,
}

impl Hotkeys {
    /// Registers each action with its saved spec (or the default).
    pub fn new(ctx: &egui::Context, saved: impl Fn(Action) -> Option<String>) -> Self {
        let ids: Arc<Mutex<HashMap<u32, Action>>> = Arc::default();
        let (tx, rx) = channel();
        {
            let ids = ids.clone();
            let ctx = ctx.clone();
            GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
                if e.state != HotKeyState::Pressed {
                    return;
                }
                if let Some(&action) = ids.lock().unwrap().get(&e.id) {
                    let _ = tx.send(action);
                    ctx.request_repaint();
                }
            }));
        }
        let manager = GlobalHotKeyManager::new().ok();
        let mut hotkeys = Self {
            error: manager.is_none().then(|| {
                t(
                    "could not create the hotkey manager",
                    "não foi possível criar o gerenciador de atalhos",
                )
                .into()
            }),
            manager,
            bindings: HashMap::new(),
            ids,
            pressed: rx,
        };
        for action in Action::ALL {
            let spec = saved(action).unwrap_or_else(|| action.default_spec().to_string());
            if let Err(e) = hotkeys.set(action, &spec) {
                hotkeys.error = Some(format!("{e:#}"));
                if spec != action.default_spec() {
                    let _ = hotkeys.set(action, action.default_spec());
                }
            }
        }
        hotkeys
    }

    /// Rebinds an action, e.g. `set(Action::Scan, "Ctrl+Shift+S")`.
    pub fn set(&mut self, action: Action, spec: &str) -> Result<()> {
        let hotkey: HotKey = spec
            .parse()
            .with_context(|| tr!("invalid hotkey: {spec}", "atalho inválido: {spec}"))?;
        if self
            .bindings
            .iter()
            .any(|(a, (h, _))| *a != action && h.id() == hotkey.id())
        {
            anyhow::bail!(tr!(
                "{spec} is already used by another action",
                "{spec} já está em uso por outra ação"
            ));
        }
        let manager = self.manager.as_ref().context(t(
            "hotkey manager unavailable",
            "gerenciador de atalhos indisponível",
        ))?;
        if let Some((old, _)) = self.bindings.get(&action) {
            if old.id() == hotkey.id() {
                return Ok(());
            }
            let _ = manager.unregister(*old);
            self.ids.lock().unwrap().remove(&old.id());
        }
        manager.register(hotkey).with_context(|| {
            tr!(
                "could not register {spec} (another program may be using it)",
                "não foi possível registrar {spec} (outro programa pode estar usando)"
            )
        })?;
        self.ids.lock().unwrap().insert(hotkey.id(), action);
        self.bindings.insert(action, (hotkey, spec.to_string()));
        Ok(())
    }

    pub fn spec(&self, action: Action) -> &str {
        self.bindings
            .get(&action)
            .map_or(action.default_spec(), |(_, s)| s.as_str())
    }

    /// Actions triggered since the last call.
    pub fn drain(&self) -> Vec<Action> {
        self.pressed.try_iter().collect()
    }
}

/// Builds a hotkey spec ("Ctrl+Shift+F8") from a key pressed in the app.
/// Returns `None` for keys the global hotkey API can't use.
pub fn spec_from_egui(key: egui::Key, mods: egui::Modifiers) -> Option<String> {
    use egui::Key;
    let name = match key {
        Key::Escape | Key::Enter | Key::Tab | Key::Backspace | Key::Space => return None,
        k => k.name(),
    };
    let mut spec = String::new();
    if mods.ctrl || mods.command {
        spec.push_str("Ctrl+");
    }
    if mods.alt {
        spec.push_str("Alt+");
    }
    if mods.shift {
        spec.push_str("Shift+");
    }
    spec.push_str(name);
    spec.parse::<HotKey>().ok().map(|_| spec)
}
