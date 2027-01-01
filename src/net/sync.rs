//! Runtime Host & Client network synchronization systems (`SyncController`,
//! `RPCBatcher`, `Registry`, `GameModeController.LoadNextScene`).

use bevy::prelude::*;
use platformer_core::net::{NetEvent, PeerId};

use crate::assets::{PlayerSprites, bro_defs};
use crate::audio::{Sfx, SfxAt};
use crate::coop::{
    CoopArt, CoopInputs, CoopPendingSwitches, CoopRoster, MAX_LOCAL_PLAYERS, PlayerSlot,
};
use crate::doodads::{DoodadSprites, EnemyBullet, Mook};
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::level::{CampaignKind, CampaignState};
use crate::menu::GameScreen;
use crate::parallax::ParallaxCamera;
use crate::player::{
    ActiveBroDef, Bullet, Grenade, GunVisual, PendingBroSwitch, Player, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y,
};
use crate::terrain::{TerrainDirty, TerrainGrid};
use crate::versus::{VersusKind, VersusState};
use crate::vfx::VfxEvent;

use super::NetSession;
use super::predict::{reconcile_local_bro, step_predicted_bro, tick_visual_offset};
use super::protocol::{
    EnemySnapshot, NetMsg, NetSfxEvent, NetVfxEvent, PROJ_KIND_BULLET, PROJ_KIND_ENEMY_BULLET,
    PROJ_KIND_GRENADE, PROJ_KIND_ROCKET, PlayerSnapshot, ProjectileSnapshot, SceneStartMsg,
    WorldSnapshot, decode_terrain_grid_rle, encode_terrain_grid_rle,
};

/// Pooled visual sprite spawned on remote Clients to render Host projectiles
/// (`Bullet`, `Grenade`, `EnemyBullet`) without running local ballistic simulation.
#[derive(Component, Debug, Clone, Copy)]
pub struct NetProjectileVisual(pub usize);

const Z_NET_PROJECTILE: f32 = 15.0;

const SNAPSHOT_INTERVAL: f32 = 1.0 / 60.0;
const INPUT_INTERVAL: f32 = 1.0 / 60.0;

pub(super) fn encode_screen(s: GameScreen) -> u8 {
    match s {
        GameScreen::MainMenu => 0,
        GameScreen::Join => 1,
        GameScreen::HeroSelect => 2,
        GameScreen::Playing => 3,
        GameScreen::Paused => 4,
        GameScreen::Flight => 5,
        GameScreen::Map => 6,
        GameScreen::Credits => 7,
        GameScreen::Online => 8,
        GameScreen::ExtraModes => 9,
        GameScreen::CustomCampaigns => 10,
        GameScreen::Editor => 11,
    }
}

fn decode_screen(v: u8) -> GameScreen {
    match v {
        1 => GameScreen::Join,
        2 => GameScreen::HeroSelect,
        3 => GameScreen::Playing,
        5 => GameScreen::Flight,
        6 => GameScreen::Map,
        7 => GameScreen::Credits,
        8 => GameScreen::Online,
        9 => GameScreen::ExtraModes,
        10 => GameScreen::CustomCampaigns,
        11 => GameScreen::Editor,
        _ => GameScreen::MainMenu,
    }
}

pub(super) fn encode_campaign_kind(k: CampaignKind) -> u8 {
    match k {
        CampaignKind::WorldMap => 0,
        CampaignKind::Arcade => 1,
        CampaignKind::BossRush => 2,
    }
}

fn decode_campaign_kind(v: u8) -> CampaignKind {
    match v {
        1 => CampaignKind::Arcade,
        2 => CampaignKind::BossRush,
        _ => CampaignKind::WorldMap,
    }
}

pub(super) fn encode_versus_kind(k: VersusKind) -> u8 {
    match k {
        VersusKind::Off => 0,
        VersusKind::Deathmatch => 1,
        VersusKind::BroDown => 2,
        VersusKind::Race => 3,
    }
}

fn decode_versus_kind(v: u8) -> VersusKind {
    match v {
        1 => VersusKind::Deathmatch,
        2 => VersusKind::BroDown,
        3 => VersusKind::Race,
        _ => VersusKind::Off,
    }
}

