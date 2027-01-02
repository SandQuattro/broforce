//! Runtime Host & Client network synchronization systems (`SyncController`,
//! `RPCBatcher`, `Registry`, `GameModeController.LoadNextScene`).

use bevy::prelude::*;
use platformer_core::net::{NetEvent, PeerId};

use crate::acid::Acid;
use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::bosses::PilotedMech;
use crate::coop::{CoopArt, CoopInputs, CoopRoster, MAX_LOCAL_PLAYERS, PlayerSlot, slot_of};
use crate::cutscene::CutsceneState;
use crate::extraction::{ExtractionPhase, ExtractionState};
use crate::flow::MissionFail;
use crate::helicopter::Helicopter;
use crate::input::PlayerInput;
use crate::menu::GameScreen;
use crate::player::parachute::Parachute;
use crate::player::{
    ActiveBroDef, ActiveSpecialBuffs, CoopBuffs, GunVisual, Player, PlayerIntro, PlayerLife,
    PlayerMelee, PlayerStun, SPRITE_OFFSET_Y, TERRAIN_HALF,
};
use crate::terrain::{
    OneWayPlatform, OneWayPlatforms, TerrainGrid, standing_on_one_way_platform, standing_on_solid,
};
use crate::versus::VersusState;
use crate::world_map::online::HostMap;

use super::NetSession;
use super::ground::Ground;
use super::mirror::capture::Stagehand;
use super::mirror::show::{HeroSeen, Mirror};
use super::mirror::store::Receipt;
use super::predict::{
    reconcile_local_bro, safe_visual_pos, step_predicted_bro, tick_visual_offset,
};
use super::protocol::{HeroSnapshot, MAX_PLATFORMS, NetMsg, SceneStartMsg, WorldSnapshot};

const SNAPSHOT_INTERVAL: f32 = 1.0 / 60.0;
const INPUT_INTERVAL: f32 = 1.0 / 60.0;
const REMOTE_INPUT_STALE_SECS: f64 = 0.25;
const CLIENT_WORLD_STALE_SECS: f64 = 0.20;
const MAX_CATCHUP_STEPS: usize = 3;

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
        4 => GameScreen::Paused,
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

