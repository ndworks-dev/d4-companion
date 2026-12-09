//! Imports builds from mobalytics.gg. The page embeds the whole build (every
//! variant) as JSON in `window.__PRELOADED_STATE__`, naming everything by slug
//! (`maximum-life`, `spiritborn-prodigys-tempo`); `mobalytics.js` reads it from
//! the page rendered in a local Edge or Chrome window, and this module maps the
//! slugs onto game data ids.
//!
//! The site sits behind a Cloudflare check that turns headless browsers away,
//! so the page opens in a normal browser window, as a visitor would see it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use d4c_core::i18n::t;
use d4c_core::*;
use d4c_data::text::TextFile;
use d4c_data::{GameData, slugify};
use d4c_maxroll::{
    CLASS_TREES, WarPlanIndex, board_text_files, mercenary_name, named_power, paragon_board,
    resolve_tree_nodes, sort_war_plans, tree_text_files, war_plan_text_files,
};
use serde::Deserialize;

use crate::Cancel;

const EXTRACT_JS: &str = include_str!("mobalytics.js");
/// How long to wait for the build data, including any Cloudflare check the
/// person may have to click in the window.
const LOAD_TIMEOUT: Duration = Duration::from_secs(120);

pub fn is_mobalytics_url(input: &str) -> bool {
    input.contains("mobalytics.gg/diablo-4/") && input.contains("/builds/")
}

// ---- what mobalytics.js returns ---------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct RawDoc {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub class: Option<String>,
    pub preview: Option<String>,
    pub variants: Vec<RawVariant>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawVariant {
    pub id: String,
    pub title: Option<String>,
    pub slots: Vec<RawSlot>,
    pub tree: Vec<RawTreePoint>,
    pub bar: Vec<RawBarSkill>,
    pub paragon: RawParagon,
    pub mercenary: RawMercenary,
    #[serde(default)]
    pub war_plans: Vec<RawWarPlan>,
}

