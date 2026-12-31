//! Online Multiplayer (LAN + Direct-IP) built on `platformer_core::net`.
//!
//! Listen-Server architecture inspired by original Broforce (`Connect.cs`,
//! `ConnectionLayer`, `SyncController`, `NetworkObject.RunSync`, `ChatSystem`):
//! - **Host** runs the authoritative 2–4P simulation across Campaign, Arcade,
//!   Boss Rush, Deathmatch, Race, and BroDown, merging remote clients' 60 Hz
//!   `PlayerInput` into `CoopInputs<PlayerInput>` and broadcasting 30 Hz world
//!   snapshots + reliable `TerrainGrid` cell diffs + late-join RLE sync.
//! - **Client** loads the matching level locally, sends 60 Hz `PlayerInput`,
//!   applies Host terrain diffs & interpolated entity snapshots, and renders
//!   the live HUD + fading `ChatSystem` overlay.

pub mod events;
pub mod predict;
pub mod protocol;
pub mod sync;
pub mod ui;
pub mod world;

#[cfg(test)]
mod tests;

use std::net::SocketAddr;

use crate::coop::MAX_LOCAL_PLAYERS;
use bevy::prelude::*;
use platformer_core::net::{
    DEFAULT_DISCOVERY_PORT, DEFAULT_GAME_PORT, InputHistory, InterpBuffer, NetChatLog,
    NetLobbyState, NetRole, PeerId, TailscaleInfo, UdpNetPeer, resolve_connect_addr,
};

use crate::input::PlayerInput;
use predict::PredictedState;

pub use protocol::{
    ActorSnapshot, LevelFlowState, NetMsg, PlayerSnapshot, SceneStartMsg, WorldSnapshot,
};
#[cfg(test)]
pub use protocol::{EnemySnapshot, NetSfxEvent, NetVfxEvent, ProjectileSnapshot};
pub use sync::{
    net_apply_inputs, net_capture_combat_events, net_client_apply, net_host_broadcast,
    net_poll_and_dispatch,
};
pub use ui::{update_net_chat_hud, update_online_menu};
pub use world::{net_client_apply_world, net_host_scene_sync, net_host_world_broadcast};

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

/// Master online multiplayer session resource (`Connect` + `SyncController` + `ChatSystem`).
#[derive(Resource)]
pub struct NetSession {
    pub role: NetRole,
    pub peer: Option<UdpNetPeer>,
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
    pub status_msg: String,
    pub clock: f64,
    pub snapshot_accum: f32,
    pub actors_accum: f32,
    pub input_accum: f32,
    /// Latched remote client inputs consumed by Host each simulation tick.
    pub remote_inputs: [PlayerInput; MAX_LOCAL_PLAYERS],
    /// Last `ClientInput.seq` applied by Host per slot (returned in `PlayerSnapshot`).
    pub remote_input_seqs: [u32; MAX_LOCAL_PLAYERS],
    /// Host shadow copy of `TerrainGrid::cells` for computing exact cell deltas.
    pub terrain_shadow: Vec<u8>,
    pub terrain_dims: (usize, usize),
    /// Tracks last scene signature broadcast by Host `(screen, camp_kind, vs_kind, idx, restart_gen)`.
    pub last_scene_sig: Option<(u8, u8, u8, usize, u16)>,
    /// Host shadow copy of [`LevelFlowState`] for reliable on-change streaming.
    pub last_level_flow: Option<LevelFlowState>,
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
    /// Host timestamp of the last snapshot reconciled into `pred_state`.
    pub last_reconciled_ts: f64,
    /// Local predicted run/air animation clock for `local_slot`.
    pub pred_anim_time: f32,
    /// Client interpolation buffers per player slot (`NetworkObject.RunSync`).
    pub player_interps: [InterpBuffer<PlayerSnapshot>; MAX_LOCAL_PLAYERS],
    pub latest_world: Option<WorldSnapshot>,
    /// Latest interactive world actor transforms received from Host (`WorldActors`).
    pub latest_actors: Vec<ActorSnapshot>,
    /// Pending reliable [`LevelFlowState`] update to apply on Client.
    pub pending_level_flow: Option<LevelFlowState>,
    /// Pending level load requested by Host `SceneStart`.
    pub pending_scene: Option<SceneStartMsg>,
    pub overlay_spawned: bool,
    pub chat_hud_spawned: bool,
    pub anim_time: f32,
}

