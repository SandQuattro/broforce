//! Level-start `HeroTransport` truck intro and bro release.
//!
//! Original `HeroTransport.Update` (tracked from `Assembly-CSharp.dll`):
//! - `SetStartPosition(target)` places the truck at `target.x - 24`; Level1a
//!   target is `(80, 168)`, so it starts at `(56, 168)`.
//! - While `enteringLevel`: every 0.0667 s it advances `PlayFrame(frame)`
//!   (even/odd texture halves), eases `xI` toward 130 and moves `x += xI*t`.
//! - When `x > destinationX`: snaps to `80`, stops entering, plays frame 0.
//! - Next update `ReleaseBros` drops the hero out: `(x + 16 + i*8, y + 24)` if
//!   `y >= 0` else y=64, `xI = 60`, `yI = 360 + Random.value * 70`,
//!   `actionState = Jumping`, then the hero is enabled.
//! - The announcer then plays one of the `SoundHolderAnnouncer.go` clips
//!   (`go`, `lets go`, `lets go 2`, `go go go`, `go go go 2`).

use bevy::audio::{AudioPlayer, AudioSource, PlaybackSettings};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::{L1TerrainSprites, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::extraction::{ExtractionSprites, Z_HELI};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Action, Player, PlayerBubble, PlayerIntro, SPRITE_OFFSET_Y};
use crate::terrain::{OneWayPlatform, OneWayPlatforms, TerrainGrid, Z_FOREGROUND_DOODADS};
use crate::vfx::{DistortionWaves, VfxEvent, emit_vfx};

const MAX_DT: f32 = 0.0334;
/// `Truck` renders at Unity z 15, in front of trees (45) and bushes (43.5).
/// Decor sprites add a per-sprite z step that grows with the level size, so the
/// truck needs a wide gap above `Z_FOREGROUND_DOODADS`, not a fraction of a unit.
const TRUCK_Z: f32 = Z_FOREGROUND_DOODADS + 8.0;
const PORTAL_Z: f32 = Z_FOREGROUND_DOODADS + 1.2;
const HELI_FRAME_W: f32 = 96.0;
const HELI_FRAME_H: f32 = 64.0;
const HELI_ROTOR_W: f32 = 96.0;
const HELI_ROTOR_H: f32 = 16.0;
const HELI_ROTOR_TIME: f32 = 0.0167;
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

/// Resolves `IntroMode` from `BF_INTRO` override or `LevelMeta::spawn_mode`
/// (`HeroSpawnMode`: `0 = Auto`, `1 = Truck`, `2 = Helicopter`, `3 = Portal`, `4 = SpawnPoint`).
pub fn resolve_intro_mode(spawn_mode: u8, grid: &TerrainGrid, destination: Vec2) -> IntroMode {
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
        4 => IntroMode::Instant,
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
}

/// `Helicopter.DropOffHeliInstance`: flies in from upper-left to `destination + (0, 70)`,
/// hovers briefly while releasing the hero off the dangling rope ladder, then climbs away!
#[derive(Component)]
pub struct IntroHeli {
    pub pos: Vec2,
    pub vel: Vec2,
    pub target: Vec2,
    pub phase: HeliDropPhase,
    pub timer: f32,
    pub rotor_time: f32,
    pub released: bool,
    pub fx_spawned: bool,
}

#[derive(Component)]
pub struct IntroHeliTopRotor;

#[derive(Component)]
pub struct IntroHeliTailRotor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalPhase {
    Opening,
    Closing,
}

/// `HeroLevelEnterPortal` + `HellEndPortal`: swirling crimson/pentagram Hell
/// portal that opens with crackling lightning, launches the hero out (`vx = 60, vy = 360..430`),
/// and collapses back into the void.
#[derive(Component)]
pub struct IntroPortal {
    pub pos: Vec2,
    pub phase: PortalPhase,
    pub timer: f32,
    pub scale: f32,
    pub zap_timer: f32,
    pub released: bool,
    pub fx_spawned: bool,
}

#[derive(Component)]
pub struct IntroPortalLayer {
    pub spin_speed: f32,
    pub base_scale: f32,
    pub is_lightning: bool,
}

#[derive(Component)]
pub struct IntroPortalRing {
    pub life: f32,
    pub max_life: f32,
}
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

