//! World-object, boss, vehicle, checkpoint, cage, extraction, and cross-screen
//! transition replication between Host and Clients.

use bevy::prelude::*;

use crate::bone_worm::BoneWorm;
use crate::bosses::{
    AlienGiantBossSandworm, AlienGiantSandWorm, AlienHeartBoss, AlienSandwormBoss, BossTankBoss,
    BroodWorm, DolfBoss, Elevator, GiantElevator, MammothTankBoss, MookMech, RailBoss,
    WallOfGunsTurret,
};
use crate::doodads::{Cage, Checkpoint, PureEvil, Rescue};
use crate::doors::Door;
use crate::extraction::{ExtractionPhase, ExtractionSprites, ExtractionState, HeliOrder};
use crate::final_bosses::FinalBoss;
use crate::flow::MissionFail;
use crate::helicopter::{Helicopter, spawn_helicopter};
use crate::level::{CampaignKind, CampaignState};
use crate::menu::{GameScreen, MissionStats};
use crate::parallax::ParallaxCamera;
use crate::terrain::TerrainGrid;
use crate::vehicles::artillery::MookArtilleryTruck;
use crate::vehicles::blimp::Blimp;
use crate::vehicles::drill_carrier::DrillCarrier;
use crate::vehicles::dump_truck::MookDumpTruck;
use crate::vehicles::gun_placement::MookGunplacement;
use crate::vehicles::motorbike::MotorBike;
use crate::vehicles::tanks::MookTank;
use crate::vehicles::trucks::MookTruck;
use crate::versus::VersusState;

use super::NetSession;
use super::protocol::{
    ACTOR_BOSS, ACTOR_CAGE, ACTOR_DOOR, ACTOR_ELEVATOR, ACTOR_HELI, ACTOR_PURE_EVIL, ACTOR_RESCUE,
    ACTOR_VEHICLE, ActorSnapshot, LevelFlowState, NetMsg,
};
use super::sync::{
    build_scene_msg, encode_campaign_kind, encode_screen, encode_versus_kind, quat_to_mrad,
};

const ACTORS_INTERVAL: f32 = 1.0 / 30.0;

#[allow(clippy::type_complexity)]
type VehicleFilter = Or<(
    With<MookTank>,
    With<MookTruck>,
    With<MookArtilleryTruck>,
    With<MookDumpTruck>,
    With<MookGunplacement>,
    With<Blimp>,
    With<DrillCarrier>,
    With<MotorBike>,
    With<MookMech>,
)>;

#[allow(clippy::type_complexity)]
type BossFilter = Or<(
    With<BossTankBoss>,
    With<MammothTankBoss>,
    With<RailBoss>,
    With<DolfBoss>,
    With<AlienHeartBoss>,
    With<AlienSandwormBoss>,
    With<AlienGiantSandWorm>,
    With<AlienGiantBossSandworm>,
    With<BroodWorm>,
    With<BoneWorm>,
    With<WallOfGunsTurret>,
    With<FinalBoss>,
)>;

type ElevatorFilter = Or<(With<Elevator>, With<GiantElevator>)>;

fn encode_extraction_phase(p: ExtractionPhase) -> u8 {
    match p {
        ExtractionPhase::Inactive => 0,
        ExtractionPhase::Called => 1,
        ExtractionPhase::FakeRide => 2,
        ExtractionPhase::Leaving => 3,
        ExtractionPhase::Won => 4,
    }
}

fn decode_extraction_phase(v: u8) -> ExtractionPhase {
    match v {
        1 => ExtractionPhase::Called,
        2 => ExtractionPhase::FakeRide,
        3 => ExtractionPhase::Leaving,
        4 => ExtractionPhase::Won,
        _ => ExtractionPhase::Inactive,
    }
}

