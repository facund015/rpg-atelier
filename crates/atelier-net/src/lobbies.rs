use crate::cache::LruDiskCache;
use atelier_core::campaign::{ActorRecord, SystemConfigRecord};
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
pub struct CachedPlayerActor {
    pub actor_id: i64,
    pub owner_peer_id: String,
    pub base_rev: i64,
    pub base_name: String,
    pub base_sheet_json: String,
    pub draft_name: String,
    pub draft_sheet_json: String,
    #[serde(default)]
    pub dirty: bool,
    pub updated_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedLobby {
    pub lobby_id: String,
    pub campaign_name: String,
    pub last_nickname: String,
    pub last_joined_at: u64,
    #[serde(default)]
    pub system_id: String,
    #[serde(default)]
    pub system_config: Option<SystemConfigRecord>,
    #[serde(default)]
    pub cached_actors: Vec<CachedPlayerActor>,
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
        let previous = self.entries.iter().find(|e| e.lobby_id == lobby_id).cloned();
        let entry = SavedLobby {
            lobby_id: lobby_id.clone(),
            campaign_name: campaign_name.into(),
            last_nickname: last_nickname.into(),
            last_joined_at,
            system_id: previous
                .as_ref()
                .map(|p| p.system_id.clone())
                .unwrap_or_default(),
            system_config: previous.as_ref().and_then(|p| p.system_config.clone()),
            cached_actors: previous.map(|p| p.cached_actors).unwrap_or_default(),
        };
        self.entries.retain(|e| e.lobby_id != lobby_id);
        self.entries.insert(0, entry);
        sort_entries(&mut self.entries);
        self.save()
    }

    pub fn cache_session_state(
        &mut self,
        lobby_id: &str,
        owner_peer_id: &str,
        system_id: &str,
        system_config: Option<SystemConfigRecord>,
        actors: &[ActorRecord],
        now: u64,
    ) -> Result<Vec<CachedPlayerActor>, LobbyStoreError> {
        let Some(lobby) = self.entries.iter_mut().find(|e| e.lobby_id == lobby_id) else {
            return Ok(Vec::new());
        };
        lobby.system_id = system_id.to_string();
        lobby.system_config = system_config;

        let owned: Vec<&ActorRecord> = actors
            .iter()
            .filter(|a| a.owner_peer_id.as_deref() == Some(owner_peer_id))
            .collect();

        lobby.cached_actors.retain(|c| {
            c.owner_peer_id != owner_peer_id || owned.iter().any(|a| a.id == c.actor_id)
        });

        let mut pending_dirty = Vec::new();
        for actor in owned {
            if let Some(existing) = lobby
                .cached_actors
                .iter_mut()
                .find(|c| c.actor_id == actor.id && c.owner_peer_id == owner_peer_id)
            {
                if existing.dirty {
                    pending_dirty.push(existing.clone());
                } else {
                    existing.base_rev = actor.rev;
                    existing.base_name = actor.name.clone();
                    existing.base_sheet_json = actor.sheet_json.clone();
                    existing.draft_name = actor.name.clone();
                    existing.draft_sheet_json = actor.sheet_json.clone();
                    existing.updated_at = now;
                }
            } else {
                lobby.cached_actors.push(CachedPlayerActor {
                    actor_id: actor.id,
                    owner_peer_id: owner_peer_id.to_string(),
                    base_rev: actor.rev,
                    base_name: actor.name.clone(),
                    base_sheet_json: actor.sheet_json.clone(),
                    draft_name: actor.name.clone(),
                    draft_sheet_json: actor.sheet_json.clone(),
                    dirty: false,
                    updated_at: now,
                });
            }
        }

        self.save()?;
        Ok(pending_dirty)
    }

