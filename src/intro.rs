//! Level-start transports of the hero and the release from them.
//!
//! The truck itself is in `hero_truck.rs`. When it has stopped:
//! - `ReleaseBros` drops the hero out: `(x + 16 + i*8, y + 24)` if
//!   `y >= 0` else y=64, `xI = 60`, `yI = 360 + Random.value * 70`,
//!   `actionState = Jumping`, then the hero is enabled.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::{L1TerrainSprites, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::audio::Sfx;
use crate::cars::throw_ashes_car;
use crate::doodads::DoodadSprites;
use crate::enter_portal::EnterPortal;
use crate::extraction::{ExtractionSprites, ExtractionState, Z_HELI};
use crate::helicopter::{
    BODY_RADIUS, FALL, MIDDLE, SMOKE_PAUSE, crash_dig_radius, explode_crash_fx,
};
use crate::hell_air::smoulder;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, ActiveBroDef, EnemyExplosion, Player, PlayerBubble, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, START_SAFE, WreckBlast,
};
use crate::terrain::{
    OneWayPlatform, OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth, blast_ground,
    cells_in_circle,
};
use crate::vehicles::hero_truck::{HeroTruck, spawn_hero_truck, truck_platforms};
use crate::vfx::{CameraShake, VfxEvent, next_unit};
use crate::weather::Weather;

const MAX_DT: f32 = 0.0334;
const HELI_FRAME_W: f32 = 96.0;
const HELI_FRAME_H: f32 = 64.0;
const HELI_ROTOR_W: f32 = 96.0;
const HELI_ROTOR_H: f32 = 16.0;
const HELI_ROTOR_TIME: f32 = 0.0167;
/// `AshBrolliams`.
const ASH: usize = 13;
const HELI_TAIL_SPIN: f32 = 3000.0_f32.to_radians();

/// Resolved level-start hero insertion mode (`HeroSpawnMode.cs` + `Map.AddBroToHeroTransport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntroMode {
    Truck,
    Helicopter,
    Portal,
    Instant,
}

/// Exact `Map.ShouldTheBrosArriveByHeli(startLocation)`: marches left in 16 px
/// steps from `destination`; if a solid wall blocks the truck's path OR there
/// is an open chasm with no road underneath, the hero arrives by Helicopter!
pub fn should_arrive_by_heli(grid: &TerrainGrid, destination: Vec2) -> bool {
    let mut x = destination.x;
    let row_body = ((destination.y + 4.0 + TILE * 0.5) / TILE).floor() as i32;
    let row_floor = ((destination.y - 12.0 + TILE * 0.5) / TILE).floor() as i32;
    while x > 0.0 {
        let col = ((x + TILE * 0.5) / TILE).floor() as i32;
        if grid.is_solid(col, row_body) {
            return true;
        }
        if !grid.is_solid(col, row_floor) {
            return true;
        }
        x -= TILE;
    }
    false
}

/// How the hero comes into the level, and where.
fn arrival(level: &LevelData, grid: &TerrainGrid) -> (IntroMode, Vec2) {
    let destination = level.start_location();
    let has_point = level.spawn_point().is_some();
    let mode = resolve_intro_mode(level.meta.spawn_mode, has_point, grid, destination);
    (mode, destination)
}

