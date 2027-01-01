use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::flame_worm::{FRAME, PIECES};
use crate::player::PlayerFeedback;
use crate::vfx::{VfxEvent, emit_vfx};

#[cfg(test)]
use super::local;
use super::{
    AIM_BY_DISTANCE, AIM_BY_X, AIM_OFFSET, BACK_VOMIT_ANGLE, BEHIND_HEALTH, Blow, BoneWorm, CHIN,
    Clip, DEATH_JUMP, DELAY, DEPTH, FAST_TURN, FIRE_RATE, FIRST_DELAY, FLESH, Fire, GAP, GULLET,
    HANG_TIME, HEAD_BOXES, HEAD_OFFSET, HEALTH, HEIGHT, MUZZLE, NEAR, NECK, PIECE_HALF, RANGE,
    SLOW_TURN, STUN_DAMAGE, THROAT, VOMIT_ANGLE, VOMIT_RATE, VOMIT_TIME, VOMIT_TURN, bleed, ease,
};

impl BoneWorm {
    pub(super) fn new(ground: Vec2, behind: bool) -> Self {
        let hp = if behind { BEHIND_HEALTH } else { HEALTH };
        Self {
            hp,
            max_hp: hp,
            coop_scaled: false,
            behind,
            enabled: true,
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

    fn y_sign(&self) -> f32 {
        if self.behind { -1.0 } else { 1.0 }
    }

    pub(super) fn head_offset(&self) -> Vec2 {
        Vec2::new(HEAD_OFFSET.x, HEAD_OFFSET.y * self.y_sign())
    }

    pub(super) fn muzzle(&self) -> Vec2 {
        Vec2::new(MUZZLE.x, MUZZLE.y * self.y_sign())
    }

    pub(super) fn chin(&self) -> Vec2 {
        Vec2::new(CHIN.x, if self.behind { -15.0 } else { CHIN.y })
    }

    pub(super) fn throat_offset(&self) -> Vec2 {
        Vec2::new(THROAT.x, if self.behind { -13.0 } else { THROAT.y })
    }

    pub(super) fn gullet(&self) -> Vec2 {
        Vec2::new(GULLET.x, GULLET.y * self.y_sign())
    }

    fn head_boxes(&self) -> [(Vec2, Vec2); 2] {
        let mut boxes = HEAD_BOXES;
        boxes[0].0.y *= self.y_sign();
        boxes
    }

    /// `BroforceObject.IsAlive`.
    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }

    /// `HellBoneWormMiniboss.Activate` / `AlienMinibossSandWorm.Activate`.
    pub fn activate(&mut self, sfx: &mut Option<ResMut<Messages<Sfx>>>) {
        self.enabled = true;
        emit_sfx(sfx, Sfx::WormRise);
        if !self.is_awake {
            self.is_awake = true;
            emit_sfx(sfx, Sfx::WormGreet);
            self.play(Clip::Bite);
        }
    }

    /// `AlienMinibossSandWorm.Deactivate`: resets underground and disables
    /// updates until `Activate` is called.
    pub fn deactivate(&mut self) {
        self.enabled = false;
        self.is_awake = false;
        self.y = DEPTH;
    }

    #[cfg(test)]
    pub fn hp(&self) -> i32 {
        self.hp
    }

    #[cfg(test)]
    pub fn is_awake(&self) -> bool {
        self.is_awake
    }

    #[cfg(test)]
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    #[cfg(test)]
    pub fn is_behind(&self) -> bool {
        self.behind
    }

    #[cfg(test)]
    pub fn is_stunned(&self) -> bool {
        self.mood < 0.0
    }

    #[cfg(test)]
    pub fn throat(&self) -> Vec2 {
        local(self.pose()[0], self.throat_offset())
    }

    pub(super) fn play(&mut self, clip: Clip) {
        (self.clip, self.clip_time) = (clip, 0.0);
    }

    /// The frame that plays. `None` when the animation is over.
    pub(super) fn frame(&self) -> Option<usize> {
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

    pub(super) fn cell(&self) -> (usize, usize) {
        let (row, first, count, _) = self.clip.frames();
        let last = count - 1;
        (
            first + self.frame().map_or(last, |frame| frame.min(last)),
            row,
        )
    }

    /// `RunWiggleValues`.
    pub(super) fn wiggle(&mut self, dt: f32) {
        self.mood += dt;
        if self.hp < self.max_hp {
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
    pub(super) fn droop(&self) -> f32 {
        self.phase.sin() * self.sway * 0.33
    }

    /// `SetCurrentAngle`.
    pub(super) fn turn_to(&mut self, goal: f32, dt: f32) {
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
    pub(super) fn hunt(&mut self, head: Vec2, hero: Vec2, dt: f32) {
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
    pub(super) fn swallow_air(&mut self, dt: f32) {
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
    pub(super) fn swelling(&self, part: usize) -> f32 {
        let place = (PIECES - part) as f32 / PIECES as f32;
        let is_empty = part == 0 || !self.swells && !self.burns;
        (1.0 - (self.bulge - place).abs() * 13.0).max(0.0) * if is_empty { 0.0 } else { 1.0 }
    }

    /// The first box that `at` is in: true for the head.
    pub(super) fn touch(&self, pose: &[(Vec2, f32)], at: Vec2, reach: f32) -> Option<bool> {
        let is_in = |(joint, angle): (Vec2, f32), middle: Vec2, half: Vec2| {
            let way = Vec2::from_angle(-angle).rotate(at - joint);
            (way - middle).abs().cmple(half + reach).all()
        };
        let is_head = self.head_boxes().iter().any(|b| is_in(pose[0], b.0, b.1));
        if is_head && !self.is_headless {
            return Some(true);
        }
        let mut pieces = pose[1..].iter();
        pieces
            .any(|&piece| is_in(piece, Vec2::ZERO, PIECE_HALF))
            .then_some(false)
    }

    /// `StunSandworm`.
    pub(super) fn stun(&mut self, fb: &mut PlayerFeedback, seconds: f32) {
        self.mood = -seconds - 0.5;
        self.gore = seconds * 0.5 + 0.05;
        self.fire_delay = seconds;
        emit_sfx(&mut fb.sfx, Sfx::WormPanic);
    }

    /// `Damage` and `Death`.
    pub(super) fn take(&mut self, fb: &mut PlayerFeedback, blow: Blow) {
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
            is_wound: false,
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
    pub(super) fn lose_head(&self, fb: &mut PlayerFeedback) {
        let (pos, angle) = self.pose()[0];
        emit_vfx(&mut fb.vfx, VfxEvent::WormHead { pos, angle });
    }
}
