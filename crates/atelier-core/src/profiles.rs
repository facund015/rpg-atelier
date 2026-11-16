use crate::campaigns::SavedCampaignsStore;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const DEFAULT_PROFILE_COLOR: &str = "#3b82f6";

pub const PROFILE_COLOR_SWATCHES: [(&str, &str); 5] = [
    ("#3b82f6", "Sapphire"),
    ("#22c55e", "Emerald"),
    ("#d4a359", "Brass"),
    ("#ef4444", "Crimson"),
    ("#a855f7", "Amethyst"),
];

#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("profile store io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("profile store serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("profile display name must not be blank")]
    BlankDisplayName,
    #[error("profile '{0}' was not found")]
    NotFound(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserProfile {
    pub id: String,
    pub display_name: String,
    pub accent_color: String,
    pub secret_key: [u8; 32],
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredProfiles {
    active_profile_id: String,
    profiles: Vec<UserProfile>,
}

/// Local multi-profile store persisting display preferences and P2P client identity keys.
#[derive(Debug)]
pub struct UserProfilesStore {
    path: PathBuf,
    active_profile_id: String,
    profiles: Vec<UserProfile>,
}

impl UserProfilesStore {
    /// Returns the default user-local JSON path inside the RPG Atelier data directory.
    pub fn default_path() -> PathBuf {
        SavedCampaignsStore::default_data_dir().join("user_profiles.json")
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, ProfileError> {
        let path = path.as_ref().to_path_buf();
        let stored: Option<StoredProfiles> = match fs::read(&path) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes)?),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => return Err(ProfileError::Io(err)),
        };

        let mut store = match stored {
            Some(data) => Self {
                path,
                active_profile_id: data.active_profile_id,
                profiles: data.profiles,
            },
            None => Self {
                path,
                active_profile_id: String::new(),
                profiles: Vec::new(),
            },
        };

        let mut dirty = false;
        if store.profiles.is_empty() {
            let now = unix_now_seconds();
            let default_profile = make_profile("Player", DEFAULT_PROFILE_COLOR, now);
            store.active_profile_id = default_profile.id.clone();
            store.profiles.push(default_profile);
            dirty = true;
        } else if !store
            .profiles
            .iter()
            .any(|p| p.id == store.active_profile_id)
        {
            store.active_profile_id = store.profiles[0].id.clone();
            dirty = true;
        }

        if dirty {
            store.save()?;
        }

        Ok(store)
    }

    pub fn active(&self) -> &UserProfile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    pub fn list(&self) -> &[UserProfile] {
        &self.profiles
    }

    pub fn create(
        &mut self,
        display_name: &str,
        accent_color: &str,
        now: u64,
    ) -> Result<&UserProfile, ProfileError> {
        let clean_name = validate_display_name(display_name)?;
        let clean_color = normalize_accent_color(accent_color);
        let profile = make_profile(&clean_name, &clean_color, now);
        self.profiles.push(profile);
        self.save()?;
        Ok(self.profiles.last().expect("just pushed profile"))
    }

    pub fn update(
        &mut self,
        id: &str,
        display_name: &str,
        accent_color: &str,
        now: u64,
    ) -> Result<(), ProfileError> {
        let clean_name = validate_display_name(display_name)?;
        let clean_color = normalize_accent_color(accent_color);
        let Some(profile) = self.profiles.iter_mut().find(|p| p.id == id) else {
            return Err(ProfileError::NotFound(id.to_string()));
        };
        profile.display_name = clean_name;
        profile.accent_color = clean_color;
        profile.updated_at = now;
        self.save()
    }

    pub fn set_active(&mut self, id: &str) -> Result<(), ProfileError> {
        if !self.profiles.iter().any(|p| p.id == id) {
            return Err(ProfileError::NotFound(id.to_string()));
        }
        if self.active_profile_id == id {
            return Ok(());
        }
        self.active_profile_id = id.to_string();
        self.save()
    }

    pub fn remove(&mut self, id: &str, now: u64) -> Result<bool, ProfileError> {
        let before = self.profiles.len();
        self.profiles.retain(|p| p.id != id);
        if self.profiles.len() == before {
            return Ok(false);
        }

        if self.profiles.is_empty() {
            let fallback = make_profile("Player", DEFAULT_PROFILE_COLOR, now);
            self.active_profile_id = fallback.id.clone();
            self.profiles.push(fallback);
        } else if self.active_profile_id == id {
            self.active_profile_id = self.profiles[0].id.clone();
        }

        self.save()?;
        Ok(true)
    }

    fn save(&self) -> Result<(), ProfileError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = StoredProfiles {
            active_profile_id: self.active_profile_id.clone(),
            profiles: self.profiles.clone(),
        };
        let json = serde_json::to_vec_pretty(&payload)?;
        fs::write(&self.path, json)?;
        Ok(())
    }
}

