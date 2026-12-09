//! Domain model for a resolved build, independent of where it was imported from.

pub mod i18n;
pub mod scan;

use serde::{Deserialize, Serialize};

/// A build guide with one or more profiles (e.g. Leveling, Endgame).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Build {
    pub source: BuildSource,
    pub name: String,
    pub class: String,
    pub profiles: Vec<Profile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildSource {
    pub provider: String,
    pub id: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub level: u32,
    pub items: Vec<BuildItem>,
    pub skill_bar: Vec<Named>,
    pub enchantments: Vec<Named>,
    pub skill_steps: Vec<SkillStep>,
    pub paragon_steps: Vec<ParagonStep>,
    pub mercenary: Option<MercenarySetup>,
    /// War Plan trees with points, in the game's tab order.
    #[serde(default)]
    pub war_plans: Vec<WarPlan>,
}

/// The points a build spends in one War Plan tree (Pit, Helltide, the
/// seasonal tree...).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarPlan {
    /// Maxroll's tree id, e.g. `Warplans_Pit`.
    pub tree: String,
    /// English name, e.g. `The Pit`.
    pub name: String,
    /// Nodes with points, in the order the guide spends them.
    pub nodes: Vec<SkillNode>,
}

/// An internal game id with its English display name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Slot {
    Helm,
    Chest,
    Gloves,
    Pants,
    Boots,
    Amulet,
    Ring1,
    Ring2,
    MainHand,
    OffHand,
    TwoHand,
    Ranged,
    Seal,
    Charm,
    Unknown(u32),
}

impl Slot {
    pub fn label(&self) -> String {
        match self {
            Slot::Helm => "Helm".into(),
            Slot::Chest => "Chest".into(),
            Slot::Gloves => "Gloves".into(),
            Slot::Pants => "Pants".into(),
            Slot::Boots => "Boots".into(),
            Slot::Amulet => "Amulet".into(),
            Slot::Ring1 => "Ring 1".into(),
            Slot::Ring2 => "Ring 2".into(),
            Slot::MainHand => "Main Hand".into(),
            Slot::OffHand => "Off Hand".into(),
            Slot::TwoHand => "Two-Hand".into(),
            Slot::Ranged => "Ranged".into(),
            Slot::Seal => "Talisman Seal".into(),
            Slot::Charm => "Talisman Charm".into(),
            Slot::Unknown(n) => format!("Slot {n}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rarity {
    Legendary,
    Unique,
    Mythic,
    Set,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildItem {
    pub slot: Slot,
    /// Internal game id, e.g. `Helm_Unique_Generic_005`.
    pub game_id: String,
    /// Display name when known (unique name or the planner's custom name).
    pub name: Option<String>,
    pub rarity: Rarity,
    /// Explicit affixes in the planner's priority order.
    pub affixes: Vec<Affix>,
    pub tempered: Vec<Affix>,
    pub aspects: Vec<Aspect>,
    /// What each socket holds, as shown (`+90 Intelligence`, a rune name).
    pub sockets: Vec<String>,
    /// The planner's id of what each socket holds (`Gem_Topaz_07`), for icons.
    #[serde(default)]
    pub socket_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Affix {
    pub id: u64,
    /// English description with `#` placeholders, e.g. `x#% Cold Damage Multiplier`.
    pub description: Option<String>,
    /// Description with the planner's target values filled in.
    pub text: Option<String>,
    pub values: Vec<f64>,
    pub greater: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Aspect {
    pub id: u64,
    pub name: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillStep {
    pub name: String,
    pub nodes: Vec<SkillNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillNode {
    pub node_id: u32,
    /// Internal reward id, e.g. `Sorc_Mod_FrozenOrb_UpgradeB`.
    pub reward_id: Option<String>,
    /// Power the node belongs to, e.g. `Sorcerer_FrozenOrb`. Upgrades share their skill's power.
    pub power: Option<String>,
    pub kind: SkillNodeKind,
    /// English name, e.g. `Shattered Path`.
    pub name: String,
    pub rank: u32,
}

/// What a skill tree node grants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillNodeKind {
    Skill,
    Upgrade,
    Passive,
    Other,
}

impl SkillNodeKind {
    /// From Maxroll's reward `type` (0 = skill, 1 = upgrade, 2 = passive).
    pub fn from_reward_type(kind: u32) -> Self {
        match kind {
            0 => Self::Skill,
            1 => Self::Upgrade,
            2 => Self::Passive,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParagonStep {
    pub name: String,
    pub boards: Vec<ParagonBoard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParagonBoard {
    pub board_id: String,
    pub name: String,
    /// Rotation in degrees (0, 90, 180, 270).
    pub rotation: u32,
    pub glyph: Option<Glyph>,
    /// Indexes into the board's node grid (row-major, `width` columns).
    pub nodes: Vec<u32>,
    pub width: Option<u32>,
    /// Grid position on the paragon canvas, in boards (x right, y down), when the
    /// planner gives one. The start board is at (0, 0).
    #[serde(default)]
    pub position: Option<(i32, i32)>,
    /// Notable (rare/legendary/socket) nodes taken on this board, by internal id.
    pub notable_nodes: Vec<Named>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Glyph {
    pub id: String,
    pub name: String,
    pub level: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MercenarySetup {
    pub main: Mercenary,
    pub main_skills: Vec<SkillNode>,
    pub reinforcement: Option<Mercenary>,
    pub reinforcement_skill: Option<Named>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mercenary {
    pub id: String,
    pub name: String,
}

/// Turns an internal id like `X1_Sorcerer_Familiar` or `Sorc_Unlock_IceArmor`
/// into a readable fallback name ("Familiar", "Ice Armor").
pub fn humanize_id(id: &str) -> String {
    const NOISE: &[&str] = &[
        "X1",
        "X2",
        "S04",
        "S05",
        "S07",
        "S11",
        "S14",
        "S15",
        "NPC",
        "Mercenary",
        "Sorcerer",
        "Sorc",
        "Barbarian",
        "Barb",
        "Druid",
        "Necromancer",
        "Necro",
        "Rogue",
        "Spiritborn",
        "Paladin",
        "Warlock",
        "Unlock",
        "Passive",
        "Generic",
        "Class",
        "Enchantment",
    ];
    let parts: Vec<&str> = id.split('_').filter(|p| !p.is_empty()).collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|p| !NOISE.iter().any(|n| n.eq_ignore_ascii_case(p)))
        .collect();
    let source = if kept.is_empty() { parts } else { kept };

    let mut words = Vec::new();
    for part in source {
        let mut current = String::new();
        let chars: Vec<char> = part.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            let prev_lower =
                i > 0 && (chars[i - 1].is_lowercase() || chars[i - 1].is_ascii_digit());
            if c.is_uppercase() && prev_lower && !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            current.push(c);
        }
        if !current.is_empty() {
            words.push(current);
        }
    }
    words
        .into_iter()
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

#[cfg(test)]
mod tests {
    use super::humanize_id;

    #[test]
    fn humanizes_internal_ids() {
        assert_eq!(humanize_id("Sorc_Unlock_IceArmor"), "Ice Armor");
        assert_eq!(humanize_id("X1_Sorcerer_Familiar"), "Familiar");
        assert_eq!(humanize_id("Sorcerer_IceSpikes"), "Ice Spikes");
        assert_eq!(
            humanize_id("Mercenary_CursedChild_Wither"),
            "Cursed Child Wither"
        );
        assert_eq!(humanize_id("Sorcerer_Enchantment_FrozenOrb"), "Frozen Orb");
    }
}
