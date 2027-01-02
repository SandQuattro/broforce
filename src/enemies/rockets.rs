//! Enemy rockets, seeking missiles, and artillery/bombardment shells
//! ([`EnemyRocket`], [`Seeking`], [`hit_missiles`], [`update_rockets`]).

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::alien_war::Sides;
use crate::audio::{Sfx, emit_sfx};
use crate::bombardment;
use crate::coop::{PlayerSlot, slot_of};
use crate::doodads::{feet_of, nearest};
use crate::parallax::TILE;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, MissileHit, Player, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, StrikeBox, StrikeHits, UnitBlast, emit_missile_hit,
};
use crate::vehicles::Engine;
use crate::vfx::{VfxEvent, emit_vfx};

use super::*;

/// `projectileSize` and `health` of `Rocket Mook Bazooka` and `Rocket Tank Battery`.
pub(crate) const MISSILE_SIZE: f32 = 8.0;
pub(super) const MISSILE_HEALTH: i32 = 4;
/// The original counts from the corner of the first cell, and not from its middle.
pub(super) const MAP_ZERO: Vec2 = Vec2::splat(-TILE * 0.5);

#[derive(Component, Debug, Clone)]
pub struct EnemyRocket {
    pub vel: Vec2,
    pub life: f32,
    pub age: f32,
    pub smoke_tick: f32,
    pub seek: Option<Seeking>,
    /// Without health the missile belongs to the hero, who shot it down: it
    /// explodes after `fuse` or at a wall and does not hurt him.
    pub health: i32,
    pub fuse: f32,
    /// Time left of the red flash of a hit.
    pub hurt: f32,
    /// `ShellBombardment` or `HeavyShell`.
    pub is_shell: bool,
    /// `HeavyShell.dipCounter`: `Some(dip)` for arcing artillery shells, `None` for
    /// straight-line rockets and falling `ShellBombardment`.
    pub artillery_dip: Option<f32>,
}

impl EnemyRocket {
    pub fn new(vel: Vec2, life: f32) -> Self {
        Self {
            vel,
            life,
            age: 0.0,
            smoke_tick: 0.0,
            seek: None,
            health: MISSILE_HEALTH,
            fuse: 0.0,
            hurt: 0.0,
            is_shell: false,
            artillery_dip: None,
        }
    }

    pub fn shell(vel: Vec2) -> Self {
        Self {
            health: 3,
            is_shell: true,
            ..Self::new(vel, 5.0)
        }
    }

    /// `Shell Heavy` (`HeavyShell`): arcing artillery mortar fired by `MookArtilleryTruck`.
    pub fn artillery(vel: Vec2) -> Self {
        Self {
            health: 3,
            is_shell: true,
            artillery_dip: Some(0.0),
            ..Self::new(vel, 6.0)
        }
    }

    /// `RocketSeeking`. `chance` from 0 to 1 is the start of its wobble.
    pub fn seeking(vel: Vec2, chance: f32) -> Self {
        Self {
            seek: Some(Seeking {
                angle: vel.to_angle(),
                target_angle: vel.to_angle(),
                target: None,
                seeks_hero: true,
                look: 0.0,
                turn: 0.0,
                phase: chance * 12.0,
                wobble: 0.0,
            }),
            ..Self::new(vel, 3.0)
        }
    }

    /// The same without a call of `Target`, if its shooter knows of no hero: it turns
    /// to the zero point of the map.
    pub fn unaimed(vel: Vec2, chance: f32) -> Self {
        let mut missile = Self::seeking(vel, chance);
        if let Some(seek) = &mut missile.seek {
            (seek.target, seek.seeks_hero) = (Some(MAP_ZERO), false);
        }
        missile
    }

    pub(crate) fn launch(
        self,
        commands: &mut Commands,
        image: Handle<Image>,
        from: Vec3,
    ) -> Entity {
        let mut sprite = Sprite { image, ..default() };
        let mut tf = Transform::from_translation(from);
        self.pose(&mut sprite, &mut tf);
        commands.spawn((self, sprite, tf)).id()
    }

