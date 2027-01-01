//! World-object, boss, vehicle, checkpoint, cage, intro, extraction, and
//! cross-screen transition replication between Host and Clients using stable
//! deterministic [`NetId`]s (`NetworkObject.NID` parity).

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::ammo_box::{AmmoBox, SupplyDrop};
use crate::assets::{HudSprites, L1TerrainSprites};
use crate::bone_worm::BoneWorm;
use crate::boss_cutscene::BossCard;
use crate::bosses::{
    AlienGiantBossSandworm, AlienGiantSandWorm, AlienHeartBoss, AlienSandwormBoss, BossTankBoss,
    BroodWorm, DolfBoss, Elevator, GiantElevator, MammothTankBoss, MookMech, RailBoss,
    WallOfGunsTurret,
};
use crate::cutscene::{CutsceneOverlay, CutsceneQueue, CutsceneState};
use crate::doodads::{
    Cage, Checkpoint, DoodadSprites, PropaneRocket, PureEvil, Rescue, Z_DOODAD, Z_ENEMY,
    spawn_parachuted_cage, spawn_satan,
};
use crate::doors::Door;
use crate::enemies::{BossHpBarFill, BossHpBarRoot, Terrorcopter};
use crate::enter_portal::EnterPortal;
use crate::exit_portal::{ExitPortal, spawn_exit_portal};
use crate::extraction::{ExtractionPhase, ExtractionSprites, ExtractionState, HeliOrder, Z_HELI};
use crate::final_bosses::FinalBoss;
use crate::flow::MissionFail;
use crate::health_bar::HealthBar;
use crate::helicopter::{Helicopter, spawn_helicopter};
use crate::intro::IntroHeli;
use crate::level::{BiomeTheme, CampaignKind, CampaignState, LevelData, RestartPoint};
use crate::menu::{GameScreen, MissionStats};
use crate::parallax::ParallaxCamera;
use crate::terrain::{
    FallingBlock, OneWayPlatforms, RollingBarrel, TerrainDirty, TerrainGrid, Z_UNIQUE_STEP,
    loose_sprite,
};
use crate::vehicles::artillery::MookArtilleryTruck;
use crate::vehicles::blimp::Blimp;
use crate::vehicles::drill_carrier::DrillCarrier;
use crate::vehicles::dump_truck::MookDumpTruck;
use crate::vehicles::gun_placement::MookGunplacement;
use crate::vehicles::hero_truck::{HeroTruck, truck_platforms_from_transform};
use crate::vehicles::motorbike::MotorBike;
use crate::vehicles::tanks::MookTank;
use crate::vehicles::trucks::{MookTruck, spawn_truck};
use crate::versus::VersusState;
use crate::vfx::Z_VFX;

use super::protocol::{
    ACTOR_AMMO_BOX, ACTOR_BOSS, ACTOR_BROOD_WORM, ACTOR_CAGE, ACTOR_DOOR, ACTOR_ELEVATOR,
    ACTOR_ENTER_PORTAL, ACTOR_EXIT_PORTAL, ACTOR_FALLING_BLOCK, ACTOR_HELI, ACTOR_HERO_TRUCK,
    ACTOR_INTRO_HELI, ACTOR_KOPTER, ACTOR_PROPANE_ROCKET, ACTOR_PURE_EVIL, ACTOR_RESCUE,
    ACTOR_ROLLING_BARREL, ACTOR_TANK, ACTOR_VEHICLE, ActorSnapshot, LevelFlowState,
    MAX_WORLD_ACTORS, NetMsg, SpriteFrame,
};
use super::sync::{
    build_scene_msg, encode_campaign_kind, encode_screen, encode_versus_kind, quat_to_mrad,
};
use super::{NetId, NetSession};

/// Marker for lightweight Client-side visual sprites replicating mid-level
/// dynamic Host actors (`AmmoBox`, `FallingBlock`, `RollingBarrel`).
#[derive(Component, Debug, Clone, Copy)]
pub struct NetClientDynamicActor;

const ACTORS_INTERVAL: f32 = 1.0 / 30.0;
const DYNAMIC_ID_OFFSET: u32 = 0x0008_0000;

#[allow(clippy::type_complexity)]
type VehicleFilter = Or<(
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
    With<BoneWorm>,
    With<WallOfGunsTurret>,
    With<FinalBoss>,
)>;

type ElevatorFilter = Or<(With<Elevator>, With<GiantElevator>)>;
type IntroActorFilter = Or<(With<HeroTruck>, With<IntroHeli>, With<EnterPortal>)>;
type WorldActorFilter = Or<(
    With<Door>,
    With<Elevator>,
    With<GiantElevator>,
    VehicleFilter,
    BossFilter,
)>;

/// Deterministic base offset per actor family so identical level-spawned actors
/// receive the EXACT same [`NetId`] on both Host and Client when sorted by
/// initial `(x, y)` coordinates right after `restart_level`.
fn family_base_id(family: u8) -> u32 {
    0x4000_0000 + (family as u32) * 0x0010_0000
}

fn alloc_dynamic_actor_id(net: &mut NetSession, family: u8) -> u32 {
    family_base_id(family) + DYNAMIC_ID_OFFSET + (net.alloc_net_id().0 & 0x0007_FFFF)
}

fn is_dynamic_actor_id(family: u8, id: u32) -> bool {
    let dyn_base = family_base_id(family) + DYNAMIC_ID_OFFSET;
    id >= dyn_base && id < family_base_id(family + 1)
}

