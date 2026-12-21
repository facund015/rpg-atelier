use crate::ddb_auth::DdbAuthManager;
use crate::dndbeyond::{
    build_ddb_http_client, map_auth_err_to_write, send_bearer_json_with_retry, DdbWriteError,
};
use atelier_core::importers::ddb_gamelog::{GameLogEvent, GameLogMessageScope};
use std::sync::{mpsc as std_mpsc, Arc};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc as tokio_mpsc;

pub const DDB_GAMELOG_POST_URL: &str = "https://game-log-rest-live.dndbeyond.com/v1/postMessage";
const GAMELOG_QUEUE_CAPACITY: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdbGameLogStatus {
    Sent { action: String, at_unix: u64 },
    AuthRequired { detail: String },
    Forbidden { detail: String },
    Failed { detail: String },
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Posts a `dice/roll/fulfilled` event to the D&D Beyond Game Log REST endpoint, stamping
/// `userId` from the active bearer JWT and retrying once on HTTP `401`.
pub async fn post_gamelog_event(
    auth: &DdbAuthManager,
    profile_id: &str,
    event: GameLogEvent,
) -> Result<(), DdbWriteError> {
    post_gamelog_event_at(DDB_GAMELOG_POST_URL, auth, profile_id, event).await
}

pub(crate) async fn post_gamelog_event_at(
    url: &str,
    auth: &DdbAuthManager,
    profile_id: &str,
    mut event: GameLogEvent,
) -> Result<(), DdbWriteError> {
    let token = auth
        .bearer_token(profile_id)
        .await
        .map_err(map_auth_err_to_write)?;
    let user_id = token
        .identity
        .user_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            DdbWriteError::ClientError(0, String::from("D&D Beyond token missing user id"))
        })?;
    event.user_id = user_id.to_string();
    if event.message_scope == GameLogMessageScope::UserId {
        event.message_target = user_id.to_string();
    }
    let payload = serde_json::to_value(&event)
        .map_err(|e| DdbWriteError::ClientError(0, format!("failed to encode game log event: {e}")))?;
    let client = build_ddb_http_client()?;
    let _ = send_bearer_json_with_retry(
        &client,
        reqwest::Method::POST,
        url,
        Some(payload),
        auth,
        profile_id,
    )
    .await?;
    Ok(())
}

/// Non-blocking bounded background dispatcher for outbound D&D Beyond Game Log events.
pub struct DdbGameLogDispatcher {
    tx: tokio_mpsc::Sender<(String, GameLogEvent)>,
    events_rx: std_mpsc::Receiver<DdbGameLogStatus>,
}

impl DdbGameLogDispatcher {
    pub fn spawn(auth: Arc<DdbAuthManager>, repaint: Arc<dyn Fn() + Send + Sync>) -> Self {
        Self::spawn_with_url(auth, String::from(DDB_GAMELOG_POST_URL), repaint)
    }

