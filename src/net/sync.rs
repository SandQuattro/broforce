//! Runtime Host & Client network synchronization systems (`SyncController`,
//! `RPCBatcher`, `Registry`, `GameModeController.LoadNextScene`).

use std::collections::HashSet;

use bevy::prelude::*;
use platformer_core::net::{NetEvent, PeerId};

use crate::acid::Acid;
use crate::assets::{HudSprites, PlayerSprites, bro_defs};
use crate::audio::{Sfx, SfxAt};
use crate::beheading::Victim;
use crate::bosses::PilotedMech;
use crate::coop::{
    CoopArt, CoopInputs, CoopPendingSwitches, CoopRoster, MAX_LOCAL_PLAYERS, PlayerSlot,
};
use crate::credits::Credits;
use crate::cutscene::CutsceneState;
use crate::doodads::{
    DoodadSprites, EnemyBullet, Mook, MookCorpse, MookExtra, MookGun, MookKind, MookParachute,
    Z_ENEMY, spawn_mook_corpse,
};
use crate::enemies::{EnemyBomb, EnemyRocket};
use crate::extraction::{ExtractionPhase, ExtractionState};
use crate::flight::Flight;
use crate::flow::{MissionFail, Stage};
use crate::helicopter::{Helicopter, Z_RIDER};
use crate::hud::HudLivesText;
use crate::input::PlayerInput;
use crate::level::{CampaignKind, CampaignState};
use crate::menu::GameScreen;
use crate::parallax::ParallaxCamera;
use crate::player::parachute::Parachute;
use crate::player::{
    ActiveBroDef, ActiveSpecialBuffs, Bullet, CoopBuffs, Grenade, GunVisual, PendingBroSwitch,
    Player, PlayerIntro, PlayerLife, PlayerMelee, PlayerStun, SPRITE_OFFSET_Y, TERRAIN_HALF,
    Z_BULLET, Z_PLAYER,
};
use crate::terrain::{
    OneWayPlatforms, Rolled, TerrainDirty, TerrainGrid, promote_collapsed_background,
    standing_on_one_way_platform, standing_on_solid,
};
use crate::vehicles::hero_truck::{HeroTruck, truck_platforms_from_transform};
use crate::versus::{VersusKind, VersusState};
use crate::vfx::VfxEvent;

use super::predict::{
    reconcile_local_bro, safe_visual_pos, step_predicted_bro, tick_visual_offset,
};
use super::protocol::{
    CorpseSpawnEvent, EnemyBatchMsg, EnemySnapshot, NetMsg, NetSfxEvent, NetVfxEvent,
    PROJ_KIND_BULLET, PROJ_KIND_ENEMY_BULLET, PROJ_KIND_GRENADE, PROJ_KIND_ROCKET,
    PROJ_TEX_DOODAD_BULLET, PROJ_TEX_ENEMY_ROCKET, PROJ_TEX_EVIL_GRENADE,
    PROJ_TEX_PLAYER_ALT_SPECIAL, PROJ_TEX_PLAYER_GRENADE, PROJ_TEX_PLAYER_PROJ,
    PROJ_TEX_PLAYER_SPECIAL, PlayerSnapshot, ProjectileSnapshot, RolledEntry, SceneStartMsg,
    SpriteFrame, WorldSnapshot, decode_terrain_grid_rle, encode_terrain_grid_rle,
};
use super::{ClientMookVisual, NetId, NetSession, PendingTerrainDelta, PendingTerrainFull};

/// Pooled visual sprite spawned on remote Clients to render Host projectiles
/// (`Bullet`, `Grenade`, `EnemyBullet`, `EnemyRocket`) without local ballistics.
#[derive(Component, Debug, Clone, Copy)]
pub struct NetProjectileVisual(pub usize);

/// Marker for Client visual Mook body/gun/parachute entities managed by Host `NetId`.
#[derive(Component, Debug, Clone, Copy)]
pub struct NetClientMook;

const SNAPSHOT_INTERVAL: f32 = 1.0 / 60.0;
const INPUT_INTERVAL: f32 = 1.0 / 60.0;
const REMOTE_INPUT_STALE_SECS: f64 = 0.25;
const CLIENT_MOOK_STALE_SECS: f64 = 1.5;
const CLIENT_WORLD_STALE_SECS: f64 = 0.20;
const MAX_CATCHUP_STEPS: usize = 3;

fn encode_rolled_snapshot(grid: &TerrainGrid) -> Vec<RolledEntry> {
    grid.rolled
        .iter()
        .map(|(&(c, r), ro)| {
            (
                c as u16,
                r as u16,
                ro.variant.min(254) as u8,
                ro.turns.clamp(-127, 127) as i8,
            )
        })
        .collect()
}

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

fn roster_from_mask(mask: u8, lives: i32) -> CoopRoster {
    let mut r = CoopRoster::single_player(lives);
    r.leave(0);
    for slot in 0..MAX_LOCAL_PLAYERS as u8 {
        if (mask & (1 << slot)) != 0 {
            r.join(slot, lives);
        }
    }
    if r.joined_count() == 0 {
        r.join(0, lives);
    }
    r
}

