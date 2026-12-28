use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use thiserror::Error;

pub const DEFAULT_CACHE_MAX_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("invalid content hash '{0}'")]
    InvalidHash(String),
    #[error("asset hash mismatch: expected {expected}, got {actual}")]
    HashMismatch { expected: String, actual: String },
    #[error("asset size ({size} bytes) exceeds cache capacity ({max_bytes} bytes)")]
    ExceedsMaxCapacity { size: u64, max_bytes: u64 },
    #[error("cache io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
struct CacheEntry {
    size: u64,
    last_access: u64,
}

#[derive(Debug)]
pub struct LruDiskCache {
    dir: PathBuf,
    max_bytes: u64,
    entries: HashMap<String, CacheEntry>,
    total_bytes: u64,
    next_seq: u64,
}

impl LruDiskCache {
    pub fn open(dir: impl AsRef<Path>, max_bytes: u64) -> Result<Self, CacheError> {
        let dir = dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir)?;

        let mut entries = HashMap::new();
        let mut total_bytes = 0u64;
        let mut max_seq = 0u64;

        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("bin") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !is_valid_blake3_hex(stem) {
                continue;
            }
            let meta = entry.metadata()?;
            if !meta.is_file() {
                continue;
            }
            let size = meta.len();
            let seq = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0);
            max_seq = max_seq.max(seq);
            total_bytes += size;
            entries.insert(
                stem.to_string(),
                CacheEntry {
                    size,
                    last_access: seq,
                },
            );
        }

        let mut cache = Self {
            dir,
            max_bytes,
            entries,
            total_bytes,
            next_seq: max_seq.saturating_add(1),
        };
        cache.evict_if_needed()?;
        Ok(cache)
    }

    pub fn default_cache_dir() -> PathBuf {
        resolve_cache_dir_from_env(
            cfg!(target_os = "windows"),
            std::env::var_os("LOCALAPPDATA").as_deref(),
            std::env::var_os("APPDATA").as_deref(),
            std::env::var_os("USERPROFILE").as_deref(),
            std::env::var_os("XDG_CACHE_HOME").as_deref(),
            std::env::var_os("HOME").as_deref(),
            std::env::temp_dir(),
        )
    }

    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }

    pub fn contains(&self, hash: &str) -> bool {
        self.entries.contains_key(hash) && self.blob_path(hash).is_file()
    }

    pub fn get(&mut self, hash: &str) -> Result<Option<Vec<u8>>, CacheError> {
        if !is_valid_blake3_hex(hash) {
            return Err(CacheError::InvalidHash(hash.to_string()));
        }
        let path = self.blob_path(hash);
        if !path.is_file() {
            if let Some(removed) = self.entries.remove(hash) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.size);
            }
            return Ok(None);
        }

        let bytes = fs::read(&path)?;
        let actual = blake3::hash(&bytes).to_hex().to_string();
        if actual != hash {
            let _ = fs::remove_file(&path);
            if let Some(removed) = self.entries.remove(hash) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.size);
            }
            return Err(CacheError::HashMismatch {
                expected: hash.to_string(),
                actual,
            });
        }

        let seq = self.bump_seq();
        if let Some(entry) = self.entries.get_mut(hash) {
            entry.last_access = seq;
        }
        Ok(Some(bytes))
    }

    pub fn put(&mut self, expected_hash: &str, bytes: &[u8]) -> Result<(), CacheError> {
        if !is_valid_blake3_hex(expected_hash) {
            return Err(CacheError::InvalidHash(expected_hash.to_string()));
        }
        let actual = blake3::hash(bytes).to_hex().to_string();
        if actual != expected_hash {
            return Err(CacheError::HashMismatch {
                expected: expected_hash.to_string(),
                actual,
            });
        }

        let size = bytes.len() as u64;
        if size > self.max_bytes {
            return Err(CacheError::ExceedsMaxCapacity {
                size,
                max_bytes: self.max_bytes,
            });
        }

        let path = self.blob_path(expected_hash);
        if !path.is_file() {
            let tmp_path = self.dir.join(format!("{expected_hash}.tmp"));
            fs::write(&tmp_path, bytes)?;
            fs::rename(&tmp_path, &path)?;
        }

        let seq = self.bump_seq();
        if let Some(prev) = self.entries.insert(
            expected_hash.to_string(),
            CacheEntry {
                size,
                last_access: seq,
            },
        ) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.size);
        }
        self.total_bytes += size;

        self.evict_if_needed()?;
        Ok(())
    }

    fn evict_if_needed(&mut self) -> Result<(), CacheError> {
        while self.total_bytes > self.max_bytes {
            let Some(oldest_hash) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_access)
                .map(|(hash, _)| hash.clone())
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest_hash) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.size);
                let path = self.blob_path(&oldest_hash);
                if path.exists() {
                    fs::remove_file(path)?;
                }
            }
        }
        Ok(())
    }

    fn bump_seq(&mut self) -> u64 {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        seq
    }

    fn blob_path(&self, hash: &str) -> PathBuf {
        self.dir.join(format!("{hash}.bin"))
    }
}

