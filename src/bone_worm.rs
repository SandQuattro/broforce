//! The bone worm of Hell (`HellBoneWormMiniboss`): it breaks out of the ground
//! and bars the way, spits lost souls, sprays fire, and bites.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookCorpse, MookExtra, MookKind, Z_ENEMY_BULLET, feet_of,
    frame_rect, spawn_mook_with_vel, unit_in_reach,
};
use crate::flame_worm::{
    CRUSH_DAMAGE, FRAME, PIECES, WormPart, Z_WORM, dig, enemy_step, strike_all, strike_hero,
};
use crate::hanging::{cell_of, chance};
use crate::lost_soul::LostSoul;
use crate::parallax::ParallaxCamera;
use crate::player::bros::damage_single_cell;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Grenade, Player, PlayerFeedback, SPRITE_OFFSET_Y, StrikeBox,
    TERRAIN_HALF, end_shot,
};
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};

const HEALTH: i32 = 125;
/// `Y` of the start, `heightAboveGround`, and `riseSpeed`.
const DEPTH: f32 = -64.0;
const HEIGHT: f32 = 96.0;
const RISE_SPEED: f32 = 170.0;
/// `delay`, `activationOffset`, and `activationScreenOffset`.
const DELAY: f32 = 0.2;
const SIGHT_DEPTH: f32 = 32.0;
const SIGHT_MARGIN: Vec2 = Vec2::splat(32.0);
/// `damageGroundAheadDistance` and `damageGroundRadius` x 0.5.
const AHEAD: f32 = 32.0;
const CRUSH_REACH: f32 = 16.0;
/// `SortOfFollow.Shake` of 0.4 every 0.1 s, as in `update_brute_charges`.
const SHAKE_TIME: f32 = 0.1;
const SHAKE: f32 = 0.57;

/// `wormPlateDistance` and `neckBallsCount`.
const GAP: f32 = 10.0;
const NECK: usize = 8;
/// Half the box of a piece: along the neck and across it.
const PIECE_HALF: Vec2 = Vec2::new(13.0, 18.0);
/// The boxes of the head and of the jaw: the middle and the half.
const HEAD_BOXES: [(Vec2, Vec2); 2] = [
    (Vec2::new(8.0, -4.0), Vec2::new(12.0, 18.0)),
    (Vec2::new(32.0, 0.0), Vec2::new(12.0, 22.0)),
];
/// `SpriteSM.offset` of the head.
const HEAD_OFFSET: Vec2 = Vec2::new(20.0, 5.0);
/// `headFirePointOffset`, `chinKillTransform`, `GrenadeSwallowTrigger`, and the
/// place where it lets a grenade go.
const MUZZLE: Vec2 = Vec2::new(39.0, 15.0);
const CHIN: Vec2 = Vec2::new(15.5, 15.6);
const THROAT: Vec2 = Vec2::new(41.8, 13.8);
const GULLET: Vec2 = Vec2::new(25.8, -2.2);
const SWALLOW_REACH: f32 = 15.0;

/// `minRotationSpeed` and `maxRotationSpeed`, degrees per second.
const SLOW_TURN: f32 = 80.0;
const FAST_TURN: f32 = 120.0;
/// `firingAngleOffset`, `targetAngleAdjustPerUnitDistanceSqrt`, and
/// `targetAngleAdjustPerUnitXSqrt`.
const AIM_OFFSET: f32 = -8.0;
const AIM_BY_DISTANCE: f32 = -0.4;
const AIM_BY_X: f32 = -0.9;

const FIRST_DELAY: f32 = 3.0;
const FIRE_RATE: f32 = 2.1;
const RANGE: f32 = 400.0;
/// He is under the head there.
const NEAR: f32 = 128.0;
const SOUL_SPEED: f32 = 100.0;
const SOUL_FLIGHT: f32 = 0.5;

/// `vomitDuration`, `vomitRate`, and `vomitFireSpeed`.
pub const VOMIT_TIME: f32 = 1.5;
const VOMIT_RATE: f32 = 0.0333;
const FIRE_SPEED: f32 = 130.0;
/// `vomitStartAngle`, `vomitBackwardsStartAngle`, and `vomitAngleSpeed`.
const VOMIT_ANGLE: f32 = 170.0;
const BACK_VOMIT_ANGLE: f32 = -30.0;
const VOMIT_TURN: f32 = 70.0;
const FLAME_DAMAGE: i32 = 8;
const CHIN_REACH: f32 = 32.0;
const NECK_REACH: Vec2 = Vec2::new(30.0, 12.0);

const BITE_DAMAGE: i32 = 30;
const BITE_FORCE: f32 = 150.0;
const BITE_AT: f32 = 30.0;

/// `headDamageUntilStun`.
const STUN_DAMAGE: i32 = 35;
/// `deathDropDelay`, `yI`, and its loss.
const HANG_TIME: f32 = 1.7;
const DEATH_JUMP: f32 = 90.0;
const GRAVITY: f32 = 700.0;
/// `neckRuptureCount`.
const RUPTURES: usize = 12;
/// `MookKind` with red blood.
const FLESH: MookKind = MookKind::Undead;