    pub fn spawn_with_url(
        auth: Arc<DdbAuthManager>,
        post_url: String,
        repaint: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let (tx, mut rx) = tokio_mpsc::channel::<(String, GameLogEvent)>(GAMELOG_QUEUE_CAPACITY);
        let (events_tx, events_rx) = std_mpsc::channel::<DdbGameLogStatus>();

        std::thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async move {
                while let Some((profile_id, event)) = rx.recv().await {
                    let action = event.data.action.clone();
                    let status = match post_gamelog_event_at(&post_url, &auth, &profile_id, event).await {
                        Ok(()) => DdbGameLogStatus::Sent {
                            action,
                            at_unix: unix_now_secs(),
                        },
                        Err(DdbWriteError::AuthRequired(detail)) => {
                            DdbGameLogStatus::AuthRequired { detail }
                        }
                        Err(DdbWriteError::Forbidden(detail)) => {
                            DdbGameLogStatus::Forbidden { detail }
                        }
                        Err(err) => DdbGameLogStatus::Failed {
                            detail: err.to_string(),
                        },
                    };
                    let _ = events_tx.send(status);
                    (repaint)();
                }
            });
        });

        Self { tx, events_rx }
    }

    pub fn enqueue(&self, profile_id: String, event: GameLogEvent) -> bool {
        self.tx.try_send((profile_id, event)).is_ok()
    }

    pub fn try_recv_status(&self) -> Option<DdbGameLogStatus> {
        self.events_rx.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ddb_auth::MemoryCredentialStore;
    use atelier_core::dice::evaluate;
    use atelier_core::importers::ddb_gamelog::{
        roll_entry_from_outcome, DdbRollContext, DdbRollKind, DdbRollRequest, DdbRollType,
    };
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex as StdMutex;
    use std::time::Duration;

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

    fn spawn_mock_server(
        responses: Vec<(&'static str, String)>,
    ) -> (String, Arc<StdMutex<Vec<(String, String)>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(StdMutex::new(Vec::new()));
        let seen_bg = Arc::clone(&seen);
        std::thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let mut raw = Vec::new();
                let mut head_end = None;
                let mut content_len = 0usize;
                loop {
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if head_end.is_none() {
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            let end = pos + 4;
                            head_end = Some(end);
                            let head = String::from_utf8_lossy(&raw[..pos]);
                            for line in head.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_len = v.trim().parse().unwrap_or(0);
                                    }
                                }
                            }
                        }
                    }
                    if let Some(end) = head_end {
                        if raw.len() >= end + content_len {
                            break;
                        }
                    }
                }
                let end = head_end.unwrap_or(raw.len());
                let head = String::from_utf8_lossy(&raw[..end]).to_string();
                let body_str =
                    String::from_utf8_lossy(&raw[end..raw.len().min(end + content_len)]).to_string();
                seen_bg.lock().unwrap().push((head, body_str));
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        (format!("http://127.0.0.1:{port}"), seen)
    }

    fn sample_event(scope: GameLogMessageScope, action: &str) -> GameLogEvent {
        let out = evaluate("1d20+4").unwrap();
        let entry = roll_entry_from_outcome(&out, DdbRollType::Check, DdbRollKind::None);
        let req = DdbRollRequest::new(action.to_string(), vec![entry], DdbRollContext::default());
        GameLogEvent::dice_roll_fulfilled(884201, String::new(), scope, None, req)
    }

    #[tokio::test]
    async fn post_gamelog_event_stamps_user_id_and_handles_empty_200() {
        let jwt = make_jwt("550199", "t1");
        let (auth_base, _) = spawn_mock_server(vec![(
            "200 OK",
            serde_json::json!({ "token": jwt, "ttl": 300 }).to_string(),
        )]);
        let (post_base, seen) = spawn_mock_server(vec![("200 OK", String::new())]);
        let store = Arc::new(MemoryCredentialStore::default());
        let auth = DdbAuthManager::with_auth_url(store, format!("{auth_base}/v1/cobalt-token"));
        auth.save_session("p1", "cobalt-secret").unwrap();

        post_gamelog_event_at(
            &format!("{post_base}/v1/postMessage"),
            &auth,
            "p1",
            sample_event(GameLogMessageScope::UserId, "Stealth"),
        )
        .await
        .unwrap();

        let captured = seen.lock().unwrap();
        assert_eq!(captured.len(), 1);
        assert!(captured[0].0.contains(&format!("Bearer {jwt}")));
        let json: serde_json::Value = serde_json::from_str(&captured[0].1).unwrap();
        assert_eq!(json["source"], "rpg-atelier");
        assert_eq!(json["userId"], "550199");
        assert_eq!(json["messageScope"], "userId");
        assert_eq!(json["messageTarget"], "550199");
        assert_eq!(json["gameId"], "884201");
    }

    #[tokio::test]
    async fn post_gamelog_event_retries_once_on_401() {
        let jwt1 = make_jwt("550199", "old");
        let jwt2 = make_jwt("550199", "new");
        let (auth_base, _) = spawn_mock_server(vec![
            (
                "200 OK",
                serde_json::json!({ "token": jwt1, "ttl": 300 }).to_string(),
            ),
            (
                "200 OK",
                serde_json::json!({ "token": jwt2, "ttl": 300 }).to_string(),
            ),
        ]);
        let (post_base, seen) = spawn_mock_server(vec![
            ("401 Unauthorized", String::from("expired")),
            ("200 OK", String::new()),
        ]);
        let store = Arc::new(MemoryCredentialStore::default());
        let auth = DdbAuthManager::with_auth_url(store, format!("{auth_base}/v1/cobalt-token"));
        auth.save_session("p1", "cobalt-secret").unwrap();

        post_gamelog_event_at(
            &format!("{post_base}/v1/postMessage"),
            &auth,
            "p1",
            sample_event(GameLogMessageScope::GameId, "Perception"),
        )
        .await
        .unwrap();

        let captured = seen.lock().unwrap();
        assert_eq!(captured.len(), 2);
        assert!(captured[0].0.contains(&format!("Bearer {jwt1}")));
        assert!(captured[1].0.contains(&format!("Bearer {jwt2}")));
    }

    #[tokio::test]
    async fn post_gamelog_event_handles_403_and_redacts_secrets() {
        let jwt = make_jwt("550199", "secret-tok");
        let (auth_base, _) = spawn_mock_server(vec![(
            "200 OK",
            serde_json::json!({ "token": jwt, "ttl": 300 }).to_string(),
        )]);
        let (post_base, _) = spawn_mock_server(vec![(
            "403 Forbidden",
            format!("denied bearer {jwt}"),
        )]);
        let store = Arc::new(MemoryCredentialStore::default());
        let auth = DdbAuthManager::with_auth_url(store, format!("{auth_base}/v1/cobalt-token"));
        auth.save_session("p1", "cobalt-secret").unwrap();

        let err = post_gamelog_event_at(
            &format!("{post_base}/v1/postMessage"),
            &auth,
            "p1",
            sample_event(GameLogMessageScope::GameId, "Athletics"),
        )
        .await
        .unwrap_err();
        let msg = err.to_string();
        assert!(matches!(err, DdbWriteError::Forbidden(_)));
        assert!(!msg.contains(&jwt));
        assert!(msg.contains("[REDACTED]"));
    }

    #[test]
    fn dispatcher_posts_asynchronously_and_reports_status() {
        let jwt = make_jwt("550199", "disp");
        let (auth_base, _) = spawn_mock_server(vec![(
            "200 OK",
            serde_json::json!({ "token": jwt, "ttl": 300 }).to_string(),
        )]);
        let (post_base, _) = spawn_mock_server(vec![("200 OK", String::new())]);
        let store = Arc::new(MemoryCredentialStore::default());
        let auth = Arc::new(DdbAuthManager::with_auth_url(
            store,
            format!("{auth_base}/v1/cobalt-token"),
        ));
        auth.save_session("p1", "cobalt-secret").unwrap();

        let dispatcher = DdbGameLogDispatcher::spawn_with_url(
            auth,
            format!("{post_base}/v1/postMessage"),
            Arc::new(|| {}),
        );
        assert!(dispatcher.enqueue(
            String::from("p1"),
            sample_event(GameLogMessageScope::GameId, "Ember Ray")
        ));

        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut sent_action = None;
        while std::time::Instant::now() < deadline && sent_action.is_none() {
            if let Some(DdbGameLogStatus::Sent { action, .. }) = dispatcher.try_recv_status() {
                sent_action = Some(action);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(sent_action.as_deref(), Some("Ember Ray"));
    }
}
