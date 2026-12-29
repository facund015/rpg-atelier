use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;
use thiserror::Error;

pub const COMPENDIUM_SCHEMA_VERSION: u32 = 2;
pub const CHARACTER_DERIVED_PACK_ID: &str = "campaign-characters";
pub const COMPENDIUM_PACK_SCHEMA_JSON: &str =
    include_str!("../../../schemas/compendium-pack.schema.json");
pub const STANDARD_CATEGORIES: &[&str] = &[
    "classes",
    "subclasses",
    "species",
    "ancestries",
    "backgrounds",
    "items",
    "spells",
    "actions",
    "monsters",
    "feats",
    "traits",
    "tables",
];

pub fn is_character_derived_snapshot(snap: &crate::campaign::CompendiumSnapshot) -> bool {
    snap.source_pack_id.trim() == CHARACTER_DERIVED_PACK_ID
}

struct DerivedDraft {
    display_name: String,
    description: String,
    data: Map<String, Value>,
}

fn normalize_derived_name(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn derived_ascii_slug(normalized_name: &str) -> String {
    let mut out = String::with_capacity(normalized_name.len());
    for ch in normalized_name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

fn concise_derived_summary(description: &str) -> String {
    let first_line = description
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    const MAX_CHARS: usize = 160;
    if first_line.chars().count() <= MAX_CHARS {
        return first_line.to_string();
    }
    let truncated: String = first_line.chars().take(MAX_CHARS - 3).collect();
    format!("{}...", truncated.trim_end())
}

fn classify_action_snapshot_category(action: &crate::combat::SheetAction) -> Option<&'static str> {
    if let Some(src) = action.source_array_key.as_deref() {
        match src {
            "sheet_spells" => return Some("spells"),
            "sheet_features" | "traits" => return Some("feats"),
            "sheet_attacks"
            | "actions"
            | "bonus_actions"
            | "reactions"
            | "legendary_actions" => return Some("actions"),
            _ => {}
        }
    }
    match action.category.trim().to_ascii_lowercase().as_str() {
        "spell" => Some("spells"),
        "feature" | "trait" | "feat" => Some("feats"),
        "attack" | "action" | "bonus_action" | "reaction" | "legendary_action" => Some("actions"),
        _ => None,
    }
}

fn insert_derived_draft(
    buckets: &mut BTreeMap<(String, String), DerivedDraft>,
    category: &str,
    raw_name: &str,
    description: &str,
    data: Map<String, Value>,
) {
    let display_name = raw_name.trim();
    if display_name.is_empty() {
        return;
    }
    let normalized = normalize_derived_name(display_name);
    if normalized.is_empty() {
        return;
    }
    let desc = description.trim();
    let key = (category.to_string(), normalized);
    if let Some(existing) = buckets.get_mut(&key) {
        if existing.display_name.trim().is_empty() {
            existing.display_name = display_name.to_string();
        }
        if desc.len() > existing.description.len() {
            existing.description = desc.to_string();
            existing
                .data
                .insert(String::from("description"), Value::String(desc.to_string()));
        }
        for (k, v) in data {
            if k == "description" {
                continue;
            }
            match existing.data.get(&k) {
                None => {
                    existing.data.insert(k, v);
                }
                Some(Value::Array(cur_arr))
                    if matches!(
                        k.as_str(),
                        "damage_parts"
                            | "upcast_scaling"
                            | "damage_resistances"
                            | "damage_immunities"
                    ) =>
                {
                    if let Value::Array(inc_arr) = &v {
                        if cur_arr.is_empty() && !inc_arr.is_empty() {
                            existing.data.insert(k, v);
                        } else if inc_arr.len() > cur_arr.len() {
                            existing.data.insert(k, v);
                        }
                    }
                }
                Some(Value::String(cur_str)) => {
                    if let Value::String(inc_str) = &v {
                        if cur_str.trim().is_empty() && !inc_str.trim().is_empty() {
                            existing.data.insert(k, v);
                        }
                    }
                }
                _ => {}
            }
        }
    } else {
        let mut merged_data = data;
        if !desc.is_empty() {
            merged_data.insert(String::from("description"), Value::String(desc.to_string()));
        }
        buckets.insert(
            key,
            DerivedDraft {
                display_name: display_name.to_string(),
                description: desc.to_string(),
                data: merged_data,
            },
        );
    }
}

/// Derives deterministic, deduplicated `campaign-characters` compendium snapshots
/// from structured spells, items, feats/traits, and actions on PC actors only.
pub fn derive_campaign_compendium_snapshots(
    actors: &[crate::campaign::ActorRecord],
    now_unix: i64,
) -> Vec<crate::campaign::CompendiumSnapshot> {
    let mut pc_actors: Vec<&crate::campaign::ActorRecord> = actors
        .iter()
        .filter(|a| crate::campaign::extract_actor_kind(&a.sheet_json).eq_ignore_ascii_case("pc"))
        .collect();
    pc_actors.sort_by_key(|a| a.id);

    let mut buckets: BTreeMap<(String, String), DerivedDraft> = BTreeMap::new();
    let empty_derived = Map::new();

    for actor in pc_actors {
        let Ok(sheet) = serde_json::from_str::<Map<String, Value>>(&actor.sheet_json) else {
            continue;
        };

        for action in crate::combat::extract_actor_actions(&sheet, &empty_derived) {
            let Some(category) = classify_action_snapshot_category(&action) else {
                continue;
            };
            let mut data = Map::new();
            let activation = action.activation.trim();
            if !activation.is_empty() {
                data.insert(
                    String::from("activation"),
                    Value::String(activation.to_string()),
                );
            }
            let range = action.range.trim();
            if !range.is_empty() {
                data.insert(String::from("range"), Value::String(range.to_string()));
            }
            if category != "spells" {
                if let Some(bonus) = action.attack_bonus {
                    data.insert(String::from("attack_bonus"), Value::from(bonus));
                }
            }
            if let Some(atk_type) = action
                .attack_type
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                data.insert(
                    String::from("attack_type"),
                    Value::String(atk_type.to_string()),
                );
            }
            if let Some(save_ab) = action
                .save_ability
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                data.insert(
                    String::from("save_ability"),
                    Value::String(save_ab.to_string()),
                );
            }
            if category != "spells" {
                if let Some(save_dc) = action.save_dc {
                    data.insert(String::from("save_dc"), Value::from(save_dc));
                }
            }
            if action.save_half_on_success {
                data.insert(String::from("save_half_on_success"), Value::Bool(true));
            }
            if !action.damage_parts.is_empty() {
                if let Ok(val) = serde_json::to_value(&action.damage_parts) {
                    data.insert(String::from("damage_parts"), val);
                }
            }
            if let Some(heal) = action
                .healing_formula
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                data.insert(
                    String::from("healing_formula"),
                    Value::String(heal.to_string()),
                );
            }
            if let Some(uses_max) = action.uses_max {
                data.insert(String::from("uses_max"), Value::from(uses_max));
            }
            if let Some(recharge) = action
                .recharge
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                data.insert(
                    String::from("recharge"),
                    Value::String(recharge.to_string()),
                );
            }
            if category == "spells" {
                if let Some(level) = action.spell_level {
                    data.insert(String::from("spell_level"), Value::from(level));
                }
                if action.ritual {
                    data.insert(String::from("ritual"), Value::Bool(true));
                }
                if action.concentration {
                    data.insert(String::from("concentration"), Value::Bool(true));
                }
                if !action.upcast_scaling.is_empty() {
                    if let Ok(val) = serde_json::to_value(&action.upcast_scaling) {
                        data.insert(String::from("upcast_scaling"), val);
                    }
                }
                if let Some(note) = action
                    .upcast_note
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    data.insert(String::from("upcast_note"), Value::String(note.to_string()));
                }
            }
            insert_derived_draft(
                &mut buckets,
                category,
                &action.name,
                &action.description,
                data,
            );
        }

        for item in crate::inventory::extract_inventory(&actor.sheet_json) {
            let mut data = Map::new();
            if item.weight > 0.0 && item.weight.is_finite() {
                if let Some(num) = serde_json::Number::from_f64(f64::from(item.weight)) {
                    data.insert(String::from("weight"), Value::Number(num));
                }
            }
            let cost = item.cost.trim();
            if !cost.is_empty() {
                data.insert(String::from("cost"), Value::String(cost.to_string()));
            }
            let item_cat = item.category.trim();
            if !item_cat.is_empty() {
                let item_type_slug = derived_ascii_slug(&item_cat.to_ascii_lowercase());
                if !item_type_slug.is_empty() {
                    data.insert(
                        String::from("item_type"),
                        Value::String(item_type_slug),
                    );
                }
                data.insert(
                    String::from("category"),
                    Value::String(item_cat.to_string()),
                );
            }
            let rarity = item.rarity.trim();
            if !rarity.is_empty() {
                data.insert(String::from("rarity"), Value::String(rarity.to_string()));
            }
            if item.requires_attunement {
                data.insert(String::from("requires_attunement"), Value::Bool(true));
            }
            if !item.damage_resistances.is_empty() {
                if let Ok(val) = serde_json::to_value(&item.damage_resistances) {
                    data.insert(String::from("damage_resistances"), val);
                }
            }
            if !item.damage_immunities.is_empty() {
                if let Ok(val) = serde_json::to_value(&item.damage_immunities) {
                    data.insert(String::from("damage_immunities"), val);
                }
            }
            if !item.bonuses.is_empty() {
                if let Ok(val) = serde_json::to_value(&item.bonuses) {
                    data.insert(String::from("bonuses"), val);
                }
            }
            insert_derived_draft(
                &mut buckets,
                "items",
                &item.name,
                &item.description,
                data,
            );
        }
    }

    let mut base_slug_counts: HashMap<(String, String), usize> = HashMap::new();
    let mut base_slugs: BTreeMap<(String, String), String> = BTreeMap::new();
    for (category, normalized) in buckets.keys() {
        let base = derived_ascii_slug(normalized);
        *base_slug_counts
            .entry((category.clone(), base.clone()))
            .or_insert(0) += 1;
        base_slugs.insert((category.clone(), normalized.clone()), base);
    }

    let mut out = Vec::with_capacity(buckets.len());
    for ((category, normalized), draft) in buckets {
        let base = base_slugs
            .get(&(category.clone(), normalized.clone()))
            .cloned()
            .unwrap_or_default();
        let collides = base_slug_counts
            .get(&(category.clone(), base.clone()))
            .copied()
            .unwrap_or(0)
            > 1;
        let slug = if base.is_empty() || collides {
            let hash = blake3::hash(normalized.as_bytes()).to_hex();
            let hash8 = &hash[..8];
            if base.is_empty() {
                hash8.to_string()
            } else {
                format!("{base}_{hash8}")
            }
        } else {
            base
        };

        let entry = CompendiumEntry {
            id: format!("{category}:{slug}"),
            name: draft.display_name,
            category,
            tags: vec![String::from("character-derived")],
            summary: concise_derived_summary(&draft.description),
            data: Value::Object(draft.data),
            sheet_patch: None,
        };
        if let Ok(snap) =
            crate::campaign::CompendiumSnapshot::from_entry(CHARACTER_DERIVED_PACK_ID, &entry, now_unix)
        {
            out.push(snap);
        }
    }

    out.sort_by(|a, b| {
        a.category
            .cmp(&b.category)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

const MAX_SCAN_DEPTH: usize = 4;
const MAX_ZIP_ENTRY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum CompendiumError {
    #[error("compendium io error at '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid compendium json in '{path}': {source}")]
    Json {
        path: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("invalid compendium archive '{path}': {message}")]
    InvalidArchive { path: String, message: String },
    #[error(
        "unsupported compendium schema version {found} in '{path}' (expected {expected})"
    )]
    UnsupportedSchemaVersion {
        path: String,
        found: u32,
        expected: u32,
    },
    #[error("invalid compendium pack at '{path}': {message}")]
    Validation { path: String, message: String },
    #[error("duplicate compendium pack id '{pack_id}' at '{path}'")]
    DuplicatePackId { pack_id: String, path: String },
    #[error("duplicate entry id '{entry_id}' in pack '{pack_id}' ({file})")]
    DuplicateEntryId {
        pack_id: String,
        entry_id: String,
        file: String,
    },
}

fn default_pack_version() -> String {
    String::from("1.0.0")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompendiumManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub system_id: String,
    #[serde(default = "default_pack_version")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub categories: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompendiumEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub data: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet_patch: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedCompendiumPack {
    pub manifest: CompendiumManifest,
    pub origin: PathBuf,
    pub entries: Vec<CompendiumEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum EntryPayloadLocator {
    #[default]
    Inline,
    FileSpan {
        file_path: PathBuf,
        offset: u64,
        len: usize,
    },
    ZipEntry {
        zip_path: PathBuf,
        archive_entry: String,
        offset: usize,
        len: usize,
    },
}

#[derive(Debug, Clone)]
struct EntryIndexMeta {
    locator: EntryPayloadLocator,
    challenge_rating: Option<String>,
    xp: Option<u64>,
}

/// Extracts `challenge_rating` and `xp` from a creature compendium payload before lazy stripping.
pub fn extract_creature_cr_xp(data: &Value) -> (Option<String>, Option<u64>) {
    let cr = data
        .get("challenge_rating")
        .or_else(|| data.get("cr"))
        .and_then(|v| match v {
            Value::String(s) => {
                let trimmed = s.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            }
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        });
    let xp = data.get("xp").and_then(|v| match v {
        Value::Number(n) => n
            .as_u64()
            .or_else(|| n.as_f64().filter(|f| *f >= 0.0).map(|f| f.round() as u64)),
        Value::String(s) => s
            .chars()
            .filter(|c| !c.is_ascii_whitespace() && *c != ',')
            .collect::<String>()
            .parse::<u64>()
            .ok(),
        _ => None,
    });
    (cr, xp)
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndexedCompendiumEntry {
    pub pack_id: String,
    pub pack_name: String,
    pub pack_version: String,
    pub system_id: String,
    pub edition: Option<String>,
    pub source: Option<String>,
    pub challenge_rating: Option<String>,
    pub xp: Option<u64>,
    pub entry: CompendiumEntry,
    search_blob: String,
    payload_locator: EntryPayloadLocator,
}

fn split_edition_tokens(raw: &str) -> impl Iterator<Item = &str> {
    raw.split(',').map(str::trim).filter(|s| !s.is_empty())
}

impl IndexedCompendiumEntry {
    pub fn composite_key(&self) -> String {
        format!("{}:{}", self.pack_id, self.entry.id)
    }

    pub fn matches_context(&self, system_id: Option<&str>, edition: Option<&str>) -> bool {
        if let Some(sys) = system_id.map(str::trim).filter(|s| !s.is_empty()) {
            if !self.system_id.trim().eq_ignore_ascii_case(sys) {
                return false;
            }
        }
        if let Some(ed) = edition.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(pack_ed) = self.edition.as_deref().map(str::trim).filter(|s| !s.is_empty())
            {
                if !split_edition_tokens(pack_ed).any(|token| token.eq_ignore_ascii_case(ed)) {
                    return false;
                }
            }
        }
        true
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct CompendiumQuery<'a> {
    pub system_id: Option<&'a str>,
    pub edition: Option<&'a str>,
    pub category: Option<&'a str>,
    pub search: &'a str,
}

/// Returns the OS-standard directory where imported external compendium packs are stored.
pub fn default_compendiums_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|h| PathBuf::from(h).join("Library/Application Support"))
        .unwrap_or_else(std::env::temp_dir);

    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("APPDATA").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local/share"))
        })
        .unwrap_or_else(std::env::temp_dir);

    base.join("rpg-atelier").join("compendiums")
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CompendiumItemStatus {
    pub path: PathBuf,
    pub name: String,
    pub is_archive: bool,
    pub system_ids: Vec<String>,
    pub editions: Vec<String>,
    pub pack_count: usize,
    pub entry_count: usize,
    pub pack_ids: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompendiumImportReport {
    pub imported: Vec<String>,
    pub replaced: Vec<String>,
    pub errors: Vec<(PathBuf, String)>,
}

type EntryDedupKey = (String, String, String, String);
type EntryPrecedence = (usize, (u64, u64, u64), Option<SystemTime>);

#[derive(Debug, Default, Clone)]
pub struct CompendiumRegistry {
    packs: Vec<CompendiumManifest>,
    entries: Vec<IndexedCompendiumEntry>,
    item_statuses: Vec<CompendiumItemStatus>,
}

impl CompendiumRegistry {
    /// Loads and indexes valid pack folders and `.zip` archives inside `root` (and per-system subfolders).
    pub fn reload_from_dir(root: &Path) -> Self {
        let mut registry = Self::default();
        if !root.is_dir() {
            return registry;
        }
        let mut children = sorted_visible_children(root);
        children.sort();

        let mut seen_pack_ids = HashSet::new();
        let mut seen_entry_keys: HashMap<EntryDedupKey, EntryPrecedence> = HashMap::new();
        for child_path in children {
            if child_path.is_file() || child_path.join("pack.json").is_file() {
                scan_compendium_item(
                    &mut registry,
                    &mut seen_pack_ids,
                    &mut seen_entry_keys,
                    child_path,
                    None,
                );
            } else if child_path.is_dir() {
                let bucket_name = child_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string);
                let sub_children = sorted_visible_children(&child_path);
                for sub_path in sub_children {
                    scan_compendium_item(
                        &mut registry,
                        &mut seen_pack_ids,
                        &mut seen_entry_keys,
                        sub_path,
                        bucket_name.as_deref(),
                    );
                }
            }
        }

        registry.entries.sort_by(|a, b| {
            a.entry
                .name
                .to_ascii_lowercase()
                .cmp(&b.entry.name.to_ascii_lowercase())
                .then_with(|| a.pack_id.cmp(&b.pack_id))
                .then_with(|| a.entry.id.cmp(&b.entry.id))
        });
        registry
    }

    pub fn from_loaded_packs(packs: Vec<LoadedCompendiumPack>) -> Result<Self, CompendiumError> {
        let mut registry = Self::default();
        let mut seen_pack_ids = HashSet::new();
        let mut seen_entry_keys: HashMap<EntryDedupKey, EntryPrecedence> = HashMap::new();
        for pack in packs {
            if !seen_pack_ids.insert(pack.manifest.id.clone()) {
                return Err(CompendiumError::DuplicatePackId {
                    pack_id: pack.manifest.id,
                    path: pack.origin.display().to_string(),
                });
            }
            registry.push_loaded_pack(pack, None, Vec::new(), &mut seen_entry_keys);
        }
        registry.entries.sort_by(|a, b| {
            a.entry
                .name
                .to_ascii_lowercase()
                .cmp(&b.entry.name.to_ascii_lowercase())
                .then_with(|| a.pack_id.cmp(&b.pack_id))
                .then_with(|| a.entry.id.cmp(&b.entry.id))
        });
        Ok(registry)
    }

    fn push_loaded_pack(
        &mut self,
        pack: LoadedCompendiumPack,
        mtime: Option<SystemTime>,
        metas: Vec<EntryIndexMeta>,
        seen_entry_keys: &mut HashMap<EntryDedupKey, EntryPrecedence>,
    ) {
        let manifest = pack.manifest;
        let semver = parse_semver_tuple(&manifest.version);
        let mut meta_iter = metas.into_iter();
        for entry in pack.entries {
            let (payload_locator, challenge_rating, xp) = match meta_iter.next() {
                Some(meta) => (meta.locator, meta.challenge_rating, meta.xp),
                None => {
                    let (cr, xp) = extract_creature_cr_xp(&entry.data);
                    (EntryPayloadLocator::Inline, cr, xp)
                }
            };
            let search_blob = build_search_blob(&manifest, &entry, challenge_rating.as_deref());
            let dedup_key = entry_dedup_key(&manifest, &entry);
            let indexed = IndexedCompendiumEntry {
                pack_id: manifest.id.clone(),
                pack_name: manifest.name.clone(),
                pack_version: manifest.version.clone(),
                system_id: manifest.system_id.clone(),
                edition: manifest.edition.clone(),
                source: manifest.source.clone(),
                challenge_rating,
                xp,
                entry,
                search_blob,
                payload_locator,
            };
            if let Some(existing) = seen_entry_keys.get_mut(&dedup_key) {
                if (semver, mtime) > (existing.1, existing.2) {
                    self.entries[existing.0] = indexed;
                    existing.1 = semver;
                    existing.2 = mtime;
                }
            } else {
                let idx = self.entries.len();
                self.entries.push(indexed);
                seen_entry_keys.insert(dedup_key, (idx, semver, mtime));
            }
        }
        self.packs.push(manifest);
    }

    pub fn packs(&self) -> &[CompendiumManifest] {
        &self.packs
    }

    pub fn entries(&self) -> &[IndexedCompendiumEntry] {
        &self.entries
    }

    pub fn item_statuses(&self) -> &[CompendiumItemStatus] {
        &self.item_statuses
    }

    pub fn total_packs(&self) -> usize {
        self.packs.len()
    }

    pub fn total_entries(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, pack_id: &str, entry_id: &str) -> Option<&IndexedCompendiumEntry> {
        self.entries
            .iter()
            .find(|item| item.pack_id == pack_id && item.entry.id == entry_id)
    }

    /// Resolves the full payload (`data` and `sheet_patch`) for the entry at `index`.
    pub fn resolve_entry_at(&self, index: usize) -> Result<CompendiumEntry, CompendiumError> {
        let Some(item) = self.entries.get(index) else {
            return Err(CompendiumError::Validation {
                path: String::from("<index>"),
                message: format!("compendium entry index {index} out of bounds"),
            });
        };
        let mut entry = match &item.payload_locator {
            EntryPayloadLocator::Inline => item.entry.clone(),
            EntryPayloadLocator::FileSpan {
                file_path,
                offset,
                len,
            } => {
                let path_str = file_path.display().to_string();
                let mut file = fs::File::open(file_path).map_err(|source| CompendiumError::Io {
                    path: path_str.clone(),
                    source,
                })?;
                file.seek(SeekFrom::Start(*offset))
                    .map_err(|source| CompendiumError::Io {
                        path: path_str.clone(),
                        source,
                    })?;
                let mut buf = vec![0u8; *len];
                file.read_exact(&mut buf).map_err(|source| CompendiumError::Io {
                    path: path_str.clone(),
                    source,
                })?;
                serde_json::from_slice::<CompendiumEntry>(&buf).map_err(|source| {
                    CompendiumError::Json {
                        path: path_str,
                        source,
                    }
                })?
            }
            EntryPayloadLocator::ZipEntry {
                zip_path,
                archive_entry,
                offset,
                len,
            } => {
                let zip_display = zip_path.display().to_string();
                let bytes = fs::read(zip_path).map_err(|source| CompendiumError::Io {
                    path: zip_display.clone(),
                    source,
                })?;
                let archive = ZipArchive::parse(&bytes, &zip_display)?;
                let raw = archive.read_entry(archive_entry, &zip_display)?;
                let Some(slice) = raw.get(*offset..(*offset + *len)) else {
                    return Err(CompendiumError::InvalidArchive {
                        path: format!("{zip_display}!/{archive_entry}"),
                        message: String::from("indexed compendium entry span out of bounds"),
                    });
                };
                serde_json::from_slice::<CompendiumEntry>(slice).map_err(|source| {
                    CompendiumError::Json {
                        path: format!("{zip_display}!/{archive_entry}"),
                        source,
                    }
                })?
            }
        };
        if entry.category.trim().is_empty() {
            entry.category = item.entry.category.clone();
        }
        Ok(entry)
    }

    /// Resolves the full payload for an indexed entry by `pack_id` and `entry_id`.
    pub fn resolve_entry(
        &self,
        pack_id: &str,
        entry_id: &str,
    ) -> Result<CompendiumEntry, CompendiumError> {
        let Some(idx) = self
            .entries
            .iter()
            .position(|item| item.pack_id == pack_id && item.entry.id == entry_id)
        else {
            return Err(CompendiumError::Validation {
                path: format!("{pack_id}:{entry_id}"),
                message: format!("compendium entry '{pack_id}:{entry_id}' not found"),
            });
        };
        self.resolve_entry_at(idx)
    }

    /// Counts entries matching `(system_id, edition)` without allocating.
    pub fn count_matching(&self, system_id: Option<&str>, edition: Option<&str>) -> usize {
        self.entries
            .iter()
            .filter(|item| item.matches_context(system_id, edition))
            .count()
    }

    /// Returns matching indices into `entries()` for `q` without cloning entry payloads.
    pub fn query_indices(&self, q: &CompendiumQuery<'_>) -> Vec<usize> {
        let tokens: Vec<String> = q
            .search
            .split_whitespace()
            .map(str::to_ascii_lowercase)
            .filter(|t| !t.is_empty())
            .collect();
        let cat_filter = q.category.map(str::trim).filter(|c| !c.is_empty());

        self.entries
            .iter()
            .enumerate()
            .filter(|(_, item)| item.matches_context(q.system_id, q.edition))
            .filter(|(_, item)| {
                cat_filter.is_none_or(|cat| item.entry.category.eq_ignore_ascii_case(cat))
            })
            .filter(|(_, item)| {
                tokens
                    .iter()
                    .all(|tok| item.search_blob.contains(tok.as_str()))
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    pub fn query(&self, q: &CompendiumQuery<'_>) -> Vec<&IndexedCompendiumEntry> {
        self.query_indices(q)
            .into_iter()
            .map(|idx| &self.entries[idx])
            .collect()
    }

    pub fn categories_for(&self, system_id: Option<&str>, edition: Option<&str>) -> Vec<String> {
        let mut cats = BTreeSet::new();
        for item in &self.entries {
            if item.matches_context(system_id, edition) {
                cats.insert(item.entry.category.clone());
            }
        }
        cats.into_iter().collect()
    }
}

/// Validates and copies selected compendium folders or `.zip` archives into `dest_root`.
pub fn import_compendium_sources(
    dest_root: &Path,
    sources: &[PathBuf],
) -> CompendiumImportReport {
    let mut report = CompendiumImportReport::default();
    if let Err(source) = fs::create_dir_all(dest_root) {
        report.errors.push((
            dest_root.to_path_buf(),
            CompendiumError::Io {
                path: dest_root.display().to_string(),
                source,
            }
            .to_string(),
        ));
        return report;
    }

    for src in sources {
        if let Err(err) = load_packs_from_path(src) {
            report.errors.push((src.clone(), err.to_string()));
            continue;
        }
        if src.is_file() {
            match copy_zip_into_dest(src, dest_root) {
                Ok((label, replaced)) => {
                    report.imported.push(label);
                    record_replaced_ids(&mut report.replaced, replaced);
                }
                Err(err) => report.errors.push((src.clone(), err.to_string())),
            }
            continue;
        }
        if src.join("pack.json").is_file() {
            match copy_pack_dir_into_dest(src, dest_root) {
                Ok((pack_id, replaced)) => {
                    report.imported.push(pack_id);
                    record_replaced_ids(&mut report.replaced, replaced);
                }
                Err(err) => report.errors.push((src.clone(), err.to_string())),
            }
            continue;
        }

        let mut pack_dirs = Vec::new();
        let mut zip_files = Vec::new();
        if let Err(err) = discover_pack_sources(src, 0, &mut pack_dirs, &mut zip_files) {
            report.errors.push((src.clone(), err.to_string()));
            continue;
        }
        for pack_dir in pack_dirs {
            match copy_pack_dir_into_dest(&pack_dir, dest_root) {
                Ok((pack_id, replaced)) => {
                    report.imported.push(pack_id);
                    record_replaced_ids(&mut report.replaced, replaced);
                }
                Err(err) => report.errors.push((pack_dir, err.to_string())),
            }
        }
        for zip_path in zip_files {
            match copy_zip_into_dest(&zip_path, dest_root) {
                Ok((label, replaced)) => {
                    report.imported.push(label);
                    record_replaced_ids(&mut report.replaced, replaced);
                }
                Err(err) => report.errors.push((zip_path, err.to_string())),
            }
        }
    }

    report
}

fn record_replaced_ids(dest: &mut Vec<String>, ids: Vec<String>) {
    for id in ids {
        if !dest.contains(&id) {
            dest.push(id);
        }
    }
}

/// Removes an installed pack folder or `.zip` inside `dest_root` (top-level or per-system subfolder).
pub fn remove_compendium_item(
    dest_root: &Path,
    item_path: &Path,
) -> Result<bool, CompendiumError> {
    if !item_path.exists() {
        return Ok(false);
    }
    let canon_root = fs::canonicalize(dest_root).map_err(|source| CompendiumError::Io {
        path: dest_root.display().to_string(),
        source,
    })?;
    let canon_item = fs::canonicalize(item_path).map_err(|source| CompendiumError::Io {
        path: item_path.display().to_string(),
        source,
    })?;
    let is_depth_1 = canon_item.parent() == Some(canon_root.as_path());
    let is_depth_2 = canon_item.parent().and_then(Path::parent) == Some(canon_root.as_path());
    if !is_depth_1 && !is_depth_2 {
        return Err(CompendiumError::Validation {
            path: item_path.display().to_string(),
            message: String::from("item is outside the default compendium directory"),
        });
    }
    if canon_item.is_dir() {
        fs::remove_dir_all(&canon_item).map_err(|source| CompendiumError::Io {
            path: canon_item.display().to_string(),
            source,
        })?;
    } else {
        fs::remove_file(&canon_item).map_err(|source| CompendiumError::Io {
            path: canon_item.display().to_string(),
            source,
        })?;
    }
    if is_depth_2 {
        if let Some(system_dir) = canon_item.parent() {
            if fs::read_dir(system_dir)
                .map(|mut it| it.next().is_none())
                .unwrap_or(false)
            {
                let _ = fs::remove_dir(system_dir);
            }
        }
    }
    Ok(true)
}

fn sorted_visible_children(dir: &Path) -> Vec<PathBuf> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut children: Vec<PathBuf> = read_dir
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.starts_with('.'))
        })
        .collect();
    children.sort();
    children
}

