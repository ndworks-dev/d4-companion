//! Interprets the text of an item tooltip (as read by OCR) and compares it
//! with the items of a build profile.

use serde::{Deserialize, Serialize};

use crate::i18n::t;
use crate::{BuildItem, Profile, Rarity, Slot};

/// An item as read from its in-game tooltip.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScannedItem {
    pub name: String,
    /// e.g. `Ancestral Legendary Sword`.
    pub type_line: String,
    pub item_power: Option<u32>,
    /// Weapons only.
    #[serde(default)]
    pub dps: Option<f64>,
    /// DPS change against the equipped weapon, as shown by the game: `(-388)`.
    #[serde(default)]
    pub dps_delta: Option<f64>,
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
                strip_bullet_noise(l.strip_prefix(GREATER_MARK.trim_end()).unwrap_or(l).trim())
            })
            .collect();
        let mut item = ScannedItem::default();

        let type_index = lines
            .iter()
            .position(|l| is_type_line(l))
            .or_else(|| plain_type_line(&lines));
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
                // The greater-affix icons after the name read as `* *`.
                item.name = name
                    .iter()
                    .flat_map(|l| l.split_whitespace())
                    .filter(|w| w.chars().any(char::is_alphanumeric))
                    .collect::<Vec<_>>()
                    .join(" ");
                item.type_line = lines[i].to_string();
                // Long type lines wrap: `Ancestral Unique Chest` + `Armor`.
                match lines.get(i + 1) {
                    Some(next) if is_type_continuation(next) => {
                        item.type_line = format!("{} {next}", item.type_line);
                        i + 2
                    }
                    _ => i + 1,
                }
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
            if lower.contains("damage per second") {
                item.dps = first_number(line);
                item.dps_delta = signed_delta(line);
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
                // The power's star bullet is sometimes read as `+`.
                let text = match text.strip_prefix("+ ") {
                    Some(rest) if rest.starts_with(char::is_alphabetic) => rest.to_string(),
                    _ => text,
                };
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

/// The second line of a wrapped type line: one or two plain words.
fn is_type_continuation(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    (1..=2).contains(&words.len())
        && words
            .iter()
            .all(|w| w.chars().all(|c| c.is_ascii_alphabetic() || c == '-'))
        && !line.eq_ignore_ascii_case("equipped")
}

/// OCR sometimes reads an affix's bullet icon as a short token in front of it:
/// `e: +182 Intelligence`.
fn strip_bullet_noise(line: &str) -> &str {
    match line.split_once(' ') {
        Some((first, rest))
            if first.chars().count() <= 2
                && !first.chars().any(|c| c.is_ascii_digit())
                && !matches!(first, "+" | "-" | "x" | "X")
                && starts_affix(rest.trim_start()) =>
        {
            rest.trim_start()
        }
        _ => line,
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

/// Common items show no rarity, only the type (`Wand`): the line right above
/// the item power.
fn plain_type_line(lines: &[&str]) -> Option<usize> {
    let power = lines
        .iter()
        .position(|l| l.to_ascii_lowercase().contains("item power"))?;
    let index = power.checked_sub(1)?;
    let line = lines[index];
    (line.split_whitespace().count() <= 3 && !slots_for_type(line).is_empty()).then_some(index)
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
        // `+ For each...` is a power whose star bullet OCR read as `+`.
        Some('+') | Some('-') => chars
            .find(|c| *c != ' ')
            .is_some_and(|c| c.is_ascii_digit() || c == '['),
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

/// Comparison delta in parentheses: `(-388)`, `(+1,942)`.
fn signed_delta(text: &str) -> Option<f64> {
    let (_, inner) = text.rsplit_once('(')?;
    let inner = inner.trim();
    let sign = match inner.chars().next()? {
        '+' => 1.0,
        '-' | '\u{2013}' | '\u{2212}' => -1.0,
        _ => return None,
    };
    first_number(inner).map(|v| v * sign)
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
    /// Leveling mode: better than the equipped item right now.
    Upgrade,
    /// Leveling mode: the scanned item is the one being worn.
    Equipped,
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
    /// Leveling mode: comparison with the equipped item.
    #[serde(default)]
    pub comparison: Option<String>,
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
                        || keys_match(&affix_key(&n), &affix_key(&scanned_name))
                        || name_contains(&scanned_name, &n))
            })
    }) {
        // Same item: show its real name, not the OCR's (`Raittient` for `Raiment`).
        let mut item = item;
        if let Some(name) = &b.name {
            item.name = name.clone();
        }
        let mut eval = compare(item, b);
        eval.verdict = Verdict::Keep;
        eval.summary = crate::tr!("Build unique ({})", "Único da build ({})", b.slot.label());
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
            t("Unrecognized item type", "Tipo de item não reconhecido").into()
        } else {
            t(
                "The build does not use this slot",
                "A build não usa este slot",
            )
            .into()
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
        comparison: None,
    })
}

