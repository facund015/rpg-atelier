use atelier_core::assets::{prepare_token_image, PreparedImage};
use atelier_core::character_vault::DndBeyondSource;
use atelier_core::importers::dndbeyond::{
    normalize_dndbeyond_target, parse_dndbeyond_json, validate_dndbeyond_avatar_url,
    DndBeyondImportError, ImportResult,
};
use std::sync::{mpsc as std_mpsc, Arc};
use std::time::Duration;
use thiserror::Error;
use tokio::sync::oneshot;

pub const DNDBEYOND_FETCH_TIMEOUT: Duration = Duration::from_secs(15);
pub const DNDBEYOND_AVATAR_TIMEOUT: Duration = Duration::from_secs(10);
pub const DNDBEYOND_AVATAR_MAX_BYTES: usize = 5 * 1024 * 1024;
pub const DNDBEYOND_AVATAR_MAX_REDIRECTS: usize = 2;
const DNDBEYOND_MAX_BODY_BYTES: usize = 8 * 1024 * 1024;
const USER_AGENT: &str = "RPG-Atelier/0.1 (Local Character Importer)";

#[derive(Debug, Error)]
pub enum DndBeyondFetchError {
    #[error("{0}")]
    InvalidTarget(String),
    #[error("character is private or requires login — set its Privacy to Public on D&D Beyond, or export and load a local .json file")]
    PrivateCharacter,
    #[cfg(feature = "ddb-auth")]
    #[error("D&D Beyond authentication required: {0}")]
    AuthRequired(String),
    #[error("D&D Beyond character was not found (404) — verify the character ID/URL")]
    NotFound,
    #[error("D&D Beyond rate limited the request (429) — wait a moment or load a local .json file")]
    RateLimited,
    #[error("D&D Beyond returned HTTP status {0}")]
    HttpStatus(u16),
    #[error("D&D Beyond request timed out after 15 seconds")]
    Timeout,
    #[error("network error fetching character: {0}")]
    Network(String),
    #[error("D&D Beyond fetch cancelled")]
    Cancelled,
    #[error("{0}")]
    Import(#[from] DndBeyondImportError),
}

pub struct DndBeyondFetchMessage {
    pub gen: u64,
    pub outcome: Result<ImportResult, DndBeyondFetchError>,
}

pub struct DndBeyondFetchTask {
    pub gen: u64,
    pub rx: std_mpsc::Receiver<DndBeyondFetchMessage>,
    cancel_tx: Option<oneshot::Sender<()>>,
}

impl DndBeyondFetchTask {
    /// Signals the background HTTP fetch to abort cleanly.
    pub fn cancel(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
    }
}

/// Fetches a public D&D Beyond character off the UI thread with no cookies or auth headers.
pub async fn fetch_public_dndbeyond_character(
    input: &str,
) -> Result<ImportResult, DndBeyondFetchError> {
    let target = normalize_dndbeyond_target(input)
        .map_err(|err| DndBeyondFetchError::InvalidTarget(err.to_string()))?;
    let mut imported = fetch_dndbeyond_from_url(&target.url, DNDBEYOND_FETCH_TIMEOUT).await?;
    match imported.character.dndbeyond_source.as_mut() {
        Some(src) if src.character_id == 0 => {
            src.character_id = target.character_id;
        }
        None => {
            imported.character.dndbeyond_source = Some(DndBeyondSource {
                character_id: target.character_id,
                campaign_id: None,
                avatar_url: imported.avatar_url.clone(),
                last_synced_at: None,
                sync_outbound: false,
                sync_inbound: false,
            });
        }
        Some(_) => {}
    }
    Ok(imported)
}

pub(crate) async fn fetch_dndbeyond_from_url(
    url: &str,
    timeout: Duration,
) -> Result<ImportResult, DndBeyondFetchError> {
    fetch_dndbeyond_from_url_with_bearer(url, None, timeout).await
}

pub(crate) async fn fetch_dndbeyond_bytes_from_url_with_bearer(
    url: &str,
    bearer: Option<&str>,
    timeout: Duration,
) -> Result<Vec<u8>, DndBeyondFetchError> {
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| DndBeyondFetchError::Network(e.to_string()))?;

    let mut req = client.get(url);
    if let Some(tok) = bearer {
        req = req.header(reqwest::header::AUTHORIZATION, format!("Bearer {tok}"));
    }

    let resp = req.send().await.map_err(|e| {
        if e.is_timeout() {
            DndBeyondFetchError::Timeout
        } else {
            let msg = e.to_string();
            #[cfg(feature = "ddb-auth")]
            let msg = if let Some(tok) = bearer {
                crate::ddb_auth::redact_secrets(&msg, &[tok])
            } else {
                msg
            };
            DndBeyondFetchError::Network(msg)
        }
    })?;

    let status = resp.status();
    let code = status.as_u16();
    if code == 401 || code == 403 || status.is_redirection() {
        #[cfg(feature = "ddb-auth")]
        if bearer.is_some() && code == 401 {
            return Err(DndBeyondFetchError::AuthRequired(String::from(
                "session rejected (HTTP 401)",
            )));
        }
        return Err(DndBeyondFetchError::PrivateCharacter);
    }
    if code == 404 {
        return Err(DndBeyondFetchError::NotFound);
    }
    if code == 429 {
        return Err(DndBeyondFetchError::RateLimited);
    }
    if !status.is_success() {
        return Err(DndBeyondFetchError::HttpStatus(code));
    }

    if let Some(len) = resp.content_length() {
        if len > DNDBEYOND_MAX_BODY_BYTES as u64 {
            return Err(DndBeyondFetchError::Network(format!(
                "response exceeds {} MiB size limit",
                DNDBEYOND_MAX_BODY_BYTES / (1024 * 1024)
            )));
        }
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| DndBeyondFetchError::Network(e.to_string()))?;
    if bytes.len() > DNDBEYOND_MAX_BODY_BYTES {
        return Err(DndBeyondFetchError::Network(format!(
            "response exceeds {} MiB size limit",
            DNDBEYOND_MAX_BODY_BYTES / (1024 * 1024)
        )));
    }

    Ok(bytes.to_vec())
}

pub(crate) async fn fetch_dndbeyond_from_url_with_bearer(
    url: &str,
    bearer: Option<&str>,
    timeout: Duration,
) -> Result<ImportResult, DndBeyondFetchError> {
    let bytes = fetch_dndbeyond_bytes_from_url_with_bearer(url, bearer, timeout).await?;
    parse_dndbeyond_json(&bytes).map_err(DndBeyondFetchError::from)
}

/// Spawns a background thread running a current-thread Tokio runtime to fetch a public D&D Beyond
/// character without blocking the UI thread.
pub fn spawn_public_dndbeyond_fetch(
    gen: u64,
    input: String,
    on_done: Arc<dyn Fn() + Send + Sync>,
) -> DndBeyondFetchTask {
    spawn_with_fetcher(gen, on_done, move || async move {
        fetch_public_dndbeyond_character(&input).await
    })
}

#[cfg(feature = "ddb-auth")]
pub const DDB_CHAR_SERVICE_BASE: &str = "https://character-service.dndbeyond.com/character/v5";
#[cfg(feature = "ddb-auth")]
pub const DDB_ACTIVE_CAMPAIGNS_URL: &str =
    "https://www.dndbeyond.com/api/campaign/stt/active-campaigns";