/// Polls UDP sockets using real monotonic wall time, maintains lobby roster /
/// ping / chat, handles late-join full terrain sync, and applies Host
/// `SceneStart` transitions on Clients.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_poll_and_dispatch(
    mut commands: Commands,
    time_real: Res<Time<Real>>,
    mut net: ResMut<NetSession>,
    mut screen: ResMut<GameScreen>,
    mut campaign: ResMut<CampaignState>,
    mut campaign_kind: ResMut<CampaignKind>,
    mut versus: ResMut<VersusState>,
    mut fail: ResMut<MissionFail>,
    mut flight: Option<ResMut<Flight>>,
    mut credits: Option<ResMut<Credits>>,
    stage: Stage,
    mut roster: Option<ResMut<CoopRoster>>,
    grid: Option<Res<TerrainGrid>>,
    (mut vfx_out, mut sfx_out, mut sfx_at_out): (
        Option<ResMut<Messages<VfxEvent>>>,
        Option<ResMut<Messages<Sfx>>>,
        Option<ResMut<Messages<SfxAt>>>,
    ),
) {
    let dt = time_real.delta_secs().clamp(0.0, 0.05);
    net.clock += dt as f64;
    net.chat.tick(dt);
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
                    if matches!(*screen, GameScreen::Flight | GameScreen::Credits) {
                        stage.clear(&mut commands);
                    }
                    net.stop();
                    versus.stop();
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
                        if let Some(r) = roster.as_deref_mut() {
                            let lives = if versus.is_active() {
                                versus.starting_lives()
                            } else {
                                1
                            };
                            for (i, s) in state.slots.iter().enumerate() {
                                if s.occupied && !r.is_joined(i as u8) {
                                    r.join(i as u8, lives);
                                } else if !s.occupied && r.is_joined(i as u8) {
                                    r.leave(i as u8);
                                }
                            }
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
                            if matches!(*screen, GameScreen::Flight | GameScreen::Credits) {
                                stage.clear(&mut commands);
                            }
                            net.stop();
                            versus.stop();
                            *screen = GameScreen::MainMenu;
                            return;
                        }
                        if target_screen == GameScreen::HeroSelect {
                            versus.round_over = false;
                        }
                        let level_key = (
                            scene.campaign_kind,
                            scene.versus_kind,
                            scene.level_index,
                            scene.restart_gen,
                            scene.restart_point,
                        );
                        let need_reload = target_screen == GameScreen::Playing
                            && (net.client_loaded_level_key != Some(level_key)
                                || !matches!(*screen, GameScreen::Playing | GameScreen::Paused));

                        net.active_scene_gen = scene.scene_gen;
                        *campaign_kind = decode_campaign_kind(scene.campaign_kind);
                        let v_kind = decode_versus_kind(scene.versus_kind);
                        if v_kind != VersusKind::Off {
                            versus.kind = v_kind;
                            versus.arena_index = scene.level_index as usize;
                            for (i, &b) in scene.selected_bros.iter().enumerate() {
                                versus.selected_bros[i] = b as usize;
                            }
                            if need_reload {
                                let mut mask = [false; MAX_LOCAL_PLAYERS];
                                for (i, entry) in mask.iter_mut().enumerate() {
                                    *entry = (scene.joined_mask & (1 << i)) != 0;
                                }
                                versus.reset_round(v_kind, mask);
                            }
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
                            *r = roster_from_mask(scene.joined_mask, lives);
                        }
                        if need_reload {
                            net.reset_client_scene_state();
                            net.last_world_received_at = now;
                            net.pending_level_seed = Some(scene.level_seed);
                            net.pending_restart_point = scene.restart_point;
                            net.client_loaded_level_key = Some(level_key);
                            fail.restart = true;
                        }
                        if target_screen == GameScreen::Flight
                            && let Some(fl) = flight.as_deref_mut()
                        {
                            fl.is_due = true;
                        }
                        if target_screen == GameScreen::Credits
                            && let Some(cr) = credits.as_deref_mut()
                        {
                            cr.is_due = true;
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
                    NetMsg::WorldEnemies(batch) if net.is_client() => {
                        if batch.scene_gen != 0 && batch.scene_gen != net.active_scene_gen {
                            continue;
                        }
                        if batch.seq < net.last_enemy_seq {
                            continue;
                        }
                        if batch.seq > net.last_enemy_seq {
                            net.last_enemy_seq = batch.seq;
                        }
                        for e in batch.enemies {
                            if !net.client_despawned_ids.contains(&e.net_id) {
                                net.latest_enemies.insert(e.net_id, (e, now));
                            }
                        }
                    }
                    NetMsg::EntityDespawn { scene_gen, ids } if net.is_client() => {
                        if scene_gen == net.active_scene_gen || scene_gen == 0 {
                            for id in ids {
                                net.client_despawned_ids.insert(id);
                                net.latest_enemies.remove(&id);
                                net.pending_despawns.push(id);
                                net.pending_actor_despawns.push(id);
                            }
                        }
                    }
                    NetMsg::TerrainDelta {
                        scene_gen,
                        cells,
                        rolled,
                    } if net.is_client() => {
                        if scene_gen >= net.active_scene_gen || scene_gen == 0 {
                            net.pending_terrain_deltas.push(PendingTerrainDelta {
                                scene_gen,
                                cells,
                                rolled,
                            });
                        }
                    }
                    NetMsg::TerrainFullRle {
                        scene_gen,
                        width,
                        height,
                        rle,
                        rolled,
                    } if net.is_client() => {
                        if scene_gen >= net.active_scene_gen || scene_gen == 0 {
                            // Discard older deltas superseded by this full snapshot.
                            net.pending_terrain_deltas
                                .retain(|d| d.scene_gen > scene_gen);
                            net.pending_terrain_full = Some(PendingTerrainFull {
                                scene_gen,
                                width,
                                height,
                                rle,
                                rolled,
                            });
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
                    NetMsg::WorldActors {
                        scene_gen,
                        seq,
                        actors,
                    } if net.is_client() => {
                        if (scene_gen == 0 || scene_gen == net.active_scene_gen)
                            && seq > net.last_actors_seq
                        {
                            net.last_actors_seq = seq;
                            net.latest_actors = actors;
                        }
                    }
                    NetMsg::LevelFlow(flow)
                        if net.is_client()
                            && (flow.scene_gen >= net.active_scene_gen || flow.scene_gen == 0) =>
                    {
                        net.pending_level_flow = Some(flow);
                    }
                    NetMsg::HeroSelectSync {
                        pool,
                        cursor,
                        locked_mask,
                    } if net.is_client() => {
                        net.pending_hero_select = Some((pool, cursor, locked_mask));
                    }
                    NetMsg::CorpseSpawn(corpses) if net.is_client() => {
                        net.pending_corpses.extend(corpses);
                    }
                    NetMsg::BossBarSync {
                        visible,
                        ratio_x200,
                        label,
                    } if net.is_client() => {
                        net.pending_boss_bar = Some((visible, ratio_x200, label));
                    }
                    NetMsg::CutsceneSync {
                        active,
                        is_boss,
                        id,
                    } if net.is_client() => {
                        net.pending_cutscene = Some((active, is_boss, id));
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
        // Late-joiner catch-up: send current screen (Playing, Map, Flight,
        // HeroSelect, Credits) + full RLE terrain/rolled/despawns + LevelFlow!
        if !newly_joined_peers.is_empty()
            && !matches!(*screen, GameScreen::Online | GameScreen::MainMenu)
        {
            let target_screen = if *screen == GameScreen::Paused {
                GameScreen::Playing
            } else {
                *screen
            };
            let scene_gen = net.active_scene_gen.max(1);
            net.active_scene_gen = scene_gen;
            let scene = build_scene_msg(
                net.peer.as_ref().map_or(1, |p| p.session_id()),
                scene_gen,
                target_screen,
                *campaign_kind,
                &campaign,
                &versus,
                fail.restart_gen,
                net.joined_mask(),
                net.current_level_seed,
                net.current_restart_point,
            );
            let scene_bytes = NetMsg::SceneStart(scene).encode();
            let in_play = target_screen == GameScreen::Playing;
            let flow_bytes = in_play
                .then(|| {
                    net.last_level_flow
                        .clone()
                        .map(|f| NetMsg::LevelFlow(f).encode())
                })
                .flatten();
            let rle_bytes = in_play
                .then(|| {
                    grid.as_deref().map(|g| {
                        NetMsg::TerrainFullRle {
                            scene_gen,
                            width: g.width as u16,
                            height: g.height as u16,
                            rle: encode_terrain_grid_rle(&g.cells),
                            rolled: encode_rolled_snapshot(g),
                        }
                        .encode()
                    })
                })
                .flatten();
            let despawn_bytes = (in_play && !net.host_despawned_actor_ids.is_empty()).then(|| {
                NetMsg::EntityDespawn {
                    scene_gen,
                    ids: net.host_despawned_actor_ids.clone(),
                }
                .encode()
            });
            let boss_bar_bytes = in_play
                .then(|| {
                    net.last_boss_bar_sig
                        .as_ref()
                        .filter(|(vis, ..)| *vis)
                        .map(|(vis, r, lbl)| {
                            NetMsg::BossBarSync {
                                visible: *vis,
                                ratio_x200: *r,
                                label: lbl.clone(),
                            }
                            .encode()
                        })
                })
                .flatten();
            let cutscene_bytes = in_play
                .then(|| {
                    net.last_cutscene_sig
                        .filter(|(act, ..)| *act)
                        .map(|(act, is_boss, id)| {
                            NetMsg::CutsceneSync {
                                active: act,
                                is_boss,
                                id,
                            }
                            .encode()
                        })
                })
                .flatten();
            if let Some(ref mut peer) = net.peer {
                for pid in newly_joined_peers {
                    peer.send_reliable(pid, &scene_bytes, true, now);
                    if let Some(ref tb) = rle_bytes {
                        peer.send_reliable(pid, tb, false, now);
                    }
                    if let Some(ref fb) = flow_bytes {
                        peer.send_reliable(pid, fb, false, now);
                    }
                    if let Some(ref db) = despawn_bytes {
                        peer.send_reliable(pid, db, false, now);
                    }
                    if let Some(ref bb) = boss_bar_bytes {
                        peer.send_reliable(pid, bb, false, now);
                    }
                    if let Some(ref cb) = cutscene_bytes {
                        peer.send_reliable(pid, cb, true, now);
                    }
                }
            }
        }
    }
}

/// Runs right AFTER `restart_level` so queued `TerrainFullRle` and `TerrainDelta`
/// packets are applied to the freshly built `TerrainGrid` (never wiped by reload).
pub fn net_client_apply_pending_terrain(
    mut net: ResMut<NetSession>,
    fail: Res<MissionFail>,
    mut grid: Option<ResMut<TerrainGrid>>,
    mut dirty: Option<ResMut<TerrainDirty>>,
) {
    if !net.is_client() || fail.restart {
        return;
    }
    let Some(g) = grid.as_deref_mut() else {
        return;
    };
    let active_gen = net.active_scene_gen;
    let mut changed = false;

    if let Some(full) = net.pending_terrain_full.take()
        && (full.scene_gen == active_gen || full.scene_gen == 0)
        && g.width == full.width as usize
        && g.height == full.height as usize
        && let Some(rows) =
            decode_terrain_grid_rle(full.width as usize, full.height as usize, &full.rle)
    {
        let prev_cells = std::mem::replace(&mut g.cells, rows);
        for (ri, old_row) in prev_cells.iter().enumerate() {
            for (ci, &prev) in old_row.iter().enumerate() {
                if prev != 0 && g.cells[ri][ci] == 0 {
                    promote_collapsed_background(g, ci, ri, prev);
                }
            }
        }
        g.rolled.clear();
        for (c, r, var, turns) in full.rolled {
            let (ci, ri) = (c as usize, r as usize);
            if ri < g.height && ci < g.width && g.cells[ri][ci] != 0 && var != u8::MAX {
                g.rolled.insert(
                    (ci, ri),
                    Rolled {
                        variant: var as usize,
                        turns: turns as i32,
                    },
                );
            }
        }
        // Remove any crates whose cells are now empty on Host.
        g.crates.retain(|cr| {
            cr.cells()
                .all(|(cx, cy)| g.cells.get(cy).and_then(|r| r.get(cx)).copied() != Some(0))
        });
        changed = true;
    }

    let deltas = std::mem::take(&mut net.pending_terrain_deltas);
    for delta in deltas {
        if delta.scene_gen != active_gen && delta.scene_gen != 0 {
            continue;
        }
        for (c, r, raw) in delta.cells {
            let (ci, ri) = (c as usize, r as usize);
            if ri < g.height && ci < g.width && g.cells[ri][ci] != raw {
                let prev = g.cells[ri][ci];
                g.cells[ri][ci] = raw;
                if raw == 0 {
                    if prev != 0 {
                        promote_collapsed_background(g, ci, ri, prev);
                    }
                    g.rolled.remove(&(ci, ri));
                    g.crates
                        .retain(|cr| !cr.cells().any(|(cx, cy)| cx == ci && cy == ri));
                }
                changed = true;
            }
        }
        for (c, r, var, turns) in delta.rolled {
            let (ci, ri) = (c as usize, r as usize);
            if var == u8::MAX {
                if g.rolled.remove(&(ci, ri)).is_some() {
                    changed = true;
                }
            } else if ri < g.height && ci < g.width && g.cells[ri][ci] != 0 {
                let entry = Rolled {
                    variant: var as usize,
                    turns: turns as i32,
                };
                if g.rolled.get(&(ci, ri)) != Some(&entry) {
                    g.rolled.insert((ci, ri), entry);
                    changed = true;
                }
            }
        }
    }

    if changed && let Some(d) = dirty.as_deref_mut() {
        d.0 = true;
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_scene_msg(
    session_id: u8,
    scene_gen: u32,
    screen: GameScreen,
    campaign_kind: CampaignKind,
    campaign: &CampaignState,
    versus: &VersusState,
    restart_gen: u16,
    joined_mask: u8,
    level_seed: u32,
    restart_point: Option<(u16, u16)>,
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
        scene_gen,
        screen_code: encode_screen(screen),
        campaign_kind: encode_campaign_kind(campaign_kind),
        versus_kind: encode_versus_kind(versus.kind),
        level_index,
        restart_gen,
        joined_mask: joined_mask.max(1),
        level_seed,
        restart_point,
        selected_bros,
    }
}

fn bro_kinematics_for_id(bro_id: u8) -> (f32, f32, f32) {
    let d = bro_defs::by_id(bro_id as usize).unwrap_or(&bro_defs::BROS[0]);
    (d.speed, d.jump_force, d.jump_time)
}

fn local_bro_kinematics(
    slot: u8,
    active_bro: Option<&ActiveBroDef>,
    coop_art: Option<&CoopArt>,
) -> (f32, f32, f32) {
    let def = if slot == 0 {
        active_bro.map(|a| a.0)
    } else {
        coop_art.and_then(|a| a.def(slot))
    };
    let d = def.unwrap_or(bro_defs::BROS[0]);
    (d.speed, d.jump_force, d.jump_time)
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
    grid: Option<Res<TerrainGrid>>,
    platforms: Option<Res<OneWayPlatforms>>,
    active_bro: Option<Res<ActiveBroDef>>,
    coop_art: Option<Res<CoopArt>>,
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
        let (speed, jump, jump_time) = net
            .latest_world
            .as_ref()
            .and_then(|ws| ws.players.iter().find(|p| p.slot == local_slot))
            .filter(|p| p.run_speed > 0 && p.jump_force > 0)
            .map(|p| {
                (
                    p.run_speed as f32,
                    p.jump_force as f32,
                    p.jump_time_ms as f32 / 1000.0,
                )
            })
            .unwrap_or_else(|| {
                local_bro_kinematics(local_slot, active_bro.as_deref(), coop_art.as_deref())
            });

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
            if can_predict && let (Some(g), Some(pred)) = (grid.as_deref(), net.pred_state.as_mut())
            {
                let plats = platforms.as_deref().map_or(&[][..], |pl| pl.0.as_slice());
                step_predicted_bro(pred, g, plats, &to_send, speed, jump, jump_time, pred_dt);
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

    // Prioritize spatial `SfxAt` before non-spatial `Sfx` during deduplication.
    let mut sfx_batch: Vec<NetSfxEvent> = Vec::new();
    let mut seen_non_spatial: Vec<u16> = Vec::new();
    if let Some(r) = sfx_at_reader.as_mut() {
        for &ev in r.read() {
            sfx_batch.push(NetSfxEvent::from_sfx(ev.sfx, Some(ev.at)));
            if sfx_batch.len() >= 24 {
                let bytes = NetMsg::SfxBatch(std::mem::take(&mut sfx_batch)).encode();
                if let Some(ref mut peer) = net.peer {
                    peer.broadcast_unreliable(&bytes, false);
                }
            }
        }
    }
    if let Some(r) = sfx_reader.as_mut() {
        for &sfx in r.read() {
            let id = sfx as u16;
            if !seen_non_spatial.contains(&id) {
                seen_non_spatial.push(id);
                sfx_batch.push(NetSfxEvent::from_sfx(sfx, None));
                if sfx_batch.len() >= 24 {
                    let bytes = NetMsg::SfxBatch(std::mem::take(&mut sfx_batch)).encode();
                    if let Some(ref mut peer) = net.peer {
                        peer.broadcast_unreliable(&bytes, false);
                    }
                }
            }
        }
    }
    if !sfx_batch.is_empty() {
        let bytes = NetMsg::SfxBatch(sfx_batch).encode();
        if let Some(ref mut peer) = net.peer {
            peer.broadcast_unreliable(&bytes, false);
        }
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
        sz.x.round().clamp(2.0, 255.0) as u8,
        sz.y.round().clamp(2.0, 255.0) as u8,
    )
}

pub(crate) fn encode_body_sheet(img: &Handle<Image>, sp: &PlayerSprites) -> u8 {
    if *img == sp.body {
        return 0;
    }
    if sp.alt_body.as_ref() == Some(img) {
        return 1;
    }
    if let Some(i) = sp.extra.iter().position(|h| h == img) {
        return (2 + i).min(255) as u8;
    }
    0
}

pub(crate) fn encode_gun_sheet(img: &Handle<Image>, sp: &PlayerSprites) -> u8 {
    if *img == sp.gun {
        return 0;
    }
    if sp.alt_gun.as_ref() == Some(img) {
        return 1;
    }
    if let Some(i) = sp.extra.iter().position(|h| h == img) {
        return (2 + i).min(255) as u8;
    }
    0
}

pub(crate) fn resolve_body_sheet(sheet: u8, sp: &PlayerSprites) -> &Handle<Image> {
    match sheet {
        0 => &sp.body,
        1 => sp.alt_body.as_ref().unwrap_or(&sp.body),
        i => sp.extra.get((i - 2) as usize).unwrap_or(&sp.body),
    }
}

pub(crate) fn resolve_gun_sheet(sheet: u8, sp: &PlayerSprites) -> &Handle<Image> {
    match sheet {
        0 => &sp.gun,
        1 => sp.alt_gun.as_ref().unwrap_or(&sp.gun),
        i => sp.extra.get((i - 2) as usize).unwrap_or(&sp.gun),
    }
}

pub(crate) fn classify_projectile_tex(
    img: &Handle<Image>,
    p1_sprites: Option<&PlayerSprites>,
    coop_art: Option<&CoopArt>,
    doodad: Option<&DoodadSprites>,
) -> (i8, u8) {
    for slot in 0..MAX_LOCAL_PLAYERS {
        let sp = if slot == 0 {
            p1_sprites
        } else {
            coop_art.and_then(|a| a.sprites(slot as u8))
        };
        if let Some(sp) = sp {
            if sp.projectile.as_ref() == Some(img) {
                return (slot as i8, PROJ_TEX_PLAYER_PROJ);
            }
            if sp.special.as_ref() == Some(img) {
                return (slot as i8, PROJ_TEX_PLAYER_SPECIAL);
            }
            if sp.alt_special.as_ref() == Some(img) {
                return (slot as i8, PROJ_TEX_PLAYER_ALT_SPECIAL);
            }
            if *img == sp.grenade {
                return (slot as i8, PROJ_TEX_PLAYER_GRENADE);
            }
        }
    }
    if let Some(ds) = doodad {
        if *img == ds.enemy_rocket {
            return (-1, PROJ_TEX_ENEMY_ROCKET);
        }
        if *img == ds.evil_grenade[0] || *img == ds.evil_grenade[1] {
            return (-1, PROJ_TEX_EVIL_GRENADE);
        }
    }
    (-1, PROJ_TEX_DOODAD_BULLET)
}

pub(crate) fn resolve_projectile_tex(
    owner_slot: i8,
    tex_kind: u8,
    p1_sprites: Option<&PlayerSprites>,
    coop_art: Option<&CoopArt>,
    doodad: Option<&DoodadSprites>,
) -> Option<Handle<Image>> {
    if owner_slot >= 0 {
        let slot = owner_slot as u8;
        let sp = if slot == 0 {
            p1_sprites
        } else {
            coop_art.and_then(|a| a.sprites(slot))
        };
        if let Some(sp) = sp {
            let picked = match tex_kind {
                PROJ_TEX_PLAYER_PROJ => sp.projectile.clone(),
                PROJ_TEX_PLAYER_SPECIAL => sp.special.clone(),
                PROJ_TEX_PLAYER_ALT_SPECIAL => sp.alt_special.clone(),
                PROJ_TEX_PLAYER_GRENADE => Some(sp.grenade.clone()),
                _ => None,
            };
            if picked.is_some() {
                return picked;
            }
        }
    }
    match tex_kind {
        PROJ_TEX_ENEMY_ROCKET => doodad.map(|d| d.enemy_rocket.clone()),
        PROJ_TEX_EVIL_GRENADE => doodad.map(|d| d.evil_grenade[0].clone()),
        PROJ_TEX_PLAYER_GRENADE => p1_sprites
            .map(|p| p.grenade.clone())
            .or_else(|| doodad.map(|d| d.bullet.clone())),
        _ => doodad.map(|d| d.bullet.clone()),
    }
}

fn projectile_frame_from_sprite(sp: &Sprite) -> (u8, u8, u8, u8) {
    if sp.rect.is_some() {
        let f = SpriteFrame::from_sprite(sp, 0.0, 0.0);
        (f.col, f.row, f.w, f.h)
    } else {
        (0, 0, 0, 0)
    }
}

pub(super) fn quat_to_mrad(q: Quat) -> i16 {
    let angle = q.to_euler(EulerRot::XYZ).2;
    (angle * 1000.0).round().clamp(-3142.0, 3142.0) as i16
}

/// Runs on Host during `GameScreen::Playing`:
/// - Assigns monotonic [`NetId`] to every `Mook` and reliably broadcasts `EntityDespawn`.
/// - Broadcasts initial `TerrainFullRle` after every level load and reliable `TerrainDelta`s.
/// - Broadcasts 60 Hz `WorldSnapshot` (players, camera, projectiles, Versus scores) and
///   chunked `WorldEnemies` (up to 24 Mooks per datagram, with full body/gun/parachute state).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_host_broadcast(
    mut commands: Commands,
    (time_real, time_virt, screen, versus, cutscene, extraction): (
        Res<Time<Real>>,
        Res<Time<Virtual>>,
        Res<GameScreen>,
        Res<VersusState>,
        Option<Res<CutsceneState>>,
        Option<Res<ExtractionState>>,
    ),
    (
        roster,
        active_bro,
        coop_art,
        player_sprites,
        doodad_sprites,
        grid,
        buffs,
        coop_buffs,
        piloted_mech,
    ): (
        Option<Res<CoopRoster>>,
        Option<Res<ActiveBroDef>>,
        Option<Res<crate::coop::CoopArt>>,
        Option<Res<PlayerSprites>>,
        Option<Res<DoodadSprites>>,
        Option<Res<TerrainGrid>>,
        Option<Res<ActiveSpecialBuffs>>,
        Option<Res<CoopBuffs>>,
        Option<Res<PilotedMech>>,
    ),
    (cam_q, players, guns, helis, hero_trucks): (
        Query<&Transform, With<ParallaxCamera>>,
        Query<
            (
                Option<&PlayerSlot>,
                &Player,
                &Transform,
                &Sprite,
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
        Query<
            (
                Option<&PlayerSlot>,
                &Transform,
                &Sprite,
                Option<&Visibility>,
            ),
            With<GunVisual>,
        >,
        Query<&Helicopter>,
        Query<&Transform, With<HeroTruck>>,
    ),
    (mooks, mook_guns, mook_chutes, new_corpses): (
        Query<(
            Entity,
            Option<&NetId>,
            &Mook,
            Option<&MookExtra>,
            &Transform,
            &Sprite,
            Option<&Visibility>,
        )>,
        Query<(&Transform, &Sprite, Option<&Visibility>), With<MookGun>>,
        Query<(&Transform, Option<&Visibility>), With<MookParachute>>,
        Query<(Entity, &MookCorpse, &Transform, &Sprite), Without<NetId>>,
    ),
    (bullets, grenades, enemy_bullets, enemy_rockets, enemy_bombs): (
        Query<(&Bullet, &Transform, &Sprite)>,
        Query<(&Grenade, &Transform, &Sprite)>,
        Query<(&EnemyBullet, &Transform, &Sprite)>,
        Query<(&EnemyRocket, &Transform, &Sprite)>,
        Query<(&EnemyBomb, &Transform, &Sprite)>,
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

    if !has_clients || !matches!(*screen, GameScreen::Playing | GameScreen::Paused) {
        return;
    }

    let scene_gen = net.active_scene_gen.max(1);
    let host_paused = *screen == GameScreen::Paused;
    let time_scale = time_virt.relative_speed();

    // 1. Reliable `TerrainGrid` initial baseline & per-cell + `rolled` delta broadcast.
    if let Some(g) = grid.as_deref() {
        let dims_changed = net.terrain_dims != (g.width, g.height)
            || net.terrain_shadow.len() != g.width * g.height;
        if dims_changed || net.host_needs_initial_rle {
            net.host_needs_initial_rle = false;
            net.terrain_dims = (g.width, g.height);
            net.terrain_shadow.clear();
            for row in &g.cells {
                net.terrain_shadow.extend_from_slice(row);
            }
            net.rolled_shadow.clear();
            let rolled = encode_rolled_snapshot(g);
            for &(c, r, var, turns) in &rolled {
                net.rolled_shadow
                    .insert((c as usize, r as usize), (var, turns));
            }
            let rle_bytes = NetMsg::TerrainFullRle {
                scene_gen,
                width: g.width as u16,
                height: g.height as u16,
                rle: encode_terrain_grid_rle(&g.cells),
                rolled,
            }
            .encode();
            if let Some(ref mut peer) = net.peer {
                peer.broadcast_reliable(&rle_bytes, false, now);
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
            let mut rolled_deltas: Vec<RolledEntry> = Vec::new();
            let mut removed_rolled: Vec<(usize, usize)> = Vec::new();
            for &(c, r) in net.rolled_shadow.keys() {
                if !g.rolled.contains_key(&(c, r)) {
                    removed_rolled.push((c, r));
                    rolled_deltas.push((c as u16, r as u16, u8::MAX, 0));
                }
            }
            for k in removed_rolled {
                net.rolled_shadow.remove(&k);
            }
            for (&(c, r), ro) in &g.rolled {
                let val = (ro.variant.min(254) as u8, ro.turns.clamp(-127, 127) as i8);
                if net.rolled_shadow.get(&(c, r)) != Some(&val) {
                    net.rolled_shadow.insert((c, r), val);
                    rolled_deltas.push((c as u16, r as u16, val.0, val.1));
                }
            }
            if !deltas.is_empty() || !rolled_deltas.is_empty() {
                let bytes = NetMsg::TerrainDelta {
                    scene_gen,
                    cells: deltas,
                    rolled: rolled_deltas,
                }
                .encode();
                if let Some(ref mut peer) = net.peer {
                    peer.broadcast_reliable(&bytes, false, now);
                }
            }
        }
    }

    // Reliably broadcast any newly spawned `MookCorpse` launches so Clients run
    // authentic falling/sliding/fading corpse physics (`update_mook_corpses`).
    let mut corpse_batch: Vec<CorpseSpawnEvent> = Vec::new();
    for (ce, corpse, ctf, csp) in &new_corpses {
        let id = net.alloc_net_id();
        commands.entity(ce).insert(id);
        corpse_batch.push(CorpseSpawnEvent {
            kind: corpse.kind.to_u8(),
            headless: corpse.headless,
            pos: corpse.feet(ctf),
            vel: corpse.vel,
            facing: if csp.flip_x { -1 } else { 1 },
        });
        if corpse_batch.len() >= 16 {
            let bytes = NetMsg::CorpseSpawn(std::mem::take(&mut corpse_batch)).encode();
            if let Some(ref mut peer) = net.peer {
                peer.broadcast_reliable(&bytes, false, now);
            }
        }
    }
    if !corpse_batch.is_empty() {
        let bytes = NetMsg::CorpseSpawn(corpse_batch).encode();
        if let Some(ref mut peer) = net.peer {
            peer.broadcast_reliable(&bytes, false, now);
        }
    }

    // 2. Unreliable 60 Hz `WorldSnapshot` + chunked `WorldEnemies` (`SyncController`).
    net.snapshot_accum += time_real.delta_secs().clamp(0.0, 0.05);
    if net.snapshot_accum < SNAPSHOT_INTERVAL {
        return;
    }
    net.snapshot_accum = (net.snapshot_accum - SNAPSHOT_INTERVAL).min(SNAPSHOT_INTERVAL);

    let cam_pos = cam_q
        .single()
        .map(|tf| tf.translation.truncate())
        .unwrap_or(Vec2::ZERO);

    let mut truck_plats = Vec::new();
    for tf in &hero_trucks {
        truck_plats.extend_from_slice(&truck_platforms_from_transform(tf.translation.truncate()));
    }

    // Collect each slot's exact gun sprite sheet, frame, tint, rotation, visibility, and local offset.
    let mut gun_info: [(SpriteFrame, u8, [u8; 3], bool, Vec2, i16); MAX_LOCAL_PLAYERS] = [(
        SpriteFrame::default(),
        0,
        [255, 255, 255],
        false,
        Vec2::ZERO,
        0,
    );
        MAX_LOCAL_PLAYERS];
    let mut has_gun: [bool; MAX_LOCAL_PLAYERS] = [false; MAX_LOCAL_PLAYERS];
    for (slot_opt, gtf, gsp, gvis) in &guns {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0 as usize;
        if slot < MAX_LOCAL_PLAYERS {
            let slot_sp = if slot == 0 {
                player_sprites.as_deref()
            } else {
                coop_art.as_deref().and_then(|a| a.sprites(slot as u8))
            };
            let gun_sheet = slot_sp.map_or(0, |s| encode_gun_sheet(&gsp.image, s));
            let gf = SpriteFrame::from_sprite(gsp, 32.0, 32.0);
            let hidden = matches!(gvis, Some(Visibility::Hidden));
            gun_info[slot] = (
                gf,
                gun_sheet,
                color_to_rgb_u8(gsp.color),
                hidden,
                gtf.translation.truncate(),
                quat_to_mrad(gtf.rotation),
            );
            has_gun[slot] = true;
        }
    }

    let in_cutscene = cutscene.as_deref().is_some_and(|c| c.active);
    let in_mech = piloted_mech
        .as_deref()
        .is_some_and(|pm| pm.entity.is_some());
    let in_extract_ride = extraction.as_deref().is_some_and(|e| {
        matches!(
            e.phase,
            ExtractionPhase::FakeRide | ExtractionPhase::Leaving | ExtractionPhase::Won
        )
    });
    let mut snap_players = Vec::with_capacity(MAX_LOCAL_PLAYERS);
    for (slot_opt, player, tf, sp, vis, intro, life, melee, parachute, stun, acid) in &players {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
        let bro_id = if slot == 0 {
            active_bro.as_deref().map_or(0, |a| a.0.id as u8)
        } else {
            coop_art
                .as_deref()
                .and_then(|a| a.def(slot))
                .map_or(0, |d| d.id as u8)
        };
        let def = bro_defs::by_id(bro_id as usize).unwrap_or(&bro_defs::BROS[0]);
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

        let lives = roster
            .as_deref()
            .map_or(1, |r| r.lives(slot).clamp(0, 99) as u8);
        let slot_sp = if slot == 0 {
            player_sprites.as_deref()
        } else {
            coop_art.as_deref().and_then(|a| a.sprites(slot))
        };
        let body_sheet = slot_sp.map_or(0, |s| encode_body_sheet(&sp.image, s));
        let body_frame = SpriteFrame::from_sprite(sp, 32.0, 32.0);
        let body_pos = tf.translation.truncate();
        let feet_pos = body_pos - Vec2::Y * SPRITE_OFFSET_Y;
        let (
            gun_frame_rect,
            gun_sheet,
            gun_color_rgb,
            gun_hidden,
            gun_offset_x,
            gun_offset_y,
            gun_rot_mrad,
        ) = if (slot as usize) < MAX_LOCAL_PLAYERS && has_gun[slot as usize] {
            let (gf, gs, gcol, hidden, gpos, rot) = gun_info[slot as usize];
            let off = gpos - body_pos;
            (
                gf,
                gs,
                gcol,
                hidden,
                off.x.round().clamp(-120.0, 120.0) as i8,
                off.y.round().clamp(-120.0, 120.0) as i8,
                rot,
            )
        } else {
            (SpriteFrame::default(), 0, [255, 255, 255], false, 0, 0, 0)
        };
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
        // If grounded on an un-replicated moving platform (elevator/blimp/car roof),
        // disable Client prediction so Client never falls through between snapshots.
        let grounded_on_replicated_surface = !player.grounded
            || grid.as_deref().is_none_or(|g| {
                standing_on_solid(g, feet_pos, TERRAIN_HALF.x)
                    || g.standing_on_ladder_top(feet_pos, TERRAIN_HALF.x, false)
                    || standing_on_one_way_platform(&truck_plats, feet_pos, TERRAIN_HALF.x, false)
                        .is_some()
            });
        let on_wire = grid
            .as_deref()
            .is_some_and(|g| g.wire_at(feet_pos).is_some());
        let predictable = !dead
            && visible
            && !intro_pending
            && !in_cutscene
            && !host_paused
            && (time_scale - 1.0).abs() < 0.05
            && !in_mech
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
            && !on_wire
            && !buffs_block_pred
            && grounded_on_replicated_surface;

        snap_players.push(PlayerSnapshot {
            slot,
            pos: feet_pos,
            vel: player.vel,
            facing: if player.facing < 0.0 { -1 } else { 1 },
            dead,
            grounded: player.grounded,
            visible,
            intro_pending,
            predictable,
            boarded_heli,
            special_ammo: player.special_ammo,
            lives,
            bro_id,
            body_sheet,
            gun_sheet,
            gun_color_rgb,
            body_frame,
            gun_frame_rect,
            gun_hidden,
            gun_offset_x,
            gun_offset_y,
            gun_rot_mrad,
            gun_anim_frame: player.gun_frame.clamp(0, 255) as u8,
            jump_hold_ms: (player.jump_hold.clamp(0.0, 0.255) * 1000.0).round() as u8,
            run_speed: eff_run_speed.round().clamp(1.0, u16::MAX as f32) as u16,
            jump_force: eff_jump_force.round().clamp(1.0, u16::MAX as f32) as u16,
            jump_time_ms: (def.jump_time.clamp(0.0, 0.255) * 1000.0).round() as u8,
            last_input_seq: net
                .remote_input_seqs
                .get(slot as usize)
                .copied()
                .unwrap_or(0),
        });
    }

    // Assign stable `NetId(u32)` to every living Mook, collect full visual state
    // (body + gun + parachute), and reliably despawn any Mooks removed on Host.
    let mut current_mook_ids: HashSet<u32> = HashSet::new();
    let mut enemy_candidates: Vec<(f32, EnemySnapshot)> = Vec::new();
    for (entity, net_id_opt, mook, extra, tf, sp, vis) in &mooks {
        if !mook.alive || matches!(vis, Some(Visibility::Hidden)) {
            continue;
        }
        let nid = match net_id_opt {
            Some(&id) => id,
            None => {
                let id = net.alloc_net_id();
                commands.entity(entity).insert(id);
                id
            }
        };
        current_mook_ids.insert(nid.0);
        let pos = tf.translation.truncate();
        let kind = extra.map_or(MookKind::Regular, |e| e.kind);
        let (fw, fh, _) = kind.frame_dims();
        let body_frame = SpriteFrame::from_sprite(sp, fw, fh);

        let (has_gun, gun_dx, gun_dy, gun_flip_x, gun_visible, gun_frame) =
            if let Ok((gtf, gsp, gvis)) = mook_guns.get(mook.gun) {
                let off = gtf.translation.truncate() - pos;
                let (gw, _) = kind.gun_dims();
                (
                    true,
                    off.x.round().clamp(-120.0, 120.0) as i8,
                    off.y.round().clamp(-120.0, 120.0) as i8,
                    gsp.flip_x,
                    !matches!(gvis, Some(Visibility::Hidden)),
                    SpriteFrame::from_sprite(gsp, gw, 32.0),
                )
            } else {
                (false, 0, 0, false, false, SpriteFrame::default())
            };

        let (has_parachute, para_dx, para_dy, para_visible) = if let Some(pe) =
            extra.and_then(|e| e.parachute)
            && let Ok((ptf, pvis)) = mook_chutes.get(pe)
        {
            let off = ptf.translation.truncate() - pos;
            (
                true,
                off.x.round().clamp(-120.0, 120.0) as i8,
                off.y.round().clamp(-120.0, 120.0) as i8,
                !matches!(pvis, Some(Visibility::Hidden)),
            )
        } else {
            (false, 0, 0, false)
        };

        enemy_candidates.push((
            pos.distance_squared(cam_pos),
            EnemySnapshot {
                net_id: nid.0,
                kind: kind.to_u8(),
                pos,
                flip_x: sp.flip_x,
                body_frame,
                has_gun,
                gun_dx,
                gun_dy,
                gun_flip_x,
                gun_visible,
                gun_frame,
                has_parachute,
                para_dx,
                para_dy,
                para_visible,
            },
        ));
    }

    // Broadcast reliable `EntityDespawn` for every Mook that died/despawned since last tick.
    let despawned: Vec<u32> = net
        .host_mook_ids
        .difference(&current_mook_ids)
        .copied()
        .collect();
    net.host_mook_ids = current_mook_ids;
    if !despawned.is_empty() {
        let bytes = NetMsg::EntityDespawn {
            scene_gen,
            ids: despawned,
        }
        .encode();
        if let Some(ref mut peer) = net.peer {
            peer.broadcast_reliable(&bytes, false, now);
        }
    }

    // Send up to 48 nearest Mooks split into <=24-entry MTU-safe packets.
    if enemy_candidates.len() > 48 {
        enemy_candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        enemy_candidates.truncate(48);
    }
    if !enemy_candidates.is_empty() {
        let all_enemies: Vec<EnemySnapshot> =
            enemy_candidates.into_iter().map(|(_, e)| e).collect();
        let enemy_seq = net.next_enemy_seq;
        net.next_enemy_seq = net.next_enemy_seq.wrapping_add(1).max(1);
        let chunks: Vec<&[EnemySnapshot]> = all_enemies.chunks(24).collect();
        let total = chunks.len() as u8;
        for (idx, chunk) in chunks.into_iter().enumerate() {
            let bytes = NetMsg::WorldEnemies(EnemyBatchMsg {
                scene_gen,
                seq: enemy_seq,
                batch_idx: idx as u8,
                batch_total: total,
                enemies: chunk.to_vec(),
            })
            .encode();
            if let Some(ref mut peer) = net.peer {
                peer.broadcast_unreliable(&bytes, false);
            }
        }
    }

    // Prioritize up to 24 nearest visible projectiles (skip invisible melee StrikeBoxes!),
    // carrying exact per-bro texture source & animation cell so all 48 bros match 1:1.
    let mut proj_candidates: Vec<(f32, ProjectileSnapshot)> = Vec::new();
    for (b, tf, sp) in &bullets {
        if sp.color.alpha() <= 0.01 {
            continue;
        }
        let pos = tf.translation.truncate();
        let kind = if b.def.explode_range > 0.0 {
            PROJ_KIND_ROCKET
        } else {
            PROJ_KIND_BULLET
        };
        let (owner_slot, tex_kind) = classify_projectile_tex(
            &sp.image,
            player_sprites.as_deref(),
            coop_art.as_deref(),
            doodad_sprites.as_deref(),
        );
        let (frame_col, frame_row, frame_w, frame_h) = projectile_frame_from_sprite(sp);
        let (sx, sy) = sprite_size_u8(sp, Vec2::new(16.0, 16.0));
        let rgb = color_to_rgb_u8(sp.color);
        proj_candidates.push((
            pos.distance_squared(cam_pos),
            ProjectileSnapshot {
                kind,
                owner_slot,
                tex_kind,
                pos,
                rot_mrad: quat_to_mrad(tf.rotation),
                flip_x: sp.flip_x,
                size_x: sx,
                size_y: sy,
                frame_col,
                frame_row,
                frame_w,
                frame_h,
                color_rgb: rgb,
            },
        ));
    }
    for (_, tf, sp) in &grenades {
        if sp.color.alpha() <= 0.01 {
            continue;
        }
        let pos = tf.translation.truncate();
        let (owner_slot, tex_kind) = classify_projectile_tex(
            &sp.image,
            player_sprites.as_deref(),
            coop_art.as_deref(),
            doodad_sprites.as_deref(),
        );
        let (frame_col, frame_row, frame_w, frame_h) = projectile_frame_from_sprite(sp);
        let (sx, sy) = sprite_size_u8(sp, Vec2::new(10.0, 10.0));
        let rgb = color_to_rgb_u8(sp.color);
        proj_candidates.push((
            pos.distance_squared(cam_pos),
            ProjectileSnapshot {
                kind: PROJ_KIND_GRENADE,
                owner_slot,
                tex_kind,
                pos,
                rot_mrad: quat_to_mrad(tf.rotation),
                flip_x: sp.flip_x,
                size_x: sx,
                size_y: sy,
                frame_col,
                frame_row,
                frame_w,
                frame_h,
                color_rgb: rgb,
            },
        ));
    }
    for (_, tf, sp) in &enemy_bullets {
        let pos = tf.translation.truncate();
        let (frame_col, frame_row, frame_w, frame_h) = projectile_frame_from_sprite(sp);
        let (sx, sy) = sprite_size_u8(sp, Vec2::new(10.0, 10.0));
        let mut rgb = color_to_rgb_u8(sp.color);
        if rgb == [255, 255, 255] {
            rgb = [255, 160, 130];
        }
        proj_candidates.push((
            pos.distance_squared(cam_pos),
            ProjectileSnapshot {
                kind: PROJ_KIND_ENEMY_BULLET,
                owner_slot: -1,
                tex_kind: PROJ_TEX_DOODAD_BULLET,
                pos,
                rot_mrad: quat_to_mrad(tf.rotation),
                flip_x: sp.flip_x,
                size_x: sx,
                size_y: sy,
                frame_col,
                frame_row,
                frame_w,
                frame_h,
                color_rgb: rgb,
            },
        ));
    }
    for (_, tf, sp) in &enemy_rockets {
        let pos = tf.translation.truncate();
        let (frame_col, frame_row, frame_w, frame_h) = projectile_frame_from_sprite(sp);
        let (sx, sy) = sprite_size_u8(sp, Vec2::new(16.0, 10.0));
        let mut rgb = color_to_rgb_u8(sp.color);
        if rgb == [255, 255, 255] {
            rgb = [255, 130, 80];
        }
        proj_candidates.push((
            pos.distance_squared(cam_pos),
            ProjectileSnapshot {
                kind: PROJ_KIND_ROCKET,
                owner_slot: -1,
                tex_kind: PROJ_TEX_ENEMY_ROCKET,
                pos,
                rot_mrad: quat_to_mrad(tf.rotation),
                flip_x: sp.flip_x,
                size_x: sx,
                size_y: sy,
                frame_col,
                frame_row,
                frame_w,
                frame_h,
                color_rgb: rgb,
            },
        ));
    }
    for (_, tf, sp) in &enemy_bombs {
        let pos = tf.translation.truncate();
        let (frame_col, frame_row, frame_w, frame_h) = projectile_frame_from_sprite(sp);
        let (sx, sy) = sprite_size_u8(sp, Vec2::new(14.0, 14.0));
        let rgb = color_to_rgb_u8(sp.color);
        proj_candidates.push((
            pos.distance_squared(cam_pos),
            ProjectileSnapshot {
                kind: PROJ_KIND_ENEMY_BULLET,
                owner_slot: -1,
                tex_kind: PROJ_TEX_DOODAD_BULLET,
                pos,
                rot_mrad: quat_to_mrad(tf.rotation),
                flip_x: sp.flip_x,
                size_x: sx,
                size_y: sy,
                frame_col,
                frame_row,
                frame_w,
                frame_h,
                color_rgb: rgb,
            },
        ));
    }
    if proj_candidates.len() > 24 {
        proj_candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        proj_candidates.truncate(24);
    }
    let snap_projectiles: Vec<ProjectileSnapshot> =
        proj_candidates.into_iter().map(|(_, p)| p).collect();

    let mut kills = [0u16; MAX_LOCAL_PLAYERS];
    let mut suicides = [0u16; MAX_LOCAL_PLAYERS];
    let mut wins = [0u16; MAX_LOCAL_PLAYERS];
    let mut brodown_tied = 0u8;
    for i in 0..MAX_LOCAL_PLAYERS {
        kills[i] = versus.kills[i].min(u16::MAX as u32) as u16;
        suicides[i] = versus.suicides[i].min(u16::MAX as u32) as u16;
        wins[i] = versus.round_wins[i].min(u16::MAX as u32) as u16;
        if versus.brodown_tied[i] {
            brodown_tied |= 1 << i;
        }
    }

    let snap_seq = net.next_world_seq;
    net.next_world_seq = net.next_world_seq.wrapping_add(1).max(1);
    let snap = WorldSnapshot {
        scene_gen,
        snap_seq,
        timestamp: now,
        time_scale,
        host_paused,
        cam_pos,
        players: snap_players,
        projectiles: snap_projectiles,
        versus_round_over: versus.round_over,
        versus_winner: versus.winner.map_or(-1, |w| w as i8),
        versus_is_draw: versus.is_draw,
        versus_round_timer: versus.round_timer,
        versus_brodown_tied: brodown_tied,
        versus_kills: kills,
        versus_suicides: suicides,
        versus_wins: wins,
    };
    let bytes = NetMsg::WorldSnapshot(snap).encode();
    if let Some(ref mut peer) = net.peer {
        peer.broadcast_unreliable(&bytes, false);
    }
}

/// Runs on remote Clients during `GameScreen::Playing` (and under Client's local
/// `Paused` overlay): samples [`InterpBuffer`] per player slot and applies exact
/// Host sprite frames, transforms, visibility, bro swaps, lives, ammo, camera,
/// `NetId`-keyed Mooks (with attached `MookGun` + `MookParachute`), projectiles,
/// and Versus scores.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_client_apply(
    mut commands: Commands,
    time_real: Res<Time<Real>>,
    mut net: ResMut<NetSession>,
    (mut roster, mut versus, extraction, grid, platforms): (
        Option<ResMut<CoopRoster>>,
        Option<ResMut<VersusState>>,
        Option<Res<ExtractionState>>,
        Option<Res<TerrainGrid>>,
        Option<Res<OneWayPlatforms>>,
    ),
    (active_bro, coop_art, mut pending_bro, mut coop_pending): (
        Option<Res<ActiveBroDef>>,
        Option<Res<CoopArt>>,
        Option<ResMut<PendingBroSwitch>>,
        Option<ResMut<CoopPendingSwitches>>,
    ),
    (doodad_sprites, player_sprites, hud_sprites): (
        Option<Res<DoodadSprites>>,
        Option<Res<PlayerSprites>>,
        Option<Res<HudSprites>>,
    ),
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
            (
                Without<GunVisual>,
                Without<NetProjectileVisual>,
                Without<HudLivesText>,
            ),
        >,
        Query<
            (
                Option<&PlayerSlot>,
                &mut Transform,
                &mut Sprite,
                Option<&mut Visibility>,
            ),
            (
                With<GunVisual>,
                Without<NetProjectileVisual>,
                Without<HudLivesText>,
            ),
        >,
        Query<
            Entity,
            (
                Or<(With<Mook>, With<MookGun>, With<MookParachute>)>,
                Without<NetClientMook>,
            ),
        >,
        Query<
            (&mut Transform, &mut Sprite, &mut Visibility),
            (With<NetClientMook>, Without<HudLivesText>),
        >,
        Query<
            (
                &NetProjectileVisual,
                &mut Transform,
                &mut Sprite,
                &mut Visibility,
            ),
            Without<HudLivesText>,
        >,
        Query<(Option<&PlayerSlot>, &mut Sprite), With<HudLivesText>>,
    )>,
) {
    if !net.is_client() {
        return;
    }
    let dt = time_real.delta_secs().clamp(0.0, 0.05);
    let now = net.clock;

    // 0. Purge locally pre-spawned Mooks/MookGuns/MookParachutes once per scene
    // so Host's `NetId`-keyed enemies are the single source of truth (zero floating guns!).
    let active_gen = net.active_scene_gen.max(1);
    if net.client_mooks_cleared_gen != active_gen {
        let local_mook_entities: Vec<Entity> = set.p3().iter().collect();
        for e in local_mook_entities {
            commands.entity(e).try_despawn();
        }
        net.client_mooks_cleared_gen = active_gen;
    }

    let sample_now = now + net.host_clock_offset.unwrap_or(0.0);
    let mut sampled: [Option<PlayerSnapshot>; MAX_LOCAL_PLAYERS] = Default::default();
    let local_slot = net.local_slot as usize;
    for (slot, s) in sampled.iter_mut().enumerate() {
        if slot == local_slot {
            // Drive local player directly from latest Host snapshot (no 75 ms InterpBuffer
            // rubber-band when `predictable` toggles on ladders/specials/slow-mo).
            *s = net
                .latest_world
                .as_ref()
                .and_then(|ws| ws.players.iter().find(|p| p.slot as usize == slot))
                .cloned();
        } else {
            *s = net.player_interps[slot].sample(sample_now);
        }
    }

    // 1. Server Reconciliation for the local player's bro (`Hero.IsMine`).
    let extracting = extraction.as_deref().is_some_and(|e| e.is_over());
    if let Some(ref ws) = net.latest_world
        && ws.snap_seq > net.last_reconciled_seq
        && let Some(auth) = ws.players.iter().find(|p| p.slot as usize == local_slot)
    {
        let auth_clone = auth.clone();
        let seq = ws.snap_seq;
        let host_paused = ws.host_paused;
        net.last_reconciled_seq = seq;
        if !auth_clone.predictable
            || auth_clone.dead
            || auth_clone.intro_pending
            || !auth_clone.visible
            || extracting
            || host_paused
        {
            net.pred_state = None;
            net.pred_visual_offset = Vec2::ZERO;
            net.input_history.clear();
        } else if let Some(g) = grid.as_deref() {
            let (base_speed, base_jump, base_jt) = bro_kinematics_for_id(auth_clone.bro_id);
            let speed = if auth_clone.run_speed > 0 {
                auth_clone.run_speed as f32
            } else {
                base_speed
            };
            let jump = if auth_clone.jump_force > 0 {
                auth_clone.jump_force as f32
            } else {
                base_jump
            };
            let jump_time = if auth_clone.jump_time_ms > 0 {
                auth_clone.jump_time_ms as f32 / 1000.0
            } else {
                base_jt
            };
            let auth_jump_hold = auth_clone.jump_hold_ms as f32 / 1000.0;
            let plats = platforms.as_deref().map_or(&[][..], |pl| pl.0.as_slice());
            let net_ref = &mut *net;
            reconcile_local_bro(
                &mut net_ref.pred_state,
                &mut net_ref.pred_visual_offset,
                &mut net_ref.input_history,
                g,
                plats,
                auth_clone.pos,
                auth_clone.vel,
                if auth_clone.facing < 0 { -1.0 } else { 1.0 },
                auth_clone.grounded,
                auth_jump_hold,
                auth_clone.last_input_seq,
                speed,
                jump,
                jump_time,
            );
        }
    }
    net.pred_visual_offset = tick_visual_offset(net.pred_visual_offset, dt);

    let local_pred_visual = net
        .pred_state
        .filter(|_| !extracting && !net.host_paused)
        .map(|ps| {
            let vis_pos = if let Some(g) = grid.as_deref() {
                safe_visual_pos(g, ps.pos, net.pred_visual_offset)
            } else {
                ps.pos + net.pred_visual_offset
            };
            (ps, vis_pos)
        });

    // 2. Apply player bodies, visibility, intro flags, lives, ammo, and bro swaps.
    let local_smooth = 1.0 - (-24.0 * dt).exp();
    let mut lives_by_slot: [Option<u8>; MAX_LOCAL_PLAYERS] = [None; MAX_LOCAL_PLAYERS];
    let mut rendered_body: [Option<(Vec2, bool, bool)>; MAX_LOCAL_PLAYERS] =
        [None; MAX_LOCAL_PLAYERS];
    for (slot_opt, mut player, mut tf, mut sprite, mut vis, mut intro, mut life) in &mut set.p1() {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0 as usize;
        let Some(ref snap) = sampled[slot] else {
            continue;
        };
        lives_by_slot[slot] = Some(snap.lives);
        let use_pred = slot == local_slot
            && snap.predictable
            && !snap.dead
            && snap.visible
            && !snap.intro_pending
            && local_pred_visual.is_some();
        let facing_left = if let (true, Some((pred, visual_pos))) = (use_pred, local_pred_visual) {
            tf.translation.x = visual_pos.x;
            tf.translation.y = visual_pos.y + SPRITE_OFFSET_Y;
            player.vel = pred.vel;
            player.facing = pred.facing;
            player.grounded = pred.grounded;
            sprite.flip_x = pred.facing < 0.0;
            let host_special_pose = snap.body_sheet != 0
                || snap.gun_hidden
                || snap.body_frame.row >= 3
                || (snap.body_frame.row == 0 && snap.body_frame.col >= 6)
                || snap.body_frame.w != 32;
            if host_special_pose {
                sprite.rect = Some(snap.body_frame.to_rect());
                sprite.custom_size = Some(snap.body_frame.size());
            } else {
                let (col, row) = if !pred.grounded {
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
                    (snap.body_frame.col as usize, snap.body_frame.row as usize)
                };
                sprite.rect = Some(Rect::new(
                    col as f32 * 32.0,
                    row as f32 * 32.0,
                    (col + 1) as f32 * 32.0,
                    (row + 1) as f32 * 32.0,
                ));
                sprite.custom_size = Some(Vec2::splat(32.0));
            }
            pred.facing < 0.0
        } else {
            let target = Vec2::new(snap.pos.x, snap.pos.y + SPRITE_OFFSET_Y);
            if slot == local_slot && tf.translation.truncate().distance(target) <= 48.0 {
                tf.translation.x = tf.translation.x.lerp(target.x, local_smooth);
                tf.translation.y = tf.translation.y.lerp(target.y, local_smooth);
            } else {
                tf.translation.x = target.x;
                tf.translation.y = target.y;
            }
            player.vel = snap.vel;
            player.facing = if snap.facing < 0 { -1.0 } else { 1.0 };
            player.grounded = snap.grounded;
            sprite.flip_x = snap.facing < 0;
            sprite.rect = Some(snap.body_frame.to_rect());
            sprite.custom_size = Some(snap.body_frame.size());
            snap.facing < 0
        };
        // Sync body texture sheet (`body`, `alt_body`, `extra[i]`) once Client's bro matches Host.
        let loaded_bro_id = if slot == 0 {
            active_bro.as_deref().map_or(usize::MAX, |a| a.0.id)
        } else {
            coop_art
                .as_deref()
                .and_then(|a| a.def(slot as u8))
                .map_or(usize::MAX, |d| d.id)
        };
        if loaded_bro_id == snap.bro_id as usize {
            let slot_sp = if slot == 0 {
                player_sprites.as_deref()
            } else {
                coop_art.as_deref().and_then(|a| a.sprites(slot as u8))
            };
            if let Some(sp) = slot_sp {
                let desired = resolve_body_sheet(snap.body_sheet, sp);
                if sprite.image != *desired {
                    sprite.image = desired.clone();
                }
            }
        }
        tf.translation.z = if snap.boarded_heli {
            Z_RIDER + slot as f32 * 0.02
        } else {
            Z_PLAYER + slot as f32 * 0.02
        };
        rendered_body[slot] = Some((tf.translation.truncate(), facing_left, snap.boarded_heli));
        player.special_ammo = snap.special_ammo;
        player.gun_frame = snap.gun_anim_frame as i32;
        if let Some(i) = intro.as_deref_mut() {
            i.pending = snap.intro_pending;
        }
        if let Some(v) = vis.as_deref_mut() {
            // Preserve dead bro corpse visibility when Host keeps the corpse sprite visible.
            *v = if !snap.visible || snap.intro_pending {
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

    // Update Client `HudLivesText` Sprite so lives graphic matches Host's `PlayerSnapshot`.
    if let Some(hs) = hud_sprites.as_deref() {
        for (slot_opt, mut sp) in &mut set.p6() {
            let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0 as usize;
            if let Some(lives) = lives_by_slot.get(slot).copied().flatten() {
                let digit = (lives as usize).min(9);
                if let Some(img) = hs.lives.get(digit)
                    && sp.image != *img
                {
                    sp.image = img.clone();
                }
            }
        }
    }

    // 3. Apply player guns anchored strictly to the rendered body transform (zero detachment,
    // exact per-bro gun sheet/alt/extra, tint, and turn-frame X offset mirror).
    for (slot_opt, mut tf, mut sprite, mut vis) in &mut set.p2() {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0 as usize;
        let Some(ref snap) = sampled[slot] else {
            continue;
        };
        let (body_pos, facing_left, boarded) = rendered_body[slot].unwrap_or((
            Vec2::new(snap.pos.x, snap.pos.y + SPRITE_OFFSET_Y),
            snap.facing < 0,
            snap.boarded_heli,
        ));
        let facing_mirrored = facing_left != (snap.facing < 0);
        let gx = if facing_mirrored {
            -(snap.gun_offset_x as f32)
        } else {
            snap.gun_offset_x as f32
        };
        let rot_rad = if facing_mirrored {
            -(snap.gun_rot_mrad as f32 / 1000.0)
        } else {
            snap.gun_rot_mrad as f32 / 1000.0
        };
        let loaded_bro_id = if slot == 0 {
            active_bro.as_deref().map_or(usize::MAX, |a| a.0.id)
        } else {
            coop_art
                .as_deref()
                .and_then(|a| a.def(slot as u8))
                .map_or(usize::MAX, |d| d.id)
        };
        if loaded_bro_id == snap.bro_id as usize {
            let slot_sp = if slot == 0 {
                player_sprites.as_deref()
            } else {
                coop_art.as_deref().and_then(|a| a.sprites(slot as u8))
            };
            if let Some(sp) = slot_sp {
                let desired = resolve_gun_sheet(snap.gun_sheet, sp);
                if sprite.image != *desired {
                    sprite.image = desired.clone();
                }
            }
        }
        tf.translation.x = body_pos.x + gx;
        tf.translation.y = body_pos.y + snap.gun_offset_y as f32;
        tf.translation.z = if boarded {
            Z_RIDER + slot as f32 * 0.02 + 0.01
        } else {
            Z_PLAYER + slot as f32 * 0.02 + 0.01
        };
        tf.rotation = Quat::from_rotation_z(rot_rad);
        sprite.flip_x = facing_left;
        sprite.rect = Some(snap.gun_frame_rect.to_rect());
        sprite.custom_size = Some(snap.gun_frame_rect.size());
        sprite.color = Color::srgb(
            snap.gun_color_rgb[0] as f32 / 255.0,
            snap.gun_color_rgb[1] as f32 / 255.0,
            snap.gun_color_rgb[2] as f32 / 255.0,
        );
        if let Some(v) = vis.as_deref_mut() {
            *v = if snap.dead || !snap.visible || snap.intro_pending || snap.gun_hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
    }

    // 4. Process reliable `EntityDespawn` + cosmetic `MookCorpse` spawns + sync `NetId`-keyed Client Mooks.
    let corpses_to_spawn = std::mem::take(&mut net.pending_corpses);
    for ev in corpses_to_spawn {
        spawn_mook_corpse(
            &mut commands,
            doodad_sprites.as_deref(),
            ev.pos,
            ev.vel,
            if ev.facing < 0 { -1.0 } else { 1.0 },
            Victim {
                headless: ev.headless,
                ..Victim::from(MookKind::from_u8(ev.kind))
            },
            None,
        );
    }
    let despawns = std::mem::take(&mut net.pending_despawns);
    for id in despawns {
        if let Some(vis) = net.client_mooks.remove(&id) {
            commands.entity(vis.body).try_despawn();
            commands.entity(vis.gun).try_despawn();
            if let Some(p) = vis.parachute {
                commands.entity(p).try_despawn();
            }
        }
    }
    let enemy_alpha = 1.0 - (-22.0 * dt).exp();
    if let Some(ds) = doodad_sprites.as_deref() {
        let mut to_spawn: Vec<(EnemySnapshot, f64)> = Vec::new();
        {
            let mut mook_q = set.p4();
            let enemies_snapshot: Vec<(EnemySnapshot, f64)> =
                net.latest_enemies.values().cloned().collect();
            for (es, received_at) in enemies_snapshot {
                if let Some(entry) = net.client_mooks.get_mut(&es.net_id) {
                    // Preserve real packet arrival timestamp so stale Mook culling triggers!
                    entry.last_seen = received_at;
                    let kind_changed = entry.kind != es.kind;
                    if kind_changed {
                        entry.kind = es.kind;
                    }
                    let kind = MookKind::from_u8(es.kind);
                    // Update body transform + exact sprite frame (snap if teleport > 64 px).
                    if let Ok((mut btf, mut bsp, mut bvis)) = mook_q.get_mut(entry.body) {
                        if kind_changed {
                            bsp.image = ds.body(kind).clone();
                        }
                        let dist = btf.translation.truncate().distance(es.pos);
                        if dist > 64.0 {
                            btf.translation.x = es.pos.x;
                            btf.translation.y = es.pos.y;
                        } else {
                            btf.translation.x = btf.translation.x.lerp(es.pos.x, enemy_alpha);
                            btf.translation.y = btf.translation.y.lerp(es.pos.y, enemy_alpha);
                        }
                        bsp.flip_x = es.flip_x;
                        bsp.rect = Some(es.body_frame.to_rect());
                        bsp.custom_size = Some(es.body_frame.size());
                        *bvis = Visibility::Inherited;
                    }
                    let body_pos_now = mook_q
                        .get(entry.body)
                        .map(|(tf, ..)| tf.translation.truncate())
                        .unwrap_or(es.pos);
                    // Update gun transform + exact sprite frame + visibility.
                    if let Ok((mut gtf, mut gsp, mut gvis)) = mook_q.get_mut(entry.gun) {
                        if kind_changed {
                            gsp.image = ds.gun_sheet(kind).clone();
                        }
                        if es.has_gun && es.gun_visible {
                            gtf.translation.x = body_pos_now.x + es.gun_dx as f32;
                            gtf.translation.y = body_pos_now.y + es.gun_dy as f32;
                            gsp.flip_x = es.gun_flip_x;
                            gsp.rect = Some(es.gun_frame.to_rect());
                            gsp.custom_size = Some(es.gun_frame.size());
                            *gvis = Visibility::Inherited;
                        } else {
                            *gvis = Visibility::Hidden;
                        }
                    }
                    // Update or spawn/hide parachute canopy.
                    if es.has_parachute && es.para_visible {
                        let ppos = Vec2::new(
                            body_pos_now.x + es.para_dx as f32,
                            body_pos_now.y + es.para_dy as f32,
                        );
                        if let Some(pe) = entry.parachute {
                            if let Ok((mut ptf, _, mut pvis)) = mook_q.get_mut(pe) {
                                ptf.translation.x = ppos.x;
                                ptf.translation.y = ppos.y;
                                *pvis = Visibility::Inherited;
                            }
                        } else {
                            let z_base = Z_ENEMY + ((es.net_id % 500) as f32) * 0.005;
                            let pe = commands
                                .spawn((
                                    NetClientMook,
                                    Sprite {
                                        image: ds.mook_parachute.clone(),
                                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                                        custom_size: Some(Vec2::splat(32.0)),
                                        ..default()
                                    },
                                    Transform::from_xyz(ppos.x, ppos.y, z_base - 0.0015),
                                    Visibility::Inherited,
                                ))
                                .id();
                            entry.parachute = Some(pe);
                        }
                    } else if let Some(pe) = entry.parachute
                        && let Ok((_, _, mut pvis)) = mook_q.get_mut(pe)
                    {
                        *pvis = Visibility::Hidden;
                    }
                } else if !net.client_despawned_ids.contains(&es.net_id) {
                    to_spawn.push((es, received_at));
                }
            }
        }

        for (es, received_at) in to_spawn {
            let kind = MookKind::from_u8(es.kind);
            let z_body = Z_ENEMY + ((es.net_id % 500) as f32) * 0.005;
            let body = commands
                .spawn((
                    NetClientMook,
                    Sprite {
                        image: ds.body(kind).clone(),
                        rect: Some(es.body_frame.to_rect()),
                        flip_x: es.flip_x,
                        custom_size: Some(es.body_frame.size()),
                        ..default()
                    },
                    Transform::from_xyz(es.pos.x, es.pos.y, z_body),
                    Visibility::Inherited,
                ))
                .id();
            let gun = commands
                .spawn((
                    NetClientMook,
                    Sprite {
                        image: ds.gun_sheet(kind).clone(),
                        rect: Some(es.gun_frame.to_rect()),
                        flip_x: es.gun_flip_x,
                        custom_size: Some(es.gun_frame.size()),
                        ..default()
                    },
                    Transform::from_xyz(
                        es.pos.x + es.gun_dx as f32,
                        es.pos.y + es.gun_dy as f32,
                        z_body + 0.0015,
                    ),
                    if es.has_gun && es.gun_visible {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ))
                .id();
            let parachute = if es.has_parachute && es.para_visible {
                Some(
                    commands
                        .spawn((
                            NetClientMook,
                            Sprite {
                                image: ds.mook_parachute.clone(),
                                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                                custom_size: Some(Vec2::splat(32.0)),
                                ..default()
                            },
                            Transform::from_xyz(
                                es.pos.x + es.para_dx as f32,
                                es.pos.y + es.para_dy as f32,
                                z_body - 0.0015,
                            ),
                            Visibility::Inherited,
                        ))
                        .id(),
                )
            } else {
                None
            };
            net.client_mooks.insert(
                es.net_id,
                ClientMookVisual {
                    body,
                    gun,
                    parachute,
                    kind: es.kind,
                    last_seen: received_at,
                },
            );
        }

        // Cull any Client Mook that hasn't been seen in > 1.5s (e.g. offscreen or missed despawn).
        let stale_ids: Vec<u32> = net
            .client_mooks
            .iter()
            .filter(|(_, v)| now - v.last_seen > CLIENT_MOOK_STALE_SECS)
            .map(|(&id, _)| id)
            .collect();
        for id in stale_ids {
            net.latest_enemies.remove(&id);
            if let Some(vis) = net.client_mooks.remove(&id) {
                commands.entity(vis.body).try_despawn();
                commands.entity(vis.gun).try_despawn();
                if let Some(p) = vis.parachute {
                    commands.entity(p).try_despawn();
                }
            }
        }
    }

    // 5. Apply camera, pooled projectiles (unique Z), and Versus scores.
    if let Some(ref ws) = net.latest_world {
        let cam_alpha = 1.0 - (-18.0 * dt).exp();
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
        let pick_tex = |pr: &ProjectileSnapshot| -> Option<Handle<Image>> {
            resolve_projectile_tex(
                pr.owner_slot,
                pr.tex_kind,
                player_sprites.as_deref(),
                coop_art.as_deref(),
                doodad_sprites.as_deref(),
            )
        };
        let proj_rect = |pr: &ProjectileSnapshot| -> Option<Rect> {
            (pr.frame_w > 0 && pr.frame_h > 0).then(|| {
                SpriteFrame {
                    col: pr.frame_col,
                    row: pr.frame_row,
                    w: pr.frame_w,
                    h: pr.frame_h,
                }
                .to_rect()
            })
        };
        let mut max_existing = 0usize;
        for (tag, mut tf, mut sp, mut vis) in &mut set.p5() {
            max_existing = max_existing.max(tag.0 + 1);
            if let Some(pr) = ws.projectiles.get(tag.0) {
                if let Some(tex) = pick_tex(pr)
                    && sp.image != tex
                {
                    sp.image = tex;
                }
                sp.rect = proj_rect(pr);
                tf.translation.x = pr.pos.x;
                tf.translation.y = pr.pos.y;
                tf.translation.z = Z_BULLET + (tag.0 as f32) * 0.001;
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
                if let Some(tex) = pick_tex(pr) {
                    commands.spawn((
                        NetProjectileVisual(idx),
                        Sprite {
                            image: tex,
                            rect: proj_rect(pr),
                            color: Color::srgb(
                                pr.color_rgb[0] as f32 / 255.0,
                                pr.color_rgb[1] as f32 / 255.0,
                                pr.color_rgb[2] as f32 / 255.0,
                            ),
                            flip_x: pr.flip_x,
                            custom_size: Some(Vec2::new(pr.size_x as f32, pr.size_y as f32)),
                            ..default()
                        },
                        Transform::from_xyz(pr.pos.x, pr.pos.y, Z_BULLET + (idx as f32) * 0.001)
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
            vs.round_timer = ws.versus_round_timer;
            for i in 0..MAX_LOCAL_PLAYERS {
                vs.kills[i] = ws.versus_kills[i] as u32;
                vs.suicides[i] = ws.versus_suicides[i] as u32;
                vs.round_wins[i] = ws.versus_wins[i] as u32;
                vs.brodown_tied[i] = (ws.versus_brodown_tied & (1 << i)) != 0;
            }
        }
    }
}
