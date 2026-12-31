use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::flame_worm::FRAME;
use crate::player::PlayerFeedback;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    AIM_BY_DIST_SQRT, AIM_BY_X_SQRT, ALIEN_BLOOD, BASE_FIRE_SPEED, BEHIND_ACTIVATION_OFFSET,
    BEHIND_SCREEN_OFFSET, BODY_BOX_HALF, BROOD_WORM_HEALTH, Blow, BroodWorm, Clip, DEATH_DELAY,
    DEATH_JUMP, DEFAULT_NECK, DELAY, DEPTH, FIRE_RATE, FIRE_SPEED_PER_X, FIRST_FIRE_DELAY,
    FRONT_ACTIVATION_OFFSET, FRONT_SCREEN_OFFSET, GAP, HANG_TIME, HEAD_BOX_CENTER, HEAD_BOX_HALF,
    HEAD_OFFSET, HEAD_STUN_DAMAGE, HEIGHT_ABOVE_GROUND, MAX_RANGE, MAX_ROT_SPEED, MAX_WIGGLE_ANGLE,
    MAX_WIGGLE_SPEED, MIN_ROT_SPEED, MIN_WIGGLE_ANGLE, MIN_WIGGLE_SPEED, THROAT_BULGE_SPEED,
    WORM_BALLS, bleed_slime, ease, find_ground_below,
};

impl BroodWorm {
    pub(super) fn new(grid: &TerrainGrid, pos: Vec2, behind: bool) -> Self {
        let (top, neck_balls) = match find_ground_below(grid, pos) {
            Some(ground_y) => (ground_y + HEIGHT_ABOVE_GROUND, DEFAULT_NECK),
            None => (pos.y + HEIGHT_ABOVE_GROUND, DEFAULT_NECK + 3),
        };
        let start_y = top - HEIGHT_ABOVE_GROUND;
        Self {
            hp: BROOD_WORM_HEALTH,
            max_hp: BROOD_WORM_HEALTH,
            behind,
            enabled: true,
            x: pos.x,
            y: DEPTH,
            start_y,
            top,
            neck_balls,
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
            fire_delay: FIRST_FIRE_DELAY,
            fire_counter: 0.0,
            current_fire_speed: BASE_FIRE_SPEED,
            clip: Clip::Idle,
            clip_time: 0.0,
            spits: false,
            spits_count: 0,
            bites: false,
            bite_delay: 0.0,
            bulge: 0.0,
            swells: false,
            stun_damage: 0,
            pain: 0.0,
            blind_time: 0.0,
            gore: 0.0,
            gush: 0.0,
            meal: None,
            death_delay: DEATH_DELAY,
            rot: 0.0,
            ruptured: 0,
            hang: HANG_TIME,
            fall: DEATH_JUMP,
            is_headless: false,
            parts: Vec::with_capacity(WORM_BALLS + 1),
        }
    }