#[cfg(feature = "ddb-auth")]
pub const DDB_CHARACTER_LIST_URL: &str =
    "https://character-service.dndbeyond.com/character/v5/characters/list";
#[cfg(feature = "ddb-auth")]
pub const DDB_SCDS_URL: &str = "https://character-service-scds.dndbeyond.com/v2/characters";

#[cfg(feature = "ddb-auth")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdbCharacterSummary {
    pub id: u64,
    pub name: String,
    pub level: Option<u32>,
    pub race_name: Option<String>,
    pub class_description: Option<String>,
    pub campaign_id: Option<u64>,
    pub campaign_name: Option<String>,
    pub avatar_url: Option<String>,
    pub is_ready: bool,
}

#[cfg(feature = "ddb-auth")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdbCampaignSummary {
    pub id: u64,
    pub name: String,
    pub dm_id: Option<u64>,
    pub dm_username: Option<String>,
    pub player_count: Option<u32>,
}

#[cfg(feature = "ddb-auth")]
#[derive(Debug, Clone, PartialEq)]
pub struct DdbScdsResponse {
    pub found_characters: Vec<serde_json::Value>,
    pub queued_ids: Vec<u64>,
    pub not_found_ids: Vec<u64>,
}

#[cfg(feature = "ddb-auth")]
#[derive(Debug, Error)]
pub enum DdbWriteError {
    #[error("D&D Beyond sign-in required: {0}")]
    AuthRequired(String),
    #[error("D&D Beyond denied write access (403): {0}")]
    Forbidden(String),
    #[error("D&D Beyond rate limited request (429)")]
    RateLimited { retry_after_secs: Option<u64> },
    #[error("D&D Beyond server error ({0}): {1}")]
    ServerError(u16, String),
    #[error("D&D Beyond rejected request ({0}): {1}")]
    ClientError(u16, String),
    #[error("D&D Beyond network error: {0}")]
    Network(String),
}

#[cfg(feature = "ddb-auth")]
impl DdbWriteError {
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::ServerError(_, _) | Self::Network(_)
        )
    }

    pub fn retry_after_secs(&self) -> Option<u64> {
        match self {
            Self::RateLimited { retry_after_secs } => *retry_after_secs,
            _ => None,
        }
    }
}

#[cfg(feature = "ddb-auth")]
fn map_auth_err_to_fetch(err: crate::ddb_auth::DdbAuthError) -> DndBeyondFetchError {
    match err {
        crate::ddb_auth::DdbAuthError::NotSignedIn
        | crate::ddb_auth::DdbAuthError::SessionRejected(_) => {
            DndBeyondFetchError::AuthRequired(err.to_string())
        }
        other => DndBeyondFetchError::Network(other.to_string()),
    }
}

#[cfg(feature = "ddb-auth")]
pub(crate) fn map_auth_err_to_write(err: crate::ddb_auth::DdbAuthError) -> DdbWriteError {
    match err {
        crate::ddb_auth::DdbAuthError::NotSignedIn
        | crate::ddb_auth::DdbAuthError::SessionRejected(_) => {
            DdbWriteError::AuthRequired(err.to_string())
        }
        other => DdbWriteError::Network(other.to_string()),
    }
}

/// Fetches a public or private D&D Beyond character using the profile's in-memory bearer token,
/// retrying once after refreshing on HTTP 401.
#[cfg(feature = "ddb-auth")]
pub async fn fetch_dndbeyond_character_with_auth(
    input: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
) -> Result<ImportResult, DndBeyondFetchError> {
    let target = normalize_dndbeyond_target(input)
        .map_err(|err| DndBeyondFetchError::InvalidTarget(err.to_string()))?;
    let mut imported =
        fetch_dndbeyond_character_from_url_with_auth(&target.url, auth, profile_id).await?;
    match imported.character.dndbeyond_source.as_mut() {
        Some(src) if src.character_id == 0 => {
            src.character_id = target.character_id;
        }
        None => {
            imported.character.dndbeyond_source = Some(DndBeyondSource {
                character_id: target.character_id,
                campaign_id: None,
                avatar_url: imported.avatar_url.clone(),
                last_synced_at: None,
                sync_outbound: false,
                sync_inbound: false,
            });
        }
        Some(_) => {}
    }
    Ok(imported)
}

#[cfg(feature = "ddb-auth")]
pub(crate) async fn fetch_dndbeyond_bytes_from_url_with_auth(
    url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
) -> Result<Vec<u8>, DndBeyondFetchError> {
    let token = auth
        .bearer_token(profile_id)
        .await
        .map_err(map_auth_err_to_fetch)?;
    match fetch_dndbeyond_bytes_from_url_with_bearer(
        url,
        Some(token.as_str()),
        DNDBEYOND_FETCH_TIMEOUT,
    )
    .await
    {
        Err(DndBeyondFetchError::AuthRequired(_)) => {
            let refreshed = auth
                .force_refresh(profile_id)
                .await
                .map_err(map_auth_err_to_fetch)?;
            fetch_dndbeyond_bytes_from_url_with_bearer(
                url,
                Some(refreshed.as_str()),
                DNDBEYOND_FETCH_TIMEOUT,
            )
            .await
        }
        other => other,
    }
}

#[cfg(feature = "ddb-auth")]
pub(crate) async fn fetch_dndbeyond_character_from_url_with_auth(
    url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
) -> Result<ImportResult, DndBeyondFetchError> {
    let bytes = fetch_dndbeyond_bytes_from_url_with_auth(url, auth, profile_id).await?;
    parse_dndbeyond_json(&bytes).map_err(DndBeyondFetchError::from)
}

/// Spawns a background fetch using the profile's authenticated bearer token.
#[cfg(feature = "ddb-auth")]
pub fn spawn_authenticated_dndbeyond_fetch(
    gen: u64,
    input: String,
    auth: Arc<crate::ddb_auth::DdbAuthManager>,
    profile_id: String,
    on_done: Arc<dyn Fn() + Send + Sync>,
) -> DndBeyondFetchTask {
    spawn_with_fetcher(gen, on_done, move || async move {
        fetch_dndbeyond_character_with_auth(&input, &auth, &profile_id).await
    })
}

#[cfg(feature = "ddb-auth")]
pub(crate) async fn send_bearer_json_with_retry(
    client: &reqwest::Client,
    method: reqwest::Method,
    url: &str,
    body: Option<serde_json::Value>,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
) -> Result<serde_json::Value, DdbWriteError> {
    for attempt in 0..2 {
        let token = if attempt == 0 {
            auth.bearer_token(profile_id)
                .await
                .map_err(map_auth_err_to_write)?
        } else {
            auth.force_refresh(profile_id)
                .await
                .map_err(map_auth_err_to_write)?
        };
        let mut req = client
            .request(method.clone(), url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", token.as_str()),
            )
            .header(reqwest::header::ACCEPT, "application/json");
        if let Some(payload) = body.as_ref() {
            req = req
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(payload.to_string());
        }
        let resp = req.send().await.map_err(|e| {
            DdbWriteError::Network(crate::ddb_auth::redact_secrets(
                &e.to_string(),
                &[token.as_str()],
            ))
        })?;
        let status = resp.status();
        let code = status.as_u16();
        let retry_after_secs = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());
        let text = resp.text().await.unwrap_or_default();
        let clean = crate::ddb_auth::redact_secrets(&text, &[token.as_str()]);

        if code == 401 {
            if attempt == 0 {
                continue;
            }
            return Err(DdbWriteError::AuthRequired(String::from(
                "D&D Beyond rejected bearer token (HTTP 401)",
            )));
        }
        if code == 403 {
            return Err(DdbWriteError::Forbidden(clean));
        }
        if code == 429 {
            return Err(DdbWriteError::RateLimited { retry_after_secs });
        }
        if status.is_server_error() {
            return Err(DdbWriteError::ServerError(code, clean));
        }
        if !status.is_success() {
            return Err(DdbWriteError::ClientError(code, clean));
        }
        if text.trim().is_empty() {
            return Ok(serde_json::Value::Null);
        }
        return serde_json::from_str(&text)
            .map_err(|e| DdbWriteError::ClientError(code, format!("invalid JSON response: {e}")));
    }
    Err(DdbWriteError::AuthRequired(String::from(
        "D&D Beyond authentication retry exhausted",
    )))
}