/// Polls UDP sockets using real monotonic wall time, maintains lobby roster /
/// ping / chat, and applies Host `SceneStart` transitions on Clients.
pub fn net_poll_and_dispatch(
    time_real: Res<Time<Real>>,
    mut net: ResMut<NetSession>,
    mut screen: ResMut<GameScreen>,
    mut versus: ResMut<VersusState>,
    mut roster: Option<ResMut<CoopRoster>>,
    mut stagehand: ResMut<Stagehand>,
    (mut mirror, mut map): (ResMut<Mirror>, ResMut<HostMap>),
) {
    net.clock += time_real.delta_secs_f64();
    net.chat.tick(time_real.delta_secs().min(0.05));
    let now = net.clock;

    // Keep Host LAN beacon up to date with current player count & in-game flag.
    if net.is_host() {
        let count = net.lobby.player_count().max(1) as u8;
        let in_game = matches!(*screen, GameScreen::Playing | GameScreen::Paused);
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
                    net.remote_inputs[slot] = PlayerInput::default();
                    net.remote_input_seqs[slot] = 0;
                    net.remote_input_seen_at[slot] = now;
                    stagehand.sender.welcome(1 << slot);
                    // In Campaign/Arcade/BossRush or Lobby/HeroSelect, join immediately;
                    // mid-round Versus late-joiners stay in `lobby.slots` until next round
                    // so `versus.participants` and score tally stay exact!
                    let in_versus_round = versus.is_active()
                        && matches!(*screen, GameScreen::Playing | GameScreen::Paused);
                    if !in_versus_round && let Some(r) = roster.as_deref_mut() {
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
                    if peer == PeerId::HOST {
                        let msg = format!("CLOUD ROOM CLOSED ({reason})").to_uppercase();
                        net.stop();
                        versus.stop();
                        net.status_msg = msg.clone();
                        net.chat.push(None, "SYSTEM", msg);
                        *screen = GameScreen::Online;
                        return;
                    }
                    if let Some(slot) = net.lobby.slot_for_peer(peer) {
                        let name = net.lobby.slots[slot].name.clone();
                        net.lobby.slots[slot] = Default::default();
                        net.remote_inputs[slot] = PlayerInput::default();
                        net.remote_input_seqs[slot] = 0;
                        net.remote_input_seen_at[slot] = 0.0;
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
                    net.stop();
                    net.status_msg = msg.clone();
                    net.chat.push(None, "SYSTEM", msg);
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
                mirror.meet_host();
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
                            && seq > net.remote_input_seqs[expected_slot]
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
                            net.remote_input_seen_at[expected_slot] = now;
                        }
                    }
                    NetMsg::LobbySync(state) if net.is_client() => {
                        if let Some(my_id) = net.peer.as_ref().map(|p| p.my_peer_id())
                            && let Some(slot) = state.slot_for_peer(my_id)
                        {
                            net.local_slot = slot as u8;
                        }
                        net.lobby = state;
                    }
                    NetMsg::SceneStart(scene) if net.is_client() => {
                        if scene.scene_gen < net.active_scene_gen {
                            continue;
                        }
                        if let Some(ref mut peer) = net.peer {
                            peer.set_session_id(scene.session_id);
                        }
                        let target_screen = decode_screen(scene.screen_code);
                        if target_screen == GameScreen::MainMenu {
                            net.stop();
                            *screen = GameScreen::MainMenu;
                            return;
                        }
                        if net.active_scene_gen != scene.scene_gen {
                            net.active_scene_gen = scene.scene_gen;
                            net.reset_client_scene_state();
                            net.last_world_received_at = now;
                            mirror.clear(scene.scene_gen);
                            map.clear();
                        }
                        // Never overwrite Client's local Pause overlay while Host stays in Playing.
                        if !(target_screen == GameScreen::Playing && *screen == GameScreen::Paused)
                        {
                            *screen = target_screen;
                        }
                    }
                    NetMsg::WorldSnapshot(ws) if net.is_client() => {
                        if ws.scene_gen != 0 && ws.scene_gen != net.active_scene_gen {
                            continue;
                        }
                        if ws.snap_seq <= net.last_world_seq {
                            continue;
                        }
                        net.last_world_seq = ws.snap_seq;
                        net.last_world_received_at = now;
                        net.host_paused = ws.host_paused;
                        net.host_time_scale = ws.time_scale.clamp(0.05, 2.0);
                        mirror.note(now, ws.timestamp);
                        if let Some(hero) = &ws.hero {
                            hero.ground.lay(&mut net.ground);
                        }
                        net.latest_world = Some(ws);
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
                    NetMsg::Mirror(packet) if net.is_client() => mirror.take(now, &packet),
                    NetMsg::Map(time, view) if net.is_client() => {
                        mirror.note(now, time);
                        map.take(time, *view);
                    }
                    NetMsg::MirrorReceipt(receipt) if net.is_host() => {
                        if let Some(slot) = net.lobby.slot_for_peer(from) {
                            stagehand.sender.confirm(1 << slot, &receipt);
                        }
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
        // Late-joiner catch-up: the mirror fills the current scene by itself.
        if !newly_joined_peers.is_empty()
            && !matches!(*screen, GameScreen::Online | GameScreen::MainMenu)
        {
            net.active_scene_gen = net.active_scene_gen.max(1);
            let scene = SceneStartMsg {
                session_id: net.peer.as_ref().map_or(1, |p| p.session_id()),
                scene_gen: net.active_scene_gen,
                screen_code: encode_screen(shared_screen(*screen)),
            };
            let scene_bytes = NetMsg::SceneStart(scene).encode();
            if let Some(ref mut peer) = net.peer {
                for pid in newly_joined_peers {
                    peer.send_reliable(pid, &scene_bytes, true, now);
                }
            }
        }
    }
}

/// Host `Paused` is `Playing` for everybody else, so pausing never ejects Clients.
fn shared_screen(screen: GameScreen) -> GameScreen {
    match screen {
        GameScreen::Paused => GameScreen::Playing,
        _ => screen,
    }
}

/// The client tells which pictures of the host he has got.
pub fn net_confirm_mirror(
    mut net: ResMut<NetSession>,
    mirror: Res<Mirror>,
    mut told: Local<Receipt>,
) {
    let receipt = mirror.receiver.receipt();
    if !net.is_client() || *told == receipt {
        return;
    }
    *told = receipt;
    let bytes = NetMsg::MirrorReceipt(receipt).encode();
    if let Some(peer) = &mut net.peer {
        peer.send_unreliable(PeerId::HOST, &bytes, false);
    }
}

/// A client may leave the scenes that have no pause menu.
pub fn net_client_leave(
    keys: Res<ButtonInput<KeyCode>>,
    mut net: ResMut<NetSession>,
    mut screen: ResMut<GameScreen>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
) {
    let has_no_menu = matches!(
        *screen,
        GameScreen::HeroSelect | GameScreen::Flight | GameScreen::Credits
    );
    if net.is_client() && has_no_menu && keys.just_pressed(KeyCode::Escape) {
        net.stop();
        emit_sfx(&mut sfx, Sfx::TargetBeep);
        *screen = GameScreen::MainMenu;
    }
}

/// Runs right after `read_player_input`:
/// - **Host**: injects each remote client's `PlayerInput` into `CoopInputs<PlayerInput>`
///   (clearing stale held inputs after 250 ms of silence; zeroing only Host's own slot 0
///   when Host types in chat).
/// - **Client**: predicts local bro motion only when in predictable free ground/air
///   state, records numbered input ticks in `InputHistory`, and streams `ClientInput`
///   (neutral when typing in chat or paused).
#[allow(clippy::too_many_arguments)]
pub fn net_apply_inputs(
    time_real: Res<Time<Real>>,
    screen: Res<GameScreen>,
    mut net: ResMut<NetSession>,
    mut local_input: ResMut<PlayerInput>,
    mut coop_inputs: Option<ResMut<CoopInputs<PlayerInput>>>,
) {
    if !net.is_online() {
        return;
    }
    if net.is_host() {
        let host_paused = *screen == GameScreen::Paused;
        if net.chat.typing || host_paused {
            *local_input = PlayerInput::default();
            if let Some(coop) = coop_inputs.as_deref_mut() {
                *coop.get_mut(0) = PlayerInput::default();
            }
        }
        let now = net.clock;
        if let Some(coop) = coop_inputs.as_deref_mut() {
            for slot in 1..MAX_LOCAL_PLAYERS {
                if net.lobby.slots[slot].occupied && !net.lobby.slots[slot].owner.is_host() {
                    if host_paused
                        || (net.remote_input_seen_at[slot] > 0.0
                            && now - net.remote_input_seen_at[slot] > REMOTE_INPUT_STALE_SECS)
                    {
                        net.remote_inputs[slot] = PlayerInput::default();
                    }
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
        if net.host_paused && *screen == GameScreen::Playing {
            net.pending_client_input = PlayerInput::default();
            net.input_history.clear();
            net.input_accum = 0.0;
            return;
        }
        let suppressed = net.chat.typing || *screen == GameScreen::Paused;
        let effective = if suppressed {
            PlayerInput::default()
        } else {
            *local_input
        };
        let p = &mut net.pending_client_input;
        p.move_x = effective.move_x;
        p.move_y = effective.move_y;
        p.jump_held = effective.jump_held;
        p.fire_held = effective.fire_held;
        p.special_held = effective.special_held;
        p.melee_held = effective.melee_held;
        p.dash_held = effective.dash_held;
        p.flex_held = effective.flex_held;
        p.jump_just_pressed |= effective.jump_just_pressed;
        p.jump_button_just_pressed |= effective.jump_button_just_pressed;
        p.fire_just_pressed |= effective.fire_just_pressed;
        p.respawn_just_pressed |= effective.respawn_just_pressed;
        p.cycle_bro_just_pressed |= effective.cycle_bro_just_pressed;
        p.special_just_pressed |= effective.special_just_pressed;
        p.melee_just_pressed |= effective.melee_just_pressed;
        p.flex_just_pressed |= effective.flex_just_pressed;

        let has_edge = p.jump_just_pressed
            || p.jump_button_just_pressed
            || p.fire_just_pressed
            || p.respawn_just_pressed
            || p.cycle_bro_just_pressed
            || p.special_just_pressed
            || p.melee_just_pressed
            || p.flex_just_pressed;
        net.input_accum += time_real.delta_secs().clamp(0.0, 0.05);

        let local_slot = net.local_slot;
        let world_fresh = net.last_world_received_at == 0.0
            || (net.clock - net.last_world_received_at) <= CLIENT_WORLD_STALE_SECS;
        let can_predict = *screen == GameScreen::Playing && !net.host_paused && world_fresh;
        let time_scale = net.host_time_scale.clamp(0.05, 2.0);
        let mut steps = 0usize;
        while steps < MAX_CATCHUP_STEPS
            && (net.input_accum >= INPUT_INTERVAL || (steps == 0 && has_edge))
        {
            let step_dt = if net.input_accum >= INPUT_INTERVAL {
                net.input_accum -= INPUT_INTERVAL;
                INPUT_INTERVAL
            } else {
                let d = net.input_accum.clamp(0.004, INPUT_INTERVAL);
                net.input_accum = 0.0;
                d
            };
            steps += 1;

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

            let pred_dt = step_dt * time_scale;
            let seq = net.input_history.push(pred_dt, to_send);
            let net = &mut *net;
            if can_predict
                && let (Some(pred), Some(ws)) = (&mut net.pred_state, &net.latest_world)
                && let Some(hero) = &ws.hero
            {
                let (speed, jump, jump_time) = hero.kinematics();
                let (grid, plats) = (&net.ground, &hero.platforms);
                step_predicted_bro(pred, grid, plats, &to_send, speed, jump, jump_time, pred_dt);
            }

            let bytes = NetMsg::ClientInput {
                slot: local_slot,
                seq,
                input: to_send,
            }
            .encode();
            if let Some(ref mut peer) = net.peer {
                peer.send_unreliable(PeerId::HOST, &bytes, false);
            }
        }
        if net.input_accum > INPUT_INTERVAL * 2.0 {
            net.input_accum = INPUT_INTERVAL;
        }
    }
}

/// Runs unconditionally on Host across **all** screens (`Playing`, `Map`,
/// `Flight`, `Credits`, `Online`) so screen transitions and same-level restarts
/// (`MissionFail.restart_gen`) immediately broadcast `SceneStart` to Clients.
///
/// Matches original Broforce `PauseController.TogglePause`: Host pausing does
/// NOT kick Clients to `MainMenu` and resuming does NOT restart the level.
pub fn net_host_scene_sync(
    screen: Res<GameScreen>,
    fail: Res<MissionFail>,
    mut net: ResMut<NetSession>,
) {
    if !net.is_host() {
        return;
    }
    let screen_code = encode_screen(shared_screen(*screen));
    let sig = (screen_code, fail.restart_gen);
    if net.last_scene_sig == Some(sig) {
        return;
    }
    net.last_scene_sig = Some(sig);
    net.active_scene_gen = net.active_scene_gen.wrapping_add(1).max(1);
    net.remote_input_seqs = [0; MAX_LOCAL_PLAYERS];
    let (scene_gen, now) = (net.active_scene_gen, net.clock);
    if let Some(peer) = &mut net.peer
        && !peer.connected_peers().is_empty()
    {
        let scene = SceneStartMsg {
            session_id: peer.bump_session_id(),
            scene_gen,
            screen_code,
        };
        peer.broadcast_reliable(&NetMsg::SceneStart(scene).encode(), true, now);
    }
}

/// Which platforms near a hero his player must know to move him.
fn platforms_near(feet: Vec2, platforms: &[OneWayPlatform]) -> Vec<OneWayPlatform> {
    /// More than a hero moves until the next answer of the host.
    const NEAR: f32 = 128.0;
    let is_near = |platform: &&OneWayPlatform| {
        platform.min_x < feet.x + NEAR
            && platform.max_x > feet.x - NEAR
            && (platform.top - feet.y).abs() < NEAR
    };
    let near = platforms.iter().filter(is_near);
    near.take(MAX_PLATFORMS).copied().collect()
}

/// Runs on Host during `GameScreen::Playing`: tells every client 60 times a second what he
/// needs to predict his own hero.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_host_broadcast(
    (time_real, time_virt, screen, cutscene, extraction): (
        Res<Time<Real>>,
        Res<Time<Virtual>>,
        Res<GameScreen>,
        Option<Res<CutsceneState>>,
        Option<Res<ExtractionState>>,
    ),
    (active_bro, coop_art, grid, platforms, buffs, coop_buffs, piloted_mech): (
        Option<Res<ActiveBroDef>>,
        Option<Res<CoopArt>>,
        Option<Res<TerrainGrid>>,
        Option<Res<OneWayPlatforms>>,
        Option<Res<ActiveSpecialBuffs>>,
        Option<Res<CoopBuffs>>,
        Option<Res<PilotedMech>>,
    ),
    players: Query<
        (
            Option<&PlayerSlot>,
            &Player,
            &Transform,
            Option<&Visibility>,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
            Option<&PlayerMelee>,
            Option<&Parachute>,
            Option<&PlayerStun>,
            Option<&Acid>,
        ),
        Without<GunVisual>,
    >,
    helis: Query<&Helicopter>,
    mut still: Local<Vec<OneWayPlatform>>,
    mut net: ResMut<NetSession>,
) {
    if !net.is_host() {
        return;
    }
    let clients = net.client_mask();
    if clients == 0 || !matches!(*screen, GameScreen::Playing | GameScreen::Paused) {
        return;
    }
    net.snapshot_accum += time_real.delta_secs().clamp(0.0, 0.05);
    if net.snapshot_accum < SNAPSHOT_INTERVAL {
        return;
    }
    net.snapshot_accum = (net.snapshot_accum - SNAPSHOT_INTERVAL).min(SNAPSHOT_INTERVAL);

    let host_paused = *screen == GameScreen::Paused;
    let time_scale = time_virt.relative_speed();

    // The hero does not stay in step with a platform that carries him.
    let platforms = platforms.as_deref().map_or(&[][..], |all| all.0.as_slice());
    let before = std::mem::replace(&mut *still, platforms.to_vec());
    still.retain(|platform| before.contains(platform));

    let in_cutscene = cutscene.as_deref().is_some_and(|c| c.active);
    let in_extract_ride = extraction.as_deref().is_some_and(|e| {
        matches!(
            e.phase,
            ExtractionPhase::FakeRide | ExtractionPhase::Leaving | ExtractionPhase::Won
        )
    });
    let mut heroes = [const { None }; MAX_LOCAL_PLAYERS];
    let Some(grid) = grid.as_deref() else {
        return;
    };
    for (slot_opt, player, tf, vis, intro, life, melee, parachute, stun, acid) in &players {
        let slot = slot_of(slot_opt).0;
        if clients & (1 << slot) == 0 {
            continue;
        }
        let def = if slot == 0 {
            active_bro.as_deref().map(|a| a.0)
        } else {
            coop_art.as_deref().and_then(|a| a.def(slot))
        };
        let def = def.unwrap_or(bro_defs::BROS[0]);
        let slot_buffs = buffs
            .as_deref()
            .map(|p1| CoopBuffs::get(slot, p1, coop_buffs.as_deref()));
        let (speed_scale, jump_scale) = slot_buffs
            .map(|b| crate::player::bros::stat_scale(def.id, b))
            .unwrap_or((1.0, 1.0));
        let eff_run_speed = (if slot_buffs.is_some_and(|b| b.rampage_timer > 0.0) {
            def.speed.max(160.0)
        } else if def.id == 15 && slot_buffs.is_some_and(|b| b.boondock_enraged_timer > 0.0) {
            def.speed * 1.25
        } else if slot_buffs.is_some_and(|b| b.metal_timer > 0.0) {
            def.speed * 0.7
        } else {
            def.speed
        }) * speed_scale;
        let eff_jump_force = def.jump_force * jump_scale;

        let feet_pos = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
        let dead = life.is_some_and(|l| l.dead);
        let visible = !matches!(vis, Some(Visibility::Hidden));
        let intro_pending = intro.is_some_and(|i| i.pending);
        let boarded_heli = helis.iter().any(|h| h.is_slot_boarded(slot as usize));
        let buffs_block_pred = slot_buffs.is_some_and(|b| {
            b.ride.is_some()
                || b.rider.mook.is_some()
                || b.hug.hugger.is_some()
                || b.acrobatics.flipping
                || b.sprint.is_exhausted()
                || b.high_five_boost_time > 0.0
                || b.time_bro.boost_time > 0.0
                || crate::player::bros::input_locked(def.id, b)
                || b.remote_rocket_active
                || b.brobocop_targeting_active
                || b.snake_glider_active
                || b.rambro_knife_active
                || b.brodell_kick_active
                || b.brohard_whip_active
                || b.snake_bat_active
                || b.brochete_melee_active
                || b.brochete_spray_active
                || b.dredd_tazer_active
                || b.brominator_melee_active
                || b.brobocop_melee_active
                || b.broracus_melee_active
        });
        // On a moving platform the hero would not stay in step with its picture.
        let grounded_on_replicated_surface = !player.grounded
            || standing_on_solid(grid, feet_pos, TERRAIN_HALF.x)
            || grid.standing_on_ladder_top(feet_pos, TERRAIN_HALF.x, false)
            || standing_on_one_way_platform(&still, feet_pos, TERRAIN_HALF.x, false).is_some();
        let predictable = !dead
            && visible
            && !intro_pending
            && !in_cutscene
            && !host_paused
            && (time_scale - 1.0).abs() < 0.05
            && piloted_mech
                .as_deref()
                .is_none_or(|m| m.of(PlayerSlot(slot)).is_none())
            && !boarded_heli
            && !in_extract_ride
            && !player.on_ladder
            && player.wall_dir == 0
            && !player.using_special
            && !player.ducking
            && melee.is_none_or(|m| m.timer <= 0.0)
            && parachute.is_none_or(|p| !p.is_open())
            && stun.is_none_or(|s| s.0 <= 0.0)
            && acid.is_none()
            && grid.wire_at(feet_pos).is_none()
            && !buffs_block_pred
            && grounded_on_replicated_surface;

        if !predictable {
            continue;
        }
        heroes[usize::from(slot)] = Some(HeroSnapshot {
            pos: feet_pos,
            vel: player.vel,
            faces_left: player.facing < 0.0,
            grounded: player.grounded,
            jump_hold_ms: (player.jump_hold.clamp(0.0, 0.255) * 1000.0).round() as u8,
            run_speed: eff_run_speed.round().clamp(1.0, u16::MAX as f32) as u16,
            jump_force: eff_jump_force.round().clamp(1.0, u16::MAX as f32) as u16,
            jump_time_ms: (def.jump_time.clamp(0.0, 0.255) * 1000.0).round() as u8,
            last_input_seq: net.remote_input_seqs[usize::from(slot)],
            ground: Ground::around(grid, feet_pos),
            platforms: platforms_near(feet_pos, platforms),
        });
    }

    let snap_seq = net.next_world_seq;
    net.next_world_seq = net.next_world_seq.wrapping_add(1).max(1);
    let (scene_gen, timestamp) = (net.active_scene_gen, net.clock);
    let net = &mut *net;
    let Some(peer) = &mut net.peer else {
        return;
    };
    for (slot, hero) in net.lobby.slots.iter().zip(heroes) {
        if !slot.occupied || slot.owner.is_host() {
            continue;
        }
        let snap = WorldSnapshot {
            scene_gen,
            snap_seq,
            timestamp,
            time_scale,
            host_paused,
            hero,
        };
        peer.send_unreliable(slot.owner, &NetMsg::WorldSnapshot(snap).encode(), false);
    }
}

/// Runs on remote Clients: reconciles the predicted state of the local player's bro with
/// the last answer of the host (`Hero.IsMine`), and tells the [`Mirror`] where he is.
pub fn net_client_predict(
    time_real: Res<Time<Real>>,
    mut net: ResMut<NetSession>,
    mut mirror: ResMut<Mirror>,
) {
    if !net.is_client() {
        return;
    }
    let net = &mut *net;
    if let Some(ws) = &net.latest_world
        && ws.snap_seq > net.last_reconciled_seq
    {
        net.last_reconciled_seq = ws.snap_seq;
        if let Some(hero) = ws.hero.as_ref().filter(|_| !ws.host_paused) {
            let (speed, jump, jump_time) = hero.kinematics();
            reconcile_local_bro(
                &mut net.pred_state,
                &mut net.pred_visual_offset,
                &mut net.input_history,
                &net.ground,
                &hero.platforms,
                hero.pos,
                hero.vel,
                if hero.faces_left { -1.0 } else { 1.0 },
                hero.grounded,
                hero.jump_hold_ms as f32 / 1000.0,
                hero.last_input_seq,
                speed,
                jump,
                jump_time,
            );
        } else {
            net.pred_state = None;
            net.pred_visual_offset = Vec2::ZERO;
            net.input_history.clear();
        }
    }
    let dt = time_real.delta_secs().clamp(0.0, 0.05);
    net.pred_visual_offset = tick_visual_offset(net.pred_visual_offset, dt);

    let own = net.pred_state.map(|state| HeroSeen {
        at: safe_visual_pos(&net.ground, state.pos, net.pred_visual_offset)
            + Vec2::Y * SPRITE_OFFSET_Y,
        faces_left: state.facing < 0.0,
    });
    mirror.predict(net.local_slot, own);
}