fn entry_dedup_key(manifest: &CompendiumManifest, entry: &CompendiumEntry) -> EntryDedupKey {
    (
        manifest.system_id.trim().to_ascii_lowercase(),
        manifest
            .edition
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_ascii_lowercase(),
        entry.category.trim().to_ascii_lowercase(),
        entry.id.trim().to_ascii_lowercase(),
    )
}

fn parse_semver_tuple(raw: &str) -> (u64, u64, u64) {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.').map(|p| p.trim().parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn item_modified_time(path: &Path) -> Option<SystemTime> {
    let target = if path.is_dir() {
        let manifest = path.join("pack.json");
        if manifest.is_file() {
            manifest
        } else {
            path.to_path_buf()
        }
    } else {
        path.to_path_buf()
    };
    fs::metadata(target).and_then(|m| m.modified()).ok()
}

fn scan_compendium_item(
    registry: &mut CompendiumRegistry,
    seen_pack_ids: &mut HashSet<String>,
    seen_entry_keys: &mut HashMap<EntryDedupKey, EntryPrecedence>,
    item_path: PathBuf,
    fallback_system: Option<&str>,
) {
    let name = item_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| item_path.display().to_string());
    let mut status = CompendiumItemStatus {
        path: item_path.clone(),
        name,
        is_archive: item_path.is_file(),
        ..Default::default()
    };
    let mtime = item_modified_time(&item_path);
    let mut sys_set = BTreeSet::new();
    let mut ed_set = BTreeSet::new();
    match load_packs_for_index_from_path(&item_path) {
        Ok(loaded_packs) => {
            let mut dup_err: Option<String> = None;
            let mut accepted = Vec::with_capacity(loaded_packs.len());
            for (pack, locators) in loaded_packs {
                sys_set.insert(pack.manifest.system_id.clone());
                if let Some(ed) = pack
                    .manifest
                    .edition
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    for token in split_edition_tokens(ed) {
                        ed_set.insert(token.to_string());
                    }
                }
                if !seen_pack_ids.insert(pack.manifest.id.clone()) {
                    dup_err = Some(format!(
                        "duplicate compendium pack id '{}'",
                        pack.manifest.id
                    ));
                    continue;
                }
                accepted.push((pack, locators));
            }
            for (pack, locators) in accepted {
                status.pack_count += 1;
                status.entry_count += pack.entries.len();
                status.pack_ids.push(pack.manifest.id.clone());
                registry.push_loaded_pack(pack, mtime, locators, seen_entry_keys);
            }
            status.error = dup_err;
        }
        Err(err) => {
            status.error = Some(err.to_string());
            if let Some(sys) = fallback_system.filter(|s| !s.is_empty() && *s != "_multi") {
                sys_set.insert(sys.to_string());
            }
        }
    }
    status.system_ids = sys_set.into_iter().collect();
    status.editions = ed_set.into_iter().collect();
    registry.item_statuses.push(status);
}

fn sanitize_system_bucket(system_id: &str) -> String {
    let mut out = String::with_capacity(system_id.len());
    for ch in system_id.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_') && !out.is_empty() {
            out.push(ch);
        }
    }
    if out.is_empty() || out == "_multi" {
        String::from("other")
    } else {
        out
    }
}

fn collect_installed_items(dest_root: &Path) -> Vec<PathBuf> {
    let mut items = Vec::new();
    for child in sorted_visible_children(dest_root) {
        if child.is_file() || child.join("pack.json").is_file() {
            items.push(child);
        } else if child.is_dir() {
            items.extend(sorted_visible_children(&child));
        }
    }
    items
}