/// The animations of the head.
#[derive(Clone, Copy, PartialEq)]
enum Clip {
    Rest,
    Spit,
    /// Its last three frames repeat.
    Spray,
    Bite,
    Swallow,
    Dead,
}

impl Clip {
    /// The row, the first column, the count of the frames, and the times of the
    /// first ones.
    fn frames(self) -> (usize, usize, usize, &'static [f32]) {
        match self {
            Self::Rest => (1, 0, 1, &[]),
            Self::Spit => (0, 0, 10, &[0.4, 0.045, 0.045]),
            Self::Spray => (0, 0, 8, &[0.4, 0.045, 0.045]),
            Self::Bite => (3, 0, 11, &[0.045; 3]),
            Self::Swallow => (2, 0, 4, &[0.045; 4]),
            Self::Dead => (1, 10, 2, &[0.045; 2]),
        }
    }
}

/// `vomittingSetup` and `vomitting`.
enum Fire {
    Aims,
    /// The time left, and that up to the next fireball.
    Sprays(f32, f32),
}

/// A grenade or a satchel in the throat.
struct Meal {
    class: &'static str,
    damage: i32,
    range: f32,
    life: f32,
}

/// What a blow at the worm does.
struct Blow {
    at: Vec2,
    damage: i32,
    force: Vec2,
    is_head: bool,
}

#[derive(Component)]
pub struct BoneWorm {
    hp: i32,
    x: f32,
    /// `Y` of the ninth ball + 80, and `highestPoint`.
    y: f32,
    top: f32,
    delay: f32,
    is_awake: bool,
    dig: f32,
    shake: f32,
    /// `wiggleCounter`: below zero it is stunned.
    mood: f32,
    /// `sinCurrentWiggleAngle`, `sinCurrentWiggleSpeed`, and `sinCounter`.
    sway: f32,
    sway_speed: f32,
    phase: f32,
    /// `currentAngle` in degrees from the way up to the left, `rotationSpeed`,
    /// and `maxRotationSpeed`.
    angle: f32,
    turn: f32,
    max_turn: f32,
    /// `fireDelay` and `firingCounter`.
    fire_delay: f32,
    pause: f32,
    clip: Clip,
    clip_time: f32,
    /// `waitingForAnimationToFire`, `fireProjectileCount`,
    /// `waitingForAnimationToBite`, and `biteCooldown`.
    spits: bool,
    souls: u32,
    bites: bool,
    bite_delay: f32,
    fire: Option<Fire>,
    is_backwards: bool,
    /// `throatBulgeCounter`, `throatBulgeMoving`, and `throatBurning`.
    bulge: f32,
    swells: bool,
    burns: bool,
    flame: f32,
    /// The heat of the pieces, and how long they still burn.
    heat: [(f32, f32); PIECES + 1],
    stun_damage: i32,
    pain: f32,
    /// `spewSlimeTime` and `spewSlimeCounter`.
    gore: f32,
    gush: f32,
    meal: Option<Meal>,
    /// `deathDelay`, `deathCounter`, and `deathBallCount`.
    death_delay: f32,
    rot: f32,
    ruptured: usize,
    hang: f32,
    fall: f32,
    is_headless: bool,
    /// The head, and the pieces behind it.
    parts: Vec<Entity>,
}

fn ease(from: f32, to: f32, step: f32) -> f32 {
    from + (to - from) * step.min(1.0)
}

/// A place of the head, `at` its joint and turned by `angle`.
fn local((at, angle): (Vec2, f32), offset: Vec2) -> Vec2 {
    at + Vec2::from_angle(angle).rotate(offset)
}

impl BoneWorm {
    fn new(ground: Vec2) -> Self {
        Self {
            hp: HEALTH,
            x: ground.x,
            y: DEPTH,
            top: ground.y + HEIGHT,
            delay: DELAY,
            is_awake: false,
            dig: 0.0,
            shake: 0.0,
            mood: 0.0,
            sway: 4.0,
            sway_speed: 12.0,
            phase: TAU,
            angle: 0.0,
            turn: 1.0,
            max_turn: FAST_TURN,
            fire_delay: FIRST_DELAY,
            pause: 0.0,
            clip: Clip::Rest,
            clip_time: 0.0,
            spits: false,
            souls: 0,
            bites: false,
            bite_delay: 0.0,
            fire: None,
            is_backwards: false,
            bulge: 0.0,
            swells: false,
            burns: false,
            flame: 0.0,
            heat: [(0.0, 0.0); PIECES + 1],
            stun_damage: 0,
            pain: 0.0,
            gore: 0.0,
            gush: 0.0,
            meal: None,
            death_delay: 0.66,
            rot: 0.0,
            ruptured: 0,
            hang: HANG_TIME,
            fall: DEATH_JUMP,
            is_headless: false,
            parts: vec![],
        }
    }