/// Runs unconditionally on Host across **all** screens (`Playing`, `Map`,
/// `Flight`, `Credits`, `Online`) so screen transitions and same-level restarts
/// (`MissionFail.restart_gen`) immediately broadcast `SceneStart` to Clients.
#[allow(clippy::too_many_arguments)]
pub fn net_host_scene_sync(
    screen: Res<GameScreen>,
    campaign: Res<CampaignState>,
    campaign_kind: Res<CampaignKind>,
    versus: Res<VersusState>,
    fail: Res<MissionFail>,
    grid: Option<Res<TerrainGrid>>,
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

    let level_idx = if versus.is_active() {
        versus.arena_index
    } else {
        campaign.index
    };
    let sig = (
        encode_screen(*screen),
        encode_campaign_kind(*campaign_kind),
        encode_versus_kind(versus.kind),
        level_idx,
        fail.restart_gen,
    );
    if net.last_scene_sig != Some(sig) {
        net.last_scene_sig = Some(sig);
        net.last_level_flow = None;
        if let Some(g) = grid.as_deref() {
            net.terrain_dims = (g.width, g.height);
            net.terrain_shadow.clear();
            for row in &g.cells {
                net.terrain_shadow.extend_from_slice(row);
            }
        }
        let player_count = net.lobby.player_count().max(1) as u8;
        if has_clients && let Some(ref mut peer) = net.peer {
            let sid = peer.bump_session_id();
            let msg = build_scene_msg(
                sid,
                *screen,
                *campaign_kind,
                &campaign,
                &versus,
                fail.restart_gen,
                player_count,
            );
            peer.broadcast_reliable(&NetMsg::SceneStart(msg).encode(), true, now);
        }
    }
}

fn push_actor(
    out: &mut Vec<(f32, ActorSnapshot)>,
    cam_pos: Vec2,
    family: u8,
    index: usize,
    tf: &Transform,
    sp: Option<&Sprite>,
    vis: Option<&Visibility>,
) {
    let pos = tf.translation.truncate();
    out.push((
        pos.distance_squared(cam_pos),
        ActorSnapshot {
            family,
            index: index.min(u16::MAX as usize) as u16,
            pos,
            rot_mrad: quat_to_mrad(tf.rotation),
            flip_x: sp.is_some_and(|s| s.flip_x),
            visible: !matches!(vis, Some(Visibility::Hidden)),
        },
    ));
}

