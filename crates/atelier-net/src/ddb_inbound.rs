use crate::ddb_auth::{redact_secrets, DdbAuthError, DdbAuthManager};
use crate::dndbeyond::{fetch_dndbeyond_bytes_from_url_with_auth, DDB_CHAR_SERVICE_BASE};
use atelier_core::importers::ddb_gamelog::{
    parse_inbound_gamelog_frame, DdbRollRequest, InboundGameLogEvent,
};
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::sync::{mpsc as std_mpsc, Arc, Once};
use std::time::Duration;
use tokio::sync::mpsc as tokio_mpsc;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

pub const DDB_GAMELOG_WS_URL: &str = "wss://game-log-api-live.dndbeyond.com/v1";
pub const DEFAULT_INBOUND_POLL_INTERVAL: Duration = Duration::from_secs(20);
const WS_INITIAL_BACKOFF: Duration = Duration::from_secs(1);
const WS_MAX_BACKOFF: Duration = Duration::from_secs(15);
const WS_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
const WS_FAILURES_BEFORE_POLLING: u32 = 2;

static RUSTLS_PROVIDER_INIT: Once = Once::new();

/// Installs the `ring` crypto provider once so `rustls` never panics when multiple providers
/// appear in the workspace dependency graph.
fn ensure_rustls_provider() {
    RUSTLS_PROVIDER_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdbInboundConfig {
    pub profile_id: String,
    pub game_id: Option<u64>,
    pub tracked_characters: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdbInboundStatus {
    Offline,
    Connecting,
    WsLive,
    Polling { reason: String },
    AuthRequired { detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundExternalRoll {
    pub event_id: String,
    pub source: String,
    pub entity_id: Option<u64>,
    pub is_own_ddb_user: bool,
    pub request: DdbRollRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdbInboundEvent {
    StatusChanged(DdbInboundStatus),
    ExternalRollReceived(InboundExternalRoll),
    CharacterUpdated {
        character_id: u64,
        raw_bytes: Vec<u8>,
    },
    SyncError {
        character_id: Option<u64>,
        detail: String,
    },
}

enum WorkerCommand {
    Configure(Option<DdbInboundConfig>),
    PullNow { character_id: u64 },
    Shutdown,
}

/// Background worker managing the D&D Beyond Game Log WebSocket and adaptive v5 polling fallback.
pub struct DdbInboundWorker {
    cmd_tx: tokio_mpsc::UnboundedSender<WorkerCommand>,
    event_rx: std_mpsc::Receiver<DdbInboundEvent>,
}

impl DdbInboundWorker {
    pub fn spawn(auth: Arc<DdbAuthManager>, on_event: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self::spawn_with_endpoints(
            auth,
            String::from(DDB_GAMELOG_WS_URL),
            String::from(DDB_CHAR_SERVICE_BASE),
            DEFAULT_INBOUND_POLL_INTERVAL,
            WS_INITIAL_BACKOFF,
            on_event,
        )
    }

    pub fn spawn_with_endpoints(
        auth: Arc<DdbAuthManager>,
        ws_base_url: String,
        v5_base_url: String,
        poll_interval: Duration,
        ws_initial_backoff: Duration,
        on_event: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let (cmd_tx, cmd_rx) = tokio_mpsc::unbounded_channel();
        let (event_tx, event_rx) = std_mpsc::channel();

        std::thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(run_inbound_loop(
                auth,
                ws_base_url,
                v5_base_url,
                poll_interval,
                ws_initial_backoff,
                cmd_rx,
                event_tx,
                on_event,
            ));
        });

        Self { cmd_tx, event_rx }
    }

    pub fn configure(&self, config: Option<DdbInboundConfig>) {
        let _ = self.cmd_tx.send(WorkerCommand::Configure(config));
    }

    pub fn pull_now(&self, character_id: u64) {
        let _ = self.cmd_tx.send(WorkerCommand::PullNow { character_id });
    }

    pub fn try_recv_event(&self) -> Option<DdbInboundEvent> {
        self.event_rx.try_recv().ok()
    }
}

impl Drop for DdbInboundWorker {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(WorkerCommand::Shutdown);
    }
}

fn emit_event(
    event_tx: &std_mpsc::Sender<DdbInboundEvent>,
    on_event: &Arc<dyn Fn() + Send + Sync>,
    ev: DdbInboundEvent,
) {
    let _ = event_tx.send(ev);
    (on_event)();
}

fn emit_status_if_changed(
    last_status: &mut Option<DdbInboundStatus>,
    event_tx: &std_mpsc::Sender<DdbInboundEvent>,
    on_event: &Arc<dyn Fn() + Send + Sync>,
    status: DdbInboundStatus,
) {
    if last_status.as_ref() != Some(&status) {
        *last_status = Some(status.clone());
        emit_event(event_tx, on_event, DdbInboundEvent::StatusChanged(status));
    }
}

fn build_v5_character_url(v5_base_url: &str, character_id: u64) -> String {
    let trimmed = v5_base_url.trim_end_matches('/');
    format!("{trimmed}/character/{character_id}?includeCustomItems=true")
}

fn redact_ws_error(err: &WsError, secrets: &[&str]) -> String {
    match err {
        WsError::Http(resp) => {
            let status = resp.status();
            let body = resp
                .body()
                .as_deref()
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .unwrap_or_default();
            let snippet = if body.trim().is_empty() {
                format!("HTTP {status}")
            } else {
                format!("HTTP {status}: {}", body.trim())
            };
            redact_secrets(&snippet, secrets)
        }
        other => redact_secrets(&other.to_string(), secrets),
    }
}

fn is_ws_unauthorized(err: &WsError) -> bool {
    matches!(err, WsError::Http(resp) if resp.status().as_u16() == 401)
}

fn compute_backoff(base: Duration, attempts: u32) -> Duration {
    let shift = attempts.saturating_sub(1).min(8);
    let factor = 1u32 << shift;
    base.saturating_mul(factor).min(WS_MAX_BACKOFF)
}

async fn fetch_character_and_emit(
    auth: &DdbAuthManager,
    v5_base_url: &str,
    profile_id: &str,
    character_id: u64,
    force_emit: bool,
    last_hashes: &mut HashMap<u64, blake3::Hash>,
    event_tx: &std_mpsc::Sender<DdbInboundEvent>,
    on_event: &Arc<dyn Fn() + Send + Sync>,
) {
    let url = build_v5_character_url(v5_base_url, character_id);
    match fetch_dndbeyond_bytes_from_url_with_auth(&url, auth, profile_id).await {
        Ok(raw_bytes) => {
            let hash = blake3::hash(&raw_bytes);
            let changed = last_hashes.get(&character_id) != Some(&hash);
            if force_emit || changed {
                last_hashes.insert(character_id, hash);
                emit_event(
                    event_tx,
                    on_event,
                    DdbInboundEvent::CharacterUpdated {
                        character_id,
                        raw_bytes,
                    },
                );
            }
        }
        Err(crate::dndbeyond::DndBeyondFetchError::AuthRequired(detail)) => {
            emit_event(
                event_tx,
                on_event,
                DdbInboundEvent::StatusChanged(DdbInboundStatus::AuthRequired { detail }),
            );
        }
        Err(err) => {
            emit_event(
                event_tx,
                on_event,
                DdbInboundEvent::SyncError {
                    character_id: Some(character_id),
                    detail: err.to_string(),
                },
            );
        }
    }
}

async fn poll_all_tracked(
    auth: &DdbAuthManager,
    v5_base_url: &str,
    cfg: &DdbInboundConfig,
    last_hashes: &mut HashMap<u64, blake3::Hash>,
    event_tx: &std_mpsc::Sender<DdbInboundEvent>,
    on_event: &Arc<dyn Fn() + Send + Sync>,
) {
    for &character_id in &cfg.tracked_characters {
        fetch_character_and_emit(
            auth,
            v5_base_url,
            &cfg.profile_id,
            character_id,
            false,
            last_hashes,
            event_tx,
            on_event,
        )
        .await;
    }
}

async fn run_inbound_loop(
    auth: Arc<DdbAuthManager>,
    ws_base_url: String,
    v5_base_url: String,
    poll_interval: Duration,
    ws_initial_backoff: Duration,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<WorkerCommand>,
    event_tx: std_mpsc::Sender<DdbInboundEvent>,
    on_event: Arc<dyn Fn() + Send + Sync>,
) {
    let mut active_config: Option<DdbInboundConfig> = None;
    let mut last_status: Option<DdbInboundStatus> = None;
    let mut last_hashes: HashMap<u64, blake3::Hash> = HashMap::new();
    let mut consecutive_ws_failures: u32 = 0;
    let mut paused_for_auth = false;
    let mut last_poll_at: Option<tokio::time::Instant> = None;

    loop {
        let Some(cfg) = active_config.clone() else {
            emit_status_if_changed(
                &mut last_status,
                &event_tx,
                &on_event,
                DdbInboundStatus::Offline,
            );
            match cmd_rx.recv().await {
                Some(WorkerCommand::Configure(next)) => {
                    active_config = next;
                    consecutive_ws_failures = 0;
                    paused_for_auth = false;
                    last_poll_at = None;
                }
                Some(WorkerCommand::PullNow { .. }) => {}
                Some(WorkerCommand::Shutdown) | None => return,
            }
            continue;
        };

        if cfg.game_id.is_none() && cfg.tracked_characters.is_empty() {
            active_config = None;
            continue;
        }

        if paused_for_auth {
            match cmd_rx.recv().await {
                Some(WorkerCommand::Configure(next)) => {
                    active_config = next;
                    consecutive_ws_failures = 0;
                    paused_for_auth = false;
                    last_poll_at = None;
                }
                Some(WorkerCommand::PullNow { character_id }) => {
                    fetch_character_and_emit(
                        &auth,
                        &v5_base_url,
                        &cfg.profile_id,
                        character_id,
                        true,
                        &mut last_hashes,
                        &event_tx,
                        &on_event,
                    )
                    .await;
                }
                Some(WorkerCommand::Shutdown) | None => return,
            }
            continue;
        }

        // Unlinked campaign with sync_inbound characters: run direct adaptive polling.
        let Some(game_id) = cfg.game_id else {
            emit_status_if_changed(
                &mut last_status,
                &event_tx,
                &on_event,
                DdbInboundStatus::Polling {
                    reason: String::from("Campaign not linked"),
                },
            );
            poll_all_tracked(
                &auth,
                &v5_base_url,
                &cfg,
                &mut last_hashes,
                &event_tx,
                &on_event,
            )
            .await;

            let sleep = tokio::time::sleep(poll_interval);
            tokio::pin!(sleep);
            loop {
                tokio::select! {
                    _ = &mut sleep => {
                        break;
                    }
                    cmd = cmd_rx.recv() => {
                        match cmd {
                            Some(WorkerCommand::Configure(next)) => {
                                if next != active_config {
                                    active_config = next;
                                    consecutive_ws_failures = 0;
                                    paused_for_auth = false;
                                    last_poll_at = None;
                                }
                                break;
                            }
                            Some(WorkerCommand::PullNow { character_id }) => {
                                fetch_character_and_emit(
                                    &auth,
                                    &v5_base_url,
                                    &cfg.profile_id,
                                    character_id,
                                    true,
                                    &mut last_hashes,
                                    &event_tx,
                                    &on_event,
                                ).await;
                            }
                            Some(WorkerCommand::Shutdown) | None => return,
                        }
                    }
                }
            }
            continue;
        };

        // Linked campaign: attempt Game Log WebSocket connection with single 401 refresh retry.
        ensure_rustls_provider();
        if consecutive_ws_failures == 0 {
            emit_status_if_changed(
                &mut last_status,
                &event_tx,
                &on_event,
                DdbInboundStatus::Connecting,
            );
        }

        let mut connect_result: Option<(
            tokio_tungstenite::WebSocketStream<
                tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
            >,
            String,
        )> = None;
        let mut last_err_redacted: Option<String> = None;
        let mut auth_failed = false;

        for attempt in 0..2 {
            let token_res = if attempt == 0 {
                auth.bearer_token(&cfg.profile_id).await
            } else {
                auth.force_refresh(&cfg.profile_id).await
            };
            let token = match token_res {
                Ok(t) => t,
                Err(DdbAuthError::NotSignedIn) => {
                    emit_status_if_changed(
                        &mut last_status,
                        &event_tx,
                        &on_event,
                        DdbInboundStatus::Offline,
                    );
                    auth_failed = true;
                    break;
                }
                Err(DdbAuthError::SessionRejected(code)) => {
                    emit_status_if_changed(
                        &mut last_status,
                        &event_tx,
                        &on_event,
                        DdbInboundStatus::AuthRequired {
                            detail: format!("session rejected (HTTP {code})"),
                        },
                    );
                    paused_for_auth = true;
                    auth_failed = true;
                    break;
                }
                Err(err) => {
                    last_err_redacted = Some(err.to_string());
                    break;
                }
            };
            let user_id = token.identity.user_id.clone().unwrap_or_default();
            if user_id.trim().is_empty() {
                emit_status_if_changed(
                    &mut last_status,
                    &event_tx,
                    &on_event,
                    DdbInboundStatus::AuthRequired {
                        detail: String::from("D&D Beyond token missing user id"),
                    },
                );
                paused_for_auth = true;
                auth_failed = true;
                break;
            }
            // Never log `ws_url`: it contains the short-term bearer JWT in `stt`.
            let ws_url = format!("{ws_base_url}?gameId={game_id}&userId={user_id}&stt={}", token.as_str());
            match tokio_tungstenite::connect_async(ws_url).await {
                Ok((stream, _resp)) => {
                    connect_result = Some((stream, user_id));
                    break;
                }
                Err(err) => {
                    let redacted = redact_ws_error(&err, &[token.as_str()]);
                    if is_ws_unauthorized(&err) && attempt == 0 {
                        continue;
                    }
                    if is_ws_unauthorized(&err) {
                        emit_status_if_changed(
                            &mut last_status,
                            &event_tx,
                            &on_event,
                            DdbInboundStatus::AuthRequired { detail: redacted },
                        );
                        paused_for_auth = true;
                        auth_failed = true;
                        break;
                    }
                    last_err_redacted = Some(redacted);
                    break;
                }
            }
        }

        if auth_failed {
            continue;
        }

        if let Some((mut ws_stream, user_id)) = connect_result {
            consecutive_ws_failures = 0;
            emit_status_if_changed(
                &mut last_status,
                &event_tx,
                &on_event,
                DdbInboundStatus::WsLive,
            );
            let mut keepalive = tokio::time::interval(WS_KEEPALIVE_INTERVAL);
            keepalive.tick().await;
            let mut current_cfg = cfg.clone();

            loop {
                tokio::select! {
                    _ = keepalive.tick() => {
                        if ws_stream.send(Message::Ping(Vec::new().into())).await.is_err() {
                            break;
                        }
                    }
                    msg = ws_stream.next() => {
                        match msg {
                            Some(Ok(Message::Text(text))) => {
                                match parse_inbound_gamelog_frame(&text) {
                                    Ok(Some(InboundGameLogEvent::DiceRollFulfilled(ev))) => {
                                        let is_own_ddb_user =
                                            !user_id.is_empty() && ev.user_id == user_id;
                                        emit_event(
                                            &event_tx,
                                            &on_event,
                                            DdbInboundEvent::ExternalRollReceived(
                                                InboundExternalRoll {
                                                    event_id: ev.event_id,
                                                    source: ev.source,
                                                    entity_id: ev.entity_id,
                                                    is_own_ddb_user,
                                                    request: ev.request,
                                                },
                                            ),
                                        );
                                    }
                                    Ok(Some(InboundGameLogEvent::CharacterUpdateFulfilled {
                                        character_id,
                                        ..
                                    })) => {
                                        if current_cfg.tracked_characters.contains(&character_id) {
                                            fetch_character_and_emit(
                                                &auth,
                                                &v5_base_url,
                                                &current_cfg.profile_id,
                                                character_id,
                                                false,
                                                &mut last_hashes,
                                                &event_tx,
                                                &on_event,
                                            )
                                            .await;
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(err) => {
                                        emit_event(
                                            &event_tx,
                                            &on_event,
                                            DdbInboundEvent::SyncError {
                                                character_id: None,
                                                detail: err,
                                            },
                                        );
                                    }
                                }
                            }
                            Some(Ok(Message::Ping(payload))) => {
                                if ws_stream.send(Message::Pong(payload)).await.is_err() {
                                    break;
                                }
                            }
                            Some(Ok(Message::Close(_))) | None => {
                                break;
                            }
                            Some(Ok(_)) => {}
                            Some(Err(_)) => {
                                break;
                            }
                        }
                    }
                    cmd = cmd_rx.recv() => {
                        match cmd {
                            Some(WorkerCommand::Configure(next)) => {
                                let reconnect_needed = next.as_ref().map(|c| (c.profile_id.as_str(), c.game_id))
                                    != Some((current_cfg.profile_id.as_str(), current_cfg.game_id));
                                active_config = next.clone();
                                if let Some(c) = next {
                                    current_cfg = c;
                                }
                                if reconnect_needed {
                                    consecutive_ws_failures = 0;
                                    paused_for_auth = false;
                                    let _ = ws_stream.close(None).await;
                                    break;
                                }
                            }
                            Some(WorkerCommand::PullNow { character_id }) => {
                                fetch_character_and_emit(
                                    &auth,
                                    &v5_base_url,
                                    &current_cfg.profile_id,
                                    character_id,
                                    true,
                                    &mut last_hashes,
                                    &event_tx,
                                    &on_event,
                                ).await;
                            }
                            Some(WorkerCommand::Shutdown) | None => {
                                let _ = ws_stream.close(None).await;
                                return;
                            }
                        }
                    }
                }
            }
        }

        // Connection failed or dropped: backoff and fall back to adaptive polling after threshold.
        consecutive_ws_failures = consecutive_ws_failures.saturating_add(1);
        let reason = last_err_redacted.unwrap_or_else(|| String::from("WebSocket disconnected"));
        if consecutive_ws_failures >= WS_FAILURES_BEFORE_POLLING {
            if !cfg.tracked_characters.is_empty() {
                emit_status_if_changed(
                    &mut last_status,
                    &event_tx,
                    &on_event,
                    DdbInboundStatus::Polling {
                        reason: reason.clone(),
                    },
                );
                if last_poll_at.is_none_or(|t| t.elapsed() >= poll_interval) {
                    poll_all_tracked(
                        &auth,
                        &v5_base_url,
                        &cfg,
                        &mut last_hashes,
                        &event_tx,
                        &on_event,
                    )
                    .await;
                    last_poll_at = Some(tokio::time::Instant::now());
                }
            } else {
                emit_status_if_changed(
                    &mut last_status,
                    &event_tx,
                    &on_event,
                    DdbInboundStatus::Offline,
                );
                emit_event(
                    &event_tx,
                    &on_event,
                    DdbInboundEvent::SyncError {
                        character_id: None,
                        detail: reason,
                    },
                );
            }
        } else {
            emit_event(
                &event_tx,
                &on_event,
                DdbInboundEvent::SyncError {
                    character_id: None,
                    detail: reason,
                },
            );
        }

        let backoff = compute_backoff(ws_initial_backoff, consecutive_ws_failures);
        let sleep = tokio::time::sleep(backoff);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => {
                    break;
                }
                cmd = cmd_rx.recv() => {
                    match cmd {
                        Some(WorkerCommand::Configure(next)) => {
                            active_config = next;
                            consecutive_ws_failures = 0;
                            paused_for_auth = false;
                            last_poll_at = None;
                            break;
                        }
                        Some(WorkerCommand::PullNow { character_id }) => {
                            fetch_character_and_emit(
                                &auth,
                                &v5_base_url,
                                &cfg.profile_id,
                                character_id,
                                true,
                                &mut last_hashes,
                                &event_tx,
                                &on_event,
                            ).await;
                        }
                        Some(WorkerCommand::Shutdown) | None => return,
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ddb_auth::MemoryCredentialStore;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex as StdMutex;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tokio::net::TcpListener as TokioTcpListener;

    fn unix_now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn b64url_encode(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        let mut i = 0;
        while i < input.len() {
            let b0 = input[i];
            let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
            let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
            let n = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            if i + 1 < input.len() {
                out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
            }
            if i + 2 < input.len() {
                out.push(TABLE[(n & 0x3f) as usize] as char);
            }
            i += 3;
        }
        out
    }

    fn make_jwt(user_id: &str, marker: &str) -> String {
        let now = unix_now_secs();
        let header = b64url_encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let payload = serde_json::json!({
            "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/nameidentifier": user_id,
            "displayName": "Kestrel",
            "jti": marker,
            "nbf": now.saturating_sub(5),
            "exp": now + 300
        });
        let body = b64url_encode(payload.to_string().as_bytes());
        format!("{header}.{body}.sig")
    }

    fn spawn_http_mock(responses: Vec<(&'static str, String)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind http mock");
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    fn sample_v5_payload(removed_hp: i64) -> String {
        serde_json::json!({
            "success": true,
            "data": {
                "id": 551100,
                "name": "Kestrel",
                "baseHitPoints": 30,
                "removedHitPoints": removed_hp,
                "stats": [
                    { "id": 1, "value": 10 }, { "id": 2, "value": 12 }, { "id": 3, "value": 10 },
                    { "id": 4, "value": 10 }, { "id": 5, "value": 10 }, { "id": 6, "value": 10 }
                ],
                "classes": [{ "level": 3, "definition": { "name": "Scout", "hitDice": 8, "sourceId": 1, "isLegacy": true } }]
            }
        })
        .to_string()
    }

    #[test]
    fn ensure_rustls_provider_is_idempotent() {
        ensure_rustls_provider();
        ensure_rustls_provider();
    }

    #[test]
    fn ws_delivers_live_roll_filters_echo_and_fetches_character_update() {
        let jwt = make_jwt("9901", "live-ws");
        let auth_base = spawn_http_mock(vec![(
            "200 OK",
            serde_json::json!({ "token": jwt, "ttl": 300 }).to_string(),
        )]);
        let v5_base = spawn_http_mock(vec![("200 OK", sample_v5_payload(7))]);

        let ws_listener = TcpListener::bind("127.0.0.1:0").expect("bind ws mock");
        let ws_port = ws_listener.local_addr().unwrap().port();
        ws_listener.set_nonblocking(true).unwrap();

        let ws_thread = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let listener = TokioTcpListener::from_std(ws_listener).unwrap();
                let (tcp, _) = listener.accept().await.unwrap();
                let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
                // 1. Self-echo must be ignored.
                let echo = serde_json::json!({
                    "id": "evt-self",
                    "gameId": "884201",
                    "userId": "9901",
                    "source": "rpg-atelier",
                    "eventType": "dice/roll/fulfilled",
                    "data": { "action": "Echo", "rolls": [{ "diceNotation": { "set": [], "constant": 5 }, "rollType": "roll", "rollKind": "", "result": { "values": [], "total": 5, "constant": 5 } }] }
                });
                ws.send(Message::Text(echo.to_string().into())).await.unwrap();
                // 2. External roll from own DDB user.
                let roll = serde_json::json!({
                    "id": "evt-ext-1",
                    "gameId": "884201",
                    "userId": "9901",
                    "source": "web",
                    "eventType": "dice/roll/fulfilled",
                    "entityId": "551100",
                    "data": {
                        "action": "Perception",
                        "context": { "name": "Kestrel" },
                        "rolls": [{ "diceNotation": { "set": [{ "count": 1, "dieType": "d20", "operation": 0, "operand": null, "dice": [{ "dieType": "d20", "dieValue": 15 }] }], "constant": 3 }, "rollType": "check", "rollKind": "", "result": { "values": [15], "total": 18, "constant": 3 } }]
                    }
                });
                ws.send(Message::Text(roll.to_string().into())).await.unwrap();
                // 3. Character update notification.
                let upd = serde_json::json!({
                    "id": "evt-upd-1",
                    "gameId": "884201",
                    "userId": "9901",
                    "source": "scds",
                    "eventType": "character-sheet/character-update/fulfilled",
                    "data": { "characterId": 551100 }
                });
                ws.send(Message::Text(upd.to_string().into())).await.unwrap();
                tokio::time::sleep(Duration::from_millis(400)).await;
            });
        });

        let store = Arc::new(MemoryCredentialStore::default());
        let auth = Arc::new(DdbAuthManager::with_auth_url(
            store,
            format!("{auth_base}/v1/cobalt-token"),
        ));
        auth.save_session("p1", "cobalt-secret").unwrap();

        let worker = DdbInboundWorker::spawn_with_endpoints(
            auth,
            format!("ws://127.0.0.1:{ws_port}/v1"),
            v5_base,
            Duration::from_secs(20),
            Duration::from_millis(50),
            Arc::new(|| {}),
        );
        worker.configure(Some(DdbInboundConfig {
            profile_id: String::from("p1"),
            game_id: Some(884201),
            tracked_characters: vec![551100],
        }));

        let mut saw_live = false;
        let mut saw_roll = false;
        let mut saw_char = false;
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        while std::time::Instant::now() < deadline && !(saw_live && saw_roll && saw_char) {
            while let Some(ev) = worker.try_recv_event() {
                match ev {
                    DdbInboundEvent::StatusChanged(DdbInboundStatus::WsLive) => saw_live = true,
                    DdbInboundEvent::ExternalRollReceived(r) => {
                        assert_ne!(r.event_id, "evt-self");
                        assert_eq!(r.event_id, "evt-ext-1");
                        assert!(r.is_own_ddb_user);
                        assert_eq!(r.entity_id, Some(551100));
                        saw_roll = true;
                    }
                    DdbInboundEvent::CharacterUpdated {
                        character_id,
                        raw_bytes,
                    } => {
                        assert_eq!(character_id, 551100);
                        let s = String::from_utf8_lossy(&raw_bytes);
                        assert!(s.contains("\"removedHitPoints\":7"));
                        saw_char = true;
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        drop(worker);
        let _ = ws_thread.join();
        assert!(saw_live, "expected WsLive status");
        assert!(saw_roll, "expected ExternalRollReceived");
        assert!(saw_char, "expected CharacterUpdated");
    }

    #[test]
    fn ws_retries_once_on_401_and_redacts_stt_token_on_errors() {
        let jwt1 = make_jwt("9901", "first-secret");
        let jwt2 = make_jwt("9901", "second-secret");
        let auth_base = spawn_http_mock(vec![
            (
                "200 OK",
                serde_json::json!({ "token": jwt1, "ttl": 300 }).to_string(),
            ),
            (
                "200 OK",
                serde_json::json!({ "token": jwt2, "ttl": 300 }).to_string(),
            ),
        ]);

        let ws_listener = TcpListener::bind("127.0.0.1:0").expect("bind 401 ws mock");
        let ws_port = ws_listener.local_addr().unwrap().port();
        let seen_queries = Arc::new(StdMutex::new(Vec::<String>::new()));
        let seen_bg = Arc::clone(&seen_queries);

        let ws_thread = std::thread::spawn(move || {
            // Attempt 1: return HTTP 401 echoing jwt1 to verify redaction path as well.
            if let Ok((mut stream, _)) = ws_listener.accept() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = head.lines().next().unwrap_or("").to_string();
                seen_bg.lock().unwrap().push(first_line);
                let body = format!("expired {jwt1}");
                let resp = format!(
                    "HTTP/1.1 401 Unauthorized\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
            // Attempt 2: accept WebSocket upgrade with jwt2.
            ws_listener.set_nonblocking(true).unwrap();
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            rt.block_on(async move {
                let listener = TokioTcpListener::from_std(ws_listener).unwrap();
                let (tcp, _) = listener.accept().await.unwrap();
                let mut query_line = String::new();
                let _ws = tokio_tungstenite::accept_hdr_async(
                    tcp,
                    |req: &tokio_tungstenite::tungstenite::handshake::server::Request, resp| {
                        query_line = req.uri().to_string();
                        Ok(resp)
                    },
                )
                .await
                .unwrap();
                seen_bg.lock().unwrap().push(query_line);
                tokio::time::sleep(Duration::from_millis(250)).await;
            });
        });

        let store = Arc::new(MemoryCredentialStore::default());
        let auth = Arc::new(DdbAuthManager::with_auth_url(
            store,
            format!("{auth_base}/v1/cobalt-token"),
        ));
        auth.save_session("p1", "cobalt-secret").unwrap();

        let worker = DdbInboundWorker::spawn_with_endpoints(
            auth,
            format!("ws://127.0.0.1:{ws_port}/v1"),
            String::from("http://127.0.0.1:9"),
            Duration::from_secs(20),
            Duration::from_millis(50),
            Arc::new(|| {}),
        );
        worker.configure(Some(DdbInboundConfig {
            profile_id: String::from("p1"),
            game_id: Some(884201),
            tracked_characters: vec![],
        }));

        let mut saw_live = false;
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        while std::time::Instant::now() < deadline && !saw_live {
            while let Some(ev) = worker.try_recv_event() {
                if let DdbInboundEvent::StatusChanged(DdbInboundStatus::WsLive) = ev {
                    saw_live = true;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        drop(worker);
        let _ = ws_thread.join();
        assert!(saw_live);
        let queries = seen_queries.lock().unwrap();
        assert_eq!(queries.len(), 2);
        assert!(queries[1].contains(&jwt2));

        // Direct unit check on error redaction helper.
        let secret = "eyJhbGciOi.secret-jwt.sig";
        let resp = tokio_tungstenite::tungstenite::http::Response::builder()
            .status(403)
            .body(Some(format!("denied stt={secret}").into_bytes()))
            .unwrap();
        let redacted = redact_ws_error(&WsError::Http(Box::new(resp)), &[secret]);
        assert!(!redacted.contains(secret));
        assert!(redacted.contains("[REDACTED]"));
    }

    #[test]
    fn falls_back_to_polling_and_skips_unchanged_v5_payloads() {
        let jwt = make_jwt("9901", "poll-tok");
        let auth_base = spawn_http_mock(vec![(
            "200 OK",
            serde_json::json!({ "token": jwt, "ttl": 300 }).to_string(),
        )]);
        let v5_base = spawn_http_mock(vec![
            ("200 OK", sample_v5_payload(4)),
            ("200 OK", sample_v5_payload(4)),
            ("200 OK", sample_v5_payload(9)),
            ("200 OK", sample_v5_payload(9)),
        ]);

        // Bind and immediately drop to pick a guaranteed-closed loopback port.
        let dead_port = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };

        let store = Arc::new(MemoryCredentialStore::default());
        let auth = Arc::new(DdbAuthManager::with_auth_url(
            store,
            format!("{auth_base}/v1/cobalt-token"),
        ));
        auth.save_session("p1", "cobalt-secret").unwrap();

        let worker = DdbInboundWorker::spawn_with_endpoints(
            auth,
            format!("ws://127.0.0.1:{dead_port}/v1"),
            v5_base,
            Duration::from_millis(60),
            Duration::from_millis(40),
            Arc::new(|| {}),
        );
        worker.configure(Some(DdbInboundConfig {
            profile_id: String::from("p1"),
            game_id: Some(884201),
            tracked_characters: vec![551100],
        }));

        let mut saw_polling = false;
        let mut updates = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        while std::time::Instant::now() < deadline && updates.len() < 2 {
            while let Some(ev) = worker.try_recv_event() {
                match ev {
                    DdbInboundEvent::StatusChanged(DdbInboundStatus::Polling { .. }) => {
                        saw_polling = true;
                    }
                    DdbInboundEvent::CharacterUpdated { raw_bytes, .. } => {
                        updates.push(String::from_utf8_lossy(&raw_bytes).into_owned());
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        assert!(saw_polling, "expected WS-to-polling fallback");
        assert!(updates.len() >= 2, "expected initial poll plus changed poll");
        assert!(updates[0].contains("\"removedHitPoints\":4"));
        assert!(updates[1].contains("\"removedHitPoints\":9"));

        // Explicit pull_now emits even when bytes hash matches the last seen payload.
        worker.pull_now(551100);
        let mut forced = false;
        let dl2 = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < dl2 && !forced {
            while let Some(ev) = worker.try_recv_event() {
                if let DdbInboundEvent::CharacterUpdated { raw_bytes, .. } = ev {
                    if String::from_utf8_lossy(&raw_bytes).contains("\"removedHitPoints\":9") {
                        forced = true;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(forced, "pull_now should emit even for unchanged payload");
    }
}
