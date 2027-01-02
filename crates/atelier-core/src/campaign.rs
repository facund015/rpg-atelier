use crate::assets::PreparedImage;
use crate::compendium::CompendiumEntry;
pub use crate::fog::{FogMode, FogOp, FogShape, SceneFogOfWar};
pub use crate::grid::MapKind;
pub use crate::overlays::{
    AoeShape, AoeTemplate, FreehandStroke, SceneOverlayOp, SceneOverlays,
};
use crate::grid::GridKind;
use crate::system_pack::{
    assemble_pack, builtin_pack, default_pack_selection, FieldKind, PackError, PackManifest,
    PackSelection, SystemPack, DEFAULT_SYSTEM_ID,
};
use rand::RngCore;
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

const SCHEMA_VERSION: i64 = 18;
pub const MIN_TOKEN_SIZE: f32 = 0.05;
pub const MIN_MAP_SCALE: f32 = 0.1;
pub const MAX_MAP_SCALE: f32 = 8.0;
pub const DEFAULT_FALLBACK_GRID_SIZE: f32 = 64.0;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("campaign name must not be blank")]
    BlankCampaignName,
    #[error("scene name must not be blank")]
    BlankSceneName,
    #[error("map name must not be blank")]
    BlankMapName,
    #[error("cannot delete the last remaining scene in a campaign")]
    CannotDeleteLastScene,
    #[error("token label must not be blank")]
    BlankTokenLabel,
    #[error("character name must not be blank")]
    BlankActorName,
    #[error("{0}")]
    Validation(String),
    #[error("campaign file does not exist: {0}")]
    FileNotFound(String),
    #[error("invalid or incompatible campaign database: {0}")]
    InvalidDatabase(String),
    #[error("system pack error: {0}")]
    SystemPack(#[from] PackError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

fn default_system_id() -> String {
    DEFAULT_SYSTEM_ID.to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoGmRecord {
    pub peer_id: String,
    pub nickname: String,
    pub granted_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDraftConflict {
    pub actor_id: i64,
    pub peer_id: String,
    pub peer_nickname: String,
    pub base_rev: i64,
    pub base_name: String,
    pub base_sheet_json: String,
    pub draft_name: String,
    pub draft_sheet_json: String,
    pub server_rev: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DraftResolution {
    AcceptDraft,
    MergeThreeWay,
    RejectDraft,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignMetadata {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    #[serde(default = "default_system_id")]
    pub system_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ddb_campaign_id: Option<u64>,
}

fn default_placement_scale() -> f32 {
    1.0
}

fn default_scene_grid_size() -> f32 {
    DEFAULT_FALLBACK_GRID_SIZE
}

fn default_scene_unit_per_cell() -> f32 {
    1.0
}

fn default_scene_unit_label() -> String {
    String::from("cell")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapRecord {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub map_kind: MapKind,
    pub grid_kind: GridKind,
    pub grid_size: f32,
    pub grid_offset_x: f32,
    pub grid_offset_y: f32,
    pub unit_per_cell: f32,
    pub unit_label: String,
    pub asset_hash: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

impl MapRecord {
    pub fn is_gridless(&self) -> bool {
        self.map_kind == MapKind::World || self.grid_kind == GridKind::None
    }
}

fn default_placement_grid_kind() -> GridKind {
    GridKind::Square
}

fn parse_grid_fields(map_kind_raw: &str, grid_kind_raw: &str) -> (MapKind, GridKind) {
    let map_kind: MapKind = map_kind_raw.parse().unwrap_or(MapKind::Zone);
    let grid_kind = match map_kind {
        MapKind::World => GridKind::None,
        MapKind::Zone => grid_kind_raw
            .parse()
            .ok()
            .filter(|k| *k != GridKind::None)
            .unwrap_or(GridKind::Square),
    };
    (map_kind, grid_kind)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneMapPlacement {
    pub id: i64,
    pub scene_id: i64,
    pub map_id: i64,
    pub x: f32,
    pub y: f32,
    #[serde(default = "default_placement_scale")]
    pub scale: f32,
    #[serde(default)]
    pub z_index: i32,
    #[serde(default)]
    pub map_kind: MapKind,
    #[serde(default = "default_placement_grid_kind")]
    pub grid_kind: GridKind,
    #[serde(default = "default_scene_grid_size")]
    pub grid_size: f32,
    #[serde(default)]
    pub grid_offset_x: f32,
    #[serde(default)]
    pub grid_offset_y: f32,
    #[serde(default = "default_scene_unit_per_cell")]
    pub unit_per_cell: f32,
    #[serde(default = "default_scene_unit_label")]
    pub unit_label: String,
}

impl SceneMapPlacement {
    pub fn from_map(
        id: i64,
        scene_id: i64,
        map: &MapRecord,
        x: f32,
        y: f32,
        scale: f32,
        z_index: i32,
    ) -> Self {
        let grid_kind = match map.map_kind {
            MapKind::World => GridKind::None,
            MapKind::Zone => map.grid_kind,
        };
        Self {
            id,
            scene_id,
            map_id: map.id,
            x,
            y,
            scale: scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE),
            z_index,
            map_kind: map.map_kind,
            grid_kind,
            grid_size: map.grid_size.max(8.0),
            grid_offset_x: map.grid_offset_x,
            grid_offset_y: map.grid_offset_y,
            unit_per_cell: map.unit_per_cell.max(0.1),
            unit_label: map.unit_label.clone(),
        }
    }

    pub fn is_gridless(&self) -> bool {
        self.map_kind == MapKind::World || self.grid_kind == GridKind::None
    }

    pub fn world_bounds(&self, map: &MapRecord) -> (f32, f32, f32, f32) {
        let s = self.scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE);
        let w = (map.width.max(1) as f32) * s;
        let h = (map.height.max(1) as f32) * s;
        (self.x, self.y, self.x + w, self.y + h)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneRecord {
    pub id: i64,
    pub name: String,
    #[serde(default = "default_scene_grid_size")]
    pub default_grid_size: f32,
    #[serde(default = "default_scene_unit_per_cell")]
    pub default_unit_per_cell: f32,
    #[serde(default = "default_scene_unit_label")]
    pub default_unit_label: String,
    #[serde(default)]
    pub camera_center_x: Option<f32>,
    #[serde(default)]
    pub camera_center_y: Option<f32>,
    #[serde(default)]
    pub camera_zoom: Option<f32>,
    #[serde(default)]
    pub placements: Vec<SceneMapPlacement>,
    #[serde(default)]
    pub fog: SceneFogOfWar,
    #[serde(default)]
    pub overlays: SceneOverlays,
}

impl SceneRecord {
    pub fn topmost_placement_at<'a>(
        &'a self,
        maps: &'a [MapRecord],
        wx: f32,
        wy: f32,
    ) -> Option<(&'a SceneMapPlacement, &'a MapRecord)> {
        self.placements.iter().rev().find_map(|p| {
            let map = maps.iter().find(|m| m.id == p.map_id)?;
            let (min_x, min_y, max_x, max_y) = p.world_bounds(map);
            (wx >= min_x && wx <= max_x && wy >= min_y && wy <= max_y).then_some((p, map))
        })
    }

    pub fn union_world_bounds(&self, maps: &[MapRecord]) -> Option<(f32, f32, f32, f32)> {
        let mut iter = self.placements.iter().filter_map(|p| {
            let map = maps.iter().find(|m| m.id == p.map_id)?;
            Some(p.world_bounds(map))
        });
        let (mut min_x, mut min_y, mut max_x, mut max_y) = iter.next()?;
        for (a, b, c, d) in iter {
            min_x = min_x.min(a);
            min_y = min_y.min(b);
            max_x = max_x.max(c);
            max_y = max_y.max(d);
        }
        Some((min_x, min_y, max_x, max_y))
    }

    pub fn next_placement_origin(&self, maps: &[MapRecord]) -> (f32, f32) {
        match self.union_world_bounds(maps) {
            Some((_, min_y, max_x, _)) => (max_x + 48.0, min_y),
            None => (0.0, 0.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenHealthBar {
    pub ratio: f32,
    #[serde(default)]
    pub has_temp_hp: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp: Option<i64>,
}

fn default_token_visible() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenRecord {
    pub id: i64,
    pub scene_id: i64,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub color: String,
    #[serde(default)]
    pub actor_id: Option<i64>,
    #[serde(default)]
    pub image_asset_hash: Option<String>,
    #[serde(default = "default_token_visible")]
    pub visible_to_players: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_bar: Option<TokenHealthBar>,
}

fn default_actor_rev() -> i64 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorRecord {
    pub id: i64,
    pub name: String,
    pub owner_peer_id: Option<String>,
    #[serde(default)]
    pub owner_name: Option<String>,
    pub sheet_json: String,
    #[serde(default = "default_actor_rev")]
    pub rev: i64,
    #[serde(default)]
    pub vault_linked: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Sentinel `owner_peer_id` granting shared character visibility and edit/roll access to all connected peers.
pub const EVERYONE_OWNER_ID: &str = "*";

/// Returns whether a peer with `peer_id` is allowed to view, edit, and roll for `actor`.
pub fn actor_accessible_to(actor: &ActorRecord, peer_id: &str) -> bool {
    matches!(
        actor.owner_peer_id.as_deref(),
        Some(id) if id == peer_id || id == EVERYONE_OWNER_ID
    )
}

fn json_value_as_i64(v: &serde_json::Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64))
}

/// Extracts `(hp, max_hp, temp_hp)` from a character/creature `sheet_json` when positive `max_hp` is present.
pub fn extract_actor_hp(sheet_json: &str) -> Option<(i64, i64, i64)> {
    let obj = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(sheet_json).ok()?;
    let max_hp = obj
        .get("max_hp")
        .or_else(|| obj.get("effective_max_hp"))
        .and_then(json_value_as_i64)?;
    if max_hp <= 0 {
        return None;
    }
    let hp = obj
        .get("hp")
        .and_then(json_value_as_i64)
        .unwrap_or(max_hp)
        .clamp(0, max_hp);
    let temp_hp = obj
        .get("temp_hp")
        .and_then(json_value_as_i64)
        .unwrap_or(0)
        .max(0);
    Some((hp, max_hp, temp_hp))
}

/// Returns `"monster"`, `"npc"`, or `"pc"` from `sheet_json`, defaulting to `"pc"`.
pub fn extract_actor_kind(sheet_json: &str) -> String {
    serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(sheet_json)
        .ok()
        .and_then(|obj| {
            obj.get("actor_kind")
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
        })
        .filter(|s| matches!(s.as_str(), "monster" | "npc" | "pc"))
        .unwrap_or_else(|| String::from("pc"))
}

/// Computes viewer-scoped token health bar metadata for `token`.
/// Exact numbers (`current`/`max`/`temp`) are included only for GM (`viewer_peer_id == None`) or accessible owners.
pub fn compute_token_health_bar(
    token: &TokenRecord,
    actors: &[ActorRecord],
    viewer_peer_id: Option<&str>,
) -> Option<TokenHealthBar> {
    let actor_id = token.actor_id?;
    let actor = actors.iter().find(|a| a.id == actor_id)?;
    let (cur, max, temp) = extract_actor_hp(&actor.sheet_json)?;
    let ratio = ((cur.max(0) as f32) / (max.max(1) as f32)).clamp(0.0, 1.0);
    let show_exact = viewer_peer_id.is_none_or(|pid| actor_accessible_to(actor, pid));
    Some(TokenHealthBar {
        ratio,
        has_temp_hp: temp > 0,
        current: show_exact.then_some(cur),
        max: show_exact.then_some(max),
        temp: show_exact.then_some(temp),
    })
}

/// Applies an HP delta (negative absorbs `temp_hp` first, then `hp`; positive heals up to `max_hp`).
/// Healing from `0 HP` to `> 0 HP` resets existing `death_save_successes`/`death_save_failures` keys.
pub fn apply_hp_delta(sheet_json: &str, delta: i64) -> Option<(String, i64, i64, i64)> {
    let mut obj =
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(sheet_json).ok()?;
    let (mut hp, max_hp, mut temp_hp) = extract_actor_hp(sheet_json)?;
    let old_hp = hp;
    if delta < 0 {
        let dmg = delta.saturating_neg();
        let absorbed = dmg.min(temp_hp);
        temp_hp -= absorbed;
        hp = (hp - (dmg - absorbed)).max(0);
    } else if delta > 0 {
        hp = hp.saturating_add(delta).min(max_hp);
        if old_hp == 0 && hp > 0 {
            if obj.contains_key("death_save_successes") {
                obj.insert(String::from("death_save_successes"), serde_json::Value::from(0));
            }
            if obj.contains_key("death_save_failures") {
                obj.insert(String::from("death_save_failures"), serde_json::Value::from(0));
            }
        }
    }
    obj.insert(String::from("hp"), serde_json::Value::from(hp));
    obj.insert(String::from("temp_hp"), serde_json::Value::from(temp_hp));
    let updated = serde_json::to_string(&obj).ok()?;
    Some((updated, hp, max_hp, temp_hp))
}

/// Updates `temp_hp` (clamped >= 0) inside `sheet_json`.
pub fn set_actor_temp_hp(sheet_json: &str, temp_hp: i64) -> Option<String> {
    let mut obj =
        serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(sheet_json).ok()?;
    obj.insert(String::from("temp_hp"), serde_json::Value::from(temp_hp.max(0)));
    serde_json::to_string(&obj).ok()
}

/// Maps creature size descriptors to grid token diameter in cells.
pub fn creature_size_to_token_cells(size: &str) -> f32 {
    let s = size.trim().to_ascii_lowercase();
    if s.contains("gargantuan") {
        4.0
    } else if s.contains("huge") {
        3.0
    } else if s.contains("large") {
        2.0
    } else if s.contains("tiny") {
        0.5
    } else {
        1.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRecord {
    pub hash: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: i64,
    pub kind: String,
    pub actor: String,
    pub content: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemConfigRecord {
    pub system_id: String,
    pub pack_name: String,
    pub pack_version: String,
    pub manifest_json: String,
    pub script_src: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicTarget {
    pub actor_id: i64,
    pub name: String,
    pub actor_kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OppositionChallenge {
    pub id: i64,
    pub target_actor_id: Option<i64>,
    #[serde(default)]
    pub source_actor_id: Option<i64>,
    #[serde(default)]
    pub target_is_gm: bool,
    pub label: String,
    pub target: i32,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub pending_save: Option<crate::combat::PendingSaveEffect>,
}

/// Computes campaign actors visible to players as Contest or action targets:
/// all owned/shared characters plus any actor represented by a player-visible token on the active scene.
/// Returns whether `token` is visible to player peer `viewer_peer_id` under both
/// manual `visible_to_players` toggles and per-scene Fog of War.
pub fn token_visible_to_player(
    token: &TokenRecord,
    scenes: &[SceneRecord],
    actors: &[ActorRecord],
    viewer_peer_id: &str,
) -> bool {
    if !token.visible_to_players {
        return false;
    }
    if let Some(actor_id) = token.actor_id {
        if actors
            .iter()
            .any(|a| a.id == actor_id && actor_accessible_to(a, viewer_peer_id))
        {
            return true;
        }
    }
    scenes
        .iter()
        .find(|s| s.id == token.scene_id)
        .is_none_or(|s| s.fog.is_point_revealed(token.x, token.y))
}

pub fn compute_public_targets(snap: &CampaignSnapshot) -> Vec<PublicTarget> {
    let active_scene = snap.active_scene();
    let active_scene_id = active_scene.map(|s| s.id);
    snap.actors
        .iter()
        .filter(|actor| {
            actor.owner_peer_id.is_some()
                || active_scene_id.is_some_and(|sid| {
                    snap.tokens.iter().any(|t| {
                        t.scene_id == sid
                            && t.actor_id == Some(actor.id)
                            && t.visible_to_players
                            && active_scene.is_none_or(|sc| sc.fog.is_point_revealed(t.x, t.y))
                    })
                })
        })
        .map(|actor| PublicTarget {
            actor_id: actor.id,
            name: actor.name.clone(),
            actor_kind: extract_actor_kind(&actor.sheet_json),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompendiumSnapshot {
    pub id: String,
    pub source_pack_id: String,
    pub category: String,
    pub name: String,
    pub payload_json: String,
    pub added_at: i64,
}

impl CompendiumSnapshot {
    pub fn from_entry(
        source_pack_id: &str,
        entry: &CompendiumEntry,
        added_at: i64,
    ) -> Result<Self, StorageError> {
        let payload_json = serde_json::to_string(entry)
            .map_err(|e| StorageError::InvalidDatabase(e.to_string()))?;
        Ok(Self {
            id: format!("{source_pack_id}:{}", entry.id),
            source_pack_id: source_pack_id.to_string(),
            category: entry.category.clone(),
            name: entry.name.clone(),
            payload_json,
            added_at,
        })
    }

    pub fn parse_entry(&self) -> Result<CompendiumEntry, serde_json::Error> {
        serde_json::from_str(&self.payload_json)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitiativeEntry {
    pub id: i64,
    #[serde(default)]
    pub actor_id: Option<i64>,
    #[serde(default)]
    pub token_id: Option<i64>,
    pub name: String,
    pub initiative: i32,
    #[serde(default)]
    pub tiebreaker: i32,
    #[serde(default)]
    pub actor_kind: String,
    #[serde(default)]
    pub hidden_from_players: bool,
    #[serde(default)]
    pub sort_order: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitiativeState {
    #[serde(default)]
    pub active: bool,
    #[serde(default = "default_initiative_round")]
    pub round: u32,
    #[serde(default)]
    pub active_entry_id: Option<i64>,
    #[serde(default)]
    pub entries: Vec<InitiativeEntry>,
}

fn default_initiative_round() -> u32 {
    1
}

impl Default for InitiativeState {
    fn default() -> Self {
        Self {
            active: false,
            round: 1,
            active_entry_id: None,
            entries: Vec::new(),
        }
    }
}

impl InitiativeState {
    pub fn sort_entries(&mut self) {
        self.entries.sort_by(|a, b| {
            b.initiative
                .cmp(&a.initiative)
                .then_with(|| b.tiebreaker.cmp(&a.tiebreaker))
                .then_with(|| a.sort_order.cmp(&b.sort_order))
                .then_with(|| a.id.cmp(&b.id))
        });
        for (idx, entry) in self.entries.iter_mut().enumerate() {
            entry.sort_order = idx as i32;
        }
    }

    pub fn start_encounter(&mut self) {
        self.sort_entries();
        self.active = true;
        self.round = self.round.max(1);
        self.active_entry_id = self.entries.first().map(|e| e.id);
    }

    pub fn step_next_turn(&mut self) -> Option<&InitiativeEntry> {
        if self.entries.is_empty() {
            self.active_entry_id = None;
            return None;
        }
        if !self.active {
            self.start_encounter();
            return self.active_entry();
        }
        let cur_idx = self
            .active_entry_id
            .and_then(|aid| self.entries.iter().position(|e| e.id == aid));
        let next_idx = match cur_idx {
            Some(idx) if idx + 1 < self.entries.len() => idx + 1,
            Some(_) => {
                self.round = self.round.saturating_add(1).max(1);
                0
            }
            None => 0,
        };
        self.active_entry_id = Some(self.entries[next_idx].id);
        self.entries.get(next_idx)
    }

    pub fn step_prev_turn(&mut self) -> Option<&InitiativeEntry> {
        if self.entries.is_empty() {
            self.active_entry_id = None;
            return None;
        }
        if !self.active {
            self.active = true;
            self.round = self.round.max(1);
            let idx = self.entries.len() - 1;
            self.active_entry_id = Some(self.entries[idx].id);
            return self.entries.get(idx);
        }
        let cur_idx = self
            .active_entry_id
            .and_then(|aid| self.entries.iter().position(|e| e.id == aid))
            .unwrap_or(0);
        if cur_idx > 0 {
            let prev_idx = cur_idx - 1;
            self.active_entry_id = Some(self.entries[prev_idx].id);
            self.entries.get(prev_idx)
        } else if self.round > 1 {
            self.round -= 1;
            let prev_idx = self.entries.len() - 1;
            self.active_entry_id = Some(self.entries[prev_idx].id);
            self.entries.get(prev_idx)
        } else {
            self.active_entry_id = Some(self.entries[0].id);
            self.entries.first()
        }
    }

    pub fn end_encounter(&mut self) {
        self.active = false;
        self.round = 1;
        self.active_entry_id = None;
    }

    pub fn active_entry(&self) -> Option<&InitiativeEntry> {
        if !self.active {
            return None;
        }
        let aid = self.active_entry_id?;
        self.entries.iter().find(|e| e.id == aid)
    }

    pub fn active_token_id(
        &self,
        tokens: &[TokenRecord],
        scene_id: Option<i64>,
    ) -> Option<i64> {
        let sid = scene_id?;
        let entry = self.active_entry()?;
        if let Some(tid) = entry.token_id {
            if tokens.iter().any(|t| t.id == tid && t.scene_id == sid) {
                return Some(tid);
            }
        }
        entry.actor_id.and_then(|aid| {
            tokens
                .iter()
                .find(|t| t.scene_id == sid && t.actor_id == Some(aid))
                .map(|t| t.id)
        })
    }

    pub fn reconcile_active_entry(&mut self) {
        if self.entries.is_empty() {
            self.active_entry_id = None;
            return;
        }
        if self.active {
            if !self
                .active_entry_id
                .is_some_and(|aid| self.entries.iter().any(|e| e.id == aid))
            {
                self.active_entry_id = self.entries.first().map(|e| e.id);
            }
        } else {
            self.active_entry_id = None;
        }
    }

    /// Returns a player-safe copy omitting hidden combatants and hidden active-scene tokens.
    pub fn sanitize_for_players(
        &self,
        tokens: &[TokenRecord],
        active_scene_id: Option<i64>,
    ) -> InitiativeState {
        self.sanitize_for_players_with_fog(tokens, &[], &[], active_scene_id)
    }

    /// Returns a player-safe copy omitting hidden combatants as well as unowned/non-PC
    /// active-scene tokens occluded by Fog of War.
    pub fn sanitize_for_players_with_fog(
        &self,
        tokens: &[TokenRecord],
        scenes: &[SceneRecord],
        actors: &[ActorRecord],
        active_scene_id: Option<i64>,
    ) -> InitiativeState {
        let active_fog = active_scene_id
            .and_then(|sid| scenes.iter().find(|s| s.id == sid))
            .map(|s| &s.fog)
            .filter(|f| f.enabled);
        let is_token_fog_hidden = |t: &TokenRecord| -> bool {
            let Some(fog) = active_fog else {
                return false;
            };
            if fog.is_point_revealed(t.x, t.y) {
                return false;
            }
            // Owned PC actors stay in turn order even while inside fog.
            let is_owned_pc = t.actor_id.is_some_and(|aid| {
                actors
                    .iter()
                    .any(|a| a.id == aid && a.owner_peer_id.is_some())
            });
            !is_owned_pc
        };
        let filtered_entries: Vec<InitiativeEntry> = self
            .entries
            .iter()
            .filter(|entry| {
                if entry.hidden_from_players {
                    return false;
                }
                if let Some(tid) = entry.token_id {
                    if tokens.iter().find(|t| t.id == tid).is_some_and(|t| {
                        !t.visible_to_players
                            || (Some(t.scene_id) == active_scene_id && is_token_fog_hidden(t))
                    }) {
                        return false;
                    }
                }
                if let (Some(aid), Some(sid)) = (entry.actor_id, active_scene_id) {
                    if tokens.iter().any(|t| {
                        t.scene_id == sid
                            && t.actor_id == Some(aid)
                            && (!t.visible_to_players || is_token_fog_hidden(t))
                    }) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();
        let active_entry_id = if self.active {
            self.active_entry_id
                .filter(|aid| filtered_entries.iter().any(|e| e.id == *aid))
        } else {
            None
        };
        InitiativeState {
            active: self.active,
            round: self.round.max(1),
            active_entry_id,
            entries: filtered_entries,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignSnapshot {
    pub metadata: CampaignMetadata,
    #[serde(default)]
    pub active_scene_id: Option<i64>,
    #[serde(default)]
    pub maps: Vec<MapRecord>,
    pub scenes: Vec<SceneRecord>,
    pub tokens: Vec<TokenRecord>,
    pub log_entries: Vec<LogEntry>,
    #[serde(default)]
    pub actors: Vec<ActorRecord>,
    #[serde(default)]
    pub system_config: Option<SystemConfigRecord>,
    #[serde(default)]
    pub opposition_queue: Vec<OppositionChallenge>,
    #[serde(default)]
    pub compendium_snapshots: Vec<CompendiumSnapshot>,
    #[serde(default)]
    pub public_targets: Vec<PublicTarget>,
    #[serde(default)]
    pub initiative: InitiativeState,
}

impl CampaignSnapshot {
    pub fn active_scene_index(&self) -> Option<usize> {
        self.active_scene_id
            .and_then(|id| self.scenes.iter().position(|s| s.id == id))
            .or_else(|| (!self.scenes.is_empty()).then_some(0))
    }

    pub fn active_scene(&self) -> Option<&SceneRecord> {
        self.active_scene_index().and_then(|i| self.scenes.get(i))
    }

    pub fn active_scene_mut(&mut self) -> Option<&mut SceneRecord> {
        self.active_scene_index()
            .and_then(|i| self.scenes.get_mut(i))
    }

    pub fn map_by_id(&self, map_id: i64) -> Option<&MapRecord> {
        self.maps.iter().find(|m| m.id == map_id)
    }

    pub fn map_by_id_mut(&mut self, map_id: i64) -> Option<&mut MapRecord> {
        self.maps.iter_mut().find(|m| m.id == map_id)
    }

    pub fn active_scene_asset_hashes(&self) -> Vec<String> {
        let Some(scene) = self.active_scene() else {
            return Vec::new();
        };
        let mut hashes = Vec::new();
        for p in &scene.placements {
            if let Some(map) = self.map_by_id(p.map_id) {
                if !map.asset_hash.is_empty() && !hashes.contains(&map.asset_hash) {
                    hashes.push(map.asset_hash.clone());
                }
            }
        }
        hashes
    }
}

#[derive(Debug)]
pub struct CampaignStore {
    conn: Connection,
    path: std::path::PathBuf,
}

impl CampaignStore {
    /// Creates a new schema v5 campaign database at `path` formatted for `system_id` using default modules.
    pub fn create(path: impl AsRef<Path>, name: &str, system_id: &str) -> Result<Self, StorageError> {
        if name.trim().is_empty() {
            return Err(StorageError::BlankCampaignName);
        }
        let selection = default_pack_selection(system_id.trim())?;
        Self::create_with_options(path, name, system_id, &selection)
    }

    /// Creates a new schema v5 campaign database at `path` formatted for `system_id` and `selection`.
    pub fn create_with_options(
        path: impl AsRef<Path>,
        name: &str,
        system_id: &str,
        selection: &PackSelection,
    ) -> Result<Self, StorageError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankCampaignName);
        }
        let system_key = system_id.trim();
        let (pack, manifest_json, script_src) = assemble_pack(system_key, selection)?;
        let sheet_table = sheet_table_name(&pack.manifest.id)?;
        let sheet_ddl = create_sheet_table_sql(&sheet_table, &pack.manifest)?;

        if let Some(parent) = path
            .as_ref()
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(path.as_ref())?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS schema_meta (
                version INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS campaigns (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                host_secret_key BLOB,
                system_id TEXT NOT NULL,
                active_scene_id INTEGER,
                ddb_campaign_id INTEGER
            );
            CREATE TABLE IF NOT EXISTS system_config (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                system_id TEXT NOT NULL,
                pack_name TEXT NOT NULL,
                pack_version TEXT NOT NULL,
                manifest_json TEXT NOT NULL,
                script_src TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS assets (
                hash TEXT PRIMARY KEY,
                mime TEXT NOT NULL,
                width INTEGER NOT NULL,
                height INTEGER NOT NULL,
                data BLOB NOT NULL
            );
            CREATE TABLE IF NOT EXISTS maps (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 1.0,
                unit_label TEXT NOT NULL DEFAULT 'cell',
                asset_hash TEXT NOT NULL,
                width INTEGER NOT NULL DEFAULT 1024,
                height INTEGER NOT NULL DEFAULT 1024
            );
            CREATE TABLE IF NOT EXISTS scenes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                default_grid_size REAL NOT NULL DEFAULT 64.0,
                default_unit_per_cell REAL NOT NULL DEFAULT 1.0,
                default_unit_label TEXT NOT NULL DEFAULT 'cell',
                camera_center_x REAL,
                camera_center_y REAL,
                camera_zoom REAL,
                fog_json TEXT NOT NULL DEFAULT '',
                overlays_json TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS scene_maps (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL,
                map_id INTEGER NOT NULL,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                scale REAL NOT NULL DEFAULT 1.0,
                z_index INTEGER NOT NULL DEFAULT 0,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 1.0,
                unit_label TEXT NOT NULL DEFAULT 'cell',
                FOREIGN KEY (scene_id) REFERENCES scenes(id),
                FOREIGN KEY (map_id) REFERENCES maps(id)
            );
            CREATE TABLE IF NOT EXISTS tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL,
                label TEXT NOT NULL,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                size REAL NOT NULL DEFAULT 1.0,
                color TEXT NOT NULL DEFAULT '#3b82f6',
                actor_id INTEGER,
                image_asset_hash TEXT,
                visible_to_players INTEGER NOT NULL DEFAULT 1,
                FOREIGN KEY (scene_id) REFERENCES scenes(id)
            );
            CREATE TABLE IF NOT EXISTS actors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                owner_peer_id TEXT,
                owner_name TEXT,
                sheet_json TEXT NOT NULL,
                rev INTEGER NOT NULL DEFAULT 1,
                vault_linked INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS log_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                actor TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS compendium_snapshots (
                id TEXT PRIMARY KEY,
                source_pack_id TEXT NOT NULL,
                category TEXT NOT NULL,
                name TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                added_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS initiative_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                active INTEGER NOT NULL DEFAULT 0,
                round INTEGER NOT NULL DEFAULT 1,
                active_entry_id INTEGER
            );
            CREATE TABLE IF NOT EXISTS initiative_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                actor_id INTEGER,
                token_id INTEGER,
                name TEXT NOT NULL,
                initiative INTEGER NOT NULL DEFAULT 0,
                tiebreaker INTEGER NOT NULL DEFAULT 0,
                actor_kind TEXT NOT NULL DEFAULT 'pc',
                hidden_from_players INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS co_gms (
                peer_id TEXT PRIMARY KEY,
                nickname TEXT NOT NULL,
                granted_at INTEGER NOT NULL
            );
            INSERT OR IGNORE INTO initiative_state (id, active, round, active_entry_id) VALUES (1, 0, 1, NULL);
            ",
        )?;
        conn.execute_batch(&sheet_ddl)?;

        let now = unix_timestamp();
        let secret_key = generate_secret_key();
        conn.execute("DELETE FROM schema_meta", [])?;
        conn.execute(
            "INSERT INTO schema_meta (version) VALUES (?1)",
            params![SCHEMA_VERSION],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO campaigns (id, name, created_at, host_secret_key, system_id) VALUES (1, ?1, ?2, ?3, ?4)",
            params![trimmed, now, secret_key.as_slice(), pack.manifest.id],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO system_config (id, system_id, pack_name, pack_version, manifest_json, script_src) VALUES (1, ?1, ?2, ?3, ?4, ?5)",
            params![
                pack.manifest.id,
                pack.manifest.name,
                pack.manifest.version,
                manifest_json,
                script_src
            ],
        )?;

        let scene_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM scenes", [], |r| r.get(0))?;
        if scene_count == 0 {
            let defaults = &pack.manifest.scene_defaults;
            conn.execute(
                "INSERT INTO scenes (name, default_grid_size, default_unit_per_cell, default_unit_label) VALUES ('Default Scene', ?1, ?2, ?3)",
                params![
                    defaults.grid_size.max(8.0),
                    defaults.unit_per_cell.max(0.1),
                    defaults.unit_label
                ],
            )?;
            let default_scene_id = conn.last_insert_rowid();
            conn.execute(
                "UPDATE campaigns SET active_scene_id = ?1 WHERE id = 1",
                params![default_scene_id],
            )?;
        }

        Ok(Self {
            conn,
            path: path.as_ref().to_path_buf(),
        })
    }

    /// Opens an existing campaign database, migrating v1/v2 schemas safely to v3.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path_ref = path.as_ref();
        if !path_ref.exists() {
            return Err(StorageError::FileNotFound(
                path_ref.display().to_string(),
            ));
        }

        // Open read-only first to validate schema without touching invalid files on disk.
        let ro_conn = Connection::open_with_flags(
            path_ref,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| StorageError::InvalidDatabase(e.to_string()))?;

        let version: i64 = ro_conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .map_err(|e| StorageError::InvalidDatabase(e.to_string()))?;
        if !(1..=SCHEMA_VERSION).contains(&version) {
            return Err(StorageError::InvalidDatabase(format!(
                "unsupported schema version {version} (expected 1..={SCHEMA_VERSION})"
            )));
        }

        let _: (i64, String, i64) = ro_conn
            .query_row(
                "SELECT id, name, created_at FROM campaigns WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|e| StorageError::InvalidDatabase(e.to_string()))?;
        drop(ro_conn);

        let mut conn = Connection::open_with_flags(
            path_ref,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| StorageError::InvalidDatabase(e.to_string()))?;

        if version < 2 {
            migrate_v1_to_v2(&mut conn)?;
        }
        if version < 3 {
            migrate_v2_to_v3(&mut conn)?;
        }
        if version < 4 {
            migrate_v3_to_v4(&mut conn)?;
        }
        if version < 5 {
            migrate_v4_to_v5(&mut conn)?;
        }
        if version < 6 {
            migrate_v5_to_v6(&mut conn)?;
        }
        if version < 7 {
            migrate_v6_to_v7(&mut conn)?;
        }
        if version < 8 {
            migrate_v7_to_v8(&mut conn)?;
        }
        if version < 9 {
            migrate_v8_to_v9(&mut conn)?;
        }
        if version < 10 {
            migrate_v9_to_v10(&mut conn)?;
        }
        if version < 11 {
            migrate_v10_to_v11(&mut conn)?;
        }
        if version < 12 {
            migrate_v11_to_v12(&mut conn)?;
        }
        if version < 13 {
            migrate_v12_to_v13(&mut conn)?;
        }
        if version < 14 {
            migrate_v13_to_v14(&mut conn)?;
        }
        if version < 15 {
            migrate_v14_to_v15(&mut conn)?;
        }
        if version < 16 {
            migrate_v15_to_v16(&mut conn)?;
        }
        if version < 17 {
            migrate_v16_to_v17(&mut conn)?;
        }
        if version < 18 {
            migrate_v17_to_v18(&mut conn)?;
        }
        ensure_scene_maps_grid_columns(&mut conn)?;
        refresh_builtin_dnd5e_pack(&mut conn)?;

        Ok(Self {
            conn,
            path: path.as_ref().to_path_buf(),
        })
    }

    /// Returns the filesystem path of this campaign database.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the persistent 32-byte host secret key for this campaign.
    pub fn host_secret_key(&self) -> Result<[u8; 32], StorageError> {
        let raw: Option<Vec<u8>> = self.conn.query_row(
            "SELECT host_secret_key FROM campaigns WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        let Some(bytes) = raw else {
            return Err(StorageError::InvalidDatabase(
                "campaign missing host_secret_key".into(),
            ));
        };
        let key: [u8; 32] = bytes.try_into().map_err(|_| {
            StorageError::InvalidDatabase("campaign host_secret_key must be 32 bytes".into())
        })?;
        Ok(key)
    }

    /// Updates or clears the optional D&D Beyond campaign ID linked to this campaign.
    pub fn set_ddb_campaign_id(
        &self,
        ddb_campaign_id: Option<u64>,
    ) -> Result<CampaignMetadata, StorageError> {
        let sql_id: Option<i64> = match ddb_campaign_id {
            None => None,
            Some(0) => {
                return Err(StorageError::InvalidDatabase(String::from(
                    "D&D Beyond campaign ID must be positive",
                )));
            }
            Some(id) => Some(i64::try_from(id).map_err(|_| {
                StorageError::InvalidDatabase(String::from(
                    "D&D Beyond campaign ID exceeds signed 64-bit range",
                ))
            })?),
        };
        self.conn.execute(
            "UPDATE campaigns SET ddb_campaign_id = ?1 WHERE id = 1",
            params![sql_id],
        )?;
        self.conn.query_row(
            "SELECT id, name, created_at, system_id, ddb_campaign_id FROM campaigns WHERE id = 1",
            [],
            |r| {
                Ok(CampaignMetadata {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    created_at: r.get(2)?,
                    system_id: r.get(3)?,
                    ddb_campaign_id: r
                        .get::<_, Option<i64>>(4)?
                        .and_then(|v| (v > 0).then_some(v as u64)),
                })
            },
        ).map_err(StorageError::from)
    }

    pub fn load_snapshot(&self) -> Result<CampaignSnapshot, StorageError> {
        let (metadata, raw_active_scene_id) = self.conn.query_row(
            "SELECT id, name, created_at, system_id, active_scene_id, ddb_campaign_id FROM campaigns WHERE id = 1",
            [],
            |r| {
                Ok((
                    CampaignMetadata {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        created_at: r.get(2)?,
                        system_id: r.get(3)?,
                        ddb_campaign_id: r
                            .get::<_, Option<i64>>(5)?
                            .and_then(|v| (v > 0).then_some(v as u64)),
                    },
                    r.get::<_, Option<i64>>(4)?,
                ))
            },
        )?;

        let mut map_stmt = self.conn.prepare(
            "SELECT id, name, map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label, asset_hash, width, height FROM maps ORDER BY id ASC",
        )?;
        let maps = map_stmt
            .query_map([], |r| {
                let map_kind_raw: String = r.get(2)?;
                let kind_raw: String = r.get(3)?;
                let (map_kind, grid_kind) = parse_grid_fields(&map_kind_raw, &kind_raw);
                Ok(MapRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    map_kind,
                    grid_kind,
                    grid_size: r.get(4)?,
                    grid_offset_x: r.get(5)?,
                    grid_offset_y: r.get(6)?,
                    unit_per_cell: r.get(7)?,
                    unit_label: r.get(8)?,
                    asset_hash: r.get(9)?,
                    width: r.get::<_, i64>(10)?.max(1) as u32,
                    height: r.get::<_, i64>(11)?.max(1) as u32,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut placement_stmt = self.conn.prepare(
            "SELECT id, scene_id, map_id, x, y, scale, z_index, map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label FROM scene_maps ORDER BY z_index ASC, id ASC",
        )?;
        let all_placements = placement_stmt
            .query_map([], |r| {
                let map_kind_raw: String = r.get(7)?;
                let kind_raw: String = r.get(8)?;
                let (map_kind, grid_kind) = parse_grid_fields(&map_kind_raw, &kind_raw);
                Ok(SceneMapPlacement {
                    id: r.get(0)?,
                    scene_id: r.get(1)?,
                    map_id: r.get(2)?,
                    x: r.get(3)?,
                    y: r.get(4)?,
                    scale: r.get::<_, f32>(5)?.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE),
                    z_index: r.get::<_, i64>(6)? as i32,
                    map_kind,
                    grid_kind,
                    grid_size: r.get::<_, f32>(9)?.max(8.0),
                    grid_offset_x: r.get(10)?,
                    grid_offset_y: r.get(11)?,
                    unit_per_cell: r.get::<_, f32>(12)?.max(0.1),
                    unit_label: r.get(13)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut scene_stmt = self.conn.prepare(
            "SELECT id, name, default_grid_size, default_unit_per_cell, default_unit_label, camera_center_x, camera_center_y, camera_zoom, fog_json, overlays_json FROM scenes ORDER BY id ASC",
        )?;
        let mut scenes = scene_stmt
            .query_map([], |r| {
                let fog_raw: String = r.get(8)?;
                let fog = if fog_raw.trim().is_empty() {
                    SceneFogOfWar::default()
                } else {
                    serde_json::from_str::<SceneFogOfWar>(&fog_raw)
                        .map(|f| f.sanitize())
                        .unwrap_or_default()
                };
                let overlays_raw: String = r.get(9)?;
                let overlays = if overlays_raw.trim().is_empty() {
                    SceneOverlays::default()
                } else {
                    serde_json::from_str::<SceneOverlays>(&overlays_raw)
                        .map(|o| o.sanitize())
                        .unwrap_or_default()
                };
                Ok(SceneRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    default_grid_size: r.get(2)?,
                    default_unit_per_cell: r.get(3)?,
                    default_unit_label: r.get(4)?,
                    camera_center_x: r.get(5)?,
                    camera_center_y: r.get(6)?,
                    camera_zoom: r.get(7)?,
                    placements: Vec::new(),
                    fog,
                    overlays,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for p in all_placements {
            if let Some(scene) = scenes.iter_mut().find(|s| s.id == p.scene_id) {
                scene.placements.push(p);
            }
        }
        let active_scene_id = raw_active_scene_id
            .filter(|id| scenes.iter().any(|s| s.id == *id))
            .or_else(|| scenes.first().map(|s| s.id));

        let mut token_stmt = self.conn.prepare(
            "SELECT id, scene_id, label, x, y, size, color, actor_id, image_asset_hash, visible_to_players FROM tokens ORDER BY id ASC",
        )?;
        let tokens = token_stmt
            .query_map([], |r| {
                Ok(TokenRecord {
                    id: r.get(0)?,
                    scene_id: r.get(1)?,
                    label: r.get(2)?,
                    x: r.get(3)?,
                    y: r.get(4)?,
                    size: r.get(5)?,
                    color: r.get(6)?,
                    actor_id: r.get(7)?,
                    image_asset_hash: r.get(8)?,
                    visible_to_players: r.get::<_, i64>(9)? != 0,
                    health_bar: None,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut log_stmt = self.conn.prepare(
            "SELECT id, kind, actor, content, created_at FROM log_entries ORDER BY id ASC",
        )?;
        let log_entries = log_stmt
            .query_map([], |r| {
                Ok(LogEntry {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    actor: r.get(2)?,
                    content: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut actor_stmt = self.conn.prepare(
            "SELECT id, name, owner_peer_id, owner_name, sheet_json, rev, vault_linked, created_at, updated_at FROM actors ORDER BY id ASC",
        )?;
        let actors = actor_stmt
            .query_map([], |r| {
                Ok(ActorRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    owner_peer_id: r.get(2)?,
                    owner_name: r.get(3)?,
                    sheet_json: r.get(4)?,
                    rev: r.get(5)?,
                    vault_linked: r.get::<_, i64>(6)? != 0,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let system_config = self
            .conn
            .query_row(
                "SELECT system_id, pack_name, pack_version, manifest_json, script_src FROM system_config WHERE id = 1",
                [],
                |r| {
                    Ok(SystemConfigRecord {
                        system_id: r.get(0)?,
                        pack_name: r.get(1)?,
                        pack_version: r.get(2)?,
                        manifest_json: r.get(3)?,
                        script_src: r.get(4)?,
                    })
                },
            )
            .ok();

        let compendium_snapshots = read_compendium_snapshots(&self.conn)?;

        let (init_active, init_round, init_active_id) = self
            .conn
            .query_row(
                "SELECT active, round, active_entry_id FROM initiative_state WHERE id = 1",
                [],
                |r| Ok((r.get::<_, i64>(0)? != 0, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?)),
            )
            .unwrap_or((false, 1, None));
        let mut init_stmt = self.conn.prepare(
            "SELECT id, actor_id, token_id, name, initiative, tiebreaker, actor_kind, hidden_from_players, sort_order FROM initiative_entries ORDER BY sort_order ASC, id ASC",
        )?;
        let init_entries = init_stmt
            .query_map([], |r| {
                Ok(InitiativeEntry {
                    id: r.get(0)?,
                    actor_id: r.get(1)?,
                    token_id: r.get(2)?,
                    name: r.get(3)?,
                    initiative: r.get::<_, i64>(4)? as i32,
                    tiebreaker: r.get::<_, i64>(5)? as i32,
                    actor_kind: r.get(6)?,
                    hidden_from_players: r.get::<_, i64>(7)? != 0,
                    sort_order: r.get::<_, i64>(8)? as i32,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let initiative = InitiativeState {
            active: init_active,
            round: init_round.max(1) as u32,
            active_entry_id: init_active_id
                .filter(|aid| init_entries.iter().any(|e| e.id == *aid)),
            entries: init_entries,
        };

        Ok(CampaignSnapshot {
            metadata,
            active_scene_id,
            maps,
            scenes,
            tokens,
            log_entries,
            actors,
            system_config,
            opposition_queue: Vec::new(),
            compendium_snapshots,
            public_targets: Vec::new(),
            initiative,
        })
    }

    /// Returns the managed campaign directory storing cloned map files.
    pub fn maps_dir(&self) -> std::path::PathBuf {
        let stem = self
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("campaign");
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        parent.join(format!("{stem}_maps"))
    }

    /// Returns the cloned on-disk file path for a stored map asset hash and MIME type.
    pub fn cloned_map_path(&self, hash: &str, mime: &str) -> std::path::PathBuf {
        self.maps_dir()
            .join(format!("{hash}.{}", asset_extension_for_mime(mime)))
    }

    pub fn store_asset(&self, image: &PreparedImage) -> Result<String, StorageError> {
        let maps_dir = self.maps_dir();
        std::fs::create_dir_all(&maps_dir)?;
        let clone_path = self.cloned_map_path(&image.hash, &image.mime);
        if !clone_path.exists() {
            std::fs::write(&clone_path, &image.data)?;
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO assets (hash, mime, width, height, data) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                image.hash,
                image.mime,
                image.width as i64,
                image.height as i64,
                image.data
            ],
        )?;
        Ok(image.hash.clone())
    }

    pub fn load_asset(&self, hash: &str) -> Result<Option<AssetRecord>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT hash, mime, width, height, data FROM assets WHERE hash = ?1")?;
        let mut rows = stmt.query(params![hash])?;
        if let Some(r) = rows.next()? {
            Ok(Some(AssetRecord {
                hash: r.get(0)?,
                mime: r.get(1)?,
                width: r.get::<_, i64>(2)? as u32,
                height: r.get::<_, i64>(3)? as u32,
                data: r.get(4)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn load_asset_dimensions(&self, hash: &str) -> Result<Option<[u32; 2]>, StorageError> {
        let mut stmt = self
            .conn
            .prepare("SELECT width, height FROM assets WHERE hash = ?1")?;
        let mut rows = stmt.query(params![hash])?;
        if let Some(r) = rows.next()? {
            Ok(Some([
                r.get::<_, i64>(0)? as u32,
                r.get::<_, i64>(1)? as u32,
            ]))
        } else {
            Ok(None)
        }
    }

    pub fn create_map(
        &self,
        name: &str,
        map_kind: MapKind,
        asset_hash: &str,
        width: u32,
        height: u32,
    ) -> Result<MapRecord, StorageError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankMapName);
        }
        let pack = self.active_pack()?;
        let defaults = &pack.manifest.scene_defaults;
        let grid_kind = match map_kind {
            MapKind::World => GridKind::None,
            MapKind::Zone => defaults
                .grid_kind
                .parse::<GridKind>()
                .ok()
                .filter(|k| *k != GridKind::None)
                .unwrap_or(GridKind::Square),
        };
        let grid_size = defaults.grid_size.max(8.0);
        let unit_per_cell = defaults.unit_per_cell.max(0.1);
        let w = width.max(1);
        let h = height.max(1);
        self.conn.execute(
            "INSERT INTO maps (name, map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label, asset_hash, width, height) VALUES (?1, ?2, ?3, ?4, 0.0, 0.0, ?5, ?6, ?7, ?8, ?9)",
            params![
                trimmed,
                map_kind.as_str(),
                grid_kind.as_str(),
                grid_size,
                unit_per_cell,
                defaults.unit_label,
                asset_hash,
                w as i64,
                h as i64
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(MapRecord {
            id,
            name: trimmed.to_string(),
            map_kind,
            grid_kind,
            grid_size,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell,
            unit_label: defaults.unit_label.clone(),
            asset_hash: asset_hash.to_string(),
            width: w,
            height: h,
        })
    }

    pub fn update_map(&self, map: &MapRecord) -> Result<(), StorageError> {
        let trimmed = map.name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankMapName);
        }
        let grid_kind = match map.map_kind {
            MapKind::World => GridKind::None,
            MapKind::Zone if map.grid_kind == GridKind::None => GridKind::Square,
            MapKind::Zone => map.grid_kind,
        };
        self.conn.execute(
            "UPDATE maps SET name = ?1, map_kind = ?2, grid_kind = ?3, grid_size = ?4, grid_offset_x = ?5, grid_offset_y = ?6, unit_per_cell = ?7, unit_label = ?8, asset_hash = ?9, width = ?10, height = ?11 WHERE id = ?12",
            params![
                trimmed,
                map.map_kind.as_str(),
                grid_kind.as_str(),
                map.grid_size.max(8.0),
                map.grid_offset_x,
                map.grid_offset_y,
                map.unit_per_cell.max(0.1),
                map.unit_label,
                map.asset_hash,
                map.width.max(1) as i64,
                map.height.max(1) as i64,
                map.id
            ],
        )?;
        Ok(())
    }

    pub fn delete_map(&self, map_id: i64) -> Result<Vec<i64>, StorageError> {
        let tx = self.conn.unchecked_transaction()?;
        let affected_scenes: Vec<i64> = {
            let mut stmt =
                tx.prepare("SELECT DISTINCT scene_id FROM scene_maps WHERE map_id = ?1")?;
            let rows = stmt
                .query_map(params![map_id], |r| r.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        tx.execute("DELETE FROM scene_maps WHERE map_id = ?1", params![map_id])?;
        tx.execute("DELETE FROM maps WHERE id = ?1", params![map_id])?;
        tx.commit()?;
        Ok(affected_scenes)
    }

    pub fn add_map_to_scene(
        &self,
        scene_id: i64,
        map_id: i64,
        x: f32,
        y: f32,
        scale: f32,
    ) -> Result<SceneMapPlacement, StorageError> {
        let clamped_scale = scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE);
        let (map_kind_raw, grid_kind_raw, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label): (
            String,
            String,
            f32,
            f32,
            f32,
            f32,
            String,
        ) = self.conn.query_row(
            "SELECT map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label FROM maps WHERE id = ?1",
            params![map_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )?;
        let (map_kind, grid_kind) = parse_grid_fields(&map_kind_raw, &grid_kind_raw);
        let grid_size = grid_size.max(8.0);
        let unit_per_cell = unit_per_cell.max(0.1);
        let next_z: i32 = self.conn.query_row(
            "SELECT COALESCE(MAX(z_index), -1) + 1 FROM scene_maps WHERE scene_id = ?1",
            params![scene_id],
            |r| Ok(r.get::<_, i64>(0)? as i32),
        )?;
        self.conn.execute(
            "INSERT INTO scene_maps (scene_id, map_id, x, y, scale, z_index, map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                scene_id,
                map_id,
                x,
                y,
                clamped_scale,
                next_z as i64,
                map_kind.as_str(),
                grid_kind.as_str(),
                grid_size,
                grid_offset_x,
                grid_offset_y,
                unit_per_cell,
                unit_label
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(SceneMapPlacement {
            id,
            scene_id,
            map_id,
            x,
            y,
            scale: clamped_scale,
            z_index: next_z,
            map_kind,
            grid_kind,
            grid_size,
            grid_offset_x,
            grid_offset_y,
            unit_per_cell,
            unit_label,
        })
    }

    pub fn update_scene_map_placement(
        &self,
        placement: &SceneMapPlacement,
    ) -> Result<(), StorageError> {
        let grid_kind = match placement.map_kind {
            MapKind::World => GridKind::None,
            MapKind::Zone => placement.grid_kind,
        };
        self.conn.execute(
            "UPDATE scene_maps SET x = ?1, y = ?2, scale = ?3, z_index = ?4, map_kind = ?5, grid_kind = ?6, grid_size = ?7, grid_offset_x = ?8, grid_offset_y = ?9, unit_per_cell = ?10, unit_label = ?11 WHERE id = ?12",
            params![
                placement.x,
                placement.y,
                placement.scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE),
                placement.z_index as i64,
                placement.map_kind.as_str(),
                grid_kind.as_str(),
                placement.grid_size.max(8.0),
                placement.grid_offset_x,
                placement.grid_offset_y,
                placement.unit_per_cell.max(0.1),
                placement.unit_label,
                placement.id
            ],
        )?;
        Ok(())
    }

    pub fn reorder_scene_map_placement(
        &self,
        scene_id: i64,
        placement_id: i64,
        delta: i32,
    ) -> Result<Vec<SceneMapPlacement>, StorageError> {
        let tx = self.conn.unchecked_transaction()?;
        let mut placements = {
            let mut stmt = tx.prepare(
                "SELECT id, scene_id, map_id, x, y, scale, z_index, map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label FROM scene_maps WHERE scene_id = ?1 ORDER BY z_index ASC, id ASC",
            )?;
            let rows = stmt
                .query_map(params![scene_id], |r| {
                    let map_kind_raw: String = r.get(7)?;
                    let kind_raw: String = r.get(8)?;
                    let (map_kind, grid_kind) = parse_grid_fields(&map_kind_raw, &kind_raw);
                    Ok(SceneMapPlacement {
                        id: r.get(0)?,
                        scene_id: r.get(1)?,
                        map_id: r.get(2)?,
                        x: r.get(3)?,
                        y: r.get(4)?,
                        scale: r.get::<_, f32>(5)?.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE),
                        z_index: r.get::<_, i64>(6)? as i32,
                        map_kind,
                        grid_kind,
                        grid_size: r.get::<_, f32>(9)?.max(8.0),
                        grid_offset_x: r.get(10)?,
                        grid_offset_y: r.get(11)?,
                        unit_per_cell: r.get::<_, f32>(12)?.max(0.1),
                        unit_label: r.get(13)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        if let Some(pos) = placements.iter().position(|p| p.id == placement_id) {
            let len = placements.len() as i32;
            let target = (pos as i32 + delta).clamp(0, (len - 1).max(0)) as usize;
            let item = placements.remove(pos);
            placements.insert(target, item);
        }
        for (idx, p) in placements.iter_mut().enumerate() {
            p.z_index = idx as i32;
            tx.execute(
                "UPDATE scene_maps SET z_index = ?1 WHERE id = ?2",
                params![idx as i64, p.id],
            )?;
        }
        tx.commit()?;
        Ok(placements)
    }

    pub fn remove_map_from_scene(&self, placement_id: i64) -> Result<(), StorageError> {
        self.conn.execute(
            "DELETE FROM scene_maps WHERE id = ?1",
            params![placement_id],
        )?;
        Ok(())
    }

    pub fn rename_scene(&self, scene_id: i64, name: &str) -> Result<(), StorageError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankSceneName);
        }
        self.conn.execute(
            "UPDATE scenes SET name = ?1 WHERE id = ?2",
            params![trimmed, scene_id],
        )?;
        Ok(())
    }

    pub fn update_scene_camera(
        &self,
        scene_id: i64,
        center_x: f32,
        center_y: f32,
        zoom: f32,
    ) -> Result<(), StorageError> {
        if !center_x.is_finite() || !center_y.is_finite() || !zoom.is_finite() {
            return Ok(());
        }
        self.conn.execute(
            "UPDATE scenes SET camera_center_x = ?1, camera_center_y = ?2, camera_zoom = ?3 WHERE id = ?4",
            params![center_x, center_y, zoom.clamp(0.15, 6.0), scene_id],
        )?;
        Ok(())
    }

    pub fn create_scene(&self, name: &str) -> Result<SceneRecord, StorageError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankSceneName);
        }
        let pack = self.active_pack()?;
        let defaults = &pack.manifest.scene_defaults;
        let default_grid_size = defaults.grid_size.max(8.0);
        let default_unit_per_cell = defaults.unit_per_cell.max(0.1);
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO scenes (name, default_grid_size, default_unit_per_cell, default_unit_label) VALUES (?1, ?2, ?3, ?4)",
            params![
                trimmed,
                default_grid_size,
                default_unit_per_cell,
                defaults.unit_label
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "UPDATE campaigns SET active_scene_id = ?1 WHERE id = 1",
            params![id],
        )?;
        tx.commit()?;
        Ok(SceneRecord {
            id,
            name: trimmed.to_string(),
            default_grid_size,
            default_unit_per_cell,
            default_unit_label: defaults.unit_label.clone(),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog: SceneFogOfWar::default(),
            overlays: SceneOverlays::default(),
        })
    }

    pub fn update_scene_overlays(
        &self,
        scene_id: i64,
        overlays: &SceneOverlays,
    ) -> Result<SceneOverlays, StorageError> {
        let sanitized = overlays.sanitize();
        let overlays_json = if sanitized.is_empty() {
            String::new()
        } else {
            serde_json::to_string(&sanitized).map_err(|e| {
                StorageError::Validation(format!("failed to serialize overlays: {e}"))
            })?
        };
        let rows = self.conn.execute(
            "UPDATE scenes SET overlays_json = ?1 WHERE id = ?2",
            params![overlays_json, scene_id],
        )?;
        if rows == 0 {
            return Err(StorageError::Validation(format!(
                "scene {scene_id} does not exist"
            )));
        }
        Ok(sanitized)
    }

    pub fn update_scene_fog(
        &self,
        scene_id: i64,
        fog: &SceneFogOfWar,
    ) -> Result<SceneFogOfWar, StorageError> {
        let sanitized = fog.sanitize();
        let fog_json = if !sanitized.enabled && sanitized.default_hidden && sanitized.ops.is_empty() {
            String::new()
        } else {
            serde_json::to_string(&sanitized)
                .map_err(|e| StorageError::Validation(format!("failed to serialize fog: {e}")))?
        };
        let rows = self.conn.execute(
            "UPDATE scenes SET fog_json = ?1 WHERE id = ?2",
            params![fog_json, scene_id],
        )?;
        if rows == 0 {
            return Err(StorageError::Validation(format!(
                "scene {scene_id} does not exist"
            )));
        }
        Ok(sanitized)
    }

    pub fn set_active_scene(&self, scene_id: i64) -> Result<(), StorageError> {
        let exists: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM scenes WHERE id = ?1",
            params![scene_id],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Err(StorageError::InvalidDatabase(format!(
                "scene {scene_id} does not exist"
            )));
        }
        self.conn.execute(
            "UPDATE campaigns SET active_scene_id = ?1 WHERE id = 1",
            params![scene_id],
        )?;
        Ok(())
    }

    pub fn delete_scene(&self, scene_id: i64) -> Result<i64, StorageError> {
        let total: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM scenes", [], |r| r.get(0))?;
        if total <= 1 {
            return Err(StorageError::CannotDeleteLastScene);
        }
        let tx = self.conn.unchecked_transaction()?;
        let exists: i64 = tx.query_row(
            "SELECT COUNT(*) FROM scenes WHERE id = ?1",
            params![scene_id],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Err(StorageError::InvalidDatabase(format!(
                "scene {scene_id} does not exist"
            )));
        }
        tx.execute("DELETE FROM scene_maps WHERE scene_id = ?1", params![scene_id])?;
        tx.execute("DELETE FROM tokens WHERE scene_id = ?1", params![scene_id])?;
        tx.execute("DELETE FROM scenes WHERE id = ?1", params![scene_id])?;
        let current_active: Option<i64> = tx.query_row(
            "SELECT active_scene_id FROM campaigns WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        let next_active = if let Some(active) = current_active.filter(|id| *id != scene_id) {
            let still_exists: i64 = tx.query_row(
                "SELECT COUNT(*) FROM scenes WHERE id = ?1",
                params![active],
                |r| r.get(0),
            )?;
            if still_exists > 0 {
                active
            } else {
                tx.query_row("SELECT id FROM scenes ORDER BY id ASC LIMIT 1", [], |r| {
                    r.get(0)
                })?
            }
        } else {
            tx.query_row("SELECT id FROM scenes ORDER BY id ASC LIMIT 1", [], |r| {
                r.get(0)
            })?
        };
        tx.execute(
            "UPDATE campaigns SET active_scene_id = ?1 WHERE id = 1",
            params![next_active],
        )?;
        tx.commit()?;
        Ok(next_active)
    }

    pub fn create_token(
        &self,
        scene_id: i64,
        label: &str,
        x: f32,
        y: f32,
        size: f32,
        color: &str,
    ) -> Result<TokenRecord, StorageError> {
        let trimmed = label.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankTokenLabel);
        }
        let clamped_size = size.max(MIN_TOKEN_SIZE);
        self.conn.execute(
            "INSERT INTO tokens (scene_id, label, x, y, size, color, actor_id, image_asset_hash, visible_to_players) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, NULL, 1)",
            params![scene_id, trimmed, x, y, clamped_size, color],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(TokenRecord {
            id,
            scene_id,
            label: trimmed.to_string(),
            x,
            y,
            size: clamped_size,
            color: color.to_string(),
            actor_id: None,
            image_asset_hash: None,
            visible_to_players: true,
            health_bar: None,
        })
    }

    pub fn move_token(&self, token_id: i64, x: f32, y: f32) -> Result<(), StorageError> {
        self.conn.execute(
            "UPDATE tokens SET x = ?1, y = ?2 WHERE id = ?3",
            params![x, y, token_id],
        )?;
        Ok(())
    }

    pub fn update_token(&self, token: &TokenRecord) -> Result<(), StorageError> {
        let trimmed = token.label.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankTokenLabel);
        }
        self.conn.execute(
            "UPDATE tokens SET label = ?1, x = ?2, y = ?3, size = ?4, color = ?5, actor_id = ?6, image_asset_hash = ?7, visible_to_players = ?8 WHERE id = ?9",
            params![
                trimmed,
                token.x,
                token.y,
                token.size.max(MIN_TOKEN_SIZE),
                token.color,
                token.actor_id,
                token.image_asset_hash,
                i64::from(token.visible_to_players),
                token.id
            ],
        )?;
        Ok(())
    }

    pub fn delete_token(&self, token_id: i64) -> Result<(), StorageError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM tokens WHERE id = ?1", params![token_id])?;
        tx.execute(
            "UPDATE initiative_entries SET token_id = NULL WHERE token_id = ?1",
            params![token_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn create_actor(
        &self,
        name: &str,
        owner_peer_id: Option<&str>,
        sheet_json: &str,
    ) -> Result<ActorRecord, StorageError> {
        self.create_actor_with_owner(name, owner_peer_id, None, sheet_json)
    }

    pub fn create_actor_with_owner(
        &self,
        name: &str,
        owner_peer_id: Option<&str>,
        owner_name: Option<&str>,
        sheet_json: &str,
    ) -> Result<ActorRecord, StorageError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankActorName);
        }
        let clean_owner = owner_peer_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let clean_owner_name = normalize_owner_name(clean_owner.as_deref(), owner_name);
        let now = unix_timestamp();
        let pack = self.active_pack()?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO actors (name, owner_peer_id, owner_name, sheet_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![trimmed, clean_owner, clean_owner_name, sheet_json, now, now],
        )?;
        let id = tx.last_insert_rowid();
        sync_actor_to_system_table(&tx, &pack, id, sheet_json)?;
        tx.commit()?;
        Ok(ActorRecord {
            id,
            name: trimmed.to_string(),
            owner_peer_id: clean_owner,
            owner_name: clean_owner_name,
            sheet_json: sheet_json.to_string(),
            rev: 1,
            vault_linked: false,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn update_actor(&self, actor: &ActorRecord) -> Result<ActorRecord, StorageError> {
        let trimmed = actor.name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankActorName);
        }
        let clean_owner = actor
            .owner_peer_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let clean_owner_name =
            normalize_owner_name(clean_owner.as_deref(), actor.owner_name.as_deref());
        let now = unix_timestamp();
        let pack = self.active_pack()?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE actors SET name = ?1, owner_peer_id = ?2, owner_name = ?3, sheet_json = ?4, vault_linked = ?5, rev = rev + 1, updated_at = ?6 WHERE id = ?7",
            params![
                trimmed,
                clean_owner,
                clean_owner_name,
                actor.sheet_json,
                i64::from(actor.vault_linked),
                now,
                actor.id
            ],
        )?;
        let new_rev: i64 = tx
            .query_row("SELECT rev FROM actors WHERE id = ?1", params![actor.id], |r| r.get(0))
            .unwrap_or(actor.rev + 1);
        tx.execute(
            "UPDATE tokens SET label = ?1 WHERE actor_id = ?2",
            params![trimmed, actor.id],
        )?;
        sync_actor_to_system_table(&tx, &pack, actor.id, &actor.sheet_json)?;
        tx.commit()?;
        Ok(ActorRecord {
            id: actor.id,
            name: trimmed.to_string(),
            owner_peer_id: clean_owner,
            owner_name: clean_owner_name,
            sheet_json: actor.sheet_json.clone(),
            rev: new_rev,
            vault_linked: actor.vault_linked,
            created_at: actor.created_at,
            updated_at: now,
        })
    }

    /// Backfills or updates the stored display name for a peer's characters without incrementing `rev`.
    pub fn sync_owner_name_for_peer(
        &self,
        peer_id: &str,
        owner_name: &str,
    ) -> Result<usize, StorageError> {
        let clean_peer = peer_id.trim();
        let clean_name = owner_name.trim();
        if clean_peer.is_empty() || clean_peer == EVERYONE_OWNER_ID || clean_name.is_empty() {
            return Ok(0);
        }
        let changed = self.conn.execute(
            "UPDATE actors SET owner_name = ?1 WHERE owner_peer_id = ?2 AND (owner_name IS NULL OR owner_name != ?1)",
            params![clean_name, clean_peer],
        )?;
        Ok(changed)
    }

    /// Updates `vault_linked` metadata on an actor without incrementing `rev`.
    pub fn set_actor_vault_linked(
        &self,
        actor_id: i64,
        linked: bool,
    ) -> Result<Option<ActorRecord>, StorageError> {
        let now = unix_timestamp();
        let changed = self.conn.execute(
            "UPDATE actors SET vault_linked = ?1, updated_at = ?2 WHERE id = ?3",
            params![i64::from(linked), now, actor_id],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        let actor = self.conn.query_row(
            "SELECT id, name, owner_peer_id, owner_name, sheet_json, rev, vault_linked, created_at, updated_at FROM actors WHERE id = ?1",
            params![actor_id],
            |r| {
                Ok(ActorRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    owner_peer_id: r.get(2)?,
                    owner_name: r.get(3)?,
                    sheet_json: r.get(4)?,
                    rev: r.get(5)?,
                    vault_linked: r.get::<_, i64>(6)? != 0,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            },
        )?;
        Ok(Some(actor))
    }

    pub fn delete_actor(&self, actor_id: i64) -> Result<(), StorageError> {
        let system_id: String = self.conn.query_row(
            "SELECT system_id FROM campaigns WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        let table = sheet_table_name(&system_id)?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE tokens SET actor_id = NULL WHERE actor_id = ?1",
            params![actor_id],
        )?;
        tx.execute(
            &format!("DELETE FROM \"{table}\" WHERE actor_id = ?1"),
            params![actor_id],
        )?;
        tx.execute(
            "DELETE FROM initiative_entries WHERE actor_id = ?1",
            params![actor_id],
        )?;
        tx.execute(
            "UPDATE initiative_state SET active_entry_id = NULL WHERE active_entry_id IS NOT NULL AND active_entry_id NOT IN (SELECT id FROM initiative_entries)",
            [],
        )?;
        tx.execute("DELETE FROM actors WHERE id = ?1", params![actor_id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_initiative(&self, state: &InitiativeState) -> Result<InitiativeState, StorageError> {
        let tx = self.conn.unchecked_transaction()?;
        let db_max_id: i64 = tx.query_row(
            "SELECT COALESCE(MAX(id), 0) FROM initiative_entries",
            [],
            |r| r.get(0),
        )?;
        let mem_max_id = state.entries.iter().map(|e| e.id).max().unwrap_or(0);
        let mut next_id = db_max_id.max(mem_max_id).saturating_add(1).max(1);

        let mut saved_entries = Vec::with_capacity(state.entries.len());
        for (idx, raw) in state.entries.iter().enumerate() {
            let mut entry = raw.clone();
            if entry.id <= 0 {
                entry.id = next_id;
                next_id += 1;
            }
            entry.sort_order = idx as i32;
            saved_entries.push(entry);
        }

        tx.execute("DELETE FROM initiative_entries", [])?;
        for entry in &saved_entries {
            tx.execute(
                "INSERT INTO initiative_entries (id, actor_id, token_id, name, initiative, tiebreaker, actor_kind, hidden_from_players, sort_order) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    entry.id,
                    entry.actor_id,
                    entry.token_id,
                    entry.name,
                    entry.initiative as i64,
                    entry.tiebreaker as i64,
                    entry.actor_kind,
                    if entry.hidden_from_players { 1i64 } else { 0i64 },
                    entry.sort_order as i64,
                ],
            )?;
        }

        let round = state.round.max(1);
        let active_entry_id = state
            .active_entry_id
            .filter(|aid| saved_entries.iter().any(|e| e.id == *aid));
        tx.execute(
            "INSERT OR REPLACE INTO initiative_state (id, active, round, active_entry_id) VALUES (1, ?1, ?2, ?3)",
            params![
                if state.active { 1i64 } else { 0i64 },
                round as i64,
                active_entry_id
            ],
        )?;
        tx.commit()?;

        Ok(InitiativeState {
            active: state.active,
            round,
            active_entry_id,
            entries: saved_entries,
        })
    }

    fn active_pack(&self) -> Result<SystemPack, StorageError> {
        let cfg: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT manifest_json, script_src FROM system_config WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((manifest_json, script_src)) = cfg {
            return Ok(SystemPack::compile(&manifest_json, &script_src)?);
        }
        let system_id: String = self.conn.query_row(
            "SELECT system_id FROM campaigns WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        Ok(builtin_pack(&system_id)?)
    }

    pub fn append_log(
        &self,
        kind: &str,
        actor: &str,
        content: &str,
    ) -> Result<LogEntry, StorageError> {
        let created_at = unix_timestamp();
        self.conn.execute(
            "INSERT INTO log_entries (kind, actor, content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![kind, actor, content, created_at],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(LogEntry {
            id,
            kind: kind.to_string(),
            actor: actor.to_string(),
            content: content.to_string(),
            created_at,
        })
    }

    pub fn upsert_compendium_snapshot(
        &self,
        snap: &CompendiumSnapshot,
    ) -> Result<CompendiumSnapshot, StorageError> {
        let id = snap.id.trim();
        let source_pack_id = snap.source_pack_id.trim();
        let name = snap.name.trim();
        if id.is_empty() || source_pack_id.is_empty() || name.is_empty() {
            return Err(StorageError::InvalidDatabase(String::from(
                "compendium snapshot requires non-blank id, source_pack_id, and name",
            )));
        }
        let category = snap.category.trim().to_string();
        let added_at = if snap.added_at > 0 {
            snap.added_at
        } else {
            unix_timestamp()
        };
        self.conn.execute(
            "INSERT INTO compendium_snapshots (id, source_pack_id, category, name, payload_json, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                 source_pack_id = excluded.source_pack_id,
                 category = excluded.category,
                 name = excluded.name,
                 payload_json = excluded.payload_json,
                 added_at = excluded.added_at",
            params![id, source_pack_id, category, name, snap.payload_json, added_at],
        )?;
        Ok(CompendiumSnapshot {
            id: id.to_string(),
            source_pack_id: source_pack_id.to_string(),
            category,
            name: name.to_string(),
            payload_json: snap.payload_json.clone(),
            added_at,
        })
    }

    pub fn snapshot_compendium_entry(
        &self,
        source_pack_id: &str,
        entry: &CompendiumEntry,
    ) -> Result<CompendiumSnapshot, StorageError> {
        let snap = CompendiumSnapshot::from_entry(source_pack_id, entry, unix_timestamp())?;
        self.upsert_compendium_snapshot(&snap)
    }

    pub fn list_compendium_snapshots(&self) -> Result<Vec<CompendiumSnapshot>, StorageError> {
        read_compendium_snapshots(&self.conn)
    }

    pub fn delete_compendium_snapshot(&self, snapshot_id: &str) -> Result<bool, StorageError> {
        let removed = self.conn.execute(
            "DELETE FROM compendium_snapshots WHERE id = ?1",
            params![snapshot_id.trim()],
        )?;
        Ok(removed > 0)
    }

    pub fn reconcile_character_compendium_snapshots(
        &self,
        now_unix: i64,
    ) -> Result<ReconciledSnapshots, StorageError> {
        let tx = self.conn.unchecked_transaction()?;
        let actors = {
            let mut stmt = tx.prepare(
                "SELECT id, name, owner_peer_id, owner_name, sheet_json, rev, vault_linked, created_at, updated_at
                 FROM actors
                 ORDER BY id ASC",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(ActorRecord {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        owner_peer_id: r.get(2)?,
                        owner_name: r.get(3)?,
                        sheet_json: r.get(4)?,
                        rev: r.get(5)?,
                        vault_linked: r.get::<_, i64>(6)? != 0,
                        created_at: r.get(7)?,
                        updated_at: r.get(8)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };

        let desired =
            crate::compendium::derive_campaign_compendium_snapshots(&actors, now_unix);
        let desired_ids: std::collections::HashSet<&str> =
            desired.iter().map(|s| s.id.as_str()).collect();

        let existing_rows = {
            let mut stmt = tx.prepare(
                "SELECT id, source_pack_id, category, name, payload_json, added_at
                 FROM compendium_snapshots
                 WHERE source_pack_id = ?1",
            )?;
            let rows = stmt
                .query_map(params![crate::compendium::CHARACTER_DERIVED_PACK_ID], |r| {
                    Ok(CompendiumSnapshot {
                        id: r.get(0)?,
                        source_pack_id: r.get(1)?,
                        category: r.get(2)?,
                        name: r.get(3)?,
                        payload_json: r.get(4)?,
                        added_at: r.get(5)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        let existing_by_id: std::collections::HashMap<&str, &CompendiumSnapshot> = existing_rows
            .iter()
            .map(|s| (s.id.as_str(), s))
            .collect();

        let mut upserted = Vec::new();
        for snap in &desired {
            let changed = match existing_by_id.get(snap.id.as_str()) {
                None => true,
                Some(ex) => {
                    ex.category != snap.category
                        || ex.name != snap.name
                        || ex.payload_json != snap.payload_json
                }
            };
            if changed {
                tx.execute(
                    "INSERT INTO compendium_snapshots (id, source_pack_id, category, name, payload_json, added_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(id) DO UPDATE SET
                         source_pack_id = excluded.source_pack_id,
                         category = excluded.category,
                         name = excluded.name,
                         payload_json = excluded.payload_json,
                         added_at = excluded.added_at",
                    params![
                        snap.id,
                        snap.source_pack_id,
                        snap.category,
                        snap.name,
                        snap.payload_json,
                        snap.added_at
                    ],
                )?;
                upserted.push(snap.clone());
            }
        }

        let mut deleted_ids = Vec::new();
        for ex in &existing_rows {
            if !desired_ids.contains(ex.id.as_str()) {
                tx.execute(
                    "DELETE FROM compendium_snapshots WHERE id = ?1 AND source_pack_id = ?2",
                    params![ex.id, crate::compendium::CHARACTER_DERIVED_PACK_ID],
                )?;
                deleted_ids.push(ex.id.clone());
            }
        }
        deleted_ids.sort();

        tx.commit()?;
        Ok(ReconciledSnapshots {
            upserted,
            deleted_ids,
        })
    }

    /// Lists all persisted Co-GM peer grants for this campaign.
    pub fn list_co_gms(&self) -> Result<Vec<CoGmRecord>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT peer_id, nickname, granted_at
             FROM co_gms
             ORDER BY granted_at ASC, peer_id ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(CoGmRecord {
                    peer_id: r.get(0)?,
                    nickname: r.get(1)?,
                    granted_at: r.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Persists a Host-granted Co-GM peer ID, preserving `granted_at` on repeat grants.
    pub fn grant_co_gm(&self, peer_id: &str, nickname: &str) -> Result<CoGmRecord, StorageError> {
        let clean_id = peer_id.trim();
        if clean_id.is_empty() || clean_id.eq_ignore_ascii_case("gm") {
            return Err(StorageError::Validation(String::from(
                "invalid Co-GM peer ID",
            )));
        }
        let clean_nick = nickname.trim();
        let stored_nick = if clean_nick.is_empty() {
            "Co-GM"
        } else {
            clean_nick
        };
        let now = unix_timestamp();
        self.conn.execute(
            "INSERT INTO co_gms (peer_id, nickname, granted_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(peer_id) DO UPDATE SET nickname = excluded.nickname",
            params![clean_id, stored_nick, now],
        )?;
        let record = self.conn.query_row(
            "SELECT peer_id, nickname, granted_at FROM co_gms WHERE peer_id = ?1",
            params![clean_id],
            |r| {
                Ok(CoGmRecord {
                    peer_id: r.get(0)?,
                    nickname: r.get(1)?,
                    granted_at: r.get(2)?,
                })
            },
        )?;
        Ok(record)
    }

    /// Refreshes a persisted Co-GM's display nickname without changing grant status.
    pub fn update_co_gm_nickname(&self, peer_id: &str, nickname: &str) -> Result<(), StorageError> {
        let clean_id = peer_id.trim();
        let clean_nick = nickname.trim();
        if clean_id.is_empty() || clean_nick.is_empty() {
            return Ok(());
        }
        self.conn.execute(
            "UPDATE co_gms SET nickname = ?1 WHERE peer_id = ?2",
            params![clean_nick, clean_id],
        )?;
        Ok(())
    }

    /// Revokes a persisted Co-GM peer grant, returning true when a row was removed.
    pub fn revoke_co_gm(&self, peer_id: &str) -> Result<bool, StorageError> {
        let changed = self.conn.execute(
            "DELETE FROM co_gms WHERE peer_id = ?1",
            params![peer_id.trim()],
        )?;
        Ok(changed > 0)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReconciledSnapshots {
    pub upserted: Vec<CompendiumSnapshot>,
    pub deleted_ids: Vec<String>,
}

impl ReconciledSnapshots {
    pub fn is_empty(&self) -> bool {
        self.upserted.is_empty() && self.deleted_ids.is_empty()
    }
}

fn read_compendium_snapshots(conn: &Connection) -> Result<Vec<CompendiumSnapshot>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT id, source_pack_id, category, name, payload_json, added_at
         FROM compendium_snapshots
         ORDER BY name COLLATE NOCASE ASC, id ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(CompendiumSnapshot {
                id: r.get(0)?,
                source_pack_id: r.get(1)?,
                category: r.get(2)?,
                name: r.get(3)?,
                payload_json: r.get(4)?,
                added_at: r.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn migrate_v1_to_v2(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS assets (
            hash TEXT PRIMARY KEY,
            mime TEXT NOT NULL,
            width INTEGER NOT NULL,
            height INTEGER NOT NULL,
            data BLOB NOT NULL
        );
        ALTER TABLE scenes ADD COLUMN grid_offset_x REAL NOT NULL DEFAULT 0.0;
        ALTER TABLE scenes ADD COLUMN grid_offset_y REAL NOT NULL DEFAULT 0.0;
        ALTER TABLE scenes ADD COLUMN unit_per_cell REAL NOT NULL DEFAULT 5.0;
        ALTER TABLE scenes ADD COLUMN unit_label TEXT NOT NULL DEFAULT 'ft';
        ALTER TABLE scenes ADD COLUMN map_asset_hash TEXT;
        ALTER TABLE tokens ADD COLUMN color TEXT NOT NULL DEFAULT '#3b82f6';
        UPDATE schema_meta SET version = 2;
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn migrate_v2_to_v3(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    tx.execute("ALTER TABLE campaigns ADD COLUMN host_secret_key BLOB", [])?;
    let key = generate_secret_key();
    tx.execute(
        "UPDATE campaigns SET host_secret_key = ?1 WHERE id = 1 AND host_secret_key IS NULL",
        params![key.as_slice()],
    )?;
    tx.execute("UPDATE schema_meta SET version = 3", [])?;
    tx.commit()?;
    Ok(())
}

fn migrate_v3_to_v4(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        ALTER TABLE campaigns ADD COLUMN system_id TEXT NOT NULL DEFAULT 'dnd5e';
        ALTER TABLE tokens ADD COLUMN actor_id INTEGER;
        CREATE TABLE IF NOT EXISTS actors (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            owner_peer_id TEXT,
            sheet_json TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        UPDATE schema_meta SET version = 4;
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn migrate_v4_to_v5(conn: &mut Connection) -> Result<(), StorageError> {
    let system_id: String =
        conn.query_row("SELECT system_id FROM campaigns WHERE id = 1", [], |r| r.get(0))?;
    let selection = default_pack_selection(&system_id)?;
    let (pack, manifest_json, script_src) = assemble_pack(&system_id, &selection)?;
    let sheet_table = sheet_table_name(&pack.manifest.id)?;
    let sheet_ddl = create_sheet_table_sql(&sheet_table, &pack.manifest)?;

    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS system_config (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            system_id TEXT NOT NULL,
            pack_name TEXT NOT NULL,
            pack_version TEXT NOT NULL,
            manifest_json TEXT NOT NULL,
            script_src TEXT NOT NULL
        );
        ",
    )?;
    tx.execute_batch(&sheet_ddl)?;
    tx.execute(
        "INSERT OR REPLACE INTO system_config (id, system_id, pack_name, pack_version, manifest_json, script_src) VALUES (1, ?1, ?2, ?3, ?4, ?5)",
        params![
            pack.manifest.id,
            pack.manifest.name,
            pack.manifest.version,
            manifest_json,
            script_src
        ],
    )?;

    let existing_actors: Vec<(i64, String)> = {
        let mut stmt = tx.prepare("SELECT id, sheet_json FROM actors")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    for (actor_id, sheet_json) in existing_actors {
        sync_actor_to_system_table(&tx, &pack, actor_id, &sheet_json)?;
    }

    tx.execute("UPDATE schema_meta SET version = 5", [])?;
    tx.commit()?;
    Ok(())
}

fn migrate_v5_to_v6(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    let has_rev: bool = {
        let mut stmt = tx.prepare("PRAGMA table_info(actors)")?;
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols.iter().any(|c| c == "rev")
    };
    if !has_rev {
        tx.execute(
            "ALTER TABLE actors ADD COLUMN rev INTEGER NOT NULL DEFAULT 1",
            [],
        )?;
    }
    tx.execute("DELETE FROM schema_meta", [])?;
    tx.execute("INSERT INTO schema_meta (version) VALUES (6)", [])?;
    tx.commit()?;
    Ok(())
}

fn migrate_v6_to_v7(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    let scene_cols: Vec<String> = {
        let mut stmt = tx.prepare("PRAGMA table_info(scenes)")?;
        let cols = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols
    };
    if !scene_cols.iter().any(|c| c == "map_kind") {
        tx.execute(
            "ALTER TABLE scenes ADD COLUMN map_kind TEXT NOT NULL DEFAULT 'zone'",
            [],
        )?;
    }
    tx.execute(
        "UPDATE scenes SET map_kind = 'world' WHERE LOWER(grid_kind) = 'none'",
        [],
    )?;

    let campaign_cols: Vec<String> = {
        let mut stmt = tx.prepare("PRAGMA table_info(campaigns)")?;
        let cols = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols
    };
    if !campaign_cols.iter().any(|c| c == "active_scene_id") {
        tx.execute("ALTER TABLE campaigns ADD COLUMN active_scene_id INTEGER", [])?;
    }
    tx.execute(
        "UPDATE campaigns SET active_scene_id = (SELECT id FROM scenes ORDER BY id ASC LIMIT 1) WHERE id = 1 AND active_scene_id IS NULL",
        [],
    )?;
    tx.execute("DELETE FROM schema_meta", [])?;
    tx.execute("INSERT INTO schema_meta (version) VALUES (7)", [])?;
    tx.commit()?;
    Ok(())
}

fn migrate_v7_to_v8(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    let scene_cols: Vec<String> = {
        let mut stmt = tx.prepare("PRAGMA table_info(scenes)")?;
        let cols = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols
    };
    for col in ["camera_center_x", "camera_center_y", "camera_zoom"] {
        if !scene_cols.iter().any(|c| c == col) {
            tx.execute(&format!("ALTER TABLE scenes ADD COLUMN {col} REAL"), [])?;
        }
    }
    tx.execute("DELETE FROM schema_meta", [])?;
    tx.execute("INSERT INTO schema_meta (version) VALUES (8)", [])?;
    tx.commit()?;
    Ok(())
}

fn migrate_v8_to_v9(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS compendium_snapshots (
            id TEXT PRIMARY KEY,
            source_pack_id TEXT NOT NULL,
            category TEXT NOT NULL,
            name TEXT NOT NULL,
            payload_json TEXT NOT NULL,
            added_at INTEGER NOT NULL
        );
        DELETE FROM schema_meta;
        INSERT INTO schema_meta (version) VALUES (9);
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn normalize_owner_name(clean_owner_id: Option<&str>, owner_name: Option<&str>) -> Option<String> {
    match clean_owner_id {
        None | Some(EVERYONE_OWNER_ID) => None,
        Some(_) => owner_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    }
}

fn migrate_v9_to_v10(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        ALTER TABLE actors ADD COLUMN vault_linked INTEGER NOT NULL DEFAULT 0;
        DELETE FROM schema_meta;
        INSERT INTO schema_meta (version) VALUES (10);
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn migrate_v10_to_v11(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        ALTER TABLE actors ADD COLUMN owner_name TEXT;
        DELETE FROM schema_meta;
        INSERT INTO schema_meta (version) VALUES (11);
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn migrate_v11_to_v12(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    let existing_cols: Vec<String> = {
        let mut stmt = tx.prepare("PRAGMA table_info(tokens)")?;
        let cols = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols
    };
    if !existing_cols.iter().any(|c| c == "image_asset_hash") {
        tx.execute("ALTER TABLE tokens ADD COLUMN image_asset_hash TEXT", [])?;
    }
    if !existing_cols.iter().any(|c| c == "visible_to_players") {
        tx.execute(
            "ALTER TABLE tokens ADD COLUMN visible_to_players INTEGER NOT NULL DEFAULT 1",
            [],
        )?;
    }
    tx.execute("DELETE FROM schema_meta", [])?;
    tx.execute("INSERT INTO schema_meta (version) VALUES (12)", [])?;
    tx.commit()?;
    Ok(())
}

fn migrate_v12_to_v13(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS initiative_state (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            active INTEGER NOT NULL DEFAULT 0,
            round INTEGER NOT NULL DEFAULT 1,
            active_entry_id INTEGER
        );
        CREATE TABLE IF NOT EXISTS initiative_entries (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            actor_id INTEGER,
            token_id INTEGER,
            name TEXT NOT NULL,
            initiative INTEGER NOT NULL DEFAULT 0,
            tiebreaker INTEGER NOT NULL DEFAULT 0,
            actor_kind TEXT NOT NULL DEFAULT 'pc',
            hidden_from_players INTEGER NOT NULL DEFAULT 0,
            sort_order INTEGER NOT NULL DEFAULT 0
        );
        INSERT OR IGNORE INTO initiative_state (id, active, round, active_entry_id) VALUES (1, 0, 1, NULL);
        DELETE FROM schema_meta;
        INSERT INTO schema_meta (version) VALUES (13);
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn migrate_v13_to_v14(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    let has_col = {
        let mut stmt = tx.prepare("PRAGMA table_info(campaigns)")?;
        let cols = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols.iter().any(|c| c == "ddb_campaign_id")
    };
    if !has_col {
        tx.execute_batch("ALTER TABLE campaigns ADD COLUMN ddb_campaign_id INTEGER;")?;
    }
    tx.execute("DELETE FROM schema_meta", [])?;
    tx.execute("INSERT INTO schema_meta (version) VALUES (14)", [])?;
    tx.commit()?;
    Ok(())
}

fn migrate_v14_to_v15(conn: &mut Connection) -> Result<(), StorageError> {
    type OldSceneRow = (
        i64,
        String,
        String,
        String,
        f32,
        f32,
        f32,
        f32,
        String,
        Option<String>,
        Option<f32>,
        Option<f32>,
        Option<f32>,
    );
    // SQLite ignores PRAGMA foreign_keys changes inside an active transaction.
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let has_legacy_map_col = {
        let mut stmt = conn.prepare("PRAGMA table_info(scenes)")?;
        let cols = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols.iter().any(|c| c == "map_asset_hash")
    };
    let res = (|| -> Result<(), StorageError> {
        let tx = conn.transaction()?;
        if !has_legacy_map_col {
            tx.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS maps (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    map_kind TEXT NOT NULL DEFAULT 'zone',
                    grid_kind TEXT NOT NULL DEFAULT 'square',
                    grid_size REAL NOT NULL DEFAULT 64.0,
                    grid_offset_x REAL NOT NULL DEFAULT 0.0,
                    grid_offset_y REAL NOT NULL DEFAULT 0.0,
                    unit_per_cell REAL NOT NULL DEFAULT 1.0,
                    unit_label TEXT NOT NULL DEFAULT 'cell',
                    asset_hash TEXT NOT NULL,
                    width INTEGER NOT NULL DEFAULT 1024,
                    height INTEGER NOT NULL DEFAULT 1024
                );
                CREATE TABLE IF NOT EXISTS scene_maps (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    scene_id INTEGER NOT NULL,
                    map_id INTEGER NOT NULL,
                    x REAL NOT NULL DEFAULT 0.0,
                    y REAL NOT NULL DEFAULT 0.0,
                    scale REAL NOT NULL DEFAULT 1.0,
                    z_index INTEGER NOT NULL DEFAULT 0,
                    map_kind TEXT NOT NULL DEFAULT 'zone',
                    grid_kind TEXT NOT NULL DEFAULT 'square',
                    grid_size REAL NOT NULL DEFAULT 64.0,
                    grid_offset_x REAL NOT NULL DEFAULT 0.0,
                    grid_offset_y REAL NOT NULL DEFAULT 0.0,
                    unit_per_cell REAL NOT NULL DEFAULT 1.0,
                    unit_label TEXT NOT NULL DEFAULT 'cell',
                    FOREIGN KEY (scene_id) REFERENCES scenes(id),
                    FOREIGN KEY (map_id) REFERENCES maps(id)
                );
                DELETE FROM schema_meta;
                INSERT INTO schema_meta (version) VALUES (15);
                ",
            )?;
            tx.commit()?;
            return Ok(());
        }
        let old_scenes: Vec<OldSceneRow> = {
            let mut stmt = tx.prepare(
                "SELECT id, name, map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label, map_asset_hash, camera_center_x, camera_center_y, camera_zoom FROM scenes ORDER BY id ASC",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                        r.get(11)?,
                        r.get(12)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };

        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS maps (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 1.0,
                unit_label TEXT NOT NULL DEFAULT 'cell',
                asset_hash TEXT NOT NULL,
                width INTEGER NOT NULL DEFAULT 1024,
                height INTEGER NOT NULL DEFAULT 1024
            );
            CREATE TABLE IF NOT EXISTS scene_maps (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL,
                map_id INTEGER NOT NULL,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                scale REAL NOT NULL DEFAULT 1.0,
                z_index INTEGER NOT NULL DEFAULT 0,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 1.0,
                unit_label TEXT NOT NULL DEFAULT 'cell',
                FOREIGN KEY (scene_id) REFERENCES scenes(id),
                FOREIGN KEY (map_id) REFERENCES maps(id)
            );
            DROP TABLE IF EXISTS scenes_v15;
            CREATE TABLE scenes_v15 (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                default_grid_size REAL NOT NULL DEFAULT 64.0,
                default_unit_per_cell REAL NOT NULL DEFAULT 1.0,
                default_unit_label TEXT NOT NULL DEFAULT 'cell',
                camera_center_x REAL,
                camera_center_y REAL,
                camera_zoom REAL
            );
            ",
        )?;

        for (
            old_id,
            name,
            map_kind_raw,
            grid_kind_raw,
            grid_size,
            grid_offset_x,
            grid_offset_y,
            unit_per_cell,
            unit_label,
            map_asset_hash,
            camera_center_x,
            camera_center_y,
            camera_zoom,
        ) in old_scenes
        {
            tx.execute(
                "INSERT INTO scenes_v15 (id, name, default_grid_size, default_unit_per_cell, default_unit_label, camera_center_x, camera_center_y, camera_zoom) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    old_id,
                    name,
                    grid_size.max(8.0),
                    unit_per_cell.max(0.1),
                    unit_label,
                    camera_center_x,
                    camera_center_y,
                    camera_zoom
                ],
            )?;
            if let Some(hash) = map_asset_hash.filter(|h| !h.trim().is_empty()) {
                let (width, height): (i64, i64) = tx
                    .query_row(
                        "SELECT width, height FROM assets WHERE hash = ?1",
                        params![hash],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap_or((1024, 1024));
                let map_kind: MapKind = map_kind_raw.parse().unwrap_or(MapKind::Zone);
                let grid_kind = match map_kind {
                    MapKind::World => GridKind::None,
                    MapKind::Zone => grid_kind_raw
                        .parse()
                        .ok()
                        .filter(|k| *k != GridKind::None)
                        .unwrap_or(GridKind::Square),
                };
                tx.execute(
                    "INSERT INTO maps (name, map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label, asset_hash, width, height) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        name,
                        map_kind.as_str(),
                        grid_kind.as_str(),
                        grid_size.max(8.0),
                        grid_offset_x,
                        grid_offset_y,
                        unit_per_cell.max(0.1),
                        unit_label,
                        hash,
                        width.max(1),
                        height.max(1)
                    ],
                )?;
                let map_id = tx.last_insert_rowid();
                tx.execute(
                    "INSERT INTO scene_maps (scene_id, map_id, x, y, scale, z_index, map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label) VALUES (?1, ?2, 0.0, 0.0, 1.0, 0, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        old_id,
                        map_id,
                        map_kind.as_str(),
                        grid_kind.as_str(),
                        grid_size.max(8.0),
                        grid_offset_x,
                        grid_offset_y,
                        unit_per_cell.max(0.1),
                        unit_label
                    ],
                )?;
            }
        }

        tx.execute_batch(
            "
            DROP TABLE scenes;
            ALTER TABLE scenes_v15 RENAME TO scenes;
            DELETE FROM schema_meta;
            INSERT INTO schema_meta (version) VALUES (15);
            ",
        )?;
        tx.commit()?;
        Ok(())
    })();
    let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
    res
}

fn migrate_v15_to_v16(conn: &mut Connection) -> Result<(), StorageError> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS co_gms (
            peer_id TEXT PRIMARY KEY,
            nickname TEXT NOT NULL,
            granted_at INTEGER NOT NULL
        );
        DELETE FROM schema_meta;
        INSERT INTO schema_meta (version) VALUES (16);
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn migrate_v16_to_v17(conn: &mut Connection) -> Result<(), StorageError> {
    let has_fog_json = {
        let mut stmt = conn.prepare("PRAGMA table_info(scenes)")?;
        let cols = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols.iter().any(|c| c == "fog_json")
    };
    let tx = conn.transaction()?;
    if !has_fog_json {
        tx.execute_batch(
            "ALTER TABLE scenes ADD COLUMN fog_json TEXT NOT NULL DEFAULT '';",
        )?;
    }
    tx.execute_batch(
        "
        DELETE FROM schema_meta;
        INSERT INTO schema_meta (version) VALUES (17);
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn migrate_v17_to_v18(conn: &mut Connection) -> Result<(), StorageError> {
    let has_overlays_json = {
        let mut stmt = conn.prepare("PRAGMA table_info(scenes)")?;
        let cols = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols.iter().any(|c| c == "overlays_json")
    };
    let tx = conn.transaction()?;
    if !has_overlays_json {
        tx.execute_batch(
            "ALTER TABLE scenes ADD COLUMN overlays_json TEXT NOT NULL DEFAULT '';",
        )?;
    }
    tx.execute_batch(
        "
        DELETE FROM schema_meta;
        INSERT INTO schema_meta (version) VALUES (18);
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn ensure_scene_maps_grid_columns(conn: &mut Connection) -> Result<(), StorageError> {
    let has_grid_kind = {
        let mut stmt = conn.prepare("PRAGMA table_info(scene_maps)")?;
        let cols = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        cols.iter().any(|c| c == "grid_kind")
    };
    if has_grid_kind {
        return Ok(());
    }
    let tx = conn.transaction()?;
    tx.execute_batch(
        "
        ALTER TABLE scene_maps ADD COLUMN map_kind TEXT NOT NULL DEFAULT 'zone';
        ALTER TABLE scene_maps ADD COLUMN grid_kind TEXT NOT NULL DEFAULT 'square';
        ALTER TABLE scene_maps ADD COLUMN grid_size REAL NOT NULL DEFAULT 64.0;
        ALTER TABLE scene_maps ADD COLUMN grid_offset_x REAL NOT NULL DEFAULT 0.0;
        ALTER TABLE scene_maps ADD COLUMN grid_offset_y REAL NOT NULL DEFAULT 0.0;
        ALTER TABLE scene_maps ADD COLUMN unit_per_cell REAL NOT NULL DEFAULT 1.0;
        ALTER TABLE scene_maps ADD COLUMN unit_label TEXT NOT NULL DEFAULT 'cell';
        UPDATE scene_maps
        SET
            map_kind = (SELECT m.map_kind FROM maps m WHERE m.id = scene_maps.map_id),
            grid_kind = (SELECT m.grid_kind FROM maps m WHERE m.id = scene_maps.map_id),
            grid_size = (SELECT m.grid_size FROM maps m WHERE m.id = scene_maps.map_id),
            grid_offset_x = (SELECT m.grid_offset_x FROM maps m WHERE m.id = scene_maps.map_id),
            grid_offset_y = (SELECT m.grid_offset_y FROM maps m WHERE m.id = scene_maps.map_id),
            unit_per_cell = (SELECT m.unit_per_cell FROM maps m WHERE m.id = scene_maps.map_id),
            unit_label = (SELECT m.unit_label FROM maps m WHERE m.id = scene_maps.map_id)
        WHERE EXISTS (SELECT 1 FROM maps m WHERE m.id = scene_maps.map_id);
        ",
    )?;
    tx.commit()?;
    Ok(())
}

fn refresh_builtin_dnd5e_pack(conn: &mut Connection) -> Result<(), StorageError> {
    let stored: Option<(String, String, String)> = conn
        .query_row(
            "SELECT system_id, manifest_json, script_src FROM system_config WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();
    let Some((system_id, manifest_json, script_src)) = stored else {
        return Ok(());
    };
    if system_id != DEFAULT_SYSTEM_ID {
        return Ok(());
    }

    let mut selection = default_pack_selection(DEFAULT_SYSTEM_ID)?;
    if let Ok(prev_manifest) = serde_json::from_str::<PackManifest>(&manifest_json) {
        if let Some(edition) = prev_manifest
            .config
            .get("edition")
            .and_then(|v| v.as_str())
        {
            selection.insert(String::from("edition"), vec![edition.to_string()]);
        }
    }

    let (pack, latest_manifest_json, latest_script_src) =
        match assemble_pack(DEFAULT_SYSTEM_ID, &selection) {
            Ok(assembled) => assembled,
            Err(_) => {
                let fallback = default_pack_selection(DEFAULT_SYSTEM_ID)?;
                assemble_pack(DEFAULT_SYSTEM_ID, &fallback)?
            }
        };

    if manifest_json == latest_manifest_json && script_src == latest_script_src {
        return Ok(());
    }

    let table = sheet_table_name(&pack.manifest.id)?;
    let sheet_ddl = create_sheet_table_sql(&table, &pack.manifest)?;
    let cols = pack_sheet_columns(&pack.manifest)?;

    let tx = conn.transaction()?;
    tx.execute_batch(&sheet_ddl)?;
    let existing_cols: Vec<String> = {
        let mut stmt = tx.prepare(&format!("PRAGMA table_info(\"{table}\")"))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(1))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    for (col_name, kind) in cols {
        if !existing_cols.iter().any(|c| c == &col_name) {
            let col_def = match kind {
                ColumnKind::Int | ColumnKind::Bool => "INTEGER NOT NULL DEFAULT 0",
                ColumnKind::Text | ColumnKind::Json => "TEXT NOT NULL DEFAULT ''",
            };
            tx.execute(
                &format!("ALTER TABLE \"{table}\" ADD COLUMN \"{col_name}\" {col_def}"),
                [],
            )?;
        }
    }
    tx.execute(
        "UPDATE system_config SET pack_name = ?1, pack_version = ?2, manifest_json = ?3, script_src = ?4 WHERE id = 1",
        params![
            pack.manifest.name,
            pack.manifest.version,
            latest_manifest_json,
            latest_script_src
        ],
    )?;

    let existing_actors: Vec<(i64, String)> = {
        let mut stmt = tx.prepare("SELECT id, sheet_json FROM actors")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    for (actor_id, sheet_json) in existing_actors {
        sync_actor_to_system_table(&tx, &pack, actor_id, &sheet_json)?;
    }

    tx.commit()?;
    Ok(())
}

#[derive(Clone, Copy)]
enum ColumnKind {
    Int,
    Bool,
    Text,
    Json,
}

fn validate_sql_ident(raw: &str) -> Result<&str, StorageError> {
    let mut chars = raw.chars();
    let valid_start = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    let valid_rest = chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if valid_start && valid_rest {
        Ok(raw)
    } else {
        Err(StorageError::InvalidDatabase(format!(
            "unsafe SQL identifier '{raw}'"
        )))
    }
}

fn sheet_table_name(system_id: &str) -> Result<String, StorageError> {
    let clean = validate_sql_ident(system_id.trim())?;
    Ok(format!("{clean}_sheets"))
}

fn pack_sheet_columns(manifest: &PackManifest) -> Result<Vec<(String, ColumnKind)>, StorageError> {
    let mut cols = Vec::new();
    for section in &manifest.sections {
        if section.gm_only {
            continue;
        }
        for field in &section.fields {
            let kind = match field.kind {
                FieldKind::Int { .. } | FieldKind::Die { .. } => Some(ColumnKind::Int),
                FieldKind::Bool { .. } => Some(ColumnKind::Bool),
                FieldKind::Text { .. } | FieldKind::Choice { .. } => Some(ColumnKind::Text),
                FieldKind::TraitList { .. } => Some(ColumnKind::Json),
                FieldKind::DerivedInt | FieldKind::DerivedText => None,
            };
            if let Some(col_kind) = kind {
                let col_name = validate_sql_ident(&field.id)?.to_string();
                cols.push((col_name, col_kind));
            }
            if let Some(toggle_id) = &field.pool_toggle_id {
                let col_name = validate_sql_ident(toggle_id)?.to_string();
                cols.push((col_name, ColumnKind::Bool));
            }
        }
    }
    Ok(cols)
}

fn create_sheet_table_sql(
    table_name: &str,
    manifest: &PackManifest,
) -> Result<String, StorageError> {
    let clean_table = validate_sql_ident(table_name)?;
    let cols = pack_sheet_columns(manifest)?;
    let mut col_defs = vec![String::from("actor_id INTEGER PRIMARY KEY")];
    for (name, kind) in cols {
        let sql_ty = match kind {
            ColumnKind::Int | ColumnKind::Bool => "INTEGER NOT NULL",
            ColumnKind::Text | ColumnKind::Json => "TEXT NOT NULL",
        };
        col_defs.push(format!("\"{name}\" {sql_ty}"));
    }
    Ok(format!(
        "CREATE TABLE IF NOT EXISTS \"{clean_table}\" ({});",
        col_defs.join(", ")
    ))
}

fn sync_actor_to_system_table(
    conn: &Connection,
    pack: &SystemPack,
    actor_id: i64,
    sheet_json: &str,
) -> Result<(), StorageError> {
    let table = sheet_table_name(&pack.manifest.id)?;
    let cols = pack_sheet_columns(&pack.manifest)?;
    let parsed = pack.parse_sheet(sheet_json);

    let mut col_names = vec![String::from("\"actor_id\"")];
    let mut placeholders = vec![String::from("?1")];
    let mut values = vec![SqlValue::Integer(actor_id)];

    for (idx, (col_name, kind)) in cols.into_iter().enumerate() {
        col_names.push(format!("\"{col_name}\""));
        placeholders.push(format!("?{}", idx + 2));
        let raw = parsed.get(&col_name);
        let sql_val = match kind {
            ColumnKind::Int => SqlValue::Integer(raw.and_then(|v| v.as_i64()).unwrap_or(0)),
            ColumnKind::Bool => {
                let b = raw.and_then(|v| v.as_bool()).unwrap_or(false);
                SqlValue::Integer(i64::from(b))
            }
            ColumnKind::Text => SqlValue::Text(
                raw.and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
            ),
            ColumnKind::Json => SqlValue::Text(
                raw.map(|v| serde_json::to_string(v).unwrap_or_else(|_| String::from("[]")))
                    .unwrap_or_else(|| String::from("[]")),
            ),
        };
        values.push(sql_val);
    }

    let sql = format!(
        "INSERT OR REPLACE INTO \"{table}\" ({}) VALUES ({})",
        col_names.join(", "),
        placeholders.join(", ")
    );
    conn.execute(&sql, params_from_iter(values))?;
    Ok(())
}

fn asset_extension_for_mime(mime: &str) -> &'static str {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        _ => "png",
    }
}

fn generate_secret_key() -> [u8; 32] {
    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    key
}

fn unix_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::prepare_map_image;
    use image::{ImageBuffer, ImageFormat, Rgba};
    use std::fs;
    use std::io::Cursor;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_db_path(label: &str) -> PathBuf {
        let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut dir = std::env::temp_dir();
        dir.push(format!(
            "rpg_atelier_{label}_{}_{n}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&dir);
        dir
    }

    fn sample_png_bytes() -> Vec<u8> {
        let buf: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(32, 32, Rgba([40, 80, 120, 255]));
        let mut bytes = Vec::new();
        buf.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    #[test]
    fn creates_and_loads_valid_campaign() {
        let path = temp_db_path("create");
        let store = CampaignStore::create(&path, "Northern Keep", "dnd5e").unwrap();
        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.metadata.name, "Northern Keep");
        assert_eq!(snap.metadata.system_id, "dnd5e");
        assert_eq!(snap.scenes.len(), 1);
        assert!(snap.maps.is_empty());
        assert!(snap.scenes[0].placements.is_empty());
        assert_eq!(snap.scenes[0].default_unit_label, "ft");
        assert!(snap.tokens.is_empty());
        assert!(snap.log_entries.is_empty());
        drop(store);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rejects_blank_campaign_name_without_creating_file() {
        let path = temp_db_path("blank");
        let err = CampaignStore::create(&path, "   ", "dnd5e").unwrap_err();
        assert!(matches!(err, StorageError::BlankCampaignName));
        assert!(!path.exists());
    }

    #[test]
    fn persists_log_entries_across_reopen() {
        let path = temp_db_path("reopen");
        {
            let store = CampaignStore::create(&path, "Cortex Prime Tales", "cortex").unwrap();
            store
                .append_log("roll", "GM", "2d20kh1+5 => [18, 4] + 5 = 23")
                .unwrap();
        }

        let reopened = CampaignStore::open(&path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        assert_eq!(snap.metadata.name, "Cortex Prime Tales");
        assert_eq!(snap.metadata.system_id, "cortex");
        assert_eq!(snap.log_entries.len(), 1);
        assert_eq!(snap.log_entries[0].kind, "roll");
        assert_eq!(snap.log_entries[0].actor, "GM");
        assert_eq!(
            snap.log_entries[0].content,
            "2d20kh1+5 => [18, 4] + 5 = 23"
        );
        let maps_dir = reopened.maps_dir();
        drop(reopened);
        let _ = fs::remove_dir_all(&maps_dir);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rejects_corrupt_file_without_modifying_contents() {
        let path = temp_db_path("corrupt");
        let original = b"not a valid sqlite database file";
        fs::write(&path, original).unwrap();

        let err = CampaignStore::open(&path);
        assert!(matches!(err, Err(StorageError::InvalidDatabase(_))));
        let after = fs::read(&path).unwrap();
        assert_eq!(after.as_slice(), original);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn migrates_v1_database_preserving_existing_rows() {
        let path = temp_db_path("migrate_v1");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE schema_meta (version INTEGER NOT NULL);
                CREATE TABLE campaigns (id INTEGER PRIMARY KEY CHECK (id = 1), name TEXT NOT NULL, created_at INTEGER NOT NULL);
                CREATE TABLE scenes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, grid_kind TEXT NOT NULL DEFAULT 'square', grid_size REAL NOT NULL DEFAULT 64.0);
                CREATE TABLE tokens (id INTEGER PRIMARY KEY AUTOINCREMENT, scene_id INTEGER NOT NULL, label TEXT NOT NULL, x REAL NOT NULL DEFAULT 0.0, y REAL NOT NULL DEFAULT 0.0, size REAL NOT NULL DEFAULT 1.0);
                CREATE TABLE log_entries (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, actor TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL);
                INSERT INTO schema_meta (version) VALUES (1);
                INSERT INTO campaigns (id, name, created_at) VALUES (1, 'Legacy Campaign', 1000);
                INSERT INTO scenes (name, grid_kind, grid_size) VALUES ('Tavern', 'hex', 48.0);
                INSERT INTO tokens (scene_id, label, x, y, size) VALUES (1, 'Bard', 32.0, 64.0, 1.0);
                INSERT INTO log_entries (kind, actor, content, created_at) VALUES ('roll', 'GM', '1d20 => 19', 1001);
                ",
            )
            .unwrap();
        }

        let store = CampaignStore::open(&path).unwrap();
        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.metadata.name, "Legacy Campaign");
        assert_eq!(snap.scenes[0].name, "Tavern");
        assert!((snap.scenes[0].default_unit_per_cell - 5.0).abs() < 1e-4);
        assert_eq!(snap.tokens[0].label, "Bard");
        assert_eq!(snap.tokens[0].color, "#3b82f6");
        assert_eq!(snap.log_entries.len(), 1);
        drop(store);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn deduplicates_identical_assets_and_persists_scene_and_tokens() {
        let path = temp_db_path("assets_tokens");
        let img = prepare_map_image(&sample_png_bytes()).unwrap();
        {
            let store = CampaignStore::create(&path, "Map Test", "dnd5e").unwrap();
            let h1 = store.store_asset(&img).unwrap();
            let h2 = store.store_asset(&img).unwrap();
            assert_eq!(h1, h2);
            let asset_count: i64 = store
                .conn
                .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
                .unwrap();
            assert_eq!(asset_count, 1);

            let scene = store.load_snapshot().unwrap().scenes.remove(0);
            let mut map = store
                .create_map("Courtyard", MapKind::Zone, &h1, img.width, img.height)
                .unwrap();
            map.grid_kind = GridKind::Hex;
            map.grid_size = 72.0;
            map.grid_offset_x = 12.0;
            map.grid_offset_y = -8.0;
            store.update_map(&map).unwrap();
            store
                .add_map_to_scene(scene.id, map.id, 0.0, 0.0, 1.0)
                .unwrap();

            let mut hero = store
                .create_token(scene.id, "Hero", 10.0, 20.0, 1.0, "#22c55e")
                .unwrap();
            let goblin = store
                .create_token(scene.id, "Goblin", 50.0, 60.0, 1.0, "#ef4444")
                .unwrap();
            store.move_token(hero.id, 128.0, 192.0).unwrap();
            hero.x = 128.0;
            hero.y = 192.0;
            hero.label = String::from("Hero Prime");
            hero.size = 2.0;
            store.update_token(&hero).unwrap();
            store.delete_token(goblin.id).unwrap();
        }

        let reopened = CampaignStore::open(&path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        assert_eq!(snap.maps.len(), 1);
        assert_eq!(snap.maps[0].grid_kind, GridKind::Hex);
        assert!((snap.maps[0].grid_size - 72.0).abs() < 1e-4);
        assert_eq!(snap.maps[0].asset_hash, img.hash);
        assert_eq!(snap.scenes[0].placements.len(), 1);
        assert_eq!(snap.scenes[0].placements[0].map_id, snap.maps[0].id);
        assert!(reopened.load_asset(&img.hash).unwrap().is_some());
        assert_eq!(snap.tokens.len(), 1);
        assert_eq!(snap.tokens[0].label, "Hero Prime");
        assert!((snap.tokens[0].x - 128.0).abs() < 1e-4);
        assert!((snap.tokens[0].size - 2.0).abs() < 1e-4);
        let maps_dir = reopened.maps_dir();
        drop(reopened);
        let _ = fs::remove_dir_all(&maps_dir);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn persists_host_secret_key_across_reopen_without_exposing_in_snapshot() {
        let path = temp_db_path("host_key");
        let key1 = {
            let store = CampaignStore::create(&path, "Keyed Table", "dnd5e").unwrap();
            let k = store.host_secret_key().unwrap();
            assert_ne!(k, [0u8; 32]);
            let snap = store.load_snapshot().unwrap();
            assert_eq!(snap.metadata.name, "Keyed Table");
            k
        };

        let reopened = CampaignStore::open(&path).unwrap();
        let key2 = reopened.host_secret_key().unwrap();
        assert_eq!(key1, key2);
        let maps_dir = reopened.maps_dir();
        drop(reopened);
        let _ = fs::remove_dir_all(&maps_dir);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn migrates_v2_database_to_v3_generating_host_key() {
        let path = temp_db_path("migrate_v2");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE schema_meta (version INTEGER NOT NULL);
                CREATE TABLE campaigns (id INTEGER PRIMARY KEY CHECK (id = 1), name TEXT NOT NULL, created_at INTEGER NOT NULL);
                CREATE TABLE assets (hash TEXT PRIMARY KEY, mime TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, data BLOB NOT NULL);
                CREATE TABLE scenes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, grid_kind TEXT NOT NULL DEFAULT 'square', grid_size REAL NOT NULL DEFAULT 64.0, grid_offset_x REAL NOT NULL DEFAULT 0.0, grid_offset_y REAL NOT NULL DEFAULT 0.0, unit_per_cell REAL NOT NULL DEFAULT 5.0, unit_label TEXT NOT NULL DEFAULT 'ft', map_asset_hash TEXT);
                CREATE TABLE tokens (id INTEGER PRIMARY KEY AUTOINCREMENT, scene_id INTEGER NOT NULL, label TEXT NOT NULL, x REAL NOT NULL DEFAULT 0.0, y REAL NOT NULL DEFAULT 0.0, size REAL NOT NULL DEFAULT 1.0, color TEXT NOT NULL DEFAULT '#3b82f6');
                CREATE TABLE log_entries (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, actor TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL);
                INSERT INTO schema_meta (version) VALUES (2);
                INSERT INTO campaigns (id, name, created_at) VALUES (1, 'V2 Campaign', 2000);
                INSERT INTO scenes (name, grid_kind, grid_size) VALUES ('Keep', 'square', 64.0);
                ",
            )
            .unwrap();
        }

        let store = CampaignStore::open(&path).unwrap();
        let k1 = store.host_secret_key().unwrap();
        assert_ne!(k1, [0u8; 32]);
        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.metadata.name, "V2 Campaign");
        assert_eq!(snap.scenes[0].name, "Keep");
        drop(store);

        let reopened = CampaignStore::open(&path).unwrap();
        assert_eq!(reopened.host_secret_key().unwrap(), k1);
        let maps_dir = reopened.maps_dir();
        drop(reopened);
        let _ = fs::remove_dir_all(&maps_dir);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn migrates_v3_database_to_v4_and_persists_actors_and_token_links() {
        let path = temp_db_path("migrate_v3_actors");
        {
            let conn = Connection::open(&path).unwrap();
            let key = [7u8; 32];
            conn.execute_batch(
                "
                CREATE TABLE schema_meta (version INTEGER NOT NULL);
                CREATE TABLE campaigns (id INTEGER PRIMARY KEY CHECK (id = 1), name TEXT NOT NULL, created_at INTEGER NOT NULL, host_secret_key BLOB);
                CREATE TABLE assets (hash TEXT PRIMARY KEY, mime TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, data BLOB NOT NULL);
                CREATE TABLE scenes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, grid_kind TEXT NOT NULL DEFAULT 'square', grid_size REAL NOT NULL DEFAULT 64.0, grid_offset_x REAL NOT NULL DEFAULT 0.0, grid_offset_y REAL NOT NULL DEFAULT 0.0, unit_per_cell REAL NOT NULL DEFAULT 5.0, unit_label TEXT NOT NULL DEFAULT 'ft', map_asset_hash TEXT);
                CREATE TABLE tokens (id INTEGER PRIMARY KEY AUTOINCREMENT, scene_id INTEGER NOT NULL, label TEXT NOT NULL, x REAL NOT NULL DEFAULT 0.0, y REAL NOT NULL DEFAULT 0.0, size REAL NOT NULL DEFAULT 1.0, color TEXT NOT NULL DEFAULT '#3b82f6');
                CREATE TABLE log_entries (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, actor TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL);
                INSERT INTO schema_meta (version) VALUES (3);
                INSERT INTO scenes (name, grid_kind, grid_size) VALUES ('Gate', 'square', 64.0);
                ",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO campaigns (id, name, created_at, host_secret_key) VALUES (1, 'V3 Table', 3000, ?1)",
                params![key.as_slice()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO tokens (scene_id, label, x, y, size, color) VALUES (1, 'Lyra', 10.0, 20.0, 1.0, '#22c55e')",
                [],
            )
            .unwrap();
        }

        let store = CampaignStore::open(&path).unwrap();
        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.metadata.system_id, DEFAULT_SYSTEM_ID);
        assert_eq!(snap.tokens[0].actor_id, None);
        assert!(snap.actors.is_empty());

        assert!(matches!(
            store.create_actor("   ", None, "{}"),
            Err(StorageError::BlankActorName)
        ));
        let mut actor = store
            .create_actor("Lyra Vance", Some("peer_lyra"), r#"{"dex":16,"level":5}"#)
            .unwrap();

        let mut token = snap.tokens[0].clone();
        token.actor_id = Some(actor.id);
        store.update_token(&token).unwrap();

        actor.name = String::from("Lyra Renamed");
        actor.sheet_json = String::from(r#"{"dex":18,"level":5}"#);
        let updated = store.update_actor(&actor).unwrap();
        assert_eq!(updated.owner_peer_id.as_deref(), Some("peer_lyra"));
        drop(store);

        let reopened = CampaignStore::open(&path).unwrap();
        let snap2 = reopened.load_snapshot().unwrap();
        assert_eq!(snap2.actors.len(), 1);
        assert_eq!(snap2.actors[0].name, "Lyra Renamed");
        assert_eq!(snap2.actors[0].owner_peer_id.as_deref(), Some("peer_lyra"));
        assert_eq!(snap2.actors[0].sheet_json, r#"{"dex":18,"level":5}"#);
        assert_eq!(snap2.tokens[0].actor_id, Some(snap2.actors[0].id));
        assert_eq!(snap2.tokens[0].label, "Lyra Renamed");

        reopened.delete_actor(snap2.actors[0].id).unwrap();
        let snap3 = reopened.load_snapshot().unwrap();
        assert!(snap3.actors.is_empty());
        assert_eq!(snap3.tokens[0].actor_id, None);
        let maps_dir = reopened.maps_dir();
        drop(reopened);
        let _ = fs::remove_dir_all(&maps_dir);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn formats_sqlite_by_chosen_system_and_migrates_v4_to_v5() {
        let missing_sys_path = temp_db_path("missing_sys");
        assert!(matches!(
            CampaignStore::create(&missing_sys_path, "No System", ""),
            Err(StorageError::SystemPack(PackError::UnknownSystem(_)))
        ));
        assert!(!missing_sys_path.exists());
        assert!(matches!(
            CampaignStore::create(&missing_sys_path, "Bad System", "not_a_pack"),
            Err(StorageError::SystemPack(PackError::UnknownSystem(_)))
        ));
        assert!(!missing_sys_path.exists());

        // Creating a Cortex campaign formats scene_defaults, system_config, and cortex_sheets.
        let cortex_path = temp_db_path("cortex_formatted");
        {
            let store = CampaignStore::create(&cortex_path, "Starlight", "cortex").unwrap();
            let snap = store.load_snapshot().unwrap();
            assert_eq!(snap.metadata.system_id, "cortex");
            assert_eq!(snap.scenes[0].default_unit_label, "zone");
            assert!((snap.scenes[0].default_unit_per_cell - 1.0).abs() < 1e-4);

            let cfg_sys: String = store
                .conn
                .query_row("SELECT system_id FROM system_config WHERE id = 1", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(cfg_sys, "cortex");

            let actor = store
                .create_actor(
                    "Kai",
                    None,
                    r#"{"physical":10,"pool_physical":true,"dist_1_name":"Rebel Pilot"}"#,
                )
                .unwrap();
            let (physical, pool_physical, dist1): (i64, i64, String) = store
                .conn
                .query_row(
                    "SELECT physical, pool_physical, dist_1_name FROM cortex_sheets WHERE actor_id = ?1",
                    params![actor.id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(physical, 10);
            assert_eq!(pool_physical, 1);
            assert_eq!(dist1, "Rebel Pilot");

            store.delete_actor(actor.id).unwrap();
            let remaining: i64 = store
                .conn
                .query_row("SELECT COUNT(*) FROM cortex_sheets", [], |r| r.get(0))
                .unwrap();
            assert_eq!(remaining, 0);
        }
        let _ = fs::remove_file(&cortex_path);

        // Creating a custom modular Cortex campaign persists resolved system_config and formats cortex_sheets accordingly.
        let modular_path = temp_db_path("cortex_modular");
        {
            let mut selection = default_pack_selection("cortex").unwrap();
            selection.insert(
                String::from("prime_sets"),
                vec![String::from("values"), String::from("relationships")],
            );
            selection.insert(
                String::from("gm_resource_mod"),
                vec![String::from("doom_pool")],
            );
            let store =
                CampaignStore::create_with_options(&modular_path, "Modular Cortex", "cortex", &selection)
                    .unwrap();

            let cols: Vec<String> = {
                let mut col_stmt = store.conn.prepare("PRAGMA table_info(cortex_sheets)").unwrap();
                col_stmt
                    .query_map([], |r| r.get::<_, String>(1))
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap()
            };
            assert!(cols.contains(&String::from("val_duty")));
            assert!(cols.contains(&String::from("relationships_list")));
            assert!(!cols.contains(&String::from("doom_pool_dice")));
            assert!(!cols.contains(&String::from("physical")));
            assert!(!cols.contains(&String::from("craft")));

            let mut actor = store
                .create_actor(
                    "Soren",
                    None,
                    r#"{"val_duty":12,"relationships_list":[{"name":"Mentor","die":8,"count":1,"note":"","active":true}]}"#,
                )
                .unwrap();
            let (duty, rel_json): (i64, String) = store
                .conn
                .query_row(
                    "SELECT val_duty, relationships_list FROM cortex_sheets WHERE actor_id = ?1",
                    params![actor.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(duty, 12);
            assert!(rel_json.contains("Mentor"));

            actor.name = String::from("Soren V2");
            store.update_actor(&actor).unwrap();
            drop(store);

            let reopened = CampaignStore::open(&modular_path).unwrap();
            let snap = reopened.load_snapshot().unwrap();
            let sys_cfg = snap.system_config.expect("persisted system_config");
            let active_pack = SystemPack::compile(&sys_cfg.manifest_json, &sys_cfg.script_src).unwrap();
            assert!(active_pack.manifest.sections.iter().any(|s| s.id == "values"));
            assert!(active_pack.manifest.sections.iter().all(|s| s.id != "skills"));
            assert_eq!(snap.actors.len(), 1);
            assert_eq!(snap.actors[0].name, "Soren V2");

            reopened.delete_actor(actor.id).unwrap();
            assert_eq!(reopened.load_snapshot().unwrap().actors.len(), 0);
        }
        let _ = fs::remove_file(&modular_path);

        // Opening an existing v4 campaign migrates cleanly to v5 and backfills dnd5e_sheets.
        let v4_path = temp_db_path("migrate_v4_to_v5");
        {
            let conn = Connection::open(&v4_path).unwrap();
            let key = generate_secret_key();
            conn.execute_batch(
                "
                CREATE TABLE schema_meta (version INTEGER NOT NULL);
                CREATE TABLE campaigns (id INTEGER PRIMARY KEY CHECK (id = 1), name TEXT NOT NULL, created_at INTEGER NOT NULL, host_secret_key BLOB, system_id TEXT NOT NULL DEFAULT 'dnd5e');
                CREATE TABLE assets (hash TEXT PRIMARY KEY, mime TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, data BLOB NOT NULL);
                CREATE TABLE scenes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, grid_kind TEXT NOT NULL DEFAULT 'square', grid_size REAL NOT NULL DEFAULT 64.0, grid_offset_x REAL NOT NULL DEFAULT 0.0, grid_offset_y REAL NOT NULL DEFAULT 0.0, unit_per_cell REAL NOT NULL DEFAULT 5.0, unit_label TEXT NOT NULL DEFAULT 'ft', map_asset_hash TEXT);
                CREATE TABLE tokens (id INTEGER PRIMARY KEY AUTOINCREMENT, scene_id INTEGER NOT NULL, label TEXT NOT NULL, x REAL NOT NULL DEFAULT 0.0, y REAL NOT NULL DEFAULT 0.0, size REAL NOT NULL DEFAULT 1.0, color TEXT NOT NULL DEFAULT '#3b82f6', actor_id INTEGER);
                CREATE TABLE actors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, owner_peer_id TEXT, sheet_json TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                CREATE TABLE log_entries (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, actor TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL);
                INSERT INTO schema_meta (version) VALUES (4);
                INSERT INTO scenes (name) VALUES ('Dungeon');
                INSERT INTO actors (id, name, owner_peer_id, sheet_json, created_at, updated_at) VALUES (7, 'Bryn', 'peer_1', '{\"level\":4,\"dex\":16}', 100, 100);
                ",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO campaigns (id, name, created_at, host_secret_key, system_id) VALUES (1, 'V4 Keep', 4000, ?1, 'dnd5e')",
                params![key.as_slice()],
            )
            .unwrap();
        }
        let store = CampaignStore::open(&v4_path).unwrap();
        let ver: i64 = store
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);
        let (level, dex): (i64, i64) = store
            .conn
            .query_row(
                "SELECT level, dex FROM dnd5e_sheets WHERE actor_id = 7",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((level, dex), (4, 16));
        drop(store);
        let _ = fs::remove_file(&v4_path);

        // Creating a Cortex campaign from the heroic values & challenges preset formats cortex_sheets accurately.
        let heroic_path = temp_db_path("cortex_heroic_preset");
        {
            let setup = crate::system_pack::builtin_pack_setup("cortex")
                .unwrap()
                .expect("cortex setup");
            let preset = setup
                .presets
                .iter()
                .find(|p| p.id == "values_stress_challenges")
                .expect("values_stress_challenges preset");
            let store = CampaignStore::create_with_options(
                &heroic_path,
                "Heroic Cortex",
                "cortex",
                &preset.selection,
            )
            .unwrap();
            let cols: Vec<String> = {
                let mut stmt = store.conn.prepare("PRAGMA table_info(cortex_sheets)").unwrap();
                stmt.query_map([], |r| r.get::<_, String>(1))
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap()
            };
            for expected in [
                "agility",
                "val_devotion_stmt",
                "val_devotion_pool",
                "stress_corrupted",
                "trauma_corrupted",
                "goals_list",
                "relationship_assets_list",
                "catalyst_die",
                "sfx_list",
            ] {
                assert!(cols.contains(&String::from(expected)), "missing column {expected}");
            }
            assert!(!cols.contains(&String::from("challenge_pool_dice")));
            assert!(!cols.contains(&String::from("gm_bank_pp")));
        }
        let _ = fs::remove_file(&heroic_path);

        // Creating a Pathfinder campaign formats pathfinder_sheets and syncs character updates cleanly.
        let pf_path = temp_db_path("pathfinder_campaign");
        {
            let store = CampaignStore::create(&pf_path, "Frontier Expedition", "pathfinder").unwrap();
            let snap = store.load_snapshot().unwrap();
            assert_eq!(snap.metadata.system_id, "pathfinder");
            assert!(snap.system_config.is_some());

            let cols: Vec<String> = {
                let mut stmt = store
                    .conn
                    .prepare("PRAGMA table_info(pathfinder_sheets)")
                    .unwrap();
                stmt.query_map([], |r| r.get::<_, String>(1))
                    .unwrap()
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap()
            };
            for expected in [
                "level",
                "hero_points",
                "dying",
                "str",
                "prof_armor",
                "prof_melee",
                "prof_athletics",
                "prof_spell",
                "frightened",
                "off_guard",
            ] {
                assert!(
                    cols.contains(&String::from(expected)),
                    "missing column {expected}"
                );
            }
            assert!(!cols.contains(&String::from("gm_dc_level")));

            let mut actor = store
                .create_actor(
                    "Vanguard",
                    None,
                    r#"{"level":4,"str":3,"prof_athletics":"expert","frightened":1}"#,
                )
                .unwrap();
            actor.sheet_json =
                String::from(r#"{"level":5,"str":4,"prof_athletics":"master","frightened":0}"#);
            store.update_actor(&actor).unwrap();

            let (lv, str_mod, ath_rank, fright): (i64, i64, String, i64) = store
                .conn
                .query_row(
                    "SELECT level, str, prof_athletics, frightened FROM pathfinder_sheets WHERE actor_id = ?1",
                    params![actor.id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!((lv, str_mod, ath_rank.as_str(), fright), (5, 4, "master", 0));
        }
        let _ = fs::remove_file(&pf_path);
    }

    #[test]
    fn migrates_v5_to_v6_and_increments_actor_revision_on_update() {
        let v5_path = temp_db_path("v5_to_v6");
        {
            let conn = Connection::open(&v5_path).unwrap();
            let (pack, manifest_json, script_src) =
                assemble_pack("dnd5e", &default_pack_selection("dnd5e").unwrap()).unwrap();
            let sheet_ddl = create_sheet_table_sql("dnd5e_sheets", &pack.manifest).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE schema_meta (version INTEGER NOT NULL);
                CREATE TABLE campaigns (id INTEGER PRIMARY KEY CHECK (id = 1), name TEXT NOT NULL, created_at INTEGER NOT NULL, host_secret_key BLOB, system_id TEXT NOT NULL DEFAULT 'dnd5e');
                CREATE TABLE system_config (id INTEGER PRIMARY KEY CHECK (id = 1), system_id TEXT NOT NULL, pack_name TEXT NOT NULL, pack_version TEXT NOT NULL, manifest_json TEXT NOT NULL, script_src TEXT NOT NULL);
                CREATE TABLE assets (hash TEXT PRIMARY KEY, mime TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, data BLOB NOT NULL);
                CREATE TABLE scenes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, grid_kind TEXT NOT NULL DEFAULT 'square', grid_size REAL NOT NULL DEFAULT 64.0, grid_offset_x REAL NOT NULL DEFAULT 0.0, grid_offset_y REAL NOT NULL DEFAULT 0.0, unit_per_cell REAL NOT NULL DEFAULT 5.0, unit_label TEXT NOT NULL DEFAULT 'ft', map_asset_hash TEXT);
                CREATE TABLE tokens (id INTEGER PRIMARY KEY AUTOINCREMENT, scene_id INTEGER NOT NULL, label TEXT NOT NULL, x REAL NOT NULL DEFAULT 0.0, y REAL NOT NULL DEFAULT 0.0, size REAL NOT NULL DEFAULT 1.0, color TEXT NOT NULL DEFAULT '#3b82f6', actor_id INTEGER);
                CREATE TABLE actors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, owner_peer_id TEXT, sheet_json TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                CREATE TABLE log_entries (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, actor TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL);
                INSERT INTO schema_meta VALUES (5);
                INSERT INTO campaigns VALUES (1, 'Migrated V5', 100, X'0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20', 'dnd5e');
                INSERT INTO scenes (name) VALUES ('Scene 1');
                INSERT INTO actors VALUES (12, 'Lyra', 'peer_lyra', '{\"level\":2,\"dex\":16}', 100, 100);
                ",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO system_config VALUES (1, 'dnd5e', ?1, ?2, ?3, ?4)",
                params![pack.manifest.name, pack.manifest.version, manifest_json, script_src],
            )
            .unwrap();
            conn.execute_batch(&sheet_ddl).unwrap();
        }

        let store = CampaignStore::open(&v5_path).unwrap();
        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.actors.len(), 1);
        assert_eq!(snap.actors[0].rev, 1);

        let mut updated = snap.actors[0].clone();
        updated.sheet_json = String::from(r#"{"level":3,"dex":18}"#);
        let saved_v2 = store.update_actor(&updated).unwrap();
        assert_eq!(saved_v2.rev, 2);

        let mut updated2 = saved_v2.clone();
        updated2.name = String::from("Lyra Vance");
        let saved_v3 = store.update_actor(&updated2).unwrap();
        assert_eq!(saved_v3.rev, 3);

        drop(store);
        let reopened = CampaignStore::open(&v5_path).unwrap();
        let reloaded = reopened.load_snapshot().unwrap();
        assert_eq!(reloaded.actors[0].rev, 3);
        assert_eq!(reloaded.actors[0].name, "Lyra Vance");

        drop(reopened);
        let _ = fs::remove_file(&v5_path);
    }

    #[test]
    fn creates_switches_renames_and_deletes_world_and_zone_maps_and_migrates_v6_to_v7() {
        let v6_path = temp_db_path("v6_to_v7_maps");
        {
            let conn = Connection::open(&v6_path).unwrap();
            let (pack, manifest_json, script_src) =
                assemble_pack("dnd5e", &default_pack_selection("dnd5e").unwrap()).unwrap();
            let sheet_ddl = create_sheet_table_sql("dnd5e_sheets", &pack.manifest).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE schema_meta (version INTEGER NOT NULL);
                CREATE TABLE campaigns (id INTEGER PRIMARY KEY CHECK (id = 1), name TEXT NOT NULL, created_at INTEGER NOT NULL, host_secret_key BLOB, system_id TEXT NOT NULL DEFAULT 'dnd5e');
                CREATE TABLE system_config (id INTEGER PRIMARY KEY CHECK (id = 1), system_id TEXT NOT NULL, pack_name TEXT NOT NULL, pack_version TEXT NOT NULL, manifest_json TEXT NOT NULL, script_src TEXT NOT NULL);
                CREATE TABLE assets (hash TEXT PRIMARY KEY, mime TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, data BLOB NOT NULL);
                CREATE TABLE scenes (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, grid_kind TEXT NOT NULL DEFAULT 'square', grid_size REAL NOT NULL DEFAULT 64.0, grid_offset_x REAL NOT NULL DEFAULT 0.0, grid_offset_y REAL NOT NULL DEFAULT 0.0, unit_per_cell REAL NOT NULL DEFAULT 5.0, unit_label TEXT NOT NULL DEFAULT 'ft', map_asset_hash TEXT);
                CREATE TABLE tokens (id INTEGER PRIMARY KEY AUTOINCREMENT, scene_id INTEGER NOT NULL, label TEXT NOT NULL, x REAL NOT NULL DEFAULT 0.0, y REAL NOT NULL DEFAULT 0.0, size REAL NOT NULL DEFAULT 1.0, color TEXT NOT NULL DEFAULT '#3b82f6', actor_id INTEGER);
                CREATE TABLE actors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, owner_peer_id TEXT, sheet_json TEXT NOT NULL, rev INTEGER NOT NULL DEFAULT 1, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                CREATE TABLE log_entries (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, actor TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL);
                INSERT INTO schema_meta VALUES (6);
                INSERT INTO campaigns VALUES (1, 'Legacy Maps', 100, X'0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20', 'dnd5e');
                INSERT INTO scenes (name, grid_kind) VALUES ('Legacy Tavern', 'square');
                INSERT INTO scenes (name, grid_kind) VALUES ('Legacy Realm', 'none');
                ",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO system_config VALUES (1, 'dnd5e', ?1, ?2, ?3, ?4)",
                params![pack.manifest.name, pack.manifest.version, manifest_json, script_src],
            )
            .unwrap();
            conn.execute_batch(&sheet_ddl).unwrap();
        }

        let store = CampaignStore::open(&v6_path).unwrap();
        let ver: i64 = store
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);

        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.scenes.len(), 2);
        assert_eq!(snap.scenes[0].name, "Legacy Tavern");
        assert_eq!(snap.scenes[1].name, "Legacy Realm");
        assert_eq!(snap.active_scene_id, Some(snap.scenes[0].id));
        assert_eq!(snap.active_scene().unwrap().name, "Legacy Tavern");

        // Blank scene and map names rejected.
        assert!(matches!(
            store.create_scene("   "),
            Err(StorageError::BlankSceneName)
        ));
        assert!(matches!(
            store.create_map("   ", MapKind::World, "abc", 100, 100),
            Err(StorageError::BlankMapName)
        ));

        // Create a World map and a Zone map, verify local file clone exists, and place into scenes.
        let img = prepare_map_image(&sample_png_bytes()).unwrap();
        let hash = store.store_asset(&img).unwrap();
        let cloned_path = store.cloned_map_path(&hash, &img.mime);
        assert!(cloned_path.exists());
        assert_eq!(fs::read(&cloned_path).unwrap(), img.data);
        let world_map = store
            .create_map("Northern Realm", MapKind::World, &hash, img.width, img.height)
            .unwrap();
        assert_eq!(world_map.map_kind, MapKind::World);
        assert_eq!(world_map.grid_kind, GridKind::None);
        let world_scene = store.create_scene("Northern Realm").unwrap();
        store
            .add_map_to_scene(world_scene.id, world_map.id, 0.0, 0.0, 1.0)
            .unwrap();

        let mut arena_map = store
            .create_map("Ambush", MapKind::Zone, &hash, img.width, img.height)
            .unwrap();
        assert_eq!(arena_map.map_kind, MapKind::Zone);
        assert_eq!(arena_map.grid_kind, GridKind::Square);
        let arena_scene = store.create_scene("Ambush").unwrap();
        store
            .add_map_to_scene(arena_scene.id, arena_map.id, 0.0, 0.0, 1.0)
            .unwrap();

        let arena_token = store
            .create_token(arena_scene.id, "Scout", 64.0, 64.0, 1.0, "#ef4444")
            .unwrap();
        let world_token = store
            .create_token(world_scene.id, "Party Ship", 200.0, 140.0, 1.0, "#22c55e")
            .unwrap();

        // Rename arena scene, calibrate map grid, and switch active scene to world_scene.
        arena_map.grid_kind = GridKind::Hex;
        store.update_map(&arena_map).unwrap();
        store.rename_scene(arena_scene.id, "River Crossing").unwrap();
        store.set_active_scene(world_scene.id).unwrap();

        // Delete the two legacy scenes plus arena scene to check token cleanup.
        store.delete_scene(snap.scenes[0].id).unwrap();
        store.delete_scene(snap.scenes[1].id).unwrap();
        let remaining_active = store.delete_scene(arena_scene.id).unwrap();
        assert_eq!(remaining_active, world_scene.id);

        // Cannot delete the last remaining scene in a campaign.
        assert!(matches!(
            store.delete_scene(world_scene.id),
            Err(StorageError::CannotDeleteLastScene)
        ));

        drop(store);
        let reopened = CampaignStore::open(&v6_path).unwrap();
        let snap2 = reopened.load_snapshot().unwrap();
        assert_eq!(snap2.scenes.len(), 1);
        assert_eq!(snap2.scenes[0].id, world_scene.id);
        assert_eq!(snap2.scenes[0].name, "Northern Realm");
        assert_eq!(snap2.scenes[0].placements.len(), 1);
        assert_eq!(snap2.map_by_id(world_map.id).unwrap().map_kind, MapKind::World);
        assert_eq!(snap2.map_by_id(arena_map.id).unwrap().grid_kind, GridKind::Hex);
        assert_eq!(snap2.active_scene_id, Some(world_scene.id));
        assert_eq!(snap2.tokens.len(), 1);
        assert_eq!(snap2.tokens[0].id, world_token.id);
        assert_ne!(snap2.tokens[0].id, arena_token.id);

        let maps_dir = reopened.maps_dir();
        drop(reopened);
        let _ = fs::remove_dir_all(&maps_dir);
        let _ = fs::remove_file(&v6_path);
    }

    #[test]
    fn migrates_v7_to_v8_and_persists_scene_camera_and_world_token_scale() {
        let v7_path = temp_db_path("migrate_v7_v8");
        let conn = Connection::open(&v7_path).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE schema_meta (version INTEGER NOT NULL);
            INSERT INTO schema_meta (version) VALUES (7);
            CREATE TABLE campaigns (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                host_secret_key BLOB,
                system_id TEXT NOT NULL DEFAULT 'dnd5e',
                active_scene_id INTEGER
            );
            INSERT INTO campaigns (id, name, created_at, host_secret_key, system_id, active_scene_id)
            VALUES (1, 'Legacy v7', 1700000000, zeroblob(32), 'dnd5e', 1);
            CREATE TABLE system_config (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                system_id TEXT NOT NULL,
                pack_name TEXT NOT NULL,
                pack_version TEXT NOT NULL,
                manifest_json TEXT NOT NULL,
                script_src TEXT NOT NULL
            );
            CREATE TABLE assets (
                hash TEXT PRIMARY KEY,
                mime TEXT NOT NULL,
                width INTEGER NOT NULL,
                height INTEGER NOT NULL,
                data BLOB NOT NULL
            );
            CREATE TABLE scenes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 5.0,
                unit_label TEXT NOT NULL DEFAULT 'ft',
                map_asset_hash TEXT
            );
            INSERT INTO scenes (id, name, map_kind, grid_kind) VALUES (1, 'Continent', 'world', 'none');
            CREATE TABLE tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL,
                label TEXT NOT NULL,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                size REAL NOT NULL DEFAULT 1.0,
                color TEXT NOT NULL DEFAULT '#3b82f6',
                actor_id INTEGER
            );
            CREATE TABLE actors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                owner_peer_id TEXT,
                sheet_json TEXT NOT NULL,
                rev INTEGER NOT NULL DEFAULT 1,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE log_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                actor TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            ",
        )
        .unwrap();
        drop(conn);

        let store = CampaignStore::open(&v7_path).unwrap();
        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.scenes.len(), 1);
        assert_eq!(snap.scenes[0].camera_center_x, None);
        assert_eq!(snap.scenes[0].camera_center_y, None);
        assert_eq!(snap.scenes[0].camera_zoom, None);

        store.update_scene_camera(1, 312.5, -184.0, 2.25).unwrap();
        let mut pin = store
            .create_token(1, "Port Town", 150.0, 220.0, 0.05, "#22c55e")
            .unwrap();
        assert!((pin.size - 0.05).abs() < 1e-6);
        pin.size = 0.01; // below floor should clamp cleanly to MIN_TOKEN_SIZE (0.05)
        store.update_token(&pin).unwrap();

        drop(store);
        let reopened = CampaignStore::open(&v7_path).unwrap();
        let snap2 = reopened.load_snapshot().unwrap();
        assert_eq!(snap2.scenes[0].camera_center_x, Some(312.5));
        assert_eq!(snap2.scenes[0].camera_center_y, Some(-184.0));
        assert_eq!(snap2.scenes[0].camera_zoom, Some(2.25));
        assert!((snap2.tokens[0].size - MIN_TOKEN_SIZE).abs() < 1e-6);

        drop(reopened);
        let _ = fs::remove_file(&v7_path);
    }

    #[test]
    fn dnd5e_edition_presets_persist_config_and_edition_columns() {
        let setup = crate::system_pack::builtin_pack_setup("dnd5e")
            .unwrap()
            .expect("dnd5e setup");
        assert!(setup.presets.is_empty());

        for (expected_edition, expected_col, absent_col) in [
            ("2014", "race", "species"),
            ("2024", "species", "race"),
        ] {
            let db_path = temp_db_path(&format!("dnd5e_{expected_edition}"));
            let selection = std::collections::HashMap::from([(
                String::from("edition"),
                vec![String::from(expected_edition)],
            )]);
            {
                let store = CampaignStore::create_with_options(
                    &db_path,
                    "Sword Coast",
                    "dnd5e",
                    &selection,
                )
                .unwrap();
                let cols: Vec<String> = {
                    let mut stmt = store.conn.prepare("PRAGMA table_info(dnd5e_sheets)").unwrap();
                    stmt.query_map([], |r| r.get::<_, String>(1))
                        .unwrap()
                        .collect::<Result<Vec<_>, _>>()
                        .unwrap()
                };
                assert!(cols.contains(&String::from(expected_col)));
                assert!(!cols.contains(&String::from(absent_col)));
            }

            let reopened = CampaignStore::open(&db_path).unwrap();
            let snap = reopened.load_snapshot().unwrap();
            let cfg = snap.system_config.expect("system_config");
            assert_eq!(cfg.pack_name, "D&D 5e");
            let pack = SystemPack::compile(&cfg.manifest_json, &cfg.script_src).unwrap();
            assert_eq!(
                pack.manifest.config.get("edition"),
                Some(&serde_json::Value::String(String::from(expected_edition)))
            );
            drop(reopened);
            let _ = fs::remove_file(&db_path);
        }
    }

    #[test]
    fn reopening_older_dnd5e_campaign_refreshes_compact_manifest_preserving_edition_and_actors() {
        let db_path = temp_db_path("refresh_dnd5e_compact");
        {
            let store = CampaignStore::create(&db_path, "Legacy 5e", "dnd5e").unwrap();
            let _ = store
                .create_actor("Bryn", None, r#"{"level":5,"hp":22}"#)
                .unwrap();

            // Simulate a campaign saved before compact row/pips grouping and expanded fields existed.
            let legacy_manifest_json = serde_json::json!({
                "id": "dnd5e",
                "name": "D&D 5e",
                "version": "0.3.0",
                "sections": [
                    {
                        "id": "vitals",
                        "label": "Vitals",
                        "fields": [
                            { "id": "level", "label": "Level", "kind": "int", "min": 1, "max": 20, "default": 1 }
                        ]
                    }
                ],
                "roll_actions": [
                    { "id": "initiative", "label": "Initiative (DEX)", "group": "Combat" }
                ],
                "config": { "edition": "2014" }
            })
            .to_string();
            let legacy_manifest: PackManifest = serde_json::from_str(&legacy_manifest_json).unwrap();
            let legacy_ddl = create_sheet_table_sql("dnd5e_sheets", &legacy_manifest).unwrap();
            store.conn.execute_batch("DROP TABLE dnd5e_sheets;").unwrap();
            store.conn.execute_batch(&legacy_ddl).unwrap();
            store
                .conn
                .execute(
                    "UPDATE system_config SET manifest_json = ?1, script_src = 'fn compute_derived(s) { #{} } fn build_roll(s, a, m) { \"1d20\" }' WHERE id = 1",
                    params![legacy_manifest_json],
                )
                .unwrap();
        }

        let reopened = CampaignStore::open(&db_path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        let cfg = snap.system_config.expect("system_config");
        assert!(cfg.manifest_json.contains("\"row\""));
        assert!(cfg.manifest_json.contains("\"pips\""));

        let pack = SystemPack::compile(&cfg.manifest_json, &cfg.script_src).unwrap();
        assert_eq!(
            pack.manifest.config.get("edition"),
            Some(&serde_json::Value::String(String::from("2014")))
        );

        let vitals = pack
            .manifest
            .sections
            .iter()
            .find(|s| s.id == "vitals")
            .expect("vitals");
        assert!(vitals
            .fields
            .iter()
            .any(|f| f.id == "death_save_successes" && f.pips));

        assert_eq!(snap.actors.len(), 1);
        assert_eq!(snap.actors[0].name, "Bryn");
        let sheet_cols: Vec<String> = {
            let mut stmt = reopened
                .conn
                .prepare("PRAGMA table_info(dnd5e_sheets)")
                .unwrap();
            stmt.query_map([], |r| r.get::<_, String>(1))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert!(sheet_cols.contains(&String::from("death_save_successes")));
        assert!(sheet_cols.contains(&String::from("shield_equipped")));
        assert!(sheet_cols.contains(&String::from("spell_slot_1_max")));
        assert!(sheet_cols.contains(&String::from("spell_slot_9_used")));
        assert!(sheet_cols.contains(&String::from("pact_slot_max")));

        drop(reopened);
        let _ = fs::remove_file(&db_path);
    }

    #[test]
    fn migrates_v8_to_v9_and_persists_compendium_snapshots_after_unmounting_pack() {
        let v8_path = temp_db_path("migrate_v8_v9");
        let conn = Connection::open(&v8_path).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE schema_meta (version INTEGER NOT NULL);
            INSERT INTO schema_meta (version) VALUES (8);
            CREATE TABLE campaigns (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                host_secret_key BLOB,
                system_id TEXT NOT NULL DEFAULT 'dnd5e',
                active_scene_id INTEGER
            );
            INSERT INTO campaigns (id, name, created_at, host_secret_key, system_id, active_scene_id)
            VALUES (1, 'Legacy v8', 1700000000, zeroblob(32), 'dnd5e', 1);
            CREATE TABLE system_config (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                system_id TEXT NOT NULL,
                pack_name TEXT NOT NULL,
                pack_version TEXT NOT NULL,
                manifest_json TEXT NOT NULL,
                script_src TEXT NOT NULL
            );
            CREATE TABLE assets (
                hash TEXT PRIMARY KEY,
                mime TEXT NOT NULL,
                width INTEGER NOT NULL,
                height INTEGER NOT NULL,
                data BLOB NOT NULL
            );
            CREATE TABLE scenes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 5.0,
                unit_label TEXT NOT NULL DEFAULT 'ft',
                map_asset_hash TEXT,
                camera_center_x REAL,
                camera_center_y REAL,
                camera_zoom REAL
            );
            INSERT INTO scenes (id, name) VALUES (1, 'Keep');
            CREATE TABLE tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL,
                label TEXT NOT NULL,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                size REAL NOT NULL DEFAULT 1.0,
                color TEXT NOT NULL DEFAULT '#3b82f6',
                actor_id INTEGER
            );
            CREATE TABLE actors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                owner_peer_id TEXT,
                sheet_json TEXT NOT NULL,
                rev INTEGER NOT NULL DEFAULT 1,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE log_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                actor TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            ",
        )
        .unwrap();
        drop(conn);

        let pack_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_campaign_pack_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&pack_dir);
        fs::create_dir_all(&pack_dir).unwrap();
        fs::write(
            pack_dir.join("pack.json"),
            r#"{"schema_version":2,"id":"syn-temp","name":"Temp Pack","system_id":"dnd5e","edition":"2014","categories":{"items":"items.json"}}"#,
        )
        .unwrap();
        fs::write(
            pack_dir.join("items.json"),
            r#"[{"id":"item_rope","name":"Example Utility Rope","tags":["gear"],"summary":"Synthetic item snapshot.","data":{"weight":10}}]"#,
        )
        .unwrap();

        let packs = crate::compendium::load_packs_from_path(&pack_dir).unwrap();
        let entry = packs[0].entries[0].clone();

        let store = CampaignStore::open(&v8_path).unwrap();
        let ver: i64 = store
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);

        let saved = store.snapshot_compendium_entry("syn-temp", &entry).unwrap();
        assert_eq!(saved.id, "syn-temp:item_rope");
        drop(store);

        // Simulate unmounting/removing the external pack completely.
        fs::remove_dir_all(&pack_dir).unwrap();

        let reopened = CampaignStore::open(&v8_path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        assert_eq!(snap.compendium_snapshots.len(), 1);
        assert_eq!(snap.compendium_snapshots[0].name, "Example Utility Rope");
        let parsed = snap.compendium_snapshots[0].parse_entry().unwrap();
        assert_eq!(parsed.summary, "Synthetic item snapshot.");

        assert!(reopened.delete_compendium_snapshot(&saved.id).unwrap());
        assert!(reopened.list_compendium_snapshots().unwrap().is_empty());

        drop(reopened);
        let _ = fs::remove_file(&v8_path);
    }

    #[test]
    fn persists_actor_vault_linked_without_bumping_rev() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_v10_vault_linked_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let store = CampaignStore::create(&path, "Vault Link Meta", "dnd5e").unwrap();
        let actor = store.create_actor("Aria", Some("peer_a"), "{}").unwrap();
        assert!(!actor.vault_linked);
        assert_eq!(actor.rev, 1);

        let linked = store.set_actor_vault_linked(actor.id, true).unwrap().unwrap();
        assert!(linked.vault_linked);
        assert_eq!(linked.rev, 1);
        drop(store);

        let reopened = CampaignStore::open(&path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        assert!(snap.actors[0].vault_linked);
        assert_eq!(snap.actors[0].rev, 1);

        let unlinked = reopened.set_actor_vault_linked(actor.id, false).unwrap().unwrap();
        assert!(!unlinked.vault_linked);
        assert_eq!(unlinked.rev, 1);

        drop(reopened);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn loads_asset_dimensions_without_reading_blob() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_asset_dims_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let store = CampaignStore::create(&path, "Asset Dims", "dnd5e").unwrap();
        let img = image::RgbaImage::from_pixel(32, 18, image::Rgba([20, 40, 80, 255]));
        let mut png_bytes = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();
        let prepared = crate::assets::prepare_map_image(&png_bytes).unwrap();
        let hash = store.store_asset(&prepared).unwrap();

        assert_eq!(store.load_asset_dimensions(&hash).unwrap(), Some([32, 18]));
        assert_eq!(store.load_asset_dimensions("missing_hash").unwrap(), None);

        drop(store);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn migrates_v10_to_v11_and_persists_actor_owner_name_without_bumping_rev() {
        let v10_path = temp_db_path("migrate_v10_v11");
        let conn = Connection::open(&v10_path).unwrap();
        let sel_2014 = default_pack_selection(DEFAULT_SYSTEM_ID).unwrap();
        let (pack, manifest_json, script_src) =
            assemble_pack(DEFAULT_SYSTEM_ID, &sel_2014).unwrap();
        conn.execute_batch(&format!(
            "
            CREATE TABLE schema_meta (version INTEGER NOT NULL);
            INSERT INTO schema_meta (version) VALUES (10);
            CREATE TABLE campaigns (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                host_secret_key BLOB,
                system_id TEXT NOT NULL DEFAULT 'dnd5e',
                active_scene_id INTEGER
            );
            INSERT INTO campaigns (id, name, created_at, host_secret_key, system_id, active_scene_id)
            VALUES (1, 'Legacy v10', 1700000000, zeroblob(32), 'dnd5e', 1);
            CREATE TABLE system_config (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                system_id TEXT NOT NULL,
                pack_name TEXT NOT NULL,
                pack_version TEXT NOT NULL,
                manifest_json TEXT NOT NULL,
                script_src TEXT NOT NULL
            );
            CREATE TABLE assets (
                hash TEXT PRIMARY KEY,
                mime TEXT NOT NULL,
                width INTEGER NOT NULL,
                height INTEGER NOT NULL,
                data BLOB NOT NULL
            );
            CREATE TABLE scenes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 5.0,
                unit_label TEXT NOT NULL DEFAULT 'ft',
                map_asset_hash TEXT,
                camera_center_x REAL,
                camera_center_y REAL,
                camera_zoom REAL
            );
            INSERT INTO scenes (id, name) VALUES (1, 'Start');
            CREATE TABLE tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL DEFAULT 1,
                label TEXT NOT NULL,
                x REAL NOT NULL,
                y REAL NOT NULL,
                size REAL NOT NULL DEFAULT 1.0,
                color TEXT NOT NULL DEFAULT '#3b82f6',
                actor_id INTEGER
            );
            CREATE TABLE actors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                owner_peer_id TEXT,
                sheet_json TEXT NOT NULL,
                rev INTEGER NOT NULL DEFAULT 1,
                vault_linked INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE log_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                actor TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE compendium_snapshots (
                id TEXT PRIMARY KEY,
                source_pack_id TEXT NOT NULL,
                category TEXT NOT NULL,
                name TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                added_at INTEGER NOT NULL
            );
            {}
            INSERT INTO actors (id, name, owner_peer_id, sheet_json, rev, vault_linked, created_at, updated_at)
            VALUES (1, 'Legacy PC', 'peer_legacy', '{{}}', 3, 1, 100, 100);
            ",
            create_sheet_table_sql("dnd5e_sheets", &pack.manifest).unwrap()
        ))
        .unwrap();
        conn.execute(
            "INSERT INTO system_config (id, system_id, pack_name, pack_version, manifest_json, script_src) VALUES (1, 'dnd5e', ?1, ?2, ?3, ?4)",
            params![pack.manifest.name, pack.manifest.version, manifest_json, script_src],
        )
        .unwrap();
        drop(conn);

        let store = CampaignStore::open(&v10_path).unwrap();
        let ver: i64 = store
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);

        let alice = store
            .create_actor_with_owner("Kael", Some("peer_alice"), Some("  Alice "), "{}")
            .unwrap();
        assert_eq!(alice.owner_name.as_deref(), Some("Alice"));

        assert_eq!(
            store.sync_owner_name_for_peer("peer_legacy", "Bob").unwrap(),
            1
        );
        assert_eq!(
            store.sync_owner_name_for_peer("peer_legacy", "Bob").unwrap(),
            0
        );

        drop(store);
        let reopened = CampaignStore::open(&v10_path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        let legacy = snap.actors.iter().find(|a| a.id == 1).unwrap();
        assert_eq!(legacy.owner_name.as_deref(), Some("Bob"));
        assert_eq!(legacy.rev, 3);
        let kael = snap.actors.iter().find(|a| a.id == alice.id).unwrap();
        assert_eq!(kael.owner_name.as_deref(), Some("Alice"));

        let mut cleared = kael.clone();
        cleared.owner_peer_id = Some(EVERYONE_OWNER_ID.to_string());
        let saved_everyone = reopened.update_actor(&cleared).unwrap();
        assert_eq!(saved_everyone.owner_name, None);

        drop(reopened);
        let _ = fs::remove_file(&v10_path);
    }

    #[test]
    fn token_health_bar_respects_viewer_privacy_and_hp_deltas_and_size_mapping() {
        let monster = ActorRecord {
            id: 1,
            name: String::from("Synthetic Beast"),
            owner_peer_id: None,
            owner_name: None,
            sheet_json: String::from(
                r#"{"actor_kind":"monster","hp":30,"max_hp":30,"temp_hp":5}"#,
            ),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let ally_pc = ActorRecord {
            id: 2,
            name: String::from("Hero Ally"),
            owner_peer_id: Some(String::from("peer_ally")),
            owner_name: Some(String::from("Ally")),
            sheet_json: String::from(r#"{"actor_kind":"pc","hp":12,"max_hp":24,"temp_hp":0}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let shared_npc = ActorRecord {
            id: 3,
            name: String::from("Hireling"),
            owner_peer_id: Some(String::from(EVERYONE_OWNER_ID)),
            owner_name: None,
            sheet_json: String::from(r#"{"actor_kind":"npc","hp":8,"max_hp":16,"temp_hp":0}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let actors = vec![monster.clone(), ally_pc, shared_npc];

        let mk_token = |id, actor_id| TokenRecord {
            id,
            scene_id: 1,
            label: format!("T{id}"),
            x: 0.0,
            y: 0.0,
            size: 1.0,
            color: String::from("#ef4444"),
            actor_id,
            image_asset_hash: None,
            visible_to_players: true,
            health_bar: None,
        };
        let mon_tok = mk_token(10, Some(1));
        let pc_tok = mk_token(11, Some(2));
        let shared_tok = mk_token(12, Some(3));
        let unlinked_tok = mk_token(13, None);

        // GM (viewer_peer_id == None) sees exact numbers on all linked tokens.
        let gm_mon = compute_token_health_bar(&mon_tok, &actors, None).unwrap();
        assert_eq!(gm_mon.current, Some(30));
        assert_eq!(gm_mon.max, Some(30));
        assert_eq!(gm_mon.temp, Some(5));
        assert!(gm_mon.has_temp_hp);
        assert!((gm_mon.ratio - 1.0).abs() < 1e-4);

        // Owning player sees exact on own PC & shared NPC, but bar-only on GM monster.
        let peer_mon = compute_token_health_bar(&mon_tok, &actors, Some("peer_ally")).unwrap();
        assert_eq!(peer_mon.current, None);
        assert_eq!(peer_mon.max, None);
        assert_eq!(peer_mon.temp, None);
        assert!(peer_mon.has_temp_hp);
        assert!((peer_mon.ratio - 1.0).abs() < 1e-4);

        let peer_pc = compute_token_health_bar(&pc_tok, &actors, Some("peer_ally")).unwrap();
        assert_eq!(peer_pc.current, Some(12));
        assert_eq!(peer_pc.max, Some(24));
        assert!((peer_pc.ratio - 0.5).abs() < 1e-4);

        let other_pc = compute_token_health_bar(&pc_tok, &actors, Some("peer_other")).unwrap();
        assert_eq!(other_pc.current, None);
        assert_eq!(other_pc.max, None);
        assert!((other_pc.ratio - 0.5).abs() < 1e-4);

        let peer_shared = compute_token_health_bar(&shared_tok, &actors, Some("peer_other")).unwrap();
        assert_eq!(peer_shared.current, Some(8));
        assert_eq!(peer_shared.max, Some(16));

        assert!(compute_token_health_bar(&unlinked_tok, &actors, None).is_none());

        // HP delta absorbs temp HP first and clamps to [0, max_hp].
        let (dmg_json, hp1, max1, tmp1) = apply_hp_delta(&monster.sheet_json, -8).unwrap();
        assert_eq!((hp1, max1, tmp1), (27, 30, 0));
        let (heal_json, hp2, _, tmp2) = apply_hp_delta(&dmg_json, 50).unwrap();
        assert_eq!((hp2, tmp2), (30, 0));
        let tmp_json = set_actor_temp_hp(&heal_json, 7).unwrap();
        assert_eq!(extract_actor_hp(&tmp_json), Some((30, 30, 7)));
        assert_eq!(extract_actor_kind(&monster.sheet_json), "monster");
        assert_eq!(extract_actor_kind("{}"), "pc");

        // Healing from 0 HP resets existing death save counters without injecting them into other sheets.
        let dnd_zero = serde_json::json!({
            "hp": 0,
            "max_hp": 20,
            "temp_hp": 0,
            "death_save_successes": 2,
            "death_save_failures": 1
        })
        .to_string();
        let (healed_dnd, h_hp, _, _) = apply_hp_delta(&dnd_zero, 4).unwrap();
        assert_eq!(h_hp, 4);
        let parsed_dnd: serde_json::Value = serde_json::from_str(&healed_dnd).unwrap();
        assert_eq!(parsed_dnd["death_save_successes"], 0);
        assert_eq!(parsed_dnd["death_save_failures"], 0);

        let non_dnd_zero = serde_json::json!({ "hp": 0, "max_hp": 20, "temp_hp": 0 }).to_string();
        let (healed_plain, _, _, _) = apply_hp_delta(&non_dnd_zero, 4).unwrap();
        let parsed_plain: serde_json::Value = serde_json::from_str(&healed_plain).unwrap();
        assert!(parsed_plain.get("death_save_successes").is_none());
        assert!(parsed_plain.get("death_save_failures").is_none());

        assert_eq!(creature_size_to_token_cells("Tiny"), 0.5);
        assert_eq!(creature_size_to_token_cells("Medium"), 1.0);
        assert_eq!(creature_size_to_token_cells("Large"), 2.0);
        assert_eq!(creature_size_to_token_cells("Huge"), 3.0);
        assert_eq!(creature_size_to_token_cells("Gargantuan"), 4.0);
    }

    #[test]
    fn migrates_v11_to_v12_and_persists_token_image_and_visibility() {
        let dir = temp_db_path("migrate_v11_v12");
        let _ = fs::remove_file(&dir);
        let conn = Connection::open(&dir).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE schema_meta (version INTEGER NOT NULL);
            INSERT INTO schema_meta (version) VALUES (11);
            CREATE TABLE campaigns (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                host_secret_key BLOB,
                system_id TEXT NOT NULL DEFAULT 'dnd5e',
                active_scene_id INTEGER
            );
            CREATE TABLE scenes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 5.0,
                unit_label TEXT NOT NULL DEFAULT 'cell',
                map_asset_hash TEXT,
                camera_center_x REAL,
                camera_center_y REAL,
                camera_zoom REAL
            );
            CREATE TABLE tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL,
                label TEXT NOT NULL,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                size REAL NOT NULL DEFAULT 1.0,
                color TEXT NOT NULL DEFAULT '#3b82f6',
                actor_id INTEGER
            );
            CREATE TABLE actors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                owner_peer_id TEXT,
                owner_name TEXT,
                sheet_json TEXT NOT NULL,
                rev INTEGER NOT NULL DEFAULT 1,
                vault_linked INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE log_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                actor TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE compendium_snapshots (
                id TEXT PRIMARY KEY,
                source_pack_id TEXT NOT NULL,
                category TEXT NOT NULL,
                name TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                added_at INTEGER NOT NULL
            );
            INSERT INTO campaigns (id, name, created_at, host_secret_key, system_id, active_scene_id)
                VALUES (1, 'Legacy V11', 1, zeroblob(32), 'dnd5e', 1);
            INSERT INTO scenes (id, name) VALUES (1, 'Room');
            INSERT INTO tokens (id, scene_id, label, x, y, size, color)
                VALUES (1, 1, 'Scout', 32.0, 32.0, 1.0, '#3b82f6');
            ",
        )
        .unwrap();
        drop(conn);

        let store = CampaignStore::open(&dir).unwrap();
        let snap1 = store.load_snapshot().unwrap();
        assert_eq!(snap1.tokens.len(), 1);
        assert_eq!(snap1.tokens[0].image_asset_hash, None);
        assert!(snap1.tokens[0].visible_to_players);

        let mut updated = snap1.tokens[0].clone();
        updated.image_asset_hash = Some(String::from("deadbeef"));
        updated.visible_to_players = false;
        store.update_token(&updated).unwrap();
        drop(store);

        let reopened = CampaignStore::open(&dir).unwrap();
        let snap2 = reopened.load_snapshot().unwrap();
        assert_eq!(snap2.tokens[0].image_asset_hash.as_deref(), Some("deadbeef"));
        assert!(!snap2.tokens[0].visible_to_players);
        let ver: i64 = reopened
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);

        drop(reopened);
        let _ = fs::remove_file(&dir);
    }

    #[test]
    fn public_targets_excludes_hidden_gm_monsters() {
        let snap = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Targets"),
                created_at: 1,
                system_id: String::from("dnd5e"),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: Vec::new(),
            scenes: vec![SceneRecord {
                id: 1,
                name: String::from("Hall"),
                default_grid_size: 48.0,
                default_unit_per_cell: 5.0,
                default_unit_label: String::from("ft"),
                camera_center_x: None,
                camera_center_y: None,
                camera_zoom: None,
                placements: Vec::new(),
                fog: SceneFogOfWar::default(),
                overlays: SceneOverlays::default(),
            }],
            tokens: vec![
                TokenRecord {
                    id: 1,
                    scene_id: 1,
                    label: String::from("Visible Ogre"),
                    x: 10.0,
                    y: 10.0,
                    size: 2.0,
                    color: String::from("#ef4444"),
                    actor_id: Some(2),
                    image_asset_hash: None,
                    visible_to_players: true,
                    health_bar: None,
                },
                TokenRecord {
                    id: 2,
                    scene_id: 1,
                    label: String::from("Hidden Assassin"),
                    x: 20.0,
                    y: 20.0,
                    size: 1.0,
                    color: String::from("#ef4444"),
                    actor_id: Some(3),
                    image_asset_hash: None,
                    visible_to_players: false,
                    health_bar: None,
                },
            ],
            log_entries: vec![],
            actors: vec![
                ActorRecord {
                    id: 1,
                    name: String::from("Aria"),
                    owner_peer_id: Some(String::from("peer_a")),
                    owner_name: Some(String::from("Alice")),
                    sheet_json: String::from(r#"{"actor_kind":"pc"}"#),
                    rev: 1,
                    vault_linked: false,
                    created_at: 1,
                    updated_at: 1,
                },
                ActorRecord {
                    id: 2,
                    name: String::from("Visible Ogre"),
                    owner_peer_id: None,
                    owner_name: None,
                    sheet_json: String::from(r#"{"actor_kind":"monster"}"#),
                    rev: 1,
                    vault_linked: false,
                    created_at: 1,
                    updated_at: 1,
                },
                ActorRecord {
                    id: 3,
                    name: String::from("Hidden Assassin"),
                    owner_peer_id: None,
                    owner_name: None,
                    sheet_json: String::from(r#"{"actor_kind":"npc"}"#),
                    rev: 1,
                    vault_linked: false,
                    created_at: 1,
                    updated_at: 1,
                },
            ],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };
        let targets = compute_public_targets(&snap);
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].actor_id, 1);
        assert_eq!(targets[0].actor_kind, "pc");
        assert_eq!(targets[1].actor_id, 2);
        assert_eq!(targets[1].actor_kind, "monster");
    }

    #[test]
    fn migrates_v12_to_v13_and_persists_initiative_tracker() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_v12_v13_{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);

        // Seed a minimal v12 database and downgrade schema_meta back to 12.
        {
            let store = CampaignStore::create(&path, "V12 Migrate Test", "dnd5e").unwrap();
            let actor = store
                .create_actor("Aria", Some("peer_1"), r#"{"actor_kind":"pc","dex":16}"#)
                .unwrap();
            let snap = store.load_snapshot().unwrap();
            let sid = snap.active_scene_id.unwrap();
            let mut tok = store
                .create_token(sid, "Aria", 64.0, 64.0, 1.0, "#3b82f6")
                .unwrap();
            tok.actor_id = Some(actor.id);
            store.update_token(&tok).unwrap();
            store
                .conn
                .execute_batch(
                    "DROP TABLE IF EXISTS initiative_entries;
                     DROP TABLE IF EXISTS initiative_state;
                     DELETE FROM schema_meta;
                     INSERT INTO schema_meta (version) VALUES (12);",
                )
                .unwrap();
        }

        let reopened = CampaignStore::open(&path).unwrap();
        let ver: i64 = reopened
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);

        let snap0 = reopened.load_snapshot().unwrap();
        assert!(!snap0.initiative.active);
        assert_eq!(snap0.initiative.round, 1);
        let aria_actor = &snap0.actors[0];
        let aria_tok = &snap0.tokens[0];
        let hidden_mon = reopened
            .create_actor("Stalker", None, r#"{"actor_kind":"monster","dex":14}"#)
            .unwrap();
        let mut hidden_tok = reopened
            .create_token(
                snap0.active_scene_id.unwrap(),
                "Stalker",
                128.0,
                64.0,
                1.0,
                "#ef4444",
            )
            .unwrap();
        hidden_tok.actor_id = Some(hidden_mon.id);
        hidden_tok.visible_to_players = false;
        reopened.update_token(&hidden_tok).unwrap();

        let mut init = InitiativeState {
            active: false,
            round: 1,
            active_entry_id: None,
            entries: vec![
                InitiativeEntry {
                    id: 0,
                    actor_id: Some(aria_actor.id),
                    token_id: Some(aria_tok.id),
                    name: String::from("Aria"),
                    initiative: 15,
                    tiebreaker: 3,
                    actor_kind: String::from("pc"),
                    hidden_from_players: false,
                    sort_order: 0,
                },
                InitiativeEntry {
                    id: 0,
                    actor_id: Some(hidden_mon.id),
                    token_id: Some(hidden_tok.id),
                    name: String::from("Stalker"),
                    initiative: 15,
                    tiebreaker: 2,
                    actor_kind: String::from("monster"),
                    hidden_from_players: true,
                    sort_order: 1,
                },
            ],
        };
        let saved = reopened.save_initiative(&init).unwrap();
        assert!(saved.entries.iter().all(|e| e.id > 0));
        init = saved;
        init.start_encounter();
        assert!(init.active);
        assert_eq!(init.round, 1);
        assert_eq!(init.active_entry().map(|e| e.name.as_str()), Some("Aria"));

        // Stepping past last wraps to round 2; stepping into hidden monster hides turn from players.
        init.step_next_turn();
        assert_eq!(init.active_entry().map(|e| e.name.as_str()), Some("Stalker"));
        let persisted = reopened.save_initiative(&init).unwrap();
        drop(reopened);

        let reopened2 = CampaignStore::open(&path).unwrap();
        let mut snap2 = reopened2.load_snapshot().unwrap();
        assert_eq!(snap2.initiative, persisted);

        let player_init = snap2
            .initiative
            .sanitize_for_players(&snap2.tokens, snap2.active_scene_id);
        assert!(player_init.active);
        assert_eq!(player_init.round, 1);
        assert_eq!(player_init.entries.len(), 1);
        assert_eq!(player_init.entries[0].name, "Aria");
        assert_eq!(player_init.active_entry_id, None);

        snap2.initiative.step_next_turn();
        assert_eq!(snap2.initiative.round, 2);
        assert_eq!(
            snap2.initiative.active_entry().map(|e| e.name.as_str()),
            Some("Aria")
        );
        assert_eq!(
            snap2
                .initiative
                .active_token_id(&snap2.tokens, snap2.active_scene_id),
            Some(aria_tok.id)
        );
        snap2.initiative.step_prev_turn();
        assert_eq!(snap2.initiative.round, 1);
        assert_eq!(
            snap2.initiative.active_entry().map(|e| e.name.as_str()),
            Some("Stalker")
        );

        // Deleting actor clears its initiative entry and dangling active_entry_id.
        reopened2.delete_actor(hidden_mon.id).unwrap();
        let snap3 = reopened2.load_snapshot().unwrap();
        assert_eq!(snap3.initiative.entries.len(), 1);
        assert_eq!(snap3.initiative.active_entry_id, None);

        drop(reopened2);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn ddb_campaign_id_persists_validates_and_unlinks() {
        let path = temp_db_path("ddb_campaign_id_persist");
        let _ = fs::remove_file(&path);

        let store = CampaignStore::create(&path, "Northwind Keep", "dnd5e").unwrap();
        assert_eq!(store.load_snapshot().unwrap().metadata.ddb_campaign_id, None);

        assert!(store.set_ddb_campaign_id(Some(0)).is_err());
        assert!(store.set_ddb_campaign_id(Some(i64::MAX as u64 + 1)).is_err());
        assert_eq!(store.load_snapshot().unwrap().metadata.ddb_campaign_id, None);

        let linked = store.set_ddb_campaign_id(Some(884201)).unwrap();
        assert_eq!(linked.ddb_campaign_id, Some(884201));
        drop(store);

        let reopened = CampaignStore::open(&path).unwrap();
        assert_eq!(
            reopened.load_snapshot().unwrap().metadata.ddb_campaign_id,
            Some(884201)
        );

        let unlinked = reopened.set_ddb_campaign_id(None).unwrap();
        assert_eq!(unlinked.ddb_campaign_id, None);
        drop(reopened);

        let reopened2 = CampaignStore::open(&path).unwrap();
        assert_eq!(
            reopened2.load_snapshot().unwrap().metadata.ddb_campaign_id,
            None
        );

        drop(reopened2);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn migrates_v13_database_to_v14_preserving_rows() {
        let path = temp_db_path("migrate_v13_v14");
        let _ = fs::remove_file(&path);
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE schema_meta (version INTEGER NOT NULL);
            INSERT INTO schema_meta (version) VALUES (13);
            CREATE TABLE campaigns (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                host_secret_key BLOB,
                system_id TEXT NOT NULL DEFAULT 'dnd5e',
                active_scene_id INTEGER
            );
            CREATE TABLE scenes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 5.0,
                unit_label TEXT NOT NULL DEFAULT 'ft',
                map_asset_hash TEXT,
                camera_center_x REAL,
                camera_center_y REAL,
                camera_zoom REAL
            );
            CREATE TABLE tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL,
                label TEXT NOT NULL,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                size REAL NOT NULL DEFAULT 1.0,
                color TEXT NOT NULL DEFAULT '#3b82f6',
                actor_id INTEGER,
                image_asset_hash TEXT,
                visible_to_players INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE actors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                owner_peer_id TEXT,
                owner_name TEXT,
                sheet_json TEXT NOT NULL,
                rev INTEGER NOT NULL DEFAULT 1,
                vault_linked INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE log_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                actor TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE compendium_snapshots (
                id TEXT PRIMARY KEY,
                source_pack_id TEXT NOT NULL,
                category TEXT NOT NULL,
                name TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                added_at INTEGER NOT NULL
            );
            CREATE TABLE initiative_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                active INTEGER NOT NULL DEFAULT 0,
                round INTEGER NOT NULL DEFAULT 1,
                active_entry_id INTEGER
            );
            CREATE TABLE initiative_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                actor_id INTEGER,
                token_id INTEGER,
                name TEXT NOT NULL,
                initiative INTEGER NOT NULL DEFAULT 0,
                tiebreaker INTEGER NOT NULL DEFAULT 0,
                actor_kind TEXT NOT NULL DEFAULT 'pc',
                hidden_from_players INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO campaigns (id, name, created_at, host_secret_key, system_id, active_scene_id)
                VALUES (1, 'Legacy V13', 100, zeroblob(32), 'dnd5e', 1);
            INSERT INTO scenes (id, name) VALUES (1, 'Watchtower');
            INSERT INTO actors (id, name, sheet_json, created_at, updated_at)
                VALUES (1, 'Kestrel', '{\"hp\":18,\"max_hp\":20}', 100, 100);
            INSERT INTO tokens (id, scene_id, label, actor_id)
                VALUES (1, 1, 'Kestrel', 1);
            INSERT INTO log_entries (id, kind, actor, content, created_at)
                VALUES (1, 'roll', 'Kestrel', '15', 101);
            INSERT INTO initiative_state (id, active, round, active_entry_id)
                VALUES (1, 1, 2, NULL);
            ",
        )
        .unwrap();
        drop(conn);

        let store = CampaignStore::open(&path).unwrap();
        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.metadata.name, "Legacy V13");
        assert_eq!(snap.metadata.ddb_campaign_id, None);
        assert_eq!(snap.scenes.len(), 1);
        assert_eq!(snap.actors.len(), 1);
        assert_eq!(snap.tokens.len(), 1);
        assert_eq!(snap.log_entries.len(), 1);
        assert_eq!(snap.initiative.round, 2);
        let ver: i64 = store
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);

        let legacy_json = r#"{"id":1,"name":"Legacy","created_at":1,"system_id":"dnd5e"}"#;
        let parsed: CampaignMetadata = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.ddb_campaign_id, None);

        drop(store);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn migrate_v14_to_v15_converts_imaged_and_blank_scenes_preserving_tokens_and_camera() {
        let path = temp_db_path("migrate_v14_v15");
        let (pack, manifest_json, script_src) =
            assemble_pack("dnd5e", &default_pack_selection("dnd5e").unwrap()).unwrap();
        let sheet_ddl = create_sheet_table_sql("dnd5e_sheets", &pack.manifest).unwrap();
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE schema_meta (version INTEGER NOT NULL);
            INSERT INTO schema_meta (version) VALUES (14);
            CREATE TABLE campaigns (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                host_secret_key BLOB,
                system_id TEXT NOT NULL,
                active_scene_id INTEGER,
                ddb_campaign_id INTEGER
            );
            CREATE TABLE system_config (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                system_id TEXT NOT NULL,
                pack_name TEXT NOT NULL,
                pack_version TEXT NOT NULL,
                manifest_json TEXT NOT NULL,
                script_src TEXT NOT NULL
            );
            CREATE TABLE assets (
                hash TEXT PRIMARY KEY,
                mime TEXT NOT NULL,
                width INTEGER NOT NULL,
                height INTEGER NOT NULL,
                data BLOB NOT NULL
            );
            CREATE TABLE scenes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                map_kind TEXT NOT NULL DEFAULT 'zone',
                grid_kind TEXT NOT NULL DEFAULT 'none',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 1.0,
                unit_label TEXT NOT NULL DEFAULT 'cell',
                map_asset_hash TEXT,
                camera_center_x REAL,
                camera_center_y REAL,
                camera_zoom REAL
            );
            CREATE TABLE tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL,
                label TEXT NOT NULL,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                size REAL NOT NULL DEFAULT 1.0,
                color TEXT NOT NULL DEFAULT '#3b82f6',
                actor_id INTEGER,
                image_asset_hash TEXT,
                visible_to_players INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE actors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                owner_peer_id TEXT,
                owner_name TEXT,
                sheet_json TEXT NOT NULL,
                rev INTEGER NOT NULL DEFAULT 1,
                vault_linked INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE log_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                actor TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE compendium_snapshots (
                id TEXT PRIMARY KEY,
                source_pack_id TEXT NOT NULL,
                category TEXT NOT NULL,
                name TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                added_at INTEGER NOT NULL
            );
            CREATE TABLE initiative_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                active INTEGER NOT NULL DEFAULT 0,
                round INTEGER NOT NULL DEFAULT 1,
                active_entry_id INTEGER
            );
            CREATE TABLE initiative_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                actor_id INTEGER,
                token_id INTEGER,
                name TEXT NOT NULL,
                initiative INTEGER NOT NULL DEFAULT 0,
                tiebreaker INTEGER NOT NULL DEFAULT 0,
                actor_kind TEXT NOT NULL DEFAULT 'pc',
                hidden_from_players INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            INSERT INTO campaigns (id, name, created_at, host_secret_key, system_id, active_scene_id)
                VALUES (1, 'Legacy V14', 100, zeroblob(32), 'dnd5e', 10);
            INSERT INTO assets (hash, mime, width, height, data)
                VALUES ('hash_tavern', 'image/png', 1600, 900, X'0102');
            INSERT INTO scenes (id, name, map_kind, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label, map_asset_hash, camera_center_x, camera_center_y, camera_zoom)
                VALUES (10, 'Tavern Hall', 'zone', 'hex', 52.0, 4.0, -6.0, 5.0, 'ft', 'hash_tavern', 250.0, 120.0, 1.5);
            INSERT INTO scenes (id, name, map_kind, grid_kind, grid_size, unit_per_cell, unit_label, map_asset_hash)
                VALUES (20, 'Blank Stage', 'world', 'none', 64.0, 1.0, 'zone', NULL);
            INSERT INTO actors (id, name, sheet_json, created_at, updated_at)
                VALUES (1, 'Kestrel', '{\"hp\":18,\"max_hp\":20}', 100, 100);
            INSERT INTO tokens (id, scene_id, label, x, y, size, actor_id)
                VALUES (1, 10, 'Kestrel', 120.0, 80.0, 1.0, 1);
            INSERT INTO log_entries (id, kind, actor, content, created_at)
                VALUES (1, 'roll', 'Kestrel', '19', 101);
            INSERT INTO initiative_state (id, active, round, active_entry_id)
                VALUES (1, 0, 1, NULL);
            ",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO system_config VALUES (1, 'dnd5e', ?1, ?2, ?3, ?4)",
            params![pack.manifest.name, pack.manifest.version, manifest_json, script_src],
        )
        .unwrap();
        conn.execute_batch(&sheet_ddl).unwrap();
        drop(conn);

        let store = CampaignStore::open(&path).unwrap();
        let ver: i64 = store
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);

        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.active_scene_id, Some(10));
        assert_eq!(snap.maps.len(), 1);
        assert_eq!(snap.maps[0].name, "Tavern Hall");
        assert_eq!(snap.maps[0].map_kind, MapKind::Zone);
        assert_eq!(snap.maps[0].grid_kind, GridKind::Hex);
        assert!((snap.maps[0].grid_size - 52.0).abs() < 1e-4);
        assert!((snap.maps[0].grid_offset_x - 4.0).abs() < 1e-4);
        assert!((snap.maps[0].grid_offset_y + 6.0).abs() < 1e-4);
        assert_eq!(snap.maps[0].width, 1600);
        assert_eq!(snap.maps[0].height, 900);

        let tavern = snap.scenes.iter().find(|s| s.id == 10).unwrap();
        assert_eq!(tavern.placements.len(), 1);
        assert_eq!(tavern.placements[0].map_id, snap.maps[0].id);
        assert_eq!((tavern.placements[0].x, tavern.placements[0].y), (0.0, 0.0));
        assert!((tavern.placements[0].scale - 1.0).abs() < 1e-4);
        assert_eq!(tavern.camera_center_x, Some(250.0));
        assert_eq!(tavern.camera_center_y, Some(120.0));
        assert_eq!(tavern.camera_zoom, Some(1.5));

        let blank = snap.scenes.iter().find(|s| s.id == 20).unwrap();
        assert!(blank.placements.is_empty());
        assert_eq!(snap.tokens.len(), 1);
        assert_eq!(snap.tokens[0].scene_id, 10);
        assert_eq!(snap.actors.len(), 1);
        assert_eq!(snap.log_entries.len(), 1);

        drop(store);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn multi_map_scene_crud_independent_placement_grids_reorder_and_delete() {
        let path = temp_db_path("multi_map_crud");
        let store = CampaignStore::create(&path, "Multi Map Keep", "dnd5e").unwrap();
        let tavern = store.create_scene("Tavern Hall").unwrap();
        let vault = store.create_scene("Lower Vault").unwrap();

        let shared_map = store
            .create_map("Main Floor", MapKind::Zone, "hash_floor", 800, 600)
            .unwrap();
        let inset_map = store
            .create_map("Sunspire Overlook", MapKind::World, "hash_overlook", 400, 300)
            .unwrap();

        let mut p_t1 = store
            .add_map_to_scene(tavern.id, shared_map.id, 0.0, 0.0, 1.0)
            .unwrap();
        let p_t1_copy = store
            .add_map_to_scene(tavern.id, shared_map.id, 900.0, 0.0, 1.0)
            .unwrap();
        let p_t2 = store
            .add_map_to_scene(tavern.id, inset_map.id, 50.0, 50.0, 1.5)
            .unwrap();
        let p_v1 = store
            .add_map_to_scene(vault.id, shared_map.id, 100.0, 200.0, 2.0)
            .unwrap();
        assert_eq!(p_t1.z_index, 0);
        assert_eq!(p_t1_copy.z_index, 1);
        assert_eq!(p_t2.z_index, 2);

        // Editing grid settings on one placed copy leaves sibling copies and library defaults untouched.
        let orig_grid_kind = shared_map.grid_kind;
        let orig_grid_size = shared_map.grid_size;
        p_t1.grid_kind = GridKind::Hex;
        p_t1.grid_size = 75.0;
        p_t1.grid_offset_x = 6.0;
        p_t1.grid_offset_y = -4.0;
        store.update_scene_map_placement(&p_t1).unwrap();

        // Reordering p_t2 backward places it below p_t1_copy while preserving grid settings.
        let ordered = store
            .reorder_scene_map_placement(tavern.id, p_t2.id, -2)
            .unwrap();
        assert_eq!(ordered[0].id, p_t2.id);
        assert_eq!(ordered[1].id, p_t1.id);
        assert_eq!(ordered[2].id, p_t1_copy.id);
        assert_eq!(ordered[1].grid_kind, GridKind::Hex);
        assert!((ordered[1].grid_size - 75.0).abs() < 1e-4);
        assert_eq!(ordered[2].grid_kind, orig_grid_kind);
        assert!((ordered[2].grid_size - orig_grid_size).abs() < 1e-4);

        drop(store);
        let store = CampaignStore::open(&path).unwrap();
        let snap = store.load_snapshot().unwrap();
        let lib_map = snap.map_by_id(shared_map.id).unwrap();
        assert_eq!(lib_map.grid_kind, orig_grid_kind);
        assert!((lib_map.grid_size - orig_grid_size).abs() < 1e-4);

        let tavern_snap = snap.scenes.iter().find(|s| s.id == tavern.id).unwrap();
        let edited = tavern_snap.placements.iter().find(|p| p.id == p_t1.id).unwrap();
        assert_eq!(edited.grid_kind, GridKind::Hex);
        assert!((edited.grid_size - 75.0).abs() < 1e-4);
        assert!((edited.grid_offset_x - 6.0).abs() < 1e-4);
        assert!((edited.grid_offset_y + 4.0).abs() < 1e-4);

        let copy = tavern_snap
            .placements
            .iter()
            .find(|p| p.id == p_t1_copy.id)
            .unwrap();
        assert_eq!(copy.grid_kind, orig_grid_kind);
        assert!((copy.grid_size - orig_grid_size).abs() < 1e-4);
        assert!((copy.grid_offset_x).abs() < 1e-4);
        assert!((copy.grid_offset_y).abs() < 1e-4);

        let vault_snap = snap.scenes.iter().find(|s| s.id == vault.id).unwrap();
        let vault_p = &vault_snap.placements[0];
        assert_eq!(vault_p.grid_kind, orig_grid_kind);
        assert!((vault_p.grid_size - orig_grid_size).abs() < 1e-4);
        assert_eq!(
            snap.active_scene_asset_hashes(),
            vec![String::from("hash_floor")]
        );

        let tok = store
            .create_token(tavern.id, "Kestrel", 120.0, 120.0, 1.0, "#3b82f6")
            .unwrap();

        // Removing placement keeps map in library and in Lower Vault.
        store.remove_map_from_scene(p_t1.id).unwrap();
        store.remove_map_from_scene(p_t1_copy.id).unwrap();
        let snap2 = store.load_snapshot().unwrap();
        assert!(snap2.map_by_id(shared_map.id).is_some());
        assert_eq!(
            snap2
                .scenes
                .iter()
                .find(|s| s.id == tavern.id)
                .unwrap()
                .placements
                .len(),
            1
        );
        assert_eq!(
            snap2
                .scenes
                .iter()
                .find(|s| s.id == vault.id)
                .unwrap()
                .placements[0]
                .id,
            p_v1.id
        );

        // Deleting map cascades only placements, preserving scenes and tokens.
        let affected = store.delete_map(shared_map.id).unwrap();
        assert_eq!(affected, vec![vault.id]);
        let snap3 = store.load_snapshot().unwrap();
        assert!(snap3.map_by_id(shared_map.id).is_none());
        assert!(snap3
            .scenes
            .iter()
            .find(|s| s.id == vault.id)
            .unwrap()
            .placements
            .is_empty());
        assert!(snap3.tokens.iter().any(|t| t.id == tok.id));

        drop(store);
        let _ = fs::remove_file(&path);

        // Older 7-column v15 scene_maps table upgrades cleanly and backfills from maps.
        let legacy_v15_path = temp_db_path("legacy_v15_scene_maps");
        {
            let legacy = CampaignStore::create(&legacy_v15_path, "Legacy V15", "dnd5e").unwrap();
            let mut m = legacy
                .create_map("Backfill Hall", MapKind::Zone, "hash_bf", 640, 480)
                .unwrap();
            m.grid_kind = GridKind::Hex;
            m.grid_size = 52.0;
            m.grid_offset_x = 9.0;
            m.grid_offset_y = -3.0;
            legacy.update_map(&m).unwrap();
            let sc_id = legacy.load_snapshot().unwrap().scenes[0].id;
            legacy.add_map_to_scene(sc_id, m.id, 10.0, 20.0, 1.0).unwrap();
            drop(legacy);

            let conn = Connection::open(&legacy_v15_path).unwrap();
            conn.execute_batch(
                "
                PRAGMA foreign_keys = OFF;
                CREATE TABLE scene_maps_old (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    scene_id INTEGER NOT NULL,
                    map_id INTEGER NOT NULL,
                    x REAL NOT NULL DEFAULT 0.0,
                    y REAL NOT NULL DEFAULT 0.0,
                    scale REAL NOT NULL DEFAULT 1.0,
                    z_index INTEGER NOT NULL DEFAULT 0,
                    FOREIGN KEY (scene_id) REFERENCES scenes(id),
                    FOREIGN KEY (map_id) REFERENCES maps(id)
                );
                INSERT INTO scene_maps_old (id, scene_id, map_id, x, y, scale, z_index)
                SELECT id, scene_id, map_id, x, y, scale, z_index FROM scene_maps;
                DROP TABLE scene_maps;
                ALTER TABLE scene_maps_old RENAME TO scene_maps;
                PRAGMA foreign_keys = ON;
                ",
            )
            .unwrap();
        }
        let upgraded = CampaignStore::open(&legacy_v15_path).unwrap();
        let up_snap = upgraded.load_snapshot().unwrap();
        let up_p = &up_snap.active_scene().unwrap().placements[0];
        assert_eq!(up_p.grid_kind, GridKind::Hex);
        assert!((up_p.grid_size - 52.0).abs() < 1e-4);
        assert!((up_p.grid_offset_x - 9.0).abs() < 1e-4);
        assert!((up_p.grid_offset_y + 3.0).abs() < 1e-4);
        drop(upgraded);
        let _ = fs::remove_file(&legacy_v15_path);
    }

    #[test]
    fn reconciles_character_derived_snapshots_with_dedup_exclusions_and_pruning() {
        let path = temp_db_path("char_derived_reconcile");
        let store = CampaignStore::create(&path, "Derived Snapshots", "dnd5e").unwrap();

        // External snapshot colliding on name "Arc Bolt" must coexist untouched.
        let external_arc_bolt = CompendiumEntry {
            id: String::from("arc-bolt"),
            name: String::from("Arc Bolt"),
            category: String::from("spells"),
            tags: vec![String::from("external")],
            summary: String::from("External pack description."),
            data: serde_json::json!({"description": "External pack description.", "spell_level": 1}),
            sheet_patch: None,
        };
        let ext_saved = store
            .upsert_compendium_snapshot(
                &CompendiumSnapshot::from_entry("syn-pack", &external_arc_bolt, 50).unwrap(),
            )
            .unwrap();

        // PC 1 (D&D Beyond-shaped sheet with structured spells, attacks, features, inventory, and bare identity strings).
        let pc1_sheet = serde_json::json!({
            "actor_kind": "pc",
            "class": "Striker",
            "species": "Wayfarer",
            "background": "Courier",
            "hp": 22,
            "sheet_spells": [
                {
                    "id": "sp1",
                    "name": "Arc Bolt",
                    "activation": "1 action",
                    "range": "60 ft",
                    "spell_level": 2,
                    "ritual": true,
                    "concentration": true,
                    "prepared": true,
                    "uses_remaining": 1,
                    "upcast_scaling": [{"mode": "per_slot_level", "target": {"damage": {"part_index": 0}}, "per_level_step": 1, "formula": "1d6"}],
                    "upcast_note": "Adds 1d6 per higher slot.",
                    "damage_parts": [{"formula": "2d6", "damage_type": "lightning"}],
                    "description": "Short bolt."
                },
                {
                    "id": "blank",
                    "name": "   ",
                    "description": "Ignored blank entry."
                }
            ],
            "sheet_attacks": [
                {
                    "id": "atk1",
                    "name": "Iron Slash",
                    "activation": "1 action",
                    "attack_bonus": 6,
                    "attack_type": "melee_weapon",
                    "damage_parts": [{"formula": "1d8+3", "damage_type": "slashing"}],
                    "description": "Sweeping blade strike."
                }
            ],
            "sheet_features": [
                {
                    "id": "feat1",
                    "name": "Lantern Ward",
                    "uses_max": 2,
                    "uses_remaining": 1,
                    "recharge": "short_rest",
                    "description": "Brief ward."
                }
            ],
            "sheet_inventory": [
                {
                    "id": "item1",
                    "name": "Sunspire Cloak",
                    "quantity": 3,
                    "weight": 2.0,
                    "cost": "120 gp",
                    "category": "Gear",
                    "rarity": "uncommon",
                    "equipped": true,
                    "attuned": true,
                    "requires_attunement": true,
                    "damage_resistances": ["cold"],
                    "description": "Woven cloak resisting chill."
                }
            ]
        });
        let pc1 = store
            .create_actor("Kestrel", None, &pc1_sheet.to_string())
            .unwrap();

        // PC 2 (custom sheet with richer "Arc Bolt" description, missing spell_level, plus custom bonus action).
        let pc2_sheet = serde_json::json!({
            "actor_kind": "pc",
            "race": "Riverfolk",
            "ancestry": "Marsh",
            "sheet_spells": [
                {
                    "id": "sp2",
                    "name": "  arc   bolt ",
                    "prepared": false,
                    "description": "Longer vivid description of an arcing lance of lightning energy."
                }
            ],
            "bonus_actions": [
                {
                    "id": "ba1",
                    "name": "Quick Step",
                    "activation": "1 bonus action",
                    "description": "Shift cleanly out of reach."
                }
            ]
        });
        let _pc2 = store
            .create_actor("Rowan", None, &pc2_sheet.to_string())
            .unwrap();

        // Monster and NPC actors must NEVER publish derived snapshots.
        let monster_sheet = serde_json::json!({
            "actor_kind": "monster",
            "actions": [
                {"id": "m1", "name": "Marsh Breath", "description": "Secret GM breath."}
            ]
        });
        let _monster = store
            .create_actor("Marsh Drake", None, &monster_sheet.to_string())
            .unwrap();

        let npc_sheet = serde_json::json!({
            "actor_kind": "npc",
            "sheet_inventory": [
                {"id": "n1", "name": "Guard Whistle", "quantity": 1, "description": "NPC only."}
            ]
        });
        let _npc = store
            .create_actor("Watchman", None, &npc_sheet.to_string())
            .unwrap();

        let diff1 = store
            .reconcile_character_compendium_snapshots(1000)
            .unwrap();
        assert_eq!(diff1.deleted_ids.len(), 0);
        assert_eq!(diff1.upserted.len(), 5);

        let all = store.list_compendium_snapshots().unwrap();
        assert_eq!(all.len(), 6);
        assert!(all.iter().any(|s| s == &ext_saved));
        assert!(!all.iter().any(|s| s.name == "Marsh Breath"));
        assert!(!all.iter().any(|s| s.name == "Guard Whistle"));
        assert!(!all.iter().any(|s| matches!(
            s.name.as_str(),
            "Striker" | "Wayfarer" | "Courier" | "Riverfolk" | "Marsh"
        )));

        let derived_arc = all
            .iter()
            .find(|s| {
                s.source_pack_id == crate::compendium::CHARACTER_DERIVED_PACK_ID
                    && s.id == "campaign-characters:spells:arc_bolt"
            })
            .expect("derived Arc Bolt snapshot");
        let parsed_arc = derived_arc.parse_entry().unwrap();
        assert_eq!(parsed_arc.tags, vec![String::from("character-derived")]);
        assert_eq!(parsed_arc.data["spell_level"], 2);
        assert_eq!(parsed_arc.data["ritual"], true);
        assert_eq!(parsed_arc.data["concentration"], true);
        assert_eq!(
            parsed_arc.data["description"],
            "Longer vivid description of an arcing lance of lightning energy."
        );
        assert!(parsed_arc.data.get("prepared").is_none());
        assert!(parsed_arc.data.get("uses_remaining").is_none());

        let derived_cloak = all
            .iter()
            .find(|s| s.id == "campaign-characters:items:sunspire_cloak")
            .unwrap()
            .parse_entry()
            .unwrap();
        assert!(derived_cloak.data.get("quantity").is_none());
        assert!(derived_cloak.data.get("equipped").is_none());
        assert!(derived_cloak.data.get("attuned").is_none());

        // Ephemeral play-state ticks must produce an empty diff and preserve added_at.
        let mut pc1_tick = pc1.clone();
        pc1_tick.sheet_json = serde_json::json!({
            "actor_kind": "pc",
            "hp": 5,
            "sheet_spells": pc1_sheet["sheet_spells"].as_array().unwrap().iter().map(|s| {
                let mut v = s.clone();
                if v["name"] == "Arc Bolt" {
                    v["uses_remaining"] = serde_json::json!(0);
                    v["prepared"] = serde_json::json!(false);
                }
                v
            }).collect::<Vec<_>>(),
            "sheet_attacks": pc1_sheet["sheet_attacks"],
            "sheet_features": [
                {
                    "id": "feat1",
                    "name": "Lantern Ward",
                    "uses_max": 2,
                    "uses_remaining": 0,
                    "recharge": "short_rest",
                    "description": "Brief ward."
                }
            ],
            "sheet_inventory": [
                {
                    "id": "item1",
                    "name": "Sunspire Cloak",
                    "quantity": 1,
                    "weight": 2.0,
                    "cost": "120 gp",
                    "category": "Gear",
                    "rarity": "uncommon",
                    "equipped": false,
                    "attuned": false,
                    "requires_attunement": true,
                    "damage_resistances": ["cold"],
                    "description": "Woven cloak resisting chill."
                }
            ]
        })
        .to_string();
        store.update_actor(&pc1_tick).unwrap();
        let diff_noop = store
            .reconcile_character_compendium_snapshots(2000)
            .unwrap();
        assert!(diff_noop.is_empty());
        assert_eq!(
            store
                .list_compendium_snapshots()
                .unwrap()
                .into_iter()
                .find(|s| s.id == "campaign-characters:spells:arc_bolt")
                .unwrap()
                .added_at,
            1000
        );

        // Edit Lantern Ward and delete PC 2 -> update Lantern Ward and keep Arc Bolt (still on PC 1).
        let mut pc1_edit = pc1_tick.clone();
        pc1_edit.sheet_json = serde_json::json!({
            "actor_kind": "pc",
            "sheet_features": [
                {
                    "id": "feat1",
                    "name": "Lantern Ward",
                    "uses_max": 3,
                    "description": "Updated radiant ward."
                }
            ],
            "sheet_attacks": [
                {
                    "id": "atk1",
                    "name": "Iron Slash",
                    "activation": "1 action",
                    "attack_bonus": 6,
                    "attack_type": "melee_weapon",
                    "damage_parts": [{"formula": "1d8+3", "damage_type": "slashing"}],
                    "description": "Sweeping blade strike."
                }
            ]
        })
        .to_string();
        store.update_actor(&pc1_edit).unwrap();
        store.delete_actor(_pc2.id).unwrap();

        let diff_prune = store
            .reconcile_character_compendium_snapshots(3000)
            .unwrap();
        assert_eq!(
            diff_prune.upserted.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            vec!["campaign-characters:feats:lantern_ward"]
        );
        assert_eq!(
            diff_prune.deleted_ids,
            vec![
                "campaign-characters:actions:quick_step",
                "campaign-characters:items:sunspire_cloak",
                "campaign-characters:spells:arc_bolt",
            ]
        );
        // External Arc Bolt survives untouched.
        assert!(store
            .list_compendium_snapshots()
            .unwrap()
            .iter()
            .any(|s| s == &ext_saved));

        // Round-trip apply derived "actions" entry ("Iron Slash") and derived "spells" entry onto another sheet.
        let derived_slash = store
            .list_compendium_snapshots()
            .unwrap()
            .into_iter()
            .find(|s| s.id == "campaign-characters:actions:iron_slash")
            .unwrap()
            .parse_entry()
            .unwrap();
        assert!(crate::compendium::is_entry_applicable_to_character(&derived_slash));
        let mut target_sheet = serde_json::Map::new();
        crate::compendium::apply_entry_to_sheet(
            &mut target_sheet,
            crate::compendium::CHARACTER_DERIVED_PACK_ID,
            &derived_slash,
        );
        assert_eq!(target_sheet["sheet_attacks"][0]["name"], "Iron Slash");
        crate::compendium::apply_entry_to_sheet(
            &mut target_sheet,
            crate::compendium::CHARACTER_DERIVED_PACK_ID,
            &parsed_arc,
        );
        assert_eq!(target_sheet["sheet_spells"][0]["spell_level"], 2);
        assert_eq!(target_sheet["sheet_spells"][0]["ritual"], true);
        assert_eq!(target_sheet["sheet_spells"][0]["concentration"], true);
        assert_eq!(
            target_sheet["sheet_spells"][0]["upcast_note"],
            "Adds 1d6 per higher slot."
        );

        drop(store);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn derived_slugs_disambiguate_non_ascii_and_colliding_ascii_names() {
        let a1 = ActorRecord {
            id: 1,
            name: String::from("PC"),
            owner_peer_id: None,
            owner_name: None,
            sheet_json: serde_json::json!({
                "actor_kind": "pc",
                "sheet_spells": [
                    {"id": "1", "name": "光の矢", "description": "First"},
                    {"id": "2", "name": "月の盾", "description": "Second"},
                    {"id": "3", "name": "A-B", "description": "Third"},
                    {"id": "4", "name": "A/B", "description": "Fourth"}
                ]
            })
            .to_string(),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let snaps1 = crate::compendium::derive_campaign_compendium_snapshots(&[a1.clone()], 10);
        let snaps2 = crate::compendium::derive_campaign_compendium_snapshots(&[a1], 10);
        assert_eq!(snaps1.len(), 4);
        assert_eq!(
            snaps1.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            snaps2.iter().map(|s| s.id.as_str()).collect::<Vec<_>>()
        );
        let unique_ids: std::collections::HashSet<&str> =
            snaps1.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(unique_ids.len(), 4);
        assert!(snaps1
            .iter()
            .all(|s| s.id.starts_with("campaign-characters:spells:")));
    }

    #[test]
    fn co_gm_grant_list_update_revoke_and_reject_invalid_ids() {
        let path = temp_db_path("co_gm_crud");
        let store = CampaignStore::create(&path, "Co-GM Test", DEFAULT_SYSTEM_ID).unwrap();
        assert!(store.list_co_gms().unwrap().is_empty());

        assert!(matches!(
            store.grant_co_gm("", "Aria"),
            Err(StorageError::Validation(_))
        ));
        assert!(matches!(
            store.grant_co_gm("   ", "Aria"),
            Err(StorageError::Validation(_))
        ));
        assert!(matches!(
            store.grant_co_gm("gm", "Host"),
            Err(StorageError::Validation(_))
        ));
        assert!(matches!(
            store.grant_co_gm("GM", "Host"),
            Err(StorageError::Validation(_))
        ));
        assert!(store.list_co_gms().unwrap().is_empty());

        let granted = store.grant_co_gm(" peer-kestrel ", "Kestrel").unwrap();
        assert_eq!(granted.peer_id, "peer-kestrel");
        assert_eq!(granted.nickname, "Kestrel");
        let fallback = store.grant_co_gm("peer-aria", "   ").unwrap();
        assert_eq!(fallback.nickname, "Co-GM");

        store
            .update_co_gm_nickname("peer-kestrel", "Kestrel Renamed")
            .unwrap();
        store.update_co_gm_nickname("peer-kestrel", "   ").unwrap();
        let re_granted = store
            .grant_co_gm("peer-kestrel", "Kestrel Updated")
            .unwrap();
        assert_eq!(re_granted.granted_at, granted.granted_at);
        assert_eq!(re_granted.nickname, "Kestrel Updated");
        drop(store);

        let reopened = CampaignStore::open(&path).unwrap();
        let list = reopened.list_co_gms().unwrap();
        assert_eq!(list.len(), 2);
        let kestrel = list.iter().find(|r| r.peer_id == "peer-kestrel").unwrap();
        assert_eq!(kestrel.nickname, "Kestrel Updated");
        let aria = list.iter().find(|r| r.peer_id == "peer-aria").unwrap();
        assert_eq!(aria.nickname, "Co-GM");

        assert!(reopened.revoke_co_gm("peer-kestrel").unwrap());
        assert!(!reopened.revoke_co_gm("peer-kestrel").unwrap());
        drop(reopened);

        let reopened2 = CampaignStore::open(&path).unwrap();
        let list2 = reopened2.list_co_gms().unwrap();
        assert_eq!(list2.len(), 1);
        assert_eq!(list2[0].peer_id, "peer-aria");

        drop(reopened2);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn migrates_v15_to_v16_preserving_rows_with_empty_co_gms() {
        let path = temp_db_path("migrate_v15_v16");
        let store = CampaignStore::create(&path, "V15 Campaign", DEFAULT_SYSTEM_ID).unwrap();
        let scene_id = store.load_snapshot().unwrap().active_scene_id.unwrap();
        let tok = store
            .create_token(scene_id, "Scout", 10.0, 20.0, 1.0, "#3b82f6")
            .unwrap();
        let _ = store.append_log("chat", "GM", "Ready").unwrap();
        let _ = store
            .create_actor("Kestrel", None, r#"{"actor_kind":"pc"}"#)
            .unwrap();
        drop(store);

        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "
            DROP TABLE IF EXISTS co_gms;
            DELETE FROM schema_meta;
            INSERT INTO schema_meta (version) VALUES (15);
            ",
        )
        .unwrap();
        drop(conn);

        let reopened = CampaignStore::open(&path).unwrap();
        let ver: i64 = reopened
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);
        assert!(reopened.list_co_gms().unwrap().is_empty());
        let snap = reopened.load_snapshot().unwrap();
        assert_eq!(snap.metadata.name, "V15 Campaign");
        assert_eq!(snap.tokens.len(), 1);
        assert_eq!(snap.tokens[0].id, tok.id);
        assert_eq!(snap.actors.len(), 1);
        assert_eq!(snap.actors[0].name, "Kestrel");
        assert_eq!(snap.log_entries.len(), 1);

        drop(reopened);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn fog_of_war_persists_migrates_v16_to_v17_and_filters_tokens_targets_initiative() {
        let path = temp_db_path("fog_v17");
        let store = CampaignStore::create(&path, "Sun Vault", DEFAULT_SYSTEM_ID).unwrap();
        let scene_id = store.load_snapshot().unwrap().active_scene_id.unwrap();
        let pc = store
            .create_actor("Kestrel", Some("peer-1"), r#"{"actor_kind":"pc"}"#)
            .unwrap();
        let mon = store
            .create_actor("Cave Stalker", None, r#"{"actor_kind":"monster"}"#)
            .unwrap();
        let pc_tok = store
            .create_token(scene_id, "Kestrel", 10.0, 10.0, 1.0, "#3b82f6")
            .unwrap();
        let mon_tok = store
            .create_token(scene_id, "Cave Stalker", 200.0, 200.0, 1.0, "#ef4444")
            .unwrap();
        let mut pc_tok_linked = pc_tok;
        pc_tok_linked.actor_id = Some(pc.id);
        store.update_token(&pc_tok_linked).unwrap();
        let mut mon_tok_linked = mon_tok;
        mon_tok_linked.actor_id = Some(mon.id);
        store.update_token(&mon_tok_linked).unwrap();

        let fog = SceneFogOfWar {
            enabled: true,
            default_hidden: true,
            ops: vec![
                FogOp {
                    mode: FogMode::Reveal,
                    shape: FogShape::Rect {
                        min_x: 100.0,
                        min_y: 100.0,
                        max_x: 50.0,
                        max_y: 50.0,
                    },
                },
                FogOp {
                    mode: FogMode::Reveal,
                    shape: FogShape::Polygon {
                        points: vec![[0.0, 0.0], [20.0, 0.0], [10.0, 20.0]],
                    },
                },
                FogOp {
                    mode: FogMode::Hide,
                    shape: FogShape::Brush {
                        points: vec![[300.0, 300.0]],
                        radius: 999.0,
                    },
                },
            ],
        };
        let saved = store.update_scene_fog(scene_id, &fog).unwrap();
        assert_eq!(saved.ops.len(), 3);
        drop(store);

        let reopened = CampaignStore::open(&path).unwrap();
        let mut snap = reopened.load_snapshot().unwrap();
        let scene = snap.active_scene().unwrap();
        assert_eq!(scene.fog, saved);

        // Token visibility under fog: PC owned in fog = true, monster in fog = false.
        let pc_t = snap.tokens.iter().find(|t| t.actor_id == Some(pc.id)).unwrap();
        let mon_t = snap.tokens.iter().find(|t| t.actor_id == Some(mon.id)).unwrap();
        assert!(token_visible_to_player(pc_t, &snap.scenes, &snap.actors, "peer-1"));
        assert!(!token_visible_to_player(mon_t, &snap.scenes, &snap.actors, "peer-1"));
        assert!(!compute_public_targets(&snap)
            .iter()
            .any(|t| t.actor_id == mon.id));

        // Initiative hides fogged monster (showing None active_entry_id) while keeping PC.
        snap.initiative = InitiativeState {
            active: true,
            round: 1,
            active_entry_id: Some(2),
            entries: vec![
                InitiativeEntry {
                    id: 1,
                    name: String::from("Kestrel"),
                    actor_id: Some(pc.id),
                    token_id: Some(pc_t.id),
                    initiative: 15,
                    tiebreaker: 2,
                    actor_kind: String::from("pc"),
                    sort_order: 0,
                    hidden_from_players: false,
                },
                InitiativeEntry {
                    id: 2,
                    name: String::from("Cave Stalker"),
                    actor_id: Some(mon.id),
                    token_id: Some(mon_t.id),
                    initiative: 12,
                    tiebreaker: 1,
                    actor_kind: String::from("monster"),
                    sort_order: 1,
                    hidden_from_players: false,
                },
            ],
        };
        let sanitized = snap.initiative.sanitize_for_players_with_fog(
            &snap.tokens,
            &snap.scenes,
            &snap.actors,
            Some(scene_id),
        );
        assert_eq!(sanitized.entries.len(), 1);
        assert_eq!(sanitized.entries[0].name, "Kestrel");
        assert_eq!(sanitized.active_entry_id, None);

        // Revealing monster coordinates makes it visible to players, targeting, and initiative.
        let mut revealed_fog = saved;
        revealed_fog.push_op(FogOp {
            mode: FogMode::Reveal,
            shape: FogShape::Rect {
                min_x: 150.0,
                min_y: 150.0,
                max_x: 250.0,
                max_y: 250.0,
            },
        });
        snap.scenes[0].fog = revealed_fog;
        assert!(token_visible_to_player(mon_t, &snap.scenes, &snap.actors, "peer-1"));
        assert!(compute_public_targets(&snap)
            .iter()
            .any(|t| t.actor_id == mon.id));
        let sanitized_after = snap.initiative.sanitize_for_players_with_fog(
            &snap.tokens,
            &snap.scenes,
            &snap.actors,
            Some(scene_id),
        );
        assert_eq!(sanitized_after.entries.len(), 2);
        assert_eq!(sanitized_after.active_entry_id, Some(2));

        // Manual !visible_to_players always overrides revealed fog.
        let mut manually_hidden = mon_t.clone();
        manually_hidden.visible_to_players = false;
        assert!(!token_visible_to_player(
            &manually_hidden,
            &snap.scenes,
            &snap.actors,
            "peer-1"
        ));

        // Simulate v16 DB (no fog_json column) and confirm migration to v17.
        drop(reopened);
        let path_v16 = temp_db_path("migrate_v16_v17");
        let s16 = CampaignStore::create(&path_v16, "Legacy Crypt", DEFAULT_SYSTEM_ID).unwrap();
        let sid16 = s16.load_snapshot().unwrap().active_scene_id.unwrap();
        let _ = s16.create_token(sid16, "Scout", 5.0, 5.0, 1.0, "#3b82f6").unwrap();
        drop(s16);

        let conn = Connection::open(&path_v16).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE scenes_v16 (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                default_grid_size REAL NOT NULL DEFAULT 64.0,
                default_unit_per_cell REAL NOT NULL DEFAULT 1.0,
                default_unit_label TEXT NOT NULL DEFAULT 'cell',
                camera_center_x REAL,
                camera_center_y REAL,
                camera_zoom REAL
            );
            INSERT INTO scenes_v16 (id, name, default_grid_size, default_unit_per_cell, default_unit_label, camera_center_x, camera_center_y, camera_zoom)
                SELECT id, name, default_grid_size, default_unit_per_cell, default_unit_label, camera_center_x, camera_center_y, camera_zoom FROM scenes;
            PRAGMA foreign_keys = OFF;
            DROP TABLE scenes;
            ALTER TABLE scenes_v16 RENAME TO scenes;
            PRAGMA foreign_keys = ON;
            DELETE FROM schema_meta;
            INSERT INTO schema_meta (version) VALUES (16);
            ",
        )
        .unwrap();
        drop(conn);

        let mig = CampaignStore::open(&path_v16).unwrap();
        let ver: i64 = mig
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);
        let mig_snap = mig.load_snapshot().unwrap();
        assert_eq!(mig_snap.scenes.len(), 1);
        assert!(!mig_snap.scenes[0].fog.enabled);
        assert_eq!(mig_snap.tokens.len(), 1);

        drop(mig);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&path_v16);
    }

    #[test]
    fn persists_scene_overlays_and_migrates_v17_to_v18() {
        let path = temp_db_path("overlays_v18");
        let store = CampaignStore::create(&path, "Overlay Vault", DEFAULT_SYSTEM_ID).unwrap();
        let scene_id = store.load_snapshot().unwrap().active_scene_id.unwrap();

        let overlays = SceneOverlays {
            next_id: 1,
            templates: vec![
                AoeTemplate {
                    id: 0,
                    owner_peer_id: String::from("peer-a"),
                    color: String::from("#4f8cf5"),
                    shape: AoeShape::Circle {
                        origin: [100.0, 120.0],
                        radius: 64.0,
                    },
                },
                AoeTemplate {
                    id: 0,
                    owner_peer_id: String::from("gm"),
                    color: String::from("invalid"),
                    shape: AoeShape::Cone {
                        origin: [0.0, 0.0],
                        target: [128.0, 0.0],
                        angle_deg: 90.0,
                    },
                },
                AoeTemplate {
                    id: 0,
                    owner_peer_id: String::from("peer-b"),
                    color: String::from("#48B884"),
                    shape: AoeShape::Line {
                        origin: [0.0, 0.0],
                        target: [200.0, 0.0],
                        width: 24.0,
                    },
                },
                AoeTemplate {
                    id: 0,
                    owner_peer_id: String::from("gm"),
                    color: String::from("#E56B6F"),
                    shape: AoeShape::Square {
                        min_x: 50.0,
                        min_y: 60.0,
                        max_x: 114.0,
                        max_y: 124.0,
                    },
                },
            ],
            drawings: vec![FreehandStroke {
                id: 0,
                owner_peer_id: String::from("peer-a"),
                color: String::from("#d9824c"),
                width: 99.0,
                points: vec![[0.0, 0.0], [1.0, 0.0], [30.0, 20.0], [f32::NAN, 0.0], [60.0, 20.0]],
            }],
        };

        let saved = store.update_scene_overlays(scene_id, &overlays).unwrap();
        assert_eq!(saved.templates.len(), 4);
        assert_eq!(saved.drawings.len(), 1);
        assert_eq!(saved.templates[1].color, "#D4A34F");
        assert_eq!(saved.drawings[0].width, crate::overlays::MAX_STROKE_WIDTH);
        drop(store);

        let reopened = CampaignStore::open(&path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        assert_eq!(snap.scenes[0].overlays, saved);
        assert!(snap.scenes[0].overlays.next_id > 5);
        drop(reopened);

        // Simulate a schema v17 DB (no overlays_json column) and verify v17 -> v18 migration.
        let path_v17 = temp_db_path("migrate_v17_v18");
        let s17 = CampaignStore::create(&path_v17, "Legacy v17", DEFAULT_SYSTEM_ID).unwrap();
        let sid17 = s17.load_snapshot().unwrap().active_scene_id.unwrap();
        let mut fog = SceneFogOfWar::default();
        fog.enabled = true;
        s17.update_scene_fog(sid17, &fog).unwrap();
        s17.create_token(sid17, "Warden", 10.0, 20.0, 1.0, "#3b82f6").unwrap();
        s17.grant_co_gm("peer-co", "Co").unwrap();
        drop(s17);

        let conn = Connection::open(&path_v17).unwrap();
        conn.execute_batch(
            "
            CREATE TABLE scenes_v17 (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                default_grid_size REAL NOT NULL DEFAULT 64.0,
                default_unit_per_cell REAL NOT NULL DEFAULT 1.0,
                default_unit_label TEXT NOT NULL DEFAULT 'cell',
                camera_center_x REAL,
                camera_center_y REAL,
                camera_zoom REAL,
                fog_json TEXT NOT NULL DEFAULT ''
            );
            INSERT INTO scenes_v17 (id, name, default_grid_size, default_unit_per_cell, default_unit_label, camera_center_x, camera_center_y, camera_zoom, fog_json)
                SELECT id, name, default_grid_size, default_unit_per_cell, default_unit_label, camera_center_x, camera_center_y, camera_zoom, fog_json FROM scenes;
            PRAGMA foreign_keys = OFF;
            DROP TABLE scenes;
            ALTER TABLE scenes_v17 RENAME TO scenes;
            PRAGMA foreign_keys = ON;
            DELETE FROM schema_meta;
            INSERT INTO schema_meta (version) VALUES (17);
            ",
        )
        .unwrap();
        drop(conn);

        let mig = CampaignStore::open(&path_v17).unwrap();
        let ver: i64 = mig
            .conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, SCHEMA_VERSION);
        let mig_snap = mig.load_snapshot().unwrap();
        assert!(mig_snap.scenes[0].fog.enabled);
        assert!(mig_snap.scenes[0].overlays.is_empty());
        assert_eq!(mig_snap.tokens.len(), 1);
        assert_eq!(mig.list_co_gms().unwrap().len(), 1);
        drop(mig);

        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&path_v17);
    }
}
