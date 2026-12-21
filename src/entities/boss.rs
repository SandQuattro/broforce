use bevy::prelude::*;

use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    GRAVITY, MAX_FALL_SPEED, PLAYER_HALF_H, PLAYER_HALF_W, TILE_SIZE, Z_ENEMIES, Z_FX,
    Z_PROJECTILES,
};
use crate::entities::bro::{Player, kill_or_respawn_player};
use crate::entities::combat::{Projectile, ProjectileKind};
use crate::entities::enemy::spawn_enemy;
use crate::game_state::{ExplosionEvent, GameProgress, GameState, LevelEntity, TimeSlow};
use crate::juice::{
    Hitstop, ScreenShake, spawn_burst_particles, spawn_muzzle_flash, spawn_smoke_puff,
    spawn_tile_debris,
};
use crate::world::LevelWorld;
use crate::world::levels::EnemySpawnKind;
use crate::world::physics::{aabb_overlaps, move_and_collide};
use crate::world::tilemap::{DamageSource, TileKind, TileMap};

pub const BOSS_HALF_W: f32 = 22.0;
pub const BOSS_HALF_H: f32 = 13.0;
pub const AIR_BOSS_HALF_W: f32 = 26.0;
pub const AIR_BOSS_HALF_H: f32 = 13.0;
pub const BOSS_ARMOR_MAX_HP: i32 = 120;
pub const BOSS_ENGINE_MAX_HP: i32 = 110;
pub const AIR_BOSS_MAX_REINFORCEMENT_WAVES: u8 = 2;
const BOSS_ENGAGE_DIST: f32 = 16.0 * TILE_SIZE;
const BOSS_RAM_SPEED: f32 = 178.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossKind {
    /// Stage 2 ground armored vehicle ("IRON RHINO APC").
    IronRhino,
    /// Stage 10 heavy airborne cargo gunship ("SKY FORTRESS") that changes altitude & drops bounded troops.
    SkyFortress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossPhase {
    /// Phase 1: bolted armor protects the core/engine; telegraphed cannon volleys.
    Armor,
    /// Phase 2: armor shattered; aggressive ram / low swoop pass, then stalls exposed.
    Pursuit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossAction {
    Idle,
    TelegraphVolley,
    FiringVolley,
    TelegraphRam,
    Ramming,
    Stuck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossDamageOutcome {
    Damaged,
    ArmorBreached,
    Destroyed,
}

/// Unified two-phase Boss component (Iron Rhino APC in Stage 2, Sky Fortress Gunship in Stage 10).
#[derive(Component)]
pub struct ArmoredBoss {
    pub kind: BossKind,
    pub phase: BossPhase,
    pub action: BossAction,
    pub armor_hp: i32,
    pub engine_hp: i32,
    pub facing: f32,
    pub vel: Vec2,
    pub timer: f32,
    pub volley_shots: u8,
    pub hurt_flash: f32,
    pub smoke_timer: f32,
    pub home_pos: Vec2,
    pub arena_min_x: f32,
    pub arena_max_x: f32,
    pub reinforcements_spawned: u8,
    pub telegraph_entity: Entity,
}

impl ArmoredBoss {
    pub fn new(spawn_x: f32, telegraph_entity: Entity) -> Self {
        Self {
            kind: BossKind::IronRhino,
            phase: BossPhase::Armor,
            action: BossAction::Idle,
            armor_hp: BOSS_ARMOR_MAX_HP,
            engine_hp: BOSS_ENGINE_MAX_HP,
            facing: -1.0,
            vel: Vec2::ZERO,
            timer: 0.9,
            volley_shots: 0,
            hurt_flash: 0.0,
            smoke_timer: 0.0,
            home_pos: Vec2::new(spawn_x, 0.0),
            // Leave clear climbing/escape space near both arena borders
            arena_min_x: (spawn_x - 110.0).max(TILE_SIZE * 4.0),
            arena_max_x: spawn_x + 36.0,
            reinforcements_spawned: 0,
            telegraph_entity,
        }
    }

    pub fn new_sky_fortress(spawn_pos: Vec2, telegraph_entity: Entity) -> Self {
        Self {
            kind: BossKind::SkyFortress,
            phase: BossPhase::Armor,
            action: BossAction::Idle,
            armor_hp: BOSS_ARMOR_MAX_HP,
            engine_hp: BOSS_ENGINE_MAX_HP,
            facing: -1.0,
            vel: Vec2::ZERO,
            timer: 0.85,
            volley_shots: 0,
            hurt_flash: 0.0,
            smoke_timer: 0.0,
            home_pos: spawn_pos,
            arena_min_x: (spawn_pos.x - 116.0).max(TILE_SIZE * 4.0),
            arena_max_x: spawn_pos.x + 48.0,
            reinforcements_spawned: 0,
            telegraph_entity,
        }
    }

    pub fn half_extents(&self) -> Vec2 {
        match self.kind {
            BossKind::IronRhino => Vec2::new(BOSS_HALF_W, BOSS_HALF_H),
            BossKind::SkyFortress => Vec2::new(AIR_BOSS_HALF_W, AIR_BOSS_HALF_H),
        }
    }

    /// Applies damage according to active phase. Engine takes 1.5x bonus damage while stalled/stuck.
    pub fn apply_damage(&mut self, raw_dmg: i32) -> BossDamageOutcome {
        if raw_dmg <= 0 || self.is_dead() {
            return BossDamageOutcome::Damaged;
        }
        self.hurt_flash = 0.14;
        match self.phase {
            BossPhase::Armor => {
                self.armor_hp = (self.armor_hp - raw_dmg).max(0);
                if self.armor_hp <= 0 {
                    self.phase = BossPhase::Pursuit;
                    self.action = BossAction::Idle;
                    self.timer = 0.7;
                    self.vel.x = 0.0;
                    return BossDamageOutcome::ArmorBreached;
                }
                BossDamageOutcome::Damaged
            }
            BossPhase::Pursuit => {
                let effective = if self.action == BossAction::Stuck {
                    (raw_dmg * 3) / 2
                } else {
                    raw_dmg
                };
                self.engine_hp = (self.engine_hp - effective.max(1)).max(0);
                if self.engine_hp <= 0 {
                    return BossDamageOutcome::Destroyed;
                }
                BossDamageOutcome::Damaged
            }
        }
    }

    pub fn is_dead(&self) -> bool {
        self.phase == BossPhase::Pursuit && self.engine_hp <= 0
    }

    pub fn hp_fraction(&self) -> f32 {
        match self.phase {
            BossPhase::Armor => (self.armor_hp as f32 / BOSS_ARMOR_MAX_HP as f32).clamp(0.0, 1.0),
            BossPhase::Pursuit => {
                (self.engine_hp as f32 / BOSS_ENGINE_MAX_HP as f32).clamp(0.0, 1.0)
            }
        }
    }
}

pub fn spawn_boss(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) -> Entity {
    let telegraph = commands
        .spawn((
            Sprite {
                image: sprites.boss_telegraph.clone(),
                custom_size: Some(Vec2::new(112.0, 10.0)),
                ..default()
            },
            Transform::from_xyz(-74.0, 5.0, Z_FX - Z_ENEMIES),
            Visibility::Hidden,
        ))
        .id();

    commands
        .spawn((
            LevelEntity,
            ArmoredBoss::new(pos.x, telegraph),
            Sprite {
                image: sprites.boss_apc_armored.clone(),
                custom_size: Some(Vec2::new(48.0, 28.0)),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y + 6.0, Z_ENEMIES + 0.5),
        ))
        .add_child(telegraph)
        .id()
}

pub fn spawn_air_boss(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) -> Entity {
    let telegraph = commands
        .spawn((
            Sprite {
                image: sprites.boss_telegraph.clone(),
                custom_size: Some(Vec2::new(112.0, 10.0)),
                ..default()
            },
            Transform::from_xyz(-62.0, -18.0, Z_FX - Z_ENEMIES),
            Visibility::Hidden,
        ))
        .id();

    let start = pos + Vec2::new(0.0, 52.0);
    commands
        .spawn((
            LevelEntity,
            ArmoredBoss::new_sky_fortress(pos, telegraph),
            Sprite {
                image: sprites.boss_sky_armored.clone(),
                custom_size: Some(Vec2::new(56.0, 28.0)),
                ..default()
            },
            Transform::from_xyz(start.x, start.y, Z_ENEMIES + 0.5),
        ))
        .add_child(telegraph)
        .id()
}

/// Applies boss phase-transition or destruction visual/progress side effects cleanly.
#[allow(clippy::too_many_arguments)]
pub fn handle_boss_damage_outcome(
    commands: &mut Commands,
    kind: BossKind,
    outcome: BossDamageOutcome,
    boss_pos: Vec2,
    progress: &mut GameProgress,
    shake: &mut ScreenShake,
    mut explosions: Option<&mut MessageWriter<ExplosionEvent>>,
    sprites: &GameSprites,
    sounds: &SoundBank,
) {
    match outcome {
        BossDamageOutcome::Damaged => {}
        BossDamageOutcome::ArmorBreached => {
            if let Some(ref mut writer) = explosions {
                writer.write(ExplosionEvent {
                    center: boss_pos,
                    radius: 30.0,
                    damage: 0,
                    damages_actors: false,
                    stun: 0.0,
                    shake_intensity: 0.72,
                });
            }
            spawn_burst_particles(
                commands,
                sprites,
                progress,
                boss_pos,
                22,
                Color::srgb(0.62, 0.65, 0.56),
                195.0,
                0.55,
            );
            let sub = match kind {
                BossKind::IronRhino => "ENGINE EXPOSED  |  DODGE THE RAM!",
                BossKind::SkyFortress => "REACTOR EXPOSED  |  STRIKE ON LOW PASS!",
            };
            progress.show_banner("ARMOR BREACHED!", sub, Color::srgb(1.0, 0.68, 0.16));
            sounds.play(commands, sounds.explosion.clone(), 0.7);
            shake.add_trauma(0.75);
        }
        BossDamageOutcome::Destroyed => {
            // Simultaneous death rule: if player still has lives, record victory permanently
            // for this stage (survives non-final respawn until stage restart).
            if progress.lives > 0 {
                progress.boss_defeated = true;
                progress.score += 2500;
                progress.kills += 1;
                let (title, sub) = match kind {
                    BossKind::IronRhino => {
                        ("IRON RHINO DESTROYED!", "LZ CLEAR  |  GET TO THE CHOPPER!")
                    }
                    BossKind::SkyFortress => (
                        "SKY FORTRESS DESTROYED!",
                        "CITADEL LIBERATED  |  GET TO THE CHOPPER!",
                    ),
                };
                progress.show_banner(title, sub, Color::srgb(0.35, 1.0, 0.55));
            }
            if let Some(ref mut writer) = explosions {
                for &(ox, oy) in &[(-18.0, 4.0), (0.0, 8.0), (18.0, -2.0)] {
                    writer.write(ExplosionEvent {
                        center: boss_pos + Vec2::new(ox, oy),
                        radius: 46.0,
                        damage: 0,
                        damages_actors: false,
                        stun: 0.0,
                        shake_intensity: 0.85,
                    });
                }
            } else {
                spawn_burst_particles(
                    commands,
                    sprites,
                    progress,
                    boss_pos,
                    28,
                    Color::srgb(1.0, 0.62, 0.18),
                    240.0,
                    0.6,
                );
            }
            sounds.play(commands, sounds.victory.clone(), 0.55);
            shake.add_trauma(0.95);
        }
    }
}

type BossTelegraphFilter = (Without<ArmoredBoss>, Without<Player>);

/// Runs the two-phase Boss AI (Iron Rhino APC & Sky Fortress Gunship):
/// sector telegraphs, cannon barrages, bounded troop drops, ram/low-swoop passes, and stuck vulnerability windows.
#[allow(clippy::too_many_arguments)]
pub fn update_boss(
    mut commands: Commands,
    time: Res<Time>,
    hitstop: Res<Hitstop>,
    mut level_world: ResMut<LevelWorld>,
    mut progress: ResMut<GameProgress>,
    mut shake: ResMut<ScreenShake>,
    mut next_state: ResMut<NextState<GameState>>,
    mut explosions: MessageWriter<ExplosionEvent>,
    sprites: Res<GameSprites>,
    sounds: Res<SoundBank>,
    time_slow: Option<Res<TimeSlow>>,
    mut boss_q: Query<(Entity, &mut ArmoredBoss, &mut Transform, &mut Sprite)>,
    mut telegraph_q: Query<(&mut Transform, &mut Visibility, &mut Sprite), BossTelegraphFilter>,
    mut player_q: Query<(&mut Player, &mut Transform), Without<ArmoredBoss>>,
) {
    if hitstop.is_active() {
        return;
    }

    let world_crawl = time_slow
        .as_deref()
        .filter(|s| s.timer > 0.0)
        .map(|_| 0.4)
        .unwrap_or(1.0);
    let dt = (time.delta_secs() * world_crawl).min(0.05);

    for (entity, mut boss, mut tf, mut sprite) in &mut boss_q {
        let mut pos = tf.translation.truncate();
        let half = boss.half_extents();

        // Check if destroyed (e.g. from projectile/melee/explosion/falling block or pit)
        if boss.is_dead() || pos.y < -TILE_SIZE * 2.0 {
            if !boss.is_dead() {
                boss.phase = BossPhase::Pursuit;
                boss.engine_hp = 0;
                handle_boss_damage_outcome(
                    &mut commands,
                    boss.kind,
                    BossDamageOutcome::Destroyed,
                    pos,
                    &mut progress,
                    &mut shake,
                    Some(&mut explosions),
                    &sprites,
                    &sounds,
                );
            }
            commands.entity(entity).despawn();
            continue;
        }

        boss.hurt_flash = (boss.hurt_flash - dt).max(0.0);
        boss.smoke_timer = (boss.smoke_timer - dt).max(0.0);

        // Exposed engine/reactor & stuck state belch thick warning smoke
        if boss.phase == BossPhase::Pursuit && boss.smoke_timer <= 0.0 {
            boss.smoke_timer = if boss.action == BossAction::Stuck {
                0.08
            } else {
                0.16
            };
            spawn_smoke_puff(&mut commands, &sprites, pos + Vec2::new(0.0, 14.0));
        }

        // Locate player & check engagement range
        let player_pos = player_q
            .single()
            .ok()
            .map(|(_, ptf)| ptf.translation.truncate());
        let engaged = player_pos.is_some_and(|p| pos.distance(p) <= BOSS_ENGAGE_DIST);

        // -------------------------------------------------------------------
        // Airborne Cargo Boss ("SKY FORTRESS") altitude cycling & troop drops
        // -------------------------------------------------------------------
        if boss.kind == BossKind::SkyFortress {
            let high_y = boss.home_pos.y + 52.0;
            // Low swoop hover sits right at jump/melee reach above the flight deck!
            let low_y = boss.home_pos.y + 8.0;
            let mut target_y = high_y + (time.elapsed_secs() * 2.4).sin() * 4.0;
            let mut show_telegraph = false;

            if engaged && let Some(ppos) = player_pos {
                boss.timer -= dt;
                match boss.action {
                    BossAction::Idle => {
                        boss.facing = if ppos.x < pos.x { -1.0 } else { 1.0 };
                        // Drift slowly above the deck
                        let cruise_x = (ppos.x + 54.0).clamp(boss.arena_min_x, boss.arena_max_x);
                        boss.vel.x = ((cruise_x - pos.x) * 2.2).clamp(-70.0, 70.0);
                        if boss.timer <= 0.0 {
                            boss.action = BossAction::TelegraphVolley;
                            boss.timer = 0.65;
                            sounds.play(&mut commands, sounds.alert.clone(), 0.45);
                        }
                    }
                    BossAction::TelegraphVolley => {
                        boss.vel.x *= 0.85;
                        show_telegraph = true;
                        if boss.timer <= 0.0 {
                            boss.action = BossAction::FiringVolley;
                            boss.volley_shots = if boss.phase == BossPhase::Pursuit {
                                4
                            } else {
                                3
                            };
                            boss.timer = 0.05;
                        }
                    }
                    BossAction::FiringVolley => {
                        boss.vel.x = 0.0;
                        if boss.timer <= 0.0 {
                            if boss.volley_shots > 0 {
                                boss.volley_shots -= 1;
                                boss.timer = 0.24;
                                let muzzle = pos + Vec2::new(boss.facing * 24.0, -4.0);
                                let dir = (ppos - muzzle).normalize_or_zero();
                                commands.spawn((
                                    LevelEntity,
                                    Projectile {
                                        kind: ProjectileKind::EnemyBullet,
                                        vel: dir * 205.0,
                                        damage: 12,
                                        lifetime: 1.6,
                                        gravity_scale: 0.0,
                                        stuck: false,
                                        smoke_timer: 0.0,
                                        blast_radius: 0.0,
                                        blast_damage: 0,
                                        bounces: 0,
                                        homing: 0.0,
                                    },
                                    Sprite::from_image(sprites.enemy_bullet.clone()),
                                    Transform::from_translation(muzzle.extend(Z_PROJECTILES))
                                        .with_rotation(Quat::from_rotation_z(dir.to_angle())),
                                ));
                                // Drop a visible arcing frag bomb from cargo bay on first shot
                                if boss.volley_shots == 1 {
                                    commands.spawn((
                                        LevelEntity,
                                        Projectile {
                                            kind: ProjectileKind::EnemyGrenade,
                                            vel: Vec2::new(boss.facing * 42.0, -35.0),
                                            damage: 14,
                                            lifetime: 1.35,
                                            gravity_scale: 0.55,
                                            stuck: false,
                                            smoke_timer: 0.0,
                                            blast_radius: 30.0,
                                            blast_damage: 45,
                                            bounces: 1,
                                            homing: 0.0,
                                        },
                                        Sprite {
                                            image: sprites.enemy_grenade.clone(),
                                            custom_size: Some(Vec2::splat(8.0)),
                                            ..default()
                                        },
                                        Transform::from_xyz(pos.x, pos.y - 12.0, Z_PROJECTILES),
                                    ));
                                }
                                spawn_muzzle_flash(&mut commands, &sprites, muzzle, boss.facing);
                                sounds.play(&mut commands, sounds.shotgun.clone(), 0.42);
                                shake.add_trauma(0.16);
                            } else {
                                // Drop a bounded paratrooper wave (max 2 waves of 2 grunts total!)
                                if boss.reinforcements_spawned < AIR_BOSS_MAX_REINFORCEMENT_WAVES {
                                    boss.reinforcements_spawned += 1;
                                    for dx in [-14.0_f32, 14.0] {
                                        let drop = Vec2::new(
                                            (pos.x + dx).clamp(boss.arena_min_x, boss.arena_max_x),
                                            pos.y - 18.0,
                                        );
                                        spawn_enemy(
                                            &mut commands,
                                            &sprites,
                                            drop,
                                            EnemySpawnKind::Grunt,
                                        );
                                    }
                                    spawn_smoke_puff(&mut commands, &sprites, pos - Vec2::Y * 14.0);
                                    sounds.play(&mut commands, sounds.alert.clone(), 0.4);
                                }
                                boss.action = BossAction::TelegraphRam;
                                boss.timer = 0.6;
                            }
                        }
                    }
                    BossAction::TelegraphRam => {
                        boss.vel.x = 0.0;
                        boss.facing = if ppos.x < pos.x { -1.0 } else { 1.0 };
                        show_telegraph = true;
                        target_y = low_y + 18.0;
                        if boss.timer <= 0.0 {
                            boss.action = BossAction::Ramming;
                            boss.timer = 1.05;
                            sounds.play(&mut commands, sounds.rocket.clone(), 0.45);
                        }
                    }
                    BossAction::Ramming => {
                        // Low strafing swoop across the deck!
                        target_y = low_y;
                        let swoop_speed = if boss.phase == BossPhase::Pursuit {
                            138.0
                        } else {
                            112.0
                        };
                        boss.vel.x = boss.facing * swoop_speed;
                        let hit_edge = (boss.facing < 0.0 && pos.x <= boss.arena_min_x)
                            || (boss.facing > 0.0 && pos.x >= boss.arena_max_x);
                        if hit_edge || boss.timer <= 0.0 {
                            boss.vel.x = 0.0;
                            boss.action = BossAction::Stuck;
                            boss.timer = 2.1;
                            shake.add_trauma(0.24);
                        }
                    }
                    BossAction::Stuck => {
                        // Reactor venting / low hover: vulnerable & directly reachable by melee!
                        boss.vel.x = 0.0;
                        target_y = low_y;
                        if boss.timer <= 0.0 {
                            boss.action = BossAction::Idle;
                            boss.timer = 0.75;
                        }
                    }
                }
            } else {
                boss.vel.x = 0.0;
            }

            pos.x = (pos.x + boss.vel.x * dt).clamp(boss.arena_min_x, boss.arena_max_x);
            pos.y = pos.y.lerp(target_y, (5.5 * dt).min(1.0));
            tf.translation.x = pos.x;
            tf.translation.y = pos.y;

            // Low swoop contact hurts the player (safe to slash while Stuck!)
            if boss.action == BossAction::Ramming
                && let Ok((mut player, mut ptf)) = player_q.single_mut()
                && aabb_overlaps(
                    pos,
                    Vec2::new(AIR_BOSS_HALF_W - 4.0, AIR_BOSS_HALF_H - 3.0),
                    ptf.translation.truncate(),
                    Vec2::new(PLAYER_HALF_W, PLAYER_HALF_H),
                )
            {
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

            sprite.image = if boss.phase == BossPhase::Armor {
                sprites.boss_sky_armored.clone()
            } else {
                sprites.boss_sky_exposed.clone()
            };
            sprite.flip_x = boss.facing > 0.0;
            sprite.color = if boss.hurt_flash > 0.0 {
                Color::srgb(1.0, 0.45, 0.35)
            } else if boss.action == BossAction::Stuck
                && ((time.elapsed_secs() * 14.0) as u32).is_multiple_of(2)
            {
                Color::srgb(1.0, 0.85, 0.55)
            } else {
                Color::WHITE
            };

            if let Ok((mut t_tf, mut t_vis, mut t_spr)) = telegraph_q.get_mut(boss.telegraph_entity)
            {
                if show_telegraph {
                    t_tf.translation.x = boss.facing * 64.0;
                    t_tf.translation.y = if boss.action == BossAction::TelegraphRam {
                        -12.0
                    } else {
                        -16.0
                    };
                    let blink = ((time.elapsed_secs() * 20.0) as u32).is_multiple_of(2);
                    t_spr.color = if blink {
                        Color::srgba(1.0, 0.95, 0.4, 0.95)
                    } else {
                        Color::srgba(1.0, 0.25, 0.2, 0.65)
                    };
                    *t_vis = Visibility::Inherited;
                } else {
                    *t_vis = Visibility::Hidden;
                }
            }
            continue;
        }

        let mut show_telegraph = false;
        if engaged && let Some(ppos) = player_pos {
            boss.timer -= dt;
            match boss.phase {
                BossPhase::Armor => match boss.action {
                    BossAction::Idle => {
                        boss.vel.x = 0.0;
                        boss.facing = if ppos.x < pos.x { -1.0 } else { 1.0 };
                        if boss.timer <= 0.0 {
                            boss.action = BossAction::TelegraphVolley;
                            boss.timer = 0.72;
                            sounds.play(&mut commands, sounds.alert.clone(), 0.45);
                        }
                    }
                    BossAction::TelegraphVolley => {
                        boss.vel.x = 0.0;
                        show_telegraph = true;
                        if boss.timer <= 0.0 {
                            boss.action = BossAction::FiringVolley;
                            boss.volley_shots = 3;
                            boss.timer = 0.05;
                        }
                    }
                    BossAction::FiringVolley => {
                        boss.vel.x = 0.0;
                        if boss.timer <= 0.0 {
                            if boss.volley_shots > 0 {
                                boss.volley_shots -= 1;
                                boss.timer = 0.22;
                                let muzzle = pos + Vec2::new(boss.facing * 24.0, 5.0);
                                let aim_y = ((ppos.y - muzzle.y) / 140.0).clamp(-0.28, 0.28);
                                let dir = Vec2::new(boss.facing, aim_y).normalize();
                                commands.spawn((
                                    LevelEntity,
                                    Projectile {
                                        kind: ProjectileKind::EnemyBullet,
                                        vel: dir * 215.0,
                                        damage: 14,
                                        lifetime: 1.5,
                                        gravity_scale: 0.0,
                                        stuck: false,
                                        smoke_timer: 0.0,
                                        blast_radius: 0.0,
                                        blast_damage: 0,
                                        bounces: 0,
                                        homing: 0.0,
                                    },
                                    Sprite::from_image(sprites.enemy_bullet.clone()),
                                    Transform::from_translation(muzzle.extend(Z_PROJECTILES))
                                        .with_rotation(Quat::from_rotation_z(dir.to_angle())),
                                ));
                                spawn_muzzle_flash(&mut commands, &sprites, muzzle, boss.facing);
                                sounds.play(&mut commands, sounds.shotgun.clone(), 0.42);
                                shake.add_trauma(0.18);
                            } else {
                                boss.action = BossAction::Idle;
                                boss.timer = 1.35;
                            }
                        }
                    }
                    _ => {
                        boss.action = BossAction::Idle;
                        boss.timer = 0.8;
                    }
                },
                BossPhase::Pursuit => match boss.action {
                    BossAction::Idle => {
                        boss.vel.x = 0.0;
                        boss.facing = if ppos.x < pos.x { -1.0 } else { 1.0 };
                        if boss.timer <= 0.0 {
                            boss.action = BossAction::TelegraphRam;
                            boss.timer = 0.75;
                            sounds.play(&mut commands, sounds.alert.clone(), 0.55);
                        }
                    }
                    BossAction::TelegraphRam => {
                        boss.vel.x = 0.0;
                        show_telegraph = true;
                        if boss.timer <= 0.0 {
                            boss.action = BossAction::Ramming;
                            boss.timer = 1.05;
                            sounds.play(&mut commands, sounds.rocket.clone(), 0.5);
                        }
                    }
                    BossAction::Ramming => {
                        boss.vel.x = boss.facing * BOSS_RAM_SPEED;
                        // Smash through soft cover (Dirt / Wood / GrassDirt) along the ram lane!
                        let front_x = pos.x + boss.facing * (BOSS_HALF_W + 4.0);
                        for dy in [-6.0_f32, 4.0] {
                            let (tx, ty) = TileMap::world_to_tile(Vec2::new(front_x, pos.y + dy));
                            let k = level_world.map.get_kind(tx, ty);
                            if matches!(k, TileKind::Dirt | TileKind::GrassDirt | TileKind::Wood)
                                && let Some(res) = level_world.map.damage_tile(
                                    tx,
                                    ty,
                                    999,
                                    DamageSource::Explosion,
                                )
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
                                shake.add_trauma(0.16);
                            }
                        }

                        // Stop cleanly inside arena bounds (leaving escape space at edges!)
                        let hit_edge = (boss.facing < 0.0 && pos.x <= boss.arena_min_x)
                            || (boss.facing > 0.0 && pos.x >= boss.arena_max_x);
                        if hit_edge || boss.timer <= 0.0 {
                            boss.vel.x = 0.0;
                            boss.action = BossAction::Stuck;
                            boss.timer = 1.65;
                            shake.add_trauma(0.28);
                        }
                    }
                    BossAction::Stuck => {
                        boss.vel.x = 0.0;
                        if boss.timer <= 0.0 {
                            boss.action = BossAction::Idle;
                            boss.timer = 0.55;
                        }
                    }
                    _ => {
                        boss.action = BossAction::Idle;
                        boss.timer = 0.6;
                    }
                },
            }
        } else {
            boss.vel.x = 0.0;
        }

        // Gravity & solid tile collision
        boss.vel.y = (boss.vel.y - GRAVITY * dt).max(-MAX_FALL_SPEED);
        let motion = move_and_collide(&level_world.map, pos, boss.vel, half, dt);
        pos = motion.pos;
        boss.vel = motion.vel;
        if boss.action == BossAction::Ramming && (motion.hit_wall_left || motion.hit_wall_right) {
            boss.vel.x = 0.0;
            boss.action = BossAction::Stuck;
            boss.timer = 1.65;
            shake.add_trauma(0.32);
        }

        tf.translation.x = pos.x;
        tf.translation.y = pos.y;

        // Ram contact damages the player!
        if boss.action == BossAction::Ramming
            && let Ok((mut player, mut ptf)) = player_q.single_mut()
            && aabb_overlaps(
                pos,
                Vec2::new(BOSS_HALF_W - 2.0, BOSS_HALF_H - 2.0),
                ptf.translation.truncate(),
                Vec2::new(PLAYER_HALF_W, PLAYER_HALF_H),
            )
        {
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

        // Visual state: armored vs exposed sprite, facing flip, hurt/stuck pulse
        sprite.image = if boss.phase == BossPhase::Armor {
            sprites.boss_apc_armored.clone()
        } else {
            sprites.boss_apc_exposed.clone()
        };
        // Default art faces left (-1.0), so flip_x when facing right (+1.0)
        sprite.flip_x = boss.facing > 0.0;
        sprite.color = if boss.hurt_flash > 0.0 {
            Color::srgb(1.0, 0.45, 0.35)
        } else if boss.action == BossAction::Stuck
            && ((time.elapsed_secs() * 14.0) as u32).is_multiple_of(2)
        {
            Color::srgb(1.0, 0.85, 0.55)
        } else {
            Color::WHITE
        };

        // Update warning telegraph beam child
        if let Ok((mut t_tf, mut t_vis, mut t_spr)) = telegraph_q.get_mut(boss.telegraph_entity) {
            if show_telegraph {
                let y = if boss.action == BossAction::TelegraphRam {
                    -2.0
                } else {
                    5.0
                };
                t_tf.translation.x = boss.facing * 74.0;
                t_tf.translation.y = y;
                let blink = ((time.elapsed_secs() * 20.0) as u32).is_multiple_of(2);
                t_spr.color = if blink {
                    Color::srgba(1.0, 0.95, 0.4, 0.95)
                } else {
                    Color::srgba(1.0, 0.25, 0.2, 0.65)
                };
                *t_vis = Visibility::Inherited;
            } else {
                *t_vis = Visibility::Hidden;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boss_transitions_from_armor_to_pursuit_and_takes_bonus_when_stuck() {
        let mut boss = ArmoredBoss::new(200.0, Entity::PLACEHOLDER);
        assert_eq!(boss.phase, BossPhase::Armor);

        assert_eq!(boss.apply_damage(60), BossDamageOutcome::Damaged);
        assert_eq!(boss.armor_hp, BOSS_ARMOR_MAX_HP - 60);

        // Breaking armor switches directly into Pursuit phase
        assert_eq!(boss.apply_damage(80), BossDamageOutcome::ArmorBreached);
        assert_eq!(boss.phase, BossPhase::Pursuit);
        assert_eq!(boss.engine_hp, BOSS_ENGINE_MAX_HP);

        // Stuck state multiplies engine damage by 1.5x
        boss.action = BossAction::Stuck;
        assert_eq!(boss.apply_damage(40), BossDamageOutcome::Damaged);
        assert_eq!(boss.engine_hp, BOSS_ENGINE_MAX_HP - 60);

        // Final blow destroys the engine
        assert_eq!(boss.apply_damage(100), BossDamageOutcome::Destroyed);
        assert!(boss.is_dead());
    }
}