fn write_loaded_pack_to_dir(
    pack: &LoadedCompendiumPack,
    dest_root: &Path,
) -> Result<PathBuf, CompendiumError> {
    let pack_id = &pack.manifest.id;
    let bucket_dir = dest_root.join(sanitize_system_bucket(&pack.manifest.system_id));
    fs::create_dir_all(&bucket_dir).map_err(|source| CompendiumError::Io {
        path: bucket_dir.display().to_string(),
        source,
    })?;
    let dest = bucket_dir.join(pack_id);
    let staging = bucket_dir.join(format!(".tmp-unpack-{}-{}", pack_id, std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    let write_res: Result<(), CompendiumError> = (|| {
        fs::create_dir_all(&staging).map_err(|source| CompendiumError::Io {
            path: staging.display().to_string(),
            source,
        })?;
        let manifest_bytes =
            serde_json::to_vec_pretty(&pack.manifest).map_err(|source| CompendiumError::Json {
                path: staging.join("pack.json").display().to_string(),
                source,
            })?;
        fs::write(staging.join("pack.json"), manifest_bytes).map_err(|source| {
            CompendiumError::Io {
                path: staging.join("pack.json").display().to_string(),
                source,
            }
        })?;

        for (category_key, rel_path) in &pack.manifest.categories {
            let clean_rel = clean_relative_json_path(rel_path, "pack.json")?;
            let target = staging.join(&clean_rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|source| CompendiumError::Io {
                    path: parent.display().to_string(),
                    source,
                })?;
            }
            let cat_entries: Vec<&CompendiumEntry> = pack
                .entries
                .iter()
                .filter(|e| e.category.eq_ignore_ascii_case(category_key))
                .collect();
            let bytes =
                serde_json::to_vec_pretty(&cat_entries).map_err(|source| CompendiumError::Json {
                    path: target.display().to_string(),
                    source,
                })?;
            fs::write(&target, bytes).map_err(|source| CompendiumError::Io {
                path: target.display().to_string(),
                source,
            })?;
        }
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }
    if let Err(err) = replace_dest_from_staging(&staging, &dest) {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }
    Ok(dest)
}

fn remove_conflicting_installed_packs(
    dest_root: &Path,
    incoming_pack_ids: &HashSet<String>,
    skip_path: Option<&Path>,
) -> Result<Vec<String>, CompendiumError> {
    let mut replaced = Vec::new();
    for item in collect_installed_items(dest_root) {
        if skip_path.is_some_and(|skip| paths_same_location(&item, skip)) {
            continue;
        }
        let Ok(loaded) = load_packs_from_path(&item) else {
            continue;
        };
        let mut overlapping = Vec::new();
        let mut remaining = Vec::new();
        for pack in loaded {
            if incoming_pack_ids.contains(&pack.manifest.id) {
                overlapping.push(pack.manifest.id);
            } else {
                remaining.push(pack);
            }
        }
        if overlapping.is_empty() {
            continue;
        }
        if item.is_file() {
            for pack in &remaining {
                write_loaded_pack_to_dir(pack, dest_root)?;
            }
            fs::remove_file(&item).map_err(|source| CompendiumError::Io {
                path: item.display().to_string(),
                source,
            })?;
        } else if item.is_dir() {
            fs::remove_dir_all(&item).map_err(|source| CompendiumError::Io {
                path: item.display().to_string(),
                source,
            })?;
        }
        if let Some(parent) = item.parent() {
            if parent != dest_root
                && fs::read_dir(parent)
                    .map(|mut it| it.next().is_none())
                    .unwrap_or(false)
            {
                let _ = fs::remove_dir(parent);
            }
        }
        record_replaced_ids(&mut replaced, overlapping);
    }
    Ok(replaced)
}

fn copy_zip_into_dest(src: &Path, dest_root: &Path) -> Result<(String, Vec<String>), CompendiumError> {
    let packs = load_packs_from_zip(src)?;
    let incoming_ids: HashSet<String> = packs.iter().map(|p| p.manifest.id.clone()).collect();
    let systems: BTreeSet<String> = packs
        .iter()
        .map(|p| sanitize_system_bucket(&p.manifest.system_id))
        .collect();
    let bucket = if systems.len() == 1 {
        systems.into_iter().next().unwrap_or_else(|| String::from("other"))
    } else {
        String::from("_multi")
    };
    let bucket_dir = dest_root.join(bucket);
    fs::create_dir_all(&bucket_dir).map_err(|source| CompendiumError::Io {
        path: bucket_dir.display().to_string(),
        source,
    })?;

    let file_name = src.file_name().ok_or_else(|| CompendiumError::Validation {
        path: src.display().to_string(),
        message: String::from("missing archive file name"),
    })?;
    let label = file_name.to_string_lossy().to_string();
    let dest = bucket_dir.join(file_name);
    if paths_same_location(src, &dest) {
        let replaced = remove_conflicting_installed_packs(dest_root, &incoming_ids, Some(&dest))?;
        return Ok((label, replaced));
    }

    let mut replaced = Vec::new();
    if dest.exists() {
        if let Ok(existing_packs) = load_packs_from_path(&dest) {
            let overlapping: Vec<String> = existing_packs
                .iter()
                .filter(|p| incoming_ids.contains(&p.manifest.id))
                .map(|p| p.manifest.id.clone())
                .collect();
            for pack in existing_packs
                .iter()
                .filter(|p| !incoming_ids.contains(&p.manifest.id))
            {
                write_loaded_pack_to_dir(pack, dest_root)?;
            }
            record_replaced_ids(&mut replaced, overlapping);
        }
    }

    let staging = bucket_dir.join(format!(".tmp-import-{}-{}", std::process::id(), label));
    let _ = fs::remove_file(&staging);
    if let Err(source) = fs::copy(src, &staging) {
        let _ = fs::remove_file(&staging);
        return Err(CompendiumError::Io {
            path: staging.display().to_string(),
            source,
        });
    }
    if let Err(err) = replace_dest_from_staging(&staging, &dest) {
        let _ = fs::remove_file(&staging);
        return Err(err);
    }
    let removed = remove_conflicting_installed_packs(dest_root, &incoming_ids, Some(&dest))?;
    record_replaced_ids(&mut replaced, removed);
    Ok((label, replaced))
}

fn copy_pack_dir_into_dest(
    src: &Path,
    dest_root: &Path,
) -> Result<(String, Vec<String>), CompendiumError> {
    let pack = load_pack_from_dir(src)?;
    let pack_id = pack.manifest.id;
    let incoming_ids = HashSet::from([pack_id.clone()]);
    let bucket_dir = dest_root.join(sanitize_system_bucket(&pack.manifest.system_id));
    fs::create_dir_all(&bucket_dir).map_err(|source| CompendiumError::Io {
        path: bucket_dir.display().to_string(),
        source,
    })?;
    let dest = bucket_dir.join(&pack_id);
    if paths_same_location(src, &dest) {
        let replaced = remove_conflicting_installed_packs(dest_root, &incoming_ids, Some(&dest))?;
        return Ok((pack_id, replaced));
    }
    if let Ok(canon_src) = fs::canonicalize(src) {
        if let Ok(canon_bucket) = fs::canonicalize(&bucket_dir) {
            if canon_bucket.join(&pack_id).starts_with(&canon_src) {
                return Err(CompendiumError::Validation {
                    path: src.display().to_string(),
                    message: String::from("cannot copy a directory into itself"),
                });
            }
        }
    }
    let mut replaced = Vec::new();
    if dest.exists() {
        if let Ok(existing_packs) = load_packs_from_path(&dest) {
            let overlapping: Vec<String> = existing_packs
                .iter()
                .filter(|p| incoming_ids.contains(&p.manifest.id))
                .map(|p| p.manifest.id.clone())
                .collect();
            record_replaced_ids(&mut replaced, overlapping);
        }
    }
    let staging = bucket_dir.join(format!(".tmp-import-{}-{}", pack_id, std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    if let Err(err) = copy_dir_filtered(src, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }
    if let Err(err) = replace_dest_from_staging(&staging, &dest) {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }
    let removed = remove_conflicting_installed_packs(dest_root, &incoming_ids, Some(&dest))?;
    record_replaced_ids(&mut replaced, removed);
    Ok((pack_id, replaced))
}

fn copy_dir_filtered(src: &Path, dst: &Path) -> Result<(), CompendiumError> {
    fs::create_dir_all(dst).map_err(|source| CompendiumError::Io {
        path: dst.display().to_string(),
        source,
    })?;
    let entries = fs::read_dir(src).map_err(|source| CompendiumError::Io {
        path: src.display().to_string(),
        source,
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|source| CompendiumError::Io {
            path: src.display().to_string(),
            source,
        })?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let file_type = entry.file_type().map_err(|source| CompendiumError::Io {
            path: entry.path().display().to_string(),
            source,
        })?;
        if file_type.is_symlink() {
            continue;
        }
        let child_src = entry.path();
        let child_dst = dst.join(name);
        if file_type.is_dir() {
            copy_dir_filtered(&child_src, &child_dst)?;
        } else if file_type.is_file() {
            fs::copy(&child_src, &child_dst).map_err(|source| CompendiumError::Io {
                path: child_dst.display().to_string(),
                source,
            })?;
        }
    }
    Ok(())
}

fn replace_dest_from_staging(staging: &Path, dest: &Path) -> Result<(), CompendiumError> {
    if dest.exists() {
        if dest.is_dir() {
            fs::remove_dir_all(dest).map_err(|source| CompendiumError::Io {
                path: dest.display().to_string(),
                source,
            })?;
        } else {
            fs::remove_file(dest).map_err(|source| CompendiumError::Io {
                path: dest.display().to_string(),
                source,
            })?;
        }
    }
    fs::rename(staging, dest).map_err(|source| CompendiumError::Io {
        path: dest.display().to_string(),
        source,
    })?;
    Ok(())
}

fn paths_same_location(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => normalize_path(a) == normalize_path(b),
    }
}

/// Loads one or more validated compendium packs from a directory, source tree, or `.zip` archive.
pub fn load_packs_from_path(path: impl AsRef<Path>) -> Result<Vec<LoadedCompendiumPack>, CompendiumError> {
    load_packs_from_path_inner(path.as_ref(), false)
        .map(|items| items.into_iter().map(|(pack, _)| pack).collect())
}

fn load_packs_for_index_from_path(
    path: &Path,
) -> Result<Vec<(LoadedCompendiumPack, Vec<EntryIndexMeta>)>, CompendiumError> {
    load_packs_from_path_inner(path, true)
}

fn load_packs_from_path_inner(
    path: &Path,
    strip_payload: bool,
) -> Result<Vec<(LoadedCompendiumPack, Vec<EntryIndexMeta>)>, CompendiumError> {
    let meta = fs::metadata(path).map_err(|source| CompendiumError::Io {
        path: path.display().to_string(),
        source,
    })?;

    if meta.is_file() {
        let is_zip = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if !is_zip {
            return Err(CompendiumError::Validation {
                path: path.display().to_string(),
                message: String::from("compendium mount file must be a .zip archive"),
            });
        }
        return load_packs_from_zip_inner(path, strip_payload);
    }

    if !meta.is_dir() {
        return Err(CompendiumError::Validation {
            path: path.display().to_string(),
            message: String::from("compendium path must be a directory or .zip archive"),
        });
    }

    if path.join("pack.json").is_file() {
        return Ok(vec![load_pack_from_dir_inner(path, strip_payload)?]);
    }

    let mut pack_dirs = Vec::new();
    let mut zip_files = Vec::new();
    discover_pack_sources(path, 0, &mut pack_dirs, &mut zip_files)?;
    if pack_dirs.is_empty() && zip_files.is_empty() {
        return Err(CompendiumError::Validation {
            path: path.display().to_string(),
            message: String::from("no pack.json manifest or .zip pack archive found"),
        });
    }

    let mut packs = Vec::new();
    let mut seen_ids = HashSet::new();
    for dir in pack_dirs {
        let (pack, locators) = load_pack_from_dir_inner(&dir, strip_payload)?;
        if !seen_ids.insert(pack.manifest.id.clone()) {
            return Err(CompendiumError::DuplicatePackId {
                pack_id: pack.manifest.id,
                path: dir.display().to_string(),
            });
        }
        packs.push((pack, locators));
    }
    for zip_path in zip_files {
        for (pack, locators) in load_packs_from_zip_inner(&zip_path, strip_payload)? {
            if !seen_ids.insert(pack.manifest.id.clone()) {
                return Err(CompendiumError::DuplicatePackId {
                    pack_id: pack.manifest.id,
                    path: zip_path.display().to_string(),
                });
            }
            packs.push((pack, locators));
        }
    }
    Ok(packs)
}

fn discover_pack_sources(
    dir: &Path,
    depth: usize,
    pack_dirs: &mut Vec<PathBuf>,
    zip_files: &mut Vec<PathBuf>,
) -> Result<(), CompendiumError> {
    if depth > MAX_SCAN_DEPTH {
        return Ok(());
    }
    let mut children = fs::read_dir(dir)
        .map_err(|source| CompendiumError::Io {
            path: dir.display().to_string(),
            source,
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|source| CompendiumError::Io {
            path: dir.display().to_string(),
            source,
        })?;
    children.sort_by_key(|entry| entry.file_name());

    for entry in children {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        let child_path = entry.path();
        if child_path.is_dir() {
            if child_path.join("pack.json").is_file() {
                pack_dirs.push(child_path);
            } else {
                discover_pack_sources(&child_path, depth + 1, pack_dirs, zip_files)?;
            }
        } else if child_path.is_file()
            && child_path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            zip_files.push(child_path);
        }
    }
    Ok(())
}

fn load_pack_from_dir(dir: &Path) -> Result<LoadedCompendiumPack, CompendiumError> {
    load_pack_from_dir_inner(dir, false).map(|(pack, _)| pack)
}

fn load_pack_from_dir_inner(
    dir: &Path,
    strip_payload: bool,
) -> Result<(LoadedCompendiumPack, Vec<EntryIndexMeta>), CompendiumError> {
    let manifest_path = dir.join("pack.json");
    let manifest_bytes = fs::read(&manifest_path).map_err(|source| CompendiumError::Io {
        path: manifest_path.display().to_string(),
        source,
    })?;
    let manifest_display = manifest_path.display().to_string();
    let manifest = parse_and_validate_manifest(&manifest_bytes, &manifest_display)?;

    let mut entries = Vec::new();
    let mut locators = Vec::new();
    let mut seen_entry_ids = HashSet::new();
    for (category_key, rel_path) in &manifest.categories {
        let entry_path = resolve_safe_relative_path(dir, rel_path, &manifest_display)?;
        let entry_display = entry_path.display().to_string();
        let bytes = fs::read(&entry_path).map_err(|source| CompendiumError::Io {
            path: entry_display.clone(),
            source,
        })?;
        let before = entries.len();
        append_validated_category_entries(
            &manifest.id,
            category_key,
            &entry_display,
            &bytes,
            &mut seen_entry_ids,
            &mut entries,
        )?;
        let added = entries.len() - before;
        if strip_payload {
            let spans = scan_json_array_element_spans(&bytes);
            if let Some(spans) = spans.filter(|s| s.len() == added) {
                for (entry, (start, end)) in entries[before..].iter_mut().zip(spans) {
                    let (challenge_rating, xp) = extract_creature_cr_xp(&entry.data);
                    entry.data = Value::Null;
                    entry.sheet_patch = None;
                    locators.push(EntryIndexMeta {
                        locator: EntryPayloadLocator::FileSpan {
                            file_path: entry_path.clone(),
                            offset: start as u64,
                            len: end - start,
                        },
                        challenge_rating,
                        xp,
                    });
                }
            } else {
                for entry in &entries[before..] {
                    let (challenge_rating, xp) = extract_creature_cr_xp(&entry.data);
                    locators.push(EntryIndexMeta {
                        locator: EntryPayloadLocator::Inline,
                        challenge_rating,
                        xp,
                    });
                }
            }
        }
    }

    Ok((
        LoadedCompendiumPack {
            manifest,
            origin: dir.to_path_buf(),
            entries,
        },
        locators,
    ))
}

fn load_packs_from_zip(zip_path: &Path) -> Result<Vec<LoadedCompendiumPack>, CompendiumError> {
    load_packs_from_zip_inner(zip_path, false)
        .map(|items| items.into_iter().map(|(pack, _)| pack).collect())
}

fn load_packs_from_zip_inner(
    zip_path: &Path,
    strip_payload: bool,
) -> Result<Vec<(LoadedCompendiumPack, Vec<EntryIndexMeta>)>, CompendiumError> {
    let zip_display = zip_path.display().to_string();
    let bytes = fs::read(zip_path).map_err(|source| CompendiumError::Io {
        path: zip_display.clone(),
        source,
    })?;
    let archive = ZipArchive::parse(&bytes, &zip_display)?;

    let mut manifest_names: Vec<String> = archive
        .entries
        .keys()
        .filter(|name| *name == "pack.json" || name.ends_with("/pack.json"))
        .cloned()
        .collect();
    manifest_names.sort();

    if manifest_names.is_empty() {
        return Err(CompendiumError::Validation {
            path: zip_display,
            message: String::from("zip archive does not contain pack.json"),
        });
    }

    let mut packs = Vec::with_capacity(manifest_names.len());
    let mut seen_pack_ids = HashSet::new();

    for manifest_name in manifest_names {
        let full_manifest_path = format!("{zip_display}!/{manifest_name}");
        let manifest_bytes = archive.read_entry(&manifest_name, &zip_display)?;
        let manifest = parse_and_validate_manifest(&manifest_bytes, &full_manifest_path)?;
        if !seen_pack_ids.insert(manifest.id.clone()) {
            return Err(CompendiumError::DuplicatePackId {
                pack_id: manifest.id,
                path: full_manifest_path,
            });
        }

        let base_dir = manifest_name
            .rsplit_once('/')
            .map(|(dir, _)| dir)
            .unwrap_or("");
        let mut entries = Vec::new();
        let mut locators = Vec::new();
        let mut seen_entry_ids = HashSet::new();

        for (category_key, rel_path) in &manifest.categories {
            let clean_rel = clean_relative_json_path(rel_path, &full_manifest_path)?;
            let archive_entry_name = if base_dir.is_empty() {
                clean_rel
            } else {
                format!("{base_dir}/{clean_rel}")
            };
            let entry_display = format!("{zip_display}!/{archive_entry_name}");
            let entry_bytes = archive.read_entry(&archive_entry_name, &zip_display)?;
            let before = entries.len();
            append_validated_category_entries(
                &manifest.id,
                category_key,
                &entry_display,
                &entry_bytes,
                &mut seen_entry_ids,
                &mut entries,
            )?;
            let added = entries.len() - before;
            if strip_payload {
                let spans = scan_json_array_element_spans(&entry_bytes);
                if let Some(spans) = spans.filter(|s| s.len() == added) {
                    for (entry, (start, end)) in entries[before..].iter_mut().zip(spans) {
                        let (challenge_rating, xp) = extract_creature_cr_xp(&entry.data);
                        entry.data = Value::Null;
                        entry.sheet_patch = None;
                        locators.push(EntryIndexMeta {
                            locator: EntryPayloadLocator::ZipEntry {
                                zip_path: zip_path.to_path_buf(),
                                archive_entry: archive_entry_name.clone(),
                                offset: start,
                                len: end - start,
                            },
                            challenge_rating,
                            xp,
                        });
                    }
                } else {
                    for entry in &entries[before..] {
                        let (challenge_rating, xp) = extract_creature_cr_xp(&entry.data);
                        locators.push(EntryIndexMeta {
                            locator: EntryPayloadLocator::Inline,
                            challenge_rating,
                            xp,
                        });
                    }
                }
            }
        }

        packs.push((
            LoadedCompendiumPack {
                manifest,
                origin: zip_path.to_path_buf(),
                entries,
            },
            locators,
        ));
    }

    Ok(packs)
}

fn scan_json_array_element_spans(bytes: &[u8]) -> Option<Vec<(usize, usize)>> {
    let mut i = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if bytes.get(i).copied() != Some(b'[') {
        return None;
    }
    i += 1;

    let mut spans = Vec::new();
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let b = *bytes.get(i)?;
        if b == b']' {
            return Some(spans);
        }

        let elem_start = i;
        let mut depth = 0usize;
        let mut in_string = false;
        let mut escape = false;
        let mut elem_end = None;

        while i < bytes.len() {
            let cur = bytes[i];
            if in_string {
                if escape {
                    escape = false;
                } else if cur == b'\\' {
                    escape = true;
                } else if cur == b'"' {
                    in_string = false;
                    if depth == 0 {
                        elem_end = Some(i + 1);
                        i += 1;
                        break;
                    }
                }
            } else if cur == b'"' {
                in_string = true;
            } else if cur == b'{' || cur == b'[' {
                depth += 1;
            } else if cur == b'}' || cur == b']' {
                if depth == 0 {
                    if cur == b']' {
                        let mut end = i;
                        while end > elem_start && bytes[end - 1].is_ascii_whitespace() {
                            end -= 1;
                        }
                        if end > elem_start {
                            spans.push((elem_start, end));
                        }
                        return Some(spans);
                    }
                    return None;
                }
                depth -= 1;
                if depth == 0 {
                    elem_end = Some(i + 1);
                    i += 1;
                    break;
                }
            } else if depth == 0 && (cur == b',' || cur.is_ascii_whitespace()) {
                elem_end = Some(i);
                break;
            }
            i += 1;
        }

        let end = elem_end?;
        spans.push((elem_start, end));
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        match bytes.get(i).copied() {
            Some(b',') => i += 1,
            Some(b']') => return Some(spans),
            _ => return None,
        }
    }
}

fn parse_and_validate_manifest(
    bytes: &[u8],
    path_display: &str,
) -> Result<CompendiumManifest, CompendiumError> {
    let manifest: CompendiumManifest =
        serde_json::from_slice(bytes).map_err(|source| CompendiumError::Json {
            path: path_display.to_string(),
            source,
        })?;
    if manifest.schema_version != COMPENDIUM_SCHEMA_VERSION {
        return Err(CompendiumError::UnsupportedSchemaVersion {
            path: path_display.to_string(),
            found: manifest.schema_version,
            expected: COMPENDIUM_SCHEMA_VERSION,
        });
    }
    if !is_valid_pack_id(&manifest.id) {
        return Err(CompendiumError::Validation {
            path: path_display.to_string(),
            message: format!(
                "pack id '{}' must match ^[a-z0-9][a-z0-9_-]*$",
                manifest.id
            ),
        });
    }
    if manifest.name.trim().is_empty() {
        return Err(CompendiumError::Validation {
            path: path_display.to_string(),
            message: String::from("pack name must not be blank"),
        });
    }
    if manifest.system_id.trim().is_empty() {
        return Err(CompendiumError::Validation {
            path: path_display.to_string(),
            message: String::from("system_id must not be blank"),
        });
    }
    if manifest.categories.is_empty() {
        return Err(CompendiumError::Validation {
            path: path_display.to_string(),
            message: String::from("pack manifest must declare at least one category file"),
        });
    }
    for (category_key, rel_path) in &manifest.categories {
        if category_key.trim().is_empty() {
            return Err(CompendiumError::Validation {
                path: path_display.to_string(),
                message: String::from("category key must not be blank"),
            });
        }
        let _ = clean_relative_json_path(rel_path, path_display)?;
    }
    Ok(manifest)
}

fn append_validated_category_entries(
    pack_id: &str,
    category_key: &str,
    file_display: &str,
    bytes: &[u8],
    seen_entry_ids: &mut HashSet<String>,
    out: &mut Vec<CompendiumEntry>,
) -> Result<(), CompendiumError> {
    let parsed: Vec<CompendiumEntry> =
        serde_json::from_slice(bytes).map_err(|source| CompendiumError::Json {
            path: file_display.to_string(),
            source,
        })?;
    for mut entry in parsed {
        if entry.id.trim().is_empty() {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: String::from("compendium entry id must not be blank"),
            });
        }
        if entry.name.trim().is_empty() {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: format!("entry '{}' name must not be blank", entry.id),
            });
        }
        if entry.category.trim().is_empty() {
            entry.category = category_key.to_string();
        } else if !entry.category.trim().eq_ignore_ascii_case(category_key) {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: format!(
                    "entry '{}' category '{}' does not match manifest category '{}'",
                    entry.id, entry.category, category_key
                ),
            });
        }
        if !seen_entry_ids.insert(entry.id.clone()) {
            return Err(CompendiumError::DuplicateEntryId {
                pack_id: pack_id.to_string(),
                entry_id: entry.id,
                file: file_display.to_string(),
            });
        }
        validate_v2_entry(&entry, file_display)?;
        out.push(entry);
    }
    Ok(())
}

fn reject_deprecated_keys(
    obj: &Map<String, Value>,
    keys: &[&str],
    entry_id: &str,
    context: &str,
    file_display: &str,
) -> Result<(), CompendiumError> {
    for &key in keys {
        if obj.contains_key(key) {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: format!(
                    "entry '{entry_id}' ({context}) uses deprecated v1 key '{key}' (schema_version 2 required)"
                ),
            });
        }
    }
    Ok(())
}

fn validate_v2_formulas(
    obj: &Map<String, Value>,
    entry_id: &str,
    context: &str,
    file_display: &str,
) -> Result<(), CompendiumError> {
    if let Some(parts_val) = obj.get("damage_parts").filter(|v| !v.is_null()) {
        let Some(parts) = parts_val.as_array() else {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: format!("entry '{entry_id}' ({context}) field 'damage_parts' must be an array"),
            });
        };
        for part in parts {
            let Some(pobj) = part.as_object() else {
                return Err(CompendiumError::Validation {
                    path: file_display.to_string(),
                    message: format!("entry '{entry_id}' ({context}) damage_parts entries must be objects"),
                });
            };
            let Some(formula) = pobj.get("formula").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) else {
                return Err(CompendiumError::Validation {
                    path: file_display.to_string(),
                    message: format!("entry '{entry_id}' ({context}) damage_parts entry missing non-empty 'formula'"),
                });
            };
            if formula.to_ascii_lowercase().contains("spellcasting ability modifier") {
                return Err(CompendiumError::Validation {
                    path: file_display.to_string(),
                    message: format!("entry '{entry_id}' ({context}) damage formula must use symbolic token 'spell_mod' instead of prose"),
                });
            }
            if !pobj.get("damage_type").is_some_and(Value::is_string) {
                return Err(CompendiumError::Validation {
                    path: file_display.to_string(),
                    message: format!("entry '{entry_id}' ({context}) damage_parts entry missing string 'damage_type'"),
                });
            }
        }
    }
    if let Some(heal) = obj.get("healing_formula").and_then(Value::as_str) {
        if heal.to_ascii_lowercase().contains("spellcasting ability modifier") {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: format!("entry '{entry_id}' ({context}) healing_formula must use symbolic token 'spell_mod' instead of prose"),
            });
        }
    }
    Ok(())
}

fn validate_v2_save_ability(
    obj: &Map<String, Value>,
    entry_id: &str,
    context: &str,
    file_display: &str,
) -> Result<(), CompendiumError> {
    if let Some(ab) = obj.get("save_ability").and_then(Value::as_str) {
        let trimmed = ab.trim();
        if !trimmed.is_empty()
            && !matches!(trimmed, "str" | "dex" | "con" | "int" | "wis" | "cha")
        {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: format!(
                    "entry '{entry_id}' ({context}) save_ability '{ab}' must be lowercase 3-letter ('str'..'cha')"
                ),
            });
        }
    }
    Ok(())
}

fn validate_v2_uses_max(
    obj: &Map<String, Value>,
    entry_id: &str,
    context: &str,
    file_display: &str,
) -> Result<(), CompendiumError> {
    if let Some(val) = obj.get("uses_max").filter(|v| !v.is_null()) {
        if !val.as_i64().is_some_and(|n| n >= 0) {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: format!("entry '{entry_id}' ({context}) uses_max must be a non-negative integer"),
            });
        }
    }
    Ok(())
}

fn validate_v2_action_obj(
    obj: &Map<String, Value>,
    entry_id: &str,
    context: &str,
    file_display: &str,
) -> Result<(), CompendiumError> {
    reject_deprecated_keys(
        obj,
        &["reach_or_range", "uses", "casting_time", "higher_levels"],
        entry_id,
        context,
        file_display,
    )?;
    validate_v2_save_ability(obj, entry_id, context, file_display)?;
    validate_v2_uses_max(obj, entry_id, context, file_display)?;
    validate_v2_formulas(obj, entry_id, context, file_display)?;
    Ok(())
}

