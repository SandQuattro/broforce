use std::f32::consts::TAU;

use bevy::{camera::ScalingMode, prelude::*};

use crate::{
    assets::GameSprites,
    constants::{
        GRAVITY, PIXEL_SCALE, TILE_SIZE, WINDOW_HEIGHT, WINDOW_WIDTH, Z_BACKWALL, Z_FX, Z_TILES,
    },
    entities::{Simulation, bro::Player},
    game_state::{GameProgress, GameState, LevelEntity},
    profile::UserProfile,
    world::{LevelWorld, tilemap::TileKind},
};

const MAX_DECALS: usize = 160;

pub struct JuicePlugin;

impl Plugin for JuicePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Hitstop>()
            .init_resource::<ScreenShake>()
            .add_systems(Startup, setup_camera)
            .add_systems(PreUpdate, tick_hitstop)
            .add_systems(
                Update,
                (animate_particles, cap_decals)
                    .before(Simulation)
                    .run_if(not(in_state(GameState::Paused)))
                    .run_if(not(in_state(GameState::MainMenu))),
            )
            .add_systems(
                PostUpdate,
                follow_player.before(TransformSystems::Propagate),
            );
    }
}

#[derive(Resource, Default)]
pub struct Hitstop(f32);

impl Hitstop {
    pub fn trigger(&mut self, seconds: f32) {
        self.0 = self.0.max(seconds);
    }

    pub fn is_active(&self) -> bool {
        self.0 > 0.0
    }
}

fn tick_hitstop(time: Res<Time>, mut stop: ResMut<Hitstop>) {
    stop.0 = (stop.0 - time.delta_secs()).max(0.0);
}

#[derive(Resource, Default)]
pub struct ScreenShake(f32);

impl ScreenShake {
    pub fn add_trauma(&mut self, amount: f32) {
        self.0 = (self.0 + amount).min(1.0);
    }
}

const VIEW_HEIGHT: f32 = WINDOW_HEIGHT as f32 / PIXEL_SCALE;

fn setup_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: VIEW_HEIGHT,
            },
            ..OrthographicProjection::default_2d()
        }),
        Msaa::Off,
    ));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn follow_player(
    time: Res<Time>,
    world: Res<LevelWorld>,
    profile: Option<Res<UserProfile>>,
    mut shake: ResMut<ScreenShake>,
    mut stop: ResMut<Hitstop>,
    mut center: Local<Vec2>,
    player: Single<(Ref<Player>, &Transform)>,
    camera: Single<(&Camera, &mut Transform), Without<Player>>,
) {
    let (player, transform) = player.into_inner();
    let (camera, mut view) = camera.into_inner();
    let viewport = camera
        .physical_viewport_size()
        .unwrap_or(UVec2::new(WINDOW_WIDTH, WINDOW_HEIGHT))
        .as_vec2();
    let scale = viewport.y.max(1.0) / VIEW_HEIGHT;
    let half_width = viewport.x * 0.5 / scale;
    let pos = transform.translation.truncate();
    let target = if player.climbing_rope {
        // Leave the burning base visible behind the helicopter.
        pos - Vec2::new(half_width * 0.54, 18.0)
    } else {
        let map_width = world.map.width as f32 * TILE_SIZE;
        let edge = half_width.min(map_width * 0.5);
        let lead = player.facing * (half_width * 0.26).min(54.0);
        Vec2::new(
            (pos.x + lead).clamp(edge, map_width - edge),
            (pos.y + 4.0).max(VIEW_HEIGHT * 0.5),
        )
    };

    // Never feed the shake offset back into the camera's tracking position.
    if player.is_added() {
        *center = target;
        shake.0 = 0.0;
        stop.0 = 0.0;
    } else if (pos - *center)
        .abs()
        .cmpgt(Vec2::new(half_width, VIEW_HEIGHT * 0.5))
        .any()
    {
        *center = target;
    } else {
        *center = center.lerp(target, 1.0 - (-7.0 * time.delta_secs()).exp());
    }
    let t = time.elapsed_secs();
    let shake_enabled = profile.as_deref().map(|p| p.screen_shake).unwrap_or(true);
    let jitter = if shake_enabled {
        Vec2::new((t * 113.0).sin(), (t * 151.0).cos()) * shake.0 * (2.0 + 4.0 * shake.0)
    } else {
        Vec2::ZERO
    };
    shake.0 = (shake.0 - 3.2 * time.delta_secs()).max(0.0);
    view.translation = (((*center + jitter) * scale).round() / scale).extend(view.translation.z);
}

