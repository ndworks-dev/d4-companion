//! Game images (items, skills, mercenary portraits, tooltip art) and the
//! game's fonts, downloaded in the background on first use and kept in a disk
//! cache. Drawing code asks for a texture every frame; until it arrives it gets
//! `None` and draws a placeholder.
//!
//! The tooltip art and fonts are the ones Maxroll's planner uses; their file
//! names carry a content hash, so they are looked up in the planner stylesheet.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context as _, Result, bail};
use eframe::egui::{
    self, ColorImage, FontData, FontFamily, FontInsert, FontPriority, InsertFontFamily, Rect,
    TextureHandle, TextureOptions, pos2,
};

use crate::theme;

const WORKERS: usize = 6;
/// Maxroll's planner stylesheet: tooltip art, fonts and the mercenary portraits.
const PLANNER_CSS: &str = "https://assets-ng.maxroll.gg/d4-tools/static/css/embed.css";
const MEDIA: &str = "https://assets-ng.maxroll.gg/d4-tools/static/media/";
/// Portraits in the sprite, left to right.
const PORTRAITS: [&str; 4] = ["Aldkin", "Raheir", "Subo", "Varyndi"];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Icon(u64),
    Portraits,
    Ui(UiAsset),
}

/// Pieces of the game's tooltip art.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UiAsset {
    /// The tooltip ground (9-slice).
    TooltipBase,
    /// The ornate border drawn over the content (9-slice, no center).
    TooltipFrame,
    /// Rarity tint of the frame (9-slice).
    Frame(FrameKind),
    /// Section header bar (top) and separator (middle).
    Headers,
    /// Sprite with the list bullets, 11 x 2 cells.
    Bullets,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FrameKind {
    Common,
    Magic,
    Rare,
    Legendary,
    Unique,
    Mythic,
    Set,
}

impl UiAsset {
    /// File name in Maxroll's media folder, without its content hash.
    fn stem(self) -> &'static str {
        match self {
            Self::TooltipBase => "tooltip-base",
            Self::TooltipFrame => "tooltip-frame",
            Self::Frame(FrameKind::Common) => "frame-common",
            Self::Frame(FrameKind::Magic) => "frame-magic",
            Self::Frame(FrameKind::Rare) => "frame-rare",
            Self::Frame(FrameKind::Legendary) => "frame-legendary",
            Self::Frame(FrameKind::Unique) => "frame-unique",
            Self::Frame(FrameKind::Mythic) => "frame-mythic",
            Self::Frame(FrameKind::Set) => "frame-set",
            Self::Headers => "headers",
            Self::Bullets => "bullets",
        }
    }
}

/// The game's fonts: (file stem, extension, family they are put in front of).
const FONTS: [(&str, &str, &str); 4] = [
    ("SansSerif", "ttf", theme::D4_BODY),
    ("SansSerif_Italic", "ttf", theme::D4_ITALIC),
    ("ExocetMedium", "ttf", theme::D4_TITLE),
    ("Serif", "otf", theme::D4_HEADER),
];

enum Slot {
    Loading,
    Ready(TextureHandle),
    Missing,
}

struct Store {
    slots: Mutex<HashMap<Key, Slot>>,
    queue: Mutex<Sender<Key>>,
    fonts: Mutex<Receiver<FontInsert>>,
}

static STORE: OnceLock<Store> = OnceLock::new();

/// Starts the download workers. Call once, before the first frame.
pub fn init(ctx: &egui::Context) {
    let (tx, rx) = channel::<Key>();
    let rx = Arc::new(Mutex::new(rx));
    let dir = d4c_data::default_cache_dir().join("icons");
    let _ = std::fs::create_dir_all(dir.join("ui"));
    for _ in 0..WORKERS {
        let (rx, ctx, dir) = (rx.clone(), ctx.clone(), dir.clone());
        std::thread::spawn(move || worker(&rx, &ctx, &dir));
    }
    let (font_tx, font_rx) = channel();
    {
        let (ctx, dir) = (ctx.clone(), dir.join("ui"));
        std::thread::spawn(move || load_fonts(&font_tx, &ctx, &dir));
    }
    let _ = STORE.set(Store {
        slots: Mutex::new(HashMap::new()),
        queue: Mutex::new(tx),
        fonts: Mutex::new(font_rx),
    });
}

