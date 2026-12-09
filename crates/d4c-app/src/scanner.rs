//! Global hotkey -> screenshot -> OCR of the hovered tooltip -> comparison
//! with the build, shown in a small always-on-top overlay next to the tooltip.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use d4c_core::Profile;
use d4c_core::scan::{self, Evaluation, ScannedItem, Verdict};
use d4c_core::{i18n::t, tr};
use d4c_data::GameData;
use eframe::egui::{self, Color32};

use crate::tooltip::{self, Mark, Tip, Tone};

const OVERLAY_SECONDS: u64 = 10;
/// Overlay width when the game tooltip's is unknown; otherwise it matches it.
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
            None => {
                self.error = Some(
                    t(
                        "Import a build before scanning items.",
                        "Importe uma build antes de ler itens.",
                    )
                    .into(),
                )
            }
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
        let (tx, ty, tw, _) = result.tooltip;
        // Same text size as the game's tooltip: it is 20.3em wide too.
        let game_width = if tw > 0.0 {
            (tw / ppp).clamp(300.0, 560.0)
        } else {
            OVERLAY_WIDTH
        };
        let em = game_width / tooltip::WIDTH_EM;
        let width = Tip::new(tooltip::kind_of(""), em).outer_width().ceil();
        let width_px = width * ppp;
        // Left of the tooltip (the inventory is on the right side of the screen).
        let x = if tx - width_px - 12.0 > 0.0 {
            tx - width_px - 12.0
        } else {
            result.tooltip.0 + result.tooltip.2 + 12.0
        };
        let e = &result.evaluation;
        let height = match self.overlay_height.get() {
            h if h > 0.0 => h,
            _ => {
                150.0 + (e.affixes.len() + e.missing.len() + e.item.powers.len() * 3) as f32 * 22.0
            }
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
            .with_transparent(true)
            .with_position(egui::pos2(x / ppp, y))
            .with_inner_size([width, height]);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("scan_overlay"),
            builder,
            |ui, _| {
                let used = egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(Color32::TRANSPARENT))
                    .show(ui, |ui| {
                        evaluation_tooltip(ui, e, image, em);
                        ui.min_rect().height()
                    })
                    .inner
                    .ceil();
                // Fit the window to what was drawn.
                if (used - self.overlay_height.get()).abs() > 1.0 {
                    self.overlay_height.set(used);
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                            width, used,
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
        bail!(t(
            "No item tooltip on screen. Hover an item before pressing the hotkey.",
            "Nenhum tooltip de item na tela. Passe o mouse sobre um item antes de apertar o atalho."
        ));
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
        Verdict::Keep => (t("KEEP", "GUARDAR"), Color32::from_rgb(90, 200, 90)),
        Verdict::Maybe => (t("MAYBE", "TALVEZ"), Color32::from_rgb(230, 190, 70)),
        Verdict::Upgrade => (t("EQUIP", "EQUIPAR"), Color32::from_rgb(80, 210, 200)),
        Verdict::Equipped => (t("EQUIPPED", "EQUIPADO"), Color32::from_rgb(150, 170, 200)),
        Verdict::Discard => (t("DISCARD", "DESCARTAR"), Color32::from_rgb(220, 80, 70)),
    }
}

/// Verdict bar over a copy of the game's tooltip, with each affix marked as
/// wanted by the build or not, and the build's affixes the item lacks.
/// `em` is the text size; the whole thing is `Tip::outer_width` wide.
pub fn evaluation_tooltip(ui: &mut egui::Ui, e: &Evaluation, image: Option<u64>, em: f32) {
    let tip = Tip::new(tooltip::kind_of(&e.item.type_line), em);
    let (label, color) = verdict_style(e.verdict);
    tip.banner(ui, label, color);
    tip.frame(ui, |ui| {
        let name = if e.item.name.is_empty() {
            t("(no name)", "(sem nome)")
        } else {
            e.item.name.as_str()
        };
        let stats: Vec<(String, Color32)> = e
            .item
            .item_power
            .map(|ip| {
                (
                    format!("{ip} Item Power"),
                    Color32::from_rgb(0xE3, 0xE0, 0xD9),
                )
            })
            .into_iter()
            .collect();
        let greater = e.item.affixes.iter().filter(|a| a.greater).count();
        tip.header(ui, name, &e.item.type_line, &stats, image, greater);
        tip.separator(ui);

        if let Some(dps) = e.item.dps {
            let delta = e.item.dps_delta.map(|d| {
                let (sign, c) = if d >= 0.0 {
                    ("+", tooltip::GOOD)
                } else {
                    ("", tooltip::BAD)
                };
                (format!("({sign}{})", tooltip::thousands(d)), c)
            });
            tip.headline(
                ui,
                &format!("{} Damage Per Second", tooltip::thousands(dps)),
                delta,
            );
        }
        for m in &e.affixes {
            let (mark, tone) = match (m.priority, m.ideal) {
                (Some(p), true) => (Mark::Priority(p), Tone::Wanted),
                (Some(_), false) => (Mark::Partial, Tone::Partial),
                (None, _) if m.tempered => (Mark::Tempered, Tone::Normal),
                (None, _) => (Mark::Cross, Tone::Dim),
            };
            let mut tags = Vec::new();
            if let (Some(p), false) = (m.priority, m.ideal) {
                tags.push((format!("#{p}"), tooltip::PARTIAL));
            }
            // Greater affixes keep the game's star; the priority moves to a tag.
            let mark = match mark {
                _ if !m.scanned.greater => mark,
                Mark::Priority(p) => {
                    tags.push((format!("#{p}"), tooltip::GOOD));
                    Mark::Greater
                }
                _ => Mark::Greater,
            };
            tip.line(ui, mark, tone, &m.scanned.text, &tags);
        }
        // An item has one power (aspect or unique); later blocks are lore text.
        // The build's aspect shows in the footer summary.
        if let Some(power) = e.item.powers.first() {
            tip.line(ui, Mark::Power, Tone::Power, power, &[]);
        }

        if !e.missing.is_empty() {
            tip.separator(ui);
            tip.section(ui, t("Missing from the build", "Faltam da build"));
            for missing in &e.missing {
                tip.line(ui, Mark::Cross, Tone::Missing, missing, &[]);
            }
        }

        tip.separator(ui);
        let mut footer = vec![(e.summary.clone(), color)];
        if let Some(c) = &e.comparison {
            footer.push((c.clone(), tooltip::BODY));
        }
        if let Some(b) = &e.build_item {
            footer.push((tr!("compared with {b}", "comparado com {b}"), tooltip::DIM));
        }
        tip.footer(ui, &footer);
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
