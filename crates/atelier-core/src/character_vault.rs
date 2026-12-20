use crate::assets::PreparedImage;
use crate::campaign::CompendiumSnapshot;
use crate::campaigns::SavedCampaignsStore;
use crate::compendium::{apply_entry_to_sheet, CompendiumEntry};
use crate::system_pack::{
    assemble_pack, builtin_pack_sources, PackError, PackManifest, PackSelection, SystemPack,
    DEFAULT_SYSTEM_ID,
};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Reserved vault profile scope storing the Game Master's standalone character vault separately from Player profiles.
pub const GM_VAULT_PROFILE_ID: &str = "__gm__";

#[derive(Debug, Error)]
pub enum CharacterVaultError {
    #[error("character vault io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("character vault serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("system pack error: {0}")]
    Pack(#[from] PackError),
    #[error("character name must not be blank")]
    BlankName,
    #[error("local character '{0}' was not found")]
    NotFound(String),
    #[error(
        "system mismatch: character uses '{local_system}', campaign uses '{campaign_system}'"
    )]
    IncompatibleSystem {
        local_system: String,
        campaign_system: String,
    },
    #[error(
        "edition mismatch: character uses '{local_edition}', campaign uses '{campaign_edition}'"
    )]
    IncompatibleEdition {
        local_edition: String,
        campaign_edition: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultSyncStatus {
    Synced,
    LocalAhead,
    CampaignAhead,
    Diverged,
}

impl VaultSyncStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Synced => "Synced",
            Self::LocalAhead => "Local Ahead",
            Self::CampaignAhead => "Campaign Ahead",
            Self::Diverged => "Diverged",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignActorLink {
    pub lobby_id: String,
    pub campaign_name: String,
    pub actor_id: i64,
    pub last_synced_rev: i64,
    pub last_synced_name: String,
    pub last_synced_sheet_json: String,
    pub linked_at: u64,
    pub last_synced_at: u64,
}

fn default_local_rev() -> i64 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DndBeyondSource {
    pub character_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub campaign_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<u64>,
    #[serde(default)]
    pub sync_outbound: bool,
    #[serde(default)]
    pub sync_inbound: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCharacter {
    pub id: String,
    pub profile_id: String,
    pub name: String,
    pub system_id: String,
    #[serde(default)]
    pub setup_selection: PackSelection,
    #[serde(default)]
    pub edition: Option<String>,
    pub manifest_json: String,
    #[serde(default)]
    pub script_src: String,
    pub sheet_json: String,
    #[serde(default)]
    pub compendium_snapshots: Vec<CompendiumSnapshot>,
    #[serde(default = "default_local_rev")]
    pub local_rev: i64,
    #[serde(default)]
    pub links: Vec<CampaignActorLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dndbeyond_source: Option<DndBeyondSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portrait_asset_hash: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StoredVault {
    #[serde(default)]
    characters: Vec<LocalCharacter>,
}

/// Extracts `_config.edition` from an assembled system pack manifest JSON string.
pub fn extract_manifest_edition(manifest_json: &str) -> Option<String> {
    let manifest: PackManifest = serde_json::from_str(manifest_json).ok()?;
    manifest
        .config
        .get("edition")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Normalizes an optional edition string, defaulting legacy `"dnd5e"` campaigns to `"2014"`.
pub fn normalized_edition(system_id: &str, edition: Option<&str>) -> Option<String> {
    let trimmed = edition.map(str::trim).filter(|s| !s.is_empty());
    match trimmed {
        Some(ed) => Some(ed.to_string()),
        None if system_id.trim().eq_ignore_ascii_case(DEFAULT_SYSTEM_ID) => {
            Some(String::from("2014"))
        }
        None => None,
    }
}

/// Validates that a local character's `system_id` and edition match the target campaign.
pub fn check_system_edition_compatibility(
    local_system: &str,
    local_edition: Option<&str>,
    campaign_system: &str,
    campaign_edition: Option<&str>,
) -> Result<(), CharacterVaultError> {
    if !local_system
        .trim()
        .eq_ignore_ascii_case(campaign_system.trim())
    {
        return Err(CharacterVaultError::IncompatibleSystem {
            local_system: local_system.trim().to_string(),
            campaign_system: campaign_system.trim().to_string(),
        });
    }
    let local_ed = normalized_edition(local_system, local_edition);
    let camp_ed = normalized_edition(campaign_system, campaign_edition);
    let editions_match = match (&local_ed, &camp_ed) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        (None, None) => true,
        _ => false,
    };
    if !editions_match {
        return Err(CharacterVaultError::IncompatibleEdition {
            local_edition: local_ed.unwrap_or_else(|| String::from("none")),
            campaign_edition: camp_ed.unwrap_or_else(|| String::from("none")),
        });
    }
    Ok(())
}

impl LocalCharacter {
    /// Checks whether this character matches the target campaign's `system_id` and edition.
    pub fn check_campaign_compatibility(
        &self,
        campaign_system: &str,
        campaign_edition: Option<&str>,
    ) -> Result<(), CharacterVaultError> {
        check_system_edition_compatibility(
            &self.system_id,
            self.edition.as_deref(),
            campaign_system,
            campaign_edition,
        )
    }

    /// Returns a non-blocking warning when optional module sections/config differ from the campaign.
    pub fn setup_mismatch_warning(&self, campaign_manifest_json: &str) -> Option<String> {
        let local_manifest: PackManifest = serde_json::from_str(&self.manifest_json).ok()?;
        let camp_manifest: PackManifest = serde_json::from_str(campaign_manifest_json).ok()?;

        let signature = |m: &PackManifest| {
            let sections: BTreeSet<String> = m
                .sections
                .iter()
                .filter(|s| !s.gm_only)
                .map(|s| s.id.clone())
                .collect();
            let config: BTreeSet<String> = m
                .config
                .iter()
                .filter(|(k, _)| k.as_str() != "edition")
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            (sections, config)
        };

        if signature(&local_manifest) != signature(&camp_manifest) {
            Some(String::from(
                "Module setup differs from campaign — matching fields sync and extra fields are preserved.",
            ))
        } else {
            None
        }
    }

    /// Compiles this character's embedded manifest and script for offline sheet rendering and rolls.
    pub fn compile_pack(&self) -> Result<SystemPack, PackError> {
        if self.script_src.is_empty() {
            let (_, script_src) = builtin_pack_sources(&self.system_id)?;
            SystemPack::compile(&self.manifest_json, script_src)
        } else {
            SystemPack::compile(&self.manifest_json, &self.script_src)
        }
    }

    pub fn link_for(&self, lobby_id: &str, actor_id: i64) -> Option<&CampaignActorLink> {
        self.links
            .iter()
            .find(|l| l.lobby_id == lobby_id && l.actor_id == actor_id)
    }

    pub fn link_for_lobby(&self, lobby_id: &str) -> Option<&CampaignActorLink> {
        self.links.iter().find(|l| l.lobby_id == lobby_id)
    }

    pub fn is_dirty_for_link(&self, link: &CampaignActorLink) -> bool {
        self.name.trim() != link.last_synced_name.trim()
            || !json_sheets_equal(&self.sheet_json, &link.last_synced_sheet_json)
    }

    pub fn sync_status(
        &self,
        lobby_id: &str,
        actor_id: i64,
        remote_rev: i64,
    ) -> Option<VaultSyncStatus> {
        let link = self.link_for(lobby_id, actor_id)?;
        let local_dirty = self.is_dirty_for_link(link);
        let remote_ahead = remote_rev != link.last_synced_rev;
        Some(match (local_dirty, remote_ahead) {
            (false, false) => VaultSyncStatus::Synced,
            (true, false) => VaultSyncStatus::LocalAhead,
            (false, true) => VaultSyncStatus::CampaignAhead,
            (true, true) => VaultSyncStatus::Diverged,
        })
    }
}

/// Profile-scoped offline character store persisted as local JSON without cloud storage.
#[derive(Debug)]
pub struct CharacterVaultStore {
    path: PathBuf,
    characters: Vec<LocalCharacter>,
}

impl CharacterVaultStore {
    pub fn default_path() -> PathBuf {
        SavedCampaignsStore::default_data_dir().join("character_vault.json")
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, CharacterVaultError> {
        let path = path.as_ref().to_path_buf();
        let characters = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<StoredVault>(&bytes)?.characters,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(CharacterVaultError::Io(err)),
        };
        let mut store = Self { path, characters };
        if store.refresh_builtin_dnd5e_characters() {
            store.save()?;
        }
        Ok(store)
    }

    fn refresh_builtin_dnd5e_characters(&mut self) -> bool {
        let mut changed = false;
        for ch in &mut self.characters {
            if !ch.system_id.eq_ignore_ascii_case(DEFAULT_SYSTEM_ID) {
                continue;
            }
            let mut selection = if ch.setup_selection.is_empty() {
                let Ok(def) = crate::system_pack::default_pack_selection(DEFAULT_SYSTEM_ID) else {
                    continue;
                };
                def
            } else {
                ch.setup_selection.clone()
            };
            if let Some(ed) = ch
                .edition
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                selection.insert(String::from("edition"), vec![ed.to_string()]);
            }
            let Ok((_, latest_manifest, latest_script)) = assemble_pack(DEFAULT_SYSTEM_ID, &selection)
            else {
                continue;
            };
            if ch.manifest_json != latest_manifest || ch.script_src != latest_script {
                ch.manifest_json = latest_manifest;
                ch.script_src = latest_script;
                changed = true;
            }
        }
        changed
    }

    pub fn list_for_profile(&self, profile_id: &str) -> Vec<&LocalCharacter> {
        let mut out: Vec<&LocalCharacter> = self
            .characters
            .iter()
            .filter(|c| c.profile_id == profile_id)
            .collect();
        out.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        out
    }

    pub fn get(&self, id: &str) -> Option<&LocalCharacter> {
        self.characters.iter().find(|c| c.id == id)
    }

    pub fn find_by_link(
        &self,
        profile_id: &str,
        lobby_id: &str,
        actor_id: i64,
    ) -> Option<&LocalCharacter> {
        self.characters.iter().find(|c| {
            c.profile_id == profile_id && c.link_for(lobby_id, actor_id).is_some()
        })
    }

    pub fn find_by_dndbeyond_id(
        &self,
        profile_id: &str,
        ddb_character_id: u64,
    ) -> Option<&LocalCharacter> {
        self.characters.iter().find(|c| {
            c.profile_id == profile_id
                && c.dndbeyond_source
                    .as_ref()
                    .is_some_and(|s| s.character_id == ddb_character_id)
        })
    }

    pub fn portraits_dir(&self) -> PathBuf {
        self.path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("portraits")
    }

    /// Stores normalized portrait bytes under `<vault_dir>/portraits/<blake3_hash>`.
    pub fn store_portrait(&self, prepared: &PreparedImage) -> Result<String, CharacterVaultError> {
        if !is_valid_asset_hash(&prepared.hash) {
            return Err(CharacterVaultError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid portrait asset hash",
            )));
        }
        let dir = self.portraits_dir();
        fs::create_dir_all(&dir)?;
        let path = dir.join(&prepared.hash);
        if !path.exists() {
            fs::write(&path, &prepared.data)?;
        }
        Ok(prepared.hash.clone())
    }

    /// Loads stored portrait bytes by BLAKE3 hash from `<vault_dir>/portraits/`.
    pub fn load_portrait(&self, hash: &str) -> Result<Option<Vec<u8>>, CharacterVaultError> {
        if !is_valid_asset_hash(hash) {
            return Ok(None);
        }
        let path = self.portraits_dir().join(hash);
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(CharacterVaultError::Io(err)),
        }
    }

    pub fn create(
        &mut self,
        profile_id: &str,
        name: &str,
        system_id: &str,
        setup_selection: PackSelection,
        now: u64,
    ) -> Result<&LocalCharacter, CharacterVaultError> {
        let clean_name = validate_name(name)?;
        let clean_system = system_id.trim();
        let (pack, manifest_json, script_src) = assemble_pack(clean_system, &setup_selection)?;
        let sheet_json = serde_json::to_string(&pack.default_sheet())?;
        let edition = extract_manifest_edition(&manifest_json);

        let character = LocalCharacter {
            id: generate_hex_id(),
            profile_id: profile_id.to_string(),
            name: clean_name,
            system_id: pack.manifest.id,
            setup_selection,
            edition,
            manifest_json,
            script_src,
            sheet_json,
            compendium_snapshots: Vec::new(),
            local_rev: 1,
            links: Vec::new(),
            dndbeyond_source: None,
            portrait_asset_hash: None,
            created_at: now,
            updated_at: now,
        };
        self.characters.push(character);
        self.save()?;
        Ok(self.characters.last().expect("just pushed character"))
    }

    /// Persists a pre-built character (such as an imported sheet) into the active profile vault.
    pub fn insert_character(
        &mut self,
        mut character: LocalCharacter,
        profile_id: &str,
        now: u64,
    ) -> Result<&LocalCharacter, CharacterVaultError> {
        character.name = validate_name(&character.name)?;
        let clean_system = character.system_id.trim().to_string();
        if clean_system.is_empty() {
            return Err(CharacterVaultError::Pack(PackError::UnknownSystem(
                String::new(),
            )));
        }
        character.system_id = clean_system;
        character.id = generate_hex_id();
        character.profile_id = profile_id.to_string();
        character.local_rev = 1;
        character.links.clear();
        character.created_at = now;
        character.updated_at = now;
        self.characters.push(character);
        self.save()?;
        Ok(self.characters.last().expect("just pushed character"))
    }

    pub fn update_sheet(
        &mut self,
        id: &str,
        name: &str,
        sheet_json: &str,
        now: u64,
    ) -> Result<&LocalCharacter, CharacterVaultError> {
        let clean_name = validate_name(name)?;
        let idx = self
            .characters
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| CharacterVaultError::NotFound(id.to_string()))?;
        {
            let ch = &mut self.characters[idx];
            ch.name = clean_name;
            ch.sheet_json = sheet_json.to_string();
            ch.local_rev += 1;
            ch.updated_at = now;
        }
        self.save()?;
        Ok(&self.characters[idx])
    }

    pub fn apply_compendium_entry(
        &mut self,
        id: &str,
        pack_id: &str,
        entry: &CompendiumEntry,
        now: u64,
    ) -> Result<&LocalCharacter, CharacterVaultError> {
        let idx = self
            .characters
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| CharacterVaultError::NotFound(id.to_string()))?;
        let (pack, snapshot) = {
            let ch = &self.characters[idx];
            let pack = ch.compile_pack()?;
            let snapshot = CompendiumSnapshot::from_entry(pack_id, entry, now as i64)
                .map_err(|e| CharacterVaultError::Pack(PackError::ScriptRuntime(e.to_string())))?;
            (pack, snapshot)
        };
        {
            let ch = &mut self.characters[idx];
            let mut sheet = pack.parse_sheet(&ch.sheet_json);
            apply_entry_to_sheet(&mut sheet, pack_id, entry);
            ch.sheet_json = serde_json::to_string(&sheet)?;
            if let Some(existing) = ch
                .compendium_snapshots
                .iter_mut()
                .find(|s| s.id == snapshot.id)
            {
                *existing = snapshot;
            } else {
                ch.compendium_snapshots.push(snapshot);
            }
            ch.compendium_snapshots.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
                    .then_with(|| a.id.cmp(&b.id))
            });
            ch.local_rev += 1;
            ch.updated_at = now;
        }
        self.save()?;
        Ok(&self.characters[idx])
    }

    pub fn remove_compendium_snapshot(
        &mut self,
        id: &str,
        snapshot_id: &str,
        now: u64,
    ) -> Result<bool, CharacterVaultError> {
        let idx = self
            .characters
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| CharacterVaultError::NotFound(id.to_string()))?;
        let before = self.characters[idx].compendium_snapshots.len();
        self.characters[idx]
            .compendium_snapshots
            .retain(|s| s.id != snapshot_id);
        if self.characters[idx].compendium_snapshots.len() == before {
            return Ok(false);
        }
        self.characters[idx].updated_at = now;
        self.save()?;
        Ok(true)
    }

    pub fn duplicate(&mut self, id: &str, now: u64) -> Result<&LocalCharacter, CharacterVaultError> {
        let orig = self
            .characters
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| CharacterVaultError::NotFound(id.to_string()))?
            .clone();
        let copy = LocalCharacter {
            id: generate_hex_id(),
            name: format!("{} (Copy)", orig.name),
            links: Vec::new(),
            local_rev: 1,
            dndbeyond_source: None,
            created_at: now,
            updated_at: now,
            ..orig
        };
        self.characters.push(copy);
        self.save()?;
        Ok(self.characters.last().expect("just pushed duplicate"))
    }

    /// Copies a character into another vault scope (e.g., GM Vault <-> Player profile vault)
    /// with a new ID, fresh local revision, and empty campaign links.
    pub fn copy_to_profile(
        &mut self,
        id: &str,
        target_profile_id: &str,
        now: u64,
    ) -> Result<&LocalCharacter, CharacterVaultError> {
        let orig = self
            .characters
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| CharacterVaultError::NotFound(id.to_string()))?
            .clone();
        let mut dndbeyond_source = orig.dndbeyond_source.clone();
        if let Some(src) = dndbeyond_source.as_mut() {
            src.sync_outbound = false;
            src.sync_inbound = false;
        }
        let copy = LocalCharacter {
            id: generate_hex_id(),
            profile_id: target_profile_id.to_string(),
            links: Vec::new(),
            local_rev: 1,
            dndbeyond_source,
            created_at: now,
            updated_at: now,
            ..orig
        };
        self.characters.push(copy);
        self.save()?;
        Ok(self.characters.last().expect("just pushed cross-vault copy"))
    }

    /// Applies an in-place D&D Beyond update while preserving identity, campaign links,
    /// compendium snapshots, and creation timestamp.
    pub fn apply_dndbeyond_update(
        &mut self,
        id: &str,
        updated: LocalCharacter,
        now: u64,
    ) -> Result<&LocalCharacter, CharacterVaultError> {
        let clean_name = validate_name(&updated.name)?;
        let idx = self
            .characters
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| CharacterVaultError::NotFound(id.to_string()))?;
        {
            let ch = &mut self.characters[idx];
            ch.name = clean_name;
            let trimmed_system = updated.system_id.trim();
            if !trimmed_system.is_empty() {
                ch.system_id = trimmed_system.to_string();
            }
            ch.setup_selection = updated.setup_selection;
            ch.edition = updated.edition;
            ch.manifest_json = updated.manifest_json;
            ch.script_src = updated.script_src;
            ch.sheet_json = updated.sheet_json;
            ch.dndbeyond_source = updated.dndbeyond_source;
            if let Some(hash) = updated.portrait_asset_hash {
                ch.portrait_asset_hash = Some(hash);
            }
            ch.local_rev += 1;
            ch.updated_at = now;
        }
        self.save()?;
        Ok(&self.characters[idx])
    }

    /// Updates outbound/inbound D&D Beyond sync flags on a linked vault character.
    pub fn set_dndbeyond_sync_flags(
        &mut self,
        id: &str,
        sync_outbound: bool,
        sync_inbound: bool,
        now: u64,
    ) -> Result<&LocalCharacter, CharacterVaultError> {
        let idx = self
            .characters
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| CharacterVaultError::NotFound(id.to_string()))?;
        let Some(src) = self.characters[idx].dndbeyond_source.as_mut() else {
            return Ok(&self.characters[idx]);
        };
        src.sync_outbound = sync_outbound;
        src.sync_inbound = sync_inbound;
        self.characters[idx].updated_at = now;
        self.save()?;
        Ok(&self.characters[idx])
    }

    /// Updates `last_synced_at` on a D&D Beyond-linked vault character after a successful sync.
    pub fn mark_dndbeyond_synced(
        &mut self,
        id: &str,
        at_unix: u64,
    ) -> Result<(), CharacterVaultError> {
        let Some(ch) = self.characters.iter_mut().find(|c| c.id == id) else {
            return Ok(());
        };
        let Some(src) = ch.dndbeyond_source.as_mut() else {
            return Ok(());
        };
        src.last_synced_at = Some(at_unix);
        self.save()
    }

    pub fn delete(&mut self, id: &str) -> Result<bool, CharacterVaultError> {
        let before = self.characters.len();
        self.characters.retain(|c| c.id != id);
        if self.characters.len() == before {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn bind_link(
        &mut self,
        local_id: &str,
        lobby_id: &str,
        campaign_name: &str,
        campaign_system_id: &str,
        campaign_edition: Option<&str>,
        actor_id: i64,
        synced_rev: i64,
        synced_name: &str,
        synced_sheet_json: &str,
        now: u64,
    ) -> Result<&LocalCharacter, CharacterVaultError> {
        let idx = self
            .characters
            .iter()
            .position(|c| c.id == local_id)
            .ok_or_else(|| CharacterVaultError::NotFound(local_id.to_string()))?;

        self.characters[idx].check_campaign_compatibility(campaign_system_id, campaign_edition)?;
        let profile_id = self.characters[idx].profile_id.clone();

        for ch in self.characters.iter_mut() {
            if ch.profile_id == profile_id && ch.id != local_id {
                ch.links
                    .retain(|l| !(l.lobby_id == lobby_id && l.actor_id == actor_id));
            }
        }

        let link = CampaignActorLink {
            lobby_id: lobby_id.to_string(),
            campaign_name: campaign_name.to_string(),
            actor_id,
            last_synced_rev: synced_rev,
            last_synced_name: synced_name.to_string(),
            last_synced_sheet_json: synced_sheet_json.to_string(),
            linked_at: now,
            last_synced_at: now,
        };
        let ch = &mut self.characters[idx];
        ch.links.retain(|l| l.lobby_id != lobby_id);
        ch.links.push(link);
        ch.updated_at = now;
        self.save()?;
        Ok(&self.characters[idx])
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pull_from_campaign(
        &mut self,
        local_id: &str,
        lobby_id: &str,
        actor_id: i64,
        remote_rev: i64,
        remote_name: &str,
        remote_sheet_json: &str,
        now: u64,
    ) -> Result<&LocalCharacter, CharacterVaultError> {
        let idx = self
            .characters
            .iter()
            .position(|c| c.id == local_id)
            .ok_or_else(|| CharacterVaultError::NotFound(local_id.to_string()))?;
        {
            let ch = &mut self.characters[idx];
            if !remote_name.trim().is_empty() {
                ch.name = remote_name.trim().to_string();
            }
            ch.sheet_json = remote_sheet_json.to_string();
            ch.local_rev += 1;
            ch.updated_at = now;
            if let Some(link) = ch
                .links
                .iter_mut()
                .find(|l| l.lobby_id == lobby_id && l.actor_id == actor_id)
            {
                link.last_synced_rev = remote_rev;
                link.last_synced_name = ch.name.clone();
                link.last_synced_sheet_json = ch.sheet_json.clone();
                link.last_synced_at = now;
            }
        }
        self.save()?;
        Ok(&self.characters[idx])
    }

    pub fn unlink(
        &mut self,
        local_id: &str,
        lobby_id: &str,
        actor_id: i64,
        now: u64,
    ) -> Result<bool, CharacterVaultError> {
        let idx = self
            .characters
            .iter()
            .position(|c| c.id == local_id)
            .ok_or_else(|| CharacterVaultError::NotFound(local_id.to_string()))?;
        let before = self.characters[idx].links.len();
        self.characters[idx]
            .links
            .retain(|l| !(l.lobby_id == lobby_id && l.actor_id == actor_id));
        if self.characters[idx].links.len() == before {
            return Ok(false);
        }
        self.characters[idx].updated_at = now;
        self.save()?;
        Ok(true)
    }

    fn save(&self) -> Result<(), CharacterVaultError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = StoredVault {
            characters: self.characters.clone(),
        };
        let json = serde_json::to_vec_pretty(&payload)?;
        fs::write(&self.path, json)?;
        Ok(())
    }
}

fn is_valid_asset_hash(hash: &str) -> bool {
    !hash.is_empty() && hash.len() <= 128 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

fn validate_name(raw: &str) -> Result<String, CharacterVaultError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CharacterVaultError::BlankName);
    }
    Ok(trimmed.to_string())
}