#[derive(Component)]
pub struct Particle {
    velocity: Vec2,
    gravity: f32,
    age: f32,
    lifetime: f32,
    growth: f32,
    angular_vel: f32,
    drag: f32,
    fade_start: f32,
}

impl Particle {
    fn new(velocity: Vec2, lifetime: f32, gravity: f32, growth: f32) -> Self {
        Self {
            velocity,
            gravity,
            age: 0.0,
            lifetime,
            growth,
            angular_vel: 0.0,
            drag: 0.0,
            fade_start: 0.35,
        }
    }

    fn with_spin(mut self, angular_vel: f32) -> Self {
        self.angular_vel = angular_vel;
        self
    }

    fn with_drag(mut self, drag: f32) -> Self {
        self.drag = drag;
        self
    }

    fn with_fade_start(mut self, fade_start: f32) -> Self {
        self.fade_start = fade_start.clamp(0.0, 0.95);
        self
    }
}

/// Persistent battlefield decal (blood splatter or blast scorch).
#[derive(Component)]
pub struct Decal {
    pub age: f32,
}

/// Optional sequential sprite-sheet frame animation played across a particle's lifetime
/// (used for authentic multi-frame Broforce `ExplosionSmallBall` and `smoke1` sequences).
#[derive(Component)]
pub struct AnimatedFrames {
    pub frames: Vec<Handle<Image>>,
}

fn animate_particles(
    mut commands: Commands,
    time: Res<Time>,
    mut particles: Query<(
        Entity,
        &mut Particle,
        &mut Transform,
        &mut Sprite,
        Option<&AnimatedFrames>,
    )>,
) {
    let dt = time.delta_secs();
    for (entity, mut particle, mut transform, mut sprite, anim) in &mut particles {
        particle.age += dt;
        if particle.age >= particle.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        let t = (particle.age / particle.lifetime).clamp(0.0, 1.0);
        if let Some(seq) = anim
            && !seq.frames.is_empty()
        {
            let idx = ((t * seq.frames.len() as f32) as usize).min(seq.frames.len() - 1);
            sprite.image = seq.frames[idx].clone();
        }
        let gravity = particle.gravity;
        particle.velocity.y -= gravity * dt;
        if particle.drag > 0.0 {
            let damp = (-particle.drag * dt).exp();
            particle.velocity *= damp;
        }
        transform.translation += particle.velocity.extend(0.0) * dt;
        if particle.angular_vel != 0.0 {
            transform.rotate_z(particle.angular_vel * dt);
        }
        let scale = (1.0 + particle.growth * t).max(0.15);
        transform.scale = Vec3::splat(scale);
        let alpha = if t <= particle.fade_start {
            1.0
        } else {
            1.0 - (t - particle.fade_start) / (1.0 - particle.fade_start)
        };
        sprite.color.set_alpha(alpha.clamp(0.0, 1.0));
    }
}

