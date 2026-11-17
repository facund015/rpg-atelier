use rhai::{Dynamic, Engine, Map, Scope, AST};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use thiserror::Error;

pub const DEFAULT_SYSTEM_ID: &str = "dnd5e";
const MAX_SCRIPT_OPERATIONS: u64 = 50_000;

const DND5E_MANIFEST_JSON: &str = include_str!("packs/dnd5e.json");
const DND5E_SCRIPT_RHAI: &str = include_str!("packs/dnd5e.rhai");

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RollMode {
    #[default]
    Normal,
    Advantage,
    Disadvantage,
}

impl RollMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Advantage => "advantage",
            Self::Disadvantage => "disadvantage",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Advantage => "Adv",
            Self::Disadvantage => "Disadv",
        }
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
    DerivedInt,
}

fn default_int_max() -> i64 {
    999
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackField {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derived_id: Option<String>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackManifest {
    pub id: String,
    pub name: String,
    pub version: String,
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
                    FieldKind::DerivedInt => {}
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

    pub fn evaluate_derived(
        &self,
        sheet: &serde_json::Map<String, Value>,
    ) -> Result<HashMap<String, i64>, PackError> {
        let rhai_sheet = json_map_to_rhai(sheet);
        let mut scope = Scope::new();
        let result: Map = self
            .engine
            .call_fn(&mut scope, &self.ast, "compute_derived", (rhai_sheet,))
            .map_err(|e| PackError::ScriptRuntime(e.to_string()))?;

        let mut derived = HashMap::new();
        for (k, v) in result {
            if let Ok(int_val) = v.as_int() {
                derived.insert(k.to_string(), int_val);
            }
        }
        Ok(derived)
    }

    pub fn build_roll_expression(
        &self,
        sheet: &serde_json::Map<String, Value>,
        action_id: &str,
        mode: RollMode,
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
                    mode.as_str().to_string(),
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

pub fn builtin_pack(system_id: &str) -> Result<SystemPack, PackError> {
    match system_id.trim() {
        DEFAULT_SYSTEM_ID | "" => SystemPack::compile(DND5E_MANIFEST_JSON, DND5E_SCRIPT_RHAI),
        other => Err(PackError::UnknownSystem(other.to_string())),
    }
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
            pack.build_roll_expression(&sheet, "skill_stealth", RollMode::Normal)
                .unwrap(),
            "1d20+6"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "skill_stealth", RollMode::Advantage)
                .unwrap(),
            "2d20kh1+6"
        );
        assert_eq!(
            pack.build_roll_expression(&sheet, "check_str", RollMode::Disadvantage)
                .unwrap(),
            "2d20kl1-1"
        );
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
            pack.build_roll_expression(&sheet, &action.id, RollMode::Normal)
                .unwrap();
        }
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