fn json_sheets_equal(a: &str, b: &str) -> bool {
    match (
        serde_json::from_str::<Value>(a),
        serde_json::from_str::<Value>(b),
    ) {
        (Ok(va), Ok(vb)) => va == vb,
        _ => a.trim() == b.trim(),
    }
}

fn generate_hex_id() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    let mut id = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut id, "{byte:02x}");
    }
    id
}

/// Applies an optional JSON patch map onto a mutable sheet JSON string cleanly.
pub fn patch_sheet_value(sheet_json: &str, key: &str, value: Value) -> Result<String, serde_json::Error> {
    let mut map: Map<String, Value> = serde_json::from_str(sheet_json).unwrap_or_default();
    map.insert(key.to_string(), value);
    serde_json::to_string(&Value::Object(map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system_pack::{default_pack_selection, CORTEX_SYSTEM_ID, PATHFINDER_SYSTEM_ID};
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    static VAULT_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_vault_path() -> PathBuf {
        let n = VAULT_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!("rpg_atelier_vault_test_{}_{n}", std::process::id()))
            .join("character_vault.json")
    }

    #[test]
    fn creates_edits_applies_compendium_duplicates_isolates_profiles_and_validates_compatibility() {
        let path = temp_vault_path();
        let _ = fs::remove_dir_all(path.parent().unwrap());

        let mut store = CharacterVaultStore::open(&path).unwrap();
        assert!(matches!(
            store.create("prof_a", "   ", DEFAULT_SYSTEM_ID, default_pack_selection(DEFAULT_SYSTEM_ID).unwrap(), 10),
            Err(CharacterVaultError::BlankName)
        ));

        let sel_2014 = default_pack_selection(DEFAULT_SYSTEM_ID).unwrap();
        let aria = store
            .create("prof_a", "  Aria  ", DEFAULT_SYSTEM_ID, sel_2014, 100)
            .unwrap()
            .clone();
        assert_eq!(aria.name, "Aria");
        assert_eq!(aria.system_id, DEFAULT_SYSTEM_ID);
        assert_eq!(aria.edition.as_deref(), Some("2014"));
        assert_eq!(aria.local_rev, 1);

        let entry = CompendiumEntry {
            id: String::from("sunfire-blade"),
            name: String::from("Sunfire Blade"),
            category: String::from("items"),
            tags: vec![String::from("weapon")],
            summary: String::from("Radiant blade."),
            data: json!({"damage": "1d8"}),
            sheet_patch: Some(
                serde_json::from_value(json!({"str": 18})).unwrap(),
            ),
        };
        let aria = store
            .apply_compendium_entry(&aria.id, "syn-pack", &entry, 120)
            .unwrap()
            .clone();
        assert_eq!(aria.local_rev, 2);
        assert_eq!(aria.compendium_snapshots.len(), 1);
        let sheet_val: Value = serde_json::from_str(&aria.sheet_json).unwrap();
        assert_eq!(sheet_val["str"], 18);

        let pack = aria.compile_pack().unwrap();
        let sheet_map = pack.parse_sheet(&aria.sheet_json);
        let derived = pack.evaluate_derived(&sheet_map).unwrap();
        assert_eq!(derived.get("str_mod"), Some(&4));

        // Compatibility checks: legacy missing edition on dnd5e defaults to 2014.
        assert!(aria.check_campaign_compatibility("dnd5e", None).is_ok());
        assert!(aria.check_campaign_compatibility("dnd5e", Some("2014")).is_ok());
        assert!(matches!(
            aria.check_campaign_compatibility("dnd5e", Some("2024")),
            Err(CharacterVaultError::IncompatibleEdition { .. })
        ));
        assert!(matches!(
            aria.check_campaign_compatibility(PATHFINDER_SYSTEM_ID, None),
            Err(CharacterVaultError::IncompatibleSystem { .. })
        ));

        // Link, then duplicate -> duplicate clears links cleanly.
        let aria = store
            .bind_link(
                &aria.id,
                "lobby_1",
                "Harbor Watch",
                DEFAULT_SYSTEM_ID,
                Some("2014"),
                7,
                1,
                &aria.name,
                &aria.sheet_json,
                130,
            )
            .unwrap()
            .clone();
        assert_eq!(aria.links.len(), 1);

        let copy = store.duplicate(&aria.id, 140).unwrap().clone();
        assert_eq!(copy.name, "Aria (Copy)");
        assert!(copy.links.is_empty());
        assert_eq!(copy.local_rev, 1);

        // Profile isolation & optional setup mismatch warning.
        let cortex_sel = default_pack_selection(CORTEX_SYSTEM_ID).unwrap();
        let jax = store
            .create("prof_b", "Jax", CORTEX_SYSTEM_ID, cortex_sel, 150)
            .unwrap()
            .clone();
        assert_eq!(store.list_for_profile("prof_a").len(), 2);
        assert_eq!(store.list_for_profile("prof_b").len(), 1);
        assert_eq!(store.list_for_profile("prof_b")[0].id, jax.id);

        let mut custom_cortex = default_pack_selection(CORTEX_SYSTEM_ID).unwrap();
        custom_cortex.insert(
            String::from("harm_mod"),
            vec![String::from("stress_six_corrupted")],
        );
        let (_, alt_manifest, _) = assemble_pack(CORTEX_SYSTEM_ID, &custom_cortex).unwrap();
        assert!(jax.setup_mismatch_warning(&alt_manifest).is_some());

        // Reopen persistence and delete check.
        let mut reopened = CharacterVaultStore::open(&path).unwrap();
        assert_eq!(reopened.list_for_profile("prof_a").len(), 2);
        assert!(reopened.delete(&copy.id).unwrap());
        assert_eq!(reopened.list_for_profile("prof_a").len(), 1);
        assert!(!reopened.delete("missing").unwrap());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn tracks_all_four_sync_states_and_unlink_cleanly() {
        let path = temp_vault_path();
        let _ = fs::remove_dir_all(path.parent().unwrap());

        let mut store = CharacterVaultStore::open(&path).unwrap();
        let sel = default_pack_selection(DEFAULT_SYSTEM_ID).unwrap();
        let aria = store
            .create("prof_a", "Aria", DEFAULT_SYSTEM_ID, sel, 100)
            .unwrap()
            .clone();

        // Bind to campaign actor rev 3.
        let base_sheet = aria.sheet_json.clone();
        store
            .bind_link(
                &aria.id,
                "lobby_sync",
                "Timber Vale",
                DEFAULT_SYSTEM_ID,
                Some("2014"),
                42,
                3,
                "Aria",
                &base_sheet,
                110,
            )
            .unwrap();

        assert_eq!(
            store.get(&aria.id).unwrap().sync_status("lobby_sync", 42, 3),
            Some(VaultSyncStatus::Synced)
        );
        assert_eq!(
            store.get(&aria.id).unwrap().sync_status("lobby_sync", 42, 4),
            Some(VaultSyncStatus::CampaignAhead)
        );

        // Edit locally offline -> LocalAhead (remote rev still 3), Diverged (remote rev 4).
        let edited_sheet = patch_sheet_value(&base_sheet, "hp_current", json!(14)).unwrap();
        let updated = store
            .update_sheet(&aria.id, "Aria", &edited_sheet, 120)
            .unwrap()
            .clone();
        assert_eq!(updated.local_rev, 2);
        assert_eq!(
            updated.links[0].last_synced_rev, 3,
            "local edits retain last_synced_rev for three-way sync"
        );
        assert_eq!(
            updated.links[0].last_synced_sheet_json, base_sheet,
            "local edits retain last_synced_sheet_json baseline"
        );
        assert_eq!(
            updated.sync_status("lobby_sync", 42, 3),
            Some(VaultSyncStatus::LocalAhead)
        );
        assert_eq!(
            updated.sync_status("lobby_sync", 42, 4),
            Some(VaultSyncStatus::Diverged)
        );

        // Pull canonical campaign state rev 5 -> resets baseline and becomes Synced.
        let remote_sheet = patch_sheet_value(&base_sheet, "hp_current", json!(19)).unwrap();
        let pulled = store
            .pull_from_campaign(&aria.id, "lobby_sync", 42, 5, "Aria Prime", &remote_sheet, 130)
            .unwrap()
            .clone();
        assert_eq!(pulled.name, "Aria Prime");
        assert_eq!(
            pulled.sync_status("lobby_sync", 42, 5),
            Some(VaultSyncStatus::Synced)
        );

        // Unlink removes link cleanly without deleting character.
        assert!(store.unlink(&aria.id, "lobby_sync", 42, 140).unwrap());
        assert_eq!(store.get(&aria.id).unwrap().sync_status("lobby_sync", 42, 5), None);
        assert!(store.find_by_link("prof_a", "lobby_sync", 42).is_none());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn gm_and_player_vaults_stay_isolated_and_copy_to_profile_transfers_cleanly() {
        let path = temp_vault_path();
        let _ = fs::remove_dir_all(path.parent().unwrap());

        let mut store = CharacterVaultStore::open(&path).unwrap();
        let sel = default_pack_selection(DEFAULT_SYSTEM_ID).unwrap();
        let gm_char = store
            .create(GM_VAULT_PROFILE_ID, "Count Strahd", DEFAULT_SYSTEM_ID, sel.clone(), 10)
            .unwrap()
            .clone();
        let player_char = store
            .create("player_1", "Ser Lyra", DEFAULT_SYSTEM_ID, sel, 20)
            .unwrap()
            .clone();

        assert_eq!(store.list_for_profile(GM_VAULT_PROFILE_ID).len(), 1);
        assert_eq!(store.list_for_profile(GM_VAULT_PROFILE_ID)[0].id, gm_char.id);
        assert_eq!(store.list_for_profile("player_1").len(), 1);
        assert_eq!(store.list_for_profile("player_1")[0].id, player_char.id);

        // Bind gm_char so we also verify cross-vault copy strips campaign links.
        store
            .bind_link(
                &gm_char.id,
                "lobby_1",
                "Barovia",
                DEFAULT_SYSTEM_ID,
                gm_char.edition.as_deref(),
                1,
                1,
                "Count Strahd",
                &gm_char.sheet_json,
                25,
            )
            .unwrap();

        let copied_to_player = store
            .copy_to_profile(&gm_char.id, "player_1", 30)
            .unwrap()
            .clone();
        assert_ne!(copied_to_player.id, gm_char.id);
        assert_eq!(copied_to_player.profile_id, "player_1");
        assert_eq!(copied_to_player.name, "Count Strahd");
        assert!(copied_to_player.links.is_empty());
        assert_eq!(copied_to_player.local_rev, 1);
        assert_eq!(store.list_for_profile("player_1").len(), 2);

        let copied_to_gm = store
            .copy_to_profile(&player_char.id, GM_VAULT_PROFILE_ID, 40)
            .unwrap()
            .clone();
        assert_ne!(copied_to_gm.id, player_char.id);
        assert_eq!(copied_to_gm.profile_id, GM_VAULT_PROFILE_ID);
        assert_eq!(copied_to_gm.name, "Ser Lyra");
        assert_eq!(store.list_for_profile(GM_VAULT_PROFILE_ID).len(), 2);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn legacy_vault_json_without_ddb_fields_loads_with_none() {
        let path = temp_vault_path();
        let dir = path.parent().unwrap();
        let _ = fs::remove_dir_all(dir);
        fs::create_dir_all(dir).unwrap();

        let sel = default_pack_selection(DEFAULT_SYSTEM_ID).unwrap();
        let (_, manifest_json, script_src) = assemble_pack(DEFAULT_SYSTEM_ID, &sel).unwrap();
        let legacy = serde_json::json!({
            "characters": [{
                "id": "legacy1",
                "profile_id": "prof_a",
                "name": "Kestrel",
                "system_id": DEFAULT_SYSTEM_ID,
                "setup_selection": sel,
                "edition": "2014",
                "manifest_json": manifest_json,
                "script_src": script_src,
                "sheet_json": "{}",
                "compendium_snapshots": [],
                "local_rev": 2,
                "links": [],
                "created_at": 100,
                "updated_at": 200
            }]
        });
        fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();

        let store = CharacterVaultStore::open(&path).unwrap();
        let ch = store.get("legacy1").expect("legacy character should load");
        assert!(ch.dndbeyond_source.is_none());
        assert!(ch.portrait_asset_hash.is_none());
        assert!(ch.manifest_json.contains("\"spell_slot_1_max\""));
        assert!(ch.manifest_json.contains("\"pact_slot_max\""));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn dndbeyond_source_and_portrait_persist_duplicate_copy_and_update() {
        let path = temp_vault_path();
        let dir = path.parent().unwrap();
        let _ = fs::remove_dir_all(dir);

        let mut store = CharacterVaultStore::open(&path).unwrap();
        let sel = default_pack_selection(DEFAULT_SYSTEM_ID).unwrap();
        let created = store
            .create("prof_a", "Kestrel", DEFAULT_SYSTEM_ID, sel, 10)
            .unwrap()
            .clone();

        let portrait_bytes = b"png-bytes-fixture".to_vec();
        let portrait_hash = blake3::hash(&portrait_bytes).to_hex().to_string();
        let prepared = PreparedImage {
            hash: portrait_hash.clone(),
            mime: String::from("image/png"),
            width: 64,
            height: 64,
            data: portrait_bytes.clone(),
        };
        let stored_hash = store.store_portrait(&prepared).unwrap();
        assert_eq!(stored_hash, portrait_hash);
        assert_eq!(
            store.load_portrait(&portrait_hash).unwrap(),
            Some(portrait_bytes.clone())
        );
        assert_eq!(store.load_portrait("../secret").unwrap(), None);
        assert!(store
            .store_portrait(&PreparedImage {
                hash: String::from("../escape"),
                mime: String::from("image/png"),
                width: 1,
                height: 1,
                data: vec![1],
            })
            .is_err());

        store
            .bind_link(
                &created.id,
                "lobby_ddb",
                "Frontier",
                DEFAULT_SYSTEM_ID,
                created.edition.as_deref(),
                77,
                3,
                "Kestrel",
                &created.sheet_json,
                15,
            )
            .unwrap();

        let mut updated = created.clone();
        updated.name = String::from("Kestrel Updated");
        updated.sheet_json = String::from(r#"{"level":4}"#);
        updated.portrait_asset_hash = Some(portrait_hash.clone());
        updated.dndbeyond_source = Some(DndBeyondSource {
            character_id: 98765432,
            campaign_id: Some(112233),
            avatar_url: Some(String::from("https://www.dndbeyond.com/avatars/kestrel.png")),
            last_synced_at: Some(20),
            sync_outbound: true,
            sync_inbound: true,
        });
        let applied = store
            .apply_dndbeyond_update(&created.id, updated, 20)
            .unwrap()
            .clone();
        assert_eq!(applied.local_rev, created.local_rev + 1);
        assert_eq!(applied.created_at, created.created_at);
        assert_eq!(applied.links.len(), 1);
        assert_eq!(applied.links[0].actor_id, 77);
        assert_eq!(
            applied.portrait_asset_hash.as_deref(),
            Some(portrait_hash.as_str())
        );
        assert_eq!(
            store
                .find_by_dndbeyond_id("prof_a", 98765432)
                .map(|c| c.id.as_str()),
            Some(created.id.as_str())
        );
        assert!(store.find_by_dndbeyond_id("prof_b", 98765432).is_none());

        // Reload from disk and verify round-trip persistence.
        let mut reloaded = CharacterVaultStore::open(&path).unwrap();
        let persisted = reloaded.get(&created.id).unwrap().clone();
        assert_eq!(persisted.dndbeyond_source, applied.dndbeyond_source);
        assert_eq!(
            persisted.portrait_asset_hash.as_deref(),
            Some(portrait_hash.as_str())
        );

        // Duplicate clears dndbeyond_source and keeps portrait_asset_hash.
        let dup = reloaded.duplicate(&created.id, 30).unwrap().clone();
        assert!(dup.dndbeyond_source.is_none());
        assert_eq!(
            dup.portrait_asset_hash.as_deref(),
            Some(portrait_hash.as_str())
        );

        // copy_to_profile preserves source metadata and resets sync flags to false.
        let copied = reloaded
            .copy_to_profile(&created.id, "prof_b", 40)
            .unwrap()
            .clone();
        let copied_src = copied
            .dndbeyond_source
            .expect("copy_to_profile should preserve dndbeyond_source");
        assert_eq!(copied_src.character_id, 98765432);
        assert_eq!(copied_src.campaign_id, Some(112233));
        assert_eq!(
            copied_src.avatar_url.as_deref(),
            Some("https://www.dndbeyond.com/avatars/kestrel.png")
        );
        assert_eq!(copied_src.last_synced_at, Some(20));
        assert!(!copied_src.sync_outbound);
        assert!(!copied_src.sync_inbound);
        assert_eq!(
            copied.portrait_asset_hash.as_deref(),
            Some(portrait_hash.as_str())
        );

        let _ = fs::remove_dir_all(dir);
    }
}