    /// `Projectile.SetRotation` and `AnimatedTexture`: 4 frames, whose nose points to
    /// the left.
    fn pose(&self, sprite: &mut Sprite, tf: &mut Transform) {
        let (size, step, seconds) = if self.is_shell {
            (Vec2::splat(32.0), 128.0, 0.0334)
        } else {
            (Vec2::new(32.0, 16.0), 32.0, 0.045)
        };
        let frame = (self.age / seconds) as i32 % 4;
        let corner = Vec2::new(frame as f32 * step, 0.0);
        sprite.rect = Some(Rect::from_corners(corner, corner + size));
        sprite.flip_x = self.vel.x > 0.0;
        let nose = if sprite.flip_x { self.vel } else { -self.vel };
        tf.rotation = Quat::from_rotation_z(nose.to_angle());
    }
}

/// The steering of `RocketSeeking`.
#[derive(Debug, Clone)]
pub struct Seeking {
    angle: f32,
    target_angle: f32,
    target: Option<Vec2>,
    /// `targettingPlayerNum`.
    seeks_hero: bool,
    /// Time since the last look at the hero (`seekCounter`).
    look: f32,
    /// `seekSpeedCurrent`.
    turn: f32,
    phase: f32,
    wobble: f32,
}

impl Seeking {
    /// `RunSeeking`. Without a hero in sight it keeps to the last place.
    pub fn look(&mut self, dt: f32, at: Vec2, hero: Option<Vec2>) {
        self.look += dt;
        if self.look > 0.2 {
            self.look -= 0.25;
            self.target = hero.filter(|_| self.seeks_hero).or(self.target);
            if let Some(target) = self.target {
                self.target_angle = (target - at).to_angle();
            }
        }
    }

    /// `ReverseProjectile`: from now on it seeks a place on the other side.
    pub fn turn_away(&mut self, at: Vec2) {
        let ahead = Vec2::from_angle(self.angle);
        let way = self.target.map_or(ahead, |target| target - at);
        self.target = Some(at - way.normalize_or(ahead) * 3e4);
    }

    /// The new direction.
    pub fn turn(&mut self, dt: f32) -> Vec2 {
        self.phase += 4.0 * dt;
        self.wobble = (self.wobble + 0.6 * dt).min(1.0);
        if self.target_angle > self.angle + PI {
            self.angle += TAU;
        } else if self.target_angle < self.angle - PI {
            self.angle -= TAU;
        }
        self.turn += (1.2 - self.turn) * dt;
        self.angle += (self.target_angle - self.angle) * self.turn * dt;
        Vec2::from_angle(self.angle + self.phase.sin() * 0.7 * self.wobble)
    }
}

/// `Map.HitProjectiles`: the bullets of the hero and his [`MissileHit`]s damage
/// the missiles of the enemies. No other shot of theirs can be damaged.
pub fn hit_missiles(
    clock: BossClock,
    mut hits: MessageReader<MissileHit>,
    mut bullets: Query<(&mut Bullet, &Transform), Without<StrikeBox>>,
    mut rockets: Query<(&mut EnemyRocket, &Transform)>,
    mut strikes: Option<ResMut<StrikeHits>>,
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    let mut damage_missiles = |hit: MissileHit| {
        let mut any = false;
        for (mut rk, tf) in &mut rockets {
            let gap = (tf.translation.truncate() - hit.pos).abs() - hit.reach;
            if rk.health <= 0 || gap.max_element() >= MISSILE_SIZE {
                continue;
            }
            any = true;
            rk.hurt = 0.0334;
            rk.health -= hit.damage;
            rk.fuse = if hit.damage > 100 { 0.0 } else { hit.delay };
        }
        any
    };
    for (mut bullet, tf) in &mut bullets {
        let Some(spent) = spent_on_missile(bullet.def.class) else {
            continue;
        };
        let hit = MissileHit {
            pos: tf.translation.truncate(),
            reach: Vec2::splat(bullet.def.size),
            damage: bullet.def.damage.max(1),
            delay: 0.1,
        };
        if bullet.life > 0.0 && damage_missiles(hit) && spent {
            // `update_bullets` ends it with its own effects.
            bullet.life = 0.0;
        }
    }
    for &hit in hits.read() {
        damage_missiles(hit);
    }
    if let Some(sh) = strikes.as_deref_mut() {
        sh.missiles.clear();
        let alive = rockets.iter().filter(|(rk, _)| rk.health > 0);
        sh.missiles
            .extend(alive.map(|(_, tf)| tf.translation.truncate()));
    }
}

