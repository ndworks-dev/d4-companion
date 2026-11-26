//! Game data used to turn the numeric/internal ids found in build planners
//! into English names.
//!
//! Sources (downloaded on demand and cached locally):
//! - Diablo4Companion data files (MIT, josdemmers/Diablo4Companion): affixes,
//!   aspects, uniques, runes, paragon board and glyph names.
//! - Maxroll's public game data: skill trees, mercenaries and paragon board layouts.
//! - DiabloTools/d4data: English names of skills, upgrades and paragon nodes
//!   (see [`text`]), fetched per build.

pub mod text;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;

const D4C_BASE: &str =
    "https://raw.githubusercontent.com/josdemmers/Diablo4Companion/master/D4Companion/Data";
const MAXROLL_DATA_URL: &str = "https://assets-ng.maxroll.gg/d4-tools/game/data.min.json";
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
pub const USER_AGENT: &str = concat!("d4-companion/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct AffixInfo {
    pub id_name: String,
    pub description: String,
    /// The game multiplies the stored value by 100 for display (percentages).
    pub percent: bool,
}

#[derive(Debug, Clone)]
pub struct AspectInfo {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct UniqueInfo {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct SkillTreeNode {
    pub id: u32,
    pub reward_id: Option<String>,
    pub x: f64,
    pub y: f64,
}

/// A line between two skill tree nodes, optionally bent through `corners`.
#[derive(Debug, Clone)]
pub struct SkillTreeEdge {
    pub from: u32,
    pub to: u32,
    pub corners: Vec<(f64, f64)>,
}

#[derive(Debug, Clone)]
pub struct ParagonBoardLayout {
    pub width: u32,
    /// Row-major node ids; `None` for empty cells.
    pub nodes: Vec<Option<String>>,
}

/// What a skill tree node grants (from Maxroll's `skillTreeRewards`).
#[derive(Debug, Clone)]
pub struct SkillReward {
    /// 0 = skill, 1 = skill upgrade, 2 = passive.
    pub kind: u32,
    pub power: String,
    /// Name hash of the upgrade inside the power (upgrades only).
    pub mod_hash: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct MercenaryInfo {
    pub skills: Vec<String>,
    pub tree: Option<String>,
}

#[derive(Default)]
pub struct GameData {
    pub maxroll_version: String,
    affixes_by_sno: HashMap<u64, AffixInfo>,
    aspects_by_sno: HashMap<u64, AspectInfo>,
    uniques_by_item: HashMap<String, UniqueInfo>,
    uniques_by_sno: HashMap<u64, UniqueInfo>,
    runes: HashMap<String, String>,
    paragon_board_names: HashMap<String, String>,
    glyph_names: HashMap<String, String>,
    skill_trees: HashMap<String, HashMap<u32, SkillTreeNode>>,
    skill_tree_edges: HashMap<String, Vec<SkillTreeEdge>>,
    paragon_layouts: HashMap<String, ParagonBoardLayout>,
    mercenaries: HashMap<String, MercenaryInfo>,
    skill_rewards: HashMap<String, SkillReward>,
    text: Option<text::GameText>,
}

/// Where downloaded data files are kept: `%LOCALAPPDATA%\d4-companion\data`.
pub fn default_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("d4-companion")
        .join("data")
}

pub fn http_client() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(60))
        .build()
        .context("building HTTP client")
}

impl GameData {
    /// Loads all data files, downloading them when missing, older than a day,
    /// or when `refresh` is set. Falls back to a stale cache if a download fails.
    pub fn load(cache_dir: &Path, refresh: bool) -> Result<Self> {
        fs::create_dir_all(cache_dir)
            .with_context(|| format!("creating cache dir {}", cache_dir.display()))?;
        let client = http_client()?;
        let fetch = |name: &str, url: &str| fetch_cached(&client, cache_dir, name, url, refresh);
        let d4c = |file: &str| format!("{D4C_BASE}/{file}.enUS.json");

        let mut data = GameData::default();
        data.load_affixes(&fetch("Affixes.enUS.json", &d4c("Affixes"))?)?;
        data.load_aspects(&fetch("Aspects.enUS.json", &d4c("Aspects"))?)?;
        data.load_uniques(&fetch("Uniques.enUS.json", &d4c("Uniques"))?)?;
        data.load_runes(&fetch("Runes.enUS.json", &d4c("Runes"))?)?;
        data.paragon_board_names =
            load_name_list(&fetch("ParagonBoards.enUS.json", &d4c("ParagonBoards"))?)?;
        data.glyph_names =
            load_name_list(&fetch("ParagonGlyphs.enUS.json", &d4c("ParagonGlyphs"))?)?;
        data.load_maxroll(&fetch("maxroll-data.min.json", MAXROLL_DATA_URL)?)?;
        data.text = Some(text::GameText::new(
            client,
            cache_dir.to_path_buf(),
            refresh,
        ));
        Ok(data)
    }

    pub fn affix(&self, sno: u64) -> Option<&AffixInfo> {
        self.affixes_by_sno.get(&sno)
    }

