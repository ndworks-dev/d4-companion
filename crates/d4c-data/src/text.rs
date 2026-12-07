//! English game text from the community data dump (DiabloTools/d4data).
//!
//! Files are fetched on demand (only what a build needs), in parallel, and
//! cached on disk. A missing file is cached as an empty file so it is not
//! requested again.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde_json::Value;

const BASE: &str = "https://raw.githubusercontent.com/DiabloTools/d4data/master/json";
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const PARALLEL_DOWNLOADS: usize = 8;

/// A d4data file, addressed by kind and name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TextFile {
    /// `enUS_Text/meta/StringList/{name}.stl.json`, e.g. `Power_Sorcerer_FrozenOrb`.
    StringList(String),
    /// `base/meta/Power/{name}.pow.json`, e.g. `Sorcerer_FrozenOrb`.
    Power(String),
}

impl TextFile {
    fn rel_path(&self) -> String {
        match self {
            TextFile::StringList(n) => format!("enUS_Text/meta/StringList/{n}.stl.json"),
            TextFile::Power(n) => format!("base/meta/Power/{n}.pow.json"),
        }
    }
}

pub struct GameText {
    client: reqwest::blocking::Client,
    cache_dir: PathBuf,
    refresh: bool,
    /// label (lowercase) -> text, per string list.
    strings: Mutex<HashMap<String, Option<HashMap<String, String>>>>,
    /// mod name hash -> mod id, per power.
    power_mods: Mutex<HashMap<String, Option<HashMap<u64, u32>>>>,
}

impl GameText {
    pub fn new(client: reqwest::blocking::Client, cache_dir: PathBuf, refresh: bool) -> Self {
        Self {
            client,
            cache_dir,
            refresh,
            strings: Mutex::default(),
            power_mods: Mutex::default(),
        }
    }

    /// Downloads the given files in parallel so later lookups hit the disk cache.
    pub fn prefetch(&self, files: &[TextFile]) {
        let mut pending: Vec<&TextFile> = files.iter().filter(|f| !self.is_cached(f)).collect();
        pending.dedup();
        if pending.is_empty() {
            return;
        }
        let chunk = pending.len().div_ceil(PARALLEL_DOWNLOADS);
        std::thread::scope(|s| {
            for group in pending.chunks(chunk) {
                s.spawn(move || {
                    for file in group {
                        let _ = self.load_file(file);
                    }
                });
            }
        });
    }

    /// A string from a string list, by label (case-insensitive), with markup removed.
    pub fn string(&self, list: &str, label: &str) -> Option<String> {
        let mut cache = self.strings.lock().unwrap();
        let table = cache
            .entry(list.to_string())
            .or_insert_with(|| self.load_string_list(list));
        table.as_ref()?.get(&label.to_ascii_lowercase()).cloned()
    }

    /// Display name of a power (skill, passive, mercenary skill...).
    pub fn power_name(&self, power: &str) -> Option<String> {
        self.string(&format!("Power_{power}"), "name")
    }

    /// Name of a skill upgrade, given its power and the mod name hash used by planners.
    pub fn power_mod_name(&self, power: &str, mod_hash: u64) -> Option<String> {
        let mod_id = {
            let mut cache = self.power_mods.lock().unwrap();
            let mods = cache
                .entry(power.to_string())
                .or_insert_with(|| self.load_power_mods(power));
            *mods.as_ref()?.get(&mod_hash)?
        };
        self.string(&format!("Power_{power}"), &format!("Mod{mod_id}_Name"))
    }

    /// Display name of an item, e.g. `Chest_Unique_Sorc_002`.
    pub fn item_name(&self, item_id: &str) -> Option<String> {
        self.string(&format!("Item_{item_id}"), "name")
    }

    pub fn paragon_node_name(&self, node: &str) -> Option<String> {
        self.string(&format!("ParagonNode_{node}"), "name")
    }

    fn load_string_list(&self, list: &str) -> Option<HashMap<String, String>> {
        let json = self.load_file(&TextFile::StringList(list.to_string()))?;
        Some(
            json["arStrings"]
                .as_array()?
                .iter()
                .filter_map(|e| {
                    let label = e["szLabel"].as_str()?.to_ascii_lowercase();
                    Some((label, strip_markup(e["szText"].as_str()?)))
                })
                .collect(),
        )
    }

    fn load_power_mods(&self, power: &str) -> Option<HashMap<u64, u32>> {
        let json = self.load_file(&TextFile::Power(power.to_string()))?;
        Some(
            json["arMods"]
                .as_array()?
                .iter()
                .filter_map(|m| {
                    let id = u32::try_from(m["dwModId"].as_u64()?).ok()?;
                    Some((m["szName"].as_u64()?, id))
                })
                .collect(),
        )
    }

    fn cache_path(&self, file: &TextFile) -> PathBuf {
        self.cache_dir.join("d4data").join(file.rel_path())
    }

    fn is_cached(&self, file: &TextFile) -> bool {
        !self.refresh && is_fresh(&self.cache_path(file))
    }

    /// Returns the parsed file, or `None` if it does not exist upstream.
    fn load_file(&self, file: &TextFile) -> Option<Value> {
        let path = self.cache_path(file);
        if !self.is_cached(file)
            && let Some(bytes) = self.download(file)
        {
            if let Some(dir) = path.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let tmp = path.with_extension("part");
            if fs::write(&tmp, &bytes).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
        let bytes = fs::read(&path).ok()?;
        if bytes.is_empty() {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    /// `Some(bytes)` on success, `Some(empty)` when the file does not exist,
    /// `None` on network errors (nothing is cached then).
    fn download(&self, file: &TextFile) -> Option<Vec<u8>> {
        let url = format!("{BASE}/{}", file.rel_path());
        let resp = self.client.get(&url).send().ok()?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Some(Vec::new());
        }
        Some(resp.error_for_status().ok()?.bytes().ok()?.to_vec())
    }
}

fn is_fresh(path: &Path) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < MAX_AGE)
}

/// Removes `{c_important}`, `{/c}`, `{u}`... formatting tags.
pub fn strip_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::strip_markup;

    #[test]
    fn strips_markup() {
        assert_eq!(
            strip_markup("{c_important}{u}Ice Spikes{/u}{/c} spawn"),
            "Ice Spikes spawn"
        );
        assert_eq!(strip_markup("Frozen Orb"), "Frozen Orb");
    }
}