    /// The places of the head and of the pieces behind it, and their angles.
    pub fn pose(&self) -> [(Vec2, f32); PIECES + 1] {
        let mut pose = [(Vec2::ZERO, FRAC_PI_2); PIECES + 1];
        for (ball, place) in pose[1..].iter_mut().enumerate() {
            place.0 = Vec2::new(self.x, self.y - GAP * ball as f32);
        }
        if self.y >= self.top - 64.0 || self.hp <= 0 {
            // `SetNeckRotations`.
            let bend = |ball: usize| {
                let sway = (self.phase + ball as f32).sin() * self.sway;
                ((self.angle + sway) / NECK as f32).to_radians()
            };
            let (mut at, mut angle) = pose[NECK + 1];
            for ball in (1..=NECK).rev() {
                at += Vec2::from_angle(angle) * GAP;
                angle += bend(ball);
                pose[ball] = (at, angle);
            }
            pose[0] = (at, angle + bend(0));
        } else {
            pose[0].0 = pose[1].0;
        }
        pose
    }

    #[cfg(test)]
    pub fn hp(&self) -> i32 {
        self.hp
    }

    #[cfg(test)]
    pub fn is_stunned(&self) -> bool {
        self.mood < 0.0
    }

    #[cfg(test)]
    pub fn throat(&self) -> Vec2 {
        local(self.pose()[0], THROAT)
    }

    fn play(&mut self, clip: Clip) {
        (self.clip, self.clip_time) = (clip, 0.0);
    }

    /// The frame that plays. `None` when the animation is over.
    fn frame(&self) -> Option<usize> {
        let (_, _, count, times) = self.clip.frames();
        let mut time = self.clip_time;
        for (frame, step) in times.iter().enumerate() {
            if time < *step {
                return Some(frame);
            }
            time -= step;
        }
        let frame = times.len().saturating_add((time / FRAME) as usize);
        match self.clip {
            Clip::Spray => Some(if frame < 6 { frame } else { 6 + frame % 3 }),
            _ => Some(frame).filter(|&frame| frame < count),
        }
    }

    fn cell(&self) -> (usize, usize) {
        let (row, first, count, _) = self.clip.frames();
        let last = count - 1;
        (
            first + self.frame().map_or(last, |frame| frame.min(last)),
            row,
        )
    }

    /// `RunWiggleValues`.
    fn wiggle(&mut self, dt: f32) {
        self.mood += dt;
        if self.hp < HEALTH {
            self.turn = ease(self.turn, self.max_turn * 1.5, 5.0 * dt);
        } else if self.mood >= 1.25 {
            self.turn = ease(self.turn, SLOW_TURN, 3.0 * dt);
        } else if self.mood >= 0.5 {
            self.turn = ease(self.turn, self.max_turn, 2.0 * dt);
        }
        let (sway, speed, step) = if self.mood < 1.0 {
            (70.0, 7.0, 4.0 * dt)
        } else {
            (25.0, 2.0, 2.0 * dt)
        };
        self.sway = ease(self.sway, sway, step);
        self.sway_speed = ease(self.sway_speed, speed, step);
        self.phase += self.sway_speed * dt;
    }

    /// `AdjustTargetAngleBasedOnWiggle` of a stunned or a dead one.
    fn droop(&self) -> f32 {
        self.phase.sin() * self.sway * 0.33
    }

    /// `SetCurrentAngle`.
    fn turn_to(&mut self, goal: f32, dt: f32) {
        let side = if self.is_backwards { -1.0 } else { 1.0 };
        match self.fire {
            Some(Fire::Aims) => {
                let end = if self.is_backwards {
                    BACK_VOMIT_ANGLE
                } else {
                    VOMIT_ANGLE
                };
                if (end - self.angle) * side > 0.0 {
                    self.angle += side * SLOW_TURN * dt;
                } else {
                    // `StartVomiting`.
                    self.spits = false;
                    self.play(Clip::Spray);
                    self.fire = Some(Fire::Sprays(VOMIT_TIME, VOMIT_RATE));
                    self.mood = -1.0;
                }
            }
            Some(Fire::Sprays(..)) => {
                self.max_turn = -VOMIT_TURN;
                self.angle -= side * VOMIT_TURN * dt;
            }
            None => {
                let side = (goal - self.angle).signum();
                self.angle += side * self.turn * dt;
                if (goal - self.angle) * side <= 0.0 {
                    self.angle = goal;
                }
            }
        }
    }

    /// `RunWormActivated`: turns to the hero, and attacks him.
    fn hunt(&mut self, head: Vec2, hero: Vec2, dt: f32) {
        let from_neck = hero - Vec2::new(self.x, self.top - 24.0);
        let mut way = hero - head;
        if way.x.signum() != from_neck.x.signum() {
            way.x = from_neck.x;
        }
        let mut goal = (-way.x).atan2(way.y).to_degrees() + AIM_OFFSET;
        if goal < -180.0 {
            goal += 360.0;
        }
        // `AdjustTargetAngleBasedOnFiringDirection`.
        let rise = AIM_BY_DISTANCE * way.length().sqrt() + AIM_BY_X * way.x.abs().sqrt();
        let share = (from_neck.x.abs() / 64.0).min(1.0);
        goal -= rise * way.x.signum() * share * share;
        self.turn_to(goal, dt);

        // `RunReadyToAttackLogic`.
        if self.fire_delay >= 0.0 || self.fire.is_some() || self.meal.is_some() {
            return;
        }
        self.pause -= dt;
        if self.pause > 0.0 {
            return;
        }
        if from_neck.x.abs() < NEAR && way.y < 0.0 {
            self.fire = Some(Fire::Aims);
            self.is_backwards = from_neck.x >= 0.0;
            if !self.is_backwards {
                self.spits = false;
                self.play(Clip::Spit);
                self.burns = true;
            }
        } else if (goal - self.angle).abs() < 5.0 && way.length() < RANGE {
            self.pause += FIRE_RATE;
            self.swells = true;
            self.bulge = 0.0;
        } else {
            self.pause += 0.2;
        }
    }

