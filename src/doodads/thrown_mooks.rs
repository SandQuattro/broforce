//! Enemies in the air after a blow, a blast, or a throw.

use bevy::prelude::*;

use super::brutes::batter_mook;
use super::enemy_bullets::ENEMY_BULLET_DAMAGE;
use super::mook_kinds::MookKind;
use super::mooks::{MOOK_GRAVITY, MOOK_MAX_FALL, Mook, MookExtra, MookGun, unit_in_reach};
use super::pulses::disarm_shield;
use super::{DoodadSprites, feet_of, frame_rect};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::footsteps::Walker;
use crate::gore;
use crate::parallax::TILE;
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::undead_bomber::blow_up;
use crate::vfx::{DustKind, HARD_LANDING, LAND_DUST_MIN_FALL, VfxEvent, emit_vfx, puff_dust};

/// `Mook.FallOnFace`: how long he lies, and then the six steps to his feet.
const LYING_TIME: f32 = 1.0;
/// `Mook.fallDeathThreshold`.
pub(super) const DEADLY_FALL_SPEED: f32 = 350.0;

const FALLEN_FRAME_TIME: f32 = 0.045;
const SOMERSAULT_FRAME_TIME: f32 = 0.0225;

/// The time in which a bomber lies on his face before he explodes
/// (`MookSuicide.RunFallen` and `MookSuicideUndead.RunFallen`), and the time up
/// to the groan of an undead one.
const BOMBER_LYING_TIME: f32 = 0.1;
const UNDEAD_LYING_TIME: f32 = 1.75;
const BOMBER_GROAN: f32 = 1.4;

/// An enemy whom the hero has thrown (`Mook.ThrowMook`), up to the moment when
/// he is back on his feet, or an undead bomber in the air. [`update_mooks`]
/// leaves him alone meanwhile.
#[derive(Component)]
pub struct ThrownMook {
    /// `backTumbling`: he spins, after a bounce or a throw high up.
    tumbles: bool,
    /// `tumbling` instead of a somersault: the leap of a bomber.
    rolls: bool,
    /// A common jump, off a motorbike (`ForceJumpOutOfBike`).
    leaps: bool,
    /// `frontSomersaulting`: a bomber out of the portal of a warlock.
    forwards: bool,
    /// Time in which he leaves the next one of his red traces, and their number.
    trace: (f32, u32),
    /// Time since he fell on his face.
    fallen: Option<f32>,
    /// `catchFriendlyBullets`: the bullets of the enemies hit him, too.
    pub(super) catches_bullets: bool,
    /// The force of such a bullet.
    pub(super) shot: Option<Vec2>,
}

impl ThrownMook {
    /// `Mook.ThrowMook`.
    pub fn new(vel: Vec2) -> Self {
        Self {
            tumbles: vel.y > 200.0,
            rolls: false,
            leaps: false,
            forwards: false,
            trace: (0.0, 0),
            fallen: None,
            catches_bullets: true,
            shot: None,
        }
    }

    /// `Mook.BackSomersault` of one whom another enemy knocks over.
    pub fn knocked() -> Self {
        Self {
            tumbles: true,
            catches_bullets: false,
            ..Self::new(Vec2::ZERO)
        }
    }

    /// `MookSuicideUndead.FrontSomersault`.
    pub fn flying_forwards() -> Self {
        Self {
            forwards: true,
            catches_bullets: false,
            ..Self::new(Vec2::ZERO)
        }
    }

    /// `Mook.Tumble`.
    pub fn rolling() -> Self {
        Self {
            rolls: true,
            catches_bullets: false,
            ..Self::new(Vec2::ZERO)
        }
    }

    /// `Mook.ForceJumpOutOfBike`.
    pub fn leaping() -> Self {
        Self {
            leaps: true,
            catches_bullets: false,
            ..Self::new(Vec2::ZERO)
        }
    }

    /// `Mook.FallOnFace`: survives fall damage and lies face-down for 1 s
    /// before standing back up.
    pub fn fallen_on_face() -> Self {
        Self {
            fallen: Some(0.0),
            catches_bullets: false,
            ..Self::new(Vec2::ZERO)
        }
    }

    /// `fallDeathThreshold`.
    fn deadly_speed(&self) -> f32 {
        if self.leaps { 430.0 } else { DEADLY_FALL_SPEED }
    }

