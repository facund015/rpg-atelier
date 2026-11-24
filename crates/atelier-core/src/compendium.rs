use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

pub const COMPENDIUM_SCHEMA_VERSION: u32 = 1;
pub const COMPENDIUM_PACK_SCHEMA_JSON: &str =
    include_str!("../../../schemas/compendium-pack.schema.json");
pub const STANDARD_CATEGORIES: &[&str] = &[
    "classes",
    "subclasses",
    "species",
    "ancestries",
    "backgrounds",
    "items",
    "spells",
    "monsters",
    "feats",
    "traits",
    "tables",
];

const MAX_SCAN_DEPTH: usize = 4;
const MAX_ZIP_ENTRY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum CompendiumError {
    #[error("compendium io error at '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid compendium json in '{path}': {source}")]
    Json {
        path: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("invalid compendium archive '{path}': {message}")]
    InvalidArchive { path: String, message: String },
    #[error(
        "unsupported compendium schema version {found} in '{path}' (expected {expected})"
    )]
    UnsupportedSchemaVersion {
        path: String,
        found: u32,
        expected: u32,
    },
    #[error("invalid compendium pack at '{path}': {message}")]
    Validation { path: String, message: String },
    #[error("duplicate compendium pack id '{pack_id}' at '{path}'")]
    DuplicatePackId { pack_id: String, path: String },
    #[error("duplicate entry id '{entry_id}' in pack '{pack_id}' ({file})")]
    DuplicateEntryId {
        pack_id: String,
        entry_id: String,
        file: String,
    },
}

fn default_pack_version() -> String {
    String::from("1.0.0")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompendiumManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub system_id: String,
    #[serde(default = "default_pack_version")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub categories: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompendiumEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub data: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet_patch: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoadedCompendiumPack {
    pub manifest: CompendiumManifest,
    pub origin: PathBuf,
    pub entries: Vec<CompendiumEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndexedCompendiumEntry {
    pub pack_id: String,
    pub pack_name: String,
    pub pack_version: String,
    pub system_id: String,
    pub edition: Option<String>,
    pub source: Option<String>,
    pub entry: CompendiumEntry,
    search_blob: String,
}

impl IndexedCompendiumEntry {
    pub fn composite_key(&self) -> String {
        format!("{}:{}", self.pack_id, self.entry.id)
    }

    pub fn matches_context(&self, system_id: Option<&str>, edition: Option<&str>) -> bool {
        if let Some(sys) = system_id.map(str::trim).filter(|s| !s.is_empty()) {
            if !self.system_id.trim().eq_ignore_ascii_case(sys) {
                return false;
            }
        }
        if let Some(ed) = edition.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(pack_ed) = self.edition.as_deref().map(str::trim).filter(|s| !s.is_empty())
            {
                if !pack_ed.eq_ignore_ascii_case(ed) {
                    return false;
                }
            }
        }
        true
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct CompendiumQuery<'a> {
    pub system_id: Option<&'a str>,
    pub edition: Option<&'a str>,
    pub category: Option<&'a str>,
    pub search: &'a str,
}

/// Returns the OS-standard directory where imported external compendium packs are stored.
pub fn default_compendiums_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|h| PathBuf::from(h).join("Library/Application Support"))
        .unwrap_or_else(std::env::temp_dir);

    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("APPDATA").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local/share"))
        })
        .unwrap_or_else(std::env::temp_dir);

    base.join("rpg-atelier").join("compendiums")
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CompendiumItemStatus {
    pub path: PathBuf,
    pub name: String,
    pub is_archive: bool,
    pub system_ids: Vec<String>,
    pub editions: Vec<String>,
    pub pack_count: usize,
    pub entry_count: usize,
    pub pack_ids: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompendiumImportReport {
    pub imported: Vec<String>,
    pub errors: Vec<(PathBuf, String)>,
}

#[derive(Debug, Default, Clone)]
pub struct CompendiumRegistry {
    packs: Vec<CompendiumManifest>,
    entries: Vec<IndexedCompendiumEntry>,
    item_statuses: Vec<CompendiumItemStatus>,
}

impl CompendiumRegistry {
    /// Loads and indexes valid pack folders and `.zip` archives inside `root` (and per-system subfolders).
    pub fn reload_from_dir(root: &Path) -> Self {
        let mut registry = Self::default();
        if !root.is_dir() {
            return registry;
        }
        let mut children = sorted_visible_children(root);
        children.sort();

        let mut seen_pack_ids = HashSet::new();
        for child_path in children {
            if child_path.is_file() || child_path.join("pack.json").is_file() {
                scan_compendium_item(&mut registry, &mut seen_pack_ids, child_path, None);
            } else if child_path.is_dir() {
                let bucket_name = child_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string);
                let sub_children = sorted_visible_children(&child_path);
                for sub_path in sub_children {
                    scan_compendium_item(
                        &mut registry,
                        &mut seen_pack_ids,
                        sub_path,
                        bucket_name.as_deref(),
                    );
                }
            }
        }

        registry.entries.sort_by(|a, b| {
            a.entry
                .name
                .to_ascii_lowercase()
                .cmp(&b.entry.name.to_ascii_lowercase())
                .then_with(|| a.pack_id.cmp(&b.pack_id))
                .then_with(|| a.entry.id.cmp(&b.entry.id))
        });
        registry
    }

    pub fn from_loaded_packs(packs: Vec<LoadedCompendiumPack>) -> Result<Self, CompendiumError> {
        let mut registry = Self::default();
        let mut seen_pack_ids = HashSet::new();
        for pack in packs {
            if !seen_pack_ids.insert(pack.manifest.id.clone()) {
                return Err(CompendiumError::DuplicatePackId {
                    pack_id: pack.manifest.id,
                    path: pack.origin.display().to_string(),
                });
            }
            registry.push_loaded_pack(pack);
        }
        registry.entries.sort_by(|a, b| {
            a.entry
                .name
                .to_ascii_lowercase()
                .cmp(&b.entry.name.to_ascii_lowercase())
                .then_with(|| a.pack_id.cmp(&b.pack_id))
                .then_with(|| a.entry.id.cmp(&b.entry.id))
        });
        Ok(registry)
    }

    fn push_loaded_pack(&mut self, pack: LoadedCompendiumPack) {
        let manifest = pack.manifest;
        for entry in pack.entries {
            let search_blob = build_search_blob(&manifest, &entry);
            self.entries.push(IndexedCompendiumEntry {
                pack_id: manifest.id.clone(),
                pack_name: manifest.name.clone(),
                pack_version: manifest.version.clone(),
                system_id: manifest.system_id.clone(),
                edition: manifest.edition.clone(),
                source: manifest.source.clone(),
                entry,
                search_blob,
            });
        }
        self.packs.push(manifest);
    }

    pub fn packs(&self) -> &[CompendiumManifest] {
        &self.packs
    }

    pub fn entries(&self) -> &[IndexedCompendiumEntry] {
        &self.entries
    }

    pub fn item_statuses(&self) -> &[CompendiumItemStatus] {
        &self.item_statuses
    }

    pub fn total_packs(&self) -> usize {
        self.packs.len()
    }

    pub fn total_entries(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, pack_id: &str, entry_id: &str) -> Option<&IndexedCompendiumEntry> {
        self.entries
            .iter()
            .find(|item| item.pack_id == pack_id && item.entry.id == entry_id)
    }

    pub fn query(&self, q: &CompendiumQuery<'_>) -> Vec<&IndexedCompendiumEntry> {
        let tokens: Vec<String> = q
            .search
            .split_whitespace()
            .map(str::to_ascii_lowercase)
            .filter(|t| !t.is_empty())
            .collect();
        let cat_filter = q.category.map(str::trim).filter(|c| !c.is_empty());

        self.entries
            .iter()
            .filter(|item| item.matches_context(q.system_id, q.edition))
            .filter(|item| {
                cat_filter.is_none_or(|cat| item.entry.category.eq_ignore_ascii_case(cat))
            })
            .filter(|item| {
                tokens
                    .iter()
                    .all(|tok| item.search_blob.contains(tok.as_str()))
            })
            .collect()
    }

    pub fn categories_for(&self, system_id: Option<&str>, edition: Option<&str>) -> Vec<String> {
        let mut cats = BTreeSet::new();
        for item in &self.entries {
            if item.matches_context(system_id, edition) {
                cats.insert(item.entry.category.clone());
            }
        }
        cats.into_iter().collect()
    }
}

