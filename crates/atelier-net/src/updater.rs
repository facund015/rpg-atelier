use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use reqwest::redirect::Policy;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;

pub const UPDATE_MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_RELEASE_REPO: &str = "facund015/rpg-atelier";
pub const DEFAULT_UPDATE_FEED_BASE_URL: &str =
    "https://github.com/facund015/rpg-atelier/releases/latest/download/";
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_SIGNATURE_BYTES: usize = 256;
pub const MAX_ASSET_BYTES: u64 = 150 * 1024 * 1024;
const MANIFEST_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_REDIRECTS: usize = 5;

/// Base64-encoded 32-byte Ed25519 public key used to verify `latest.json.sig`.
pub const RELEASE_PUBLIC_KEY_B64: &str = "Dz2zWqvW9FNkNJBfnIE3li0+udNf9dGyDzmB1tpHMOo=";

#[derive(Debug, Error)]
pub enum UpdaterError {
    #[error("release signing public key is not configured in this build")]
    PublicKeyNotConfigured,
    #[error("invalid signing key: {0}")]
    InvalidKey(String),
    #[error("invalid signature format: {0}")]
    InvalidSignature(String),
    #[error("update manifest signature verification failed")]
    SignatureMismatch,
    #[error("update manifest exceeds maximum allowed size ({MAX_MANIFEST_BYTES} bytes)")]
    ManifestTooLarge,
    #[error("signature file exceeds maximum allowed size ({MAX_SIGNATURE_BYTES} bytes)")]
    SignatureTooLarge,
    #[error("download exceeds maximum allowed size ({MAX_ASSET_BYTES} bytes)")]
    AssetTooLarge,
    #[error("invalid update manifest JSON: {0}")]
    InvalidManifest(String),
    #[error("unsupported update manifest schema version {0}")]
    UnsupportedSchemaVersion(u32),
    #[error("invalid semver version '{0}': {1}")]
    InvalidVersion(String, String),
    #[error("disallowed update URL '{url}': {reason}")]
    DisallowedUrl { url: String, reason: String },
    #[error("update manifest is missing asset entry for '{0}'")]
    MissingPlatformAsset(String),
    #[error("invalid SHA-256 digest '{0}'")]
    InvalidSha256(String),
    #[error("downloaded asset size mismatch (expected {expected} bytes, got {actual} bytes)")]
    SizeMismatch { expected: u64, actual: u64 },
    #[error("downloaded asset SHA-256 mismatch (expected {expected}, got {actual})")]
    DigestMismatch { expected: String, actual: String },
    #[error("download cancelled")]
    Cancelled,
    #[error("HTTP request failed: {0}")]
    Http(String),
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpdateTarget {
    MacosAarch64,
    WindowsX8664Installer,
    WindowsX8664Portable,
    LinuxX8664AppImage,
    LinuxX8664Portable,
}

impl UpdateTarget {
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::MacosAarch64 => "macos-aarch64",
            Self::WindowsX8664Installer => "windows-x86_64-installer",
            Self::WindowsX8664Portable => "windows-x86_64-portable",
            Self::LinuxX8664AppImage => "linux-x86_64-appimage",
            Self::LinuxX8664Portable => "linux-x86_64-portable",
        }
    }

    pub const fn all() -> [Self; 5] {
        [
            Self::MacosAarch64,
            Self::WindowsX8664Installer,
            Self::WindowsX8664Portable,
            Self::LinuxX8664AppImage,
            Self::LinuxX8664Portable,
        ]
    }

    pub fn expected_filename(self, version: &str) -> String {
        match self {
            Self::MacosAarch64 => format!("rpg-atelier-{version}-macos-aarch64.tar.gz"),
            Self::WindowsX8664Installer => {
                format!("rpg-atelier-{version}-windows-x86_64-setup.exe")
            }
            Self::WindowsX8664Portable => format!("rpg-atelier-{version}-windows-x86_64.zip"),
            Self::LinuxX8664AppImage => format!("rpg-atelier-{version}-linux-x86_64.AppImage"),
            Self::LinuxX8664Portable => format!("rpg-atelier-{version}-linux-x86_64.tar.gz"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformAsset {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub schema_version: u32,
    pub version: String,
    pub tag: String,
    pub published_at: String,
    pub release_url: String,
    pub platforms: BTreeMap<String, PlatformAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedConfig {
    pub base_url: String,
    pub public_key_b64: String,
    pub repo: String,
    pub allow_loopback_http: bool,
}

impl FeedConfig {
    pub fn production() -> Self {
        Self {
            base_url: String::from(DEFAULT_UPDATE_FEED_BASE_URL),
            public_key_b64: String::from(RELEASE_PUBLIC_KEY_B64),
            repo: String::from(DEFAULT_RELEASE_REPO),
            allow_loopback_http: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedUpdate {
    pub version: String,
    pub tag: String,
    pub published_at: String,
    pub release_url: String,
    pub target: UpdateTarget,
    pub asset: PlatformAsset,
    pub filename: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate { latest_version: String },
    UpdateAvailable(VerifiedUpdate),
}

pub fn is_public_key_configured(public_key_b64: &str) -> bool {
    parse_verifying_key(public_key_b64).is_ok()
}

pub fn parse_verifying_key(public_key_b64: &str) -> Result<VerifyingKey, UpdaterError> {
    let trimmed = public_key_b64.trim();
    if trimmed.is_empty() || trimmed.starts_with("UNCONFIGURED_") {
        return Err(UpdaterError::PublicKeyNotConfigured);
    }
    let bytes = BASE64_STANDARD
        .decode(trimmed)
        .map_err(|e| UpdaterError::InvalidKey(format!("base64 decode failed: {e}")))?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| UpdaterError::InvalidKey(String::from("public key must be 32 bytes")))?;
    VerifyingKey::from_bytes(&arr)
        .map_err(|e| UpdaterError::InvalidKey(format!("invalid Ed25519 public key: {e}")))
}

pub fn sign_manifest_bytes(raw_manifest: &[u8], seed_b64: &str) -> Result<String, UpdaterError> {
    let bytes = BASE64_STANDARD
        .decode(seed_b64.trim())
        .map_err(|e| UpdaterError::InvalidKey(format!("base64 decode failed: {e}")))?;
    let seed: [u8; 32] = bytes
        .try_into()
        .map_err(|_| UpdaterError::InvalidKey(String::from("signing seed must be 32 bytes")))?;
    let signing_key = SigningKey::from_bytes(&seed);
    let sig: Signature = signing_key.sign(raw_manifest);
    Ok(BASE64_STANDARD.encode(sig.to_bytes()))
}

pub fn verifying_key_b64_from_seed(seed: &[u8; 32]) -> String {
    let signing_key = SigningKey::from_bytes(seed);
    BASE64_STANDARD.encode(signing_key.verifying_key().to_bytes())
}

pub fn verify_manifest_bytes(
    raw_manifest: &[u8],
    sig_b64: &str,
    public_key_b64: &str,
) -> Result<UpdateManifest, UpdaterError> {
    if raw_manifest.len() > MAX_MANIFEST_BYTES {
        return Err(UpdaterError::ManifestTooLarge);
    }
    if sig_b64.len() > MAX_SIGNATURE_BYTES {
        return Err(UpdaterError::SignatureTooLarge);
    }
    let verifying_key = parse_verifying_key(public_key_b64)?;
    let sig_bytes = BASE64_STANDARD
        .decode(sig_b64.trim())
        .map_err(|e| UpdaterError::InvalidSignature(format!("base64 decode failed: {e}")))?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| UpdaterError::InvalidSignature(String::from("signature must be 64 bytes")))?;
    let signature = Signature::from_bytes(&sig_arr);
    verifying_key
        .verify(raw_manifest, &signature)
        .map_err(|_| UpdaterError::SignatureMismatch)?;

    let manifest: UpdateManifest = serde_json::from_slice(raw_manifest)
        .map_err(|e| UpdaterError::InvalidManifest(e.to_string()))?;
    if manifest.schema_version != UPDATE_MANIFEST_SCHEMA_VERSION {
        return Err(UpdaterError::UnsupportedSchemaVersion(
            manifest.schema_version,
        ));
    }
    let _parsed_ver = Version::parse(&manifest.version)
        .map_err(|e| UpdaterError::InvalidVersion(manifest.version.clone(), e.to_string()))?;
    let expected_tag = format!("v{}", manifest.version);
    if manifest.tag != expected_tag {
        return Err(UpdaterError::InvalidManifest(format!(
            "tag '{}' does not match version '{}'",
            manifest.tag, manifest.version
        )));
    }
    Ok(manifest)
}

fn is_valid_sha256_hex(raw: &str) -> bool {
    raw.len() == 64 && raw.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_safe_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.contains('?')
        && !name.contains('#')
        && name != "."
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn is_loopback_http_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') || authority.is_empty() {
        return false;
    }
    authority == "127.0.0.1"
        || authority.starts_with("127.0.0.1:")
        || authority == "localhost"
        || authority.starts_with("localhost:")
}

pub fn validate_release_url(
    url: &str,
    repo: &str,
    tag: &str,
    allow_loopback_http: bool,
) -> Result<(), UpdaterError> {
    if allow_loopback_http && is_loopback_http_url(url) {
        return Ok(());
    }
    if url.contains('@') || url.contains('?') || url.contains('#') || url.contains("..") {
        return Err(UpdaterError::DisallowedUrl {
            url: url.to_string(),
            reason: String::from("URL contains disallowed characters"),
        });
    }
    let expected = format!("https://github.com/{repo}/releases/tag/{tag}");
    if url != expected {
        return Err(UpdaterError::DisallowedUrl {
            url: url.to_string(),
            reason: format!("expected '{expected}'"),
        });
    }
    Ok(())
}

pub fn validate_asset_url(
    url: &str,
    repo: &str,
    tag: &str,
    allow_loopback_http: bool,
) -> Result<String, UpdaterError> {
    if allow_loopback_http && is_loopback_http_url(url) {
        let trimmed = url.split(['?', '#']).next().unwrap_or(url);
        let filename = trimmed
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        if !is_safe_filename(&filename) {
            return Err(UpdaterError::DisallowedUrl {
                url: url.to_string(),
                reason: String::from("invalid asset filename"),
            });
        }
        return Ok(filename);
    }
    if url.contains('@') || url.contains('?') || url.contains('#') || url.contains("..") {
        return Err(UpdaterError::DisallowedUrl {
            url: url.to_string(),
            reason: String::from("URL contains disallowed characters"),
        });
    }
    let prefix = format!("https://github.com/{repo}/releases/download/{tag}/");
    let Some(filename) = url.strip_prefix(&prefix) else {
        return Err(UpdaterError::DisallowedUrl {
            url: url.to_string(),
            reason: format!("asset URL must start with '{prefix}'"),
        });
    };
    if !is_safe_filename(filename) {
        return Err(UpdaterError::DisallowedUrl {
            url: url.to_string(),
            reason: String::from("invalid asset filename"),
        });
    }
    Ok(filename.to_string())
}

pub fn sha256_file_hex(path: &Path) -> Result<(String, u64), UpdaterError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((bytes_to_lower_hex(&hasher.finalize()), total))
}

fn bytes_to_lower_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn build_http_client(
    current_version: &str,
    timeout: Duration,
    allow_loopback_http: bool,
) -> Result<reqwest::Client, UpdaterError> {
    let policy = Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("too many redirects");
        }
        let scheme = attempt.url().scheme();
        if scheme == "https" {
            return attempt.follow();
        }
        if allow_loopback_http && scheme == "http" && is_loopback_http_url(attempt.url().as_str()) {
            return attempt.follow();
        }
        attempt.error("refusing redirect to non-HTTPS URL")
    });
    reqwest::Client::builder()
        .user_agent(format!("rpg-atelier/{current_version}"))
        .timeout(timeout)
        .redirect(policy)
        .build()
        .map_err(|e| UpdaterError::Http(e.to_string()))
}

