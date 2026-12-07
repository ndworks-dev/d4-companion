//! Global hotkey -> screenshot -> OCR of the hovered tooltip -> comparison
//! with the build, shown in a small always-on-top overlay next to the tooltip.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use d4c_core::Profile;
use d4c_core::scan::{self, Evaluation, ScannedItem, Verdict};
use d4c_data::GameData;
use eframe::egui::{self, Color32};

use crate::tooltip::{self, Mark};
use crate::theme;

const OVERLAY_SECONDS: u64 = 10;
const OVERLAY_WIDTH: f32 = 390.0;

pub struct ScanResult {
    pub evaluation: Evaluation,
    /// Tooltip rectangle in screen pixels (x, y, w, h).
    pub tooltip: (f32, f32, f32, f32),
    pub elapsed: Duration,
}

#[derive(Default)]
pub struct Scanner {
    running: Option<Receiver<Result<ScanResult>>>,
    pub last: Option<(ScanResult, Instant)>,
    pub history: Vec<Evaluation>,
    pub error: Option<String>,
    /// Judge items against the equipped ones instead of the build's ideal.
    pub leveling: bool,
    debug_done: bool,
    /// Measured height of the overlay contents, to size its window.
    overlay_height: std::cell::Cell<f32>,
}

impl Scanner {
    pub fn new(leveling: bool) -> Self {
        Self {
            leveling,
            ..Default::default()
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Starts a scan of the hovered tooltip (hotkey pressed).
    pub fn trigger(&mut self, ctx: &egui::Context, profile: Option<&Profile>) {
        if self.running.is_some() {
            return;
        }
        match profile {
            Some(p) => self.start(ctx, p.clone()),
            None => self.error = Some("Importe uma build antes de ler itens.".into()),
        }
    }

    /// Call every frame: collects results and expires the overlay.
    pub fn poll(&mut self, ctx: &egui::Context, profile: Option<&Profile>) {
        // Debug: scan the test image once, as soon as a build is loaded.
        if !self.debug_done && profile.is_some() && debug_scan_image().is_some() {
            self.debug_done = true;
            self.trigger(ctx, profile);
        }
        if let Some(rx) = &self.running
            && let Ok(result) = rx.try_recv()
        {
            self.running = None;
            match result {
                Ok(r) => {
                    self.error = None;
                    self.history.insert(0, r.evaluation.clone());
                    self.history.truncate(30);
                    self.last = Some((r, Instant::now()));
                }
                Err(e) => self.error = Some(format!("{e:#}")),
            }
        }
        if let Some((_, at)) = &self.last {
            let left = Duration::from_secs(OVERLAY_SECONDS).saturating_sub(at.elapsed());
            if left.is_zero() {
                self.last = None;
            } else {
                ctx.request_repaint_after(left.min(Duration::from_millis(500)));
            }
        }
    }

    fn start(&mut self, ctx: &egui::Context, profile: Profile) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        let leveling = self.leveling;
        // A visible overlay looks like a tooltip: let it close before capturing.
        let wait = if self.last.is_some() {
            Duration::from_millis(150)
        } else {
            Duration::ZERO
        };
        ctx.request_repaint();
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            let _ = tx.send(scan_screen(&profile, leveling));
            ctx.request_repaint();
        });
        self.running = Some(rx);
        self.last = None;
        self.overlay_height.set(0.0);
    }

    /// Always-on-top window next to the game's tooltip, drawn as a game tooltip
    /// with the build's view of each line.
    pub fn overlay(&self, ctx: &egui::Context, profile: Option<&Profile>, data: Option<&GameData>) {
        let Some((result, _)) = &self.last else {
            return;
        };
        let image = build_image(&result.evaluation, profile, data);
        let ppp = ctx.pixels_per_point();
        let (tx, ty, _, _) = result.tooltip;
        let width_px = OVERLAY_WIDTH * ppp;
        // Left of the tooltip (the inventory is on the right side of the screen).
        let x = if tx - width_px - 12.0 > 0.0 {
            tx - width_px - 12.0
        } else {
            result.tooltip.0 + result.tooltip.2 + 12.0
        };
        let e = &result.evaluation;
        let height = match self.overlay_height.get() {
            h if h > 0.0 => h,
            _ => 150.0 + (e.affixes.len() + e.missing.len() + e.item.powers.len() * 3) as f32 * 22.0,
        };
        // Keep it on screen.
        let screen_h = ctx
            .input(|i| i.viewport().monitor_size)
            .map_or(f32::MAX, |s| s.y);
        let y = (ty / ppp).min(screen_h - height - 8.0).max(0.0);

        let builder = egui::ViewportBuilder::default()
            .with_title("D4 Companion — item")
            .with_decorations(false)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_position(egui::pos2(x / ppp, y))
            .with_inner_size([OVERLAY_WIDTH, height]);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("scan_overlay"),
            builder,
            |ui, _| {
                let used = egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(tooltip::BG))
                    .show(ui, |ui| {
                        evaluation_tooltip(ui, e, image);
                        ui.min_rect().height()
                    })
                    .inner
                    .ceil();
                // Fit the window to what was drawn.
                if (used - self.overlay_height.get()).abs() > 1.0 {
                    self.overlay_height.set(used);
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                        OVERLAY_WIDTH,
                        used,
                    )));
                }
            },
        );
    }
}

/// Artwork of the build item the scan was compared with, when the scanned
/// item is that same item (uniques).
pub fn build_image(
    e: &Evaluation,
    profile: Option<&Profile>,
    data: Option<&GameData>,
) -> Option<u64> {
    let (profile, data) = (profile?, data?);
    let name = e.build_item.as_deref()?;
    if !e.item.name.eq_ignore_ascii_case(name) {
        return None;
    }
    let item = profile
        .items
        .iter()
        .find(|b| b.name.as_deref() == Some(name))?;
    data.item_image(&item.game_id)
}