/// Relative change from which power alone decides an upgrade.
const CLEAR_GAIN: f64 = 0.15;
/// Changes smaller than this count as equal power.
const SIMILAR: f64 = 0.03;

/// Leveling mode: the build's ideal affixes matter less than raw power, so the
/// item is judged against what is equipped (`equipped` holds the tooltips the
/// game shows for comparison; `is_equipped` when the scanned item is worn).
pub fn evaluate_leveling(
    item: ScannedItem,
    is_equipped: bool,
    equipped: &[ScannedItem],
    profile: &Profile,
) -> Evaluation {
    let mut eval = evaluate(item, profile);
    let slots = eval.item.slots();
    if slots.is_empty() {
        return eval;
    }
    if is_equipped {
        eval.verdict = Verdict::Equipped;
        eval.comparison = Some(describe_power(&eval.item));
        return eval;
    }
    // Pieces the build wants stay worth keeping whatever their power.
    let wanted = eval.verdict == Verdict::Keep;
    let settle = |eval: &mut Evaluation, verdict: Verdict, comparison: String| {
        if !(wanted && matches!(verdict, Verdict::Maybe | Verdict::Discard)) {
            eval.verdict = verdict;
        }
        eval.comparison = Some(comparison);
    };

    let same_slot: Vec<&ScannedItem> = equipped
        .iter()
        .filter(|e| e.slots().iter().any(|s| slots.contains(s)))
        .collect();
    let family = weapon_family(&eval.item.type_line);
    // With two rings (or weapons) the weaker one is the one to replace.
    let current = same_slot
        .iter()
        .filter(|e| weapon_family(&e.type_line) == family)
        .min_by_key(|e| e.item_power.unwrap_or(u32::MAX));

    let new_dps = eval.item.dps;
    let old_dps = match (new_dps, eval.item.dps_delta) {
        (Some(dps), Some(delta)) => Some((dps - delta).max(0.0)),
        _ => current.and_then(|c| c.dps),
    };
    let Some(current) = current else {
        match (new_dps, old_dps) {
            // The game's own DPS delta is enough to judge a weapon.
            (Some(new), Some(old)) if same_slot.is_empty() => {
                let verdict = power_verdict(change(new, old));
                settle(&mut eval, verdict, format!("DPS {old:.0} → {new:.0}"));
            }
            _ if !same_slot.is_empty() => settle(
                &mut eval,
                Verdict::Maybe,
                t(
                    "equipped is another weapon type: compare in game",
                    "equipado é outro tipo de arma: compare no jogo",
                )
                .into(),
            ),
            _ => settle(
                &mut eval,
                Verdict::Maybe,
                t(
                    "equipped item is not on screen to compare",
                    "item equipado não aparece na tela para comparar",
                )
                .into(),
            ),
        }
        return eval;
    };

    let power = match (new_dps, old_dps) {
        (Some(new), Some(old)) => Some((change(new, old), format!("DPS {old:.0} → {new:.0}"))),
        _ => match (eval.item.item_power, current.item_power) {
            (Some(new), Some(old)) => Some((
                change(f64::from(new), f64::from(old)),
                format!("Item Power {old} → {new}"),
            )),
            _ => None,
        },
    };
    let Some((power_change, power_text)) = power else {
        settle(
            &mut eval,
            Verdict::Maybe,
            t(
                "could not read the power of both items",
                "não consegui ler o poder dos dois itens",
            )
            .into(),
        );
        return eval;
    };

    let old_eval = evaluate((*current).clone(), profile);
    let useful = |e: &Evaluation| e.affixes.iter().filter(|a| a.priority.is_some()).count();
    let (new_useful, old_useful) = (useful(&eval), useful(&old_eval));
    let loses_power = !current.powers.is_empty() && eval.item.powers.is_empty();
    let mut comparison = crate::tr!(
        "{power_text}, useful affixes {old_useful} → {new_useful}",
        "{power_text}, afixos úteis {old_useful} → {new_useful}"
    );

    let verdict = if loses_power {
        comparison.push_str(t(", loses the legendary power", ", perde o poder lendário"));
        if power_change > -SIMILAR {
            Verdict::Maybe
        } else {
            Verdict::Discard
        }
    } else if new_useful < old_useful {
        if power_change >= CLEAR_GAIN {
            Verdict::Maybe
        } else {
            Verdict::Discard
        }
    } else if new_useful > old_useful && power_change.abs() <= SIMILAR {
        Verdict::Upgrade
    } else if new_useful > old_useful && power_change > -CLEAR_GAIN && power_change < 0.0 {
        Verdict::Maybe
    } else {
        power_verdict(power_change)
    };
    settle(&mut eval, verdict, comparison);
    eval
}