fn validate_display_name(raw: &str) -> Result<String, ProfileError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ProfileError::BlankDisplayName);
    }
    Ok(trimmed.to_string())
}

fn normalize_accent_color(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        DEFAULT_PROFILE_COLOR.to_string()
    } else {
        trimmed.to_string()
    }
}

fn make_profile(display_name: &str, accent_color: &str, now: u64) -> UserProfile {
    let mut id_bytes = [0u8; 16];
    let mut secret_key = [0u8; 32];
    OsRng.fill_bytes(&mut id_bytes);
    OsRng.fill_bytes(&mut secret_key);

    let mut id = String::with_capacity(id_bytes.len() * 2);
    for byte in id_bytes {
        let _ = write!(&mut id, "{byte:02x}");
    }

    UserProfile {
        id,
        display_name: display_name.to_string(),
        accent_color: normalize_accent_color(accent_color),
        secret_key,
        created_at: now,
        updated_at: now,
    }
}

fn unix_now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static PROFILE_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_profiles_path() -> PathBuf {
        let n = PROFILE_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!(
                "rpg_atelier_profiles_test_{}_{n}",
                std::process::id()
            ))
            .join("user_profiles.json")
    }

    #[test]
    fn bootstraps_default_profile_with_persistent_secret_key() {
        let path = temp_profiles_path();
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }

        let store = UserProfilesStore::open(&path).unwrap();
        assert_eq!(store.list().len(), 1);
        let default_id = store.active().id.clone();
        let default_key = store.active().secret_key;
        assert_eq!(store.active().display_name, "Player");
        assert_eq!(store.active().accent_color, DEFAULT_PROFILE_COLOR);

        let reopened = UserProfilesStore::open(&path).unwrap();
        assert_eq!(reopened.active().id, default_id);
        assert_eq!(reopened.active().secret_key, default_key);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn creates_updates_switches_and_removes_profiles_preserving_secret_keys() {
        let path = temp_profiles_path();
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }

        let mut store = UserProfilesStore::open(&path).unwrap();
        let first_id = store.active().id.clone();

        assert!(matches!(
            store.create("   ", "#22c55e", 10),
            Err(ProfileError::BlankDisplayName)
        ));

        let lyra = store.create("  Lyra  ", "#22c55e", 100).unwrap().clone();
        assert_eq!(lyra.display_name, "Lyra");
        assert_ne!(lyra.secret_key, store.active().secret_key);

        store.set_active(&lyra.id).unwrap();
        assert_eq!(store.active().id, lyra.id);

        assert!(matches!(
            store.update(&lyra.id, "", "#ef4444", 150),
            Err(ProfileError::BlankDisplayName)
        ));
        store
            .update(&lyra.id, "Lyra Vance", "#ef4444", 200)
            .unwrap();

        let reopened = UserProfilesStore::open(&path).unwrap();
        assert_eq!(reopened.list().len(), 2);
        assert_eq!(reopened.active().id, lyra.id);
        assert_eq!(reopened.active().display_name, "Lyra Vance");
        assert_eq!(reopened.active().accent_color, "#ef4444");
        assert_eq!(reopened.active().secret_key, lyra.secret_key);

        // Removing the active profile falls back to the remaining profile.
        let mut store = reopened;
        assert!(store.remove(&lyra.id, 300).unwrap());
        assert_eq!(store.list().len(), 1);
        assert_eq!(store.active().id, first_id);

        // Removing the last profile provisions a fresh default profile cleanly.
        assert!(store.remove(&first_id, 400).unwrap());
        assert_eq!(store.list().len(), 1);
        assert_eq!(store.active().display_name, "Player");
        assert!(!store.remove("missing-id", 500).unwrap());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
