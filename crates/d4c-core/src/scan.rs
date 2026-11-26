//! Interprets the text of an item tooltip (as read by OCR) and compares it
//! with the items of a build profile.

use serde::{Deserialize, Serialize};

use crate::{BuildItem, Profile, Rarity, Slot};

/// An item as read from its in-game tooltip.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScannedItem {
    pub name: String,
    /// e.g. `Ancestral Legendary Sword`.
    pub type_line: String,
    pub item_power: Option<u32>,
    pub affixes: Vec<ScannedAffix>,
    /// Aspect / unique power / imprinted text.
    pub powers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannedAffix {
    /// The affix line as read, e.g. `x13% Cold Damage Multiplier [7 - 10]%`.
    pub text: String,
    pub value: Option<f64>,
    /// `[min - max]` roll range shown in the tooltip (advanced tooltip mode).
    pub range: Option<(f64, f64)>,
    /// Shown with the greater-affix icon (orange value).
    pub greater: bool,
}

/// Prefix the vision crate adds to lines read with the greater-affix icon.
pub const GREATER_MARK: &str = "\u{2605} ";

const RARITIES: &[&str] = &[
    "Mythic",
    "Unique",
    "Legendary",
    "Rare",
    "Magic",
    "Common",
    "Set",
];

/// Lines that are part of the item header or footer, never affixes.
const SKIP: &[&str] = &[
    "damage per second",
    "damage per hit",
    "attacks per second",
    "quality",
    "transfigured",
    "item power",
    "account bound",
    "unmodifiable",
    "scroll down",
    "requires level",
    "lord of hatred item",
    "empty socket",
];

/// Lines after which the tooltip no longer describes this item.
const STOP: &[&str] = &[
    "properties lost",
    "properties gained",
    "sell value",
    "durability",
    "requires level",
    "unequip",
    "mark as",
];

impl ScannedItem {
    /// Parses tooltip lines, top to bottom.
    pub fn parse<S: AsRef<str>>(lines: &[S]) -> Self {
        // The vision crate prefixes greater-affix lines with GREATER_MARK.
        let greater: Vec<bool> = lines
            .iter()
            .map(|l| l.as_ref().trim_start().starts_with(GREATER_MARK.trim_end()))
            .collect();
        let lines: Vec<&str> = lines
            .iter()
            .map(|l| {
                let l = l.as_ref().trim();
                l.strip_prefix(GREATER_MARK.trim_end()).unwrap_or(l).trim()
            })
            .collect();
        let mut item = ScannedItem::default();

        let type_index = lines.iter().position(|l| is_type_line(l));
        let body_start = match type_index {
            Some(i) => {
                // Up to three name lines right above the type line; anything
                // further up (headers like "EQUIPPED", "Slot Transmog: ON") is not the name.
                let mut name: Vec<&str> = lines[..i]
                    .iter()
                    .rev()
                    .take_while(|l| !l.eq_ignore_ascii_case("equipped") && !l.contains(':'))
                    .take(3)
                    .copied()
                    .collect();
                name.reverse();
                item.name = name.join(" ");
                item.type_line = lines[i].to_string();
                i + 1
            }
            None => 0,
        };

        // Each entry: (text, is_affix). Continuation lines are merged into the previous one.
        let mut entries: Vec<(String, bool, bool)> = Vec::new();
        for (line, &is_greater) in lines[body_start..].iter().zip(&greater[body_start..]) {
            let lower = line.to_ascii_lowercase();
            if STOP.iter().any(|s| lower.contains(s)) {
                break;
            }
            if lower.contains("item power") {
                item.item_power = first_number(line).map(|v| v as u32);
                continue;
            }
            if line.is_empty() || SKIP.iter().any(|s| lower.contains(s)) || is_base_armor(line) {
                continue;
            }
            let continues = entries.last().is_some_and(|(prev, prev_is_affix, _)| {
                if has_open_bracket(prev) {
                    // `x13% Cold Damage Multiplier [7 -` + `10]%`
                    true
                } else if starts_affix(line) {
                    false
                } else if *prev_is_affix {
                    // `x50% Critical Strike Damage` + `Multiplier`
                    line.split_whitespace().count() <= 3 && !line.contains(':')
                } else {
                    !ends_sentence(prev)
                }
            });
            match entries.last_mut() {
                Some(last) if continues => {
                    last.0.push(' ');
                    last.0.push_str(line);
                }
                _ => entries.push((line.to_string(), starts_affix(line), is_greater)),
            }
        }

        for (text, is_affix, greater) in entries {
            let text = repair_range_bracket(&text);
            if is_affix {
                item.affixes.push(ScannedAffix {
                    value: first_number(&text),
                    range: bracket_range(&text),
                    greater,
                    text,
                });
            } else {
                item.powers.push(text);
            }
        }
        item
    }