fn change(new: f64, old: f64) -> f64 {
    if old <= 0.0 {
        if new > 0.0 { 1.0 } else { 0.0 }
    } else {
        new / old - 1.0
    }
}

fn power_verdict(change: f64) -> Verdict {
    if change > SIMILAR {
        Verdict::Upgrade
    } else if change >= -SIMILAR {
        Verdict::Maybe
    } else {
        Verdict::Discard
    }
}

fn describe_power(item: &ScannedItem) -> String {
    let mut parts = Vec::new();
    if let Some(p) = item.item_power {
        parts.push(format!("Item Power {p}"));
    }
    if let Some(d) = item.dps {
        parts.push(format!("DPS {d:.0}"));
    }
    parts.join(", ")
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
            // With the planner's target value when there is one.
            a.text
                .clone()
                .or_else(|| a.description.clone())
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
    let mut summary = crate::tr!(
        "{ideal_hits}/{wanted} ideal affixes ({})",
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
        summary.push_str(&crate::tr!(" + aspect {a}", " + aspecto {a}"));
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
        comparison: None,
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
    fn power_star_read_as_plus_is_not_an_affix() {
        let item = ScannedItem::parse(&[
            "ORSIVANE",
            "Ancestral Unique Mace",
            "900 Item Power",
            "+169 Intelligence +[150 - 180]",
            "+ For each Defensive Skill not on your",
            "Action Bar, you deal 21.0% [15.0 - 25.0]% increased damage.",
        ]);
        assert_eq!(item.affixes.len(), 1);
        assert_eq!(
            item.powers,
            [
                "For each Defensive Skill not on your Action Bar, you deal 21.0% [15.0 - 25.0]% increased damage."
            ]
        );
    }

    #[test]
    fn wrapped_type_line_ga_icons_and_bullet_noise() {
        // As OCR read a Raiment of the Infinite with two greater affixes.
        let item = ScannedItem::parse(&[
            "EQUIPPED",
            "RAIITIENT OF THE",
            "INFINITE * *",
            "Ancestral Unique Chest",
            "Armor",
            "900 Item Power",
            "3,506 Armor",
            "e: +182 Intelligence +[100-121]",
            "+2,175 Maximum Life",
            "Teleport pulls Close enemies to you",
        ]);
        assert_eq!(item.name, "RAIITIENT OF THE INFINITE");
        assert_eq!(item.type_line, "Ancestral Unique Chest Armor");
        assert_eq!(item.affixes[0].text, "+182 Intelligence +[100-121]");
        assert_eq!(item.affixes.len(), 2);
        assert_eq!(item.powers, ["Teleport pulls Close enemies to you"]);
    }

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
    fn parses_common_tooltip_without_rarity() {
        let item = ScannedItem::parse(&[
            "EQUIPPED",
            "APPRENTICE'S",
            "WAND",
            "Wand",
            "10 Item Power",
            "22 Damage Per Second",
            "1-\u{2022} [15 - 231 Damage per Hit",
            "1.20 Attacks per Second (Very Fast)",
            "Sell Value: 2",
            "Durability: 100/100",
        ]);
        assert_eq!(item.name, "APPRENTICE'S WAND");
        assert_eq!(item.type_line, "Wand");
        assert_eq!(item.item_power, Some(10));
        assert!(item.affixes.is_empty());
        assert!(item.slots().contains(&Slot::MainHand));
    }

    fn empty_profile() -> Profile {
        Profile {
            name: String::new(),
            level: 70,
            items: Vec::new(),
            skill_bar: Vec::new(),
            enchantments: Vec::new(),
            skill_steps: Vec::new(),
            paragon_steps: Vec::new(),
            mercenary: None,
            war_plans: Vec::new(),
        }
    }

    fn gear(kind: &str, power: u32, dps: Option<&str>, extra: &[&str]) -> ScannedItem {
        let mut lines = vec![
            "NAME".to_string(),
            kind.into(),
            format!("{power} Item Power"),
        ];
        lines.extend(dps.map(|d| format!("{d} Damage Per Second")));
        lines.extend(extra.iter().map(|l| l.to_string()));
        ScannedItem::parse(&lines)
    }

    #[test]
    fn reads_dps_and_delta() {
        let item = ScannedItem::parse(RARE_SWORD);
        assert_eq!(item.dps, Some(1942.0));
        assert_eq!(item.dps_delta, Some(-388.0));
    }

    #[test]
    fn leveling_compares_with_equipped() {
        let p = empty_profile();
        let verdict =
            |new: ScannedItem, old: &[ScannedItem]| evaluate_leveling(new, false, old, &p).verdict;
        let wand = gear("Wand", 10, Some("22"), &[]);
        let better = gear("Magic Wand", 12, Some("40"), &[]);
        assert_eq!(
            verdict(better.clone(), std::slice::from_ref(&wand)),
            Verdict::Upgrade
        );
        assert_eq!(verdict(wand.clone(), &[better]), Verdict::Discard);
        // Only the game's delta is on screen.
        assert_eq!(
            verdict(gear("Magic Wand", 12, Some("40 (+18)"), &[]), &[]),
            Verdict::Upgrade
        );
        // Nothing to compare with.
        assert_eq!(verdict(wand.clone(), &[]), Verdict::Maybe);
        // Other weapon type.
        let staff = gear("Two-Handed Staff", 10, Some("30"), &[]);
        assert_eq!(verdict(wand.clone(), &[staff]), Verdict::Maybe);
        // The weaker ring is the one replaced.
        let rings = [
            gear("Rare Ring", 50, None, &[]),
            gear("Ring", 20, None, &[]),
        ];
        assert_eq!(
            verdict(gear("Magic Ring", 30, None, &[]), &rings),
            Verdict::Upgrade
        );
        // Losing a legendary power needs a human decision.
        let legendary = gear("Legendary Helm", 20, None, &["Your skills hit harder."]);
        assert_eq!(
            verdict(gear("Rare Helm", 40, None, &[]), &[legendary]),
            Verdict::Maybe
        );
        assert_eq!(
            evaluate_leveling(wand, true, &[], &p).verdict,
            Verdict::Equipped
        );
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