fn scan_screen(profile: &Profile, leveling: bool) -> Result<ScanResult> {
    let started = Instant::now();
    let (screen, origin, rel_cursor) = match debug_scan_image() {
        Some(path) => {
            let img = image::open(&path)?.to_rgba8();
            (img, (0, 0), None)
        }
        None => {
            let cursor = d4c_vision::cursor_position();
            let (screen, origin) = d4c_vision::capture_screen(cursor)?;
            let rel = cursor.map(|(x, y)| ((x - origin.0) as f32, (y - origin.1) as f32));
            (screen, origin, rel)
        }
    };
    let ocr = d4c_vision::Ocr::new()?;
    let Some((tooltip, equipped)) =
        d4c_vision::read_tooltip_and_equipped(&ocr, &screen, rel_cursor)?
    else {
        bail!(
            "Nenhum tooltip de item na tela. Passe o mouse sobre um item antes de apertar o atalho."
        );
    };
    let item = ScannedItem::parse(&tooltip.lines);
    let evaluation = if leveling {
        let equipped: Vec<ScannedItem> = equipped
            .iter()
            .map(|t| ScannedItem::parse(&t.lines))
            .collect();
        scan::evaluate_leveling(item, tooltip.equipped, &equipped, profile)
    } else {
        scan::evaluate(item, profile)
    };
    let r = tooltip.rect;
    Ok(ScanResult {
        evaluation,
        tooltip: (r.x + origin.0 as f32, r.y + origin.1 as f32, r.w, r.h),
        elapsed: started.elapsed(),
    })
}

pub fn verdict_style(v: Verdict) -> (&'static str, Color32) {
    match v {
        Verdict::Keep => ("GUARDAR", Color32::from_rgb(90, 200, 90)),
        Verdict::Maybe => ("TALVEZ", Color32::from_rgb(230, 190, 70)),
        Verdict::Upgrade => ("EQUIPAR", Color32::from_rgb(80, 210, 200)),
        Verdict::Equipped => ("EQUIPADO", Color32::from_rgb(150, 170, 200)),
        Verdict::Discard => ("DESCARTAR", Color32::from_rgb(220, 80, 70)),
    }
}

/// Verdict banner over a game-like tooltip: each affix marked as wanted by
/// the build or not, then the build's affixes the item lacks.
pub fn evaluation_tooltip(ui: &mut egui::Ui, e: &Evaluation, image: Option<u64>) {
    let (label, color) = verdict_style(e.verdict);
    tooltip::banner(ui, label, color);
    ui.add_space(4.0);
    let accent = tooltip::rarity_color(&e.item.type_line);
    tooltip::frame(ui, accent, |ui| {
        let name = if e.item.name.is_empty() {
            "(sem nome)"
        } else {
            e.item.name.as_str()
        };
        let mut stats = Vec::new();
        if let Some(ip) = e.item.item_power {
            stats.push(format!("{ip} Item Power"));
        }
        if let Some(dps) = e.item.dps {
            let delta = e
                .item
                .dps_delta
                .map(|d| {
                    let sign = if d >= 0.0 { "+" } else { "" };
                    format!("  ({sign}{})", tooltip::thousands(d))
                })
                .unwrap_or_default();
            stats.push(format!("{} Damage Per Second{delta}", tooltip::thousands(dps)));
        }
        tooltip::header(ui, name, &e.item.type_line, &stats, accent, image);
        tooltip::separator(ui);

        if let Some(c) = &e.comparison {
            tooltip::paragraph(ui, c, tooltip::BODY, 14.0);
            ui.add_space(2.0);
        }
        for m in &e.affixes {
            let (mark, mark_color, text_color) = match (m.priority, m.ideal) {
                (Some(_), true) => (Mark::Check, tooltip::GOOD, tooltip::GOOD),
                (Some(_), false) => (Mark::Partial, tooltip::PARTIAL, tooltip::PARTIAL),
                (None, _) if m.tempered => (Mark::Tempered, theme::TEMPERED, theme::TEMPERED),
                (None, _) => (Mark::Cross, tooltip::DIM, tooltip::DIM),
            };
            let mut tags = Vec::new();
            if let Some(p) = m.priority {
                tags.push((format!("#{p}"), tooltip::DIM));
            }
            if m.scanned.greater {
                tags.push(("greater".to_string(), theme::GREATER));
            }
            tooltip::line(ui, mark, mark_color, &m.scanned.text, text_color, &tags);
        }
        // An item has one power (aspect or unique); later blocks are lore text.
        if let Some(power) = e.item.powers.first() {
            ui.add_space(2.0);
            let tags = match &e.aspect_match {
                Some(_) => vec![("aspecto da build".to_string(), tooltip::GOOD)],
                None => Vec::new(),
            };
            tooltip::line(ui, Mark::Power, tooltip::POWER, power, tooltip::POWER, &tags);
        }

        if !e.missing.is_empty() {
            tooltip::separator(ui);
            tooltip::section(ui, "Faltam da build");
            for missing in &e.missing {
                tooltip::line(ui, Mark::Cross, tooltip::BAD, missing, tooltip::BAD, &[]);
            }
        }

        tooltip::separator(ui);
        tooltip::paragraph(ui, &e.summary, color, 13.5);
        if let Some(b) = &e.build_item {
            tooltip::paragraph(ui, &format!("comparado com {b}"), tooltip::DIM, 13.0);
        }
    });
}

/// Debug builds only: `D4C_SCAN_IMAGE=<png>` makes scans read that screenshot
/// instead of the screen (for testing without the game).
fn debug_scan_image() -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var("D4C_SCAN_IMAGE").ok()
    } else {
        None
    }
}
