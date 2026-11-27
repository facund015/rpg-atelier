mod canvas;
mod theme;

use atelier_core::assets::{
    prepare_map_image_with_decoded_progress, MapPrepareStage, PreparedImage,
};
use atelier_core::campaign::{
    actor_accessible_to, ActorRecord, AssetRecord, CampaignSnapshot, CampaignStore,
    CompendiumSnapshot, OppositionChallenge, SystemConfigRecord, EVERYONE_OWNER_ID,
};
use atelier_core::campaigns::{SavedCampaign, SavedCampaignsStore};
use atelier_core::character_vault::{
    CharacterVaultStore, LocalCharacter, VaultSyncStatus, GM_VAULT_PROFILE_ID,
};
use atelier_core::compendium::{
    apply_entry_to_sheet, default_compendiums_dir, import_compendium_sources,
    remove_compendium_item, CompendiumEntry, CompendiumImportReport, CompendiumItemStatus,
    CompendiumQuery, CompendiumRegistry,
};
use atelier_core::dice;
use atelier_core::grid::{snap_to_cell_center, GridKind, MapKind};
use atelier_core::importers::dndbeyond::{
    normalize_dndbeyond_target, parse_dndbeyond_json, set_imported_character_edition, ImportResult,
};
use atelier_core::profiles::{
    UserProfile, UserProfilesStore, DEFAULT_PROFILE_COLOR, PROFILE_COLOR_SWATCHES,
};
use atelier_core::system_pack::{
    builtin_pack, builtin_pack_setup, builtin_systems, default_pack_selection, is_group_active,
    validate_pack_selection, DerivedValue, FieldKind, OptionSelection, PackSelection,
    PackSetupSpec, SystemPack, TraitListItem, DEFAULT_SYSTEM_ID,
};
use atelier_net::cache::LruDiskCache;
use atelier_net::dndbeyond::{
    spawn_public_dndbeyond_fetch, DndBeyondFetchMessage, DndBeyondFetchTask,
};
use atelier_net::lobbies::{SavedLobbiesStore, SavedLobby};
use atelier_net::protocol::{
    parse_lobby_target, peer_id_for_secret_key, ClientRequest, PeerInfo, ServerBroadcast,
};
use atelier_net::session::{ClientCommand, HostCommand, NetBridge, NetEvent, RepaintFn};
use canvas::{
    CanvasAction, CanvasInputMode, CanvasState, CanvasTool, DetectedInputDevice, RulerSnapMode,
};
use eframe::egui;
use egui_phosphor::regular as icons;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RPG Atelier")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([960.0, 640.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "RPG Atelier",
        options,
        Box::new(|cc| Ok(Box::new(AtelierApp::new(cc.egui_ctx.clone())))),
    )
}

const OPP_ACTION_CUSTOM_DICE: &str = "custom_dice";
const OPP_ACTION_CUSTOM_TARGET: &str = "custom_target";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LauncherRole {
    Gm,
    Player,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DrawerTab {
    #[default]
    Play,
    Characters,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingDraftConflict {
    actor_id: i64,
    peer_id: String,
    peer_nickname: String,
    base_rev: i64,
    base_name: String,
    base_sheet_json: String,
    draft_name: String,
    draft_sheet_json: String,
    server_rev: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DraftResolution {
    AcceptDraft,
    MergeThreeWay,
    RejectDraft,
}

struct LoadedCampaignBundle {
    store: CampaignStore,
    snapshot: CampaignSnapshot,
}

struct CampaignLoadMessage {
    gen: u64,
    path: PathBuf,
    outcome: Result<LoadedCampaignBundle, String>,
}

struct PendingCampaignLoad {
    gen: u64,
    #[allow(dead_code)]
    path: PathBuf,
    rx: std::sync::mpsc::Receiver<CampaignLoadMessage>,
}

struct MapDecodeMessage {
    gen: u64,
    hash: String,
    outcome: Result<Option<(canvas::DecodedMapImage, canvas::DecodedMapImage)>, String>,
}

struct PendingMapDecode {
    gen: u64,
    hash: String,
    rx: std::sync::mpsc::Receiver<MapDecodeMessage>,
}

struct ThumbnailDecodeMessage {
    gen: u64,
    hash: String,
    outcome: Result<canvas::DecodedMapImage, String>,
}

struct PendingThumbnailDecode {
    pending_hashes: HashSet<String>,
    rx: std::sync::mpsc::Receiver<ThumbnailDecodeMessage>,
}

enum MapImportSource {
    Path(PathBuf),
    Bytes(Vec<u8>),
}

enum MapImportTarget {
    ReplaceActiveScene { scene_id: i64 },
    AddScene { map_kind: MapKind, custom_name: Option<String> },
}

struct ReadyMapImport {
    prepared: PreparedImage,
    decoded_map: canvas::DecodedMapImage,
    decoded_thumb: canvas::DecodedMapImage,
}

struct MapImportMessage {
    gen: u64,
    source_label: String,
    target: MapImportTarget,
    outcome: Result<ReadyMapImport, String>,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MapImportStage {
    Reading = 0,
    Decoding = 1,
    Resizing = 2,
    Encoding = 3,
    BuildingPreview = 4,
}

impl MapImportStage {
    fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Reading,
            1 => Self::Decoding,
            2 => Self::Resizing,
            3 => Self::Encoding,
            4 => Self::BuildingPreview,
            _ => Self::Decoding,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Reading => "Reading file...",
            Self::Decoding => "Decoding image...",
            Self::Resizing => "Resizing map...",
            Self::Encoding => "Encoding map...",
            Self::BuildingPreview => "Building preview...",
        }
    }
}

struct PendingMapImport {
    gen: u64,
    display_name: String,
    map_kind: MapKind,
    replace_scene_id: Option<i64>,
    stage: Arc<std::sync::atomic::AtomicU8>,
    rx: std::sync::mpsc::Receiver<MapImportMessage>,
}

impl PendingMapImport {
    fn current_stage(&self) -> MapImportStage {
        MapImportStage::from_u8(self.stage.load(std::sync::atomic::Ordering::Relaxed))
    }
}

struct CompendiumLoadMessage {
    gen: u64,
    registry: CompendiumRegistry,
    import_report: Option<CompendiumImportReport>,
}

struct PendingCompendiumLoad {
    gen: u64,
    rx: std::sync::mpsc::Receiver<CompendiumLoadMessage>,
}

#[derive(Debug, Clone)]
enum CompendiumListRow {
    SystemHeader { label: String, count: usize },
    Entry { registry_index: usize },
}

#[derive(Debug, Default)]
struct CompendiumBrowserCache {
    registry_rev: u64,
    total_packs: usize,
    total_entries: usize,
    system_filter: String,
    edition_filter: String,
    category_filter: String,
    search_query: String,
    system_counts: Vec<(String, String, usize)>,
    categories: Vec<String>,
    rows: Vec<CompendiumListRow>,
    entry_count: usize,
    valid: bool,
}

#[derive(Debug, Clone)]
struct CachedCompendiumPreview {
    registry_rev: u64,
    composite_key: String,
    entry: CompendiumEntry,
}

struct ActiveCompendiumPreview {
    pack_id: String,
    pack_name: String,
    edition: Option<String>,
    source: Option<String>,
    entry: CompendiumEntry,
}

#[derive(Debug, Clone)]
struct DndBeyondReviewDraft {
    name: String,
    edition: String,
    detected_edition: String,
    character: LocalCharacter,
    warnings: Vec<String>,
    source_label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompendiumPickKind {
    Folder,
    ZipFile,
}

#[derive(Debug, Clone)]
enum TraitRemoveTarget {
    CampaignActor(i64),
    OfflineActor { lobby_id: String, actor_id: i64 },
    VaultCharacter(String),
    GmOpposition,
}

#[derive(Debug, Clone)]
enum PendingDeleteAction {
    SavedCampaign {
        path: PathBuf,
        name: String,
    },
    SavedLobby {
        lobby_id: String,
        name: String,
    },
    Profile {
        id: String,
        name: String,
    },
    VaultCharacter {
        id: String,
        name: String,
    },
    VaultCompendiumSnapshot {
        local_id: String,
        snapshot_id: String,
        name: String,
    },
    CampaignActor {
        actor_id: i64,
        name: String,
    },
    CampaignScene {
        scene_id: i64,
        name: String,
        token_count: usize,
    },
    CampaignToken {
        token_id: i64,
        label: String,
    },
    InstalledCompendium {
        path: PathBuf,
        name: String,
    },
    CampaignCompendiumSnapshot {
        snapshot_id: String,
        name: String,
    },
    OppositionChallenge {
        challenge_id: i64,
        label: String,
    },
    TraitListItem {
        target: TraitRemoveTarget,
        field_id: String,
        index: usize,
        item_label: String,
    },
}

struct AtelierApp {
    repaint: RepaintFn,
    campaign_load_gen: u64,
    pending_campaign_load: Option<PendingCampaignLoad>,
    map_decode_gen: u64,
    pending_map_decode: Option<PendingMapDecode>,
    thumbnail_decode_gen: u64,
    pending_thumbnail_decode: Option<PendingThumbnailDecode>,
    map_import_gen: u64,
    pending_map_import: Option<PendingMapImport>,
    map_import_error: Option<String>,
    pending_map_file_pick: Option<std::sync::mpsc::Receiver<Result<Option<PathBuf>, String>>>,
    ready_decoded_map: Option<canvas::DecodedMapImage>,
    ready_decoded_thumbnails: Vec<canvas::DecodedMapImage>,
    failed_map_hash: Option<String>,
    failed_thumbnail_hashes: HashSet<String>,
    maps_popup_open: bool,
    new_map_name_input: String,
    new_map_kind_input: MapKind,
    map_rename_drafts: HashMap<i64, String>,
    launcher_role: Option<LauncherRole>,
    drawer_tab: DrawerTab,
    campaign_name_input: String,
    campaign_system_id: Option<String>,
    campaign_pack_selection: PackSelection,
    campaign_path_input: String,
    map_path_input: String,
    new_token_label: String,
    new_actor_name: String,
    actor_input: String,
    dice_input: String,
    actor_roll_mode_id: String,
    actor_roll_action_id: String,
    ticket_input: String,
    pending_join_id: Option<String>,
    connected_lobby_id: Option<String>,
    offline_draft_lobby_id: Option<String>,
    offline_selected_actor_id: Option<i64>,
    host_ticket: Option<String>,
    peers: Vec<PeerInfo>,
    is_remote_player: bool,
    status_message: String,
    store: Option<CampaignStore>,
    snapshot: Option<CampaignSnapshot>,
    active_pack: Option<SystemPack>,
    gm_sheet: serde_json::Map<String, serde_json::Value>,
    selected_actor_id: Option<i64>,
    pending_draft_conflicts: Vec<PendingDraftConflict>,
    opposition_target_actor_id: Option<i64>,
    opposition_action_id: String,
    opposition_label_input: String,
    opposition_static_target: i32,
    opposition_dice_input: String,
    apply_queued_challenge: bool,
    push_roll_as_contest: bool,
    contest_target_actor_id: Option<i64>,
    next_challenge_id: i64,
    remote_assets: HashMap<String, AssetRecord>,
    saved_lobbies: SavedLobbiesStore,
    saved_campaigns: SavedCampaignsStore,
    campaigns_dir: PathBuf,
    user_profiles: UserProfilesStore,
    character_vault: CharacterVaultStore,
    local_vault_view_open: bool,
    local_vault_creating: bool,
    local_vault_importing: bool,
    local_vault_editing: bool,
    local_vault_selected_id: Option<String>,
    local_vault_system_filter: String,
    local_vault_search: String,
    vault_new_name: String,
    vault_new_system_id: Option<String>,
    vault_new_pack_selection: PackSelection,
    vault_import_search: String,
    vault_transfer_profile_id: Option<String>,
    vault_link_picker_id: Option<String>,
    pending_vault_create_link: Option<(String, String)>,
    pending_vault_pushes: HashMap<(String, i64), String>,
    dndbeyond_modal_open: bool,
    dndbeyond_url_input: String,
    dndbeyond_error: Option<String>,
    dndbeyond_fetch_gen: u64,
    pending_dndbeyond_fetch: Option<DndBeyondFetchTask>,
    pending_dndbeyond_file_pick: Option<std::sync::mpsc::Receiver<Result<Option<PathBuf>, String>>>,
    dndbeyond_review: Option<DndBeyondReviewDraft>,
    compendiums_dir: PathBuf,
    compendium_registry: CompendiumRegistry,
    compendium_registry_rev: u64,
    compendium_load_gen: u64,
    pending_compendium_load: Option<PendingCompendiumLoad>,
    pending_compendium_path_pick: Option<std::sync::mpsc::Receiver<Result<Vec<PathBuf>, String>>>,
    compendium_manager_open: bool,
    compendium_browser_open: bool,
    compendium_manager_system_filter: String,
    compendium_browser_system_filter: String,
    compendium_browser_edition_filter: String,
    compendium_category_filter: String,
    compendium_search_input: String,
    compendium_selected_key: Option<String>,
    compendium_view_campaign_snapshots: bool,
    compendium_browser_cache: CompendiumBrowserCache,
    compendium_preview_cache: Option<CachedCompendiumPreview>,
    compendium_snapshot_preview_cache: Option<(String, i64, CompendiumEntry)>,
    profile_modal_open: bool,
    profile_editing_id: Option<String>,
    profile_name_input: String,
    profile_color_input: String,
    profile_id_popup: Option<String>,
    saved_lobby_id_popup: Option<String>,
    drawer_open: bool,
    dice_log_expanded: bool,
    lobby_id_popup_open: bool,
    hud_two_row: bool,
    hud_show_status: bool,
    pending_delete: Option<PendingDeleteAction>,
    pending_return_to_launcher: bool,
    camera_dirty_since: Option<f64>,
    last_synced_camera: Option<(i64, egui::Vec2, f32)>,
    pending_camera_center_scene_id: Option<i64>,
    canvas: CanvasState,
    net: NetBridge,
}

impl Default for AtelierApp {
    fn default() -> Self {
        Self::with_repaint(Arc::new(|| {}))
    }
}

impl AtelierApp {
    fn new(ctx: egui::Context) -> Self {
        theme::install(&ctx);
        Self::with_repaint(Arc::new(move || ctx.request_repaint()))
    }

    fn with_repaint(repaint: RepaintFn) -> Self {
        let protocol = String::from_utf8_lossy(atelier_net::ALPN_PROTOCOL);
        let net = NetBridge::new(Arc::clone(&repaint)).expect("failed to create networking runtime");
        let saved_lobbies_path = if cfg!(test) {
            std::env::temp_dir().join(format!(
                "rpg_atelier_test_saved_lobbies_{}.json",
                std::process::id()
            ))
        } else {
            SavedLobbiesStore::default_path()
        };
        let saved_lobbies = SavedLobbiesStore::open(&saved_lobbies_path).unwrap_or_else(|_| {
            SavedLobbiesStore::open(std::env::temp_dir().join("rpg_atelier_saved_lobbies.json"))
                .expect("fallback saved lobbies path")
        });
        let saved_campaigns_path = if cfg!(test) {
            std::env::temp_dir().join(format!(
                "rpg_atelier_test_saved_campaigns_{}.json",
                std::process::id()
            ))
        } else {
            SavedCampaignsStore::default_path()
        };
        let campaigns_dir = if cfg!(test) {
            std::env::temp_dir().join(format!(
                "rpg_atelier_test_campaigns_{}",
                std::process::id()
            ))
        } else {
            SavedCampaignsStore::default_campaigns_dir()
        };
        let saved_campaigns = SavedCampaignsStore::open(&saved_campaigns_path).unwrap_or_else(|_| {
            SavedCampaignsStore::open(std::env::temp_dir().join("rpg_atelier_saved_campaigns.json"))
                .expect("fallback saved campaigns path")
        });
        let user_profiles_path = if cfg!(test) {
            std::env::temp_dir().join(format!(
                "rpg_atelier_test_user_profiles_{}.json",
                std::process::id()
            ))
        } else {
            UserProfilesStore::default_path()
        };
        let user_profiles = UserProfilesStore::open(&user_profiles_path).unwrap_or_else(|_| {
            UserProfilesStore::open(std::env::temp_dir().join("rpg_atelier_user_profiles.json"))
                .expect("fallback user profiles path")
        });
        let character_vault_path = if cfg!(test) {
            std::env::temp_dir().join(format!(
                "rpg_atelier_test_character_vault_{}.json",
                std::process::id()
            ))
        } else {
            CharacterVaultStore::default_path()
        };
        let character_vault = CharacterVaultStore::open(&character_vault_path).unwrap_or_else(|_| {
            CharacterVaultStore::open(
                std::env::temp_dir().join("rpg_atelier_character_vault.json"),
            )
            .expect("fallback character vault path")
        });
        let compendiums_dir = if cfg!(test) {
            std::env::temp_dir().join(format!(
                "rpg_atelier_test_compendiums_{}",
                std::process::id()
            ))
        } else {
            default_compendiums_dir()
        };
        let mut app = Self {
            repaint,
            campaign_load_gen: 0,
            pending_campaign_load: None,
            map_decode_gen: 0,
            pending_map_decode: None,
            thumbnail_decode_gen: 0,
            pending_thumbnail_decode: None,
            map_import_gen: 0,
            pending_map_import: None,
            map_import_error: None,
            pending_map_file_pick: None,
            ready_decoded_map: None,
            ready_decoded_thumbnails: Vec::new(),
            failed_map_hash: None,
            failed_thumbnail_hashes: HashSet::new(),
            maps_popup_open: false,
            new_map_name_input: String::new(),
            new_map_kind_input: MapKind::Zone,
            map_rename_drafts: HashMap::new(),
            launcher_role: None,
            drawer_tab: DrawerTab::default(),
            campaign_name_input: String::new(),
            campaign_system_id: None,
            campaign_pack_selection: HashMap::new(),
            campaign_path_input: String::new(),
            map_path_input: String::new(),
            new_token_label: String::new(),
            new_actor_name: String::new(),
            actor_input: String::new(),
            dice_input: String::new(),
            actor_roll_mode_id: String::new(),
            actor_roll_action_id: String::new(),
            ticket_input: String::new(),
            pending_join_id: None,
            connected_lobby_id: None,
            offline_draft_lobby_id: None,
            offline_selected_actor_id: None,
            host_ticket: None,
            peers: Vec::new(),
            is_remote_player: false,
            status_message: format!("Ready ({protocol}) — create/open a campaign or join a lobby."),
            store: None,
            snapshot: None,
            active_pack: None,
            gm_sheet: serde_json::Map::new(),
            selected_actor_id: None,
            pending_draft_conflicts: Vec::new(),
            opposition_target_actor_id: None,
            opposition_action_id: String::new(),
            opposition_label_input: String::new(),
            opposition_static_target: 0,
            opposition_dice_input: String::new(),
            apply_queued_challenge: true,
            push_roll_as_contest: false,
            contest_target_actor_id: None,
            next_challenge_id: 1,
            remote_assets: HashMap::new(),
            saved_lobbies,
            saved_campaigns,
            campaigns_dir,
            user_profiles,
            character_vault,
            local_vault_view_open: false,
            local_vault_creating: false,
            local_vault_importing: false,
            local_vault_editing: false,
            local_vault_selected_id: None,
            local_vault_system_filter: String::new(),
            local_vault_search: String::new(),
            vault_new_name: String::new(),
            vault_new_system_id: None,
            vault_new_pack_selection: HashMap::new(),
            vault_import_search: String::new(),
            vault_transfer_profile_id: None,
            vault_link_picker_id: None,
            pending_vault_create_link: None,
            pending_vault_pushes: HashMap::new(),
            dndbeyond_modal_open: false,
            dndbeyond_url_input: String::new(),
            dndbeyond_error: None,
            dndbeyond_fetch_gen: 0,
            pending_dndbeyond_fetch: None,
            pending_dndbeyond_file_pick: None,
            dndbeyond_review: None,
            compendiums_dir,
            compendium_registry: CompendiumRegistry::default(),
            compendium_registry_rev: 0,
            compendium_load_gen: 0,
            pending_compendium_load: None,
            pending_compendium_path_pick: None,
            compendium_manager_open: false,
            compendium_browser_open: false,
            compendium_manager_system_filter: String::new(),
            compendium_browser_system_filter: String::new(),
            compendium_browser_edition_filter: String::new(),
            compendium_category_filter: String::new(),
            compendium_search_input: String::new(),
            compendium_selected_key: None,
            compendium_view_campaign_snapshots: false,
            compendium_browser_cache: CompendiumBrowserCache::default(),
            compendium_preview_cache: None,
            compendium_snapshot_preview_cache: None,
            profile_modal_open: false,
            profile_editing_id: None,
            profile_name_input: String::new(),
            profile_color_input: String::from(DEFAULT_PROFILE_COLOR),
            profile_id_popup: None,
            saved_lobby_id_popup: None,
            drawer_open: true,
            dice_log_expanded: false,
            lobby_id_popup_open: false,
            hud_two_row: false,
            hud_show_status: true,
            pending_delete: None,
            pending_return_to_launcher: false,
            camera_dirty_since: None,
            last_synced_camera: None,
            pending_camera_center_scene_id: None,
            canvas: CanvasState::default(),
            net,
        };
        if !cfg!(test) && app.compendiums_dir.is_dir() {
            app.trigger_compendium_reload();
        }
        app
    }

    fn reset_session_map_state(&mut self) {
        self.map_decode_gen += 1;
        self.pending_map_decode = None;
        self.thumbnail_decode_gen += 1;
        self.pending_thumbnail_decode = None;
        self.map_import_gen += 1;
        self.pending_map_import = None;
        self.map_import_error = None;
        self.pending_map_file_pick = None;
        self.ready_decoded_map = None;
        self.ready_decoded_thumbnails.clear();
        self.failed_map_hash = None;
        self.failed_thumbnail_hashes.clear();
        self.maps_popup_open = false;
        self.map_rename_drafts.clear();
        self.camera_dirty_since = None;
        self.last_synced_camera = None;
        self.pending_camera_center_scene_id = None;
    }

    fn create_campaign(&mut self) {
        let Some(system_id) = self
            .campaign_system_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
        else {
            self.status_message = String::from("Select a system pack before creating a campaign.");
            return;
        };

        self.net.stop_all();
        self.campaign_load_gen += 1;
        self.pending_campaign_load = None;
        self.reset_session_map_state();
        self.is_remote_player = false;
        self.pending_join_id = None;
        self.connected_lobby_id = None;
        self.offline_draft_lobby_id = None;
        self.offline_selected_actor_id = None;
        self.local_vault_view_open = false;
        self.local_vault_creating = false;
        self.local_vault_importing = false;
        self.local_vault_editing = false;
        self.local_vault_search.clear();
        self.vault_import_search.clear();
        self.close_dndbeyond_import_modal();
        self.pending_vault_create_link = None;
        self.pending_vault_pushes.clear();
        self.pending_draft_conflicts.clear();
        self.host_ticket = None;
        self.peers.clear();
        self.remote_assets.clear();

        let target_path = if self.campaign_path_input.trim().is_empty() {
            self.saved_campaigns
                .next_path_for_name_in(&self.campaigns_dir, &self.campaign_name_input)
        } else {
            PathBuf::from(self.campaign_path_input.trim())
        };

        let selection = if self.campaign_pack_selection.is_empty() {
            default_pack_selection(&system_id).unwrap_or_default()
        } else {
            self.campaign_pack_selection.clone()
        };

        match CampaignStore::create_with_options(
            &target_path,
            &self.campaign_name_input,
            &system_id,
            &selection,
        ) {
            Ok(store) => match store.load_snapshot() {
                Ok(snap) => {
                    let _ = self.saved_campaigns.upsert(
                        snap.metadata.name.clone(),
                        &target_path,
                        current_unix_seconds(),
                    );
                    self.status_message = format!(
                        "Created campaign '{}' at {}",
                        snap.metadata.name,
                        target_path.display()
                    );
                    self.launcher_role = Some(LauncherRole::Gm);
                    self.load_pack_for_snapshot(&snap);
                    self.selected_actor_id = snap.actors.first().map(|a| a.id);
                    self.snapshot = Some(snap);
                    self.store = Some(store);
                    self.canvas = CanvasState::default();
                    self.restore_active_scene_camera();
                }
                Err(err) => self.status_message = format!("Load error: {err}"),
            },
            Err(err) => self.status_message = format!("Create error: {err}"),
        }
    }

    fn open_campaign(&mut self) {
        let raw = self.campaign_path_input.trim().to_string();
        if raw.is_empty() {
            self.status_message = String::from("Select a saved campaign card or enter a file path.");
            return;
        }
        self.open_campaign_at(Path::new(&raw));
    }

    fn is_loading_campaign(&self) -> bool {
        self.pending_campaign_load.is_some()
    }

    fn is_decoding_map_texture(&self) -> bool {
        self.pending_map_decode.is_some()
    }

    fn is_decoding_thumbnail(&self, hash: &str) -> bool {
        self.pending_map_decode
            .as_ref()
            .is_some_and(|p| p.hash == hash)
            || self
                .pending_thumbnail_decode
                .as_ref()
                .is_some_and(|p| p.pending_hashes.contains(hash))
    }

    #[cfg(test)]
    fn is_decoding_map_thumbnails(&self) -> bool {
        self.pending_thumbnail_decode.is_some()
    }

    #[cfg(test)]
    fn is_importing_map(&self) -> bool {
        self.pending_map_import.is_some()
    }

    fn cancel_campaign_load(&mut self) {
        if !self.is_loading_campaign() {
            return;
        }
        self.campaign_load_gen += 1;
        self.pending_campaign_load = None;
        self.status_message = String::from("Campaign load cancelled.");
    }

    fn cancel_map_decode(&mut self) {
        if let Some(pending) = self.pending_map_decode.take() {
            self.map_decode_gen += 1;
            self.failed_map_hash = Some(pending.hash);
            self.status_message = String::from("Map texture load cancelled.");
        }
    }

    fn cancel_map_import(&mut self) {
        if self.pending_map_import.take().is_some() {
            self.map_import_gen += 1;
            self.map_import_error = None;
            self.status_message = String::from("Map import cancelled.");
        }
    }

    fn open_campaign_at(&mut self, path: &Path) {
        self.flush_active_scene_camera();
        self.net.stop_all();
        self.campaign_load_gen += 1;
        let gen = self.campaign_load_gen;
        self.pending_campaign_load = None;
        self.reset_session_map_state();
        self.is_remote_player = false;
        self.pending_join_id = None;
        self.connected_lobby_id = None;
        self.offline_draft_lobby_id = None;
        self.offline_selected_actor_id = None;
        self.local_vault_view_open = false;
        self.local_vault_creating = false;
        self.local_vault_importing = false;
        self.local_vault_editing = false;
        self.local_vault_search.clear();
        self.vault_import_search.clear();
        self.close_dndbeyond_import_modal();
        self.pending_vault_create_link = None;
        self.pending_vault_pushes.clear();
        self.pending_draft_conflicts.clear();
        self.host_ticket = None;
        self.peers.clear();
        self.remote_assets.clear();

        let path_buf = path.to_path_buf();
        self.status_message = format!("Loading campaign '{}'...", path.display());
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::clone(&self.repaint);
        let worker_path = path_buf.clone();

        std::thread::spawn(move || {
            let outcome = load_campaign_bundle_blocking(&worker_path);
            let _ = tx.send(CampaignLoadMessage {
                gen,
                path: worker_path,
                outcome,
            });
            (repaint)();
        });

        self.pending_campaign_load = Some(PendingCampaignLoad {
            gen,
            path: path_buf,
            rx,
        });
    }

    fn apply_campaign_load_message(&mut self, msg: CampaignLoadMessage) {
        if msg.gen != self.campaign_load_gen {
            return;
        }
        self.pending_campaign_load = None;
        match msg.outcome {
            Ok(bundle) => {
                let snap = bundle.snapshot;
                let _ = self.saved_campaigns.upsert(
                    snap.metadata.name.clone(),
                    &msg.path,
                    current_unix_seconds(),
                );
                let active_map_hash = snap.active_scene().and_then(|s| s.map_asset_hash.clone());
                let other_hashes: Vec<String> = snap
                    .scenes
                    .iter()
                    .filter_map(|s| s.map_asset_hash.as_ref())
                    .filter(|h| active_map_hash.as_deref() != Some(h.as_str()))
                    .cloned()
                    .collect();
                self.status_message = format!(
                    "Opened campaign '{}' ({} tokens, {} log entries)",
                    snap.metadata.name,
                    snap.tokens.len(),
                    snap.log_entries.len()
                );
                self.campaign_name_input = snap.metadata.name.clone();
                self.launcher_role = Some(LauncherRole::Gm);
                self.load_pack_for_snapshot(&snap);
                self.selected_actor_id = snap.actors.first().map(|a| a.id);
                self.snapshot = Some(snap);
                self.store = Some(bundle.store);
                self.canvas = CanvasState::default();
                self.reset_session_map_state();
                self.auto_sync_linked_vault_characters_on_local_open();
                self.restore_active_scene_camera();
                self.queue_missing_map_thumbnails(other_hashes);
            }
            Err(err) => self.status_message = err,
        }
    }

    fn poll_async_loads(&mut self) {
        if let Some(pending) = self.pending_campaign_load.as_ref() {
            match pending.rx.try_recv() {
                Ok(msg) => {
                    self.pending_campaign_load = None;
                    self.apply_campaign_load_message(msg);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if pending.gen == self.campaign_load_gen {
                        self.pending_campaign_load = None;
                        self.status_message = String::from("Campaign load aborted unexpectedly.");
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(pending) = self.pending_map_import.as_ref() {
            match pending.rx.try_recv() {
                Ok(msg) => {
                    self.pending_map_import = None;
                    self.apply_map_import_message(msg);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if pending.gen == self.map_import_gen {
                        self.pending_map_import = None;
                        let err = String::from("Map import stopped unexpectedly.");
                        self.map_import_error = Some(err.clone());
                        self.status_message = err;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = self.pending_map_file_pick.as_ref() {
            match rx.try_recv() {
                Ok(Ok(Some(path))) => {
                    self.pending_map_file_pick = None;
                    self.apply_picked_map_path(path);
                }
                Ok(Ok(None)) => {
                    self.pending_map_file_pick = None;
                    self.status_message = String::from("Map file selection cancelled.");
                }
                Ok(Err(err)) => {
                    self.pending_map_file_pick = None;
                    let msg = format!("File picker error: {err}");
                    if self.maps_popup_open {
                        self.map_import_error = Some(msg.clone());
                    }
                    self.status_message = msg;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.pending_map_file_pick = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = self.pending_compendium_path_pick.as_ref() {
            match rx.try_recv() {
                Ok(Ok(paths)) => {
                    self.pending_compendium_path_pick = None;
                    if paths.is_empty() {
                        self.status_message = String::from("Compendium selection cancelled.");
                    } else {
                        self.import_compendium_paths(paths);
                    }
                }
                Ok(Err(err)) => {
                    self.pending_compendium_path_pick = None;
                    self.status_message = format!("File picker error: {err}");
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.pending_compendium_path_pick = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(pending) = self.pending_compendium_load.as_ref() {
            match pending.rx.try_recv() {
                Ok(msg) => {
                    if msg.gen == self.compendium_load_gen {
                        let packs = msg.registry.total_packs();
                        let entries = msg.registry.total_entries();
                        self.set_compendium_registry(msg.registry);
                        if let Some(report) = msg.import_report {
                            self.status_message = format_import_status(&report, packs, entries);
                        } else if self.compendium_manager_open || self.compendium_browser_open {
                            self.status_message = format!(
                                "Indexed {entries} compendium entry/entries across {packs} pack(s)."
                            );
                        }
                    }
                    self.pending_compendium_load = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if pending.gen == self.compendium_load_gen {
                        self.pending_compendium_load = None;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(pending) = self.pending_dndbeyond_fetch.as_ref() {
            match pending.rx.try_recv() {
                Ok(msg) => {
                    self.pending_dndbeyond_fetch = None;
                    self.apply_dndbeyond_fetch_message(msg);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if pending.gen == self.dndbeyond_fetch_gen {
                        self.pending_dndbeyond_fetch = None;
                        self.dndbeyond_error =
                            Some(String::from("D&D Beyond fetch stopped unexpectedly."));
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = self.pending_dndbeyond_file_pick.as_ref() {
            match rx.try_recv() {
                Ok(Ok(Some(path))) => {
                    self.pending_dndbeyond_file_pick = None;
                    self.import_dndbeyond_json_path(&path);
                }
                Ok(Ok(None)) => {
                    self.pending_dndbeyond_file_pick = None;
                }
                Ok(Err(err)) => {
                    self.pending_dndbeyond_file_pick = None;
                    self.dndbeyond_error = Some(format!("File picker error: {err}"));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.pending_dndbeyond_file_pick = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    fn open_dndbeyond_import_modal(&mut self) {
        self.cancel_dndbeyond_fetch();
        self.local_vault_importing = false;
        self.local_vault_creating = false;
        self.dndbeyond_modal_open = true;
        self.dndbeyond_error = None;
        self.dndbeyond_review = None;
        self.pending_dndbeyond_file_pick = None;
    }

    fn close_dndbeyond_import_modal(&mut self) {
        self.cancel_dndbeyond_fetch();
        self.dndbeyond_modal_open = false;
        self.dndbeyond_error = None;
        self.dndbeyond_review = None;
        self.pending_dndbeyond_file_pick = None;
    }

    fn cancel_dndbeyond_fetch(&mut self) {
        self.dndbeyond_fetch_gen += 1;
        if let Some(mut task) = self.pending_dndbeyond_fetch.take() {
            task.cancel();
        }
    }

    fn start_dndbeyond_public_fetch(&mut self) {
        if let Err(err) = normalize_dndbeyond_target(&self.dndbeyond_url_input) {
            self.dndbeyond_error = Some(err.to_string());
            return;
        }
        self.cancel_dndbeyond_fetch();
        self.dndbeyond_error = None;
        self.dndbeyond_review = None;
        self.dndbeyond_fetch_gen += 1;
        let gen = self.dndbeyond_fetch_gen;
        let input = self.dndbeyond_url_input.trim().to_string();
        let repaint = Arc::clone(&self.repaint);
        self.pending_dndbeyond_fetch = Some(spawn_public_dndbeyond_fetch(gen, input, repaint));
    }

    fn apply_dndbeyond_fetch_message(&mut self, msg: DndBeyondFetchMessage) {
        if msg.gen != self.dndbeyond_fetch_gen {
            return;
        }
        match msg.outcome {
            Ok(imported) => {
                self.set_dndbeyond_review(imported, "Public D&D Beyond URL");
            }
            Err(err) => {
                self.dndbeyond_error = Some(err.to_string());
            }
        }
    }

    fn start_dndbeyond_json_file_pick(&mut self) {
        if self.pending_dndbeyond_file_pick.is_some() {
            return;
        }
        self.dndbeyond_error = None;
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::clone(&self.repaint);
        std::thread::spawn(move || {
            let result = pick_json_file_native();
            let _ = tx.send(result);
            (repaint)();
        });
        self.pending_dndbeyond_file_pick = Some(rx);
    }

    fn import_dndbeyond_json_path(&mut self, path: &Path) -> bool {
        let label = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("local .json");
        match std::fs::read(path) {
            Ok(bytes) => self.import_dndbeyond_json_bytes(&bytes, label),
            Err(err) => {
                self.dndbeyond_error =
                    Some(format!("Could not read '{}': {err}", path.display()));
                false
            }
        }
    }

    fn import_dndbeyond_json_bytes(&mut self, bytes: &[u8], source_label: &str) -> bool {
        self.cancel_dndbeyond_fetch();
        match parse_dndbeyond_json(bytes) {
            Ok(imported) => {
                self.set_dndbeyond_review(imported, source_label);
                true
            }
            Err(err) => {
                self.dndbeyond_error = Some(err.to_string());
                self.dndbeyond_review = None;
                false
            }
        }
    }

    fn set_dndbeyond_review(&mut self, imported: ImportResult, source_label: &str) {
        self.dndbeyond_error = None;
        self.dndbeyond_review = Some(DndBeyondReviewDraft {
            name: imported.character.name.clone(),
            edition: imported.detected_edition.clone(),
            detected_edition: imported.detected_edition,
            character: imported.character,
            warnings: imported.warnings,
            source_label: source_label.to_string(),
        });
    }

    fn save_dndbeyond_review_to_vault(&mut self) -> bool {
        let Some(mut draft) = self.dndbeyond_review.clone() else {
            return false;
        };
        if draft.name.trim().is_empty() {
            self.dndbeyond_error = Some(String::from("Character name must not be blank."));
            return false;
        }
        draft.character.name = draft.name.trim().to_string();
        if draft.character.edition.as_deref() != Some(draft.edition.as_str()) {
            if let Err(err) =
                set_imported_character_edition(&mut draft.character, &draft.edition)
            {
                self.dndbeyond_error = Some(err.to_string());
                return false;
            }
        }
        let profile_id = self.active_vault_profile_id();
        match self.character_vault.insert_character(
            draft.character,
            &profile_id,
            current_unix_seconds(),
        ) {
            Ok(saved) => {
                let saved_id = saved.id.clone();
                let saved_name = saved.name.clone();
                self.local_vault_selected_id = Some(saved_id);
                if !self.local_vault_system_filter.is_empty()
                    && !self
                        .local_vault_system_filter
                        .eq_ignore_ascii_case(DEFAULT_SYSTEM_ID)
                {
                    self.local_vault_system_filter = String::from(DEFAULT_SYSTEM_ID);
                }
                self.local_vault_creating = false;
                self.local_vault_importing = false;
                self.close_dndbeyond_import_modal();
                let vault_label = if self.is_gm_vault_context() {
                    "GM Character Vault"
                } else {
                    "Local Characters vault"
                };
                self.status_message = format!("Imported '{saved_name}' into {vault_label}.");
                true
            }
            Err(err) => {
                self.dndbeyond_error = Some(err.to_string());
                false
            }
        }
    }

    fn trigger_compendium_reload(&mut self) {
        self.compendium_load_gen += 1;
        let gen = self.compendium_load_gen;
        let dir = self.compendiums_dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::clone(&self.repaint);
        std::thread::spawn(move || {
            let registry = CompendiumRegistry::reload_from_dir(&dir);
            let _ = tx.send(CompendiumLoadMessage {
                gen,
                registry,
                import_report: None,
            });
            (repaint)();
        });
        self.pending_compendium_load = Some(PendingCompendiumLoad { gen, rx });
    }

    fn import_compendium_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        self.compendium_load_gen += 1;
        let gen = self.compendium_load_gen;
        let dir = self.compendiums_dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::clone(&self.repaint);
        std::thread::spawn(move || {
            let report = import_compendium_sources(&dir, &paths);
            let registry = CompendiumRegistry::reload_from_dir(&dir);
            let _ = tx.send(CompendiumLoadMessage {
                gen,
                registry,
                import_report: Some(report),
            });
            (repaint)();
        });
        self.pending_compendium_load = Some(PendingCompendiumLoad { gen, rx });
    }

    fn set_compendium_registry(&mut self, registry: CompendiumRegistry) {
        self.compendium_registry = registry;
        self.compendium_registry_rev += 1;
        self.compendium_browser_cache.valid = false;
        self.compendium_preview_cache = None;
    }

    #[cfg(test)]
    fn wait_for_compendium_load(&mut self) {
        if let Some(pending) = self.pending_compendium_load.take() {
            if let Ok(msg) = pending.rx.recv() {
                if msg.gen == self.compendium_load_gen {
                    self.set_compendium_registry(msg.registry);
                }
            }
        }
    }

    fn open_map_file_picker(&mut self) {
        if self.is_remote_player || self.pending_map_file_pick.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::clone(&self.repaint);
        std::thread::spawn(move || {
            let outcome = pick_map_file_native();
            let _ = tx.send(outcome);
            (repaint)();
        });
        self.pending_map_file_pick = Some(rx);
    }

    fn apply_picked_map_path(&mut self, path: PathBuf) {
        self.map_path_input = path.display().to_string();
        if self.new_map_name_input.trim().is_empty() {
            if let Some(stem) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.new_map_name_input = stem.to_string();
            }
        }
        self.status_message = format!("Selected map file '{}'", path.display());
    }

    fn open_compendium_path_picker(&mut self, kind: CompendiumPickKind) {
        if self.pending_compendium_path_pick.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::clone(&self.repaint);
        std::thread::spawn(move || {
            let outcome = pick_compendium_paths_native(kind);
            let _ = tx.send(outcome);
            (repaint)();
        });
        self.pending_compendium_path_pick = Some(rx);
    }

    #[cfg(test)]
    fn wait_for_campaign_load(&mut self) {
        if let Some(pending) = self.pending_campaign_load.take() {
            if let Ok(msg) = pending.rx.recv() {
                self.apply_campaign_load_message(msg);
            }
        }
    }

    #[cfg(test)]
    fn wait_for_map_import(&mut self) {
        if let Some(pending) = self.pending_map_import.take() {
            if let Ok(msg) = pending.rx.recv() {
                self.apply_map_import_message(msg);
            }
        }
    }

    fn start_hosting(&mut self) {
        self.flush_active_scene_camera();
        let (Some(store), Some(snap)) = (&self.store, &self.snapshot) else {
            self.status_message = String::from("Open or create a campaign before hosting.");
            return;
        };

        let host_key = match store.host_secret_key() {
            Ok(key) => key,
            Err(err) => {
                self.status_message = format!("Failed to load host identity: {err}");
                return;
            }
        };

        let initial_asset = snap
            .active_scene()
            .and_then(|s| s.map_asset_hash.as_deref())
            .and_then(|hash| store.load_asset(hash).ok().flatten())
            .map(|asset| (asset.hash, asset.data));

        self.pending_join_id = None;
        self.status_message = String::from("Starting P2P lobby...");
        self.net.start_host(host_key, snap.clone(), initial_asset);
    }

    fn stop_hosting(&mut self) {
        self.net.stop_host();
        self.host_ticket = None;
        self.lobby_id_popup_open = false;
        self.peers.clear();
        self.status_message = String::from("Stopped hosting P2P lobby.");
    }

    fn is_joining_lobby(&self) -> bool {
        self.pending_join_id.is_some()
    }

    fn join_lobby(&mut self) {
        if self.is_joining_lobby() {
            return;
        }
        let profile = self.user_profiles.active().clone();
        self.pending_join_id = Some(self.ticket_input.trim().to_string());
        self.status_message = format!("Connecting as '{}'...", profile.display_name);
        let cache_dir = if cfg!(test) {
            std::env::temp_dir().join(format!(
                "rpg_atelier_test_assets_{}",
                std::process::id()
            ))
        } else {
            LruDiskCache::default_cache_dir()
        };
        self.net.join_lobby(
            profile.display_name,
            profile.accent_color,
            profile.secret_key,
            self.ticket_input.clone(),
            cache_dir,
        );
        self.process_net_events();
    }

    fn join_saved_lobby(&mut self, lobby: &SavedLobby) {
        if self.is_joining_lobby() {
            return;
        }
        self.ticket_input = lobby.lobby_id.clone();
        self.join_lobby();
    }

    fn cancel_join(&mut self) {
        if !self.is_joining_lobby() {
            return;
        }
        self.net.leave_lobby();
        self.pending_join_id = None;
        self.status_message = String::from("Connection cancelled.");
    }

    fn open_create_profile_modal(&mut self) {
        self.profile_modal_open = true;
        self.profile_editing_id = None;
        self.profile_name_input.clear();
        self.profile_color_input = String::from(DEFAULT_PROFILE_COLOR);
    }

    fn open_edit_profile_modal(&mut self, profile: &UserProfile) {
        self.profile_modal_open = true;
        self.profile_editing_id = Some(profile.id.clone());
        self.profile_name_input = profile.display_name.clone();
        self.profile_color_input = profile.accent_color.clone();
    }

    fn save_profile_modal(&mut self) -> bool {
        let now = current_unix_seconds();
        if let Some(id) = self.profile_editing_id.clone() {
            match self.user_profiles.update(
                &id,
                &self.profile_name_input,
                &self.profile_color_input,
                now,
            ) {
                Ok(()) => {
                    self.profile_modal_open = false;
                    self.profile_editing_id = None;
                    self.status_message = format!(
                        "Updated profile '{}'.",
                        self.user_profiles.active().display_name
                    );
                    true
                }
                Err(err) => {
                    self.status_message = format!("Profile error: {err}");
                    false
                }
            }
        } else {
            let new_id = match self.user_profiles.create(
                &self.profile_name_input,
                &self.profile_color_input,
                now,
            ) {
                Ok(created) => created.id.clone(),
                Err(err) => {
                    self.status_message = format!("Profile error: {err}");
                    return false;
                }
            };
            let _ = self.user_profiles.set_active(&new_id);
            self.profile_modal_open = false;
            self.profile_editing_id = None;
            self.status_message = format!(
                "Created and switched to profile '{}'.",
                self.user_profiles.active().display_name
            );
            true
        }
    }

    fn switch_active_profile(&mut self, id: &str) {
        match self.user_profiles.set_active(id) {
            Ok(()) => {
                self.local_vault_selected_id = None;
                self.local_vault_system_filter.clear();
                self.vault_link_picker_id = None;
                self.status_message = format!(
                    "Switched active profile to '{}'.",
                    self.user_profiles.active().display_name
                );
            }
            Err(err) => {
                self.status_message = format!("Profile error: {err}");
            }
        }
    }

    fn remove_profile(&mut self, id: &str) {
        match self.user_profiles.remove(id, current_unix_seconds()) {
            Ok(true) => {
                if self.profile_editing_id.as_deref() == Some(id) {
                    self.profile_editing_id = None;
                    self.profile_name_input.clear();
                }
                self.status_message = format!(
                    "Removed profile; active profile is '{}'.",
                    self.user_profiles.active().display_name
                );
            }
            Ok(false) => {}
            Err(err) => self.status_message = format!("Profile remove error: {err}"),
        }
    }

    fn leave_lobby(&mut self) {
        self.net.leave_lobby();
        self.is_remote_player = false;
        self.pending_join_id = None;
        self.connected_lobby_id = None;
        self.pending_vault_create_link = None;
        self.pending_vault_pushes.clear();
        self.pending_delete = None;
        self.hud_two_row = false;
        self.hud_show_status = true;
        self.pending_return_to_launcher = false;
        self.snapshot = None;
        self.active_pack = None;
        self.gm_sheet.clear();
        self.selected_actor_id = None;
        self.push_roll_as_contest = false;
        self.contest_target_actor_id = None;
        self.peers.clear();
        self.remote_assets.clear();
        self.canvas = CanvasState::default();
        self.reset_session_map_state();
        self.status_message = String::from("Left P2P lobby.");
    }

    fn close_campaign(&mut self) {
        self.flush_active_scene_camera();
        self.net.stop_all();
        self.campaign_load_gen += 1;
        self.pending_campaign_load = None;
        self.reset_session_map_state();
        self.is_remote_player = false;
        self.pending_join_id = None;
        self.connected_lobby_id = None;
        self.offline_draft_lobby_id = None;
        self.offline_selected_actor_id = None;
        self.local_vault_view_open = false;
        self.local_vault_creating = false;
        self.local_vault_importing = false;
        self.local_vault_editing = false;
        self.local_vault_search.clear();
        self.vault_import_search.clear();
        self.close_dndbeyond_import_modal();
        self.pending_vault_create_link = None;
        self.pending_vault_pushes.clear();
        self.pending_draft_conflicts.clear();
        self.pending_delete = None;
        self.hud_two_row = false;
        self.hud_show_status = true;
        self.pending_return_to_launcher = false;
        self.host_ticket = None;
        self.lobby_id_popup_open = false;
        self.store = None;
        self.snapshot = None;
        self.active_pack = None;
        self.gm_sheet.clear();
        self.selected_actor_id = None;
        self.push_roll_as_contest = false;
        self.contest_target_actor_id = None;
        self.peers.clear();
        self.remote_assets.clear();
        self.canvas = CanvasState::default();
        self.status_message = String::from("Returned to Launcher.");
    }

    fn load_pack_for_snapshot(&mut self, snap: &CampaignSnapshot) {
        let (pack_opt, err_opt) =
            compile_pack_for_campaign(&snap.metadata.system_id, snap.system_config.as_ref());
        if let Some(err) = err_opt {
            self.status_message = err;
        }
        if let Some(pack) = pack_opt {
            self.actor_roll_mode_id = pack.default_roll_mode_id();
            self.actor_roll_action_id = pack
                .manifest
                .roll_actions
                .iter()
                .find(|a| !a.gm_only)
                .map(|a| a.id.clone())
                .unwrap_or_default();
            self.opposition_action_id = resolve_opposition_action(Some(&pack), "").0;
            self.gm_sheet = pack.default_sheet();
            self.active_pack = Some(pack);
        } else {
            self.actor_roll_action_id.clear();
            self.opposition_action_id.clear();
            self.gm_sheet.clear();
            self.active_pack = None;
        }
    }

    fn save_and_broadcast_actor_update(&mut self, actor: &ActorRecord) -> Option<ActorRecord> {
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return None;
        };
        match store.update_actor(actor) {
            Ok(saved) => {
                if let Some(existing) = snap.actors.iter_mut().find(|a| a.id == saved.id) {
                    *existing = saved.clone();
                }
                sync_linked_token_labels(snap, &saved);
                if self.net.is_hosting() {
                    self.net
                        .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                    self.net.send_host(HostCommand::Broadcast(
                        ServerBroadcast::ActorUpserted {
                            actor: saved.clone(),
                        },
                    ));
                }
                if !self.is_remote_player {
                    let profile_id = self.active_vault_profile_id();
                    if let Ok(secret) = store.host_secret_key() {
                        let lobby_id = peer_id_for_secret_key(&secret);
                        let is_clean_match = self
                            .character_vault
                            .find_by_link(&profile_id, &lobby_id, saved.id)
                            .and_then(|local| {
                                local
                                    .link_for(&lobby_id, saved.id)
                                    .map(|link| (local.id.clone(), !local.is_dirty_for_link(link)))
                            });
                        if let Some((local_id, true)) = is_clean_match {
                            let _ = self.character_vault.pull_from_campaign(
                                &local_id,
                                &lobby_id,
                                saved.id,
                                saved.rev,
                                &saved.name,
                                &saved.sheet_json,
                                current_unix_seconds(),
                            );
                        }
                    }
                }
                Some(saved)
            }
            Err(err) => {
                self.status_message = format!("Character save error: {err}");
                None
            }
        }
    }

    fn resolve_draft_conflict(&mut self, actor_id: i64, resolution: DraftResolution) {
        let Some(pos) = self
            .pending_draft_conflicts
            .iter()
            .position(|c| c.actor_id == actor_id)
        else {
            return;
        };
        let conflict = self.pending_draft_conflicts.remove(pos);
        let Some(existing) = self
            .snapshot
            .as_ref()
            .and_then(|s| s.actors.iter().find(|a| a.id == actor_id))
            .cloned()
        else {
            return;
        };

        let mut updated = existing.clone();
        match resolution {
            DraftResolution::AcceptDraft => {
                if !conflict.draft_name.trim().is_empty() {
                    updated.name = conflict.draft_name.trim().to_string();
                }
                updated.sheet_json = conflict.draft_sheet_json;
            }
            DraftResolution::MergeThreeWay => {
                if !conflict.draft_name.trim().is_empty()
                    && conflict.draft_name.trim() != conflict.base_name.trim()
                {
                    updated.name = conflict.draft_name.trim().to_string();
                }
                updated.sheet_json = merge_three_way_sheet_json(
                    self.active_pack.as_ref(),
                    &conflict.base_sheet_json,
                    &existing.sheet_json,
                    &conflict.draft_sheet_json,
                );
            }
            DraftResolution::RejectDraft => {}
        }

        if let Some(saved) = self.save_and_broadcast_actor_update(&updated) {
            let verb = match resolution {
                DraftResolution::AcceptDraft => "Accepted offline draft for",
                DraftResolution::MergeThreeWay => "Merged offline draft for",
                DraftResolution::RejectDraft => "Rejected offline draft for",
            };
            self.status_message = format!("{verb} '{}'.", saved.name);
        }
    }

    fn local_peer_id(&self) -> String {
        peer_id_for_secret_key(&self.user_profiles.active().secret_key)
    }

    fn can_edit_actor(&self, actor: &ActorRecord) -> bool {
        !self.is_remote_player || actor_accessible_to(actor, &self.local_peer_id())
    }

    fn create_actor(&mut self) {
        let default_sheet_json = self
            .active_pack
            .as_ref()
            .and_then(|p| serde_json::to_string(&p.default_sheet()).ok())
            .unwrap_or_else(|| String::from("{}"));
        let name = if self.new_actor_name.trim().is_empty() {
            "New Character"
        } else {
            self.new_actor_name.trim()
        }
        .to_string();

        if self.is_remote_player {
            self.new_actor_name.clear();
            self.net.send_client(ClientCommand::SendRequest(
                ClientRequest::CreateActor {
                    name,
                    sheet_json: default_sheet_json,
                    system_id: None,
                    edition: None,
                    from_vault: false,
                },
            ));
            self.status_message = String::from("Creating character...");
            return;
        }

        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        match store.create_actor(&name, None, &default_sheet_json) {
            Ok(actor) => {
                self.selected_actor_id = Some(actor.id);
                self.new_actor_name.clear();
                snap.actors.push(actor.clone());
                self.status_message = format!("Created character '{}'", actor.name);
                if self.net.is_hosting() {
                    self.net
                        .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                    self.net.send_host(HostCommand::Broadcast(
                        ServerBroadcast::ActorUpserted { actor },
                    ));
                }
            }
            Err(err) => self.status_message = format!("Character create error: {err}"),
        }
    }

    fn apply_actor_update(&mut self, actor: ActorRecord) {
        if self.is_remote_player {
            if self.can_edit_actor(&actor) {
                if let Some(snap) = &mut self.snapshot {
                    if let Some(existing) = snap.actors.iter_mut().find(|a| a.id == actor.id) {
                        *existing = actor.clone();
                    }
                    sync_linked_token_labels(snap, &actor);
                }
                self.net.send_client(ClientCommand::SendRequest(
                    ClientRequest::UpdateActorSheet {
                        actor_id: actor.id,
                        name: actor.name,
                        sheet_json: actor.sheet_json,
                    },
                ));
            }
            return;
        }

        let _ = self.save_and_broadcast_actor_update(&actor);
    }

    fn delete_actor(&mut self, actor_id: i64) {
        if self.is_remote_player {
            return;
        }
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        if let Err(err) = store.delete_actor(actor_id) {
            self.status_message = format!("Character delete error: {err}");
            return;
        }
        snap.actors.retain(|a| a.id != actor_id);
        self.pending_draft_conflicts.retain(|c| c.actor_id != actor_id);
        for token in &mut snap.tokens {
            if token.actor_id == Some(actor_id) {
                token.actor_id = None;
            }
        }
        if self.selected_actor_id == Some(actor_id) {
            self.selected_actor_id = snap.actors.first().map(|a| a.id);
        }
        if self.net.is_hosting() {
            self.net
                .send_host(HostCommand::UpdateSnapshot(snap.clone()));
            self.net.send_host(HostCommand::Broadcast(
                ServerBroadcast::ActorDeleted { actor_id },
            ));
        }
    }

    fn delete_token(&mut self, token_id: i64) {
        let Some(store) = &self.store else {
            return;
        };
        if let Err(err) = store.delete_token(token_id) {
            self.status_message = format!("Token delete error: {err}");
            return;
        }
        if let Some(snap) = &mut self.snapshot {
            snap.tokens.retain(|t| t.id != token_id);
            if self.canvas.selected_token_id == Some(token_id) {
                self.canvas.selected_token_id = None;
            }
            if self.net.is_hosting() {
                self.net
                    .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                self.net.send_host(HostCommand::Broadcast(
                    ServerBroadcast::TokenDeleted { token_id },
                ));
            }
        }
    }

    fn execute_pending_delete(&mut self, action: PendingDeleteAction) {
        match action {
            PendingDeleteAction::SavedCampaign { path, .. } => {
                if let Err(err) = self.saved_campaigns.remove(&path) {
                    self.status_message = format!("Failed to remove saved campaign: {err}");
                }
            }
            PendingDeleteAction::SavedLobby { lobby_id, .. } => {
                if self.offline_draft_lobby_id.as_deref() == Some(lobby_id.as_str()) {
                    self.offline_draft_lobby_id = None;
                    self.offline_selected_actor_id = None;
                }
                if let Err(err) = self.saved_lobbies.remove(&lobby_id) {
                    self.status_message = format!("Failed to remove saved lobby: {err}");
                }
            }
            PendingDeleteAction::Profile { id, .. } => {
                self.remove_profile(&id);
            }
            PendingDeleteAction::VaultCharacter { id, .. } => match self.character_vault.delete(&id)
            {
                Ok(true) => {
                    if self.local_vault_selected_id.as_deref() == Some(id.as_str()) {
                        self.local_vault_selected_id = None;
                        self.local_vault_editing = false;
                    }
                    self.status_message = String::from("Deleted character from Local Vault.");
                }
                Ok(false) => {}
                Err(err) => self.status_message = format!("Delete error: {err}"),
            },
            PendingDeleteAction::VaultCompendiumSnapshot {
                local_id,
                snapshot_id,
                ..
            } => {
                let _ = self.character_vault.remove_compendium_snapshot(
                    &local_id,
                    &snapshot_id,
                    current_unix_seconds(),
                );
            }
            PendingDeleteAction::CampaignActor { actor_id, .. } => {
                self.delete_actor(actor_id);
            }
            PendingDeleteAction::CampaignScene { scene_id, .. } => {
                self.delete_scene(scene_id);
            }
            PendingDeleteAction::CampaignToken { token_id, .. } => {
                self.delete_token(token_id);
            }
            PendingDeleteAction::InstalledCompendium { path, .. } => {
                self.remove_installed_compendium(&path);
            }
            PendingDeleteAction::CampaignCompendiumSnapshot { snapshot_id, .. } => {
                self.remove_compendium_snapshot_from_campaign(&snapshot_id);
            }
            PendingDeleteAction::OppositionChallenge { challenge_id, .. } => {
                self.remove_challenge(challenge_id);
            }
            PendingDeleteAction::TraitListItem {
                target,
                field_id,
                index,
                ..
            } => match target {
                TraitRemoveTarget::CampaignActor(actor_id) => {
                    if let (Some(snap), Some(pack)) = (&self.snapshot, &self.active_pack) {
                        if let Some(mut actor) =
                            snap.actors.iter().find(|a| a.id == actor_id).cloned()
                        {
                            let mut sheet = pack.parse_sheet(&actor.sheet_json);
                            if remove_trait_list_item_from_sheet(
                                &mut sheet,
                                Some(pack),
                                &field_id,
                                index,
                            ) {
                                if let Ok(json) = serde_json::to_string(&sheet) {
                                    actor.sheet_json = json;
                                    self.apply_actor_update(actor);
                                }
                            }
                        }
                    }
                }
                TraitRemoveTarget::OfflineActor { lobby_id, actor_id } => {
                    let local_id = self.local_peer_id();
                    if let Some(cached) = self
                        .saved_lobbies
                        .actors_for_peer(&lobby_id, &local_id)
                        .into_iter()
                        .find(|c| c.actor_id == actor_id)
                    {
                        let pack_opt = self
                            .saved_lobbies
                            .list()
                            .iter()
                            .find(|l| l.lobby_id == lobby_id)
                            .and_then(|l| {
                                compile_pack_for_campaign(
                                    &l.system_id,
                                    l.system_config.as_ref(),
                                )
                                .0
                            });
                        let mut sheet = pack_opt
                            .as_ref()
                            .map(|p| p.parse_sheet(&cached.draft_sheet_json))
                            .unwrap_or_else(|| {
                                serde_json::from_str(&cached.draft_sheet_json).unwrap_or_default()
                            });
                        if remove_trait_list_item_from_sheet(
                            &mut sheet,
                            pack_opt.as_ref(),
                            &field_id,
                            index,
                        ) {
                            if let Ok(json) = serde_json::to_string(&sheet) {
                                let _ = self.saved_lobbies.update_actor_draft(
                                    &lobby_id,
                                    &local_id,
                                    actor_id,
                                    &cached.draft_name,
                                    &json,
                                    current_unix_seconds(),
                                );
                            }
                        }
                    }
                }
                TraitRemoveTarget::VaultCharacter(local_id) => {
                    if let Some(ch) = self.character_vault.get(&local_id).cloned() {
                        let pack_opt = ch.compile_pack().ok();
                        let mut sheet = pack_opt
                            .as_ref()
                            .map(|p| p.parse_sheet(&ch.sheet_json))
                            .unwrap_or_else(|| {
                                serde_json::from_str(&ch.sheet_json).unwrap_or_default()
                            });
                        if remove_trait_list_item_from_sheet(
                            &mut sheet,
                            pack_opt.as_ref(),
                            &field_id,
                            index,
                        ) {
                            if let Ok(json) = serde_json::to_string(&sheet) {
                                let _ = self.character_vault.update_sheet(
                                    &local_id,
                                    &ch.name,
                                    &json,
                                    current_unix_seconds(),
                                );
                            }
                        }
                    }
                }
                TraitRemoveTarget::GmOpposition => {
                    let _ = remove_trait_list_item_from_sheet(
                        &mut self.gm_sheet,
                        self.active_pack.as_ref(),
                        &field_id,
                        index,
                    );
                }
            },
        }
    }

    fn render_delete_confirm_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_delete.clone() else {
            return;
        };

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.pending_delete = None;
            return;
        }

        let (headline, detail, confirm_label) = match &pending {
            PendingDeleteAction::SavedCampaign { name, .. } => (
                format!("Remove saved campaign \"{name}\"?"),
                String::from("Removes this campaign from the saved list (keeps its .sqlite file on disk)."),
                "Confirm Delete",
            ),
            PendingDeleteAction::SavedLobby { name, .. } => (
                format!("Remove saved lobby \"{name}\"?"),
                String::from("Removes this lobby bookmark and its cached offline drafts from local storage."),
                "Confirm Delete",
            ),
            PendingDeleteAction::Profile { name, .. } => (
                format!("Delete profile \"{name}\"?"),
                String::from("Permanently deletes this profile and its peer identity key from disk."),
                "Confirm Delete",
            ),
            PendingDeleteAction::VaultCharacter { name, .. } => (
                format!("Delete vault character \"{name}\"?"),
                String::from("Permanently deletes this local character from your Character Vault on disk."),
                "Confirm Delete",
            ),
            PendingDeleteAction::VaultCompendiumSnapshot { name, .. } => (
                format!("Remove snapshot \"{name}\"?"),
                String::from("Removes this attached compendium snapshot from the local vault character."),
                "Confirm Delete",
            ),
            PendingDeleteAction::CampaignActor { name, .. } => (
                format!("Delete character \"{name}\"?"),
                String::from("Permanently removes this character sheet from the campaign database and unlinks its tokens."),
                "Confirm Delete",
            ),
            PendingDeleteAction::CampaignScene {
                name, token_count, ..
            } => (
                format!("Delete map \"{name}\"?"),
                format!("Permanently deletes this map and its {token_count} token(s) from the campaign database."),
                "Confirm Delete",
            ),
            PendingDeleteAction::CampaignToken { label, .. } => (
                format!("Delete token \"{label}\"?"),
                String::from("Permanently removes this token from the active scene."),
                "Confirm Delete",
            ),
            PendingDeleteAction::InstalledCompendium { name, .. } => (
                format!("Remove compendium pack \"{name}\"?"),
                String::from("Deletes the copied compendium pack file from your local compendiums folder on disk."),
                "Confirm Delete",
            ),
            PendingDeleteAction::CampaignCompendiumSnapshot { name, .. } => (
                format!("Remove snapshot \"{name}\"?"),
                String::from("Removes this compendium snapshot from the campaign database."),
                "Confirm Delete",
            ),
            PendingDeleteAction::OppositionChallenge { label, .. } => (
                format!("Dismiss challenge \"{label}\"?"),
                String::from("Removes this queued opposition challenge for this session."),
                "Confirm Delete",
            ),
            PendingDeleteAction::TraitListItem { item_label, .. } => (
                format!("Remove \"{item_label}\"?"),
                String::from("Removes this row from the sheet."),
                "Confirm Delete",
            ),
        };

        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::new("delete_confirm_backdrop"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    rect,
                    0.0,
                    egui::Color32::from_rgba_premultiplied(8, 10, 14, 175),
                );
            });

        let mut cancel_clicked = false;
        let mut confirm_clicked = false;
        egui::Window::new("Confirm Delete")
            .id(egui::Id::new("delete_confirm_modal"))
            .order(egui::Order::Tooltip)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(380.0, 0.0))
            .frame(theme::card_frame().fill(theme::BG_PANEL))
            .show(ctx, |ui| {
                ui.label(theme::section_icon_title(icons::TRASH, &headline));
                ui.add_space(6.0);
                ui.add(egui::Label::new(theme::muted(detail)).wrap());
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(theme::danger_button(icons::TRASH, confirm_label))
                            .clicked()
                        {
                            confirm_clicked = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel_clicked = true;
                        }
                    });
                });
            });

        if confirm_clicked {
            if let Some(action) = self.pending_delete.take() {
                self.execute_pending_delete(action);
            }
        } else if cancel_clicked {
            self.pending_delete = None;
        }
    }

    fn open_compendium_manager(&mut self) {
        self.compendium_manager_open = true;
        self.compendium_browser_open = false;
        self.maps_popup_open = false;
    }

    fn open_compendium_browser(&mut self, preferred_system: Option<String>) {
        self.compendium_browser_open = true;
        self.compendium_manager_open = false;
        self.maps_popup_open = false;
        let (active_sys, active_ed) = self.active_compendium_context();
        self.compendium_browser_system_filter = preferred_system
            .filter(|s| !s.is_empty())
            .or_else(|| active_sys.clone())
            .unwrap_or_default();
        self.compendium_browser_edition_filter =
            if self.compendium_browser_system_filter.eq_ignore_ascii_case("dnd5e")
                && active_sys
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("dnd5e"))
            {
                active_ed.unwrap_or_default()
            } else {
                String::new()
            };
    }

    fn remove_installed_compendium(&mut self, path: &Path) {
        match remove_compendium_item(&self.compendiums_dir, path) {
            Ok(true) => {
                self.trigger_compendium_reload();
                self.status_message = String::from("Removed compendium pack from local folder.");
            }
            Ok(false) => {}
            Err(err) => self.status_message = format!("Compendium remove error: {err}"),
        }
    }

    fn active_compendium_context(&self) -> (Option<String>, Option<String>) {
        if let Some(snap) = &self.snapshot {
            let edition = self
                .active_pack
                .as_ref()
                .and_then(|p| p.manifest.config.get("edition"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            return (Some(snap.metadata.system_id.clone()), edition);
        }
        if let Some(lobby_id) = &self.offline_draft_lobby_id {
            if let Some(lobby) = self
                .saved_lobbies
                .list()
                .iter()
                .find(|l| &l.lobby_id == lobby_id)
            {
                let edition = lobby.system_config.as_ref().and_then(|cfg| {
                    serde_json::from_str::<atelier_core::system_pack::PackManifest>(
                        &cfg.manifest_json,
                    )
                    .ok()
                    .and_then(|m| {
                        m.config
                            .get("edition")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                    })
                });
                let sys = (!lobby.system_id.trim().is_empty()).then(|| lobby.system_id.clone());
                return (sys, edition);
            }
        }
        if self.local_vault_view_open {
            let profile_id = self.active_vault_profile_id();
            let list = self.character_vault.list_for_profile(&profile_id);
            let selected = self
                .local_vault_selected_id
                .as_deref()
                .and_then(|id| list.iter().find(|c| c.id == id).copied())
                .filter(|c| {
                    self.local_vault_system_filter.is_empty()
                        || c.system_id
                            .eq_ignore_ascii_case(&self.local_vault_system_filter)
                })
                .or_else(|| {
                    list.iter()
                        .copied()
                        .find(|c| {
                            self.local_vault_system_filter.is_empty()
                                || c.system_id
                                    .eq_ignore_ascii_case(&self.local_vault_system_filter)
                        })
                });
            if let Some(ch) = selected {
                return (Some(ch.system_id.clone()), ch.edition.clone());
            }
            if !self.local_vault_system_filter.is_empty() {
                return (Some(self.local_vault_system_filter.clone()), None);
            }
            if let Some(sys) = &self.vault_new_system_id {
                let ed = self
                    .vault_new_pack_selection
                    .get("edition")
                    .and_then(|v| v.first())
                    .cloned();
                return (Some(sys.clone()), ed);
            }
        }
        let edition = self
            .campaign_pack_selection
            .get("edition")
            .and_then(|v| v.first())
            .cloned();
        (self.campaign_system_id.clone(), edition)
    }

    fn save_and_broadcast_compendium_snapshot(&mut self, snapshot: CompendiumSnapshot) -> bool {
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return false;
        };
        match store.upsert_compendium_snapshot(&snapshot) {
            Ok(saved) => {
                upsert_snapshot_in_memory(&mut snap.compendium_snapshots, saved.clone());
                if self.net.is_hosting() {
                    self.net
                        .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                    self.net.send_host(HostCommand::Broadcast(
                        ServerBroadcast::CompendiumSnapshotUpserted {
                            snapshot: saved.clone(),
                        },
                    ));
                }
                self.status_message = format!("Saved compendium snapshot '{}'.", saved.name);
                true
            }
            Err(err) => {
                self.status_message = format!("Compendium snapshot save error: {err}");
                false
            }
        }
    }

    fn add_compendium_entry_to_campaign(&mut self, pack_id: &str, entry: &CompendiumEntry) -> bool {
        let Ok(comp_snap) =
            CompendiumSnapshot::from_entry(pack_id, entry, current_unix_seconds() as i64)
        else {
            return false;
        };
        if self.is_remote_player {
            if let Some(snap) = &mut self.snapshot {
                upsert_snapshot_in_memory(&mut snap.compendium_snapshots, comp_snap.clone());
            }
            self.net.send_client(ClientCommand::SendRequest(
                ClientRequest::UpsertCompendiumSnapshot {
                    snapshot: comp_snap,
                },
            ));
            self.status_message = format!("Synced '{}' snapshot to GM.", entry.name);
            return true;
        }
        self.save_and_broadcast_compendium_snapshot(comp_snap)
    }

    fn remove_compendium_snapshot_from_campaign(&mut self, snapshot_id: &str) {
        if self.is_remote_player {
            return;
        }
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        match store.delete_compendium_snapshot(snapshot_id) {
            Ok(true) => {
                snap.compendium_snapshots.retain(|s| s.id != snapshot_id);
                if self.net.is_hosting() {
                    self.net
                        .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                    self.net.send_host(HostCommand::Broadcast(
                        ServerBroadcast::CompendiumSnapshotDeleted {
                            snapshot_id: snapshot_id.to_string(),
                        },
                    ));
                }
                self.status_message = String::from("Removed compendium snapshot from campaign.");
            }
            Ok(false) => {}
            Err(err) => {
                self.status_message = format!("Snapshot delete error: {err}");
            }
        }
    }

    fn add_compendium_entry_to_selected_character(
        &mut self,
        pack_id: &str,
        entry: &CompendiumEntry,
    ) -> bool {
        let actors = self.visible_actors();
        let Some(mut actor) = self
            .selected_actor_id
            .and_then(|id| actors.iter().find(|a| a.id == id).cloned())
            .or_else(|| actors.first().cloned())
        else {
            self.status_message = String::from("Select a character before applying a compendium entry.");
            return false;
        };
        if !self.can_edit_actor(&actor) {
            self.status_message = String::from("Selected character is read-only.");
            return false;
        }
        let mut sheet = self
            .active_pack
            .as_ref()
            .map(|p| p.parse_sheet(&actor.sheet_json))
            .unwrap_or_else(|| {
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(
                    &actor.sheet_json,
                )
                .unwrap_or_default()
            });
        apply_entry_to_sheet(&mut sheet, pack_id, entry);
        let Ok(json) = serde_json::to_string(&sheet) else {
            return false;
        };
        actor.sheet_json = json;
        self.apply_actor_update(actor.clone());
        let _ = self.add_compendium_entry_to_campaign(pack_id, entry);
        self.status_message = format!("Applied '{}' to '{}'.", entry.name, actor.name);
        true
    }

    fn current_campaign_lobby_id(&self) -> Option<String> {
        if self.is_remote_player {
            self.connected_lobby_id.clone()
        } else {
            self.store
                .as_ref()
                .and_then(|s| s.host_secret_key().ok())
                .map(|k| peer_id_for_secret_key(&k))
        }
    }

    fn current_campaign_edition(&self) -> Option<String> {
        self.active_pack
            .as_ref()
            .and_then(|p| p.manifest.config.get("edition"))
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| {
                self.snapshot.as_ref().and_then(|s| {
                    s.system_config.as_ref().and_then(|cfg| {
                        atelier_core::character_vault::extract_manifest_edition(&cfg.manifest_json)
                    })
                })
            })
    }

    fn is_gm_vault_context(&self) -> bool {
        if self.snapshot.is_some() {
            !self.is_remote_player
        } else {
            self.launcher_role == Some(LauncherRole::Gm)
        }
    }

    fn active_vault_profile_id(&self) -> String {
        if self.is_gm_vault_context() {
            String::from(GM_VAULT_PROFILE_ID)
        } else {
            self.user_profiles.active().id.clone()
        }
    }

    fn add_compendium_entry_to_selected_vault_character(
        &mut self,
        pack_id: &str,
        entry: &CompendiumEntry,
    ) -> bool {
        let profile_id = self.active_vault_profile_id();
        let target_id = {
            let list = self.character_vault.list_for_profile(&profile_id);
            self.local_vault_selected_id
                .as_deref()
                .and_then(|id| list.iter().find(|c| c.id == id).map(|c| c.id.clone()))
                .or_else(|| list.first().map(|c| c.id.clone()))
        };
        let Some(local_id) = target_id else {
            self.status_message =
                String::from("Create or select a local character before applying an entry.");
            return false;
        };
        match self.character_vault.apply_compendium_entry(
            &local_id,
            pack_id,
            entry,
            current_unix_seconds(),
        ) {
            Ok(updated) => {
                self.status_message = format!("Applied '{}' to '{}'.", entry.name, updated.name);
                true
            }
            Err(err) => {
                self.status_message = format!("Failed to apply entry: {err}");
                false
            }
        }
    }

    fn create_vault_character(&mut self) -> bool {
        let Some(system_id) = self
            .vault_new_system_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
        else {
            self.status_message =
                String::from("Select a system pack before creating a local character.");
            return false;
        };
        let name = if self.vault_new_name.trim().is_empty() {
            String::from("New Character")
        } else {
            self.vault_new_name.trim().to_string()
        };
        let selection = if self.vault_new_pack_selection.is_empty() {
            default_pack_selection(&system_id).unwrap_or_default()
        } else {
            self.vault_new_pack_selection.clone()
        };
        let profile_id = self.active_vault_profile_id();
        match self.character_vault.create(
            &profile_id,
            &name,
            &system_id,
            selection,
            current_unix_seconds(),
        ) {
            Ok(created) => {
                self.local_vault_selected_id = Some(created.id.clone());
                if !self.local_vault_system_filter.is_empty()
                    && !self
                        .local_vault_system_filter
                        .eq_ignore_ascii_case(&created.system_id)
                {
                    self.local_vault_system_filter = created.system_id.clone();
                }
                self.local_vault_creating = false;
                self.local_vault_editing = true;
                self.vault_new_name.clear();
                self.status_message = format!("Created local character '{}'.", created.name);
                true
            }
            Err(err) => {
                self.status_message = format!("Local character create error: {err}");
                false
            }
        }
    }

    fn import_vault_character_as_gm(&mut self, local_id: &str) -> bool {
        if self.is_remote_player {
            return false;
        }
        let Some(lobby_id) = self.current_campaign_lobby_id() else {
            return false;
        };
        let Some(local) = self.character_vault.get(local_id).cloned() else {
            return false;
        };
        let edition = self.current_campaign_edition();
        let (camp_name, camp_sys) = {
            let Some(snap) = &self.snapshot else {
                return false;
            };
            if let Err(err) =
                local.check_campaign_compatibility(&snap.metadata.system_id, edition.as_deref())
            {
                self.status_message = err.to_string();
                return false;
            }
            (snap.metadata.name.clone(), snap.metadata.system_id.clone())
        };
        let created_actor = {
            let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
                return false;
            };
            match store.create_actor(&local.name, None, &local.sheet_json) {
                Ok(actor) => {
                    self.selected_actor_id = Some(actor.id);
                    snap.actors.push(actor.clone());
                    if self.net.is_hosting() {
                        self.net
                            .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                        self.net.send_host(HostCommand::Broadcast(
                            ServerBroadcast::ActorUpserted {
                                actor: actor.clone(),
                            },
                        ));
                    }
                    actor
                }
                Err(err) => {
                    self.status_message = format!("Vault import error: {err}");
                    return false;
                }
            }
        };
        for comp_snap in local.compendium_snapshots {
            let _ = self.save_and_broadcast_compendium_snapshot(comp_snap);
        }
        if let Err(err) = self.character_vault.bind_link(
            &local.id,
            &lobby_id,
            &camp_name,
            &camp_sys,
            edition.as_deref(),
            created_actor.id,
            created_actor.rev,
            &created_actor.name,
            &created_actor.sheet_json,
            current_unix_seconds(),
        ) {
            self.status_message = format!("Vault link error: {err}");
            return false;
        }
        self.set_campaign_actor_vault_linked(created_actor.id, true);
        self.status_message = format!("Imported and linked '{}' from Vault.", created_actor.name);
        true
    }

    fn request_create_actor_from_vault(&mut self, local_id: &str) -> bool {
        if !self.is_remote_player {
            return false;
        }
        let Some(local) = self.character_vault.get(local_id).cloned() else {
            return false;
        };
        let edition = self.current_campaign_edition();
        let Some(snap) = &self.snapshot else {
            return false;
        };
        if let Err(err) =
            local.check_campaign_compatibility(&snap.metadata.system_id, edition.as_deref())
        {
            self.status_message = err.to_string();
            return false;
        }
        let default_sheet_json = self
            .active_pack
            .as_ref()
            .and_then(|p| serde_json::to_string(&p.default_sheet()).ok())
            .unwrap_or_else(|| String::from("{}"));
        let clean_sheet = sanitize_player_sheet_json(
            self.active_pack.as_ref(),
            &default_sheet_json,
            &local.sheet_json,
        )
        .unwrap_or_else(|| local.sheet_json.clone());
        self.pending_vault_create_link = Some((local.id.clone(), local.name.clone()));
        for comp_snap in local.compendium_snapshots {
            self.net.send_client(ClientCommand::SendRequest(
                ClientRequest::UpsertCompendiumSnapshot {
                    snapshot: comp_snap,
                },
            ));
        }
        self.net
            .send_client(ClientCommand::SendRequest(ClientRequest::CreateActor {
                name: local.name.clone(),
                sheet_json: clean_sheet,
                system_id: Some(local.system_id),
                edition: local.edition,
                from_vault: true,
            }));
        self.status_message = format!("Creating linked character '{}' from Vault...", local.name);
        true
    }

    fn link_vault_character_to_actor(
        &mut self,
        local_id: &str,
        actor: &ActorRecord,
        push_after: bool,
    ) -> bool {
        let Some(lobby_id) = self.current_campaign_lobby_id() else {
            return false;
        };
        if self.is_remote_player
            && actor.owner_peer_id.as_deref() != Some(self.local_peer_id().as_str())
        {
            self.status_message = String::from(
                "Only characters strictly assigned to your profile can link to Vault.",
            );
            return false;
        }
        let edition = self.current_campaign_edition();
        let (camp_name, camp_sys) = {
            let Some(snap) = &self.snapshot else {
                return false;
            };
            (snap.metadata.name.clone(), snap.metadata.system_id.clone())
        };
        if let Err(err) = self.character_vault.bind_link(
            local_id,
            &lobby_id,
            &camp_name,
            &camp_sys,
            edition.as_deref(),
            actor.id,
            actor.rev,
            &actor.name,
            &actor.sheet_json,
            current_unix_seconds(),
        ) {
            self.status_message = err.to_string();
            return false;
        }
        if self.is_remote_player {
            self.net.send_client(ClientCommand::SendRequest(
                ClientRequest::SetActorVaultLinked {
                    actor_id: actor.id,
                    linked: true,
                },
            ));
        } else {
            self.set_campaign_actor_vault_linked(actor.id, true);
        }
        if push_after {
            self.push_vault_character_to_campaign(local_id, actor)
        } else {
            self.pull_campaign_actor_to_vault(local_id, actor)
        }
    }

    fn push_vault_character_to_campaign(&mut self, local_id: &str, actor: &ActorRecord) -> bool {
        let Some(lobby_id) = self.current_campaign_lobby_id() else {
            return false;
        };
        let Some(local) = self.character_vault.get(local_id).cloned() else {
            return false;
        };
        let Some(link) = local.link_for(&lobby_id, actor.id).cloned() else {
            return false;
        };
        let edition = self.current_campaign_edition();
        if let Some(snap) = &self.snapshot {
            if let Err(err) =
                local.check_campaign_compatibility(&snap.metadata.system_id, edition.as_deref())
            {
                self.status_message = err.to_string();
                return false;
            }
        }

        if self.is_remote_player {
            if actor.owner_peer_id.as_deref() != Some(self.local_peer_id().as_str()) {
                self.status_message = String::from(
                    "Only characters strictly assigned to your profile can push from Vault.",
                );
                return false;
            }
            self.pending_vault_pushes
                .insert((lobby_id, actor.id), local.id.clone());
            self.net.send_client(ClientCommand::SendRequest(
                ClientRequest::SubmitActorDraft {
                    actor_id: actor.id,
                    base_rev: link.last_synced_rev,
                    base_name: link.last_synced_name,
                    base_sheet_json: link.last_synced_sheet_json,
                    draft_name: local.name.clone(),
                    draft_sheet_json: local.sheet_json.clone(),
                    system_id: Some(local.system_id),
                    edition: local.edition,
                },
            ));
            self.status_message = format!("Pushed '{}' to GM for sync...", local.name);
            return true;
        }

        let mut updated = actor.clone();
        updated.name = local.name.clone();
        updated.sheet_json = sanitize_player_sheet_json(
            self.active_pack.as_ref(),
            &actor.sheet_json,
            &local.sheet_json,
        )
        .unwrap_or(local.sheet_json);
        let Some(saved) = self.save_and_broadcast_actor_update(&updated) else {
            return false;
        };
        let _ = self.character_vault.pull_from_campaign(
            local_id,
            &lobby_id,
            saved.id,
            saved.rev,
            &saved.name,
            &saved.sheet_json,
            current_unix_seconds(),
        );
        self.status_message = format!("Pushed '{}' to campaign (rev {}).", saved.name, saved.rev);
        true
    }

    fn pull_campaign_actor_to_vault(&mut self, local_id: &str, actor: &ActorRecord) -> bool {
        let Some(lobby_id) = self.current_campaign_lobby_id() else {
            return false;
        };
        match self.character_vault.pull_from_campaign(
            local_id,
            &lobby_id,
            actor.id,
            actor.rev,
            &actor.name,
            &actor.sheet_json,
            current_unix_seconds(),
        ) {
            Ok(updated) => {
                self.status_message =
                    format!("Pulled '{}' (rev {}) into Vault.", updated.name, actor.rev);
                true
            }
            Err(err) => {
                self.status_message = format!("Pull to Vault error: {err}");
                false
            }
        }
    }

    fn set_campaign_actor_vault_linked(&mut self, actor_id: i64, linked: bool) {
        if self.is_remote_player {
            return;
        }
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        if let Ok(Some(saved)) = store.set_actor_vault_linked(actor_id, linked) {
            if let Some(existing) = snap.actors.iter_mut().find(|a| a.id == saved.id) {
                *existing = saved.clone();
            }
            if self.net.is_hosting() {
                self.net
                    .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                self.net
                    .send_host(HostCommand::Broadcast(ServerBroadcast::ActorUpserted {
                        actor: saved,
                    }));
            }
        }
    }

    fn unlink_vault_character(&mut self, local_id: &str, actor_id: i64) -> bool {
        let Some(lobby_id) = self.current_campaign_lobby_id() else {
            return false;
        };
        match self
            .character_vault
            .unlink(local_id, &lobby_id, actor_id, current_unix_seconds())
        {
            Ok(removed) => {
                if removed {
                    if self.is_remote_player {
                        self.net.send_client(ClientCommand::SendRequest(
                            ClientRequest::SetActorVaultLinked {
                                actor_id,
                                linked: false,
                            },
                        ));
                    } else {
                        self.set_campaign_actor_vault_linked(actor_id, false);
                    }
                    self.status_message = String::from("Unlinked character from campaign.");
                }
                removed
            }
            Err(err) => {
                self.status_message = format!("Unlink error: {err}");
                false
            }
        }
    }

    fn auto_sync_linked_vault_characters_on_connect(&mut self, lobby_id: &str) {
        let local_peer_id = self.local_peer_id();
        let active_profile_id = self.active_vault_profile_id();
        let edition = self.current_campaign_edition();
        let Some(snap) = &self.snapshot else {
            return;
        };
        let camp_sys = snap.metadata.system_id.clone();
        let owned_actors: Vec<ActorRecord> = snap
            .actors
            .iter()
            .filter(|a| a.owner_peer_id.as_deref() == Some(local_peer_id.as_str()))
            .cloned()
            .collect();
        let camp_name = snap.metadata.name.clone();

        let mut pushed_count = 0usize;
        let mut pulled_count = 0usize;
        let mut diverged_count = 0usize;
        for actor in owned_actors {
            let local_link_match = self
                .character_vault
                .find_by_link(&active_profile_id, lobby_id, actor.id)
                .map(|c| c.id.clone());
            let linked_now = local_link_match.is_some();
            if actor.vault_linked != linked_now {
                self.net.send_client(ClientCommand::SendRequest(
                    ClientRequest::SetActorVaultLinked {
                        actor_id: actor.id,
                        linked: linked_now,
                    },
                ));
            }
            let Some((local_id, status)) = self
                .character_vault
                .find_by_link(&active_profile_id, lobby_id, actor.id)
                .and_then(|local| {
                    local
                        .check_campaign_compatibility(&camp_sys, edition.as_deref())
                        .ok()?;
                    let st = local.sync_status(lobby_id, actor.id, actor.rev)?;
                    Some((local.id.clone(), st))
                })
            else {
                continue;
            };
            match status {
                VaultSyncStatus::Synced => {}
                VaultSyncStatus::LocalAhead => {
                    if self.push_vault_character_to_campaign(&local_id, &actor) {
                        pushed_count += 1;
                    }
                }
                VaultSyncStatus::Diverged => {
                    if self.push_vault_character_to_campaign(&local_id, &actor) {
                        diverged_count += 1;
                    }
                }
                VaultSyncStatus::CampaignAhead => {
                    if self.pull_campaign_actor_to_vault(&local_id, &actor) {
                        pulled_count += 1;
                    }
                }
            }
        }

        let mut parts = Vec::new();
        if pushed_count + diverged_count > 0 {
            parts.push(format!(
                "submitted {} linked Vault character(s) for sync",
                pushed_count + diverged_count
            ));
        }
        if pulled_count > 0 {
            parts.push(format!(
                "updated {} linked Vault character(s) from campaign",
                pulled_count
            ));
        }
        if !parts.is_empty() {
            self.status_message = format!("Joined '{}' — {}.", camp_name, parts.join("; "));
        }
    }

    fn auto_sync_linked_vault_characters_on_local_open(&mut self) {
        if self.is_remote_player {
            return;
        }
        let Some(lobby_id) = self.current_campaign_lobby_id() else {
            return;
        };
        let active_profile_id = self.active_vault_profile_id();
        let edition = self.current_campaign_edition();
        let Some(snap) = &self.snapshot else {
            return;
        };
        let camp_sys = snap.metadata.system_id.clone();
        let actors = snap.actors.clone();

        let mut pushed = 0usize;
        let mut pulled = 0usize;
        let mut diverged = 0usize;
        for actor in actors {
            let Some((local_id, status)) = self
                .character_vault
                .find_by_link(&active_profile_id, &lobby_id, actor.id)
                .and_then(|local| {
                    local
                        .check_campaign_compatibility(&camp_sys, edition.as_deref())
                        .ok()?;
                    let st = local.sync_status(&lobby_id, actor.id, actor.rev)?;
                    Some((local.id.clone(), st))
                })
            else {
                continue;
            };
            match status {
                VaultSyncStatus::Synced => {}
                VaultSyncStatus::LocalAhead => {
                    if self.push_vault_character_to_campaign(&local_id, &actor) {
                        pushed += 1;
                    }
                }
                VaultSyncStatus::CampaignAhead => {
                    if self.pull_campaign_actor_to_vault(&local_id, &actor) {
                        pulled += 1;
                    }
                }
                VaultSyncStatus::Diverged => {
                    diverged += 1;
                }
            }
        }
        if pushed > 0 || pulled > 0 || diverged > 0 {
            let mut notes = Vec::new();
            if pushed > 0 {
                notes.push(format!("pushed {pushed} local Vault update(s)"));
            }
            if pulled > 0 {
                notes.push(format!("pulled {pulled} campaign update(s)"));
            }
            if diverged > 0 {
                notes.push(format!(
                    "{diverged} diverged Vault character(s) need Push/Pull in Characters"
                ));
            }
            self.status_message = format!("Vault sync: {}.", notes.join(", "));
        }
    }

    fn visible_challenges_for_actor(&self, actor_id: i64) -> Vec<OppositionChallenge> {
        self.snapshot
            .as_ref()
            .map(|s| {
                s.opposition_queue
                    .iter()
                    .filter(|c| {
                        (c.target_actor_id.is_none() || c.target_actor_id == Some(actor_id))
                            && c.source_actor_id != Some(actor_id)
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    fn push_contest_challenge(
        &mut self,
        source_actor_id: i64,
        source_actor_name: &str,
        outcome: &dice::RollOutcome,
        matched_challenge: Option<&OppositionChallenge>,
        target_hint: Option<i64>,
    ) -> bool {
        let matched_target = matched_challenge.map(|c| c.target);
        if outcome.all_excluded
            || outcome.total <= 0
            || !beat_queued_challenge(outcome, matched_target)
        {
            return false;
        }
        let target_actor_id = matched_challenge
            .and_then(|c| c.source_actor_id)
            .filter(|&sid| sid != source_actor_id)
            .or_else(|| target_hint.filter(|&tid| tid != source_actor_id));
        let challenge = OppositionChallenge {
            id: self.next_challenge_id,
            target_actor_id,
            source_actor_id: Some(source_actor_id),
            label: format!("Contest: {source_actor_name}"),
            target: outcome.total,
            summary: outcome.summary(),
        };
        self.next_challenge_id += 1;
        if let Some(snap) = &mut self.snapshot {
            snap.opposition_queue.push(challenge);
            return true;
        }
        false
    }

    fn broadcast_challenge_queue(&self) {
        if !self.net.is_hosting() {
            return;
        }
        if let Some(snap) = &self.snapshot {
            self.net
                .send_host(HostCommand::UpdateSnapshot(snap.clone()));
            self.net.send_host(HostCommand::Broadcast(
                ServerBroadcast::ChallengeQueueUpdated {
                    queue: snap.opposition_queue.clone(),
                },
            ));
        }
    }

    fn push_challenge(&mut self, challenge: OppositionChallenge) {
        if let Some(snap) = &mut self.snapshot {
            snap.opposition_queue.push(challenge);
        }
        self.broadcast_challenge_queue();
    }

    fn remove_challenge(&mut self, challenge_id: i64) {
        if let Some(snap) = &mut self.snapshot {
            snap.opposition_queue.retain(|c| c.id != challenge_id);
        }
        self.broadcast_challenge_queue();
    }

    fn clear_challenges(&mut self) {
        if let Some(snap) = &mut self.snapshot {
            snap.opposition_queue.clear();
        }
        self.broadcast_challenge_queue();
    }

    fn raise_gm_opposition(
        &mut self,
        pack_action: Option<(&str, &str)>,
        custom_expr: Option<&str>,
        static_target: Option<i32>,
    ) {
        let mut target_name = String::from("All");
        let target_complications = if let (Some(tid), Some(snap)) =
            (self.opposition_target_actor_id, &self.snapshot)
        {
            if let Some(actor) = snap.actors.iter().find(|a| a.id == tid) {
                target_name = actor.name.clone();
                serde_json::from_str::<serde_json::Value>(&actor.sheet_json)
                    .ok()
                    .and_then(|v| v.get("complications_list").cloned())
            } else {
                None
            }
        } else {
            None
        };

        let (target_val, summary, default_label) = if let Some((act_id, act_label)) = pack_action {
            let Some(pack) = &self.active_pack else {
                self.status_message = String::from("No system pack loaded.");
                return;
            };
            let mut eval_sheet = self.gm_sheet.clone();
            eval_sheet.retain(|k, _| gm_field_relevant_for_action(k, act_id));
            if let Some(comp) = target_complications {
                eval_sheet.insert(String::from("complications_list"), comp);
            }
            let mode_id = if self.actor_roll_mode_id.is_empty() {
                pack.default_roll_mode_id()
            } else {
                self.actor_roll_mode_id.clone()
            };
            let expr = match pack.build_roll_expression(&eval_sheet, act_id, &mode_id) {
                Ok(e) => e,
                Err(err) => {
                    self.status_message = format!("Opposition script error: {err}");
                    return;
                }
            };
            match dice::evaluate(&expr) {
                Ok(outcome) => (
                    outcome.target.unwrap_or(outcome.total),
                    outcome.summary(),
                    act_label.to_string(),
                ),
                Err(err) => {
                    self.status_message = format!("Opposition roll error: {err}");
                    return;
                }
            }
        } else if let Some(expr) = custom_expr {
            match dice::evaluate(expr) {
                Ok(outcome) => (
                    outcome.target.unwrap_or(outcome.total),
                    outcome.summary(),
                    expr.trim().to_string(),
                ),
                Err(err) => {
                    self.status_message = format!("Opposition roll error: {err}");
                    return;
                }
            }
        } else if let Some(st) = static_target {
            (st, format!("Static Target {st}"), String::from("Target"))
        } else {
            return;
        };

        let label_raw = self.opposition_label_input.trim();
        let label = if label_raw.is_empty() {
            default_label
        } else {
            label_raw.to_string()
        };
        let challenge = OppositionChallenge {
            id: self.next_challenge_id,
            target_actor_id: self.opposition_target_actor_id,
            source_actor_id: None,
            label: label.clone(),
            target: target_val,
            summary: summary.clone(),
        };
        self.next_challenge_id += 1;

        if let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) {
            let content = format!("[Opposition -> {target_name}: {label}] {summary}");
            if let Ok(entry) = store.append_log("roll", "GM", &content) {
                snap.log_entries.push(entry.clone());
                self.status_message = format!("GM raised {label} (Target {target_val})");
                if self.net.is_hosting() {
                    self.net
                        .send_host(HostCommand::Broadcast(ServerBroadcast::LogAppended { entry }));
                }
            }
        }
        self.push_challenge(challenge);
    }

    fn trigger_actor_check(&mut self, actor: &ActorRecord, action_id: &str, action_label: &str) {
        let Some(pack) = &self.active_pack else {
            self.status_message = String::from("No system pack loaded.");
            return;
        };
        let active_challenge = if self.apply_queued_challenge {
            self.visible_challenges_for_actor(actor.id)
                .into_iter()
                .next()
        } else {
            None
        };
        let mut sheet = pack.parse_sheet(&actor.sheet_json);
        if let Some(ch) = &active_challenge {
            if ch.target > 0 {
                sheet.insert(String::from("_target"), serde_json::Value::from(ch.target));
            }
        }
        let mode_id = if self.actor_roll_mode_id.is_empty() {
            pack.default_roll_mode_id()
        } else {
            self.actor_roll_mode_id.clone()
        };
        let expression = match pack.build_roll_expression(&sheet, action_id, &mode_id) {
            Ok(expr) => expr,
            Err(err) => {
                self.status_message = format!("Check script error: {err}");
                return;
            }
        };
        let mode_label = pack.roll_mode_label(&mode_id);
        let base_label = if mode_label.is_empty() {
            action_label.to_string()
        } else {
            format!("{action_label} ({mode_label})")
        };
        let label = match &active_challenge {
            Some(ch) => format!("{base_label} vs {}", ch.label),
            None => base_label,
        };

        if self.is_remote_player {
            if !self.can_edit_actor(actor) {
                return;
            }
            self.net.send_client(ClientCommand::SendRequest(
                ClientRequest::RollActorCheck {
                    actor_id: actor.id,
                    action_label: label,
                    expression,
                    challenge_id: active_challenge.map(|c| c.id),
                    push_as_contest: self.push_roll_as_contest,
                    contest_target_actor_id: None,
                },
            ));
            return;
        }

        let matched_challenge = active_challenge;
        let push_contest = self.push_roll_as_contest;
        let contest_target_hint = self.contest_target_actor_id;
        let mut queue_changed = false;
        let mut evaluated_outcome = None;
        if let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) {
            match dice::evaluate(&expression) {
                Ok(outcome) => {
                    let fallback_target = matched_challenge.as_ref().map(|ch| ch.target);
                    let content = format!("[{label}] {}", outcome.summary_with_target(fallback_target));
                    if let Ok(entry) = store.append_log("roll", &actor.name, &content) {
                        snap.log_entries.push(entry.clone());
                        if let Some(ch) = &matched_challenge {
                            snap.opposition_queue.retain(|c| c.id != ch.id);
                            queue_changed = true;
                        }
                        self.status_message = format!("{} rolled {content}", actor.name);
                        if self.net.is_hosting() {
                            self.net
                                .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                            self.net.send_host(HostCommand::Broadcast(
                                ServerBroadcast::LogAppended { entry },
                            ));
                        }
                        evaluated_outcome = Some(outcome);
                    }
                }
                Err(err) => self.status_message = format!("Check roll error: {err}"),
            }
        }
        if let Some(outcome) = evaluated_outcome {
            if push_contest
                && self.push_contest_challenge(
                    actor.id,
                    &actor.name,
                    &outcome,
                    matched_challenge.as_ref(),
                    contest_target_hint,
                )
            {
                queue_changed = true;
            }
            if queue_changed {
                self.broadcast_challenge_queue();
            }
        }
    }

    fn sync_active_scene_to_net(&self) {
        if self.is_remote_player || !self.net.is_hosting() {
            return;
        }
        let (Some(store), Some(snap)) = (&self.store, &self.snapshot) else {
            return;
        };
        let Some(scene) = snap.active_scene().cloned() else {
            return;
        };
        self.net
            .send_host(HostCommand::UpdateSnapshot(snap.clone()));
        if let Some(asset) = scene
            .map_asset_hash
            .as_deref()
            .and_then(|hash| store.load_asset(hash).ok().flatten())
        {
            self.net.send_host(HostCommand::PublishMapAndSyncScene {
                scene,
                asset_hash: asset.hash,
                data: asset.data,
            });
        } else {
            self.net
                .send_host(HostCommand::Broadcast(ServerBroadcast::SceneUpdated {
                    scene,
                    active_asset: None,
                }));
        }
    }

    fn stage_ready_map_textures(
        &mut self,
        width: u32,
        height: u32,
        decoded_map: canvas::DecodedMapImage,
        decoded_thumb: canvas::DecodedMapImage,
    ) {
        self.map_decode_gen += 1;
        self.pending_map_decode = None;
        self.failed_map_hash = None;
        self.failed_thumbnail_hashes.remove(&decoded_thumb.hash);
        self.ready_decoded_map = Some(decoded_map);
        self.ready_decoded_thumbnails
            .retain(|t| t.hash != decoded_thumb.hash);
        self.ready_decoded_thumbnails.push(decoded_thumb);
        self.canvas.camera.reset(Some([width, height]));
        if let Some(scene_id) = self.snapshot.as_ref().and_then(|s| s.active_scene_id) {
            self.last_synced_camera = Some((
                scene_id,
                self.canvas.camera.center,
                self.canvas.camera.zoom,
            ));
        }
        self.camera_dirty_since = None;
    }

    fn resolve_map_import_name(
        custom_name: Option<&str>,
        source_label: &str,
        map_kind: MapKind,
        fallback_index: usize,
    ) -> String {
        let derived_stem = Path::new(source_label)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        custom_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| derived_stem.map(str::to_string))
            .unwrap_or_else(|| format!("{} {}", map_kind.label(), fallback_index))
    }

    fn start_map_import(
        &mut self,
        source: MapImportSource,
        source_label: String,
        target: MapImportTarget,
    ) {
        if self.is_remote_player {
            self.status_message = String::from("Only the GM can modify campaign maps.");
            return;
        }
        if self.store.is_none() || self.snapshot.is_none() {
            self.status_message =
                String::from("Create or open a campaign before importing a map.");
            return;
        }
        self.map_import_error = None;
        if matches!(target, MapImportTarget::AddScene { .. }) {
            self.flush_active_scene_camera();
        }
        let (display_name, map_kind, replace_scene_id) = match &target {
            MapImportTarget::ReplaceActiveScene { scene_id } => {
                let (name, kind) = self
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.scenes.iter().find(|sc| sc.id == *scene_id))
                    .map(|sc| (sc.name.clone(), sc.map_kind))
                    .unwrap_or_else(|| (source_label.clone(), MapKind::Zone));
                (name, kind, Some(*scene_id))
            }
            MapImportTarget::AddScene {
                map_kind,
                custom_name,
            } => {
                let fallback_index = self
                    .snapshot
                    .as_ref()
                    .map(|s| s.scenes.len() + 1)
                    .unwrap_or(1);
                let name = Self::resolve_map_import_name(
                    custom_name.as_deref(),
                    &source_label,
                    *map_kind,
                    fallback_index,
                );
                (name, *map_kind, None)
            }
        };
        self.map_import_gen += 1;
        let gen = self.map_import_gen;
        self.status_message = format!("Importing map '{display_name}'...");

        let stage = Arc::new(std::sync::atomic::AtomicU8::new(
            MapImportStage::Reading as u8,
        ));
        let worker_stage = Arc::clone(&stage);
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::clone(&self.repaint);
        let worker_label = source_label;

        std::thread::spawn(move || {
            let set_stage = |next: MapImportStage| {
                worker_stage.store(next as u8, std::sync::atomic::Ordering::Relaxed);
                (repaint)();
            };
            let outcome = (|| {
                let raw_bytes = match source {
                    MapImportSource::Path(path) => {
                        std::fs::read(&path).map_err(|err| format!("Map read error: {err}"))?
                    }
                    MapImportSource::Bytes(bytes) => bytes,
                };
                let prepared_with_img =
                    prepare_map_image_with_decoded_progress(&raw_bytes, |prep_stage| {
                        let mapped = match prep_stage {
                            MapPrepareStage::Decoding => MapImportStage::Decoding,
                            MapPrepareStage::Resizing => MapImportStage::Resizing,
                            MapPrepareStage::Encoding => MapImportStage::Encoding,
                        };
                        set_stage(mapped);
                    })
                    .map_err(|err| format!("Map import error: {err}"))?;
                set_stage(MapImportStage::BuildingPreview);
                let hash = prepared_with_img.prepared.hash.clone();
                let (decoded_map, decoded_thumb) = canvas::decoded_map_and_thumbnail_from_image(
                    &hash,
                    prepared_with_img.image,
                );
                Ok(ReadyMapImport {
                    prepared: prepared_with_img.prepared,
                    decoded_map,
                    decoded_thumb,
                })
            })();
            let _ = tx.send(MapImportMessage {
                gen,
                source_label: worker_label,
                target,
                outcome,
            });
            (repaint)();
        });

        self.pending_map_import = Some(PendingMapImport {
            gen,
            display_name,
            map_kind,
            replace_scene_id,
            stage,
            rx,
        });
    }

    fn apply_map_import_message(&mut self, msg: MapImportMessage) {
        if msg.gen != self.map_import_gen || self.is_remote_player {
            return;
        }
        let ready = match msg.outcome {
            Ok(item) => item,
            Err(err) => {
                self.map_import_error = Some(err.clone());
                self.status_message = err;
                return;
            }
        };
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        if let Err(err) = store.store_asset(&ready.prepared) {
            let err_msg = format!("Asset storage error: {err}");
            self.map_import_error = Some(err_msg.clone());
            self.status_message = err_msg;
            return;
        }

        match msg.target {
            MapImportTarget::ReplaceActiveScene { scene_id } => {
                let Some(scene) = snap.scenes.iter_mut().find(|s| s.id == scene_id) else {
                    return;
                };
                scene.map_asset_hash = Some(ready.prepared.hash.clone());
                scene.camera_center_x = None;
                scene.camera_center_y = None;
                scene.camera_zoom = None;
                if let Err(err) = store.update_scene(scene) {
                    let err_msg = format!("Scene update error: {err}");
                    self.map_import_error = Some(err_msg.clone());
                    self.status_message = err_msg;
                    return;
                }
                if snap.active_scene_id == Some(scene_id) {
                    self.stage_ready_map_textures(
                        ready.prepared.width,
                        ready.prepared.height,
                        ready.decoded_map,
                        ready.decoded_thumb,
                    );
                } else {
                    self.failed_thumbnail_hashes
                        .remove(&ready.decoded_thumb.hash);
                    self.ready_decoded_thumbnails
                        .retain(|t| t.hash != ready.decoded_thumb.hash);
                    self.ready_decoded_thumbnails.push(ready.decoded_thumb);
                }
                self.map_import_error = None;
                self.status_message = format!(
                    "Loaded map {} ({}x{})",
                    msg.source_label, ready.prepared.width, ready.prepared.height
                );
                self.sync_active_scene_to_net();
            }
            MapImportTarget::AddScene {
                map_kind,
                custom_name,
            } => {
                let map_name = Self::resolve_map_import_name(
                    custom_name.as_deref(),
                    &msg.source_label,
                    map_kind,
                    snap.scenes.len() + 1,
                );

                match store.create_scene(&map_name, map_kind, Some(ready.prepared.hash.clone())) {
                    Ok(scene) => {
                        let scene_id = scene.id;
                        let scene_name = scene.name.clone();
                        snap.scenes.push(scene);
                        snap.active_scene_id = Some(scene_id);
                        self.canvas.selected_token_id = None;
                        self.canvas.clear_ruler();
                        self.stage_ready_map_textures(
                            ready.prepared.width,
                            ready.prepared.height,
                            ready.decoded_map,
                            ready.decoded_thumb,
                        );
                        self.new_map_name_input.clear();
                        self.map_path_input.clear();
                        self.map_import_error = None;
                        self.status_message = format!(
                            "Added {} '{}' ({}x{})",
                            map_kind.label(),
                            scene_name,
                            ready.prepared.width,
                            ready.prepared.height
                        );
                        self.sync_active_scene_to_net();
                    }
                    Err(err) => {
                        let err_msg = format!("Add map error: {err}");
                        self.map_import_error = Some(err_msg.clone());
                        self.status_message = err_msg;
                    }
                }
            }
        }
    }

    fn restore_active_scene_camera(&mut self) {
        let scene_cam = self.snapshot.as_ref().and_then(|snap| {
            snap.active_scene().map(|scene| {
                let saved = match (scene.camera_center_x, scene.camera_center_y, scene.camera_zoom) {
                    (Some(x), Some(y), Some(z))
                        if x.is_finite() && y.is_finite() && z.is_finite() =>
                    {
                        Some((x, y, z.clamp(0.15, 6.0)))
                    }
                    _ => None,
                };
                (scene.id, scene.map_asset_hash.clone(), saved)
            })
        });
        if let Some((scene_id, map_hash, saved)) = scene_cam {
            if let Some((cx, cy, zoom)) = saved {
                self.canvas.camera.center = egui::vec2(cx, cy);
                self.canvas.camera.zoom = zoom;
                self.pending_camera_center_scene_id = None;
            } else {
                let dims = self.ready_decoded_map.as_ref().map(|d| d.size).or_else(|| {
                    scene_image_dimensions(self.store.as_ref(), &self.canvas, map_hash.as_deref())
                });
                self.canvas.camera.reset(dims);
                self.pending_camera_center_scene_id = if dims.is_none() && map_hash.is_some() {
                    Some(scene_id)
                } else {
                    None
                };
            }
            self.last_synced_camera = Some((
                scene_id,
                self.canvas.camera.center,
                self.canvas.camera.zoom,
            ));
        } else {
            self.last_synced_camera = None;
            self.pending_camera_center_scene_id = None;
        }
        self.camera_dirty_since = None;
    }

    fn sync_active_camera_persistence(&mut self, ctx: &egui::Context) {
        if self.is_remote_player {
            self.camera_dirty_since = None;
            return;
        }
        let cam = self.canvas.camera;
        if !cam.center.x.is_finite() || !cam.center.y.is_finite() || !cam.zoom.is_finite() {
            return;
        }
        let zoom = cam.zoom.clamp(0.15, 6.0);
        let Some(snap) = self.snapshot.as_mut() else {
            return;
        };
        let Some(scene) = snap.active_scene_mut() else {
            return;
        };
        let changed = self.last_synced_camera.is_none_or(|(sid, c, z)| {
            sid != scene.id
                || (c.x - cam.center.x).abs() > 1e-3
                || (c.y - cam.center.y).abs() > 1e-3
                || (z - zoom).abs() > 1e-4
        });
        let (now, pointer_down) = ctx.input(|i| (i.time, i.pointer.any_down()));
        if changed {
            scene.camera_center_x = Some(cam.center.x);
            scene.camera_center_y = Some(cam.center.y);
            scene.camera_zoom = Some(zoom);
            self.last_synced_camera = Some((scene.id, cam.center, zoom));
            self.camera_dirty_since.get_or_insert(now);
        }
        if self
            .camera_dirty_since
            .is_some_and(|since| !pointer_down && (now - since) >= 0.35)
        {
            self.flush_active_scene_camera();
        }
    }

    fn flush_active_scene_camera(&mut self) {
        let was_dirty = self.camera_dirty_since.take().is_some();
        if self.is_remote_player {
            return;
        }
        let cam = self.canvas.camera;
        if !cam.center.x.is_finite() || !cam.center.y.is_finite() || !cam.zoom.is_finite() {
            return;
        }
        let zoom = cam.zoom.clamp(0.15, 6.0);
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        let Some(scene) = snap.active_scene_mut() else {
            return;
        };
        let changed = self.last_synced_camera.is_none_or(|(sid, c, z)| {
            sid != scene.id
                || (c.x - cam.center.x).abs() > 1e-3
                || (c.y - cam.center.y).abs() > 1e-3
                || (z - zoom).abs() > 1e-4
        });
        if !changed && !was_dirty {
            return;
        }
        scene.camera_center_x = Some(cam.center.x);
        scene.camera_center_y = Some(cam.center.y);
        scene.camera_zoom = Some(zoom);
        self.last_synced_camera = Some((scene.id, cam.center, zoom));
        let _ = store.update_scene_camera(scene.id, cam.center.x, cam.center.y, zoom);
        if self.net.is_hosting() {
            self.net
                .send_host(HostCommand::UpdateSnapshot(snap.clone()));
        }
    }

    fn import_map_from_path(&mut self, path: &Path) {
        if self.is_remote_player {
            self.status_message = String::from("Only the GM can modify campaign maps.");
            return;
        }
        let Some(scene_id) = self.snapshot.as_ref().and_then(|s| s.active_scene_id) else {
            self.status_message =
                String::from("Create or open a campaign before importing a map.");
            return;
        };
        self.start_map_import(
            MapImportSource::Path(path.to_path_buf()),
            path.display().to_string(),
            MapImportTarget::ReplaceActiveScene { scene_id },
        );
    }

    fn import_map_bytes(&mut self, bytes: &[u8], source_label: &str) {
        if self.is_remote_player {
            self.status_message = String::from("Only the GM can modify campaign maps.");
            return;
        }
        let Some(scene_id) = self.snapshot.as_ref().and_then(|s| s.active_scene_id) else {
            self.status_message =
                String::from("Create or open a campaign before importing a map.");
            return;
        };
        self.start_map_import(
            MapImportSource::Bytes(bytes.to_vec()),
            source_label.to_string(),
            MapImportTarget::ReplaceActiveScene { scene_id },
        );
    }

    fn add_map_from_path(&mut self, path: &Path, map_kind: MapKind) {
        let custom_name = self.new_map_name_input.clone();
        self.start_map_import(
            MapImportSource::Path(path.to_path_buf()),
            path.display().to_string(),
            MapImportTarget::AddScene {
                map_kind,
                custom_name: Some(custom_name),
            },
        );
    }

    fn add_map_bytes(
        &mut self,
        bytes: &[u8],
        source_label: &str,
        map_kind: MapKind,
        custom_name: Option<&str>,
    ) {
        self.start_map_import(
            MapImportSource::Bytes(bytes.to_vec()),
            source_label.to_string(),
            MapImportTarget::AddScene {
                map_kind,
                custom_name: custom_name.map(str::to_string),
            },
        );
    }

    fn select_active_scene(&mut self, scene_id: i64) {
        if self.is_remote_player {
            return;
        }
        if self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.active_scene_id != Some(scene_id))
        {
            self.flush_active_scene_camera();
        }
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        let Some((scene_name, scene_kind)) = snap
            .scenes
            .iter()
            .find(|s| s.id == scene_id)
            .map(|s| (s.name.clone(), s.map_kind))
        else {
            return;
        };
        if let Err(err) = store.set_active_scene(scene_id) {
            self.status_message = format!("Switch map error: {err}");
            return;
        }
        snap.active_scene_id = Some(scene_id);
        let keep_selected = self.canvas.selected_token_id.is_some_and(|tid| {
            snap.tokens
                .iter()
                .any(|t| t.id == tid && t.scene_id == scene_id)
        });
        if !keep_selected {
            self.canvas.selected_token_id = None;
        }
        self.canvas.clear_ruler();
        self.map_decode_gen += 1;
        self.pending_map_decode = None;
        self.failed_map_hash = None;
        self.restore_active_scene_camera();
        self.status_message = format!("Displayed {} '{}'", scene_kind.label(), scene_name);
        self.sync_active_scene_to_net();
    }

    fn rename_scene(&mut self, scene_id: i64, new_name: &str) {
        if self.is_remote_player {
            return;
        }
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            self.status_message = String::from("Map name must not be blank.");
            return;
        }
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        let Some(scene) = snap.scenes.iter_mut().find(|s| s.id == scene_id) else {
            return;
        };
        if scene.name == trimmed {
            self.map_rename_drafts.remove(&scene_id);
            return;
        }
        let mut updated = scene.clone();
        updated.name = trimmed.to_string();
        if let Err(err) = store.update_scene(&updated) {
            self.status_message = format!("Rename map error: {err}");
            return;
        }
        *scene = updated;
        self.map_rename_drafts.remove(&scene_id);
        self.status_message = format!("Renamed map to '{trimmed}'.");
        if snap.active_scene_id == Some(scene_id) {
            self.sync_active_scene_to_net();
        } else if self.net.is_hosting() {
            self.net
                .send_host(HostCommand::UpdateSnapshot(snap.clone()));
        }
    }

    fn delete_scene(&mut self, scene_id: i64) {
        if self.is_remote_player {
            return;
        }
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        let deleted_name = snap
            .scenes
            .iter()
            .find(|s| s.id == scene_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| String::from("Map"));
        let was_active = snap.active_scene_id == Some(scene_id);
        let next_active_id = match store.delete_scene(scene_id) {
            Ok(id) => id,
            Err(err) => {
                self.status_message = format!("Delete map error: {err}");
                return;
            }
        };
        let removed_token_ids: Vec<i64> = snap
            .tokens
            .iter()
            .filter(|t| t.scene_id == scene_id)
            .map(|t| t.id)
            .collect();
        snap.tokens.retain(|t| t.scene_id != scene_id);
        snap.scenes.retain(|s| s.id != scene_id);
        snap.active_scene_id = Some(next_active_id);
        self.map_rename_drafts.remove(&scene_id);

        if self
            .canvas
            .selected_token_id
            .is_some_and(|tid| removed_token_ids.contains(&tid))
        {
            self.canvas.selected_token_id = None;
        }
        if was_active {
            self.canvas.clear_ruler();
            self.map_decode_gen += 1;
            self.pending_map_decode = None;
            self.failed_map_hash = None;
        }
        self.status_message = format!("Deleted map '{deleted_name}'.");
        if self.net.is_hosting() {
            for token_id in removed_token_ids {
                self.net
                    .send_host(HostCommand::Broadcast(ServerBroadcast::TokenDeleted {
                        token_id,
                    }));
            }
            if was_active {
                self.sync_active_scene_to_net();
            } else {
                self.net
                    .send_host(HostCommand::UpdateSnapshot(snap.clone()));
            }
        }
        if was_active {
            self.restore_active_scene_camera();
        }
    }

    fn queue_missing_map_thumbnails(&mut self, hashes: Vec<String>) {
        if self.is_remote_player {
            return;
        }
        let Some(store_path) = self.store.as_ref().map(|s| s.path().to_path_buf()) else {
            return;
        };
        let mut seen_new = HashSet::new();
        let mut new_hashes = Vec::new();
        for hash in hashes {
            if self.canvas.map_thumbnails.contains_key(&hash)
                || self.failed_thumbnail_hashes.contains(&hash)
                || self
                    .ready_decoded_thumbnails
                    .iter()
                    .any(|t| t.hash == hash)
                || self
                    .pending_map_decode
                    .as_ref()
                    .is_some_and(|p| p.hash == hash)
            {
                continue;
            }
            if seen_new.insert(hash.clone()) {
                new_hashes.push(hash);
            }
        }
        if new_hashes.is_empty() {
            return;
        }
        if let Some(pending) = self.pending_thumbnail_decode.as_ref() {
            if new_hashes
                .iter()
                .all(|h| pending.pending_hashes.contains(h))
            {
                return;
            }
        }

        let mut pending_set = HashSet::new();
        let mut queue_hashes = Vec::new();
        if let Some(existing) = self.pending_thumbnail_decode.take() {
            for hash in existing.pending_hashes {
                if pending_set.insert(hash.clone()) {
                    queue_hashes.push(hash);
                }
            }
        }
        for hash in new_hashes {
            if pending_set.insert(hash.clone()) {
                queue_hashes.push(hash);
            }
        }

        self.thumbnail_decode_gen += 1;
        let gen = self.thumbnail_decode_gen;
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::clone(&self.repaint);
        std::thread::spawn(move || {
            let bg_store = match CampaignStore::open(&store_path) {
                Ok(store) => store,
                Err(err) => {
                    let message = format!("Asset load error: {err}");
                    for hash in queue_hashes {
                        if tx
                            .send(ThumbnailDecodeMessage {
                                gen,
                                hash,
                                outcome: Err(message.clone()),
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                    (repaint)();
                    return;
                }
            };
            for hash in queue_hashes {
                let outcome = match bg_store.load_asset(&hash) {
                    Ok(Some(asset)) => canvas::decode_map_thumbnail(&asset.hash, &asset.data),
                    Ok(None) => Err(String::from("Asset not found")),
                    Err(err) => Err(format!("Asset load error: {err}")),
                };
                if tx
                    .send(ThumbnailDecodeMessage { gen, hash, outcome })
                    .is_err()
                {
                    return;
                }
                (repaint)();
            }
        });
        self.pending_thumbnail_decode = Some(PendingThumbnailDecode {
            pending_hashes: pending_set,
            rx,
        });
    }

    fn poll_thumbnail_decodes(&mut self, ctx: &egui::Context) {
        let Some(mut pending) = self.pending_thumbnail_decode.take() else {
            return;
        };
        let mut disconnected = false;
        loop {
            match pending.rx.try_recv() {
                Ok(msg) => {
                    if msg.gen != self.thumbnail_decode_gen {
                        continue;
                    }
                    pending.pending_hashes.remove(&msg.hash);
                    match msg.outcome {
                        Ok(decoded) => {
                            self.failed_thumbnail_hashes.remove(&decoded.hash);
                            self.canvas.upload_decoded_thumbnail(ctx, decoded);
                        }
                        Err(_) => {
                            self.failed_thumbnail_hashes.insert(msg.hash);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        if !disconnected && !pending.pending_hashes.is_empty() {
            self.pending_thumbnail_decode = Some(pending);
        }
    }

    fn spawn_token(&mut self) {
        if self.is_remote_player {
            return;
        }
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        let Some(scene) = snap.active_scene() else {
            return;
        };

        let raw_x = self.canvas.camera.center.x;
        let raw_y = self.canvas.camera.center.y;
        let (x, y) = if self.canvas.snap_to_grid && scene.map_kind != MapKind::World {
            snap_to_cell_center(
                raw_x,
                raw_y,
                scene.grid_kind,
                scene.grid_size,
                scene.grid_offset_x,
                scene.grid_offset_y,
            )
        } else {
            (raw_x, raw_y)
        };

        let label = if self.new_token_label.trim().is_empty() {
            "Token"
        } else {
            self.new_token_label.trim()
        };

        match store.create_token(scene.id, label, x, y, 1.0, "#3b82f6") {
            Ok(token) => {
                self.canvas.selected_token_id = Some(token.id);
                snap.tokens.push(token.clone());
                self.status_message = format!("Spawned token '{label}'");
                if self.net.is_hosting() {
                    self.net
                        .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                    self.net
                        .send_host(HostCommand::Broadcast(ServerBroadcast::TokenCreated { token }));
                }
            }
            Err(err) => self.status_message = format!("Token error: {err}"),
        }
    }

    fn submit_roll(&mut self) {
        if self.is_remote_player {
            let expr = self.dice_input.trim().to_string();
            if expr.is_empty() {
                self.status_message = String::from("Dice expression must not be empty.");
                return;
            }
            self.net
                .send_client(ClientCommand::SendRequest(ClientRequest::RollDice {
                    expression: expr,
                }));
            return;
        }

        let Some(store) = &self.store else {
            self.status_message = String::from("Create or open a campaign before rolling dice.");
            return;
        };

        let actor = if self.actor_input.trim().is_empty() {
            "GM"
        } else {
            self.actor_input.trim()
        };

        if self.dice_input.trim().is_empty() {
            self.status_message = String::from("Dice expression must not be empty.");
            return;
        }
        match dice::evaluate(&self.dice_input) {
            Ok(outcome) => {
                let summary = outcome.summary();
                match store.append_log("roll", actor, &summary) {
                    Ok(entry) => {
                        if let Some(snap) = &mut self.snapshot {
                            snap.log_entries.push(entry.clone());
                            if self.net.is_hosting() {
                                self.net
                                    .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                                self.net.send_host(HostCommand::Broadcast(
                                    ServerBroadcast::LogAppended { entry },
                                ));
                            }
                        }
                        self.status_message = format!("Rolled {summary}");
                    }
                    Err(err) => self.status_message = format!("Failed to save roll: {err}"),
                }
            }
            Err(err) => self.status_message = format!("Roll error: {err}"),
        }
    }

    fn process_net_events(&mut self) {
        let events = self.net.poll_events();
        for ev in events {
            self.handle_net_event(ev);
        }
    }

    fn handle_net_event(&mut self, ev: NetEvent) {
        match ev {
            NetEvent::HostStarted { ticket } => {
                self.host_ticket = Some(ticket);
                self.status_message = String::from("Hosting P2P lobby — share Lobby ID.");
            }
            NetEvent::HostStopped => {
                self.host_ticket = None;
                self.peers.clear();
                self.status_message = String::from("P2P lobby stopped.");
            }
            NetEvent::PeerListUpdated { peers } => {
                self.peers = peers;
                if !self.is_remote_player {
                    if let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) {
                        let mut changed = false;
                        for peer in self.peers.iter().filter(|p| !p.is_gm) {
                            let nick = peer.nickname.trim();
                            if nick.is_empty() {
                                continue;
                            }
                            let needs_sync = snap.actors.iter().any(|a| {
                                a.owner_peer_id.as_deref() == Some(peer.id.as_str())
                                    && a.owner_name.as_deref() != Some(nick)
                            });
                            if needs_sync {
                                let _ = store.sync_owner_name_for_peer(&peer.id, nick);
                                for actor in &mut snap.actors {
                                    if actor.owner_peer_id.as_deref() == Some(peer.id.as_str())
                                        && actor.owner_name.as_deref() != Some(nick)
                                    {
                                        actor.owner_name = Some(nick.to_string());
                                        changed = true;
                                    }
                                }
                            }
                        }
                        if changed && self.net.is_hosting() {
                            self.net.send_host(HostCommand::UpdateSnapshot(snap.clone()));
                        }
                    }
                }
            }
            NetEvent::RemoteMoveToken {
                token_id, x, y, ..
            } => {
                if self.is_remote_player {
                    return;
                }
                if let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) {
                    let active_scene_id = snap.active_scene().map(|s| s.id);
                    if let Some(token) = snap
                        .tokens
                        .iter_mut()
                        .find(|t| t.id == token_id && Some(t.scene_id) == active_scene_id)
                    {
                        if store.move_token(token_id, x, y).is_ok() {
                            token.x = x;
                            token.y = y;
                            self.net
                                .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                            self.net.send_host(HostCommand::Broadcast(
                                ServerBroadcast::TokenMoved { token_id, x, y },
                            ));
                        }
                    }
                }
            }
            NetEvent::RemoteRollDice {
                nickname,
                expression,
                ..
            } => {
                if self.is_remote_player {
                    return;
                }
                if let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) {
                    match dice::evaluate(&expression) {
                        Ok(outcome) => {
                            let summary = outcome.summary();
                            if let Ok(entry) = store.append_log("roll", &nickname, &summary) {
                                snap.log_entries.push(entry.clone());
                                self.net
                                    .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                                self.net.send_host(HostCommand::Broadcast(
                                    ServerBroadcast::LogAppended { entry },
                                ));
                                self.status_message = format!("{nickname} rolled {summary}");
                            }
                        }
                        Err(err) => {
                            self.status_message = format!("{nickname} invalid roll '{expression}': {err}");
                        }
                    }
                }
            }
            NetEvent::RemoteCreateActor {
                peer_id,
                name,
                sheet_json,
                from_vault,
            } => {
                if self.is_remote_player {
                    return;
                }
                let default_sheet_json = self
                    .active_pack
                    .as_ref()
                    .and_then(|p| serde_json::to_string(&p.default_sheet()).ok())
                    .unwrap_or_else(|| String::from("{}"));
                let clean_sheet_json = if serde_json::from_str::<serde_json::Value>(&sheet_json)
                    .is_ok_and(|v| v.is_object())
                {
                    sanitize_player_sheet_json(
                        self.active_pack.as_ref(),
                        &default_sheet_json,
                        &sheet_json,
                    )
                    .unwrap_or(default_sheet_json)
                } else {
                    default_sheet_json
                };
                if let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) {
                    let owner_name = self
                        .peers
                        .iter()
                        .find(|p| p.id == peer_id)
                        .map(|p| p.nickname.clone());
                    if let Ok(mut actor) = store.create_actor_with_owner(
                        &name,
                        Some(&peer_id),
                        owner_name.as_deref(),
                        &clean_sheet_json,
                    ) {
                        if from_vault {
                            if let Ok(Some(marked)) = store.set_actor_vault_linked(actor.id, true)
                            {
                                actor = marked;
                            }
                        }
                        snap.actors.push(actor.clone());
                        self.net
                            .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                        self.net.send_host(HostCommand::Broadcast(
                            ServerBroadcast::ActorUpserted { actor },
                        ));
                    }
                }
            }
            NetEvent::RemoteSetActorVaultLinked {
                peer_id,
                actor_id,
                linked,
            } => {
                if self.is_remote_player {
                    return;
                }
                let authorized = self.snapshot.as_ref().is_some_and(|snap| {
                    snap.actors.iter().any(|a| {
                        a.id == actor_id && a.owner_peer_id.as_deref() == Some(peer_id.as_str())
                    })
                });
                if authorized {
                    self.set_campaign_actor_vault_linked(actor_id, linked);
                }
            }
            NetEvent::RemoteUpdateActorSheet {
                peer_id,
                actor_id,
                name,
                sheet_json,
            } => {
                if self.is_remote_player {
                    return;
                }
                let updated_req = self.snapshot.as_ref().and_then(|snap| {
                    snap.actors
                        .iter()
                        .find(|a| a.id == actor_id && actor_accessible_to(a, &peer_id))
                        .and_then(|existing| {
                            let clean_sheet = sanitize_player_sheet_json(
                                self.active_pack.as_ref(),
                                &existing.sheet_json,
                                &sheet_json,
                            )?;
                            let mut next = existing.clone();
                            if !name.trim().is_empty() {
                                next.name = name;
                            }
                            next.sheet_json = clean_sheet;
                            Some(next)
                        })
                });
                if let Some(req) = updated_req {
                    self.pending_draft_conflicts.retain(|c| c.actor_id != actor_id);
                    let _ = self.save_and_broadcast_actor_update(&req);
                }
            }
            NetEvent::RemoteSubmitActorDraft {
                peer_id,
                nickname,
                actor_id,
                base_rev,
                base_name,
                base_sheet_json,
                draft_name,
                draft_sheet_json,
            } => {
                if self.is_remote_player {
                    return;
                }
                let existing = self.snapshot.as_ref().and_then(|snap| {
                    snap.actors
                        .iter()
                        .find(|a| {
                            a.id == actor_id && a.owner_peer_id.as_deref() == Some(peer_id.as_str())
                        })
                        .cloned()
                });
                let Some(existing) = existing else {
                    return;
                };
                let Some(clean_draft_sheet) = sanitize_player_sheet_json(
                    self.active_pack.as_ref(),
                    &existing.sheet_json,
                    &draft_sheet_json,
                ) else {
                    return;
                };
                let conflict_free = existing.rev == base_rev
                    || (existing.name == base_name.trim() && existing.sheet_json == base_sheet_json);
                if conflict_free {
                    let mut req = existing.clone();
                    if !draft_name.trim().is_empty() {
                        req.name = draft_name.trim().to_string();
                    }
                    if !nickname.trim().is_empty() {
                        req.owner_name = Some(nickname.trim().to_string());
                    }
                    req.sheet_json = clean_draft_sheet;
                    self.pending_draft_conflicts.retain(|c| c.actor_id != actor_id);
                    if let Some(saved) = self.save_and_broadcast_actor_update(&req) {
                        self.status_message =
                            format!("Synced offline draft for '{}' from {nickname}.", saved.name);
                    }
                } else {
                    self.pending_draft_conflicts.retain(|c| c.actor_id != actor_id);
                    let existing_name = existing.name.clone();
                    self.pending_draft_conflicts.push(PendingDraftConflict {
                        actor_id,
                        peer_id,
                        peer_nickname: nickname.clone(),
                        base_rev,
                        base_name,
                        base_sheet_json,
                        draft_name,
                        draft_sheet_json: clean_draft_sheet,
                        server_rev: existing.rev,
                    });
                    self.status_message = format!(
                        "Draft conflict on '{}' from {nickname} — review in Characters tab.",
                        existing_name
                    );
                }
            }
            NetEvent::RemoteRollActorCheck {
                peer_id,
                actor_id,
                action_label,
                expression,
                challenge_id,
                push_as_contest,
                contest_target_actor_id,
            } => {
                if self.is_remote_player {
                    return;
                }
                let mut queue_changed = false;
                let mut contest_payload = None;
                if let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) {
                    if let Some(actor) = snap
                        .actors
                        .iter()
                        .find(|a| a.id == actor_id && actor_accessible_to(a, &peer_id))
                    {
                        let actor_name = actor.name.clone();
                        let matched_challenge = challenge_id.and_then(|cid| {
                            snap.opposition_queue
                                .iter()
                                .find(|c| {
                                    c.id == cid
                                        && (c.target_actor_id.is_none()
                                            || c.target_actor_id == Some(actor_id))
                                        && c.source_actor_id != Some(actor_id)
                                })
                                .cloned()
                        });
                        let safe_target_hint = contest_target_actor_id.filter(|&tid| {
                            tid != actor_id
                                && snap
                                    .actors
                                    .iter()
                                    .any(|a| a.id == tid && actor_accessible_to(a, &peer_id))
                        });
                        if let Ok(outcome) = dice::evaluate(&expression) {
                            let fallback_target = matched_challenge.as_ref().map(|c| c.target);
                            let content = format!(
                                "[{action_label}] {}",
                                outcome.summary_with_target(fallback_target)
                            );
                            if let Ok(entry) = store.append_log("roll", &actor_name, &content) {
                                snap.log_entries.push(entry.clone());
                                if let Some(ch) = &matched_challenge {
                                    snap.opposition_queue.retain(|c| c.id != ch.id);
                                    queue_changed = true;
                                }
                                self.net
                                    .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                                self.net.send_host(HostCommand::Broadcast(
                                    ServerBroadcast::LogAppended { entry },
                                ));
                                self.status_message = format!("{actor_name} rolled {content}");
                                if push_as_contest {
                                    contest_payload = Some((
                                        actor_name,
                                        outcome,
                                        matched_challenge,
                                        safe_target_hint,
                                    ));
                                }
                            }
                        }
                    }
                }
                if let Some((actor_name, outcome, matched_challenge, safe_target_hint)) =
                    contest_payload
                {
                    if self.push_contest_challenge(
                        actor_id,
                        &actor_name,
                        &outcome,
                        matched_challenge.as_ref(),
                        safe_target_hint,
                    ) {
                        queue_changed = true;
                    }
                }
                if queue_changed {
                    self.broadcast_challenge_queue();
                }
            }
            NetEvent::RemoteUpsertCompendiumSnapshot { snapshot, .. } => {
                if !self.is_remote_player {
                    let _ = self.save_and_broadcast_compendium_snapshot(snapshot);
                }
            }
            NetEvent::ClientConnected {
                snapshot, peers, ..
            } => {
                self.is_remote_player = true;
                self.store = None;
                self.host_ticket = None;
                self.remote_assets.clear();
                self.offline_draft_lobby_id = None;
                self.offline_selected_actor_id = None;
                self.local_vault_view_open = false;
                self.local_vault_creating = false;
                self.local_vault_importing = false;
                self.local_vault_editing = false;
                self.local_vault_search.clear();
                self.vault_import_search.clear();
                self.pending_vault_create_link = None;
                self.pending_vault_pushes.clear();
                let nick = self.user_profiles.active().display_name.clone();
                self.actor_input = nick.clone();
                self.status_message = format!("Joined lobby '{}'", snapshot.metadata.name);
                let local_id = self.local_peer_id();
                let active_profile_id = self.user_profiles.active().id.clone();
                let canonical_id = self
                    .pending_join_id
                    .take()
                    .map(|raw_target| {
                        parse_lobby_target(&raw_target)
                            .map(|t| t.endpoint_id().to_string())
                            .unwrap_or_else(|_| raw_target.trim().to_string())
                    })
                    .or_else(|| self.connected_lobby_id.clone());
                self.connected_lobby_id = canonical_id.clone();
                if let Some(lobby_id) = &canonical_id {
                    let now = current_unix_seconds();
                    if let Err(err) = self.saved_lobbies.upsert(
                        lobby_id.clone(),
                        snapshot.metadata.name.clone(),
                        nick,
                        now,
                    ) {
                        self.status_message = format!("Saved lobby write error: {err}");
                    } else if let Ok(dirty_drafts) = self.saved_lobbies.cache_session_state(
                        lobby_id,
                        &local_id,
                        &snapshot.metadata.system_id,
                        snapshot.system_config.clone(),
                        &snapshot.actors,
                        now,
                    ) {
                        let drafts_to_submit: Vec<_> = dirty_drafts
                            .into_iter()
                            .filter(|d| {
                                self.character_vault
                                    .find_by_link(&active_profile_id, lobby_id, d.actor_id)
                                    .is_none()
                            })
                            .collect();
                        if !drafts_to_submit.is_empty() {
                            let count = drafts_to_submit.len();
                            for draft in drafts_to_submit {
                                self.net.send_client(ClientCommand::SendRequest(
                                    ClientRequest::SubmitActorDraft {
                                        actor_id: draft.actor_id,
                                        base_rev: draft.base_rev,
                                        base_name: draft.base_name,
                                        base_sheet_json: draft.base_sheet_json,
                                        draft_name: draft.draft_name,
                                        draft_sheet_json: draft.draft_sheet_json,
                                        system_id: None,
                                        edition: None,
                                    },
                                ));
                            }
                            self.status_message = format!(
                                "Joined '{}' — submitted {count} offline character draft(s) for sync.",
                                snapshot.metadata.name
                            );
                        }
                    }
                }
                self.launcher_role = Some(LauncherRole::Player);
                self.drawer_tab = DrawerTab::Characters;
                self.dice_log_expanded = false;
                self.load_pack_for_snapshot(&snapshot);
                self.selected_actor_id = snapshot
                    .actors
                    .iter()
                    .find(|a| a.owner_peer_id.as_deref() == Some(local_id.as_str()))
                    .or_else(|| snapshot.actors.first())
                    .map(|a| a.id);
                self.snapshot = Some(*snapshot);
                self.peers = peers;
                self.canvas = CanvasState::default();
                self.reset_session_map_state();
                self.restore_active_scene_camera();
                if let Some(lobby_id) = self.connected_lobby_id.clone() {
                    self.auto_sync_linked_vault_characters_on_connect(&lobby_id);
                }
            }
            NetEvent::ClientBroadcast(msg) => {
                if !self.is_remote_player {
                    return;
                }
                match msg {
                    ServerBroadcast::SceneUpdated { scene, .. } => {
                        let mut should_restore_camera = false;
                        if let Some(snap) = &mut self.snapshot {
                            let active_id = scene.id;
                            let prev_active_id = snap.active_scene_id;
                            let prev_map_hash =
                                snap.active_scene().and_then(|s| s.map_asset_hash.clone());
                            let new_map_hash = scene.map_asset_hash.clone();
                            snap.active_scene_id = Some(active_id);
                            if let Some(existing) =
                                snap.scenes.iter_mut().find(|s| s.id == scene.id)
                            {
                                *existing = scene;
                            } else {
                                snap.scenes.push(scene);
                            }
                            let keep_selected = self.canvas.selected_token_id.is_some_and(|tid| {
                                snap.tokens
                                    .iter()
                                    .any(|t| t.id == tid && t.scene_id == active_id)
                            });
                            if !keep_selected {
                                self.canvas.selected_token_id = None;
                            }
                            should_restore_camera =
                                prev_active_id != Some(active_id) || prev_map_hash != new_map_hash;
                        }
                        if should_restore_camera {
                            self.restore_active_scene_camera();
                        }
                    }
                    ServerBroadcast::TokenCreated { token } => {
                        if let Some(snap) = &mut self.snapshot {
                            if !snap.tokens.iter().any(|t| t.id == token.id) {
                                snap.tokens.push(token);
                            }
                        }
                    }
                    ServerBroadcast::TokenMoved { token_id, x, y } => {
                        if let Some(snap) = &mut self.snapshot {
                            if let Some(token) = snap.tokens.iter_mut().find(|t| t.id == token_id) {
                                token.x = x;
                                token.y = y;
                            }
                        }
                    }
                    ServerBroadcast::TokenUpdated { token } => {
                        if let Some(snap) = &mut self.snapshot {
                            if let Some(existing) =
                                snap.tokens.iter_mut().find(|t| t.id == token.id)
                            {
                                *existing = token;
                            }
                        }
                    }
                    ServerBroadcast::TokenDeleted { token_id } => {
                        if let Some(snap) = &mut self.snapshot {
                            snap.tokens.retain(|t| t.id != token_id);
                        }
                        if self.canvas.selected_token_id == Some(token_id) {
                            self.canvas.selected_token_id = None;
                        }
                    }
                    ServerBroadcast::ActorUpserted { actor } => {
                        if let Some(lobby_id) = self.connected_lobby_id.clone() {
                            let local_id = self.local_peer_id();
                            let now = current_unix_seconds();
                            let _ = self.saved_lobbies.sync_actor_from_host(
                                &lobby_id,
                                &local_id,
                                &actor,
                                now,
                            );
                            let profile_id = self.user_profiles.active().id.clone();
                            let camp_name = self
                                .snapshot
                                .as_ref()
                                .map(|s| s.metadata.name.clone())
                                .unwrap_or_default();
                            let camp_sys = self
                                .snapshot
                                .as_ref()
                                .map(|s| s.metadata.system_id.clone())
                                .unwrap_or_else(|| String::from(DEFAULT_SYSTEM_ID));
                            let camp_ed = self.current_campaign_edition();
                            if actor.owner_peer_id.as_deref() == Some(local_id.as_str()) {
                                if let Some((pending_id, expected_name)) =
                                    &self.pending_vault_create_link
                                {
                                    if actor.name.trim() == expected_name.trim() {
                                        let bind_id = pending_id.clone();
                                        self.pending_vault_create_link = None;
                                        let _ = self.character_vault.bind_link(
                                            &bind_id,
                                            &lobby_id,
                                            &camp_name,
                                            &camp_sys,
                                            camp_ed.as_deref(),
                                            actor.id,
                                            actor.rev,
                                            &actor.name,
                                            &actor.sheet_json,
                                            now,
                                        );
                                    }
                                }
                            }
                            if let Some(pushed_id) =
                                self.pending_vault_pushes.remove(&(lobby_id.clone(), actor.id))
                            {
                                if self
                                    .character_vault
                                    .get(&pushed_id)
                                    .is_some_and(|c| c.profile_id == profile_id)
                                {
                                    let _ = self.character_vault.pull_from_campaign(
                                        &pushed_id,
                                        &lobby_id,
                                        actor.id,
                                        actor.rev,
                                        &actor.name,
                                        &actor.sheet_json,
                                        now,
                                    );
                                }
                            } else if let Some((linked_id, is_clean)) = self
                                .character_vault
                                .find_by_link(&profile_id, &lobby_id, actor.id)
                                .and_then(|local| {
                                    local.link_for(&lobby_id, actor.id).map(|link| {
                                        (local.id.clone(), !local.is_dirty_for_link(link))
                                    })
                                })
                            {
                                if is_clean {
                                    let _ = self.character_vault.pull_from_campaign(
                                        &linked_id,
                                        &lobby_id,
                                        actor.id,
                                        actor.rev,
                                        &actor.name,
                                        &actor.sheet_json,
                                        now,
                                    );
                                }
                            }
                        }
                        if let Some(snap) = &mut self.snapshot {
                            sync_linked_token_labels(snap, &actor);
                            if let Some(existing) =
                                snap.actors.iter_mut().find(|a| a.id == actor.id)
                            {
                                *existing = actor;
                            } else {
                                let new_id = actor.id;
                                snap.actors.push(actor);
                                self.selected_actor_id = Some(new_id);
                            }
                        }
                    }
                    ServerBroadcast::ActorDeleted { actor_id } => {
                        if let Some(lobby_id) = self.connected_lobby_id.clone() {
                            let local_id = self.local_peer_id();
                            let _ = self
                                .saved_lobbies
                                .remove_cached_actor(&lobby_id, &local_id, actor_id);
                        }
                        if let Some(snap) = &mut self.snapshot {
                            snap.actors.retain(|a| a.id != actor_id);
                            for token in &mut snap.tokens {
                                if token.actor_id == Some(actor_id) {
                                    token.actor_id = None;
                                }
                            }
                        }
                        if self.selected_actor_id == Some(actor_id) {
                            self.selected_actor_id = self
                                .snapshot
                                .as_ref()
                                .and_then(|s| s.actors.first().map(|a| a.id));
                        }
                    }
                    ServerBroadcast::ChallengeQueueUpdated { queue } => {
                        if let Some(snap) = &mut self.snapshot {
                            snap.opposition_queue = queue;
                        }
                    }
                    ServerBroadcast::CompendiumSnapshotUpserted { snapshot } => {
                        if let Some(snap) = &mut self.snapshot {
                            upsert_snapshot_in_memory(&mut snap.compendium_snapshots, snapshot);
                        }
                    }
                    ServerBroadcast::CompendiumSnapshotDeleted { snapshot_id } => {
                        if let Some(snap) = &mut self.snapshot {
                            snap.compendium_snapshots.retain(|s| s.id != snapshot_id);
                        }
                    }
                    ServerBroadcast::LogAppended { entry } => {
                        if let Some(snap) = &mut self.snapshot {
                            snap.log_entries.push(entry);
                        }
                    }
                    ServerBroadcast::PeerListUpdated { peers } => {
                        self.peers = peers;
                    }
                    ServerBroadcast::Rejected { reason } => {
                        self.status_message = format!("Rejected by GM: {reason}");
                    }
                    ServerBroadcast::HostClosed => {
                        self.is_remote_player = false;
                        self.connected_lobby_id = None;
                        self.pending_vault_create_link = None;
                        self.pending_vault_pushes.clear();
                        self.snapshot = None;
                        self.active_pack = None;
                        self.gm_sheet.clear();
                        self.selected_actor_id = None;
                        self.peers.clear();
                        self.remote_assets.clear();
                        self.canvas = CanvasState::default();
                        self.status_message = String::from("GM closed the lobby.");
                    }
                }
            }
            NetEvent::AssetReady { hash, bytes } => {
                self.remote_assets.insert(
                    hash.clone(),
                    AssetRecord {
                        hash,
                        mime: String::from("application/octet-stream"),
                        width: 0,
                        height: 0,
                        data: bytes,
                    },
                );
            }
            NetEvent::Disconnected { reason } => {
                self.pending_join_id = None;
                self.pending_vault_create_link = None;
                self.pending_vault_pushes.clear();
                self.status_message = reason;
                if self.is_remote_player {
                    self.is_remote_player = false;
                    self.connected_lobby_id = None;
                    self.snapshot = None;
                    self.peers.clear();
                    self.remote_assets.clear();
                    self.canvas = CanvasState::default();
                }
            }
            NetEvent::Error(err) => {
                self.pending_join_id = None;
                self.status_message = err;
            }
        }
    }

    fn complete_pending_camera_center(&mut self, decoded_size: [u32; 2]) {
        let active_id = self.snapshot.as_ref().and_then(|s| s.active_scene_id);
        if self.pending_camera_center_scene_id.is_some()
            && self.pending_camera_center_scene_id == active_id
        {
            self.pending_camera_center_scene_id = None;
            if self.canvas.camera.center == egui::Vec2::ZERO
                && (self.canvas.camera.zoom - 1.0).abs() < 1e-4
            {
                self.canvas.camera.reset(Some(decoded_size));
                if let Some(scene_id) = active_id {
                    self.last_synced_camera = Some((
                        scene_id,
                        self.canvas.camera.center,
                        self.canvas.camera.zoom,
                    ));
                }
            }
        }
    }

    fn sync_active_map_texture(&mut self, ctx: &egui::Context) {
        if let Some(pending) = self.pending_map_decode.as_ref() {
            match pending.rx.try_recv() {
                Ok(msg) => {
                    self.pending_map_decode = None;
                    let expected_hash = self
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.active_scene())
                        .and_then(|sc| sc.map_asset_hash.as_deref());
                    if msg.gen == self.map_decode_gen && expected_hash == Some(msg.hash.as_str()) {
                        match msg.outcome {
                            Ok(Some((decoded, thumb))) => {
                                let decoded_size = decoded.size;
                                self.failed_map_hash = None;
                                self.failed_thumbnail_hashes.remove(&thumb.hash);
                                self.canvas.upload_decoded_map(ctx, decoded);
                                self.canvas.upload_decoded_thumbnail(ctx, thumb);
                                self.complete_pending_camera_center(decoded_size);
                            }
                            Ok(None) => {
                                self.failed_map_hash = Some(msg.hash);
                            }
                            Err(err) => {
                                self.failed_map_hash = Some(msg.hash);
                                self.status_message = format!("Texture decode error: {err}");
                            }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if pending.gen == self.map_decode_gen {
                        let hash = pending.hash.clone();
                        self.pending_map_decode = None;
                        self.failed_map_hash = Some(hash);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        self.poll_thumbnail_decodes(ctx);

        let Some(snap) = &self.snapshot else {
            self.canvas.map_texture = None;
            self.pending_map_decode = None;
            self.thumbnail_decode_gen += 1;
            self.pending_thumbnail_decode = None;
            self.ready_decoded_map = None;
            self.ready_decoded_thumbnails.clear();
            self.failed_map_hash = None;
            self.failed_thumbnail_hashes.clear();
            return;
        };
        for thumb in self.ready_decoded_thumbnails.drain(..) {
            self.canvas.upload_decoded_thumbnail(ctx, thumb);
        }
        let Some(hash) = snap
            .active_scene()
            .and_then(|s| s.map_asset_hash.as_deref())
        else {
            self.canvas.map_texture = None;
            self.pending_map_decode = None;
            self.ready_decoded_map = None;
            self.failed_map_hash = None;
            return;
        };

        if self
            .ready_decoded_map
            .as_ref()
            .is_some_and(|decoded| decoded.hash == hash)
        {
            if let Some(decoded) = self.ready_decoded_map.take() {
                let decoded_size = decoded.size;
                self.failed_map_hash = None;
                self.canvas.upload_decoded_map(ctx, decoded);
                self.complete_pending_camera_center(decoded_size);
            }
            return;
        }

        if self
            .canvas
            .map_texture
            .as_ref()
            .is_some_and(|cached| cached.hash == hash)
            || self.failed_map_hash.as_deref() == Some(hash)
            || self
                .pending_map_decode
                .as_ref()
                .is_some_and(|p| p.hash == hash)
        {
            return;
        }

        self.failed_map_hash = None;
        if self
            .canvas
            .map_texture
            .as_ref()
            .is_some_and(|cached| cached.hash != hash)
        {
            self.canvas.map_texture = None;
        }
        let hash_owned = hash.to_string();

        if self.is_remote_player {
            let Some(asset) = self.remote_assets.get(hash) else {
                return;
            };
            let bytes = asset.data.clone();
            self.map_decode_gen += 1;
            let gen = self.map_decode_gen;
            let (tx, rx) = std::sync::mpsc::channel();
            let repaint = Arc::clone(&self.repaint);
            let worker_hash = hash_owned.clone();
            std::thread::spawn(move || {
                let outcome =
                    canvas::decode_map_image_and_thumbnail(&worker_hash, &bytes).map(Some);
                let _ = tx.send(MapDecodeMessage {
                    gen,
                    hash: worker_hash,
                    outcome,
                });
                (repaint)();
            });
            self.pending_map_decode = Some(PendingMapDecode {
                gen,
                hash: hash_owned,
                rx,
            });
            return;
        }

        if let Some(store) = &self.store {
            let store_path = store.path().to_path_buf();
            self.map_decode_gen += 1;
            let gen = self.map_decode_gen;
            let (tx, rx) = std::sync::mpsc::channel();
            let repaint = Arc::clone(&self.repaint);
            let worker_hash = hash_owned.clone();
            std::thread::spawn(move || {
                let outcome = match CampaignStore::open(&store_path) {
                    Ok(bg_store) => match bg_store.load_asset(&worker_hash) {
                        Ok(Some(asset)) => {
                            canvas::decode_map_image_and_thumbnail(&worker_hash, &asset.data)
                                .map(Some)
                        }
                        Ok(None) => Ok(None),
                        Err(err) => Err(format!("Asset load error: {err}")),
                    },
                    Err(err) => Err(format!("Asset load error: {err}")),
                };
                let _ = tx.send(MapDecodeMessage {
                    gen,
                    hash: worker_hash,
                    outcome,
                });
                (repaint)();
            });
            self.pending_map_decode = Some(PendingMapDecode {
                gen,
                hash: hash_owned,
                rx,
            });
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        if self.compendium_manager_open {
            let paths: Vec<PathBuf> = dropped.into_iter().filter_map(|f| f.path).collect();
            if !paths.is_empty() {
                self.import_compendium_paths(paths);
            }
            return;
        }
        if self.dndbeyond_modal_open {
            if let Some(file) = dropped.into_iter().next() {
                if let Some(bytes) = file.bytes {
                    self.import_dndbeyond_json_bytes(&bytes, &file.name);
                } else if let Some(path) = file.path {
                    self.import_dndbeyond_json_path(&path);
                }
            }
            return;
        }
        if self.is_remote_player {
            return;
        }
        let Some(file) = dropped.into_iter().next() else {
            return;
        };
        if let Some(bytes) = file.bytes {
            if self.maps_popup_open {
                let custom = self.new_map_name_input.clone();
                self.add_map_bytes(&bytes, &file.name, self.new_map_kind_input, Some(&custom));
            } else {
                self.import_map_bytes(&bytes, &file.name);
            }
        } else if let Some(path) = file.path {
            if self.maps_popup_open {
                self.add_map_from_path(&path, self.new_map_kind_input);
            } else {
                self.import_map_from_path(&path);
            }
        }
    }
}

impl eframe::App for AtelierApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.render_ui(ui);
    }

    fn on_exit(&mut self) {
        self.flush_active_scene_camera();
        self.net.shutdown();
    }
}

impl AtelierApp {
    fn render_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.process_net_events();
        self.poll_async_loads();

        // Apply session teardown before painting the canvas so TextureHandle drops never race wgpu submission.
        if std::mem::take(&mut self.pending_return_to_launcher) {
            if self.is_remote_player {
                self.leave_lobby();
            } else {
                self.close_campaign();
            }
        }

        self.handle_dropped_files(&ctx);
        self.sync_active_map_texture(&ctx);

        if self.snapshot.is_none() {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(theme::BG_CANVAS))
                .show_inside(ui, |ui| {
                    self.render_launcher(ui);
                });
            if self.profile_modal_open && self.launcher_role == Some(LauncherRole::Player) {
                self.render_profile_modal(&ctx);
            }
            if self.local_vault_view_open && self.local_vault_importing {
                self.render_vault_import_modal(&ctx);
            }
            if self.dndbeyond_modal_open && self.local_vault_view_open {
                self.render_dndbeyond_import_modal(&ctx);
            }
            self.render_compendium_modals(&ctx);
            self.render_delete_confirm_modal(&ctx);
            return;
        }

        if self.drawer_open {
            egui::Panel::right("session_panel")
                .default_size(340.0)
                .min_size(280.0)
                .frame(
                    egui::Frame::side_top_panel(&ctx.global_style())
                        .fill(theme::BG_PANEL)
                        .inner_margin(egui::Margin::same(theme::MARGIN_PANEL)),
                )
                .show_inside(ui, |ui| {
                    self.render_side_panel(ui);
                });
        }

        let canvas_rect = egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::BG_CANVAS))
            .show_inside(ui, |ui| {
                let Some(snap) = &mut self.snapshot else {
                    return ui.max_rect();
                };
                let Some(scene) = snap.active_scene().cloned() else {
                    return ui.max_rect();
                };
                let rect = ui.max_rect();
                let actions = self.canvas.show(ui, &scene, &mut snap.tokens);
                for action in actions {
                    match action {
                        CanvasAction::TokenMoved { token_id, x, y } => {
                            if self.is_remote_player {
                                self.net.send_client(ClientCommand::SendRequest(
                                    ClientRequest::MoveToken { token_id, x, y },
                                ));
                            } else if let Some(store) = &self.store {
                                if let Err(err) = store.move_token(token_id, x, y) {
                                    self.status_message = format!("Token move save error: {err}");
                                } else if self.net.is_hosting() {
                                    self.net
                                        .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                                    self.net.send_host(HostCommand::Broadcast(
                                        ServerBroadcast::TokenMoved { token_id, x, y },
                                    ));
                                }
                            }
                        }
                    }
                }
                rect
            })
            .inner;

        self.render_hud_overlays(&ctx, canvas_rect);
        self.sync_active_camera_persistence(&ctx);
        if self.maps_popup_open && !self.is_remote_player {
            self.render_maps_popup(&ctx);
        }
        self.render_compendium_modals(&ctx);
        self.render_delete_confirm_modal(&ctx);
    }

    fn select_launcher_role(&mut self, role: LauncherRole) {
        if self.launcher_role != Some(role) {
            self.local_vault_view_open = false;
            self.local_vault_creating = false;
            self.local_vault_importing = false;
            self.local_vault_editing = false;
            self.local_vault_selected_id = None;
            self.local_vault_search.clear();
            self.vault_import_search.clear();
            self.close_dndbeyond_import_modal();
        }
        self.launcher_role = Some(role);
        if role != LauncherRole::Player {
            self.profile_modal_open = false;
            self.profile_id_popup = None;
            self.saved_lobby_id_popup = None;
            self.offline_draft_lobby_id = None;
            self.offline_selected_actor_id = None;
        }
    }

    fn clear_launcher_role(&mut self) {
        if self.is_joining_lobby() || self.is_loading_campaign() {
            return;
        }
        self.launcher_role = None;
        self.profile_modal_open = false;
        self.profile_id_popup = None;
        self.saved_lobby_id_popup = None;
        self.offline_draft_lobby_id = None;
        self.offline_selected_actor_id = None;
        self.local_vault_view_open = false;
        self.local_vault_creating = false;
        self.local_vault_importing = false;
        self.local_vault_editing = false;
        self.local_vault_search.clear();
        self.vault_import_search.clear();
        self.close_dndbeyond_import_modal();
    }

    fn render_launcher(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail_w = ui.available_width().floor();
                let side_margin = if avail_w >= 1100.0 {
                    48.0
                } else if avail_w >= 640.0 {
                    32.0
                } else {
                    16.0
                };
                let max_w = if self.launcher_role.is_none() {
                    1120.0
                } else {
                    1240.0
                };
                let min_w = avail_w.min(280.0);
                let content_w = (avail_w - side_margin * 2.0).clamp(min_w, max_w).floor();
                let side_pad = ((avail_w - content_w) * 0.5).floor().max(0.0);
                let top_pad = if ui.available_height() < 640.0 {
                    16.0
                } else {
                    32.0
                };
                let default_spacing_x = ui.spacing().item_spacing.x;
                ui.add_space(top_pad);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if side_pad > 0.0 {
                        ui.add_space(side_pad);
                    }
                    ui.allocate_ui_with_layout(
                        egui::vec2(content_w, 0.0),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = default_spacing_x;
                            ui.label(theme::hero_title(icons::SPARKLE, "RPG Atelier"));
                            ui.add_space(4.0);
                            ui.label(theme::muted("Cloudless Peer-to-Peer Virtual Tabletop"));
                            ui.add_space(12.0);

                            theme::show_full_width_subcard(ui, |ui| {
                                ui.add(egui::Label::new(theme::muted(&self.status_message)).wrap());
                            });
                            ui.add_space(16.0);

                            match self.launcher_role {
                                None => self.render_role_selector(ui),
                                Some(LauncherRole::Gm) => {
                                    ui.with_layout(
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            self.render_role_header(ui, "Game Master", None);
                                            ui.add_space(14.0);
                                            self.render_gm_launcher(ui);
                                        },
                                    );
                                }
                                Some(LauncherRole::Player) => {
                                    ui.with_layout(
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            self.render_role_header(
                                                ui,
                                                "Player / Co-GM",
                                                Some("Co-GM permissions and shared prep are planned for a future release."),
                                            );
                                            ui.add_space(14.0);
                                            self.render_player_launcher(ui);
                                        },
                                    );
                                }
                            }

                            ui.add_space(24.0);
                        },
                    );
                });
            });
    }

    fn render_role_selector(&mut self, ui: &mut egui::Ui) {
        ui.label(theme::section_title("Choose Your Role"));
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(theme::muted(
                "Pick whether you are hosting a campaign as Game Master or joining as a Player / Co-GM.",
            ))
            .wrap(),
        );
        ui.add_space(16.0);

        let mut picked: Option<LauncherRole> = None;
        let two_col = ui.available_width() >= 640.0;

        let draw_gm_card = |ui: &mut egui::Ui, picked: &mut Option<LauncherRole>| {
            theme::show_full_width_card(ui, |ui| {
                if two_col {
                    ui.set_min_height(theme::ROLE_CARD_MIN_HEIGHT);
                }
                ui.label(theme::section_icon_title(icons::MAP_TRIFOLD, "Game Master"));
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(theme::muted(
                        "Create or open local SQLite campaigns, prepare battlemaps and tokens, and host cloudless P2P lobbies.",
                    ))
                    .wrap(),
                );
                ui.add_space(16.0);
                if ui
                    .add(theme::primary_button(icons::PLAY, "Continue as GM"))
                    .clicked()
                {
                    *picked = Some(LauncherRole::Gm);
                }
            });
        };

        let draw_player_card = |ui: &mut egui::Ui, picked: &mut Option<LauncherRole>| {
            theme::show_full_width_card(ui, |ui| {
                if two_col {
                    ui.set_min_height(theme::ROLE_CARD_MIN_HEIGHT);
                }
                ui.label(theme::section_icon_title(icons::USERS, "Player / Co-GM"));
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(theme::muted(
                        "Switch between your persistent user profiles and join a Game Master's hosted session.",
                    ))
                    .wrap(),
                );
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(theme::muted(
                        "Co-GM delegation and shared prep permissions are coming in a future update.",
                    ))
                    .wrap(),
                );
                ui.add_space(12.0);
                if ui
                    .add(theme::secondary_accent_button(
                        icons::SIGN_IN,
                        "Continue as Player / Co-GM",
                    ))
                    .clicked()
                {
                    *picked = Some(LauncherRole::Player);
                }
            });
        };

        if two_col {
            ui.columns(2, |cols| {
                draw_gm_card(&mut cols[0], &mut picked);
                draw_player_card(&mut cols[1], &mut picked);
            });
        } else {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                draw_gm_card(ui, &mut picked);
                ui.add_space(12.0);
                draw_player_card(ui, &mut picked);
            });
        }

        if let Some(role) = picked {
            self.select_launcher_role(role);
        }
    }

    fn render_role_header(&mut self, ui: &mut egui::Ui, role_title: &str, subtitle: Option<&str>) {
        let is_joining = self.is_joining_lobby();
        let is_loading = self.is_loading_campaign();
        let role_switch_blocked = is_joining || is_loading;
        let mut go_back = false;
        let mut open_browser = false;
        let mut open_manager = false;

        let draw_change_role = |ui: &mut egui::Ui, go_back: &mut bool| {
            let resp = ui.add_enabled(
                !role_switch_blocked,
                egui::Button::new(theme::icon_text(icons::CARET_LEFT, "Change Role")),
            );
            let resp = if is_loading {
                resp.on_hover_text("Cancel or wait for campaign loading to finish.")
            } else if is_joining {
                resp.on_hover_text("Cancel or wait for the active connection attempt to finish.")
            } else {
                resp.on_hover_text("Return to role selection")
            };
            if resp.clicked() {
                *go_back = true;
            }
        };

        theme::show_full_width_subcard(ui, |ui| {
            if ui.available_width() >= 560.0 {
                ui.horizontal(|ui| {
                    draw_change_role(ui, &mut go_back);
                    ui.separator();
                    ui.strong(format!("Role: {role_title}"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(theme::icon_text(icons::SPARKLE, "Browser"))
                            .on_hover_text("Browse installed compendium packs")
                            .clicked()
                        {
                            open_browser = true;
                        }
                        if ui
                            .button(theme::icon_text(icons::FOLDER_OPEN, "Compendiums"))
                            .on_hover_text("Import, reload, or remove local JSON compendium packs")
                            .clicked()
                        {
                            open_manager = true;
                        }
                    });
                });
                if let Some(note) = subtitle {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(theme::muted(note)).wrap());
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    draw_change_role(ui, &mut go_back);
                    ui.separator();
                    ui.strong(format!("Role: {role_title}"));
                });
                if let Some(note) = subtitle {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(theme::muted(note)).wrap());
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(theme::icon_text(icons::FOLDER_OPEN, "Compendiums"))
                        .on_hover_text("Import, reload, or remove local JSON compendium packs")
                        .clicked()
                    {
                        open_manager = true;
                    }
                    if ui
                        .button(theme::icon_text(icons::SPARKLE, "Browser"))
                        .on_hover_text("Browse installed compendium packs")
                        .clicked()
                    {
                        open_browser = true;
                    }
                });
            }
        });

        if go_back {
            self.clear_launcher_role();
        } else if open_browser {
            self.open_compendium_browser(None);
        } else if open_manager {
            self.open_compendium_manager();
        }
    }

    fn render_gm_workspace_card(&mut self, ui: &mut egui::Ui, is_loading: bool) {
        theme::show_full_width_card(ui, |ui| {
            ui.label(theme::section_icon_title(
                icons::MAP_TRIFOLD,
                "Campaign Workspace",
            ));
            ui.add(
                egui::Label::new(theme::muted(
                    "Create a campaign or open one from Saved Campaigns.",
                ))
                .wrap(),
            );
            ui.add_space(10.0);
            if ui.available_width() >= 380.0 {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.campaign_name_input)
                            .hint_text("Campaign title")
                            .desired_width(ui.available_width()),
                    );
                });
            } else {
                ui.label("Name");
                ui.add(
                    egui::TextEdit::singleline(&mut self.campaign_name_input)
                        .hint_text("Campaign title")
                        .desired_width(ui.available_width()),
                );
            }
            ui.add_space(6.0);
            let prev_system = self.campaign_system_id.clone();
            let selected_label = self
                .campaign_system_id
                .as_deref()
                .and_then(|id| {
                    builtin_systems()
                        .iter()
                        .find(|(k, _)| *k == id)
                        .map(|(_, label)| *label)
                })
                .unwrap_or("Choose a system...");
            if ui.available_width() >= 380.0 {
                ui.horizontal(|ui| {
                    ui.label("System");
                    egui::ComboBox::from_id_salt("gm_campaign_system")
                        .selected_text(selected_label)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for &(id, label) in builtin_systems() {
                                ui.selectable_value(
                                    &mut self.campaign_system_id,
                                    Some(id.to_string()),
                                    label,
                                );
                            }
                        });
                });
            } else {
                ui.label("System");
                egui::ComboBox::from_id_salt("gm_campaign_system")
                    .selected_text(selected_label)
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for &(id, label) in builtin_systems() {
                            ui.selectable_value(
                                &mut self.campaign_system_id,
                                Some(id.to_string()),
                                label,
                            );
                        }
                    });
            }
            if self.campaign_system_id != prev_system
                || (self.campaign_system_id.is_some() && self.campaign_pack_selection.is_empty())
            {
                self.campaign_pack_selection = self
                    .campaign_system_id
                    .as_deref()
                    .and_then(|id| default_pack_selection(id).ok())
                    .unwrap_or_default();
            }
            let mut setup_error: Option<String> = None;
            if let Some(spec) = self
                .campaign_system_id
                .as_deref()
                .and_then(|id| builtin_pack_setup(id).ok().flatten())
            {
                ui.add_space(6.0);
                theme::show_full_width_subcard(ui, |ui| {
                    egui::CollapsingHeader::new(theme::section_title("System Modules"))
                        .id_salt((
                            "system_modules",
                            self.campaign_system_id.as_deref().unwrap_or(""),
                        ))
                        .default_open(false)
                        .show(ui, |ui| {
                            render_pack_setup_ui(ui, &spec, &mut self.campaign_pack_selection);
                        });
                });
                if let Err(err) = validate_pack_selection(&spec, &self.campaign_pack_selection) {
                    let msg = err.to_string();
                    ui.label(
                        egui::RichText::new(&msg)
                            .color(theme::STATUS_DANGER)
                            .small(),
                    );
                    setup_error = Some(msg);
                }
            }
            ui.add_space(10.0);
            let has_system = self.campaign_system_id.is_some();
            let can_create = has_system && setup_error.is_none() && !is_loading;
            let create_resp = ui
                .with_layout(
                    egui::Layout::top_down_justified(egui::Align::Center),
                    |ui| {
                        ui.add_enabled(
                            can_create,
                            theme::primary_button(icons::PLUS, "Create Campaign"),
                        )
                    },
                )
                .inner;
            if !has_system {
                create_resp
                    .on_hover_text("Select a system pack above before creating a campaign.");
            } else if let Some(err) = setup_error {
                create_resp.on_hover_text(err);
            } else if create_resp.clicked() {
                self.create_campaign();
            }
            ui.add_space(8.0);
            egui::CollapsingHeader::new(theme::muted("Custom file path..."))
                .default_open(false)
                .show(ui, |ui| {
                    if ui.available_width() >= 420.0 {
                        theme::action_row(ui, |ui| {
                            if ui
                                .add_enabled(
                                    !is_loading,
                                    egui::Button::new(theme::icon_text(
                                        icons::FOLDER_OPEN,
                                        "Open",
                                    )),
                                )
                                .clicked()
                            {
                                self.open_campaign();
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut self.campaign_path_input)
                                    .hint_text("Leave blank to auto-save")
                                    .font(egui::FontId::monospace(12.0))
                                    .desired_width(ui.available_width()),
                            );
                        });
                    } else {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.campaign_path_input)
                                .hint_text("Leave blank to auto-save")
                                .font(egui::FontId::monospace(12.0))
                                .desired_width(ui.available_width()),
                        );
                        ui.add_space(6.0);
                        if ui
                            .add_enabled(
                                !is_loading,
                                egui::Button::new(theme::icon_text(icons::FOLDER_OPEN, "Open")),
                            )
                            .clicked()
                        {
                            self.open_campaign();
                        }
                    }
                });
        });
    }

    fn render_saved_campaigns_card(&mut self, ui: &mut egui::Ui, is_loading: bool) {
        theme::show_full_width_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::section_icon_title(
                    icons::FOLDER_OPEN,
                    "Saved Campaigns",
                ));
                ui.label(theme::muted(format!(
                    "({} saved)",
                    self.saved_campaigns.list().len()
                )));
            });
            ui.add_space(8.0);

            let mut open_target: Option<SavedCampaign> = None;
            let mut remove_target: Option<(PathBuf, String)> = None;

            for campaign in self.saved_campaigns.list() {
                let exists = campaign.path.is_file();
                let file_label = campaign
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(String::from)
                    .unwrap_or_else(|| campaign.path.display().to_string());
                let full_path = campaign.path.display().to_string();

                theme::show_full_width_subcard(ui, |ui| {
                    let wide_row = ui.available_width() >= 460.0;
                    if wide_row {
                        ui.horizontal(|ui| {
                            ui.strong(&campaign.name);
                            if exists {
                                ui.add(egui::Label::new(theme::mono(&file_label)).truncate())
                                    .on_hover_text(&full_path);
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!("{file_label} (missing)"))
                                            .size(12.0)
                                            .color(theme::STATUS_DANGER),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&full_path);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled(
                                            !is_loading,
                                            theme::danger_button(icons::TRASH, "Remove"),
                                        )
                                        .on_hover_text(
                                            "Remove from list (keeps .sqlite file on disk)",
                                        )
                                        .clicked()
                                    {
                                        remove_target =
                                            Some((campaign.path.clone(), campaign.name.clone()));
                                    }
                                    if ui
                                        .add_enabled(
                                            exists && !is_loading,
                                            theme::primary_button(icons::FOLDER_OPEN, "Open"),
                                        )
                                        .clicked()
                                    {
                                        open_target = Some(campaign.clone());
                                    }
                                },
                            );
                        });
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&campaign.name);
                            if exists {
                                ui.label(theme::mono(&file_label)).on_hover_text(&full_path);
                            } else {
                                ui.label(
                                    egui::RichText::new(format!("{file_label} (missing)"))
                                        .size(12.0)
                                        .color(theme::STATUS_DANGER),
                                )
                                .on_hover_text(&full_path);
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    exists && !is_loading,
                                    theme::primary_button(icons::FOLDER_OPEN, "Open"),
                                )
                                .clicked()
                            {
                                open_target = Some(campaign.clone());
                            }
                            if ui
                                .add_enabled(
                                    !is_loading,
                                    theme::danger_button(icons::TRASH, "Remove"),
                                )
                                .on_hover_text("Remove from list (keeps .sqlite file on disk)")
                                .clicked()
                            {
                                remove_target =
                                    Some((campaign.path.clone(), campaign.name.clone()));
                            }
                        });
                    }
                });
                ui.add_space(4.0);
            }

            if let Some(campaign) = open_target {
                self.open_campaign_at(&campaign.path);
            } else if let Some((path, name)) = remove_target {
                self.pending_delete = Some(PendingDeleteAction::SavedCampaign { path, name });
            }
        });
    }

    fn render_gm_launcher(&mut self, ui: &mut egui::Ui) {
        if self.local_vault_view_open {
            self.render_local_character_vault(ui);
            return;
        }
        let is_loading = self.is_loading_campaign();
        if is_loading {
            theme::show_full_width_subcard(ui, |ui| {
                if ui.available_width() >= 460.0 {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.strong("Opening campaign...");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(theme::danger_button(icons::X, "Cancel"))
                                .on_hover_text("Cancel opening the selected campaign")
                                .clicked()
                            {
                                self.cancel_campaign_load();
                            }
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.strong("Opening campaign...");
                    });
                    ui.add_space(6.0);
                    if ui
                        .add(theme::danger_button(icons::X, "Cancel"))
                        .on_hover_text("Cancel opening the selected campaign")
                        .clicked()
                    {
                        self.cancel_campaign_load();
                    }
                }
            });
            ui.add_space(12.0);
        }

        let gm_vault_count = self
            .character_vault
            .list_for_profile(GM_VAULT_PROFILE_ID)
            .len();
        let has_saved = !self.saved_campaigns.list().is_empty();
        if ui.available_width() >= 960.0 {
            if has_saved {
                ui.columns(2, |cols| {
                    self.render_gm_workspace_card(&mut cols[0], is_loading);
                    cols[0].add_space(16.0);
                    self.render_local_characters_summary_card(&mut cols[0], gm_vault_count, true);
                    self.render_saved_campaigns_card(&mut cols[1], is_loading);
                });
            } else {
                ui.columns(2, |cols| {
                    self.render_gm_workspace_card(&mut cols[0], is_loading);
                    self.render_local_characters_summary_card(&mut cols[1], gm_vault_count, true);
                });
            }
        } else {
            self.render_gm_workspace_card(ui, is_loading);
            ui.add_space(16.0);
            self.render_local_characters_summary_card(ui, gm_vault_count, true);
            if has_saved {
                ui.add_space(16.0);
                self.render_saved_campaigns_card(ui, is_loading);
            }
        }
    }

    fn render_local_characters_summary_card(
        &mut self,
        ui: &mut egui::Ui,
        vault_count: usize,
        is_gm_vault: bool,
    ) {
        let title = if is_gm_vault {
            "GM Character Vault"
        } else {
            "Local Characters"
        };
        let count_text = if is_gm_vault {
            format!("({vault_count} in GM vault)")
        } else {
            format!("({vault_count} in vault)")
        };
        let subtitle = if is_gm_vault {
            "Build NPCs, monsters, and reusable campaign characters in the GM vault, or transfer copies with Player vaults."
        } else {
            "Build standalone offline characters per system and edition, then link them persistently to campaigns."
        };
        let open_tooltip = if is_gm_vault {
            "Create, edit, and organize GM vault characters"
        } else {
            "Create, edit, and organize standalone offline characters"
        };

        theme::show_full_width_card(ui, |ui| {
            let wide_header = ui.available_width() >= 480.0;
            if wide_header {
                ui.horizontal(|ui| {
                    ui.label(theme::section_icon_title(icons::USERS, title));
                    ui.label(theme::muted(&count_text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(theme::primary_button(icons::PLUS, "New Character"))
                            .clicked()
                        {
                            self.local_vault_view_open = true;
                            self.local_vault_creating = true;
                            self.local_vault_importing = false;
                            self.local_vault_editing = false;
                            self.vault_new_name.clear();
                        }
                        if ui
                            .button(theme::icon_text(icons::SLIDERS, "Open Vault"))
                            .on_hover_text(open_tooltip)
                            .clicked()
                        {
                            self.local_vault_view_open = true;
                            self.local_vault_creating = false;
                            self.local_vault_importing = false;
                            self.local_vault_editing = false;
                        }
                    });
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label(theme::section_icon_title(icons::USERS, title));
                    ui.label(theme::muted(&count_text));
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(theme::icon_text(icons::SLIDERS, "Open Vault"))
                        .on_hover_text(open_tooltip)
                        .clicked()
                    {
                        self.local_vault_view_open = true;
                        self.local_vault_creating = false;
                        self.local_vault_importing = false;
                        self.local_vault_editing = false;
                    }
                    if ui
                        .add(theme::primary_button(icons::PLUS, "New Character"))
                        .clicked()
                    {
                        self.local_vault_view_open = true;
                        self.local_vault_creating = true;
                        self.local_vault_importing = false;
                        self.local_vault_editing = false;
                        self.vault_new_name.clear();
                    }
                });
            }
            ui.add_space(4.0);
            ui.add(egui::Label::new(theme::muted(subtitle)).wrap());
        });
    }

    fn render_join_p2p_card(&mut self, ui: &mut egui::Ui, is_joining: bool) {
        theme::show_full_width_card(ui, |ui| {
            ui.label(theme::section_icon_title(
                icons::BROADCAST,
                "Join P2P Session",
            ));
            let active = self.user_profiles.active().clone();
            let active_color = canvas::parse_hex_color(&active.accent_color);
            ui.horizontal(|ui| {
                ui.label(theme::muted("Joining as"));
                ui.label(egui::RichText::new("●").size(11.0).color(active_color));
                ui.strong(&active.display_name);
            });
            ui.add_space(10.0);
            if ui.available_width() >= 380.0 {
                ui.horizontal(|ui| {
                    ui.label("Lobby ID");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ticket_input)
                            .hint_text("Lobby ID or atelier1:...")
                            .font(egui::FontId::monospace(12.0))
                            .desired_width(ui.available_width()),
                    );
                });
            } else {
                ui.label("Lobby ID");
                ui.add(
                    egui::TextEdit::singleline(&mut self.ticket_input)
                        .hint_text("Lobby ID or atelier1:...")
                        .font(egui::FontId::monospace(12.0))
                        .desired_width(ui.available_width()),
                );
            }
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                let join_label = if is_joining {
                    "Connecting..."
                } else {
                    "Join Lobby"
                };
                if ui
                    .add_enabled(
                        !is_joining,
                        theme::secondary_accent_button(icons::SIGN_IN, join_label),
                    )
                    .clicked()
                {
                    self.join_lobby();
                }
                if is_joining
                    && ui
                        .add(theme::danger_button(icons::X, "Cancel"))
                        .on_hover_text("Cancel the current connection attempt")
                        .clicked()
                {
                    self.cancel_join();
                }
            });
        });
    }

    fn render_player_launcher(&mut self, ui: &mut egui::Ui) {
        if self.local_vault_view_open {
            self.saved_lobby_id_popup = None;
            self.render_local_character_vault(ui);
            return;
        }
        if let Some(lobby_id) = &self.offline_draft_lobby_id {
            let local_id = self.local_peer_id();
            if !self.saved_lobbies.actors_for_peer(lobby_id, &local_id).is_empty() {
                self.saved_lobby_id_popup = None;
                self.render_offline_draft_editor(ui);
                return;
            }
            self.offline_draft_lobby_id = None;
            self.offline_selected_actor_id = None;
        }

        self.render_active_profile_bar(ui);
        ui.add_space(16.0);

        let profile_id = self.user_profiles.active().id.clone();
        let vault_count = self.character_vault.list_for_profile(&profile_id).len();
        let is_joining = self.is_joining_lobby();
        if ui.available_width() >= 920.0 {
            ui.columns(2, |cols| {
                self.render_local_characters_summary_card(&mut cols[0], vault_count, false);
                self.render_join_p2p_card(&mut cols[1], is_joining);
            });
        } else {
            self.render_local_characters_summary_card(ui, vault_count, false);
            ui.add_space(16.0);
            self.render_join_p2p_card(ui, is_joining);
        }

        if self.saved_lobbies.list().is_empty() {
            self.saved_lobby_id_popup = None;
        } else {
            ui.add_space(16.0);
            theme::show_full_width_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::section_icon_title(icons::USERS, "Saved Lobbies"));
                    ui.label(theme::muted(format!(
                        "({} bookmarked)",
                        self.saved_lobbies.list().len()
                    )));
                });
                ui.add_space(8.0);

                let mut join_target: Option<SavedLobby> = None;
                let mut open_offline_id: Option<String> = None;
                let mut remove_target: Option<(String, String)> = None;
                let mut copy_clicked_id: Option<String> = None;
                let mut id_popup_anchor: Option<(String, egui::Rect, bool)> = None;
                let active_popup_id = self.saved_lobby_id_popup.clone();
                let local_id = self.local_peer_id();
                let lobbies: Vec<SavedLobby> = self.saved_lobbies.list().to_vec();

                let mut draw_lobby_subcard = |ui: &mut egui::Ui, lobby: &SavedLobby| {
                    ui.push_id(&lobby.lobby_id, |ui| {
                        let cached_count = lobby
                            .cached_actors
                            .iter()
                            .filter(|c| c.owner_peer_id == local_id)
                            .count();
                        let has_dirty = lobby
                            .cached_actors
                            .iter()
                            .any(|c| c.owner_peer_id == local_id && c.dirty);

                        theme::show_full_width_subcard(ui, |ui| {
                            let wide_row = ui.available_width() >= 620.0;
                            if wide_row {
                                ui.horizontal(|ui| {
                                    ui.strong(&lobby.campaign_name);
                                    if !lobby.last_nickname.is_empty() {
                                        ui.label(theme::muted(format!(
                                            "as {}",
                                            lobby.last_nickname
                                        )));
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(theme::danger_button(icons::TRASH, "Remove"))
                                                .clicked()
                                            {
                                                remove_target = Some((
                                                    lobby.lobby_id.clone(),
                                                    lobby.campaign_name.clone(),
                                                ));
                                            }
                                            let copy_resp = ui.button(theme::icon_text(
                                                icons::COPY,
                                                "Copy ID",
                                            ));
                                            if copy_resp.clicked() {
                                                copy_clicked_id = Some(lobby.lobby_id.clone());
                                            }
                                            let hovered = copy_resp.hovered();
                                            if hovered
                                                || (id_popup_anchor.is_none()
                                                    && active_popup_id.as_deref()
                                                        == Some(lobby.lobby_id.as_str()))
                                            {
                                                id_popup_anchor = Some((
                                                    lobby.lobby_id.clone(),
                                                    copy_resp.rect,
                                                    hovered,
                                                ));
                                            }
                                            if cached_count > 0 {
                                                let draft_label = if has_dirty {
                                                    "Offline Sheet ●"
                                                } else {
                                                    "Offline Sheet"
                                                };
                                                if ui
                                                    .button(theme::icon_text(
                                                        icons::SLIDERS,
                                                        draft_label,
                                                    ))
                                                    .on_hover_text(
                                                        "Edit owned character sheet(s) offline",
                                                    )
                                                    .clicked()
                                                {
                                                    open_offline_id = Some(lobby.lobby_id.clone());
                                                }
                                            }
                                            if ui
                                                .add_enabled(
                                                    !is_joining,
                                                    theme::secondary_accent_button(
                                                        icons::PLAY,
                                                        "Join",
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                join_target = Some(lobby.clone());
                                            }
                                        },
                                    );
                                });
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    ui.strong(&lobby.campaign_name);
                                    if !lobby.last_nickname.is_empty() {
                                        ui.label(theme::muted(format!(
                                            "as {}",
                                            lobby.last_nickname
                                        )));
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .add_enabled(
                                            !is_joining,
                                            theme::secondary_accent_button(icons::PLAY, "Join"),
                                        )
                                        .clicked()
                                    {
                                        join_target = Some(lobby.clone());
                                    }
                                    if cached_count > 0 {
                                        let draft_label = if has_dirty {
                                            "Offline Sheet ●"
                                        } else {
                                            "Offline Sheet"
                                        };
                                        if ui
                                            .button(theme::icon_text(icons::SLIDERS, draft_label))
                                            .on_hover_text("Edit owned character sheet(s) offline")
                                            .clicked()
                                        {
                                            open_offline_id = Some(lobby.lobby_id.clone());
                                        }
                                    }
                                    let copy_resp =
                                        ui.button(theme::icon_text(icons::COPY, "Copy ID"));
                                    if copy_resp.clicked() {
                                        copy_clicked_id = Some(lobby.lobby_id.clone());
                                    }
                                    let hovered = copy_resp.hovered();
                                    if hovered
                                        || (id_popup_anchor.is_none()
                                            && active_popup_id.as_deref()
                                                == Some(lobby.lobby_id.as_str()))
                                    {
                                        id_popup_anchor = Some((
                                            lobby.lobby_id.clone(),
                                            copy_resp.rect,
                                            hovered,
                                        ));
                                    }
                                    if ui
                                        .add(theme::danger_button(icons::TRASH, "Remove"))
                                        .clicked()
                                    {
                                        remove_target = Some((
                                            lobby.lobby_id.clone(),
                                            lobby.campaign_name.clone(),
                                        ));
                                    }
                                });
                            }
                        });
                    });
                };

                if ui.available_width() >= 920.0 && lobbies.len() >= 2 {
                    for pair in lobbies.chunks(2) {
                        ui.columns(2, |cols| {
                            draw_lobby_subcard(&mut cols[0], &pair[0]);
                            if let Some(second) = pair.get(1) {
                                draw_lobby_subcard(&mut cols[1], second);
                            }
                        });
                        ui.add_space(4.0);
                    }
                } else {
                    for lobby in &lobbies {
                        draw_lobby_subcard(ui, lobby);
                        ui.add_space(4.0);
                    }
                }

                if let Some(lobby_id) = copy_clicked_id {
                    ui.ctx().copy_text(lobby_id);
                    self.status_message = String::from("Lobby ID copied.");
                }
                if self.pending_delete.is_none() && !self.profile_modal_open {
                    if let Some((lobby_id, btn_rect, hovered)) = id_popup_anchor {
                        if hovered {
                            self.saved_lobby_id_popup = Some(lobby_id.clone());
                        }
                        if self.saved_lobby_id_popup.as_deref() == Some(lobby_id.as_str()) {
                            let keep_open = render_copy_id_popup(
                                ui.ctx(),
                                "saved_lobby_id_hover_popup",
                                ui.ctx().content_rect(),
                                btn_rect,
                                hovered,
                                "Lobby ID (select & copy manually)",
                                &lobby_id,
                            );
                            if !keep_open {
                                self.saved_lobby_id_popup = None;
                            }
                        }
                    } else {
                        self.saved_lobby_id_popup = None;
                    }
                } else {
                    self.saved_lobby_id_popup = None;
                }

                if let Some(lobby) = join_target {
                    self.join_saved_lobby(&lobby);
                } else if let Some(lobby_id) = open_offline_id {
                    if self.offline_draft_lobby_id.as_deref() == Some(lobby_id.as_str()) {
                        self.offline_draft_lobby_id = None;
                        self.offline_selected_actor_id = None;
                    } else {
                        let first_id = self
                            .saved_lobbies
                            .actors_for_peer(&lobby_id, &local_id)
                            .first()
                            .map(|c| c.actor_id);
                        self.offline_draft_lobby_id = Some(lobby_id);
                        self.offline_selected_actor_id = first_id;
                    }
                } else if let Some((lobby_id, name)) = remove_target {
                    self.pending_delete = Some(PendingDeleteAction::SavedLobby { lobby_id, name });
                }
            });
        }
    }

    fn render_offline_draft_editor(&mut self, ui: &mut egui::Ui) {
        let Some(lobby_id) = self.offline_draft_lobby_id.clone() else {
            return;
        };
        let Some(lobby) = self
            .saved_lobbies
            .list()
            .iter()
            .find(|l| l.lobby_id == lobby_id)
            .cloned()
        else {
            self.offline_draft_lobby_id = None;
            return;
        };
        let local_id = self.local_peer_id();
        let cached = self.saved_lobbies.actors_for_peer(&lobby_id, &local_id);
        if cached.is_empty() {
            self.offline_draft_lobby_id = None;
            self.offline_selected_actor_id = None;
            return;
        }
        let selected_id = self
            .offline_selected_actor_id
            .filter(|id| cached.iter().any(|c| c.actor_id == *id))
            .unwrap_or(cached[0].actor_id);
        self.offline_selected_actor_id = Some(selected_id);
        let Some(mut actor) = cached.iter().find(|c| c.actor_id == selected_id).cloned() else {
            return;
        };
        let system_id = if lobby.system_id.is_empty() {
            DEFAULT_SYSTEM_ID
        } else {
            lobby.system_id.as_str()
        };
        let (pack_opt, _) = compile_pack_for_campaign(system_id, lobby.system_config.as_ref());

        let mut close_editor = false;
        let mut discard_clicked = false;
        let mut changed = false;

        theme::show_full_width_card(ui, |ui| {
            let draw_status_and_discard = |ui: &mut egui::Ui, discard_clicked: &mut bool| {
                if actor.dirty && ui.button("Discard Draft").clicked() {
                    *discard_clicked = true;
                }
                if actor.dirty {
                    ui.label(
                        egui::RichText::new("Unsynced Draft")
                            .size(11.0)
                            .color(theme::ACCENT_BRASS)
                            .strong(),
                    );
                } else {
                    ui.label(theme::muted(format!("Base rev {}", actor.base_rev)));
                }
            };

            if ui.available_width() >= 560.0 {
                ui.horizontal(|ui| {
                    if ui
                        .button(theme::icon_text(icons::CARET_LEFT, "Back"))
                        .on_hover_text("Return to Player menu")
                        .clicked()
                    {
                        close_editor = true;
                    }
                    ui.separator();
                    ui.label(theme::section_icon_title(
                        icons::SLIDERS,
                        &format!("Offline Character Sheets — {}", lobby.campaign_name),
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        draw_status_and_discard(ui, &mut discard_clicked);
                    });
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(theme::icon_text(icons::CARET_LEFT, "Back"))
                        .on_hover_text("Return to Player menu")
                        .clicked()
                    {
                        close_editor = true;
                    }
                    ui.separator();
                    ui.label(theme::section_icon_title(
                        icons::SLIDERS,
                        &format!("Offline Character Sheets — {}", lobby.campaign_name),
                    ));
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    draw_status_and_discard(ui, &mut discard_clicked);
                });
            }
            ui.add_space(8.0);

            let selected_label = if actor.dirty {
                format!("{} ●", actor.draft_name)
            } else {
                actor.draft_name.clone()
            };
            ui.horizontal(|ui| {
                ui.label(theme::muted("Character"));
                egui::ComboBox::from_id_salt(("offline_character_selector", &lobby_id))
                    .selected_text(selected_label)
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for c in &cached {
                            let item_label = if c.dirty {
                                format!("{} ●", c.draft_name)
                            } else {
                                c.draft_name.clone()
                            };
                            if ui
                                .selectable_label(c.actor_id == selected_id, item_label)
                                .clicked()
                            {
                                self.offline_selected_actor_id = Some(c.actor_id);
                            }
                        }
                    });
            });
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label(theme::muted("Name"));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut actor.draft_name)
                            .desired_width(ui.available_width()),
                    )
                    .changed()
                {
                    changed = true;
                }
            });

            let mut pending_trait_remove = None;
            if let Some(pack) = &pack_opt {
                let mut sheet = pack.parse_sheet(&actor.draft_sheet_json);
                render_pack_sections(
                    ui,
                    "offline",
                    actor.actor_id,
                    pack,
                    &mut sheet,
                    true,
                    &mut changed,
                    &mut pending_trait_remove,
                );
                if changed {
                    if let Ok(json) = serde_json::to_string(&sheet) {
                        actor.draft_sheet_json = json;
                    }
                }
            }
            if let Some((field_id, index, item_label)) = pending_trait_remove {
                self.pending_delete = Some(PendingDeleteAction::TraitListItem {
                    target: TraitRemoveTarget::OfflineActor {
                        lobby_id: lobby_id.clone(),
                        actor_id: actor.actor_id,
                    },
                    field_id,
                    index,
                    item_label,
                });
            }
        });

        if close_editor {
            self.offline_draft_lobby_id = None;
            self.offline_selected_actor_id = None;
        } else if discard_clicked {
            match self.saved_lobbies.discard_actor_draft(
                &lobby_id,
                &local_id,
                actor.actor_id,
                current_unix_seconds(),
            ) {
                Ok(_) => {
                    self.status_message =
                        format!("Discarded offline draft for '{}'.", actor.base_name);
                }
                Err(err) => {
                    self.status_message = format!("Discard draft error: {err}");
                }
            }
        } else if changed {
            if let Err(err) = self.saved_lobbies.update_actor_draft(
                &lobby_id,
                &local_id,
                actor.actor_id,
                &actor.draft_name,
                &actor.draft_sheet_json,
                current_unix_seconds(),
            ) {
                self.status_message = format!("Offline draft save error: {err}");
            } else {
                self.status_message = format!("Saved offline draft for '{}'.", actor.draft_name);
            }
        }
    }

    fn render_local_character_vault(&mut self, ui: &mut egui::Ui) {
        enum VaultAction {
            Close,
            Create,
            Duplicate(String),
            ExportToOtherVault {
                id: String,
                target_profile_id: String,
                target_label: String,
            },
            Delete { id: String, name: String },
            UpdateSheet {
                id: String,
                name: String,
                sheet_json: String,
            },
            RemoveSnapshot {
                id: String,
                snapshot_id: String,
                name: String,
            },
            RemoveTraitItem {
                id: String,
                field_id: String,
                index: usize,
                item_label: String,
            },
            Unlink {
                id: String,
                lobby_id: String,
                actor_id: i64,
            },
            OpenDndBeyondImport,
        }

        let is_gm_vault = self.launcher_role == Some(LauncherRole::Gm);
        let active_profile = self.user_profiles.active().clone();
        let profiles: Vec<UserProfile> = self.user_profiles.list().to_vec();
        let current_profile_id = if is_gm_vault {
            String::from(GM_VAULT_PROFILE_ID)
        } else {
            active_profile.id.clone()
        };
        let selected_transfer_profile = self
            .vault_transfer_profile_id
            .as_deref()
            .and_then(|id| profiles.iter().find(|p| p.id == id))
            .unwrap_or(&active_profile)
            .clone();
        if self.vault_transfer_profile_id.as_deref() != Some(selected_transfer_profile.id.as_str())
        {
            self.vault_transfer_profile_id = Some(selected_transfer_profile.id.clone());
        }

        let chars: Vec<LocalCharacter> = self
            .character_vault
            .list_for_profile(&current_profile_id)
            .into_iter()
            .cloned()
            .collect();

        let system_tabs = collect_compendium_system_tabs(
            chars.iter().map(|c| c.system_id.as_str()),
        );
        if !self.local_vault_system_filter.is_empty()
            && !system_tabs
                .iter()
                .any(|(id, _)| id.eq_ignore_ascii_case(&self.local_vault_system_filter))
        {
            self.local_vault_system_filter.clear();
        }
        let filtered_chars: Vec<LocalCharacter> = chars
            .iter()
            .filter(|c| {
                self.local_vault_system_filter.is_empty()
                    || c.system_id
                        .eq_ignore_ascii_case(&self.local_vault_system_filter)
            })
            .cloned()
            .collect();

        if let Some(sel) = &self.local_vault_selected_id {
            if !filtered_chars.iter().any(|c| &c.id == sel) {
                self.local_vault_selected_id = filtered_chars.first().map(|c| c.id.clone());
            }
        } else {
            self.local_vault_selected_id = filtered_chars.first().map(|c| c.id.clone());
        }

        let mut action: Option<VaultAction> = None;

        let vault_title = if is_gm_vault {
            "GM Character Vault"
        } else {
            "Local Characters"
        };
        let back_tooltip = if is_gm_vault {
            "Return to GM menu"
        } else {
            "Return to Player menu"
        };
        let import_btn_label = if is_gm_vault {
            "Import from Player Vault"
        } else {
            "Import from GM Vault"
        };

        theme::show_full_width_card(ui, |ui| {
            let draw_new_character = |ui: &mut egui::Ui, creating: &mut bool, importing: &mut bool, sys_id: &mut Option<String>, pack_sel: &mut PackSelection| {
                if ui
                    .add(theme::primary_button(icons::PLUS, "New Character"))
                    .clicked()
                {
                    *creating = !*creating;
                    if *creating {
                        *importing = false;
                        if !self.local_vault_system_filter.is_empty() {
                            *sys_id = Some(self.local_vault_system_filter.clone());
                            *pack_sel = default_pack_selection(&self.local_vault_system_filter)
                                .unwrap_or_default();
                        }
                    }
                }
            };
            let draw_ddb_import = |ui: &mut egui::Ui, action: &mut Option<VaultAction>| {
                if ui
                    .add(theme::secondary_accent_button(
                        icons::DOWNLOAD,
                        "Import from D&D Beyond",
                    ))
                    .on_hover_text(
                        "Import a public D&D Beyond character URL/ID or local .json export",
                    )
                    .clicked()
                {
                    *action = Some(VaultAction::OpenDndBeyondImport);
                }
            };
            let draw_import_toggle =
                |ui: &mut egui::Ui, importing: &mut bool, creating: &mut bool, search: &mut String| {
                    if ui
                        .add(theme::secondary_accent_button(
                            icons::FOLDER_OPEN,
                            import_btn_label,
                        ))
                        .on_hover_text("Copy a character from the other vault into this vault")
                        .clicked()
                    {
                        *importing = !*importing;
                        if *importing {
                            *creating = false;
                            search.clear();
                        }
                    }
                };
            if ui.available_width() >= 780.0 {
                ui.horizontal(|ui| {
                    if ui
                        .button(theme::icon_text(icons::CARET_LEFT, "Back"))
                        .on_hover_text(back_tooltip)
                        .clicked()
                    {
                        action = Some(VaultAction::Close);
                    }
                    ui.separator();
                    ui.label(theme::section_icon_title(icons::USERS, vault_title));
                    if !is_gm_vault {
                        ui.label(theme::muted(format!("({})", active_profile.display_name)));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        draw_new_character(
                            ui,
                            &mut self.local_vault_creating,
                            &mut self.local_vault_importing,
                            &mut self.vault_new_system_id,
                            &mut self.vault_new_pack_selection,
                        );
                        draw_ddb_import(ui, &mut action);
                        draw_import_toggle(
                            ui,
                            &mut self.local_vault_importing,
                            &mut self.local_vault_creating,
                            &mut self.vault_import_search,
                        );
                    });
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(theme::icon_text(icons::CARET_LEFT, "Back"))
                        .on_hover_text(back_tooltip)
                        .clicked()
                    {
                        action = Some(VaultAction::Close);
                    }
                    ui.separator();
                    ui.label(theme::section_icon_title(icons::USERS, vault_title));
                    if !is_gm_vault {
                        ui.label(theme::muted(format!("({})", active_profile.display_name)));
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    draw_new_character(
                        ui,
                        &mut self.local_vault_creating,
                        &mut self.local_vault_importing,
                        &mut self.vault_new_system_id,
                        &mut self.vault_new_pack_selection,
                    );
                    draw_ddb_import(ui, &mut action);
                    draw_import_toggle(
                        ui,
                        &mut self.local_vault_importing,
                        &mut self.local_vault_creating,
                        &mut self.vault_import_search,
                    );
                });
            }
            if !chars.is_empty() {
                ui.add_space(8.0);
                egui::ScrollArea::horizontal()
                    .id_salt("local_vault_system_tabs")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let prev_filter = self.local_vault_system_filter.clone();
                            ui.selectable_value(
                                &mut self.local_vault_system_filter,
                                String::new(),
                                format!("All ({})", chars.len()),
                            );
                            for (sys_id, sys_label) in &system_tabs {
                                let count = chars
                                    .iter()
                                    .filter(|c| c.system_id.eq_ignore_ascii_case(sys_id))
                                    .count();
                                let tab_label = if count > 0 {
                                    format!("{sys_label} ({count})")
                                } else {
                                    sys_label.clone()
                                };
                                ui.selectable_value(
                                    &mut self.local_vault_system_filter,
                                    sys_id.clone(),
                                    tab_label,
                                );
                            }
                            if self.local_vault_system_filter != prev_filter {
                                self.local_vault_editing = false;
                                self.local_vault_selected_id = chars
                                    .iter()
                                    .find(|c| {
                                        self.local_vault_system_filter.is_empty()
                                            || c.system_id
                                                .eq_ignore_ascii_case(&self.local_vault_system_filter)
                                    })
                                    .map(|c| c.id.clone());
                            }
                        });
                    });
            }
        });

        if self.local_vault_creating {
            ui.add_space(12.0);
            theme::show_full_width_card(ui, |ui| {
                ui.label(theme::section_icon_title(icons::PLUS, "Create Local Character"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.vault_new_name)
                            .hint_text("Character name")
                            .desired_width(ui.available_width()),
                    );
                });
                ui.add_space(6.0);
                if self.vault_new_system_id.is_none() {
                    self.vault_new_system_id = Some(String::from(DEFAULT_SYSTEM_ID));
                }
                let prev_sys = self.vault_new_system_id.clone();
                ui.horizontal(|ui| {
                    ui.label("System");
                    let selected_label = self
                        .vault_new_system_id
                        .as_deref()
                        .and_then(|id| {
                            builtin_systems()
                                .iter()
                                .find(|(k, _)| *k == id)
                                .map(|(_, label)| *label)
                        })
                        .unwrap_or("Choose a system...");
                    egui::ComboBox::from_id_salt("vault_new_system")
                        .selected_text(selected_label)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for &(id, label) in builtin_systems() {
                                ui.selectable_value(
                                    &mut self.vault_new_system_id,
                                    Some(id.to_string()),
                                    label,
                                );
                            }
                        });
                });
                if self.vault_new_system_id != prev_sys
                    || (self.vault_new_system_id.is_some()
                        && self.vault_new_pack_selection.is_empty())
                {
                    self.vault_new_pack_selection = self
                        .vault_new_system_id
                        .as_deref()
                        .and_then(|id| default_pack_selection(id).ok())
                        .unwrap_or_default();
                }

                let mut setup_error: Option<String> = None;
                if let Some(spec) = self
                    .vault_new_system_id
                    .as_deref()
                    .and_then(|id| builtin_pack_setup(id).ok().flatten())
                {
                    ui.add_space(6.0);
                    theme::show_full_width_subcard(ui, |ui| {
                        ui.label(theme::section_title("System Preset & Modules"));
                        ui.add_space(4.0);
                        render_pack_setup_ui(ui, &spec, &mut self.vault_new_pack_selection);
                    });
                    if let Err(err) =
                        validate_pack_selection(&spec, &self.vault_new_pack_selection)
                    {
                        let msg = err.to_string();
                        ui.label(
                            egui::RichText::new(&msg)
                                .color(theme::STATUS_DANGER)
                                .small(),
                        );
                        setup_error = Some(msg);
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let can_create =
                        self.vault_new_system_id.is_some() && setup_error.is_none();
                    if ui
                        .add_enabled(can_create, theme::primary_button(icons::PLUS, "Create"))
                        .clicked()
                    {
                        action = Some(VaultAction::Create);
                    }
                    if ui.button("Cancel").clicked() {
                        self.local_vault_creating = false;
                    }
                });
            });
        }

        ui.add_space(12.0);
        if chars.is_empty() {
            theme::show_full_width_card(ui, |ui| {
                ui.label(theme::muted(if is_gm_vault {
                    "No characters saved in GM Vault yet. Click 'New Character' or 'Import from Player Vault' above."
                } else {
                    "No standalone characters saved for this profile yet. Click 'New Character' above to build one offline."
                }));
            });
        } else if filtered_chars.is_empty() {
            let sys_name = system_display_name(&self.local_vault_system_filter);
            theme::show_full_width_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::muted(format!(
                        "No {sys_name} characters in this profile yet."
                    )));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(theme::secondary_accent_button(
                                icons::PLUS,
                                &format!("New {sys_name} Character"),
                            ))
                            .clicked()
                        {
                            self.local_vault_creating = true;
                            self.local_vault_importing = false;
                            self.vault_new_system_id =
                                Some(self.local_vault_system_filter.clone());
                            self.vault_new_pack_selection =
                                default_pack_selection(&self.local_vault_system_filter)
                                    .unwrap_or_default();
                        }
                    });
                });
            });
        } else if !self.local_vault_editing {
            theme::show_full_width_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::muted("Search"));
                    let clear_reserve = if self.local_vault_search.is_empty() {
                        0.0
                    } else {
                        58.0
                    };
                    ui.add(
                        egui::TextEdit::singleline(&mut self.local_vault_search)
                            .hint_text("Search by name, system, class, race/species, level...")
                            .desired_width((ui.available_width() - clear_reserve).max(120.0)),
                    );
                    if !self.local_vault_search.is_empty()
                        && ui.add(theme::small_button("Clear")).clicked()
                    {
                        self.local_vault_search.clear();
                    }
                });
                ui.add_space(8.0);

                let matching: Vec<(&LocalCharacter, String, String)> = filtered_chars
                    .iter()
                    .filter_map(|c| {
                        let summary = vault_character_summary(c);
                        vault_character_matches_search(c, &summary, &self.local_vault_search)
                            .then(|| (c, vault_character_system_badge(c), summary))
                    })
                    .collect();

                if matching.is_empty() {
                    ui.label(theme::muted("No characters match your search."));
                } else {
                    for (c, sys_badge, summary) in matching {
                        theme::show_full_width_subcard(ui, |ui| {
                            let wide = ui.available_width() >= 520.0;
                            let draw_info = |ui: &mut egui::Ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.strong(&c.name);
                                    ui.label(theme::muted(&sys_badge));
                                });
                                if !summary.is_empty() {
                                    ui.add(egui::Label::new(theme::muted(&summary)).wrap());
                                }
                            };
                            if wide {
                                if summary.is_empty() {
                                    ui.horizontal(|ui| {
                                        ui.strong(&c.name);
                                        ui.label(theme::muted(&sys_badge));
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(theme::danger_button(
                                                        icons::TRASH,
                                                        "Delete",
                                                    ))
                                                    .on_hover_text("Delete character from vault")
                                                    .clicked()
                                                {
                                                    action = Some(VaultAction::Delete {
                                                        id: c.id.clone(),
                                                        name: c.name.clone(),
                                                    });
                                                }
                                                if ui
                                                    .add(theme::primary_button(
                                                        icons::SLIDERS,
                                                        "Edit",
                                                    ))
                                                    .on_hover_text("Edit character sheet")
                                                    .clicked()
                                                {
                                                    self.local_vault_selected_id =
                                                        Some(c.id.clone());
                                                    self.local_vault_editing = true;
                                                    self.local_vault_creating = false;
                                                }
                                            },
                                        );
                                    });
                                } else {
                                    let info_w = (ui.available_width() - 180.0).max(140.0);
                                    let min_row_h = ui.spacing().interact_size.y;
                                    ui.horizontal_top(|ui| {
                                        let info_resp = ui.allocate_ui_with_layout(
                                            egui::vec2(info_w, 0.0),
                                            egui::Layout::top_down(egui::Align::Min),
                                            draw_info,
                                        );
                                        let row_h = info_resp.response.rect.height().max(min_row_h);
                                        ui.allocate_ui_with_layout(
                                            egui::vec2(ui.available_width(), row_h),
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(theme::danger_button(
                                                        icons::TRASH,
                                                        "Delete",
                                                    ))
                                                    .on_hover_text("Delete character from vault")
                                                    .clicked()
                                                {
                                                    action = Some(VaultAction::Delete {
                                                        id: c.id.clone(),
                                                        name: c.name.clone(),
                                                    });
                                                }
                                                if ui
                                                    .add(theme::primary_button(
                                                        icons::SLIDERS,
                                                        "Edit",
                                                    ))
                                                    .on_hover_text("Edit character sheet")
                                                    .clicked()
                                                {
                                                    self.local_vault_selected_id =
                                                        Some(c.id.clone());
                                                    self.local_vault_editing = true;
                                                    self.local_vault_creating = false;
                                                }
                                            },
                                        );
                                    });
                                }
                            } else {
                                draw_info(ui);
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .add(theme::primary_button(icons::SLIDERS, "Edit"))
                                        .on_hover_text("Edit character sheet")
                                        .clicked()
                                    {
                                        self.local_vault_selected_id = Some(c.id.clone());
                                        self.local_vault_editing = true;
                                        self.local_vault_creating = false;
                                    }
                                    if ui
                                        .add(theme::danger_button(icons::TRASH, "Delete"))
                                        .on_hover_text("Delete character from vault")
                                        .clicked()
                                    {
                                        action = Some(VaultAction::Delete {
                                            id: c.id.clone(),
                                            name: c.name.clone(),
                                        });
                                    }
                                });
                            }
                        });
                        ui.add_space(4.0);
                    }
                }
            });
        } else {
            let selected_id = self
                .local_vault_selected_id
                .clone()
                .unwrap_or_else(|| filtered_chars[0].id.clone());
            if let Some(mut selected) = filtered_chars
                .iter()
                .find(|c| c.id == selected_id)
                .cloned()
            {
                theme::show_full_width_card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(theme::icon_text(icons::CARET_LEFT, "Back to List"))
                            .on_hover_text("Return to character list")
                            .clicked()
                        {
                            self.local_vault_editing = false;
                        }
                        ui.separator();
                        if ui
                            .button(theme::icon_text(icons::COPY, "Duplicate"))
                            .clicked()
                        {
                            action = Some(VaultAction::Duplicate(selected.id.clone()));
                        }
                        if is_gm_vault {
                            if profiles.len() > 1 {
                                egui::ComboBox::from_id_salt("vault_export_profile_picker")
                                    .selected_text(&selected_transfer_profile.display_name)
                                    .width(140.0)
                                    .show_ui(ui, |ui| {
                                        for p in &profiles {
                                            ui.selectable_value(
                                                &mut self.vault_transfer_profile_id,
                                                Some(p.id.clone()),
                                                &p.display_name,
                                            );
                                        }
                                    });
                            }
                            if ui
                                .button(theme::icon_text(
                                    icons::SIGN_OUT,
                                    "Export to Player Vault",
                                ))
                                .on_hover_text(format!(
                                    "Copy character to {}'s vault",
                                    selected_transfer_profile.display_name
                                ))
                                .clicked()
                            {
                                action = Some(VaultAction::ExportToOtherVault {
                                    id: selected.id.clone(),
                                    target_profile_id: selected_transfer_profile.id.clone(),
                                    target_label: format!(
                                        "Player Vault ({})",
                                        selected_transfer_profile.display_name
                                    ),
                                });
                            }
                        } else if ui
                            .button(theme::icon_text(icons::SIGN_OUT, "Export to GM Vault"))
                            .on_hover_text("Copy character to the GM Vault")
                            .clicked()
                        {
                            action = Some(VaultAction::ExportToOtherVault {
                                id: selected.id.clone(),
                                target_profile_id: String::from(GM_VAULT_PROFILE_ID),
                                target_label: String::from("GM Vault"),
                            });
                        }
                        if ui
                            .add(theme::danger_button(icons::TRASH, "Delete"))
                            .on_hover_text("Delete local character from vault")
                            .clicked()
                        {
                            action = Some(VaultAction::Delete {
                                id: selected.id.clone(),
                                name: selected.name.clone(),
                            });
                        }
                    });

                    ui.add_space(8.0);
                    let mut changed = false;
                    let sys_badge = vault_character_system_badge(&selected);
                    if ui.available_width() >= 460.0 {
                        ui.horizontal(|ui| {
                            ui.label(theme::muted("Name"));
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut selected.name)
                                        .desired_width((ui.available_width() - 180.0).max(120.0)),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            ui.label(theme::muted(format!(
                                "{sys_badge} · rev {}",
                                selected.local_rev
                            )));
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(theme::muted("Name"));
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut selected.name)
                                        .desired_width(ui.available_width()),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        });
                        ui.label(theme::muted(format!(
                            "{sys_badge} · rev {}",
                            selected.local_rev
                        )));
                    }

                    if !selected.links.is_empty() {
                        ui.add_space(6.0);
                        theme::show_full_width_subcard(ui, |ui| {
                            ui.label(theme::section_title("Linked Campaigns"));
                            ui.add_space(4.0);
                            for link in &selected.links {
                                let dirty = selected.is_dirty_for_link(link);
                                ui.horizontal(|ui| {
                                    ui.strong(&link.campaign_name);
                                    ui.label(theme::muted(format!(
                                        "Actor #{} · synced rev {}",
                                        link.actor_id, link.last_synced_rev
                                    )));
                                    if dirty {
                                        ui.label(
                                            egui::RichText::new("Local Ahead")
                                                .size(11.0)
                                                .color(theme::ACCENT_BRASS)
                                                .strong(),
                                        );
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.add(theme::small_button("Unlink")).clicked() {
                                                action = Some(VaultAction::Unlink {
                                                    id: selected.id.clone(),
                                                    lobby_id: link.lobby_id.clone(),
                                                    actor_id: link.actor_id,
                                                });
                                            }
                                        },
                                    );
                                });
                            }
                        });
                    }

                    if !selected.compendium_snapshots.is_empty() {
                        ui.add_space(6.0);
                        theme::show_full_width_subcard(ui, |ui| {
                            ui.label(theme::section_title("Attached Compendium Entries"));
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                for snap in &selected.compendium_snapshots {
                                    if ui
                                        .add(theme::small_button(format!("{} ×", snap.name)))
                                        .on_hover_text("Remove attached snapshot metadata")
                                        .clicked()
                                    {
                                        action = Some(VaultAction::RemoveSnapshot {
                                            id: selected.id.clone(),
                                            snapshot_id: snap.id.clone(),
                                            name: snap.name.clone(),
                                        });
                                    }
                                }
                            });
                        });
                    }

                    match selected.compile_pack() {
                        Ok(pack) => {
                            let mut sheet = pack.parse_sheet(&selected.sheet_json);
                            let mut pending_trait_remove = None;
                            render_pack_sections(
                                ui,
                                "vault",
                                stable_vault_widget_id(&selected.id),
                                &pack,
                                &mut sheet,
                                true,
                                &mut changed,
                                &mut pending_trait_remove,
                            );
                            if let Some((field_id, index, item_label)) = pending_trait_remove {
                                action = Some(VaultAction::RemoveTraitItem {
                                    id: selected.id.clone(),
                                    field_id,
                                    index,
                                    item_label,
                                });
                            } else if changed && !selected.name.trim().is_empty() {
                                if let Ok(json) = serde_json::to_string(&sheet) {
                                    action = Some(VaultAction::UpdateSheet {
                                        id: selected.id.clone(),
                                        name: selected.name.clone(),
                                        sheet_json: json,
                                    });
                                }
                            }
                        }
                        Err(err) => {
                            ui.label(
                                egui::RichText::new(format!("Sheet pack compile error: {err}"))
                                    .color(theme::STATUS_DANGER),
                            );
                        }
                    }
                });
            }
        }

        match action {
            Some(VaultAction::Close) => {
                self.local_vault_view_open = false;
                self.local_vault_creating = false;
                self.local_vault_importing = false;
                self.local_vault_editing = false;
                self.local_vault_search.clear();
                self.vault_import_search.clear();
            }
            Some(VaultAction::Create) => {
                self.create_vault_character();
            }
            Some(VaultAction::Duplicate(id)) => {
                match self.character_vault.duplicate(&id, current_unix_seconds()) {
                    Ok(copy) => {
                        self.local_vault_selected_id = Some(copy.id.clone());
                        self.local_vault_editing = true;
                        self.status_message = format!("Duplicated character as '{}'.", copy.name);
                    }
                    Err(err) => self.status_message = format!("Duplicate error: {err}"),
                }
            }
            Some(VaultAction::ExportToOtherVault {
                id,
                target_profile_id,
                target_label,
            }) => {
                match self.character_vault.copy_to_profile(
                    &id,
                    &target_profile_id,
                    current_unix_seconds(),
                ) {
                    Ok(copy) => {
                        self.status_message =
                            format!("Exported '{}' to {target_label}.", copy.name);
                    }
                    Err(err) => self.status_message = format!("Export error: {err}"),
                }
            }
            Some(VaultAction::Delete { id, name }) => {
                self.pending_delete = Some(PendingDeleteAction::VaultCharacter { id, name });
            }
            Some(VaultAction::UpdateSheet {
                id,
                name,
                sheet_json,
            }) => {
                if let Err(err) = self.character_vault.update_sheet(
                    &id,
                    &name,
                    &sheet_json,
                    current_unix_seconds(),
                ) {
                    self.status_message = format!("Vault save error: {err}");
                } else {
                    self.status_message = format!("Saved local character '{}'.", name.trim());
                }
            }
            Some(VaultAction::RemoveSnapshot {
                id,
                snapshot_id,
                name,
            }) => {
                self.pending_delete = Some(PendingDeleteAction::VaultCompendiumSnapshot {
                    local_id: id,
                    snapshot_id,
                    name,
                });
            }
            Some(VaultAction::RemoveTraitItem {
                id,
                field_id,
                index,
                item_label,
            }) => {
                self.pending_delete = Some(PendingDeleteAction::TraitListItem {
                    target: TraitRemoveTarget::VaultCharacter(id),
                    field_id,
                    index,
                    item_label,
                });
            }
            Some(VaultAction::Unlink {
                id,
                lobby_id,
                actor_id,
            }) => {
                let _ = self.character_vault.unlink(
                    &id,
                    &lobby_id,
                    actor_id,
                    current_unix_seconds(),
                );
            }
            Some(VaultAction::OpenDndBeyondImport) => {
                self.open_dndbeyond_import_modal();
            }
            None => {}
        }
    }

    fn render_vault_import_modal(&mut self, ctx: &egui::Context) {
        let is_gm_vault = self.launcher_role == Some(LauncherRole::Gm);
        let active_profile = self.user_profiles.active().clone();
        let profiles: Vec<UserProfile> = self.user_profiles.list().to_vec();
        let current_profile_id = if is_gm_vault {
            String::from(GM_VAULT_PROFILE_ID)
        } else {
            active_profile.id.clone()
        };
        let vault_title = if is_gm_vault {
            "GM Character Vault"
        } else {
            "Local Characters"
        };
        let selected_transfer_profile = self
            .vault_transfer_profile_id
            .as_deref()
            .and_then(|id| profiles.iter().find(|p| p.id == id))
            .unwrap_or(&active_profile)
            .clone();
        let source_profile_id = if is_gm_vault {
            selected_transfer_profile.id.as_str()
        } else {
            GM_VAULT_PROFILE_ID
        };
        let source_label = if is_gm_vault {
            format!("Player Vault ({})", selected_transfer_profile.display_name)
        } else {
            String::from("GM Vault")
        };
        let source_chars: Vec<LocalCharacter> = self
            .character_vault
            .list_for_profile(source_profile_id)
            .into_iter()
            .cloned()
            .collect();

        let mut open = self.local_vault_importing;
        let mut import_src_id: Option<String> = None;

        let screen_rect = ctx.content_rect();
        if self.pending_delete.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        let modal_w = (screen_rect.width() - 64.0).clamp(360.0, 720.0);
        let modal_h = (screen_rect.height() - 64.0).clamp(320.0, 580.0);
        let modal_rect =
            egui::Rect::from_center_size(screen_rect.center(), egui::vec2(modal_w, modal_h));
        let inner_w = (modal_w - f32::from(theme::MARGIN_CARD) * 2.0).max(240.0);
        let inner_h = (modal_h - f32::from(theme::MARGIN_CARD) * 2.0).max(200.0);

        egui::Area::new(egui::Id::new("vault_import_modal_overlay"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen_rect);
                let backdrop = ui.allocate_rect(screen_rect, egui::Sense::click_and_drag());
                ui.painter().rect_filled(
                    screen_rect,
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, 185),
                );
                if backdrop.clicked()
                    && backdrop
                        .interact_pointer_pos()
                        .is_some_and(|p| !modal_rect.contains(p))
                {
                    open = false;
                }

                ui.scope_builder(egui::UiBuilder::new().max_rect(modal_rect), |ui| {
                    theme::card_frame().fill(theme::BG_PANEL).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(inner_w, inner_h));
                        ui.set_max_size(egui::vec2(inner_w, inner_h));

                        ui.horizontal(|ui| {
                            ui.label(theme::section_icon_title(
                                icons::FOLDER_OPEN,
                                &format!("Import from {source_label}"),
                            ));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button(theme::icon_text(icons::X, "Close"))
                                        .on_hover_text("Close import dialog (Esc)")
                                        .clicked()
                                    {
                                        open = false;
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);

                        if is_gm_vault && profiles.len() > 1 {
                            ui.horizontal(|ui| {
                                ui.label("Player Profile");
                                egui::ComboBox::from_id_salt("vault_import_modal_profile_picker")
                                    .selected_text(&selected_transfer_profile.display_name)
                                    .width(ui.available_width())
                                    .show_ui(ui, |ui| {
                                        for p in &profiles {
                                            ui.selectable_value(
                                                &mut self.vault_transfer_profile_id,
                                                Some(p.id.clone()),
                                                &p.display_name,
                                            );
                                        }
                                    });
                            });
                            ui.add_space(6.0);
                        }

                        ui.horizontal(|ui| {
                            ui.label(theme::muted("Search"));
                            let clear_reserve = if self.vault_import_search.is_empty() {
                                0.0
                            } else {
                                58.0
                            };
                            ui.add(
                                egui::TextEdit::singleline(&mut self.vault_import_search)
                                    .hint_text(
                                        "Search by name, system, class, race/species, level...",
                                    )
                                    .desired_width((ui.available_width() - clear_reserve).max(120.0)),
                            );
                            if !self.vault_import_search.is_empty()
                                && ui.add(theme::small_button("Clear")).clicked()
                            {
                                self.vault_import_search.clear();
                            }
                        });
                        ui.add_space(8.0);

                        let scroll_h = ui.available_height().max(120.0);
                        egui::ScrollArea::vertical()
                            .id_salt("vault_import_modal_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if source_chars.is_empty() {
                                    ui.label(theme::muted(format!(
                                        "No characters in {source_label} yet."
                                    )));
                                    return;
                                }
                                let matching: Vec<(&LocalCharacter, String, String)> = source_chars
                                    .iter()
                                    .filter_map(|c| {
                                        let summary = vault_character_summary(c);
                                        vault_character_matches_search(
                                            c,
                                            &summary,
                                            &self.vault_import_search,
                                        )
                                        .then(|| (c, vault_character_system_badge(c), summary))
                                    })
                                    .collect();
                                if matching.is_empty() {
                                    ui.label(theme::muted("No characters match your search."));
                                    return;
                                }
                                for (c, sys_badge, summary) in matching {
                                    theme::show_full_width_subcard(ui, |ui| {
                                        let wide = ui.available_width() >= 420.0;
                                        let draw_info = |ui: &mut egui::Ui| {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.strong(&c.name);
                                                ui.label(theme::muted(&sys_badge));
                                            });
                                            if !summary.is_empty() {
                                                ui.add(
                                                    egui::Label::new(theme::muted(&summary))
                                                        .wrap(),
                                                );
                                            }
                                        };
                                        if wide {
                                            if summary.is_empty() {
                                                ui.horizontal(|ui| {
                                                    ui.strong(&c.name);
                                                    ui.label(theme::muted(&sys_badge));
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if ui
                                                                .add(theme::primary_button(
                                                                    icons::PLUS,
                                                                    "Import",
                                                                ))
                                                                .clicked()
                                                            {
                                                                import_src_id = Some(c.id.clone());
                                                            }
                                                        },
                                                    );
                                                });
                                            } else {
                                                let info_w =
                                                    (ui.available_width() - 120.0).max(120.0);
                                                let min_row_h = ui.spacing().interact_size.y;
                                                ui.horizontal_top(|ui| {
                                                    let info_resp = ui.allocate_ui_with_layout(
                                                        egui::vec2(info_w, 0.0),
                                                        egui::Layout::top_down(egui::Align::Min),
                                                        draw_info,
                                                    );
                                                    let row_h = info_resp
                                                        .response
                                                        .rect
                                                        .height()
                                                        .max(min_row_h);
                                                    ui.allocate_ui_with_layout(
                                                        egui::vec2(ui.available_width(), row_h),
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if ui
                                                                .add(theme::primary_button(
                                                                    icons::PLUS,
                                                                    "Import",
                                                                ))
                                                                .clicked()
                                                            {
                                                                import_src_id = Some(c.id.clone());
                                                            }
                                                        },
                                                    );
                                                });
                                            }
                                        } else {
                                            draw_info(ui);
                                            ui.add_space(6.0);
                                            if ui
                                                .add(theme::primary_button(icons::PLUS, "Import"))
                                                .clicked()
                                            {
                                                import_src_id = Some(c.id.clone());
                                            }
                                        }
                                    });
                                    ui.add_space(4.0);
                                }
                            });
                    });
                });
            });

        self.local_vault_importing = open;
        if let Some(src_id) = import_src_id {
            match self.character_vault.copy_to_profile(
                &src_id,
                &current_profile_id,
                current_unix_seconds(),
            ) {
                Ok(copy) => {
                    let copied_id = copy.id.clone();
                    let copied_name = copy.name.clone();
                    let copied_sys = copy.system_id.clone();
                    self.local_vault_selected_id = Some(copied_id);
                    if !self.local_vault_system_filter.is_empty()
                        && !self
                            .local_vault_system_filter
                            .eq_ignore_ascii_case(&copied_sys)
                    {
                        self.local_vault_system_filter = copied_sys;
                    }
                    self.local_vault_importing = false;
                    self.local_vault_editing = false;
                    self.vault_import_search.clear();
                    self.status_message = format!("Imported '{copied_name}' into {vault_title}.");
                }
                Err(err) => self.status_message = format!("Import error: {err}"),
            }
        }
    }

    fn render_dndbeyond_import_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.dndbeyond_modal_open;
        if self.pending_delete.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }

        let is_fetching = self.pending_dndbeyond_fetch.is_some();
        let is_picking = self.pending_dndbeyond_file_pick.is_some();

        let mut fetch_clicked = false;
        let mut cancel_fetch_clicked = false;
        let mut load_file_clicked = false;
        let mut save_clicked = false;
        let mut back_clicked = false;
        let mut switch_edition: Option<String> = None;

        let screen_rect = ctx.content_rect();
        let modal_w = (screen_rect.width() - 64.0).clamp(400.0, 640.0);
        let modal_h = (screen_rect.height() - 64.0).clamp(320.0, 560.0);
        let modal_rect =
            egui::Rect::from_center_size(screen_rect.center(), egui::vec2(modal_w, modal_h));
        let inner_w = (modal_w - f32::from(theme::MARGIN_CARD) * 2.0).max(240.0);
        let inner_h = (modal_h - f32::from(theme::MARGIN_CARD) * 2.0).max(200.0);

        egui::Area::new(egui::Id::new("dndbeyond_import_modal_overlay"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ctx.memory_mut(|m| m.set_modal_layer(ui.layer_id()));
                ui.set_clip_rect(screen_rect);
                let backdrop = ui.allocate_rect(screen_rect, egui::Sense::click_and_drag());
                ui.painter().rect_filled(
                    screen_rect,
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, 185),
                );
                if backdrop.clicked()
                    && backdrop
                        .interact_pointer_pos()
                        .is_some_and(|p| !modal_rect.contains(p))
                {
                    open = false;
                }

                ui.scope_builder(egui::UiBuilder::new().max_rect(modal_rect), |ui| {
                    theme::card_frame().fill(theme::BG_PANEL).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(inner_w, inner_h));
                        ui.set_max_size(egui::vec2(inner_w, inner_h));

                        ui.horizontal(|ui| {
                            ui.label(theme::section_icon_title(
                                icons::DOWNLOAD,
                                "Import from D&D Beyond",
                            ));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button(theme::icon_text(icons::X, "Close"))
                                        .on_hover_text("Close importer (Esc)")
                                        .clicked()
                                    {
                                        open = false;
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);

                        if let Some(err) = self.dndbeyond_error.as_deref() {
                            theme::show_full_width_subcard(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(err).color(theme::STATUS_DANGER),
                                    )
                                    .wrap(),
                                );
                            });
                            ui.add_space(8.0);
                        }

                        if self.dndbeyond_review.is_none() {
                            theme::show_full_width_subcard(ui, |ui| {
                                ui.label(theme::section_title("Public Character URL or ID"));
                                ui.add_space(4.0);
                                ui.label(theme::muted(
                                    "Paste a public dndbeyond.com character URL or numeric ID (no cookies or login required).",
                                ));
                                ui.add_space(6.0);
                                let enter_submitted = ui
                                    .add_enabled(
                                        !is_fetching,
                                        egui::TextEdit::singleline(&mut self.dndbeyond_url_input)
                                            .hint_text("https://www.dndbeyond.com/characters/12345678 or 12345678")
                                            .desired_width(ui.available_width()),
                                    )
                                    .lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if enter_submitted && !is_fetching {
                                    fetch_clicked = true;
                                }
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_enabled(
                                            !is_fetching
                                                && !self.dndbeyond_url_input.trim().is_empty(),
                                            theme::primary_button(
                                                icons::DOWNLOAD,
                                                "Fetch Public Character",
                                            ),
                                        )
                                        .clicked()
                                    {
                                        fetch_clicked = true;
                                    }
                                    if is_fetching {
                                        ui.add(egui::Spinner::new());
                                        ui.label(theme::muted("Fetching from D&D Beyond..."));
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(theme::danger_button(
                                                        icons::X,
                                                        "Cancel",
                                                    ))
                                                    .clicked()
                                                {
                                                    cancel_fetch_clicked = true;
                                                }
                                            },
                                        );
                                    }
                                });
                            });

                            ui.add_space(8.0);
                            theme::show_full_width_subcard(ui, |ui| {
                                ui.label(theme::section_title("Local Character JSON File"));
                                ui.add_space(4.0);
                                ui.label(theme::muted(
                                    "Works completely offline, or drop a saved character .json file onto this window.",
                                ));
                                ui.add_space(6.0);
                                let pick_label = if is_picking {
                                    "Selecting..."
                                } else {
                                    "Load Local JSON..."
                                };
                                if ui
                                    .add_enabled(
                                        !is_fetching && !is_picking,
                                        theme::secondary_accent_button(
                                            icons::FOLDER_OPEN,
                                            pick_label,
                                        ),
                                    )
                                    .clicked()
                                {
                                    load_file_clicked = true;
                                }
                            });
                        } else {
                            let scroll_h = (ui.available_height() - 40.0).max(120.0);
                            egui::ScrollArea::vertical()
                                .id_salt("dndbeyond_review_scroll")
                                .max_height(scroll_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let Some(draft) = self.dndbeyond_review.as_mut() else {
                                        return;
                                    };
                                    ui.label(theme::muted(format!(
                                        "Source: {}",
                                        draft.source_label
                                    )));
                                    ui.add_space(6.0);

                                    ui.horizontal(|ui| {
                                        ui.label(theme::muted("Name"));
                                        ui.add(
                                            egui::TextEdit::singleline(&mut draft.name)
                                                .desired_width(ui.available_width()),
                                        );
                                    });
                                    ui.add_space(6.0);

                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(theme::muted("Edition"));
                                        let prev_ed = draft.edition.clone();
                                        ui.selectable_value(
                                            &mut draft.edition,
                                            String::from("2014"),
                                            "D&D 5e (2014)",
                                        );
                                        ui.selectable_value(
                                            &mut draft.edition,
                                            String::from("2024"),
                                            "D&D 5.5e (2024)",
                                        );
                                        if draft.edition != prev_ed {
                                            switch_edition = Some(draft.edition.clone());
                                        }
                                        let det_label = if draft.detected_edition == "2024" {
                                            "Detected: D&D 5.5e (2024)"
                                        } else {
                                            "Detected: D&D 5e (2014)"
                                        };
                                        ui.label(theme::muted(det_label));
                                    });
                                    ui.add_space(8.0);

                                    theme::show_full_width_subcard(ui, |ui| {
                                        ui.label(theme::section_title("Core Stat Preview"));
                                        ui.add_space(4.0);
                                        render_dndbeyond_stat_preview(ui, &draft.character);
                                    });
                                    ui.add_space(8.0);

                                    let warn_title = format!(
                                        "Import Warnings ({})",
                                        draft.warnings.len()
                                    );
                                    egui::CollapsingHeader::new(warn_title)
                                        .default_open(!draft.warnings.is_empty())
                                        .show(ui, |ui| {
                                            if draft.warnings.is_empty() {
                                                ui.label(theme::muted("No import warnings."));
                                            } else {
                                                for warning in &draft.warnings {
                                                    ui.add(
                                                        egui::Label::new(theme::muted(format!(
                                                            "• {warning}"
                                                        )))
                                                        .wrap(),
                                                    );
                                                }
                                            }
                                        });
                                });

                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(theme::primary_button(icons::CHECK, "Save to Vault"))
                                    .clicked()
                                {
                                    save_clicked = true;
                                }
                                if ui.button("Back").clicked() {
                                    back_clicked = true;
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Cancel").clicked() {
                                            open = false;
                                        }
                                    },
                                );
                            });
                        }
                    });
                });
            });

        if !open {
            self.close_dndbeyond_import_modal();
            return;
        }
        if cancel_fetch_clicked {
            self.cancel_dndbeyond_fetch();
        }
        if fetch_clicked {
            self.start_dndbeyond_public_fetch();
        }
        if load_file_clicked {
            self.start_dndbeyond_json_file_pick();
        }
        if let Some(new_ed) = switch_edition {
            if let Some(draft) = self.dndbeyond_review.as_mut() {
                if let Err(err) = set_imported_character_edition(&mut draft.character, &new_ed) {
                    self.dndbeyond_error = Some(err.to_string());
                } else {
                    self.dndbeyond_error = None;
                }
            }
        }
        if back_clicked {
            self.dndbeyond_review = None;
            self.dndbeyond_error = None;
        }
        if save_clicked {
            self.save_dndbeyond_review_to_vault();
        }
    }

    fn render_active_profile_bar(&mut self, ui: &mut egui::Ui) {
        let active = self.user_profiles.active().clone();
        let active_color = canvas::parse_hex_color(&active.accent_color);
        let profiles: Vec<UserProfile> = self.user_profiles.list().to_vec();

        let mut switch_to_id: Option<String> = None;
        let mut open_new = false;
        let mut open_edit = false;

        theme::show_full_width_subcard(ui, |ui| {
            let draw_switcher = |ui: &mut egui::Ui, combo_w: f32, switch_to_id: &mut Option<String>| {
                egui::ComboBox::from_id_salt("active_profile_switcher")
                    .selected_text(&active.display_name)
                    .width(combo_w)
                    .show_ui(ui, |ui| {
                        for profile in &profiles {
                            let swatch = canvas::parse_hex_color(&profile.accent_color);
                            let selected = profile.id == active.id;
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("●").size(10.0).color(swatch));
                                if ui.selectable_label(selected, &profile.display_name).clicked() {
                                    *switch_to_id = Some(profile.id.clone());
                                }
                            });
                        }
                    });
            };

            if ui.available_width() >= 580.0 {
                ui.horizontal(|ui| {
                    ui.label(theme::section_icon_title(icons::USERS, "Active Profile"));
                    ui.separator();
                    ui.label(egui::RichText::new("●").size(12.0).color(active_color));
                    ui.strong(&active.display_name);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(theme::icon_text(icons::PLUS, "New"))
                            .on_hover_text("Create a new profile")
                            .clicked()
                        {
                            open_new = true;
                        }
                        if ui
                            .button(theme::icon_text(icons::SLIDERS, "Manage"))
                            .on_hover_text("Edit, switch, or remove profiles")
                            .clicked()
                        {
                            open_edit = true;
                        }
                        draw_switcher(ui, 150.0, &mut switch_to_id);
                    });
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label(theme::section_icon_title(icons::USERS, "Active Profile"));
                    ui.separator();
                    ui.label(egui::RichText::new("●").size(12.0).color(active_color));
                    ui.strong(&active.display_name);
                });
                ui.add_space(6.0);
                let combo_w = (ui.available_width() * 0.45).clamp(110.0, 160.0);
                ui.horizontal_wrapped(|ui| {
                    draw_switcher(ui, combo_w, &mut switch_to_id);
                    if ui
                        .button(theme::icon_text(icons::SLIDERS, "Manage"))
                        .on_hover_text("Edit, switch, or remove profiles")
                        .clicked()
                    {
                        open_edit = true;
                    }
                    if ui
                        .button(theme::icon_text(icons::PLUS, "New"))
                        .on_hover_text("Create a new profile")
                        .clicked()
                    {
                        open_new = true;
                    }
                });
            }
        });

        if let Some(id) = switch_to_id {
            self.switch_active_profile(&id);
        }
        if open_new {
            self.open_create_profile_modal();
        } else if open_edit {
            self.open_edit_profile_modal(&active);
        }
    }

    fn render_profile_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.profile_modal_open;
        let active_id = self.user_profiles.active().id.clone();
        let profiles: Vec<UserProfile> = self.user_profiles.list().to_vec();

        let mut switch_id: Option<String> = None;
        let mut edit_target: Option<UserProfile> = None;
        let mut remove_id: Option<(String, String)> = None;
        let mut id_popup_anchor: Option<(String, String, egui::Rect, bool)> = None;
        let mut start_new = false;
        let mut save_clicked = false;
        let mut cancel_clicked = false;

        egui::Window::new("User Profiles")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(500.0, 390.0))
            .frame(theme::card_frame().fill(theme::BG_PANEL))
            .show(ctx, |ui| {
                ui.label(theme::muted(
                    "Each profile carries its own display name, accent color, and persistent P2P identity.",
                ));
                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        for profile in &profiles {
                            let is_active = profile.id == active_id;
                            let swatch = canvas::parse_hex_color(&profile.accent_color);
                            let peer_id = peer_id_for_secret_key(&profile.secret_key);
                            theme::show_full_width_subcard(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("●").size(12.0).color(swatch));
                                    ui.strong(&profile.display_name);
                                    if is_active {
                                        ui.label(
                                            egui::RichText::new("Active")
                                                .size(11.0)
                                                .color(theme::STATUS_OK)
                                                .strong(),
                                        );
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(theme::danger_button(icons::TRASH, ""))
                                                .on_hover_text("Remove profile")
                                                .clicked()
                                            {
                                                remove_id = Some((
                                                    profile.id.clone(),
                                                    profile.display_name.clone(),
                                                ));
                                            }
                                            if ui.button("Edit").clicked() {
                                                edit_target = Some(profile.clone());
                                            }
                                            let copy_resp =
                                                ui.button(theme::icon_text(icons::COPY, "Copy ID"));
                                            if copy_resp.clicked() {
                                                ctx.copy_text(peer_id.clone());
                                                self.status_message = String::from("Peer ID copied.");
                                            }
                                            let hovered = copy_resp.hovered();
                                            if hovered
                                                || self.profile_id_popup.as_deref()
                                                    == Some(profile.id.as_str())
                                            {
                                                id_popup_anchor = Some((
                                                    profile.id.clone(),
                                                    peer_id.clone(),
                                                    copy_resp.rect,
                                                    hovered,
                                                ));
                                            }
                                            if !is_active && ui.button("Use").clicked() {
                                                switch_id = Some(profile.id.clone());
                                            }
                                        },
                                    );
                                });
                            });
                            ui.add_space(4.0);
                        }
                    });

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    let heading = if self.profile_editing_id.is_some() {
                        "Edit Profile"
                    } else {
                        "New Profile"
                    };
                    ui.label(theme::section_title(heading));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.profile_editing_id.is_some()
                            && ui.button(theme::icon_text(icons::PLUS, "Create New")).clicked()
                        {
                            start_new = true;
                        }
                    });
                });
                ui.add_space(6.0);

                egui::Grid::new("profile_modal_form_grid")
                    .num_columns(2)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Display Name");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.profile_name_input)
                                .hint_text("Enter player or GM name")
                                .desired_width(ui.available_width()),
                        );
                        ui.end_row();

                        ui.label("Accent Color");
                        ui.horizontal(|ui| {
                            for (hex, name) in PROFILE_COLOR_SWATCHES {
                                let swatch = canvas::parse_hex_color(hex);
                                let selected = self.profile_color_input == hex;
                                if ui
                                    .add(theme::color_swatch_button(swatch, selected))
                                    .on_hover_text(name)
                                    .clicked()
                                {
                                    self.profile_color_input = hex.to_string();
                                }
                            }
                        });
                        ui.end_row();
                    });
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    let action_text = if self.profile_editing_id.is_some() {
                        "Save Profile"
                    } else {
                        "Create & Use"
                    };
                    if ui
                        .add(theme::primary_button(icons::PLUS, action_text))
                        .clicked()
                    {
                        save_clicked = true;
                    }
                    if ui.button("Close").clicked() {
                        cancel_clicked = true;
                    }
                });
            });

        self.profile_modal_open = open;
        if !self.profile_modal_open {
            self.profile_id_popup = None;
        } else if let Some((id, peer_id, btn_rect, hovered)) = id_popup_anchor {
            if hovered {
                self.profile_id_popup = Some(id.clone());
            }
            if self.profile_id_popup.as_deref() == Some(id.as_str()) {
                let keep_open = render_copy_id_popup(
                    ctx,
                    "profile_id_hover_popup",
                    ctx.content_rect(),
                    btn_rect,
                    hovered,
                    "Peer ID (select & copy manually)",
                    &peer_id,
                );
                if !keep_open {
                    self.profile_id_popup = None;
                }
            }
        } else {
            self.profile_id_popup = None;
        }
        if let Some(id) = switch_id {
            self.switch_active_profile(&id);
        }
        if let Some(profile) = edit_target {
            self.open_edit_profile_modal(&profile);
        }
        if let Some((id, name)) = remove_id {
            self.pending_delete = Some(PendingDeleteAction::Profile { id, name });
        }
        if start_new {
            self.open_create_profile_modal();
        }
        if save_clicked {
            let _ = self.save_profile_modal();
        } else if cancel_clicked {
            self.profile_modal_open = false;
        }
    }

    fn render_compendium_modals(&mut self, ctx: &egui::Context) {
        if self.compendium_manager_open {
            self.render_compendium_manager_modal(ctx);
        } else if self.compendium_browser_open {
            self.render_compendium_browser_modal(ctx);
        }
    }

    fn render_compendium_manager_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.compendium_manager_open;
        let items = self.compendium_registry.item_statuses().to_vec();
        let is_loading = self.pending_compendium_load.is_some();
        let browsing = self.pending_compendium_path_pick.is_some();
        let total_packs = self.compendium_registry.total_packs();
        let total_entries = self.compendium_registry.total_entries();
        let dir_display = self.compendiums_dir.display().to_string();

        let mut browse_kind: Option<CompendiumPickKind> = None;
        let mut open_folder_clicked = false;
        let mut reload_clicked = false;
        let mut open_browser = false;
        let mut remove_item: Option<PathBuf> = None;

        let screen_rect = ctx.content_rect();
        if self.pending_delete.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        let modal_w = (screen_rect.width() - 64.0).clamp(400.0, 680.0);
        let modal_h = (screen_rect.height() - 64.0).clamp(320.0, 540.0);
        let modal_rect =
            egui::Rect::from_center_size(screen_rect.center(), egui::vec2(modal_w, modal_h));
        let inner_w = (modal_w - f32::from(theme::MARGIN_CARD) * 2.0).max(240.0);
        let inner_h = (modal_h - f32::from(theme::MARGIN_CARD) * 2.0).max(200.0);

        egui::Area::new(egui::Id::new("compendium_manager_modal_overlay"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ctx.memory_mut(|m| m.set_modal_layer(ui.layer_id()));
                ui.set_clip_rect(screen_rect);
                let backdrop = ui.allocate_rect(screen_rect, egui::Sense::click_and_drag());
                ui.painter().rect_filled(
                    screen_rect,
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, 185),
                );
                if backdrop.clicked()
                    && backdrop
                        .interact_pointer_pos()
                        .is_some_and(|p| !modal_rect.contains(p))
                {
                    open = false;
                }

                ui.scope_builder(egui::UiBuilder::new().max_rect(modal_rect), |ui| {
                    theme::card_frame().fill(theme::BG_PANEL).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(inner_w, inner_h));
                        ui.set_max_size(egui::vec2(inner_w, inner_h));

                        ui.horizontal(|ui| {
                            ui.label(theme::section_icon_title(
                                icons::FOLDER_OPEN,
                                "Compendium Manager",
                            ));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button(theme::icon_text(icons::X, "Close"))
                                        .on_hover_text("Close compendium manager (Esc)")
                                        .clicked()
                                    {
                                        open = false;
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);

                        theme::show_full_width_subcard(ui, |ui| {
                            ui.label(theme::muted(
                                "Selected compendium folders and .zip archives are copied into the OS-standard local compendium folder.",
                            ));
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(theme::muted("Folder"));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .button(theme::icon_text(
                                                icons::FOLDER_OPEN,
                                                "Open Folder",
                                            ))
                                            .on_hover_text(&dir_display)
                                            .clicked()
                                        {
                                            open_folder_clicked = true;
                                        }
                                        ui.add(
                                            egui::Label::new(theme::mono(&dir_display)).truncate(),
                                        )
                                        .on_hover_text(&dir_display);
                                    },
                                );
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                let folder_label = if browsing {
                                    "Selecting..."
                                } else {
                                    "Import Folders..."
                                };
                                if ui
                                    .add_enabled(
                                        !browsing && !is_loading,
                                        theme::primary_button(icons::FOLDER_OPEN, folder_label),
                                    )
                                    .on_hover_text(
                                        "Choose one or more pack folders to copy into the local compendium folder",
                                    )
                                    .clicked()
                                {
                                    browse_kind = Some(CompendiumPickKind::Folder);
                                }
                                let zip_label = if browsing {
                                    "Selecting..."
                                } else {
                                    "Import .zip Files..."
                                };
                                if ui
                                    .add_enabled(
                                        !browsing && !is_loading,
                                        theme::secondary_accent_button(icons::PLUS, zip_label),
                                    )
                                    .on_hover_text(
                                        "Choose one or more .zip archives to copy into the local compendium folder",
                                    )
                                    .clicked()
                                {
                                    browse_kind = Some(CompendiumPickKind::ZipFile);
                                }
                                if ui
                                    .add_enabled(!is_loading, egui::Button::new("Reload"))
                                    .clicked()
                                {
                                    reload_clicked = true;
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(theme::muted(
                                "Select one or more pack folders / .zip archives, or drop them onto this window.",
                            ));
                        });
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            if is_loading {
                                ui.add(egui::Spinner::new());
                                ui.label(theme::muted("Importing / indexing compendium packs..."));
                            } else {
                                ui.label(theme::muted(format!(
                                    "Library: {total_packs} pack(s), {total_entries} entries"
                                )));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(theme::secondary_accent_button(
                                            icons::SPARKLE,
                                            "Open Browser",
                                        ))
                                        .clicked()
                                    {
                                        open_browser = true;
                                    }
                                },
                            );
                        });
                        let system_tabs = collect_compendium_system_tabs(
                            items
                                .iter()
                                .flat_map(|item| item.system_ids.iter().map(String::as_str)),
                        );
                        if !self.compendium_manager_system_filter.is_empty()
                            && !system_tabs
                                .iter()
                                .any(|(id, _)| id.eq_ignore_ascii_case(&self.compendium_manager_system_filter))
                        {
                            self.compendium_manager_system_filter.clear();
                        }

                        ui.add_space(4.0);
                        egui::ScrollArea::horizontal()
                            .id_salt("compendium_manager_systems")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let all_label = if items.is_empty() {
                                        String::from("All")
                                    } else {
                                        format!("All ({})", items.len())
                                    };
                                    ui.selectable_value(
                                        &mut self.compendium_manager_system_filter,
                                        String::new(),
                                        all_label,
                                    );
                                    for (sys_id, sys_label) in &system_tabs {
                                        let count = items
                                            .iter()
                                            .filter(|item| {
                                                item.system_ids
                                                    .iter()
                                                    .any(|s| s.eq_ignore_ascii_case(sys_id))
                                            })
                                            .count();
                                        let tab_label = if count > 0 {
                                            format!("{sys_label} ({count})")
                                        } else {
                                            sys_label.clone()
                                        };
                                        ui.selectable_value(
                                            &mut self.compendium_manager_system_filter,
                                            sys_id.clone(),
                                            tab_label,
                                        );
                                    }
                                });
                            });
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);

                        let scroll_h = ui.available_height().max(120.0);
                        egui::ScrollArea::vertical()
                            .id_salt("compendium_items_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if !self.compendium_manager_system_filter.is_empty() {
                                    let selected_sys = &self.compendium_manager_system_filter;
                                    let filtered: Vec<&CompendiumItemStatus> = items
                                        .iter()
                                        .filter(|item| {
                                            item.system_ids
                                                .iter()
                                                .any(|s| s.eq_ignore_ascii_case(selected_sys))
                                        })
                                        .collect();
                                    if filtered.is_empty() {
                                        ui.label(theme::muted(format!(
                                            "No compendium packs imported for {} yet.",
                                            system_display_name(selected_sys)
                                        )));
                                        return;
                                    }
                                    for item in filtered {
                                        render_compendium_item_card(ui, item, &mut remove_item);
                                    }
                                    return;
                                }

                                if items.is_empty() {
                                    ui.label(theme::muted(
                                        "No compendium packs imported yet.",
                                    ));
                                    return;
                                }

                                for (sys_id, sys_label) in &system_tabs {
                                    let group: Vec<&CompendiumItemStatus> = items
                                        .iter()
                                        .filter(|item| {
                                            item.system_ids
                                                .iter()
                                                .any(|s| s.eq_ignore_ascii_case(sys_id))
                                        })
                                        .collect();
                                    if group.is_empty() {
                                        continue;
                                    }
                                    let group_packs: usize =
                                        group.iter().map(|i| i.pack_count).sum();
                                    let group_entries: usize =
                                        group.iter().map(|i| i.entry_count).sum();
                                    ui.horizontal(|ui| {
                                        ui.strong(sys_label);
                                        ui.label(theme::muted(format!(
                                            "· {group_packs} pack(s) · {group_entries} entries"
                                        )));
                                    });
                                    ui.add_space(4.0);
                                    for item in group {
                                        render_compendium_item_card(ui, item, &mut remove_item);
                                    }
                                    ui.add_space(6.0);
                                }

                                let unassigned: Vec<&CompendiumItemStatus> = items
                                    .iter()
                                    .filter(|item| item.system_ids.is_empty())
                                    .collect();
                                if !unassigned.is_empty() {
                                    ui.strong("Other / Errors");
                                    ui.add_space(4.0);
                                    for item in unassigned {
                                        render_compendium_item_card(ui, item, &mut remove_item);
                                    }
                                }
                            });
                    });
                });
            });

        self.compendium_manager_open = open;
        if open_folder_clicked {
            if let Err(err) = open_folder_in_file_manager(&self.compendiums_dir) {
                self.status_message = format!("Could not open compendium folder: {err}");
            }
        }
        if let Some(kind) = browse_kind {
            self.open_compendium_path_picker(kind);
        }
        if reload_clicked {
            self.trigger_compendium_reload();
        }
        if let Some(path) = remove_item {
            let name = items
                .iter()
                .find(|i| i.path == path)
                .map(|i| i.name.clone())
                .unwrap_or_else(|| {
                    path.file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Compendium pack")
                        .to_string()
                });
            self.pending_delete = Some(PendingDeleteAction::InstalledCompendium { path, name });
        }
        if open_browser {
            let preferred = (!self.compendium_manager_system_filter.is_empty())
                .then(|| self.compendium_manager_system_filter.clone());
            self.open_compendium_browser(preferred);
        }
    }

    fn ensure_compendium_browser_cache(&mut self) {
        let rev = self.compendium_registry_rev;
        let total_packs = self.compendium_registry.total_packs();
        let total_entries = self.compendium_registry.total_entries();
        let system_tabs = collect_compendium_system_tabs(
            self.compendium_registry
                .packs()
                .iter()
                .map(|p| p.system_id.as_str()),
        );
        if !self.compendium_browser_system_filter.is_empty()
            && !system_tabs
                .iter()
                .any(|(id, _)| id.eq_ignore_ascii_case(&self.compendium_browser_system_filter))
        {
            self.compendium_browser_system_filter.clear();
        }
        if !self
            .compendium_browser_system_filter
            .eq_ignore_ascii_case("dnd5e")
        {
            self.compendium_browser_edition_filter.clear();
        }

        let needs_rebuild = !self.compendium_browser_cache.valid
            || self.compendium_browser_cache.registry_rev != rev
            || self.compendium_browser_cache.total_packs != total_packs
            || self.compendium_browser_cache.total_entries != total_entries
            || self.compendium_browser_cache.system_filter != self.compendium_browser_system_filter
            || self.compendium_browser_cache.edition_filter
                != self.compendium_browser_edition_filter
            || self.compendium_browser_cache.category_filter != self.compendium_category_filter
            || self.compendium_browser_cache.search_query != self.compendium_search_input;
        if !needs_rebuild {
            return;
        }

        let effective_system_id = (!self.compendium_browser_system_filter.is_empty())
            .then(|| self.compendium_browser_system_filter.clone());
        let effective_edition = if effective_system_id
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("dnd5e"))
            && !self.compendium_browser_edition_filter.is_empty()
        {
            Some(self.compendium_browser_edition_filter.clone())
        } else {
            None
        };

        let categories = self
            .compendium_registry
            .categories_for(effective_system_id.as_deref(), effective_edition.as_deref());
        if !self.compendium_category_filter.is_empty()
            && !categories
                .iter()
                .any(|c| c == &self.compendium_category_filter)
        {
            self.compendium_category_filter.clear();
        }

        let query_cat = (!self.compendium_category_filter.is_empty())
            .then_some(self.compendium_category_filter.as_str());
        let matched = self.compendium_registry.query_indices(&CompendiumQuery {
            system_id: effective_system_id.as_deref(),
            edition: effective_edition.as_deref(),
            category: query_cat,
            search: &self.compendium_search_input,
        });

        let entries = self.compendium_registry.entries();
        let mut rows = Vec::with_capacity(matched.len() + system_tabs.len() + 1);
        if effective_system_id.is_none() {
            let mut grouped: Vec<Vec<usize>> = vec![Vec::new(); system_tabs.len()];
            let mut other = Vec::new();
            for &idx in &matched {
                let sys = &entries[idx].system_id;
                if let Some(pos) = system_tabs
                    .iter()
                    .position(|(id, _)| sys.eq_ignore_ascii_case(id))
                {
                    grouped[pos].push(idx);
                } else {
                    other.push(idx);
                }
            }
            for ((_, sys_label), group) in system_tabs.iter().zip(grouped) {
                if group.is_empty() {
                    continue;
                }
                rows.push(CompendiumListRow::SystemHeader {
                    label: sys_label.clone(),
                    count: group.len(),
                });
                rows.extend(
                    group
                        .into_iter()
                        .map(|registry_index| CompendiumListRow::Entry { registry_index }),
                );
            }
            if !other.is_empty() {
                rows.push(CompendiumListRow::SystemHeader {
                    label: String::from("Other"),
                    count: other.len(),
                });
                rows.extend(
                    other
                        .into_iter()
                        .map(|registry_index| CompendiumListRow::Entry { registry_index }),
                );
            }
        } else {
            rows.extend(
                matched
                    .iter()
                    .copied()
                    .map(|registry_index| CompendiumListRow::Entry { registry_index }),
            );
        }

        let system_counts = system_tabs
            .iter()
            .map(|(sys_id, sys_label)| {
                let ed = if sys_id.eq_ignore_ascii_case("dnd5e")
                    && !self.compendium_browser_edition_filter.is_empty()
                {
                    Some(self.compendium_browser_edition_filter.as_str())
                } else {
                    None
                };
                let count = self
                    .compendium_registry
                    .count_matching(Some(sys_id.as_str()), ed);
                (sys_id.clone(), sys_label.clone(), count)
            })
            .collect();

        self.compendium_browser_cache = CompendiumBrowserCache {
            registry_rev: rev,
            total_packs,
            total_entries,
            system_filter: self.compendium_browser_system_filter.clone(),
            edition_filter: self.compendium_browser_edition_filter.clone(),
            category_filter: self.compendium_category_filter.clone(),
            search_query: self.compendium_search_input.clone(),
            system_counts,
            categories,
            rows,
            entry_count: matched.len(),
            valid: true,
        };
    }

    fn resolve_cached_compendium_preview(&mut self, registry_index: usize) -> CompendiumEntry {
        let rev = self.compendium_registry_rev;
        let indexed = &self.compendium_registry.entries()[registry_index];
        let composite_key = indexed.composite_key();
        if let Some(cached) = &self.compendium_preview_cache {
            if cached.registry_rev == rev && cached.composite_key == composite_key {
                return cached.entry.clone();
            }
        }
        let resolved = self
            .compendium_registry
            .resolve_entry_at(registry_index)
            .unwrap_or_else(|_| indexed.entry.clone());
        self.compendium_preview_cache = Some(CachedCompendiumPreview {
            registry_rev: rev,
            composite_key,
            entry: resolved.clone(),
        });
        resolved
    }

    fn resolve_cached_snapshot_preview(&mut self, snap: &CompendiumSnapshot) -> Option<CompendiumEntry> {
        if let Some((id, added_at, entry)) = &self.compendium_snapshot_preview_cache {
            if id == &snap.id && *added_at == snap.added_at {
                return Some(entry.clone());
            }
        }
        let parsed = snap.parse_entry().ok()?;
        self.compendium_snapshot_preview_cache =
            Some((snap.id.clone(), snap.added_at, parsed.clone()));
        Some(parsed)
    }

    fn render_compendium_browser_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.compendium_browser_open;
        let (active_system_id, active_edition) = self.active_compendium_context();
        let has_campaign = self.snapshot.is_some();
        if !has_campaign {
            self.compendium_view_campaign_snapshots = false;
        }
        let campaign_snapshots: Vec<CompendiumSnapshot> = self
            .snapshot
            .as_ref()
            .map(|s| s.compendium_snapshots.clone())
            .unwrap_or_default();

        if !self.compendium_view_campaign_snapshots {
            self.ensure_compendium_browser_cache();
        }

        let categories: Vec<String> = if self.compendium_view_campaign_snapshots {
            let mut set = std::collections::BTreeSet::new();
            for s in &campaign_snapshots {
                if !s.category.is_empty() {
                    set.insert(s.category.clone());
                }
            }
            let list: Vec<String> = set.into_iter().collect();
            if !self.compendium_category_filter.is_empty()
                && !list.iter().any(|c| c == &self.compendium_category_filter)
            {
                self.compendium_category_filter.clear();
            }
            list
        } else {
            self.compendium_browser_cache.categories.clone()
        };

        let writable_actor_name = self
            .visible_actors()
            .into_iter()
            .find(|a| Some(a.id) == self.selected_actor_id && self.can_edit_actor(a))
            .or_else(|| {
                self.visible_actors()
                    .into_iter()
                    .find(|a| self.can_edit_actor(a))
            })
            .map(|a| a.name);
        let writable_vault_char_name = if !has_campaign && self.local_vault_view_open {
            let profile_id = self.active_vault_profile_id();
            let list = self.character_vault.list_for_profile(&profile_id);
            self.local_vault_selected_id
                .as_deref()
                .and_then(|id| list.iter().find(|c| c.id == id).copied())
                .or_else(|| list.first().copied())
                .map(|c| c.name.clone())
        } else {
            None
        };

        let mut filtered_snapshot_indices: Vec<usize> = Vec::new();
        let mut resolved_snapshot_entry: Option<(String, String, CompendiumEntry)> = None;
        let mut active_entry_meta: Option<ActiveCompendiumPreview> = None;

        if self.compendium_view_campaign_snapshots {
            let tokens: Vec<String> = self
                .compendium_search_input
                .split_whitespace()
                .map(str::to_ascii_lowercase)
                .collect();
            for (idx, snap) in campaign_snapshots.iter().enumerate() {
                if !self.compendium_category_filter.is_empty()
                    && !snap
                        .category
                        .eq_ignore_ascii_case(&self.compendium_category_filter)
                {
                    continue;
                }
                let hay = format!(
                    "{} {} {}",
                    snap.name.to_ascii_lowercase(),
                    snap.category.to_ascii_lowercase(),
                    snap.source_pack_id.to_ascii_lowercase()
                );
                if tokens.iter().all(|t| hay.contains(t.as_str())) {
                    filtered_snapshot_indices.push(idx);
                }
            }
            let selected_snapshot_idx = self
                .compendium_selected_key
                .as_deref()
                .and_then(|k| {
                    filtered_snapshot_indices
                        .iter()
                        .copied()
                        .find(|&idx| campaign_snapshots[idx].id == k)
                })
                .or_else(|| filtered_snapshot_indices.first().copied());
            if let Some(idx) = selected_snapshot_idx {
                let snap = &campaign_snapshots[idx];
                self.compendium_selected_key = Some(snap.id.clone());
                if let Some(entry) = self.resolve_cached_snapshot_preview(snap) {
                    resolved_snapshot_entry =
                        Some((snap.id.clone(), snap.source_pack_id.clone(), entry));
                }
            }
        } else {
            let entries = self.compendium_registry.entries();
            let chosen_idx = self
                .compendium_selected_key
                .as_deref()
                .and_then(|k| {
                    self.compendium_browser_cache.rows.iter().find_map(|row| match row {
                        CompendiumListRow::Entry { registry_index }
                            if entries[*registry_index].composite_key() == k =>
                        {
                            Some(*registry_index)
                        }
                        _ => None,
                    })
                })
                .or_else(|| {
                    self.compendium_browser_cache.rows.iter().find_map(|row| match row {
                        CompendiumListRow::Entry { registry_index } => Some(*registry_index),
                        _ => None,
                    })
                });
            if let Some(idx) = chosen_idx {
                let (key, pack_id, pack_name, edition, source) = {
                    let item = &entries[idx];
                    (
                        item.composite_key(),
                        item.pack_id.clone(),
                        item.pack_name.clone(),
                        item.edition.clone(),
                        item.source.clone(),
                    )
                };
                self.compendium_selected_key = Some(key);
                let resolved = self.resolve_cached_compendium_preview(idx);
                active_entry_meta = Some(ActiveCompendiumPreview {
                    pack_id,
                    pack_name,
                    edition,
                    source,
                    entry: resolved,
                });
            }
        }

        let mut open_manager = false;
        let mut add_campaign_target: Option<(String, CompendiumEntry)> = None;
        let mut add_character_target: Option<(String, CompendiumEntry)> = None;
        let mut remove_snapshot_id: Option<String> = None;

        let screen_rect = ctx.content_rect();
        let any_popup_open = egui::Popup::is_any_open(ctx);
        if !any_popup_open
            && self.pending_delete.is_none()
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            open = false;
        }
        let modal_w = (screen_rect.width() - 64.0).clamp(520.0, 920.0);
        let modal_h = (screen_rect.height() - 64.0).clamp(360.0, 660.0);
        let modal_rect =
            egui::Rect::from_center_size(screen_rect.center(), egui::vec2(modal_w, modal_h));
        let inner_w = (modal_w - f32::from(theme::MARGIN_CARD) * 2.0).max(240.0);
        let inner_h = (modal_h - f32::from(theme::MARGIN_CARD) * 2.0).max(200.0);

        let effective_system_id = (!self.compendium_browser_system_filter.is_empty())
            .then(|| self.compendium_browser_system_filter.clone());
        let effective_edition = if effective_system_id
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("dnd5e"))
            && !self.compendium_browser_edition_filter.is_empty()
        {
            Some(self.compendium_browser_edition_filter.clone())
        } else {
            None
        };

        egui::Area::new(egui::Id::new("compendium_browser_modal_overlay"))
            .kind(egui::UiKind::Modal)
            .order(egui::Order::Foreground)
            .fixed_pos(screen_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ctx.memory_mut(|m| m.set_modal_layer(ui.layer_id()));
                ui.set_clip_rect(screen_rect);
                let backdrop = ui.allocate_rect(screen_rect, egui::Sense::click_and_drag());
                ui.painter().rect_filled(
                    screen_rect,
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, 185),
                );
                if !any_popup_open
                    && backdrop.clicked()
                    && backdrop
                        .interact_pointer_pos()
                        .is_some_and(|p| !modal_rect.contains(p))
                {
                    open = false;
                }

                ui.scope_builder(egui::UiBuilder::new().max_rect(modal_rect), |ui| {
                    theme::card_frame().fill(theme::BG_PANEL).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(inner_w, inner_h));
                        ui.set_max_size(egui::vec2(inner_w, inner_h));

                        ui.horizontal(|ui| {
                            ui.label(theme::section_icon_title(
                                icons::SPARKLE,
                                "Compendium Browser",
                            ));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button(theme::icon_text(icons::X, "Close"))
                                        .on_hover_text("Close compendium browser (Esc)")
                                        .clicked()
                                    {
                                        open = false;
                                    }
                                    if ui
                                        .button(theme::icon_text(
                                            icons::FOLDER_OPEN,
                                            "Manage Packs",
                                        ))
                                        .clicked()
                                    {
                                        open_manager = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            let (header_sys, header_ed) = if self.compendium_view_campaign_snapshots {
                                (active_system_id.as_deref(), active_edition.as_deref())
                            } else {
                                (effective_system_id.as_deref(), effective_edition.as_deref())
                            };
                            let sys_label = header_sys
                                .map(system_display_name)
                                .unwrap_or_else(|| String::from("All Systems"));
                            let ed_label = header_ed
                                .map(dnd_edition_display_label)
                                .map(|l| format!(" · {l}"))
                                .unwrap_or_default();
                            ui.label(theme::muted(format!("Filter: {sys_label}{ed_label}")));
                            if has_campaign {
                                ui.separator();
                                ui.selectable_value(
                                    &mut self.compendium_view_campaign_snapshots,
                                    false,
                                    "Installed Packs",
                                );
                                ui.selectable_value(
                                    &mut self.compendium_view_campaign_snapshots,
                                    true,
                                    format!("Campaign Snapshots ({})", campaign_snapshots.len()),
                                );
                            }
                        });
                        ui.add_space(6.0);

                        let is_dnd_filter = self
                            .compendium_browser_system_filter
                            .eq_ignore_ascii_case("dnd5e");
                        ui.horizontal_wrapped(|ui| {
                            if !self.compendium_view_campaign_snapshots {
                                let total_all = self.compendium_registry.total_entries();
                                let selected_sys_label = if self.compendium_browser_system_filter.is_empty() {
                                    if total_all > 0 {
                                        format!("All Systems ({total_all})")
                                    } else {
                                        String::from("All Systems")
                                    }
                                } else {
                                    self.compendium_browser_cache
                                        .system_counts
                                        .iter()
                                        .find(|(id, _, _)| {
                                            id.eq_ignore_ascii_case(
                                                &self.compendium_browser_system_filter,
                                            )
                                        })
                                        .map(|(_, label, count)| format!("{label} ({count})"))
                                        .unwrap_or_else(|| {
                                            system_display_name(&self.compendium_browser_system_filter)
                                        })
                                };
                                egui::ComboBox::from_id_salt("compendium_browser_system_combo")
                                    .width(175.0)
                                    .selected_text(selected_sys_label)
                                    .show_ui(ui, |ui| {
                                        let all_label = if total_all > 0 {
                                            format!("All Systems ({total_all})")
                                        } else {
                                            String::from("All Systems")
                                        };
                                        if ui
                                            .selectable_value(
                                                &mut self.compendium_browser_system_filter,
                                                String::new(),
                                                all_label,
                                            )
                                            .changed()
                                        {
                                            self.compendium_browser_edition_filter.clear();
                                        }
                                        for (sys_id, sys_label, count) in
                                            &self.compendium_browser_cache.system_counts
                                        {
                                            let opt_label = if *count > 0 {
                                                format!("{sys_label} ({count})")
                                            } else {
                                                sys_label.clone()
                                            };
                                            if ui
                                                .selectable_value(
                                                    &mut self.compendium_browser_system_filter,
                                                    sys_id.clone(),
                                                    opt_label,
                                                )
                                                .changed()
                                                && !sys_id.eq_ignore_ascii_case("dnd5e")
                                            {
                                                self.compendium_browser_edition_filter.clear();
                                            }
                                        }
                                    });

                                if is_dnd_filter {
                                    let selected_ed_label =
                                        if self.compendium_browser_edition_filter.is_empty() {
                                            String::from("All Editions")
                                        } else {
                                            dnd_edition_display_label(
                                                &self.compendium_browser_edition_filter,
                                            )
                                        };
                                    egui::ComboBox::from_id_salt("compendium_browser_edition_combo")
                                        .width(145.0)
                                        .selected_text(selected_ed_label)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut self.compendium_browser_edition_filter,
                                                String::new(),
                                                "All Editions",
                                            );
                                            ui.selectable_value(
                                                &mut self.compendium_browser_edition_filter,
                                                String::from("2014"),
                                                "D&D 5e (2014)",
                                            );
                                            ui.selectable_value(
                                                &mut self.compendium_browser_edition_filter,
                                                String::from("2024"),
                                                "D&D 5.5e (2024)",
                                            );
                                        });
                                }
                            }

                            let selected_cat_label = if self.compendium_category_filter.is_empty() {
                                String::from("All Types")
                            } else {
                                compendium_category_display_label(&self.compendium_category_filter)
                            };
                            egui::ComboBox::from_id_salt("compendium_browser_category_combo")
                                .width(145.0)
                                .selected_text(selected_cat_label)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.compendium_category_filter,
                                        String::new(),
                                        "All Types",
                                    );
                                    for cat in &categories {
                                        ui.selectable_value(
                                            &mut self.compendium_category_filter,
                                            cat.clone(),
                                            compendium_category_display_label(cat),
                                        );
                                    }
                                });
                        });
                        ui.add_space(6.0);

                        let shown_count = if self.compendium_view_campaign_snapshots {
                            filtered_snapshot_indices.len()
                        } else {
                            self.compendium_browser_cache.entry_count
                        };
                        ui.horizontal(|ui| {
                            let count_text = format!("{shown_count} entries");
                            let search_w = (ui.available_width() - 92.0).max(160.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.compendium_search_input)
                                    .hint_text("Search name, tag, or summary...")
                                    .desired_width(search_w),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(theme::muted(count_text));
                                },
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);

                        let body_h = ui.available_height().max(160.0);
                        let two_col = ui.available_width() >= 580.0;
                        let list_h = if two_col { body_h } else { (body_h * 0.45).max(100.0) };
                        let preview_max_h = if two_col {
                            (body_h - 68.0).max(120.0)
                        } else {
                            (body_h * 0.55 - 64.0).max(100.0)
                        };
                        const ROW_H: f32 = 22.0;

                        if self.compendium_view_campaign_snapshots {
                            let draw_snapshot_list = |ui: &mut egui::Ui, selected_key: &mut Option<String>| {
                                let total_rows = filtered_snapshot_indices.len();
                                egui::ScrollArea::vertical()
                                    .id_salt("compendium_snapshot_list")
                                    .max_height(list_h)
                                    .auto_shrink([false, false])
                                    .show_rows(ui, ROW_H, total_rows, |ui, row_range| {
                                        if total_rows == 0 {
                                            ui.label(theme::muted(
                                                "No campaign snapshots match filter.",
                                            ));
                                            return;
                                        }
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                        for &snap_idx in &filtered_snapshot_indices[row_range] {
                                            let snap = &campaign_snapshots[snap_idx];
                                            let selected = selected_key.as_deref()
                                                == Some(snap.id.as_str());
                                            ui.allocate_ui_with_layout(
                                                egui::vec2(ui.available_width(), ROW_H),
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .selectable_label(
                                                            selected,
                                                            format!("{} [{}]", snap.name, snap.category),
                                                        )
                                                        .clicked()
                                                    {
                                                        *selected_key = Some(snap.id.clone());
                                                    }
                                                },
                                            );
                                        }
                                    });
                            };
                            let draw_snapshot_preview = |ui: &mut egui::Ui, add_target: &mut Option<(String, CompendiumEntry)>, remove_id: &mut Option<String>| {
                                if let Some((snap_id, source_pack_id, entry)) = &resolved_snapshot_entry {
                                    render_compendium_entry_preview(
                                        ui,
                                        entry,
                                        source_pack_id,
                                        None,
                                        None,
                                        preview_max_h,
                                    );
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        if let Some(char_name) = &writable_actor_name {
                                            if ui
                                                .add(theme::primary_button(
                                                    icons::PLUS,
                                                    "Add to Character",
                                                ))
                                                .on_hover_text(format!("Apply to '{char_name}'"))
                                                .clicked()
                                            {
                                                *add_target = Some((
                                                    source_pack_id.clone(),
                                                    entry.clone(),
                                                ));
                                            }
                                        }
                                        if !self.is_remote_player
                                            && ui
                                                .add(theme::danger_button(
                                                    icons::TRASH,
                                                    "Remove",
                                                ))
                                                .clicked()
                                        {
                                            *remove_id = Some(snap_id.clone());
                                        }
                                    });
                                } else {
                                    ui.label(theme::muted(
                                        "Select a snapshot to inspect details.",
                                    ));
                                }
                            };

                            if two_col {
                                ui.columns(2, |cols| {
                                    draw_snapshot_list(&mut cols[0], &mut self.compendium_selected_key);
                                    draw_snapshot_preview(
                                        &mut cols[1],
                                        &mut add_character_target,
                                        &mut remove_snapshot_id,
                                    );
                                });
                            } else {
                                draw_snapshot_list(ui, &mut self.compendium_selected_key);
                                ui.add_space(8.0);
                                ui.separator();
                                ui.add_space(6.0);
                                draw_snapshot_preview(
                                    ui,
                                    &mut add_character_target,
                                    &mut remove_snapshot_id,
                                );
                            }
                        } else {
                            let rows = &self.compendium_browser_cache.rows;
                            let entries = self.compendium_registry.entries();
                            let total_packs = self.compendium_registry.total_packs();
                            let total_rows = rows.len();

                            let draw_entry_list = |ui: &mut egui::Ui, selected_key: &mut Option<String>| {
                                egui::ScrollArea::vertical()
                                    .id_salt("compendium_entry_list")
                                    .max_height(list_h)
                                    .auto_shrink([false, false])
                                    .show_rows(ui, ROW_H, total_rows, |ui, row_range| {
                                        if total_rows == 0 {
                                            let hint = if total_packs == 0 {
                                                String::from(
                                                    "Import a compendium pack to browse entries.",
                                                )
                                            } else if let Some(sel) = effective_system_id.as_deref() {
                                                format!(
                                                    "No installed entries for {} match active filter.",
                                                    system_display_name(sel)
                                                )
                                            } else {
                                                String::from(
                                                    "No installed entries match active filter.",
                                                )
                                            };
                                            ui.label(theme::muted(hint));
                                            return;
                                        }

                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                        for row in &rows[row_range] {
                                            ui.allocate_ui_with_layout(
                                                egui::vec2(ui.available_width(), ROW_H),
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| match row {
                                                    CompendiumListRow::SystemHeader { label, count } => {
                                                        ui.strong(label);
                                                        ui.label(theme::muted(format!("({count})")));
                                                    }
                                                    CompendiumListRow::Entry { registry_index } => {
                                                        let item = &entries[*registry_index];
                                                        let key = item.composite_key();
                                                        let selected =
                                                            selected_key.as_deref() == Some(key.as_str());
                                                        if ui
                                                            .selectable_label(
                                                                selected,
                                                                format!(
                                                                    "{} [{}]",
                                                                    item.entry.name,
                                                                    item.entry.category
                                                                ),
                                                            )
                                                            .clicked()
                                                        {
                                                            *selected_key = Some(key);
                                                        }
                                                    }
                                                },
                                            );
                                        }
                                    });
                            };
                            let draw_entry_preview = |ui: &mut egui::Ui, add_campaign: &mut Option<(String, CompendiumEntry)>, add_char: &mut Option<(String, CompendiumEntry)>| {
                                if let Some(active) = &active_entry_meta {
                                    render_compendium_entry_preview(
                                        ui,
                                        &active.entry,
                                        &active.pack_name,
                                        active.edition.as_deref(),
                                        active.source.as_deref(),
                                        preview_max_h,
                                    );
                                    if has_campaign || writable_vault_char_name.is_some() {
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            if has_campaign
                                                && ui
                                                    .add(theme::secondary_accent_button(
                                                        icons::PLUS,
                                                        "Add to Campaign",
                                                    ))
                                                    .clicked()
                                            {
                                                *add_campaign = Some((
                                                    active.pack_id.clone(),
                                                    active.entry.clone(),
                                                ));
                                            }
                                            if let Some(char_name) = writable_actor_name
                                                .as_ref()
                                                .or(writable_vault_char_name.as_ref())
                                            {
                                                if ui
                                                    .add(theme::primary_button(
                                                        icons::PLUS,
                                                        "Add to Character",
                                                    ))
                                                    .on_hover_text(format!(
                                                        "Apply to '{char_name}'"
                                                    ))
                                                    .clicked()
                                                {
                                                    *add_char = Some((
                                                        active.pack_id.clone(),
                                                        active.entry.clone(),
                                                    ));
                                                }
                                            }
                                        });
                                    }
                                } else {
                                    ui.label(theme::muted(
                                        "Select an entry to inspect details.",
                                    ));
                                }
                            };

                            if two_col {
                                ui.columns(2, |cols| {
                                    draw_entry_list(&mut cols[0], &mut self.compendium_selected_key);
                                    draw_entry_preview(
                                        &mut cols[1],
                                        &mut add_campaign_target,
                                        &mut add_character_target,
                                    );
                                });
                            } else {
                                draw_entry_list(ui, &mut self.compendium_selected_key);
                                ui.add_space(8.0);
                                ui.separator();
                                ui.add_space(6.0);
                                draw_entry_preview(
                                    ui,
                                    &mut add_campaign_target,
                                    &mut add_character_target,
                                );
                            }
                        }
                    });
                });
            });

        self.compendium_browser_open = open;
        if open_manager {
            self.open_compendium_manager();
        }
        if let Some((pack_id, entry)) = add_campaign_target {
            let _ = self.add_compendium_entry_to_campaign(&pack_id, &entry);
        }
        if let Some((pack_id, entry)) = add_character_target {
            if has_campaign {
                let _ = self.add_compendium_entry_to_selected_character(&pack_id, &entry);
            } else if self.local_vault_view_open {
                let _ = self.add_compendium_entry_to_selected_vault_character(&pack_id, &entry);
            }
        }
        if let Some(snapshot_id) = remove_snapshot_id {
            let name = self
                .snapshot
                .as_ref()
                .and_then(|s| s.compendium_snapshots.iter().find(|c| c.id == snapshot_id))
                .map(|c| c.name.clone())
                .unwrap_or_else(|| String::from("Compendium snapshot"));
            self.pending_delete =
                Some(PendingDeleteAction::CampaignCompendiumSnapshot { snapshot_id, name });
        }
    }

    fn render_hud_overlays(&mut self, ctx: &egui::Context, canvas_rect: egui::Rect) {
        let canvas_width = canvas_rect.width().floor();
        let top_y = (canvas_rect.min.y + 14.0).floor();
        let left_x = (canvas_rect.min.x + 14.0).floor();
        let top_right_pos = egui::pos2((canvas_rect.max.x - 14.0).floor(), top_y);
        let right_max_w = (canvas_width - 28.0).max(160.0);
        let mut copy_button_rect: Option<egui::Rect> = None;
        let mut copy_button_hovered = false;

        let right_area = egui::Area::new(egui::Id::new("hud_top_right"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(top_right_pos)
            .show(ctx, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.set_max_width(right_max_w);
                theme::hud_pill_frame().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.horizontal(|ui| {
                        if self.is_remote_player {
                            let active = self.user_profiles.active();
                            let active_color = canvas::parse_hex_color(&active.accent_color);
                            ui.label(
                                egui::RichText::new("● CONNECTED")
                                    .size(11.5)
                                    .color(theme::STATUS_OK)
                                    .strong(),
                            );
                            ui.label(egui::RichText::new("●").size(10.0).color(active_color));
                            ui.add(egui::Label::new(theme::muted(&active.display_name)).truncate());
                            if !self.peers.is_empty() {
                                ui.label(theme::muted_icon(
                                    icons::USERS,
                                    &self.peers.len().to_string(),
                                ));
                            }
                            if ui
                                .add(theme::danger_button(icons::SIGN_OUT, "Leave"))
                                .clicked()
                            {
                                self.pending_return_to_launcher = true;
                                ctx.request_repaint();
                            }
                        } else if self.net.is_hosting() {
                            ui.label(
                                egui::RichText::new("● LIVE")
                                    .size(11.5)
                                    .color(theme::STATUS_OK)
                                    .strong(),
                            );
                            if let Some(ticket) = &self.host_ticket {
                                let copy_resp = ui.button(theme::icon_text(icons::COPY, "Copy ID"));
                                copy_button_rect = Some(copy_resp.rect);
                                copy_button_hovered = copy_resp.hovered();
                                if copy_resp.clicked() {
                                    ctx.copy_text(ticket.clone());
                                    self.status_message = String::from("Lobby ID copied.");
                                }
                            }
                            ui.label(theme::muted_icon(
                                icons::USERS,
                                &self.peers.len().to_string(),
                            ));
                            if ui
                                .add(theme::danger_button(icons::STOP, "Stop"))
                                .clicked()
                            {
                                self.stop_hosting();
                            }
                        } else if ui
                            .add(theme::secondary_accent_button(
                                icons::BROADCAST,
                                "Host Lobby",
                            ))
                            .clicked()
                        {
                            self.start_hosting();
                        }

                        ui.separator();
                        let toggle_label = if self.drawer_open {
                            theme::icon_text(icons::SIDEBAR_SIMPLE, "Hide")
                        } else {
                            theme::icon_text(icons::SIDEBAR_SIMPLE, "Panel")
                        };
                        if ui
                            .selectable_label(self.drawer_open, toggle_label)
                            .on_hover_text("Toggle right inspector & dice drawer")
                            .clicked()
                        {
                            self.drawer_open = !self.drawer_open;
                        }
                    });
                });
            });

        let right_rect = right_area.response.rect;
        let row1_budget = (right_rect.left() - left_x - 10.0).floor();
        if self.hud_two_row {
            if row1_budget >= 280.0 {
                self.hud_two_row = false;
            }
        } else if row1_budget < 260.0 {
            self.hud_two_row = true;
        }
        let two_row = self.hud_two_row;
        let (top_left_pos, left_max_w) = if !two_row {
            (egui::pos2(left_x, top_y), row1_budget)
        } else {
            (
                egui::pos2(left_x, (right_rect.bottom() + 8.0).floor()),
                (canvas_width - 28.0).max(120.0),
            )
        };
        let inner_left_max = (left_max_w - theme::hud_pill_frame().inner_margin.sum().x).max(80.0);
        let actions_reserve = if self.is_remote_player { 64.0 } else { 160.0 };
        if self.hud_show_status {
            if inner_left_max < 380.0 {
                self.hud_show_status = false;
            }
        } else if inner_left_max >= 400.0 {
            self.hud_show_status = true;
        }
        let show_status = self.hud_show_status;
        let title_cap = if show_status {
            ((inner_left_max - actions_reserve) * 0.55).max(80.0)
        } else {
            (inner_left_max - actions_reserve).max(80.0)
        };

        let left_area = egui::Area::new(egui::Id::new("hud_top_left"))
            .order(egui::Order::Foreground)
            .fixed_pos(top_left_pos)
            .show(ctx, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.set_max_width(left_max_w);
                theme::hud_pill_frame().show(ui, |ui| {
                    ui.set_max_width(inner_left_max);
                    ui.horizontal(|ui| {
                        let name = self
                            .snapshot
                            .as_ref()
                            .map(|s| s.metadata.name.as_str())
                            .unwrap_or("Session");
                        ui.scope(|ui| {
                            ui.set_max_width(title_cap);
                            ui.add(egui::Label::new(theme::section_title(name)).truncate())
                                .on_hover_text(&self.status_message);
                        });
                        if self.is_remote_player {
                            ui.label(
                                egui::RichText::new("PLAYER")
                                    .size(11.0)
                                    .color(theme::ACCENT_SAPPHIRE)
                                    .strong(),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new("GM")
                                    .size(11.0)
                                    .color(theme::ACCENT_BRASS)
                                    .strong(),
                            );
                        }
                        if !self.is_remote_player
                            && ui
                                .button(theme::icon_text(icons::SIGN_OUT, "Main Menu"))
                                .on_hover_text("Return to Launcher")
                                .clicked()
                        {
                            self.pending_return_to_launcher = true;
                            ctx.request_repaint();
                        }
                        if let Some(pending) = &self.pending_map_import {
                            let label = format!(
                                "Processing '{}' ({})",
                                pending.display_name,
                                pending.current_stage().label()
                            );
                            ui.separator();
                            ui.add(egui::Spinner::new());
                            ui.label(theme::muted(label));
                            if ui
                                .add(theme::small_button("Cancel"))
                                .on_hover_text("Cancel background map import")
                                .clicked()
                            {
                                self.cancel_map_import();
                            }
                        } else if self.is_decoding_map_texture() {
                            ui.separator();
                            ui.add(egui::Spinner::new());
                            ui.label(theme::muted("Loading map..."));
                            if ui
                                .add(theme::small_button("Cancel"))
                                .on_hover_text("Cancel background battlemap decoding")
                                .clicked()
                            {
                                self.cancel_map_decode();
                            }
                        }
                        if show_status {
                            ui.separator();
                            ui.add(egui::Label::new(theme::muted(&self.status_message)).truncate())
                                .on_hover_text(&self.status_message);
                        }
                    });
                });
            });

        self.render_dice_log_bar(
            ctx,
            canvas_rect,
            right_rect,
            left_area.response.rect,
            two_row,
        );

        if copy_button_hovered {
            self.lobby_id_popup_open = true;
        }
        if self.lobby_id_popup_open {
            if let (Some(btn_rect), Some(ticket)) = (copy_button_rect, self.host_ticket.clone()) {
                self.lobby_id_popup_open = render_copy_id_popup(
                    ctx,
                    "lobby_id_hover_popup",
                    canvas_rect,
                    btn_rect,
                    copy_button_hovered,
                    "Lobby ID (select & copy manually)",
                    &ticket,
                );
            } else {
                self.lobby_id_popup_open = false;
            }
        }

        let bottom_center_pos = egui::pos2(
            canvas_rect.center().x.floor(),
            (canvas_rect.max.y - 14.0).floor(),
        );
        egui::Area::new(egui::Id::new("hud_bottom_tools"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(bottom_center_pos)
            .show(ctx, |ui| {
                theme::hud_pill_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.canvas.tool,
                            CanvasTool::Select,
                            theme::icon_text(icons::CURSOR, "Select"),
                        );
                        ui.selectable_value(
                            &mut self.canvas.tool,
                            CanvasTool::Ruler,
                            theme::icon_text(icons::RULER, "Ruler"),
                        );
                        ui.checkbox(
                            &mut self.canvas.snap_to_grid,
                            theme::icon_text(icons::MAGNET, "Snap"),
                        );
                        if self.canvas.tool == CanvasTool::Ruler && self.canvas.snap_to_grid {
                            let target_label = match self.canvas.ruler_snap_mode {
                                RulerSnapMode::Center => "Center",
                                RulerSnapMode::Vertex => "Vertex",
                            };
                            if ui
                                .button(target_label)
                                .on_hover_text(
                                    "Ruler snap target: Center or Vertex (hold Shift to toggle temporarily, Alt for free measure).",
                                )
                                .clicked()
                            {
                                self.canvas.ruler_snap_mode = match self.canvas.ruler_snap_mode {
                                    RulerSnapMode::Center => RulerSnapMode::Vertex,
                                    RulerSnapMode::Vertex => RulerSnapMode::Center,
                                };
                            }
                        }
                        ui.separator();
                        let detected_label = match self.canvas.effective_input_device() {
                            DetectedInputDevice::Trackpad => "Trackpad",
                            DetectedInputDevice::Mouse => "Mouse",
                        };
                        let (mode_label, mode_hint) = match self.canvas.input_mode {
                            CanvasInputMode::Auto => (
                                format!("Auto ({detected_label})"),
                                "Auto-detects Trackpad pan vs Mouse wheel zoom per gesture. Click to force Trackpad.",
                            ),
                            CanvasInputMode::Trackpad => (
                                String::from("Trackpad"),
                                "Trackpad: two-finger scroll pans; pinch or Ctrl/Cmd+scroll zooms. Click to force Mouse.",
                            ),
                            CanvasInputMode::Mouse => (
                                String::from("Mouse"),
                                "Mouse: scroll wheel zooms around cursor. Click to switch to Auto detection.",
                            ),
                        };
                        if ui
                            .button(theme::icon_text(icons::CURSOR, &mode_label))
                            .on_hover_text(mode_hint)
                            .clicked()
                        {
                            self.canvas.input_mode = match self.canvas.input_mode {
                                CanvasInputMode::Auto => CanvasInputMode::Trackpad,
                                CanvasInputMode::Trackpad => CanvasInputMode::Mouse,
                                CanvasInputMode::Mouse => CanvasInputMode::Auto,
                            };
                        }
                        ui.separator();
                        ui.label(theme::mono(format!("{:.0}%", self.canvas.camera.zoom * 100.0)));
                        if ui
                            .button(theme::icon_text(icons::ARROWS_IN, "Reset"))
                            .clicked()
                        {
                            let map_size = self.canvas.map_texture.as_ref().map(|m| m.size);
                            self.canvas.camera.reset(map_size);
                            self.camera_dirty_since = Some(0.0);
                            self.flush_active_scene_camera();
                        }
                    });
                });
            });
    }

    fn render_dice_log_bar(
        &mut self,
        ctx: &egui::Context,
        canvas_rect: egui::Rect,
        right_rect: egui::Rect,
        left_rect: egui::Rect,
        two_row: bool,
    ) {
        let dice_top_y = if !two_row {
            (right_rect.bottom() + 8.0).floor()
        } else {
            (left_rect
                .bottom()
                .max(right_rect.bottom() + 8.0 + right_rect.height())
                + 8.0)
                .floor()
        };
        let frame_margin_x = theme::hud_pill_frame().total_margin().sum().x;
        let bar_w = (canvas_rect.width() - 28.0 - frame_margin_x)
            .clamp(180.0, 310.0)
            .floor();
        let max_body_h = (canvas_rect.max.y - dice_top_y - 120.0).max(80.0);
        let bar_left = (canvas_rect.max.x - 14.0 - (bar_w + frame_margin_x))
            .max(canvas_rect.min.x + 14.0)
            .floor();
        let pos = egui::pos2(bar_left, dice_top_y);
        let mut roll_triggered = false;

        egui::Area::new(egui::Id::new("hud_dice_log_bar"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                theme::hud_pill_frame().show(ui, |ui| {
                    ui.set_width(bar_w);
                    theme::action_row(ui, |ui| {
                        let (caret_icon, caret_hint) = if self.dice_log_expanded {
                            (icons::CARET_UP, "Collapse session log")
                        } else {
                            (icons::CARET_DOWN, "Expand session log")
                        };
                        if ui
                            .button(theme::icon_text(caret_icon, ""))
                            .on_hover_text(caret_hint)
                            .clicked()
                        {
                            self.dice_log_expanded = !self.dice_log_expanded;
                        }
                        if ui
                            .add(theme::primary_button(icons::DICE_FIVE, "Roll"))
                            .clicked()
                        {
                            roll_triggered = true;
                        }
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.dice_input)
                                .hint_text("e.g. 2d20kh1+5")
                                .font(egui::FontId::monospace(12.5))
                                .desired_width(ui.available_width()),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            roll_triggered = true;
                        }
                    });

                    if !self.dice_log_expanded {
                        if let Some(last) = self.snapshot.as_ref().and_then(|s| s.log_entries.last())
                        {
                            ui.add_space(4.0);
                            render_log_entry_contents(ui, last, true);
                        } else {
                            ui.add_space(4.0);
                            ui.label(theme::muted("No session log entries yet."));
                        }
                    } else {
                        if !self.is_remote_player {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(theme::muted("Actor"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.actor_input)
                                        .hint_text("GM")
                                        .desired_width(ui.available_width()),
                                );
                            });
                        }
                        ui.add_space(4.0);
                        if let Some(snap) = &self.snapshot {
                            if snap.log_entries.is_empty() {
                                ui.label(theme::muted("No session log entries yet."));
                            } else {
                                egui::ScrollArea::vertical()
                                    .id_salt("hud_dice_log_scroll")
                                    .min_scrolled_height(max_body_h.min(240.0))
                                    .max_height(max_body_h)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for entry in snap.log_entries.iter().rev() {
                                            theme::show_full_width_subcard(ui, |ui| {
                                                render_log_entry_contents(ui, entry, false);
                                            });
                                            ui.add_space(4.0);
                                        }
                                    });
                            }
                        }
                    }
                });
            });

        if roll_triggered {
            self.submit_roll();
        }
    }

    fn render_scene_controls(&mut self, ui: &mut egui::Ui) {
        if self.is_remote_player {
            return;
        }
        let mut scene_changed = false;
        let mut spawn_clicked = false;
        let map_count = self
            .snapshot
            .as_ref()
            .map(|s| s.scenes.len())
            .unwrap_or(0);
        let active_info = self
            .snapshot
            .as_ref()
            .and_then(|s| s.active_scene())
            .map(|s| (s.name.clone(), s.map_kind));

        theme::show_full_width_subcard(ui, |ui| {
            ui.label(theme::section_icon_title(
                icons::GRID_FOUR,
                "Scene & Tokens",
            ));
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                if ui
                    .add(theme::secondary_accent_button(
                        icons::MAP_TRIFOLD,
                        &format!("Maps ({map_count})"),
                    ))
                    .on_hover_text("Open World and Zone maps popup with compressed previews")
                    .clicked()
                {
                    self.maps_popup_open = !self.maps_popup_open;
                }
                if let Some((name, kind)) = &active_info {
                    let short_name = shorten_map_name(name, 16);
                    ui.label(
                        egui::RichText::new(&short_name)
                            .size(12.0)
                            .color(theme::TEXT_PRIMARY),
                    )
                    .on_hover_text(name);
                    ui.label(
                        egui::RichText::new(format!("· {}", kind.label()))
                            .size(12.0)
                            .color(theme::TEXT_MUTED),
                    );
                }
            });
            ui.separator();

            if let Some(scene) = self.snapshot.as_mut().and_then(|s| s.active_scene_mut()) {
                if scene.map_kind == MapKind::World {
                    ui.label(theme::muted("World Map (gridless)"));
                } else {
                    ui.horizontal(|ui| {
                        ui.label(theme::muted("Grid"));
                        for (kind, label) in [(GridKind::Square, "Square"), (GridKind::Hex, "Hex")] {
                            if ui.selectable_value(&mut scene.grid_kind, kind, label).changed() {
                                scene_changed = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(theme::muted("Cell"));
                        if ui
                            .add(egui::DragValue::new(&mut scene.grid_size).range(16.0..=256.0))
                            .changed()
                        {
                            scene_changed = true;
                        }
                        ui.label(theme::muted("Offset"));
                        if ui
                            .add(egui::DragValue::new(&mut scene.grid_offset_x).speed(1.0))
                            .changed()
                        {
                            scene_changed = true;
                        }
                        if ui
                            .add(egui::DragValue::new(&mut scene.grid_offset_y).speed(1.0))
                            .changed()
                        {
                            scene_changed = true;
                        }
                    });
                }
                ui.separator();
            }

            theme::action_row(ui, |ui| {
                if ui
                    .add(theme::primary_button(icons::PLUS, "Token"))
                    .clicked()
                {
                    spawn_clicked = true;
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_token_label)
                        .hint_text("Token")
                        .desired_width(ui.available_width()),
                );
            });
        });

        if scene_changed {
            if let (Some(store), Some(snap)) = (&self.store, &self.snapshot) {
                if let Some(scene) = snap.active_scene() {
                    if let Err(err) = store.update_scene(scene) {
                        self.status_message = format!("Scene save error: {err}");
                    } else if self.net.is_hosting() {
                        self.net
                            .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                        self.net.send_host(HostCommand::Broadcast(
                            ServerBroadcast::SceneUpdated {
                                scene: scene.clone(),
                                active_asset: None,
                            },
                        ));
                    }
                }
            }
        }
        if spawn_clicked {
            self.spawn_token();
        }
    }

    fn render_maps_popup(&mut self, ctx: &egui::Context) {
        if self.is_remote_player {
            self.maps_popup_open = false;
            return;
        }
        let Some(snap) = &self.snapshot else {
            self.maps_popup_open = false;
            return;
        };

        #[derive(Clone)]
        struct MapPopupEntry {
            id: i64,
            name: String,
            map_kind: MapKind,
            grid_kind: GridKind,
            grid_size: f32,
            map_asset_hash: Option<String>,
            token_count: usize,
            is_active: bool,
        }

        let active_id = snap.active_scene().map(|s| s.id);
        let can_delete = snap.scenes.len() > 1;
        let entries: Vec<MapPopupEntry> = snap
            .scenes
            .iter()
            .map(|scene| MapPopupEntry {
                id: scene.id,
                name: scene.name.clone(),
                map_kind: scene.map_kind,
                grid_kind: scene.grid_kind,
                grid_size: scene.grid_size,
                map_asset_hash: scene.map_asset_hash.clone(),
                token_count: snap.tokens.iter().filter(|t| t.scene_id == scene.id).count(),
                is_active: Some(scene.id) == active_id,
            })
            .collect();

        let hashes: Vec<String> = entries
            .iter()
            .filter_map(|e| e.map_asset_hash.clone())
            .collect();
        self.queue_missing_map_thumbnails(hashes);
        for entry in &entries {
            self.map_rename_drafts
                .entry(entry.id)
                .or_insert_with(|| entry.name.clone());
        }

        let mut open = self.maps_popup_open;
        let mut browse_requested = false;
        let mut add_requested = false;
        let mut cancel_import_requested = false;
        let mut clear_import_error = false;
        let mut display_scene_id: Option<i64> = None;
        let mut rename_request: Option<(i64, String)> = None;
        let mut delete_scene_id: Option<i64> = None;

        let pending_import_view: Option<(String, MapKind, Option<i64>, &'static str)> =
            self.pending_map_import.as_ref().map(|p| {
                (
                    p.display_name.clone(),
                    p.map_kind,
                    p.replace_scene_id,
                    p.current_stage().label(),
                )
            });
        let import_error = self.map_import_error.clone();

        let screen_rect = ctx.content_rect();
        if self.pending_delete.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        let modal_w = (screen_rect.width() - 64.0).clamp(360.0, 760.0);
        let modal_h = (screen_rect.height() - 64.0).clamp(320.0, 640.0);
        let modal_rect =
            egui::Rect::from_center_size(screen_rect.center(), egui::vec2(modal_w, modal_h));
        let inner_w = (modal_w - f32::from(theme::MARGIN_CARD) * 2.0).max(240.0);
        let inner_h = (modal_h - f32::from(theme::MARGIN_CARD) * 2.0).max(200.0);

        egui::Area::new(egui::Id::new("campaign_maps_modal_overlay"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen_rect.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen_rect);
                let backdrop = ui.allocate_rect(screen_rect, egui::Sense::click_and_drag());
                ui.painter().rect_filled(
                    screen_rect,
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, 185),
                );
                if backdrop.clicked()
                    && backdrop
                        .interact_pointer_pos()
                        .is_some_and(|p| !modal_rect.contains(p))
                {
                    open = false;
                }

                ui.scope_builder(egui::UiBuilder::new().max_rect(modal_rect), |ui| {
                    theme::card_frame().fill(theme::BG_PANEL).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(inner_w, inner_h));
                        ui.set_max_size(egui::vec2(inner_w, inner_h));

                        ui.horizontal(|ui| {
                            ui.label(theme::section_icon_title(
                                icons::MAP_TRIFOLD,
                                "Campaign Maps",
                            ));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .button(theme::icon_text(icons::X, "Close"))
                                        .on_hover_text("Close maps menu (Esc)")
                                        .clicked()
                                    {
                                        open = false;
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);

                        theme::show_full_width_subcard(ui, |ui| {
                            ui.label(theme::section_icon_title(icons::PLUS, "Add Map"));
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(theme::muted("Type"));
                                ui.selectable_value(
                                    &mut self.new_map_kind_input,
                                    MapKind::World,
                                    "World Map (Gridless)",
                                );
                                ui.selectable_value(
                                    &mut self.new_map_kind_input,
                                    MapKind::Zone,
                                    "Zone Map (Gridded)",
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label(theme::muted("Name"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_map_name_input)
                                        .hint_text("Optional map name (defaults from file)")
                                        .desired_width(ui.available_width()),
                                );
                            });
                            let importing = pending_import_view.is_some();
                            theme::action_row(ui, |ui| {
                                let add_label = if importing { "Importing..." } else { "Add Map" };
                                if ui
                                    .add_enabled(
                                        !importing,
                                        theme::primary_button(icons::IMAGE, add_label),
                                    )
                                    .clicked()
                                {
                                    add_requested = true;
                                }
                                let browsing = self.pending_map_file_pick.is_some();
                                let browse_label = if browsing { "Browsing..." } else { "Browse..." };
                                if ui
                                    .add_enabled(
                                        !browsing && !importing,
                                        theme::secondary_accent_button(
                                            icons::FOLDER_OPEN,
                                            browse_label,
                                        ),
                                    )
                                    .on_hover_text("Choose map image from OS file explorer")
                                    .clicked()
                                {
                                    browse_requested = true;
                                }
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.map_path_input)
                                        .hint_text("Map image path or drop image onto window")
                                        .desired_width(ui.available_width()),
                                );
                                if !importing
                                    && resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    add_requested = true;
                                }
                            });
                            if let Some(err) = &import_error {
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(err).color(theme::STATUS_DANGER));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.add(theme::small_button("Dismiss")).clicked() {
                                                clear_import_error = true;
                                            }
                                        },
                                    );
                                });
                            }
                            ui.label(theme::muted(
                                "World Maps stay gridless (continents, states, towns). Zone Maps carry a combat grid.",
                            ));
                        });

                        ui.add_space(8.0);
                        let scroll_h = ui.available_height().max(120.0);
                        egui::ScrollArea::vertical()
                            .id_salt("maps_popup_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (kind, heading, empty_msg) in [
                                    (
                                        MapKind::World,
                                        "World Maps (Gridless)",
                                        "No World Maps added yet.",
                                    ),
                                    (
                                        MapKind::Zone,
                                        "Zone Maps (Gridded)",
                                        "No Zone Maps added yet.",
                                    ),
                                ] {
                                    let group: Vec<&MapPopupEntry> =
                                        entries.iter().filter(|e| e.map_kind == kind).collect();
                                    let pending_add = pending_import_view
                                        .as_ref()
                                        .filter(|(_, k, replace_id, _)| {
                                            *k == kind && replace_id.is_none()
                                        });
                                    let count_label = if pending_add.is_some() {
                                        format!("{heading} ({} + 1 processing)", group.len())
                                    } else {
                                        format!("{heading} ({})", group.len())
                                    };
                                    ui.label(theme::section_icon_title(
                                        icons::MAP_TRIFOLD,
                                        &count_label,
                                    ));
                                    ui.add_space(4.0);
                                    if let Some((name, map_kind, _, stage_label)) = pending_add {
                                        theme::show_full_width_subcard(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let thumb_size = egui::vec2(72.0, 48.0);
                                                let (thumb_rect, _) = ui.allocate_exact_size(
                                                    thumb_size,
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    thumb_rect,
                                                    egui::CornerRadius::same(
                                                        theme::RADIUS_CONTROL,
                                                    ),
                                                    theme::BG_INPUT,
                                                );
                                                ui.painter().rect_stroke(
                                                    thumb_rect,
                                                    egui::CornerRadius::same(
                                                        theme::RADIUS_CONTROL,
                                                    ),
                                                    egui::Stroke::new(
                                                        1.0_f32,
                                                        theme::ACCENT_BRASS,
                                                    ),
                                                    egui::StrokeKind::Middle,
                                                );
                                                ui.place(
                                                    thumb_rect,
                                                    egui::Spinner::new().size(20.0),
                                                );

                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(name)
                                                            .strong()
                                                            .color(theme::TEXT_PRIMARY),
                                                    );
                                                    ui.label(theme::muted(format!(
                                                        "{} • {}",
                                                        map_kind.label(),
                                                        stage_label
                                                    )));
                                                });

                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if ui
                                                            .add(theme::small_button("Cancel"))
                                                            .on_hover_text(
                                                                "Cancel background map import",
                                                            )
                                                            .clicked()
                                                        {
                                                            cancel_import_requested = true;
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                        ui.add_space(4.0);
                                    }
                                    if group.is_empty() && pending_add.is_none() {
                                        ui.label(theme::muted(empty_msg));
                                    } else {
                                        for entry in group {
                                            let pending_replace_stage = pending_import_view
                                                .as_ref()
                                                .filter(|(_, _, replace_id, _)| {
                                                    *replace_id == Some(entry.id)
                                                })
                                                .map(|(_, _, _, s)| *s);
                                            theme::show_full_width_subcard(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    let thumb_size = egui::vec2(72.0, 48.0);
                                                    let (thumb_rect, _) = ui.allocate_exact_size(
                                                        thumb_size,
                                                        egui::Sense::hover(),
                                                    );
                                                    let border_color = if entry.is_active
                                                        || pending_replace_stage.is_some()
                                                    {
                                                        theme::ACCENT_BRASS
                                                    } else {
                                                        theme::BORDER_SUBTLE
                                                    };
                                                    ui.painter().rect_filled(
                                                        thumb_rect,
                                                        egui::CornerRadius::same(theme::RADIUS_CONTROL),
                                                        theme::BG_INPUT,
                                                    );
                                                    ui.painter().rect_stroke(
                                                        thumb_rect,
                                                        egui::CornerRadius::same(theme::RADIUS_CONTROL),
                                                        egui::Stroke::new(1.0_f32, border_color),
                                                        egui::StrokeKind::Middle,
                                                    );
                                                    let thumb_loading = entry
                                                        .map_asset_hash
                                                        .as_deref()
                                                        .is_some_and(|h| self.is_decoding_thumbnail(h));
                                                    if pending_replace_stage.is_some()
                                                        || thumb_loading
                                                    {
                                                        ui.place(
                                                            thumb_rect,
                                                            egui::Spinner::new().size(20.0),
                                                        );
                                                    } else if let Some(cached) = entry
                                                        .map_asset_hash
                                                        .as_deref()
                                                        .and_then(|h| {
                                                            self.canvas.map_thumbnails.get(h)
                                                        })
                                                    {
                                                        let fit = fit_thumbnail_size(
                                                            cached.size,
                                                            thumb_size.x - 4.0,
                                                            thumb_size.y - 4.0,
                                                        );
                                                        let img_rect = egui::Rect::from_center_size(
                                                            thumb_rect.center(),
                                                            fit,
                                                        );
                                                        ui.painter().image(
                                                            cached.texture.id(),
                                                            img_rect,
                                                            egui::Rect::from_min_max(
                                                                egui::Pos2::ZERO,
                                                                egui::Pos2::new(1.0, 1.0),
                                                            ),
                                                            egui::Color32::WHITE,
                                                        );
                                                    } else {
                                                        ui.painter().text(
                                                            thumb_rect.center(),
                                                            egui::Align2::CENTER_CENTER,
                                                            "No Image",
                                                            egui::FontId::proportional(10.5),
                                                            theme::TEXT_MUTED,
                                                        );
                                                    }

                                                    ui.vertical(|ui| {
                                                        let draft = self
                                                            .map_rename_drafts
                                                            .entry(entry.id)
                                                            .or_insert_with(|| entry.name.clone());
                                                        let dirty = draft.trim() != entry.name;
                                                        ui.horizontal(|ui| {
                                                            let name_w =
                                                                if dirty { 200.0 } else { 260.0 };
                                                            let name_resp = ui.add(
                                                                egui::TextEdit::singleline(draft)
                                                                    .desired_width(name_w),
                                                            );
                                                            let submitted = name_resp.lost_focus()
                                                                && ui.input(|i| {
                                                                    i.key_pressed(egui::Key::Enter)
                                                                });
                                                            if dirty
                                                                && (submitted
                                                                    || ui
                                                                        .add(theme::small_button("Rename"))
                                                                        .clicked())
                                                            {
                                                                rename_request = Some((
                                                                    entry.id,
                                                                    draft.clone(),
                                                                ));
                                                            }
                                                        });
                                                        let grid_summary = match entry.map_kind {
                                                            MapKind::World => {
                                                                String::from("Gridless")
                                                            }
                                                            MapKind::Zone => match entry.grid_kind {
                                                                GridKind::Hex => format!(
                                                                    "Hex {:.0}px",
                                                                    entry.grid_size
                                                                ),
                                                                _ => format!(
                                                                    "Square {:.0}px",
                                                                    entry.grid_size
                                                                ),
                                                            },
                                                        };
                                                        let tok_word = if entry.token_count == 1 {
                                                            "token"
                                                        } else {
                                                            "tokens"
                                                        };
                                                        let subtitle = match pending_replace_stage {
                                                            Some(stage_label) => format!(
                                                                "{} • {} • {} {tok_word} • Processing: {stage_label}",
                                                                entry.map_kind.label(),
                                                                grid_summary,
                                                                entry.token_count
                                                            ),
                                                            None => format!(
                                                                "{} • {} • {} {tok_word}",
                                                                entry.map_kind.label(),
                                                                grid_summary,
                                                                entry.token_count
                                                            ),
                                                        };
                                                        ui.label(theme::muted(subtitle));
                                                    });

                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            let del_resp = ui
                                                                .add_enabled(
                                                                    can_delete,
                                                                    theme::danger_button(
                                                                        icons::TRASH,
                                                                        "",
                                                                    ),
                                                                )
                                                                .on_hover_text(if can_delete {
                                                                    "Delete map and its tokens"
                                                                } else {
                                                                    "Cannot delete the last remaining map"
                                                                });
                                                            if del_resp.clicked() {
                                                                delete_scene_id = Some(entry.id);
                                                            }
                                                            if entry.is_active {
                                                                ui.label(
                                                                    egui::RichText::new(
                                                                        "Displayed",
                                                                    )
                                                                    .size(12.0)
                                                                    .color(theme::STATUS_OK)
                                                                    .strong(),
                                                                );
                                                            } else if ui
                                                                .add(theme::secondary_accent_button(
                                                                    icons::PLAY,
                                                                    "Display",
                                                                ))
                                                                .clicked()
                                                            {
                                                                display_scene_id = Some(entry.id);
                                                            }
                                                            if pending_replace_stage.is_some()
                                                                && ui
                                                                    .add(theme::small_button(
                                                                        "Cancel",
                                                                    ))
                                                                    .on_hover_text(
                                                                        "Cancel background map import",
                                                                    )
                                                                    .clicked()
                                                            {
                                                                cancel_import_requested = true;
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                            ui.add_space(4.0);
                                        }
                                    }
                                    ui.add_space(8.0);
                                }
                            });
                    });
                });
            });

        self.maps_popup_open = open;
        if cancel_import_requested {
            self.cancel_map_import();
        }
        if clear_import_error {
            self.map_import_error = None;
        }
        if browse_requested {
            self.open_map_file_picker();
        }
        if add_requested {
            let path = self.map_path_input.trim().trim_matches('"').to_string();
            if path.is_empty() {
                let msg = String::from(
                    "Enter a map image path or drop an image file onto the window.",
                );
                self.map_import_error = Some(msg.clone());
                self.status_message = msg;
            } else {
                self.add_map_from_path(Path::new(&path), self.new_map_kind_input);
            }
        }
        if let Some((scene_id, new_name)) = rename_request {
            self.rename_scene(scene_id, &new_name);
        }
        if let Some(scene_id) = display_scene_id {
            self.maps_popup_open = false;
            self.select_active_scene(scene_id);
        }
        if let Some(scene_id) = delete_scene_id {
            if let Some((name, token_count)) = entries
                .iter()
                .find(|e| e.id == scene_id)
                .map(|e| (e.name.clone(), e.token_count))
            {
                self.pending_delete = Some(PendingDeleteAction::CampaignScene {
                    scene_id,
                    name,
                    token_count,
                });
            }
        }
    }

    fn render_side_panel(&mut self, ui: &mut egui::Ui) {
        if !self.peers.is_empty() {
            theme::show_full_width_subcard(ui, |ui| {
                ui.label(theme::section_icon_title(
                    icons::USERS,
                    &format!("Lobby Peers ({})", self.peers.len()),
                ));
                ui.add_space(4.0);
                for peer in &self.peers {
                    ui.horizontal(|ui| {
                        let (badge, color) = if peer.is_gm {
                            ("GM", theme::ACCENT_BRASS)
                        } else {
                            ("Player", canvas::parse_hex_color(&peer.accent_color))
                        };
                        ui.label(egui::RichText::new("●").size(10.0).color(color));
                        ui.label(&peer.nickname)
                            .on_hover_text(format!("Peer ID: {}", peer.id));
                        ui.label(egui::RichText::new(badge).size(11.0).color(color));
                    });
                }
            });
            ui.add_space(8.0);
        }

        if self.is_remote_player {
            self.render_characters_tab(ui);
        } else {
            theme::show_full_width_subcard(ui, |ui| {
                ui.columns(2, |cols| {
                    if cols[0]
                        .selectable_label(
                            self.drawer_tab == DrawerTab::Play,
                            theme::icon_text(icons::GRID_FOUR, "Play"),
                        )
                        .clicked()
                    {
                        self.drawer_tab = DrawerTab::Play;
                    }
                    let char_count = self
                        .snapshot
                        .as_ref()
                        .map(|s| s.actors.len())
                        .unwrap_or(0);
                    if cols[1]
                        .selectable_label(
                            self.drawer_tab == DrawerTab::Characters,
                            theme::icon_text(icons::USERS, &format!("Chars ({char_count})")),
                        )
                        .clicked()
                    {
                        self.drawer_tab = DrawerTab::Characters;
                    }
                });
            });
            ui.add_space(8.0);

            match self.drawer_tab {
                DrawerTab::Play => {
                    egui::ScrollArea::vertical()
                        .id_salt("play_tab_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.render_play_tab(ui);
                        });
                }
                DrawerTab::Characters => self.render_characters_tab(ui),
            }
        }
    }

    fn render_play_tab(&mut self, ui: &mut egui::Ui) {
        self.render_scene_controls(ui);
        if !self.is_remote_player {
            ui.add_space(8.0);
            let snap_count = self
                .snapshot
                .as_ref()
                .map(|s| s.compendium_snapshots.len())
                .unwrap_or(0);
            let entry_count = self.compendium_registry.total_entries();
            theme::show_full_width_subcard(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::section_icon_title(icons::SPARKLE, "Compendium"));
                    ui.label(theme::muted(format!(
                        "{entry_count} indexed · {snap_count} in campaign"
                    )));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(theme::icon_text(icons::SPARKLE, "Browse"))
                        .clicked()
                    {
                        self.open_compendium_browser(None);
                    }
                    if ui
                        .button(theme::icon_text(icons::FOLDER_OPEN, "Manage Packs"))
                        .clicked()
                    {
                        self.open_compendium_manager();
                    }
                });
            });
            ui.add_space(8.0);
        }

        if !self.is_remote_player {
            if let Some(selected_id) = self.canvas.selected_token_id {
                let mut token_updated = false;
                let mut delete_requested = false;
                let actors: Vec<ActorRecord> = self
                    .snapshot
                    .as_ref()
                    .map(|s| s.actors.clone())
                    .unwrap_or_default();

                let is_world_map = self
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.active_scene())
                    .is_some_and(|scene| scene.map_kind == MapKind::World);
                theme::show_full_width_subcard(ui, |ui| {
                    if let Some(token) = self
                        .snapshot
                        .as_mut()
                        .and_then(|s| s.tokens.iter_mut().find(|t| t.id == selected_id))
                    {
                        ui.label(theme::section_icon_title(
                            icons::SLIDERS,
                            "Selected Token",
                        ));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(theme::muted("Label"));
                            let label_resp = ui
                                .add_enabled(
                                    token.actor_id.is_none(),
                                    egui::TextEdit::singleline(&mut token.label)
                                        .desired_width(ui.available_width()),
                                )
                                .on_disabled_hover_text("Synced to linked character");
                            if label_resp.changed() {
                                token_updated = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(theme::muted("Size"));
                            let (min_size, drag_speed) = if is_world_map {
                                (atelier_core::campaign::MIN_TOKEN_SIZE, 0.02)
                            } else {
                                (0.5, 0.1)
                            };
                            if ui
                                .add(
                                    egui::DragValue::new(&mut token.size)
                                        .speed(drag_speed)
                                        .range(min_size..=4.0),
                                )
                                .changed()
                            {
                                token_updated = true;
                            }
                        });
                        if !actors.is_empty() {
                            let current_actor = token
                                .actor_id
                                .and_then(|aid| actors.iter().find(|a| a.id == aid))
                                .map(|a| a.name.as_str())
                                .unwrap_or("Unlinked");
                            ui.horizontal(|ui| {
                                ui.label(theme::muted("Actor"));
                                egui::ComboBox::from_id_salt("token_actor_link")
                                    .selected_text(current_actor)
                                    .width(ui.available_width())
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_value(&mut token.actor_id, None, "Unlinked")
                                            .changed()
                                        {
                                            token_updated = true;
                                        }
                                        for actor in &actors {
                                            if ui
                                                .selectable_value(
                                                    &mut token.actor_id,
                                                    Some(actor.id),
                                                    &actor.name,
                                                )
                                                .changed()
                                            {
                                                token.label = actor.name.clone();
                                                token_updated = true;
                                            }
                                        }
                                    });
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.label(theme::muted("Color"));
                            for (hex, name) in [
                                ("#3b82f6", "Blue"),
                                ("#22c55e", "Green"),
                                ("#ef4444", "Red"),
                                ("#eab308", "Gold"),
                                ("#a855f7", "Purple"),
                            ] {
                                let swatch = canvas::parse_hex_color(hex);
                                let selected = token.color == hex;
                                if ui
                                    .add(theme::color_swatch_button(swatch, selected))
                                    .on_hover_text(name)
                                    .clicked()
                                {
                                    token.color = hex.to_string();
                                    token_updated = true;
                                }
                            }
                        });
                        ui.add_space(4.0);
                        if ui
                            .add(theme::danger_button(icons::TRASH, "Delete Token"))
                            .clicked()
                        {
                            delete_requested = true;
                        }
                    }
                });
                ui.add_space(8.0);

                if token_updated {
                    if let (Some(store), Some(snap)) = (&self.store, &self.snapshot) {
                        if let Some(token) = snap.tokens.iter().find(|t| t.id == selected_id) {
                            if let Err(err) = store.update_token(token) {
                                self.status_message = format!("Token update error: {err}");
                            } else if self.net.is_hosting() {
                                self.net
                                    .send_host(HostCommand::UpdateSnapshot(snap.clone()));
                                self.net.send_host(HostCommand::Broadcast(
                                    ServerBroadcast::TokenUpdated {
                                        token: token.clone(),
                                    },
                                ));
                            }
                        }
                    }
                }

                if delete_requested {
                    let label = self
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.tokens.iter().find(|t| t.id == selected_id))
                        .map(|t| t.label.clone())
                        .unwrap_or_else(|| format!("Token #{selected_id}"));
                    self.pending_delete = Some(PendingDeleteAction::CampaignToken {
                        token_id: selected_id,
                        label,
                    });
                }
            }
            ui.add_space(8.0);
        }
        self.render_gm_opposition_card(ui);
        if !self.is_remote_player && !self.pending_draft_conflicts.is_empty() {
            ui.add_space(8.0);
            self.render_draft_conflicts_card(ui);
        }
    }

    fn render_draft_conflicts_card(&mut self, ui: &mut egui::Ui) {
        if self.is_remote_player || self.pending_draft_conflicts.is_empty() {
            return;
        }
        let conflicts = self.pending_draft_conflicts.clone();
        let actors = self
            .snapshot
            .as_ref()
            .map(|s| s.actors.clone())
            .unwrap_or_default();
        let mut action: Option<(i64, DraftResolution)> = None;

        theme::show_full_width_subcard(ui, |ui| {
            ui.label(theme::section_icon_title(
                icons::SLIDERS,
                &format!("Draft Conflicts ({})", conflicts.len()),
            ));
            ui.add_space(4.0);
            for conflict in &conflicts {
                let server = actors.iter().find(|a| a.id == conflict.actor_id);
                let server_name = server.map(|a| a.name.as_str()).unwrap_or(&conflict.base_name);
                let server_rev = server.map(|a| a.rev).unwrap_or(conflict.server_rev);
                let summary = server
                    .map(|a| {
                        summarize_conflict_fields(
                            &conflict.base_sheet_json,
                            &a.sheet_json,
                            &conflict.draft_sheet_json,
                        )
                    })
                    .unwrap_or_else(|| String::from("Sheet changed on both GM and player copy"));

                ui.label(
                    egui::RichText::new(format!(
                        "{} (from {}: base r{} vs GM r{})",
                        server_name, conflict.peer_nickname, conflict.base_rev, server_rev
                    ))
                    .strong()
                    .color(theme::ACCENT_BRASS),
                );
                if conflict.draft_name != server_name {
                    ui.label(theme::muted(format!(
                        "Draft name: '{}' vs GM '{}'",
                        conflict.draft_name, server_name
                    )));
                }
                ui.label(theme::muted(summary));
                ui.horizontal_wrapped(|ui| {
                    if ui.add(theme::small_button("Accept Draft")).clicked() {
                        action = Some((conflict.actor_id, DraftResolution::AcceptDraft));
                    }
                    if ui.add(theme::small_button("Merge (3-Way)")).clicked() {
                        action = Some((conflict.actor_id, DraftResolution::MergeThreeWay));
                    }
                    if ui
                        .add(theme::danger_button(icons::X, "Reject"))
                        .clicked()
                    {
                        action = Some((conflict.actor_id, DraftResolution::RejectDraft));
                    }
                });
                ui.add_space(4.0);
            }
        });

        if let Some((actor_id, res)) = action {
            self.resolve_draft_conflict(actor_id, res);
        }
    }

    fn render_gm_opposition_card(&mut self, ui: &mut egui::Ui) {
        if self.is_remote_player {
            return;
        }
        let actors: Vec<ActorRecord> = self
            .snapshot
            .as_ref()
            .map(|s| s.actors.clone())
            .unwrap_or_default();
        let queue: Vec<OppositionChallenge> = self
            .snapshot
            .as_ref()
            .map(|s| s.opposition_queue.clone())
            .unwrap_or_default();

        let mut trigger_selected: Option<(String, String)> = None;
        let mut remove_id: Option<i64> = None;
        let mut clear_all = false;

        theme::show_full_width_subcard(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::section_icon_title(
                    icons::DICE_FIVE,
                    &format!("Opposition Queue ({})", queue.len()),
                ));
                if !queue.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(theme::small_button("Clear")).clicked() {
                            clear_all = true;
                        }
                    });
                }
            });
            ui.add_space(4.0);

            let target_label = match self.opposition_target_actor_id {
                None => String::from("All Characters"),
                Some(tid) => actors
                    .iter()
                    .find(|a| a.id == tid)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| String::from("All Characters")),
            };
            ui.horizontal(|ui| {
                ui.label(theme::muted("Target"));
                egui::ComboBox::from_id_salt("gm_opp_target_actor")
                    .selected_text(target_label)
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.opposition_target_actor_id,
                            None,
                            "All Characters",
                        );
                        for actor in &actors {
                            ui.selectable_value(
                                &mut self.opposition_target_actor_id,
                                Some(actor.id),
                                &actor.name,
                            );
                        }
                    });
            });

            ui.horizontal(|ui| {
                ui.label(theme::muted("Label"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.opposition_label_input)
                        .hint_text("Challenge label")
                        .desired_width(ui.available_width()),
                );
            });

            let (selected_id, selected_label) = resolve_opposition_action(
                self.active_pack.as_ref(),
                &self.opposition_action_id,
            );
            self.opposition_action_id = selected_id.clone();

            let gm_actions: Vec<_> = self
                .active_pack
                .as_ref()
                .map(|p| {
                    p.manifest
                        .roll_actions
                        .iter()
                        .filter(|a| a.gm_only)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let mut groups: Vec<&str> = Vec::new();
            for action in &gm_actions {
                if !groups.contains(&action.group.as_str()) {
                    groups.push(action.group.as_str());
                }
            }
            let multi_group = groups.len() > 1;
            let can_roll = (selected_id != OPP_ACTION_CUSTOM_TARGET
                || self.opposition_static_target > 0)
                && (selected_id != OPP_ACTION_CUSTOM_DICE
                    || !self.opposition_dice_input.trim().is_empty());

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(theme::muted("Challenge"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(can_roll, theme::primary_button(icons::DICE_FIVE, "Roll"))
                        .clicked()
                    {
                        trigger_selected = Some((selected_id.clone(), selected_label.clone()));
                    }
                    egui::ComboBox::from_id_salt("gm_opp_challenge_action")
                        .selected_text(&selected_label)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for (group_idx, group) in groups.iter().enumerate() {
                                if multi_group {
                                    if group_idx > 0 {
                                        ui.separator();
                                    }
                                    ui.label(theme::section_title(group));
                                }
                                for action in gm_actions.iter().filter(|a| a.group == *group) {
                                    ui.selectable_value(
                                        &mut self.opposition_action_id,
                                        action.id.clone(),
                                        &action.label,
                                    );
                                }
                            }
                            if !gm_actions.is_empty() {
                                ui.separator();
                                ui.label(theme::section_title("Custom"));
                            }
                            ui.selectable_value(
                                &mut self.opposition_action_id,
                                String::from(OPP_ACTION_CUSTOM_DICE),
                                "Custom Roll",
                            );
                            ui.selectable_value(
                                &mut self.opposition_action_id,
                                String::from(OPP_ACTION_CUSTOM_TARGET),
                                "Custom Target",
                            );
                        });
                });
            });

            let gm_sections: Vec<_> = self
                .active_pack
                .as_ref()
                .map(|p| {
                    p.manifest
                        .sections
                        .iter()
                        .filter(|s| s.gm_only)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            for section in &gm_sections {
                let relevant_fields: Vec<_> = section
                    .fields
                    .iter()
                    .filter(|f| gm_field_relevant_for_action(&f.id, &self.opposition_action_id))
                    .collect();
                if relevant_fields.is_empty() {
                    continue;
                }
                ui.add_space(4.0);
                for field in relevant_fields {
                    if let FieldKind::TraitList {
                        die_options,
                        default_die,
                        pool_toggle,
                        has_count,
                        has_note,
                        default_items,
                    } = &field.kind
                    {
                        let mut changed = false;
                        let mut pending_trait_remove = None;
                        render_trait_list_field(
                            ui,
                            0,
                            &field.id,
                            &field.label,
                            die_options,
                            *default_die,
                            *pool_toggle,
                            *has_count,
                            *has_note,
                            default_items,
                            &mut self.gm_sheet,
                            true,
                            &mut changed,
                            &mut pending_trait_remove,
                        );
                        if let Some((field_id, index, item_label)) = pending_trait_remove {
                            self.pending_delete = Some(PendingDeleteAction::TraitListItem {
                                target: TraitRemoveTarget::GmOpposition,
                                field_id,
                                index,
                                item_label,
                            });
                        }
                        continue;
                    }
                    if let FieldKind::Int { min, max, default } = &field.kind {
                        let mut val = self
                            .gm_sheet
                            .get(&field.id)
                            .and_then(|v| v.as_i64())
                            .unwrap_or(*default);
                        ui.horizontal(|ui| {
                            ui.label(theme::muted(&field.label));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(egui::DragValue::new(&mut val).range(*min..=*max))
                                        .changed()
                                    {
                                        self.gm_sheet.insert(
                                            field.id.clone(),
                                            serde_json::Value::from(val),
                                        );
                                    }
                                },
                            );
                        });
                    }
                }
            }

            if self.opposition_action_id == OPP_ACTION_CUSTOM_DICE {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(theme::muted("Dice"));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.opposition_dice_input)
                            .font(egui::FontId::monospace(12.0))
                            .hint_text("e.g. 2d8 or 1d20+5")
                            .desired_width(ui.available_width()),
                    );
                });
            } else if self.opposition_action_id == OPP_ACTION_CUSTOM_TARGET {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(theme::muted("Target Value"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(egui::DragValue::new(&mut self.opposition_static_target).range(0..=99));
                    });
                });
            }

            if !queue.is_empty() {
                ui.add_space(6.0);
                for (idx, ch) in queue.iter().enumerate() {
                    let who = match ch.target_actor_id {
                        None => String::from("All"),
                        Some(tid) => actors
                            .iter()
                            .find(|a| a.id == tid)
                            .map(|a| a.name.clone())
                            .unwrap_or_else(|| format!("#{tid}")),
                    };
                    ui.horizontal(|ui| {
                        ui.label(theme::mono(format!(
                            "#{}: {} -> {} (Beat {})",
                            idx + 1,
                            ch.label,
                            who,
                            ch.target
                        )));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(theme::small_button("x"))
                                .on_hover_text("Dismiss")
                                .clicked()
                            {
                                remove_id = Some(ch.id);
                            }
                        });
                    });
                    if !ch.summary.is_empty() {
                        render_roll_summary_str(ui, &ch.summary, true);
                    }
                }
            }
        });

        if clear_all {
            self.clear_challenges();
            return;
        }
        if let Some(cid) = remove_id {
            let label = self
                .visible_challenges_for_actor(
                    self.opposition_target_actor_id.unwrap_or(0),
                )
                .into_iter()
                .find(|c| c.id == cid)
                .map(|c| c.label)
                .unwrap_or_else(|| format!("Challenge #{cid}"));
            self.pending_delete = Some(PendingDeleteAction::OppositionChallenge {
                challenge_id: cid,
                label,
            });
        }
        if let Some((act_id, act_label)) = trigger_selected {
            if act_id == OPP_ACTION_CUSTOM_TARGET {
                if self.opposition_static_target > 0 {
                    self.raise_gm_opposition(None, None, Some(self.opposition_static_target));
                }
            } else if act_id == OPP_ACTION_CUSTOM_DICE {
                let expr = self.opposition_dice_input.clone();
                self.raise_gm_opposition(None, Some(&expr), None);
            } else {
                self.raise_gm_opposition(Some((&act_id, &act_label)), None, None);
            }
        }
    }

    fn visible_actors(&self) -> Vec<ActorRecord> {
        let local_peer = self.local_peer_id();
        self.snapshot
            .as_ref()
            .map(|s| {
                if self.is_remote_player {
                    s.actors
                        .iter()
                        .filter(|a| actor_accessible_to(a, &local_peer))
                        .cloned()
                        .collect()
                } else {
                    s.actors.clone()
                }
            })
            .unwrap_or_default()
    }

    fn render_characters_tab(&mut self, ui: &mut egui::Ui) {
        enum SessionVaultAction {
            CreateOrImport(String),
            Link {
                local_id: String,
                actor: ActorRecord,
                push_after: bool,
            },
            Push {
                local_id: String,
                actor: ActorRecord,
            },
            Pull {
                local_id: String,
                actor: ActorRecord,
            },
            Unlink {
                local_id: String,
                actor_id: i64,
            },
        }

        let actors = self.visible_actors();
        if !self.is_remote_player && !self.pending_draft_conflicts.is_empty() {
            self.render_draft_conflicts_card(ui);
            ui.add_space(8.0);
        }

        let lobby_id_opt = self.current_campaign_lobby_id();
        let active_profile_id = self.active_vault_profile_id();
        let local_peer_id = self.local_peer_id();
        let vault_chars: Vec<LocalCharacter> = self
            .character_vault
            .list_for_profile(&active_profile_id)
            .into_iter()
            .cloned()
            .collect();
        let campaign_system_id = self
            .snapshot
            .as_ref()
            .map(|s| s.metadata.system_id.clone())
            .unwrap_or_else(|| String::from(DEFAULT_SYSTEM_ID));
        let campaign_edition = self.current_campaign_edition();
        let pack_name = if campaign_system_id == DEFAULT_SYSTEM_ID
            && campaign_edition.as_deref() == Some("2024")
        {
            String::from("D&D 5.5e")
        } else {
            self.active_pack
                .as_ref()
                .map(|p| p.manifest.name.clone())
                .unwrap_or_else(|| String::from("System Pack"))
        };
        let compatible_vault_chars: Vec<&LocalCharacter> = vault_chars
            .iter()
            .filter(|c| {
                c.check_campaign_compatibility(&campaign_system_id, campaign_edition.as_deref())
                    .is_ok()
            })
            .collect();
        let campaign_manifest_json = self
            .snapshot
            .as_ref()
            .and_then(|s| s.system_config.as_ref().map(|c| c.manifest_json.clone()));

        if let Some(picked_id) = &self.vault_link_picker_id {
            if !compatible_vault_chars.iter().any(|c| &c.id == picked_id) {
                self.vault_link_picker_id = None;
            }
        }
        if self.vault_link_picker_id.is_none() {
            let unlinked_compat = compatible_vault_chars.iter().copied().find(|c| {
                lobby_id_opt
                    .as_deref()
                    .is_some_and(|lid| c.link_for_lobby(lid).is_none())
            });
            self.vault_link_picker_id = unlinked_compat
                .or_else(|| compatible_vault_chars.first().copied())
                .map(|c| c.id.clone());
        }

        let mut create_clicked = false;
        let mut vault_action: Option<SessionVaultAction> = None;
        theme::show_full_width_subcard(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::section_icon_title(icons::USERS, "Characters"));
                ui.label(theme::muted(format!("({pack_name})")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(theme::small_button("Packs"))
                        .on_hover_text("Import, reload, or remove local compendium packs")
                        .clicked()
                    {
                        self.open_compendium_manager();
                    }
                    if ui
                        .add(theme::small_button("Compendium"))
                        .on_hover_text("Browse compendium entries to copy into campaign or sheet")
                        .clicked()
                    {
                        self.open_compendium_browser(None);
                    }
                });
            });
            ui.add_space(4.0);

            theme::action_row(ui, |ui| {
                if ui
                    .add(theme::primary_button(icons::PLUS, "Create"))
                    .clicked()
                {
                    create_clicked = true;
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_actor_name)
                        .hint_text("Character name")
                        .desired_width(ui.available_width()),
                );
            });
            if !compatible_vault_chars.is_empty() && lobby_id_opt.is_some() {
                ui.add_space(4.0);
                let picker_label = self
                    .vault_link_picker_id
                    .as_deref()
                    .and_then(|id| compatible_vault_chars.iter().find(|c| c.id == id))
                    .map(|c| format_vault_char_label(c))
                    .unwrap_or_else(|| String::from("Choose Vault character..."));
                theme::action_row(ui, |ui| {
                    let btn_label = if self.is_remote_player {
                        "Create from Vault"
                    } else {
                        "Import from Vault"
                    };
                    if let Some(picked_id) = self.vault_link_picker_id.clone() {
                        if ui
                            .add(theme::secondary_accent_button(icons::PLUS, btn_label))
                            .clicked()
                        {
                            vault_action = Some(SessionVaultAction::CreateOrImport(picked_id));
                        }
                    }
                    egui::ComboBox::from_id_salt("session_vault_import_picker")
                        .selected_text(picker_label)
                        .truncate()
                        .width(ui.available_width().max(60.0))
                        .show_ui(ui, |ui| {
                            for c in &compatible_vault_chars {
                                ui.selectable_value(
                                    &mut self.vault_link_picker_id,
                                    Some(c.id.clone()),
                                    format_vault_char_label(c),
                                );
                            }
                        });
                });
            }
            ui.add_space(6.0);

            if actors.is_empty() {
                ui.label(theme::muted(if self.is_remote_player {
                    "Create your character above or wait for the GM to assign one."
                } else {
                    "Create a character sheet above to assign and roll checks."
                }));
            } else {
                ui.horizontal_wrapped(|ui| {
                    for actor in &actors {
                        let selected = self.selected_actor_id == Some(actor.id);
                        let is_linked = actor.vault_linked
                            || lobby_id_opt.as_deref().is_some_and(|lid| {
                                vault_chars.iter().any(|c| c.link_for(lid, actor.id).is_some())
                            });
                        let resp = if is_linked {
                            ui.selectable_label(selected, theme::icon_text(icons::LINK, &actor.name))
                                .on_hover_text("Linked to Character Vault")
                        } else {
                            ui.selectable_label(selected, &actor.name)
                        };
                        if resp.clicked() {
                            self.selected_actor_id = Some(actor.id);
                        }
                    }
                });
            }
        });

        if create_clicked {
            self.create_actor();
            return;
        }
        if let Some(SessionVaultAction::CreateOrImport(local_id)) = vault_action.take() {
            if self.is_remote_player {
                let _ = self.request_create_actor_from_vault(&local_id);
            } else {
                let _ = self.import_vault_character_as_gm(&local_id);
            }
            return;
        }

        let Some(selected_actor) = self
            .selected_actor_id
            .and_then(|id| actors.iter().find(|a| a.id == id).cloned())
            .or_else(|| actors.first().cloned())
        else {
            return;
        };

        self.selected_actor_id = Some(selected_actor.id);
        let can_edit = self.can_edit_actor(&selected_actor);
        let mut updated_actor = selected_actor.clone();
        let actor_challenges = self.visible_challenges_for_actor(updated_actor.id);
        let mut actor_changed = false;
        let mut delete_actor_id: Option<i64> = None;
        let mut pending_trait_remove: Option<(String, usize, String)> = None;
        let mut trigger_check: Option<(String, String)> = None;

        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .id_salt("characters_sheet_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(front) = actor_challenges.first() {
                    theme::show_full_width_subcard(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(theme::section_icon_title(
                                icons::DICE_FIVE,
                                &format!("Opposition Queue ({})", actor_challenges.len()),
                            ));
                        });
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "#1 {} — Beat {}",
                                front.label, front.target
                            ))
                            .strong()
                            .color(theme::ACCENT_BRASS),
                        );
                        if !front.summary.is_empty() {
                            render_roll_summary_str(ui, &front.summary, false);
                        }
                        ui.checkbox(&mut self.apply_queued_challenge, "Apply next roll to #1");
                        for (idx, ch) in actor_challenges.iter().enumerate().skip(1) {
                            ui.label(theme::muted(format!(
                                "#{}: {} (Beat {})",
                                idx + 1,
                                ch.label,
                                ch.target
                            )));
                            if !ch.summary.is_empty() {
                                render_roll_summary_str(ui, &ch.summary, true);
                            }
                        }
                    });
                    ui.add_space(6.0);
                }

                theme::show_full_width_subcard(ui, |ui| {
                    if !self.is_remote_player {
                        theme::action_row(ui, |ui| {
                            if ui
                                .add(theme::danger_button(icons::TRASH, ""))
                                .on_hover_text("Delete character")
                                .clicked()
                            {
                                delete_actor_id = Some(updated_actor.id);
                            }
                            if can_edit {
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut updated_actor.name)
                                            .desired_width(ui.available_width()),
                                    )
                                    .changed()
                                {
                                    actor_changed = true;
                                }
                            } else {
                                ui.allocate_ui_with_layout(
                                    ui.available_size(),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.strong(&updated_actor.name);
                                    },
                                );
                            }
                        });
                    } else if can_edit {
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut updated_actor.name)
                                    .desired_width(ui.available_width()),
                            )
                            .changed()
                        {
                            actor_changed = true;
                        }
                    } else {
                        ui.strong(&updated_actor.name);
                    }

                    if !self.is_remote_player {
                        const META_LABEL_W: f32 = 46.0;
                        let row_h = ui.spacing().interact_size.y;
                        ui.add_space(4.0);
                        let owner_label = match updated_actor.owner_peer_id.as_deref() {
                            None => String::from("GM Only"),
                            Some(EVERYONE_OWNER_ID) => String::from("Everyone"),
                            Some(oid) => self
                                .peers
                                .iter()
                                .find(|p| p.id == oid)
                                .map(|p| p.nickname.clone())
                                .or_else(|| {
                                    updated_actor
                                        .owner_name
                                        .as_deref()
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(str::to_string)
                                })
                                .unwrap_or_else(|| String::from("Unknown Player")),
                        };
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(META_LABEL_W, row_h),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(theme::muted("Owner"));
                                },
                            );
                            egui::ComboBox::from_id_salt(("actor_owner", updated_actor.id))
                                .selected_text(owner_label)
                                .truncate()
                                .width(ui.available_width())
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(
                                            &mut updated_actor.owner_peer_id,
                                            None,
                                            "GM Only",
                                        )
                                        .changed()
                                    {
                                        updated_actor.owner_name = None;
                                        updated_actor.vault_linked = false;
                                        actor_changed = true;
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut updated_actor.owner_peer_id,
                                            Some(EVERYONE_OWNER_ID.to_string()),
                                            "Everyone",
                                        )
                                        .changed()
                                    {
                                        updated_actor.owner_name = None;
                                        updated_actor.vault_linked = false;
                                        actor_changed = true;
                                    }
                                    for peer in self.peers.iter().filter(|p| !p.is_gm) {
                                        if ui
                                            .selectable_value(
                                                &mut updated_actor.owner_peer_id,
                                                Some(peer.id.clone()),
                                                &peer.nickname,
                                            )
                                            .changed()
                                        {
                                            updated_actor.owner_name =
                                                Some(peer.nickname.clone());
                                            updated_actor.vault_linked = false;
                                            actor_changed = true;
                                        }
                                    }
                                });
                        });
                        ui.add_space(2.0);
                        let local_gm_link_name = lobby_id_opt.as_deref().and_then(|lid| {
                            vault_chars
                                .iter()
                                .find(|c| c.link_for(lid, updated_actor.id).is_some())
                                .map(|c| c.name.as_str())
                        });
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(META_LABEL_W, row_h),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(theme::muted("Vault"));
                                },
                            );
                            if let Some(local_name) = local_gm_link_name {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!(
                                            "Linked (Local Vault — {local_name})"
                                        ))
                                        .size(12.0)
                                        .color(theme::STATUS_OK)
                                        .strong(),
                                    )
                                    .truncate(),
                                );
                            } else if updated_actor.vault_linked {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("Linked (Player Vault)")
                                            .size(12.0)
                                            .color(theme::STATUS_OK)
                                            .strong(),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(
                                    "Automatically synced with the owning player's local Character Vault",
                                );
                            } else {
                                ui.add(egui::Label::new(theme::muted("Not linked")).truncate());
                            }
                        });
                    } else if !can_edit {
                        ui.label(theme::muted("Read-only (assigned to another player or GM)."));
                    }
                });

                if can_edit {
                    if let Some(lobby_id) = &lobby_id_opt {
                        let linked_char = vault_chars
                            .iter()
                            .find(|c| c.link_for(lobby_id, updated_actor.id).is_some());
                        let strict_owner_or_gm = !self.is_remote_player
                            || updated_actor.owner_peer_id.as_deref()
                                == Some(local_peer_id.as_str());
                        if let Some(linked) = linked_char {
                            let link = linked.link_for(lobby_id, updated_actor.id).unwrap();
                            let status = linked
                                .sync_status(lobby_id, updated_actor.id, updated_actor.rev)
                                .unwrap_or(VaultSyncStatus::Synced);
                            let is_pushing = self
                                .pending_vault_pushes
                                .contains_key(&(lobby_id.clone(), updated_actor.id));
                            let (badge_text, badge_color) = if is_pushing {
                                ("Syncing...", theme::ACCENT_BRASS)
                            } else {
                                let color = match status {
                                    VaultSyncStatus::Synced => theme::STATUS_OK,
                                    VaultSyncStatus::LocalAhead => theme::ACCENT_BRASS,
                                    VaultSyncStatus::CampaignAhead => theme::ACCENT_SAPPHIRE,
                                    VaultSyncStatus::Diverged => theme::STATUS_DANGER,
                                };
                                (status.label(), color)
                            };
                            ui.add_space(6.0);
                            theme::show_full_width_subcard(ui, |ui| {
                                theme::action_row(ui, |ui| {
                                    if ui.add(theme::small_button("Unlink")).clicked() {
                                        vault_action = Some(SessionVaultAction::Unlink {
                                            local_id: linked.id.clone(),
                                            actor_id: updated_actor.id,
                                        });
                                    }
                                    ui.allocate_ui_with_layout(
                                        ui.available_size(),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.label(theme::section_icon_title(
                                                icons::ARROW_CLOCKWISE,
                                                "Vault Link",
                                            ));
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&linked.name)
                                                        .size(13.0)
                                                        .color(theme::ACCENT_BRASS)
                                                        .strong(),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.label(
                                        egui::RichText::new(badge_text)
                                            .size(12.0)
                                            .color(badge_color)
                                            .strong(),
                                    );
                                    ui.label(theme::muted(format!(
                                        "· Campaign rev {} · Synced rev {}",
                                        updated_actor.rev, link.last_synced_rev
                                    )));
                                });
                                ui.add_space(4.0);
                                let row_h = ui.spacing().interact_size.y;
                                let half_w =
                                    ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5)
                                        .max(80.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            theme::secondary_accent_button(
                                                icons::UPLOAD,
                                                "Push to Campaign",
                                            )
                                            .min_size(egui::vec2(half_w, row_h)),
                                        )
                                        .clicked()
                                    {
                                        vault_action = Some(SessionVaultAction::Push {
                                            local_id: linked.id.clone(),
                                            actor: updated_actor.clone(),
                                        });
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(theme::icon_text(
                                                icons::DOWNLOAD,
                                                "Pull to Vault",
                                            ))
                                            .min_size(egui::vec2(
                                                ui.available_width().max(80.0),
                                                row_h,
                                            )),
                                        )
                                        .clicked()
                                    {
                                        vault_action = Some(SessionVaultAction::Pull {
                                            local_id: linked.id.clone(),
                                            actor: updated_actor.clone(),
                                        });
                                    }
                                });
                            });
                        } else if strict_owner_or_gm
                            && !compatible_vault_chars.is_empty()
                            && (self.is_remote_player || !updated_actor.vault_linked)
                        {
                            ui.add_space(6.0);
                            theme::show_full_width_subcard(ui, |ui| {
                                egui::CollapsingHeader::new(theme::section_title(
                                    "Link Vault Character",
                                ))
                                .id_salt(("link_vault_actor", updated_actor.id))
                                .default_open(false)
                                .show(ui, |ui| {
                                    let picked = self
                                        .vault_link_picker_id
                                        .as_deref()
                                        .and_then(|id| {
                                            compatible_vault_chars
                                                .iter()
                                                .copied()
                                                .find(|c| c.id == id)
                                        });
                                    let picker_label = picked
                                        .map(format_vault_char_label)
                                        .unwrap_or_else(|| String::from("Choose Vault character..."));
                                    egui::ComboBox::from_id_salt((
                                        "actor_vault_link_picker",
                                        updated_actor.id,
                                    ))
                                    .selected_text(picker_label)
                                    .truncate()
                                    .width(ui.available_width())
                                    .show_ui(ui, |ui| {
                                        for c in &compatible_vault_chars {
                                            ui.selectable_value(
                                                &mut self.vault_link_picker_id,
                                                Some(c.id.clone()),
                                                format_vault_char_label(c),
                                            );
                                        }
                                    });
                                    if let Some(ch) = picked {
                                        if let Some(camp_manifest) = &campaign_manifest_json {
                                            if let Some(warn) =
                                                ch.setup_mismatch_warning(camp_manifest)
                                            {
                                                ui.label(
                                                    egui::RichText::new(warn)
                                                        .color(theme::ACCENT_BRASS)
                                                        .small(),
                                                );
                                            }
                                        }
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            if ui.add(theme::small_button("Link & Push")).clicked() {
                                                vault_action = Some(SessionVaultAction::Link {
                                                    local_id: ch.id.clone(),
                                                    actor: updated_actor.clone(),
                                                    push_after: true,
                                                });
                                            }
                                            if ui.add(theme::small_button("Link & Pull")).clicked() {
                                                vault_action = Some(SessionVaultAction::Link {
                                                    local_id: ch.id.clone(),
                                                    actor: updated_actor.clone(),
                                                    push_after: false,
                                                });
                                            }
                                        });
                                    }
                                });
                            });
                        }
                    }
                }

                if let Some(pack) = &self.active_pack {
                    let mut sheet = pack.parse_sheet(&updated_actor.sheet_json);
                    ui.add_space(6.0);
                    theme::show_full_width_subcard(ui, |ui| {
                        ui.label(theme::section_icon_title(icons::DICE_FIVE, "Checks & Rolls"));
                        if pack.manifest.roll_modes.len() > 1 {
                            if !pack
                                .manifest
                                .roll_modes
                                .iter()
                                .any(|m| m.id == self.actor_roll_mode_id)
                            {
                                self.actor_roll_mode_id = pack.default_roll_mode_id();
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(theme::muted("Mode"));
                                ui.add_enabled_ui(can_edit, |ui| {
                                    egui::ComboBox::from_id_salt((
                                        "actor_roll_mode",
                                        updated_actor.id,
                                    ))
                                    .selected_text(pack.roll_mode_label(&self.actor_roll_mode_id))
                                    .width(ui.available_width())
                                    .show_ui(ui, |ui| {
                                        for mode in &pack.manifest.roll_modes {
                                            ui.selectable_value(
                                                &mut self.actor_roll_mode_id,
                                                mode.id.clone(),
                                                &mode.label,
                                            );
                                        }
                                    });
                                });
                            });
                        }
                        if pack_supports_pool_preview(pack) {
                            let entries = collect_selected_pool_entries(pack, &sheet);
                            let mut pool_changed = false;
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.strong(format!("Selected Pool ({})", entries.len()));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add_enabled(
                                                can_edit && !entries.is_empty(),
                                                theme::small_button("Clear Pool"),
                                            )
                                            .clicked()
                                        {
                                            pool_changed |=
                                                clear_selected_pool_entries(&mut sheet, &entries, pack);
                                        }
                                    },
                                );
                            });
                            let active_mode_id = if self.actor_roll_mode_id.is_empty() {
                                pack.default_roll_mode_id()
                            } else {
                                self.actor_roll_mode_id.clone()
                            };
                            let mode_text = pack.roll_mode_label(&active_mode_id);
                            let target_note = if self.apply_queued_challenge {
                                actor_challenges
                                    .first()
                                    .map(|ch| format!(" · vs {} (Beat {})", ch.label, ch.target))
                                    .unwrap_or_default()
                            } else {
                                String::new()
                            };
                            if !mode_text.is_empty() || !target_note.is_empty() {
                                ui.label(theme::muted(format!("{mode_text}{target_note}")));
                            }
                            if entries.is_empty() {
                                ui.label(theme::muted(
                                    "Toggle traits in the sheet below to build a dice pool.",
                                ));
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    for entry in &entries {
                                        let chip_text = if can_edit {
                                            format!("{} ({}) ×", entry.label, entry.die_summary)
                                        } else {
                                            format!("{} ({})", entry.label, entry.die_summary)
                                        };
                                        let resp = ui
                                            .add_enabled(can_edit, theme::chip_button(chip_text))
                                            .on_hover_text("Click to remove from selected pool");
                                        if resp.clicked() {
                                            pool_changed |=
                                                deselect_pool_entry(&mut sheet, &entry.key, pack);
                                        }
                                    }
                                });
                            }
                            if pool_changed {
                                actor_changed = true;
                                if let Ok(json) = serde_json::to_string(&sheet) {
                                    updated_actor.sheet_json = json;
                                }
                            }
                        }
                        ui.add_space(4.0);
                        ui.add_enabled(
                            can_edit,
                            egui::Checkbox::new(
                                &mut self.push_roll_as_contest,
                                "Push roll as Contest",
                            ),
                        );
                        if self.push_roll_as_contest {
                            let replying_to_contest = self.apply_queued_challenge
                                && actor_challenges
                                    .first()
                                    .and_then(|c| c.source_actor_id)
                                    .is_some();
                            if replying_to_contest {
                                ui.label(theme::muted(
                                    "Reply escalates back to challenger if you beat target",
                                ));
                            } else if !self.is_remote_player {
                                let target_label = match self.contest_target_actor_id {
                                    Some(tid) if tid != updated_actor.id => actors
                                        .iter()
                                        .find(|a| a.id == tid)
                                        .map(|a| a.name.clone())
                                        .unwrap_or_else(|| String::from("All / Open")),
                                    _ => String::from("All / Open"),
                                };
                                ui.horizontal(|ui| {
                                    ui.label(theme::muted("Contest Target"));
                                    egui::ComboBox::from_id_salt((
                                        "actor_contest_target",
                                        updated_actor.id,
                                    ))
                                    .selected_text(target_label)
                                    .width(ui.available_width())
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.contest_target_actor_id,
                                            None,
                                            "All / Open",
                                        );
                                        for target in actors
                                            .iter()
                                            .filter(|a| a.id != updated_actor.id)
                                        {
                                            ui.selectable_value(
                                                &mut self.contest_target_actor_id,
                                                Some(target.id),
                                                &target.name,
                                            );
                                        }
                                    });
                                });
                            } else {
                                ui.label(theme::muted("Posts open Contest target for GM / opponents"));
                            }
                        }
                        if let Some(selected_action) =
                            resolve_actor_roll_action(pack, &self.actor_roll_action_id)
                        {
                            self.actor_roll_action_id = selected_action.id.clone();
                            let mut groups: Vec<&str> = Vec::new();
                            for action in pack.manifest.roll_actions.iter().filter(|a| !a.gm_only) {
                                if !groups.contains(&action.group.as_str()) {
                                    groups.push(action.group.as_str());
                                }
                            }
                            let multi_group = groups.len() > 1;
                            let selected_label = if multi_group {
                                format!("{} — {}", selected_action.group, selected_action.label)
                            } else {
                                selected_action.label.clone()
                            };
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(theme::muted("Check"));
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add_enabled(
                                                can_edit,
                                                theme::primary_button(icons::DICE_FIVE, "Roll"),
                                            )
                                            .clicked()
                                        {
                                            trigger_check = Some((
                                                selected_action.id.clone(),
                                                selected_action.label.clone(),
                                            ));
                                        }
                                        ui.add_enabled_ui(can_edit, |ui| {
                                            egui::ComboBox::from_id_salt((
                                                "actor_roll_action",
                                                updated_actor.id,
                                            ))
                                            .selected_text(selected_label)
                                            .width(ui.available_width())
                                            .show_ui(ui, |ui| {
                                                for (group_idx, group) in
                                                    groups.into_iter().enumerate()
                                                {
                                                    if multi_group {
                                                        if group_idx > 0 {
                                                            ui.separator();
                                                        }
                                                        ui.label(theme::section_title(group));
                                                    }
                                                    for action in pack
                                                        .manifest
                                                        .roll_actions
                                                        .iter()
                                                        .filter(|a| !a.gm_only && a.group == group)
                                                    {
                                                        ui.selectable_value(
                                                            &mut self.actor_roll_action_id,
                                                            action.id.clone(),
                                                            &action.label,
                                                        );
                                                    }
                                                }
                                            });
                                        });
                                    },
                                );
                            });
                        }
                    });

                    render_pack_sections(
                        ui,
                        "live",
                        updated_actor.id,
                        pack,
                        &mut sheet,
                        can_edit,
                        &mut actor_changed,
                        &mut pending_trait_remove,
                    );

                    if actor_changed {
                        if let Ok(json) = serde_json::to_string(&sheet) {
                            updated_actor.sheet_json = json;
                        }
                    }
                }
            });

        if let Some((field_id, index, item_label)) = pending_trait_remove {
            self.pending_delete = Some(PendingDeleteAction::TraitListItem {
                target: TraitRemoveTarget::CampaignActor(updated_actor.id),
                field_id,
                index,
                item_label,
            });
            return;
        }
        if let Some(action) = vault_action {
            match action {
                SessionVaultAction::CreateOrImport(local_id) => {
                    if self.is_remote_player {
                        let _ = self.request_create_actor_from_vault(&local_id);
                    } else {
                        let _ = self.import_vault_character_as_gm(&local_id);
                    }
                }
                SessionVaultAction::Link {
                    local_id,
                    actor,
                    push_after,
                } => {
                    let _ = self.link_vault_character_to_actor(&local_id, &actor, push_after);
                }
                SessionVaultAction::Push { local_id, actor } => {
                    let _ = self.push_vault_character_to_campaign(&local_id, &actor);
                }
                SessionVaultAction::Pull { local_id, actor } => {
                    let _ = self.pull_campaign_actor_to_vault(&local_id, &actor);
                }
                SessionVaultAction::Unlink {
                    local_id,
                    actor_id,
                } => {
                    let _ = self.unlink_vault_character(&local_id, actor_id);
                }
            }
            return;
        }
        if let Some(id) = delete_actor_id {
            self.pending_delete = Some(PendingDeleteAction::CampaignActor {
                actor_id: id,
                name: updated_actor.name.clone(),
            });
            return;
        }
        if actor_changed && !updated_actor.name.trim().is_empty() {
            self.apply_actor_update(updated_actor.clone());
        }
        if let Some((action_id, action_label)) = trigger_check {
            self.trigger_actor_check(&updated_actor, &action_id, &action_label);
        }
    }
}

fn render_pack_setup_ui(
    ui: &mut egui::Ui,
    spec: &PackSetupSpec,
    selection: &mut PackSelection,
) {
    if !spec.presets.is_empty() {
        ui.label(theme::muted("Presets"));
        ui.horizontal_wrapped(|ui| {
            for preset in &spec.presets {
                if ui.add(theme::small_button(preset.label.as_str())).clicked() {
                    *selection = preset.selection.clone();
                }
            }
        });
        ui.add_space(4.0);
    }
    for group in &spec.groups {
        if !is_group_active(group, selection) {
            continue;
        }
        ui.add_space(4.0);
        match &group.selection {
            OptionSelection::Single => {
                let mut current = selection
                    .get(&group.id)
                    .and_then(|v| v.first())
                    .cloned()
                    .unwrap_or_default();
                let current_label = group
                    .options
                    .iter()
                    .find(|o| o.id == current)
                    .map(|o| o.label.as_str())
                    .unwrap_or("Choose...");
                let prev = current.clone();
                ui.horizontal(|ui| {
                    ui.label(theme::muted(&group.label));
                    egui::ComboBox::from_id_salt(("pack_setup_single", &group.id))
                        .selected_text(current_label)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for opt in &group.options {
                                ui.selectable_value(&mut current, opt.id.clone(), &opt.label);
                            }
                        });
                });
                if current != prev {
                    selection.insert(group.id.clone(), vec![current]);
                }
            }
            OptionSelection::Multi { min, max } => {
                let picked = selection.entry(group.id.clone()).or_default();
                ui.label(theme::muted(&group.label));
                ui.horizontal_wrapped(|ui| {
                    for opt in &group.options {
                        let mut active = picked.iter().any(|id| id == &opt.id);
                        if ui.checkbox(&mut active, &opt.label).changed() {
                            if active {
                                if !picked.iter().any(|id| id == &opt.id) {
                                    picked.push(opt.id.clone());
                                }
                            } else {
                                picked.retain(|id| id != &opt.id);
                            }
                        }
                    }
                });
                if picked.len() < *min {
                    ui.label(
                        egui::RichText::new(format!("Select at least {min}"))
                            .color(theme::STATUS_DANGER)
                            .small(),
                    );
                } else if let Some(limit) = max {
                    if picked.len() > *limit {
                        ui.label(
                            egui::RichText::new(format!("Select at most {limit}"))
                                .color(theme::STATUS_DANGER)
                                .small(),
                        );
                    }
                }
            }
        }
    }
}

fn remove_trait_list_item_from_sheet(
    sheet: &mut serde_json::Map<String, serde_json::Value>,
    pack: Option<&SystemPack>,
    field_id: &str,
    index: usize,
) -> bool {
    let mut items: Vec<TraitListItem> = if let Some(val) = sheet.get(field_id) {
        serde_json::from_value(val.clone()).unwrap_or_default()
    } else if let Some(pack) = pack {
        pack.manifest
            .sections
            .iter()
            .flat_map(|s| s.fields.iter())
            .find_map(|f| match (f.id == field_id, &f.kind) {
                (true, FieldKind::TraitList { default_items, .. }) => Some(default_items.clone()),
                _ => None,
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    if index >= items.len() {
        return false;
    }
    items.remove(index);
    if let Ok(val) = serde_json::to_value(&items) {
        sheet.insert(field_id.to_string(), val);
        true
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn render_trait_list_field(
    ui: &mut egui::Ui,
    actor_id: i64,
    field_id: &str,
    field_label: &str,
    die_options: &[u32],
    default_die: u32,
    pool_toggle: bool,
    has_count: bool,
    has_note: bool,
    default_items: &[TraitListItem],
    sheet: &mut serde_json::Map<String, serde_json::Value>,
    can_edit: bool,
    actor_changed: &mut bool,
    pending_trait_remove: &mut Option<(String, usize, String)>,
) {
    let mut items: Vec<TraitListItem> = sheet
        .get(field_id)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_else(|| default_items.to_vec());
    let mut list_changed = false;
    let mut remove_idx: Option<usize> = None;

    ui.horizontal(|ui| {
        ui.label(theme::muted(field_label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if can_edit && ui.add(theme::small_button("+ Add")).clicked() {
                items.push(TraitListItem {
                    name: String::new(),
                    die: default_die,
                    count: 1,
                    note: String::new(),
                    active: pool_toggle,
                });
                list_changed = true;
            }
        });
    });

    for (idx, item) in items.iter_mut().enumerate() {
        let name_hint = if field_id == "challenge_pool_dice" {
            format!("Challenge {}", idx + 1)
        } else {
            format!("Item {}", idx + 1)
        };
        ui.horizontal(|ui| {
            if pool_toggle
                && ui
                    .add_enabled(can_edit, egui::Checkbox::new(&mut item.active, ""))
                    .on_hover_text("Include in active pool")
                    .changed()
            {
                list_changed = true;
            }
            if can_edit {
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut item.name)
                            .hint_text(&name_hint)
                            .desired_width(104.0),
                    )
                    .changed()
                {
                    list_changed = true;
                }
            } else {
                let shown = if item.name.trim().is_empty() {
                    name_hint.as_str()
                } else {
                    item.name.as_str()
                };
                ui.label(shown);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if can_edit
                    && ui
                        .add(theme::small_button("x"))
                        .on_hover_text("Remove")
                        .clicked()
                {
                    remove_idx = Some(idx);
                }
                if !die_options.is_empty() {
                    if can_edit {
                        let mut picked = item.die;
                        egui::ComboBox::from_id_salt(("trait_list_die", actor_id, field_id, idx))
                            .selected_text(die_step_label(picked))
                            .width(54.0)
                            .show_ui(ui, |ui| {
                                for &opt in die_options {
                                    ui.selectable_value(&mut picked, opt, die_step_label(opt));
                                }
                            });
                        if picked != item.die {
                            item.die = picked;
                            list_changed = true;
                        }
                    } else {
                        ui.label(theme::mono(die_step_label(item.die)));
                    }
                }
                if has_count {
                    let mut cnt = item.count.max(1);
                    if can_edit {
                        if ui
                            .add(egui::DragValue::new(&mut cnt).range(1..=6))
                            .changed()
                        {
                            item.count = cnt;
                            list_changed = true;
                        }
                    } else {
                        ui.label(theme::mono(format!("{cnt}x")));
                    }
                }
            });
        });
        if has_note {
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                if can_edit {
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut item.note)
                                .hint_text("SFX / note")
                                .desired_width(ui.available_width()),
                        )
                        .changed()
                    {
                        list_changed = true;
                    }
                } else if !item.note.is_empty() {
                    ui.label(theme::muted(&item.note));
                }
            });
        }
    }

    if let Some(idx) = remove_idx {
        let item_label = items
            .get(idx)
            .map(|it| {
                let trimmed = it.name.trim();
                if trimmed.is_empty() {
                    if field_id == "challenge_pool_dice" {
                        format!("Challenge {}", idx + 1)
                    } else {
                        format!("Item {}", idx + 1)
                    }
                } else {
                    trimmed.to_string()
                }
            })
            .unwrap_or_else(|| format!("Item {}", idx + 1));
        *pending_trait_remove = Some((field_id.to_string(), idx, item_label));
    }
    if list_changed {
        if let Ok(val) = serde_json::to_value(&items) {
            sheet.insert(field_id.to_string(), val);
            *actor_changed = true;
        }
    }
}

fn compile_pack_for_campaign(
    system_id: &str,
    system_config: Option<&SystemConfigRecord>,
) -> (Option<SystemPack>, Option<String>) {
    if let Some(cfg) = system_config {
        match SystemPack::compile(&cfg.manifest_json, &cfg.script_src) {
            Ok(pack) => return (Some(pack), None),
            Err(err) => {
                if let Ok(pack) = builtin_pack(system_id) {
                    return (Some(pack), Some(format!("Persisted pack load fallback ({err})")));
                }
            }
        }
    }
    match builtin_pack(system_id) {
        Ok(pack) => (Some(pack), None),
        Err(err) => {
            if let Ok(fallback) = builtin_pack(DEFAULT_SYSTEM_ID) {
                (Some(fallback), Some(format!("Pack load fallback ({err})")))
            } else {
                (None, Some(format!("Pack load error ({err})")))
            }
        }
    }
}

fn sanitize_player_sheet_json(
    pack: Option<&SystemPack>,
    current_sheet_json: &str,
    proposed_sheet_json: &str,
) -> Option<String> {
    let mut prop_map = serde_json::from_str::<serde_json::Value>(proposed_sheet_json)
        .ok()
        .and_then(|v| v.as_object().cloned())?;
    if let Some(pack) = pack {
        let cur_map = serde_json::from_str::<serde_json::Value>(current_sheet_json)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        for section in pack.manifest.sections.iter().filter(|s| s.gm_only) {
            for field in &section.fields {
                if let Some(orig) = cur_map.get(&field.id) {
                    prop_map.insert(field.id.clone(), orig.clone());
                } else {
                    prop_map.remove(&field.id);
                }
            }
        }
    }
    serde_json::to_string(&serde_json::Value::Object(prop_map)).ok()
}

fn merge_three_way_sheet_json(
    pack: Option<&SystemPack>,
    base_json: &str,
    server_json: &str,
    draft_json: &str,
) -> String {
    let base_map = serde_json::from_str::<serde_json::Value>(base_json)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut merged = serde_json::from_str::<serde_json::Value>(server_json)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let draft_map = serde_json::from_str::<serde_json::Value>(draft_json)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();

    let gm_only_keys: std::collections::HashSet<&str> = pack
        .map(|p| {
            p.manifest
                .sections
                .iter()
                .filter(|s| s.gm_only)
                .flat_map(|s| s.fields.iter().map(|f| f.id.as_str()))
                .collect()
        })
        .unwrap_or_default();

    for (k, draft_val) in draft_map {
        if !gm_only_keys.contains(k.as_str()) && base_map.get(&k) != Some(&draft_val) {
            merged.insert(k, draft_val);
        }
    }
    serde_json::to_string(&serde_json::Value::Object(merged))
        .unwrap_or_else(|_| server_json.to_string())
}

fn summarize_conflict_fields(base_json: &str, server_json: &str, draft_json: &str) -> String {
    let parse = |raw: &str| {
        serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    };
    let base = parse(base_json);
    let server = parse(server_json);
    let draft = parse(draft_json);
    let mut keys: Vec<String> = Vec::new();
    for (k, v) in draft.iter().chain(server.iter()) {
        if base.get(k) != Some(v) && !keys.contains(k) {
            keys.push(k.clone());
        }
    }
    if keys.is_empty() {
        String::from("Revision mismatch on sheet metadata")
    } else if keys.len() > 4 {
        format!("Changed fields: {} (+{} more)", keys[..4].join(", "), keys.len() - 4)
    } else {
        format!("Changed fields: {}", keys.join(", "))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FieldSlotSig {
    kind_tag: u8,
    pips: bool,
    is_prof: bool,
    has_label: bool,
    has_derived: bool,
    has_pool_toggle: bool,
}

fn field_slot_sig(field: &atelier_core::system_pack::PackField) -> FieldSlotSig {
    let kind_tag = match &field.kind {
        FieldKind::Int { .. } => 0,
        FieldKind::Bool { .. } => 1,
        FieldKind::Text { .. } => 2,
        FieldKind::Die { .. } => 3,
        FieldKind::Choice { .. } => 4,
        FieldKind::DerivedInt => 5,
        FieldKind::DerivedText => 6,
        FieldKind::TraitList { .. } => 7,
    };
    FieldSlotSig {
        kind_tag,
        pips: field.pips,
        is_prof: is_proficiency_checkbox(field),
        has_label: !field.label.is_empty(),
        has_derived: field.derived_id.is_some(),
        has_pool_toggle: field.pool_toggle_id.is_some(),
    }
}

fn measure_field_label_width(ui: &egui::Ui, label: &str) -> f32 {
    if label.is_empty() {
        0.0
    } else if label == "🛡" {
        14.0
    } else {
        measure_text_width(ui, label, 12.0, false) + 2.0
    }
}

fn effective_field_group(
    field: &atelier_core::system_pack::PackField,
    all_fields: &[atelier_core::system_pack::PackField],
) -> Option<String> {
    if let Some(g) = &field.group {
        return Some(g.clone());
    }
    for prefix in ["dist_1_", "dist_2_", "dist_3_"] {
        if field.id.starts_with(prefix) {
            return Some(prefix.trim_end_matches('_').to_string());
        }
    }
    if field.id.starts_with("val_") {
        let base = field
            .id
            .strip_suffix("_stmt")
            .or_else(|| field.id.strip_suffix("_pool"))
            .unwrap_or(field.id.as_str());
        let stmt_id = format!("{base}_stmt");
        if field.id != base || all_fields.iter().any(|f| f.id == stmt_id) {
            return Some(base.to_string());
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn render_pack_sections(
    ui: &mut egui::Ui,
    id_scope: &str,
    actor_id: i64,
    pack: &SystemPack,
    sheet: &mut serde_json::Map<String, serde_json::Value>,
    can_edit: bool,
    actor_changed: &mut bool,
    pending_trait_remove: &mut Option<(String, usize, String)>,
) {
    let derived = pack.evaluate_derived_values(sheet).unwrap_or_default();

    for (sec_idx, section) in pack
        .manifest
        .sections
        .iter()
        .filter(|s| !s.gm_only)
        .enumerate()
    {
        ui.add_space(6.0);
        theme::show_full_width_subcard(ui, |ui| {
            egui::CollapsingHeader::new(theme::section_title(&section.label))
                .id_salt((id_scope, "section", actor_id, &section.id))
                .default_open(sec_idx < 2)
                .show(ui, |ui| {
                    render_section_fields(
                        ui,
                        id_scope,
                        actor_id,
                        &section.fields,
                        &derived,
                        sheet,
                        can_edit,
                        actor_changed,
                        pending_trait_remove,
                    );
                });
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn render_section_fields(
    ui: &mut egui::Ui,
    id_scope: &str,
    actor_id: i64,
    fields: &[atelier_core::system_pack::PackField],
    derived: &HashMap<String, DerivedValue>,
    sheet: &mut serde_json::Map<String, serde_json::Value>,
    can_edit: bool,
    actor_changed: &mut bool,
    pending_trait_remove: &mut Option<(String, usize, String)>,
) {
    enum SectionChunk<'a> {
        TraitList(&'a atelier_core::system_pack::PackField),
        RowRun {
            grouped: bool,
            rows: Vec<&'a [atelier_core::system_pack::PackField]>,
        },
    }

    let mut chunks: Vec<SectionChunk<'_>> = Vec::new();
    let mut pending_rows: Vec<&[atelier_core::system_pack::PackField]> = Vec::new();
    let mut pending_group: Option<String> = None;
    let mut i = 0;
    while i < fields.len() {
        let field = &fields[i];
        if matches!(field.kind, FieldKind::TraitList { .. }) {
            if !pending_rows.is_empty() {
                chunks.push(SectionChunk::RowRun {
                    grouped: pending_group.is_some(),
                    rows: std::mem::take(&mut pending_rows),
                });
            }
            pending_group = None;
            chunks.push(SectionChunk::TraitList(field));
            i += 1;
            continue;
        }
        let field_group = effective_field_group(field, fields);
        if !pending_rows.is_empty() && pending_group != field_group {
            chunks.push(SectionChunk::RowRun {
                grouped: pending_group.is_some(),
                rows: std::mem::take(&mut pending_rows),
            });
        }
        pending_group = field_group.clone();
        let end = match &field.row {
            Some(row_id) => {
                let mut j = i + 1;
                while j < fields.len()
                    && fields[j].row.as_deref() == Some(row_id.as_str())
                    && !matches!(fields[j].kind, FieldKind::TraitList { .. })
                    && effective_field_group(&fields[j], fields) == field_group
                {
                    j += 1;
                }
                j
            }
            None => i + 1,
        };
        pending_rows.push(&fields[i..end]);
        i = end;
    }
    if !pending_rows.is_empty() {
        chunks.push(SectionChunk::RowRun {
            grouped: pending_group.is_some(),
            rows: pending_rows,
        });
    }

    let section_col0_w = chunks
        .iter()
        .filter_map(|c| match c {
            SectionChunk::RowRun { rows, .. } => Some(rows.iter()),
            _ => None,
        })
        .flatten()
        .map(|r| measure_field_label_width(ui, &r[0].label))
        .fold(0.0_f32, f32::max);

    let outer_avail_w = ui.available_width();
    let group_frame_margin_x = theme::field_group_frame().total_margin().sum().x;
    let prepared: Vec<Option<PreparedRowRun>> = chunks
        .iter()
        .map(|c| match c {
            SectionChunk::RowRun { grouped, rows } => {
                let run_avail = if *grouped {
                    (outer_avail_w - group_frame_margin_x).floor().max(40.0)
                } else {
                    outer_avail_w
                };
                Some(prepare_aligned_row_run(
                    ui,
                    id_scope,
                    actor_id,
                    rows,
                    derived,
                    run_avail,
                    section_col0_w,
                ))
            }
            SectionChunk::TraitList(_) => None,
        })
        .collect();
    let section_max_w = prepared
        .iter()
        .flatten()
        .map(|p| p.max_row_w)
        .fold(0.0_f32, f32::max);

    for (chunk, prep) in chunks.into_iter().zip(prepared) {
        match (chunk, prep) {
            (SectionChunk::TraitList(field), _) => {
                if let FieldKind::TraitList {
                    die_options,
                    default_die,
                    pool_toggle,
                    has_count,
                    has_note,
                    default_items,
                } = &field.kind
                {
                    render_trait_list_field(
                        ui,
                        actor_id,
                        &field.id,
                        &field.label,
                        die_options,
                        *default_die,
                        *pool_toggle,
                        *has_count,
                        *has_note,
                        default_items,
                        sheet,
                        can_edit,
                        actor_changed,
                        pending_trait_remove,
                    );
                }
            }
            (SectionChunk::RowRun { grouped, rows }, Some(prep)) => {
                if grouped {
                    theme::show_field_group_block(ui, |ui| {
                        render_aligned_row_run(
                            ui,
                            id_scope,
                            actor_id,
                            &rows,
                            &prep.per_row_cols,
                            &prep.row_keys,
                            section_max_w,
                            derived,
                            sheet,
                            can_edit,
                            actor_changed,
                        );
                    });
                    ui.add_space(4.0);
                } else {
                    render_aligned_row_run(
                        ui,
                        id_scope,
                        actor_id,
                        &rows,
                        &prep.per_row_cols,
                        &prep.row_keys,
                        section_max_w,
                        derived,
                        sheet,
                        can_edit,
                        actor_changed,
                    );
                }
            }
            (SectionChunk::RowRun { .. }, None) => {}
        }
    }
}

struct PreparedRowRun {
    per_row_cols: Vec<Option<Vec<f32>>>,
    row_keys: Vec<egui::Id>,
    max_row_w: f32,
}

fn pack_row_width_key(
    id_scope: &str,
    actor_id: i64,
    row_fields: &[atelier_core::system_pack::PackField],
    derived: &HashMap<String, DerivedValue>,
    has_aligned_cols: bool,
) -> egui::Id {
    let derived_text_len: usize = row_fields
        .iter()
        .filter_map(|f| match &f.kind {
            FieldKind::DerivedText => derived.get(&f.id).map(|v| match v {
                DerivedValue::Text(s) => s.len(),
                DerivedValue::Int(_) => 4,
            }),
            _ => None,
        })
        .sum();
    egui::Id::new((
        id_scope,
        "pack_row_w",
        actor_id,
        &row_fields[0].id,
        derived_text_len,
        has_aligned_cols,
    ))
}

fn prepare_aligned_row_run(
    ui: &egui::Ui,
    id_scope: &str,
    actor_id: i64,
    rows: &[&[atelier_core::system_pack::PackField]],
    derived: &HashMap<String, DerivedValue>,
    avail_w: f32,
    section_col0_w: f32,
) -> PreparedRowRun {
    let mut per_row_cols: Vec<Option<Vec<f32>>> = Vec::with_capacity(rows.len());
    let mut start = 0;
    while start < rows.len() {
        let sig: Vec<FieldSlotSig> = rows[start].iter().map(field_slot_sig).collect();
        let mut end = start + 1;
        while end < rows.len()
            && rows[end].len() == sig.len()
            && rows[end].iter().map(field_slot_sig).eq(sig.iter().copied())
        {
            end += 1;
        }
        let is_multi_row_run = end - start >= 2;
        let base_cols: Option<Vec<f32>> = if is_multi_row_run {
            Some(
                (0..sig.len())
                    .map(|col| {
                        rows[start..end]
                            .iter()
                            .map(|r| measure_field_label_width(ui, &r[col].label))
                            .fold(0.0_f32, f32::max)
                    })
                    .collect(),
            )
        } else {
            None
        };
        let upgraded_cols: Option<Vec<f32>> = match &base_cols {
            Some(widths) => {
                let mut next = widths.clone();
                if section_col0_w > 0.0 && next[0] * 2.0 >= section_col0_w {
                    next[0] = section_col0_w;
                }
                Some(next)
            }
            None if section_col0_w > 0.0 => Some(vec![section_col0_w]),
            None => None,
        };
        for row in &rows[start..end] {
            let chosen = match &upgraded_cols {
                Some(cols) => {
                    let est = estimate_pack_field_row_width(
                        ui,
                        row,
                        Some(cols.as_slice()),
                        derived,
                        row.len() > 1,
                    );
                    if est <= avail_w {
                        Some(cols.clone())
                    } else {
                        base_cols.clone()
                    }
                }
                None => None,
            };
            per_row_cols.push(chosen);
        }
        start = end;
    }

    let mut row_keys: Vec<egui::Id> = Vec::with_capacity(rows.len());
    let mut max_row_w = 0.0_f32;
    for (row, col_widths) in rows.iter().zip(&per_row_cols) {
        let key = pack_row_width_key(
            id_scope,
            actor_id,
            row,
            derived,
            col_widths.is_some(),
        );
        let est_w = estimate_pack_field_row_width(
            ui,
            row,
            col_widths.as_deref(),
            derived,
            row.len() > 1,
        );
        let row_w = ui
            .ctx()
            .data_mut(|d| d.get_temp::<f32>(key))
            .unwrap_or(est_w);
        max_row_w = max_row_w.max(row_w);
        row_keys.push(key);
    }

    PreparedRowRun {
        per_row_cols,
        row_keys,
        max_row_w,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_aligned_row_run(
    ui: &mut egui::Ui,
    id_scope: &str,
    actor_id: i64,
    rows: &[&[atelier_core::system_pack::PackField]],
    per_row_cols: &[Option<Vec<f32>>],
    row_keys: &[egui::Id],
    section_max_w: f32,
    derived: &HashMap<String, DerivedValue>,
    sheet: &mut serde_json::Map<String, serde_json::Value>,
    can_edit: bool,
    actor_changed: &mut bool,
) {
    if rows.is_empty() {
        return;
    }
    let avail_w = ui.available_width();
    let block_w = section_max_w.min(avail_w);
    let left_pad = ((avail_w - block_w) * 0.5).max(0.0);

    for ((row, col_widths), &row_key) in rows.iter().zip(per_row_cols).zip(row_keys) {
        render_pack_field_row(
            ui,
            id_scope,
            actor_id,
            row,
            col_widths.as_deref(),
            left_pad,
            row_key,
            derived,
            sheet,
            can_edit,
            actor_changed,
        );
    }
}

fn aligned_derived_slot_width(field: &atelier_core::system_pack::PackField) -> f32 {
    match &field.kind {
        FieldKind::Int { .. } => 42.0,
        _ => 30.0,
    }
}

fn fixed_int_control_width(field: &atelier_core::system_pack::PackField) -> f32 {
    match &field.kind {
        FieldKind::Int { min, max, .. } => {
            if *min >= 0 && *max <= 99 {
                44.0
            } else {
                52.0
            }
        }
        _ => 44.0,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_pack_field_row(
    ui: &mut egui::Ui,
    id_scope: &str,
    actor_id: i64,
    row_fields: &[atelier_core::system_pack::PackField],
    col_label_widths: Option<&[f32]>,
    left_pad: f32,
    row_key: egui::Id,
    derived: &HashMap<String, DerivedValue>,
    sheet: &mut serde_json::Map<String, serde_json::Value>,
    can_edit: bool,
    actor_changed: &mut bool,
) {
    let is_grouped = row_fields.len() > 1;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = if is_grouped { 3.0 } else { 4.0 };
        if is_grouped {
            ui.spacing_mut().interact_size.x = 22.0;
        }
        if left_pad > 0.5 {
            ui.add_space(left_pad);
        }
        let start_x = ui.cursor().min.x;
        let row_h = ui.spacing().interact_size.y;
        for (idx, field) in row_fields.iter().enumerate() {
            if idx > 0 {
                if row_fields[idx - 1].pips && field.pips && field.label.is_empty() {
                    let (sep_rect, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
                    let x = sep_rect.center().x.floor() + 0.5;
                    ui.painter().line_segment(
                        [
                            egui::pos2(x, sep_rect.top() + 1.0),
                            egui::pos2(x, sep_rect.bottom() - 1.0),
                        ],
                        egui::Stroke::new(1.0_f32, theme::BORDER_STRONG),
                    );
                } else {
                    ui.add_space(if is_grouped { 2.0 } else { 4.0 });
                }
            }
            if !field.label.is_empty() {
                if let Some(col_w) = col_label_widths.and_then(|w| w.get(idx).copied()) {
                    if col_w > 0.0 {
                        ui.allocate_ui_with_layout(
                            egui::vec2(col_w, row_h),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(col_w);
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                render_field_label(ui, &field.label);
                            },
                        );
                    }
                } else {
                    render_field_label(ui, &field.label);
                }
            }
            render_pack_field_control(
                ui,
                id_scope,
                actor_id,
                field,
                derived,
                sheet,
                can_edit,
                is_grouped,
                actor_changed,
            );
            if let Some(derived_id) = &field.derived_id {
                let text = match derived.get(derived_id) {
                    Some(DerivedValue::Text(s)) => s.clone(),
                    Some(DerivedValue::Int(d_val)) => match &field.kind {
                        FieldKind::Int { .. } => format!("({d_val:+})"),
                        _ => format!("{d_val:+}"),
                    },
                    None => match &field.kind {
                        FieldKind::Int { .. } => String::from("(+0)"),
                        _ => String::from("+0"),
                    },
                };
                if col_label_widths.is_some() {
                    let slot_w = aligned_derived_slot_width(field);
                    ui.allocate_ui_with_layout(
                        egui::vec2(slot_w, row_h),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(slot_w);
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            ui.label(theme::mono(text));
                        },
                    );
                } else {
                    ui.label(theme::mono(text));
                }
            }
            if let Some(toggle_id) = &field.pool_toggle_id {
                let mut active = sheet
                    .get(toggle_id)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(field.pool_toggle_default.unwrap_or(false));
                if ui
                    .add_enabled(can_edit, egui::Checkbox::new(&mut active, ""))
                    .on_hover_text("Include in active pool")
                    .changed()
                {
                    sheet.insert(toggle_id.clone(), serde_json::Value::from(active));
                    *actor_changed = true;
                }
            }
        }
        let used_w = (ui.min_rect().max.x - start_x).max(0.0);
        if used_w > 0.0 {
            ui.ctx().data_mut(|d| d.insert_temp(row_key, used_w));
        }
    });
}

fn render_field_label(ui: &mut egui::Ui, label: &str) {
    if label == "🛡" {
        ui.label(theme::muted_icon(icons::SHIELD, ""))
            .on_hover_text("Shield");
    } else {
        ui.label(egui::RichText::new(label).size(12.0).color(theme::TEXT_MUTED));
    }
}

fn is_proficiency_checkbox(field: &atelier_core::system_pack::PackField) -> bool {
    matches!(field.kind, FieldKind::Bool { .. })
        && (field.id.starts_with("prof_") || field.id.ends_with("_proficient"))
}

fn measure_text_width(ui: &egui::Ui, text: &str, size: f32, monospace: bool) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let family = if monospace {
        egui::FontFamily::Monospace
    } else {
        egui::FontFamily::Proportional
    };
    ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(
            text.to_string(),
            egui::FontId::new(size, family),
            theme::TEXT_PRIMARY,
        )
        .size()
        .x
    })
}

fn estimate_pack_field_row_width(
    ui: &egui::Ui,
    row_fields: &[atelier_core::system_pack::PackField],
    col_label_widths: Option<&[f32]>,
    derived: &HashMap<String, DerivedValue>,
    is_grouped: bool,
) -> f32 {
    let checkbox_w = ui.spacing().icon_width + 6.0;
    let spacing = 4.0_f32;
    let mut total = 0.0_f32;

    for (idx, field) in row_fields.iter().enumerate() {
        if idx > 0 {
            total += if row_fields[idx - 1].pips && field.pips && field.label.is_empty() {
                8.0 + spacing
            } else {
                4.0
            };
        }
        let mut items = 0usize;
        if !field.label.is_empty() {
            if let Some(col_w) = col_label_widths.and_then(|w| w.get(idx).copied()) {
                total += col_w;
            } else {
                total += if field.label == "🛡" {
                    14.0
                } else {
                    measure_text_width(ui, &field.label, 12.0, false)
                };
            }
            items += 1;
        }
        if is_proficiency_checkbox(field) {
            total += measure_text_width(ui, "Prof", 12.0, false);
            items += 1;
        }
        let drag_w = if is_grouped {
            fixed_int_control_width(field)
        } else {
            ui.spacing().interact_size.x
        };
        let control_w = match &field.kind {
            FieldKind::Int { max, .. } => {
                if field.pips {
                    let count = (*max).max(1) as f32;
                    count * 10.0 + (count - 1.0) * spacing
                } else {
                    drag_w
                }
            }
            FieldKind::Bool { .. } => checkbox_w,
            FieldKind::Text { .. } => {
                if is_grouped {
                    64.0
                } else {
                    120.0
                }
            }
            FieldKind::Die { .. } => {
                if is_grouped {
                    52.0
                } else {
                    64.0
                }
            }
            FieldKind::Choice { .. } => {
                if is_grouped {
                    60.0
                } else {
                    120.0
                }
            }
            FieldKind::DerivedInt => 26.0,
            FieldKind::DerivedText => {
                let text = match derived.get(&field.id) {
                    Some(DerivedValue::Text(s)) => s.as_str(),
                    _ => "",
                };
                measure_text_width(ui, text, 12.0, true)
            }
            FieldKind::TraitList { .. } => 0.0,
        };
        total += control_w;
        items += 1;

        if field.derived_id.is_some() {
            total += if col_label_widths.is_some() {
                aligned_derived_slot_width(field)
            } else {
                28.0
            };
            items += 1;
        }
        if field.pool_toggle_id.is_some() {
            total += checkbox_w;
            items += 1;
        }
        if items > 1 {
            total += (items - 1) as f32 * spacing;
        }
        if idx + 1 < row_fields.len() {
            total += spacing;
        }
    }
    total
}

#[allow(clippy::too_many_arguments)]
fn render_pack_field_control(
    ui: &mut egui::Ui,
    id_scope: &str,
    actor_id: i64,
    field: &atelier_core::system_pack::PackField,
    derived: &HashMap<String, DerivedValue>,
    sheet: &mut serde_json::Map<String, serde_json::Value>,
    can_edit: bool,
    is_grouped: bool,
    actor_changed: &mut bool,
) {
    match &field.kind {
        FieldKind::Int { min, max, default } => {
            let mut val = sheet
                .get(&field.id)
                .and_then(|v| v.as_i64())
                .unwrap_or(*default);
            if field.pips {
                let fill_color = if field.id.contains("fail") {
                    theme::STATUS_DANGER
                } else if field.id.contains("success") {
                    theme::STATUS_OK
                } else {
                    theme::ACCENT_BRASS
                };
                // Passes fill from center toward the left; failures fill from center toward the right.
                let reverse_pips = field.id.contains("success");
                for idx in 1..=*max {
                    let pip = if reverse_pips { *max - idx + 1 } else { idx };
                    let filled = val >= pip;
                    let glyph = if filled { "●" } else { "○" };
                    let color = if filled {
                        fill_color
                    } else {
                        theme::TEXT_MUTED
                    };
                    if ui
                        .add_enabled(
                            can_edit,
                            egui::Button::new(egui::RichText::new(glyph).size(13.0).color(color))
                                .frame(false)
                                .min_size(egui::vec2(10.0, 16.0)),
                        )
                        .clicked()
                    {
                        let next = if val == pip { pip - 1 } else { pip };
                        sheet.insert(field.id.clone(), serde_json::Value::from(next));
                        *actor_changed = true;
                    }
                }
            } else {
                let fixed_w = is_grouped.then(|| fixed_int_control_width(field));
                if can_edit {
                    let prev_interact_x = ui.spacing().interact_size.x;
                    if let Some(w) = fixed_w {
                        ui.spacing_mut().interact_size.x = w;
                    }
                    let resp = ui.add(egui::DragValue::new(&mut val).range(*min..=*max));
                    ui.spacing_mut().interact_size.x = prev_interact_x;
                    if resp.changed() {
                        sheet.insert(field.id.clone(), serde_json::Value::from(val));
                        *actor_changed = true;
                    }
                } else if let Some(w) = fixed_w {
                    let row_h = ui.spacing().interact_size.y;
                    ui.allocate_ui_with_layout(
                        egui::vec2(w, row_h),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            ui.label(theme::mono(val.to_string()));
                        },
                    );
                } else {
                    ui.label(theme::mono(val.to_string()));
                }
            }
        }
        FieldKind::Bool { default } => {
            if is_proficiency_checkbox(field) {
                ui.label(
                    egui::RichText::new("Prof")
                        .size(12.0)
                        .color(theme::TEXT_MUTED),
                );
            }
            let mut val = sheet
                .get(&field.id)
                .and_then(|v| v.as_bool())
                .unwrap_or(*default);
            if ui
                .add_enabled(can_edit, egui::Checkbox::new(&mut val, ""))
                .changed()
            {
                sheet.insert(field.id.clone(), serde_json::Value::from(val));
                *actor_changed = true;
            }
        }
        FieldKind::Text { default } => {
            let mut val = sheet
                .get(&field.id)
                .and_then(|v| v.as_str())
                .unwrap_or(default)
                .to_string();
            let width = if is_grouped { 64.0 } else { 120.0 };
            if can_edit
                && ui
                    .add(egui::TextEdit::singleline(&mut val).desired_width(width))
                    .changed()
            {
                sheet.insert(field.id.clone(), serde_json::Value::from(val));
                *actor_changed = true;
            } else if !can_edit {
                ui.label(val);
            }
        }
        FieldKind::Die { options, default } => {
            let val = sheet
                .get(&field.id)
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
                .unwrap_or(*default);
            let width = if is_grouped { 52.0 } else { 64.0 };
            if can_edit {
                let mut picked = val;
                egui::ComboBox::from_id_salt((id_scope, "sheet_die", actor_id, &field.id))
                    .selected_text(die_step_label(picked))
                    .width(width)
                    .show_ui(ui, |ui| {
                        for &opt in options {
                            ui.selectable_value(&mut picked, opt, die_step_label(opt));
                        }
                    });
                if picked != val {
                    sheet.insert(field.id.clone(), serde_json::Value::from(picked));
                    *actor_changed = true;
                }
            } else {
                ui.label(theme::mono(die_step_label(val)));
            }
        }
        FieldKind::Choice { options, default } => {
            let current = sheet
                .get(&field.id)
                .and_then(|v| v.as_str())
                .unwrap_or(default.as_str())
                .to_string();
            let width = if is_grouped { 60.0 } else { 120.0 };
            if can_edit {
                let mut picked = current.clone();
                let picked_label = options
                    .iter()
                    .find(|o| o.id == picked)
                    .map(|o| o.label.as_str())
                    .unwrap_or(picked.as_str());
                egui::ComboBox::from_id_salt((id_scope, "sheet_choice", actor_id, &field.id))
                    .selected_text(picked_label)
                    .width(width)
                    .show_ui(ui, |ui| {
                        for opt in options {
                            ui.selectable_value(&mut picked, opt.id.clone(), &opt.label);
                        }
                    });
                if picked != current {
                    sheet.insert(field.id.clone(), serde_json::Value::from(picked));
                    *actor_changed = true;
                }
            } else {
                let label = options
                    .iter()
                    .find(|o| o.id == current)
                    .map(|o| o.label.as_str())
                    .unwrap_or(current.as_str());
                ui.label(label);
            }
        }
        FieldKind::DerivedInt => {
            let val = match derived.get(&field.id) {
                Some(DerivedValue::Int(v)) => *v,
                _ => 0,
            };
            ui.label(theme::mono(format!("{val:+}")));
        }
        FieldKind::DerivedText => {
            let text = match derived.get(&field.id) {
                Some(DerivedValue::Text(s)) => s.as_str(),
                Some(DerivedValue::Int(v)) => &v.to_string(),
                None => "",
            };
            let max_w = ui.available_width().max(48.0);
            ui.scope(|ui| {
                ui.set_max_width(max_w);
                let resp = ui.add(egui::Label::new(theme::mono(text)).truncate());
                if !text.is_empty() {
                    resp.on_hover_text(text);
                }
            });
        }
        FieldKind::TraitList { .. } => {}
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PoolSelectionKey {
    BoolToggle { toggle_id: String },
    ChoiceOff { field_id: String },
    TraitListItem { field_id: String, index: usize },
    ZeroDie { field_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SelectedPoolEntry {
    label: String,
    die_summary: String,
    key: PoolSelectionKey,
}

fn pack_supports_pool_preview(pack: &SystemPack) -> bool {
    pack.manifest
        .sections
        .iter()
        .filter(|s| !s.gm_only)
        .any(|s| {
            s.pool_group.is_some()
                || s.fields.iter().any(|f| {
                    f.pool_toggle_id.is_some()
                        || matches!(f.kind, FieldKind::TraitList { pool_toggle: true, .. })
                })
        })
}

fn collect_selected_pool_entries(
    pack: &SystemPack,
    sheet: &serde_json::Map<String, serde_json::Value>,
) -> Vec<SelectedPoolEntry> {
    let mut entries = Vec::new();
    for section in pack.manifest.sections.iter().filter(|s| !s.gm_only) {
        let group = section.pool_group.as_deref().unwrap_or("");
        for field in &section.fields {
            match &field.kind {
                FieldKind::Die { default, .. } => {
                    let sides = sheet
                        .get(&field.id)
                        .and_then(|v| v.as_u64())
                        .map(|n| n as u32)
                        .unwrap_or(*default);
                    if sides < 4 {
                        continue;
                    }
                    if let Some(toggle_id) = &field.pool_toggle_id {
                        let active = sheet
                            .get(toggle_id)
                            .and_then(|v| v.as_bool())
                            .unwrap_or(field.pool_toggle_default.unwrap_or(false));
                        if active {
                            entries.push(SelectedPoolEntry {
                                label: field.label.clone(),
                                die_summary: format!("d{sides}"),
                                key: PoolSelectionKey::BoolToggle {
                                    toggle_id: toggle_id.clone(),
                                },
                            });
                        }
                    } else if matches!(
                        field.id.as_str(),
                        "double_die" | "scale_die" | "opp_stress_die"
                    ) {
                        entries.push(SelectedPoolEntry {
                            label: field.label.clone(),
                            die_summary: format!("d{sides}"),
                            key: PoolSelectionKey::ZeroDie {
                                field_id: field.id.clone(),
                            },
                        });
                    }
                }
                FieldKind::Choice { default, .. } => {
                    let mode = sheet
                        .get(&field.id)
                        .and_then(|v| v.as_str())
                        .unwrap_or(default.as_str());
                    if mode == "off" {
                        continue;
                    }
                    if group == "distinctions" {
                        let name_key = field.id.replace("_pool", "_name");
                        let custom_name = sheet
                            .get(&name_key)
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let label = custom_name
                            .map(str::to_string)
                            .unwrap_or_else(|| {
                                field.label.trim_end_matches(" Pool").to_string()
                            });
                        let die_summary = match mode {
                            "d8" => String::from("d8"),
                            "hinder" => String::from("d4 (Hinder)"),
                            "use" => {
                                let die_key = field.id.replace("_pool", "_die");
                                let sides = sheet
                                    .get(&die_key)
                                    .and_then(|v| v.as_u64())
                                    .map(|n| n as u32)
                                    .unwrap_or(8);
                                if sides < 4 {
                                    continue;
                                }
                                format!("d{sides}")
                            }
                            _ => continue,
                        };
                        entries.push(SelectedPoolEntry {
                            label,
                            die_summary,
                            key: PoolSelectionKey::ChoiceOff {
                                field_id: field.id.clone(),
                            },
                        });
                    } else if group == "values" {
                        let die_key = field.id.trim_end_matches("_pool");
                        let sides = sheet
                            .get(die_key)
                            .and_then(|v| v.as_u64())
                            .map(|n| n as u32)
                            .unwrap_or(0);
                        if sides < 4 {
                            continue;
                        }
                        let label = section
                            .fields
                            .iter()
                            .find(|f| f.id == die_key)
                            .map(|f| f.label.clone())
                            .unwrap_or_else(|| {
                                field.label.trim_end_matches(" Pool").to_string()
                            });
                        let die_summary = match mode {
                            "use" => format!("d{sides}"),
                            "question" => format!("3xd{sides} (Question)"),
                            _ => continue,
                        };
                        entries.push(SelectedPoolEntry {
                            label,
                            die_summary,
                            key: PoolSelectionKey::ChoiceOff {
                                field_id: field.id.clone(),
                            },
                        });
                    }
                }
                FieldKind::TraitList {
                    pool_toggle: true,
                    has_count,
                    default_items,
                    ..
                } => {
                    if matches!(
                        group,
                        "growth_pool" | "session_records" | "talents" | "milestones"
                    ) {
                        continue;
                    }
                    let items: Vec<TraitListItem> = sheet
                        .get(&field.id)
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_else(|| default_items.to_vec());
                    for (idx, item) in items.iter().enumerate() {
                        if !item.active || item.die < 4 {
                            continue;
                        }
                        let die_summary = if group == "trait_statements" {
                            format!("3xd{}", item.die)
                        } else if *has_count && item.count > 1 {
                            format!("{}xd{}", item.count, item.die)
                        } else {
                            format!("d{}", item.die)
                        };
                        let chip_label = if item.name.trim().is_empty() {
                            format!("{} {}", field.label, idx + 1)
                        } else {
                            item.name.clone()
                        };
                        entries.push(SelectedPoolEntry {
                            label: chip_label,
                            die_summary,
                            key: PoolSelectionKey::TraitListItem {
                                field_id: field.id.clone(),
                                index: idx,
                            },
                        });
                    }
                }
                _ => {}
            }
        }
    }
    entries
}

fn deselect_pool_entry(
    sheet: &mut serde_json::Map<String, serde_json::Value>,
    key: &PoolSelectionKey,
    pack: &SystemPack,
) -> bool {
    match key {
        PoolSelectionKey::BoolToggle { toggle_id } => {
            sheet.insert(toggle_id.clone(), serde_json::Value::from(false));
            true
        }
        PoolSelectionKey::ChoiceOff { field_id } => {
            sheet.insert(field_id.clone(), serde_json::Value::from("off"));
            true
        }
        PoolSelectionKey::ZeroDie { field_id } => {
            sheet.insert(field_id.clone(), serde_json::Value::from(0));
            true
        }
        PoolSelectionKey::TraitListItem { field_id, index } => {
            let default_items = pack
                .manifest
                .sections
                .iter()
                .flat_map(|s| &s.fields)
                .find(|f| &f.id == field_id)
                .and_then(|f| match &f.kind {
                    FieldKind::TraitList { default_items, .. } => Some(default_items.as_slice()),
                    _ => None,
                })
                .unwrap_or(&[]);
            let mut items: Vec<TraitListItem> = sheet
                .get(field_id)
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_else(|| default_items.to_vec());
            if let Some(item) = items.get_mut(*index) {
                item.active = false;
                if let Ok(val) = serde_json::to_value(&items) {
                    sheet.insert(field_id.clone(), val);
                    return true;
                }
            }
            false
        }
    }
}

fn clear_selected_pool_entries(
    sheet: &mut serde_json::Map<String, serde_json::Value>,
    entries: &[SelectedPoolEntry],
    pack: &SystemPack,
) -> bool {
    let mut changed = false;
    for entry in entries {
        changed |= deselect_pool_entry(sheet, &entry.key, pack);
    }
    changed
}

fn resolve_actor_roll_action<'a>(
    pack: &'a SystemPack,
    current_id: &str,
) -> Option<&'a atelier_core::system_pack::RollAction> {
    pack.manifest
        .roll_actions
        .iter()
        .find(|a| !a.gm_only && a.id == current_id)
        .or_else(|| pack.manifest.roll_actions.iter().find(|a| !a.gm_only))
}

fn is_custom_opposition_action(action_id: &str) -> bool {
    action_id == OPP_ACTION_CUSTOM_DICE || action_id == OPP_ACTION_CUSTOM_TARGET
}

fn resolve_opposition_action(pack: Option<&SystemPack>, current_id: &str) -> (String, String) {
    if current_id == OPP_ACTION_CUSTOM_DICE {
        return (
            String::from(OPP_ACTION_CUSTOM_DICE),
            String::from("Custom Roll"),
        );
    }
    if current_id == OPP_ACTION_CUSTOM_TARGET {
        return (
            String::from(OPP_ACTION_CUSTOM_TARGET),
            String::from("Custom Target"),
        );
    }
    if let Some(pack) = pack {
        if let Some(action) = pack
            .manifest
            .roll_actions
            .iter()
            .find(|a| a.gm_only && a.id == current_id)
        {
            return (action.id.clone(), action.label.clone());
        }
        if let Some(first) = pack.manifest.roll_actions.iter().find(|a| a.gm_only) {
            return (first.id.clone(), first.label.clone());
        }
    }
    (
        String::from(OPP_ACTION_CUSTOM_DICE),
        String::from("Custom Roll"),
    )
}

fn gm_field_relevant_for_action(field_id: &str, action_id: &str) -> bool {
    match field_id {
        "gm_bank_pp" => true,
        "challenge_pool_dice" => action_id == "roll_challenge_pool",
        "doom_pool_dice" => action_id == "roll_doom_pool",
        "crisis_pool_dice" => action_id == "roll_crisis_pool",
        "opp_extra_dice" => action_id.starts_with("diff_"),
        "gm_dc_level" => action_id == "gm_dc_by_level",
        "gm_dc_adjustment" => {
            action_id == "gm_dc_by_level" || action_id.starts_with("gm_dc_simple_")
        }
        _ => !is_custom_opposition_action(action_id),
    }
}

fn beat_queued_challenge(outcome: &dice::RollOutcome, matched_target: Option<i32>) -> bool {
    if outcome.all_excluded {
        return false;
    }
    if let Some(won) = outcome.beat_target {
        return won;
    }
    matched_target.is_none_or(|t| outcome.total >= t)
}

fn die_step_label(sides: u32) -> String {
    if sides == 0 {
        String::from("None")
    } else {
        format!("d{sides}")
    }
}

fn render_copy_id_popup(
    ctx: &egui::Context,
    id_salt: &str,
    constrain_rect: egui::Rect,
    anchor_rect: egui::Rect,
    anchor_hovered: bool,
    heading: &str,
    value: &str,
) -> bool {
    let id = egui::Id::new(id_salt);
    let est_h = ctx
        .memory(|m| m.area_rect(id))
        .map(|r| r.height())
        .unwrap_or(72.0);
    let place_above = anchor_rect.bottom() + 6.0 + est_h > constrain_rect.bottom()
        && anchor_rect.top() - 6.0 - est_h >= constrain_rect.top();
    let (pivot, popup_pos) = if place_above {
        (
            egui::Align2::RIGHT_BOTTOM,
            egui::pos2(anchor_rect.right(), anchor_rect.top() - 6.0),
        )
    } else {
        (
            egui::Align2::RIGHT_TOP,
            egui::pos2(anchor_rect.right(), anchor_rect.bottom() + 6.0),
        )
    };
    let mut popup_focused = false;
    let area_resp = egui::Area::new(id)
        .order(egui::Order::Tooltip)
        .pivot(pivot)
        .fixed_pos(popup_pos)
        .constrain_to(constrain_rect)
        .show(ctx, |ui| {
            theme::hud_pill_frame().show(ui, |ui| {
                ui.label(theme::muted(heading));
                let mut ro = value;
                let edit_resp = ui.add(
                    egui::TextEdit::singleline(&mut ro)
                        .font(egui::FontId::monospace(12.0))
                        .desired_width((constrain_rect.width() - 48.0).clamp(180.0, 460.0)),
                );
                popup_focused = edit_resp.has_focus();
            });
        });
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let over_button = pointer.is_some_and(|p| anchor_rect.expand(4.0).contains(p));
    let over_popup = pointer.is_some_and(|p| area_resp.response.rect.expand(8.0).contains(p));
    anchor_hovered || over_button || over_popup || popup_focused
}

fn render_log_pill(
    ui: &mut egui::Ui,
    text: impl Into<String>,
    fg: egui::Color32,
    bg: egui::Color32,
    border: egui::Color32,
    monospace: bool,
) -> egui::Response {
    let mut rich = egui::RichText::new(text.into()).size(11.5).color(fg);
    if monospace {
        rich = rich.family(egui::FontFamily::Monospace);
    }
    egui::Frame::NONE
        .fill(bg)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| ui.label(rich))
        .response
}

fn format_die_chip_label(raw: &str) -> String {
    if let Some((die, val)) = raw.split_once(':') {
        format!("{die}: {val}")
    } else {
        raw.to_string()
    }
}

fn render_roll_summary_str(ui: &mut egui::Ui, summary: &str, compact: bool) {
    if let Some(parsed) = dice::parse_roll_log_content(summary) {
        render_parsed_roll_summary(ui, &parsed, compact, true);
    } else {
        ui.add(egui::Label::new(theme::mono(summary)).wrap());
    }
}

fn render_parsed_roll_summary(
    ui: &mut egui::Ui,
    parsed: &dice::ParsedRollSummary,
    compact: bool,
    show_header: bool,
) {
    const STATUS_OK_BG: egui::Color32 = egui::Color32::from_rgb(24, 56, 43);

    if show_header {
        if let Some(header) = &parsed.header {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(header)
                        .size(12.0)
                        .strong()
                        .color(theme::ACCENT_SAPPHIRE),
                )
                .wrap(),
            );
        }
    }

    let total_color = if parsed.is_fail {
        theme::STATUS_DANGER
    } else if parsed.is_pass {
        theme::STATUS_OK
    } else {
        theme::ACCENT_BRASS
    };

    let chip_count = parsed.kept_dice.len()
        + parsed.extra_kept.len()
        + parsed.unkept_dice.len()
        + parsed.extra_other.len()
        + parsed.excluded_dice.len();

    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(&parsed.headline_total)
                .size(if compact { 14.0 } else { 15.5 })
                .strong()
                .color(total_color),
        );
        if let Some(target) = &parsed.target_result {
            let (fg, bg, border) = if parsed.is_fail {
                (
                    theme::STATUS_DANGER,
                    theme::STATUS_DANGER_BG,
                    theme::STATUS_DANGER,
                )
            } else {
                (theme::STATUS_OK, STATUS_OK_BG, theme::STATUS_OK)
            };
            render_log_pill(ui, target, fg, bg, border, false);
        }
        if let Some(eff) = &parsed.effect {
            render_log_pill(
                ui,
                eff,
                theme::ACCENT_BRASS,
                theme::ACCENT_BRASS_BG,
                theme::ACCENT_BRASS,
                false,
            );
        }
        if compact && (chip_count > 4 || (chip_count == 0 && parsed.modifier.is_none())) {
            let mut summary_bits = Vec::new();
            let kept_total = parsed.kept_dice.len() + parsed.extra_kept.len();
            if kept_total > 0 {
                summary_bits.push(format!("{kept_total} kept"));
            }
            let unkept_total = parsed.unkept_dice.len() + parsed.extra_other.len();
            if unkept_total > 0 {
                summary_bits.push(format!("{unkept_total} unkept"));
            }
            if !parsed.excluded_dice.is_empty() {
                summary_bits.push(format!("{} excluded", parsed.excluded_dice.len()));
            }
            if let Some(m) = &parsed.modifier {
                summary_bits.push(format!("mod {m}"));
            }
            if !summary_bits.is_empty() {
                ui.label(theme::muted(summary_bits.join(" · ")));
            }
        }
    });

    if (chip_count > 0 || parsed.modifier.is_some()) && (!compact || chip_count <= 4) {
        ui.horizontal_wrapped(|ui| {
            for die in &parsed.kept_dice {
                render_log_pill(
                    ui,
                    format_die_chip_label(die),
                    theme::TEXT_PRIMARY,
                    theme::BG_ELEVATED,
                    theme::BORDER_STRONG,
                    true,
                );
            }
            for die in &parsed.extra_kept {
                render_log_pill(
                    ui,
                    format!("+ {}", format_die_chip_label(die)),
                    theme::TEXT_PRIMARY,
                    theme::ACCENT_SAPPHIRE_BG,
                    theme::ACCENT_SAPPHIRE,
                    true,
                );
            }
            if let Some(m) = &parsed.modifier {
                render_log_pill(
                    ui,
                    m,
                    theme::ACCENT_BRASS,
                    theme::BG_PANEL,
                    theme::BORDER_SUBTLE,
                    true,
                );
            }
            for die in parsed.unkept_dice.iter().chain(parsed.extra_other.iter()) {
                render_log_pill(
                    ui,
                    format_die_chip_label(die),
                    theme::TEXT_MUTED,
                    theme::BG_INPUT,
                    theme::BORDER_SUBTLE,
                    true,
                )
                .on_hover_text("Unkept / dropped die");
            }
            for die in &parsed.excluded_dice {
                render_log_pill(
                    ui,
                    format_die_chip_label(die),
                    theme::STATUS_DANGER,
                    theme::STATUS_DANGER_BG,
                    theme::STATUS_DANGER,
                    true,
                )
                .on_hover_text("Excluded die");
            }
        });
    }

    if !compact {
        if let Some(note) = &parsed.excluded_note {
            if parsed.excluded_dice.is_empty() {
                ui.label(
                    egui::RichText::new(note)
                        .size(11.0)
                        .color(theme::STATUS_DANGER),
                );
            }
        }
        if let Some(expr) = &parsed.expression {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(expr)
                        .family(egui::FontFamily::Monospace)
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                )
                .wrap(),
            );
        }
    }
}

fn render_log_entry_contents(
    ui: &mut egui::Ui,
    entry: &atelier_core::campaign::LogEntry,
    compact: bool,
) {
    let local_time = format_local_log_timestamp(entry.created_at);
    let full_time = format_local_log_datetime(entry.created_at);
    let parsed = dice::parse_roll_log_content(&entry.content);

    ui.horizontal_wrapped(|ui| {
        ui.strong(&entry.actor);
        ui.label(theme::muted(local_time))
            .on_hover_text(format!("[{}] · {full_time}", entry.kind));
        if compact {
            if let Some(header) = parsed.as_ref().and_then(|p| p.header.as_deref()) {
                ui.label(
                    egui::RichText::new(header)
                        .size(11.5)
                        .strong()
                        .color(theme::ACCENT_SAPPHIRE),
                );
            }
        }
    });

    let Some(parsed) = parsed else {
        ui.add(egui::Label::new(theme::mono(&entry.content)).wrap());
        return;
    };

    render_parsed_roll_summary(ui, &parsed, compact, !compact);
}

fn format_local_log_timestamp(utc_secs: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(utc_secs, 0)
        .map(|dt| dt.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
        .unwrap_or_else(|| String::from("--:--:--"))
}

fn format_local_log_datetime(utc_secs: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(utc_secs, 0)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S %:z")
                .to_string()
        })
        .unwrap_or_else(|| String::from("Unknown timestamp"))
}

fn sync_linked_token_labels(snap: &mut CampaignSnapshot, actor: &ActorRecord) {
    for token in &mut snap.tokens {
        if token.actor_id == Some(actor.id) {
            token.label = actor.name.clone();
        }
    }
}

fn current_unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn scene_image_dimensions(
    store: Option<&CampaignStore>,
    canvas: &CanvasState,
    hash: Option<&str>,
) -> Option<[u32; 2]> {
    let h = hash?;
    if let Some(cached) = canvas.map_texture.as_ref().filter(|t| t.hash == h) {
        return Some(cached.size);
    }
    if let Some([w, h]) = store.and_then(|s| s.load_asset_dimensions(h).ok().flatten()) {
        if w > 0 && h > 0 {
            return Some([w, h]);
        }
    }
    canvas.map_thumbnails.get(h).map(|t| t.size)
}

fn fit_thumbnail_size(src: [u32; 2], max_w: f32, max_h: f32) -> egui::Vec2 {
    let w = src[0].max(1) as f32;
    let h = src[1].max(1) as f32;
    let scale = (max_w / w).min(max_h / h);
    egui::vec2((w * scale).max(1.0), (h * scale).max(1.0))
}

fn load_campaign_bundle_blocking(path: &Path) -> Result<LoadedCampaignBundle, String> {
    let store = CampaignStore::open(path).map_err(|err| format!("Open error: {err}"))?;
    let snapshot = store
        .load_snapshot()
        .map_err(|err| format!("Load error: {err}"))?;
    Ok(LoadedCampaignBundle { store, snapshot })
}

fn shorten_map_name(name: &str, max_chars: usize) -> String {
    let trimmed = name.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let prefix: String = trimmed.chars().take(keep).collect();
    format!("{}…", prefix.trim_end())
}

#[cfg(test)]
fn shorten_lobby_id(id: &str) -> String {
    let head = 12;
    let tail = 8;
    let char_count = id.chars().count();
    if char_count <= head + tail + 3 {
        id.to_string()
    } else {
        let prefix: String = id.chars().take(head).collect();
        let suffix: String = id.chars().skip(char_count - tail).collect();
        format!("{prefix}...{suffix}")
    }
}

fn dnd_edition_display_label(edition: &str) -> String {
    match edition.trim() {
        "2014" => String::from("D&D 5e (2014)"),
        "2024" => String::from("D&D 5.5e (2024)"),
        other => other.to_string(),
    }
}

fn compendium_category_display_label(cat: &str) -> String {
    match cat.trim().to_ascii_lowercase().as_str() {
        "classes" => String::from("Classes"),
        "subclasses" => String::from("Subclasses"),
        "species" => String::from("Species"),
        "ancestries" => String::from("Ancestries"),
        "backgrounds" => String::from("Backgrounds"),
        "feats" => String::from("Feats"),
        "items" => String::from("Items"),
        "spells" => String::from("Spells"),
        "monsters" => String::from("Monsters"),
        "traits" => String::from("Traits"),
        "tables" => String::from("Tables"),
        _ => preview_title_case(cat),
    }
}

fn preview_title_case(raw: &str) -> String {
    raw.split(['_', '-', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut s = first.to_uppercase().to_string();
                    s.push_str(chars.as_str());
                    s
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn format_signed_mod(score: i64) -> String {
    let m = (score - 10).div_euclid(2);
    if m >= 0 {
        format!("+{m}")
    } else {
        m.to_string()
    }
}

fn json_string_opt(val: &serde_json::Value) -> Option<String> {
    match val {
        serde_json::Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(if *b { "Yes" } else { "No" }.to_string()),
        _ => None,
    }
}

fn json_string_list(val: &serde_json::Value) -> Vec<String> {
    match val {
        serde_json::Value::Array(arr) => arr.iter().filter_map(json_string_opt).collect(),
        serde_json::Value::String(s) => s
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn format_damage_parts(val: &serde_json::Value) -> Option<String> {
    let arr = val.as_array()?;
    let parts: Vec<String> = arr
        .iter()
        .filter_map(|part| {
            let formula = part.get("formula").and_then(serde_json::Value::as_str)?;
            let dtype = part
                .get("damage_type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let avg = part
                .get("average")
                .and_then(serde_json::Value::as_i64)
                .map(|n| format!("{n} "))
                .unwrap_or_default();
            Some(if dtype.is_empty() {
                format!("{avg}({formula})")
            } else {
                format!("{avg}({formula}) {dtype}")
            })
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" + "))
}

fn preview_kv_line(ui: &mut egui::Ui, label: &str, value: &str) {
    if value.trim().is_empty() {
        return;
    }
    let mut job = egui::text::LayoutJob::default();
    let bold = egui::TextFormat {
        font_id: egui::FontId::proportional(13.0),
        color: theme::TEXT_PRIMARY,
        ..Default::default()
    };
    let body = egui::TextFormat {
        font_id: egui::FontId::proportional(13.0),
        color: theme::TEXT_MUTED,
        ..Default::default()
    };
    job.append(&format!("{label}: "), 0.0, bold);
    job.append(value.trim(), 0.0, body);
    ui.add(egui::Label::new(job).wrap());
}

fn render_preview_kv_card(ui: &mut egui::Ui, rows: &[(&str, String)]) {
    let visible: Vec<(&str, &str)> = rows
        .iter()
        .filter_map(|(k, v)| {
            let trimmed = v.trim();
            (!trimmed.is_empty()).then_some((*k, trimmed))
        })
        .collect();
    if visible.is_empty() {
        return;
    }
    theme::card_frame().fill(theme::BG_CARD).show(ui, |ui| {
        for (label, value) in visible {
            preview_kv_line(ui, label, value);
        }
    });
}

fn split_md_table_row(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let inner = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed.strip_prefix('|').unwrap_or(trimmed));
    inner
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn is_md_table_separator(line: &str) -> Option<usize> {
    if !line.contains('|') {
        return None;
    }
    let cells = split_md_table_row(line);
    if cells.len() < 2 {
        return None;
    }
    let valid = cells.iter().all(|cell| {
        let stripped = cell.trim().trim_start_matches(':').trim_end_matches(':');
        !stripped.is_empty() && stripped.chars().all(|c| c == '-')
    });
    valid.then_some(cells.len())
}

fn parse_md_table_block(
    lines: &[&str],
    start: usize,
) -> Option<(Vec<String>, Vec<Vec<String>>, usize)> {
    let header_line = lines.get(start)?.trim();
    let sep_line = lines.get(start + 1)?.trim();
    if !header_line.contains('|') {
        return None;
    }
    let sep_cols = is_md_table_separator(sep_line)?;
    let mut headers = split_md_table_row(header_line);
    if headers.len() < 2 || headers.len() != sep_cols {
        return None;
    }
    let col_count = headers.len();
    let mut rows = Vec::new();
    let mut end = start + 2;
    while end < lines.len() {
        let row_line = lines[end].trim();
        if row_line.is_empty() || !row_line.contains('|') {
            break;
        }
        let mut cells = split_md_table_row(row_line);
        cells.resize(col_count, String::new());
        rows.push(cells);
        end += 1;
    }
    if headers.iter().all(|h| h.is_empty()) {
        headers.clear();
    }
    Some((headers, rows, end))
}

fn has_markdown_table(text: &str) -> bool {
    if !text.contains('|') {
        return false;
    }
    let lines: Vec<&str> = text.lines().collect();
    (0..lines.len()).any(|i| parse_md_table_block(&lines, i).is_some())
}

fn append_markdown_inline(
    job: &mut egui::text::LayoutJob,
    text: &str,
    base_size: f32,
    base_color: egui::Color32,
    base_bold: bool,
    base_italic: bool,
) {
    fn text_format(size: f32, color: egui::Color32, bold: bool, italic: bool) -> egui::TextFormat {
        egui::TextFormat {
            font_id: if bold {
                egui::FontId::new(size, theme::semibold_family())
            } else {
                egui::FontId::proportional(size)
            },
            color,
            italics: italic,
            ..Default::default()
        }
    }

    fn flush_plain(
        job: &mut egui::text::LayoutJob,
        buf: &mut String,
        size: f32,
        color: egui::Color32,
        bold: bool,
        italic: bool,
    ) {
        if !buf.is_empty() {
            job.append(buf, 0.0, text_format(size, color, bold, italic));
            buf.clear();
        }
    }

    let mut rest = text;
    let mut plain = String::new();

    while !rest.is_empty() {
        if let Some(after_esc) = rest.strip_prefix('\\') {
            if let Some(ch) = after_esc.chars().next() {
                if matches!(ch, '*' | '_' | '`' | '[' | ']' | '\\') {
                    plain.push(ch);
                    rest = &after_esc[ch.len_utf8()..];
                    continue;
                }
            }
        }

        if let Some(after) = rest.strip_prefix("***") {
            if let Some(end) = after.find("***") {
                if end > 0 {
                    flush_plain(job, &mut plain, base_size, base_color, base_bold, base_italic);
                    append_markdown_inline(job, &after[..end], base_size, base_color, true, true);
                    rest = &after[end + 3..];
                    continue;
                }
            }
        }

        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                if end > 0 {
                    flush_plain(job, &mut plain, base_size, base_color, base_bold, base_italic);
                    append_markdown_inline(job, &after[..end], base_size, base_color, true, base_italic);
                    rest = &after[end + 2..];
                    continue;
                }
            }
        }

        if let Some(after) = rest.strip_prefix('*') {
            if let Some(end) = after.find('*') {
                if end > 0 && !after[..end].starts_with(' ') && !after[..end].ends_with(' ') {
                    flush_plain(job, &mut plain, base_size, base_color, base_bold, base_italic);
                    append_markdown_inline(job, &after[..end], base_size, base_color, base_bold, true);
                    rest = &after[end + 1..];
                    continue;
                }
            }
        }

        if let Some(after) = rest.strip_prefix('_') {
            let prev_ok = plain.chars().last().is_none_or(|c| !c.is_alphanumeric());
            if prev_ok {
                if let Some(end) = after.find('_') {
                    let inner = &after[..end];
                    let after_end = &after[end + 1..];
                    let next_ok = after_end.chars().next().is_none_or(|c| !c.is_alphanumeric());
                    if end > 0
                        && next_ok
                        && !inner.starts_with(' ')
                        && !inner.ends_with(' ')
                    {
                        flush_plain(job, &mut plain, base_size, base_color, base_bold, base_italic);
                        append_markdown_inline(job, inner, base_size, base_color, base_bold, true);
                        rest = after_end;
                        continue;
                    }
                }
            }
        }

        if let Some(after) = rest.strip_prefix('`') {
            if let Some(end) = after.find('`') {
                if end > 0 {
                    flush_plain(job, &mut plain, base_size, base_color, base_bold, base_italic);
                    job.append(
                        &after[..end],
                        0.0,
                        egui::TextFormat {
                            font_id: egui::FontId::new((base_size - 0.5).max(10.5), egui::FontFamily::Monospace),
                            color: base_color,
                            background: theme::BG_INPUT,
                            ..Default::default()
                        },
                    );
                    rest = &after[end + 1..];
                    continue;
                }
            }
        }

        if rest.starts_with('[') {
            if let Some(close_bracket) = rest[1..].find("](") {
                let label = &rest[1..1 + close_bracket];
                let url_part = &rest[1 + close_bracket + 2..];
                if let Some(close_paren) = url_part.find(')') {
                    let url_inner = url_part[..close_paren].trim();
                    if !label.is_empty() && !url_inner.contains('\n') {
                        flush_plain(job, &mut plain, base_size, base_color, base_bold, base_italic);
                        append_markdown_inline(job, label, base_size, base_color, base_bold, base_italic);
                        rest = &url_part[close_paren + 1..];
                        continue;
                    }
                }
            }
        }

        if let Some(ch) = rest.chars().next() {
            plain.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }

    flush_plain(job, &mut plain, base_size, base_color, base_bold, base_italic);
}

fn markdown_inline_job(
    text: &str,
    size: f32,
    color: egui::Color32,
    bold: bool,
    italic: bool,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    append_markdown_inline(&mut job, text, size, color, bold, italic);
    job
}

fn needs_markdown_block_layout(text: &str) -> bool {
    if text.contains('\n') || has_markdown_table(text) {
        return true;
    }
    let trimmed = text.trim_start();
    trimmed.starts_with('#')
        || trimmed.starts_with("> ")
        || trimmed.starts_with("- ")
        || trimmed.starts_with("* ")
        || trimmed.starts_with("+ ")
        || trimmed == "---"
        || trimmed == "***"
        || trimmed == "___"
}

fn parse_ordered_list_item(trimmed: &str) -> Option<(&str, &str)> {
    let dot_idx = trimmed.find(". ")?;
    if dot_idx == 0 || dot_idx > 3 {
        return None;
    }
    let num = &trimmed[..dot_idx];
    num.chars().all(|c| c.is_ascii_digit()).then_some((num, trimmed[dot_idx + 2..].trim_start()))
}

fn parse_unordered_list_item(trimmed: &str) -> Option<&str> {
    trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("+ "))
        .or_else(|| trimmed.strip_prefix("• "))
        .map(str::trim_start)
}

fn is_md_horizontal_rule(trimmed: &str) -> bool {
    trimmed.len() >= 3
        && (trimmed.chars().all(|c| c == '-')
            || trimmed.chars().all(|c| c == '*')
            || trimmed.chars().all(|c| c == '_'))
}

fn render_preview_markdown_text(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    text: &str,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    let mut idx = 0usize;
    let mut table_idx = 0usize;
    let mut para_buf: Vec<&str> = Vec::new();

    let flush_para = |ui: &mut egui::Ui, buf: &mut Vec<&str>| {
        if buf.is_empty() {
            return;
        }
        let joined = buf.join(" ");
        let clean = joined.trim();
        if !clean.is_empty() {
            let job = markdown_inline_job(clean, 13.0, theme::TEXT_PRIMARY, false, false);
            ui.add(egui::Label::new(job).wrap());
            ui.add_space(3.0);
        }
        buf.clear();
    };

    ui.push_id(id_salt, |ui| {
        while idx < lines.len() {
            let line = lines[idx];
            let line_trimmed = line.trim();

            if line_trimmed.is_empty() {
                flush_para(ui, &mut para_buf);
                idx += 1;
                continue;
            }

            if let Some((headers, rows, next_idx)) = parse_md_table_block(&lines, idx) {
                flush_para(ui, &mut para_buf);
                ui.add_space(4.0);
                render_table_grid(ui, ("md_tbl", table_idx), &headers, &rows);
                ui.add_space(6.0);
                table_idx += 1;
                idx = next_idx;
                continue;
            }

            if is_md_horizontal_rule(line_trimmed) {
                flush_para(ui, &mut para_buf);
                ui.separator();
                idx += 1;
                continue;
            }

            let hash_count = line_trimmed.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hash_count) && line_trimmed[hash_count..].starts_with(' ') {
                flush_para(ui, &mut para_buf);
                let heading_text = line_trimmed[hash_count..].trim();
                let (size, color) = match hash_count {
                    1 | 2 => (15.5, theme::ACCENT_BRASS),
                    3 | 4 => (14.2, theme::ACCENT_BRASS),
                    _ => (13.5, theme::TEXT_PRIMARY),
                };
                ui.add_space(4.0);
                let job = markdown_inline_job(heading_text, size, color, true, false);
                ui.add(egui::Label::new(job).wrap());
                if hash_count <= 3 {
                    ui.separator();
                }
                idx += 1;
                continue;
            }

            if let Some(quote_rest) = line_trimmed.strip_prefix('>') {
                flush_para(ui, &mut para_buf);
                let mut quote_parts = vec![quote_rest.trim()];
                idx += 1;
                while idx < lines.len() {
                    let next_t = lines[idx].trim();
                    if let Some(next_q) = next_t.strip_prefix('>') {
                        quote_parts.push(next_q.trim());
                        idx += 1;
                    } else {
                        break;
                    }
                }
                let q_text = quote_parts.join("\n");
                ui.indent(("md_quote", idx), |ui| {
                    let job = markdown_inline_job(&q_text, 12.8, theme::TEXT_MUTED, false, true);
                    ui.add(egui::Label::new(job).wrap());
                });
                ui.add_space(3.0);
                continue;
            }

            if let Some(item_start) = parse_unordered_list_item(line_trimmed) {
                flush_para(ui, &mut para_buf);
                let mut item_parts = vec![item_start];
                idx += 1;
                while idx < lines.len() {
                    let next_l = lines[idx];
                    let next_t = next_l.trim();
                    if next_t.is_empty()
                        || parse_unordered_list_item(next_t).is_some()
                        || parse_ordered_list_item(next_t).is_some()
                        || next_t.starts_with('#')
                        || next_t.starts_with('|')
                        || is_md_horizontal_rule(next_t)
                    {
                        break;
                    }
                    if next_l.starts_with(' ') || next_l.starts_with('\t') {
                        item_parts.push(next_t);
                        idx += 1;
                    } else {
                        break;
                    }
                }
                let item_body = item_parts.join(" ");
                ui.horizontal_top(|ui| {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("•").color(theme::ACCENT_BRASS));
                    let job = markdown_inline_job(&item_body, 13.0, theme::TEXT_PRIMARY, false, false);
                    ui.add(egui::Label::new(job).wrap());
                });
                continue;
            }

            if let Some((num, item_start)) = parse_ordered_list_item(line_trimmed) {
                flush_para(ui, &mut para_buf);
                let mut item_parts = vec![item_start];
                idx += 1;
                while idx < lines.len() {
                    let next_l = lines[idx];
                    let next_t = next_l.trim();
                    if next_t.is_empty()
                        || parse_unordered_list_item(next_t).is_some()
                        || parse_ordered_list_item(next_t).is_some()
                        || next_t.starts_with('#')
                        || next_t.starts_with('|')
                        || is_md_horizontal_rule(next_t)
                    {
                        break;
                    }
                    if next_l.starts_with(' ') || next_l.starts_with('\t') {
                        item_parts.push(next_t);
                        idx += 1;
                    } else {
                        break;
                    }
                }
                let item_body = item_parts.join(" ");
                ui.horizontal_top(|ui| {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(format!("{num}.")).color(theme::ACCENT_BRASS));
                    let job = markdown_inline_job(&item_body, 13.0, theme::TEXT_PRIMARY, false, false);
                    ui.add(egui::Label::new(job).wrap());
                });
                continue;
            }

            para_buf.push(line_trimmed);
            idx += 1;
        }
        flush_para(ui, &mut para_buf);
    });
}

fn render_compendium_action_block(ui: &mut egui::Ui, heading: &str, arr: &[serde_json::Value]) {
    if arr.is_empty() {
        return;
    }
    ui.add_space(6.0);
    ui.strong(heading);
    ui.separator();
    for item in arr {
        let Some(name) = item.get("name").and_then(serde_json::Value::as_str) else {
            if let Some(line) = json_string_opt(item) {
                let job = markdown_inline_job(&format!("• {line}"), 13.0, theme::TEXT_PRIMARY, false, false);
                ui.add(egui::Label::new(job).wrap());
            }
            continue;
        };
        let mut meta = Vec::new();
        if let Some(act) = item.get("activation").and_then(serde_json::Value::as_str) {
            if !act.is_empty() && !act.eq_ignore_ascii_case("passive") {
                meta.push(preview_title_case(act));
            }
        }
        if let Some(rec) = item.get("recharge").and_then(serde_json::Value::as_str) {
            if !rec.is_empty() {
                meta.push(format!("Recharge {rec}"));
            }
        }
        if let Some(uses) = item.get("uses").and_then(serde_json::Value::as_i64) {
            meta.push(format!("{uses}/use"));
        }
        if let Some(atk) = item.get("attack_bonus").and_then(serde_json::Value::as_i64) {
            let kind = item
                .get("attack_type")
                .and_then(serde_json::Value::as_str)
                .map(preview_title_case)
                .unwrap_or_else(|| String::from("Attack"));
            let sign = if atk >= 0 { "+" } else { "" };
            meta.push(format!("{kind} {sign}{atk}"));
        }
        if let Some(dc) = item.get("save_dc").and_then(serde_json::Value::as_i64) {
            let ab = item
                .get("save_ability")
                .and_then(serde_json::Value::as_str)
                .map(str::to_ascii_uppercase)
                .unwrap_or_else(|| String::from("Save"));
            meta.push(format!("{ab} DC {dc}"));
        }
        if let Some(dmg) = item.get("damage_parts").and_then(format_damage_parts) {
            meta.push(dmg);
        }
        if let Some(heal) = item.get("healing_formula").and_then(serde_json::Value::as_str) {
            if !heal.is_empty() {
                meta.push(format!("Heal {heal}"));
            }
        }

        let mut job = egui::text::LayoutJob::default();
        job.append(
            name,
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::new(13.5, theme::semibold_family()),
                color: theme::TEXT_PRIMARY,
                ..Default::default()
            },
        );
        if !meta.is_empty() {
            job.append(
                &format!(" ({})", meta.join(" · ")),
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::proportional(12.5),
                    color: theme::TEXT_MUTED,
                    italics: true,
                    ..Default::default()
                },
            );
        }
        let desc_opt = item
            .get("description")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let desc_needs_blocks = desc_opt.is_some_and(needs_markdown_block_layout);
        if let Some(desc) = desc_opt {
            if !desc_needs_blocks {
                job.append(
                    ". ",
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(13.0),
                        color: theme::TEXT_PRIMARY,
                        ..Default::default()
                    },
                );
                append_markdown_inline(&mut job, desc, 13.0, theme::TEXT_PRIMARY, false, false);
            }
        }
        ui.add(egui::Label::new(job).wrap());
        if let Some(desc) = desc_opt {
            if desc_needs_blocks {
                render_preview_markdown_text(ui, (heading, name), desc);
            }
        }
        ui.add_space(4.0);
    }
}

fn render_creature_preview(ui: &mut egui::Ui, data: &serde_json::Map<String, serde_json::Value>) {
    let mut subtitle = Vec::new();
    if let Some(sz) = data.get("size").and_then(serde_json::Value::as_str) {
        subtitle.push(sz.to_string());
    }
    if let Some(ct) = data.get("creature_type").and_then(serde_json::Value::as_str) {
        let mut s = ct.to_string();
        if let Some(sub) = data.get("subtype").and_then(serde_json::Value::as_str) {
            if !sub.is_empty() {
                s.push_str(&format!(" ({sub})"));
            }
        }
        subtitle.push(s);
    }
    if let Some(al) = data.get("alignment").and_then(serde_json::Value::as_str) {
        if !al.is_empty() {
            subtitle.push(al.to_string());
        }
    }
    if !subtitle.is_empty() {
        ui.add(egui::Label::new(theme::muted(subtitle.join(", "))).wrap());
        ui.add_space(4.0);
    }

    let mut card_rows = Vec::new();
    if let Some(ac) = data.get("ac").and_then(serde_json::Value::as_i64) {
        let notes = data
            .get("ac_notes")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| format!(" ({s})"))
            .unwrap_or_default();
        card_rows.push(("AC", format!("{ac}{notes}")));
    }
    if let Some(hp) = data.get("hp").and_then(serde_json::Value::as_i64) {
        let formula = data
            .get("hp_formula")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| format!(" ({s})"))
            .unwrap_or_default();
        card_rows.push(("HP", format!("{hp}{formula}")));
    }
    if let Some(speed) = data.get("speed").and_then(serde_json::Value::as_object) {
        let parts: Vec<String> = speed
            .iter()
            .filter_map(|(k, v)| Some(format!("{} {} ft.", preview_title_case(k), json_string_opt(v)?)))
            .collect();
        if !parts.is_empty() {
            card_rows.push(("Speed", parts.join(", ")));
        }
    }
    if let Some(init) = data.get("initiative_bonus").and_then(serde_json::Value::as_i64) {
        let sign = if init >= 0 { "+" } else { "" };
        card_rows.push(("Initiative", format!("{sign}{init}")));
    }
    render_preview_kv_card(ui, &card_rows);

    if let Some(abils) = data.get("abilities").and_then(serde_json::Value::as_object) {
        ui.add_space(4.0);
        egui::Grid::new("preview_creature_abilities")
            .num_columns(6)
            .spacing([12.0, 2.0])
            .show(ui, |ui| {
                for key in ["str", "dex", "con", "int", "wis", "cha"] {
                    ui.strong(key.to_ascii_uppercase());
                }
                ui.end_row();
                for key in ["str", "dex", "con", "int", "wis", "cha"] {
                    let text = abils
                        .get(key)
                        .and_then(serde_json::Value::as_i64)
                        .map(|v| format!("{v} ({})", format_signed_mod(v)))
                        .unwrap_or_else(|| String::from("—"));
                    ui.label(text);
                }
                ui.end_row();
            });
    }

    ui.add_space(4.0);
    if let Some(saves) = data.get("saving_throws").and_then(serde_json::Value::as_object) {
        let parts: Vec<String> = saves
            .iter()
            .filter_map(|(k, v)| {
                let n = v.as_i64()?;
                let sign = if n >= 0 { "+" } else { "" };
                Some(format!("{} {sign}{n}", k.to_ascii_uppercase()))
            })
            .collect();
        if !parts.is_empty() {
            preview_kv_line(ui, "Saving Throws", &parts.join(", "));
        }
    }
    if let Some(skills) = data.get("skills").and_then(serde_json::Value::as_object) {
        let parts: Vec<String> = skills
            .iter()
            .filter_map(|(k, v)| {
                let n = v.as_i64()?;
                let sign = if n >= 0 { "+" } else { "" };
                Some(format!("{} {sign}{n}", preview_title_case(k)))
            })
            .collect();
        if !parts.is_empty() {
            preview_kv_line(ui, "Skills", &parts.join(", "));
        }
    }
    for (field, label) in [
        ("damage_vulnerabilities", "Vulnerabilities"),
        ("damage_resistances", "Resistances"),
        ("damage_immunities", "Damage Immunities"),
        ("condition_immunities", "Condition Immunities"),
        ("languages", "Languages"),
        ("gear", "Gear"),
        ("habitat", "Habitat"),
        ("treasure", "Treasure"),
    ] {
        if let Some(v) = data.get(field) {
            let list = json_string_list(v);
            if !list.is_empty() {
                preview_kv_line(ui, label, &list.join(", "));
            }
        }
    }
    if let Some(senses) = data.get("senses").and_then(serde_json::Value::as_object) {
        let parts: Vec<String> = senses
            .iter()
            .filter_map(|(k, v)| Some(format!("{} {}", preview_title_case(k), json_string_opt(v)?)))
            .collect();
        if !parts.is_empty() {
            preview_kv_line(ui, "Senses", &parts.join(", "));
        }
    }
    if let Some(cr) = data.get("challenge_rating").and_then(json_string_opt) {
        let mut cr_text = cr;
        if let Some(xp) = data.get("xp").and_then(serde_json::Value::as_i64) {
            cr_text.push_str(&format!(" ({xp} XP)"));
        }
        if let Some(pb) = data.get("proficiency_bonus").and_then(serde_json::Value::as_i64) {
            cr_text.push_str(&format!(" · PB +{pb}"));
        }
        preview_kv_line(ui, "Challenge", &cr_text);
    }

    for (field, title) in [
        ("traits", "Traits"),
        ("actions", "Actions"),
        ("bonus_actions", "Bonus Actions"),
        ("reactions", "Reactions"),
        ("legendary_actions", "Legendary Actions"),
        ("lair_actions", "Lair Actions"),
    ] {
        if let Some(arr) = data.get(field).and_then(serde_json::Value::as_array) {
            render_compendium_action_block(ui, title, arr);
        }
    }
    if let Some(spellcasting) = data.get("spellcasting").and_then(serde_json::Value::as_object) {
        ui.add_space(6.0);
        ui.strong("Spellcasting");
        ui.separator();
        if let Some(desc) = spellcasting.get("description").and_then(serde_json::Value::as_str) {
            if !desc.trim().is_empty() {
                ui.add(egui::Label::new(desc.trim()).wrap());
            }
        }
        if let Some(lists) = spellcasting.get("lists").and_then(serde_json::Value::as_object) {
            for (k, v) in lists {
                let items = json_string_list(v);
                if !items.is_empty() {
                    preview_kv_line(ui, &preview_title_case(k), &items.join(", "));
                } else if let Some(obj) = v.as_object() {
                    for (slot, spells) in obj {
                        let slot_spells = json_string_list(spells);
                        if !slot_spells.is_empty() {
                            preview_kv_line(ui, slot, &slot_spells.join(", "));
                        }
                    }
                }
            }
        }
    }
}

fn render_spell_preview(ui: &mut egui::Ui, data: &serde_json::Map<String, serde_json::Value>) {
    let level_text = data
        .get("level")
        .and_then(serde_json::Value::as_i64)
        .map(|lvl| {
            if lvl == 0 {
                String::from("Cantrip")
            } else {
                format!("Level {lvl}")
            }
        })
        .unwrap_or_default();
    let school = data
        .get("school")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let mut tags = Vec::new();
    if data.get("ritual").and_then(serde_json::Value::as_bool) == Some(true) {
        tags.push("Ritual");
    }
    if data.get("concentration").and_then(serde_json::Value::as_bool) == Some(true) {
        tags.push("Concentration");
    }
    let header = [level_text.as_str(), school]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !header.is_empty() || !tags.is_empty() {
        let suffix = if tags.is_empty() {
            String::new()
        } else {
            format!(" · {}", tags.join(", "))
        };
        ui.add(egui::Label::new(theme::muted(format!("{header}{suffix}"))).wrap());
        ui.add_space(4.0);
    }

    let mut card_rows = Vec::new();
    if let Some(ct) = data.get("casting_time").and_then(serde_json::Value::as_str) {
        card_rows.push(("Casting Time", ct.to_string()));
    }
    if let Some(range) = data.get("range").and_then(serde_json::Value::as_str) {
        card_rows.push(("Range", range.to_string()));
    }
    if let Some(comp) = data.get("components") {
        let mut comps = json_string_list(comp).join(", ");
        if let Some(mat) = data.get("material").and_then(serde_json::Value::as_str) {
            if !mat.trim().is_empty() {
                comps.push_str(&format!(" ({})", mat.trim()));
            }
        }
        card_rows.push(("Components", comps));
    }
    if let Some(dur) = data.get("duration").and_then(serde_json::Value::as_str) {
        card_rows.push(("Duration", dur.to_string()));
    }
    if let Some(area) = data.get("area").and_then(serde_json::Value::as_str) {
        card_rows.push(("Area", area.to_string()));
    }
    if let Some(atk) = data.get("attack_type").and_then(serde_json::Value::as_str) {
        card_rows.push(("Attack", preview_title_case(atk)));
    }
    if let Some(save) = data.get("save_ability").and_then(serde_json::Value::as_str) {
        let half = data
            .get("save_half_on_success")
            .and_then(serde_json::Value::as_bool)
            .map(|b| if b { " (half on success)" } else { "" })
            .unwrap_or("");
        card_rows.push(("Saving Throw", format!("{}{half}", save.to_ascii_uppercase())));
    }
    if let Some(dmg) = data.get("damage_parts").and_then(format_damage_parts) {
        card_rows.push(("Damage", dmg));
    }
    if let Some(heal) = data.get("healing_formula").and_then(serde_json::Value::as_str) {
        card_rows.push(("Healing", heal.to_string()));
    }
    if let Some(conds) = data.get("conditions") {
        let list = json_string_list(conds);
        if !list.is_empty() {
            card_rows.push(("Conditions", list.join(", ")));
        }
    }
    if let Some(classes) = data.get("classes") {
        let list = json_string_list(classes);
        if !list.is_empty() {
            card_rows.push(("Classes", list.join(", ")));
        }
    }
    render_preview_kv_card(ui, &card_rows);

    if let Some(desc) = data.get("description").and_then(serde_json::Value::as_str) {
        if !desc.trim().is_empty() {
            ui.add_space(6.0);
            render_preview_markdown_text(ui, "spell_desc", desc);
        }
    }
    if let Some(hl) = data.get("higher_levels").and_then(serde_json::Value::as_str) {
        if !hl.trim().is_empty() {
            ui.add_space(6.0);
            ui.strong("At Higher Levels");
            render_preview_markdown_text(ui, "spell_hl", hl);
        }
    }
}

fn render_item_preview(ui: &mut egui::Ui, data: &serde_json::Map<String, serde_json::Value>) {
    let mut header = Vec::new();
    for field in ["subtype", "item_type", "rarity"] {
        if let Some(val) = data.get(field).and_then(serde_json::Value::as_str) {
            let formatted = if field == "item_type" {
                preview_title_case(val)
            } else {
                val.to_string()
            };
            if !formatted.is_empty() && !header.iter().any(|h: &String| h.eq_ignore_ascii_case(&formatted)) {
                header.push(formatted);
            }
        }
    }
    if data.get("requires_attunement").and_then(serde_json::Value::as_bool) == Some(true) {
        let req = data
            .get("attunement_requirement")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| format!("Attunement ({s})"))
            .unwrap_or_else(|| String::from("Requires Attunement"));
        header.push(req);
    }
    if !header.is_empty() {
        ui.add(egui::Label::new(theme::muted(header.join(" · "))).wrap());
        ui.add_space(4.0);
    }

    let mut card_rows = Vec::new();
    if let Some(cost) = data.get("cost").and_then(json_string_opt) {
        card_rows.push(("Cost", cost));
    }
    if let Some(wt) = data.get("weight").and_then(serde_json::Value::as_f64) {
        let formatted = if wt.fract() == 0.0 {
            format!("{} lb.", wt as i64)
        } else {
            format!("{wt} lb.")
        };
        card_rows.push(("Weight", formatted));
    }
    if let Some(ac) = data.get("ac").and_then(serde_json::Value::as_i64) {
        card_rows.push(("AC", ac.to_string()));
    }
    if let Some(bonus) = data.get("ac_bonus").and_then(serde_json::Value::as_i64) {
        card_rows.push(("AC Bonus", format!("+{bonus}")));
    }
    if let Some(dmg) = data.get("damage_parts").and_then(format_damage_parts) {
        card_rows.push(("Damage", dmg));
    }
    if let Some(vers) = data.get("versatile_damage").and_then(serde_json::Value::as_str) {
        card_rows.push(("Versatile", vers.to_string()));
    }
    if let Some(props) = data.get("weapon_properties") {
        let list = json_string_list(props);
        if !list.is_empty() {
            card_rows.push(("Properties", list.join(", ")));
        }
    }
    if let Some(mastery) = data.get("mastery").and_then(serde_json::Value::as_str) {
        card_rows.push(("Mastery", mastery.to_string()));
    }
    if let Some(range) = data.get("range").and_then(serde_json::Value::as_str) {
        card_rows.push(("Range", range.to_string()));
    }
    if let Some(str_min) = data.get("str_minimum").and_then(serde_json::Value::as_i64) {
        card_rows.push(("Strength Min", str_min.to_string()));
    }
    if data.get("stealth_disadvantage").and_then(serde_json::Value::as_bool) == Some(true) {
        card_rows.push(("Stealth", String::from("Disadvantage")));
    }
    if let Some(charges) = data.get("charges").and_then(serde_json::Value::as_i64) {
        card_rows.push(("Charges", charges.to_string()));
    }
    let has_ac_bonus = data.get("ac_bonus").and_then(serde_json::Value::as_i64).is_some();
    let mut dynamic_bonus_rows: Vec<(String, String)> = Vec::new();
    if let Some(bonuses) = data.get("bonuses").and_then(serde_json::Value::as_object) {
        let format_signed_bonus = |n: i64| -> String {
            if n >= 0 {
                format!("+{n}")
            } else {
                n.to_string()
            }
        };
        let atk = bonuses.get("attack").and_then(serde_json::Value::as_i64);
        let dmg = bonuses.get("damage").and_then(serde_json::Value::as_i64);
        match (atk, dmg) {
            (Some(a), Some(d)) if a == d => {
                card_rows.push(("Attack / Damage", format_signed_bonus(a)));
            }
            _ => {
                if let Some(a) = atk {
                    card_rows.push(("Attack Bonus", format_signed_bonus(a)));
                }
                if let Some(d) = dmg {
                    card_rows.push(("Damage Bonus", format_signed_bonus(d)));
                }
            }
        }
        if !has_ac_bonus {
            if let Some(ac) = bonuses.get("ac").and_then(serde_json::Value::as_i64) {
                card_rows.push(("AC Bonus", format_signed_bonus(ac)));
            }
        }
        for (field, label) in [
            ("saving_throws", "Saving Throws"),
            ("ability_checks", "Ability Checks"),
            ("spell_attack", "Spell Attack"),
            ("spell_save_dc", "Spell Save DC"),
        ] {
            if let Some(n) = bonuses.get(field).and_then(serde_json::Value::as_i64) {
                card_rows.push((label, format_signed_bonus(n)));
            }
        }
        let mut init_parts = Vec::new();
        if let Some(init) = bonuses.get("initiative").and_then(serde_json::Value::as_i64) {
            init_parts.push(format_signed_bonus(init));
        }
        if bonuses
            .get("initiative_advantage")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            init_parts.push(String::from("Advantage"));
        }
        if !init_parts.is_empty() {
            card_rows.push(("Initiative", init_parts.join(", ")));
        }
        for (ab, score_label, mod_label) in [
            ("str", "STR Score", "STR"),
            ("dex", "DEX Score", "DEX"),
            ("con", "CON Score", "CON"),
            ("int", "INT Score", "INT"),
            ("wis", "WIS Score", "WIS"),
            ("cha", "CHA Score", "CHA"),
        ] {
            let set_key = format!("{ab}_set");
            if let Some(v) = bonuses.get(&set_key).and_then(serde_json::Value::as_i64) {
                card_rows.push((score_label, format!("Set to {v}")));
            }
            if let Some(v) = bonuses.get(ab).and_then(serde_json::Value::as_i64) {
                card_rows.push((mod_label, format_signed_bonus(v)));
            }
        }
        for (key, val) in bonuses {
            if matches!(
                key.as_str(),
                "attack"
                    | "damage"
                    | "ac"
                    | "saving_throws"
                    | "ability_checks"
                    | "spell_attack"
                    | "spell_save_dc"
                    | "initiative"
                    | "initiative_advantage"
                    | "str"
                    | "dex"
                    | "con"
                    | "int"
                    | "wis"
                    | "cha"
                    | "str_set"
                    | "dex_set"
                    | "con_set"
                    | "int_set"
                    | "wis_set"
                    | "cha_set"
            ) {
                continue;
            }
            if let Some(n) = val.as_i64() {
                dynamic_bonus_rows.push((preview_title_case(key), format_signed_bonus(n)));
            } else if let Some(s) = json_string_opt(val) {
                dynamic_bonus_rows.push((preview_title_case(key), s));
            }
        }
    }
    for (k, v) in &dynamic_bonus_rows {
        card_rows.push((k.as_str(), v.clone()));
    }
    for (field, label) in [
        ("damage_resistances", "Resistances"),
        ("damage_immunities", "Damage Immunities"),
        ("condition_immunities", "Condition Immunities"),
    ] {
        if let Some(v) = data.get(field) {
            let list = json_string_list(v);
            if !list.is_empty() {
                card_rows.push((label, list.join(", ")));
            }
        }
    }
    render_preview_kv_card(ui, &card_rows);

    if let Some(desc) = data.get("description").and_then(serde_json::Value::as_str) {
        if !desc.trim().is_empty() {
            ui.add_space(6.0);
            render_preview_markdown_text(ui, "item_desc", desc);
        }
    }
    if let Some(effects) = data.get("effects").and_then(serde_json::Value::as_array) {
        render_compendium_action_block(ui, "Effects", effects);
    }
}

fn render_features_by_level_map(
    ui: &mut egui::Ui,
    features_map: &serde_json::Map<String, serde_json::Value>,
) {
    let mut keys: Vec<&String> = features_map.keys().collect();
    keys.sort_by_key(|k| k.parse::<u32>().unwrap_or(u32::MAX));
    for lvl in keys {
        let Some(arr) = features_map.get(lvl).and_then(serde_json::Value::as_array) else {
            continue;
        };
        if arr.is_empty() {
            continue;
        }
        render_compendium_action_block(ui, &format!("Level {lvl}"), arr);
    }
}

fn render_table_grid(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    headers: &[String],
    rows: &[Vec<String>],
) {
    if headers.is_empty() && rows.is_empty() {
        return;
    }
    let col_count = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0));
    if col_count == 0 {
        return;
    }

    let avail_w = ui.available_width().max(120.0);
    let inner_w = (avail_w - 18.0).max(100.0);
    let spacing_x = 12.0_f32;
    let frame = egui::Frame::NONE
        .fill(theme::BG_PANEL)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(egui::CornerRadius::same(theme::RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(8, 6));

    ui.push_id(id_salt, |ui| {
        frame.show(ui, |ui| {
            ui.set_min_width(inner_w);
            if col_count <= 4 {
                let mut weights = vec![4.0_f32; col_count];
                for (c, hdr) in headers.iter().enumerate() {
                    weights[c] = weights[c].max(hdr.chars().count().clamp(4, 48) as f32);
                }
                for row in rows.iter().take(30) {
                    for (c, cell) in row.iter().take(col_count).enumerate() {
                        weights[c] = weights[c].max(cell.chars().count().clamp(4, 48) as f32);
                    }
                }
                let total_content_w = (inner_w - spacing_x * (col_count.saturating_sub(1) as f32))
                    .max(24.0 * col_count as f32);
                let weight_sum: f32 = weights.iter().sum::<f32>().max(1.0);
                let min_col_w = 42.0_f32.min(total_content_w / col_count as f32);
                let mut col_widths: Vec<f32> = weights
                    .iter()
                    .map(|w| (total_content_w * (*w / weight_sum)).max(min_col_w))
                    .collect();
                let current_sum: f32 = col_widths.iter().sum();
                if current_sum > total_content_w + 0.5 {
                    let excess = current_sum - total_content_w;
                    let shrinkable: f32 = col_widths.iter().map(|w| (*w - min_col_w).max(0.0)).sum();
                    if shrinkable > 0.0 {
                        for w in &mut col_widths {
                            let give = (*w - min_col_w).max(0.0);
                            *w -= excess * (give / shrinkable);
                        }
                    }
                }

                egui::Grid::new("grid")
                    .striped(true)
                    .num_columns(col_count)
                    .min_col_width(0.0)
                    .spacing([spacing_x, 6.0])
                    .show(ui, |ui| {
                        if !headers.is_empty() {
                            for (c, w) in col_widths.iter().enumerate() {
                                let hdr = headers.get(c).map(String::as_str).unwrap_or("");
                                ui.allocate_ui_with_layout(
                                    egui::vec2(*w, 0.0),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        ui.set_min_width(*w);
                                        ui.set_max_width(*w);
                                        let job = markdown_inline_job(
                                            hdr,
                                            13.0,
                                            theme::TEXT_PRIMARY,
                                            true,
                                            false,
                                        );
                                        ui.add(egui::Label::new(job).wrap());
                                    },
                                );
                            }
                            ui.end_row();
                        }
                        for row in rows {
                            for (c, w) in col_widths.iter().enumerate() {
                                let cell = row.get(c).map(String::as_str).unwrap_or("");
                                ui.allocate_ui_with_layout(
                                    egui::vec2(*w, 0.0),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        ui.set_min_width(*w);
                                        ui.set_max_width(*w);
                                        let job = markdown_inline_job(
                                            cell,
                                            12.8,
                                            theme::TEXT_PRIMARY,
                                            false,
                                            false,
                                        );
                                        ui.add(egui::Label::new(job).wrap());
                                    },
                                );
                            }
                            ui.end_row();
                        }
                    });
            } else {
                let min_col_w = ((inner_w - spacing_x * (col_count.saturating_sub(1) as f32))
                    / col_count as f32)
                    .max(56.0);
                egui::ScrollArea::horizontal()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_min_width(inner_w);
                        egui::Grid::new("grid")
                            .striped(true)
                            .num_columns(col_count)
                            .min_col_width(min_col_w)
                            .spacing([spacing_x, 6.0])
                            .show(ui, |ui| {
                                if !headers.is_empty() {
                                    for c in 0..col_count {
                                        let hdr = headers.get(c).map(String::as_str).unwrap_or("");
                                        let job = markdown_inline_job(
                                            hdr,
                                            13.0,
                                            theme::TEXT_PRIMARY,
                                            true,
                                            false,
                                        );
                                        ui.add(egui::Label::new(job));
                                    }
                                    ui.end_row();
                                }
                                for row in rows {
                                    for c in 0..col_count {
                                        let cell = row.get(c).map(String::as_str).unwrap_or("");
                                        let job = markdown_inline_job(
                                            cell,
                                            12.8,
                                            theme::TEXT_PRIMARY,
                                            false,
                                            false,
                                        );
                                        ui.add(egui::Label::new(job));
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            }
        });
    });
}

fn render_class_preview(ui: &mut egui::Ui, data: &serde_json::Map<String, serde_json::Value>) {
    let mut card_rows = Vec::new();
    if let Some(hd) = data.get("hit_die").and_then(serde_json::Value::as_i64) {
        card_rows.push(("Hit Die", format!("d{hd}")));
    }
    for (field, label) in [
        ("hp_level_1", "HP at Level 1"),
        ("hp_per_level", "HP per Level"),
    ] {
        if let Some(val) = data.get(field).and_then(json_string_opt) {
            if !val.trim().is_empty() {
                card_rows.push((label, val));
            }
        }
    }
    for (field, label) in [
        ("primary_abilities", "Primary Abilities"),
        ("saving_throws", "Saving Throws"),
        ("armor_proficiencies", "Armor"),
        ("weapon_proficiencies", "Weapons"),
        ("tool_proficiencies", "Tools"),
    ] {
        if let Some(v) = data.get(field) {
            let list = json_string_list(v);
            if !list.is_empty() {
                let text = if field == "saving_throws" {
                    list.iter().map(|s| s.to_ascii_uppercase()).collect::<Vec<_>>().join(", ")
                } else {
                    list.join(", ")
                };
                card_rows.push((label, text));
            }
        }
    }
    if let Some(sc) = data.get("skill_choices").and_then(serde_json::Value::as_object) {
        let choose = sc.get("choose").and_then(serde_json::Value::as_i64).unwrap_or(0);
        let from = sc.get("from").map(json_string_list).unwrap_or_default();
        if choose > 0 || !from.is_empty() {
            card_rows.push(("Skills", format!("Choose {choose}: {}", from.join(", "))));
        }
    }
    if let Some(sp) = data.get("spellcasting").and_then(serde_json::Value::as_object) {
        let ab = sp.get("ability").and_then(serde_json::Value::as_str).unwrap_or("");
        let kind = sp.get("type").and_then(serde_json::Value::as_str).unwrap_or("");
        if !ab.is_empty() && !kind.eq_ignore_ascii_case("none") {
            card_rows.push(("Spellcasting", format!("{ab} ({kind})")));
        }
    }
    if let Some(sub_title) = data.get("subclass_title").and_then(serde_json::Value::as_str) {
        if !sub_title.trim().is_empty() {
            let sub_text = match data.get("subclass_level").and_then(serde_json::Value::as_i64) {
                Some(lvl) => format!("{sub_title} (Level {lvl})"),
                None => sub_title.to_string(),
            };
            card_rows.push(("Subclass", sub_text));
        }
    }
    if let Some(eq) = data.get("starting_equipment").and_then(serde_json::Value::as_str) {
        if !eq.trim().is_empty() {
            card_rows.push(("Starting Equipment", eq.to_string()));
        }
    }
    if let Some(mc) = data.get("multiclassing").and_then(serde_json::Value::as_object) {
        if let Some(prereq) = mc
            .get("prerequisite")
            .or_else(|| mc.get("prerequisites"))
            .and_then(json_string_opt)
        {
            if !prereq.trim().is_empty() {
                card_rows.push(("Multiclassing Prerequisite", prereq));
            }
        }
        if let Some(profs_val) = mc
            .get("proficiencies")
            .or_else(|| mc.get("proficiencies_gained"))
        {
            let prof_list = json_string_list(profs_val);
            let prof_text = if !prof_list.is_empty() {
                prof_list.join(", ")
            } else {
                json_string_opt(profs_val).unwrap_or_default()
            };
            if !prof_text.trim().is_empty() {
                card_rows.push(("Multiclassing Proficiencies", prof_text));
            }
        }
    }
    render_preview_kv_card(ui, &card_rows);

    let has_structured_features = data
        .get("features_by_level")
        .and_then(serde_json::Value::as_object)
        .is_some_and(|m| !m.is_empty());

    if let Some(desc) = data.get("description").and_then(serde_json::Value::as_str) {
        let preview_desc = if has_structured_features {
            extract_intro_before_features(desc)
        } else {
            desc.trim()
        };
        if !preview_desc.is_empty() {
            ui.add_space(6.0);
            render_preview_markdown_text(ui, "class_desc", preview_desc);
        }
    }

    if let Some(lt) = data.get("level_table").and_then(serde_json::Value::as_object) {
        let headers = lt.get("headers").map(json_string_list).unwrap_or_default();
        let rows: Vec<Vec<String>> = lt
            .get("rows")
            .and_then(serde_json::Value::as_array)
            .map(|r| {
                r.iter()
                    .map(|row| {
                        row.as_array()
                            .map(|cells| cells.iter().map(|c| json_string_opt(c).unwrap_or_default()).collect())
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !rows.is_empty() {
            ui.add_space(6.0);
            egui::CollapsingHeader::new("Level Progression Table")
                .default_open(false)
                .show(ui, |ui| render_table_grid(ui, "class_level_table", &headers, &rows));
        }
    }

    if let Some(feats) = data.get("features_by_level").and_then(serde_json::Value::as_object) {
        if !feats.is_empty() {
            ui.add_space(6.0);
            render_features_by_level_map(ui, feats);
        }
    }
}

fn extract_intro_before_features(desc: &str) -> &str {
    let mut offset = 0usize;
    for line in desc.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let is_feature_start = trimmed.starts_with("#### Level ")
            || trimmed.starts_with("***Level ")
            || trimmed.starts_with("***Domain Spells.***")
            || trimmed.starts_with("***Expanded Spell List.***")
            || trimmed.starts_with("##### ");
        if is_feature_start {
            return desc[..offset].trim();
        }
        offset += line.len();
    }
    desc.trim()
}

fn render_subclass_preview(ui: &mut egui::Ui, data: &serde_json::Map<String, serde_json::Value>) {
    if let Some(cls) = data.get("class_name").and_then(serde_json::Value::as_str) {
        preview_kv_line(ui, "Class", cls);
    }
    let has_structured_features = data
        .get("features_by_level")
        .and_then(serde_json::Value::as_object)
        .is_some_and(|m| !m.is_empty());
    if let Some(desc) = data.get("description").and_then(serde_json::Value::as_str) {
        let preview_desc = if has_structured_features {
            extract_intro_before_features(desc)
        } else {
            desc.trim()
        };
        if !preview_desc.is_empty() {
            ui.add_space(4.0);
            render_preview_markdown_text(ui, "subclass_desc", preview_desc);
        }
    }
    if let Some(bonus) = data.get("bonus_spells").and_then(serde_json::Value::as_object) {
        if !bonus.is_empty() {
            ui.add_space(6.0);
            ui.strong("Bonus Spells");
            ui.separator();
            render_generic_structured_object(ui, bonus, 0);
        }
    }
    if let Some(feats) = data.get("features_by_level").and_then(serde_json::Value::as_object) {
        render_features_by_level_map(ui, feats);
    }
}

fn render_species_preview(ui: &mut egui::Ui, data: &serde_json::Map<String, serde_json::Value>) {
    let mut card_rows = Vec::new();
    if let Some(ct) = data.get("creature_type").and_then(serde_json::Value::as_str) {
        card_rows.push(("Creature Type", ct.to_string()));
    }
    if let Some(sz) = data.get("size").and_then(serde_json::Value::as_str) {
        card_rows.push(("Size", sz.to_string()));
    }
    if let Some(sp) = data.get("speed").and_then(serde_json::Value::as_i64) {
        card_rows.push(("Speed", format!("{sp} ft.")));
    }
    if let Some(dv) = data.get("darkvision").and_then(serde_json::Value::as_i64) {
        card_rows.push(("Darkvision", format!("{dv} ft.")));
    }
    if let Some(langs) = data.get("languages") {
        let list = json_string_list(langs);
        if !list.is_empty() {
            card_rows.push(("Languages", list.join(", ")));
        }
    }
    if let Some(profs) = data.get("proficiencies") {
        let list = json_string_list(profs);
        if !list.is_empty() {
            card_rows.push(("Proficiencies", list.join(", ")));
        }
    }
    render_preview_kv_card(ui, &card_rows);
    if let Some(desc) = data.get("description").and_then(serde_json::Value::as_str) {
        if !desc.trim().is_empty() {
            ui.add_space(6.0);
            render_preview_markdown_text(ui, "species_desc", desc);
        }
    }
    if let Some(traits) = data.get("traits").and_then(serde_json::Value::as_array) {
        render_compendium_action_block(ui, "Traits", traits);
    }
    if let Some(subs) = data.get("subraces").and_then(serde_json::Value::as_array) {
        if !subs.is_empty() {
            render_compendium_action_block(ui, "Lineages / Variants", subs);
        }
    }
}

fn render_background_preview(ui: &mut egui::Ui, data: &serde_json::Map<String, serde_json::Value>) {
    let mut card_rows = Vec::new();
    if let Some(ab) = data.get("ability_scores") {
        let list = json_string_list(ab);
        if !list.is_empty() {
            card_rows.push(("Ability Scores", list.join(", ")));
        }
    }
    if let Some(feat) = data.get("feat").and_then(serde_json::Value::as_str) {
        card_rows.push(("Feat", feat.to_string()));
    }
    for (field, label) in [
        ("skill_proficiencies", "Skills"),
        ("tool_proficiencies", "Tools"),
    ] {
        if let Some(v) = data.get(field) {
            let list = json_string_list(v);
            if !list.is_empty() {
                card_rows.push((label, list.join(", ")));
            }
        }
    }
    if let Some(lang) = data.get("languages").and_then(json_string_opt) {
        card_rows.push(("Languages", lang));
    }
    if let Some(eq) = data.get("starting_equipment").and_then(serde_json::Value::as_str) {
        card_rows.push(("Equipment", eq.to_string()));
    }
    render_preview_kv_card(ui, &card_rows);
    if let Some(desc) = data.get("description").and_then(serde_json::Value::as_str) {
        if !desc.trim().is_empty() {
            ui.add_space(6.0);
            render_preview_markdown_text(ui, "bg_desc", desc);
        }
    }
    if let Some(feat) = data.get("feature").and_then(serde_json::Value::as_object) {
        ui.add_space(6.0);
        if let Some(name) = feat.get("name").and_then(serde_json::Value::as_str) {
            ui.strong(format!("Feature: {name}"));
        }
        if let Some(desc) = feat.get("description").and_then(serde_json::Value::as_str) {
            render_preview_markdown_text(ui, "bg_feat_desc", desc);
        }
    }
}

fn render_feat_preview(ui: &mut egui::Ui, data: &serde_json::Map<String, serde_json::Value>) {
    let mut card_rows = Vec::new();
    if let Some(cat) = data.get("category").and_then(serde_json::Value::as_str) {
        card_rows.push(("Category", cat.to_string()));
    }
    if let Some(pre) = data.get("prerequisites").and_then(serde_json::Value::as_str) {
        card_rows.push(("Prerequisite", pre.to_string()));
    }
    if let Some(ab) = data.get("ability_bonuses") {
        let list = json_string_list(ab);
        if !list.is_empty() {
            card_rows.push(("Ability Increase", list.join(", ")));
        }
    }
    if data.get("repeatable").and_then(serde_json::Value::as_bool) == Some(true) {
        card_rows.push(("Repeatable", String::from("Yes")));
    }
    render_preview_kv_card(ui, &card_rows);
    let desc_opt = data
        .get("description")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(desc) = desc_opt {
        ui.add_space(6.0);
        render_preview_markdown_text(ui, "feat_desc", desc);
    } else if let Some(effects) = data.get("effects").and_then(serde_json::Value::as_array) {
        render_compendium_action_block(ui, "Benefits", effects);
    }
}

fn render_table_preview(ui: &mut egui::Ui, data: &serde_json::Map<String, serde_json::Value>) {
    if let Some(dice) = data.get("dice").and_then(serde_json::Value::as_str) {
        preview_kv_line(ui, "Roll", dice);
    }
    if let Some(desc) = data.get("description").and_then(serde_json::Value::as_str) {
        if !desc.trim().is_empty() {
            ui.add_space(4.0);
            render_preview_markdown_text(ui, "table_desc", desc);
        }
    }
    let headers = data.get("columns").map(json_string_list).unwrap_or_default();
    let rows: Vec<Vec<String>> = data
        .get("rows")
        .and_then(serde_json::Value::as_array)
        .map(|r| {
            r.iter()
                .map(|row| {
                    row.as_array()
                        .map(|cells| cells.iter().map(|c| json_string_opt(c).unwrap_or_default()).collect())
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default();
    if !rows.is_empty() || !headers.is_empty() {
        ui.add_space(6.0);
        render_table_grid(ui, "compendium_table_preview", &headers, &rows);
    }
}

fn render_generic_structured_object(
    ui: &mut egui::Ui,
    obj: &serde_json::Map<String, serde_json::Value>,
    depth: usize,
) {
    if depth > 4 {
        return;
    }
    for (key, val) in obj {
        if val.is_null() {
            continue;
        }
        let label = preview_title_case(key);
        match val {
            serde_json::Value::String(s) => {
                if !s.trim().is_empty() {
                    if s.len() > 90 || s.contains('\n') || has_markdown_table(s) {
                        ui.strong(format!("{label}:"));
                        render_preview_markdown_text(ui, ("gen_str", key, depth), s);
                        ui.add_space(3.0);
                    } else {
                        preview_kv_line(ui, &label, s.trim());
                    }
                }
            }
            serde_json::Value::Number(n) => preview_kv_line(ui, &label, &n.to_string()),
            serde_json::Value::Bool(b) => preview_kv_line(ui, &label, if *b { "Yes" } else { "No" }),
            serde_json::Value::Array(arr) => {
                if arr.is_empty() {
                    continue;
                }
                if arr.iter().all(|v| v.is_string() || v.is_number() || v.is_boolean()) {
                    let items: Vec<String> = arr.iter().filter_map(json_string_opt).collect();
                    preview_kv_line(ui, &label, &items.join(", "));
                } else {
                    render_compendium_action_block(ui, &label, arr);
                }
            }
            serde_json::Value::Object(nested) => {
                if nested.is_empty() {
                    continue;
                }
                ui.add_space(3.0);
                ui.strong(label);
                ui.indent((key, depth), |ui| {
                    render_generic_structured_object(ui, nested, depth + 1);
                });
            }
            serde_json::Value::Null => {}
        }
    }
}

fn render_compendium_entry_preview(
    ui: &mut egui::Ui,
    entry: &CompendiumEntry,
    pack_label: &str,
    edition: Option<&str>,
    source: Option<&str>,
    max_height: f32,
) {
    ui.strong(&entry.name);
    let mut meta = vec![
        pack_label.to_string(),
        compendium_category_display_label(&entry.category),
    ];
    if let Some(ed) = edition.filter(|s| !s.is_empty()) {
        meta.push(ed.to_string());
    }
    if let Some(src) = source.filter(|s| !s.is_empty()) {
        meta.push(src.to_string());
    }
    ui.add(egui::Label::new(theme::muted(meta.join(" · "))).wrap());
    if !entry.tags.is_empty() {
        ui.add(egui::Label::new(theme::muted(format!("Tags: {}", entry.tags.join(", ")))).wrap());
    }
    ui.add_space(4.0);
    egui::ScrollArea::vertical()
        .id_salt(("compendium_entry_preview", &entry.id))
        .max_height(max_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let data_desc = entry
                .data
                .as_object()
                .and_then(|o| o.get("description"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim);
            if !entry.summary.trim().is_empty()
                && data_desc != Some(entry.summary.trim())
            {
                render_preview_markdown_text(ui, "entry_summary", &entry.summary);
                ui.add_space(6.0);
            }
            if let Some(obj) = entry.data.as_object() {
                match entry.category.trim().to_ascii_lowercase().as_str() {
                    "monsters" => render_creature_preview(ui, obj),
                    "spells" => render_spell_preview(ui, obj),
                    "items" => render_item_preview(ui, obj),
                    "classes" => render_class_preview(ui, obj),
                    "subclasses" => render_subclass_preview(ui, obj),
                    "species" | "ancestries" => render_species_preview(ui, obj),
                    "backgrounds" => render_background_preview(ui, obj),
                    "feats" => render_feat_preview(ui, obj),
                    "tables" => render_table_preview(ui, obj),
                    _ => render_generic_structured_object(ui, obj, 0),
                }
            } else if let Some(text) = json_string_opt(&entry.data) {
                ui.add(egui::Label::new(text).wrap());
            }
        });
}

fn upsert_snapshot_in_memory(
    list: &mut Vec<CompendiumSnapshot>,
    snap: CompendiumSnapshot,
) {
    if let Some(existing) = list.iter_mut().find(|s| s.id == snap.id) {
        *existing = snap;
    } else {
        list.push(snap);
    }
    list.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[cfg(target_os = "macos")]
fn pick_map_file_native() -> Result<Option<PathBuf>, String> {
    let script = r#"POSIX path of (choose file of type {"png", "jpg", "jpeg", "webp", "public.image"} with prompt "Select Map Image")"#;
    let output = std::process::Command::new("osascript")
        .args(["-e", script])
        .output()
        .map_err(|e| format!("failed to launch Finder file picker: {e}"))?;
    if output.status.success() {
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("cancel") {
        Ok(None)
    } else {
        Err(stderr.trim().to_string())
    }
}

#[cfg(target_os = "windows")]
fn pick_map_file_native() -> Result<Option<PathBuf>, String> {
    let ps_script = concat!(
        "Add-Type -AssemblyName System.Windows.Forms; ",
        "$d = New-Object System.Windows.Forms.OpenFileDialog; ",
        "$d.Title = 'Select Map Image'; ",
        "$d.Filter = 'Map Images|*.png;*.jpg;*.jpeg;*.webp|All Files|*.*'; ",
        "if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
        "Write-Output $d.FileName ",
        "}"
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Sta", "-Command", ps_script])
        .output()
        .map_err(|e| format!("failed to launch Windows file picker: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok((!path.is_empty()).then(|| PathBuf::from(path)))
}

#[cfg(target_os = "linux")]
fn pick_map_file_native() -> Result<Option<PathBuf>, String> {
    if let Ok(output) = std::process::Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Select Map Image",
            "--file-filter=Map Images | *.png *.jpg *.jpeg *.webp *.PNG *.JPG *.JPEG *.WEBP",
        ])
        .output()
    {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
        }
        if output.status.code() == Some(1) {
            return Ok(None);
        }
    }
    if let Ok(output) = std::process::Command::new("kdialog")
        .args([
            "--getopenfilename",
            ".",
            "*.png *.jpg *.jpeg *.webp | Map Images",
        ])
        .output()
    {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
        }
        if output.status.code() == Some(1) {
            return Ok(None);
        }
    }
    Err(String::from(
        "no supported native file picker found (install zenity or kdialog)",
    ))
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn pick_map_file_native() -> Result<Option<PathBuf>, String> {
    Err(String::from(
        "native file picker is not supported on this OS; enter a path or drop an image file",
    ))
}

#[cfg(target_os = "macos")]
fn pick_json_file_native() -> Result<Option<PathBuf>, String> {
    let script = r#"POSIX path of (choose file of type {"json", "public.json"} with prompt "Select D&D Beyond Character JSON")"#;
    let output = std::process::Command::new("osascript")
        .args(["-e", script])
        .output()
        .map_err(|e| format!("failed to launch Finder file picker: {e}"))?;
    if output.status.success() {
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("cancel") {
        Ok(None)
    } else {
        Err(stderr.trim().to_string())
    }
}

#[cfg(target_os = "windows")]
fn pick_json_file_native() -> Result<Option<PathBuf>, String> {
    let ps_script = concat!(
        "Add-Type -AssemblyName System.Windows.Forms; ",
        "$d = New-Object System.Windows.Forms.OpenFileDialog; ",
        "$d.Title = 'Select D&D Beyond Character JSON'; ",
        "$d.Filter = 'JSON Files|*.json|All Files|*.*'; ",
        "if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
        "Write-Output $d.FileName ",
        "}"
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Sta", "-Command", ps_script])
        .output()
        .map_err(|e| format!("failed to launch Windows file picker: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok((!path.is_empty()).then(|| PathBuf::from(path)))
}

#[cfg(target_os = "linux")]
fn pick_json_file_native() -> Result<Option<PathBuf>, String> {
    if let Ok(output) = std::process::Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Select D&D Beyond Character JSON",
            "--file-filter=JSON Files | *.json *.JSON",
        ])
        .output()
    {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
        }
        if output.status.code() == Some(1) {
            return Ok(None);
        }
    }
    if let Ok(output) = std::process::Command::new("kdialog")
        .args(["--getopenfilename", ".", "*.json | JSON Files"])
        .output()
    {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
        }
        if output.status.code() == Some(1) {
            return Ok(None);
        }
    }
    Err(String::from(
        "no supported native file picker found (install zenity or kdialog)",
    ))
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn pick_json_file_native() -> Result<Option<PathBuf>, String> {
    Err(String::from(
        "native file picker is not supported on this OS; drop a .json file onto the importer",
    ))
}

fn render_dndbeyond_stat_preview(ui: &mut egui::Ui, character: &LocalCharacter) {
    let sheet: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&character.sheet_json).unwrap_or_default();
    let get_i = |k: &str, d: i64| sheet.get(k).and_then(|v| v.as_i64()).unwrap_or(d);
    let get_s = |k: &str| {
        sheet
            .get(k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("—")
    };

    let level = get_i("level", 1);
    let prof = 2 + ((level.max(1) - 1) / 4);
    let hp = get_i("hp", 10);
    let max_hp = get_i("max_hp", 10);
    let base_ac = get_i("ac", 10);
    let shield = sheet
        .get("shield_equipped")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let shield_bonus = if shield {
        get_i("shield_bonus", 2)
    } else {
        0
    };
    let effective_ac = base_ac + shield_bonus;
    let speed = get_i("speed", 30);

    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("Level {level}"));
        ui.label(theme::muted(format!("Class: {}", get_s("class_name"))));
        let lineage = if character.edition.as_deref() == Some("2024") {
            format!("Species: {}", get_s("species"))
        } else {
            format!("Race: {}", get_s("race"))
        };
        ui.label(theme::muted(lineage));
        ui.label(theme::muted(format!(
            "Background: {}",
            get_s("background")
        )));
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(theme::mono(format!("HP {hp}/{max_hp}")));
        ui.label(theme::mono(format!("AC {effective_ac}")));
        ui.label(theme::mono(format!("Speed {speed} ft")));
        ui.label(theme::mono(format!("Prof +{prof}")));
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (key, label) in [
            ("str", "STR"),
            ("dex", "DEX"),
            ("con", "CON"),
            ("int", "INT"),
            ("wis", "WIS"),
            ("cha", "CHA"),
        ] {
            let score = get_i(key, 10);
            let m = (score - 10).div_euclid(2);
            let sign = if m >= 0 { "+" } else { "" };
            ui.label(theme::mono(format!("{label} {score} ({sign}{m})")));
        }
    });

    let saves: Vec<&str> = [
        ("prof_save_str", "STR"),
        ("prof_save_dex", "DEX"),
        ("prof_save_con", "CON"),
        ("prof_save_int", "INT"),
        ("prof_save_wis", "WIS"),
        ("prof_save_cha", "CHA"),
    ]
    .into_iter()
    .filter(|(k, _)| sheet.get(*k).and_then(|v| v.as_bool()) == Some(true))
    .map(|(_, label)| label)
    .collect();

    let skills: Vec<String> = [
        ("prof_acrobatics", "exp_acrobatics", "Acrobatics"),
        ("prof_animal_handling", "exp_animal_handling", "Animal Handling"),
        ("prof_arcana", "exp_arcana", "Arcana"),
        ("prof_athletics", "exp_athletics", "Athletics"),
        ("prof_deception", "exp_deception", "Deception"),
        ("prof_history", "exp_history", "History"),
        ("prof_insight", "exp_insight", "Insight"),
        ("prof_intimidation", "exp_intimidation", "Intimidation"),
        ("prof_investigation", "exp_investigation", "Investigation"),
        ("prof_medicine", "exp_medicine", "Medicine"),
        ("prof_nature", "exp_nature", "Nature"),
        ("prof_perception", "exp_perception", "Perception"),
        ("prof_performance", "exp_performance", "Performance"),
        ("prof_persuasion", "exp_persuasion", "Persuasion"),
        ("prof_religion", "exp_religion", "Religion"),
        ("prof_sleight_of_hand", "exp_sleight_of_hand", "Sleight of Hand"),
        ("prof_stealth", "exp_stealth", "Stealth"),
        ("prof_survival", "exp_survival", "Survival"),
    ]
    .into_iter()
    .filter_map(|(pk, ek, label)| {
        let exp = sheet.get(ek).and_then(|v| v.as_bool()) == Some(true);
        let prof = sheet.get(pk).and_then(|v| v.as_bool()) == Some(true);
        if exp {
            Some(format!("{label} (Exp)"))
        } else if prof {
            Some(label.to_string())
        } else {
            None
        }
    })
    .collect();

    ui.add_space(4.0);
    let saves_line = if saves.is_empty() {
        String::from("Saves: —")
    } else {
        format!("Saves: {}", saves.join(", "))
    };
    ui.add(egui::Label::new(theme::muted(saves_line)).wrap());
    let skills_line = if skills.is_empty() {
        String::from("Skills: —")
    } else {
        format!("Skills: {}", skills.join(", "))
    };
    ui.add(egui::Label::new(theme::muted(skills_line)).wrap());
}

fn collect_compendium_system_tabs<'a>(
    extra_ids: impl IntoIterator<Item = &'a str>,
) -> Vec<(String, String)> {
    let mut tabs: Vec<(String, String)> = builtin_systems()
        .iter()
        .map(|(id, name)| ((*id).to_string(), (*name).to_string()))
        .collect();
    let mut extra = std::collections::BTreeSet::new();
    for sys in extra_ids {
        let trimmed = sys.trim();
        if !trimmed.is_empty()
            && !tabs
                .iter()
                .any(|(existing, _)| existing.eq_ignore_ascii_case(trimmed))
        {
            extra.insert(trimmed.to_string());
        }
    }
    for sys in extra {
        let label = system_display_name(&sys);
        tabs.push((sys, label));
    }
    tabs
}

fn system_display_name(system_id: &str) -> String {
    builtin_systems()
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(system_id))
        .map(|(_, name)| (*name).to_string())
        .unwrap_or_else(|| system_id.to_string())
}

fn stable_vault_widget_id(local_id: &str) -> i64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in local_id.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash as i64
}

fn vault_character_system_badge(ch: &LocalCharacter) -> String {
    let sys = system_display_name(&ch.system_id);
    match ch.edition.as_deref() {
        Some(ed) => format!("{sys} · {ed}"),
        None => sys,
    }
}

fn vault_character_summary(ch: &LocalCharacter) -> String {
    let sheet: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&ch.sheet_json).unwrap_or_default();
    let get_str = |key: &str| -> Option<String> {
        sheet
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let get_int = |key: &str| -> Option<i64> { sheet.get(key).and_then(|v| v.as_i64()) };

    let mut parts: Vec<String> = Vec::new();
    match ch.system_id.to_ascii_lowercase().as_str() {
        "dnd5e" => {
            if let Some(lvl) = get_int("level") {
                parts.push(format!("Lvl {lvl}"));
            }
            if let Some(sp) = get_str("species").or_else(|| get_str("race")) {
                parts.push(sp);
            }
            if let Some(cls) = get_str("class_name") {
                parts.push(cls);
            }
            if let Some(bg) = get_str("background") {
                parts.push(bg);
            }
            match (get_int("hp"), get_int("max_hp")) {
                (Some(hp), Some(max)) => parts.push(format!("HP {hp}/{max}")),
                (Some(hp), None) => parts.push(format!("HP {hp}")),
                _ => {}
            }
            if let Some(ac) = get_int("ac") {
                parts.push(format!("AC {ac}"));
            }
        }
        "pathfinder" => {
            if let Some(lvl) = get_int("level") {
                parts.push(format!("Lvl {lvl}"));
            }
            if let Some(ab) = get_str("ancestry_background") {
                parts.push(ab);
            }
            if let Some(cls) = get_str("class_name") {
                parts.push(cls);
            }
            if let Some(key) = get_str("key_attribute") {
                parts.push(format!("Key {}", key.to_ascii_uppercase()));
            }
            match (get_int("hp"), get_int("max_hp")) {
                (Some(hp), Some(max)) => parts.push(format!("HP {hp}/{max}")),
                (Some(hp), None) => parts.push(format!("HP {hp}")),
                _ => {}
            }
        }
        "cortex" => {
            for (idx, key) in ["dist_1_name", "dist_2_name", "dist_3_name"]
                .into_iter()
                .enumerate()
            {
                let default_label = format!("Distinction {}", idx + 1);
                if let Some(val) = get_str(key).filter(|s| s != &default_label) {
                    parts.push(val);
                }
            }
            if let Some(pp) = get_int("plot_points") {
                parts.push(format!("PP {pp}"));
            }
        }
        _ => {
            if let Some(lvl) = get_int("level") {
                parts.push(format!("Lvl {lvl}"));
            }
            if let Some(sp) = get_str("species").or_else(|| get_str("race")) {
                parts.push(sp);
            }
            if let Some(cls) = get_str("class_name") {
                parts.push(cls);
            }
        }
    }

    if !ch.links.is_empty() {
        parts.push(format!("{} linked", ch.links.len()));
    }
    parts.join(" · ")
}

fn vault_character_matches_search(ch: &LocalCharacter, summary: &str, query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let badge = vault_character_system_badge(ch);
    let hay = format!(
        "{} {} {} {}",
        ch.name.to_ascii_lowercase(),
        ch.system_id.to_ascii_lowercase(),
        badge.to_ascii_lowercase(),
        summary.to_ascii_lowercase()
    );
    trimmed
        .split_whitespace()
        .all(|tok| hay.contains(&tok.to_ascii_lowercase()))
}

fn format_vault_char_label(ch: &LocalCharacter) -> String {
    let badge = vault_character_system_badge(ch);
    if ch.links.is_empty() {
        format!("{} ({badge})", ch.name)
    } else {
        format!("{} ({badge}, linked)", ch.name)
    }
}

fn render_compendium_item_card(
    ui: &mut egui::Ui,
    item: &CompendiumItemStatus,
    remove_item: &mut Option<PathBuf>,
) {
    let kind_tag = if item.is_archive { " [zip]" } else { "" };
    let hover = if item.pack_ids.is_empty() {
        item.path.display().to_string()
    } else {
        format!(
            "{}\nPacks: {}",
            item.path.display(),
            item.pack_ids.join(", ")
        )
    };
    theme::show_full_width_subcard(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(theme::mono(format!("{}{kind_tag}", item.name))).truncate())
                .on_hover_text(&hover);
            if !item.editions.is_empty() {
                ui.label(theme::muted(format!("({})", item.editions.join(", "))));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(theme::danger_button(icons::TRASH, ""))
                    .on_hover_text("Remove copied pack from compendium folder")
                    .clicked()
                {
                    *remove_item = Some(item.path.clone());
                }
                ui.label(theme::muted(format!(
                    "{} pack(s) · {} entries",
                    item.pack_count, item.entry_count
                )));
            });
        });
        if let Some(err) = item.error.as_deref() {
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(err)
                    .size(11.5)
                    .color(theme::STATUS_DANGER),
            );
        }
    });
    ui.add_space(4.0);
}

fn format_import_status(report: &CompendiumImportReport, packs: usize, entries: usize) -> String {
    let updated_suffix = if report.replaced.is_empty() {
        String::new()
    } else {
        format!(", updated {} existing pack(s)", report.replaced.len())
    };
    match (report.imported.len(), report.errors.len()) {
        (0, 0) => String::from("No valid compendium packs found in selection."),
        (0, err_count) => {
            let first_err = &report.errors[0].1;
            format!("Compendium import failed ({err_count} error(s)): {first_err}")
        }
        (ok_count, 0) => format!(
            "Imported {ok_count} compendium source(s){updated_suffix} ({entries} entries across {packs} pack(s))."
        ),
        (ok_count, err_count) => {
            let first_err = &report.errors[0].1;
            format!(
                "Imported {ok_count} source(s){updated_suffix} ({err_count} failed: {first_err})."
            )
        }
    }
}

fn open_folder_in_file_manager(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("failed to prepare '{}': {e}", dir.display()))?;
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("failed to launch Finder: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("failed to launch Explorer: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("failed to launch file manager: {e}"))?;
        Ok(())
    }
}

fn trim_picked_path_lines(stdout: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|raw| {
            let clean = if raw.len() > 1 {
                raw.trim_end_matches('/')
            } else {
                raw
            };
            PathBuf::from(clean)
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn pick_compendium_paths_native(kind: CompendiumPickKind) -> Result<Vec<PathBuf>, String> {
    let script = match kind {
        CompendiumPickKind::Folder => concat!(
            r#"set picked to choose folder with prompt "Select Compendium Pack Folder(s)" with multiple selections allowed"#,
            "\n",
            r#"set outText to """#,
            "\n",
            "repeat with itemRef in picked\n",
            "    set outText to outText & POSIX path of itemRef & linefeed\n",
            "end repeat\n",
            "return outText"
        ),
        CompendiumPickKind::ZipFile => concat!(
            r#"set picked to choose file of type {"zip", "public.zip-archive"} with prompt "Select Compendium Pack Archive(s) (.zip)" with multiple selections allowed"#,
            "\n",
            r#"set outText to """#,
            "\n",
            "repeat with itemRef in picked\n",
            "    set outText to outText & POSIX path of itemRef & linefeed\n",
            "end repeat\n",
            "return outText"
        ),
    };
    let output = std::process::Command::new("osascript")
        .args(["-e", script])
        .output()
        .map_err(|e| format!("failed to launch Finder file picker: {e}"))?;
    if output.status.success() {
        return Ok(trim_picked_path_lines(&output.stdout));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("cancel") {
        Ok(Vec::new())
    } else {
        Err(stderr.trim().to_string())
    }
}

#[cfg(target_os = "windows")]
fn pick_compendium_paths_native(kind: CompendiumPickKind) -> Result<Vec<PathBuf>, String> {
    let ps_script = match kind {
        CompendiumPickKind::Folder => concat!(
            "Add-Type -AssemblyName System.Windows.Forms; ",
            "$d = New-Object System.Windows.Forms.FolderBrowserDialog; ",
            "$d.Description = 'Select Compendium Pack Folder'; ",
            "$d.UseDescriptionForTitle = $true; ",
            "if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
            "Write-Output $d.SelectedPath ",
            "}"
        ),
        CompendiumPickKind::ZipFile => concat!(
            "Add-Type -AssemblyName System.Windows.Forms; ",
            "$d = New-Object System.Windows.Forms.OpenFileDialog; ",
            "$d.Title = 'Select Compendium Pack Archive(s) (.zip)'; ",
            "$d.Filter = 'Compendium Archives|*.zip|All Files|*.*'; ",
            "$d.Multiselect = $true; ",
            "if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { ",
            "foreach ($f in $d.FileNames) { Write-Output $f } ",
            "}"
        ),
    };
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Sta", "-Command", ps_script])
        .output()
        .map_err(|e| format!("failed to launch Windows file picker: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(trim_picked_path_lines(&output.stdout))
}

#[cfg(target_os = "linux")]
fn pick_compendium_paths_native(kind: CompendiumPickKind) -> Result<Vec<PathBuf>, String> {
    let zenity_args: &[&str] = match kind {
        CompendiumPickKind::Folder => &[
            "--file-selection",
            "--directory",
            "--multiple",
            "--separator=\n",
            "--title=Select Compendium Pack Folder(s)",
        ],
        CompendiumPickKind::ZipFile => &[
            "--file-selection",
            "--multiple",
            "--separator=\n",
            "--title=Select Compendium Pack Archive(s) (.zip)",
            "--file-filter=Compendium Archives | *.zip *.ZIP",
        ],
    };
    if let Ok(output) = std::process::Command::new("zenity")
        .args(zenity_args)
        .output()
    {
        if output.status.success() {
            return Ok(trim_picked_path_lines(&output.stdout));
        }
        if output.status.code() == Some(1) {
            return Ok(Vec::new());
        }
    }
    let kdialog_args: &[&str] = match kind {
        CompendiumPickKind::Folder => &["--getexistingdirectory", "."],
        CompendiumPickKind::ZipFile => &[
            "--getopenfilename",
            ".",
            "*.zip | Compendium Archives",
            "--multiple",
            "--separate-output",
        ],
    };
    if let Ok(output) = std::process::Command::new("kdialog")
        .args(kdialog_args)
        .output()
    {
        if output.status.success() {
            return Ok(trim_picked_path_lines(&output.stdout));
        }
        if output.status.code() == Some(1) {
            return Ok(Vec::new());
        }
    }
    Err(String::from(
        "no supported native file picker found (install zenity or kdialog)",
    ))
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn pick_compendium_paths_native(_kind: CompendiumPickKind) -> Result<Vec<PathBuf>, String> {
    Err(String::from(
        "native file picker is not supported on this OS; drop pack folders or .zip archives onto the Compendium Manager",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atelier_core::campaign::{CampaignMetadata, SceneRecord, TokenRecord};
    use std::fs;

    #[test]
    fn app_controller_creates_campaign_and_persists_roll() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_app_test_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let mut app = AtelierApp {
            campaign_name_input: String::from("Test Table"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            actor_input: String::from("Aria"),
            dice_input: String::from("2d20kh1+5"),
            ..Default::default()
        };

        app.create_campaign();
        assert!(app.snapshot.is_some());
        app.submit_roll();
        assert_eq!(app.snapshot.as_ref().unwrap().log_entries.len(), 1);
        drop(app);

        let mut reopened = AtelierApp {
            campaign_path_input: path.display().to_string(),
            ..Default::default()
        };
        reopened.open_campaign();
        reopened.wait_for_campaign_load();
        assert_eq!(reopened.snapshot.as_ref().unwrap().metadata.name, "Test Table");
        assert_eq!(reopened.snapshot.as_ref().unwrap().log_entries.len(), 1);
        drop(reopened);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn remote_client_events_sync_tokens_and_clear_on_host_close() {
        let mut app = AtelierApp::default();
        let snap = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Remote Table"),
                system_id: String::from(DEFAULT_SYSTEM_ID),
                created_at: 1,
            },
            active_scene_id: Some(1),
            scenes: vec![SceneRecord {
                id: 1,
                name: String::from("Room"),
                map_kind: MapKind::Zone,
                grid_kind: GridKind::Square,
                grid_size: 64.0,
                grid_offset_x: 0.0,
                grid_offset_y: 0.0,
                unit_per_cell: 5.0,
                unit_label: String::from("ft"),
                map_asset_hash: None,
                camera_center_x: None,
                camera_center_y: None,
                camera_zoom: None,
            }],
            tokens: vec![TokenRecord {
                id: 10,
                scene_id: 1,
                label: String::from("Rogue"),
                x: 32.0,
                y: 32.0,
                size: 1.0,
                color: String::from("#3b82f6"),
                actor_id: None,
            }],
            actors: vec![],
            log_entries: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
        };

        app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(snap),
            peers: vec![PeerInfo {
                id: String::from("gm"),
                nickname: String::from("GM"),
                is_gm: true,
                accent_color: String::from("#d4a359"),
            }],
            active_asset: None,
        });
        assert!(app.is_remote_player);
        assert_eq!(app.snapshot.as_ref().unwrap().tokens.len(), 1);

        app.handle_net_event(NetEvent::ClientBroadcast(ServerBroadcast::TokenMoved {
            token_id: 10,
            x: 96.0,
            y: 160.0,
        }));
        assert!((app.snapshot.as_ref().unwrap().tokens[0].x - 96.0).abs() < 1e-4);

        app.handle_net_event(NetEvent::ClientBroadcast(ServerBroadcast::HostClosed));
        assert!(!app.is_remote_player);
        assert!(app.snapshot.is_none());
        assert!(app.peers.is_empty());
    }

    #[test]
    fn saved_lobbies_persist_on_connect_and_use_active_profile() {
        let dir = std::env::temp_dir().join(format!("rpg_atelier_app_lobbies_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store_path = dir.join("saved_lobbies.json");
        let profiles_path = dir.join("user_profiles.json");

        let mut app = AtelierApp {
            saved_lobbies: SavedLobbiesStore::open(&store_path).unwrap(),
            user_profiles: UserProfilesStore::open(&profiles_path).unwrap(),
            ..Default::default()
        };
        let lyra_id = app
            .user_profiles
            .create("Lyra", "#22c55e", 1)
            .unwrap()
            .id
            .clone();
        app.switch_active_profile(&lyra_id);

        let expected_id = String::from("7777777777777777777777777777777777777777777777777777777777777777");

        app.ticket_input = expected_id.clone();
        app.join_lobby();
        assert!(app.pending_join_id.is_some());

        let snap = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Harbor Watch"),
                system_id: String::from(DEFAULT_SYSTEM_ID),
                created_at: 1,
            },
            active_scene_id: None,
            scenes: vec![],
            tokens: vec![],
            actors: vec![],
            log_entries: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
        };
        app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(snap),
            peers: vec![],
            active_asset: None,
        });
        assert_eq!(app.actor_input, "Lyra");

        let saved = app.saved_lobbies.list();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].lobby_id, expected_id);
        assert_eq!(saved[0].campaign_name, "Harbor Watch");
        assert_eq!(saved[0].last_nickname, "Lyra");

        let entry = saved[0].clone();
        app.leave_lobby();
        let bram_id = app
            .user_profiles
            .create("Bram", "#d4a359", 2)
            .unwrap()
            .id
            .clone();
        app.switch_active_profile(&bram_id);
        app.ticket_input.clear();
        app.join_saved_lobby(&entry);
        assert_eq!(app.ticket_input, expected_id);
        assert_eq!(app.user_profiles.active().display_name, "Bram");
        assert_eq!(app.pending_join_id.as_deref(), Some(expected_id.as_str()));

        app.net.stop_all();
        assert!(app.saved_lobbies.remove(&expected_id).unwrap());
        assert!(app.saved_lobbies.list().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn closing_or_leaving_returns_to_launcher_idle_state() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_launcher_test_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let mut app = AtelierApp {
            campaign_name_input: String::from("Close Test"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            ..Default::default()
        };
        app.create_campaign();
        assert!(app.snapshot.is_some());
        assert!(app.store.is_some());

        app.close_campaign();
        assert!(app.snapshot.is_none());
        assert!(app.store.is_none());
        assert!(app.host_ticket.is_none());
        assert!(!app.is_remote_player);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn ui_frames_survive_open_and_close_campaign_transition() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_ui_transition_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            campaign_name_input: String::from("Transition Test"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            ..Default::default()
        };

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        app.create_campaign();
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));

        // Requesting window close while a campaign is open is not cancelled and lets the app exit directly.
        let mut close_input = input.clone();
        close_input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        let out = ctx.run_ui(close_input, |ui| app.render_ui(ui));
        assert!(app.snapshot.is_some());
        let cmds = &out.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(!cmds.contains(&egui::ViewportCommand::CancelClose));

        // Returning via Main Menu / Leave closes the campaign and transitions cleanly to Launcher.
        app.pending_return_to_launcher = true;
        let out_idle = ctx.run_ui(input, |ui| app.render_ui(ui));
        assert!(app.snapshot.is_none());
        assert!(out_idle.viewport_output[&egui::ViewportId::ROOT].commands.is_empty());

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn deferred_return_to_launcher_never_frees_map_texture_on_paint_frame() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_tex_drop_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            campaign_name_input: String::from("Texture Test"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            ..Default::default()
        };
        app.create_campaign();
        let maps_dir = app.store.as_ref().unwrap().maps_dir();

        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([80, 120, 160, 255]));
        let mut png_bytes = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();
        app.import_map_bytes(&png_bytes, "test.png");
        app.wait_for_map_import();

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let map_tex_id = app.canvas.map_texture.as_ref().unwrap().texture.id();

        // Simulate clicking Main Menu inside HUD overlay; texture stays alive during this paint pass.
        let out_defer = ctx.run_ui(input.clone(), |ui| {
            app.render_ui(ui);
            app.pending_return_to_launcher = true;
        });
        assert!(!out_defer.textures_delta.free.contains(&map_tex_id));

        // Next frame executes close before painting and frees the texture safely.
        let out_freed = ctx.run_ui(input, |ui| app.render_ui(ui));
        assert!(app.snapshot.is_none());
        assert!(out_freed.textures_delta.free.contains(&map_tex_id));

        let _ = fs::remove_dir_all(&maps_dir);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn join_guard_blocks_duplicate_joins_until_disconnect_or_error() {
        let mut app = AtelierApp {
            ticket_input: String::from("not-a-valid-id"),
            ..Default::default()
        };

        // Invalid syntax fails synchronously and unlocks join buttons right away.
        app.join_lobby();
        assert!(!app.is_joining_lobby());

        // Simulated in-flight join locks out all join triggers until Disconnected/Error/Connect.
        app.pending_join_id = Some(String::from("first_lobby"));
        let saved = SavedLobby {
            lobby_id: String::from("second_lobby"),
            campaign_name: String::from("Other"),
            last_nickname: String::from("Bram"),
            last_joined_at: 10,
            system_id: String::new(),
            system_config: None,
            cached_actors: Vec::new(),
        };
        app.join_saved_lobby(&saved);
        assert_eq!(app.pending_join_id.as_deref(), Some("first_lobby"));
        assert_ne!(app.ticket_input, "second_lobby");

        app.handle_net_event(NetEvent::Disconnected {
            reason: String::from("Timed out"),
        });
        assert!(!app.is_joining_lobby());
        assert_eq!(app.status_message, "Timed out");
    }

    #[test]
    fn cancel_join_aborts_in_flight_attempt_and_reenables_controls() {
        let offline_id = String::from("7777777777777777777777777777777777777777777777777777777777777777");
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            ticket_input: offline_id.clone(),
            ..Default::default()
        };
        app.select_launcher_role(LauncherRole::Player);
        app.join_lobby();
        assert!(app.is_joining_lobby());

        // Render Player launcher while connecting so Cancel button layout runs cleanly.
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));

        // Role switch remains blocked until cancel.
        app.clear_launcher_role();
        assert_eq!(app.launcher_role, Some(LauncherRole::Player));

        app.cancel_join();
        assert!(!app.is_joining_lobby());
        assert_eq!(app.pending_join_id, None);
        assert_eq!(app.status_message, "Connection cancelled.");

        // Role switching and re-joining are immediately re-enabled.
        app.clear_launcher_role();
        assert_eq!(app.launcher_role, None);

        app.select_launcher_role(LauncherRole::Player);
        app.ticket_input = offline_id;
        app.join_lobby();
        assert!(app.is_joining_lobby());
        app.cancel_join();
        assert!(!app.is_joining_lobby());
    }

    #[test]
    fn saved_campaigns_auto_path_create_reopen_and_remove() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_app_campaigns_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let store_path = dir.join("saved_campaigns.json");
        let campaigns_dir = dir.join("campaigns");

        let mut app = AtelierApp {
            saved_campaigns: SavedCampaignsStore::open(&store_path).unwrap(),
            campaigns_dir: campaigns_dir.clone(),
            campaign_name_input: String::from("Harbor Watch"),
            campaign_system_id: Some(String::from("dnd5e")),
            ..Default::default()
        };
        assert!(app.campaign_path_input.is_empty());

        app.create_campaign();
        assert_eq!(app.saved_campaigns.list().len(), 1);
        let first_path = app.saved_campaigns.list()[0].path.clone();
        assert!(
            first_path.starts_with(&campaigns_dir)
                || fs::canonicalize(&first_path)
                    .ok()
                    .zip(fs::canonicalize(&campaigns_dir).ok())
                    .is_some_and(|(a, b)| a.starts_with(b))
        );
        assert!(first_path.is_file());

        app.close_campaign();
        app.campaign_name_input = String::from("Harbor Watch");
        app.create_campaign();
        assert_eq!(app.saved_campaigns.list().len(), 2);
        let second_path = app.saved_campaigns.list()[0].path.clone();
        assert_ne!(first_path, second_path);

        // Reopen the older card via open_campaign_at without typing any filename.
        app.close_campaign();
        app.open_campaign_at(&first_path);
        app.wait_for_campaign_load();
        assert_eq!(app.snapshot.as_ref().unwrap().metadata.name, "Harbor Watch");

        // Removing the card unbookmarks it while keeping the .sqlite file on disk.
        app.close_campaign();
        assert!(app.saved_campaigns.remove(&first_path).unwrap());
        assert_eq!(app.saved_campaigns.list().len(), 1);
        assert!(first_path.is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn launcher_profiles_create_edit_switch_remove_and_render_modal() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_app_profiles_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let profiles_path = dir.join("user_profiles.json");

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            user_profiles: UserProfilesStore::open(&profiles_path).unwrap(),
            ..Default::default()
        };

        // Blank profile creation fails cleanly while keeping modal open.
        app.open_create_profile_modal();
        app.profile_name_input = String::from("   ");
        assert!(!app.save_profile_modal());
        assert!(app.profile_modal_open);

        // Creating a new profile switches to it immediately.
        app.profile_name_input = String::from("Kael");
        app.profile_color_input = String::from("#22c55e");
        assert!(app.save_profile_modal());
        assert!(!app.profile_modal_open);
        assert_eq!(app.user_profiles.active().display_name, "Kael");
        assert_eq!(app.user_profiles.active().accent_color, "#22c55e");
        let kael_id = app.user_profiles.active().id.clone();
        let kael_key = app.user_profiles.active().secret_key;

        // Editing preserves the persistent P2P key.
        let active_clone = app.user_profiles.active().clone();
        app.open_edit_profile_modal(&active_clone);
        app.profile_name_input = String::from("Kael Thorne");
        app.profile_color_input = String::from("#a855f7");
        assert!(app.save_profile_modal());
        assert_eq!(app.user_profiles.active().display_name, "Kael Thorne");
        assert_eq!(app.user_profiles.active().secret_key, kael_key);

        // Launcher + profile modal + Peer ID hover popup render cleanly without panicking.
        app.select_launcher_role(LauncherRole::Player);
        app.profile_modal_open = true;
        app.profile_id_popup = Some(kael_id.clone());
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| app.render_ui(ui));

        // Removing Kael falls back to the initial default profile.
        app.remove_profile(&kael_id);
        assert_eq!(app.user_profiles.list().len(), 1);
        assert_eq!(app.user_profiles.active().display_name, "Player");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn launcher_starts_on_role_selector_and_switches_roles_cleanly() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp::default();
        assert_eq!(app.launcher_role, None);

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        // Startup renders the role selector cleanly.
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));

        // Selecting Player allows profile modal, switching to GM or Change Role closes it.
        app.select_launcher_role(LauncherRole::Player);
        app.profile_modal_open = true;
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        assert!(app.profile_modal_open);

        app.select_launcher_role(LauncherRole::Gm);
        assert!(!app.profile_modal_open);
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));

        app.clear_launcher_role();
        assert_eq!(app.launcher_role, None);
        let _ = ctx.run_ui(input, |ui| app.render_ui(ui));

        // In-flight join prevents switching roles prematurely.
        app.select_launcher_role(LauncherRole::Player);
        app.pending_join_id = Some(String::from("in_flight_lobby"));
        app.clear_launcher_role();
        assert_eq!(app.launcher_role, Some(LauncherRole::Player));
    }

    #[test]
    fn top_hud_bars_never_overlap_and_sidebar_cards_share_uniform_width() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_hud_layout_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            campaign_name_input: String::from("The Extremely Long Campaign Name That Could Clip"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            status_message: String::from(
                "Very long diagnostic status message that used to collide with the right HUD pill",
            ),
            ..Default::default()
        };
        app.create_campaign();
        app.host_ticket = Some(String::from("77777777777777777777777777777777777777777777777777"));
        app.dice_input = String::from("1d6");
        app.submit_roll();
        app.dice_input = String::from("8d6+12");
        app.submit_roll();

        for (w, h) in [(640.0, 480.0), (920.0, 680.0), (1280.0, 800.0)] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h))),
                ..Default::default()
            };
            let mut log_card_widths = Vec::new();
            let mut scene_rect = egui::Rect::NOTHING;
            let mut dice_w = 0.0_f32;
            let mut real_panel_scroll_rect = egui::Rect::NOTHING;

            let _ = ctx.run_ui(input, |ui| {
                let canvas_rect = egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w - 310.0, h),
                );
                app.render_hud_overlays(ui.ctx(), canvas_rect);
                egui::Panel::right("test_side_panel")
                    .exact_size(310.0)
                    .frame(
                        egui::Frame::side_top_panel(&ui.ctx().global_style())
                            .fill(theme::BG_PANEL)
                            .inner_margin(egui::Margin::same(theme::MARGIN_PANEL)),
                    )
                    .show_inside(ui, |ui| {
                        let scene_r = theme::show_full_width_subcard(ui, |ui| {
                            ui.label("Scene & Tokens");
                            theme::action_row(ui, |ui| {
                                let _ = ui.button("Map");
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.map_path_input)
                                        .desired_width(ui.available_width()),
                                );
                            });
                            theme::action_row(ui, |ui| {
                                let _ = ui.button("Token");
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.new_token_label)
                                        .desired_width(ui.available_width()),
                                );
                            });
                        });
                        scene_rect = scene_r.response.rect;
                        let mid_r = theme::show_full_width_subcard(ui, |ui| {
                            ui.label("Dice & Session Log");
                        });
                        dice_w = mid_r.response.rect.width();
                        let scroll_out = egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for entry in &app.snapshot.as_ref().unwrap().log_entries {
                                    let lr = theme::show_full_width_subcard(ui, |ui| {
                                        ui.add(egui::Label::new(theme::mono(&entry.content)).wrap());
                                    });
                                    log_card_widths.push(lr.response.rect.width());
                                }
                            });
                        real_panel_scroll_rect = scroll_out.inner_rect;
                    });
            });

            let left_id = egui::Id::new("hud_top_left");
            let right_id = egui::Id::new("hud_top_right");
            let dice_id = egui::Id::new("hud_dice_log_bar");
            let left_rect = ctx.memory(|m| m.area_rect(left_id)).unwrap();
            let right_rect = ctx.memory(|m| m.area_rect(right_id)).unwrap();
            let dice_rect = ctx.memory(|m| m.area_rect(dice_id)).unwrap();
            assert!(
                !left_rect.intersects(right_rect),
                "HUD bars overlapped at {w}x{h}: left={left_rect:?}, right={right_rect:?}"
            );
            assert!(
                !dice_rect.intersects(left_rect) && !dice_rect.intersects(right_rect),
                "Dice log bar overlapped top HUD at {w}x{h}: dice={dice_rect:?}, left={left_rect:?}, right={right_rect:?}"
            );

            assert!(
                scene_rect.height() < 160.0,
                "action_row inflated card height: {scene_rect:?}"
            );
            assert!(
                real_panel_scroll_rect.height() > 100.0,
                "ScrollArea starved vertically: {real_panel_scroll_rect:?}"
            );
            assert!(
                (scene_rect.width() - dice_w).abs() < 1.5,
                "Scene and dice cards differed in width: scene_rect={scene_rect:?}, dice_w={dice_w}"
            );
            assert_eq!(log_card_widths.len(), 2);
            assert!(
                (log_card_widths[0] - log_card_widths[1]).abs() < 1.5,
                "Log cards differed in width: {log_card_widths:?}"
            );
        }

        // Verify collapsed vs expanded dice log bar height across multiple frames and player side panel renders Characters directly.
        app.dice_log_expanded = false;
        for _ in 0..2 {
            let _ = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let canvas_rect =
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(970.0, 800.0));
                    app.render_hud_overlays(ui.ctx(), canvas_rect);
                },
            );
        }
        let collapsed_rect = ctx
            .memory(|m| m.area_rect(egui::Id::new("hud_dice_log_bar")))
            .unwrap();
        let top_right_rect = ctx
            .memory(|m| m.area_rect(egui::Id::new("hud_top_right")))
            .unwrap();
        assert!(
            collapsed_rect.height() < 120.0 && !collapsed_rect.intersects(top_right_rect),
            "Collapsed dice log bar inflated or overlapped HUD: collapsed={collapsed_rect:?}, right={top_right_rect:?}"
        );

        app.dice_log_expanded = true;
        app.is_remote_player = true;
        for _ in 0..2 {
            let _ = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let canvas_rect =
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(970.0, 800.0));
                    app.render_hud_overlays(ui.ctx(), canvas_rect);
                    egui::Panel::right("player_side_panel")
                        .exact_size(310.0)
                        .show_inside(ui, |ui| app.render_side_panel(ui));
                },
            );
        }
        let expanded_rect = ctx
            .memory(|m| m.area_rect(egui::Id::new("hud_dice_log_bar")))
            .unwrap();
        assert!(
            expanded_rect.height() > collapsed_rect.height()
                && !expanded_rect.intersects(top_right_rect),
            "Expanded dice log bar height/overlap invalid: expanded={expanded_rect:?}, collapsed={collapsed_rect:?}, right={top_right_rect:?}"
        );

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn characters_tab_dnd5e_sheet_edit_token_link_and_adv_roll() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_chars_test_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let mut app = AtelierApp {
            campaign_name_input: String::from("Hero Campaign"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            new_actor_name: String::from("Lyra"),
            ..Default::default()
        };
        app.create_campaign();
        assert_eq!(
            app.active_pack.as_ref().map(|p| p.manifest.id.as_str()),
            Some("dnd5e")
        );

        app.create_actor();
        let mut actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        assert_eq!(actor.name, "Lyra");

        let mut sheet = app
            .active_pack
            .as_ref()
            .unwrap()
            .parse_sheet(&actor.sheet_json);
        sheet.insert(String::from("level"), serde_json::Value::from(5));
        sheet.insert(String::from("dex"), serde_json::Value::from(16));
        sheet.insert(String::from("prof_stealth"), serde_json::Value::from(true));
        actor.sheet_json = serde_json::to_string(&sheet).unwrap();
        actor.owner_peer_id = Some(app.local_peer_id());
        app.apply_actor_update(actor.clone());

        let saved_actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        let pack = app.active_pack.as_ref().unwrap();
        let parsed = pack.parse_sheet(&saved_actor.sheet_json);
        let derived = pack.evaluate_derived(&parsed).unwrap();
        assert_eq!(derived.get("proficiency_bonus").copied(), Some(3));
        assert_eq!(derived.get("dex_mod").copied(), Some(3));
        assert_eq!(derived.get("stealth_bonus").copied(), Some(6));

        app.actor_roll_mode_id = String::from("advantage");
        app.trigger_actor_check(&saved_actor, "skill_stealth", "Stealth");
        let last_log = app
            .snapshot
            .as_ref()
            .unwrap()
            .log_entries
            .last()
            .expect("roll log");
        assert_eq!(last_log.actor, "Lyra");
        assert!(last_log.content.contains("[Stealth (Adv)]"));
        assert!(last_log.content.contains("Expr: 2d20kh1+6"));

        app.new_token_label = String::from("Lyra Token");
        app.spawn_token();
        let mut token = app.snapshot.as_ref().unwrap().tokens[0].clone();
        token.actor_id = Some(saved_actor.id);
        app.store.as_ref().unwrap().update_token(&token).unwrap();
        app.snapshot.as_mut().unwrap().tokens[0] = token;
        assert_eq!(
            app.snapshot.as_ref().unwrap().tokens[0].actor_id,
            Some(saved_actor.id)
        );

        let mut renamed = saved_actor.clone();
        renamed.name = String::from("Lyra Shadowfoot");
        app.apply_actor_update(renamed);
        assert_eq!(
            app.snapshot.as_ref().unwrap().tokens[0].label,
            "Lyra Shadowfoot"
        );

        app.drawer_tab = DrawerTab::Characters;
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| {
            egui::Panel::right("chars_tab_test")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    app.render_side_panel(ui);
                });
        });

        let mut remote_check_actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        app.is_remote_player = true;
        assert!(app.can_edit_actor(&remote_check_actor));
        remote_check_actor.owner_peer_id = Some(String::from("other-peer"));
        assert!(!app.can_edit_actor(&remote_check_actor));
        app.is_remote_player = false;

        let actor_id = remote_check_actor.id;
        app.delete_actor(actor_id);
        let snap = app.snapshot.as_ref().unwrap();
        assert!(snap.actors.is_empty());
        assert_eq!(snap.tokens[0].actor_id, None);

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn characters_are_private_to_owners_and_players_create_their_own() {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "rpg_atelier_private_chars_{}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);

        let mut gm = AtelierApp {
            campaign_name_input: String::from("Private Table"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            new_actor_name: String::from("GM Secret NPC"),
            ..Default::default()
        };
        gm.create_campaign();
        gm.create_actor();
        gm.handle_net_event(NetEvent::RemoteCreateActor {
            peer_id: String::from("peer-alice"),
            name: String::from("Alice Hero"),
            sheet_json: String::from("{}"),
            from_vault: false,
        });

        // GM sees all actors (GM NPC + Alice Hero).
        assert_eq!(gm.visible_actors().len(), 2);

        // Simulated player view sees only actors assigned to their peer ID.
        let alice_id = gm.local_peer_id();
        gm.handle_net_event(NetEvent::RemoteCreateActor {
            peer_id: alice_id.clone(),
            name: String::from("Local Player Hero"),
            sheet_json: String::from("{}"),
            from_vault: false,
        });
        assert_eq!(gm.visible_actors().len(), 3);
        // Shared ("Everyone") character becomes visible and editable to all players.
        gm.new_actor_name = String::from("Shared Party Loot");
        gm.is_remote_player = false;
        gm.create_actor();
        let mut shared = gm.snapshot.as_ref().unwrap().actors.last().unwrap().clone();
        shared.owner_peer_id = Some(EVERYONE_OWNER_ID.to_string());
        gm.apply_actor_update(shared);

        gm.is_remote_player = true;
        let visible_to_player = gm.visible_actors();
        assert_eq!(visible_to_player.len(), 2);
        assert_eq!(visible_to_player[0].name, "Local Player Hero");
        assert_eq!(visible_to_player[0].owner_peer_id.as_deref(), Some(alice_id.as_str()));
        assert_eq!(visible_to_player[1].name, "Shared Party Loot");
        assert!(gm.can_edit_actor(&visible_to_player[1]));

        drop(gm);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn log_timestamps_convert_utc_to_local_timezone() {
        let utc_secs = 1_700_000_000_i64;
        let expected_dt = chrono::DateTime::<chrono::Utc>::from_timestamp(utc_secs, 0)
            .unwrap()
            .with_timezone(&chrono::Local);
        assert_eq!(
            format_local_log_timestamp(utc_secs),
            expected_dt.format("%H:%M:%S").to_string()
        );
        assert_eq!(
            format_local_log_datetime(utc_secs),
            expected_dt.format("%Y-%m-%d %H:%M:%S %:z").to_string()
        );
    }

    #[test]
    fn gm_launcher_requires_system_and_cortex_campaign_renders_pool_rolls() {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "rpg_atelier_cortex_app_{}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);

        let mut app = AtelierApp {
            launcher_role: Some(LauncherRole::Gm),
            campaign_name_input: String::from("Horizon Cortex"),
            campaign_path_input: path.display().to_string(),
            new_actor_name: String::from("Vera"),
            ..Default::default()
        };
        // No system chosen -> create_campaign refuses to create anything.
        assert!(app.campaign_system_id.is_none());
        app.create_campaign();
        assert!(app.snapshot.is_none());
        assert!(!path.exists());

        // Choosing Cortex with invalid <2 prime sets refuses creation cleanly.
        app.campaign_system_id = Some(String::from("cortex"));
        let mut invalid_sel = default_pack_selection("cortex").unwrap();
        invalid_sel.insert(String::from("prime_sets"), vec![String::from("values")]);
        app.campaign_pack_selection = invalid_sel;
        app.create_campaign();
        assert!(app.snapshot.is_none());
        assert!(!path.exists());

        // Render GM Launcher with Cortex modules enabled headlessly.
        app.campaign_pack_selection = default_pack_selection("cortex").unwrap();
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let launcher_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(launcher_input, |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                app.render_gm_launcher(ui);
            });
        });

        // Creating default Cortex campaign loads triad + 19 skills + fixed d8 distinctions.
        app.create_campaign();
        assert_eq!(
            app.active_pack.as_ref().map(|p| p.manifest.id.as_str()),
            Some("cortex")
        );
        assert_eq!(app.actor_roll_mode_id, "keep2");
        assert_eq!(
            app.snapshot.as_ref().unwrap().scenes[0].unit_label,
            "zone"
        );

        app.create_actor();
        let mut actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        let mut sheet = app
            .active_pack
            .as_ref()
            .unwrap()
            .parse_sheet(&actor.sheet_json);
        assert!(sheet.contains_key("physical"));
        assert!(sheet.contains_key("notice"));
        assert_eq!(sheet.get("dist_1_pool").and_then(|v| v.as_str()), Some("d8"));
        sheet.insert(
            String::from("temp_assets"),
            serde_json::json!([{ "name": "Crowbar", "die": 8, "count": 1, "note": "", "active": true }]),
        );
        actor.sheet_json = serde_json::to_string(&sheet).unwrap();
        app.apply_actor_update(actor.clone());

        // GM raises queued difficulty & static opposition; player responds using chosen traits.
        app.opposition_target_actor_id = Some(actor.id);
        app.opposition_label_input = String::from("Climb Cliff");
        app.raise_gm_opposition(Some(("diff_easy", "Easy (2d6)")), None, None);
        app.opposition_label_input = String::from("Trap");
        app.raise_gm_opposition(None, None, Some(11));
        assert_eq!(app.snapshot.as_ref().unwrap().opposition_queue.len(), 2);
        let diff_log = app.snapshot.as_ref().unwrap().log_entries.last().unwrap();
        assert!(diff_log.content.contains("Opposition -> Vera"));

        app.actor_roll_mode_id = String::from("keep3");
        app.trigger_actor_check(&actor, "roll_pool", "Roll Selected Pool");
        let last_log = app
            .snapshot
            .as_ref()
            .unwrap()
            .log_entries
            .last()
            .expect("cortex roll log");
        assert!(last_log.content.contains("Keep 3 (1 PP)"));
        assert!(last_log.content.contains("vs Climb Cliff"));
        assert!(last_log.content.contains("vs "));
        assert_eq!(app.snapshot.as_ref().unwrap().opposition_queue.len(), 1);
        assert_eq!(
            app.snapshot.as_ref().unwrap().opposition_queue[0].label,
            "Trap"
        );

        app.drawer_tab = DrawerTab::Play;
        let play_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(play_input, |ui| {
            egui::Panel::right("cortex_play_tab_test")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    app.render_side_panel(ui);
                });
        });

        app.drawer_tab = DrawerTab::Characters;
        let char_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(char_input, |ui| {
            egui::Panel::right("cortex_chars_tab_test")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    app.render_side_panel(ui);
                });
        });
        drop(app);
        let _ = fs::remove_file(&path);

        // Custom modular Cortex campaign: values + relationships + doom_pool persists across reopen.
        let mut mod_path = std::env::temp_dir();
        mod_path.push(format!(
            "rpg_atelier_cortex_modular_app_{}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&mod_path);

        let mut mod_sel = default_pack_selection("cortex").unwrap();
        mod_sel.insert(
            String::from("prime_sets"),
            vec![String::from("values"), String::from("relationships")],
        );
        mod_sel.insert(
            String::from("gm_resource_mod"),
            vec![String::from("doom_pool")],
        );

        let mut mod_app = AtelierApp {
            campaign_name_input: String::from("Modular Drama"),
            campaign_system_id: Some(String::from("cortex")),
            campaign_pack_selection: mod_sel,
            campaign_path_input: mod_path.display().to_string(),
            new_actor_name: String::from("Marin"),
            ..Default::default()
        };
        mod_app.create_campaign();
        mod_app.create_actor();
        let mod_actor = mod_app.snapshot.as_ref().unwrap().actors[0].clone();
        mod_app.opposition_target_actor_id = Some(mod_actor.id);
        mod_app.opposition_label_input = String::from("Doom Challenge");
        mod_app.raise_gm_opposition(Some(("roll_doom_pool", "Roll Doom Pool")), None, None);
        assert!(mod_app
            .snapshot
            .as_ref()
            .unwrap()
            .log_entries
            .last()
            .unwrap()
            .content
            .contains("Doom Challenge"));
        assert_eq!(mod_app.snapshot.as_ref().unwrap().opposition_queue.len(), 1);
        drop(mod_app);

        let mut reopened = AtelierApp {
            campaign_path_input: mod_path.display().to_string(),
            ..Default::default()
        };
        reopened.open_campaign();
        reopened.wait_for_campaign_load();
        let re_pack = reopened.active_pack.as_ref().expect("reopened pack");
        assert!(re_pack.manifest.sections.iter().any(|s| s.id == "values"));
        assert!(re_pack.manifest.sections.iter().all(|s| s.id != "skills"));
        reopened.drawer_tab = DrawerTab::Characters;
        let mod_char_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(mod_char_input, |ui| {
            egui::Panel::right("cortex_modular_chars_test")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    reopened.render_side_panel(ui);
                });
        });

        drop(reopened);
        let _ = fs::remove_file(&mod_path);
    }

    #[test]
    fn cortex_heroic_preset_presets_ui_and_bidirectional_contests() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_cortex_contest_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let setup = atelier_core::system_pack::builtin_pack_setup("cortex")
            .unwrap()
            .expect("cortex setup");
        let heroic_preset = setup
            .presets
            .iter()
            .find(|p| p.id == "values_stress_challenges")
            .expect("heroic preset");

        let mut app = AtelierApp {
            campaign_name_input: String::from("Heroic Contests"),
            campaign_system_id: Some(String::from("cortex")),
            campaign_pack_selection: heroic_preset.selection.clone(),
            campaign_path_input: path.display().to_string(),
            ..Default::default()
        };

        // Render Launcher with Presets UI and create campaign.
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let launcher_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(launcher_input, |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                app.render_gm_launcher(ui);
            });
        });

        app.create_campaign();
        assert_eq!(
            app.active_pack.as_ref().unwrap().manifest.roll_modes.len(),
            5
        );

        app.new_actor_name = String::from("Kael");
        app.create_actor();
        let mut kael = app.snapshot.as_ref().unwrap().actors[0].clone();
        kael.owner_peer_id = Some(String::from("peer_a"));
        app.apply_actor_update(kael.clone());

        app.new_actor_name = String::from("Rowan");
        app.create_actor();
        let mut rowan = app
            .snapshot
            .as_ref()
            .unwrap()
            .actors
            .iter()
            .find(|a| a.name == "Rowan")
            .unwrap()
            .clone();
        rowan.owner_peer_id = None;
        let mut rowan_sheet = app
            .active_pack
            .as_ref()
            .unwrap()
            .parse_sheet(&rowan.sheet_json);
        rowan_sheet.insert(String::from("catalyst_die"), serde_json::Value::from(8));
        rowan.sheet_json = serde_json::to_string(&rowan_sheet).unwrap();
        app.apply_actor_update(rowan.clone());

        // Botched (all_excluded) roll never pushes a Contest even with push_as_contest enabled.
        app.handle_net_event(NetEvent::RemoteRollActorCheck {
            peer_id: String::from("peer_a"),
            actor_id: kael.id,
            action_label: String::from("Botched Contest"),
            expression: String::from("pool(2d1+10;keep=2;exclude=1;effect)"),
            challenge_id: None,
            push_as_contest: true,
            contest_target_actor_id: None,
        });
        assert!(app.snapshot.as_ref().unwrap().opposition_queue.is_empty());

        // Remote peer initiating an open Contest with an inaccessible private actor target hint falls back to None.
        app.handle_net_event(NetEvent::RemoteRollActorCheck {
            peer_id: String::from("peer_a"),
            actor_id: kael.id,
            action_label: String::from("Roll Selected Pool (Keep 2)"),
            expression: String::from("pool(2d1+10;keep=2;effect)"),
            challenge_id: None,
            push_as_contest: true,
            contest_target_actor_id: Some(rowan.id),
        });
        assert_eq!(app.snapshot.as_ref().unwrap().opposition_queue.len(), 1);
        let first_ch = app.snapshot.as_ref().unwrap().opposition_queue[0].clone();
        assert_eq!(first_ch.label, "Contest: Kael");
        assert_eq!(first_ch.source_actor_id, Some(kael.id));
        assert_eq!(first_ch.target_actor_id, None);
        assert_eq!(first_ch.target, 12);
        // Source actor must not see its own pushed open Contest; GM-only Catalyst sees it.
        assert!(app.visible_challenges_for_actor(kael.id).is_empty());
        assert_eq!(app.visible_challenges_for_actor(rowan.id).len(), 1);

        // Catalyst replies against #1 via push_contest_challenge -> beats target, dequeues #1, escalates back to Kael.
        let win_outcome = dice::evaluate("pool(2d1+14;keep=2;target=12;margin_step=5)").unwrap();
        assert_eq!(win_outcome.total, 16);
        assert_eq!(win_outcome.beat_target, Some(true));
        app.snapshot
            .as_mut()
            .unwrap()
            .opposition_queue
            .retain(|c| c.id != first_ch.id);
        assert!(app.push_contest_challenge(
            rowan.id,
            &rowan.name,
            &win_outcome,
            Some(&first_ch),
            None,
        ));
        assert_eq!(app.snapshot.as_ref().unwrap().opposition_queue.len(), 1);
        let reply_ch = app.snapshot.as_ref().unwrap().opposition_queue[0].clone();
        assert_eq!(reply_ch.label, "Contest: Rowan");
        assert_eq!(reply_ch.source_actor_id, Some(rowan.id));
        assert_eq!(reply_ch.target_actor_id, Some(kael.id));
        assert_eq!(app.visible_challenges_for_actor(kael.id).len(), 1);
        assert!(app.visible_challenges_for_actor(rowan.id).is_empty());

        // Remote reply from Kael beating Rowan's Contest authoritatively targets GM-only Rowan back.
        app.handle_net_event(NetEvent::RemoteRollActorCheck {
            peer_id: String::from("peer_a"),
            actor_id: kael.id,
            action_label: String::from("Escalate"),
            expression: String::from("pool(2d1+17;keep=2;target=16;margin_step=5)"),
            challenge_id: Some(reply_ch.id),
            push_as_contest: true,
            contest_target_actor_id: None,
        });
        assert_eq!(app.snapshot.as_ref().unwrap().opposition_queue.len(), 1);
        let escalated = app.snapshot.as_ref().unwrap().opposition_queue[0].clone();
        assert_eq!(escalated.target_actor_id, Some(rowan.id));
        assert_eq!(escalated.source_actor_id, Some(kael.id));
        assert_eq!(escalated.target, 19);

        // Failing a high target (#1 target 99) via trigger_actor_check dequeues without escalating.
        app.clear_challenges();
        app.opposition_target_actor_id = Some(rowan.id);
        app.opposition_label_input = String::from("Impossible");
        app.raise_gm_opposition(None, None, Some(99));
        app.apply_queued_challenge = true;
        app.push_roll_as_contest = true;
        app.trigger_actor_check(&rowan, "roll_pool", "Roll Selected Pool");
        assert!(app.snapshot.as_ref().unwrap().opposition_queue.is_empty());

        // Headless render of Characters & Play tabs with wrapped roll modes, Contest controls, and Challenge Pool.
        app.selected_actor_id = Some(kael.id);
        app.drawer_tab = DrawerTab::Characters;
        let char_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(char_input, |ui| {
            egui::Panel::right("heroic_chars_test")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    app.render_side_panel(ui);
                });
        });

        app.drawer_tab = DrawerTab::Play;
        let play_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(play_input, |ui| {
            egui::Panel::right("heroic_play_test")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    app.render_side_panel(ui);
                });
        });

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn structured_roll_log_renders_hierarchy_for_pool_challenges_and_legacy_entries() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_structured_log_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            campaign_name_input: String::from("Readable Logs"),
            campaign_system_id: Some(String::from("cortex")),
            campaign_path_input: path.display().to_string(),
            ..Default::default()
        };
        app.create_campaign();

        let store = app.store.as_ref().unwrap();
        let snap = app.snapshot.as_mut().unwrap();
        snap.log_entries.push(
            store
                .append_log(
                    "roll",
                    "Vera",
                    "[Roll Selected Pool vs Climb Cliff] 17 (vs 10: +7, +1 step) | Effect d10 | Kept: d12:9, d8:8 | Unkept: d10:4 | Excluded(1): 1 [d6:1] | Expr: pool(d12+d10+d8+d6;keep=2;exclude=1;effect;target=10;margin_step=5)",
                )
                .unwrap(),
        );
        snap.log_entries.push(
            store
                .append_log(
                    "roll",
                    "GM",
                    "[Legacy] 2d20kh1+5 => [d20:18, ~d20:4~] + 5 = 23",
                )
                .unwrap(),
        );

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        app.dice_log_expanded = true;
        for _ in 0..2 {
            let _ = ctx.run_ui(input.clone(), |ui| {
                let canvas_rect =
                    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(970.0, 800.0));
                app.render_hud_overlays(ui.ctx(), canvas_rect);
            });
        }
        let expanded_rect = ctx
            .memory(|m| m.area_rect(egui::Id::new("hud_dice_log_bar")))
            .unwrap();
        assert!(expanded_rect.width() <= 340.0);
        assert!(expanded_rect.height() > 120.0);

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn cortex_selected_pool_preview_lists_active_traits_and_supports_deselect_and_clear() {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "rpg_atelier_cortex_pool_preview_{}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);

        let setup = atelier_core::system_pack::builtin_pack_setup("cortex")
            .unwrap()
            .expect("cortex setup");
        let heroic_preset = setup
            .presets
            .iter()
            .find(|p| p.id == "values_stress_challenges")
            .expect("heroic preset");

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            campaign_name_input: String::from("Preview Table"),
            campaign_system_id: Some(String::from("cortex")),
            campaign_pack_selection: heroic_preset.selection.clone(),
            campaign_path_input: path.display().to_string(),
            new_actor_name: String::from("Marin"),
            ..Default::default()
        };
        app.create_campaign();
        app.create_actor();
        let mut actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        let pack = app.active_pack.as_ref().unwrap();
        assert!(pack_supports_pool_preview(pack));

        let mut sheet = pack.parse_sheet(&actor.sheet_json);
        sheet.insert(String::from("double_die"), serde_json::Value::from(6));
        sheet.insert(
            String::from("temp_assets"),
            serde_json::json!([
                { "name": "Crowbar", "die": 8, "count": 1, "note": "", "active": true }
            ]),
        );
        actor.sheet_json = serde_json::to_string(&sheet).unwrap();
        app.apply_actor_update(actor);

        let entries = collect_selected_pool_entries(app.active_pack.as_ref().unwrap(), &sheet);
        assert!(entries.iter().any(|e| e.label == "Agility" && e.die_summary == "d8"));
        assert!(entries.iter().any(|e| e.label == "Devotion" && e.die_summary == "d10"));
        assert!(entries.iter().any(|e| e.label == "Crowbar" && e.die_summary == "d8"));
        assert!(entries
            .iter()
            .any(|e| e.label == "SFX Double / Extra Die" && e.die_summary == "d6"));

        // Deselect a single trait entry (Crowbar) while keeping the rest active.
        let crowbar = entries.iter().find(|e| e.label == "Crowbar").unwrap().clone();
        assert!(deselect_pool_entry(
            &mut sheet,
            &crowbar.key,
            app.active_pack.as_ref().unwrap()
        ));
        let after_single =
            collect_selected_pool_entries(app.active_pack.as_ref().unwrap(), &sheet);
        assert!(after_single.iter().all(|e| e.label != "Crowbar"));
        assert!(!after_single.is_empty());

        // Headless Characters tab renders the Selected Pool Preview cleanly beneath character name.
        app.drawer_tab = DrawerTab::Characters;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| {
            egui::Panel::right("cortex_pool_preview_test")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    app.render_side_panel(ui);
                });
        });

        // Clear Pool deactivates all remaining selections cleanly.
        assert!(clear_selected_pool_entries(
            &mut sheet,
            &after_single,
            app.active_pack.as_ref().unwrap()
        ));
        assert!(
            collect_selected_pool_entries(app.active_pack.as_ref().unwrap(), &sheet).is_empty()
        );

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn opposition_queue_renders_structured_roll_summaries_in_character_and_gm_views() {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "rpg_atelier_structured_opp_{}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            campaign_name_input: String::from("Structured Queue"),
            campaign_system_id: Some(String::from("cortex")),
            campaign_path_input: path.display().to_string(),
            new_actor_name: String::from("Vera"),
            ..Default::default()
        };
        app.create_campaign();
        app.create_actor();
        let actor_id = app.snapshot.as_ref().unwrap().actors[0].id;

        let snap = app.snapshot.as_mut().unwrap();
        snap.opposition_queue.push(OppositionChallenge {
            id: 1,
            target_actor_id: Some(actor_id),
            source_actor_id: None,
            label: String::from("Climb Cliff"),
            target: 14,
            summary: String::from(
                "14 | Effect d10 | Kept: d10:8, d8:6 | Unkept: d10:3 | Excluded(1): 1 [d6:1] | Expr: pool(d10+d10+d8+d6;keep=2;exclude=1;effect)",
            ),
        });
        snap.opposition_queue.push(OppositionChallenge {
            id: 2,
            target_actor_id: None,
            source_actor_id: None,
            label: String::from("Trap"),
            target: 11,
            summary: String::from("Static Target 11"),
        });

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| {
            egui::Panel::right("opp_queue_chars")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    app.render_characters_tab(ui);
                });
        });
        let _ = ctx.run_ui(input, |ui| {
            egui::Panel::right("opp_queue_gm")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    app.render_play_tab(ui);
                });
        });

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn checks_and_rolls_dropdown_selects_mode_and_action_and_triggers_roll() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_roll_dropdown_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            campaign_name_input: String::from("Dropdown Rolls"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            new_actor_name: String::from("Kael"),
            ..Default::default()
        };
        app.create_campaign();
        app.create_actor();

        let pack = app.active_pack.as_ref().unwrap();
        let initial = resolve_actor_roll_action(pack, &app.actor_roll_action_id)
            .expect("default non-gm action");
        assert!(!initial.gm_only);
        assert_eq!(app.actor_roll_action_id, initial.id);

        // Falls back cleanly to the first non-GM action when id is unknown.
        let fallback = resolve_actor_roll_action(pack, "nonexistent_action").unwrap();
        assert_eq!(fallback.id, initial.id);

        app.actor_roll_mode_id = String::from("advantage");
        app.actor_roll_action_id = String::from("skill_stealth");

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| {
            egui::Panel::right("dropdown_rolls_chars")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    app.render_characters_tab(ui);
                });
        });

        // Triggering the selected check respects selected mode and action id.
        let actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        let picked = resolve_actor_roll_action(
            app.active_pack.as_ref().unwrap(),
            &app.actor_roll_action_id,
        )
        .unwrap()
        .clone();
        app.trigger_actor_check(&actor, &picked.id, &picked.label);
        let last_log = app.snapshot.as_ref().unwrap().log_entries.last().unwrap();
        assert!(last_log.content.contains("[Stealth (Adv)]"));
        assert!(last_log.content.contains("Expr: 2d20kh1"));

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn gm_opposition_dropdown_filters_relevant_fields_and_triggers_challenges() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        // 1. D&D 5e has no gm_only actions and defaults to Custom Roll.
        let mut dnd_path = std::env::temp_dir();
        dnd_path.push(format!(
            "rpg_atelier_gm_opp_dnd_{}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&dnd_path);
        let mut dnd_app = AtelierApp {
            campaign_name_input: String::from("DND Opp"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: dnd_path.display().to_string(),
            ..Default::default()
        };
        dnd_app.create_campaign();
        assert_eq!(dnd_app.opposition_action_id, OPP_ACTION_CUSTOM_DICE);
        assert_eq!(
            resolve_opposition_action(dnd_app.active_pack.as_ref(), "unknown_action").0,
            OPP_ACTION_CUSTOM_DICE
        );
        assert_eq!(
            resolve_opposition_action(dnd_app.active_pack.as_ref(), OPP_ACTION_CUSTOM_TARGET).1,
            "Custom Target"
        );
        let _ = ctx.run_ui(input.clone(), |ui| {
            egui::Panel::right("gm_opp_dnd")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    dnd_app.render_gm_opposition_card(ui);
                });
        });
        drop(dnd_app);
        let _ = fs::remove_file(&dnd_path);

        // 2. Cortex Heroic defaults to roll_challenge_pool and filters irrelevant GM fields.
        let mut cortex_path = std::env::temp_dir();
        cortex_path.push(format!(
            "rpg_atelier_gm_opp_cortex_{}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&cortex_path);
        let cortex_setup = builtin_pack_setup("cortex")
            .unwrap()
            .expect("cortex setup");
        let heroic = cortex_setup
            .presets
            .iter()
            .find(|p| p.id == "values_stress_challenges")
            .expect("heroic preset");
        let mut cortex_app = AtelierApp {
            campaign_name_input: String::from("Cortex Opp"),
            campaign_system_id: Some(String::from("cortex")),
            campaign_pack_selection: heroic.selection.clone(),
            campaign_path_input: cortex_path.display().to_string(),
            ..Default::default()
        };
        cortex_app.create_campaign();
        assert_eq!(cortex_app.opposition_action_id, "roll_challenge_pool");
        assert_eq!(
            resolve_opposition_action(cortex_app.active_pack.as_ref(), "unknown_action").0,
            "roll_challenge_pool"
        );

        assert!(gm_field_relevant_for_action("gm_bank_pp", "roll_challenge_pool"));
        assert!(gm_field_relevant_for_action("challenge_pool_dice", "roll_challenge_pool"));
        assert!(!gm_field_relevant_for_action("opp_extra_dice", "roll_challenge_pool"));
        assert!(!gm_field_relevant_for_action("doom_pool_dice", "roll_challenge_pool"));
        assert!(!gm_field_relevant_for_action("crisis_pool_dice", "roll_challenge_pool"));

        assert!(gm_field_relevant_for_action("gm_bank_pp", "diff_challenging"));
        assert!(gm_field_relevant_for_action("opp_extra_dice", "diff_challenging"));
        assert!(!gm_field_relevant_for_action("challenge_pool_dice", "diff_challenging"));

        assert!(gm_field_relevant_for_action("gm_bank_pp", OPP_ACTION_CUSTOM_DICE));
        assert!(!gm_field_relevant_for_action("challenge_pool_dice", OPP_ACTION_CUSTOM_DICE));
        assert!(!gm_field_relevant_for_action("opp_extra_dice", OPP_ACTION_CUSTOM_DICE));
        assert!(gm_field_relevant_for_action("gm_bank_pp", OPP_ACTION_CUSTOM_TARGET));
        assert!(!gm_field_relevant_for_action("challenge_pool_dice", OPP_ACTION_CUSTOM_TARGET));
        assert!(!gm_field_relevant_for_action("opp_extra_dice", OPP_ACTION_CUSTOM_TARGET));

        // Hidden opp_extra_dice must not leak into roll_challenge_pool.
        cortex_app.gm_sheet.insert(
            String::from("opp_extra_dice"),
            serde_json::json!([{ "name": "Extra", "die": 12, "count": 1, "note": "", "active": true }]),
        );
        cortex_app.raise_gm_opposition(
            Some(("roll_challenge_pool", "Roll Challenge Pool")),
            None,
            None,
        );
        let challenge_log = cortex_app
            .snapshot
            .as_ref()
            .unwrap()
            .log_entries
            .last()
            .unwrap();
        assert!(challenge_log
            .content
            .contains("Expr: pool(d8+d8+d8;keep=2;exclude=1;effect)"));

        for action_id in [
            "roll_challenge_pool",
            "diff_challenging",
            OPP_ACTION_CUSTOM_DICE,
            OPP_ACTION_CUSTOM_TARGET,
        ] {
            cortex_app.opposition_action_id = String::from(action_id);
            let _ = ctx.run_ui(input.clone(), |ui| {
                egui::Panel::right("gm_opp_cortex")
                    .exact_size(310.0)
                    .show_inside(ui, |ui| {
                        cortex_app.render_gm_opposition_card(ui);
                    });
            });
        }

        // Custom roll and custom target triggers work as expected.
        cortex_app.opposition_label_input = String::from("Ambush");
        cortex_app.raise_gm_opposition(None, Some("2d6+3"), None);
        cortex_app.opposition_label_input = String::from("Gate Lock");
        cortex_app.raise_gm_opposition(None, None, Some(14));
        let queue = &cortex_app.snapshot.as_ref().unwrap().opposition_queue;
        assert_eq!(queue.len(), 3);
        assert_eq!(queue[1].label, "Ambush");
        assert_eq!(queue[2].label, "Gate Lock");
        assert_eq!(queue[2].target, 14);

        drop(cortex_app);
        let _ = fs::remove_file(&cortex_path);

        // 3. Pathfinder defaults to gm_dc_by_level and hides level during Simple DCs and custom options.
        let mut pf_path = std::env::temp_dir();
        pf_path.push(format!(
            "rpg_atelier_gm_opp_pf_{}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&pf_path);
        let mut pf_app = AtelierApp {
            campaign_name_input: String::from("PF Opp"),
            campaign_system_id: Some(String::from("pathfinder")),
            campaign_path_input: pf_path.display().to_string(),
            ..Default::default()
        };
        pf_app.create_campaign();
        assert_eq!(pf_app.opposition_action_id, "gm_dc_by_level");
        assert!(gm_field_relevant_for_action("gm_dc_level", "gm_dc_by_level"));
        assert!(gm_field_relevant_for_action("gm_dc_adjustment", "gm_dc_by_level"));
        assert!(!gm_field_relevant_for_action("gm_dc_level", "gm_dc_simple_trained"));
        assert!(gm_field_relevant_for_action("gm_dc_adjustment", "gm_dc_simple_trained"));
        assert!(!gm_field_relevant_for_action("gm_dc_level", OPP_ACTION_CUSTOM_DICE));
        assert!(!gm_field_relevant_for_action("gm_dc_adjustment", OPP_ACTION_CUSTOM_DICE));
        assert!(!gm_field_relevant_for_action("gm_dc_level", OPP_ACTION_CUSTOM_TARGET));
        assert!(!gm_field_relevant_for_action("gm_dc_adjustment", OPP_ACTION_CUSTOM_TARGET));

        for action_id in [
            "gm_dc_by_level",
            "gm_dc_simple_trained",
            OPP_ACTION_CUSTOM_TARGET,
        ] {
            pf_app.opposition_action_id = String::from(action_id);
            let _ = ctx.run_ui(input.clone(), |ui| {
                egui::Panel::right("gm_opp_pf")
                    .exact_size(310.0)
                    .show_inside(ui, |ui| {
                        pf_app.render_gm_opposition_card(ui);
                    });
            });
        }

        drop(pf_app);
        let _ = fs::remove_file(&pf_path);
    }

    #[test]
    fn pathfinder_campaign_presets_gm_dc_and_four_degree_checks() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_pf_app_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let setup = builtin_pack_setup("pathfinder")
            .unwrap()
            .expect("pathfinder setup");
        let gritty_preset = setup
            .presets
            .iter()
            .find(|p| p.id == "gritty_no_level")
            .expect("gritty_no_level preset");

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            launcher_role: Some(LauncherRole::Gm),
            campaign_name_input: String::from("Borderlands Expedition"),
            campaign_system_id: Some(String::from("pathfinder")),
            campaign_pack_selection: gritty_preset.selection.clone(),
            campaign_path_input: path.display().to_string(),
            ..Default::default()
        };

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        let _ = ctx.run_ui(input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                app.render_launcher(ui);
            });
        });

        app.create_campaign();
        assert_eq!(
            app.snapshot
                .as_ref()
                .map(|s| s.metadata.system_id.as_str()),
            Some("pathfinder")
        );

        // Create a character and configure proficiency + condition values.
        app.new_actor_name = String::from("Kestrel");
        app.create_actor();
        let mut actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        let pack = app.active_pack.as_ref().unwrap();
        let mut sheet = pack.parse_sheet(&actor.sheet_json);
        sheet.insert(String::from("level"), serde_json::Value::from(5));
        sheet.insert(String::from("dex"), serde_json::Value::from(4));
        sheet.insert(String::from("prof_stealth"), serde_json::Value::from("expert"));
        sheet.insert(String::from("frightened"), serde_json::Value::from(1));
        actor.sheet_json = serde_json::to_string(&sheet).unwrap();
        app.apply_actor_update(actor.clone());

        // GM raises a level-based DC challenge into the Opposition Queue.
        app.gm_sheet
            .insert(String::from("gm_dc_level"), serde_json::Value::from(5));
        app.gm_sheet
            .insert(String::from("gm_dc_adjustment"), serde_json::Value::from(0));
        app.opposition_label_input = String::from("Sentry Patrol");
        app.raise_gm_opposition(Some(("gm_dc_by_level", "DC by Level")), None, None);
        assert_eq!(app.snapshot.as_ref().unwrap().opposition_queue.len(), 1);
        // Under Gritty (PWL), level 5 DC (20) - 5 = 15.
        assert_eq!(app.snapshot.as_ref().unwrap().opposition_queue[0].target, 15);

        // Render both Play and Characters drawer tabs headlessly.
        let _ = ctx.run_ui(input.clone(), |ui| {
            egui::Panel::right("pf_play_tab_test")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    app.render_play_tab(ui);
                });
        });
        let _ = ctx.run_ui(input, |ui| {
            egui::Panel::right("pf_chars_tab_test")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    app.render_characters_tab(ui);
                });
        });

        // Trigger a Stealth check in Fortune mode against queued challenge #1.
        app.actor_roll_mode_id = String::from("fortune");
        app.apply_queued_challenge = true;
        let actor_now = app.snapshot.as_ref().unwrap().actors[0].clone();
        app.trigger_actor_check(&actor_now, "skill_stealth", "Stealth");
        assert!(app.snapshot.as_ref().unwrap().opposition_queue.is_empty());

        let last_log = app
            .snapshot
            .as_ref()
            .unwrap()
            .log_entries
            .last()
            .expect("pathfinder roll log");
        assert!(last_log.content.contains("[Stealth (Fortune (2d20kh1)) vs Sentry Patrol]"));
        assert!(last_log.content.contains("vs 15: "));
        assert!(
            last_log.content.contains("Crit Pass")
                || last_log.content.contains("Pass")
                || last_log.content.contains("Fail")
                || last_log.content.contains("Crit Fail")
        );
        assert!(last_log.content.contains(";degree_step=10;nat_shift)"));

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn offline_character_drafts_fast_forward_and_gm_conflict_resolution() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_offline_drafts_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("campaign.sqlite");
        let lobbies_path = dir.join("saved_lobbies.json");
        let profiles_path = dir.join("user_profiles.json");

        let ctx = egui::Context::default();
        theme::install(&ctx);

        let mut player_profiles = UserProfilesStore::open(&profiles_path).unwrap();
        let p_id = player_profiles.create("Aria", "#3b82f6", 10).unwrap().id.clone();
        player_profiles.set_active(&p_id).unwrap();
        let player_peer_id = peer_id_for_secret_key(&player_profiles.active().secret_key);

        let mut gm_app = AtelierApp {
            launcher_role: Some(LauncherRole::Gm),
            campaign_name_input: String::from("Offline Sync Keep"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: db_path.display().to_string(),
            ..Default::default()
        };
        gm_app.create_campaign();
        let store = gm_app.store.as_ref().unwrap();
        let aria = store
            .create_actor(
                "Aria",
                Some(&player_peer_id),
                r#"{"level":1,"hp":10,"max_hp":10,"str":14,"dex":16}"#,
            )
            .unwrap();
        let bram = store
            .create_actor(
                "Bram",
                Some(&player_peer_id),
                r#"{"level":1,"hp":12,"max_hp":12,"str":16,"dex":12}"#,
            )
            .unwrap();
        let shared = store
            .create_actor(
                "Camp Cart",
                Some(EVERYONE_OWNER_ID),
                r#"{"level":1,"hp":30}"#,
            )
            .unwrap();
        gm_app.snapshot.as_mut().unwrap().actors.push(aria.clone());
        gm_app.snapshot.as_mut().unwrap().actors.push(bram.clone());
        gm_app.snapshot.as_mut().unwrap().actors.push(shared);

        let mut player_app = AtelierApp {
            user_profiles: player_profiles,
            saved_lobbies: SavedLobbiesStore::open(&lobbies_path).unwrap(),
            ..Default::default()
        };
        let lobby_id = String::from("7777777777777777777777777777777777777777777777777777777777777777");
        player_app.pending_join_id = Some(lobby_id.clone());
        let snap_clone = gm_app.snapshot.as_ref().unwrap().clone();
        player_app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(snap_clone),
            peers: Vec::new(),
            active_asset: None,
        });
        assert_eq!(
            player_app.saved_lobbies.actors_for_peer(&lobby_id, &player_peer_id).len(),
            2
        );

        // Player goes offline, opens dedicated Offline Sheet menu, switches dropdown selection, and renders headlessly.
        player_app.leave_lobby();
        player_app.offline_draft_lobby_id = Some(lobby_id.clone());
        player_app.offline_selected_actor_id = Some(bram.id);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                player_app.render_player_launcher(ui);
            });
        });
        player_app.offline_selected_actor_id = Some(aria.id);
        let _ = ctx.run_ui(input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                player_app.render_player_launcher(ui);
            });
        });

        let is_dirty = player_app
            .saved_lobbies
            .update_actor_draft(
                &lobby_id,
                &player_peer_id,
                aria.id,
                "Aria Vance",
                r#"{"level":2,"hp":10,"max_hp":16,"str":14,"dex":18}"#,
                100,
            )
            .unwrap();
        assert!(is_dirty);

        // 1. Fast-forward case: base_rev matches server_rev -> auto-applies & bumps rev to 2.
        let draft1 = player_app
            .saved_lobbies
            .actors_for_peer(&lobby_id, &player_peer_id)
            .into_iter()
            .find(|c| c.actor_id == aria.id)
            .unwrap();
        player_app.pending_join_id = Some(lobby_id.clone());
        player_app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(gm_app.snapshot.as_ref().unwrap().clone()),
            peers: Vec::new(),
            active_asset: None,
        });
        assert!(player_app
            .status_message
            .contains("submitted 1 offline character draft(s)"));

        gm_app.handle_net_event(NetEvent::RemoteSubmitActorDraft {
            peer_id: player_peer_id.clone(),
            nickname: String::from("Aria"),
            actor_id: draft1.actor_id,
            base_rev: draft1.base_rev,
            base_name: draft1.base_name.clone(),
            base_sheet_json: draft1.base_sheet_json.clone(),
            draft_name: draft1.draft_name.clone(),
            draft_sheet_json: draft1.draft_sheet_json.clone(),
        });
        assert!(gm_app.pending_draft_conflicts.is_empty());
        let saved_ff = gm_app.snapshot.as_ref().unwrap().actors[0].clone();
        assert_eq!(saved_ff.rev, 2);
        assert_eq!(saved_ff.name, "Aria Vance");

        player_app.handle_net_event(NetEvent::ClientBroadcast(
            ServerBroadcast::ActorUpserted { actor: saved_ff.clone() },
        ));
        let cached_after_ff = player_app
            .saved_lobbies
            .actors_for_peer(&lobby_id, &player_peer_id)
            .into_iter()
            .find(|c| c.actor_id == aria.id)
            .unwrap();
        assert!(!cached_after_ff.dirty);
        assert_eq!(cached_after_ff.base_rev, 2);

        // 2. Conflict case: player goes offline and edits DEX->20, while GM edits HP->4 (rev 3).
        player_app.leave_lobby();
        player_app
            .saved_lobbies
            .update_actor_draft(
                &lobby_id,
                &player_peer_id,
                aria.id,
                "Aria Vance",
                r#"{"level":2,"hp":10,"max_hp":16,"str":14,"dex":20}"#,
                200,
            )
            .unwrap();
        let mut gm_edited = saved_ff;
        gm_edited.sheet_json =
            String::from(r#"{"level":2,"hp":4,"max_hp":16,"str":14,"dex":18}"#);
        gm_app.apply_actor_update(gm_edited);
        assert_eq!(gm_app.snapshot.as_ref().unwrap().actors[0].rev, 3);

        let draft2 = player_app
            .saved_lobbies
            .actors_for_peer(&lobby_id, &player_peer_id)
            .into_iter()
            .find(|c| c.actor_id == aria.id)
            .unwrap();
        gm_app.handle_net_event(NetEvent::RemoteSubmitActorDraft {
            peer_id: player_peer_id.clone(),
            nickname: String::from("Aria"),
            actor_id: draft2.actor_id,
            base_rev: draft2.base_rev,
            base_name: draft2.base_name.clone(),
            base_sheet_json: draft2.base_sheet_json.clone(),
            draft_name: draft2.draft_name.clone(),
            draft_sheet_json: draft2.draft_sheet_json.clone(),
        });
        assert_eq!(gm_app.pending_draft_conflicts.len(), 1);

        // GM renders conflict card headlessly, then chooses Merge (3-Way) preserving both HP=4 and DEX=20.
        gm_app.drawer_tab = DrawerTab::Characters;
        let _ = ctx.run_ui(input, |ui| {
            egui::Panel::right("gm_conflict_tab")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    gm_app.render_characters_tab(ui);
                });
        });
        gm_app.resolve_draft_conflict(aria.id, DraftResolution::MergeThreeWay);
        assert!(gm_app.pending_draft_conflicts.is_empty());
        let merged_actor = gm_app.snapshot.as_ref().unwrap().actors[0].clone();
        assert_eq!(merged_actor.rev, 4);
        let merged_val: serde_json::Value =
            serde_json::from_str(&merged_actor.sheet_json).unwrap();
        assert_eq!(merged_val["hp"], serde_json::json!(4));
        assert_eq!(merged_val["dex"], serde_json::json!(20));

        player_app.connected_lobby_id = Some(lobby_id.clone());
        player_app.is_remote_player = true;
        player_app.handle_net_event(NetEvent::ClientBroadcast(
            ServerBroadcast::ActorUpserted {
                actor: merged_actor.clone(),
            },
        ));
        let after_merge = player_app
            .saved_lobbies
            .actors_for_peer(&lobby_id, &player_peer_id)
            .into_iter()
            .find(|c| c.actor_id == aria.id)
            .unwrap();
        assert!(!after_merge.dirty);
        assert_eq!(after_merge.base_rev, 4);

        // 3. Reject case: GM edits to rev 5, player submits stale draft, GM rejects -> canonical HP kept, dirty cleared.
        let mut gm_next = merged_actor;
        gm_next.sheet_json = String::from(r#"{"level":2,"hp":1,"max_hp":16,"str":14,"dex":20}"#);
        gm_app.apply_actor_update(gm_next);
        gm_app.handle_net_event(NetEvent::RemoteSubmitActorDraft {
            peer_id: player_peer_id.clone(),
            nickname: String::from("Aria"),
            actor_id: aria.id,
            base_rev: 2,
            base_name: String::from("Aria Vance"),
            base_sheet_json: String::from(r#"{"level":2,"hp":10,"max_hp":16,"str":14,"dex":18}"#),
            draft_name: String::from("Bad Stale Draft"),
            draft_sheet_json: String::from(r#"{"level":99,"hp":99}"#),
        });
        assert_eq!(gm_app.pending_draft_conflicts.len(), 1);
        gm_app.resolve_draft_conflict(aria.id, DraftResolution::RejectDraft);
        let rejected_actor = gm_app.snapshot.as_ref().unwrap().actors[0].clone();
        assert_eq!(rejected_actor.rev, 6);
        assert_eq!(rejected_actor.name, "Aria Vance");
        let rejected_val: serde_json::Value =
            serde_json::from_str(&rejected_actor.sheet_json).unwrap();
        assert_eq!(rejected_val["hp"], serde_json::json!(1));
        assert_eq!(rejected_val["level"], serde_json::json!(2));

        player_app.handle_net_event(NetEvent::ClientBroadcast(
            ServerBroadcast::ActorUpserted {
                actor: rejected_actor,
            },
        ));
        let final_cached = player_app
            .saved_lobbies
            .actors_for_peer(&lobby_id, &player_peer_id)
            .into_iter()
            .find(|c| c.actor_id == aria.id)
            .unwrap();
        assert!(!final_cached.dirty);
        assert_eq!(final_cached.base_rev, 6);

        drop(player_app);
        drop(gm_app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn async_campaign_and_map_loading_cancels_and_ignores_stale_generations() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_async_load_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path_a = dir.join("campaign_a.sqlite");
        let path_b = dir.join("campaign_b.sqlite");

        let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([40, 110, 190, 255]));
        let mut png_bytes = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();

        let store_a = CampaignStore::create(&path_a, "Alpha Keep", "dnd5e").unwrap();
        let prepared = atelier_core::assets::prepare_map_image(&png_bytes).unwrap();
        let map_hash = store_a.store_asset(&prepared).unwrap();
        let mut snap_a = store_a.load_snapshot().unwrap();
        snap_a.scenes[0].map_asset_hash = Some(map_hash.clone());
        store_a.update_scene(&snap_a.scenes[0]).unwrap();
        drop(store_a);

        let store_b = CampaignStore::create(&path_b, "Beta Bastion", "cortex").unwrap();
        drop(store_b);

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        // 1. Opening a campaign starts asynchronously and can be cancelled cleanly.
        let mut app = AtelierApp::default();
        app.select_launcher_role(LauncherRole::Gm);
        app.open_campaign_at(&path_a);
        assert!(app.is_loading_campaign());
        assert!(app.snapshot.is_none());

        // Role switch stays locked while loading and Launcher renders cleanly.
        app.clear_launcher_role();
        assert_eq!(app.launcher_role, Some(LauncherRole::Gm));
        let _ = ctx.run_ui(input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| app.render_launcher(ui));
        });

        app.cancel_campaign_load();
        assert!(!app.is_loading_campaign());
        assert!(app.snapshot.is_none());
        assert_eq!(app.status_message, "Campaign load cancelled.");

        // 2. Stale load results from an older generation are ignored after a newer request starts.
        app.open_campaign_at(&path_a);
        app.open_campaign_at(&path_b);
        let stale_store = CampaignStore::open(&path_a).unwrap();
        let stale_snap = stale_store.load_snapshot().unwrap();
        app.apply_campaign_load_message(CampaignLoadMessage {
            gen: app.campaign_load_gen - 1,
            path: path_a.clone(),
            outcome: Ok(LoadedCampaignBundle {
                store: stale_store,
                snapshot: stale_snap,
            }),
        });
        assert!(app.snapshot.is_none());

        app.wait_for_campaign_load();
        assert_eq!(
            app.snapshot.as_ref().unwrap().metadata.name,
            "Beta Bastion"
        );

        // 3. Reopening Campaign A enters the workspace immediately while the active battlemap decodes asynchronously.
        app.close_campaign();
        app.open_campaign_at(&path_a);
        app.wait_for_campaign_load();
        assert!(!app.is_loading_campaign());
        assert_eq!(app.snapshot.as_ref().unwrap().metadata.name, "Alpha Keep");
        assert!(app.canvas.map_texture.is_none());

        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        assert!(app.is_decoding_map_texture());

        for _ in 0..50 {
            if !app.is_decoding_map_texture() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        }
        assert!(!app.is_decoding_map_texture());
        assert_eq!(
            app.canvas.map_texture.as_ref().map(|t| t.hash.as_str()),
            Some(map_hash.as_str())
        );
        assert!(app.canvas.map_thumbnails.contains_key(&map_hash));

        // 4. Direct background map decode path handles cached texture invalidation cleanly (without blocking UI).
        app.canvas.map_texture = None;
        app.failed_map_hash = None;
        let _ = ctx.run_ui(input.clone(), |ui| app.sync_active_map_texture(ui.ctx()));
        for _ in 0..50 {
            if !app.is_decoding_map_texture() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            let _ = ctx.run_ui(input.clone(), |ui| app.sync_active_map_texture(ui.ctx()));
        }
        assert!(!app.is_decoding_map_texture());
        assert_eq!(
            app.canvas.map_texture.as_ref().map(|t| t.hash.as_str()),
            Some(map_hash.as_str())
        );

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn campaign_maps_popup_adds_previews_switches_and_deletes_world_and_zone_maps() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_world_zone_maps_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("maps.sqlite");

        // Build oversized (320x200) and rectangular (240x120) sample PNGs so thumbnail compression <= 160px is verified.
        let world_img = image::RgbaImage::from_pixel(320, 200, image::Rgba([34, 139, 94, 255]));
        let mut world_bytes = Vec::new();
        world_img
            .write_to(&mut std::io::Cursor::new(&mut world_bytes), image::ImageFormat::Png)
            .unwrap();
        let world_file = dir.join("northern_realm.png");
        fs::write(&world_file, &world_bytes).unwrap();

        let zone_img = image::RgbaImage::from_pixel(240, 120, image::Rgba([160, 70, 50, 255]));
        let mut zone_bytes = Vec::new();
        zone_img
            .write_to(&mut std::io::Cursor::new(&mut zone_bytes), image::ImageFormat::Png)
            .unwrap();
        let zone_file = dir.join("forest_ambush.png");
        fs::write(&zone_file, &zone_bytes).unwrap();

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        let mut app = AtelierApp {
            campaign_name_input: String::from("World & Zone Test"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: db_path.display().to_string(),
            ..Default::default()
        };
        app.create_campaign();
        assert_eq!(app.snapshot.as_ref().unwrap().scenes.len(), 1);

        // Simulate native OS file explorer picking world_file cleanly populating path and name inputs.
        app.new_map_name_input.clear();
        app.apply_picked_map_path(world_file.clone());
        assert_eq!(app.map_path_input, world_file.display().to_string());
        assert_eq!(app.new_map_name_input, "northern_realm");

        // Add a gridless World Map and a gridded Zone Map, then delete originals to prove local cloning persists.
        app.new_map_kind_input = MapKind::World;
        app.new_map_name_input = String::from("Overworld Atlas");
        app.add_map_from_path(&world_file, MapKind::World);
        app.wait_for_map_import();
        let world_id = app.snapshot.as_ref().unwrap().active_scene().unwrap().id;
        let world_hash = app
            .snapshot
            .as_ref()
            .unwrap()
            .active_scene()
            .unwrap()
            .map_asset_hash
            .clone()
            .unwrap();
        assert_eq!(
            app.snapshot.as_ref().unwrap().active_scene().unwrap().map_kind,
            MapKind::World
        );
        assert_eq!(
            app.snapshot.as_ref().unwrap().active_scene().unwrap().grid_kind,
            GridKind::None
        );

        app.new_map_kind_input = MapKind::Zone;
        app.new_map_name_input = String::from("Ambush Clearing");
        app.add_map_from_path(&zone_file, MapKind::Zone);
        app.wait_for_map_import();
        let zone_id = app.snapshot.as_ref().unwrap().active_scene().unwrap().id;
        let zone_hash = app
            .snapshot
            .as_ref()
            .unwrap()
            .active_scene()
            .unwrap()
            .map_asset_hash
            .clone()
            .unwrap();
        assert_eq!(
            app.snapshot.as_ref().unwrap().active_scene().unwrap().map_kind,
            MapKind::Zone
        );
        assert_eq!(
            app.snapshot.as_ref().unwrap().active_scene().unwrap().grid_kind,
            GridKind::Square
        );

        let world_clone = app
            .store
            .as_ref()
            .unwrap()
            .cloned_map_path(&world_hash, "image/png");
        let zone_clone = app
            .store
            .as_ref()
            .unwrap()
            .cloned_map_path(&zone_hash, "image/png");
        assert!(world_clone.exists());
        assert!(zone_clone.exists());

        // Delete original source files from disk to verify cloned maps stay intact.
        fs::remove_file(&world_file).unwrap();
        fs::remove_file(&zone_file).unwrap();
        assert!(!world_file.exists());
        assert!(!zone_file.exists());
        assert!(world_clone.exists());
        assert!(zone_clone.exists());

        // Spawn a token only on the Zone Map.
        app.new_token_label = String::from("Goblin");
        app.spawn_token();
        assert_eq!(
            app.snapshot
                .as_ref()
                .unwrap()
                .tokens
                .iter()
                .filter(|t| t.scene_id == zone_id)
                .count(),
            1
        );
        assert_eq!(
            app.snapshot
                .as_ref()
                .unwrap()
                .tokens
                .iter()
                .filter(|t| t.scene_id == world_id)
                .count(),
            0
        );

        // Very long active map name shortens cleanly while aligning with the map type ('Zone Map') inside the 310px drawer bounds.
        let long_map_name =
            "Very Long Ancient Highlands Fortress Courtyard Tactical Encounter Map Name";
        let expected_short = shorten_map_name(long_map_name, 16);
        app.rename_scene(zone_id, long_map_name);
        app.select_active_scene(zone_id);
        app.drawer_open = true;
        app.drawer_tab = DrawerTab::Play;
        app.maps_popup_open = false;
        let long_out = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let mut short_name_rect: Option<egui::Rect> = None;
        let mut type_label_rect: Option<egui::Rect> = None;
        for clipped in &long_out.shapes {
            if let egui::epaint::Shape::Text(text) = &clipped.shape {
                let s = text.galley.text();
                let rect = text.visual_bounding_rect();
                if s == expected_short {
                    assert!(
                        rect.left() >= 960.0 && rect.right() <= 1280.0,
                        "Map name escaped panel bounds: {rect:?}"
                    );
                    short_name_rect = Some(rect);
                } else if s == "· Zone Map" {
                    assert!(
                        rect.left() >= 960.0 && rect.right() <= 1280.0,
                        "Map type label escaped panel bounds: {rect:?}"
                    );
                    type_label_rect = Some(rect);
                }
            }
        }
        let name_rect = short_name_rect.expect("expected shortened map name label");
        let type_rect = type_label_rect.expect("expected '· Zone Map' type label");
        assert!(
            (name_rect.center().y - type_rect.center().y).abs() < 0.5,
            "Map name ({name_rect:?}) and map type ({type_rect:?}) vertically misaligned"
        );

        // Render Play tab + Maps popup headlessly and verify full-screen backdrop overlay & compressed thumbnails <= 160x160.
        app.maps_popup_open = true;
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let overlay_rect = ctx
            .memory(|m| m.area_rect(egui::Id::new("campaign_maps_modal_overlay")))
            .expect("full-screen maps overlay rect");
        assert_eq!(overlay_rect.size(), egui::vec2(1280.0, 800.0));
        let world_thumb = app.canvas.map_thumbnails.get(&world_hash).unwrap();
        assert!(world_thumb.size[0] <= canvas::MAP_THUMBNAIL_MAX_DIMENSION);
        assert!(world_thumb.size[1] <= canvas::MAP_THUMBNAIL_MAX_DIMENSION);
        let zone_thumb = app.canvas.map_thumbnails.get(&zone_hash).unwrap();
        assert!(zone_thumb.size[0] <= canvas::MAP_THUMBNAIL_MAX_DIMENSION);
        assert!(zone_thumb.size[1] <= canvas::MAP_THUMBNAIL_MAX_DIMENSION);

        // Switch display to World Map, rename it, delete the initial Default Scene, and verify reopen restores state.
        let default_id = app.snapshot.as_ref().unwrap().scenes[0].id;
        app.select_active_scene(world_id);
        assert_eq!(app.canvas.selected_token_id, None);
        app.rename_scene(world_id, "Northern Continent");
        app.delete_scene(default_id);
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        for _ in 0..50 {
            if !app.is_decoding_map_texture() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        }
        assert!(!app.is_decoding_map_texture());
        assert_eq!(
            app.canvas.map_texture.as_ref().map(|t| t.hash.as_str()),
            Some(world_hash.as_str())
        );

        app.close_campaign();
        app.open_campaign_at(&db_path);
        app.wait_for_campaign_load();
        let reopened_snap = app.snapshot.as_ref().unwrap();
        assert_eq!(reopened_snap.scenes.len(), 2);
        assert_eq!(reopened_snap.active_scene_id, Some(world_id));
        assert_eq!(
            reopened_snap.active_scene().unwrap().name,
            "Northern Continent"
        );
        assert_eq!(reopened_snap.tokens.len(), 1);
        assert_eq!(reopened_snap.tokens[0].scene_id, zone_id);

        // On reopen, active battlemap and non-active thumbnails decode asynchronously and upload on render_ui.
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        for _ in 0..50 {
            if !app.is_decoding_map_texture() && !app.is_decoding_map_thumbnails() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        }
        assert!(!app.is_decoding_map_texture());
        assert!(!app.is_decoding_map_thumbnails());
        assert_eq!(
            app.canvas.map_texture.as_ref().map(|t| t.hash.as_str()),
            Some(world_hash.as_str())
        );
        assert!(app.canvas.map_thumbnails.contains_key(&world_hash));
        assert!(app.canvas.map_thumbnails.contains_key(&zone_hash));

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restores_map_camera_positions_on_reopen_and_scales_world_tokens_smaller() {
        let dir = std::env::temp_dir().join(format!("atelier_cam_scale_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("campaign.sqlite");

        let mut app = AtelierApp {
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_name_input: String::from("Atlas"),
            campaign_path_input: db_path.display().to_string(),
            ..Default::default()
        };
        app.create_campaign();

        let img = image::RgbaImage::from_pixel(128, 128, image::Rgba([40, 120, 90, 255]));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        app.add_map_bytes(&png, "world.png", MapKind::World, Some("World Atlas"));
        app.wait_for_map_import();
        let world_id = app.snapshot.as_ref().unwrap().active_scene_id.unwrap();
        app.add_map_bytes(&png, "arena.png", MapKind::Zone, Some("Stone Keep"));
        app.wait_for_map_import();
        let zone_id = app.snapshot.as_ref().unwrap().active_scene_id.unwrap();

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let make_input = |time: f64| egui::RawInput {
            time: Some(time),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        // Pan and zoom the Zone map, then switch back to the World map (which should stay centered).
        app.canvas.camera.center = egui::vec2(95.0, 260.0);
        app.canvas.camera.zoom = 0.55;
        let _ = ctx.run_ui(make_input(1.0), |ui| app.render_ui(ui));
        app.select_active_scene(world_id);
        assert!((app.canvas.camera.zoom - 1.0).abs() < 1e-4);

        // Pan and zoom the World map and place a 0.05-scale marker token on it.
        app.canvas.camera.center = egui::vec2(420.0, 180.0);
        app.canvas.camera.zoom = 2.1;
        let _ = ctx.run_ui(make_input(2.0), |ui| app.render_ui(ui));
        let _ = ctx.run_ui(make_input(2.5), |ui| app.render_ui(ui));
        app.new_token_label = String::from("Port");
        app.spawn_token();
        let token_id = app.snapshot.as_ref().unwrap().tokens[0].id;
        app.snapshot.as_mut().unwrap().tokens[0].size = 0.05;
        let updated_token = app.snapshot.as_ref().unwrap().tokens[0].clone();
        app.store.as_ref().unwrap().update_token(&updated_token).unwrap();

        // Reopen campaign: active World map restores saved pan/zoom AND 0.05 token scale.
        app.close_campaign();
        app.open_campaign_at(&db_path);
        app.wait_for_campaign_load();
        assert_eq!(app.snapshot.as_ref().unwrap().active_scene_id, Some(world_id));
        assert!((app.canvas.camera.center.x - 420.0).abs() < 1e-3);
        assert!((app.canvas.camera.center.y - 180.0).abs() < 1e-3);
        assert!((app.canvas.camera.zoom - 2.1).abs() < 1e-3);
        let reopened_token = app
            .snapshot
            .as_ref()
            .unwrap()
            .tokens
            .iter()
            .find(|t| t.id == token_id)
            .unwrap();
        assert!((reopened_token.size - 0.05).abs() < 1e-6);

        // Switching to the Zone map restores its saved pan/zoom too.
        app.select_active_scene(zone_id);
        assert!((app.canvas.camera.center.x - 95.0).abs() < 1e-3);
        assert!((app.canvas.camera.center.y - 260.0).abs() < 1e-3);
        assert!((app.canvas.camera.zoom - 0.55).abs() < 1e-3);

        // Switching back and resetting View persists the reset camera across reopen.
        app.select_active_scene(world_id);
        let _ = ctx.run_ui(make_input(3.0), |ui| app.render_ui(ui));
        let map_size = app.canvas.map_texture.as_ref().map(|m| m.size);
        app.canvas.camera.reset(map_size);
        app.camera_dirty_since = Some(0.0);
        app.flush_active_scene_camera();
        let expected_center = app.canvas.camera.center;

        app.close_campaign();
        app.open_campaign_at(&db_path);
        app.wait_for_campaign_load();
        assert!((app.canvas.camera.center.x - expected_center.x).abs() < 1e-3);
        assert!((app.canvas.camera.center.y - expected_center.y).abs() < 1e-3);
        assert!((app.canvas.camera.zoom - 1.0).abs() < 1e-3);

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gm_launcher_renders_dnd5e_edition_presets_validates_and_creates_2024_campaign() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_dnd5e_editions_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let mut app = AtelierApp {
            launcher_role: Some(LauncherRole::Gm),
            campaign_name_input: String::from("Phandalin 2024"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            new_actor_name: String::from("Kaelen"),
            ..Default::default()
        };

        // Invalid empty edition selection refuses creation and surfaces validation error cleanly.
        app.campaign_pack_selection.insert(String::from("edition"), Vec::new());
        app.create_campaign();
        assert!(app.snapshot.is_none());
        assert!(!path.exists());

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 720.0),
            )),
            ..Default::default()
        };

        // Reset to empty selection so render_gm_launcher auto-initializes default preset ("D&D 5e (2014)").
        app.campaign_pack_selection.clear();
        let launcher_out = ctx.run_ui(input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                app.render_gm_launcher(ui);
            });
        });
        let launcher_texts: Vec<String> = launcher_out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        assert!(launcher_texts.iter().any(|t| t == "D&D 5e"));
        assert!(launcher_texts.iter().any(|t| t == "System Modules"));
        let mut flat_shapes: Vec<&egui::epaint::Shape> = launcher_out
            .shapes
            .iter()
            .map(|c| &c.shape)
            .collect();
        let mut create_text_rect: Option<egui::Rect> = None;
        let mut brass_rects: Vec<egui::Rect> = Vec::new();
        while let Some(shape) = flat_shapes.pop() {
            match shape {
                egui::epaint::Shape::Vec(inner) => {
                    flat_shapes.extend(inner.iter());
                }
                egui::epaint::Shape::Text(t) if t.galley.text().contains("Create Campaign") => {
                    create_text_rect = Some(t.galley.rect.translate(t.pos.to_vec2()));
                }
                egui::epaint::Shape::Rect(r) if r.fill == theme::ACCENT_BRASS => {
                    brass_rects.push(r.rect);
                }
                _ => {}
            }
        }
        let text_rect = create_text_rect.expect("Create Campaign text rect");
        let btn_rect = brass_rects
            .into_iter()
            .find(|r| r.contains(text_rect.center()))
            .expect("enclosing Create Campaign button rect");
        assert!(
            (text_rect.center().x - btn_rect.center().x).abs() < 2.0,
            "expected centered Create Campaign label: text={text_rect:?} btn={btn_rect:?}"
        );
        assert_eq!(
            app.campaign_pack_selection.get("edition"),
            Some(&vec![String::from("2014")])
        );

        let setup = builtin_pack_setup("dnd5e").unwrap().expect("dnd5e setup");
        assert!(setup.presets.is_empty());
        let setup_out = ctx.run_ui(input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                render_pack_setup_ui(ui, &setup, &mut app.campaign_pack_selection);
            });
        });
        let setup_texts: Vec<String> = setup_out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        assert!(!setup_texts.iter().any(|t| t == "Presets"));
        assert!(setup_texts.iter().any(|t| t == "Rules Edition"));
        assert!(setup_texts.iter().any(|t| t == "D&D 5e (2014)"));

        // Selecting D&D 5.5e (2024) option persists edition = "2024" and compiles 2024 fields.
        app.campaign_pack_selection =
            HashMap::from([(String::from("edition"), vec![String::from("2024")])]);
        let setup_2024_out = ctx.run_ui(input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| {
                render_pack_setup_ui(ui, &setup, &mut app.campaign_pack_selection);
            });
        });
        let setup_2024_texts: Vec<String> = setup_2024_out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        assert!(!setup_2024_texts.iter().any(|t| t == "Presets"));
        assert!(setup_2024_texts.iter().any(|t| t == "D&D 5.5e (2024)"));
        app.create_campaign();
        assert_eq!(
            app.active_pack
                .as_ref()
                .and_then(|p| p.manifest.config.get("edition"))
                .and_then(|v| v.as_str()),
            Some("2024")
        );

        app.create_actor();
        let actor = &app.snapshot.as_ref().unwrap().actors[0];
        let pack = app.active_pack.as_ref().unwrap();
        let sheet = pack.parse_sheet(&actor.sheet_json);
        assert!(sheet.contains_key("species"));
        assert!(sheet.contains_key("heroic_inspiration"));
        let derived = pack.evaluate_derived_values(&sheet).unwrap();
        assert_eq!(
            derived.get("edition_label"),
            Some(&DerivedValue::Text(String::from("D&D 5.5e (2024)")))
        );

        app.drawer_open = true;
        app.drawer_tab = DrawerTab::Characters;
        let drawer_out = ctx.run_ui(input, |ui| app.render_ui(ui));
        let mut drawer_texts = Vec::new();
        let mut stack: Vec<&egui::epaint::Shape> =
            drawer_out.shapes.iter().map(|c| &c.shape).collect();
        while let Some(shape) = stack.pop() {
            match shape {
                egui::epaint::Shape::Vec(inner) => stack.extend(inner.iter()),
                egui::epaint::Shape::Text(t) => drawer_texts.push(t.galley.text().to_string()),
                _ => {}
            }
        }
        assert!(drawer_texts.iter().any(|t| t == "(D&D 5.5e)"));
        assert!(!drawer_texts.iter().any(|t| t == "(D&D 5e)"));

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn dnd5e_sheet_groups_rows_and_toggles_six_death_save_pips_within_drawer_bounds() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_dnd5e_compact_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let mut app = AtelierApp {
            campaign_name_input: String::from("Compact Sheet Test"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            new_actor_name: String::from("Seren"),
            ..Default::default()
        };
        app.create_campaign();
        app.create_actor();

        {
            let mut actor = app.snapshot.as_ref().unwrap().actors[0].clone();
            let mut sheet = app
                .active_pack
                .as_ref()
                .unwrap()
                .parse_sheet(&actor.sheet_json);
            sheet.insert(String::from("death_save_successes"), serde_json::Value::from(2));
            sheet.insert(String::from("death_save_failures"), serde_json::Value::from(1));
            sheet.insert(String::from("hp"), serde_json::Value::from(5));
            sheet.insert(String::from("max_hp"), serde_json::Value::from(10));
            actor.sheet_json = serde_json::to_string(&sheet).unwrap();
            app.apply_actor_update(actor);
        }

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        let pack = app.active_pack.as_ref().unwrap();
        let mut sheet = pack.parse_sheet(&actor.sheet_json);
        let mut changed = false;

        let make_input = |events: Vec<egui::Event>, height: f32| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(310.0, height),
            )),
            events,
            ..Default::default()
        };

        // 1. Render open default sections (Vitals & Abilities) via render_pack_sections and verify 6 death save pips on one line.
        let out = ctx.run_ui(make_input(Vec::new(), 900.0), |ui| {
            egui::Panel::right("compact_sheet_test")
                .exact_size(310.0)
                .show_inside(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        render_pack_sections(
                            ui,
                            "chars",
                            actor.id,
                            pack,
                            &mut sheet,
                            true,
                            &mut changed,
                            &mut None,
                        );
                    });
                });
        });

        let mut filled_rects = Vec::new();
        let mut empty_rects = Vec::new();
        let mut all_pips: Vec<(egui::Rect, bool)> = Vec::new();
        let mut vitals_labels = Vec::new();
        for clipped in &out.shapes {
            if let egui::epaint::Shape::Text(text) = &clipped.shape {
                let s = text.galley.text();
                if s.is_empty() {
                    continue;
                }
                let rect = text.visual_bounding_rect();
                assert!(
                    rect.left() >= -1.0 && rect.right() <= 311.0,
                    "Compact sheet label '{s}' overflowed 310px drawer: {rect:?}"
                );
                vitals_labels.push(s.to_string());
                if s == "●" {
                    filled_rects.push(rect);
                    all_pips.push((rect, true));
                } else if s == "○" {
                    empty_rects.push(rect);
                    all_pips.push((rect, false));
                }
            }
        }
        assert!(vitals_labels.iter().any(|s| s == "Death Saves"));
        assert!(!vitals_labels.iter().any(|s| s == "Death Saves +"));
        assert!(vitals_labels.iter().any(|s| s == icons::SHIELD));
        assert!(!vitals_labels.iter().any(|s| s == "Shld"));
        assert!(!vitals_labels.iter().any(|s| s == "Eff"));
        assert!(vitals_labels.iter().any(|s| s == "Surprised"));
        assert!(vitals_labels.iter().any(|s| s == "Status"));
        assert_eq!(filled_rects.len() + empty_rects.len(), 6);
        assert_eq!(filled_rects.len(), 3); // 2 successes + 1 failure
        assert_eq!(empty_rects.len(), 3);
        let first_y = filled_rects[0].center().y;
        assert!(
            filled_rects
                .iter()
                .chain(empty_rects.iter())
                .all(|r| (r.center().y - first_y).abs() < 2.0),
            "all 6 death save pips should sit on one single line"
        );

        // Passes fill center-outward to the left, failures center-outward to the right: [○, ●, ●, ●, ○, ○].
        all_pips.sort_by(|a, b| a.0.center().x.total_cmp(&b.0.center().x));
        let pip_pattern: Vec<bool> = all_pips.iter().map(|p| p.1).collect();
        assert_eq!(pip_pattern, vec![false, true, true, true, false, false]);

        let mut flat_shapes: Vec<&egui::epaint::Shape> =
            out.shapes.iter().map(|c| &c.shape).collect();
        let mut center_sep_found = false;
        while let Some(shape) = flat_shapes.pop() {
            match shape {
                egui::epaint::Shape::Vec(inner) => flat_shapes.extend(inner.iter()),
                egui::epaint::Shape::LineSegment { points, .. } => {
                    let vertical = (points[0].x - points[1].x).abs() < 1.0
                        && (points[1].y - points[0].y).abs() >= 8.0;
                    let between_groups =
                        points[0].x > all_pips[2].0.right() && points[0].x < all_pips[3].0.left();
                    let y_mid = (points[0].y + points[1].y) * 0.5;
                    if vertical && between_groups && (y_mid - first_y).abs() < 4.0 {
                        center_sep_found = true;
                    }
                }
                _ => {}
            }
        }
        assert!(
            center_sep_found,
            "expected vertical separator between success and failure death save pips"
        );

        // Leftmost empty pip is the 3rd success pip (outer left).
        let click_pos = all_pips[0].0.center();
        let _ = ctx.run_ui(
            make_input(
                vec![
                    egui::Event::PointerMoved(click_pos),
                    egui::Event::PointerButton {
                        pos: click_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: click_pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                900.0,
            ),
            |ui| {
                egui::Panel::right("compact_sheet_test")
                    .exact_size(310.0)
                    .show_inside(ui, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            render_pack_sections(
                                ui,
                                "chars",
                                actor.id,
                                pack,
                                &mut sheet,
                                true,
                                &mut changed,
                                &mut None,
                            );
                        });
                    });
            },
        );
        assert!(changed);
        assert_eq!(
            sheet.get("death_save_successes").and_then(|v| v.as_i64()),
            Some(3)
        );
        actor.sheet_json = serde_json::to_string(&sheet).unwrap();

        // 2. Render every grouped row across all sections (including Skills, Combat, Spellcasting, 2014 & 2024 Identity) within 310px bounds.
        let selection_2024 =
            HashMap::from([(String::from("edition"), vec![String::from("2024")])]);
        let (pack_2024, _, _) =
            atelier_core::system_pack::assemble_pack("dnd5e", &selection_2024).unwrap();
        for check_pack in [pack, &pack_2024] {
            let mut s = check_pack.default_sheet();
            s.insert(String::from("exhaustion"), serde_json::Value::from(2));
            s.insert(String::from("hp"), serde_json::Value::from(4));
            s.insert(
                String::from("weapon_mastery_primary"),
                serde_json::Value::from("topple"),
            );
            let derived = check_pack.evaluate_derived_values(&s).unwrap();
            let mut c = false;
            let all_out = ctx.run_ui(make_input(Vec::new(), 2400.0), |ui| {
                egui::Panel::right("compact_all_rows_test")
                    .exact_size(310.0)
                    .show_inside(ui, |ui| {
                        for section in &check_pack.manifest.sections {
                            theme::show_full_width_subcard(ui, |ui| {
                                render_section_fields(
                                    ui,
                                    "all_rows",
                                    actor.id,
                                    &section.fields,
                                    &derived,
                                    &mut s,
                                    true,
                                    &mut c,
                                    &mut None,
                                );
                            });
                        }
                    });
            });
            let texts: Vec<String> = all_out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) if !t.galley.text().is_empty() => {
                        let rect = t.visual_bounding_rect();
                        assert!(
                            rect.left() >= -1.0 && rect.right() <= 311.0,
                            "Row text '{}' overflowed 310px drawer: {rect:?}",
                            t.galley.text()
                        );
                        Some(t.galley.text().to_string())
                    }
                    _ => None,
                })
                .collect();
            assert!(texts.iter().any(|t| t == "Prof"));
            assert!(texts.iter().any(|t| t == "Exp"));
            assert!(texts.iter().any(|t| t == "Melee"));
            assert!(texts.iter().any(|t| t == "Spell"));
        }

        // 3. Expanded 500px panel centers rows horizontally AND aligns matching columns and section blocks across all sections.
        let derived_wide = pack.evaluate_derived_values(&sheet).unwrap();
        let wide_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(500.0, 2400.0),
            )),
            ..Default::default()
        };
        let wide_out = ctx.run_ui(wide_input, |ui| {
            egui::Panel::right("wide_sheet_test")
                .exact_size(500.0)
                .show_inside(ui, |ui| {
                    for sec in &pack.manifest.sections {
                        theme::show_full_width_subcard(ui, |ui| {
                            egui::CollapsingHeader::new(theme::section_title(&sec.label))
                                .id_salt(("wide_align", &sec.id))
                                .default_open(true)
                                .show(ui, |ui| {
                                    render_section_fields(
                                        ui,
                                        "wide_align",
                                        actor.id,
                                        &sec.fields,
                                        &derived_wide,
                                        &mut sheet,
                                        true,
                                        &mut changed,
                                        &mut None,
                                    );
                                });
                        });
                    }
                });
        });
        let text_rects: Vec<(String, egui::Rect)> = wide_out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if !t.galley.text().is_empty() => {
                    Some((t.galley.text().to_string(), t.visual_bounding_rect()))
                }
                _ => None,
            })
            .collect();
        let find_first = |label: &str| {
            text_rects
                .iter()
                .find(|(t, _)| t == label)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("missing label '{label}'"))
        };
        let assert_same_col = |section_name: &str, labels: &[&str]| {
            let rects: Vec<(&str, egui::Rect)> =
                labels.iter().map(|&l| (l, find_first(l))).collect();
            let base_x = rects[0].1.left();
            assert!(
                base_x > 80.0,
                "Expected {section_name} labels centered in 500px panel: {rects:?}"
            );
            for (l, r) in &rects[1..] {
                assert!(
                    (r.left() - base_x).abs() <= 1.5,
                    "Expected {section_name} label '{l}' to align with '{}': {rects:?}",
                    rects[0].0
                );
            }
        };

        assert_same_col(
            "Vitals",
            &[
                "Level",
                "AC",
                "HP",
                "Speed",
                "Init",
                "Surprised",
                "Hit Dice",
                "Death Saves",
                "Exhaustion",
                "Status",
            ],
        );
        assert_same_col("Abilities + Jack of All Trades", &["STR", "DEX", "CON", "Jack of All Trades"]);
        assert_same_col("Saving Throws", &["Saves Misc Bonus"]);
        assert_same_col("Combat", &["Melee", "Melee Dmg", "Ranged", "Ranged Dmg"]);
        assert_same_col("Spellcasting", &["Spell", "Concentrating"]);
        assert_same_col(
            "Identity",
            &["Class", "Bg", "Inspiration", "Feats & Features"],
        );

        let str_rect = find_first("STR");
        let dex_rect = find_first("DEX");
        let con_rect = find_first("CON");
        let int_rect = find_first("INT");
        let wis_rect = find_first("WIS");
        let cha_rect = find_first("CHA");
        assert!(
            str_rect.top() < dex_rect.top() && dex_rect.top() < con_rect.top(),
            "Column 1 abilities must order STR -> DEX -> CON: {str_rect:?}, {dex_rect:?}, {con_rect:?}"
        );
        assert!(
            int_rect.top() < wis_rect.top() && wis_rect.top() < cha_rect.top(),
            "Column 2 abilities must order INT -> WIS -> CHA: {int_rect:?}, {wis_rect:?}, {cha_rect:?}"
        );
        assert!(
            (int_rect.left() - wis_rect.left()).abs() <= 1.5
                && (int_rect.left() - cha_rect.left()).abs() <= 1.5,
            "Right ability labels must align vertically: {int_rect:?}, {wis_rect:?}, {cha_rect:?}"
        );

        // Mixed 1-digit and 2-digit scores (6..30, mods -2..+10) must stay identically aligned.
        if let Some(abil_sec) = pack.manifest.sections.iter().find(|s| s.id == "abilities") {
            let mut mixed_sheet = pack.default_sheet();
            for (k, v) in [("str", 6), ("dex", 18), ("con", 9), ("int", 8), ("wis", 20), ("cha", 30)] {
                mixed_sheet.insert(String::from(k), serde_json::Value::from(v));
            }
            let mixed_derived = pack.evaluate_derived_values(&mixed_sheet).unwrap();
            let mixed_input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360.0, 400.0),
                )),
                ..Default::default()
            };
            let mut mixed_changed = false;
            let _ = ctx.run_ui(mixed_input.clone(), |ui| {
                egui::Panel::right("mixed_abil_warmup")
                    .exact_size(340.0)
                    .show_inside(ui, |ui| {
                        render_section_fields(
                            ui,
                            "mixed_abil",
                            1,
                            &abil_sec.fields,
                            &mixed_derived,
                            &mut mixed_sheet,
                            true,
                            &mut mixed_changed,
                            &mut None,
                        );
                    });
            });
            let mixed_out = ctx.run_ui(mixed_input, |ui| {
                egui::Panel::right("mixed_abil_warmup")
                    .exact_size(340.0)
                    .show_inside(ui, |ui| {
                        render_section_fields(
                            ui,
                            "mixed_abil",
                            1,
                            &abil_sec.fields,
                            &mixed_derived,
                            &mut mixed_sheet,
                            true,
                            &mut mixed_changed,
                            &mut None,
                        );
                    });
            });
            let mixed_rects = collect_shape_text_rects(&mixed_out.shapes);
            let mfind = |lbl: &str| {
                mixed_rects
                    .iter()
                    .find(|(t, _)| t == lbl)
                    .map(|(_, r)| *r)
                    .unwrap_or_else(|| panic!("missing mixed ability '{lbl}' in {mixed_rects:?}"))
            };
            let m_str = mfind("STR");
            let m_dex = mfind("DEX");
            let m_con = mfind("CON");
            let m_int = mfind("INT");
            let m_wis = mfind("WIS");
            let m_cha = mfind("CHA");
            assert!(
                (m_str.left() - m_dex.left()).abs() <= 1.5
                    && (m_str.left() - m_con.left()).abs() <= 1.5,
                "Column 1 labels drifted with mixed digits: {m_str:?}, {m_dex:?}, {m_con:?}"
            );
            assert!(
                (m_int.left() - m_wis.left()).abs() <= 1.5
                    && (m_int.left() - m_cha.left()).abs() <= 1.5,
                "Column 2 labels drifted with mixed digits: {m_int:?}, {m_wis:?}, {m_cha:?}"
            );
            let mfind_mod_on_row = |lbl: &str, row_rect: egui::Rect| {
                mixed_rects
                    .iter()
                    .find(|(t, r)| {
                        t == lbl
                            && (r.center().y - row_rect.center().y).abs() < 4.0
                            && r.left() > row_rect.right()
                    })
                    .map(|(_, r)| *r)
                    .unwrap_or_else(|| {
                        panic!("missing mixed modifier '{lbl}' for {row_rect:?} in {mixed_rects:?}")
                    })
            };
            let mod_str = mfind_mod_on_row("(-2)", m_str);
            let mod_dex = mfind_mod_on_row("(+4)", m_dex);
            let mod_con = mfind_mod_on_row("(-1)", m_con);
            assert!(
                (mod_str.left() - mod_dex.left()).abs() <= 1.5
                    && (mod_str.left() - mod_con.left()).abs() <= 1.5,
                "Column 1 modifier slots drifted between 1-digit and 2-digit values: {mod_str:?}, {mod_dex:?}, {mod_con:?}"
            );
            let mod_int = mfind_mod_on_row("(-1)", m_int);
            let mod_wis = mfind_mod_on_row("(+5)", m_wis);
            let mod_cha = mfind_mod_on_row("(+10)", m_cha);
            assert!(
                (mod_int.left() - mod_wis.left()).abs() <= 1.5
                    && (mod_int.left() - mod_cha.left()).abs() <= 1.5,
                "Column 2 modifier slots drifted between 1-digit and 2-digit values: {mod_int:?}, {mod_wis:?}, {mod_cha:?}"
            );
        }
        let str_mod_rect = text_rects
            .iter()
            .find_map(|(t, r)| {
                if t == "(+0)"
                    && (r.center().y - str_rect.center().y).abs() < 4.0
                    && r.left() > str_rect.right()
                {
                    Some(*r)
                } else {
                    None
                }
            })
            .expect("STR (+0) modifier");
        assert!(
            str_mod_rect.left() - str_rect.right() < 80.0,
            "Expected STR and (+0) adjacent: {str_rect:?} vs {str_mod_rect:?}"
        );

        let exp_xs: Vec<f32> = text_rects
            .iter()
            .filter(|(t, _)| t == "Exp")
            .map(|(_, r)| r.left())
            .collect();
        assert_eq!(exp_xs.len(), 18);
        assert!(
            exp_xs.iter().all(|x| (*x - exp_xs[0]).abs() < 1.0),
            "All 18 Exp labels in Skills must align vertically: {exp_xs:?}"
        );
        let acro_rect = find_first("Acrobatics (DEX)");
        let animal_rect = find_first("Animal Handling (WIS)");
        let survival_rect = find_first("Survival (WIS)");
        assert!(
            (acro_rect.left() - animal_rect.left()).abs() < 1.0 && acro_rect.left() > 80.0,
            "Skill labels must share centered left edge: {acro_rect:?} vs {animal_rect:?}"
        );
        let prof_xs_skills: Vec<f32> = text_rects
            .iter()
            .filter(|(t, r)| {
                t == "Prof"
                    && r.center().y >= acro_rect.top() - 4.0
                    && r.center().y <= survival_rect.bottom() + 4.0
            })
            .map(|(_, r)| r.left())
            .collect();
        assert_eq!(prof_xs_skills.len(), 18);
        assert!(
            prof_xs_skills.iter().all(|x| (*x - prof_xs_skills[0]).abs() < 1.0),
            "All 18 Prof labels in Skills must align vertically: {prof_xs_skills:?}"
        );

        app.apply_actor_update(actor);

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn compendium_manager_imports_filters_and_copies_snapshots_to_campaign_and_character() {
        let test_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_app_compendium_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&test_dir);
        fs::create_dir_all(&test_dir).unwrap();

        let source_dir = test_dir.join("sources");
        let pack_2014 = source_dir.join("syn-2014");
        fs::create_dir_all(&pack_2014).unwrap();
        fs::write(
            pack_2014.join("pack.json"),
            r#"{"schema_version":1,"id":"syn-2014","name":"Synthetic 2014","system_id":"dnd5e","edition":"2014","categories":{"classes":"classes.json","items":"items.json"}}"#,
        )
        .unwrap();
        fs::write(
            pack_2014.join("classes.json"),
            r#"[{"id":"cls_warden","name":"Example Warden","tags":["martials"],"summary":"Synthetic 2014 class.","sheet_patch":{"class_name":"Example Warden"}}]"#,
        )
        .unwrap();
        fs::write(
            pack_2014.join("items.json"),
            r#"[{"id":"item_torch","name":"Example Beacon","tags":["gear"],"summary":"Synthetic light source.","data":{"weight":1}}]"#,
        )
        .unwrap();

        let pack_2024 = source_dir.join("syn-2024");
        fs::create_dir_all(&pack_2024).unwrap();
        fs::write(
            pack_2024.join("pack.json"),
            r#"{"schema_version":1,"id":"syn-2024","name":"Synthetic 2024","system_id":"dnd5e","edition":"2024","categories":{"classes":"classes.json"}}"#,
        )
        .unwrap();
        fs::write(
            pack_2024.join("classes.json"),
            r#"[{"id":"cls_arcanist","name":"Example Arcanist","tags":["caster"],"summary":"Synthetic 2024 class."}]"#,
        )
        .unwrap();

        let pack_pf = source_dir.join("syn-pf");
        fs::create_dir_all(&pack_pf).unwrap();
        fs::write(
            pack_pf.join("pack.json"),
            r#"{"schema_version":1,"id":"syn-pf","name":"Synthetic Pathfinder","system_id":"pathfinder","categories":{"ancestries":"ancestries.json"}}"#,
        )
        .unwrap();
        fs::write(
            pack_pf.join("ancestries.json"),
            r#"[{"id":"anc_wayfarer","name":"Example Wayfarer","tags":["ancestry"],"summary":"Synthetic ancestry."}]"#,
        )
        .unwrap();

        let db_path = test_dir.join("campaign.sqlite");
        let compendiums_dir = test_dir.join("installed_compendiums");
        let mut app = AtelierApp {
            compendiums_dir: compendiums_dir.clone(),
            ..Default::default()
        };
        app.campaign_name_input = String::from("Compendium Test");
        app.campaign_path_input = db_path.display().to_string();
        app.campaign_system_id = Some(String::from(DEFAULT_SYSTEM_ID));
        app.campaign_pack_selection = default_pack_selection(DEFAULT_SYSTEM_ID).unwrap();
        app.create_campaign();
        app.new_actor_name = String::from("Seren");
        app.create_actor();

        // Multi-select import separates copied packs into per-system folders inside compendiums_dir.
        app.import_compendium_paths(vec![pack_2014.clone(), pack_2024.clone(), pack_pf.clone()]);
        app.wait_for_compendium_load();
        assert!(compendiums_dir.join("dnd5e").join("syn-2014").join("pack.json").is_file());
        assert!(compendiums_dir.join("dnd5e").join("syn-2024").join("pack.json").is_file());
        assert!(compendiums_dir.join("pathfinder").join("syn-pf").join("pack.json").is_file());
        fs::remove_dir_all(&source_dir).unwrap();
        app.trigger_compendium_reload();
        app.wait_for_compendium_load();
        assert_eq!(app.compendium_registry.total_packs(), 3);
        assert_eq!(app.compendium_registry.total_entries(), 4);

        let (sys_id, edition) = app.active_compendium_context();
        assert_eq!(sys_id.as_deref(), Some("dnd5e"));
        assert_eq!(edition.as_deref(), Some("2014"));

        let filtered = app.compendium_registry.query(&CompendiumQuery {
            system_id: sys_id.as_deref(),
            edition: edition.as_deref(),
            category: None,
            search: "warden",
        });
        assert_eq!(filtered.len(), 1);
        let warden_entry = app
            .compendium_registry
            .resolve_entry("syn-2014", &filtered[0].entry.id)
            .unwrap();
        let item_entry = app
            .compendium_registry
            .resolve_entry("syn-2014", "item_torch")
            .unwrap();

        assert!(app.add_compendium_entry_to_selected_character("syn-2014", &warden_entry));
        assert!(app.add_compendium_entry_to_campaign("syn-2014", &item_entry));

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        app.compendium_manager_open = true;
        app.compendium_browser_open = false;
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let manager_overlay_rect = ctx
            .memory(|m| m.area_rect(egui::Id::new("compendium_manager_modal_overlay")))
            .expect("full-screen compendium manager overlay rect");
        assert_eq!(manager_overlay_rect.size(), egui::vec2(1280.0, 800.0));
        assert!(ctx.memory(|m| m.top_modal_layer()).is_some());

        let collect_texts = |out: &egui::FullOutput| -> Vec<String> {
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect()
        };

        app.compendium_manager_system_filter = String::from("dnd5e");
        let dnd_texts = collect_texts(&ctx.run_ui(input.clone(), |ui| app.render_ui(ui)));
        assert!(dnd_texts.iter().any(|t| t == "syn-2014"));
        assert!(!dnd_texts.iter().any(|t| t == "syn-pf"));

        app.compendium_manager_system_filter = String::from("pathfinder");
        let pf_texts = collect_texts(&ctx.run_ui(input.clone(), |ui| app.render_ui(ui)));
        assert!(pf_texts.iter().any(|t| t == "syn-pf"));
        assert!(!pf_texts.iter().any(|t| t == "syn-2014"));
        app.compendium_manager_system_filter.clear();

        app.open_compendium_browser(None);
        assert_eq!(app.compendium_browser_system_filter, "dnd5e");
        // First frame of a newly shown egui::Area is its invisible sizing pass.
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let browser_dnd_out = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let browser_overlay_rect = ctx
            .memory(|m| m.area_rect(egui::Id::new("compendium_browser_modal_overlay")))
            .expect("full-screen compendium browser overlay rect");
        assert_eq!(browser_overlay_rect.size(), egui::vec2(1280.0, 800.0));
        assert!(ctx.memory(|m| m.top_modal_layer()).is_some());
        let browser_dnd_texts = collect_texts(&browser_dnd_out);
        assert!(
            browser_dnd_texts.iter().any(|t| t == "Example Warden [classes]"),
            "missing Example Warden in {browser_dnd_texts:?}"
        );
        assert!(
            !browser_dnd_texts.iter().any(|t| t == "Example Wayfarer [ancestries]"),
            "unexpected Example Wayfarer in {browser_dnd_texts:?}"
        );

        app.compendium_browser_system_filter = String::from("pathfinder");
        let browser_pf_texts = collect_texts(&ctx.run_ui(input.clone(), |ui| app.render_ui(ui)));
        assert!(
            browser_pf_texts.iter().any(|t| t == "Example Wayfarer [ancestries]"),
            "missing Example Wayfarer in {browser_pf_texts:?}"
        );
        assert!(
            !browser_pf_texts.iter().any(|t| t == "Example Warden [classes]"),
            "unexpected Example Warden in {browser_pf_texts:?}"
        );

        app.compendium_browser_system_filter.clear();
        let browser_all_texts = collect_texts(&ctx.run_ui(input.clone(), |ui| app.render_ui(ui)));
        assert!(
            browser_all_texts.iter().any(|t| t == "D&D 5e"),
            "missing D&D 5e header in {browser_all_texts:?}"
        );
        assert!(
            browser_all_texts.iter().any(|t| t == "Pathfinder 2e"),
            "missing Pathfinder 2e header in {browser_all_texts:?}"
        );
        assert!(
            browser_all_texts.iter().any(|t| t == "Example Warden [classes]"),
            "missing Example Warden in {browser_all_texts:?}"
        );
        assert!(
            browser_all_texts.iter().any(|t| t == "Example Wayfarer [ancestries]"),
            "missing Example Wayfarer in {browser_all_texts:?}"
        );

        app.compendium_view_campaign_snapshots = true;
        let _ = ctx.run_ui(input, |ui| app.render_ui(ui));
        assert!(ctx
            .memory(|m| m.area_rect(egui::Id::new("compendium_browser_modal_overlay")))
            .is_some());

        // Import an additional standalone pack via batch import and verify remove_installed_compendium.
        let picked_dir = test_dir.join("picked_sources");
        let picked_pack = picked_dir.join("syn-picked");
        fs::create_dir_all(&picked_pack).unwrap();
        fs::write(
            picked_pack.join("pack.json"),
            r#"{"schema_version":1,"id":"syn-picked","name":"Synthetic Picked","system_id":"dnd5e","edition":"2014","categories":{"items":"items.json"}}"#,
        )
        .unwrap();
        fs::write(
            picked_pack.join("items.json"),
            r#"[{"id":"item_lantern","name":"Example Lantern","tags":["gear"],"summary":"Synthetic picked item."}]"#,
        )
        .unwrap();
        app.import_compendium_paths(vec![picked_pack]);
        app.wait_for_compendium_load();
        assert!(app
            .compendium_registry
            .get("syn-picked", "item_lantern")
            .is_some());

        app.remove_installed_compendium(&compendiums_dir.join("dnd5e").join("syn-2014"));
        app.wait_for_compendium_load();
        assert!(app
            .compendium_registry
            .get("syn-2014", "cls_warden")
            .is_none());

        drop(app);
        // Remove all installed packs and verify campaign SQLite retains snapshots and sheet update.
        let _ = fs::remove_dir_all(&compendiums_dir);

        let reopened = CampaignStore::open(&db_path).unwrap();
        let snap = reopened.load_snapshot().unwrap();
        assert_eq!(snap.compendium_snapshots.len(), 2);
        assert!(snap
            .compendium_snapshots
            .iter()
            .any(|s| s.id == "syn-2014:cls_warden" && s.name == "Example Warden"));
        assert!(snap
            .compendium_snapshots
            .iter()
            .any(|s| s.id == "syn-2014:item_torch" && s.name == "Example Beacon"));
        let actor_sheet: serde_json::Value =
            serde_json::from_str(&snap.actors[0].sheet_json).unwrap();
        assert_eq!(actor_sheet["class_name"], "Example Warden");
        assert_eq!(
            actor_sheet["_compendium_refs"][0]["entry_id"],
            "cls_warden"
        );

        drop(reopened);
        let _ = fs::remove_dir_all(&test_dir);
    }

    #[test]
    fn compendium_browser_dropdowns_formatted_preview_and_virtualization() {
        let test_dir = std::env::temp_dir().join(format!(
            "rpg_atelier_app_compendium_browser_opt_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&test_dir);
        fs::create_dir_all(&test_dir).unwrap();
        let compendiums_dir = test_dir.join("compendiums");

        let pack_2014 = test_dir.join("src").join("syn-2014");
        fs::create_dir_all(&pack_2014).unwrap();
        fs::write(
            pack_2014.join("pack.json"),
            r#"{"schema_version":1,"id":"syn-2014","name":"Synthetic 2014","system_id":"dnd5e","edition":"2014","categories":{"monsters":"monsters.json","items":"items.json"}}"#,
        )
        .unwrap();
        fs::write(
            pack_2014.join("monsters.json"),
            serde_json::to_vec_pretty(&serde_json::json!([
                {
                    "id": "mon_construct",
                    "name": "Clockwork Warden",
                    "tags": ["construct"],
                    "summary": "Synthetic construct guard.",
                    "data": {
                        "size": "Medium",
                        "creature_type": "Construct",
                        "ac": 17,
                        "hp": 52,
                        "hp_formula": "8d8+16",
                        "speed": { "walk": 30 },
                        "abilities": { "str": 16, "dex": 12, "con": 14, "int": 8, "wis": 10, "cha": 6 },
                        "damage_resistances": ["cold"],
                        "challenge_rating": "3",
                        "xp": 700,
                        "actions": [{
                            "name": "Slam",
                            "kind": "attack",
                            "attack_type": "melee",
                            "attack_bonus": 5,
                            "damage_parts": [{ "formula": "2d6+3", "damage_type": "bludgeoning", "average": 10 }],
                            "description": "Strikes one adjacent target."
                        }]
                    }
                }
            ]))
            .unwrap(),
        )
        .unwrap();

        let many_items: Vec<serde_json::Value> = (0..300)
            .map(|i| {
                serde_json::json!({
                    "id": format!("item_{i:03}"),
                    "name": format!("Synthetic Utility Item {i:03}"),
                    "tags": ["gear"],
                    "summary": "Synthetic fixture item.",
                    "data": { "item_type": "gear", "cost": "5 gp", "weight": 1 }
                })
            })
            .collect();
        fs::write(
            pack_2014.join("items.json"),
            serde_json::to_vec_pretty(&many_items).unwrap(),
        )
        .unwrap();

        let pack_2024 = test_dir.join("src").join("syn-2024");
        fs::create_dir_all(&pack_2024).unwrap();
        fs::write(
            pack_2024.join("pack.json"),
            r#"{"schema_version":1,"id":"syn-2024","name":"Synthetic 2024","system_id":"dnd5e","edition":"2024","categories":{"spells":"spells.json"}}"#,
        )
        .unwrap();
        fs::write(
            pack_2024.join("spells.json"),
            serde_json::to_vec_pretty(&serde_json::json!([
                {
                    "id": "spl_flare",
                    "name": "Arcane Flare",
                    "tags": ["utility"],
                    "summary": "Synthetic light pulse.",
                    "data": {
                        "level": 2,
                        "school": "Evocation",
                        "casting_time": "Action",
                        "range": "60 feet",
                        "components": ["V", "S"],
                        "duration": "Instantaneous",
                        "save_ability": "dex",
                        "save_half_on_success": true,
                        "damage_parts": [{ "formula": "3d6", "damage_type": "radiant" }],
                        "description": "Emits a focused burst of light."
                    }
                }
            ]))
            .unwrap(),
        )
        .unwrap();

        let mut app = AtelierApp {
            compendiums_dir: compendiums_dir.clone(),
            ..Default::default()
        };
        app.import_compendium_paths(vec![pack_2014, pack_2024]);
        app.wait_for_compendium_load();
        assert_eq!(app.compendium_registry.total_entries(), 302);
        // Index keeps payloads stripped until selected for preview.
        assert!(app
            .compendium_registry
            .get("syn-2014", "mon_construct")
            .unwrap()
            .entry
            .data
            .is_null());

        app.open_compendium_browser(Some(String::from("dnd5e")));
        app.compendium_browser_edition_filter = String::from("2014");
        app.compendium_category_filter = String::from("items");

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let out_2014_items = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let texts_2014_items = collect_rendered_texts(&out_2014_items);
        let rendered_item_rows = texts_2014_items
            .iter()
            .filter(|t| t.starts_with("Synthetic Utility Item ") && t.ends_with("[items]"))
            .count();
        assert!(
            rendered_item_rows > 0 && rendered_item_rows < 60,
            "expected virtualized list to render only visible rows out of 300, got {rendered_item_rows}"
        );
        assert!(texts_2014_items.iter().any(|t| t == "D&D 5e (2014)"));
        assert!(!texts_2014_items.iter().any(|t| t == "Arcane Flare [spells]"));

        // Switch to monsters and verify formatted creature preview without raw JSON braces.
        app.compendium_category_filter = String::from("monsters");
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let mon_out = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let mon_texts = collect_rendered_texts(&mon_out);
        assert!(mon_texts.iter().any(|t| t == "Clockwork Warden [monsters]"));
        assert!(mon_texts.iter().any(|t| t.contains("AC: 17")));
        assert!(mon_texts.iter().any(|t| t.contains("HP: 52 (8d8+16)")));
        assert!(
            mon_texts.iter().any(|t| t.contains("Slam") && t.contains("2d6+3")),
            "missing Slam in {mon_texts:?}"
        );
        assert!(!mon_texts.iter().any(|t| t.contains("\"ac\":")));
        assert_eq!(
            app.compendium_preview_cache
                .as_ref()
                .map(|c| c.composite_key.as_str()),
            Some("syn-2014:mon_construct")
        );

        // Click the D&D 5e (2014) ComboBox interactively to open the dropdown popup and choose 5.5e (2024).
        let find_text_center = |out: &egui::FullOutput, needle: &str| -> Option<egui::Pos2> {
            fn walk(shape: &egui::epaint::Shape, needle: &str) -> Option<egui::Pos2> {
                match shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == needle => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    egui::epaint::Shape::Vec(children) => {
                        children.iter().find_map(|c| walk(c, needle))
                    }
                    _ => None,
                }
            }
            out.shapes.iter().find_map(|c| walk(&c.shape, needle))
        };
        let click_at = |pos: egui::Pos2, app: &mut AtelierApp| -> egui::FullOutput {
            let mut down = input.clone();
            down.events.push(egui::Event::PointerMoved(pos));
            down.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            let _ = ctx.run_ui(down, |ui| app.render_ui(ui));
            let mut up = input.clone();
            up.events.push(egui::Event::PointerMoved(pos));
            up.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            let _ = ctx.run_ui(up, |ui| app.render_ui(ui));
            ctx.run_ui(input.clone(), |ui| app.render_ui(ui))
        };

        let combo_pos = find_text_center(&mon_out, "D&D 5e (2014)").expect("edition combo center");
        let popup_out = click_at(combo_pos, &mut app);
        assert!(
            egui::Popup::is_any_open(&ctx),
            "expected edition ComboBox popup to open on click"
        );
        let popup_texts = collect_rendered_texts(&popup_out);
        assert!(
            popup_texts.iter().any(|t| t == "D&D 5.5e (2024)"),
            "expected 2024 option in popup menu, got {popup_texts:?}"
        );
        let opt_2024_pos =
            find_text_center(&popup_out, "D&D 5.5e (2024)").expect("2024 popup item center");
        let after_select_out = click_at(opt_2024_pos, &mut app);
        assert!(app.compendium_browser_open);
        assert_eq!(app.compendium_browser_edition_filter, "2024");
        let spell_out = after_select_out;
        let spell_texts = collect_rendered_texts(&spell_out);
        assert!(spell_texts.iter().any(|t| t == "D&D 5.5e (2024)"));
        assert!(spell_texts.iter().any(|t| t == "Arcane Flare [spells]"));
        assert!(spell_texts.iter().any(|t| t.contains("Casting Time: Action")));
        assert!(!spell_texts.iter().any(|t| t == "Clockwork Warden [monsters]"));

        let _ = fs::remove_dir_all(&test_dir);
    }

    #[test]
    fn compendium_preview_hides_empty_property_card_and_formats_markdown_tables() {
        let empty_prop_item = CompendiumEntry {
            id: String::from("item_plain"),
            name: String::from("Plain Variant"),
            category: String::from("items"),
            tags: vec![String::from("variant")],
            summary: String::from("Short variant line."),
            data: serde_json::json!({
                "item_type": "generic_variant",
                "rarity": "Uncommon",
                "description": "Applies a flat modifier without weight or cost fields."
            }),
            sheet_patch: None,
        };
        let table_entry = CompendiumEntry {
            id: String::from("item_table_desc"),
            name: String::from("Survey Table Item"),
            category: String::from("items"),
            tags: vec![],
            summary: String::from("Contains inline table."),
            data: serde_json::json!({
                "item_type": "gear",
                "cost": "10 GP",
                "description": "Roll on the table below:\n\n| d4 | Outcome |\n| --- | --- |\n| 1 | Alpha Key |\n| 2 | Brass Lantern |\n\nKeep the result."
            }),
            sheet_patch: None,
        };

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 480.0),
            )),
            ..Default::default()
        };

        fn has_bg_card_rect(shape: &egui::epaint::Shape) -> bool {
            match shape {
                egui::epaint::Shape::Rect(r) => r.fill == theme::BG_CARD,
                egui::epaint::Shape::Vec(children) => children.iter().any(has_bg_card_rect),
                _ => false,
            }
        }

        let _ = ctx.run_ui(input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &empty_prop_item,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                360.0,
            );
        });
        let plain_out = ctx.run_ui(input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &empty_prop_item,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                360.0,
            );
        });
        assert!(
            !plain_out.shapes.iter().any(|c| has_bg_card_rect(&c.shape)),
            "empty property card should not be drawn when item has no properties"
        );

        let _ = ctx.run_ui(input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &table_entry,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                360.0,
            );
        });
        let table_out = ctx.run_ui(input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &table_entry,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                360.0,
            );
        });
        let table_texts = collect_rendered_texts(&table_out);
        assert!(table_texts.iter().any(|t| t == "d4"));
        assert!(table_texts.iter().any(|t| t == "Outcome"));
        assert!(table_texts.iter().any(|t| t == "Alpha Key"));
        assert!(table_texts.iter().any(|t| t == "Brass Lantern"));
        assert!(!table_texts.iter().any(|t| t.contains("| --- |")));

        fn max_bg_panel_rect_width(shape: &egui::epaint::Shape) -> f32 {
            match shape {
                egui::epaint::Shape::Rect(r) if r.fill == theme::BG_PANEL => r.rect.width(),
                egui::epaint::Shape::Vec(children) => children
                    .iter()
                    .map(max_bg_panel_rect_width)
                    .fold(0.0_f32, f32::max),
                _ => 0.0,
            }
        }
        let max_tbl_w = table_out
            .shapes
            .iter()
            .map(|c| max_bg_panel_rect_width(&c.shape))
            .fold(0.0_f32, f32::max);
        assert!(
            max_tbl_w >= 580.0,
            "expected table container to fill preview section width (>= 580.0), got {max_tbl_w}"
        );

        let md_entry = CompendiumEntry {
            id: String::from("item_md_prose"),
            name: String::from("Synthetic Prose Manual"),
            category: String::from("items"),
            tags: vec![],
            summary: String::from("Formatted markdown test."),
            data: serde_json::json!({
                "item_type": "gear",
                "rarity": "Common",
                "description": "#### Section\n\nUse **Strong**, *Emphasis*, ***Combo***, and `1d6`.\n\n- Item one"
            }),
            sheet_patch: None,
        };
        let _ = ctx.run_ui(input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &md_entry,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                360.0,
            );
        });
        let md_out = ctx.run_ui(input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &md_entry,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                360.0,
            );
        });
        let md_texts = collect_rendered_texts(&md_out);
        assert!(md_texts.iter().any(|t| t == "Section"));
        assert!(md_texts.iter().any(|t| t.contains("Strong") && t.contains("Emphasis") && t.contains("Combo") && t.contains("1d6")));
        assert!(md_texts.iter().any(|t| t == "•"));
        assert!(md_texts.iter().any(|t| t == "Item one"));
        assert!(!md_texts.iter().any(|t| t.contains("####") || t.contains("**") || t.contains("`") || t.contains("- Item one")));

        let bonus_item = CompendiumEntry {
            id: String::from("item_bonuses"),
            name: String::from("Synthetic Focus"),
            category: String::from("items"),
            tags: vec![],
            summary: String::from("Grants combat and stat bonuses."),
            data: serde_json::json!({
                "item_type": "wondrous_item",
                "rarity": "Rare",
                "bonuses": {
                    "attack": 1,
                    "damage": 1,
                    "spell_save_dc": 2,
                    "str_set": 21,
                    "initiative_advantage": true,
                    "athletics": 3
                },
                "damage_resistances": ["fire"]
            }),
            sheet_patch: None,
        };
        let _ = ctx.run_ui(input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &bonus_item,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                360.0,
            );
        });
        let bonus_out = ctx.run_ui(input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &bonus_item,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                360.0,
            );
        });
        let bonus_texts = collect_rendered_texts(&bonus_out);
        assert!(bonus_texts.iter().any(|t| t.contains("Attack / Damage: +1")));
        assert!(bonus_texts.iter().any(|t| t.contains("Spell Save DC: +2")));
        assert!(bonus_texts.iter().any(|t| t.contains("STR Score: Set to 21")));
        assert!(bonus_texts.iter().any(|t| t.contains("Initiative: Advantage")));
        assert!(bonus_texts.iter().any(|t| t.contains("Athletics: +3")));
        assert!(bonus_texts.iter().any(|t| t.contains("Resistances: fire")));

        let class_entry = CompendiumEntry {
            id: String::from("class_warden"),
            name: String::from("Synthetic Warden"),
            category: String::from("classes"),
            tags: vec![String::from("class")],
            summary: String::from("Synthetic frontline class."),
            data: serde_json::json!({
                "hit_die": 10,
                "hp_level_1": "10 + Stat B modifier",
                "hp_per_level": "D10 + Stat B modifier, or 6 + Stat B modifier",
                "primary_abilities": ["Stat A"],
                "saving_throws": ["stat_a", "stat_b"],
                "armor_proficiencies": ["Light armor", "Medium armor"],
                "weapon_proficiencies": ["Simple gear", "Martial gear"],
                "tool_proficiencies": ["Drafting kit"],
                "skill_choices": { "choose": 2, "from": ["Track", "Survey", "Resolve"] },
                "starting_equipment": "Pack Option A or 50 GP",
                "subclass_level": 3,
                "subclass_title": "Warden Archetype",
                "multiclassing": {
                    "prerequisite": "Stat A 13",
                    "proficiencies": "Light armor, Simple gear"
                },
                "features_by_level": {
                    "1": [
                        {
                            "name": "Warden Stance",
                            "kind": "feature",
                            "activation": "bonus_action",
                            "description": "Hold defensive posture for **1 round**."
                        }
                    ]
                },
                "description": "Frontline guardian intro blurb.\n\n#### Level 1: Warden Stance\nHold defensive posture for **1 round**."
            }),
            sheet_patch: None,
        };
        let class_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 900.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(class_input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &class_entry,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                800.0,
            );
        });
        let class_out = ctx.run_ui(class_input.clone(), |ui| {
            render_compendium_entry_preview(
                ui,
                &class_entry,
                "Synthetic Pack",
                Some("2024"),
                Some("syn"),
                800.0,
            );
        });
        let class_texts = collect_rendered_texts(&class_out);
        assert!(class_texts.iter().any(|t| t.contains("HP at Level 1: 10 + Stat B modifier")));
        assert!(class_texts.iter().any(|t| t.contains("HP per Level: D10 + Stat B modifier")));
        assert!(class_texts.iter().any(|t| t.contains("Primary Abilities: Stat A")));
        assert!(class_texts.iter().any(|t| t.contains("Saving Throws: STAT_A, STAT_B")));
        assert!(class_texts.iter().any(|t| t.contains("Armor: Light armor, Medium armor")));
        assert!(class_texts.iter().any(|t| t.contains("Weapons: Simple gear, Martial gear")));
        assert!(class_texts.iter().any(|t| t.contains("Tools: Drafting kit")));
        assert!(class_texts.iter().any(|t| t.contains("Skills: Choose 2: Track, Survey, Resolve")));
        assert!(class_texts.iter().any(|t| t.contains("Subclass: Warden Archetype (Level 3)")));
        assert!(class_texts.iter().any(|t| t.contains("Starting Equipment: Pack Option A or 50 GP")));
        assert!(class_texts.iter().any(|t| t.contains("Multiclassing Prerequisite: Stat A 13")));
        assert!(class_texts.iter().any(|t| t.contains("Multiclassing Proficiencies: Light armor, Simple gear")));
        assert!(class_texts.iter().any(|t| t.contains("Frontline guardian intro blurb.")));
        assert_eq!(
            class_texts.iter().filter(|t| t.contains("Hold defensive posture for 1 round.")).count(),
            1,
            "class feature description should render once, not duplicated"
        );

        let subclass_entry = CompendiumEntry {
            id: String::from("sub_bastion"),
            name: String::from("Bastion Path"),
            category: String::from("subclasses"),
            tags: vec![],
            summary: String::from("Defensive subclass."),
            data: serde_json::json!({
                "class_name": "Synthetic Warden",
                "features_by_level": {
                    "3": [
                        {
                            "name": "Iron Wall",
                            "kind": "feature",
                            "activation": "passive",
                            "description": "Reduce incoming force by 2."
                        }
                    ]
                },
                "description": "Bastion flavor intro.\n\n***Level 3: Iron Wall.*** Reduce incoming force by 2."
            }),
            sheet_patch: None,
        };
        let _ = ctx.run_ui(class_input.clone(), |ui| {
            render_compendium_entry_preview(ui, &subclass_entry, "Synthetic Pack", Some("2024"), Some("syn"), 800.0);
        });
        let sub_out = ctx.run_ui(class_input.clone(), |ui| {
            render_compendium_entry_preview(ui, &subclass_entry, "Synthetic Pack", Some("2024"), Some("syn"), 800.0);
        });
        let sub_texts = collect_rendered_texts(&sub_out);
        assert!(sub_texts.iter().any(|t| t.contains("Bastion flavor intro.")));
        assert_eq!(
            sub_texts.iter().filter(|t| t.contains("Reduce incoming force by 2.")).count(),
            1,
            "subclass feature description should render once, not duplicated"
        );

        let feat_entry = CompendiumEntry {
            id: String::from("feat_focus"),
            name: String::from("Tactical Focus"),
            category: String::from("feats"),
            tags: vec![],
            summary: String::from("General feat."),
            data: serde_json::json!({
                "category": "General",
                "description": "Gain the following benefit.\n\n***Keen Eye.*** Add +2 to search checks.",
                "effects": [
                    {
                        "name": "Keen Eye",
                        "kind": "trait",
                        "activation": "passive",
                        "description": "Add +2 to search checks."
                    }
                ]
            }),
            sheet_patch: None,
        };
        let _ = ctx.run_ui(class_input.clone(), |ui| {
            render_compendium_entry_preview(ui, &feat_entry, "Synthetic Pack", Some("2024"), Some("syn"), 800.0);
        });
        let feat_out = ctx.run_ui(class_input, |ui| {
            render_compendium_entry_preview(ui, &feat_entry, "Synthetic Pack", Some("2024"), Some("syn"), 800.0);
        });
        let feat_texts = collect_rendered_texts(&feat_out);
        assert_eq!(
            feat_texts.iter().filter(|t| t.contains("Add +2 to search checks.")).count(),
            1,
            "feat benefit description should render once when description is present"
        );
    }

    fn collect_shape_texts(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::epaint::Shape::Vec(children) => {
                for child in children {
                    collect_shape_texts(child, out);
                }
            }
            _ => {}
        }
    }

    fn collect_rendered_texts(out: &egui::FullOutput) -> Vec<String> {
        let mut texts = Vec::new();
        for c in &out.shapes {
            collect_shape_texts(&c.shape, &mut texts);
        }
        texts
    }

    #[test]
    fn local_character_vault_create_edit_compendium_and_reopen() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_local_vault_ui_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let profiles_path = dir.join("user_profiles.json");
        let vault_path = dir.join("character_vault.json");

        let mut user_profiles = UserProfilesStore::open(&profiles_path).unwrap();
        let _alt = user_profiles
            .create("Alt Player", "#22c55e", 10)
            .unwrap()
            .clone();
        let active_id = user_profiles.active().id.clone();

        let mut app = AtelierApp {
            user_profiles,
            character_vault: CharacterVaultStore::open(&vault_path).unwrap(),
            ..Default::default()
        };
        app.select_launcher_role(LauncherRole::Player);
        app.local_vault_view_open = true;
        app.local_vault_creating = true;
        app.vault_new_name = String::from("Aria");
        app.vault_new_system_id = Some(String::from("dnd5e"));
        app.vault_new_pack_selection = default_pack_selection("dnd5e").unwrap();
        assert!(app.create_vault_character());
        let aria_id = app.local_vault_selected_id.clone().unwrap();

        let entry = CompendiumEntry {
            id: String::from("sunfire-blade"),
            name: String::from("Sunfire Blade"),
            category: String::from("items"),
            tags: vec![String::from("weapon")],
            summary: String::from("Synthetic weapon."),
            data: serde_json::json!({}),
            sheet_patch: Some(
                serde_json::from_value(serde_json::json!({"str": 18, "level": 5})).unwrap(),
            ),
        };
        assert!(app.add_compendium_entry_to_selected_vault_character("syn-pack", &entry));

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 1400.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| app.render_launcher(ui));
        });
        let out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| app.render_launcher(ui));
        });
        let texts = collect_rendered_texts(&out);
        assert!(
            texts.iter().any(|t| t.contains("Local Characters")),
            "missing Local Characters in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Sunfire Blade ×"),
            "missing Sunfire Blade chip in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "+3"),
            "missing +3 prof bonus in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "(+4)"),
            "missing (+4) STR mod in {texts:?}"
        );

        let copy = app.character_vault.duplicate(&aria_id, 50).unwrap().clone();
        assert_eq!(copy.name, "Aria (Copy)");
        assert!(app.character_vault.delete(&copy.id).unwrap());

        // Add a Cortex Prime character and verify Vault system filter tabs isolate systems cleanly.
        app.vault_new_name = String::from("Jax");
        app.vault_new_system_id = Some(String::from("cortex"));
        app.vault_new_pack_selection = default_pack_selection("cortex").unwrap();
        assert!(app.create_vault_character());
        let jax_id = app.local_vault_selected_id.clone().unwrap();

        let tab_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 1400.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(tab_input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| app.render_launcher(ui));
        });
        let all_texts = collect_rendered_texts(&ctx.run_ui(tab_input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| app.render_launcher(ui));
        }));
        assert!(all_texts.iter().any(|t| t == "All (2)"));
        assert!(all_texts.iter().any(|t| t == "D&D 5e (1)"));
        assert!(all_texts.iter().any(|t| t == "Cortex Prime (1)"));

        app.local_vault_system_filter = String::from("cortex");
        let _ = ctx.run_ui(tab_input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| app.render_launcher(ui));
        });
        let cortex_texts = collect_rendered_texts(&ctx.run_ui(tab_input.clone(), |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| app.render_launcher(ui));
        }));
        assert_eq!(app.local_vault_selected_id.as_deref(), Some(jax_id.as_str()));
        assert!(cortex_texts.iter().any(|t| t == "Jax"));

        app.local_vault_system_filter = String::from("pathfinder");
        let pf_texts = collect_rendered_texts(&ctx.run_ui(tab_input, |ui| {
            egui::CentralPanel::default().show_inside(ui, |ui| app.render_launcher(ui));
        }));
        assert!(pf_texts
            .iter()
            .any(|t| t == "No Pathfinder 2e characters in this profile yet."));
        app.local_vault_system_filter.clear();
        assert!(app.character_vault.delete(&jax_id).unwrap());

        drop(app);
        let reopened = CharacterVaultStore::open(&vault_path).unwrap();
        let list = reopened.list_for_profile(&active_id);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Aria");
        assert_eq!(list[0].compendium_snapshots.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gm_local_campaign_import_link_push_pull_across_reopen() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_gm_vault_link_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("campaign.sqlite");
        let vault_path = dir.join("character_vault.json");

        let mut app = AtelierApp {
            campaign_name_input: String::from("Harbor Watch"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: db_path.display().to_string(),
            character_vault: CharacterVaultStore::open(&vault_path).unwrap(),
            ..Default::default()
        };
        let profile_id = String::from(GM_VAULT_PROFILE_ID);

        let aria = app
            .character_vault
            .create(
                &profile_id,
                "Aria",
                "dnd5e",
                default_pack_selection("dnd5e").unwrap(),
                10,
            )
            .unwrap()
            .clone();
        let entry = CompendiumEntry {
            id: String::from("beacon"),
            name: String::from("Example Beacon"),
            category: String::from("items"),
            tags: vec![],
            summary: String::from("Light source."),
            data: serde_json::json!({}),
            sheet_patch: Some(serde_json::from_value(serde_json::json!({"hp": 14})).unwrap()),
        };
        app.character_vault
            .apply_compendium_entry(&aria.id, "syn-pack", &entry, 20)
            .unwrap();
        let incompat = app
            .character_vault
            .create(
                &profile_id,
                "Jax",
                "cortex",
                default_pack_selection("cortex").unwrap(),
                30,
            )
            .unwrap()
            .clone();

        app.create_campaign();
        assert!(!app.import_vault_character_as_gm(&incompat.id));
        assert!(app.status_message.contains("system mismatch"));
        assert!(app.import_vault_character_as_gm(&aria.id));

        let actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        assert_eq!(actor.name, "Aria");
        let actor_sheet: serde_json::Value = serde_json::from_str(&actor.sheet_json).unwrap();
        assert_eq!(actor_sheet["hp"], 14);
        assert_eq!(
            app.snapshot.as_ref().unwrap().compendium_snapshots.len(),
            1
        );

        let lobby_id = app.current_campaign_lobby_id().unwrap();
        assert_eq!(
            app.character_vault
                .get(&aria.id)
                .unwrap()
                .sync_status(&lobby_id, actor.id, actor.rev),
            Some(VaultSyncStatus::Synced)
        );

        // 1. Live GM edit auto-mirrors into clean linked Vault character -> stays Synced.
        let mut gm_edit = actor.clone();
        gm_edit.sheet_json = atelier_core::character_vault::patch_sheet_value(
            &gm_edit.sheet_json,
            "hp",
            serde_json::json!(9),
        )
        .unwrap();
        app.apply_actor_update(gm_edit);
        let after_gm = app.snapshot.as_ref().unwrap().actors[0].clone();
        assert_eq!(after_gm.rev, 2);
        let vault_after_gm = app.character_vault.get(&aria.id).unwrap();
        assert_eq!(
            vault_after_gm.sync_status(&lobby_id, after_gm.id, after_gm.rev),
            Some(VaultSyncStatus::Synced)
        );
        let vault_sheet_gm: serde_json::Value =
            serde_json::from_str(&vault_after_gm.sheet_json).unwrap();
        assert_eq!(vault_sheet_gm["hp"], 9);

        // 2. Edit linked Vault while closed (LocalAhead) -> auto-pushes into SQLite on reopen -> Synced.
        app.close_campaign();
        let edited_sheet = atelier_core::character_vault::patch_sheet_value(
            &app.character_vault.get(&aria.id).unwrap().sheet_json,
            "hp",
            serde_json::json!(22),
        )
        .unwrap();
        app.character_vault
            .update_sheet(&aria.id, "Aria", &edited_sheet, 40)
            .unwrap();
        assert_eq!(
            app.character_vault
                .get(&aria.id)
                .unwrap()
                .sync_status(&lobby_id, actor.id, after_gm.rev),
            Some(VaultSyncStatus::LocalAhead)
        );
        app.open_campaign_at(&db_path);
        app.wait_for_campaign_load();
        let after_local_open = app.snapshot.as_ref().unwrap().actors[0].clone();
        assert_eq!(after_local_open.rev, 3);
        let camp_sheet_pushed: serde_json::Value =
            serde_json::from_str(&after_local_open.sheet_json).unwrap();
        assert_eq!(camp_sheet_pushed["hp"], 22);
        assert_eq!(
            app.character_vault
                .get(&aria.id)
                .unwrap()
                .sync_status(&lobby_id, after_local_open.id, after_local_open.rev),
            Some(VaultSyncStatus::Synced)
        );

        // 3. Edit SQLite externally while closed (CampaignAhead) -> auto-pulls into Vault on reopen -> Synced.
        app.close_campaign();
        let ext_store = CampaignStore::open(&db_path).unwrap();
        let mut ext_actor = after_local_open;
        ext_actor.sheet_json = atelier_core::character_vault::patch_sheet_value(
            &ext_actor.sheet_json,
            "hp",
            serde_json::json!(5),
        )
        .unwrap();
        let ext_saved = ext_store.update_actor(&ext_actor).unwrap();
        drop(ext_store);
        assert_eq!(ext_saved.rev, 4);
        assert_eq!(
            app.character_vault
                .get(&aria.id)
                .unwrap()
                .sync_status(&lobby_id, ext_saved.id, ext_saved.rev),
            Some(VaultSyncStatus::CampaignAhead)
        );
        app.open_campaign_at(&db_path);
        app.wait_for_campaign_load();
        let reopened_actor = app.snapshot.as_ref().unwrap().actors[0].clone();
        assert_eq!(reopened_actor.rev, 4);
        assert_eq!(
            app.character_vault
                .get(&aria.id)
                .unwrap()
                .sync_status(&lobby_id, reopened_actor.id, reopened_actor.rev),
            Some(VaultSyncStatus::Synced)
        );
        let vault_pulled: serde_json::Value =
            serde_json::from_str(&app.character_vault.get(&aria.id).unwrap().sheet_json).unwrap();
        assert_eq!(vault_pulled["hp"], 5);

        // 4. Diverged on closed campaign -> stays Diverged on reopen, explicit pull resolves cleanly.
        app.close_campaign();
        let div_vault_sheet = atelier_core::character_vault::patch_sheet_value(
            &app.character_vault.get(&aria.id).unwrap().sheet_json,
            "str",
            serde_json::json!(17),
        )
        .unwrap();
        app.character_vault
            .update_sheet(&aria.id, "Aria", &div_vault_sheet, 50)
            .unwrap();
        let div_store = CampaignStore::open(&db_path).unwrap();
        let mut div_actor = reopened_actor;
        div_actor.sheet_json = atelier_core::character_vault::patch_sheet_value(
            &div_actor.sheet_json,
            "hp",
            serde_json::json!(2),
        )
        .unwrap();
        let _ = div_store.update_actor(&div_actor).unwrap();
        drop(div_store);

        app.open_campaign_at(&db_path);
        app.wait_for_campaign_load();
        let reopened_div = app.snapshot.as_ref().unwrap().actors[0].clone();
        assert!(reopened_div.vault_linked);
        assert_eq!(
            app.character_vault
                .get(&aria.id)
                .unwrap()
                .sync_status(&lobby_id, reopened_div.id, reopened_div.rev),
            Some(VaultSyncStatus::Diverged)
        );
        assert!(app.pull_campaign_actor_to_vault(&aria.id, &reopened_div));
        assert_eq!(
            app.character_vault
                .get(&aria.id)
                .unwrap()
                .sync_status(&lobby_id, reopened_div.id, reopened_div.rev),
            Some(VaultSyncStatus::Synced)
        );
        assert!(app.unlink_vault_character(&aria.id, reopened_div.id));
        assert!(!app.snapshot.as_ref().unwrap().actors[0].vault_linked);

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_player_vault_link_push_pull_and_diverged_conflict_flow() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_remote_vault_sync_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("campaign.sqlite");
        let player_vault_path = dir.join("player_vault.json");
        let player_profiles_path = dir.join("player_profiles.json");
        let player_lobbies_path = dir.join("player_lobbies.json");

        let mut gm_app = AtelierApp {
            campaign_name_input: String::from("Cobalt Keep"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: db_path.display().to_string(),
            ..Default::default()
        };
        gm_app.create_campaign();
        let lobby_id = peer_id_for_secret_key(&gm_app.store.as_ref().unwrap().host_secret_key().unwrap());

        let mut player_app = AtelierApp {
            user_profiles: UserProfilesStore::open(&player_profiles_path).unwrap(),
            saved_lobbies: SavedLobbiesStore::open(&player_lobbies_path).unwrap(),
            character_vault: CharacterVaultStore::open(&player_vault_path).unwrap(),
            ..Default::default()
        };
        let player_peer_id = player_app.local_peer_id();
        let player_profile_id = player_app.user_profiles.active().id.clone();

        // 0. With incompatible characters (cortex + dnd5e 2024) in Vault, Create from Vault hides them;
        // once a compatible (dnd5e 2014) character exists, clicking Create from Vault auto-binds on ActorUpserted.
        let _incompat_cortex = player_app
            .character_vault
            .create(
                &player_profile_id,
                "Jax",
                "cortex",
                default_pack_selection("cortex").unwrap(),
                5,
            )
            .unwrap()
            .clone();
        let mut sel_2024 = default_pack_selection("dnd5e").unwrap();
        sel_2024.insert(String::from("edition"), vec![String::from("2024")]);
        let _incompat_2024 = player_app
            .character_vault
            .create(&player_profile_id, "Vesper", "dnd5e", sel_2024, 6)
            .unwrap()
            .clone();

        let empty_snap = CampaignSnapshot {
            actors: Vec::new(),
            ..gm_app.snapshot.as_ref().unwrap().clone()
        };
        player_app.pending_join_id = Some(lobby_id.clone());
        player_app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(empty_snap.clone()),
            peers: Vec::new(),
            active_asset: None,
        });
        assert!(player_app.visible_actors().is_empty());

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let empty_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(empty_input.clone(), |ui| {
            egui::Panel::right("player_empty_vault_tab")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    player_app.render_characters_tab(ui);
                });
        });
        let incompat_only_texts = collect_rendered_texts(&ctx.run_ui(empty_input.clone(), |ui| {
            egui::Panel::right("player_empty_vault_tab")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    player_app.render_characters_tab(ui);
                });
        }));
        assert!(
            !incompat_only_texts
                .iter()
                .any(|t| t.contains("Create from Vault")),
            "Create from Vault must stay hidden when only incompatible characters exist"
        );
        assert_eq!(player_app.vault_link_picker_id, None);

        let local_aria = player_app
            .character_vault
            .create(
                &player_profile_id,
                "Aria",
                "dnd5e",
                default_pack_selection("dnd5e").unwrap(),
                10,
            )
            .unwrap()
            .clone();

        let _ = ctx.run_ui(empty_input.clone(), |ui| {
            egui::Panel::right("player_empty_vault_tab")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    player_app.render_characters_tab(ui);
                });
        });
        let btn_out = ctx.run_ui(empty_input, |ui| {
            egui::Panel::right("player_empty_vault_tab")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    player_app.render_characters_tab(ui);
                });
        });
        let btn_pos = btn_out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if t.galley.text().contains("Create from Vault") => {
                    Some(t.pos + egui::vec2(12.0, 6.0))
                }
                _ => None,
            })
            .expect("expected Create from Vault button rect");
        let click_input = |pressed: bool| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            events: vec![
                egui::Event::PointerMoved(btn_pos),
                egui::Event::PointerButton {
                    pos: btn_pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run_ui(click_input(true), |ui| {
            egui::Panel::right("player_empty_vault_tab")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    player_app.render_characters_tab(ui);
                });
        });
        let _ = ctx.run_ui(click_input(false), |ui| {
            egui::Panel::right("player_empty_vault_tab")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    player_app.render_characters_tab(ui);
                });
        });
        assert_eq!(
            player_app.pending_vault_create_link,
            Some((local_aria.id.clone(), String::from("Aria"))),
            "Create from Vault click must trigger even when campaign has no actors yet"
        );
        gm_app.handle_net_event(NetEvent::RemoteCreateActor {
            peer_id: player_peer_id.clone(),
            name: local_aria.name.clone(),
            sheet_json: local_aria.sheet_json.clone(),
            from_vault: true,
        });
        let created_gm_aria = gm_app.snapshot.as_ref().unwrap().actors[0].clone();
        assert!(created_gm_aria.vault_linked);
        assert_eq!(created_gm_aria.rev, 1);

        // Verify GM Characters UI shows the player-linked Vault status badge.
        let gm_ctx = egui::Context::default();
        theme::install(&gm_ctx);
        let gm_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = gm_ctx.run_ui(gm_input.clone(), |ui| {
            egui::Panel::right("gm_linked_view")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    gm_app.render_characters_tab(ui);
                });
        });
        let gm_texts = collect_rendered_texts(&gm_ctx.run_ui(gm_input.clone(), |ui| {
            egui::Panel::right("gm_linked_view")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    gm_app.render_characters_tab(ui);
                });
        }));
        assert!(
            gm_texts.iter().any(|t| t == "Linked (Player Vault)"),
            "missing GM Linked (Player Vault) indicator in {gm_texts:?}"
        );
        player_app.handle_net_event(NetEvent::ClientBroadcast(
            ServerBroadcast::ActorUpserted {
                actor: created_gm_aria.clone(),
            },
        ));
        assert_eq!(
            player_app
                .character_vault
                .get(&local_aria.id)
                .unwrap()
                .sync_status(&lobby_id, created_gm_aria.id, created_gm_aria.rev),
            Some(VaultSyncStatus::Synced)
        );
        let gm_aria = created_gm_aria;

        // 1. Live GM edit while connected & clean -> ActorUpserted auto-pulls into Vault -> Synced.
        let mut gm_live = gm_aria;
        gm_live.sheet_json = atelier_core::character_vault::patch_sheet_value(
            &gm_live.sheet_json,
            "hp",
            serde_json::json!(15),
        )
        .unwrap();
        gm_app.apply_actor_update(gm_live);
        let gm_live_saved = gm_app.snapshot.as_ref().unwrap().actors[0].clone();
        player_app.handle_net_event(NetEvent::ClientBroadcast(
            ServerBroadcast::ActorUpserted {
                actor: gm_live_saved.clone(),
            },
        ));
        assert_eq!(
            player_app
                .character_vault
                .get(&local_aria.id)
                .unwrap()
                .sync_status(&lobby_id, gm_live_saved.id, gm_live_saved.rev),
            Some(VaultSyncStatus::Synced)
        );
        let vault_live_val: serde_json::Value = serde_json::from_str(
            &player_app.character_vault.get(&local_aria.id).unwrap().sheet_json,
        )
        .unwrap();
        assert_eq!(vault_live_val["hp"], 15);

        // 2. Player disconnects -> edits Vault offline (LocalAhead) -> reconnect auto-pushes -> GM fast-forwards -> Synced.
        player_app.leave_lobby();
        let sheet_dex = atelier_core::character_vault::patch_sheet_value(
            &player_app.character_vault.get(&local_aria.id).unwrap().sheet_json,
            "dex",
            serde_json::json!(18),
        )
        .unwrap();
        player_app
            .character_vault
            .update_sheet(&local_aria.id, "Aria", &sheet_dex, 20)
            .unwrap();
        assert_eq!(
            player_app
                .character_vault
                .get(&local_aria.id)
                .unwrap()
                .sync_status(&lobby_id, gm_live_saved.id, gm_live_saved.rev),
            Some(VaultSyncStatus::LocalAhead)
        );

        player_app.pending_join_id = Some(lobby_id.clone());
        player_app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(gm_app.snapshot.as_ref().unwrap().clone()),
            peers: Vec::new(),
            active_asset: None,
        });
        assert!(
            player_app.status_message.contains("submitted 1 linked Vault character(s)"),
            "expected auto-submit status, got {}",
            player_app.status_message
        );

        let linked_draft = player_app.character_vault.get(&local_aria.id).unwrap().clone();
        let link_snap = linked_draft
            .link_for(&lobby_id, gm_live_saved.id)
            .unwrap()
            .clone();
        gm_app.handle_net_event(NetEvent::RemoteSubmitActorDraft {
            peer_id: player_peer_id.clone(),
            nickname: String::from("AriaPlayer"),
            actor_id: gm_live_saved.id,
            base_rev: link_snap.last_synced_rev,
            base_name: link_snap.last_synced_name,
            base_sheet_json: link_snap.last_synced_sheet_json,
            draft_name: linked_draft.name,
            draft_sheet_json: linked_draft.sheet_json,
        });
        assert!(gm_app.pending_draft_conflicts.is_empty());
        let saved_ff = gm_app.snapshot.as_ref().unwrap().actors[0].clone();
        player_app.handle_net_event(NetEvent::ClientBroadcast(
            ServerBroadcast::ActorUpserted {
                actor: saved_ff.clone(),
            },
        ));
        assert_eq!(
            player_app
                .character_vault
                .get(&local_aria.id)
                .unwrap()
                .sync_status(&lobby_id, saved_ff.id, saved_ff.rev),
            Some(VaultSyncStatus::Synced)
        );

        // 3. Offline CampaignAhead: Player disconnects, GM edits hp -> 11 -> reconnect auto-pulls into Vault -> Synced.
        player_app.leave_lobby();
        let mut gm_only_edit = saved_ff;
        gm_only_edit.sheet_json = atelier_core::character_vault::patch_sheet_value(
            &gm_only_edit.sheet_json,
            "hp",
            serde_json::json!(11),
        )
        .unwrap();
        gm_app.apply_actor_update(gm_only_edit);
        player_app.pending_join_id = Some(lobby_id.clone());
        player_app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(gm_app.snapshot.as_ref().unwrap().clone()),
            peers: Vec::new(),
            active_asset: None,
        });
        let camp_after_ahead = gm_app.snapshot.as_ref().unwrap().actors[0].clone();
        assert_eq!(
            player_app
                .character_vault
                .get(&local_aria.id)
                .unwrap()
                .sync_status(&lobby_id, camp_after_ahead.id, camp_after_ahead.rev),
            Some(VaultSyncStatus::Synced)
        );
        let vault_after_ahead: serde_json::Value = serde_json::from_str(
            &player_app.character_vault.get(&local_aria.id).unwrap().sheet_json,
        )
        .unwrap();
        assert_eq!(vault_after_ahead["hp"], 11);

        // 4. Diverged flow: GM changes hp -> 5 (CampaignAhead), Player edits str -> 16 (Diverged) offline -> reconnect auto-submits!
        let mut gm_edit = camp_after_ahead;
        gm_edit.sheet_json = atelier_core::character_vault::patch_sheet_value(
            &gm_edit.sheet_json,
            "hp",
            serde_json::json!(5),
        )
        .unwrap();
        gm_app.apply_actor_update(gm_edit);
        let gm_adv = gm_app.snapshot.as_ref().unwrap().actors[0].clone();

        player_app.leave_lobby();
        let local_str = atelier_core::character_vault::patch_sheet_value(
            &player_app.character_vault.get(&local_aria.id).unwrap().sheet_json,
            "str",
            serde_json::json!(16),
        )
        .unwrap();
        player_app
            .character_vault
            .update_sheet(&local_aria.id, "Aria", &local_str, 30)
            .unwrap();
        player_app.pending_join_id = Some(lobby_id.clone());
        player_app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(gm_app.snapshot.as_ref().unwrap().clone()),
            peers: Vec::new(),
            active_asset: None,
        });
        assert!(player_app
            .pending_vault_pushes
            .contains_key(&(lobby_id.clone(), gm_adv.id)));
        assert_eq!(
            player_app
                .character_vault
                .get(&local_aria.id)
                .unwrap()
                .sync_status(&lobby_id, gm_adv.id, gm_adv.rev),
            Some(VaultSyncStatus::Diverged)
        );

        // Render Characters drawer and verify Syncing... + Diverged/action buttons render cleanly.
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| {
            egui::Panel::right("player_vault_tab")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    player_app.render_characters_tab(ui);
                });
        });
        let drawer_out = ctx.run_ui(input, |ui| {
            egui::Panel::right("player_vault_tab")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    player_app.render_characters_tab(ui);
                });
        });
        let texts = collect_rendered_texts(&drawer_out);
        assert!(
            texts.iter().any(|t| t.contains("Vault Link")),
            "missing Vault Link in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Syncing..."),
            "missing Syncing... badge in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("Push to Campaign")),
            "missing Push to Campaign in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("Pull to Vault")),
            "missing Pull to Vault in {texts:?}"
        );

        // GM processes auto-submitted diverged draft -> MergeThreeWay -> Player synced with hp=5 and str=16.
        let div_char = player_app.character_vault.get(&local_aria.id).unwrap().clone();
        let div_link = div_char.link_for(&lobby_id, gm_adv.id).unwrap().clone();
        gm_app.handle_net_event(NetEvent::RemoteSubmitActorDraft {
            peer_id: player_peer_id.clone(),
            nickname: String::from("AriaPlayer"),
            actor_id: gm_adv.id,
            base_rev: div_link.last_synced_rev,
            base_name: div_link.last_synced_name,
            base_sheet_json: div_link.last_synced_sheet_json,
            draft_name: div_char.name,
            draft_sheet_json: div_char.sheet_json,
        });
        assert_eq!(gm_app.pending_draft_conflicts.len(), 1);
        gm_app.resolve_draft_conflict(gm_adv.id, DraftResolution::MergeThreeWay);
        let merged = gm_app.snapshot.as_ref().unwrap().actors[0].clone();
        let merged_val: serde_json::Value = serde_json::from_str(&merged.sheet_json).unwrap();
        assert_eq!(merged_val["hp"], 5);
        assert_eq!(merged_val["str"], 16);

        player_app.handle_net_event(NetEvent::ClientBroadcast(
            ServerBroadcast::ActorUpserted {
                actor: merged.clone(),
            },
        ));
        assert_eq!(
            player_app
                .character_vault
                .get(&local_aria.id)
                .unwrap()
                .sync_status(&lobby_id, merged.id, merged.rev),
            Some(VaultSyncStatus::Synced)
        );

        // Player unlinks -> GM receives RemoteSetActorVaultLinked(false) and sees "Not linked".
        assert!(player_app.unlink_vault_character(&local_aria.id, merged.id));
        gm_app.handle_net_event(NetEvent::RemoteSetActorVaultLinked {
            peer_id: player_peer_id,
            actor_id: merged.id,
            linked: false,
        });
        assert!(!gm_app.snapshot.as_ref().unwrap().actors[0].vault_linked);
        let _ = gm_ctx.run_ui(gm_input.clone(), |ui| {
            egui::Panel::right("gm_linked_view")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    gm_app.render_characters_tab(ui);
                });
        });
        let gm_unlinked_texts = collect_rendered_texts(&gm_ctx.run_ui(gm_input, |ui| {
            egui::Panel::right("gm_linked_view")
                .exact_size(320.0)
                .show_inside(ui, |ui| {
                    gm_app.render_characters_tab(ui);
                });
        }));
        assert!(gm_unlinked_texts.iter().any(|t| t == "Not linked"));

        drop(player_app);
        drop(gm_app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_actions_require_confirmation_and_cancel_preserves_state() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("rpg_atelier_del_confirm_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let camp_path = dir.join("confirm.sqlite");

        let mut app = AtelierApp {
            saved_campaigns: SavedCampaignsStore::open(dir.join("saved_campaigns.json")).unwrap(),
            campaign_name_input: String::from("Confirm Gate"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: camp_path.display().to_string(),
            new_actor_name: String::from("Vesper"),
            launcher_role: Some(LauncherRole::Gm),
            ..Default::default()
        };
        app.create_campaign();
        app.create_actor();
        assert_eq!(app.snapshot.as_ref().unwrap().actors.len(), 1);
        app.drawer_tab = DrawerTab::Characters;

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
        let click = |pos: egui::Pos2| egui::RawInput {
            screen_rect: Some(screen),
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };

        let mut trash_rect = None;
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                app.render_ui(ui);
                trash_rect = ui
                    .ctx()
                    .memory(|m| m.area_rect(egui::Id::new("session_panel")));
            },
        );
        // Locate Delete character icon text in rendered shapes.
        let idle_out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        fn find_glyph(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
            for cs in shapes {
                match &cs.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == needle => {
                        return Some(t.visual_bounding_rect().center());
                    }
                    egui::epaint::Shape::Vec(inner) => {
                        for s in inner {
                            if let egui::epaint::Shape::Text(t) = s {
                                if t.galley.text() == needle {
                                    return Some(t.visual_bounding_rect().center());
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        let trash_pos = find_glyph(&idle_out.shapes, icons::TRASH);
        let trash_pos = trash_pos.expect("expected delete character trash icon in Characters tab");

        // 1. Clicking trash opens confirmation modal WITHOUT deleting actor.
        let _ = ctx.run_ui(click(trash_pos), |ui| app.render_ui(ui));
        let modal_out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        assert!(app.pending_delete.is_some());
        assert_eq!(app.snapshot.as_ref().unwrap().actors.len(), 1);
        let modal_texts = collect_rendered_texts(&modal_out);
        assert!(modal_texts.iter().any(|t| t.contains("Confirm Delete")));
        assert!(modal_texts.iter().any(|t| t.contains("Delete character")));

        // 2. Clicking Cancel dismisses modal and keeps Vesper intact.
        let cancel_pos = find_glyph(&modal_out.shapes, "Cancel").expect("missing Cancel button");
        let _ = ctx.run_ui(click(cancel_pos), |ui| app.render_ui(ui));
        assert!(app.pending_delete.is_none());
        assert_eq!(app.snapshot.as_ref().unwrap().actors.len(), 1);
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );

        // 3. Open modal again and click Confirm Delete -> removes Vesper.
        let _ = ctx.run_ui(click(trash_pos), |ui| app.render_ui(ui));
        let modal_out2 = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        assert!(app.pending_delete.is_some());
        let confirm_pos = find_glyph(&modal_out2.shapes, &format!("{} Confirm Delete", icons::TRASH))
            .or_else(|| {
                collect_shape_text_rects(&modal_out2.shapes)
                    .into_iter()
                    .find(|(t, _)| t.contains("Confirm Delete"))
                    .map(|(_, r)| r.center())
            })
            .expect("missing Confirm Delete button");
        let _ = ctx.run_ui(click(confirm_pos), |ui| app.render_ui(ui));
        assert!(app.pending_delete.is_none());
        assert!(app.snapshot.as_ref().unwrap().actors.is_empty());

        // 4. Close campaign and verify saved campaign Remove also prompts before removing.
        app.close_campaign();
        assert_eq!(app.saved_campaigns.list().len(), 1);
        let launcher_out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        let remove_pos = collect_shape_text_rects(&launcher_out.shapes)
            .into_iter()
            .find(|(t, _)| t.contains("Remove"))
            .map(|(_, r)| r.center())
            .expect("missing saved campaign Remove button");
        let _ = ctx.run_ui(click(remove_pos), |ui| app.render_ui(ui));
        let modal_camp = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| app.render_ui(ui),
        );
        assert!(app.pending_delete.is_some());
        assert_eq!(app.saved_campaigns.list().len(), 1);
        let camp_texts = collect_rendered_texts(&modal_camp);
        assert!(camp_texts.iter().any(|t| t.contains("Remove saved campaign")));

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    fn collect_shape_text_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        fn visit(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::epaint::Shape::Text(t) => {
                    let s = t.galley.text();
                    if !s.is_empty() {
                        out.push((s.to_string(), t.visual_bounding_rect()));
                    }
                }
                egui::epaint::Shape::Vec(inner) => {
                    for child in inner {
                        visit(child, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            visit(&cs.shape, &mut out);
        }
        out
    }

    #[test]
    fn cortex_distinctions_render_grouped_in_visual_blocks() {
        let mut selection = default_pack_selection("cortex").unwrap();
        selection.insert(String::from("distinctions_mode"), vec![String::from("rated")]);
        let (pack, _, _) =
            atelier_core::system_pack::assemble_pack("cortex", &selection).unwrap();
        let mut sheet = pack.default_sheet();
        let derived = pack.evaluate_derived_values(&sheet).unwrap();
        let dist_sec = pack
            .manifest
            .sections
            .iter()
            .find(|s| s.id == "distinctions")
            .unwrap();

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360.0, 900.0),
                )),
                ..Default::default()
            },
            |ui| {
                egui::Panel::right("cortex_group_test")
                    .exact_size(340.0)
                    .show_inside(ui, |ui| {
                        render_section_fields(
                            ui,
                            "cortex_grp",
                            1,
                            &dist_sec.fields,
                            &derived,
                            &mut sheet,
                            true,
                            &mut false,
                            &mut None,
                        );
                    });
            },
        );

        let block_rects: Vec<egui::Rect> = out
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::epaint::Shape::Rect(r)
                    if r.fill == theme::BG_CARD
                        && r.rect.width() > 200.0
                        && r.rect.height() > 60.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            block_rects.len(),
            3,
            "Expected 3 visual group blocks for 3 Cortex distinctions, got {block_rects:?}"
        );

        let text_rects = collect_shape_text_rects(&out.shapes);
        let d1_sfx = text_rects
            .iter()
            .find(|(t, _)| t == "Distinction 1 SFX")
            .map(|(_, r)| r.center())
            .expect("missing Distinction 1 SFX");
        let d2_sfx = text_rects
            .iter()
            .find(|(t, _)| t == "Distinction 2 SFX")
            .map(|(_, r)| r.center())
            .expect("missing Distinction 2 SFX");
        assert!(block_rects[0].contains(d1_sfx));
        assert!(!block_rects[0].contains(d2_sfx));
        assert!(block_rects[1].contains(d2_sfx));
    }

    #[test]
    fn hud_overlays_remain_non_overlapping_across_resize_sweep() {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "rpg_atelier_resize_sweep_{}.sqlite",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut app = AtelierApp {
            campaign_name_input: String::from("Resize Sweep Campaign"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: path.display().to_string(),
            ..Default::default()
        };
        app.create_campaign();

        for w in (900..=1360).step_by(20) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w as f32, 760.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                let canvas_rect = egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2((w as f32) - 340.0, 760.0),
                );
                app.render_hud_overlays(ui.ctx(), canvas_rect);
            });
            let left_rect = ctx
                .memory(|m| m.area_rect(egui::Id::new("hud_top_left")))
                .unwrap();
            let right_rect = ctx
                .memory(|m| m.area_rect(egui::Id::new("hud_top_right")))
                .unwrap();
            let dice_rect = ctx
                .memory(|m| m.area_rect(egui::Id::new("hud_dice_log_bar")))
                .unwrap();
            assert!(!left_rect.intersects(right_rect), "overlap at width {w}");
            assert!(!dice_rect.intersects(left_rect), "dice/left overlap at width {w}");
            assert!(!dice_rect.intersects(right_rect), "dice/right overlap at width {w}");
        }

        drop(app);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn async_map_import_decodes_off_thread_uploads_once_and_respects_cancel() {
        let dir = std::env::temp_dir().join(format!("atelier_async_map_import_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("async_map.sqlite");

        let img_a = image::RgbaImage::from_pixel(160, 90, image::Rgba([30, 140, 110, 255]));
        let mut png_a = Vec::new();
        img_a
            .write_to(&mut std::io::Cursor::new(&mut png_a), image::ImageFormat::Png)
            .unwrap();
        let map_a_path = dir.join("river_crossing.png");
        fs::write(&map_a_path, &png_a).unwrap();

        let img_b = image::RgbaImage::from_pixel(64, 64, image::Rgba([140, 50, 40, 255]));
        let mut png_b = Vec::new();
        img_b
            .write_to(&mut std::io::Cursor::new(&mut png_b), image::ImageFormat::Png)
            .unwrap();

        let mut app = AtelierApp {
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_name_input: String::from("Async Maps"),
            campaign_path_input: db_path.display().to_string(),
            ..Default::default()
        };
        app.create_campaign();
        assert_eq!(app.snapshot.as_ref().unwrap().scenes.len(), 1);

        // Start async map import from path: pending state is active before poll completes.
        app.add_map_from_path(&map_a_path, MapKind::Zone);
        assert!(app.is_importing_map());

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while app.is_importing_map() && std::time::Instant::now() < deadline {
            app.poll_async_loads();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!app.is_importing_map(), "async map import timed out");
        assert!(!app.is_decoding_map_texture());

        let snap = app.snapshot.as_ref().unwrap();
        assert_eq!(snap.scenes.len(), 2);
        let active_scene = snap.active_scene().unwrap();
        assert_eq!(active_scene.name, "river_crossing");
        let hash = active_scene.map_asset_hash.clone().unwrap();
        assert!(app.store.as_ref().unwrap().load_asset(&hash).unwrap().is_some());
        assert!(app.ready_decoded_map.is_some());

        // Single-decode pipeline populates GPU textures on render_ui without spawning pending_map_decode.
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| app.render_ui(ui));
        assert!(!app.is_decoding_map_texture());
        assert_eq!(
            app.canvas.map_texture.as_ref().map(|t| t.hash.as_str()),
            Some(hash.as_str())
        );
        assert!(app.canvas.map_thumbnails.contains_key(&hash));

        // Cancelling an in-flight import bumps generation so stale worker results are ignored.
        app.add_map_bytes(&png_b, "cancelled.png", MapKind::World, Some("Cancelled"));
        assert!(app.is_importing_map());
        app.cancel_map_import();
        assert!(!app.is_importing_map());
        assert_eq!(app.status_message, "Map import cancelled.");
        std::thread::sleep(std::time::Duration::from_millis(30));
        app.poll_async_loads();
        assert_eq!(app.snapshot.as_ref().unwrap().scenes.len(), 2);

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn role_header_places_change_role_top_left_and_compendium_actions_right() {
        let ctx = egui::Context::default();
        theme::install(&ctx);

        for (role, role_label) in [
            (LauncherRole::Gm, "Role: Game Master"),
            (LauncherRole::Player, "Role: Player / Co-GM"),
        ] {
            for size in [egui::vec2(1280.0, 800.0), egui::vec2(420.0, 700.0)] {
                let mut app = AtelierApp {
                    launcher_role: Some(role),
                    ..Default::default()
                };
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
                let out = ctx.run_ui(input, |ui| app.render_ui(ui));
                let rects = collect_shape_text_rects(&out.shapes);

                let change_rect = rects
                    .iter()
                    .find(|(t, _)| t.contains("Change Role"))
                    .map(|(_, r)| *r)
                    .expect("missing Change Role");
                let role_rect = rects
                    .iter()
                    .find(|(t, _)| t == role_label)
                    .map(|(_, r)| *r)
                    .expect("missing Role label");
                let comp_rect = rects
                    .iter()
                    .find(|(t, _)| t.contains("Compendiums"))
                    .map(|(_, r)| *r)
                    .expect("missing Compendiums button");
                let browser_rect = rects
                    .iter()
                    .find(|(t, _)| t.contains("Browser"))
                    .map(|(_, r)| *r)
                    .expect("missing Browser button");

                assert!(
                    change_rect.center().x < role_rect.center().x,
                    "Change Role ({change_rect:?}) should be to the left of {role_label} ({role_rect:?}) at {size:?}"
                );
                assert!(
                    comp_rect.max.x <= size.x + 1.0 && browser_rect.max.x <= size.x + 1.0,
                    "header buttons should stay within viewport {size:?}"
                );
                if size.x >= 560.0 {
                    assert!(
                        role_rect.max.x < comp_rect.min.x && comp_rect.max.x < browser_rect.min.x,
                        "wide header should keep Compendiums/Browser right-aligned: role={role_rect:?}, comp={comp_rect:?}, browser={browser_rect:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn launcher_menus_adapt_across_narrow_standard_and_wide_viewports() {
        let dir = std::env::temp_dir().join(format!("atelier_responsive_ui_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let camp_path = dir.join("campaign.sqlite");

        let ctx = egui::Context::default();
        theme::install(&ctx);

        let mut app = AtelierApp {
            saved_campaigns: SavedCampaignsStore::open(dir.join("saved_campaigns.json")).unwrap(),
            saved_lobbies: SavedLobbiesStore::open(dir.join("saved_lobbies.json")).unwrap(),
            ..Default::default()
        };
        app.saved_campaigns
            .upsert(String::from("West Marches"), &camp_path, 1)
            .unwrap();
        let _ = app
            .saved_lobbies
            .upsert("atelier1:demo_lobby_0001", "Citadel", "Aria", 10);

        // Role selector stacks vertically on narrow screens and aligns side-by-side on wider viewports.
        for size in [
            egui::vec2(420.0, 700.0),
            egui::vec2(1024.0, 768.0),
            egui::vec2(1920.0, 1080.0),
        ] {
            app.launcher_role = None;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
            let out = ctx.run_ui(input, |ui| app.render_ui(ui));
            let rects = collect_shape_text_rects(&out.shapes);
            let gm_title = rects
                .iter()
                .find(|(t, _)| t.ends_with(" Game Master"))
                .map(|(_, r)| *r)
                .expect("missing Game Master card");
            let player_title = rects
                .iter()
                .find(|(t, _)| t.ends_with(" Player / Co-GM"))
                .map(|(_, r)| *r)
                .expect("missing Player card");

            if size.x < 640.0 {
                assert!(
                    player_title.min.y > gm_title.max.y,
                    "narrow role cards should stack vertically at {size:?}: gm={gm_title:?}, player={player_title:?}"
                );
                assert!(
                    gm_title.max.x <= size.x && player_title.max.x <= size.x,
                    "narrow role cards exceeded viewport width at {size:?}"
                );
            } else {
                assert!(
                    player_title.min.x > gm_title.max.x,
                    "wide role cards should sit side-by-side at {size:?}: gm={gm_title:?}, player={player_title:?}"
                );
            }

            if size.x >= 1920.0 {
                let wide_card = out.shapes.iter().any(|cs| match &cs.shape {
                    egui::epaint::Shape::Rect(r) => r.rect.width() > 900.0,
                    _ => false,
                });
                assert!(
                    wide_card,
                    "launcher content should expand wider than legacy 820px cap at 1920x1080"
                );
            }

            // Smoke render both role menus across all 3 sizes to ensure zero panics/overflows.
            for role in [LauncherRole::Gm, LauncherRole::Player] {
                app.launcher_role = Some(role);
                let role_input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                let _ = ctx.run_ui(role_input, |ui| app.render_ui(ui));
            }
        }

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gm_and_player_vaults_are_separate_support_cross_transfer_and_selector_never_overlaps_duplicate()
    {
        let dir = std::env::temp_dir().join(format!(
            "atelier_gm_player_vault_sep_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let vault_path = dir.join("vault.json");

        let mut app = AtelierApp {
            character_vault: CharacterVaultStore::open(&vault_path).unwrap(),
            ..Default::default()
        };
        let player_id = app.user_profiles.active().id.clone();

        let gm_char = app
            .character_vault
            .create(
                GM_VAULT_PROFILE_ID,
                "Archmage Vane",
                "dnd5e",
                default_pack_selection("dnd5e").unwrap(),
                10,
            )
            .unwrap()
            .clone();
        let mut gm_sheet = atelier_core::character_vault::patch_sheet_value(
            &gm_char.sheet_json,
            "level",
            serde_json::json!(7),
        )
        .unwrap();
        gm_sheet = atelier_core::character_vault::patch_sheet_value(
            &gm_sheet,
            "class_name",
            serde_json::json!("Wizard"),
        )
        .unwrap();
        gm_sheet = atelier_core::character_vault::patch_sheet_value(
            &gm_sheet,
            "race",
            serde_json::json!("High Elf"),
        )
        .unwrap();
        app.character_vault
            .update_sheet(&gm_char.id, "Archmage Vane", &gm_sheet, 15)
            .unwrap();

        let player_char = app
            .character_vault
            .create(
                &player_id,
                "Kaelen the Bold",
                "dnd5e",
                default_pack_selection("dnd5e").unwrap(),
                20,
            )
            .unwrap()
            .clone();

        let ctx = egui::Context::default();
        theme::install(&ctx);

        // 1. GM Vault renders searchable list showing name, system, and sheet metadata + Edit/Delete.
        app.launcher_role = Some(LauncherRole::Gm);
        app.local_vault_view_open = true;
        app.local_vault_editing = false;
        for size in [egui::vec2(420.0, 700.0), egui::vec2(1280.0, 800.0)] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
            let list_out = ctx.run_ui(input, |ui| app.render_ui(ui));
            let list_texts = collect_rendered_texts(&list_out);
            assert!(list_texts.iter().any(|t| t.contains("GM Character Vault")));
            assert!(list_texts.iter().any(|t| t.contains("Archmage Vane")));
            assert!(list_texts.iter().any(|t| t.contains("D&D 5e · 2014")));
            assert!(
                list_texts
                    .iter()
                    .any(|t| t.contains("Lvl 7") && t.contains("High Elf") && t.contains("Wizard")),
                "expected summary with Lvl 7 / High Elf / Wizard in {list_texts:?}"
            );
            assert!(!list_texts.iter().any(|t| t.contains("Kaelen the Bold")));
            assert!(list_texts.iter().any(|t| t.ends_with(" Edit")));
            assert!(list_texts.iter().any(|t| t.ends_with(" Delete")));

            let rects = collect_shape_text_rects(&list_out.shapes);
            let edit_rect = rects
                .iter()
                .find(|(t, _)| t.ends_with(" Edit"))
                .map(|(_, r)| *r)
                .expect("missing Edit button");
            let del_rect = rects
                .iter()
                .find(|(t, _)| t.ends_with(" Delete"))
                .map(|(_, r)| *r)
                .expect("missing Delete button");
            assert!(
                !edit_rect.intersects(del_rect),
                "Edit and Delete overlapped at {size:?}: {edit_rect:?} vs {del_rect:?}"
            );
        }

        // Search filter hides unmatched characters cleanly.
        app.local_vault_search = String::from("Rogue");
        let search_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(search_input.clone(), |ui| app.render_ui(ui));
        let empty_out = ctx.run_ui(search_input.clone(), |ui| app.render_ui(ui));
        assert!(
            collect_rendered_texts(&empty_out)
                .iter()
                .any(|t| t == "No characters match your search.")
        );
        app.local_vault_search.clear();

        // 2. Edit view shows Back to List, Duplicate, Export to Player Vault, and Delete without overlap.
        app.local_vault_editing = true;
        let _ = ctx.run_ui(search_input.clone(), |ui| app.render_ui(ui));
        let edit_out = ctx.run_ui(search_input.clone(), |ui| app.render_ui(ui));
        let edit_texts = collect_rendered_texts(&edit_out);
        assert!(edit_texts.iter().any(|t| t.contains("Back to List")));
        assert!(edit_texts.iter().any(|t| t.contains("Duplicate")));
        assert!(edit_texts.iter().any(|t| t.contains("Export to Player Vault")));
        app.local_vault_editing = false;

        // 3. Cross-vault Import modal renders full-screen darkened overlay listing the other vault's characters.
        app.local_vault_importing = true;
        let _ = ctx.run_ui(search_input.clone(), |ui| app.render_ui(ui));
        let modal_out = ctx.run_ui(search_input, |ui| app.render_ui(ui));
        let overlay_rect = ctx
            .memory(|m| m.area_rect(egui::Id::new("vault_import_modal_overlay")))
            .expect("full-screen vault import overlay rect");
        assert_eq!(overlay_rect.size(), egui::vec2(1280.0, 800.0));
        let modal_texts = collect_rendered_texts(&modal_out);
        assert!(modal_texts.iter().any(|t| t.contains("Import from Player Vault")));
        assert!(modal_texts.iter().any(|t| t.contains("Kaelen the Bold")));
        assert!(modal_texts.iter().any(|t| t.ends_with(" Import")));
        app.local_vault_importing = false;

        // 4. Player Vault renders only Player characters + Export to GM Vault.
        app.select_launcher_role(LauncherRole::Player);
        app.local_vault_view_open = true;
        let p_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(p_input.clone(), |ui| app.render_ui(ui));
        let p_out = ctx.run_ui(p_input, |ui| app.render_ui(ui));
        let p_texts = collect_rendered_texts(&p_out);
        assert!(p_texts.iter().any(|t| t.contains("Kaelen the Bold")));
        assert!(!p_texts.iter().any(|t| t.contains("Archmage Vane")));

        // 5. Cross-vault copy GM -> Player and Player -> GM produces independent copies.
        let exported = app
            .character_vault
            .copy_to_profile(&gm_char.id, &player_id, 30)
            .unwrap()
            .clone();
        assert_ne!(exported.id, gm_char.id);
        assert_eq!(app.character_vault.list_for_profile(&player_id).len(), 2);

        let imported = app
            .character_vault
            .copy_to_profile(&player_char.id, GM_VAULT_PROFILE_ID, 40)
            .unwrap()
            .clone();
        assert_ne!(imported.id, player_char.id);
        assert_eq!(app.character_vault.list_for_profile(GM_VAULT_PROFILE_ID).len(), 2);

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dndbeyond_import_modal_reviews_switches_edition_and_saves_to_vault() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_ddb_import_ui_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let profiles_path = dir.join("user_profiles.json");
        let vault_path = dir.join("character_vault.json");

        let mut app = AtelierApp {
            user_profiles: UserProfilesStore::open(&profiles_path).unwrap(),
            character_vault: CharacterVaultStore::open(&vault_path).unwrap(),
            ..Default::default()
        };
        app.select_launcher_role(LauncherRole::Player);
        app.local_vault_view_open = true;
        app.open_dndbeyond_import_modal();
        assert!(app.dndbeyond_modal_open);

        let payload = serde_json::json!({
            "success": true,
            "data": {
                "name": "Rowan",
                "baseHitPoints": 18,
                "preferences": { "use2024Rules": true },
                "species": { "fullName": "Highfolk" },
                "classes": [{ "level": 3, "isStartingClass": true, "definition": { "name": "Vanguard", "hitDice": 10, "isLegacy": false } }],
                "stats": [
                    { "id": 1, "value": 16 },
                    { "id": 2, "value": 14 },
                    { "id": 3, "value": 14 },
                    { "id": 4, "value": 10 },
                    { "id": 5, "value": 12 },
                    { "id": 6, "value": 9 }
                ],
                "modifiers": {
                    "class": [
                        { "type": "proficiency", "subType": "athletics", "isGranted": false },
                        { "type": "advantage", "subType": "perception" }
                    ]
                }
            }
        });
        assert!(app.import_dndbeyond_json_bytes(
            payload.to_string().as_bytes(),
            "rowan.json"
        ));
        assert!(app.dndbeyond_review.is_some());

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let out = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let texts = collect_rendered_texts(&out);
        assert!(
            texts.iter().any(|t| t.contains("Import from D&D Beyond")),
            "missing modal title in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Detected: D&D 5.5e (2024)"),
            "missing detected edition in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Level 3"),
            "missing stat preview in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("Skills: Athletics")),
            "missing mapped skills preview in {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("advantage: perception")),
            "missing warning summary in {texts:?}"
        );

        app.dndbeyond_review.as_mut().unwrap().edition = String::from("2014");
        assert!(app.save_dndbeyond_review_to_vault());
        assert!(!app.dndbeyond_modal_open);

        let profile_id = app.user_profiles.active().id.clone();
        let saved = app.character_vault.list_for_profile(&profile_id);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "Rowan");
        assert_eq!(saved[0].edition.as_deref(), Some("2014"));
        let saved_sheet: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&saved[0].sheet_json).unwrap();
        assert_eq!(
            saved_sheet.get("prof_athletics").and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(
            app.local_vault_selected_id.as_deref(),
            Some(saved[0].id.as_str())
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn maps_popup_shows_async_processing_entry_and_surfaces_import_errors() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_test_maps_popup_async_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("campaign.sqlite");

        let mut app = AtelierApp {
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_name_input: String::from("Async Map Popup"),
            campaign_path_input: db_path.display().to_string(),
            ..Default::default()
        };
        app.create_campaign();
        app.maps_popup_open = true;
        let active_scene_id = app.snapshot.as_ref().unwrap().active_scene_id.unwrap();

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };

        // 1. In-flight AddScene renders a processing card inside World Maps without empty-state copy.
        let (tx, rx) = std::sync::mpsc::channel();
        app.map_import_gen += 1;
        let gen = app.map_import_gen;
        app.pending_map_import = Some(PendingMapImport {
            gen,
            display_name: String::from("Huge Continent"),
            map_kind: MapKind::World,
            replace_scene_id: None,
            stage: Arc::new(std::sync::atomic::AtomicU8::new(
                MapImportStage::Resizing as u8,
            )),
            rx,
        });
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let add_out = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let add_texts = collect_rendered_texts(&add_out);
        assert!(add_texts.iter().any(|t| t == "Huge Continent"));
        assert!(add_texts.iter().any(|t| t.contains("World Map • Resizing map...")));
        assert!(add_texts.iter().any(|t| t == "Cancel"));
        assert!(!add_texts.iter().any(|t| t == "No World Maps added yet."));

        // 2. Worker failure clears pending entry and renders the error banner inside the maps popup.
        tx.send(MapImportMessage {
            gen,
            source_label: String::from("huge.png"),
            target: MapImportTarget::AddScene {
                map_kind: MapKind::World,
                custom_name: Some(String::from("Huge Continent")),
            },
            outcome: Err(String::from("Map import error: Memory limit exceeded")),
        })
        .unwrap();
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let err_out = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let err_texts = collect_rendered_texts(&err_out);
        assert!(
            err_texts
                .iter()
                .any(|t| t == "Map import error: Memory limit exceeded")
        );
        assert!(err_texts.iter().any(|t| t == "Dismiss"));

        // 3. In-flight ReplaceActiveScene annotates the target scene card with its live stage.
        let (_tx2, rx2) = std::sync::mpsc::channel();
        app.map_import_gen += 1;
        app.pending_map_import = Some(PendingMapImport {
            gen: app.map_import_gen,
            display_name: app.snapshot.as_ref().unwrap().scenes[0].name.clone(),
            map_kind: app.snapshot.as_ref().unwrap().scenes[0].map_kind,
            replace_scene_id: Some(active_scene_id),
            stage: Arc::new(std::sync::atomic::AtomicU8::new(
                MapImportStage::Encoding as u8,
            )),
            rx: rx2,
        });
        let _ = ctx.run_ui(input.clone(), |ui| app.render_ui(ui));
        let replace_out = ctx.run_ui(input, |ui| app.render_ui(ui));
        let replace_texts = collect_rendered_texts(&replace_out);
        assert!(
            replace_texts
                .iter()
                .any(|t| t.contains("Processing: Encoding map..."))
        );

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_player_restores_scene_camera_on_join_and_scene_switch() {
        let mut app = AtelierApp::default();
        let scene1 = SceneRecord {
            id: 1,
            name: String::from("Citadel"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Square,
            grid_size: 64.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            map_asset_hash: None,
            camera_center_x: Some(640.0),
            camera_center_y: Some(420.0),
            camera_zoom: Some(1.75),
        };
        let scene2 = SceneRecord {
            id: 2,
            name: String::from("Wilderness"),
            map_kind: MapKind::World,
            grid_kind: GridKind::None,
            grid_size: 64.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 5.0,
            unit_label: String::from("mi"),
            map_asset_hash: None,
            camera_center_x: Some(120.0),
            camera_center_y: Some(90.0),
            camera_zoom: Some(0.6),
        };
        let snap = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Remote Table"),
                system_id: String::from(DEFAULT_SYSTEM_ID),
                created_at: 1,
            },
            active_scene_id: Some(1),
            scenes: vec![scene1, scene2.clone()],
            tokens: vec![],
            actors: vec![],
            log_entries: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
        };

        // 1. Joining via ClientConnected restores active scene camera position and zoom.
        app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(snap),
            peers: vec![],
            active_asset: None,
        });
        assert!((app.canvas.camera.center.x - 640.0).abs() < 1e-3);
        assert!((app.canvas.camera.center.y - 420.0).abs() < 1e-3);
        assert!((app.canvas.camera.zoom - 1.75).abs() < 1e-3);

        // 2. Receiving SceneUpdated for another scene restores that scene's saved camera.
        app.handle_net_event(NetEvent::ClientBroadcast(ServerBroadcast::SceneUpdated {
            scene: scene2.clone(),
            active_asset: None,
        }));
        assert!((app.canvas.camera.center.x - 120.0).abs() < 1e-3);
        assert!((app.canvas.camera.center.y - 90.0).abs() < 1e-3);
        assert!((app.canvas.camera.zoom - 0.6).abs() < 1e-3);

        // 3. Same-scene metadata update preserves player's current pan/zoom.
        app.canvas.camera.center = egui::vec2(500.0, 500.0);
        app.canvas.camera.zoom = 1.25;
        let mut renamed_scene2 = scene2;
        renamed_scene2.name = String::from("Wilderness North");
        app.handle_net_event(NetEvent::ClientBroadcast(ServerBroadcast::SceneUpdated {
            scene: renamed_scene2,
            active_asset: None,
        }));
        assert!((app.canvas.camera.center.x - 500.0).abs() < 1e-3);
        assert!((app.canvas.camera.center.y - 500.0).abs() < 1e-3);
        assert!((app.canvas.camera.zoom - 1.25).abs() < 1e-3);

        // 4. Joining scene without saved camera centers automatically once AssetReady texture uploads.
        let img = image::RgbaImage::from_pixel(240, 160, image::Rgba([30, 80, 120, 255]));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let prepared = atelier_core::assets::prepare_map_image(&png).unwrap();
        let hash = prepared.hash.clone();
        let snap_no_cam = CampaignSnapshot {
            metadata: CampaignMetadata {
                id: 1,
                name: String::from("Uncentered Map"),
                system_id: String::from(DEFAULT_SYSTEM_ID),
                created_at: 1,
            },
            active_scene_id: Some(3),
            scenes: vec![SceneRecord {
                id: 3,
                name: String::from("Vault"),
                map_kind: MapKind::Zone,
                grid_kind: GridKind::Square,
                grid_size: 64.0,
                grid_offset_x: 0.0,
                grid_offset_y: 0.0,
                unit_per_cell: 5.0,
                unit_label: String::from("ft"),
                map_asset_hash: Some(hash.clone()),
                camera_center_x: None,
                camera_center_y: None,
                camera_zoom: None,
            }],
            tokens: vec![],
            actors: vec![],
            log_entries: vec![],
            system_config: None,
            opposition_queue: vec![],
            compendium_snapshots: vec![],
        };
        app.handle_net_event(NetEvent::ClientConnected {
            snapshot: Box::new(snap_no_cam),
            peers: vec![],
            active_asset: None,
        });
        assert_eq!(app.pending_camera_center_scene_id, Some(3));
        app.handle_net_event(NetEvent::AssetReady {
            hash,
            bytes: prepared.data,
        });

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while app.canvas.map_texture.is_none() && std::time::Instant::now() < deadline {
            let _ = ctx.run_ui(input.clone(), |ui| app.sync_active_map_texture(ui.ctx()));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(app.canvas.map_texture.is_some());
        assert_eq!(app.pending_camera_center_scene_id, None);
        assert!((app.canvas.camera.center.x - 120.0).abs() < 1e-3);
        assert!((app.canvas.camera.center.y - 80.0).abs() < 1e-3);
    }

    #[test]
    fn dndbeyond_import_cancel_ignores_late_fetch_and_rejects_bad_json() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_ddb_cancel_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let profiles_path = dir.join("user_profiles.json");
        let vault_path = dir.join("character_vault.json");

        let mut app = AtelierApp {
            user_profiles: UserProfilesStore::open(&profiles_path).unwrap(),
            character_vault: CharacterVaultStore::open(&vault_path).unwrap(),
            ..Default::default()
        };
        app.select_launcher_role(LauncherRole::Player);
        app.open_dndbeyond_import_modal();

        // Reject broken local JSON without creating a partial character.
        assert!(!app.import_dndbeyond_json_bytes(b"{not-valid-json", "broken.json"));
        assert!(app.dndbeyond_error.is_some());
        assert!(app.dndbeyond_review.is_none());
        let profile_id = app.user_profiles.active().id.clone();
        assert!(app.character_vault.list_for_profile(&profile_id).is_empty());

        // Stale fetch message from an older generation is ignored after cancel.
        let gen_before = app.dndbeyond_fetch_gen;
        app.cancel_dndbeyond_fetch();
        assert!(app.dndbeyond_fetch_gen > gen_before);
        let parsed = parse_dndbeyond_json(br#"{"name":"Late","stats":[{"id":1,"value":12}]}"#)
            .unwrap();
        app.apply_dndbeyond_fetch_message(DndBeyondFetchMessage {
            gen: gen_before,
            outcome: Ok(parsed),
        });
        assert!(app.dndbeyond_review.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn offline_character_owner_displays_saved_player_name_instead_of_uuid() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_owner_name_ui_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("campaign.sqlite");

        let alice_peer_id = String::from("0123456789abcdef0123456789abcdef");
        let bob_peer_id = String::from("fedcba9876543210fedcba9876543210");

        let mut app = AtelierApp {
            campaign_name_input: String::from("Owner Display"),
            campaign_system_id: Some(String::from("dnd5e")),
            campaign_path_input: db_path.display().to_string(),
            ..Default::default()
        };
        app.create_campaign();
        app.handle_net_event(NetEvent::PeerListUpdated {
            peers: vec![PeerInfo {
                id: alice_peer_id.clone(),
                nickname: String::from("Alice"),
                is_gm: false,
                accent_color: String::from("#3b82f6"),
            }],
        });
        app.handle_net_event(NetEvent::RemoteCreateActor {
            peer_id: alice_peer_id.clone(),
            name: String::from("Seraphina"),
            sheet_json: String::from("{}"),
            from_vault: false,
        });
        // Legacy character missing owner_name falls back to shortened peer ID until peer reconnects.
        let bob_actor = app
            .store
            .as_ref()
            .unwrap()
            .create_actor("Garrick", Some(&bob_peer_id), "{}")
            .unwrap();
        app.snapshot.as_mut().unwrap().actors.push(bob_actor.clone());
        let bob_actor_id = bob_actor.id;
        drop(app);

        let mut reopened = AtelierApp::default();
        reopened.open_campaign_at(&db_path);
        reopened.wait_for_campaign_load();
        reopened.drawer_open = true;
        reopened.drawer_tab = DrawerTab::Characters;

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let collect_texts = |out: egui::FullOutput| -> Vec<String> {
            let mut texts = Vec::new();
            let mut stack: Vec<&egui::epaint::Shape> =
                out.shapes.iter().map(|c| &c.shape).collect();
            while let Some(shape) = stack.pop() {
                match shape {
                    egui::epaint::Shape::Vec(inner) => stack.extend(inner.iter()),
                    egui::epaint::Shape::Text(t) => texts.push(t.galley.text().to_string()),
                    _ => {}
                }
            }
            texts
        };

        // Alice's character renders "Alice" offline instead of her shortened peer UUID.
        let alice_id = reopened.snapshot.as_ref().unwrap().actors[0].id;
        reopened.selected_actor_id = Some(alice_id);
        let alice_texts = collect_texts(ctx.run_ui(input.clone(), |ui| reopened.render_ui(ui)));
        assert!(alice_texts.iter().any(|t| t == "(D&D 5e)"));
        assert!(alice_texts.iter().any(|t| t == "Alice"));
        assert!(!alice_texts
            .iter()
            .any(|t| t.contains(&shorten_lobby_id(&alice_peer_id))));

        // Legacy actor without owner_name hides raw UUID and shows "Unknown Player" until Bob reconnects cleanly.
        reopened.selected_actor_id = Some(bob_actor_id);
        let legacy_texts = collect_texts(ctx.run_ui(input.clone(), |ui| reopened.render_ui(ui)));
        assert!(legacy_texts.iter().any(|t| t == "Unknown Player"));
        assert!(!legacy_texts
            .iter()
            .any(|t| t.contains(&shorten_lobby_id(&bob_peer_id))));

        reopened.handle_net_event(NetEvent::PeerListUpdated {
            peers: vec![PeerInfo {
                id: bob_peer_id.clone(),
                nickname: String::from("Bob"),
                is_gm: false,
                accent_color: String::from("#22c55e"),
            }],
        });
        let connected_texts =
            collect_texts(ctx.run_ui(input.clone(), |ui| reopened.render_ui(ui)));
        assert!(connected_texts.iter().any(|t| t == "Bob"));
        assert!(!connected_texts
            .iter()
            .any(|t| t.contains(&shorten_lobby_id(&bob_peer_id))));

        reopened.handle_net_event(NetEvent::PeerListUpdated { peers: Vec::new() });
        let bob_after = reopened
            .snapshot
            .as_ref()
            .unwrap()
            .actors
            .iter()
            .find(|a| a.id == bob_actor_id)
            .unwrap();
        assert_eq!(bob_after.owner_name.as_deref(), Some("Bob"));
        assert_eq!(bob_after.rev, 1);

        let bob_texts = collect_texts(ctx.run_ui(input, |ui| reopened.render_ui(ui)));
        assert!(bob_texts.iter().any(|t| t == "Bob"));
        assert!(!bob_texts
            .iter()
            .any(|t| t.contains(&shorten_lobby_id(&bob_peer_id))));

        drop(reopened);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_lobby_remove_works_in_two_column_grid_and_tests_never_touch_default_path() {
        let dir = std::env::temp_dir().join(format!(
            "rpg_atelier_remove_lobby_grid_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lobbies_path = dir.join("saved_lobbies.json");

        let mut app = AtelierApp {
            saved_lobbies: SavedLobbiesStore::open(&lobbies_path).unwrap(),
            launcher_role: Some(LauncherRole::Player),
            ..Default::default()
        };
        assert_ne!(
            std::env::temp_dir().join("never_default"),
            SavedLobbiesStore::default_path()
        );

        for (id, name, ts) in [
            ("lobby_1", "Alpha", 40),
            ("lobby_2", "Bravo", 30),
            ("lobby_3", "Charlie", 20),
            ("atelier1:demo_lobby_0001", "Citadel", 10),
        ] {
            app.saved_lobbies.upsert(id, name, "Aria", ts).unwrap();
        }

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
        let idle = || egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let click = |pos: egui::Pos2| egui::RawInput {
            screen_rect: Some(screen),
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };

        let _ = ctx.run_ui(idle(), |ui| app.render_ui(ui));
        let out = ctx.run_ui(idle(), |ui| app.render_ui(ui));
        let rects = collect_shape_text_rects(&out.shapes);
        assert!(
            !rects.iter().any(|(t, _)| {
                t == "atelier1:demo_lobby_0001"
                    || t == &shorten_lobby_id("atelier1:demo_lobby_0001")
            }),
            "lobby UUIDs should stay hidden on saved lobby cards"
        );
        let citadel_rect = rects
            .iter()
            .find(|(t, _)| t == "Citadel")
            .map(|(_, r)| *r)
            .expect("Citadel subcard header");
        let hover = |pos: egui::Pos2| egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(pos)],
            ..Default::default()
        };
        let copy_pos = rects
            .iter()
            .filter(|(t, _)| t.ends_with("Copy ID"))
            .map(|(_, r)| *r)
            .filter(|r| r.min.x >= 600.0 && r.center().y >= citadel_rect.min.y - 10.0)
            .min_by(|a, b| {
                (a.center().y - citadel_rect.center().y)
                    .abs()
                    .total_cmp(&(b.center().y - citadel_rect.center().y).abs())
            })
            .expect("Citadel Copy ID button")
            .center();
        let _ = ctx.run_ui(hover(copy_pos), |ui| app.render_ui(ui));
        let hover_out = ctx.run_ui(hover(copy_pos), |ui| app.render_ui(ui));
        assert_eq!(
            app.saved_lobby_id_popup.as_deref(),
            Some("atelier1:demo_lobby_0001")
        );
        let hover_texts = collect_shape_text_rects(&hover_out.shapes);
        assert!(hover_texts
            .iter()
            .any(|(t, _)| t == "Lobby ID (select & copy manually)"));
        assert!(hover_texts
            .iter()
            .any(|(t, _)| t == "atelier1:demo_lobby_0001"));

        let _ = ctx.run_ui(click(copy_pos), |ui| app.render_ui(ui));
        assert_eq!(app.status_message, "Lobby ID copied.");

        let _ = ctx.run_ui(hover(egui::Pos2::ZERO), |ui| app.render_ui(ui));
        assert!(app.saved_lobby_id_popup.is_none());

        let remove_pos = rects
            .iter()
            .filter(|(t, _)| t.ends_with("Remove"))
            .map(|(_, r)| *r)
            .filter(|r| r.min.x >= 600.0 && r.center().y >= citadel_rect.min.y - 10.0)
            .min_by(|a, b| {
                (a.center().y - citadel_rect.center().y)
                    .abs()
                    .total_cmp(&(b.center().y - citadel_rect.center().y).abs())
            })
            .expect("Citadel Remove button")
            .center();

        let _ = ctx.run_ui(click(remove_pos), |ui| app.render_ui(ui));
        let modal_out = ctx.run_ui(idle(), |ui| app.render_ui(ui));
        assert!(matches!(
            app.pending_delete,
            Some(PendingDeleteAction::SavedLobby { ref lobby_id, .. })
                if lobby_id == "atelier1:demo_lobby_0001"
        ));

        let confirm_pos = collect_shape_text_rects(&modal_out.shapes)
            .into_iter()
            .find(|(t, _)| t.ends_with("Confirm Delete"))
            .map(|(_, r)| r.center())
            .expect("Confirm Delete button");
        let _ = ctx.run_ui(click(confirm_pos), |ui| app.render_ui(ui));
        let _ = ctx.run_ui(idle(), |ui| app.render_ui(ui));

        assert!(app.pending_delete.is_none());
        assert!(!app
            .saved_lobbies
            .list()
            .iter()
            .any(|l| l.lobby_id == "atelier1:demo_lobby_0001"));
        let reopened = SavedLobbiesStore::open(&lobbies_path).unwrap();
        assert!(!reopened
            .list()
            .iter()
            .any(|l| l.lobby_id == "atelier1:demo_lobby_0001"));

        drop(app);
        let _ = fs::remove_dir_all(&dir);
    }
}