/// `Projectile.HitProjectiles`: whether a shot ends at the missile that it hits.
/// `None` for the strikes that are bullets only here.
fn spent_on_missile(class: &str) -> Option<bool> {
    match class {
        "Boomerang"
        | "BulletGuidedRobrocop"
        | "BulletShockWave"
        | "BulletSnakeBroskin"
        | "Chakram"
        | "DemolitionBroBomb"
        | "GrenadeStickyPrimary"
        | "PredabroSpear"
        | "SachelPack"
        | "SachelPackTurkey" => Some(false),
        "BrocheteMachete"
        | "BroxmasSpecialKnife"
        | "BulletBroHard"
        | "BulletDesperabro"
        | "BulletPredabroShoulderCannon"
        | "BulletRambro"
        | "BulletSeeking"
        | "BulletTimeBro"
        | "DrunkRocket"
        | "FireBall"
        | "FlameBullet"
        | "FlameShotgunProjectile"
        | "HeavyShell"
        | "NoisyCricket"
        | "PlasmaBullet"
        | "Projectile"
        | "RemoteRocket"
        | "Rocket"
        | "RocketBombardment"
        | "RocketMassive"
        | "RocketSeeking"
        | "RocketTankbro"
        | "ThrowingKnife" => Some(true),
        _ => None,
    }
}