/// Installs the game fonts as they arrive. Call every frame.
pub fn install_fonts(ctx: &egui::Context) {
    let Some(store) = STORE.get() else {
        return;
    };
    while let Ok(font) = store.fonts.lock().unwrap().try_recv() {
        ctx.add_font(font);
    }
}

fn get(key: Key) -> Option<TextureHandle> {
    let store = STORE.get()?;
    let mut slots = store.slots.lock().unwrap();
    match slots.get(&key) {
        Some(Slot::Ready(t)) => Some(t.clone()),
        Some(_) => None,
        None => {
            slots.insert(key, Slot::Loading);
            let _ = store.queue.lock().unwrap().send(key);
            None
        }
    }
}

/// Texture of a game image by its id (see [`d4c_data::icon_url`]).
pub fn icon(id: u64) -> Option<TextureHandle> {
    get(Key::Icon(id))
}

/// A piece of the tooltip art.
pub fn ui(asset: UiAsset) -> Option<TextureHandle> {
    get(Key::Ui(asset))
}

/// A mercenary's portrait: the sprite texture and the part of it to draw.
pub fn portrait(name: &str) -> Option<(TextureHandle, Rect)> {
    let index = PORTRAITS
        .iter()
        .position(|p| p.eq_ignore_ascii_case(name))?;
    let texture = get(Key::Portraits)?;
    let step = 1.0 / PORTRAITS.len() as f32;
    let left = index as f32 * step;
    Some((
        texture,
        Rect::from_min_max(pos2(left, 0.0), pos2(left + step, 1.0)),
    ))
}

fn worker(rx: &Mutex<Receiver<Key>>, ctx: &egui::Context, dir: &Path) {
    let Ok(client) = d4c_data::http_client() else {
        return;
    };
    loop {
        let Ok(key) = rx.lock().unwrap().recv() else {
            return;
        };
        let slot = match load(key, &client, dir) {
            Ok(image) => {
                let name = match key {
                    Key::Icon(id) => format!("icon-{id}"),
                    Key::Portraits => "portraits".into(),
                    Key::Ui(asset) => format!("ui-{}", asset.stem()),
                };
                Slot::Ready(ctx.load_texture(name, image, TextureOptions::LINEAR))
            }
            Err(_) => Slot::Missing,
        };
        if let Some(store) = STORE.get() {
            store.slots.lock().unwrap().insert(key, slot);
        }
        ctx.request_repaint();
    }
}