    pub fn rarity(&self) -> Option<&'static str> {
        RARITIES.iter().copied().find(|r| {
            self.type_line
                .split_whitespace()
                .any(|w| w.eq_ignore_ascii_case(r))
        })
    }

    /// Build slots this item could go into.
    pub fn slots(&self) -> Vec<Slot> {
        slots_for_type(&self.type_line)
    }
}

fn is_type_line(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    words.len() >= 2
        && words.len() <= 6
        && words
            .iter()
            .any(|w| RARITIES.iter().any(|r| w.eq_ignore_ascii_case(r)))
        && !slots_for_type(line).is_empty()
}

pub fn slots_for_type(type_line: &str) -> Vec<Slot> {
    let t = type_line.to_ascii_lowercase();
    let has = |k: &str| t.split_whitespace().any(|w| w == k) || t.contains(k);
    if has("helm") {
        vec![Slot::Helm]
    } else if has("chest") {
        vec![Slot::Chest]
    } else if has("gloves") {
        vec![Slot::Gloves]
    } else if has("pants") {
        vec![Slot::Pants]
    } else if has("boots") {
        vec![Slot::Boots]
    } else if has("amulet") {
        vec![Slot::Amulet]
    } else if has("ring") {
        vec![Slot::Ring1, Slot::Ring2]
    } else if has("seal") {
        vec![Slot::Seal]
    } else if has("charm") || has("talisman") {
        vec![Slot::Charm]
    } else if ["focus", "shield", "totem"].iter().any(|k| has(k)) {
        vec![Slot::OffHand]
    } else if ["bow", "crossbow"].iter().any(|k| has(k)) {
        vec![Slot::Ranged]
    } else if has("two-handed")
        || ["staff", "polearm", "glaive", "quarterstaff"]
            .iter()
            .any(|k| has(k))
    {
        vec![Slot::TwoHand, Slot::MainHand]
    } else if ["sword", "axe", "mace", "dagger", "wand", "scythe", "flail"]
        .iter()
        .any(|k| has(k))
    {
        vec![Slot::MainHand, Slot::OffHand, Slot::TwoHand]
    } else {
        Vec::new()
    }
}

/// Affix lines start with a sign, a multiplier `x`, or a number.
fn starts_affix(line: &str) -> bool {
    let mut chars = line.chars();
    match chars.next() {
        Some('+') | Some('-') => true,
        Some('x') | Some('X') => chars.next().is_some_and(|c| c.is_ascii_digit()),
        Some(c) => c.is_ascii_digit(),
        None => false,
    }
}

/// `1,234 Armor` (base armor) as opposed to the `+1,234 Armor` affix.
fn is_base_armor(line: &str) -> bool {
    line.chars().next().is_some_and(|c| c.is_ascii_digit())
        && line.to_ascii_lowercase().trim_end().ends_with(" armor")
}