fn validate_v2_entry(entry: &CompendiumEntry, file_display: &str) -> Result<(), CompendiumError> {
    let Some(obj) = entry.data.as_object() else {
        return Ok(());
    };
    let id = entry.id.as_str();
    let cat = entry.category.trim().to_ascii_lowercase();
    match cat.as_str() {
        "spells" => {
            reject_deprecated_keys(
                obj,
                &["level", "casting_time", "higher_levels", "reach_or_range", "uses"],
                id,
                "spell",
                file_display,
            )?;
            if let Some(lvl_val) = obj.get("spell_level").filter(|v| !v.is_null()) {
                if !lvl_val.as_i64().is_some_and(|n| (0..=9).contains(&n)) {
                    return Err(CompendiumError::Validation {
                        path: file_display.to_string(),
                        message: format!("entry '{id}' (spell) spell_level must be an integer 0..=9"),
                    });
                }
            }
            if let Some(atk_type) = obj.get("attack_type").and_then(Value::as_str) {
                let t = atk_type.trim();
                if !t.is_empty() && !matches!(t, "melee_spell" | "ranged_spell") {
                    return Err(CompendiumError::Validation {
                        path: file_display.to_string(),
                        message: format!(
                            "entry '{id}' (spell) attack_type '{atk_type}' must be 'melee_spell' or 'ranged_spell'"
                        ),
                    });
                }
            }
            validate_v2_save_ability(obj, id, "spell", file_display)?;
            validate_v2_uses_max(obj, id, "spell", file_display)?;
            validate_v2_formulas(obj, id, "spell", file_display)?;
            if let Some(scaling) = obj.get("upcast_scaling").filter(|v| !v.is_null()) {
                serde_json::from_value::<Vec<crate::combat::SpellUpcastScaling>>(scaling.clone())
                    .map_err(|e| CompendiumError::Validation {
                        path: file_display.to_string(),
                        message: format!("entry '{id}' (spell) invalid upcast_scaling: {e}"),
                    })?;
            }
        }
        "items" => {
            reject_deprecated_keys(
                obj,
                &["charges", "reach_or_range", "uses"],
                id,
                "item",
                file_display,
            )?;
            validate_v2_uses_max(obj, id, "item", file_display)?;
            validate_v2_formulas(obj, id, "item", file_display)?;
            if let Some(effects) = obj.get("effects").and_then(Value::as_array) {
                for eff in effects {
                    if let Some(eobj) = eff.as_object() {
                        validate_v2_action_obj(eobj, id, "item.effect", file_display)?;
                    }
                }
            }
        }
        "monsters" => {
            for arr_key in ["traits", "actions", "bonus_actions", "reactions", "legendary_actions"] {
                if let Some(arr) = obj.get(arr_key).and_then(Value::as_array) {
                    for item in arr {
                        if let Some(aobj) = item.as_object() {
                            validate_v2_action_obj(aobj, id, arr_key, file_display)?;
                        }
                    }
                }
            }
        }
        "feats" | "traits" | "features" => {
            reject_deprecated_keys(
                obj,
                &["uses", "reach_or_range", "casting_time", "higher_levels"],
                id,
                &cat,
                file_display,
            )?;
            validate_v2_uses_max(obj, id, &cat, file_display)?;
            validate_v2_formulas(obj, id, &cat, file_display)?;
            if let Some(effects) = obj.get("effects").and_then(Value::as_array) {
                for eff in effects {
                    if let Some(eobj) = eff.as_object() {
                        validate_v2_action_obj(eobj, id, "effect", file_display)?;
                    }
                }
            }
        }
        "actions" => {
            validate_v2_action_obj(obj, id, "action", file_display)?;
        }
        "classes" | "subclasses" => {
            if let Some(fbl) = obj.get("features_by_level").and_then(Value::as_object) {
                for (lvl_key, arr_val) in fbl {
                    if let Some(arr) = arr_val.as_array() {
                        for item in arr {
                            if let Some(fobj) = item.as_object() {
                                validate_v2_action_obj(
                                    fobj,
                                    id,
                                    &format!("features_by_level.{lvl_key}"),
                                    file_display,
                                )?;
                            }
                        }
                    }
                }
            }
        }
        "species" | "ancestries" => {
            if let Some(traits) = obj.get("traits").and_then(Value::as_array) {
                for item in traits {
                    if let Some(tobj) = item.as_object() {
                        validate_v2_action_obj(tobj, id, "species.trait", file_display)?;
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn is_valid_pack_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_lowercase() || first.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn clean_relative_json_path(raw: &str, context_path: &str) -> Result<String, CompendiumError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || !trimmed.ends_with(".json")
    {
        return Err(CompendiumError::Validation {
            path: context_path.to_string(),
            message: format!("category path '{raw}' must be a relative .json path"),
        });
    }
    let rel = Path::new(trimmed);
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => parts.push(seg.to_string_lossy().to_string()),
            Component::CurDir => {}
            _ => {
                return Err(CompendiumError::Validation {
                    path: context_path.to_string(),
                    message: format!("category path '{raw}' must not escape pack root"),
                });
            }
        }
    }
    if parts.is_empty() {
        return Err(CompendiumError::Validation {
            path: context_path.to_string(),
            message: format!("category path '{raw}' must not be empty"),
        });
    }
    Ok(parts.join("/"))
}

fn resolve_safe_relative_path(
    root: &Path,
    raw: &str,
    context_path: &str,
) -> Result<PathBuf, CompendiumError> {
    let rel = clean_relative_json_path(raw, context_path)?;
    Ok(root.join(rel))
}

fn build_search_blob(
    manifest: &CompendiumManifest,
    entry: &CompendiumEntry,
    challenge_rating: Option<&str>,
) -> String {
    let mut parts = vec![
        entry.name.to_ascii_lowercase(),
        entry.id.to_ascii_lowercase(),
        entry.category.to_ascii_lowercase(),
        entry.summary.to_ascii_lowercase(),
        manifest.name.to_ascii_lowercase(),
    ];
    if let Some(cr) = challenge_rating {
        parts.push(format!("cr {}", cr.to_ascii_lowercase()));
    }
    if let Some(source) = &manifest.source {
        parts.push(source.to_ascii_lowercase());
    }
    for tag in &entry.tags {
        parts.push(tag.to_ascii_lowercase());
    }
    parts.join(" ")
}

/// Returns whether a compendium entry can be applied to a character sheet.
pub fn is_entry_applicable_to_character(entry: &CompendiumEntry) -> bool {
    let cat = entry.category.trim().to_ascii_lowercase();
    if matches!(cat.as_str(), "monsters" | "tables") {
        return false;
    }
    if entry.sheet_patch.as_ref().is_some_and(|p| !p.is_empty()) {
        return true;
    }
    matches!(
        cat.as_str(),
        "classes"
            | "subclasses"
            | "species"
            | "ancestries"
            | "backgrounds"
            | "items"
            | "spells"
            | "feats"
            | "traits"
            | "features"
            | "actions"
    )
}

/// Applies a compendium entry's declarative `sheet_patch` (or category fallback) and records provenance.
pub fn apply_entry_to_sheet(
    sheet: &mut Map<String, Value>,
    pack_id: &str,
    entry: &CompendiumEntry,
) {
    let cat = entry.category.trim().to_ascii_lowercase();
    let has_race = sheet.contains_key("race");
    let has_species = sheet.contains_key("species");
    let is_2024_sheet = sheet.contains_key("origin_feat")
        || sheet.contains_key("heroic_inspiration")
        || (has_species && !has_race);

    if let Some(patch) = &entry.sheet_patch {
        for (raw_key, value) in patch {
            let key = if raw_key == "species" && has_race && !has_species {
                "race"
            } else if raw_key == "race" && has_species && !has_race {
                "species"
            } else {
                raw_key.as_str()
            };
            match (sheet.get_mut(key), value) {
                (Some(Value::Array(existing)), Value::Array(addition)) => {
                    for item in addition {
                        if !existing.contains(item) {
                            existing.push(item.clone());
                        }
                    }
                }
                _ => {
                    sheet.insert(key.to_string(), value.clone());
                }
            }
        }
    } else {
        match cat.as_str() {
            "classes" => {
                let target_key = if sheet.contains_key("class_name") {
                    "class_name"
                } else {
                    "class"
                };
                sheet.insert(target_key.to_string(), Value::String(entry.name.clone()));
                if let Some(hd) = entry
                    .data
                    .as_object()
                    .and_then(|d| d.get("hit_die"))
                    .and_then(Value::as_i64)
                {
                    if !sheet.contains_key("hit_die_size") {
                        sheet.insert(String::from("hit_die_size"), Value::from(hd));
                    }
                }
            }
            "subclasses" => {
                sheet.insert(String::from("subclass"), Value::String(entry.name.clone()));
            }
            "species" | "ancestries" => {
                let target_key = if has_species {
                    "species"
                } else if has_race {
                    "race"
                } else if sheet.contains_key("ancestry") || cat == "ancestries" {
                    "ancestry"
                } else {
                    "species"
                };
                sheet.insert(target_key.to_string(), Value::String(entry.name.clone()));
            }
            "backgrounds" => {
                sheet.insert(String::from("background"), Value::String(entry.name.clone()));
            }
            _ => {}
        }
    }

    if let Some(data_obj) = entry.data.as_object() {
        match cat.as_str() {
            "classes" => {
                if let Some(ab) = data_obj
                    .get("spellcasting")
                    .and_then(Value::as_object)
                    .and_then(|sc| sc.get("ability"))
                    .and_then(Value::as_str)
                    .and_then(crate::combat::normalize_save_ability)
                {
                    let cur_empty = sheet
                        .get("spellcasting_ability")
                        .and_then(Value::as_str)
                        .is_none_or(|s| s.trim().is_empty());
                    if cur_empty {
                        sheet.insert(
                            String::from("spellcasting_ability"),
                            Value::String(ab.to_string()),
                        );
                    }
                }
            }
            "backgrounds" if is_2024_sheet => {
                if let Some(feat_name) = data_obj
                    .get("feat")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let cur_empty = sheet
                        .get("origin_feat")
                        .and_then(Value::as_str)
                        .is_none_or(|s| s.trim().is_empty());
                    if cur_empty {
                        sheet.insert(
                            String::from("origin_feat"),
                            Value::String(feat_name.to_string()),
                        );
                    }
                }
            }
            "feats" if is_2024_sheet => {
                let is_origin = data_obj
                    .get("category")
                    .and_then(Value::as_str)
                    .is_some_and(|c| c.trim().eq_ignore_ascii_case("origin"));
                if is_origin {
                    let cur_empty = sheet
                        .get("origin_feat")
                        .and_then(Value::as_str)
                        .is_none_or(|s| s.trim().is_empty());
                    if cur_empty {
                        sheet.insert(
                            String::from("origin_feat"),
                            Value::String(entry.name.clone()),
                        );
                    }
                }
            }
            _ => {}
        }
    }

    let snapshot_id = format!("{pack_id}:{}", entry.id);
    let mut refs = sheet
        .get("_compendium_refs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let already_recorded = refs
        .iter()
        .any(|r| r.get("snapshot_id").and_then(|v| v.as_str()) == Some(snapshot_id.as_str()));
    if !already_recorded {
        let mut provenance = Map::new();
        provenance.insert(String::from("snapshot_id"), Value::String(snapshot_id.clone()));
        provenance.insert(String::from("pack_id"), Value::String(pack_id.to_string()));
        provenance.insert(String::from("entry_id"), Value::String(entry.id.clone()));
        provenance.insert(String::from("category"), Value::String(cat));
        provenance.insert(String::from("name"), Value::String(entry.name.clone()));
        refs.push(Value::Object(provenance));
        sheet.insert(String::from("_compendium_refs"), Value::Array(refs));
    }

    populate_structured_sheet_actions_from_entry(sheet, &snapshot_id, entry);
}

fn push_unique_sheet_action_value(sheet: &mut Map<String, Value>, array_key: &str, mut action: Value) {
    let id_str = action.get("id").and_then(Value::as_str).map(str::to_string);
    let name_str = action
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_string);
    let is_scoped_sub_effect = id_str
        .as_deref()
        .is_some_and(|id| id.contains(":eff:") || id.contains(":trait:") || id.ends_with(":charges"));
    let arr = sheet
        .entry(array_key.to_string())
        .or_insert_with(|| Value::Array(Vec::new()));
    if !arr.is_array() {
        *arr = Value::Array(Vec::new());
    }
    if let Some(items) = arr.as_array_mut() {
        let pos = items
            .iter()
            .position(|existing| {
                id_str
                    .as_deref()
                    .is_some_and(|id| existing.get("id").and_then(Value::as_str) == Some(id))
            })
            .or_else(|| {
                if is_scoped_sub_effect {
                    return None;
                }
                items.iter().position(|existing| {
                    let existing_id = existing.get("id").and_then(Value::as_str).unwrap_or("");
                    let existing_is_ddb = existing.get("external_ref").is_some()
                        || existing_id.starts_with("ddb_")
                        || existing_id.starts_with("ddb:");
                    if existing_is_ddb {
                        return false;
                    }
                    name_str.as_deref().is_some_and(|n| {
                        existing
                            .get("name")
                            .and_then(Value::as_str)
                            .is_some_and(|en| en.eq_ignore_ascii_case(n))
                    })
                })
            });
        if let Some(idx) = pos {
            if let (Some(existing_obj), Some(new_obj)) =
                (items[idx].as_object(), action.as_object_mut())
            {
                if !new_obj.contains_key("external_ref") {
                    if let Some(ext) = existing_obj.get("external_ref") {
                        new_obj.insert(String::from("external_ref"), ext.clone());
                    }
                }
                if let (Some(old_rem), Some(new_max)) = (
                    existing_obj.get("uses_remaining").and_then(Value::as_i64),
                    new_obj.get("uses_max").and_then(Value::as_i64),
                ) {
                    new_obj.insert(
                        String::from("uses_remaining"),
                        Value::from(old_rem.clamp(0, new_max)),
                    );
                }
            }
            items[idx] = action;
        } else {
            items.push(action);
        }
    }
}

fn action_value_from_obj(
    id: String,
    default_name: &str,
    category: &str,
    default_desc: &str,
    obj: &Map<String, Value>,
) -> Value {
    let mut out = Map::new();
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_name);
    out.insert(String::from("id"), Value::String(id));
    out.insert(String::from("name"), Value::String(name.to_string()));
    out.insert(String::from("category"), Value::String(category.to_string()));
    if let Some(act) = obj
        .get("activation")
        .or_else(|| obj.get("casting_time"))
        .and_then(Value::as_str)
        .map(crate::combat::normalize_activation)
        .filter(|s| !s.is_empty())
    {
        out.insert(String::from("activation"), Value::String(act));
    }
    if let Some(rng) = obj
        .get("range")
        .or_else(|| obj.get("reach_or_range"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        out.insert(String::from("range"), Value::String(rng.to_string()));
    }
    for key in [
        "attack_bonus",
        "attack_type",
        "attack_ability",
        "attack_bonus_misc",
        "damage_bonus_misc",
        "source_item_id",
        "save_dc",
        "save_half_on_success",
        "damage_parts",
        "healing_formula",
    ] {
        if let Some(val) = obj.get(key) {
            if !val.is_null() {
                out.insert(key.to_string(), val.clone());
            }
        }
    }
    if let Some(save_ab) = obj
        .get("save_ability")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let canonical = crate::combat::normalize_save_ability(save_ab)
            .map(str::to_string)
            .unwrap_or_else(|| save_ab.to_ascii_lowercase());
        out.insert(String::from("save_ability"), Value::String(canonical));
    }
    if let Some(rec) = obj
        .get("recharge")
        .and_then(Value::as_str)
        .and_then(crate::combat::normalize_recharge)
    {
        out.insert(String::from("recharge"), Value::String(rec));
    }
    if category == "spell" {
        if let Some(level) = obj
            .get("spell_level")
            .and_then(Value::as_i64)
            .or_else(|| obj.get("level").and_then(Value::as_i64))
            .filter(|&l| (0..=9).contains(&l))
        {
            out.insert(String::from("spell_level"), Value::from(level));
        }
        let prepared = obj
            .get("prepared")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        out.insert(String::from("prepared"), Value::Bool(prepared));
        for flag in ["ritual", "concentration"] {
            if let Some(b) = obj.get(flag).and_then(Value::as_bool) {
                if b {
                    out.insert(flag.to_string(), Value::Bool(true));
                }
            }
        }
        let has_damage = obj
            .get("damage_parts")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        let has_healing = obj
            .get("healing_formula")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        let existing_scaling = obj
            .get("upcast_scaling")
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
            .cloned();
        let existing_note = obj
            .get("upcast_note")
            .or_else(|| obj.get("higher_levels"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(scaling) = existing_scaling {
            out.insert(String::from("upcast_scaling"), Value::Array(scaling));
            if let Some(note) = existing_note {
                out.insert(String::from("upcast_note"), Value::String(note));
            }
        } else if let Some(note_raw) = existing_note {
            if out.get("spell_level").and_then(Value::as_i64) == Some(0) {
                let dmg_parts: Vec<crate::combat::DamagePartSpec> = out
                    .get("damage_parts")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let parsed_scaling =
                    crate::combat::parse_cantrip_scaling_text(&note_raw, &dmg_parts);
                if !parsed_scaling.is_empty() {
                    if let Ok(val) = serde_json::to_value(parsed_scaling) {
                        out.insert(String::from("upcast_scaling"), val);
                    }
                }
                out.insert(String::from("upcast_note"), Value::String(note_raw));
            } else {
                let (parsed_scaling, parsed_note) =
                    crate::combat::parse_higher_levels_text(&note_raw, has_damage, has_healing);
                if !parsed_scaling.is_empty() {
                    if let Ok(val) = serde_json::to_value(parsed_scaling) {
                        out.insert(String::from("upcast_scaling"), val);
                    }
                }
                if let Some(note) = parsed_note {
                    out.insert(String::from("upcast_note"), Value::String(note));
                }
            }
        }
    }
    if let Some(n) = obj
        .get("uses_max")
        .or_else(|| obj.get("uses"))
        .or_else(|| obj.get("charges"))
        .and_then(crate::combat::parse_uses_value)
    {
        out.insert(String::from("uses_max"), Value::from(n));
        out.insert(String::from("uses_remaining"), Value::from(n));
    }
    let desc = obj
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_desc);
    if !desc.is_empty() {
        out.insert(String::from("description"), Value::String(desc.to_string()));
    }
    Value::Object(out)
}

fn append_symbolic_mod_to_formula(base: &str, mod_token: &str) -> String {
    let trimmed = base.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    let has_mod_tok = [
        "str_mod",
        "dex_mod",
        "finesse_mod",
        "spell_mod",
        "spellcasting ability modifier",
    ]
    .iter()
    .any(|t| lower.contains(t));
    if has_mod_tok {
        trimmed.to_string()
    } else {
        format!("{trimmed} + {mod_token}")
    }
}

fn populate_structured_sheet_actions_from_entry(
    sheet: &mut Map<String, Value>,
    snapshot_id: &str,
    entry: &CompendiumEntry,
) {
    let data = entry.data.as_object();
    let cat = entry.category.trim().to_ascii_lowercase();
    match cat.as_str() {
        "spells" => {
            let empty = Map::new();
            let obj = data.unwrap_or(&empty);
            let mut val = action_value_from_obj(
                snapshot_id.to_string(),
                &entry.name,
                "spell",
                &entry.summary,
                obj,
            );
            if let Some(map) = val.as_object_mut() {
                if map
                    .get("attack_type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| !t.to_ascii_lowercase().contains("spell"))
                {
                    let existing = map
                        .get("attack_type")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    map.insert(
                        String::from("attack_type"),
                        Value::String(format!("{existing}_spell")),
                    );
                }
            }
            push_unique_sheet_action_value(sheet, "sheet_spells", val);
        }
        "actions" => {
            let empty = Map::new();
            let obj = data.unwrap_or(&empty);
            let val = action_value_from_obj(
                snapshot_id.to_string(),
                &entry.name,
                "attack",
                &entry.summary,
                obj,
            );
            push_unique_sheet_action_value(sheet, "sheet_attacks", val);
        }
        "items" => {
            // Item defenses live strictly on InventoryItem so they gate on equipped/attuned state.
            let inv_item = crate::inventory::inventory_item_from_compendium(snapshot_id, entry);
            let inv_item_id = inv_item.id.clone();
            crate::inventory::upsert_inventory_in_map(sheet, inv_item);
            if let Some(obj) = data {
                let item_type_lower = obj
                    .get("item_type")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .unwrap_or_default();
                let is_spell_item = matches!(
                    item_type_lower.as_str(),
                    "wand" | "staff" | "rod" | "scroll"
                );
                let parent_uses = obj
                    .get("uses_max")
                    .or_else(|| obj.get("uses"))
                    .or_else(|| obj.get("charges"))
                    .and_then(crate::combat::parse_uses_value);
                let parent_recharge = obj
                    .get("recharge")
                    .and_then(Value::as_str)
                    .and_then(crate::combat::normalize_recharge);

                let has_dmg = obj
                    .get("damage_parts")
                    .and_then(Value::as_array)
                    .is_some_and(|a| !a.is_empty());
                if has_dmg {
                    let mut val = action_value_from_obj(
                        snapshot_id.to_string(),
                        &entry.name,
                        "attack",
                        &entry.summary,
                        obj,
                    );
                    if let Some(map) = val.as_object_mut() {
                        if !map.contains_key("activation") {
                            map.insert(
                                String::from("activation"),
                                Value::String(String::from("Action")),
                            );
                        }
                        let props: Vec<String> = obj
                            .get("weapon_properties")
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_str)
                                    .map(|s| s.trim().to_ascii_lowercase())
                                    .collect()
                            })
                            .unwrap_or_default();
                        let is_finesse = props.iter().any(|p| p.contains("finesse"));
                        let is_thrown = props.iter().any(|p| p.contains("thrown"));
                        let is_ammo = props.iter().any(|p| p.contains("ammunition"));
                        let is_firearm = item_type_lower == "firearm";
                        let is_ranged_subtype = obj
                            .get("subtype")
                            .and_then(Value::as_str)
                            .is_some_and(|s| s.to_ascii_lowercase().contains("ranged"));
                        let is_ranged = is_ranged_subtype
                            || is_ammo
                            || is_firearm
                            || (!is_thrown
                                && map
                                    .get("range")
                                    .and_then(Value::as_str)
                                    .is_some_and(|r| r.contains('/')));
                        if !map.contains_key("attack_type") {
                            map.insert(
                                String::from("attack_type"),
                                Value::String(String::from(if is_ranged {
                                    "ranged_weapon"
                                } else {
                                    "melee_weapon"
                                })),
                            );
                        }
                        let atk_ability = if is_finesse {
                            "finesse"
                        } else if is_ranged {
                            "dex"
                        } else {
                            "str"
                        };
                        if !map.contains_key("attack_ability") {
                            map.insert(
                                String::from("attack_ability"),
                                Value::String(atk_ability.to_string()),
                            );
                        }
                        let bonuses = obj.get("bonuses").and_then(Value::as_object);
                        let magic_atk = bonuses
                            .and_then(|b| b.get("attack"))
                            .and_then(Value::as_i64)
                            .unwrap_or(0);
                        let magic_dmg = bonuses
                            .and_then(|b| b.get("damage"))
                            .and_then(Value::as_i64)
                            .unwrap_or(0);
                        if !map.contains_key("source_item_id") {
                            map.insert(
                                String::from("source_item_id"),
                                Value::String(inv_item_id.clone()),
                            );
                        }
                        if magic_atk != 0 && !map.contains_key("attack_bonus_misc") {
                            map.insert(
                                String::from("attack_bonus_misc"),
                                Value::from(magic_atk),
                            );
                        }
                        if magic_dmg != 0 && !map.contains_key("damage_bonus_misc") {
                            map.insert(
                                String::from("damage_bonus_misc"),
                                Value::from(magic_dmg),
                            );
                        }
                        if !map.contains_key("attack_bonus") {
                            if let Some(parts) =
                                map.get_mut("damage_parts").and_then(Value::as_array_mut)
                            {
                                if let Some(first_obj) =
                                    parts.first_mut().and_then(Value::as_object_mut)
                                {
                                    if let Some(raw_formula) = first_obj
                                        .get("formula")
                                        .and_then(Value::as_str)
                                        .map(str::to_string)
                                    {
                                        let mod_tok = match atk_ability {
                                            "finesse" => "finesse_mod",
                                            "dex" => "dex_mod",
                                            _ => "str_mod",
                                        };
                                        let updated = append_symbolic_mod_to_formula(
                                            &raw_formula,
                                            mod_tok,
                                        );
                                        first_obj.insert(
                                            String::from("formula"),
                                            Value::String(updated),
                                        );
                                    }
                                }
                            }
                        }
                    }
                    push_unique_sheet_action_value(sheet, "sheet_attacks", val);
                }
                let mut any_effect_has_uses = false;
                if let Some(effects) = obj.get("effects").and_then(Value::as_array) {
                    for (idx, eff) in effects.iter().enumerate() {
                        if let Some(eobj) = eff.as_object() {
                            if eobj
                                .get("uses_max")
                                .or_else(|| eobj.get("uses"))
                                .and_then(crate::combat::parse_uses_value)
                                .is_some()
                            {
                                any_effect_has_uses = true;
                            }
                            let target_arr = if eobj.contains_key("attack_type")
                                || eobj
                                    .get("damage_parts")
                                    .and_then(Value::as_array)
                                    .is_some_and(|a| !a.is_empty())
                            {
                                "sheet_attacks"
                            } else {
                                "sheet_features"
                            };
                            let eff_cat = if target_arr == "sheet_attacks" {
                                "attack"
                            } else {
                                "feature"
                            };
                            let mut val = action_value_from_obj(
                                format!("{snapshot_id}:eff:{idx}"),
                                &entry.name,
                                eff_cat,
                                &entry.summary,
                                eobj,
                            );
                            if let Some(map) = val.as_object_mut() {
                                if !map.contains_key("source_item_id") {
                                    map.insert(
                                        String::from("source_item_id"),
                                        Value::String(inv_item_id.clone()),
                                    );
                                }
                                if is_spell_item {
                                    if let Some(t) = map
                                        .get("attack_type")
                                        .and_then(Value::as_str)
                                        .map(str::to_string)
                                    {
                                        if t == "melee" || t == "ranged" {
                                            map.insert(
                                                String::from("attack_type"),
                                                Value::String(format!("{t}_spell")),
                                            );
                                        }
                                    }
                                }
                                let eff_name = map
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                if !eff_name.is_empty()
                                    && !eff_name.eq_ignore_ascii_case(&entry.name)
                                    && !eff_name
                                        .to_ascii_lowercase()
                                        .contains(&entry.name.to_ascii_lowercase())
                                {
                                    map.insert(
                                        String::from("name"),
                                        Value::String(format!("{} — {eff_name}", entry.name)),
                                    );
                                }
                            }
                            push_unique_sheet_action_value(sheet, target_arr, val);
                        }
                    }
                }
                if !has_dmg && !any_effect_has_uses {
                    if let Some(uses) = parent_uses {
                        let mut tracker = Map::new();
                        tracker.insert(
                            String::from("id"),
                            Value::String(format!("{snapshot_id}:charges")),
                        );
                        tracker.insert(
                            String::from("source_item_id"),
                            Value::String(inv_item_id.clone()),
                        );
                        tracker.insert(String::from("name"), Value::String(entry.name.clone()));
                        tracker.insert(
                            String::from("category"),
                            Value::String(String::from("feature")),
                        );
                        tracker.insert(
                            String::from("activation"),
                            Value::String(String::from("Action")),
                        );
                        tracker.insert(String::from("uses_max"), Value::from(uses));
                        tracker.insert(String::from("uses_remaining"), Value::from(uses));
                        if let Some(rec) = parent_recharge {
                            tracker.insert(String::from("recharge"), Value::String(rec));
                        }
                        if !entry.summary.trim().is_empty() {
                            tracker.insert(
                                String::from("description"),
                                Value::String(entry.summary.trim().to_string()),
                            );
                        }
                        push_unique_sheet_action_value(
                            sheet,
                            "sheet_features",
                            Value::Object(tracker),
                        );
                    }
                }
            }
        }
        "feats" | "traits" | "features" => {
            let empty = Map::new();
            let obj = data.unwrap_or(&empty);
            let parent_uses = obj
                .get("uses_max")
                .or_else(|| obj.get("uses"))
                .and_then(crate::combat::parse_uses_value);
            let parent_recharge = obj
                .get("recharge")
                .and_then(Value::as_str)
                .and_then(crate::combat::normalize_recharge);
            let effects = obj
                .get("effects")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty());
            if let Some(eff_list) = effects {
                for (idx, eff) in eff_list.iter().enumerate() {
                    if let Some(eobj) = eff.as_object() {
                        let mut val = action_value_from_obj(
                            format!("{snapshot_id}:eff:{idx}"),
                            &entry.name,
                            "feature",
                            &entry.summary,
                            eobj,
                        );
                        if let Some(map) = val.as_object_mut() {
                            if !map.contains_key("uses_max") {
                                if let Some(u) = parent_uses {
                                    map.insert(String::from("uses_max"), Value::from(u));
                                    map.insert(String::from("uses_remaining"), Value::from(u));
                                }
                            }
                            if !map.contains_key("recharge") {
                                if let Some(r) = &parent_recharge {
                                    map.insert(String::from("recharge"), Value::String(r.clone()));
                                }
                            }
                            let eff_name = map
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            if !eff_name.is_empty()
                                && !eff_name.eq_ignore_ascii_case(&entry.name)
                                && !eff_name
                                    .to_ascii_lowercase()
                                    .contains(&entry.name.to_ascii_lowercase())
                            {
                                map.insert(
                                    String::from("name"),
                                    Value::String(format!("{} — {eff_name}", entry.name)),
                                );
                            }
                        }
                        push_unique_sheet_action_value(sheet, "sheet_features", val);
                    }
                }
            } else {
                let val = action_value_from_obj(
                    snapshot_id.to_string(),
                    &entry.name,
                    "feature",
                    &entry.summary,
                    obj,
                );
                push_unique_sheet_action_value(sheet, "sheet_features", val);
            }
        }
        "species" | "ancestries" => {
            if let Some(traits) = data.and_then(|d| d.get("traits")).and_then(Value::as_array) {
                for (idx, tr) in traits.iter().enumerate() {
                    if let Some(tobj) = tr.as_object() {
                        let val = action_value_from_obj(
                            format!("{snapshot_id}:trait:{idx}"),
                            &entry.name,
                            "feature",
                            &entry.summary,
                            tobj,
                        );
                        push_unique_sheet_action_value(sheet, "sheet_features", val);
                    }
                }
            }
        }
        "backgrounds" => {
            if let Some(feat) = data.and_then(|d| d.get("feature")).and_then(Value::as_object) {
                if feat
                    .get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.trim().is_empty())
                {
                    let val = action_value_from_obj(
                        format!("{snapshot_id}:feature"),
                        &entry.name,
                        "feature",
                        &entry.summary,
                        feat,
                    );
                    push_unique_sheet_action_value(sheet, "sheet_features", val);
                }
            }
        }
        _ => {}
    }
}