/// Resolves `IntroMode` from `BF_INTRO` override or `LevelMeta::spawn_mode`
/// (`HeroSpawnMode`: `0 = Auto`, `1 = Truck`, `2 = Helicopter`, `3 = Portal`, `4 = SpawnPoint`).
/// `Auto` needs a spawn point to let the hero in without a transport, and the
/// original never reads `SpawnPoint`.
fn resolve_intro_mode(
    spawn_mode: u8,
    has_spawn_point: bool,
    grid: &TerrainGrid,
    destination: Vec2,
) -> IntroMode {
    if let Ok(ov) = std::env::var("BF_INTRO") {
        match ov.trim().to_ascii_lowercase().as_str() {
            "truck" => return IntroMode::Truck,
            "heli" | "helicopter" => return IntroMode::Helicopter,
            "portal" => return IntroMode::Portal,
            "instant" | "spawn" => return IntroMode::Instant,
            _ => {}
        }
    }
    match spawn_mode {
        1 => IntroMode::Truck,
        2 => IntroMode::Helicopter,
        3 => IntroMode::Portal,
        0 if has_spawn_point => IntroMode::Instant,
        _ => {
            if should_arrive_by_heli(grid, destination) {
                IntroMode::Helicopter
            } else {
                IntroMode::Truck
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeliDropPhase {
    Approaching,
    Hovering,
    Departing,
    Crashing,
}

/// `Helicopter.DropOffHeliInstance`: flies in from upper-left to `destination + (0, 70)`,
/// hovers briefly while releasing the hero off the dangling rope ladder, then climbs away!
/// Like the extraction helicopter, it has `3 HP` and can be shot down into a smoking crash.
#[derive(Component)]
pub struct IntroHeli {
    pub pos: Vec2,
    pub vel: Vec2,
    pub target: Vec2,
    pub phase: HeliDropPhase,
    pub health: i32,
    pub timer: f32,
    pub rotor_time: f32,
    pub smoke: f32,
    pub spin_frame: usize,
    pub frame_time: f32,
    pub released: bool,
    pub fx_spawned: bool,
}

#[derive(Component)]
pub struct IntroHeliTopRotor;

#[derive(Component)]
pub struct IntroHeliTailRotor;

#[derive(Component)]
pub struct IntroHeliLadder;

/// `Player.WorkOutSpawnScenario`: the hero stands at the spawn point without a transport.
#[derive(Component)]
#[require(Transform)]
pub struct AtOnce(Vec2);

#[cfg(test)]
const TARGET_X: f32 = 80.0;
#[cfg(test)]
const START_Y: f32 = 168.0;

/// Horizontal jagged level-start wipe (`Fader.FadeHorizontalSwipe`,
/// `BlackTriangleSwipeHorizontal` sweeping right at `1450 px/s`).
#[derive(Component)]
pub struct IntroSwipe {
    pub timer: f32,
}

/// Spawns the level-start transport matching `HeroSpawnMode` (`Truck`,
/// `Helicopter` drop-off, `Portal` of Hell, or `Instant` spawn point).
pub fn spawn_intro_for_level(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    heli_art: Option<&ExtractionSprites>,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let (mode, destination) = arrival(level, grid);
    match mode {
        IntroMode::Truck => spawn_truck_intro(commands, art, destination),
        IntroMode::Helicopter => {
            if let Some(ha) = heli_art {
                spawn_heli_intro(commands, ha, destination);
            } else {
                spawn_truck_intro(commands, art, destination);
            }
        }
        IntroMode::Portal => {
            commands.insert_resource(OneWayPlatforms(Vec::new()));
            commands.spawn(EnterPortal::at(destination));
        }
        IntroMode::Instant => {
            commands.insert_resource(OneWayPlatforms(Vec::new()));
            commands.spawn(AtOnce(destination));
        }
    }
}

fn spawn_truck_intro(commands: &mut Commands, art: &L1TerrainSprites, destination: Vec2) {
    if let Some(truck) = &art.truck {
        spawn_hero_truck(commands, truck.image.clone(), destination);
    }
}

fn spawn_heli_intro(commands: &mut Commands, ha: &ExtractionSprites, destination: Vec2) {
    let target = Vec2::new(destination.x, destination.y + 70.0);
    let start = target + Vec2::new(-185.0, 128.0);
    let root = commands
        .spawn((
            Sprite {
                image: ha.body.clone(),
                rect: Some(Rect::new(0.0, 0.0, HELI_FRAME_W, HELI_FRAME_H)),
                custom_size: Some(Vec2::new(HELI_FRAME_W, HELI_FRAME_H)),
                ..default()
            },
            Transform::from_xyz(start.x, start.y + 34.0, Z_HELI),
            IntroHeli {
                pos: start,
                vel: Vec2::new(190.0, -120.0),
                target,
                phase: HeliDropPhase::Approaching,
                health: 3,
                timer: 0.0,
                rotor_time: 0.0,
                smoke: 0.0,
                spin_frame: 0,
                frame_time: 0.0,
                released: false,
                fx_spawned: false,
            },
        ))
        .id();
    commands.entity(root).with_children(|p| {
        p.spawn((
            Sprite {
                image: ha.rotor.clone(),
                rect: Some(Rect::new(0.0, 0.0, HELI_ROTOR_W, HELI_ROTOR_H)),
                custom_size: Some(Vec2::new(HELI_ROTOR_W, HELI_ROTOR_H)),
                ..default()
            },
            Transform::from_xyz(0.0, 7.0, 0.2),
            IntroHeliTopRotor,
        ));
        p.spawn((
            Sprite {
                image: ha.tail_blade.clone(),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            Transform::from_xyz(-34.0, -4.24, 0.1),
            IntroHeliTailRotor,
        ));
        for i in 0..7 {
            p.spawn((
                Sprite {
                    image: ha.ladder_rung.clone(),
                    custom_size: Some(Vec2::splat(8.0)),
                    ..default()
                },
                Transform::from_xyz(8.0, -34.95 - (i as f32) * 8.0, -0.1 - (i as f32) * 1e-3),
                IntroHeliLadder,
            ));
        }
    });
    commands.insert_resource(OneWayPlatforms(Vec::new()));
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_intro(
    time: Res<Time>,
    mut commands: Commands,
    mut images: Option<ResMut<Assets<Image>>>,
    platforms: Option<ResMut<OneWayPlatforms>>,
    mut laid: Local<Vec<OneWayPlatform>>,
    cutscene: Option<Res<crate::cutscene::CutsceneState>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut swipes: Query<
        (Entity, &mut IntroSwipe, &mut Transform),
        (Without<HeroTruck>, Without<Player>),
    >,
    mut set: ParamSet<(
        Query<&mut HeroTruck>,
        Query<(
            &mut PlayerIntro,
            &mut Player,
            &mut Transform,
            &mut Visibility,
            Option<&mut PlayerLife>,
        )>,
        Query<&mut PlayerBubble>,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) {
        return;
    }
    let t = time.delta_secs().clamp(0.0, MAX_DT);

    // Step horizontal black jagged wipe (`Fader.FadeHorizontalSwipe`).
    for (ent, mut sw, mut tf) in &mut swipes {
        sw.timer += t;
        tf.translation.x += 1450.0 * t;
        if sw.timer >= 0.48 {
            commands.entity(ent).try_despawn();
        }
    }

    let mut release = None;
    let spawn_fx;
    {
        let mut truck_q = set.p0();
        let Ok(mut truck) = truck_q.single_mut() else {
            return;
        };
        if let Some(mut platforms) = platforms {
            platforms.lay(&mut laid, truck_platforms(truck.feet));
        }
        spawn_fx = !std::mem::replace(&mut truck.fx_spawned, true);
        if !truck.is_driving && !std::mem::replace(&mut truck.has_released, true) {
            release = Some(truck.feet);
        }
    }

    if spawn_fx && let (Ok(cam), Some(imgs)) = (cam_q.single(), images.as_deref_mut()) {
        let white = imgs.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false));
        let root = local_assets_dir();
        let swipe_img = read_rgba_file(&root.join("props/swipe_horizontal.rgba"))
            .ok()
            .map(|(w, h, px)| imgs.add(rgba_to_image(w, h, px, false)));
        commands.entity(cam).with_children(|p| {
            // Original `Fader.FadeHorizontalSwipe` jagged black curtain sweeping right!
            // `BlackTriangleSwipeHorizontal` has solid black on the left and jagged
            // teeth on the right, so `flip_x: true` puts the teeth on the leading
            // left edge and joins the solid right half seamlessly into the curtain.
            if let Some(sw) = swipe_img {
                p.spawn((
                    Sprite {
                        image: sw,
                        flip_x: true,
                        custom_size: Some(Vec2::new(84.0, 320.0)),
                        ..default()
                    },
                    Transform::from_xyz(-230.0, 0.0, 566.0),
                    IntroSwipe { timer: 0.0 },
                ));
                p.spawn((
                    Sprite {
                        image: white.clone(),
                        color: Color::BLACK,
                        custom_size: Some(Vec2::new(560.0, 320.0)),
                        ..default()
                    },
                    Transform::from_xyz(80.0, 0.0, 565.0),
                    IntroSwipe { timer: 0.0 },
                ));
            }
        });
    }

    if let Some(truck) = release {
        let bump = next_unit(&mut time.elapsed().subsec_nanos()) * 70.0;
        {
            let mut player_q = set.p1();
            let Ok((mut intro, mut player, mut tf, mut vis, life)) = player_q.single_mut() else {
                return;
            };
            if intro.pending {
                intro.pending = false;
                if let Some(mut life) = life {
                    life.invuln = START_SAFE;
                }
                let custom_spawn = std::env::var("BF_SPAWN_AT").ok().and_then(|s| {
                    let (sx, sy) = s.split_once(',')?;
                    Some((
                        sx.trim().parse::<f32>().ok()?,
                        sy.trim().parse::<f32>().ok()?,
                    ))
                });
                if let Some((sx, sy)) = custom_spawn {
                    player.vel = Vec2::ZERO;
                    tf.translation.x = sx;
                    tf.translation.y = sy + SPRITE_OFFSET_Y;
                } else {
                    player.vel = Vec2::new(60.0, 360.0 + bump);
                    // The truck may have fallen out of the level.
                    let y = if truck.y < 0.0 { 64.0 } else { truck.y + 24.0 };
                    tf.translation.x = truck.x + 16.0;
                    tf.translation.y = y + SPRITE_OFFSET_Y;
                }
                if truck.y >= 0.0 {
                    player.spawn = truck + Vec2::new(32.0, 16.0);
                }
                player.grounded = false;
                player.ducking = false;
                player.on_ladder = false;
                player.wall_dir = 0;
                player.action = Action::Air;
                player.facing = 1.0;
                *vis = Visibility::Inherited;
            }
        }
        for mut bubble in &mut set.p2() {
            *bubble = PlayerBubble::default();
            bubble.show();
        }
    }
}

#[derive(SystemParam)]
pub struct IntroFx<'w> {
    pub images: Option<ResMut<'w, Assets<Image>>>,
    pub cutscene: Option<Res<'w, crate::cutscene::CutsceneState>>,
    pub weather: Option<ResMut<'w, Weather>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
    pub bro: Option<Res<'w, ActiveBroDef>>,
    pub sprites: Option<Res<'w, DoodadSprites>>,
    pub end: Option<ResMut<'w, ExtractionState>>,
    pub grid: Option<ResMut<'w, TerrainGrid>>,
    pub terrain_hp: Option<ResMut<'w, TerrainHealth>>,
    pub dirty: Option<ResMut<'w, TerrainDirty>>,
    pub wrecks: Option<ResMut<'w, Messages<WreckBlast>>>,
    pub enemy_booms: Option<ResMut<'w, Messages<EnemyExplosion>>>,
    pub shake: Option<ResMut<'w, CameraShake>>,
}

/// Steps `HeroSpawnMode::Helicopter` (`IntroHeli`) and `HeroSpawnMode::Portal`
/// (`EnterPortal`) intro sequences alongside `update_intro`.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_heli_and_portal_intro(
    time: Res<Time>,
    mut commands: Commands,
    mut fx: IntroFx,
    mut rng: Local<u32>,
    mut layer: Local<u32>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut heli_q: Query<
        (Entity, &mut IntroHeli, &mut Transform, &mut Sprite),
        (
            Without<IntroHeliTopRotor>,
            Without<IntroHeliTailRotor>,
            Without<IntroHeliLadder>,
            Without<Player>,
        ),
    >,
    mut top_rotor_q: Query<
        (&mut Sprite, &mut Visibility),
        (
            With<IntroHeliTopRotor>,
            Without<IntroHeli>,
            Without<IntroHeliTailRotor>,
            Without<IntroHeliLadder>,
            Without<Player>,
        ),
    >,
    mut tail_rotor_q: Query<
        (&mut Transform, &mut Visibility),
        (
            With<IntroHeliTailRotor>,
            Without<IntroHeli>,
            Without<IntroHeliTopRotor>,
            Without<IntroHeliLadder>,
            Without<Player>,
        ),
    >,
    mut ladder_q: Query<
        &mut Visibility,
        (
            With<IntroHeliLadder>,
            Without<IntroHeli>,
            Without<IntroHeliTopRotor>,
            Without<IntroHeliTailRotor>,
            Without<Player>,
        ),
    >,
    mut portal_q: Query<
        (Entity, &mut EnterPortal, &Transform),
        (
            Without<IntroHeli>,
            Without<IntroHeliTailRotor>,
            Without<Player>,
        ),
    >,
    at_once_q: Query<(Entity, &AtOnce)>,
    mut player_q: Query<(
        &mut PlayerIntro,
        &mut Player,
        &mut Transform,
        &mut Visibility,
        Option<&mut PlayerLife>,
    )>,
    mut bubble_q: Query<&mut PlayerBubble>,
) {
    if fx.cutscene.as_deref().is_some_and(|c| c.active) {
        return;
    }
    let t = time.delta_secs().clamp(0.0, MAX_DT);

    let mut spawn_fx = false;
    let mut release: Option<(Vec2, Vec2)> = None;

    // --- Helicopter Drop-Off (`Helicopter.cs` DropOffHeliInstance) ---
    for (ent, mut heli, mut tf, mut body_sp) in &mut heli_q {
        if !heli.fx_spawned {
            heli.fx_spawned = true;
            spawn_fx = true;
            if let Some(end) = fx.end.as_deref_mut() {
                end.flights += 1;
            }
        }
        if heli.health <= 0 && heli.phase != HeliDropPhase::Crashing {
            heli.phase = HeliDropPhase::Crashing;
            heli.spin_frame = 0;
            heli.frame_time = 0.0;
            heli.smoke = 0.0;
            heli.vel.x *= 0.4;
            heli.vel.y = heli.vel.y.min(20.0);
            if !heli.released {
                heli.released = true;
                let drop_pos = Vec2::new(heli.pos.x + 8.0, heli.pos.y - 12.0);
                release = Some((drop_pos, Vec2::new(heli.vel.x, 75.0)));
            }
            for (_, mut vis) in &mut top_rotor_q {
                *vis = Visibility::Hidden;
            }
            for (_, mut vis) in &mut tail_rotor_q {
                *vis = Visibility::Hidden;
            }
            for mut vis in &mut ladder_q {
                *vis = Visibility::Hidden;
            }
        }
        if heli.phase != HeliDropPhase::Crashing {
            heli.rotor_time += t;
            let rotor_frame = ((heli.rotor_time / HELI_ROTOR_TIME) as usize) % 4;
            for (mut sp, _) in &mut top_rotor_q {
                sp.rect = Some(Rect::new(
                    rotor_frame as f32 * HELI_ROTOR_W,
                    0.0,
                    (rotor_frame + 1) as f32 * HELI_ROTOR_W,
                    HELI_ROTOR_H,
                ));
            }
            for (mut rtf, _) in &mut tail_rotor_q {
                rtf.rotate_z(-HELI_TAIL_SPIN * t);
            }
        }

        match heli.phase {
            HeliDropPhase::Approaching => {
                let to_target = heli.target - heli.pos;
                let dist = to_target.length();
                let desired = to_target * 4.2;
                let k = (t * 6.5).min(1.0);
                let cur_vel = heli.vel;
                heli.vel = cur_vel + (desired - cur_vel) * k;
                let v = heli.vel;
                heli.pos += v * t;
                tf.rotation = Quat::from_rotation_z((-v.x * 0.00055).clamp(-0.14, 0.14));
                if dist <= 14.0 {
                    heli.phase = HeliDropPhase::Hovering;
                    heli.timer = 0.18;
                }
            }
            HeliDropPhase::Hovering => {
                heli.timer -= t;
                let bob = (heli.rotor_time * 7.0).sin() * 2.5;
                heli.vel *= (1.0 - t * 8.0).max(0.0);
                let v = heli.vel;
                heli.pos += v * t;
                tf.rotation = Quat::from_rotation_z(0.0);
                tf.translation.y = heli.pos.y + 34.0 + bob;
                if heli.timer <= 0.0 {
                    if !heli.released {
                        heli.released = true;
                        let drop_pos = Vec2::new(heli.pos.x + 8.0, heli.pos.y - 38.0);
                        release = Some((drop_pos, Vec2::new(v.x + 35.0, 75.0)));
                    }
                    heli.phase = HeliDropPhase::Departing;
                    heli.timer = 0.0;
                }
            }
            HeliDropPhase::Departing => {
                heli.timer += t;
                heli.vel.x += 175.0 * t;
                heli.vel.y += 220.0 * t;
                let v = heli.vel;
                heli.pos += v * t;
                tf.rotation = Quat::from_rotation_z(-0.11);
                if heli.pos.distance(heli.target) > 420.0 || heli.timer > 3.5 {
                    commands.entity(ent).try_despawn();
                    continue;
                }
            }
            HeliDropPhase::Crashing => {
                heli.frame_time += t;
                while heli.frame_time >= 0.066 {
                    heli.frame_time -= 0.066;
                    heli.spin_frame = (heli.spin_frame + 1) % 12;
                }
                body_sp.rect = Some(Rect::new(
                    heli.spin_frame as f32 * HELI_FRAME_W,
                    0.0,
                    (heli.spin_frame + 1) as f32 * HELI_FRAME_W,
                    HELI_FRAME_H,
                ));
                heli.vel.y -= FALL * t;
                let v = heli.vel;
                heli.pos += v * t;
                tf.rotation = Quat::from_rotation_z(0.0);
                heli.smoke += t;
                if heli.smoke > SMOKE_PAUSE
                    && let Some(sprites) = fx.sprites.as_deref()
                {
                    heli.smoke -= SMOKE_PAUSE;
                    smoulder(&mut commands, sprites, heli.pos, &mut rng, &mut layer);
                }
                let hit_ground = fx.grid.as_deref().is_some_and(|g| {
                    !cells_in_circle(g, heli.pos + MIDDLE, BODY_RADIUS).is_empty()
                });
                if hit_ground || heli.pos.y < -TILE * 3.0 {
                    if let (Some(grid), Some(hp)) =
                        (fx.grid.as_deref_mut(), fx.terrain_hp.as_deref_mut())
                    {
                        let (dig, dmg) = crash_dig_radius();
                        if !blast_ground(grid, hp, heli.pos + MIDDLE, dig, dmg).is_empty()
                            && let Some(d) = fx.dirty.as_deref_mut()
                        {
                            d.0 = true;
                        }
                    }
                    explode_crash_fx(
                        &mut fx.wrecks,
                        &mut fx.enemy_booms,
                        &mut fx.vfx,
                        &mut fx.sfx,
                        &mut fx.shake,
                        heli.pos,
                    );
                    commands.entity(ent).try_despawn();
                    continue;
                }
            }
        }
        tf.translation.x = heli.pos.x;
        if heli.phase != HeliDropPhase::Hovering {
            tf.translation.y = heli.pos.y + 34.0;
        }
    }

    for (ent, mut portal, tf) in &mut portal_q {
        spawn_fx |= !std::mem::replace(&mut portal.fx_spawned, true);
        if portal.run(t, fx.weather.as_deref_mut(), &mut fx.sfx) {
            let place = tf.translation.truncate();
            let bump = next_unit(&mut time.elapsed().subsec_nanos()) * 70.0;
            release = Some((place, Vec2::new(60.0, 360.0 + bump)));
            if fx.bro.as_deref().is_some_and(|bro| bro.0.id == ASH) {
                throw_ashes_car(&mut commands, fx.sprites.as_deref(), place);
            }
        }
        if portal.is_gone() {
            commands.entity(ent).try_despawn();
        }
    }

    for (ent, place) in &at_once_q {
        release = Some((place.0, Vec2::ZERO));
        commands.entity(ent).despawn();
    }

    if spawn_fx && let (Ok(cam), Some(imgs)) = (cam_q.single(), fx.images.as_deref_mut()) {
        let white = imgs.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false));
        let root = local_assets_dir();
        let swipe_img = read_rgba_file(&root.join("props/swipe_horizontal.rgba"))
            .ok()
            .map(|(w, h, px)| imgs.add(rgba_to_image(w, h, px, false)));
        commands.entity(cam).with_children(|p| {
            if let Some(sw) = swipe_img {
                p.spawn((
                    Sprite {
                        image: sw,
                        flip_x: true,
                        custom_size: Some(Vec2::new(84.0, 320.0)),
                        ..default()
                    },
                    Transform::from_xyz(-230.0, 0.0, 566.0),
                    IntroSwipe { timer: 0.0 },
                ));
                p.spawn((
                    Sprite {
                        image: white.clone(),
                        color: Color::BLACK,
                        custom_size: Some(Vec2::new(560.0, 320.0)),
                        ..default()
                    },
                    Transform::from_xyz(80.0, 0.0, 565.0),
                    IntroSwipe { timer: 0.0 },
                ));
            }
        });
    }

    if let Some((rpos, rvel)) = release {
        if let Ok((mut intro, mut player, mut tf, mut vis, life)) = player_q.single_mut()
            && intro.pending
        {
            intro.pending = false;
            if let Some(mut life) = life {
                life.invuln = START_SAFE;
            }
            let custom_spawn = std::env::var("BF_SPAWN_AT").ok().and_then(|s| {
                let (sx, sy) = s.split_once(',')?;
                Some((
                    sx.trim().parse::<f32>().ok()?,
                    sy.trim().parse::<f32>().ok()?,
                ))
            });
            if let Some((sx, sy)) = custom_spawn {
                player.vel = Vec2::ZERO;
                tf.translation.x = sx;
                tf.translation.y = sy + SPRITE_OFFSET_Y;
            } else {
                player.vel = rvel;
                tf.translation.x = rpos.x;
                tf.translation.y = rpos.y + SPRITE_OFFSET_Y;
            }
            player.grounded = false;
            player.ducking = false;
            player.on_ladder = false;
            player.wall_dir = 0;
            player.action = Action::Air;
            player.facing = 1.0;
            *vis = Visibility::Inherited;
        }
        for mut bubble in &mut bubble_q {
            *bubble = PlayerBubble::default();
            bubble.show();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::load_mission_level;
    use crate::player::{Player, PlayerIntro};
    use crate::vehicles::hero_truck::Z_HERO_TRUCK;

    #[test]
    fn hero_can_stand_on_truck_tailgate_and_roof_and_drop_through() {
        use crate::assets::PlayerSprites;
        use crate::input::PlayerInput;
        use crate::player::update_player;
        use std::time::Duration;

        let mut cells = vec![vec![0u8; 20]; 20];
        cells[10].fill(1); // solid ground at y = 10 * 16 + 8 = 168.0
        let grid = TerrainGrid {
            width: 20,
            height: 20,
            cells,
            back: vec![vec![0u8; 20]; 20],
            ..default()
        };

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(PlayerInput::default());
        app.insert_resource(PlayerSprites {
            body: Handle::default(),
            gun: Handle::default(),
            alt_body: None,
            alt_gun: None,
            extra: Vec::new(),
            projectile: None,
            special: None,
            alt_special: None,
            indicator: Handle::default(),
            grenade: Handle::default(),
        });
        app.insert_resource(OneWayPlatforms(
            truck_platforms(Vec2::new(TARGET_X, START_Y)).to_vec(),
        ));
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_player,
            )
                .chain(),
        );

        let make_player = |x: f32, y: f32| {
            (
                Sprite::default(),
                Transform::from_xyz(x, y + SPRITE_OFFSET_Y, 0.0),
                Player {
                    spawn: Vec2::new(x, y),
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: false,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 0,
                    action: Action::Air,
                    frame: 0,
                    frame_counter: 0.0,
                    frame_rate: 0.0667,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    jump_hold: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 6,
                    using_special: false,
                    special_thrown: false,
                },
            )
        };

        // 1) Drop onto rear tailgate (x = 80 + 38 = 118, top = 168 + 20.1 = 188.1).
        let player = app
            .world_mut()
            .spawn(make_player(TARGET_X + 38.0, START_Y + 32.0))
            .id();
        for _ in 0..35 {
            app.update();
        }
        let feet_y = app
            .world()
            .entity(player)
            .get::<Transform>()
            .unwrap()
            .translation
            .y
            - SPRITE_OFFSET_Y;
        assert!(
            app.world().entity(player).get::<Player>().unwrap().grounded,
            "should land grounded on rear tailgate"
        );
        assert!(
            (feet_y - (START_Y + 20.1)).abs() < 0.2,
            "expected tailgate top {}, got {feet_y}",
            START_Y + 20.1
        );

        // 2) Jump UP and left from the tailgate onto the canopy roof (top = 168 + 47 = 215).
        {
            let mut inp = app.world_mut().resource_mut::<PlayerInput>();
            inp.jump_just_pressed = true;
            inp.jump_held = true;
            inp.move_x = -1.0;
        }
        app.update();
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .jump_just_pressed = false;
        for _ in 0..16 {
            app.update();
        }
        app.world_mut().resource_mut::<PlayerInput>().move_x = 0.0;
        app.world_mut().resource_mut::<PlayerInput>().jump_held = false;
        for _ in 0..45 {
            app.update();
        }
        let tf = *app.world().entity(player).get::<Transform>().unwrap();
        let canopy_y = tf.translation.y - SPRITE_OFFSET_Y;
        assert!(
            app.world().entity(player).get::<Player>().unwrap().grounded,
            "should land grounded on truck canopy roof (x={}, y={canopy_y})",
            tf.translation.x
        );
        assert!(
            (canopy_y - (START_Y + 47.0)).abs() < 0.2,
            "expected canopy roof {}, got {canopy_y}",
            START_Y + 47.0
        );

        // 3) Walk left onto the cab roof (x in [40, 65], top = 168 + 44 = 212)
        // and step right back up onto canopy (+47)!
        app.world_mut().resource_mut::<PlayerInput>().move_x = -1.0;
        for _ in 0..60 {
            app.update();
            let px = app
                .world()
                .entity(player)
                .get::<Transform>()
                .unwrap()
                .translation
                .x;
            if px <= TARGET_X - 24.0 {
                break;
            }
        }
        app.world_mut().resource_mut::<PlayerInput>().move_x = 0.0;
        for _ in 0..15 {
            app.update();
        }
        let cab_y = app
            .world()
            .entity(player)
            .get::<Transform>()
            .unwrap()
            .translation
            .y
            - SPRITE_OFFSET_Y;
        assert!(
            (cab_y - (START_Y + 44.0)).abs() < 0.2,
            "expected cab roof {}, got {cab_y}",
            START_Y + 44.0
        );
        app.world_mut().resource_mut::<PlayerInput>().move_x = 1.0;
        for _ in 0..40 {
            app.update();
            let px = app
                .world()
                .entity(player)
                .get::<Transform>()
                .unwrap()
                .translation
                .x;
            if px >= TARGET_X - 4.0 {
                break;
            }
        }
        app.world_mut().resource_mut::<PlayerInput>().move_x = 0.0;
        for _ in 0..10 {
            app.update();
        }
        let back_canopy_y = app
            .world()
            .entity(player)
            .get::<Transform>()
            .unwrap()
            .translation
            .y
            - SPRITE_OFFSET_Y;
        assert!(
            (back_canopy_y - (START_Y + 47.0)).abs() < 0.2,
            "stepping cab -> canopy should rise smoothly to {}, got {back_canopy_y}",
            START_Y + 47.0
        );

        // 4) Hold Down on the roof -> drops straight through onto solid ground (168.0)!
        app.world_mut().resource_mut::<PlayerInput>().move_y = -1.0;
        for _ in 0..45 {
            app.update();
        }
        let ground_y = app
            .world()
            .entity(player)
            .get::<Transform>()
            .unwrap()
            .translation
            .y
            - SPRITE_OFFSET_Y;
        assert!(
            (ground_y - START_Y).abs() < 0.6,
            "holding Down on truck roof should drop to ground {}, got {ground_y}",
            START_Y
        );
    }

    #[test]
    fn should_arrive_by_heli_detects_chasm_and_blocking_wall() {
        let mut grid = TerrainGrid {
            width: 12,
            height: 8,
            cells: vec![vec![0; 12]; 8],
            back: vec![vec![0; 12]; 8],
            ..Default::default()
        };
        // Flat continuous road from col 0..=8 at row 3 -> Truck!
        grid.cells[3][..=8].fill(1);
        let dest = Vec2::new(80.0, 3.0 * TILE + TILE * 0.5);
        assert!(!should_arrive_by_heli(&grid, dest));
        assert_eq!(resolve_intro_mode(0, false, &grid, dest), IntroMode::Truck);
        assert_eq!(
            resolve_intro_mode(2, false, &grid, dest),
            IntroMode::Helicopter
        );
        assert_eq!(resolve_intro_mode(3, false, &grid, dest), IntroMode::Portal);

        // Break a chasm at col 2 -> Helicopter!
        grid.cells[3][2] = 0;
        assert!(should_arrive_by_heli(&grid, dest));
        assert_eq!(
            resolve_intro_mode(0, false, &grid, dest),
            IntroMode::Helicopter
        );

        // Restore road, place blocking wall at col 3, row 4 -> Helicopter!
        grid.cells[3][2] = 1;
        grid.cells[4][3] = 2;
        assert!(should_arrive_by_heli(&grid, dest));
    }

    fn test_hidden_player(spawn: Vec2) -> impl Bundle {
        (
            PlayerLife::default(),
            Sprite::default(),
            Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, 0.0),
            Visibility::Hidden,
            PlayerIntro { pending: true },
            Player {
                spawn,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: false,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: 0.0667,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 6,
                using_special: false,
                special_thrown: false,
            },
        )
    }

    #[test]
    fn heli_drop_intro_approaches_releases_hero_and_departs() {
        use std::time::Duration;
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.init_resource::<ExtractionState>();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_heli_and_portal_intro,
            )
                .chain(),
        );
        let target = Vec2::new(304.0, 174.0);
        let heli = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(target.x - 180.0, target.y + 120.0, Z_HELI),
                IntroHeli {
                    pos: target + Vec2::new(-180.0, 120.0),
                    vel: Vec2::new(190.0, -120.0),
                    target,
                    phase: HeliDropPhase::Approaching,
                    health: 3,
                    timer: 0.0,
                    rotor_time: 0.0,
                    smoke: 0.0,
                    spin_frame: 0,
                    frame_time: 0.0,
                    released: false,
                    fx_spawned: false,
                },
            ))
            .id();
        let player = app
            .world_mut()
            .spawn(test_hidden_player(Vec2::new(304.0, 104.0)))
            .id();
        let mut released = false;
        for _ in 0..240 {
            app.update();
            let hero = app.world().entity(player);
            if !released && !hero.get::<PlayerIntro>().unwrap().pending {
                released = true;
                assert_eq!(hero.get::<PlayerLife>().unwrap().invuln, 2.0);
            }
        }
        assert!(released, "helicopter drop-off must release the hero");
        assert_eq!(
            *app.world().entity(player).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );
        assert!(
            app.world().get_entity(heli).is_err(),
            "helicopter should fly off-screen and despawn cleanly after drop-off"
        );
        let end = app.world().resource::<ExtractionState>();
        assert_eq!(end.flights, 1, "it counts for the one that takes him away");
    }

    /// `Player.WorkOutSpawnScenario`, `Map.FindStartLocation` and
    /// `Map.AddBroToHeroTransport`. The spawn point of the sky fortress is unused.
    #[test]
    fn levels_with_a_spawn_point_let_the_hero_in_there() {
        use IntroMode::{Helicopter, Instant, Portal, Truck};
        let cell = |col: u16, row: u16| Vec2::new(col.into(), row.into()) * TILE;
        for (index, mode, place) in [
            (14, Instant, cell(0, 20)),
            (16, Portal, cell(20, 13)),
            (20, Truck, Vec2::new(80.0, 72.0)),
            (22, Portal, cell(3, 15)),
            (23, Instant, cell(17, 7)),
        ] {
            let mut level = load_mission_level(&local_assets_dir(), index);
            let grid = TerrainGrid::from_level(&level);
            assert_eq!(arrival(&level, &grid), (mode, place), "level {index}");
            level.start_from((60, 20));
            let again = (Helicopter, cell(60, 20));
            assert_eq!(arrival(&level, &grid), again, "level {index}");
        }
    }

    #[test]
    fn he_stands_at_the_spawn_point_at_once_or_leaps_out_of_a_portal_around_it() {
        use std::time::Duration;
        let mut images = Assets::<Image>::default();
        let art = L1TerrainSprites::load(&local_assets_dir(), &mut images);
        let hero = |index: usize, seconds: f32| {
            let level = load_mission_level(&local_assets_dir(), index);
            let grid = TerrainGrid::from_level(&level);
            let mut app = App::new();
            app.insert_resource(Time::<()>::default());
            let step =
                |mut time: ResMut<Time>| time.advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.add_systems(Update, (step, update_heli_and_portal_intro).chain());
            let hidden = test_hidden_player(Vec2::splat(500.0));
            let hero = app.world_mut().spawn(hidden).id();
            spawn_intro_for_level(&mut app.world_mut().commands(), &art, None, &grid, &level);
            app.world_mut().flush();
            for _ in 0..(seconds * 60.0) as u32 {
                app.update();
                let places = app.world_mut().query::<&AtOnce>().iter(app.world()).count();
                assert_eq!(places, 0, "it lets him in once");
                let hero = app.world().entity(hero);
                if !hero.get::<PlayerIntro>().unwrap().pending {
                    assert_eq!(hero.get::<PlayerLife>().unwrap().invuln, 2.0);
                    let place = hero.get::<Transform>().unwrap().translation.truncate();
                    let vel = hero.get::<Player>().unwrap().vel;
                    return (place - Vec2::Y * SPRITE_OFFSET_Y, vel);
                }
            }
            panic!("nobody let him in");
        };
        assert_eq!(hero(14, 0.1), (Vec2::new(0.0, 320.0), Vec2::ZERO));
        let (place, vel) = hero(16, 3.0);
        assert_eq!((place, vel.x), (Vec2::new(320.0, 208.0), 60.0));
    }

    /// `ReleaseBros` lets the new bro begin, and his `Start` makes him invulnerable.
    #[test]
    fn nothing_hurts_him_for_two_seconds_after_the_truck_let_him_out() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(Update, update_intro);
        let hero = app.world_mut().spawn(test_hidden_player(Vec2::ZERO)).id();
        let stop = Vec2::new(80.0, 72.0);
        let mut commands = app.world_mut().commands();
        let truck = spawn_hero_truck(&mut commands, Handle::default(), stop);
        app.world_mut().flush();
        let mut truck = app.world_mut().get_mut::<HeroTruck>(truck).unwrap();
        truck.is_driving = false;
        app.update();
        let hero = app.world().entity(hero);
        assert!(!hero.get::<PlayerIntro>().unwrap().pending);
        assert_eq!(hero.get::<PlayerLife>().unwrap().invuln, 2.0);
    }

    #[test]
    fn truck_draws_in_front_of_every_level_decor_sprite() {
        use crate::level::{CAMPAIGN_MISSIONS, load_mission_level};
        use crate::terrain::{TerrainPiece, Z_BRICK_EDGE, Z_FOREGROUND_DOODADS, spawn_terrain};
        use bevy::ecs::world::CommandQueue;

        let root = crate::assets::local_assets_dir();
        if !root.join("levels/level1a.full").exists() {
            return; // assets/local is a gitignored local cache
        }
        let mut images = Assets::<Image>::default();
        let art = L1TerrainSprites::load(&root, &mut images);
        for (index, mission) in CAMPAIGN_MISSIONS.iter().enumerate() {
            let level = load_mission_level(&root, index);
            let grid = TerrainGrid::from_level(&level);
            let mut world = World::new();
            let mut queue = CommandQueue::default();
            spawn_terrain(&mut Commands::new(&mut queue, &world), &art, &grid, &level);
            queue.apply(&mut world);
            let front_decor_z = world
                .query_filtered::<&Transform, With<TerrainPiece>>()
                .iter(&world)
                .map(|tf| tf.translation.z)
                .filter(|z| (Z_FOREGROUND_DOODADS - 1.0..Z_BRICK_EDGE).contains(z))
                .fold(f32::MIN, f32::max);
            assert!(
                front_decor_z < Z_HERO_TRUCK,
                "{}: decor at z {front_decor_z} covers the truck at z {Z_HERO_TRUCK}",
                mission.id
            );
        }
    }

    #[test]
    fn intro_heli_can_be_shot_down_releases_hero_and_crashes_into_ground() {
        use std::time::Duration;

        use bevy::time::TimeUpdateStrategy;

        use crate::assets::bro_defs::BROS;
        use crate::audio::Sfx;
        use crate::helicopter::strike_helicopters;
        use crate::player::{Bullet, Explosion, WreckBlast};
        use crate::terrain::TerrainHealth;
        use crate::vfx::{Breakable, VfxEvent};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )));
        let mut raw_terrain = vec![vec![0u8; 24]; 20];
        raw_terrain[0].fill(1);
        raw_terrain[1].fill(1);
        let level = LevelData {
            width: 24,
            height: 20,
            raw_back: vec![vec![0u8; 24]; 20],
            raw_terrain,
            ..Default::default()
        };
        let grid = TerrainGrid::from_level(&level);
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(grid);
        app.insert_resource(hp);
        app.init_resource::<crate::terrain::TerrainDirty>();
        app.add_message::<Explosion>();
        app.add_message::<EnemyExplosion>();
        app.add_message::<WreckBlast>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.add_systems(
            Update,
            (strike_helicopters, update_heli_and_portal_intro).chain(),
        );

        let hero = app
            .world_mut()
            .spawn(test_hidden_player(Vec2::new(160.0, 24.0)))
            .id();
        let heli_pos = Vec2::new(160.0, 120.0);
        app.world_mut().spawn((
            Sprite::default(),
            Transform::from_xyz(heli_pos.x, heli_pos.y + 34.0, Z_HELI),
            IntroHeli {
                pos: heli_pos,
                vel: Vec2::new(80.0, -40.0),
                target: Vec2::new(160.0, 118.0),
                phase: HeliDropPhase::Approaching,
                health: 3,
                timer: 0.0,
                rotor_time: 0.0,
                smoke: 0.0,
                spin_frame: 0,
                frame_time: 0.0,
                released: false,
                fx_spawned: false,
            },
        ));
        app.update();

        // Shoot the intro helicopter for 3 damage via a real Bullet through `strike_helicopters`.
        let heli_pos = app
            .world_mut()
            .query::<&IntroHeli>()
            .single(app.world())
            .unwrap()
            .pos;
        let mut pdef = BROS[0].projectile;
        pdef.damage = 3;
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::new(200.0, 0.0),
                life: 0.5,
                anim_time: 0.0,
                def: pdef,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(heli_pos.x + 4.0, heli_pos.y + 20.0, 0.0),
        ));
        app.update();

        // Helicopter enters Crashing and immediately releases the hidden hero so they aren't stranded.
        let heli_phase = app
            .world_mut()
            .query::<&IntroHeli>()
            .single(app.world())
            .unwrap()
            .phase;
        assert_eq!(heli_phase, HeliDropPhase::Crashing);
        assert!(
            !app.world().get::<PlayerIntro>(hero).unwrap().pending,
            "shooting down the drop-off heli before hover must release the hero"
        );
        assert_eq!(
            *app.world().get::<Visibility>(hero).unwrap(),
            Visibility::Inherited
        );

        // Step until the crashing helicopter slams into the ground and explodes into gibs.
        let mut saw_gibs = false;
        for _ in 0..180 {
            app.update();
            let vfx = app.world().resource::<Messages<VfxEvent>>();
            let mut reader = vfx.get_cursor();
            if reader.read(vfx).any(|e| {
                matches!(
                    e,
                    VfxEvent::DoodadGibs {
                        doodad: Breakable::Helicopter,
                        ..
                    }
                )
            }) {
                saw_gibs = true;
            }
            if app
                .world_mut()
                .query::<&IntroHeli>()
                .iter(app.world())
                .count()
                == 0
            {
                break;
            }
        }
        assert_eq!(
            app.world_mut()
                .query::<&IntroHeli>()
                .iter(app.world())
                .count(),
            0,
            "crashing intro helicopter must despawn on ground impact"
        );
        assert!(
            saw_gibs,
            "crashing intro helicopter must burst into Helicopter gibs"
        );
    }
}
