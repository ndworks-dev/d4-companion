//! Imports builds from d4builds.gg by rendering the page in a local
//! Chromium browser (Edge or Chrome) and reading the rendered DOM, then maps
//! the names it shows onto game data ids (skill tree nodes, paragon boards...).

pub mod browser;
pub mod mobalytics;
pub mod raw;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Result, bail};
use d4c_core::*;
use d4c_data::GameData;
use d4c_data::text::TextFile;
use d4c_maxroll::{
    CLASS_TREES, WarPlanIndex, board_text_files, mercenary_name, named_power, paragon_board,
    resolve_tree_nodes, sort_war_plans, tree_text_files, war_plan_text_files,
};

use raw::*;

/// Stops an import running in another thread: the browser it opened closes at
/// the next step that checks it.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Fails once the import was canceled.
    pub fn check(&self) -> Result<()> {
        if self.0.load(Ordering::Relaxed) {
            bail!(d4c_core::i18n::t("import canceled", "importação cancelada"));
        }
        Ok(())
    }
}

pub fn is_d4builds_url(input: &str) -> bool {
    input.contains("d4builds.gg/builds/")
}

/// Imports a build from any supported link: d4builds and Mobalytics pages, or
/// Maxroll planner/guide links and planner ids.
pub fn import_link(
    input: &str,
    data: &GameData,
    client: &reqwest::blocking::Client,
    cancel: &Cancel,
) -> Result<(Build, usize)> {
    if is_d4builds_url(input) {
        import(input.trim(), data, cancel)
    } else if mobalytics::is_mobalytics_url(input) {
        mobalytics::import(input, data, cancel)
    } else {
        let planner = d4c_maxroll::resolve_input(input, client)?;
        cancel.check()?;
        d4c_maxroll::import(&planner, data, client)
    }
}

/// Variant index from `?var=N` (0-based, as d4builds uses it).
pub fn variant_from_url(url: &str) -> Option<usize> {
    url.split(['?', '&'])
        .find_map(|p| p.strip_prefix("var="))
        .and_then(|v| v.trim_end_matches('/').parse().ok())
}

/// Opens the page and reads every build variant. Also returns the variant
/// the link points to (`?var=N`, or the one the page opens on).
pub fn fetch(url: &str, cancel: &Cancel) -> Result<(Vec<RawVariant>, usize)> {
    let page = browser::Page::open(url, cancel)?;
    let (names, current) = page.variants()?;
    if names.len() <= 1 {
        let name = names
            .into_iter()
            .next()
            .or(current)
            .unwrap_or_else(|| "Build".into());
        return Ok((vec![page.read_variant(name)?], 0));
    }
    let shown = current
        .and_then(|c| names.iter().position(|n| *n == c))
        .unwrap_or(0);
    let default = variant_from_url(url).unwrap_or(shown).min(names.len() - 1);
    let mut variants = Vec::new();
    for (i, name) in names.into_iter().enumerate() {
        page.select_variant(i)?;
        variants.push(page.read_variant(name)?);
    }
    Ok((variants, default))
}

/// Imports a d4builds link. Returns the build and the variant the link points to.
pub fn import(url: &str, data: &GameData, cancel: &Cancel) -> Result<(Build, usize)> {
    let (variants, default) = fetch(url, cancel)?;
    if variants.is_empty() {
        bail!(d4c_core::i18n::t(
            "no variant found in the build",
            "nenhuma variante encontrada na build"
        ));
    }
    Ok((resolve(url, &variants, data), default))
}

pub fn resolve(url: &str, variants: &[RawVariant], data: &GameData) -> Build {
    let first = &variants[0].gear;
    let class = first
        .class
        .as_deref()
        .and_then(|c| CLASS_TREES.iter().find(|t| t.eq_ignore_ascii_case(c)))
        .map(|t| t.to_string())
        .unwrap_or_else(|| first.class.clone().unwrap_or_else(|| "Unknown".into()));

    let boards: Vec<Vec<BoardRef>> = variants
        .iter()
        .map(|v| board_refs(&v.paragon, &class, data))
        .collect();
    if let Some(text) = data.text() {
        text.prefetch(&text_files(variants, &boards, &class, data));
    }

    let war_plans = WarPlanIndex::new(data);
    let profiles = variants
        .iter()
        .zip(&boards)
        .map(|(v, b)| resolve_variant(v, b, &class, &war_plans, data))
        .collect();
    let slug = url
        .split("/builds/")
        .nth(1)
        .unwrap_or_default()
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_string();
    Build {
        source: BuildSource {
            provider: "d4builds".into(),
            id: slug,
            url: url.to_string(),
        },
        name: first
            .name
            .as_deref()
            .map(clean_title)
            .unwrap_or_else(|| "d4builds".into()),
        class,
        profiles,
    }
}