/// Kinetic horizontal speed-lines streaking across the screen while the
/// `HeroTransport` truck enters and launches the hero into Mission 1!
#[derive(Component)]
pub struct IntroSpeedLine {
    pub speed: f32,
    pub life: f32,
    pub max_life: f32,
    pub base_alpha: f32,
}

#[derive(Component)]
pub struct IntroTruck {
    pub x: f32,
    pub y: f32,
    pub x_vel: f32,
    pub y_vel: f32,
    pub destination_x: f32,
    pub entering: bool,
    pub frame_counter: f32,
    pub frame: i32,
    pub released: bool,
    pub fx_spawned: bool,
    pub even: Handle<Image>,
    pub odd: Handle<Image>,
}

/// Exact `layer 15: Platform` `BoxCollider`s on the original `HeroTransport`
/// (`Truck`) prefab relative to `(truck.x, truck.y)`:
/// - Canopy / bed roof: local `(10, 31)`, collider center `(0, -8)` size `(50, 48)` -> `x in [-15, 35], top = +47`
/// - Cab roof: local `(-27.5, 31)`, collider center `(0, -8)` size `(25, 42)` -> `x in [-40, -15], top = +44`
/// - Rear tailgate: local `(34.3, 15.3)`, scale `(0.511, 0.300)`, collider center `(0, -8)` size `(50, 48)` -> `x in [21.525, 47.075], top = +20.1`
pub fn truck_platforms(x: f32, y: f32) -> [OneWayPlatform; 3] {
    [
        OneWayPlatform {
            min_x: x - 15.0,
            max_x: x + 35.0,
            top: y + 47.0,
        },
        OneWayPlatform {
            min_x: x - 40.0,
            max_x: x - 15.0,
            top: y + 44.0,
        },
        OneWayPlatform {
            min_x: x + 21.525,
            max_x: x + 47.075,
            top: y + 20.1,
        },
    ]
}

/// Probes ground height under the truck at the 5 original `HeroTransport.GetGroundHeight`
/// sample offsets (`-32, -16, 0, +16, +32`), returning the highest solid tile top
/// at or below `y + 6`.
fn truck_ground_height(grid: &TerrainGrid, x: f32, y: f32) -> f32 {
    let mut best = -200.0_f32;
    let start_row = (((y + 6.0) + 8.0) / 16.0).floor() as i32;
    let min_row = (start_row - 6).max(0);
    for dx in [-32.0_f32, -16.0, 0.0, 16.0, 32.0] {
        let col = ((x + dx + 8.0) / 16.0).floor() as i32;
        for row in (min_row..=start_row).rev() {
            if grid.is_solid(col, row) {
                let top = row as f32 * 16.0 + 8.0;
                if top <= y + 6.0 {
                    best = best.max(top);
                    break;
                }
            }
        }
    }
    best
}

#[derive(Resource)]
pub struct GoClips {
    pub clips: Vec<Handle<AudioSource>>,
    rng: u32,
}

impl GoClips {
    pub fn new(asset_server: &AssetServer) -> Self {
        let clips = (0..5)
            .map(|i| asset_server.load(format!("local/audio/announcer_go_{i}.wav")))
            .collect();
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u32)
            .unwrap_or(0x4252_4F46);
        Self {
            clips,
            rng: seed | 1,
        }
    }

    fn unit(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.rng >> 8) as f32) / ((1u32 << 24) as f32)
    }
}

/// Spawns the level-start transport matching `HeroSpawnMode` (`Truck`,
/// `Helicopter` drop-off, swirling `Hell` `Portal`, or `Instant` spawn point).
#[allow(clippy::too_many_arguments)]
pub fn spawn_intro_for_level(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    heli_art: Option<&ExtractionSprites>,
    images: &mut Assets<Image>,
    go: GoClips,
    grid: &TerrainGrid,
    spawn_mode: u8,
    destination: Vec2,
) {
    match resolve_intro_mode(spawn_mode, grid, destination) {
        IntroMode::Truck => spawn_intro(commands, art, go, destination),
        IntroMode::Helicopter => {
            if let Some(ha) = heli_art {
                spawn_heli_intro(commands, ha, go, destination);
            } else {
                spawn_intro(commands, art, go, destination);
            }
        }
        IntroMode::Portal => spawn_portal_intro(commands, images, go, destination),
        IntroMode::Instant => {
            commands.insert_resource(OneWayPlatforms(Vec::new()));
            commands.insert_resource(go);
            commands.spawn((
                Transform::from_xyz(destination.x, destination.y, PORTAL_Z),
                IntroPortal {
                    pos: destination,
                    phase: PortalPhase::Closing,
                    timer: 0.01,
                    scale: 0.0,
                    zap_timer: 9.0,
                    released: false,
                    fx_spawned: true,
                },
            ));
        }
    }
}