    /// `RunThroatBulge` and `RunVomittingThroatBulge`.
    fn swallow_air(&mut self, dt: f32) {
        if self.swells {
            let was_below = self.bulge < 0.8;
            self.bulge += dt;
            if was_below && self.bulge >= 0.8 {
                self.play(Clip::Spit);
                self.spits = true;
            }
            self.swells = self.bulge < 1.1;
        }
        if self.burns && self.fire.is_some() {
            self.bulge += dt;
            if self.bulge >= 1.0 {
                self.burns = matches!(self.fire, Some(Fire::Aims));
                self.bulge = if self.burns { -0.2 } else { 0.0 };
            }
        }
    }

    /// `ThroatBulgeWormBalls`: how far a piece swells, up to 1.
    fn swelling(&self, part: usize) -> f32 {
        let place = (PIECES - part) as f32 / PIECES as f32;
        let is_empty = part == 0 || !self.swells && !self.burns;
        (1.0 - (self.bulge - place).abs() * 13.0).max(0.0) * if is_empty { 0.0 } else { 1.0 }
    }

    /// The first box that `at` is in: true for the head.
    fn touch(&self, pose: &[(Vec2, f32)], at: Vec2, reach: f32) -> Option<bool> {
        let is_in = |(joint, angle): (Vec2, f32), middle: Vec2, half: Vec2| {
            let way = Vec2::from_angle(-angle).rotate(at - joint);
            (way - middle).abs().cmple(half + reach).all()
        };
        let is_head = HEAD_BOXES.iter().any(|b| is_in(pose[0], b.0, b.1));
        if is_head && !self.is_headless {
            return Some(true);
        }
        let mut pieces = pose[1..].iter();
        pieces
            .any(|&piece| is_in(piece, Vec2::ZERO, PIECE_HALF))
            .then_some(false)
    }

    /// `StunSandworm`.
    fn stun(&mut self, fb: &mut PlayerFeedback, seconds: f32) {
        self.mood = -seconds - 0.5;
        self.gore = seconds * 0.5 + 0.05;
        self.fire_delay = seconds;
        emit_sfx(&mut fb.sfx, Sfx::WormPanic);
    }

    /// `Damage` and `Death`.
    fn take(&mut self, fb: &mut PlayerFeedback, blow: Blow) {
        if self.hp <= 0 {
            return;
        }
        self.hp = (self.hp - blow.damage).max(0);
        self.pain = FRAME;
        if blow.is_head {
            self.stun_damage += blow.damage;
            if self.stun_damage >= STUN_DAMAGE {
                self.stun_damage = 0;
                self.stun(fb, 0.5);
            }
        }
        let vel = blow.force * -0.2;
        let count = (5 + blow.damage / 2).min(60) as u8;
        bleed(fb, blow.at, count, 80.0, vel);
        let gush = VfxEvent::BloodGush {
            kind: FLESH,
            pos: blow.at,
            vel,
        };
        emit_vfx(&mut fb.vfx, gush);
        if self.hp == 0 {
            self.mood = -200.0;
            self.gore = 30.0;
            self.fire = None;
            (self.spits, self.bites) = (false, false);
            (self.swells, self.burns) = (false, false);
            emit_sfx(&mut fb.sfx, Sfx::WormDeath);
        }
    }

    /// `GibHolder.ExplodeFromPoint`.
    fn lose_head(&self, fb: &mut PlayerFeedback) {
        let (pos, angle) = self.pose()[0];
        emit_vfx(&mut fb.vfx, VfxEvent::WormHead { pos, angle });
    }
}

/// `CreateSlimeParticles` and `CreateBloodParticles` in red.
fn bleed(fb: &mut PlayerFeedback, pos: Vec2, count: u8, force: f32, vel: Vec2) {
    let blood = VfxEvent::Blood {
        kind: FLESH,
        pos,
        count,
        force,
        vel,
    };
    emit_vfx(&mut fb.vfx, blood);
}

/// The worm waits under the `ground`.
pub fn bury_bone_worm(commands: &mut Commands, sprites: &DoodadSprites, ground: Vec2) {
    let mut worm = BoneWorm::new(ground);
    let root = commands.spawn((Transform::default(), Visibility::default()));
    let root = root.id();
    for (part, &(at, angle)) in worm.pose().iter().enumerate() {
        // `SetupSpriteOffsets`: the balls lie behind all the shells.
        let is_ball = part % 2 == 1;
        let depth = match part {
            0 => 0.0,
            _ => 0.1 + 0.01 * part as f32 + if is_ball { 0.4 } else { 0.0 },
        };
        let (left, top) = match part {
            1..=4 => (
                48.0 * (2 - part % 2) as f32 + 48.0,
                64.0 * ((part - 1) / 2) as f32,
            ),
            31 | 32 => (48.0 * (1 - part % 2) as f32, 0.0),
            PIECES => (0.0, 112.0),
            _ => (48.0 * (1 - part % 2) as f32, 64.0),
        };
        let (image, rect) = match part {
            0 => (&sprites.bone_worm_head, frame_rect(0, 1, 64.0)),
            _ => {
                let rect = Rect::new(left, top, left + 48.0, top + 48.0);
                (&sprites.bone_worm[0], rect)
            }
        };
        let sprite = Sprite {
            image: image.clone(),
            rect: Some(rect),
            flip_y: true,
            ..default()
        };
        let tf = Transform::from_translation(at.extend(Z_WORM - depth))
            .with_rotation(Quat::from_rotation_z(angle));
        let id = commands.spawn((WormPart, sprite, tf, ChildOf(root)));
        worm.parts.push(id.id());
    }
    commands.entity(root).insert(worm);
}

