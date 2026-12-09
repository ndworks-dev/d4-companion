//! Imports builds from Maxroll's Diablo 4 planner.
//!
//! The planner API (`planners.maxroll.gg/profiles/d4/{id}`) returns a JSON
//! document whose `data` field is itself a JSON string holding the profiles
//! and items. Ids inside it are resolved with [`d4c_data::GameData`].

use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use d4c_core::*;
use d4c_data::GameData;
use d4c_data::text::TextFile;
use serde::Deserialize;

const PROFILE_API: &str = "https://planners.maxroll.gg/profiles/d4";

/// A planner reference parsed from user input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannerRef {
    pub id: String,
    /// 1-based profile index from the URL fragment (`#4`), if any.
    pub profile: Option<usize>,
}

/// Accepts a planner URL (`maxroll.gg/d4/planner/uyz7y00t#4`), a bare planner id,
/// or a build guide URL (`maxroll.gg/d4/build-guides/...`), whose page is
/// fetched to find the planner it embeds.
pub fn resolve_input(input: &str, client: &reqwest::blocking::Client) -> Result<PlannerRef> {
    let input = input.trim();
    if let Some(r) = parse_planner_url(input) {
        return Ok(r);
    }
    if input.contains("maxroll.gg/d4/build-guides/") {
        let html = client
            .get(input)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.text())
            .with_context(|| format!("fetching build guide {input}"))?;
        return parse_planner_url(&html).with_context(|| {
            d4c_core::tr!(
                "no planner link found in {input}",
                "nenhum link de planner encontrado em {input}"
            )
        });
    }
    if !input.is_empty() && input.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(PlannerRef {
            id: input.to_string(),
            profile: None,
        });
    }
    bail!(d4c_core::tr!(
        "not a Maxroll, d4builds or Mobalytics build link: {input}",
        "não é um link de build do Maxroll, do d4builds ou do Mobalytics: {input}"
    ))
}

/// Finds the first `d4/planner/<id>[#n]` occurrence in `text`.
pub fn parse_planner_url(text: &str) -> Option<PlannerRef> {
    const MARKER: &str = "d4/planner/";
    let mut rest = text;
    while let Some(pos) = rest.find(MARKER) {
        rest = &rest[pos + MARKER.len()..];
        let id: String = rest
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        // Skip non-planner pages such as `d4/planner/builds` (planner ids contain digits).
        if !id.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        let after = &rest[id.len()..];
        let profile = after
            .strip_prefix('#')
            .map(|s| {
                s.chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
            })
            .and_then(|n| n.parse().ok());
        return Some(PlannerRef { id, profile });
    }
    None
}