    pub fn aspect(&self, sno: u64) -> Option<&AspectInfo> {
        self.aspects_by_sno.get(&sno)
    }

    /// Unique item by its item id (e.g. `Helm_Unique_Generic_005`).
    pub fn unique_item(&self, item_id: &str) -> Option<&UniqueInfo> {
        self.uniques_by_item.get(item_id)
    }

    /// Unique power by its affix sno (planners list it among the explicits).
    pub fn unique_power(&self, sno: u64) -> Option<&UniqueInfo> {
        self.uniques_by_sno.get(&sno)
    }

    /// Rune name from a planner socket id like `Rune_Condition_Summons`.
    pub fn rune(&self, socket_id: &str) -> Option<&str> {
        self.runes
            .get(socket_id)
            .or_else(|| self.runes.get(&format!("Item_{socket_id}")))
            .map(String::as_str)
    }

    pub fn paragon_board_name(&self, id: &str) -> Option<&str> {
        self.paragon_board_names.get(id).map(String::as_str)
    }

    pub fn glyph_name(&self, id: &str) -> Option<&str> {
        self.glyph_names.get(id).map(String::as_str)
    }

    /// Paragon board ids with this display name (names repeat only for "Start").
    pub fn paragon_boards_named(&self, name: &str) -> Vec<&str> {
        let mut ids: Vec<&str> = self
            .paragon_board_names
            .iter()
            .filter(|(_, n)| n.eq_ignore_ascii_case(name))
            .map(|(id, _)| id.as_str())
            .collect();
        ids.sort_unstable();
        ids
    }

    pub fn glyph_by_name(&self, name: &str) -> Option<&str> {
        self.glyph_names
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
            .map(|(id, _)| id.as_str())
    }

    /// Aspect by its display name (`Blasting`, `of Merciless Cold`).
    pub fn aspect_by_name(&self, name: &str) -> Option<(u64, &AspectInfo)> {
        self.aspects_by_sno
            .iter()
            .filter(|(_, a)| a.name.eq_ignore_ascii_case(name))
            .min_by_key(|(sno, _)| **sno)
            .map(|(sno, a)| (*sno, a))
    }

    /// Unique item id and info by display name (`Tibault's Will`).
    pub fn unique_by_name(&self, name: &str) -> Option<(&str, &UniqueInfo)> {
        let mut found: Vec<_> = self
            .uniques_by_item
            .iter()
            .filter(|(_, u)| u.name.eq_ignore_ascii_case(name))
            .collect();
        found.sort_by_key(|(id, _)| id.as_str());
        found.first().map(|(id, u)| (id.as_str(), *u))
    }

    pub fn skill_tree(&self, tree: &str) -> Option<&HashMap<u32, SkillTreeNode>> {
        self.skill_trees.get(tree)
    }

    pub fn skill_tree_edges(&self, tree: &str) -> &[SkillTreeEdge] {
        self.skill_tree_edges
            .get(tree)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub fn paragon_layout(&self, board_id: &str) -> Option<&ParagonBoardLayout> {
        self.paragon_layouts.get(board_id)
    }

    pub fn mercenary(&self, id: &str) -> Option<&MercenaryInfo> {
        self.mercenaries.get(id)
    }

    pub fn skill_reward(&self, reward_id: &str) -> Option<&SkillReward> {
        self.skill_rewards.get(reward_id)
    }

    /// Game text lookups (names of skills, upgrades, paragon nodes).
    pub fn text(&self) -> Option<&text::GameText> {
        self.text.as_ref()
    }

    fn load_affixes(&mut self, path: &Path) -> Result<()> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Raw {
            id_name: String,
            id_sno_list: Vec<String>,
            description: String,
            affix_attributes: Vec<RawAttr>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct RawAttr {
            localisation: String,
        }
        for raw in read_json::<Vec<Raw>>(path)? {
            let percent = raw
                .affix_attributes
                .first()
                .is_some_and(|a| a.localisation.replace(" ", "").contains("*100"));
            let info = AffixInfo {
                id_name: raw.id_name,
                description: raw.description,
                percent,
            };
            for sno in raw.id_sno_list.iter().filter_map(|s| s.parse().ok()) {
                self.affixes_by_sno
                    .entry(sno)
                    .or_insert_with(|| info.clone());
            }
        }
        Ok(())
    }

    fn load_aspects(&mut self, path: &Path) -> Result<()> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Raw {
            id_sno_list: Vec<String>,
            name: String,
            description: String,
        }
        for raw in read_json::<Vec<Raw>>(path)? {
            let info = AspectInfo {
                name: raw.name,
                description: raw.description,
            };
            for sno in raw.id_sno_list.iter().filter_map(|s| s.parse().ok()) {
                self.aspects_by_sno.insert(sno, info.clone());
            }
        }
        Ok(())
    }

