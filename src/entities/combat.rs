use bevy::prelude::*;

use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    BARREL_HALF_H, BARREL_HALF_W, ENEMY_HALF_H, ENEMY_HALF_W, GRAVITY, PLAYER_HALF_H,
    PLAYER_HALF_W, Z_FX, Z_PROJECTILES, Z_PROPS,
};
use crate::entities::boss::{ArmoredBoss, handle_boss_damage_outcome};
use crate::entities::bro::{BroType, Player, kill_or_respawn_player};
use crate::entities::enemy::Enemy;
use crate::entities::props::{
    BroCage, ExplosiveBarrel, GENERATOR_HALF_H, GENERATOR_HALF_W, PowerGenerator, damage_generator,
    rescue_bro_cage,
};
use crate::game_state::{ExplosionEvent, GameProgress, GameState, LevelEntity, TimeSlow};
use crate::juice::{
    Hitstop, ScreenShake, spawn_bullet_chips, spawn_burst_particles, spawn_rocket_flame_puff,
    spawn_shell_casing, spawn_tile_debris,
};
use crate::world::LevelWorld;
use crate::world::collapse::WorldDynamics;
use crate::world::explosions::explosion_actor_damage;
use crate::world::fire::{ignite_tile, ignite_tiles_in_radius};
use crate::world::physics::aabb_overlaps;
use crate::world::tilemap::{DamageSource, TileKind, TileMap};

/// Seconds a flashbang leaves enemies dazed.
const FLASHBANG_STUN: f32 = 2.4;
/// Radius of the flashbang's blinding wave.
const FLASHBANG_RADIUS: f32 = 90.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectileKind {
    Bullet,
    Pellet,
    Rocket,
    Grenade,
    FireGrenade,
    Flame,
    Beacon,
    Flashbang,
    Tnt,
    TurkeyBomb,
    Knife,
    Lawgiver,
    Slug,
    Pulse,
    BrotildaWave,
    Chakram,
    DemoGrenade,
    CryoGrenade,
    Acid,
    Mariachi,
    FirePellet,
    Bomerang,
    Machete,
    Shockwave,
    NeuralWave,
    RcCar,
    C4,
    EnemyBullet,
    EnemyGrenade,
}

/// Marker for MacBrover's turkey bomb: patrolling enemies are drawn to it.
#[derive(Component)]
pub struct TurkeyBomb;

/// Shared decoy marker (turkey bomb, Snake's hologram): patrols drift toward it.
#[derive(Component)]
pub struct Lure;

/// Snake's hologram decoy: a projected double that distracts patrols, then fades.
#[derive(Component)]
pub struct Hologram {
    pub life: f32,
}

#[derive(Component)]
pub struct Projectile {
    pub kind: ProjectileKind,
    pub vel: Vec2,
    pub damage: i32,
    pub lifetime: f32,
    pub gravity_scale: f32,
    pub stuck: bool,
    pub smoke_timer: f32,
    pub blast_radius: f32,
    pub blast_damage: i32,
    /// Remaining wall bounces (Lawgiver ricochet); 0 = despawn on impact.
    pub bounces: u8,
    /// Steering speed toward the nearest living enemy; 0 = dumb projectile.
    pub homing: f32,
}

#[derive(Component)]
pub struct MeleeSlash {
    pub pos: Vec2,
    pub half_extents: Vec2,
    pub damage: i32,
    pub facing: f32,
    pub lifetime: f32,
    pub applied: bool,
    /// Seconds of daze this slash leaves on hit (taser); 0 = none.
    pub stun: f32,
    /// Extra upward launch on hit (uppercut); 0 = default knockback arc.
    pub knockup: f32,
    /// Horizontal drag towards the attacker (whip); 0 = push away as usual.
    pub pull: f32,
}

