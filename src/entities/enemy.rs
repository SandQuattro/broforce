use bevy::prelude::*;

use super::bro::Player;
use super::combat::{Lure, Projectile, ProjectileKind};
use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    BOMBER_SPEED, ENEMY_HALF_H, ENEMY_HALF_W, GRAVITY, GRUNT_SPEED, HEAVY_SPEED, MAX_FALL_SPEED,
    TILE_SIZE, Z_ALERT, Z_ENEMIES, Z_PROJECTILES,
};
use crate::game_state::{ExplosionEvent, GameProgress, LevelEntity, TimeSlow};
use crate::juice::{Hitstop, spawn_blood_splatter, spawn_burst_particles, spawn_muzzle_flash};
use crate::world::LevelWorld;
use crate::world::levels::EnemySpawnKind;
use crate::world::physics::{
    has_floor_ahead, has_line_of_sight, move_and_collide, overlaps_hazard,
};
use crate::world::tilemap::TileMap;

const HALF: Vec2 = Vec2::new(ENEMY_HALF_W, ENEMY_HALF_H);
const REACTION_TIME: f32 = 0.48;

#[derive(Component)]
pub struct Enemy {
    pub hp: i32,
    pub vel: Vec2,
    pub hurt_flash: f32,
    /// Seconds of daze left (flashbangs). While dazed the enemy neither moves nor attacks.
    pub stun: f32,
    /// Seconds of disorientation left (Neuralyzer). While confused the enemy
    /// wanders aimlessly and forgets the engagement.
    pub confusion: f32,
    kind: EnemySpawnKind,
    facing: f32,
    alert_icon: Entity,
    // None while patrolling. First shot is delayed so the player can react to the icon.
    attack_timer: Option<f32>,
    /// Seconds to display the `?` comic bubble after losing sight of the player.
    question_timer: f32,
    anim_time: f32,
    on_ground: bool,
    burst: u8,
}

#[derive(Debug, PartialEq)]
enum Attack {
    Shoot(Vec2),
    Detonate,
}

impl Enemy {
    fn new(kind: EnemySpawnKind, alert_icon: Entity) -> Self {
        Self {
            hp: match kind {
                EnemySpawnKind::Grunt => 24,
                EnemySpawnKind::Heavy => 68,
                EnemySpawnKind::Bomber => 14,
            },
            vel: Vec2::ZERO,
            hurt_flash: 0.0,
            stun: 0.0,
            confusion: 0.0,
            kind,
            facing: -1.0,
            alert_icon,
            attack_timer: None,
            question_timer: 0.0,
            anim_time: 0.0,
            on_ground: true,
            burst: 0,
        }
    }