/// The line was cut inside a range or a comparison delta: `[7 -`, `(`.
/// (Bracket counting is unreliable because OCR misreads `]`.)
/// OCR often reads the closing `]` of a roll range as `1`:
/// `[150-1801` -> `[150-180]`, `[15 - 301%` -> `[15 - 30]%`.
fn repair_range_bracket(text: &str) -> String {
    let Some(open) = text.rfind('[') else {
        return text.to_string();
    };
    let segment = &text[open..];
    if segment.contains(']') {
        return text.to_string();
    }
    if let Some(i) = segment.find("1%") {
        let at = open + i;
        return format!("{}]{}", &text[..at], &text[at + 1..]);
    }
    let Some(dash) = segment.find('-') else {
        return text.to_string();
    };
    let after = open + dash + 1;
    let num_start = after + text[after..].len() - text[after..].trim_start().len();
    let num_len = text[num_start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
        .count();
    let num = &text[num_start..num_start + num_len];
    if num.len() >= 2 && num.ends_with('1') {
        let at = num_start + num_len - 1;
        return format!("{}]{}", &text[..at], &text[at + 1..]);
    }
    text.to_string()
}

fn has_open_bracket(text: &str) -> bool {
    text.trim_end().ends_with(['-', '[', '('])
}

fn ends_sentence(text: &str) -> bool {
    text.trim_end().ends_with('.')
}

fn parse_number(s: &str) -> Option<f64> {
    s.replace(',', "").parse().ok()
}

fn first_number(text: &str) -> Option<f64> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let num: String = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    parse_number(num.trim_end_matches(['.', ',']))
}

fn bracket_range(text: &str) -> Option<(f64, f64)> {
    let open = text.find('[')?;
    let close = open + text[open..].find(']')?;
    let inner = &text[open + 1..close];
    let (a, b) = inner.split_once('-')?;
    Some((parse_number(a.trim())?, parse_number(b.trim())?))
}

/// Reduces an affix text to its words: `x13% Cold Damage Multiplier [7 - 10]%`
/// and `x#% Cold Damage Multiplier` both become `cold damage multiplier`.
pub fn affix_key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0i32;
    for c in text.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = (depth - 1).max(0),
            _ if depth > 0 => {}
            c if c.is_alphabetic() || c == '\'' => out.push(c.to_ascii_lowercase()),
            _ => out.push(' '),
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    // A leading lone `x` is the multiplier sign (`x13%` -> `x`, `13`).
    let words = match words.first() {
        Some(&"x") => &words[1..],
        _ => &words[..],
    };
    words.join(" ")
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Equal keys, tolerating a couple of OCR mistakes in longer texts.
fn keys_match(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a == b || (a.len().min(b.len()) >= 12 && levenshtein(a, b) <= 2)
}

/// Whether the (OCR'd, stylized-font) item name contains `phrase`, e.g. the
/// aspect name "of Merciless Cold" in "GHOUL KING'S BLADE OF ITIERCILESS COLD".
fn name_contains(name: &str, phrase: &str) -> bool {
    let name_words: Vec<String> = affix_key(name).split(' ').map(str::to_string).collect();
    let phrase_key = affix_key(phrase);
    let n = phrase_key.split(' ').count();
    if phrase_key.is_empty() || name_words.len() < n {
        return false;
    }
    // The stylized title font is hard for OCR (`M` -> `IT`): allow ~1 edit per 5 chars.
    let tolerance = phrase_key.len() / 5;
    name_words
        .windows(n)
        .any(|w| levenshtein(&w.join(" "), &phrase_key) <= tolerance)
}

/// Weapon/off-hand family from a tooltip type line, so that a sword is not
/// compared with the build's focus.
fn weapon_family(type_line: &str) -> Option<&'static str> {
    let t = type_line.to_ascii_lowercase();
    if ["focus", "shield", "totem"].iter().any(|k| t.contains(k)) {
        Some("offhand")
    } else if t.contains("bow") {
        Some("ranged")
    } else if t.contains("two-handed")
        || ["staff", "polearm", "glaive"].iter().any(|k| t.contains(k))
    {
        Some("2h")
    } else if ["sword", "axe", "mace", "dagger", "wand", "scythe", "flail"]
        .iter()
        .any(|k| t.contains(k))
    {
        Some("1h")
    } else {
        None
    }
}

/// Same families from a planner item id (`1HFocus_...`, `2HStaff_...`, `1HSword_...`).
fn weapon_family_of_id(id: &str) -> Option<&'static str> {
    let prefix = id.split('_').next().unwrap_or_default();
    if ["Focus", "Shield", "Totem"]
        .iter()
        .any(|k| prefix.contains(k))
    {
        Some("offhand")
    } else if prefix.contains("Bow") {
        Some("ranged")
    } else if prefix.starts_with("2H") {
        Some("2h")
    } else if prefix.starts_with("1H") {
        Some("1h")
    } else {
        None
    }
}