fn join_feed_url(base_url: &str, filename: &str) -> String {
    if base_url.ends_with('/') {
        format!("{base_url}{filename}")
    } else {
        format!("{base_url}/{filename}")
    }
}

async fn fetch_bounded_bytes(
    client: &reqwest::Client,
    url: &str,
    max_bytes: usize,
    too_large_err: fn() -> UpdaterError,
) -> Result<Vec<u8>, UpdaterError> {
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| UpdaterError::Http(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(UpdaterError::Http(format!(
            "HTTP {} fetching {url}",
            resp.status()
        )));
    }
    if let Some(len) = resp.content_length() {
        if len > max_bytes as u64 {
            return Err(too_large_err());
        }
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| UpdaterError::Http(e.to_string()))?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(too_large_err());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

pub async fn check_for_update(
    config: &FeedConfig,
    current_version: &str,
    target: UpdateTarget,
) -> Result<UpdateCheckOutcome, UpdaterError> {
    // Fail cleanly before hitting the network if no release public key is embedded.
    let _ = parse_verifying_key(&config.public_key_b64)?;
    let current_semver = Version::parse(current_version)
        .map_err(|e| UpdaterError::InvalidVersion(current_version.to_string(), e.to_string()))?;

    let manifest_url = join_feed_url(&config.base_url, "latest.json");
    let sig_url = join_feed_url(&config.base_url, "latest.json.sig");
    if !(manifest_url.starts_with("https://")
        || config.allow_loopback_http && is_loopback_http_url(&manifest_url))
    {
        return Err(UpdaterError::DisallowedUrl {
            url: manifest_url,
            reason: String::from("update feed URL must use HTTPS"),
        });
    }

    let client = build_http_client(current_version, MANIFEST_TIMEOUT, config.allow_loopback_http)?;
    let raw_manifest = fetch_bounded_bytes(
        &client,
        &manifest_url,
        MAX_MANIFEST_BYTES,
        || UpdaterError::ManifestTooLarge,
    )
    .await?;
    let raw_sig = fetch_bounded_bytes(
        &client,
        &sig_url,
        MAX_SIGNATURE_BYTES,
        || UpdaterError::SignatureTooLarge,
    )
    .await?;
    let sig_text = std::str::from_utf8(&raw_sig)
        .map_err(|_| UpdaterError::InvalidSignature(String::from("signature is not valid UTF-8")))?;

    let manifest = verify_manifest_bytes(&raw_manifest, sig_text, &config.public_key_b64)?;
    validate_release_url(
        &manifest.release_url,
        &config.repo,
        &manifest.tag,
        config.allow_loopback_http,
    )?;
    let remote_semver = Version::parse(&manifest.version)
        .map_err(|e| UpdaterError::InvalidVersion(manifest.version.clone(), e.to_string()))?;
    if remote_semver <= current_semver {
        return Ok(UpdateCheckOutcome::UpToDate {
            latest_version: manifest.version,
        });
    }

    let key = target.as_key();
    let asset = manifest
        .platforms
        .get(key)
        .cloned()
        .ok_or_else(|| UpdaterError::MissingPlatformAsset(key.to_string()))?;
    if asset.size == 0 || asset.size > MAX_ASSET_BYTES {
        return Err(UpdaterError::AssetTooLarge);
    }
    if !is_valid_sha256_hex(&asset.sha256) {
        return Err(UpdaterError::InvalidSha256(asset.sha256));
    }
    let filename = validate_asset_url(
        &asset.url,
        &config.repo,
        &manifest.tag,
        config.allow_loopback_http,
    )?;

    Ok(UpdateCheckOutcome::UpdateAvailable(VerifiedUpdate {
        version: manifest.version,
        tag: manifest.tag,
        published_at: manifest.published_at,
        release_url: manifest.release_url,
        target,
        asset: PlatformAsset {
            sha256: asset.sha256.to_ascii_lowercase(),
            ..asset
        },
        filename,
    }))
}

pub async fn download_verified_asset<F>(
    config: &FeedConfig,
    update: &VerifiedUpdate,
    dest_dir: &Path,
    cancel: Arc<AtomicBool>,
    on_progress: F,
) -> Result<PathBuf, UpdaterError>
where
    F: Fn(u64, u64) + Send + Sync,
{
    let filename = validate_asset_url(
        &update.asset.url,
        &config.repo,
        &update.tag,
        config.allow_loopback_http,
    )?;
    if update.asset.size == 0 || update.asset.size > MAX_ASSET_BYTES {
        return Err(UpdaterError::AssetTooLarge);
    }
    if !is_valid_sha256_hex(&update.asset.sha256) {
        return Err(UpdaterError::InvalidSha256(update.asset.sha256.clone()));
    }

    fs::create_dir_all(dest_dir)?;
    let final_path = dest_dir.join(&filename);
    let part_path = dest_dir.join(format!("{filename}.part"));
    let _ = fs::remove_file(&part_path);

    let result = stream_and_verify(
        config,
        update,
        &part_path,
        &final_path,
        cancel,
        on_progress,
    )
    .await;
    if result.is_err() {
        let _ = fs::remove_file(&part_path);
    }
    result
}

async fn stream_and_verify<F>(
    config: &FeedConfig,
    update: &VerifiedUpdate,
    part_path: &Path,
    final_path: &Path,
    cancel: Arc<AtomicBool>,
    on_progress: F,
) -> Result<PathBuf, UpdaterError>
where
    F: Fn(u64, u64) + Send + Sync,
{
    let client = build_http_client(
        env!("CARGO_PKG_VERSION"),
        DOWNLOAD_TIMEOUT,
        config.allow_loopback_http,
    )?;
    let mut resp = client
        .get(&update.asset.url)
        .send()
        .await
        .map_err(|e| UpdaterError::Http(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(UpdaterError::Http(format!(
            "HTTP {} downloading {}",
            resp.status(),
            update.asset.url
        )));
    }
    if let Some(cl) = resp.content_length() {
        if cl > MAX_ASSET_BYTES {
            return Err(UpdaterError::AssetTooLarge);
        }
        if cl != update.asset.size {
            return Err(UpdaterError::SizeMismatch {
                expected: update.asset.size,
                actual: cl,
            });
        }
    }

    let mut file = File::create(part_path)?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    on_progress(0, update.asset.size);

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| UpdaterError::Http(e.to_string()))?
    {
        if cancel.load(Ordering::Relaxed) {
            return Err(UpdaterError::Cancelled);
        }
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_ASSET_BYTES {
            return Err(UpdaterError::AssetTooLarge);
        }
        if downloaded > update.asset.size {
            return Err(UpdaterError::SizeMismatch {
                expected: update.asset.size,
                actual: downloaded,
            });
        }
        file.write_all(&chunk)?;
        hasher.update(&chunk);
        on_progress(downloaded, update.asset.size);
    }
    file.flush()?;
    drop(file);

    if cancel.load(Ordering::Relaxed) {
        return Err(UpdaterError::Cancelled);
    }
    if downloaded != update.asset.size {
        return Err(UpdaterError::SizeMismatch {
            expected: update.asset.size,
            actual: downloaded,
        });
    }
    let actual_sha = bytes_to_lower_hex(&hasher.finalize());
    let expected_sha = update.asset.sha256.to_ascii_lowercase();
    if actual_sha != expected_sha {
        return Err(UpdaterError::DigestMismatch {
            expected: expected_sha,
            actual: actual_sha,
        });
    }
    if final_path.exists() {
        let _ = fs::remove_file(final_path);
    }
    fs::rename(part_path, final_path)?;
    Ok(final_path.to_path_buf())
}

pub fn check_for_update_blocking(
    config: &FeedConfig,
    current_version: &str,
    target: UpdateTarget,
) -> Result<UpdateCheckOutcome, UpdaterError> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| UpdaterError::Http(format!("failed to initialize runtime: {e}")))?;
    rt.block_on(check_for_update(config, current_version, target))
}

