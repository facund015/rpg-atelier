use crate::character_vault::{DndBeyondSource, LocalCharacter};
use crate::combat::{
    DamagePartSpec, ExternalActionRef, SheetAction, SpellUpcastScaling, UpcastLevelStep,
    UpcastMode, UpcastTarget, DAMAGE_TYPES,
};
use crate::compendium::{CompendiumEntry, CompendiumRegistry};
use crate::inventory::{CurrencyWallet, InventoryItem, ItemStatBonuses};
use crate::system_pack::{assemble_pack, PackError, PackSelection, DEFAULT_SYSTEM_ID};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

pub const DNDBEYOND_SERVICE_HOST: &str = "character-service.dndbeyond.com";
pub const DNDBEYOND_ENDPOINT_PREFIX: &str =
    "https://character-service.dndbeyond.com/character/v5/character/";
pub const ALLOWED_DNDBEYOND_AVATAR_HOSTS: &[&str] = &[
    "dndbeyond.com",
    "www.dndbeyond.com",
    "media.dndbeyond.com",
    "media-waterdeep.cursecdn.com",
];

pub fn dndbeyond_v5_json_url(character_id: u64) -> String {
    format!("{DNDBEYOND_ENDPOINT_PREFIX}{character_id}?includeCustomItems=true")
}

#[derive(Debug, Error)]
pub enum DndBeyondImportError {
    #[error("invalid D&D Beyond character URL or ID: {0}")]
    InvalidTarget(String),
    #[error("invalid D&D Beyond JSON payload: {0}")]
    InvalidJson(String),
    #[error("missing D&D Beyond character data: {0}")]
    MissingCharacterData(String),
    #[error("system pack error: {0}")]
    Pack(#[from] PackError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedDndBeyondTarget {
    pub character_id: u64,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct ImportResult {
    pub character: LocalCharacter,
    pub detected_edition: String,
    pub warnings: Vec<String>,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DndBeyondFieldChange {
    pub label: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DndBeyondUpdateDiff {
    pub stat_changes: Vec<DndBeyondFieldChange>,
    pub added_actions: Vec<String>,
    pub removed_actions: Vec<String>,
    pub updated_actions: Vec<String>,
    pub added_items: Vec<String>,
    pub removed_items: Vec<String>,
    pub preserved_custom_actions: usize,
    pub preserved_custom_items: usize,
    pub avatar_changed: bool,
}

impl DndBeyondUpdateDiff {
    pub fn is_empty(&self) -> bool {
        self.stat_changes.is_empty()
            && self.added_actions.is_empty()
            && self.removed_actions.is_empty()
            && self.updated_actions.is_empty()
            && self.added_items.is_empty()
            && self.removed_items.is_empty()
            && !self.avatar_changed
    }
}

#[derive(Debug, Clone)]
pub struct MergeUpdateResult {
    pub character: LocalCharacter,
    pub diff: DndBeyondUpdateDiff,
}

#[derive(Debug, Clone, Copy)]
struct AbilitySpec {
    id: i64,
    sheet_key: &'static str,
    short: &'static str,
    score_slug: &'static str,
    save_slug: &'static str,
    save_field: &'static str,
}

const ABILITIES: [AbilitySpec; 6] = [
    AbilitySpec {
        id: 1,
        sheet_key: "str",
        short: "STR",
        score_slug: "strength-score",
        save_slug: "strength-saving-throws",
        save_field: "prof_save_str",
    },
    AbilitySpec {
        id: 2,
        sheet_key: "dex",
        short: "DEX",
        score_slug: "dexterity-score",
        save_slug: "dexterity-saving-throws",
        save_field: "prof_save_dex",
    },
    AbilitySpec {
        id: 3,
        sheet_key: "con",
        short: "CON",
        score_slug: "constitution-score",
        save_slug: "constitution-saving-throws",
        save_field: "prof_save_con",
    },
    AbilitySpec {
        id: 4,
        sheet_key: "int",
        short: "INT",
        score_slug: "intelligence-score",
        save_slug: "intelligence-saving-throws",
        save_field: "prof_save_int",
    },
    AbilitySpec {
        id: 5,
        sheet_key: "wis",
        short: "WIS",
        score_slug: "wisdom-score",
        save_slug: "wisdom-saving-throws",
        save_field: "prof_save_wis",
    },
    AbilitySpec {
        id: 6,
        sheet_key: "cha",
        short: "CHA",
        score_slug: "charisma-score",
        save_slug: "charisma-saving-throws",
        save_field: "prof_save_cha",
    },
];

const SKILL_MAP: [(&str, &str, &str); 18] = [
    ("acrobatics", "prof_acrobatics", "exp_acrobatics"),
    (
        "animal-handling",
        "prof_animal_handling",
        "exp_animal_handling",
    ),
    ("arcana", "prof_arcana", "exp_arcana"),
    ("athletics", "prof_athletics", "exp_athletics"),
    ("deception", "prof_deception", "exp_deception"),
    ("history", "prof_history", "exp_history"),
    ("insight", "prof_insight", "exp_insight"),
    ("intimidation", "prof_intimidation", "exp_intimidation"),
    ("investigation", "prof_investigation", "exp_investigation"),
    ("medicine", "prof_medicine", "exp_medicine"),
    ("nature", "prof_nature", "exp_nature"),
    ("perception", "prof_perception", "exp_perception"),
    ("performance", "prof_performance", "exp_performance"),
    ("persuasion", "prof_persuasion", "exp_persuasion"),
    ("religion", "prof_religion", "exp_religion"),
    (
        "sleight-of-hand",
        "prof_sleight_of_hand",
        "exp_sleight_of_hand",
    ),
    ("stealth", "prof_stealth", "exp_stealth"),
    ("survival", "prof_survival", "exp_survival"),
];

const WEAPON_MASTERY_SLUGS: [&str; 8] = [
    "cleave", "graze", "nick", "push", "sap", "slow", "topple", "vex",
];

/// Validates a numeric D&D Beyond character ID or sheet/service URL and maps it strictly
/// to the public `character-service/v5` endpoint.
pub fn normalize_dndbeyond_target(
    input: &str,
) -> Result<NormalizedDndBeyondTarget, DndBeyondImportError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "enter a numeric character ID or D&D Beyond URL",
        )));
    }

    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let character_id = parse_nonzero_id(trimmed)?;
        return Ok(NormalizedDndBeyondTarget {
            character_id,
            url: dndbeyond_v5_json_url(character_id),
        });
    }

    let without_scheme = if let Some(rest) = strip_prefix_ignore_case(trimmed, "https://") {
        rest
    } else if let Some(rest) = strip_prefix_ignore_case(trimmed, "http://") {
        rest
    } else {
        trimmed
    };

    let (authority, raw_path) = match without_scheme.find('/') {
        Some(idx) => (&without_scheme[..idx], &without_scheme[idx + 1..]),
        None => {
            return Err(DndBeyondImportError::InvalidTarget(String::from(
                "URL must include a /characters/<id> path",
            )))
        }
    };

    if authority.contains('@') || authority.contains(':') {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "URL authority must not contain userinfo or custom ports",
        )));
    }

    let host = authority.to_ascii_lowercase();
    let path_no_query = raw_path
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    let segments: Vec<&str> = path_no_query
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();

    let id_str = match host.as_str() {
        "dndbeyond.com" | "www.dndbeyond.com" => match segments.as_slice() {
            ["characters", id, ..] => *id,
            ["profile", _user, "characters", id, ..] => *id,
            ["sheet-pdfs", filename] => parse_sheet_pdf_id(filename)?,
            _ => {
                return Err(DndBeyondImportError::InvalidTarget(String::from(
                    "expected a dndbeyond.com/characters/<id> URL",
                )))
            }
        },
        "ddb.ac" | "www.ddb.ac" => match segments.as_slice() {
            ["characters", id, ..] => *id,
            _ => {
                return Err(DndBeyondImportError::InvalidTarget(String::from(
                    "expected a ddb.ac/characters/<id> URL",
                )))
            }
        },
        DNDBEYOND_SERVICE_HOST => match segments.as_slice() {
            ["character", "v5", "character", id, ..] => *id,
            _ => {
                return Err(DndBeyondImportError::InvalidTarget(String::from(
                    "expected a character-service.dndbeyond.com/character/v5/character/<id> URL",
                )))
            }
        },
        _ => {
            return Err(DndBeyondImportError::InvalidTarget(format!(
                "unsupported host '{host}'; only dndbeyond.com character links are allowed"
            )))
        }
    };

    let character_id = parse_nonzero_id(id_str)?;
    Ok(NormalizedDndBeyondTarget {
        character_id,
        url: dndbeyond_v5_json_url(character_id),
    })
}

/// Validates a numeric D&D Beyond campaign ID or trusted HTTPS / schemeless campaign URL
/// (`/campaigns/<id>` or `/campaigns/join/<id>`) and returns a positive `i64`-representable ID.
pub fn normalize_dndbeyond_campaign_id(input: &str) -> Result<u64, DndBeyondImportError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "enter a numeric campaign ID or D&D Beyond campaign URL",
        )));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "campaign link must not contain whitespace or control characters",
        )));
    }

    let validate_i64_id = |raw: &str| -> Result<u64, DndBeyondImportError> {
        let id = parse_nonzero_id(raw)?;
        if id > i64::MAX as u64 {
            return Err(DndBeyondImportError::InvalidTarget(String::from(
                "campaign ID exceeds supported range",
            )));
        }
        Ok(id)
    };

    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return validate_i64_id(trimmed);
    }

    let without_scheme = if let Some(rest) = strip_prefix_ignore_case(trimmed, "https://") {
        rest
    } else if strip_prefix_ignore_case(trimmed, "http://").is_some() {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "campaign URL must use https://",
        )));
    } else {
        trimmed
    };

    let (authority, raw_path) = match without_scheme.find('/') {
        Some(idx) => (&without_scheme[..idx], &without_scheme[idx + 1..]),
        None => {
            return Err(DndBeyondImportError::InvalidTarget(String::from(
                "URL must include a /campaigns/<id> path",
            )));
        }
    };

    if authority.contains('@') || authority.contains(':') {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "URL authority must not contain userinfo or custom ports",
        )));
    }

    let host = authority.to_ascii_lowercase();
    if !matches!(
        host.as_str(),
        "dndbeyond.com" | "www.dndbeyond.com" | "ddb.ac" | "www.ddb.ac"
    ) {
        return Err(DndBeyondImportError::InvalidTarget(format!(
            "unsupported host '{host}'; only dndbeyond.com and ddb.ac campaign links are allowed"
        )));
    }

    let path_no_query = raw_path.split(['?', '#']).next().unwrap_or_default();
    let segments: Vec<&str> = path_no_query
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let id_str = match segments.as_slice() {
        ["campaigns", "join", id, ..] => *id,
        ["campaigns", id, ..] => *id,
        _ => {
            return Err(DndBeyondImportError::InvalidTarget(String::from(
                "expected a dndbeyond.com/campaigns/<id> or /campaigns/join/<id> URL",
            )));
        }
    };

    validate_i64_id(id_str)
}

fn parse_sheet_pdf_id(filename: &str) -> Result<&str, DndBeyondImportError> {
    let suffix_len = 4;
    if filename.len() <= suffix_len
        || !filename[filename.len() - suffix_len..].eq_ignore_ascii_case(".pdf")
    {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "expected a dndbeyond.com/sheet-pdfs/<name>_<id>.pdf URL",
        )));
    }
    let stem = &filename[..filename.len() - suffix_len];
    let Some((prefix, id)) = stem.rsplit_once('_') else {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "expected a dndbeyond.com/sheet-pdfs/<name>_<id>.pdf URL",
        )));
    };
    if prefix.is_empty() {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "expected a dndbeyond.com/sheet-pdfs/<name>_<id>.pdf URL",
        )));
    }
    Ok(id)
}

/// Validates that an avatar URL uses HTTPS, has no userinfo or custom port,
/// and targets an allowlisted D&D Beyond or CurseCDN host.
pub fn validate_dndbeyond_avatar_url(raw: &str) -> Result<String, DndBeyondImportError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "avatar URL is empty",
        )));
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "avatar URL must not contain whitespace or control characters",
        )));
    }
    let Some(rest) = strip_prefix_ignore_case(trimmed, "https://") else {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "avatar URL must use https://",
        )));
    };
    let Some(slash_idx) = rest.find('/') else {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "avatar URL must include a path",
        )));
    };
    let authority = &rest[..slash_idx];
    let path = &rest[slash_idx + 1..];
    if authority.is_empty() || path.is_empty() {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "avatar URL must include a host and path",
        )));
    }
    if authority.contains('@') || authority.contains(':') {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "avatar URL authority must not contain userinfo or custom ports",
        )));
    }
    let host = authority.to_ascii_lowercase();
    if !ALLOWED_DNDBEYOND_AVATAR_HOSTS.contains(&host.as_str()) {
        return Err(DndBeyondImportError::InvalidTarget(format!(
            "avatar host '{host}' is not allowlisted"
        )));
    }
    Ok(format!("https://{host}/{path}"))
}

fn parse_nonzero_id(raw: &str) -> Result<u64, DndBeyondImportError> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(DndBeyondImportError::InvalidTarget(format!(
            "invalid numeric character ID '{raw}'"
        )));
    }
    let id: u64 = raw.parse().map_err(|_| {
        DndBeyondImportError::InvalidTarget(format!("character ID '{raw}' is out of range"))
    })?;
    if id == 0 {
        return Err(DndBeyondImportError::InvalidTarget(String::from(
            "character ID must be greater than zero",
        )));
    }
    Ok(id)
}

fn strip_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &s[prefix.len()..])
}

/// Parses raw JSON bytes from D&D Beyond `character-service/v5` and maps core fields into a
/// `"dnd5e"` `LocalCharacter` ready for review and saving into the Offline Character Vault.
pub fn parse_dndbeyond_json(bytes: &[u8]) -> Result<ImportResult, DndBeyondImportError> {
    let root: Value = serde_json::from_slice(bytes)
        .map_err(|e| DndBeyondImportError::InvalidJson(e.to_string()))?;
    let root_obj = root.as_object().ok_or_else(|| {
        DndBeyondImportError::InvalidJson(String::from("expected a JSON object at top level"))
    })?;

    let data_obj = if let Some(data_val) = root_obj.get("data") {
        if root_obj.get("success").and_then(Value::as_bool) == Some(false) {
            let msg = root_obj
                .get("message")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("D&D Beyond returned success=false");
            return Err(DndBeyondImportError::MissingCharacterData(msg.to_string()));
        }
        data_val.as_object().ok_or_else(|| {
            DndBeyondImportError::MissingCharacterData(String::from(
                "envelope 'data' field must be an object",
            ))
        })?
    } else {
        root_obj
    };

    const RECOGNIZED_KEYS: [&str; 6] = [
        "name",
        "stats",
        "classes",
        "baseHitPoints",
        "modifiers",
        "race",
    ];
    if !RECOGNIZED_KEYS.iter().any(|k| data_obj.contains_key(*k)) {
        return Err(DndBeyondImportError::MissingCharacterData(String::from(
            "JSON object does not contain recognizable D&D Beyond character fields",
        )));
    }

    let mut warnings = WarningCollector::default();

    let name = match data_obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(n) => n.to_string(),
        None => {
            warnings.push("Character name missing; defaulted to 'Imported Character'.");
            String::from("Imported Character")
        }
    };

    let active_mods = collect_active_modifiers(data_obj);
    let detected_edition = detect_edition(data_obj, &active_mods);

    let mut selection: PackSelection = HashMap::new();
    selection.insert(String::from("edition"), vec![detected_edition.clone()]);
    let (pack, manifest_json, script_src) = assemble_pack(DEFAULT_SYSTEM_ID, &selection)?;
    let mut sheet: Map<String, Value> = pack.default_sheet();

    // Level & classes
    let (level, class_summary, hit_die_size, hit_dice_remaining) =
        extract_classes(data_obj, &mut warnings);
    sheet.insert(String::from("level"), Value::from(level));
    sheet.insert(String::from("class_name"), Value::from(class_summary));
    sheet.insert(String::from("hit_die_size"), Value::from(hit_die_size));
    sheet.insert(
        String::from("hit_dice_remaining"),
        Value::from(hit_dice_remaining),
    );
    sheet.insert(String::from("hit_dice_max"), Value::from(level));

    // Track handled modifier (type, subType) pairs to surface unmapped ones cleanly.
    let mut handled_mods: HashSet<(String, String)> = HashSet::new();

    // Abilities
    let mut ability_scores = [10_i64; 6];
    for (idx, ab) in ABILITIES.iter().enumerate() {
        let base_raw = find_stat_value(data_obj.get("stats"), ab.id).unwrap_or(10);
        let mut set_base = base_raw;
        for m in &active_mods {
            if m.mod_type == "set-base" && m.sub_type == ab.score_slug {
                handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                if let Some(v) = m.value {
                    set_base = set_base.max(v);
                }
            }
        }
        let bonus_stat = find_stat_value(data_obj.get("bonusStats"), ab.id).unwrap_or(0);
        let mut mod_bonus = 0_i64;
        let mut mod_set: Option<i64> = None;
        for m in &active_mods {
            if m.sub_type == ab.score_slug {
                if m.mod_type == "bonus" || m.mod_type == "stacking-bonus" {
                    handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                    mod_bonus += m.value.unwrap_or(0);
                } else if m.mod_type == "set" {
                    handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                    if let Some(v) = m.value {
                        mod_set = Some(mod_set.map_or(v, |prev| prev.max(v)));
                    }
                }
            }
        }

        let mut total = set_base + bonus_stat + mod_bonus;
        if let Some(set_val) = mod_set {
            total = total.max(set_val);
        }
        if let Some(override_val) = find_stat_value(data_obj.get("overrideStats"), ab.id) {
            total = override_val;
            warnings.push(format!(
                "{} score uses an explicit D&D Beyond override ({override_val}).",
                ab.short
            ));
        }
        let clamped = total.clamp(1, 30);
        ability_scores[idx] = clamped;
        sheet.insert(ab.sheet_key.to_string(), Value::from(clamped));
    }

    let dex_mod = ability_mod(ability_scores[1]);
    let con_mod = ability_mod(ability_scores[2]);
    let mut ability_mods = [0_i64; 6];
    for (idx, score) in ability_scores.iter().enumerate() {
        ability_mods[idx] = ability_mod(*score);
    }
    let cv_overrides = parse_character_value_overrides(data_obj, &mut warnings);

    // Hit Points
    let mut hp_per_level_mod = 0_i64;
    let mut hp_flat_mod = 0_i64;
    for m in &active_mods {
        if m.mod_type == "bonus" && m.sub_type == "hit-points-per-level" {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            hp_per_level_mod += m.resolved_value(&ability_mods).unwrap_or(1);
        } else if m.mod_type == "bonus" && m.sub_type == "hit-points" {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            hp_flat_mod += m.resolved_value(&ability_mods).unwrap_or(0);
        }
    }

    let max_hp = if let Some(override_hp) = data_obj
        .get("overrideHitPoints")
        .and_then(Value::as_i64)
        .filter(|v| *v > 0)
    {
        warnings.push(format!(
            "Max HP uses an explicit D&D Beyond override ({override_hp})."
        ));
        override_hp.clamp(1, 999)
    } else {
        let base_hp = data_obj
            .get("baseHitPoints")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| {
                warnings.push("Base hit points missing; defaulted to 10.");
                10
            });
        let bonus_hp = data_obj
            .get("bonusHitPoints")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        (base_hp + con_mod * level + bonus_hp + hp_per_level_mod * level + hp_flat_mod)
            .clamp(1, 999)
    };
    let removed_hp = data_obj
        .get("removedHitPoints")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .max(0);
    let temp_hp = data_obj
        .get("temporaryHitPoints")
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 999);
    let cur_hp = (max_hp - removed_hp).clamp(0, 999);
    sheet.insert(String::from("max_hp"), Value::from(max_hp));
    sheet.insert(String::from("hp"), Value::from(cur_hp));
    sheet.insert(String::from("temp_hp"), Value::from(temp_hp));

    // Armor Class & Shield
    let (base_ac, shield_equipped, shield_bonus) = estimate_ac_and_shield(
        data_obj,
        &active_mods,
        &ability_mods,
        &mut handled_mods,
        &mut warnings,
    );
    sheet.insert(String::from("ac"), Value::from(base_ac));
    sheet.insert(
        String::from("shield_equipped"),
        Value::from(shield_equipped),
    );
    sheet.insert(String::from("shield_bonus"), Value::from(shield_bonus));

    // Speed
    let base_speed = map_pointer(data_obj, &["race", "weightSpeeds", "normal", "walk"])
        .and_then(Value::as_i64)
        .unwrap_or(30);
    let mut speed_bonus = 0_i64;
    let mut speed_set: Option<i64> = None;
    for m in &active_mods {
        if m.sub_type == "speed" || m.sub_type == "innate-speed-walking" {
            if m.mod_type == "bonus" {
                handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                speed_bonus += m.resolved_value(&ability_mods).unwrap_or(0);
            } else if m.mod_type == "set" {
                handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                if let Some(v) = m.resolved_value(&ability_mods) {
                    speed_set = Some(speed_set.map_or(v, |prev| prev.max(v)));
                }
            }
        }
    }
    let effective_speed = if let Some(ov) = cv_overrides.speed_override {
        ov
    } else {
        speed_set.map_or(base_speed + speed_bonus, |s| s.max(base_speed) + speed_bonus)
            + cv_overrides.speed_bonus
    }
    .clamp(0, 200);
    sheet.insert(String::from("speed"), Value::from(effective_speed));

    // Initiative misc bonus
    let mut init_misc = 0_i64;
    for m in &active_mods {
        if m.mod_type == "bonus" && m.sub_type == "initiative" {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            init_misc += m.resolved_value(&ability_mods).unwrap_or(0);
        }
    }
    if let Some(init_ov) = cv_overrides.init_override {
        init_misc = init_ov - dex_mod;
    } else {
        init_misc += cv_overrides.init_bonus;
    }
    sheet.insert(
        String::from("init_misc_bonus"),
        Value::from(init_misc.clamp(-10, 20)),
    );

    // Death saves
    let ds_success = map_pointer(data_obj, &["deathSaves", "successCount"])
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 3);
    let ds_fail = map_pointer(data_obj, &["deathSaves", "failCount"])
        .and_then(Value::as_i64)
        .unwrap_or(0)
        .clamp(0, 3);
    sheet.insert(
        String::from("death_save_successes"),
        Value::from(ds_success),
    );
    sheet.insert(String::from("death_save_failures"), Value::from(ds_fail));
    sheet.insert(
        String::from("exhaustion"),
        Value::from(extract_exhaustion_level(data_obj)),
    );

    // Saving throws
    for ab in ABILITIES {
        let mut has_save = false;
        for m in &active_mods {
            if m.mod_type == "proficiency" && matches_save_slug(m, ab) {
                handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                has_save = true;
            }
        }
        if let Some(&ov) = cv_overrides.save_prof_overrides.get(&ab.id) {
            has_save = ov;
        }
        sheet.insert(ab.save_field.to_string(), Value::from(has_save));
    }
    if cv_overrides.save_misc_bonus != 0 {
        sheet.insert(
            String::from("save_misc_bonus"),
            Value::from(cv_overrides.save_misc_bonus.clamp(-10, 20)),
        );
    }

    // Skills & ability check half-proficiency
    let mut jack_of_all_trades = false;
    for m in &active_mods {
        if matches!(
            m.mod_type.as_str(),
            "half-proficiency" | "half-proficiency-round-up"
        ) && m.matches_slug("ability-checks")
        {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            jack_of_all_trades = true;
        }
    }
    sheet.insert(
        String::from("jack_of_all_trades"),
        Value::from(jack_of_all_trades),
    );

    for (slug, prof_field, exp_field) in SKILL_MAP {
        let mut has_prof = false;
        let mut has_exp = false;
        for m in &active_mods {
            if m.matches_slug(slug) {
                match m.mod_type.as_str() {
                    "proficiency" => {
                        handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                        has_prof = true;
                    }
                    "expertise" | "twice-proficiency" => {
                        handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                        has_exp = true;
                        has_prof = true;
                    }
                    "half-proficiency" | "half-proficiency-round-up" => {
                        handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                        warnings.push(format!(
                            "Half-proficiency on skill '{slug}' is not represented separately; review skill bonus in sheet."
                        ));
                    }
                    _ => {}
                }
            }
        }
        sheet.insert(prof_field.to_string(), Value::from(has_prof));
        sheet.insert(exp_field.to_string(), Value::from(has_exp));
    }

    apply_choice_skill_fallbacks(data_obj, &mut sheet);
    apply_character_value_skill_overrides(data_obj, &mut sheet, &mut warnings);

    // Identity fields
    let race_name = extract_race_name(data_obj);
    let background_name = extract_background_name(data_obj);
    let inspiration = data_obj
        .get("inspiration")
        .and_then(Value::as_bool)
        .or_else(|| data_obj.get("heroicInspiration").and_then(Value::as_bool))
        .unwrap_or(false);
    let (origin_feats, _general_feats) = extract_feat_names(data_obj);

    sheet.insert(String::from("background"), Value::from(background_name));
    if detected_edition == "2024" {
        sheet.insert(String::from("species"), Value::from(race_name));
        sheet.insert(
            String::from("origin_feat"),
            Value::from(origin_feats.join(", ")),
        );
        sheet.insert(String::from("heroic_inspiration"), Value::from(inspiration));
        sheet.insert(String::from("general_feats"), Value::from(""));

        let masteries = extract_weapon_masteries(data_obj, &active_mods, &mut handled_mods);
        if let Some(primary) = masteries
            .iter()
            .find(|m| WEAPON_MASTERY_SLUGS.contains(&m.to_ascii_lowercase().as_str()))
        {
            sheet.insert(
                String::from("weapon_mastery_primary"),
                Value::from(primary.to_ascii_lowercase()),
            );
        }
        if !masteries.is_empty() {
            sheet.insert(
                String::from("weapon_masteries"),
                Value::from(masteries.join(", ")),
            );
        }
    } else {
        sheet.insert(String::from("race"), Value::from(race_name));
        sheet.insert(
            String::from("alignment"),
            Value::from(extract_alignment(data_obj)),
        );
        sheet.insert(String::from("inspiration"), Value::from(inspiration));
        sheet.insert(String::from("feats_notes"), Value::from(""));
    }

    // Structured v0.4 sheet data: currency, defenses, inventory, attacks, spells, and features.
    let prof_bonus = 2 + ((level.max(1) - 1) / 4);

    // Spellcasting ability, misc bonus, regular spell slots (1-9), and Pact Magic slots.
    if let Some(cast_ability) = extract_primary_spellcasting_ability(data_obj) {
        sheet.insert(String::from("spellcasting_ability"), Value::from(cast_ability));
    }
    let grants = extract_item_grants(data_obj, &mut handled_mods);
    let mut spell_misc_bonus = 0_i64;
    for m in &active_mods {
        if m.mod_type == "bonus"
            && (m.matches_slug("spell-attacks")
                || m.matches_slug("spell-attack")
                || m.matches_slug("spell-save-dc"))
        {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            if m.is_item_bucket
                && m.component_id
                    .is_some_and(|cid| grants.inventory_def_ids.contains(&cid))
            {
                continue;
            }
            spell_misc_bonus += m.resolved_value(&ability_mods).unwrap_or(0);
        }
    }
    let clamped_spell_misc = spell_misc_bonus.clamp(-5, 10);
    if clamped_spell_misc != 0 {
        sheet.insert(
            String::from("spell_misc_bonus"),
            Value::from(clamped_spell_misc),
        );
    }
    extract_spell_and_pact_slots(data_obj, &mut sheet);

    extract_character_defenses(data_obj, &mut sheet, &mut handled_mods);
    extract_currency(data_obj, &mut sheet);

    let (inventory_items, mut sheet_attacks, item_use_features) = extract_inventory_and_weapons(
        data_obj,
        &active_mods,
        &grants,
        &ability_mods,
        prof_bonus,
        &cv_overrides,
        &mut handled_mods,
    );
    if !inventory_items.is_empty() {
        if let Ok(val) = serde_json::to_value(&inventory_items) {
            sheet.insert(String::from("sheet_inventory"), val);
        }
    }

    let (custom_attacks, mut sheet_features) =
        extract_custom_actions(data_obj, &ability_mods, prof_bonus);
    sheet_attacks.extend(custom_attacks);
    sheet_features.extend(item_use_features);

    let mut sheet_spells = extract_spells(data_obj, &ability_mods, prof_bonus, clamped_spell_misc);
    extract_actions_and_traits(data_obj, &ability_mods, prof_bonus, &mut sheet_features);

    apply_action_character_value_overrides(&mut sheet_attacks, &cv_overrides);
    apply_action_character_value_overrides(&mut sheet_spells, &cv_overrides);
    apply_action_character_value_overrides(&mut sheet_features, &cv_overrides);

    if !sheet_attacks.is_empty() {
        if let Ok(val) = serde_json::to_value(&sheet_attacks) {
            sheet.insert(String::from("sheet_attacks"), val);
        }
    }
    if !sheet_spells.is_empty() {
        if let Ok(val) = serde_json::to_value(&sheet_spells) {
            sheet.insert(String::from("sheet_spells"), val);
        }
    }
    if !sheet_features.is_empty() {
        if let Ok(val) = serde_json::to_value(&sheet_features) {
            sheet.insert(String::from("sheet_features"), val);
        }
    }

    // Collect deduplicated warnings for any remaining unmapped modifiers.
    for m in &active_mods {
        let key = (m.mod_type.clone(), m.sub_type.clone());
        if handled_mods.contains(&key) {
            continue;
        }
        if is_modifier_noise(&m.mod_type, &m.sub_type) {
            continue;
        }
        warnings.push(format!(
            "Unmapped D&D Beyond modifier ({}: {}) was not auto-applied.",
            m.mod_type, m.sub_type
        ));
    }

    let sheet_json = serde_json::to_string(&Value::Object(sheet))
        .map_err(|e| DndBeyondImportError::InvalidJson(e.to_string()))?;

    let ddb_character_id = data_obj
        .get("id")
        .and_then(Value::as_u64)
        .filter(|&id| id > 0);
    let ddb_campaign_id = map_pointer(data_obj, &["campaign", "id"])
        .and_then(Value::as_u64)
        .filter(|&id| id > 0);
    let avatar_url = map_pointer(data_obj, &["decorations", "avatarUrl"])
        .and_then(Value::as_str)
        .or_else(|| data_obj.get("avatarUrl").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let dndbeyond_source = ddb_character_id.map(|character_id| DndBeyondSource {
        character_id,
        campaign_id: ddb_campaign_id,
        avatar_url: avatar_url.clone(),
        last_synced_at: None,
        sync_outbound: false,
        sync_inbound: false,
    });

    let character = LocalCharacter {
        id: String::new(),
        profile_id: String::new(),
        name,
        system_id: pack.manifest.id,
        setup_selection: selection,
        edition: Some(detected_edition.clone()),
        manifest_json,
        script_src,
        sheet_json,
        compendium_snapshots: Vec::new(),
        local_rev: 1,
        links: Vec::new(),
        dndbeyond_source,
        portrait_asset_hash: None,
        created_at: 0,
        updated_at: 0,
    };

    Ok(ImportResult {
        character,
        detected_edition,
        warnings: warnings.into_vec(),
        avatar_url,
    })
}

/// Switches a reviewed/imported `"dnd5e"` character between `"2014"` and `"2024"` edition setups,
/// re-assembling its pack manifest while preserving shared and edition-equivalent fields.
pub fn set_imported_character_edition(
    character: &mut LocalCharacter,
    edition: &str,
) -> Result<(), DndBeyondImportError> {
    let target_ed = match edition.trim() {
        "2024" => "2024",
        "2014" => "2014",
        other => {
            return Err(DndBeyondImportError::InvalidTarget(format!(
                "unsupported D&D edition '{other}'"
            )))
        }
    };

    let mut selection = character.setup_selection.clone();
    selection.insert(String::from("edition"), vec![target_ed.to_string()]);
    let (pack, manifest_json, script_src) = assemble_pack(DEFAULT_SYSTEM_ID, &selection)?;

    let existing: Map<String, Value> =
        serde_json::from_str(&character.sheet_json).unwrap_or_default();
    let mut merged = pack.default_sheet();
    const STRUCTURED_SHEET_KEYS: [&str; 8] = [
        "sheet_attacks",
        "sheet_spells",
        "sheet_features",
        "sheet_inventory",
        "currency",
        "damage_resistances",
        "damage_vulnerabilities",
        "damage_immunities",
    ];
    for (k, v) in &existing {
        if merged.contains_key(k) || STRUCTURED_SHEET_KEYS.contains(&k.as_str()) {
            merged.insert(k.clone(), v.clone());
        }
    }

    if target_ed == "2024" {
        copy_if_missing_nonempty(&existing, &mut merged, "race", "species");
        copy_if_missing_bool(&existing, &mut merged, "inspiration", "heroic_inspiration");
        copy_if_missing_nonempty(&existing, &mut merged, "feats_notes", "general_feats");
    } else {
        copy_if_missing_nonempty(&existing, &mut merged, "species", "race");
        copy_if_missing_bool(&existing, &mut merged, "heroic_inspiration", "inspiration");
        copy_if_missing_nonempty(&existing, &mut merged, "general_feats", "feats_notes");
    }

    character.setup_selection = selection;
    character.edition = Some(target_ed.to_string());
    character.manifest_json = manifest_json;
    character.script_src = script_src;
    character.sheet_json = serde_json::to_string(&Value::Object(merged))
        .map_err(|e| DndBeyondImportError::InvalidJson(e.to_string()))?;
    Ok(())
}