/// `HellBoneWormMiniboss.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn raise_bone_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut worms: Query<(Entity, &mut BoneWorm)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut bodies: Query<(&mut MookCorpse, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let sprites = sprites.as_deref();
    let hero = hero.feet();
    // The middle of the hero.
    let prey = hero.map(|feet| feet + Vec2::new(0.0, 9.5));
    for (entity, mut worm) in &mut worms {
        if !worm.is_awake {
            let place = Vec2::new(worm.x, worm.top - HEIGHT - SIGHT_DEPTH);
            let is_in_sight = cameras.single().ok().is_none_or(|camera| {
                let away = (place - camera.translation.truncate()).abs();
                away.cmple(view_half(camera) + SIGHT_MARGIN).all()
            });
            if is_in_sight {
                worm.delay -= dt;
            }
            if worm.delay > 0.0 {
                continue;
            }
            worm.is_awake = true;
            emit_sfx(&mut fb.sfx, Sfx::WormRise);
            emit_sfx(&mut fb.sfx, Sfx::WormGreet);
        }
        worm.clip_time += dt;
        worm.pain -= dt;
        worm.fire_delay -= dt;
        worm.bite_delay -= dt;
        let mouth = worm.pose()[0];
        let ahead = Vec2::from_angle(mouth.1);

        if worm.y < worm.top && worm.hp > 0 {
            worm.y = (worm.y + RISE_SPEED * dt).min(worm.top);
            if worm.y == worm.top {
                // `AnimatedTextureUltra.Stop`.
                worm.clip_time = f32::INFINITY;
            }
            if worm.y >= worm.top - 64.0 {
                worm.phase += worm.sway_speed * dt;
                worm.turn_to(0.0, dt);
            }
            worm.dig += dt;
            if worm.dig > FRAME {
                worm.dig -= FRAME;
                let at = worm.pose()[0].0 + ahead * AHEAD;
                dig(&mut commands, &mut grid, &mut fb, at);
                strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites,
                    &mut mooks,
                    hero,
                    (CRUSH_DAMAGE, Vec2::new(0.0, 100.0)),
                    |kind, feet| {
                        let reach = Vec2::splat(CRUSH_REACH);
                        unit_in_reach(at, reach, feet, kind.unit_size())
                    },
                );
            }
            worm.shake += dt;
            if worm.shake > SHAKE_TIME {
                worm.shake -= SHAKE_TIME;
                if let Some(shake) = fb.shake.as_deref_mut() {
                    shake.trauma = shake.trauma.max(SHAKE);
                }
            }
            continue;
        }

        worm.wiggle(dt);
        // `RunSpewingSlime`.
        if worm.gore > 0.0 && !worm.is_headless {
            worm.gore -= dt;
            worm.gush += dt;
            if worm.gush >= 0.045 {
                let (rate, from, force) = match worm.hp {
                    0 => (0.03, 8.0, 50.0),
                    _ => (0.045, 16.0, 90.0),
                };
                worm.gush -= rate;
                let at = mouth.0 + ahead * from;
                bleed(&mut fb, at, 12, force, ahead * 210.0);
            }
        }

        if worm.hp <= 0 {
            if worm.death_delay > 0.0 {
                worm.death_delay -= dt;
                if worm.death_delay <= 0.0 {
                    worm.play(Clip::Dead);
                    worm.lose_head(&mut fb);
                }
            } else {
                worm.rot += dt;
                if worm.rot > 0.1 {
                    worm.rot -= 0.066 - chance(time.elapsed_secs()) * 0.045;
                    if worm.ruptured < RUPTURES {
                        worm.ruptured += 1;
                        let at = worm.pose()[worm.ruptured].0;
                        emit_sfx(&mut fb.sfx, Sfx::WormCrack);
                        bleed(&mut fb, at, 24, 120.0, Vec2::ZERO);
                    }
                }
            }
            if worm.hang < 1.0 {
                // It goes limp.
                worm.sway = ease(worm.sway, worm.sway * worm.hang, 16.0 * dt).max(0.0);
            }
            worm.max_turn = ease(worm.max_turn, FAST_TURN * 2.0, 4.0 * dt);
            worm.turn = worm.max_turn;
            let goal = worm.droop();
            worm.turn_to(goal, dt);
            worm.hang -= dt;
            if worm.hang <= 0.0 {
                worm.fall -= GRAVITY * dt;
                worm.y += worm.fall * dt;
            }
            if worm.y < DEPTH - 64.0 {
                commands.entity(entity).try_despawn();
            }
            continue;
        }

        worm.swallow_air(dt);
        if worm.spits && worm.frame().is_some_and(|frame| frame >= 6) {
            // `FireProjectile` and `PostFireProjectile`.
            worm.spits = false;
            worm.souls += 1;
            let at = local(mouth, MUZZLE);
            let vel = ahead * SOUL_SPEED;
            if let Some(sprites) = sprites {
                let kind = MookKind::LostSoul;
                let soul = spawn_mook_with_vel(&mut commands, sprites, at, vel, kind, false, true);
                let flight = LostSoul::spat(kind.health(), vel, SOUL_FLIGHT);
                commands.entity(soul).insert(flight);
            }
            bleed(&mut fb, at, 24, 120.0, ahead * 180.0);
            emit_sfx(&mut fb.sfx, Sfx::WormSpit);
            if worm.souls % 2 == 1 {
                worm.play(Clip::Spit);
                worm.spits = true;
            }
            worm.bite_delay = 1.0;
        }
        let teeth = mouth.0 + ahead * BITE_AT;
        let is_near = |kind: MookKind, feet: Vec2, reach: f32| {
            let middle = feet + Vec2::new(0.0, kind.unit_size().y * 0.5);
            kind != MookKind::LostSoul && middle.distance(teeth) <= reach
        };
        if worm.bites && worm.frame().is_some_and(|frame| frame >= 6) {
            worm.bites = false;
            let blow = (BITE_DAMAGE, ahead * BITE_FORCE);
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites,
                &mut mooks,
                hero,
                blow,
                |kind, feet| is_near(kind, feet, 20.0),
            );
            for (mut body, tf) in &mut bodies {
                if is_near(body.kind, body.feet(tf), 20.0) {
                    body.hp -= BITE_DAMAGE;
                    body.blow = blow.1;
                }
            }
        }
        if worm.mood < 0.0 {
            let goal = worm.droop();
            worm.turn_to(goal, dt);
        } else if let Some(hero) = hero {
            worm.hunt(mouth.0, hero, dt);
        }

        // `CheckForUnitToBite`.
        if !worm.bites && worm.bite_delay <= 0.0 && worm.meal.is_none() {
            let hero = hero.map(|feet| (MookKind::Regular, feet));
            let mooks = mooks.iter().map(|(_, _, ex, tf)| {
                let feet = feet_of(tf, ex.kind.frame_dims().2);
                (ex.kind, feet)
            });
            let bodies = bodies.iter().map(|(body, tf)| (body.kind, body.feet(tf)));
            let mut units = hero.into_iter().chain(mooks).chain(bodies);
            if units.any(|(kind, feet)| is_near(kind, feet, 30.0)) {
                worm.bite_delay = 2.0;
                worm.bites = true;
                worm.play(Clip::Bite);
            }
        }

        // `RunVomitting`.
        if let Some(Fire::Sprays(left, next)) = &mut worm.fire {
            if *left == VOMIT_TIME {
                emit_sfx(&mut fb.sfx, Sfx::WormVomitRoar);
            }
            *left -= dt;
            *next += dt;
            let is_over = *left <= 0.0;
            let mut shoots = false;
            if *next >= VOMIT_RATE {
                shoots = true;
                *next = (*next - VOMIT_RATE).min(VOMIT_RATE);
            }
            if shoots {
                let at = local(mouth, MUZZLE);
                spit_fire(&mut commands, sprites, at, ahead * FIRE_SPEED);
                bleed(&mut fb, at, 24, 120.0, ahead * FIRE_SPEED * 0.7);
                emit_sfx(&mut fb.sfx, Sfx::WormVomit);
                if let Some(feet) = hero
                    && prey.is_some_and(|prey| prey.distance(local(mouth, CHIN)) <= CHIN_REACH)
                {
                    strike_hero(&mut enemy_booms, feet, FLAME_DAMAGE);
                }
            }
            if is_over {
                worm.fire = None;
                worm.pause = FIRE_RATE;
                worm.play(Clip::Rest);
            }
        } else if worm.fire.is_none() {
            worm.max_turn = ease(worm.max_turn, FAST_TURN, 4.0 * dt);
        }

        // `ThroatBulgeWormBalls`.
        worm.flame += dt;
        let flames = worm.flame >= 0.033;
        if flames {
            worm.flame -= 0.033;
        }
        for (part, &(at, _)) in worm.pose().iter().enumerate() {
            let swelling = worm.swelling(part);
            let (heat, burning) = &mut worm.heat[part];
            *burning = if swelling > 0.7 { 0.3 } else { *burning - dt };
            let step = if *burning > 0.0 { 4.0 } else { -4.0 };
            *heat = (*heat + step * dt).clamp(0.0, 1.0);
            if flames && swelling > 0.3 {
                for flame in 0..4 {
                    let seed = time.elapsed_secs() + (part * 4 + flame) as f32;
                    let spread = Vec2::new(chance(seed), chance(seed + 0.5)) * 2.0 - 1.0;
                    let pos = at + spread * Vec2::new(8.0, 4.0);
                    emit_vfx(&mut fb.vfx, VfxEvent::ThroatFlame { pos });
                }
            }
            if flames
                && swelling > 0.6
                && let (Some(feet), Some(prey)) = (hero, prey)
                && (prey - at).abs().cmple(NECK_REACH).all()
            {
                strike_hero(&mut enemy_booms, feet, FLAME_DAMAGE);
            }
        }
    }
}