pub fn download_verified_asset_blocking<F>(
    config: &FeedConfig,
    update: &VerifiedUpdate,
    dest_dir: &Path,
    cancel: Arc<AtomicBool>,
    on_progress: F,
) -> Result<PathBuf, UpdaterError>
where
    F: Fn(u64, u64) + Send + Sync,
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| UpdaterError::Http(format!("failed to initialize runtime: {e}")))?;
    rt.block_on(download_verified_asset(
        config,
        update,
        dest_dir,
        cancel,
        on_progress,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    fn test_keypair(seed_byte: u8) -> (String, String) {
        let seed = [seed_byte; 32];
        let seed_b64 = BASE64_STANDARD.encode(seed);
        let pub_b64 = verifying_key_b64_from_seed(&seed);
        (seed_b64, pub_b64)
    }

    fn make_manifest(version: &str, base_asset_url: &str, sha256: &str, size: u64) -> Vec<u8> {
        let tag = format!("v{version}");
        let mut platforms = BTreeMap::new();
        for target in UpdateTarget::all() {
            let fname = target.expected_filename(version);
            platforms.insert(
                target.as_key().to_string(),
                PlatformAsset {
                    url: format!("{base_asset_url}/{fname}"),
                    sha256: sha256.to_string(),
                    size,
                },
            );
        }
        let manifest = UpdateManifest {
            schema_version: UPDATE_MANIFEST_SCHEMA_VERSION,
            version: version.to_string(),
            tag: tag.clone(),
            published_at: String::from("2026-12-29T00:00:00Z"),
            release_url: if base_asset_url.starts_with("https://github.com/") {
                format!("https://github.com/{DEFAULT_RELEASE_REPO}/releases/tag/{tag}")
            } else {
                format!("{base_asset_url}/release")
            },
            platforms,
        };
        serde_json::to_vec_pretty(&manifest).unwrap()
    }

    #[test]
    fn verifies_signed_manifest_and_rejects_tampering_and_wrong_key() {
        let (seed_b64, pub_b64) = test_keypair(7);
        let (_, other_pub_b64) = test_keypair(9);
        let sha = "a".repeat(64);
        let raw = make_manifest(
            "0.2.0",
            "https://github.com/facund015/rpg-atelier/releases/download/v0.2.0",
            &sha,
            1024,
        );
        let sig = sign_manifest_bytes(&raw, &seed_b64).unwrap();

        let parsed = verify_manifest_bytes(&raw, &sig, &pub_b64).unwrap();
        assert_eq!(parsed.version, "0.2.0");
        assert_eq!(parsed.tag, "v0.2.0");

        let mut tampered = raw.clone();
        tampered.push(b' ');
        assert!(matches!(
            verify_manifest_bytes(&tampered, &sig, &pub_b64),
            Err(UpdaterError::SignatureMismatch)
        ));
        assert!(matches!(
            verify_manifest_bytes(&raw, &sig, &other_pub_b64),
            Err(UpdaterError::SignatureMismatch)
        ));
        assert!(matches!(
            verify_manifest_bytes(&raw, &sig, "UNCONFIGURED_PLACEHOLDER"),
            Err(UpdaterError::PublicKeyNotConfigured)
        ));
        assert!(!is_public_key_configured("UNCONFIGURED_PLACEHOLDER"));
        assert!(!is_public_key_configured(""));
        assert!(is_public_key_configured(RELEASE_PUBLIC_KEY_B64));
        assert!(matches!(
            verify_manifest_bytes(&raw, &sig, RELEASE_PUBLIC_KEY_B64),
            Err(UpdaterError::SignatureMismatch)
        ));
        assert!(is_public_key_configured(&pub_b64));
    }

    #[test]
    fn validates_https_origin_and_path_allowlists() {
        assert_eq!(
            validate_asset_url(
                "https://github.com/facund015/rpg-atelier/releases/download/v0.2.0/rpg-atelier-0.2.0-macos-aarch64.tar.gz",
                DEFAULT_RELEASE_REPO,
                "v0.2.0",
                false
            )
            .unwrap(),
            "rpg-atelier-0.2.0-macos-aarch64.tar.gz"
        );
        for bad in [
            "http://github.com/facund015/rpg-atelier/releases/download/v0.2.0/app.tar.gz",
            "https://evil.example/facund015/rpg-atelier/releases/download/v0.2.0/app.tar.gz",
            "https://github.com@evil.example/facund015/rpg-atelier/releases/download/v0.2.0/app.tar.gz",
            "https://github.com/facund015/rpg-atelier/releases/download/v0.1.0/app.tar.gz",
            "https://github.com/facund015/rpg-atelier/releases/download/v0.2.0/../evil.tar.gz",
            "https://github.com/facund015/rpg-atelier/releases/download/v0.2.0/app.tar.gz?x=1",
        ] {
            assert!(
                validate_asset_url(bad, DEFAULT_RELEASE_REPO, "v0.2.0", false).is_err(),
                "expected rejection for {bad}"
            );
        }
    }

    #[tokio::test]
    async fn checks_updates_downloads_verified_asset_and_cleans_up_failures() {
        let (seed_b64, pub_b64) = test_keypair(42);
        let payload = b"synthetic-release-archive-bytes".to_vec();
        let sha = bytes_to_lower_hex(&Sha256::digest(&payload));
        let asset_name = UpdateTarget::MacosAarch64.expected_filename("0.2.0");

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://127.0.0.1:{}", addr.port());

        let valid_manifest = make_manifest("0.2.0", &base, &sha, payload.len() as u64);
        let valid_sig = sign_manifest_bytes(&valid_manifest, &seed_b64).unwrap();
        let routes = Arc::new(tokio::sync::Mutex::new(vec![
            (String::from("/latest.json"), valid_manifest.clone()),
            (String::from("/latest.json.sig"), valid_sig.as_bytes().to_vec()),
            (format!("/{asset_name}"), payload.clone()),
        ]));
        let routes_srv = Arc::clone(&routes);
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let routes_srv = Arc::clone(&routes_srv);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = match tokio::io::AsyncReadExt::read(&mut socket, &mut buf).await {
                        Ok(n) if n > 0 => n,
                        _ => return,
                    };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req
                        .lines()
                        .next()
                        .and_then(|l| l.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let body = routes_srv
                        .lock()
                        .await
                        .iter()
                        .find(|(p, _)| p == path)
                        .map(|(_, b)| b.clone());
                    if let Some(body) = body {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = socket.write_all(hdr.as_bytes()).await;
                        let _ = socket.write_all(&body).await;
                    } else {
                        let _ = socket
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                    }
                    let _ = socket.shutdown().await;
                });
            }
        });

        let config = FeedConfig {
            base_url: format!("{base}/"),
            public_key_b64: pub_b64,
            repo: String::from(DEFAULT_RELEASE_REPO),
            allow_loopback_http: true,
        };

        // 1. Equal / downgrade reports UpToDate.
        assert_eq!(
            check_for_update(&config, "0.2.0", UpdateTarget::MacosAarch64)
                .await
                .unwrap(),
            UpdateCheckOutcome::UpToDate {
                latest_version: String::from("0.2.0")
            }
        );
        assert_eq!(
            check_for_update(&config, "0.3.0", UpdateTarget::MacosAarch64)
                .await
                .unwrap(),
            UpdateCheckOutcome::UpToDate {
                latest_version: String::from("0.2.0")
            }
        );

        // 2. Prerelease and older versions report UpdateAvailable.
        let UpdateCheckOutcome::UpdateAvailable(update) =
            check_for_update(&config, "0.2.0-beta.1", UpdateTarget::MacosAarch64)
                .await
                .unwrap()
        else {
            panic!("expected UpdateAvailable");
        };

        let tmp = std::env::temp_dir().join(format!("rpg_atelier_updater_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);

        let downloaded = download_verified_asset(
            &config,
            &update,
            &tmp,
            Arc::new(AtomicBool::new(false)),
            |_, _| {},
        )
        .await
        .unwrap();
        assert_eq!(fs::read(&downloaded).unwrap(), payload);
        assert!(!tmp.join(format!("{asset_name}.part")).exists());

        // 3. Cancelled download deletes .part cleanly.
        let cancel_err = download_verified_asset(
            &config,
            &update,
            &tmp,
            Arc::new(AtomicBool::new(true)),
            |_, _| {},
        )
        .await
        .unwrap_err();
        assert!(matches!(cancel_err, UpdaterError::Cancelled));
        assert!(!tmp.join(format!("{asset_name}.part")).exists());

        // 4. Bad SHA-256 deletes .part cleanly.
        let mut bad_update = update.clone();
        bad_update.asset.sha256 = "0".repeat(64);
        let digest_err = download_verified_asset(
            &config,
            &bad_update,
            &tmp,
            Arc::new(AtomicBool::new(false)),
            |_, _| {},
        )
        .await
        .unwrap_err();
        assert!(matches!(digest_err, UpdaterError::DigestMismatch { .. }));
        assert!(!tmp.join(format!("{asset_name}.part")).exists());

        // 5. Size mismatch deletes .part cleanly.
        let mut bad_size = update.clone();
        bad_size.asset.size = payload.len() as u64 + 5;
        let size_err = download_verified_asset(
            &config,
            &bad_size,
            &tmp,
            Arc::new(AtomicBool::new(false)),
            |_, _| {},
        )
        .await
        .unwrap_err();
        assert!(matches!(size_err, UpdaterError::SizeMismatch { .. }));
        assert!(!tmp.join(format!("{asset_name}.part")).exists());

        let _ = fs::remove_dir_all(&tmp);
        srv.abort();
    }
}