#[cfg(feature = "ddb-auth")]
pub(crate) fn build_ddb_http_client() -> Result<reqwest::Client, DdbWriteError> {
    reqwest::Client::builder()
        .timeout(DNDBEYOND_FETCH_TIMEOUT)
        .user_agent(USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| DdbWriteError::Network(e.to_string()))
}

#[cfg(feature = "ddb-auth")]
pub async fn fetch_active_campaigns(
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
) -> Result<Vec<DdbCampaignSummary>, DdbWriteError> {
    fetch_active_campaigns_from_url(DDB_ACTIVE_CAMPAIGNS_URL, auth, profile_id).await
}

#[cfg(feature = "ddb-auth")]
pub struct DdbActiveCampaignsTask {
    rx: std_mpsc::Receiver<Result<Vec<DdbCampaignSummary>, DdbWriteError>>,
}

#[cfg(feature = "ddb-auth")]
impl DdbActiveCampaignsTask {
    pub fn try_recv(&self) -> Result<Result<Vec<DdbCampaignSummary>, DdbWriteError>, std_mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}

/// Spawns a background thread to fetch D&D Beyond active campaigns without blocking the UI thread.
#[cfg(feature = "ddb-auth")]
pub fn spawn_fetch_active_campaigns(
    auth: Arc<crate::ddb_auth::DdbAuthManager>,
    profile_id: String,
    on_done: Arc<dyn Fn() + Send + Sync>,
) -> DdbActiveCampaignsTask {
    let (tx, rx) = std_mpsc::channel();
    std::thread::spawn(move || {
        let outcome = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt.block_on(fetch_active_campaigns(&auth, &profile_id)),
            Err(err) => Err(DdbWriteError::Network(err.to_string())),
        };
        let _ = tx.send(outcome);
        (on_done)();
    });
    DdbActiveCampaignsTask { rx }
}

#[cfg(feature = "ddb-auth")]
pub(crate) async fn fetch_active_campaigns_from_url(
    url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
) -> Result<Vec<DdbCampaignSummary>, DdbWriteError> {
    let client = build_ddb_http_client()?;
    let val = send_bearer_json_with_retry(
        &client,
        reqwest::Method::GET,
        url,
        None,
        auth,
        profile_id,
    )
    .await?;
    let mut out = Vec::new();
    if let Some(arr) = val.get("data").and_then(serde_json::Value::as_array) {
        for item in arr {
            let Some(id) = item.get("id").and_then(serde_json::Value::as_u64) else {
                continue;
            };
            let name = item
                .get("name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Campaign")
                .to_string();
            let dm_id = item.get("dmId").and_then(serde_json::Value::as_u64);
            let dm_username = item
                .get("dmUsername")
                .and_then(serde_json::Value::as_str)
                .map(ToString::to_string);
            let player_count = item
                .get("playerCount")
                .and_then(serde_json::Value::as_u64)
                .map(|n| n as u32);
            out.push(DdbCampaignSummary {
                id,
                name,
                dm_id,
                dm_username,
                player_count,
            });
        }
    }
    Ok(out)
}

#[cfg(feature = "ddb-auth")]
pub async fn fetch_user_characters(
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
) -> Result<Vec<DdbCharacterSummary>, DdbWriteError> {
    fetch_user_characters_from_url(DDB_CHARACTER_LIST_URL, auth, profile_id).await
}

#[cfg(feature = "ddb-auth")]
pub struct DdbUserCharactersTask {
    rx: std_mpsc::Receiver<Result<Vec<DdbCharacterSummary>, DdbWriteError>>,
}

#[cfg(feature = "ddb-auth")]
impl DdbUserCharactersTask {
    pub fn try_recv(
        &self,
    ) -> Result<Result<Vec<DdbCharacterSummary>, DdbWriteError>, std_mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}

/// Spawns a background thread to fetch the signed-in account's D&D Beyond characters without
/// blocking the UI thread.
#[cfg(feature = "ddb-auth")]
pub fn spawn_fetch_user_characters(
    auth: Arc<crate::ddb_auth::DdbAuthManager>,
    profile_id: String,
    on_done: Arc<dyn Fn() + Send + Sync>,
) -> DdbUserCharactersTask {
    let (tx, rx) = std_mpsc::channel();
    std::thread::spawn(move || {
        let outcome = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt.block_on(fetch_user_characters(&auth, &profile_id)),
            Err(err) => Err(DdbWriteError::Network(err.to_string())),
        };
        let _ = tx.send(outcome);
        (on_done)();
    });
    DdbUserCharactersTask { rx }
}

#[cfg(feature = "ddb-auth")]
fn opt_non_empty_str(obj: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

#[cfg(feature = "ddb-auth")]
fn append_character_summaries(
    val: &serde_json::Value,
    out: &mut Vec<DdbCharacterSummary>,
    seen: &mut std::collections::HashSet<u64>,
) -> usize {
    let Some(arr) = val
        .get("data")
        .and_then(|d| d.get("characters"))
        .and_then(serde_json::Value::as_array)
    else {
        return 0;
    };
    let mut added = 0usize;
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let Some(id) = obj.get("id").and_then(serde_json::Value::as_u64).filter(|&id| id > 0) else {
            continue;
        };
        if !seen.insert(id) {
            continue;
        }
        let name = opt_non_empty_str(obj, "name").unwrap_or_else(|| format!("Character #{id}"));
        let level = obj
            .get("level")
            .and_then(serde_json::Value::as_u64)
            .map(|n| n as u32);
        let race_name = opt_non_empty_str(obj, "raceName");
        let class_description = opt_non_empty_str(obj, "classDescription")
            .or_else(|| opt_non_empty_str(obj, "characterSecondaryInfo"));
        let campaign_id = obj
            .get("campaignId")
            .and_then(serde_json::Value::as_u64)
            .filter(|&cid| cid > 0);
        let campaign_name = opt_non_empty_str(obj, "campaignName");
        let avatar_url = opt_non_empty_str(obj, "avatarUrl");
        let is_ready = obj
            .get("isReady")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(true);
        out.push(DdbCharacterSummary {
            id,
            name,
            level,
            race_name,
            class_description,
            campaign_id,
            campaign_name,
            avatar_url,
            is_ready,
        });
        added += 1;
    }
    added
}