    fn step(
        &mut self,
        map: &TileMap,
        pos: &mut Vec2,
        target: Option<Vec2>,
        lure: Option<Vec2>,
        dt: f32,
    ) -> Option<Attack> {
        let mut attack = None;
        let mut speed = 0.0;
        if self.stun > 0.0 {
            // Dazed: stand still, forget the engagement until the flash wears off.
            self.stun = (self.stun - dt).max(0.0);
            self.attack_timer = None;
            self.burst = 0;
        } else if self.confusion > 0.0 {
            // Neuralyzed: wander aimlessly, forget the engagement.
            self.confusion = (self.confusion - dt).max(0.0);
            self.attack_timer = None;
            self.burst = 0;
            self.facing = if ((self.confusion * 2.0) as i32) % 2 == 0 {
                -1.0
            } else {
                1.0
            };
            let ahead = has_floor_ahead(map, *pos, HALF, self.facing);
            let turn = !ahead && has_floor_ahead(map, *pos, HALF, -self.facing);
            if turn {
                self.facing *= -1.0;
            }
            if ahead || turn {
                speed = if self.kind == EnemySpawnKind::Heavy {
                    HEAVY_SPEED
                } else {
                    GRUNT_SPEED
                };
            }
        } else if let Some(l) = lure {
            // Decoyed (turkey bomb, hologram): the patrol drifts toward the
            // lure and holds fire while it is around.
            self.attack_timer = None;
            self.burst = 0;
            self.facing = (l.x - pos.x).signum();
            let ahead = has_floor_ahead(map, *pos, HALF, self.facing);
            let turn = !ahead && has_floor_ahead(map, *pos, HALF, -self.facing);
            if turn {
                self.facing *= -1.0;
            }
            if ahead || turn {
                speed = if self.kind == EnemySpawnKind::Heavy {
                    HEAVY_SPEED
                } else {
                    GRUNT_SPEED
                };
            }
        } else if let Some(player) = target
            .filter(|&p| pos.distance(p) <= 8.0 * TILE_SIZE && has_line_of_sight(map, *pos, p))
        {
            let delta = player - *pos;
            self.facing = delta.x.signum();
            let timer = self.attack_timer.get_or_insert(REACTION_TIME);
            *timer -= dt;
            if *timer <= 0.0 {
                if self.kind == EnemySpawnKind::Bomber {
                    if delta.length() <= TILE_SIZE {
                        attack = Some(Attack::Detonate);
                    } else {
                        speed = BOMBER_SPEED;
                    }
                } else {
                    attack = Some(Attack::Shoot(delta.normalize_or_zero()));
                    if self.kind == EnemySpawnKind::Heavy {
                        self.burst = (self.burst + 1) % 3;
                    }
                    *timer = if self.burst == 0 { 1.15 } else { 0.14 };
                }
            }
        } else {
            self.attack_timer = None;
            self.burst = 0;
            let ahead = has_floor_ahead(map, *pos, HALF, self.facing);
            let turn = !ahead && has_floor_ahead(map, *pos, HALF, -self.facing);
            if turn {
                self.facing *= -1.0;
            }
            if ahead || turn {
                speed = if self.kind == EnemySpawnKind::Heavy {
                    HEAVY_SPEED
                } else {
                    GRUNT_SPEED
                };
            }
        }

        // Preserve the knockback velocity supplied by the weapon until the flash ends.
        self.hurt_flash = (self.hurt_flash - dt).max(0.0);
        if self.hurt_flash == 0.0 {
            self.vel.x = self.facing * speed;
        }
        self.vel.y = (self.vel.y - GRAVITY * dt).max(-MAX_FALL_SPEED);
        let motion = move_and_collide(map, *pos, self.vel, HALF, dt);
        *pos = motion.pos;
        self.vel = motion.vel;
        self.on_ground = motion.on_ground;
        if motion.hit_wall_right {
            self.facing = -1.0;
        } else if motion.hit_wall_left {
            self.facing = 1.0;
        }
        attack
    }
}

// Let players inspect the controls before leaving the starting tile.
fn player_target(progress: &GameProgress, player: Vec2) -> Option<Vec2> {
    (progress.checkpoint_reached || player.x > progress.checkpoint_pos.x + TILE_SIZE * 0.5)
        .then_some(player)
}

