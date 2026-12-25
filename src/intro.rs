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
use bevy::prelude::*;

use crate::assets::{L1TerrainSprites, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::parallax::ParallaxCamera;
use crate::player::{Action, Player, PlayerBubble, PlayerIntro, SPRITE_OFFSET_Y};
use crate::terrain::{OneWayPlatform, OneWayPlatforms, TerrainGrid, Z_FOREGROUND_DOODADS};

const MAX_DT: f32 = 0.0334;
const TRUCK_Z: f32 = Z_FOREGROUND_DOODADS - 0.4;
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
}
