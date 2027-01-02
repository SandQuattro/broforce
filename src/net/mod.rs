//! Online Multiplayer (LAN + Direct-IP + Tailscale + Funnel) built on `platformer_core::net`.
//!
//! Listen-Server architecture inspired by original Broforce (`Connect.cs`,
//! `ConnectionLayer`, `SyncController`, `NetworkObject.RunSync`, `ChatSystem`):
//! - **Host** runs the authoritative 2–4P simulation across Campaign, Arcade,
//!   Boss Rush, Deathmatch, Race, and BroDown, merging remote clients' 60 Hz
//!   `PlayerInput` into `CoopInputs<PlayerInput>` and broadcasting 60 Hz world
//!   snapshots, `NetId`-keyed enemy/actor states, and FIFO-ordered reliable
//!   `TerrainGrid` cell diffs + full RLE snapshots.
//! - **Client** loads the matching level with Host's deterministic seed and
//!   `RestartPoint`, sends 60 Hz `PlayerInput`, applies Host terrain &
//!   `NetId`-keyed enemy/actor/player snapshots cleanly without running
//!   conflicting local world mutations, and renders the live HUD + fading
//!   `ChatSystem` overlay.

pub mod events;
pub mod predict;
pub mod protocol;
pub mod sync;
pub mod ui;
pub mod world;

#[cfg(test)]
mod parity;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use crate::coop::MAX_LOCAL_PLAYERS;
use bevy::prelude::*;
use platformer_core::net::{
    DEFAULT_DISCOVERY_PORT, DEFAULT_GAME_PORT, DEFAULT_WS_BRIDGE_PORT, InputHistory, InterpBuffer,
    NetChatLog, NetLobbyState, NetRole, PeerId, TailscaleInfo, UdpNetPeer, WsClientBridge,
    WsHostBridge, build_cloud_relay_url, copy_to_clipboard, generate_cloud_room_code,
    is_cloud_room_code, is_ws_url, normalize_cloud_room_code, stop_tailscale_funnel,
};
#[cfg(not(target_arch = "wasm32"))]
use platformer_core::net::{resolve_connect_addr, start_tailscale_funnel};

const FUNNEL_PATH: &str = "/broforce";

/// Shared slot populated by the background Tailscale Funnel launcher thread.
pub type PendingFunnel = Arc<Mutex<Option<Result<String, String>>>>;

/// RAII guard that automatically disables the published Tailscale Funnel path
/// when dropped (including on app exit).
pub struct FunnelGuard(String);

impl Drop for FunnelGuard {
    fn drop(&mut self) {
        stop_tailscale_funnel(&self.0);
    }
}

/// Stable network entity identity assigned by Host (`NetworkObject.NID` parity)
/// so ECS archetype moves, despawns, and dynamic spawns never scramble entities.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NetId(pub u32);

/// Client-side visual handle set for one Host-owned `Mook` (`body` + `gun` +
/// optional `parachute`), always moved, hidden, and despawned atomically.
#[derive(Debug, Clone, Copy)]
pub struct ClientMookVisual {
    pub body: Entity,
    pub gun: Entity,
    pub parachute: Option<Entity>,
    pub kind: u8,
    pub last_seen: f64,
}

use crate::input::PlayerInput;
use predict::PredictedState;

pub use protocol::{
    ActorSnapshot, EnemySnapshot, LevelFlowState, NetMsg, PlayerSnapshot, SceneStartMsg,
    WorldSnapshot,
};
#[cfg(test)]
pub use protocol::{NetSfxEvent, NetVfxEvent, ProjectileSnapshot};
pub use sync::{
    net_apply_inputs, net_capture_combat_events, net_client_apply,
    net_client_apply_pending_terrain, net_host_broadcast, net_poll_and_dispatch,
};
pub use ui::{update_net_chat_hud, update_online_menu};
pub use world::{
    net_client_apply_dynamic_actors, net_client_apply_overlays, net_client_apply_world,
    net_host_broadcast_overlays, net_host_scene_sync, net_host_world_broadcast,
};

/// Selectable gameplay mode when hosting an Online LAN/IP room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnlineHostMode {
    #[default]
    Campaign,
    Arcade,
    BossRush,
    Deathmatch,
    Race,
}