fn non_empty_path(val: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    val.filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn resolve_cache_dir_from_env(
    is_windows: bool,
    local_appdata: Option<&std::ffi::OsStr>,
    appdata: Option<&std::ffi::OsStr>,
    userprofile: Option<&std::ffi::OsStr>,
    xdg_cache_home: Option<&std::ffi::OsStr>,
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
        non_empty_path(xdg_cache_home)
            .or_else(|| non_empty_path(home).map(|h| h.join(".cache")))
            .unwrap_or(fallback)
    };
    base.join("rpg-atelier").join("assets")
}

fn is_valid_blake3_hex(raw: &str) -> bool {
    raw.len() == 64 && raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static CACHE_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_cache_dir(label: &str) -> PathBuf {
        let n = CACHE_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_cache_{label}_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn reuses_cached_asset_and_rejects_hash_mismatch() {
        let dir = temp_cache_dir("hit_and_mismatch");
        let mut cache = LruDiskCache::open(&dir, 1024).unwrap();

        let data = b"battlemap-png-bytes";
        let hash = blake3::hash(data).to_hex().to_string();
        cache.put(&hash, data).unwrap();
        assert!(cache.contains(&hash));
        assert_eq!(cache.get(&hash).unwrap().as_deref(), Some(data.as_slice()));

        let err = cache.put(&hash, b"tampered-bytes").unwrap_err();
        assert!(matches!(err, CacheError::HashMismatch { .. }));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn evicts_least_recently_used_entries_when_over_cap() {
        let dir = temp_cache_dir("lru");
        // Each item is 10 bytes; cap of 20 bytes holds at most two items.
        let mut cache = LruDiskCache::open(&dir, 20).unwrap();

        let a = b"aaaaaaaaaa";
        let b = b"bbbbbbbbbb";
        let c = b"cccccccccc";
        let ha = blake3::hash(a).to_hex().to_string();
        let hb = blake3::hash(b).to_hex().to_string();
        let hc = blake3::hash(c).to_hex().to_string();

        cache.put(&ha, a).unwrap();
        cache.put(&hb, b).unwrap();
        // Touch `a` so `b` becomes the least recently used entry.
        assert_eq!(cache.get(&ha).unwrap().as_deref(), Some(a.as_slice()));

        cache.put(&hc, c).unwrap();
        assert_eq!(cache.total_bytes(), 20);
        assert!(cache.contains(&ha));
        assert!(!cache.contains(&hb));
        assert!(cache.contains(&hc));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_cache_dir_ignoring_empty_env_vars_on_windows_and_unix() {
        use std::ffi::OsStr;

        let fallback = PathBuf::from("/fallback");
        assert_eq!(
            resolve_cache_dir_from_env(
                true,
                Some(OsStr::new("C:\\Local")),
                Some(OsStr::new("C:\\Roaming")),
                Some(OsStr::new("C:\\Users\\Ada")),
                None,
                None,
                fallback.clone(),
            ),
            PathBuf::from("C:\\Local").join("rpg-atelier").join("assets")
        );
        assert_eq!(
            resolve_cache_dir_from_env(
                true,
                Some(OsStr::new("")),
                Some(OsStr::new("C:\\Roaming")),
                Some(OsStr::new("C:\\Users\\Ada")),
                None,
                None,
                fallback.clone(),
            ),
            PathBuf::from("C:\\Roaming").join("rpg-atelier").join("assets")
        );
        assert_eq!(
            resolve_cache_dir_from_env(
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
                .join("assets")
        );
        assert_eq!(
            resolve_cache_dir_from_env(
                true,
                None,
                Some(OsStr::new("")),
                None,
                None,
                None,
                fallback.clone(),
            ),
            fallback.join("rpg-atelier").join("assets")
        );

        assert_eq!(
            resolve_cache_dir_from_env(
                false,
                None,
                None,
                None,
                Some(OsStr::new("/xdg/cache")),
                Some(OsStr::new("/home/ada")),
                fallback.clone(),
            ),
            PathBuf::from("/xdg/cache").join("rpg-atelier").join("assets")
        );
        assert_eq!(
            resolve_cache_dir_from_env(
                false,
                None,
                None,
                None,
                Some(OsStr::new("")),
                Some(OsStr::new("/home/ada")),
                fallback.clone(),
            ),
            PathBuf::from("/home/ada")
                .join(".cache")
                .join("rpg-atelier")
                .join("assets")
        );
        assert_eq!(
            resolve_cache_dir_from_env(
                false,
                None,
                None,
                None,
                Some(OsStr::new("")),
                Some(OsStr::new("")),
                fallback.clone(),
            ),
            fallback.join("rpg-atelier").join("assets")
        );
    }
}