    pub fn sync_actor_from_host(
        &mut self,
        lobby_id: &str,
        owner_peer_id: &str,
        actor: &ActorRecord,
        now: u64,
    ) -> Result<(), LobbyStoreError> {
        let Some(lobby) = self.entries.iter_mut().find(|e| e.lobby_id == lobby_id) else {
            return Ok(());
        };
        if actor.owner_peer_id.as_deref() == Some(owner_peer_id) {
            if let Some(existing) = lobby
                .cached_actors
                .iter_mut()
                .find(|c| c.actor_id == actor.id && c.owner_peer_id == owner_peer_id)
            {
                existing.base_rev = actor.rev;
                existing.base_name = actor.name.clone();
                existing.base_sheet_json = actor.sheet_json.clone();
                existing.draft_name = actor.name.clone();
                existing.draft_sheet_json = actor.sheet_json.clone();
                existing.dirty = false;
                existing.updated_at = now;
            } else {
                lobby.cached_actors.push(CachedPlayerActor {
                    actor_id: actor.id,
                    owner_peer_id: owner_peer_id.to_string(),
                    base_rev: actor.rev,
                    base_name: actor.name.clone(),
                    base_sheet_json: actor.sheet_json.clone(),
                    draft_name: actor.name.clone(),
                    draft_sheet_json: actor.sheet_json.clone(),
                    dirty: false,
                    updated_at: now,
                });
            }
        } else {
            lobby
                .cached_actors
                .retain(|c| !(c.actor_id == actor.id && c.owner_peer_id == owner_peer_id));
        }
        self.save()
    }

    pub fn remove_cached_actor(
        &mut self,
        lobby_id: &str,
        owner_peer_id: &str,
        actor_id: i64,
    ) -> Result<(), LobbyStoreError> {
        let Some(lobby) = self.entries.iter_mut().find(|e| e.lobby_id == lobby_id) else {
            return Ok(());
        };
        let before = lobby.cached_actors.len();
        lobby
            .cached_actors
            .retain(|c| !(c.actor_id == actor_id && c.owner_peer_id == owner_peer_id));
        if lobby.cached_actors.len() != before {
            self.save()?;
        }
        Ok(())
    }

    pub fn update_actor_draft(
        &mut self,
        lobby_id: &str,
        owner_peer_id: &str,
        actor_id: i64,
        draft_name: &str,
        draft_sheet_json: &str,
        now: u64,
    ) -> Result<bool, LobbyStoreError> {
        let Some(lobby) = self.entries.iter_mut().find(|e| e.lobby_id == lobby_id) else {
            return Ok(false);
        };
        let Some(cached) = lobby
            .cached_actors
            .iter_mut()
            .find(|c| c.actor_id == actor_id && c.owner_peer_id == owner_peer_id)
        else {
            return Ok(false);
        };
        if !draft_name.trim().is_empty() {
            cached.draft_name = draft_name.to_string();
        }
        cached.draft_sheet_json = draft_sheet_json.to_string();
        cached.dirty =
            cached.draft_name != cached.base_name || cached.draft_sheet_json != cached.base_sheet_json;
        cached.updated_at = now;
        let is_dirty = cached.dirty;
        self.save()?;
        Ok(is_dirty)
    }

    pub fn discard_actor_draft(
        &mut self,
        lobby_id: &str,
        owner_peer_id: &str,
        actor_id: i64,
        now: u64,
    ) -> Result<bool, LobbyStoreError> {
        let Some(lobby) = self.entries.iter_mut().find(|e| e.lobby_id == lobby_id) else {
            return Ok(false);
        };
        let Some(cached) = lobby
            .cached_actors
            .iter_mut()
            .find(|c| c.actor_id == actor_id && c.owner_peer_id == owner_peer_id)
        else {
            return Ok(false);
        };
        cached.draft_name = cached.base_name.clone();
        cached.draft_sheet_json = cached.base_sheet_json.clone();
        cached.dirty = false;
        cached.updated_at = now;
        self.save()?;
        Ok(true)
    }