    /// World-space `(joint_pos, angle_rad)` for the head (`[0]`) and all 55
    /// body segments (`[1..=55]`).
    pub fn pose(&self) -> [(Vec2, f32); WORM_BALLS + 1] {
        let mut pose = [(Vec2::ZERO, FRAC_PI_2); WORM_BALLS + 1];
        for (ball, place) in pose[1..].iter_mut().enumerate() {
            place.0 = Vec2::new(self.x, self.y - GAP * ball as f32);
        }
        let neck = self.neck_balls.min(WORM_BALLS - 1);
        if self.y >= self.top - 64.0 || self.hp <= 0 {
            let bend = |ball: usize| {
                let sway = (self.phase + ball as f32).sin() * self.sway;
                ((self.angle + sway) / neck as f32).to_radians()
            };
            let (mut at, mut angle) = pose[neck + 1];
            for ball in (1..=neck).rev() {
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

    pub(super) fn muzzle_offset(&self) -> Vec2 {
        // `AlienWormFacehuggerLauncher.FireProjectile`:
        // `headTransform.position + right * 14 - up * -10` => `+ right * 14 + up * 10`
        Vec2::new(14.0, 10.0 * self.y_sign())
    }

    pub(super) fn throat_offset(&self) -> Vec2 {
        Vec2::new(15.2, if self.behind { -1.6 } else { 1.1 })
    }

    pub(super) fn activation_point(&self) -> Vec2 {
        let off = if self.behind {
            BEHIND_ACTIVATION_OFFSET
        } else {
            FRONT_ACTIVATION_OFFSET
        };
        Vec2::new(self.x + off.x, self.start_y + off.y)
    }

    pub(super) fn screen_offset(&self) -> f32 {
        if self.behind {
            BEHIND_SCREEN_OFFSET
        } else {
            FRONT_SCREEN_OFFSET
        }
    }

    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }

    /// `AlienMinibossSandWorm.Activate`.
    pub fn activate(&mut self, sfx: &mut Option<ResMut<Messages<Sfx>>>) {
        self.enabled = true;
        if !self.is_awake {
            self.is_awake = true;
            emit_sfx(sfx, Sfx::WormGreet);
            self.play(Clip::Bite);
        }
    }

    /// `AlienMinibossSandWorm.Deactivate`.
    #[allow(dead_code)]
    pub fn deactivate(&mut self) {
        self.enabled = false;
        self.is_awake = false;
        self.y = DEPTH;
    }

    pub fn blind(&mut self, seconds: f32) {
        self.blind_time = self.blind_time.max(seconds);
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
    pub fn is_behind(&self) -> bool {
        self.behind
    }

    #[cfg(test)]
    pub fn is_stunned(&self) -> bool {
        self.mood < 0.0
    }

    #[cfg(test)]
    pub fn spits_count(&self) -> u32 {
        self.spits_count
    }

    #[cfg(test)]
    pub fn head_pos(&self) -> Vec2 {
        self.pose()[0].0
    }

    #[cfg(test)]
    pub fn y(&self) -> f32 {
        self.y
    }

    #[cfg(test)]
    pub fn top(&self) -> f32 {
        self.top
    }

    pub(super) fn play(&mut self, clip: Clip) {
        (self.clip, self.clip_time) = (clip, 0.0);
    }

    pub(super) fn frame(&self) -> Option<usize> {
        let (_, _, count, looping, times) = self.clip.spec();
        let mut t = self.clip_time;
        for (i, &step) in times.iter().enumerate() {
            if t < step {
                return Some(i);
            }
            t -= step;
        }
        let idx = times.len().saturating_add((t / FRAME) as usize);
        if looping {
            Some(idx % count.max(1))
        } else {
            Some(idx).filter(|&i| i < count)
        }
    }

    pub(super) fn head_cell(&self) -> (usize, usize) {
        let (row, first, count, _, _) = self.clip.spec();
        let last = count.saturating_sub(1);
        let f = self.frame().map_or(last, |i| i.min(last));
        (first + f, row)
    }

    pub(super) fn wiggle(&mut self, dt: f32) {
        self.mood += dt;
        if self.hp < self.max_hp {
            self.turn = ease(self.turn, MAX_ROT_SPEED * 1.5, 5.0 * dt);
        } else if self.mood >= 1.25 {
            self.turn = ease(self.turn, MIN_ROT_SPEED, 3.0 * dt);
        } else if self.mood >= 0.5 {
            self.turn = ease(self.turn, MAX_ROT_SPEED, 2.0 * dt);
        }
        let (sway, speed, step) = if self.mood < 1.0 {
            (MAX_WIGGLE_ANGLE, MAX_WIGGLE_SPEED, 4.0 * dt)
        } else {
            (MIN_WIGGLE_ANGLE, MIN_WIGGLE_SPEED, 2.0 * dt)
        };
        self.sway = ease(self.sway, sway, step);
        self.sway_speed = ease(self.sway_speed, speed, step);
        self.phase += self.sway_speed * dt;
    }

    pub(super) fn droop(&self) -> f32 {
        self.phase.sin() * self.sway * 0.33
    }

    pub(super) fn turn_to(&mut self, mut goal: f32, dt: f32, elapsed: f32) {
        if self.blind_time > 0.0 {
            goal += elapsed.sin() * 90.0;
        }
        if goal > self.angle {
            self.angle = (self.angle + self.turn * dt).min(goal);
        } else if goal < self.angle {
            self.angle = (self.angle - self.turn * dt).max(goal);
        }
    }

    pub(super) fn hunt(&mut self, head: Vec2, hero: Vec2, dt: f32, elapsed: f32) {
        let from_neck = hero - Vec2::new(self.x, self.top - 24.0);
        let mut diff = hero - head;
        if diff.x.signum() != from_neck.x.signum() {
            diff.x = from_neck.x;
        }
        let dist = diff.length();
        let mut goal = (-diff.x).atan2(diff.y).to_degrees();
        if goal > 180.0 {
            goal -= 360.0;
        }
        if goal < -180.0 {
            goal += 360.0;
        }
        let adjust = AIM_BY_DIST_SQRT * dist.sqrt() + AIM_BY_X_SQRT * diff.x.abs().sqrt();
        let share = (from_neck.x.abs() / 64.0).clamp(0.0, 1.0);
        goal += adjust * (-diff.x.signum()) * share * share;
        self.current_fire_speed = BASE_FIRE_SPEED + diff.x.abs() * FIRE_SPEED_PER_X;
        self.turn_to(goal, dt, elapsed);

        if self.fire_delay < 0.0
            && self.meal.is_none()
            && (goal - self.angle).abs() < 5.0
            && dist < MAX_RANGE
        {
            self.fire_counter -= dt;
            if self.fire_counter <= 0.0 {
                self.fire_counter += FIRE_RATE;
                self.swells = true;
                self.bulge = 0.0;
            }
        }
    }

    pub(super) fn advance_bulge(&mut self, dt: f32) {
        if !self.swells {
            return;
        }
        let was_below = self.bulge < 0.8;
        self.bulge += THROAT_BULGE_SPEED * dt;
        if was_below && self.bulge >= 0.8 {
            self.play(Clip::Spit);
            self.spits = true;
        }
        if self.bulge >= 1.1 {
            self.swells = false;
        }
    }

    pub(super) fn swelling(&self, part: usize) -> f32 {
        if part == 0 || !self.swells {
            return 0.0;
        }
        let place = (WORM_BALLS - part) as f32 / WORM_BALLS as f32;
        (1.0 - (self.bulge - place).abs() * 13.0).max(0.0)
    }

    pub(super) fn touch(&self, pose: &[(Vec2, f32)], at: Vec2, reach: f32) -> Option<bool> {
        let is_in = |(joint, angle): (Vec2, f32), center: Vec2, half: Vec2| {
            let rel = Vec2::from_angle(-angle).rotate(at - joint);
            (rel - center).abs().cmple(half + reach).all()
        };
        if !self.is_headless && is_in(pose[0], HEAD_BOX_CENTER, HEAD_BOX_HALF) {
            return Some(true);
        }
        pose[1..=self.neck_balls.min(WORM_BALLS)]
            .iter()
            .any(|&p| is_in(p, Vec2::ZERO, BODY_BOX_HALF))
            .then_some(false)
    }

    pub(super) fn stun(&mut self, fb: &mut PlayerFeedback, seconds: f32) {
        self.mood = -seconds - 0.5;
        self.gore = seconds * 0.5 + 0.05;
        self.fire_delay = seconds;
        emit_sfx(&mut fb.sfx, Sfx::WormPanic);
    }

    pub(super) fn take(&mut self, fb: &mut PlayerFeedback, blow: Blow) {
        if self.hp <= 0 {
            return;
        }
        self.hp = (self.hp - blow.damage).max(0);
        self.pain = FRAME;
        if blow.is_head {
            self.stun_damage += blow.damage;
            if self.stun_damage >= HEAD_STUN_DAMAGE {
                self.stun_damage = 0;
                self.stun(fb, 0.5);
            }
        }
        let vel = blow.force * -0.2;
        let count = (5 + blow.damage / 2).min(60) as u8;
        bleed_slime(fb, blow.at, count, 80.0, vel);
        emit_vfx(
            &mut fb.vfx,
            VfxEvent::BloodGush {
                kind: ALIEN_BLOOD,
                pos: blow.at,
                vel,
                is_wound: false,
            },
        );
        if self.hp == 0 {
            self.mood = -200.0;
            self.gore = 30.0;
            self.spits = false;
            self.bites = false;
            self.swells = false;
            emit_sfx(&mut fb.sfx, Sfx::WormDeath);
        }
    }
}