fn copy_if_missing_nonempty(
    src: &Map<String, Value>,
    dst: &mut Map<String, Value>,
    from_key: &str,
    to_key: &str,
) {
    let dst_empty = dst
        .get(to_key)
        .and_then(Value::as_str)
        .is_none_or(|s| s.trim().is_empty());
    if dst_empty {
        if let Some(val) = src
            .get(from_key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            dst.insert(to_key.to_string(), Value::from(val));
        }
    }
}

/// Merges a freshly parsed D&D Beyond character into an existing vault character,
/// refreshing D&D Beyond-sourced stats and entries while preserving local play state,
/// custom non-DDB entries, local notes, edition, campaign links, and sync flags.
pub fn merge_dndbeyond_update(
    existing: &LocalCharacter,
    incoming: &LocalCharacter,
    now: u64,
) -> Result<MergeUpdateResult, DndBeyondImportError> {
    let mut adapted_incoming = incoming.clone();
    if let Some(existing_ed) = existing.edition.as_deref() {
        let target_ed = existing_ed.trim();
        if (target_ed == "2014" || target_ed == "2024")
            && adapted_incoming.edition.as_deref() != Some(target_ed)
        {
            set_imported_character_edition(&mut adapted_incoming, target_ed)?;
        }
    }

    let existing_sheet: Map<String, Value> =
        serde_json::from_str(&existing.sheet_json).unwrap_or_default();
    let incoming_sheet: Map<String, Value> =
        serde_json::from_str(&adapted_incoming.sheet_json).unwrap_or_default();
    let mut merged_sheet = existing_sheet.clone();

    let mut refresh_keys: Vec<&str> = vec![
        "level",
        "class_name",
        "max_hp",
        "hit_dice_max",
        "hit_die_size",
        "ac",
        "shield_equipped",
        "shield_bonus",
        "speed",
        "init_misc_bonus",
        "str",
        "dex",
        "con",
        "int",
        "wis",
        "cha",
        "jack_of_all_trades",
        "save_misc_bonus",
        "spellcasting_ability",
        "spell_misc_bonus",
        "spell_slot_1_max",
        "spell_slot_2_max",
        "spell_slot_3_max",
        "spell_slot_4_max",
        "spell_slot_5_max",
        "spell_slot_6_max",
        "spell_slot_7_max",
        "spell_slot_8_max",
        "spell_slot_9_max",
        "pact_slot_level",
        "pact_slot_max",
        "race",
        "species",
        "background",
        "alignment",
        "origin_feat",
        "weapon_mastery_primary",
        "weapon_masteries",
        "damage_resistances",
        "damage_vulnerabilities",
        "damage_immunities",
    ];
    for ab in &ABILITIES {
        refresh_keys.push(ab.save_field);
    }
    for &(_, prof_key, exp_key) in &SKILL_MAP {
        refresh_keys.push(prof_key);
        refresh_keys.push(exp_key);
    }

    for key in refresh_keys {
        if let Some(val) = incoming_sheet.get(key) {
            merged_sheet.insert(key.to_string(), val.clone());
        }
    }

    // Preserve non-empty local notes; only seed from incoming when local is blank.
    for notes_key in ["feats_notes", "general_feats"] {
        copy_if_missing_nonempty(&incoming_sheet, &mut merged_sheet, notes_key, notes_key);
    }

    // Preserve local HP clamped to the new maximum.
    if let Some(new_max_hp) = merged_sheet.get("max_hp").and_then(Value::as_i64) {
        if new_max_hp > 0 {
            let prev_hp = existing_sheet
                .get("hp")
                .and_then(Value::as_i64)
                .unwrap_or(new_max_hp);
            merged_sheet.insert(String::from("hp"), Value::from(prev_hp.clamp(0, new_max_hp)));
        }
    }

    // Preserve local remaining hit dice clamped to the new maximum.
    if let Some(new_hd_max) = merged_sheet.get("hit_dice_max").and_then(Value::as_i64) {
        if new_hd_max >= 0 {
            let prev_hd = existing_sheet
                .get("hit_dice_remaining")
                .and_then(Value::as_i64)
                .unwrap_or(new_hd_max);
            merged_sheet.insert(
                String::from("hit_dice_remaining"),
                Value::from(prev_hd.clamp(0, new_hd_max)),
            );
        }
    }

    // Preserve local used spell and pact slots clamped to the new maximums.
    for lvl in 1..=9 {
        let max_key = format!("spell_slot_{lvl}_max");
        let used_key = format!("spell_slot_{lvl}_used");
        if let Some(new_max) = merged_sheet.get(&max_key).and_then(Value::as_i64) {
            let prev_used = existing_sheet
                .get(&used_key)
                .and_then(Value::as_i64)
                .unwrap_or(0);
            merged_sheet.insert(used_key, Value::from(prev_used.clamp(0, new_max.max(0))));
        }
    }
    if let Some(new_pact_max) = merged_sheet.get("pact_slot_max").and_then(Value::as_i64) {
        let prev_pact_used = existing_sheet
            .get("pact_slot_used")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        merged_sheet.insert(
            String::from("pact_slot_used"),
            Value::from(prev_pact_used.clamp(0, new_pact_max.max(0))),
        );
    }

    let mut diff = DndBeyondUpdateDiff::default();

    for (key, label) in [
        ("level", "Level"),
        ("class_name", "Class"),
        ("max_hp", "Max HP"),
        ("ac", "AC"),
        ("speed", "Speed"),
        ("str", "STR"),
        ("dex", "DEX"),
        ("con", "CON"),
        ("int", "INT"),
        ("wis", "WIS"),
        ("cha", "CHA"),
        ("species", "Species"),
        ("race", "Race"),
    ] {
        let before = format_diff_value(existing_sheet.get(key));
        let after = format_diff_value(merged_sheet.get(key));
        if before != after && (!before.is_empty() || !after.is_empty()) {
            diff.stat_changes.push(DndBeyondFieldChange {
                label: String::from(label),
                before,
                after,
            });
        }
    }

    for array_key in ["sheet_attacks", "sheet_spells", "sheet_features"] {
        let merged_actions = merge_action_array(
            existing_sheet.get(array_key),
            incoming_sheet.get(array_key),
            &mut diff,
        );
        if merged_actions.is_empty() {
            merged_sheet.remove(array_key);
        } else if let Ok(val) = serde_json::to_value(merged_actions) {
            merged_sheet.insert(array_key.to_string(), val);
        }
    }

    let merged_inventory = merge_inventory_array(
        existing_sheet.get("sheet_inventory"),
        incoming_sheet.get("sheet_inventory"),
        &mut diff,
    );
    if merged_inventory.is_empty() {
        merged_sheet.remove("sheet_inventory");
    } else if let Ok(val) = serde_json::to_value(merged_inventory) {
        merged_sheet.insert(String::from("sheet_inventory"), val);
    }

    let prev_src = existing.dndbeyond_source.as_ref();
    let inc_src = adapted_incoming.dndbeyond_source.as_ref();
    let new_avatar_url = match inc_src {
        Some(src) => src.avatar_url.clone(),
        None => prev_src.and_then(|s| s.avatar_url.clone()),
    };
    let prev_avatar_url = prev_src.and_then(|s| s.avatar_url.as_deref());
    diff.avatar_changed = new_avatar_url.is_some()
        && (new_avatar_url.as_deref() != prev_avatar_url || existing.portrait_asset_hash.is_none());

    let dndbeyond_source = inc_src
        .map(|s| s.character_id)
        .or_else(|| prev_src.map(|s| s.character_id))
        .map(|character_id| DndBeyondSource {
            character_id,
            campaign_id: match inc_src {
                Some(src) => src.campaign_id,
                None => prev_src.and_then(|s| s.campaign_id),
            },
            avatar_url: new_avatar_url,
            last_synced_at: Some(now),
            sync_outbound: prev_src.is_some_and(|s| s.sync_outbound),
            sync_inbound: prev_src.is_some_and(|s| s.sync_inbound),
        });

    let sheet_json = serde_json::to_string(&Value::Object(merged_sheet))
        .map_err(|e| DndBeyondImportError::InvalidJson(e.to_string()))?;

    let merged_char = LocalCharacter {
        id: existing.id.clone(),
        profile_id: existing.profile_id.clone(),
        name: if adapted_incoming.name.trim().is_empty() {
            existing.name.clone()
        } else {
            adapted_incoming.name
        },
        system_id: if existing.system_id.trim().is_empty() {
            adapted_incoming.system_id
        } else {
            existing.system_id.clone()
        },
        setup_selection: adapted_incoming.setup_selection,
        edition: adapted_incoming.edition.or_else(|| existing.edition.clone()),
        manifest_json: adapted_incoming.manifest_json,
        script_src: adapted_incoming.script_src,
        sheet_json,
        compendium_snapshots: existing.compendium_snapshots.clone(),
        local_rev: existing.local_rev,
        links: existing.links.clone(),
        dndbeyond_source,
        portrait_asset_hash: existing.portrait_asset_hash.clone(),
        created_at: existing.created_at,
        updated_at: now,
    };

    Ok(MergeUpdateResult {
        character: merged_char,
        diff,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundLiveSyncResult {
    pub updated_sheet_json: String,
    pub changed: bool,
    pub summary_parts: Vec<String>,
}

fn extract_exhaustion_level(data: &Map<String, Value>) -> i64 {
    let Some(conditions) = data.get("conditions").and_then(Value::as_array) else {
        return 0;
    };
    for cond in conditions {
        let Some(obj) = cond.as_object() else {
            continue;
        };
        if obj.get("id").and_then(Value::as_i64) == Some(4) {
            let level = match obj.get("level") {
                Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
                Some(Value::Null) | None => 1,
                _ => 0,
            };
            return level.clamp(0, 6);
        }
    }
    0
}

fn update_live_i64(
    merged: &mut Map<String, Value>,
    incoming: &Map<String, Value>,
    key: &str,
) -> bool {
    let Some(new_val) = incoming.get(key).and_then(Value::as_i64) else {
        return false;
    };
    let old_val = merged.get(key).and_then(Value::as_i64);
    if old_val == Some(new_val) {
        return false;
    }
    merged.insert(key.to_string(), Value::from(new_val));
    true
}

fn is_ddb_managed_action(act: &SheetAction) -> bool {
    act.external_ref.is_some() || act.id.starts_with("ddb_") || act.id.starts_with("ddb:")
}

/// Applies live D&D Beyond play-state fields onto an existing sheet JSON without overwriting
/// custom non-DDB actions, custom inventory items, local notes, or structural build fields.
pub fn apply_ddb_inbound_live_sync(
    existing_sheet_json: &str,
    existing_edition: Option<&str>,
    incoming_bytes: &[u8],
) -> Result<InboundLiveSyncResult, DndBeyondImportError> {
    let mut incoming = parse_dndbeyond_json(incoming_bytes)?;
    if let Some(ed) = existing_edition.map(str::trim) {
        if (ed == "2014" || ed == "2024") && incoming.character.edition.as_deref() != Some(ed) {
            set_imported_character_edition(&mut incoming.character, ed)?;
        }
    }

    let existing_sheet: Map<String, Value> =
        serde_json::from_str(existing_sheet_json).unwrap_or_default();
    let incoming_sheet: Map<String, Value> =
        serde_json::from_str(&incoming.character.sheet_json).unwrap_or_default();
    let mut merged = existing_sheet.clone();
    let mut changed = false;
    let mut summary_parts = Vec::new();

    // Hit points
    let mut hp_changed = false;
    hp_changed |= update_live_i64(&mut merged, &incoming_sheet, "max_hp");
    hp_changed |= update_live_i64(&mut merged, &incoming_sheet, "hp");
    hp_changed |= update_live_i64(&mut merged, &incoming_sheet, "temp_hp");
    if hp_changed {
        changed = true;
        let hp = merged.get("hp").and_then(Value::as_i64).unwrap_or(0);
        let max_hp = merged.get("max_hp").and_then(Value::as_i64).unwrap_or(0);
        let tmp = merged.get("temp_hp").and_then(Value::as_i64).unwrap_or(0);
        if tmp > 0 {
            summary_parts.push(format!("HP {hp}/{max_hp} (+{tmp} temp)"));
        } else {
            summary_parts.push(format!("HP {hp}/{max_hp}"));
        }
    }

    // Death saves
    let mut ds_changed = false;
    ds_changed |= update_live_i64(&mut merged, &incoming_sheet, "death_save_successes");
    ds_changed |= update_live_i64(&mut merged, &incoming_sheet, "death_save_failures");
    if ds_changed {
        changed = true;
        let s = merged
            .get("death_save_successes")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let f = merged
            .get("death_save_failures")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        summary_parts.push(format!("Death saves {s}/{f}"));
    }

    // Regular spell slots (1-9)
    let mut slots_changed = false;
    for lvl in 1..=9 {
        slots_changed |= update_live_i64(&mut merged, &incoming_sheet, &format!("spell_slot_{lvl}_max"));
        slots_changed |=
            update_live_i64(&mut merged, &incoming_sheet, &format!("spell_slot_{lvl}_used"));
    }
    if slots_changed {
        changed = true;
        summary_parts.push(String::from("spell slots"));
    }

    // Pact magic slots
    let mut pact_changed = false;
    pact_changed |= update_live_i64(&mut merged, &incoming_sheet, "pact_slot_level");
    pact_changed |= update_live_i64(&mut merged, &incoming_sheet, "pact_slot_max");
    pact_changed |= update_live_i64(&mut merged, &incoming_sheet, "pact_slot_used");
    if pact_changed {
        changed = true;
        summary_parts.push(String::from("pact slots"));
    }

    // Currency (compare parsed wallets so JSON key order never causes false diffs)
    if incoming_sheet.contains_key("currency") {
        let old_wallet = crate::inventory::extract_currency(existing_sheet_json);
        let new_wallet = crate::inventory::extract_currency(&incoming.character.sheet_json);
        if old_wallet != new_wallet {
            if let Ok(val) = serde_json::to_value(new_wallet) {
                merged.insert(String::from("currency"), val);
                changed = true;
                summary_parts.push(String::from("currency"));
            }
        }
    }

    // Inspiration / Heroic Inspiration
    let use_heroic = existing_edition.map(str::trim) == Some("2024")
        || existing_sheet.contains_key("heroic_inspiration");
    let insp_key = if use_heroic {
        "heroic_inspiration"
    } else {
        "inspiration"
    };
    if let Some(new_insp) = incoming_sheet
        .get(insp_key)
        .or_else(|| incoming_sheet.get("inspiration"))
        .or_else(|| incoming_sheet.get("heroic_inspiration"))
        .and_then(Value::as_bool)
    {
        if existing_sheet.get(insp_key).and_then(Value::as_bool) != Some(new_insp) {
            merged.insert(insp_key.to_string(), Value::from(new_insp));
            changed = true;
            summary_parts.push(String::from(if new_insp {
                "inspiration on"
            } else {
                "inspiration off"
            }));
        }
    }

    // Exhaustion
    if update_live_i64(&mut merged, &incoming_sheet, "exhaustion") {
        changed = true;
        let lvl = merged.get("exhaustion").and_then(Value::as_i64).unwrap_or(0);
        summary_parts.push(format!("exhaustion {lvl}"));
    }

    // Limited-use counters on DDB-managed actions only
    let mut uses_changed = false;
    for array_key in ["sheet_attacks", "sheet_spells", "sheet_features"] {
        let Some(existing_val) = existing_sheet.get(array_key) else {
            continue;
        };
        let mut existing_actions = parse_action_array(Some(existing_val));
        let incoming_actions = parse_action_array(incoming_sheet.get(array_key));
        if existing_actions.is_empty() || incoming_actions.is_empty() {
            continue;
        }

        let mut by_ext_ref: HashMap<(i64, i64), &SheetAction> = HashMap::new();
        let mut by_id: HashMap<&str, &SheetAction> = HashMap::new();
        let mut by_name_counts: HashMap<String, usize> = HashMap::new();
        let mut by_name: HashMap<String, &SheetAction> = HashMap::new();
        for inc in &incoming_actions {
            if let Some(ext) = inc.external_ref {
                by_ext_ref.insert((ext.id, ext.entity_type_id), inc);
            }
            if inc.id.starts_with("ddb_") || inc.id.starts_with("ddb:") {
                by_id.insert(inc.id.as_str(), inc);
            }
            let norm = normalize_slug(&inc.name);
            if !norm.is_empty() {
                *by_name_counts.entry(norm.clone()).or_insert(0) += 1;
                by_name.insert(norm, inc);
            }
        }

        let mut array_modified = false;
        for act in &mut existing_actions {
            if !is_ddb_managed_action(act) {
                continue;
            }
            let matched = act
                .external_ref
                .and_then(|ext| by_ext_ref.get(&(ext.id, ext.entity_type_id)).copied())
                .or_else(|| by_id.get(act.id.as_str()).copied())
                .or_else(|| {
                    let norm = normalize_slug(&act.name);
                    if by_name_counts.get(&norm) == Some(&1) {
                        by_name.get(&norm).copied()
                    } else {
                        None
                    }
                });
            let Some(inc) = matched else {
                continue;
            };
            if inc.uses_max.is_some() || inc.uses_remaining.is_some() {
                if act.uses_max != inc.uses_max || act.uses_remaining != inc.uses_remaining {
                    act.uses_max = inc.uses_max;
                    act.uses_remaining = inc.uses_remaining;
                    array_modified = true;
                    uses_changed = true;
                }
            }
        }
        if array_modified {
            if let Ok(val) = serde_json::to_value(existing_actions) {
                merged.insert(array_key.to_string(), val);
            }
        }
    }
    if uses_changed {
        changed = true;
        summary_parts.push(String::from("limited uses"));
    }

    let updated_sheet_json = if changed {
        serde_json::to_string(&Value::Object(merged))
            .map_err(|e| DndBeyondImportError::InvalidJson(e.to_string()))?
    } else {
        existing_sheet_json.to_string()
    };

    Ok(InboundLiveSyncResult {
        updated_sheet_json,
        changed,
        summary_parts,
    })
}

fn format_diff_value(val: Option<&Value>) -> String {
    match val {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => {
            if *b {
                String::from("yes")
            } else {
                String::from("no")
            }
        }
        Some(other) => other.to_string(),
    }
}

fn parse_action_array(val: Option<&Value>) -> Vec<SheetAction> {
    val.and_then(|v| serde_json::from_value::<Vec<SheetAction>>(v.clone()).ok())
        .unwrap_or_default()
}

fn action_fallback_key(act: &SheetAction) -> (String, String) {
    (
        act.category.trim().to_ascii_lowercase(),
        normalize_slug(&act.name),
    )
}

fn action_fields_changed(prev: &SheetAction, next: &SheetAction) -> bool {
    prev.name != next.name
        || prev.activation != next.activation
        || prev.range != next.range
        || prev.attack_bonus != next.attack_bonus
        || prev.save_ability != next.save_ability
        || prev.save_dc != next.save_dc
        || prev.damage_parts != next.damage_parts
        || prev.healing_formula != next.healing_formula
        || prev.uses_max != next.uses_max
        || prev.recharge != next.recharge
        || prev.description != next.description
        || prev.external_ref != next.external_ref
        || prev.spell_level != next.spell_level
        || prev.prepared != next.prepared
        || prev.ritual != next.ritual
        || prev.concentration != next.concentration
        || prev.upcast_scaling != next.upcast_scaling
        || prev.upcast_note != next.upcast_note
}

fn merge_action_array(
    existing_val: Option<&Value>,
    incoming_val: Option<&Value>,
    diff: &mut DndBeyondUpdateDiff,
) -> Vec<SheetAction> {
    let existing = parse_action_array(existing_val);
    let mut incoming = parse_action_array(incoming_val);

    let mut existing_ddb = Vec::new();
    let mut existing_custom = Vec::new();
    for act in existing {
        if act.id.starts_with("ddb_") {
            existing_ddb.push(act);
        } else {
            existing_custom.push(act);
        }
    }
    diff.preserved_custom_actions += existing_custom.len();

    let mut matched_old = vec![false; existing_ddb.len()];
    let mut matched_new = vec![None::<usize>; incoming.len()];

    // Pass 1: exact ID match.
    for (n_idx, next) in incoming.iter().enumerate() {
        if let Some(o_idx) = existing_ddb
            .iter()
            .enumerate()
            .position(|(idx, prev)| !matched_old[idx] && prev.id == next.id)
        {
            matched_old[o_idx] = true;
            matched_new[n_idx] = Some(o_idx);
        }
    }

    // Pass 2: unambiguous (category, normalized_name) fallback for legacy index-based IDs.
    let mut old_counts: HashMap<(String, String), (usize, usize)> = HashMap::new();
    for (o_idx, prev) in existing_ddb.iter().enumerate() {
        if matched_old[o_idx] {
            continue;
        }
        let key = action_fallback_key(prev);
        if key.1.is_empty() {
            continue;
        }
        let entry = old_counts.entry(key).or_insert((0, o_idx));
        entry.0 += 1;
    }
    let mut new_counts: HashMap<(String, String), usize> = HashMap::new();
    for (n_idx, next) in incoming.iter().enumerate() {
        if matched_new[n_idx].is_some() {
            continue;
        }
        let key = action_fallback_key(next);
        if key.1.is_empty() {
            continue;
        }
        *new_counts.entry(key).or_insert(0) += 1;
    }
    for (n_idx, next) in incoming.iter().enumerate() {
        if matched_new[n_idx].is_some() {
            continue;
        }
        let key = action_fallback_key(next);
        if new_counts.get(&key).copied() == Some(1) {
            if let Some(&(1, o_idx)) = old_counts.get(&key) {
                if !matched_old[o_idx] {
                    matched_old[o_idx] = true;
                    matched_new[n_idx] = Some(o_idx);
                }
            }
        }
    }

    for (n_idx, next) in incoming.iter_mut().enumerate() {
        match matched_new[n_idx] {
            Some(o_idx) => {
                let prev = &existing_ddb[o_idx];
                if let (Some(new_max), Some(prev_rem)) = (next.uses_max, prev.uses_remaining) {
                    next.uses_remaining = Some(prev_rem.clamp(0, new_max));
                }
                if action_fields_changed(prev, next) {
                    diff.updated_actions.push(next.name.clone());
                }
            }
            None => {
                diff.added_actions.push(next.name.clone());
            }
        }
    }

    for (o_idx, prev) in existing_ddb.into_iter().enumerate() {
        if !matched_old[o_idx] {
            diff.removed_actions.push(prev.name);
        }
    }

    incoming.extend(existing_custom);
    incoming
}

fn parse_inventory_array(val: Option<&Value>) -> Vec<InventoryItem> {
    val.and_then(|v| serde_json::from_value::<Vec<InventoryItem>>(v.clone()).ok())
        .unwrap_or_default()
}

fn merge_inventory_array(
    existing_val: Option<&Value>,
    incoming_val: Option<&Value>,
    diff: &mut DndBeyondUpdateDiff,
) -> Vec<InventoryItem> {
    let existing = parse_inventory_array(existing_val);
    let mut incoming = parse_inventory_array(incoming_val);

    let mut existing_ddb = Vec::new();
    let mut existing_custom = Vec::new();
    for item in existing {
        if item.id.starts_with("ddb_") {
            existing_ddb.push(item);
        } else {
            existing_custom.push(item);
        }
    }
    diff.preserved_custom_items += existing_custom.len();

    let mut matched_old = vec![false; existing_ddb.len()];
    let mut matched_new = vec![false; incoming.len()];

    for (n_idx, next) in incoming.iter().enumerate() {
        if let Some(o_idx) = existing_ddb
            .iter()
            .enumerate()
            .position(|(idx, prev)| !matched_old[idx] && prev.id == next.id)
        {
            matched_old[o_idx] = true;
            matched_new[n_idx] = true;
        }
    }

    let mut old_counts: HashMap<String, (usize, usize)> = HashMap::new();
    for (o_idx, prev) in existing_ddb.iter().enumerate() {
        if matched_old[o_idx] {
            continue;
        }
        let slug = normalize_slug(&prev.name);
        if slug.is_empty() {
            continue;
        }
        let entry = old_counts.entry(slug).or_insert((0, o_idx));
        entry.0 += 1;
    }
    let mut new_counts: HashMap<String, usize> = HashMap::new();
    for (n_idx, next) in incoming.iter().enumerate() {
        if matched_new[n_idx] {
            continue;
        }
        let slug = normalize_slug(&next.name);
        if slug.is_empty() {
            continue;
        }
        *new_counts.entry(slug).or_insert(0) += 1;
    }
    for (n_idx, next) in incoming.iter().enumerate() {
        if matched_new[n_idx] {
            continue;
        }
        let slug = normalize_slug(&next.name);
        if new_counts.get(&slug).copied() == Some(1) {
            if let Some(&(1, o_idx)) = old_counts.get(&slug) {
                if !matched_old[o_idx] {
                    matched_old[o_idx] = true;
                    matched_new[n_idx] = true;
                }
            }
        }
    }

    for (n_idx, next) in incoming.iter().enumerate() {
        if !matched_new[n_idx] {
            diff.added_items.push(next.name.clone());
        }
    }
    for (o_idx, prev) in existing_ddb.into_iter().enumerate() {
        if !matched_old[o_idx] {
            diff.removed_items.push(prev.name);
        }
    }

    incoming.extend(existing_custom);
    incoming
}

fn extract_json_id(obj: &Map<String, Value>, key: &str) -> Option<String> {
    let val = obj.get(key)?;
    if let Some(n) = val.as_i64() {
        return Some(n.to_string());
    }
    if let Some(n) = val.as_u64() {
        return Some(n.to_string());
    }
    let s = val.as_str()?.trim();
    if !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Some(s.to_string())
    } else {
        None
    }
}

fn dedup_ddb_id(used: &mut HashSet<String>, base: String) -> String {
    if used.insert(base.clone()) {
        return base;
    }
    let mut suffix = 2usize;
    loop {
        let candidate = format!("{base}_{suffix}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        suffix += 1;
    }
}

fn compendium_bucket(category: &str) -> Option<&'static str> {
    match category.trim().to_ascii_lowercase().as_str() {
        "spells" | "spell" => Some("spell"),
        "items" | "item" => Some("item"),
        "feats" | "feat" | "traits" | "trait" | "classes" | "subclasses" | "features" => {
            Some("feature")
        }
        _ => None,
    }
}

fn entry_description_text(entry: &CompendiumEntry) -> String {
    entry
        .data
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let sum = entry.summary.trim();
            (!sum.is_empty()).then_some(sum)
        })
        .unwrap_or("")
        .to_string()
}