#[derive(Deserialize)]
struct ApiResponse {
    name: String,
    data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlannerData {
    profiles: Vec<RawProfile>,
    #[serde(default)]
    items: HashMap<String, RawItem>,
    #[serde(default)]
    active_profile: Option<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawProfile {
    name: String,
    #[serde(default)]
    level: Option<u32>,
    #[serde(default)]
    items: HashMap<String, u64>,
    #[serde(default)]
    skill_tree: Option<RawSteps<RawRanks>>,
    #[serde(default)]
    skill_bar: Vec<Option<String>>,
    #[serde(default)]
    enchants: Vec<Option<String>>,
    #[serde(default)]
    paragon: Option<RawSteps<RawBoards>>,
    #[serde(default)]
    mercenary: Option<RawMercenary>,
    /// Node ids per War Plan tree (in [`GameData::war_plan_trees`] order), one
    /// entry per point, in spending order.
    #[serde(default)]
    war_plans: Vec<Vec<u32>>,
}

#[derive(Deserialize)]
struct RawSteps<T> {
    #[serde(default = "Vec::new")]
    steps: Vec<RawStep<T>>,
}

#[derive(Deserialize)]
struct RawStep<T> {
    #[serde(default)]
    name: String,
    data: T,
}

/// Node ids and their ranks. Older planners store a map (`{"610": 2}`), newer
/// ones a list of points in spending order (`[610, 610]`).
#[derive(Debug, Default, Deserialize)]
#[serde(from = "RawRanksFormat")]
struct RawRanks(HashMap<String, u32>);

#[derive(Deserialize)]
#[serde(untagged)]
enum RawRanksFormat {
    Map(HashMap<String, u32>),
    Points(Vec<u32>),
}

impl From<RawRanksFormat> for RawRanks {
    fn from(format: RawRanksFormat) -> Self {
        match format {
            RawRanksFormat::Map(ranks) => Self(ranks),
            RawRanksFormat::Points(points) => {
                let mut ranks = HashMap::new();
                for id in points {
                    *ranks.entry(id.to_string()).or_default() += 1;
                }
                Self(ranks)
            }
        }
    }
}

/// Paragon boards of a step: a bare list in older planners, or an object with
/// the list and the node order in newer ones.
#[derive(Deserialize)]
#[serde(from = "RawBoardsFormat")]
struct RawBoards(Vec<RawBoard>);

#[derive(Deserialize)]
#[serde(untagged)]
enum RawBoardsFormat {
    List(Vec<RawBoard>),
    Object { boards: Vec<RawBoard> },
}

impl From<RawBoardsFormat> for RawBoards {
    fn from(format: RawBoardsFormat) -> Self {
        match format {
            RawBoardsFormat::List(boards) | RawBoardsFormat::Object { boards } => Self(boards),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawBoard {
    id: String,
    #[serde(default)]
    nodes: RawRanks,
    #[serde(default)]
    rotation: u32,
    #[serde(default)]
    glyph: Option<String>,
    #[serde(default)]
    glyph_level: Option<u32>,
    #[serde(default)]
    position: Option<RawPosition>,
}

#[derive(Deserialize)]
struct RawPosition {
    x: i32,
    y: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMercenary {
    id: String,
    #[serde(default)]
    tree: RawRanks,
    #[serde(default)]
    support: Option<String>,
    #[serde(default)]
    support_skills: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawItem {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    mythic: bool,
    #[serde(default)]
    explicits: Vec<RawAffix>,
    #[serde(default)]
    tempered: Vec<RawAffix>,
    #[serde(default)]
    aspects: Vec<RawAffix>,
    #[serde(default)]
    sockets: Vec<Option<String>>,
}

#[derive(Deserialize)]
struct RawAffix {
    nid: u64,
    #[serde(default)]
    values: Vec<f64>,
    #[serde(default)]
    greater: bool,
}

/// Downloads a planner and resolves every profile in it.
pub fn import(
    planner: &PlannerRef,
    data: &GameData,
    client: &reqwest::blocking::Client,
) -> Result<(Build, usize)> {
    let url = format!("{PROFILE_API}/{}", planner.id);
    let resp: ApiResponse = client
        .get(&url)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .with_context(|| format!("fetching planner {}", planner.id))?;
    let planner_data: PlannerData =
        serde_json::from_str(&resp.data).context("parsing planner data")?;

    let default_profile = planner
        .profile
        .map(|n| n.saturating_sub(1))
        .or(planner_data.active_profile)
        .unwrap_or(0)
        .min(planner_data.profiles.len().saturating_sub(1));

    let build = resolve(resp.name, &planner.id, planner_data, data);
    Ok((build, default_profile))
}

fn resolve(name: String, id: &str, raw: PlannerData, data: &GameData) -> Build {
    let class_tree = detect_class_tree(&raw.profiles, data);
    if let Some(text) = data.text() {
        text.prefetch(&text_files_for(&raw, class_tree.as_deref(), data));
    }
    let profiles = raw
        .profiles
        .iter()
        .map(|p| resolve_profile(p, &raw.items, class_tree.as_deref(), data))
        .collect();
    Build {
        source: BuildSource {
            provider: "maxroll".into(),
            id: id.into(),
            url: format!("https://maxroll.gg/d4/planner/{id}"),
        },
        name,
        class: class_tree.unwrap_or_else(|| "Unknown".into()),
        profiles,
    }
}

/// Picks the class skill tree that contains the most nodes used by the build.
fn detect_class_tree(profiles: &[RawProfile], data: &GameData) -> Option<String> {
    let used: Vec<u32> = profiles
        .iter()
        .filter_map(|p| p.skill_tree.as_ref())
        .flat_map(|t| &t.steps)
        .flat_map(|s| s.data.0.keys())
        .filter_map(|k| k.parse().ok())
        .collect();
    let skill_bar_prefix: Vec<&str> = profiles
        .iter()
        .flat_map(|p| p.skill_bar.iter().flatten())
        .map(String::as_str)
        .collect();

    CLASS_TREES
        .iter()
        .filter_map(|&tree| {
            let nodes = data.skill_tree(tree)?;
            let node_hits = used.iter().filter(|id| nodes.contains_key(id)).count();
            let bar_hits = skill_bar_prefix
                .iter()
                .filter(|s| s.contains(&format!("{tree}_")))
                .count();
            Some((tree, bar_hits * 1000 + node_hits))
        })
        .max_by_key(|&(_, score)| score)
        .filter(|&(_, score)| score > 0)
        .map(|(tree, _)| tree.to_string())
}

pub const CLASS_TREES: &[&str] = &[
    "Barbarian",
    "Druid",
    "Necromancer",
    "Paladin",
    "Rogue",
    "Sorcerer",
    "Spiritborn",
    "Warlock",
];

fn resolve_profile(
    p: &RawProfile,
    items: &HashMap<String, RawItem>,
    class_tree: Option<&str>,
    data: &GameData,
) -> Profile {
    // In planner slot order: charms share a slot, and the map has no order.
    let mut slots: Vec<(&String, &u64)> = p.items.iter().collect();
    slots.sort_by_key(|(slot, _)| slot.parse::<u32>().unwrap_or(u32::MAX));
    let mut build_items: Vec<BuildItem> = slots
        .into_iter()
        .filter_map(|(slot, item_key)| {
            let raw = items.get(&item_key.to_string())?;
            Some(resolve_item(slot_from_key(slot), raw, data))
        })
        .collect();
    build_items.sort_by_key(|i| i.slot);

    let skill_steps = p
        .skill_tree
        .iter()
        .flat_map(|t| &t.steps)
        .map(|step| SkillStep {
            name: step.name.clone(),
            nodes: resolve_tree_nodes(&step.data.0, class_tree, data),
        })
        .collect();

    let paragon_steps = p
        .paragon
        .iter()
        .flat_map(|t| &t.steps)
        .map(|step| ParagonStep {
            name: step.name.clone(),
            boards: step.data.0.iter().map(|b| resolve_board(b, data)).collect(),
        })
        .collect();

    Profile {
        name: p.name.clone(),
        level: p.level.unwrap_or_default(),
        items: build_items,
        skill_bar: p
            .skill_bar
            .iter()
            .flatten()
            .map(|s| named_power(s, data))
            .collect(),
        enchantments: p
            .enchants
            .iter()
            .flatten()
            .map(|s| named_power(s, data))
            .collect(),
        skill_steps,
        paragon_steps,
        mercenary: p.mercenary.as_ref().map(|m| resolve_mercenary(m, data)),
        war_plans: p
            .war_plans
            .iter()
            .zip(data.war_plan_trees())
            .filter(|(points, _)| !points.is_empty())
            .map(|(points, tree)| {
                let points: Vec<(u32, u32)> = points.iter().map(|&id| (id, 1)).collect();
                war_plan(tree, &points, data)
            })
            .collect(),
    }
}

fn slot_from_key(key: &str) -> Slot {
    match key.parse::<u32>().unwrap_or(u32::MAX) {
        4 => Slot::Helm,
        5 => Slot::Chest,
        6 => Slot::OffHand,
        7 | 11 => Slot::MainHand,
        12 => Slot::OffHand,
        8 | 9 => Slot::TwoHand,
        10 => Slot::Ranged,
        13 => Slot::Gloves,
        14 => Slot::Pants,
        15 => Slot::Boots,
        16 => Slot::Ring1,
        17 => Slot::Ring2,
        18 => Slot::Amulet,
        20 => Slot::Seal,
        21..=26 => Slot::Charm,
        n => Slot::Unknown(n),
    }
}

fn resolve_item(slot: Slot, raw: &RawItem, data: &GameData) -> BuildItem {
    let rarity = if raw.mythic || raw.id.contains("MythicUnique") {
        Rarity::Mythic
    } else if raw.id.contains("_Set_") {
        Rarity::Set
    } else if raw.id.contains("_Unique_") {
        Rarity::Unique
    } else if raw.id.contains("_Legendary_") {
        Rarity::Legendary
    } else {
        Rarity::Other
    };
    let unique = data.unique_item(&raw.id);
    let unique_name = data.unique_item_name(&raw.id);
    // Unique seals and charms are missing from the unique list: ask the game text.
    let name = unique_name
        .clone()
        .or_else(|| raw.name.clone())
        .or_else(|| data.text().and_then(|t| t.item_name(&raw.id)));

    let mut aspects: Vec<Aspect> = Vec::new();
    let mut affixes = Vec::new();
    for a in &raw.explicits {
        if data.affix(a.nid).is_none() {
            // Unique powers are listed among the explicits.
            if let Some(power) = data.unique_power(a.nid) {
                // A unique's power is named after the item itself.
                let power_name = match (unique, &unique_name) {
                    (Some(u), Some(n)) if u.name == power.name => n.clone(),
                    _ => power.name.clone(),
                };
                aspects.push(Aspect {
                    id: a.nid,
                    name: Some(power_name),
                    description: Some(power.description.clone()),
                });
                continue;
            }
        }
        affixes.push(resolve_affix(a, data));
    }
    // Uniques roll 4 affixes; planners sometimes keep extra ones the item
    // cannot have (`+4 to Ice Armor` on Raiment of the Infinite).
    let gear = !matches!(slot, Slot::Seal | Slot::Charm);
    if gear && matches!(rarity, Rarity::Unique | Rarity::Mythic) {
        affixes.truncate(UNIQUE_AFFIXES);
    }
    // Gems grant a different bonus in weapons, armor and jewelry.
    let socket_kind = match slot {
        Slot::MainHand | Slot::OffHand | Slot::TwoHand | Slot::Ranged => 0,
        Slot::Amulet | Slot::Ring1 | Slot::Ring2 => 2,
        _ => 1,
    };
    let socket_ids: Vec<String> = raw.sockets.iter().flatten().cloned().collect();
    aspects.extend(raw.aspects.iter().map(|a| {
        let info = data.aspect(a.nid);
        Aspect {
            id: a.nid,
            name: info.map(|i| i.name.clone()),
            description: info.map(|i| i.description.clone()),
        }
    }));

    BuildItem {
        slot,
        game_id: raw.id.clone(),
        name,
        rarity,
        affixes,
        tempered: raw
            .tempered
            .iter()
            .map(|a| resolve_affix(a, data))
            .collect(),
        aspects,
        sockets: socket_ids
            .iter()
            .map(|s| {
                data.rune(s)
                    .map(str::to_string)
                    .or_else(|| data.gem_effect(s, socket_kind))
                    .or_else(|| data.gem_name(s))
                    .unwrap_or_else(|| humanize_id(s))
            })
            .collect(),
        socket_ids,
    }
}

/// Affixes a unique item rolls, besides its power.
const UNIQUE_AFFIXES: usize = 4;

fn resolve_affix(a: &RawAffix, data: &GameData) -> Affix {
    let fallback;
    let info = match data.affix(a.nid) {
        Some(info) => Some(info),
        None => {
            fallback = data.affix_from_text(a.nid);
            fallback.as_ref()
        }
    };
    Affix {
        id: a.nid,
        description: info.map(|i| i.description.clone()),
        text: info.map(|i| fill_placeholders(&i.description, &a.values, i.percent)),
        values: a.values.clone(),
        greater: a.greater,
    }
}

/// Replaces each `#` in `template` with the next value.
fn fill_placeholders(template: &str, values: &[f64], percent: bool) -> String {
    let mut values = values.iter();
    let mut out = String::with_capacity(template.len() + 8);
    for c in template.chars() {
        if c == '#'
            && let Some(&v) = values.next()
        {
            out.push_str(&format_value(if percent { v * 100.0 } else { v }));
            continue;
        }
        out.push(c);
    }
    out
}

fn format_value(v: f64) -> String {
    let rounded = (v * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded:.1}")
    }
}

pub fn resolve_tree_nodes(
    nodes: &HashMap<String, u32>,
    tree: Option<&str>,
    data: &GameData,
) -> Vec<SkillNode> {
    let tree_nodes = tree.and_then(|t| data.skill_tree(t));
    let mut out: Vec<SkillNode> = nodes
        .iter()
        .filter_map(|(id, &rank)| {
            let node_id: u32 = id.parse().ok()?;
            let reward_id = tree_nodes
                .and_then(|t| t.get(&node_id))
                .and_then(|n| n.reward_id.clone());
            let reward = reward_id.as_deref().and_then(|r| data.skill_reward(r));
            let kind = reward
                .map(|r| SkillNodeKind::from_reward_type(r.kind))
                .unwrap_or(SkillNodeKind::Other);
            let text_name = reward.and_then(|r| {
                let text = data.text()?;
                match (kind, r.mod_hash) {
                    (SkillNodeKind::Upgrade, Some(hash)) => text.power_mod_name(&r.power, hash),
                    _ => text.power_name(&r.power),
                }
            });
            let name = text_name
                .or_else(|| reward_id.as_deref().map(humanize_id))
                .unwrap_or_else(|| format!("Node {node_id}"));
            Some(SkillNode {
                node_id,
                reward_id,
                power: reward.map(|r| r.power.clone()),
                kind,
                name,
                rank,
            })
        })
        .collect();
    out.sort_by_key(|n| n.node_id);
    out
}

/// A power (skill, enchantment, mercenary skill) with its English name.
pub fn named_power(power: &str, data: &GameData) -> Named {
    Named {
        id: power.to_string(),
        name: data
            .text()
            .and_then(|t| t.power_name(power))
            .unwrap_or_else(|| humanize_id(power)),
    }
}

/// Every d4data file the build's names come from, so they can be fetched in parallel.
fn text_files_for(raw: &PlannerData, class_tree: Option<&str>, data: &GameData) -> Vec<TextFile> {
    let mut files = Vec::new();
    let mut add_reward_files = |tree: Option<&str>, node_ids: &mut dyn Iterator<Item = &String>| {
        let Some(nodes) = tree.and_then(|t| data.skill_tree(t)) else {
            return;
        };
        for id in node_ids {
            let reward = id
                .parse()
                .ok()
                .and_then(|n: u32| nodes.get(&n))
                .and_then(|n| n.reward_id.as_deref())
                .and_then(|r| data.skill_reward(r));
            if let Some(r) = reward {
                files.push(TextFile::StringList(format!("Power_{}", r.power)));
                if r.mod_hash.is_some() {
                    files.push(TextFile::Power(r.power.clone()));
                }
            }
        }
    };
    for p in &raw.profiles {
        for step in p.skill_tree.iter().flat_map(|t| &t.steps) {
            add_reward_files(class_tree, &mut step.data.0.keys());
        }
        if let Some(m) = &p.mercenary {
            let tree = data.mercenary(&m.id).and_then(|i| i.tree.as_deref());
            add_reward_files(tree, &mut m.tree.0.keys());
        }
        for (points, tree) in p.war_plans.iter().zip(data.war_plan_trees()) {
            let ids: Vec<String> = points.iter().map(u32::to_string).collect();
            add_reward_files(Some(tree), &mut ids.iter());
        }
    }
    for item in raw.items.values() {
        if data.unique_item(&item.id).is_some() {
            files.push(TextFile::StringList(format!("Item_{}", item.id)));
        }
    }
    for p in &raw.profiles {
        let powers = p.skill_bar.iter().chain(&p.enchants).flatten();
        let support = p.mercenary.iter().flat_map(|m| m.support_skills.first());
        for power in powers.chain(support) {
            files.push(TextFile::StringList(format!("Power_{power}")));
        }
        for board in p
            .paragon
            .iter()
            .flat_map(|t| &t.steps)
            .flat_map(|s| &s.data.0)
        {
            let Some(layout) = data.paragon_layout(&board.id) else {
                continue;
            };
            for idx in board.nodes.0.keys().filter_map(|k| k.parse::<usize>().ok()) {
                if let Some(Some(node)) = layout.nodes.get(idx)
                    && is_notable(node)
                {
                    files.push(TextFile::StringList(format!("ParagonNode_{node}")));
                }
            }
        }
    }
    files.sort_by_key(|f| format!("{f:?}"));
    files.dedup();
    files
}

/// Text files with the names of every node of a skill (or mercenary) tree.
pub fn tree_text_files(tree: &str, data: &GameData) -> Vec<TextFile> {
    let mut files = Vec::new();
    for node in data.skill_tree(tree).into_iter().flat_map(|t| t.values()) {
        let Some(r) = node.reward_id.as_deref().and_then(|r| data.skill_reward(r)) else {
            continue;
        };
        files.push(TextFile::StringList(format!("Power_{}", r.power)));
        if r.mod_hash.is_some() {
            files.push(TextFile::Power(r.power.clone()));
        }
    }
    files.sort_by_key(|f| format!("{f:?}"));
    files.dedup();
    files
}

/// Text files with the names of a board's notable nodes among `nodes`.
pub fn board_text_files(board_id: &str, nodes: &[u32], data: &GameData) -> Vec<TextFile> {
    let Some(layout) = data.paragon_layout(board_id) else {
        return Vec::new();
    };
    nodes
        .iter()
        .filter_map(|&i| layout.nodes.get(i as usize).cloned().flatten())
        .filter(|n| is_notable(n))
        .map(|n| TextFile::StringList(format!("ParagonNode_{n}")))
        .collect()
}

pub fn is_notable(paragon_node: &str) -> bool {
    ["Rare", "Legendary", "Socket"]
        .iter()
        .any(|k| paragon_node.contains(k))
}

fn resolve_board(b: &RawBoard, data: &GameData) -> ParagonBoard {
    let nodes: Vec<u32> = b.nodes.0.keys().filter_map(|k| k.parse().ok()).collect();
    let mut board = paragon_board(
        &b.id,
        (b.rotation % 4) * 90,
        b.glyph.as_deref(),
        b.glyph_level.unwrap_or_default(),
        nodes,
        data,
    );
    // Boards above the start board have a negative y, as on screen.
    board.position = b.position.as_ref().map(|p| (p.x, p.y));
    board
}

/// Board with resolved names. `nodes` are layout indices (`y * width + x`),
/// `rotation` is in degrees (clockwise).
pub fn paragon_board(
    board_id: &str,
    rotation: u32,
    glyph: Option<&str>,
    glyph_level: u32,
    mut nodes: Vec<u32>,
    data: &GameData,
) -> ParagonBoard {
    nodes.sort_unstable();
    nodes.dedup();
    let layout = data.paragon_layout(board_id);
    let notable_nodes = layout
        .map(|l| {
            nodes
                .iter()
                .filter_map(|&i| l.nodes.get(i as usize).cloned().flatten())
                .filter(|n| is_notable(n))
                .map(|id| Named {
                    name: data
                        .text()
                        .and_then(|t| t.paragon_node_name(&id))
                        .unwrap_or_else(|| humanize_id(&id)),
                    id,
                })
                .collect()
        })
        .unwrap_or_default();
    ParagonBoard {
        board_id: board_id.to_string(),
        name: data
            .paragon_board_name(board_id)
            .map(str::to_string)
            .unwrap_or_else(|| humanize_id(board_id)),
        rotation,
        glyph: glyph.map(|g| Glyph {
            id: g.to_string(),
            name: data
                .glyph_name(g)
                .map(str::to_string)
                .unwrap_or_else(|| humanize_id(g)),
            level: glyph_level,
        }),
        nodes,
        width: layout.map(|l| l.width),
        position: None,
        notable_nodes,
    }
}

/// Display names of the Vessel of Hatred mercenaries.
pub fn mercenary_name(id: &str) -> String {
    match id {
        "MercenaryClass_ShieldBearer" => "Raheir".into(),
        "MercenaryClass_BerserkerCrone" => "Varyndi".into(),
        "MercenaryClass_CursedChild" => "Aldkin".into(),
        "MercenaryClass_BountyHunter" => "Subo".into(),
        other => humanize_id(other.trim_start_matches("MercenaryClass_")),
    }
}

fn resolve_mercenary(m: &RawMercenary, data: &GameData) -> MercenarySetup {
    let tree = data.mercenary(&m.id).and_then(|i| i.tree.clone());
    let chosen: HashMap<String, u32> = m
        .tree
        .0
        .iter()
        .filter(|&(_, &rank)| rank > 0)
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    // `supportSkills` is `[skill, trigger]`.
    MercenarySetup {
        main: Mercenary {
            id: m.id.clone(),
            name: mercenary_name(&m.id),
        },
        main_skills: resolve_tree_nodes(&chosen, tree.as_deref(), data),
        reinforcement: m.support.as_ref().map(|id| Mercenary {
            id: id.clone(),
            name: mercenary_name(id),
        }),
        reinforcement_skill: m.support_skills.first().map(|s| named_power(s, data)),
    }
}

// ---- war plans --------------------------------------------------------------

/// Each War Plan tree: its id, English name, and the other names guides give
/// it (d4builds tab labels, Mobalytics slugs), compared as slugs.
const WAR_PLAN_NAMES: &[(&str, &str, &[&str])] = &[
    ("Warplans_General", "War Plan Tactics", &["tactics"]),
    ("Warplans_Whispers", "Tree of Whispers", &["whispers"]),
    ("Warplans_NightmareDungeons", "Nightmare Dungeons", &[]),
    ("Warplans_Helltide", "Helltide", &["helltides"]),
    ("Warplans_Undercity", "The Undercity", &["undercity"]),
    ("Warplans_BossLair", "Lair Bosses", &["boss-lairs"]),
    ("Warplans_InfernalHordes", "Infernal Hordes", &[]),
    ("Warplans_Pit", "The Pit", &["pit", "pits"]),
    // The season's tree; its name changes every season.
    ("Warplans_Seasonal_General", "Tyrael's Boons", &[]),
];

/// English name of a War Plan tree.
pub fn war_plan_name(tree: &str) -> String {
    WAR_PLAN_NAMES
        .iter()
        .find(|(id, ..)| *id == tree)
        .map(|(_, name, _)| name.to_string())
        .unwrap_or_else(|| humanize_id(tree.trim_start_matches("Warplans_")))
}

/// The War Plan tree a guide's name for it (`Pits`, `the-undercity`) refers to.
pub fn war_plan_by_name(name: &str) -> Option<&'static str> {
    let slug = d4c_data::slugify(name);
    WAR_PLAN_NAMES
        .iter()
        .find(|(_, n, aliases)| d4c_data::slugify(n) == slug || aliases.contains(&slug.as_str()))
        .map(|(id, ..)| *id)
}

/// Text files with the names of every War Plan node.
pub fn war_plan_text_files(data: &GameData) -> Vec<TextFile> {
    let mut files: Vec<TextFile> = data
        .war_plan_trees()
        .iter()
        .flat_map(|t| tree_text_files(t, data))
        .collect();
    files.sort_by_key(|f| format!("{f:?}"));
    files.dedup();
    files
}

/// A War Plan tree from points in spending order: `(node id, points)` pairs,
/// where a node may come up more than once.
pub fn war_plan(tree: &str, points: &[(u32, u32)], data: &GameData) -> WarPlan {
    let mut order: Vec<u32> = Vec::new();
    let mut ranks: HashMap<String, u32> = HashMap::new();
    for &(id, rank) in points {
        if !order.contains(&id) {
            order.push(id);
        }
        *ranks.entry(id.to_string()).or_default() += rank;
    }
    let mut nodes = resolve_tree_nodes(&ranks, Some(tree), data);
    nodes.sort_by_key(|n| order.iter().position(|&id| id == n.node_id));
    WarPlan {
        tree: tree.to_string(),
        name: war_plan_name(tree),
        nodes,
    }
}

/// Puts War Plan trees in the game's tab order (guides list them in their own).
pub fn sort_war_plans(plans: &mut [WarPlan], data: &GameData) {
    plans.sort_by_key(|w| data.war_plan_trees().iter().position(|t| *t == w.tree));
}

/// Every node of every War Plan tree with its English name, to find the
/// nodes guides name (d4builds by name, Mobalytics by slug).
pub struct WarPlanIndex {
    trees: Vec<(String, Vec<SkillNode>)>,
}

impl WarPlanIndex {
    /// Fetch [`war_plan_text_files`] first, or the nodes have no names.
    pub fn new(data: &GameData) -> Self {
        let trees = data
            .war_plan_trees()
            .iter()
            .map(|tree| {
                let all: HashMap<String, u32> = data
                    .skill_tree(tree)
                    .into_iter()
                    .flatten()
                    .filter(|(_, n)| n.reward_id.is_some())
                    .map(|(id, _)| (id.to_string(), 0))
                    .collect();
                (tree.clone(), resolve_tree_nodes(&all, Some(tree), data))
            })
            .collect();
        Self { trees }
    }

    /// Resolves a tree a guide shows as its name (or slug) and its nodes'
    /// names (or slugs) with their points, in spending order. The tree is
    /// found by name, else by the nodes it holds (the seasonal tree changes
    /// name every season). `layout` lists every node the guide draws, when
    /// known. `None` when no node is recognized.
    pub fn resolve(
        &self,
        tree_name: &str,
        points: &[(&str, u32)],
        layout: &[&str],
        data: &GameData,
    ) -> Option<WarPlan> {
        let slugs: Vec<(String, u32)> = points
            .iter()
            .map(|&(name, rank)| (d4c_data::slugify(name), rank))
            .collect();
        let hits = |nodes: &[SkillNode]| {
            slugs
                .iter()
                .filter(|(s, _)| nodes.iter().any(|n| d4c_data::slugify(&n.name) == *s))
                .count()
        };
        let by_name = war_plan_by_name(tree_name)
            .and_then(|id| self.trees.iter().find(|(t, _)| t == id))
            .filter(|(_, nodes)| hits(nodes) > 0);
        let (tree, nodes) = by_name.or_else(|| {
            self.trees
                .iter()
                .map(|t| (t, hits(&t.1)))
                .filter(|&(_, h)| h > 0)
                .max_by_key(|&(_, h)| h)
                .map(|(t, _)| t)
        })?;

        // A guide may name a node differently from the game (d4builds calls
        // the Undercity's Thief's Gambit "Pathfinder"). When it draws the
        // whole tree and a single node on each side has no match, they are
        // the same node.
        let drawn: Vec<String> = layout.iter().map(|n| d4c_data::slugify(n)).collect();
        let unknown: Vec<&String> = drawn
            .iter()
            .filter(|s| !nodes.iter().any(|n| d4c_data::slugify(&n.name) == **s))
            .collect();
        let undrawn: Vec<&SkillNode> = nodes
            .iter()
            .filter(|n| !drawn.contains(&d4c_data::slugify(&n.name)))
            .collect();
        let renamed = match (unknown.as_slice(), undrawn.as_slice()) {
            ([guide], [game]) => Some((guide.as_str(), *game)),
            _ => None,
        };

        let mut resolved = Vec::new();
        for (slug, rank) in &slugs {
            // Nodes that share a name take the guide's points in turn.
            let mut same: Vec<&SkillNode> = nodes
                .iter()
                .filter(|n| d4c_data::slugify(&n.name) == *slug)
                .collect();
            if same.is_empty()
                && let Some((guide, game)) = renamed
                && guide == slug
            {
                same.push(game);
            }
            let node = same
                .iter()
                .find(|n| !resolved.iter().any(|&(id, _)| id == n.node_id))
                .or(same.first());
            if let Some(n) = node {
                resolved.push((n.node_id, (*rank).max(1)));
            }
        }
        Some(war_plan(tree, &resolved, data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_war_plans_by_guide_names() {
        assert_eq!(war_plan_by_name("Pits"), Some("Warplans_Pit"));
        assert_eq!(war_plan_by_name("the-pit"), Some("Warplans_Pit"));
        assert_eq!(war_plan_by_name("Boss Lairs"), Some("Warplans_BossLair"));
        assert_eq!(
            war_plan_by_name("tree-of-whispers"),
            Some("Warplans_Whispers")
        );
        assert_eq!(war_plan_by_name("Whispers"), Some("Warplans_Whispers"));
        assert_eq!(
            war_plan_by_name("War Plan Tactics"),
            Some("Warplans_General")
        );
        assert_eq!(
            war_plan_by_name("Tyrael's Boons"),
            Some("Warplans_Seasonal_General")
        );
        assert_eq!(war_plan_by_name("Something Else"), None);
    }

    #[test]
    fn reads_war_plan_points() {
        let raw: RawProfile =
            serde_json::from_str(r#"{"name":"Endgame","warPlans":[[562,562,749],[],[728]]}"#)
                .unwrap();
        assert_eq!(raw.war_plans, vec![vec![562, 562, 749], vec![], vec![728]]);
    }

    #[test]
    fn parses_planner_urls() {
        assert_eq!(
            parse_planner_url("https://maxroll.gg/d4/planner/uyz7y00t#4"),
            Some(PlannerRef {
                id: "uyz7y00t".into(),
                profile: Some(4)
            })
        );
        assert_eq!(
            parse_planner_url(
                "see maxroll.gg/d4/planner/builds and maxroll.gg/d4/planner/ab12cd34"
            ),
            Some(PlannerRef {
                id: "ab12cd34".into(),
                profile: None
            })
        );
    }

    #[test]
    fn reads_both_planner_formats() {
        for (tree, paragon) in [
            (r#"{"605":1,"610":2}"#, r#"[{"id":"B","nodes":{"10":1}}]"#),
            (
                "[610,605,610]",
                r#"{"boards":[{"id":"B","nodes":{"10":1}}],"order":[{"board":"B","index":10}]}"#,
            ),
        ] {
            let ranks: RawRanks = serde_json::from_str(tree).unwrap();
            assert_eq!(
                ranks.0,
                HashMap::from([("605".into(), 1), ("610".into(), 2)])
            );
            let boards: RawBoards = serde_json::from_str(paragon).unwrap();
            assert_eq!(boards.0.len(), 1);
            assert_eq!(boards.0[0].id, "B");
            assert_eq!(boards.0[0].nodes.0["10"], 1);
        }
    }

    #[test]
    fn fills_placeholders() {
        assert_eq!(
            fill_placeholders("x#% Cold Damage Multiplier", &[0.13], true),
            "x13% Cold Damage Multiplier"
        );
        assert_eq!(
            fill_placeholders("+# Maximum Life", &[2175.0], false),
            "+2175 Maximum Life"
        );
        assert_eq!(fill_placeholders("+# Armor", &[], false), "+# Armor");
    }
}