fn parse_monster_spell_name(raw: &str) -> (String, String, Option<u8>) {
    let cleaned = raw.trim().trim_matches('*').trim();
    let (base_raw, qualifier) = match (cleaned.find('('), cleaned.rfind(')')) {
        (Some(open), Some(close)) if close > open => {
            (cleaned[..open].trim(), Some(cleaned[open + 1..close].trim()))
        }
        _ => (cleaned, None),
    };
    let mut cast_level_override: Option<u8> = None;
    if let Some(q) = qualifier {
        let ql = q.to_ascii_lowercase();
        if let Some(idx) = ql.find("level ") {
            let rest = ql[idx + 6..].trim_start();
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            if end > 0 {
                if let Ok(lvl) = rest[..end].parse::<u8>() {
                    if (1..=9).contains(&lvl) {
                        cast_level_override = Some(lvl);
                    }
                }
            }
        }
        if cast_level_override.is_none() {
            for token in ql.split(|c: char| !c.is_ascii_alphanumeric()) {
                for suf in ["th", "st", "nd", "rd"] {
                    if let Some(num) = token.strip_suffix(suf) {
                        if let Ok(lvl) = num.parse::<u8>() {
                            if (1..=9).contains(&lvl) {
                                cast_level_override = Some(lvl);
                                break;
                            }
                        }
                    }
                }
                if cast_level_override.is_some() {
                    break;
                }
            }
        }
    }
    let display_base = if base_raw == base_raw.to_ascii_lowercase() {
        base_raw
            .split_whitespace()
            .map(|w| {
                if matches!(w, "of" | "the" | "and" | "in" | "to" | "on" | "at" | "with" | "or") {
                    w.to_string()
                } else {
                    let mut chars = w.chars();
                    match chars.next() {
                        Some(first) => {
                            let mut s = first.to_uppercase().to_string();
                            s.push_str(chars.as_str());
                            s
                        }
                        None => String::new(),
                    }
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        base_raw.to_string()
    };
    let display_name = match qualifier {
        Some(q) if !q.is_empty() => format!("{display_base} ({q})"),
        _ => display_base,
    };
    (display_name, base_raw.to_string(), cast_level_override)
}

fn scan_monster_sc_int(text: &str, needle: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find(needle)?;
    let rest = text[idx + needle.len()..].trim_start();
    let rest = rest.strip_prefix('+').unwrap_or(rest);
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse::<i64>().ok()
}

fn scan_monster_sc_attack(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let to_hit = lower.find("to hit")?;
    let prefix = text[..to_hit].trim_end();
    let start = prefix
        .rfind(|c: char| !c.is_ascii_digit())
        .map(|i| i + 1)
        .unwrap_or(0);
    if start == prefix.len() {
        return None;
    }
    let val = prefix[start..].parse::<i64>().ok()?;
    let neg = start > 0 && prefix.as_bytes()[start - 1] == b'-';
    Some(if neg { -val } else { val })
}

fn spell_lookup_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

fn extract_monster_spellcasting_block(
    sc: &Map<String, Value>,
    id_prefix: &str,
    is_primary: bool,
    sheet: &mut Map<String, Value>,
    used_ids: &mut std::collections::HashSet<String>,
) {
    if is_primary {
        if let Some(ab) = sc
            .get("ability")
            .and_then(Value::as_str)
            .and_then(crate::combat::normalize_save_ability)
        {
            sheet.insert(
                String::from("spellcasting_ability"),
                Value::String(ab.to_string()),
            );
        }
    }
    let desc = sc.get("description").and_then(Value::as_str).unwrap_or("");
    let save_dc = sc
        .get("save_dc")
        .and_then(Value::as_i64)
        .or_else(|| scan_monster_sc_int(desc, "spell save dc "))
        .or_else(|| scan_monster_sc_int(desc, "save dc "));
    let attack_bonus = sc
        .get("attack_bonus")
        .and_then(Value::as_i64)
        .or_else(|| scan_monster_sc_attack(desc));

    if let Some(lists) = sc.get("lists").and_then(Value::as_object) {
        let mut push_spell =
            |raw_name: &str,
             spell_level: Option<i64>,
             uses_max: Option<i64>,
             recharge: Option<&str>,
             cadence_note: &str| {
                let (display_name, lookup_name, cast_override) = parse_monster_spell_name(raw_name);
                if lookup_name.is_empty() {
                    return;
                }
                let base_id = format!("{id_prefix}:{}", spell_lookup_slug(&lookup_name));
                let mut id = base_id.clone();
                let mut suffix = 2usize;
                while !used_ids.insert(id.clone()) {
                    id = format!("{base_id}_{suffix}");
                    suffix += 1;
                }
                let mut sp = Map::new();
                sp.insert(String::from("id"), Value::String(id));
                sp.insert(String::from("name"), Value::String(display_name));
                sp.insert(String::from("category"), Value::String(String::from("spell")));
                sp.insert(
                    String::from("activation"),
                    Value::String(String::from("Action")),
                );
                sp.insert(String::from("prepared"), Value::Bool(true));
                if let Some(lvl) = spell_level {
                    sp.insert(String::from("spell_level"), Value::from(lvl));
                }
                if let Some(u) = uses_max.filter(|&n| n > 0) {
                    sp.insert(String::from("uses_max"), Value::from(u));
                    sp.insert(String::from("uses_remaining"), Value::from(u));
                }
                if let Some(rec) = recharge {
                    sp.insert(String::from("recharge"), Value::String(rec.to_string()));
                }
                let mut note_parts = vec![cadence_note.to_string()];
                if let Some(dc) = save_dc {
                    note_parts.push(format!("Save DC {dc}"));
                }
                if let Some(atk) = attack_bonus {
                    note_parts.push(format!("Atk {atk:+}"));
                }
                sp.insert(
                    String::from("description"),
                    Value::String(note_parts.join(" · ")),
                );
                sp.insert(
                    String::from("_monster_spell_lookup"),
                    Value::String(lookup_name),
                );
                if let Some(dc) = save_dc {
                    sp.insert(String::from("_monster_save_dc"), Value::from(dc));
                }
                if let Some(atk) = attack_bonus {
                    sp.insert(String::from("_monster_attack_bonus"), Value::from(atk));
                }
                if let Some(co) = cast_override {
                    sp.insert(String::from("_monster_cast_level"), Value::from(co));
                }
                let arr = sheet
                    .entry(String::from("sheet_spells"))
                    .or_insert_with(|| Value::Array(Vec::new()));
                if !arr.is_array() {
                    *arr = Value::Array(Vec::new());
                }
                if let Some(items) = arr.as_array_mut() {
                    items.push(Value::Object(sp));
                }
            };

        if let Some(cantrips) = lists.get("cantrips").and_then(Value::as_array) {
            for item in cantrips {
                if let Some(s) = item.as_str() {
                    push_spell(s, Some(0), None, None, "Cantrip (at will)");
                }
            }
        }
        if let Some(at_will) = lists.get("at_will").and_then(Value::as_array) {
            for item in at_will {
                if let Some(s) = item.as_str() {
                    push_spell(s, None, None, None, "At will");
                }
            }
        }
        let mut per_day_keys: Vec<(i64, &String, &Vec<Value>)> = lists
            .iter()
            .filter_map(|(k, v)| {
                let n = k.strip_suffix("_per_day")?.parse::<i64>().ok()?;
                let arr = v.as_array()?;
                Some((n, k, arr))
            })
            .collect();
        per_day_keys.sort_by_key(|(n, _, _)| std::cmp::Reverse(*n));
        for (n, _, arr) in per_day_keys {
            let cadence = format!("{n}/day");
            for item in arr {
                if let Some(s) = item.as_str() {
                    push_spell(s, None, Some(n), Some("Daily"), &cadence);
                }
            }
        }
        let mut slot_maxes: Vec<(i64, i64)> = Vec::new();
        if let Some(slots) = lists.get("slots").and_then(Value::as_object) {
            let mut slot_levels: Vec<(i64, &Map<String, Value>)> = slots
                .iter()
                .filter_map(|(k, v)| Some((k.parse::<i64>().ok()?, v.as_object()?)))
                .filter(|(lvl, _)| (1..=9).contains(lvl))
                .collect();
            slot_levels.sort_by_key(|(lvl, _)| *lvl);
            for (lvl, slot_obj) in slot_levels {
                if let Some(slot_count) = slot_obj.get("slots").and_then(Value::as_i64) {
                    if slot_count > 0 {
                        slot_maxes.push((lvl, slot_count));
                    }
                }
                if let Some(sp_arr) = slot_obj.get("spells").and_then(Value::as_array) {
                    let cadence = format!("Level {lvl} slot");
                    for item in sp_arr {
                        if let Some(s) = item.as_str() {
                            push_spell(s, Some(lvl), None, None, &cadence);
                        }
                    }
                }
            }
        }
        drop(push_spell);
        for (lvl, slot_count) in slot_maxes {
            let max_key = format!("spell_slot_{lvl}_max");
            if !sheet.contains_key(&max_key) {
                sheet.insert(max_key, Value::from(slot_count));
                sheet.insert(format!("spell_slot_{lvl}_used"), Value::from(0));
            }
        }
    }

    if let Some(innate) = sc.get("innate").and_then(Value::as_object) {
        extract_monster_spellcasting_block(innate, "monster_innate", false, sheet, used_ids);
    }
}

/// Enriches monster `sheet_spells` entries from loaded same-edition `"spells"` packs,
/// pre-applying `(level N version)` upcast scaling and stamping monster attack/DC values.
pub fn enrich_creature_spells_from_compendium(
    sheet: &mut Map<String, Value>,
    edition: Option<&str>,
    registry: &CompendiumRegistry,
) -> usize {
    if registry.total_entries() == 0 {
        return 0;
    }
    let mut index: HashMap<String, usize> = HashMap::new();
    for (idx, item) in registry.entries().iter().enumerate() {
        if !item.matches_context(Some("dnd5e"), edition) {
            continue;
        }
        if !item.entry.category.trim().eq_ignore_ascii_case("spells") {
            continue;
        }
        let name_slug = spell_lookup_slug(&item.entry.name);
        if !name_slug.is_empty() {
            index.entry(name_slug).or_insert(idx);
        }
        let id_slug = spell_lookup_slug(&item.entry.id);
        if !id_slug.is_empty() {
            index.entry(id_slug).or_insert(idx);
        }
    }
    if index.is_empty() {
        return 0;
    }

    let Some(spells_arr) = sheet.get_mut("sheet_spells").and_then(Value::as_array_mut) else {
        return 0;
    };
    let mut resolved_cache: HashMap<usize, CompendiumEntry> = HashMap::new();
    let mut enriched = 0usize;
    for sp_val in spells_arr.iter_mut() {
        let Some(obj) = sp_val.as_object_mut() else {
            continue;
        };
        let lookup_raw = obj
            .get("_monster_spell_lookup")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                obj.get("name")
                    .and_then(Value::as_str)
                    .map(|n| parse_monster_spell_name(n).1)
            })
            .unwrap_or_default();
        let slug = spell_lookup_slug(&lookup_raw);
        let Some(&entry_idx) = index.get(&slug) else {
            continue;
        };
        if !resolved_cache.contains_key(&entry_idx) {
            if let Ok(resolved) = registry.resolve_entry_at(entry_idx) {
                resolved_cache.insert(entry_idx, resolved);
            }
        }
        let Some(entry) = resolved_cache.get(&entry_idx) else {
            continue;
        };
        let empty = Map::new();
        let src_obj = entry.data.as_object().unwrap_or(&empty);
        let normalized = action_value_from_obj(
            obj.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
            &entry.name,
            "spell",
            &entry.summary,
            src_obj,
        );
        let Some(norm_obj) = normalized.as_object() else {
            continue;
        };

        let monster_dc = obj.get("_monster_save_dc").and_then(Value::as_i64);
        let monster_atk = obj.get("_monster_attack_bonus").and_then(Value::as_i64);
        let cast_override = obj
            .get("_monster_cast_level")
            .and_then(Value::as_u64)
            .map(|n| n as u8);
        let base_comp_level = norm_obj.get("spell_level").and_then(Value::as_i64);

        for key in [
            "range",
            "activation",
            "attack_type",
            "save_ability",
            "save_half_on_success",
            "damage_parts",
            "healing_formula",
            "ritual",
            "concentration",
            "upcast_scaling",
            "upcast_note",
        ] {
            if !obj.contains_key(key) {
                if let Some(val) = norm_obj.get(key) {
                    obj.insert(key.to_string(), val.clone());
                }
            }
        }
        if let Some(desc) = norm_obj
            .get("description")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            obj.insert(String::from("description"), Value::String(desc.to_string()));
        }
        // Only copy spell_level onto per-day spells (never at-will) so at-will spells never spend slots.
        if !obj.contains_key("spell_level") && obj.contains_key("uses_max") {
            if let Some(lvl) = base_comp_level {
                obj.insert(String::from("spell_level"), Value::from(lvl));
            }
        }

        if let (Some(cast_lvl), Some(base_lvl)) = (cast_override, base_comp_level) {
            if base_lvl > 0 && i64::from(cast_lvl) > base_lvl {
                let mut temp_obj = obj.clone();
                temp_obj.insert(String::from("spell_level"), Value::from(base_lvl));
                if let Ok(temp_act) = serde_json::from_value::<crate::combat::SheetAction>(
                    Value::Object(temp_obj),
                ) {
                    let scaled = crate::combat::resolve_action_for_cast_level(&temp_act, cast_lvl);
                    if !scaled.damage_parts.is_empty() {
                        if let Ok(dp) = serde_json::to_value(&scaled.damage_parts) {
                            obj.insert(String::from("damage_parts"), dp);
                        }
                    }
                    if let Some(hf) = scaled.healing_formula {
                        obj.insert(String::from("healing_formula"), Value::String(hf));
                    }
                }
            }
        }

        if obj.get("attack_type").is_some() {
            if let Some(atk) = monster_atk {
                obj.insert(String::from("attack_bonus"), Value::from(atk));
                obj.remove("save_ability");
                obj.remove("save_dc");
            }
        } else if obj.get("save_ability").is_some() {
            if let Some(dc) = monster_dc {
                obj.insert(String::from("save_dc"), Value::from(dc));
                obj.remove("attack_bonus");
                obj.remove("attack_type");
            }
        }

        obj.remove("_monster_spell_lookup");
        obj.remove("_monster_save_dc");
        obj.remove("_monster_attack_bonus");
        obj.remove("_monster_cast_level");
        enriched += 1;
    }
    enriched
}

/// Converts a structured `"monsters"` compendium entry into an editable campaign creature `sheet_json` map.
pub fn build_creature_sheet_from_compendium(
    pack_id: &str,
    entry: &CompendiumEntry,
) -> Map<String, Value> {
    let mut sheet = Map::new();
    sheet.insert(
        String::from("actor_kind"),
        Value::String(String::from("monster")),
    );

    if let Some(src) = entry.data.as_object() {
        for key in [
            "size",
            "creature_type",
            "subtype",
            "alignment",
            "ac",
            "ac_notes",
            "hp_formula",
            "initiative_bonus",
            "saving_throws",
            "skills",
            "damage_vulnerabilities",
            "damage_resistances",
            "damage_immunities",
            "condition_immunities",
            "senses",
            "languages",
            "challenge_rating",
            "xp",
            "proficiency_bonus",
            "traits",
            "actions",
            "bonus_actions",
            "reactions",
            "legendary_actions",
            "legendary_actions_count",
            "lair_actions",
            "spellcasting",
            "description",
        ] {
            if let Some(val) = src.get(key) {
                if !val.is_null() {
                    sheet.insert(key.to_string(), val.clone());
                }
            }
        }

        if let Some(cr) = src.get("cr").or_else(|| src.get("challenge_rating")) {
            if !cr.is_null() {
                sheet.insert(String::from("cr"), cr.clone());
            }
        }

        let max_hp = src
            .get("max_hp")
            .or_else(|| src.get("hp"))
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
            .unwrap_or(1)
            .max(1);
        let cur_hp = src
            .get("hp")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
            .unwrap_or(max_hp)
            .clamp(0, max_hp);
        let temp_hp = src
            .get("temp_hp")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
            .unwrap_or(0)
            .max(0);
        sheet.insert(String::from("hp"), Value::from(cur_hp));
        sheet.insert(String::from("max_hp"), Value::from(max_hp));
        sheet.insert(String::from("temp_hp"), Value::from(temp_hp));

        if let Some(speed_val) = src.get("speed") {
            if let Some(n) = speed_val.as_i64() {
                sheet.insert(String::from("speed"), Value::from(n.max(0)));
            } else if let Some(obj) = speed_val.as_object() {
                sheet.insert(String::from("speeds"), Value::Object(obj.clone()));
                let walk = obj
                    .get("walk")
                    .and_then(Value::as_i64)
                    .or_else(|| obj.values().filter_map(Value::as_i64).max())
                    .unwrap_or(30);
                sheet.insert(String::from("speed"), Value::from(walk));
            }
        }

        if let Some(abilities) = src.get("abilities").and_then(Value::as_object) {
            sheet.insert(String::from("abilities"), Value::Object(abilities.clone()));
            for ab in ["str", "dex", "con", "int", "wis", "cha"] {
                if let Some(val) = abilities.get(ab) {
                    if let Some(score) = val.as_i64() {
                        sheet.insert(ab.to_string(), Value::from(score));
                    }
                }
            }
        } else {
            for ab in ["str", "dex", "con", "int", "wis", "cha"] {
                if let Some(val) = src.get(ab) {
                    if let Some(score) = val.as_i64() {
                        sheet.insert(ab.to_string(), Value::from(score));
                    }
                }
            }
        }

        if !sheet.contains_key("passive_perception") {
            if let Some(pp) = src
                .get("passive_perception")
                .or_else(|| src.get("senses").and_then(|s| s.get("passive_perception")))
            {
                if !pp.is_null() {
                    sheet.insert(String::from("passive_perception"), pp.clone());
                }
            }
        }
    } else {
        sheet.insert(String::from("hp"), Value::from(1));
        sheet.insert(String::from("max_hp"), Value::from(1));
        sheet.insert(String::from("temp_hp"), Value::from(0));
    }

    if !sheet.contains_key("description") && !entry.summary.trim().is_empty() {
        sheet.insert(
            String::from("description"),
            Value::String(entry.summary.clone()),
        );
    }

    if let Some(lair_arr) = sheet.get("lair_actions").and_then(Value::as_array).cloned() {
        let converted: Vec<Value> = lair_arr
            .into_iter()
            .enumerate()
            .map(|(idx, item)| match item {
                Value::String(raw) => Value::Object(crate::combat::parse_lair_action_text(&raw, idx)),
                Value::Object(mut obj) => {
                    obj.entry(String::from("id"))
                        .or_insert_with(|| Value::String(format!("monster_lair:{idx}")));
                    obj.entry(String::from("category"))
                        .or_insert_with(|| Value::String(String::from("lair_action")));
                    obj.entry(String::from("activation"))
                        .or_insert_with(|| Value::String(String::from("Lair Action")));
                    Value::Object(obj)
                }
                other => other,
            })
            .collect();
        sheet.insert(String::from("lair_actions"), Value::Array(converted));
    }

    if let Some(sc) = entry
        .data
        .as_object()
        .and_then(|d| d.get("spellcasting"))
        .and_then(Value::as_object)
    {
        let mut used_ids = std::collections::HashSet::new();
        extract_monster_spellcasting_block(sc, "monster_spell", true, &mut sheet, &mut used_ids);
    }

    apply_entry_to_sheet(&mut sheet, pack_id, entry);
    let mut source = Map::new();
    source.insert(String::from("pack_id"), Value::String(pack_id.to_string()));
    source.insert(String::from("entry_id"), Value::String(entry.id.clone()));
    source.insert(
        String::from("category"),
        Value::String(entry.category.clone()),
    );
    sheet.insert(String::from("compendium_source"), Value::Object(source));
    sheet
}