fn enrich_action_from_entry(act: &mut SheetAction, entry: &CompendiumEntry) -> bool {
    let mut changed = false;
    if act.description.trim().is_empty() {
        let desc = entry_description_text(entry);
        if !desc.is_empty() {
            act.description = desc;
            changed = true;
        }
    }
    if act.range.trim().is_empty() {
        if let Some(range) = entry
            .data
            .get("range")
            .or_else(|| entry.data.get("reach_or_range"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            act.range = range.to_string();
            changed = true;
        }
    }
    if act.activation.trim().is_empty() {
        if let Some(act_str) = entry
            .data
            .get("activation")
            .or_else(|| entry.data.get("casting_time"))
            .and_then(Value::as_str)
            .map(crate::combat::normalize_activation)
            .filter(|s| !s.is_empty())
        {
            act.activation = act_str;
            changed = true;
        }
    }
    if act.attack_type.is_none() {
        if let Some(atk_type) = entry
            .data
            .get("attack_type")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let normalized = if act.category == "spell" && !atk_type.to_ascii_lowercase().contains("spell") {
                format!("{atk_type}_spell")
            } else {
                atk_type.to_string()
            };
            act.attack_type = Some(normalized);
            changed = true;
        }
    }
    if act.save_ability.is_none() {
        if let Some(save_ab) = entry
            .data
            .get("save_ability")
            .and_then(Value::as_str)
            .and_then(crate::combat::normalize_save_ability)
        {
            act.save_ability = Some(save_ab.to_string());
            changed = true;
        }
    }
    if !act.save_half_on_success
        && entry
            .data
            .get("save_half_on_success")
            .and_then(Value::as_bool)
            == Some(true)
    {
        act.save_half_on_success = true;
        changed = true;
    }
    if act.uses_max.is_none() {
        if let Some(u) = entry
            .data
            .get("uses_max")
            .or_else(|| entry.data.get("uses"))
            .and_then(crate::combat::parse_uses_value)
        {
            act.uses_max = Some(u);
            if act.uses_remaining.is_none() {
                act.uses_remaining = Some(u);
            }
            changed = true;
        }
    }
    if act.recharge.is_none() {
        if let Some(rec) = entry
            .data
            .get("recharge")
            .and_then(Value::as_str)
            .and_then(crate::combat::normalize_recharge)
        {
            act.recharge = Some(rec);
            changed = true;
        }
    }
    if act.damage_parts.is_empty() {
        if let Some(parts) = entry
            .data
            .get("damage_parts")
            .and_then(|v| serde_json::from_value::<Vec<DamagePartSpec>>(v.clone()).ok())
            .filter(|p| !p.is_empty())
        {
            act.damage_parts = parts;
            changed = true;
        }
    }
    if act.healing_formula.is_none() {
        if let Some(heal) = entry
            .data
            .get("healing_formula")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            act.healing_formula = Some(heal.to_string());
            changed = true;
        }
    }
    if act.category == "spell" {
        if !act.ritual && entry.data.get("ritual").and_then(Value::as_bool) == Some(true) {
            act.ritual = true;
            changed = true;
        }
        if !act.concentration
            && entry.data.get("concentration").and_then(Value::as_bool) == Some(true)
        {
            act.concentration = true;
            changed = true;
        }
        if act.spell_level.is_none() {
            if let Some(lvl) = entry
                .data
                .get("spell_level")
                .or_else(|| entry.data.get("level"))
                .and_then(Value::as_i64)
                .filter(|&l| (0..=9).contains(&l))
            {
                act.spell_level = Some(lvl as i32);
                changed = true;
            }
        }
        let raw_note = entry
            .data
            .get("upcast_note")
            .or_else(|| entry.data.get("higher_levels"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if act.upcast_scaling.is_empty() {
            if let Some(scaling) = entry
                .data
                .get("upcast_scaling")
                .and_then(|v| serde_json::from_value::<Vec<SpellUpcastScaling>>(v.clone()).ok())
                .filter(|s| !s.is_empty())
            {
                act.upcast_scaling = scaling;
                changed = true;
            } else if let Some(note_str) = raw_note {
                let (parsed, _) = crate::combat::parse_higher_levels_text(
                    note_str,
                    !act.damage_parts.is_empty(),
                    act.healing_formula.is_some(),
                );
                if !parsed.is_empty() {
                    act.upcast_scaling = parsed;
                    changed = true;
                }
            }
        }
        if act.upcast_note.is_none() {
            if let Some(note_str) = raw_note {
                act.upcast_note = Some(note_str.to_string());
                changed = true;
            }
        }
    }
    changed
}

/// Optionally enriches missing descriptions and action fields on an imported `"dnd5e"`
/// character using loaded local compendium packs matching edition, category, and name/slug.
/// Never overwrites D&D Beyond IDs, `external_ref`, computed bonuses, or use counters.
pub fn enrich_character_from_compendium(
    character: &mut LocalCharacter,
    registry: &CompendiumRegistry,
) -> usize {
    if registry.total_entries() == 0
        || !character.system_id.eq_ignore_ascii_case(DEFAULT_SYSTEM_ID)
    {
        return 0;
    }

    let char_edition = character.edition.as_deref();
    let mut index: HashMap<(&'static str, String), usize> = HashMap::new();
    for (idx, item) in registry.entries().iter().enumerate() {
        if !item.matches_context(Some(DEFAULT_SYSTEM_ID), char_edition) {
            continue;
        }
        let Some(bucket) = compendium_bucket(&item.entry.category) else {
            continue;
        };
        let name_slug = normalize_slug(&item.entry.name);
        if !name_slug.is_empty() {
            index.entry((bucket, name_slug)).or_insert(idx);
        }
        let id_slug = normalize_slug(&item.entry.id);
        if !id_slug.is_empty() {
            index.entry((bucket, id_slug)).or_insert(idx);
        }
    }
    if index.is_empty() {
        return 0;
    }

    let Ok(mut sheet) = serde_json::from_str::<Map<String, Value>>(&character.sheet_json) else {
        return 0;
    };

    let mut enriched_count = 0usize;
    let mut resolved_cache: HashMap<usize, CompendiumEntry> = HashMap::new();
    let get_entry = |cache: &mut HashMap<usize, CompendiumEntry>, idx: usize| -> Option<CompendiumEntry> {
        if !cache.contains_key(&idx) {
            if let Ok(resolved) = registry.resolve_entry_at(idx) {
                cache.insert(idx, resolved);
            }
        }
        cache.get(&idx).cloned()
    };

    for (array_key, bucket) in [
        ("sheet_spells", "spell"),
        ("sheet_attacks", "item"),
        ("sheet_features", "feature"),
    ] {
        let Some(raw_val) = sheet.get(array_key) else {
            continue;
        };
        let Ok(mut actions) = serde_json::from_value::<Vec<SheetAction>>(raw_val.clone()) else {
            continue;
        };
        let mut array_changed = false;
        for act in &mut actions {
            let slug = normalize_slug(&act.name);
            let Some(&entry_idx) = index.get(&(bucket, slug)) else {
                continue;
            };
            let Some(entry) = get_entry(&mut resolved_cache, entry_idx) else {
                continue;
            };
            if enrich_action_from_entry(act, &entry) {
                enriched_count += 1;
                array_changed = true;
            }
        }
        if array_changed {
            if let Ok(encoded) = serde_json::to_value(&actions) {
                sheet.insert(array_key.to_string(), encoded);
            }
        }
    }

    if let Some(raw_inv) = sheet.get("sheet_inventory") {
        if let Ok(mut items) = serde_json::from_value::<Vec<InventoryItem>>(raw_inv.clone()) {
            let mut inv_changed = false;
            for item in &mut items {
                if !item.description.trim().is_empty() {
                    continue;
                }
                let slug = normalize_slug(&item.name);
                let Some(&entry_idx) = index.get(&("item", slug)) else {
                    continue;
                };
                let Some(entry) = get_entry(&mut resolved_cache, entry_idx) else {
                    continue;
                };
                let desc = entry_description_text(&entry);
                if !desc.is_empty() {
                    item.description = desc;
                    enriched_count += 1;
                    inv_changed = true;
                }
            }
            if inv_changed {
                if let Ok(encoded) = serde_json::to_value(&items) {
                    sheet.insert(String::from("sheet_inventory"), encoded);
                }
            }
        }
    }

    if enriched_count > 0 {
        if let Ok(updated_json) = serde_json::to_string(&Value::Object(sheet)) {
            character.sheet_json = updated_json;
        }
    }
    enriched_count
}

fn copy_if_missing_bool(
    src: &Map<String, Value>,
    dst: &mut Map<String, Value>,
    from_key: &str,
    to_key: &str,
) {
    if !dst.get(to_key).and_then(Value::as_bool).unwrap_or(false)
        && src.get(from_key).and_then(Value::as_bool).unwrap_or(false)
    {
        dst.insert(to_key.to_string(), Value::from(true));
    }
}

#[derive(Default)]
struct WarningCollector {
    seen: HashSet<String>,
    items: Vec<String>,
}

impl WarningCollector {
    fn push(&mut self, msg: impl Into<String>) {
        let s = msg.into();
        if self.seen.insert(s.clone()) {
            self.items.push(s);
        }
    }

    fn into_vec(self) -> Vec<String> {
        self.items
    }
}

struct RawModifier {
    mod_type: String,
    sub_type: String,
    value: Option<i64>,
    stat_id: Option<i64>,
    friendly_subtype: Option<String>,
    friendly_slug: Option<String>,
    is_item_bucket: bool,
    component_id: Option<i64>,
}

impl RawModifier {
    fn matches_slug(&self, slug: &str) -> bool {
        self.sub_type == slug || self.friendly_slug.as_deref() == Some(slug)
    }

    fn resolved_value(&self, ability_mods: &[i64; 6]) -> Option<i64> {
        let stat_mod = self
            .stat_id
            .filter(|id| (1..=6).contains(id))
            .map(|id| mod_for_stat_id(ability_mods, id));
        match (self.value, stat_mod) {
            (Some(v), Some(sm)) => Some(v + sm),
            (Some(v), None) => Some(v),
            (None, Some(sm)) => Some(sm),
            (None, None) => None,
        }
    }
}

#[derive(Default)]
struct CharacterValueOverrides {
    action_max_uses: HashMap<(i64, Option<i64>), i32>,
    action_reset_type: HashMap<(i64, Option<i64>), i64>,
    weapon_hit_bonus: HashMap<i64, i64>,
    weapon_dmg_bonus: HashMap<i64, i64>,
    init_bonus: i64,
    init_override: Option<i64>,
    speed_override: Option<i64>,
    speed_bonus: i64,
    save_prof_overrides: HashMap<i64, bool>,
    save_misc_bonus: i64,
}

fn parse_cv_int(val: Option<&Value>) -> Option<i64> {
    val.and_then(|v| v.as_i64().or_else(|| v.as_str()?.trim().parse().ok()))
}

fn parse_character_value_overrides(
    data: &Map<String, Value>,
    warnings: &mut WarningCollector,
) -> CharacterValueOverrides {
    let mut out = CharacterValueOverrides::default();
    let Some(vals) = data.get("characterValues").and_then(Value::as_array) else {
        return out;
    };
    for cv in vals {
        let Some(type_id) = cv.get("typeId").and_then(Value::as_i64) else {
            continue;
        };
        let value_id = parse_cv_int(cv.get("valueId"));
        let value_type_id = parse_cv_int(cv.get("valueTypeId"));
        let int_val = parse_cv_int(cv.get("value"));
        match type_id {
            4 => {
                if let (Some(vid), Some(max_u)) = (value_id, int_val.filter(|&n| n > 0)) {
                    out.action_max_uses
                        .insert((vid, value_type_id), max_u.clamp(1, 999) as i32);
                }
            }
            5 => {
                if let (Some(vid), Some(rt)) = (value_id, int_val) {
                    out.action_reset_type.insert((vid, value_type_id), rt);
                }
            }
            12 => {
                if let (Some(vid), Some(bonus)) = (value_id, int_val) {
                    *out.weapon_hit_bonus.entry(vid).or_insert(0) += bonus;
                }
            }
            13 => {
                if let (Some(vid), Some(bonus)) = (value_id, int_val) {
                    *out.weapon_dmg_bonus.entry(vid).or_insert(0) += bonus;
                }
            }
            23 | 24 | 25 => {
                warnings.push(format!(
                    "Custom per-skill D&D Beyond override (characterValues typeId {type_id}) is not represented separately; review skills in sheet."
                ));
            }
            39 => {
                let ab_id = value_id.filter(|id| (1..=6).contains(id)).or_else(|| {
                    let sub = cv.get("subType").and_then(Value::as_str).map(normalize_slug)?;
                    ABILITIES
                        .iter()
                        .find(|a| {
                            sub == a.sheet_key
                                || sub == a.save_slug
                                || sub.starts_with(a.sheet_key)
                        })
                        .map(|a| a.id)
                });
                if let (Some(id), Some(v)) = (ab_id, int_val) {
                    out.save_prof_overrides.insert(id, v > 0);
                }
            }
            40 => {
                if value_id.is_some_and(|id| (1..=6).contains(&id)) {
                    warnings.push(
                        "Per-ability saving throw bonus (characterValues typeId 40) is not represented separately; review saving throws in sheet.",
                    );
                } else if let Some(v) = int_val {
                    out.save_misc_bonus += v;
                }
            }
            41 => {
                warnings.push(
                    "Per-ability saving throw override (characterValues typeId 41) is not represented separately; review saving throws in sheet.",
                );
            }
            42 => {
                if let Some(v) = int_val {
                    out.init_bonus += v;
                }
            }
            43 => {
                if let Some(v) = int_val {
                    out.init_override = Some(v);
                }
            }
            45 => {
                if let Some(v) = int_val.filter(|&n| n >= 0) {
                    out.speed_override = Some(v);
                }
            }
            46 => {
                if let Some(v) = int_val {
                    out.speed_bonus += v;
                }
            }
            _ => {}
        }
    }
    out
}

fn apply_action_character_value_overrides(
    actions: &mut [SheetAction],
    overrides: &CharacterValueOverrides,
) {
    if overrides.action_max_uses.is_empty() && overrides.action_reset_type.is_empty() {
        return;
    }
    for act in actions {
        let Some(ext) = act.external_ref else {
            continue;
        };
        if let Some(&new_max) = overrides
            .action_max_uses
            .get(&(ext.id, Some(ext.entity_type_id)))
            .or_else(|| overrides.action_max_uses.get(&(ext.id, None)))
        {
            let used = match (act.uses_max, act.uses_remaining) {
                (Some(prev_max), Some(prev_rem)) => (prev_max - prev_rem).max(0),
                _ => 0,
            };
            act.uses_max = Some(new_max);
            act.uses_remaining = Some((new_max - used).clamp(0, new_max));
        }
        if let Some(&reset_code) = overrides
            .action_reset_type
            .get(&(ext.id, Some(ext.entity_type_id)))
            .or_else(|| overrides.action_reset_type.get(&(ext.id, None)))
        {
            if let Some(label) = format_reset_type(Some(reset_code)) {
                act.recharge = Some(label);
            }
        }
    }
}

fn normalize_slug(raw: &str) -> String {
    raw.split(|c: char| c.is_whitespace() || c == '_' || c == '-')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("-")
}

fn matches_save_slug(m: &RawModifier, ab: AbilitySpec) -> bool {
    let base = ab.save_slug.strip_suffix("-saving-throws").unwrap_or("");
    let singular = format!("{base}-saving-throw");
    let short = format!("{base}-saves");
    m.matches_slug(ab.save_slug) || m.matches_slug(&singular) || m.matches_slug(&short)
}

fn apply_choice_skill_fallbacks(data: &Map<String, Value>, sheet: &mut Map<String, Value>) {
    let Some(choices_obj) = data.get("choices").and_then(Value::as_object) else {
        return;
    };
    for arr_val in choices_obj.values() {
        let Some(entries) = arr_val.as_array() else {
            continue;
        };
        for entry in entries {
            let Some(obj) = entry.as_object() else {
                continue;
            };
            let Some(selected_val) = obj.get("optionValue").filter(|v| !v.is_null()) else {
                continue;
            };
            let choice_label = obj
                .get("label")
                .and_then(Value::as_str)
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if !choice_label.contains("skill")
                && !choice_label.contains("proficienc")
                && !choice_label.contains("expertise")
            {
                continue;
            }
            let Some(options) = obj.get("options").and_then(Value::as_array) else {
                continue;
            };
            let Some(opt_label) = options.iter().find_map(|opt| {
                if opt.get("id") == Some(selected_val) {
                    opt.get("label").and_then(Value::as_str)
                } else {
                    None
                }
            }) else {
                continue;
            };
            let opt_slug = normalize_slug(opt_label);
            if let Some((_, prof_field, exp_field)) = SKILL_MAP
                .iter()
                .find(|(slug, _, _)| *slug == opt_slug.as_str())
            {
                sheet.insert((*prof_field).to_string(), Value::from(true));
                if choice_label.contains("expertise") {
                    sheet.insert((*exp_field).to_string(), Value::from(true));
                }
            }
        }
    }
}

fn apply_character_value_skill_overrides(
    data: &Map<String, Value>,
    sheet: &mut Map<String, Value>,
    warnings: &mut WarningCollector,
) {
    let Some(vals) = data.get("characterValues").and_then(Value::as_array) else {
        return;
    };
    for cv in vals {
        if cv.get("typeId").and_then(Value::as_i64) != Some(26) {
            continue;
        }
        let skill_slug = cv
            .get("subType")
            .and_then(Value::as_str)
            .map(normalize_slug)
            .unwrap_or_default();
        let matched = SKILL_MAP
            .iter()
            .find(|(slug, _, _)| *slug == skill_slug.as_str());
        let level_val = cv
            .get("value")
            .and_then(|v| v.as_i64().or_else(|| v.as_str()?.trim().parse().ok()));

        match (matched, level_val) {
            (Some((_, prof_field, exp_field)), Some(0)) => {
                sheet.insert((*prof_field).to_string(), Value::from(false));
                sheet.insert((*exp_field).to_string(), Value::from(false));
            }
            (Some((slug, _, _)), Some(1)) => {
                warnings.push(format!(
                    "Half-proficiency override on skill '{slug}' is not represented separately; review skill bonus in sheet."
                ));
            }
            (Some((_, prof_field, _)), Some(2 | 3)) => {
                sheet.insert((*prof_field).to_string(), Value::from(true));
            }
            (Some((_, prof_field, exp_field)), Some(4)) => {
                sheet.insert((*prof_field).to_string(), Value::from(true));
                sheet.insert((*exp_field).to_string(), Value::from(true));
            }
            _ => {
                warnings.push(
                    "Custom D&D Beyond skill override (characterValues typeId 26) detected without a skill name; verify skills in sheet.",
                );
            }
        }
    }
}

fn collect_active_modifiers(data: &Map<String, Value>) -> Vec<RawModifier> {
    let Some(mods_obj) = data.get("modifiers").and_then(Value::as_object) else {
        return Vec::new();
    };

    let (equipped_def_ids, unequipped_def_ids) = collect_inventory_item_states(data);

    let mut out = Vec::new();
    for (bucket, arr_val) in mods_obj {
        let Some(arr) = arr_val.as_array() else {
            continue;
        };
        for item in arr {
            let Some(obj) = item.as_object() else {
                continue;
            };
            // Non-item modifiers use isGranted: false for player-chosen picks (skills, languages,
            // ASIs), while item modifiers use isGranted: false for unequipped/inactive item grants.
            if bucket == "item" {
                if obj.get("isGranted").and_then(Value::as_bool) == Some(false) {
                    continue;
                }
                if let Some(comp_id) = obj.get("componentId").and_then(Value::as_i64) {
                    if unequipped_def_ids.contains(&comp_id)
                        && !equipped_def_ids.contains(&comp_id)
                    {
                        continue;
                    }
                }
            }
            let mod_type = obj
                .get("type")
                .and_then(Value::as_str)
                .map(normalize_slug)
                .unwrap_or_default();
            let friendly_subtype = obj
                .get("friendlySubtypeName")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let friendly_slug = friendly_subtype
                .as_deref()
                .map(normalize_slug)
                .filter(|s| !s.is_empty());
            let raw_sub = obj
                .get("subType")
                .and_then(Value::as_str)
                .map(normalize_slug)
                .unwrap_or_default();
            let sub_type = if raw_sub.is_empty() {
                friendly_slug.clone().unwrap_or_default()
            } else {
                raw_sub
            };
            if sub_type.starts_with("choose-") {
                continue;
            }
            if mod_type.is_empty() && sub_type.is_empty() {
                continue;
            }
            let value = obj
                .get("value")
                .and_then(Value::as_i64)
                .or_else(|| obj.get("fixedValue").and_then(Value::as_i64));
            let stat_id = obj.get("statId").and_then(Value::as_i64);
            let component_id = obj.get("componentId").and_then(Value::as_i64);
            out.push(RawModifier {
                mod_type,
                sub_type,
                value,
                stat_id,
                friendly_subtype,
                friendly_slug,
                is_item_bucket: bucket == "item",
                component_id,
            });
        }
    }
    out
}

fn collect_inventory_item_states(data: &Map<String, Value>) -> (HashSet<i64>, HashSet<i64>) {
    let mut equipped = HashSet::new();
    let mut unequipped = HashSet::new();
    let Some(items) = data.get("inventory").and_then(Value::as_array) else {
        return (equipped, unequipped);
    };
    for item in items {
        let Some(def_id) = item
            .pointer("/definition/id")
            .and_then(Value::as_i64)
            .or_else(|| item.get("definitionEntityId").and_then(Value::as_i64))
        else {
            continue;
        };
        let needs_attune_missing = item
            .pointer("/definition/canAttune")
            .and_then(Value::as_bool)
            == Some(true)
            && item.get("isAttuned").and_then(Value::as_bool) == Some(false);
        if needs_attune_missing {
            unequipped.insert(def_id);
            continue;
        }
        match item.get("equipped").and_then(Value::as_bool) {
            Some(true) => {
                equipped.insert(def_id);
            }
            Some(false) => {
                unequipped.insert(def_id);
            }
            None => {}
        }
    }
    (equipped, unequipped)
}

fn detect_edition(data: &Map<String, Value>, mods: &[RawModifier]) -> String {
    for key in ["edition", "ruleset", "rulesEdition"] {
        if let Some(s) = data.get(key).and_then(Value::as_str) {
            if s.contains("2024") || s.contains("5.5") {
                return String::from("2024");
            }
        }
    }
    if map_pointer(data, &["preferences", "use2024Rules"])
        .and_then(Value::as_bool)
        == Some(true)
        || map_pointer(data, &["configuration", "enable2024Rules"])
            .and_then(Value::as_bool)
            == Some(true)
    {
        return String::from("2024");
    }
    if data.get("species").is_some_and(Value::is_object)
        || data.get("heroicInspiration").is_some_and(|v| !v.is_null())
    {
        return String::from("2024");
    }

    if let Some(classes) = data.get("classes").and_then(Value::as_array) {
        for cls in classes {
            if let Some(def) = cls.get("definition") {
                if definition_is_2024(def) {
                    return String::from("2024");
                }
            }
        }
    }
    if let Some(race) = data.get("race") {
        if definition_is_2024(race) {
            return String::from("2024");
        }
    }
    if let Some(bg_def) = map_pointer(data, &["background", "definition"]) {
        if definition_is_2024(bg_def) {
            return String::from("2024");
        }
    }

    if mods.iter().any(|m| {
        m.mod_type.contains("weapon-mastery") || m.sub_type.contains("weapon-mastery")
    }) {
        return String::from("2024");
    }

    if let Some(feats) = data.get("feats").and_then(Value::as_array) {
        for feat in feats {
            if feat.get("isOriginFeat").and_then(Value::as_bool) == Some(true)
                || feat
                    .pointer("/definition/categories")
                    .and_then(Value::as_array)
                    .is_some_and(|cats| {
                        cats.iter().any(|c| {
                            c.get("tagName")
                                .and_then(Value::as_str)
                                .is_some_and(|t| t.eq_ignore_ascii_case("origin"))
                        })
                    })
            {
                return String::from("2024");
            }
        }
    }

    String::from("2014")
}

fn definition_is_2024(def: &Value) -> bool {
    if def
        .get("sourceId")
        .and_then(Value::as_i64)
        .is_some_and(is_2024_source_id)
    {
        return true;
    }
    def.get("sources")
        .and_then(Value::as_array)
        .is_some_and(|sources| {
            sources.iter().any(|src| {
                src.get("sourceId")
                    .and_then(Value::as_i64)
                    .is_some_and(is_2024_source_id)
            })
        })
}

fn is_2024_source_id(source_id: i64) -> bool {
    matches!(source_id, 145 | 148)
}

fn extract_classes(
    data: &Map<String, Value>,
    warnings: &mut WarningCollector,
) -> (i64, String, i64, i64) {
    let Some(classes) = data.get("classes").and_then(Value::as_array) else {
        warnings.push("Class list missing; defaulted to Level 1.");
        return (1, String::new(), 8, 1);
    };
    if classes.is_empty() {
        warnings.push("Class list empty; defaulted to Level 1.");
        return (1, String::new(), 8, 1);
    }

    let mut total_level = 0_i64;
    let mut used_hit_dice = 0_i64;
    let mut parts = Vec::new();
    let mut primary_die: Option<i64> = None;

    for cls in classes {
        let lvl = cls
            .get("level")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(0, 20);
        total_level += lvl;
        used_hit_dice += cls
            .get("hitDiceUsed")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);
        let cname = cls
            .pointer("/definition/name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Class");
        if lvl > 0 {
            parts.push(format!("{cname} {lvl}"));
        }
        let die = cls.pointer("/definition/hitDice").and_then(Value::as_i64);
        let is_starting = cls
            .get("isStartingClass")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if (is_starting || primary_die.is_none()) && die.is_some() {
            primary_die = die;
        }
    }

    if total_level == 0 {
        warnings.push("Character classes reported level 0; defaulted to Level 1.");
        total_level = 1;
    }
    let clamped_level = total_level.clamp(1, 20);
    let hit_die_size = match primary_die {
        Some(d @ (6 | 8 | 10 | 12)) => d,
        Some(other) => {
            warnings.push(format!(
                "Unsupported hit die d{other}; defaulted to d8 in sheet."
            ));
            8
        }
        None => 8,
    };
    let remaining = (clamped_level - used_hit_dice).clamp(0, clamped_level);
    (clamped_level, parts.join(" / "), hit_die_size, remaining)
}

fn find_stat_value(arr: Option<&Value>, id: i64) -> Option<i64> {
    arr?.as_array()?.iter().find_map(|entry| {
        if entry.get("id").and_then(Value::as_i64) == Some(id) {
            entry.get("value").and_then(Value::as_i64)
        } else {
            None
        }
    })
}

fn ability_mod(score: i64) -> i64 {
    let diff = score - 10;
    if diff >= 0 {
        diff / 2
    } else {
        (diff - 1) / 2
    }
}

fn estimate_ac_and_shield(
    data: &Map<String, Value>,
    mods: &[RawModifier],
    ability_mods: &[i64; 6],
    handled_mods: &mut HashSet<(String, String)>,
    warnings: &mut WarningCollector,
) -> (i64, bool, i64) {
    let dex_mod = ability_mods[1];
    let mut armor_candidates: Vec<i64> = Vec::new();
    let mut shield_equipped = false;
    let mut shield_bonus = 2_i64;
    let mut saw_shield_item = false;

    if let Some(items) = data.get("inventory").and_then(Value::as_array) {
        for item in items {
            if item.get("equipped").and_then(Value::as_bool) != Some(true) {
                continue;
            }
            let Some(def) = item.get("definition").and_then(Value::as_object) else {
                continue;
            };
            let armor_class = def.get("armorClass").and_then(Value::as_i64);
            let armor_type_id = def.get("armorTypeId").and_then(Value::as_i64);
            let item_type = def
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let filter_type = def
                .get("filterType")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();

            if armor_type_id == Some(4) || item_type.contains("shield") {
                shield_equipped = true;
                saw_shield_item = true;
                let bonus = armor_class.unwrap_or(2).clamp(0, 5);
                shield_bonus = shield_bonus.max(bonus);
                continue;
            }

            if let Some(base_armor) = armor_class {
                if base_armor > 0 && (armor_type_id.is_some() || filter_type == "armor") {
                    let computed = match armor_type_id {
                        Some(1) => base_armor + dex_mod,
                        Some(2) => base_armor + dex_mod.min(2),
                        Some(3) => base_armor,
                        _ => base_armor + dex_mod,
                    };
                    armor_candidates.push(computed);
                }
            }
        }
    }

    if !saw_shield_item {
        shield_bonus = 2;
    }

    let mut ac_mod_bonus = 0_i64;
    let mut unarmored_bonus = 0_i64;
    let mut custom_ac_set: Option<i64> = None;
    let mut unresolved_ac_mod = false;

    for m in mods {
        if m.sub_type == "armor-class" {
            match m.mod_type.as_str() {
                "bonus" => {
                    handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                    if let Some(v) = m.resolved_value(ability_mods) {
                        ac_mod_bonus += v;
                    } else {
                        unresolved_ac_mod = true;
                    }
                }
                "set" => {
                    handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                    if let Some(v) = m.resolved_value(ability_mods) {
                        custom_ac_set = Some(custom_ac_set.map_or(v, |prev| prev.max(v)));
                    } else {
                        unresolved_ac_mod = true;
                    }
                }
                _ => {}
            }
        } else if m.sub_type == "unarmored-armor-class" && m.mod_type == "bonus" {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            if let Some(v) = m.resolved_value(ability_mods) {
                unarmored_bonus += v;
            } else {
                unresolved_ac_mod = true;
            }
        }
    }

    let mut value_override: Option<i64> = None;
    let mut value_bonus = 0_i64;
    if let Some(vals) = data.get("characterValues").and_then(Value::as_array) {
        for cv in vals {
            let type_id = cv.get("typeId").and_then(Value::as_i64);
            let parsed_val = cv
                .get("value")
                .and_then(|v| v.as_i64().or_else(|| v.as_str()?.trim().parse().ok()));
            match (type_id, parsed_val) {
                (Some(1), Some(v)) if v > 0 => value_override = Some(v),
                (Some(2 | 3), Some(v)) => value_bonus += v,
                _ => {}
            }
        }
    }

    if armor_candidates.len() > 1 {
        warnings.push("Multiple equipped armor entries found; verify AC in sheet.");
    }

    let base_ac = if let Some(ov) = value_override {
        warnings.push(format!(
            "AC uses an explicit D&D Beyond override ({ov}); verify shield/bonuses."
        ));
        if shield_equipped {
            ov - shield_bonus
        } else {
            ov
        }
    } else if let Some(&armor_ac) = armor_candidates.iter().max() {
        if unresolved_ac_mod {
            warnings.push("Custom AC modifiers applied; verify final AC in sheet.");
        }
        armor_ac + ac_mod_bonus + value_bonus
    } else if let Some(set_ac) = custom_ac_set {
        warnings.push("AC uses a 'set armor-class' modifier; verify final AC in sheet.");
        set_ac + ac_mod_bonus + value_bonus
    } else {
        if unresolved_ac_mod {
            warnings.push("Estimated AC from Dexterity + modifiers; verify final AC in sheet.");
        }
        10 + dex_mod + unarmored_bonus + ac_mod_bonus + value_bonus
    };

    (base_ac.clamp(1, 30), shield_equipped, shield_bonus.clamp(0, 5))
}

fn map_pointer<'a>(map: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    let (&first, rest) = keys.split_first()?;
    let mut cur = map.get(first)?;
    for &key in rest {
        cur = cur.get(key)?;
    }
    Some(cur)
}

fn extract_race_name(data: &Map<String, Value>) -> String {
    map_pointer(data, &["species", "fullName"])
        .or_else(|| map_pointer(data, &["species", "baseRaceName"]))
        .or_else(|| map_pointer(data, &["race", "fullName"]))
        .or_else(|| map_pointer(data, &["race", "baseRaceName"]))
        .or_else(|| map_pointer(data, &["race", "baseName"]))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("")
        .to_string()
}

fn extract_background_name(data: &Map<String, Value>) -> String {
    map_pointer(data, &["background", "definition", "name"])
        .or_else(|| map_pointer(data, &["background", "customBackground", "name"]))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("")
        .to_string()
}

fn extract_alignment(data: &Map<String, Value>) -> String {
    if let Some(s) = data
        .get("alignment")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return s.to_string();
    }
    match data.get("alignmentId").and_then(Value::as_i64) {
        Some(1) => "Lawful Good",
        Some(2) => "Neutral Good",
        Some(3) => "Chaotic Good",
        Some(4) => "Lawful Neutral",
        Some(5) => "True Neutral",
        Some(6) => "Chaotic Neutral",
        Some(7) => "Lawful Evil",
        Some(8) => "Neutral Evil",
        Some(9) => "Chaotic Evil",
        _ => "",
    }
    .to_string()
}

fn extract_feat_names(data: &Map<String, Value>) -> (Vec<String>, Vec<String>) {
    let mut origin = Vec::new();
    let mut general = Vec::new();
    let Some(feats) = data.get("feats").and_then(Value::as_array) else {
        return (origin, general);
    };
    for feat in feats {
        let Some(name) = feat
            .pointer("/definition/name")
            .or_else(|| feat.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let is_origin = feat.get("isOriginFeat").and_then(Value::as_bool) == Some(true)
            || feat
                .pointer("/definition/categories")
                .and_then(Value::as_array)
                .is_some_and(|cats| {
                    cats.iter().any(|c| {
                        c.get("tagName")
                            .and_then(Value::as_str)
                            .is_some_and(|t| t.eq_ignore_ascii_case("origin"))
                    })
                });
        if is_origin {
            origin.push(name.to_string());
        } else {
            general.push(name.to_string());
        }
    }
    (origin, general)
}

fn extract_weapon_masteries(
    data: &Map<String, Value>,
    mods: &[RawModifier],
    handled_mods: &mut HashSet<(String, String)>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(arr) = data.get("weaponMasteries").and_then(Value::as_array) {
        for item in arr {
            let label = item
                .as_str()
                .or_else(|| item.get("name").and_then(Value::as_str))
                .or_else(|| item.pointer("/definition/name").and_then(Value::as_str))
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(l) = label {
                if !out.iter().any(|e: &String| e.eq_ignore_ascii_case(l)) {
                    out.push(l.to_string());
                }
            }
        }
    }
    for m in mods {
        if m.mod_type.contains("weapon-mastery") || m.sub_type.contains("weapon-mastery") {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            let candidate = m
                .friendly_subtype
                .as_deref()
                .unwrap_or(m.sub_type.as_str())
                .trim();
            if let Some(slug) = WEAPON_MASTERY_SLUGS
                .iter()
                .find(|s| candidate.to_ascii_lowercase().contains(**s))
            {
                if !out.iter().any(|e| e.eq_ignore_ascii_case(slug)) {
                    out.push((*slug).to_string());
                }
            }
        }
    }
    out
}

fn is_modifier_noise(mod_type: &str, sub_type: &str) -> bool {
    matches!(
        mod_type,
        "language" | "sense" | "resistance" | "immunity" | "vulnerability" | "size" | "proficiency"
    ) || (mod_type == "set" && sub_type == "subclass")
}

fn strip_html_tags(raw: &str) -> String {
    let mut no_tags = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => {
                in_tag = true;
                if !no_tags.ends_with(char::is_whitespace) && !no_tags.is_empty() {
                    no_tags.push(' ');
                }
            }
            '>' => in_tag = false,
            _ if !in_tag => no_tags.push(ch),
            _ => {}
        }
    }
    let decoded = no_tags
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_clean_description(obj: &Map<String, Value>) -> String {
    for key in ["snippet", "description"] {
        if let Some(raw) = obj.get(key).and_then(Value::as_str) {
            let cleaned = strip_html_tags(raw);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }
    String::new()
}

fn match_canonical_damage_type(raw: &str) -> Option<&'static str> {
    let slug = normalize_slug(raw);
    let trimmed = slug.strip_suffix("-damage").unwrap_or(slug.as_str());
    for &(id, _) in DAMAGE_TYPES {
        if trimmed == id {
            return Some(id);
        }
    }
    for token in trimmed.split('-') {
        for &(id, _) in DAMAGE_TYPES {
            if token == id {
                return Some(id);
            }
        }
    }
    None
}

fn damage_type_id_to_str(id: i64) -> Option<&'static str> {
    match id {
        1 => Some("bludgeoning"),
        2 => Some("piercing"),
        3 => Some("slashing"),
        4 => Some("necrotic"),
        5 => Some("acid"),
        6 => Some("cold"),
        7 => Some("fire"),
        8 => Some("lightning"),
        9 => Some("poison"),
        10 => Some("psychic"),
        11 => Some("radiant"),
        12 => Some("thunder"),
        13 => Some("force"),
        _ => None,
    }
}

fn stat_id_to_ability_short(id: i64) -> Option<&'static str> {
    ABILITIES.iter().find(|a| a.id == id).map(|a| a.sheet_key)
}

fn mod_for_stat_id(ability_mods: &[i64; 6], stat_id: i64) -> i64 {
    if (1..=6).contains(&stat_id) {
        ability_mods[(stat_id - 1) as usize]
    } else {
        0
    }
}

fn format_dndbeyond_dice(die_obj: &Map<String, Value>) -> Option<String> {
    if let Some(s) = die_obj
        .get("diceString")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(s.to_string());
    }
    let fixed = die_obj
        .get("fixedValue")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if let (Some(cnt), Some(val)) = (
        die_obj.get("diceCount").and_then(Value::as_i64).filter(|&n| n > 0),
        die_obj.get("diceValue").and_then(Value::as_i64).filter(|&n| n > 0),
    ) {
        return Some(match fixed {
            0 => format!("{cnt}d{val}"),
            f if f > 0 => format!("{cnt}d{val}+{f}"),
            f => format!("{cnt}d{val}{f}"),
        });
    }
    (fixed != 0).then(|| fixed.to_string())
}

fn append_flat_bonus_to_formula(formula: &str, bonus: i64) -> String {
    if bonus == 0 {
        return formula.to_string();
    }
    let trimmed = formula.trim();
    if let Ok(n) = trimmed.parse::<i64>() {
        return (n + bonus).to_string();
    }
    if bonus > 0 {
        format!("{trimmed}+{bonus}")
    } else {
        format!("{trimmed}{bonus}")
    }
}

fn format_activation_optional(act_obj: Option<&Map<String, Value>>) -> Option<String> {
    let obj = act_obj?;
    let time = obj
        .get("activationTime")
        .and_then(Value::as_i64)
        .unwrap_or(1)
        .max(1);
    match obj.get("activationType").and_then(Value::as_i64) {
        Some(1) => Some(String::from("Action")),
        Some(2) => Some(String::from("No Action")),
        Some(3) => Some(String::from("Bonus Action")),
        Some(4) => Some(String::from("Reaction")),
        Some(5) => Some(format!("{time}s")),
        Some(6) => {
            if time == 1 {
                Some(String::from("1 Minute"))
            } else {
                Some(format!("{time} Minutes"))
            }
        }
        Some(7) => {
            if time == 1 {
                Some(String::from("1 Hour"))
            } else {
                Some(format!("{time} Hours"))
            }
        }
        Some(8) => Some(String::from("Special")),
        Some(9) => Some(String::from("Legendary Action")),
        Some(10) => Some(String::from("Mythic Action")),
        Some(11) => Some(String::from("Lair Action")),
        _ => None,
    }
}

fn format_activation(act_obj: Option<&Map<String, Value>>) -> String {
    format_activation_optional(act_obj).unwrap_or_else(|| String::from("Action"))
}

fn extract_external_ref(obj: &Map<String, Value>) -> Option<ExternalActionRef> {
    let id = obj.get("id").and_then(Value::as_i64)?;
    let entity_type_id = obj.get("entityTypeId").and_then(Value::as_i64)?;
    Some(ExternalActionRef { id, entity_type_id })
}

fn extract_limited_use(
    obj: &Map<String, Value>,
    fallback: Option<&Map<String, Value>>,
) -> (Option<i32>, Option<i32>, Option<String>) {
    let lim = obj
        .get("limitedUse")
        .and_then(Value::as_object)
        .or_else(|| fallback.and_then(|f| f.get("limitedUse").and_then(Value::as_object)));
    let uses_max = lim
        .and_then(|l| l.get("maxUses").and_then(Value::as_i64))
        .filter(|&n| n > 0)
        .map(|n| n as i32);
    let used = lim
        .and_then(|l| l.get("numberUsed").and_then(Value::as_i64))
        .unwrap_or(0)
        .max(0) as i32;
    let uses_remaining = uses_max.map(|max| (max - used).clamp(0, max));
    let recharge = format_reset_type(lim.and_then(|l| l.get("resetType").and_then(Value::as_i64)));
    (uses_max, uses_remaining, recharge)
}