#[cfg(feature = "ddb-auth")]
pub(crate) async fn fetch_user_characters_from_url(
    base_url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
) -> Result<Vec<DdbCharacterSummary>, DdbWriteError> {
    let token = auth
        .bearer_token(profile_id)
        .await
        .map_err(map_auth_err_to_write)?;
    let user_id = token
        .identity
        .user_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            DdbWriteError::ClientError(0, String::from("D&D Beyond token missing user id"))
        })?
        .to_string();

    let client = build_ddb_http_client()?;
    let first_url = format!("{base_url}?userId={user_id}");
    let first = send_bearer_json_with_retry(
        &client,
        reqwest::Method::GET,
        &first_url,
        None,
        auth,
        profile_id,
    )
    .await?;

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let _ = append_character_summaries(&first, &mut out, &mut seen);

    let pagination = first.get("pagination").and_then(serde_json::Value::as_object);
    let total = pagination
        .and_then(|p| p.get("total"))
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(out.len() as u64) as usize;
    let take = pagination
        .and_then(|p| p.get("take"))
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    let mut next_skip = pagination
        .and_then(|p| p.get("skip"))
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize
        + out.len();

    let mut page = 1usize;
    while out.len() < total && take > 0 && page < 10 {
        let page_url = format!("{base_url}?userId={user_id}&skip={next_skip}&take={take}");
        let Ok(val) = send_bearer_json_with_retry(
            &client,
            reqwest::Method::GET,
            &page_url,
            None,
            auth,
            profile_id,
        )
        .await
        else {
            break;
        };
        let added = append_character_summaries(&val, &mut out, &mut seen);
        if added == 0 {
            break;
        }
        next_skip += take;
        page += 1;
    }

    Ok(out)
}

#[cfg(feature = "ddb-auth")]
pub async fn fetch_scds_characters(
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_ids: &[u64],
) -> Result<DdbScdsResponse, DdbWriteError> {
    fetch_scds_characters_from_url(DDB_SCDS_URL, auth, profile_id, character_ids).await
}

#[cfg(feature = "ddb-auth")]
pub(crate) async fn fetch_scds_characters_from_url(
    url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_ids: &[u64],
) -> Result<DdbScdsResponse, DdbWriteError> {
    let client = build_ddb_http_client()?;
    let body = serde_json::json!({ "characterIds": character_ids });
    let val = send_bearer_json_with_retry(
        &client,
        reqwest::Method::POST,
        url,
        Some(body),
        auth,
        profile_id,
    )
    .await?;
    let u64_list = |key: &str| {
        val.get(key)
            .and_then(serde_json::Value::as_array)
            .map(|a| a.iter().filter_map(serde_json::Value::as_u64).collect())
            .unwrap_or_default()
    };
    Ok(DdbScdsResponse {
        found_characters: val
            .get("foundCharacters")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default(),
        queued_ids: u64_list("queuedIds"),
        not_found_ids: u64_list("notFoundIds"),
    })
}

#[cfg(feature = "ddb-auth")]
async fn put_ddb_endpoint(
    base_url: &str,
    path: &str,
    payload: serde_json::Value,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
) -> Result<(), DdbWriteError> {
    let client = build_ddb_http_client()?;
    let url = format!("{}{}", base_url.trim_end_matches('/'), path);
    let _ = send_bearer_json_with_retry(
        &client,
        reqwest::Method::PUT,
        &url,
        Some(payload),
        auth,
        profile_id,
    )
    .await?;
    Ok(())
}

