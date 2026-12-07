//! Game images (items, skills, mercenary portraits), downloaded in the
//! background on first use and kept in a disk cache. Drawing code asks for a
//! texture every frame; until it arrives it gets `None` and draws a placeholder.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{Context as _, Result, bail};
use eframe::egui::{self, ColorImage, Rect, TextureHandle, TextureOptions, pos2};

const WORKERS: usize = 6;
/// Maxroll's planner stylesheet carries the mercenary portraits as one sprite.
const PLANNER_CSS: &str = "https://assets-ng.maxroll.gg/d4-tools/static/css/embed.css";
/// Portraits in the sprite, left to right.
const PORTRAITS: [&str; 4] = ["Aldkin", "Raheir", "Subo", "Varyndi"];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Icon(u64),
    Portraits,
}

enum Slot {
    Loading,
    Ready(TextureHandle),
    Missing,
}

struct Store {
    slots: Mutex<HashMap<Key, Slot>>,
    queue: Mutex<Sender<Key>>,
}

static STORE: OnceLock<Store> = OnceLock::new();

/// Starts the download workers. Call once, before the first frame.
pub fn init(ctx: &egui::Context) {
    let (tx, rx) = channel::<Key>();
    let rx = Arc::new(Mutex::new(rx));
    let dir = d4c_data::default_cache_dir().join("icons");
    let _ = std::fs::create_dir_all(&dir);
    for _ in 0..WORKERS {
        let (rx, ctx, dir) = (rx.clone(), ctx.clone(), dir.clone());
        std::thread::spawn(move || worker(&rx, &ctx, &dir));
    }
    let _ = STORE.set(Store {
        slots: Mutex::new(HashMap::new()),
        queue: Mutex::new(tx),
    });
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

fn worker(rx: &Mutex<Receiver<Key>>, ctx: &egui::Context, dir: &std::path::Path) {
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

fn load(key: Key, client: &reqwest::blocking::Client, dir: &std::path::Path) -> Result<ColorImage> {
    let path: PathBuf = match key {
        Key::Icon(id) => dir.join(format!("{id}.webp")),
        Key::Portraits => dir.join("mercenaries.webp"),
    };
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(_) => {
            let bytes = match key {
                Key::Icon(id) => download(client, &d4c_data::icon_url(id))?,
                Key::Portraits => portrait_sprite(client)?,
            };
            let tmp = path.with_extension("part");
            std::fs::write(&tmp, &bytes)?;
            std::fs::rename(&tmp, &path)?;
            bytes
        }
    };
    let image = image::load_from_memory(&bytes)
        .context("decoding image")?
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

fn download(client: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>> {
    let resp = client.get(url).send()?.error_for_status()?;
    Ok(resp.bytes()?.to_vec())
}

/// Pulls the portrait sprite out of the planner stylesheet, where it is
/// inlined as a base64 WebP on the mercenary button rule.
fn portrait_sprite(client: &reqwest::blocking::Client) -> Result<Vec<u8>> {
    let css = String::from_utf8(download(client, PLANNER_CSS)?)?;
    let rule = css
        .match_indices("MercenaryButton__icon__")
        .map(|(i, _)| &css[i..])
        .find(|r| {
            let head = &r[..r.find('{').unwrap_or(0)];
            head.contains(":not(.mercenary_empty")
        })
        .context("portrait rule not found")?;
    const MARK: &str = "data:image/webp;base64,";
    let start = rule.find(MARK).context("portrait image not found")? + MARK.len();
    if rule[..start].contains('}') {
        bail!("portrait image not found");
    }
    let end = start + rule[start..].find(')').context("portrait image not closed")?;
    base64_decode(&rule[start..end])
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
    for c in text.bytes().filter(|&c| c != b'=' && !c.is_ascii_whitespace()) {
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
    #[test]
    fn decodes_base64() {
        assert_eq!(super::base64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(super::base64_decode("TWE=").unwrap(), b"Ma");
        assert_eq!(super::base64_decode("TQ==").unwrap(), b"M");
    }
}
