use crate::character_vault::{DndBeyondSource, LocalCharacter};
use crate::combat::{DamagePartSpec, SheetAction, DAMAGE_TYPES};
use crate::inventory::{CurrencyWallet, InventoryItem};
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

    // Hit Points
    let mut hp_per_level_mod = 0_i64;
    let mut hp_flat_mod = 0_i64;
    for m in &active_mods {
        if m.mod_type == "bonus" && m.sub_type == "hit-points-per-level" {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            hp_per_level_mod += m.value.unwrap_or(1);
        } else if m.mod_type == "bonus" && m.sub_type == "hit-points" {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            hp_flat_mod += m.value.unwrap_or(0);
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
    let (base_ac, shield_equipped, shield_bonus) =
        estimate_ac_and_shield(data_obj, &active_mods, dex_mod, &mut handled_mods, &mut warnings);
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
                speed_bonus += m.value.unwrap_or(0);
            } else if m.mod_type == "set" {
                handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                if let Some(v) = m.value {
                    speed_set = Some(speed_set.map_or(v, |prev| prev.max(v)));
                }
            }
        }
    }
    let effective_speed = speed_set
        .map_or(base_speed + speed_bonus, |s| s.max(base_speed) + speed_bonus)
        .clamp(0, 200);
    sheet.insert(String::from("speed"), Value::from(effective_speed));

    // Initiative misc bonus
    let mut init_misc = 0_i64;
    for m in &active_mods {
        if m.mod_type == "bonus" && m.sub_type == "initiative" {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            init_misc += m.value.unwrap_or(0);
        }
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

    // Saving throws
    for ab in ABILITIES {
        let mut has_save = false;
        for m in &active_mods {
            if m.mod_type == "proficiency" && matches_save_slug(m, ab) {
                handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                has_save = true;
            }
        }
        sheet.insert(ab.save_field.to_string(), Value::from(has_save));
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
    let (origin_feats, general_feats) = extract_feat_names(data_obj);
    let equipment_names = extract_notable_equipment_names(data_obj);
    let all_notes = join_non_empty_lists(&[&origin_feats, &general_feats, &equipment_names]);

    sheet.insert(String::from("background"), Value::from(background_name));
    if detected_edition == "2024" {
        sheet.insert(String::from("species"), Value::from(race_name));
        sheet.insert(
            String::from("origin_feat"),
            Value::from(origin_feats.join(", ")),
        );
        sheet.insert(String::from("heroic_inspiration"), Value::from(inspiration));
        sheet.insert(String::from("general_feats"), Value::from(all_notes));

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
        sheet.insert(String::from("feats_notes"), Value::from(all_notes));
    }

    // Structured v0.4 sheet data: currency, defenses, inventory, attacks, spells, and features.
    let prof_bonus = 2 + ((level.max(1) - 1) / 4);
    let mut ability_mods = [0_i64; 6];
    for (idx, score) in ability_scores.iter().enumerate() {
        ability_mods[idx] = ability_mod(*score);
    }

    let (item_def_defenses, item_magic_bonuses) = extract_item_grants(data_obj, &mut handled_mods);
    extract_character_defenses(data_obj, &mut sheet, &mut handled_mods);
    extract_currency(data_obj, &mut sheet);

    let (inventory_items, mut sheet_attacks) = extract_inventory_and_weapons(
        data_obj,
        &active_mods,
        &item_def_defenses,
        &item_magic_bonuses,
        &ability_mods,
        prof_bonus,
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

    let sheet_spells = extract_spells(data_obj, &ability_mods, prof_bonus);
    extract_actions_and_traits(data_obj, &ability_mods, prof_bonus, &mut sheet_features);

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
        if is_modifier_noise(&m.mod_type) {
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
        let combined = join_non_empty_slices(&[
            existing
                .get("origin_feat")
                .and_then(Value::as_str)
                .unwrap_or(""),
            existing
                .get("general_feats")
                .and_then(Value::as_str)
                .unwrap_or(""),
        ]);
        if !combined.is_empty()
            && merged
                .get("feats_notes")
                .and_then(Value::as_str)
                .is_none_or(|s| s.trim().is_empty())
        {
            merged.insert(String::from("feats_notes"), Value::from(combined));
        }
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
    friendly_subtype: Option<String>,
    friendly_slug: Option<String>,
}

impl RawModifier {
    fn matches_slug(&self, slug: &str) -> bool {
        self.sub_type == slug || self.friendly_slug.as_deref() == Some(slug)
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
            out.push(RawModifier {
                mod_type,
                sub_type,
                value,
                friendly_subtype,
                friendly_slug,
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
    if def.get("isLegacy").and_then(Value::as_bool) == Some(false) {
        return true;
    }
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
    dex_mod: i64,
    handled_mods: &mut HashSet<(String, String)>,
    warnings: &mut WarningCollector,
) -> (i64, bool, i64) {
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

    for m in mods {
        if m.sub_type == "armor-class" {
            match m.mod_type.as_str() {
                "bonus" => {
                    handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                    ac_mod_bonus += m.value.unwrap_or(0);
                }
                "set" => {
                    handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
                    if let Some(v) = m.value {
                        custom_ac_set = Some(custom_ac_set.map_or(v, |prev| prev.max(v)));
                    }
                }
                _ => {}
            }
        } else if m.sub_type == "unarmored-armor-class" && m.mod_type == "bonus" {
            handled_mods.insert((m.mod_type.clone(), m.sub_type.clone()));
            unarmored_bonus += m.value.unwrap_or(0);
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
        if ac_mod_bonus != 0 || value_bonus != 0 {
            warnings.push("Custom AC modifiers applied; verify final AC in sheet.");
        }
        armor_ac + ac_mod_bonus + value_bonus
    } else if let Some(set_ac) = custom_ac_set {
        warnings.push("AC uses a 'set armor-class' modifier; verify final AC in sheet.");
        set_ac + ac_mod_bonus + value_bonus
    } else {
        if unarmored_bonus != 0 || ac_mod_bonus != 0 || value_bonus != 0 {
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

fn extract_notable_equipment_names(data: &Map<String, Value>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(items) = data.get("inventory").and_then(Value::as_array) else {
        return out;
    };
    for item in items {
        if item.get("equipped").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        if let Some(name) = item
            .pointer("/definition/name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.push(name.to_string());
            if out.len() >= 12 {
                break;
            }
        }
    }
    out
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

fn join_non_empty_lists(groups: &[&[String]]) -> String {
    let mut items = Vec::new();
    for group in groups {
        for item in *group {
            let trimmed = item.trim();
            if !trimmed.is_empty() {
                items.push(trimmed);
            }
        }
    }
    items.join(", ")
}

fn join_non_empty_slices(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn is_modifier_noise(mod_type: &str) -> bool {
    matches!(
        mod_type,
        "language" | "sense" | "resistance" | "immunity" | "vulnerability" | "size"
    )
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

fn format_activation(act_obj: Option<&Map<String, Value>>) -> String {
    let Some(obj) = act_obj else {
        return String::from("Action");
    };
    let time = obj
        .get("activationTime")
        .and_then(Value::as_i64)
        .unwrap_or(1)
        .max(1);
    match obj.get("activationType").and_then(Value::as_i64) {
        Some(1) => String::from("Action"),
        Some(2) => String::from("No Action"),
        Some(3) => String::from("Bonus Action"),
        Some(4) => String::from("Reaction"),
        Some(5) => format!("{time}s"),
        Some(6) => {
            if time == 1 {
                String::from("1 Minute")
            } else {
                format!("{time} Minutes")
            }
        }
        Some(7) => {
            if time == 1 {
                String::from("1 Hour")
            } else {
                format!("{time} Hours")
            }
        }
        Some(8) => String::from("Special"),
        _ => String::from("Action"),
    }
}

fn format_reset_type(reset_type: Option<i64>) -> Option<String> {
    match reset_type {
        Some(1) => Some(String::from("Short Rest")),
        Some(2) => Some(String::from("Long Rest")),
        Some(3) => Some(String::from("Dawn")),
        _ => None,
    }
}

type ItemDefenseMap = HashMap<i64, (Vec<String>, Vec<String>)>;

fn extract_item_grants(
    data: &Map<String, Value>,
    handled_mods: &mut HashSet<(String, String)>,
) -> (ItemDefenseMap, HashMap<i64, i64>) {
    let mut defenses: ItemDefenseMap = HashMap::new();
    let mut magic_bonuses: HashMap<i64, i64> = HashMap::new();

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
                let entry = magic_bonuses.entry(comp_id).or_insert(0);
                *entry = (*entry).max(v);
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

    (defenses, magic_bonuses)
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
    item_def_defenses: &ItemDefenseMap,
    item_magic_bonuses: &HashMap<i64, i64>,
    ability_mods: &[i64; 6],
    prof_bonus: i64,
    handled_mods: &mut HashSet<(String, String)>,
) -> (Vec<InventoryItem>, Vec<SheetAction>) {
    let mut inv_items = Vec::new();
    let mut weapon_attacks = Vec::new();
    let Some(raw_items) = data.get("inventory").and_then(Value::as_array) else {
        return (inv_items, weapon_attacks);
    };

    let str_mod = ability_mods[0];
    let dex_mod = ability_mods[1];
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut used_atk_ids: HashSet<String> = HashSet::new();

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
            .and_then(|id| item_def_defenses.get(&id))
            .cloned()
            .unwrap_or_default();
        let description = extract_clean_description(def);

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
            description: description.clone(),
            compendium_ref: None,
        });

        let filter_is_weapon = category.eq_ignore_ascii_case("weapon");
        let dmg_obj = def.get("damage").and_then(Value::as_object);
        let base_formula = dmg_obj.and_then(format_dndbeyond_dice);
        if filter_is_weapon || base_formula.is_some() {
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
            let magic_bonus = def_id
                .and_then(|id| item_magic_bonuses.get(&id).copied())
                .unwrap_or(0);
            let prof = if item_is_weapon_proficient(def, name, active_mods, handled_mods) {
                prof_bonus
            } else {
                0
            };
            let attack_bonus = (ab_mod + prof + magic_bonus) as i32;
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
                let total_dmg_bonus = ab_mod + magic_bonus;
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
                uses_max: None,
                uses_remaining: None,
                recharge: None,
                description,
                source_array_key: Some(String::from("sheet_attacks")),
            };
            action.normalize_resolution();
            weapon_attacks.push(action);
        }
    }

    (inv_items, weapon_attacks)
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

fn parse_spell_entry(
    entry: &Value,
    ability_mods: &[i64; 6],
    default_cast_mod: i64,
    prof_bonus: i64,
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
        (Some((prof_bonus + cast_mod) as i32), Some(kind))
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
        Some((8 + prof_bonus + cast_mod) as i32)
    } else {
        None
    };
    let lower_desc = description.to_ascii_lowercase();
    let save_half_on_success = lower_desc.contains("half as much damage")
        || lower_desc.contains("half damage");

    let mut damage_parts = Vec::new();
    let mut healing_formula: Option<String> = None;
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
                damage_parts.push(DamagePartSpec {
                    formula,
                    damage_type: dtype,
                });
            } else if mtype == "bonus" && sub == "hit-points" && healing_formula.is_none() {
                healing_formula = Some(formula);
            }
        }
    }

    let base_spell_id = extract_json_id(obj, "id")
        .or_else(|| extract_json_id(def, "id"))
        .map(|id| format!("ddb_spell_{id}"))
        .unwrap_or_else(|| format!("ddb_spell_{}_{idx}", normalize_slug(name)));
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
        uses_max: None,
        uses_remaining: None,
        recharge: None,
        description,
        source_array_key: Some(String::from("sheet_spells")),
    };
    action.normalize_resolution();
    Some((level, action))
}

fn extract_spells(
    data: &Map<String, Value>,
    ability_mods: &[i64; 6],
    prof_bonus: i64,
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
            parse_spell_entry(entry, ability_mods, cast_mod, prof_bonus, idx)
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
                    activation: format_activation(
                        obj.get("activation").and_then(Value::as_object).or(Some(obj)),
                    ),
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
}
