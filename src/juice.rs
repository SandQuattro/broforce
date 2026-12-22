use std::f32::consts::TAU;

use bevy::{camera::ScalingMode, prelude::*};

use crate::{
    assets::GameSprites,
    constants::{
        GRAVITY, PIXEL_SCALE, TILE_SIZE, WINDOW_HEIGHT, WINDOW_WIDTH, Z_BACKWALL, Z_FX, Z_TILES,
    },
    entities::{Simulation, bro::Player},
    game_state::{ExplosionEvent, GameProgress, GameState, LevelEntity},
    profile::UserProfile,
    world::{
        LevelWorld,
        tilemap::{TileKind, TileMap},
    },
};

const MAX_DECALS: usize = 220;
const MAX_PHYSICS_DEBRIS: usize = 420;

pub struct JuicePlugin;

impl Plugin for JuicePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Hitstop>()
            .init_resource::<ScreenShake>()
            .add_systems(Startup, setup_camera)
            .add_systems(PreUpdate, tick_hitstop)
            .add_systems(
                Update,
                (
                    animate_particles,
                    update_physics_debris,
                    relaunch_debris_on_explosions,
                    cap_physics_debris,
                    cap_decals,
                )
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
pub struct ScreenShake {
    trauma: f32,
    kick: Vec2,
}

impl ScreenShake {
    pub fn add_trauma(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).min(1.0);
    }

    /// Instant directional camera punch (gunfire recoil or radial blast impact).
    pub fn add_kick(&mut self, impulse: Vec2) {
        self.kick = (self.kick + impulse).clamp_length_max(12.0);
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
        shake.trauma = 0.0;
        shake.kick = Vec2::ZERO;
        stop.0 = 0.0;
    } else if (pos - *center)
        .abs()
        .cmpgt(Vec2::new(half_width, VIEW_HEIGHT * 0.5))
        .any()
    {
        *center = target;
    } else {
        *center = center.lerp(target, 1.0 - (-7.5 * time.delta_secs()).exp());
    }
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let shake_enabled = profile.as_deref().map(|p| p.screen_shake).unwrap_or(true);
    let jitter = if shake_enabled {
        Vec2::new((t * 113.0).sin(), (t * 151.0).cos()) * shake.trauma * (2.2 + 5.2 * shake.trauma)
            + shake.kick
    } else {
        Vec2::ZERO
    };
    shake.trauma = (shake.trauma - 3.0 * dt).max(0.0);
    shake.kick *= (-18.0 * dt).exp();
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

/// Real colliding 2D physics debris (shrapnel, wooden planks, stone chunks, brass casings,
/// leaf bits, severed Mook gibs, and bouncing blood drops) that bounce off terrain, settle in
/// craters, paint blood splatters on impact, and launch skyward again on nearby explosions!
#[derive(Component)]
pub struct PhysicsDebris {
    pub vel: Vec2,
    pub gravity_scale: f32,
    pub restitution: f32,
    pub friction: f32,
    pub angular_vel: f32,
    pub age: f32,
    pub max_age: f32,
    pub settled: bool,
    pub leaves_blood: bool,
    pub half_h: f32,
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

/// Steps all colliding physical shrapnel, gibs, shell casings, and blood drops against the tilemap.
fn update_physics_debris(
    mut commands: Commands,
    time: Res<Time>,
    level_world: Res<LevelWorld>,
    sprites: Res<GameSprites>,
    mut progress: ResMut<GameProgress>,
    mut q: Query<(Entity, &mut PhysicsDebris, &mut Transform, &mut Sprite)>,
) {
    let dt = time.delta_secs().min(0.04);
    let map = &level_world.map;

    for (ent, mut d, mut tf, mut sprite) in &mut q {
        d.age += dt;
        if d.age >= d.max_age || tf.translation.y < -36.0 {
            commands.entity(ent).despawn();
            continue;
        }
        // Smooth fade in final 1.2s of lifetime
        let rem = d.max_age - d.age;
        if rem < 1.2 {
            sprite.color.set_alpha((rem / 1.2).clamp(0.0, 1.0));
        }

        let pos = tf.translation.truncate();
        if d.settled {
            // Wake settled debris up immediately if the floor beneath it gets blown away!
            let (bx, by) = TileMap::world_to_tile(Vec2::new(pos.x, pos.y - d.half_h - 1.5));
            if !map.is_solid(bx, by) {
                d.settled = false;
                d.vel.y = -18.0;
            } else {
                continue;
            }
        }

        d.vel.y = (d.vel.y - GRAVITY * d.gravity_scale * dt).max(-460.0);

        // Horizontal step + wall bounce
        let mut nx = pos.x + d.vel.x * dt;
        let (hx, hy) = TileMap::world_to_tile(Vec2::new(nx + d.vel.x.signum() * d.half_h, pos.y));
        if map.is_solid(hx, hy) {
            if d.leaves_blood && d.vel.x.abs() > 45.0 {
                stamp_blood_decal(&mut commands, &sprites, &mut progress, Vec2::new(nx, pos.y));
            }
            nx = pos.x;
            d.vel.x = -d.vel.x * d.restitution;
            d.angular_vel *= -0.75;
        }

        // Vertical step + floor/ceiling bounce
        let mut ny = pos.y + d.vel.y * dt;
        let probe_y = if d.vel.y < 0.0 {
            ny - d.half_h
        } else {
            ny + d.half_h
        };
        let (vx, vy) = TileMap::world_to_tile(Vec2::new(nx, probe_y));
        if map.is_solid(vx, vy) {
            if d.vel.y < 0.0 {
                let impact_speed = -d.vel.y;
                if d.leaves_blood && impact_speed > 55.0 {
                    stamp_blood_decal(&mut commands, &sprites, &mut progress, Vec2::new(nx, ny));
                }
                // Snap right onto the top edge of the struck tile
                ny = (vy as f32 + 1.0) * TILE_SIZE + d.half_h;
                d.vel.y = impact_speed * d.restitution;
                d.vel.x *= d.friction;
                d.angular_vel *= d.friction;
                if d.vel.y < 28.0 && d.vel.x.abs() < 16.0 {
                    d.vel = Vec2::ZERO;
                    d.angular_vel = 0.0;
                    d.settled = true;
                }
            } else {
                ny = pos.y;
                d.vel.y = -d.vel.y * d.restitution * 0.6;
            }
        }

        tf.translation.x = nx;
        tf.translation.y = ny;
        if d.angular_vel.abs() > 0.05 {
            tf.rotate_z(d.angular_vel * dt);
        }
    }
}

/// Blasts any settled or airborne shrapnel, gibs, and casings skyward again when a new explosion hits!
fn relaunch_debris_on_explosions(
    mut events: MessageReader<ExplosionEvent>,
    mut progress: ResMut<GameProgress>,
    mut q: Query<(&mut PhysicsDebris, &Transform)>,
) {
    let blasts: Vec<(Vec2, f32)> = events.read().map(|e| (e.center, e.radius)).collect();
    if blasts.is_empty() {
        return;
    }
    for (mut d, tf) in &mut q {
        let pos = tf.translation.truncate();
        for &(center, radius) in &blasts {
            let delta = pos - center;
            let dist = delta.length();
            let reach = radius * 2.4;
            if dist < reach {
                let falloff = (1.0 - dist / reach).clamp(0.2, 1.0);
                let dir = if dist > 1.0 { delta / dist } else { Vec2::Y };
                d.settled = false;
                d.vel += dir * (220.0 * falloff) + Vec2::Y * (145.0 * falloff);
                d.angular_vel = progress.range_f32(-18.0, 18.0);
            }
        }
    }
}

fn cap_physics_debris(mut commands: Commands, q: Query<(Entity, &PhysicsDebris)>) {
    let total = q.iter().count();
    if total <= MAX_PHYSICS_DEBRIS {
        return;
    }
    let mut entries: Vec<(Entity, bool, f32)> =
        q.iter().map(|(e, d)| (e, d.settled, d.age)).collect();
    // Evict oldest settled debris first so active airborne shrapnel never disappears mid-flight!
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.total_cmp(&a.2)));
    for &(ent, _, _) in entries.iter().take(total - MAX_PHYSICS_DEBRIS) {
        commands.entity(ent).despawn();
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

fn stamp_blood_decal(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
) {
    let variant = (progress.next_u32() as usize) % sprites.vfx.blood_splatter.len();
    commands.spawn((
        LevelEntity,
        Decal { age: 0.0 },
        Sprite {
            image: sprites.vfx.blood_splatter[variant].clone(),
            flip_x: progress.next_u32().is_multiple_of(2),
            custom_size: Some(Vec2::new(12.0, 7.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_TILES + 0.32)
            .with_rotation(Quat::from_rotation_z(progress.range_f32(-0.35, 0.35))),
    ));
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

/// Erupts authentic Broforce colliding shrapnel (wooden bridge planks, dirt clods, grass tufts,
/// stone chunks & shiny metal splinters) that bounce across terrain and settle in craters!
pub fn spawn_tile_debris(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    kind: TileKind,
    count: usize,
) {
    let total = (count * 2 + 2).clamp(6, 12);
    for i in 0..total {
        let vx = progress.range_f32(-175.0, 175.0);
        let vy = progress.range_f32(110.0, 295.0);
        let spin = progress.range_f32(-18.0, 18.0);
        let (image, size, color, restitution) = match kind {
            TileKind::Wood => {
                let img = sprites.vfx.shrapnel_wood[i % 2].clone();
                let sz = if i % 3 == 0 {
                    Vec2::new(10.0, 4.0)
                } else {
                    Vec2::new(7.0, 3.5)
                };
                (img, sz, Color::WHITE, 0.42)
            }
            TileKind::Stone => {
                if i % 3 == 0 {
                    (
                        sprites.vfx.shrapnel_metal.clone(),
                        Vec2::splat(4.5),
                        Color::srgb(0.86, 0.84, 0.72),
                        0.48,
                    )
                } else {
                    (
                        sprites.vfx.shrapnel_stone.clone(),
                        Vec2::splat(progress.range_f32(4.0, 6.5)),
                        Color::srgb(0.76, 0.78, 0.64),
                        0.38,
                    )
                }
            }
            TileKind::GrassDirt => {
                if i % 3 == 0 {
                    (
                        sprites.vfx.shrapnel_grass.clone(),
                        Vec2::new(8.0, 4.0),
                        Color::WHITE,
                        0.28,
                    )
                } else {
                    (
                        sprites.vfx.shrapnel_dirt.clone(),
                        Vec2::splat(progress.range_f32(4.0, 6.0)),
                        Color::WHITE,
                        0.32,
                    )
                }
            }
            TileKind::Ice => (
                sprites.vfx.shrapnel_stone.clone(),
                Vec2::splat(5.0),
                Color::srgb(0.76, 0.94, 1.0),
                0.5,
            ),
            _ => (
                sprites.vfx.shrapnel_dirt.clone(),
                Vec2::splat(progress.range_f32(4.0, 6.0)),
                Color::WHITE,
                0.32,
            ),
        };
        let jitter_pos =
            pos + Vec2::new(progress.range_f32(-6.0, 6.0), progress.range_f32(-6.0, 6.0));
        commands.spawn((
            LevelEntity,
            PhysicsDebris {
                vel: Vec2::new(vx, vy),
                gravity_scale: 0.88,
                restitution,
                friction: 0.68,
                angular_vel: spin,
                age: 0.0,
                max_age: progress.range_f32(5.0, 9.0),
                settled: false,
                leaves_blood: false,
                half_h: (size.y * 0.5).max(1.5),
            },
            Sprite {
                image,
                color,
                custom_size: Some(size),
                ..default()
            },
            Transform::from_translation(jitter_pos.extend(Z_FX + 0.6))
                .with_rotation(Quat::from_rotation_z(progress.range_f32(0.0, TAU))),
        ));
    }
}

/// Chips off 2-3 bouncing terrain splinters/sparks when bullets strike a surviving block.
pub fn spawn_bullet_chips(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    incoming_vel: Vec2,
    kind: TileKind,
) {
    let reflect_x = -incoming_vel.x.signum();
    for _ in 0..3 {
        let (image, size) = match kind {
            TileKind::Wood => (sprites.vfx.shrapnel_wood[0].clone(), Vec2::new(6.0, 3.0)),
            TileKind::Stone => (sprites.vfx.shrapnel_stone.clone(), Vec2::splat(4.0)),
            _ => (sprites.vfx.shrapnel_dirt.clone(), Vec2::splat(4.0)),
        };
        commands.spawn((
            LevelEntity,
            PhysicsDebris {
                vel: Vec2::new(
                    reflect_x * progress.range_f32(35.0, 120.0),
                    progress.range_f32(55.0, 155.0),
                ),
                gravity_scale: 0.82,
                restitution: 0.35,
                friction: 0.72,
                angular_vel: progress.range_f32(-14.0, 14.0),
                age: 0.0,
                max_age: progress.range_f32(2.2, 4.0),
                settled: false,
                leaves_blood: false,
                half_h: 1.5,
            },
            Sprite {
                image,
                custom_size: Some(size),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_FX + 0.7)),
        ));
    }
}

/// Fluttering tropical palm frond / bush leaf shreds when trees & bushes get hit!
pub fn spawn_leaf_burst(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    count: usize,
) {
    for i in 0..count {
        let is_wood = i % 5 == 0;
        let (image, size, grav) = if is_wood {
            (
                sprites.vfx.shrapnel_wood[1].clone(),
                Vec2::new(6.0, 2.5),
                0.78,
            )
        } else {
            (sprites.vfx.leaf_bit.clone(), Vec2::new(5.0, 3.0), 0.24)
        };
        commands.spawn((
            LevelEntity,
            PhysicsDebris {
                vel: Vec2::new(
                    progress.range_f32(-135.0, 135.0),
                    progress.range_f32(40.0, 165.0),
                ),
                gravity_scale: grav,
                restitution: 0.22,
                friction: 0.65,
                angular_vel: progress.range_f32(-12.0, 12.0),
                age: 0.0,
                max_age: progress.range_f32(3.5, 6.5),
                settled: false,
                leaves_blood: false,
                half_h: 1.5,
            },
            Sprite {
                image,
                color: if is_wood {
                    Color::WHITE
                } else {
                    Color::srgb(0.45, 0.88, 0.56)
                },
                custom_size: Some(size),
                ..default()
            },
            Transform::from_translation(
                (pos + Vec2::new(
                    progress.range_f32(-14.0, 14.0),
                    progress.range_f32(-8.0, 18.0),
                ))
                .extend(Z_FX + 0.5),
            ),
        ));
    }
}

/// Ejects a real colliding brass `MachineGunShell` casing that bounces and settles on the floor!
pub fn spawn_shell_casing(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    facing: f32,
) {
    commands.spawn((
        LevelEntity,
        PhysicsDebris {
            vel: Vec2::new(
                -facing * progress.range_f32(42.0, 92.0),
                progress.range_f32(82.0, 136.0),
            ),
            gravity_scale: 0.9,
            restitution: 0.48,
            friction: 0.74,
            angular_vel: -facing * progress.range_f32(16.0, 28.0),
            age: 0.0,
            max_age: progress.range_f32(2.6, 4.4),
            settled: false,
            leaves_blood: false,
            half_h: 0.8,
        },
        Sprite {
            image: sprites.vfx.shell_casing.clone(),
            custom_size: Some(Vec2::new(3.0, 1.5)),
            ..default()
        },
        Transform::from_translation(pos.extend(Z_FX + 0.5)),
    ));
}

/// Crisp pixel dust puff kicked up under boots when running, skidding, jumping, or landing.
pub fn spawn_foot_dust(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    facing: f32,
    heavy: bool,
) {
    let count = if heavy { 3 } else { 1 };
    for _ in 0..count {
        let vx = -facing * progress.range_f32(18.0, 48.0) + progress.range_f32(-14.0, 14.0);
        let vy = progress.range_f32(12.0, 38.0);
        commands.spawn((
            LevelEntity,
            Sprite {
                image: sprites.vfx.smoke_cloud[0].clone(),
                color: Color::srgba(0.86, 0.84, 0.76, 0.78),
                custom_size: Some(Vec2::splat(if heavy { 11.0 } else { 8.0 })),
                ..default()
            },
            AnimatedFrames {
                frames: sprites.vfx.smoke_cloud.to_vec(),
            },
            Transform::from_translation((pos + Vec2::new(0.0, -5.0)).extend(Z_FX - 0.5)),
            Particle::new(Vec2::new(vx, vy), 0.28, -8.0, 0.25)
                .with_drag(4.0)
                .with_fade_start(0.55),
        ));
    }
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

/// Roaring orange-yellow flame plume trailing behind a flying rocket (matches original Broforce!).
pub fn spawn_rocket_flame_puff(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    vel: Vec2,
) {
    let back = -vel.normalize_or_zero();
    let jitter = Vec2::new(progress.range_f32(-2.0, 2.0), progress.range_f32(-2.5, 2.5));
    commands.spawn((
        LevelEntity,
        Sprite {
            image: sprites.vfx.fire_ball[1].clone(),
            custom_size: Some(Vec2::splat(progress.range_f32(13.0, 18.0))),
            ..default()
        },
        AnimatedFrames {
            frames: sprites.vfx.fire_ball[1..8].to_vec(),
        },
        Transform::from_translation((pos + back * 6.0 + jitter).extend(Z_FX + 0.2)),
        Particle::new(back * 26.0 + Vec2::Y * 14.0, 0.22, -12.0, 0.22)
            .with_drag(4.0)
            .with_fade_start(0.72),
    ));
}

/// Full Broforce enemy gib explosion:
/// - All 4 real severed Mook body parts (`gib_head`, `gib_torso`, `gib_arm`, `gib_leg`) bouncing
///   and tumbling across the terrain, painting blood onto blocks they strike!
/// - 14 colliding crimson blood droplets flying outward and leaving persistent `BloodSpray` decals!
pub fn spawn_blood_splatter(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
) {
    // 1. Severed Mook body parts (head, torso, arm, leg) with real bouncing physics!
    let gib_sizes = [
        Vec2::new(7.0, 8.0),
        Vec2::new(11.0, 9.0),
        Vec2::new(4.5, 7.5),
        Vec2::new(6.0, 5.0),
    ];
    for (idx, &size) in gib_sizes.iter().enumerate() {
        let angle = progress.range_f32(0.15, std::f32::consts::PI - 0.15);
        let speed = progress.range_f32(115.0, 235.0);
        let vel = Vec2::from_angle(angle) * speed + Vec2::Y * 45.0;
        commands.spawn((
            LevelEntity,
            PhysicsDebris {
                vel,
                gravity_scale: 0.88,
                restitution: 0.44,
                friction: 0.62,
                angular_vel: progress.range_f32(-18.0, 18.0),
                age: 0.0,
                max_age: progress.range_f32(7.0, 12.0),
                settled: false,
                leaves_blood: true,
                half_h: size.y * 0.45,
            },
            Sprite {
                image: sprites.vfx.gibs[idx].clone(),
                custom_size: Some(size),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_FX + 0.85)),
        ));
    }

    // 2. 14 colliding crimson blood droplets painting terrain as they bounce!
    for i in 0..14 {
        let angle = progress.range_f32(0.0, TAU);
        let speed = progress.range_f32(85.0, 225.0);
        let vel = Vec2::from_angle(angle) * speed + Vec2::Y * 65.0;
        commands.spawn((
            LevelEntity,
            PhysicsDebris {
                vel,
                gravity_scale: 0.85,
                restitution: 0.26,
                friction: 0.5,
                angular_vel: progress.range_f32(-12.0, 12.0),
                age: 0.0,
                max_age: progress.range_f32(1.4, 2.8),
                settled: false,
                leaves_blood: i % 3 == 0,
                half_h: 1.5,
            },
            Sprite {
                image: sprites.vfx.blood_drop.clone(),
                custom_size: Some(Vec2::splat(progress.range_f32(3.0, 5.0))),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_FX + 0.9)),
        ));
    }

    // 3. Persistent blood splatters stamped onto backwall & terrain at kill site
    for i in 0..3 {
        let variant = (progress.next_u32() as usize) % sprites.vfx.blood_splatter.len();
        let ox = progress.range_f32(-11.0, 11.0);
        let oy = progress.range_f32(-8.0, 6.0);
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
                custom_size: Some(Vec2::new(14.0, 9.0)),
                ..default()
            },
            Transform::from_xyz(pos.x + ox, pos.y + oy, z)
                .with_rotation(Quat::from_rotation_z(progress.range_f32(-0.5, 0.5))),
        ));
    }
}

