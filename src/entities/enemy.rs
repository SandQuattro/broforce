use bevy::prelude::*;

use super::bro::Player;
use super::combat::{Lure, Projectile, ProjectileKind};
use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    BOMBER_SPEED, ENEMY_HALF_H, ENEMY_HALF_W, GRAVITY, GRUNT_SPEED, HEAVY_SPEED, MAX_FALL_SPEED,
    TILE_SIZE, Z_ALERT, Z_ENEMIES, Z_PROJECTILES,
};
use crate::game_state::{ExplosionEvent, GameProgress, LevelEntity, TimeSlow};
use crate::juice::{Hitstop, spawn_blood_splatter, spawn_burst_particles, spawn_smoke_puff};
use crate::world::LevelWorld;
use crate::world::levels::EnemySpawnKind;
use crate::world::physics::{
    has_floor_ahead, has_line_of_sight, move_and_collide, overlaps_hazard,
};
use crate::world::tilemap::TileMap;

const HALF: Vec2 = Vec2::new(ENEMY_HALF_W, ENEMY_HALF_H);
const REACTION_TIME: f32 = 0.48;
const TARGET_MEMORY_SECS: f32 = 1.5;

#[derive(Component)]
pub struct EnemyGunVisual;

const ENEMY_GUN_FIRE_DURATION: f32 = 0.14;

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
    /// Seconds of burning panic left (flamethrower / fire / blasts).
    pub burning: f32,
    pub kind: EnemySpawnKind,
    facing: f32,
    alert_icon: Entity,
    gun_visual: Entity,
    shoot_anim: f32,
    // None while patrolling. First shot is delayed so the player can react to the icon.
    attack_timer: Option<f32>,
    /// Last known player position remembered briefly after losing line-of-sight.
    last_seen: Option<Vec2>,
    memory_timer: f32,
    /// Seconds to display the `?` comic bubble after losing sight of the player.
    question_timer: f32,
    /// Spotter reinforcement flag: each spotter can call at most ONE bounded wave.
    pub flare_called: bool,
    /// Turret barrel overheating cooldown timer (safe window to flank/advance!).
    pub cooling_timer: f32,
    /// Turrets linked to a PowerGenerator lose power (cannot fire) once their generator is destroyed.
    pub powered: bool,
    smoke_timer: f32,
    anim_time: f32,
    on_ground: bool,
    burst: u8,
}

#[derive(Debug, PartialEq)]
enum Attack {
    Shoot(Vec2),
    ThrowGrenade(Vec2),
    CallFlare,
    Detonate,
}

impl Enemy {
    fn new(kind: EnemySpawnKind, alert_icon: Entity, gun_visual: Entity) -> Self {
        Self {
            hp: match kind {
                EnemySpawnKind::Grunt => 24,
                EnemySpawnKind::Heavy => 68,
                EnemySpawnKind::Bomber => 14,
                EnemySpawnKind::Grenadier => 30,
                EnemySpawnKind::Spotter => 22,
                EnemySpawnKind::Turret => 52,
            },
            vel: Vec2::ZERO,
            hurt_flash: 0.0,
            stun: 0.0,
            confusion: 0.0,
            burning: 0.0,
            kind,
            facing: -1.0,
            alert_icon,
            gun_visual,
            shoot_anim: 0.0,
            attack_timer: None,
            last_seen: None,
            memory_timer: 0.0,
            question_timer: 0.0,
            flare_called: false,
            cooling_timer: 0.0,
            powered: true,
            smoke_timer: 0.0,
            anim_time: 0.0,
            on_ground: true,
            burst: 0,
        }
    }

    fn sight_range(&self) -> f32 {
        match self.kind {
            EnemySpawnKind::Grenadier | EnemySpawnKind::Turret => 10.0 * TILE_SIZE,
            EnemySpawnKind::Spotter => 9.5 * TILE_SIZE,
            _ => 8.0 * TILE_SIZE,
        }
    }