fn clean_title(title: &str) -> String {
    title
        .trim_end_matches(" - Diablo 4")
        .trim_end_matches(" Build Guide")
        .trim()
        .to_string()
}

fn text_files(
    variants: &[RawVariant],
    boards: &[Vec<BoardRef>],
    class: &str,
    data: &GameData,
) -> Vec<TextFile> {
    let mut files = tree_text_files(class, data);
    for id in MERCENARIES.iter().map(|(_, id)| *id) {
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
    if variants.iter().any(|v| !v.war_plans.is_empty()) {
        files.extend(war_plan_text_files(data));
    }
    files.sort_by_key(|f| format!("{f:?}"));
    files.dedup();
    files
}

fn resolve_variant(
    v: &RawVariant,
    boards: &[BoardRef],
    class: &str,
    war_plans: &WarPlanIndex,
    data: &GameData,
) -> Profile {
    let section = |title: &str| -> Vec<Named> {
        v.gear
            .skill_sections
            .iter()
            .filter(|s| {
                s.title
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case(title))
            })
            .flat_map(|s| &s.skills)
            .map(|n| Named {
                id: n.clone(),
                name: n.clone(),
            })
            .collect()
    };
    Profile {
        name: v.name.clone(),
        level: 0,
        items: resolve_items(&v.gear, data),
        skill_bar: section("Skills"),
        enchantments: section("Enchantments"),
        skill_steps: vec![SkillStep {
            name: "Final".into(),
            nodes: resolve_skills(&v.skills, class, data),
        }],
        paragon_steps: vec![ParagonStep {
            name: "Final".into(),
            boards: boards
                .iter()
                .map(|b| {
                    paragon_board(
                        &b.id,
                        b.rotation,
                        b.glyph.as_deref(),
                        0,
                        b.nodes.clone(),
                        data,
                    )
                })
                .collect(),
        }],
        mercenary: resolve_mercenary(&v.mercenaries, data),
        war_plans: {
            let mut plans: Vec<WarPlan> = v
                .war_plans
                .iter()
                .filter_map(|w| resolve_war_plan(w, war_plans, data))
                .collect();
            sort_war_plans(&mut plans, data);
            plans
        },
    }
}

/// A War Plan tree, its nodes in the leveling path's order.
fn resolve_war_plan(w: &RawWarPlan, index: &WarPlanIndex, data: &GameData) -> Option<WarPlan> {
    let mut nodes: Vec<&RawWarPlanNode> = w.nodes.iter().filter(|n| !n.name.is_empty()).collect();
    nodes.sort_by_key(|n| {
        w.path
            .iter()
            .position(|p| p.eq_ignore_ascii_case(&n.name))
            .unwrap_or(usize::MAX)
    });
    let points: Vec<(&str, u32)> = nodes.iter().map(|n| (n.name.as_str(), n.rank)).collect();
    let layout: Vec<&str> = w.layout.split('|').filter(|n| !n.is_empty()).collect();
    index.resolve(&w.tree, &points, &layout, data)
}

// ---- items ----------------------------------------------------------------

/// d4builds slot label (`Chest Armor`, `Ring 1`, `ChestArmor`...) to a slot.
pub(crate) fn slot_from_label(label: &str) -> Option<Slot> {
    let key: String = label
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    Some(match key.as_str() {
        "helm" => Slot::Helm,
        "chestarmor" | "chest" => Slot::Chest,
        "gloves" => Slot::Gloves,
        "pants" => Slot::Pants,
        "boots" => Slot::Boots,
        "amulet" => Slot::Amulet,
        "ring1" => Slot::Ring1,
        "ring2" => Slot::Ring2,
        "weapon" | "dualwieldweapon1" | "mainhand" => Slot::MainHand,
        "offhand" | "dualwieldweapon2" => Slot::OffHand,
        "bludgeoningweapon" | "slashingweapon" | "twohandedweapon" => Slot::TwoHand,
        "rangedweapon" => Slot::Ranged,
        "seal" => Slot::Seal,
        _ => return None,
    })
}