fn cap_decals(mut commands: Commands, time: Res<Time>, mut decals: Query<(Entity, &mut Decal)>) {
    let dt = time.delta_secs();
    let mut entries: Vec<(Entity, f32)> = Vec::new();
    for (entity, mut decal) in &mut decals {
        decal.age += dt;
        entries.push((entity, decal.age));
    }
    if entries.len() > MAX_DECALS {
        entries.sort_by(|a, b| b.1.total_cmp(&a.1));
        for &(entity, _) in entries.iter().take(entries.len() - MAX_DECALS) {
            commands.entity(entity).despawn();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_burst_particles(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    count: usize,
    color: Color,
    speed: f32,
    lifetime: f32,
) {
    for _ in 0..count {
        let dir = Vec2::from_angle(progress.range_f32(0.0, TAU));
        let velocity = (dir + Vec2::Y * 0.4) * speed * progress.range_f32(0.4, 1.05);
        let size = progress.range_f32(1.5, 3.5).round();
        let spin = progress.range_f32(-10.0, 10.0);
        commands.spawn((
            LevelEntity,
            Sprite {
                image: sprites.particle_square.clone(),
                color,
                custom_size: Some(Vec2::splat(size)),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_FX + 1.0)),
            Particle::new(
                velocity,
                lifetime * progress.range_f32(0.65, 1.25),
                GRAVITY * 0.58,
                -0.45,
            )
            .with_spin(spin),
        ));
    }
}

/// Launches tumbling rectangular wooden boards or jagged rock/earth chunks high into the sky!
pub fn spawn_tile_debris(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    kind: TileKind,
    count: usize,
) {
    let (color, is_plank) = match kind {
        TileKind::Stone => (Color::srgb(0.54, 0.56, 0.45), false),
        TileKind::Wood => (Color::srgb(0.8, 0.54, 0.28), true),
        TileKind::GrassDirt => (Color::srgb(0.46, 0.72, 0.22), false),
        TileKind::Ice => (Color::srgb(0.74, 0.9, 0.98), false),
        _ => (Color::srgb(0.32, 0.34, 0.24), false),
    };

    for i in 0..count {
        let vx = progress.range_f32(-125.0, 125.0);
        let vy = progress.range_f32(95.0, 245.0);
        let spin = progress.range_f32(-14.0, 14.0);
        let use_plank = is_plank || (i % 3 == 0 && kind != TileKind::Ice);
        let (image, size) = if use_plank {
            (sprites.vfx.debris_plank.clone(), Vec2::new(8.0, 3.0))
        } else {
            (sprites.vfx.debris_chunk.clone(), Vec2::splat(5.0))
        };
        commands.spawn((
            LevelEntity,
            Sprite {
                image,
                color,
                custom_size: Some(size),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_FX + 0.8))
                .with_rotation(Quat::from_rotation_z(progress.range_f32(0.0, TAU))),
            Particle::new(
                Vec2::new(vx, vy),
                progress.range_f32(0.45, 0.85),
                GRAVITY * 0.78,
                -0.15,
            )
            .with_spin(spin)
            .with_fade_start(0.7),
        ));
    }
}

pub fn spawn_shell_casing(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    facing: f32,
) {
    let velocity = Vec2::new(
        -facing * progress.range_f32(36.0, 72.0),
        progress.range_f32(78.0, 118.0),
    );
    let spin = -facing * progress.range_f32(12.0, 22.0);
    commands.spawn((
        LevelEntity,
        Sprite {
            image: sprites.particle_square.clone(),
            custom_size: Some(Vec2::new(3.0, 1.5)),
            color: Color::srgb(1.0, 0.84, 0.26),
            ..default()
        },
        Transform::from_translation(pos.extend(Z_FX)),
        Particle::new(velocity, 0.34, GRAVITY, 0.0).with_spin(spin),
    ));
}

/// Billowing animated Broforce `smoke1` pixel smoke puff (rocket trails & lingering blast plumes).
pub fn spawn_smoke_puff(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) {
    commands.spawn((
        LevelEntity,
        Sprite {
            image: sprites.vfx.smoke_cloud[0].clone(),
            custom_size: Some(Vec2::splat(13.0)),
            ..default()
        },
        AnimatedFrames {
            frames: sprites.vfx.smoke_cloud.to_vec(),
        },
        Transform::from_translation(pos.extend(Z_FX - 1.2)),
        Particle::new(Vec2::Y * 20.0, 0.44, -10.0, 0.25)
            .with_drag(2.6)
            .with_fade_start(0.75),
    ));
}

/// Stamps persistent crimson splatter decals onto the battlefield plus flying blood droplets.
pub fn spawn_blood_splatter(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
) {
    // Flying crimson gib chunks
    for _ in 0..8 {
        let angle = progress.range_f32(0.0, TAU);
        let speed = progress.range_f32(75.0, 175.0);
        let vel = Vec2::from_angle(angle) * speed + Vec2::Y * 55.0;
        let spin = progress.range_f32(-14.0, 14.0);
        commands.spawn((
            LevelEntity,
            Sprite {
                image: sprites.vfx.debris_chunk.clone(),
                color: Color::srgb(0.86, 0.12, 0.14),
                custom_size: Some(Vec2::splat(progress.range_f32(2.5, 4.5))),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_FX + 0.9)),
            Particle::new(vel, progress.range_f32(0.32, 0.58), GRAVITY * 0.72, -0.2)
                .with_spin(spin)
                .with_fade_start(0.65),
        ));
    }

    // 2 persistent blood decals stamped onto the floor / backwall around the kill
    for i in 0..2 {
        let variant = (progress.next_u32() as usize) % sprites.vfx.blood_splatter.len();
        let ox = progress.range_f32(-9.0, 9.0);
        let oy = progress.range_f32(-7.0, 5.0);
        let z = if i == 0 {
            Z_TILES + 0.35
        } else {
            Z_BACKWALL + 0.85
        };
        commands.spawn((
            LevelEntity,
            Decal { age: 0.0 },
            Sprite {
                image: sprites.vfx.blood_splatter[variant].clone(),
                flip_x: progress.next_u32().is_multiple_of(2),
                custom_size: Some(Vec2::new(14.0, 12.0)),
                ..default()
            },
            Transform::from_xyz(pos.x + ox, pos.y + oy, z)
                .with_rotation(Quat::from_rotation_z(progress.range_f32(-0.5, 0.5))),
        ));
    }
}

