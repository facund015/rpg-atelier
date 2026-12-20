use crate::ddb_auth::DdbAuthManager;
use crate::dndbeyond::{
    put_currency_at, put_death_saves_at, put_hp_at, put_limited_use_at, put_pact_magic_at,
    put_spell_slots_at, DdbWriteError, DDB_CHAR_SERVICE_BASE,
};
use atelier_core::combat::extract_actor_actions;
use atelier_core::inventory::extract_currency;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{mpsc as std_mpsc, Arc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc as tokio_mpsc;
use tokio::time::Instant as TokioInstant;

pub const DEFAULT_SYNC_DEBOUNCE: Duration = Duration::from_millis(350);
const INITIAL_RETRY_BACKOFF: Duration = Duration::from_secs(2);
const MAX_RETRY_BACKOFF: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdbSyncSnapshot {
    pub character_id: u64,
    pub removed_hp: i64,
    pub temp_hp: i64,
    pub death_successes: i64,
    pub death_failures: i64,
    pub spell_slots_used: [i64; 9],
    pub pact_slots_used: [i64; 5],
    pub limited_uses: BTreeMap<(i64, i64), i64>,
    pub currency: (i64, i64, i64, i64, i64),
}

impl DdbSyncSnapshot {
    /// Extracts the syncable outbound D&D Beyond wire fields from a `"dnd5e"` sheet JSON object.
    pub fn from_sheet_json(character_id: u64, sheet_json: &str) -> Option<Self> {
        let sheet = serde_json::from_str::<Map<String, Value>>(sheet_json).ok()?;
        let read_i64 = |key: &str| {
            sheet
                .get(key)
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
                .unwrap_or(0)
        };
        let max_hp = read_i64("max_hp").max(0);
        let hp = read_i64("hp").clamp(0, max_hp.max(read_i64("hp")));
        let removed_hp = (max_hp - hp).max(0);
        let temp_hp = read_i64("temp_hp").max(0);
        let death_successes = read_i64("death_save_successes").clamp(0, 3);
        let death_failures = read_i64("death_save_failures").clamp(0, 3);

        let mut spell_slots_used = [0i64; 9];
        for lvl in 1..=9 {
            spell_slots_used[lvl - 1] = read_i64(&format!("spell_slot_{lvl}_used")).max(0);
        }

        let mut pact_slots_used = [0i64; 5];
        let pact_lvl = read_i64("pact_slot_level").clamp(1, 5) as usize;
        pact_slots_used[pact_lvl - 1] = read_i64("pact_slot_used").max(0);

        let empty_derived = Map::new();
        let mut limited_uses = BTreeMap::new();
        for act in extract_actor_actions(&sheet, &empty_derived) {
            let (Some(ext), Some(max_u)) = (act.external_ref, act.uses_max) else {
                continue;
            };
            if max_u <= 0 {
                continue;
            }
            let rem = act.uses_remaining.unwrap_or(max_u).clamp(0, max_u);
            let used = (max_u - rem) as i64;
            limited_uses.insert((ext.id, ext.entity_type_id), used);
        }

        let wallet = extract_currency(sheet_json);
        let currency = (
            wallet.cp.max(0) as i64,
            wallet.sp.max(0) as i64,
            wallet.ep.max(0) as i64,
            wallet.gp.max(0) as i64,
            wallet.pp.max(0) as i64,
        );

        Some(Self {
            character_id,
            removed_hp,
            temp_hp,
            death_successes,
            death_failures,
            spell_slots_used,
            pact_slots_used,
            limited_uses,
            currency,
        })
    }

    /// Computes which outbound D&D Beyond endpoints differ between `prev` and `next`.
    pub fn diff(prev: &Self, next: &Self) -> DdbDirtyFields {
        let mut dirty = DdbDirtyFields::default();
        dirty.hp = prev.removed_hp != next.removed_hp || prev.temp_hp != next.temp_hp;
        dirty.death_saves =
            prev.death_successes != next.death_successes || prev.death_failures != next.death_failures;
        dirty.spell_slots = prev.spell_slots_used != next.spell_slots_used;
        dirty.pact_magic = prev.pact_slots_used != next.pact_slots_used;
        dirty.currency = prev.currency != next.currency;
        for (key, next_used) in &next.limited_uses {
            if prev.limited_uses.get(key) != Some(next_used) {
                dirty.limited_uses.insert(*key);
            }
        }
        dirty
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DdbDirtyFields {
    pub hp: bool,
    pub death_saves: bool,
    pub spell_slots: bool,
    pub pact_magic: bool,
    pub limited_uses: BTreeSet<(i64, i64)>,
    pub currency: bool,
}

impl DdbDirtyFields {
    pub fn is_empty(&self) -> bool {
        !self.hp
            && !self.death_saves
            && !self.spell_slots
            && !self.pact_magic
            && self.limited_uses.is_empty()
            && !self.currency
    }

    pub fn merge(&mut self, other: Self) {
        self.hp |= other.hp;
        self.death_saves |= other.death_saves;
        self.spell_slots |= other.spell_slots;
        self.pact_magic |= other.pact_magic;
        self.currency |= other.currency;
        self.limited_uses.extend(other.limited_uses);
    }

    pub fn all_for(snapshot: &DdbSyncSnapshot) -> Self {
        Self {
            hp: true,
            death_saves: true,
            spell_slots: true,
            pact_magic: true,
            limited_uses: snapshot.limited_uses.keys().copied().collect(),
            currency: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdbSyncStatus {
    Idle,
    Pending,
    Syncing,
    Synced { at_unix: u64 },
    OfflinePending { detail: String },
    AuthRequired { detail: String },
    Forbidden { detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdbSyncEvent {
    pub character_id: u64,
    pub status: DdbSyncStatus,
}

enum WorkerCommand {
    SeedBaseline {
        profile_id: String,
        snapshot: DdbSyncSnapshot,
    },
    EnqueueUpdate {
        profile_id: String,
        prev_snapshot: Option<DdbSyncSnapshot>,
        snapshot: DdbSyncSnapshot,
    },
    RecordInbound {
        snapshot: DdbSyncSnapshot,
    },
    SyncNow {
        profile_id: String,
        character_id: u64,
    },
}

struct CharacterSyncState {
    profile_id: String,
    baseline: DdbSyncSnapshot,
    desired: DdbSyncSnapshot,
    dirty: DdbDirtyFields,
    next_flush_at: Option<TokioInstant>,
    retry_attempts: u32,
    paused_for_auth: bool,
}

/// Debounced, single-flight outbound D&D Beyond sync worker.
pub struct DdbOutboundSyncWorker {
    cmd_tx: tokio_mpsc::UnboundedSender<WorkerCommand>,
    event_rx: std_mpsc::Receiver<DdbSyncEvent>,
}

impl DdbOutboundSyncWorker {
    pub fn spawn(
        auth: Arc<DdbAuthManager>,
        on_event: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self::spawn_with_config(
            auth,
            String::from(DDB_CHAR_SERVICE_BASE),
            DEFAULT_SYNC_DEBOUNCE,
            on_event,
        )
    }

    pub fn spawn_with_config(
        auth: Arc<DdbAuthManager>,
        base_url: String,
        debounce: Duration,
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
            rt.block_on(run_sync_loop(
                auth, base_url, debounce, cmd_rx, event_tx, on_event,
            ));
        });

        Self { cmd_tx, event_rx }
    }

    pub fn seed_baseline(&self, profile_id: String, snapshot: DdbSyncSnapshot) {
        let _ = self.cmd_tx.send(WorkerCommand::SeedBaseline {
            profile_id,
            snapshot,
        });
    }

    pub fn enqueue_update(&self, profile_id: String, snapshot: DdbSyncSnapshot) {
        self.enqueue_update_with_baseline(profile_id, None, snapshot);
    }

    /// Enqueues an outbound snapshot update, using `prev_snapshot` to diff the very first edit
    /// when no prior baseline exists in the worker (e.g., immediately after app restart).
    pub fn enqueue_update_with_baseline(
        &self,
        profile_id: String,
        prev_snapshot: Option<DdbSyncSnapshot>,
        snapshot: DdbSyncSnapshot,
    ) {
        let _ = self.cmd_tx.send(WorkerCommand::EnqueueUpdate {
            profile_id,
            prev_snapshot,
            snapshot,
        });
    }

    /// Updates baseline state from an inbound D&D Beyond payload without scheduling outbound writes.
    pub fn record_inbound_snapshot(&self, snapshot: DdbSyncSnapshot) {
        let _ = self
            .cmd_tx
            .send(WorkerCommand::RecordInbound { snapshot });
    }

    pub fn sync_now(&self, profile_id: String, character_id: u64) {
        let _ = self.cmd_tx.send(WorkerCommand::SyncNow {
            profile_id,
            character_id,
        });
    }

    pub fn try_recv_event(&self) -> Option<DdbSyncEvent> {
        self.event_rx.try_recv().ok()
    }
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn emit_event(
    event_tx: &std_mpsc::Sender<DdbSyncEvent>,
    on_event: &Arc<dyn Fn() + Send + Sync>,
    character_id: u64,
    status: DdbSyncStatus,
) {
    let _ = event_tx.send(DdbSyncEvent {
        character_id,
        status,
    });
    (on_event)();
}

fn handle_command(
    cmd: WorkerCommand,
    states: &mut HashMap<u64, CharacterSyncState>,
    debounce: Duration,
    event_tx: &std_mpsc::Sender<DdbSyncEvent>,
    on_event: &Arc<dyn Fn() + Send + Sync>,
) {
    match cmd {
        WorkerCommand::SeedBaseline {
            profile_id,
            snapshot,
        } => {
            let cid = snapshot.character_id;
            states.insert(
                cid,
                CharacterSyncState {
                    profile_id,
                    baseline: snapshot.clone(),
                    desired: snapshot,
                    dirty: DdbDirtyFields::default(),
                    next_flush_at: None,
                    retry_attempts: 0,
                    paused_for_auth: false,
                },
            );
        }
        WorkerCommand::EnqueueUpdate {
            profile_id,
            prev_snapshot,
            snapshot,
        } => {
            let cid = snapshot.character_id;
            let now = TokioInstant::now();
            match states.get_mut(&cid) {
                Some(state) => {
                    let delta = DdbSyncSnapshot::diff(&state.desired, &snapshot);
                    let baseline_delta = DdbSyncSnapshot::diff(&state.baseline, &snapshot);
                    state.profile_id = profile_id;
                    state.desired = snapshot;
                    state.dirty.merge(delta);
                    state.dirty.merge(baseline_delta);
                    state.paused_for_auth = false;
                    if !state.dirty.is_empty() {
                        state.next_flush_at = Some(now + debounce);
                        emit_event(event_tx, on_event, cid, DdbSyncStatus::Pending);
                    }
                }
                None => {
                    if let Some(prev) = prev_snapshot {
                        let dirty = DdbSyncSnapshot::diff(&prev, &snapshot);
                        let has_dirty = !dirty.is_empty();
                        states.insert(
                            cid,
                            CharacterSyncState {
                                profile_id,
                                baseline: prev,
                                desired: snapshot,
                                dirty,
                                next_flush_at: has_dirty.then(|| now + debounce),
                                retry_attempts: 0,
                                paused_for_auth: false,
                            },
                        );
                        if has_dirty {
                            emit_event(event_tx, on_event, cid, DdbSyncStatus::Pending);
                        }
                    } else {
                        // Seed baseline on first observation, then flush only when a subsequent edit differs.
                        states.insert(
                            cid,
                            CharacterSyncState {
                                profile_id,
                                baseline: snapshot.clone(),
                                desired: snapshot,
                                dirty: DdbDirtyFields::default(),
                                next_flush_at: None,
                                retry_attempts: 0,
                                paused_for_auth: false,
                            },
                        );
                    }
                }
            }
        }
        WorkerCommand::RecordInbound { snapshot } => {
            let cid = snapshot.character_id;
            if let Some(state) = states.get_mut(&cid) {
                state.baseline = snapshot.clone();
                state.desired = snapshot;
                state.dirty = DdbDirtyFields::default();
                state.next_flush_at = None;
                state.retry_attempts = 0;
                state.paused_for_auth = false;
            } else {
                states.insert(
                    cid,
                    CharacterSyncState {
                        profile_id: String::new(),
                        baseline: snapshot.clone(),
                        desired: snapshot,
                        dirty: DdbDirtyFields::default(),
                        next_flush_at: None,
                        retry_attempts: 0,
                        paused_for_auth: false,
                    },
                );
            }
        }
        WorkerCommand::SyncNow {
            profile_id,
            character_id,
        } => {
            if let Some(state) = states.get_mut(&character_id) {
                state.profile_id = profile_id;
                state.paused_for_auth = false;
                if state.dirty.is_empty() {
                    state.dirty = DdbDirtyFields::all_for(&state.desired);
                }
                state.next_flush_at = Some(TokioInstant::now());
                emit_event(event_tx, on_event, character_id, DdbSyncStatus::Pending);
            }
        }
    }
}

fn next_due_deadline(states: &HashMap<u64, CharacterSyncState>) -> Option<(u64, TokioInstant)> {
    states
        .iter()
        .filter(|(_, s)| !s.paused_for_auth && !s.dirty.is_empty())
        .filter_map(|(&cid, s)| s.next_flush_at.map(|dl| (cid, dl)))
        .min_by_key(|(_, dl)| *dl)
}

async fn run_sync_loop(
    auth: Arc<DdbAuthManager>,
    base_url: String,
    debounce: Duration,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<WorkerCommand>,
    event_tx: std_mpsc::Sender<DdbSyncEvent>,
    on_event: Arc<dyn Fn() + Send + Sync>,
) {
    let mut states: HashMap<u64, CharacterSyncState> = HashMap::new();

    loop {
        if let Some((due_cid, due_at)) = next_due_deadline(&states) {
            let now = TokioInstant::now();
            if now >= due_at {
                flush_character(
                    due_cid,
                    &mut states,
                    &auth,
                    &base_url,
                    &event_tx,
                    &on_event,
                )
                .await;
                continue;
            }
            tokio::select! {
                maybe_cmd = cmd_rx.recv() => {
                    match maybe_cmd {
                        Some(cmd) => {
                            handle_command(cmd, &mut states, debounce, &event_tx, &on_event);
                        }
                        None => return,
                    }
                }
                _ = tokio::time::sleep_until(due_at) => {
                    flush_character(
                        due_cid,
                        &mut states,
                        &auth,
                        &base_url,
                        &event_tx,
                        &on_event,
                    )
                    .await;
                }
            }
        } else {
            let Some(cmd) = cmd_rx.recv().await else {
                return;
            };
            handle_command(cmd, &mut states, debounce, &event_tx, &on_event);
        }
    }
}

async fn flush_character(
    character_id: u64,
    states: &mut HashMap<u64, CharacterSyncState>,
    auth: &Arc<DdbAuthManager>,
    base_url: &str,
    event_tx: &std_mpsc::Sender<DdbSyncEvent>,
    on_event: &Arc<dyn Fn() + Send + Sync>,
) {
    let (profile_id, snapshot, dirty) = {
        let Some(state) = states.get_mut(&character_id) else {
            return;
        };
        if state.paused_for_auth || state.dirty.is_empty() || state.profile_id.is_empty() {
            state.next_flush_at = None;
            return;
        }
        state.next_flush_at = None;
        (
            state.profile_id.clone(),
            state.desired.clone(),
            state.dirty.clone(),
        )
    };

    emit_event(event_tx, on_event, character_id, DdbSyncStatus::Syncing);

    let mut remaining = dirty.clone();
    let mut failed: Option<DdbWriteError> = None;

    if remaining.hp {
        match put_hp_at(
            base_url,
            auth,
            &profile_id,
            character_id,
            snapshot.removed_hp,
            snapshot.temp_hp,
        )
        .await
        {
            Ok(()) => {
                remaining.hp = false;
                if let Some(st) = states.get_mut(&character_id) {
                    st.baseline.removed_hp = snapshot.removed_hp;
                    st.baseline.temp_hp = snapshot.temp_hp;
                }
            }
            Err(err) => failed = Some(err),
        }
    }

    if failed.is_none() && remaining.death_saves {
        match put_death_saves_at(
            base_url,
            auth,
            &profile_id,
            character_id,
            snapshot.death_successes,
            snapshot.death_failures,
        )
        .await
        {
            Ok(()) => {
                remaining.death_saves = false;
                if let Some(st) = states.get_mut(&character_id) {
                    st.baseline.death_successes = snapshot.death_successes;
                    st.baseline.death_failures = snapshot.death_failures;
                }
            }
            Err(err) => failed = Some(err),
        }
    }

    if failed.is_none() && remaining.spell_slots {
        match put_spell_slots_at(
            base_url,
            auth,
            &profile_id,
            character_id,
            snapshot.spell_slots_used,
        )
        .await
        {
            Ok(()) => {
                remaining.spell_slots = false;
                if let Some(st) = states.get_mut(&character_id) {
                    st.baseline.spell_slots_used = snapshot.spell_slots_used;
                }
            }
            Err(err) => failed = Some(err),
        }
    }

    if failed.is_none() && remaining.pact_magic {
        match put_pact_magic_at(
            base_url,
            auth,
            &profile_id,
            character_id,
            snapshot.pact_slots_used,
        )
        .await
        {
            Ok(()) => {
                remaining.pact_magic = false;
                if let Some(st) = states.get_mut(&character_id) {
                    st.baseline.pact_slots_used = snapshot.pact_slots_used;
                }
            }
            Err(err) => failed = Some(err),
        }
    }

    if failed.is_none() && !remaining.limited_uses.is_empty() {
        let keys: Vec<(i64, i64)> = remaining.limited_uses.iter().copied().collect();
        for (action_id, entity_type_id) in keys {
            let used = snapshot
                .limited_uses
                .get(&(action_id, entity_type_id))
                .copied()
                .unwrap_or(0);
            match put_limited_use_at(
                base_url,
                auth,
                &profile_id,
                character_id,
                action_id,
                entity_type_id,
                used,
            )
            .await
            {
                Ok(()) => {
                    remaining.limited_uses.remove(&(action_id, entity_type_id));
                    if let Some(st) = states.get_mut(&character_id) {
                        st.baseline
                            .limited_uses
                            .insert((action_id, entity_type_id), used);
                    }
                }
                Err(err) => {
                    failed = Some(err);
                    break;
                }
            }
        }
    }

    if failed.is_none() && remaining.currency {
        let (cp, sp, ep, gp, pp) = snapshot.currency;
        match put_currency_at(base_url, auth, &profile_id, character_id, cp, sp, ep, gp, pp)
            .await
        {
            Ok(()) => {
                remaining.currency = false;
                if let Some(st) = states.get_mut(&character_id) {
                    st.baseline.currency = snapshot.currency;
                }
            }
            Err(err) => failed = Some(err),
        }
    }

    let Some(state) = states.get_mut(&character_id) else {
        return;
    };

    // Recompute dirty against the latest desired snapshot in case new edits arrived mid-flush.
    let newest_diff = DdbSyncSnapshot::diff(&state.baseline, &state.desired);
    state.dirty = remaining;
    state.dirty.merge(newest_diff);

    match failed {
        None => {
            state.retry_attempts = 0;
            state.paused_for_auth = false;
            if state.dirty.is_empty() {
                state.next_flush_at = None;
                emit_event(
                    event_tx,
                    on_event,
                    character_id,
                    DdbSyncStatus::Synced {
                        at_unix: unix_now_secs(),
                    },
                );
            } else {
                state.next_flush_at = Some(TokioInstant::now() + Duration::from_millis(50));
                emit_event(event_tx, on_event, character_id, DdbSyncStatus::Pending);
            }
        }
        Some(err) => match err {
            DdbWriteError::AuthRequired(detail) => {
                state.paused_for_auth = true;
                state.next_flush_at = None;
                emit_event(
                    event_tx,
                    on_event,
                    character_id,
                    DdbSyncStatus::AuthRequired { detail },
                );
            }
            DdbWriteError::Forbidden(detail) => {
                state.paused_for_auth = true;
                state.next_flush_at = None;
                emit_event(
                    event_tx,
                    on_event,
                    character_id,
                    DdbSyncStatus::Forbidden { detail },
                );
            }
            other => {
                let shift = state.retry_attempts.min(5);
                let computed = INITIAL_RETRY_BACKOFF.saturating_mul(1 << shift).min(MAX_RETRY_BACKOFF);
                let wait = other
                    .retry_after_secs()
                    .map(Duration::from_secs)
                    .unwrap_or(computed)
                    .min(MAX_RETRY_BACKOFF);
                state.retry_attempts = state.retry_attempts.saturating_add(1);
                state.next_flush_at = Some(TokioInstant::now() + wait);
                emit_event(
                    event_tx,
                    on_event,
                    character_id,
                    DdbSyncStatus::OfflinePending {
                        detail: other.to_string(),
                    },
                );
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ddb_auth::MemoryCredentialStore;
    use std::io::{Read, Write};
    use std::net::TcpListener;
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

    fn make_jwt() -> String {
        let exp = unix_now_secs() + 300;
        let h = b64url(br#"{"alg":"HS256","typ":"JWT"}"#);
        let p = b64url(
            serde_json::json!({
                "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/nameidentifier": "77",
                "displayName": "SyncTester",
                "exp": exp
            })
            .to_string()
            .as_bytes(),
        );
        format!("{h}.{p}.sig")
    }

    fn spawn_server(
        responses: Vec<(&'static str, &'static str, String)>,
    ) -> (String, Arc<Mutex<Vec<(String, String)>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock sync server");
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_bg = Arc::clone(&seen);
        std::thread::spawn(move || {
            for (status, extra_hdr, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                let head_end = loop {
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break raw.len();
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
                let path = head
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_string();
                let content_len: usize = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                let mut body_bytes = raw[head_end..].to_vec();
                while body_bytes.len() < content_len {
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    body_bytes.extend_from_slice(&buf[..n]);
                }
                let body_str = String::from_utf8_lossy(&body_bytes[..content_len.min(body_bytes.len())]).to_string();
                seen_bg.lock().unwrap().push((path, body_str));
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra_hdr}Connection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        (format!("http://127.0.0.1:{port}"), seen)
    }

    fn wait_for_status(
        worker: &DdbOutboundSyncWorker,
        pred: impl Fn(&DdbSyncStatus) -> bool,
    ) -> DdbSyncStatus {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            while let Some(ev) = worker.try_recv_event() {
                if pred(&ev.status) {
                    return ev.status;
                }
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for expected sync status"
            );
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    fn sample_sheet(hp: i64, temp_hp: i64, slot1_used: i64, uses_rem: i64, gp: i64) -> String {
        serde_json::json!({
            "max_hp": 30,
            "hp": hp,
            "temp_hp": temp_hp,
            "death_save_successes": 0,
            "death_save_failures": 0,
            "spell_slot_1_used": slot1_used,
            "pact_slot_level": 2,
            "pact_slot_used": 0,
            "currency": { "cp": 0, "sp": 0, "ep": 0, "gp": gp, "pp": 0 },
            "sheet_features": [{
                "id": "ddb_act_1",
                "name": "Pulse Charge",
                "category": "feature",
                "uses_max": 3,
                "uses_remaining": uses_rem,
                "external_ref": { "id": 501, "entity_type_id": 222 }
            }]
        })
        .to_string()
    }

    #[test]
    fn snapshot_diff_detects_temp_hp_only_reset_and_limited_use_counts() {
        let s1 = DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(25, 5, 1, 3, 12)).unwrap();
        let s2 = DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(25, 0, 1, 1, 12)).unwrap();
        assert_eq!(s1.removed_hp, 5);
        assert_eq!(s1.limited_uses.get(&(501, 222)), Some(&0));
        assert_eq!(s2.limited_uses.get(&(501, 222)), Some(&2));
        let diff = DdbSyncSnapshot::diff(&s1, &s2);
        assert!(diff.hp, "temp_hp-only reset must mark hp dirty");
        assert!(!diff.death_saves);
        assert!(!diff.spell_slots);
        assert!(!diff.currency);
        assert!(diff.limited_uses.contains(&(501, 222)));
    }

    #[test]
    fn coalesces_rapid_edits_suppresses_inbound_echo_and_orders_puts() {
        let tok = make_jwt();
        let (auth_base, _) = spawn_server(vec![(
            "200 OK",
            "",
            serde_json::json!({ "token": tok, "ttl": 300 }).to_string(),
        )]);
        let ok = r#"{"success":true}"#.to_string();
        let (api_base, seen) = spawn_server(vec![
            ("200 OK", "", ok.clone()),
            ("200 OK", "", ok.clone()),
            ("200 OK", "", ok.clone()),
            ("200 OK", "", ok),
        ]);
        let store = Arc::new(MemoryCredentialStore::default());
        let auth = Arc::new(DdbAuthManager::with_auth_url(
            store,
            format!("{auth_base}/v1/cobalt-token"),
        ));
        auth.save_session("p1", "cookie-1").unwrap();

        let worker = DdbOutboundSyncWorker::spawn_with_config(
            auth,
            api_base,
            Duration::from_millis(60),
            Arc::new(|| {}),
        );

        let base = DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(30, 0, 0, 3, 10)).unwrap();
        worker.seed_baseline(String::from("p1"), base);

        // Rapid edits coalesce into one flush covering final values.
        worker.enqueue_update(
            String::from("p1"),
            DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(28, 0, 1, 3, 10)).unwrap(),
        );
        worker.enqueue_update(
            String::from("p1"),
            DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(22, 4, 2, 1, 15)).unwrap(),
        );

        wait_for_status(&worker, |s| matches!(s, DdbSyncStatus::Synced { .. }));

        // Inbound update must suppress echo writes completely.
        worker.record_inbound_snapshot(
            DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(18, 0, 3, 0, 99)).unwrap(),
        );
        std::thread::sleep(Duration::from_millis(120));

        let reqs = seen.lock().unwrap();
        let paths: Vec<&str> = reqs.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "/life/hp/damage-taken",
                "/spell/slots",
                "/action/limited-use",
                "/inventory/currency"
            ]
        );
        assert_eq!(
            serde_json::from_str::<Value>(&reqs[0].1).unwrap(),
            serde_json::json!({ "removedHitPoints": 8, "temporaryHitPoints": 4, "characterId": 10 })
        );
        assert_eq!(
            serde_json::from_str::<Value>(&reqs[2].1).unwrap(),
            serde_json::json!({ "id": 501, "entityTypeId": 222, "uses": 2, "characterId": 10 })
        );
    }

    #[test]
    fn maps_401_to_auth_required_403_to_forbidden_and_429_to_offline_pending() {
        let tok = make_jwt();
        let (auth_base, _) = spawn_server(vec![
            ("200 OK", "", serde_json::json!({ "token": tok, "ttl": 300 }).to_string()),
            ("200 OK", "", serde_json::json!({ "token": tok, "ttl": 300 }).to_string()),
        ]);
        let (api_base, _) = spawn_server(vec![
            ("429 Too Many Requests", "Retry-After: 5\r\n", r#"{"success":false}"#.to_string()),
            ("401 Unauthorized", "", r#"{"success":false}"#.to_string()),
            ("401 Unauthorized", "", r#"{"success":false}"#.to_string()),
            ("403 Forbidden", "", r#"{"success":false,"message":"no access"}"#.to_string()),
        ]);
        let store = Arc::new(MemoryCredentialStore::default());
        let auth = Arc::new(DdbAuthManager::with_auth_url(
            store,
            format!("{auth_base}/v1/cobalt-token"),
        ));
        auth.save_session("p1", "cookie-1").unwrap();

        let worker = DdbOutboundSyncWorker::spawn_with_config(
            auth,
            api_base,
            Duration::from_millis(30),
            Arc::new(|| {}),
        );

        let base = DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(30, 0, 0, 3, 10)).unwrap();
        worker.seed_baseline(String::from("p1"), base);
        worker.enqueue_update(
            String::from("p1"),
            DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(20, 0, 0, 3, 10)).unwrap(),
        );
        wait_for_status(&worker, |s| matches!(s, DdbSyncStatus::OfflinePending { .. }));

        worker.sync_now(String::from("p1"), 10);
        wait_for_status(&worker, |s| matches!(s, DdbSyncStatus::AuthRequired { .. }));

        worker.sync_now(String::from("p1"), 10);
        wait_for_status(&worker, |s| matches!(s, DdbSyncStatus::Forbidden { .. }));
    }

    #[test]
    fn first_edit_with_prev_snapshot_flushes_without_prior_seed_baseline() {
        let tok = make_jwt();
        let (auth_base, _) = spawn_server(vec![(
            "200 OK",
            "",
            serde_json::json!({ "token": tok, "ttl": 300 }).to_string(),
        )]);
        let (api_base, seen) = spawn_server(vec![("200 OK", "", r#"{"success":true}"#.to_string())]);
        let store = Arc::new(MemoryCredentialStore::default());
        let auth = Arc::new(DdbAuthManager::with_auth_url(
            store,
            format!("{auth_base}/v1/cobalt-token"),
        ));
        auth.save_session("p1", "cookie-1").unwrap();

        let worker = DdbOutboundSyncWorker::spawn_with_config(
            auth,
            api_base,
            Duration::from_millis(30),
            Arc::new(|| {}),
        );

        let prev = DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(30, 0, 0, 3, 10)).unwrap();
        let next = DdbSyncSnapshot::from_sheet_json(10, &sample_sheet(24, 2, 0, 3, 10)).unwrap();
        worker.enqueue_update_with_baseline(String::from("p1"), Some(prev), next);

        wait_for_status(&worker, |s| matches!(s, DdbSyncStatus::Synced { .. }));

        let reqs = seen.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].0, "/life/hp/damage-taken");
        assert_eq!(
            serde_json::from_str::<Value>(&reqs[0].1).unwrap(),
            serde_json::json!({ "removedHitPoints": 6, "temporaryHitPoints": 2, "characterId": 10 })
        );
    }
}
