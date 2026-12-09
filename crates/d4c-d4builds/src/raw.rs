//! What `extract.js` returns for each tab.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawVariant {
    pub name: String,
    pub gear: RawGear,
    pub skills: Vec<RawSkillNode>,
    pub paragon: RawParagon,
    pub mercenaries: RawMercenaries,
    #[serde(default)]
    pub war_plans: Vec<RawWarPlan>,
}

/// One War Plan tree as the War Plans tab shows it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawWarPlan {
    /// Tab label, e.g. `Pits`, `Tyrael's Boons`.
    pub tree: String,
    /// Names of every node drawn, to tell trees apart.
    #[serde(default)]
    pub layout: String,
    pub nodes: Vec<RawWarPlanNode>,
    /// Node names in the leveling path's order.
    #[serde(default)]
    pub path: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawWarPlanNode {
    pub name: String,
    pub rank: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawGear {
    pub name: Option<String>,
    pub subtitle: Option<String>,
    pub class: Option<String>,
    #[serde(default)]
    pub items: Vec<RawItem>,
    #[serde(default)]
    pub stats: Vec<RawStatGroup>,
    #[serde(default)]
    pub skill_sections: Vec<RawSkillSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawItem {
    pub name: Option<String>,
    /// CSS classes of the name, e.g. `builder__gear__name builder__gear__name--unique`.
    #[serde(default)]
    pub rarity: String,
    pub slot: Option<String>,
    #[serde(default)]
    pub sockets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawStatGroup {
    /// `Helm`, `ChestArmor`, `Ring1`, `Weapon`...
    pub slot: String,
    pub affixes: Vec<RawStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawStat {
    pub name: Option<String>,
    pub greater: bool,
    /// Alt text of the marker icon: `Tempering Stat`, `Transifiguration Stat`, or empty.
    #[serde(default)]
    pub marker: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawSkillSection {
    pub title: Option<String>,
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawSkillNode {
    /// `skill`, `upgrade` or `passive`.
    pub kind: String,
    pub name: String,
    /// Icon file name, e.g. `flame_shield_cooldown_reduction`.
    pub icon: String,
    pub rank: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawParagon {
    pub summary: Vec<RawParagonLabel>,
    pub boards: Vec<RawBoard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawParagonLabel {
    pub board: bool,
    pub glyph: bool,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawBoard {
    pub rotation: i32,
    /// Allocated tiles as `[row, column]`.
    pub tiles: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawMercenaries {
    pub slots: Vec<RawMercSlot>,
    pub active: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawMercSlot {
    pub label: Option<String>,
    pub name: String,
    pub icon: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawVariantList {
    pub current: Option<String>,
    #[serde(default)]
    pub names: Vec<Option<String>>,
}
