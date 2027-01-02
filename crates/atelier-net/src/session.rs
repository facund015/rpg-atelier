use crate::cache::{LruDiskCache, DEFAULT_CACHE_MAX_BYTES};
use crate::protocol::{
    parse_lobby_target, read_frame, read_json_prefixed, validate_nickname, write_frame,
    write_json_prefixed, AssetRef, AssetUploadAck, AssetUploadHeader, AssetUploadTarget,
    ClientRequest, GmActionRequest, InviteTarget, PeerInfo, ServerBroadcast, WireMessage,
    MAX_MAP_UPLOAD_BYTES, MAX_TOKEN_UPLOAD_BYTES, MAX_UPLOAD_HEADER_BYTES,
};
use crate::ALPN_PROTOCOL;
use atelier_core::assets::{prepare_map_image, prepare_token_image, PreparedImage};
use atelier_core::campaign::{
    ActorRecord, CampaignSnapshot, CompendiumSnapshot, MapRecord, OppositionChallenge,
    PendingDraftConflict, PublicTarget, SceneOverlayOp, SceneRecord,
};
use atelier_core::combat::SheetAction;
use iroh::endpoint::{presets, Connection};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, EndpointId, SecretKey};
use iroh_blobs::store::mem::MemStore;
use iroh_blobs::{BlobsProtocol, Hash as BlobHash};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{mpsc as std_mpsc, Arc};
use tokio::sync::{mpsc as tokio_mpsc, oneshot, Mutex, RwLock};

#[derive(Debug)]
pub enum HostCommand {
    UpdateSnapshot(Box<CampaignSnapshot>),
    PublishAsset {
        asset_hash: String,
        data: Vec<u8>,
    },
    SyncActiveScene {
        scene: SceneRecord,
        new_assets: Vec<(String, Vec<u8>)>,
    },
    PublishMap {
        map: MapRecord,
        data: Option<Vec<u8>>,
    },
    SetCoGm {
        peer_id: String,
        is_co_gm: bool,
    },
    UpdateDraftConflicts(Vec<PendingDraftConflict>),
    RejectPeer {
        peer_id: String,
        reason: String,
    },
    SendAssetAvailable {
        peer_id: String,
        asset_hash: String,
        data: Vec<u8>,
    },
    Broadcast(ServerBroadcast),
    Stop,
}

#[derive(Debug)]
pub enum ClientCommand {
    SendRequest(ClientRequest),
    FetchAsset(AssetRef),
    UploadAsset {
        header: AssetUploadHeader,
        bytes: Vec<u8>,
    },
    Disconnect,
}

pub type UploadAckSender = oneshot::Sender<AssetUploadAck>;
pub type UploadAckReceiver = oneshot::Receiver<AssetUploadAck>;

pub fn upload_ack_channel() -> (UploadAckSender, UploadAckReceiver) {
    oneshot::channel()
}

#[derive(Debug)]
pub enum NetEvent {
    HostStarted {
        ticket: String,
    },
    HostStopped,
    PeerListUpdated {
        peers: Vec<PeerInfo>,
    },
    RemoteMoveToken {
        peer_id: String,
        token_id: i64,
        x: f32,
        y: f32,
    },
    RemoteRollDice {
        peer_id: String,
        nickname: String,
        expression: String,
    },
    RemoteSubmitExternalRoll {
        peer_id: String,
        nickname: String,
        event_id: String,
        actor_id: Option<i64>,
        actor_name: String,
        summary: String,
        source: String,
    },
    RemoteCreateActor {
        peer_id: String,
        name: String,
        sheet_json: String,
        from_vault: bool,
    },
    RemoteSetActorVaultLinked {
        peer_id: String,
        actor_id: i64,
        linked: bool,
    },
    RemoteUpdateActorSheet {
        peer_id: String,
        actor_id: i64,
        name: String,
        sheet_json: String,
    },
    RemoteSubmitActorDraft {
        peer_id: String,
        nickname: String,
        actor_id: i64,
        base_rev: i64,
        base_name: String,
        base_sheet_json: String,
        draft_name: String,
        draft_sheet_json: String,
    },
    RemoteRollActorCheck {
        peer_id: String,
        actor_id: i64,
        action_label: String,
        expression: String,
        action_id: Option<String>,
        challenge_id: Option<i64>,
        push_as_contest: bool,
        contest_target_actor_id: Option<i64>,
    },
    RemoteExecuteActorAction {
        peer_id: String,
        actor_id: i64,
        action: Box<SheetAction>,
        target_actor_ids: Vec<i64>,
        roll_mode_id: String,
        preferred_slot_level: Option<u8>,
        preferred_slot_is_pact: bool,
    },
    RemoteRollActorInitiative {
        peer_id: String,
        actor_id: i64,
        roll_mode_id: String,
    },
    RemoteEndActorTurn {
        peer_id: String,
        actor_id: i64,
    },
    RemoteTransferInventory {
        peer_id: String,
        from_actor_id: i64,
        to_actor_id: i64,
        item_id: Option<String>,
        quantity: u32,
        currency: Option<atelier_core::inventory::CurrencyWallet>,
    },
    RemoteUpsertCompendiumSnapshot {
        peer_id: String,
        snapshot: CompendiumSnapshot,
    },
    RemoteMutateSceneOverlay {
        peer_id: String,
        scene_id: i64,
        op: SceneOverlayOp,
    },
    RemoteSendPing {
        peer_id: String,
        nickname: String,
        color: String,
        scene_id: i64,
        x: f32,
        y: f32,
        pull_camera: bool,
    },
    RemoteGmAction {
        peer_id: String,
        nickname: String,
        action: Box<GmActionRequest>,
    },
    RemoteAssetUpload {
        peer_id: String,
        target: AssetUploadTarget,
        prepared: PreparedImage,
        reply: oneshot::Sender<AssetUploadAck>,
    },
    AssetUploadCompleted {
        ok: bool,
        message: String,
        asset_hash: Option<String>,
    },
    ClientConnected {
        snapshot: Box<CampaignSnapshot>,
        peers: Vec<PeerInfo>,
        active_assets: Vec<AssetRef>,
    },
    VersionMismatch {
        local_version: String,
        remote_version: String,
        peer_nickname: Option<String>,
        remote_is_host: bool,
    },
    ClientBroadcast(ServerBroadcast),
    AssetReady {
        hash: String,
        bytes: Vec<u8>,
    },
    Disconnected {
        reason: String,
    },
    Error(String),
}

pub type RepaintFn = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
enum EventSink {
    Direct(std_mpsc::Sender<NetEvent>),
    Tagged {
        tx: std_mpsc::Sender<(Option<u64>, NetEvent)>,
        client_gen: Option<u64>,
    },
}

impl EventSink {
    fn send(&self, ev: NetEvent) {
        match self {
            Self::Direct(tx) => {
                let _ = tx.send(ev);
            }
            Self::Tagged { tx, client_gen } => {
                let _ = tx.send((*client_gen, ev));
            }
        }
    }
}

impl From<std_mpsc::Sender<NetEvent>> for EventSink {
    fn from(tx: std_mpsc::Sender<NetEvent>) -> Self {
        Self::Direct(tx)
    }
}

pub struct NetBridge {
    runtime: tokio::runtime::Runtime,
    events_rx: std_mpsc::Receiver<(Option<u64>, NetEvent)>,
    events_tx: std_mpsc::Sender<(Option<u64>, NetEvent)>,
    repaint: RepaintFn,
    host_tx: Option<tokio_mpsc::UnboundedSender<HostCommand>>,
    client_tx: Option<tokio_mpsc::UnboundedSender<ClientCommand>>,
    client_task: Option<tokio::task::JoinHandle<()>>,
    client_gen: u64,
}

impl NetBridge {
    pub fn new(repaint: RepaintFn) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("failed to start tokio runtime: {e}"))?;
        let (events_tx, events_rx) = std_mpsc::channel();
        Ok(Self {
            runtime,
            events_rx,
            events_tx,
            repaint,
            host_tx: None,
            client_tx: None,
            client_task: None,
            client_gen: 0,
        })
    }

    pub fn is_hosting(&self) -> bool {
        self.host_tx.is_some()
    }

    pub fn is_client_connected(&self) -> bool {
        self.client_tx.is_some()
    }

    pub fn poll_events(&self) -> Vec<NetEvent> {
        let active_gen = self.client_gen;
        let mut out = Vec::new();
        while let Ok((client_gen, ev)) = self.events_rx.try_recv() {
            if client_gen.is_none_or(|g| g == active_gen) {
                out.push(ev);
            }
        }
        out
    }

    pub fn start_host(
        &mut self,
        host_secret_key: [u8; 32],
        initial_snapshot: CampaignSnapshot,
        initial_assets: Vec<(String, Vec<u8>)>,
        initial_co_gm_ids: HashSet<String>,
    ) {
        self.stop_all();
        let (cmd_tx, cmd_rx) = tokio_mpsc::unbounded_channel();
        self.host_tx = Some(cmd_tx);
        let events_tx = EventSink::Tagged {
            tx: self.events_tx.clone(),
            client_gen: None,
        };
        let repaint = self.repaint.clone();

        self.runtime.spawn(async move {
            if let Err(err) = run_host(
                host_secret_key,
                initial_snapshot,
                initial_assets,
                initial_co_gm_ids,
                cmd_rx,
                events_tx.clone(),
                repaint.clone(),
            )
            .await
            {
                events_tx.send(NetEvent::Error(format!("Host error: {err}")));
                events_tx.send(NetEvent::HostStopped);
                repaint();
            }
        });
    }

    pub fn send_host(&self, cmd: HostCommand) {
        if let Some(tx) = &self.host_tx {
            let _ = tx.send(cmd);
        }
    }

    pub fn stop_host(&mut self) {
        if let Some(tx) = self.host_tx.take() {
            let _ = tx.send(HostCommand::Stop);
        }
    }

    #[doc(hidden)]
    pub fn attach_mock_host_channel(&mut self) -> tokio_mpsc::UnboundedReceiver<HostCommand> {
        self.stop_all();
        let (tx, rx) = tokio_mpsc::unbounded_channel();
        self.host_tx = Some(tx);
        rx
    }

    #[doc(hidden)]
    pub fn push_host_event(&self, ev: NetEvent) {
        let _ = self.events_tx.send((None, ev));
        (self.repaint)();
    }

    pub fn join_lobby(
        &mut self,
        nickname: String,
        accent_color: String,
        secret_key: [u8; 32],
        raw_ticket: String,
        cache_dir: PathBuf,
    ) {
        let valid_nick = match validate_nickname(&nickname) {
            Ok(n) => n,
            Err(e) => {
                let _ = self.events_tx.send((None, NetEvent::Error(e.to_string())));
                (self.repaint)();
                return;
            }
        };
        let target = match parse_lobby_target(&raw_ticket) {
            Ok(t) => t,
            Err(e) => {
                let _ = self.events_tx.send((None, NetEvent::Error(e.to_string())));
                (self.repaint)();
                return;
            }
        };

        self.stop_all();
        self.client_gen = self.client_gen.wrapping_add(1);
        let (cmd_tx, cmd_rx) = tokio_mpsc::unbounded_channel();
        self.client_tx = Some(cmd_tx);
        let events_tx = EventSink::Tagged {
            tx: self.events_tx.clone(),
            client_gen: Some(self.client_gen),
        };
        let repaint = self.repaint.clone();

        let handle = self.runtime.spawn(async move {
            if let Err(err) = run_client(
                valid_nick,
                accent_color,
                secret_key,
                target,
                cache_dir,
                DEFAULT_CACHE_MAX_BYTES,
                cmd_rx,
                events_tx.clone(),
                repaint.clone(),
            )
            .await
            {
                events_tx.send(NetEvent::Disconnected { reason: err });
                repaint();
            }
        });
        self.client_task = Some(handle);
    }

    pub fn send_client(&self, cmd: ClientCommand) {
        if let Some(tx) = &self.client_tx {
            let _ = tx.send(cmd);
        }
    }

    pub fn leave_lobby(&mut self) {
        self.leave_lobby_inner(false);
    }

    pub fn stop_all(&mut self) {
        self.stop_host();
        self.leave_lobby_inner(false);
    }

    pub fn shutdown(&mut self) {
        self.stop_host();
        let wait_for_flush = tokio::runtime::Handle::try_current().is_err();
        self.leave_lobby_inner(wait_for_flush);
    }

    fn leave_lobby_inner(&mut self, wait_for_flush: bool) {
        // Bump generation first so any queued events from the cancelled/left session are ignored.
        self.client_gen = self.client_gen.wrapping_add(1);
        if let Some(tx) = self.client_tx.take() {
            let _ = tx.send(ClientCommand::Disconnect);
        }
        if let Some(handle) = self.client_task.take() {
            let abort_handle = handle.abort_handle();
            if wait_for_flush {
                self.runtime.block_on(async move {
                    if tokio::time::timeout(std::time::Duration::from_millis(300), handle)
                        .await
                        .is_err()
                    {
                        abort_handle.abort();
                    }
                });
            } else {
                self.runtime.spawn(async move {
                    if tokio::time::timeout(std::time::Duration::from_secs(2), handle)
                        .await
                        .is_err()
                    {
                        abort_handle.abort();
                    }
                });
            }
        }
    }
}

impl Drop for NetBridge {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct ConnectedPeer {
    info: PeerInfo,
    tx: tokio_mpsc::UnboundedSender<WireMessage>,
}

const PING_COOLDOWN: std::time::Duration = std::time::Duration::from_millis(300);

struct HostShared {
    snapshot: RwLock<CampaignSnapshot>,
    active_assets: RwLock<Vec<AssetRef>>,
    published_assets: RwLock<HashMap<String, AssetRef>>,
    co_gm_ids: RwLock<HashSet<String>>,
    draft_conflicts: RwLock<Vec<PendingDraftConflict>>,
    ping_last_seen: Mutex<HashMap<String, tokio::time::Instant>>,
    blobs: MemStore,
    peers: Mutex<HashMap<String, ConnectedPeer>>,
    events_tx: EventSink,
    repaint: RepaintFn,
}

impl HostShared {
    async fn publish_asset_blob(
        &self,
        asset_hash: String,
        data: Vec<u8>,
    ) -> Result<AssetRef, String> {
        let tag = self
            .blobs
            .add_slice(&data)
            .await
            .map_err(|e| format!("blob add error: {e}"))?;
        let asset_ref = AssetRef {
            asset_hash: asset_hash.clone(),
            blob_hash: tag.hash.to_string(),
        };
        self.published_assets
            .write()
            .await
            .insert(asset_hash, asset_ref.clone());
        Ok(asset_ref)
    }

    async fn refresh_active_assets(&self) -> Vec<AssetRef> {
        let needed_hashes = self.snapshot.read().await.active_scene_asset_hashes();
        let published = self.published_assets.read().await;
        let assets: Vec<AssetRef> = needed_hashes
            .into_iter()
            .filter_map(|h| published.get(&h).cloned())
            .collect();
        drop(published);
        *self.active_assets.write().await = assets.clone();
        assets
    }

    async fn is_co_gm(&self, peer_id: &str) -> bool {
        self.co_gm_ids.read().await.contains(peer_id)
    }

    async fn token_assets_for_snapshot(&self, snapshot: &CampaignSnapshot) -> Vec<AssetRef> {
        let published = self.published_assets.read().await;
        let mut seen = HashSet::new();
        let mut assets = Vec::new();
        for tok in &snapshot.tokens {
            if let Some(hash) = tok.image_asset_hash.as_deref() {
                if seen.insert(hash.to_string()) {
                    if let Some(asset_ref) = published.get(hash) {
                        assets.push(asset_ref.clone());
                    }
                }
            }
        }
        assets
    }

    async fn peer_list(&self) -> Vec<PeerInfo> {
        let mut list = vec![PeerInfo {
            id: String::from("gm"),
            nickname: String::from("GM (Host)"),
            is_gm: true,
            is_co_gm: false,
            accent_color: String::from("#d4a359"),
        }];
        let co_gms = self.co_gm_ids.read().await;
        let peers = self.peers.lock().await;
        for peer in peers.values() {
            let mut info = peer.info.clone();
            info.is_co_gm = co_gms.contains(&info.id);
            list.push(info);
        }
        list
    }

    async fn broadcast_all(&self, msg: WireMessage) {
        let peers = self.peers.lock().await;
        for peer in peers.values() {
            let _ = peer.tx.send(msg.clone());
        }
    }

    async fn broadcast_server_message(&self, broadcast: ServerBroadcast) {
        match broadcast {
            ServerBroadcast::ActorUpserted { actor } => {
                let snap = self.snapshot.read().await;
                let co_gms = self.co_gm_ids.read().await;
                let peers = self.peers.lock().await;
                let deleted_id = actor.id;
                let mut merged_actors = snap.actors.clone();
                if let Some(existing) = merged_actors.iter_mut().find(|a| a.id == actor.id) {
                    *existing = actor.clone();
                } else {
                    merged_actors.push(actor.clone());
                }
                let linked_tokens: Vec<atelier_core::campaign::TokenRecord> = snap
                    .tokens
                    .iter()
                    .filter(|t| t.actor_id == Some(actor.id))
                    .cloned()
                    .collect();
                for (peer_id, peer) in peers.iter() {
                    let is_co_gm = co_gms.contains(peer_id);
                    let msg = if is_co_gm
                        || atelier_core::campaign::actor_accessible_to(&actor, peer_id)
                    {
                        ServerBroadcast::ActorUpserted {
                            actor: actor.clone(),
                        }
                    } else {
                        // Hide unassigned or other players' characters from non-owners.
                        ServerBroadcast::ActorDeleted {
                            actor_id: deleted_id,
                        }
                    };
                    let _ = peer.tx.send(WireMessage::Broadcast(msg));
                    for tok in &linked_tokens {
                        if !is_co_gm
                            && !atelier_core::campaign::token_visible_to_player(
                                tok,
                                &snap.scenes,
                                &merged_actors,
                                peer_id,
                            )
                        {
                            let _ = peer.tx.send(WireMessage::Broadcast(
                                ServerBroadcast::TokenDeleted { token_id: tok.id },
                            ));
                            continue;
                        }
                        let mut peer_tok = tok.clone();
                        let viewer = if is_co_gm { None } else { Some(peer_id.as_str()) };
                        peer_tok.health_bar = atelier_core::campaign::compute_token_health_bar(
                            &peer_tok,
                            &merged_actors,
                            viewer,
                        );
                        let _ = peer.tx.send(WireMessage::Broadcast(
                            ServerBroadcast::TokenUpdated { token: peer_tok },
                        ));
                    }
                }
            }
            ServerBroadcast::TokenCreated { token } => {
                let snap = self.snapshot.read().await;
                let co_gms = self.co_gm_ids.read().await;
                let asset = match token.image_asset_hash.as_deref() {
                    Some(hash) => self.published_assets.read().await.get(hash).cloned(),
                    None => None,
                };
                let peers = self.peers.lock().await;
                for (peer_id, peer) in peers.iter() {
                    let is_co_gm = co_gms.contains(peer_id);
                    if !is_co_gm
                        && !atelier_core::campaign::token_visible_to_player(
                            &token,
                            &snap.scenes,
                            &snap.actors,
                            peer_id,
                        )
                    {
                        continue;
                    }
                    if let Some(asset_ref) = &asset {
                        let _ = peer.tx.send(WireMessage::Broadcast(
                            ServerBroadcast::AssetAvailable {
                                asset: asset_ref.clone(),
                            },
                        ));
                    }
                    let mut peer_tok = token.clone();
                    let viewer = if is_co_gm { None } else { Some(peer_id.as_str()) };
                    peer_tok.health_bar = atelier_core::campaign::compute_token_health_bar(
                        &peer_tok,
                        &snap.actors,
                        viewer,
                    );
                    let _ = peer.tx.send(WireMessage::Broadcast(
                        ServerBroadcast::TokenCreated { token: peer_tok },
                    ));
                }
            }
            ServerBroadcast::TokenUpdated { token } => {
                let snap = self.snapshot.read().await;
                let co_gms = self.co_gm_ids.read().await;
                let asset = match token.image_asset_hash.as_deref() {
                    Some(hash) => self.published_assets.read().await.get(hash).cloned(),
                    None => None,
                };
                let peers = self.peers.lock().await;
                for (peer_id, peer) in peers.iter() {
                    let is_co_gm = co_gms.contains(peer_id);
                    if !is_co_gm
                        && !atelier_core::campaign::token_visible_to_player(
                            &token,
                            &snap.scenes,
                            &snap.actors,
                            peer_id,
                        )
                    {
                        let _ = peer.tx.send(WireMessage::Broadcast(ServerBroadcast::TokenDeleted {
                            token_id: token.id,
                        }));
                        continue;
                    }
                    if let Some(asset_ref) = &asset {
                        let _ = peer.tx.send(WireMessage::Broadcast(
                            ServerBroadcast::AssetAvailable {
                                asset: asset_ref.clone(),
                            },
                        ));
                    }
                    let mut peer_tok = token.clone();
                    let viewer = if is_co_gm { None } else { Some(peer_id.as_str()) };
                    peer_tok.health_bar = atelier_core::campaign::compute_token_health_bar(
                        &peer_tok,
                        &snap.actors,
                        viewer,
                    );
                    let _ = peer.tx.send(WireMessage::Broadcast(
                        ServerBroadcast::TokenUpdated { token: peer_tok },
                    ));
                }
            }
            ServerBroadcast::TokenMoved { token_id, x, y } => {
                let snap = self.snapshot.read().await;
                let Some(base_tok) = snap.tokens.iter().find(|t| t.id == token_id) else {
                    return;
                };
                let mut moved_tok = base_tok.clone();
                moved_tok.x = x;
                moved_tok.y = y;
                let fog_enabled = snap
                    .scenes
                    .iter()
                    .find(|s| s.id == moved_tok.scene_id)
                    .is_some_and(|s| s.fog.enabled);
                let asset = if fog_enabled {
                    match moved_tok.image_asset_hash.as_deref() {
                        Some(hash) => self.published_assets.read().await.get(hash).cloned(),
                        None => None,
                    }
                } else {
                    None
                };
                let co_gms = self.co_gm_ids.read().await;
                let peers = self.peers.lock().await;
                for (peer_id, peer) in peers.iter() {
                    let is_co_gm = co_gms.contains(peer_id);
                    if is_co_gm {
                        let _ = peer.tx.send(WireMessage::Broadcast(ServerBroadcast::TokenMoved {
                            token_id,
                            x,
                            y,
                        }));
                    } else if fog_enabled {
                        if atelier_core::campaign::token_visible_to_player(
                            &moved_tok,
                            &snap.scenes,
                            &snap.actors,
                            peer_id,
                        ) {
                            if let Some(asset_ref) = &asset {
                                let _ = peer.tx.send(WireMessage::Broadcast(
                                    ServerBroadcast::AssetAvailable {
                                        asset: asset_ref.clone(),
                                    },
                                ));
                            }
                            let mut peer_tok = moved_tok.clone();
                            peer_tok.health_bar = atelier_core::campaign::compute_token_health_bar(
                                &peer_tok,
                                &snap.actors,
                                Some(peer_id.as_str()),
                            );
                            let _ = peer.tx.send(WireMessage::Broadcast(
                                ServerBroadcast::TokenUpdated { token: peer_tok },
                            ));
                        } else {
                            let _ = peer.tx.send(WireMessage::Broadcast(
                                ServerBroadcast::TokenDeleted { token_id },
                            ));
                        }
                    } else if moved_tok.visible_to_players {
                        let _ = peer.tx.send(WireMessage::Broadcast(ServerBroadcast::TokenMoved {
                            token_id,
                            x,
                            y,
                        }));
                    }
                }
            }
            ServerBroadcast::ChallengeQueueUpdated { queue } => {
                let snap = self.snapshot.read().await;
                let co_gms = self.co_gm_ids.read().await;
                let peers = self.peers.lock().await;
                for (peer_id, peer) in peers.iter() {
                    let visible: Vec<OppositionChallenge> = if co_gms.contains(peer_id) {
                        queue.clone()
                    } else {
                        queue
                            .iter()
                            .filter(|c| challenge_visible_to(c, &snap.actors, peer_id))
                            .cloned()
                            .collect()
                    };
                    let _ = peer.tx.send(WireMessage::Broadcast(
                        ServerBroadcast::ChallengeQueueUpdated { queue: visible },
                    ));
                }
            }
            ServerBroadcast::CampaignMetadataUpdated { metadata } => {
                {
                    let mut snap = self.snapshot.write().await;
                    snap.metadata = metadata.clone();
                }
                self.broadcast_all(WireMessage::Broadcast(
                    ServerBroadcast::CampaignMetadataUpdated { metadata },
                ))
                .await;
            }
            ServerBroadcast::RollFulfilled {
                target_peer_id,
                actor_id,
                request,
            } => {
                let peers = self.peers.lock().await;
                if let Some(peer) = peers.get(&target_peer_id) {
                    let _ = peer.tx.send(WireMessage::Broadcast(
                        ServerBroadcast::RollFulfilled {
                            target_peer_id,
                            actor_id,
                            request,
                        },
                    ));
                }
            }
            ServerBroadcast::CompendiumSnapshotUpserted { snapshot } => {
                {
                    let mut snap = self.snapshot.write().await;
                    if let Some(existing) = snap
                        .compendium_snapshots
                        .iter_mut()
                        .find(|s| s.id == snapshot.id)
                    {
                        *existing = snapshot.clone();
                    } else {
                        snap.compendium_snapshots.push(snapshot.clone());
                    }
                }
                self.broadcast_all(WireMessage::Broadcast(
                    ServerBroadcast::CompendiumSnapshotUpserted { snapshot },
                ))
                .await;
            }
            ServerBroadcast::CompendiumSnapshotDeleted { snapshot_id } => {
                {
                    let mut snap = self.snapshot.write().await;
                    snap.compendium_snapshots
                        .retain(|s| s.id != snapshot_id);
                }
                self.broadcast_all(WireMessage::Broadcast(
                    ServerBroadcast::CompendiumSnapshotDeleted { snapshot_id },
                ))
                .await;
            }
            ServerBroadcast::InitiativeUpdated { initiative } => {
                let (full_init, player_init) = {
                    let mut snap = self.snapshot.write().await;
                    snap.initiative = initiative.clone();
                    let sanitized = snap.initiative.sanitize_for_players_with_fog(
                        &snap.tokens,
                        &snap.scenes,
                        &snap.actors,
                        snap.active_scene().map(|s| s.id),
                    );
                    (initiative, sanitized)
                };
                let co_gms = self.co_gm_ids.read().await;
                let peers = self.peers.lock().await;
                for (peer_id, peer) in peers.iter() {
                    let payload = if co_gms.contains(peer_id) {
                        full_init.clone()
                    } else {
                        player_init.clone()
                    };
                    let _ = peer.tx.send(WireMessage::Broadcast(
                        ServerBroadcast::InitiativeUpdated {
                            initiative: payload,
                        },
                    ));
                }
            }
            ServerBroadcast::SceneOverlaysUpdated { scene_id, overlays } => {
                {
                    let mut snap = self.snapshot.write().await;
                    if let Some(sc) = snap.scenes.iter_mut().find(|s| s.id == scene_id) {
                        sc.overlays = overlays.clone();
                    }
                }
                self.broadcast_all(WireMessage::Broadcast(
                    ServerBroadcast::SceneOverlaysUpdated { scene_id, overlays },
                ))
                .await;
            }
            ServerBroadcast::Notification {
                target_peer_id,
                title,
                body,
            } => {
                let send_all = target_peer_id
                    .as_deref()
                    .is_none_or(|t| t == atelier_core::campaign::EVERYONE_OWNER_ID);
                let msg = WireMessage::Broadcast(ServerBroadcast::Notification {
                    target_peer_id: target_peer_id.clone(),
                    title,
                    body,
                });
                let peers = self.peers.lock().await;
                for (peer_id, peer) in peers.iter() {
                    if send_all || target_peer_id.as_deref() == Some(peer_id.as_str()) {
                        let _ = peer.tx.send(msg.clone());
                    }
                }
            }
            other => {
                self.broadcast_all(WireMessage::Broadcast(other)).await;
            }
        }
    }