fn normalize_path(path: &Path) -> PathBuf {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(windows)]
    if let Some(raw) = resolved.to_str() {
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    resolved
}

struct ZipEntryMeta {
    compression_method: u16,
    compressed_size: usize,
    uncompressed_size: usize,
    local_header_offset: usize,
}

struct ZipArchive<'a> {
    data: &'a [u8],
    entries: HashMap<String, ZipEntryMeta>,
}

impl<'a> ZipArchive<'a> {
    fn parse(data: &'a [u8], archive_path: &str) -> Result<Self, CompendiumError> {
        let eocd_pos = find_eocd(data).ok_or_else(|| CompendiumError::InvalidArchive {
            path: archive_path.to_string(),
            message: String::from("missing zip end-of-central-directory record"),
        })?;
        let total_entries = read_u16_le(data, eocd_pos + 10) as usize;
        let cd_size = read_u32_le(data, eocd_pos + 12) as usize;
        let cd_offset = read_u32_le(data, eocd_pos + 16) as usize;
        if total_entries == u16::MAX as usize
            || cd_size == u32::MAX as usize
            || cd_offset == u32::MAX as usize
        {
            return Err(CompendiumError::InvalidArchive {
                path: archive_path.to_string(),
                message: String::from("ZIP64 archives are not supported"),
            });
        }
        let Some(cd_end) = cd_offset.checked_add(cd_size) else {
            return Err(CompendiumError::InvalidArchive {
                path: archive_path.to_string(),
                message: String::from("central directory size overflow"),
            });
        };
        if cd_end > eocd_pos || cd_end > data.len() {
            return Err(CompendiumError::InvalidArchive {
                path: archive_path.to_string(),
                message: String::from("truncated central directory"),
            });
        }

        let mut cursor = cd_offset;
        let mut entries = HashMap::with_capacity(total_entries);
        for _ in 0..total_entries {
            if cursor + 46 > cd_end || data[cursor..cursor + 4] != [0x50, 0x4b, 0x01, 0x02] {
                return Err(CompendiumError::InvalidArchive {
                    path: archive_path.to_string(),
                    message: String::from("corrupt central directory header"),
                });
            }
            let flags = read_u16_le(data, cursor + 8);
            if (flags & 0x0001) != 0 {
                return Err(CompendiumError::InvalidArchive {
                    path: archive_path.to_string(),
                    message: String::from("encrypted zip archives are not supported"),
                });
            }
            let compression_method = read_u16_le(data, cursor + 10);
            let compressed_size = read_u32_le(data, cursor + 20) as usize;
            let uncompressed_size = read_u32_le(data, cursor + 24) as usize;
            let name_len = read_u16_le(data, cursor + 28) as usize;
            let extra_len = read_u16_le(data, cursor + 30) as usize;
            let comment_len = read_u16_le(data, cursor + 32) as usize;
            let local_header_offset = read_u32_le(data, cursor + 42) as usize;

            let name_start = cursor + 46;
            let name_end = name_start + name_len;
            let next_cursor = name_end + extra_len + comment_len;
            if next_cursor > cd_end {
                return Err(CompendiumError::InvalidArchive {
                    path: archive_path.to_string(),
                    message: String::from("truncated central directory filename"),
                });
            }

            let raw_name =
                std::str::from_utf8(&data[name_start..name_end]).map_err(|_| {
                    CompendiumError::InvalidArchive {
                        path: archive_path.to_string(),
                        message: String::from("non-UTF-8 entry name in zip archive"),
                    }
                })?;
            let normalized = raw_name.replace('\\', "/");
            let clean = normalized.trim_start_matches("./");
            if !clean.ends_with('/') && !clean.is_empty() {
                entries.insert(
                    clean.to_string(),
                    ZipEntryMeta {
                        compression_method,
                        compressed_size,
                        uncompressed_size,
                        local_header_offset,
                    },
                );
            }
            cursor = next_cursor;
        }

        Ok(Self { data, entries })
    }

    fn read_entry(&self, name: &str, archive_path: &str) -> Result<Vec<u8>, CompendiumError> {
        self.read_entry_with_limit(name, archive_path, MAX_ZIP_ENTRY_BYTES)
    }

    fn read_entry_with_limit(
        &self,
        name: &str,
        archive_path: &str,
        max_bytes: usize,
    ) -> Result<Vec<u8>, CompendiumError> {
        let Some(meta) = self.entries.get(name) else {
            return Err(CompendiumError::Validation {
                path: format!("{archive_path}!/{name}"),
                message: format!("missing file '{name}' in zip archive"),
            });
        };
        if meta.uncompressed_size > max_bytes {
            return Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("archive entry '{name}' exceeds size limit"),
            });
        }
        let off = meta.local_header_offset;
        if off + 30 > self.data.len() || self.data[off..off + 4] != [0x50, 0x4b, 0x03, 0x04] {
            return Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("corrupt local header for '{name}'"),
            });
        }
        let name_len = read_u16_le(self.data, off + 26) as usize;
        let extra_len = read_u16_le(self.data, off + 28) as usize;
        let data_start = off + 30 + name_len + extra_len;
        let Some(data_end) = data_start.checked_add(meta.compressed_size) else {
            return Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("overflow reading '{name}'"),
            });
        };
        if data_end > self.data.len() {
            return Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("truncated payload for '{name}'"),
            });
        }
        let slice = &self.data[data_start..data_end];
        match meta.compression_method {
            0 => Ok(slice.to_vec()),
            8 => {
                let mut decoder = DeflateDecoder::new(slice);
                let mut out = Vec::with_capacity(meta.uncompressed_size.min(max_bytes));
                let mut limited = decoder.by_ref().take((max_bytes + 1) as u64);
                limited.read_to_end(&mut out).map_err(|e| {
                    CompendiumError::InvalidArchive {
                        path: format!("{archive_path}!/{name}"),
                        message: format!("deflate decompression failed: {e}"),
                    }
                })?;
                if out.len() > max_bytes {
                    return Err(CompendiumError::InvalidArchive {
                        path: format!("{archive_path}!/{name}"),
                        message: format!("decompressed '{name}' exceeds size limit"),
                    });
                }
                Ok(out)
            }
            other => Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("unsupported zip compression method {other} for '{name}'"),
            }),
        }
    }
}

/// Extracts a single named entry from an in-memory ZIP archive with an explicit byte limit.
pub fn extract_zip_entry_bounded(
    zip_bytes: &[u8],
    entry_name: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let archive = ZipArchive::parse(zip_bytes, "<zip>").map_err(|e| e.to_string())?;
    let clean = entry_name.replace('\\', "/");
    let clean = clean.trim_start_matches("./");
    archive
        .read_entry_with_limit(clean, "<zip>", max_bytes)
        .map_err(|e| e.to_string())
}

fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let min_pos = data.len().saturating_sub(22 + u16::MAX as usize);
    let mut pos = data.len() - 22;
    loop {
        if data[pos..pos + 4] == [0x50, 0x4b, 0x05, 0x06] {
            let comment_len = read_u16_le(data, pos + 20) as usize;
            if pos + 22 + comment_len == data.len() {
                return Some(pos);
            }
        }
        if pos == min_pos {
            return None;
        }
        pos -= 1;
    }
}