pub fn spawn_enemy(
    commands: &mut Commands,
    sprites: &GameSprites,
    pos: Vec2,
    kind: EnemySpawnKind,
) {
    let image = match kind {
        EnemySpawnKind::Grunt => &sprites.enemy_grunt,
        EnemySpawnKind::Bomber => &sprites.enemy_bomber,
        EnemySpawnKind::Heavy => &sprites.enemy_heavy,
    };
    let icon = commands
        .spawn((
            Sprite {
                image: sprites.vfx.bubble_alert.clone(),
                custom_size: Some(Vec2::new(14.0, 16.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 17.0, Z_ALERT - Z_ENEMIES),
            Visibility::Hidden,
        ))
        .id();
    commands
        .spawn((
            LevelEntity,
            Enemy::new(kind, icon),
            Sprite::from_image(image.clone()),
            Transform::from_translation(pos.extend(Z_ENEMIES)),
        ))
        .add_child(icon);
}

#[allow(clippy::too_many_arguments)]
pub fn update_enemies(
    mut commands: Commands,
    time: Res<Time>,
    hitstop: Res<Hitstop>,
    level: Res<LevelWorld>,
    mut progress: ResMut<GameProgress>,
    sprites: Res<GameSprites>,
    sounds: Res<SoundBank>,
    mut explosions: MessageWriter<ExplosionEvent>,
    time_slow: Option<Res<TimeSlow>>,
    player: Query<&Transform, (With<Player>, Without<Enemy>)>,
    turkeys: Query<&Transform, (With<Lure>, Without<Enemy>)>,
    mut enemies: Query<(Entity, &mut Enemy, &mut Transform, &mut Sprite)>,
    mut bubbles: Query<(&mut Sprite, &mut Visibility), Without<Enemy>>,
) {
    if hitstop.is_active() {
        return;
    }
    let Ok(player) = player.single() else { return };
    let target = player_target(&progress, player.translation.truncate());
    let world_crawl = time_slow
        .as_deref()
        .filter(|s| s.timer > 0.0)
        .map(|_| 0.35)
        .unwrap_or(1.0);
    let dt = (time.delta_secs() * world_crawl).min(0.05);
    for (entity, mut enemy, mut transform, mut sprite) in &mut enemies {
        let mut pos = transform.translation.truncate();
        let was_alert = enemy.attack_timer.is_some();
        let lure = turkeys
            .iter()
            .map(|t| t.translation.truncate())
            .find(|t| pos.distance(*t) <= 7.0 * TILE_SIZE);
        let attack = if enemy.hp > 0 {
            enemy.step(&level.map, &mut pos, target, lure, dt)
        } else {
            None
        };
        if attack == Some(Attack::Detonate) {
            explosions.write(ExplosionEvent {
                center: pos,
                radius: 36.0,
                damage: 90,
                damages_actors: true,
                stun: 0.0,
                shake_intensity: 0.55,
            });
            enemy.hp = 0;
        }
        if enemy.hp <= 0 || pos.y < -TILE_SIZE || overlaps_hazard(&level.map, pos, HALF) {
            commands.entity(entity).despawn();
            progress.kills += 1;
            progress.score += if enemy.kind == EnemySpawnKind::Heavy {
                250
            } else {
                100
            };
            spawn_blood_splatter(&mut commands, &sprites, &mut progress, pos);
            spawn_burst_particles(
                &mut commands,
                &sprites,
                &mut progress,
                pos,
                9,
                Color::srgb(0.95, 0.24, 0.16),
                110.0,
                0.32,
            );
            continue;
        }
        transform.translation = pos.extend(Z_ENEMIES);
        sprite.flip_x = enemy.facing < 0.0;
        let frames = match enemy.kind {
            EnemySpawnKind::Grunt => &sprites.anim.enemy_grunt,
            EnemySpawnKind::Bomber => &sprites.anim.enemy_bomber,
            EnemySpawnKind::Heavy => &sprites.anim.enemy_heavy,
        };
        if !enemy.on_ground {
            sprite.image = frames.jump.clone();
            transform.rotation = Quat::from_rotation_z((enemy.vel.y * 0.002).clamp(-0.22, 0.22));
        } else if enemy.vel.x.abs() > 8.0 {
            let speed_scale = if enemy.kind == EnemySpawnKind::Bomber {
                18.0
            } else {
                9.5
            };
            enemy.anim_time += dt * speed_scale;
            sprite.image = frames.run_frame(enemy.anim_time as usize);
            transform.rotation = Quat::IDENTITY;
        } else {
            enemy.anim_time = 0.0;
            sprite.image = frames.idle.clone();
            transform.rotation = Quat::IDENTITY;
        }
        sprite.color = if enemy.hurt_flash > 0.0 {
            Color::srgb(1.0, 0.35, 0.35)
        } else {
            Color::WHITE
        };

        // Comic speech bubble state: `!` when locked on, `?` when curious, dazed, lured, or just lost sight
        let is_alert = enemy.attack_timer.is_some();
        if is_alert && !was_alert {
            sounds.play(&mut commands, sounds.alert.clone(), 0.24);
            enemy.question_timer = 0.0;
        } else if !is_alert && was_alert {
            enemy.question_timer = 1.1;
        } else {
            enemy.question_timer = (enemy.question_timer - dt).max(0.0);
        }

        let show_question = !is_alert
            && (enemy.stun > 0.0
                || enemy.confusion > 0.0
                || lure.is_some()
                || enemy.question_timer > 0.0);

        if let Ok((mut b_sprite, mut b_vis)) = bubbles.get_mut(enemy.alert_icon) {
            if is_alert {
                b_sprite.image = sprites.vfx.bubble_alert.clone();
                *b_vis = Visibility::Inherited;
            } else if show_question {
                b_sprite.image = sprites.vfx.bubble_question.clone();
                *b_vis = Visibility::Inherited;
            } else {
                *b_vis = Visibility::Hidden;
            }
        }
        if let Some(Attack::Shoot(dir)) = attack {
            commands.spawn((
                LevelEntity,
                Projectile {
                    kind: ProjectileKind::EnemyBullet,
                    vel: dir * 155.0,
                    damage: 8,
                    lifetime: 1.25,
                    gravity_scale: 0.0,
                    stuck: false,
                    smoke_timer: 0.0,
                    blast_radius: 0.0,
                    blast_damage: 0,
                    bounces: 0,
                    homing: 0.0,
                },
                Sprite::from_image(sprites.enemy_bullet.clone()),
                Transform::from_translation(pos.extend(Z_PROJECTILES))
                    .with_rotation(Quat::from_rotation_z(dir.to_angle())),
            ));
            spawn_muzzle_flash(&mut commands, &sprites, pos + dir * 8.0, enemy.facing);
            sounds.play(&mut commands, sounds.rifle.clone(), 0.16);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::tilemap::TileKind;

    fn platform() -> TileMap {
        let mut map = TileMap::new(12, 6);
        for x in 2..10 {
            map.set(x, 1, TileKind::Dirt);
        }
        map
    }

    #[test]
    fn player_is_safe_until_leaving_the_starting_tile() {
        let progress = GameProgress::default();
        let start = progress.checkpoint_pos;
        assert_eq!(player_target(&progress, start), None);
        let ahead = start + Vec2::X * TILE_SIZE;
        assert_eq!(player_target(&progress, ahead), Some(ahead));
    }

    #[test]
    fn patrol_turns_at_ledge_and_falls_when_floor_is_destroyed() {
        let mut map = platform();
        let mut enemy = Enemy::new(EnemySpawnKind::Grunt, Entity::PLACEHOLDER);
        let mut pos = TileMap::tile_to_world(2, 2);
        let start = pos;
        enemy.step(&map, &mut pos, None, None, 0.05);
        assert!(pos.x > start.x);
        map.set(2, 1, TileKind::Empty);
        map.set(3, 1, TileKind::Empty);
        let before = pos.y;
        enemy.step(&map, &mut pos, None, None, 0.05);
        assert!(pos.y < before);
    }

    #[test]
    fn cover_breaks_target_lock_and_shooters_telegraph_their_first_shot() {
        for (kind, shots) in [(EnemySpawnKind::Grunt, 1), (EnemySpawnKind::Heavy, 3)] {
            let mut enemy = Enemy::new(kind, Entity::PLACEHOLDER);
            let mut map = platform();
            let mut pos = TileMap::tile_to_world(3, 2);
            let player = Some(TileMap::tile_to_world(8, 2));
            assert_eq!(enemy.step(&map, &mut pos, player, None, 0.05), None);
            assert!(enemy.attack_timer.is_some());
            map.set(5, 2, TileKind::Stone);
            assert_eq!(enemy.step(&map, &mut pos, player, None, 0.05), None);
            assert!(enemy.attack_timer.is_none());
            map.set(5, 2, TileKind::Empty);
            let mut count = 0;
            for frame in 1..=20 {
                if let Some(Attack::Shoot(_)) = enemy.step(&map, &mut pos, player, None, 0.05) {
                    assert!(frame as f32 * 0.05 >= REACTION_TIME);
                    count += 1;
                }
            }
            assert_eq!(count, shots);
        }
    }

    #[test]
    fn bomber_closes_distance_before_detonation() {
        let mut enemy = Enemy::new(EnemySpawnKind::Bomber, Entity::PLACEHOLDER);
        let map = platform();
        let mut pos = TileMap::tile_to_world(3, 2);
        let player = TileMap::tile_to_world(8, 2);
        let attack = (0..30).find_map(|_| enemy.step(&map, &mut pos, Some(player), None, 0.05));
        assert_eq!(attack, Some(Attack::Detonate));
        assert!(pos.distance(player) <= TILE_SIZE);
    }
}
