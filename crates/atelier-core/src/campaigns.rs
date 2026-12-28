use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CampaignIndexError {
    #[error("campaign index io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("campaign index serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCampaign {
    pub name: String,
    pub path: PathBuf,
    pub last_opened_at: u64,
}

#[derive(Debug)]
pub struct SavedCampaignsStore {
    index_path: PathBuf,
    entries: Vec<SavedCampaign>,
}

impl SavedCampaignsStore {
    pub fn default_data_dir() -> PathBuf {
        resolve_data_dir_from_env(
            cfg!(target_os = "windows"),
            std::env::var_os("LOCALAPPDATA").as_deref(),
            std::env::var_os("APPDATA").as_deref(),
            std::env::var_os("USERPROFILE").as_deref(),
            std::env::var_os("XDG_DATA_HOME").as_deref(),
            std::env::var_os("HOME").as_deref(),
            std::env::temp_dir(),
        )
    }

    pub fn default_path() -> PathBuf {
        Self::default_data_dir().join("saved_campaigns.json")
    }

    pub fn default_campaigns_dir() -> PathBuf {
        Self::default_data_dir().join("campaigns")
    }

    pub fn open(index_path: impl AsRef<Path>) -> Result<Self, CampaignIndexError> {
        let index_path = index_path.as_ref().to_path_buf();
        let mut entries: Vec<SavedCampaign> = match fs::read(&index_path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(CampaignIndexError::Io(err)),
        };
        sort_entries(&mut entries);
        Ok(Self {
            index_path,
            entries,
        })
    }

    pub fn list(&self) -> &[SavedCampaign] {
        &self.entries
    }

    pub fn next_path_for_name_in(&self, dir: &Path, campaign_name: &str) -> PathBuf {
        let slug = slugify_name(campaign_name);
        for idx in 1u32.. {
            let file_name = if idx == 1 {
                format!("{slug}.sqlite")
            } else {
                format!("{slug}-{idx}.sqlite")
            };
            let candidate = dir.join(file_name);
            let norm = normalize_path(&candidate);
            let tracked = self.entries.iter().any(|e| e.path == norm);
            if !tracked && !candidate.exists() {
                return candidate;
            }
        }
        unreachable!()
    }

    pub fn next_path_for_name(&self, campaign_name: &str) -> PathBuf {
        self.next_path_for_name_in(&Self::default_campaigns_dir(), campaign_name)
    }

    pub fn upsert(
        &mut self,
        name: impl Into<String>,
        path: impl AsRef<Path>,
        last_opened_at: u64,
    ) -> Result<(), CampaignIndexError> {
        let path = normalize_path(path.as_ref());
        if path.as_os_str().is_empty() {
            return Ok(());
        }
        let entry = SavedCampaign {
            name: name.into(),
            path: path.clone(),
            last_opened_at,
        };
        self.entries.retain(|e| e.path != path);
        self.entries.insert(0, entry);
        sort_entries(&mut self.entries);
        self.save()
    }