fn spawn_heli_intro(
    commands: &mut Commands,
    ha: &ExtractionSprites,
    go: GoClips,
    destination: Vec2,
) {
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
                timer: 0.0,
                rotor_time: 0.0,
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
            ));
        }
    });
    commands.insert_resource(OneWayPlatforms(Vec::new()));
    commands.insert_resource(go);
}

fn load_portal_img(root: &std::path::Path, rel: &str, images: &mut Assets<Image>) -> Handle<Image> {
    match read_rgba_file(&root.join(rel)) {
        Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, true)),
        Err(_) => images.add(rgba_to_image(2, 2, [220, 40, 30, 220].repeat(4), true)),
    }
}

fn spawn_portal_intro(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    go: GoClips,
    destination: Vec2,
) {
    let root_dir = local_assets_dir();
    let glow = load_portal_img(&root_dir, "biomes/portal/glow.rgba", images);
    let tendrils = load_portal_img(&root_dir, "biomes/portal/tendrils.rgba", images);
    let penta = load_portal_img(&root_dir, "biomes/portal/penta_mask.rgba", images);
    let dot = load_portal_img(&root_dir, "biomes/portal/dot.rgba", images);
    let lightning = load_portal_img(&root_dir, "biomes/portal/lightning.rgba", images);

    let center = Vec2::new(destination.x, destination.y + 34.0);
    let parent = commands
        .spawn((
            Transform::from_xyz(center.x, center.y, PORTAL_Z),
            Visibility::Inherited,
            IntroPortal {
                pos: center,
                phase: PortalPhase::Opening,
                timer: 1.35,
                scale: 0.05,
                zap_timer: 0.22,
                released: false,
                fx_spawned: false,
            },
        ))
        .id();
    commands.entity(parent).with_children(|p| {
        p.spawn((
            Sprite {
                image: glow,
                color: Color::srgba(0.95, 0.16, 0.10, 0.85),
                custom_size: Some(Vec2::splat(112.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.01).with_scale(Vec3::splat(0.05)),
            IntroPortalLayer {
                spin_speed: 1.1,
                base_scale: 1.0,
                is_lightning: false,
            },
        ));
        p.spawn((
            Sprite {
                image: tendrils,
                color: Color::srgba(1.0, 0.34, 0.12, 0.90),
                custom_size: Some(Vec2::splat(88.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.02).with_scale(Vec3::splat(0.05)),
            IntroPortalLayer {
                spin_speed: -2.9,
                base_scale: 1.0,
                is_lightning: false,
            },
        ));
        p.spawn((
            Sprite {
                image: penta,
                color: Color::srgba(1.0, 0.72, 0.22, 0.92),
                custom_size: Some(Vec2::splat(72.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.03).with_scale(Vec3::splat(0.05)),
            IntroPortalLayer {
                spin_speed: 1.8,
                base_scale: 1.0,
                is_lightning: false,
            },
        ));
        p.spawn((
            Sprite {
                image: dot,
                color: Color::srgba(1.0, 0.95, 0.72, 0.95),
                custom_size: Some(Vec2::splat(30.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.04).with_scale(Vec3::splat(0.05)),
            IntroPortalLayer {
                spin_speed: -4.2,
                base_scale: 1.0,
                is_lightning: false,
            },
        ));
        p.spawn((
            Sprite {
                image: lightning,
                color: Color::srgba(1.0, 0.92, 0.80, 0.0),
                custom_size: Some(Vec2::splat(118.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.05).with_scale(Vec3::splat(0.05)),
            IntroPortalLayer {
                spin_speed: 0.7,
                base_scale: 1.0,
                is_lightning: true,
            },
        ));
    });
    commands.insert_resource(OneWayPlatforms(Vec::new()));
    commands.insert_resource(go);
}

/// Spawns the truck at `destination - (24, 0)` and installs the Go audio clips.
/// `destination` comes dynamically from `LevelData::truck_start()` (`Map.FindStartLocation`).
pub fn spawn_intro(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    go: GoClips,
    destination: Vec2,
) {
    let (Some(even), Some(odd)) = (&art.truck, &art.truck_odd) else {
        return;
    };
    let x = destination.x - 24.0;
    let y = destination.y;
    commands.spawn((
        Sprite {
            image: even.image.clone(),
            custom_size: Some(even.size),
            ..default()
        },
        Transform::from_xyz(x + even.center.x, y + even.center.y, TRUCK_Z),
        IntroTruck {
            x,
            y,
            x_vel: 0.0,
            y_vel: 0.0,
            destination_x: destination.x,
            entering: true,
            frame_counter: 0.0,
            frame: 0,
            released: false,
            fx_spawned: false,
            even: even.image.clone(),
            odd: odd.image.clone(),
        },
    ));
    commands.insert_resource(OneWayPlatforms(truck_platforms(x, y).to_vec()));
    commands.insert_resource(go);
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_intro(
    time: Res<Time>,
    mut commands: Commands,
    mut go: ResMut<GoClips>,
    mut images: Option<ResMut<Assets<Image>>>,
    grid: Option<Res<TerrainGrid>>,
    mut platforms: Option<ResMut<OneWayPlatforms>>,
    cutscene: Option<Res<crate::cutscene::CutsceneState>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut swipes: Query<
        (Entity, &mut IntroSwipe, &mut Transform),
        (Without<IntroTruck>, Without<Player>),
    >,
    mut lines: Query<
        (Entity, &mut IntroSpeedLine, &mut Transform, &mut Sprite),
        (Without<IntroTruck>, Without<IntroSwipe>, Without<Player>),
    >,
    mut set: ParamSet<(
        Query<(&mut IntroTruck, &mut Sprite, &mut Transform)>,
        Query<(
            &mut PlayerIntro,
            &mut Player,
            &mut Transform,
            &mut Visibility,
        )>,
        Query<(&mut PlayerBubble, &mut Visibility), Without<Player>>,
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

    // Step kinetic horizontal speed-lines racing across the screen on truck launch!
    for (ent, mut ln, mut tf, mut sp) in &mut lines {
        ln.life -= t;
        if ln.life <= 0.0 {
            commands.entity(ent).try_despawn();
            continue;
        }
        tf.translation.x += ln.speed * t;
        if tf.translation.x > 300.0 {
            tf.translation.x -= 600.0;
        }
        let fade = (ln.life / (ln.max_life * 0.45)).clamp(0.0, 1.0);
        sp.color = Color::srgba(1.0, 1.0, 1.0, ln.base_alpha * fade);
    }

    let mut release: Option<(f32, f32)> = None;
    let mut spawn_fx = false;
    {
        let mut truck_q = set.p0();
        let Ok((mut truck, mut sprite, mut tf)) = truck_q.single_mut() else {
            return;
        };
        if truck.entering && !truck.fx_spawned {
            truck.fx_spawned = true;
            spawn_fx = true;
        }
        if truck.entering {
            truck.frame_counter += t;
            while truck.frame_counter > 0.0667 {
                truck.frame_counter -= 0.0667;
                truck.frame += 1;
                sprite.image = if truck.frame % 2 == 0 {
                    truck.even.clone()
                } else {
                    truck.odd.clone()
                };
            }
            let k = (t * 10.0).min(1.0);
            truck.x_vel += (130.0 - truck.x_vel) * k;
            truck.x += truck.x_vel * t;
            if truck.x > truck.destination_x {
                truck.x = truck.destination_x;
                truck.entering = false;
                truck.frame = 0;
                sprite.image = truck.even.clone();
            }
        }
        if !truck.entering
            && let Some(g) = grid.as_deref()
        {
            let gh = truck_ground_height(g, truck.x, truck.y);
            if truck.y > gh + 0.1 || truck.y_vel < 0.0 {
                // `HeroTransport.RunFalling`: gravity 700 px/s^2.
                truck.y_vel = (truck.y_vel - 700.0 * t).max(-520.0);
                truck.y += truck.y_vel * t;
                if truck.y <= gh {
                    truck.y = gh;
                    truck.y_vel = 0.0;
                }
            }
        }
        tf.translation.x = truck.x + 2.0;
        tf.translation.y = truck.y + 31.0;
        if let Some(plats) = platforms.as_deref_mut() {
            plats.0.clear();
            plats
                .0
                .extend_from_slice(&truck_platforms(truck.x, truck.y));
        }
        if !truck.entering && !truck.released {
            truck.released = true;
            release = Some((truck.x + 16.0, truck.y + 24.0));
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
            // 14 crisp horizontal racing speed-lines across the viewport during
            // truck entry & hero launch!
            for i in 0..14 {
                let f = i as f32;
                let y = -98.0 + (f * 15.3);
                let x = -280.0 + ((i * 79) % 520) as f32;
                let len = 46.0 + ((i * 37) % 74) as f32;
                let thick = if i % 3 == 0 { 2.4 } else { 1.4 };
                let speed = 520.0 + ((i * 53) % 340) as f32;
                let alpha = if i % 2 == 0 { 0.72 } else { 0.48 };
                let life = 0.78 + (i % 4) as f32 * 0.07;
                p.spawn((
                    Sprite {
                        image: white.clone(),
                        color: Color::srgba(1.0, 1.0, 1.0, alpha),
                        custom_size: Some(Vec2::new(len, thick)),
                        ..default()
                    },
                    Transform::from_xyz(x, y, 540.0 + f * 0.01),
                    IntroSpeedLine {
                        speed,
                        life,
                        max_life: life,
                        base_alpha: alpha,
                    },
                ));
            }
        });
    }

    if let Some((rx, ry)) = release {
        let bump = go.unit() * 70.0;
        {
            let mut player_q = set.p1();
            let Ok((mut intro, mut player, mut tf, mut vis)) = player_q.single_mut() else {
                return;
            };
            if intro.pending {
                intro.pending = false;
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
                    tf.translation.x = rx;
                    tf.translation.y = ry + SPRITE_OFFSET_Y;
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
        // ReactionBubble starts fresh when the hero is released.
        for (mut bubble, mut vis) in set.p2().iter_mut() {
            bubble.counter = 0.0;
            *vis = Visibility::Inherited;
        }
        if !go.clips.is_empty() {
            let idx = ((go.unit() * go.clips.len() as f32) as usize).min(go.clips.len() - 1);
            commands.spawn((
                AudioPlayer::new(go.clips[idx].clone()),
                PlaybackSettings::DESPAWN,
            ));
        }
    }
}

#[derive(SystemParam)]
pub struct IntroFx<'w> {
    pub images: Option<ResMut<'w, Assets<Image>>>,
    pub cutscene: Option<Res<'w, crate::cutscene::CutsceneState>>,
    pub distortion: Option<ResMut<'w, DistortionWaves>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
}

/// Steps `HeroSpawnMode::Helicopter` (`IntroHeli`) and `HeroSpawnMode::Portal`
/// (`IntroPortal`) intro sequences alongside `update_intro`.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_heli_and_portal_intro(
    time: Res<Time>,
    mut commands: Commands,
    mut go: ResMut<GoClips>,
    mut fx: IntroFx,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut heli_q: Query<
        (Entity, &mut IntroHeli, &mut Transform),
        (
            Without<IntroHeliTopRotor>,
            Without<IntroHeliTailRotor>,
            Without<IntroPortal>,
            Without<IntroPortalLayer>,
            Without<IntroPortalRing>,
            Without<Player>,
        ),
    >,
    mut top_rotor_q: Query<
        &mut Sprite,
        (
            With<IntroHeliTopRotor>,
            Without<IntroHeliTailRotor>,
            Without<IntroPortalLayer>,
            Without<IntroPortalRing>,
        ),
    >,
    mut tail_rotor_q: Query<
        &mut Transform,
        (
            With<IntroHeliTailRotor>,
            Without<IntroHeli>,
            Without<IntroPortal>,
            Without<IntroPortalLayer>,
            Without<IntroPortalRing>,
            Without<Player>,
        ),
    >,
    mut portal_q: Query<
        (Entity, &mut IntroPortal),
        (
            Without<IntroHeli>,
            Without<IntroPortalLayer>,
            Without<IntroPortalRing>,
            Without<Player>,
        ),
    >,
    mut portal_layers_q: Query<
        (&IntroPortalLayer, &mut Transform, &mut Sprite),
        (
            Without<IntroHeli>,
            Without<IntroHeliTailRotor>,
            Without<IntroPortal>,
            Without<IntroPortalRing>,
            Without<Player>,
        ),
    >,
    mut ring_q: Query<
        (Entity, &mut IntroPortalRing, &mut Transform, &mut Sprite),
        (
            Without<IntroHeli>,
            Without<IntroHeliTailRotor>,
            Without<IntroPortal>,
            Without<IntroPortalLayer>,
            Without<Player>,
        ),
    >,
    mut player_q: Query<
        (
            &mut PlayerIntro,
            &mut Player,
            &mut Transform,
            &mut Visibility,
        ),
        (
            Without<IntroHeli>,
            Without<IntroHeliTailRotor>,
            Without<IntroPortal>,
            Without<IntroPortalLayer>,
            Without<IntroPortalRing>,
        ),
    >,
    mut bubble_q: Query<(&mut PlayerBubble, &mut Visibility), Without<Player>>,
) {
    if fx.cutscene.as_deref().is_some_and(|c| c.active) {
        return;
    }
    let t = time.delta_secs().clamp(0.0, MAX_DT);

    // Step expanding portal release shockwave ring.
    for (ent, mut ring, mut tf, mut sp) in &mut ring_q {
        ring.life -= t;
        if ring.life <= 0.0 {
            commands.entity(ent).try_despawn();
            continue;
        }
        let prog = 1.0 - (ring.life / ring.max_life).clamp(0.0, 1.0);
        tf.scale = Vec3::splat(0.35 + prog * 1.45);
        sp.color.set_alpha((1.0 - prog) * 0.9);
    }

    let mut spawn_fx = false;
    let mut release: Option<(Vec2, Vec2)> = None;

    // --- Helicopter Drop-Off (`Helicopter.cs` DropOffHeliInstance) ---
    for (ent, mut heli, mut tf) in &mut heli_q {
        if !heli.fx_spawned {
            heli.fx_spawned = true;
            spawn_fx = true;
        }
        heli.rotor_time += t;
        let rotor_frame = ((heli.rotor_time / HELI_ROTOR_TIME) as usize) % 4;
        for mut sp in &mut top_rotor_q {
            sp.rect = Some(Rect::new(
                rotor_frame as f32 * HELI_ROTOR_W,
                0.0,
                (rotor_frame + 1) as f32 * HELI_ROTOR_W,
                HELI_ROTOR_H,
            ));
        }
        for mut rtf in &mut tail_rotor_q {
            rtf.rotate_z(-HELI_TAIL_SPIN * t);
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
        }
        tf.translation.x = heli.pos.x;
        if heli.phase != HeliDropPhase::Hovering {
            tf.translation.y = heli.pos.y + 34.0;
        }
    }

    // --- Hell Portal Entry (`HeroLevelEnterPortal.cs` + `HellEndPortal.cs`) ---
    for (ent, mut portal) in &mut portal_q {
        if !portal.fx_spawned {
            portal.fx_spawned = true;
            spawn_fx = true;
            if let Some(dw) = fx.distortion.as_deref_mut() {
                dw.spawn_noisy_wobble(portal.pos);
            }
        }
        let mut zap_flash = false;
        match portal.phase {
            PortalPhase::Opening => {
                portal.timer -= t;
                portal.scale = (portal.scale + t * 2.2).min(1.0);
                portal.zap_timer -= t;
                if portal.zap_timer <= 0.0 {
                    portal.zap_timer = 0.34;
                    zap_flash = true;
                    emit_sfx(&mut fx.sfx, Sfx::Electric);
                    emit_vfx(&mut fx.vfx, VfxEvent::FlamePuff { pos: portal.pos });
                }
                if portal.timer <= 0.0 {
                    portal.phase = PortalPhase::Closing;
                    portal.timer = 0.85;
                    if !portal.released {
                        portal.released = true;
                        let bump = go.unit() * 70.0;
                        release = Some((
                            Vec2::new(portal.pos.x, portal.pos.y - 16.0),
                            Vec2::new(60.0, 360.0 + bump),
                        ));
                        emit_sfx(&mut fx.sfx, Sfx::Explosion);
                        if let Some(dw) = fx.distortion.as_deref_mut() {
                            dw.spawn_noisy_wobble(portal.pos);
                        }
                        if let Some(imgs) = fx.images.as_deref_mut() {
                            let ring_img = load_portal_img(
                                &local_assets_dir(),
                                "biomes/portal/explode_ring.rgba",
                                imgs,
                            );
                            commands.spawn((
                                Sprite {
                                    image: ring_img,
                                    color: Color::srgba(1.0, 0.45, 0.15, 0.9),
                                    custom_size: Some(Vec2::splat(96.0)),
                                    ..default()
                                },
                                Transform::from_xyz(portal.pos.x, portal.pos.y, PORTAL_Z + 0.2),
                                IntroPortalRing {
                                    life: 0.38,
                                    max_life: 0.38,
                                },
                            ));
                        }
                    }
                }
            }
            PortalPhase::Closing => {
                if !portal.released {
                    // `IntroMode::Instant` releases immediately on first tick.
                    portal.released = true;
                    release = Some((portal.pos, Vec2::ZERO));
                }
                portal.timer -= t;
                portal.scale = (portal.scale - t * 1.45).max(0.0);
                if portal.timer <= 0.0 {
                    commands.entity(ent).try_despawn();
                    continue;
                }
            }
        }
        let pulse = 1.0 + (time.elapsed_secs() * 9.0).sin() * 0.05;
        for (layer, mut ltf, mut lsp) in &mut portal_layers_q {
            ltf.rotate_z(layer.spin_speed * t);
            ltf.scale = Vec3::splat((portal.scale * layer.base_scale * pulse).max(0.001));
            if layer.is_lightning {
                if zap_flash {
                    lsp.color.set_alpha(0.95);
                } else {
                    let a = (lsp.color.alpha() - t * 3.8).max(0.0);
                    lsp.color.set_alpha(a);
                }
            }
        }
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
            for i in 0..10 {
                let f = i as f32;
                let y = -90.0 + (f * 19.5);
                let x = -280.0 + ((i * 89) % 520) as f32;
                let len = 42.0 + ((i * 37) % 68) as f32;
                let speed = 500.0 + ((i * 53) % 300) as f32;
                let alpha = if i % 2 == 0 { 0.65 } else { 0.42 };
                let life = 0.72 + (i % 4) as f32 * 0.06;
                p.spawn((
                    Sprite {
                        image: white.clone(),
                        color: Color::srgba(1.0, 1.0, 1.0, alpha),
                        custom_size: Some(Vec2::new(len, 1.8)),
                        ..default()
                    },
                    Transform::from_xyz(x, y, 540.0 + f * 0.01),
                    IntroSpeedLine {
                        speed,
                        life,
                        max_life: life,
                        base_alpha: alpha,
                    },
                ));
            }
        });
    }

    if let Some((rpos, rvel)) = release {
        if let Ok((mut intro, mut player, mut tf, mut vis)) = player_q.single_mut()
            && intro.pending
        {
            intro.pending = false;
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
        for (mut bubble, mut vis) in &mut bubble_q {
            bubble.counter = 0.0;
            *vis = Visibility::Inherited;
        }
        if !go.clips.is_empty() {
            let idx = ((go.unit() * go.clips.len() as f32) as usize).min(go.clips.len() - 1);
            commands.spawn((
                AudioPlayer::new(go.clips[idx].clone()),
                PlaybackSettings::DESPAWN,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::{Player, PlayerIntro};

    #[test]
    fn truck_drives_in_and_releases_hero_from_truck() {
        use std::time::Duration;
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(GoClips {
            clips: vec![],
            rng: 1,
        });
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_intro,
            )
                .chain(),
        );
        let truck = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::default(),
                IntroTruck {
                    x: TARGET_X - 24.0,
                    y: START_Y,
                    x_vel: 0.0,
                    y_vel: 0.0,
                    destination_x: TARGET_X,
                    entering: true,
                    frame_counter: 0.0,
                    frame: 0,
                    released: false,
                    fx_spawned: true,
                    even: Handle::default(),
                    odd: Handle::default(),
                },
            ))
            .id();
        let spawn = Vec2::new(144.0, 176.0);
        let player = app
            .world_mut()
            .spawn((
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
            ))
            .id();
        let mut released_at = None;
        for frame in 0..90 {
            app.update();
            let p = app.world().entity(player).get::<Player>().unwrap();
            if p.action == Action::Air {
                released_at = Some(frame);
                break;
            }
        }
        let frame = released_at.expect("hero released from truck");
        assert!(frame > 5 && frame < 40, "release frame={frame}");
        let intro = app.world().entity(truck).get::<IntroTruck>().unwrap();
        assert!(!intro.entering);
        assert!(intro.released);
        assert!((intro.x - TARGET_X).abs() < 0.01);
        let p = app.world().entity(player).get::<Player>().unwrap();
        assert!(!p.grounded);
        assert_eq!(p.action, Action::Air);
        assert!((p.vel.x - 60.0).abs() < 0.01);
        assert!((360.0..=430.0).contains(&p.vel.y));
        assert_eq!(
            *app.world().entity(player).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );
        let tf = app.world().entity(player).get::<Transform>().unwrap();
        assert!((tf.translation.x - (TARGET_X + 16.0)).abs() < 0.01);
        assert!((tf.translation.y - (START_Y + 24.0 + SPRITE_OFFSET_Y)).abs() < 0.01);
    }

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
        app.insert_resource(OneWayPlatforms(truck_platforms(TARGET_X, START_Y).to_vec()));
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
        assert_eq!(resolve_intro_mode(0, &grid, dest), IntroMode::Truck);
        assert_eq!(resolve_intro_mode(2, &grid, dest), IntroMode::Helicopter);
        assert_eq!(resolve_intro_mode(3, &grid, dest), IntroMode::Portal);

        // Break a chasm at col 2 -> Helicopter!
        grid.cells[3][2] = 0;
        assert!(should_arrive_by_heli(&grid, dest));
        assert_eq!(resolve_intro_mode(0, &grid, dest), IntroMode::Helicopter);

        // Restore road, place blocking wall at col 3, row 4 -> Helicopter!
        grid.cells[3][2] = 1;
        grid.cells[4][3] = 2;
        assert!(should_arrive_by_heli(&grid, dest));
    }

    fn test_hidden_player(spawn: Vec2) -> (Sprite, Transform, Visibility, PlayerIntro, Player) {
        (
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
        app.insert_resource(GoClips {
            clips: vec![],
            rng: 7,
        });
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
                    timer: 0.0,
                    rotor_time: 0.0,
                    released: false,
                    fx_spawned: true,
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
            if !app
                .world()
                .entity(player)
                .get::<PlayerIntro>()
                .unwrap()
                .pending
            {
                released = true;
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
    }

    #[test]
    fn portal_intro_opens_launches_hero_and_closes() {
        use std::time::Duration;
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(GoClips {
            clips: vec![],
            rng: 13,
        });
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
        let center = Vec2::new(160.0, 140.0);
        let portal = app
            .world_mut()
            .spawn((
                Transform::from_xyz(center.x, center.y, PORTAL_Z),
                IntroPortal {
                    pos: center,
                    phase: PortalPhase::Opening,
                    timer: 1.0,
                    scale: 0.05,
                    zap_timer: 0.3,
                    released: false,
                    fx_spawned: true,
                },
            ))
            .id();
        let player = app
            .world_mut()
            .spawn(test_hidden_player(Vec2::new(160.0, 104.0)))
            .id();
        for _ in 0..160 {
            app.update();
        }
        assert!(
            !app.world()
                .entity(player)
                .get::<PlayerIntro>()
                .unwrap()
                .pending,
            "portal intro must release hero"
        );
        let p = app.world().entity(player).get::<Player>().unwrap();
        assert_eq!(p.action, Action::Air);
        assert!((p.vel.x - 60.0).abs() < 0.01);
        assert!((360.0..=430.0).contains(&p.vel.y));
        assert!(
            app.world().get_entity(portal).is_err(),
            "portal must close and despawn after releasing hero"
        );
    }

    #[test]
    fn truck_and_portal_draw_in_front_of_every_level_decor_sprite() {
        use crate::level::{CAMPAIGN_MISSIONS, load_mission_level};
        use crate::terrain::{TerrainPiece, Z_TERRAIN, spawn_terrain};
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
                .filter(|z| (Z_FOREGROUND_DOODADS - 1.0..Z_TERRAIN).contains(z))
                .fold(f32::MIN, f32::max);
            for (name, z) in [("truck", TRUCK_Z), ("portal", PORTAL_Z)] {
                assert!(
                    front_decor_z < z,
                    "{}: decor at z {front_decor_z} covers the {name} at z {z}",
                    mission.id
                );
            }
        }
    }
}