/// Polls UDP sockets, maintains lobby roster / ping / chat, handles late-join
/// full terrain sync, and applies Host `SceneStart` transitions on Clients.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_poll_and_dispatch(
    time: Res<Time>,
    mut net: ResMut<NetSession>,
    mut screen: ResMut<GameScreen>,
    mut campaign: ResMut<CampaignState>,
    mut campaign_kind: ResMut<CampaignKind>,
    mut versus: ResMut<VersusState>,
    mut fail: ResMut<MissionFail>,
    mut roster: Option<ResMut<CoopRoster>>,
    mut grid: Option<ResMut<TerrainGrid>>,
    mut dirty: Option<ResMut<TerrainDirty>>,
    (mut vfx_out, mut sfx_out, mut sfx_at_out): (
        Option<ResMut<Messages<VfxEvent>>>,
        Option<ResMut<Messages<Sfx>>>,
        Option<ResMut<Messages<SfxAt>>>,
    ),
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    net.clock += dt as f64;
    net.chat.tick(dt);
    let now = net.clock;

    // Keep Host LAN beacon up to date with current player count & in-game flag.
    if net.is_host() {
        let count = net.lobby.player_count().max(1) as u8;
        let in_game = *screen == GameScreen::Playing;
        let room_name = net.lobby.room_name.clone();
        let mode_tag = net.host_mode.label().to_string();
        net.lobby.mode_tag = mode_tag.clone();
        if let Some(ref mut peer) = net.peer {
            peer.update_lan_beacon(&room_name, &mode_tag, count, in_game);
        }
    }

    let events = match net.peer.as_mut() {
        Some(peer) => peer.poll(now),
        None => return,
    };

    let mut lobby_dirty = false;
    let mut newly_joined_peers: Vec<PeerId> = Vec::new();

    for ev in events {
        match ev {
            NetEvent::PeerConnected { peer, name } => {
                if net.is_host()
                    && let Some(slot) = net.lobby.first_free_slot()
                {
                    net.lobby.slots[slot].occupied = true;
                    net.lobby.slots[slot].owner = peer;
                    net.lobby.slots[slot].name = name.clone();
                    net.lobby.slots[slot].ready = true;
                    if let Some(r) = roster.as_deref_mut() {
                        let lives = if versus.is_active() {
                            versus.starting_lives()
                        } else {
                            1
                        };
                        r.join(slot as u8, lives);
                    }
                    net.chat
                        .push(None, "SYSTEM", format!("{name} JOINED AS P{}", slot + 1));
                    lobby_dirty = true;
                    newly_joined_peers.push(peer);
                }
            }
            NetEvent::PeerDisconnected { peer, reason } => {
                if net.is_host() {
                    if let Some(slot) = net.lobby.slot_for_peer(peer) {
                        let name = net.lobby.slots[slot].name.clone();
                        net.lobby.slots[slot] = Default::default();
                        net.remote_inputs[slot] = PlayerInput::default();
                        if let Some(r) = roster.as_deref_mut() {
                            r.leave(slot as u8);
                        }
                        net.chat.push(
                            None,
                            "SYSTEM",
                            format!("{name} (P{}) {reason}", slot + 1).to_uppercase(),
                        );
                        lobby_dirty = true;
                    }
                } else if net.is_client() && peer == PeerId::HOST {
                    let msg = format!("DISCONNECTED FROM HOST ({reason})").to_uppercase();
                    net.status_msg = msg.clone();
                    net.chat.push(None, "SYSTEM", msg);
                    net.stop();
                    *screen = GameScreen::Online;
                    return;
                }
            }
            NetEvent::ConnectedToHost {
                assigned_peer,
                session_id: _,
            } => {
                let slot = assigned_peer.0.min((MAX_LOCAL_PLAYERS - 1) as u8);
                net.local_slot = slot;
                let msg = format!("CONNECTED AS P{}", slot + 1);
                net.status_msg = msg.clone();
                net.chat.push(None, "SYSTEM", msg);
            }
            NetEvent::ReliableMessage { from, payload, .. }
            | NetEvent::UnreliableMessage { from, payload, .. } => {
                let Some(msg) = NetMsg::decode(&payload) else {
                    continue;
                };
                match msg {
                    NetMsg::ClientInput { slot, seq, input } if net.is_host() => {
                        if let Some(expected_slot) = net.lobby.slot_for_peer(from)
                            && expected_slot == slot as usize
                            && expected_slot < MAX_LOCAL_PLAYERS
                        {
                            // Latch `just_pressed` edges so a fast press between ticks isn't lost.
                            let dst = &mut net.remote_inputs[expected_slot];
                            dst.move_x = input.move_x;
                            dst.move_y = input.move_y;
                            dst.jump_held = input.jump_held;
                            dst.fire_held = input.fire_held;
                            dst.special_held = input.special_held;
                            dst.melee_held = input.melee_held;
                            dst.dash_held = input.dash_held;
                            dst.flex_held = input.flex_held;
                            dst.jump_just_pressed |= input.jump_just_pressed;
                            dst.jump_button_just_pressed |= input.jump_button_just_pressed;
                            dst.fire_just_pressed |= input.fire_just_pressed;
                            dst.respawn_just_pressed |= input.respawn_just_pressed;
                            dst.cycle_bro_just_pressed |= input.cycle_bro_just_pressed;
                            dst.special_just_pressed |= input.special_just_pressed;
                            dst.melee_just_pressed |= input.melee_just_pressed;
                            dst.flex_just_pressed |= input.flex_just_pressed;
                            net.remote_input_seqs[expected_slot] = seq;
                        }
                    }
                    NetMsg::LobbySync(state) if net.is_client() => {
                        net.lobby = state;
                    }
                    NetMsg::SceneStart(scene) if net.is_client() => {
                        if let Some(ref mut peer) = net.peer {
                            peer.set_session_id(scene.session_id);
                        }
                        for buf in &mut net.player_interps {
                            buf.clear();
                        }
                        net.host_clock_offset = None;
                        net.latest_world = None;
                        net.latest_actors.clear();
                        net.pending_level_flow = None;
                        net.input_history.clear();
                        net.pred_state = None;
                        net.pred_visual_offset = Vec2::ZERO;
                        net.last_reconciled_ts = -1.0;
                        *campaign_kind = decode_campaign_kind(scene.campaign_kind);
                        let v_kind = decode_versus_kind(scene.versus_kind);
                        if v_kind != VersusKind::Off {
                            versus.kind = v_kind;
                            versus.arena_index = scene.level_index as usize;
                            for (i, &b) in scene.selected_bros.iter().enumerate() {
                                versus.selected_bros[i] = b as usize;
                            }
                            let mut mask = [false; MAX_LOCAL_PLAYERS];
                            for entry in mask.iter_mut().take(scene.player_count as usize) {
                                *entry = true;
                            }
                            versus.reset_round(v_kind, mask);
                        } else {
                            versus.stop();
                            campaign.index = scene.level_index as usize;
                        }
                        if let Some(r) = roster.as_deref_mut() {
                            let lives = if v_kind != VersusKind::Off {
                                versus.starting_lives()
                            } else {
                                1
                            };
                            *r = CoopRoster::with_players(
                                (scene.player_count as usize).clamp(1, MAX_LOCAL_PLAYERS),
                                lives,
                            );
                        }
                        let target_screen = decode_screen(scene.screen_code);
                        if target_screen == GameScreen::Playing {
                            fail.restart = true;
                        }
                        *screen = target_screen;
                    }
                    NetMsg::WorldSnapshot(ws) if net.is_client() => {
                        let ts = ws.timestamp;
                        let measured = ts - now;
                        match net.host_clock_offset {
                            Some(off) if (measured - off).abs() <= 0.35 => {
                                net.host_clock_offset = Some(off + (measured - off) * 0.05);
                            }
                            _ => {
                                net.host_clock_offset = Some(measured);
                                for buf in &mut net.player_interps {
                                    buf.clear();
                                }
                            }
                        }
                        for p in &ws.players {
                            if (p.slot as usize) < MAX_LOCAL_PLAYERS {
                                net.player_interps[p.slot as usize].push(ts, p.clone());
                            }
                        }
                        net.latest_world = Some(ws);
                    }
                    NetMsg::TerrainDelta { cells } if net.is_client() => {
                        if let Some(g) = grid.as_deref_mut() {
                            let mut changed = false;
                            for (c, r, raw) in cells {
                                let (ci, ri) = (c as usize, r as usize);
                                if ri < g.height && ci < g.width && g.cells[ri][ci] != raw {
                                    g.cells[ri][ci] = raw;
                                    changed = true;
                                }
                            }
                            if changed && let Some(d) = dirty.as_deref_mut() {
                                d.0 = true;
                            }
                        }
                    }
                    NetMsg::TerrainFullRle { width, height, rle } if net.is_client() => {
                        if let Some(g) = grid.as_deref_mut()
                            && g.width == width as usize
                            && g.height == height as usize
                            && let Some(rows) =
                                decode_terrain_grid_rle(width as usize, height as usize, &rle)
                        {
                            g.cells = rows;
                            if let Some(d) = dirty.as_deref_mut() {
                                d.0 = true;
                            }
                        }
                    }
                    NetMsg::ChatMsg { slot, sender, text } => {
                        net.chat.push(slot, sender.clone(), text.clone());
                        // Host relays client chat messages to all other peers.
                        if net.is_host() {
                            let relay = NetMsg::ChatMsg { slot, sender, text }.encode();
                            if let Some(ref mut peer) = net.peer {
                                for pid in peer.connected_peers() {
                                    if pid != from {
                                        peer.send_reliable(pid, &relay, true, now);
                                    }
                                }
                            }
                        }
                    }
                    NetMsg::VfxBatch(vfx_events) if net.is_client() => {
                        if let Some(out) = vfx_out.as_deref_mut() {
                            for ev in vfx_events {
                                out.write(ev.into_vfx());
                            }
                        }
                    }
                    NetMsg::SfxBatch(sfx_events) if net.is_client() => {
                        for ev in sfx_events {
                            if let Some((sfx, pos)) = ev.to_sfx() {
                                match pos {
                                    Some(at) => {
                                        if let Some(out) = sfx_at_out.as_deref_mut() {
                                            out.write(SfxAt { sfx, at });
                                        }
                                    }
                                    None => {
                                        if let Some(out) = sfx_out.as_deref_mut() {
                                            out.write(sfx);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    NetMsg::WorldActors(actors) if net.is_client() => {
                        net.latest_actors = actors;
                    }
                    NetMsg::LevelFlow(flow) if net.is_client() => {
                        net.pending_level_flow = Some(flow);
                    }
                    _ => {}
                }
            }
        }
    }

    // Update RTT pings inside Host lobby & broadcast lobby sync when needed.
    if net.is_host() {
        let net_ref = &mut *net;
        if let Some(ref peer) = net_ref.peer {
            for slot in &mut net_ref.lobby.slots {
                if slot.occupied && !slot.owner.is_host() {
                    slot.ping_ms = peer.peer_rtt_ms(slot.owner);
                }
            }
        }
        if lobby_dirty {
            let bytes = NetMsg::LobbySync(net.lobby.clone()).encode();
            if let Some(ref mut peer) = net.peer {
                peer.broadcast_reliable(&bytes, true, now);
            }
        }
        // Late-joiner catch-up: send current scene + full RLE terrain grid!
        if !newly_joined_peers.is_empty() && *screen == GameScreen::Playing {
            let scene = build_scene_msg(
                net.peer.as_ref().map_or(1, |p| p.session_id()),
                *screen,
                *campaign_kind,
                &campaign,
                &versus,
                fail.restart_gen,
                net.lobby.player_count().max(1) as u8,
            );
            let scene_bytes = NetMsg::SceneStart(scene).encode();
            let flow_bytes = net
                .last_level_flow
                .clone()
                .map(|f| NetMsg::LevelFlow(f).encode());
            let rle_bytes = grid.as_deref().map(|g| {
                NetMsg::TerrainFullRle {
                    width: g.width as u16,
                    height: g.height as u16,
                    rle: encode_terrain_grid_rle(&g.cells),
                }
                .encode()
            });
            if let Some(ref mut peer) = net.peer {
                for pid in newly_joined_peers {
                    peer.send_reliable(pid, &scene_bytes, true, now);
                    if let Some(ref tb) = rle_bytes {
                        peer.send_reliable(pid, tb, false, now);
                    }
                    if let Some(ref fb) = flow_bytes {
                        peer.send_reliable(pid, fb, false, now);
                    }
                }
            }
        }
    }
}

pub(super) fn build_scene_msg(
    session_id: u8,
    screen: GameScreen,
    campaign_kind: CampaignKind,
    campaign: &CampaignState,
    versus: &VersusState,
    restart_gen: u16,
    player_count: u8,
) -> SceneStartMsg {
    let level_index = if versus.is_active() {
        versus.arena_index as u16
    } else {
        campaign.index as u16
    };
    let mut selected_bros = [0u8; MAX_LOCAL_PLAYERS];
    for (i, dst) in selected_bros.iter_mut().enumerate() {
        *dst = versus.selected_bros[i] as u8;
    }
    SceneStartMsg {
        session_id,
        screen_code: encode_screen(screen),
        campaign_kind: encode_campaign_kind(campaign_kind),
        versus_kind: encode_versus_kind(versus.kind),
        level_index,
        restart_gen,
        player_count,
        selected_bros,
    }
}

fn local_bro_kinematics(
    slot: u8,
    active_bro: Option<&ActiveBroDef>,
    coop_art: Option<&CoopArt>,
) -> (f32, f32) {
    let def = if slot == 0 {
        active_bro.map(|a| a.0)
    } else {
        coop_art.and_then(|a| a.def(slot))
    };
    let d = def.unwrap_or(bro_defs::BROS[0]);
    (d.speed, d.jump_force)
}

/// Runs right after `read_player_input`:
/// - **Host**: injects each remote client's `PlayerInput` into `CoopInputs<PlayerInput>`.
/// - **Client**: predicts local bro motion immediately (0 ms feel), records
///   numbered input ticks in `InputHistory`, and streams `ClientInput` to Host.
#[allow(clippy::too_many_arguments)]
pub fn net_apply_inputs(
    time: Res<Time>,
    mut net: ResMut<NetSession>,
    local_input: Res<PlayerInput>,
    mut coop_inputs: Option<ResMut<CoopInputs<PlayerInput>>>,
    grid: Option<Res<TerrainGrid>>,
    active_bro: Option<Res<ActiveBroDef>>,
    coop_art: Option<Res<CoopArt>>,
) {
    if !net.is_online() || net.chat.typing {
        return;
    }
    if net.is_host() {
        if let Some(coop) = coop_inputs.as_deref_mut() {
            for slot in 1..MAX_LOCAL_PLAYERS {
                if net.lobby.slots[slot].occupied && !net.lobby.slots[slot].owner.is_host() {
                    let inp = net.remote_inputs[slot];
                    *coop.get_mut(slot as u8) = inp;
                    // Clear edge-triggered `just_pressed` flags after handing them to simulation.
                    let r = &mut net.remote_inputs[slot];
                    r.jump_just_pressed = false;
                    r.jump_button_just_pressed = false;
                    r.fire_just_pressed = false;
                    r.respawn_just_pressed = false;
                    r.cycle_bro_just_pressed = false;
                    r.special_just_pressed = false;
                    r.melee_just_pressed = false;
                    r.flex_just_pressed = false;
                }
            }
        }
    } else if net.is_client() {
        // Latch edge-triggered presses across frames so high-refresh displays
        // (e.g. 120 Hz ProMotion) never drop a jump/fire/special/melee press.
        let p = &mut net.pending_client_input;
        p.move_x = local_input.move_x;
        p.move_y = local_input.move_y;
        p.jump_held = local_input.jump_held;
        p.fire_held = local_input.fire_held;
        p.special_held = local_input.special_held;
        p.melee_held = local_input.melee_held;
        p.dash_held = local_input.dash_held;
        p.flex_held = local_input.flex_held;
        p.jump_just_pressed |= local_input.jump_just_pressed;
        p.jump_button_just_pressed |= local_input.jump_button_just_pressed;
        p.fire_just_pressed |= local_input.fire_just_pressed;
        p.respawn_just_pressed |= local_input.respawn_just_pressed;
        p.cycle_bro_just_pressed |= local_input.cycle_bro_just_pressed;
        p.special_just_pressed |= local_input.special_just_pressed;
        p.melee_just_pressed |= local_input.melee_just_pressed;
        p.flex_just_pressed |= local_input.flex_just_pressed;

        let has_edge = p.jump_just_pressed
            || p.jump_button_just_pressed
            || p.fire_just_pressed
            || p.respawn_just_pressed
            || p.cycle_bro_just_pressed
            || p.special_just_pressed
            || p.melee_just_pressed
            || p.flex_just_pressed;
        net.input_accum += time.delta_secs().clamp(0.0, 0.05);
        if has_edge || net.input_accum >= INPUT_INTERVAL {
            let step_dt = net.input_accum.clamp(0.004, 0.0334);
            net.input_accum = 0.0;
            let to_send = net.pending_client_input;
            let p = &mut net.pending_client_input;
            p.jump_just_pressed = false;
            p.jump_button_just_pressed = false;
            p.fire_just_pressed = false;
            p.respawn_just_pressed = false;
            p.cycle_bro_just_pressed = false;
            p.special_just_pressed = false;
            p.melee_just_pressed = false;
            p.flex_just_pressed = false;

            let local_slot = net.local_slot;
            let seq = net.input_history.push(step_dt, to_send);
            if let (Some(g), Some(pred)) = (grid.as_deref(), net.pred_state.as_mut()) {
                let (speed, jump) =
                    local_bro_kinematics(local_slot, active_bro.as_deref(), coop_art.as_deref());
                step_predicted_bro(pred, g, &to_send, speed, jump, step_dt);
            }

            let bytes = NetMsg::ClientInput {
                slot: net.local_slot,
                seq,
                input: to_send,
            }
            .encode();
            if let Some(ref mut peer) = net.peer {
                peer.send_unreliable(PeerId::HOST, &bytes, false);
            }
        }
    }
}

/// Runs on Host after gameplay systems and before `play_sfx`:
/// captures combat [`VfxEvent`]s, [`Sfx`], and spatial [`SfxAt`] emitted during
/// this tick and streams compact unreliable batches to all connected Clients.
pub fn net_capture_combat_events(
    mut net: ResMut<NetSession>,
    mut vfx_reader: Option<MessageReader<VfxEvent>>,
    mut sfx_reader: Option<MessageReader<Sfx>>,
    mut sfx_at_reader: Option<MessageReader<SfxAt>>,
) {
    let active = net.is_host()
        && net
            .peer
            .as_ref()
            .is_some_and(|p| !p.connected_peers().is_empty());
    if !active {
        if let Some(r) = vfx_reader.as_mut() {
            r.clear();
        }
        if let Some(r) = sfx_reader.as_mut() {
            r.clear();
        }
        if let Some(r) = sfx_at_reader.as_mut() {
            r.clear();
        }
        return;
    }

    if let Some(r) = vfx_reader.as_mut() {
        let mut batch: Vec<NetVfxEvent> = Vec::new();
        for ev in r.read() {
            if let Some(net_ev) = NetVfxEvent::from_vfx(ev) {
                batch.push(net_ev);
                if batch.len() >= 24 {
                    let bytes = NetMsg::VfxBatch(std::mem::take(&mut batch)).encode();
                    if let Some(ref mut peer) = net.peer {
                        peer.broadcast_unreliable(&bytes, false);
                    }
                }
            }
        }
        if !batch.is_empty() {
            let bytes = NetMsg::VfxBatch(batch).encode();
            if let Some(ref mut peer) = net.peer {
                peer.broadcast_unreliable(&bytes, false);
            }
        }
    }

    let mut sfx_batch: Vec<NetSfxEvent> = Vec::new();
    let mut seen_ids: Vec<u16> = Vec::new();
    if let Some(r) = sfx_reader.as_mut() {
        for &sfx in r.read() {
            let id = sfx as u16;
            if !seen_ids.contains(&id) {
                seen_ids.push(id);
                sfx_batch.push(NetSfxEvent::from_sfx(sfx, None));
            }
        }
    }
    if let Some(r) = sfx_at_reader.as_mut() {
        for &ev in r.read() {
            let id = ev.sfx as u16;
            if !seen_ids.contains(&id) {
                seen_ids.push(id);
                sfx_batch.push(NetSfxEvent::from_sfx(ev.sfx, Some(ev.at)));
            }
        }
    }
    if !sfx_batch.is_empty() {
        sfx_batch.truncate(24);
        let bytes = NetMsg::SfxBatch(sfx_batch).encode();
        if let Some(ref mut peer) = net.peer {
            peer.broadcast_unreliable(&bytes, false);
        }
    }
}

fn sprite_cell_coords(sprite: &Sprite) -> (u8, u8) {
    if let Some(rect) = sprite.rect {
        let col = (rect.min.x / 32.0).round().clamp(0.0, 255.0) as u8;
        let row = (rect.min.y / 32.0).round().clamp(0.0, 255.0) as u8;
        (col, row)
    } else {
        (0, 0)
    }
}

fn color_to_rgb_u8(color: Color) -> [u8; 3] {
    let s = color.to_srgba();
    [
        (s.red.clamp(0.0, 1.0) * 255.0).round() as u8,
        (s.green.clamp(0.0, 1.0) * 255.0).round() as u8,
        (s.blue.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

fn sprite_size_u8(sprite: &Sprite, fallback: Vec2) -> (u8, u8) {
    let sz = sprite.custom_size.unwrap_or(fallback);
    (
        sz.x.round().clamp(2.0, 64.0) as u8,
        sz.y.round().clamp(2.0, 64.0) as u8,
    )
}

pub(super) fn quat_to_mrad(q: Quat) -> i16 {
    let angle = q.to_euler(EulerRot::XYZ).2;
    (angle * 1000.0).round().clamp(-3142.0, 3142.0) as i16
}

/// Runs on Host after gameplay update:
/// - Broadcasts `SceneStart` whenever the level/mode changes (`SessionId` bump).
/// - Diffs `TerrainGrid::cells` against `terrain_shadow` and broadcasts `TerrainDelta` reliably.
/// - Broadcasts 60 Hz `WorldSnapshot` (players with exact body/gun frames,
///   enemies, projectiles, camera, Versus scores) unreliably.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_host_broadcast(
    (time, screen, versus): (Res<Time>, Res<GameScreen>, Res<VersusState>),
    (roster, active_bro, coop_art, grid): (
        Option<Res<CoopRoster>>,
        Option<Res<ActiveBroDef>>,
        Option<Res<crate::coop::CoopArt>>,
        Option<Res<TerrainGrid>>,
    ),
    (cam_q, players, guns, mooks): (
        Query<&Transform, With<ParallaxCamera>>,
        Query<
            (
                Option<&PlayerSlot>,
                &Player,
                &Transform,
                &Sprite,
                Option<&PlayerLife>,
            ),
            Without<GunVisual>,
        >,
        Query<
            (
                Option<&PlayerSlot>,
                &Transform,
                &Sprite,
                Option<&Visibility>,
            ),
            With<GunVisual>,
        >,
        Query<(&Mook, &Transform)>,
    ),
    (bullets, grenades, enemy_bullets): (
        Query<(&Bullet, &Transform, &Sprite)>,
        Query<(&Grenade, &Transform, &Sprite)>,
        Query<(&EnemyBullet, &Transform, &Sprite)>,
    ),
    mut net: ResMut<NetSession>,
) {
    if !net.is_host() {
        return;
    }
    let has_clients = net
        .peer
        .as_ref()
        .is_some_and(|p| !p.connected_peers().is_empty());
    let now = net.clock;

    // Scene transitions are broadcast across all screens by `net_host_scene_sync`.
    if !has_clients || *screen != GameScreen::Playing {
        return;
    }

    // 2. Reliable `TerrainGrid` cell delta broadcast.
    if let Some(g) = grid.as_deref() {
        if net.terrain_dims != (g.width, g.height) || net.terrain_shadow.len() != g.width * g.height
        {
            net.terrain_dims = (g.width, g.height);
            net.terrain_shadow.clear();
            for row in &g.cells {
                net.terrain_shadow.extend_from_slice(row);
            }
        } else {
            let mut deltas = Vec::new();
            for r in 0..g.height {
                let base = r * g.width;
                for c in 0..g.width {
                    let cur = g.cells[r][c];
                    if net.terrain_shadow[base + c] != cur {
                        net.terrain_shadow[base + c] = cur;
                        deltas.push((c as u16, r as u16, cur));
                    }
                }
            }
            if !deltas.is_empty() {
                let bytes = NetMsg::TerrainDelta { cells: deltas }.encode();
                if let Some(ref mut peer) = net.peer {
                    peer.broadcast_reliable(&bytes, false, now);
                }
            }
        }
    }

    // 3. Unreliable 60 Hz `WorldSnapshot` (`SyncController`).
    net.snapshot_accum += time.delta_secs().clamp(0.0, 0.05);
    if net.snapshot_accum < SNAPSHOT_INTERVAL {
        return;
    }
    net.snapshot_accum = 0.0;

    let cam_pos = cam_q
        .single()
        .map(|tf| tf.translation.truncate())
        .unwrap_or(Vec2::ZERO);

    // Collect each slot's exact gun sprite cell, visibility, and local offset.
    let mut gun_info: [(u8, u8, bool, Vec2); MAX_LOCAL_PLAYERS] =
        [(0, 0, false, Vec2::ZERO); MAX_LOCAL_PLAYERS];
    let mut has_gun: [bool; MAX_LOCAL_PLAYERS] = [false; MAX_LOCAL_PLAYERS];
    for (slot_opt, gtf, gsp, gvis) in &guns {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0 as usize;
        if slot < MAX_LOCAL_PLAYERS {
            let (gc, gr) = sprite_cell_coords(gsp);
            let hidden = matches!(gvis, Some(Visibility::Hidden));
            gun_info[slot] = (gc, gr, hidden, gtf.translation.truncate());
            has_gun[slot] = true;
        }
    }

    let mut snap_players = Vec::with_capacity(MAX_LOCAL_PLAYERS);
    for (slot_opt, player, tf, sp, life) in &players {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
        let bro_id = if slot == 0 {
            active_bro.as_deref().map_or(0, |a| a.0.id as u8)
        } else {
            coop_art
                .as_deref()
                .and_then(|a| a.def(slot))
                .map_or(0, |d| d.id as u8)
        };
        let lives = roster
            .as_deref()
            .map_or(1, |r| r.lives(slot).clamp(0, 99) as u8);
        let (body_col, body_row) = sprite_cell_coords(sp);
        let body_pos = tf.translation.truncate();
        let (gun_col, gun_row, gun_hidden, gun_offset_x, gun_offset_y) =
            if (slot as usize) < MAX_LOCAL_PLAYERS && has_gun[slot as usize] {
                let (gc, gr, hidden, gpos) = gun_info[slot as usize];
                let off = gpos - body_pos;
                (
                    gc,
                    gr,
                    hidden,
                    off.x.round().clamp(-120.0, 120.0) as i8,
                    off.y.round().clamp(-120.0, 120.0) as i8,
                )
            } else {
                (0, 0, false, 0, 0)
            };
        snap_players.push(PlayerSnapshot {
            slot,
            pos: body_pos - Vec2::Y * SPRITE_OFFSET_Y,
            vel: player.vel,
            facing: if player.facing < 0.0 { -1 } else { 1 },
            dead: life.is_some_and(|l| l.dead),
            grounded: player.grounded,
            special_ammo: player.special_ammo,
            lives,
            bro_id,
            body_col,
            body_row,
            gun_col,
            gun_row,
            gun_hidden,
            gun_offset_x,
            gun_offset_y,
            last_input_seq: net
                .remote_input_seqs
                .get(slot as usize)
                .copied()
                .unwrap_or(0),
        });
    }

    // Prioritize up to 32 nearest-to-camera mooks so the snapshot fits in a single UDP packet.
    let mut enemy_candidates: Vec<(f32, EnemySnapshot)> = mooks
        .iter()
        .enumerate()
        .map(|(idx, (mook, tf))| {
            let pos = tf.translation.truncate();
            let dist_sq = pos.distance_squared(cam_pos);
            (
                dist_sq,
                EnemySnapshot {
                    index: idx as u16,
                    pos,
                    facing: if mook.facing < 0.0 { -1 } else { 1 },
                    alive: mook.alive,
                },
            )
        })
        .collect();
    if enemy_candidates.len() > 32 {
        enemy_candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        enemy_candidates.truncate(32);
    }
    let snap_enemies: Vec<EnemySnapshot> = enemy_candidates.into_iter().map(|(_, e)| e).collect();

    // Prioritize up to 32 nearest active projectiles (`Bullet`, `Grenade`, `EnemyBullet`).
    let mut proj_candidates: Vec<(f32, ProjectileSnapshot)> = Vec::new();
    for (b, tf, sp) in &bullets {
        let pos = tf.translation.truncate();
        let kind = if b.def.explode_range > 0.0 {
            PROJ_KIND_ROCKET
        } else {
            PROJ_KIND_BULLET
        };
        let (sx, sy) = sprite_size_u8(sp, Vec2::new(16.0, 16.0));
        let rgb = color_to_rgb_u8(sp.color);
        proj_candidates.push((
            pos.distance_squared(cam_pos),
            ProjectileSnapshot {
                kind,
                pos,
                rot_mrad: quat_to_mrad(tf.rotation),
                flip_x: sp.flip_x,
                size_x: sx,
                size_y: sy,
                color_rgb: rgb,
            },
        ));
    }
    for (_, tf, sp) in &grenades {
        let pos = tf.translation.truncate();
        let (sx, sy) = sprite_size_u8(sp, Vec2::new(10.0, 10.0));
        let rgb = color_to_rgb_u8(sp.color);
        proj_candidates.push((
            pos.distance_squared(cam_pos),
            ProjectileSnapshot {
                kind: PROJ_KIND_GRENADE,
                pos,
                rot_mrad: quat_to_mrad(tf.rotation),
                flip_x: sp.flip_x,
                size_x: sx,
                size_y: sy,
                color_rgb: rgb,
            },
        ));
    }
    for (_, tf, sp) in &enemy_bullets {
        let pos = tf.translation.truncate();
        let (sx, sy) = sprite_size_u8(sp, Vec2::new(10.0, 10.0));
        let mut rgb = color_to_rgb_u8(sp.color);
        if rgb == [255, 255, 255] {
            rgb = [255, 160, 130];
        }
        proj_candidates.push((
            pos.distance_squared(cam_pos),
            ProjectileSnapshot {
                kind: PROJ_KIND_ENEMY_BULLET,
                pos,
                rot_mrad: quat_to_mrad(tf.rotation),
                flip_x: sp.flip_x,
                size_x: sx,
                size_y: sy,
                color_rgb: rgb,
            },
        ));
    }
    if proj_candidates.len() > 32 {
        proj_candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        proj_candidates.truncate(32);
    }
    let snap_projectiles: Vec<ProjectileSnapshot> =
        proj_candidates.into_iter().map(|(_, p)| p).collect();

    let mut kills = [0u16; MAX_LOCAL_PLAYERS];
    let mut wins = [0u16; MAX_LOCAL_PLAYERS];
    for i in 0..MAX_LOCAL_PLAYERS {
        kills[i] = versus.kills[i].min(u16::MAX as u32) as u16;
        wins[i] = versus.round_wins[i].min(u16::MAX as u32) as u16;
    }

    let snap = WorldSnapshot {
        timestamp: now,
        cam_pos,
        players: snap_players,
        enemies: snap_enemies,
        projectiles: snap_projectiles,
        versus_round_over: versus.round_over,
        versus_winner: versus.winner.map_or(-1, |w| w as i8),
        versus_is_draw: versus.is_draw,
        versus_kills: kills,
        versus_wins: wins,
    };
    let bytes = NetMsg::WorldSnapshot(snap).encode();
    if let Some(ref mut peer) = net.peer {
        peer.broadcast_unreliable(&bytes, false);
    }
}

/// Runs on remote Clients during `GameScreen::Playing`:
/// samples [`InterpBuffer`] per player slot and applies exact Host sprite
/// frames, transforms, visibility, bro swaps, lives, ammo, camera position,
/// enemies, pooled projectiles, and Versus scores.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_client_apply(
    mut commands: Commands,
    time: Res<Time>,
    mut net: ResMut<NetSession>,
    (mut roster, mut versus, extraction, grid): (
        Option<ResMut<CoopRoster>>,
        Option<ResMut<VersusState>>,
        Option<Res<ExtractionState>>,
        Option<Res<TerrainGrid>>,
    ),
    (active_bro, coop_art, mut pending_bro, mut coop_pending): (
        Option<Res<ActiveBroDef>>,
        Option<Res<CoopArt>>,
        Option<ResMut<PendingBroSwitch>>,
        Option<ResMut<CoopPendingSwitches>>,
    ),
    (doodad_sprites, player_sprites): (Option<Res<DoodadSprites>>, Option<Res<PlayerSprites>>),
    mut set: ParamSet<(
        Query<&mut Transform, With<ParallaxCamera>>,
        Query<
            (
                Option<&PlayerSlot>,
                &mut Player,
                &mut Transform,
                &mut Sprite,
                Option<&mut Visibility>,
                Option<&mut PlayerIntro>,
                Option<&mut PlayerLife>,
            ),
            (Without<GunVisual>, Without<NetProjectileVisual>),
        >,
        Query<
            (
                Option<&PlayerSlot>,
                &mut Transform,
                &mut Sprite,
                Option<&mut Visibility>,
            ),
            (With<GunVisual>, Without<NetProjectileVisual>),
        >,
        Query<
            (&mut Mook, &mut Transform, &mut Sprite, &mut Visibility),
            Without<NetProjectileVisual>,
        >,
        Query<(
            &NetProjectileVisual,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
        )>,
    )>,
) {
    if !net.is_client() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let sample_now = net.clock + net.host_clock_offset.unwrap_or(0.0);
    let mut sampled: [Option<PlayerSnapshot>; MAX_LOCAL_PLAYERS] = Default::default();
    for (slot, s) in sampled.iter_mut().enumerate() {
        *s = net.player_interps[slot].sample(sample_now);
    }

    // Server Reconciliation for the local player's bro (`Hero.IsMine`).
    let local_slot = net.local_slot as usize;
    let extracting = extraction.as_deref().is_some_and(|e| e.is_over());
    if let Some(ref ws) = net.latest_world
        && ws.timestamp > net.last_reconciled_ts
        && let Some(auth) = ws.players.iter().find(|p| p.slot as usize == local_slot)
    {
        let auth_clone = auth.clone();
        let ts = ws.timestamp;
        net.last_reconciled_ts = ts;
        if auth_clone.dead || extracting {
            net.pred_state = None;
            net.pred_visual_offset = Vec2::ZERO;
            net.input_history.clear();
        } else if let Some(g) = grid.as_deref() {
            let (speed, jump) =
                local_bro_kinematics(net.local_slot, active_bro.as_deref(), coop_art.as_deref());
            let net_ref = &mut *net;
            reconcile_local_bro(
                &mut net_ref.pred_state,
                &mut net_ref.pred_visual_offset,
                &mut net_ref.input_history,
                g,
                auth_clone.pos,
                auth_clone.vel,
                if auth_clone.facing < 0 { -1.0 } else { 1.0 },
                auth_clone.grounded,
                auth_clone.last_input_seq,
                speed,
                jump,
            );
        }
    }
    net.pred_visual_offset = tick_visual_offset(net.pred_visual_offset, dt);

    let local_pred_visual = net
        .pred_state
        .filter(|_| !extracting)
        .map(|ps| (ps, ps.pos + net.pred_visual_offset));

    for (slot_opt, mut player, mut tf, mut sprite, mut vis, mut intro, mut life) in &mut set.p1() {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0 as usize;
        let Some(ref snap) = sampled[slot] else {
            continue;
        };
        let use_pred = slot == local_slot && !snap.dead && local_pred_visual.is_some();
        if let (true, Some((pred, visual_pos))) = (use_pred, local_pred_visual) {
            tf.translation.x = visual_pos.x;
            tf.translation.y = visual_pos.y + SPRITE_OFFSET_Y;
            player.vel = pred.vel;
            player.facing = pred.facing;
            player.grounded = pred.grounded;
            sprite.flip_x = pred.facing < 0.0;
            // Use Host's exact frame for special/combat/wall/ladder/duck poses;
            // drive instant 0 ms run/air/idle frames during normal movement.
            let host_special_pose =
                snap.body_row >= 3 || (snap.body_row == 0 && snap.body_col >= 6);
            let (col, row) = if host_special_pose {
                (snap.body_col as usize, snap.body_row as usize)
            } else if !pred.grounded {
                net.pred_anim_time += dt;
                let f = (net.pred_anim_time * 12.0) as usize % 3;
                if pred.vel.y > 20.0 {
                    (if pred.vel.x.abs() > 50.0 { f } else { 6 + f }, 2)
                } else {
                    (
                        if pred.vel.x.abs() > 50.0 {
                            3 + f
                        } else {
                            9 + f
                        },
                        2,
                    )
                }
            } else if pred.vel.x.abs() > 12.0 {
                net.pred_anim_time += dt;
                (((net.pred_anim_time * 14.0) as usize) % 8, 1)
            } else {
                net.pred_anim_time = 0.0;
                (snap.body_col as usize, snap.body_row as usize)
            };
            sprite.rect = Some(Rect::new(
                col as f32 * 32.0,
                row as f32 * 32.0,
                (col + 1) as f32 * 32.0,
                (row + 1) as f32 * 32.0,
            ));
        } else {
            tf.translation.x = snap.pos.x;
            tf.translation.y = snap.pos.y + SPRITE_OFFSET_Y;
            player.vel = snap.vel;
            player.facing = if snap.facing < 0 { -1.0 } else { 1.0 };
            player.grounded = snap.grounded;
            sprite.flip_x = snap.facing < 0;
            // Apply exact Host body animation cell (idle/run/sprint/duck/ladder/wall/melee/special).
            let (col, row) = (snap.body_col as usize, snap.body_row as usize);
            sprite.rect = Some(Rect::new(
                col as f32 * 32.0,
                row as f32 * 32.0,
                (col + 1) as f32 * 32.0,
                (row + 1) as f32 * 32.0,
            ));
        }
        player.special_ammo = snap.special_ammo;
        if let Some(i) = intro.as_deref_mut() {
            i.pending = false;
        }
        if let Some(v) = vis.as_deref_mut() {
            *v = if snap.dead {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
        if let Some(l) = life.as_deref_mut() {
            l.dead = snap.dead;
        }
        if let Some(r) = roster.as_deref_mut() {
            r.set_lives(slot as u8, snap.lives as i32);
        }
        // Keep Client bro sprite & HUD portrait synced with Host's `bro_id`.
        if let Some(target_def) = bro_defs::by_id(snap.bro_id as usize) {
            if slot == 0 {
                let cur_id = active_bro.as_deref().map_or(usize::MAX, |a| a.0.id);
                if cur_id != target_def.id
                    && let Some(pb) = pending_bro.as_deref_mut()
                    && pb.0.is_none()
                {
                    pb.0 = Some(*target_def);
                    pb.1 = false;
                }
            } else {
                let cur_id = coop_art
                    .as_deref()
                    .and_then(|a| a.def(slot as u8))
                    .map_or(usize::MAX, |d| d.id);
                if cur_id != target_def.id
                    && let Some(cp) = coop_pending.as_deref_mut()
                {
                    cp.queue(slot as u8, *target_def, false);
                }
            }
        }
    }

    for (slot_opt, mut tf, mut sprite, mut vis) in &mut set.p2() {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0 as usize;
        let Some(ref snap) = sampled[slot] else {
            continue;
        };
        let (base_pos, facing_left) = if slot == local_slot
            && !snap.dead
            && let Some((pred, visual_pos)) = local_pred_visual
        {
            (visual_pos, pred.facing < 0.0)
        } else {
            (snap.pos, snap.facing < 0)
        };
        tf.translation.x = base_pos.x + snap.gun_offset_x as f32;
        tf.translation.y = base_pos.y + SPRITE_OFFSET_Y + snap.gun_offset_y as f32;
        sprite.flip_x = facing_left;
        let (gc, gr) = (snap.gun_col as usize, snap.gun_row as usize);
        sprite.rect = Some(Rect::new(
            gc as f32 * 32.0,
            gr as f32 * 32.0,
            (gc + 1) as f32 * 32.0,
            (gr + 1) as f32 * 32.0,
        ));
        if let Some(v) = vis.as_deref_mut() {
            *v = if snap.dead || snap.gun_hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
    }

    if let Some(ref ws) = net.latest_world {
        let cam_alpha = 1.0 - (-18.0 * dt).exp();
        let enemy_alpha = 1.0 - (-22.0 * dt).exp();
        if let Ok(mut cam) = set.p0().single_mut() {
            let dist = cam.translation.truncate().distance(ws.cam_pos);
            if dist > 200.0 {
                cam.translation.x = ws.cam_pos.x;
                cam.translation.y = ws.cam_pos.y;
            } else {
                cam.translation.x = cam.translation.x.lerp(ws.cam_pos.x, cam_alpha);
                cam.translation.y = cam.translation.y.lerp(ws.cam_pos.y, cam_alpha);
            }
        }
        for (idx, (mut mook, mut tf, mut sprite, mut vis)) in set.p3().iter_mut().enumerate() {
            if let Some(es) = ws.enemies.iter().find(|e| e.index as usize == idx) {
                tf.translation.x = tf.translation.x.lerp(es.pos.x, enemy_alpha);
                tf.translation.y = tf.translation.y.lerp(es.pos.y, enemy_alpha);
                mook.facing = if es.facing < 0 { -1.0 } else { 1.0 };
                mook.alive = es.alive;
                sprite.flip_x = es.facing < 0;
                *vis = if es.alive {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        }
        // Update pooled projectile visuals (`Bullet`, `Grenade`, `EnemyBullet`)
        // using authentic transparent projectile / grenade sprites.
        let bullet_img = doodad_sprites.as_deref().map(|d| d.bullet.clone());
        let grenade_img = player_sprites
            .as_deref()
            .map(|p| p.grenade.clone())
            .or_else(|| bullet_img.clone());
        let pick_tex = |kind: u8| -> Option<Handle<Image>> {
            if kind == PROJ_KIND_GRENADE {
                grenade_img.clone()
            } else {
                bullet_img.clone()
            }
        };
        let mut max_existing = 0usize;
        for (tag, mut tf, mut sp, mut vis) in &mut set.p4() {
            max_existing = max_existing.max(tag.0 + 1);
            if let Some(pr) = ws.projectiles.get(tag.0) {
                if let Some(tex) = pick_tex(pr.kind) {
                    sp.image = tex;
                }
                sp.rect = (pr.kind != PROJ_KIND_GRENADE).then_some(Rect::new(0.0, 0.0, 16.0, 16.0));
                tf.translation.x = pr.pos.x;
                tf.translation.y = pr.pos.y;
                tf.translation.z = Z_NET_PROJECTILE;
                tf.rotation = Quat::from_rotation_z(pr.rot_mrad as f32 / 1000.0);
                sp.flip_x = pr.flip_x;
                sp.custom_size = Some(Vec2::new(pr.size_x as f32, pr.size_y as f32));
                sp.color = Color::srgb(
                    pr.color_rgb[0] as f32 / 255.0,
                    pr.color_rgb[1] as f32 / 255.0,
                    pr.color_rgb[2] as f32 / 255.0,
                );
                *vis = Visibility::Inherited;
            } else {
                *vis = Visibility::Hidden;
            }
        }
        if ws.projectiles.len() > max_existing {
            for (idx, pr) in ws.projectiles.iter().enumerate().skip(max_existing) {
                if let Some(tex) = pick_tex(pr.kind) {
                    commands.spawn((
                        NetProjectileVisual(idx),
                        Sprite {
                            image: tex,
                            rect: (pr.kind != PROJ_KIND_GRENADE)
                                .then_some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            color: Color::srgb(
                                pr.color_rgb[0] as f32 / 255.0,
                                pr.color_rgb[1] as f32 / 255.0,
                                pr.color_rgb[2] as f32 / 255.0,
                            ),
                            flip_x: pr.flip_x,
                            custom_size: Some(Vec2::new(pr.size_x as f32, pr.size_y as f32)),
                            ..default()
                        },
                        Transform::from_xyz(pr.pos.x, pr.pos.y, Z_NET_PROJECTILE)
                            .with_rotation(Quat::from_rotation_z(pr.rot_mrad as f32 / 1000.0)),
                    ));
                }
            }
        }
        if let Some(vs) = versus.as_deref_mut()
            && vs.is_active()
        {
            vs.round_over = ws.versus_round_over;
            vs.winner = (ws.versus_winner >= 0).then_some(ws.versus_winner as u8);
            vs.is_draw = ws.versus_is_draw;
            for i in 0..MAX_LOCAL_PLAYERS {
                vs.kills[i] = ws.versus_kills[i] as u32;
                vs.round_wins[i] = ws.versus_wins[i] as u32;
            }
        }
    }
}