// ---------------------------------------------------------------- evaluation

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    /// The exact unique/mythic the build uses, or a strong roll.
    Keep,
    /// Partially matches the build.
    Maybe,
    Discard,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AffixMatch {
    pub scanned: ScannedAffix,
    /// Priority position (1-based) in the build's list, if the affix is wanted.
    pub priority: Option<usize>,
    /// Among the build's ideal affixes (top 4 for legendaries).
    pub ideal: bool,
    /// Matches one of the build's tempered affixes for this slot.
    pub tempered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evaluation {
    pub item: ScannedItem,
    pub slot: Option<Slot>,
    /// Name of the build item compared against.
    pub build_item: Option<String>,
    pub verdict: Verdict,
    pub summary: String,
    pub affixes: Vec<AffixMatch>,
    /// Ideal affixes of the build item missing from the scanned item.
    pub missing: Vec<String>,
    /// The build's aspect for this slot is on the item (legendaries carry its name).
    pub aspect_match: Option<String>,
}

const IDEAL_LEGENDARY_AFFIXES: usize = 4;

fn ideal_count(item: &BuildItem) -> usize {
    if item.rarity == Rarity::Legendary {
        IDEAL_LEGENDARY_AFFIXES
    } else {
        item.affixes.len()
    }
}

/// Compares a scanned item with the profile's item(s) for the same slot.
pub fn evaluate(item: ScannedItem, profile: &Profile) -> Evaluation {
    let slots = item.slots();
    let family = weapon_family(&item.type_line);
    let candidates: Vec<&BuildItem> = profile
        .items
        .iter()
        .filter(|b| slots.contains(&b.slot))
        .filter(|b| match (family, weapon_family_of_id(&b.game_id)) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        })
        .collect();

    let scanned_name = item.name.to_ascii_lowercase();
    // The exact unique/mythic used by the build.
    if let Some(b) = candidates.iter().find(|b| {
        matches!(b.rarity, Rarity::Unique | Rarity::Mythic | Rarity::Set)
            && b.name.as_ref().is_some_and(|n| {
                let n = n.to_ascii_lowercase();
                !n.is_empty()
                    && (scanned_name.contains(&n)
                        || keys_match(&affix_key(&n), &affix_key(&scanned_name)))
            })
    }) {
        let mut eval = compare(item, b);
        eval.verdict = Verdict::Keep;
        eval.summary = format!("Único da build ({})", b.slot.label());
        return eval;
    }

    let mut best: Option<Evaluation> = None;
    for b in candidates {
        let eval = compare(item.clone(), b);
        let score = |e: &Evaluation| {
            let ideal = e.affixes.iter().filter(|a| a.ideal).count();
            let any = e.affixes.iter().filter(|a| a.priority.is_some()).count();
            ideal * 10 + any + usize::from(e.aspect_match.is_some()) * 5
        };
        if best.as_ref().is_none_or(|cur| score(&eval) > score(cur)) {
            best = Some(eval);
        }
    }
    best.unwrap_or_else(|| Evaluation {
        summary: if slots.is_empty() {
            "Tipo de item não reconhecido".into()
        } else {
            "A build não usa este slot".into()
        },
        affixes: item
            .affixes
            .iter()
            .cloned()
            .map(|scanned| AffixMatch {
                scanned,
                priority: None,
                ideal: false,
                tempered: false,
            })
            .collect(),
        item,
        slot: None,
        build_item: None,
        verdict: Verdict::Discard,
        missing: Vec::new(),
        aspect_match: None,
    })
}