fn bind_sorted_net_ids(
    commands: &mut Commands,
    family: u8,
    mut items: Vec<(Entity, Vec2)>,
) -> Vec<u32> {
    items.sort_by(|a, b| {
        let ax = a.1.x.round() as i32;
        let bx = b.1.x.round() as i32;
        let ay = a.1.y.round() as i32;
        let by = b.1.y.round() as i32;
        ax.cmp(&bx).then_with(|| ay.cmp(&by))
    });
    let base = family_base_id(family);
    let mut ids = Vec::with_capacity(items.len());
    for (idx, (e, _)) in items.into_iter().enumerate() {
        let id = base + idx as u32 + 1;
        commands.entity(e).insert(NetId(id));
        ids.push(id);
    }
    ids
}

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
///
/// Matches original Broforce `PauseController.TogglePause`: Host pausing does
/// NOT kick Clients to `MainMenu` and resuming does NOT restart the level.
#[allow(clippy::too_many_arguments)]
pub fn net_host_scene_sync(
    screen: Res<GameScreen>,
    campaign: Res<CampaignState>,
    campaign_kind: Res<CampaignKind>,
    versus: Res<VersusState>,
    fail: Res<MissionFail>,
    restart_point: Option<Res<RestartPoint>>,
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

    // Treat Host `Paused` identically to `Playing` in scene signature so pausing
    // never ejects Clients or wipes their level on resume.
    let effective_screen = if *screen == GameScreen::Paused {
        GameScreen::Playing
    } else {
        *screen
    };
    let level_idx = if versus.is_active() {
        versus.arena_index
    } else {
        campaign.index
    };
    let sig = (
        encode_screen(effective_screen),
        encode_campaign_kind(*campaign_kind),
        encode_versus_kind(versus.kind),
        level_idx,
        fail.restart_gen,
    );
    if net.last_scene_sig != Some(sig) {
        net.last_scene_sig = Some(sig);
        net.last_level_flow = None;
        net.last_boss_bar_sig = None;
        net.last_cutscene_sig = None;
        net.active_scene_gen = net.active_scene_gen.wrapping_add(1).max(1);
        let scene_gen = net.active_scene_gen;
        let rp = restart_point
            .as_deref()
            .and_then(|r| r.0)
            .map(|(c, r)| (c.max(0) as u16, r.max(0) as u16));
        net.current_restart_point = rp;
        // Reset per-slot input seqs & force initial RLE terrain sync for the new scene.
        net.remote_input_seqs = [0; 4];
        net.host_mook_ids.clear();
        net.host_actor_ids.clear();
        net.host_despawned_actor_ids.clear();
        net.rolled_shadow.clear();
        net.host_actors_bound_gen = 0;
        if effective_screen == GameScreen::Playing {
            net.host_needs_initial_rle = true;
            if let Some(g) = grid.as_deref() {
                net.terrain_dims = (g.width, g.height);
                net.terrain_shadow.clear();
                for row in &g.cells {
                    net.terrain_shadow.extend_from_slice(row);
                }
            }
        }
        // For Versus rounds, transmit active `versus.participants` so eliminated players
        // in 3-4P BroDown tie-breakers aren't spawned as frozen ghosts on Clients.
        let joined_mask = if versus.is_active() && effective_screen == GameScreen::Playing {
            let mut m = 0u8;
            for (i, &p) in versus.participants.iter().enumerate() {
                if p {
                    m |= 1 << i;
                }
            }
            m.max(1)
        } else {
            net.joined_mask()
        };
        if effective_screen == GameScreen::HeroSelect {
            net.last_hero_select_sig = None;
        }
        let seed = net.current_level_seed;
        if has_clients && let Some(ref mut peer) = net.peer {
            let sid = peer.bump_session_id();
            let msg = build_scene_msg(
                sid,
                scene_gen,
                effective_screen,
                *campaign_kind,
                &campaign,
                &versus,
                fail.restart_gen,
                joined_mask,
                seed,
                rp,
            );
            peer.broadcast_reliable(&NetMsg::SceneStart(msg).encode(), true, now);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_actor(
    out: &mut Vec<(f32, ActorSnapshot)>,
    live_ids: &mut HashSet<u32>,
    cam_pos: Vec2,
    family: u8,
    net_id: u32,
    tf: &Transform,
    sp: Option<&Sprite>,
    vis: Option<&Visibility>,
    extra: u8,
    ladder_px: i8,
    force_priority: bool,
) {
    live_ids.insert(net_id);
    let pos = tf.translation.truncate();
    let dist = if force_priority {
        0.0
    } else {
        pos.distance_squared(cam_pos)
    };
    // Only encode `SpriteFrame` when the rect fits in `u8` cell dimensions and is
    // grid-aligned (`min = (col*w, row*h)`); packed-atlas / >255 px boss sprites
    // (`AlienQueen` 512x148, `MegaSatan`, `Sandworm`, `AlienHeart`, `RailBoss`) leave
    // `frame = 0x0` so Clients preserve their exact spawned atlas UVs.
    let frame = sp
        .and_then(|s| s.rect)
        .filter(|rect| {
            let w = rect.width();
            let h = rect.height();
            if !(1.0..=255.0).contains(&w) || !(1.0..=255.0).contains(&h) {
                return false;
            }
            let col_err = (rect.min.x - (rect.min.x / w).round() * w).abs();
            let row_err = (rect.min.y - (rect.min.y / h).round() * h).abs();
            col_err < 0.5 && row_err < 0.5
        })
        .and_then(|_| sp.map(|s| SpriteFrame::from_sprite(s, 0.0, 0.0)))
        .unwrap_or_default();
    out.push((
        dist,
        ActorSnapshot {
            family,
            net_id,
            pos,
            rot_mrad: quat_to_mrad(tf.rotation),
            flip_x: sp.is_some_and(|s| s.flip_x),
            visible: !matches!(vis, Some(Visibility::Hidden)),
            frame,
            extra,
            ladder_px,
        },
    ));
}

/// Runs on Host during `GameScreen::Playing`:
/// - Binds deterministic [`NetId`]s to all world actors once per scene.
/// - Broadcasts reliable [`LevelFlowState`] whenever checkpoints, broken cages,
///   extraction helicopter/victory phase, mission stats, or fail overlay change.
/// - Broadcasts 30 Hz [`NetMsg::WorldActors`] (with monotonic `seq`) for up to
///   36 nearest interactive actors (cages, captives, Satan/General, doors,
///   elevators, vehicles, bosses, hero truck, intro heli, enter portal, and
///   extraction helicopter).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_host_world_broadcast(
    mut commands: Commands,
    time_real: Res<Time<Real>>,
    mut net: ResMut<NetSession>,
    (extraction, fail, stats): (
        Option<Res<ExtractionState>>,
        Res<MissionFail>,
        Option<Res<MissionStats>>,
    ),
    cam_q: Query<&Transform, With<ParallaxCamera>>,
    (cages, rescues, checkpoints, pure_evils): (
        Query<(
            Entity,
            Option<&NetId>,
            &Cage,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &Rescue,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
        Query<(Entity, &Checkpoint, &Transform)>,
        Query<(
            Entity,
            Option<&NetId>,
            &PureEvil,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
    ),
    (doors, elevators, vehicles, bosses, helis): (
        Query<
            (
                Entity,
                Option<&NetId>,
                &Transform,
                Option<&Sprite>,
                Option<&Visibility>,
            ),
            With<Door>,
        >,
        Query<
            (
                Entity,
                Option<&NetId>,
                &Transform,
                Option<&Sprite>,
                Option<&Visibility>,
            ),
            ElevatorFilter,
        >,
        Query<
            (
                Entity,
                Option<&NetId>,
                Option<&MookTruck>,
                &Transform,
                Option<&Sprite>,
                Option<&Visibility>,
            ),
            VehicleFilter,
        >,
        Query<
            (
                Entity,
                Option<&NetId>,
                &Transform,
                Option<&Sprite>,
                Option<&Visibility>,
            ),
            BossFilter,
        >,
        Query<(
            Entity,
            Option<&NetId>,
            &Helicopter,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
    ),
    (hero_trucks, intro_helis, enter_portals): (
        Query<
            (
                Entity,
                Option<&NetId>,
                &Transform,
                Option<&Sprite>,
                Option<&Visibility>,
            ),
            With<HeroTruck>,
        >,
        Query<
            (
                Entity,
                Option<&NetId>,
                &Transform,
                Option<&Sprite>,
                Option<&Visibility>,
            ),
            With<IntroHeli>,
        >,
        Query<
            (
                Entity,
                Option<&NetId>,
                &Transform,
                Option<&Sprite>,
                Option<&Visibility>,
            ),
            With<EnterPortal>,
        >,
    ),
    (
        tanks,
        brood_worms,
        kopters,
        exit_portals,
        ammo_boxes,
        falling_blocks,
        rolling_barrels,
        propane_rockets,
    ): (
        Query<(
            Entity,
            Option<&NetId>,
            &MookTank,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &BroodWorm,
            &Transform,
            Option<&Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &Terrorcopter,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &ExitPortal,
            &Transform,
            Option<&Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &AmmoBox,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &FallingBlock,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &RollingBarrel,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &PropaneRocket,
            &Transform,
            Option<&Sprite>,
            Option<&Visibility>,
        )>,
    ),
) {
    if !net.is_host() {
        return;
    }
    let scene_gen = net.active_scene_gen.max(1);

    // 0. Deterministically bind `NetId`s to all level-spawned world actors once per scene
    // and immediately seed `host_actor_ids` so actors destroyed before the first Client
    // connects are still recorded in `host_despawned_actor_ids` for late-joiners!
    if net.host_actors_bound_gen != scene_gen {
        net.host_actor_ids.clear();
        net.host_despawned_actor_ids.clear();
        let mut bound_ids = Vec::new();
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_RESCUE,
            rescues
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_CAGE,
            cages
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_PURE_EVIL,
            pure_evils
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_DOOR,
            doors
                .iter()
                .map(|(e, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_ELEVATOR,
            elevators
                .iter()
                .map(|(e, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_VEHICLE,
            vehicles
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_TANK,
            tanks
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_BOSS,
            bosses
                .iter()
                .map(|(e, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_BROOD_WORM,
            brood_worms
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_KOPTER,
            kopters
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_EXIT_PORTAL,
            exit_portals
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_HERO_TRUCK,
            hero_trucks
                .iter()
                .map(|(e, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_INTRO_HELI,
            intro_helis
                .iter()
                .map(|(e, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        bound_ids.extend(bind_sorted_net_ids(
            &mut commands,
            ACTOR_ENTER_PORTAL,
            enter_portals
                .iter()
                .map(|(e, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        ));
        net.host_actor_ids.extend(bound_ids);
        net.host_actors_bound_gen = scene_gen;
        return;
    }

    let has_clients = net
        .peer
        .as_ref()
        .is_some_and(|p| !p.connected_peers().is_empty());
    let now = net.clock;

    // Track live vs despawned world actors every tick even while `connected_peers()` is
    // empty, AND dynamically allocate monotonic `NetId`s for mid-level spawned actors
    // (`AmmoBox`, `FallingBlock`, `RollingBarrel`, `ExitPortal`, `PureEvil`, `Cage`, `MookTruck`, `Helicopter`).
    {
        let mut live_now: HashSet<u32> = HashSet::new();
        for (e, nid, ..) in &rescues {
            let id = match nid {
                Some(&NetId(id)) => id,
                None => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_RESCUE);
                    commands.entity(e).insert(NetId(id));
                    id
                }
            };
            live_now.insert(id);
        }
        for (e, nid, ..) in &cages {
            let id = match nid {
                Some(&NetId(id)) => id,
                None => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_CAGE);
                    commands.entity(e).insert(NetId(id));
                    id
                }
            };
            live_now.insert(id);
        }
        for (e, nid, ..) in &pure_evils {
            let id = match nid {
                Some(&NetId(id)) => id,
                None => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_PURE_EVIL);
                    commands.entity(e).insert(NetId(id));
                    id
                }
            };
            live_now.insert(id);
        }
        for (_, nid, ..) in &doors {
            if let Some(&NetId(id)) = nid {
                live_now.insert(id);
            }
        }
        for (_, nid, ..) in &elevators {
            if let Some(&NetId(id)) = nid {
                live_now.insert(id);
            }
        }
        for (e, nid, truck, ..) in &vehicles {
            let id = match nid {
                Some(&NetId(id)) => id,
                None if truck.is_some() => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_VEHICLE);
                    commands.entity(e).insert(NetId(id));
                    id
                }
                None => continue,
            };
            live_now.insert(id);
        }
        for (_, nid, ..) in &tanks {
            if let Some(&NetId(id)) = nid {
                live_now.insert(id);
            }
        }
        for (_, nid, ..) in &bosses {
            if let Some(&NetId(id)) = nid {
                live_now.insert(id);
            }
        }
        for (_, nid, ..) in &brood_worms {
            if let Some(&NetId(id)) = nid {
                live_now.insert(id);
            }
        }
        for (_, nid, ..) in &kopters {
            if let Some(&NetId(id)) = nid {
                live_now.insert(id);
            }
        }
        for (_, nid, ..) in &hero_trucks {
            if let Some(&NetId(id)) = nid {
                live_now.insert(id);
            }
        }
        for (_, nid, ..) in &intro_helis {
            if let Some(&NetId(id)) = nid {
                live_now.insert(id);
            }
        }
        for (_, nid, ..) in &enter_portals {
            if let Some(&NetId(id)) = nid {
                live_now.insert(id);
            }
        }
        for (e, nid, ..) in &exit_portals {
            let id = match nid {
                Some(&NetId(id)) => id,
                None => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_EXIT_PORTAL);
                    commands.entity(e).insert(NetId(id));
                    id
                }
            };
            live_now.insert(id);
        }
        for (e, nid, ..) in &ammo_boxes {
            let id = match nid {
                Some(&NetId(id)) => id,
                None => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_AMMO_BOX);
                    commands.entity(e).insert(NetId(id));
                    id
                }
            };
            live_now.insert(id);
        }
        for (e, nid, ..) in &falling_blocks {
            let id = match nid {
                Some(&NetId(id)) => id,
                None => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_FALLING_BLOCK);
                    commands.entity(e).insert(NetId(id));
                    id
                }
            };
            live_now.insert(id);
        }
        for (e, nid, ..) in &rolling_barrels {
            let id = match nid {
                Some(&NetId(id)) => id,
                None => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_ROLLING_BARREL);
                    commands.entity(e).insert(NetId(id));
                    id
                }
            };
            live_now.insert(id);
        }
        for (e, nid, ..) in &propane_rockets {
            let id = match nid {
                Some(&NetId(id)) => id,
                None => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_PROPANE_ROCKET);
                    commands.entity(e).insert(NetId(id));
                    id
                }
            };
            live_now.insert(id);
        }
        for (e, nid, ..) in &helis {
            let id = match nid {
                Some(&NetId(id)) => id,
                None => {
                    let id = alloc_dynamic_actor_id(&mut net, ACTOR_HELI);
                    commands.entity(e).insert(NetId(id));
                    id
                }
            };
            live_now.insert(id);
        }
        let despawned_actors: Vec<u32> =
            net.host_actor_ids.difference(&live_now).copied().collect();
        net.host_actor_ids = live_now;
        if !despawned_actors.is_empty() {
            net.host_despawned_actor_ids
                .extend(despawned_actors.iter().copied());
            if has_clients {
                let bytes = NetMsg::EntityDespawn {
                    scene_gen,
                    ids: despawned_actors,
                }
                .encode();
                if let Some(ref mut peer) = net.peer {
                    peer.broadcast_reliable(&bytes, false, now);
                }
            }
        }
    }

    if !has_clients {
        return;
    }

    // 1. Reliable `LevelFlowState` on change (sort checkpoints & cages by X/Y for deterministic bits).
    let mut cp_sorted: Vec<(i32, i32, bool)> = checkpoints
        .iter()
        .map(|(_, cp, tf)| {
            (
                tf.translation.x.round() as i32,
                tf.translation.y.round() as i32,
                cp.activated,
            )
        })
        .collect();
    cp_sorted.sort_by_key(|&(x, y, _)| (x, y));
    let mut cp_mask = 0u32;
    for (idx, &(_, _, active)) in cp_sorted.iter().enumerate().take(32) {
        if active {
            cp_mask |= 1 << idx;
        }
    }
    let mut cage_mask = 0u32;
    let cage_base = family_base_id(ACTOR_CAGE);
    for (_, nid_opt, cage, ..) in &cages {
        if let Some(&NetId(id)) = nid_opt
            && id > cage_base
        {
            let bit = (id - cage_base - 1) as usize;
            if bit < 32 && cage.broken {
                cage_mask |= 1 << bit;
            }
        }
    }

    let last_order = extraction
        .as_deref()
        .and_then(|e| e.order.map(|o| (o.pickup, o.fake)).or(e.last_order));
    let flow = LevelFlowState {
        scene_gen,
        extraction_phase: extraction
            .as_deref()
            .map_or(0, |e| encode_extraction_phase(e.phase)),
        extraction_timer: extraction.as_deref().map_or(0.0, |e| e.timer),
        extraction_flights: extraction
            .as_deref()
            .map_or(0, |e| e.flights.min(u16::MAX as u32) as u16),
        extraction_order: last_order.map(|(p, _)| p),
        extraction_order_fake: last_order.is_some_and(|(_, fake)| fake),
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
            prev.scene_gen != flow.scene_gen
                || prev.extraction_phase != flow.extraction_phase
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

    // 2. Unreliable 30 Hz `WorldActors` (up to 36 nearest interactive actors, <600 B/packet).
    net.actors_accum += time_real.delta_secs().clamp(0.0, 0.05);
    if net.actors_accum < ACTORS_INTERVAL {
        return;
    }
    net.actors_accum = (net.actors_accum - ACTORS_INTERVAL).min(ACTORS_INTERVAL);

    let cam_pos = cam_q
        .single()
        .map(|tf| tf.translation.truncate())
        .unwrap_or(Vec2::ZERO);

    let mut candidates: Vec<(f32, ActorSnapshot)> = Vec::new();
    let mut current_actor_ids: HashSet<u32> = HashSet::new();
    for (_, nid, _, tf, sp, vis) in &rescues {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_RESCUE,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                false,
            );
        }
    }
    for (_, nid, _, tf, sp, vis) in &cages {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_CAGE,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                false,
            );
        }
    }
    for (_, nid, _, tf, sp, vis) in &pure_evils {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_PURE_EVIL,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                false,
            );
        }
    }
    for (_, nid, tf, sp, vis) in &doors {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_DOOR,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                false,
            );
        }
    }
    for (_, nid, tf, sp, vis) in &elevators {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_ELEVATOR,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                false,
            );
        }
    }
    for (_, nid, truck, tf, sp, vis) in &vehicles {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_VEHICLE,
                id,
                tf,
                sp,
                vis,
                u8::from(truck.is_some()),
                0,
                false,
            );
        }
    }
    for (_, nid, tank, tf, sp, vis) in &tanks {
        if let Some(&NetId(id)) = nid {
            let (extra, frame_signed) = tank.net_pack_state();
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_TANK,
                id,
                tf,
                sp,
                vis,
                extra,
                frame_signed,
                false,
            );
        }
    }
    for (_, nid, tf, sp, vis) in &bosses {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_BOSS,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                true,
            );
        }
    }
    for (_, nid, worm, tf, vis) in &brood_worms {
        if let Some(&NetId(id)) = nid {
            let (extra, ruptured) = worm.net_pack_state();
            let pos = tf.translation.truncate();
            current_actor_ids.insert(id);
            candidates.push((
                0.0,
                ActorSnapshot {
                    family: ACTOR_BROOD_WORM,
                    net_id: id,
                    pos,
                    rot_mrad: worm.net_rot_mrad(),
                    flip_x: false,
                    visible: !matches!(vis, Some(Visibility::Hidden)),
                    frame: SpriteFrame::default(),
                    extra,
                    ladder_px: ruptured,
                },
            ));
        }
    }
    for (_, nid, kopter, tf, sp, vis) in &kopters {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_KOPTER,
                id,
                tf,
                sp,
                vis,
                kopter.net_pack_state(),
                0,
                true,
            );
        }
    }
    for (_, nid, portal, tf, vis) in &exit_portals {
        if let Some(&NetId(id)) = nid {
            let (extra, blood_pct) = portal.net_pack_state();
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_EXIT_PORTAL,
                id,
                tf,
                None,
                vis,
                extra,
                blood_pct,
                true,
            );
        }
    }
    for (_, nid, ammo, tf, sp, vis) in &ammo_boxes {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_AMMO_BOX,
                id,
                tf,
                sp,
                vis,
                ammo.drop.pickup_id(),
                0,
                false,
            );
        }
    }
    for (_, nid, fb, tf, sp, vis) in &falling_blocks {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_FALLING_BLOCK,
                id,
                tf,
                sp,
                vis,
                fb.raw,
                fb.variant.min(127) as i8,
                false,
            );
        }
    }
    for (_, nid, rb, tf, sp, vis) in &rolling_barrels {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_ROLLING_BARREL,
                id,
                tf,
                sp,
                vis,
                rb.raw,
                rb.variant.min(127) as i8,
                false,
            );
        }
    }
    for (_, nid, _, tf, sp, vis) in &propane_rockets {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_PROPANE_ROCKET,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                true,
            );
        }
    }
    for (_, nid, tf, sp, vis) in &hero_trucks {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_HERO_TRUCK,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                true,
            );
        }
    }
    for (_, nid, tf, sp, vis) in &intro_helis {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_INTRO_HELI,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                true,
            );
        }
    }
    for (_, nid, tf, sp, vis) in &enter_portals {
        if let Some(&NetId(id)) = nid {
            push_actor(
                &mut candidates,
                &mut current_actor_ids,
                cam_pos,
                ACTOR_ENTER_PORTAL,
                id,
                tf,
                sp,
                vis,
                0,
                0,
                true,
            );
        }
    }
    for (e, nid, heli, tf, sp, vis) in &helis {
        let id = match nid {
            Some(&NetId(id)) => id,
            None => {
                // Monotonic per-heli NetId so a backup chopper never collides with a crashed one.
                let id = family_base_id(ACTOR_HELI) + net.alloc_net_id().0;
                commands.entity(e).insert(NetId(id));
                id
            }
        };
        let extra = heli.net_pack_flags();
        let ladder_px = heli.ladder.round().clamp(-120.0, 120.0) as i8;
        push_actor(
            &mut candidates,
            &mut current_actor_ids,
            cam_pos,
            ACTOR_HELI,
            id,
            tf,
            sp,
            vis,
            extra,
            ladder_px,
            true,
        );
    }

    if candidates.is_empty() {
        return;
    }
    if candidates.len() > MAX_WORLD_ACTORS {
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        candidates.truncate(MAX_WORLD_ACTORS);
    }
    let seq = net.next_actors_seq;
    net.next_actors_seq = net.next_actors_seq.wrapping_add(1).max(1);
    let actors: Vec<ActorSnapshot> = candidates.into_iter().map(|(_, a)| a).collect();
    let bytes = NetMsg::WorldActors {
        scene_gen,
        seq,
        actors,
    }
    .encode();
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
    if dist > 96.0 {
        tf.translation.x = snap.pos.x;
        tf.translation.y = snap.pos.y;
    } else {
        tf.translation.x = tf.translation.x.lerp(snap.pos.x, alpha);
        tf.translation.y = tf.translation.y.lerp(snap.pos.y, alpha);
    }
    tf.rotation = Quat::from_rotation_z(snap.rot_mrad as f32 / 1000.0);
    if let Some(s) = sp {
        s.flip_x = snap.flip_x;
        if snap.frame.w > 0 && snap.frame.h > 0 {
            s.rect = Some(snap.frame.to_rect());
        }
    }
    if let Some(v) = vis {
        *v = if snap.visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Runs on remote Clients during `GameScreen::Playing` (and local `Paused`):
/// binds deterministic [`NetId`]s once per scene, applies Host [`LevelFlowState`]
/// (including `grid.break_cage` collision removal!), despawns destroyed actors,
/// rebuilds `OneWayPlatforms` from replicated `HeroTruck`, and applies smooth
/// `NetId`-keyed [`ActorSnapshot`] transforms & sprite frames.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_client_apply_world(
    mut commands: Commands,
    time_real: Res<Time<Real>>,
    mut net: ResMut<NetSession>,
    (mut extraction, mut fail, mut stats, heli_sprites, mut grid, mut dirty, mut platforms): (
        Option<ResMut<ExtractionState>>,
        ResMut<MissionFail>,
        Option<ResMut<MissionStats>>,
        Option<Res<ExtractionSprites>>,
        Option<ResMut<TerrainGrid>>,
        Option<ResMut<TerrainDirty>>,
        Option<ResMut<OneWayPlatforms>>,
    ),
    mut set: ParamSet<(
        Query<(&mut Checkpoint, &Transform)>,
        Query<(
            Entity,
            Option<&NetId>,
            &mut Cage,
            &mut Transform,
            Option<&mut Sprite>,
            Option<&mut Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &mut Rescue,
            &mut Transform,
            Option<&mut Sprite>,
            Option<&mut Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &mut PureEvil,
            &mut Transform,
            Option<&mut Sprite>,
            Option<&mut Visibility>,
        )>,
        Query<
            (
                Entity,
                Option<&NetId>,
                Option<&Door>,
                Option<&Elevator>,
                Option<&GiantElevator>,
                &mut Transform,
                Option<&mut Sprite>,
                Option<&mut Visibility>,
            ),
            WorldActorFilter,
        >,
        Query<
            (
                Entity,
                Option<&NetId>,
                Option<&HeroTruck>,
                Option<&IntroHeli>,
                Option<&EnterPortal>,
                &mut Transform,
                Option<&mut Sprite>,
                Option<&mut Visibility>,
            ),
            IntroActorFilter,
        >,
        Query<(
            Entity,
            Option<&NetId>,
            &mut Helicopter,
            &mut Transform,
            Option<&mut Sprite>,
            Option<&mut Visibility>,
        )>,
        Query<Entity, BossFilter>,
    )>,
) {
    if !net.is_client() {
        return;
    }
    let scene_gen = net.active_scene_gen.max(1);

    // 0. Bind deterministic `NetId`s once per level load matching Host's exact sort order.
    if net.client_actors_bound_gen != scene_gen {
        bind_sorted_net_ids(
            &mut commands,
            ACTOR_CAGE,
            set.p1()
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        );
        bind_sorted_net_ids(
            &mut commands,
            ACTOR_RESCUE,
            set.p2()
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        );
        bind_sorted_net_ids(
            &mut commands,
            ACTOR_PURE_EVIL,
            set.p3()
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        );
        let boss_entities: std::collections::HashSet<Entity> = set.p7().iter().collect();
        let mut doors_v = Vec::new();
        let mut elevs_v = Vec::new();
        let mut vehs_v = Vec::new();
        let mut bosses_v = Vec::new();
        for (e, _, door, elev, gelev, tf, ..) in set.p4().iter() {
            let pos = tf.translation.truncate();
            if door.is_some() {
                doors_v.push((e, pos));
            } else if elev.is_some() || gelev.is_some() {
                elevs_v.push((e, pos));
            } else if boss_entities.contains(&e) {
                bosses_v.push((e, pos));
            } else {
                vehs_v.push((e, pos));
            }
        }
        bind_sorted_net_ids(&mut commands, ACTOR_DOOR, doors_v);
        bind_sorted_net_ids(&mut commands, ACTOR_ELEVATOR, elevs_v);
        bind_sorted_net_ids(&mut commands, ACTOR_VEHICLE, vehs_v);
        bind_sorted_net_ids(&mut commands, ACTOR_BOSS, bosses_v);

        let mut trucks_v = Vec::new();
        let mut ihelis_v = Vec::new();
        let mut portals_v = Vec::new();
        for (e, _, truck, iheli, portal, tf, ..) in set.p5().iter() {
            let pos = tf.translation.truncate();
            if truck.is_some() {
                trucks_v.push((e, pos));
            } else if iheli.is_some() {
                ihelis_v.push((e, pos));
            } else if portal.is_some() {
                portals_v.push((e, pos));
            }
        }
        bind_sorted_net_ids(&mut commands, ACTOR_HERO_TRUCK, trucks_v);
        bind_sorted_net_ids(&mut commands, ACTOR_INTRO_HELI, ihelis_v);
        bind_sorted_net_ids(&mut commands, ACTOR_ENTER_PORTAL, portals_v);
        net.client_actors_bound_gen = scene_gen;
        return;
    }

    let dt = time_real.delta_secs().clamp(0.0, 0.05);
    let alpha = 1.0 - (-20.0 * dt).exp();

    // 1. Apply reliable `LevelFlowState` updates.
    if let Some(flow) = net.pending_level_flow.take() {
        let mut cp_order: Vec<(i32, i32, usize)> = set
            .p0()
            .iter()
            .enumerate()
            .map(|(raw_idx, (_, tf))| {
                (
                    tf.translation.x.round() as i32,
                    tf.translation.y.round() as i32,
                    raw_idx,
                )
            })
            .collect();
        cp_order.sort_by_key(|&(x, y, _)| (x, y));
        let mut active_raw: Vec<usize> = Vec::new();
        for (bit, &(_, _, raw_idx)) in cp_order.iter().enumerate().take(32) {
            if (flow.activated_checkpoints & (1 << bit)) != 0 {
                active_raw.push(raw_idx);
            }
        }
        for (raw_idx, (mut cp, _)) in set.p0().iter_mut().enumerate() {
            if active_raw.contains(&raw_idx) {
                cp.activated = true;
            }
        }

        let cage_base = family_base_id(ACTOR_CAGE);
        let mut bubbles_to_hide: Vec<Entity> = Vec::new();
        let mut broken_cells: Vec<(i32, i32)> = Vec::new();
        for (_, nid_opt, mut cage, _, _, mut vis) in &mut set.p1() {
            if let Some(&NetId(id)) = nid_opt
                && id > cage_base
            {
                let bit = (id - cage_base - 1) as usize;
                if bit < 32 && (flow.broken_cages & (1 << bit)) != 0 && !cage.broken {
                    cage.broken = true;
                    if let Some(cell) = cage.cell() {
                        broken_cells.push(cell);
                    }
                    if let Some(v) = vis.as_deref_mut() {
                        *v = Visibility::Hidden;
                    }
                    if let Some(b) = cage.bubble {
                        bubbles_to_hide.push(b);
                    }
                }
            }
        }
        for b in bubbles_to_hide {
            commands.entity(b).try_despawn();
        }
        if !broken_cells.is_empty()
            && let Some(g) = grid.as_deref_mut()
        {
            for cell in broken_cells {
                g.break_cage(cell);
            }
            if let Some(d) = dirty.as_deref_mut() {
                d.0 = true;
            }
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
            // Helicopter entities are spawned/despawned strictly by `ACTOR_HELI` NetId below
            // so a backup chopper never double-spawns or swaps identity!
            ex.flights = flow.extraction_flights as u32;
        }
    }

    // 2. Process reliable world-actor `EntityDespawn`s (even when `latest_actors` is empty).
    let mut despawned_set: HashSet<u32> = net.pending_actor_despawns.drain(..).collect();
    despawned_set.extend(net.client_despawned_ids.iter().copied());
    if !despawned_set.is_empty() {
        let mut broken_cells: Vec<(i32, i32)> = Vec::new();
        for (e, nid, cage, ..) in set.p1().iter() {
            if let Some(&NetId(id)) = nid
                && despawned_set.contains(&id)
            {
                if let Some(cell) = cage.cell() {
                    broken_cells.push(cell);
                }
                if let Some(b) = cage.bubble {
                    commands.entity(b).try_despawn();
                }
                commands.entity(e).try_despawn();
            }
        }
        if !broken_cells.is_empty()
            && let Some(g) = grid.as_deref_mut()
        {
            for cell in broken_cells {
                g.break_cage(cell);
            }
            if let Some(d) = dirty.as_deref_mut() {
                d.0 = true;
            }
        }
        for (e, nid, ..) in set.p2().iter() {
            if let Some(&NetId(id)) = nid
                && despawned_set.contains(&id)
            {
                commands.entity(e).try_despawn();
            }
        }
        for (e, nid, ..) in set.p3().iter() {
            if let Some(&NetId(id)) = nid
                && despawned_set.contains(&id)
            {
                commands.entity(e).try_despawn();
            }
        }
        for (e, nid, ..) in set.p4().iter() {
            if let Some(&NetId(id)) = nid
                && despawned_set.contains(&id)
            {
                commands.entity(e).try_despawn();
            }
        }
        for (e, nid, ..) in set.p5().iter() {
            if let Some(&NetId(id)) = nid
                && despawned_set.contains(&id)
            {
                commands.entity(e).try_despawn();
            }
        }
        for (e, nid, ..) in set.p6().iter() {
            if let Some(&NetId(id)) = nid
                && despawned_set.contains(&id)
            {
                commands.entity(e).try_despawn();
            }
        }
    }

    // 3. Apply latest `NetId`-keyed `WorldActors` transforms, sprite frames, and visibility.
    let by_id: HashMap<u32, &ActorSnapshot> = net
        .latest_actors
        .iter()
        .filter(|a| !net.client_despawned_ids.contains(&a.net_id))
        .map(|a| (a.net_id, a))
        .collect();

    if !by_id.is_empty() {
        for (_, nid, mut cage, mut tf, sp, mut vis) in &mut set.p1() {
            if let Some(&NetId(id)) = nid
                && let Some(a) = by_id.get(&id)
            {
                if !cage.broken {
                    apply_actor_transform(
                        a,
                        &mut tf,
                        sp.map(Mut::into_inner),
                        vis.as_deref_mut(),
                        alpha,
                    );
                } else if let Some(v) = vis.as_deref_mut() {
                    *v = Visibility::Hidden;
                }
                if !a.visible && !cage.broken {
                    cage.broken = true;
                    if let Some(cell) = cage.cell()
                        && let Some(g) = grid.as_deref_mut()
                    {
                        g.break_cage(cell);
                        if let Some(d) = dirty.as_deref_mut() {
                            d.0 = true;
                        }
                    }
                }
            }
        }
        for (_, nid, _, mut tf, sp, vis) in &mut set.p2() {
            if let Some(&NetId(id)) = nid
                && let Some(a) = by_id.get(&id)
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
        for (_, nid, mut pe, mut tf, sp, vis) in &mut set.p3() {
            if let Some(&NetId(id)) = nid
                && let Some(a) = by_id.get(&id)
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
        for (_, nid, _, _, _, mut tf, sp, vis) in &mut set.p4() {
            if let Some(&NetId(id)) = nid
                && let Some(a) = by_id.get(&id)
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
    }

    // Replicate intro actors AND rebuild `OneWayPlatforms` from `HeroTruck` so
    // Client-Side Prediction never falls through the truck canopy/cab/tailgate!
    let mut truck_plats = Vec::new();
    for (_, nid, truck, _, _, mut tf, sp, vis) in &mut set.p5() {
        if let Some(&NetId(id)) = nid
            && let Some(a) = by_id.get(&id)
        {
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
        }
        if truck.is_some() {
            truck_plats
                .extend_from_slice(&truck_platforms_from_transform(tf.translation.truncate()));
        }
    }
    if let Some(plats) = platforms.as_deref_mut() {
        plats.0 = truck_plats;
    }

    // Sync extraction helicopters strictly by unique `NetId` (no duplicate spawns,
    // signed `ladder_px`, and rotor/body animation via `net_apply_visual`).
    let mut existing_heli_ids: HashSet<u32> = HashSet::new();
    for (e, nid, mut heli, mut tf, sp, vis) in &mut set.p6() {
        if let Some(&NetId(id)) = nid {
            existing_heli_ids.insert(id);
            if let Some(a) = by_id.get(&id) {
                heli.net_apply_visual(a.ladder_px as f32, a.extra, dt);
                apply_actor_transform(
                    a,
                    &mut tf,
                    sp.map(Mut::into_inner),
                    vis.map(Mut::into_inner),
                    alpha,
                );
            } else if net.client_despawned_ids.contains(&id) {
                commands.entity(e).try_despawn();
            }
        } else {
            commands.entity(e).try_despawn();
        }
    }
    if let (Some(sp), Some(g)) = (heli_sprites.as_deref(), grid.as_deref()) {
        for a in net
            .latest_actors
            .iter()
            .filter(|a| a.family == ACTOR_HELI && !net.client_despawned_ids.contains(&a.net_id))
        {
            if !existing_heli_ids.contains(&a.net_id) {
                let first = existing_heli_ids.is_empty();
                let entity = spawn_helicopter(
                    &mut commands,
                    sp,
                    g,
                    HeliOrder {
                        pickup: a.pos,
                        delay: 0.0,
                        fake: false,
                    },
                    first,
                );
                commands.entity(entity).insert((
                    NetId(a.net_id),
                    Transform::from_translation(a.pos.extend(Z_HELI)),
                ));
                existing_heli_ids.insert(a.net_id);
            }
        }
    }
}

/// Companion Client replication system running right after [`net_client_apply_world`]:
/// - Syncs composite actors (`MookTank` hull/turret/damage for `dress_tanks`,
///   `BroodWorm` articulated neck/head pose for `draw_brood_worms`, and Hell
///   `ExitPortal` vortex/open state for `draw_exit_portal`).
/// - Spawns, tracks, and despawns mid-level dynamic Host actors (`AmmoBox`,
///   `FallingBlock`, `RollingBarrel`, dynamic `PureEvil`/Satan, parachuted `Cage`,
///   reinforcement `MookTruck`, and `ExitPortal`) keyed strictly by `NetId`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_client_apply_dynamic_actors(
    mut commands: Commands,
    time_real: Res<Time<Real>>,
    mut net: ResMut<NetSession>,
    (doodad_sprites, terrain_art, level): (
        Option<Res<DoodadSprites>>,
        Option<Res<L1TerrainSprites>>,
        Option<Res<LevelData>>,
    ),
    mut set: ParamSet<(
        Query<(
            Entity,
            Option<&NetId>,
            &mut MookTank,
            &mut Transform,
            Option<&mut Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &mut BroodWorm,
            &mut Transform,
            Option<&mut Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &mut ExitPortal,
            &mut Transform,
            Option<&mut Visibility>,
        )>,
        Query<(
            Entity,
            Option<&NetId>,
            &mut Terrorcopter,
            &mut Transform,
            Option<&mut Sprite>,
            Option<&mut Visibility>,
        )>,
        Query<
            (Entity, &NetId, &mut Transform, &mut Sprite, &mut Visibility),
            With<NetClientDynamicActor>,
        >,
        Query<&NetId, Or<(With<PureEvil>, With<Cage>, With<MookTruck>)>>,
    )>,
) {
    if !net.is_client() {
        return;
    }
    let scene_gen = net.active_scene_gen.max(1);

    // 0. Bind deterministic `NetId`s for level-spawned `MookTank`, `BroodWorm`, and `ExitPortal`.
    if net.client_dynamic_bound_gen != scene_gen {
        bind_sorted_net_ids(
            &mut commands,
            ACTOR_TANK,
            set.p0()
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        );
        bind_sorted_net_ids(
            &mut commands,
            ACTOR_BROOD_WORM,
            set.p1()
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        );
        bind_sorted_net_ids(
            &mut commands,
            ACTOR_EXIT_PORTAL,
            set.p2()
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        );
        bind_sorted_net_ids(
            &mut commands,
            ACTOR_KOPTER,
            set.p3()
                .iter()
                .map(|(e, _, _, tf, ..)| (e, tf.translation.truncate()))
                .collect(),
        );
        net.client_dynamic_bound_gen = scene_gen;
        return;
    }

    let dt = time_real.delta_secs().clamp(0.0, 0.05);
    let alpha = 1.0 - (-20.0 * dt).exp();
    let by_id: HashMap<u32, &ActorSnapshot> = net
        .latest_actors
        .iter()
        .filter(|a| !net.client_despawned_ids.contains(&a.net_id))
        .map(|a| (a.net_id, a))
        .collect();

    // 1. Update/despawn `MookTank` (hull + turret + hurt state fed to `dress_tanks`).
    for (e, nid, mut tank, mut tf, vis) in &mut set.p0() {
        let Some(&NetId(id)) = nid else {
            continue;
        };
        if net.client_despawned_ids.contains(&id) {
            commands.entity(e).try_despawn();
            continue;
        }
        if let Some(a) = by_id.get(&id) {
            apply_actor_transform(a, &mut tf, None, vis.map(Mut::into_inner), alpha);
            tank.net_apply_state(a.extra, a.ladder_px, tf.translation.truncate());
        }
    }

    // 2. Update/despawn `BroodWorm` (articulated neck/head pose fed to `draw_brood_worms`).
    for (e, nid, mut worm, mut tf, vis) in &mut set.p1() {
        let Some(&NetId(id)) = nid else {
            continue;
        };
        if net.client_despawned_ids.contains(&id) {
            commands.entity(e).try_despawn();
            continue;
        }
        if let Some(a) = by_id.get(&id) {
            apply_actor_transform(a, &mut tf, None, vis.map(Mut::into_inner), alpha);
            worm.net_apply_state(a.pos, a.rot_mrad, a.extra, a.ladder_px, dt);
        }
    }

    // 3. Update/spawn/despawn Hell `ExitPortal` (`dress_portals` + `draw_exit_portal`).
    let mut existing_portals: HashSet<u32> = HashSet::new();
    for (e, nid, mut portal, mut tf, vis) in &mut set.p2() {
        let Some(&NetId(id)) = nid else {
            continue;
        };
        existing_portals.insert(id);
        if net.client_despawned_ids.contains(&id) {
            commands.entity(e).try_despawn();
            continue;
        }
        if let Some(a) = by_id.get(&id) {
            apply_actor_transform(a, &mut tf, None, vis.map(Mut::into_inner), alpha);
            portal.net_apply_state(a.extra, a.ladder_px, dt);
        }
    }
    for a in net
        .latest_actors
        .iter()
        .filter(|a| a.family == ACTOR_EXIT_PORTAL && !net.client_despawned_ids.contains(&a.net_id))
    {
        if !existing_portals.contains(&a.net_id) {
            let e = spawn_exit_portal(&mut commands, a.pos - crate::exit_portal::PLACE);
            commands.entity(e).insert(NetId(a.net_id));
            existing_portals.insert(a.net_id);
        }
    }

    // 3b. Update/despawn `Terrorcopter` (`Mookopter`) miniboss (rotors/wreck synced by `sync_terrorcopter_visuals`).
    for (e, nid, mut kopter, mut tf, sp, vis) in &mut set.p3() {
        let Some(&NetId(id)) = nid else {
            continue;
        };
        if net.client_despawned_ids.contains(&id) {
            commands.entity(e).try_despawn();
            continue;
        }
        if let Some(a) = by_id.get(&id) {
            apply_actor_transform(
                a,
                &mut tf,
                sp.map(Mut::into_inner),
                vis.map(Mut::into_inner),
                alpha,
            );
            kopter.net_apply_state(a.extra);
        }
    }

    // 4. Update/spawn/despawn lightweight dynamic visual actors (`AmmoBox`, `FallingBlock`, `RollingBarrel`).
    let mut existing_dyn: HashSet<u32> = HashSet::new();
    for (e, &NetId(id), mut tf, mut sp, mut vis) in &mut set.p4() {
        existing_dyn.insert(id);
        if net.client_despawned_ids.contains(&id) {
            commands.entity(e).try_despawn();
            continue;
        }
        if let Some(a) = by_id.get(&id) {
            apply_actor_transform(a, &mut tf, Some(&mut sp), Some(&mut vis), alpha);
        } else {
            // Despawn transient dynamic visuals once Host stops replicating them.
            commands.entity(e).try_despawn();
        }
    }
    let is_hell = level
        .as_deref()
        .is_some_and(|l| l.biome_theme() == BiomeTheme::Hell);
    for a in &net.latest_actors {
        if net.client_despawned_ids.contains(&a.net_id) || existing_dyn.contains(&a.net_id) {
            continue;
        }
        match a.family {
            ACTOR_AMMO_BOX => {
                if let Some(ds) = doodad_sprites.as_deref() {
                    let drop = SupplyDrop::from_pickup_id(a.extra);
                    let is_flex = matches!(drop, SupplyDrop::Flex(_));
                    let cell = if is_flex { 8.0 } else { 16.0 };
                    let draw = if is_flex { 12.0 } else { 16.0 };
                    let z = -87.0 + ((a.net_id % 500) as f32) * Z_UNIQUE_STEP;
                    commands.spawn((
                        NetClientDynamicActor,
                        NetId(a.net_id),
                        Sprite {
                            image: ds.ammo.sheet(drop),
                            rect: Some(if a.frame.w > 0 && a.frame.h > 0 {
                                a.frame.to_rect()
                            } else {
                                Rect::new(0.0, 0.0, cell, cell)
                            }),
                            custom_size: Some(Vec2::splat(draw)),
                            ..default()
                        },
                        Transform::from_xyz(a.pos.x, a.pos.y, z),
                        Visibility::Inherited,
                    ));
                    existing_dyn.insert(a.net_id);
                }
            }
            ACTOR_FALLING_BLOCK | ACTOR_ROLLING_BARREL => {
                if let Some(art) = terrain_art.as_deref() {
                    let (mut sprite, anchor) =
                        loose_sprite(art, is_hell, a.extra, a.ladder_px.max(0) as usize);
                    if a.frame.w > 0 && a.frame.h > 0 {
                        sprite.rect = Some(a.frame.to_rect());
                    }
                    let z = Z_VFX + 0.45 + ((a.net_id % 500) as f32) * Z_UNIQUE_STEP;
                    commands.spawn((
                        NetClientDynamicActor,
                        NetId(a.net_id),
                        sprite,
                        anchor,
                        Transform::from_xyz(a.pos.x, a.pos.y, z)
                            .with_rotation(Quat::from_rotation_z(a.rot_mrad as f32 / 1000.0)),
                        Visibility::Inherited,
                    ));
                    existing_dyn.insert(a.net_id);
                }
            }
            ACTOR_PROPANE_ROCKET => {
                if let Some(ds) = doodad_sprites.as_deref() {
                    let z = Z_DOODAD + 2.0 + ((a.net_id % 500) as f32) * Z_UNIQUE_STEP;
                    commands.spawn((
                        NetClientDynamicActor,
                        NetId(a.net_id),
                        Sprite {
                            image: ds.propane_barrel.clone(),
                            custom_size: Some(Vec2::new(
                                crate::parallax::TILE,
                                crate::parallax::TILE * 2.0,
                            )),
                            ..default()
                        },
                        bevy::sprite::Anchor(Vec2::new(0.0, -0.25)),
                        Transform::from_xyz(a.pos.x, a.pos.y, z)
                            .with_rotation(Quat::from_rotation_z(a.rot_mrad as f32 / 1000.0)),
                        Visibility::Inherited,
                    ));
                    existing_dyn.insert(a.net_id);
                }
            }
            _ => {}
        }
    }

    // 5. On-demand spawn for dynamic mid-level triggered `PureEvil`/Satan, parachuted `Cage`, and `MookTruck`.
    let existing_triggered: HashSet<u32> = set.p5().iter().map(|n| n.0).collect();
    let mut no_vfx = None;
    for a in &net.latest_actors {
        if net.client_despawned_ids.contains(&a.net_id) || existing_triggered.contains(&a.net_id) {
            continue;
        }
        match a.family {
            ACTOR_PURE_EVIL if is_dynamic_actor_id(ACTOR_PURE_EVIL, a.net_id) => {
                if let Some(ds) = doodad_sprites.as_deref() {
                    let e = spawn_satan(
                        &mut commands,
                        ds,
                        a.pos,
                        a.pos.y - crate::player::SPRITE_OFFSET_Y,
                        false,
                        &mut no_vfx,
                    );
                    commands.entity(e).insert(NetId(a.net_id));
                }
            }
            ACTOR_CAGE if is_dynamic_actor_id(ACTOR_CAGE, a.net_id) => {
                if let (Some(ds), Some(art)) = (doodad_sprites.as_deref(), terrain_art.as_deref())
                    && let Some(e) = spawn_parachuted_cage(&mut commands, ds, art, a.pos)
                {
                    commands.entity(e).insert(NetId(a.net_id));
                }
            }
            ACTOR_VEHICLE if a.extra == 1 && is_dynamic_actor_id(ACTOR_VEHICLE, a.net_id) => {
                if let Some(ds) = doodad_sprites.as_deref() {
                    let z = Z_ENEMY + 1.0 + ((a.net_id % 500) as f32) * Z_UNIQUE_STEP;
                    let e = spawn_truck(&mut commands, ds, a.pos, z);
                    commands.entity(e).insert(NetId(a.net_id));
                }
            }
            _ => {}
        }
    }
}

/// Host overlay sync (`BossBarSync` + `CutsceneSync`) broadcast reliably on change
/// so Clients always see every boss's HP bar (both `BossHpBarRoot` and `HealthBar`)
/// and play every bro intro and boss cutscene in lockstep with Host.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_host_broadcast_overlays(
    mut net: ResMut<NetSession>,
    cutscene: Option<Res<CutsceneState>>,
    boss_card: Option<Res<BossCard>>,
    boss_bar_roots: Query<&Children, With<BossHpBarRoot>>,
    boss_bar_fills: Query<(&BossHpBarFill, &Sprite)>,
    boss_bar_texts: Query<&Text2d>,
    health_bars: Query<(&HealthBar, &Visibility)>,
) {
    if !net.is_host() {
        return;
    }
    let has_clients = net
        .peer
        .as_ref()
        .is_some_and(|p| !p.connected_peers().is_empty());
    let now = net.clock;

    // 1. Observe active Boss HP bar (`BossHpBarRoot` or `HealthBar`).
    let mut bar_sig: (bool, u8, String) = (false, 0, String::new());
    if let Some(children) = boss_bar_roots.iter().next() {
        let mut ratio = 1.0f32;
        let mut label = String::new();
        for child in children.iter() {
            if let Ok((fill, sp)) = boss_bar_fills.get(child) {
                let cur_w = sp.custom_size.map_or(fill.full_w, |s| s.x);
                ratio = (cur_w / fill.full_w.max(1.0)).clamp(0.0, 1.0);
            }
            if let Ok(text) = boss_bar_texts.get(child) {
                label = text.0.clone();
            }
        }
        bar_sig = (true, (ratio * 200.0).round().clamp(0.0, 200.0) as u8, label);
    } else if let Some((hb, _vis)) = health_bars
        .iter()
        .find(|(_, vis)| !matches!(vis, Visibility::Hidden))
    {
        let ratio = (hb.fill_width() / hb.style().width.max(1.0)).clamp(0.0, 1.0);
        bar_sig = (
            true,
            (ratio * 200.0).round().clamp(0.0, 200.0) as u8,
            String::new(),
        );
    }
    if net.last_boss_bar_sig.as_ref() != Some(&bar_sig) {
        net.last_boss_bar_sig = Some(bar_sig.clone());
        if has_clients {
            let bytes = NetMsg::BossBarSync {
                visible: bar_sig.0,
                ratio_x200: bar_sig.1,
                label: bar_sig.2,
            }
            .encode();
            if let Some(ref mut peer) = net.peer {
                peer.broadcast_reliable(&bytes, false, now);
            }
        }
    }

    // 2. Observe active bro intro or boss cutscene (`CutsceneState` + `BossCard`).
    let cut_sig: (bool, bool, u16) = if let Some(cs) = cutscene.as_deref()
        && cs.active
    {
        if let Some(bid) = boss_card.as_deref().and_then(BossCard::id) {
            (true, true, bid.min(u16::MAX as usize) as u16)
        } else {
            (true, false, cs.bro_id.min(u16::MAX as usize) as u16)
        }
    } else {
        (false, false, 0)
    };
    if net.last_cutscene_sig != Some(cut_sig) {
        net.last_cutscene_sig = Some(cut_sig);
        if has_clients {
            let bytes = NetMsg::CutsceneSync {
                active: cut_sig.0,
                is_boss: cut_sig.1,
                id: cut_sig.2,
            }
            .encode();
            if let Some(ref mut peer) = net.peer {
                peer.broadcast_reliable(&bytes, true, now);
            }
        }
    }
}

/// Client overlay sync: applies Host `BossBarSync` (spawning/updating/despawning
/// the top-of-screen boss HP bar) and `CutsceneSync` (queueing or cleanly dismissing
/// bro intros and boss cutscenes before `start_boss_cutscene`/`start_cutscene`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn net_client_apply_overlays(
    mut commands: Commands,
    mut net: ResMut<NetSession>,
    hud: Option<Res<HudSprites>>,
    mut cutscene_queue: Option<ResMut<CutsceneQueue>>,
    mut cutscene_state: Option<ResMut<CutsceneState>>,
    boss_card: Option<Res<BossCard>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    bar_roots: Query<Entity, With<BossHpBarRoot>>,
    mut bar_fills: Query<(&BossHpBarFill, &mut Sprite, &mut Transform)>,
    mut bar_texts: Query<&mut Text2d, With<NetClientBossBarLabel>>,
    overlays: Query<Entity, With<CutsceneOverlay>>,
) {
    if !net.is_client() {
        return;
    }

    // 1. Apply Boss HP bar state.
    if let Some((visible, ratio_x200, label)) = net.pending_boss_bar.take() {
        if !visible {
            for e in &bar_roots {
                commands.entity(e).try_despawn();
            }
        } else {
            let frac = (ratio_x200 as f32 / 200.0).clamp(0.0, 1.0);
            if bar_roots.is_empty() {
                if let (Ok(cam), Some(hud)) = (cam_q.single(), hud.as_deref()) {
                    let bar_w = 188.0;
                    let bar_h = 8.0;
                    let cur_w = (bar_w * frac).max(0.0);
                    commands.entity(cam).with_children(|p| {
                        p.spawn((
                            Transform::from_xyz(0.0, 114.0, 520.0),
                            Visibility::Inherited,
                            BossHpBarRoot,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Sprite {
                                    image: hud.white.clone(),
                                    color: Color::srgba(0.05, 0.05, 0.06, 0.92),
                                    custom_size: Some(Vec2::new(bar_w + 4.0, bar_h + 4.0)),
                                    ..default()
                                },
                                Transform::from_xyz(0.0, 0.0, 0.01),
                            ));
                            b.spawn((
                                Sprite {
                                    image: hud.white.clone(),
                                    color: Color::srgb(0.92, 0.14, 0.12),
                                    custom_size: Some(Vec2::new(cur_w, bar_h)),
                                    ..default()
                                },
                                Transform::from_xyz(-(bar_w - cur_w) * 0.5, 0.0, 0.02),
                                BossHpBarFill { full_w: bar_w },
                            ));
                            b.spawn((
                                Text2d::new(label),
                                TextFont {
                                    font_size: FontSize::Px(15.0),
                                    ..default()
                                },
                                TextColor(Color::srgb(1.0, 0.90, 0.25)),
                                Transform::from_xyz(0.0, 12.0, 0.03).with_scale(Vec3::splat(0.55)),
                                NetClientBossBarLabel,
                            ));
                        });
                    });
                }
            } else {
                for (fill, mut fsp, mut ftf) in &mut bar_fills {
                    let w = (fill.full_w * frac).max(0.0);
                    fsp.custom_size = Some(Vec2::new(w, 8.0));
                    ftf.translation.x = -(fill.full_w - w) * 0.5;
                }
                for mut txt in &mut bar_texts {
                    if txt.0 != label {
                        txt.0 = label.clone();
                    }
                }
            }
        }
    }

    // 2. Apply Cutscene trigger / dismissal.
    if let Some((active, _is_boss, id)) = net.pending_cutscene.take() {
        if active {
            if let Some(q) = cutscene_queue.as_deref_mut() {
                q.0 = Some(id as usize);
            }
        } else {
            if let Some(q) = cutscene_queue.as_deref_mut() {
                q.0 = None;
            }
            if let Some(cs) = cutscene_state.as_deref_mut() {
                cs.active = false;
                cs.timer = 0.0;
                cs.bark_played = false;
                cs.bark_path = None;
            }
            // For bro intros (`BossCard` is None), `update_cutscene` returns early when
            // `!state.active`, so despawn `CutsceneOverlay` here immediately.
            // (For active `BossCard`, `update_boss_cutscene` cleans up overlays + audio + music.)
            if boss_card.as_deref().is_none_or(|bc| bc.0.is_none()) {
                for e in &overlays {
                    commands.entity(e).try_despawn();
                }
            }
        }
    }
}

/// Marker on Client-replicated Boss HP bar title text so label updates stay scoped.
#[derive(Component)]
pub struct NetClientBossBarLabel;
