use atelier_core::campaign::{
    ActorRecord, CampaignMetadata, CampaignSnapshot, CompendiumSnapshot, DraftResolution,
    InitiativeState, LogEntry, MapKind, MapRecord, OppositionChallenge, PendingDraftConflict,
    SceneFogOfWar, SceneMapPlacement, SceneOverlayOp, SceneOverlays, SceneRecord, TokenRecord,
};
use atelier_core::importers::ddb_gamelog::DdbRollRequest;
use atelier_core::inventory::CurrencyWallet;
use iroh::{EndpointAddr, EndpointId, SecretKey};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const TICKET_PREFIX: &str = "atelier1:";
const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_MAP_UPLOAD_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_TOKEN_UPLOAD_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_UPLOAD_HEADER_BYTES: usize = 64 * 1024;

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("nickname must not be blank")]
    BlankNickname,
    #[error("invalid invite ticket: {0}")]
    InvalidTicket(String),
    #[error("frame too large ({0} bytes)")]
    FrameTooLarge(usize),
    #[error("unexpected end of stream")]
    UnexpectedEof,
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerInfo {
    pub id: String,
    pub nickname: String,
    pub is_gm: bool,
    #[serde(default)]
    pub is_co_gm: bool,
    #[serde(default)]
    pub accent_color: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetUploadTarget {
    MapLibrary {
        name: String,
        map_kind: MapKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        place_on_scene_id: Option<i64>,
    },
    TokenPortrait {
        token_id: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetUploadHeader {
    pub target: AssetUploadTarget,
    pub expected_blake3: String,
    pub byte_len: u64,
}

impl AssetUploadHeader {
    pub fn from_bytes(target: AssetUploadTarget, bytes: &[u8]) -> Self {
        Self {
            target,
            expected_blake3: blake3::hash(bytes).to_hex().to_string(),
            byte_len: bytes.len() as u64,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetUploadAck {
    pub ok: bool,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_hash: Option<String>,
}

/// Derives the public P2P peer identifier (`EndpointId`) for a stored 32-byte secret key.
pub fn peer_id_for_secret_key(secret_key: &[u8; 32]) -> String {
    SecretKey::from_bytes(secret_key).public().to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteTicket {
    pub addr: EndpointAddr,
}

impl InviteTicket {
    pub fn new(addr: EndpointAddr) -> Self {
        Self { addr }
    }

    pub fn encode(&self) -> Result<String, ProtocolError> {
        let json = serde_json::to_vec(&self.addr)?;
        let mut out = String::with_capacity(TICKET_PREFIX.len() + json.len() * 2);
        out.push_str(TICKET_PREFIX);
        for byte in json {
            use std::fmt::Write;
            let _ = write!(&mut out, "{byte:02x}");
        }
        Ok(out)
    }

    pub fn decode(raw: &str) -> Result<Self, ProtocolError> {
        let trimmed = raw.trim();
        let hex = trimmed
            .strip_prefix(TICKET_PREFIX)
            .ok_or_else(|| ProtocolError::InvalidTicket("missing 'atelier1:' prefix".into()))?;
        if hex.is_empty() || !hex.len().is_multiple_of(2) {
            return Err(ProtocolError::InvalidTicket(
                "ticket payload length is invalid".into(),
            ));
        }

        let mut bytes = Vec::with_capacity(hex.len() / 2);
        for idx in (0..hex.len()).step_by(2) {
            let byte = u8::from_str_radix(&hex[idx..idx + 2], 16)
                .map_err(|_| ProtocolError::InvalidTicket("invalid hex digit".into()))?;
            bytes.push(byte);
        }

        let addr: EndpointAddr = serde_json::from_slice(&bytes)
            .map_err(|e| ProtocolError::InvalidTicket(e.to_string()))?;
        Ok(Self { addr })
    }
}

/// Target identifier accepted when joining a host lobby.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InviteTarget {
    Id(EndpointId),
    Addr(EndpointAddr),
}

impl InviteTarget {
    /// Returns the host's public endpoint identifier.
    pub fn endpoint_id(&self) -> EndpointId {
        match self {
            Self::Id(id) => *id,
            Self::Addr(addr) => addr.id,
        }
    }
}

/// Parses either a legacy `atelier1:` invite ticket or a compact `EndpointId` string.
pub fn parse_lobby_target(raw: &str) -> Result<InviteTarget, ProtocolError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ProtocolError::InvalidTicket(
            "lobby ID must not be blank".into(),
        ));
    }
    if trimmed.starts_with(TICKET_PREFIX) {
        return InviteTicket::decode(trimmed).map(|ticket| InviteTarget::Addr(ticket.addr));
    }
    trimmed
        .parse::<EndpointId>()
        .map(InviteTarget::Id)
        .map_err(|_| {
            ProtocolError::InvalidTicket(
                "expected a lobby ID or 'atelier1:' invite ticket".into(),
            )
        })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GmActionRequest {
    CreateScene {
        name: String,
    },
    SelectActiveScene {
        scene_id: i64,
    },
    RenameScene {
        scene_id: i64,
        name: String,
    },
    DeleteScene {
        scene_id: i64,
    },
    AddMapToScene {
        scene_id: i64,
        map_id: i64,
    },
    RemovePlacement {
        scene_id: i64,
        placement_id: i64,
    },
    ReorderPlacement {
        scene_id: i64,
        placement_id: i64,
        delta: i32,
    },
    UpdatePlacement {
        scene_id: i64,
        placement: SceneMapPlacement,
    },
    UpdateSceneFog {
        scene_id: i64,
        fog: SceneFogOfWar,
    },
    RenameMap {
        map_id: i64,
        name: String,
    },
    UpdateMapDefaults {
        map: MapRecord,
    },
    DeleteMap {
        map_id: i64,
    },
    RequestAsset {
        asset_hash: String,
    },
    SpawnToken {
        scene_id: i64,
        label: String,
        x: f32,
        y: f32,
        size: f32,
        color: String,
    },
    SpawnActorToken {
        actor_id: i64,
        size: f32,
        color: String,
    },
    UpdateToken {
        token: TokenRecord,
    },
    ClearTokenImage {
        token_id: i64,
    },
    SetTokensVisibility {
        token_ids: Vec<i64>,
        visible: bool,
    },
    DeleteToken {
        token_id: i64,
    },
    CreateGmActor {
        name: String,
        sheet_json: String,
        #[serde(default)]
        owner_peer_id: Option<String>,
        #[serde(default)]
        owner_name: Option<String>,
        #[serde(default)]
        spawn_token_size: Option<f32>,
        #[serde(default)]
        spawn_token_color: Option<String>,
    },
    SetActorOwner {
        actor_id: i64,
        #[serde(default)]
        owner_peer_id: Option<String>,
        #[serde(default)]
        owner_name: Option<String>,
    },
    DeleteActor {
        actor_id: i64,
    },
    ResolveDraftConflict {
        actor_id: i64,
        resolution: DraftResolution,
    },
    GrantCurrency {
        to_actor_id: i64,
        amount: CurrencyWallet,
    },
    StartEncounter,
    EndEncounter,
    StepInitiative {
        forward: bool,
    },
    EnrollSceneTokens {
        roll_mode_id: String,
    },
    EnrollAllPcs {
        roll_mode_id: String,
    },
    EnrollActor {
        actor_id: i64,
        roll_mode_id: String,
    },
    RollAllInitiative {
        roll_mode_id: String,
    },
    ClearInitiative,
    SetInitiativeState {
        initiative: InitiativeState,
    },
    RaiseOpposition {
        label: String,
        target: i32,
        summary: String,
        #[serde(default)]
        target_actor_id: Option<i64>,
    },
    AnswerOpposition {
        challenge_id: i64,
        #[serde(default)]
        responder_actor_id: Option<i64>,
        action_label: String,
        expression: String,
        #[serde(default)]
        push_as_contest: bool,
    },
    RemoveOpposition {
        challenge_id: i64,
    },
    ClearOpposition,
    RemoveCompendiumSnapshot {
        snapshot_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientRequest {
    MoveToken { token_id: i64, x: f32, y: f32 },
    RollDice { expression: String },
    SubmitExternalRoll {
        event_id: String,
        #[serde(default)]
        actor_id: Option<i64>,
        actor_name: String,
        summary: String,
        source: String,
    },
    CreateActor {
        name: String,
        sheet_json: String,
        #[serde(default)]
        system_id: Option<String>,
        #[serde(default)]
        edition: Option<String>,
        #[serde(default)]
        from_vault: bool,
    },
    SetActorVaultLinked {
        actor_id: i64,
        linked: bool,
    },
    UpdateActorSheet {
        actor_id: i64,
        name: String,
        sheet_json: String,
    },
    SubmitActorDraft {
        actor_id: i64,
        base_rev: i64,
        base_name: String,
        base_sheet_json: String,
        draft_name: String,
        draft_sheet_json: String,
        #[serde(default)]
        system_id: Option<String>,
        #[serde(default)]
        edition: Option<String>,
    },
    RollActorCheck {
        actor_id: i64,
        action_label: String,
        expression: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action_id: Option<String>,
        #[serde(default)]
        challenge_id: Option<i64>,
        #[serde(default)]
        push_as_contest: bool,
        #[serde(default)]
        contest_target_actor_id: Option<i64>,
    },
    ExecuteActorAction {
        actor_id: i64,
        action: Box<atelier_core::combat::SheetAction>,
        #[serde(default)]
        target_actor_ids: Vec<i64>,
        #[serde(default)]
        roll_mode_id: String,
        #[serde(default)]
        preferred_slot_level: Option<u8>,
        #[serde(default)]
        preferred_slot_is_pact: bool,
    },
    RollActorInitiative {
        actor_id: i64,
        #[serde(default)]
        roll_mode_id: String,
    },
    EndActorTurn {
        actor_id: i64,
    },
    TransferInventory {
        from_actor_id: i64,
        to_actor_id: i64,
        #[serde(default)]
        item_id: Option<String>,
        #[serde(default)]
        quantity: u32,
        #[serde(default)]
        currency: Option<atelier_core::inventory::CurrencyWallet>,
    },
    UpsertCompendiumSnapshot {
        snapshot: CompendiumSnapshot,
    },
    MutateSceneOverlay {
        scene_id: i64,
        op: SceneOverlayOp,
    },
    SendPing {
        scene_id: i64,
        x: f32,
        y: f32,
        #[serde(default)]
        pull_camera: bool,
    },
    GmAction(Box<GmActionRequest>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetRef {
    pub asset_hash: String,
    pub blob_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServerBroadcast {
    SceneUpdated {
        scene: SceneRecord,
        #[serde(default)]
        active_assets: Vec<AssetRef>,
    },
    SceneOverlaysUpdated {
        scene_id: i64,
        overlays: SceneOverlays,
    },
    PingEmitted {
        scene_id: i64,
        peer_id: String,
        nickname: String,
        color: String,
        x: f32,
        y: f32,
        #[serde(default)]
        pull_camera: bool,
    },
    SceneDeleted {
        scene_id: i64,
        active_scene_id: i64,
        #[serde(default)]
        active_assets: Vec<AssetRef>,
    },
    MapUpserted {
        map: MapRecord,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        asset: Option<AssetRef>,
    },
    MapDeleted {
        map_id: i64,
    },
    AssetAvailable { asset: AssetRef },
    TokenCreated { token: TokenRecord },
    TokenMoved { token_id: i64, x: f32, y: f32 },
    TokenUpdated { token: TokenRecord },
    TokenDeleted { token_id: i64 },
    ActorUpserted { actor: ActorRecord },
    ActorDeleted { actor_id: i64 },
    ChallengeQueueUpdated { queue: Vec<OppositionChallenge> },
    PublicTargetsUpdated {
        targets: Vec<atelier_core::campaign::PublicTarget>,
    },
    InitiativeUpdated {
        initiative: InitiativeState,
    },
    Notification {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target_peer_id: Option<String>,
        title: String,
        body: String,
    },
    CampaignMetadataUpdated {
        metadata: CampaignMetadata,
    },
    RollFulfilled {
        target_peer_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        actor_id: Option<i64>,
        request: DdbRollRequest,
    },
    CompendiumSnapshotUpserted { snapshot: CompendiumSnapshot },
    CompendiumSnapshotDeleted { snapshot_id: String },
    LogAppended { entry: LogEntry },
    PeerListUpdated { peers: Vec<PeerInfo> },
    SnapshotReplaced {
        snapshot: Box<CampaignSnapshot>,
        #[serde(default)]
        active_assets: Vec<AssetRef>,
        #[serde(default)]
        token_assets: Vec<AssetRef>,
        #[serde(default)]
        role_is_co_gm: bool,
    },
    DraftConflictsUpdated {
        conflicts: Vec<PendingDraftConflict>,
    },
    Rejected { reason: String },
    HostClosed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WireMessage {
    Hello {
        nickname: String,
        #[serde(default)]
        accent_color: String,
        #[serde(default)]
        client_version: String,
    },
    Welcome {
        snapshot: Box<CampaignSnapshot>,
        peers: Vec<PeerInfo>,
        #[serde(default)]
        active_assets: Vec<AssetRef>,
        #[serde(default)]
        token_assets: Vec<AssetRef>,
        #[serde(default)]
        host_version: String,
    },
    Request(ClientRequest),
    Broadcast(ServerBroadcast),
}

pub fn validate_nickname(raw: &str) -> Result<String, ProtocolError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ProtocolError::BlankNickname);
    }
    Ok(trimmed.to_string())
}

pub async fn write_json_prefixed<W: AsyncWrite + Unpin, T: Serialize>(
    writer: &mut W,
    value: &T,
    max_bytes: usize,
) -> Result<(), ProtocolError> {
    let payload = serde_json::to_vec(value)?;
    if payload.len() > max_bytes {
        return Err(ProtocolError::FrameTooLarge(payload.len()));
    }
    let len = (payload.len() as u32).to_be_bytes();
    writer.write_all(&len).await?;
    writer.write_all(&payload).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_json_prefixed<R: AsyncRead + Unpin, T: DeserializeOwned>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Option<T>, ProtocolError> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(ProtocolError::Io(e)),
    }

    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > max_bytes {
        return Err(ProtocolError::FrameTooLarge(len));
    }

    let mut payload = vec![0u8; len];
    if let Err(e) = reader.read_exact(&mut payload).await {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            return Err(ProtocolError::UnexpectedEof);
        }
        return Err(ProtocolError::Io(e));
    }

    let value: T = serde_json::from_slice(&payload)?;
    Ok(Some(value))
}

pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    msg: &WireMessage,
) -> Result<(), ProtocolError> {
    write_json_prefixed(writer, msg, MAX_FRAME_BYTES).await
}

pub async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<Option<WireMessage>, ProtocolError> {
    read_json_prefixed(reader, MAX_FRAME_BYTES).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    fn sample_addr() -> EndpointAddr {
        let mut rng = [7u8; 32];
        let key = SecretKey::from_bytes(&rng);
        rng[0] = 8;
        let _ = rng;
        EndpointAddr::new(key.public())
    }

    #[test]
    fn invite_ticket_roundtrip_and_malformed_rejection() {
        let ticket = InviteTicket::new(sample_addr());
        let encoded = ticket.encode().unwrap();
        assert!(encoded.starts_with("atelier1:"));
        let decoded = InviteTicket::decode(&format!("  {encoded}  ")).unwrap();
        assert_eq!(decoded, ticket);

        assert!(matches!(
            InviteTicket::decode("not_a_ticket"),
            Err(ProtocolError::InvalidTicket(_))
        ));
        assert!(matches!(
            InviteTicket::decode("atelier1:zz"),
            Err(ProtocolError::InvalidTicket(_))
        ));
        assert!(matches!(
            InviteTicket::decode("atelier1:abc"),
            Err(ProtocolError::InvalidTicket(_))
        ));
    }

    #[test]
    fn parse_lobby_target_accepts_compact_id_and_legacy_ticket() {
        let addr = sample_addr();
        let compact_id = addr.id.to_string();
        assert_eq!(
            parse_lobby_target(&format!("  {compact_id}  ")).unwrap(),
            InviteTarget::Id(addr.id)
        );
        assert_eq!(
            parse_lobby_target(&compact_id).unwrap().endpoint_id(),
            addr.id
        );

        let legacy_ticket = InviteTicket::new(addr.clone()).encode().unwrap();
        assert_eq!(
            parse_lobby_target(&legacy_ticket).unwrap(),
            InviteTarget::Addr(addr.clone())
        );
        assert_eq!(
            parse_lobby_target(&legacy_ticket).unwrap().endpoint_id(),
            addr.id
        );

        assert!(matches!(
            parse_lobby_target("   "),
            Err(ProtocolError::InvalidTicket(_))
        ));
        assert!(matches!(
            parse_lobby_target("not-a-valid-lobby-id"),
            Err(ProtocolError::InvalidTicket(_))
        ));
    }

    #[test]
    fn rejects_blank_nickname() {
        assert!(matches!(
            validate_nickname("   "),
            Err(ProtocolError::BlankNickname)
        ));
        assert_eq!(validate_nickname("  Aria ").unwrap(), "Aria");
    }

    #[test]
    fn hello_and_peer_info_decode_without_accent_color() {
        let legacy_hello: WireMessage = serde_json::from_str(r#"{"Hello":{"nickname":"Aria"}}"#)
            .unwrap();
        match legacy_hello {
            WireMessage::Hello {
                nickname,
                accent_color,
                client_version,
            } => {
                assert_eq!(nickname, "Aria");
                assert!(accent_color.is_empty());
                assert!(client_version.is_empty());
            }
            other => panic!("unexpected frame: {other:?}"),
        }

        let versioned_hello: WireMessage = serde_json::from_str(
            r##"{"Hello":{"nickname":"Aria","accent_color":"#22c55e","client_version":"0.2.0"}}"##,
        )
        .unwrap();
        match versioned_hello {
            WireMessage::Hello { client_version, .. } => {
                assert_eq!(client_version, "0.2.0");
            }
            other => panic!("unexpected frame: {other:?}"),
        }

        let legacy_welcome_json = serde_json::json!({
            "Welcome": {
                "snapshot": {
                    "metadata": {
                        "id": 1,
                        "name": "Test",
                        "system_id": "dnd5e",
                        "created_at": 1
                    },
                    "active_scene_id": null,
                    "maps": [],
                    "scenes": [],
                    "tokens": [],
                    "actors": [],
                    "log_entries": [],
                    "system_config": null
                },
                "peers": []
            }
        });
        let legacy_welcome: WireMessage = serde_json::from_value(legacy_welcome_json).unwrap();
        match legacy_welcome {
            WireMessage::Welcome { host_version, .. } => assert!(host_version.is_empty()),
            other => panic!("unexpected frame: {other:?}"),
        }

        let legacy_peer: PeerInfo =
            serde_json::from_str(r#"{"id":"p1","nickname":"Aria","is_gm":false}"#).unwrap();
        assert!(legacy_peer.accent_color.is_empty());
        assert!(!legacy_peer.is_co_gm);
        assert!(!peer_id_for_secret_key(&[7u8; 32]).is_empty());
    }

    #[test]
    fn co_gm_protocol_types_roundtrip_and_default_safely() {
        let gm_req = WireMessage::Request(ClientRequest::GmAction(Box::new(
            GmActionRequest::ResolveDraftConflict {
                actor_id: 7,
                resolution: DraftResolution::MergeThreeWay,
            },
        )));
        let encoded = serde_json::to_string(&gm_req).unwrap();
        let decoded: WireMessage = serde_json::from_str(&encoded).unwrap();
        assert!(matches!(
            decoded,
            WireMessage::Request(ClientRequest::GmAction(req))
                if matches!(*req, GmActionRequest::ResolveDraftConflict { actor_id: 7, resolution: DraftResolution::MergeThreeWay })
        ));

        let conflicts_msg = WireMessage::Broadcast(ServerBroadcast::DraftConflictsUpdated {
            conflicts: vec![PendingDraftConflict {
                actor_id: 4,
                peer_id: String::from("peer-kestrel"),
                peer_nickname: String::from("Kestrel"),
                base_rev: 2,
                base_name: String::from("Aria"),
                base_sheet_json: String::from("{}"),
                draft_name: String::from("Aria"),
                draft_sheet_json: String::from(r#"{"hp":10}"#),
                server_rev: 3,
            }],
        });
        let conflicts_json = serde_json::to_string(&conflicts_msg).unwrap();
        let conflicts_back: WireMessage = serde_json::from_str(&conflicts_json).unwrap();
        assert!(matches!(
            conflicts_back,
            WireMessage::Broadcast(ServerBroadcast::DraftConflictsUpdated { conflicts })
                if conflicts.len() == 1 && conflicts[0].actor_id == 4
        ));

        let header = AssetUploadHeader {
            target: AssetUploadTarget::MapLibrary {
                name: String::from("Vault Hall"),
                map_kind: MapKind::Zone,
                place_on_scene_id: Some(1),
            },
            expected_blake3: String::from("abc123"),
            byte_len: 4096,
        };
        let header_back: AssetUploadHeader =
            serde_json::from_str(&serde_json::to_string(&header).unwrap()).unwrap();
        assert_eq!(header_back, header);

        let ack = AssetUploadAck {
            ok: true,
            message: String::from("stored"),
            asset_hash: Some(String::from("abc123")),
        };
        let ack_back: AssetUploadAck =
            serde_json::from_str(&serde_json::to_string(&ack).unwrap()).unwrap();
        assert_eq!(ack_back, ack);

        let legacy_ack: AssetUploadAck =
            serde_json::from_str(r#"{"ok":false,"message":"denied"}"#).unwrap();
        assert!(!legacy_ack.ok);
        assert!(legacy_ack.asset_hash.is_none());

        let legacy_check: ClientRequest = serde_json::from_str(
            r#"{"RollActorCheck":{"actor_id":7,"action_label":"Stealth","expression":"1d20+3"}}"#,
        )
        .unwrap();
        match legacy_check {
            ClientRequest::RollActorCheck {
                actor_id,
                action_id,
                ..
            } => {
                assert_eq!(actor_id, 7);
                assert!(action_id.is_none());
            }
            other => panic!("unexpected request: {other:?}"),
        }

        let legacy_scene: SceneRecord = serde_json::from_str(
            r#"{"id":3,"name":"Old Hall","default_grid_size":64.0,"default_unit_per_cell":5.0,"default_unit_label":"ft"}"#,
        )
        .unwrap();
        assert!(!legacy_scene.fog.enabled);
        assert!(legacy_scene.fog.default_hidden);
        assert!(legacy_scene.fog.ops.is_empty());
        assert!(legacy_scene.overlays.is_empty());
        assert_eq!(legacy_scene.overlays.next_id, 1);

        let mutate_msg = WireMessage::Request(ClientRequest::MutateSceneOverlay {
            scene_id: 2,
            op: SceneOverlayOp::AddTemplate {
                shape: atelier_core::campaign::AoeShape::Circle {
                    origin: [10.0, 20.0],
                    radius: 30.0,
                },
                color: String::from("#4F8CF5"),
            },
        });
        let mutate_back: WireMessage =
            serde_json::from_str(&serde_json::to_string(&mutate_msg).unwrap()).unwrap();
        assert!(matches!(
            mutate_back,
            WireMessage::Request(ClientRequest::MutateSceneOverlay { scene_id: 2, .. })
        ));

        let legacy_ping: ClientRequest =
            serde_json::from_str(r#"{"SendPing":{"scene_id":1,"x":50.0,"y":60.0}}"#).unwrap();
        assert!(matches!(
            legacy_ping,
            ClientRequest::SendPing {
                scene_id: 1,
                pull_camera: false,
                ..
            }
        ));

        let legacy_ping_bcast: ServerBroadcast = serde_json::from_str(
            r##"{"PingEmitted":{"scene_id":1,"peer_id":"p1","nickname":"Aria","color":"#4F8CF5","x":5.0,"y":6.0}}"##,
        )
        .unwrap();
        assert!(matches!(
            legacy_ping_bcast,
            ServerBroadcast::PingEmitted {
                scene_id: 1,
                pull_camera: false,
                ..
            }
        ));

        let overlays_bcast = WireMessage::Broadcast(ServerBroadcast::SceneOverlaysUpdated {
            scene_id: 2,
            overlays: SceneOverlays::default(),
        });
        let overlays_back: WireMessage =
            serde_json::from_str(&serde_json::to_string(&overlays_bcast).unwrap()).unwrap();
        assert!(matches!(
            overlays_back,
            WireMessage::Broadcast(ServerBroadcast::SceneOverlaysUpdated { scene_id: 2, .. })
        ));
    }

    #[tokio::test]
    async fn wire_frame_roundtrip_and_oversize_rejection() {
        let (mut tx, mut rx) = tokio::io::duplex(4096);
        let msg = WireMessage::Request(ClientRequest::MoveToken {
            token_id: 42,
            x: 128.0,
            y: 256.0,
        });
        write_frame(&mut tx, &msg).await.unwrap();
        drop(tx);

        let got = read_frame(&mut rx).await.unwrap().unwrap();
        match got {
            WireMessage::Request(ClientRequest::MoveToken { token_id, x, y }) => {
                assert_eq!(token_id, 42);
                assert!((x - 128.0).abs() < 1e-5);
                assert!((y - 256.0).abs() < 1e-5);
            }
            other => panic!("unexpected frame: {other:?}"),
        }
        assert!(read_frame(&mut rx).await.unwrap().is_none());

        let (mut bad_tx, mut bad_rx) = tokio::io::duplex(64);
        bad_tx
            .write_all(&((MAX_FRAME_BYTES as u32 + 1).to_be_bytes()))
            .await
            .unwrap();
        assert!(matches!(
            read_frame(&mut bad_rx).await,
            Err(ProtocolError::FrameTooLarge(_))
        ));
    }
}
