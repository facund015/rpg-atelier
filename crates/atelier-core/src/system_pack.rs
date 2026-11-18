use rhai::{Dynamic, Engine, Map, Scope, AST};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use thiserror::Error;

pub const DEFAULT_SYSTEM_ID: &str = "dnd5e";
pub const CORTEX_SYSTEM_ID: &str = "cortex";
const MAX_SCRIPT_OPERATIONS: u64 = 50_000;

const DND5E_MANIFEST_JSON: &str = include_str!("packs/dnd5e.json");
const DND5E_SCRIPT_RHAI: &str = include_str!("packs/dnd5e.rhai");
const CORTEX_MANIFEST_JSON: &str = include_str!("packs/cortex.json");
const CORTEX_SCRIPT_RHAI: &str = include_str!("packs/cortex.rhai");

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
    #[serde(flatten)]
    pub kind: FieldKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackSection {
    pub id: String,
    pub label: String,
    pub fields: Vec<PackField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollAction {
    pub id: String,
    pub label: String,
    pub group: String,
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
}

/// System-agnostic pack runtime combining a declarative manifest with sandboxed Rhai rules.
pub struct SystemPack {
    pub manifest: PackManifest,
    engine: Engine,
    ast: AST,
}

impl std::fmt::Debug for SystemPack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemPack")
            .field("id", &self.manifest.id)
            .field("version", &self.manifest.version)
            .finish()
    }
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
        Ok(Self {
            manifest,
            engine,
            ast,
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
        let mut out = serde_json::Map::new();
        for section in &self.manifest.sections {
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

    pub fn parse_sheet(&self, raw_json: &str) -> serde_json::Map<String, Value> {
        let mut map = self.default_sheet();
        if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(raw_json) {
            for (k, v) in obj {
                map.insert(k, v);
            }
        }
        map
    }

    pub fn evaluate_derived_values(
        &self,
        sheet: &serde_json::Map<String, Value>,
    ) -> Result<HashMap<String, DerivedValue>, PackError> {
        let rhai_sheet = json_map_to_rhai(sheet);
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
        let rhai_sheet = json_map_to_rhai(sheet);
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
        (DEFAULT_SYSTEM_ID, "D&D 5e Starter"),
        (CORTEX_SYSTEM_ID, "Cortex Prime"),
    ]
}

pub fn builtin_pack_sources(system_id: &str) -> Result<(&'static str, &'static str), PackError> {
    match system_id.trim() {
        DEFAULT_SYSTEM_ID => Ok((DND5E_MANIFEST_JSON, DND5E_SCRIPT_RHAI)),
        CORTEX_SYSTEM_ID => Ok((CORTEX_MANIFEST_JSON, CORTEX_SCRIPT_RHAI)),
        other => Err(PackError::UnknownSystem(other.to_string())),
    }
}

pub fn builtin_pack(system_id: &str) -> Result<SystemPack, PackError> {
    let (manifest_json, script_src) = builtin_pack_sources(system_id)?;
    SystemPack::compile(manifest_json, script_src)
}

fn json_map_to_rhai(map: &serde_json::Map<String, Value>) -> Map {
    let mut out = Map::new();
    for (k, v) in map {
        let dyn_val = match v {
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
            _ => Dynamic::UNIT,
        };
        out.insert(k.as_str().into(), dyn_val);
    }
    out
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
        assert_eq!(pack.manifest.roll_modes.len(), 2);

        let mut sheet = pack.default_sheet();
        let derived = pack.evaluate_derived_values(&sheet).unwrap();
        assert_eq!(
            derived.get("pool_summary"),
            Some(&DerivedValue::Text(String::from("3 dice: d8+d6+d8")))
        );

        let keep2_expr = pack
            .build_roll_expression(&sheet, "roll_pool", "keep2")
            .unwrap();
        assert_eq!(keep2_expr, "pool(d8+d6+d8;keep=2;exclude=1;effect)");

        let keep3_expr = pack
            .build_roll_expression(&sheet, "roll_pool", "keep3")
            .unwrap();
        assert_eq!(keep3_expr, "pool(d8+d6+d8;keep=3;exclude=1;effect)");

        let mut rng = StdRng::seed_from_u64(42);
        let outcome = crate::dice::evaluate_with_rng(&keep2_expr, &mut rng).unwrap();
        assert_eq!(outcome.rolls.len(), 3);
        assert!(outcome.effect_sides.is_some());

        // Clear all pool toggles -> build_roll returns a clean runtime error.
        sheet.insert(String::from("pool_agility"), Value::from(false));
        sheet.insert(String::from("pool_notice"), Value::from(false));
        sheet.insert(String::from("pool_dist_1"), Value::from(false));
        let empty_derived = pack.evaluate_derived_values(&sheet).unwrap();
        assert_eq!(
            empty_derived.get("pool_summary"),
            Some(&DerivedValue::Text(String::from("No dice selected")))
        );
        assert!(matches!(
            pack.build_roll_expression(&sheet, "roll_pool", "keep2"),
            Err(PackError::ScriptRuntime(_))
        ));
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
}
