use crate::campaigns::SavedCampaignsStore;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DdbAccountsError {
    #[error("D&D Beyond accounts store io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("D&D Beyond accounts store serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("D&D Beyond account '{0}' was not found")]
    AccountNotFound(String),
}

/// Non-secret metadata for a saved D&D Beyond account whose session cookie lives in the OS keychain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDdbAccount {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

impl SavedDdbAccount {
    /// Returns the best user-facing name for this account.
    pub fn effective_name(&self) -> String {
        for candidate in [
            self.label.as_deref(),
            self.display_name.as_deref(),
            self.username.as_deref(),
        ] {
            if let Some(trimmed) = candidate.map(str::trim).filter(|s| !s.is_empty()) {
                return trimmed.to_string();
            }
        }
        String::from("D&D Beyond Account")
    }

    /// Returns a secondary identity string when a custom label overrides the verified identity.
    pub fn identity_subtitle(&self) -> Option<String> {
        let label = self.label.as_deref().map(str::trim).filter(|s| !s.is_empty())?;
        for candidate in [self.display_name.as_deref(), self.username.as_deref()] {
            if let Some(trimmed) = candidate.map(str::trim).filter(|s| !s.is_empty()) {
                if trimmed != label {
                    return Some(trimmed.to_string());
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoredDdbAccounts {
    #[serde(default)]
    accounts: Vec<SavedDdbAccount>,
    #[serde(default)]
    bindings: BTreeMap<String, String>,
    #[serde(default)]
    migrated_scopes: BTreeSet<String>,
}

/// Non-secret store mapping GM and local player profiles to reusable D&D Beyond accounts.
#[derive(Debug)]
pub struct DdbAccountsStore {
    path: PathBuf,
    data: StoredDdbAccounts,
}

impl DdbAccountsStore {
    /// Returns the default JSON path inside the RPG Atelier data directory.
    pub fn default_path() -> PathBuf {
        SavedCampaignsStore::default_data_dir().join("ddb_accounts.json")
    }

    /// Opens the store, falling back to an empty store when missing or corrupt.
    pub fn open(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let data = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<StoredDdbAccounts>(&bytes) {
                Ok(parsed) => parsed,
                Err(err) => {
                    eprintln!(
                        "Warning: ignoring corrupt D&D Beyond accounts store at {}: {err}",
                        path.display()
                    );
                    StoredDdbAccounts::default()
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => StoredDdbAccounts::default(),
            Err(err) => {
                eprintln!(
                    "Warning: could not read D&D Beyond accounts store at {}: {err}",
                    path.display()
                );
                StoredDdbAccounts::default()
            }
        };
        Self { path, data }
    }

    /// Generates an OS keychain-safe identifier (`ddb_<32 lowercase hex chars>`).
    pub fn generate_account_id() -> String {
        let mut bytes = [0u8; 16];
        OsRng.fill_bytes(&mut bytes);
        let mut id = String::with_capacity(4 + bytes.len() * 2);
        id.push_str("ddb_");
        for byte in bytes {
            let _ = write!(&mut id, "{byte:02x}");
        }
        id
    }

    pub fn accounts(&self) -> &[SavedDdbAccount] {
        &self.data.accounts
    }

    pub fn get(&self, id: &str) -> Option<&SavedDdbAccount> {
        self.data.accounts.iter().find(|a| a.id == id)
    }

    pub fn has_account(&self, id: &str) -> bool {
        self.data.accounts.iter().any(|a| a.id == id)
    }

    pub fn binding_for(&self, scope_id: &str) -> Option<&str> {
        let id = self.data.bindings.get(scope_id)?;
        if self.has_account(id) {
            Some(id.as_str())
        } else {
            None
        }
    }

    pub fn scopes_for_account(&self, account_id: &str) -> Vec<String> {
        self.data
            .bindings
            .iter()
            .filter_map(|(scope, bound)| {
                if bound == account_id {
                    Some(scope.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn is_scope_migrated(&self, scope_id: &str) -> bool {
        self.data.migrated_scopes.contains(scope_id)
    }

    pub fn ensure_account(&mut self, id: &str, now: u64) -> Result<&SavedDdbAccount, DdbAccountsError> {
        if let Some(idx) = self.data.accounts.iter().position(|a| a.id == id) {
            return Ok(&self.data.accounts[idx]);
        }
        self.data.accounts.push(SavedDdbAccount {
            id: id.to_string(),
            label: None,
            user_id: None,
            username: None,
            display_name: None,
            created_at: now,
            updated_at: now,
        });
        self.save()?;
        Ok(self.data.accounts.last().expect("just pushed account"))
    }

    pub fn register_legacy_account(&mut self, scope_id: &str, now: u64) -> Result<(), DdbAccountsError> {
        if !self.has_account(scope_id) {
            self.data.accounts.push(SavedDdbAccount {
                id: scope_id.to_string(),
                label: None,
                user_id: None,
                username: None,
                display_name: None,
                created_at: now,
                updated_at: now,
            });
        }
        self.data
            .bindings
            .insert(scope_id.to_string(), scope_id.to_string());
        self.data.migrated_scopes.insert(scope_id.to_string());
        self.save()
    }

    pub fn set_label(
        &mut self,
        id: &str,
        label: Option<&str>,
        now: u64,
    ) -> Result<(), DdbAccountsError> {
        let Some(account) = self.data.accounts.iter_mut().find(|a| a.id == id) else {
            return Err(DdbAccountsError::AccountNotFound(id.to_string()));
        };
        account.label = clean_opt(label.map(str::to_string));
        account.updated_at = now;
        self.save()
    }

    /// Updates verified identity fields and merges any other saved account sharing the same `user_id`.
    /// Returns the IDs of superseded accounts whose OS keychain entries should be deleted.
    pub fn update_identity_and_dedup(
        &mut self,
        id: &str,
        user_id: Option<String>,
        username: Option<String>,
        display_name: Option<String>,
        now: u64,
    ) -> Result<Vec<String>, DdbAccountsError> {
        let clean_uid = clean_opt(user_id);
        let clean_username = clean_opt(username);
        let clean_display_name = clean_opt(display_name);

        let Some(target_idx) = self.data.accounts.iter().position(|a| a.id == id) else {
            return Err(DdbAccountsError::AccountNotFound(id.to_string()));
        };
        {
            let target = &mut self.data.accounts[target_idx];
            if clean_uid.is_some() {
                target.user_id = clean_uid.clone();
            }
            if clean_username.is_some() {
                target.username = clean_username;
            }
            if clean_display_name.is_some() {
                target.display_name = clean_display_name;
            }
            target.updated_at = now;
        }

        let mut superseded = Vec::new();
        if let Some(uid) = clean_uid.as_deref() {
            let mut inherited_label: Option<String> = None;
            let mut retained = Vec::with_capacity(self.data.accounts.len());
            for account in self.data.accounts.drain(..) {
                if account.id != id && account.user_id.as_deref() == Some(uid) {
                    if inherited_label.is_none() {
                        inherited_label = clean_opt(account.label);
                    }
                    superseded.push(account.id);
                } else {
                    retained.push(account);
                }
            }
            self.data.accounts = retained;

            if !superseded.is_empty() {
                if let Some(target) = self.data.accounts.iter_mut().find(|a| a.id == id) {
                    if target.label.is_none() && inherited_label.is_some() {
                        target.label = inherited_label;
                    }
                }
                for bound in self.data.bindings.values_mut() {
                    if superseded.iter().any(|old| old == bound) {
                        *bound = id.to_string();
                    }
                }
            }
        }

        self.save()?;
        Ok(superseded)
    }

    pub fn bind_scope(&mut self, scope_id: &str, account_id: &str) -> Result<(), DdbAccountsError> {
        if !self.has_account(account_id) {
            return Err(DdbAccountsError::AccountNotFound(account_id.to_string()));
        }
        self.data
            .bindings
            .insert(scope_id.to_string(), account_id.to_string());
        self.data.migrated_scopes.insert(scope_id.to_string());
        self.save()
    }

    pub fn unbind_scope(&mut self, scope_id: &str) -> Result<bool, DdbAccountsError> {
        let removed = self.data.bindings.remove(scope_id).is_some();
        let mark_migrated = removed || self.has_account(scope_id);
        let newly_marked = mark_migrated && self.data.migrated_scopes.insert(scope_id.to_string());
        if removed || newly_marked {
            self.save()?;
        }
        Ok(removed)
    }

    pub fn remove_account(&mut self, account_id: &str) -> Result<Vec<String>, DdbAccountsError> {
        let before = self.data.accounts.len();
        self.data.accounts.retain(|a| a.id != account_id);
        let unbound: Vec<String> = self
            .data
            .bindings
            .iter()
            .filter_map(|(scope, bound)| {
                if bound == account_id {
                    Some(scope.clone())
                } else {
                    None
                }
            })
            .collect();
        for scope in &unbound {
            self.data.bindings.remove(scope);
            self.data.migrated_scopes.insert(scope.clone());
        }
        if self.data.accounts.len() != before || !unbound.is_empty() {
            self.save()?;
        }
        Ok(unbound)
    }

    fn save(&self) -> Result<(), DdbAccountsError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(&self.data)?;
        let tmp_name = format!(
            ".{}.{}.tmp",
            self.path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("ddb_accounts.json"),
            std::process::id()
        );
        let tmp_path = self.path.with_file_name(tmp_name);
        fs::write(&tmp_path, &json)?;
        match fs::rename(&tmp_path, &self.path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&self.path);
                let res = fs::rename(&tmp_path, &self.path);
                if res.is_err() {
                    let _ = fs::remove_file(&tmp_path);
                }
                res.map_err(DdbAccountsError::Io)
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp_path);
                Err(DdbAccountsError::Io(err))
            }
        }
    }
}

fn clean_opt(raw: Option<String>) -> Option<String> {
    raw.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_store_path() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!("rpg_atelier_ddb_accounts_test_{}_{n}", std::process::id()))
            .join("ddb_accounts.json")
    }

    #[test]
    fn generates_valid_keychain_safe_account_ids() {
        let a = DdbAccountsStore::generate_account_id();
        let b = DdbAccountsStore::generate_account_id();
        assert_ne!(a, b);
        assert!(a.starts_with("ddb_"));
        assert_eq!(a.len(), 36);
        assert!(a
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'));
    }

    #[test]
    fn persists_recovers_corrupt_json_binds_unbinds_and_renames() {
        let path = temp_store_path();
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }

        // Corrupt JSON falls back cleanly to an empty store.
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"{not valid json").unwrap();
        let mut store = DdbAccountsStore::open(&path);
        assert!(store.accounts().is_empty());

        let acct_id = DdbAccountsStore::generate_account_id();
        store.ensure_account(&acct_id, 100).unwrap();
        store.set_label(&acct_id, Some("  Main Table  "), 110).unwrap();
        store.bind_scope("gm_vault", &acct_id).unwrap();
        store.bind_scope("profile_aria", &acct_id).unwrap();
        assert!(matches!(
            store.bind_scope("profile_x", "missing"),
            Err(DdbAccountsError::AccountNotFound(_))
        ));

        let reopened = DdbAccountsStore::open(&path);
        let acct = reopened.get(&acct_id).unwrap();
        assert_eq!(acct.effective_name(), "Main Table");
        assert_eq!(reopened.binding_for("gm_vault"), Some(acct_id.as_str()));
        assert_eq!(
            reopened.scopes_for_account(&acct_id),
            vec!["gm_vault".to_string(), "profile_aria".to_string()]
        );

        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("cookie"));
        assert!(!raw.contains("token"));
        assert!(!raw.contains("CobaltSession"));

        let mut store = reopened;
        assert!(store.unbind_scope("profile_aria").unwrap());
        assert_eq!(store.binding_for("profile_aria"), None);
        assert_eq!(store.binding_for("gm_vault"), Some(acct_id.as_str()));
        assert!(store.is_scope_migrated("profile_aria"));

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn registers_legacy_accounts_merges_duplicate_user_ids_and_removes_globally() {
        let path = temp_store_path();
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }

        let mut store = DdbAccountsStore::open(&path);
        store.register_legacy_account("gm_vault", 10).unwrap();
        assert!(store.is_scope_migrated("gm_vault"));
        assert_eq!(store.binding_for("gm_vault"), Some("gm_vault"));
        store.set_label("gm_vault", Some("Legacy Main"), 15).unwrap();
        store
            .update_identity_and_dedup(
                "gm_vault",
                Some(String::from("777")),
                Some(String::from("kestrel_dm")),
                Some(String::from("Kestrel")),
                20,
            )
            .unwrap();
        assert_eq!(
            store.get("gm_vault").unwrap().identity_subtitle().as_deref(),
            Some("Kestrel")
        );

        let fresh_id = DdbAccountsStore::generate_account_id();
        store.ensure_account(&fresh_id, 30).unwrap();
        store.bind_scope("profile_aria", &fresh_id).unwrap();

        let superseded = store
            .update_identity_and_dedup(
                &fresh_id,
                Some(String::from("777")),
                Some(String::from("kestrel_dm")),
                Some(String::from("Kestrel")),
                40,
            )
            .unwrap();
        assert_eq!(superseded, vec![String::from("gm_vault")]);
        assert!(!store.has_account("gm_vault"));
        assert_eq!(store.binding_for("gm_vault"), Some(fresh_id.as_str()));
        assert_eq!(store.binding_for("profile_aria"), Some(fresh_id.as_str()));
        assert_eq!(
            store.get(&fresh_id).unwrap().label.as_deref(),
            Some("Legacy Main")
        );

        let unbound = store.remove_account(&fresh_id).unwrap();
        assert_eq!(
            unbound,
            vec![String::from("gm_vault"), String::from("profile_aria")]
        );
        assert!(store.accounts().is_empty());
        assert_eq!(store.binding_for("gm_vault"), None);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