/// Runs on Host during `GameScreen::Playing`:
/// - Broadcasts reliable [`LevelFlowState`] whenever checkpoints, broken cages,
///   extraction helicopter/victory phase, mission stats, or fail overlay change.
/// - Broadcasts 30 Hz [`NetMsg::WorldActors`] for up to 48 nearest interactive
///   actors (cages, captives, Satan/General, doors, elevators, vehicles, bosses,
///   and extraction helicopter).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_host_world_broadcast(
    time: Res<Time>,
    mut net: ResMut<NetSession>,
    (extraction, fail, stats): (
        Option<Res<ExtractionState>>,
        Res<MissionFail>,
        Option<Res<MissionStats>>,
    ),
    cam_q: Query<&Transform, With<ParallaxCamera>>,
    (cages, rescues, checkpoints, pure_evils): (
        Query<(&Cage, &Transform, Option<&Sprite>, Option<&Visibility>)>,
        Query<(&Rescue, &Transform, Option<&Sprite>, Option<&Visibility>)>,
        Query<&Checkpoint>,
        Query<(&PureEvil, &Transform, Option<&Sprite>, Option<&Visibility>)>,
    ),
    (doors, elevators, vehicles, bosses, helis): (
        Query<(&Transform, Option<&Sprite>, Option<&Visibility>), With<Door>>,
        Query<(&Transform, Option<&Sprite>, Option<&Visibility>), ElevatorFilter>,
        Query<(&Transform, Option<&Sprite>, Option<&Visibility>), VehicleFilter>,
        Query<(&Transform, Option<&Sprite>, Option<&Visibility>), BossFilter>,
        Query<(&Transform, Option<&Sprite>, Option<&Visibility>), With<Helicopter>>,
    ),
) {
    if !net.is_host() {
        return;
    }
    let has_clients = net
        .peer
        .as_ref()
        .is_some_and(|p| !p.connected_peers().is_empty());
    if !has_clients {
        return;
    }
    let now = net.clock;

    // 1. Reliable `LevelFlowState` on change.
    let mut cp_mask = 0u32;
    for (idx, cp) in checkpoints.iter().enumerate().take(32) {
        if cp.activated {
            cp_mask |= 1 << idx;
        }
    }
    let mut cage_mask = 0u32;
    for (idx, (cage, ..)) in cages.iter().enumerate().take(32) {
        if cage.broken {
            cage_mask |= 1 << idx;
        }
    }
    let flow = LevelFlowState {
        extraction_phase: extraction
            .as_deref()
            .map_or(0, |e| encode_extraction_phase(e.phase)),
        extraction_timer: extraction.as_deref().map_or(0.0, |e| e.timer),
        extraction_flights: extraction
            .as_deref()
            .map_or(0, |e| e.flights.min(u16::MAX as u32) as u16),
        extraction_order: extraction
            .as_deref()
            .and_then(|e| e.order.map(|o| o.pickup)),
        extraction_order_fake: extraction
            .as_deref()
            .and_then(|e| e.order)
            .is_some_and(|o| o.fake),
        mission_fail_active: fail.active,
        stats_elapsed: stats.as_deref().map_or(0.0, |s| s.elapsed),
        stats_kills: stats.as_deref().map_or(0, |s| s.kills),
        stats_rescues: stats.as_deref().map_or(0, |s| s.rescues),
        stats_satan_killed: stats.as_deref().is_some_and(|s| s.satan_killed),
        ready_players: extraction
            .as_deref()
            .map_or([false; 4], |e| e.ready_players),
        activated_checkpoints: cp_mask,
        broken_cages: cage_mask,
    };
    let flow_changed = match net.last_level_flow.as_ref() {
        None => true,
        Some(prev) => {
            prev.extraction_phase != flow.extraction_phase
                || prev.extraction_flights != flow.extraction_flights
                || prev.extraction_order != flow.extraction_order
                || prev.mission_fail_active != flow.mission_fail_active
                || prev.stats_kills != flow.stats_kills
                || prev.stats_rescues != flow.stats_rescues
                || prev.stats_satan_killed != flow.stats_satan_killed
                || prev.ready_players != flow.ready_players
                || prev.activated_checkpoints != flow.activated_checkpoints
                || prev.broken_cages != flow.broken_cages
        }
    };
    if flow_changed {
        net.last_level_flow = Some(flow.clone());
        let bytes = NetMsg::LevelFlow(flow).encode();
        if let Some(ref mut peer) = net.peer {
            peer.broadcast_reliable(&bytes, false, now);
        }
    }

    // 2. Unreliable 30 Hz `WorldActors` (up to 48 nearest interactive actors).
    net.actors_accum += time.delta_secs().clamp(0.0, 0.05);
    if net.actors_accum < ACTORS_INTERVAL {
        return;
    }
    net.actors_accum = 0.0;

    let cam_pos = cam_q
        .single()
        .map(|tf| tf.translation.truncate())
        .unwrap_or(Vec2::ZERO);

    let mut candidates: Vec<(f32, ActorSnapshot)> = Vec::new();
    for (idx, (_, tf, sp, vis)) in rescues.iter().enumerate() {
        push_actor(&mut candidates, cam_pos, ACTOR_RESCUE, idx, tf, sp, vis);
    }
    for (idx, (_, tf, sp, vis)) in cages.iter().enumerate() {
        push_actor(&mut candidates, cam_pos, ACTOR_CAGE, idx, tf, sp, vis);
    }
    for (idx, (_, tf, sp, vis)) in pure_evils.iter().enumerate() {
        push_actor(&mut candidates, cam_pos, ACTOR_PURE_EVIL, idx, tf, sp, vis);
    }
    for (idx, (tf, sp, vis)) in doors.iter().enumerate() {
        push_actor(&mut candidates, cam_pos, ACTOR_DOOR, idx, tf, sp, vis);
    }
    for (idx, (tf, sp, vis)) in elevators.iter().enumerate() {
        push_actor(&mut candidates, cam_pos, ACTOR_ELEVATOR, idx, tf, sp, vis);
    }
    for (idx, (tf, sp, vis)) in vehicles.iter().enumerate() {
        push_actor(&mut candidates, cam_pos, ACTOR_VEHICLE, idx, tf, sp, vis);
    }
    for (idx, (tf, sp, vis)) in bosses.iter().enumerate() {
        push_actor(&mut candidates, cam_pos, ACTOR_BOSS, idx, tf, sp, vis);
    }
    for (idx, (tf, sp, vis)) in helis.iter().enumerate() {
        // Always prioritize extraction helicopters at distance 0 so they never drop!
        candidates.push((
            0.0,
            ActorSnapshot {
                family: ACTOR_HELI,
                index: idx as u16,
                pos: tf.translation.truncate(),
                rot_mrad: quat_to_mrad(tf.rotation),
                flip_x: sp.is_some_and(|s| s.flip_x),
                visible: !matches!(vis, Some(Visibility::Hidden)),
            },
        ));
    }

    if candidates.is_empty() {
        return;
    }
    if candidates.len() > 48 {
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        candidates.truncate(48);
    }
    let actors: Vec<ActorSnapshot> = candidates.into_iter().map(|(_, a)| a).collect();
    let bytes = NetMsg::WorldActors(actors).encode();
    if let Some(ref mut peer) = net.peer {
        peer.broadcast_unreliable(&bytes, false);
    }
}