    fn cell(&self, kind: MookKind, mook: &Mook) -> (usize, usize) {
        let step = |time: f32| (time / FALLEN_FRAME_TIME) as usize;
        match self.fallen {
            Some(time) if kind == MookKind::UndeadBomber => match step(time) {
                step @ 0..6 => (18 + step, 3),
                _ => (24 + (time / 0.025) as usize % 8, 3),
            },
            Some(time) if time < LYING_TIME => (20 + step(time).min(5), 3),
            Some(time) => (25 + step(time - LYING_TIME).min(6), 3),
            None if self.leaps => kind.jump_cell(mook.vel, mook.frame),
            None if self.rolls => (21 + (mook.frame.max(0) % 10) as usize, 1),
            None if self.tumbles => {
                let (col, count, row) = match kind {
                    MookKind::AlienMelter => (20, 12, 2),
                    MookKind::AlienMosquito | MookKind::LostSoul => (10, 13, 6),
                    _ => (9, 10, 5),
                };
                (col + mook.frame.max(0) as usize % count, row)
            }
            None if self.forwards => (back_flying_cell(mook.vel).0, 11),
            None => back_flying_cell(mook.vel),
        }
    }

    /// `Mook.Land`. False if he goes on at once.
    fn land(&mut self, kind: MookKind, mook: &mut Mook, fall_speed: f32) -> bool {
        let speed = mook.vel.x.abs();
        if self.leaps {
            mook.vel = Vec2::ZERO;
            return false;
        }
        if kind == MookKind::UndeadBomber && fall_speed > 210.0 {
            // `isBouncy`.
            mook.vel = Vec2::new(mook.vel.x * 0.9, 50.0 + fall_speed * 0.3);
            if mook.vel.x.abs() > 90.0 {
                self.tumbles = true;
                mook.vel += Vec2::new(-0.1 * mook.vel.x, 20.0);
            }
        } else if speed > 300.0 && !self.rolls {
            self.tumbles = true;
            mook.vel = Vec2::new(mook.vel.x * 0.3, 160.0 + fall_speed * 0.25);
        } else if !self.rolls && (speed > 200.0 || fall_speed > 270.0 && speed > 50.0) {
            mook.vel = Vec2::new(mook.vel.x * 0.7, 50.0 + fall_speed * 0.25);
            if mook.vel.x.abs() > 90.0 {
                self.tumbles = true;
                mook.vel.x *= if fall_speed < 145.0 { 0.6 } else { 0.8 };
                mook.vel.y += 30.0;
            }
        } else if kind.lands_on_face() {
            self.fallen = Some(0.0);
            if speed > 0.0 && !self.rolls {
                mook.facing = -mook.vel.x.signum();
            }
            mook.vel.x = 0.0;
        } else {
            mook.vel = Vec2::new(mook.vel.x * 0.5, 80.0);
            return false;
        }
        true
    }
}

/// `Mook.SetBackFlyingFrame`: a somersault that follows the path.
pub(crate) fn back_flying_cell(path: Vec2) -> (usize, usize) {
    let turn = path.y.atan2(path.x.abs()) / std::f32::consts::PI + 0.5;
    (12 - (turn * 12.99) as usize, 8)
}

