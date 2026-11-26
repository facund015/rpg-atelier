use atelier_core::importers::dndbeyond::{
    normalize_dndbeyond_target, parse_dndbeyond_json, DndBeyondImportError, ImportResult,
};
use std::sync::{mpsc as std_mpsc, Arc};
use std::time::Duration;
use thiserror::Error;
use tokio::sync::oneshot;

pub const DNDBEYOND_FETCH_TIMEOUT: Duration = Duration::from_secs(15);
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
    fetch_dndbeyond_from_url(&target.url, DNDBEYOND_FETCH_TIMEOUT).await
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
}