fn resolve_items(gear: &RawGear, data: &GameData) -> Vec<BuildItem> {
    let mut items: Vec<BuildItem> = Vec::new();
    for raw in &gear.items {
        let (Some(name), Some(slot)) = (
            raw.name.as_deref().filter(|n| !n.is_empty()),
            raw.slot.as_deref().and_then(slot_from_label),
        ) else {
            continue;
        };
        let rarity = if raw.rarity.contains("--mythic") {
            Rarity::Mythic
        } else if raw.rarity.contains("--unique") {
            Rarity::Unique
        } else {
            Rarity::Legendary
        };
        let mut item = BuildItem {
            slot,
            game_id: String::new(),
            name: None,
            rarity,
            affixes: Vec::new(),
            tempered: Vec::new(),
            aspects: Vec::new(),
            sockets: raw.sockets.clone(),
            socket_ids: Vec::new(),
        };
        if rarity == Rarity::Legendary {
            item.aspects.push(aspect(name, data));
        } else {
            if let Some((id, _)) = data.unique_by_name(name) {
                item.game_id = id.to_string();
            }
            item.name = Some(name.to_string());
        }
        items.push(item);
    }

    for group in &gear.stats {
        let Some(slot) = slot_from_label(&group.slot) else {
            continue;
        };
        let item = match items.iter_mut().position(|i| i.slot == slot) {
            Some(i) => &mut items[i],
            None => {
                items.push(BuildItem {
                    slot,
                    game_id: String::new(),
                    name: None,
                    rarity: Rarity::Legendary,
                    affixes: Vec::new(),
                    tempered: Vec::new(),
                    aspects: Vec::new(),
                    sockets: Vec::new(),
                    socket_ids: Vec::new(),
                });
                items.last_mut().unwrap()
            }
        };
        for stat in &group.affixes {
            let Some(name) = stat
                .name
                .as_deref()
                .map(clean_stat)
                .filter(|n| !is_placeholder(n))
            else {
                continue;
            };
            let marker = stat.marker.to_ascii_lowercase();
            if marker.contains("transif") || marker.contains("transfig") {
                continue;
            }
            let affix = Affix {
                id: 0,
                description: Some(name.clone()),
                text: Some(name),
                values: Vec::new(),
                greater: stat.greater,
            };
            if marker.contains("temper") {
                item.tempered.push(affix);
            } else {
                item.affixes.push(affix);
            }
        }
    }
    items.sort_by_key(|i| i.slot);
    items
}

/// `Cooldown Reduction (Worldly Stability - Resource)` -> `Cooldown Reduction`.
fn clean_stat(name: &str) -> String {
    name.split(" (").next().unwrap_or(name).trim().to_string()
}

/// Empty affix slots the planner shows as `Stat 1`, `Weapon Type`,
/// `Tempering Stat 1`, `Transfigure`.
fn is_placeholder(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let numbered = |prefix: &str| {
        lower
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.trim().chars().all(|c| c.is_ascii_digit()))
    };
    lower.is_empty()
        || numbered("stat")
        || numbered("tempering stat")
        || matches!(lower.as_str(), "weapon type" | "transfigure" | "implicit")
}

/// `Blasting Aspect` -> `Blasting`; `Aspect of Merciless Cold` -> `of Merciless Cold`.
pub(crate) fn aspect(name: &str, data: &GameData) -> Aspect {
    let short = name
        .strip_suffix(" Aspect")
        .or_else(|| name.strip_prefix("Aspect "))
        .unwrap_or(name)
        .trim();
    match data.aspect_by_name(short) {
        Some((id, info)) => Aspect {
            id,
            name: Some(info.name.clone()),
            description: Some(info.description.clone()),
        },
        None => Aspect {
            id: 0,
            name: Some(short.to_string()),
            description: None,
        },
    }
}

// ---- skill tree -----------------------------------------------------------

fn kind_of(raw: &str) -> SkillNodeKind {
    match raw {
        "skill" => SkillNodeKind::Skill,
        "upgrade" => SkillNodeKind::Upgrade,
        _ => SkillNodeKind::Passive,
    }
}