/// Validates and copies selected compendium folders or `.zip` archives into `dest_root`.
pub fn import_compendium_sources(
    dest_root: &Path,
    sources: &[PathBuf],
) -> CompendiumImportReport {
    let mut report = CompendiumImportReport::default();
    if let Err(source) = fs::create_dir_all(dest_root) {
        report.errors.push((
            dest_root.to_path_buf(),
            CompendiumError::Io {
                path: dest_root.display().to_string(),
                source,
            }
            .to_string(),
        ));
        return report;
    }

    for src in sources {
        if let Err(err) = load_packs_from_path(src) {
            report.errors.push((src.clone(), err.to_string()));
            continue;
        }
        if src.is_file() {
            match copy_zip_into_dest(src, dest_root) {
                Ok(label) => report.imported.push(label),
                Err(err) => report.errors.push((src.clone(), err.to_string())),
            }
            continue;
        }
        if src.join("pack.json").is_file() {
            match copy_pack_dir_into_dest(src, dest_root) {
                Ok(pack_id) => report.imported.push(pack_id),
                Err(err) => report.errors.push((src.clone(), err.to_string())),
            }
            continue;
        }

        let mut pack_dirs = Vec::new();
        let mut zip_files = Vec::new();
        if let Err(err) = discover_pack_sources(src, 0, &mut pack_dirs, &mut zip_files) {
            report.errors.push((src.clone(), err.to_string()));
            continue;
        }
        for pack_dir in pack_dirs {
            match copy_pack_dir_into_dest(&pack_dir, dest_root) {
                Ok(pack_id) => report.imported.push(pack_id),
                Err(err) => report.errors.push((pack_dir, err.to_string())),
            }
        }
        for zip_path in zip_files {
            match copy_zip_into_dest(&zip_path, dest_root) {
                Ok(label) => report.imported.push(label),
                Err(err) => report.errors.push((zip_path, err.to_string())),
            }
        }
    }

    report
}

/// Removes an installed pack folder or `.zip` inside `dest_root` (top-level or per-system subfolder).
pub fn remove_compendium_item(
    dest_root: &Path,
    item_path: &Path,
) -> Result<bool, CompendiumError> {
    if !item_path.exists() {
        return Ok(false);
    }
    let canon_root = fs::canonicalize(dest_root).map_err(|source| CompendiumError::Io {
        path: dest_root.display().to_string(),
        source,
    })?;
    let canon_item = fs::canonicalize(item_path).map_err(|source| CompendiumError::Io {
        path: item_path.display().to_string(),
        source,
    })?;
    let is_depth_1 = canon_item.parent() == Some(canon_root.as_path());
    let is_depth_2 = canon_item.parent().and_then(Path::parent) == Some(canon_root.as_path());
    if !is_depth_1 && !is_depth_2 {
        return Err(CompendiumError::Validation {
            path: item_path.display().to_string(),
            message: String::from("item is outside the default compendium directory"),
        });
    }
    if canon_item.is_dir() {
        fs::remove_dir_all(&canon_item).map_err(|source| CompendiumError::Io {
            path: canon_item.display().to_string(),
            source,
        })?;
    } else {
        fs::remove_file(&canon_item).map_err(|source| CompendiumError::Io {
            path: canon_item.display().to_string(),
            source,
        })?;
    }
    if is_depth_2 {
        if let Some(system_dir) = canon_item.parent() {
            if fs::read_dir(system_dir)
                .map(|mut it| it.next().is_none())
                .unwrap_or(false)
            {
                let _ = fs::remove_dir(system_dir);
            }
        }
    }
    Ok(true)
}

fn sorted_visible_children(dir: &Path) -> Vec<PathBuf> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut children: Vec<PathBuf> = read_dir
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.starts_with('.'))
        })
        .collect();
    children.sort();
    children
}

fn scan_compendium_item(
    registry: &mut CompendiumRegistry,
    seen_pack_ids: &mut HashSet<String>,
    item_path: PathBuf,
    fallback_system: Option<&str>,
) {
    let name = item_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| item_path.display().to_string());
    let mut status = CompendiumItemStatus {
        path: item_path.clone(),
        name,
        is_archive: item_path.is_file(),
        ..Default::default()
    };
    let mut sys_set = BTreeSet::new();
    let mut ed_set = BTreeSet::new();
    match load_packs_from_path(&item_path) {
        Ok(loaded_packs) => {
            let mut dup_err: Option<String> = None;
            let mut accepted = Vec::with_capacity(loaded_packs.len());
            for pack in loaded_packs {
                sys_set.insert(pack.manifest.system_id.clone());
                if let Some(ed) = pack
                    .manifest
                    .edition
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    ed_set.insert(ed.to_string());
                }
                if !seen_pack_ids.insert(pack.manifest.id.clone()) {
                    dup_err = Some(format!(
                        "duplicate compendium pack id '{}'",
                        pack.manifest.id
                    ));
                    continue;
                }
                accepted.push(pack);
            }
            for pack in accepted {
                status.pack_count += 1;
                status.entry_count += pack.entries.len();
                status.pack_ids.push(pack.manifest.id.clone());
                registry.push_loaded_pack(pack);
            }
            status.error = dup_err;
        }
        Err(err) => {
            status.error = Some(err.to_string());
            if let Some(sys) = fallback_system.filter(|s| !s.is_empty() && *s != "_multi") {
                sys_set.insert(sys.to_string());
            }
        }
    }
    status.system_ids = sys_set.into_iter().collect();
    status.editions = ed_set.into_iter().collect();
    registry.item_statuses.push(status);
}

fn sanitize_system_bucket(system_id: &str) -> String {
    let mut out = String::with_capacity(system_id.len());
    for ch in system_id.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_') && !out.is_empty() {
            out.push(ch);
        }
    }
    if out.is_empty() || out == "_multi" {
        String::from("other")
    } else {
        out
    }
}