    fn emit(&self, ev: NetEvent) {
        self.events_tx.send(ev);
        (self.repaint)();
    }

    async fn reconcile_fog_visibility(
        &self,
        old_snap: &CampaignSnapshot,
        new_snap: &CampaignSnapshot,
    ) {
        let any_fog = old_snap.scenes.iter().any(|s| s.fog.enabled)
            || new_snap.scenes.iter().any(|s| s.fog.enabled);
        if !any_fog {
            return;
        }
        let published = self.published_assets.read().await;
        let co_gms = self.co_gm_ids.read().await;
        let peers = self.peers.lock().await;
        let old_init = old_snap.initiative.sanitize_for_players_with_fog(
            &old_snap.tokens,
            &old_snap.scenes,
            &old_snap.actors,
            old_snap.active_scene().map(|s| s.id),
        );
        let new_init = new_snap.initiative.sanitize_for_players_with_fog(
            &new_snap.tokens,
            &new_snap.scenes,
            &new_snap.actors,
            new_snap.active_scene().map(|s| s.id),
        );
        let init_changed = old_init != new_init;
        for (peer_id, peer) in peers.iter() {
            if co_gms.contains(peer_id) {
                continue;
            }
            for tok in &new_snap.tokens {
                let Some(old_tok) = old_snap.tokens.iter().find(|t| t.id == tok.id) else {
                    continue;
                };
                if !old_tok.visible_to_players || !tok.visible_to_players {
                    continue;
                }
                let was_vis = atelier_core::campaign::token_visible_to_player(
                    old_tok,
                    &old_snap.scenes,
                    &old_snap.actors,
                    peer_id,
                );
                let now_vis = atelier_core::campaign::token_visible_to_player(
                    tok,
                    &new_snap.scenes,
                    &new_snap.actors,
                    peer_id,
                );
                if !was_vis && now_vis {
                    if let Some(hash) = tok.image_asset_hash.as_deref() {
                        if let Some(asset_ref) = published.get(hash) {
                            let _ = peer.tx.send(WireMessage::Broadcast(
                                ServerBroadcast::AssetAvailable {
                                    asset: asset_ref.clone(),
                                },
                            ));
                        }
                    }
                    let mut peer_tok = tok.clone();
                    peer_tok.health_bar = atelier_core::campaign::compute_token_health_bar(
                        &peer_tok,
                        &new_snap.actors,
                        Some(peer_id.as_str()),
                    );
                    let _ = peer.tx.send(WireMessage::Broadcast(
                        ServerBroadcast::TokenUpdated { token: peer_tok },
                    ));
                } else if was_vis && !now_vis {
                    let _ = peer.tx.send(WireMessage::Broadcast(ServerBroadcast::TokenDeleted {
                        token_id: tok.id,
                    }));
                }
            }
            if init_changed {
                let _ = peer.tx.send(WireMessage::Broadcast(
                    ServerBroadcast::InitiativeUpdated {
                        initiative: new_init.clone(),
                    },
                ));
            }
        }
    }

    async fn is_actor_owner(&self, actor_id: i64, peer_id: &str) -> bool {
        let snap = self.snapshot.read().await;
        snap.actors
            .iter()
            .any(|a| a.id == actor_id && atelier_core::campaign::actor_accessible_to(a, peer_id))
    }

    async fn is_strict_actor_owner(&self, actor_id: i64, peer_id: &str) -> bool {
        let snap = self.snapshot.read().await;
        snap.actors
            .iter()
            .any(|a| a.id == actor_id && a.owner_peer_id.as_deref() == Some(peer_id))
    }

    async fn validate_system_compatibility(
        &self,
        req_system_id: Option<&str>,
        req_edition: Option<&str>,
    ) -> Result<(), String> {
        let snap = self.snapshot.read().await;
        let campaign_system = snap.metadata.system_id.as_str();
        let campaign_edition = snap.system_config.as_ref().and_then(|cfg| {
            atelier_core::character_vault::extract_manifest_edition(&cfg.manifest_json)
        });
        if let Some(sys) = req_system_id {
            atelier_core::character_vault::check_system_edition_compatibility(
                sys,
                req_edition,
                campaign_system,
                campaign_edition.as_deref(),
            )
            .map_err(|e| e.to_string())
        } else if let Some(ed) = req_edition {
            atelier_core::character_vault::check_system_edition_compatibility(
                campaign_system,
                Some(ed),
                campaign_system,
                campaign_edition.as_deref(),
            )
            .map_err(|e| e.to_string())
        } else {
            Ok(())
        }
    }
}

fn challenge_visible_to(
    challenge: &OppositionChallenge,
    actors: &[ActorRecord],
    peer_id: &str,
) -> bool {
    if challenge.target_is_gm {
        return false;
    }
    match challenge.target_actor_id {
        None => true,
        Some(actor_id) => actors
            .iter()
            .any(|a| a.id == actor_id && atelier_core::campaign::actor_accessible_to(a, peer_id)),
    }
}

fn snapshot_for_peer(snap: &CampaignSnapshot, peer_id: &str, is_co_gm: bool) -> CampaignSnapshot {
    let mut filtered = snap.clone();
    filtered.public_targets = atelier_core::campaign::compute_public_targets(snap);
    if is_co_gm {
        for token in &mut filtered.tokens {
            token.health_bar =
                atelier_core::campaign::compute_token_health_bar(token, &snap.actors, None);
        }
        return filtered;
    }
    filtered.tokens.retain(|t| {
        atelier_core::campaign::token_visible_to_player(t, &snap.scenes, &snap.actors, peer_id)
    });
    for token in &mut filtered.tokens {
        token.health_bar =
            atelier_core::campaign::compute_token_health_bar(token, &snap.actors, Some(peer_id));
    }
    filtered
        .actors
        .retain(|a| atelier_core::campaign::actor_accessible_to(a, peer_id));
    filtered.opposition_queue.retain(|c| challenge_visible_to(c, &filtered.actors, peer_id));
    filtered.initiative = snap.initiative.sanitize_for_players_with_fog(
        &snap.tokens,
        &snap.scenes,
        &snap.actors,
        snap.active_scene().map(|s| s.id),
    );
    filtered
}

#[derive(Clone)]
struct AtelierProtocol {
    shared: Arc<HostShared>,
}

impl std::fmt::Debug for AtelierProtocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AtelierProtocol").finish()
    }
}

impl ProtocolHandler for AtelierProtocol {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        let peer_id = connection.remote_id().to_string();
        let (mut send, mut recv) = connection.accept_bi().await?;

        let (hello_nick, accent_color, client_version) = match read_frame(&mut recv).await {
            Ok(Some(WireMessage::Hello {
                nickname,
                accent_color,
                client_version,
            })) => (
                nickname,
                accent_color.trim().to_string(),
                client_version.trim().to_string(),
            ),
            _ => {
                return Err(AcceptError::from_err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "expected Hello handshake",
                )));
            }
        };

        let Ok(clean_nick) = validate_nickname(&hello_nick) else {
            return Err(AcceptError::from_err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "blank nickname",
            )));
        };

        let (peer_tx, mut peer_rx) = tokio_mpsc::unbounded_channel::<WireMessage>();
        let is_co_gm = self.shared.is_co_gm(&peer_id).await;
        let info = PeerInfo {
            id: peer_id.clone(),
            nickname: clean_nick.clone(),
            is_gm: false,
            is_co_gm,
            accent_color,
        };

        {
            let mut peers = self.shared.peers.lock().await;
            peers.insert(
                peer_id.clone(),
                ConnectedPeer {
                    info: info.clone(),
                    tx: peer_tx.clone(),
                },
            );
        }

        let snapshot = snapshot_for_peer(&*self.shared.snapshot.read().await, &peer_id, is_co_gm);
        let active_assets = self.shared.active_assets.read().await.clone();
        let token_assets = self.shared.token_assets_for_snapshot(&snapshot).await;
        let peers_snapshot = self.shared.peer_list().await;

        let host_version = env!("CARGO_PKG_VERSION").to_string();
        if !client_version.is_empty() && client_version != host_version {
            self.shared.events_tx.send(NetEvent::VersionMismatch {
                local_version: host_version.clone(),
                remote_version: client_version,
                peer_nickname: Some(clean_nick.clone()),
                remote_is_host: false,
            });
            (self.shared.repaint)();
        }

        let _ = peer_tx.send(WireMessage::Welcome {
            snapshot: Box::new(snapshot),
            peers: peers_snapshot.clone(),
            active_assets,
            token_assets,
            host_version,
        });
        if is_co_gm {
            let conflicts = self.shared.draft_conflicts.read().await.clone();
            if !conflicts.is_empty() {
                let _ = peer_tx.send(WireMessage::Broadcast(
                    ServerBroadcast::DraftConflictsUpdated { conflicts },
                ));
            }
        }

        self.shared
            .broadcast_all(WireMessage::Broadcast(ServerBroadcast::PeerListUpdated {
                peers: peers_snapshot.clone(),
            }))
            .await;
        self.shared.emit(NetEvent::PeerListUpdated {
            peers: peers_snapshot,
        });

        let writer_task = tokio::spawn(async move {
            while let Some(msg) = peer_rx.recv().await {
                if write_frame(&mut send, &msg).await.is_err() {
                    break;
                }
            }
    let _ = send.finish();
        });

        let upload_conn = connection.clone();
        let upload_shared = self.shared.clone();
        let upload_peer_id = peer_id.clone();
        let upload_task = tokio::spawn(async move {
            while let Ok((u_send, u_recv)) = upload_conn.accept_bi().await {
                let shared = upload_shared.clone();
                let pid = upload_peer_id.clone();
                tokio::spawn(async move {
                    handle_peer_asset_upload_stream(shared, pid, u_send, u_recv).await;
                });
            }
        });

        loop {
            match read_frame(&mut recv).await {
                Ok(Some(WireMessage::Request(req))) => match req {
                    ClientRequest::MoveToken { token_id, x, y } => {
                        let is_co_gm = self.shared.is_co_gm(&peer_id).await;
                        let visible = self
                            .shared
                            .snapshot
                            .read()
                            .await
                            .tokens
                            .iter()
                            .find(|t| t.id == token_id)
                            .is_some_and(|t| t.visible_to_players);
                        if visible || is_co_gm {
                            self.shared.emit(NetEvent::RemoteMoveToken {
                                peer_id: peer_id.clone(),
                                token_id,
                                x,
                                y,
                            });
                        } else {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("token is not visible"),
                            }));
                        }
                    }
                    ClientRequest::RollDice { expression } => {
                        self.shared.emit(NetEvent::RemoteRollDice {
                            peer_id: peer_id.clone(),
                            nickname: clean_nick.clone(),
                            expression,
                        });
                    }
                    ClientRequest::SubmitExternalRoll {
                        event_id,
                        actor_id,
                        actor_name,
                        summary,
                        source,
                    } => {
                        let event_id = event_id.trim();
                        let actor_name = actor_name.trim();
                        let summary = summary.trim();
                        let source = source.trim();
                        let valid_fields = (1..=128).contains(&event_id.len())
                            && (1..=128).contains(&actor_name.len())
                            && (1..=1024).contains(&summary.len())
                            && (1..=64).contains(&source.len());
                        if !valid_fields {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("invalid external roll payload"),
                            }));
                        } else if let Some(aid) = actor_id {
                            if self.shared.is_actor_owner(aid, &peer_id).await {
                                self.shared.emit(NetEvent::RemoteSubmitExternalRoll {
                                    peer_id: peer_id.clone(),
                                    nickname: clean_nick.clone(),
                                    event_id: event_id.to_string(),
                                    actor_id: Some(aid),
                                    actor_name: actor_name.to_string(),
                                    summary: summary.to_string(),
                                    source: source.to_string(),
                                });
                            } else {
                                let _ =
                                    peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                        reason: String::from("you do not own this character"),
                                    }));
                            }
                        } else {
                            self.shared.emit(NetEvent::RemoteSubmitExternalRoll {
                                peer_id: peer_id.clone(),
                                nickname: clean_nick.clone(),
                                event_id: event_id.to_string(),
                                actor_id: None,
                                actor_name: actor_name.to_string(),
                                summary: summary.to_string(),
                                source: source.to_string(),
                            });
                        }
                    }
                    ClientRequest::CreateActor {
                        name,
                        sheet_json,
                        system_id,
                        edition,
                        from_vault,
                    } => {
                        if name.trim().is_empty() {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("character name must not be blank"),
                            }));
                        } else if let Err(reason) = self
                            .shared
                            .validate_system_compatibility(system_id.as_deref(), edition.as_deref())
                            .await
                        {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason,
                            }));
                        } else {
                            self.shared.emit(NetEvent::RemoteCreateActor {
                                peer_id: peer_id.clone(),
                                name,
                                sheet_json,
                                from_vault,
                            });
                        }
                    }
                    ClientRequest::SetActorVaultLinked { actor_id, linked } => {
                        if self.shared.is_strict_actor_owner(actor_id, &peer_id).await {
                            self.shared.emit(NetEvent::RemoteSetActorVaultLinked {
                                peer_id: peer_id.clone(),
                                actor_id,
                                linked,
                            });
                        } else {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from(
                                    "only strict actor owners can change vault link state",
                                ),
                            }));
                        }
                    }
                    ClientRequest::UpdateActorSheet {
                        actor_id,
                        name,
                        sheet_json,
                    } => {
                        if self.shared.is_co_gm(&peer_id).await
                            || self.shared.is_actor_owner(actor_id, &peer_id).await
                        {
                            self.shared.emit(NetEvent::RemoteUpdateActorSheet {
                                peer_id: peer_id.clone(),
                                actor_id,
                                name,
                                sheet_json,
                            });
                        } else {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("you do not own this character"),
                            }));
                        }
                    }
                    ClientRequest::SubmitActorDraft {
                        actor_id,
                        base_rev,
                        base_name,
                        base_sheet_json,
                        draft_name,
                        draft_sheet_json,
                        system_id,
                        edition,
                    } => {
                        if draft_name.trim().is_empty() {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("character name must not be blank"),
                            }));
                        } else if !self.shared.is_strict_actor_owner(actor_id, &peer_id).await {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("you do not own this character"),
                            }));
                        } else if let Err(reason) = self
                            .shared
                            .validate_system_compatibility(system_id.as_deref(), edition.as_deref())
                            .await
                        {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason,
                            }));
                        } else {
                            self.shared.emit(NetEvent::RemoteSubmitActorDraft {
                                peer_id: peer_id.clone(),
                                nickname: clean_nick.clone(),
                                actor_id,
                                base_rev,
                                base_name,
                                base_sheet_json,
                                draft_name,
                                draft_sheet_json,
                            });
                        }
                    }
                    ClientRequest::RollActorCheck {
                        actor_id,
                        action_label,
                        expression,
                        action_id,
                        challenge_id,
                        push_as_contest,
                        contest_target_actor_id,
                    } => {
                        if self.shared.is_co_gm(&peer_id).await
                            || self.shared.is_actor_owner(actor_id, &peer_id).await
                        {
                            self.shared.emit(NetEvent::RemoteRollActorCheck {
                                peer_id: peer_id.clone(),
                                actor_id,
                                action_label,
                                expression,
                                action_id,
                                challenge_id,
                                push_as_contest,
                                contest_target_actor_id,
                            });
                        } else {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("you do not own this character"),
                            }));
                        }
                    }
                    ClientRequest::ExecuteActorAction {
                        actor_id,
                        action,
                        target_actor_ids,
                        roll_mode_id,
                        preferred_slot_level,
                        preferred_slot_is_pact,
                    } => {
                        if self.shared.is_co_gm(&peer_id).await
                            || self.shared.is_actor_owner(actor_id, &peer_id).await
                        {
                            self.shared.emit(NetEvent::RemoteExecuteActorAction {
                                peer_id: peer_id.clone(),
                                actor_id,
                                action,
                                target_actor_ids,
                                roll_mode_id,
                                preferred_slot_level,
                                preferred_slot_is_pact,
                            });
                        } else {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("you do not own this character"),
                            }));
                        }
                    }
                    ClientRequest::RollActorInitiative {
                        actor_id,
                        roll_mode_id,
                    } => {
                        if self.shared.is_co_gm(&peer_id).await
                            || self.shared.is_actor_owner(actor_id, &peer_id).await
                        {
                            self.shared.emit(NetEvent::RemoteRollActorInitiative {
                                peer_id: peer_id.clone(),
                                actor_id,
                                roll_mode_id,
                            });
                        } else {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("you do not own this character"),
                            }));
                        }
                    }
                    ClientRequest::EndActorTurn { actor_id } => {
                        let is_co_gm = self.shared.is_co_gm(&peer_id).await;
                        if !is_co_gm && !self.shared.is_actor_owner(actor_id, &peer_id).await {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("you do not own this character"),
                            }));
                        } else {
                            let is_active_turn = is_co_gm
                                || self
                                    .shared
                                    .snapshot
                                    .read()
                                    .await
                                    .initiative
                                    .active_entry()
                                    .is_some_and(|e| e.actor_id == Some(actor_id));
                            if is_active_turn {
                                self.shared.emit(NetEvent::RemoteEndActorTurn {
                                    peer_id: peer_id.clone(),
                                    actor_id,
                                });
                            } else {
                                let _ = peer_tx.send(WireMessage::Broadcast(
                                    ServerBroadcast::Rejected {
                                        reason: String::from("it is not this character's turn"),
                                    },
                                ));
                            }
                        }
                    }
                    ClientRequest::TransferInventory {
                        from_actor_id,
                        to_actor_id,
                        item_id,
                        quantity,
                        currency,
                    } => {
                        if !self.shared.is_co_gm(&peer_id).await
                            && !self.shared.is_actor_owner(from_actor_id, &peer_id).await
                        {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("you do not own the source character"),
                            }));
                        } else if from_actor_id == to_actor_id {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("cannot transfer to the same character"),
                            }));
                        } else {
                            self.shared.emit(NetEvent::RemoteTransferInventory {
                                peer_id: peer_id.clone(),
                                from_actor_id,
                                to_actor_id,
                                item_id,
                                quantity,
                                currency,
                            });
                        }
                    }
                    ClientRequest::UpsertCompendiumSnapshot { snapshot } => {
                        if snapshot.id.trim().is_empty() || snapshot.name.trim().is_empty() {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from(
                                    "compendium snapshot id and name must not be blank",
                                ),
                            }));
                        } else {
                            self.shared.emit(NetEvent::RemoteUpsertCompendiumSnapshot {
                                peer_id: peer_id.clone(),
                                snapshot,
                            });
                        }
                    }
                    ClientRequest::MutateSceneOverlay { scene_id, op } => {
                        let scene_exists = self
                            .shared
                            .snapshot
                            .read()
                            .await
                            .scenes
                            .iter()
                            .any(|s| s.id == scene_id);
                        if !scene_exists {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("overlay target scene does not exist"),
                            }));
                        } else {
                            self.shared.emit(NetEvent::RemoteMutateSceneOverlay {
                                peer_id: peer_id.clone(),
                                scene_id,
                                op,
                            });
                        }
                    }
                    ClientRequest::SendPing {
                        scene_id,
                        x,
                        y,
                        pull_camera,
                    } => {
                        if !x.is_finite() || !y.is_finite() {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("invalid ping coordinates"),
                            }));
                            continue;
                        }
                        let is_active = self
                            .shared
                            .snapshot
                            .read()
                            .await
                            .active_scene_id
                            == Some(scene_id);
                        if !is_active {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("ping scene is not active"),
                            }));
                            continue;
                        }
                        if pull_camera && !self.shared.is_co_gm(&peer_id).await {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("only GM or Co-GM can pull cameras"),
                            }));
                            continue;
                        }
                        let now = tokio::time::Instant::now();
                        let allowed = {
                            let mut seen = self.shared.ping_last_seen.lock().await;
                            match seen.get(&peer_id) {
                                Some(last) if now.duration_since(*last) < PING_COOLDOWN => false,
                                _ => {
                                    seen.insert(peer_id.clone(), now);
                                    true
                                }
                            }
                        };
                        if allowed {
                            self.shared.emit(NetEvent::RemoteSendPing {
                                peer_id: peer_id.clone(),
                                nickname: clean_nick.clone(),
                                color: info.accent_color.clone(),
                                scene_id,
                                x,
                                y,
                                pull_camera,
                            });
                        }
                    }
                    ClientRequest::GmAction(action) => {
                        if self.shared.is_co_gm(&peer_id).await {
                            self.shared.emit(NetEvent::RemoteGmAction {
                                peer_id: peer_id.clone(),
                                nickname: clean_nick.clone(),
                                action,
                            });
                        } else {
                            let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                                reason: String::from("Co-GM permission required"),
                            }));
                        }
                    }
                },
                Ok(Some(_)) => {
                    let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::Rejected {
                        reason: String::from("unauthorized administrative message"),
                    }));
                }
                Ok(None) | Err(_) => break,
            }
        }

        upload_task.abort();
        writer_task.abort();
        {
            let mut peers = self.shared.peers.lock().await;
            peers.remove(&peer_id);
        }
        self.shared.ping_last_seen.lock().await.remove(&peer_id);
        let peers_after = self.shared.peer_list().await;
        self.shared
            .broadcast_all(WireMessage::Broadcast(ServerBroadcast::PeerListUpdated {
                peers: peers_after.clone(),
            }))
            .await;
        self.shared.emit(NetEvent::PeerListUpdated {
            peers: peers_after,
        });

        Ok(())
    }
}