fn apply_actor_transform(
    snap: &ActorSnapshot,
    tf: &mut Transform,
    sp: Option<&mut Sprite>,
    vis: Option<&mut Visibility>,
    alpha: f32,
) {
    let dist = tf.translation.truncate().distance(snap.pos);
    if dist > 160.0 {
        tf.translation.x = snap.pos.x;
        tf.translation.y = snap.pos.y;
    } else {
        tf.translation.x = tf.translation.x.lerp(snap.pos.x, alpha);
        tf.translation.y = tf.translation.y.lerp(snap.pos.y, alpha);
    }
    tf.rotation = Quat::from_rotation_z(snap.rot_mrad as f32 / 1000.0);
    if let Some(s) = sp {
        s.flip_x = snap.flip_x;
    }
    if let Some(v) = vis {
        *v = if snap.visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Runs on remote Clients during `GameScreen::Playing`:
/// applies Host [`LevelFlowState`] (checkpoints, broken cages, extraction
/// helicopter spawn, victory/fail state) and smooth [`ActorSnapshot`] transforms
/// for cages, captives, Satan/General, doors, elevators, vehicles, bosses, and
/// extraction helicopters.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_client_apply_world(
    mut commands: Commands,
    time: Res<Time>,
    mut net: ResMut<NetSession>,
    (mut extraction, mut fail, mut stats, heli_sprites, grid): (
        Option<ResMut<ExtractionState>>,
        ResMut<MissionFail>,
        Option<ResMut<MissionStats>>,
        Option<Res<ExtractionSprites>>,
        Option<Res<TerrainGrid>>,
    ),
    mut checkpoints: Query<&mut Checkpoint>,
    mut set: ParamSet<(
        Query<(
            &mut Cage,
            &mut Transform,
            Option<&mut Sprite>,
            Option<&mut Visibility>,
        )>,
        Query<(
            &mut Rescue,
            &mut Transform,
            Option<&mut Sprite>,
            Option<&mut Visibility>,
        )>,
        Query<(
            &mut PureEvil,
            &mut Transform,
            Option<&mut Sprite>,
            Option<&mut Visibility>,
        )>,
        Query<(&mut Transform, Option<&mut Sprite>, Option<&mut Visibility>), With<Door>>,
        Query<(&mut Transform, Option<&mut Sprite>, Option<&mut Visibility>), ElevatorFilter>,
        Query<(&mut Transform, Option<&mut Sprite>, Option<&mut Visibility>), VehicleFilter>,
        Query<(&mut Transform, Option<&mut Sprite>, Option<&mut Visibility>), BossFilter>,
        Query<
            (
                &mut Helicopter,
                &mut Transform,
                Option<&mut Sprite>,
                Option<&mut Visibility>,
            ),
            (),
        >,
    )>,
) {
    if !net.is_client() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let alpha = 1.0 - (-20.0 * dt).exp();

    // 1. Apply reliable `LevelFlowState` updates.
    if let Some(flow) = net.pending_level_flow.take() {
        for (idx, mut cp) in checkpoints.iter_mut().enumerate().take(32) {
            if (flow.activated_checkpoints & (1 << idx)) != 0 {
                cp.activated = true;
            }
        }
        let mut bubbles_to_hide: Vec<Entity> = Vec::new();
        for (idx, (mut cage, _, _, mut vis)) in set.p0().iter_mut().enumerate().take(32) {
            if (flow.broken_cages & (1 << idx)) != 0 && !cage.broken {
                cage.broken = true;
                if let Some(v) = vis.as_deref_mut() {
                    *v = Visibility::Hidden;
                }
                if let Some(b) = cage.bubble {
                    bubbles_to_hide.push(b);
                }
            }
        }
        for b in bubbles_to_hide {
            commands.entity(b).try_despawn();
        }
        if let Some(st) = stats.as_deref_mut() {
            st.elapsed = flow.stats_elapsed;
            st.kills = flow.stats_kills;
            st.rescues = flow.stats_rescues;
            st.satan_killed = flow.stats_satan_killed;
        }
        if flow.mission_fail_active && !fail.active {
            fail.active = true;
            fail.timer = 0.0;
        }
        if let Some(ex) = extraction.as_deref_mut() {
            let new_phase = decode_extraction_phase(flow.extraction_phase);
            ex.phase = new_phase;
            if ex.is_over() {
                ex.timer = ex.timer.max(flow.extraction_timer);
            }
            ex.ready_players = flow.ready_players;
            let host_flights = flow.extraction_flights as u32;
            if let Some(pickup) = flow.extraction_order
                && host_flights > ex.flights
            {
                let is_first = ex.flights == 0;
                ex.flights = host_flights;
                if let (Some(sp), Some(g)) = (heli_sprites.as_deref(), grid.as_deref()) {
                    spawn_helicopter(
                        &mut commands,
                        sp,
                        g,
                        HeliOrder {
                            pickup,
                            delay: 0.0,
                            fake: flow.extraction_order_fake,
                        },
                        is_first,
                    );
                }
            }
        }
    }

    // 2. Apply latest `WorldActors` transforms, facing, and visibility.
    if net.latest_actors.is_empty() {
        return;
    }
    let actors = &net.latest_actors;

    for (idx, (_, mut tf, sp, vis)) in set.p1().iter_mut().enumerate() {
        if let Some(a) = actors
            .iter()
            .find(|a| a.family == ACTOR_RESCUE && a.index as usize == idx)
        {
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
        }
    }
    for (idx, (_, mut tf, sp, vis)) in set.p0().iter_mut().enumerate() {
        if let Some(a) = actors
            .iter()
            .find(|a| a.family == ACTOR_CAGE && a.index as usize == idx)
        {
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
        }
    }
    for (idx, (mut pe, mut tf, sp, vis)) in set.p2().iter_mut().enumerate() {
        if let Some(a) = actors
            .iter()
            .find(|a| a.family == ACTOR_PURE_EVIL && a.index as usize == idx)
        {
            pe.alive = a.visible;
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
        }
    }
    for (idx, (mut tf, sp, vis)) in set.p3().iter_mut().enumerate() {
        if let Some(a) = actors
            .iter()
            .find(|a| a.family == ACTOR_DOOR && a.index as usize == idx)
        {
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
        }
    }
    for (idx, (mut tf, sp, vis)) in set.p4().iter_mut().enumerate() {
        if let Some(a) = actors
            .iter()
            .find(|a| a.family == ACTOR_ELEVATOR && a.index as usize == idx)
        {
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
        }
    }
    for (idx, (mut tf, sp, vis)) in set.p5().iter_mut().enumerate() {
        if let Some(a) = actors
            .iter()
            .find(|a| a.family == ACTOR_VEHICLE && a.index as usize == idx)
        {
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
        }
    }
    for (idx, (mut tf, sp, vis)) in set.p6().iter_mut().enumerate() {
        if let Some(a) = actors
            .iter()
            .find(|a| a.family == ACTOR_BOSS && a.index as usize == idx)
        {
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
        }
    }
    // Spawn missing extraction helicopters dynamically when Host reports `ACTOR_HELI`.
    let heli_count = set.p7().iter().count();
    let host_helis: Vec<&ActorSnapshot> =
        actors.iter().filter(|a| a.family == ACTOR_HELI).collect();
    if host_helis.len() > heli_count
        && let (Some(sp), Some(g)) = (heli_sprites.as_deref(), grid.as_deref())
    {
        for a in host_helis.iter().skip(heli_count) {
            spawn_helicopter(
                &mut commands,
                sp,
                g,
                HeliOrder {
                    pickup: a.pos,
                    delay: 0.0,
                    fake: false,
                },
                heli_count == 0,
            );
        }
    }
    for (idx, (mut heli, mut tf, sp, vis)) in set.p7().iter_mut().enumerate() {
        if let Some(a) = actors
            .iter()
            .find(|a| a.family == ACTOR_HELI && a.index as usize == idx)
        {
            heli.ladder = 1.0;
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
        }
    }
}