fn read_u16_le(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn read_u32_le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use flate2::write::DeflateEncoder;
    use flate2::Compression;
    use std::io::Write;

    pub fn build_test_zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        struct Record {
            name: Vec<u8>,
            method: u16,
            comp_len: u32,
            uncomp_len: u32,
            local_offset: u32,
        }
        let mut out = Vec::new();
        let mut records = Vec::new();

        for (name, raw, deflate) in files {
            let local_offset = out.len() as u32;
            let (method, payload) = if *deflate {
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(raw).unwrap();
                (8u16, enc.finish().unwrap())
            } else {
                (0u16, raw.to_vec())
            };
            let name_bytes = name.as_bytes().to_vec();
            out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc32 (unused by reader)
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(&name_bytes);
            out.extend_from_slice(&payload);

            records.push(Record {
                name: name_bytes,
                method,
                comp_len: payload.len() as u32,
                uncomp_len: raw.len() as u32,
                local_offset,
            });
        }

        let cd_offset = out.len() as u32;
        for rec in &records {
            out.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
            out.extend_from_slice(&20u16.to_le_bytes()); // version made by
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&rec.method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&rec.comp_len.to_le_bytes());
            out.extend_from_slice(&rec.uncomp_len.to_le_bytes());
            out.extend_from_slice(&(rec.name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&rec.local_offset.to_le_bytes());
            out.extend_from_slice(&rec.name);
        }
        let cd_size = out.len() as u32 - cd_offset;
        let count = records.len() as u16;
        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::test_helpers::build_test_zip;
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COMPENDIUM_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_compendium_dir(tag: &str) -> PathBuf {
        let n = COMPENDIUM_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_compendium_test_{tag}_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_synthetic_pack(
        dir: &Path,
        pack_id: &str,
        system_id: &str,
        edition: Option<&str>,
        source: Option<&str>,
    ) {
        fs::create_dir_all(dir).unwrap();
        let mut categories = BTreeMap::new();
        categories.insert(String::from("classes"), String::from("classes.json"));
        categories.insert(String::from("items"), String::from("items.json"));
        let manifest = CompendiumManifest {
            schema_version: COMPENDIUM_SCHEMA_VERSION,
            id: pack_id.to_string(),
            name: format!("Synthetic Pack {pack_id}"),
            system_id: system_id.to_string(),
            version: String::from("1.0.0"),
            edition: edition.map(str::to_string),
            source: source.map(str::to_string),
            description: Some(String::from("Synthetic test pack with zero game content.")),
            categories,
        };
        fs::write(
            dir.join("pack.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();

        let classes = serde_json::json!([
            {
                "id": format!("{pack_id}_class_alpha"),
                "name": "Example Class Alpha",
                "tags": ["synthetic", "tier1"],
                "summary": "Generic test class placeholder.",
                "data": { "hit_die": 8, "primary": "alpha" },
                "sheet_patch": { "class_name": "Example Class Alpha" }
            }
        ]);
        let items = serde_json::json!([
            {
                "id": format!("{pack_id}_item_beta"),
                "name": "Example Utility Kit",
                "category": "items",
                "tags": ["gear", "synthetic"],
                "summary": "Generic equipment fixture.",
                "data": { "weight": 2 }
            }
        ]);
        fs::write(dir.join("classes.json"), serde_json::to_vec_pretty(&classes).unwrap()).unwrap();
        fs::write(dir.join("items.json"), serde_json::to_vec_pretty(&items).unwrap()).unwrap();
    }

    #[test]
    fn embedded_schema_parses_as_valid_json() {
        let parsed: Value = serde_json::from_str(COMPENDIUM_PACK_SCHEMA_JSON).unwrap();
        assert_eq!(parsed["$defs"]["PackManifest"]["properties"]["schema_version"]["const"], 2);
    }

    #[test]
    fn default_compendiums_dir_follows_os_standard_layout() {
        let dir = default_compendiums_dir();
        assert!(dir.ends_with(Path::new("rpg-atelier").join("compendiums")));
        #[cfg(target_os = "macos")]
        {
            let expected_suffix = Path::new("Library")
                .join("Application Support")
                .join("rpg-atelier")
                .join("compendiums");
            if std::env::var_os("HOME").filter(|v| !v.is_empty()).is_some() {
                assert!(dir.ends_with(&expected_suffix));
            }
        }
    }

    #[test]
    fn imports_multi_pack_sources_and_filters_by_system_edition_and_search() {
        let root = temp_compendium_dir("import_filter");
        let source_root = root.join("synthetic-source");
        let dest_root = root.join("compendiums");
        write_synthetic_pack(
            &source_root.join("dnd5e/2014/core-a"),
            "syn-dnd-2014",
            "dnd5e",
            Some("2014"),
            Some("core-a"),
        );
        write_synthetic_pack(
            &source_root.join("dnd5e/2024/core-b"),
            "syn-dnd-2024",
            "dnd5e",
            Some("2024"),
            Some("core-b"),
        );
        write_synthetic_pack(
            &source_root.join("pathfinder/core-pf"),
            "syn-pf-core",
            "pathfinder",
            None,
            Some("core-pf"),
        );

        let report = import_compendium_sources(&dest_root, std::slice::from_ref(&source_root));
        assert_eq!(report.imported.len(), 3);
        assert!(report.errors.is_empty());

        // Packs are separated into per-system subdirectories under dest_root.
        let installed_2014 = dest_root.join("dnd5e").join("syn-dnd-2014");
        let installed_2024 = dest_root.join("dnd5e").join("syn-dnd-2024");
        let installed_pf = dest_root.join("pathfinder").join("syn-pf-core");
        assert!(installed_2014.join("pack.json").is_file());
        assert!(installed_2024.join("pack.json").is_file());
        assert!(installed_pf.join("pack.json").is_file());

        // Delete original source to verify packs were copied cleanly into dest_root.
        fs::remove_dir_all(&source_root).unwrap();

        let registry = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(registry.total_packs(), 3);
        assert_eq!(registry.total_entries(), 6);
        assert_eq!(registry.item_statuses().len(), 3);
        assert!(registry.item_statuses().iter().all(|s| s.error.is_none()));
        assert_eq!(
            registry
                .item_statuses()
                .iter()
                .find(|s| s.name == "syn-dnd-2014")
                .unwrap()
                .system_ids,
            vec![String::from("dnd5e")]
        );
        assert_eq!(
            registry
                .item_statuses()
                .iter()
                .find(|s| s.name == "syn-dnd-2014")
                .unwrap()
                .editions,
            vec![String::from("2014")]
        );

        let dnd_2014 = registry.query(&CompendiumQuery {
            system_id: Some("dnd5e"),
            edition: Some("2014"),
            category: None,
            search: "",
        });
        assert_eq!(dnd_2014.len(), 2);
        assert!(dnd_2014.iter().all(|e| e.pack_id == "syn-dnd-2014"));

        let item_hit = registry.query(&CompendiumQuery {
            system_id: Some("dnd5e"),
            edition: Some("2014"),
            category: Some("items"),
            search: "utility gear",
        });
        assert_eq!(item_hit.len(), 1);
        assert_eq!(item_hit[0].entry.id, "syn-dnd-2014_item_beta");

        let cats = registry.categories_for(Some("dnd5e"), Some("2014"));
        assert_eq!(cats, vec![String::from("classes"), String::from("items")]);

        // Re-importing the already-installed folder overwrites/keeps cleanly without duplicate-ID error.
        let reimport = import_compendium_sources(&dest_root, std::slice::from_ref(&installed_2014));
        assert_eq!(reimport.imported, vec![String::from("syn-dnd-2014")]);
        assert!(reimport.errors.is_empty());

        // Reject removing outside dest_root; allow removing depth-2 items and clean up empty system dir.
        let outside = root.join("outside.txt");
        fs::write(&outside, "keep").unwrap();
        assert!(matches!(
            remove_compendium_item(&dest_root, &outside),
            Err(CompendiumError::Validation { .. })
        ));
        assert!(remove_compendium_item(&dest_root, &installed_pf).unwrap());
        assert!(!dest_root.join("pathfinder").exists());
        assert!(remove_compendium_item(&dest_root, &installed_2014).unwrap());
        assert!(dest_root.join("dnd5e").is_dir());
        let after_remove = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(after_remove.total_packs(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn imports_compressed_zip_archives_and_isolates_malformed_items() {
        let root = temp_compendium_dir("zip_and_errors");
        let src_dir = root.join("sources");
        let dest_root = root.join("compendiums");
        fs::create_dir_all(&src_dir).unwrap();
        let good_zip = src_dir.join("synthetic-pack.zip");
        let manifest_json = serde_json::json!({
            "schema_version": 2,
            "id": "syn-zip-pack",
            "name": "Synthetic Zip Pack",
            "system_id": "dnd5e",
            "edition": "2014",
            "categories": {
                "spells": "data/spells.json"
            }
        });
        let spells_json = serde_json::json!([
            {
                "id": "spell_arc_one",
                "name": "Example Arc One",
                "tags": ["utility"],
                "summary": "Synthetic spell entry inside deflate zip.",
                "data": { "rank": 1 }
            }
        ]);
        let zip_bytes = build_test_zip(&[
            (
                "nested/pack.json",
                &serde_json::to_vec_pretty(&manifest_json).unwrap(),
                false,
            ),
            (
                "nested/data/spells.json",
                &serde_json::to_vec_pretty(&spells_json).unwrap(),
                true,
            ),
        ]);
        fs::write(&good_zip, zip_bytes).unwrap();

        let good_dir = src_dir.join("good-folder");
        write_synthetic_pack(&good_dir, "syn-folder-pack", "dnd5e", Some("2024"), None);

        let bad_schema_dir = src_dir.join("bad-schema");
        fs::create_dir_all(&bad_schema_dir).unwrap();
        fs::write(
            bad_schema_dir.join("pack.json"),
            r#"{"schema_version":99,"id":"bad-v","name":"Bad","system_id":"dnd5e","categories":{"items":"items.json"}}"#,
        )
        .unwrap();

        let dup_entry_dir = src_dir.join("dup-entries");
        fs::create_dir_all(&dup_entry_dir).unwrap();
        fs::write(
            dup_entry_dir.join("pack.json"),
            r#"{"schema_version":2,"id":"dup-e","name":"Dup","system_id":"dnd5e","categories":{"items":"items.json"}}"#,
        )
        .unwrap();
        fs::write(
            dup_entry_dir.join("items.json"),
            r#"[{"id":"same","name":"One"},{"id":"same","name":"Two"}]"#,
        )
        .unwrap();

        assert!(matches!(
            load_packs_from_path(&bad_schema_dir),
            Err(CompendiumError::UnsupportedSchemaVersion { found: 99, .. })
        ));
        assert!(matches!(
            load_packs_from_path(&dup_entry_dir),
            Err(CompendiumError::DuplicateEntryId { .. })
        ));

        let escape_dir = src_dir.join("escape-path");
        fs::create_dir_all(&escape_dir).unwrap();
        fs::write(
            escape_dir.join("pack.json"),
            r#"{"schema_version":2,"id":"escape","name":"Escape","system_id":"dnd5e","categories":{"items":"../secret.json"}}"#,
        )
        .unwrap();
        assert!(matches!(
            load_packs_from_path(&escape_dir),
            Err(CompendiumError::Validation { .. })
        ));

        let bad_json_dir = src_dir.join("bad-json");
        fs::create_dir_all(&bad_json_dir).unwrap();
        fs::write(
            bad_json_dir.join("pack.json"),
            r#"{"schema_version":2,"id":"bad-json","name":"BadJson","system_id":"dnd5e","categories":{"items":"items.json"}}"#,
        )
        .unwrap();
        fs::write(bad_json_dir.join("items.json"), "{not-an-array").unwrap();
        let bad_json_err = load_packs_from_path(&bad_json_dir).unwrap_err().to_string();
        assert!(bad_json_err.contains("items.json"));

        // Batch import copies valid .zip + folder while rejecting invalid sources cleanly.
        let report = import_compendium_sources(
            &dest_root,
            &[
                good_zip.clone(),
                good_dir.clone(),
                bad_schema_dir.clone(),
                dup_entry_dir.clone(),
            ],
        );
        assert_eq!(report.imported.len(), 2);
        assert_eq!(report.errors.len(), 2);
        assert!(dest_root.join("dnd5e").join("synthetic-pack.zip").is_file());
        assert!(dest_root.join("dnd5e").join("syn-folder-pack").join("pack.json").is_file());
        assert!(!dest_root.join("dnd5e").join("bad-v").exists());
        assert!(!dest_root.join("dnd5e").join("dup-e").exists());

        // Placing a malformed item directly inside dest_root is isolated without breaking valid packs.
        let manual_bad = dest_root.join("zzz-broken");
        fs::create_dir_all(&manual_bad).unwrap();
        fs::write(
            manual_bad.join("pack.json"),
            r#"{"schema_version":99,"id":"broken","name":"Broken","system_id":"dnd5e","categories":{"items":"items.json"}}"#,
        )
        .unwrap();

        let registry = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(registry.total_packs(), 2);
        assert_eq!(registry.total_entries(), 3);
        assert_eq!(registry.item_statuses().len(), 3);
        assert!(registry
            .item_statuses()
            .iter()
            .filter(|s| s.name != "zzz-broken")
            .all(|s| s.error.is_none()));
        assert!(registry
            .item_statuses()
            .iter()
            .find(|s| s.name == "zzz-broken")
            .unwrap()
            .error
            .is_some());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_entry_to_sheet_patches_fields_and_records_provenance() {
        let mut sheet = Map::new();
        sheet.insert(String::from("class_name"), Value::String(String::new()));
        sheet.insert(String::from("race"), Value::String(String::new()));

        let class_entry = CompendiumEntry {
            id: String::from("cls_example"),
            name: String::from("Example Guardian"),
            category: String::from("classes"),
            tags: vec![],
            summary: String::new(),
            data: Value::Null,
            sheet_patch: Some(Map::from_iter([(
                String::from("class_name"),
                Value::String(String::from("Example Guardian")),
            )])),
        };
        apply_entry_to_sheet(&mut sheet, "syn-pack", &class_entry);
        assert_eq!(sheet["class_name"], "Example Guardian");

        let item_entry = CompendiumEntry {
            id: String::from("item_lantern"),
            name: String::from("Example Lantern"),
            category: String::from("items"),
            tags: vec![],
            summary: String::new(),
            data: Value::Null,
            sheet_patch: None,
        };
        apply_entry_to_sheet(&mut sheet, "syn-pack", &item_entry);
        apply_entry_to_sheet(&mut sheet, "syn-pack", &item_entry);
        assert!(sheet.get("inventory_notes").is_none());
        assert_eq!(sheet["sheet_inventory"][0]["name"], "Example Lantern");
        assert_eq!(sheet["sheet_inventory"][0]["quantity"], 2);
        assert_eq!(sheet["_compendium_refs"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn validates_multi_pack_companion_repo_contract_layout() {
        let root = temp_compendium_dir("companion_contract");
        let source_repo = root.join("rpg-atelier-source");
        write_synthetic_pack(
            &source_repo.join("dnd5e/2014/core-phb"),
            "dnd5e-2014-phb-syn",
            "dnd5e",
            Some("2014"),
            Some("core-phb"),
        );
        write_synthetic_pack(
            &source_repo.join("dnd5e/2014/core-mm"),
            "dnd5e-2014-mm-syn",
            "dnd5e",
            Some("2014"),
            Some("core-mm"),
        );
        write_synthetic_pack(
            &source_repo.join("dnd5e/2014/core-dmg"),
            "dnd5e-2014-dmg-syn",
            "dnd5e",
            Some("2014"),
            Some("core-dmg"),
        );

        let registry = CompendiumRegistry::reload_from_dir(&source_repo);
        assert_eq!(registry.total_packs(), 3);
        assert_eq!(registry.total_entries(), 6);
        let hits = registry.query(&CompendiumQuery {
            system_id: Some("dnd5e"),
            edition: Some("2014"),
            category: None,
            search: "example",
        });
        assert_eq!(hits.len(), 6);

        let _ = fs::remove_dir_all(&root);
    }

    fn write_custom_synthetic_pack(
        dir: &Path,
        pack_id: &str,
        system_id: &str,
        edition: Option<&str>,
        version: &str,
        entries: &[(&str, &str, &str)],
    ) {
        fs::create_dir_all(dir).unwrap();
        let mut categories = BTreeMap::new();
        categories.insert(String::from("items"), String::from("items.json"));
        let manifest = CompendiumManifest {
            schema_version: COMPENDIUM_SCHEMA_VERSION,
            id: pack_id.to_string(),
            name: format!("Synthetic {pack_id}"),
            system_id: system_id.to_string(),
            version: version.to_string(),
            edition: edition.map(str::to_string),
            source: Some(String::from("synthetic")),
            description: Some(String::from("Synthetic test fixture.")),
            categories,
        };
        fs::write(
            dir.join("pack.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
        let items: Vec<Value> = entries
            .iter()
            .map(|(id, name, summary)| {
                serde_json::json!({
                    "id": id,
                    "name": name,
                    "category": "items",
                    "tags": ["synthetic"],
                    "summary": summary,
                    "data": { "item_type": "gear", "weight": 1 }
                })
            })
            .collect();
        fs::write(dir.join("items.json"), serde_json::to_vec_pretty(&items).unwrap()).unwrap();
    }

    #[test]
    fn reimporting_updated_pack_folder_replaces_existing_entries_without_duplicates() {
        let root = temp_compendium_dir("replace_folder");
        let v1_dir = root.join("src-v1").join("syn-pack");
        let v2_dir = root.join("src-v2").join("syn-pack");
        let dest_root = root.join("compendiums");

        write_custom_synthetic_pack(
            &v1_dir,
            "syn-pack",
            "dnd5e",
            Some("2014"),
            "1.0.0",
            &[("item_one", "First Kit v1", "Initial fixture summary.")],
        );
        let first = import_compendium_sources(&dest_root, std::slice::from_ref(&v1_dir));
        assert_eq!(first.imported, vec![String::from("syn-pack")]);
        assert!(first.replaced.is_empty());
        assert!(first.errors.is_empty());

        write_custom_synthetic_pack(
            &v2_dir,
            "syn-pack",
            "dnd5e",
            Some("2014"),
            "2.0.0",
            &[
                ("item_one", "First Kit v2", "Updated fixture summary."),
                ("item_two", "Second Kit v2", "Added fixture entry."),
            ],
        );
        let second = import_compendium_sources(&dest_root, std::slice::from_ref(&v2_dir));
        assert_eq!(second.imported, vec![String::from("syn-pack")]);
        assert_eq!(second.replaced, vec![String::from("syn-pack")]);
        assert!(second.errors.is_empty());

        let registry = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(registry.total_packs(), 1);
        assert_eq!(registry.total_entries(), 2);
        let updated = registry.get("syn-pack", "item_one").unwrap();
        assert_eq!(updated.pack_version, "2.0.0");
        assert_eq!(updated.entry.name, "First Kit v2");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn importing_renamed_zip_or_folder_replaces_conflicting_pack_ids_and_preserves_partial_zip_packs() {
        let root = temp_compendium_dir("replace_zip_partial");
        let src_dir = root.join("sources");
        let dest_root = root.join("compendiums");
        fs::create_dir_all(&src_dir).unwrap();

        let pack_a_manifest = serde_json::json!({
            "schema_version": 2,
            "id": "syn-alpha",
            "name": "Alpha",
            "system_id": "dnd5e",
            "version": "1.0.0",
            "edition": "2014",
            "categories": { "items": "items.json" }
        });
        let pack_a_items = serde_json::json!([
            { "id": "alpha_item", "name": "Alpha Old", "summary": "Old alpha." }
        ]);
        let pack_b_manifest = serde_json::json!({
            "schema_version": 2,
            "id": "syn-beta",
            "name": "Beta",
            "system_id": "dnd5e",
            "version": "1.0.0",
            "edition": "2014",
            "categories": { "items": "items.json" }
        });
        let pack_b_items = serde_json::json!([
            { "id": "beta_item", "name": "Beta Keep", "summary": "Non-overlapping beta." }
        ]);

        let multi_zip = src_dir.join("bundle-v1.zip");
        let multi_bytes = build_test_zip(&[
            ("alpha/pack.json", &serde_json::to_vec(&pack_a_manifest).unwrap(), true),
            ("alpha/items.json", &serde_json::to_vec(&pack_a_items).unwrap(), true),
            ("beta/pack.json", &serde_json::to_vec(&pack_b_manifest).unwrap(), true),
            ("beta/items.json", &serde_json::to_vec(&pack_b_items).unwrap(), true),
        ]);
        fs::write(&multi_zip, multi_bytes).unwrap();

        let rep1 = import_compendium_sources(&dest_root, std::slice::from_ref(&multi_zip));
        assert_eq!(rep1.imported, vec![String::from("bundle-v1.zip")]);
        assert!(rep1.errors.is_empty());

        // Import a renamed zip replacing only syn-alpha; syn-beta must survive cleanly.
        let pack_a_v2_manifest = serde_json::json!({
            "schema_version": 2,
            "id": "syn-alpha",
            "name": "Alpha",
            "system_id": "dnd5e",
            "version": "1.1.0",
            "edition": "2014",
            "categories": { "items": "items.json" }
        });
        let pack_a_v2_items = serde_json::json!([
            { "id": "alpha_item", "name": "Alpha Zip v2", "summary": "New zip alpha." }
        ]);
        let renamed_zip = src_dir.join("alpha-v2.zip");
        let alpha_v2_bytes = build_test_zip(&[
            ("pack.json", &serde_json::to_vec(&pack_a_v2_manifest).unwrap(), true),
            ("items.json", &serde_json::to_vec(&pack_a_v2_items).unwrap(), true),
        ]);
        fs::write(&renamed_zip, alpha_v2_bytes).unwrap();

        let rep2 = import_compendium_sources(&dest_root, std::slice::from_ref(&renamed_zip));
        assert_eq!(rep2.imported, vec![String::from("alpha-v2.zip")]);
        assert_eq!(rep2.replaced, vec![String::from("syn-alpha")]);
        assert!(rep2.errors.is_empty());
        assert!(!dest_root.join("dnd5e").join("bundle-v1.zip").exists());

        let reg2 = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(reg2.total_packs(), 2);
        assert!(reg2.item_statuses().iter().all(|s| s.error.is_none()));
        assert_eq!(reg2.get("syn-alpha", "alpha_item").unwrap().entry.name, "Alpha Zip v2");
        assert_eq!(reg2.get("syn-beta", "beta_item").unwrap().entry.name, "Beta Keep");

        // Switch syn-alpha from .zip to an unpacked folder; old archive must be removed.
        let alpha_dir = src_dir.join("alpha-dir");
        write_custom_synthetic_pack(
            &alpha_dir,
            "syn-alpha",
            "dnd5e",
            Some("2014"),
            "2.0.0",
            &[("alpha_item", "Alpha Folder v3", "Replaced zip cleanly.")],
        );
        let rep3 = import_compendium_sources(&dest_root, std::slice::from_ref(&alpha_dir));
        assert_eq!(rep3.imported, vec![String::from("syn-alpha")]);
        assert_eq!(rep3.replaced, vec![String::from("syn-alpha")]);
        assert!(!dest_root.join("dnd5e").join("alpha-v2.zip").exists());

        let reg3 = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(reg3.total_packs(), 2);
        assert_eq!(reg3.total_entries(), 2);
        assert_eq!(reg3.get("syn-alpha", "alpha_item").unwrap().entry.name, "Alpha Folder v3");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn registry_deduplicates_identical_entry_keys_across_packs_preferring_newer_version() {
        let root = temp_compendium_dir("cross_pack_dedup");
        let dest_root = root.join("compendiums");

        write_custom_synthetic_pack(
            &dest_root.join("dnd5e").join("pack-old"),
            "pack-old",
            "dnd5e",
            Some("2024"),
            "1.0.0",
            &[("shared_entry", "Old Entry", "From older pack.")],
        );
        write_custom_synthetic_pack(
            &dest_root.join("dnd5e").join("pack-new"),
            "pack-new",
            "dnd5e",
            Some("2024"),
            "2.1.0",
            &[("shared_entry", "New Entry", "From newer pack.")],
        );

        let registry = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(registry.total_packs(), 2);
        assert_eq!(registry.total_entries(), 1);
        let hits = registry.query(&CompendiumQuery {
            system_id: Some("dnd5e"),
            edition: Some("2024"),
            category: Some("items"),
            search: "entry",
        });
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].pack_id, "pack-new");
        assert_eq!(hits[0].entry.name, "New Entry");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn lazy_loaded_registry_drops_payload_in_index_and_resolves_full_entry_on_demand() {
        let root = temp_compendium_dir("lazy_resolve");
        let dest_root = root.join("compendiums");

        let dir_pack = dest_root.join("dnd5e").join("syn-dir-lazy");
        fs::create_dir_all(&dir_pack).unwrap();
        let dir_manifest = serde_json::json!({
            "schema_version": 2,
            "id": "syn-dir-lazy",
            "name": "Lazy Dir Pack",
            "system_id": "dnd5e",
            "edition": "2014",
            "categories": { "monsters": "monsters.json" }
        });
        let dir_monsters = serde_json::json!([
            {
                "id": "mon_alpha",
                "name": "Synthetic Sentinel",
                "tags": ["construct"],
                "summary": "Heavy fixture sentinel.",
                "data": {
                    "ac": 16,
                    "hp": 45,
                    "challenge_rating": "3",
                    "xp": 700,
                    "abilities": { "str": 16, "dex": 10, "con": 14, "int": 6, "wis": 10, "cha": 6 }
                },
                "sheet_patch": { "ac": 16 }
            }
        ]);
        fs::write(dir_pack.join("pack.json"), serde_json::to_vec_pretty(&dir_manifest).unwrap()).unwrap();
        fs::write(dir_pack.join("monsters.json"), serde_json::to_vec_pretty(&dir_monsters).unwrap()).unwrap();

        let zip_manifest = serde_json::json!({
            "schema_version": 2,
            "id": "syn-zip-lazy",
            "name": "Lazy Zip Pack",
            "system_id": "dnd5e",
            "edition": "2024",
            "categories": { "items": "items.json" }
        });
        let zip_items = serde_json::json!([
            {
                "id": "item_omega",
                "name": "Synthetic Chronometer",
                "tags": ["gear"],
                "summary": "Portable timing instrument.",
                "data": { "item_type": "gear", "cost": "25 GP", "weight": 2 },
                "sheet_patch": { "inventory_notes": "Synthetic Chronometer" }
            }
        ]);
        let zip_bytes = build_test_zip(&[
            ("pack.json", &serde_json::to_vec_pretty(&zip_manifest).unwrap(), true),
            ("items.json", &serde_json::to_vec_pretty(&zip_items).unwrap(), true),
        ]);
        fs::write(dest_root.join("dnd5e").join("lazy-zip.zip"), zip_bytes).unwrap();

        let registry = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(registry.total_packs(), 2);
        assert_eq!(registry.total_entries(), 2);

        let dir_indexed = registry.get("syn-dir-lazy", "mon_alpha").unwrap();
        assert!(dir_indexed.entry.data.is_null());
        assert!(dir_indexed.entry.sheet_patch.is_none());
        assert_eq!(dir_indexed.challenge_rating.as_deref(), Some("3"));
        assert_eq!(dir_indexed.xp, Some(700));

        let zip_indexed = registry.get("syn-zip-lazy", "item_omega").unwrap();
        assert!(zip_indexed.entry.data.is_null());
        assert!(zip_indexed.entry.sheet_patch.is_none());

        let resolved_dir = registry.resolve_entry("syn-dir-lazy", "mon_alpha").unwrap();
        assert_eq!(resolved_dir.data["ac"], 16);
        assert_eq!(resolved_dir.data["hp"], 45);
        assert_eq!(resolved_dir.sheet_patch.as_ref().unwrap()["ac"], 16);

        let resolved_zip = registry.resolve_entry("syn-zip-lazy", "item_omega").unwrap();
        assert_eq!(resolved_zip.data["cost"], "25 GP");
        assert_eq!(resolved_zip.data["weight"], 2);
        assert_eq!(
            resolved_zip.sheet_patch.as_ref().unwrap()["inventory_notes"],
            "Synthetic Chronometer"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn multi_edition_pack_matches_each_listed_edition_once_and_records_status_tokens() {
        let root = temp_compendium_dir("multi_edition_pack");
        let shared_dir = root.join("dnd5e").join("shared-items");
        fs::create_dir_all(&shared_dir).unwrap();
        let manifest = serde_json::json!({
            "schema_version": 2,
            "id": "syn-shared-pack",
            "name": "Synthetic Shared Pack",
            "system_id": "dnd5e",
            "edition": "2014, 2024",
            "categories": { "items": "items.json" }
        });
        let items = serde_json::json!([
            {
                "id": "item_shared",
                "name": "Synthetic Utility Kit",
                "tags": ["2014", "2024", "gear"],
                "summary": "Shared synthetic equipment entry.",
                "data": { "item_type": "gear", "cost": "5 GP", "weight": 1 }
            }
        ]);
        fs::write(shared_dir.join("pack.json"), serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
        fs::write(shared_dir.join("items.json"), serde_json::to_vec_pretty(&items).unwrap()).unwrap();

        let registry = CompendiumRegistry::reload_from_dir(&root);
        assert_eq!(registry.total_packs(), 1);
        assert_eq!(registry.total_entries(), 1);
        assert_eq!(
            registry.item_statuses()[0].editions,
            vec![String::from("2014"), String::from("2024")]
        );
        assert_eq!(
            registry
                .query(&CompendiumQuery {
                    system_id: Some("dnd5e"),
                    edition: Some("2014"),
                    ..Default::default()
                })
                .len(),
            1
        );
        assert_eq!(
            registry
                .query(&CompendiumQuery {
                    system_id: Some("dnd5e"),
                    edition: Some("2024"),
                    ..Default::default()
                })
                .len(),
            1
        );
        assert_eq!(
            registry
                .query(&CompendiumQuery {
                    system_id: Some("dnd5e"),
                    edition: None,
                    ..Default::default()
                })
                .len(),
            1
        );
        assert!(registry
            .query(&CompendiumQuery {
                system_id: Some("dnd5e"),
                edition: Some("3.5e"),
                ..Default::default()
            })
            .is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn build_creature_sheet_maps_core_stats_actions_and_source_provenance() {
        let entry = CompendiumEntry {
            id: String::from("syn_warden"),
            name: String::from("Synthetic Colossus"),
            category: String::from("monsters"),
            tags: vec![String::from("construct")],
            summary: String::from("Large mechanical sentinel."),
            data: serde_json::json!({
                "size": "Large",
                "creature_type": "Construct",
                "alignment": "Unaligned",
                "ac": 16,
                "hp": 45,
                "speed": { "walk": 30, "fly": 20 },
                "abilities": { "str": 18, "dex": 10, "con": 16, "int": 6, "wis": 10, "cha": 5 },
                "challenge_rating": "3",
                "damage_resistances": ["cold"],
                "actions": [
                    { "name": "Slam", "attack_bonus": 6, "description": "Melee attack." }
                ]
            }),
            sheet_patch: None,
        };
        let sheet = build_creature_sheet_from_compendium("syn-pack", &entry);
        assert_eq!(sheet["actor_kind"], "monster");
        assert_eq!(sheet["hp"], 45);
        assert_eq!(sheet["max_hp"], 45);
        assert_eq!(sheet["temp_hp"], 0);
        assert_eq!(sheet["ac"], 16);
        assert_eq!(sheet["speed"], 30);
        assert_eq!(sheet["str"], 18);
        assert_eq!(sheet["cr"], "3");
        assert_eq!(sheet["size"], "Large");
        assert_eq!(sheet["compendium_source"]["pack_id"], "syn-pack");
        assert_eq!(sheet["compendium_source"]["entry_id"], "syn_warden");
        assert_eq!(sheet["actions"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn rejects_v1_manifest_and_deprecated_v1_keys_with_clear_errors() {
        let root = temp_compendium_dir("reject_v1");

        // 1. Reject schema_version: 1 manifest
        let v1_dir = root.join("v1-manifest");
        fs::create_dir_all(&v1_dir).unwrap();
        fs::write(
            v1_dir.join("pack.json"),
            r#"{"schema_version":1,"id":"old-v1","name":"Old","system_id":"dnd5e","categories":{"items":"items.json"}}"#,
        )
        .unwrap();
        fs::write(v1_dir.join("items.json"), "[]").unwrap();
        assert!(matches!(
            load_packs_from_path(&v1_dir),
            Err(CompendiumError::UnsupportedSchemaVersion { found: 1, expected: 2, .. })
        ));

        // 2. Reject deprecated v1 keys across categories
        let cases: &[(&str, &str, &str)] = &[
            (
                "spells",
                r#"[{"id":"s1","name":"Ember Bolt","data":{"level":1}}]"#,
                "level",
            ),
            (
                "spells",
                r#"[{"id":"s2","name":"Ember Bolt","data":{"casting_time":"Action"}}]"#,
                "casting_time",
            ),
            (
                "spells",
                r#"[{"id":"s3","name":"Ember Bolt","data":{"higher_levels":"More damage."}}]"#,
                "higher_levels",
            ),
            (
                "spells",
                r#"[{"id":"s4","name":"Tide Mend","data":{"healing_formula":"1d4 + spellcasting ability modifier"}}]"#,
                "spell_mod",
            ),
            (
                "items",
                r#"[{"id":"i1","name":"Sunspire Wand","data":{"charges":7}}]"#,
                "charges",
            ),
            (
                "actions",
                r#"[{"id":"a1","name":"Iron Slash","data":{"reach_or_range":"5 ft."}}]"#,
                "reach_or_range",
            ),
            (
                "feats",
                r#"[{"id":"f1","name":"Lantern Ward","data":{"uses":1}}]"#,
                "uses",
            ),
            (
                "spells",
                r#"[{"id":"s5","name":"Arc Ray","data":{"attack_type":"ranged"}}]"#,
                "ranged_spell",
            ),
        ];
        for (idx, (cat, json_body, expected_substr)) in cases.iter().enumerate() {
            let dir = root.join(format!("bad-case-{idx}"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("pack.json"),
                format!(
                    r#"{{"schema_version":2,"id":"bad-{idx}","name":"Bad {idx}","system_id":"dnd5e","categories":{{"{cat}":"{cat}.json"}}}}"#
                ),
            )
            .unwrap();
            fs::write(dir.join(format!("{cat}.json")), json_body).unwrap();
            let err = load_packs_from_path(&dir).unwrap_err();
            let msg = err.to_string();
            assert!(
                msg.contains(expected_substr),
                "case {idx} ({cat}): expected '{expected_substr}' in error '{msg}'"
            );
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_entry_to_sheet_populates_structured_actions_and_defenses() {
        let mut sheet = Map::new();
        let spell = CompendiumEntry {
            id: String::from("frost_orb"),
            name: String::from("Frost Orb"),
            category: String::from("spells"),
            tags: vec![],
            summary: String::from("Chilling sphere."),
            data: serde_json::json!({
                "casting_time": "1 action",
                "range": "60 feet",
                "save_ability": "dex",
                "save_half_on_success": true,
                "damage_parts": [{ "formula": "4d6", "damage_type": "cold" }]
            }),
            sheet_patch: None,
        };
        let weapon = CompendiumEntry {
            id: String::from("sun_blade"),
            name: String::from("Sun Blade"),
            category: String::from("items"),
            tags: vec![],
            summary: String::from("Radiant weapon."),
            data: serde_json::json!({
                "range": "5 ft.",
                "damage_parts": [{ "formula": "1d8+4", "damage_type": "radiant" }],
                "damage_resistances": ["radiant"]
            }),
            sheet_patch: None,
        };
        let feat = CompendiumEntry {
            id: String::from("second_wind"),
            name: String::from("Second Wind"),
            category: String::from("feats"),
            tags: vec![],
            summary: String::from("Self-restore burst."),
            data: serde_json::json!({
                "uses": 1,
                "recharge": "short rest",
                "effects": [{
                    "name": "Second Wind",
                    "healing_formula": "1d10+5",
                    "uses": 1,
                    "description": "Recover HP."
                }]
            }),
            sheet_patch: None,
        };

        apply_entry_to_sheet(&mut sheet, "core", &spell);
        apply_entry_to_sheet(&mut sheet, "core", &weapon);
        apply_entry_to_sheet(&mut sheet, "core", &feat);

        assert_eq!(sheet["sheet_spells"].as_array().unwrap().len(), 1);
        assert_eq!(sheet["sheet_attacks"].as_array().unwrap().len(), 1);
        assert_eq!(sheet["sheet_features"].as_array().unwrap().len(), 1);
        assert_eq!(sheet["sheet_inventory"].as_array().unwrap().len(), 1);
        // Item defenses remain gated on InventoryItem (never leaked onto base sheet).
        assert!(sheet.get("damage_resistances").is_none());
        assert_eq!(
            sheet["sheet_inventory"][0]["damage_resistances"],
            serde_json::json!(["radiant"])
        );
        // Clean notes: no spell_notes / inventory_notes dumps.
        assert!(sheet.get("spell_notes").is_none());
        assert!(sheet.get("inventory_notes").is_none());
        assert_eq!(sheet["sheet_spells"][0]["prepared"], true);
        assert_eq!(sheet["sheet_attacks"][0]["activation"], "Action");
        assert_eq!(sheet["sheet_features"][0]["recharge"], "Short Rest");
        assert_eq!(sheet["_compendium_refs"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn standardize_v2_weapons_charges_species_class_and_derived_bonuses() {
        let mut sheet: Map<String, Value> = serde_json::from_value(serde_json::json!({
            "level": 5,
            "str": 16,
            "dex": 12,
            "race": "Wayfarer",
            "sheet_features": [{
                "id": "ddb_feat_99",
                "name": "Lantern Ward",
                "external_ref": { "id": 99, "entity_type_id": 1 },
                "uses_max": 2,
                "uses_remaining": 1
            }]
        }))
        .unwrap();

        // Thrown melee weapon stays melee_weapon with str_mod + magic bonus.
        let javelin = CompendiumEntry {
            id: String::from("jav_plus_1"),
            name: String::from("Arc Javelin"),
            category: String::from("items"),
            tags: vec![],
            summary: String::from("Thrown spear."),
            data: serde_json::json!({
                "item_type": "weapon",
                "category": "Weapon",
                "range": "30/120 ft.",
                "weapon_properties": ["Thrown"],
                "damage_parts": [{ "formula": "1d6", "damage_type": "piercing" }],
                "bonuses": { "attack": 1, "damage": 1 },
                "cost": 250.5,
                "attunement_requirement": "by a spellcaster"
            }),
            sheet_patch: None,
        };
        // Charged wand gets charge tracker + *_spell attack type on effects.
        let wand = CompendiumEntry {
            id: String::from("sunspire_wand"),
            name: String::from("Sunspire Wand"),
            category: String::from("items"),
            tags: vec![],
            summary: String::from("Solar wand."),
            data: serde_json::json!({
                "item_type": "wand",
                "category": "Wand",
                "uses_max": 7,
                "recharge": "Dawn",
                "damage_resistances": ["fire"],
                "effects": [{
                    "name": "Sunbeam",
                    "activation": "action",
                    "attack_type": "ranged",
                    "description": "Projects solar bolt."
                }]
            }),
            sheet_patch: None,
        };
        // Species patch with "species" maps to "race" on 2014 sheets and adds traits.
        let species = CompendiumEntry {
            id: String::from("riverfolk"),
            name: String::from("Riverfolk"),
            category: String::from("species"),
            tags: vec![],
            summary: String::from("River dwellers."),
            data: serde_json::json!({
                "traits": [{ "name": "Keen Eyes", "description": "Sharp vision." }]
            }),
            sheet_patch: Some(serde_json::from_value(serde_json::json!({ "species": "Riverfolk" })).unwrap()),
        };
        // Class sets spellcasting_ability when empty.
        let cls = CompendiumEntry {
            id: String::from("oracle"),
            name: String::from("Oracle"),
            category: String::from("classes"),
            tags: vec![],
            summary: String::from("Caster class."),
            data: serde_json::json!({ "spellcasting": { "ability": "Wisdom", "type": "full" } }),
            sheet_patch: None,
        };
        // Feat with generic sub-effect name never clobbers DDB entry or other feat.
        let feat_a = CompendiumEntry {
            id: String::from("feat_a"),
            name: String::from("Lantern Ward"),
            category: String::from("feats"),
            tags: vec![],
            summary: String::from("Ward feat."),
            data: serde_json::json!({
                "effects": [{ "name": "Benefit", "description": "First benefit." }]
            }),
            sheet_patch: None,
        };
        let feat_b = CompendiumEntry {
            id: String::from("feat_b"),
            name: String::from("Storm Step"),
            category: String::from("feats"),
            tags: vec![],
            summary: String::from("Step feat."),
            data: serde_json::json!({
                "effects": [{ "name": "Benefit", "description": "Second benefit." }]
            }),
            sheet_patch: None,
        };
        let spell = CompendiumEntry {
            id: String::from("ember_bolt"),
            name: String::from("Ember Bolt"),
            category: String::from("spells"),
            tags: vec![],
            summary: String::from("Hot bolt."),
            data: serde_json::json!({
                "spell_level": 3,
                "activation": "action",
                "range": "120 ft.",
                "upcast_note": "Increases by 1d6 for each slot level above 3rd.",
                "damage_parts": [{ "formula": "6d6", "damage_type": "fire" }]
            }),
            sheet_patch: None,
        };

        for entry in [&javelin, &wand, &species, &cls, &feat_a, &feat_b, &spell] {
            apply_entry_to_sheet(&mut sheet, "syn", entry);
        }

        // 2014 sheet keeps "race" and never acquires "species".
        assert_eq!(sheet["race"], "Riverfolk");
        assert!(sheet.get("species").is_none());
        assert_eq!(sheet["spellcasting_ability"], "wis");
        assert_eq!(sheet["sheet_inventory"][0]["cost"], "250.5 gp");
        assert_eq!(sheet["sheet_inventory"][0]["category"], "Weapon");
        assert!(sheet.get("damage_resistances").is_none());

        let actions = crate::combat::extract_actor_actions(&sheet, &Map::new());
        let jav_act = actions.iter().find(|a| a.name == "Arc Javelin").unwrap();
        assert_eq!(jav_act.attack_type.as_deref(), Some("melee_weapon"));
        assert_eq!(jav_act.attack_ability.as_deref(), Some("str"));
        assert_eq!(jav_act.attack_bonus_misc, Some(1));
        assert_eq!(jav_act.damage_bonus_misc, Some(1));
        assert_eq!(jav_act.attack_bonus, Some(6)); // unequipped: str +3, prof +3
        assert_eq!(jav_act.damage_parts[0].formula, "1d6+3");

        // Equipping Arc Javelin without attuning keeps bonuses inactive (attunement_requirement set).
        sheet["sheet_inventory"][0]["equipped"] = Value::Bool(true);
        let actions_eq_only = crate::combat::extract_actor_actions(&sheet, &Map::new());
        let jav_eq_only = actions_eq_only.iter().find(|a| a.name == "Arc Javelin").unwrap();
        assert_eq!(jav_eq_only.attack_bonus, Some(6));
        assert_eq!(jav_eq_only.damage_parts[0].formula, "1d6+3");

        // Equipping and attuning Arc Javelin activates its +1 attack and +1 damage bonuses.
        sheet["sheet_inventory"][0]["attuned"] = Value::Bool(true);
        let actions_eq = crate::combat::extract_actor_actions(&sheet, &Map::new());
        let jav_eq = actions_eq.iter().find(|a| a.name == "Arc Javelin").unwrap();
        assert_eq!(jav_eq.attack_bonus, Some(7)); // str +3, prof +3, misc +1
        assert_eq!(jav_eq.damage_parts[0].formula, "1d6+4");

        // Unequipping reverts both attack and damage bonuses.
        sheet["sheet_inventory"][0]["equipped"] = Value::Bool(false);
        let actions_uneq = crate::combat::extract_actor_actions(&sheet, &Map::new());
        let jav_uneq = actions_uneq.iter().find(|a| a.name == "Arc Javelin").unwrap();
        assert_eq!(jav_uneq.attack_bonus, Some(6));
        assert_eq!(jav_uneq.damage_parts[0].formula, "1d6+3");

        let sunbeam = actions.iter().find(|a| a.name.contains("Sunbeam")).unwrap();
        assert_eq!(sunbeam.attack_type.as_deref(), Some("ranged_spell"));

        let wand_tracker = actions.iter().find(|a| a.id.ends_with(":charges")).unwrap();
        assert_eq!(wand_tracker.uses_max, Some(7));
        assert_eq!(wand_tracker.recharge.as_deref(), Some("Dawn"));

        // Sub-effects stay scoped and never overwrite DDB entry or each other.
        assert!(actions.iter().any(|a| a.id == "ddb_feat_99"));
        assert!(actions.iter().any(|a| a.name == "Lantern Ward — Benefit"));
        assert!(actions.iter().any(|a| a.name == "Storm Step — Benefit"));

        // Spell preserves level, prepared, and auto-parsed upcast_scaling.
        let sp = actions.iter().find(|a| a.name == "Ember Bolt").unwrap();
        assert_eq!(sp.spell_level, Some(3));
        assert_eq!(sp.prepared, Some(true));
        assert_eq!(sp.upcast_scaling.len(), 1);
        assert_eq!(sp.upcast_scaling[0].formula.as_deref(), Some("1d6"));

        // Derived PC spell snapshot omits PC-specific baked attack_bonus / save_dc.
        let actor = crate::campaign::ActorRecord {
            id: 1,
            name: String::from("Kestrel"),
            owner_peer_id: None,
            owner_name: None,
            sheet_json: serde_json::json!({
                "actor_kind": "pc",
                "sheet_spells": [{
                    "id": "ddb_spell_1",
                    "name": "Ember Bolt",
                    "spell_level": 3,
                    "attack_bonus": 9,
                    "attack_type": "ranged_spell",
                    "save_dc": 17,
                    "save_ability": "dex",
                    "description": "Baked bonuses must not leak."
                }]
            })
            .to_string(),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let derived = derive_campaign_compendium_snapshots(&[actor], 10);
        let parsed = derived[0].parse_entry().unwrap();
        assert!(parsed.data.get("attack_bonus").is_none());
        assert!(parsed.data.get("save_dc").is_none());
    }

    #[test]
    fn entry_applicability_filters_non_character_categories() {
        let make_entry = |category: &str, sheet_patch: Option<Map<String, Value>>| CompendiumEntry {
            id: format!("syn_{category}"),
            name: format!("Example {category}"),
            category: category.to_string(),
            tags: vec![],
            summary: String::new(),
            data: serde_json::json!({}),
            sheet_patch,
        };

        for cat in ["monsters", "tables", "MONSTERS", "Tables"] {
            let mut patch = Map::new();
            patch.insert(String::from("notes"), Value::String(String::from("x")));
            assert!(
                !is_entry_applicable_to_character(&make_entry(cat, None)),
                "{cat} must not apply to character"
            );
            assert!(
                !is_entry_applicable_to_character(&make_entry(cat, Some(patch))),
                "{cat} must stay excluded even with sheet_patch"
            );
        }

        for cat in [
            "classes",
            "subclasses",
            "species",
            "ancestries",
            "backgrounds",
            "items",
            "spells",
            "feats",
            "traits",
            "features",
        ] {
            assert!(
                is_entry_applicable_to_character(&make_entry(cat, None)),
                "{cat} should apply to character"
            );
        }

        assert!(!is_entry_applicable_to_character(&make_entry("lore", None)));
        let mut custom_patch = Map::new();
        custom_patch.insert(String::from("custom_note"), Value::String(String::from("ok")));
        assert!(is_entry_applicable_to_character(&make_entry(
            "lore",
            Some(custom_patch)
        )));
    }

    #[test]
    fn apply_entry_to_sheet_routes_feats_and_traits_without_writing_notes() {
        let mut sheet = Map::new();
        sheet.insert(String::from("feats_notes"), Value::String(String::new()));
        sheet.insert(String::from("general_feats"), Value::String(String::new()));

        let feat = CompendiumEntry {
            id: String::from("keen_sight"),
            name: String::from("Keen Sight"),
            category: String::from("feats"),
            tags: vec![],
            summary: String::new(),
            data: Value::Null,
            sheet_patch: None,
        };
        let trait_entry = CompendiumEntry {
            id: String::from("lantern_sigil"),
            name: String::from("Lantern Sigil"),
            category: String::from("traits"),
            tags: vec![],
            summary: String::from("Soft glow."),
            data: Value::Null,
            sheet_patch: None,
        };

        apply_entry_to_sheet(&mut sheet, "syn-pack", &feat);
        apply_entry_to_sheet(&mut sheet, "syn-pack", &trait_entry);

        assert_eq!(sheet.get("feats_notes").and_then(Value::as_str), Some(""));
        assert_eq!(sheet.get("general_feats").and_then(Value::as_str), Some(""));
        let features = sheet["sheet_features"].as_array().unwrap();
        assert_eq!(features.len(), 2);
        assert!(features
            .iter()
            .any(|f| f.get("name").and_then(Value::as_str) == Some("Keen Sight")));
        assert!(features
            .iter()
            .any(|f| f.get("name").and_then(Value::as_str) == Some("Lantern Sigil")));
    }

    #[test]
    fn derived_item_snapshots_preserve_non_empty_bonuses_and_ddb_stays_empty() {
        let shield_entry = CompendiumEntry {
            id: String::from("lantern_shield"),
            name: String::from("Lantern Shield"),
            category: String::from("items"),
            tags: vec![],
            summary: String::new(),
            data: serde_json::json!({
                "item_type": "shield",
                "ac_bonus": 2,
                "requires_attunement": true,
                "bonuses": { "ac": 1, "saving_throws": 1 }
            }),
            sheet_patch: None,
        };
        let mut sheet = Map::new();
        apply_entry_to_sheet(&mut sheet, "syn-pack", &shield_entry);
        let actors = vec![crate::campaign::ActorRecord {
            id: 1,
            name: String::from("Kestrel"),
            owner_peer_id: None,
            owner_name: None,
            sheet_json: Value::Object(sheet).to_string(),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        }];
        let derived = derive_campaign_compendium_snapshots(&actors, 100);
        let snap = derived
            .iter()
            .find(|s| s.name == "Lantern Shield")
            .expect("derived shield snapshot");
        let parsed: CompendiumEntry = serde_json::from_str(&snap.payload_json).unwrap();
        assert_eq!(parsed.data["bonuses"]["ac"], 1);
        assert_eq!(parsed.data["bonuses"]["saving_throws"], 1);
        assert!(parsed.data.get("ac_bonus").is_none());

        // D&D Beyond import leaves InventoryItem.bonuses empty so baked stats never double-count.
        let ddb_payload = serde_json::json!({
            "success": true,
            "data": {
                "name": "Rowan",
                "classes": [{ "level": 3, "definition": { "name": "Fighter", "hitDice": 10 } }],
                "stats": [
                    {"id": 1, "value": 14}, {"id": 2, "value": 12}, {"id": 3, "value": 12},
                    {"id": 4, "value": 10}, {"id": 5, "value": 10}, {"id": 6, "value": 10}
                ],
                "inventory": [{
                    "id": 9001,
                    "quantity": 1,
                    "equipped": true,
                    "isAttuned": true,
                    "definition": {
                        "id": 7001,
                        "name": "Lantern Shield",
                        "type": "Shield",
                        "canAttune": true,
                        "description": ""
                    }
                }]
            }
        });
        let mut imported =
            crate::importers::dndbeyond::parse_dndbeyond_json(ddb_payload.to_string().as_bytes())
                .unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "rpg_atelier_bonus_ddb_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let pdir = tmp.join("syn-bonus");
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::write(
            pdir.join("pack.json"),
            r#"{"schema_version":2,"id":"syn-bonus","name":"Syn Bonus","system_id":"dnd5e","edition":"2014","categories":{"items":"items.json"}}"#,
        )
        .unwrap();
        std::fs::write(
            pdir.join("items.json"),
            serde_json::to_string(&vec![shield_entry]).unwrap(),
        )
        .unwrap();
        let reg = CompendiumRegistry::reload_from_dir(&tmp);
        let _ = crate::importers::dndbeyond::enrich_character_from_compendium(
            &mut imported.character,
            &reg,
        );
        let ddb_inv = crate::inventory::extract_inventory(&imported.character.sheet_json);
        assert_eq!(ddb_inv.len(), 1);
        assert!(ddb_inv[0].bonuses.is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v2_cantrip_note_populates_character_level_scaling_and_tracks_sheet_level() {
        let cantrip = CompendiumEntry {
            id: String::from("ember_bolt_cantrip"),
            name: String::from("Ember Bolt"),
            category: String::from("spells"),
            tags: vec![],
            summary: String::from("A bright mote."),
            data: serde_json::json!({
                "spell_level": 0,
                "activation": "action",
                "range": "60 ft",
                "attack_type": "ranged_spell",
                "damage_parts": [{ "formula": "1d8", "damage_type": "fire" }],
                "upcast_note": "The damage increases by 1d8 when you reach levels 5 (2d8), 11 (3d8), and 17 (4d8)."
            }),
            sheet_patch: None,
        };
        let mut sheet = Map::new();
        sheet.insert(String::from("level"), Value::from(1));
        apply_entry_to_sheet(&mut sheet, "syn", &cantrip);
        let stored_scaling: Vec<crate::combat::SpellUpcastScaling> =
            serde_json::from_value(sheet["sheet_spells"][0]["upcast_scaling"].clone()).unwrap();
        assert_eq!(stored_scaling.len(), 1);
        assert_eq!(stored_scaling[0].mode, crate::combat::UpcastMode::CharacterLevel);

        let acts_1 = crate::combat::extract_actor_actions(&sheet, &Map::new());
        assert_eq!(acts_1[0].damage_parts[0].formula, "1d8");
        sheet.insert(String::from("level"), Value::from(11));
        let acts_11 = crate::combat::extract_actor_actions(&sheet, &Map::new());
        assert_eq!(acts_11[0].damage_parts[0].formula, "3d8");
    }

    #[test]
    fn builds_executable_monster_spellcasting_lair_actions_and_enriches_spells() {
        let spell_entry = CompendiumEntry {
            id: String::from("ember_wave"),
            name: String::from("Ember Wave"),
            category: String::from("spells"),
            tags: vec![],
            summary: String::from("Wave of fire."),
            data: serde_json::json!({
                "spell_level": 3,
                "activation": "Action",
                "range": "150 ft",
                "save_ability": "dex",
                "save_half_on_success": true,
                "damage_parts": [{ "formula": "8d6", "damage_type": "fire" }],
                "upcast_note": "Damage increases by 1d6 for each slot level above 3rd."
            }),
            sheet_patch: None,
        };
        let ray_entry = CompendiumEntry {
            id: String::from("frost_lance"),
            name: String::from("Frost Lance"),
            category: String::from("spells"),
            tags: vec![],
            summary: String::from("Cold bolt."),
            data: serde_json::json!({
                "spell_level": 1,
                "activation": "Action",
                "range": "90 ft",
                "attack_type": "ranged_spell",
                "damage_parts": [{ "formula": "3d8", "damage_type": "cold" }]
            }),
            sheet_patch: None,
        };
        let archon = CompendiumEntry {
            id: String::from("shadow_archon"),
            name: String::from("Shadow Archon"),
            category: String::from("monsters"),
            tags: vec![],
            summary: String::from("Arcane sovereign."),
            data: serde_json::json!({
                "size": "Large",
                "ac": 17,
                "hp": 140,
                "spellcasting": {
                    "ability": "Intelligence",
                    "save_dc": 18,
                    "attack_bonus": 10,
                    "description": "Spell save DC 18, +10 to hit with spell attacks.",
                    "lists": {
                        "cantrips": ["spark flick"],
                        "at_will": ["Ember Wave (level 5 version)"],
                        "2_per_day": ["frost lance"],
                        "slots": {
                            "1": { "slots": 4, "spells": ["frost lance"] },
                            "3": { "slots": 2, "spells": ["ember wave"] }
                        }
                    },
                    "innate": {
                        "ability": "Charisma",
                        "save_dc": 14,
                        "lists": {
                            "1_per_day": ["gloom veil"]
                        }
                    }
                },
                "lair_actions": [
                    "Cinder Rift: Each creature must make a DC 15 Dexterity saving throw, taking 21 (6d6) fire damage on a failed save, or half as much damage on a successful one."
                ]
            }),
            sheet_patch: None,
        };

        let mut sheet = build_creature_sheet_from_compendium("syn-pack", &archon);
        assert_eq!(sheet["spellcasting_ability"], "int");
        assert_eq!(sheet["spell_slot_1_max"], 4);
        assert_eq!(sheet["spell_slot_3_max"], 2);

        let tmp = std::env::temp_dir().join(format!(
            "rpg_atelier_monster_sc_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let pdir = tmp.join("syn-spells");
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::write(
            pdir.join("pack.json"),
            r#"{"schema_version":2,"id":"syn-spells","name":"Syn Spells","system_id":"dnd5e","edition":"2024","categories":{"spells":"spells.json"}}"#,
        )
        .unwrap();
        std::fs::write(
            pdir.join("spells.json"),
            serde_json::to_string(&vec![spell_entry, ray_entry]).unwrap(),
        )
        .unwrap();
        let reg = CompendiumRegistry::reload_from_dir(&tmp);
        let enriched = enrich_creature_spells_from_compendium(&mut sheet, Some("2024"), &reg);
        assert!(enriched >= 3);
        let _ = std::fs::remove_dir_all(&tmp);

        let acts = crate::combat::extract_actor_actions(&sheet, &Map::new());
        let wave_at_will = acts
            .iter()
            .find(|a| a.name == "Ember Wave (level 5 version)")
            .unwrap();
        assert_eq!(wave_at_will.save_dc, Some(18));
        assert_eq!(wave_at_will.save_ability.as_deref(), Some("dex"));
        assert!(wave_at_will.save_half_on_success);
        assert_eq!(wave_at_will.damage_parts[0].formula, "10d6"); // 8d6 + 2d6 (level 5)
        assert_eq!(crate::combat::action_requires_spell_slot(wave_at_will), None);

        let lance_daily = acts
            .iter()
            .find(|a| a.name == "Frost Lance" && a.uses_max == Some(2))
            .unwrap();
        assert_eq!(lance_daily.attack_bonus, Some(10));
        assert_eq!(lance_daily.recharge.as_deref(), Some("Daily"));
        assert_eq!(crate::combat::action_requires_spell_slot(lance_daily), None);

        let innate = acts.iter().find(|a| a.id.starts_with("monster_innate:")).unwrap();
        assert_eq!(innate.uses_max, Some(1));
        assert_eq!(innate.recharge.as_deref(), Some("Daily"));
        assert!(innate.description.contains("Save DC 14"));

        let lair = acts.iter().find(|a| a.category == "lair_action").unwrap();
        assert_eq!(lair.name, "Cinder Rift");
        assert_eq!(lair.save_dc, Some(15));
        assert_eq!(lair.damage_parts[0].formula, "6d6");
        assert!(lair.save_half_on_success);
    }
}