    fn load_uniques(&mut self, path: &Path) -> Result<()> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Raw {
            id_sno_list: Vec<String>,
            id_name_item_list: Vec<String>,
            name: String,
            description: String,
        }
        for raw in read_json::<Vec<Raw>>(path)? {
            let info = UniqueInfo {
                name: raw.name,
                description: raw.description,
            };
            for item in raw.id_name_item_list {
                self.uniques_by_item.insert(item, info.clone());
            }
            for sno in raw.id_sno_list.iter().filter_map(|s| s.parse().ok()) {
                self.uniques_by_sno.insert(sno, info.clone());
            }
        }
        Ok(())
    }

    fn load_runes(&mut self, path: &Path) -> Result<()> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Raw {
            id_name: String,
            name: String,
        }
        for raw in read_json::<Vec<Raw>>(path)? {
            self.runes.insert(raw.id_name, raw.name);
        }
        Ok(())
    }

    fn load_maxroll(&mut self, path: &Path) -> Result<()> {
        let root: Value = read_json(path)?;
        self.maxroll_version = root["version"].as_str().unwrap_or_default().to_string();

        if let Some(trees) = root["skillTrees"].as_object() {
            for (name, tree) in trees {
                let raw_nodes = tree["nodes"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                // Connections reference nodes by their index in the array.
                let index_to_id: Vec<Option<u32>> = raw_nodes
                    .iter()
                    .map(|n| n["id"].as_u64().and_then(|id| u32::try_from(id).ok()))
                    .collect();
                let edges = tree["connections"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| {
                        let id = |key: &str| {
                            index_to_id
                                .get(usize::try_from(c[key].as_u64()?).ok()?)
                                .copied()
                                .flatten()
                        };
                        let corners = c["corners"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|p| Some((p["x"].as_f64()?, p["y"].as_f64()?)))
                            .collect();
                        Some(SkillTreeEdge {
                            from: id("node1")?,
                            to: id("node2")?,
                            corners,
                        })
                    })
                    .collect();
                self.skill_tree_edges.insert(name.clone(), edges);
                let nodes = tree["nodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|n| {
                        let id = u32::try_from(n["id"].as_u64()?).ok()?;
                        Some((
                            id,
                            SkillTreeNode {
                                id,
                                reward_id: n["rewardId"].as_str().map(str::to_string),
                                x: n["pos"]["x"].as_f64().unwrap_or_default(),
                                y: n["pos"]["y"].as_f64().unwrap_or_default(),
                            },
                        ))
                    })
                    .collect();
                self.skill_trees.insert(name.clone(), nodes);
            }
        }

        if let Some(boards) = root["paragonBoards"].as_object() {
            for (id, board) in boards {
                let Some(width) = board["width"].as_u64() else {
                    continue;
                };
                let nodes = board["nodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|n| n.as_str().map(str::to_string))
                    .collect();
                self.paragon_layouts.insert(
                    id.clone(),
                    ParagonBoardLayout {
                        width: width as u32,
                        nodes,
                    },
                );
            }
        }

        if let Some(mercs) = root["mercenaries"].as_object() {
            for (id, merc) in mercs {
                let skills = merc["skills"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s.as_str().map(str::to_string))
                    .collect();
                self.mercenaries.insert(
                    id.clone(),
                    MercenaryInfo {
                        skills,
                        tree: merc["tree"].as_str().map(str::to_string),
                    },
                );
            }
        }

        if let Some(rewards) = root["skillTreeRewards"].as_object() {
            for (id, r) in rewards {
                let Some(power) = r["power"].as_str() else {
                    continue;
                };
                self.skill_rewards.insert(
                    id.clone(),
                    SkillReward {
                        kind: r["type"].as_u64().unwrap_or_default() as u32,
                        power: power.to_string(),
                        mod_hash: r["mod"].as_u64(),
                    },
                );
            }
        }

        if self.skill_trees.is_empty() || self.paragon_layouts.is_empty() {
            bail!("Maxroll game data has an unexpected format (no skill trees or paragon boards)");
        }
        Ok(())
    }
}

fn load_name_list(path: &Path) -> Result<HashMap<String, String>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Raw {
        id_name: String,
        name: String,
    }
    Ok(read_json::<Vec<Raw>>(path)?
        .into_iter()
        .map(|r| (r.id_name, r.name))
        .collect())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    // Some files ship with a UTF-8 BOM.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice(bytes).with_context(|| format!("parsing {}", path.display()))
}

fn fetch_cached(
    client: &reqwest::blocking::Client,
    dir: &Path,
    name: &str,
    url: &str,
    refresh: bool,
) -> Result<PathBuf> {
    let path = dir.join(name);
    let fresh = fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < MAX_AGE);
    if fresh && !refresh {
        return Ok(path);
    }

    let download = || -> Result<Vec<u8>> {
        let resp = client.get(url).send()?.error_for_status()?;
        Ok(resp.bytes()?.to_vec())
    };
    match download() {
        Ok(bytes) => {
            let tmp = path.with_extension("part");
            fs::write(&tmp, &bytes)?;
            fs::rename(&tmp, &path)?;
            Ok(path)
        }
        Err(err) if path.exists() => {
            eprintln!("warning: could not refresh {name} ({err:#}); using cached copy");
            Ok(path)
        }
        Err(err) => Err(err.context(format!("downloading {url}"))),
    }
}
