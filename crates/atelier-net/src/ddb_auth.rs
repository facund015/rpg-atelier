use reqwest::header::{CONTENT_LENGTH, COOKIE, ORIGIN, REFERER};
use reqwest::redirect::Policy;
use serde_json::Value;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use tokio::sync::Mutex as AsyncMutex;

pub const DDB_KEYRING_SERVICE: &str = "rpg-atelier-dndbeyond";
pub const AUTH_COBALT_URL: &str = "https://auth-service.dndbeyond.com/v1/cobalt-token";
pub const TOKEN_REFRESH_MARGIN_SECS: u64 = 30;
const AUTH_TIMEOUT: Duration = Duration::from_secs(15);
const USER_AGENT: &str = "RPG-Atelier/0.1 (Local Character Importer)";
const MAX_ERROR_SNIPPET_CHARS: usize = 240;

const CLAIM_NAME_IDENTIFIER: &str =
    "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/nameidentifier";
const CLAIM_NAME: &str = "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/name";
const CLAIM_DISPLAY_NAME: &str = "displayName";

#[derive(Debug, Error)]
pub enum DdbAuthError {
    #[error("invalid profile id for D&D Beyond credential storage")]
    InvalidProfileId,
    #[error("session cookie must not be empty")]
    EmptySessionCookie,
    #[error("not signed in to D&D Beyond for this profile")]
    NotSignedIn,
    #[error("D&D Beyond session expired or rejected (HTTP {0}) — sign in again")]
    SessionRejected(u16),
    #[error("D&D Beyond auth service returned HTTP {status}: {detail}")]
    ExchangeHttp { status: u16, detail: String },
    #[error("D&D Beyond auth network error: {0}")]
    Network(String),
    #[error("invalid D&D Beyond auth response: {0}")]
    InvalidResponse(String),
    #[error("OS keychain error: {0}")]
    Keyring(String),
}

#[derive(Clone, PartialEq, Eq)]
pub struct DdbUserIdentity {
    pub user_id: Option<String>,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub exp: Option<u64>,
    pub nbf: Option<u64>,
    pub iat: Option<u64>,
}

impl fmt::Debug for DdbUserIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DdbUserIdentity")
            .field("user_id", &self.user_id)
            .field("username", &self.username)
            .field("display_name", &self.display_name)
            .field("exp", &self.exp)
            .finish()
    }
}

#[derive(Clone)]
pub struct DdbAuthToken {
    token: String,
    pub expires_at: u64,
    pub identity: DdbUserIdentity,
}

impl DdbAuthToken {
    pub fn as_str(&self) -> &str {
        &self.token
    }
}

impl fmt::Debug for DdbAuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DdbAuthToken")
            .field("token", &"[REDACTED]")
            .field("expires_at", &self.expires_at)
            .field("identity", &self.identity)
            .finish()
    }
}