fn format_reset_type(reset_type: Option<i64>) -> Option<String> {
    match reset_type {
        Some(1) => Some(String::from("Short Rest")),
        Some(2) => Some(String::from("Long Rest")),
        Some(3) => Some(String::from("Dawn")),
        Some(4) => Some(String::from("None")),
        _ => None,
    }
}

fn extract_primary_spellcasting_ability(data: &Map<String, Value>) -> Option<&'static str> {
    let classes = data.get("classes").and_then(Value::as_array)?;
    let map_stat = |id: i64| match id {
        4 => Some("int"),
        5 => Some("wis"),
        6 => Some("cha"),
        _ => None,
    };
    let extract_from_cls = |cls: &Value| {
        cls.pointer("/subclassDefinition/spellCastingAbilityId")
            .and_then(Value::as_i64)
            .or_else(|| {
                cls.pointer("/definition/spellCastingAbilityId")
                    .and_then(Value::as_i64)
            })
            .and_then(map_stat)
    };
    for cls in classes {
        if cls.get("isStartingClass").and_then(Value::as_bool) == Some(true) {
            if let Some(ab) = extract_from_cls(cls) {
                return Some(ab);
            }
        }
    }
    classes.iter().find_map(extract_from_cls)
}

const MULTICLASS_SPELL_SLOTS: [[i64; 9]; 20] = [
    [2, 0, 0, 0, 0, 0, 0, 0, 0],
    [3, 0, 0, 0, 0, 0, 0, 0, 0],
    [4, 2, 0, 0, 0, 0, 0, 0, 0],
    [4, 3, 0, 0, 0, 0, 0, 0, 0],
    [4, 3, 2, 0, 0, 0, 0, 0, 0],
    [4, 3, 3, 0, 0, 0, 0, 0, 0],
    [4, 3, 3, 1, 0, 0, 0, 0, 0],
    [4, 3, 3, 2, 0, 0, 0, 0, 0],
    [4, 3, 3, 3, 1, 0, 0, 0, 0],
    [4, 3, 3, 3, 2, 0, 0, 0, 0],
    [4, 3, 3, 3, 2, 1, 0, 0, 0],
    [4, 3, 3, 3, 2, 1, 0, 0, 0],
    [4, 3, 3, 3, 2, 1, 1, 0, 0],
    [4, 3, 3, 3, 2, 1, 1, 0, 0],
    [4, 3, 3, 3, 2, 1, 1, 1, 0],
    [4, 3, 3, 3, 2, 1, 1, 1, 0],
    [4, 3, 3, 3, 2, 1, 1, 1, 1],
    [4, 3, 3, 3, 3, 1, 1, 1, 1],
    [4, 3, 3, 3, 3, 2, 1, 1, 1],
    [4, 3, 3, 3, 3, 2, 2, 1, 1],
];

fn resolve_class_spell_rules(cls: &Value) -> Option<&Map<String, Value>> {
    if let Some(sub) = cls
        .pointer("/subclassDefinition/spellRules")
        .and_then(Value::as_object)
    {
        let has_slots = sub
            .get("levelSpellSlots")
            .and_then(Value::as_array)
            .is_some_and(|rows| {
                rows.iter().any(|row| {
                    row.as_array().is_some_and(|cells| {
                        cells.iter().any(|c| c.as_i64().is_some_and(|n| n > 0))
                    })
                })
            });
        let is_pact = sub.get("isPactMagic").and_then(Value::as_bool) == Some(true);
        let has_div = sub
            .get("multiClassSpellSlotDivisor")
            .and_then(Value::as_i64)
            .is_some_and(|d| d > 0);
        if has_slots || is_pact || has_div {
            return Some(sub);
        }
    }
    cls.pointer("/definition/spellRules")
        .and_then(Value::as_object)
}

fn level_spell_slots_row(spell_rules: &Map<String, Value>, cls_lvl: i64) -> Option<&[Value]> {
    let rows = spell_rules.get("levelSpellSlots")?.as_array()?;
    let idx = if rows.len() == 20 {
        (cls_lvl - 1).max(0) as usize
    } else {
        cls_lvl.max(0) as usize
    };
    rows.get(idx)?.as_array().map(Vec::as_slice)
}

fn extract_spell_and_pact_slots(data: &Map<String, Value>, sheet: &mut Map<String, Value>) {
    let mut slot_max = [0_i64; 9];
    let mut slot_used = [0_i64; 9];
    let mut pact_level = 1_i64;
    let mut pact_max = 0_i64;
    let mut pact_used = 0_i64;

    if let Some(arr) = data.get("spellSlots").and_then(Value::as_array) {
        for entry in arr {
            let Some(lvl) = entry
                .get("level")
                .and_then(Value::as_i64)
                .filter(|&l| (1..=9).contains(&l))
            else {
                continue;
            };
            let idx = (lvl - 1) as usize;
            let used = entry.get("used").and_then(Value::as_i64).unwrap_or(0).max(0);
            let avail = entry
                .get("available")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0);
            slot_used[idx] = used;
            if avail > 0 {
                slot_max[idx] = slot_max[idx].max(avail);
            }
        }
    }

    let has_pact_array = data
        .get("pactMagic")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty());
    if let Some(arr) = data.get("pactMagic").and_then(Value::as_array) {
        for entry in arr {
            let Some(lvl) = entry
                .get("level")
                .and_then(Value::as_i64)
                .filter(|&l| (1..=5).contains(&l))
            else {
                continue;
            };
            let avail = entry
                .get("available")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .max(0);
            let used = entry.get("used").and_then(Value::as_i64).unwrap_or(0).max(0);
            if avail > 0 || used > 0 {
                pact_level = lvl;
                pact_max = pact_max.max(avail);
                pact_used = pact_used.max(used);
            }
        }
    }

    // Derive base spell slot maximums from class spellRules when DDB omits `available`.
    if let Some(classes) = data.get("classes").and_then(Value::as_array) {
        let mut standard_casters: Vec<(&Value, i64)> = Vec::new();
        for cls in classes {
            let cls_lvl = cls
                .get("level")
                .and_then(Value::as_i64)
                .unwrap_or(0)
                .clamp(0, 20);
            if cls_lvl == 0 {
                continue;
            }
            let spell_rules = resolve_class_spell_rules(cls);
            let is_pact = spell_rules
                .and_then(|r| r.get("isPactMagic"))
                .and_then(Value::as_bool)
                == Some(true)
                || (has_pact_array
                    && cls
                        .pointer("/definition/name")
                        .and_then(Value::as_str)
                        .is_some_and(|n| n.eq_ignore_ascii_case("warlock")));

            if is_pact {
                if pact_max == 0 {
                    if let Some(row) =
                        spell_rules.and_then(|r| level_spell_slots_row(r, cls_lvl))
                    {
                        for (idx, val) in row.iter().take(5).enumerate() {
                            if let Some(cnt) = val.as_i64().filter(|&n| n > 0) {
                                pact_level = (idx + 1) as i64;
                                pact_max = pact_max.max(cnt);
                            }
                        }
                    }
                }
                continue;
            }

            let can_cast = cls
                .pointer("/definition/canCastSpells")
                .and_then(Value::as_bool)
                == Some(true)
                || cls
                    .pointer("/subclassDefinition/canCastSpells")
                    .and_then(Value::as_bool)
                    == Some(true)
                || spell_rules
                    .and_then(|r| r.get("levelSpellSlots"))
                    .and_then(Value::as_array)
                    .is_some_and(|rows| !rows.is_empty());
            if can_cast {
                standard_casters.push((cls, cls_lvl));
            }
        }

        if standard_casters.len() == 1 {
            let (cls, cls_lvl) = standard_casters[0];
            let spell_rules = resolve_class_spell_rules(cls);
            if let Some(row) = spell_rules.and_then(|r| level_spell_slots_row(r, cls_lvl)) {
                for (idx, val) in row.iter().take(9).enumerate() {
                    if let Some(cnt) = val.as_i64().filter(|&n| n > 0) {
                        slot_max[idx] = slot_max[idx].max(cnt);
                    }
                }
            }
            if slot_max.iter().all(|&n| n == 0) {
                let divisor = spell_rules
                    .and_then(|r| r.get("multiClassSpellSlotDivisor"))
                    .and_then(Value::as_i64)
                    .filter(|&d| d > 0)
                    .unwrap_or(1);
                let round_up = spell_rules
                    .and_then(|r| r.get("multiClassSpellSlotRounding"))
                    .and_then(Value::as_i64)
                    == Some(2);
                let effective_lvl = if round_up {
                    (cls_lvl + divisor - 1) / divisor
                } else {
                    cls_lvl / divisor
                };
                if effective_lvl > 0 {
                    let row = MULTICLASS_SPELL_SLOTS
                        [(effective_lvl.clamp(1, 20) - 1) as usize];
                    for (idx, &cnt) in row.iter().enumerate() {
                        if cnt > 0 {
                            slot_max[idx] = slot_max[idx].max(cnt);
                        }
                    }
                }
            }
        } else if standard_casters.len() > 1 {
            let mut effective_caster_lvl = 0_i64;
            for (cls, cls_lvl) in standard_casters {
                let spell_rules = resolve_class_spell_rules(cls);
                let divisor = spell_rules
                    .and_then(|r| r.get("multiClassSpellSlotDivisor"))
                    .and_then(Value::as_i64)
                    .filter(|&d| d > 0)
                    .unwrap_or(1);
                let round_up = spell_rules
                    .and_then(|r| r.get("multiClassSpellSlotRounding"))
                    .and_then(Value::as_i64)
                    == Some(2);
                let contrib = if round_up {
                    (cls_lvl + divisor - 1) / divisor
                } else {
                    cls_lvl / divisor
                };
                effective_caster_lvl += contrib;
            }
            if effective_caster_lvl > 0 {
                let row = MULTICLASS_SPELL_SLOTS
                    [(effective_caster_lvl.clamp(1, 20) - 1) as usize];
                for (idx, &cnt) in row.iter().enumerate() {
                    if cnt > 0 {
                        slot_max[idx] = slot_max[idx].max(cnt);
                    }
                }
            }
        }
    }

    if let Some(arr) = data.get("bonusSpellSlots").and_then(Value::as_array) {
        for entry in arr {
            let Some(lvl) = entry
                .get("level")
                .and_then(Value::as_i64)
                .filter(|&l| (1..=9).contains(&l))
            else {
                continue;
            };
            let bonus = entry
                .get("value")
                .or_else(|| entry.get("available"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let idx = (lvl - 1) as usize;
            slot_max[idx] = (slot_max[idx] + bonus).max(0);
        }
    }

    if let Some(arr) = data.get("overrideSpellSlots").and_then(Value::as_array) {
        for entry in arr {
            let Some(lvl) = entry
                .get("level")
                .and_then(Value::as_i64)
                .filter(|&l| (1..=9).contains(&l))
            else {
                continue;
            };
            if let Some(ov) = entry
                .get("value")
                .or_else(|| entry.get("available"))
                .and_then(Value::as_i64)
                .filter(|&n| n > 0)
            {
                slot_max[(lvl - 1) as usize] = ov;
            }
        }
    }

    for idx in 0..9 {
        let lvl = idx + 1;
        let max_val = slot_max[idx].max(slot_used[idx]).clamp(0, 9);
        let used_val = slot_used[idx].clamp(0, max_val);
        sheet.insert(format!("spell_slot_{lvl}_max"), Value::from(max_val));
        sheet.insert(format!("spell_slot_{lvl}_used"), Value::from(used_val));
    }

    let pact_max_clamped = pact_max.max(pact_used).clamp(0, 4);
    let pact_used_clamped = pact_used.clamp(0, pact_max_clamped);
    sheet.insert(
        String::from("pact_slot_level"),
        Value::from(pact_level.clamp(1, 5)),
    );
    sheet.insert(String::from("pact_slot_max"), Value::from(pact_max_clamped));
    sheet.insert(
        String::from("pact_slot_used"),
        Value::from(pact_used_clamped),
    );
}

type ItemDefenseMap = HashMap<i64, (Vec<String>, Vec<String>)>;

struct ItemGrants {
    defenses: ItemDefenseMap,
    weapon_magic_bonuses: HashMap<i64, i64>,
    spell_bonuses: HashMap<i64, (i64, i64)>,
    inventory_def_ids: HashSet<i64>,
}

fn extract_item_grants(
    data: &Map<String, Value>,
    handled_mods: &mut HashSet<(String, String)>,
) -> ItemGrants {
    let mut defenses: ItemDefenseMap = HashMap::new();
    let mut weapon_magic_bonuses: HashMap<i64, i64> = HashMap::new();
    let mut spell_bonuses: HashMap<i64, (i64, i64)> = HashMap::new();
    let mut inventory_def_ids: HashSet<i64> = HashSet::new();

    if let Some(items) = data.get("inventory").and_then(Value::as_array) {
        for item in items {
            if let Some(def_id) = item
                .pointer("/definition/id")
                .and_then(Value::as_i64)
                .or_else(|| item.get("definitionEntityId").and_then(Value::as_i64))
            {
                inventory_def_ids.insert(def_id);
            }
        }
    }

    let mut apply_mod = |comp_id: i64, mod_obj: &Map<String, Value>| {
        let mod_type = mod_obj
            .get("type")
            .and_then(Value::as_str)
            .map(normalize_slug)
            .unwrap_or_default();
        let sub_type = mod_obj
            .get("subType")
            .and_then(Value::as_str)
            .or_else(|| mod_obj.get("friendlySubtypeName").and_then(Value::as_str))
            .map(normalize_slug)
            .unwrap_or_default();
        if mod_type == "bonus" && sub_type == "magic" {
            if let Some(v) = mod_obj
                .get("value")
                .and_then(Value::as_i64)
                .or_else(|| mod_obj.get("fixedValue").and_then(Value::as_i64))
            {
                let entry = weapon_magic_bonuses.entry(comp_id).or_insert(0);
                *entry = (*entry).max(v);
                handled_mods.insert((mod_type, sub_type));
            }
            return;
        }
        if mod_type == "bonus"
            && (sub_type == "spell-attacks"
                || sub_type == "spell-attack"
                || sub_type == "spell-save-dc")
        {
            if let Some(v) = mod_obj
                .get("value")
                .and_then(Value::as_i64)
                .or_else(|| mod_obj.get("fixedValue").and_then(Value::as_i64))
            {
                let entry = spell_bonuses.entry(comp_id).or_insert((0, 0));
                if sub_type == "spell-save-dc" {
                    entry.1 = entry.1.max(v);
                } else {
                    entry.0 = entry.0.max(v);
                }
                handled_mods.insert((mod_type, sub_type));
            }
            return;
        }
        if matches!(mod_type.as_str(), "resistance" | "immunity") {
            if let Some(dtype) = match_canonical_damage_type(&sub_type) {
                let entry = defenses.entry(comp_id).or_default();
                let target = if mod_type == "immunity" {
                    &mut entry.1
                } else {
                    &mut entry.0
                };
                if !target.iter().any(|existing| existing == dtype) {
                    target.push(dtype.to_string());
                }
                handled_mods.insert((mod_type, sub_type));
            }
        }
    };

    if let Some(item_mods) = map_pointer(data, &["modifiers", "item"]).and_then(Value::as_array) {
        for m in item_mods {
            let Some(obj) = m.as_object() else {
                continue;
            };
            let Some(comp_id) = obj.get("componentId").and_then(Value::as_i64) else {
                continue;
            };
            apply_mod(comp_id, obj);
        }
    }

    if let Some(items) = data.get("inventory").and_then(Value::as_array) {
        for item in items {
            let Some(def_id) = item.pointer("/definition/id").and_then(Value::as_i64) else {
                continue;
            };
            if let Some(granted) = item
                .pointer("/definition/grantedModifiers")
                .and_then(Value::as_array)
            {
                for gm in granted {
                    if let Some(gm_obj) = gm.as_object() {
                        apply_mod(def_id, gm_obj);
                    }
                }
            }
        }
    }

    ItemGrants {
        defenses,
        weapon_magic_bonuses,
        spell_bonuses,
        inventory_def_ids,
    }
}

fn extract_character_defenses(
    data: &Map<String, Value>,
    sheet: &mut Map<String, Value>,
    handled_mods: &mut HashSet<(String, String)>,
) {
    let inventory_def_ids: HashSet<i64> = data
        .get("inventory")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|it| it.pointer("/definition/id").and_then(Value::as_i64))
                .collect()
        })
        .unwrap_or_default();

    let mut resistances: Vec<String> = Vec::new();
    let mut immunities: Vec<String> = Vec::new();
    let mut vulnerabilities: Vec<String> = Vec::new();

    if let Some(mods_obj) = data.get("modifiers").and_then(Value::as_object) {
        for (bucket, arr_val) in mods_obj {
            let Some(arr) = arr_val.as_array() else {
                continue;
            };
            for item in arr {
                let Some(obj) = item.as_object() else {
                    continue;
                };
                if bucket == "item" {
                    if obj.get("isGranted").and_then(Value::as_bool) == Some(false) {
                        continue;
                    }
                    if let Some(cid) = obj.get("componentId").and_then(Value::as_i64) {
                        if inventory_def_ids.contains(&cid) {
                            continue;
                        }
                    }
                }
                let mod_type = obj
                    .get("type")
                    .and_then(Value::as_str)
                    .map(normalize_slug)
                    .unwrap_or_default();
                let raw_sub = obj
                    .get("subType")
                    .and_then(Value::as_str)
                    .map(normalize_slug)
                    .unwrap_or_default();
                let friendly_sub = obj
                    .get("friendlySubtypeName")
                    .and_then(Value::as_str)
                    .map(normalize_slug)
                    .unwrap_or_default();
                let dtype = match_canonical_damage_type(&raw_sub)
                    .or_else(|| match_canonical_damage_type(&friendly_sub));
                let Some(canonical) = dtype else {
                    continue;
                };
                let dest = match mod_type.as_str() {
                    "resistance" => &mut resistances,
                    "immunity" => &mut immunities,
                    "vulnerability" => &mut vulnerabilities,
                    _ => continue,
                };
                if !dest.iter().any(|existing| existing == canonical) {
                    dest.push(canonical.to_string());
                }
                let key_sub = if raw_sub.is_empty() {
                    friendly_sub
                } else {
                    raw_sub
                };
                handled_mods.insert((mod_type, key_sub));
            }
        }
    }

    for (key, list) in [
        ("damage_resistances", resistances),
        ("damage_vulnerabilities", vulnerabilities),
        ("damage_immunities", immunities),
    ] {
        if !list.is_empty() {
            sheet.insert(
                String::from(key),
                Value::Array(list.into_iter().map(Value::String).collect()),
            );
        }
    }
}

fn extract_currency(data: &Map<String, Value>, sheet: &mut Map<String, Value>) {
    let Some(curr) = data.get("currencies").and_then(Value::as_object) else {
        return;
    };
    let read_coin = |k: &str| curr.get(k).and_then(Value::as_i64).unwrap_or(0).max(0);
    let wallet = CurrencyWallet {
        cp: read_coin("cp"),
        sp: read_coin("sp"),
        ep: read_coin("ep"),
        gp: read_coin("gp"),
        pp: read_coin("pp"),
    };
    if let Ok(val) = serde_json::to_value(wallet) {
        sheet.insert(String::from("currency"), val);
    }
}

fn item_is_weapon_proficient(
    def: &Map<String, Value>,
    name: &str,
    mods: &[RawModifier],
    handled_mods: &mut HashSet<(String, String)>,
) -> bool {
    let mut has_simple = false;
    let mut has_martial = false;
    let mut specific_slugs: HashSet<String> = HashSet::new();

    for m in mods {
        if m.mod_type != "proficiency" {
            continue;
        }
        let slug = if m.sub_type.is_empty() {
            m.friendly_slug.clone().unwrap_or_default()
        } else {
            m.sub_type.clone()
        };
        if slug == "simple-weapons" || slug == "simple-weapon" {
            has_simple = true;
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
        } else if slug == "martial-weapons" || slug == "martial-weapon" {
            has_martial = true;
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
        } else if slug.contains("weapon") || slug == normalize_slug(name) {
            specific_slugs.insert(slug.clone());
        }
    }

    let item_type = def.get("type").and_then(Value::as_str).unwrap_or("");
    let type_slug = normalize_slug(item_type);
    let name_slug = normalize_slug(name);
    for m in mods {
        if m.mod_type == "proficiency"
            && ((!type_slug.is_empty() && m.matches_slug(&type_slug))
                || (!name_slug.is_empty() && m.matches_slug(&name_slug)))
        {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            return true;
        }
    }

    if !has_simple && !has_martial && specific_slugs.is_empty() {
        return true;
    }

    let category_id = def.get("categoryId").and_then(Value::as_i64);
    let lower_type = item_type.to_ascii_lowercase();
    match category_id {
        Some(1) => has_simple,
        Some(2) => has_martial,
        _ if lower_type.contains("simple") => has_simple,
        _ if lower_type.contains("martial") => has_martial,
        _ => has_simple || has_martial,
    }
}

fn extract_inventory_and_weapons(
    data: &Map<String, Value>,
    active_mods: &[RawModifier],
    grants: &ItemGrants,
    ability_mods: &[i64; 6],
    prof_bonus: i64,
    cv_overrides: &CharacterValueOverrides,
    handled_mods: &mut HashSet<(String, String)>,
) -> (Vec<InventoryItem>, Vec<SheetAction>, Vec<SheetAction>) {
    let mut inv_items = Vec::new();
    let mut weapon_attacks = Vec::new();
    let mut item_use_features = Vec::new();
    let Some(raw_items) = data.get("inventory").and_then(Value::as_array) else {
        return (inv_items, weapon_attacks, item_use_features);
    };

    let str_mod = ability_mods[0];
    let dex_mod = ability_mods[1];
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut used_atk_ids: HashSet<String> = HashSet::new();
    let mut used_itemuse_ids: HashSet<String> = HashSet::new();

    for (idx, item) in raw_items.iter().enumerate() {
        let Some(def) = item.get("definition").and_then(Value::as_object) else {
            continue;
        };
        let Some(name) = def
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let def_id = def.get("id").and_then(Value::as_i64);
        let item_entity_id = item.get("id").and_then(Value::as_i64).or(def_id);
        let raw_item_id = item_entity_id
            .map(|n| n.to_string())
            .unwrap_or_else(|| (idx + 1).to_string());
        let mut item_id = format!("ddb_item_{raw_item_id}");
        if !used_ids.insert(item_id.clone()) {
            item_id = dedup_ddb_id(&mut used_ids, format!("ddb_item_{raw_item_id}_{idx}"));
        }

        let quantity = item
            .get("quantity")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 9999) as u32;
        let weight = def
            .get("weight")
            .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|n| n as f64)))
            .unwrap_or(0.0)
            .max(0.0) as f32;
        let cost = def
            .get("cost")
            .and_then(|v| {
                v.as_i64()
                    .filter(|&n| n > 0)
                    .map(|n| format!("{n} gp"))
                    .or_else(|| {
                        v.as_f64()
                            .filter(|&f| f > 0.0)
                            .map(|f| format!("{f} gp"))
                    })
                    .or_else(|| {
                        v.as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                    })
            })
            .unwrap_or_default();
        let category = def
            .get("filterType")
            .or_else(|| def.get("type"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        let rarity = def
            .get("rarity")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_string();
        let equipped = item.get("equipped").and_then(Value::as_bool).unwrap_or(false);
        let requires_attunement = def
            .get("canAttune")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let attuned = item.get("isAttuned").and_then(Value::as_bool).unwrap_or(false);
        let (damage_resistances, damage_immunities) = def_id
            .and_then(|id| grants.defenses.get(&id))
            .cloned()
            .unwrap_or_default();
        let description = extract_clean_description(def);

        let filter_is_weapon = category.eq_ignore_ascii_case("weapon");
        let dmg_obj = def.get("damage").and_then(Value::as_object);
        let base_formula = dmg_obj.and_then(format_dndbeyond_dice);
        let is_weapon_attack = filter_is_weapon || base_formula.is_some();
        let magic_bonus = if is_weapon_attack {
            def_id
                .and_then(|id| grants.weapon_magic_bonuses.get(&id).copied())
                .unwrap_or(0)
        } else {
            0
        };
        let (item_spell_atk, item_spell_dc) = def_id
            .and_then(|id| grants.spell_bonuses.get(&id).copied())
            .unwrap_or((0, 0));

        inv_items.push(InventoryItem {
            id: item_id.clone(),
            name: name.to_string(),
            quantity,
            weight,
            cost,
            category: category.clone(),
            rarity,
            equipped,
            attuned,
            requires_attunement,
            damage_resistances,
            damage_immunities,
            bonuses: ItemStatBonuses {
                attack: magic_bonus,
                damage: magic_bonus,
                spell_attack: item_spell_atk,
                spell_save_dc: item_spell_dc,
                ..Default::default()
            },
            description: description.clone(),
            compendium_ref: None,
        });

        let (uses_max, uses_remaining, recharge) = item
            .as_object()
            .map(|o| extract_limited_use(o, Some(def)))
            .unwrap_or((None, None, None));
        let item_ext_ref = item.as_object().and_then(extract_external_ref);

        if is_weapon_attack {
            let props: Vec<String> = def
                .get("properties")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| {
                            p.get("name")
                                .and_then(Value::as_str)
                                .map(|s| s.trim().to_ascii_lowercase())
                        })
                        .collect()
                })
                .unwrap_or_default();
            let is_finesse = props.iter().any(|p| p == "finesse");
            let is_thrown = props.iter().any(|p| p == "thrown");
            let range_val = def.get("range").and_then(Value::as_i64).unwrap_or(5);
            let long_range = def.get("longRange").and_then(Value::as_i64).unwrap_or(0);
            let is_ranged = match def.get("attackType").and_then(Value::as_i64) {
                Some(2) => true,
                Some(1) => false,
                _ => range_val > 5 && !is_thrown,
            };

            let ab_mod = if is_finesse {
                str_mod.max(dex_mod)
            } else if is_ranged {
                dex_mod
            } else {
                str_mod
            };
            let cv_hit = item_entity_id
                .and_then(|id| cv_overrides.weapon_hit_bonus.get(&id).copied())
                .or_else(|| def_id.and_then(|id| cv_overrides.weapon_hit_bonus.get(&id).copied()))
                .unwrap_or(0);
            let cv_dmg = item_entity_id
                .and_then(|id| cv_overrides.weapon_dmg_bonus.get(&id).copied())
                .or_else(|| def_id.and_then(|id| cv_overrides.weapon_dmg_bonus.get(&id).copied()))
                .unwrap_or(0);
            let prof = if item_is_weapon_proficient(def, name, active_mods, handled_mods) {
                prof_bonus
            } else {
                0
            };
            let attack_bonus = (ab_mod + prof + cv_hit) as i32;
            let attack_type = if is_ranged {
                String::from("ranged_weapon")
            } else {
                String::from("melee_weapon")
            };

            let range_str = if long_range > range_val {
                format!("{range_val}/{long_range} ft")
            } else {
                format!("{range_val} ft")
            };

            let mut damage_parts = Vec::new();
            if let Some(formula) = base_formula {
                let total_dmg_bonus = ab_mod + cv_dmg;
                let dtype = def
                    .get("damageType")
                    .and_then(Value::as_str)
                    .map(|s| {
                        match_canonical_damage_type(s)
                            .map(str::to_string)
                            .unwrap_or_else(|| s.trim().to_ascii_lowercase())
                    })
                    .unwrap_or_default();
                damage_parts.push(DamagePartSpec {
                    formula: append_flat_bonus_to_formula(&formula, total_dmg_bonus),
                    damage_type: dtype,
                });
            }

            let base_atk_id = if item_entity_id.is_some() {
                format!("ddb_atk_{raw_item_id}")
            } else {
                format!("ddb_atk_{raw_item_id}_{idx}")
            };
            let mut action = SheetAction {
                id: dedup_ddb_id(&mut used_atk_ids, base_atk_id),
                name: name.to_string(),
                category: String::from("attack"),
                activation: String::from("Action"),
                range: range_str,
                attack_bonus: Some(attack_bonus),
                attack_type: Some(attack_type),
                save_ability: None,
                save_dc: None,
                save_half_on_success: false,
                damage_parts,
                healing_formula: None,
                uses_max,
                uses_remaining,
                recharge,
                description,
                source_array_key: Some(String::from("sheet_attacks")),
                external_ref: item_ext_ref,
                spell_level: None,
                prepared: None,
                ritual: false,
                concentration: false,
                upcast_scaling: Vec::new(),
                upcast_note: None,
                attack_ability: None,
                attack_bonus_misc: (magic_bonus != 0).then_some(magic_bonus as i32),
                damage_bonus_misc: (magic_bonus != 0).then_some(magic_bonus as i32),
                source_item_id: Some(item_id.clone()),
            };
            action.normalize_resolution();
            weapon_attacks.push(action);
        } else if uses_max.is_some() {
            let base_use_id = if item_entity_id.is_some() {
                format!("ddb_itemuse_{raw_item_id}")
            } else {
                format!("ddb_itemuse_{raw_item_id}_{idx}")
            };
            item_use_features.push(SheetAction {
                id: dedup_ddb_id(&mut used_itemuse_ids, base_use_id),
                name: name.to_string(),
                category: String::from("feature"),
                activation: String::from("Action"),
                range: String::new(),
                attack_bonus: None,
                attack_type: None,
                save_ability: None,
                save_dc: None,
                save_half_on_success: false,
                damage_parts: Vec::new(),
                healing_formula: None,
                uses_max,
                uses_remaining,
                recharge,
                description,
                source_array_key: Some(String::from("sheet_features")),
                external_ref: item_ext_ref,
                spell_level: None,
                prepared: None,
                ritual: false,
                concentration: false,
                upcast_scaling: Vec::new(),
                upcast_note: None,
                attack_ability: None,
                attack_bonus_misc: None,
                damage_bonus_misc: None,
                source_item_id: Some(item_id.clone()),
            });
        }
    }

    (inv_items, weapon_attacks, item_use_features)
}

fn extract_custom_actions(
    data: &Map<String, Value>,
    ability_mods: &[i64; 6],
    prof_bonus: i64,
) -> (Vec<SheetAction>, Vec<SheetAction>) {
    let mut attacks = Vec::new();
    let mut features = Vec::new();
    let Some(arr) = data.get("customActions").and_then(Value::as_array) else {
        return (attacks, features);
    };
    let mut used_ids: HashSet<String> = HashSet::new();

    for (idx, item) in arr.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(name) = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let dice_formula = obj
            .get("dice")
            .and_then(Value::as_object)
            .and_then(format_dndbeyond_dice);
        let damage_type = obj
            .get("damageTypeId")
            .and_then(Value::as_i64)
            .and_then(damage_type_id_to_str)
            .map(str::to_string)
            .unwrap_or_default();
        let mut damage_parts = Vec::new();
        if let Some(formula) = dice_formula {
            let bonus = obj
                .get("damageBonus")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            damage_parts.push(DamagePartSpec {
                formula: append_flat_bonus_to_formula(&formula, bonus),
                damage_type,
            });
        }
        let stat_id = obj.get("statId").and_then(Value::as_i64).unwrap_or(0);
        let stat_mod = mod_for_stat_id(ability_mods, stat_id);
        let to_hit_bonus = obj.get("toHitBonus").and_then(Value::as_i64);
        let is_proficient = obj
            .get("isProficient")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let display_as_attack = obj
            .get("displayAsAttack")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || to_hit_bonus.is_some();
        let attack_bonus = if display_as_attack {
            Some(
                (to_hit_bonus.unwrap_or(0)
                    + stat_mod
                    + if is_proficient { prof_bonus } else { 0 }) as i32,
            )
        } else {
            None
        };
        let save_ability = obj
            .get("saveStatId")
            .and_then(Value::as_i64)
            .and_then(stat_id_to_ability_short)
            .map(str::to_string);
        let save_dc = obj
            .get("fixedSaveDc")
            .and_then(Value::as_i64)
            .map(|v| v as i32);
        let description = extract_clean_description(obj);
        let range = obj
            .get("range")
            .and_then(Value::as_i64)
            .filter(|&r| r > 0)
            .map(|r| format!("{r} ft"))
            .unwrap_or_default();

        let is_attack = attack_bonus.is_some();
        let base_custom_id = extract_json_id(obj, "id")
            .map(|id| format!("ddb_custom_{id}"))
            .unwrap_or_else(|| format!("ddb_custom_{idx}"));
        let mut action = SheetAction {
            id: dedup_ddb_id(&mut used_ids, base_custom_id),
            name: name.to_string(),
            category: if is_attack {
                String::from("attack")
            } else {
                String::from("feature")
            },
            activation: format_activation(Some(obj)),
            range,
            attack_bonus,
            attack_type: is_attack.then(|| String::from("melee_weapon")),
            save_ability,
            save_dc,
            save_half_on_success: false,
            damage_parts,
            healing_formula: None,
            uses_max: None,
            uses_remaining: None,
            recharge: None,
            description,
            source_array_key: Some(if is_attack {
                String::from("sheet_attacks")
            } else {
                String::from("sheet_features")
            }),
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
        action.normalize_resolution();
        if is_attack {
            attacks.push(action);
        } else {
            features.push(action);
        }
    }

    (attacks, features)
}