/// One War Plan tree: its slug (`the-pit`) and a node slug per point.
#[derive(Debug, Clone, Deserialize)]
pub struct RawWarPlan {
    pub tree: String,
    pub nodes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawSlot {
    /// `helm`, `ring-1`, `season-12-seal`, `season-12-charm-3`...
    pub slot: String,
    pub title: String,
    /// `uniqueItems`, `aspects`, `seals`, `charms`, `triadPowers`...
    pub kind: String,
    pub rarity: Option<String>,
    pub mythic: bool,
    pub stats: Vec<RawStat>,
    pub implicit: Vec<RawStat>,
    pub tempered: Vec<RawStat>,
    pub seal: Vec<RawStat>,
    pub charm: Vec<RawStat>,
    pub sockets: Vec<RawSocket>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawStat {
    pub id: String,
    pub greater: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawSocket {
    pub slug: String,
}

/// One point spent in the skill tree.
#[derive(Debug, Clone, Deserialize)]
pub struct RawTreePoint {
    pub slug: String,
    /// `basic`, `enhancement` or `talent`.
    pub kind: String,
    /// `ACTIVATE` adds a point, `DEACTIVATE` takes one back.
    pub action: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawBarSkill {
    pub slug: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawParagon {
    pub boards: Vec<RawBoard>,
    /// `<board slug>-x<column>-y<row>`, 1-based, on the unrotated board.
    pub nodes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawBoard {
    pub board: String,
    pub glyph: Option<String>,
    pub glyph_level: u32,
    /// Degrees, clockwise.
    pub rotation: i32,
    /// Board row on the canvas (negative is up).
    pub x: i32,
    /// Board column on the canvas (negative is left).
    pub y: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawMercenary {
    pub main: Option<String>,
    pub reinforcement: Option<String>,
    pub skill: Option<String>,
    pub tree: Vec<String>,
}

// ---- fetching ---------------------------------------------------------------

/// Opens the page in a browser window and reads the build it embeds.
pub fn fetch(url: &str, cancel: &Cancel) -> Result<RawDoc> {
    let (browser, tab) = crate::browser::launch(url, false, "Mobalytics", cancel)?;
    let started = Instant::now();
    loop {
        cancel.check()?;
        // Ads on the page can open tabs of their own: close them.
        crate::browser::close_other_tabs(&browser, &tab);
        // The page may still be loading, or showing Cloudflare's check.
        let value = tab
            .evaluate(EXTRACT_JS, false)
            .ok()
            .and_then(|r| r.value)
            .and_then(|v| v.as_str().map(str::to_string));
        if let Some(json) = value.filter(|j| j != "null") {
            return serde_json::from_str(&json).context(t(
                "reading the Mobalytics build",
                "lendo a build do Mobalytics",
            ));
        }
        if started.elapsed() > LOAD_TIMEOUT {
            bail!(t(
                "the Mobalytics page did not load the build (if a Cloudflare check showed up \
                 in the browser window, click it and import again)",
                "a página do Mobalytics não carregou a build (se apareceu uma verificação \
                 do Cloudflare na janela do navegador, clique nela e importe de novo)",
            ));
        }
        std::thread::sleep(Duration::from_millis(700));
    }
}

/// Imports a Mobalytics build link. Returns the build and the variant the
/// guide shows first.
pub fn import(url: &str, data: &GameData, cancel: &Cancel) -> Result<(Build, usize)> {
    let doc = fetch(url.trim(), cancel)?;
    if doc.variants.is_empty() {
        bail!(t(
            "no variant found in the build",
            "nenhuma variante encontrada na build"
        ));
    }
    let default = doc
        .preview
        .as_ref()
        .and_then(|p| doc.variants.iter().position(|v| &v.id == p))
        .unwrap_or(0);
    Ok((resolve(url.trim(), &doc, data), default))
}

pub fn resolve(url: &str, doc: &RawDoc, data: &GameData) -> Build {
    let class = doc
        .class
        .as_deref()
        .and_then(|c| CLASS_TREES.iter().find(|t| t.eq_ignore_ascii_case(c)))
        .map(|t| t.to_string())
        .unwrap_or_else(|| doc.class.clone().unwrap_or_else(|| "Unknown".into()));

    let boards: Vec<Vec<BoardRef>> = doc
        .variants
        .iter()
        .map(|v| board_refs(&v.paragon, &class, data))
        .collect();
    if let Some(text) = data.text() {
        text.prefetch(&text_files(&boards, &class, data));
    }
    // Every node of the class tree with its name, to look the slugs up in.
    let tree = TreeIndex::new(&class, data);
    let war_plans = WarPlanIndex::new(data);

    let profiles = doc
        .variants
        .iter()
        .zip(&boards)
        .enumerate()
        .map(|(i, (v, b))| Profile {
            name: v
                .title
                .clone()
                .unwrap_or_else(|| format!("Variant {}", i + 1)),
            level: 0,
            items: resolve_items(&v.slots, &class, data),
            skill_bar: v
                .bar
                .iter()
                .map(|s| Named {
                    id: s.slug.clone(),
                    name: s.name.clone(),
                })
                .collect(),
            enchantments: Vec::new(),
            skill_steps: vec![SkillStep {
                name: "Final".into(),
                nodes: tree.resolve(&v.tree),
            }],
            paragon_steps: vec![ParagonStep {
                name: "Final".into(),
                boards: b
                    .iter()
                    .map(|r| {
                        let mut board = paragon_board(
                            &r.id,
                            r.rotation,
                            r.glyph.as_deref(),
                            r.glyph_level,
                            r.nodes.clone(),
                            data,
                        );
                        board.position = Some(r.position);
                        board
                    })
                    .collect(),
            }],
            mercenary: resolve_mercenary(&v.mercenary, data),
            war_plans: {
                let mut plans: Vec<WarPlan> = v
                    .war_plans
                    .iter()
                    .filter_map(|w| {
                        let points: Vec<(&str, u32)> =
                            w.nodes.iter().map(|n| (n.as_str(), 1)).collect();
                        war_plans.resolve(&w.tree, &points, &[], data)
                    })
                    .collect();
                sort_war_plans(&mut plans, data);
                plans
            },
        })
        .collect();

    Build {
        source: BuildSource {
            provider: "mobalytics".into(),
            id: if doc.slug.is_empty() {
                doc.id.clone()
            } else {
                doc.slug.clone()
            },
            url: url.to_string(),
        },
        name: if doc.name.is_empty() {
            "Mobalytics".into()
        } else {
            doc.name.clone()
        },
        class,
        profiles,
    }
}

fn text_files(boards: &[Vec<BoardRef>], class: &str, data: &GameData) -> Vec<TextFile> {
    let mut files = tree_text_files(class, data);
    for id in crate::MERCENARIES.iter().map(|(_, id)| *id) {
        if let Some(info) = data.mercenary(id) {
            if let Some(tree) = &info.tree {
                files.extend(tree_text_files(tree, data));
            }
            files.extend(
                info.skills
                    .iter()
                    .map(|s| TextFile::StringList(format!("Power_{s}"))),
            );
        }
    }
    for b in boards.iter().flatten() {
        files.extend(board_text_files(&b.id, &b.nodes, data));
    }
    files.extend(war_plan_text_files(data));
    // Names of seals and set charms, to find their artwork.
    files.extend(
        talisman_ids(class, data)
            .into_iter()
            .map(|id| TextFile::StringList(format!("Item_{id}"))),
    );
    files.sort_by_key(|f| format!("{f:?}"));
    files.dedup();
    files
}

// ---- items ------------------------------------------------------------------

fn slot_of(raw: &RawSlot) -> Option<Slot> {
    if raw.slot.contains("seal") {
        return Some(Slot::Seal);
    }
    if raw.slot.contains("charm") {
        return Some(Slot::Charm);
    }
    crate::slot_from_label(&raw.slot)
}

/// Stat slug to an affix whose description reads as the game writes it.
fn affix(stat: &RawStat, data: &GameData) -> Affix {
    // The game writes skill ranks as `+# to Core Skills`.
    let description = data
        .affix_by_slug(&stat.id)
        .map(str::to_string)
        .unwrap_or_else(|| words(stat.id.strip_prefix("ranks-").unwrap_or(&stat.id)));
    // Guides give no target values: show the stat's name, as the site does.
    Affix {
        id: 0,
        text: Some(stat_name(&description)),
        description: Some(description),
        values: Vec::new(),
        greater: stat.greater,
    }
}

/// An affix description without its value placeholder: `+#% Movement Speed`
/// -> `Movement Speed`, `x#% Vulnerable Damage Multiplier` -> `Vulnerable
/// Damage Multiplier`. A placeholder inside the sentence stays.
fn stat_name(description: &str) -> String {
    let mut words: Vec<&str> = description.split_whitespace().collect();
    if words.first().is_some_and(|w| w.contains('#')) {
        words.remove(0);
    }
    let name = words.join(" ");
    // `+# to Core Skills` gives skill ranks.
    let name = match name.get(..3) {
        Some(to) if to.eq_ignore_ascii_case("to ") => format!("Ranks to {}", &name[3..]),
        _ => name,
    };
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => description.to_string(),
    }
}

/// `maximum-life` -> `Maximum Life`.
fn words(slug: &str) -> String {
    slug.split('-')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Short class name in item ids: `Talisman_Charm_Set_Spirit_01_02`.
fn class_short(class: &str) -> &str {
    match class {
        "Barbarian" => "Barb",
        "Sorcerer" => "Sorc",
        "Necromancer" => "Necro",
        "Spiritborn" => "Spirit",
        other => other,
    }
}

/// Seals and set charms of the class, whose names only the game text has.
fn talisman_ids<'a>(class: &str, data: &'a GameData) -> Vec<&'a str> {
    let set = format!("Talisman_Charm_Set_{}_", class_short(class));
    let mut ids: Vec<&str> = data
        .item_ids()
        .filter(|id| id.starts_with(&set) || id.starts_with("Talisman_Seal_"))
        .collect();
    ids.sort_unstable();
    ids
}

/// Item id for a talisman's artwork: a unique charm is its unique item's id
/// with a prefix (`Talisman_Charm_Unique_Ring_Unique_Generic_103`), a seasonal
/// one is named in its id (`S15_Charm_Unique_HellfireTorch`), and seals and set
/// charms are found by their name in the game text.
fn talisman_id(title: &str, slot: Slot, rarity: Rarity, class: &str, data: &GameData) -> String {
    if slot == Slot::Charm
        && let Some((id, _)) = data.unique_by_name(title)
    {
        let charm = format!("Talisman_Charm_Unique_{id}");
        if data.item_image(&charm).is_some() {
            return charm;
        }
    }
    let compact: String = slugify(title).replace('-', "");
    let mut named: Vec<&str> = data
        .item_ids()
        .filter(|id| id.contains("_Charm_Unique_"))
        .filter(|id| {
            id.rsplit('_')
                .next()
                .is_some_and(|last| last.eq_ignore_ascii_case(&compact))
        })
        .collect();
    named.sort_unstable();
    if let Some(id) = named.first() {
        return id.to_string();
    }
    if let Some(text) = data.text()
        && let Some(id) = talisman_ids(class, data).into_iter().find(|id| {
            text.item_name(id)
                .is_some_and(|n| n.eq_ignore_ascii_case(title))
        })
    {
        return id.to_string();
    }
    match (slot, rarity) {
        (Slot::Seal, Rarity::Mythic) => "Talisman_Seal_MythicUnique",
        (Slot::Seal, _) => "Talisman_Seal_Legendary",
        _ => "Talisman_Charm_Rare",
    }
    .to_string()
}

/// A legendary base item of the slot, for the artwork of an item the guide
/// only names by its aspect. Armor and jewelry only: the guide does not say
/// which weapon type it means, and the scanner compares weapons by type.
fn legendary_base(slot: Slot, data: &GameData) -> Option<String> {
    let prefix = match slot {
        Slot::Helm => "Helm",
        Slot::Chest => "Chest",
        Slot::Gloves => "Gloves",
        Slot::Pants => "Pants",
        Slot::Boots => "Boots",
        Slot::Amulet => "Amulet",
        Slot::Ring1 | Slot::Ring2 => "Ring",
        _ => return None,
    };
    let start = format!("{prefix}_Legendary_");
    let mut ids: Vec<&str> = data
        .item_ids()
        .filter(|id| id.starts_with(&start))
        .collect();
    ids.sort_unstable();
    ids.first().map(|id| id.to_string())
}

/// The affixes a talisman always rolls (Hellfire Torch's All Stats, Resistance
/// to All Elements, All Skills), which guides leave out.
fn fixed_affixes(item_id: &str, data: &GameData) -> Vec<Affix> {
    data.talisman_affixes(item_id)
        .into_iter()
        .map(|a| a.description.clone())
        .filter(|d| !d.trim().is_empty())
        .map(|description| Affix {
            id: 0,
            text: Some(stat_name(&description)),
            description: Some(description),
            values: Vec::new(),
            greater: false,
        })
        .collect()
}

fn resolve_items(slots: &[RawSlot], class: &str, data: &GameData) -> Vec<BuildItem> {
    let mut items: Vec<BuildItem> = slots
        .iter()
        .filter(|s| !s.title.is_empty())
        .filter_map(|raw| {
            let slot = slot_of(raw)?;
            let rarity = if raw.mythic || raw.rarity.as_deref() == Some("Mythic") {
                Rarity::Mythic
            } else if raw.rarity.as_deref() == Some("Set") {
                Rarity::Set
            } else if raw.kind == "uniqueItems" || raw.rarity.as_deref() == Some("Unique") {
                Rarity::Unique
            } else {
                Rarity::Legendary
            };
            let mut item = BuildItem {
                slot,
                game_id: String::new(),
                name: None,
                rarity,
                affixes: raw
                    .stats
                    .iter()
                    .chain(&raw.seal)
                    .chain(&raw.charm)
                    .filter(|s| !s.id.is_empty())
                    .map(|s| affix(s, data))
                    .collect(),
                tempered: raw
                    .tempered
                    .iter()
                    .filter(|s| !s.id.is_empty())
                    .map(|s| affix(s, data))
                    .collect(),
                aspects: Vec::new(),
                sockets: raw.sockets.iter().map(|s| words(&s.slug)).collect(),
                socket_ids: Vec::new(),
            };
            if matches!(slot, Slot::Seal | Slot::Charm) {
                // Charms share names with uniques (Stone of Jordan): never take the ring's id.
                item.game_id = talisman_id(&raw.title, slot, rarity, class, data);
                item.name = Some(raw.title.clone());
                if item.affixes.is_empty() {
                    item.affixes = fixed_affixes(&item.game_id, data);
                }
            } else if raw.kind == "aspects" {
                item.aspects.push(crate::aspect(&raw.title, data));
                item.game_id = legendary_base(slot, data).unwrap_or_default();
            } else {
                if let Some((id, _)) = data.unique_by_name(&raw.title) {
                    item.game_id = id.to_string();
                }
                item.name = Some(raw.title.clone());
            }
            Some(item)
        })
        .collect();
    items.sort_by_key(|i| i.slot);
    items
}

// ---- skill tree -------------------------------------------------------------

/// The class tree's nodes by the slugs Mobalytics gives them: a skill or
/// passive by its name (`stinger`), an upgrade or a skill's own passive by
/// the skill's name and its own (`stinger-nimbostratal-strike`).
struct TreeIndex {
    by_slug: HashMap<String, Vec<SkillNode>>,
}

impl TreeIndex {
    fn new(class: &str, data: &GameData) -> Self {
        let mut by_slug: HashMap<String, Vec<SkillNode>> = HashMap::new();
        let Some(tree) = data.skill_tree(class) else {
            return Self { by_slug };
        };
        let all: HashMap<String, u32> = tree.keys().map(|id| (id.to_string(), 0)).collect();
        for node in resolve_tree_nodes(&all, Some(class), data) {
            let own = slugify(&node.name);
            let skill = node
                .power
                .as_deref()
                .map(|p| slugify(&named_power(p, data).name))
                .unwrap_or_default();
            let mut keys = vec![own.clone()];
            if !skill.is_empty() && skill != own {
                keys.push(format!("{skill}-{own}"));
            }
            for key in keys {
                by_slug.entry(key).or_default().push(node.clone());
            }
        }
        Self { by_slug }
    }

    fn resolve(&self, points: &[RawTreePoint]) -> Vec<SkillNode> {
        // Points per slug, in the order they were first spent.
        let mut ranks: Vec<(&RawTreePoint, i32)> = Vec::new();
        for p in points {
            let delta = if p.action.eq_ignore_ascii_case("DEACTIVATE") {
                -1
            } else {
                1
            };
            match ranks.iter_mut().find(|(r, _)| r.slug == p.slug) {
                Some((_, n)) => *n += delta,
                None => ranks.push((p, delta)),
            }
        }
        let mut used = std::collections::HashSet::new();
        let mut out = Vec::new();
        for (point, rank) in ranks.into_iter().filter(|(_, n)| *n > 0) {
            let wanted = match point.kind.as_str() {
                "enhancement" => SkillNodeKind::Upgrade,
                "talent" => SkillNodeKind::Passive,
                _ => SkillNodeKind::Skill,
            };
            let Some(candidates) = self.by_slug.get(&point.slug) else {
                continue;
            };
            let best = candidates
                .iter()
                .filter(|n| !used.contains(&n.node_id))
                .max_by_key(|n| (n.kind == wanted, std::cmp::Reverse(n.node_id)));
            if let Some(n) = best {
                used.insert(n.node_id);
                let mut n = n.clone();
                n.rank = rank as u32;
                out.push(n);
            }
        }
        out.sort_by_key(|n| n.node_id);
        out
    }
}

// ---- paragon ----------------------------------------------------------------

struct BoardRef {
    id: String,
    rotation: u32,
    glyph: Option<String>,
    glyph_level: u32,
    nodes: Vec<u32>,
    position: (i32, i32),
}

fn board_refs(p: &RawParagon, class: &str, data: &GameData) -> Vec<BoardRef> {
    let class_slug = slugify(class);
    let prefix = crate::paragon_prefix(class);
    p.boards
        .iter()
        .filter_map(|b| {
            let name = b
                .board
                .strip_prefix(&format!("{class_slug}-"))
                .unwrap_or(&b.board);
            let id = if name == "starter-board" {
                crate::start_board_for(class, data)?
            } else {
                data.paragon_board_by_slug(&prefix, name)?.to_string()
            };
            let width = data.paragon_layout(&id).map_or(21, |l| l.width);
            let node_prefix = format!("{}-x", b.board);
            let nodes = p
                .nodes
                .iter()
                .filter_map(|n| n.strip_prefix(&node_prefix))
                .filter_map(|xy| {
                    let (x, y) = xy.split_once("-y")?;
                    let (x, y): (u32, u32) = (x.parse().ok()?, y.parse().ok()?);
                    (x > 0 && y > 0).then(|| (y - 1) * width + (x - 1))
                })
                .collect();
            let glyph = b.glyph.as_deref().and_then(|g| {
                let g = g.strip_prefix(&format!("{class_slug}-")).unwrap_or(g);
                data.glyph_by_slug(g).map(str::to_string)
            });
            Some(BoardRef {
                rotation: b.rotation.rem_euclid(360) as u32,
                glyph,
                glyph_level: b.glyph_level,
                nodes,
                // Mobalytics gives the row in `x` and the column in `y`.
                position: (b.y, b.x),
                id,
            })
        })
        .collect()
}

// ---- mercenaries ------------------------------------------------------------

fn resolve_mercenary(m: &RawMercenary, data: &GameData) -> Option<MercenarySetup> {
    let main = m.main.as_deref().and_then(crate::mercenary_id)?;
    let reinforcement = m.reinforcement.as_deref().and_then(crate::mercenary_id);

    let main_skills = data
        .mercenary(main)
        .and_then(|i| i.tree.as_deref())
        .map(|tree| {
            let all: HashMap<String, u32> = data
                .skill_tree(tree)
                .map(|t| t.keys().map(|k| (k.to_string(), 1)).collect())
                .unwrap_or_default();
            resolve_tree_nodes(&all, Some(tree), data)
                .into_iter()
                .filter(|n| m.tree.iter().any(|s| *s == slugify(&n.name)))
                .collect()
        })
        .unwrap_or_default();

    let reinforcement_skill = m.skill.as_ref().map(|slug| {
        reinforcement
            .and_then(|id| data.mercenary(id))
            .into_iter()
            .flat_map(|i| &i.skills)
            .map(|p| named_power(p, data))
            .find(|n| slugify(&n.name) == *slug)
            .unwrap_or_else(|| Named {
                id: slug.clone(),
                name: words(slug),
            })
    });

    Some(MercenarySetup {
        main: Mercenary {
            id: main.into(),
            name: mercenary_name(main),
        },
        main_skills,
        reinforcement: reinforcement.map(|id| Mercenary {
            id: id.into(),
            name: mercenary_name(id),
        }),
        reinforcement_skill,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_links() {
        assert!(is_mobalytics_url(
            "https://mobalytics.gg/diablo-4/builds/spiritborn-storm-stinger-endgame"
        ));
        assert!(is_mobalytics_url(
            "https://mobalytics.gg/diablo-4/profile/someone/builds/some-build"
        ));
        assert!(!is_mobalytics_url(
            "https://mobalytics.gg/diablo-4/tier-list"
        ));
        assert_eq!(words("ranks-to-core-skills"), "Ranks To Core Skills");
        assert_eq!(stat_name("+#% Movement Speed"), "Movement Speed");
        assert_eq!(
            stat_name("x#% Vulnerable Damage Multiplier"),
            "Vulnerable Damage Multiplier"
        );
        assert_eq!(stat_name("+# to Core Skills"), "Ranks to Core Skills");
        assert_eq!(
            stat_name("To Spirit Forest Skills"),
            "Ranks to Spirit Forest Skills"
        );
    }
}