/// Multi-layered Broforce explosion:
/// 1. Blazing white-hot core flash
/// 2. Expanding golden-yellow shockwave rings (`blast_ring`)
/// 3. Thick billowing grey pixel smoke clouds rising behind the fire
/// 4. Layered orange/yellow fireballs and outward flame tongues
/// 5. Glowing sparks & charred scorch decal stamped behind the crater
pub fn spawn_explosion_fx(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    radius: f32,
) {
    let scale_factor = (radius / 38.0).clamp(0.7, 1.55);

    // 1. Charred blast scorch decal on surviving backwall behind the crater
    commands.spawn((
        LevelEntity,
        Decal { age: 0.0 },
        Sprite {
            image: sprites.vfx.scorch_mark.clone(),
            custom_size: Some(Vec2::splat(radius * 1.15)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_BACKWALL + 0.65)
            .with_rotation(Quat::from_rotation_z(progress.range_f32(0.0, TAU))),
    ));

    // 2. Instant white-gold blast core flash
    commands.spawn((
        LevelEntity,
        Sprite {
            image: sprites.explosion_core.clone(),
            custom_size: Some(Vec2::splat(radius * 1.15)),
            ..default()
        },
        Transform::from_translation(pos.extend(Z_FX + 1.5)),
        Particle::new(Vec2::ZERO, 0.11, 0.0, 0.45).with_fade_start(0.25),
    ));

    // 3. Expanding bright yellow Broforce shockwave rings (2-3 offset rings just like ref_max.jpg!)
    let ring_count = if radius >= 40.0 { 3 } else { 2 };
    for i in 0..ring_count {
        let angle = progress.range_f32(0.0, TAU);
        let dir = Vec2::from_angle(angle);
        let offset = if i == 0 {
            Vec2::ZERO
        } else {
            dir * radius * progress.range_f32(0.22, 0.48)
        };
        let init_size = (if i == 0 { 16.0 } else { 11.0 }) * scale_factor;
        commands.spawn((
            LevelEntity,
            Sprite {
                image: sprites.vfx.blast_ring.clone(),
                custom_size: Some(Vec2::splat(init_size)),
                ..default()
            },
            Transform::from_translation((pos + offset).extend(Z_FX + 1.3)),
            Particle::new(offset * 2.4, progress.range_f32(0.18, 0.28), 0.0, 1.65)
                .with_drag(2.8)
                .with_fade_start(0.45),
        ));
    }

    // 4. Sequentially animated Broforce `smoke1` clouds (layered behind the fireballs)
    let smoke_count = if radius >= 40.0 { 7 } else { 5 };
    let smoke_seq = sprites.vfx.smoke_cloud.to_vec();
    for i in 0..smoke_count {
        let angle = (i as f32 / smoke_count as f32) * TAU + progress.range_f32(-0.35, 0.35);
        let dir = Vec2::from_angle(angle);
        let dist = radius * progress.range_f32(0.12, 0.48);
        let size = progress.range_f32(14.0, 22.0) * scale_factor;
        commands.spawn((
            LevelEntity,
            Sprite {
                image: smoke_seq[0].clone(),
                flip_x: i % 2 == 0,
                custom_size: Some(Vec2::splat(size)),
                ..default()
            },
            AnimatedFrames {
                frames: smoke_seq.clone(),
            },
            Transform::from_translation((pos + dir * dist).extend(Z_FX - 0.8 - i as f32 * 0.02)),
            Particle::new(
                dir * progress.range_f32(36.0, 86.0) + Vec2::Y * 22.0,
                progress.range_f32(0.44, 0.72),
                -20.0,
                0.22,
            )
            .with_drag(4.4)
            .with_fade_start(0.75),
        ));
    }

    // 5. Sequentially animated 8-frame Broforce `ExplosionSmallBall` fireballs layered OVER smoke
    let fire_count = if radius >= 40.0 { 8 } else { 5 };
    let fire_seq = sprites.vfx.fire_ball.to_vec();
    for i in 0..fire_count {
        let angle = (i as f32 / fire_count as f32) * TAU + progress.range_f32(-0.28, 0.28);
        let dir = Vec2::from_angle(angle);
        let fast_tongue = i % 3 == 0;
        let speed = if fast_tongue {
            progress.range_f32(95.0, 155.0)
        } else {
            progress.range_f32(28.0, 74.0)
        };
        let size = (if fast_tongue {
            progress.range_f32(14.0, 20.0)
        } else {
            progress.range_f32(20.0, 28.0)
        }) * scale_factor;
        commands.spawn((
            LevelEntity,
            Sprite {
                image: fire_seq[0].clone(),
                flip_x: i % 2 == 1,
                custom_size: Some(Vec2::splat(size)),
                ..default()
            },
            AnimatedFrames {
                frames: fire_seq.clone(),
            },
            Transform::from_translation(
                (pos + dir * radius * 0.16).extend(Z_FX + 0.4 + i as f32 * 0.02),
            ),
            Particle::new(
                dir * speed + Vec2::Y * 14.0,
                progress.range_f32(0.28, 0.44),
                -10.0,
                0.18,
            )
            .with_drag(5.0)
            .with_fade_start(0.82),
        ));
    }

    // 6. Hot glowing embers & sparks shooting outward
    spawn_burst_particles(
        commands,
        sprites,
        progress,
        pos,
        18,
        Color::srgb(1.0, 0.88, 0.28),
        255.0,
        0.46,
    );
    spawn_burst_particles(
        commands,
        sprites,
        progress,
        pos,
        8,
        Color::srgb(1.0, 0.42, 0.12),
        180.0,
        0.55,
    );
}
