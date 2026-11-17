use crate::assets::PreparedImage;
use crate::grid::GridKind;
use crate::system_pack::DEFAULT_SYSTEM_ID;
use rand::RngCore;
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

const SCHEMA_VERSION: i64 = 4;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("campaign name must not be blank")]
    BlankCampaignName,
    #[error("token label must not be blank")]
    BlankTokenLabel,
    #[error("character name must not be blank")]
    BlankActorName,
    #[error("campaign file does not exist: {0}")]
    FileNotFound(String),
    #[error("invalid or incompatible campaign database: {0}")]
    InvalidDatabase(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

fn default_system_id() -> String {
    DEFAULT_SYSTEM_ID.to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignMetadata {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    #[serde(default = "default_system_id")]
    pub system_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneRecord {
    pub id: i64,
    pub name: String,
    pub grid_kind: GridKind,
    pub grid_size: f32,
    pub grid_offset_x: f32,
    pub grid_offset_y: f32,
    pub unit_per_cell: f32,
    pub unit_label: String,
    pub map_asset_hash: Option<String>,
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorRecord {
    pub id: i64,
    pub name: String,
    pub owner_peer_id: Option<String>,
    pub sheet_json: String,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignSnapshot {
    pub metadata: CampaignMetadata,
    pub scenes: Vec<SceneRecord>,
    pub tokens: Vec<TokenRecord>,
    pub log_entries: Vec<LogEntry>,
    #[serde(default)]
    pub actors: Vec<ActorRecord>,
}

#[derive(Debug)]
pub struct CampaignStore {
    conn: Connection,
}

impl CampaignStore {
    /// Creates a new schema v4 campaign database at `path` with the given `name`.
    pub fn create(path: impl AsRef<Path>, name: &str) -> Result<Self, StorageError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankCampaignName);
        }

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
                system_id TEXT NOT NULL DEFAULT 'dnd5e'
            );
            CREATE TABLE IF NOT EXISTS assets (
                hash TEXT PRIMARY KEY,
                mime TEXT NOT NULL,
                width INTEGER NOT NULL,
                height INTEGER NOT NULL,
                data BLOB NOT NULL
            );
            CREATE TABLE IF NOT EXISTS scenes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0,
                grid_offset_x REAL NOT NULL DEFAULT 0.0,
                grid_offset_y REAL NOT NULL DEFAULT 0.0,
                unit_per_cell REAL NOT NULL DEFAULT 5.0,
                unit_label TEXT NOT NULL DEFAULT 'ft',
                map_asset_hash TEXT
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
                FOREIGN KEY (scene_id) REFERENCES scenes(id)
            );
            CREATE TABLE IF NOT EXISTS actors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                owner_peer_id TEXT,
                sheet_json TEXT NOT NULL,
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
            ",
        )?;

        let now = unix_timestamp();
        let secret_key = generate_secret_key();
        conn.execute("DELETE FROM schema_meta", [])?;
        conn.execute(
            "INSERT INTO schema_meta (version) VALUES (?1)",
            params![SCHEMA_VERSION],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO campaigns (id, name, created_at, host_secret_key, system_id) VALUES (1, ?1, ?2, ?3, ?4)",
            params![trimmed, now, secret_key.as_slice(), DEFAULT_SYSTEM_ID],
        )?;

        let scene_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM scenes", [], |r| r.get(0))?;
        if scene_count == 0 {
            conn.execute(
                "INSERT INTO scenes (name, grid_kind, grid_size) VALUES ('Default Scene', 'square', 64.0)",
                [],
            )?;
        }

        Ok(Self { conn })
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

        Ok(Self { conn })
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

    pub fn load_snapshot(&self) -> Result<CampaignSnapshot, StorageError> {
        let metadata = self.conn.query_row(
            "SELECT id, name, created_at, system_id FROM campaigns WHERE id = 1",
            [],
            |r| {
                Ok(CampaignMetadata {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    created_at: r.get(2)?,
                    system_id: r.get(3)?,
                })
            },
        )?;

        let mut scene_stmt = self.conn.prepare(
            "SELECT id, name, grid_kind, grid_size, grid_offset_x, grid_offset_y, unit_per_cell, unit_label, map_asset_hash FROM scenes ORDER BY id ASC",
        )?;
        let scenes = scene_stmt
            .query_map([], |r| {
                let kind_raw: String = r.get(2)?;
                Ok(SceneRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    grid_kind: kind_raw.parse().unwrap_or(GridKind::Square),
                    grid_size: r.get(3)?,
                    grid_offset_x: r.get(4)?,
                    grid_offset_y: r.get(5)?,
                    unit_per_cell: r.get(6)?,
                    unit_label: r.get(7)?,
                    map_asset_hash: r.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut token_stmt = self.conn.prepare(
            "SELECT id, scene_id, label, x, y, size, color, actor_id FROM tokens ORDER BY id ASC",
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
            "SELECT id, name, owner_peer_id, sheet_json, created_at, updated_at FROM actors ORDER BY id ASC",
        )?;
        let actors = actor_stmt
            .query_map([], |r| {
                Ok(ActorRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    owner_peer_id: r.get(2)?,
                    sheet_json: r.get(3)?,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        Ok(CampaignSnapshot {
            metadata,
            scenes,
            tokens,
            log_entries,
            actors,
        })
    }

    pub fn store_asset(&self, image: &PreparedImage) -> Result<String, StorageError> {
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

    pub fn update_scene(&self, scene: &SceneRecord) -> Result<(), StorageError> {
        self.conn.execute(
            "UPDATE scenes SET name = ?1, grid_kind = ?2, grid_size = ?3, grid_offset_x = ?4, grid_offset_y = ?5, unit_per_cell = ?6, unit_label = ?7, map_asset_hash = ?8 WHERE id = ?9",
            params![
                scene.name,
                scene.grid_kind.as_str(),
                scene.grid_size.max(8.0),
                scene.grid_offset_x,
                scene.grid_offset_y,
                scene.unit_per_cell.max(0.1),
                scene.unit_label,
                scene.map_asset_hash,
                scene.id
            ],
        )?;
        Ok(())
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
        let clamped_size = size.max(0.25);
        self.conn.execute(
            "INSERT INTO tokens (scene_id, label, x, y, size, color, actor_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL)",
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
            "UPDATE tokens SET label = ?1, x = ?2, y = ?3, size = ?4, color = ?5, actor_id = ?6 WHERE id = ?7",
            params![
                trimmed,
                token.x,
                token.y,
                token.size.max(0.25),
                token.color,
                token.actor_id,
                token.id
            ],
        )?;
        Ok(())
    }

    pub fn delete_token(&self, token_id: i64) -> Result<(), StorageError> {
        self.conn
            .execute("DELETE FROM tokens WHERE id = ?1", params![token_id])?;
        Ok(())
    }

    pub fn create_actor(
        &self,
        name: &str,
        owner_peer_id: Option<&str>,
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
        let now = unix_timestamp();
        self.conn.execute(
            "INSERT INTO actors (name, owner_peer_id, sheet_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![trimmed, clean_owner, sheet_json, now, now],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(ActorRecord {
            id,
            name: trimmed.to_string(),
            owner_peer_id: clean_owner,
            sheet_json: sheet_json.to_string(),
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
        let now = unix_timestamp();
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE actors SET name = ?1, owner_peer_id = ?2, sheet_json = ?3, updated_at = ?4 WHERE id = ?5",
            params![trimmed, clean_owner, actor.sheet_json, now, actor.id],
        )?;
        tx.execute(
            "UPDATE tokens SET label = ?1 WHERE actor_id = ?2",
            params![trimmed, actor.id],
        )?;
        tx.commit()?;
        Ok(ActorRecord {
            id: actor.id,
            name: trimmed.to_string(),
            owner_peer_id: clean_owner,
            sheet_json: actor.sheet_json.clone(),
            created_at: actor.created_at,
            updated_at: now,
        })
    }

    pub fn delete_actor(&self, actor_id: i64) -> Result<(), StorageError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE tokens SET actor_id = NULL WHERE actor_id = ?1",
            params![actor_id],
        )?;
        tx.execute("DELETE FROM actors WHERE id = ?1", params![actor_id])?;
        tx.commit()?;
        Ok(())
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
        let store = CampaignStore::create(&path, "Curse of Strahd").unwrap();
        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.metadata.name, "Curse of Strahd");
        assert_eq!(snap.scenes.len(), 1);
        assert_eq!(snap.scenes[0].grid_kind, GridKind::Square);
        assert!(snap.tokens.is_empty());
        assert!(snap.log_entries.is_empty());
        drop(store);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rejects_blank_campaign_name_without_creating_file() {
        let path = temp_db_path("blank");
        let err = CampaignStore::create(&path, "   ").unwrap_err();
        assert!(matches!(err, StorageError::BlankCampaignName));
        assert!(!path.exists());
    }

    #[test]
    fn persists_log_entries_across_reopen() {
        let path = temp_db_path("reopen");
        {
            let store = CampaignStore::create(&path, "Cortex Prime Tales").unwrap();
            store
                .append_log("roll", "GM", "2d20kh1+5 => [18, 4] + 5 = 23")
                .unwrap();
        }

        let reopened = CampaignStore::open(&path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        assert_eq!(snap.metadata.name, "Cortex Prime Tales");
        assert_eq!(snap.log_entries.len(), 1);
        assert_eq!(snap.log_entries[0].kind, "roll");
        assert_eq!(snap.log_entries[0].actor, "GM");
        assert_eq!(
            snap.log_entries[0].content,
            "2d20kh1+5 => [18, 4] + 5 = 23"
        );
        drop(reopened);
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
        assert_eq!(snap.scenes[0].grid_kind, GridKind::Hex);
        assert!((snap.scenes[0].unit_per_cell - 5.0).abs() < 1e-4);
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
            let store = CampaignStore::create(&path, "Map Test").unwrap();
            let h1 = store.store_asset(&img).unwrap();
            let h2 = store.store_asset(&img).unwrap();
            assert_eq!(h1, h2);
            let asset_count: i64 = store
                .conn
                .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
                .unwrap();
            assert_eq!(asset_count, 1);

            let mut scene = store.load_snapshot().unwrap().scenes.remove(0);
            scene.grid_kind = GridKind::Hex;
            scene.grid_size = 72.0;
            scene.grid_offset_x = 12.0;
            scene.grid_offset_y = -8.0;
            scene.map_asset_hash = Some(h1.clone());
            store.update_scene(&scene).unwrap();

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
        assert_eq!(snap.scenes[0].grid_kind, GridKind::Hex);
        assert!((snap.scenes[0].grid_size - 72.0).abs() < 1e-4);
        assert_eq!(snap.scenes[0].map_asset_hash.as_deref(), Some(img.hash.as_str()));
        assert!(reopened.load_asset(&img.hash).unwrap().is_some());
        assert_eq!(snap.tokens.len(), 1);
        assert_eq!(snap.tokens[0].label, "Hero Prime");
        assert!((snap.tokens[0].x - 128.0).abs() < 1e-4);
        assert!((snap.tokens[0].size - 2.0).abs() < 1e-4);
        drop(reopened);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn persists_host_secret_key_across_reopen_without_exposing_in_snapshot() {
        let path = temp_db_path("host_key");
        let key1 = {
            let store = CampaignStore::create(&path, "Keyed Table").unwrap();
            let k = store.host_secret_key().unwrap();
            assert_ne!(k, [0u8; 32]);
            let snap = store.load_snapshot().unwrap();
            assert_eq!(snap.metadata.name, "Keyed Table");
            k
        };

        let reopened = CampaignStore::open(&path).unwrap();
        let key2 = reopened.host_secret_key().unwrap();
        assert_eq!(key1, key2);
        drop(reopened);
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
        drop(reopened);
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
        drop(reopened);
        let _ = fs::remove_file(&path);
    }
}