fn spawn_rocket(
    commands: &mut Commands,
    sprites: &GameSprites,
    pos: Vec2,
    vel: Vec2,
    lifetime: f32,
) {
    commands.spawn((
        LevelEntity,
        Projectile {
            kind: ProjectileKind::Rocket,
            vel,
            damage: 45,
            lifetime,
            gravity_scale: 0.0,
            stuck: false,
            smoke_timer: 0.0,
            blast_radius: 36.0,
            blast_damage: 85,
            bounces: 0,
            homing: 0.0,
        },
        Sprite {
            image: sprites.rocket.clone(),
            flip_x: vel.x < 0.0,
            custom_size: Some(Vec2::new(12.0, 6.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
    ));
}

impl Projectile {
    fn detonate(&self, pos: Vec2, events: &mut MessageWriter<ExplosionEvent>) {
        if self.blast_radius > 0.0 {
            events.write(ExplosionEvent {
                center: pos,
                radius: self.blast_radius,
                damage: self.blast_damage,
                damages_actors: true,
                stun: 0.0,
                shake_intensity: if self.kind == ProjectileKind::C4 {
                    0.8
                } else {
                    0.55
                },
            });
        }
    }
}

/// Fires the current Bro's primary weapon and returns horizontal recoil velocity.
#[allow(clippy::too_many_arguments)]
pub fn fire_primary_weapon(
    commands: &mut Commands,
    sprites: &GameSprites,
    sounds: &SoundBank,
    progress: &mut GameProgress,
    shake: &mut ScreenShake,
    bro: BroType,
    pos: Vec2,
    facing: f32,
    charged: bool,
) -> f32 {
    match bro {
        BroType::Rambro => {
            // M60: steady machine-gun stream
            let spread = progress.range_f32(-0.06, 0.06);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 360.0,
                    damage: 14,
                    lifetime: 0.9,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(8.0, 4.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.rifle.clone(), 0.34);
            shake.add_trauma(0.11);
            18.0
        }
        BroType::Brommando => {
            spawn_rocket(commands, sprites, pos, Vec2::new(facing * 225.0, 0.0), 1.8);
            sounds.play(commands, sounds.rocket.clone(), 0.45);
            shake.add_trauma(0.24);
            65.0
        }
        BroType::Broracus => {
            // Flamethrower: a trio of flame tongues in a close-range cone
            for &angle in &[-0.3_f32, 0.0, 0.3] {
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Flame,
                        vel: dir * 235.0,
                        damage: 8,
                        lifetime: 0.4,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.flame.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(8.0, 8.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.flame.clone(), 0.3);
            shake.add_trauma(0.05);
            3.0
        }
        BroType::Brodell => {
            // Remington 870: five heavy pellets in a punchy close-range cone
            for i in 0..5 {
                let angle = (i as f32 - 2.0) * 0.09 + progress.range_f32(-0.025, 0.025);
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                let speed = progress.range_f32(280.0, 345.0);
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Pellet,
                        vel: dir * speed,
                        damage: 12,
                        lifetime: 0.34,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(6.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.shotgun.clone(), 0.48);
            shake.add_trauma(0.32);
            80.0
        }
        BroType::BroHard => {
            // Dual SMGs: fast, light rounds with a loose spray
            let spread = progress.range_f32(-0.05, 0.05);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 400.0,
                    damage: 7,
                    lifetime: 0.8,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(7.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.rifle.clone(), 0.22);
            shake.add_trauma(0.06);
            6.0
        }
        BroType::MacBrover => {
            // TNT: thrown bundle that sticks where it lands and chews through cover
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Tnt,
                    vel: Vec2::new(facing * 150.0, 165.0),
                    damage: 15,
                    lifetime: 1.15,
                    gravity_scale: 0.78,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 46.0,
                    blast_damage: 115,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.tnt.clone(),
                    custom_size: Some(Vec2::new(7.0, 9.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.35);
            shake.add_trauma(0.1);
            20.0
        }
        BroType::Brade => {
            // Katana swipe: a wide melee arc that also deflects incoming fire
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 22.0, 0.0),
                    half_extents: Vec2::new(15.0, 11.0),
                    damage: 26,
                    facing,
                    lifetime: 0.1,
                    applied: false,
                    stun: 0.0,
                    knockup: 0.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(20.0, 20.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 22.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.42);
            2.0
        }
        BroType::BroDredd => {
            // Lawgiver: semi-auto rounds that home onto enemies and ricochet.
            let spread = progress.range_f32(-0.04, 0.04);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Lawgiver,
                    vel: dir * 330.0,
                    damage: 12,
                    lifetime: 1.8,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 2,
                    homing: 320.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(9.0, 4.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.rifle.clone(), 0.3);
            shake.add_trauma(0.1);
            12.0
        }
        BroType::BroInBlack => {
            // Noisy Cricket: tiny gun, absurd recoil.
            let dir = Vec2::new(facing, 0.0);
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 420.0,
                    damage: 30,
                    lifetime: 0.6,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(10.0, 4.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.5);
            shake.add_trauma(0.35);
            35.0
        }
        BroType::Snake => {
            // Silenced MAC-10s: short quiet bursts, no recoil.
            let spread = progress.range_f32(-0.05, 0.05);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 380.0,
                    damage: 5,
                    lifetime: 0.5,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(7.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.12);
            shake.add_trauma(0.03);
            4.0
        }
        BroType::Brominator => {
            // Minigun: spin-up handled by the player state; recoil shoves him back.
            let spread = progress.range_f32(-0.07, 0.07);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 380.0,
                    damage: 6,
                    lifetime: 0.7,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(8.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.rifle.clone(), 0.4);
            shake.add_trauma(0.08);
            28.0
        }
        BroType::Brobocop => {
            // Auto-9: tap for single shots, release a charge for a cone burst.
            if charged {
                for i in 0..6 {
                    let angle = (i as f32 - 2.5) * 0.07;
                    let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                    commands.spawn((
                        LevelEntity,
                        Projectile {
                            kind: ProjectileKind::Bullet,
                            vel: dir * 380.0,
                            damage: 9,
                            lifetime: 0.7,
                            gravity_scale: 0.0,
                            stuck: false,
                            smoke_timer: 0.0,
                            blast_radius: 0.0,
                            blast_damage: 0,
                            bounces: 0,
                            homing: 0.0,
                        },
                        Sprite {
                            image: sprites.bullet.clone(),
                            flip_x: facing < 0.0,
                            custom_size: Some(Vec2::new(7.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                    ));
                }
            } else {
                let dir = Vec2::new(facing, 0.0);
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Bullet,
                        vel: dir * 380.0,
                        damage: 9,
                        lifetime: 0.7,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(7.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.rifle.clone(), 0.3);
            shake.add_trauma(0.09);
            14.0
        }
        BroType::Indiana => {
            // Whip: a long-reach lash that yanks enemies towards Indy.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 30.0, 0.0),
                    half_extents: Vec2::new(22.0, 10.0),
                    damage: 18,
                    facing,
                    lifetime: 0.12,
                    applied: false,
                    stun: 0.0,
                    knockup: 0.0,
                    pull: 210.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(30.0, 14.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 30.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.4);
            6.0
        }
        BroType::Ash => {
            // Boomstick: eight pellets in a wall of buckshot.
            for i in 0..8 {
                let angle = (i as f32 - 3.5) * 0.075 + progress.range_f32(-0.02, 0.02);
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                let speed = progress.range_f32(260.0, 330.0);
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Pellet,
                        vel: dir * speed,
                        damage: 9,
                        lifetime: 0.3,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(6.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.shotgun.clone(), 0.55);
            shake.add_trauma(0.34);
            80.0
        }
        BroType::Anderbro => {
            // Punch: short reach, launches enemies across the arena.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 12.0, 0.0),
                    half_extents: Vec2::new(10.0, 10.0),
                    damage: 10,
                    facing,
                    lifetime: 0.1,
                    applied: false,
                    stun: 0.0,
                    knockup: 40.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(16.0, 16.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 12.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.5);
            shake.add_trauma(0.12);
            3.0
        }
        BroType::Boondock => {
            // Dual Berettas: one round from each gun.
            for spread in [-0.05_f32, 0.05] {
                let dir = Vec2::new(facing, spread).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Bullet,
                        vel: dir * 360.0,
                        damage: 8,
                        lifetime: 0.8,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(8.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.rifle.clone(), 0.28);
            shake.add_trauma(0.09);
            10.0
        }
        BroType::Brochete => {
            // Dual machetes: thrown blades that chop through the crowd.
            for spread in [-0.06_f32, 0.06] {
                let dir = Vec2::new(facing, spread).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Machete,
                        vel: dir * 300.0,
                        damage: 14,
                        lifetime: 0.45,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.machete.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(10.0, 4.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.melee.clone(), 0.35);
            shake.add_trauma(0.08);
            8.0
        }
        BroType::Bronan => {
            // Atlantean sword: a heavy chop that sends enemies flying.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 14.0, 0.0),
                    half_extents: Vec2::new(13.0, 11.0),
                    damage: 25,
                    facing,
                    lifetime: 0.12,
                    applied: false,
                    stun: 0.0,
                    knockup: 140.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(22.0, 22.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 14.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.55);
            shake.add_trauma(0.18);
            10.0
        }
        BroType::Ripbro => {
            // Pulse rifle: tag-and-gib. A hit stuns briefly; a stunned target
            // detonates from the next round.
            let spread = progress.range_f32(-0.03, 0.03);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Pulse,
                    vel: dir * 380.0,
                    damage: 2,
                    lifetime: 0.8,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(8.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.rifle.clone(), 0.3);
            shake.add_trauma(0.1);
            8.0
        }
        BroType::TimeBro => {
            // Timecop Broretta: a burst of light rounds.
            for i in 0..3 {
                let spread = progress.range_f32(-0.06, 0.06);
                let dir = Vec2::new(facing, spread).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Bullet,
                        vel: dir * 400.0,
                        damage: 5,
                        lifetime: 0.55,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(7.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + (i as f32 - 1.0) * 1.5, Z_PROJECTILES),
                ));
            }
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.rifle.clone(), 0.25);
            shake.add_trauma(0.07);
            6.0
        }
        BroType::Broniversal => {
            // Protector: a shove-full of buckshot.
            for i in 0..4 {
                let angle = (i as f32 - 1.5) * 0.08;
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Pellet,
                        vel: dir * 300.0,
                        damage: 8,
                        lifetime: 0.32,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(6.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.shotgun.clone(), 0.45);
            shake.add_trauma(0.28);
            70.0
        }
        BroType::Broddock => {
            // Grenade launcher: quick, sharp little grenades.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Grenade,
                    vel: Vec2::new(facing * 210.0, 160.0),
                    damage: 10,
                    lifetime: 0.9,
                    gravity_scale: 0.7,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 34.0,
                    blast_damage: 70,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.grenade.clone(),
                    custom_size: Some(Vec2::new(7.0, 7.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 3.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.3);
            shake.add_trauma(0.14);
            16.0
        }
        BroType::Cherry => {
            // Machine-gun leg: rapid rounds with a light kick.
            let spread = progress.range_f32(-0.06, 0.06);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 400.0,
                    damage: 5,
                    lifetime: 0.5,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(7.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.16);
            shake.add_trauma(0.05);
            5.0
        }
        BroType::BroMax => {
            // Dragon's Breath: buckshot that leaves burning ground.
            for i in 0..5 {
                let angle = (i as f32 - 2.0) * 0.07;
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::FirePellet,
                        vel: dir * 300.0,
                        damage: 7,
                        lifetime: 0.35,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(7.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.shotgun.clone(), 0.5);
            shake.add_trauma(0.3);
            65.0
        }
        BroType::Brode => {
            // Hattori Hanzo katana: a wide, heavy swing.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 13.0, 0.0),
                    half_extents: Vec2::new(13.0, 11.0),
                    damage: 16,
                    facing,
                    lifetime: 0.12,
                    applied: false,
                    stun: 0.0,
                    knockup: 60.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(22.0, 22.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 13.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.5);
            shake.add_trauma(0.16);
            9.0
        }
        BroType::Dbs7 => {
            // Walther PPK: silenced, precise, no one reacts.
            let dir = Vec2::new(facing, 0.0);
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 400.0,
                    damage: 9,
                    lifetime: 0.8,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(8.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.1);
            shake.add_trauma(0.03);
            5.0
        }
        BroType::Brodator => {
            // Spear Throw: a heavy dart that skews through the crowd.
            let dir = Vec2::new(facing, 0.0);
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Slug,
                    vel: dir * 380.0,
                    damage: 14,
                    lifetime: 1.0,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 2,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.machete.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(12.0, 4.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.4);
            shake.add_trauma(0.12);
            14.0
        }
        BroType::Brocketeer => {
            // Luger: peppy little pistol.
            let dir = Vec2::new(facing, 0.0);
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 360.0,
                    damage: 8,
                    lifetime: 0.7,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(8.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.24);
            shake.add_trauma(0.08);
            8.0
        }
        BroType::Broheart => {
            // Claymore: a huge 1x2 swing.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 13.0, 0.0),
                    half_extents: Vec2::new(12.0, 15.0),
                    damage: 24,
                    facing,
                    lifetime: 0.12,
                    applied: false,
                    stun: 0.0,
                    knockup: 90.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(24.0, 24.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 13.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.55);
            shake.add_trauma(0.2);
            12.0
        }
        BroType::Brofessional => {
            // Suppressed Beretta: quiet, no knockback, no reactions.
            let dir = Vec2::new(facing, 0.0);
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 400.0,
                    damage: 8,
                    lifetime: 0.6,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(8.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.14);
            shake.add_trauma(0.03);
            4.0
        }
        BroType::Broden => {
            // Lightning: short, fast, sputtering arcs.
            let spread = progress.range_f32(-0.05, 0.05);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 420.0,
                    damage: 12,
                    lifetime: 0.24,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(9.0, 4.0)),
                    color: Color::srgb(0.6, 0.85, 1.0),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.3);
            shake.add_trauma(0.08);
            3.0
        }
        BroType::Brolander => {
            // MacLeod long sword: a heavy two-handed slash.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 14.0, 0.0),
                    half_extents: Vec2::new(13.0, 11.0),
                    damage: 15,
                    facing,
                    lifetime: 0.12,
                    applied: false,
                    stun: 0.0,
                    knockup: 80.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(22.0, 22.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 14.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.5);
            shake.add_trauma(0.18);
            8.0
        }
        BroType::DirtyBrory => {
            // .44 Magnum: slow, punchy, punches through.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Slug,
                    vel: Vec2::new(facing * 420.0, 0.0),
                    damage: 14,
                    lifetime: 0.9,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 1,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(10.0, 4.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.5);
            shake.add_trauma(0.3);
            40.0
        }
        BroType::TankBro => {
            // Bazooka: one fat rocket every second.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Rocket,
                    vel: Vec2::new(facing * 220.0, 0.0),
                    damage: 30,
                    lifetime: 1.8,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 50.0,
                    blast_damage: 100,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.rocket.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(14.0, 8.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.55);
            shake.add_trauma(0.3);
            70.0
        }
        BroType::BroLee => {
            // Kung fu: fast fists and nunchucks up close.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 12.0, 0.0),
                    half_extents: Vec2::new(11.0, 10.0),
                    damage: 14,
                    facing,
                    lifetime: 0.1,
                    applied: false,
                    stun: 0.0,
                    knockup: 30.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(18.0, 18.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 12.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.4);
            shake.add_trauma(0.1);
            4.0
        }
        BroType::Xebro => {
            // Sword swing with a bit of spring behind it.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 13.0, 0.0),
                    half_extents: Vec2::new(12.0, 11.0),
                    damage: 15,
                    facing,
                    lifetime: 0.12,
                    applied: false,
                    stun: 0.0,
                    knockup: 60.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(20.0, 20.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 13.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.45);
            shake.add_trauma(0.14);
            8.0
        }
        BroType::DemolitionBro => {
            // Demolition grenade: bounces until the trigger pull sets it off.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::DemoGrenade,
                    vel: Vec2::new(facing * 200.0, 240.0),
                    damage: 15,
                    lifetime: 3.0,
                    gravity_scale: 1.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 42.0,
                    blast_damage: 95,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.grenade.clone(),
                    color: Color::srgb(0.55, 0.8, 1.0),
                    custom_size: Some(Vec2::new(7.0, 9.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.35);
            14.0
        }
        BroType::BurtBrommer => {
            // Sniper rifle: a heavy round that pins through the crowd.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Slug,
                    vel: Vec2::new(facing * 750.0, 0.0),
                    damage: 26,
                    lifetime: 0.8,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 2,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(13.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.6);
            shake.add_trauma(0.25);
            25.0
        }
        BroType::SethBrondle => {
            // Acid spit: a green gobbet that chews through cover.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Acid,
                    vel: Vec2::new(facing * 260.0, 50.0),
                    damage: 9,
                    lifetime: 1.0,
                    gravity_scale: 0.5,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(9.0, 6.0)),
                    color: Color::srgb(0.45, 0.9, 0.3),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.flame.clone(), 0.3);
            5.0
        }
        BroType::Broffy => {
            // Wooden stake: thrown hard enough to pin the night baddies.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Knife,
                    vel: Vec2::new(facing * 420.0, 0.0),
                    damage: 16,
                    lifetime: 0.45,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.knife.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(10.0, 3.0)),
                    color: Color::srgb(0.72, 0.5, 0.28),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.4);
            6.0
        }
        BroType::Desperabro => {
            // Twin shotguns: both barrels roar at once.
            for dy in [-3.0_f32, 3.0] {
                let spread = progress.range_f32(-0.1, 0.1);
                let dir = Vec2::new(facing, spread).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Pellet,
                        vel: dir * 300.0,
                        damage: 7,
                        lifetime: 0.38,
                        gravity_scale: 0.4,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(5.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + dy, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.shotgun.clone(), 0.5);
            shake.add_trauma(0.2);
            30.0
        }
        BroType::BroneyRoss => {
            // Twin Kimbers: a pair of .45s, one from each hand.
            for dy in [-3.0_f32, 3.0] {
                let spread = progress.range_f32(-0.04, 0.04);
                let dir = Vec2::new(facing, spread).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Bullet,
                        vel: dir * 480.0,
                        damage: 9,
                        lifetime: 0.6,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(8.0, 4.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + dy, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.rifle.clone(), 0.25);
            shake.add_trauma(0.06);
            5.0
        }
        BroType::LeeBroxmas => {
            // Throwing knives: silent, quick blades thrown straight ahead.
            let spread = progress.range_f32(-0.03, 0.03);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Knife,
                    vel: dir * 360.0,
                    damage: 14,
                    lifetime: 0.55,
                    gravity_scale: 0.08,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.knife.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(10.0, 4.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 1.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.35);
            4.0
        }
        BroType::BronnarJensen => {
            // Sticky bomb launcher: lobs a heavy timed charge that clings to surfaces.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::C4,
                    vel: Vec2::new(facing * 245.0, 95.0),
                    damage: 22,
                    lifetime: 0.85,
                    gravity_scale: 0.72,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 40.0,
                    blast_damage: 90,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.tnt.clone(),
                    custom_size: Some(Vec2::new(7.0, 9.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.38);
            shake.add_trauma(0.16);
            26.0
        }
        BroType::BroCaesar => {
            // M134 Minigun: relentless spray of lead with heavy recoil.
            let spread = progress.range_f32(-0.08, 0.08);
            let dir = Vec2::new(facing, spread).normalize();
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: dir * 390.0,
                    damage: 6,
                    lifetime: 0.7,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(8.0, 3.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.rifle.clone(), 0.38);
            shake.add_trauma(0.08);
            24.0
        }
        BroType::BroctorDeath => {
            // Directed knife: fast aggressive blade combo with forward lunge.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 14.0, 0.0),
                    half_extents: Vec2::new(14.0, 11.0),
                    damage: 22,
                    facing,
                    lifetime: 0.12,
                    applied: false,
                    stun: 0.0,
                    knockup: 55.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(22.0, 20.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 14.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.5);
            shake.add_trauma(0.14);
            -45.0
        }
        BroType::TollBroad => {
            // Dragon's Breath shotgun: scorching buckshot that leaves flames behind.
            for i in 0..5 {
                let angle = (i as f32 - 2.0) * 0.075;
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::FirePellet,
                        vel: dir * 310.0,
                        damage: 8,
                        lifetime: 0.35,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        color: Color::srgb(1.0, 0.7, 0.35),
                        custom_size: Some(Vec2::new(7.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.shotgun.clone(), 0.5);
            shake.add_trauma(0.28);
            58.0
        }
        BroType::TrentBroser => {
            // AA-12 automatic shotgun: rapid-fire drum buckshot.
            for i in 0..4 {
                let angle = (i as f32 - 1.5) * 0.08 + progress.range_f32(-0.02, 0.02);
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                let speed = progress.range_f32(290.0, 335.0);
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Pellet,
                        vel: dir * speed,
                        damage: 7,
                        lifetime: 0.34,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(6.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            spawn_shell_casing(
                commands,
                sprites,
                progress,
                pos - Vec2::new(facing * 4.0, 0.0),
                facing,
            );
            sounds.play(commands, sounds.shotgun.clone(), 0.42);
            shake.add_trauma(0.22);
            32.0
        }
    }
}
/// Fires the current Bro's special ability (uses 1 charge) and returns recoil.
#[allow(clippy::too_many_arguments)]
pub fn fire_special_weapon(
    commands: &mut Commands,
    sprites: &GameSprites,
    sounds: &SoundBank,
    progress: &mut GameProgress,
    shake: &mut ScreenShake,
    bro: BroType,
    pos: Vec2,
    facing: f32,
    gadget: u8,
) -> f32 {
    match bro {
        BroType::Rambro => {
            // Bouncing Infantry Grenade
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Grenade,
                    vel: Vec2::new(facing * 185.0, 175.0),
                    damage: 25,
                    lifetime: 1.2,
                    gravity_scale: 0.72,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 48.0,
                    blast_damage: 105,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.grenade.clone(),
                    custom_size: Some(Vec2::new(8.0, 8.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 3.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.jump.clone(), 0.35);
            15.0
        }
        BroType::Brommando => {
            // Rocket Salvo: five rockets in a sinusoidal wave pattern
            for &angle in &[-0.26_f32, -0.13, 0.0, 0.13, 0.26] {
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                let jitter = progress.range_f32(-10.0, 10.0);
                spawn_rocket(commands, sprites, pos, dir * (230.0 + jitter), 1.6);
            }
            sounds.play(commands, sounds.rocket.clone(), 0.6);
            shake.add_trauma(0.45);
            125.0
        }
        BroType::Broracus => {
            // Incendiary Grenade: explodes and sprays burning fuel around
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::FireGrenade,
                    vel: Vec2::new(facing * 170.0, 165.0),
                    damage: 20,
                    lifetime: 1.1,
                    gravity_scale: 0.76,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 52.0,
                    blast_damage: 95,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.fire_grenade.clone(),
                    custom_size: Some(Vec2::new(8.0, 8.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 3.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.4);
            16.0
        }
        BroType::Brodell => {
            // Air Strike beacon: sticks where it lands, then calls five missiles from above
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Beacon,
                    vel: Vec2::new(facing * 150.0, 170.0),
                    damage: 0,
                    lifetime: 0.55,
                    gravity_scale: 0.8,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.beacon.clone(),
                    custom_size: Some(Vec2::new(7.0, 5.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.checkpoint.clone(), 0.4);
            14.0
        }
        BroType::BroHard => {
            // Flashbang: bounces, then pops with a blinding concussive flash
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Flashbang,
                    vel: Vec2::new(facing * 175.0, 185.0),
                    damage: 0,
                    lifetime: 1.05,
                    gravity_scale: 0.75,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.flashbang.clone(),
                    custom_size: Some(Vec2::new(8.0, 8.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 3.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.jump.clone(), 0.3);
            14.0
        }
        BroType::MacBrover => {
            // Turkey Bomb: curious enemies wander up to it before the big pop
            let turkey = commands
                .spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::TurkeyBomb,
                        vel: Vec2::new(facing * 135.0, 150.0),
                        damage: 0,
                        lifetime: 4.2,
                        gravity_scale: 0.85,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 58.0,
                        blast_damage: 140,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.turkey.clone(),
                        custom_size: Some(Vec2::new(11.0, 9.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 3.0, Z_PROJECTILES),
                ))
                .id();
            commands.entity(turkey).insert(TurkeyBomb);
            commands.entity(turkey).insert(Lure);
            sounds.play(commands, sounds.jump.clone(), 0.3);
            12.0
        }
        BroType::Brade => {
            // Air Dash: hurl Brade forward, blade leading, untouchable mid-flight.
            // Negative recoil doubles as the dash impulse.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 30.0, 0.0),
                    half_extents: Vec2::new(42.0, 11.0),
                    damage: 30,
                    facing,
                    lifetime: 0.12,
                    applied: false,
                    stun: 0.0,
                    knockup: 0.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(24.0, 24.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 30.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.5);
            -420.0
        }
        BroType::BroDredd => {
            // RC missile: fire and forget, chases the nearest living enemy.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Rocket,
                    vel: Vec2::new(facing * 240.0, 0.0),
                    damage: 20,
                    lifetime: 2.2,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 34.0,
                    blast_damage: 80,
                    bounces: 0,
                    homing: 260.0,
                },
                Sprite {
                    image: sprites.rocket.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(12.0, 6.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.5);
            shake.add_trauma(0.2);
            40.0
        }
        BroType::BroInBlack => {
            // Neuralyzer: a blinding sweep that leaves patrols dazed and wandering.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::NeuralWave,
                    vel: Vec2::new(facing * 520.0, 0.0),
                    damage: 0,
                    lifetime: 0.55,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(26.0, 26.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 10.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.alert.clone(), 0.4);
            10.0
        }
        BroType::Snake => {
            // Hologram: a projected double that patrols drift toward, then fades.
            commands.spawn((
                LevelEntity,
                Hologram { life: 12.0 },
                Lure,
                Sprite {
                    image: sprites.snake.clone(),
                    color: Color::srgba(0.6, 0.9, 1.0, 0.45),
                    custom_size: Some(Vec2::new(16.0, 16.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 24.0, pos.y, Z_PROPS),
            ));
            sounds.play(commands, sounds.checkpoint.clone(), 0.3);
            8.0
        }
        BroType::Brominator => {
            // Endoskeleton: sheds the flesh, invincible for 5.5s. One charge only.
            0.0
        }
        BroType::Brobocop => {
            // Targeting system: three homing rounds seek out the nearest targets.
            for dy in [-10.0_f32, 0.0, 10.0] {
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Rocket,
                        vel: Vec2::new(facing * 220.0, dy),
                        damage: 12,
                        lifetime: 1.6,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 20.0,
                        blast_damage: 40,
                        bounces: 0,
                        homing: 300.0,
                    },
                    Sprite {
                        image: sprites.rocket.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(12.0, 6.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + dy * 0.4, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.rocket.clone(), 0.45);
            shake.add_trauma(0.2);
            30.0
        }
        BroType::Indiana => {
            // Revolver slug: punches through two enemies in a line.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Slug,
                    vel: Vec2::new(facing * 360.0, 0.0),
                    damage: 26,
                    lifetime: 1.0,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 2,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(10.0, 4.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.45);
            shake.add_trauma(0.22);
            60.0
        }
        BroType::Ash => {
            // Chainsaw Massacre: lunge forward, sawing everything on the way.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 34.0, 0.0),
                    half_extents: Vec2::new(40.0, 12.0),
                    damage: 28,
                    facing,
                    lifetime: 0.14,
                    applied: false,
                    stun: 0.0,
                    knockup: 0.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(36.0, 20.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 34.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.6);
            shake.add_trauma(0.2);
            -360.0
        }
        BroType::Anderbro => {
            // Bullet Shield: reflect everything for a couple of seconds.
            0.0
        }
        BroType::Boondock => {
            // Backup: Bro Duce opens up on the nearest target.
            for dy in [-6.0_f32, 6.0] {
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Bullet,
                        vel: Vec2::new(facing * 300.0, dy),
                        damage: 10,
                        lifetime: 0.9,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 300.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(8.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.rifle.clone(), 0.4);
            shake.add_trauma(0.15);
            12.0
        }
        BroType::Brochete => {
            // Machete Flurry: a rotating fan of thrown blades.
            for i in 0..10 {
                let angle = -0.38 + i as f32 * 0.085;
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Machete,
                        vel: dir * 280.0,
                        damage: 15,
                        lifetime: 0.5,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.machete.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(10.0, 4.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.melee.clone(), 0.5);
            shake.add_trauma(0.18);
            16.0
        }
        BroType::Bronan => {
            // Lunging Slam: hurl Bronan forward, sword first.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Shockwave,
                    vel: Vec2::new(facing * 260.0, 0.0),
                    damage: 25,
                    lifetime: 0.55,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.shockwave.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(20.0, 12.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 12.0, pos.y + PLAYER_HALF_H, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.6);
            shake.add_trauma(0.25);
            -380.0
        }
        BroType::Ripbro => {
            // Flamethrower: a hissing wall of fire.
            for &angle in &[-0.14_f32, 0.0, 0.14] {
                let dir = Vec2::new(facing * angle.cos(), angle.sin()).normalize();
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Flame,
                        vel: dir * 240.0,
                        damage: 8,
                        lifetime: 0.42,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.flame.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(9.0, 9.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.flame.clone(), 0.4);
            shake.add_trauma(0.08);
            4.0
        }
        BroType::TimeBro => {
            // Time Slow: the world crawls for eight seconds. The timer ticks
            // down in update_player.
            commands.insert_resource(TimeSlow { timer: 8.0 });
            sounds.play(commands, sounds.jump.clone(), 0.35);
            0.0
        }
        BroType::Broniversal => {
            // Adrenaline: sprint faster and fire quicker for a few seconds.
            0.0
        }
        BroType::Broddock => {
            // Cluster Bomb: three bomblets in one throw.
            for (vx, vy) in [(190.0_f32, 200.0), (120.0, 230.0), (60.0, 170.0)] {
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Grenade,
                        vel: Vec2::new(facing * vx, vy),
                        damage: 8,
                        lifetime: 1.0,
                        gravity_scale: 0.72,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 30.0,
                        blast_damage: 55,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.grenade.clone(),
                        custom_size: Some(Vec2::new(6.0, 6.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 3.0, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.rocket.clone(), 0.35);
            18.0
        }
        BroType::Cherry => {
            // Rocket Jump: a round under the boots and an upwards kick.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Rocket,
                    vel: Vec2::new(facing * 30.0, -260.0),
                    damage: 10,
                    lifetime: 0.6,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 30.0,
                    blast_damage: 30,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.rocket.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(12.0, 6.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y - PLAYER_HALF_H - 2.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.5);
            shake.add_trauma(0.2);
            6.0
        }
        BroType::BroMax => {
            // Bromerang: flies out, spins, comes back to the thrower.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bomerang,
                    vel: Vec2::new(facing * 240.0, 0.0),
                    damage: 6,
                    lifetime: 1.4,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.bomerang.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(10.0, 6.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.jump.clone(), 0.3);
            10.0
        }
        BroType::Brode => {
            // Exploding Heart: rush forward and detonate the first contact.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 32.0, 0.0),
                    half_extents: Vec2::new(38.0, 12.0),
                    damage: 34,
                    facing,
                    lifetime: 0.14,
                    applied: false,
                    stun: 0.0,
                    knockup: 0.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(32.0, 20.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 32.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.6);
            shake.add_trauma(0.22);
            -340.0
        }
        BroType::Dbs7 => {
            // Gadget cycle: martini, jetpack, laser watch, mook disguise.
            match gadget % 4 {
                0 => {
                    // Vodka Martini: a thrown bottle that detonates.
                    commands.spawn((
                        LevelEntity,
                        Projectile {
                            kind: ProjectileKind::Grenade,
                            vel: Vec2::new(facing * 150.0, 140.0),
                            damage: 8,
                            lifetime: 0.9,
                            gravity_scale: 0.7,
                            stuck: false,
                            smoke_timer: 0.0,
                            blast_radius: 30.0,
                            blast_damage: 45,
                            bounces: 0,
                            homing: 0.0,
                        },
                        Sprite {
                            image: sprites.grenade.clone(),
                            custom_size: Some(Vec2::new(6.0, 6.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y + 3.0, Z_PROJECTILES),
                    ));
                }
                2 => {
                    // Laser Omega Wristwatch: a piercing beam down the line.
                    commands.spawn((
                        LevelEntity,
                        Projectile {
                            kind: ProjectileKind::Slug,
                            vel: Vec2::new(facing * 600.0, 0.0),
                            damage: 15,
                            lifetime: 0.8,
                            gravity_scale: 0.0,
                            stuck: false,
                            smoke_timer: 0.0,
                            blast_radius: 0.0,
                            blast_damage: 0,
                            bounces: 2,
                            homing: 0.0,
                        },
                        Sprite {
                            image: sprites.bullet.clone(),
                            flip_x: facing < 0.0,
                            custom_size: Some(Vec2::new(14.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                    ));
                }
                3 => {
                    // Mook Disguise: a confusing flash, enemies forget him.
                    commands.spawn((
                        LevelEntity,
                        Projectile {
                            kind: ProjectileKind::NeuralWave,
                            vel: Vec2::new(facing * 520.0, 0.0),
                            damage: 0,
                            lifetime: 0.55,
                            gravity_scale: 0.0,
                            stuck: false,
                            smoke_timer: 0.0,
                            blast_radius: 0.0,
                            blast_damage: 0,
                            bounces: 0,
                            homing: 0.0,
                        },
                        Sprite {
                            image: sprites.slash.clone(),
                            flip_x: facing < 0.0,
                            custom_size: Some(Vec2::new(26.0, 26.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + facing * 10.0, pos.y, Z_FX),
                    ));
                }
                _ => {}
            }
            sounds.play(commands, sounds.jump.clone(), 0.3);
            8.0
        }
        BroType::Brodator => {
            // The Hunt: camouflage plus auto-targeting plasma.
            for dy in [-6.0_f32, 6.0] {
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Rocket,
                        vel: Vec2::new(facing * 200.0, dy),
                        damage: 15,
                        lifetime: 1.4,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 20.0,
                        blast_damage: 30,
                        bounces: 0,
                        homing: 280.0,
                    },
                    Sprite {
                        image: sprites.rocket.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(12.0, 6.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + dy * 0.4, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.rocket.clone(), 0.4);
            shake.add_trauma(0.16);
            14.0
        }
        BroType::Brocketeer => {
            // Rocket Dive: drop like a rock, shockwave on the ground.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Shockwave,
                    vel: Vec2::new(facing * 260.0, 0.0),
                    damage: 22,
                    lifetime: 0.55,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.shockwave.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(20.0, 12.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 12.0, pos.y + PLAYER_HALF_H, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.5);
            shake.add_trauma(0.2);
            -240.0
        }
        BroType::Broheart => {
            // Freedom Rush: panic waves both ways; the sprint boost hooks in
            // update_player.
            for dir in [-1.0_f32, 1.0] {
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::NeuralWave,
                        vel: Vec2::new(dir * 480.0, 0.0),
                        damage: 0,
                        lifetime: 0.55,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.slash.clone(),
                        flip_x: dir < 0.0,
                        custom_size: Some(Vec2::new(26.0, 26.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + dir * 10.0, pos.y, Z_FX),
                ));
            }
            sounds.play(commands, sounds.alert.clone(), 0.5);
            shake.add_trauma(0.25);
            0.0
        }
        BroType::Brofessional => {
            // Brotilda: a slow targeting sweep that rakes the line.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::BrotildaWave,
                    vel: Vec2::new(facing * 240.0, 0.0),
                    damage: 6,
                    lifetime: 0.8,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(18.0, 30.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 12.0, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.4);
            10.0
        }
        BroType::Broden => {
            // Torpedo Lunge: blast off and spear the whole line ahead.
            for i in 0..4 {
                let offset = 12.0 + i as f32 * 24.0;
                commands.spawn((
                    LevelEntity,
                    MeleeSlash {
                        pos: pos + Vec2::new(facing * offset, 0.0),
                        half_extents: Vec2::new(13.0, 11.0),
                        damage: 20,
                        facing,
                        lifetime: 0.22,
                        applied: false,
                        stun: 0.0,
                        knockup: 60.0,
                        pull: 0.0,
                    },
                    Sprite {
                        image: sprites.slash.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(24.0, 20.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + facing * offset, pos.y, Z_FX),
                ));
            }
            sounds.play(commands, sounds.melee.clone(), 0.5);
            shake.add_trauma(0.25);
            -420.0
        }
        BroType::Brolander => {
            // The Quickening: lightning convulses everything around him.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: Vec2::ZERO,
                    damage: 0,
                    lifetime: 0.06,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 70.0,
                    blast_damage: 40,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    custom_size: Some(Vec2::new(64.0, 64.0)),
                    color: Color::srgba(1.0, 0.95, 0.55, 0.4),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.alert.clone(), 0.5);
            shake.add_trauma(0.35);
            0.0
        }
        BroType::DirtyBrory => {
            // Molotov: a lobbed bottle that bursts into a fan of flames.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::FireGrenade,
                    vel: Vec2::new(facing * 170.0, 200.0),
                    damage: 10,
                    lifetime: 1.1,
                    gravity_scale: 1.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 22.0,
                    blast_damage: 12,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.fire_grenade.clone(),
                    custom_size: Some(Vec2::new(8.0, 8.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 4.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.3);
            6.0
        }
        BroType::TankBro => {
            // Tank Summon: a spare tank drops from the sky and detonates.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Rocket,
                    vel: Vec2::new(0.0, -320.0),
                    damage: 30,
                    lifetime: 1.2,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 50.0,
                    blast_damage: 100,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.falling_tank.clone(),
                    custom_size: Some(Vec2::new(18.0, 16.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 46.0, pos.y + 70.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.5);
            shake.add_trauma(0.2);
            0.0
        }
        BroType::BroLee => {
            // Kung Fu Mastery: a spinning flurry while the world crawls.
            commands.insert_resource(TimeSlow { timer: 6.0 });
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 14.0, 0.0),
                    half_extents: Vec2::new(15.0, 12.0),
                    damage: 22,
                    facing,
                    lifetime: 0.18,
                    applied: false,
                    stun: 0.35,
                    knockup: 110.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(26.0, 22.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 14.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.6);
            shake.add_trauma(0.2);
            0.0
        }
        BroType::Xebro => {
            // Chakram: a spinning blade that ricochets and loops back.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Chakram,
                    vel: Vec2::new(facing * 300.0, 40.0),
                    damage: 8,
                    lifetime: 1.6,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 3,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.chakram.clone(),
                    custom_size: Some(Vec2::new(14.0, 14.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.4);
            5.0
        }
        BroType::DemolitionBro => {
            // Cryo grenade: freezes the crowd and walls off the lane in ice.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::CryoGrenade,
                    vel: Vec2::new(facing * 170.0, 210.0),
                    damage: 18,
                    lifetime: 1.1,
                    gravity_scale: 1.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 46.0,
                    blast_damage: 18,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.grenade.clone(),
                    color: Color::srgb(0.55, 0.85, 1.0),
                    custom_size: Some(Vec2::new(7.0, 9.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.4);
            8.0
        }
        BroType::BurtBrommer => {
            // Magic bullet: never misses, always finds the target.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Bullet,
                    vel: Vec2::new(facing * 260.0, 30.0),
                    damage: 40,
                    lifetime: 2.5,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 500.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(11.0, 4.0)),
                    color: Color::srgb(1.0, 0.85, 0.3),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rifle.clone(), 0.6);
            shake.add_trauma(0.2);
            18.0
        }
        BroType::SethBrondle => {
            // The blink itself hooks into movement; leave an acid shimmer.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos,
                    half_extents: Vec2::new(9.0, 11.0),
                    damage: 6,
                    facing,
                    lifetime: 0.15,
                    applied: false,
                    stun: 0.0,
                    knockup: 20.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    custom_size: Some(Vec2::new(16.0, 20.0)),
                    color: Color::srgba(0.6, 1.0, 0.6, 0.5),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.alert.clone(), 0.4);
            0.0
        }
        BroType::Broffy => {
            // Holy water: purging flames and a blessing against death.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::FireGrenade,
                    vel: Vec2::new(facing * 120.0, 130.0),
                    damage: 14,
                    lifetime: 0.9,
                    gravity_scale: 1.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 26.0,
                    blast_damage: 14,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.grenade.clone(),
                    color: Color::srgb(0.6, 0.95, 1.0),
                    custom_size: Some(Vec2::new(7.0, 9.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.rocket.clone(), 0.35);
            7.0
        }
        BroType::Desperabro => {
            // Mariachi band rolls out: the crowd dances, then the volley.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Mariachi,
                    vel: Vec2::new(facing * 200.0, 0.0),
                    damage: 0,
                    lifetime: 0.25,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    custom_size: Some(Vec2::new(20.0, 20.0)),
                    color: Color::srgb(0.8, 0.4, 1.0),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 10.0, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.alert.clone(), 0.5);
            5.0
        }
        BroType::BroneyRoss => {
            // Sticky bombs: lob a pair that cling and chew.
            for i in 0..2i32 {
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::C4,
                        vel: Vec2::new(facing * (80.0 + i as f32 * 30.0), 170.0 + i as f32 * 40.0),
                        damage: 20,
                        lifetime: 0.6 + i as f32 * 0.15,
                        gravity_scale: 0.9,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 38.0,
                        blast_damage: 90,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.grenade.clone(),
                        color: Color::srgb(1.0, 0.6, 0.3),
                        custom_size: Some(Vec2::new(6.0, 8.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 2.0, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.rocket.clone(), 0.45);
            10.0
        }
        BroType::LeeBroxmas => {
            // Knife rain: throw a sweeping overhead arc of blades that rain down.
            for i in 0..9i32 {
                let frac = i as f32 / 8.0;
                let vx = facing * (75.0 + frac * 215.0);
                let vy = 155.0 + (1.0 - (frac - 0.45).abs() * 1.4).max(0.0) * 115.0;
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Knife,
                        vel: Vec2::new(vx, vy),
                        damage: 16,
                        lifetime: 1.25,
                        gravity_scale: 0.65,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.knife.clone(),
                        flip_x: facing < 0.0,
                        custom_size: Some(Vec2::new(10.0, 4.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 4.0, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.melee.clone(), 0.55);
            shake.add_trauma(0.16);
            12.0
        }
        BroType::BronnarJensen => {
            // RC Car Bomb: rolls along the ground and detonates on target or fuse.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::RcCar,
                    vel: Vec2::new(facing * 165.0, 35.0),
                    damage: 25,
                    lifetime: 2.2,
                    gravity_scale: 0.9,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 52.0,
                    blast_damage: 115,
                    bounces: 2,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.rc_car.clone(),
                    flip_x: facing < 0.0,
                    custom_size: Some(Vec2::new(12.0, 8.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.jump.clone(), 0.42);
            shake.add_trauma(0.14);
            10.0
        }
        BroType::BroCaesar => {
            // Minigun Jump: shockwaves sweep both ways while bullets hammer downward.
            for dir in [-1.0_f32, 1.0] {
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Shockwave,
                        vel: Vec2::new(dir * 235.0, 0.0),
                        damage: 24,
                        lifetime: 0.45,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 28.0,
                        blast_damage: 55,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.shockwave.clone(),
                        flip_x: dir < 0.0,
                        custom_size: Some(Vec2::new(14.0, 14.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + dir * 6.0, pos.y - 2.0, Z_PROJECTILES),
                ));
            }
            for i in 0..4i32 {
                let spread = (i as f32 - 1.5) * 35.0;
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::Bullet,
                        vel: Vec2::new(spread, -340.0),
                        damage: 8,
                        lifetime: 0.35,
                        gravity_scale: 0.0,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 0.0,
                        blast_damage: 0,
                        bounces: 0,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        custom_size: Some(Vec2::new(4.0, 7.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y - 6.0, Z_PROJECTILES),
                ));
            }
            sounds.play(commands, sounds.shotgun.clone(), 0.6);
            shake.add_trauma(0.42);
            0.0
        }
        BroType::BroctorDeath => {
            // Impale Dash: long piercing blade lunge that skewers everything ahead.
            commands.spawn((
                LevelEntity,
                MeleeSlash {
                    pos: pos + Vec2::new(facing * 34.0, 0.0),
                    half_extents: Vec2::new(40.0, 12.0),
                    damage: 42,
                    facing,
                    lifetime: 0.14,
                    applied: false,
                    stun: 0.0,
                    knockup: 75.0,
                    pull: 0.0,
                },
                Sprite {
                    image: sprites.slash.clone(),
                    flip_x: facing < 0.0,
                    color: Color::srgb(1.0, 0.35, 0.4),
                    custom_size: Some(Vec2::new(36.0, 18.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 34.0, pos.y, Z_FX),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.62);
            shake.add_trauma(0.28);
            -350.0
        }
        BroType::TollBroad => {
            // Incendiary Grenade: bursts into a fan of fire.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::FireGrenade,
                    vel: Vec2::new(facing * 175.0, 165.0),
                    damage: 20,
                    lifetime: 1.05,
                    gravity_scale: 0.76,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 52.0,
                    blast_damage: 95,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.fire_grenade.clone(),
                    custom_size: Some(Vec2::new(8.0, 8.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 3.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.melee.clone(), 0.42);
            16.0
        }
        BroType::TrentBroser => {
            // Air Strike Beacon: sticks where it lands, then calls five missiles down.
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::Beacon,
                    vel: Vec2::new(facing * 155.0, 170.0),
                    damage: 0,
                    lifetime: 0.55,
                    gravity_scale: 0.8,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite {
                    image: sprites.beacon.clone(),
                    custom_size: Some(Vec2::new(7.0, 5.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, Z_PROJECTILES),
            ));
            sounds.play(commands, sounds.checkpoint.clone(), 0.45);
            14.0
        }
    }
}

/// Freezes a small shelf of ice into the terrain at the burst point.
fn spawn_ice_wall(map: &mut TileMap, pos: Vec2) {
    let (tx, ty) = TileMap::world_to_tile(pos);
    let mut ground = ty;
    for _ in 0..8 {
        if map.is_solid(tx, ground) {
            break;
        }
        ground -= 1;
    }
    if !map.is_solid(tx, ground) {
        return;
    }
    for dx in -1i32..=1 {
        for dy in 1i32..=2 {
            let (x, y) = (tx + dx, ground + dy);
            if map.get(x, y).kind == TileKind::Empty {
                map.set(x.max(0) as usize, y.max(0) as usize, TileKind::Ice);
            }
        }
    }
}

/// Calls down a diagonal line of missiles that crash into the beacon's neighborhood.
fn spawn_airstrike(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) {
    for i in 0..5i32 {
        let offset = (i - 2) as f32 * 10.0;
        let start = pos + Vec2::new(offset, 150.0);
        commands.spawn((
            LevelEntity,
            Projectile {
                kind: ProjectileKind::Rocket,
                vel: Vec2::new(-offset * 1.1, -255.0),
                damage: 30,
                lifetime: 1.4,
                gravity_scale: 0.0,
                stuck: false,
                smoke_timer: 0.0,
                blast_radius: 34.0,
                blast_damage: 85,
                bounces: 0,
                homing: 0.0,
            },
            Sprite {
                image: sprites.rocket.clone(),
                flip_x: false,
                custom_size: Some(Vec2::new(12.0, 6.0)),
                ..default()
            },
            Transform::from_xyz(start.x, start.y, Z_PROJECTILES)
                .with_rotation(Quat::from_rotation_z((-80.0_f32).to_radians())),
        ));
    }
}

/// Sprays burning fuel puffs outward from a detonation point (incendiary grenades).
fn spawn_flame_fan(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) {
    for &(dx, dy) in &[
        (-1.0, 0.15),
        (-1.0, 0.6),
        (-0.6, 1.0),
        (0.6, 1.0),
        (1.0, 0.6),
        (1.0, 0.15),
    ] {
        let dir = Vec2::new(dx, dy).normalize();
        commands.spawn((
            LevelEntity,
            Projectile {
                kind: ProjectileKind::Flame,
                vel: dir * 150.0,
                damage: 8,
                lifetime: 0.34,
                gravity_scale: 0.0,
                stuck: false,
                smoke_timer: 0.0,
                blast_radius: 0.0,
                blast_damage: 0,
                bounces: 0,
                homing: 0.0,
            },
            Sprite {
                image: sprites.flame.clone(),
                custom_size: Some(Vec2::new(8.0, 8.0)),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
        ));
    }
}

pub fn trigger_melee_slash(
    commands: &mut Commands,
    sprites: &GameSprites,
    sounds: &SoundBank,
    bro: BroType,
    player_pos: Vec2,
    facing: f32,
) {
    if bro == BroType::Brade {
        // Throwing knife: a silent blade that drops enemies where they stand.
        commands.spawn((
            LevelEntity,
            Projectile {
                kind: ProjectileKind::Knife,
                vel: Vec2::new(facing * 330.0, 0.0),
                damage: 9,
                lifetime: 0.4,
                gravity_scale: 0.0,
                stuck: false,
                smoke_timer: 0.0,
                blast_radius: 0.0,
                blast_damage: 0,
                bounces: 0,
                homing: 0.0,
            },
            Sprite {
                image: sprites.knife.clone(),
                flip_x: facing < 0.0,
                custom_size: Some(Vec2::new(9.0, 3.0)),
                ..default()
            },
            Transform::from_xyz(
                player_pos.x + facing * 8.0,
                player_pos.y + 1.0,
                Z_PROJECTILES,
            ),
        ));
        sounds.play(commands, sounds.melee.clone(), 0.4);
        return;
    }
    let reach = if bro == BroType::Broracus { 14.0 } else { 12.0 };
    let slash_pos = player_pos + Vec2::new(facing * reach, 0.0);
    // Per-bro melee kits: Dredd's taser dazes, Brominator's uppercut launches.
    let (dmg, stun, knockup) = match bro {
        BroType::BroDredd => (12, 1.8, 0.0),
        BroType::Brominator => (20, 0.0, 260.0),
        _ => (45, 0.0, 0.0),
    };
    commands.spawn((
        LevelEntity,
        MeleeSlash {
            pos: slash_pos,
            half_extents: Vec2::new(11.0, 10.0),
            damage: dmg,
            facing,
            lifetime: 0.12,
            applied: false,
            stun,
            knockup,
            pull: 0.0,
        },
        Sprite {
            image: sprites.slash.clone(),
            flip_x: facing < 0.0,
            custom_size: Some(Vec2::new(18.0, 18.0)),
            ..default()
        },
        Transform::from_xyz(slash_pos.x, slash_pos.y, Z_FX),
    ));
    sounds.play(commands, sounds.melee.clone(), 0.45);
}

/// Equips every newly spawned projectile with its authentic original Broforce sprite,
/// crisp pixel dimensions, and flight-direction orientation (eliminating legacy circle sprites!).
pub fn apply_original_projectile_sprites(
    sprites: Res<GameSprites>,
    mut q: Query<(&Projectile, &mut Sprite, &mut Transform), Added<Projectile>>,
) {
    for (proj, mut sprite, mut tf) in &mut q {
        let orient = proj.vel.length_squared() > 1.0;
        let angle = if orient {
            proj.vel.y.atan2(proj.vel.x)
        } else {
            0.0
        };
        match proj.kind {
            ProjectileKind::Bullet => {
                sprite.image = sprites.bullet.clone();
                sprite.custom_size = Some(Vec2::new(16.0, 5.0));
                sprite.color = Color::WHITE;
                sprite.flip_x = false;
                if orient {
                    tf.rotation = Quat::from_rotation_z(angle);
                }
            }
            ProjectileKind::Pellet | ProjectileKind::FirePellet => {
                sprite.image = sprites.pellet.clone();
                sprite.custom_size = Some(Vec2::new(9.0, 5.0));
                sprite.color = if proj.kind == ProjectileKind::FirePellet {
                    Color::srgb(1.0, 0.62, 0.24)
                } else {
                    Color::WHITE
                };
                sprite.flip_x = false;
                if orient {
                    tf.rotation = Quat::from_rotation_z(angle);
                }
            }
            ProjectileKind::Slug => {
                sprite.image = sprites.slug.clone();
                sprite.custom_size = Some(Vec2::new(13.0, 6.0));
                sprite.color = Color::WHITE;
                sprite.flip_x = false;
                if orient {
                    tf.rotation = Quat::from_rotation_z(angle);
                }
            }
            ProjectileKind::Lawgiver | ProjectileKind::Pulse | ProjectileKind::NeuralWave => {
                sprite.image = sprites.plasma.clone();
                sprite.custom_size = Some(Vec2::new(17.0, 6.0));
                sprite.color = Color::WHITE;
                sprite.flip_x = false;
                if orient {
                    tf.rotation = Quat::from_rotation_z(angle);
                }
            }
            ProjectileKind::Acid => {
                sprite.image = sprites.acid.clone();
                sprite.custom_size = Some(Vec2::new(10.0, 8.0));
                sprite.color = Color::WHITE;
                sprite.flip_x = false;
                if orient {
                    tf.rotation = Quat::from_rotation_z(angle);
                }
            }
            ProjectileKind::EnemyBullet => {
                sprite.image = sprites.enemy_bullet.clone();
                sprite.custom_size = Some(Vec2::new(10.0, 5.0));
                sprite.color = Color::WHITE;
                sprite.flip_x = false;
                if orient {
                    tf.rotation = Quat::from_rotation_z(angle);
                }
            }
            ProjectileKind::Rocket => {
                sprite.image = sprites.rocket.clone();
                sprite.custom_size = Some(Vec2::new(14.0, 7.0));
                sprite.color = Color::WHITE;
                sprite.flip_x = false;
                if orient {
                    tf.rotation = Quat::from_rotation_z(angle);
                }
            }
            ProjectileKind::Flame => {
                sprite.image = sprites.flame.clone();
                sprite.custom_size = Some(Vec2::splat(16.0));
                sprite.color = Color::WHITE;
            }
            ProjectileKind::Shockwave => {
                sprite.image = sprites.shockwave.clone();
                sprite.custom_size = Some(Vec2::new(14.0, 20.0));
                sprite.color = Color::WHITE;
            }
            _ => {}
        }
    }
}

// Combat systems move the player on respawn while reading other actors' transforms.
type PlayerFilter = (
    Without<Projectile>,
    Without<BroCage>,
    Without<Enemy>,
    Without<ExplosiveBarrel>,
    Without<ArmoredBoss>,
    Without<PowerGenerator>,
);

type BossProjFilter = (Without<Projectile>, Without<Enemy>, Without<PowerGenerator>);
type GenProjFilter = (
    Without<Projectile>,
    Without<Enemy>,
    Without<ArmoredBoss>,
    Without<BroCage>,
);
type BossAndGenProjQueries<'w, 's> = (
    Query<'w, 's, (&'static mut ArmoredBoss, &'static Transform), BossProjFilter>,
    Query<
        'w,
        's,
        (
            &'static mut PowerGenerator,
            &'static Transform,
            &'static mut Sprite,
        ),
        GenProjFilter,
    >,
);
type BossAndGenActorQueries<'w, 's> = (
    Query<'w, 's, (&'static mut ArmoredBoss, &'static Transform), Without<Enemy>>,
    Query<
        'w,
        's,
        (
            &'static mut PowerGenerator,
            &'static Transform,
            &'static mut Sprite,
        ),
        (Without<Enemy>, Without<BroCage>),
    >,
);

/// Advances all active projectiles, resolves hits against terrain, barrels, cages, generators, enemies, bosses, and player.
#[allow(clippy::too_many_arguments)]
pub fn update_projectiles(
    mut commands: Commands,
    time: Res<Time>,
    hitstop: Res<Hitstop>,
    mut level_world: ResMut<LevelWorld>,
    mut dynamics: ResMut<WorldDynamics>,
    mut progress: ResMut<GameProgress>,
    (mut shake, mut next_state): (ResMut<ScreenShake>, ResMut<NextState<GameState>>),
    mut explosion_writer: MessageWriter<ExplosionEvent>,
    (sprites, sounds): (Res<GameSprites>, Res<SoundBank>),
    mut proj_q: Query<(Entity, &mut Projectile, &mut Transform, &mut Sprite)>,
    mut enemy_q: Query<(&mut Enemy, &Transform), Without<Projectile>>,
    (mut boss_q, mut gen_q): BossAndGenProjQueries,
    mut barrel_q: Query<(&mut ExplosiveBarrel, &Transform), Without<Projectile>>,
    mut cage_q: Query<(&mut BroCage, &Transform, &mut Sprite), Without<Projectile>>,
    mut player_q: Query<(&mut Player, &mut Transform), PlayerFilter>,
) {
    if hitstop.is_active() {
        return;
    }

    let dt = time.delta_secs().min(0.05);

    // Demolition Bro's trigger pull: blow every live demolition grenade.
    let mut demo_blast = false;
    if let Ok((mut player, _)) = player_q.single_mut() {
        demo_blast = player.detonator;
        player.detonator = false;
    }

    for (entity, mut proj, mut tf, mut sprite) in &mut proj_q {
        proj.lifetime -= dt;

        if demo_blast && proj.kind == ProjectileKind::DemoGrenade {
            proj.detonate(tf.translation.truncate(), &mut explosion_writer);
            commands.entity(entity).despawn();
            continue;
        }

        // The bomerang flies out, then steers back to the thrower's hands.
        if proj.kind == ProjectileKind::Bomerang
            && proj.lifetime < 0.7
            && let Ok((_, ptf)) = player_q.single_mut()
        {
            let desired = (ptf.translation.truncate() - tf.translation.truncate())
                .normalize_or_zero()
                * 300.0;
            let steer = (desired - proj.vel) * 0.15;
            proj.vel += steer;
        }

        // The chakram loops home to the thrower on its final stretch.
        if proj.kind == ProjectileKind::Chakram
            && proj.lifetime < 0.7
            && let Ok((_, ptf)) = player_q.single_mut()
        {
            let desired = (ptf.translation.truncate() - tf.translation.truncate())
                .normalize_or_zero()
                * 380.0;
            let steer = (desired - proj.vel) * 0.2;
            proj.vel += steer;
        }

        // Homing rounds steer toward the nearest living enemy (Lawgiver, RC
        // missile, Brobocop's targeting salvo).
        if proj.homing > 0.0
            && let Some((_, etf)) =
                enemy_q
                    .iter()
                    .filter(|(enemy, _)| enemy.hp > 0)
                    .min_by(|(_, a), (_, b)| {
                        let da = a
                            .translation
                            .truncate()
                            .distance_squared(tf.translation.truncate());
                        let db = b
                            .translation
                            .truncate()
                            .distance_squared(tf.translation.truncate());
                        da.total_cmp(&db)
                    })
        {
            let speed = proj.homing;
            let desired = (etf.translation.truncate() - tf.translation.truncate())
                .normalize_or_zero()
                * speed;
            let steer = (desired - proj.vel) * 0.2;
            proj.vel += steer;
        }

        // Blinking LED on armed C4 / stuck beacons / TNT fuses / RC bomb car / enemy grenades
        if matches!(
            proj.kind,
            ProjectileKind::C4
                | ProjectileKind::Beacon
                | ProjectileKind::Tnt
                | ProjectileKind::RcCar
                | ProjectileKind::EnemyGrenade
        ) {
            let blink = ((proj.lifetime * 14.0) as i32) % 2 == 0;
            sprite.color = if blink {
                Color::srgb(1.0, 0.35, 0.35)
            } else {
                Color::WHITE
            };
        }

        // Rocket fiery exhaust plume & acceleration (matches original Broforce!)
        if proj.kind == ProjectileKind::Rocket {
            proj.vel *= 1.0 + 0.65 * dt;
            proj.smoke_timer -= dt;
            if proj.smoke_timer <= 0.0 {
                proj.smoke_timer = 0.02;
                spawn_rocket_flame_puff(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    tf.translation.truncate(),
                    proj.vel,
                );
            }
        }

        if proj.lifetime <= 0.0 {
            let pos = tf.translation.truncate();
            match proj.kind {
                ProjectileKind::Beacon => spawn_airstrike(&mut commands, &sprites, pos),
                ProjectileKind::FireGrenade => {
                    proj.detonate(pos, &mut explosion_writer);
                    spawn_flame_fan(&mut commands, &sprites, pos);
                    ignite_tiles_in_radius(
                        &mut commands,
                        &sprites,
                        &mut dynamics,
                        &level_world.map,
                        pos,
                        28.0,
                    );
                }
                ProjectileKind::NeuralWave => {
                    // The sweep simply fades; its dazing happens on overlap.
                }
                ProjectileKind::CryoGrenade => {
                    explosion_writer.write(ExplosionEvent {
                        center: pos,
                        radius: 46.0,
                        damage: 18,
                        damages_actors: true,
                        stun: 4.5,
                        shake_intensity: 0.5,
                    });
                    spawn_ice_wall(&mut level_world.map, pos);
                }
                ProjectileKind::Mariachi => {
                    // The song ends: a fan of aimed shots finds the dancers.
                    let base = proj.vel.normalize_or_zero();
                    if base != Vec2::ZERO {
                        for i in 0..6i32 {
                            let angle = (i as f32 - 2.5) * 0.16;
                            let dir = Vec2::new(
                                base.x * angle.cos() - base.y * angle.sin(),
                                base.x * angle.sin() + base.y * angle.cos(),
                            );
                            commands.spawn((
                                LevelEntity,
                                Projectile {
                                    kind: ProjectileKind::Bullet,
                                    vel: dir * 300.0,
                                    damage: 12,
                                    lifetime: 1.4,
                                    gravity_scale: 0.0,
                                    stuck: false,
                                    smoke_timer: 0.0,
                                    blast_radius: 0.0,
                                    blast_damage: 0,
                                    bounces: 0,
                                    homing: 320.0,
                                },
                                Sprite {
                                    image: sprites.bullet.clone(),
                                    flip_x: dir.x < 0.0,
                                    custom_size: Some(Vec2::new(8.0, 4.0)),
                                    ..default()
                                },
                                Transform::from_xyz(pos.x, pos.y, Z_PROJECTILES),
                            ));
                        }
                    }
                }
                ProjectileKind::Slug => {
                    // The slug punches through until its pierce budget runs out.
                }
                ProjectileKind::BrotildaWave => {
                    // Tilda's sweep rakes the line; its work happens on overlap.
                }
                ProjectileKind::Flashbang => {
                    // No blast damage: a wall of light that leaves enemies dazed.
                    explosion_writer.write(ExplosionEvent {
                        center: pos,
                        radius: FLASHBANG_RADIUS,
                        damage: 0,
                        damages_actors: false,
                        stun: FLASHBANG_STUN,
                        shake_intensity: 0.4,
                    });
                }
                ProjectileKind::TurkeyBomb => {
                    proj.detonate(pos, &mut explosion_writer);
                    // A last burst of feathers marks the trap going off.
                    spawn_burst_particles(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        pos,
                        10,
                        Color::srgb(0.97, 0.95, 0.9),
                        120.0,
                        0.4,
                    );
                }
                _ => proj.detonate(pos, &mut explosion_writer),
            }
            commands.entity(entity).despawn();
            continue;
        }
        if proj.stuck {
            continue;
        }

        proj.vel.y -= GRAVITY * proj.gravity_scale * dt;
        // Test the whole path, including fast rockets on long frames.
        let steps = ((proj.vel.length() * dt / 6.0).ceil() as usize).max(1);
        for _ in 0..steps {
            let old_pos = tf.translation.truncate();
            let mut next_pos = old_pos + proj.vel * (dt / steps as f32);

            // Check tilemap hit along step
            let (tx, ty) = TileMap::world_to_tile(next_pos);
            if level_world.map.is_solid(tx, ty) {
                match proj.kind {
                    ProjectileKind::Grenade
                    | ProjectileKind::DemoGrenade
                    | ProjectileKind::FireGrenade
                    | ProjectileKind::Flashbang
                    | ProjectileKind::TurkeyBomb
                    | ProjectileKind::EnemyGrenade => {
                        // Bounce off solid wall/floor
                        let (old_tx, old_ty) = TileMap::world_to_tile(old_pos);
                        if tx != old_tx {
                            proj.vel.x = -proj.vel.x * 0.52;
                        }
                        if ty != old_ty {
                            proj.vel.y = -proj.vel.y * 0.45;
                            proj.vel.x *= 0.78;
                        }
                        tf.rotation = Quat::from_rotation_z(proj.lifetime * 10.0);
                        break;
                    }
                    ProjectileKind::C4 | ProjectileKind::Beacon | ProjectileKind::Tnt => {
                        proj.stuck = true;
                        proj.vel = Vec2::ZERO;
                        break;
                    }
                    ProjectileKind::RcCar => {
                        // Rolls along floors; bounces off walls while its bounce budget lasts.
                        let (old_tx, old_ty) = TileMap::world_to_tile(old_pos);
                        if tx != old_tx && level_world.map.is_solid(tx, old_ty) {
                            if proj.bounces > 0 {
                                proj.bounces -= 1;
                                proj.vel.x = -proj.vel.x;
                                sprite.flip_x = proj.vel.x < 0.0;
                            } else {
                                proj.detonate(old_pos, &mut explosion_writer);
                                commands.entity(entity).despawn();
                            }
                            break;
                        }
                        if ty != old_ty {
                            proj.vel.y = 0.0;
                            next_pos.y = old_pos.y;
                            if level_world.map.is_solid(tx, old_ty) {
                                next_pos.x = old_pos.x;
                            }
                        } else {
                            break;
                        }
                    }
                    ProjectileKind::Rocket => {
                        proj.detonate(next_pos, &mut explosion_writer);
                        commands.entity(entity).despawn();
                        break;
                    }
                    ProjectileKind::NeuralWave => {
                        // The sweep ignores terrain and flies its full arc.
                        break;
                    }
                    ProjectileKind::BrotildaWave => {
                        // Tilda's sweep ignores terrain and rakes the whole line.
                        break;
                    }
                    ProjectileKind::FirePellet => {
                        // Dragon's Breath: ignites flammable terrain & scorches where it lands.
                        ignite_tile(
                            &mut commands,
                            &sprites,
                            &mut dynamics,
                            &level_world.map,
                            tx,
                            ty,
                        );
                        commands.spawn((
                            LevelEntity,
                            Projectile {
                                kind: ProjectileKind::Flame,
                                vel: Vec2::new(0.0, -30.0),
                                damage: 6,
                                lifetime: 0.4,
                                gravity_scale: 0.0,
                                stuck: false,
                                smoke_timer: 0.0,
                                blast_radius: 0.0,
                                blast_damage: 0,
                                bounces: 0,
                                homing: 0.0,
                            },
                            Sprite {
                                image: sprites.flame.clone(),
                                custom_size: Some(Vec2::new(8.0, 8.0)),
                                ..default()
                            },
                            Transform::from_xyz(next_pos.x, next_pos.y, Z_PROJECTILES),
                        ));
                        commands.entity(entity).despawn();
                        break;
                    }
                    ProjectileKind::Bomerang => {
                        // The bomerang flies over everything until it returns.
                        break;
                    }
                    ProjectileKind::Mariachi => {
                        // The band serenades straight through cover.
                        break;
                    }
                    ProjectileKind::CryoGrenade => {
                        // Shatter: freeze the crowd and wall off the lane.
                        explosion_writer.write(ExplosionEvent {
                            center: next_pos,
                            radius: 46.0,
                            damage: 18,
                            damages_actors: true,
                            stun: 4.5,
                            shake_intensity: 0.5,
                        });
                        spawn_ice_wall(&mut level_world.map, next_pos);
                        commands.entity(entity).despawn();
                        break;
                    }
                    ProjectileKind::Acid => {
                        // The spit chews through whatever it lands on.
                        if let Some(res) =
                            level_world
                                .map
                                .damage_tile(tx, ty, 40, DamageSource::Bullet)
                            && res.destroyed
                        {
                            spawn_tile_debris(
                                &mut commands,
                                &sprites,
                                &mut progress,
                                TileMap::tile_to_world(res.x, res.y),
                                res.old_kind,
                                4,
                            );
                        }
                        commands.entity(entity).despawn();
                        break;
                    }
                    ProjectileKind::Lawgiver => {
                        // The round chews the wall it strikes, then ricochets
                        // while its bounce budget lasts.
                        if let Some(res) =
                            level_world
                                .map
                                .damage_tile(tx, ty, proj.damage, DamageSource::Bullet)
                            && res.destroyed
                        {
                            spawn_tile_debris(
                                &mut commands,
                                &sprites,
                                &mut progress,
                                TileMap::tile_to_world(res.x, res.y),
                                res.old_kind,
                                4,
                            );
                        }
                        if proj.bounces > 0 {
                            proj.bounces -= 1;
                            let (old_tx, old_ty) = TileMap::world_to_tile(old_pos);
                            if tx != old_tx {
                                proj.vel.x = -proj.vel.x;
                            }
                            if ty != old_ty {
                                proj.vel.y = -proj.vel.y;
                            }
                        } else {
                            commands.entity(entity).despawn();
                        }
                        break;
                    }
                    ProjectileKind::Chakram => {
                        // Outbound it ricochets while bounces last; on the way
                        // home it ignores terrain, like the bomerang.
                        if proj.lifetime < 0.7 {
                            break;
                        }
                        if proj.bounces > 0 {
                            proj.bounces -= 1;
                            let (old_tx, old_ty) = TileMap::world_to_tile(old_pos);
                            if tx != old_tx {
                                proj.vel.x = -proj.vel.x;
                            }
                            if ty != old_ty {
                                proj.vel.y = -proj.vel.y;
                            }
                        } else {
                            commands.entity(entity).despawn();
                        }
                        break;
                    }
                    ProjectileKind::Pulse
                    | ProjectileKind::Bullet
                    | ProjectileKind::Pellet
                    | ProjectileKind::Flame
                    | ProjectileKind::Knife
                    | ProjectileKind::Slug
                    | ProjectileKind::Machete
                    | ProjectileKind::Shockwave
                    | ProjectileKind::EnemyBullet => {
                        if proj.kind == ProjectileKind::Flame {
                            ignite_tile(
                                &mut commands,
                                &sprites,
                                &mut dynamics,
                                &level_world.map,
                                tx,
                                ty,
                            );
                        }
                        if let Some(res) =
                            level_world
                                .map
                                .damage_tile(tx, ty, proj.damage, DamageSource::Bullet)
                        {
                            if res.destroyed {
                                spawn_tile_debris(
                                    &mut commands,
                                    &sprites,
                                    &mut progress,
                                    TileMap::tile_to_world(res.x, res.y),
                                    res.old_kind,
                                    4,
                                );
                                let clip = match res.old_kind {
                                    TileKind::Wood => sounds.tile_break_wood.clone(),
                                    TileKind::Stone => sounds.tile_break_stone.clone(),
                                    _ => sounds.tile_break_dirt.clone(),
                                };
                                sounds.play(&mut commands, clip, 0.28);
                            } else {
                                spawn_bullet_chips(
                                    &mut commands,
                                    &sprites,
                                    &mut progress,
                                    next_pos,
                                    proj.vel,
                                    res.old_kind,
                                );
                                spawn_burst_particles(
                                    &mut commands,
                                    &sprites,
                                    &mut progress,
                                    next_pos,
                                    3,
                                    Color::srgb(0.95, 0.85, 0.55),
                                    70.0,
                                    0.18,
                                );
                            }
                        } else {
                            // Spark off indestructible bedrock
                            spawn_burst_particles(
                                &mut commands,
                                &sprites,
                                &mut progress,
                                next_pos,
                                3,
                                Color::srgb(1.0, 0.9, 0.5),
                                75.0,
                                0.16,
                            );
                        }
                        commands.entity(entity).despawn();
                        break;
                    }
                }
            }

            tf.translation.x = next_pos.x;
            tf.translation.y = next_pos.y;
            if matches!(
                proj.kind,
                ProjectileKind::Grenade | ProjectileKind::EnemyGrenade
            ) {
                tf.rotation = Quat::from_rotation_z(proj.lifetime * 9.0);
            } else if proj.kind == ProjectileKind::Chakram {
                tf.rotation = Quat::from_rotation_z(proj.lifetime * 18.0);
            }
            let pos = tf.translation.truncate();
            let proj_half = Vec2::splat(3.5);

            if matches!(proj.kind, ProjectileKind::Beacon | ProjectileKind::Tnt) {
                continue;
            }

            if let Some((mut barrel, _)) = barrel_q.iter_mut().find(|(_, btf)| {
                aabb_overlaps(
                    pos,
                    proj_half,
                    btf.translation.truncate(),
                    Vec2::new(BARREL_HALF_W, BARREL_HALF_H),
                )
            }) {
                if matches!(
                    proj.kind,
                    ProjectileKind::Bullet
                        | ProjectileKind::Pellet
                        | ProjectileKind::Slug
                        | ProjectileKind::Lawgiver
                        | ProjectileKind::Pulse
                ) {
                    // Shooting a red barrel launches it tumbling through the air with fire sparks!
                    barrel.ignite_launch(proj.vel.x.signum());
                } else {
                    barrel.ignite_now();
                }
                if proj.kind == ProjectileKind::Chakram {
                    // The chakram lights the barrel and keeps spinning.
                    continue;
                }
            } else if matches!(
                proj.kind,
                ProjectileKind::EnemyBullet | ProjectileKind::EnemyGrenade
            ) {
                let Ok((mut player, mut ptf)) = player_q.single_mut() else {
                    continue;
                };
                // Mr. Anderbro's bullet shield: catch incoming enemy fire and hurl it back.
                if proj.kind == ProjectileKind::EnemyBullet
                    && player.shield_timer > 0.0
                    && pos.distance(ptf.translation.truncate()) <= 30.0
                {
                    proj.kind = ProjectileKind::Bullet;
                    proj.vel.x = -proj.vel.x * 1.3;
                    proj.vel.y = -proj.vel.y * 0.4;
                    sprite.flip_x = proj.vel.x > 0.0;
                    continue;
                }
                if !aabb_overlaps(
                    pos,
                    proj_half,
                    ptf.translation.truncate(),
                    Vec2::new(PLAYER_HALF_W, PLAYER_HALF_H),
                ) {
                    continue;
                }
                if proj.kind == ProjectileKind::EnemyGrenade {
                    proj.detonate(pos, &mut explosion_writer);
                } else {
                    kill_or_respawn_player(
                        &mut commands,
                        &mut player,
                        &mut ptf,
                        &level_world.map,
                        &mut progress,
                        &mut shake,
                        &mut next_state,
                        &sprites,
                        &sounds,
                    );
                }
            } else if let Some((mut cage, ctf, mut csprite)) =
                cage_q.iter_mut().find(|(cage, ctf, _)| {
                    !cage.freed
                        && aabb_overlaps(
                            pos,
                            proj_half,
                            ctf.translation.truncate(),
                            BroCage::HALF_SIZE,
                        )
                })
            {
                rescue_bro_cage(
                    &mut commands,
                    &mut cage,
                    &mut csprite,
                    ctf.translation.truncate(),
                    &mut progress,
                    &mut shake,
                    &sprites,
                    &sounds,
                );
            } else if let Some((mut enemy, _)) = enemy_q.iter_mut().find(|(enemy, etf)| {
                enemy.hp > 0
                    && proj.kind != ProjectileKind::DemoGrenade
                    && aabb_overlaps(
                        pos,
                        proj_half,
                        etf.translation.truncate(),
                        Vec2::new(ENEMY_HALF_W, ENEMY_HALF_H),
                    )
            }) {
                if matches!(
                    proj.kind,
                    ProjectileKind::NeuralWave | ProjectileKind::Mariachi
                ) {
                    // The sweep keeps flying, dazing everyone it passes.
                    enemy.confusion = enemy.confusion.max(3.0);
                    continue;
                }
                if proj.kind == ProjectileKind::Pulse {
                    // Tag-and-gib: the first hit stuns, the next detonates the
                    // target.
                    if enemy.stun > 0.1 {
                        enemy.hp -= 40;
                    } else {
                        enemy.stun = enemy.stun.max(0.6);
                        enemy.hp -= proj.damage;
                    }
                    enemy.hurt_flash = 0.14;
                    continue;
                }
                if proj.kind == ProjectileKind::Slug && proj.bounces > 0 {
                    // The slug punches through and keeps flying.
                    proj.bounces -= 1;
                    enemy.hp -= proj.damage;
                    enemy.hurt_flash = 0.16;
                    enemy.vel.x += proj.vel.x.signum() * 70.0;
                    continue;
                }
                if proj.kind == ProjectileKind::Chakram {
                    // The chakram slices through the crowd and keeps flying.
                    enemy.hp -= proj.damage;
                    enemy.hurt_flash = 0.14;
                    enemy.vel.x += proj.vel.x.signum() * 50.0;
                    continue;
                }
                if proj.blast_radius == 0.0 {
                    if proj.kind == ProjectileKind::Flashbang {
                        // Point-blank pop: daze instead of damage.
                        enemy.stun = enemy.stun.max(FLASHBANG_STUN);
                        explosion_writer.write(ExplosionEvent {
                            center: pos,
                            radius: FLASHBANG_RADIUS,
                            damage: 0,
                            damages_actors: false,
                            stun: 0.0,
                            shake_intensity: 0.4,
                        });
                    } else {
                        enemy.hp -= proj.damage;
                        enemy.hurt_flash = 0.14;
                        let knock = if matches!(
                            proj.kind,
                            ProjectileKind::Pellet
                                | ProjectileKind::FirePellet
                                | ProjectileKind::Slug
                        ) {
                            125.0
                        } else {
                            75.0
                        };
                        enemy.vel.x += proj.vel.x.signum() * knock;
                        enemy.vel.y = enemy.vel.y.max(48.0);
                        if matches!(
                            proj.kind,
                            ProjectileKind::Flame
                                | ProjectileKind::FirePellet
                                | ProjectileKind::FireGrenade
                        ) {
                            enemy.burning = enemy.burning.max(2.8);
                        }
                        spawn_burst_particles(
                            &mut commands,
                            &sprites,
                            &mut progress,
                            pos,
                            6,
                            Color::srgb(0.95, 0.2, 0.2),
                            110.0,
                            0.25,
                        );
                    }
                }
            } else if let Some((mut boss, btf)) = boss_q.iter_mut().find(|(boss, btf)| {
                !boss.is_dead()
                    && proj.kind != ProjectileKind::DemoGrenade
                    && aabb_overlaps(
                        pos,
                        proj_half,
                        btf.translation.truncate(),
                        boss.half_extents(),
                    )
            }) {
                let dmg = if proj.blast_radius > 0.0 {
                    (proj.blast_damage / 2).max(proj.damage)
                } else {
                    proj.damage
                };
                let kind = boss.kind;
                let outcome = boss.apply_damage(dmg);
                handle_boss_damage_outcome(
                    &mut commands,
                    kind,
                    outcome,
                    btf.translation.truncate(),
                    &mut progress,
                    &mut shake,
                    Some(&mut explosion_writer),
                    &sprites,
                    &sounds,
                );
                spawn_burst_particles(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    pos,
                    5,
                    Color::srgb(1.0, 0.85, 0.35),
                    105.0,
                    0.22,
                );
                if proj.kind == ProjectileKind::Chakram {
                    continue;
                }
            } else if let Some((mut power_gen, gtf, mut gsprite)) =
                gen_q.iter_mut().find(|(power_gen, gtf, _)| {
                    !power_gen.destroyed
                        && proj.kind != ProjectileKind::DemoGrenade
                        && aabb_overlaps(
                            pos,
                            proj_half,
                            gtf.translation.truncate(),
                            Vec2::new(GENERATOR_HALF_W, GENERATOR_HALF_H),
                        )
                })
            {
                let dmg = if proj.blast_radius > 0.0 {
                    (proj.blast_damage / 2).max(proj.damage)
                } else {
                    proj.damage
                };
                let is_electric = matches!(
                    progress.current_bro,
                    BroType::Broden | BroType::Brolander | BroType::Brobocop
                );
                damage_generator(
                    &mut commands,
                    &mut power_gen,
                    &mut gsprite,
                    gtf.translation.truncate(),
                    dmg,
                    is_electric,
                    &mut progress,
                    &mut shake,
                    Some(&mut explosion_writer),
                    &sprites,
                    &sounds,
                );
                if proj.kind == ProjectileKind::Chakram {
                    continue;
                }
            } else {
                continue;
            }

            proj.detonate(pos, &mut explosion_writer);
            commands.entity(entity).despawn();
            break;
        }
    }
}

/// Processes melee knife slashes against enemies, cages, barrels, and soft tiles.
#[allow(clippy::too_many_arguments)]
pub fn update_melee_slashes(
    mut commands: Commands,
    time: Res<Time>,
    mut level_world: ResMut<LevelWorld>,
    mut progress: ResMut<GameProgress>,
    mut shake: ResMut<ScreenShake>,
    mut hitstop: ResMut<Hitstop>,
    (sprites, sounds): (Res<GameSprites>, Res<SoundBank>),
    mut slash_q: Query<(Entity, &mut MeleeSlash)>,
    mut enemy_q: Query<(&mut Enemy, &Transform)>,
    (mut boss_q, mut gen_q): BossAndGenActorQueries,
    mut barrel_q: Query<(&mut ExplosiveBarrel, &Transform)>,
    mut cage_q: Query<(&mut BroCage, &Transform, &mut Sprite)>,
    flying: Query<(Entity, &Transform, &Projectile)>,
) {
    let dt = time.delta_secs();
    for (ent, mut slash) in &mut slash_q {
        if !slash.applied {
            slash.applied = true;
            let mut hit_anything = false;

            // Slash enemies
            for (mut enemy, etf) in &mut enemy_q {
                if enemy.hp <= 0 {
                    continue;
                }
                if aabb_overlaps(
                    slash.pos,
                    slash.half_extents,
                    etf.translation.truncate(),
                    Vec2::new(ENEMY_HALF_W, ENEMY_HALF_H),
                ) {
                    enemy.hp -= slash.damage;
                    enemy.hurt_flash = 0.16;
                    enemy.vel = Vec2::new(slash.facing * 150.0 - slash.pull, 95.0 + slash.knockup);
                    if slash.stun > 0.0 {
                        enemy.stun = enemy.stun.max(slash.stun);
                    }
                    hit_anything = true;
                    spawn_burst_particles(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        etf.translation.truncate(),
                        10,
                        Color::srgb(0.95, 0.18, 0.18),
                        120.0,
                        0.34,
                    );
                }
            }

            // Slash Boss (Iron Rhino or low-hovering Sky Fortress)!
            for (mut boss, btf) in &mut boss_q {
                if boss.is_dead() {
                    continue;
                }
                if aabb_overlaps(
                    slash.pos,
                    slash.half_extents,
                    btf.translation.truncate(),
                    boss.half_extents(),
                ) {
                    let kind = boss.kind;
                    let outcome = boss.apply_damage(slash.damage);
                    handle_boss_damage_outcome(
                        &mut commands,
                        kind,
                        outcome,
                        btf.translation.truncate(),
                        &mut progress,
                        &mut shake,
                        None,
                        &sprites,
                        &sounds,
                    );
                    hit_anything = true;
                    spawn_burst_particles(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        slash.pos,
                        8,
                        Color::srgb(1.0, 0.86, 0.35),
                        120.0,
                        0.28,
                    );
                }
            }

            // Slash Power Generators
            for (mut power_gen, gtf, mut gsprite) in &mut gen_q {
                if power_gen.destroyed {
                    continue;
                }
                if aabb_overlaps(
                    slash.pos,
                    slash.half_extents,
                    gtf.translation.truncate(),
                    Vec2::new(GENERATOR_HALF_W, GENERATOR_HALF_H),
                ) {
                    let is_electric = matches!(
                        progress.current_bro,
                        BroType::Broden | BroType::Brolander | BroType::Brobocop
                    );
                    damage_generator(
                        &mut commands,
                        &mut power_gen,
                        &mut gsprite,
                        gtf.translation.truncate(),
                        slash.damage,
                        is_electric,
                        &mut progress,
                        &mut shake,
                        None,
                        &sprites,
                        &sounds,
                    );
                    hit_anything = true;
                }
            }

            // Slash cages open!
            for (mut cage, ctf, mut csprite) in &mut cage_q {
                if !cage.freed
                    && aabb_overlaps(
                        slash.pos,
                        slash.half_extents,
                        ctf.translation.truncate(),
                        BroCage::HALF_SIZE,
                    )
                {
                    rescue_bro_cage(
                        &mut commands,
                        &mut cage,
                        &mut csprite,
                        ctf.translation.truncate(),
                        &mut progress,
                        &mut shake,
                        &sprites,
                        &sounds,
                    );
                    hit_anything = true;
                }
            }

            // Slash barrels -> send flying & light fuse!
            for (mut barrel, btf) in &mut barrel_q {
                if aabb_overlaps(
                    slash.pos,
                    slash.half_extents,
                    btf.translation.truncate(),
                    Vec2::new(BARREL_HALF_W, BARREL_HALF_H),
                ) {
                    barrel.vel = Vec2::new(slash.facing * 185.0, 125.0);
                    barrel.ignite_with_delay(0.32);
                    hit_anything = true;
                }
            }

            // Blades deflect incoming enemy fire.
            for (ent, btf, proj) in &flying {
                if proj.kind == ProjectileKind::EnemyBullet
                    && aabb_overlaps(
                        slash.pos,
                        slash.half_extents,
                        btf.translation.truncate(),
                        Vec2::splat(3.5),
                    )
                {
                    commands.entity(ent).despawn();
                    spawn_burst_particles(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        btf.translation.truncate(),
                        3,
                        Color::srgb(0.8, 0.95, 1.0),
                        80.0,
                        0.2,
                    );
                    hit_anything = true;
                }
            }

            // Slash dirt/wood directly in front
            let (tx, ty) = TileMap::world_to_tile(slash.pos);
            if let Some(res) = level_world.map.damage_tile(tx, ty, 20, DamageSource::Melee)
                && res.destroyed
            {
                spawn_tile_debris(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    TileMap::tile_to_world(res.x, res.y),
                    res.old_kind,
                    4,
                );
            }

            if hit_anything {
                hitstop.trigger(0.038);
                shake.add_trauma(0.24);
            }
        }

        slash.lifetime -= dt;
        if slash.lifetime <= 0.0 {
            commands.entity(ent).despawn();
        }
    }
}

/// Applies `ExplosionEvent` blast damage & knockback to enemies, cages, and player.
#[allow(clippy::too_many_arguments)]
pub fn apply_actor_explosions(
    mut commands: Commands,
    mut events: MessageReader<ExplosionEvent>,
    level_world: Res<LevelWorld>,
    mut progress: ResMut<GameProgress>,
    mut shake: ResMut<ScreenShake>,
    mut next_state: ResMut<NextState<GameState>>,
    (sprites, sounds): (Res<GameSprites>, Res<SoundBank>),
    mut enemy_q: Query<(&mut Enemy, &Transform)>,
    (mut boss_q, mut gen_q): BossAndGenActorQueries,
    mut cage_q: Query<(&mut BroCage, &Transform, &mut Sprite)>,
    mut player_q: Query<(&mut Player, &mut Transform), PlayerFilter>,
) {
    for ev in events.read() {
        // Flashbang-style concussions daze enemies without dealing damage.
        if ev.stun > 0.0 {
            for (mut enemy, etf) in &mut enemy_q {
                if enemy.hp > 0 && etf.translation.truncate().distance(ev.center) <= ev.radius + 8.0
                {
                    enemy.stun = enemy.stun.max(ev.stun);
                }
            }
        }
        if !ev.damages_actors {
            continue;
        }

        // Enemies in blast radius
        for (mut enemy, etf) in &mut enemy_q {
            if enemy.hp <= 0 {
                continue;
            }
            let epos = etf.translation.truncate();
            let dmg = explosion_actor_damage(ev.center, epos, ev.radius + 8.0, ev.damage);
            if dmg > 0 {
                enemy.hp -= dmg;
                enemy.hurt_flash = 0.2;
                let push = (epos - ev.center).normalize_or_zero();
                enemy.vel += push * 220.0 + Vec2::new(0.0, 145.0);
                if enemy.hp > 0 && ev.damage >= 45 {
                    enemy.burning = enemy.burning.max(2.2);
                }
            }
        }

        // Boss in blast radius
        for (mut boss, btf) in &mut boss_q {
            if boss.is_dead() {
                continue;
            }
            let bpos = btf.translation.truncate();
            let dmg = explosion_actor_damage(
                ev.center,
                bpos,
                ev.radius + boss.half_extents().x,
                ev.damage,
            );
            if dmg > 0 {
                let kind = boss.kind;
                let outcome = boss.apply_damage((dmg * 2) / 3);
                handle_boss_damage_outcome(
                    &mut commands,
                    kind,
                    outcome,
                    bpos,
                    &mut progress,
                    &mut shake,
                    None,
                    &sprites,
                    &sounds,
                );
            }
        }

        // Power Generators in blast radius
        for (mut power_gen, gtf, mut gsprite) in &mut gen_q {
            if power_gen.destroyed {
                continue;
            }
            let gpos = gtf.translation.truncate();
            let dmg =
                explosion_actor_damage(ev.center, gpos, ev.radius + GENERATOR_HALF_W, ev.damage);
            if dmg > 0 {
                damage_generator(
                    &mut commands,
                    &mut power_gen,
                    &mut gsprite,
                    gpos,
                    dmg,
                    false,
                    &mut progress,
                    &mut shake,
                    None,
                    &sprites,
                    &sounds,
                );
            }
        }

        // Explosions also break Bro Cages!
        for (mut cage, ctf, mut csprite) in &mut cage_q {
            if cage.freed {
                continue;
            }
            let center = ctf.translation.truncate();
            let closest = ev
                .center
                .clamp(center - BroCage::HALF_SIZE, center + BroCage::HALF_SIZE);
            if closest.distance_squared(ev.center) <= ev.radius * ev.radius {
                rescue_bro_cage(
                    &mut commands,
                    &mut cage,
                    &mut csprite,
                    center,
                    &mut progress,
                    &mut shake,
                    &sprites,
                    &sounds,
                );
            }
        }

        // Player takes blast damage only if very close to the core (slightly forgiving radius for fun!)
        if let Ok((mut player, mut ptf)) = player_q.single_mut() {
            let ppos = ptf.translation.truncate();
            if ppos.distance(ev.center) <= ev.radius * 0.62 {
                kill_or_respawn_player(
                    &mut commands,
                    &mut player,
                    &mut ptf,
                    &level_world.map,
                    &mut progress,
                    &mut shake,
                    &mut next_state,
                    &sprites,
                    &sounds,
                );
            }
        }
    }
}

/// Ticks Snake's hologram decoys and despawns them when the projection fades.
pub fn update_holograms(
    mut commands: Commands,
    time: Res<Time>,
    mut holo_q: Query<(Entity, &mut Hologram)>,
) {
    for (entity, mut holo) in &mut holo_q {
        holo.life -= time.delta_secs();
        if holo.life <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}