fn snake(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .split('_')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

/// Matches the allocated nodes (by name, kind and icon) to the class tree.
fn resolve_skills(raw: &[RawSkillNode], class: &str, data: &GameData) -> Vec<SkillNode> {
    let Some(tree) = data.skill_tree(class) else {
        return Vec::new();
    };
    let all: std::collections::HashMap<String, u32> =
        tree.keys().map(|id| (id.to_string(), 0)).collect();
    let full = resolve_tree_nodes(&all, Some(class), data);
    let mut used: HashSet<u32> = HashSet::new();
    let mut out = Vec::new();
    for node in raw {
        let kind = kind_of(&node.kind);
        let candidates: Vec<&SkillNode> = full
            .iter()
            .filter(|n| !used.contains(&n.node_id))
            .filter(|n| n.name.eq_ignore_ascii_case(&node.name))
            .collect();
        // Same-named nodes (`Cooldown Reduction`) differ by the skill they
        // belong to, which the icon file name starts with.
        let best = candidates
            .iter()
            .max_by_key(|n| {
                let power = n
                    .power
                    .as_deref()
                    .map(|p| snake(&named_power(p, data).name))
                    .unwrap_or_default();
                // The node type is a hint only: the two sites classify some
                // skill-specific passives differently.
                usize::from(n.kind == kind) * 1000
                    + usize::from(!power.is_empty() && node.icon.starts_with(&power)) * 100
                    + common_prefix(&node.icon, &power)
            })
            .copied();
        if let Some(n) = best {
            used.insert(n.node_id);
            let mut n = n.clone();
            n.rank = node.rank.max(1);
            out.push(n);
        }
    }
    out.sort_by_key(|n| n.node_id);
    out
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

// ---- paragon --------------------------------------------------------------

struct BoardRef {
    id: String,
    rotation: u32,
    glyph: Option<String>,
    nodes: Vec<u32>,
}

/// Pairs each rendered board with its name and glyph from the summary list:
/// a board's legendary name opens a group and glyphs attach to the current
/// group; the first group (before any name) is the start board.
fn board_refs(p: &RawParagon, class: &str, data: &GameData) -> Vec<BoardRef> {
    let mut groups: Vec<(Option<String>, Option<String>)> = vec![(None, None)];
    for label in &p.summary {
        let Some(name) = label.name.clone() else {
            continue;
        };
        if label.board {
            groups.push((Some(name), None));
        } else if label.glyph
            && let Some(last) = groups.last_mut()
            && last.1.is_none()
        {
            last.1 = Some(name);
        }
    }
    let named_ids: Vec<Option<String>> = groups
        .iter()
        .map(|(name, _)| {
            name.as_deref()
                .and_then(|n| data.paragon_boards_named(n).first().map(|s| s.to_string()))
        })
        .collect();
    // The class's start board, else one named like the others (`Paragon_Sorc_03`
    // -> `Paragon_Sorc_00`).
    let start_id = start_board_for(class, data).or_else(|| {
        named_ids.iter().flatten().find_map(|id| {
            id.rsplit_once('_')
                .map(|(prefix, _)| format!("{prefix}_00"))
        })
    });

    p.boards
        .iter()
        .zip(groups.iter().zip(named_ids))
        .filter_map(|(board, ((_, glyph), id))| {
            let id = id.or_else(|| start_id.clone())?;
            let width = data.paragon_layout(&id).map_or(21, |l| l.width);
            Some(BoardRef {
                rotation: board.rotation.rem_euclid(360) as u32,
                glyph: glyph
                    .as_deref()
                    .and_then(|g| data.glyph_by_name(g).map(str::to_string)),
                // d4builds rows and columns are 1-based.
                nodes: board
                    .tiles
                    .iter()
                    .filter(|&&(r, c)| r > 0 && c > 0)
                    .map(|&(r, c)| (r - 1) * width + (c - 1))
                    .collect(),
                id,
            })
        })
        .collect()
}

/// Start of the class's paragon board ids: `Paragon_Sorc_`, `Paragon_Spirit_`.
pub(crate) fn paragon_prefix(class: &str) -> String {
    let short = match class {
        "Barbarian" => "Barb",
        "Sorcerer" => "Sorc",
        "Necromancer" => "Necro",
        "Spiritborn" => "Spirit",
        other => other,
    };
    format!("Paragon_{short}_")
}

/// The class's start board (`Paragon_Sorc_00`, but `Paragon_Spirit_0`).
pub(crate) fn start_board_for(class: &str, data: &GameData) -> Option<String> {
    let prefix = paragon_prefix(class);
    data.paragon_boards_named("Start")
        .into_iter()
        .find(|id| id.starts_with(&prefix))
        .filter(|id| data.paragon_layout(id).is_some())
        .map(str::to_string)
}

// ---- mercenaries ----------------------------------------------------------

/// Portrait name prefix and mercenary id.
pub(crate) const MERCENARIES: &[(&str, &str)] = &[
    ("raheir", "MercenaryClass_ShieldBearer"),
    ("varyndi", "MercenaryClass_BerserkerCrone"),
    ("aldkin", "MercenaryClass_CursedChild"),
    ("subo", "MercenaryClass_BountyHunter"),
];

pub(crate) fn mercenary_id(icon: &str) -> Option<&'static str> {
    let icon = icon.to_ascii_lowercase();
    MERCENARIES
        .iter()
        .find(|(prefix, _)| icon.starts_with(prefix))
        .map(|(_, id)| *id)
}

fn resolve_mercenary(m: &RawMercenaries, data: &GameData) -> Option<MercenarySetup> {
    let slot = |label: &str| {
        m.slots.iter().find(|s| {
            s.label
                .as_deref()
                .is_some_and(|l| l.eq_ignore_ascii_case(label))
        })
    };
    let main = slot("Mercenary").and_then(|s| mercenary_id(&s.icon))?;
    let reinforcement = slot("Reinforcement").and_then(|s| mercenary_id(&s.icon));

    let main_skills = data
        .mercenary(main)
        .and_then(|i| i.tree.as_deref())
        .map(|tree| {
            let all: std::collections::HashMap<String, u32> = data
                .skill_tree(tree)
                .map(|t| t.keys().map(|k| (k.to_string(), 1)).collect())
                .unwrap_or_default();
            resolve_tree_nodes(&all, Some(tree), data)
                .into_iter()
                .filter(|n| m.active.iter().any(|a| a.eq_ignore_ascii_case(&n.name)))
                .collect()
        })
        .unwrap_or_default();

    let reinforcement_skill = slot("Skill").map(|s| {
        reinforcement
            .and_then(|id| data.mercenary(id))
            .into_iter()
            .flat_map(|i| &i.skills)
            .map(|p| named_power(p, data))
            .find(|n| n.name.eq_ignore_ascii_case(&s.name))
            .unwrap_or_else(|| Named {
                id: s.name.clone(),
                name: s.name.clone(),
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
    fn maps_slot_labels() {
        assert_eq!(slot_from_label("Chest Armor"), Some(Slot::Chest));
        assert_eq!(slot_from_label("ChestArmor"), Some(Slot::Chest));
        assert_eq!(slot_from_label("Ring 2"), Some(Slot::Ring2));
        assert_eq!(slot_from_label("Weapon"), Some(Slot::MainHand));
        assert_eq!(slot_from_label("Slashing Weapon"), Some(Slot::TwoHand));
    }

    #[test]
    fn cleans_names() {
        assert_eq!(
            clean_stat("Cooldown Reduction (Worldly Stability - Resource)"),
            "Cooldown Reduction"
        );
        assert_eq!(
            clean_title("Ice Spikes Sorcerer Endgame Build Guide - Diablo 4"),
            "Ice Spikes Sorcerer Endgame"
        );
        assert_eq!(snake("Flame Shield"), "flame_shield");
        assert!(is_placeholder("Stat 3"));
        assert!(is_placeholder("Tempering Stat 1"));
        assert!(is_placeholder("Weapon Type"));
        assert!(!is_placeholder("Maximum Life"));
        assert_eq!(
            variant_from_url("https://d4builds.gg/builds/x/?var=2"),
            Some(2)
        );
        assert_eq!(variant_from_url("https://d4builds.gg/builds/x/"), None);
        assert_eq!(
            mercenary_id("subo,_the_drunken_archer"),
            Some("MercenaryClass_BountyHunter")
        );
    }
}