fn format_spell_range(def: &Map<String, Value>) -> String {
    let Some(r) = def.get("range").and_then(Value::as_object) else {
        return String::new();
    };
    let origin = r
        .get("origin")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let range_val = r.get("rangeValue").and_then(Value::as_i64).unwrap_or(0);
    let aoe_val = r.get("aoeValue").and_then(Value::as_i64).unwrap_or(0);
    let aoe_type = r
        .get("aoeType")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");

    let mut base = if range_val > 0 {
        format!("{range_val} ft")
    } else if !origin.is_empty() {
        origin.to_string()
    } else {
        String::new()
    };
    if aoe_val > 0 {
        let aoe = if aoe_type.is_empty() {
            format!("({aoe_val} ft)")
        } else {
            format!("({aoe_val} ft {aoe_type})")
        };
        if base.is_empty() {
            base = aoe;
        } else {
            base = format!("{base} {aoe}");
        }
    }
    base
}

fn push_unique_note(notes: &mut Vec<String>, raw: &str) {
    let clean = strip_html_tags(raw);
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return;
    }
    if !notes.iter().any(|existing| existing.eq_ignore_ascii_case(trimmed)) {
        notes.push(trimmed.to_string());
    }
}

fn collect_at_higher_level_notes(ahl: &Map<String, Value>, out_notes: &mut Vec<String>) {
    for key in [
        "additionalTargets",
        "additionalAttacks",
        "duration",
        "areaOfEffect",
        "creatures",
        "special",
    ] {
        if let Some(arr) = ahl.get(key).and_then(Value::as_array) {
            for item in arr {
                if let Some(s) = item.as_str() {
                    push_unique_note(out_notes, s);
                } else if let Some(obj) = item.as_object() {
                    if let Some(d) = obj
                        .get("description")
                        .or_else(|| obj.get("details"))
                        .and_then(Value::as_str)
                    {
                        push_unique_note(out_notes, d);
                    }
                }
            }
        }
    }
}

fn extract_at_higher_levels(
    ahl: &Map<String, Value>,
    target: Option<UpcastTarget>,
    out_scaling: &mut Vec<SpellUpcastScaling>,
    out_notes: &mut Vec<String>,
    include_rules: bool,
    is_cantrip: bool,
) {
    let scale_type = ahl
        .get("scaleType")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if is_cantrip && scale_type != "characterlevel" {
        return;
    }
    if scale_type == "characterlevel" && !is_cantrip {
        return;
    }

    collect_at_higher_level_notes(ahl, out_notes);

    let mode = if scale_type == "characterlevel" {
        UpcastMode::CharacterLevel
    } else if scale_type == "spelllevel" {
        UpcastMode::AtSlotLevel
    } else {
        UpcastMode::PerSlotLevel
    };

    let defs_arr = ahl
        .get("higherLevelDefinitions")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .or_else(|| {
            ahl.get("points")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty())
        });

    let Some(defs) = defs_arr else {
        return;
    };

    let mut per_level_formula: Option<(u8, String)> = None;
    let mut level_steps: Vec<UpcastLevelStep> = Vec::new();

    for entry in defs {
        let Some(eobj) = entry.as_object() else {
            continue;
        };
        let details = eobj
            .get("details")
            .or_else(|| eobj.get("description"))
            .and_then(Value::as_str)
            .map(strip_html_tags)
            .unwrap_or_default();
        if !details.is_empty() {
            push_unique_note(out_notes, &details);
        }

        if !include_rules || target.is_none() {
            continue;
        }

        let dice_formula = eobj
            .get("dice")
            .or_else(|| eobj.get("die"))
            .and_then(Value::as_object)
            .and_then(format_dndbeyond_dice);
        let flat_val = eobj
            .get("value")
            .and_then(Value::as_i64)
            .filter(|&v| v != 0);

        let formula = if let Some(df) = dice_formula {
            Some(df)
        } else if let Some(v) = flat_val {
            if details.is_empty() {
                Some(v.to_string())
            } else {
                push_unique_note(out_notes, &format!("{v:+} {details}"));
                None
            }
        } else {
            None
        };

        let Some(formula) = formula else {
            continue;
        };
        let raw_level = eobj
            .get("level")
            .and_then(Value::as_i64)
            .unwrap_or(1);

        match mode {
            UpcastMode::PerSlotLevel => {
                if per_level_formula.is_none() {
                    let step = if raw_level > 0 {
                        raw_level.clamp(1, 9) as u8
                    } else {
                        1
                    };
                    per_level_formula = Some((step, formula));
                }
            }
            UpcastMode::AtSlotLevel => {
                if (1..=9).contains(&raw_level) {
                    level_steps.push(UpcastLevelStep {
                        slot_level: raw_level as u8,
                        formula,
                    });
                }
            }
            UpcastMode::CharacterLevel => {
                if (1..=20).contains(&raw_level) {
                    level_steps.push(UpcastLevelStep {
                        slot_level: raw_level as u8,
                        formula,
                    });
                }
            }
        }
    }

    if !include_rules {
        return;
    }
    let Some(target) = target else {
        return;
    };

    match mode {
        UpcastMode::PerSlotLevel => {
            if let Some((per_level_step, formula)) = per_level_formula {
                out_scaling.push(SpellUpcastScaling {
                    mode: UpcastMode::PerSlotLevel,
                    target,
                    per_level_step,
                    formula: Some(formula),
                    steps: Vec::new(),
                });
            }
        }
        UpcastMode::AtSlotLevel => {
            if !level_steps.is_empty() {
                level_steps.sort_by_key(|s| s.slot_level);
                out_scaling.push(SpellUpcastScaling {
                    mode: UpcastMode::AtSlotLevel,
                    target,
                    per_level_step: 1,
                    formula: None,
                    steps: level_steps,
                });
            }
        }
        UpcastMode::CharacterLevel => {
            if !level_steps.is_empty() {
                level_steps.sort_by_key(|s| s.slot_level);
                level_steps.dedup_by_key(|s| s.slot_level);
                out_scaling.push(SpellUpcastScaling {
                    mode: UpcastMode::CharacterLevel,
                    target,
                    per_level_step: 1,
                    formula: None,
                    steps: level_steps,
                });
            }
        }
    }
}

fn parse_spell_entry(
    entry: &Value,
    ability_mods: &[i64; 6],
    default_cast_mod: i64,
    prof_bonus: i64,
    spell_misc_bonus: i64,
    idx: usize,
) -> Option<(i64, SheetAction)> {
    let obj = entry.as_object()?;
    let def = obj
        .get("definition")
        .and_then(Value::as_object)
        .unwrap_or(obj);
    let name = def
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let level = def.get("level").and_then(Value::as_i64).unwrap_or(0);
    let cast_mod = obj
        .get("spellCastingAbilityId")
        .and_then(Value::as_i64)
        .filter(|id| (1..=6).contains(id))
        .map(|id| mod_for_stat_id(ability_mods, id))
        .unwrap_or(default_cast_mod);

    let activation = format_activation(def.get("activation").and_then(Value::as_object));
    let range = format_spell_range(def);
    let description = extract_clean_description(def);

    let atk_type_num = def.get("attackType").and_then(Value::as_i64);
    let needs_attack = def.get("requiresAttackRoll").and_then(Value::as_bool) == Some(true)
        || matches!(atk_type_num, Some(1 | 2));
    let (attack_bonus, attack_type) = if needs_attack {
        let kind = if atk_type_num == Some(1) {
            String::from("melee_spell")
        } else {
            String::from("ranged_spell")
        };
        (
            Some((prof_bonus + cast_mod + spell_misc_bonus) as i32),
            Some(kind),
        )
    } else {
        (None, None)
    };

    let save_ability = def
        .get("saveDcAbilityId")
        .and_then(Value::as_i64)
        .and_then(stat_id_to_ability_short)
        .map(str::to_string);
    let needs_save = def.get("requiresSavingThrow").and_then(Value::as_bool) == Some(true)
        || save_ability.is_some();
    let save_dc = if needs_save && save_ability.is_some() {
        Some((8 + prof_bonus + cast_mod + spell_misc_bonus) as i32)
    } else {
        None
    };
    let lower_desc = description.to_ascii_lowercase();
    let save_half_on_success = lower_desc.contains("half as much damage")
        || lower_desc.contains("half damage");

    let mut damage_parts = Vec::new();
    let mut healing_formula: Option<String> = None;
    let mut upcast_scaling: Vec<SpellUpcastScaling> = Vec::new();
    let mut upcast_notes: Vec<String> = Vec::new();
    if let Some(mods) = def.get("modifiers").and_then(Value::as_array) {
        for m in mods {
            let Some(mobj) = m.as_object() else {
                continue;
            };
            let mtype = mobj
                .get("type")
                .and_then(Value::as_str)
                .map(normalize_slug)
                .unwrap_or_default();
            let sub = mobj
                .get("subType")
                .and_then(Value::as_str)
                .or_else(|| mobj.get("friendlySubtypeName").and_then(Value::as_str))
                .map(normalize_slug)
                .unwrap_or_default();
            let formula = mobj
                .get("die")
                .and_then(Value::as_object)
                .and_then(format_dndbeyond_dice);
            let Some(formula) = formula else {
                continue;
            };
            if mtype == "damage" {
                let dtype = match_canonical_damage_type(&sub)
                    .map(str::to_string)
                    .unwrap_or_else(|| sub.clone());
                let part_index = damage_parts.len();
                damage_parts.push(DamagePartSpec {
                    formula,
                    damage_type: dtype,
                });
                if let Some(ahl) = mobj.get("atHigherLevels").and_then(Value::as_object) {
                    extract_at_higher_levels(
                        ahl,
                        Some(UpcastTarget::Damage { part_index }),
                        &mut upcast_scaling,
                        &mut upcast_notes,
                        true,
                        level == 0,
                    );
                }
            } else if mtype == "bonus" && sub == "hit-points" && healing_formula.is_none() {
                healing_formula = Some(formula);
                if let Some(ahl) = mobj.get("atHigherLevels").and_then(Value::as_object) {
                    extract_at_higher_levels(
                        ahl,
                        Some(UpcastTarget::Healing),
                        &mut upcast_scaling,
                        &mut upcast_notes,
                        true,
                        level == 0,
                    );
                }
            }
        }
    }

    if let Some(ahl) = def.get("atHigherLevels").and_then(Value::as_object) {
        let fallback_target = if healing_formula.is_some() && damage_parts.is_empty() {
            Some(UpcastTarget::Healing)
        } else if !damage_parts.is_empty() {
            Some(UpcastTarget::Damage { part_index: 0 })
        } else {
            None
        };
        let include_rules = upcast_scaling.is_empty();
        extract_at_higher_levels(
            ahl,
            fallback_target,
            &mut upcast_scaling,
            &mut upcast_notes,
            include_rules,
            level == 0,
        );
    }
    let upcast_note = (!upcast_notes.is_empty()).then(|| upcast_notes.join(" · "));

    let base_spell_id = extract_json_id(obj, "id")
        .or_else(|| extract_json_id(def, "id"))
        .map(|id| format!("ddb_spell_{id}"))
        .unwrap_or_else(|| format!("ddb_spell_{}_{idx}", normalize_slug(name)));
    let (uses_max, uses_remaining, recharge) = extract_limited_use(obj, None);
    let prepared = Some(
        level == 0
            || obj.get("alwaysPrepared").and_then(Value::as_bool) == Some(true)
            || obj.get("prepared").and_then(Value::as_bool) == Some(true),
    );
    let ritual = def.get("ritual").and_then(Value::as_bool) == Some(true);
    let concentration = def.get("concentration").and_then(Value::as_bool) == Some(true);
    let mut action = SheetAction {
        id: base_spell_id,
        name: name.to_string(),
        category: String::from("spell"),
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
        source_array_key: Some(String::from("sheet_spells")),
        external_ref: extract_external_ref(obj),
        spell_level: Some(level.clamp(0, 9) as i32),
        prepared,
        ritual,
        concentration,
        upcast_scaling,
        upcast_note,
        attack_ability: None,
        attack_bonus_misc: None,
        damage_bonus_misc: None,
        source_item_id: None,
    };
    action.normalize_resolution();
    Some((level, action))
}

fn extract_spells(
    data: &Map<String, Value>,
    ability_mods: &[i64; 6],
    prof_bonus: i64,
    spell_misc_bonus: i64,
) -> Vec<SheetAction> {
    let mut class_cast_stat: HashMap<i64, i64> = HashMap::new();
    let mut default_cast_stat: Option<i64> = None;

    if let Some(classes) = data.get("classes").and_then(Value::as_array) {
        for cls in classes {
            let class_id = cls.get("id").and_then(Value::as_i64);
            let cast_stat = cls
                .pointer("/subclassDefinition/spellCastingAbilityId")
                .and_then(Value::as_i64)
                .or_else(|| {
                    cls.pointer("/definition/spellCastingAbilityId")
                        .and_then(Value::as_i64)
                });
            if let Some(stat_id) = cast_stat.filter(|id| (1..=6).contains(id)) {
                if let Some(cid) = class_id {
                    class_cast_stat.insert(cid, stat_id);
                }
                if default_cast_stat.is_none() {
                    default_cast_stat = Some(stat_id);
                }
            }
        }
    }

    let fallback_cast_mod = default_cast_stat
        .map(|id| mod_for_stat_id(ability_mods, id))
        .unwrap_or_else(|| ability_mods[3].max(ability_mods[4]).max(ability_mods[5]));

    let mut out = Vec::new();
    let mut seen: HashSet<(String, i64)> = HashSet::new();
    let mut used_spell_ids: HashSet<String> = HashSet::new();
    let mut push_spell = |entry: &Value, cast_mod: i64, idx: usize| {
        if let Some((lvl, mut action)) =
            parse_spell_entry(
                entry,
                ability_mods,
                cast_mod,
                prof_bonus,
                spell_misc_bonus,
                idx,
            )
        {
            let key = (action.name.to_ascii_lowercase(), lvl);
            if seen.insert(key) {
                action.id = dedup_ddb_id(&mut used_spell_ids, action.id);
                out.push(action);
            }
        }
    };

    if let Some(class_buckets) = data.get("classSpells").and_then(Value::as_array) {
        for bucket in class_buckets {
            let cid = bucket.get("characterClassId").and_then(Value::as_i64);
            let bucket_mod = cid
                .and_then(|id| class_cast_stat.get(&id).copied())
                .map(|sid| mod_for_stat_id(ability_mods, sid))
                .unwrap_or(fallback_cast_mod);
            if let Some(spells) = bucket.get("spells").and_then(Value::as_array) {
                for (idx, sp) in spells.iter().enumerate() {
                    push_spell(sp, bucket_mod, idx);
                }
            }
        }
    }

    if let Some(spells_obj) = data.get("spells").and_then(Value::as_object) {
        for arr_val in spells_obj.values() {
            if let Some(spells) = arr_val.as_array() {
                for (idx, sp) in spells.iter().enumerate() {
                    push_spell(sp, fallback_cast_mod, idx + 1000);
                }
            }
        }
    }

    out
}

fn push_or_enrich_feature(
    features: &mut Vec<SheetAction>,
    seen_index: &mut HashMap<String, usize>,
    mut candidate: SheetAction,
) {
    let key = normalize_slug(&candidate.name);
    if key.is_empty() {
        return;
    }
    if let Some(&existing_idx) = seen_index.get(&key) {
        if !features[existing_idx].is_active_ability() && candidate.is_active_ability() {
            if candidate.description.is_empty() && !features[existing_idx].description.is_empty() {
                candidate.description = std::mem::take(&mut features[existing_idx].description);
            }
            candidate.normalize_resolution();
            features[existing_idx] = candidate;
            return;
        }
        if features[existing_idx].description.is_empty() && !candidate.description.is_empty() {
            features[existing_idx].description = candidate.description;
        }
        return;
    }
    candidate.normalize_resolution();
    seen_index.insert(key, features.len());
    features.push(candidate);
}