fn copy_zip_into_dest(src: &Path, dest_root: &Path) -> Result<String, CompendiumError> {
    let packs = load_packs_from_zip(src)?;
    let systems: BTreeSet<String> = packs
        .iter()
        .map(|p| sanitize_system_bucket(&p.manifest.system_id))
        .collect();
    let bucket = if systems.len() == 1 {
        systems.into_iter().next().unwrap_or_else(|| String::from("other"))
    } else {
        String::from("_multi")
    };
    let bucket_dir = dest_root.join(bucket);
    fs::create_dir_all(&bucket_dir).map_err(|source| CompendiumError::Io {
        path: bucket_dir.display().to_string(),
        source,
    })?;

    let file_name = src.file_name().ok_or_else(|| CompendiumError::Validation {
        path: src.display().to_string(),
        message: String::from("missing archive file name"),
    })?;
    let label = file_name.to_string_lossy().to_string();
    let dest = bucket_dir.join(file_name);
    if paths_same_location(src, &dest) {
        return Ok(label);
    }
    let staging = bucket_dir.join(format!(".tmp-import-{}-{}", std::process::id(), label));
    let _ = fs::remove_file(&staging);
    if let Err(source) = fs::copy(src, &staging) {
        let _ = fs::remove_file(&staging);
        return Err(CompendiumError::Io {
            path: staging.display().to_string(),
            source,
        });
    }
    if let Err(err) = replace_dest_from_staging(&staging, &dest) {
        let _ = fs::remove_file(&staging);
        return Err(err);
    }
    Ok(label)
}