    /// Removes a bookmark card without deleting the `.sqlite` campaign file on disk.
    pub fn remove(&mut self, path: &Path) -> Result<bool, CampaignIndexError> {
        let norm = normalize_path(path);
        let before = self.entries.len();
        self.entries.retain(|e| e.path != norm);
        if self.entries.len() == before {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    fn save(&self) -> Result<(), CampaignIndexError> {
        if let Some(parent) = self.index_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(&self.entries)?;
        fs::write(&self.index_path, json)?;
        Ok(())
    }
}

fn non_empty_path(val: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    val.filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn resolve_data_dir_from_env(
    is_windows: bool,
    local_appdata: Option<&std::ffi::OsStr>,
    appdata: Option<&std::ffi::OsStr>,
    userprofile: Option<&std::ffi::OsStr>,
    xdg_data_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
    fallback: PathBuf,
) -> PathBuf {
    let base = if is_windows {
        non_empty_path(local_appdata)
            .or_else(|| non_empty_path(appdata))
            .or_else(|| {
                non_empty_path(userprofile).map(|p| p.join("AppData").join("Local"))
            })
            .unwrap_or(fallback)
    } else {
        non_empty_path(xdg_data_home)
            .or_else(|| non_empty_path(home).map(|h| h.join(".local/share")))
            .unwrap_or(fallback)
    };
    base.join("rpg-atelier")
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

fn sort_entries(entries: &mut [SavedCampaign]) {
    entries.sort_by_key(|a| std::cmp::Reverse(a.last_opened_at));
}

pub fn slugify_name(raw: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        String::from("campaign")
    } else {
        slug
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static CAMPAIGN_INDEX_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_dir() -> PathBuf {
        let n = CAMPAIGN_INDEX_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_campaigns_test_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn generates_slugified_unique_paths_avoiding_collisions() {
        let dir = temp_dir();
        let index_path = dir.join("saved_campaigns.json");
        let store = SavedCampaignsStore::open(&index_path).unwrap();

        let p1 = store.next_path_for_name_in(&dir, "Northern Keep!");
        assert_eq!(p1, dir.join("northern-keep.sqlite"));

        fs::write(&p1, b"occupied").unwrap();
        let p2 = store.next_path_for_name_in(&dir, "Northern Keep!");
        assert_eq!(p2, dir.join("northern-keep-2.sqlite"));

        assert_eq!(slugify_name("   !!!  "), "campaign");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_deduplicates_orders_and_removes_cards_without_deleting_sqlite() {
        let dir = temp_dir();
        let index_path = dir.join("saved_campaigns.json");
        let alpha = dir.join("alpha.sqlite");
        let beta = dir.join("beta.sqlite");
        fs::write(&alpha, b"db-alpha").unwrap();
        fs::write(&beta, b"db-beta").unwrap();

        let mut store = SavedCampaignsStore::open(&index_path).unwrap();
        store.upsert("Alpha", &alpha, 100).unwrap();
        store.upsert("Beta", &beta, 200).unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.list()[0].name, "Beta");
        assert_eq!(store.list()[1].name, "Alpha");

        // Reopening Alpha updates metadata in-place without adding a duplicate card.
        store.upsert("Alpha Renamed", &alpha, 300).unwrap();
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.list()[0].name, "Alpha Renamed");

        let mut reopened = SavedCampaignsStore::open(&index_path).unwrap();
        assert_eq!(reopened.list().len(), 2);
        assert_eq!(reopened.list()[0].name, "Alpha Renamed");

        assert!(reopened.remove(&alpha).unwrap());
        assert!(!reopened.remove(&alpha).unwrap());
        assert_eq!(reopened.list().len(), 1);
        assert!(alpha.is_file(), "removing bookmark must keep .sqlite file on disk");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_data_dir_ignoring_empty_env_vars_on_windows_and_unix() {
        use std::ffi::OsStr;

        let fallback = PathBuf::from("/fallback");
        assert_eq!(
            resolve_data_dir_from_env(
                true,
                Some(OsStr::new("C:\\Local")),
                Some(OsStr::new("C:\\Roaming")),
                Some(OsStr::new("C:\\Users\\Ada")),
                None,
                None,
                fallback.clone(),
            ),
            PathBuf::from("C:\\Local").join("rpg-atelier")
        );
        assert_eq!(
            resolve_data_dir_from_env(
                true,
                Some(OsStr::new("")),
                Some(OsStr::new("C:\\Roaming")),
                Some(OsStr::new("C:\\Users\\Ada")),
                None,
                None,
                fallback.clone(),
            ),
            PathBuf::from("C:\\Roaming").join("rpg-atelier")
        );
        assert_eq!(
            resolve_data_dir_from_env(
                true,
                Some(OsStr::new("")),
                Some(OsStr::new("")),
                Some(OsStr::new("C:\\Users\\Ada")),
                None,
                None,
                fallback.clone(),
            ),
            PathBuf::from("C:\\Users\\Ada")
                .join("AppData")
                .join("Local")
                .join("rpg-atelier")
        );
        assert_eq!(
            resolve_data_dir_from_env(
                true,
                Some(OsStr::new("")),
                None,
                Some(OsStr::new("")),
                None,
                None,
                fallback.clone(),
            ),
            fallback.join("rpg-atelier")
        );

        assert_eq!(
            resolve_data_dir_from_env(
                false,
                None,
                None,
                None,
                Some(OsStr::new("/xdg/data")),
                Some(OsStr::new("/home/ada")),
                fallback.clone(),
            ),
            PathBuf::from("/xdg/data").join("rpg-atelier")
        );
        assert_eq!(
            resolve_data_dir_from_env(
                false,
                None,
                None,
                None,
                Some(OsStr::new("")),
                Some(OsStr::new("/home/ada")),
                fallback.clone(),
            ),
            PathBuf::from("/home/ada").join(".local/share").join("rpg-atelier")
        );
        assert_eq!(
            resolve_data_dir_from_env(
                false,
                None,
                None,
                None,
                Some(OsStr::new("")),
                Some(OsStr::new("")),
                fallback.clone(),
            ),
            fallback.join("rpg-atelier")
        );
    }
}