fn extract_actions_and_traits(
    data: &Map<String, Value>,
    ability_mods: &[i64; 6],
    prof_bonus: i64,
    features: &mut Vec<SheetAction>,
) {
    let mut seen_index: HashMap<String, usize> = HashMap::new();
    let mut used_feature_ids: HashSet<String> = HashSet::new();
    for (idx, feat) in features.iter().enumerate() {
        seen_index.insert(normalize_slug(&feat.name), idx);
        used_feature_ids.insert(feat.id.clone());
    }

    if let Some(actions_obj) = data.get("actions").and_then(Value::as_object) {
        for (bucket, arr_val) in actions_obj {
            let Some(arr) = arr_val.as_array() else {
                continue;
            };
            for (idx, entry) in arr.iter().enumerate() {
                let Some(obj) = entry.as_object() else {
                    continue;
                };
                if obj.get("hideInSheet").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                let Some(name) = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let mut damage_parts = Vec::new();
                if let Some(formula) = obj
                    .get("dice")
                    .and_then(Value::as_object)
                    .and_then(format_dndbeyond_dice)
                {
                    let dtype = obj
                        .get("damageTypeId")
                        .and_then(Value::as_i64)
                        .and_then(damage_type_id_to_str)
                        .map(str::to_string)
                        .or_else(|| {
                            obj.get("damageType")
                                .and_then(Value::as_str)
                                .and_then(match_canonical_damage_type)
                                .map(str::to_string)
                        })
                        .unwrap_or_default();
                    damage_parts.push(DamagePartSpec {
                        formula,
                        damage_type: dtype,
                    });
                }

                let save_ability = obj
                    .get("saveStatId")
                    .and_then(Value::as_i64)
                    .and_then(stat_id_to_ability_short)
                    .map(str::to_string);
                let save_dc = obj
                    .get("fixedSaveDc")
                    .and_then(Value::as_i64)
                    .map(|v| v as i32)
                    .or_else(|| {
                        save_ability.as_ref().and_then(|_| {
                            obj.get("abilityModifierStatId")
                                .and_then(Value::as_i64)
                                .map(|sid| {
                                    (8 + prof_bonus + mod_for_stat_id(ability_mods, sid)) as i32
                                })
                        })
                    });

                let lim = obj.get("limitedUse").and_then(Value::as_object);
                let uses_max = lim
                    .and_then(|l| l.get("maxUses").and_then(Value::as_i64))
                    .filter(|&n| n > 0)
                    .map(|n| n as i32);
                let used = lim
                    .and_then(|l| l.get("numberUsed").and_then(Value::as_i64))
                    .unwrap_or(0)
                    .max(0) as i32;
                let uses_remaining = uses_max.map(|max| (max - used).clamp(0, max));
                let recharge =
                    format_reset_type(lim.and_then(|l| l.get("resetType").and_then(Value::as_i64)));

                let description = extract_clean_description(obj);
                let lower_desc = description.to_ascii_lowercase();
                let save_half_on_success = lower_desc.contains("half as much damage")
                    || lower_desc.contains("half damage");

                let base_act_id = match (
                    extract_json_id(obj, "id"),
                    extract_json_id(obj, "entityTypeId"),
                ) {
                    (Some(id), Some(etid)) => format!("ddb_act_{bucket}_{id}_{etid}"),
                    (Some(id), None) => format!("ddb_act_{bucket}_{id}"),
                    (None, _) => format!("ddb_act_{bucket}_{idx}"),
                };
                let candidate = SheetAction {
                    id: dedup_ddb_id(&mut used_feature_ids, base_act_id),
                    name: name.to_string(),
                    category: String::from("feature"),
                    activation: obj
                        .get("activation")
                        .and_then(Value::as_object)
                        .and_then(|a| format_activation_optional(Some(a)))
                        .or_else(|| format_activation_optional(Some(obj)))
                        .unwrap_or_default(),
                    range: String::new(),
                    attack_bonus: None,
                    attack_type: None,
                    save_ability,
                    save_dc,
                    save_half_on_success,
                    damage_parts,
                    healing_formula: None,
                    uses_max,
                    uses_remaining,
                    recharge,
                    description,
                    source_array_key: Some(String::from("sheet_features")),
                    external_ref: extract_external_ref(obj),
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
                push_or_enrich_feature(features, &mut seen_index, candidate);
            }
        }
    }

    if let Some(classes) = data.get("classes").and_then(Value::as_array) {
        for (cidx, cls) in classes.iter().enumerate() {
            let class_lvl = cls.get("level").and_then(Value::as_i64).unwrap_or(1);
            if let Some(class_feats) = cls.get("classFeatures").and_then(Value::as_array) {
                for (fidx, cf) in class_feats.iter().enumerate() {
                    let Some(def) = cf.get("definition").and_then(Value::as_object) else {
                        continue;
                    };
                    if def.get("hideInSheet").and_then(Value::as_bool) == Some(true) {
                        continue;
                    }
                    let req_lvl = def
                        .get("requiredLevel")
                        .and_then(Value::as_i64)
                        .unwrap_or(1);
                    if req_lvl > class_lvl {
                        continue;
                    }
                    let Some(name) = def
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    else {
                        continue;
                    };
                    let base_cls_id = extract_json_id(def, "id")
                        .or_else(|| cf.as_object().and_then(|o| extract_json_id(o, "id")))
                        .map(|id| format!("ddb_clsfeat_{id}"))
                        .unwrap_or_else(|| format!("ddb_clsfeat_{cidx}_{fidx}"));
                    let candidate = SheetAction {
                        id: dedup_ddb_id(&mut used_feature_ids, base_cls_id),
                        name: name.to_string(),
                        category: String::from("feature"),
                        activation: String::from("Feature"),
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
                        description: extract_clean_description(def),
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
                    push_or_enrich_feature(features, &mut seen_index, candidate);
                }
            }
        }
    }

    if let Some(racial) = map_pointer(data, &["race", "racialTraits"]).and_then(Value::as_array) {
        for (idx, rt) in racial.iter().enumerate() {
            let Some(def) = rt.get("definition").and_then(Value::as_object) else {
                continue;
            };
            if def.get("hideInSheet").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let Some(name) = def
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let base_trait_id = extract_json_id(def, "id")
                .or_else(|| rt.as_object().and_then(|o| extract_json_id(o, "id")))
                .map(|id| format!("ddb_trait_{id}"))
                .unwrap_or_else(|| format!("ddb_trait_{idx}"));
            let candidate = SheetAction {
                id: dedup_ddb_id(&mut used_feature_ids, base_trait_id),
                name: name.to_string(),
                category: String::from("feature"),
                activation: String::from("Trait"),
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
                description: extract_clean_description(def),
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
            push_or_enrich_feature(features, &mut seen_index, candidate);
        }
    }

    if let Some(feats) = data.get("feats").and_then(Value::as_array) {
        for (idx, f) in feats.iter().enumerate() {
            let def = f
                .get("definition")
                .and_then(Value::as_object)
                .or_else(|| f.as_object());
            let Some(def) = def else {
                continue;
            };
            if def.get("hideInSheet").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let Some(name) = def
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let base_feat_id = extract_json_id(def, "id")
                .or_else(|| f.as_object().and_then(|o| extract_json_id(o, "id")))
                .map(|id| format!("ddb_feat_{id}"))
                .unwrap_or_else(|| format!("ddb_feat_{idx}"));
            let candidate = SheetAction {
                id: dedup_ddb_id(&mut used_feature_ids, base_feat_id),
                name: name.to_string(),
                category: String::from("feature"),
                activation: String::from("Feat"),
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
                description: extract_clean_description(def),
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
            push_or_enrich_feature(features, &mut seen_index, candidate);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalize_dndbeyond_target_accepts_valid_inputs_and_rejects_untrusted_hosts() {
        let by_id = normalize_dndbeyond_target(" 12345678 ").unwrap();
        assert_eq!(by_id.character_id, 12345678);
        assert_eq!(
            by_id.url,
            "https://character-service.dndbeyond.com/character/v5/character/12345678?includeCustomItems=true"
        );

        let by_web = normalize_dndbeyond_target("https://www.dndbeyond.com/characters/987654?foo=bar#top")
            .unwrap();
        assert_eq!(by_web.character_id, 987654);
        assert_eq!(
            by_web.url,
            "https://character-service.dndbeyond.com/character/v5/character/987654?includeCustomItems=true"
        );

        let by_profile =
            normalize_dndbeyond_target("https://dndbeyond.com/profile/alice/characters/424242")
                .unwrap();
        assert_eq!(by_profile.character_id, 424242);

        let by_service = normalize_dndbeyond_target(
            "https://character-service.dndbeyond.com/character/v5/character/55555?includeCustomItems=false",
        )
        .unwrap();
        assert_eq!(by_service.character_id, 55555);
        assert_eq!(
            by_service.url,
            "https://character-service.dndbeyond.com/character/v5/character/55555?includeCustomItems=true"
        );

        for invalid in [
            "",
            "0",
            "abc",
            "https://evil.com/characters/12345678",
            "https://dndbeyond.com.evil.com/characters/12345678",
            "https://dndbeyond.com@evil.com/characters/12345678",
            "https://www.dndbeyond.com:8443/characters/12345678",
            "https://www.dndbeyond.com/campaigns/12345678",
            "https://www.dndbeyond.com/characters/notanumber",
        ] {
            assert!(
                normalize_dndbeyond_target(invalid).is_err(),
                "expected rejection for '{invalid}'"
            );
        }
    }

    #[test]
    fn parse_wrapped_2014_payload_reduces_modifiers_and_collects_warnings() {
        let payload = json!({
            "success": true,
            "data": {
                "name": "Rowan",
                "baseHitPoints": 28,
                "bonusHitPoints": 3,
                "removedHitPoints": 5,
                "temporaryHitPoints": 4,
                "inspiration": true,
                "alignmentId": 2,
                "race": {
                    "fullName": "Highfolk",
                    "weightSpeeds": { "normal": { "walk": 30 } }
                },
                "background": {
                    "definition": { "name": "Wayfarer" }
                },
                "classes": [
                    {
                        "level": 3,
                        "hitDiceUsed": 1,
                        "isStartingClass": true,
                        "definition": { "name": "Vanguard", "hitDice": 10, "isLegacy": true }
                    },
                    {
                        "level": 2,
                        "hitDiceUsed": 0,
                        "isStartingClass": false,
                        "definition": { "name": "Scholar", "hitDice": 6, "isLegacy": true }
                    }
                ],
                "stats": [
                    { "id": 1, "value": 15 },
                    { "id": 2, "value": 14 },
                    { "id": 3, "value": 14 },
                    { "id": 4, "value": 10 },
                    { "id": 5, "value": 12 },
                    { "id": 6, "value": 8 }
                ],
                "bonusStats": [
                    { "id": 1, "value": 2 }
                ],
                "overrideStats": [
                    { "id": 4, "value": 19 }
                ],
                "deathSaves": { "successCount": 2, "failCount": 1 },
                "inventory": [
                    {
                        "equipped": true,
                        "definition": { "id": 101, "name": "Scaled Mail", "armorClass": 14, "armorTypeId": 2, "filterType": "Armor" }
                    },
                    {
                        "equipped": true,
                        "definition": { "id": 102, "name": "Oak Shield", "armorClass": 2, "armorTypeId": 4, "type": "Shield" }
                    },
                    {
                        "equipped": false,
                        "definition": { "id": 103, "name": "InactiveCharm", "type": "Wondrous" }
                    }
                ],
                "modifiers": {
                    "race": [
                        { "type": "bonus", "subType": "strength-score", "value": 1 },
                        { "type": "proficiency", "subType": "perception" },
                        { "type": "bonus", "subType": "speed", "value": 5 }
                    ],
                    "class": [
                        { "type": "proficiency", "subType": "strength-saving-throws" },
                        { "type": "proficiency", "subType": "constitution-saving-throws" },
                        { "type": "expertise", "subType": "athletics" },
                        { "type": "half-proficiency", "subType": "ability-checks" }
                    ],
                    "item": [
                        { "type": "bonus", "subType": "armor-class", "value": 1, "componentId": 101 },
                        { "type": "bonus", "subType": "constitution-score", "value": 4, "componentId": 103 }
                    ],
                    "feat": [
                        { "type": "bonus", "subType": "initiative", "value": 3 },
                        { "type": "advantage", "subType": "dexterity-saving-throws" }
                    ]
                }
            }
        });

        let result = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        assert_eq!(result.detected_edition, "2014");
        assert_eq!(result.character.name, "Rowan");
        assert_eq!(result.character.edition.as_deref(), Some("2014"));

        let sheet: Map<String, Value> =
            serde_json::from_str(&result.character.sheet_json).unwrap();
        assert_eq!(sheet.get("level").and_then(Value::as_i64), Some(5));
        assert_eq!(
            sheet.get("class_name").and_then(Value::as_str),
            Some("Vanguard 3 / Scholar 2")
        );
        assert_eq!(sheet.get("hit_die_size").and_then(Value::as_i64), Some(10));
        assert_eq!(
            sheet.get("hit_dice_remaining").and_then(Value::as_i64),
            Some(4)
        );
        assert_eq!(sheet.get("hit_dice_max").and_then(Value::as_i64), Some(5));
        assert_eq!(sheet.get("str").and_then(Value::as_i64), Some(18));
        assert_eq!(sheet.get("dex").and_then(Value::as_i64), Some(14));
        // Unequipped item 103 CON bonus is ignored.
        assert_eq!(sheet.get("con").and_then(Value::as_i64), Some(14));
        // Override INT wins over base 10.
        assert_eq!(sheet.get("int").and_then(Value::as_i64), Some(19));
        // max_hp = 28 + 2*5 + 3 = 41; hp = 41 - 5 = 36
        assert_eq!(sheet.get("max_hp").and_then(Value::as_i64), Some(41));
        assert_eq!(sheet.get("hp").and_then(Value::as_i64), Some(36));
        assert_eq!(sheet.get("temp_hp").and_then(Value::as_i64), Some(4));
        // Medium armor 14 + min(dex_mod=2, 2) + 1 item bonus = 17, shield = true (+2 -> 19 effective)
        assert_eq!(sheet.get("ac").and_then(Value::as_i64), Some(17));
        assert_eq!(
            sheet.get("shield_equipped").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(sheet.get("speed").and_then(Value::as_i64), Some(35));
        assert_eq!(
            sheet.get("init_misc_bonus").and_then(Value::as_i64),
            Some(3)
        );
        assert_eq!(
            sheet.get("prof_save_str").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            sheet.get("prof_save_con").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            sheet.get("prof_perception").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            sheet.get("prof_athletics").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            sheet.get("exp_athletics").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            sheet.get("jack_of_all_trades").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(sheet.get("race").and_then(Value::as_str), Some("Highfolk"));
        assert_eq!(
            sheet.get("alignment").and_then(Value::as_str),
            Some("Neutral Good")
        );
        assert_eq!(sheet.get("inspiration").and_then(Value::as_bool), Some(true));

        let pack = result.character.compile_pack().unwrap();
        let derived = pack.evaluate_derived(&sheet).unwrap();
        assert_eq!(derived.get("effective_ac").copied(), Some(19));

        assert!(
            result
                .warnings
                .iter()
                .any(|w| w.contains("advantage: dexterity-saving-throws")),
            "expected warning for unmapped modifier in {:?}",
            result.warnings
        );
    }

    #[test]
    fn parse_unwrapped_2024_payload_and_switch_edition() {
        let payload = json!({
            "name": "Mira",
            "baseHitPoints": 12,
            "heroicInspiration": true,
            "preferences": { "use2024Rules": true },
            "species": { "fullName": "Sylvan" },
            "background": { "definition": { "name": "Artisan" } },
            "classes": [
                {
                    "level": 2,
                    "isStartingClass": true,
                    "definition": { "name": "Brawler", "hitDice": 12, "isLegacy": false }
                }
            ],
            "stats": [
                { "id": 1, "value": 16 },
                { "id": 2, "value": 12 },
                { "id": 3, "value": 14 },
                { "id": 4, "value": 10 },
                { "id": 5, "value": 11 },
                { "id": 6, "value": 9 }
            ],
            "feats": [
                { "isOriginFeat": true, "definition": { "name": "Alert" } },
                { "isOriginFeat": false, "definition": { "name": "Guardian" } }
            ],
            "modifiers": {
                "class": [
                    { "type": "weapon-mastery", "subType": "push", "friendlySubtypeName": "Push" }
                ]
            }
        });

        let mut result = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        assert_eq!(result.detected_edition, "2024");
        assert_eq!(result.character.edition.as_deref(), Some("2024"));
        let sheet: Map<String, Value> =
            serde_json::from_str(&result.character.sheet_json).unwrap();
        assert_eq!(sheet.get("species").and_then(Value::as_str), Some("Sylvan"));
        assert_eq!(
            sheet.get("origin_feat").and_then(Value::as_str),
            Some("Alert")
        );
        assert_eq!(
            sheet.get("heroic_inspiration").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            sheet
                .get("weapon_mastery_primary")
                .and_then(Value::as_str),
            Some("push")
        );

        // Toggle edition to 2014 and back to 2024 while keeping stats intact.
        set_imported_character_edition(&mut result.character, "2014").unwrap();
        assert_eq!(result.character.edition.as_deref(), Some("2014"));
        let sheet_2014: Map<String, Value> =
            serde_json::from_str(&result.character.sheet_json).unwrap();
        assert_eq!(
            sheet_2014.get("race").and_then(Value::as_str),
            Some("Sylvan")
        );
        assert_eq!(
            sheet_2014.get("inspiration").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(sheet_2014.get("str").and_then(Value::as_i64), Some(16));

        set_imported_character_edition(&mut result.character, "2024").unwrap();
        assert_eq!(result.character.edition.as_deref(), Some("2024"));
        let sheet_back: Map<String, Value> =
            serde_json::from_str(&result.character.sheet_json).unwrap();
        assert_eq!(sheet_back.get("str").and_then(Value::as_i64), Some(16));
    }

    #[test]
    fn parse_dndbeyond_json_rejects_malformed_or_missing_character_data() {
        assert!(matches!(
            parse_dndbeyond_json(b"{not-json"),
            Err(DndBeyondImportError::InvalidJson(_))
        ));
        assert!(matches!(
            parse_dndbeyond_json(br#"{"success":false,"message":"Private character"}"#),
            Err(DndBeyondImportError::MissingCharacterData(_))
        ));
        assert!(matches!(
            parse_dndbeyond_json(br#"{"success":false,"data":null,"message":"Private character"}"#),
            Err(DndBeyondImportError::MissingCharacterData(_))
        ));
        assert!(matches!(
            parse_dndbeyond_json(br#"{"hello":"world"}"#),
            Err(DndBeyondImportError::MissingCharacterData(_))
        ));
    }

    #[test]
    fn parse_dndbeyond_maps_chosen_skill_proficiencies_with_is_granted_false_and_choices() {
        let payload = json!({
            "success": true,
            "data": {
                "name": "Kael",
                "baseHitPoints": 10,
                "classes": [{ "level": 1, "isStartingClass": true, "definition": { "name": "Scout", "hitDice": 8 } }],
                "stats": [
                    { "id": 1, "value": 10 },
                    { "id": 2, "value": 16 },
                    { "id": 3, "value": 12 },
                    { "id": 4, "value": 12 },
                    { "id": 5, "value": 14 },
                    { "id": 6, "value": 10 }
                ],
                "inventory": [
                    { "equipped": false, "definition": { "id": 201, "name": "Ring of Insight", "canAttune": true }, "isAttuned": false }
                ],
                "modifiers": {
                    "class": [
                        { "type": "proficiency", "subType": "choose-a-class-skill", "isGranted": false },
                        { "type": "proficiency", "subType": "stealth", "friendlySubtypeName": "Stealth", "isGranted": false },
                        { "type": "expertise", "subType": "stealth", "friendlySubtypeName": "Stealth", "isGranted": false },
                        { "type": "proficiency", "subType": "animal_handling", "isGranted": false }
                    ],
                    "background": [
                        { "type": "proficiency", "subType": "", "friendlySubtypeName": "Sleight of Hand", "isGranted": false }
                    ],
                    "race": [
                        { "type": "proficiency", "subType": "perception", "isGranted": true }
                    ],
                    "feat": [
                        { "type": "proficiency", "subType": "investigation", "isGranted": false }
                    ],
                    "item": [
                        { "type": "proficiency", "subType": "insight", "isGranted": false, "componentId": 201 }
                    ]
                },
                "choices": {
                    "class": [
                        {
                            "label": "Skill Proficiencies",
                            "optionValue": 55,
                            "options": [
                                { "id": 54, "label": "Acrobatics" },
                                { "id": 55, "label": "Survival" }
                            ]
                        }
                    ]
                },
                "characterValues": [
                    { "typeId": 26, "subType": "arcana", "value": 4 }
                ]
            }
        });

        let result = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        let sheet: Map<String, Value> =
            serde_json::from_str(&result.character.sheet_json).unwrap();

        assert_eq!(sheet.get("prof_stealth").and_then(Value::as_bool), Some(true));
        assert_eq!(sheet.get("exp_stealth").and_then(Value::as_bool), Some(true));
        assert_eq!(
            sheet.get("prof_animal_handling").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            sheet.get("prof_sleight_of_hand").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            sheet.get("prof_perception").and_then(Value::as_bool),
            Some(true)
        );
        assert_eq!(
            sheet.get("prof_investigation").and_then(Value::as_bool),
            Some(true)
        );
        // Unattuned/inactive item modifier with isGranted: false stays excluded.
        assert_eq!(sheet.get("prof_insight").and_then(Value::as_bool), Some(false));
        // choices.* fallback sets Survival.
        assert_eq!(
            sheet.get("prof_survival").and_then(Value::as_bool),
            Some(true)
        );
        // characterValues typeId 26 override value 4 grants Arcana expertise + proficiency.
        assert_eq!(sheet.get("prof_arcana").and_then(Value::as_bool), Some(true));
        assert_eq!(sheet.get("exp_arcana").and_then(Value::as_bool), Some(true));
        // Placeholder choose-a-class-skill must not produce a warning or skill.
        assert!(
            !result
                .warnings
                .iter()
                .any(|w| w.contains("choose-a-class-skill")),
            "unexpected placeholder warning in {:?}",
            result.warnings
        );
    }

    #[test]
    fn parse_dndbeyond_extracts_structured_attacks_spells_features_defenses_inventory_and_currency()
    {
        use crate::combat::{extract_actor_actions, extract_defense_profile};
        use crate::inventory::{extract_currency, extract_inventory};

        let payload = json!({
            "success": true,
            "data": {
                "name": "Talia",
                "baseHitPoints": 22,
                "currencies": { "cp": 15, "sp": 8, "ep": 1, "gp": 42, "pp": 2 },
                "classes": [
                    {
                        "id": 9001,
                        "level": 5,
                        "isStartingClass": true,
                        "definition": { "name": "Spellblade", "hitDice": 8, "spellCastingAbilityId": 4, "isLegacy": true },
                        "classFeatures": [
                            { "definition": { "name": "Arcane Surge", "requiredLevel": 2, "snippet": "Channel <strong>amber</strong> power." } },
                            { "definition": { "name": "Capstone Ward", "requiredLevel": 10, "snippet": "Requires level 10." } }
                        ]
                    }
                ],
                "race": {
                    "fullName": "Ashenborn",
                    "racialTraits": [
                        { "definition": { "name": "Ember Blood", "description": "<p>Resistant to heat.</p>", "hideInSheet": false } },
                        { "definition": { "name": "Hidden Trait", "description": "<p>Hidden</p>", "hideInSheet": true } }
                    ]
                },
                "stats": [
                    { "id": 1, "value": 12 },
                    { "id": 2, "value": 16 },
                    { "id": 3, "value": 14 },
                    { "id": 4, "value": 18 },
                    { "id": 5, "value": 10 },
                    { "id": 6, "value": 10 }
                ],
                "feats": [
                    { "definition": { "name": "Battle Caster", "snippet": "Focus under pressure." } },
                    { "definition": { "name": "Guard Stance", "description": "<p>Gain parry stance.</p>" } }
                ],
                "inventory": [
                    {
                        "id": 301,
                        "quantity": 1,
                        "equipped": true,
                        "isAttuned": false,
                        "definition": {
                            "id": 501,
                            "name": "Synthetic Blade",
                            "filterType": "Weapon",
                            "categoryId": 2,
                            "weight": 3.0,
                            "cost": 50,
                            "rarity": "Uncommon",
                            "attackType": 1,
                            "range": 5,
                            "damageType": "Slashing",
                            "damage": { "diceString": "1d8" },
                            "properties": [{ "name": "Finesse" }],
                            "snippet": "<p>Gleaming <em>runed</em> edge.</p>"
                        }
                    },
                    {
                        "id": 302,
                        "quantity": 1,
                        "equipped": false,
                        "isAttuned": false,
                        "definition": {
                            "id": 502,
                            "name": "Aegis Amulet",
                            "filterType": "Wondrous Item",
                            "weight": 0.5,
                            "canAttune": true,
                            "rarity": "Rare",
                            "snippet": "Shields the wearer."
                        }
                    }
                ],
                "modifiers": {
                    "race": [
                        { "type": "resistance", "subType": "cold" }
                    ],
                    "class": [
                        { "type": "proficiency", "subType": "martial-weapons" }
                    ],
                    "item": [
                        { "type": "bonus", "subType": "magic", "value": 1, "componentId": 501 },
                        { "type": "resistance", "subType": "fire", "isGranted": false, "componentId": 502 }
                    ]
                },
                "classSpells": [
                    {
                        "characterClassId": 9001,
                        "spells": [
                            {
                                "definition": {
                                    "name": "Arcane Bolt",
                                    "level": 1,
                                    "activation": { "activationType": 1, "activationTime": 1 },
                                    "range": { "origin": "Ranged", "rangeValue": 120 },
                                    "requiresAttackRoll": true,
                                    "attackType": 2,
                                    "requiresSavingThrow": true,
                                    "saveDcAbilityId": 2,
                                    "modifiers": [
                                        { "type": "damage", "subType": "force", "die": { "diceCount": 2, "diceValue": 8 } }
                                    ],
                                    "description": "<p>Hurl condensed force.</p>"
                                }
                            },
                            {
                                "definition": {
                                    "name": "Cinder Burst",
                                    "level": 3,
                                    "activation": { "activationType": 1, "activationTime": 1 },
                                    "range": { "origin": "Ranged", "rangeValue": 150, "aoeValue": 20, "aoeType": "Sphere" },
                                    "requiresSavingThrow": true,
                                    "saveDcAbilityId": 2,
                                    "modifiers": [
                                        { "type": "damage", "subType": "fire", "die": { "diceCount": 6, "diceValue": 6 } }
                                    ],
                                    "description": "<p>Targets take <strong>half damage</strong> on a success.</p>"
                                }
                            },
                            {
                                "definition": {
                                    "name": "Mending Pulse",
                                    "level": 1,
                                    "activation": { "activationType": 3, "activationTime": 1 },
                                    "range": { "origin": "Ranged", "rangeValue": 60 },
                                    "modifiers": [
                                        { "type": "bonus", "subType": "hit-points", "die": { "diceCount": 1, "diceValue": 4, "fixedValue": 4 } }
                                    ],
                                    "description": "<p>Restores vitality.</p>"
                                }
                            }
                        ]
                    }
                ],
                "actions": {
                    "feat": [
                        {
                            "name": "Guard Stance",
                            "activationType": 4,
                            "limitedUse": { "maxUses": 3, "numberUsed": 1, "resetType": 1 },
                            "description": ""
                        }
                    ]
                }
            }
        });

        let mut res = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        let sheet_str = &res.character.sheet_json;

        // Currency
        let wallet = extract_currency(sheet_str);
        assert_eq!(wallet.cp, 15);
        assert_eq!(wallet.sp, 8);
        assert_eq!(wallet.ep, 1);
        assert_eq!(wallet.gp, 42);
        assert_eq!(wallet.pp, 2);

        // Inventory & item-bound defense gating (Aegis Amulet fire resistance is stored on item but inactive until equipped+attuned)
        let inv = extract_inventory(sheet_str);
        assert_eq!(inv.len(), 2);
        let blade = inv.iter().find(|i| i.name == "Synthetic Blade").unwrap();
        assert!(blade.equipped);
        assert_eq!(blade.description, "Gleaming runed edge.");
        let amulet = inv.iter().find(|i| i.name == "Aegis Amulet").unwrap();
        assert!(amulet.requires_attunement);
        assert!(!amulet.attuned);
        assert_eq!(amulet.damage_resistances, vec!["fire"]);

        let defs_unequipped = extract_defense_profile(sheet_str);
        assert_eq!(defs_unequipped.resistances, vec!["cold"]);

        // Structured actions extracted
        let sheet_map: Map<String, Value> = serde_json::from_str(sheet_str).unwrap();
        let actions = extract_actor_actions(&sheet_map, &Map::new());
        let atk = actions.iter().find(|a| a.name == "Synthetic Blade").unwrap();
        // Level 5 prof (+3) + DEX (16 -> +3) + magic (+1) = +7; damage 1d8+4
        assert_eq!(atk.attack_bonus, Some(7));
        assert_eq!(atk.attack_type.as_deref(), Some("melee_weapon"));
        assert_eq!(atk.damage_parts.len(), 1);
        assert_eq!(atk.damage_parts[0].formula, "1d8+4");
        assert_eq!(atk.damage_parts[0].damage_type, "slashing");

        // Spell attack overrides redundant save per normalize_resolution; INT 18 (+4) + prof (+3) = +7
        let bolt = actions.iter().find(|a| a.name == "Arcane Bolt").unwrap();
        assert_eq!(bolt.attack_bonus, Some(7));
        assert_eq!(bolt.attack_type.as_deref(), Some("ranged_spell"));
        assert_eq!(bolt.save_ability, None);
        assert_eq!(bolt.damage_parts[0].formula, "2d8");
        assert_eq!(bolt.damage_parts[0].damage_type, "force");

        // Save spell: DC 8 + 3 + 4 = 15, DEX save, half on success, HTML stripped
        let burst = actions.iter().find(|a| a.name == "Cinder Burst").unwrap();
        assert_eq!(burst.attack_bonus, None);
        assert_eq!(burst.save_ability.as_deref(), Some("dex"));
        assert_eq!(burst.save_dc, Some(15));
        assert!(burst.save_half_on_success);
        assert_eq!(burst.range, "150 ft (20 ft Sphere)");

        // Healing spell
        let mend = actions.iter().find(|a| a.name == "Mending Pulse").unwrap();
        assert_eq!(mend.activation, "Bonus Action");
        assert_eq!(mend.healing_formula.as_deref(), Some("1d4+4"));

        // Features, racial traits & feats: level 10 feature filtered out, hidden trait filtered out, Guard Stance enriched instead of duplicated
        assert!(actions.iter().any(|a| a.name == "Arcane Surge"));
        assert!(!actions.iter().any(|a| a.name == "Capstone Ward"));
        assert!(actions.iter().any(|a| a.name == "Ember Blood" && a.description == "Resistant to heat."));
        assert!(!actions.iter().any(|a| a.name == "Hidden Trait"));
        let stances: Vec<_> = actions.iter().filter(|a| a.name == "Guard Stance").collect();
        assert_eq!(stances.len(), 1);
        assert_eq!(stances[0].uses_max, Some(3));
        assert_eq!(stances[0].uses_remaining, Some(2));
        assert_eq!(stances[0].recharge.as_deref(), Some("Short Rest"));
        assert_eq!(stances[0].description, "Gain parry stance.");
        assert!(stances[0].is_active_ability());
        assert!(!actions
            .iter()
            .find(|a| a.name == "Arcane Surge")
            .unwrap()
            .is_active_ability());
        assert!(!actions
            .iter()
            .find(|a| a.name == "Ember Blood")
            .unwrap()
            .is_active_ability());
        assert!(!actions
            .iter()
            .find(|a| a.name == "Battle Caster")
            .unwrap()
            .is_active_ability());

        // Edition toggle must retain all structured arrays, defenses, inventory, and currency.
        set_imported_character_edition(&mut res.character, "2024").unwrap();
        assert_eq!(res.character.edition.as_deref(), Some("2024"));
        let toggled_map: Map<String, Value> =
            serde_json::from_str(&res.character.sheet_json).unwrap();
        assert_eq!(extract_currency(&res.character.sheet_json).gp, 42);
        assert_eq!(extract_inventory(&res.character.sheet_json).len(), 2);
        assert!(!extract_actor_actions(&toggled_map, &Map::new()).is_empty());
        assert_eq!(
            extract_defense_profile(&res.character.sheet_json).resistances,
            vec!["cold"]
        );
    }

    #[test]
    fn normalize_target_supports_short_links_sheet_pdfs_and_rejects_malformed() {
        assert_eq!(
            dndbeyond_v5_json_url(12345678),
            "https://character-service.dndbeyond.com/character/v5/character/12345678?includeCustomItems=true"
        );
        for input in [
            "https://ddb.ac/characters/12345678",
            "https://www.ddb.ac/characters/12345678?foo=bar",
            "https://www.dndbeyond.com/sheet-pdfs/kestrel_12345678.pdf",
            "https://dndbeyond.com/sheet-pdfs/kestrel_scout_12345678.PDF",
        ] {
            let norm = normalize_dndbeyond_target(input).expect("valid target");
            assert_eq!(norm.character_id, 12345678, "input={input}");
            assert_eq!(norm.url, dndbeyond_v5_json_url(12345678));
        }

        for bad in [
            "https://www.dndbeyond.com/sheet-pdfs/12345678.pdf",
            "https://www.dndbeyond.com/sheet-pdfs/kestrel_abc.pdf",
            "https://www.dndbeyond.com/sheet-pdfs/kestrel_0.pdf",
            "https://www.dndbeyond.com/sheet-pdfs/_12345678.pdf",
            "https://www.dndbeyond.com/sheet-pdfs/kestrel_12345678.txt",
            "https://ddb.ac/profile/12345678",
            "https://user:pass@ddb.ac/characters/12345678",
            "https://ddb.ac:8443/characters/12345678",
            "https://evil.example/characters/12345678",
        ] {
            assert!(
                normalize_dndbeyond_target(bad).is_err(),
                "expected error for {bad}"
            );
        }
    }

    #[test]
    fn validate_avatar_url_enforces_https_and_host_allowlist() {
        for ok in [
            "https://dndbeyond.com/avatars/1/2/3.png",
            "https://www.dndbeyond.com/avatars/thumbnails/1/2/3.jpeg",
            "https://media.dndbeyond.com/compendium/portrait.webp",
            "https://MEDIA-WATERDEEP.CURSECDN.COM/avatars/thumbnails/1/2.png?w=200",
        ] {
            let validated = validate_dndbeyond_avatar_url(ok).expect("allowlisted avatar");
            assert!(validated.starts_with("https://"));
        }

        for bad in [
            "",
            "http://www.dndbeyond.com/avatars/1.png",
            "https://evil.example/avatars/1.png",
            "https://evil-dndbeyond.com/avatars/1.png",
            "https://user@www.dndbeyond.com/avatars/1.png",
            "https://www.dndbeyond.com:443/avatars/1.png",
            "https://www.dndbeyond.com/",
            "https://www.dndbeyond.com/avatars/with space.png",
        ] {
            assert!(
                validate_dndbeyond_avatar_url(bad).is_err(),
                "expected rejection for {bad}"
            );
        }
    }

    #[test]
    fn parse_extracts_dndbeyond_source_and_edition_switch_preserves_metadata() {
        let payload = json!({
            "success": true,
            "data": {
                "id": 44556677,
                "name": "Kestrel",
                "baseHitPoints": 12,
                "campaign": { "id": 998877 },
                "decorations": { "avatarUrl": "https://www.dndbeyond.com/avatars/kestrel.png" },
                "avatarUrl": "https://media.dndbeyond.com/avatars/fallback.png",
                "classes": [{ "level": 2, "isStartingClass": true, "definition": { "name": "Scout", "hitDice": 8 } }],
                "stats": []
            }
        });
        let mut res = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        let src = res
            .character
            .dndbeyond_source
            .clone()
            .expect("source metadata extracted");
        assert_eq!(src.character_id, 44556677);
        assert_eq!(src.campaign_id, Some(998877));
        assert_eq!(
            src.avatar_url.as_deref(),
            Some("https://www.dndbeyond.com/avatars/kestrel.png")
        );
        assert_eq!(res.avatar_url, src.avatar_url);
        assert!(!src.sync_outbound);
        assert!(!src.sync_inbound);
        res.character.portrait_asset_hash = Some(String::from("abcdef0123456789"));

        set_imported_character_edition(&mut res.character, "2024").unwrap();
        assert_eq!(res.character.dndbeyond_source, Some(src));
        assert_eq!(
            res.character.portrait_asset_hash.as_deref(),
            Some("abcdef0123456789")
        );

        let fallback_payload = json!({
            "success": true,
            "data": {
                "name": "Rowan",
                "avatarUrl": "https://media.dndbeyond.com/avatars/rowan.png",
                "stats": []
            }
        });
        let fallback_res = parse_dndbeyond_json(fallback_payload.to_string().as_bytes()).unwrap();
        assert!(fallback_res.character.dndbeyond_source.is_none());
        assert_eq!(
            fallback_res.avatar_url.as_deref(),
            Some("https://media.dndbeyond.com/avatars/rowan.png")
        );
    }

    #[test]
    fn stable_ddb_ids_and_merge_update_preserve_play_state_custom_entries_and_edition() {
        use crate::character_vault::CampaignActorLink;

        let base_json = json!({
            "success": true,
            "data": {
                "id": 55667788,
                "name": "Kestrel",
                "baseHitPoints": 20,
                "race": { "fullName": "Highfolk" },
                "classes": [{ "level": 3, "isStartingClass": true, "definition": { "name": "Vanguard", "hitDice": 10 } }],
                "stats": [
                    { "id": 1, "value": 16 },
                    { "id": 2, "value": 12 },
                    { "id": 3, "value": 14 },
                    { "id": 4, "value": 10 },
                    { "id": 5, "value": 12 },
                    { "id": 6, "value": 10 }
                ],
                "inventory": [
                    { "id": 101, "quantity": 1, "equipped": true, "definition": { "id": 9001, "name": "Steel Blade", "filterType": "Weapon", "damage": { "diceString": "1d8" }, "damageType": "Slashing" } }
                ],
                "customActions": [
                    { "id": 301, "name": "Quick Strike", "displayAsAttack": true, "statId": 1, "dice": { "diceString": "1d6" }, "damageTypeId": 1 }
                ],
                "classSpells": [{
                    "characterClassId": 1,
                    "spells": [
                        { "id": 401, "definition": { "id": 8401, "name": "Ember Ray", "level": 0, "requiresAttackRoll": true } }
                    ]
                }],
                "actions": {
                    "class": [
                        { "id": 501, "entityTypeId": 222, "name": "Arcane Surge", "limitedUse": { "maxUses": 3, "numberUsed": 1, "resetType": 1 } },
                        { "id": 502, "entityTypeId": 222, "name": "Sunlit Step", "limitedUse": { "maxUses": 2, "numberUsed": 0, "resetType": 2 } }
                    ]
                }
            }
        });
        let mut existing = parse_dndbeyond_json(base_json.to_string().as_bytes())
            .unwrap()
            .character;
        existing.id = String::from("local_kestrel");
        existing.profile_id = String::from("prof_1");
        existing.created_at = 100;
        existing.local_rev = 5;
        existing.links.push(CampaignActorLink {
            lobby_id: String::from("lobby_9"),
            campaign_name: String::from("Ashlands"),
            actor_id: 42,
            last_synced_rev: 4,
            last_synced_name: String::from("Kestrel"),
            last_synced_sheet_json: String::from("{}"),
            linked_at: 101,
            last_synced_at: 105,
        });
        if let Some(src) = existing.dndbeyond_source.as_mut() {
            src.sync_outbound = true;
            src.sync_inbound = true;
        }

        // Verify stable entity IDs were generated.
        let mut sheet: Map<String, Value> = serde_json::from_str(&existing.sheet_json).unwrap();
        let initial_features: Vec<SheetAction> =
            serde_json::from_value(sheet.get("sheet_features").unwrap().clone()).unwrap();
        let surge = initial_features
            .iter()
            .find(|a| a.name == "Arcane Surge")
            .unwrap();
        assert_eq!(surge.id, "ddb_act_class_501_222");
        let initial_attacks: Vec<SheetAction> =
            serde_json::from_value(sheet.get("sheet_attacks").unwrap().clone()).unwrap();
        assert!(initial_attacks.iter().any(|a| a.id == "ddb_custom_301"));
        let initial_spells: Vec<SheetAction> =
            serde_json::from_value(sheet.get("sheet_spells").unwrap().clone()).unwrap();
        assert_eq!(initial_spells[0].id, "ddb_spell_401");

        // Simulate local play state, custom action/item, local notes, and unknown key.
        sheet.insert(String::from("hp"), Value::from(11));
        sheet.insert(String::from("temp_hp"), Value::from(6));
        sheet.insert(String::from("death_save_successes"), Value::from(2));
        sheet.insert(String::from("death_save_failures"), Value::from(1));
        sheet.insert(String::from("hit_dice_remaining"), Value::from(2));
        sheet.insert(String::from("exhaustion"), Value::from(1));
        sheet.insert(String::from("inspiration"), Value::from(true));
        sheet.insert(String::from("feats_notes"), Value::from("Keep my journal note."));
        sheet.insert(String::from("custom_note_key"), Value::from("local-only"));
        sheet.insert(
            String::from("currency"),
            json!({ "cp": 5, "sp": 10, "ep": 0, "gp": 99, "pp": 2 }),
        );
        let mut custom_attacks = initial_attacks;
        custom_attacks.push(SheetAction {
            id: String::from("custom:iron-blade:123"),
            name: String::from("Iron Blade"),
            category: String::from("attack"),
            activation: String::from("Action"),
            range: String::from("5 ft"),
            attack_bonus: Some(6),
            attack_type: Some(String::from("melee_weapon")),
            save_ability: None,
            save_dc: None,
            save_half_on_success: false,
            damage_parts: vec![DamagePartSpec {
                formula: String::from("1d6+3"),
                damage_type: String::from("slashing"),
            }],
            healing_formula: None,
            uses_max: None,
            uses_remaining: None,
            recharge: None,
            description: String::from("Homebrew blade."),
            source_array_key: Some(String::from("sheet_attacks")),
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
        });
        sheet.insert(
            String::from("sheet_attacks"),
            serde_json::to_value(custom_attacks).unwrap(),
        );
        let mut inv: Vec<InventoryItem> =
            serde_json::from_value(sheet.get("sheet_inventory").unwrap().clone()).unwrap();
        inv.push(InventoryItem {
            id: String::from("local_compass"),
            name: String::from("Brass Compass"),
            quantity: 1,
            weight: 0.5,
            cost: String::from("5 gp"),
            category: String::from("Gear"),
            rarity: String::new(),
            equipped: false,
            attuned: false,
            requires_attunement: false,
            damage_resistances: Vec::new(),
            damage_immunities: Vec::new(),
            bonuses: ItemStatBonuses::default(),
            description: String::from("Local keepsake."),
            compendium_ref: None,
        });
        sheet.insert(
            String::from("sheet_inventory"),
            serde_json::to_value(inv).unwrap(),
        );
        // Spend Arcane Surge down to 1 remaining use locally.
        let mut local_features = initial_features;
        for f in &mut local_features {
            if f.name == "Arcane Surge" {
                f.uses_remaining = Some(1);
            }
            // Simulate legacy pre-Phase-1 index-based ID on Sunlit Step.
            if f.name == "Sunlit Step" {
                f.id = String::from("ddb_act_class_0");
                f.uses_remaining = Some(1);
            }
        }
        sheet.insert(
            String::from("sheet_features"),
            serde_json::to_value(local_features).unwrap(),
        );
        existing.sheet_json = serde_json::to_string(&Value::Object(sheet)).unwrap();

        // Incoming level-up payload marked 2024 with reordered actions and extra gear/spell.
        let incoming_json = json!({
            "success": true,
            "data": {
                "id": 55667788,
                "name": "Kestrel",
                "preferences": { "use2024Rules": true },
                "baseHitPoints": 34,
                "species": { "fullName": "Highfolk" },
                "decorations": { "avatarUrl": "https://www.dndbeyond.com/avatars/kestrel-v2.png" },
                "classes": [{ "level": 4, "isStartingClass": true, "definition": { "name": "Vanguard", "hitDice": 10, "isLegacy": false } }],
                "stats": [
                    { "id": 1, "value": 18 },
                    { "id": 2, "value": 12 },
                    { "id": 3, "value": 14 },
                    { "id": 4, "value": 10 },
                    { "id": 5, "value": 12 },
                    { "id": 6, "value": 10 }
                ],
                "inventory": [
                    { "id": 101, "quantity": 1, "equipped": true, "definition": { "id": 9001, "name": "Steel Blade", "filterType": "Weapon", "damage": { "diceString": "1d8" }, "damageType": "Slashing" } },
                    { "id": 102, "quantity": 1, "equipped": false, "definition": { "id": 9002, "name": "Signal Lantern", "filterType": "Adventuring Gear" } }
                ],
                "classSpells": [{
                    "characterClassId": 1,
                    "spells": [
                        { "id": 401, "definition": { "id": 8401, "name": "Ember Ray", "level": 0, "requiresAttackRoll": true } },
                        { "id": 402, "definition": { "id": 8402, "name": "Frost Ward", "level": 1 } }
                    ]
                }],
                "actions": {
                    "class": [
                        { "id": 502, "entityTypeId": 222, "name": "Sunlit Step", "limitedUse": { "maxUses": 3, "numberUsed": 0, "resetType": 2 } },
                        { "id": 501, "entityTypeId": 222, "name": "Arcane Surge", "limitedUse": { "maxUses": 4, "numberUsed": 0, "resetType": 1 } }
                    ]
                }
            }
        });
        let incoming = parse_dndbeyond_json(incoming_json.to_string().as_bytes())
            .unwrap()
            .character;
        assert_eq!(incoming.edition.as_deref(), Some("2024"));

        let merged = merge_dndbeyond_update(&existing, &incoming, 999).unwrap();
        let mchar = merged.character;
        let mdiff = merged.diff;

        assert_eq!(mchar.id, "local_kestrel");
        assert_eq!(mchar.profile_id, "prof_1");
        assert_eq!(mchar.created_at, 100);
        assert_eq!(mchar.edition.as_deref(), Some("2014"));
        assert_eq!(mchar.links.len(), 1);
        assert_eq!(mchar.links[0].actor_id, 42);
        let msrc = mchar.dndbeyond_source.as_ref().unwrap();
        assert!(msrc.sync_outbound);
        assert!(msrc.sync_inbound);
        assert_eq!(msrc.last_synced_at, Some(999));
        assert!(mdiff.avatar_changed);
        assert_eq!(mdiff.preserved_custom_actions, 1);
        assert_eq!(mdiff.preserved_custom_items, 1);
        assert!(mdiff.added_actions.contains(&String::from("Frost Ward")));
        assert!(mdiff.removed_actions.contains(&String::from("Quick Strike")));
        assert!(mdiff.added_items.contains(&String::from("Signal Lantern")));
        assert!(mdiff
            .stat_changes
            .iter()
            .any(|c| c.label == "Level" && c.before == "3" && c.after == "4"));

        let msheet: Map<String, Value> = serde_json::from_str(&mchar.sheet_json).unwrap();
        assert_eq!(msheet.get("level").and_then(Value::as_i64), Some(4));
        assert_eq!(msheet.get("str").and_then(Value::as_i64), Some(18));
        assert_eq!(msheet.get("hp").and_then(Value::as_i64), Some(11));
        assert_eq!(msheet.get("temp_hp").and_then(Value::as_i64), Some(6));
        assert_eq!(
            msheet.get("death_save_successes").and_then(Value::as_i64),
            Some(2)
        );
        assert_eq!(
            msheet.get("death_save_failures").and_then(Value::as_i64),
            Some(1)
        );
        assert_eq!(
            msheet.get("hit_dice_remaining").and_then(Value::as_i64),
            Some(2)
        );
        assert_eq!(msheet.get("exhaustion").and_then(Value::as_i64), Some(1));
        assert_eq!(msheet.get("inspiration").and_then(Value::as_bool), Some(true));
        assert_eq!(
            msheet.get("feats_notes").and_then(Value::as_str),
            Some("Keep my journal note.")
        );
        assert_eq!(
            msheet.get("custom_note_key").and_then(Value::as_str),
            Some("local-only")
        );
        assert_eq!(
            msheet
                .get("currency")
                .and_then(|c| c.get("gp"))
                .and_then(Value::as_i64),
            Some(99)
        );

        let merged_attacks: Vec<SheetAction> =
            serde_json::from_value(msheet.get("sheet_attacks").unwrap().clone()).unwrap();
        assert!(merged_attacks
            .iter()
            .any(|a| a.id == "custom:iron-blade:123" && a.name == "Iron Blade"));
        assert!(!merged_attacks.iter().any(|a| a.id == "ddb_custom_301"));

        let merged_inv: Vec<InventoryItem> =
            serde_json::from_value(msheet.get("sheet_inventory").unwrap().clone()).unwrap();
        assert!(merged_inv.iter().any(|i| i.id == "local_compass"));
        assert!(merged_inv.iter().any(|i| i.name == "Signal Lantern"));

        let merged_features: Vec<SheetAction> =
            serde_json::from_value(msheet.get("sheet_features").unwrap().clone()).unwrap();
        let m_surge = merged_features
            .iter()
            .find(|a| a.name == "Arcane Surge")
            .unwrap();
        assert_eq!(m_surge.id, "ddb_act_class_501_222");
        assert_eq!(m_surge.uses_max, Some(4));
        assert_eq!(m_surge.uses_remaining, Some(1));
        let m_step = merged_features
            .iter()
            .find(|a| a.name == "Sunlit Step")
            .unwrap();
        assert_eq!(m_step.id, "ddb_act_class_502_222");
        assert_eq!(m_step.uses_max, Some(3));
        assert_eq!(m_step.uses_remaining, Some(1));

        // Verify HP clamps down when incoming max HP is lower than current local HP.
        let mut high_hp_existing = mchar.clone();
        let mut high_sheet: Map<String, Value> =
            serde_json::from_str(&high_hp_existing.sheet_json).unwrap();
        high_sheet.insert(String::from("hp"), Value::from(40));
        high_sheet.insert(String::from("hit_dice_remaining"), Value::from(4));
        high_hp_existing.sheet_json = serde_json::to_string(&Value::Object(high_sheet)).unwrap();
        let lower_incoming = parse_dndbeyond_json(base_json.to_string().as_bytes())
            .unwrap()
            .character;
        let clamped_res = merge_dndbeyond_update(&high_hp_existing, &lower_incoming, 1000).unwrap();
        let clamped_sheet: Map<String, Value> =
            serde_json::from_str(&clamped_res.character.sheet_json).unwrap();
        let new_max = clamped_sheet.get("max_hp").and_then(Value::as_i64).unwrap();
        assert_eq!(
            clamped_sheet.get("hp").and_then(Value::as_i64),
            Some(new_max)
        );
        assert_eq!(
            clamped_sheet.get("hit_dice_remaining").and_then(Value::as_i64),
            Some(3)
        );
    }

    #[test]
    fn non_legacy_2014_supplement_stays_2014_and_extracts_spellcasting_and_slots() {
        let payload = json!({
            "success": true,
            "data": {
                "id": 66778899,
                "name": "Rowan",
                "baseHitPoints": 22,
                "classes": [
                    {
                        "id": 1,
                        "level": 3,
                        "isStartingClass": true,
                        "definition": {
                            "name": "Scholar",
                            "hitDice": 6,
                            "isLegacy": false,
                            "sourceId": 27,
                            "canCastSpells": true,
                            "spellCastingAbilityId": 4,
                            "spellRules": {
                                "multiClassSpellSlotDivisor": 1,
                                "multiClassSpellSlotRounding": 1,
                                "levelSpellSlots": [
                                    [0,0,0,0,0,0,0,0,0],
                                    [2,0,0,0,0,0,0,0,0],
                                    [3,0,0,0,0,0,0,0,0],
                                    [4,2,0,0,0,0,0,0,0]
                                ]
                            }
                        }
                    },
                    {
                        "id": 2,
                        "level": 2,
                        "isStartingClass": false,
                        "definition": {
                            "name": "Pactkeeper",
                            "hitDice": 8,
                            "isLegacy": false,
                            "sourceId": 27,
                            "spellCastingAbilityId": 6,
                            "spellRules": {
                                "isPactMagic": true,
                                "levelSpellSlots": [
                                    [0,0,0,0,0],
                                    [1,0,0,0,0],
                                    [2,0,0,0,0]
                                ]
                            }
                        }
                    }
                ],
                "spellSlots": [
                    { "level": 1, "used": 2, "available": 0 },
                    { "level": 2, "used": 1, "available": 0 }
                ],
                "pactMagic": [
                    { "level": 1, "used": 1, "available": 2 }
                ],
                "modifiers": {
                    "item": [
                        { "type": "bonus", "subType": "spell-attacks", "value": 1, "isGranted": true }
                    ]
                },
                "stats": []
            }
        });
        let mut res = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        assert_eq!(res.detected_edition, "2014");
        assert_eq!(res.character.edition.as_deref(), Some("2014"));

        let s: Map<String, Value> = serde_json::from_str(&res.character.sheet_json).unwrap();
        assert_eq!(
            s.get("spellcasting_ability").and_then(Value::as_str),
            Some("int")
        );
        assert_eq!(s.get("spell_misc_bonus").and_then(Value::as_i64), Some(1));
        assert_eq!(s.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(s.get("spell_slot_1_used").and_then(Value::as_i64), Some(2));
        assert_eq!(s.get("spell_slot_2_max").and_then(Value::as_i64), Some(2));
        assert_eq!(s.get("spell_slot_2_used").and_then(Value::as_i64), Some(1));
        assert_eq!(s.get("pact_slot_level").and_then(Value::as_i64), Some(1));
        assert_eq!(s.get("pact_slot_max").and_then(Value::as_i64), Some(2));
        assert_eq!(s.get("pact_slot_used").and_then(Value::as_i64), Some(1));

        // Multiclass standard casters + 2024 sourceId detection.
        let mc_payload = json!({
            "success": true,
            "data": {
                "name": "Tala",
                "classes": [
                    { "level": 3, "definition": { "name": "Scholar", "sourceId": 145, "canCastSpells": true, "spellRules": { "multiClassSpellSlotDivisor": 1, "multiClassSpellSlotRounding": 1 } } },
                    { "level": 2, "definition": { "name": "Warden", "canCastSpells": true, "spellRules": { "multiClassSpellSlotDivisor": 2, "multiClassSpellSlotRounding": 1 } } }
                ],
                "spellSlots": [{ "level": 1, "used": 4, "available": 0 }],
                "stats": []
            }
        });
        let mc = parse_dndbeyond_json(mc_payload.to_string().as_bytes()).unwrap();
        assert_eq!(mc.detected_edition, "2024");
        let ms: Map<String, Value> = serde_json::from_str(&mc.character.sheet_json).unwrap();
        // Effective caster level 3 + floor(2/2) = 4 => [4, 3, 0...]
        assert_eq!(ms.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(ms.get("spell_slot_2_max").and_then(Value::as_i64), Some(3));

        // Merge clamps preserved used slots to new lower maxes.
        let mut higher = mc.character.clone();
        let mut hs: Map<String, Value> = serde_json::from_str(&higher.sheet_json).unwrap();
        hs.insert(String::from("spell_slot_1_used"), Value::from(4));
        hs.insert(String::from("pact_slot_used"), Value::from(2));
        higher.sheet_json = serde_json::to_string(&Value::Object(hs)).unwrap();

        let lower_payload = json!({
            "success": true,
            "data": {
                "name": "Tala",
                "classes": [{ "level": 1, "definition": { "name": "Scholar", "canCastSpells": true, "spellRules": { "levelSpellSlots": [[0],[2,0,0,0,0,0,0,0,0]] } } }],
                "stats": []
            }
        });
        let lower = parse_dndbeyond_json(lower_payload.to_string().as_bytes()).unwrap().character;
        let merged = merge_dndbeyond_update(&higher, &lower, 500).unwrap();
        let mgs: Map<String, Value> = serde_json::from_str(&merged.character.sheet_json).unwrap();
        assert_eq!(mgs.get("spell_slot_1_max").and_then(Value::as_i64), Some(2));
        assert_eq!(mgs.get("spell_slot_1_used").and_then(Value::as_i64), Some(2));
        assert_eq!(mgs.get("pact_slot_max").and_then(Value::as_i64), Some(0));
        assert_eq!(mgs.get("pact_slot_used").and_then(Value::as_i64), Some(0));

        // Edition switch round-trips slot and pact keys cleanly.
        set_imported_character_edition(&mut res.character, "2024").unwrap();
        let ts: Map<String, Value> = serde_json::from_str(&res.character.sheet_json).unwrap();
        assert_eq!(ts.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(ts.get("spell_slot_1_used").and_then(Value::as_i64), Some(2));
        assert_eq!(ts.get("pact_slot_max").and_then(Value::as_i64), Some(2));
        assert_eq!(ts.get("pact_slot_used").and_then(Value::as_i64), Some(1));
    }

    #[test]
    fn extracts_external_refs_spell_metadata_item_charges_and_none_reset_type() {
        let payload = json!({
            "success": true,
            "data": {
                "name": "Kestrel",
                "classes": [{ "id": 1, "level": 3, "definition": { "name": "Scholar", "spellCastingAbilityId": 4 } }],
                "inventory": [
                    {
                        "id": 2001,
                        "entityTypeId": 143,
                        "quantity": 1,
                        "equipped": true,
                        "limitedUse": { "maxUses": 7, "numberUsed": 2, "resetType": 3 },
                        "definition": { "id": 9200, "name": "Signal Staff", "filterType": "Wondrous Item", "description": "Emits flares." }
                    },
                    {
                        "id": 2002,
                        "entityTypeId": 143,
                        "quantity": 1,
                        "equipped": true,
                        "limitedUse": { "maxUses": 2, "numberUsed": 1, "resetType": 4 },
                        "definition": { "id": 9201, "name": "Charge Blade", "filterType": "Weapon", "damage": { "diceString": "1d8" }, "damageType": "Slashing" }
                    }
                ],
                "classSpells": [{
                    "characterClassId": 1,
                    "spells": [
                        {
                            "id": 3001,
                            "entityTypeId": 435,
                            "prepared": true,
                            "limitedUse": { "maxUses": 2, "numberUsed": 1, "resetType": 2 },
                            "definition": { "id": 8300, "name": "Ward Beacon", "level": 1, "ritual": true, "concentration": true }
                        }
                    ]
                }],
                "actions": {
                    "class": [
                        {
                            "id": 4001,
                            "entityTypeId": 222,
                            "name": "Manual Dial",
                            "limitedUse": { "maxUses": 4, "numberUsed": 2, "resetType": 4 }
                        }
                    ]
                },
                "stats": []
            }
        });
        let res = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        let sheet: Map<String, Value> = serde_json::from_str(&res.character.sheet_json).unwrap();
        let spells: Vec<SheetAction> =
            serde_json::from_value(sheet.get("sheet_spells").unwrap().clone()).unwrap();
        let beacon = spells.iter().find(|s| s.name == "Ward Beacon").unwrap();
        assert_eq!(beacon.spell_level, Some(1));
        assert_eq!(beacon.prepared, Some(true));
        assert!(beacon.ritual);
        assert!(beacon.concentration);
        assert_eq!(beacon.uses_max, Some(2));
        assert_eq!(beacon.uses_remaining, Some(1));
        assert_eq!(beacon.recharge.as_deref(), Some("Long Rest"));
        assert_eq!(
            beacon.external_ref,
            Some(ExternalActionRef {
                id: 3001,
                entity_type_id: 435
            })
        );

        let attacks: Vec<SheetAction> =
            serde_json::from_value(sheet.get("sheet_attacks").unwrap().clone()).unwrap();
        let blade = attacks.iter().find(|a| a.name == "Charge Blade").unwrap();
        assert_eq!(blade.uses_max, Some(2));
        assert_eq!(blade.uses_remaining, Some(1));
        assert_eq!(blade.recharge.as_deref(), Some("None"));
        assert_eq!(
            blade.external_ref,
            Some(ExternalActionRef {
                id: 2002,
                entity_type_id: 143
            })
        );

        let features: Vec<SheetAction> =
            serde_json::from_value(sheet.get("sheet_features").unwrap().clone()).unwrap();
        let staff = features.iter().find(|f| f.id == "ddb_itemuse_2001").unwrap();
        assert_eq!(staff.uses_max, Some(7));
        assert_eq!(staff.uses_remaining, Some(5));
        assert_eq!(staff.recharge.as_deref(), Some("Dawn"));
        assert_eq!(
            staff.external_ref,
            Some(ExternalActionRef {
                id: 2001,
                entity_type_id: 143
            })
        );
        let dial = features.iter().find(|f| f.name == "Manual Dial").unwrap();
        assert_eq!(dial.recharge.as_deref(), Some("None"));
        assert_eq!(
            dial.external_ref,
            Some(ExternalActionRef {
                id: 4001,
                entity_type_id: 222
            })
        );
    }

    #[test]
    fn resolves_stat_id_modifiers_and_extended_character_value_overrides() {
        let payload = json!({
            "success": true,
            "data": {
                "name": "Bram",
                "classes": [{ "level": 3, "definition": { "name": "Vanguard", "hitDice": 10 } }],
                "stats": [
                    { "id": 1, "value": 16 },
                    { "id": 2, "value": 12 },
                    { "id": 3, "value": 14 },
                    { "id": 4, "value": 10 },
                    { "id": 5, "value": 16 },
                    { "id": 6, "value": 10 }
                ],
                "inventory": [
                    {
                        "id": 701,
                        "quantity": 1,
                        "equipped": true,
                        "definition": { "id": 9701, "name": "Heavy Pike", "filterType": "Weapon", "damage": { "diceString": "1d10" }, "damageType": "Piercing" }
                    }
                ],
                "actions": {
                    "class": [
                        {
                            "id": 801,
                            "entityTypeId": 222,
                            "name": "Focus Burst",
                            "limitedUse": { "maxUses": 2, "numberUsed": 1, "resetType": 2 }
                        }
                    ]
                },
                "modifiers": {
                    "class": [
                        { "type": "bonus", "subType": "initiative", "statId": 5 },
                        { "type": "bonus", "subType": "unarmored-armor-class", "statId": 5 }
                    ]
                },
                "characterValues": [
                    { "typeId": 4, "valueId": 801, "valueTypeId": 222, "value": 5 },
                    { "typeId": 5, "valueId": 801, "valueTypeId": 222, "value": 1 },
                    { "typeId": 12, "valueId": 701, "value": 2 },
                    { "typeId": 13, "valueId": 701, "value": 3 },
                    { "typeId": 23, "value": 2 },
                    { "typeId": 39, "valueId": 5, "value": 1 },
                    { "typeId": 40, "value": 1 },
                    { "typeId": 41, "valueId": 2, "value": 10 },
                    { "typeId": 42, "value": 1 },
                    { "typeId": 45, "value": 40 }
                ]
            }
        });
        let res = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        let s: Map<String, Value> = serde_json::from_str(&res.character.sheet_json).unwrap();
        // WIS 16 (+3) unarmored AC => 10 + 1 DEX + 3 WIS = 14
        assert_eq!(s.get("ac").and_then(Value::as_i64), Some(14));
        // Initiative misc: +3 WIS (statId) + 1 (typeId 42) = 4
        assert_eq!(s.get("init_misc_bonus").and_then(Value::as_i64), Some(4));
        assert_eq!(s.get("speed").and_then(Value::as_i64), Some(40));
        assert_eq!(s.get("prof_save_wis").and_then(Value::as_bool), Some(true));
        assert_eq!(s.get("save_misc_bonus").and_then(Value::as_i64), Some(1));

        let attacks: Vec<SheetAction> =
            serde_json::from_value(s.get("sheet_attacks").unwrap().clone()).unwrap();
        let pike = attacks.iter().find(|a| a.name == "Heavy Pike").unwrap();
        // +3 STR + 2 prof + 2 cv_hit = +7; dmg 1d10+3+3 = 1d10+6
        assert_eq!(pike.attack_bonus, Some(7));
        assert_eq!(pike.damage_parts[0].formula, "1d10+6");

        let features: Vec<SheetAction> =
            serde_json::from_value(s.get("sheet_features").unwrap().clone()).unwrap();
        let burst = features.iter().find(|f| f.name == "Focus Burst").unwrap();
        assert_eq!(burst.uses_max, Some(5));
        assert_eq!(burst.uses_remaining, Some(4));
        assert_eq!(burst.recharge.as_deref(), Some("Short Rest"));

        assert!(res.warnings.iter().any(|w| w.contains("typeId 23")));
        assert!(res.warnings.iter().any(|w| w.contains("typeId 41")));
    }

    #[test]
    fn enrich_character_from_compendium_fills_missing_fields_without_overwriting_ddb_data() {
        use crate::compendium::{CompendiumManifest, LoadedCompendiumPack};
        use std::collections::BTreeMap;
        use std::path::PathBuf;

        let payload = json!({
            "success": true,
            "data": {
                "name": "Kestrel",
                "classes": [{ "id": 1, "level": 3, "definition": { "name": "Scholar", "spellCastingAbilityId": 4 } }],
                "stats": [{ "id": 4, "value": 16 }],
                "classSpells": [{
                    "characterClassId": 1,
                    "spells": [
                        {
                            "id": 9001,
                            "entityTypeId": 435,
                            "prepared": true,
                            "definition": { "id": 8901, "name": "Ember Ray", "level": 1, "requiresAttackRoll": true }
                        }
                    ]
                }],
                "inventory": [
                    { "id": 9002, "quantity": 1, "equipped": true, "definition": { "id": 8902, "name": "Signal Lantern", "filterType": "Gear" } }
                ]
            }
        });
        let mut character = parse_dndbeyond_json(payload.to_string().as_bytes())
            .unwrap()
            .character;
        assert_eq!(character.edition.as_deref(), Some("2014"));

        // Empty registry is a no-op.
        let empty = CompendiumRegistry::default();
        assert_eq!(enrich_character_from_compendium(&mut character, &empty), 0);

        let pack_2014 = LoadedCompendiumPack {
            manifest: CompendiumManifest {
                schema_version: 2,
                id: String::from("test-2014"),
                name: String::from("Test Pack 2014"),
                system_id: String::from("dnd5e"),
                version: String::from("1.0.0"),
                edition: Some(String::from("2014")),
                source: Some(String::from("local")),
                description: None,
                categories: BTreeMap::new(),
            },
            origin: PathBuf::from("test_2014"),
            entries: vec![
                CompendiumEntry {
                    id: String::from("ember_ray"),
                    name: String::from("Ember Ray"),
                    category: String::from("spells"),
                    tags: vec![],
                    summary: String::from("Projects a focused ray."),
                    data: json!({
                        "description": "Projects a focused ray of synthetic heat.",
                        "range": "60 ft",
                        "ritual": true,
                        "concentration": true,
                        "damage_parts": [{ "formula": "2d6", "damage_type": "fire" }]
                    }),
                    sheet_patch: None,
                },
                CompendiumEntry {
                    id: String::from("signal_lantern"),
                    name: String::from("Signal Lantern"),
                    category: String::from("items"),
                    tags: vec![],
                    summary: String::from("Bright trail lantern."),
                    data: json!({ "description": "Illuminates a clear camp area." }),
                    sheet_patch: None,
                },
            ],
        };
        let pack_2024 = LoadedCompendiumPack {
            manifest: CompendiumManifest {
                schema_version: 2,
                id: String::from("test-2024"),
                name: String::from("Test Pack 2024"),
                system_id: String::from("dnd5e"),
                version: String::from("1.0.0"),
                edition: Some(String::from("2024")),
                source: Some(String::from("local")),
                description: None,
                categories: BTreeMap::new(),
            },
            origin: PathBuf::from("test_2024"),
            entries: vec![CompendiumEntry {
                id: String::from("ember_ray"),
                name: String::from("Ember Ray"),
                category: String::from("spells"),
                tags: vec![],
                summary: String::from("WRONG EDITION"),
                data: json!({ "description": "WRONG EDITION DESCRIPTION" }),
                sheet_patch: None,
            }],
        };
        let registry = CompendiumRegistry::from_loaded_packs(vec![pack_2014, pack_2024]).unwrap();

        let count = enrich_character_from_compendium(&mut character, &registry);
        assert_eq!(count, 2);

        let sheet: Map<String, Value> = serde_json::from_str(&character.sheet_json).unwrap();
        let spells: Vec<SheetAction> =
            serde_json::from_value(sheet.get("sheet_spells").unwrap().clone()).unwrap();
        let ray = spells.iter().find(|s| s.name == "Ember Ray").unwrap();
        // Filled missing fields from matching 2014 pack only.
        assert_eq!(ray.description, "Projects a focused ray of synthetic heat.");
        assert_eq!(ray.range, "60 ft");
        assert!(ray.ritual);
        assert!(ray.concentration);
        assert_eq!(ray.damage_parts[0].formula, "2d6");
        // Never overwrote DDB ID, external_ref, or computed attack bonus.
        assert_eq!(ray.id, "ddb_spell_9001");
        assert_eq!(
            ray.external_ref,
            Some(ExternalActionRef {
                id: 9001,
                entity_type_id: 435
            })
        );
        assert_eq!(ray.attack_bonus, Some(5)); // +3 INT + 2 prof

        let items: Vec<InventoryItem> =
            serde_json::from_value(sheet.get("sheet_inventory").unwrap().clone()).unwrap();
        assert_eq!(items[0].description, "Illuminates a clear camp area.");
    }

    #[test]
    fn suppresses_noise_proficiency_subclass_and_resolved_ac_warnings() {
        let payload = json!({
            "success": true,
            "data": {
                "name": "Rowan",
                "classes": [{
                    "level": 3,
                    "isStartingClass": true,
                    "definition": { "name": "Scholar", "hitDice": 6 }
                }],
                "stats": [
                    { "id": 1, "value": 8 },
                    { "id": 2, "value": 14 },
                    { "id": 3, "value": 12 },
                    { "id": 4, "value": 16 },
                    { "id": 5, "value": 10 },
                    { "id": 6, "value": 10 }
                ],
                "modifiers": {
                    "class": [
                        { "type": "set", "subType": "subclass" },
                        { "type": "proficiency", "subType": "dagger" },
                        { "type": "proficiency", "subType": "dart" },
                        { "type": "proficiency", "subType": "sling" },
                        { "type": "proficiency", "subType": "quarterstaff" },
                        { "type": "proficiency", "subType": "crossbow-light" },
                        { "type": "bonus", "subType": "unarmored-armor-class", "value": 2 }
                    ],
                    "feat": [
                        { "type": "advantage", "subType": "saving-throws" },
                        { "type": "advantage", "subType": "death-saving-throws" }
                    ]
                }
            }
        });

        let result = parse_dndbeyond_json(&serde_json::to_vec(&payload).unwrap()).unwrap();
        let sheet: Map<String, Value> =
            serde_json::from_str(&result.character.sheet_json).unwrap();
        assert_eq!(sheet.get("ac").and_then(Value::as_i64), Some(14));

        for noise in [
            "Estimated AC",
            "set: subclass",
            "proficiency: dagger",
            "proficiency: dart",
            "proficiency: sling",
            "proficiency: quarterstaff",
            "proficiency: crossbow-light",
        ] {
            assert!(
                !result.warnings.iter().any(|w| w.contains(noise)),
                "unexpected warning matching '{noise}' in {:?}",
                result.warnings
            );
        }
        assert!(result
            .warnings
            .iter()
            .any(|w| w.contains("advantage: saving-throws")));
        assert!(result
            .warnings
            .iter()
            .any(|w| w.contains("advantage: death-saving-throws")));
    }

    #[test]
    fn normalize_dndbeyond_campaign_id_validates_links_and_rejects_untrusted() {
        assert_eq!(normalize_dndbeyond_campaign_id("884201").unwrap(), 884201);
        assert_eq!(
            normalize_dndbeyond_campaign_id("  884201  ").unwrap(),
            884201
        );
        assert_eq!(
            normalize_dndbeyond_campaign_id("https://www.dndbeyond.com/campaigns/884201").unwrap(),
            884201
        );
        assert_eq!(
            normalize_dndbeyond_campaign_id(
                "https://www.dndbeyond.com/campaigns/join/884201?ref=invite#top"
            )
            .unwrap(),
            884201
        );
        assert_eq!(
            normalize_dndbeyond_campaign_id("www.dndbeyond.com/campaigns/884201").unwrap(),
            884201
        );
        assert_eq!(
            normalize_dndbeyond_campaign_id("https://ddb.ac/campaigns/884201").unwrap(),
            884201
        );
        assert_eq!(
            normalize_dndbeyond_campaign_id("https://ddb.ac/campaigns/join/884201").unwrap(),
            884201
        );

        for invalid in [
            "",
            "   ",
            "0",
            "http://www.dndbeyond.com/campaigns/884201",
            "https://example.com/campaigns/884201",
            "https://user@www.dndbeyond.com/campaigns/884201",
            "https://www.dndbeyond.com:8443/campaigns/884201",
            "https://www.dndbeyond.com/campaigns/not-a-number",
            "https://www.dndbeyond.com/characters/884201",
            "https://www.dndbeyond.com",
            "9223372036854775808",
        ] {
            assert!(
                normalize_dndbeyond_campaign_id(invalid).is_err(),
                "expected rejection for '{invalid}'"
            );
        }
    }

    #[test]
    fn parses_exhaustion_from_conditions_for_2014_and_2024() {
        let make_payload = |source_id: i64, conditions: Value| {
            serde_json::json!({
                "success": true,
                "data": {
                    "id": 9101,
                    "name": "Kestrel",
                    "baseHitPoints": 20,
                    "removedHitPoints": 0,
                    "stats": [
                        { "id": 1, "value": 10 }, { "id": 2, "value": 12 }, { "id": 3, "value": 12 },
                        { "id": 4, "value": 10 }, { "id": 5, "value": 10 }, { "id": 6, "value": 10 }
                    ],
                    "classes": [{ "level": 3, "definition": { "name": "Scout", "hitDice": 8, "sourceId": source_id, "isLegacy": source_id == 1 } }],
                    "conditions": conditions
                }
            })
            .to_string()
        };

        let none_2014 = parse_dndbeyond_json(make_payload(1, serde_json::json!([])).as_bytes()).unwrap();
        let none_sheet: Map<String, Value> =
            serde_json::from_str(&none_2014.character.sheet_json).unwrap();
        assert_eq!(none_sheet.get("exhaustion").and_then(Value::as_i64), Some(0));

        let ex_2014 = parse_dndbeyond_json(
            make_payload(1, serde_json::json!([{ "id": 1 }, { "id": 4, "level": 3 }])).as_bytes(),
        )
        .unwrap();
        let ex_2014_sheet: Map<String, Value> =
            serde_json::from_str(&ex_2014.character.sheet_json).unwrap();
        assert_eq!(ex_2014_sheet.get("exhaustion").and_then(Value::as_i64), Some(3));

        let clamped_2024 = parse_dndbeyond_json(
            make_payload(145, serde_json::json!([{ "id": 4, "level": 9 }])).as_bytes(),
        )
        .unwrap();
        let clamped_sheet: Map<String, Value> =
            serde_json::from_str(&clamped_2024.character.sheet_json).unwrap();
        assert_eq!(clamped_2024.character.edition.as_deref(), Some("2024"));
        assert_eq!(clamped_sheet.get("exhaustion").and_then(Value::as_i64), Some(6));
    }

    #[test]
    fn apply_ddb_inbound_live_sync_updates_live_state_and_preserves_custom_entries() {
        let existing_sheet = serde_json::json!({
            "level": 5,
            "class_name": "Scout",
            "max_hp": 30,
            "hp": 30,
            "temp_hp": 0,
            "death_save_successes": 0,
            "death_save_failures": 0,
            "spell_slot_1_max": 4,
            "spell_slot_1_used": 0,
            "pact_slot_level": 2,
            "pact_slot_max": 2,
            "pact_slot_used": 0,
            "currency": { "cp": 0, "sp": 0, "ep": 0, "gp": 10, "pp": 0 },
            "inspiration": false,
            "exhaustion": 0,
            "feats_notes": "Keep local note",
            "sheet_inventory": [{ "id": "custom_item_1", "name": "Compass", "quantity": 1 }],
            "sheet_features": [
                {
                    "id": "ddb:class:551",
                    "name": "Arcane Surge",
                    "category": "feature",
                    "uses_max": 2,
                    "uses_remaining": 2,
                    "external_ref": { "id": 551, "entity_type_id": 12168134 }
                },
                {
                    "id": "custom_iron_blade",
                    "name": "Iron Blade",
                    "category": "feature",
                    "uses_max": 3,
                    "uses_remaining": 3
                }
            ]
        })
        .to_string();

        let incoming = serde_json::json!({
            "success": true,
            "data": {
                "id": 9102,
                "name": "Kestrel",
                "baseHitPoints": 34,
                "removedHitPoints": 12,
                "temporaryHitPoints": 5,
                "inspiration": true,
                "deathSaves": { "successCount": 2, "failCount": 1 },
                "currencies": { "cp": 5, "sp": 4, "ep": 0, "gp": 25, "pp": 1 },
                "conditions": [{ "id": 4, "level": 2 }],
                "stats": [
                    { "id": 1, "value": 10 }, { "id": 2, "value": 14 }, { "id": 3, "value": 12 },
                    { "id": 4, "value": 10 }, { "id": 5, "value": 12 }, { "id": 6, "value": 10 }
                ],
                "classes": [{ "level": 6, "definition": { "name": "Scout", "hitDice": 8, "sourceId": 1, "isLegacy": true } }],
                "spellSlots": [{ "level": 1, "used": 2, "available": 4 }],
                "pactMagic": [{ "level": 2, "used": 1, "available": 2 }],
                "actions": {
                    "class": [
                        { "id": 999, "entityTypeId": 12168134, "name": "Filler", "limitedUse": { "maxUses": 1, "numberUsed": 0 } },
                        { "id": 551, "entityTypeId": 12168134, "name": "Arcane Surge", "limitedUse": { "maxUses": 2, "numberUsed": 1 } }
                    ]
                }
            }
        })
        .to_string();

        let res = apply_ddb_inbound_live_sync(&existing_sheet, Some("2014"), incoming.as_bytes())
            .unwrap();
        assert!(res.changed);
        let sheet: Map<String, Value> = serde_json::from_str(&res.updated_sheet_json).unwrap();
        // baseHitPoints (34) + CON mod (+1) * level (6) = 40 max HP, removedHitPoints (12) -> 28 HP.
        assert_eq!(sheet.get("max_hp").and_then(Value::as_i64), Some(40));
        assert_eq!(sheet.get("hp").and_then(Value::as_i64), Some(28));
        assert_eq!(sheet.get("temp_hp").and_then(Value::as_i64), Some(5));
        assert_eq!(sheet.get("death_save_successes").and_then(Value::as_i64), Some(2));
        assert_eq!(sheet.get("death_save_failures").and_then(Value::as_i64), Some(1));
        assert_eq!(sheet.get("spell_slot_1_used").and_then(Value::as_i64), Some(2));
        assert_eq!(sheet.get("pact_slot_used").and_then(Value::as_i64), Some(1));
        assert_eq!(sheet.get("inspiration").and_then(Value::as_bool), Some(true));
        assert_eq!(sheet.get("exhaustion").and_then(Value::as_i64), Some(2));
        assert_eq!(sheet["currency"]["gp"].as_i64(), Some(25));
        assert_eq!(sheet["currency"]["pp"].as_i64(), Some(1));

        // Structural build fields, local notes, custom inventory, and custom actions stay intact.
        assert_eq!(sheet.get("level").and_then(Value::as_i64), Some(5));
        assert_eq!(sheet.get("feats_notes").and_then(Value::as_str), Some("Keep local note"));
        assert_eq!(sheet["sheet_inventory"][0]["name"].as_str(), Some("Compass"));
        let features = parse_action_array(sheet.get("sheet_features"));
        let surge = features.iter().find(|a| a.name == "Arcane Surge").unwrap();
        let iron = features.iter().find(|a| a.name == "Iron Blade").unwrap();
        assert_eq!(surge.uses_remaining, Some(1));
        assert_eq!(iron.uses_remaining, Some(3));

        // Repeating the identical payload produces changed == false.
        let second =
            apply_ddb_inbound_live_sync(&res.updated_sheet_json, Some("2014"), incoming.as_bytes())
                .unwrap();
        assert!(!second.changed);
    }

    #[test]
    fn ddb_actions_and_traits_classify_active_and_passive_and_respect_hide_in_sheet() {
        let payload = json!({
            "success": true,
            "data": {
                "name": "Kestrel",
                "classes": [{
                    "level": 3,
                    "definition": { "name": "Scout", "hitDice": 8 },
                    "classFeatures": [
                        { "definition": { "id": 10, "name": "Iron Resolve", "requiredLevel": 1, "snippet": "Passive class perk." } },
                        { "definition": { "id": 11, "name": "Swift Step", "requiredLevel": 2, "snippet": "Class description fallback." } }
                    ]
                }],
                "race": {
                    "fullName": "Ashfolk",
                    "racialTraits": [
                        { "definition": { "id": 20, "name": "Ember Blood", "description": "Passive lineage perk." } }
                    ]
                },
                "feats": [
                    { "definition": { "id": 30, "name": "Keen Minded", "snippet": "Passive feat perk." } },
                    { "definition": { "id": 31, "name": "Hidden Feat", "hideInSheet": true, "snippet": "Should be skipped." } }
                ],
                "actions": {
                    "class": [
                        { "id": 101, "entityTypeId": 222, "name": "Swift Step", "activationType": 3, "description": "" },
                        { "id": 102, "entityTypeId": 222, "name": "Counter Ward", "activation": { "activationType": 4, "activationTime": 1 } },
                        { "id": 103, "entityTypeId": 222, "name": "Null Wrapper Fallback", "activation": { "activationType": null }, "activationType": 3 },
                        { "id": 104, "entityTypeId": 222, "name": "Used No Action", "activationType": 2, "limitedUse": { "maxUses": 1, "numberUsed": 0, "resetType": 1 } },
                        { "id": 105, "entityTypeId": 222, "name": "Passive No Action", "activationType": 2 },
                        { "id": 106, "entityTypeId": 222, "name": "Missing Activation" },
                        { "id": 107, "entityTypeId": 222, "name": "Null Activation", "activationType": null },
                        { "id": 108, "entityTypeId": 222, "name": "Hidden Action", "activationType": 1, "hideInSheet": true },
                        { "id": 109, "entityTypeId": 222, "name": "Upgraded Echo", "activationType": 2, "description": "Echo details." }
                    ],
                    "race": [
                        { "id": 209, "entityTypeId": 222, "name": "Upgraded Echo", "activationType": 3, "description": "" }
                    ]
                }
            }
        });

        let parsed = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        let sheet: Map<String, Value> = serde_json::from_str(&parsed.character.sheet_json).unwrap();
        let features = parse_action_array(sheet.get("sheet_features"));
        let by_name = |name: &str| {
            features
                .iter()
                .find(|f| f.name == name)
                .unwrap_or_else(|| panic!("missing feature '{name}'"))
        };

        assert!(!features.iter().any(|f| f.name == "Hidden Action"));
        assert!(!features.iter().any(|f| f.name == "Hidden Feat"));

        let swift = by_name("Swift Step");
        assert_eq!(swift.activation, "Bonus Action");
        assert!(swift.is_active_ability());
        assert_eq!(swift.description, "Class description fallback.");

        let counter = by_name("Counter Ward");
        assert_eq!(counter.activation, "Reaction");
        assert!(counter.is_active_ability());

        let wrapper = by_name("Null Wrapper Fallback");
        assert_eq!(wrapper.activation, "Bonus Action");
        assert!(wrapper.is_active_ability());

        let used_no_action = by_name("Used No Action");
        assert_eq!(used_no_action.activation, "No Action");
        assert!(used_no_action.is_active_ability());

        let passive_no_action = by_name("Passive No Action");
        assert_eq!(passive_no_action.activation, "No Action");
        assert!(!passive_no_action.is_active_ability());

        let missing = by_name("Missing Activation");
        assert_eq!(missing.activation, "");
        assert!(!missing.is_active_ability());

        let null_act = by_name("Null Activation");
        assert_eq!(null_act.activation, "");
        assert!(!null_act.is_active_ability());

        let echo = by_name("Upgraded Echo");
        assert_eq!(echo.activation, "Bonus Action");
        assert!(echo.is_active_ability());
        assert_eq!(echo.description, "Echo details.");

        assert!(!by_name("Iron Resolve").is_active_ability());
        assert!(!by_name("Ember Blood").is_active_ability());
        assert!(!by_name("Keen Minded").is_active_ability());
    }

    #[test]
    fn ddb_spell_slots_handle_null_subclass_rules_20_and_21_rows_and_zeroed_overrides() {
        let rows_21: Vec<Value> = (0..=20)
            .map(|lvl| match lvl {
                1 => json!([2, 0, 0, 0, 0, 0, 0, 0, 0]),
                2 => json!([3, 0, 0, 0, 0, 0, 0, 0, 0]),
                3 => json!([4, 2, 0, 0, 0, 0, 0, 0, 0]),
                _ => json!([0, 0, 0, 0, 0, 0, 0, 0, 0]),
            })
            .collect();
        let rows_20: Vec<Value> = (1..=20)
            .map(|lvl| match lvl {
                1 => json!([2, 0, 0, 0, 0, 0, 0, 0, 0]),
                2 => json!([3, 0, 0, 0, 0, 0, 0, 0, 0]),
                3 => json!([4, 2, 0, 0, 0, 0, 0, 0, 0]),
                _ => json!([0, 0, 0, 0, 0, 0, 0, 0, 0]),
            })
            .collect();

        // 1. Subclass spellRules: null + 21-row table + zeroed overrideSpellSlots.
        let payload_21 = json!({
            "success": true,
            "data": {
                "id": 991001,
                "name": "Kestrel",
                "classes": [{
                    "id": 1,
                    "level": 3,
                    "isStartingClass": true,
                    "subclassDefinition": { "name": "Amber School", "spellRules": null },
                    "definition": {
                        "name": "Scholar",
                        "hitDice": 6,
                        "canCastSpells": true,
                        "spellCastingAbilityId": 4,
                        "spellRules": {
                            "multiClassSpellSlotDivisor": 1,
                            "multiClassSpellSlotRounding": 1,
                            "levelSpellSlots": rows_21
                        }
                    }
                }],
                "spellSlots": [
                    { "level": 1, "used": 1, "available": 0 },
                    { "level": 2, "used": 0, "available": 0 }
                ],
                "overrideSpellSlots": [
                    { "level": 1, "used": 0, "available": 0 },
                    { "level": 2, "value": 0 }
                ],
                "stats": []
            }
        });
        let parsed_21 = parse_dndbeyond_json(payload_21.to_string().as_bytes()).unwrap();
        let s21: Map<String, Value> = serde_json::from_str(&parsed_21.character.sheet_json).unwrap();
        assert_eq!(s21.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(s21.get("spell_slot_1_used").and_then(Value::as_i64), Some(1));
        assert_eq!(s21.get("spell_slot_2_max").and_then(Value::as_i64), Some(2));
        assert_eq!(s21.get("spell_slot_2_used").and_then(Value::as_i64), Some(0));

        // 2. 20-row (1-indexed) levelSpellSlots + empty subclass spellRules + positive override.
        let payload_20 = json!({
            "success": true,
            "data": {
                "id": 991002,
                "name": "Rowan",
                "classes": [{
                    "id": 2,
                    "level": 3,
                    "isStartingClass": true,
                    "subclassDefinition": { "name": "Hearth Order", "spellRules": {} },
                    "definition": {
                        "name": "Sage",
                        "hitDice": 8,
                        "canCastSpells": true,
                        "spellCastingAbilityId": 5,
                        "spellRules": { "levelSpellSlots": rows_20 }
                    }
                }],
                "overrideSpellSlots": [
                    { "level": 2, "available": 3 },
                    { "level": 1, "available": 0 }
                ],
                "stats": []
            }
        });
        let parsed_20 = parse_dndbeyond_json(payload_20.to_string().as_bytes()).unwrap();
        let s20: Map<String, Value> = serde_json::from_str(&parsed_20.character.sheet_json).unwrap();
        assert_eq!(s20.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(s20.get("spell_slot_2_max").and_then(Value::as_i64), Some(3));

        // 3. Pact Magic caster with subclass spellRules: null and available: 0.
        let payload_pact = json!({
            "success": true,
            "data": {
                "id": 991003,
                "name": "Bram",
                "classes": [{
                    "id": 3,
                    "level": 3,
                    "isStartingClass": true,
                    "subclassDefinition": { "name": "Veiled Patron", "spellRules": null },
                    "definition": {
                        "name": "Pactkeeper",
                        "hitDice": 8,
                        "spellCastingAbilityId": 6,
                        "spellRules": {
                            "isPactMagic": true,
                            "levelSpellSlots": [
                                [0, 0, 0, 0, 0],
                                [1, 0, 0, 0, 0],
                                [2, 0, 0, 0, 0],
                                [0, 2, 0, 0, 0]
                            ]
                        }
                    }
                }],
                "pactMagic": [
                    { "level": 2, "used": 1, "available": 0 }
                ],
                "stats": []
            }
        });
        let parsed_pact = parse_dndbeyond_json(payload_pact.to_string().as_bytes()).unwrap();
        let sp: Map<String, Value> = serde_json::from_str(&parsed_pact.character.sheet_json).unwrap();
        assert_eq!(sp.get("pact_slot_level").and_then(Value::as_i64), Some(2));
        assert_eq!(sp.get("pact_slot_max").and_then(Value::as_i64), Some(2));
        assert_eq!(sp.get("pact_slot_used").and_then(Value::as_i64), Some(1));

        // 4. Multiclass caster where one class has subclass spellRules: null.
        let payload_mc = json!({
            "success": true,
            "data": {
                "id": 991004,
                "name": "Tala",
                "classes": [
                    {
                        "id": 1,
                        "level": 2,
                        "subclassDefinition": { "spellRules": null },
                        "definition": {
                            "name": "Scholar",
                            "canCastSpells": true,
                            "spellRules": { "multiClassSpellSlotDivisor": 1, "multiClassSpellSlotRounding": 1 }
                        }
                    },
                    {
                        "id": 2,
                        "level": 2,
                        "subclassDefinition": { "spellRules": null },
                        "definition": {
                            "name": "Warden",
                            "canCastSpells": true,
                            "spellRules": { "multiClassSpellSlotDivisor": 2, "multiClassSpellSlotRounding": 1 }
                        }
                    }
                ],
                "overrideSpellSlots": [{ "level": 1, "available": 0 }],
                "stats": []
            }
        });
        let parsed_mc = parse_dndbeyond_json(payload_mc.to_string().as_bytes()).unwrap();
        let smc: Map<String, Value> = serde_json::from_str(&parsed_mc.character.sheet_json).unwrap();
        // Effective caster level 2 + 1 = 3 => [4, 2, 0...]
        assert_eq!(smc.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(smc.get("spell_slot_2_max").and_then(Value::as_i64), Some(2));

        // 5. Existing zero-slot sheet backfills via merge_dndbeyond_update and apply_ddb_inbound_live_sync.
        let mut zero_char = parsed_21.character.clone();
        let mut zero_sheet: Map<String, Value> = serde_json::from_str(&zero_char.sheet_json).unwrap();
        zero_sheet.insert(String::from("spell_slot_1_max"), Value::from(0));
        zero_sheet.insert(String::from("spell_slot_1_used"), Value::from(0));
        zero_sheet.insert(String::from("spell_slot_2_max"), Value::from(0));
        zero_sheet.insert(String::from("spell_slot_2_used"), Value::from(0));
        zero_char.sheet_json = serde_json::to_string(&Value::Object(zero_sheet.clone())).unwrap();

        let merged = merge_dndbeyond_update(&zero_char, &parsed_21.character, 123).unwrap();
        let ms: Map<String, Value> = serde_json::from_str(&merged.character.sheet_json).unwrap();
        assert_eq!(ms.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(ms.get("spell_slot_2_max").and_then(Value::as_i64), Some(2));

        let inbound = apply_ddb_inbound_live_sync(
            &zero_char.sheet_json,
            Some("2014"),
            payload_21.to_string().as_bytes(),
        )
        .unwrap();
        assert!(inbound.changed);
        let ins: Map<String, Value> = serde_json::from_str(&inbound.updated_sheet_json).unwrap();
        assert_eq!(ins.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(ins.get("spell_slot_1_used").and_then(Value::as_i64), Some(1));
        assert_eq!(ins.get("spell_slot_2_max").and_then(Value::as_i64), Some(2));

        // 6. All-zero 21-row subclass spellRules falls back to definition.spellRules.
        let all_zero_21: Vec<Value> = (0..=20).map(|_| json!([0, 0, 0, 0, 0, 0, 0, 0, 0])).collect();
        let payload_zero_sub = json!({
            "success": true,
            "data": {
                "id": 991005,
                "name": "Bram",
                "classes": [{
                    "id": 1,
                    "level": 3,
                    "subclassDefinition": {
                        "name": "Silent School",
                        "spellRules": { "levelSpellSlots": all_zero_21 }
                    },
                    "definition": {
                        "name": "Scholar",
                        "canCastSpells": true,
                        "spellRules": { "levelSpellSlots": rows_21 }
                    }
                }],
                "stats": []
            }
        });
        let parsed_zero_sub = parse_dndbeyond_json(payload_zero_sub.to_string().as_bytes()).unwrap();
        let szs: Map<String, Value> = serde_json::from_str(&parsed_zero_sub.character.sheet_json).unwrap();
        assert_eq!(szs.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(szs.get("spell_slot_2_max").and_then(Value::as_i64), Some(2));

        // 7. Single-class caster missing levelSpellSlots falls back to MULTICLASS_SPELL_SLOTS.
        let payload_no_table = json!({
            "success": true,
            "data": {
                "id": 991006,
                "name": "Tala",
                "classes": [{
                    "id": 1,
                    "level": 3,
                    "definition": {
                        "name": "Scholar",
                        "canCastSpells": true,
                        "spellRules": { "multiClassSpellSlotDivisor": 1, "multiClassSpellSlotRounding": 1 }
                    }
                }],
                "stats": []
            }
        });
        let parsed_no_table = parse_dndbeyond_json(payload_no_table.to_string().as_bytes()).unwrap();
        let snt: Map<String, Value> = serde_json::from_str(&parsed_no_table.character.sheet_json).unwrap();
        assert_eq!(snt.get("spell_slot_1_max").and_then(Value::as_i64), Some(4));
        assert_eq!(snt.get("spell_slot_2_max").and_then(Value::as_i64), Some(2));
    }

    #[test]
    fn imports_keep_notes_empty_of_feats_and_items_while_preserving_manual_notes() {
        let payload_2014 = json!({
            "success": true,
            "data": {
                "id": 992001,
                "name": "Kestrel",
                "classes": [{ "level": 3, "definition": { "name": "Warden", "isLegacy": true } }],
                "feats": [
                    { "definition": { "name": "Keen Sight" } }
                ],
                "inventory": [
                    { "id": 1, "equipped": true, "quantity": 1, "definition": { "name": "Iron Blade" } }
                ],
                "stats": []
            }
        });
        let res_2014 = parse_dndbeyond_json(payload_2014.to_string().as_bytes()).unwrap();
        let s14: Map<String, Value> = serde_json::from_str(&res_2014.character.sheet_json).unwrap();
        assert_eq!(s14.get("feats_notes").and_then(Value::as_str), Some(""));
        assert!(parse_action_array(s14.get("sheet_features"))
            .iter()
            .any(|f| f.name == "Keen Sight"));
        assert!(s14
            .get("sheet_inventory")
            .and_then(Value::as_array)
            .is_some_and(|arr| arr.iter().any(|i| i.get("name").and_then(Value::as_str) == Some("Iron Blade"))));

        let payload_2024 = json!({
            "success": true,
            "data": {
                "id": 992002,
                "name": "Rowan",
                "classes": [{ "level": 3, "definition": { "name": "Sage", "sourceId": 148 } }],
                "feats": [
                    { "isOriginFeat": true, "definition": { "name": "Lantern Sigil" } },
                    { "isOriginFeat": false, "definition": { "name": "Keen Sight" } }
                ],
                "inventory": [
                    { "id": 2, "equipped": true, "quantity": 1, "definition": { "name": "Iron Blade" } }
                ],
                "stats": []
            }
        });
        let mut res_2024 = parse_dndbeyond_json(payload_2024.to_string().as_bytes()).unwrap();
        let s24: Map<String, Value> = serde_json::from_str(&res_2024.character.sheet_json).unwrap();
        assert_eq!(s24.get("general_feats").and_then(Value::as_str), Some(""));
        assert_eq!(
            s24.get("origin_feat").and_then(Value::as_str),
            Some("Lantern Sigil")
        );
        assert!(parse_action_array(s24.get("sheet_features"))
            .iter()
            .any(|f| f.name == "Lantern Sigil"));
        assert!(parse_action_array(s24.get("sheet_features"))
            .iter()
            .any(|f| f.name == "Keen Sight"));

        // Switching 2024 -> 2014 with blank notes must not inject origin_feat into feats_notes.
        let mut blank_switch = res_2024.character.clone();
        set_imported_character_edition(&mut blank_switch, "2014").unwrap();
        let s_blank: Map<String, Value> = serde_json::from_str(&blank_switch.sheet_json).unwrap();
        assert_eq!(s_blank.get("feats_notes").and_then(Value::as_str), Some(""));

        // Manual notes survive edition toggles (2024 -> 2014 -> 2024) and re-import merges.
        let mut manual_s24 = s24.clone();
        manual_s24.insert(String::from("general_feats"), Value::from("Meet Bram at dusk"));
        res_2024.character.sheet_json = serde_json::to_string(&manual_s24).unwrap();
        let merged = merge_dndbeyond_update(
            &res_2024.character,
            &parse_dndbeyond_json(payload_2024.to_string().as_bytes()).unwrap().character,
            42,
        )
        .unwrap();
        let smerged: Map<String, Value> = serde_json::from_str(&merged.character.sheet_json).unwrap();
        assert_eq!(
            smerged.get("general_feats").and_then(Value::as_str),
            Some("Meet Bram at dusk")
        );
        let mut toggled_14 = merged.character;
        set_imported_character_edition(&mut toggled_14, "2014").unwrap();
        let s14_manual: Map<String, Value> = serde_json::from_str(&toggled_14.sheet_json).unwrap();
        assert_eq!(
            s14_manual.get("feats_notes").and_then(Value::as_str),
            Some("Meet Bram at dusk")
        );
        set_imported_character_edition(&mut toggled_14, "2024").unwrap();
        let s24_manual: Map<String, Value> = serde_json::from_str(&toggled_14.sheet_json).unwrap();
        assert_eq!(
            s24_manual.get("general_feats").and_then(Value::as_str),
            Some("Meet Bram at dusk")
        );
    }

    #[test]
    fn imports_at_higher_levels_scaling_and_preserves_across_merge_and_edition_switch() {
        let make_payload = |ember_step_dice: &str| {
            json!({
                "data": {
                    "id": 9001,
                    "name": "Kestrel",
                    "classes": [{
                        "id": 1,
                        "level": 5,
                        "definition": { "name": "Scholar", "spellCastingAbilityId": 4, "sourceId": 148 }
                    }],
                    "stats": [
                        { "id": 1, "value": 10 },
                        { "id": 2, "value": 10 },
                        { "id": 3, "value": 10 },
                        { "id": 4, "value": 16 },
                        { "id": 5, "value": 10 },
                        { "id": 6, "value": 10 }
                    ],
                    "spells": {
                        "class": [
                            {
                                "id": 101,
                                "prepared": true,
                                "definition": {
                                    "id": 101,
                                    "name": "Ember Ray",
                                    "level": 1,
                                    "range": { "rangeValue": 60 },
                                    "description": "<p>Launches a bright ray.</p>",
                                    "modifiers": [{
                                        "type": "damage",
                                        "subType": "fire",
                                        "die": { "diceCount": 3, "diceValue": 6, "diceString": "3d6" },
                                        "atHigherLevels": {
                                            "scaleType": "spellscale",
                                            "higherLevelDefinitions": [{
                                                "level": 1,
                                                "dice": { "diceCount": 1, "diceValue": 6, "diceString": ember_step_dice },
                                                "details": ""
                                            }]
                                        }
                                    }],
                                    "atHigherLevels": {
                                        "scaleType": "spellscale",
                                        "higherLevelDefinitions": [{
                                            "level": 1,
                                            "dice": { "diceCount": 9, "diceValue": 6, "diceString": "9d6" },
                                            "details": "<b>Bonus</b> scorch"
                                        }]
                                    }
                                }
                            },
                            {
                                "id": 102,
                                "prepared": true,
                                "definition": {
                                    "id": 102,
                                    "name": "Tide Mend",
                                    "level": 1,
                                    "description": "Restores vigor.",
                                    "modifiers": [{
                                        "type": "bonus",
                                        "subType": "hit-points",
                                        "die": { "diceCount": 1, "diceValue": 8, "diceString": "1d8" }
                                    }],
                                    "atHigherLevels": {
                                        "scaleType": "spelllevel",
                                        "higherLevelDefinitions": [
                                            { "level": 3, "dice": { "diceString": "2d8" }, "details": "" },
                                            { "level": 5, "dice": { "diceString": "4d8" }, "details": "" }
                                        ]
                                    }
                                }
                            },
                            {
                                "id": 103,
                                "prepared": true,
                                "definition": {
                                    "id": 103,
                                    "name": "Lantern Sigil",
                                    "level": 2,
                                    "description": "Marks a foe.",
                                    "atHigherLevels": {
                                        "scaleType": "spellscale",
                                        "additionalTargets": ["+1 target per slot level"]
                                    }
                                }
                            },
                            {
                                "id": 104,
                                "prepared": true,
                                "definition": {
                                    "id": 104,
                                    "name": "Spark Flick",
                                    "level": 0,
                                    "description": "Cantrip bolt.",
                                    "modifiers": [{
                                        "type": "damage",
                                        "subType": "lightning",
                                        "die": { "diceString": "1d8" },
                                        "atHigherLevels": {
                                            "scaleType": "characterlevel",
                                            "higherLevelDefinitions": [
                                                { "level": 5, "dice": { "diceString": "1d8" } },
                                                { "level": 11, "dice": { "diceString": "2d8" } },
                                                { "level": 17, "dice": { "diceString": "3d8" } }
                                            ]
                                        }
                                    }]
                                }
                            }
                        ]
                    }
                }
            })
        };

        let mut first = parse_dndbeyond_json(make_payload("1d6").to_string().as_bytes())
            .unwrap()
            .character;
        let mut sheet: Map<String, Value> = serde_json::from_str(&first.sheet_json).unwrap();
        let spells = parse_action_array(sheet.get("sheet_spells"));
        let ember = spells.iter().find(|s| s.name == "Ember Ray").unwrap();
        assert_eq!(ember.upcast_scaling.len(), 1);
        assert_eq!(ember.upcast_scaling[0].mode, UpcastMode::PerSlotLevel);
        assert_eq!(
            ember.upcast_scaling[0].target,
            UpcastTarget::Damage { part_index: 0 }
        );
        assert_eq!(ember.upcast_scaling[0].formula.as_deref(), Some("1d6"));
        assert_eq!(ember.upcast_note.as_deref(), Some("Bonus scorch"));

        let tide = spells.iter().find(|s| s.name == "Tide Mend").unwrap();
        assert_eq!(tide.upcast_scaling.len(), 1);
        assert_eq!(tide.upcast_scaling[0].mode, UpcastMode::AtSlotLevel);
        assert_eq!(tide.upcast_scaling[0].target, UpcastTarget::Healing);
        assert_eq!(tide.upcast_scaling[0].steps.len(), 2);
        assert_eq!(tide.upcast_scaling[0].steps[0].slot_level, 3);
        assert_eq!(tide.upcast_scaling[0].steps[0].formula, "2d8");

        let sigil = spells.iter().find(|s| s.name == "Lantern Sigil").unwrap();
        assert!(sigil.upcast_scaling.is_empty());
        assert_eq!(
            sigil.upcast_note.as_deref(),
            Some("+1 target per slot level")
        );

        let spark = spells.iter().find(|s| s.name == "Spark Flick").unwrap();
        assert_eq!(spark.upcast_scaling.len(), 1);
        assert_eq!(spark.upcast_scaling[0].mode, UpcastMode::CharacterLevel);
        assert_eq!(
            spark.upcast_scaling[0]
                .steps
                .iter()
                .map(|s| (s.slot_level, s.formula.as_str()))
                .collect::<Vec<_>>(),
            vec![(5, "1d8"), (11, "2d8"), (17, "3d8")]
        );
        assert_eq!(crate::combat::action_requires_spell_slot(spark), None);
        assert!(spark.upcast_note.is_none());

        // Dynamic extraction resolves Spark Flick to 2d8 at level 5 and 3d8 at level 11.
        let extracted_5 = crate::combat::extract_actor_actions(&sheet, &Map::new());
        assert_eq!(
            extracted_5
                .iter()
                .find(|s| s.name == "Spark Flick")
                .unwrap()
                .damage_parts[0]
                .formula,
            "2d8"
        );
        let mut sheet_11 = sheet.clone();
        sheet_11.insert(String::from("level"), Value::from(11));
        let extracted_11 = crate::combat::extract_actor_actions(&sheet_11, &Map::new());
        assert_eq!(
            extracted_11
                .iter()
                .find(|s| s.name == "Spark Flick")
                .unwrap()
                .damage_parts[0]
                .formula,
            "3d8"
        );

        // Add custom spell with scaling and verify merge updates DDB spell while keeping custom spell.
        let mut with_custom = spells.clone();
        with_custom.push(SheetAction {
            id: String::from("custom:frost_nova:1"),
            name: String::from("Frost Nova"),
            category: String::from("spell"),
            activation: String::new(),
            range: String::new(),
            attack_bonus: None,
            attack_type: None,
            save_ability: None,
            save_dc: None,
            save_half_on_success: false,
            damage_parts: vec![DamagePartSpec {
                formula: String::from("2d6"),
                damage_type: String::from("cold"),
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
                per_level_step: 1,
                formula: Some(String::from("1d6")),
                steps: Vec::new(),
            }],
            upcast_note: None,
            attack_ability: None,
            attack_bonus_misc: None,
            damage_bonus_misc: None,
            source_item_id: None,
        });
        sheet.insert(
            String::from("sheet_spells"),
            serde_json::to_value(with_custom).unwrap(),
        );
        first.sheet_json = serde_json::to_string(&sheet).unwrap();

        let incoming = parse_dndbeyond_json(make_payload("2d6").to_string().as_bytes())
            .unwrap()
            .character;
        let merged = merge_dndbeyond_update(&first, &incoming, 99).unwrap();
        assert!(merged.diff.updated_actions.iter().any(|n| n.contains("Ember Ray")));
        let mut merged_char = merged.character;
        set_imported_character_edition(&mut merged_char, "2014").unwrap();
        let merged_sheet: Map<String, Value> =
            serde_json::from_str(&merged_char.sheet_json).unwrap();
        let merged_spells = parse_action_array(merged_sheet.get("sheet_spells"));
        let ember_after = merged_spells.iter().find(|s| s.name == "Ember Ray").unwrap();
        assert_eq!(
            ember_after.upcast_scaling[0].formula.as_deref(),
            Some("2d6")
        );
        let custom_after = merged_spells
            .iter()
            .find(|s| s.name == "Frost Nova")
            .unwrap();
        assert_eq!(
            custom_after.upcast_scaling[0].formula.as_deref(),
            Some("1d6")
        );
    }

    #[test]
    fn ddb_managed_prefix_spell_misc_bonus_and_v2_enrichment_work() {
        // 1. is_ddb_managed_action accepts both ddb_ and legacy ddb: IDs.
        let mut ddb_act = SheetAction {
            id: String::from("ddb_spell_42"),
            name: String::from("Ember Ray"),
            category: String::from("spell"),
            activation: String::new(),
            range: String::new(),
            attack_bonus: Some(7),
            attack_type: Some(String::from("ranged_spell")),
            save_ability: None,
            save_dc: None,
            save_half_on_success: false,
            damage_parts: Vec::new(),
            healing_formula: None,
            uses_max: None,
            uses_remaining: None,
            recharge: None,
            description: String::new(),
            source_array_key: Some(String::from("sheet_spells")),
            external_ref: None,
            spell_level: None,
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
        assert!(is_ddb_managed_action(&ddb_act));

        // 2. enrich_action_from_entry fills v2 fields without clobbering DDB ID or computed attack_bonus.
        let v2_entry = CompendiumEntry {
            id: String::from("ember_ray"),
            name: String::from("Ember Ray"),
            category: String::from("spells"),
            tags: vec![],
            summary: String::from("Solar ray."),
            data: json!({
                "spell_level": 2,
                "activation": "bonus_action",
                "range": "90 ft",
                "save_ability": "Dexterity",
                "save_half_on_success": true,
                "uses_max": 3,
                "recharge": "1/Day",
                "upcast_note": "Increases by 1d6 for each slot level above 2nd.",
                "damage_parts": [{ "formula": "3d6", "damage_type": "fire" }],
                "description": "Projects a lance of heat."
            }),
            sheet_patch: None,
        };
        assert!(enrich_action_from_entry(&mut ddb_act, &v2_entry));
        assert_eq!(ddb_act.id, "ddb_spell_42");
        assert_eq!(ddb_act.attack_bonus, Some(7));
        assert_eq!(ddb_act.spell_level, Some(2));
        assert_eq!(ddb_act.activation, "Bonus Action");
        assert_eq!(ddb_act.save_ability.as_deref(), Some("dex"));
        assert!(ddb_act.save_half_on_success);
        assert_eq!(ddb_act.uses_max, Some(3));
        assert_eq!(ddb_act.uses_remaining, Some(3));
        assert_eq!(ddb_act.recharge.as_deref(), Some("Daily"));
        assert_eq!(ddb_act.upcast_scaling.len(), 1);
        assert_eq!(ddb_act.upcast_scaling[0].formula.as_deref(), Some("1d6"));

        // 3. spell_misc_bonus flows into baked DDB spell attack_bonus and save_dc.
        let payload = json!({
            "data": {
                "name": "Kestrel",
                "stats": [
                    { "id": 1, "value": 10 },
                    { "id": 2, "value": 10 },
                    { "id": 3, "value": 10 },
                    { "id": 4, "value": 16 },
                    { "id": 5, "value": 10 },
                    { "id": 6, "value": 10 }
                ],
                "classes": [{ "id": 1, "level": 1, "definition": { "name": "Mage", "spellCastingAbilityId": 4 } }],
                "modifiers": {
                    "item": [{
                        "type": "bonus",
                        "subType": "spell-attacks",
                        "value": 2,
                        "isGranted": true
                    }]
                },
                "classSpells": [{
                    "characterClassId": 1,
                    "spells": [
                        {
                            "id": 101,
                            "definition": {
                                "id": 101,
                                "name": "Spark Bolt",
                                "level": 1,
                                "requiresAttackRoll": true,
                                "attackType": 2
                            }
                        },
                        {
                            "id": 102,
                            "definition": {
                                "id": 102,
                                "name": "Frost Burst",
                                "level": 1,
                                "requiresSavingThrow": true,
                                "saveDcAbilityId": 2
                            }
                        }
                    ]
                }]
            }
        });
        let parsed = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        let sheet: Map<String, Value> = serde_json::from_str(&parsed.character.sheet_json).unwrap();
        let spells = parse_action_array(sheet.get("sheet_spells"));
        let spark = spells.iter().find(|s| s.name == "Spark Bolt").unwrap();
        let frost = spells.iter().find(|s| s.name == "Frost Burst").unwrap();
        assert_eq!(spark.attack_bonus, Some(7)); // prof +2, int +3, misc +2
        assert_eq!(frost.save_dc, Some(15)); // 8 + prof +2 + int +3 + misc +2
    }

    #[test]
    fn ddb_item_weapon_and_wand_bonuses_toggle_dynamically_on_equip() {
        let payload = json!({
            "data": {
                "name": "Kestrel",
                "stats": [
                    { "id": 1, "value": 16 },
                    { "id": 2, "value": 10 },
                    { "id": 3, "value": 10 },
                    { "id": 4, "value": 16 },
                    { "id": 5, "value": 10 },
                    { "id": 6, "value": 10 }
                ],
                "classes": [{ "id": 1, "level": 5, "definition": { "name": "Mage", "spellCastingAbilityId": 4 } }],
                "inventory": [
                    {
                        "id": 5001,
                        "quantity": 1,
                        "equipped": true,
                        "isAttuned": false,
                        "definition": {
                            "id": 7001,
                            "name": "Frost Blade",
                            "filterType": "Weapon",
                            "type": "Longsword",
                            "attackType": 1,
                            "range": 5,
                            "damage": { "diceCount": 1, "diceValue": 8 },
                            "damageType": "Slashing",
                            "canAttune": false,
                            "properties": []
                        }
                    },
                    {
                        "id": 5002,
                        "quantity": 1,
                        "equipped": true,
                        "isAttuned": true,
                        "definition": {
                            "id": 7002,
                            "name": "Ember Wand",
                            "filterType": "Wand",
                            "type": "Wand",
                            "canAttune": true
                        }
                    }
                ],
                "modifiers": {
                    "item": [
                        {
                            "type": "bonus",
                            "subType": "magic",
                            "value": 2,
                            "componentId": 7001,
                            "isGranted": true
                        },
                        {
                            "type": "bonus",
                            "subType": "spell-attacks",
                            "value": 1,
                            "componentId": 7002,
                            "isGranted": true
                        },
                        {
                            "type": "bonus",
                            "subType": "spell-save-dc",
                            "value": 1,
                            "componentId": 7002,
                            "isGranted": true
                        }
                    ]
                },
                "classSpells": [{
                    "characterClassId": 1,
                    "spells": [
                        {
                            "id": 201,
                            "definition": {
                                "id": 201,
                                "name": "Spark Bolt",
                                "level": 1,
                                "requiresAttackRoll": true,
                                "attackType": 2
                            }
                        },
                        {
                            "id": 202,
                            "definition": {
                                "id": 202,
                                "name": "Frost Burst",
                                "level": 1,
                                "requiresSavingThrow": true,
                                "saveDcAbilityId": 2
                            }
                        }
                    ]
                }]
            }
        });
        let parsed = parse_dndbeyond_json(payload.to_string().as_bytes()).unwrap();
        let pack = parsed.character.compile_pack().unwrap();
        let mut sheet = pack.parse_sheet(&parsed.character.sheet_json);
        assert_eq!(sheet.get("spell_misc_bonus").and_then(Value::as_i64).unwrap_or(0), 0);

        let inv = crate::inventory::extract_inventory(&parsed.character.sheet_json);
        let blade_item = inv.iter().find(|i| i.name == "Frost Blade").unwrap();
        assert_eq!(blade_item.bonuses.attack, 2);
        assert_eq!(blade_item.bonuses.damage, 2);
        let wand_item = inv.iter().find(|i| i.name == "Ember Wand").unwrap();
        assert_eq!(wand_item.bonuses.spell_attack, 1);
        assert_eq!(wand_item.bonuses.spell_save_dc, 1);

        let derived_on = pack.evaluate_derived(&sheet).unwrap();
        assert_eq!(derived_on.get("spell_attack_bonus"), Some(&7)); // INT +3 + PB +3 + Wand +1
        assert_eq!(derived_on.get("spell_save_dc"), Some(&15)); // 8 + INT +3 + PB +3 + Wand +1
        let acts_on = crate::combat::extract_actor_actions(&sheet, &Map::new());
        let blade_on = acts_on.iter().find(|a| a.name == "Frost Blade").unwrap();
        assert_eq!(blade_on.attack_bonus, Some(8)); // STR +3 + PB +3 + Blade +2
        assert_eq!(blade_on.damage_parts[0].formula, "1d8+5"); // STR +3 + Blade +2
        let spark_on = acts_on.iter().find(|a| a.name == "Spark Bolt").unwrap();
        assert_eq!(spark_on.attack_bonus, Some(7)); // baked 6 + Wand +1
        let frost_on = acts_on.iter().find(|a| a.name == "Frost Burst").unwrap();
        assert_eq!(frost_on.save_dc, Some(15)); // baked 14 + Wand +1

        // Unequip both items: weapon +2/+2 and wand +1/+1 revert cleanly.
        for item in sheet.get_mut("sheet_inventory").and_then(Value::as_array_mut).unwrap() {
            item["equipped"] = json!(false);
        }
        let derived_off = pack.evaluate_derived(&sheet).unwrap();
        assert_eq!(derived_off.get("spell_attack_bonus"), Some(&6));
        assert_eq!(derived_off.get("spell_save_dc"), Some(&14));
        let acts_off = crate::combat::extract_actor_actions(&sheet, &Map::new());
        let blade_off = acts_off.iter().find(|a| a.name == "Frost Blade").unwrap();
        assert_eq!(blade_off.attack_bonus, Some(6));
        assert_eq!(blade_off.damage_parts[0].formula, "1d8+3");
        let spark_off = acts_off.iter().find(|a| a.name == "Spark Bolt").unwrap();
        assert_eq!(spark_off.attack_bonus, Some(6));
        let frost_off = acts_off.iter().find(|a| a.name == "Frost Burst").unwrap();
        assert_eq!(frost_off.save_dc, Some(14));
    }
}