/// Puts the sprites where the worm is.
#[allow(clippy::type_complexity)]
pub fn draw_bone_worms(
    mut commands: Commands,
    sprites: Option<Res<DoodadSprites>>,
    worms: Query<&BoneWorm>,
    mut parts: Query<(&mut Transform, &mut Sprite), With<WormPart>>,
) {
    let Some(sprites) = sprites else {
        return;
    };
    for worm in &worms {
        let pose = worm.pose();
        for (part, &entity) in worm.parts.iter().enumerate() {
            let Ok((mut tf, mut sprite)) = parts.get_mut(entity) else {
                continue;
            };
            if part == 0 && worm.is_headless {
                commands.entity(entity).try_despawn();
                continue;
            }
            let (mut at, angle) = pose[part];
            if part == 0 {
                at = local(pose[0], HEAD_OFFSET);
                let (col, row) = worm.cell();
                sprite.rect = Some(frame_rect(col, row, 64.0));
            } else {
                // Only the first four balls have a broken look.
                let is_broken = part <= worm.ruptured && part % 2 == 1 && part < 8;
                let look = match worm.heat[part].0 {
                    _ if is_broken => 4,
                    0.0 => 0,
                    ..=0.4 => 1,
                    ..=0.7 => 2,
                    _ => 3,
                };
                sprite.image = sprites.bone_worm[look].clone();
                let height = 48.0 * (1.0 + 0.2 * worm.swelling(part));
                sprite.custom_size = Some(Vec2::new(48.0, height));
            }
            sprite.color = if worm.pain > 0.0 {
                Color::srgb(1.0, 0.0, 0.0)
            } else {
                Color::WHITE
            };
            (tf.translation.x, tf.translation.y) = (at.x, at.y);
            tf.rotation = Quat::from_rotation_z(angle);
        }
    }
}

