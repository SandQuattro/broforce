use bevy::prelude::*;

use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    GRAVITY, MAX_FALL_SPEED, PLAYER_HALF_H, PLAYER_HALF_W, TILE_SIZE, Z_ENEMIES, Z_FX,
    Z_PROJECTILES,
};
use crate::entities::bro::{Player, kill_or_respawn_player};
use crate::entities::combat::{Projectile, ProjectileKind};
use crate::game_state::{ExplosionEvent, GameProgress, GameState, LevelEntity, TimeSlow};
use crate::juice::{
    Hitstop, ScreenShake, spawn_burst_particles, spawn_muzzle_flash, spawn_smoke_puff,
    spawn_tile_debris,
};
use crate::world::LevelWorld;
use crate::world::physics::{aabb_overlaps, move_and_collide};
use crate::world::tilemap::{DamageSource, TileKind, TileMap};

pub const BOSS_HALF_W: f32 = 22.0;
pub const BOSS_HALF_H: f32 = 13.0;
pub const BOSS_ARMOR_MAX_HP: i32 = 120;
pub const BOSS_ENGINE_MAX_HP: i32 = 110;
const BOSS_ENGAGE_DIST: f32 = 15.0 * TILE_SIZE;
const BOSS_RAM_SPEED: f32 = 178.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossPhase {
    /// Phase 1: bolted side armor protects the engine; telegraphed cannon volleys.
    Armor,
    /// Phase 2: armor shattered; rams across the arena smashing cover, then stalls exposed.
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

/// Two-phase Armored Vehicle Boss ("IRON RHINO") guarding the Iron Fortress helipad.
#[derive(Component)]
pub struct ArmoredBoss {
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
    pub arena_min_x: f32,
    pub arena_max_x: f32,
    pub telegraph_entity: Entity,
}

impl ArmoredBoss {
    pub fn new(spawn_x: f32, telegraph_entity: Entity) -> Self {
        Self {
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
            // Leave clear climbing/escape space near both arena borders
            arena_min_x: (spawn_x - 110.0).max(TILE_SIZE * 4.0),
            arena_max_x: spawn_x + 36.0,
            telegraph_entity,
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

/// Applies boss phase-transition or destruction visual/progress side effects cleanly.
#[allow(clippy::too_many_arguments)]
pub fn handle_boss_damage_outcome(
    commands: &mut Commands,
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
            progress.show_banner(
                "ARMOR BREACHED!",
                "ENGINE EXPOSED  |  DODGE THE RAM!",
                Color::srgb(1.0, 0.68, 0.16),
            );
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
                progress.show_banner(
                    "IRON RHINO DESTROYED!",
                    "LZ CLEAR  |  GET TO THE CHOPPER!",
                    Color::srgb(0.35, 1.0, 0.55),
                );
            }
            if let Some(ref mut writer) = explosions {
                for &(ox, oy) in &[(-16.0, 4.0), (0.0, 8.0), (16.0, -2.0)] {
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

type BossPlayerFilter = (Without<ArmoredBoss>, Without<Visibility>);

/// Runs the Iron Rhino APC's two-phase AI, sector telegraphs, cannon barrages,
/// cover-smashing ram charges, and stuck vulnerability windows.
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
    mut telegraph_q: Query<(&mut Transform, &mut Visibility, &mut Sprite), Without<ArmoredBoss>>,
    mut player_q: Query<(&mut Player, &mut Transform), BossPlayerFilter>,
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
    let half = Vec2::new(BOSS_HALF_W, BOSS_HALF_H);

    for (entity, mut boss, mut tf, mut sprite) in &mut boss_q {
        let mut pos = tf.translation.truncate();

        // Check if destroyed (e.g. from projectile/melee/explosion/falling block or pit)
        if boss.is_dead() || pos.y < -TILE_SIZE * 2.0 {
            if !boss.is_dead() {
                boss.phase = BossPhase::Pursuit;
                boss.engine_hp = 0;
                handle_boss_damage_outcome(
                    &mut commands,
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

        // Exposed engine & stuck state belch thick warning smoke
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