/// Validates a profile identifier used as an OS keychain account key or CLI argument.
pub fn is_valid_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Replaces any occurrence of sensitive credential values with `[REDACTED]` and truncates length.
pub fn redact_secrets(text: &str, secrets: &[&str]) -> String {
    let mut sanitized = text.to_string();
    for &secret in secrets {
        let trimmed = secret.trim();
        if !trimmed.is_empty() {
            sanitized = sanitized.replace(trimmed, "[REDACTED]");
        }
    }
    sanitized = sanitized.replace(['\r', '\n'], " ");
    let mut chars = sanitized.chars();
    let head: String = chars.by_ref().take(MAX_ERROR_SNIPPET_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

/// Abstract credential store keeping long-lived `CobaltSession` cookies outside JSON/SQLite files.
pub trait CredentialStore: Send + Sync {
    fn get_cobalt_session(&self, profile_id: &str) -> Result<Option<String>, DdbAuthError>;
    fn set_cobalt_session(&self, profile_id: &str, cobalt: &str) -> Result<(), DdbAuthError>;
    fn delete_cobalt_session(&self, profile_id: &str) -> Result<(), DdbAuthError>;
}

/// OS keychain-backed credential store scoped by local profile ID.
#[derive(Default)]
pub struct KeyringCredentialStore;

impl KeyringCredentialStore {
    pub fn new() -> Self {
        Self
    }
}

impl CredentialStore for KeyringCredentialStore {
    fn get_cobalt_session(&self, profile_id: &str) -> Result<Option<String>, DdbAuthError> {
        if !is_valid_profile_id(profile_id) {
            return Err(DdbAuthError::InvalidProfileId);
        }
        let entry = keyring::Entry::new(DDB_KEYRING_SERVICE, profile_id)
            .map_err(|e| DdbAuthError::Keyring(e.to_string()))?;
        match entry.get_password() {
            Ok(val) if val.trim().is_empty() => Ok(None),
            Ok(val) => Ok(Some(val)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(DdbAuthError::Keyring(err.to_string())),
        }
    }

    fn set_cobalt_session(&self, profile_id: &str, cobalt: &str) -> Result<(), DdbAuthError> {
        if !is_valid_profile_id(profile_id) {
            return Err(DdbAuthError::InvalidProfileId);
        }
        let trimmed = cobalt.trim();
        if trimmed.is_empty() {
            return Err(DdbAuthError::EmptySessionCookie);
        }
        let entry = keyring::Entry::new(DDB_KEYRING_SERVICE, profile_id)
            .map_err(|e| DdbAuthError::Keyring(e.to_string()))?;
        entry
            .set_password(trimmed)
            .map_err(|e| DdbAuthError::Keyring(redact_secrets(&e.to_string(), &[trimmed])))
    }

    fn delete_cobalt_session(&self, profile_id: &str) -> Result<(), DdbAuthError> {
        if !is_valid_profile_id(profile_id) {
            return Err(DdbAuthError::InvalidProfileId);
        }
        let entry = keyring::Entry::new(DDB_KEYRING_SERVICE, profile_id)
            .map_err(|e| DdbAuthError::Keyring(e.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(DdbAuthError::Keyring(err.to_string())),
        }
    }
}

/// In-memory credential store used in tests and `AtelierApp::default()` so tests never touch the OS keychain.
#[derive(Default)]
pub struct MemoryCredentialStore {
    entries: StdMutex<HashMap<String, String>>,
}

impl CredentialStore for MemoryCredentialStore {
    fn get_cobalt_session(&self, profile_id: &str) -> Result<Option<String>, DdbAuthError> {
        if !is_valid_profile_id(profile_id) {
            return Err(DdbAuthError::InvalidProfileId);
        }
        Ok(self
            .entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(profile_id)
            .cloned())
    }

    fn set_cobalt_session(&self, profile_id: &str, cobalt: &str) -> Result<(), DdbAuthError> {
        if !is_valid_profile_id(profile_id) {
            return Err(DdbAuthError::InvalidProfileId);
        }
        let trimmed = cobalt.trim();
        if trimmed.is_empty() {
            return Err(DdbAuthError::EmptySessionCookie);
        }
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(profile_id.to_string(), trimmed.to_string());
        Ok(())
    }

    fn delete_cobalt_session(&self, profile_id: &str) -> Result<(), DdbAuthError> {
        if !is_valid_profile_id(profile_id) {
            return Err(DdbAuthError::InvalidProfileId);
        }
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(profile_id);
        Ok(())
    }
}

/// Decodes unpadded or padded RFC 4648 base64url bytes using only the standard library.
pub fn decode_base64url(input: &str) -> Result<Vec<u8>, DdbAuthError> {
    let trimmed = input.trim().trim_end_matches('=');
    let mut out = Vec::with_capacity((trimmed.len() * 3) / 4);
    let mut acc: u32 = 0;
    let mut bits: u8 = 0;

    for b in trimmed.bytes() {
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => {
                return Err(DdbAuthError::InvalidResponse(String::from(
                    "JWT payload contains invalid base64url character",
                )));
            }
        };
        acc = (acc << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// Extracts identity and expiry claims from a JWT payload without verifying the third-party signature.
pub fn decode_jwt_identity(token: &str) -> Result<DdbUserIdentity, DdbAuthError> {
    let mut parts = token.split('.');
    let _header = parts
        .next()
        .ok_or_else(|| DdbAuthError::InvalidResponse(String::from("missing JWT header")))?;
    let payload_b64 = parts
        .next()
        .ok_or_else(|| DdbAuthError::InvalidResponse(String::from("missing JWT payload")))?;
    let payload_bytes = decode_base64url(payload_b64)?;
    let payload: Value = serde_json::from_slice(&payload_bytes)
        .map_err(|e| DdbAuthError::InvalidResponse(format!("invalid JWT payload JSON: {e}")))?;
    let map = payload
        .as_object()
        .ok_or_else(|| DdbAuthError::InvalidResponse(String::from("JWT payload is not an object")))?;

    let str_or_num = |key: &str| {
        map.get(key).and_then(|v| match v {
            Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
    };
    let u64_claim = |key: &str| map.get(key).and_then(Value::as_u64);

    Ok(DdbUserIdentity {
        user_id: str_or_num(CLAIM_NAME_IDENTIFIER),
        username: str_or_num(CLAIM_NAME),
        display_name: str_or_num(CLAIM_DISPLAY_NAME),
        exp: u64_claim("exp"),
        nbf: u64_claim("nbf"),
        iat: u64_claim("iat"),
    })
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Manages per-profile `CobaltSession` credentials and in-memory short-term bearer JWT caching.
pub struct DdbAuthManager {
    store: Arc<dyn CredentialStore>,
    auth_url: String,
    client: reqwest::Client,
    cache: AsyncMutex<HashMap<String, DdbAuthToken>>,
    refresh_margin_secs: u64,
}

impl fmt::Debug for DdbAuthManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DdbAuthManager")
            .field("auth_url", &self.auth_url)
            .field("refresh_margin_secs", &self.refresh_margin_secs)
            .finish()
    }
}

impl DdbAuthManager {
    pub fn new(store: Arc<dyn CredentialStore>) -> Self {
        Self::with_auth_url(store, String::from(AUTH_COBALT_URL))
    }

    pub fn with_auth_url(store: Arc<dyn CredentialStore>, auth_url: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(AUTH_TIMEOUT)
            .user_agent(USER_AGENT)
            .redirect(Policy::none())
            .build()
            .expect("build reqwest client for DDB auth");
        Self {
            store,
            auth_url,
            client,
            cache: AsyncMutex::new(HashMap::new()),
            refresh_margin_secs: TOKEN_REFRESH_MARGIN_SECS,
        }
    }

    pub fn has_saved_session(&self, profile_id: &str) -> bool {
        self.store
            .get_cobalt_session(profile_id)
            .ok()
            .flatten()
            .is_some()
    }

    pub fn save_session(&self, profile_id: &str, cobalt: &str) -> Result<(), DdbAuthError> {
        self.store.set_cobalt_session(profile_id, cobalt)?;
        if let Ok(mut guard) = self.cache.try_lock() {
            guard.remove(profile_id);
        }
        Ok(())
    }

    pub fn sign_out(&self, profile_id: &str) -> Result<(), DdbAuthError> {
        let res = self.store.delete_cobalt_session(profile_id);
        if let Ok(mut guard) = self.cache.try_lock() {
            guard.remove(profile_id);
        }
        res
    }

    pub async fn clear_cached_token(&self, profile_id: &str) {
        let mut guard = self.cache.lock().await;
        guard.remove(profile_id);
    }

    /// Returns a valid in-memory bearer token, refreshing when within `TOKEN_REFRESH_MARGIN_SECS` of expiry.
    pub async fn bearer_token(&self, profile_id: &str) -> Result<DdbAuthToken, DdbAuthError> {
        if !is_valid_profile_id(profile_id) {
            return Err(DdbAuthError::InvalidProfileId);
        }
        let now = unix_now_secs();
        {
            let guard = self.cache.lock().await;
            if let Some(cached) = guard.get(profile_id) {
                if cached.expires_at > now.saturating_add(self.refresh_margin_secs) {
                    return Ok(cached.clone());
                }
            }
        }
        self.exchange_and_cache(profile_id, now).await
    }

    /// Evicts any cached JWT for `profile_id` and exchanges `CobaltSession` for a fresh token.
    pub async fn force_refresh(&self, profile_id: &str) -> Result<DdbAuthToken, DdbAuthError> {
        if !is_valid_profile_id(profile_id) {
            return Err(DdbAuthError::InvalidProfileId);
        }
        {
            let mut guard = self.cache.lock().await;
            guard.remove(profile_id);
        }
        self.exchange_and_cache(profile_id, unix_now_secs()).await
    }

    pub async fn verify_and_identity(
        &self,
        profile_id: &str,
    ) -> Result<DdbUserIdentity, DdbAuthError> {
        Ok(self.force_refresh(profile_id).await?.identity)
    }

    pub fn verify_and_identity_blocking(
        &self,
        profile_id: &str,
    ) -> Result<DdbUserIdentity, DdbAuthError> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| DdbAuthError::Network(e.to_string()))?;
        rt.block_on(self.verify_and_identity(profile_id))
    }

    async fn exchange_and_cache(
        &self,
        profile_id: &str,
        now: u64,
    ) -> Result<DdbAuthToken, DdbAuthError> {
        let cobalt = self
            .store
            .get_cobalt_session(profile_id)?
            .ok_or(DdbAuthError::NotSignedIn)?;
        let token = self.exchange_cobalt_token(&cobalt, now).await?;
        let mut guard = self.cache.lock().await;
        guard.insert(profile_id.to_string(), token.clone());
        Ok(token)
    }

    async fn exchange_cobalt_token(
        &self,
        cobalt: &str,
        now: u64,
    ) -> Result<DdbAuthToken, DdbAuthError> {
        for &with_origin in &[false, true] {
            let mut req = self
                .client
                .post(&self.auth_url)
                .header(COOKIE, format!("CobaltSession={cobalt}"))
                .header(CONTENT_LENGTH, "0");
            if with_origin {
                req = req
                    .header(ORIGIN, "https://www.dndbeyond.com")
                    .header(REFERER, "https://www.dndbeyond.com/");
            }

            let resp = req
                .send()
                .await
                .map_err(|e| DdbAuthError::Network(redact_secrets(&e.to_string(), &[cobalt])))?;
            let status = resp.status().as_u16();
            let body = resp
                .text()
                .await
                .map_err(|e| DdbAuthError::Network(redact_secrets(&e.to_string(), &[cobalt])))?;

            if (status == 400 || status == 403) && !with_origin {
                continue;
            }
            if status == 401 || status == 403 {
                return Err(DdbAuthError::SessionRejected(status));
            }
            if !(200..300).contains(&status) {
                return Err(DdbAuthError::ExchangeHttp {
                    status,
                    detail: redact_secrets(&body, &[cobalt]),
                });
            }

            let parsed: Value = serde_json::from_str(&body).map_err(|e| {
                DdbAuthError::InvalidResponse(redact_secrets(&e.to_string(), &[cobalt]))
            })?;
            let jwt = parsed
                .get("token")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    DdbAuthError::InvalidResponse(String::from("missing non-empty token field"))
                })?
                .to_string();
            let ttl_secs = parsed.get("ttl").and_then(Value::as_u64).unwrap_or(240);
            let identity = decode_jwt_identity(&jwt)
                .map_err(|e| DdbAuthError::InvalidResponse(redact_secrets(&e.to_string(), &[cobalt, &jwt])))?;
            let expires_at = identity
                .exp
                .unwrap_or_else(|| now.saturating_add(ttl_secs));

            return Ok(DdbAuthToken {
                token: jwt,
                expires_at,
                identity,
            });
        }

        Err(DdbAuthError::SessionRejected(403))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn b64url_encode(input: &[u8]) -> String {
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

    fn make_jwt(payload: Value) -> String {
        let header = b64url_encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let body = b64url_encode(payload.to_string().as_bytes());
        format!("{header}.{body}.sig")
    }

    fn spawn_auth_server(
        responses: Vec<(&'static str, String)>,
    ) -> (String, Arc<AtomicUsize>, Arc<StdMutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock auth server");
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let reqs = Arc::new(StdMutex::new(Vec::new()));
        let hits_bg = Arc::clone(&hits);
        let reqs_bg = Arc::clone(&reqs);

        std::thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                reqs_bg
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf[..n]).to_string());
                hits_bg.fetch_add(1, Ordering::SeqCst);
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });

        (format!("http://127.0.0.1:{port}/v1/cobalt-token"), hits, reqs)
    }

    #[test]
    fn profile_id_validation_and_secret_redaction_work() {
        assert!(is_valid_profile_id("__gm__"));
        assert!(is_valid_profile_id("0123456789abcdef-test"));
        assert!(!is_valid_profile_id(""));
        assert!(!is_valid_profile_id("bad id"));
        assert!(!is_valid_profile_id("bad/id"));
        assert!(!is_valid_profile_id(&"a".repeat(129)));

        let raw = "failed with cookie=secret-cobalt-123 and jwt=eyJ.abc.def\nnext";
        let clean = redact_secrets(raw, &["secret-cobalt-123", "eyJ.abc.def"]);
        assert!(!clean.contains("secret-cobalt-123"));
        assert!(!clean.contains("eyJ.abc.def"));
        assert!(clean.contains("[REDACTED]"));
    }

    #[tokio::test]
    async fn exchanges_caches_refreshes_and_signs_out_without_leaking_secrets() {
        let now = unix_now_secs();
        let jwt_expiring = make_jwt(serde_json::json!({
            CLAIM_NAME_IDENTIFIER: "420001",
            CLAIM_NAME: "kestrel_user",
            CLAIM_DISPLAY_NAME: "Kestrel",
            "nbf": now.saturating_sub(10),
            "exp": now + 10
        }));
        let jwt_fresh = make_jwt(serde_json::json!({
            CLAIM_NAME_IDENTIFIER: "420001",
            CLAIM_NAME: "kestrel_user",
            CLAIM_DISPLAY_NAME: "Kestrel",
            "nbf": now.saturating_sub(5),
            "exp": now + 300
        }));

        let (url, hits, reqs) = spawn_auth_server(vec![
            ("403 Forbidden", String::from("need origin")),
            (
                "200 OK",
                serde_json::json!({ "token": jwt_expiring, "ttl": 10 }).to_string(),
            ),
            (
                "200 OK",
                serde_json::json!({ "token": jwt_fresh, "ttl": 300 }).to_string(),
            ),
            (
                "200 OK",
                serde_json::json!({ "token": jwt_fresh, "ttl": 300 }).to_string(),
            ),
        ]);

        let store = Arc::new(MemoryCredentialStore::default());
        let auth = DdbAuthManager::with_auth_url(store.clone(), url);
        let secret_cookie = "super-secret-cobalt-value";
        auth.save_session("profile-1", secret_cookie).unwrap();
        assert!(auth.has_saved_session("profile-1"));
        assert!(!auth.has_saved_session("profile-2"));

        // First call retries with Origin/Referer on 403 and parses claims.
        let tok1 = auth.bearer_token("profile-1").await.unwrap();
        assert_eq!(tok1.identity.user_id.as_deref(), Some("420001"));
        assert_eq!(tok1.identity.display_name.as_deref(), Some("Kestrel"));
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        {
            let recorded = reqs.lock().unwrap();
            assert!(!recorded[0].to_ascii_lowercase().contains("origin:"));
            assert!(recorded[1].to_ascii_lowercase().contains("origin: https://www.dndbeyond.com"));
        }

        // Token expiring within 30s triggers proactive refresh.
        let tok2 = auth.bearer_token("profile-1").await.unwrap();
        assert_eq!(tok2.as_str(), jwt_fresh);
        assert_eq!(hits.load(Ordering::SeqCst), 3);

        // Fresh token is served from in-memory cache without HTTP hit.
        let tok3 = auth.bearer_token("profile-1").await.unwrap();
        assert_eq!(tok3.as_str(), jwt_fresh);
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        assert!(!format!("{tok3:?}").contains(&jwt_fresh));
        assert!(!format!("{auth:?}").contains(secret_cookie));

        // Explicit force refresh bypasses cache.
        let _ = auth.force_refresh("profile-1").await.unwrap();
        assert_eq!(hits.load(Ordering::SeqCst), 4);

        // Sign out clears both keychain entry and in-memory cache.
        auth.sign_out("profile-1").unwrap();
        assert!(!auth.has_saved_session("profile-1"));
        assert!(matches!(
            auth.bearer_token("profile-1").await,
            Err(DdbAuthError::NotSignedIn)
        ));
    }

    #[tokio::test]
    async fn error_messages_redact_cobalt_cookie() {
        let secret = "opaque-cobalt-99999";
        let (url, _, _) = spawn_auth_server(vec![
            ("500 Internal Server Error", format!("echo {secret}")),
            ("500 Internal Server Error", format!("echo {secret}")),
        ]);
        let store = Arc::new(MemoryCredentialStore::default());
        let auth = DdbAuthManager::with_auth_url(store, url);
        auth.save_session("p1", secret).unwrap();
        let err = auth.bearer_token("p1").await.unwrap_err().to_string();
        assert!(!err.contains(secret), "secret leaked in error: {err}");
        assert!(err.contains("[REDACTED]"));
    }
}
