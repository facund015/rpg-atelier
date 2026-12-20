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
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| DndBeyondFetchError::Network(e.to_string()))?;

    let resp = client.get(url).send().await.map_err(|e| {
        if e.is_timeout() {
            DndBeyondFetchError::Timeout
        } else {
            DndBeyondFetchError::Network(e.to_string())
        }
    })?;

    let status = resp.status();
    let code = status.as_u16();
    if code == 401 || code == 403 || status.is_redirection() {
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
}