    pub fn actors_for_peer(&self, lobby_id: &str, owner_peer_id: &str) -> Vec<CachedPlayerActor> {
        self.entries
            .iter()
            .find(|e| e.lobby_id == lobby_id)
            .map(|lobby| {
                lobby
                    .cached_actors
                    .iter()
                    .filter(|c| c.owner_peer_id == owner_peer_id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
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
            .upsert("lobby_alpha", "Northern Keep", "Aria", 100)
            .unwrap();
        store
            .upsert("lobby_beta", "Iron Crypt", "Bram", 200)
            .unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.list()[0].lobby_id, "lobby_beta");
        assert_eq!(store.list()[1].lobby_id, "lobby_alpha");

        // Rejoining lobby_alpha updates metadata in-place without creating a duplicate.
        store
            .upsert("lobby_alpha", "Northern Keep (Ch. 2)", "Aria V2", 300)
            .unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.list()[0].lobby_id, "lobby_alpha");
        assert_eq!(store.list()[0].campaign_name, "Northern Keep (Ch. 2)");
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

    #[test]
    fn caches_owned_actors_tracks_offline_drafts_and_discards_cleanly() {
        let path = temp_store_path();
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }

        let mut store = SavedLobbiesStore::open(&path).unwrap();
        store
            .upsert("lobby_one", "Frontier", "Aria", 100)
            .unwrap();

        let owned = ActorRecord {
            id: 1,
            name: String::from("Aria"),
            owner_peer_id: Some(String::from("peer_a")),
            owner_name: None,
            sheet_json: String::from(r#"{"hp":12}"#),
            rev: 2,
            vault_linked: false,
            created_at: 10,
            updated_at: 20,
        };
        let shared = ActorRecord {
            id: 2,
            name: String::from("Shared Wagon"),
            owner_peer_id: Some(atelier_core::campaign::EVERYONE_OWNER_ID.to_string()),
            owner_name: None,
            sheet_json: String::from(r#"{"hp":30}"#),
            rev: 1,
            vault_linked: false,
            created_at: 10,
            updated_at: 20,
        };
        let other = ActorRecord {
            id: 3,
            name: String::from("Other PC"),
            owner_peer_id: Some(String::from("peer_b")),
            owner_name: None,
            sheet_json: String::from(r#"{"hp":18}"#),
            rev: 1,
            vault_linked: false,
            created_at: 10,
            updated_at: 20,
        };

        let initial_dirty = store
            .cache_session_state(
                "lobby_one",
                "peer_a",
                "dnd5e",
                None,
                &[owned.clone(), shared, other],
                150,
            )
            .unwrap();
        assert!(initial_dirty.is_empty());

        // Strictly owned actors only (shared `*` and peer_b actors are excluded).
        let cached = store.actors_for_peer("lobby_one", "peer_a");
        assert_eq!(cached.len(), 1);
        assert_eq!(cached[0].actor_id, 1);
        assert_eq!(cached[0].base_rev, 2);
        assert!(!cached[0].dirty);

        // Editing offline marks dirty and persists across reopen.
        let is_dirty = store
            .update_actor_draft("lobby_one", "peer_a", 1, "Aria II", r#"{"hp":18}"#, 200)
            .unwrap();
        assert!(is_dirty);

        let mut reopened = SavedLobbiesStore::open(&path).unwrap();
        let reopened_cached = reopened.actors_for_peer("lobby_one", "peer_a");
        assert!(reopened_cached[0].dirty);
        assert_eq!(reopened_cached[0].draft_name, "Aria II");

        // Reconnect cache sync preserves local dirty edits and returns them for upload.
        let mut server_newer = owned.clone();
        server_newer.rev = 3;
        server_newer.sheet_json = String::from(r#"{"hp":10}"#);
        let to_submit = reopened
            .cache_session_state("lobby_one", "peer_a", "dnd5e", None, &[server_newer], 250)
            .unwrap();
        assert_eq!(to_submit.len(), 1);
        assert_eq!(to_submit[0].base_rev, 2);
        assert_eq!(to_submit[0].draft_name, "Aria II");

        // Discarding restores base state and clears dirty flag.
        assert!(reopened
            .discard_actor_draft("lobby_one", "peer_a", 1, 260)
            .unwrap());
        let after_discard = reopened.actors_for_peer("lobby_one", "peer_a");
        assert!(!after_discard[0].dirty);
        assert_eq!(after_discard[0].draft_name, "Aria");
        assert_eq!(after_discard[0].draft_sheet_json, r#"{"hp":12}"#);

        // Host broadcast syncs canonical revision cleanly.
        let mut synced = owned;
        synced.rev = 4;
        synced.sheet_json = String::from(r#"{"hp":20}"#);
        reopened
            .sync_actor_from_host("lobby_one", "peer_a", &synced, 300)
            .unwrap();
        let after_host = reopened.actors_for_peer("lobby_one", "peer_a");
        assert_eq!(after_host[0].base_rev, 4);
        assert_eq!(after_host[0].draft_sheet_json, r#"{"hp":20}"#);
        assert!(!after_host[0].dirty);

        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }
}
