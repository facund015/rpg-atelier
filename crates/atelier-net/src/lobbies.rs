use crate::cache::LruDiskCache;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LobbyStoreError {
    #[error("lobby store io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("lobby store serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedLobby {
    pub lobby_id: String,
    pub campaign_name: String,
    pub last_nickname: String,
    pub last_joined_at: u64,
}

#[derive(Debug)]
pub struct SavedLobbiesStore {
    path: PathBuf,
    entries: Vec<SavedLobby>,
}

impl SavedLobbiesStore {
    /// Returns the default user-local JSON path sibling to the asset cache directory.
    pub fn default_path() -> PathBuf {
        let base = LruDiskCache::default_cache_dir()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(std::env::temp_dir);
        base.join("saved_lobbies.json")
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, LobbyStoreError> {
        let path = path.as_ref().to_path_buf();
        let mut entries: Vec<SavedLobby> = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(LobbyStoreError::Io(err)),
        };
        sort_entries(&mut entries);
        Ok(Self { path, entries })
    }

    pub fn list(&self) -> &[SavedLobby] {
        &self.entries
    }

    pub fn upsert(
        &mut self,
        lobby_id: impl Into<String>,
        campaign_name: impl Into<String>,
        last_nickname: impl Into<String>,
        last_joined_at: u64,
    ) -> Result<(), LobbyStoreError> {
        let lobby_id = lobby_id.into().trim().to_string();
        if lobby_id.is_empty() {
            return Ok(());
        }
        let entry = SavedLobby {
            lobby_id: lobby_id.clone(),
            campaign_name: campaign_name.into(),
            last_nickname: last_nickname.into(),
            last_joined_at,
        };
        self.entries.retain(|e| e.lobby_id != lobby_id);
        self.entries.insert(0, entry);
        sort_entries(&mut self.entries);
        self.save()
    }

    pub fn remove(&mut self, lobby_id: &str) -> Result<bool, LobbyStoreError> {
        let before = self.entries.len();
        self.entries.retain(|e| e.lobby_id != lobby_id);
        if self.entries.len() == before {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    fn save(&self) -> Result<(), LobbyStoreError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(&self.entries)?;
        fs::write(&self.path, json)?;
        Ok(())
    }
}

fn sort_entries(entries: &mut [SavedLobby]) {
    entries.sort_by_key(|a| std::cmp::Reverse(a.last_joined_at));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static STORE_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_store_path() -> PathBuf {
        let n = STORE_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!("rpg_atelier_lobbies_test_{}_{n}", std::process::id()))
            .join("saved_lobbies.json")
    }

    #[test]
    fn saves_deduplicates_orders_and_removes_lobbies() {
        let path = temp_store_path();
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }

        let mut store = SavedLobbiesStore::open(&path).unwrap();
        assert!(store.list().is_empty());

        store
            .upsert("lobby_alpha", "Curse of Strahd", "Aria", 100)
            .unwrap();
        store
            .upsert("lobby_beta", "Abomination Vaults", "Bram", 200)
            .unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.list()[0].lobby_id, "lobby_beta");
        assert_eq!(store.list()[1].lobby_id, "lobby_alpha");

        // Rejoining lobby_alpha updates metadata in-place without creating a duplicate.
        store
            .upsert("lobby_alpha", "Curse of Strahd (Ch. 2)", "Aria V2", 300)
            .unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.list()[0].lobby_id, "lobby_alpha");
        assert_eq!(store.list()[0].campaign_name, "Curse of Strahd (Ch. 2)");
        assert_eq!(store.list()[0].last_nickname, "Aria V2");

        // Reopen from disk and confirm persistence and ordering.
        let mut reopened = SavedLobbiesStore::open(&path).unwrap();
        assert_eq!(reopened.list().len(), 2);
        assert_eq!(reopened.list()[0].lobby_id, "lobby_alpha");
        assert_eq!(reopened.list()[1].lobby_id, "lobby_beta");

        assert!(reopened.remove("lobby_alpha").unwrap());
        assert!(!reopened.remove("lobby_alpha").unwrap());
        assert_eq!(reopened.list().len(), 1);
        assert_eq!(reopened.list()[0].lobby_id, "lobby_beta");

        let reopened_after_remove = SavedLobbiesStore::open(&path).unwrap();
        assert_eq!(reopened_after_remove.list().len(), 1);
        assert_eq!(reopened_after_remove.list()[0].lobby_id, "lobby_beta");

        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }
}