impl OnlineHostMode {
    pub const ALL: [Self; 5] = [
        Self::Campaign,
        Self::Arcade,
        Self::BossRush,
        Self::Deathmatch,
        Self::Race,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Campaign => "CAMPAIGN",
            Self::Arcade => "ARCADE (64)",
            Self::BossRush => "BOSS RUSH (11)",
            Self::Deathmatch => "DEATHMATCH",
            Self::Race => "RACE",
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// Active sub-view inside [`crate::menu::GameScreen::Online`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnlineView {
    #[default]
    Root,
    Hosting,
    LanBrowser,
    DirectIp,
    ConnectedClient,
}

/// Pending full terrain RLE snapshot buffered until `restart_level` completes.
#[derive(Debug, Clone)]
pub struct PendingTerrainFull {
    pub scene_gen: u32,
    pub width: u16,
    pub height: u16,
    pub rle: Vec<u8>,
    pub rolled: Vec<protocol::RolledEntry>,
}

/// Pending terrain cell delta buffered until `restart_level` completes.
#[derive(Debug, Clone)]
pub struct PendingTerrainDelta {
    pub scene_gen: u32,
    pub cells: Vec<(u16, u16, u8)>,
    pub rolled: Vec<protocol::RolledEntry>,
}

/// Key identifying a loaded level instance on Client (`campaign_kind`, `versus_kind`,
/// `level_index`, `restart_gen`, `restart_point`) so Host Pause/Resume never triggers reload.
pub type ClientLevelKey = (u8, u8, u16, u16, Option<(u16, u16)>);

/// Master online multiplayer session resource (`Connect` + `SyncController` + `ChatSystem`).
#[derive(Resource)]
pub struct NetSession {
    pub role: NetRole,
    pub peer: Option<UdpNetPeer>,
    pub ws_host_bridge: Option<WsHostBridge>,
    pub ws_client_bridge: Option<WsClientBridge>,
    pub cloud_code: Option<String>,
    pub funnel_url: Option<String>,
    pub funnel_guard: Option<FunnelGuard>,
    pub funnel_pending: Option<PendingFunnel>,
    pub tailscale: TailscaleInfo,
    pub tailscale_probed: bool,
    pub lobby: NetLobbyState,
    pub chat: NetChatLog,
    pub local_slot: u8,
    pub local_name: String,
    pub host_mode: OnlineHostMode,
    pub view: OnlineView,
    pub selected: usize,
    pub direct_ip: String,
    pub connect_target: String,
    pub connect_started_at: f64,
    pub status_msg: String,
    /// Monotonic real-time clock (seconds), independent of `Time<Virtual>` slow-mo.
    pub clock: f64,
    pub snapshot_accum: f32,
    pub actors_accum: f32,
    pub input_accum: f32,
    /// Latched remote client inputs consumed by Host each simulation tick.
    pub remote_inputs: [PlayerInput; MAX_LOCAL_PLAYERS],
    /// Monotonic last `ClientInput.seq` received by Host per slot.
    pub remote_input_seqs: [u32; MAX_LOCAL_PLAYERS],
    /// Host real-time timestamp when each remote slot last sent a `ClientInput`.
    pub remote_input_seen_at: [f64; MAX_LOCAL_PLAYERS],
    /// Host shadow copy of `TerrainGrid::cells` and `rolled` for computing exact deltas.
    pub terrain_shadow: Vec<u8>,
    pub terrain_dims: (usize, usize),
    pub rolled_shadow: HashMap<(usize, usize), (u8, i8)>,
    /// Monotonic scene generation incremented on every Host level/mode/restart transition.
    pub active_scene_gen: u32,
    /// Deterministic RNG seed used by Host for the current level's `TerrainGrid`.
    pub current_level_seed: u32,
    /// Active Host super-checkpoint `RestartPoint` for the current level.
    pub current_restart_point: Option<(u16, u16)>,
    /// Client-side seed & restart point received from `SceneStart` for `restart_level`.
    pub pending_level_seed: Option<u32>,
    pub pending_restart_point: Option<(u16, u16)>,
    /// Tracks last scene signature broadcast by Host `(screen, camp_kind, vs_kind, idx, restart_gen)`.
    pub last_scene_sig: Option<(u8, u8, u8, usize, u16)>,
    /// Tracks last level key applied on Client `(camp_kind, vs_kind, idx, restart_gen, restart_point)`.
    pub client_loaded_level_key: Option<ClientLevelKey>,
    /// Host flag to send an initial full RLE terrain baseline once `restart_level` finishes.
    pub host_needs_initial_rle: bool,
    /// Host shadow copy of [`LevelFlowState`] for reliable on-change streaming.
    pub last_level_flow: Option<LevelFlowState>,
    /// Monotonic Host counters for unreliable snapshot/enemy/actor ordering.
    pub next_world_seq: u32,
    pub next_enemy_seq: u32,
    pub next_actors_seq: u32,
    /// Last accepted sequence numbers on Client (drops out-of-order UDP frames).
    pub last_world_seq: u32,
    pub last_enemy_seq: u32,
    pub last_actors_seq: u32,
    /// Monotonic `NetId` allocator for Host-spawned Mooks & dynamic actors.
    pub next_net_id: u32,
    /// Host's live Mook & World-Actor `NetId` sets (for reliable `EntityDespawn`).
    pub host_mook_ids: HashSet<u32>,
    pub host_actor_ids: HashSet<u32>,
    pub host_despawned_actor_ids: Vec<u32>,
    /// Generation markers so deterministic actor `NetId` binding runs once per level load.
    pub host_actors_bound_gen: u32,
    pub client_actors_bound_gen: u32,
    pub client_dynamic_bound_gen: u32,
    /// Generation marker so locally pre-spawned Mooks on Client are purged once per level load.
    pub client_mooks_cleared_gen: u32,
    /// Client map from Host `NetId(u32)` -> `(body, gun, parachute)` entities.
    pub client_mooks: HashMap<u32, ClientMookVisual>,
    /// Permanently despawned `NetId`s in the active scene so delayed UDP snapshots
    /// never resurrect a killed Mook or destroyed actor.
    pub client_despawned_ids: HashSet<u32>,
    /// Pending reliable `EntityDespawn` IDs queued for Client Mook & world-actor cleanup.
    pub pending_despawns: Vec<u32>,
    pub pending_actor_despawns: Vec<u32>,
    /// Pending cosmetic `MookCorpse` spawns received from Host.
    pub pending_corpses: Vec<protocol::CorpseSpawnEvent>,
    /// Pending latest enemies received from Host `(EnemySnapshot, received_at_clock)`.
    pub latest_enemies: HashMap<u32, (EnemySnapshot, f64)>,
    /// Host pause & time-scale flags mirrored on Client for prediction & HUD.
    pub host_paused: bool,
    pub host_time_scale: f32,
    pub last_world_received_at: f64,
    /// Pending terrain snapshots/deltas applied right AFTER `restart_level` finishes.
    pub pending_terrain_full: Option<PendingTerrainFull>,
    pub pending_terrain_deltas: Vec<PendingTerrainDelta>,
    /// Client clock alignment `host_clock - client_clock` so `InterpBuffer`
    /// never stalls when Host and Client started at different times.
    pub host_clock_offset: Option<f64>,
    /// Latched local input on Client so high-refresh displays (e.g. 120 Hz)
    /// never drop `just_pressed` edges between network input packets.
    pub pending_client_input: PlayerInput,
    /// Unacknowledged client input history for Client-Side Prediction & Reconciliation.
    pub input_history: InputHistory<PlayerInput>,
    /// Client's locally predicted kinematic state for `local_slot` (`Hero.IsMine`).
    pub pred_state: Option<PredictedState>,
    /// Smoothly decaying visual correction offset after Server Reconciliation.
    pub pred_visual_offset: Vec2,
    /// Host snapshot sequence of the last snapshot reconciled into `pred_state`.
    pub last_reconciled_seq: u32,
    /// Local predicted run/air animation clock for `local_slot`.
    pub pred_anim_time: f32,
    /// Client interpolation buffers per player slot (`NetworkObject.RunSync`).
    pub player_interps: [InterpBuffer<PlayerSnapshot>; MAX_LOCAL_PLAYERS],
    pub latest_world: Option<WorldSnapshot>,
    /// Latest interactive world actor transforms received from Host (`WorldActors`).
    pub latest_actors: Vec<ActorSnapshot>,
    /// Pending reliable [`LevelFlowState`] update to apply on Client.
    pub pending_level_flow: Option<LevelFlowState>,
    /// Pending reliable Versus `HeroSelectSync` `(pool, cursor, locked_mask)` for Client.
    pub pending_hero_select: Option<([u8; 6], [u8; MAX_LOCAL_PLAYERS], u8)>,
    /// Last `HeroSelectSync` signature broadcast by Host.
    pub last_hero_select_sig: Option<([u8; 6], [u8; MAX_LOCAL_PLAYERS], u8)>,
    /// Last Boss HP bar state `(visible, ratio_x200, label)` broadcast by Host.
    pub last_boss_bar_sig: Option<(bool, u8, String)>,
    /// Pending Boss HP bar update received on Client.
    pub pending_boss_bar: Option<(bool, u8, String)>,
    /// Last cutscene state `(active, is_boss, id)` broadcast by Host.
    pub last_cutscene_sig: Option<(bool, bool, u16)>,
    /// Pending cutscene trigger/dismissal received on Client.
    pub pending_cutscene: Option<(bool, bool, u16)>,
    /// Pending level load requested by Host `SceneStart`.
    pub pending_scene: Option<SceneStartMsg>,
    /// Pending `SceneStart(Flight)` flag so `take_off` spawns the flight scene on Client.
    pub pending_flight_due: bool,
    pub overlay_spawned: bool,
    pub chat_hud_spawned: bool,
    pub anim_time: f32,
}

impl Default for NetSession {
    fn default() -> Self {
        Self {
            role: NetRole::Offline,
            peer: None,
            ws_host_bridge: None,
            ws_client_bridge: None,
            cloud_code: None,
            funnel_url: None,
            funnel_guard: None,
            funnel_pending: None,
            tailscale: TailscaleInfo::default(),
            tailscale_probed: false,
            lobby: NetLobbyState::default(),
            chat: NetChatLog::default(),
            local_slot: 0,
            local_name: default_player_name(),
            host_mode: OnlineHostMode::Campaign,
            view: OnlineView::Root,
            selected: if cfg!(target_arch = "wasm32") { 1 } else { 0 },
            direct_ip: if cfg!(target_arch = "wasm32") {
                String::new()
            } else {
                format!("127.0.0.1:{DEFAULT_GAME_PORT}")
            },
            connect_target: String::new(),
            connect_started_at: 0.0,
            status_msg: String::new(),
            clock: 0.0,
            snapshot_accum: 0.0,
            actors_accum: 0.0,
            input_accum: 0.0,
            remote_inputs: [PlayerInput::default(); MAX_LOCAL_PLAYERS],
            remote_input_seqs: [0; MAX_LOCAL_PLAYERS],
            remote_input_seen_at: [0.0; MAX_LOCAL_PLAYERS],
            terrain_shadow: Vec::new(),
            terrain_dims: (0, 0),
            rolled_shadow: HashMap::new(),
            active_scene_gen: 0,
            current_level_seed: 1,
            current_restart_point: None,
            pending_level_seed: None,
            pending_restart_point: None,
            last_scene_sig: None,
            client_loaded_level_key: None,
            host_needs_initial_rle: false,
            last_level_flow: None,
            next_world_seq: 1,
            next_enemy_seq: 1,
            next_actors_seq: 1,
            last_world_seq: 0,
            last_enemy_seq: 0,
            last_actors_seq: 0,
            next_net_id: 1,
            host_mook_ids: HashSet::new(),
            host_actor_ids: HashSet::new(),
            host_despawned_actor_ids: Vec::new(),
            host_actors_bound_gen: 0,
            client_actors_bound_gen: 0,
            client_dynamic_bound_gen: 0,
            client_mooks_cleared_gen: 0,
            client_mooks: HashMap::new(),
            client_despawned_ids: HashSet::new(),
            pending_despawns: Vec::new(),
            pending_actor_despawns: Vec::new(),
            pending_corpses: Vec::new(),
            latest_enemies: HashMap::new(),
            host_paused: false,
            host_time_scale: 1.0,
            last_world_received_at: 0.0,
            pending_terrain_full: None,
            pending_terrain_deltas: Vec::new(),
            host_clock_offset: None,
            pending_client_input: PlayerInput::default(),
            input_history: InputHistory::default(),
            pred_state: None,
            pred_visual_offset: Vec2::ZERO,
            last_reconciled_seq: 0,
            pred_anim_time: 0.0,
            player_interps: std::array::from_fn(|_| InterpBuffer::new(0.075)),
            latest_world: None,
            latest_actors: Vec::new(),
            pending_level_flow: None,
            pending_hero_select: None,
            last_hero_select_sig: None,
            last_boss_bar_sig: None,
            pending_boss_bar: None,
            last_cutscene_sig: None,
            pending_cutscene: None,
            pending_scene: None,
            pending_flight_due: false,
            overlay_spawned: false,
            chat_hud_spawned: false,
            anim_time: 0.0,
        }
    }
}

const DEFAULT_CLOUD_ASSETS_ORIGIN: &str = "https://broforce-assets.sandquattro.workers.dev";

/// Returns the default Cloudflare Durable Object relay base URL (`wss://.../play/relay`).
///
/// - On `wasm32`: honors `?relay=...`, otherwise derives same-origin `wss://<host>/play/relay`
///   from `window.location.origin` so the browser attaches its `HttpOnly` auth cookie automatically.
/// - On native: honors `BROFORCE_RELAY_URL`, else `BROFORCE_ASSETS_URL` + `/play/relay`,
///   else the production Worker endpoint.
pub fn default_cloud_relay_base() -> String {
    if let Some(custom) = wasm_query_param("relay") {
        return custom;
    }
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(origin) = web_sys::window().and_then(|w| w.location().origin().ok()) {
            let trimmed = origin.trim_end_matches('/');
            if !trimmed.is_empty() && trimmed != "null" {
                return format!("{trimmed}/play/relay");
            }
        }
        format!("{DEFAULT_CLOUD_ASSETS_ORIGIN}/play/relay")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(url) = std::env::var("BROFORCE_RELAY_URL") {
            let trimmed = url.trim().trim_end_matches('/');
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        let origin = std::env::var("BROFORCE_ASSETS_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_CLOUD_ASSETS_ORIGIN.to_string());
        format!("{origin}/play/relay")
    }
}

/// Returns the optional Bearer token for native Cloudflare Cloud Relay auth
/// (`None` on `wasm32` where same-origin `HttpOnly` cookies authenticate upgrades).
pub fn default_cloud_relay_token() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("BROFORCE_RELAY_TOKEN")
            .or_else(|_| std::env::var("BROFORCE_ASSETS_TOKEN"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

fn random_cloud_seed() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        let ms = js_sys::Date::now().to_bits();
        let rnd = (js_sys::Math::random() * 1e15) as u64;
        ms ^ rnd.rotate_left(17)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0xCAFE_BABE_1234_5678u128, |d| d.as_nanos());
        (nanos as u64)
            ^ ((nanos >> 64) as u64).rotate_left(23)
            ^ (std::process::id() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }
}

/// Reads a non-empty query parameter from `window.location.search` on `wasm32`
/// (always returns `None` on native builds).
pub fn wasm_query_param(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        let search = web_sys::window()?.location().search().ok()?;
        let params = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
        params
            .get(key)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = key;
        None
    }
}

fn default_player_name() -> String {
    wasm_query_param("name")
        .or_else(|| std::env::var("BF_NET_NAME").ok())
        .or_else(|| std::env::var("USER").ok())
        .map(|s| s.trim().chars().take(14).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if cfg!(target_arch = "wasm32") {
                "WEBBRO".to_string()
            } else {
                "BRONONYMOUS".to_string()
            }
        })
        .to_uppercase()
}