async fn handle_peer_asset_upload_stream(
    shared: Arc<HostShared>,
    peer_id: String,
    mut send: iroh::endpoint::SendStream,
    mut recv: iroh::endpoint::RecvStream,
) {
    let header: AssetUploadHeader =
        match read_json_prefixed(&mut recv, MAX_UPLOAD_HEADER_BYTES).await {
            Ok(Some(h)) => h,
            Ok(None) => return,
            Err(err) => {
                let _ = write_json_prefixed(
                    &mut send,
                    &AssetUploadAck {
                        ok: false,
                        message: format!("invalid upload header: {err}"),
                        asset_hash: None,
                    },
                    MAX_UPLOAD_HEADER_BYTES,
                )
                .await;
    let _ = send.finish();
                return;
            }
        };

    // Gate unauthorized uploads before reading payload bytes.
    if !shared.is_co_gm(&peer_id).await {
        let _ = write_json_prefixed(
            &mut send,
            &AssetUploadAck {
                ok: false,
                message: String::from("Co-GM permission required"),
                asset_hash: None,
            },
            MAX_UPLOAD_HEADER_BYTES,
        )
        .await;
    let _ = send.finish();
        return;
    }

    let max_bytes = match &header.target {
        AssetUploadTarget::MapLibrary { .. } => MAX_MAP_UPLOAD_BYTES,
        AssetUploadTarget::TokenPortrait { .. } => MAX_TOKEN_UPLOAD_BYTES,
    };
    if header.byte_len == 0 || header.byte_len > max_bytes as u64 {
        let _ = write_json_prefixed(
            &mut send,
            &AssetUploadAck {
                ok: false,
                message: format!(
                    "upload size {} bytes exceeds limit ({} bytes)",
                    header.byte_len, max_bytes
                ),
                asset_hash: None,
            },
            MAX_UPLOAD_HEADER_BYTES,
        )
        .await;
    let _ = send.finish();
        return;
    }

    let mut bytes = vec![0u8; header.byte_len as usize];
    if let Err(err) = recv.read_exact(&mut bytes).await {
        let _ = write_json_prefixed(
            &mut send,
            &AssetUploadAck {
                ok: false,
                message: format!("failed to read upload payload: {err}"),
                asset_hash: None,
            },
            MAX_UPLOAD_HEADER_BYTES,
        )
        .await;
    let _ = send.finish();
        return;
    }

    // Re-check authorization in case the peer was revoked mid-transfer.
    if !shared.is_co_gm(&peer_id).await {
        let _ = write_json_prefixed(
            &mut send,
            &AssetUploadAck {
                ok: false,
                message: String::from("Co-GM permission required"),
                asset_hash: None,
            },
            MAX_UPLOAD_HEADER_BYTES,
        )
        .await;
    let _ = send.finish();
        return;
    }

    let actual_blake3 = blake3::hash(&bytes).to_hex().to_string();
    if actual_blake3 != header.expected_blake3.trim().to_ascii_lowercase() {
        let _ = write_json_prefixed(
            &mut send,
            &AssetUploadAck {
                ok: false,
                message: String::from("upload integrity check failed (BLAKE3 mismatch)"),
                asset_hash: None,
            },
            MAX_UPLOAD_HEADER_BYTES,
        )
        .await;
    let _ = send.finish();
        return;
    }

    let is_map = matches!(header.target, AssetUploadTarget::MapLibrary { .. });
    let prepared_res = tokio::task::spawn_blocking(move || {
        if is_map {
            prepare_map_image(&bytes)
        } else {
            prepare_token_image(&bytes)
        }
    })
    .await;

    let prepared = match prepared_res {
        Ok(Ok(img)) => img,
        Ok(Err(err)) => {
            let _ = write_json_prefixed(
                &mut send,
                &AssetUploadAck {
                    ok: false,
                    message: format!("invalid image upload: {err}"),
                    asset_hash: None,
                },
                MAX_UPLOAD_HEADER_BYTES,
            )
            .await;
    let _ = send.finish();
            return;
        }
        Err(err) => {
            let _ = write_json_prefixed(
                &mut send,
                &AssetUploadAck {
                    ok: false,
                    message: format!("image processing task failed: {err}"),
                    asset_hash: None,
                },
                MAX_UPLOAD_HEADER_BYTES,
            )
            .await;
    let _ = send.finish();
            return;
        }
    };

    let (reply_tx, reply_rx) = oneshot::channel();
    shared.emit(NetEvent::RemoteAssetUpload {
        peer_id,
        target: header.target,
        prepared,
        reply: reply_tx,
    });

    let ack = match tokio::time::timeout(std::time::Duration::from_secs(30), reply_rx).await {
        Ok(Ok(ack)) => ack,
        Ok(Err(_)) => AssetUploadAck {
            ok: false,
            message: String::from("host closed before acknowledging upload"),
            asset_hash: None,
        },
        Err(_) => AssetUploadAck {
            ok: false,
            message: String::from("upload acknowledgement timed out"),
            asset_hash: None,
        },
    };
    let _ = write_json_prefixed(&mut send, &ack, MAX_UPLOAD_HEADER_BYTES).await;
    let _ = send.finish();
}

pub struct HostSessionHandle {
    pub ticket: String,
    router: Router,
    shared: Arc<HostShared>,
}

#[cfg(test)]
async fn bind_host_with_preset(
    host_secret_key: [u8; 32],
    initial_snapshot: CampaignSnapshot,
    initial_assets: Vec<(String, Vec<u8>)>,
    events_tx: impl Into<EventSink>,
    repaint: RepaintFn,
    use_n0: bool,
) -> Result<(HostSessionHandle, EndpointAddr), String> {
    bind_host_with_preset_and_co_gms(
        host_secret_key,
        initial_snapshot,
        initial_assets,
        HashSet::new(),
        events_tx,
        repaint,
        use_n0,
    )
    .await
}

async fn bind_host_with_preset_and_co_gms(
    host_secret_key: [u8; 32],
    initial_snapshot: CampaignSnapshot,
    initial_assets: Vec<(String, Vec<u8>)>,
    initial_co_gm_ids: HashSet<String>,
    events_tx: impl Into<EventSink>,
    repaint: RepaintFn,
    use_n0: bool,
) -> Result<(HostSessionHandle, EndpointAddr), String> {
    let events_tx = events_tx.into();
    let secret = SecretKey::from_bytes(&host_secret_key);
    let endpoint = if use_n0 {
        Endpoint::builder(presets::N0)
            .secret_key(secret)
            .bind()
            .await
            .map_err(|e| format!("bind endpoint: {e}"))?
    } else {
        Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .bind_addr(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
            .map_err(|e| format!("configure minimal loopback addr: {e}"))?
            .secret_key(secret)
            .bind()
            .await
            .map_err(|e| format!("bind minimal endpoint: {e}"))?
    };

    if use_n0 {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), endpoint.online()).await;
    }

    let blobs = MemStore::new();
    let shared = Arc::new(HostShared {
        snapshot: RwLock::new(initial_snapshot),
        active_assets: RwLock::new(Vec::new()),
        published_assets: RwLock::new(HashMap::new()),
        co_gm_ids: RwLock::new(initial_co_gm_ids),
        draft_conflicts: RwLock::new(Vec::new()),
        ping_last_seen: Mutex::new(HashMap::new()),
        blobs: blobs.clone(),
        peers: Mutex::new(HashMap::new()),
        events_tx,
        repaint,
    });

    for (asset_hash, data) in initial_assets {
        shared.publish_asset_blob(asset_hash, data).await?;
    }
    shared.refresh_active_assets().await;

    let blobs_proto = BlobsProtocol::new(&blobs, None);
    let atelier_proto = AtelierProtocol {
        shared: shared.clone(),
    };

    let router = Router::builder(endpoint.clone())
        .accept(ALPN_PROTOCOL, atelier_proto)
        .accept(iroh_blobs::ALPN, blobs_proto)
        .spawn();

    let addr = endpoint.addr();
    let ticket = endpoint.id().to_string();

    Ok((
        HostSessionHandle {
            ticket,
            router,
            shared,
        },
        addr,
    ))
}

async fn apply_set_co_gm(shared: &Arc<HostShared>, peer_id: String, is_co_gm: bool) {
    {
        let mut co_gms = shared.co_gm_ids.write().await;
        if is_co_gm {
            co_gms.insert(peer_id.clone());
        } else {
            co_gms.remove(&peer_id);
        }
    }
    let peer_tx_opt = {
        let mut peers = shared.peers.lock().await;
        if let Some(peer) = peers.get_mut(&peer_id) {
            peer.info.is_co_gm = is_co_gm;
            Some(peer.tx.clone())
        } else {
            None
        }
    };
    let peers_snapshot = shared.peer_list().await;
    shared
        .broadcast_all(WireMessage::Broadcast(ServerBroadcast::PeerListUpdated {
            peers: peers_snapshot.clone(),
        }))
        .await;
    shared.emit(NetEvent::PeerListUpdated {
        peers: peers_snapshot,
    });
    if let Some(peer_tx) = peer_tx_opt {
        let snapshot = snapshot_for_peer(&*shared.snapshot.read().await, &peer_id, is_co_gm);
        let active_assets = shared.active_assets.read().await.clone();
        let token_assets = shared.token_assets_for_snapshot(&snapshot).await;
        let _ = peer_tx.send(WireMessage::Broadcast(ServerBroadcast::SnapshotReplaced {
            snapshot: Box::new(snapshot),
            active_assets,
            token_assets,
            role_is_co_gm: is_co_gm,
        }));
        let conflicts = if is_co_gm {
            shared.draft_conflicts.read().await.clone()
        } else {
            Vec::new()
        };
        let _ = peer_tx.send(WireMessage::Broadcast(
            ServerBroadcast::DraftConflictsUpdated { conflicts },
        ));
    }
}

async fn run_host(
    host_secret_key: [u8; 32],
    initial_snapshot: CampaignSnapshot,
    initial_assets: Vec<(String, Vec<u8>)>,
    initial_co_gm_ids: HashSet<String>,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<HostCommand>,
    events_tx: EventSink,
    repaint: RepaintFn,
) -> Result<(), String> {
    let (handle, _) = bind_host_with_preset_and_co_gms(
        host_secret_key,
        initial_snapshot,
        initial_assets,
        initial_co_gm_ids,
        events_tx.clone(),
        repaint.clone(),
        true,
    )
    .await?;

    events_tx.send(NetEvent::HostStarted {
        ticket: handle.ticket.clone(),
    });
    events_tx.send(NetEvent::PeerListUpdated {
        peers: handle.shared.peer_list().await,
    });
    repaint();

    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            HostCommand::UpdateSnapshot(snap) => {
                let new_targets = atelier_core::campaign::compute_public_targets(&snap);
                let (old_snap, new_snap, targets_changed) = {
                    let mut guard = handle.shared.snapshot.write().await;
                    let old_targets = atelier_core::campaign::compute_public_targets(&guard);
                    let old_snap = guard.clone();
                    let next_snap = (*snap).clone();
                    *guard = *snap;
                    (old_snap, next_snap, old_targets != new_targets)
                };
                if targets_changed {
                    handle
                        .shared
                        .broadcast_all(WireMessage::Broadcast(
                            ServerBroadcast::PublicTargetsUpdated {
                                targets: new_targets,
                            },
                        ))
                        .await;
                }
                handle
                    .shared
                    .reconcile_fog_visibility(&old_snap, &new_snap)
                    .await;
            }
            HostCommand::PublishAsset { asset_hash, data } => {
                if let Err(err) = handle.shared.publish_asset_blob(asset_hash, data).await {
                    handle.shared.emit(NetEvent::Error(err));
                }
            }
            HostCommand::SyncActiveScene { scene, new_assets } => {
                let mut publish_err = None;
                for (asset_hash, data) in new_assets {
                    if let Err(err) = handle.shared.publish_asset_blob(asset_hash, data).await {
                        publish_err = Some(err);
                        break;
                    }
                }
                if let Some(err) = publish_err {
                    handle.shared.emit(NetEvent::Error(err));
                } else {
                    let (old_snap, new_snap, targets_update) = {
                        let mut snap = handle.shared.snapshot.write().await;
                        let old_snap = snap.clone();
                        let old_targets = atelier_core::campaign::compute_public_targets(&snap);
                        upsert_active_scene(&mut snap, scene.clone());
                        let new_targets = atelier_core::campaign::compute_public_targets(&snap);
                        (old_snap, snap.clone(), (old_targets != new_targets).then_some(new_targets))
                    };
                    let active_assets = handle.shared.refresh_active_assets().await;
                    handle
                        .shared
                        .broadcast_all(WireMessage::Broadcast(ServerBroadcast::SceneUpdated {
                            scene,
                            active_assets,
                        }))
                        .await;
                    if let Some(targets) = targets_update {
                        handle
                            .shared
                            .broadcast_all(WireMessage::Broadcast(
                                ServerBroadcast::PublicTargetsUpdated { targets },
                            ))
                            .await;
                    }
                    handle
                        .shared
                        .reconcile_fog_visibility(&old_snap, &new_snap)
                        .await;
                }
            }
            HostCommand::PublishMap { map, data } => {
                let asset = if let Some(bytes) = data {
                    match handle
                        .shared
                        .publish_asset_blob(map.asset_hash.clone(), bytes)
                        .await
                    {
                        Ok(asset_ref) => Some(asset_ref),
                        Err(err) => {
                            handle.shared.emit(NetEvent::Error(err));
                            None
                        }
                    }
                } else {
                    handle
                        .shared
                        .published_assets
                        .read()
                        .await
                        .get(&map.asset_hash)
                        .cloned()
                };
                {
                    let mut snap = handle.shared.snapshot.write().await;
                    if let Some(existing) = snap.maps.iter_mut().find(|m| m.id == map.id) {
                        *existing = map.clone();
                    } else {
                        snap.maps.push(map.clone());
                    }
                }
                let _ = handle.shared.refresh_active_assets().await;
                handle
                    .shared
                    .broadcast_all(WireMessage::Broadcast(ServerBroadcast::MapUpserted {
                        map,
                        asset,
                    }))
                    .await;
            }
            HostCommand::SetCoGm { peer_id, is_co_gm } => {
                apply_set_co_gm(&handle.shared, peer_id, is_co_gm).await;
            }
            HostCommand::UpdateDraftConflicts(conflicts) => {
                *handle.shared.draft_conflicts.write().await = conflicts.clone();
                let co_gms = handle.shared.co_gm_ids.read().await;
                let peers = handle.shared.peers.lock().await;
                for (peer_id, peer) in peers.iter() {
                    if co_gms.contains(peer_id) {
                        let _ = peer.tx.send(WireMessage::Broadcast(
                            ServerBroadcast::DraftConflictsUpdated {
                                conflicts: conflicts.clone(),
                            },
                        ));
                    }
                }
            }
            HostCommand::RejectPeer { peer_id, reason } => {
                let peers = handle.shared.peers.lock().await;
                if let Some(peer) = peers.get(&peer_id) {
                    let _ = peer
                        .tx
                        .send(WireMessage::Broadcast(ServerBroadcast::Rejected { reason }));
                }
            }
            HostCommand::SendAssetAvailable {
                peer_id,
                asset_hash,
                data,
            } => {
                let existing = handle
                    .shared
                    .published_assets
                    .read()
                    .await
                    .get(&asset_hash)
                    .cloned();
                let asset_res = match existing {
                    Some(asset_ref) => Ok(asset_ref),
                    None => handle.shared.publish_asset_blob(asset_hash, data).await,
                };
                match asset_res {
                    Ok(asset) => {
                        let peers = handle.shared.peers.lock().await;
                        if let Some(peer) = peers.get(&peer_id) {
                            let _ = peer.tx.send(WireMessage::Broadcast(
                                ServerBroadcast::AssetAvailable { asset },
                            ));
                        }
                    }
                    Err(err) => handle.shared.emit(NetEvent::Error(err)),
                }
            }
            HostCommand::Broadcast(mut broadcast) => {
                let mut targets_update: Option<Vec<PublicTarget>> = None;
                let mut fog_reconcile: Option<(CampaignSnapshot, CampaignSnapshot)> = None;
                match &mut broadcast {
                    ServerBroadcast::SceneUpdated {
                        scene,
                        active_assets,
                    } => {
                        {
                            let mut snap = handle.shared.snapshot.write().await;
                            let old_snap = snap.clone();
                            let old_targets =
                                atelier_core::campaign::compute_public_targets(&snap);
                            upsert_active_scene(&mut snap, scene.clone());
                            let new_targets =
                                atelier_core::campaign::compute_public_targets(&snap);
                            if old_targets != new_targets {
                                targets_update = Some(new_targets);
                            }
                            fog_reconcile = Some((old_snap, snap.clone()));
                        }
                        let refreshed = handle.shared.refresh_active_assets().await;
                        if active_assets.is_empty() {
                            *active_assets = refreshed;
                        }
                    }
                    ServerBroadcast::SceneDeleted {
                        scene_id,
                        active_scene_id,
                        active_assets,
                    } => {
                        {
                            let mut snap = handle.shared.snapshot.write().await;
                            let old_targets =
                                atelier_core::campaign::compute_public_targets(&snap);
                            snap.tokens.retain(|t| t.scene_id != *scene_id);
                            snap.scenes.retain(|s| s.id != *scene_id);
                            snap.active_scene_id = Some(*active_scene_id);
                            let new_targets =
                                atelier_core::campaign::compute_public_targets(&snap);
                            if old_targets != new_targets {
                                targets_update = Some(new_targets);
                            }
                        }
                        *active_assets = handle.shared.refresh_active_assets().await;
                    }
                    ServerBroadcast::MapUpserted { map, .. } => {
                        let mut snap = handle.shared.snapshot.write().await;
                        if let Some(existing) = snap.maps.iter_mut().find(|m| m.id == map.id) {
                            *existing = map.clone();
                        } else {
                            snap.maps.push(map.clone());
                        }
                        drop(snap);
                        let _ = handle.shared.refresh_active_assets().await;
                    }
                    ServerBroadcast::MapDeleted { map_id } => {
                        {
                            let mut snap = handle.shared.snapshot.write().await;
                            snap.maps.retain(|m| m.id != *map_id);
                            for sc in &mut snap.scenes {
                                sc.placements.retain(|p| p.map_id != *map_id);
                            }
                        }
                        let _ = handle.shared.refresh_active_assets().await;
                    }
                    _ => {}
                }
                handle.shared.broadcast_server_message(broadcast).await;
                if let Some(targets) = targets_update {
                    handle
                        .shared
                        .broadcast_all(WireMessage::Broadcast(
                            ServerBroadcast::PublicTargetsUpdated { targets },
                        ))
                        .await;
                }
                if let Some((old_snap, new_snap)) = fog_reconcile {
                    handle
                        .shared
                        .reconcile_fog_visibility(&old_snap, &new_snap)
                        .await;
                }
            }
            HostCommand::Stop => {
                handle
                    .shared
                    .broadcast_all(WireMessage::Broadcast(ServerBroadcast::HostClosed))
                    .await;
                break;
            }
        }
    }

    let _ = handle.router.shutdown().await;
    events_tx.send(NetEvent::HostStopped);
    repaint();
    Ok(())
}

fn upsert_active_scene(snap: &mut CampaignSnapshot, scene: atelier_core::campaign::SceneRecord) {
    snap.active_scene_id = Some(scene.id);
    if let Some(existing) = snap.scenes.iter_mut().find(|s| s.id == scene.id) {
        *existing = scene;
    } else {
        snap.scenes.push(scene);
    }
}