fn compare(item: ScannedItem, build: &BuildItem) -> Evaluation {
    let ideal = ideal_count(build);
    let build_keys: Vec<String> = build
        .affixes
        .iter()
        .map(|a| affix_key(a.description.as_deref().unwrap_or_default()))
        .collect();

    let tempered_keys: Vec<String> = build
        .tempered
        .iter()
        .map(|a| affix_key(a.description.as_deref().unwrap_or_default()))
        .collect();

    let affixes: Vec<AffixMatch> = item
        .affixes
        .iter()
        .map(|s| {
            let key = affix_key(&s.text);
            let priority = build_keys.iter().position(|b| keys_match(b, &key));
            AffixMatch {
                scanned: s.clone(),
                priority: priority.map(|p| p + 1),
                ideal: priority.is_some_and(|p| p < ideal),
                tempered: priority.is_none() && tempered_keys.iter().any(|t| keys_match(t, &key)),
            }
        })
        .collect();

    let missing = build
        .affixes
        .iter()
        .zip(&build_keys)
        .take(ideal)
        .filter(|(_, key)| {
            !affixes
                .iter()
                .any(|m| keys_match(key, &affix_key(&m.scanned.text)))
        })
        .map(|(a, _)| {
            a.description
                .clone()
                .unwrap_or_else(|| format!("afixo {}", a.id))
        })
        .collect();

    let aspect_match = build
        .aspects
        .iter()
        .filter_map(|a| a.name.as_ref())
        .find(|n| name_contains(&item.name, n))
        .cloned();

    // The same build affix can show up twice (e.g. a socketed gem); count it once.
    let mut ideal_found: Vec<usize> = affixes
        .iter()
        .filter(|a| a.ideal)
        .filter_map(|a| a.priority)
        .collect();
    ideal_found.sort_unstable();
    ideal_found.dedup();
    let ideal_hits = ideal_found.len();
    let wanted = ideal.clamp(1, IDEAL_LEGENDARY_AFFIXES);
    let verdict = if ideal_hits >= wanted.saturating_sub(1).max(1) && ideal_hits >= 3 {
        Verdict::Keep
    } else if ideal_hits >= 2 || aspect_match.is_some() {
        Verdict::Maybe
    } else {
        Verdict::Discard
    };
    let mut summary = format!(
        "{ideal_hits}/{wanted} afixos ideais ({})",
        build.slot.label()
    );
    let greater_hits = affixes
        .iter()
        .filter(|a| a.ideal && a.scanned.greater)
        .count();
    if greater_hits > 0 {
        summary.push_str(&format!(", {greater_hits} greater"));
    }
    if let Some(a) = &aspect_match {
        summary.push_str(&format!(" + aspecto {a}"));
    }

    Evaluation {
        item,
        slot: Some(build.slot),
        build_item: build.name.clone(),
        verdict,
        summary,
        affixes,
        missing,
        aspect_match,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greater_mark_only_flags_affixes() {
        let g = GREATER_MARK;
        let lines = [
            format!("{g}GHOUL KING'S BLADE"),
            format!("{g}Ancestral Legendary Sword"),
            "900 Item Power".to_string(),
            format!("{g}x50% Critical Strike Damage"),
            "Multiplier".to_string(),
            "x13% Cold Damage Multiplier".to_string(),
            format!("{g}Your Cold damage causes enemies to take more damage."),
        ];
        let item = ScannedItem::parse(&lines);
        assert_eq!(item.name, "GHOUL KING'S BLADE");
        assert_eq!(item.affixes.len(), 2);
        assert!(item.affixes[0].greater);
        assert_eq!(
            item.affixes[0].text,
            "x50% Critical Strike Damage Multiplier"
        );
        assert!(!item.affixes[1].greater);
        assert!(!item.powers[0].starts_with(g.trim_end()));
    }

    /// Text of the "Foe Gear" tooltip from a real 1080p screenshot.
    const RARE_SWORD: &[&str] = &[
        "FOE GEAR",
        "Ancestral Rare Sword",
        "900 Item Power",
        "1,942 Damage Per Second (-388)",
        "[1,452 - 2,080] Damage per Hit",
        "1.10 Attacks per Second (Fast)",
        "+196 Weapon Damage (-39)",
        "+171 Intelligence +[150 - 180] (+171)",
        "+1,852 Maximum Life [1,831 - 2,200] (",
        "+1,852)",
        "x30% Damage Over Time Multiplier",
        "[15 - 30]% (+30%)",
        "Empty Socket",
        "Properties lost when equipped:",
        "x13% Cold Damage Multiplier",
    ];

    #[test]
    fn parses_rare_tooltip() {
        let item = ScannedItem::parse(RARE_SWORD);
        assert_eq!(item.name, "FOE GEAR");
        assert_eq!(item.type_line, "Ancestral Rare Sword");
        assert_eq!(item.rarity(), Some("Rare"));
        assert_eq!(item.item_power, Some(900));
        let keys: Vec<String> = item.affixes.iter().map(|a| affix_key(&a.text)).collect();
        assert_eq!(
            keys,
            [
                "weapon damage",
                "intelligence",
                "maximum life",
                "damage over time multiplier"
            ]
        );
        assert_eq!(item.affixes[1].range, Some((150.0, 180.0)));
        assert_eq!(item.affixes[3].value, Some(30.0));
    }

    #[test]
    fn parses_legendary_with_wrapped_lines() {
        let lines = [
            "EQUIPPED",
            "GHOUL KING'S",
            "BLADE OF",
            "MERCILESS COLD",
            "Ancestral Legendary Sword",
            "900 Item Power",
            "25 (+25) Quality",
            "+235 Weapon Damage",
            "x50% Critical Strike Damage",
            "Multiplier",
            "x13% Cold Damage Multiplier [7 -",
            "10]%",
            "8.0% Maximum Life [6.0 - 8.0]%",
            "+7.5% Critical Strike Chance",
            "Imprinted: Your Cold direct damage",
            "causes enemies to take 13.0% [10.0 -",
            "15.0]% increased Cold damage for 4",
            "seconds, stacking up to 10 times.",
            "x28% Cold Damage Multiplier",
            "Requires Level 70",
        ];
        let item = ScannedItem::parse(&lines);
        assert_eq!(item.name, "GHOUL KING'S BLADE OF MERCILESS COLD");
        let keys: Vec<String> = item.affixes.iter().map(|a| affix_key(&a.text)).collect();
        assert_eq!(
            keys,
            [
                "weapon damage",
                "critical strike damage multiplier",
                "cold damage multiplier",
                "maximum life",
                "critical strike chance",
                "cold damage multiplier"
            ]
        );
        assert_eq!(item.affixes[2].range, Some((7.0, 10.0)));
        assert_eq!(item.powers.len(), 1);
        assert!(item.powers[0].starts_with("Imprinted:"));
    }

    #[test]
    fn repairs_misread_brackets() {
        assert_eq!(
            repair_range_bracket("+171 Intelligence +[150-1801 (+171)"),
            "+171 Intelligence +[150-180] (+171)"
        );
        assert_eq!(
            repair_range_bracket("[15 - 301% (+30%)"),
            "[15 - 30]% (+30%)"
        );
        assert_eq!(
            repair_range_bracket("x13% Cold Damage Multiplier [7 - 101%"),
            "x13% Cold Damage Multiplier [7 - 10]%"
        );
        assert_eq!(
            repair_range_bracket("8.0% Maximum Life [6.0 - 8.0]%"),
            "8.0% Maximum Life [6.0 - 8.0]%"
        );
    }

    #[test]
    fn finds_aspect_in_ocr_name() {
        assert!(name_contains(
            "GHOUL KING'S BLADE OF ITIERCILESS COLD",
            "of Merciless Cold"
        ));
        assert!(!name_contains(
            "GHOUL KING'S BLADE OF MERCILESS COLD",
            "of the Frozen Wake"
        ));
    }

    #[test]
    fn affix_keys_ignore_numbers_and_ranges() {
        assert_eq!(
            affix_key("x#% Cold Damage Multiplier"),
            "cold damage multiplier"
        );
        assert_eq!(
            affix_key("+#% Critical Strike Damage"),
            "critical strike damage"
        );
        assert_eq!(
            affix_key("+1,852 Maximum Life [1,831 - 2,200] (+1,852)"),
            "maximum life"
        );
        assert!(keys_match(
            "critical strike chance",
            "critical strlke chance"
        ));
        assert!(!keys_match(
            "critical strike damage",
            "critical strike damage multiplier"
        ));
    }
}