fn load(key: Key, client: &reqwest::blocking::Client, dir: &Path) -> Result<ColorImage> {
    let path: PathBuf = match key {
        Key::Icon(id) => dir.join(format!("{id}.webp")),
        Key::Portraits => dir.join("mercenaries.webp"),
        Key::Ui(asset) => dir.join("ui").join(format!("{}.webp", asset.stem())),
    };
    let bytes = cached(&path, || match key {
        Key::Icon(id) => download(client, &d4c_data::icon_url(id)),
        Key::Portraits => portrait_sprite(client),
        Key::Ui(UiAsset::Bullets) => bullet_sprite(client),
        Key::Ui(asset) => download(client, &media_url(client, asset.stem(), "webp")?),
    })?;
    let image = image::load_from_memory(&bytes)
        .context("decoding image")?
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

/// Reads `path`, or fetches it and writes it there.
fn cached(path: &Path, fetch: impl FnOnce() -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    if let Ok(bytes) = std::fs::read(path) {
        return Ok(bytes);
    }
    let bytes = fetch()?;
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(bytes)
}

fn load_fonts(tx: &Sender<FontInsert>, ctx: &egui::Context, dir: &Path) {
    let Ok(client) = d4c_data::http_client() else {
        return;
    };
    for (stem, ext, family) in FONTS {
        let path = dir.join(format!("{stem}.{ext}"));
        let Ok(bytes) = cached(&path, || download(&client, &media_url(&client, stem, ext)?)) else {
            continue;
        };
        let font = FontInsert {
            name: format!("d4-{stem}"),
            data: FontData::from_owned(bytes),
            families: vec![InsertFontFamily {
                family: FontFamily::Name(family.into()),
                priority: FontPriority::Highest,
            }],
        };
        if tx.send(font).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

fn download(client: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>> {
    let resp = client.get(url).send()?.error_for_status()?;
    Ok(resp.bytes()?.to_vec())
}

/// The planner stylesheet, fetched once per run.
fn planner_css(client: &reqwest::blocking::Client) -> Result<Arc<String>> {
    static CSS: Mutex<Option<Arc<String>>> = Mutex::new(None);
    let mut css = CSS.lock().unwrap();
    if let Some(css) = css.as_ref() {
        return Ok(css.clone());
    }
    let text = Arc::new(String::from_utf8(download(client, PLANNER_CSS)?)?);
    *css = Some(text.clone());
    Ok(text)
}

/// URL of `media/<stem>.<hash>.<ext>` as referenced by the stylesheet.
fn media_url(client: &reqwest::blocking::Client, stem: &str, ext: &str) -> Result<String> {
    find_media(&planner_css(client)?, stem, ext)
        .with_context(|| format!("{stem}.{ext} not found in the planner stylesheet"))
}

fn find_media(css: &str, stem: &str, ext: &str) -> Option<String> {
    let needle = format!("media/{stem}.");
    css.match_indices(&needle).find_map(|(i, _)| {
        let rest = &css[i + needle.len()..];
        let end = rest.find([')', '"', '\'', ' '])?;
        let (hash, found_ext) = rest[..end].split_once('.')?;
        (found_ext == ext && hash.chars().all(|c| c.is_ascii_alphanumeric()))
            .then(|| format!("{MEDIA}{stem}.{hash}.{ext}"))
    })
}

/// The base64 WebP image of the first rule whose selector matches `select`.
fn inline_image(css: &str, select: impl Fn(&str) -> bool) -> Result<Vec<u8>> {
    const MARK: &str = "data:image/webp;base64,";
    for rule in css.split('}') {
        let Some((selector, body)) = rule.split_once('{') else {
            continue;
        };
        if !select(selector) {
            continue;
        }
        if let Some(start) = body.find(MARK) {
            let data = &body[start + MARK.len()..];
            let end = data.find(')').context("inline image not closed")?;
            return base64_decode(&data[..end]);
        }
    }
    bail!("inline image not found")
}

/// Pulls the portrait sprite out of the planner stylesheet, where it is
/// inlined on the mercenary button rule.
fn portrait_sprite(client: &reqwest::blocking::Client) -> Result<Vec<u8>> {
    inline_image(&planner_css(client)?, |s| {
        s.contains("MercenaryButton__icon__") && s.contains(":not(.mercenary_empty")
    })
}

/// The list bullets of game tooltips (`ul li:before`).
fn bullet_sprite(client: &reqwest::blocking::Client) -> Result<Vec<u8>> {
    inline_image(&planner_css(client)?, |s| {
        s.trim() == ".d4t-GameTooltip ul li:before"
    })
}

fn base64_decode(text: &str) -> Result<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text
        .bytes()
        .filter(|&c| c != b'=' && !c.is_ascii_whitespace())
    {
        acc = (acc << 6) | value(c).context("invalid base64")?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_base64() {
        assert_eq!(base64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(base64_decode("TWE=").unwrap(), b"Ma");
        assert_eq!(base64_decode("TQ==").unwrap(), b"M");
    }

    #[test]
    fn finds_hashed_media() {
        let css = "a{src:url(https://x/static/media/SansSerif_Italic.4757117d.ttf)}\
                   b{src:url(https://x/static/media/SansSerif.7de2e008.ttf)}\
                   c{border-image:url(https://x/static/media/frame-unique.a534d576.webp) 128}";
        assert_eq!(
            find_media(css, "SansSerif", "ttf").as_deref(),
            Some("https://assets-ng.maxroll.gg/d4-tools/static/media/SansSerif.7de2e008.ttf")
        );
        assert!(find_media(css, "frame-unique", "webp").is_some());
        assert!(find_media(css, "frame-rare", "webp").is_none());
    }

    #[test]
    fn finds_inline_image_by_selector() {
        let css = ".a{background:url(data:image/webp;base64,TWFu)}\
                   .d4t-GameTooltip ul li:before{content:\"\";background-image:url(data:image/webp;base64,TWE=)}";
        let bytes = inline_image(css, |s| s.trim() == ".d4t-GameTooltip ul li:before").unwrap();
        assert_eq!(bytes, b"Ma");
    }
}