impl NetSession {
    pub fn is_online(&self) -> bool {
        self.role != NetRole::Offline
    }

    pub fn is_host(&self) -> bool {
        self.role == NetRole::Host
    }

    pub fn is_client(&self) -> bool {
        self.role == NetRole::Client
    }

    pub fn alloc_net_id(&mut self) -> NetId {
        let id = self.next_net_id.max(1);
        self.next_net_id = id.wrapping_add(1).max(1);
        NetId(id)
    }

    pub fn joined_mask(&self) -> u8 {
        let mut mask = 0u8;
        for (i, slot) in self.lobby.slots.iter().enumerate() {
            if slot.occupied {
                mask |= 1 << i;
            }
        }
        mask.max(1)
    }

    /// Queries the local Tailscale daemon (`tailscale status --json`) and
    /// updates unicast browser probe targets if a browser is active.
    pub fn refresh_tailscale(&mut self) {
        self.tailscale = TailscaleInfo::probe();
        self.tailscale_probed = true;
        if self.role == NetRole::Offline
            && let Some(ref mut peer) = self.peer
        {
            peer.set_probe_targets(self.tailscale.online_probe_addrs(DEFAULT_GAME_PORT));
        }
    }

    /// Starts hosting a LAN/Tailscale/Direct-IP room on `port`.
    pub fn start_host(&mut self, port: u16) -> Result<SocketAddr, String> {
        self.stop();
        if !self.tailscale_probed {
            self.refresh_tailscale();
        }
        let room_name = format!("{}'S ROOM", self.local_name);
        let peer = UdpNetPeer::host(port, &room_name, &self.local_name)
            .map_err(|e| format!("HOST BIND FAILED: {e}"))?;
        let addr = peer.local_addr();
        self.role = NetRole::Host;
        self.local_slot = 0;
        self.lobby = NetLobbyState {
            room_name,
            mode_tag: self.host_mode.label().to_string(),
            slots: std::array::from_fn(|_| Default::default()),
        };
        self.lobby.slots[0].occupied = true;
        self.lobby.slots[0].owner = PeerId::HOST;
        self.lobby.slots[0].name = self.local_name.clone();
        self.lobby.slots[0].ready = true;
        self.peer = Some(peer);
        self.view = OnlineView::Hosting;
        self.status_msg = if let Some(code) = self
            .tailscale
            .host_room_code(addr.port(), DEFAULT_GAME_PORT)
        {
            format!("HOSTING :{}  |  CODE: {}", addr.port(), code)
        } else {
            format!("HOSTING ON UDP PORT {}", addr.port())
        };
        self.chat
            .push(None, "SYSTEM", format!("HOSTING ON :{}", addr.port()));
        Ok(addr)
    }