async fn wait_for_disconnect(cmd_rx: &mut tokio_mpsc::UnboundedReceiver<ClientCommand>) {
    while let Some(cmd) = cmd_rx.recv().await {
        if matches!(cmd, ClientCommand::Disconnect) {
            return;
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_client(
    nickname: String,
    accent_color: String,
    secret_key: [u8; 32],
    target: InviteTarget,
    cache_dir: PathBuf,
    cache_max_bytes: u64,
    mut cmd_rx: tokio_mpsc::UnboundedReceiver<ClientCommand>,
    events_tx: EventSink,
    repaint: RepaintFn,
) -> Result<(), String> {
    run_client_with_preset(
        nickname,
        accent_color,
        secret_key,
        target,
        cache_dir,
        cache_max_bytes,
        &mut cmd_rx,
        events_tx,
        repaint,
        true,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn run_client_with_preset(
    nickname: String,
    accent_color: String,
    secret_key: [u8; 32],
    target: InviteTarget,
    cache_dir: PathBuf,
    cache_max_bytes: u64,
    cmd_rx: &mut tokio_mpsc::UnboundedReceiver<ClientCommand>,
    events_tx: impl Into<EventSink>,
    repaint: RepaintFn,
    use_n0: bool,
) -> Result<(), String> {
    let events_tx = events_tx.into();
    let client_secret = SecretKey::from_bytes(&secret_key);
    let (conn, mut send, mut recv, endpoint, host_id, snapshot, peers, active_assets, token_assets) = tokio::select! {
        res = async {
            let endpoint = if use_n0 {
                Endpoint::builder(presets::N0)
                    .secret_key(client_secret)
                    .bind()
                    .await
                    .map_err(|e| format!("bind client endpoint: {e}"))?
            } else {
                Endpoint::builder(presets::Minimal)
                    .clear_ip_transports()
                    .bind_addr(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
                    .map_err(|e| format!("configure minimal client loopback addr: {e}"))?
                    .secret_key(client_secret)
                    .bind()
                    .await
                    .map_err(|e| format!("bind minimal client endpoint: {e}"))?
            };

            let host_id = target.endpoint_id();
            let connect_addr = match &target {
                InviteTarget::Id(id) => EndpointAddr::new(*id),
                InviteTarget::Addr(addr) => addr.clone(),
            };

            let conn = endpoint
                .connect(connect_addr, ALPN_PROTOCOL)
                .await
                .map_err(|e| format!("connect host: {e}"))?;

            let (mut send, mut recv) = conn
                .open_bi()
                .await
                .map_err(|e| format!("open session stream: {e}"))?;

            let local_client_version = env!("CARGO_PKG_VERSION").to_string();
            write_frame(
                &mut send,
                &WireMessage::Hello {
                    nickname,
                    accent_color,
                    client_version: local_client_version.clone(),
                },
            )
            .await
            .map_err(|e| format!("send hello: {e}"))?;

            let welcome = read_frame(&mut recv)
                .await
                .map_err(|e| format!("read welcome: {e}"))?;
            let Some(WireMessage::Welcome {
                snapshot,
                peers,
                active_assets,
                token_assets,
                host_version,
            }) = welcome
            else {
                return Err(String::from("unexpected handshake response from host"));
            };

            let host_version = host_version.trim().to_string();
            if !host_version.is_empty() && host_version != local_client_version {
                events_tx.send(NetEvent::VersionMismatch {
                    local_version: local_client_version,
                    remote_version: host_version,
                    peer_nickname: None,
                    remote_is_host: true,
                });
            }

            Ok::<_, String>((
                conn,
                send,
                recv,
                endpoint,
                host_id,
                snapshot,
                peers,
                active_assets,
                token_assets,
            ))
        } => res?,
        _ = wait_for_disconnect(cmd_rx) => {
            return Ok(());
        }
    };

    let mut active_scene_map_ids: std::collections::HashSet<i64> = snapshot
        .active_scene()
        .map(|s| s.placements.iter().map(|p| p.map_id).collect())
        .unwrap_or_default();

    events_tx.send(NetEvent::ClientConnected {
        snapshot,
        peers,
        active_assets: active_assets.clone(),
    });
    repaint();

    let cache = Arc::new(Mutex::new(
        LruDiskCache::open(&cache_dir, cache_max_bytes)
            .map_err(|e| format!("open asset cache: {e}"))?,
    ));
    let client_blobs = MemStore::new();

    // Prioritize downloading all active-scene map assets before token/inactive assets (DEC-010).
    {
        let endpoint = endpoint.clone();
        let client_blobs = client_blobs.clone();
        let cache = cache.clone();
        let events_tx = events_tx.clone();
        let repaint = repaint.clone();
        tokio::spawn(async move {
            let mut active_jobs = tokio::task::JoinSet::new();
            for asset_ref in active_assets {
                let endpoint = endpoint.clone();
                let client_blobs = client_blobs.clone();
                let cache = cache.clone();
                let events_tx = events_tx.clone();
                let repaint = repaint.clone();
                active_jobs.spawn(async move {
                    fetch_asset_blob(endpoint, host_id, client_blobs, cache, asset_ref, events_tx, repaint).await;
                });
            }
            while active_jobs.join_next().await.is_some() {}
            for asset_ref in token_assets {
                spawn_asset_fetch(
                    endpoint.clone(),
                    host_id,
                    client_blobs.clone(),
                    cache.clone(),
                    asset_ref,
                    events_tx.clone(),
                    repaint.clone(),
                );
            }
        });
    }

    let disconnect_reason;
    let (server_tx, mut server_rx) =
        tokio_mpsc::unbounded_channel::<Result<Option<WireMessage>, crate::protocol::ProtocolError>>();
    let reader_task = tokio::spawn(async move {
        loop {
            let res = read_frame(&mut recv).await;
            let stop = matches!(&res, Ok(None) | Err(_));
            if server_tx.send(res).is_err() || stop {
                break;
            }
        }
    });

    loop {
        tokio::select! {
            maybe_cmd = cmd_rx.recv() => {
                match maybe_cmd {
                    Some(ClientCommand::SendRequest(req)) => {
                        if let Err(err) = write_frame(&mut send, &WireMessage::Request(req)).await {
                            disconnect_reason = format!("send error: {err}");
                            break;
                        }
                    }
                    Some(ClientCommand::FetchAsset(asset_ref)) => {
                        spawn_asset_fetch(
                            endpoint.clone(),
                            host_id,
                            client_blobs.clone(),
                            cache.clone(),
                            asset_ref,
                            events_tx.clone(),
                            repaint.clone(),
                        );
                    }
                    Some(ClientCommand::UploadAsset { header, bytes }) => {
                        let conn = conn.clone();
                        let events_tx = events_tx.clone();
                        let repaint = repaint.clone();
                        tokio::spawn(async move {
                            let outcome = send_client_asset_upload(conn, header, bytes).await;
                            match outcome {
                                Ok(ack) => {
                                    events_tx.send(NetEvent::AssetUploadCompleted {
                                        ok: ack.ok,
                                        message: ack.message,
                                        asset_hash: ack.asset_hash,
                                    });
                                }
                                Err(err) => {
                                    events_tx.send(NetEvent::AssetUploadCompleted {
                                        ok: false,
                                        message: err,
                                        asset_hash: None,
                                    });
                                }
                            }
                            repaint();
                        });
                    }
                    Some(ClientCommand::Disconnect) | None => {
                        disconnect_reason = String::from("Left lobby");
                        break;
                    }
                }
            }
            maybe_frame = server_rx.recv() => {
                let frame = match maybe_frame {
                    Some(res) => res,
                    None => Ok(None),
                };
                match frame {
                    Ok(Some(WireMessage::Broadcast(broadcast))) => {
                        if let ServerBroadcast::HostClosed = &broadcast {
                            events_tx.send(NetEvent::ClientBroadcast(ServerBroadcast::HostClosed));
                            disconnect_reason = String::from("Host closed the lobby");
                            break;
                        }
                        match &broadcast {
                            ServerBroadcast::SceneUpdated {
                                scene,
                                active_assets,
                            } => {
                                active_scene_map_ids =
                                    scene.placements.iter().map(|p| p.map_id).collect();
                                for asset_ref in active_assets {
                                    spawn_asset_fetch(
                                        endpoint.clone(),
                                        host_id,
                                        client_blobs.clone(),
                                        cache.clone(),
                                        asset_ref.clone(),
                                        events_tx.clone(),
                                        repaint.clone(),
                                    );
                                }
                            }
                            ServerBroadcast::SceneDeleted { active_assets, .. } => {
                                for asset_ref in active_assets {
                                    spawn_asset_fetch(
                                        endpoint.clone(),
                                        host_id,
                                        client_blobs.clone(),
                                        cache.clone(),
                                        asset_ref.clone(),
                                        events_tx.clone(),
                                        repaint.clone(),
                                    );
                                }
                            }
                            ServerBroadcast::MapUpserted {
                                map,
                                asset: Some(asset_ref),
                            } if active_scene_map_ids.contains(&map.id) => {
                                spawn_asset_fetch(
                                    endpoint.clone(),
                                    host_id,
                                    client_blobs.clone(),
                                    cache.clone(),
                                    asset_ref.clone(),
                                    events_tx.clone(),
                                    repaint.clone(),
                                );
                            }
                            ServerBroadcast::AssetAvailable { asset } => {
                                spawn_asset_fetch(
                                    endpoint.clone(),
                                    host_id,
                                    client_blobs.clone(),
                                    cache.clone(),
                                    asset.clone(),
                                    events_tx.clone(),
                                    repaint.clone(),
                                );
                            }
                            ServerBroadcast::SnapshotReplaced {
                                snapshot,
                                active_assets,
                                token_assets,
                                ..
                            } => {
                                active_scene_map_ids = snapshot
                                    .active_scene()
                                    .map(|s| s.placements.iter().map(|p| p.map_id).collect())
                                    .unwrap_or_default();
                                let endpoint = endpoint.clone();
                                let client_blobs = client_blobs.clone();
                                let cache = cache.clone();
                                let events_tx = events_tx.clone();
                                let repaint = repaint.clone();
                                let active_assets = active_assets.clone();
                                let token_assets = token_assets.clone();
                                tokio::spawn(async move {
                                    let mut active_jobs = tokio::task::JoinSet::new();
                                    for asset_ref in active_assets {
                                        let endpoint = endpoint.clone();
                                        let client_blobs = client_blobs.clone();
                                        let cache = cache.clone();
                                        let events_tx = events_tx.clone();
                                        let repaint = repaint.clone();
                                        active_jobs.spawn(async move {
                                            fetch_asset_blob(
                                                endpoint,
                                                host_id,
                                                client_blobs,
                                                cache,
                                                asset_ref,
                                                events_tx,
                                                repaint,
                                            )
                                            .await;
                                        });
                                    }
                                    while active_jobs.join_next().await.is_some() {}
                                    for asset_ref in token_assets {
                                        spawn_asset_fetch(
                                            endpoint.clone(),
                                            host_id,
                                            client_blobs.clone(),
                                            cache.clone(),
                                            asset_ref,
                                            events_tx.clone(),
                                            repaint.clone(),
                                        );
                                    }
                                });
                            }
                            _ => {}
                        }
                        events_tx.send(NetEvent::ClientBroadcast(broadcast));
                        repaint();
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => {
                        disconnect_reason = String::from("Host disconnected");
                        break;
                    }
                    Err(err) => {
                        disconnect_reason = format!("connection error: {err}");
                        break;
                    }
                }
            }
        }
    }

    reader_task.abort();
    let _ = send.finish();
    conn.close(0u32.into(), b"left");
    let _ = tokio::time::timeout(std::time::Duration::from_millis(500), endpoint.close()).await;
    events_tx.send(NetEvent::Disconnected {
        reason: disconnect_reason,
    });
    repaint();
    Ok(())
}

async fn send_client_asset_upload(
    conn: Connection,
    header: AssetUploadHeader,
    bytes: Vec<u8>,
) -> Result<AssetUploadAck, String> {
    use tokio::io::AsyncWriteExt;
    let (mut send, mut recv) = conn
        .open_bi()
        .await
        .map_err(|e| format!("open upload stream: {e}"))?;
    write_json_prefixed(&mut send, &header, MAX_UPLOAD_HEADER_BYTES)
        .await
        .map_err(|e| format!("send upload header: {e}"))?;
    // Attempt writing payload, ignoring early close if host rejected before reading body.
    let _ = send.write_all(&bytes).await;
    let _ = send.flush().await;
    let _ = send.finish();
    match read_json_prefixed::<_, AssetUploadAck>(&mut recv, MAX_UPLOAD_HEADER_BYTES).await {
        Ok(Some(ack)) => Ok(ack),
        Ok(None) => Err(String::from("upload rejected without response")),
        Err(err) => Err(format!("read upload ack: {err}")),
    }
}

fn spawn_asset_fetch(
    endpoint: Endpoint,
    host_id: EndpointId,
    client_blobs: MemStore,
    cache: Arc<Mutex<LruDiskCache>>,
    asset_ref: AssetRef,
    events_tx: EventSink,
    repaint: RepaintFn,
) {
    tokio::spawn(fetch_asset_blob(
        endpoint,
        host_id,
        client_blobs,
        cache,
        asset_ref,
        events_tx,
        repaint,
    ));
}

async fn fetch_asset_blob(
    endpoint: Endpoint,
    host_id: EndpointId,
    client_blobs: MemStore,
    cache: Arc<Mutex<LruDiskCache>>,
    asset_ref: AssetRef,
    events_tx: EventSink,
    repaint: RepaintFn,
) {
    // Check bounded local LRU cache first.
    {
        let mut guard = cache.lock().await;
        if let Ok(Some(bytes)) = guard.get(&asset_ref.asset_hash) {
            events_tx.send(NetEvent::AssetReady {
                hash: asset_ref.asset_hash,
                bytes,
            });
            repaint();
            return;
        }
    }

    let Ok(blob_hash) = asset_ref.blob_hash.parse::<BlobHash>() else {
        events_tx.send(NetEvent::Error(format!(
            "invalid blob hash '{}'",
            asset_ref.blob_hash
        )));
        repaint();
        return;
    };

    let downloader = client_blobs.downloader(&endpoint);
    let download_res = downloader.download(blob_hash, Some(host_id)).await;
    if let Err(err) = download_res {
        events_tx.send(NetEvent::Error(format!("asset download error: {err}")));
        repaint();
        return;
    }

    match client_blobs.blobs().get_bytes(blob_hash).await {
        Ok(bytes) => {
            let raw = bytes.to_vec();
            let mut guard = cache.lock().await;
            if let Err(err) = guard.put(&asset_ref.asset_hash, &raw) {
                events_tx.send(NetEvent::Error(format!("cache write error: {err}")));
                repaint();
                return;
            }
            events_tx.send(NetEvent::AssetReady {
                hash: asset_ref.asset_hash,
                bytes: raw,
            });
            repaint();
        }
        Err(err) => {
            events_tx.send(NetEvent::Error(format!("blob read error: {err}")));
            repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atelier_core::campaign::{
        ActorRecord, CampaignMetadata, InitiativeState, LogEntry, SceneRecord, TokenRecord,
    };
    use atelier_core::grid::{GridKind, MapKind};
    use atelier_core::system_pack::DEFAULT_SYSTEM_ID;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NET_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    #[tokio::test]
    async fn local_host_and_client_sync_tokens_logs_and_blobs() {
        let n = NET_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_net_test_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);

        let asset_bytes = b"fake-battlemap-image-payload-for-iroh-blobs-test".to_vec();
        let asset_hash = blake3::hash(&asset_bytes).to_hex().to_string();

        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Loopback Campaign"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![MapRecord {
                id: 1,
                name: String::from("Arena"),
                map_kind: MapKind::Zone,
                grid_kind: GridKind::Square,
                grid_size: 64.0,
                grid_offset_x: 0.0,
                grid_offset_y: 0.0,
                unit_per_cell: 5.0,
                unit_label: String::from("ft"),
                asset_hash: asset_hash.clone(),
                width: 1024,
                height: 768,
            }],
            scenes: vec![SceneRecord {
                id: 1,
                name: String::from("Arena"),
                default_grid_size: 64.0,
                default_unit_per_cell: 5.0,
                default_unit_label: String::from("ft"),
                camera_center_x: None,
                camera_center_y: None,
                camera_zoom: None,
                placements: vec![atelier_core::campaign::SceneMapPlacement::from_map(
                    1,
                    1,
                    &MapRecord {
                        id: 1,
                        name: String::from("Arena"),
                        map_kind: MapKind::Zone,
                        grid_kind: GridKind::Square,
                        grid_size: 64.0,
                        grid_offset_x: 0.0,
                        grid_offset_y: 0.0,
                        unit_per_cell: 5.0,
                        unit_label: String::from("ft"),
                        asset_hash: asset_hash.clone(),
                        width: 1024,
                        height: 768,
                    },
                    0.0,
                    0.0,
                    1.0,
                    0,
                )],
                fog: atelier_core::campaign::SceneFogOfWar::default(),
                overlays: atelier_core::campaign::SceneOverlays::default(),
            }],
            tokens: vec![TokenRecord {
                id: 1,
                scene_id: 1,
                label: String::from("Hero"),
                x: 32.0,
                y: 32.0,
                size: 1.0,
                color: String::from("#3b82f6"),
                actor_id: None,
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: None,
            }],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let (client_ev_tx, client_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});

        let (host, host_addr) = bind_host_with_preset(
            [11u8; 32],
            snapshot,
            vec![(asset_hash.clone(), asset_bytes.clone())],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let (client_cmd_tx, mut client_cmd_rx) = tokio_mpsc::unbounded_channel();
        let client_cache = cache_dir.clone();
        let client_addr = host_addr.clone();
        let client_task = tokio::spawn(async move {
            run_client_with_preset(
                String::from("PlayerOne"),
                String::from("#22c55e"),
                [99u8; 32],
                InviteTarget::Addr(client_addr),
                client_cache,
                1024 * 1024,
                &mut client_cmd_rx,
                client_ev_tx,
                repaint,
                false,
            )
            .await
        });

        // Wait for ClientConnected + AssetReady.
        let mut connected = false;
        let mut fetched_asset = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        while tokio::time::Instant::now() < deadline && (!connected || !fetched_asset) {
            while let Ok(ev) = client_ev_rx.try_recv() {
                match ev {
                    NetEvent::ClientConnected { snapshot, .. } => {
                        assert_eq!(snapshot.metadata.name, "Loopback Campaign");
                        connected = true;
                    }
                    NetEvent::AssetReady { hash, bytes } => {
                        assert_eq!(hash, asset_hash);
                        assert_eq!(bytes, asset_bytes);
                        fetched_asset = true;
                    }
                    NetEvent::Error(e) => panic!("unexpected client error: {e}"),
                    _ => {}
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(connected, "client did not receive Welcome");
        assert!(fetched_asset, "client did not fetch map blob");

        // Player requests token move; host receives RemoteMoveToken and broadcasts TokenMoved.
        client_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::MoveToken {
                token_id: 1,
                x: 96.0,
                y: 96.0,
            }))
            .unwrap();

        let mut host_saw_move = false;
        let move_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < move_deadline && !host_saw_move {
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::RemoteMoveToken { token_id, x, y, .. } = ev {
                    assert_eq!(token_id, 1);
                    assert!((x - 96.0).abs() < 1e-4);
                    assert!((y - 96.0).abs() < 1e-4);
                    host_saw_move = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(host_saw_move);

        host.shared
            .broadcast_all(WireMessage::Broadcast(ServerBroadcast::LogAppended {
                entry: LogEntry {
                    id: 1,
                    kind: String::from("roll"),
                    actor: String::from("PlayerOne"),
                    content: String::from("1d20 => [d20:20] = 20"),
                    created_at: 2,
                },
            }))
            .await;

        let mut client_saw_log = false;
        let log_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < log_deadline && !client_saw_log {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::LogAppended { entry }) = ev {
                    assert_eq!(entry.actor, "PlayerOne");
                    client_saw_log = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(client_saw_log);

        let _ = client_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test]
    async fn rejects_unauthorized_admin_broadcast_from_client() {
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Auth Guard"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![TokenRecord {
                id: 7,
                scene_id: 1,
                label: String::from("KeepMe"),
                x: 0.0,
                y: 0.0,
                size: 1.0,
                color: String::from("#3b82f6"),
                actor_id: None,
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: None,
            }],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, _host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [22u8; 32],
            snapshot,
            vec![],
            host_ev_tx,
            repaint,
            false,
        )
        .await
        .unwrap();

        let rogue_ep = Endpoint::builder(presets::Minimal)
            .clear_ip_transports()
            .bind_addr(std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
            .unwrap()
            .bind()
            .await
            .unwrap();
        let conn = rogue_ep.connect(host_addr, ALPN_PROTOCOL).await.unwrap();
        let (mut send, mut recv) = conn.open_bi().await.unwrap();

        write_frame(
            &mut send,
            &WireMessage::Hello {
                nickname: String::from("RoguePlayer"),
                accent_color: String::from("#ef4444"),
                client_version: env!("CARGO_PKG_VERSION").to_string(),
            },
        )
        .await
        .unwrap();
        let _welcome = read_frame(&mut recv).await.unwrap().unwrap();

        // Rogue client tries to inject a GM-only TokenDeleted broadcast.
        write_frame(
            &mut send,
            &WireMessage::Broadcast(ServerBroadcast::TokenDeleted { token_id: 7 }),
        )
        .await
        .unwrap();

        let mut saw_rejected = false;
        for _ in 0..5 {
            if let Some(WireMessage::Broadcast(ServerBroadcast::Rejected { .. })) =
                read_frame(&mut recv).await.unwrap()
            {
                saw_rejected = true;
                break;
            }
        }
        assert!(saw_rejected, "host must reject unauthorized admin frame");
        assert_eq!(host.shared.snapshot.read().await.tokens.len(), 1);

        let _ = rogue_ep.close().await;
        let _ = host.router.shutdown().await;
    }

    #[tokio::test]
    async fn persistent_host_key_emits_identical_compact_lobby_id_across_restarts() {
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Persistent Host"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };
        let key = [42u8; 32];
        let repaint: RepaintFn = Arc::new(|| {});

        let (tx1, _rx1) = std_mpsc::channel();
        let (host1, addr1) =
            bind_host_with_preset(key, snapshot.clone(), vec![], tx1, repaint.clone(), false)
                .await
                .unwrap();
        let id1 = host1.ticket.clone();
        assert_eq!(id1, addr1.id.to_string());
        assert!(id1.len() < 80, "expected compact EndpointId, got {} chars", id1.len());
        assert!(id1.parse::<EndpointId>().is_ok());
        let _ = host1.router.shutdown().await;

        let (tx2, _rx2) = std_mpsc::channel();
        let (host2, addr2) =
            bind_host_with_preset(key, snapshot, vec![], tx2, repaint, false)
                .await
                .unwrap();
        assert_eq!(host2.ticket, id1);
        assert_eq!(addr2.id, addr1.id);
        let _ = host2.router.shutdown().await;
    }

    #[tokio::test]
    async fn profile_secret_key_yields_stable_peer_id_and_accent_on_reconnect() {
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Profile Identity"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, _host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) =
            bind_host_with_preset([55u8; 32], snapshot, vec![], host_ev_tx, repaint.clone(), false)
                .await
                .unwrap();

        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_profile_net_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);

        let key_a = [61u8; 32];
        let key_b = [62u8; 32];
        let expected_id_a = crate::protocol::peer_id_for_secret_key(&key_a);
        let expected_id_b = crate::protocol::peer_id_for_secret_key(&key_b);
        assert_ne!(expected_id_a, expected_id_b);

        let connect_and_capture = |nick: &str, color: &str, key: [u8; 32]| {
            let addr = host_addr.clone();
            let cache = cache_dir.clone();
            let rep = repaint.clone();
            let nick = nick.to_string();
            let color = color.to_string();
            async move {
                let (cmd_tx, mut cmd_rx) = tokio_mpsc::unbounded_channel();
                let (ev_tx, ev_rx) = std_mpsc::channel();
                let task = tokio::spawn(async move {
                    run_client_with_preset(
                        nick,
                        color,
                        key,
                        InviteTarget::Addr(addr),
                        cache,
                        1024 * 1024,
                        &mut cmd_rx,
                        ev_tx,
                        rep,
                        false,
                    )
                    .await
                });

                let mut got_peers = None;
                let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
                while tokio::time::Instant::now() < deadline && got_peers.is_none() {
                    while let Ok(ev) = ev_rx.try_recv() {
                        if let NetEvent::ClientConnected { peers, .. } = ev {
                            got_peers = Some(peers);
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
                }
                let _ = cmd_tx.send(ClientCommand::Disconnect);
                let _ = task.await;
                got_peers.expect("expected ClientConnected peer list")
            }
        };

        let peers1 = connect_and_capture("Lyra", "#22c55e", key_a).await;
        let peers2 = connect_and_capture("Lyra", "#22c55e", key_a).await;
        let peers3 = connect_and_capture("Bram", "#a855f7", key_b).await;

        assert!(peers1
            .iter()
            .any(|p| p.id == expected_id_a && p.nickname == "Lyra" && p.accent_color == "#22c55e"));
        assert!(peers2
            .iter()
            .any(|p| p.id == expected_id_a && p.nickname == "Lyra" && p.accent_color == "#22c55e"));
        assert!(peers3
            .iter()
            .any(|p| p.id == expected_id_b && p.nickname == "Bram" && p.accent_color == "#a855f7"));

        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test]
    async fn enforces_actor_ownership_for_sheet_edits_and_rolls() {
        let key_owner = [71u8; 32];
        let key_other = [72u8; 32];
        let owner_peer_id = crate::protocol::peer_id_for_secret_key(&key_owner);

        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Actor Ownership"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![ActorRecord {
                id: 10,
                name: String::from("Lyra"),
                owner_peer_id: Some(owner_peer_id),
                owner_name: None,
                sheet_json: String::from(r#"{"level":1}"#),
                rev: 1,
                vault_linked: false,
                created_at: 1,
                updated_at: 1,
            }],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [70u8; 32],
            snapshot,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_actor_auth_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);

        // Authorized owner updates sheet and triggers check.
        let (owner_cmd_tx, mut owner_cmd_rx) = tokio_mpsc::unbounded_channel();
        let (owner_ev_tx, owner_ev_rx) = std_mpsc::channel();
        let addr1 = host_addr.clone();
        let cache1 = cache_dir.clone();
        let rep1 = repaint.clone();
        let t1 = tokio::spawn(async move {
            run_client_with_preset(
                String::from("LyraPlayer"),
                String::from("#22c55e"),
                key_owner,
                InviteTarget::Addr(addr1),
                cache1,
                1024 * 1024,
                &mut owner_cmd_rx,
                owner_ev_tx,
                rep1,
                false,
            )
            .await
        });

        let mut owner_actors_on_connect = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && owner_actors_on_connect.is_none() {
            while let Ok(ev) = owner_ev_rx.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    owner_actors_on_connect = Some(snapshot.actors);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert_eq!(owner_actors_on_connect.as_ref().map(Vec::len), Some(1));

        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::UpdateActorSheet {
                actor_id: 10,
                name: String::from("Lyra"),
                sheet_json: String::from(r#"{"level":5}"#),
            }))
            .unwrap();
        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::RollActorCheck {
                actor_id: 10,
                action_label: String::from("Stealth"),
                expression: String::from("2d20kh1+6"),
                action_id: Some(String::from("skill_stealth")),
                challenge_id: Some(1),
                push_as_contest: true,
                contest_target_actor_id: Some(11),
            }))
            .unwrap();

        let mut saw_update = false;
        let mut saw_roll = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && (!saw_update || !saw_roll) {
            while let Ok(ev) = host_ev_rx.try_recv() {
                match ev {
                    NetEvent::RemoteUpdateActorSheet { actor_id: 10, .. } => {
                        saw_update = true;
                    }
                    NetEvent::RemoteRollActorCheck {
                        actor_id: 10,
                        push_as_contest: true,
                        contest_target_actor_id: Some(11),
                        ..
                    } => {
                        saw_roll = true;
                    }
                    _ => {}
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert!(saw_update && saw_roll);

        // Other player is rejected without emitting remote sheet update.
        let (other_cmd_tx, mut other_cmd_rx) = tokio_mpsc::unbounded_channel();
        let (other_ev_tx, other_ev_rx) = std_mpsc::channel();
        let t2 = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Rogue"),
                String::from("#ef4444"),
                key_other,
                InviteTarget::Addr(host_addr),
                cache_dir.clone(),
                1024 * 1024,
                &mut other_cmd_rx,
                other_ev_tx,
                repaint,
                false,
            )
            .await
        });

        let mut other_actors_on_connect = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && other_actors_on_connect.is_none() {
            while let Ok(ev) = other_ev_rx.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    other_actors_on_connect = Some(snapshot.actors);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert_eq!(other_actors_on_connect, Some(Vec::new()));

        other_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::CreateActor {
                name: String::from("Kael"),
                sheet_json: String::from(r#"{"level":1}"#),
                system_id: None,
                edition: None,
                from_vault: false,
            }))
            .unwrap();
        let other_id = iroh::SecretKey::from_bytes(&key_other).public().to_string();
        let mut saw_create = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && !saw_create {
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::RemoteCreateActor { peer_id, name, .. } = ev {
                    assert_eq!(peer_id, other_id);
                    assert_eq!(name, "Kael");
                    saw_create = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert!(saw_create);

        let kael = atelier_core::campaign::ActorRecord {
            id: 11,
            name: String::from("Kael"),
            owner_peer_id: Some(other_id),
            owner_name: None,
            sheet_json: String::from(r#"{"level":1}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        host.shared
            .broadcast_server_message(ServerBroadcast::ActorUpserted { actor: kael })
            .await;
        let mut other_saw_kael = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && !other_saw_kael {
            while let Ok(ev) = other_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::ActorUpserted { actor }) = ev {
                    assert_eq!(actor.id, 11);
                    other_saw_kael = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert!(other_saw_kael);
        while let Ok(ev) = owner_ev_rx.try_recv() {
            assert!(!matches!(
                ev,
                NetEvent::ClientBroadcast(ServerBroadcast::ActorUpserted { .. })
            ));
        }

        // Actors assigned to "Everyone" broadcast to every connected peer.
        let shared = atelier_core::campaign::ActorRecord {
            id: 12,
            name: String::from("Party Wagon"),
            owner_peer_id: Some(atelier_core::campaign::EVERYONE_OWNER_ID.to_string()),
            owner_name: None,
            sheet_json: String::from("{}"),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        {
            let mut guard = host.shared.snapshot.write().await;
            guard.actors.push(shared.clone());
        }
        host.shared
            .broadcast_server_message(ServerBroadcast::ActorUpserted { actor: shared })
            .await;
        let mut owner_saw_shared = false;
        let mut other_saw_shared = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && (!owner_saw_shared || !other_saw_shared) {
            while let Ok(ev) = owner_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::ActorUpserted { actor }) = ev {
                    if actor.id == 12 {
                        owner_saw_shared = true;
                    }
                }
            }
            while let Ok(ev) = other_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::ActorUpserted { actor }) = ev {
                    if actor.id == 12 {
                        other_saw_shared = true;
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert!(owner_saw_shared && other_saw_shared);

        // Private opposition challenges go only to owning peer; open challenges go to everyone.
        let ch_private = OppositionChallenge {
            id: 1,
            target_actor_id: Some(10),
            source_actor_id: None,
            target_is_gm: false,
            label: String::from("Ambush"),
            target: 11,
            summary: String::from("pool(2d8) = 11"),
            pending_save: None,
        };
        let ch_open = OppositionChallenge {
            id: 2,
            target_actor_id: None,
            source_actor_id: None,
            target_is_gm: false,
            label: String::from("Hazard"),
            target: 8,
            summary: String::from("pool(2d6) = 8"),
            pending_save: None,
        };
        host.shared
            .broadcast_server_message(ServerBroadcast::ChallengeQueueUpdated {
                queue: vec![ch_private, ch_open],
            })
            .await;
        let mut owner_queue_len = None;
        let mut other_queue_len = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && (owner_queue_len.is_none() || other_queue_len.is_none()) {
            while let Ok(ev) = owner_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::ChallengeQueueUpdated { queue }) = ev {
                    owner_queue_len = Some(queue.len());
                }
            }
            while let Ok(ev) = other_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::ChallengeQueueUpdated { queue }) = ev {
                    other_queue_len = Some(queue.len());
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert_eq!(owner_queue_len, Some(2));
        assert_eq!(other_queue_len, Some(1));

        other_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::UpdateActorSheet {
                actor_id: 10,
                name: String::from("Hacked"),
                sheet_json: String::from("{}"),
            }))
            .unwrap();
        other_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::RollActorCheck {
                actor_id: 10,
                action_label: String::from("Unauthorized Contest"),
                expression: String::from("2d8"),
                action_id: None,
                challenge_id: None,
                push_as_contest: true,
                contest_target_actor_id: None,
            }))
            .unwrap();
        // SubmitActorDraft rejects non-owners (actor 10) AND shared "*" actors (actor 12).
        other_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SubmitActorDraft {
                actor_id: 10,
                base_rev: 1,
                base_name: String::from("Lyra"),
                base_sheet_json: String::from(r#"{"level":1}"#),
                draft_name: String::from("Hacked"),
                draft_sheet_json: String::from("{}"),
                system_id: None,
                edition: None,
            }))
            .unwrap();
        other_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SubmitActorDraft {
                actor_id: 12,
                base_rev: 1,
                base_name: String::from("Party Wagon"),
                base_sheet_json: String::from("{}"),
                draft_name: String::from("My Wagon"),
                draft_sheet_json: String::from("{}"),
                system_id: None,
                edition: None,
            }))
            .unwrap();
        // Owner can submit an offline draft for their strictly owned character (actor 10).
        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SubmitActorDraft {
                actor_id: 10,
                base_rev: 1,
                base_name: String::from("Lyra"),
                base_sheet_json: String::from(r#"{"level":1}"#),
                draft_name: String::from("Lyra Draft"),
                draft_sheet_json: String::from(r#"{"level":2}"#),
                system_id: None,
                edition: None,
            }))
            .unwrap();

        let mut reject_count = 0usize;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && reject_count < 4 {
            while let Ok(ev) = other_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. }) = ev {
                    reject_count += 1;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert_eq!(reject_count, 4);

        let mut owner_draft_received = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && !owner_draft_received {
            while let Ok(ev) = host_ev_rx.try_recv() {
                assert!(!matches!(
                    ev,
                    NetEvent::RemoteUpdateActorSheet { .. } | NetEvent::RemoteRollActorCheck { .. }
                ));
                if let NetEvent::RemoteSubmitActorDraft {
                    actor_id,
                    draft_name,
                    ..
                } = ev
                {
                    assert_eq!(actor_id, 10);
                    assert_eq!(draft_name, "Lyra Draft");
                    owner_draft_received = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert!(owner_draft_received);

        let _ = owner_cmd_tx.send(ClientCommand::Disconnect);
        let _ = other_cmd_tx.send(ClientCommand::Disconnect);
        let _ = t1.await;
        let _ = t2.await;
        let _ = host.router.shutdown().await;
    }

    #[test]
    fn cancelling_in_flight_join_aborts_task_and_drops_stale_events() {
        let repaint: RepaintFn = Arc::new(|| {});
        let mut bridge = NetBridge::new(repaint).expect("bridge");
        let offline_host = SecretKey::from_bytes(&[77u8; 32]).public().to_string();
        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_cancel_join_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);

        bridge.join_lobby(
            String::from("Tester"),
            String::from("#22c55e"),
            [88u8; 32],
            offline_host,
            cache_dir.clone(),
        );
        assert!(bridge.is_client_connected());
        assert!(bridge.client_task.is_some());

        // Inject a stale queued client event from the active attempt generation before cancelling.
        let stale_gen = bridge.client_gen;
        bridge
            .events_tx
            .send((
                Some(stale_gen),
                NetEvent::Disconnected {
                    reason: String::from("late failure from cancelled attempt"),
                },
            ))
            .unwrap();

        bridge.leave_lobby();
        assert!(!bridge.is_client_connected());
        assert!(bridge.client_task.is_none());

        // Give tokio a brief moment to settle the aborted task.
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(
            bridge.poll_events().is_empty(),
            "late events from cancelled join attempt must be suppressed"
        );

        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test]
    async fn replicates_active_compendium_snapshots_via_welcome_and_broadcast() {
        let existing_snap = CompendiumSnapshot {
            id: String::from("syn-pack:item_lantern"),
            source_pack_id: String::from("syn-pack"),
            category: String::from("items"),
            name: String::from("Example Lantern"),
            payload_json: String::from(r#"{"id":"item_lantern","name":"Example Lantern"}"#),
            added_at: 100,
        };
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Snapshot Sync"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![existing_snap.clone()],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [91u8; 32],
            snapshot,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_comp_snap_sync_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);

        let (client_cmd_tx, mut client_cmd_rx) = tokio_mpsc::unbounded_channel();
        let (client_ev_tx, client_ev_rx) = std_mpsc::channel();
        let client_cache = cache_dir.clone();
        let client_repaint = repaint.clone();
        let client_task = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Lyra"),
                String::from("#22c55e"),
                [92u8; 32],
                InviteTarget::Addr(host_addr),
                client_cache,
                1024 * 1024,
                &mut client_cmd_rx,
                client_ev_tx,
                client_repaint,
                false,
            )
            .await
        });

        let mut welcome_snaps = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && welcome_snaps.is_none() {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    welcome_snaps = Some(snapshot.compendium_snapshots);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert_eq!(welcome_snaps.unwrap(), vec![existing_snap]);

        let new_snap = CompendiumSnapshot {
            id: String::from("syn-pack:spell_spark"),
            source_pack_id: String::from("syn-pack"),
            category: String::from("spells"),
            name: String::from("Example Spark"),
            payload_json: String::from(r#"{"id":"spell_spark","name":"Example Spark"}"#),
            added_at: 200,
        };
        let _ = client_cmd_tx.send(ClientCommand::SendRequest(
            ClientRequest::UpsertCompendiumSnapshot {
                snapshot: new_snap.clone(),
            },
        ));

        let mut host_received = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && host_received.is_none() {
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::RemoteUpsertCompendiumSnapshot { snapshot, .. } = ev {
                    host_received = Some(snapshot);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert_eq!(host_received.as_ref(), Some(&new_snap));

        host.shared
            .broadcast_server_message(ServerBroadcast::CompendiumSnapshotUpserted {
                snapshot: new_snap.clone(),
            })
            .await;
        assert_eq!(host.shared.snapshot.read().await.compendium_snapshots.len(), 2);

        let mut client_saw_upserted = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && !client_saw_upserted {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::CompendiumSnapshotUpserted {
                    snapshot,
                }) = ev
                {
                    if snapshot == new_snap {
                        client_saw_upserted = true;
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert!(client_saw_upserted);

        host.shared
            .broadcast_server_message(ServerBroadcast::CompendiumSnapshotDeleted {
                snapshot_id: new_snap.id.clone(),
            })
            .await;
        assert_eq!(host.shared.snapshot.read().await.compendium_snapshots.len(), 1);

        let _ = client_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test]
    async fn replicates_reconciled_character_derived_snapshots_without_leaking_monsters() {
        let base_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_char_derived_net_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base_dir);
        fs::create_dir_all(&base_dir).unwrap();
        let db_path = base_dir.join("campaign.atelier");
        let cache_a = base_dir.join("cache_a");
        let cache_b = base_dir.join("cache_b");

        let store = atelier_core::campaign::CampaignStore::create(
            &db_path,
            "Derived Sync",
            DEFAULT_SYSTEM_ID,
        )
        .unwrap();
        let external_snap = CompendiumSnapshot {
            id: String::from("syn-pack:item_lantern"),
            source_pack_id: String::from("syn-pack"),
            category: String::from("items"),
            name: String::from("Example Lantern"),
            payload_json: String::from(r#"{"id":"item_lantern","name":"Example Lantern"}"#),
            added_at: 100,
        };
        store.upsert_compendium_snapshot(&external_snap).unwrap();

        let pc_sheet_initial = serde_json::json!({
            "actor_kind": "pc",
            "sheet_spells": [
                {"id": "sp1", "name": "Arc Bolt", "spell_level": 1, "description": "Initial bolt."}
            ]
        });
        let pc = store
            .create_actor("Kestrel", None, &pc_sheet_initial.to_string())
            .unwrap();
        store
            .create_actor(
                "Marsh Drake",
                None,
                &serde_json::json!({
                    "actor_kind": "monster",
                    "actions": [{"id": "m1", "name": "Marsh Breath", "description": "GM only."}]
                })
                .to_string(),
            )
            .unwrap();
        store
            .create_actor(
                "Watchman",
                None,
                &serde_json::json!({
                    "actor_kind": "npc",
                    "sheet_inventory": [{"id": "n1", "name": "Guard Whistle", "quantity": 1}]
                })
                .to_string(),
            )
            .unwrap();

        let initial_diff = store.reconcile_character_compendium_snapshots(150).unwrap();
        assert_eq!(initial_diff.upserted.len(), 1);
        assert_eq!(
            initial_diff.upserted[0].id,
            "campaign-characters:spells:arc_bolt"
        );
        let initial_snapshot = store.load_snapshot().unwrap();

        let (host_ev_tx, _host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [101u8; 32],
            initial_snapshot,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        // Connect Peer A and verify Welcome includes external + derived PC snapshot only.
        let (tx_a, mut rx_a) = tokio_mpsc::unbounded_channel();
        let (ev_tx_a, ev_rx_a) = std_mpsc::channel();
        let cache_a_move = cache_a.clone();
        let repaint_a = repaint.clone();
        let host_addr_a = host_addr.clone();
        let task_a = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Kestrel"),
                String::from("#22c55e"),
                [102u8; 32],
                InviteTarget::Addr(host_addr_a),
                cache_a_move,
                1024 * 1024,
                &mut rx_a,
                ev_tx_a,
                repaint_a,
                false,
            )
            .await
        });

        let mut welcome_a = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && welcome_a.is_none() {
            while let Ok(ev) = ev_rx_a.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    welcome_a = Some(snapshot.compendium_snapshots);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        let welcome_a = welcome_a.expect("peer A welcome");
        assert!(welcome_a.iter().any(|s| s.id == external_snap.id));
        assert!(welcome_a
            .iter()
            .any(|s| s.id == "campaign-characters:spells:arc_bolt"));
        assert!(!welcome_a
            .iter()
            .any(|s| s.name == "Marsh Breath" || s.name == "Guard Whistle"));

        // Update PC to drop Arc Bolt and gain Sunspire Cloak; reconcile and broadcast diff.
        let mut pc_updated = pc.clone();
        pc_updated.sheet_json = serde_json::json!({
            "actor_kind": "pc",
            "sheet_inventory": [
                {"id": "item1", "name": "Sunspire Cloak", "quantity": 1, "description": "Warm cloak."}
            ]
        })
        .to_string();
        store.update_actor(&pc_updated).unwrap();
        let diff2 = store.reconcile_character_compendium_snapshots(250).unwrap();
        assert_eq!(diff2.upserted.len(), 1);
        assert_eq!(
            diff2.upserted[0].id,
            "campaign-characters:items:sunspire_cloak"
        );
        assert_eq!(
            diff2.deleted_ids,
            vec![String::from("campaign-characters:spells:arc_bolt")]
        );
        let upserted_cloak = diff2.upserted[0].clone();
        for snap in diff2.upserted {
            host.shared
                .broadcast_server_message(ServerBroadcast::CompendiumSnapshotUpserted {
                    snapshot: snap,
                })
                .await;
        }
        for snapshot_id in diff2.deleted_ids {
            host.shared
                .broadcast_server_message(ServerBroadcast::CompendiumSnapshotDeleted {
                    snapshot_id,
                })
                .await;
        }

        let mut saw_upsert = false;
        let mut saw_delete = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && !(saw_upsert && saw_delete) {
            while let Ok(ev) = ev_rx_a.try_recv() {
                match ev {
                    NetEvent::ClientBroadcast(ServerBroadcast::CompendiumSnapshotUpserted {
                        snapshot,
                    }) => {
                        assert_ne!(snapshot.name, "Marsh Breath");
                        assert_ne!(snapshot.name, "Guard Whistle");
                        if snapshot == upserted_cloak {
                            saw_upsert = true;
                        }
                    }
                    NetEvent::ClientBroadcast(ServerBroadcast::CompendiumSnapshotDeleted {
                        snapshot_id,
                    }) => {
                        if snapshot_id == "campaign-characters:spells:arc_bolt" {
                            saw_delete = true;
                        }
                    }
                    _ => {}
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert!(saw_upsert);
        assert!(saw_delete);

        // Connect Peer B after reconciliation and verify Welcome reflects current derived set.
        let (tx_b, mut rx_b) = tokio_mpsc::unbounded_channel();
        let (ev_tx_b, ev_rx_b) = std_mpsc::channel();
        let cache_b_move = cache_b.clone();
        let repaint_b = repaint.clone();
        let task_b = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Rowan"),
                String::from("#3b82f6"),
                [103u8; 32],
                InviteTarget::Addr(host_addr),
                cache_b_move,
                1024 * 1024,
                &mut rx_b,
                ev_tx_b,
                repaint_b,
                false,
            )
            .await
        });

        let mut welcome_b = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && welcome_b.is_none() {
            while let Ok(ev) = ev_rx_b.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    welcome_b = Some(snapshot.compendium_snapshots);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        let welcome_b = welcome_b.expect("peer B welcome");
        assert!(welcome_b.iter().any(|s| s.id == external_snap.id));
        assert!(welcome_b
            .iter()
            .any(|s| s.id == "campaign-characters:items:sunspire_cloak"));
        assert!(!welcome_b
            .iter()
            .any(|s| s.id == "campaign-characters:spells:arc_bolt"));
        assert!(!welcome_b
            .iter()
            .any(|s| s.name == "Marsh Breath" || s.name == "Guard Whistle"));

        let _ = tx_a.send(ClientCommand::Disconnect);
        let _ = tx_b.send(ClientCommand::Disconnect);
        let _ = task_a.await;
        let _ = task_b.await;
        let _ = host.router.shutdown().await;
        drop(store);
        let _ = fs::remove_dir_all(&base_dir);
    }

    #[tokio::test]
    async fn validates_vault_create_and_linked_draft_push_ownership_and_system() {
        let key_owner = [93u8; 32];
        let key_other = [94u8; 32];
        let owner_peer_id = crate::protocol::peer_id_for_secret_key(&key_owner);

        let sel_2014 =
            atelier_core::system_pack::default_pack_selection(DEFAULT_SYSTEM_ID).unwrap();
        let (pack, manifest_json, script_src) =
            atelier_core::system_pack::assemble_pack(DEFAULT_SYSTEM_ID, &sel_2014).unwrap();

        let owned_actor = ActorRecord {
            id: 21,
            name: String::from("Aria"),
            owner_peer_id: Some(owner_peer_id.clone()),
            owner_name: None,
            sheet_json: String::from(r#"{"level":1}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let shared_actor = ActorRecord {
            id: 22,
            name: String::from("Party Cart"),
            owner_peer_id: Some(atelier_core::campaign::EVERYONE_OWNER_ID.to_string()),
            owner_name: None,
            sheet_json: String::from("{}"),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Vault Sync Host"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![owned_actor, shared_actor],
            system_config: Some(atelier_core::campaign::SystemConfigRecord {
                system_id: pack.manifest.id,
                pack_name: pack.manifest.name,
                pack_version: pack.manifest.version,
                manifest_json,
                script_src,
            }),
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [95u8; 32],
            snapshot,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_vault_sync_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);

        let (owner_cmd_tx, mut owner_cmd_rx) = tokio_mpsc::unbounded_channel();
        let (owner_ev_tx, owner_ev_rx) = std_mpsc::channel();
        let c1 = cache_dir.join("owner");
        let r1 = repaint.clone();
        let a1 = host_addr.clone();
        let t1 = tokio::spawn(async move {
            run_client_with_preset(
                String::from("AriaPlayer"),
                String::from("#3b82f6"),
                key_owner,
                InviteTarget::Addr(a1),
                c1,
                1024 * 1024,
                &mut owner_cmd_rx,
                owner_ev_tx,
                r1,
                false,
            )
            .await
        });

        let (other_cmd_tx, mut other_cmd_rx) = tokio_mpsc::unbounded_channel();
        let (other_ev_tx, other_ev_rx) = std_mpsc::channel();
        let c2 = cache_dir.join("other");
        let r2 = repaint.clone();
        let t2 = tokio::spawn(async move {
            run_client_with_preset(
                String::from("BramPlayer"),
                String::from("#22c55e"),
                key_other,
                InviteTarget::Addr(host_addr),
                c2,
                1024 * 1024,
                &mut other_cmd_rx,
                other_ev_tx,
                r2,
                false,
            )
            .await
        });

        let mut owner_ready = false;
        let mut other_ready = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && (!owner_ready || !other_ready) {
            while let Ok(ev) = owner_ev_rx.try_recv() {
                if matches!(ev, NetEvent::ClientConnected { .. }) {
                    owner_ready = true;
                }
            }
            while let Ok(ev) = other_ev_rx.try_recv() {
                if matches!(ev, NetEvent::ClientConnected { .. }) {
                    other_ready = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert!(owner_ready && other_ready);

        // Mismatched CreateActor (cortex and 2024 vs 2014 host) are rejected.
        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::CreateActor {
                name: String::from("Jax"),
                sheet_json: String::from("{}"),
                system_id: Some(String::from("cortex")),
                edition: None,
                from_vault: true,
            }))
            .unwrap();
        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::CreateActor {
                name: String::from("Vesper"),
                sheet_json: String::from("{}"),
                system_id: Some(String::from(DEFAULT_SYSTEM_ID)),
                edition: Some(String::from("2024")),
                from_vault: true,
            }))
            .unwrap();
        // Mismatched SubmitActorDraft (cortex and 2024 vs 2014) are rejected.
        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SubmitActorDraft {
                actor_id: 21,
                base_rev: 1,
                base_name: String::from("Aria"),
                base_sheet_json: String::from(r#"{"level":1}"#),
                draft_name: String::from("Aria"),
                draft_sheet_json: String::from(r#"{"level":2}"#),
                system_id: Some(String::from("cortex")),
                edition: None,
            }))
            .unwrap();
        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SubmitActorDraft {
                actor_id: 21,
                base_rev: 1,
                base_name: String::from("Aria"),
                base_sheet_json: String::from(r#"{"level":1}"#),
                draft_name: String::from("Aria"),
                draft_sheet_json: String::from(r#"{"level":2}"#),
                system_id: Some(String::from(DEFAULT_SYSTEM_ID)),
                edition: Some(String::from("2024")),
            }))
            .unwrap();

        // Compatible CreateActor + compatible SubmitActorDraft + SetActorVaultLinked succeed.
        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::CreateActor {
                name: String::from("Kaelen"),
                sheet_json: String::from(r#"{"level":3}"#),
                system_id: Some(String::from(DEFAULT_SYSTEM_ID)),
                edition: Some(String::from("2014")),
                from_vault: true,
            }))
            .unwrap();
        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SubmitActorDraft {
                actor_id: 21,
                base_rev: 1,
                base_name: String::from("Aria"),
                base_sheet_json: String::from(r#"{"level":1}"#),
                draft_name: String::from("Aria"),
                draft_sheet_json: String::from(r#"{"level":4}"#),
                system_id: Some(String::from(DEFAULT_SYSTEM_ID)),
                edition: Some(String::from("2014")),
            }))
            .unwrap();
        owner_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SetActorVaultLinked {
                actor_id: 21,
                linked: true,
            }))
            .unwrap();

        // Non-owner and shared "*" actor pushes and vault link flags are rejected.
        other_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SubmitActorDraft {
                actor_id: 21,
                base_rev: 1,
                base_name: String::from("Aria"),
                base_sheet_json: String::from(r#"{"level":1}"#),
                draft_name: String::from("Hijacked"),
                draft_sheet_json: String::from(r#"{"level":9}"#),
                system_id: Some(String::from(DEFAULT_SYSTEM_ID)),
                edition: Some(String::from("2014")),
            }))
            .unwrap();
        other_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SubmitActorDraft {
                actor_id: 22,
                base_rev: 1,
                base_name: String::from("Party Cart"),
                base_sheet_json: String::from("{}"),
                draft_name: String::from("Stolen Cart"),
                draft_sheet_json: String::from("{}"),
                system_id: Some(String::from(DEFAULT_SYSTEM_ID)),
                edition: Some(String::from("2014")),
            }))
            .unwrap();
        other_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SetActorVaultLinked {
                actor_id: 21,
                linked: false,
            }))
            .unwrap();
        other_cmd_tx
            .send(ClientCommand::SendRequest(ClientRequest::SetActorVaultLinked {
                actor_id: 22,
                linked: true,
            }))
            .unwrap();

        let mut owner_rejects = 0usize;
        let mut other_rejects = 0usize;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && (owner_rejects < 4 || other_rejects < 4) {
            while let Ok(ev) = owner_ev_rx.try_recv() {
                if matches!(ev, NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. })) {
                    owner_rejects += 1;
                }
            }
            while let Ok(ev) = other_ev_rx.try_recv() {
                if matches!(ev, NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. })) {
                    other_rejects += 1;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert_eq!(owner_rejects, 4);
        assert_eq!(other_rejects, 4);

        let mut saw_create = false;
        let mut saw_draft = false;
        let mut saw_vault_link = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && (!saw_create || !saw_draft || !saw_vault_link) {
            while let Ok(ev) = host_ev_rx.try_recv() {
                match ev {
                    NetEvent::RemoteCreateActor {
                        name, from_vault, ..
                    } => {
                        assert_eq!(name, "Kaelen");
                        assert!(from_vault);
                        saw_create = true;
                    }
                    NetEvent::RemoteSubmitActorDraft {
                        actor_id,
                        draft_sheet_json,
                        ..
                    } => {
                        assert_eq!(actor_id, 21);
                        assert_eq!(draft_sheet_json, r#"{"level":4}"#);
                        saw_draft = true;
                    }
                    NetEvent::RemoteSetActorVaultLinked {
                        actor_id, linked, ..
                    } => {
                        assert_eq!(actor_id, 21);
                        assert!(linked);
                        saw_vault_link = true;
                    }
                    _ => {}
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
        }
        assert!(saw_create && saw_draft && saw_vault_link);

        let _ = owner_cmd_tx.send(ClientCommand::Disconnect);
        let _ = other_cmd_tx.send(ClientCommand::Disconnect);
        let _ = t1.await;
        let _ = t2.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[test]
    fn client_leave_lobby_notifies_host_immediately() {
        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_leave_notify_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);

        let repaint: RepaintFn = Arc::new(|| {});
        let mut bridge = NetBridge::new(repaint.clone()).expect("bridge");
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Leave Notify"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let (host, host_addr) = bridge
            .runtime
            .block_on(bind_host_with_preset(
                [79u8; 32],
                snapshot,
                vec![],
                host_ev_tx,
                repaint.clone(),
                false,
            ))
            .unwrap();

        let (cmd_tx, mut cmd_rx) = tokio_mpsc::unbounded_channel();
        bridge.client_gen = bridge.client_gen.wrapping_add(1);
        bridge.client_tx = Some(cmd_tx);
        let client_events_tx = EventSink::Tagged {
            tx: bridge.events_tx.clone(),
            client_gen: Some(bridge.client_gen),
        };
        let client_cache_dir = cache_dir.clone();
        bridge.client_task = Some(bridge.runtime.spawn(async move {
            let _ = run_client_with_preset(
                String::from("Alice"),
                String::from("#22c55e"),
                [80u8; 32],
                InviteTarget::Addr(host_addr),
                client_cache_dir,
                DEFAULT_CACHE_MAX_BYTES,
                &mut cmd_rx,
                client_events_tx,
                repaint,
                false,
            )
            .await;
        }));

        // Wait until host observes 2 peers (GM + Alice).
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut joined_two = false;
        while std::time::Instant::now() < deadline && !joined_two {
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::PeerListUpdated { peers } = ev {
                    if peers.len() == 2 {
                        joined_two = true;
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert!(joined_two, "host should observe connected client peer");

        // Leaving must promptly close the QUIC connection so host removes peer immediately.
        bridge.leave_lobby();
        let leave_deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut left_one = false;
        while std::time::Instant::now() < leave_deadline && !left_one {
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::PeerListUpdated { peers } = ev {
                    if peers.len() == 1 && peers.iter().all(|p| p.is_gm) {
                        left_one = true;
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert!(
            left_one,
            "host should observe PeerListUpdated dropping client within 2s of leave_lobby()"
        );

        bridge.shutdown();
        let _ = bridge.runtime.block_on(host.router.shutdown());
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test]
    async fn token_health_bar_replicates_exact_for_owner_and_bar_only_for_monster() {
        let cache_dir =
            std::env::temp_dir().join(format!("rpg_atelier_hp_bar_net_{}", std::process::id()));
        let _ = fs::remove_dir_all(&cache_dir);
        fs::create_dir_all(&cache_dir).unwrap();

        let alice_secret = [81u8; 32];
        let alice_peer_id = crate::protocol::peer_id_for_secret_key(&alice_secret);

        let monster = ActorRecord {
            id: 101,
            name: String::from("Synthetic Stalker"),
            owner_peer_id: None,
            owner_name: None,
            sheet_json: String::from(
                r#"{"actor_kind":"monster","hp":30,"max_hp":30,"temp_hp":0}"#,
            ),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let alice_pc = ActorRecord {
            id: 102,
            name: String::from("Alice Hero"),
            owner_peer_id: Some(alice_peer_id.clone()),
            owner_name: Some(String::from("Alice")),
            sheet_json: String::from(r#"{"actor_kind":"pc","hp":24,"max_hp":24,"temp_hp":0}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };

        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("HP Privacy"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![],
            scenes: vec![],
            tokens: vec![
                TokenRecord {
                    id: 1,
                    scene_id: 1,
                    label: String::from("Synthetic Stalker"),
                    x: 32.0,
                    y: 32.0,
                    size: 1.0,
                    color: String::from("#ef4444"),
                    actor_id: Some(101),
                    image_asset_hash: None,
                    visible_to_players: true,
                    health_bar: None,
                },
                TokenRecord {
                    id: 2,
                    scene_id: 1,
                    label: String::from("Alice Hero"),
                    x: 96.0,
                    y: 32.0,
                    size: 1.0,
                    color: String::from("#3b82f6"),
                    actor_id: Some(102),
                    image_asset_hash: None,
                    visible_to_players: true,
                    health_bar: None,
                },
            ],
            log_entries: vec![],
            actors: vec![monster.clone(), alice_pc],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, _host_ev_rx) = std_mpsc::channel();
        let (client_ev_tx, client_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});

        let (host, host_addr) = bind_host_with_preset(
            [82u8; 32],
            snapshot,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let (client_cmd_tx, mut client_cmd_rx) = tokio_mpsc::unbounded_channel();
        let cache_clone = cache_dir.clone();
        let addr_clone = host_addr.clone();
        let client_task = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Alice"),
                String::from("#22c55e"),
                alice_secret,
                InviteTarget::Addr(addr_clone),
                cache_clone,
                1024 * 1024,
                &mut client_cmd_rx,
                client_ev_tx,
                repaint,
                false,
            )
            .await
        });

        let mut welcome_snap = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        while tokio::time::Instant::now() < dl && welcome_snap.is_none() {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    welcome_snap = Some(*snapshot);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let ws = welcome_snap.expect("client did not receive Welcome");
        assert_eq!(ws.actors.len(), 1);
        assert_eq!(ws.actors[0].id, 102);

        let mon_tok = ws.tokens.iter().find(|t| t.id == 1).unwrap();
        let mon_bar = mon_tok.health_bar.as_ref().unwrap();
        assert!((mon_bar.ratio - 1.0).abs() < 1e-4);
        assert_eq!(mon_bar.current, None);
        assert_eq!(mon_bar.max, None);

        let pc_tok = ws.tokens.iter().find(|t| t.id == 2).unwrap();
        let pc_bar = pc_tok.health_bar.as_ref().unwrap();
        assert_eq!(pc_bar.current, Some(24));
        assert_eq!(pc_bar.max, Some(24));

        // GM updates monster to half HP -> player receives sanitized TokenUpdated with ratio 0.5 and no numbers.
        let mut damaged_monster = monster;
        damaged_monster.sheet_json =
            String::from(r#"{"actor_kind":"monster","hp":15,"max_hp":30,"temp_hp":0}"#);
        host.shared
            .broadcast_server_message(ServerBroadcast::ActorUpserted {
                actor: damaged_monster,
            })
            .await;

        let mut got_updated_bar = None;
        let dl2 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl2 && got_updated_bar.is_none() {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::TokenUpdated { token }) = ev {
                    if token.id == 1 {
                        got_updated_bar = token.health_bar;
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let bar2 = got_updated_bar.expect("client should receive sanitized TokenUpdated");
        assert!((bar2.ratio - 0.5).abs() < 1e-4);
        assert_eq!(bar2.current, None);
        assert_eq!(bar2.max, None);

        let _ = client_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn hidden_tokens_and_token_image_assets_sync_privately_to_peers() {
        let img_bytes = b"synthetic-token-portrait-bytes".to_vec();
        let img_hash = blake3::hash(&img_bytes).to_hex().to_string();
        let hidden_tok = TokenRecord {
            id: 50,
            scene_id: 1,
            label: String::from("Hidden Assassin"),
            x: 32.0,
            y: 32.0,
            size: 1.0,
            color: String::from("#ef4444"),
            actor_id: None,
            image_asset_hash: Some(img_hash.clone()),
            visible_to_players: false,
            health_bar: None,
        };
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Visibility Sync"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![],
            scenes: vec![],
            tokens: vec![hidden_tok.clone()],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, _host_ev_rx) = std_mpsc::channel();
        let (client_ev_tx, client_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});

        let (host, host_addr) = bind_host_with_preset(
            [88u8; 32],
            snapshot.clone(),
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();
        host.shared
            .publish_asset_blob(img_hash.clone(), img_bytes.clone())
            .await
            .unwrap();

        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_hidden_tok_cache_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);
        let (client_cmd_tx, mut client_cmd_rx) = tokio_mpsc::unbounded_channel();
        let client_task = tokio::spawn({
            let cache_dir = cache_dir.clone();
            async move {
                let _ = run_client_with_preset(
                    String::from("Player"),
                    String::from("#22c55e"),
                    [89u8; 32],
                    InviteTarget::Addr(host_addr),
                    cache_dir,
                    DEFAULT_CACHE_MAX_BYTES,
                    &mut client_cmd_rx,
                    client_ev_tx,
                    repaint,
                    false,
                )
                .await;
            }
        });

        let mut welcome_tokens = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        while tokio::time::Instant::now() < dl && welcome_tokens.is_none() {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    welcome_tokens = Some(snapshot.tokens);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(
            welcome_tokens.unwrap().is_empty(),
            "hidden tokens must be omitted from Welcome snapshot"
        );

        // Revealing the token publishes its portrait asset and TokenUpdated.
        let mut revealed = hidden_tok.clone();
        revealed.visible_to_players = true;
        {
            let mut snap = host.shared.snapshot.write().await;
            snap.tokens[0] = revealed.clone();
        }
        host.shared
            .broadcast_server_message(ServerBroadcast::TokenUpdated {
                token: revealed.clone(),
            })
            .await;

        let mut got_asset = false;
        let mut got_revealed = false;
        let dl2 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl2 && !(got_asset && got_revealed) {
            while let Ok(ev) = client_ev_rx.try_recv() {
                match ev {
                    NetEvent::AssetReady { hash, bytes } if hash == img_hash => {
                        assert_eq!(bytes, img_bytes);
                        got_asset = true;
                    }
                    NetEvent::ClientBroadcast(ServerBroadcast::TokenUpdated { token })
                        if token.id == 50 && token.visible_to_players =>
                    {
                        got_revealed = true;
                    }
                    _ => {}
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(got_asset && got_revealed);

        // Hiding the token sends TokenDeleted to connected clients.
        revealed.visible_to_players = false;
        {
            let mut snap = host.shared.snapshot.write().await;
            snap.tokens[0] = revealed.clone();
        }
        host.shared
            .broadcast_server_message(ServerBroadcast::TokenUpdated { token: revealed })
            .await;

        let mut got_deleted = false;
        let dl3 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl3 && !got_deleted {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::TokenDeleted { token_id }) = ev {
                    if token_id == 50 {
                        got_deleted = true;
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(got_deleted, "hiding a visible token must send TokenDeleted");

        let _ = client_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn public_targets_and_gm_targeted_challenges_filter_privately() {
        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_pub_targets_net_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);
        fs::create_dir_all(&cache_dir).unwrap();

        let alice_secret = [31u8; 32];
        let bob_secret = [32u8; 32];
        let alice_id = SecretKey::from_bytes(&alice_secret).public().to_string();
        let bob_id = SecretKey::from_bytes(&bob_secret).public().to_string();

        let alice_pc = ActorRecord {
            id: 1,
            name: String::from("Alice PC"),
            owner_peer_id: Some(alice_id.clone()),
            owner_name: Some(String::from("Alice")),
            sheet_json: String::from(r#"{"actor_kind":"pc","hp":20,"max_hp":20}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let bob_pc = ActorRecord {
            id: 2,
            name: String::from("Bob PC"),
            owner_peer_id: Some(bob_id.clone()),
            owner_name: Some(String::from("Bob")),
            sheet_json: String::from(r#"{"actor_kind":"pc","hp":18,"max_hp":18}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let visible_mon = ActorRecord {
            id: 3,
            name: String::from("Visible Beast"),
            owner_peer_id: None,
            owner_name: None,
            sheet_json: String::from(r#"{"actor_kind":"monster","hp":30,"max_hp":30}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let hidden_mon = ActorRecord {
            id: 4,
            name: String::from("Hidden Stalker"),
            owner_peer_id: None,
            owner_name: None,
            sheet_json: String::from(r#"{"actor_kind":"monster","hp":40,"max_hp":40}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };

        let ch_gm_only = OppositionChallenge {
            id: 10,
            target_actor_id: None,
            source_actor_id: Some(1),
            target_is_gm: true,
            label: String::from("Contest: Alice PC"),
            target: 15,
            summary: String::from("15"),
            pending_save: None,
        };
        let ch_alice = OppositionChallenge {
            id: 11,
            target_actor_id: Some(1),
            source_actor_id: Some(2),
            target_is_gm: false,
            label: String::from("Contest: Bob PC"),
            target: 14,
            summary: String::from("14"),
            pending_save: None,
        };

        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Public Targets"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![],
            scenes: vec![atelier_core::campaign::SceneRecord {
                id: 1,
                name: String::from("Crypt"),
                default_grid_size: 48.0,
                default_unit_per_cell: 5.0,
                default_unit_label: String::from("ft"),
                camera_center_x: None,
                camera_center_y: None,
                camera_zoom: None,
                placements: Vec::new(),
                fog: atelier_core::campaign::SceneFogOfWar::default(),
                overlays: atelier_core::campaign::SceneOverlays::default(),
            }],
            tokens: vec![
                atelier_core::campaign::TokenRecord {
                    id: 1,
                    scene_id: 1,
                    label: String::from("Visible Beast"),
                    x: 10.0,
                    y: 10.0,
                    size: 1.0,
                    color: String::from("#ef4444"),
                    actor_id: Some(3),
                    image_asset_hash: None,
                    visible_to_players: true,
                    health_bar: None,
                },
                atelier_core::campaign::TokenRecord {
                    id: 2,
                    scene_id: 1,
                    label: String::from("Hidden Stalker"),
                    x: 20.0,
                    y: 20.0,
                    size: 1.0,
                    color: String::from("#ef4444"),
                    actor_id: Some(4),
                    image_asset_hash: None,
                    visible_to_players: false,
                    health_bar: None,
                },
            ],
            log_entries: vec![],
            actors: vec![alice_pc, bob_pc, visible_mon, hidden_mon],
            system_config: None,
            opposition_queue: vec![ch_gm_only.clone(), ch_alice.clone()],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let (client_ev_tx, client_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [83u8; 32],
            snapshot.clone(),
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let (client_cmd_tx, mut client_cmd_rx) = tokio_mpsc::unbounded_channel();
        let client_task = tokio::spawn({
            let cache_dir = cache_dir.clone();
            async move {
                run_client_with_preset(
                    String::from("Alice"),
                    String::from("#22c55e"),
                    alice_secret,
                    InviteTarget::Addr(host_addr),
                    cache_dir,
                    1024 * 1024,
                    &mut client_cmd_rx,
                    client_ev_tx,
                    repaint,
                    false,
                )
                .await
            }
        });

        let mut welcome_snap = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        while tokio::time::Instant::now() < dl && welcome_snap.is_none() {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    welcome_snap = Some(*snapshot);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let ws = welcome_snap.expect("client must receive Welcome");
        let target_ids: Vec<i64> = ws.public_targets.iter().map(|t| t.actor_id).collect();
        assert_eq!(target_ids, vec![1, 2, 3]);
        assert!(!target_ids.contains(&4));
        assert_eq!(ws.opposition_queue.len(), 1);
        assert_eq!(ws.opposition_queue[0].id, 11);

        // Unowned actor ExecuteActorAction is rejected; owned actor succeeds.
        let sample_action = SheetAction {
            id: String::from("strike"),
            name: String::from("Strike"),
            category: String::from("attack"),
            activation: String::from("1 action"),
            range: String::from("5 ft."),
            attack_bonus: Some(5),
            attack_type: Some(String::from("melee_weapon")),
            save_ability: None,
            save_dc: None,
            save_half_on_success: false,
            damage_parts: vec![],
            healing_formula: None,
            uses_max: None,
            uses_remaining: None,
            recharge: None,
            description: String::new(),
            source_array_key: None,
            external_ref: None,
            spell_level: None,
            prepared: None,
            ritual: false,
            concentration: false,
            upcast_scaling: Vec::new(),
            upcast_note: None,
            attack_ability: None,
            attack_bonus_misc: None,
            damage_bonus_misc: None,
            source_item_id: None,
        };
        // Verify legacy ExecuteActorAction JSON without preferred_slot_is_pact deserializes cleanly.
        let legacy_req_json = serde_json::json!({
            "ExecuteActorAction": {
                "actor_id": 1,
                "action": sample_action,
                "target_actor_ids": [3],
                "roll_mode_id": "normal",
                "preferred_slot_level": 2
            }
        });
        let legacy_req: ClientRequest = serde_json::from_value(legacy_req_json).unwrap();
        assert!(matches!(
            legacy_req,
            ClientRequest::ExecuteActorAction {
                preferred_slot_is_pact: false,
                ..
            }
        ));

        let _ = client_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::ExecuteActorAction {
            actor_id: 2,
            action: Box::new(sample_action.clone()),
            target_actor_ids: vec![3],
            roll_mode_id: String::from("normal"),
            preferred_slot_level: None,
            preferred_slot_is_pact: false,
        }));
        let _ = client_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::ExecuteActorAction {
            actor_id: 1,
            action: Box::new(sample_action),
            target_actor_ids: vec![3],
            roll_mode_id: String::from("normal"),
            preferred_slot_level: Some(2),
            preferred_slot_is_pact: true,
        }));

        let mut got_reject = false;
        let mut got_exec = false;
        let dl2 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl2 && !(got_reject && got_exec) {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. }) = ev {
                    got_reject = true;
                }
            }
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::RemoteExecuteActorAction {
                    actor_id,
                    target_actor_ids,
                    preferred_slot_level,
                    preferred_slot_is_pact,
                    ..
                } = ev
                {
                    assert_eq!(actor_id, 1);
                    assert_eq!(target_actor_ids, vec![3]);
                    assert_eq!(preferred_slot_level, Some(2));
                    assert!(preferred_slot_is_pact);
                    got_exec = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(got_reject && got_exec);

        let _ = client_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn initiative_tracker_syncs_and_hides_hidden_enemies_from_peers() {
        use atelier_core::campaign::{extract_actor_kind, InitiativeEntry, InitiativeState};

        let alice_secret = [84u8; 32];
        let alice_peer_id = crate::protocol::peer_id_for_secret_key(&alice_secret);
        let alice_pc = ActorRecord {
            id: 1,
            name: String::from("Aria"),
            owner_peer_id: Some(alice_peer_id.clone()),
            owner_name: Some(String::from("Alice")),
            sheet_json: String::from(r#"{"actor_kind":"pc","dex":16}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let hidden_mon = ActorRecord {
            id: 2,
            name: String::from("Shadow Lurker"),
            owner_peer_id: None,
            owner_name: None,
            sheet_json: String::from(r#"{"actor_kind":"monster","dex":18}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_init_sync_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);

        let initial_init = InitiativeState {
            active: true,
            round: 1,
            active_entry_id: Some(20),
            entries: vec![
                InitiativeEntry {
                    id: 20,
                    actor_id: Some(2),
                    token_id: Some(11),
                    name: String::from("Shadow Lurker"),
                    initiative: 19,
                    tiebreaker: 4,
                    actor_kind: extract_actor_kind(&hidden_mon.sheet_json),
                    hidden_from_players: false,
                    sort_order: 0,
                },
                InitiativeEntry {
                    id: 10,
                    actor_id: Some(1),
                    token_id: Some(10),
                    name: String::from("Aria"),
                    initiative: 14,
                    tiebreaker: 3,
                    actor_kind: extract_actor_kind(&alice_pc.sheet_json),
                    hidden_from_players: false,
                    sort_order: 1,
                },
            ],
        };

        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Initiative Sync Host"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![],
            scenes: vec![SceneRecord {
                id: 1,
                name: String::from("Crypt"),
                default_grid_size: 64.0,
                default_unit_per_cell: 5.0,
                default_unit_label: String::from("ft"),
                camera_center_x: None,
                camera_center_y: None,
                camera_zoom: None,
                placements: Vec::new(),
                fog: atelier_core::campaign::SceneFogOfWar::default(),
                overlays: atelier_core::campaign::SceneOverlays::default(),
            }],
            tokens: vec![
                TokenRecord {
                    id: 10,
                    scene_id: 1,
                    label: String::from("Aria"),
                    x: 64.0,
                    y: 64.0,
                    size: 1.0,
                    color: String::from("#3b82f6"),
                    actor_id: Some(1),
                    image_asset_hash: None,
                    visible_to_players: true,
                    health_bar: None,
                },
                TokenRecord {
                    id: 11,
                    scene_id: 1,
                    label: String::from("Shadow Lurker"),
                    x: 128.0,
                    y: 64.0,
                    size: 1.0,
                    color: String::from("#ef4444"),
                    actor_id: Some(2),
                    image_asset_hash: None,
                    visible_to_players: false,
                    health_bar: None,
                },
            ],
            log_entries: vec![],
            actors: vec![alice_pc, hidden_mon],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: initial_init,
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let (client_ev_tx, client_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [85u8; 32],
            snapshot,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let (client_cmd_tx, mut client_cmd_rx) = tokio_mpsc::unbounded_channel();
        let client_task = tokio::spawn({
            let cache_dir = cache_dir.clone();
            async move {
                run_client_with_preset(
                    String::from("Alice"),
                    String::from("#22c55e"),
                    alice_secret,
                    InviteTarget::Addr(host_addr),
                    cache_dir,
                    1024 * 1024,
                    &mut client_cmd_rx,
                    client_ev_tx,
                    repaint,
                    false,
                )
                .await
            }
        });

        let mut welcome_init = None;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        while tokio::time::Instant::now() < dl && welcome_init.is_none() {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    welcome_init = Some(snapshot.initiative);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let wi = welcome_init.expect("client must receive Welcome initiative");
        assert!(wi.active);
        assert_eq!(wi.round, 1);
        assert_eq!(wi.active_entry_id, None);
        assert_eq!(wi.entries.len(), 1);
        assert_eq!(wi.entries[0].name, "Aria");

        // Player rolls initiative for own PC (allowed) and unowned monster (rejected).
        let _ = client_cmd_tx.send(ClientCommand::SendRequest(
            ClientRequest::RollActorInitiative {
                actor_id: 2,
                roll_mode_id: String::from("normal"),
            },
        ));
        let _ = client_cmd_tx.send(ClientCommand::SendRequest(
            ClientRequest::RollActorInitiative {
                actor_id: 1,
                roll_mode_id: String::from("advantage"),
            },
        ));

        let mut got_reject = false;
        let mut got_roll = false;
        let dl2 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl2 && !(got_reject && got_roll) {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. }) = ev {
                    got_reject = true;
                }
            }
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::RemoteRollActorInitiative {
                    actor_id,
                    roll_mode_id,
                    ..
                } = ev
                {
                    assert_eq!(actor_id, 1);
                    assert_eq!(roll_mode_id, "advantage");
                    got_roll = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(got_reject && got_roll);

        // Ending turn out of turn or for unowned actor is rejected while hidden monster holds turn.
        let _ = client_cmd_tx.send(ClientCommand::SendRequest(
            ClientRequest::EndActorTurn { actor_id: 2 },
        ));
        let _ = client_cmd_tx.send(ClientCommand::SendRequest(
            ClientRequest::EndActorTurn { actor_id: 1 },
        ));
        let mut early_rejects = 0usize;
        let dl_early = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl_early && early_rejects < 2 {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. }) = ev {
                    early_rejects += 1;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(early_rejects, 2);

        // Host broadcasts stepped turn onto Aria -> client receives active_entry_id == Some(10) and still no hidden entry.
        let mut stepped = host.shared.snapshot.read().await.initiative.clone();
        stepped.step_next_turn();
        assert_eq!(stepped.round, 1);
        assert_eq!(stepped.active_entry_id, Some(10));
        host.shared
            .broadcast_server_message(ServerBroadcast::InitiativeUpdated {
                initiative: stepped,
            })
            .await;

        let mut got_broadcast = None;
        let dl3 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl3 && got_broadcast.is_none() {
            while let Ok(ev) = client_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::InitiativeUpdated { initiative }) =
                    ev
                {
                    got_broadcast = Some(initiative);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let bi = got_broadcast.expect("client must receive InitiativeUpdated");
        assert_eq!(bi.active_entry_id, Some(10));
        assert_eq!(bi.entries.len(), 1);

        // Now Aria holds the active turn -> player EndActorTurn succeeds and notifies host.
        let _ = client_cmd_tx.send(ClientCommand::SendRequest(
            ClientRequest::EndActorTurn { actor_id: 1 },
        ));
        let mut got_end_turn = false;
        let dl4 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl4 && !got_end_turn {
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::RemoteEndActorTurn { actor_id, .. } = ev {
                    assert_eq!(actor_id, 1);
                    got_end_turn = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(got_end_turn);

        let _ = client_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn inventory_transfer_and_targeted_notifications_sync_privately() {
        use atelier_core::inventory::CurrencyWallet;

        let alice_secret = [86u8; 32];
        let alice_peer = crate::protocol::peer_id_for_secret_key(&alice_secret);
        let bob_secret = [87u8; 32];
        let bob_peer = crate::protocol::peer_id_for_secret_key(&bob_secret);

        let alice_pc = ActorRecord {
            id: 1,
            name: String::from("Alice"),
            owner_peer_id: Some(alice_peer.clone()),
            owner_name: None,
            sheet_json: String::from("{}"),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let bob_pc = ActorRecord {
            id: 2,
            name: String::from("Bob"),
            owner_peer_id: Some(bob_peer.clone()),
            owner_name: None,
            sheet_json: String::from("{}"),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Inventory Net Host"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![alice_pc, bob_pc],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let (alice_ev_tx, alice_ev_rx) = std_mpsc::channel();
        let (bob_ev_tx, bob_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [89u8; 32],
            snapshot,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let cache_a = std::env::temp_dir().join(format!("rpg_inv_a_{}", std::process::id()));
        let cache_b = std::env::temp_dir().join(format!("rpg_inv_b_{}", std::process::id()));
        let _ = fs::remove_dir_all(&cache_a);
        let _ = fs::remove_dir_all(&cache_b);

        let (cmd_a_tx, mut cmd_a_rx) = tokio_mpsc::unbounded_channel();
        let (cmd_b_tx, mut cmd_b_rx) = tokio_mpsc::unbounded_channel();
        let addr_a = host_addr.clone();
        let addr_b = host_addr;
        let rep_a = repaint.clone();
        let rep_b = repaint;
        let ca_clone = cache_a.clone();
        let cb_clone = cache_b.clone();
        let task_a = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Alice"),
                String::from("#22c55e"),
                alice_secret,
                InviteTarget::Addr(addr_a),
                ca_clone,
                1024 * 1024,
                &mut cmd_a_rx,
                alice_ev_tx,
                rep_a,
                false,
            )
            .await
        });
        let task_b = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Bob"),
                String::from("#3b82f6"),
                bob_secret,
                InviteTarget::Addr(addr_b),
                cb_clone,
                1024 * 1024,
                &mut cmd_b_rx,
                bob_ev_tx,
                rep_b,
                false,
            )
            .await
        });

        let wait_connect = |rx: &std_mpsc::Receiver<NetEvent>| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while std::time::Instant::now() < deadline {
                while let Ok(ev) = rx.try_recv() {
                    if matches!(ev, NetEvent::ClientConnected { .. }) {
                        return true;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            false
        };
        assert!(wait_connect(&alice_ev_rx));
        assert!(wait_connect(&bob_ev_rx));

        // Send targeted notification only to Alice -> Bob must never see it.
        host.shared
            .broadcast_server_message(ServerBroadcast::Notification {
                target_peer_id: Some(alice_peer),
                title: String::from("Item Received"),
                body: String::from("GM gave Potion to Alice"),
            })
            .await;

        let mut alice_got = false;
        let mut bob_got = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
        while tokio::time::Instant::now() < dl && !alice_got {
            while let Ok(ev) = alice_ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::Notification { title, .. }) = ev {
                    if title == "Item Received" {
                        alice_got = true;
                    }
                }
            }
            while let Ok(ev) = bob_ev_rx.try_recv() {
                if matches!(
                    ev,
                    NetEvent::ClientBroadcast(ServerBroadcast::Notification { .. })
                ) {
                    bob_got = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(alice_got);
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        while let Ok(ev) = bob_ev_rx.try_recv() {
            if matches!(
                ev,
                NetEvent::ClientBroadcast(ServerBroadcast::Notification { .. })
            ) {
                bob_got = true;
            }
        }
        assert!(!bob_got, "Bob should not receive Alice's private notification");

        // Bob tries transferring from Alice (rejected); Alice transfers 5 gp to Bob (accepted).
        let _ = cmd_b_tx.send(ClientCommand::SendRequest(
            ClientRequest::TransferInventory {
                from_actor_id: 1,
                to_actor_id: 2,
                item_id: None,
                quantity: 0,
                currency: Some(CurrencyWallet {
                    gp: 5,
                    ..Default::default()
                }),
            },
        ));
        let _ = cmd_a_tx.send(ClientCommand::SendRequest(
            ClientRequest::TransferInventory {
                from_actor_id: 1,
                to_actor_id: 2,
                item_id: None,
                quantity: 0,
                currency: Some(CurrencyWallet {
                    gp: 5,
                    ..Default::default()
                }),
            },
        ));

        let mut bob_rejected = false;
        let mut host_got_transfer = false;
        let dl2 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl2 && !(bob_rejected && host_got_transfer) {
            while let Ok(ev) = bob_ev_rx.try_recv() {
                if matches!(ev, NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. })) {
                    bob_rejected = true;
                }
            }
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::RemoteTransferInventory {
                    from_actor_id,
                    to_actor_id,
                    currency: Some(w),
                    ..
                } = ev
                {
                    assert_eq!(from_actor_id, 1);
                    assert_eq!(to_actor_id, 2);
                    assert_eq!(w.gp, 5);
                    host_got_transfer = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(bob_rejected && host_got_transfer);

        let _ = cmd_a_tx.send(ClientCommand::Disconnect);
        let _ = cmd_b_tx.send(ClientCommand::Disconnect);
        let _ = task_a.await;
        let _ = task_b.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_a);
        let _ = fs::remove_dir_all(&cache_b);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn campaign_metadata_updated_and_roll_fulfilled_route_correctly() {
        use atelier_core::importers::ddb_gamelog::{
            DdbRollContext, DdbRollKind, DdbRollRequest, DdbRollType, roll_entry_from_outcome,
        };

        let alice_secret = [95u8; 32];
        let alice_peer = crate::protocol::peer_id_for_secret_key(&alice_secret);
        let bob_secret = [96u8; 32];

        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Northwind Keep"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, _host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [97u8; 32],
            snapshot,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let cache_a = std::env::temp_dir().join(format!(
            "rpg_atelier_ddb_route_a_{}",
            std::process::id()
        ));
        let cache_b = std::env::temp_dir().join(format!(
            "rpg_atelier_ddb_route_b_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_a);
        let _ = fs::remove_dir_all(&cache_b);

        let (cmd_a_tx, mut cmd_a_rx) = tokio_mpsc::unbounded_channel();
        let (ev_a_tx, ev_a_rx) = std_mpsc::channel();
        let task_a = tokio::spawn({
            let cache_a = cache_a.clone();
            let addr = host_addr.clone();
            let repaint = repaint.clone();
            async move {
                run_client_with_preset(
                    String::from("Alice"),
                    String::from("#22c55e"),
                    alice_secret,
                    InviteTarget::Addr(addr),
                    cache_a,
                    1024 * 1024,
                    &mut cmd_a_rx,
                    ev_a_tx,
                    repaint,
                    false,
                )
                .await
            }
        });

        let mut a_connected = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && !a_connected {
            while let Ok(ev) = ev_a_rx.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    assert_eq!(snapshot.metadata.ddb_campaign_id, None);
                    a_connected = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(a_connected);

        let updated_meta = CampaignMetadata {
            id: 1,
            name: String::from("Northwind Keep"),
            created_at: 1,
            system_id: String::from(DEFAULT_SYSTEM_ID),
            ddb_campaign_id: Some(884201),
        };
        host.shared
            .broadcast_server_message(ServerBroadcast::CampaignMetadataUpdated {
                metadata: updated_meta.clone(),
            })
            .await;

        let mut a_got_meta = false;
        let dl2 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl2 && !a_got_meta {
            while let Ok(ev) = ev_a_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::CampaignMetadataUpdated {
                    metadata,
                }) = ev
                {
                    assert_eq!(metadata.ddb_campaign_id, Some(884201));
                    a_got_meta = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(a_got_meta);

        // Connect Bob after update: Welcome must carry ddb_campaign_id.
        let (cmd_b_tx, mut cmd_b_rx) = tokio_mpsc::unbounded_channel();
        let (ev_b_tx, ev_b_rx) = std_mpsc::channel();
        let task_b = tokio::spawn({
            let cache_b = cache_b.clone();
            let addr = host_addr.clone();
            async move {
                run_client_with_preset(
                    String::from("Bob"),
                    String::from("#3b82f6"),
                    bob_secret,
                    InviteTarget::Addr(addr),
                    cache_b,
                    1024 * 1024,
                    &mut cmd_b_rx,
                    ev_b_tx,
                    repaint,
                    false,
                )
                .await
            }
        });

        let mut b_connected = false;
        let dl3 = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl3 && !b_connected {
            while let Ok(ev) = ev_b_rx.try_recv() {
                if let NetEvent::ClientConnected { snapshot, .. } = ev {
                    assert_eq!(snapshot.metadata.ddb_campaign_id, Some(884201));
                    b_connected = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(b_connected);

        let out = atelier_core::dice::evaluate("1d20+3").unwrap();
        let entry = roll_entry_from_outcome(&out, DdbRollType::Check, DdbRollKind::None);
        let req = DdbRollRequest::new(String::from("Perception"), vec![entry], DdbRollContext::default());
        host.shared
            .broadcast_server_message(ServerBroadcast::RollFulfilled {
                target_peer_id: alice_peer.clone(),
                actor_id: Some(7),
                request: req.clone(),
            })
            .await;

        let mut a_got_roll = false;
        let mut b_got_roll = false;
        let dl4 = tokio::time::Instant::now() + std::time::Duration::from_millis(800);
        while tokio::time::Instant::now() < dl4 {
            while let Ok(ev) = ev_a_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::RollFulfilled {
                    actor_id,
                    request,
                    ..
                }) = ev
                {
                    assert_eq!(actor_id, Some(7));
                    assert_eq!(request.roll_id, req.roll_id);
                    a_got_roll = true;
                }
            }
            while let Ok(ev) = ev_b_rx.try_recv() {
                if matches!(ev, NetEvent::ClientBroadcast(ServerBroadcast::RollFulfilled { .. })) {
                    b_got_roll = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(a_got_roll, "target peer Alice must receive RollFulfilled");
        assert!(!b_got_roll, "other peer Bob must never receive Alice's RollFulfilled");

        let _ = cmd_a_tx.send(ClientCommand::Disconnect);
        let _ = cmd_b_tx.send(ClientCommand::Disconnect);
        let _ = task_a.await;
        let _ = task_b.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_a);
        let _ = fs::remove_dir_all(&cache_b);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn submit_external_roll_validates_fields_and_actor_ownership() {
        let alice_secret = [17u8; 32];
        let alice_peer = crate::protocol::peer_id_for_secret_key(&alice_secret);
        let snap = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Northwind Keep"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: Some(884201),
            },
            active_scene_id: None,
            maps: vec![],
            scenes: vec![],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![
                ActorRecord {
                    id: 42,
                    name: String::from("Kestrel"),
                    owner_peer_id: Some(alice_peer.clone()),
                    owner_name: Some(String::from("Alice")),
                    sheet_json: String::from("{}"),
                    rev: 1,
                    vault_linked: false,
                    created_at: 1,
                    updated_at: 1,
                },
                ActorRecord {
                    id: 99,
                    name: String::from("Rowan"),
                    owner_peer_id: Some(String::from("other-peer")),
                    owner_name: Some(String::from("Bob")),
                    sheet_json: String::from("{}"),
                    rev: 1,
                    vault_linked: false,
                    created_at: 1,
                    updated_at: 1,
                },
            ],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [18u8; 32],
            snap,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();
        let cache = std::env::temp_dir().join(format!(
            "rpg_atelier_ext_roll_alice_{}",
            std::process::id()
        ));

        let (cmd_tx, mut cmd_rx) = tokio_mpsc::unbounded_channel();
        let (ev_tx, ev_rx) = std_mpsc::channel();
        let client_task = tokio::spawn({
            let cache = cache.clone();
            async move {
                let res = run_client_with_preset(
                    String::from("Alice"),
                    String::from("#22c55e"),
                    alice_secret,
                    InviteTarget::Addr(host_addr),
                    cache,
                    1024 * 1024,
                    &mut cmd_rx,
                    ev_tx,
                    repaint,
                    false,
                )
                .await;
                if let Err(err) = &res {
                    eprintln!("client error: {err}");
                }
                res
            }
        });

        let mut connected = false;
        let dl = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < dl && !connected {
            while let Ok(ev) = ev_rx.try_recv() {
                if matches!(ev, NetEvent::ClientConnected { .. }) {
                    connected = true;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        if !connected {
            let _ = cmd_tx.send(ClientCommand::Disconnect);
            let _ = client_task.await;
            let _ = host.router.shutdown().await;
            panic!("client failed to connect");
        }

        // 1. Owned actor roll succeeds.
        let _ = cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SubmitExternalRoll {
            event_id: String::from("evt-owned-1"),
            actor_id: Some(42),
            actor_name: String::from("Kestrel"),
            summary: String::from("[Stealth Check (DDB)] 19 | Dice: 1d20[15] + 4"),
            source: String::from("web"),
        }));
        // 2. Freeform roll succeeds.
        let _ = cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SubmitExternalRoll {
            event_id: String::from("evt-free-2"),
            actor_id: None,
            actor_name: String::from("Alice"),
            summary: String::from("[Roll (DDB)] 12 | Dice: 1d20[12]"),
            source: String::from("web"),
        }));
        // 3. Blank event_id rejected.
        let _ = cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SubmitExternalRoll {
            event_id: String::from("   "),
            actor_id: None,
            actor_name: String::from("Alice"),
            summary: String::from("12"),
            source: String::from("web"),
        }));
        // 4. Oversized summary rejected.
        let _ = cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SubmitExternalRoll {
            event_id: String::from("evt-big"),
            actor_id: None,
            actor_name: String::from("Alice"),
            summary: "x".repeat(1025),
            source: String::from("web"),
        }));
        // 5. Unowned actor rejected.
        let _ = cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SubmitExternalRoll {
            event_id: String::from("evt-unowned"),
            actor_id: Some(99),
            actor_name: String::from("Rowan"),
            summary: String::from("[Stealth (DDB)] 11"),
            source: String::from("web"),
        }));

        let mut accepted = Vec::new();
        let mut rejections = Vec::new();
        let dl2 = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
        while tokio::time::Instant::now() < dl2 && (accepted.len() < 2 || rejections.len() < 3) {
            while let Ok(ev) = host_ev_rx.try_recv() {
                if let NetEvent::RemoteSubmitExternalRoll { event_id, actor_id, .. } = ev {
                    accepted.push((event_id, actor_id));
                }
            }
            while let Ok(ev) = ev_rx.try_recv() {
                if let NetEvent::ClientBroadcast(ServerBroadcast::Rejected { reason }) = ev {
                    rejections.push(reason);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }

        assert_eq!(
            accepted,
            vec![
                (String::from("evt-owned-1"), Some(42)),
                (String::from("evt-free-2"), None),
            ]
        );
        assert_eq!(rejections.len(), 3);
        assert!(rejections.iter().filter(|r| r.contains("invalid")).count() == 2);
        assert!(rejections.iter().any(|r| r.contains("do not own")));

        let _ = cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache);
    }

    #[tokio::test]
    async fn multi_map_welcome_streams_all_active_assets_and_replicates_map_and_scene_updates() {
        let n = NET_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_multi_map_net_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);
        let b1 = b"map-one-bytes".to_vec();
        let b2 = b"map-two-bytes".to_vec();
        let b_unused = b"map-unused-bytes".to_vec();
        let h1 = blake3::hash(&b1).to_hex().to_string();
        let h2 = blake3::hash(&b2).to_hex().to_string();
        let h_unused = blake3::hash(&b_unused).to_hex().to_string();

        let map1 = MapRecord {
            id: 1,
            name: String::from("Tavern Hall"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Square,
            grid_size: 64.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            asset_hash: h1.clone(),
            width: 800,
            height: 600,
        };
        let map2 = MapRecord {
            id: 2,
            name: String::from("Sunspire Overlook"),
            map_kind: MapKind::World,
            grid_kind: GridKind::None,
            grid_size: 64.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 1.0,
            unit_label: String::from("zone"),
            asset_hash: h2.clone(),
            width: 400,
            height: 300,
        };
        let map_unused = MapRecord {
            id: 3,
            name: String::from("Unused Vault"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Hex,
            grid_size: 48.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            asset_hash: h_unused.clone(),
            width: 500,
            height: 500,
        };
        let scene1 = SceneRecord {
            id: 10,
            name: String::from("Tavern Hall"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: vec![
                atelier_core::campaign::SceneMapPlacement::from_map(
                    101, 10, &map1, 0.0, 0.0, 1.0, 0,
                ),
                atelier_core::campaign::SceneMapPlacement::from_map(
                    102, 10, &map2, 848.0, 0.0, 1.0, 1,
                ),
            ],
            fog: atelier_core::campaign::SceneFogOfWar::default(),
            overlays: atelier_core::campaign::SceneOverlays::default(),
        };
        let scene2 = SceneRecord {
            id: 20,
            name: String::from("Lower Vault"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: vec![],
            fog: atelier_core::campaign::SceneFogOfWar::default(),
            overlays: atelier_core::campaign::SceneOverlays::default(),
        };
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Multi Map Net"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(10),
            maps: vec![map1.clone(), map2, map_unused],
            scenes: vec![scene1.clone(), scene2],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let (host_ev_tx, _host_ev_rx) = std_mpsc::channel();
        let (client_ev_tx, client_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});

        let (host, host_addr) = bind_host_with_preset(
            [17u8; 32],
            snapshot,
            vec![
                (h1.clone(), b1.clone()),
                (h2.clone(), b2.clone()),
                (h_unused.clone(), b_unused),
            ],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let (client_cmd_tx, mut client_cmd_rx) = tokio_mpsc::unbounded_channel();
        let client_cache = cache_dir.clone();
        let client_task = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Kestrel"),
                String::from("#3b82f6"),
                [29u8; 32],
                InviteTarget::Addr(host_addr),
                client_cache,
                1024 * 1024,
                &mut client_cmd_rx,
                client_ev_tx,
                repaint,
                false,
            )
            .await
        });

        let mut connected_hashes = Vec::new();
        let mut ready_hashes = std::collections::HashSet::new();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        while ready_hashes.len() < 2 && tokio::time::Instant::now() < deadline {
            if let Ok(ev) = client_ev_rx.recv_timeout(std::time::Duration::from_millis(25)) {
                match ev {
                    NetEvent::ClientConnected { active_assets, .. } => {
                        connected_hashes = active_assets
                            .into_iter()
                            .map(|a| a.asset_hash)
                            .collect();
                    }
                    NetEvent::AssetReady { hash, bytes } => {
                        if hash == h1 {
                            assert_eq!(bytes, b1);
                        } else if hash == h2 {
                            assert_eq!(bytes, b2);
                        }
                        ready_hashes.insert(hash);
                    }
                    _ => {}
                }
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(connected_hashes, vec![h1.clone(), h2.clone()]);
        assert!(ready_hashes.contains(&h1));
        assert!(ready_hashes.contains(&h2));
        assert!(!ready_hashes.contains(&h_unused));

        // Broadcast library map update, per-placement grid edit + move, map delete, and scene delete.
        let mut updated_map = map1.clone();
        updated_map.name = String::from("Main Hall Revised");
        host.shared
            .broadcast_all(WireMessage::Broadcast(ServerBroadcast::MapUpserted {
                map: updated_map.clone(),
                asset: None,
            }))
            .await;
        let mut moved_scene = scene1.clone();
        moved_scene.placements[0].x = 40.0;
        moved_scene.placements[0].scale = 1.5;
        moved_scene.placements[0].grid_kind = GridKind::Hex;
        moved_scene.placements[0].grid_size = 72.0;
        host.shared
            .broadcast_all(WireMessage::Broadcast(ServerBroadcast::SceneUpdated {
                scene: moved_scene.clone(),
                active_assets: host.shared.refresh_active_assets().await,
            }))
            .await;
        host.shared
            .broadcast_all(WireMessage::Broadcast(ServerBroadcast::MapDeleted {
                map_id: 2,
            }))
            .await;
        host.shared
            .broadcast_all(WireMessage::Broadcast(ServerBroadcast::SceneDeleted {
                scene_id: 20,
                active_scene_id: 10,
                active_assets: host.shared.refresh_active_assets().await,
            }))
            .await;

        let mut saw_map_upsert = false;
        let mut saw_scene_update = false;
        let mut saw_map_delete = false;
        let mut saw_scene_delete = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        while !(saw_map_upsert && saw_scene_update && saw_map_delete && saw_scene_delete)
            && tokio::time::Instant::now() < deadline
        {
            if let Ok(NetEvent::ClientBroadcast(msg)) =
                client_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                match msg {
                    ServerBroadcast::MapUpserted { map, .. } if map.id == 1 => {
                        assert_eq!(map.name, "Main Hall Revised");
                        saw_map_upsert = true;
                    }
                    ServerBroadcast::SceneUpdated { scene, .. } if scene.id == 10 => {
                        assert!((scene.placements[0].x - 40.0).abs() < 1e-4);
                        assert!((scene.placements[0].scale - 1.5).abs() < 1e-4);
                        assert_eq!(scene.placements[0].grid_kind, GridKind::Hex);
                        assert!((scene.placements[0].grid_size - 72.0).abs() < 1e-4);
                        saw_scene_update = true;
                    }
                    ServerBroadcast::MapDeleted { map_id } if map_id == 2 => {
                        saw_map_delete = true;
                    }
                    ServerBroadcast::SceneDeleted {
                        scene_id,
                        active_scene_id,
                        ..
                    } if scene_id == 20 && active_scene_id == 10 => {
                        saw_scene_delete = true;
                    }
                    _ => {}
                }
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_map_upsert && saw_scene_update && saw_map_delete && saw_scene_delete);

        let _ = client_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    fn tiny_png_bytes() -> Vec<u8> {
        // Valid 1x1 RGBA PNG.
        vec![
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99,
            0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ]
    }

    fn sample_scene(id: i64, name: &str) -> SceneRecord {
        SceneRecord {
            id,
            name: String::from(name),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: vec![],
            fog: atelier_core::campaign::SceneFogOfWar::default(),
            overlays: atelier_core::campaign::SceneOverlays::default(),
        }
    }

    #[tokio::test]
    async fn co_gm_live_promote_revoke_resyncs_visibility_and_blocks_revoked_actions() {
        let n = NET_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_cogm_live_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);
        let peer_key = [44u8; 32];
        let peer_id = crate::protocol::peer_id_for_secret_key(&peer_key);

        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Co-GM Live"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![],
            scenes: vec![sample_scene(1, "Keep")],
            tokens: vec![
                TokenRecord {
                    id: 1,
                    scene_id: 1,
                    label: String::from("Hero"),
                    x: 0.0,
                    y: 0.0,
                    size: 1.0,
                    color: String::from("#3b82f6"),
                    actor_id: Some(1),
                    image_asset_hash: None,
                    visible_to_players: true,
                    health_bar: None,
                },
                TokenRecord {
                    id: 2,
                    scene_id: 1,
                    label: String::from("Hidden Stalker"),
                    x: 10.0,
                    y: 10.0,
                    size: 1.0,
                    color: String::from("#ef4444"),
                    actor_id: Some(2),
                    image_asset_hash: None,
                    visible_to_players: false,
                    health_bar: None,
                },
            ],
            log_entries: vec![],
            actors: vec![
                ActorRecord {
                    id: 1,
                    name: String::from("Kestrel"),
                    owner_peer_id: Some(peer_id.clone()),
                    owner_name: Some(String::from("Kestrel")),
                    sheet_json: r#"{"hp":18,"max_hp":24,"actor_kind":"pc"}"#.into(),
                    rev: 1,
                    vault_linked: false,
                    created_at: 1,
                    updated_at: 1,
                },
                ActorRecord {
                    id: 2,
                    name: String::from("Shadow Scout"),
                    owner_peer_id: None,
                    owner_name: None,
                    sheet_json: r#"{"hp":12,"max_hp":30,"actor_kind":"monster"}"#.into(),
                    rev: 1,
                    vault_linked: false,
                    created_at: 1,
                    updated_at: 1,
                },
            ],
            system_config: None,
            opposition_queue: vec![atelier_core::campaign::OppositionChallenge {
                id: 9,
                target_actor_id: None,
                source_actor_id: Some(1),
                target_is_gm: true,
                label: String::from("GM Contest"),
                target: 14,
                summary: String::from("14"),
                pending_save: None,
            }],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState {
                active: true,
                round: 2,
                active_entry_id: Some(20),
                entries: vec![atelier_core::campaign::InitiativeEntry {
                    id: 20,
                    actor_id: Some(2),
                    token_id: Some(2),
                    name: String::from("Shadow Scout"),
                    initiative: 17,
                    tiebreaker: 2,
                    actor_kind: String::from("monster"),
                    hidden_from_players: true,
                    sort_order: 0,
                }],
            },
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let (client_ev_tx, client_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset(
            [12u8; 32],
            snapshot,
            vec![],
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();
        *host.shared.draft_conflicts.write().await = vec![PendingDraftConflict {
            actor_id: 1,
            peer_id: peer_id.clone(),
            peer_nickname: String::from("Kestrel"),
            base_rev: 1,
            base_name: String::from("Kestrel"),
            base_sheet_json: String::from("{}"),
            draft_name: String::from("Kestrel"),
            draft_sheet_json: String::from(r#"{"hp":20}"#),
            server_rev: 2,
        }];

        let (client_cmd_tx, mut client_cmd_rx) = tokio_mpsc::unbounded_channel();
        let client_cache = cache_dir.clone();
        let client_task = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Kestrel"),
                String::from("#22c55e"),
                peer_key,
                InviteTarget::Addr(host_addr),
                client_cache,
                1024 * 1024,
                &mut client_cmd_rx,
                client_ev_tx,
                repaint,
                false,
            )
            .await
        });

        // Initial connection joins as standard Player (hidden items stripped).
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut saw_welcome = false;
        while !saw_welcome && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientConnected { snapshot, peers, .. }) =
                client_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert_eq!(snapshot.tokens.len(), 1);
                assert_eq!(snapshot.actors.len(), 1);
                assert!(snapshot.opposition_queue.is_empty());
                assert!(snapshot.initiative.entries.is_empty());
                assert!(peers.iter().find(|p| p.id == peer_id).is_some_and(|p| !p.is_co_gm));
                saw_welcome = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_welcome);

        // Unauthorized GmAction before promotion must be rejected.
        let _ = client_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::GmAction(
            Box::new(GmActionRequest::CreateScene {
                name: String::from("Blocked"),
            }),
        )));
        let mut saw_reject = false;
        let mut seen_events = Vec::new();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_reject && tokio::time::Instant::now() < deadline {
            if let Ok(ev) = client_ev_rx.recv_timeout(std::time::Duration::from_millis(25)) {
                if matches!(ev, NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. })) {
                    saw_reject = true;
                } else {
                    seen_events.push(format!("{ev:?}"));
                }
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_reject, "never saw Rejected; saw: {seen_events:?}");

        // Promote live -> receives unsanitized SnapshotReplaced + DraftConflictsUpdated.
        apply_set_co_gm(&host.shared, peer_id.clone(), true).await;
        let (mut saw_promoted_snap, mut saw_conflicts) = (false, false);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !(saw_promoted_snap && saw_conflicts) && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(msg)) =
                client_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                match msg {
                    ServerBroadcast::SnapshotReplaced {
                        snapshot,
                        role_is_co_gm,
                        ..
                    } if role_is_co_gm => {
                        assert_eq!(snapshot.tokens.len(), 2);
                        assert_eq!(snapshot.actors.len(), 2);
                        assert_eq!(snapshot.opposition_queue.len(), 1);
                        assert_eq!(snapshot.initiative.entries.len(), 1);
                        let hidden_hp = snapshot
                            .tokens
                            .iter()
                            .find(|t| t.id == 2)
                            .unwrap()
                            .health_bar
                            .as_ref()
                            .unwrap();
                        assert_eq!(hidden_hp.current, Some(12));
                        assert_eq!(hidden_hp.max, Some(30));
                        saw_promoted_snap = true;
                    }
                    ServerBroadcast::DraftConflictsUpdated { conflicts } => {
                        assert_eq!(conflicts.len(), 1);
                        saw_conflicts = true;
                    }
                    _ => {}
                }
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_promoted_snap && saw_conflicts);

        // Promoted Co-GM GmAction succeeds and reaches host.
        let _ = client_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::GmAction(
            Box::new(GmActionRequest::CreateScene {
                name: String::from("Allowed Hall"),
            }),
        )));
        let mut saw_gm_action = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_gm_action && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::RemoteGmAction {
                peer_id: got_pid,
                action,
                ..
            }) = host_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert_eq!(got_pid, peer_id);
                assert!(matches!(*action, GmActionRequest::CreateScene { ref name } if name == "Allowed Hall"));
                saw_gm_action = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_gm_action);

        // Revoke live -> receives sanitized SnapshotReplaced, empty conflicts, and blocks new GmAction.
        apply_set_co_gm(&host.shared, peer_id.clone(), false).await;
        let (mut saw_revoked_snap, mut saw_empty_conflicts) = (false, false);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !(saw_revoked_snap && saw_empty_conflicts) && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(msg)) =
                client_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                match msg {
                    ServerBroadcast::SnapshotReplaced {
                        snapshot,
                        role_is_co_gm,
                        ..
                    } if !role_is_co_gm => {
                        assert_eq!(snapshot.tokens.len(), 1);
                        assert_eq!(snapshot.actors.len(), 1);
                        assert!(snapshot.opposition_queue.is_empty());
                        assert!(snapshot.initiative.entries.is_empty());
                        saw_revoked_snap = true;
                    }
                    ServerBroadcast::DraftConflictsUpdated { conflicts } => {
                        assert!(conflicts.is_empty());
                        saw_empty_conflicts = true;
                    }
                    _ => {}
                }
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_revoked_snap && saw_empty_conflicts);

        let _ = client_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::GmAction(
            Box::new(GmActionRequest::CreateScene {
                name: String::from("Revoked Hall"),
            }),
        )));
        let mut saw_reject_after_revoke = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_reject_after_revoke && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. })) =
                client_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                saw_reject_after_revoke = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_reject_after_revoke);

        let _ = client_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test]
    async fn persisted_co_gm_reconnects_with_gm_visibility_while_player_stays_restricted() {
        let n = NET_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let cache_a = std::env::temp_dir().join(format!(
            "rpg_atelier_cogm_reconn_a_{}_{n}",
            std::process::id()
        ));
        let cache_b = std::env::temp_dir().join(format!(
            "rpg_atelier_cogm_reconn_b_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_a);
        let _ = fs::remove_dir_all(&cache_b);
        let co_gm_key = [61u8; 32];
        let co_gm_id = crate::protocol::peer_id_for_secret_key(&co_gm_key);
        let player_key = [62u8; 32];
        let player_id = crate::protocol::peer_id_for_secret_key(&player_key);

        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Persisted Co-GM"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![],
            scenes: vec![sample_scene(1, "Keep")],
            tokens: vec![TokenRecord {
                id: 5,
                scene_id: 1,
                label: String::from("Secret Trap"),
                x: 0.0,
                y: 0.0,
                size: 1.0,
                color: String::from("#ef4444"),
                actor_id: None,
                image_asset_hash: None,
                visible_to_players: false,
                health_bar: None,
            }],
            log_entries: vec![],
            actors: vec![ActorRecord {
                id: 3,
                name: String::from("Secret Boss"),
                owner_peer_id: None,
                owner_name: None,
                sheet_json: r#"{"hp":50,"max_hp":50,"actor_kind":"monster"}"#.into(),
                rev: 1,
                vault_linked: false,
                created_at: 1,
                updated_at: 1,
            }],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };

        let mut initial_co_gms = HashSet::new();
        initial_co_gms.insert(co_gm_id.clone());
        let (host_ev_tx, _host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset_and_co_gms(
            [13u8; 32],
            snapshot,
            vec![],
            initial_co_gms,
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let (cogm_ev_tx, cogm_ev_rx) = std_mpsc::channel();
        let (cogm_cmd_tx, mut cogm_cmd_rx) = tokio_mpsc::unbounded_channel();
        let addr_a = host_addr.clone();
        let rp_a = repaint.clone();
        let task_a = tokio::spawn(async move {
            run_client_with_preset(
                String::from("HelperGM"),
                String::from("#eab308"),
                co_gm_key,
                InviteTarget::Addr(addr_a),
                cache_a,
                1024 * 1024,
                &mut cogm_cmd_rx,
                cogm_ev_tx,
                rp_a,
                false,
            )
            .await
        });

        let (pl_ev_tx, pl_ev_rx) = std_mpsc::channel();
        let (pl_cmd_tx, mut pl_cmd_rx) = tokio_mpsc::unbounded_channel();
        let task_b = tokio::spawn(async move {
            run_client_with_preset(
                String::from("RegularPlayer"),
                String::from("#3b82f6"),
                player_key,
                InviteTarget::Addr(host_addr),
                cache_b,
                1024 * 1024,
                &mut pl_cmd_rx,
                pl_ev_tx,
                repaint,
                false,
            )
            .await
        });

        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        let (mut cogm_ok, mut pl_ok) = (false, false);
        while !(cogm_ok && pl_ok) && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientConnected { snapshot, peers, .. }) =
                cogm_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert_eq!(snapshot.tokens.len(), 1);
                assert_eq!(snapshot.actors.len(), 1);
                assert!(peers
                    .iter()
                    .find(|p| p.id == co_gm_id)
                    .is_some_and(|p| p.is_co_gm));
                cogm_ok = true;
            }
            if let Ok(NetEvent::ClientConnected { snapshot, peers, .. }) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert!(snapshot.tokens.is_empty());
                assert!(snapshot.actors.is_empty());
                assert!(peers
                    .iter()
                    .find(|p| p.id == player_id)
                    .is_some_and(|p| !p.is_co_gm));
                pl_ok = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(cogm_ok && pl_ok);

        let _ = cogm_cmd_tx.send(ClientCommand::Disconnect);
        let _ = pl_cmd_tx.send(ClientCommand::Disconnect);
        let _ = task_a.await;
        let _ = task_b.await;
        let _ = host.router.shutdown().await;
    }

    #[tokio::test]
    async fn co_gm_asset_upload_succeeds_and_rejects_unauthorized_oversized_and_bad_hash() {
        let n = NET_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let cache_a = std::env::temp_dir().join(format!(
            "rpg_atelier_cogm_up_a_{}_{n}",
            std::process::id()
        ));
        let cache_b = std::env::temp_dir().join(format!(
            "rpg_atelier_cogm_up_b_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_a);
        let _ = fs::remove_dir_all(&cache_b);
        let co_gm_key = [71u8; 32];
        let co_gm_id = crate::protocol::peer_id_for_secret_key(&co_gm_key);
        let player_key = [72u8; 32];

        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Upload Test"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![],
            scenes: vec![sample_scene(1, "Arena")],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };
        let mut initial_co_gms = HashSet::new();
        initial_co_gms.insert(co_gm_id.clone());
        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let repaint: RepaintFn = Arc::new(|| {});
        let (host, host_addr) = bind_host_with_preset_and_co_gms(
            [14u8; 32],
            snapshot,
            vec![],
            initial_co_gms,
            host_ev_tx,
            repaint.clone(),
            false,
        )
        .await
        .unwrap();

        let (cogm_ev_tx, cogm_ev_rx) = std_mpsc::channel();
        let (cogm_cmd_tx, mut cogm_cmd_rx) = tokio_mpsc::unbounded_channel();
        let addr_a = host_addr.clone();
        let rp_a = repaint.clone();
        let task_a = tokio::spawn(async move {
            run_client_with_preset(
                String::from("HelperGM"),
                String::from("#eab308"),
                co_gm_key,
                InviteTarget::Addr(addr_a),
                cache_a,
                1024 * 1024,
                &mut cogm_cmd_rx,
                cogm_ev_tx,
                rp_a,
                false,
            )
            .await
        });

        let (pl_ev_tx, pl_ev_rx) = std_mpsc::channel();
        let (pl_cmd_tx, mut pl_cmd_rx) = tokio_mpsc::unbounded_channel();
        let task_b = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Player"),
                String::from("#3b82f6"),
                player_key,
                InviteTarget::Addr(host_addr),
                cache_b,
                1024 * 1024,
                &mut pl_cmd_rx,
                pl_ev_tx,
                repaint,
                false,
            )
            .await
        });

        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        let (mut cogm_ok, mut pl_ok) = (false, false);
        while !(cogm_ok && pl_ok) && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientConnected { .. }) =
                cogm_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                cogm_ok = true;
            }
            if let Ok(NetEvent::ClientConnected { .. }) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                pl_ok = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(cogm_ok && pl_ok);

        let map_png = tiny_png_bytes();
        let map_hash = blake3::hash(&map_png).to_hex().to_string();

        // 1. Unauthorized player upload rejected before reading payload.
        let _ = pl_cmd_tx.send(ClientCommand::UploadAsset {
            header: AssetUploadHeader {
                target: AssetUploadTarget::TokenPortrait { token_id: 1 },
                expected_blake3: map_hash.clone(),
                byte_len: map_png.len() as u64,
            },
            bytes: map_png.clone(),
        });
        let mut saw_unauth = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_unauth && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::AssetUploadCompleted { ok, message, .. }) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert!(!ok);
                assert!(message.contains("Co-GM"), "unexpected unauth msg: {message}");
                saw_unauth = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_unauth);

        // 2. Oversized portrait upload rejected.
        let _ = cogm_cmd_tx.send(ClientCommand::UploadAsset {
            header: AssetUploadHeader {
                target: AssetUploadTarget::TokenPortrait { token_id: 1 },
                expected_blake3: map_hash.clone(),
                byte_len: (MAX_TOKEN_UPLOAD_BYTES as u64) + 1,
            },
            bytes: vec![0u8; 8],
        });
        let mut saw_oversize = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_oversize && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::AssetUploadCompleted { ok, message, .. }) =
                cogm_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert!(!ok);
                assert!(message.contains("limit"));
                saw_oversize = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_oversize);

        // 3. BLAKE3 mismatch rejected.
        let _ = cogm_cmd_tx.send(ClientCommand::UploadAsset {
            header: AssetUploadHeader {
                target: AssetUploadTarget::MapLibrary {
                    name: String::from("Corrupt Map"),
                    map_kind: MapKind::Zone,
                    place_on_scene_id: Some(1),
                },
                expected_blake3: String::from("0000"),
                byte_len: map_png.len() as u64,
            },
            bytes: map_png.clone(),
        });
        let mut saw_bad_hash = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_bad_hash && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::AssetUploadCompleted { ok, message, .. }) =
                cogm_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert!(!ok);
                assert!(message.contains("BLAKE3"));
                saw_bad_hash = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_bad_hash);

        // 4. Valid Co-GM map upload succeeds and delivers PreparedImage + ack.
        let _ = cogm_cmd_tx.send(ClientCommand::UploadAsset {
            header: AssetUploadHeader {
                target: AssetUploadTarget::MapLibrary {
                    name: String::from("Keep Map"),
                    map_kind: MapKind::Zone,
                    place_on_scene_id: Some(1),
                },
                expected_blake3: map_hash.clone(),
                byte_len: map_png.len() as u64,
            },
            bytes: map_png.clone(),
        });
        let mut host_got_map = false;
        let mut client_got_ok = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !(host_got_map && client_got_ok) && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::RemoteAssetUpload {
                peer_id,
                target,
                prepared,
                reply,
            }) = host_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert_eq!(peer_id, co_gm_id);
                assert!(matches!(target, AssetUploadTarget::MapLibrary { ref name, .. } if name == "Keep Map"));
                assert_eq!(prepared.width, 1);
                let _ = reply.send(AssetUploadAck {
                    ok: true,
                    message: String::from("Stored Keep Map"),
                    asset_hash: Some(prepared.hash),
                });
                host_got_map = true;
            }
            if let Ok(NetEvent::AssetUploadCompleted { ok, asset_hash, .. }) =
                cogm_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert!(ok);
                assert_eq!(asset_hash.as_deref(), Some(map_hash.as_str()));
                client_got_ok = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(host_got_map && client_got_ok);

        // 5. Revoked Co-GM upload rejected.
        apply_set_co_gm(&host.shared, co_gm_id, false).await;
        let _ = cogm_cmd_tx.send(ClientCommand::UploadAsset {
            header: AssetUploadHeader {
                target: AssetUploadTarget::TokenPortrait { token_id: 1 },
                expected_blake3: map_hash,
                byte_len: map_png.len() as u64,
            },
            bytes: map_png,
        });
        let mut saw_revoked = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_revoked && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::AssetUploadCompleted { ok, message, .. }) =
                cogm_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert!(!ok);
                assert!(message.contains("Co-GM"));
                saw_revoked = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_revoked);

        let _ = cogm_cmd_tx.send(ClientCommand::Disconnect);
        let _ = pl_cmd_tx.send(ClientCommand::Disconnect);
        let _ = task_a.await;
        let _ = task_b.await;
        let _ = host.router.shutdown().await;
    }

    #[tokio::test]
    async fn fog_of_war_sync_filters_welcome_reveal_hide_move_and_auth() {
        let n = NET_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let cache_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_fog_net_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);
        let host_key = [42u8; 32];
        let player_key = [7u8; 32];
        let player_peer_id = crate::protocol::peer_id_for_secret_key(&player_key);

        let mut fog = atelier_core::campaign::SceneFogOfWar::default();
        fog.enabled = true;
        fog.default_hidden = true;
        let mut scene = sample_scene(1, "Sun Vault");
        scene.fog = fog;

        let pc = ActorRecord {
            id: 1,
            name: String::from("Kestrel"),
            owner_peer_id: Some(player_peer_id.clone()),
            owner_name: Some(String::from("Player")),
            sheet_json: String::from(r#"{"actor_kind":"pc"}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let mon = ActorRecord {
            id: 2,
            name: String::from("Cave Stalker"),
            owner_peer_id: None,
            owner_name: None,
            sheet_json: String::from(r#"{"actor_kind":"monster"}"#),
            rev: 1,
            vault_linked: false,
            created_at: 1,
            updated_at: 1,
        };
        let snapshot = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Fog Lobby"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![],
            scenes: vec![scene.clone()],
            tokens: vec![
                TokenRecord {
                    id: 10,
                    scene_id: 1,
                    label: String::from("Kestrel"),
                    x: 10.0,
                    y: 10.0,
                    size: 1.0,
                    color: String::from("#3b82f6"),
                    actor_id: Some(1),
                    image_asset_hash: None,
                    visible_to_players: true,
                    health_bar: None,
                },
                TokenRecord {
                    id: 11,
                    scene_id: 1,
                    label: String::from("Cave Stalker"),
                    x: 200.0,
                    y: 200.0,
                    size: 1.0,
                    color: String::from("#ef4444"),
                    actor_id: Some(2),
                    image_asset_hash: None,
                    visible_to_players: true,
                    health_bar: None,
                },
            ],
            log_entries: vec![],
            actors: vec![pc, mon],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState {
                active: true,
                round: 1,
                active_entry_id: Some(2),
                entries: vec![
                    atelier_core::campaign::InitiativeEntry {
                        id: 1,
                        name: String::from("Kestrel"),
                        actor_id: Some(1),
                        token_id: Some(10),
                        initiative: 14,
                        tiebreaker: 2,
                        actor_kind: String::from("pc"),
                        sort_order: 0,
                        hidden_from_players: false,
                    },
                    atelier_core::campaign::InitiativeEntry {
                        id: 2,
                        name: String::from("Cave Stalker"),
                        actor_id: Some(2),
                        token_id: Some(11),
                        initiative: 10,
                        tiebreaker: 1,
                        actor_kind: String::from("monster"),
                        sort_order: 1,
                        hidden_from_players: false,
                    },
                ],
            },
        };

        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let (host, host_addr) = bind_host_with_preset_and_co_gms(
            host_key,
            snapshot,
            vec![],
            HashSet::new(),
            host_ev_tx,
            Arc::new(|| {}),
            false,
        )
        .await
        .unwrap();

        let (pl_cmd_tx, mut pl_cmd_rx) = tokio_mpsc::unbounded_channel();
        let (pl_ev_tx, pl_ev_rx) = std_mpsc::channel();
        let target = InviteTarget::Addr(host_addr);
        let cache_for_client = cache_dir.clone();
        let client_task = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Player"),
                String::from("#3b82f6"),
                player_key,
                target,
                cache_for_client,
                1024 * 1024,
                &mut pl_cmd_rx,
                pl_ev_tx,
                Arc::new(|| {}),
                false,
            )
            .await
        });

        // 1. Welcome keeps owned token in fog, hides unowned monster from tokens/targets/initiative.
        let mut welcomed = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !welcomed && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientConnected { snapshot, .. }) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert_eq!(snapshot.tokens.len(), 1);
                assert_eq!(snapshot.tokens[0].id, 10);
                assert!(!snapshot.public_targets.iter().any(|t| t.actor_id == 2));
                assert_eq!(snapshot.initiative.entries.len(), 1);
                assert_eq!(snapshot.initiative.active_entry_id, None);
                welcomed = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(welcomed);

        // 2. Standard player sending UpdateSceneFog is rejected.
        let _ = pl_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::GmAction(
            Box::new(GmActionRequest::UpdateSceneFog {
                scene_id: 1,
                fog: atelier_core::campaign::SceneFogOfWar::default(),
            }),
        )));
        let mut saw_reject = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_reject && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. })) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                saw_reject = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_reject);

        // 3. GM reveals monster region -> player sees TokenUpdated, PublicTargetsUpdated, InitiativeUpdated.
        let mut revealed_scene = scene.clone();
        revealed_scene.fog.push_op(atelier_core::campaign::FogOp {
            mode: atelier_core::campaign::FogMode::Reveal,
            shape: atelier_core::campaign::FogShape::Rect {
                min_x: 150.0,
                min_y: 150.0,
                max_x: 250.0,
                max_y: 250.0,
            },
        });
        let old_snap = host.shared.snapshot.read().await.clone();
        let new_targets = {
            let mut guard = host.shared.snapshot.write().await;
            upsert_active_scene(&mut guard, revealed_scene.clone());
            atelier_core::campaign::compute_public_targets(&guard)
        };
        let new_snap = host.shared.snapshot.read().await.clone();
        host.shared
            .broadcast_all(WireMessage::Broadcast(ServerBroadcast::SceneUpdated {
                scene: revealed_scene.clone(),
                active_assets: vec![],
            }))
            .await;
        host.shared
            .broadcast_all(WireMessage::Broadcast(ServerBroadcast::PublicTargetsUpdated {
                targets: new_targets,
            }))
            .await;
        host.shared.reconcile_fog_visibility(&old_snap, &new_snap).await;

        let (mut saw_tok_up, mut saw_tgt, mut saw_init) = (false, false, false);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !(saw_tok_up && saw_tgt && saw_init) && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(msg)) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                match msg {
                    ServerBroadcast::TokenUpdated { token } if token.id == 11 => saw_tok_up = true,
                    ServerBroadcast::PublicTargetsUpdated { targets }
                        if targets.iter().any(|t| t.actor_id == 2) =>
                    {
                        saw_tgt = true;
                    }
                    ServerBroadcast::InitiativeUpdated { initiative }
                        if initiative.entries.len() == 2 =>
                    {
                        saw_init = true;
                    }
                    _ => {}
                }
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_tok_up && saw_tgt && saw_init);

        // 4. Moving monster back into fog sends TokenDeleted to player.
        host.shared
            .broadcast_server_message(ServerBroadcast::TokenMoved {
                token_id: 11,
                x: 900.0,
                y: 900.0,
            })
            .await;
        let mut saw_del = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_del && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(ServerBroadcast::TokenDeleted { token_id })) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                if token_id == 11 {
                    saw_del = true;
                }
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_del);

        // 5. Promoted Co-GM sending UpdateSceneFog is forwarded as RemoteGmAction.
        apply_set_co_gm(&host.shared, player_peer_id, true).await;
        let _ = pl_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::GmAction(
            Box::new(GmActionRequest::UpdateSceneFog {
                scene_id: 1,
                fog: atelier_core::campaign::SceneFogOfWar::default(),
            }),
        )));
        let mut saw_cogm_fog = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while !saw_cogm_fog && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::RemoteGmAction { action, .. }) =
                host_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                if matches!(*action, GmActionRequest::UpdateSceneFog { scene_id: 1, .. }) {
                    saw_cogm_fog = true;
                }
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_cogm_fog);

        let _ = pl_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }

    #[tokio::test]
    async fn overlay_mutations_and_rate_limited_pings_enforce_gm_pull_and_sync() {
        let n = NET_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let cache_dir = std::env::temp_dir().join(format!(
            "atelier_overlay_ping_test_{}_{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&cache_dir);
        let host_key = [42u8; 32];
        let player_key = [43u8; 32];
        let player_peer_id = crate::protocol::peer_id_for_secret_key(&player_key);

        let snap = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Overlay Lobby"),
                created_at: 1,
                system_id: String::from(DEFAULT_SYSTEM_ID),
                ddb_campaign_id: None,
            },
            active_scene_id: Some(1),
            maps: vec![],
            scenes: vec![sample_scene(1, "Hall")],
            tokens: vec![],
            log_entries: vec![],
            actors: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
            public_targets: vec![],
            initiative: InitiativeState::default(),
        };
        let (host_ev_tx, host_ev_rx) = std_mpsc::channel();
        let (host, host_addr) = bind_host_with_preset_and_co_gms(
            host_key,
            snap,
            Vec::new(),
            HashSet::new(),
            host_ev_tx,
            Arc::new(|| {}),
            false,
        )
        .await
        .unwrap();

        let (pl_cmd_tx, mut pl_cmd_rx) = tokio_mpsc::unbounded_channel();
        let (pl_ev_tx, pl_ev_rx) = std_mpsc::channel();
        let target = InviteTarget::Addr(host_addr);
        let cache_for_client = cache_dir.clone();
        let client_task = tokio::spawn(async move {
            run_client_with_preset(
                String::from("Scout"),
                String::from("#4F8CF5"),
                player_key,
                target,
                cache_for_client,
                1024 * 1024,
                &mut pl_cmd_rx,
                pl_ev_tx,
                Arc::new(|| {}),
                false,
            )
            .await
        });
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut connected = false;
        while !connected && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientConnected { .. }) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                connected = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(connected);

        // 1. MutateSceneOverlay for valid scene forwards; invalid scene rejects.
        let _ = pl_cmd_tx.send(ClientCommand::SendRequest(
            ClientRequest::MutateSceneOverlay {
                scene_id: 999,
                op: SceneOverlayOp::ClearTemplates { all: false },
            },
        ));
        let mut rejected_scene = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
        while !rejected_scene && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(ServerBroadcast::Rejected { .. })) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                rejected_scene = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(rejected_scene);

        let _ = pl_cmd_tx.send(ClientCommand::SendRequest(
            ClientRequest::MutateSceneOverlay {
                scene_id: 1,
                op: SceneOverlayOp::AddTemplate {
                    shape: atelier_core::campaign::AoeShape::Circle {
                        origin: [10.0, 20.0],
                        radius: 40.0,
                    },
                    color: "#4F8CF5".into(),
                },
            },
        ));
        let mut saw_mutate = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
        while !saw_mutate && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::RemoteMutateSceneOverlay {
                peer_id,
                scene_id: 1,
                ..
            }) = host_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert_eq!(peer_id, player_peer_id);
                saw_mutate = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_mutate);

        // Broadcast SceneOverlaysUpdated updates HostShared snapshot and reaches client.
        let mut updated_overlays = atelier_core::campaign::SceneOverlays::default();
        updated_overlays
            .apply_op(
                SceneOverlayOp::AddTemplate {
                    shape: atelier_core::campaign::AoeShape::Circle {
                        origin: [10.0, 20.0],
                        radius: 40.0,
                    },
                    color: "#4F8CF5".into(),
                },
                &player_peer_id,
                false,
            )
            .unwrap();
        host.shared
            .broadcast_server_message(ServerBroadcast::SceneOverlaysUpdated {
                scene_id: 1,
                overlays: updated_overlays.clone(),
            })
            .await;
        assert_eq!(
            host.shared.snapshot.read().await.scenes[0].overlays,
            updated_overlays
        );
        let mut saw_overlay_bcast = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
        while !saw_overlay_bcast && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(ServerBroadcast::SceneOverlaysUpdated {
                scene_id: 1,
                overlays,
            })) = pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert_eq!(overlays.templates.len(), 1);
                saw_overlay_bcast = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_overlay_bcast);

        // 2. Standard player pull_camera=true and non-finite coords are rejected.
        let _ = pl_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SendPing {
            scene_id: 1,
            x: 50.0,
            y: 60.0,
            pull_camera: true,
        }));
        let mut rejected_pull = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
        while !rejected_pull && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(ServerBroadcast::Rejected { reason })) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                if reason.contains("pull cameras") {
                    rejected_pull = true;
                }
            }
            tokio::task::yield_now().await;
        }
        assert!(rejected_pull);

        let _ = pl_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SendPing {
            scene_id: 999,
            x: 10.0,
            y: 20.0,
            pull_camera: false,
        }));
        let mut rejected_inactive = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
        while !rejected_inactive && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::ClientBroadcast(ServerBroadcast::Rejected { reason })) =
                pl_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                if reason.contains("not active") {
                    rejected_inactive = true;
                }
            }
            tokio::task::yield_now().await;
        }
        assert!(rejected_inactive);

        // 3. Valid pings rate-limit within 300ms; promoted Co-GM pull_camera=true succeeds after cooldown.
        let _ = pl_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SendPing {
            scene_id: 1,
            x: 100.0,
            y: 200.0,
            pull_camera: false,
        }));
        let _ = pl_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SendPing {
            scene_id: 1,
            x: 110.0,
            y: 210.0,
            pull_camera: false,
        }));
        let mut ping_count = 0;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(220);
        while tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::RemoteSendPing { .. }) =
                host_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                ping_count += 1;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(ping_count, 1);

        tokio::time::sleep(std::time::Duration::from_millis(340)).await;
        apply_set_co_gm(&host.shared, player_peer_id.clone(), true).await;
        let _ = pl_cmd_tx.send(ClientCommand::SendRequest(ClientRequest::SendPing {
            scene_id: 1,
            x: 300.0,
            y: 400.0,
            pull_camera: true,
        }));
        let mut saw_cogm_pull = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
        while !saw_cogm_pull && tokio::time::Instant::now() < deadline {
            if let Ok(NetEvent::RemoteSendPing {
                pull_camera: true,
                x,
                y,
                ..
            }) = host_ev_rx.recv_timeout(std::time::Duration::from_millis(25))
            {
                assert!((x - 300.0).abs() < 1e-4 && (y - 400.0).abs() < 1e-4);
                saw_cogm_pull = true;
            }
            tokio::task::yield_now().await;
        }
        assert!(saw_cogm_pull);

        let _ = pl_cmd_tx.send(ClientCommand::Disconnect);
        let _ = client_task.await;
        let _ = host.router.shutdown().await;
        let _ = fs::remove_dir_all(&cache_dir);
    }
}