    fn target_in_turret_sector(&self, pos: Vec2, target: Vec2) -> bool {
        let delta = target - pos;
        // Turret is sector-locked to its front hemisphere within a +-36 degree vertical cone.
        delta.x * self.facing > 0.0 && delta.y.abs() <= delta.x.abs() * 0.72 + 10.0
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

        if self.cooling_timer > 0.0 {
            self.cooling_timer = (self.cooling_timer - dt).max(0.0);
        }

        // Check direct sightline to player
        let direct_target = target.filter(|&p| {
            pos.distance(p) <= self.sight_range()
                && has_line_of_sight(map, *pos, p)
                && (self.kind != EnemySpawnKind::Turret || self.target_in_turret_sector(*pos, p))
        });

        if let Some(p) = direct_target {
            self.last_seen = Some(p);
            self.memory_timer = TARGET_MEMORY_SECS;
        } else if self.memory_timer > 0.0 {
            self.memory_timer = (self.memory_timer - dt).max(0.0);
            if self.memory_timer <= 0.0 {
                self.last_seen = None;
            }
        }

        if self.burning > 0.0 {
            // Broforce classic: ignited mooks panic-sprint wildly until they burn out!
            self.burning = (self.burning - dt).max(0.0);
            self.attack_timer = None;
            self.last_seen = None;
            self.memory_timer = 0.0;
            self.burst = 0;
            if self.kind != EnemySpawnKind::Turret {
                if !has_floor_ahead(map, *pos, HALF, self.facing)
                    && has_floor_ahead(map, *pos, HALF, -self.facing)
                {
                    self.facing *= -1.0;
                }
                speed = GRUNT_SPEED * 1.95;
            }
        } else if self.stun > 0.0 {
            // Dazed: stand still, forget the engagement until the flash wears off.
            self.stun = (self.stun - dt).max(0.0);
            self.attack_timer = None;
            self.last_seen = None;
            self.memory_timer = 0.0;
            self.burst = 0;
        } else if self.confusion > 0.0 {
            // Neuralyzed: wander aimlessly, forget the engagement.
            self.confusion = (self.confusion - dt).max(0.0);
            self.attack_timer = None;
            self.last_seen = None;
            self.memory_timer = 0.0;
            self.burst = 0;
            if self.kind != EnemySpawnKind::Turret {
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
            }
        } else if let Some(l) = lure {
            // Decoyed (turkey bomb, hologram): stationary turrets hold fire; mobile patrols drift toward lure.
            self.attack_timer = None;
            self.burst = 0;
            if self.kind != EnemySpawnKind::Turret {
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
            }
        } else if let Some(player) = direct_target {
            let delta = player - *pos;
            if self.kind != EnemySpawnKind::Turret {
                self.facing = delta.x.signum();
            }
            match self.kind {
                EnemySpawnKind::Turret => {
                    if !self.powered {
                        self.attack_timer = None;
                        self.burst = 0;
                    } else if self.cooling_timer <= 0.0 {
                        let timer = self.attack_timer.get_or_insert(0.35);
                        *timer -= dt;
                        if *timer <= 0.0 {
                            attack = Some(Attack::Shoot(delta.normalize_or_zero()));
                            self.burst += 1;
                            if self.burst >= 5 {
                                self.burst = 0;
                                self.cooling_timer = 1.75;
                                self.attack_timer = None;
                            } else {
                                *timer = 0.11;
                            }
                        }
                    } else {
                        self.attack_timer = None;
                    }
                }
                EnemySpawnKind::Spotter if !self.flare_called => {
                    // Distinct wind-up pause while raising the signal flare so player can interrupt!
                    let timer = self.attack_timer.get_or_insert(1.05);
                    *timer -= dt;
                    if *timer <= 0.0 {
                        self.flare_called = true;
                        attack = Some(Attack::CallFlare);
                        *timer = 1.25;
                    }
                }
                EnemySpawnKind::Grenadier => {
                    let timer = self.attack_timer.get_or_insert(0.6);
                    *timer -= dt;
                    if *timer <= 0.0 {
                        // Lob a visible high-arc frag grenade toward the player
                        let vx = (delta.x * 1.45).clamp(-165.0, 165.0);
                        let vy = (165.0 + delta.y.max(0.0) * 0.75).clamp(150.0, 235.0);
                        attack = Some(Attack::ThrowGrenade(Vec2::new(vx, vy)));
                        *timer = 1.85;
                    }
                }
                EnemySpawnKind::Bomber => {
                    let timer = self.attack_timer.get_or_insert(REACTION_TIME);
                    *timer -= dt;
                    if *timer <= 0.0 {
                        if delta.length() <= TILE_SIZE {
                            attack = Some(Attack::Detonate);
                        } else if has_floor_ahead(map, *pos, HALF, self.facing) {
                            speed = BOMBER_SPEED;
                        }
                    }
                }
                _ => {
                    // Grunt, Heavy, or post-flare Spotter
                    let timer = self.attack_timer.get_or_insert(REACTION_TIME);
                    *timer -= dt;
                    if *timer <= 0.0 {
                        attack = Some(Attack::Shoot(delta.normalize_or_zero()));
                        if self.kind == EnemySpawnKind::Heavy {
                            self.burst = (self.burst + 1) % 3;
                        }
                        *timer = if self.burst == 0 { 1.15 } else { 0.14 };
                    }
                }
            }
        } else if let Some(mem_pos) = self.last_seen {
            // Brief target memory after losing line-of-sight: hold facing toward last seen spot
            // (and never blindly walk into a freshly blown pit!).
            self.attack_timer = None;
            self.burst = 0;
            if self.kind != EnemySpawnKind::Turret {
                let dx = mem_pos.x - pos.x;
                if dx.abs() > 6.0 {
                    self.facing = dx.signum();
                    if has_floor_ahead(map, *pos, HALF, self.facing) {
                        speed = GRUNT_SPEED * 0.55;
                    }
                }
            }
        } else {
            self.attack_timer = None;
            self.burst = 0;
            if self.kind != EnemySpawnKind::Turret {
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
        if self.kind != EnemySpawnKind::Turret {
            if motion.hit_wall_right {
                self.facing = -1.0;
            } else if motion.hit_wall_left {
                self.facing = 1.0;
            }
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
    let frames = match kind {
        EnemySpawnKind::Grunt => &sprites.anim.enemy_grunt,
        EnemySpawnKind::Bomber => &sprites.anim.enemy_bomber,
        EnemySpawnKind::Heavy => &sprites.anim.enemy_heavy,
        EnemySpawnKind::Grenadier => &sprites.anim.enemy_grenadier,
        EnemySpawnKind::Spotter => &sprites.anim.enemy_spotter,
        EnemySpawnKind::Turret => &sprites.anim.enemy_turret,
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
    let gun_visual = commands
        .spawn((
            EnemyGunVisual,
            Sprite {
                image: frames.gun_idle.clone(),
                custom_size: Some(Vec2::splat(32.0)),
                flip_x: true,
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.15),
        ))
        .id();
    commands
        .spawn((
            LevelEntity,
            Enemy::new(kind, icon, gun_visual),
            Sprite {
                image: frames.idle.clone(),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_ENEMIES)),
        ))
        .add_children(&[icon, gun_visual]);
}

type BubbleFilter = (Without<Enemy>, Without<EnemyGunVisual>);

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
    mut enemies: Query<(Entity, &mut Enemy, &mut Transform, &mut Sprite), Without<EnemyGunVisual>>,
    mut gun_visuals: Query<&mut Sprite, (With<EnemyGunVisual>, Without<Enemy>)>,
    mut bubbles: Query<(&mut Sprite, &mut Visibility), BubbleFilter>,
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

    let mut reinforcements_to_spawn: Vec<Vec2> = Vec::new();

    for (entity, mut enemy, mut transform, mut sprite) in &mut enemies {
        let mut pos = transform.translation.truncate();
        let was_alert = enemy.attack_timer.is_some();
        enemy.shoot_anim = (enemy.shoot_anim - dt).max(0.0);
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
            progress.score += match enemy.kind {
                EnemySpawnKind::Heavy | EnemySpawnKind::Turret => 250,
                EnemySpawnKind::Grenadier | EnemySpawnKind::Spotter => 175,
                _ => 100,
            };
            spawn_blood_splatter(&mut commands, &sprites, &mut progress, pos);
            sounds.play(&mut commands, sounds.mook_death.clone(), 0.42);
            sounds.play(&mut commands, sounds.gib_splat.clone(), 0.36);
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

        // Burning mook flames + damage, cooling steam on Turrets & flare sparks on Spotters
        enemy.smoke_timer = (enemy.smoke_timer - dt).max(0.0);
        if enemy.burning > 0.0 && enemy.smoke_timer <= 0.0 {
            enemy.smoke_timer = 0.095;
            enemy.hp -= 2;
            spawn_smoke_puff(&mut commands, &sprites, pos + Vec2::new(0.0, 9.0));
            spawn_burst_particles(
                &mut commands,
                &sprites,
                &mut progress,
                pos + Vec2::new(0.0, 4.0),
                3,
                Color::srgb(1.0, 0.48, 0.12),
                68.0,
                0.24,
            );
        } else if enemy.kind == EnemySpawnKind::Turret && !enemy.powered && enemy.smoke_timer <= 0.0
        {
            enemy.smoke_timer = 0.55;
            spawn_burst_particles(
                &mut commands,
                &sprites,
                &mut progress,
                pos + Vec2::new(0.0, 4.0),
                2,
                Color::srgb(0.35, 0.9, 1.0),
                55.0,
                0.22,
            );
        } else if enemy.kind == EnemySpawnKind::Turret
            && enemy.cooling_timer > 0.0
            && enemy.smoke_timer <= 0.0
        {
            enemy.smoke_timer = 0.2;
            spawn_smoke_puff(
                &mut commands,
                &sprites,
                pos + Vec2::new(enemy.facing * 7.0, 5.0),
            );
        } else if enemy.kind == EnemySpawnKind::Spotter
            && !enemy.flare_called
            && enemy.attack_timer.is_some()
            && enemy.smoke_timer <= 0.0
        {
            enemy.smoke_timer = 0.14;
            spawn_burst_particles(
                &mut commands,
                &sprites,
                &mut progress,
                pos + Vec2::new(enemy.facing * 4.0, 10.0),
                3,
                Color::srgb(1.0, 0.25, 0.18),
                55.0,
                0.24,
            );
        }

        transform.translation = pos.extend(Z_ENEMIES);
        sprite.flip_x = enemy.facing < 0.0;
        let frames = match enemy.kind {
            EnemySpawnKind::Grunt => &sprites.anim.enemy_grunt,
            EnemySpawnKind::Bomber => &sprites.anim.enemy_bomber,
            EnemySpawnKind::Heavy => &sprites.anim.enemy_heavy,
            EnemySpawnKind::Grenadier => &sprites.anim.enemy_grenadier,
            EnemySpawnKind::Spotter => &sprites.anim.enemy_spotter,
            EnemySpawnKind::Turret => &sprites.anim.enemy_turret,
        };
        if !enemy.on_ground {
            sprite.image = frames.jump.clone();
            transform.rotation = Quat::from_rotation_z((enemy.vel.y * 0.002).clamp(-0.22, 0.22));
        } else if enemy.vel.x.abs() > 8.0 {
            let speed_scale = if enemy.burning > 0.0 || enemy.kind == EnemySpawnKind::Bomber {
                20.0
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
        } else if enemy.burning > 0.0 {
            Color::srgb(1.0, 0.58, 0.18)
        } else if enemy.kind == EnemySpawnKind::Turret && !enemy.powered {
            Color::srgb(0.42, 0.48, 0.62)
        } else if enemy.kind == EnemySpawnKind::Spotter
            && !enemy.flare_called
            && enemy.attack_timer.is_some()
        {
            Color::srgb(1.0, 0.72, 0.55)
        } else {
            Color::WHITE
        };

        // Comic speech bubble state: `!` when locked on, `?` when curious, dazed, lured, or searching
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
                || enemy.memory_timer > 0.0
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

        match attack {
            Some(Attack::Shoot(dir)) => {
                enemy.shoot_anim = ENEMY_GUN_FIRE_DURATION;
                let speed = if enemy.kind == EnemySpawnKind::Turret {
                    205.0
                } else {
                    155.0
                };
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::EnemyBullet,
                        vel: dir * speed,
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
                sounds.play(&mut commands, sounds.rifle.clone(), 0.16);
            }
            Some(Attack::ThrowGrenade(vel)) => {
                commands.spawn((
                    LevelEntity,
                    Projectile {
                        kind: ProjectileKind::EnemyGrenade,
                        vel,
                        damage: 18,
                        lifetime: 1.15,
                        gravity_scale: 0.72,
                        stuck: false,
                        smoke_timer: 0.0,
                        blast_radius: 34.0,
                        blast_damage: 60,
                        bounces: 1,
                        homing: 0.0,
                    },
                    Sprite {
                        image: sprites.enemy_grenade.clone(),
                        custom_size: Some(Vec2::splat(8.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + enemy.facing * 6.0, pos.y + 4.0, Z_PROJECTILES),
                ));
                sounds.play(&mut commands, sounds.jump.clone(), 0.34);
            }
            Some(Attack::CallFlare) => {
                // Fire a bright crimson flare burst skyward; reinforcements stop once boss is defeated.
                spawn_burst_particles(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    pos + Vec2::new(0.0, 18.0),
                    14,
                    Color::srgb(1.0, 0.22, 0.18),
                    155.0,
                    0.55,
                );
                sounds.play(&mut commands, sounds.alert.clone(), 0.55);
                if !progress.boss_defeated {
                    reinforcements_to_spawn.push(pos + Vec2::new(enemy.facing * -24.0, 40.0));
                    reinforcements_to_spawn.push(pos + Vec2::new(enemy.facing * 24.0, 44.0));
                }
            }
            Some(Attack::Detonate) | None => {}
        }

        // Sync original 2-layer enemy weapon overlay (`mook_gun_anim` firing flash!)
        if let Ok(mut g_sprite) = gun_visuals.get_mut(enemy.gun_visual) {
            g_sprite.flip_x = enemy.facing < 0.0;
            g_sprite.color = sprite.color;
            g_sprite.image = frames.gun_frame(enemy.shoot_anim, ENEMY_GUN_FIRE_DURATION);
        }
    }

    for drop_pos in reinforcements_to_spawn {
        spawn_enemy(&mut commands, &sprites, drop_pos, EnemySpawnKind::Grunt);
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
        let mut enemy = Enemy::new(
            EnemySpawnKind::Grunt,
            Entity::PLACEHOLDER,
            Entity::PLACEHOLDER,
        );
        let mut pos = TileMap::tile_to_world(2, 2);
        let start = pos;
        for _ in 0..8 {
            enemy.step(&map, &mut pos, None, None, 0.05);
        }
        assert!(pos.x > start.x);
        for x in 2..10 {
            map.set(x, 1, TileKind::Empty);
        }
        let before = pos.y;
        for _ in 0..6 {
            enemy.step(&map, &mut pos, None, None, 0.05);
        }
        assert!(pos.y < before);
    }

    #[test]
    fn cover_breaks_target_lock_and_shooters_telegraph_their_first_shot() {
        for kind in [EnemySpawnKind::Grunt, EnemySpawnKind::Heavy] {
            let mut map = platform();
            let mut enemy = Enemy::new(kind, Entity::PLACEHOLDER, Entity::PLACEHOLDER);
            let mut pos = TileMap::tile_to_world(3, 2);
            let player = Some(TileMap::tile_to_world(8, 2));
            assert_eq!(enemy.step(&map, &mut pos, player, None, 0.05), None);
            assert!(enemy.attack_timer.is_some());
            map.set(5, 2, TileKind::Stone);
            assert_eq!(enemy.step(&map, &mut pos, player, None, 0.05), None);
            assert!(enemy.attack_timer.is_none());
            map.set(5, 2, TileKind::Empty);
            let shots = (0..18)
                .filter(|_| {
                    matches!(
                        enemy.step(&map, &mut pos, player, None, 0.05),
                        Some(Attack::Shoot(_))
                    )
                })
                .count();
            assert!(shots >= 1);
        }
    }

    #[test]
    fn bomber_closes_distance_before_detonation() {
        let map = platform();
        let mut enemy = Enemy::new(
            EnemySpawnKind::Bomber,
            Entity::PLACEHOLDER,
            Entity::PLACEHOLDER,
        );
        let mut pos = TileMap::tile_to_world(3, 2);
        let player = Some(TileMap::tile_to_world(7, 2));
        let start_x = pos.x;
        let detonated = (0..40)
            .any(|_| enemy.step(&map, &mut pos, player, None, 0.05) == Some(Attack::Detonate));
        assert!(detonated);
        assert!(pos.x > start_x + TILE_SIZE);
    }

    #[test]
    fn turret_fires_in_front_sector_overheats_and_cannot_shoot_behind() {
        let map = platform();
        let mut turret = Enemy::new(
            EnemySpawnKind::Turret,
            Entity::PLACEHOLDER,
            Entity::PLACEHOLDER,
        );
        let mut pos = TileMap::tile_to_world(6, 2);

        // Player behind turret (to the right, while turret faces left -1.0): turret cannot fire!
        let behind = Some(TileMap::tile_to_world(9, 2));
        for _ in 0..20 {
            assert_eq!(turret.step(&map, &mut pos, behind, None, 0.05), None);
        }

        // Player in front sector (to the left): fires 5-round burst then enters cooling pause!
        let front = Some(TileMap::tile_to_world(2, 2));
        let mut shots = 0;
        for _ in 0..25 {
            if matches!(
                turret.step(&map, &mut pos, front, None, 0.05),
                Some(Attack::Shoot(_))
            ) {
                shots += 1;
            }
        }
        assert_eq!(shots, 5, "turret must fire a 5-round burst before cooling");
        assert!(
            turret.cooling_timer > 0.5,
            "turret must enter cooling window"
        );
    }

    #[test]
    fn grenadier_lobs_arcing_grenade_and_spotter_calls_flare_once() {
        let map = platform();
        let mut gren = Enemy::new(
            EnemySpawnKind::Grenadier,
            Entity::PLACEHOLDER,
            Entity::PLACEHOLDER,
        );
        let mut pos = TileMap::tile_to_world(3, 2);
        let player = Some(TileMap::tile_to_world(8, 2));
        let threw = (0..25).any(|_| {
            matches!(
                gren.step(&map, &mut pos, player, None, 0.05),
                Some(Attack::ThrowGrenade(v)) if v.y > 100.0
            )
        });
        assert!(threw, "grenadier must lob an upward-arcing grenade");

        let mut spotter = Enemy::new(
            EnemySpawnKind::Spotter,
            Entity::PLACEHOLDER,
            Entity::PLACEHOLDER,
        );
        let mut spos = TileMap::tile_to_world(3, 2);
        let flares = (0..45)
            .filter(|_| {
                spotter.step(&map, &mut spos, player, None, 0.05) == Some(Attack::CallFlare)
            })
            .count();
        assert_eq!(flares, 1, "spotter must call reinforcements at most once");
    }
}
