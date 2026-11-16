use rusqlite::{params, Connection, OpenFlags};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("campaign name must not be blank")]
    BlankCampaignName,
    #[error("campaign file does not exist: {0}")]
    FileNotFound(String),
    #[error("invalid or incompatible campaign database: {0}")]
    InvalidDatabase(String),
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignMetadata {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneRecord {
    pub id: i64,
    pub name: String,
    pub grid_kind: String,
    pub grid_size: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TokenRecord {
    pub id: i64,
    pub scene_id: i64,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub id: i64,
    pub kind: String,
    pub actor: String,
    pub content: String,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct CampaignSnapshot {
    pub metadata: CampaignMetadata,
    pub scenes: Vec<SceneRecord>,
    pub tokens: Vec<TokenRecord>,
    pub log_entries: Vec<LogEntry>,
}

#[derive(Debug)]
pub struct CampaignStore {
    conn: Connection,
}

impl CampaignStore {
    /// Creates a new campaign database at `path` with the given `name`.
    pub fn create(path: impl AsRef<Path>, name: &str) -> Result<Self, StorageError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::BlankCampaignName);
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
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS scenes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                grid_kind TEXT NOT NULL DEFAULT 'square',
                grid_size REAL NOT NULL DEFAULT 64.0
            );
            CREATE TABLE IF NOT EXISTS tokens (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                scene_id INTEGER NOT NULL,
                label TEXT NOT NULL,
                x REAL NOT NULL DEFAULT 0.0,
                y REAL NOT NULL DEFAULT 0.0,
                size REAL NOT NULL DEFAULT 1.0,
                FOREIGN KEY (scene_id) REFERENCES scenes(id)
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
        conn.execute("DELETE FROM schema_meta", [])?;
        conn.execute(
            "INSERT INTO schema_meta (version) VALUES (?1)",
            params![SCHEMA_VERSION],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO campaigns (id, name, created_at) VALUES (1, ?1, ?2)",
            params![trimmed, now],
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

    /// Opens an existing campaign database without creating or modifying invalid files.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path_ref = path.as_ref();
        if !path_ref.exists() {
            return Err(StorageError::FileNotFound(
                path_ref.display().to_string(),
            ));
        }

        // Open read-only first to validate schema without touching the file on disk.
        let ro_conn = Connection::open_with_flags(
            path_ref,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| StorageError::InvalidDatabase(e.to_string()))?;

        let version: i64 = ro_conn
            .query_row("SELECT version FROM schema_meta LIMIT 1", [], |r| r.get(0))
            .map_err(|e| StorageError::InvalidDatabase(e.to_string()))?;
        if version != SCHEMA_VERSION {
            return Err(StorageError::InvalidDatabase(format!(
                "unsupported schema version {version} (expected {SCHEMA_VERSION})"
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

        let conn = Connection::open_with_flags(
            path_ref,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| StorageError::InvalidDatabase(e.to_string()))?;

        Ok(Self { conn })
    }

    pub fn load_snapshot(&self) -> Result<CampaignSnapshot, StorageError> {
        let metadata = self.conn.query_row(
            "SELECT id, name, created_at FROM campaigns WHERE id = 1",
            [],
            |r| {
                Ok(CampaignMetadata {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    created_at: r.get(2)?,
                })
            },
        )?;

        let mut scene_stmt = self
            .conn
            .prepare("SELECT id, name, grid_kind, grid_size FROM scenes ORDER BY id ASC")?;
        let scenes = scene_stmt
            .query_map([], |r| {
                Ok(SceneRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    grid_kind: r.get(2)?,
                    grid_size: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut token_stmt = self.conn.prepare(
            "SELECT id, scene_id, label, x, y, size FROM tokens ORDER BY id ASC",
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

        Ok(CampaignSnapshot {
            metadata,
            scenes,
            tokens,
            log_entries,
        })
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

fn unix_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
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

    #[test]
    fn creates_and_loads_valid_campaign() {
        let path = temp_db_path("create");
        let store = CampaignStore::create(&path, "Curse of Strahd").unwrap();
        let snap = store.load_snapshot().unwrap();
        assert_eq!(snap.metadata.name, "Curse of Strahd");
        assert_eq!(snap.scenes.len(), 1);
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
}