impl Default for NetSession {
    fn default() -> Self {
        Self {
            role: NetRole::Offline,
            peer: None,
            tailscale: TailscaleInfo::default(),
            tailscale_probed: false,
            lobby: NetLobbyState::default(),
            chat: NetChatLog::default(),
            local_slot: 0,
            local_name: default_player_name(),
            host_mode: OnlineHostMode::Campaign,
            view: OnlineView::Root,
            selected: 0,
            direct_ip: format!("127.0.0.1:{DEFAULT_GAME_PORT}"),
            status_msg: String::new(),
            clock: 0.0,
            snapshot_accum: 0.0,
            actors_accum: 0.0,
            input_accum: 0.0,
            remote_inputs: [PlayerInput::default(); MAX_LOCAL_PLAYERS],
            remote_input_seqs: [0; MAX_LOCAL_PLAYERS],
            terrain_shadow: Vec::new(),
            terrain_dims: (0, 0),
            last_scene_sig: None,
            last_level_flow: None,
            host_clock_offset: None,
            pending_client_input: PlayerInput::default(),
            input_history: InputHistory::default(),
            pred_state: None,
            pred_visual_offset: Vec2::ZERO,
            last_reconciled_ts: -1.0,
            pred_anim_time: 0.0,
            player_interps: std::array::from_fn(|_| InterpBuffer::new(0.035)),
            latest_world: None,
            latest_actors: Vec::new(),
            pending_level_flow: None,
            pending_scene: None,
            overlay_spawned: false,
            chat_hud_spawned: false,
            anim_time: 0.0,
        }
    }
}

fn default_player_name() -> String {
    std::env::var("BF_NET_NAME")
        .or_else(|_| std::env::var("USER"))
        .ok()
        .map(|s| s.trim().chars().take(14).collect::<String>())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "BRONONYMOUS".to_string())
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

    /// Connects as a Client to `addr_str` (Room Code, `ip:port`, `ip`, or MagicDNS hostname).
    pub fn start_client(&mut self, addr_str: &str) -> Result<SocketAddr, String> {
        self.stop();
        let target = resolve_connect_addr(addr_str, DEFAULT_GAME_PORT)?;
        let peer = UdpNetPeer::connect(target, &self.local_name)
            .map_err(|e| format!("CLIENT SOCKET FAILED: {e}"))?;
        self.role = NetRole::Client;
        self.local_slot = 1;
        self.peer = Some(peer);
        self.view = OnlineView::ConnectedClient;
        self.status_msg = format!("CONNECTING TO {target}...");
        self.chat
            .push(None, "SYSTEM", format!("CONNECTING TO {target}..."));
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

    /// Gracefully disconnects and returns to offline mode.
    pub fn stop(&mut self) {
        if let Some(ref mut peer) = self.peer {
            peer.disconnect();
        }
        self.peer = None;
        self.role = NetRole::Offline;
        self.local_slot = 0;
        self.remote_inputs = [PlayerInput::default(); MAX_LOCAL_PLAYERS];
        self.remote_input_seqs = [0; MAX_LOCAL_PLAYERS];
        self.terrain_shadow.clear();
        self.terrain_dims = (0, 0);
        self.last_scene_sig = None;
        self.last_level_flow = None;
        self.host_clock_offset = None;
        self.pending_client_input = PlayerInput::default();
        self.input_history.clear();
        self.pred_state = None;
        self.pred_visual_offset = Vec2::ZERO;
        self.last_reconciled_ts = -1.0;
        self.pred_anim_time = 0.0;
        for buf in &mut self.player_interps {
            buf.clear();
        }
        self.latest_world = None;
        self.latest_actors.clear();
        self.pending_level_flow = None;
        self.pending_scene = None;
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

/// Startup [`NetSession`] supporting `BF_NET_HOST=<port>` and `BF_NET_JOIN=<ip:port>`.
pub fn initial_net_session() -> NetSession {
    let mut session = NetSession::default();
    if let Ok(port_str) = std::env::var("BF_NET_HOST") {
        let port = port_str.trim().parse::<u16>().unwrap_or(DEFAULT_GAME_PORT);
        let _ = session.start_host(port);
    } else if let Ok(addr) = std::env::var("BF_NET_JOIN") {
        let _ = session.start_client(&addr);
    }
    session
}