/// The blows at the worms, one in a frame, and the grenades in their throats.
#[allow(clippy::type_complexity)]
pub fn strike_bone_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut seen: Local<MessageCursor<Explosion>>,
    mut worms: Query<(Entity, &mut BoneWorm)>,
    shots: Query<(Entity, &Bullet, &Transform, Option<&StrikeBox>)>,
    grenades: Query<(Entity, &Grenade, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let booms = fb.booms.as_deref();
    let blasts: Vec<Explosion> = booms.map_or(vec![], |b| seen.read(b).copied().collect());
    for (target, mut worm) in &mut worms {
        if !worm.is_awake {
            continue;
        }
        let pose = worm.pose();
        let throat = local(pose[0], THROAT);
        let is_eaten = |tf: &Transform| tf.translation.truncate().distance(throat) < SWALLOW_REACH;
        let can_eat = worm.meal.is_none() && worm.hp > 0;
        let mut meal = None;
        let mut blow = None;
        for (entity, shot, tf, strike) in &shots {
            let at = tf.translation.truncate();
            let is_satchel = shot.def.class.starts_with("SachelPack");
            if is_satchel && can_eat && is_eaten(tf) {
                let food = Meal {
                    class: shot.def.class,
                    damage: shot.def.damage,
                    range: shot.def.explode_range,
                    life: shot.life,
                };
                meal = Some((entity, food));
                continue;
            }
            let reach = strike.map_or(0.0, |strike| strike.half.min_element());
            let Some(is_head) = worm.touch(&pose, at, reach) else {
                continue;
            };
            blow.get_or_insert(Blow {
                at,
                damage: shot.def.damage.max(1),
                force: strike.map_or(shot.vel, |strike| strike.force),
                is_head,
            });
            if let Some(strike) = strike {
                if let Some(strikes) = fb.strikes.as_deref_mut() {
                    strikes.hits.push(strike.hit(target, at, worm.hp));
                }
            } else {
                let (sfx, vfx) = (&mut fb.sfx, &mut fb.vfx);
                end_shot(&mut commands, sfx, vfx, entity, &shot.def, at);
            }
        }
        for blast in &blasts {
            if let Some(is_head) = worm.touch(&pose, blast.pos, blast.radius) {
                blow.get_or_insert(Blow {
                    at: blast.pos,
                    damage: blast.damage,
                    force: Vec2::ZERO,
                    is_head,
                });
            }
        }
        if let Some(blow) = blow {
            worm.take(&mut fb, blow);
        }

        // `GrenadeSwallowTrigger`. The strike that a beacon calls does not care.
        for (entity, grenade, tf) in &grenades {
            if grenade.def.class != "GrenadeAirstrike" && can_eat && is_eaten(tf) {
                let food = Meal {
                    class: grenade.def.class,
                    damage: grenade.def.damage,
                    range: grenade.def.range,
                    life: grenade.life,
                };
                meal = Some((entity, food));
            }
        }
        if let Some((entity, food)) = meal {
            commands.entity(entity).try_despawn();
            worm.meal = Some(food);
            worm.play(Clip::Swallow);
            (worm.swells, worm.spits, worm.bites) = (false, false, false);
        }
        let Some(meal) = &mut worm.meal else {
            continue;
        };
        meal.life -= dt;
        if meal.life > 0.0 {
            continue;
        }
        let Some(meal) = worm.meal.take() else {
            continue;
        };
        // `ExplodeWithinHead`.
        let at = local(pose[0], GULLET);
        worm.play(Clip::Rest);
        let damage = match meal.class {
            "FlashBang" => {
                worm.stun(&mut fb, 2.0);
                emit_vfx(&mut fb.vfx, VfxEvent::FlashBangPuff { pos: at });
                continue;
            }
            "SachelPack" => {
                worm.stun(&mut fb, 0.5);
                meal.damage * 3
            }
            "GrenadePrimaryFire" => {
                worm.stun(&mut fb, 0.3);
                meal.damage * 3
            }
            _ => worm.hp,
        };
        let was_alive = worm.hp > 0;
        let blow = Blow {
            at,
            damage,
            force: Vec2::ZERO,
            is_head: false,
        };
        worm.take(&mut fb, blow);
        if was_alive && worm.hp == 0 {
            worm.lose_head(&mut fb);
            worm.is_headless = true;
            worm.death_delay = 0.0;
        }
        if let Some(booms) = fb.booms.as_deref_mut() {
            booms.write(Explosion {
                pos: at,
                radius: meal.range,
                damage: meal.damage,
            });
        }
    }
}

