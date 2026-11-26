//! Global hotkey -> screenshot -> OCR of the hovered tooltip -> comparison
//! with the build, shown in a small always-on-top overlay next to the tooltip.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use d4c_core::Profile;
use d4c_core::scan::{self, Evaluation, ScannedItem, Verdict};
use eframe::egui::{self, Color32, RichText};
use global_hotkey::hotkey::{Code, HotKey};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

pub const HOTKEY_LABEL: &str = "F8";
const OVERLAY_SECONDS: u64 = 10;
const OVERLAY_WIDTH: f32 = 360.0;

pub struct ScanResult {
    pub evaluation: Evaluation,
    /// Tooltip rectangle in screen pixels (x, y, w, h).
    pub tooltip: (f32, f32, f32, f32),
    pub elapsed: Duration,
}

pub struct Scanner {
    _manager: Option<GlobalHotKeyManager>,
    hotkey_id: u32,
    pressed: Receiver<()>,
    running: Option<Receiver<Result<ScanResult>>>,
    pub last: Option<(ScanResult, Instant)>,
    pub history: Vec<Evaluation>,
    pub error: Option<String>,
    debug_done: bool,
}

impl Scanner {
    pub fn new(ctx: &egui::Context) -> Self {
        let hotkey = HotKey::new(None, Code::F8);
        let (tx, rx): (Sender<()>, Receiver<()>) = channel();
        let manager = GlobalHotKeyManager::new().ok();
        let error = match &manager {
            Some(m) => m
                .register(hotkey)
                .err()
                .map(|e| format!("não foi possível registrar o atalho {HOTKEY_LABEL}: {e}")),
            None => Some("não foi possível criar o gerenciador de atalhos".into()),
        };
        let id = hotkey.id();
        let ctx = ctx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.id == id && e.state == HotKeyState::Pressed {
                let _ = tx.send(());
                ctx.request_repaint();
            }
        }));
        Self {
            _manager: manager,
            hotkey_id: id,
            pressed: rx,
            running: None,
            last: None,
            history: Vec::new(),
            error,
            debug_done: false,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Call every frame: starts a scan on hotkey press and collects results.
    pub fn poll(&mut self, ctx: &egui::Context, profile: Option<&Profile>) {
        let _ = self.hotkey_id;
        // Debug: scan the test image once, as soon as a build is loaded.
        let debug_trigger = !self.debug_done && profile.is_some() && debug_scan_image().is_some();
        if debug_trigger {
            self.debug_done = true;
        }
        if (self.pressed.try_iter().count() > 0 || debug_trigger) && self.running.is_none() {
            match profile {
                Some(p) => self.start(ctx, p.clone()),
                None => self.error = Some("Importe uma build antes de ler itens.".into()),
            }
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
        std::thread::spawn(move || {
            let _ = tx.send(scan_screen(&profile));
            ctx.request_repaint();
        });
        self.running = Some(rx);
        self.last = None;
    }

    /// Small always-on-top window next to the tooltip with the verdict.
    pub fn overlay(&self, ctx: &egui::Context) {
        let Some((result, _)) = &self.last else {
            return;
        };
        let ppp = ctx.pixels_per_point();
        let (tx, ty, _, _) = result.tooltip;
        let width_px = OVERLAY_WIDTH * ppp;
        // Left of the tooltip (the inventory is on the right side of the screen).
        let x = if tx - width_px - 12.0 > 0.0 {
            tx - width_px - 12.0
        } else {
            result.tooltip.0 + result.tooltip.2 + 12.0
        };
        let lines = result.evaluation.affixes.len() + result.evaluation.missing.len() + 4;
        let height = 34.0 + lines as f32 * 20.0;

        let builder = egui::ViewportBuilder::default()
            .with_title("D4 Companion — item")
            .with_decorations(false)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_position(egui::pos2(x / ppp, ty / ppp))
            .with_inner_size([OVERLAY_WIDTH, height]);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("scan_overlay"),
            builder,
            |ui, _| {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(18, 16, 14))
                            .inner_margin(10.0),
                    )
                    .show(ui, |ui| evaluation_ui(ui, &result.evaluation));
            },
        );
    }
}

fn scan_screen(profile: &Profile) -> Result<ScanResult> {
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
    let Some(tooltip) = d4c_vision::read_tooltip(&ocr, &screen, rel_cursor)? else {
        bail!(
            "Nenhum tooltip de item na tela. Passe o mouse sobre um item e aperte {HOTKEY_LABEL}."
        );
    };
    let item = ScannedItem::parse(&tooltip.lines);
    let evaluation = scan::evaluate(item, profile);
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
        Verdict::Discard => ("DESCARTAR", Color32::from_rgb(220, 80, 70)),
    }
}

/// Verdict, matched affixes and missing ideal affixes.
pub fn evaluation_ui(ui: &mut egui::Ui, e: &Evaluation) {
    let (label, color) = verdict_style(e.verdict);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).strong().size(18.0).color(color));
        ui.label(RichText::new(&e.summary).color(Color32::from_gray(200)));
    });
    let name = if e.item.name.is_empty() {
        "(sem nome)"
    } else {
        e.item.name.as_str()
    };
    ui.label(
        RichText::new(format!("{name} — {}", e.item.type_line))
            .small()
            .color(Color32::from_gray(150)),
    );
    if let Some(b) = &e.build_item {
        ui.label(
            RichText::new(format!("comparado com: {b}"))
                .small()
                .color(Color32::from_gray(150)),
        );
    }
    ui.add_space(4.0);
    for m in &e.affixes {
        let (mark, color) = match (m.priority, m.ideal) {
            (Some(_), true) => ("✔", Color32::from_rgb(90, 200, 90)),
            (Some(_), false) => ("~", Color32::from_rgb(200, 180, 90)),
            (None, _) if m.tempered => ("⚒", Color32::from_rgb(110, 170, 235)),
            (None, _) => ("✘", Color32::from_gray(120)),
        };
        let priority = m.priority.map(|p| format!(" #{p}")).unwrap_or_default();
        ui.label(RichText::new(format!("{mark} {}{priority}", m.scanned.text)).color(color));
    }
    for missing in &e.missing {
        ui.label(
            RichText::new(format!("falta: {missing}")).color(Color32::from_rgb(200, 120, 110)),
        );
    }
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