    /// Hosts a global Cloud Room on Cloudflare Durable Objects (`4-char` room code like `K7Q2`).
    /// Works identically on both Browser WASM and macOS/Desktop builds — anyone can host and join!
    pub fn start_cloud_host(&mut self, custom_code: Option<&str>) -> Result<String, String> {
        self.stop();
        let code = match custom_code.map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => normalize_cloud_room_code(c)
                .ok_or_else(|| format!("INVALID 4-CHAR ROOM CODE: {c}"))?,
            None => generate_cloud_room_code(random_cloud_seed()),
        };
        let base = default_cloud_relay_base();
        let token = default_cloud_relay_token();
        let relay_url = build_cloud_relay_url(&base, &code, true)?;
        let room_name = format!("{}'S ROOM", self.local_name);
        let peer = UdpNetPeer::host_cloud_relay(
            &relay_url,
            token.as_deref(),
            &room_name,
            &self.local_name,
        )?;
        self.role = NetRole::Host;
        self.local_slot = 0;
        self.cloud_code = Some(code.clone());
        self.lobby = NetLobbyState {
            room_name,
            mode_tag: self.host_mode.label().to_string(),
            slots: std::array::from_fn(|_| Default::default()),
        };
        self.lobby.slots[0].occupied = true;
        self.lobby.slots[0].owner = PeerId::HOST;
        self.lobby.slots[0].name = self.local_name.clone();
        self.lobby.slots[0].ready = true;
        self.peer = Some(peer);
        self.view = OnlineView::Hosting;
        self.status_msg = format!("CLOUD ROOM READY  |  CODE: {code}");
        self.chat
            .push(None, "SYSTEM", format!("CLOUD ROOM OPEN: {code}"));
        Ok(code)
    }

    /// Starts a local RFC 6455 WebSocket bridge and publishes it over
    /// `tailscale funnel` in a background thread so the UI never freezes.
    /// Poll completion with [`Self::poll_funnel_status`].
    pub fn enable_public_funnel(&mut self) -> Result<(), String> {
        if self.role != NetRole::Host {
            return Err("HOST A ROOM FIRST".to_string());
        }
        if self.funnel_pending.is_some() {
            return Ok(());
        }
        let game_port = self
            .peer
            .as_ref()
            .map_or(DEFAULT_GAME_PORT, |p| p.local_addr().port());
        if !self.tailscale_probed || !self.tailscale.running {
            self.refresh_tailscale();
        }
        if !self.tailscale.running || self.tailscale.self_dns.is_empty() {
            return Err("TAILSCALE NOT RUNNING OR MAGICDNS OFF".to_string());
        }
        let target_udp = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), game_port);
        let bridge = WsHostBridge::start(DEFAULT_WS_BRIDGE_PORT, target_udp)
            .or_else(|_| WsHostBridge::start(0, target_udp))
            .map_err(|e| format!("WS BRIDGE START FAILED: {e}"))?;
        let ws_port = bridge.local_addr().port();
        let dns = self.tailscale.self_dns.clone();
        self.ws_host_bridge = Some(bridge);
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (ws_port, dns);
            self.ws_host_bridge = None;
            Err("PUBLIC FUNNEL REQUIRES DESKTOP BUILD".to_string())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let slot = Arc::new(Mutex::new(None));
            let slot_bg = Arc::clone(&slot);
            std::thread::spawn(move || {
                let res = start_tailscale_funnel(ws_port, FUNNEL_PATH, &dns);
                if let Ok(mut guard) = slot_bg.lock() {
                    *guard = Some(res);
                }
            });
            self.funnel_pending = Some(slot);
            self.status_msg = "STARTING PUBLIC FUNNEL...".to_string();
            Ok(())
        }
    }

    /// Polls the background Tailscale Funnel startup task without blocking.
    pub fn poll_funnel_status(&mut self) -> Option<Result<String, String>> {
        let res = self
            .funnel_pending
            .as_ref()
            .and_then(|slot| slot.lock().ok().and_then(|mut g| g.take()))?;
        self.funnel_pending = None;
        match &res {
            Ok(url) => {
                self.funnel_url = Some(url.clone());
                self.funnel_guard = Some(FunnelGuard(FUNNEL_PATH.to_string()));
                let copied = copy_to_clipboard(url);
                self.status_msg = if copied {
                    format!("FUNNEL LIVE (COPIED): {url}")
                } else {
                    format!("FUNNEL LIVE: {url}")
                };
                self.chat
                    .push(None, "SYSTEM", format!("PUBLIC FUNNEL LIVE: {url}"));
            }
            Err(err) => {
                self.ws_host_bridge = None;
                self.status_msg = err.clone();
            }
        }
        Some(res)
    }

    /// Stops the Tailscale Funnel public endpoint and closes the local WS bridge.
    pub fn disable_public_funnel(&mut self) {
        if self.funnel_pending.take().is_some() {
            // Ensure an in-flight `tailscale funnel` activation is also torn down.
            stop_tailscale_funnel(FUNNEL_PATH);
        }
        if self.funnel_url.take().is_some() {
            self.funnel_guard = None;
            self.chat
                .push(None, "SYSTEM", "PUBLIC FUNNEL STOPPED".to_string());
        } else {
            self.funnel_guard = None;
        }
        self.ws_host_bridge = None;
    }

    /// Connects as a Client to `addr_str` (`4-char` Cloudflare Cloud Room code like `K7Q2`,
    /// `wss://` / `ws://` Funnel/bridge URL, Tailscale Room Code, `ip:port`, `ip`, or MagicDNS).
    pub fn start_client(&mut self, addr_str: &str) -> Result<SocketAddr, String> {
        self.stop();
        let trimmed = addr_str.trim();
        if is_cloud_room_code(trimmed) {
            let code = normalize_cloud_room_code(trimmed)
                .ok_or_else(|| format!("INVALID CLOUD ROOM CODE: {trimmed}"))?;
            let base = default_cloud_relay_base();
            let token = default_cloud_relay_token();
            let relay_url = build_cloud_relay_url(&base, &code, false)?;
            let peer =
                UdpNetPeer::connect_cloud_relay(&relay_url, token.as_deref(), &self.local_name)?;
            let target = peer.local_addr();
            self.role = NetRole::Client;
            self.local_slot = 1;
            self.cloud_code = Some(code.clone());
            self.connect_target = format!("CLOUD ROOM {code}");
            self.connect_started_at = self.clock;
            self.peer = Some(peer);
            self.view = OnlineView::ConnectedClient;
            self.status_msg = format!("JOINING CLOUD ROOM {code}...");
            self.chat
                .push(None, "SYSTEM", format!("JOINING CLOUD ROOM {code}..."));
            return Ok(target);
        }

        #[cfg(target_arch = "wasm32")]
        let (target, display_label, bridge, peer) = {
            if !is_ws_url(trimmed) {
                return Err("ENTER 4-CHAR CLOUD CODE (E.G. K7Q2) OR WSS:// URL".to_string());
            }
            let peer = UdpNetPeer::connect_ws(trimmed, &self.local_name)?;
            let target = peer.local_addr();
            (target, trimmed.to_string(), None, peer)
        };
        #[cfg(not(target_arch = "wasm32"))]
        let (target, display_label, bridge, peer) = {
            let (target, display_label, bridge) = if is_ws_url(trimmed) {
                let b = WsClientBridge::connect(trimmed)?;
                let local = b.local_addr();
                (local, trimmed.to_string(), Some(b))
            } else {
                let addr = resolve_connect_addr(trimmed, DEFAULT_GAME_PORT)?;
                (addr, addr.to_string(), None)
            };
            let peer = UdpNetPeer::connect(target, &self.local_name)
                .map_err(|e| format!("CLIENT SOCKET FAILED: {e}"))?;
            (target, display_label, bridge, peer)
        };
        self.role = NetRole::Client;
        self.local_slot = 1;
        self.connect_target = display_label.clone();
        self.connect_started_at = self.clock;
        self.ws_client_bridge = bridge;
        self.peer = Some(peer);
        self.view = OnlineView::ConnectedClient;
        self.status_msg = format!("CONNECTING TO {display_label}...");
        self.chat
            .push(None, "SYSTEM", format!("CONNECTING TO {display_label}..."));
        Ok(target)
    }

    /// Opens a LAN + Tailscale room browser (LAN broadcast + unicast Tailnet probes).
    pub fn open_lan_browser(&mut self) {
        self.stop();
        self.refresh_tailscale();
        match UdpNetPeer::lan_browser(DEFAULT_DISCOVERY_PORT) {
            Ok(mut browser) => {
                let ts_targets = self.tailscale.online_probe_addrs(DEFAULT_GAME_PORT);
                let ts_peers = self.tailscale.online_peer_count();
                browser.set_probe_targets(ts_targets);
                self.peer = Some(browser);
                self.view = OnlineView::LanBrowser;
                self.selected = 0;
                self.status_msg = if self.tailscale.running {
                    format!("SCANNING LAN + {} TAILSCALE PEER(S)...", ts_peers)
                } else {
                    "SCANNING LAN FOR HOSTS...".to_string()
                };
            }
            Err(e) => {
                self.view = OnlineView::LanBrowser;
                self.status_msg = format!("LAN SCAN UNAVAILABLE ({e})");
            }
        }
    }

    /// Resets per-scene replication state on Client when entering a new level.
    pub fn reset_client_scene_state(&mut self) {
        for buf in &mut self.player_interps {
            buf.clear();
        }
        self.host_clock_offset = None;
        self.latest_world = None;
        self.latest_actors.clear();
        self.latest_enemies.clear();
        self.client_mooks.clear();
        self.client_despawned_ids.clear();
        self.pending_despawns.clear();
        self.pending_actor_despawns.clear();
        self.pending_corpses.clear();
        self.host_paused = false;
        self.host_time_scale = 1.0;
        self.last_world_received_at = 0.0;
        self.pending_level_flow = None;
        self.pending_hero_select = None;
        self.pending_boss_bar = None;
        self.pending_cutscene = None;
        self.input_history.clear();
        self.pred_state = None;
        self.pred_visual_offset = Vec2::ZERO;
        self.last_reconciled_seq = 0;
        self.last_world_seq = 0;
        self.last_enemy_seq = 0;
        self.last_actors_seq = 0;
        self.client_actors_bound_gen = 0;
        self.client_dynamic_bound_gen = 0;
        self.client_mooks_cleared_gen = 0;
    }

    /// Gracefully disconnects and returns to offline mode, clearing stale lobby
    /// and replication state so subsequent screens never display ghost rooms.
    pub fn stop(&mut self) {
        if let Some(ref mut peer) = self.peer {
            peer.disconnect();
        }
        self.peer = None;
        self.disable_public_funnel();
        self.ws_client_bridge = None;
        self.cloud_code = None;
        self.role = NetRole::Offline;
        self.view = OnlineView::Root;
        self.lobby = NetLobbyState::default();
        self.connect_target.clear();
        self.local_slot = 0;
        self.remote_inputs = [PlayerInput::default(); MAX_LOCAL_PLAYERS];
        self.remote_input_seqs = [0; MAX_LOCAL_PLAYERS];
        self.remote_input_seen_at = [0.0; MAX_LOCAL_PLAYERS];
        self.terrain_shadow.clear();
        self.terrain_dims = (0, 0);
        self.rolled_shadow.clear();
        self.active_scene_gen = 0;
        self.pending_level_seed = None;
        self.pending_restart_point = None;
        self.last_scene_sig = None;
        self.client_loaded_level_key = None;
        self.host_needs_initial_rle = false;
        self.last_level_flow = None;
        self.last_hero_select_sig = None;
        self.last_boss_bar_sig = None;
        self.last_cutscene_sig = None;
        self.next_world_seq = 1;
        self.next_enemy_seq = 1;
        self.next_actors_seq = 1;
        self.next_net_id = 1;
        self.host_mook_ids.clear();
        self.host_actor_ids.clear();
        self.host_despawned_actor_ids.clear();
        self.host_actors_bound_gen = 0;
        self.pending_terrain_full = None;
        self.pending_terrain_deltas.clear();
        self.pending_scene = None;
        self.pending_flight_due = false;
        self.pending_client_input = PlayerInput::default();
        self.reset_client_scene_state();
        self.chat.typing = false;
        self.chat.draft.clear();
    }

    pub fn send_chat(&mut self, text: String) {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let slot = Some(self.local_slot);
        let sender = self.local_name.clone();
        self.chat.push(slot, sender.clone(), trimmed.clone());
        let bytes = NetMsg::ChatMsg {
            slot,
            sender,
            text: trimmed,
        }
        .encode();
        let now = self.clock;
        if let Some(ref mut peer) = self.peer {
            if self.role == NetRole::Host {
                peer.broadcast_reliable(&bytes, true, now);
            } else if self.role == NetRole::Client {
                peer.send_reliable(PeerId::HOST, &bytes, true, now);
            }
        }
    }
}

