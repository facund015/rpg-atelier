use rhai::{Dynamic, Engine, Map, Scope, AST};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use thiserror::Error;

pub const DEFAULT_SYSTEM_ID: &str = "dnd5e";
pub const CORTEX_SYSTEM_ID: &str = "cortex";
pub const PATHFINDER_SYSTEM_ID: &str = "pathfinder";
const MAX_SCRIPT_OPERATIONS: u64 = 50_000;

const DND5E_MANIFEST_JSON: &str = include_str!("packs/dnd5e.json");
const DND5E_SCRIPT_RHAI: &str = include_str!("packs/dnd5e.rhai");
const CORTEX_MANIFEST_JSON: &str = include_str!("packs/cortex.json");
const CORTEX_SCRIPT_RHAI: &str = include_str!("packs/cortex.rhai");
const PATHFINDER_MANIFEST_JSON: &str = include_str!("packs/pathfinder.json");
const PATHFINDER_SCRIPT_RHAI: &str = include_str!("packs/pathfinder.rhai");

#[derive(Debug, Error)]
pub enum PackError {
    #[error("invalid pack manifest: {0}")]
    Manifest(#[from] serde_json::Error),
    #[error("script compile error: {0}")]
    ScriptCompile(String),
    #[error("script runtime error: {0}")]
    ScriptRuntime(String),
    #[error("unknown system pack '{0}'")]
    UnknownSystem(String),
    #[error("invalid system pack setup: {0}")]
    InvalidSetup(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DerivedValue {
    Int(i64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollModeDef {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneDefaults {
    pub grid_kind: String,
    pub grid_size: f32,
    pub unit_per_cell: f32,
    pub unit_label: String,
}

fn default_scene_defaults() -> SceneDefaults {
    SceneDefaults {
        grid_kind: String::from("square"),
        grid_size: 64.0,
        unit_per_cell: 5.0,
        unit_label: String::from("ft"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceOption {
    pub id: String,
    pub label: String,
}

fn default_one() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitListItem {
    pub name: String,
    #[serde(default)]
    pub die: u32,
    #[serde(default = "default_one")]
    pub count: u32,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FieldKind {
    Int {
        #[serde(default)]
        min: i64,
        #[serde(default = "default_int_max")]
        max: i64,
        #[serde(default)]
        default: i64,
    },
    Bool {
        #[serde(default)]
        default: bool,
    },
    Text {
        #[serde(default)]
        default: String,
    },
    Die {
        #[serde(default = "default_die_options")]
        options: Vec<u32>,
        #[serde(default = "default_die_sides")]
        default: u32,
    },
    Choice {
        options: Vec<ChoiceOption>,
        #[serde(default)]
        default: String,
    },
    TraitList {
        #[serde(default = "default_die_options")]
        die_options: Vec<u32>,
        #[serde(default)]
        default_die: u32,
        #[serde(default)]
        pool_toggle: bool,
        #[serde(default)]
        has_count: bool,
        #[serde(default)]
        has_note: bool,
        #[serde(default)]
        default_items: Vec<TraitListItem>,
    },
    DerivedInt,
    DerivedText,
}

fn default_int_max() -> i64 {
    999
}

fn default_die_options() -> Vec<u32> {
    vec![4, 6, 8, 10, 12]
}

fn default_die_sides() -> u32 {
    6
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackField {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derived_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_toggle_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_toggle_default: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pips: bool,
    #[serde(flatten)]
    pub kind: FieldKind,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSection {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_group: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub gm_only: bool,
    pub fields: Vec<PackField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollAction {
    pub id: String,
    pub label: String,
    pub group: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub gm_only: bool,
}

pub type PackSelection = HashMap<String, Vec<String>>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum OptionSelection {
    Single,
    Multi {
        #[serde(default)]
        min: usize,
        #[serde(default)]
        max: Option<usize>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupCondition {
    pub group: String,
    pub option: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackOptionDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub sections: Vec<PackSection>,
    #[serde(default)]
    pub roll_modes: Vec<RollModeDef>,
    #[serde(default)]
    pub replace_roll_modes: bool,
    #[serde(default)]
    pub exclude_roll_mode_ids: Vec<String>,
    #[serde(default)]
    pub roll_actions: Vec<RollAction>,
    #[serde(default)]
    pub config: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackOptionGroup {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub selection: OptionSelection,
    #[serde(default)]
    pub when_selected: Option<SetupCondition>,
    pub options: Vec<PackOptionDef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSetupPreset {
    pub id: String,
    pub label: String,
    pub selection: PackSelection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackSetupSpec {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<PackSetupPreset>,
    pub groups: Vec<PackOptionGroup>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default = "default_scene_defaults")]
    pub scene_defaults: SceneDefaults,
    #[serde(default)]
    pub roll_modes: Vec<RollModeDef>,
    pub sections: Vec<PackSection>,
    pub roll_actions: Vec<RollAction>,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub config: serde_json::Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<PackSetupSpec>,
}

/// System-agnostic pack runtime combining a declarative manifest with sandboxed Rhai rules.
pub struct SystemPack {
    pub manifest: PackManifest,
    engine: Engine,
    ast: AST,
    default_sheet_template: serde_json::Map<String, Value>,
    rhai_config: Dynamic,
    rhai_fields: Dynamic,
}

impl std::fmt::Debug for SystemPack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemPack")
            .field("id", &self.manifest.id)
            .field("version", &self.manifest.version)
            .finish()
    }
}

fn build_default_sheet_template(manifest: &PackManifest) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    for section in &manifest.sections {
        for field in &section.fields {
            match &field.kind {
                FieldKind::Int { default, .. } => {
                    out.insert(field.id.clone(), Value::from(*default));
                }
                FieldKind::Bool { default } => {
                    out.insert(field.id.clone(), Value::from(*default));
                }
                FieldKind::Text { default } => {
                    out.insert(field.id.clone(), Value::from(default.clone()));
                }
                FieldKind::Die { default, .. } => {
                    out.insert(field.id.clone(), Value::from(*default));
                }
                FieldKind::Choice { default, .. } => {
                    out.insert(field.id.clone(), Value::from(default.clone()));
                }
                FieldKind::TraitList { default_items, .. } => {
                    let val = serde_json::to_value(default_items)
                        .unwrap_or_else(|_| Value::Array(Vec::new()));
                    out.insert(field.id.clone(), val);
                }
                FieldKind::DerivedInt | FieldKind::DerivedText => {}
            }
            if let Some(toggle_id) = &field.pool_toggle_id {
                out.insert(
                    toggle_id.clone(),
                    Value::from(field.pool_toggle_default.unwrap_or(false)),
                );
            }
        }
    }
    out
}

fn build_rhai_fields_metadata(manifest: &PackManifest) -> Dynamic {
    let mut fields_arr: Vec<Dynamic> = Vec::new();
    for section in &manifest.sections {
        let group = section.pool_group.as_deref().unwrap_or("");
        for field in &section.fields {
            let kind_str = match field.kind {
                FieldKind::Int { .. } => "int",
                FieldKind::Bool { .. } => "bool",
                FieldKind::Text { .. } => "text",
                FieldKind::Die { .. } => "die",
                FieldKind::Choice { .. } => "choice",
                FieldKind::TraitList { .. } => "trait_list",
                FieldKind::DerivedInt => "derived_int",
                FieldKind::DerivedText => "derived_text",
            };
            let mut fm = Map::new();
            fm.insert("id".into(), Dynamic::from(field.id.clone()));
            fm.insert("section".into(), Dynamic::from(section.id.clone()));
            fm.insert("pool_group".into(), Dynamic::from(group.to_string()));
            fm.insert("kind".into(), Dynamic::from(kind_str.to_string()));
            fm.insert(
                "pool_toggle_id".into(),
                Dynamic::from(field.pool_toggle_id.as_deref().unwrap_or("").to_string()),
            );
            fields_arr.push(Dynamic::from_map(fm));
        }
    }
    Dynamic::from_array(fields_arr)
}

impl SystemPack {
    pub fn compile(manifest_json: &str, script_src: &str) -> Result<Self, PackError> {
        let manifest: PackManifest = serde_json::from_str(manifest_json)?;
        let mut engine = Engine::new();
        engine.set_max_operations(MAX_SCRIPT_OPERATIONS);
        engine.set_max_expr_depths(32, 16);
        let ast = engine
            .compile(script_src)
            .map_err(|e| PackError::ScriptCompile(e.to_string()))?;
        let default_sheet_template = build_default_sheet_template(&manifest);
        let rhai_config = json_value_to_rhai(&Value::Object(manifest.config.clone()));
        let rhai_fields = build_rhai_fields_metadata(&manifest);
        Ok(Self {
            manifest,
            engine,
            ast,
            default_sheet_template,
            rhai_config,
            rhai_fields,
        })
    }

    pub fn default_roll_mode_id(&self) -> String {
        self.manifest
            .roll_modes
            .first()
            .map(|m| m.id.clone())
            .unwrap_or_default()
    }

    pub fn roll_mode_label<'a>(&'a self, mode_id: &'a str) -> &'a str {
        self.manifest
            .roll_modes
            .iter()
            .find(|m| m.id == mode_id)
            .map(|m| m.label.as_str())
            .unwrap_or(mode_id)
    }

    pub fn default_sheet(&self) -> serde_json::Map<String, Value> {
        self.default_sheet_template.clone()
    }

    pub fn parse_sheet(&self, raw_json: &str) -> serde_json::Map<String, Value> {
        let mut map = self.default_sheet();
        if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(raw_json) {
            for (k, v) in obj {
                map.insert(k, v);
            }
        }
        map
    }

    fn build_rhai_sheet(&self, sheet: &serde_json::Map<String, Value>) -> Map {
        let mut out = json_value_to_rhai(&Value::Object(sheet.clone()))
            .try_cast::<Map>()
            .unwrap_or_default();

        out.insert("_config".into(), self.rhai_config.clone());
        out.insert("_fields".into(), self.rhai_fields.clone());
        out
    }

    pub fn evaluate_derived_values(
        &self,
        sheet: &serde_json::Map<String, Value>,
    ) -> Result<HashMap<String, DerivedValue>, PackError> {
        let rhai_sheet = self.build_rhai_sheet(sheet);
        let mut scope = Scope::new();
        let result: Map = self
            .engine
            .call_fn(&mut scope, &self.ast, "compute_derived", (rhai_sheet,))
            .map_err(|e| PackError::ScriptRuntime(e.to_string()))?;

        let mut derived = HashMap::new();
        for (k, v) in result {
            if let Ok(int_val) = v.as_int() {
                derived.insert(k.to_string(), DerivedValue::Int(int_val));
            } else if let Ok(str_val) = v.into_string() {
                derived.insert(k.to_string(), DerivedValue::Text(str_val));
            }
        }
        Ok(derived)
    }

    pub fn evaluate_derived(
        &self,
        sheet: &serde_json::Map<String, Value>,
    ) -> Result<HashMap<String, i64>, PackError> {
        let values = self.evaluate_derived_values(sheet)?;
        Ok(values
            .into_iter()
            .filter_map(|(k, v)| match v {
                DerivedValue::Int(n) => Some((k, n)),
                DerivedValue::Text(_) => None,
            })
            .collect())
    }

    pub fn build_roll_expression(
        &self,
        sheet: &serde_json::Map<String, Value>,
        action_id: &str,
        mode_id: &str,
    ) -> Result<String, PackError> {
        let rhai_sheet = self.build_rhai_sheet(sheet);
        let mut scope = Scope::new();
        let expr: String = self
            .engine
            .call_fn(
                &mut scope,
                &self.ast,
                "build_roll",
                (
                    rhai_sheet,
                    action_id.to_string(),
                    mode_id.to_string(),
                ),
            )
            .map_err(|e| PackError::ScriptRuntime(e.to_string()))?;
        Ok(expr)
    }

    pub fn action_label<'a>(&'a self, action_id: &'a str) -> &'a str {
        self.manifest
            .roll_actions
            .iter()
            .find(|a| a.id == action_id)
            .map(|a| a.label.as_str())
            .unwrap_or(action_id)
    }
}

pub fn builtin_systems() -> &'static [(&'static str, &'static str)] {
    &[
        (DEFAULT_SYSTEM_ID, "D&D 5e"),
        (CORTEX_SYSTEM_ID, "Cortex Prime"),
        (PATHFINDER_SYSTEM_ID, "Pathfinder 2e"),
    ]
}

pub fn builtin_pack_sources(system_id: &str) -> Result<(&'static str, &'static str), PackError> {
    match system_id.trim() {
        DEFAULT_SYSTEM_ID => Ok((DND5E_MANIFEST_JSON, DND5E_SCRIPT_RHAI)),
        CORTEX_SYSTEM_ID => Ok((CORTEX_MANIFEST_JSON, CORTEX_SCRIPT_RHAI)),
        PATHFINDER_SYSTEM_ID => Ok((PATHFINDER_MANIFEST_JSON, PATHFINDER_SCRIPT_RHAI)),
        other => Err(PackError::UnknownSystem(other.to_string())),
    }
}

pub fn builtin_pack_setup(system_id: &str) -> Result<Option<PackSetupSpec>, PackError> {
    let (manifest_json, _) = builtin_pack_sources(system_id)?;
    let manifest: PackManifest = serde_json::from_str(manifest_json)?;
    Ok(manifest.setup)
}

pub fn is_group_active(group: &PackOptionGroup, selection: &PackSelection) -> bool {
    let Some(cond) = &group.when_selected else {
        return true;
    };
    selection
        .get(&cond.group)
        .is_some_and(|picked| picked.iter().any(|id| id == &cond.option))
}

pub fn default_pack_selection(system_id: &str) -> Result<PackSelection, PackError> {
    let Some(spec) = builtin_pack_setup(system_id)? else {
        return Ok(HashMap::new());
    };
    let mut selection = HashMap::new();
    for group in spec.groups {
        let mut defaults: Vec<String> = group
            .options
            .iter()
            .filter(|o| o.default)
            .map(|o| o.id.clone())
            .collect();
        if matches!(group.selection, OptionSelection::Single) && defaults.is_empty() {
            if let Some(first) = group.options.first() {
                defaults.push(first.id.clone());
            }
        }
        selection.insert(group.id, defaults);
    }
    Ok(selection)
}

pub fn validate_pack_selection(
    spec: &PackSetupSpec,
    selection: &PackSelection,
) -> Result<(), PackError> {
    for group in &spec.groups {
        if !is_group_active(group, selection) {
            continue;
        }
        let picked = selection.get(&group.id).map(Vec::as_slice).unwrap_or(&[]);
        let mut seen = HashSet::new();
        for id in picked {
            if !group.options.iter().any(|o| &o.id == id) {
                return Err(PackError::InvalidSetup(format!(
                    "unknown option '{id}' in group '{}'",
                    group.id
                )));
            }
            if !seen.insert(id.as_str()) {
                return Err(PackError::InvalidSetup(format!(
                    "duplicate option '{id}' in group '{}'",
                    group.id
                )));
            }
        }
        match group.selection {
            OptionSelection::Single => {
                if picked.len() != 1 {
                    return Err(PackError::InvalidSetup(format!(
                        "group '{}' requires exactly 1 selection",
                        group.label
                    )));
                }
            }
            OptionSelection::Multi { min, max } => {
                if picked.len() < min {
                    return Err(PackError::InvalidSetup(format!(
                        "group '{}' requires at least {min} selection(s)",
                        group.label
                    )));
                }
                if let Some(limit) = max {
                    if picked.len() > limit {
                        return Err(PackError::InvalidSetup(format!(
                            "group '{}' allows at most {limit} selection(s)",
                            group.label
                        )));
                    }
                }
            }
        }
    }
    Ok(())
}

fn merge_section(sections: &mut Vec<PackSection>, incoming: PackSection) {
    if let Some(existing) = sections.iter_mut().find(|s| s.id == incoming.id) {
        if existing.pool_group.is_none() {
            existing.pool_group = incoming.pool_group;
        }
        for field in incoming.fields {
            if !existing.fields.iter().any(|f| f.id == field.id) {
                existing.fields.push(field);
            }
        }
    } else {
        sections.push(incoming);
    }
}

pub fn assemble_pack(
    system_id: &str,
    selection: &PackSelection,
) -> Result<(SystemPack, String, String), PackError> {
    let (base_manifest_json, script_src) = builtin_pack_sources(system_id)?;
    let mut manifest: PackManifest = serde_json::from_str(base_manifest_json)?;

    if let Some(spec) = manifest.setup.take() {
        validate_pack_selection(&spec, selection)?;
        let mut exclude_modes: Vec<String> = Vec::new();
        for group in &spec.groups {
            if !is_group_active(group, selection) {
                continue;
            }
            let picked = selection.get(&group.id).map(Vec::as_slice).unwrap_or(&[]);
            for opt in &group.options {
                if !picked.iter().any(|id| id == &opt.id) {
                    continue;
                }
                for (k, v) in &opt.config {
                    manifest.config.insert(k.clone(), v.clone());
                }
                for sec in &opt.sections {
                    merge_section(&mut manifest.sections, sec.clone());
                }
                if opt.replace_roll_modes {
                    manifest.roll_modes = opt.roll_modes.clone();
                } else {
                    for mode in &opt.roll_modes {
                        if !manifest.roll_modes.iter().any(|m| m.id == mode.id) {
                            manifest.roll_modes.push(mode.clone());
                        }
                    }
                }
                exclude_modes.extend(opt.exclude_roll_mode_ids.iter().cloned());
                for action in &opt.roll_actions {
                    if !manifest.roll_actions.iter().any(|a| a.id == action.id) {
                        manifest.roll_actions.push(action.clone());
                    }
                }
            }
        }
        if !exclude_modes.is_empty() {
            manifest
                .roll_modes
                .retain(|m| !exclude_modes.iter().any(|ex| ex == &m.id));
        }
    }

    let resolved_json = serde_json::to_string(&manifest)?;
    let pack = SystemPack::compile(&resolved_json, script_src)?;
    Ok((pack, resolved_json, script_src.to_string()))
}

pub fn builtin_pack(system_id: &str) -> Result<SystemPack, PackError> {
    let selection = default_pack_selection(system_id)?;
    let (pack, _, _) = assemble_pack(system_id, &selection)?;
    Ok(pack)
}

fn json_value_to_rhai(value: &Value) -> Dynamic {
    match value {
        Value::Null => Dynamic::UNIT,
        Value::Bool(b) => Dynamic::from(*b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Dynamic::from(i)
            } else if let Some(f) = n.as_f64() {
                Dynamic::from(f)
            } else {
                Dynamic::UNIT
            }
        }
        Value::String(s) => Dynamic::from(s.clone()),
        Value::Array(arr) => Dynamic::from_array(arr.iter().map(json_value_to_rhai).collect()),
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                out.insert(k.as_str().into(), json_value_to_rhai(v));
            }
            Dynamic::from_map(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dnd5e_pack_evaluates_derived_stats_and_advantage_rolls() {
        let pack = builtin_pack("dnd5e").unwrap();
        let mut sheet = pack.default_sheet();
        sheet.insert(String::from("level"), Value::from(5));
        sheet.insert(String::from("dex"), Value::from(16));
        sheet.insert(String::from("str"), Value::from(8));
        sheet.insert(String::from("prof_stealth"), Value::from(true));
        sheet.insert(String::from("prof_save_dex"), Value::from(true));

        let derived = pack.evaluate_derived(&sheet).unwrap();
        assert_eq!(derived.get("proficiency_bonus"), Some(&3));
        assert_eq!(derived.get("dex_mod"), Some(&3));
        assert_eq!(derived.get("str_mod"), Some(&-1));
        assert_eq!(derived.get("stealth_bonus"), Some(&6));
        assert_eq!(derived.get("save_dex_bonus"), Some(&6));

        assert_eq!(
            pack.build_roll_expression(&sheet, "skill_stealth", "normal")
                .unwrap(),
            "1d20+6"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "skill_stealth", "advantage")
                .unwrap(),
            "2d20kh1+6"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "check_str", "disadvantage")
                .unwrap(),
            "2d20kl1-1"
        );
        assert_eq!(pack.manifest.roll_modes.len(), 3);
        assert_eq!(pack.manifest.scene_defaults.unit_label, "ft");
        assert_eq!(
            pack.manifest
                .roll_actions
                .iter()
                .filter(|a| a.group == "Saving Throws")
                .count(),
            6
        );
        assert_eq!(
            pack.manifest
                .roll_actions
                .iter()
                .filter(|a| a.group == "Skills")
                .count(),
            18
        );
        for action in &pack.manifest.roll_actions {
            pack.build_roll_expression(&sheet, &action.id, "normal")
                .unwrap();
        }
    }

    #[test]
    fn dnd5e_edition_presets_assemble_validate_and_evaluate() {
        let setup = builtin_pack_setup("dnd5e").unwrap().expect("dnd5e setup");
        assert!(setup.presets.is_empty());
        assert_eq!(setup.groups[0].id, "edition");
        assert!(setup.groups[0].options.iter().any(|o| o.id == "2014"));
        assert!(setup.groups[0].options.iter().any(|o| o.id == "2024"));

        let default_sel = default_pack_selection("dnd5e").unwrap();
        assert_eq!(default_sel.get("edition"), Some(&vec![String::from("2014")]));

        let (pack_2014, json_2014, _) = assemble_pack("dnd5e", &default_sel).unwrap();
        assert_eq!(pack_2014.manifest.name, "D&D 5e");
        assert_eq!(pack_2014.manifest.setup, None);
        assert_eq!(
            pack_2014.manifest.config.get("edition"),
            Some(&Value::String(String::from("2014")))
        );
        let vitals = pack_2014
            .manifest
            .sections
            .iter()
            .find(|s| s.id == "vitals")
            .expect("vitals section");
        let ds_ok = vitals
            .fields
            .iter()
            .find(|f| f.id == "death_save_successes")
            .expect("death_save_successes");
        let ds_fail = vitals
            .fields
            .iter()
            .find(|f| f.id == "death_save_failures")
            .expect("death_save_failures");
        assert!(ds_ok.pips);
        assert!(ds_fail.pips);
        assert_eq!(ds_ok.label, "Death Saves");
        assert_eq!(ds_fail.label, "");
        let hd_max = vitals
            .fields
            .iter()
            .find(|f| f.id == "hit_dice_max")
            .expect("hit_dice_max");
        assert_eq!(hd_max.row.as_deref(), Some("hit_dice"));
        assert_eq!(hd_max.label, "/");
        assert_eq!(ds_ok.row.as_deref(), Some("death_saves"));
        assert_eq!(ds_fail.row.as_deref(), Some("death_saves"));
        assert!(!vitals
            .fields
            .iter()
            .any(|f| f.id == "effective_max_hp" || f.id == "effective_speed"));
        for standalone_id in ["surprised", "exhaustion", "status_summary"] {
            assert_eq!(
                vitals
                    .fields
                    .iter()
                    .find(|f| f.id == standalone_id)
                    .and_then(|f| f.row.as_deref()),
                None,
                "{standalone_id} should sit on its own row"
            );
        }
        let shield_field = vitals
            .fields
            .iter()
            .find(|f| f.id == "shield_equipped")
            .expect("shield_equipped");
        assert_eq!(shield_field.label, "🛡");
        assert_eq!(shield_field.row.as_deref(), Some("ac_shield"));

        let id_2014 = pack_2014
            .manifest
            .sections
            .iter()
            .find(|s| s.id == "identity")
            .expect("2014 identity section");
        assert_eq!(id_2014.label, "Character Identity");
        assert!(!id_2014.fields.iter().any(|f| f.id == "edition_label"));
        assert!(id_2014.fields.iter().any(|f| f.id == "race"));
        assert!(id_2014.fields.iter().any(|f| f.id == "inspiration"));
        let mut sheet_2014 = pack_2014.default_sheet();
        let derived_2014 = pack_2014.evaluate_derived_values(&sheet_2014).unwrap();
        assert_eq!(
            derived_2014.get("edition_label"),
            Some(&DerivedValue::Text(String::from("D&D 5e (2014)")))
        );

        // 2014 mechanics: shared expertise, Jack of All Trades, shield AC, spell DC, exhaustion tiers, inspiration, surprise.
        sheet_2014.insert(String::from("level"), Value::from(5));
        sheet_2014.insert(String::from("ac"), Value::from(14));
        sheet_2014.insert(String::from("shield_equipped"), Value::from(true));
        sheet_2014.insert(String::from("shield_bonus"), Value::from(2));
        sheet_2014.insert(String::from("max_hp"), Value::from(40));
        sheet_2014.insert(String::from("hp"), Value::from(40));
        sheet_2014.insert(String::from("speed"), Value::from(30));
        sheet_2014.insert(String::from("str"), Value::from(10));
        sheet_2014.insert(String::from("dex"), Value::from(16));
        sheet_2014.insert(String::from("con"), Value::from(14));
        sheet_2014.insert(String::from("wis"), Value::from(12));
        sheet_2014.insert(String::from("prof_stealth"), Value::from(true));
        sheet_2014.insert(String::from("exp_stealth"), Value::from(true));
        sheet_2014.insert(String::from("jack_of_all_trades"), Value::from(true));
        sheet_2014.insert(String::from("melee_finesse"), Value::from(true));
        sheet_2014.insert(String::from("spellcasting_ability"), Value::from("wis"));
        sheet_2014.insert(String::from("hit_die_size"), Value::from(10));
        sheet_2014.insert(String::from("surprised"), Value::from(true));

        let base_2014 = pack_2014.evaluate_derived_values(&sheet_2014).unwrap();
        assert_eq!(base_2014.get("effective_ac"), Some(&DerivedValue::Int(16)));
        assert_eq!(base_2014.get("stealth_bonus"), Some(&DerivedValue::Int(9))); // +3 DEX + 2*3 PB
        assert_eq!(base_2014.get("athletics_bonus"), Some(&DerivedValue::Int(1))); // +0 STR + floor(3/2) JOAT
        assert_eq!(base_2014.get("initiative_bonus"), Some(&DerivedValue::Int(4))); // +3 DEX + 1 JOAT
        assert_eq!(pack_2014.manifest.version, "0.4.0");
        assert_eq!(
            base_2014.get("spell_slots_summary"),
            Some(&DerivedValue::Text(String::from("None")))
        );
        sheet_2014.insert(String::from("spell_slot_1_max"), Value::from(4));
        sheet_2014.insert(String::from("spell_slot_1_used"), Value::from(1));
        sheet_2014.insert(String::from("spell_slot_2_max"), Value::from(2));
        sheet_2014.insert(String::from("spell_slot_2_used"), Value::from(0));
        sheet_2014.insert(String::from("pact_slot_level"), Value::from(3));
        sheet_2014.insert(String::from("pact_slot_max"), Value::from(2));
        sheet_2014.insert(String::from("pact_slot_used"), Value::from(1));
        let slots_derived = pack_2014.evaluate_derived_values(&sheet_2014).unwrap();
        assert_eq!(
            slots_derived.get("spell_slots_summary"),
            Some(&DerivedValue::Text(String::from("L1 3/4 | L2 2/2 | Pact (L3) 1/2")))
        );
        assert_eq!(base_2014.get("melee_attack_bonus"), Some(&DerivedValue::Int(6))); // finesse +3 + 3 PB
        assert_eq!(base_2014.get("spell_attack_bonus"), Some(&DerivedValue::Int(4))); // +1 WIS + 3 PB
        assert_eq!(base_2014.get("spell_save_dc"), Some(&DerivedValue::Int(12))); // 8 + 3 PB + 1 WIS
        assert_eq!(
            pack_2014
                .build_roll_expression(&sheet_2014, "hit_die_recovery", "normal")
                .unwrap(),
            "1d10+2"
        );
        // 2014 surprised does not impose initiative disadvantage.
        assert_eq!(
            pack_2014
                .build_roll_expression(&sheet_2014, "initiative", "normal")
                .unwrap(),
            "1d20+4"
        );

        // 2014 Exhaustion Lv1 -> checks/skills/initiative Disadv & -5 Passive Perception (numeric bonus unchanged).
        sheet_2014.insert(String::from("exhaustion"), Value::from(1));
        let ex1_2014 = pack_2014.evaluate_derived(&sheet_2014).unwrap();
        assert_eq!(ex1_2014.get("perception_bonus"), Some(&2)); // +1 WIS + 1 JOAT
        assert_eq!(ex1_2014.get("passive_perception"), Some(&7)); // 10 + 2 - 5
        assert_eq!(ex1_2014.get("effective_speed"), Some(&30));
        assert_eq!(
            pack_2014
                .build_roll_expression(&sheet_2014, "skill_stealth", "normal")
                .unwrap(),
            "2d20kl1+9"
        );
        assert_eq!(
            pack_2014
                .build_roll_expression(&sheet_2014, "melee_attack", "normal")
                .unwrap(),
            "1d20+6"
        );
        // 2014 Inspiration cancels Disadv back to normal on checks and grants Adv when not exhausted.
        sheet_2014.insert(String::from("inspiration"), Value::from(true));
        assert_eq!(
            pack_2014
                .build_roll_expression(&sheet_2014, "skill_stealth", "normal")
                .unwrap(),
            "1d20+9"
        );
        assert_eq!(
            pack_2014
                .build_roll_expression(&sheet_2014, "save_dex", "normal")
                .unwrap(),
            "2d20kh1+3"
        );
        sheet_2014.insert(String::from("inspiration"), Value::from(false));

        // 2014 Exhaustion Lv2 halves speed; Lv3 adds Disadv to saves/attacks; Lv4 halves max HP.
        sheet_2014.insert(String::from("exhaustion"), Value::from(2));
        assert_eq!(
            pack_2014.evaluate_derived(&sheet_2014).unwrap().get("effective_speed"),
            Some(&15)
        );
        sheet_2014.insert(String::from("exhaustion"), Value::from(3));
        assert_eq!(
            pack_2014
                .build_roll_expression(&sheet_2014, "melee_attack", "normal")
                .unwrap(),
            "2d20kl1+6"
        );
        assert_eq!(
            pack_2014
                .build_roll_expression(&sheet_2014, "death_save", "normal")
                .unwrap(),
            "2d20kl1"
        );
        sheet_2014.insert(String::from("exhaustion"), Value::from(4));
        assert_eq!(
            pack_2014
                .evaluate_derived(&sheet_2014)
                .unwrap()
                .get("effective_max_hp"),
            Some(&20)
        );

        let selection_2024 =
            HashMap::from([(String::from("edition"), vec![String::from("2024")])]);
        let (pack_2024, _, _) = assemble_pack("dnd5e", &selection_2024).unwrap();
        assert_eq!(pack_2024.manifest.setup, None);
        assert_eq!(
            pack_2024.manifest.config.get("edition"),
            Some(&Value::String(String::from("2024")))
        );
        let id_2024 = pack_2024
            .manifest
            .sections
            .iter()
            .find(|s| s.id == "identity")
            .expect("2024 identity section");
        assert_eq!(id_2024.label, "Character Identity");
        assert!(!id_2024.fields.iter().any(|f| f.id == "edition_label"));
        assert!(id_2024.fields.iter().any(|f| f.id == "species"));
        assert!(id_2024.fields.iter().any(|f| f.id == "heroic_inspiration"));
        assert!(id_2024.fields.iter().any(|f| f.id == "weapon_masteries"));
        let mut sheet_2024 = pack_2024.default_sheet();
        let derived_2024 = pack_2024.evaluate_derived_values(&sheet_2024).unwrap();
        assert_eq!(
            derived_2024.get("edition_label"),
            Some(&DerivedValue::Text(String::from("D&D 5.5e (2024)")))
        );

        // 2024 mechanics: linear Exhaustion (-2*Lv on all D20 Tests, -5*Lv speed, no Lv4 HP half), surprised Init Disadv, Weapon Mastery, Bloodied.
        sheet_2024.insert(String::from("level"), Value::from(5)); // PB +3
        sheet_2024.insert(String::from("str"), Value::from(18)); // +4
        sheet_2024.insert(String::from("dex"), Value::from(14)); // +2
        sheet_2024.insert(String::from("wis"), Value::from(12)); // +1
        sheet_2024.insert(String::from("prof_perception"), Value::from(true));
        sheet_2024.insert(String::from("max_hp"), Value::from(40));
        sheet_2024.insert(String::from("hp"), Value::from(20)); // <= 40/2 => Bloodied
        sheet_2024.insert(String::from("speed"), Value::from(30));
        sheet_2024.insert(String::from("exhaustion"), Value::from(2)); // -4 D20 Tests, -10 ft
        sheet_2024.insert(String::from("surprised"), Value::from(true));
        sheet_2024.insert(String::from("weapon_mastery_primary"), Value::from("topple"));

        let d24_vals = pack_2024.evaluate_derived_values(&sheet_2024).unwrap();
        assert_eq!(d24_vals.get("initiative_bonus"), Some(&DerivedValue::Int(-2))); // +2 DEX - 4 exh
        assert_eq!(d24_vals.get("perception_bonus"), Some(&DerivedValue::Int(0))); // +1 WIS + 3 PB - 4 exh
        assert_eq!(d24_vals.get("passive_perception"), Some(&DerivedValue::Int(10))); // 10 + 0
        assert_eq!(d24_vals.get("effective_speed"), Some(&DerivedValue::Int(20))); // 30 - 10
        assert_eq!(d24_vals.get("effective_max_hp"), Some(&DerivedValue::Int(40)));
        assert_eq!(d24_vals.get("melee_attack_bonus"), Some(&DerivedValue::Int(3))); // +4 STR + 3 PB - 4 exh
        assert_eq!(d24_vals.get("weapon_mastery_dc"), Some(&DerivedValue::Int(15))); // 8 + 3 PB + 4 STR
        assert_eq!(
            d24_vals.get("weapon_mastery_summary"),
            Some(&DerivedValue::Text(String::from("Topple (CON DC 15)")))
        );
        assert!(matches!(
            d24_vals.get("status_summary"),
            Some(DerivedValue::Text(s))
                if s.contains("Exh Lv2 (-4 D20, -10ft)")
                    && s.contains("Bloodied")
                    && s.contains("Surprised (Init Disadv)")
        ));
        // 2024 surprised gives Initiative Disadvantage; attacks keep normal d20 with numeric -4 penalty.
        assert_eq!(
            pack_2024
                .build_roll_expression(&sheet_2024, "initiative", "normal")
                .unwrap(),
            "2d20kl1-2"
        );
        assert_eq!(
            pack_2024
                .build_roll_expression(&sheet_2024, "melee_attack", "normal")
                .unwrap(),
            "1d20+3"
        );
        assert_eq!(
            pack_2024
                .build_roll_expression(&sheet_2024, "death_save", "normal")
                .unwrap(),
            "1d20-4"
        );
        sheet_2024.insert(String::from("exhaustion"), Value::from(4));
        assert_eq!(
            pack_2024
                .evaluate_derived(&sheet_2024)
                .unwrap()
                .get("effective_max_hp"),
            Some(&40)
        );

        // Invalid selections (empty, multiple, unknown) must fail setup validation.
        for bad in [
            vec![],
            vec![String::from("2014"), String::from("2024")],
            vec![String::from("2099")],
        ] {
            let mut invalid = HashMap::new();
            invalid.insert(String::from("edition"), bad);
            assert!(matches!(
                assemble_pack("dnd5e", &invalid),
                Err(PackError::InvalidSetup(_))
            ));
        }

        // Legacy manifest without config.edition evaluates cleanly, defaulting to 2014.
        let mut legacy_manifest: PackManifest = serde_json::from_str(&json_2014).unwrap();
        legacy_manifest.config.clear();
        let legacy_json = serde_json::to_string(&legacy_manifest).unwrap();
        let legacy_pack = SystemPack::compile(&legacy_json, DND5E_SCRIPT_RHAI).unwrap();
        let legacy_derived = legacy_pack
            .evaluate_derived_values(&legacy_pack.default_sheet())
            .unwrap();
        assert_eq!(
            legacy_derived.get("edition_label"),
            Some(&DerivedValue::Text(String::from("D&D 5e (2014)")))
        );
        assert_eq!(
            legacy_pack
                .build_roll_expression(&legacy_pack.default_sheet(), "initiative", "normal")
                .unwrap(),
            "1d20"
        );
    }

    #[test]
    fn cortex_pack_builds_and_evaluates_pools_with_effect_and_exclusions() {
        use rand::rngs::StdRng;
        use rand::SeedableRng;

        assert!(matches!(builtin_pack(""), Err(PackError::UnknownSystem(_))));
        assert!(matches!(
            builtin_pack("unknown_sys"),
            Err(PackError::UnknownSystem(_))
        ));

        let pack = builtin_pack("cortex").unwrap();
        assert_eq!(pack.manifest.scene_defaults.grid_kind, "none");
        assert_eq!(pack.manifest.scene_defaults.unit_label, "zone");
        assert_eq!(pack.manifest.roll_modes.len(), 5);
        assert_eq!(pack.manifest.setup, None);

        let mut sheet = pack.default_sheet();
        let derived = pack.evaluate_derived_values(&sheet).unwrap();
        assert_eq!(
            derived.get("pool_summary"),
            Some(&DerivedValue::Text(String::from("3 dice: d8+d4+d8")))
        );

        let keep2_expr = pack
            .build_roll_expression(&sheet, "roll_pool", "keep2")
            .unwrap();
        assert_eq!(keep2_expr, "pool(d8+d4+d8;keep=2;exclude=1;effect)");

        let keep2_eff2_expr = pack
            .build_roll_expression(&sheet, "roll_pool", "keep2_eff2")
            .unwrap();
        assert_eq!(
            keep2_eff2_expr,
            "pool(d8+d4+d8;keep=2;exclude=1;effect=2)"
        );

        // Hinder distinction + second skill from same set + double_die + step_shift + target.
        sheet.insert(String::from("dist_1_pool"), Value::from("hinder"));
        sheet.insert(String::from("pool_fight"), Value::from(true));
        sheet.insert(String::from("fight"), Value::from(8));
        sheet.insert(String::from("double_die"), Value::from(6));
        sheet.insert(String::from("step_shift"), Value::from(1));
        sheet.insert(String::from("target_difficulty"), Value::from(11));
        let mod_derived = pack.evaluate_derived_values(&sheet).unwrap();
        assert_eq!(
            mod_derived.get("pool_summary"),
            Some(&DerivedValue::Text(String::from(
                "5 dice: d10+d8+d4+d4+d6 | +1 PP | -1 PP"
            )))
        );
        let targeted_expr = pack
            .build_roll_expression(&sheet, "roll_pool", "keep4")
            .unwrap();
        assert_eq!(
            targeted_expr,
            "pool(d10+d8+d4+d4+d6;keep=4;exclude=1;effect;target=11;margin_step=5)"
        );

        // Opposition difficulty roll adds active >=d6 complications.
        sheet.insert(
            String::from("complications_list"),
            serde_json::json!([{ "name": "Stunned", "die": 8, "count": 1, "note": "", "active": true }]),
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "diff_challenging", "keep2")
                .unwrap(),
            "pool(d8+d8+d8;keep=2;exclude=1;effect)"
        );

        let mut rng = StdRng::seed_from_u64(42);
        let outcome = crate::dice::evaluate_with_rng(&targeted_expr, &mut rng).unwrap();
        assert_eq!(outcome.rolls.len(), 5);
        assert_eq!(outcome.target, Some(11));

        // Clear all pool toggles -> build_roll returns a clean runtime error.
        sheet.insert(String::from("pool_physical"), Value::from(false));
        sheet.insert(String::from("pool_notice"), Value::from(false));
        sheet.insert(String::from("pool_fight"), Value::from(false));
        sheet.insert(String::from("dist_1_pool"), Value::from("off"));
        sheet.insert(String::from("double_die"), Value::from(0));
        let empty_derived = pack.evaluate_derived_values(&sheet).unwrap();
        assert!(empty_derived
            .get("pool_summary")
            .is_some_and(|v| matches!(v, DerivedValue::Text(s) if s.starts_with("No dice selected"))));
        assert!(matches!(
            pack.build_roll_expression(&sheet, "roll_pool", "keep2"),
            Err(PackError::ScriptRuntime(_))
        ));
    }

    #[test]
    fn cortex_modular_setup_validates_and_evaluates_variants() {
        use rand::rngs::StdRng;
        use rand::SeedableRng;

        let setup = builtin_pack_setup("cortex").unwrap().expect("cortex setup");
        assert!(setup.groups.len() >= 8);

        // Fewer than 2 prime sets must fail validation.
        let mut invalid = default_pack_selection("cortex").unwrap();
        invalid.insert(String::from("prime_sets"), vec![String::from("values")]);
        assert!(matches!(
            assemble_pack("cortex", &invalid),
            Err(PackError::InvalidSetup(_))
        ));

        // Variant A: values + relationships + doom_pool + stress_pms + growth_pool.
        let mut sel_a = default_pack_selection("cortex").unwrap();
        sel_a.insert(
            String::from("prime_sets"),
            vec![String::from("values"), String::from("relationships")],
        );
        sel_a.insert(
            String::from("gm_resource_mod"),
            vec![String::from("doom_pool")],
        );
        sel_a.insert(String::from("harm_mod"), vec![String::from("stress_pms")]);
        sel_a.insert(
            String::from("growth_mod"),
            vec![String::from("growth_pool")],
        );
        let (pack_a, _, _) = assemble_pack("cortex", &sel_a).unwrap();
        assert!(pack_a.manifest.sections.iter().any(|s| s.id == "values"));
        assert!(pack_a.manifest.sections.iter().all(|s| s.id != "skills"));
        let mut sheet_a = pack_a.default_sheet();
        sheet_a.insert(String::from("stress_physical"), Value::from(4));
        sheet_a.insert(String::from("pool_stress_physical"), Value::from(true));
        sheet_a.insert(String::from("stress_mental"), Value::from(8));
        sheet_a.insert(String::from("pool_stress_mental"), Value::from(true));
        let deriv_a = pack_a.evaluate_derived_values(&sheet_a).unwrap();
        assert_eq!(
            deriv_a.get("pool_summary"),
            Some(&DerivedValue::Text(String::from(
                "5 dice: d10+d8+d8+d4+d8 | +1 PP | -1 PP"
            )))
        );
        let doom_expr = pack_a
            .build_roll_expression(&sheet_a, "roll_doom_pool", "keep2")
            .unwrap();
        assert_eq!(doom_expr, "pool(d6+d6;keep=2;exclude=1;effect)");
        sheet_a.insert(
            String::from("growth_pool_dice"),
            serde_json::json!([{ "name": "Growth", "die": 6, "count": 2, "note": "", "active": true }]),
        );
        let growth_expr = pack_a
            .build_roll_expression(&sheet_a, "roll_growth_pool", "keep2")
            .unwrap();
        assert_eq!(growth_expr, "pool(d6+d6;keep=2;exclude=1)");

        // Variant B: classic6 + skills + rated distinctions + life_points_threshold + static_difficulty + action_based.
        let mut sel_b = default_pack_selection("cortex").unwrap();
        sel_b.insert(String::from("attribute_set"), vec![String::from("classic6")]);
        sel_b.insert(String::from("distinctions_mode"), vec![String::from("rated")]);
        sel_b.insert(
            String::from("harm_mod"),
            vec![String::from("life_points_threshold")],
        );
        sel_b.insert(
            String::from("resolution_mods"),
            vec![
                String::from("action_based"),
                String::from("static_difficulty"),
            ],
        );
        let (pack_b, _, _) = assemble_pack("cortex", &sel_b).unwrap();
        let mut sheet_b = pack_b.default_sheet();
        sheet_b.insert(String::from("dist_1_die"), Value::from(10));
        sheet_b.insert(String::from("lp_stun"), Value::from(9));
        sheet_b.insert(String::from("lp_wounds"), Value::from(8));
        let deriv_b = pack_b.evaluate_derived_values(&sheet_b).unwrap();
        assert_eq!(deriv_b.get("life_points_max"), Some(&DerivedValue::Int(16)));
        assert_eq!(
            deriv_b.get("lp_status"),
            Some(&DerivedValue::Text(String::from("Unconscious")))
        );
        let static_expr = pack_b
            .build_roll_expression(&sheet_b, "diff_hard", "keep2")
            .unwrap();
        assert_eq!(
            static_expr,
            "pool(d8+d4+d10;keep=2;exclude=1;effect;target=15;margin_step=5;tie_wins)"
        );

        // Variant C: add_all_dice + no_effect_dice replaces roll modes cleanly.
        let mut sel_c = default_pack_selection("cortex").unwrap();
        sel_c.insert(
            String::from("resolution_mods"),
            vec![
                String::from("add_all_dice"),
                String::from("no_effect_dice"),
            ],
        );
        let (pack_c, _, _) = assemble_pack("cortex", &sel_c).unwrap();
        assert_eq!(pack_c.manifest.roll_modes.len(), 1);
        assert_eq!(pack_c.manifest.roll_modes[0].id, "keep_all");
        let add_all_expr = pack_c
            .build_roll_expression(&pack_c.default_sheet(), "roll_pool", "keep_all")
            .unwrap();
        assert_eq!(add_all_expr, "pool(d8+d4+d8;keep=all;exclude=1)");

        // Variant D: shaken_stricken + resources + hero_dice + trait_statements.
        let mut sel_d = default_pack_selection("cortex").unwrap();
        sel_d.insert(
            String::from("prime_sets"),
            vec![
                String::from("attributes"),
                String::from("skills"),
                String::from("resources"),
            ],
        );
        sel_d.insert(
            String::from("character_extras"),
            vec![String::from("trait_statements")],
        );
        sel_d.insert(
            String::from("harm_mod"),
            vec![String::from("shaken_stricken")],
        );
        sel_d.insert(
            String::from("resolution_mods"),
            vec![String::from("hero_dice")],
        );
        let (pack_d, _, _) = assemble_pack("cortex", &sel_d).unwrap();
        let mut sheet_d = pack_d.default_sheet();
        sheet_d.insert(String::from("is_shaken"), Value::from(true));
        sheet_d.insert(
            String::from("challenged_statements_list"),
            serde_json::json!([{ "name": "Honor", "die": 6, "count": 1, "note": "", "active": true }]),
        );
        sheet_d.insert(
            String::from("resources_list"),
            serde_json::json!([{ "name": "Contact", "die": 6, "count": 2, "note": "", "active": true }]),
        );
        sheet_d.insert(
            String::from("hero_dice_list"),
            serde_json::json!([{ "name": "Heroic", "die": 8, "count": 1, "note": "", "active": true }]),
        );
        let d_expr = pack_d
            .build_roll_expression(&sheet_d, "roll_pool", "keep2")
            .unwrap();
        assert_eq!(
            d_expr,
            "pool(d8+d4+d8+d6+d6+d6;keep=1;exclude=1;effect;extra=2d6kh1;extra=1d8)"
        );
        let mut rng = StdRng::seed_from_u64(9);
        let d_out = crate::dice::evaluate_with_rng(&d_expr, &mut rng).unwrap();
        assert_eq!(d_out.rolls.len(), 6);
        assert_eq!(d_out.extra_rolls.len(), 3);
        assert!(d_out.rolls.iter().filter(|r| r.kept).count() <= 1);
    }

    #[test]
    fn cortex_presets_and_heroic_narrative_modules_evaluate() {
        let setup = builtin_pack_setup("cortex").unwrap().expect("cortex setup");
        assert!(setup.presets.len() >= 2);
        for preset in &setup.presets {
            validate_pack_selection(&setup, &preset.selection).unwrap();
            let (pack, _, _) = assemble_pack("cortex", &preset.selection).unwrap();
            assert_eq!(pack.manifest.setup, None);
        }

        let heroic_preset = setup
            .presets
            .iter()
            .find(|p| p.id == "values_stress_challenges")
            .expect("values_stress_challenges preset");
        let (pack, _, _) = assemble_pack("cortex", &heroic_preset.selection).unwrap();
        let mut sheet = pack.default_sheet();

        let init_derived = pack.evaluate_derived_values(&sheet).unwrap();
        assert_eq!(
            init_derived.get("value_steps_summary"),
            Some(&DerivedValue::Text(String::from("15/15 steps")))
        );
        assert_eq!(
            init_derived.get("catalyst_status"),
            Some(&DerivedValue::Text(String::from("Off (PC)")))
        );
        assert_eq!(
            init_derived.get("pool_summary"),
            Some(&DerivedValue::Text(String::from("3 dice: d8+d10+d8")))
        );

        // Questioning a Value adds 3x dice + Questioned tag; shut-down 0 Value adds nothing.
        sheet.insert(String::from("val_devotion_pool"), Value::from("off"));
        sheet.insert(String::from("val_justice_pool"), Value::from("question"));
        sheet.insert(String::from("val_truth"), Value::from(0));
        sheet.insert(String::from("val_truth_pool"), Value::from("question"));
        // Corrupted stress & trauma toggle at 0 PP; other stress tracks still cost 1 PP; opponent stress die is 0 PP.
        sheet.insert(String::from("stress_corrupted"), Value::from(8));
        sheet.insert(String::from("pool_stress_corrupted"), Value::from(true));
        sheet.insert(String::from("trauma_corrupted"), Value::from(6));
        sheet.insert(String::from("pool_trauma_corrupted"), Value::from(true));
        sheet.insert(String::from("opp_stress_die"), Value::from(8));
        // Surrendered goal & relationship asset are free; 2 active specialties cost -1 PP.
        sheet.insert(
            String::from("goals_list"),
            serde_json::json!([{ "name": "Escape Tower", "die": 8, "count": 1, "note": "Liberty", "active": true }]),
        );
        sheet.insert(
            String::from("relationship_assets_list"),
            serde_json::json!([{ "name": "Kael", "die": 8, "count": 1, "note": "Ally", "active": true }]),
        );
        sheet.insert(
            String::from("specialties_list"),
            serde_json::json!([
                { "name": "Swordplay", "die": 8, "count": 1, "note": "", "active": true },
                { "name": "Stealth", "die": 6, "count": 1, "note": "", "active": true }
            ]),
        );
        sheet.insert(String::from("exclude_twos"), Value::from(true));

        let q_derived = pack.evaluate_derived_values(&sheet).unwrap();
        assert_eq!(
            q_derived.get("value_steps_summary"),
            Some(&DerivedValue::Text(String::from("14/15 steps (!)")))
        );
        let q_summary = match q_derived.get("pool_summary") {
            Some(DerivedValue::Text(s)) => s.as_str(),
            other => panic!("unexpected pool_summary: {other:?}"),
        };
        assert!(q_summary.starts_with("12 dice: "));
        assert!(q_summary.contains("-1 PP"));
        assert!(!q_summary.contains("-2 PP"));
        assert!(!q_summary.contains("-3 PP"));
        assert!(q_summary.contains("Questioned (step down + growth)"));
        assert!(q_summary.contains("Corrupted (0 PP)"));
        assert!(q_summary.contains("Exclude 1-2"));

        // Non-corrupted stress costs 1 PP more.
        sheet.insert(String::from("stress_afraid"), Value::from(6));
        sheet.insert(String::from("pool_stress_afraid"), Value::from(true));
        let afraid_derived = pack.evaluate_derived_values(&sheet).unwrap();
        assert!(matches!(
            afraid_derived.get("pool_summary"),
            Some(DerivedValue::Text(s)) if s.contains("-2 PP")
        ));

        let keep1_expr = pack
            .build_roll_expression(&sheet, "roll_pool", "keep1")
            .unwrap();
        assert!(keep1_expr.contains(";keep=1;exclude_max=2;effect)"));

        // Catalyst cap validation against max Value rating.
        sheet.insert(String::from("catalyst_die"), Value::from(12));
        let cat_over = pack.evaluate_derived_values(&sheet).unwrap();
        assert_eq!(
            cat_over.get("catalyst_status"),
            Some(&DerivedValue::Text(String::from("Exceeds max Value d10")))
        );
        sheet.insert(String::from("val_devotion"), Value::from(12));
        let cat_ok = pack.evaluate_derived_values(&sheet).unwrap();
        assert_eq!(
            cat_ok.get("catalyst_status"),
            Some(&DerivedValue::Text(String::from("d12 (Twist Ready)")))
        );

        // Combined GM Bank & Challenge Pool never mixes challenge dice into diff_* tests.
        assert_eq!(
            pack.build_roll_expression(&sheet, "roll_challenge_pool", "keep2")
                .unwrap(),
            "pool(d8+d8+d8;keep=2;exclude=1;effect)"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "diff_challenging", "keep2")
                .unwrap(),
            "pool(d8+d8;keep=2;exclude=1;effect)"
        );

        // Growth pool requires >= 2 dice, excludes 1s, and honors _target.
        sheet.insert(
            String::from("growth_pool_dice"),
            serde_json::json!([{ "name": "Growth", "die": 8, "count": 1, "note": "", "active": true }]),
        );
        assert!(matches!(
            pack.build_roll_expression(&sheet, "roll_growth_pool", "keep2"),
            Err(PackError::ScriptRuntime(_))
        ));
        sheet.insert(
            String::from("growth_pool_dice"),
            serde_json::json!([
                { "name": "G1", "die": 8, "count": 1, "note": "", "active": true },
                { "name": "G2", "die": 10, "count": 1, "note": "", "active": true }
            ]),
        );
        sheet.insert(String::from("_target"), Value::from(11));
        assert_eq!(
            pack.build_roll_expression(&sheet, "roll_growth_pool", "keep2")
                .unwrap(),
            "pool(d8+d10;keep=2;exclude=1;target=11)"
        );
    }

    #[test]
    fn pathfinder_pack_evaluates_proficiencies_defenses_strikes_map_and_degrees() {
        let pack = builtin_pack("pathfinder").unwrap();
        assert_eq!(pack.manifest.scene_defaults.grid_kind, "square");
        assert_eq!(pack.manifest.scene_defaults.unit_label, "ft");
        assert_eq!(pack.manifest.roll_modes.len(), 5);
        assert_eq!(pack.manifest.setup, None);

        let mut sheet = pack.default_sheet();
        sheet.insert(String::from("level"), Value::from(5));
        sheet.insert(String::from("str"), Value::from(4));
        sheet.insert(String::from("dex"), Value::from(3));
        sheet.insert(String::from("con"), Value::from(2));
        sheet.insert(String::from("wis"), Value::from(1));
        sheet.insert(String::from("int"), Value::from(1));
        sheet.insert(String::from("prof_armor"), Value::from("expert")); // 5+4=9
        sheet.insert(String::from("armor_item_bonus"), Value::from(4));
        sheet.insert(String::from("armor_dex_cap"), Value::from(1));
        sheet.insert(String::from("armor_check_penalty"), Value::from(-2));
        sheet.insert(String::from("shield_raised"), Value::from(true));
        sheet.insert(String::from("prof_melee"), Value::from("expert")); // 5+4=9
        sheet.insert(String::from("melee_item_bonus"), Value::from(1));
        sheet.insert(String::from("melee_damage_dice"), Value::from(2));
        sheet.insert(String::from("melee_damage_die"), Value::from(8));
        sheet.insert(String::from("prof_ranged"), Value::from("trained")); // 5+2=7
        sheet.insert(String::from("ranged_propulsive"), Value::from(true));
        sheet.insert(String::from("prof_athletics"), Value::from("master")); // 5+6=11
        sheet.insert(String::from("dying"), Value::from(2));
        sheet.insert(String::from("doomed"), Value::from(1));

        let derived = pack.evaluate_derived_values(&sheet).unwrap();
        // AC = 10 + min(3,1) + 9 + 4 + shield(2) = 26
        assert_eq!(derived.get("ac"), Some(&DerivedValue::Int(26)));
        assert_eq!(derived.get("ac_total"), Some(&DerivedValue::Int(26)));
        // Melee attack = STR(4) + Expert@5(9) + item(1) = 14
        assert_eq!(
            derived.get("melee_attack_bonus"),
            Some(&DerivedValue::Int(14))
        );
        assert_eq!(
            derived.get("melee_damage_summary"),
            Some(&DerivedValue::Text(String::from("2d8+4")))
        );
        // Ranged attack = DEX(3) + Trained@5(7) = 10; Propulsive dmg = half STR(2)
        assert_eq!(
            derived.get("ranged_attack_bonus"),
            Some(&DerivedValue::Int(10))
        );
        assert_eq!(
            derived.get("ranged_damage_summary"),
            Some(&DerivedValue::Text(String::from("1d6+2")))
        );
        // Athletics = STR(4) + Master@5(11) + armor_check_penalty(-2) = 13
        assert_eq!(derived.get("athletics_bonus"), Some(&DerivedValue::Int(13)));
        assert_eq!(derived.get("recovery_dc"), Some(&DerivedValue::Int(12)));
        assert_eq!(derived.get("dying_threshold"), Some(&DerivedValue::Int(3)));

        // MAP + fortune/misfortune + degree_step when target_dc is set.
        assert_eq!(
            pack.build_roll_expression(&sheet, "strike_melee", "normal")
                .unwrap(),
            "1d20+14"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "strike_melee", "map2")
                .unwrap(),
            "1d20+9"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "strike_melee", "map3")
                .unwrap(),
            "1d20+4"
        );
        sheet.insert(String::from("melee_agile"), Value::from(true));
        assert_eq!(
            pack.build_roll_expression(&sheet, "strike_melee", "map2")
                .unwrap(),
            "1d20+10"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "strike_melee", "map3")
                .unwrap(),
            "1d20+6"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "damage_melee", "normal")
                .unwrap(),
            "2d8+4"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "recovery_check", "normal")
                .unwrap(),
            "pool(1d20;target=12;tie_wins;degree_step=10;nat_shift)"
        );

        sheet.insert(String::from("_target"), Value::from(22));
        assert_eq!(
            pack.build_roll_expression(&sheet, "strike_melee", "fortune")
                .unwrap(),
            "pool(2d20kh1+14;target=22;tie_wins;degree_step=10;nat_shift)"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "save_fortitude", "misfortune")
                .unwrap(),
            "pool(2d20kl1+9;target=22;tie_wins;degree_step=10;nat_shift)"
        );

        for action in &pack.manifest.roll_actions {
            let expr = pack
                .build_roll_expression(&sheet, &action.id, "normal")
                .unwrap();
            assert!(!expr.is_empty());
        }
    }

    #[test]
    fn pathfinder_modular_presets_variants_and_gm_dcs_evaluate() {
        let setup = builtin_pack_setup("pathfinder")
            .unwrap()
            .expect("pathfinder setup");
        assert!(setup.presets.len() >= 3);
        for preset in &setup.presets {
            let (pack, _, _) = assemble_pack("pathfinder", &preset.selection).unwrap();
            assert!(!pack.manifest.sections.is_empty());
        }

        // Gritty preset enables Proficiency Without Level + Automatic Bonus Progression.
        let gritty = setup
            .presets
            .iter()
            .find(|p| p.id == "gritty_no_level")
            .expect("gritty_no_level preset");
        let (gritty_pack, _, _) = assemble_pack("pathfinder", &gritty.selection).unwrap();
        let mut sheet = gritty_pack.default_sheet();
        sheet.insert(String::from("level"), Value::from(7));
        sheet.insert(String::from("dex"), Value::from(3));
        sheet.insert(String::from("str"), Value::from(2));
        sheet.insert(String::from("prof_athletics"), Value::from("untrained")); // PWL untrained = -2
        sheet.insert(String::from("prof_stealth"), Value::from("expert")); // PWL expert = +4
        sheet.insert(String::from("prof_melee"), Value::from("trained")); // PWL trained = +2 + ABP@7(+1)
        let derived = gritty_pack.evaluate_derived_values(&sheet).unwrap();
        // Untrained athletics = +2 STR - 2 PWL + ABP skill@7(+1) = +1
        assert_eq!(derived.get("athletics_bonus"), Some(&DerivedValue::Int(1)));
        // Expert stealth = +3 DEX + 4 PWL + ABP skill@7(+1) = +8
        assert_eq!(derived.get("stealth_bonus"), Some(&DerivedValue::Int(8)));
        // Melee damage dice @7 with ABP Devastating Attacks@4 -> 2 dice + 2 STR = 2d8+2
        assert_eq!(
            derived.get("melee_damage_summary"),
            Some(&DerivedValue::Text(String::from("2d8+2")))
        );

        // Valued conditions stack conservatively: worst status penalty + worst circ penalty.
        sheet.insert(String::from("frightened"), Value::from(2));
        sheet.insert(String::from("clumsy"), Value::from(1));
        sheet.insert(String::from("sickened"), Value::from(1));
        sheet.insert(String::from("drained"), Value::from(1));
        sheet.insert(String::from("off_guard"), Value::from(true));
        sheet.insert(String::from("max_hp"), Value::from(50));
        let cond_derived = gritty_pack.evaluate_derived_values(&sheet).unwrap();
        // Drained 1 at level 7 reduces max HP by 7 -> 43.
        assert_eq!(
            cond_derived.get("effective_max_hp"),
            Some(&DerivedValue::Int(43))
        );
        // Stealth (DEX +4 expert +1 abp) takes worst of frightened(2), clumsy(1), sickened(1) = -2 -> 8 - 2 = 6.
        assert_eq!(
            cond_derived.get("stealth_bonus"),
            Some(&DerivedValue::Int(6))
        );
        // AC = 10 + DEX(3) + Trained(2) + ABP Def(1) - frightened(2) - off_guard(2) = 12
        assert_eq!(cond_derived.get("ac"), Some(&DerivedValue::Int(12)));
        assert!(matches!(
            cond_derived.get("conditions_summary"),
            Some(DerivedValue::Text(s)) if s.contains("Frightened 2") && s.contains("Off-Guard")
        ));

        // GM Level-Based and Simple DCs subtract level/use no-level table under PWL.
        sheet.insert(String::from("gm_dc_level"), Value::from(5));
        sheet.insert(String::from("gm_dc_adjustment"), Value::from(2));
        assert_eq!(
            gritty_pack
                .build_roll_expression(&sheet, "gm_dc_by_level", "normal")
                .unwrap(),
            "17"
        ); // standard L5 DC 20 - 5 (PWL) + 2 hard = 17
        assert_eq!(
            gritty_pack
                .build_roll_expression(&sheet, "gm_dc_simple_legendary", "normal")
                .unwrap(),
            "32"
        ); // PWL legendary 30 + 2 hard = 32

        // Standard preset keeps level-scaled DC tables cleanly.
        let (std_pack, _, _) = assemble_pack("pathfinder", &setup.presets[0].selection).unwrap();
        assert_eq!(
            std_pack
                .build_roll_expression(&sheet, "gm_dc_by_level", "normal")
                .unwrap(),
            "22"
        );
        assert_eq!(
            std_pack
                .build_roll_expression(&sheet, "gm_dc_simple_legendary", "normal")
                .unwrap(),
            "42"
        );
    }

    #[test]
    fn runaway_script_terminates_cleanly_at_operation_limit() {
        let runaway = r#"
            fn compute_derived(sheet) {
                loop { }
            }
            fn build_roll(sheet, action_id, mode) { "1d20" }
        "#;
        let pack = SystemPack::compile(DND5E_MANIFEST_JSON, runaway).unwrap();
        let err = pack.evaluate_derived(&pack.default_sheet()).unwrap_err();
        assert!(matches!(err, PackError::ScriptRuntime(_)));
    }

    #[test]
    fn dnd5e_passive_item_stat_bonuses_gate_stack_override_and_refresh() {
        use serde_json::json;
        let sel = default_pack_selection("dnd5e").unwrap();
        let (pack, _, latest_script) = assemble_pack("dnd5e", &sel).unwrap();

        let base_sheet = |str_score: i64, con_score: i64, inv: Value| {
            let mut s = pack.default_sheet();
            s.insert(String::from("level"), json!(5)); // prof = 3
            s.insert(String::from("ac"), json!(12));
            s.insert(String::from("str"), json!(str_score));
            s.insert(String::from("dex"), json!(12));
            s.insert(String::from("con"), json!(con_score));
            s.insert(String::from("int"), json!(14));
            s.insert(String::from("wis"), json!(10));
            s.insert(String::from("cha"), json!(10));
            s.insert(String::from("spellcasting_ability"), json!("int"));
            s.insert(String::from("prof_athletics"), json!(true));
            s.insert(String::from("prof_save_str"), json!(true));
            s.insert(String::from("sheet_inventory"), inv);
            s
        };

        // 1. Gating on equipped + attuned + quantity > 0.
        let cloak = |eq: bool, att: bool, qty: i64| {
            json!({
                "id": "sunspire_cloak",
                "name": "Sunspire Cloak",
                "quantity": qty,
                "equipped": eq,
                "attuned": att,
                "requires_attunement": true,
                "bonuses": { "ac": 1, "saving_throws": 1 }
            })
        };
        let focus = |eq: bool, att: bool| {
            json!({
                "id": "starlight_focus",
                "name": "Starlight Focus",
                "quantity": 1,
                "equipped": eq,
                "attuned": att,
                "requires_attunement": true,
                "bonuses": { "spell_attack": 2, "spell_save_dc": 2 }
            })
        };

        let unequipped = pack
            .evaluate_derived_values(&base_sheet(10, 12, json!([cloak(false, false, 1), focus(false, false)])))
            .unwrap();
        assert_eq!(unequipped.get("effective_ac"), Some(&DerivedValue::Int(12)));
        assert_eq!(unequipped.get("death_save_bonus"), Some(&DerivedValue::Int(0)));
        assert_eq!(unequipped.get("spell_attack_bonus"), Some(&DerivedValue::Int(5))); // +2 INT + 3 PB
        assert_eq!(unequipped.get("spell_save_dc"), Some(&DerivedValue::Int(13))); // 8 + 3 PB + 2 INT

        let eq_unatt = pack
            .evaluate_derived_values(&base_sheet(10, 12, json!([cloak(true, false, 1), focus(true, false)])))
            .unwrap();
        assert_eq!(eq_unatt.get("effective_ac"), Some(&DerivedValue::Int(12)));
        assert_eq!(eq_unatt.get("spell_save_dc"), Some(&DerivedValue::Int(13)));

        let active = pack
            .evaluate_derived_values(&base_sheet(10, 12, json!([cloak(true, true, 3), focus(true, true)])))
            .unwrap();
        // Stack-once: quantity=3 adds +1 AC, not +3.
        assert_eq!(active.get("effective_ac"), Some(&DerivedValue::Int(13)));
        assert_eq!(active.get("save_str_bonus"), Some(&DerivedValue::Int(4))); // +0 STR + 3 PB + 1 cloak
        assert_eq!(active.get("save_dex_bonus"), Some(&DerivedValue::Int(2))); // +1 DEX + 1 cloak
        assert_eq!(active.get("death_save_bonus"), Some(&DerivedValue::Int(1)));
        assert_eq!(active.get("spell_attack_bonus"), Some(&DerivedValue::Int(7)));
        assert_eq!(active.get("spell_save_dc"), Some(&DerivedValue::Int(15)));

        let zero_qty = pack
            .evaluate_derived_values(&base_sheet(10, 12, json!([cloak(true, true, 0)])))
            .unwrap();
        assert_eq!(zero_qty.get("effective_ac"), Some(&DerivedValue::Int(12)));
        assert_eq!(zero_qty.get("death_save_bonus"), Some(&DerivedValue::Int(0)));

        // 2. Ability-set floor raises STR 10 -> 19 (+4 mod) without lowering STR 20 (+5 mod).
        let gauntlets = json!({
            "id": "iron_gauntlets",
            "name": "Iron Gauntlets",
            "quantity": 1,
            "equipped": true,
            "attuned": true,
            "requires_attunement": true,
            "bonuses": { "str_set": 19 }
        });
        let low_str = pack
            .evaluate_derived_values(&base_sheet(10, 12, json!([gauntlets.clone()])))
            .unwrap();
        assert_eq!(low_str.get("str_mod"), Some(&DerivedValue::Int(4)));
        assert_eq!(low_str.get("check_str_bonus"), Some(&DerivedValue::Int(4)));
        assert_eq!(low_str.get("athletics_bonus"), Some(&DerivedValue::Int(7))); // 4 + 3 PB
        assert_eq!(low_str.get("save_str_bonus"), Some(&DerivedValue::Int(7))); // 4 + 3 PB
        assert_eq!(low_str.get("melee_attack_bonus"), Some(&DerivedValue::Int(7))); // 4 + 3 PB
        assert_eq!(low_str.get("weapon_mastery_dc"), Some(&DerivedValue::Int(15))); // 8 + 3 + 4
        assert_eq!(
            low_str.get("melee_damage_summary"),
            Some(&DerivedValue::Text(String::from("1d8+4")))
        );

        let high_str = pack
            .evaluate_derived_values(&base_sheet(20, 12, json!([gauntlets])))
            .unwrap();
        assert_eq!(high_str.get("str_mod"), Some(&DerivedValue::Int(5)));

        // 3. Additive + set floor: max(base + add, set) propagates to hit_die_recovery.
        let con_items = json!([
            {
                "id": "con_belt",
                "name": "Stone Belt",
                "quantity": 1,
                "equipped": true,
                "attuned": false,
                "requires_attunement": false,
                "bonuses": { "con": 2, "con_set": 19 }
            }
        ]);
        let con14 = base_sheet(10, 14, con_items.clone()); // max(16, 19) = 19 (+4)
        assert_eq!(pack.evaluate_derived(&con14).unwrap().get("con_mod"), Some(&4));
        assert_eq!(
            pack.build_roll_expression(&con14, "hit_die_recovery", "normal").unwrap(),
            "1d8+4"
        );
        let con18 = base_sheet(10, 18, con_items); // max(20, 19) = 20 (+5)
        assert_eq!(pack.evaluate_derived(&con18).unwrap().get("con_mod"), Some(&5));
        assert_eq!(
            pack.build_roll_expression(&con18, "hit_die_recovery", "normal").unwrap(),
            "1d8+5"
        );

        // 4. Existing campaign and vault character auto-refresh older script_src on reopen.
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_item_bonus_refresh_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("campaign.sqlite");
        {
            let store = crate::campaign::CampaignStore::create(&db_path, "Bonus Camp", "dnd5e").unwrap();
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute(
                "UPDATE system_config SET script_src = 'fn compute_derived(s) { #{} } fn build_roll(s, a, m) { \"1d20\" }' WHERE id = 1",
                [],
            )
            .unwrap();
            drop(conn);
            drop(store);
        }
        let reopened = crate::campaign::CampaignStore::open(&db_path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        assert_eq!(snap.system_config.unwrap().script_src, latest_script);

        let vault_path = dir.join("vault.json");
        let mut vault = crate::character_vault::CharacterVaultStore::open(&vault_path).unwrap();
        let cid = vault
            .create("p1", "Kestrel", "dnd5e", sel, 10)
            .unwrap()
            .id
            .clone();
        drop(vault);
        let mut raw: Value = serde_json::from_str(&std::fs::read_to_string(&vault_path).unwrap()).unwrap();
        raw["characters"][0]["script_src"] = json!("fn compute_derived(s) { #{} }");
        std::fs::write(&vault_path, serde_json::to_string(&raw).unwrap()).unwrap();
        let reopened_vault = crate::character_vault::CharacterVaultStore::open(&vault_path).unwrap();
        assert_eq!(reopened_vault.get(&cid).unwrap().script_src, latest_script);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
