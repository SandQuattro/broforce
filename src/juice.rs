use std::f32::consts::TAU;

use bevy::{camera::ScalingMode, prelude::*};

use crate::{
    assets::GameSprites,
    constants::{GRAVITY, PIXEL_SCALE, TILE_SIZE, WINDOW_HEIGHT, WINDOW_WIDTH, Z_FX},
    entities::{Simulation, bro::Player},
    game_state::{GameProgress, LevelEntity},
    world::{LevelWorld, tilemap::TileKind},
};

pub struct JuicePlugin;

impl Plugin for JuicePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Hitstop>()
            .init_resource::<ScreenShake>()
            .add_systems(Startup, setup_camera)
            .add_systems(PreUpdate, tick_hitstop)
            .add_systems(Update, animate_particles.before(Simulation))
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

pub(crate) fn follow_player(
    time: Res<Time>,
    world: Res<LevelWorld>,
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
    let jitter = Vec2::new((t * 113.0).sin(), (t * 151.0).cos()) * shake.0 * (2.0 + 4.0 * shake.0);
    shake.0 = (shake.0 - 3.2 * time.delta_secs()).max(0.0);
    view.translation = (((*center + jitter) * scale).round() / scale).extend(view.translation.z);
}

#[derive(Component)]
struct Particle {
    velocity: Vec2,
    gravity: f32,
    age: f32,
    lifetime: f32,
    growth: f32,
}

impl Particle {
    fn new(velocity: Vec2, lifetime: f32, gravity: f32, growth: f32) -> Self {
        Self {
            velocity,
            gravity,
            age: 0.0,
            lifetime,
            growth,
        }
    }
}

fn animate_particles(
    mut commands: Commands,
    time: Res<Time>,
    mut particles: Query<(Entity, &mut Particle, &mut Transform, &mut Sprite)>,
) {
    let dt = time.delta_secs();
    for (entity, mut particle, mut transform, mut sprite) in &mut particles {
        particle.age += dt;
        if particle.age >= particle.lifetime {
            commands.entity(entity).despawn();
            continue;
        }
        let t = particle.age / particle.lifetime;
        let gravity = particle.gravity;
        particle.velocity.y -= gravity * dt;
        transform.translation += particle.velocity.extend(0.0) * dt;
        transform.scale = Vec3::splat(1.0 + particle.growth * t);
        sprite.color.set_alpha(((1.0 - t) * 1.6).min(1.0));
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
        let velocity = (dir + Vec2::Y * 0.36) * speed * progress.range_f32(0.4, 1.0);
        let size = progress.range_f32(1.0, 3.0).round();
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
                lifetime * progress.range_f32(0.6, 1.2),
                GRAVITY * 0.55,
                -0.5,
            ),
        ));
    }
}

pub fn spawn_tile_debris(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    kind: TileKind,
    count: usize,
) {
    let color = match kind {
        TileKind::Stone => Color::srgb(0.46, 0.48, 0.38),
        TileKind::Wood => Color::srgb(0.76, 0.52, 0.28),
        TileKind::GrassDirt => Color::srgb(0.46, 0.72, 0.2),
        TileKind::Ice => Color::srgb(0.72, 0.88, 0.96),
        _ => Color::srgb(0.28, 0.3, 0.22),
    };
    spawn_burst_particles(commands, sprites, progress, pos, count, color, 135.0, 0.44);
}

pub fn spawn_shell_casing(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    facing: f32,
) {
    let velocity = Vec2::new(
        -facing * progress.range_f32(32.0, 65.0),
        progress.range_f32(72.0, 105.0),
    );
    commands.spawn((
        LevelEntity,
        Sprite {
            image: sprites.particle_square.clone(),
            custom_size: Some(Vec2::new(3.0, 1.0)),
            color: Color::srgb(1.0, 0.8, 0.24),
            ..default()
        },
        Transform::from_translation(pos.extend(Z_FX)),
        Particle::new(velocity, 0.28, GRAVITY, 0.0),
    ));
}

pub fn spawn_muzzle_flash(commands: &mut Commands, sprites: &GameSprites, pos: Vec2, facing: f32) {
    commands.spawn((
        LevelEntity,
        Sprite {
            image: sprites.muzzle_flash.clone(),
            custom_size: Some(Vec2::splat(12.0)),
            flip_x: facing < 0.0,
            ..default()
        },
        Transform::from_translation(pos.extend(Z_FX)),
        Particle::new(Vec2::ZERO, 0.065, 0.0, -0.55),
    ));
}

pub fn spawn_smoke_puff(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) {
    commands.spawn((
        LevelEntity,
        Sprite {
            image: sprites.particle_square.clone(),
            custom_size: Some(Vec2::splat(4.0)),
            color: Color::srgb(0.51, 0.48, 0.53),
            ..default()
        },
        Transform::from_translation(pos.extend(Z_FX - 1.0)),
        Particle::new(Vec2::Y * 26.0, 0.42, 0.0, 1.8),
    ));
}

pub fn spawn_explosion_fx(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    radius: f32,
) {
    // A hot central flash breaks up into smaller, rising fireballs and a smoke trail.
    for i in 0..9 {
        let dir = Vec2::from_angle(i as f32 * TAU / 8.0);
        let (offset, size, lifetime) = if i == 0 {
            (Vec2::ZERO, radius, 0.14)
        } else {
            let offset = dir * radius * progress.range_f32(0.26, 0.58);
            spawn_smoke_puff(commands, sprites, pos + offset);
            (
                offset,
                radius * progress.range_f32(0.22, 0.44),
                progress.range_f32(0.16, 0.31),
            )
        };
        commands.spawn((
            LevelEntity,
            Sprite {
                image: sprites.explosion_core.clone(),
                custom_size: Some(Vec2::splat(size)),
                ..default()
            },
            Transform::from_translation((pos + offset).extend(Z_FX - i as f32 * 0.05)),
            Particle::new(offset * 1.8 + Vec2::Y * 18.0, lifetime, 0.0, 0.9),
        ));
    }
    spawn_burst_particles(
        commands,
        sprites,
        progress,
        pos,
        24,
        Color::srgb(1.0, 0.86, 0.32),
        245.0,
        0.42,
    );
}