/// Bevy run condition: returns `true` for Offline and Host, `false` for remote
/// Clients so Clients do not run a diverging local physics/AI simulation.
pub fn not_net_client(net: Option<Res<NetSession>>) -> bool {
    !net.is_some_and(|n| n.is_client())
}

/// End-of-frame system that flushes any batched Cloud Relay outbound frames
/// as a single binary WebSocket message per tick (no-op for direct UDP peers).
pub fn net_flush_relay(net: Option<Res<NetSession>>) {
    if let Some(net) = net
        && let Some(ref peer) = net.peer
    {
        peer.flush();
    }
}

/// Startup [`NetSession`] supporting `BF_CLOUD_HOST`, `BF_NET_HOST=<port>`, `BF_NET_FUNNEL=1`,
/// `BF_NET_JOIN=<code|ip:port|dns|wss://...>`, and browser `?host=1` / `?code=K7Q2` / `?join=...`.
pub fn initial_net_session() -> NetSession {
    let mut session = NetSession::default();
    if std::env::var_os("BF_CLOUD_HOST").is_some() {
        let custom = std::env::var("BF_CLOUD_CODE").ok();
        if let Err(err) = session.start_cloud_host(custom.as_deref()) {
            session.status_msg = err;
        }
    } else if let Ok(port_str) = std::env::var("BF_NET_HOST") {
        let port = port_str.trim().parse::<u16>().unwrap_or(DEFAULT_GAME_PORT);
        if session.start_host(port).is_ok() && std::env::var_os("BF_NET_FUNNEL").is_some() {
            let _ = session.enable_public_funnel();
        }
    } else if let Ok(addr) = std::env::var("BF_NET_JOIN") {
        let _ = session.start_client(&addr);
    } else if wasm_query_param("host").is_some() {
        let custom = wasm_query_param("code");
        if let Err(err) = session.start_cloud_host(custom.as_deref()) {
            session.status_msg = err;
        }
    } else if let Some(target) = wasm_query_param("code").or_else(|| wasm_query_param("join")) {
        session.direct_ip = target.clone();
        if let Err(err) = session.start_client(&target) {
            session.view = OnlineView::DirectIp;
            session.status_msg = err;
        }
    }
    session
}