/// Updates flying `EnemyRocket`s.
#[allow(clippy::type_complexity)]
pub fn update_rockets(
    mut commands: Commands,
    time: Res<Time>,
    clock: BossClock,
    mut io: BossIo,
    sides: Option<Res<Sides>>,
    player_q: Query<
        (
            Option<&PlayerSlot>,
            &Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        (With<Player>, Without<EnemyRocket>),
    >,
    mut rockets: Query<
        (
            Entity,
            &mut EnemyRocket,
            &mut Transform,
            &mut Sprite,
            Option<&mut Engine>,
        ),
        Without<Player>,
    >,
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    let heroes: Vec<(PlayerSlot, Vec2)> = player_q
        .iter()
        .filter(|(_, _, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
        })
        .map(|(slot, tf, ..)| (slot_of(slot), feet_of(tf, SPRITE_OFFSET_Y)))
        .collect();
    let hides = |slot: PlayerSlot| clock.buffs.is(slot, |b| b.hides_player());
    let world_size = io.grid.world_size();
    for (re, mut rk, mut tf, mut sp, voice) in &mut rockets {
        let shot_down = rk.health <= 0;
        if shot_down {
            rk.fuse -= dt;
        }
        rk.life -= dt;
        rk.age += dt;
        rk.smoke_tick -= dt;
        rk.hurt -= dt;
        sp.color = if rk.hurt > 0.0 {
            Color::srgb(1.0, 0.0, 0.0)
        } else {
            Color::WHITE
        };
        let next = tf.translation.truncate() + rk.vel * dt;
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        if let Some(dip) = rk.artillery_dip {
            let dip = dip + dt;
            rk.artillery_dip = Some(dip);
            if dip < 0.1 {
                if rk.smoke_tick <= 0.0 {
                    rk.smoke_tick = 0.0334;
                    emit_vfx(&mut io.vfx, VfxEvent::RocketSmoke { pos: next });
                }
            } else if dip < 0.35 {
                if rk.smoke_tick <= 0.0 {
                    rk.smoke_tick = 0.0334;
                    emit_vfx(&mut io.vfx, VfxEvent::RocketSmoke { pos: next });
                }
                let k = (dip - 0.1) / 0.25;
                rk.vel *= 1.0 - dt * 1.5 * k;
            } else {
                let k = (1.0 - (dip - 0.35) / 0.4).clamp(0.0, 1.0);
                rk.vel *= 1.0 - dt * 1.5 * k;
                rk.vel.y -= 600.0 * dt * (1.0 - k);
            }
        }
        let speed = rk.vel.length();
        if let Some(seek) = &mut rk.seek {
            let seen = heroes.iter().filter(|(slot, _)| !hides(*slot));
            seek.look(dt, next, nearest(seen.map(|(_, feet)| *feet), next));
            rk.vel = seek.turn(dt) * speed;
        }
        rk.pose(&mut sp, &mut tf);
        if let Some(mut voice) = voice {
            voice.pitch = bombardment::pitch(rk.age);
        }
        if rk.smoke_tick <= 0.0 && !rk.is_shell {
            rk.smoke_tick = 0.0334;
            let tail = next - Vec2::new(rk.vel.x.signum() * 8.0, 0.0);
            emit_vfx(&mut io.vfx, VfxEvent::RocketSmoke { pos: tail });
        }
        let tx = ((next.x + TILE * 0.5) / TILE).floor() as i32;
        let ty = ((next.y + TILE * 0.5) / TILE).floor() as i32;
        let reach = Vec2::new(MISSILE_SIZE, MISSILE_SIZE * 0.5);
        let hits_alien = || {
            let aliens = sides.as_deref().map_or(&[][..], |sides| &sides.aliens);
            aliens.iter().any(|alien| alien.is_in_reach(next, reach))
        };
        let hits_hero = || heroes.iter().any(|(_, feet)| feet.distance(next) <= 13.0);
        let hits_unit = !shot_down && (hits_hero() || hits_alien());
        let out = next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y;
        let timed_out = rk.life <= 0.0 || shot_down && rk.fuse <= 0.0;
        if rk.is_shell {
            // It comes from far above the level, or arcs from a `MookArtilleryTruck`.
            let ground = bombardment::ground_ahead(&io.grid, next, rk.vel, dt);
            if timed_out || hits_unit || ground.is_some() {
                commands.entity(re).try_despawn();
                let at = ground.unwrap_or(next);
                if rk.artillery_dip.is_some() {
                    // `HeavyShell.MakeEffects`: `range = 36`, `damage = 10`, force `(350, 300)`.
                    io.booms.write(Explosion {
                        pos: at,
                        radius: 36.0,
                        damage: 10,
                        units: UnitBlast::new(36.0, 36.0, 350.0, 300.0),
                        ..default()
                    });
                    if !shot_down {
                        io.enemy_booms.write(EnemyExplosion {
                            pos: at,
                            radius: 36.0,
                            damage: 10,
                        });
                    }
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::Explosion {
                            pos: at,
                            radius: 36.0,
                        },
                    );
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                } else {
                    let (booms, enemy_booms) = (&mut io.booms, &mut io.enemy_booms);
                    bombardment::burst(&mut commands, booms, enemy_booms, &mut io.vfx, at);
                }
            }
            continue;
        }
        if timed_out || out || io.grid.is_solid(tx, ty) || hits_unit {
            commands.entity(re).try_despawn();
            io.booms.write(Explosion {
                pos: next,
                radius: 30.0,
                damage: 25,
                units: UnitBlast::new(45.0, 30.0, 400.0, 300.0),
                ..default()
            });
            if shot_down {
                emit_missile_hit(&mut io.missile_hits, next, Vec2::splat(30.0), 25, 0.25);
            } else {
                io.enemy_booms.write(EnemyExplosion {
                    pos: next,
                    radius: 30.0,
                    damage: 25,
                });
            }
            emit_sfx(&mut io.sfx, Sfx::Explosion);
        }
    }
}