fn copy_pack_dir_into_dest(src: &Path, dest_root: &Path) -> Result<String, CompendiumError> {
    let pack = load_pack_from_dir(src)?;
    let pack_id = pack.manifest.id;
    let bucket_dir = dest_root.join(sanitize_system_bucket(&pack.manifest.system_id));
    fs::create_dir_all(&bucket_dir).map_err(|source| CompendiumError::Io {
        path: bucket_dir.display().to_string(),
        source,
    })?;
    let dest = bucket_dir.join(&pack_id);
    if paths_same_location(src, &dest) {
        return Ok(pack_id);
    }
    if let Ok(canon_src) = fs::canonicalize(src) {
        if let Ok(canon_bucket) = fs::canonicalize(&bucket_dir) {
            if canon_bucket.join(&pack_id).starts_with(&canon_src) {
                return Err(CompendiumError::Validation {
                    path: src.display().to_string(),
                    message: String::from("cannot copy a directory into itself"),
                });
            }
        }
    }
    let staging = bucket_dir.join(format!(".tmp-import-{}-{}", pack_id, std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    if let Err(err) = copy_dir_filtered(src, &staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }
    if let Err(err) = replace_dest_from_staging(&staging, &dest) {
        let _ = fs::remove_dir_all(&staging);
        return Err(err);
    }
    Ok(pack_id)
}

fn copy_dir_filtered(src: &Path, dst: &Path) -> Result<(), CompendiumError> {
    fs::create_dir_all(dst).map_err(|source| CompendiumError::Io {
        path: dst.display().to_string(),
        source,
    })?;
    let entries = fs::read_dir(src).map_err(|source| CompendiumError::Io {
        path: src.display().to_string(),
        source,
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|source| CompendiumError::Io {
            path: src.display().to_string(),
            source,
        })?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let file_type = entry.file_type().map_err(|source| CompendiumError::Io {
            path: entry.path().display().to_string(),
            source,
        })?;
        if file_type.is_symlink() {
            continue;
        }
        let child_src = entry.path();
        let child_dst = dst.join(name);
        if file_type.is_dir() {
            copy_dir_filtered(&child_src, &child_dst)?;
        } else if file_type.is_file() {
            fs::copy(&child_src, &child_dst).map_err(|source| CompendiumError::Io {
                path: child_dst.display().to_string(),
                source,
            })?;
        }
    }
    Ok(())
}

fn replace_dest_from_staging(staging: &Path, dest: &Path) -> Result<(), CompendiumError> {
    if dest.exists() {
        if dest.is_dir() {
            fs::remove_dir_all(dest).map_err(|source| CompendiumError::Io {
                path: dest.display().to_string(),
                source,
            })?;
        } else {
            fs::remove_file(dest).map_err(|source| CompendiumError::Io {
                path: dest.display().to_string(),
                source,
            })?;
        }
    }
    fs::rename(staging, dest).map_err(|source| CompendiumError::Io {
        path: dest.display().to_string(),
        source,
    })?;
    Ok(())
}

fn paths_same_location(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => normalize_path(a) == normalize_path(b),
    }
}

/// Loads one or more validated compendium packs from a directory, source tree, or `.zip` archive.
pub fn load_packs_from_path(path: impl AsRef<Path>) -> Result<Vec<LoadedCompendiumPack>, CompendiumError> {
    let path = path.as_ref();
    let meta = fs::metadata(path).map_err(|source| CompendiumError::Io {
        path: path.display().to_string(),
        source,
    })?;

    if meta.is_file() {
        let is_zip = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if !is_zip {
            return Err(CompendiumError::Validation {
                path: path.display().to_string(),
                message: String::from("compendium mount file must be a .zip archive"),
            });
        }
        return load_packs_from_zip(path);
    }

    if !meta.is_dir() {
        return Err(CompendiumError::Validation {
            path: path.display().to_string(),
            message: String::from("compendium path must be a directory or .zip archive"),
        });
    }

    if path.join("pack.json").is_file() {
        return Ok(vec![load_pack_from_dir(path)?]);
    }

    let mut pack_dirs = Vec::new();
    let mut zip_files = Vec::new();
    discover_pack_sources(path, 0, &mut pack_dirs, &mut zip_files)?;
    if pack_dirs.is_empty() && zip_files.is_empty() {
        return Err(CompendiumError::Validation {
            path: path.display().to_string(),
            message: String::from("no pack.json manifest or .zip pack archive found"),
        });
    }

    let mut packs = Vec::new();
    let mut seen_ids = HashSet::new();
    for dir in pack_dirs {
        let pack = load_pack_from_dir(&dir)?;
        if !seen_ids.insert(pack.manifest.id.clone()) {
            return Err(CompendiumError::DuplicatePackId {
                pack_id: pack.manifest.id,
                path: dir.display().to_string(),
            });
        }
        packs.push(pack);
    }
    for zip_path in zip_files {
        for pack in load_packs_from_zip(&zip_path)? {
            if !seen_ids.insert(pack.manifest.id.clone()) {
                return Err(CompendiumError::DuplicatePackId {
                    pack_id: pack.manifest.id,
                    path: zip_path.display().to_string(),
                });
            }
            packs.push(pack);
        }
    }
    Ok(packs)
}

fn discover_pack_sources(
    dir: &Path,
    depth: usize,
    pack_dirs: &mut Vec<PathBuf>,
    zip_files: &mut Vec<PathBuf>,
) -> Result<(), CompendiumError> {
    if depth > MAX_SCAN_DEPTH {
        return Ok(());
    }
    let mut children = fs::read_dir(dir)
        .map_err(|source| CompendiumError::Io {
            path: dir.display().to_string(),
            source,
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|source| CompendiumError::Io {
            path: dir.display().to_string(),
            source,
        })?;
    children.sort_by_key(|entry| entry.file_name());

    for entry in children {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        let child_path = entry.path();
        if child_path.is_dir() {
            if child_path.join("pack.json").is_file() {
                pack_dirs.push(child_path);
            } else {
                discover_pack_sources(&child_path, depth + 1, pack_dirs, zip_files)?;
            }
        } else if child_path.is_file()
            && child_path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            zip_files.push(child_path);
        }
    }
    Ok(())
}

fn load_pack_from_dir(dir: &Path) -> Result<LoadedCompendiumPack, CompendiumError> {
    let manifest_path = dir.join("pack.json");
    let manifest_bytes = fs::read(&manifest_path).map_err(|source| CompendiumError::Io {
        path: manifest_path.display().to_string(),
        source,
    })?;
    let manifest_display = manifest_path.display().to_string();
    let manifest = parse_and_validate_manifest(&manifest_bytes, &manifest_display)?;

    let mut entries = Vec::new();
    let mut seen_entry_ids = HashSet::new();
    for (category_key, rel_path) in &manifest.categories {
        let entry_path = resolve_safe_relative_path(dir, rel_path, &manifest_display)?;
        let entry_display = entry_path.display().to_string();
        let bytes = fs::read(&entry_path).map_err(|source| CompendiumError::Io {
            path: entry_display.clone(),
            source,
        })?;
        append_validated_category_entries(
            &manifest.id,
            category_key,
            &entry_display,
            &bytes,
            &mut seen_entry_ids,
            &mut entries,
        )?;
    }

    Ok(LoadedCompendiumPack {
        manifest,
        origin: dir.to_path_buf(),
        entries,
    })
}

fn load_packs_from_zip(zip_path: &Path) -> Result<Vec<LoadedCompendiumPack>, CompendiumError> {
    let zip_display = zip_path.display().to_string();
    let bytes = fs::read(zip_path).map_err(|source| CompendiumError::Io {
        path: zip_display.clone(),
        source,
    })?;
    let archive = ZipArchive::parse(&bytes, &zip_display)?;

    let mut manifest_names: Vec<String> = archive
        .entries
        .keys()
        .filter(|name| *name == "pack.json" || name.ends_with("/pack.json"))
        .cloned()
        .collect();
    manifest_names.sort();

    if manifest_names.is_empty() {
        return Err(CompendiumError::Validation {
            path: zip_display,
            message: String::from("zip archive does not contain pack.json"),
        });
    }

    let mut packs = Vec::with_capacity(manifest_names.len());
    let mut seen_pack_ids = HashSet::new();

    for manifest_name in manifest_names {
        let full_manifest_path = format!("{zip_display}!/{manifest_name}");
        let manifest_bytes = archive.read_entry(&manifest_name, &zip_display)?;
        let manifest = parse_and_validate_manifest(&manifest_bytes, &full_manifest_path)?;
        if !seen_pack_ids.insert(manifest.id.clone()) {
            return Err(CompendiumError::DuplicatePackId {
                pack_id: manifest.id,
                path: full_manifest_path,
            });
        }

        let base_dir = manifest_name
            .rsplit_once('/')
            .map(|(dir, _)| dir)
            .unwrap_or("");
        let mut entries = Vec::new();
        let mut seen_entry_ids = HashSet::new();

        for (category_key, rel_path) in &manifest.categories {
            let clean_rel = clean_relative_json_path(rel_path, &full_manifest_path)?;
            let archive_entry_name = if base_dir.is_empty() {
                clean_rel
            } else {
                format!("{base_dir}/{clean_rel}")
            };
            let entry_display = format!("{zip_display}!/{archive_entry_name}");
            let entry_bytes = archive.read_entry(&archive_entry_name, &zip_display)?;
            append_validated_category_entries(
                &manifest.id,
                category_key,
                &entry_display,
                &entry_bytes,
                &mut seen_entry_ids,
                &mut entries,
            )?;
        }

        packs.push(LoadedCompendiumPack {
            manifest,
            origin: zip_path.to_path_buf(),
            entries,
        });
    }

    Ok(packs)
}

fn parse_and_validate_manifest(
    bytes: &[u8],
    path_display: &str,
) -> Result<CompendiumManifest, CompendiumError> {
    let manifest: CompendiumManifest =
        serde_json::from_slice(bytes).map_err(|source| CompendiumError::Json {
            path: path_display.to_string(),
            source,
        })?;
    if manifest.schema_version != COMPENDIUM_SCHEMA_VERSION {
        return Err(CompendiumError::UnsupportedSchemaVersion {
            path: path_display.to_string(),
            found: manifest.schema_version,
            expected: COMPENDIUM_SCHEMA_VERSION,
        });
    }
    if !is_valid_pack_id(&manifest.id) {
        return Err(CompendiumError::Validation {
            path: path_display.to_string(),
            message: format!(
                "pack id '{}' must match ^[a-z0-9][a-z0-9_-]*$",
                manifest.id
            ),
        });
    }
    if manifest.name.trim().is_empty() {
        return Err(CompendiumError::Validation {
            path: path_display.to_string(),
            message: String::from("pack name must not be blank"),
        });
    }
    if manifest.system_id.trim().is_empty() {
        return Err(CompendiumError::Validation {
            path: path_display.to_string(),
            message: String::from("system_id must not be blank"),
        });
    }
    if manifest.categories.is_empty() {
        return Err(CompendiumError::Validation {
            path: path_display.to_string(),
            message: String::from("pack manifest must declare at least one category file"),
        });
    }
    for (category_key, rel_path) in &manifest.categories {
        if category_key.trim().is_empty() {
            return Err(CompendiumError::Validation {
                path: path_display.to_string(),
                message: String::from("category key must not be blank"),
            });
        }
        let _ = clean_relative_json_path(rel_path, path_display)?;
    }
    Ok(manifest)
}

fn append_validated_category_entries(
    pack_id: &str,
    category_key: &str,
    file_display: &str,
    bytes: &[u8],
    seen_entry_ids: &mut HashSet<String>,
    out: &mut Vec<CompendiumEntry>,
) -> Result<(), CompendiumError> {
    let parsed: Vec<CompendiumEntry> =
        serde_json::from_slice(bytes).map_err(|source| CompendiumError::Json {
            path: file_display.to_string(),
            source,
        })?;
    for mut entry in parsed {
        if entry.id.trim().is_empty() {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: String::from("compendium entry id must not be blank"),
            });
        }
        if entry.name.trim().is_empty() {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: format!("entry '{}' name must not be blank", entry.id),
            });
        }
        if entry.category.trim().is_empty() {
            entry.category = category_key.to_string();
        } else if !entry.category.trim().eq_ignore_ascii_case(category_key) {
            return Err(CompendiumError::Validation {
                path: file_display.to_string(),
                message: format!(
                    "entry '{}' category '{}' does not match manifest category '{}'",
                    entry.id, entry.category, category_key
                ),
            });
        }
        if !seen_entry_ids.insert(entry.id.clone()) {
            return Err(CompendiumError::DuplicateEntryId {
                pack_id: pack_id.to_string(),
                entry_id: entry.id,
                file: file_display.to_string(),
            });
        }
        out.push(entry);
    }
    Ok(())
}