#[cfg(feature = "ddb-auth")]
pub async fn put_hp_at(
    base_url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    removed_hp: i64,
    temp_hp: i64,
) -> Result<(), DdbWriteError> {
    put_ddb_endpoint(
        base_url,
        "/life/hp/damage-taken",
        serde_json::json!({
            "removedHitPoints": removed_hp.max(0),
            "temporaryHitPoints": temp_hp.max(0),
            "characterId": character_id,
        }),
        auth,
        profile_id,
    )
    .await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_death_saves_at(
    base_url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    success_count: i64,
    fail_count: i64,
) -> Result<(), DdbWriteError> {
    put_ddb_endpoint(
        base_url,
        "/life/death-saves",
        serde_json::json!({
            "successCount": success_count.clamp(0, 3),
            "failCount": fail_count.clamp(0, 3),
            "characterId": character_id,
        }),
        auth,
        profile_id,
    )
    .await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_spell_slots_at(
    base_url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    used_slots: [i64; 9],
) -> Result<(), DdbWriteError> {
    put_ddb_endpoint(
        base_url,
        "/spell/slots",
        serde_json::json!({
            "level1": used_slots[0].max(0),
            "level2": used_slots[1].max(0),
            "level3": used_slots[2].max(0),
            "level4": used_slots[3].max(0),
            "level5": used_slots[4].max(0),
            "level6": used_slots[5].max(0),
            "level7": used_slots[6].max(0),
            "level8": used_slots[7].max(0),
            "level9": used_slots[8].max(0),
            "characterId": character_id,
        }),
        auth,
        profile_id,
    )
    .await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_pact_magic_at(
    base_url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    used_pact: [i64; 5],
) -> Result<(), DdbWriteError> {
    put_ddb_endpoint(
        base_url,
        "/spell/pact-magic",
        serde_json::json!({
            "level1": used_pact[0].max(0),
            "level2": used_pact[1].max(0),
            "level3": used_pact[2].max(0),
            "level4": used_pact[3].max(0),
            "level5": used_pact[4].max(0),
            "characterId": character_id,
        }),
        auth,
        profile_id,
    )
    .await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_limited_use_at(
    base_url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    action_id: i64,
    entity_type_id: i64,
    uses: i64,
) -> Result<(), DdbWriteError> {
    put_ddb_endpoint(
        base_url,
        "/action/limited-use",
        serde_json::json!({
            "id": action_id,
            "entityTypeId": entity_type_id,
            "uses": uses.max(0),
            "characterId": character_id,
        }),
        auth,
        profile_id,
    )
    .await
}

#[cfg(feature = "ddb-auth")]
#[allow(clippy::too_many_arguments)]
pub async fn put_currency_at(
    base_url: &str,
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    cp: i64,
    sp: i64,
    ep: i64,
    gp: i64,
    pp: i64,
) -> Result<(), DdbWriteError> {
    put_ddb_endpoint(
        base_url,
        "/inventory/currency",
        serde_json::json!({
            "cp": cp.max(0),
            "sp": sp.max(0),
            "ep": ep.max(0),
            "gp": gp.max(0),
            "pp": pp.max(0),
            "characterId": character_id,
        }),
        auth,
        profile_id,
    )
    .await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_hp(
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    removed_hp: i64,
    temp_hp: i64,
) -> Result<(), DdbWriteError> {
    put_hp_at(DDB_CHAR_SERVICE_BASE, auth, profile_id, character_id, removed_hp, temp_hp).await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_death_saves(
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    success_count: i64,
    fail_count: i64,
) -> Result<(), DdbWriteError> {
    put_death_saves_at(
        DDB_CHAR_SERVICE_BASE,
        auth,
        profile_id,
        character_id,
        success_count,
        fail_count,
    )
    .await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_spell_slots(
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    used_slots: [i64; 9],
) -> Result<(), DdbWriteError> {
    put_spell_slots_at(DDB_CHAR_SERVICE_BASE, auth, profile_id, character_id, used_slots).await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_pact_magic(
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    used_pact: [i64; 5],
) -> Result<(), DdbWriteError> {
    put_pact_magic_at(DDB_CHAR_SERVICE_BASE, auth, profile_id, character_id, used_pact).await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_limited_use(
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    action_id: i64,
    entity_type_id: i64,
    uses: i64,
) -> Result<(), DdbWriteError> {
    put_limited_use_at(
        DDB_CHAR_SERVICE_BASE,
        auth,
        profile_id,
        character_id,
        action_id,
        entity_type_id,
        uses,
    )
    .await
}

#[cfg(feature = "ddb-auth")]
pub async fn put_currency(
    auth: &crate::ddb_auth::DdbAuthManager,
    profile_id: &str,
    character_id: u64,
    cp: i64,
    sp: i64,
    ep: i64,
    gp: i64,
    pp: i64,
) -> Result<(), DdbWriteError> {
    put_currency_at(DDB_CHAR_SERVICE_BASE, auth, profile_id, character_id, cp, sp, ep, gp, pp).await
}

fn spawn_with_fetcher<F, Fut>(
    gen: u64,
    on_done: Arc<dyn Fn() + Send + Sync>,
    make_fut: F,
) -> DndBeyondFetchTask
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<ImportResult, DndBeyondFetchError>>,
{
    let (tx, rx) = std_mpsc::channel();
    let (cancel_tx, cancel_rx) = oneshot::channel::<()>();

    std::thread::spawn(move || {
        let outcome = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt.block_on(async move {
                tokio::select! {
                    _ = cancel_rx => Err(DndBeyondFetchError::Cancelled),
                    res = make_fut() => res,
                }
            }),
            Err(err) => Err(DndBeyondFetchError::Network(err.to_string())),
        };
        let _ = tx.send(DndBeyondFetchMessage { gen, outcome });
        (on_done)();
    });

    DndBeyondFetchTask {
        gen,
        rx,
        cancel_tx: Some(cancel_tx),
    }
}

#[derive(Debug, Error)]
pub enum DndBeyondAvatarError {
    #[error("{0}")]
    InvalidUrl(String),
    #[error("disallowed avatar redirect: {0}")]
    DisallowedRedirect(String),
    #[error("avatar URL exceeded maximum redirect limit")]
    TooManyRedirects,
    #[error("avatar image exceeds 5 MiB size limit")]
    TooLarge,
    #[error("avatar server returned HTTP status {0}")]
    HttpStatus(u16),
    #[error("avatar download timed out after 10 seconds")]
    Timeout,
    #[error("network error downloading avatar: {0}")]
    Network(String),
    #[error("invalid avatar image: {0}")]
    InvalidImage(String),
    #[error("avatar download cancelled")]
    Cancelled,
}

pub struct DndBeyondAvatarFetchMessage {
    pub gen: u64,
    pub outcome: Result<PreparedImage, DndBeyondAvatarError>,
}

pub struct DndBeyondAvatarFetchTask {
    pub gen: u64,
    pub rx: std_mpsc::Receiver<DndBeyondAvatarFetchMessage>,
    cancel_tx: Option<oneshot::Sender<()>>,
}

impl DndBeyondAvatarFetchTask {
    /// Signals the background avatar download to abort cleanly.
    pub fn cancel(&mut self) {
        if let Some(tx) = self.cancel_tx.take() {
            let _ = tx.send(());
        }
    }
}

/// Downloads and normalizes a D&D Beyond avatar from an allowlisted HTTPS URL,
/// re-validating every redirect hop against the allowlist.
pub async fn fetch_dndbeyond_avatar(raw_url: &str) -> Result<PreparedImage, DndBeyondAvatarError> {
    let validated = validate_dndbeyond_avatar_url(raw_url)
        .map_err(|err| DndBeyondAvatarError::InvalidUrl(err.to_string()))?;
    fetch_dndbeyond_avatar_from_url(&validated, DNDBEYOND_AVATAR_TIMEOUT).await
}

pub(crate) async fn fetch_dndbeyond_avatar_from_url(
    start_url: &str,
    timeout: Duration,
) -> Result<PreparedImage, DndBeyondAvatarError> {
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| DndBeyondAvatarError::Network(e.to_string()))?;

    let mut current_url = start_url.to_string();
    for hop in 0..=DNDBEYOND_AVATAR_MAX_REDIRECTS {
        let mut resp = client.get(&current_url).send().await.map_err(|e| {
            if e.is_timeout() {
                DndBeyondAvatarError::Timeout
            } else {
                DndBeyondAvatarError::Network(e.to_string())
            }
        })?;

        let status = resp.status();
        if status.is_redirection() {
            if hop == DNDBEYOND_AVATAR_MAX_REDIRECTS {
                return Err(DndBeyondAvatarError::TooManyRedirects);
            }
            let location = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    DndBeyondAvatarError::DisallowedRedirect(String::from("missing Location header"))
                })?;
            let resolved = resolve_redirect_url(&current_url, location);
            let next_url = validate_dndbeyond_avatar_url(&resolved)
                .map_err(|err| DndBeyondAvatarError::DisallowedRedirect(err.to_string()))?;
            current_url = next_url;
            continue;
        }

        if !status.is_success() {
            return Err(DndBeyondAvatarError::HttpStatus(status.as_u16()));
        }

        if let Some(len) = resp.content_length() {
            if len > DNDBEYOND_AVATAR_MAX_BYTES as u64 {
                return Err(DndBeyondAvatarError::TooLarge);
            }
        }

        let mut buf = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| {
            if e.is_timeout() {
                DndBeyondAvatarError::Timeout
            } else {
                DndBeyondAvatarError::Network(e.to_string())
            }
        })? {
            if buf.len().saturating_add(chunk.len()) > DNDBEYOND_AVATAR_MAX_BYTES {
                return Err(DndBeyondAvatarError::TooLarge);
            }
            buf.extend_from_slice(&chunk);
        }

        return prepare_token_image(&buf)
            .map_err(|err| DndBeyondAvatarError::InvalidImage(err.to_string()));
    }

    Err(DndBeyondAvatarError::TooManyRedirects)
}

fn resolve_redirect_url(current_url: &str, location: &str) -> String {
    if location.starts_with('/') {
        if let Some(scheme_end) = current_url.find("://") {
            let after_scheme = &current_url[scheme_end + 3..];
            let origin_end = after_scheme
                .find('/')
                .map(|i| scheme_end + 3 + i)
                .unwrap_or(current_url.len());
            return format!("{}{}", &current_url[..origin_end], location);
        }
    }
    location.to_string()
}

/// Spawns a background thread running a current-thread Tokio runtime to download
/// and normalize a D&D Beyond avatar without blocking the UI thread.
pub fn spawn_dndbeyond_avatar_fetch(
    gen: u64,
    url: String,
    on_done: Arc<dyn Fn() + Send + Sync>,
) -> DndBeyondAvatarFetchTask {
    spawn_avatar_with_fetcher(gen, on_done, move || async move {
        fetch_dndbeyond_avatar(&url).await
    })
}

fn spawn_avatar_with_fetcher<F, Fut>(
    gen: u64,
    on_done: Arc<dyn Fn() + Send + Sync>,
    make_fut: F,
) -> DndBeyondAvatarFetchTask
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = Result<PreparedImage, DndBeyondAvatarError>>,
{
    let (tx, rx) = std_mpsc::channel();
    let (cancel_tx, cancel_rx) = oneshot::channel::<()>();

    std::thread::spawn(move || {
        let outcome = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(rt) => rt.block_on(async move {
                tokio::select! {
                    _ = cancel_rx => Err(DndBeyondAvatarError::Cancelled),
                    res = make_fut() => res,
                }
            }),
            Err(err) => Err(DndBeyondAvatarError::Network(err.to_string())),
        };
        let _ = tx.send(DndBeyondAvatarFetchMessage { gen, outcome });
        (on_done)();
    });

    DndBeyondAvatarFetchTask {
        gen,
        rx,
        cancel_tx: Some(cancel_tx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn spawn_mock_http_server(status: &str, body: &str, delay: Duration) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock http");
        let port = listener.local_addr().unwrap().port();
        let status = status.to_string();
        let body = body.to_string();

        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                if !delay.is_zero() {
                    std::thread::sleep(delay);
                }
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
        });

        format!("http://127.0.0.1:{port}/character/v5/character/12345")
    }

    #[tokio::test]
    async fn fetch_dndbeyond_parses_200_and_maps_errors() {
        let valid_body = r#"{"success":true,"data":{"name":"Kestrel","baseHitPoints":14,"classes":[{"level":2,"isStartingClass":true,"definition":{"name":"Ranger","hitDice":10}}],"stats":[{"id":1,"value":12},{"id":2,"value":16},{"id":3,"value":12},{"id":4,"value":10},{"id":5,"value":14},{"id":6,"value":10}]}}"#;
        let ok_url = spawn_mock_http_server("200 OK", valid_body, Duration::ZERO);
        let imported = fetch_dndbeyond_from_url(&ok_url, Duration::from_secs(5))
            .await
            .expect("200 OK should parse");
        assert_eq!(imported.character.name, "Kestrel");
        assert_eq!(imported.detected_edition, "2014");

        for status in ["401 Unauthorized", "403 Forbidden"] {
            let url = spawn_mock_http_server(status, r#"{"success":false}"#, Duration::ZERO);
            let err = fetch_dndbeyond_from_url(&url, Duration::from_secs(5))
                .await
                .unwrap_err();
            assert!(
                matches!(err, DndBeyondFetchError::PrivateCharacter),
                "expected PrivateCharacter for {status}, got {err:?}"
            );
            let msg = err.to_string();
            assert!(msg.contains("Public") && msg.contains(".json"), "{msg}");
        }

        let bad_json_url = spawn_mock_http_server("200 OK", "{broken", Duration::ZERO);
        let bad_err = fetch_dndbeyond_from_url(&bad_json_url, Duration::from_secs(5))
            .await
            .unwrap_err();
        assert!(matches!(
            bad_err,
            DndBeyondFetchError::Import(DndBeyondImportError::InvalidJson(_))
        ));
    }

    #[test]
    fn spawn_public_fetch_supports_cancellation_and_ignores_late_response() {
        let slow_url = spawn_mock_http_server(
            "200 OK",
            r#"{"name":"Delayed","stats":[]}"#,
            Duration::from_secs(3),
        );
        let (done_tx, done_rx) = std_mpsc::channel();
        let mut task = spawn_with_fetcher(
            7,
            Arc::new(move || {
                let _ = done_tx.send(());
            }),
            move || async move { fetch_dndbeyond_from_url(&slow_url, Duration::from_secs(5)).await },
        );

        task.cancel();
        let msg = task
            .rx
            .recv_timeout(Duration::from_secs(2))
            .expect("cancelled task should finish promptly");
        assert_eq!(msg.gen, 7);
        assert!(matches!(msg.outcome, Err(DndBeyondFetchError::Cancelled)));
        done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("on_done callback should fire");
    }

    fn spawn_mock_raw_http_server(
        status: &str,
        content_type: &str,
        extra_headers: &str,
        body: Vec<u8>,
        delay: Duration,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock http");
        let port = listener.local_addr().unwrap().port();
        let status = status.to_string();
        let content_type = content_type.to_string();
        let extra_headers = extra_headers.to_string();

        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                if !delay.is_zero() {
                    std::thread::sleep(delay);
                }
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            }
        });

        format!("http://127.0.0.1:{port}/avatars/test.png")
    }

    // Minimal valid 1x1 RGBA PNG fixture.
    const ONE_BY_ONE_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    #[tokio::test]
    async fn fetch_avatar_normalizes_valid_png_and_enforces_limits_and_redirects() {
        let ok_url = spawn_mock_raw_http_server(
            "200 OK",
            "image/png",
            "",
            ONE_BY_ONE_PNG.to_vec(),
            Duration::ZERO,
        );
        let prepared = fetch_dndbeyond_avatar_from_url(&ok_url, Duration::from_secs(5))
            .await
            .expect("valid PNG should normalize");
        assert_eq!(prepared.width, 1);
        assert_eq!(prepared.height, 1);
        assert!(!prepared.hash.is_empty());

        let oversized_url = spawn_mock_raw_http_server(
            "200 OK",
            "image/png",
            "",
            vec![0u8; DNDBEYOND_AVATAR_MAX_BYTES + 1],
            Duration::ZERO,
        );
        let oversized_err =
            fetch_dndbeyond_avatar_from_url(&oversized_url, Duration::from_secs(5))
                .await
                .unwrap_err();
        assert!(matches!(oversized_err, DndBeyondAvatarError::TooLarge));

        let bad_redir_url = spawn_mock_raw_http_server(
            "302 Found",
            "text/plain",
            "Location: https://evil.example/avatar.png\r\n",
            Vec::new(),
            Duration::ZERO,
        );
        let redir_err = fetch_dndbeyond_avatar_from_url(&bad_redir_url, Duration::from_secs(5))
            .await
            .unwrap_err();
        assert!(matches!(
            redir_err,
            DndBeyondAvatarError::DisallowedRedirect(_)
        ));

        let http_redir_url = spawn_mock_raw_http_server(
            "302 Found",
            "text/plain",
            "Location: http://www.dndbeyond.com/avatars/a.png\r\n",
            Vec::new(),
            Duration::ZERO,
        );
        let http_redir_err =
            fetch_dndbeyond_avatar_from_url(&http_redir_url, Duration::from_secs(5))
                .await
                .unwrap_err();
        assert!(matches!(
            http_redir_err,
            DndBeyondAvatarError::DisallowedRedirect(_)
        ));

        let upfront_err = fetch_dndbeyond_avatar("https://evil.example/avatars/a.png")
            .await
            .unwrap_err();
        assert!(matches!(upfront_err, DndBeyondAvatarError::InvalidUrl(_)));
    }

    #[test]
    fn spawn_avatar_fetch_supports_cancellation() {
        let slow_url = spawn_mock_raw_http_server(
            "200 OK",
            "image/png",
            "",
            ONE_BY_ONE_PNG.to_vec(),
            Duration::from_secs(3),
        );
        let (done_tx, done_rx) = std_mpsc::channel();
        let mut task = spawn_avatar_with_fetcher(
            9,
            Arc::new(move || {
                let _ = done_tx.send(());
            }),
            move || async move {
                fetch_dndbeyond_avatar_from_url(&slow_url, Duration::from_secs(5)).await
            },
        );
        task.cancel();
        let msg = task
            .rx
            .recv_timeout(Duration::from_secs(2))
            .expect("cancelled avatar fetch should finish promptly");
        assert_eq!(msg.gen, 9);
        assert!(matches!(msg.outcome, Err(DndBeyondAvatarError::Cancelled)));
        done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("on_done callback should fire");
    }

    #[cfg(feature = "ddb-auth")]
    mod ddb_auth_client_tests {
        use super::*;
        use crate::ddb_auth::{DdbAuthManager, MemoryCredentialStore};
        use std::sync::Mutex;

        fn b64url(input: &[u8]) -> String {
            const TABLE: &[u8; 64] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
            let mut out = String::new();
            let mut i = 0;
            while i < input.len() {
                let b0 = input[i];
                let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
                let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
                out.push(TABLE[(b0 >> 2) as usize] as char);
                out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
                if i + 1 < input.len() {
                    out.push(TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
                }
                if i + 2 < input.len() {
                    out.push(TABLE[(b2 & 0x3F) as usize] as char);
                }
                i += 3;
            }
            out
        }

        fn make_jwt(tag: &str) -> String {
            let exp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
                + 300;
            let h = b64url(br#"{"alg":"HS256","typ":"JWT"}"#);
            let p = b64url(
                serde_json::json!({
                    "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/nameidentifier": "123",
                    "displayName": tag,
                    "exp": exp
                })
                .to_string()
                .as_bytes(),
            );
            format!("{h}.{p}.sig")
        }

        #[derive(Debug, Clone)]
        struct RecordedReq {
            method: String,
            path: String,
            auth_header: Option<String>,
            body: String,
        }

        fn spawn_seq_server(
            responses: Vec<(&'static str, &'static str, String)>,
        ) -> (String, Arc<Mutex<Vec<RecordedReq>>>) {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock seq server");
            let port = listener.local_addr().unwrap().port();
            let recorded = Arc::new(Mutex::new(Vec::new()));
            let rec_bg = Arc::clone(&recorded);
            std::thread::spawn(move || {
                for (status, extra_hdr, body) in responses {
                    let Ok((mut stream, _)) = listener.accept() else {
                        break;
                    };
                    let mut raw = Vec::new();
                    let mut chunk = [0u8; 4096];
                    let header_end = loop {
                        let n = stream.read(&mut chunk).unwrap_or(0);
                        if n == 0 {
                            break raw.len();
                        }
                        raw.extend_from_slice(&chunk[..n]);
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            break pos + 4;
                        }
                    };
                    let head = String::from_utf8_lossy(&raw[..header_end]).to_string();
                    let mut lines = head.lines();
                    let req_line = lines.next().unwrap_or("");
                    let mut parts = req_line.split_whitespace();
                    let method = parts.next().unwrap_or("").to_string();
                    let path = parts.next().unwrap_or("").to_string();
                    let mut auth_header = None;
                    let mut content_len = 0usize;
                    for line in lines {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.eq_ignore_ascii_case("authorization") {
                                auth_header = Some(v.trim().to_string());
                            } else if k.eq_ignore_ascii_case("content-length") {
                                content_len = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                    let mut body_bytes = raw[header_end..].to_vec();
                    while body_bytes.len() < content_len {
                        let n = stream.read(&mut chunk).unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        body_bytes.extend_from_slice(&chunk[..n]);
                    }
                    let body_str = String::from_utf8_lossy(&body_bytes[..content_len.min(body_bytes.len())]).to_string();
                    rec_bg.lock().unwrap().push(RecordedReq {
                        method,
                        path,
                        auth_header,
                        body: body_str,
                    });
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra_hdr}Connection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                }
            });
            (format!("http://127.0.0.1:{port}"), recorded)
        }

        #[tokio::test]
        async fn bearer_fetch_retries_once_on_401_and_fetches_campaigns_and_scds() {
            let tok1 = make_jwt("first");
            let tok2 = make_jwt("second");
            let (auth_base, _) = spawn_seq_server(vec![
                ("200 OK", "", serde_json::json!({ "token": tok1, "ttl": 300 }).to_string()),
                ("200 OK", "", serde_json::json!({ "token": tok2, "ttl": 300 }).to_string()),
            ]);
            let char_json = r#"{"success":true,"data":{"id":99,"name":"Rowan","classes":[{"level":1,"isStartingClass":true,"definition":{"name":"Scholar"}}],"stats":[{"id":1,"value":10}]}}"#;
            let (api_base, reqs) = spawn_seq_server(vec![
                ("401 Unauthorized", "", r#"{"success":false}"#.to_string()),
                ("200 OK", "", char_json.to_string()),
                (
                    "200 OK",
                    "",
                    r#"{"status":"success","data":[{"id":701,"name":"Northwind","dmId":11,"dmUsername":"gm","playerCount":4}]}"#.to_string(),
                ),
                (
                    "200 OK",
                    "",
                    r#"{"foundCharacters":[{"characterId":99}],"queuedIds":[100],"notFoundIds":[101]}"#.to_string(),
                ),
            ]);

            let store = Arc::new(MemoryCredentialStore::default());
            let auth = DdbAuthManager::with_auth_url(store, format!("{auth_base}/v1/cobalt-token"));
            auth.save_session("prof-a", "cookie-a").unwrap();

            let imported = fetch_dndbeyond_character_from_url_with_auth(
                &format!("{api_base}/character/v5/character/99?includeCustomItems=true"),
                &auth,
                "prof-a",
            )
            .await
            .unwrap();
            assert_eq!(imported.character.name, "Rowan");

            let camps = fetch_active_campaigns_from_url(
                &format!("{api_base}/api/campaign/stt/active-campaigns"),
                &auth,
                "prof-a",
            )
            .await
            .unwrap();
            assert_eq!(camps.len(), 1);
            assert_eq!(camps[0].id, 701);

            let scds = fetch_scds_characters_from_url(
                &format!("{api_base}/v2/characters"),
                &auth,
                "prof-a",
                &[99, 100, 101],
            )
            .await
            .unwrap();
            assert_eq!(scds.found_characters.len(), 1);
            assert_eq!(scds.queued_ids, vec![100]);
            assert_eq!(scds.not_found_ids, vec![101]);

            let list = reqs.lock().unwrap();
            assert_eq!(list[0].auth_header.as_deref(), Some(format!("Bearer {tok1}")).as_deref());
            assert_eq!(list[1].auth_header.as_deref(), Some(format!("Bearer {tok2}")).as_deref());
            assert_eq!(list[2].method, "GET");
            assert_eq!(list[3].method, "POST");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&list[3].body).unwrap(),
                serde_json::json!({ "characterIds": [99, 100, 101] })
            );
        }

        #[tokio::test]
        async fn all_six_put_writebacks_and_error_mappings_match_wire_contract() {
            let tok = make_jwt("writer");
            let (auth_base, _) = spawn_seq_server(vec![
                ("200 OK", "", serde_json::json!({ "token": tok, "ttl": 300 }).to_string()),
            ]);
            let ok = r#"{"success":true}"#.to_string();
            let (api_base, reqs) = spawn_seq_server(vec![
                ("200 OK", "", ok.clone()),
                ("200 OK", "", ok.clone()),
                ("200 OK", "", ok.clone()),
                ("200 OK", "", ok.clone()),
                ("200 OK", "", ok.clone()),
                ("200 OK", "", ok.clone()),
                ("403 Forbidden", "", r#"{"success":false,"message":"denied"}"#.to_string()),
                ("429 Too Many Requests", "Retry-After: 7\r\n", r#"{"success":false}"#.to_string()),
            ]);

            let store = Arc::new(MemoryCredentialStore::default());
            let auth = DdbAuthManager::with_auth_url(store, format!("{auth_base}/v1/cobalt-token"));
            auth.save_session("prof-w", "cookie-w").unwrap();

            put_hp_at(&api_base, &auth, "prof-w", 42, 6, 3).await.unwrap();
            put_death_saves_at(&api_base, &auth, "prof-w", 42, 2, 1).await.unwrap();
            put_spell_slots_at(&api_base, &auth, "prof-w", 42, [1, 2, 0, 0, 0, 0, 0, 0, 0]).await.unwrap();
            put_pact_magic_at(&api_base, &auth, "prof-w", 42, [0, 1, 0, 0, 0]).await.unwrap();
            put_limited_use_at(&api_base, &auth, "prof-w", 42, 501, 222, 2).await.unwrap();
            put_currency_at(&api_base, &auth, "prof-w", 42, 1, 2, 3, 4, 5).await.unwrap();

            let err403 = put_hp_at(&api_base, &auth, "prof-w", 42, 0, 0).await.unwrap_err();
            assert!(matches!(err403, DdbWriteError::Forbidden(_)));

            let err429 = put_hp_at(&api_base, &auth, "prof-w", 42, 0, 0).await.unwrap_err();
            assert!(matches!(err429, DdbWriteError::RateLimited { retry_after_secs: Some(7) }));

            let list = reqs.lock().unwrap();
            assert_eq!(list[0].method, "PUT");
            assert_eq!(list[0].path, "/life/hp/damage-taken");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&list[0].body).unwrap(),
                serde_json::json!({ "removedHitPoints": 6, "temporaryHitPoints": 3, "characterId": 42 })
            );
            assert_eq!(list[1].path, "/life/death-saves");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&list[1].body).unwrap(),
                serde_json::json!({ "successCount": 2, "failCount": 1, "characterId": 42 })
            );
            assert_eq!(list[2].path, "/spell/slots");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&list[2].body).unwrap(),
                serde_json::json!({
                    "level1": 1, "level2": 2, "level3": 0, "level4": 0, "level5": 0,
                    "level6": 0, "level7": 0, "level8": 0, "level9": 0, "characterId": 42
                })
            );
            assert_eq!(list[3].path, "/spell/pact-magic");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&list[3].body).unwrap(),
                serde_json::json!({
                    "level1": 0, "level2": 1, "level3": 0, "level4": 0, "level5": 0, "characterId": 42
                })
            );
            assert_eq!(list[4].path, "/action/limited-use");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&list[4].body).unwrap(),
                serde_json::json!({ "id": 501, "entityTypeId": 222, "uses": 2, "characterId": 42 })
            );
            assert_eq!(list[5].path, "/inventory/currency");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&list[5].body).unwrap(),
                serde_json::json!({ "cp": 1, "sp": 2, "ep": 3, "gp": 4, "pp": 5, "characterId": 42 })
            );
        }

        #[tokio::test]
        async fn fetch_user_characters_parses_paginates_retries_401_and_handles_empty() {
            let tok1 = make_jwt("old-list");
            let tok2 = make_jwt("new-list");
            let (auth_base, _) = spawn_seq_server(vec![
                ("200 OK", "", serde_json::json!({ "token": tok1, "ttl": 300 }).to_string()),
                ("200 OK", "", serde_json::json!({ "token": tok2, "ttl": 300 }).to_string()),
            ]);
            let page1 = serde_json::json!({
                "success": true,
                "pagination": { "skip": 0, "take": 2, "total": 3 },
                "data": {
                    "characters": [
                        {
                            "id": 1001,
                            "name": "Kestrel",
                            "level": 5,
                            "raceName": "Elf",
                            "classDescription": "Scout 5",
                            "campaignId": 884201,
                            "campaignName": "Northwind Keep",
                            "avatarUrl": "https://www.dndbeyond.com/avatars/kestrel.png",
                            "isReady": true
                        },
                        {
                            "id": 1002,
                            "name": "Rowan",
                            "level": 2,
                            "raceName": "Human",
                            "characterSecondaryInfo": "Warden 2",
                            "campaignId": null,
                            "campaignName": null,
                            "isReady": false
                        }
                    ]
                }
            })
            .to_string();
            let page2 = serde_json::json!({
                "success": true,
                "pagination": { "skip": 2, "take": 2, "total": 3 },
                "data": {
                    "characters": [
                        {
                            "id": 1002,
                            "name": "Rowan",
                            "level": 2,
                            "isReady": false
                        },
                        {
                            "id": 1003,
                            "name": "Bram",
                            "level": 4,
                            "raceName": "Dwarf",
                            "classDescription": "Delver 4",
                            "isReady": true
                        }
                    ]
                }
            })
            .to_string();
            let empty = serde_json::json!({
                "success": true,
                "pagination": { "skip": 0, "take": 20, "total": 0 },
                "data": { "characters": [] }
            })
            .to_string();

            let (api_base, reqs) = spawn_seq_server(vec![
                ("401 Unauthorized", "", "expired".to_string()),
                ("200 OK", "", page1),
                ("200 OK", "", page2),
                ("200 OK", "", empty),
            ]);

            let store = Arc::new(MemoryCredentialStore::default());
            let auth = DdbAuthManager::with_auth_url(store, format!("{auth_base}/v1/cobalt-token"));
            auth.save_session("prof-l", "cookie-l").unwrap();

            let chars = fetch_user_characters_from_url(
                &format!("{api_base}/character/v5/characters/list"),
                &auth,
                "prof-l",
            )
            .await
            .unwrap();
            assert_eq!(chars.len(), 3);
            assert_eq!(chars[0].id, 1001);
            assert_eq!(chars[0].name, "Kestrel");
            assert_eq!(chars[0].level, Some(5));
            assert_eq!(chars[0].race_name.as_deref(), Some("Elf"));
            assert_eq!(chars[0].class_description.as_deref(), Some("Scout 5"));
            assert_eq!(chars[0].campaign_id, Some(884201));
            assert_eq!(chars[0].campaign_name.as_deref(), Some("Northwind Keep"));
            assert!(chars[0].is_ready);
            assert_eq!(chars[1].id, 1002);
            assert_eq!(chars[1].class_description.as_deref(), Some("Warden 2"));
            assert!(!chars[1].is_ready);
            assert_eq!(chars[2].id, 1003);
            assert_eq!(chars[2].name, "Bram");

            let empty_chars = fetch_user_characters_from_url(
                &format!("{api_base}/character/v5/characters/list"),
                &auth,
                "prof-l",
            )
            .await
            .unwrap();
            assert!(empty_chars.is_empty());

            let list = reqs.lock().unwrap();
            assert_eq!(list[0].auth_header.as_deref(), Some(format!("Bearer {tok1}")).as_deref());
            assert_eq!(list[1].auth_header.as_deref(), Some(format!("Bearer {tok2}")).as_deref());
            assert!(list[1].path.contains("userId="));
            assert!(list[2].path.contains("skip=2&take=2"));
        }
    }
}
