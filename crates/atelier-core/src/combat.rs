use crate::campaign::{apply_hp_delta, extract_actor_hp};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamagePartSpec {
    pub formula: String,
    #[serde(default)]
    pub damage_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamagePacket {
    pub amount: i64,
    #[serde(default)]
    pub damage_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingSaveEffect {
    pub action_name: String,
    pub save_ability: String,
    #[serde(default)]
    pub save_half_on_success: bool,
    #[serde(default)]
    pub damage_packets: Vec<DamagePacket>,
    #[serde(default)]
    pub healing_amount: i64,
    #[serde(default)]
    pub concentration_check: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeathSaveResult {
    pub natural_roll: Option<i32>,
    pub total: i32,
    pub successes: i64,
    pub failures: i64,
    pub regained_hp: bool,
    pub stabilized: bool,
    pub dead: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HitDieRecoveryResult {
    pub rolled_total: i64,
    pub actual_healed: i64,
    pub new_hp: i64,
    pub max_hp: i64,
    pub hit_dice_remaining: i64,
    pub death_saves_cleared: bool,
}

pub const DAMAGE_TYPES: &[(&str, &str)] = &[
    ("acid", "Acid"),
    ("bludgeoning", "Bludgeoning"),
    ("cold", "Cold"),
    ("fire", "Fire"),
    ("force", "Force"),
    ("lightning", "Lightning"),
    ("necrotic", "Necrotic"),
    ("piercing", "Piercing"),
    ("poison", "Poison"),
    ("psychic", "Psychic"),
    ("radiant", "Radiant"),
    ("slashing", "Slashing"),
    ("thunder", "Thunder"),
];

pub const SAVE_ABILITIES: &[(&str, &str)] = &[
    ("str", "STR"),
    ("dex", "DEX"),
    ("con", "CON"),
    ("int", "INT"),
    ("wis", "WIS"),
    ("cha", "CHA"),
];

pub fn damage_type_label(raw: &str) -> String {
    let norm = raw.trim().to_ascii_lowercase();
    if norm.is_empty() {
        return String::from("Untyped");
    }
    DAMAGE_TYPES
        .iter()
        .find(|(id, _)| *id == norm)
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| raw.trim().to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalActionRef {
    pub id: i64,
    pub entity_type_id: i64,
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn default_per_level_step() -> u8 {
    1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpcastMode {
    PerSlotLevel,
    AtSlotLevel,
    CharacterLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpcastTarget {
    Damage {
        #[serde(default)]
        part_index: usize,
    },
    Healing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpcastLevelStep {
    #[serde(alias = "level", alias = "character_level")]
    pub slot_level: u8,
    pub formula: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellUpcastScaling {
    pub mode: UpcastMode,
    pub target: UpcastTarget,
    #[serde(default = "default_per_level_step")]
    pub per_level_step: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<UpcastLevelStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetAction {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub activation: String,
    #[serde(default)]
    pub range: String,
    #[serde(default)]
    pub attack_bonus: Option<i32>,
    #[serde(default)]
    pub attack_type: Option<String>,
    #[serde(default)]
    pub save_ability: Option<String>,
    #[serde(default)]
    pub save_dc: Option<i32>,
    #[serde(default)]
    pub save_half_on_success: bool,
    #[serde(default)]
    pub damage_parts: Vec<DamagePartSpec>,
    #[serde(default)]
    pub healing_formula: Option<String>,
    #[serde(default)]
    pub uses_max: Option<i32>,
    #[serde(default)]
    pub uses_remaining: Option<i32>,
    #[serde(default)]
    pub recharge: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_array_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_ref: Option<ExternalActionRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spell_level: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared: Option<bool>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub ritual: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub concentration: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upcast_scaling: Vec<SpellUpcastScaling>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upcast_note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_ability: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_bonus_misc: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage_bonus_misc: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_item_id: Option<String>,
}

/// Normalizes a saving throw ability string (code or full name) to lowercase 3-letter form.
pub fn normalize_save_ability(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "str" | "strength" => Some("str"),
        "dex" | "dexterity" => Some("dex"),
        "con" | "constitution" => Some("con"),
        "int" | "intelligence" => Some("int"),
        "wis" | "wisdom" => Some("wis"),
        "cha" | "charisma" => Some("cha"),
        _ => None,
    }
}

/// Normalizes an activation / casting time string to canonical Title Case labels matching D&D Beyond.
pub fn normalize_activation(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "action" | "1 action" => String::from("Action"),
        "bonus_action" | "bonus action" | "1 bonus action" => String::from("Bonus Action"),
        "reaction" | "1 reaction" => String::from("Reaction"),
        "passive" => String::from("Passive"),
        "no action" | "no_action" | "none" => String::from("No Action"),
        "feature" => String::from("Feature"),
        "trait" => String::from("Trait"),
        "feat" => String::from("Feat"),
        "1 minute" | "minute" => String::from("1 Minute"),
        "10 minutes" => String::from("10 Minutes"),
        "1 hour" | "hour" => String::from("1 Hour"),
        "8 hours" => String::from("8 Hours"),
        "12 hours" => String::from("12 Hours"),
        "24 hours" => String::from("24 Hours"),
        "legendary" | "legendary_action" | "legendary action" => String::from("Legendary Action"),
        _ => trimmed.to_string(),
    }
}

/// Normalizes a recharge / reset frequency string to canonical labels matching D&D Beyond and rests.
pub fn normalize_recharge(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let stripped = lower.strip_prefix("recharge ").map(str::trim).unwrap_or(&lower);
    let canonical = match stripped {
        "short_rest" | "short rest" | "after a short rest" => "Short Rest",
        "long_rest" | "long rest" | "after a long rest" => "Long Rest",
        "short_or_long_rest"
        | "short or long rest"
        | "after a short or long rest"
        | "short/long rest" => "Short or Long Rest",
        "dawn" | "at dawn" => "Dawn",
        "day" | "daily" | "1/day" | "per day" | "each day" => "Daily",
        "turn" | "per turn" => "Turn",
        "none" => "None",
        "5-6" | "5–6" => "5-6",
        "4-6" | "4–6" => "4-6",
        "6" => "6",
        _ => {
            if let Some(rest) = trimmed
                .strip_prefix("Recharge ")
                .or_else(|| trimmed.strip_prefix("recharge "))
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(rest.to_string());
            }
            return Some(trimmed.to_string());
        }
    };
    Some(canonical.to_string())
}

/// Parses a non-negative integer use count from JSON integers or leading numeric tokens in strings,
/// rejecting duration expressions such as `"10 days"` or `"1 hour"`.
pub fn parse_uses_value(val: &Value) -> Option<i32> {
    match val {
        Value::Number(n) => n.as_i64().filter(|&v| v > 0 && v <= i32::MAX as i64).map(|v| v as i32),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return None;
            }
            let lower = trimmed.to_ascii_lowercase();
            if [
                "day", "days", "hour", "hours", "minute", "minutes", "round", "rounds", "week",
                "weeks", "month", "months", "year", "years",
            ]
            .iter()
            .any(|unit| lower.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w == *unit))
            {
                return None;
            }
            let first = lower.split_whitespace().next()?;
            let parsed = first.parse::<i32>().ok().or(match first {
                "one" => Some(1),
                "two" => Some(2),
                "three" => Some(3),
                "four" => Some(4),
                "five" => Some(5),
                "six" => Some(6),
                "seven" => Some(7),
                "eight" => Some(8),
                "nine" => Some(9),
                "ten" => Some(10),
                _ => None,
            })?;
            (parsed > 0).then_some(parsed)
        }
        _ => None,
    }
}

/// Parses standard higher-level spell text into structured `PerSlotLevel` scaling plus an optional note.
pub fn parse_higher_levels_text(
    raw: &str,
    has_damage: bool,
    has_healing: bool,
) -> (Vec<SpellUpcastScaling>, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (Vec::new(), None);
    }
    let lower = trimmed.to_ascii_lowercase();
    let mut scaling = Vec::new();
    let is_per_slot = lower.contains("for each slot level")
        || lower.contains("each spell slot level")
        || lower.contains("per slot level")
        || lower.contains("every two slot levels")
        || lower.contains("every 2 slot levels");
    if is_per_slot {
        let per_level_step = if lower.contains("every two slot levels")
            || lower.contains("every 2 slot levels")
        {
            2u8
        } else {
            1u8
        };
        if let Some(formula) = extract_first_dice_formula(&lower) {
            let target = if (has_healing && !has_damage)
                || (lower.contains("healing") && !lower.contains("damage"))
            {
                UpcastTarget::Healing
            } else {
                UpcastTarget::Damage { part_index: 0 }
            };
            scaling.push(SpellUpcastScaling {
                mode: UpcastMode::PerSlotLevel,
                target,
                per_level_step,
                formula: Some(formula),
                steps: Vec::new(),
            });
        }
    }
    (scaling, Some(trimmed.to_string()))
}

fn extract_all_dice_terms(text: &str) -> Vec<SimpleDiceTerm> {
    let bytes = text.as_bytes();
    let mut terms = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'd' || bytes[i] == b'D') {
                let d_pos = i;
                i += 1;
                let sides_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i > sides_start {
                    if let (Ok(dice_count), Ok(die_sides)) = (
                        text[start..d_pos].parse::<u32>(),
                        text[sides_start..i].parse::<u32>(),
                    ) {
                        if dice_count > 0 && die_sides > 0 {
                            terms.push(SimpleDiceTerm {
                                dice_count,
                                die_sides: Some(die_sides),
                                flat: 0,
                            });
                        }
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    terms
}

fn parse_preceding_tier_level(prefix: &str) -> Option<u8> {
    let mut s = prefix.trim_end();
    let lower = s.to_ascii_lowercase();
    if lower.ends_with("level") {
        s = s[..s.len() - 5].trim_end();
    }
    let lower = s.to_ascii_lowercase();
    for suffix in ["th", "st", "nd", "rd"] {
        if lower.ends_with(suffix) {
            s = s[..s.len() - 2].trim_end();
            break;
        }
    }
    let digit_start = s
        .rfind(|c: char| !c.is_ascii_digit())
        .map(|idx| idx + 1)
        .unwrap_or(0);
    let num_str = &s[digit_start..];
    let lvl = num_str.parse::<u8>().ok()?;
    (2..=20).contains(&lvl).then_some(lvl)
}

/// Parses 2014/2024 cantrip tier progression notes into additive `UpcastMode::CharacterLevel` rules.
pub fn parse_cantrip_scaling_text(
    note: &str,
    damage_parts: &[DamagePartSpec],
) -> Vec<SpellUpcastScaling> {
    if damage_parts.is_empty() || !note.to_ascii_lowercase().contains("level") {
        return Vec::new();
    }
    let mut tiers: Vec<(u8, Vec<SimpleDiceTerm>)> = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel_open) = note[cursor..].find('(') {
        let open_pos = cursor + rel_open;
        let Some(rel_close) = note[open_pos + 1..].find(')') else {
            break;
        };
        let close_pos = open_pos + 1 + rel_close;
        if let Some(lvl) = parse_preceding_tier_level(&note[..open_pos]) {
            let dice = extract_all_dice_terms(&note[open_pos + 1..close_pos]);
            if !dice.is_empty() {
                tiers.push((lvl, dice));
            }
        }
        cursor = close_pos + 1;
    }
    if tiers.is_empty() {
        return Vec::new();
    }

    let mut rules = Vec::new();
    for (part_idx, part) in damage_parts.iter().enumerate() {
        let Some(base) = parse_simple_dice_term(&part.formula) else {
            continue;
        };
        let (Some(base_sides), true) = (base.die_sides, base.dice_count > 0) else {
            continue;
        };
        let mut steps: Vec<UpcastLevelStep> = Vec::new();
        for (lvl, tier_dice) in &tiers {
            let picked = tier_dice
                .get(part_idx)
                .filter(|t| t.die_sides == Some(base_sides))
                .or_else(|| tier_dice.iter().find(|t| t.die_sides == Some(base_sides)));
            if let Some(tier_term) = picked {
                if tier_term.dice_count > base.dice_count {
                    steps.push(UpcastLevelStep {
                        slot_level: *lvl,
                        formula: format!("{}d{base_sides}", tier_term.dice_count - base.dice_count),
                    });
                }
            }
        }
        steps.sort_by_key(|s| s.slot_level);
        steps.dedup_by_key(|s| s.slot_level);
        if !steps.is_empty() {
            rules.push(SpellUpcastScaling {
                mode: UpcastMode::CharacterLevel,
                target: UpcastTarget::Damage {
                    part_index: part_idx,
                },
                per_level_step: 1,
                formula: None,
                steps,
            });
        }
    }
    rules
}

fn extract_first_dice_formula(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'd' || bytes[i] == b'D') {
                let d_pos = i;
                i += 1;
                let sides_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i > sides_start {
                    let count_str = &text[start..d_pos];
                    let sides_str = &text[sides_start..i];
                    if count_str.parse::<u32>().is_ok_and(|n| n > 0)
                        && sides_str.parse::<u32>().is_ok_and(|n| n > 0)
                    {
                        return Some(format!("{count_str}d{sides_str}"));
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn sheet_ability_mod(
    sheet: &Map<String, Value>,
    derived: &Map<String, Value>,
    ability: &str,
) -> i32 {
    let mod_key = format!("{ability}_mod");
    if let Some(m) = derived
        .get(&mod_key)
        .or_else(|| sheet.get(&mod_key))
        .and_then(value_as_i32)
    {
        return m;
    }
    let score = sheet.get(ability).and_then(value_as_i32).unwrap_or(10);
    (score - 10).div_euclid(2)
}

fn sheet_prof_bonus(sheet: &Map<String, Value>, derived: &Map<String, Value>) -> i32 {
    if let Some(p) = derived
        .get("proficiency_bonus")
        .or_else(|| sheet.get("proficiency_bonus"))
        .and_then(value_as_i32)
    {
        return p;
    }
    let lvl = sheet.get("level").and_then(value_as_i32).unwrap_or(1).clamp(1, 20);
    2 + (lvl - 1) / 4
}

fn sheet_spell_mod(sheet: &Map<String, Value>, derived: &Map<String, Value>) -> i32 {
    let attr = sheet
        .get("spellcasting_ability")
        .and_then(Value::as_str)
        .and_then(normalize_save_ability)
        .unwrap_or("int");
    sheet_ability_mod(sheet, derived, attr)
}

/// Resolves symbolic ability/proficiency tokens (`str_mod`, `dex_mod`, `finesse_mod`, `spell_mod`,
/// `prof_bonus`, and legacy prose `"spellcasting ability modifier"`) against live sheet values.
pub fn resolve_formula_tokens(
    formula: &str,
    sheet: &Map<String, Value>,
    derived: &Map<String, Value>,
) -> String {
    let trimmed = formula.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let str_m = sheet_ability_mod(sheet, derived, "str");
    let dex_m = sheet_ability_mod(sheet, derived, "dex");
    let con_m = sheet_ability_mod(sheet, derived, "con");
    let int_m = sheet_ability_mod(sheet, derived, "int");
    let wis_m = sheet_ability_mod(sheet, derived, "wis");
    let cha_m = sheet_ability_mod(sheet, derived, "cha");
    let finesse_m = str_m.max(dex_m);
    let spell_m = sheet_spell_mod(sheet, derived);
    let prof = sheet_prof_bonus(sheet, derived);

    let mut lower = trimmed.to_ascii_lowercase();
    let has_token = [
        "spellcasting ability modifier",
        "spell_mod",
        "finesse_mod",
        "str_mod",
        "dex_mod",
        "con_mod",
        "int_mod",
        "wis_mod",
        "cha_mod",
        "prof_bonus",
    ]
    .iter()
    .any(|tok| lower.contains(tok));
    if !has_token {
        return trimmed.to_string();
    }

    for (phrase, val) in [
        ("your spellcasting ability modifier", spell_m),
        ("spellcasting ability modifier", spell_m),
        ("finesse_mod", finesse_m),
        ("spell_mod", spell_m),
        ("str_mod", str_m),
        ("dex_mod", dex_m),
        ("con_mod", con_m),
        ("int_mod", int_m),
        ("wis_mod", wis_m),
        ("cha_mod", cha_m),
        ("prof_bonus", prof),
    ] {
        if lower.contains(phrase) {
            lower = lower.replace(phrase, &val.to_string());
        }
    }

    cleanup_signed_arithmetic(&lower)
}

fn cleanup_signed_arithmetic(expr: &str) -> String {
    let mut s = expr.replace("+ -", "- ").replace("+-", "-").replace("- -", "+ ").replace("--", "+");
    // Fold trailing "+ 0" / "- 0" cleanly while keeping standalone "0".
    while let Some(pos) = s.find("+ 0") {
        let after = pos + 3;
        let next_is_digit = s.as_bytes().get(after).is_some_and(u8::is_ascii_digit);
        if next_is_digit {
            break;
        }
        s.replace_range(pos..after, "");
    }
    while let Some(pos) = s.find("+0") {
        let after = pos + 2;
        let next_is_digit = s.as_bytes().get(after).is_some_and(u8::is_ascii_digit);
        if next_is_digit {
            break;
        }
        s.replace_range(pos..after, "");
    }
    while let Some(pos) = s.find("- 0") {
        let after = pos + 3;
        let next_is_digit = s.as_bytes().get(after).is_some_and(u8::is_ascii_digit);
        if next_is_digit {
            break;
        }
        s.replace_range(pos..after, "");
    }
    let compact: String = s.split_whitespace().collect();
    if compact.is_empty() {
        String::from("0")
    } else if let Some(rest) = compact.strip_prefix('+') {
        rest.to_string()
    } else {
        compact
    }
}

pub fn is_active_activation(activation: &str) -> bool {
    let norm = activation.trim().to_ascii_lowercase();
    !norm.is_empty()
        && !matches!(
            norm.as_str(),
            "passive" | "none" | "no action" | "feature" | "trait" | "feat"
        )
}

impl SheetAction {
    /// Enforces mutual exclusion: an action with an attack modifier cannot also carry a saving throw,
    /// and a saving-throw action cannot carry an attack modifier.
    pub fn normalize_resolution(&mut self) {
        if self.attack_bonus.is_some() {
            self.save_ability = None;
            self.save_dc = None;
            self.save_half_on_success = false;
        } else if self
            .save_ability
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        {
            self.attack_bonus = None;
            self.attack_type = None;
        }
    }

    /// Returns true when this action can be actively used, cast, or attacked with.
    pub fn is_active_ability(&self) -> bool {
        let cat = self.category.trim().to_ascii_lowercase();
        if matches!(
            cat.as_str(),
            "spell"
                | "attack"
                | "action"
                | "bonus_action"
                | "reaction"
                | "legendary_action"
                | "lair_action"
        ) {
            return true;
        }
        if matches!(
            self.source_array_key.as_deref(),
            Some(
                "sheet_spells"
                    | "sheet_attacks"
                    | "actions"
                    | "bonus_actions"
                    | "reactions"
                    | "legendary_actions"
                    | "lair_actions"
            )
        ) {
            return true;
        }
        if self.id.starts_with("custom:") {
            return true;
        }
        if self.attack_bonus.is_some()
            || self
                .attack_type
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            || self
                .save_ability
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            || !self.damage_parts.is_empty()
            || self
                .healing_formula
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            || self.uses_max.is_some_and(|n| n > 0)
        {
            return true;
        }
        is_active_activation(&self.activation)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefenseProfile {
    pub resistances: Vec<String>,
    pub vulnerabilities: Vec<String>,
    pub immunities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageResolution {
    pub raw_total: i64,
    pub effective_total: i64,
    pub temp_hp_absorbed: i64,
    pub hp_damage: i64,
    pub new_hp: i64,
    pub max_hp: i64,
    pub new_temp_hp: i64,
    pub breakdown: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealingResolution {
    pub raw_amount: i64,
    pub actual_healed: i64,
    pub new_hp: i64,
    pub max_hp: i64,
}

fn normalize_damage_type_list(val: Option<&Value>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(val) = val else {
        return out;
    };
    let push_item = |raw: &str, dest: &mut Vec<String>| {
        for part in raw.split([',', ';']) {
            let norm = part.trim().to_ascii_lowercase();
            if !norm.is_empty() && !dest.contains(&norm) {
                dest.push(norm);
            }
        }
    };
    if let Some(arr) = val.as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                push_item(s, &mut out);
            }
        }
    } else if let Some(s) = val.as_str() {
        push_item(s, &mut out);
    }
    out
}

pub fn extract_defense_profile(sheet_json: &str) -> DefenseProfile {
    let Ok(obj) = serde_json::from_str::<Map<String, Value>>(sheet_json) else {
        return DefenseProfile::default();
    };
    let mut profile = DefenseProfile {
        resistances: normalize_damage_type_list(obj.get("damage_resistances")),
        vulnerabilities: normalize_damage_type_list(obj.get("damage_vulnerabilities")),
        immunities: normalize_damage_type_list(obj.get("damage_immunities")),
    };
    for item in crate::inventory::extract_inventory(sheet_json) {
        if !item.is_active_effect() {
            continue;
        }
        for dt in &item.damage_resistances {
            let norm = dt.trim().to_ascii_lowercase();
            if !norm.is_empty() && !profile.resistances.contains(&norm) {
                profile.resistances.push(norm);
            }
        }
        for dt in &item.damage_immunities {
            let norm = dt.trim().to_ascii_lowercase();
            if !norm.is_empty() && !profile.immunities.contains(&norm) {
                profile.immunities.push(norm);
            }
        }
    }
    profile
}

pub fn set_defense_profile(sheet_json: &str, profile: &DefenseProfile) -> Option<String> {
    let mut obj = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let to_arr = |items: &[String]| {
        Value::Array(
            items
                .iter()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .into_iter()
                .fold(Vec::<String>::new(), |mut acc, s| {
                    if !acc.contains(&s) {
                        acc.push(s);
                    }
                    acc
                })
                .into_iter()
                .map(Value::String)
                .collect(),
        )
    };
    obj.insert(
        String::from("damage_resistances"),
        to_arr(&profile.resistances),
    );
    obj.insert(
        String::from("damage_vulnerabilities"),
        to_arr(&profile.vulnerabilities),
    );
    obj.insert(
        String::from("damage_immunities"),
        to_arr(&profile.immunities),
    );
    serde_json::to_string(&obj).ok()
}

pub fn resolve_damage_against_sheet(
    sheet_json: &str,
    packets: &[DamagePacket],
    half_from_save: bool,
) -> Option<(String, DamageResolution)> {
    let (old_hp, _, old_temp) = extract_actor_hp(sheet_json)?;
    let defenses = extract_defense_profile(sheet_json);
    let mut raw_total = 0i64;
    let mut effective_total = 0i64;
    let mut breakdown = Vec::new();

    for pkt in packets {
        let mut amt = pkt.amount.max(0);
        raw_total = raw_total.saturating_add(amt);
        let dtype = pkt.damage_type.trim().to_ascii_lowercase();
        let dtype_display = damage_type_label(&dtype);
        let mut tags = Vec::new();
        if half_from_save {
            amt /= 2;
            tags.push("save half");
        }
        let is_immune = !dtype.is_empty() && defenses.immunities.iter().any(|d| d == &dtype);
        let is_res = !dtype.is_empty() && defenses.resistances.iter().any(|d| d == &dtype);
        let is_vuln = !dtype.is_empty() && defenses.vulnerabilities.iter().any(|d| d == &dtype);
        if is_immune {
            amt = 0;
            tags.push("immune");
        } else if is_res && is_vuln {
            tags.push("res+vuln");
        } else if is_res {
            amt /= 2;
            tags.push("resisted");
        } else if is_vuln {
            amt = amt.saturating_mul(2);
            tags.push("vulnerable");
        }
        effective_total = effective_total.saturating_add(amt);
        if tags.is_empty() {
            breakdown.push(format!("{amt} {dtype_display}"));
        } else {
            breakdown.push(format!("{amt} {dtype_display} ({})", tags.join(", ")));
        }
    }

    let (updated_json, new_hp, max_hp, new_temp_hp) =
        apply_hp_delta(sheet_json, -effective_total)?;
    let temp_hp_absorbed = (old_temp - new_temp_hp).max(0);
    let hp_damage = (old_hp - new_hp).max(0);
    Some((
        updated_json,
        DamageResolution {
            raw_total,
            effective_total,
            temp_hp_absorbed,
            hp_damage,
            new_hp,
            max_hp,
            new_temp_hp,
            breakdown,
        },
    ))
}

pub fn resolve_healing_against_sheet(
    sheet_json: &str,
    amount: i64,
) -> Option<(String, HealingResolution)> {
    let raw_amount = amount.max(0);
    let (old_hp, _, _) = extract_actor_hp(sheet_json)?;
    let (updated_json, new_hp, max_hp, _) = apply_hp_delta(sheet_json, raw_amount)?;
    Some((
        updated_json,
        HealingResolution {
            raw_amount,
            actual_healed: (new_hp - old_hp).max(0),
            new_hp,
            max_hp,
        },
    ))
}

pub fn double_damage_dice_formula(formula: &str) -> String {
    let bytes = formula.as_bytes();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i] as char).is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'd' || bytes[i] == b'D') {
                let is_boundary = start == 0 || !(bytes[start - 1] as char).is_ascii_alphanumeric();
                let next_is_digit = i + 1 < bytes.len() && (bytes[i + 1] as char).is_ascii_digit();
                if is_boundary && next_is_digit {
                    let count: usize = formula[start..i].parse().unwrap_or(1);
                    out.push_str(&(count.saturating_mul(2)).to_string());
                    out.push('d');
                    i += 1;
                    continue;
                }
            }
            out.push_str(&formula[start..i]);
        } else if (ch == 'd' || ch == 'D')
            && (i == 0 || !(bytes[i - 1] as char).is_ascii_alphanumeric())
            && i + 1 < bytes.len()
            && (bytes[i + 1] as char).is_ascii_digit()
        {
            out.push_str("2d");
            i += 1;
        } else {
            out.push(ch);
            i += 1;
        }
    }
    out
}

pub fn extract_actor_ac(sheet: &Map<String, Value>, derived: &Map<String, Value>) -> Option<i32> {
    let as_i32 = |v: &Value| v.as_i64().map(|n| n as i32);
    derived
        .get("effective_ac")
        .or_else(|| derived.get("ac_total"))
        .or_else(|| derived.get("ac"))
        .and_then(as_i32)
        .or_else(|| {
            sheet
                .get("effective_ac")
                .or_else(|| sheet.get("ac_total"))
                .or_else(|| sheet.get("ac"))
                .and_then(as_i32)
        })
}

fn value_as_i32(v: &Value) -> Option<i32> {
    v.as_i64()
        .or_else(|| v.as_f64().map(|f| f.round() as i64))
        .map(|n| n as i32)
}

fn str_field(obj: &Map<String, Value>, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn apply_flat_bonus_to_formula(formula: &str, bonus: i64) -> String {
    if bonus == 0 {
        return formula.to_string();
    }
    if let Some(mut term) = parse_simple_dice_term(formula) {
        term.flat = term.flat.saturating_add(bonus);
        return format_simple_dice_term(term);
    }
    let appended = if bonus > 0 {
        format!("{formula}+{bonus}")
    } else {
        format!("{formula}{bonus}")
    };
    cleanup_signed_arithmetic(&appended)
}

fn strip_legacy_magic_damage_suffix(raw_formula: &str, magic_bonus: i32) -> &str {
    if magic_bonus > 0 {
        let suffix = format!(" + {magic_bonus}");
        if let Some(stripped) = raw_formula.strip_suffix(&suffix) {
            return stripped;
        }
        let compact = format!("+{magic_bonus}");
        if let Some(stripped) = raw_formula.strip_suffix(&compact) {
            return stripped;
        }
    } else if magic_bonus < 0 {
        let abs = magic_bonus.unsigned_abs();
        let suffix = format!(" - {abs}");
        if let Some(stripped) = raw_formula.strip_suffix(&suffix) {
            return stripped;
        }
        let compact = format!("-{abs}");
        if let Some(stripped) = raw_formula.strip_suffix(&compact) {
            return stripped;
        }
    }
    raw_formula
}

struct InventoryBonusState {
    items: Vec<crate::inventory::InventoryItem>,
    active_spell_attack: i32,
    active_spell_save_dc: i32,
}

impl InventoryBonusState {
    fn from_sheet(sheet: &Map<String, Value>) -> Self {
        let items: Vec<crate::inventory::InventoryItem> = sheet
            .get("sheet_inventory")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        serde_json::from_value::<crate::inventory::InventoryItem>(v.clone()).ok()
                    })
                    .filter(|i| !i.name.trim().is_empty() && i.quantity > 0)
                    .collect()
            })
            .unwrap_or_default();
        let mut active_spell_attack = 0i64;
        let mut active_spell_save_dc = 0i64;
        for item in &items {
            if item.is_active_effect() {
                active_spell_attack = active_spell_attack.saturating_add(item.bonuses.spell_attack);
                active_spell_save_dc =
                    active_spell_save_dc.saturating_add(item.bonuses.spell_save_dc);
            }
        }
        Self {
            items,
            active_spell_attack: active_spell_attack as i32,
            active_spell_save_dc: active_spell_save_dc as i32,
        }
    }

    fn linked_item_active(&self, action_id: &str, source_item_id: Option<&str>) -> Option<bool> {
        if let Some(sid) = source_item_id {
            let mut matched = false;
            let mut active = false;
            for item in &self.items {
                if item.id == sid {
                    matched = true;
                    if item.is_active_effect() {
                        active = true;
                        break;
                    }
                }
            }
            if matched {
                return Some(active);
            }
        }
        let mut matched_ref = false;
        let mut ref_active = false;
        for item in &self.items {
            if item.compendium_ref.as_deref() == Some(action_id) {
                matched_ref = true;
                if item.is_active_effect() {
                    ref_active = true;
                    break;
                }
            }
        }
        if matched_ref {
            return Some(ref_active);
        }
        if let Some(suffix) = action_id.strip_prefix("ddb_atk_") {
            let ddb_item_id = format!("ddb_item_{suffix}");
            let mut matched_ddb = false;
            let mut ddb_active = false;
            for item in &self.items {
                if item.id == ddb_item_id {
                    matched_ddb = true;
                    if item.is_active_effect() {
                        ddb_active = true;
                        break;
                    }
                }
            }
            if matched_ddb {
                return Some(ddb_active);
            }
        }
        None
    }
}

fn parse_action_entry(
    val: &Value,
    default_category: &str,
    array_key: &str,
    index: usize,
    derived: &Map<String, Value>,
    sheet: &Map<String, Value>,
    inv_state: &InventoryBonusState,
) -> Option<SheetAction> {
    let obj = val.as_object()?;
    let name = str_field(obj, "name")?;
    let category = str_field(obj, "category")
        .or_else(|| str_field(obj, "kind"))
        .unwrap_or_else(|| default_category.to_string());
    let id = str_field(obj, "id").unwrap_or_else(|| {
        format!(
            "{}:{}:{index}",
            array_key,
            name.to_ascii_lowercase().replace(' ', "_")
        )
    });
    let activation = str_field(obj, "activation")
        .or_else(|| str_field(obj, "casting_time"))
        .map(|s| normalize_activation(&s))
        .unwrap_or_default();
    let range = str_field(obj, "range")
        .or_else(|| str_field(obj, "reach_or_range"))
        .unwrap_or_default();
    let attack_type = str_field(obj, "attack_type");
    let attack_ability = str_field(obj, "attack_ability").map(|s| s.to_ascii_lowercase());
    let attack_bonus_misc = obj.get("attack_bonus_misc").and_then(value_as_i32);
    let damage_bonus_misc = obj.get("damage_bonus_misc").and_then(value_as_i32);
    let source_item_id = str_field(obj, "source_item_id");
    let is_spell_entry = array_key == "sheet_spells" || category.eq_ignore_ascii_case("spell");
    let item_link = inv_state.linked_item_active(&id, source_item_id.as_deref());
    let item_bonuses_active = item_link.unwrap_or(true);
    let effective_atk_misc = if item_bonuses_active {
        attack_bonus_misc.unwrap_or(0)
    } else {
        0
    };
    let raw_attack_bonus = obj.get("attack_bonus").and_then(value_as_i32);
    let mut attack_bonus = raw_attack_bonus;
    if let Some(base) = raw_attack_bonus {
        let mut total = base + effective_atk_misc;
        if is_spell_entry
            && attack_type
                .as_deref()
                .is_none_or(|t| t.to_ascii_lowercase().contains("spell"))
        {
            total += inv_state.active_spell_attack;
        }
        attack_bonus = Some(total);
    } else if let Some(ab) = attack_ability.as_deref() {
        let prof = sheet_prof_bonus(sheet, derived);
        let mod_val = match ab {
            "finesse" => sheet_ability_mod(sheet, derived, "str")
                .max(sheet_ability_mod(sheet, derived, "dex")),
            "dex" => sheet_ability_mod(sheet, derived, "dex"),
            "str" => sheet_ability_mod(sheet, derived, "str"),
            "spell" => sheet_spell_mod(sheet, derived),
            other => sheet_ability_mod(sheet, derived, other),
        };
        attack_bonus = Some(mod_val + prof + effective_atk_misc);
    } else if let Some(atype) = attack_type.as_deref() {
        let lower = atype.to_ascii_lowercase();
        let key = if lower.contains("spell") {
            Some("spell_attack_bonus")
        } else if lower.contains("ranged") {
            Some("ranged_attack_bonus")
        } else if lower.contains("melee") {
            Some("melee_attack_bonus")
        } else {
            None
        };
        if let Some(k) = key {
            attack_bonus = derived
                .get(k)
                .or_else(|| sheet.get(k))
                .and_then(value_as_i32)
                .map(|b| b + effective_atk_misc);
        }
    }
    let save_ability = str_field(obj, "save_ability").map(|raw| {
        normalize_save_ability(&raw)
            .map(str::to_string)
            .unwrap_or(raw)
    });
    let raw_save_dc = obj.get("save_dc").and_then(value_as_i32);
    let mut save_dc = raw_save_dc;
    if let Some(base) = raw_save_dc {
        if is_spell_entry && save_ability.is_some() {
            save_dc = Some(base + inv_state.active_spell_save_dc);
        }
    } else if save_ability.is_some() {
        save_dc = derived
            .get("spell_save_dc")
            .or_else(|| derived.get("spell_dc"))
            .or_else(|| derived.get("class_dc"))
            .or_else(|| sheet.get("spell_save_dc"))
            .or_else(|| sheet.get("spell_dc"))
            .or_else(|| sheet.get("class_dc"))
            .and_then(value_as_i32);
    }
    let save_half_on_success = obj
        .get("save_half_on_success")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let mut damage_parts = Vec::new();
    if let Some(parts) = obj.get("damage_parts").and_then(Value::as_array) {
        for (part_idx, part) in parts.iter().enumerate() {
            if let Some(pobj) = part.as_object() {
                if let Some(raw_formula) = str_field(pobj, "formula") {
                    let mut formula = if part_idx == 0
                        && damage_bonus_misc.is_none()
                        && item_link == Some(false)
                    {
                        let stripped = attack_bonus_misc
                            .filter(|&m| m != 0)
                            .map(|m| strip_legacy_magic_damage_suffix(&raw_formula, m))
                            .unwrap_or(raw_formula.as_str());
                        resolve_formula_tokens(stripped, sheet, derived)
                    } else {
                        resolve_formula_tokens(&raw_formula, sheet, derived)
                    };
                    if part_idx == 0 && item_bonuses_active {
                        if let Some(dmg_misc) = damage_bonus_misc.filter(|&m| m != 0) {
                            formula = apply_flat_bonus_to_formula(&formula, dmg_misc as i64);
                        }
                    }
                    damage_parts.push(DamagePartSpec {
                        formula,
                        damage_type: str_field(pobj, "damage_type").unwrap_or_default(),
                    });
                }
            }
        }
    }

    let healing_formula = str_field(obj, "healing_formula")
        .map(|f| resolve_formula_tokens(&f, sheet, derived));
    let uses_max = obj
        .get("uses_max")
        .or_else(|| obj.get("uses"))
        .and_then(parse_uses_value);
    let uses_remaining = obj
        .get("uses_remaining")
        .and_then(value_as_i32)
        .or(uses_max);
    let recharge = str_field(obj, "recharge").and_then(|s| normalize_recharge(&s));
    let description = str_field(obj, "description").unwrap_or_default();
    let external_ref = obj
        .get("external_ref")
        .and_then(|v| serde_json::from_value::<ExternalActionRef>(v.clone()).ok());
    let spell_level = if is_spell_entry {
        obj.get("spell_level")
            .or_else(|| obj.get("level"))
            .and_then(value_as_i32)
            .filter(|&l| (0..=9).contains(&l))
    } else {
        obj.get("spell_level")
            .and_then(value_as_i32)
            .filter(|&l| (0..=9).contains(&l))
    };
    let prepared = obj.get("prepared").and_then(Value::as_bool);
    let ritual = obj.get("ritual").and_then(Value::as_bool).unwrap_or(false);
    let concentration = obj
        .get("concentration")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut upcast_scaling = obj
        .get("upcast_scaling")
        .and_then(|v| serde_json::from_value::<Vec<SpellUpcastScaling>>(v.clone()).ok())
        .unwrap_or_default();
    let upcast_note = str_field(obj, "upcast_note");
    if spell_level == Some(0)
        && !upcast_scaling
            .iter()
            .any(|r| r.mode == UpcastMode::CharacterLevel)
    {
        if let Some(note) = upcast_note.as_deref() {
            let parsed = parse_cantrip_scaling_text(note, &damage_parts);
            if !parsed.is_empty() {
                upcast_scaling.extend(parsed);
            }
        }
    }

    let mut action = SheetAction {
        id,
        name,
        category,
        activation,
        range,
        attack_bonus,
        attack_type,
        save_ability,
        save_dc,
        save_half_on_success,
        damage_parts,
        healing_formula,
        uses_max,
        uses_remaining,
        recharge,
        description,
        source_array_key: Some(array_key.to_string()),
        external_ref,
        spell_level,
        prepared,
        ritual,
        concentration,
        upcast_scaling,
        upcast_note,
        attack_ability,
        attack_bonus_misc,
        damage_bonus_misc,
        source_item_id,
    };
    action.normalize_resolution();
    if action.spell_level == Some(0)
        && action
            .upcast_scaling
            .iter()
            .any(|r| r.mode == UpcastMode::CharacterLevel)
    {
        let char_level = sheet
            .get("level")
            .and_then(value_as_i32)
            .unwrap_or(1)
            .clamp(1, 20) as u8;
        action = resolve_cantrip_for_character_level(&action, char_level);
    }
    Some(action)
}

fn extract_lair_save(text: &str) -> Option<(String, i32)> {
    let lower = text.to_ascii_lowercase();
    let mut cursor = 0usize;
    while let Some(rel) = lower[cursor..].find("dc ") {
        let pos = cursor + rel + 3;
        let rest = &text[pos..];
        let num_end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        if num_end > 0 {
            if let Ok(dc) = rest[..num_end].parse::<i32>() {
                let after_dc = rest[num_end..].trim_start();
                let word_end = after_dc
                    .find(|c: char| !c.is_ascii_alphabetic())
                    .unwrap_or(after_dc.len());
                if word_end > 0 {
                    if let Some(ab) = normalize_save_ability(&after_dc[..word_end]) {
                        return Some((ab.to_string(), dc));
                    }
                }
            }
        }
        cursor = pos;
    }
    None
}

fn extract_lair_attack_bonus(text: &str) -> Option<i32> {
    let lower = text.to_ascii_lowercase();
    let to_hit_pos = lower.find("to hit")?;
    let prefix = text[..to_hit_pos].trim_end();
    let digit_start = prefix
        .rfind(|c: char| !c.is_ascii_digit())
        .map(|i| i + 1)
        .unwrap_or(0);
    if digit_start == prefix.len() {
        return None;
    }
    let val = prefix[digit_start..].parse::<i32>().ok()?;
    let neg = digit_start > 0 && prefix.as_bytes()[digit_start - 1] == b'-';
    Some(if neg { -val } else { val })
}

fn extract_lair_damage_parts(text: &str) -> Vec<Value> {
    let lower = text.to_ascii_lowercase();
    let mut parts = Vec::new();
    let bytes = lower.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && bytes[i] == b'd' {
                let d_pos = i;
                i += 1;
                let sides_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i > sides_start && d_pos > start {
                    let formula_end = i;
                    let formula = &lower[start..formula_end];
                    let after_paren = lower[formula_end..]
                        .trim_start()
                        .strip_prefix(')')
                        .unwrap_or(&lower[formula_end..])
                        .trim_start();
                    let word_end = after_paren
                        .find(|c: char| !c.is_ascii_alphabetic())
                        .unwrap_or(after_paren.len());
                    if word_end > 0 {
                        let maybe_type = &after_paren[..word_end];
                        let after_type = after_paren[word_end..].trim_start();
                        if after_type.starts_with("damage")
                            && DAMAGE_TYPES.iter().any(|(id, _)| *id == maybe_type)
                        {
                            parts.push(serde_json::json!({
                                "formula": formula,
                                "damage_type": maybe_type,
                            }));
                        }
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    parts
}

fn extract_lair_title(trimmed: &str, idx: usize) -> String {
    const GENERIC_STARTERS: [&str; 12] = [
        "a ", "an ", "the ", "each ", "any ", "part ", "walls ", "pools ", "water ", "magma ",
        "lightning ", "volcanic ",
    ];
    if let Some((head, _)) = trimmed.split_once(':') {
        let h = head.trim();
        let word_count = h.split_whitespace().count();
        if !h.is_empty() && h.len() <= 40 && (1..=5).contains(&word_count) {
            return h.to_string();
        }
    }
    if let Some((head, _)) = trimmed.split_once(". ") {
        let h = head.trim();
        let low = h.to_ascii_lowercase();
        let word_count = h.split_whitespace().count();
        let first_upper = h.chars().next().is_some_and(|c| c.is_ascii_uppercase());
        if first_upper
            && !h.is_empty()
            && h.len() <= 32
            && (1..=4).contains(&word_count)
            && !GENERIC_STARTERS.iter().any(|g| low.starts_with(g))
        {
            return h.to_string();
        }
    }
    format!("Lair Action {}", idx + 1)
}

/// Parses a prose v2 `lair_actions` string into an executable action JSON object.
pub fn parse_lair_action_text(raw: &str, idx: usize) -> Map<String, Value> {
    let trimmed = raw.trim();
    let mut out = Map::new();
    out.insert(String::from("id"), Value::String(format!("monster_lair:{idx}")));
    out.insert(
        String::from("name"),
        Value::String(extract_lair_title(trimmed, idx)),
    );
    out.insert(
        String::from("category"),
        Value::String(String::from("lair_action")),
    );
    out.insert(
        String::from("activation"),
        Value::String(String::from("Lair Action")),
    );
    out.insert(
        String::from("description"),
        Value::String(trimmed.to_string()),
    );

    if let Some((save_ab, save_dc)) = extract_lair_save(trimmed) {
        out.insert(String::from("save_ability"), Value::String(save_ab));
        out.insert(String::from("save_dc"), Value::from(save_dc));
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("half as much damage") || lower.contains("half damage") {
            out.insert(String::from("save_half_on_success"), Value::Bool(true));
        }
    } else if let Some(atk) = extract_lair_attack_bonus(trimmed) {
        out.insert(String::from("attack_bonus"), Value::from(atk));
    }

    let dmg_parts = extract_lair_damage_parts(trimmed);
    if !dmg_parts.is_empty() {
        out.insert(String::from("damage_parts"), Value::Array(dmg_parts));
    }
    out
}

pub fn extract_actor_actions(
    sheet: &Map<String, Value>,
    derived: &Map<String, Value>,
) -> Vec<SheetAction> {
    const SOURCES: [(&str, &str); 9] = [
        ("sheet_attacks", "attack"),
        ("sheet_spells", "spell"),
        ("sheet_features", "feature"),
        ("actions", "action"),
        ("bonus_actions", "bonus_action"),
        ("reactions", "reaction"),
        ("legendary_actions", "legendary_action"),
        ("lair_actions", "lair_action"),
        ("traits", "trait"),
    ];
    let inv_state = InventoryBonusState::from_sheet(sheet);
    let mut actions = Vec::new();
    for (array_key, default_cat) in SOURCES {
        if let Some(arr) = sheet.get(array_key).and_then(Value::as_array) {
            for (idx, item) in arr.iter().enumerate() {
                let converted;
                let entry_ref = if array_key == "lair_actions" {
                    if let Some(raw) = item.as_str() {
                        converted = Value::Object(parse_lair_action_text(raw, idx));
                        &converted
                    } else {
                        item
                    }
                } else {
                    item
                };
                if let Some(action) = parse_action_entry(
                    entry_ref,
                    default_cat,
                    array_key,
                    idx,
                    derived,
                    sheet,
                    &inv_state,
                ) {
                    actions.push(action);
                }
            }
        }
    }
    actions
}

fn matches_action_key(item: &Value, action_id_or_name: &str) -> bool {
    let Some(obj) = item.as_object() else {
        return false;
    };
    obj.get("id").and_then(Value::as_str) == Some(action_id_or_name)
        || obj.get("name").and_then(Value::as_str) == Some(action_id_or_name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellSlotSpend {
    Standard { level: u8 },
    Pact { level: u8 },
}

impl SpellSlotSpend {
    pub fn level(self) -> u8 {
        match self {
            Self::Standard { level } | Self::Pact { level } => level,
        }
    }

    pub fn is_pact(self) -> bool {
        matches!(self, Self::Pact { .. })
    }

    pub fn label(self) -> String {
        match self {
            Self::Standard { level } => format!("L{level} slot"),
            Self::Pact { level } => format!("Pact L{level} slot"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SimpleDiceTerm {
    dice_count: u32,
    die_sides: Option<u32>,
    flat: i64,
}

fn parse_simple_dice_term(raw: &str) -> Option<SimpleDiceTerm> {
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return None;
    }
    let lower = compact.to_ascii_lowercase();
    if let Some((left, right)) = lower.split_once('d') {
        if right.contains('d') {
            return None;
        }
        let dice_count = if left.is_empty() {
            1u32
        } else {
            left.parse::<u32>().ok().filter(|&n| n > 0)?
        };
        let split_pos = right
            .char_indices()
            .find(|(_, ch)| *ch == '+' || *ch == '-')
            .map(|(idx, _)| idx);
        let (sides_str, flat_str) = match split_pos {
            Some(pos) => (&right[..pos], &right[pos..]),
            None => (right, ""),
        };
        let die_sides = sides_str.parse::<u32>().ok().filter(|&n| n > 0)?;
        let flat = if flat_str.is_empty() {
            0
        } else {
            flat_str.parse::<i64>().ok()?
        };
        Some(SimpleDiceTerm {
            dice_count,
            die_sides: Some(die_sides),
            flat,
        })
    } else {
        let flat = lower.parse::<i64>().ok()?;
        Some(SimpleDiceTerm {
            dice_count: 0,
            die_sides: None,
            flat,
        })
    }
}

fn format_simple_dice_term(term: SimpleDiceTerm) -> String {
    match term.die_sides {
        Some(sides) if term.dice_count > 0 => match term.flat {
            0 => format!("{}d{sides}", term.dice_count),
            f if f > 0 => format!("{}d{sides}+{f}", term.dice_count),
            f => format!("{}d{sides}{f}", term.dice_count),
        },
        _ => term.flat.to_string(),
    }
}

/// Scales a dice/flat formula by an integer count (for `PerSlotLevel` upcast rules).
pub fn scale_formula_by_count(formula: &str, count: u32) -> String {
    let trimmed = formula.trim();
    if trimmed.is_empty() || count == 0 {
        return String::new();
    }
    if count == 1 {
        return trimmed.to_string();
    }
    if let Some(term) = parse_simple_dice_term(trimmed) {
        let scaled = SimpleDiceTerm {
            dice_count: term.dice_count.saturating_mul(count),
            die_sides: term.die_sides,
            flat: term.flat.saturating_mul(i64::from(count)),
        };
        return format_simple_dice_term(scaled);
    }
    std::iter::repeat_n(trimmed, count as usize)
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Combines a base dice/flat formula with an upcast bonus formula, merging matching die sizes.
pub fn combine_dice_formulas(base: &str, extra: &str) -> String {
    let base_trim = base.trim();
    let extra_trim = extra.trim();
    if base_trim.is_empty() {
        return extra_trim.to_string();
    }
    if extra_trim.is_empty() {
        return base_trim.to_string();
    }
    if let (Some(b), Some(e)) = (
        parse_simple_dice_term(base_trim),
        parse_simple_dice_term(extra_trim),
    ) {
        match (b.die_sides, e.die_sides) {
            (Some(bs), Some(es)) if bs == es => {
                return format_simple_dice_term(SimpleDiceTerm {
                    dice_count: b.dice_count.saturating_add(e.dice_count),
                    die_sides: Some(bs),
                    flat: b.flat.saturating_add(e.flat),
                });
            }
            (Some(bs), None) => {
                return format_simple_dice_term(SimpleDiceTerm {
                    dice_count: b.dice_count,
                    die_sides: Some(bs),
                    flat: b.flat.saturating_add(e.flat),
                });
            }
            (None, Some(es)) => {
                return format_simple_dice_term(SimpleDiceTerm {
                    dice_count: e.dice_count,
                    die_sides: Some(es),
                    flat: b.flat.saturating_add(e.flat),
                });
            }
            (None, None) => {
                return b.flat.saturating_add(e.flat).to_string();
            }
            _ => {}
        }
    }
    if let Some(rest) = extra_trim.strip_prefix('-') {
        format!("{base_trim} - {}", rest.trim())
    } else {
        format!("{base_trim} + {extra_trim}")
    }
}

/// Returns a cloned cantrip with `UpcastMode::CharacterLevel` deltas applied for `char_level`.
pub fn resolve_cantrip_for_character_level(action: &SheetAction, char_level: u8) -> SheetAction {
    let mut resolved = action.clone();
    if action.spell_level != Some(0) || action.upcast_scaling.is_empty() {
        return resolved;
    }
    for rule in &action.upcast_scaling {
        if rule.mode != UpcastMode::CharacterLevel {
            continue;
        }
        let Some(best_step) = rule
            .steps
            .iter()
            .filter(|s| s.slot_level <= char_level && !s.formula.trim().is_empty())
            .max_by_key(|s| s.slot_level)
        else {
            continue;
        };
        let extra = best_step.formula.trim();
        match rule.target {
            UpcastTarget::Damage { part_index } => {
                if let Some(part) = resolved.damage_parts.get_mut(part_index) {
                    part.formula = combine_dice_formulas(&part.formula, extra);
                }
            }
            UpcastTarget::Healing => {
                let base = resolved.healing_formula.as_deref().unwrap_or("");
                resolved.healing_formula = Some(combine_dice_formulas(base, extra));
            }
        }
    }
    resolved
}

/// Returns a cloned action with `damage_parts` and `healing_formula` scaled for `cast_level`.
pub fn resolve_action_for_cast_level(action: &SheetAction, cast_level: u8) -> SheetAction {
    let mut resolved = action.clone();
    let Some(base_i32) = action.spell_level else {
        return resolved;
    };
    if base_i32 <= 0 || action.upcast_scaling.is_empty() {
        return resolved;
    }
    let base_level = base_i32.clamp(1, 9) as u8;
    if cast_level <= base_level {
        return resolved;
    }
    let level_diff = cast_level.saturating_sub(base_level);

    for rule in &action.upcast_scaling {
        let extra = match rule.mode {
            UpcastMode::CharacterLevel => continue,
            UpcastMode::PerSlotLevel => {
                let step = rule.per_level_step.max(1);
                let count = u32::from(level_diff / step);
                if count == 0 {
                    continue;
                }
                let Some(f) = rule.formula.as_deref().map(str::trim).filter(|s| !s.is_empty())
                else {
                    continue;
                };
                scale_formula_by_count(f, count)
            }
            UpcastMode::AtSlotLevel => {
                let Some(best_step) = rule
                    .steps
                    .iter()
                    .filter(|s| s.slot_level > base_level && s.slot_level <= cast_level)
                    .max_by_key(|s| s.slot_level)
                else {
                    continue;
                };
                let trimmed = best_step.formula.trim();
                if trimmed.is_empty() {
                    continue;
                }
                trimmed.to_string()
            }
        };
        if extra.is_empty() {
            continue;
        }
        match rule.target {
            UpcastTarget::Damage { part_index } => {
                if let Some(part) = resolved.damage_parts.get_mut(part_index) {
                    part.formula = combine_dice_formulas(&part.formula, &extra);
                }
            }
            UpcastTarget::Healing => {
                let base = resolved.healing_formula.as_deref().unwrap_or("");
                resolved.healing_formula = Some(combine_dice_formulas(base, &extra));
            }
        }
    }

    resolved
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellSlotPlan {
    NotRequired,
    Exhausted { min_level: u8 },
    Spend(SpellSlotSpend),
}

fn read_slot_i64(sheet: &Map<String, Value>, key: &str) -> i64 {
    sheet
        .get(key)
        .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
        .unwrap_or(0)
}

pub fn sheet_has_any_spell_slots(sheet: &Map<String, Value>) -> bool {
    (1..=9).any(|lvl| read_slot_i64(sheet, &format!("spell_slot_{lvl}_max")) > 0)
        || read_slot_i64(sheet, "pact_slot_max") > 0
}

pub fn action_requires_spell_slot(action: &SheetAction) -> Option<u8> {
    let is_spell = action.category.trim().eq_ignore_ascii_case("spell")
        || action.source_array_key.as_deref() == Some("sheet_spells");
    if !is_spell || action.uses_max.is_some() {
        return None;
    }
    action
        .spell_level
        .filter(|&lvl| (1..=9).contains(&lvl))
        .map(|lvl| lvl as u8)
}

pub fn plan_spell_slot_spend(
    sheet: &Map<String, Value>,
    min_level: u8,
    preferred_level: Option<u8>,
    preferred_is_pact: bool,
) -> SpellSlotPlan {
    if !(1..=9).contains(&min_level) || !sheet_has_any_spell_slots(sheet) {
        return SpellSlotPlan::NotRequired;
    }
    let pact_max = read_slot_i64(sheet, "pact_slot_max").max(0);
    let pact_used = read_slot_i64(sheet, "pact_slot_used").clamp(0, pact_max);
    let pact_lvl = read_slot_i64(sheet, "pact_slot_level").clamp(1, 5) as u8;
    let pact_avail = pact_max > pact_used;

    if preferred_is_pact {
        if let Some(pref) = preferred_level {
            if pref < min_level || pref > 9 {
                return SpellSlotPlan::Exhausted {
                    min_level: pref.max(min_level),
                };
            }
            if pact_avail && pact_lvl == pref {
                return SpellSlotPlan::Spend(SpellSlotSpend::Pact { level: pact_lvl });
            }
            return SpellSlotPlan::Exhausted { min_level: pref };
        }
        if pact_avail && pact_lvl >= min_level {
            return SpellSlotPlan::Spend(SpellSlotSpend::Pact { level: pact_lvl });
        }
        return SpellSlotPlan::Exhausted { min_level };
    }

    if let Some(pref) = preferred_level {
        if pref < min_level || pref > 9 {
            return SpellSlotPlan::Exhausted {
                min_level: pref.max(min_level),
            };
        }
        let max_v = read_slot_i64(sheet, &format!("spell_slot_{pref}_max")).max(0);
        let used_v = read_slot_i64(sheet, &format!("spell_slot_{pref}_used")).clamp(0, max_v);
        if max_v > used_v {
            return SpellSlotPlan::Spend(SpellSlotSpend::Standard { level: pref });
        }
        if pact_avail && pact_lvl == pref {
            return SpellSlotPlan::Spend(SpellSlotSpend::Pact { level: pact_lvl });
        }
        return SpellSlotPlan::Exhausted { min_level: pref };
    }

    let std_max = read_slot_i64(sheet, &format!("spell_slot_{min_level}_max")).max(0);
    let std_used = read_slot_i64(sheet, &format!("spell_slot_{min_level}_used")).clamp(0, std_max);
    if std_max > std_used {
        return SpellSlotPlan::Spend(SpellSlotSpend::Standard { level: min_level });
    }
    if pact_avail && pact_lvl >= min_level {
        return SpellSlotPlan::Spend(SpellSlotSpend::Pact { level: pact_lvl });
    }
    SpellSlotPlan::Exhausted { min_level }
}

/// Returns all available standard and qualifying Pact Magic slots at or above `min_level`,
/// ordered by level ascending (standard before Pact when equal).
pub fn available_cast_slots(sheet: &Map<String, Value>, min_level: u8) -> Vec<SpellSlotSpend> {
    if !(1..=9).contains(&min_level) {
        return Vec::new();
    }
    let pact_max = read_slot_i64(sheet, "pact_slot_max").max(0);
    let pact_used = read_slot_i64(sheet, "pact_slot_used").clamp(0, pact_max);
    let pact_lvl = read_slot_i64(sheet, "pact_slot_level").clamp(1, 5) as u8;
    let pact_avail = pact_max > pact_used;

    let mut out = Vec::new();
    for lvl in min_level..=9 {
        let max_v = read_slot_i64(sheet, &format!("spell_slot_{lvl}_max")).max(0);
        let used_v = read_slot_i64(sheet, &format!("spell_slot_{lvl}_used")).clamp(0, max_v);
        if max_v > used_v {
            out.push(SpellSlotSpend::Standard { level: lvl });
        }
        if pact_avail && pact_lvl == lvl {
            out.push(SpellSlotSpend::Pact { level: pact_lvl });
        }
    }
    out
}

/// Returns all available standard and qualifying Pact Magic slots strictly above `min_level`.
pub fn available_upcast_slots(sheet: &Map<String, Value>, min_level: u8) -> Vec<SpellSlotSpend> {
    available_cast_slots(sheet, min_level)
        .into_iter()
        .filter(|slot| slot.level() > min_level)
        .collect()
}

pub fn spend_spell_slot(sheet_json: &str, spend: SpellSlotSpend) -> Option<String> {
    let mut sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let (used_key, max_key) = match spend {
        SpellSlotSpend::Standard { level } if (1..=9).contains(&level) => (
            format!("spell_slot_{level}_used"),
            format!("spell_slot_{level}_max"),
        ),
        SpellSlotSpend::Pact { .. } => (
            String::from("pact_slot_used"),
            String::from("pact_slot_max"),
        ),
        _ => return None,
    };
    let max_v = read_slot_i64(&sheet, &max_key).max(0);
    let used_v = read_slot_i64(&sheet, &used_key).clamp(0, max_v);
    if used_v >= max_v {
        return None;
    }
    sheet.insert(used_key, Value::from((used_v + 1).clamp(0, max_v)));
    serde_json::to_string(&sheet).ok()
}

pub fn decrement_action_use(
    sheet_json: &str,
    source_array_key: &str,
    action_id_or_name: &str,
) -> Option<String> {
    let mut sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let arr = sheet.get_mut(source_array_key)?.as_array_mut()?;
    let item = arr
        .iter_mut()
        .find(|v| matches_action_key(v, action_id_or_name))?;
    let obj = item.as_object_mut()?;
    let max_uses = obj
        .get("uses_max")
        .or_else(|| obj.get("uses"))
        .and_then(value_as_i32)?;
    let rem = obj
        .get("uses_remaining")
        .and_then(value_as_i32)
        .unwrap_or(max_uses);
    if rem <= 0 {
        return None;
    }
    obj.insert(String::from("uses_remaining"), Value::from(rem - 1));
    serde_json::to_string(&sheet).ok()
}

pub fn reset_action_uses(
    sheet_json: &str,
    source_array_key: &str,
    action_id_or_name: &str,
) -> Option<String> {
    let mut sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let arr = sheet.get_mut(source_array_key)?.as_array_mut()?;
    let item = arr
        .iter_mut()
        .find(|v| matches_action_key(v, action_id_or_name))?;
    let obj = item.as_object_mut()?;
    let max_uses = obj
        .get("uses_max")
        .or_else(|| obj.get("uses"))
        .and_then(value_as_i32)?;
    obj.insert(String::from("uses_remaining"), Value::from(max_uses));
    serde_json::to_string(&sheet).ok()
}

pub fn upsert_custom_sheet_action(
    sheet_json: &str,
    array_key: &str,
    action: &SheetAction,
) -> Option<String> {
    let mut sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let mut stored = action.clone();
    stored.normalize_resolution();
    stored.source_array_key = Some(array_key.to_string());
    let encoded = serde_json::to_value(&stored).ok()?;
    let arr = sheet
        .entry(array_key.to_string())
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()?;
    if let Some(pos) = arr.iter().position(|v| {
        v.get("id").and_then(Value::as_str) == Some(stored.id.as_str())
            || v.get("name").and_then(Value::as_str) == Some(stored.name.as_str())
    }) {
        arr[pos] = encoded;
    } else {
        arr.push(encoded);
    }
    serde_json::to_string(&sheet).ok()
}

pub fn remove_sheet_action(
    sheet_json: &str,
    array_key: &str,
    action_id_or_name: &str,
) -> Option<String> {
    let mut sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let arr = sheet.get_mut(array_key)?.as_array_mut()?;
    let prev_len = arr.len();
    arr.retain(|v| !matches_action_key(v, action_id_or_name));
    if arr.len() == prev_len {
        return None;
    }
    serde_json::to_string(&sheet).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestKind {
    Short,
    Long,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestSummary {
    pub hp_restored: i64,
    pub hit_dice_restored: i64,
    pub spell_slots_reset: i64,
    pub pact_slots_reset: bool,
    pub actions_reset: usize,
    pub exhaustion_reduced: bool,
}

fn recharge_resets_on(recharge: Option<&str>, kind: RestKind) -> bool {
    let norm = recharge.map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    if norm.is_empty() || norm == "none" {
        return false;
    }
    match kind {
        RestKind::Short => norm.contains("short"),
        RestKind::Long => {
            norm.contains("short")
                || norm.contains("long")
                || norm.contains("dawn")
                || norm.contains("day")
                || norm.contains("daily")
        }
    }
}

/// Applies a `"dnd5e"` Short Rest or Long Rest directly to a sheet JSON object.
pub fn apply_dnd5e_rest(
    sheet_json: &str,
    kind: RestKind,
    edition: &str,
) -> Option<(String, RestSummary)> {
    let mut sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let mut summary = RestSummary::default();

    const ACTION_ARRAYS: [&str; 9] = [
        "sheet_attacks",
        "sheet_spells",
        "sheet_features",
        "actions",
        "bonus_actions",
        "reactions",
        "legendary_actions",
        "lair_actions",
        "traits",
    ];
    for array_key in ACTION_ARRAYS {
        if let Some(arr) = sheet.get_mut(array_key).and_then(Value::as_array_mut) {
            for item in arr.iter_mut() {
                let Some(obj) = item.as_object_mut() else {
                    continue;
                };
                let recharge = obj.get("recharge").and_then(Value::as_str);
                if !recharge_resets_on(recharge, kind) {
                    continue;
                }
                let Some(max_uses) = obj
                    .get("uses_max")
                    .or_else(|| obj.get("uses"))
                    .and_then(parse_uses_value)
                else {
                    continue;
                };
                let cur_rem = obj
                    .get("uses_remaining")
                    .and_then(value_as_i32)
                    .unwrap_or(max_uses);
                if cur_rem < max_uses {
                    obj.insert(String::from("uses_remaining"), Value::from(max_uses));
                    summary.actions_reset += 1;
                }
            }
        }
    }

    let pact_used = sheet
        .get("pact_slot_used")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if pact_used > 0 {
        sheet.insert(String::from("pact_slot_used"), Value::from(0));
        summary.pact_slots_reset = true;
    }

    if kind == RestKind::Long {
        if let Some(max_hp) = sheet.get("max_hp").and_then(Value::as_i64).filter(|&n| n > 0) {
            let prev_hp = sheet.get("hp").and_then(Value::as_i64).unwrap_or(max_hp);
            if prev_hp < max_hp {
                summary.hp_restored = max_hp - prev_hp;
                sheet.insert(String::from("hp"), Value::from(max_hp));
            }
        }
        if sheet.contains_key("temp_hp") {
            sheet.insert(String::from("temp_hp"), Value::from(0));
        }
        if sheet.contains_key("death_save_successes") {
            sheet.insert(String::from("death_save_successes"), Value::from(0));
        }
        if sheet.contains_key("death_save_failures") {
            sheet.insert(String::from("death_save_failures"), Value::from(0));
        }
        sheet.remove("concentration_spell");

        for lvl in 1..=9 {
            let used_key = format!("spell_slot_{lvl}_used");
            let used = sheet.get(&used_key).and_then(Value::as_i64).unwrap_or(0);
            if used > 0 {
                sheet.insert(used_key, Value::from(0));
                summary.spell_slots_reset += used;
            }
        }

        if let Some(hd_max) = sheet
            .get("hit_dice_max")
            .and_then(Value::as_i64)
            .filter(|&n| n > 0)
        {
            let prev_hd = sheet
                .get("hit_dice_remaining")
                .and_then(Value::as_i64)
                .unwrap_or(hd_max)
                .clamp(0, hd_max);
            let next_hd = if edition.trim() == "2024" {
                hd_max
            } else {
                let gain = (hd_max / 2).max(1);
                (prev_hd + gain).min(hd_max)
            };
            if next_hd > prev_hd {
                summary.hit_dice_restored = next_hd - prev_hd;
                sheet.insert(String::from("hit_dice_remaining"), Value::from(next_hd));
            }
        }

        let exhaustion = sheet
            .get("exhaustion")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        if exhaustion > 0 {
            sheet.insert(String::from("exhaustion"), Value::from(exhaustion - 1));
            summary.exhaustion_reduced = true;
        }
    }

    serde_json::to_string(&sheet).ok().map(|s| (s, summary))
}

/// Applies a `"dnd5e"` death saving throw roll outcome to `sheet_json`.
pub fn apply_dnd5e_death_save_roll(
    sheet_json: &str,
    outcome: &crate::dice::RollOutcome,
) -> Option<(String, DeathSaveResult)> {
    let mut sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let mut successes = sheet
        .get("death_save_successes")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 3);
    let mut failures = sheet
        .get("death_save_failures")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 3);
    let natural_roll = outcome
        .rolls
        .iter()
        .find(|r| r.kept && r.sides == 20)
        .map(|r| r.value);

    let current_hp = sheet.get("hp").and_then(Value::as_i64).unwrap_or(0);
    let mut regained_hp = false;
    if natural_roll == Some(20) {
        successes = 0;
        failures = 0;
        if current_hp <= 0 {
            regained_hp = true;
            let max_hp = sheet
                .get("max_hp")
                .or_else(|| sheet.get("effective_max_hp"))
                .and_then(Value::as_i64)
                .unwrap_or(1)
                .max(1);
            sheet.insert(String::from("hp"), Value::from(1_i64.min(max_hp)));
        }
    } else if natural_roll == Some(1) {
        failures = (failures + 2).min(3);
    } else if outcome.total >= 10 {
        successes = (successes + 1).min(3);
    } else {
        failures = (failures + 1).min(3);
    }

    sheet.insert(String::from("death_save_successes"), Value::from(successes));
    sheet.insert(String::from("death_save_failures"), Value::from(failures));
    let stabilized = !regained_hp && successes >= 3;
    let dead = failures >= 3;
    let updated = serde_json::to_string(&sheet).ok()?;
    Some((
        updated,
        DeathSaveResult {
            natural_roll,
            total: outcome.total,
            successes,
            failures,
            regained_hp,
            stabilized,
            dead,
        },
    ))
}

/// Spends one hit die and applies the rolled healing clamped to `max_hp`.
pub fn apply_dnd5e_hit_die_recovery(
    sheet_json: &str,
    rolled_total: i32,
) -> Result<(String, HitDieRecoveryResult), &'static str> {
    let mut sheet =
        serde_json::from_str::<Map<String, Value>>(sheet_json).map_err(|_| "Invalid sheet JSON.")?;
    let remaining = sheet
        .get("hit_dice_remaining")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if remaining <= 0 {
        return Err("No hit dice remaining.");
    }
    let old_hp = sheet.get("hp").and_then(Value::as_i64).unwrap_or(0);
    let had_death_saves = sheet
        .get("death_save_successes")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        > 0
        || sheet
            .get("death_save_failures")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            > 0;
    let next_remaining = remaining - 1;
    sheet.insert(String::from("hit_dice_remaining"), Value::from(next_remaining));
    let pre_heal = serde_json::to_string(&sheet).map_err(|_| "Invalid sheet JSON.")?;
    let heal_amt = i64::from(rolled_total).max(0);
    let (updated, new_hp, max_hp, _) = if heal_amt > 0 {
        apply_hp_delta(&pre_heal, heal_amt).ok_or("Sheet has no valid HP fields.")?
    } else {
        let (hp, max_hp, temp_hp) =
            extract_actor_hp(&pre_heal).ok_or("Sheet has no valid HP fields.")?;
        (pre_heal, hp, max_hp, temp_hp)
    };
    let death_saves_cleared = old_hp == 0 && new_hp > 0 && had_death_saves;
    Ok((
        updated,
        HitDieRecoveryResult {
            rolled_total: heal_amt,
            actual_healed: (new_hp - old_hp).max(0),
            new_hp,
            max_hp,
            hit_dice_remaining: next_remaining,
            death_saves_cleared,
        },
    ))
}

/// Adds death save failure(s) when taking effective HP damage past `temp_hp` while already at `0 HP`.
/// Skips monsters unless `death_save_failures` is explicitly tracked, and skips non-`"dnd5e"` sheets.
pub fn apply_dnd5e_zero_hp_damage_failure(
    sheet_json: &str,
    old_hp: i64,
    damage_past_temp: i64,
    is_crit: bool,
) -> Option<(String, i64)> {
    if old_hp != 0 || damage_past_temp <= 0 {
        return None;
    }
    let mut sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    let tracks_death_saves = sheet.contains_key("death_save_failures");
    if crate::campaign::extract_actor_kind(sheet_json) == "monster" && !tracks_death_saves {
        return None;
    }
    let looks_dnd5e = tracks_death_saves
        || sheet.contains_key("death_save_successes")
        || sheet.contains_key("hit_dice_max");
    if !looks_dnd5e {
        return None;
    }
    let prev = sheet
        .get("death_save_failures")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 3);
    let next = (prev + if is_crit { 2 } else { 1 }).min(3);
    sheet.insert(String::from("death_save_failures"), Value::from(next));
    let updated = serde_json::to_string(&sheet).ok()?;
    Some((updated, next))
}

pub fn extract_concentration_spell(sheet_json: &str) -> Option<String> {
    let sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    sheet
        .get("concentration_spell")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn set_concentration_spell(sheet_json: &str, spell: Option<&str>) -> Option<String> {
    let mut sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
    match spell.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => {
            sheet.insert(String::from("concentration_spell"), Value::from(name));
        }
        None => {
            sheet.remove("concentration_spell");
        }
    }
    serde_json::to_string(&sheet).ok()
}

pub fn concentration_save_dc(damage_taken: i64) -> i32 {
    10.max((damage_taken.max(0) / 2) as i32)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatLogRow {
    pub subject: String,
    pub badge: String,
    pub roll_detail: Option<String>,
    pub headline: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCombatLog {
    pub action_name: String,
    pub rows: Vec<CombatLogRow>,
}

fn sanitize_combat_log_segment(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ")
        .replace(" | ", " · ")
        .trim()
        .to_string()
}

pub fn format_combat_log_entry(action_name: &str, rows: &[CombatLogRow]) -> String {
    let header = sanitize_combat_log_segment(action_name);
    let mut lines = vec![format!("[{header}]")];
    for row in rows {
        let mut parts = vec![
            sanitize_combat_log_segment(&row.subject),
            sanitize_combat_log_segment(&row.badge),
        ];
        if let Some(roll) = row.roll_detail.as_deref().map(sanitize_combat_log_segment) {
            if !roll.is_empty() {
                parts.push(roll);
            }
        }
        if let Some(head) = row.headline.as_deref().map(sanitize_combat_log_segment) {
            if !head.is_empty() {
                parts.push(head);
            }
        }
        for note in &row.notes {
            let clean = sanitize_combat_log_segment(note);
            if !clean.is_empty() {
                parts.push(clean);
            }
        }
        lines.push(parts.join(" | "));
    }
    lines.join("\n")
}

fn is_valid_combat_badge(badge: &str) -> bool {
    matches!(
        badge,
        "HIT" | "CRIT" | "MISS" | "SAVED" | "FAILED" | "DMG" | "HEAL" | "ROLL" | "USED"
    ) || badge.starts_with("DC ")
}

pub fn parse_combat_log_content(content: &str) -> Option<ParsedCombatLog> {
    let mut lines = content.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next()?;
    let action_name = first.strip_prefix('[')?.strip_suffix(']')?.trim();
    if action_name.is_empty() || action_name.contains(']') {
        return None;
    }
    let mut rows = Vec::new();
    for line in lines {
        let parts: Vec<&str> = line.split(" | ").map(str::trim).collect();
        if parts.len() < 2 {
            return None;
        }
        let badge = parts[1];
        if !is_valid_combat_badge(badge) {
            return None;
        }
        let mut roll_detail = None;
        let mut headline = None;
        let mut notes = Vec::new();
        for &part in parts.iter().skip(2) {
            if part.is_empty() {
                continue;
            }
            if roll_detail.is_none() && (part.contains(" vs ") || part.starts_with("Roll ")) {
                roll_detail = Some(part.to_string());
            } else if headline.is_none()
                && (part.ends_with(" dmg")
                    || part.contains(" dmg (")
                    || (part.starts_with('+') && part.ends_with(" HP")))
            {
                headline = Some(part.to_string());
            } else {
                notes.push(part.to_string());
            }
        }
        rows.push(CombatLogRow {
            subject: parts[0].to_string(),
            badge: badge.to_string(),
            roll_detail,
            headline,
            notes,
        });
    }
    if rows.is_empty() {
        return None;
    }
    Some(ParsedCombatLog {
        action_name: action_name.to_string(),
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn damage_math_applies_save_half_defenses_and_temp_hp_absorption() {
        let sheet = json!({
            "hp": 25,
            "max_hp": 30,
            "temp_hp": 6,
            "damage_resistances": ["fire", "slashing"],
            "damage_vulnerabilities": ["cold", "slashing"],
            "damage_immunities": ["poison"],
        })
        .to_string();

        // Mixed packets without save half:
        // - 11 fire (resisted -> 5)
        // - 4 cold (vulnerable -> 8)
        // - 9 slashing (res + vuln cancel -> 9)
        // - 20 poison (immune -> 0)
        // Effective = 22 -> 6 temp_hp absorbed + 16 hp damage -> hp = 9, temp_hp = 0.
        let packets = vec![
            DamagePacket {
                amount: 11,
                damage_type: String::from("Fire"),
            },
            DamagePacket {
                amount: 4,
                damage_type: String::from("cold"),
            },
            DamagePacket {
                amount: 9,
                damage_type: String::from("slashing"),
            },
            DamagePacket {
                amount: 20,
                damage_type: String::from("poison"),
            },
        ];
        let (updated, res) = resolve_damage_against_sheet(&sheet, &packets, false).unwrap();
        assert_eq!(res.raw_total, 44);
        assert_eq!(res.effective_total, 22);
        assert_eq!(res.temp_hp_absorbed, 6);
        assert_eq!(res.hp_damage, 16);
        assert_eq!((res.new_hp, res.max_hp, res.new_temp_hp), (9, 30, 0));
        assert_eq!(res.breakdown.len(), 4);

        // Save half + resistance stacks cleanly: 25 fire -> save half (12) -> resisted (6).
        let (updated2, res2) = resolve_damage_against_sheet(
            &updated,
            &[DamagePacket {
                amount: 25,
                damage_type: String::from("fire"),
            }],
            true,
        )
        .unwrap();
        assert_eq!(res2.effective_total, 6);
        assert_eq!(res2.new_hp, 3);

        // Healing clamps to max_hp.
        let (_, heal) = resolve_healing_against_sheet(&updated2, 50).unwrap();
        assert_eq!(heal.raw_amount, 50);
        assert_eq!(heal.actual_healed, 27);
        assert_eq!((heal.new_hp, heal.max_hp), (30, 30));
    }

    #[test]
    fn double_damage_dice_formula_and_action_use_tracking_work() {
        assert_eq!(double_damage_dice_formula("1d8+3"), "2d8+3");
        assert_eq!(double_damage_dice_formula("2d6 + 1d4 + 2"), "4d6 + 2d4 + 2");
        assert_eq!(double_damage_dice_formula("d10+4"), "2d10+4");
        assert_eq!(damage_type_label("fire"), "Fire");
        assert_eq!(damage_type_label(""), "Untyped");

        let mut sheet = Map::new();
        sheet.insert(
            String::from("sheet_spells"),
            json!([
                {
                    "id": "arc_bolt",
                    "name": "Arcane Bolt",
                    "attack_type": "ranged_spell",
                    "save_ability": "dex",
                    "save_half_on_success": true,
                    "damage_parts": [{ "formula": "3d6", "damage_type": "force" }],
                    "uses_max": 2
                },
                {
                    "id": "frost_wave",
                    "name": "Frost Wave",
                    "save_ability": "con",
                    "save_half_on_success": true,
                    "damage_parts": [{ "formula": "2d8", "damage_type": "cold" }],
                    "uses_max": 1
                },
                {
                    "id": "mixed_save",
                    "name": "Mixed Save",
                    "attack_type": "spell",
                    "save_ability": "wis"
                }
            ]),
        );
        let mut derived = Map::new();
        derived.insert(String::from("spell_attack_bonus"), json!(7));
        derived.insert(String::from("spell_save_dc"), json!(15));

        let actions = extract_actor_actions(&sheet, &derived);
        assert_eq!(actions.len(), 3);
        // Attack modifier clears any conflicting save fields.
        assert_eq!(actions[0].attack_bonus, Some(7));
        assert_eq!(actions[0].save_ability, None);
        assert_eq!(actions[0].save_dc, None);
        assert!(!actions[0].save_half_on_success);
        assert_eq!(actions[0].uses_remaining, Some(2));
        // Save spell derives spell_save_dc and keeps attack fields None.
        assert_eq!(actions[1].attack_bonus, None);
        assert_eq!(actions[1].save_ability.as_deref(), Some("con"));
        assert_eq!(actions[1].save_dc, Some(15));
        assert!(actions[1].save_half_on_success);
        // Mixed attack_type + save_ability with derived spell_attack_bonus resolves to attack-only.
        assert_eq!(actions[2].attack_bonus, Some(7));
        assert_eq!(actions[2].save_ability, None);

        // Saving-throw action with no attack bonus strips stray attack_type on upsert.
        let save_only = SheetAction {
            id: String::from("pure_save"),
            name: String::from("Pure Save"),
            category: String::from("spell"),
            activation: String::new(),
            range: String::new(),
            attack_bonus: None,
            attack_type: Some(String::from("spell")),
            save_ability: Some(String::from("dex")),
            save_dc: Some(14),
            save_half_on_success: true,
            damage_parts: vec![],
            healing_formula: None,
            uses_max: None,
            uses_remaining: None,
            recharge: None,
            description: String::new(),
            source_array_key: None,
            external_ref: None,
            spell_level: None,
            prepared: None,
            ritual: false,
            concentration: false,
            upcast_scaling: Vec::new(),
            upcast_note: None,
            attack_ability: None,
            attack_bonus_misc: None,
            damage_bonus_misc: None,
            source_item_id: None,
        };
        let mut norm = save_only.clone();
        norm.normalize_resolution();
        assert_eq!(norm.attack_type, None);
        assert_eq!(norm.save_ability.as_deref(), Some("dex"));

        let raw = Value::Object(sheet).to_string();
        let after_one = decrement_action_use(&raw, "sheet_spells", "arc_bolt").unwrap();
        let after_two = decrement_action_use(&after_one, "sheet_spells", "arc_bolt").unwrap();
        assert!(decrement_action_use(&after_two, "sheet_spells", "arc_bolt").is_none());

        let reset = reset_action_uses(&after_two, "sheet_spells", "arc_bolt").unwrap();
        let parsed: Map<String, Value> = serde_json::from_str(&reset).unwrap();
        let actions_reset = extract_actor_actions(&parsed, &derived);
        assert_eq!(actions_reset[0].uses_remaining, Some(2));
    }

    #[test]
    fn parses_structured_combat_log_entries() {
        let rows = vec![
            CombatLogRow {
                subject: String::from("Goblin 1"),
                badge: String::from("HIT"),
                roll_detail: Some(String::from("19 vs AC 15")),
                headline: Some(String::from("10 dmg")),
                notes: vec![
                    String::from("Dice: d20:14 (+5)"),
                    String::from("2 Fire (resisted), 8 Cold (vulnerable)"),
                ],
            },
            CombatLogRow {
                subject: String::from("Goblin 2"),
                badge: String::from("MISS"),
                roll_detail: Some(String::from("8 vs AC 15")),
                headline: None,
                notes: vec![String::from("Dice: d20:3 (+5)")],
            },
            CombatLogRow {
                subject: String::from("Aria"),
                badge: String::from("HEAL"),
                roll_detail: None,
                headline: Some(String::from("+7 HP")),
                notes: vec![],
            },
        ];
        let encoded = format_combat_log_entry("Sun Blade", &rows);
        let decoded = parse_combat_log_content(&encoded).expect("expected valid combat log");
        assert_eq!(decoded.action_name, "Sun Blade");
        assert_eq!(decoded.rows, rows);

        // Plain roll log lines must not match combat log parser.
        assert!(parse_combat_log_content("[Stealth] 15 | Kept: d20:15").is_none());
    }

    #[test]
    fn equipped_and_attuned_inventory_items_grant_active_defenses() {
        let mut base = json!({
            "sheet_inventory": [{
                "id": "ring_warmth",
                "name": "Warmth Ring",
                "quantity": 1,
                "equipped": false,
                "attuned": false,
                "requires_attunement": true,
                "damage_resistances": ["cold"],
                "damage_immunities": ["fire"]
            }]
        });
        assert!(extract_defense_profile(&base.to_string()).resistances.is_empty());

        base["sheet_inventory"][0]["equipped"] = json!(true);
        assert!(extract_defense_profile(&base.to_string()).resistances.is_empty());

        base["sheet_inventory"][0]["attuned"] = json!(true);
        let prof = extract_defense_profile(&base.to_string());
        assert_eq!(prof.resistances, vec![String::from("cold")]);
        assert_eq!(prof.immunities, vec![String::from("fire")]);
    }

    #[test]
    fn sheet_action_preserves_external_ref_and_spell_metadata_and_legacy_json_loads() {
        let legacy: SheetAction = serde_json::from_value(json!({
            "id": "legacy_act",
            "name": "Legacy Strike"
        }))
        .unwrap();
        assert_eq!(legacy.external_ref, None);
        assert_eq!(legacy.spell_level, None);
        assert_eq!(legacy.prepared, None);
        assert!(!legacy.ritual);
        assert!(!legacy.concentration);

        let action = SheetAction {
            id: String::from("ddb_spell_1001"),
            name: String::from("Frost Ward"),
            category: String::from("spell"),
            activation: String::from("Action"),
            range: String::from("Self"),
            attack_bonus: None,
            attack_type: None,
            save_ability: None,
            save_dc: None,
            save_half_on_success: false,
            damage_parts: vec![],
            healing_formula: None,
            uses_max: Some(1),
            uses_remaining: Some(1),
            recharge: Some(String::from("Long Rest")),
            description: String::from("Wards against frost."),
            source_array_key: Some(String::from("sheet_spells")),
            external_ref: Some(ExternalActionRef {
                id: 1001,
                entity_type_id: 222,
            }),
            spell_level: Some(1),
            prepared: Some(true),
            ritual: true,
            concentration: true,
            upcast_scaling: Vec::new(),
            upcast_note: None,
            attack_ability: None,
            attack_bonus_misc: None,
            damage_bonus_misc: None,
            source_item_id: None,
        };
        let sheet_json = upsert_custom_sheet_action("{}", "sheet_spells", &action).unwrap();
        let parsed: Map<String, Value> = serde_json::from_str(&sheet_json).unwrap();
        let extracted = extract_actor_actions(&parsed, &Map::new());
        assert_eq!(extracted.len(), 1);
        assert_eq!(
            extracted[0].external_ref,
            Some(ExternalActionRef {
                id: 1001,
                entity_type_id: 222,
            })
        );
        assert_eq!(extracted[0].spell_level, Some(1));
        assert_eq!(extracted[0].prepared, Some(true));
        assert!(extracted[0].ritual);
        assert!(extracted[0].concentration);
    }

    #[test]
    fn apply_dnd5e_rest_handles_short_and_long_rests_for_2014_and_2024() {
        let base = json!({
            "hp": 12,
            "max_hp": 30,
            "temp_hp": 5,
            "death_save_successes": 2,
            "death_save_failures": 1,
            "hit_dice_remaining": 1,
            "hit_dice_max": 5,
            "exhaustion": 2,
            "spell_slot_1_max": 4,
            "spell_slot_1_used": 3,
            "spell_slot_2_max": 2,
            "spell_slot_2_used": 1,
            "pact_slot_level": 2,
            "pact_slot_max": 2,
            "pact_slot_used": 2,
            "sheet_features": [
                { "id": "sr", "name": "Short Feat", "uses_max": 2, "uses_remaining": 0, "recharge": "Short Rest" },
                { "id": "lr", "name": "Long Feat", "uses_max": 1, "uses_remaining": 0, "recharge": "Long Rest" },
                { "id": "dw", "name": "Dawn Wand", "uses_max": 3, "uses_remaining": 1, "recharge": "Dawn" },
                { "id": "nn", "name": "Manual Counter", "uses_max": 3, "uses_remaining": 1, "recharge": "None" }
            ]
        })
        .to_string();

        let (short_json, short_sum) = apply_dnd5e_rest(&base, RestKind::Short, "2014").unwrap();
        assert_eq!(short_sum.hp_restored, 0);
        assert_eq!(short_sum.spell_slots_reset, 0);
        assert!(short_sum.pact_slots_reset);
        assert_eq!(short_sum.actions_reset, 1);
        let short_map: Map<String, Value> = serde_json::from_str(&short_json).unwrap();
        assert_eq!(short_map.get("hp").and_then(Value::as_i64), Some(12));
        assert_eq!(short_map.get("pact_slot_used").and_then(Value::as_i64), Some(0));
        assert_eq!(
            short_map.get("spell_slot_1_used").and_then(Value::as_i64),
            Some(3)
        );
        let s_feats: Vec<SheetAction> =
            serde_json::from_value(short_map.get("sheet_features").unwrap().clone()).unwrap();
        assert_eq!(s_feats.iter().find(|f| f.id == "sr").unwrap().uses_remaining, Some(2));
        assert_eq!(s_feats.iter().find(|f| f.id == "lr").unwrap().uses_remaining, Some(0));
        assert_eq!(s_feats.iter().find(|f| f.id == "dw").unwrap().uses_remaining, Some(1));
        assert_eq!(s_feats.iter().find(|f| f.id == "nn").unwrap().uses_remaining, Some(1));

        let (long14_json, long14_sum) = apply_dnd5e_rest(&base, RestKind::Long, "2014").unwrap();
        assert_eq!(long14_sum.hp_restored, 18);
        assert_eq!(long14_sum.hit_dice_restored, 2); // floor(5/2) = 2
        assert_eq!(long14_sum.spell_slots_reset, 4);
        assert!(long14_sum.pact_slots_reset);
        assert!(long14_sum.exhaustion_reduced);
        assert_eq!(long14_sum.actions_reset, 3);
        let l14: Map<String, Value> = serde_json::from_str(&long14_json).unwrap();
        assert_eq!(l14.get("hp").and_then(Value::as_i64), Some(30));
        assert_eq!(l14.get("temp_hp").and_then(Value::as_i64), Some(0));
        assert_eq!(l14.get("death_save_successes").and_then(Value::as_i64), Some(0));
        assert_eq!(l14.get("death_save_failures").and_then(Value::as_i64), Some(0));
        assert_eq!(l14.get("hit_dice_remaining").and_then(Value::as_i64), Some(3));
        assert_eq!(l14.get("exhaustion").and_then(Value::as_i64), Some(1));
        assert_eq!(l14.get("spell_slot_1_used").and_then(Value::as_i64), Some(0));
        assert_eq!(l14.get("spell_slot_2_used").and_then(Value::as_i64), Some(0));
        assert_eq!(l14.get("pact_slot_used").and_then(Value::as_i64), Some(0));
        let l14_feats: Vec<SheetAction> =
            serde_json::from_value(l14.get("sheet_features").unwrap().clone()).unwrap();
        assert_eq!(l14_feats.iter().find(|f| f.id == "nn").unwrap().uses_remaining, Some(1));
        assert_eq!(l14_feats.iter().find(|f| f.id == "dw").unwrap().uses_remaining, Some(3));

        let (long24_json, long24_sum) = apply_dnd5e_rest(&base, RestKind::Long, "2024").unwrap();
        assert_eq!(long24_sum.hit_dice_restored, 4); // 2024 restores full hit dice
        let l24: Map<String, Value> = serde_json::from_str(&long24_json).unwrap();
        assert_eq!(l24.get("hit_dice_remaining").and_then(Value::as_i64), Some(5));
    }

    #[test]
    fn sheet_action_is_active_ability_distinguishes_active_from_passive() {
        let base_feature = |id: &str, category: &str, activation: &str| SheetAction {
            id: id.to_string(),
            name: id.to_string(),
            category: category.to_string(),
            activation: activation.to_string(),
            range: String::new(),
            attack_bonus: None,
            attack_type: None,
            save_ability: None,
            save_dc: None,
            save_half_on_success: false,
            damage_parts: Vec::new(),
            healing_formula: None,
            uses_max: None,
            uses_remaining: None,
            recharge: None,
            description: String::new(),
            source_array_key: Some(String::from("sheet_features")),
            external_ref: None,
            spell_level: None,
            prepared: None,
            ritual: false,
            concentration: false,
            upcast_scaling: Vec::new(),
            upcast_note: None,
            attack_ability: None,
            attack_bonus_misc: None,
            damage_bonus_misc: None,
            source_item_id: None,
        };

        // Spells (including utility spells) and attacks are always active.
        let mut utility_spell = base_feature("ddb_spell_1", "spell", "");
        utility_spell.source_array_key = Some(String::from("sheet_spells"));
        assert!(utility_spell.is_active_ability());
        let mut attack = base_feature("ddb_atk_1", "attack", "No Action");
        attack.source_array_key = Some(String::from("sheet_attacks"));
        assert!(attack.is_active_ability());

        // Monster combat actions are active; passive monster traits are passive unless mechanical.
        let mut monster_act = base_feature("actions:claw:0", "action", "");
        monster_act.source_array_key = Some(String::from("actions"));
        assert!(monster_act.is_active_ability());
        let mut monster_trait = base_feature("traits:keen:0", "trait", "Passive");
        monster_trait.source_array_key = Some(String::from("traits"));
        assert!(!monster_trait.is_active_ability());
        monster_trait.uses_max = Some(1);
        assert!(monster_trait.is_active_ability());

        // Custom user-created actions remain active even without dice/uses/activation.
        assert!(base_feature("custom:signal:1", "feature", "").is_active_ability());

        // Active activation labels without dice/uses are active.
        for label in [
            "Action",
            "Bonus Action",
            "Reaction",
            "1 Minute",
            "1 Hour",
            "Special",
        ] {
            assert!(is_active_activation(label), "expected active: {label}");
            assert!(
                base_feature("ddb_act_1", "feature", label).is_active_ability(),
                "expected active feature for activation={label}"
            );
        }

        // Passive labels without mechanical fields are passive.
        for label in ["", "No Action", "None", "Passive", "Feature", "Trait", "Feat"] {
            assert!(!is_active_activation(label), "expected passive: {label}");
            assert!(
                !base_feature("ddb_feat_1", "feature", label).is_active_ability(),
                "expected passive feature for activation={label}"
            );
        }

        // Mechanical execution fields promote otherwise passive labels to active.
        let mut with_uses = base_feature("ddb_act_uses", "feature", "No Action");
        with_uses.uses_max = Some(2);
        assert!(with_uses.is_active_ability());

        let mut with_dmg = base_feature("ddb_act_dmg", "feature", "");
        with_dmg.damage_parts.push(DamagePartSpec {
            formula: String::from("1d6"),
            damage_type: String::from("force"),
        });
        assert!(with_dmg.is_active_ability());

        let mut with_save = base_feature("ddb_act_save", "feature", "Feature");
        with_save.save_ability = Some(String::from("dex"));
        assert!(with_save.is_active_ability());

        let mut with_heal = base_feature("ddb_act_heal", "feature", "Trait");
        with_heal.healing_formula = Some(String::from("1d4+1"));
        assert!(with_heal.is_active_ability());

        let mut with_atk = base_feature("ddb_act_atk", "feature", "Feat");
        with_atk.attack_bonus = Some(5);
        assert!(with_atk.is_active_ability());
    }

    #[test]
    fn spell_slot_planning_and_spending_follow_precedence_and_handle_upcast() {
        let make_spell = |level: Option<i32>, uses_max: Option<i32>| SheetAction {
            id: String::from("spell_test"),
            name: String::from("Ember Ray"),
            category: String::from("spell"),
            activation: String::from("Action"),
            range: String::from("60 ft"),
            attack_bonus: Some(5),
            attack_type: Some(String::from("ranged_spell")),
            save_ability: None,
            save_dc: None,
            save_half_on_success: false,
            damage_parts: Vec::new(),
            healing_formula: None,
            uses_max,
            uses_remaining: uses_max,
            recharge: None,
            description: String::new(),
            source_array_key: Some(String::from("sheet_spells")),
            external_ref: None,
            spell_level: level,
            prepared: Some(true),
            ritual: false,
            concentration: false,
            upcast_scaling: Vec::new(),
            upcast_note: None,
            attack_ability: None,
            attack_bonus_misc: None,
            damage_bonus_misc: None,
            source_item_id: None,
        };

        assert_eq!(action_requires_spell_slot(&make_spell(Some(0), None)), None);
        assert_eq!(action_requires_spell_slot(&make_spell(None, None)), None);
        assert_eq!(action_requires_spell_slot(&make_spell(Some(1), Some(2))), None);
        assert_eq!(action_requires_spell_slot(&make_spell(Some(1), None)), Some(1));

        // Untracked sheet (no max slots) requires no slot spend.
        let empty_sheet: Map<String, Value> = serde_json::from_value(json!({})).unwrap();
        assert!(!sheet_has_any_spell_slots(&empty_sheet));
        assert_eq!(
            plan_spell_slot_spend(&empty_sheet, 1, None, false),
            SpellSlotPlan::NotRequired
        );

        // Precedence: exact standard -> qualifying Pact -> Exhausted (+ upcast options).
        let raw = json!({
            "spell_slot_1_max": 1,
            "spell_slot_1_used": 0,
            "spell_slot_2_max": 1,
            "spell_slot_2_used": 0,
            "spell_slot_3_max": 1,
            "spell_slot_3_used": 1,
            "pact_slot_level": 2,
            "pact_slot_max": 1,
            "pact_slot_used": 0
        })
        .to_string();
        let m0: Map<String, Value> = serde_json::from_str(&raw).unwrap();
        assert!(sheet_has_any_spell_slots(&m0));
        assert_eq!(
            plan_spell_slot_spend(&m0, 1, None, false),
            SpellSlotPlan::Spend(SpellSlotSpend::Standard { level: 1 })
        );
        // Explicit Pact preference picks Pact L2 even when standard L1 and L2 are available.
        assert_eq!(
            plan_spell_slot_spend(&m0, 1, Some(2), true),
            SpellSlotPlan::Spend(SpellSlotSpend::Pact { level: 2 })
        );
        assert_eq!(
            plan_spell_slot_spend(&m0, 1, Some(1), true),
            SpellSlotPlan::Exhausted { min_level: 1 }
        );
        assert_eq!(
            available_cast_slots(&m0, 1),
            vec![
                SpellSlotSpend::Standard { level: 1 },
                SpellSlotSpend::Standard { level: 2 },
                SpellSlotSpend::Pact { level: 2 },
            ]
        );
        assert_eq!(
            available_upcast_slots(&m0, 1),
            vec![
                SpellSlotSpend::Standard { level: 2 },
                SpellSlotSpend::Pact { level: 2 },
            ]
        );
        let after_l1 = spend_spell_slot(&raw, SpellSlotSpend::Standard { level: 1 }).unwrap();
        let m1: Map<String, Value> = serde_json::from_str(&after_l1).unwrap();
        assert_eq!(m1["spell_slot_1_used"].as_i64(), Some(1));
        assert_eq!(
            plan_spell_slot_spend(&m1, 1, None, false),
            SpellSlotPlan::Spend(SpellSlotSpend::Pact { level: 2 })
        );
        let after_pact = spend_spell_slot(&after_l1, SpellSlotSpend::Pact { level: 2 }).unwrap();
        let m2: Map<String, Value> = serde_json::from_str(&after_pact).unwrap();
        assert_eq!(m2["pact_slot_used"].as_i64(), Some(1));
        assert_eq!(
            plan_spell_slot_spend(&m2, 1, None, false),
            SpellSlotPlan::Exhausted { min_level: 1 }
        );
        assert_eq!(
            available_upcast_slots(&m2, 1),
            vec![SpellSlotSpend::Standard { level: 2 }]
        );
        assert_eq!(
            plan_spell_slot_spend(&m2, 1, Some(2), false),
            SpellSlotPlan::Spend(SpellSlotSpend::Standard { level: 2 })
        );
        let after_l2 = spend_spell_slot(&after_pact, SpellSlotSpend::Standard { level: 2 }).unwrap();
        assert!(spend_spell_slot(&after_l2, SpellSlotSpend::Standard { level: 2 }).is_none());
        let m3: Map<String, Value> = serde_json::from_str(&after_l2).unwrap();
        assert_eq!(
            plan_spell_slot_spend(&m3, 1, Some(2), false),
            SpellSlotPlan::Exhausted { min_level: 2 }
        );
        assert!(available_upcast_slots(&m3, 1).is_empty());
    }

    #[test]
    fn formula_scaling_merging_and_cast_level_resolution_work() {
        assert_eq!(scale_formula_by_count("1d6", 3), "3d6");
        assert_eq!(scale_formula_by_count("1d8+2", 2), "2d8+4");
        assert_eq!(scale_formula_by_count("2", 3), "6");
        assert_eq!(scale_formula_by_count("1d4+1d6", 2), "1d4+1d6 + 1d4+1d6");

        assert_eq!(combine_dice_formulas("3d6", "2d6"), "5d6");
        assert_eq!(combine_dice_formulas("2d8+3", "1d8+1"), "3d8+4");
        assert_eq!(combine_dice_formulas("2d8+3", "4"), "2d8+7");
        assert_eq!(combine_dice_formulas("3d6", "1d4"), "3d6 + 1d4");

        let mut per_lvl_spell = SheetAction {
            id: String::from("sp_ember"),
            name: String::from("Ember Ray"),
            category: String::from("spell"),
            activation: String::from("Action"),
            range: String::from("60 ft"),
            attack_bonus: Some(5),
            attack_type: Some(String::from("ranged_spell")),
            save_ability: None,
            save_dc: None,
            save_half_on_success: false,
            damage_parts: vec![DamagePartSpec {
                formula: String::from("3d6"),
                damage_type: String::from("fire"),
            }],
            healing_formula: None,
            uses_max: None,
            uses_remaining: None,
            recharge: None,
            description: String::new(),
            source_array_key: Some(String::from("sheet_spells")),
            external_ref: None,
            spell_level: Some(1),
            prepared: Some(true),
            ritual: false,
            concentration: false,
            upcast_scaling: vec![SpellUpcastScaling {
                mode: UpcastMode::PerSlotLevel,
                target: UpcastTarget::Damage { part_index: 0 },
                per_level_step: 2,
                formula: Some(String::from("1d6")),
                steps: Vec::new(),
            }],
            upcast_note: Some(String::from("+1 target at higher levels")),
            attack_ability: None,
            attack_bonus_misc: None,
            damage_bonus_misc: None,
            source_item_id: None,
        };
        assert_eq!(
            resolve_action_for_cast_level(&per_lvl_spell, 1).damage_parts[0].formula,
            "3d6"
        );
        assert_eq!(
            resolve_action_for_cast_level(&per_lvl_spell, 2).damage_parts[0].formula,
            "3d6"
        );
        assert_eq!(
            resolve_action_for_cast_level(&per_lvl_spell, 3).damage_parts[0].formula,
            "4d6"
        );
        assert_eq!(
            resolve_action_for_cast_level(&per_lvl_spell, 5).damage_parts[0].formula,
            "5d6"
        );

        // Threshold AtSlotLevel scaling on healing.
        per_lvl_spell.damage_parts.clear();
        per_lvl_spell.healing_formula = Some(String::from("1d8+3"));
        per_lvl_spell.upcast_scaling = vec![SpellUpcastScaling {
            mode: UpcastMode::AtSlotLevel,
            target: UpcastTarget::Healing,
            per_level_step: 1,
            formula: None,
            steps: vec![
                UpcastLevelStep {
                    slot_level: 3,
                    formula: String::from("2d8"),
                },
                UpcastLevelStep {
                    slot_level: 5,
                    formula: String::from("4d8"),
                },
            ],
        }];
        assert_eq!(
            resolve_action_for_cast_level(&per_lvl_spell, 2)
                .healing_formula
                .as_deref(),
            Some("1d8+3")
        );
        assert_eq!(
            resolve_action_for_cast_level(&per_lvl_spell, 3)
                .healing_formula
                .as_deref(),
            Some("3d8+3")
        );
        assert_eq!(
            resolve_action_for_cast_level(&per_lvl_spell, 6)
                .healing_formula
                .as_deref(),
            Some("5d8+3")
        );

        // Round-trip serialization preserves upcast fields.
        let json_str = upsert_custom_sheet_action("{}", "sheet_spells", &per_lvl_spell).unwrap();
        let parsed: Map<String, Value> = serde_json::from_str(&json_str).unwrap();
        let extracted = extract_actor_actions(&parsed, &Map::new());
        assert_eq!(extracted[0].upcast_scaling, per_lvl_spell.upcast_scaling);
        assert_eq!(extracted[0].upcast_note, per_lvl_spell.upcast_note);
    }

    #[test]
    fn normalizers_symbolic_tokens_daily_reset_and_pf2e_fallbacks_work() {
        assert_eq!(normalize_save_ability("Dexterity"), Some("dex"));
        assert_eq!(normalize_save_ability("WIS"), Some("wis"));
        assert_eq!(normalize_save_ability("unknown"), None);

        assert_eq!(normalize_activation("bonus_action"), "Bonus Action");
        assert_eq!(normalize_activation("1 action"), "Action");
        assert_eq!(normalize_activation("passive"), "Passive");

        assert_eq!(normalize_recharge("1/Day").as_deref(), Some("Daily"));
        assert_eq!(normalize_recharge("Recharge 5-6").as_deref(), Some("5-6"));
        assert_eq!(
            normalize_recharge("after a Short or Long Rest").as_deref(),
            Some("Short or Long Rest")
        );

        assert_eq!(parse_uses_value(&serde_json::json!(3)), Some(3));
        assert_eq!(parse_uses_value(&serde_json::json!("6 charges")), Some(6));
        assert_eq!(parse_uses_value(&serde_json::json!("three")), Some(3));
        assert_eq!(parse_uses_value(&serde_json::json!("10 days")), None);

        let (scaling, note) = parse_higher_levels_text(
            "When you cast this spell using a spell slot of 2nd level or higher, the healing increases by 1d8 for each slot level above 1st.",
            false,
            true,
        );
        assert_eq!(scaling.len(), 1);
        assert_eq!(scaling[0].mode, UpcastMode::PerSlotLevel);
        assert_eq!(scaling[0].target, UpcastTarget::Healing);
        assert_eq!(scaling[0].formula.as_deref(), Some("1d8"));
        assert!(note.is_some());

        // Dynamic formula tokens + weapon ability/misc attack bonus resolution.
        let sheet: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "level": 5,
            "str": 8,
            "dex": 16,
            "wis": 18,
            "spellcasting_ability": "wis",
            "sheet_spells": [
                {
                    "id": "sp1",
                    "name": "Tide Mend",
                    "level": 1,
                    "healing_formula": "2d4 + spell_mod"
                }
            ],
            "sheet_attacks": [
                {
                    "id": "atk1",
                    "name": "Swift Blade",
                    "attack_type": "melee_weapon",
                    "attack_ability": "finesse",
                    "attack_bonus_misc": 1,
                    "damage_parts": [{ "formula": "1d8 + finesse_mod + 1", "damage_type": "piercing" }]
                },
                {
                    "id": "atk2",
                    "name": "Heavy Club",
                    "attack_type": "melee_weapon",
                    "attack_ability": "str",
                    "damage_parts": [{ "formula": "1d6 + str_mod", "damage_type": "bludgeoning" }]
                }
            ],
            "sheet_features": [
                {
                    "id": "f1",
                    "name": "Dawn Beacon",
                    "level": 9,
                    "uses": "2 charges",
                    "uses_remaining": 0,
                    "recharge": "1/Day"
                }
            ]
        }))
        .unwrap();
        let actions = extract_actor_actions(&sheet, &Map::new());
        let mend = actions.iter().find(|a| a.name == "Tide Mend").unwrap();
        assert_eq!(mend.spell_level, Some(1));
        assert_eq!(mend.healing_formula.as_deref(), Some("2d4+4"));

        let swift = actions.iter().find(|a| a.name == "Swift Blade").unwrap();
        assert_eq!(swift.attack_bonus, Some(7)); // dex +3, prof +3, misc +1
        assert_eq!(swift.damage_parts[0].formula, "1d8+3+1");

        let club = actions.iter().find(|a| a.name == "Heavy Club").unwrap();
        assert_eq!(club.attack_bonus, Some(2)); // str -1, prof +3
        assert_eq!(club.damage_parts[0].formula, "1d6-1");

        let beacon = actions.iter().find(|a| a.name == "Dawn Beacon").unwrap();
        assert_eq!(beacon.spell_level, None); // Non-spell never gets spell_level from "level"
        assert_eq!(beacon.uses_max, Some(2));
        assert_eq!(beacon.recharge.as_deref(), Some("Daily"));

        // Long rest resets "Daily" recharge counters.
        let (rested_json, summary) =
            apply_dnd5e_rest(&Value::Object(sheet).to_string(), RestKind::Long, "2024").unwrap();
        assert_eq!(summary.actions_reset, 1);
        let rested: Map<String, Value> = serde_json::from_str(&rested_json).unwrap();
        assert_eq!(rested["sheet_features"][0]["uses_remaining"], 2);

        // PF2e derived AC and DC fallbacks.
        let pf_derived: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "ac_total": 19,
            "spell_dc": 21
        }))
        .unwrap();
        assert_eq!(extract_actor_ac(&Map::new(), &pf_derived), Some(19));
        let pf_sheet: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "sheet_spells": [{ "id": "pf1", "name": "Arc Wave", "save_ability": "Reflex" }]
        }))
        .unwrap();
        let pf_actions = extract_actor_actions(&pf_sheet, &pf_derived);
        assert_eq!(pf_actions[0].save_dc, Some(21));
    }

    #[test]
    fn item_linked_weapon_and_wand_bonuses_gate_on_equipped_and_attuned() {
        let mut sheet: Map<String, Value> = serde_json::from_value(json!({
            "level": 5,
            "str": 16,
            "int": 16,
            "spellcasting_ability": "int",
            "sheet_inventory": [
                {
                    "id": "inv_frost_blade",
                    "name": "Frost Blade",
                    "quantity": 1,
                    "equipped": false,
                    "attuned": false,
                    "requires_attunement": true,
                    "bonuses": { "attack": 2, "damage": 2 },
                    "compendium_ref": "syn:frost_blade"
                },
                {
                    "id": "inv_legacy_blade",
                    "name": "Legacy Blade",
                    "quantity": 1,
                    "equipped": false,
                    "compendium_ref": "syn:legacy_blade"
                },
                {
                    "id": "inv_ember_wand",
                    "name": "Ember Wand",
                    "quantity": 1,
                    "equipped": false,
                    "attuned": false,
                    "requires_attunement": true,
                    "bonuses": { "spell_attack": 2, "spell_save_dc": 1 },
                    "compendium_ref": "syn:ember_wand"
                }
            ],
            "sheet_attacks": [
                {
                    "id": "syn:frost_blade",
                    "name": "Frost Blade",
                    "attack_type": "melee_weapon",
                    "attack_ability": "str",
                    "attack_bonus_misc": 2,
                    "damage_bonus_misc": 2,
                    "source_item_id": "inv_frost_blade",
                    "damage_parts": [{ "formula": "1d8 + str_mod", "damage_type": "slashing" }]
                },
                {
                    "id": "syn:legacy_blade",
                    "name": "Legacy Blade",
                    "attack_type": "melee_weapon",
                    "attack_ability": "str",
                    "attack_bonus_misc": 1,
                    "damage_parts": [{ "formula": "1d8 + str_mod + 1", "damage_type": "slashing" }]
                },
                {
                    "id": "custom_club",
                    "name": "Custom Club",
                    "attack_type": "melee_weapon",
                    "attack_ability": "str",
                    "attack_bonus_misc": 1,
                    "damage_parts": [{ "formula": "1d6 + str_mod", "damage_type": "bludgeoning" }]
                }
            ],
            "sheet_spells": [
                {
                    "id": "ddb_spell_1",
                    "name": "Baked Bolt",
                    "spell_level": 1,
                    "attack_type": "ranged_spell",
                    "attack_bonus": 6
                },
                {
                    "id": "ddb_spell_2",
                    "name": "Baked Burst",
                    "spell_level": 1,
                    "save_ability": "dex",
                    "save_dc": 14
                },
                {
                    "id": "syn:dyn_bolt",
                    "name": "Dynamic Bolt",
                    "spell_level": 1,
                    "attack_type": "ranged_spell"
                },
                {
                    "id": "syn:dyn_burst",
                    "name": "Dynamic Burst",
                    "spell_level": 1,
                    "save_ability": "dex"
                }
            ]
        }))
        .unwrap();

        let mut derived = Map::new();
        derived.insert(String::from("spell_attack_bonus"), json!(6));
        derived.insert(String::from("spell_save_dc"), json!(14));

        // Initially unequipped & unattuned.
        let acts = extract_actor_actions(&sheet, &derived);
        let frost = acts.iter().find(|a| a.name == "Frost Blade").unwrap();
        assert_eq!(frost.attack_bonus, Some(6)); // str +3, prof +3
        assert_eq!(frost.damage_parts[0].formula, "1d8+3");
        let legacy = acts.iter().find(|a| a.name == "Legacy Blade").unwrap();
        assert_eq!(legacy.attack_bonus, Some(6));
        assert_eq!(legacy.damage_parts[0].formula, "1d8+3");
        let custom = acts.iter().find(|a| a.name == "Custom Club").unwrap();
        assert_eq!(custom.attack_bonus, Some(7)); // unlinked custom keeps +1
        assert_eq!(
            acts.iter().find(|a| a.name == "Baked Bolt").unwrap().attack_bonus,
            Some(6)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Baked Burst").unwrap().save_dc,
            Some(14)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Dynamic Bolt").unwrap().attack_bonus,
            Some(6)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Dynamic Burst").unwrap().save_dc,
            Some(14)
        );

        // Equipped only (attunement still missing on Frost Blade & Ember Wand).
        sheet["sheet_inventory"][0]["equipped"] = json!(true);
        sheet["sheet_inventory"][1]["equipped"] = json!(true);
        sheet["sheet_inventory"][2]["equipped"] = json!(true);
        let acts = extract_actor_actions(&sheet, &derived);
        assert_eq!(
            acts.iter().find(|a| a.name == "Frost Blade").unwrap().attack_bonus,
            Some(6)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Legacy Blade").unwrap().attack_bonus,
            Some(7)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Legacy Blade").unwrap().damage_parts[0].formula,
            "1d8+3+1"
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Baked Bolt").unwrap().attack_bonus,
            Some(6)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Baked Burst").unwrap().save_dc,
            Some(14)
        );

        // Equip + attune all: Frost Blade +2/+2 and Baked Bolt/Burst +2 atk / +1 DC activate.
        // Derived already includes wand bonus for Dynamic Bolt/Burst, so they must NOT double-count.
        sheet["sheet_inventory"][0]["attuned"] = json!(true);
        sheet["sheet_inventory"][2]["attuned"] = json!(true);
        derived.insert(String::from("spell_attack_bonus"), json!(8));
        derived.insert(String::from("spell_save_dc"), json!(15));
        let acts = extract_actor_actions(&sheet, &derived);
        let frost = acts.iter().find(|a| a.name == "Frost Blade").unwrap();
        assert_eq!(frost.attack_bonus, Some(8));
        assert_eq!(frost.damage_parts[0].formula, "1d8+5");
        assert_eq!(
            acts.iter().find(|a| a.name == "Baked Bolt").unwrap().attack_bonus,
            Some(8)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Baked Burst").unwrap().save_dc,
            Some(15)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Dynamic Bolt").unwrap().attack_bonus,
            Some(8)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Dynamic Burst").unwrap().save_dc,
            Some(15)
        );

        // Unequip while keeping attuned: all magic bonuses revert.
        sheet["sheet_inventory"][0]["equipped"] = json!(false);
        sheet["sheet_inventory"][1]["equipped"] = json!(false);
        sheet["sheet_inventory"][2]["equipped"] = json!(false);
        derived.insert(String::from("spell_attack_bonus"), json!(6));
        derived.insert(String::from("spell_save_dc"), json!(14));
        let acts = extract_actor_actions(&sheet, &derived);
        let frost = acts.iter().find(|a| a.name == "Frost Blade").unwrap();
        assert_eq!(frost.attack_bonus, Some(6));
        assert_eq!(frost.damage_parts[0].formula, "1d8+3");
        let legacy = acts.iter().find(|a| a.name == "Legacy Blade").unwrap();
        assert_eq!(legacy.attack_bonus, Some(6));
        assert_eq!(legacy.damage_parts[0].formula, "1d8+3");
        assert_eq!(
            acts.iter().find(|a| a.name == "Baked Bolt").unwrap().attack_bonus,
            Some(6)
        );
        assert_eq!(
            acts.iter().find(|a| a.name == "Baked Burst").unwrap().save_dc,
            Some(14)
        );
    }

    #[test]
    fn cantrip_character_level_scaling_parses_and_resolves_dynamically() {
        // 2014 single-part phrasing.
        let ember_parts = vec![DamagePartSpec {
            formula: String::from("1d10"),
            damage_type: String::from("fire"),
        }];
        let ember_rules = parse_cantrip_scaling_text(
            "Damage increases by 1d10 when you reach 5th level (2d10), 11th level (3d10), and 17th level (4d10).",
            &ember_parts,
        );
        assert_eq!(ember_rules.len(), 1);
        assert_eq!(ember_rules[0].mode, UpcastMode::CharacterLevel);
        assert_eq!(
            ember_rules[0]
                .steps
                .iter()
                .map(|s| (s.slot_level, s.formula.as_str()))
                .collect::<Vec<_>>(),
            vec![(5, "1d10"), (11, "2d10"), (17, "3d10")]
        );

        // 2024 dual-part phrasing.
        let toll_parts = vec![
            DamagePartSpec {
                formula: String::from("1d8"),
                damage_type: String::from("necrotic"),
            },
            DamagePartSpec {
                formula: String::from("1d12"),
                damage_type: String::from("necrotic"),
            },
        ];
        let toll_rules = parse_cantrip_scaling_text(
            "Damage increases by one die when you reach levels 5 (2d8 or 2d12), 11 (3d8 or 3d12), and 17 (4d8 or 4d12).",
            &toll_parts,
        );
        assert_eq!(toll_rules.len(), 2);
        assert_eq!(toll_rules[0].target, UpcastTarget::Damage { part_index: 0 });
        assert_eq!(toll_rules[0].steps[1].formula, "2d8");
        assert_eq!(toll_rules[1].target, UpcastTarget::Damage { part_index: 1 });
        assert_eq!(toll_rules[1].steps[2].formula, "3d12");

        // Descriptive-only beam note produces empty rules.
        assert!(parse_cantrip_scaling_text(
            "The spell creates two beams at level 5, three beams at level 11, and four beams at level 17.",
            &ember_parts,
        )
        .is_empty());

        // Dynamic extraction scales across levels 4 -> 5 -> 11 -> 17 -> 4 without mutating JSON.
        let mut sheet: Map<String, Value> = serde_json::from_value(json!({
            "level": 4,
            "sheet_spells": [
                {
                    "id": "spark_flick",
                    "name": "Spark Flick",
                    "spell_level": 0,
                    "attack_type": "ranged_spell",
                    "damage_parts": [{ "formula": "1d8", "damage_type": "lightning" }],
                    "upcast_scaling": [{
                        "mode": "character_level",
                        "target": { "damage": { "part_index": 0 } },
                        "steps": [
                            { "level": 5, "formula": "1d8" },
                            { "character_level": 11, "formula": "2d8" },
                            { "slot_level": 17, "formula": "3d8" }
                        ]
                    }]
                },
                {
                    "id": "legacy_ember",
                    "name": "Ember Bolt",
                    "spell_level": 0,
                    "damage_parts": [{ "formula": "1d6", "damage_type": "fire" }],
                    "upcast_note": "The damage increases by 1d6 when you reach levels 5 (2d6), 11 (3d6), and 17 (4d6)."
                },
                {
                    "id": "beam_lash",
                    "name": "Beam Lash",
                    "spell_level": 0,
                    "damage_parts": [{ "formula": "1d10", "damage_type": "force" }],
                    "upcast_note": "Creates two beams at level 5, three at level 11, and four at level 17."
                }
            ]
        }))
        .unwrap();

        for (lv, spark_exp, ember_exp) in [
            (4, "1d8", "1d6"),
            (5, "2d8", "2d6"),
            (11, "3d8", "3d6"),
            (17, "4d8", "4d6"),
            (4, "1d8", "1d6"),
        ] {
            sheet["level"] = json!(lv);
            let acts = extract_actor_actions(&sheet, &Map::new());
            let spark = acts.iter().find(|a| a.name == "Spark Flick").unwrap();
            assert_eq!(spark.damage_parts[0].formula, spark_exp);
            assert_eq!(action_requires_spell_slot(spark), None);
            let ember = acts.iter().find(|a| a.name == "Ember Bolt").unwrap();
            assert_eq!(ember.damage_parts[0].formula, ember_exp);
            let beam = acts.iter().find(|a| a.name == "Beam Lash").unwrap();
            assert_eq!(beam.damage_parts[0].formula, "1d10");
            assert!(beam.upcast_note.is_some());
        }
        // Stored base formulas remain unmutated.
        assert_eq!(sheet["sheet_spells"][0]["damage_parts"][0]["formula"], "1d8");
        assert_eq!(sheet["sheet_spells"][1]["damage_parts"][0]["formula"], "1d6");
    }

    #[test]
    fn lair_action_raw_string_fallback_and_active_flag_work() {
        let sheet: Map<String, Value> = serde_json::from_value(json!({
            "lair_actions": [
                "Cinder Geyser: Each creature in the area must make a DC 15 Dexterity saving throw, taking 21 (6d6) fire damage on a failed save, or half as much damage on a successful one.",
                "Noxious Vent. A burst of choking vapor spreads across the cavern.",
                "A tremor shakes the floor. Each creature must succeed on a DC 14 Strength saving throw or fall prone."
            ]
        }))
        .unwrap();
        let acts = extract_actor_actions(&sheet, &Map::new());
        assert_eq!(acts.len(), 3);
        let geyser = &acts[0];
        assert_eq!(geyser.name, "Cinder Geyser");
        assert_eq!(geyser.category, "lair_action");
        assert_eq!(geyser.activation, "Lair Action");
        assert_eq!(geyser.save_ability.as_deref(), Some("dex"));
        assert_eq!(geyser.save_dc, Some(15));
        assert!(geyser.save_half_on_success);
        assert_eq!(geyser.damage_parts.len(), 1);
        assert_eq!(geyser.damage_parts[0].formula, "6d6");
        assert_eq!(geyser.damage_parts[0].damage_type, "fire");
        assert!(geyser.is_active_ability());

        assert_eq!(acts[1].name, "Noxious Vent");
        assert!(acts[1].is_active_ability());

        assert_eq!(acts[2].name, "Lair Action 3");
        assert_eq!(acts[2].save_ability.as_deref(), Some("str"));
        assert_eq!(acts[2].save_dc, Some(14));
        assert!(!acts[2].save_half_on_success);
    }

    #[test]
    fn dnd5e_death_saves_hit_dice_zero_hp_damage_and_concentration_helpers_work() {
        let base_outcome = |nat: i32, total: i32| crate::dice::RollOutcome {
            expression: String::from("1d20"),
            rolls: vec![crate::dice::DieRoll {
                sides: 20,
                value: nat,
                kept: true,
                excluded: false,
                sign: 1,
            }],
            extra_rolls: vec![],
            modifier: total - nat,
            total,
            effect_sides: None,
            effect_dice: vec![],
            effect_overflow: 0,
            all_excluded: false,
            target: None,
            beat_target: None,
            margin_steps: 0,
            degree_step: None,
            nat_shift: false,
            degree: None,
            excluded_face: None,
            excluded_max: None,
            excluded_count: 0,
        };

        let sheet = json!({
            "hp": 0,
            "max_hp": 18,
            "temp_hp": 0,
            "death_save_successes": 1,
            "death_save_failures": 1,
            "hit_dice_max": 3,
            "hit_dice_remaining": 2,
            "concentration_spell": "Ember Ward"
        })
        .to_string();

        // Success (>= 10), failure (< 10), nat 1 (+2 clamped), nat 20 (1 HP + clear).
        let (s_ok, r_ok) = apply_dnd5e_death_save_roll(&sheet, &base_outcome(12, 12)).unwrap();
        assert_eq!((r_ok.successes, r_ok.failures, r_ok.regained_hp), (2, 1, false));
        let (_, r_fail) = apply_dnd5e_death_save_roll(&s_ok, &base_outcome(8, 8)).unwrap();
        assert_eq!((r_fail.successes, r_fail.failures), (2, 2));
        let (_, r_nat1) = apply_dnd5e_death_save_roll(&s_ok, &base_outcome(1, 1)).unwrap();
        assert_eq!((r_nat1.failures, r_nat1.dead), (3, true));
        let (s_20, r_nat20) = apply_dnd5e_death_save_roll(&s_ok, &base_outcome(20, 20)).unwrap();
        assert_eq!(
            (r_nat20.successes, r_nat20.failures, r_nat20.regained_hp),
            (0, 0, true)
        );
        assert_eq!(extract_actor_hp(&s_20), Some((1, 18, 0)));
        let healthy_sheet = json!({
            "hp": 12,
            "max_hp": 18,
            "temp_hp": 0,
            "death_save_successes": 0,
            "death_save_failures": 1
        })
        .to_string();
        let (h_20, h_res) =
            apply_dnd5e_death_save_roll(&healthy_sheet, &base_outcome(20, 20)).unwrap();
        assert_eq!(
            (h_res.successes, h_res.failures, h_res.regained_hp),
            (0, 0, false)
        );
        assert_eq!(extract_actor_hp(&h_20), Some((12, 18, 0)));

        // Hit die recovery decrements remaining, clears death saves from 0 HP, clamps max, rejects when empty.
        let (hd_json, hd_res) = apply_dnd5e_hit_die_recovery(&sheet, 7).unwrap();
        assert_eq!(
            (
                hd_res.actual_healed,
                hd_res.new_hp,
                hd_res.hit_dice_remaining,
                hd_res.death_saves_cleared
            ),
            (7, 7, 1, true)
        );
        let (hd_json2, hd_res2) = apply_dnd5e_hit_die_recovery(&hd_json, 50).unwrap();
        assert_eq!((hd_res2.new_hp, hd_res2.hit_dice_remaining), (18, 0));
        assert!(apply_dnd5e_hit_die_recovery(&hd_json2, 5).is_err());

        // Zero-HP damage failures add +1 or +2 on crit, skip temp-HP absorbed, untracked monsters, and non-dnd5e.
        let (z1, f1) = apply_dnd5e_zero_hp_damage_failure(&sheet, 0, 5, false).unwrap();
        assert_eq!(f1, 2);
        let (_, f2) = apply_dnd5e_zero_hp_damage_failure(&z1, 0, 5, true).unwrap();
        assert_eq!(f2, 3);
        assert!(apply_dnd5e_zero_hp_damage_failure(&sheet, 0, 0, false).is_none());
        let monster = json!({ "actor_kind": "monster", "hp": 0, "max_hp": 20 }).to_string();
        assert!(apply_dnd5e_zero_hp_damage_failure(&monster, 0, 5, false).is_none());
        let plain = json!({ "hp": 0, "max_hp": 20 }).to_string();
        assert!(apply_dnd5e_zero_hp_damage_failure(&plain, 0, 5, false).is_none());

        // Concentration helpers, DC formula, Long Rest clearing, and legacy PendingSaveEffect deserialization.
        assert_eq!(
            extract_concentration_spell(&sheet).as_deref(),
            Some("Ember Ward")
        );
        let cleared = set_concentration_spell(&sheet, None).unwrap();
        assert_eq!(extract_concentration_spell(&cleared), None);
        assert_eq!(concentration_save_dc(6), 10);
        assert_eq!(concentration_save_dc(26), 13);
        let (after_long, _) = apply_dnd5e_rest(&sheet, RestKind::Long, "2024").unwrap();
        assert_eq!(extract_concentration_spell(&after_long), None);
        let legacy_save: PendingSaveEffect = serde_json::from_value(json!({
            "action_name": "Ember Burst",
            "save_ability": "dex",
            "save_half_on_success": true,
            "damage_packets": []
        }))
        .unwrap();
        assert!(!legacy_save.concentration_check);
    }
}