/// Flight of the thrown enemies: they knock down who stands in their way,
/// bounce, fall on their faces, and get up (`Mook.Update` and `Mook.Land`).
#[allow(clippy::too_many_arguments)]
pub fn update_thrown_mooks(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: crate::player::PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    mut thrown_q: Query<(Entity, &mut ThrownMook, &mut Sprite)>,
    mut mooks: Query<(
        Entity,
        &mut Mook,
        &mut MookExtra,
        &mut Transform,
        Has<ThrownMook>,
    )>,
    mut guns: Query<&mut Visibility, With<MookGun>>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let slow = if fb.time_slow.as_deref().is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    for (entity, mut thrown, mut sprite) in &mut thrown_q {
        let Ok((_, mut mook, mut ex, mut tf, _)) = mooks.get_mut(entity) else {
            continue;
        };
        if !mook.alive {
            continue;
        }
        if let Some(force) = thrown.shot.take() {
            let feet = feet_of(&tf, ex.kind.frame_dims().2);
            gore::gush(&mut fb.vfx, ex.kind, feet, feet.y + 8.0, force);
            batter_mook(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                (entity, &mut mook, &mut ex, &tf),
                ENEMY_BULLET_DAMAGE,
                force,
            );
            if !mook.alive {
                continue;
            }
        }
        let offset_y = ex.kind.frame_dims().2;
        let from = feet_of(&tf, offset_y);
        mook.vel.y = (mook.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
        ex.blast_x *= (1.0 - 4.0 * dt).max(0.0);
        let vel = mook.vel + Vec2::new(ex.blast_x, 0.0);
        let (feet, hit_x, hit_y) = move_and_collide(&grid, from, ex.kind.half(), vel * dt);
        tf.translation.x = feet.x;
        tf.translation.y = feet.y + offset_y;
        if feet.y < -TILE * 3.0 {
            mook.alive = false;
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            continue;
        }

        if hit_x {
            mook.vel.x = 0.0;
        }
        if hit_x && vel.x.abs() > 300.0 {
            // `Mook.RunMovement`: he crashes into the wall.
            mook.vel = Vec2::new(-210.0 * vel.x.signum(), 60.0);
            thrown.tumbles = true;
            let center = feet + Vec2::new(0.0, 6.0);
            crate::player::bros::damage_ground_range(&mut grid, &mut fb, center, 20.0, 15);
            let force = mook.vel;
            batter_mook(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                (entity, &mut mook, &mut ex, &tf),
                4,
                force,
            );
        }
        mook.grounded = hit_y && vel.y < 0.0;
        if hit_y {
            mook.vel.y = 0.0;
        }
        let is_undead_bomber = ex.kind == MookKind::UndeadBomber;
        if let Some(time) = &mut thrown.fallen {
            let groans = is_undead_bomber && *time < BOMBER_GROAN;
            *time += dt;
            mook.vel.x = 0.0;
            if groans && *time >= BOMBER_GROAN {
                emit_sfx(&mut fb.sfx, Sfx::BomberDizzy);
            }
            if ex.kind.is_bomber() {
                let lying_time = if is_undead_bomber {
                    UNDEAD_LYING_TIME
                } else {
                    BOMBER_LYING_TIME
                };
                if *time > lying_time {
                    mook.alive = false;
                    commands.entity(entity).try_despawn();
                    commands.entity(mook.gun).try_despawn();
                    // An ordinary one ends with `Gib`.
                    let who = Victim::of(Some(&ex));
                    blow_up(&mut commands, who, feet, !is_undead_bomber);
                    continue;
                }
            } else if *time > LYING_TIME + 6.0 * FALLEN_FRAME_TIME {
                ex.was_grounded = mook.grounded;
                ex.fall_start_y = feet.y;
                commands.entity(entity).remove::<ThrownMook>();
            }
        } else if mook.grounded {
            let bloody = ex.kind == MookKind::Skinless;
            let dust = puff_dust(DustKind::Land, feet, vel.x, vel.x.signum(), bloody);
            if -vel.y > LAND_DUST_MIN_FALL {
                emit_vfx(&mut fb.vfx, dust);
            }
            if -vel.y > HARD_LANDING {
                let landing = VfxEvent::HardLanding {
                    feet,
                    who: Walker::Unit(ex.kind),
                };
                emit_vfx(&mut fb.vfx, landing);
            }
            if is_undead_bomber && ex.mind.has_screamed() {
                // `MookSuicideUndead.Land` after the start of his charge.
                mook.alive = false;
                commands.entity(entity).try_despawn();
                commands.entity(mook.gun).try_despawn();
                blow_up(&mut commands, ex.kind, feet, false);
                continue;
            }
            if vel.y < -thrown.deadly_speed() && ex.kind != MookKind::Skinless {
                // `Mook.FallDamage`. Who survives it bounces no more.
                mook.vel.x = 0.0;
                batter_mook(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    (entity, &mut mook, &mut ex, &tf),
                    5,
                    Vec2::new(0.0, 160.0),
                );
                if !mook.alive {
                    continue;
                }
            }
            let goes_on = !thrown.land(ex.kind, &mut mook, -vel.y);
            if thrown.fallen.is_some() {
                ex.mind.fall_on_face();
            } else if !goes_on {
                ex.mind.bounce();
            } else if !thrown.leaps {
                ex.mind.reassess();
            }
            if goes_on {
                mook.grounded = false;
                ex.was_grounded = false;
                ex.fall_start_y = feet.y;
                commands.entity(entity).remove::<ThrownMook>();
            }
            if thrown.fallen.is_none() && !thrown.leaps {
                emit_sfx(&mut fb.sfx, Sfx::BodyFall);
            }
        } else if mook.vel.x != 0.0 {
            mook.facing = mook.vel.x.signum();
        }

        mook.frame_counter += dt;
        while mook.frame_counter > SOMERSAULT_FRAME_TIME {
            mook.frame_counter -= SOMERSAULT_FRAME_TIME;
            mook.frame += 1;
        }
        let (col, row) = thrown.cell(ex.kind, &mook);
        let cell_w = ex.kind.frame_dims().0;
        sprite.rect = Some(frame_rect(col, row, cell_w));
        sprite.flip_x = mook.facing < 0.0;
        thrown.trace.0 -= dt;
        if thrown.forwards && thrown.fallen.is_none() && thrown.trace.0 < 0.0 {
            // `MookSuicideUndead.CreateFaderTrailInstance`.
            let color = [(0.72, 0.01), (0.51, 0.02)][thrown.trace.1 as usize % 2];
            thrown.trace = (0.02, thrown.trace.1 + 1);
            let sprite = Sprite {
                color: Color::srgba(color.0, color.1, 0.0, 0.5),
                ..sprite.clone()
            };
            let ghost = crate::player::bros::brade::BradeAfterimage {
                timer: 0.3,
                max_time: 0.3,
                alpha: 0.5,
            };
            let z = tf.translation.z - 0.0005;
            commands.spawn((
                ghost,
                sprite,
                Transform::from_xyz(feet.x, feet.y + offset_y, z),
            ));
        }
        if let Ok(mut gun) = guns.get_mut(mook.gun) {
            *gun = Visibility::Hidden;
        }

        // `Map.HitLivingUnits`, or `Map.KnockMooks` for a slower one.
        let vel = mook.vel;
        let (speed, side) = (vel.x.abs(), vel.x.signum());
        let hits = speed > 200.0 || vel.y < -300.0;
        let is_harmless = thrown.fallen.is_some() || thrown.rolls || thrown.leaps;
        if is_harmless || !mook.alive || !hits && speed <= 150.0 {
            continue;
        }
        let point = feet + Vec2::new(-3.0 * side, 2.0);
        let reach = Vec2::new(7.0, if hits { 2.0 } else { 3.0 });
        let force = Vec2::new(vel.x * 0.5, 170.0);
        let mut struck = false;
        for (victim, mut other, mut ex, tf, flies) in &mut mooks {
            let feet = feet_of(&tf, ex.kind.frame_dims().2);
            if flies
                || !(other.alive && other.grounded)
                || !unit_in_reach(point, reach, feet, ex.kind.unit_size())
            {
                continue;
            }
            struck = true;
            if !ex.kind.is_heavy() && ex.kind != MookKind::AlienBrute {
                other.vel = force;
                other.grounded = false;
            }
            if hits {
                batter_mook(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    (victim, &mut other, &mut ex, &tf),
                    if speed > 300.0 { 24 } else { 4 },
                    force,
                );
                break;
            }
            if ex.tumbles() {
                if ex.has_shield {
                    let at = tf.translation.truncate();
                    disarm_shield(&mut other, &mut ex, at, &mut fb.sfx, &mut fb.vfx);
                }
                commands.entity(victim).insert(ThrownMook::knocked());
            }
        }
        if struck && let Ok((_, mut mook, mut ex, tf, _)) = mooks.get_mut(entity) {
            let falls = vel.y < 0.0;
            thrown.tumbles |= hits || falls;
            mook.vel = match (hits, falls) {
                (true, true) => Vec2::new(vel.x * 0.4, 150.0),
                (true, false) => Vec2::new(vel.x * 0.6, vel.y),
                (false, true) => Vec2::new(vel.x * 0.25, 100.0),
                (false, false) => Vec2::new(vel.x * 0.4, vel.y),
            };
            if hits && ex.kind != MookKind::Skinless {
                // `Mook.DamageSelfOnMookCollision`.
                let force = mook.vel;
                batter_mook(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    (entity, &mut mook, &mut ex, &tf),
                    4,
                    force,
                );
            }
        }
    }
}
