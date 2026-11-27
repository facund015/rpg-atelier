use crate::character_vault::LocalCharacter;
use crate::system_pack::{assemble_pack, PackError, PackSelection, DEFAULT_SYSTEM_ID};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

pub const DNDBEYOND_SERVICE_HOST: &str = "character-service.dndbeyond.com";
pub const DNDBEYOND_ENDPOINT_PREFIX: &str =
    "https://character-service.dndbeyond.com/character/v5/character/";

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
            url: format!("{DNDBEYOND_ENDPOINT_PREFIX}{character_id}?includeCustomItems=true"),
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
            _ => {
                return Err(DndBeyondImportError::InvalidTarget(String::from(
                    "expected a dndbeyond.com/characters/<id> URL",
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
        url: format!("{DNDBEYOND_ENDPOINT_PREFIX}{character_id}?includeCustomItems=true"),
    })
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
        created_at: 0,
        updated_at: 0,
    };

    Ok(ImportResult {
        character,
        detected_edition,
        warnings: warnings.into_vec(),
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
    for (k, v) in &existing {
        if merged.contains_key(k) {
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
}