fn is_valid_pack_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_lowercase() || first.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

fn clean_relative_json_path(raw: &str, context_path: &str) -> Result<String, CompendiumError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || !trimmed.ends_with(".json")
    {
        return Err(CompendiumError::Validation {
            path: context_path.to_string(),
            message: format!("category path '{raw}' must be a relative .json path"),
        });
    }
    let rel = Path::new(trimmed);
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => parts.push(seg.to_string_lossy().to_string()),
            Component::CurDir => {}
            _ => {
                return Err(CompendiumError::Validation {
                    path: context_path.to_string(),
                    message: format!("category path '{raw}' must not escape pack root"),
                });
            }
        }
    }
    if parts.is_empty() {
        return Err(CompendiumError::Validation {
            path: context_path.to_string(),
            message: format!("category path '{raw}' must not be empty"),
        });
    }
    Ok(parts.join("/"))
}

fn resolve_safe_relative_path(
    root: &Path,
    raw: &str,
    context_path: &str,
) -> Result<PathBuf, CompendiumError> {
    let rel = clean_relative_json_path(raw, context_path)?;
    Ok(root.join(rel))
}

fn build_search_blob(manifest: &CompendiumManifest, entry: &CompendiumEntry) -> String {
    let mut parts = vec![
        entry.name.to_ascii_lowercase(),
        entry.id.to_ascii_lowercase(),
        entry.category.to_ascii_lowercase(),
        entry.summary.to_ascii_lowercase(),
        manifest.name.to_ascii_lowercase(),
    ];
    if let Some(source) = &manifest.source {
        parts.push(source.to_ascii_lowercase());
    }
    for tag in &entry.tags {
        parts.push(tag.to_ascii_lowercase());
    }
    parts.join(" ")
}

/// Applies a compendium entry's declarative `sheet_patch` (or category fallback) and records provenance.
pub fn apply_entry_to_sheet(
    sheet: &mut Map<String, Value>,
    pack_id: &str,
    entry: &CompendiumEntry,
) {
    if let Some(patch) = &entry.sheet_patch {
        for (key, value) in patch {
            match (sheet.get_mut(key), value) {
                (Some(Value::Array(existing)), Value::Array(addition)) => {
                    for item in addition {
                        if !existing.contains(item) {
                            existing.push(item.clone());
                        }
                    }
                }
                _ => {
                    sheet.insert(key.clone(), value.clone());
                }
            }
        }
    } else {
        match entry.category.as_str() {
            "classes" => {
                let target_key = if sheet.contains_key("class_name") {
                    "class_name"
                } else {
                    "class"
                };
                sheet.insert(target_key.to_string(), Value::String(entry.name.clone()));
            }
            "subclasses" => {
                sheet.insert(String::from("subclass"), Value::String(entry.name.clone()));
            }
            "species" | "ancestries" => {
                let target_key = if sheet.contains_key("species") {
                    "species"
                } else if sheet.contains_key("race") {
                    "race"
                } else if sheet.contains_key("ancestry") || entry.category == "ancestries" {
                    "ancestry"
                } else {
                    "species"
                };
                sheet.insert(target_key.to_string(), Value::String(entry.name.clone()));
            }
            "backgrounds" => {
                sheet.insert(String::from("background"), Value::String(entry.name.clone()));
            }
            "items" => {
                append_sheet_note(sheet, "inventory_notes", &entry.name);
            }
            "spells" => {
                append_sheet_note(sheet, "spell_notes", &entry.name);
            }
            "feats" | "traits" => {
                let target_key = if sheet.contains_key("general_feats") {
                    "general_feats"
                } else if sheet.contains_key("feats_notes") {
                    "feats_notes"
                } else if sheet.contains_key("feat_notes") {
                    "feat_notes"
                } else {
                    "features_notes"
                };
                append_sheet_note(sheet, target_key, &entry.name);
            }
            _ => {}
        }
    }

    let snapshot_id = format!("{pack_id}:{}", entry.id);
    let mut refs = sheet
        .get("_compendium_refs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let already_recorded = refs
        .iter()
        .any(|r| r.get("snapshot_id").and_then(|v| v.as_str()) == Some(snapshot_id.as_str()));
    if !already_recorded {
        let mut provenance = Map::new();
        provenance.insert(String::from("snapshot_id"), Value::String(snapshot_id));
        provenance.insert(String::from("pack_id"), Value::String(pack_id.to_string()));
        provenance.insert(String::from("entry_id"), Value::String(entry.id.clone()));
        provenance.insert(
            String::from("category"),
            Value::String(entry.category.clone()),
        );
        provenance.insert(String::from("name"), Value::String(entry.name.clone()));
        refs.push(Value::Object(provenance));
        sheet.insert(String::from("_compendium_refs"), Value::Array(refs));
    }
}

fn append_sheet_note(sheet: &mut Map<String, Value>, key: &str, entry_name: &str) {
    let existing = sheet
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim();
    if existing.is_empty() {
        sheet.insert(key.to_string(), Value::String(entry_name.to_string()));
        return;
    }
    let already_present = existing
        .split([',', '\n'])
        .map(str::trim)
        .any(|item| item == entry_name);
    if !already_present {
        sheet.insert(
            key.to_string(),
            Value::String(format!("{existing}, {entry_name}")),
        );
    }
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

struct ZipEntryMeta {
    compression_method: u16,
    compressed_size: usize,
    uncompressed_size: usize,
    local_header_offset: usize,
}

struct ZipArchive<'a> {
    data: &'a [u8],
    entries: HashMap<String, ZipEntryMeta>,
}

impl<'a> ZipArchive<'a> {
    fn parse(data: &'a [u8], archive_path: &str) -> Result<Self, CompendiumError> {
        let eocd_pos = find_eocd(data).ok_or_else(|| CompendiumError::InvalidArchive {
            path: archive_path.to_string(),
            message: String::from("missing zip end-of-central-directory record"),
        })?;
        let total_entries = read_u16_le(data, eocd_pos + 10) as usize;
        let cd_size = read_u32_le(data, eocd_pos + 12) as usize;
        let cd_offset = read_u32_le(data, eocd_pos + 16) as usize;
        if total_entries == u16::MAX as usize
            || cd_size == u32::MAX as usize
            || cd_offset == u32::MAX as usize
        {
            return Err(CompendiumError::InvalidArchive {
                path: archive_path.to_string(),
                message: String::from("ZIP64 archives are not supported"),
            });
        }
        let Some(cd_end) = cd_offset.checked_add(cd_size) else {
            return Err(CompendiumError::InvalidArchive {
                path: archive_path.to_string(),
                message: String::from("central directory size overflow"),
            });
        };
        if cd_end > eocd_pos || cd_end > data.len() {
            return Err(CompendiumError::InvalidArchive {
                path: archive_path.to_string(),
                message: String::from("truncated central directory"),
            });
        }

        let mut cursor = cd_offset;
        let mut entries = HashMap::with_capacity(total_entries);
        for _ in 0..total_entries {
            if cursor + 46 > cd_end || data[cursor..cursor + 4] != [0x50, 0x4b, 0x01, 0x02] {
                return Err(CompendiumError::InvalidArchive {
                    path: archive_path.to_string(),
                    message: String::from("corrupt central directory header"),
                });
            }
            let flags = read_u16_le(data, cursor + 8);
            if (flags & 0x0001) != 0 {
                return Err(CompendiumError::InvalidArchive {
                    path: archive_path.to_string(),
                    message: String::from("encrypted zip archives are not supported"),
                });
            }
            let compression_method = read_u16_le(data, cursor + 10);
            let compressed_size = read_u32_le(data, cursor + 20) as usize;
            let uncompressed_size = read_u32_le(data, cursor + 24) as usize;
            let name_len = read_u16_le(data, cursor + 28) as usize;
            let extra_len = read_u16_le(data, cursor + 30) as usize;
            let comment_len = read_u16_le(data, cursor + 32) as usize;
            let local_header_offset = read_u32_le(data, cursor + 42) as usize;

            let name_start = cursor + 46;
            let name_end = name_start + name_len;
            let next_cursor = name_end + extra_len + comment_len;
            if next_cursor > cd_end {
                return Err(CompendiumError::InvalidArchive {
                    path: archive_path.to_string(),
                    message: String::from("truncated central directory filename"),
                });
            }

            let raw_name =
                std::str::from_utf8(&data[name_start..name_end]).map_err(|_| {
                    CompendiumError::InvalidArchive {
                        path: archive_path.to_string(),
                        message: String::from("non-UTF-8 entry name in zip archive"),
                    }
                })?;
            let normalized = raw_name.replace('\\', "/");
            let clean = normalized.trim_start_matches("./");
            if !clean.ends_with('/') && !clean.is_empty() {
                entries.insert(
                    clean.to_string(),
                    ZipEntryMeta {
                        compression_method,
                        compressed_size,
                        uncompressed_size,
                        local_header_offset,
                    },
                );
            }
            cursor = next_cursor;
        }

        Ok(Self { data, entries })
    }

    fn read_entry(&self, name: &str, archive_path: &str) -> Result<Vec<u8>, CompendiumError> {
        let Some(meta) = self.entries.get(name) else {
            return Err(CompendiumError::Validation {
                path: format!("{archive_path}!/{name}"),
                message: format!("missing file '{name}' in zip archive"),
            });
        };
        if meta.uncompressed_size > MAX_ZIP_ENTRY_BYTES {
            return Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("archive entry '{name}' exceeds size limit"),
            });
        }
        let off = meta.local_header_offset;
        if off + 30 > self.data.len() || self.data[off..off + 4] != [0x50, 0x4b, 0x03, 0x04] {
            return Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("corrupt local header for '{name}'"),
            });
        }
        let name_len = read_u16_le(self.data, off + 26) as usize;
        let extra_len = read_u16_le(self.data, off + 28) as usize;
        let data_start = off + 30 + name_len + extra_len;
        let Some(data_end) = data_start.checked_add(meta.compressed_size) else {
            return Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("overflow reading '{name}'"),
            });
        };
        if data_end > self.data.len() {
            return Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("truncated payload for '{name}'"),
            });
        }
        let slice = &self.data[data_start..data_end];
        match meta.compression_method {
            0 => Ok(slice.to_vec()),
            8 => {
                let mut decoder = DeflateDecoder::new(slice);
                let mut out = Vec::with_capacity(meta.uncompressed_size.min(MAX_ZIP_ENTRY_BYTES));
                let mut limited = decoder.by_ref().take((MAX_ZIP_ENTRY_BYTES + 1) as u64);
                limited.read_to_end(&mut out).map_err(|e| {
                    CompendiumError::InvalidArchive {
                        path: format!("{archive_path}!/{name}"),
                        message: format!("deflate decompression failed: {e}"),
                    }
                })?;
                if out.len() > MAX_ZIP_ENTRY_BYTES {
                    return Err(CompendiumError::InvalidArchive {
                        path: format!("{archive_path}!/{name}"),
                        message: format!("decompressed '{name}' exceeds size limit"),
                    });
                }
                Ok(out)
            }
            other => Err(CompendiumError::InvalidArchive {
                path: format!("{archive_path}!/{name}"),
                message: format!("unsupported zip compression method {other} for '{name}'"),
            }),
        }
    }
}

fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let min_pos = data.len().saturating_sub(22 + u16::MAX as usize);
    let mut pos = data.len() - 22;
    loop {
        if data[pos..pos + 4] == [0x50, 0x4b, 0x05, 0x06] {
            let comment_len = read_u16_le(data, pos + 20) as usize;
            if pos + 22 + comment_len == data.len() {
                return Some(pos);
            }
        }
        if pos == min_pos {
            return None;
        }
        pos -= 1;
    }
}

fn read_u16_le(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn read_u32_le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

#[cfg(test)]
pub(crate) mod test_helpers {
    use flate2::write::DeflateEncoder;
    use flate2::Compression;
    use std::io::Write;

    pub fn build_test_zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        struct Record {
            name: Vec<u8>,
            method: u16,
            comp_len: u32,
            uncomp_len: u32,
            local_offset: u32,
        }
        let mut out = Vec::new();
        let mut records = Vec::new();

        for (name, raw, deflate) in files {
            let local_offset = out.len() as u32;
            let (method, payload) = if *deflate {
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(raw).unwrap();
                (8u16, enc.finish().unwrap())
            } else {
                (0u16, raw.to_vec())
            };
            let name_bytes = name.as_bytes().to_vec();
            out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc32 (unused by reader)
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(&name_bytes);
            out.extend_from_slice(&payload);

            records.push(Record {
                name: name_bytes,
                method,
                comp_len: payload.len() as u32,
                uncomp_len: raw.len() as u32,
                local_offset,
            });
        }

        let cd_offset = out.len() as u32;
        for rec in &records {
            out.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
            out.extend_from_slice(&20u16.to_le_bytes()); // version made by
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&rec.method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&rec.comp_len.to_le_bytes());
            out.extend_from_slice(&rec.uncomp_len.to_le_bytes());
            out.extend_from_slice(&(rec.name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&rec.local_offset.to_le_bytes());
            out.extend_from_slice(&rec.name);
        }
        let cd_size = out.len() as u32 - cd_offset;
        let count = records.len() as u16;
        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::test_helpers::build_test_zip;
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COMPENDIUM_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_compendium_dir(tag: &str) -> PathBuf {
        let n = COMPENDIUM_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_compendium_test_{tag}_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_synthetic_pack(
        dir: &Path,
        pack_id: &str,
        system_id: &str,
        edition: Option<&str>,
        source: Option<&str>,
    ) {
        fs::create_dir_all(dir).unwrap();
        let mut categories = BTreeMap::new();
        categories.insert(String::from("classes"), String::from("classes.json"));
        categories.insert(String::from("items"), String::from("items.json"));
        let manifest = CompendiumManifest {
            schema_version: COMPENDIUM_SCHEMA_VERSION,
            id: pack_id.to_string(),
            name: format!("Synthetic Pack {pack_id}"),
            system_id: system_id.to_string(),
            version: String::from("1.0.0"),
            edition: edition.map(str::to_string),
            source: source.map(str::to_string),
            description: Some(String::from("Synthetic test pack with zero game content.")),
            categories,
        };
        fs::write(
            dir.join("pack.json"),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();

        let classes = serde_json::json!([
            {
                "id": format!("{pack_id}_class_alpha"),
                "name": "Example Class Alpha",
                "tags": ["synthetic", "tier1"],
                "summary": "Generic test class placeholder.",
                "data": { "hit_die": 8, "primary": "alpha" },
                "sheet_patch": { "class_name": "Example Class Alpha" }
            }
        ]);
        let items = serde_json::json!([
            {
                "id": format!("{pack_id}_item_beta"),
                "name": "Example Utility Kit",
                "category": "items",
                "tags": ["gear", "synthetic"],
                "summary": "Generic equipment fixture.",
                "data": { "weight": 2 }
            }
        ]);
        fs::write(dir.join("classes.json"), serde_json::to_vec_pretty(&classes).unwrap()).unwrap();
        fs::write(dir.join("items.json"), serde_json::to_vec_pretty(&items).unwrap()).unwrap();
    }

    #[test]
    fn embedded_schema_parses_as_valid_json() {
        let parsed: Value = serde_json::from_str(COMPENDIUM_PACK_SCHEMA_JSON).unwrap();
        assert_eq!(parsed["$defs"]["PackManifest"]["properties"]["schema_version"]["const"], 1);
    }

    #[test]
    fn default_compendiums_dir_follows_os_standard_layout() {
        let dir = default_compendiums_dir();
        assert!(dir.ends_with(Path::new("rpg-atelier").join("compendiums")));
        #[cfg(target_os = "macos")]
        {
            let expected_suffix = Path::new("Library")
                .join("Application Support")
                .join("rpg-atelier")
                .join("compendiums");
            if std::env::var_os("HOME").filter(|v| !v.is_empty()).is_some() {
                assert!(dir.ends_with(&expected_suffix));
            }
        }
    }

    #[test]
    fn imports_multi_pack_sources_and_filters_by_system_edition_and_search() {
        let root = temp_compendium_dir("import_filter");
        let source_root = root.join("synthetic-source");
        let dest_root = root.join("compendiums");
        write_synthetic_pack(
            &source_root.join("dnd5e/2014/core-a"),
            "syn-dnd-2014",
            "dnd5e",
            Some("2014"),
            Some("core-a"),
        );
        write_synthetic_pack(
            &source_root.join("dnd5e/2024/core-b"),
            "syn-dnd-2024",
            "dnd5e",
            Some("2024"),
            Some("core-b"),
        );
        write_synthetic_pack(
            &source_root.join("pathfinder/core-pf"),
            "syn-pf-core",
            "pathfinder",
            None,
            Some("core-pf"),
        );

        let report = import_compendium_sources(&dest_root, std::slice::from_ref(&source_root));
        assert_eq!(report.imported.len(), 3);
        assert!(report.errors.is_empty());

        // Packs are separated into per-system subdirectories under dest_root.
        let installed_2014 = dest_root.join("dnd5e").join("syn-dnd-2014");
        let installed_2024 = dest_root.join("dnd5e").join("syn-dnd-2024");
        let installed_pf = dest_root.join("pathfinder").join("syn-pf-core");
        assert!(installed_2014.join("pack.json").is_file());
        assert!(installed_2024.join("pack.json").is_file());
        assert!(installed_pf.join("pack.json").is_file());

        // Delete original source to verify packs were copied cleanly into dest_root.
        fs::remove_dir_all(&source_root).unwrap();

        let registry = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(registry.total_packs(), 3);
        assert_eq!(registry.total_entries(), 6);
        assert_eq!(registry.item_statuses().len(), 3);
        assert!(registry.item_statuses().iter().all(|s| s.error.is_none()));
        assert_eq!(
            registry
                .item_statuses()
                .iter()
                .find(|s| s.name == "syn-dnd-2014")
                .unwrap()
                .system_ids,
            vec![String::from("dnd5e")]
        );
        assert_eq!(
            registry
                .item_statuses()
                .iter()
                .find(|s| s.name == "syn-dnd-2014")
                .unwrap()
                .editions,
            vec![String::from("2014")]
        );

        let dnd_2014 = registry.query(&CompendiumQuery {
            system_id: Some("dnd5e"),
            edition: Some("2014"),
            category: None,
            search: "",
        });
        assert_eq!(dnd_2014.len(), 2);
        assert!(dnd_2014.iter().all(|e| e.pack_id == "syn-dnd-2014"));

        let item_hit = registry.query(&CompendiumQuery {
            system_id: Some("dnd5e"),
            edition: Some("2014"),
            category: Some("items"),
            search: "utility gear",
        });
        assert_eq!(item_hit.len(), 1);
        assert_eq!(item_hit[0].entry.id, "syn-dnd-2014_item_beta");

        let cats = registry.categories_for(Some("dnd5e"), Some("2014"));
        assert_eq!(cats, vec![String::from("classes"), String::from("items")]);

        // Re-importing the already-installed folder overwrites/keeps cleanly without duplicate-ID error.
        let reimport = import_compendium_sources(&dest_root, std::slice::from_ref(&installed_2014));
        assert_eq!(reimport.imported, vec![String::from("syn-dnd-2014")]);
        assert!(reimport.errors.is_empty());

        // Reject removing outside dest_root; allow removing depth-2 items and clean up empty system dir.
        let outside = root.join("outside.txt");
        fs::write(&outside, "keep").unwrap();
        assert!(matches!(
            remove_compendium_item(&dest_root, &outside),
            Err(CompendiumError::Validation { .. })
        ));
        assert!(remove_compendium_item(&dest_root, &installed_pf).unwrap());
        assert!(!dest_root.join("pathfinder").exists());
        assert!(remove_compendium_item(&dest_root, &installed_2014).unwrap());
        assert!(dest_root.join("dnd5e").is_dir());
        let after_remove = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(after_remove.total_packs(), 1);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn imports_compressed_zip_archives_and_isolates_malformed_items() {
        let root = temp_compendium_dir("zip_and_errors");
        let src_dir = root.join("sources");
        let dest_root = root.join("compendiums");
        fs::create_dir_all(&src_dir).unwrap();
        let good_zip = src_dir.join("synthetic-pack.zip");
        let manifest_json = serde_json::json!({
            "schema_version": 1,
            "id": "syn-zip-pack",
            "name": "Synthetic Zip Pack",
            "system_id": "dnd5e",
            "edition": "2014",
            "categories": {
                "spells": "data/spells.json"
            }
        });
        let spells_json = serde_json::json!([
            {
                "id": "spell_arc_one",
                "name": "Example Arc One",
                "tags": ["utility"],
                "summary": "Synthetic spell entry inside deflate zip.",
                "data": { "rank": 1 }
            }
        ]);
        let zip_bytes = build_test_zip(&[
            (
                "nested/pack.json",
                &serde_json::to_vec_pretty(&manifest_json).unwrap(),
                false,
            ),
            (
                "nested/data/spells.json",
                &serde_json::to_vec_pretty(&spells_json).unwrap(),
                true,
            ),
        ]);
        fs::write(&good_zip, zip_bytes).unwrap();

        let good_dir = src_dir.join("good-folder");
        write_synthetic_pack(&good_dir, "syn-folder-pack", "dnd5e", Some("2024"), None);

        let bad_schema_dir = src_dir.join("bad-schema");
        fs::create_dir_all(&bad_schema_dir).unwrap();
        fs::write(
            bad_schema_dir.join("pack.json"),
            r#"{"schema_version":99,"id":"bad-v","name":"Bad","system_id":"dnd5e","categories":{"items":"items.json"}}"#,
        )
        .unwrap();

        let dup_entry_dir = src_dir.join("dup-entries");
        fs::create_dir_all(&dup_entry_dir).unwrap();
        fs::write(
            dup_entry_dir.join("pack.json"),
            r#"{"schema_version":1,"id":"dup-e","name":"Dup","system_id":"dnd5e","categories":{"items":"items.json"}}"#,
        )
        .unwrap();
        fs::write(
            dup_entry_dir.join("items.json"),
            r#"[{"id":"same","name":"One"},{"id":"same","name":"Two"}]"#,
        )
        .unwrap();

        assert!(matches!(
            load_packs_from_path(&bad_schema_dir),
            Err(CompendiumError::UnsupportedSchemaVersion { found: 99, .. })
        ));
        assert!(matches!(
            load_packs_from_path(&dup_entry_dir),
            Err(CompendiumError::DuplicateEntryId { .. })
        ));

        let escape_dir = src_dir.join("escape-path");
        fs::create_dir_all(&escape_dir).unwrap();
        fs::write(
            escape_dir.join("pack.json"),
            r#"{"schema_version":1,"id":"escape","name":"Escape","system_id":"dnd5e","categories":{"items":"../secret.json"}}"#,
        )
        .unwrap();
        assert!(matches!(
            load_packs_from_path(&escape_dir),
            Err(CompendiumError::Validation { .. })
        ));

        let bad_json_dir = src_dir.join("bad-json");
        fs::create_dir_all(&bad_json_dir).unwrap();
        fs::write(
            bad_json_dir.join("pack.json"),
            r#"{"schema_version":1,"id":"bad-json","name":"BadJson","system_id":"dnd5e","categories":{"items":"items.json"}}"#,
        )
        .unwrap();
        fs::write(bad_json_dir.join("items.json"), "{not-an-array").unwrap();
        let bad_json_err = load_packs_from_path(&bad_json_dir).unwrap_err().to_string();
        assert!(bad_json_err.contains("items.json"));

        // Batch import copies valid .zip + folder while rejecting invalid sources cleanly.
        let report = import_compendium_sources(
            &dest_root,
            &[
                good_zip.clone(),
                good_dir.clone(),
                bad_schema_dir.clone(),
                dup_entry_dir.clone(),
            ],
        );
        assert_eq!(report.imported.len(), 2);
        assert_eq!(report.errors.len(), 2);
        assert!(dest_root.join("dnd5e").join("synthetic-pack.zip").is_file());
        assert!(dest_root.join("dnd5e").join("syn-folder-pack").join("pack.json").is_file());
        assert!(!dest_root.join("dnd5e").join("bad-v").exists());
        assert!(!dest_root.join("dnd5e").join("dup-e").exists());

        // Placing a malformed item directly inside dest_root is isolated without breaking valid packs.
        let manual_bad = dest_root.join("zzz-broken");
        fs::create_dir_all(&manual_bad).unwrap();
        fs::write(
            manual_bad.join("pack.json"),
            r#"{"schema_version":99,"id":"broken","name":"Broken","system_id":"dnd5e","categories":{"items":"items.json"}}"#,
        )
        .unwrap();

        let registry = CompendiumRegistry::reload_from_dir(&dest_root);
        assert_eq!(registry.total_packs(), 2);
        assert_eq!(registry.total_entries(), 3);
        assert_eq!(registry.item_statuses().len(), 3);
        assert!(registry
            .item_statuses()
            .iter()
            .filter(|s| s.name != "zzz-broken")
            .all(|s| s.error.is_none()));
        assert!(registry
            .item_statuses()
            .iter()
            .find(|s| s.name == "zzz-broken")
            .unwrap()
            .error
            .is_some());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_entry_to_sheet_patches_fields_and_records_provenance() {
        let mut sheet = Map::new();
        sheet.insert(String::from("class_name"), Value::String(String::new()));
        sheet.insert(String::from("race"), Value::String(String::new()));

        let class_entry = CompendiumEntry {
            id: String::from("cls_example"),
            name: String::from("Example Guardian"),
            category: String::from("classes"),
            tags: vec![],
            summary: String::new(),
            data: Value::Null,
            sheet_patch: Some(Map::from_iter([(
                String::from("class_name"),
                Value::String(String::from("Example Guardian")),
            )])),
        };
        apply_entry_to_sheet(&mut sheet, "syn-pack", &class_entry);
        assert_eq!(sheet["class_name"], "Example Guardian");

        let item_entry = CompendiumEntry {
            id: String::from("item_lantern"),
            name: String::from("Example Lantern"),
            category: String::from("items"),
            tags: vec![],
            summary: String::new(),
            data: Value::Null,
            sheet_patch: None,
        };
        apply_entry_to_sheet(&mut sheet, "syn-pack", &item_entry);
        apply_entry_to_sheet(&mut sheet, "syn-pack", &item_entry);
        assert_eq!(sheet["inventory_notes"], "Example Lantern");
        assert_eq!(sheet["_compendium_refs"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn validates_multi_pack_companion_repo_contract_layout() {
        let root = temp_compendium_dir("companion_contract");
        let source_repo = root.join("rpg-atelier-source");
        write_synthetic_pack(
            &source_repo.join("dnd5e/2014/core-phb"),
            "dnd5e-2014-phb-syn",
            "dnd5e",
            Some("2014"),
            Some("core-phb"),
        );
        write_synthetic_pack(
            &source_repo.join("dnd5e/2014/core-mm"),
            "dnd5e-2014-mm-syn",
            "dnd5e",
            Some("2014"),
            Some("core-mm"),
        );
        write_synthetic_pack(
            &source_repo.join("dnd5e/2014/core-dmg"),
            "dnd5e-2014-dmg-syn",
            "dnd5e",
            Some("2014"),
            Some("core-dmg"),
        );

        let registry = CompendiumRegistry::reload_from_dir(&source_repo);
        assert_eq!(registry.total_packs(), 3);
        assert_eq!(registry.total_entries(), 6);
        let hits = registry.query(&CompendiumQuery {
            system_id: Some("dnd5e"),
            edition: Some("2014"),
            category: None,
            search: "example",
        });
        assert_eq!(hits.len(), 6);

        let _ = fs::remove_dir_all(&root);
    }
}