/// Multi-layered Broforce explosion:
/// 1. Charred scorch decal stamped behind crater
/// 2. Blazing white-gold blast core flash
/// 3. 3 expanding golden-yellow shockwave rings (`blast_ring`)
/// 4. 8 sequentially animated `smoke1` clouds billowing behind flames
/// 5. 10 sequentially animated 8-frame `ExplosionSmallBall` fireballs
/// 6. 26 glowing embers & sparks shooting outward
pub fn spawn_explosion_fx(
    commands: &mut Commands,
    sprites: &GameSprites,
    progress: &mut GameProgress,
    pos: Vec2,
    radius: f32,
) {
    let scale_factor = (radius / 36.0).clamp(0.75, 1.65);

    // 1. Charred blast scorch decal on surviving backwall behind the crater
    commands.spawn((
        LevelEntity,
        Decal { age: 0.0 },
        Sprite {
            image: sprites.vfx.scorch_mark.clone(),
            custom_size: Some(Vec2::splat(radius * 1.2)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_BACKWALL + 0.65)
            .with_rotation(Quat::from_rotation_z(progress.range_f32(0.0, TAU))),
    ));

    // 2. Blinding pure-white circular flash core (matches original WhiteBallsExplosion beat 0!)
    commands.spawn((
        LevelEntity,
        Sprite {
            image: sprites.vfx.blast_flash.clone(),
            custom_size: Some(Vec2::splat(radius * 1.48)),
            ..default()
        },
        Transform::from_translation(pos.extend(Z_FX + 1.65)),
        Particle::new(Vec2::ZERO, 0.085, 0.0, 0.42).with_fade_start(0.45),
    ));
    if radius >= 34.0 {
        for i in 0..2 {
            let off = Vec2::from_angle(progress.range_f32(0.0, TAU)) * (radius * 0.34);
            commands.spawn((
                LevelEntity,
                Sprite {
                    image: sprites.vfx.blast_flash.clone(),
                    custom_size: Some(Vec2::splat(radius * (0.95 + i as f32 * 0.22))),
                    ..default()
                },
                Transform::from_translation((pos + off).extend(Z_FX + 1.55)),
                Particle::new(off * 1.5, 0.095, 0.0, 0.35).with_fade_start(0.4),
            ));
        }
    }

    // 3. Expanding bright yellow Broforce shockwave rings
    let ring_count = if radius >= 36.0 { 3 } else { 2 };
    for i in 0..ring_count {
        let angle = progress.range_f32(0.0, TAU);
        let dir = Vec2::from_angle(angle);
        let offset = if i == 0 {
            Vec2::ZERO
        } else {
            dir * radius * progress.range_f32(0.22, 0.52)
        };
        let init_size = (if i == 0 { 18.0 } else { 12.0 }) * scale_factor;
        commands.spawn((
            LevelEntity,
            Sprite {
                image: sprites.vfx.blast_ring.clone(),
                custom_size: Some(Vec2::splat(init_size)),
                ..default()
            },
            Transform::from_translation((pos + offset).extend(Z_FX + 1.3)),
            Particle::new(offset * 2.5, progress.range_f32(0.18, 0.3), 0.0, 1.75)
                .with_drag(2.8)
                .with_fade_start(0.45),
        ));
    }

    // 4. Sequentially animated Broforce `smoke1` clouds (layered behind the fireballs)
    let smoke_count = if radius >= 36.0 { 7 } else { 4 };
    let smoke_seq = sprites.vfx.smoke_cloud.to_vec();
    for i in 0..smoke_count {
        let angle = (i as f32 / smoke_count as f32) * TAU + progress.range_f32(-0.35, 0.35);
        let dir = Vec2::from_angle(angle);
        let dist = radius * progress.range_f32(0.12, 0.52);
        let size = progress.range_f32(16.0, 25.0) * scale_factor;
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
                dir * progress.range_f32(38.0, 96.0) + Vec2::Y * 24.0,
                progress.range_f32(0.48, 0.78),
                -22.0,
                0.24,
            )
            .with_drag(4.2)
            .with_fade_start(0.75),
        ));
    }

    // 5. Iconic 12-frame 64x64 Broforce `ExplosionBallFlame` (golden-orange lobes -> ember smoke!)
    let fire_count = if radius >= 36.0 { 6 } else { 4 };
    let fire_seq = sprites.vfx.fire_ball.to_vec();
    for i in 0..fire_count {
        let angle = (i as f32 / fire_count as f32) * TAU + progress.range_f32(-0.3, 0.3);
        let dir = Vec2::from_angle(angle);
        let offset = if i == 0 {
            Vec2::ZERO
        } else {
            dir * radius * progress.range_f32(0.22, 0.48)
        };
        let speed = if i == 0 {
            8.0
        } else {
            progress.range_f32(24.0, 74.0)
        };
        let size = (if i == 0 {
            progress.range_f32(46.0, 56.0)
        } else {
            progress.range_f32(32.0, 44.0)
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
            Transform::from_translation((pos + offset).extend(Z_FX + 0.55 + i as f32 * 0.03)),
            Particle::new(
                dir * speed + Vec2::Y * 14.0,
                progress.range_f32(0.42, 0.62),
                -8.0,
                0.12,
            )
            .with_drag(4.4)
            .with_fade_start(0.88),
        ));
    }

    // 6. Real colliding fiery Broforce pixel sparks (`SparkBitFire`) bouncing across craters!
    let spark_count = if radius >= 36.0 { 26 } else { 14 };
    for i in 0..spark_count {
        let angle = progress.range_f32(0.0, TAU);
        let speed = progress.range_f32(125.0, 320.0);
        let color = match i % 3 {
            0 => Color::srgb(1.0, 0.96, 0.48),
            1 => Color::srgb(1.0, 0.56, 0.14),
            _ => Color::srgb(1.0, 1.0, 0.9),
        };
        commands.spawn((
            LevelEntity,
            PhysicsDebris {
                vel: Vec2::from_angle(angle) * speed + Vec2::Y * 55.0,
                gravity_scale: 0.72,
                restitution: 0.55,
                friction: 0.65,
                angular_vel: progress.range_f32(-18.0, 18.0),
                age: 0.0,
                max_age: progress.range_f32(0.35, 0.78),
                settled: false,
                leaves_blood: false,
                half_h: 1.0,
            },
            Sprite {
                image: sprites.vfx.spark_fire.clone(),
                color,
                custom_size: Some(Vec2::new(
                    progress.range_f32(2.0, 4.0),
                    progress.range_f32(1.5, 2.5),
                )),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_FX + 1.4)),
        ));
    }
}
