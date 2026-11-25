//! Domain model for a resolved build, independent of where it was imported from.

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
    pub skill_bar: Vec<String>,
    pub enchantments: Vec<String>,
    pub skill_steps: Vec<SkillStep>,
    pub paragon_steps: Vec<ParagonStep>,
    pub mercenary: Option<MercenarySetup>,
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
    pub sockets: Vec<String>,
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
    /// Internal reward id, e.g. `Sorcerer_IceSpikes`.
    pub reward_id: Option<String>,
    pub name: String,
    pub rank: u32,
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
    /// Notable (rare/legendary/socket) nodes taken on this board, by internal id.
    pub notable_nodes: Vec<String>,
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
    pub reinforcement_skill: Option<String>,
    pub reinforcement_trigger: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mercenary {
    pub id: String,
    pub name: String,
}

/// What a skill tree node unlocks, parsed from its reward id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillNodeKind {
    /// `Sorc_Unlock_IceArmor`: the skill itself.
    Skill { skill: String },
    /// `Sorc_Mod_Blizzard_UpgradeB`: an upgrade of a skill.
    Modifier { skill: String, upgrade: String },
    /// Anything else (passives, key passives).
    Other,
}

impl SkillNode {
    pub fn kind(&self) -> SkillNodeKind {
        let Some(id) = self.reward_id.as_deref() else {
            return SkillNodeKind::Other;
        };
        let parts: Vec<&str> = id.split('_').collect();
        match parts.as_slice() {
            [_, "Unlock", skill] => SkillNodeKind::Skill {
                skill: humanize_id(skill),
            },
            [_, "Mod", skill, upgrade] => SkillNodeKind::Modifier {
                skill: humanize_id(skill),
                upgrade: upgrade.trim_start_matches("Upgrade").to_string(),
            },
            _ => SkillNodeKind::Other,
        }
    }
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
        assert_eq!(
            humanize_id("Sorcerer_Enchantment_FrozenOrb"),
            "Enchantment Frozen Orb"
        );
    }
}