/// `Fireball Boneworm`.
#[derive(Component)]
pub struct WormFire {
    vel: Vec2,
    age: f32,
    flame: f32,
}

fn spit_fire(commands: &mut Commands, sprites: Option<&DoodadSprites>, at: Vec2, vel: Vec2) {
    let sprite = Sprite {
        image: sprites.map_or_else(default, |sprites| sprites.worm_fireball.clone()),
        rect: Some(frame_rect(0, 0, 32.0)),
        custom_size: Some(Vec2::splat(24.0)),
        ..default()
    };
    let fire = WormFire {
        vel,
        age: 0.0,
        flame: 0.0,
    };
    let tf = Transform::from_translation(at.extend(Z_ENEMY_BULLET));
    commands.spawn((fire, sprite, tf));
}

/// `FireBall.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly_fireballs(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut fires: Query<
        (Entity, &mut WormFire, &mut Transform, &mut Sprite),
        (Without<Mook>, Without<Player>),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let hero = hero.feet();
    for (entity, mut fire, mut tf, mut sprite) in &mut fires {
        fire.age += dt;
        if fire.age > 0.2 {
            fire.vel.y -= 200.0 * dt;
            fire.vel *= 1.0 - 0.5 * dt;
        }
        // The sprite lies 3 px ahead.
        let way = fire.vel.normalize_or_zero();
        let at = tf.translation.truncate() - tf.rotation.mul_vec3(Vec3::X * 3.0).truncate();
        let at = at + fire.vel * dt;
        tf.rotation = Quat::from_rotation_z(way.to_angle());
        (tf.translation.x, tf.translation.y) = (at + way * 3.0).into();
        let frame = (fire.age / FRAME) as usize % 16;
        sprite.rect = Some(frame_rect(frame, 0, 32.0));
        fire.flame += dt;
        if fire.flame > 0.02 {
            fire.flame -= 0.02;
            emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos: at });
        }

        let (col, row) = (cell_of(at.x), cell_of(at.y));
        let is_blocked = grid.is_solid(col, row);
        if is_blocked && col >= 0 && row >= 0 {
            let (col, row) = (col as usize, row as usize);
            damage_single_cell(&mut commands, &mut grid, &mut fb, col, row, at, 1);
        }
        let is_hit = |kind: MookKind, feet: Vec2| {
            unit_in_reach(at, Vec2::splat(8.0), feet, kind.unit_size())
        };
        let strikes = strike_all(
            &mut commands,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            &mut mooks,
            hero,
            (1, fire.vel),
            is_hit,
        );
        if is_blocked || strikes || fire.age > 5.0 {
            commands.entity(entity).try_despawn();
            emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos: at });
        }
    }
}

/// The neck is a wall for the hero.
pub fn bar_the_way(
    grid: Res<TerrainGrid>,
    worms: Query<&BoneWorm>,
    mut heroes: Query<(&mut Transform, &mut Player)>,
) {
    let Ok((mut tf, mut player)) = heroes.single_mut() else {
        return;
    };
    let feet = feet_of(&tf, SPRITE_OFFSET_Y);
    let middle = feet + Vec2::new(0.0, TERRAIN_HALF.y);
    for worm in worms.iter().filter(|worm| worm.hp > 0) {
        for (at, _) in &worm.pose()[1..] {
            let way = middle - at;
            let depth = PIECE_HALF.y + TERRAIN_HALF.x - way.x.abs();
            if depth <= 0.0 || way.y.abs() > PIECE_HALF.x + TERRAIN_HALF.y {
                continue;
            }
            let side = way.x.signum();
            let step = Vec2::new(side * depth, 0.0);
            let (to, _, _) = move_and_collide(&grid, feet, TERRAIN_HALF, step);
            tf.translation.x = to.x;
            if player.vel.x * side < 0.0 {
                player.vel.x = 0.0;
            }
            break;
        }
    }
}
