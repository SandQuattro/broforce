use std::f32::consts::PI;

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::Sfx;
use crate::doodads::MOOK_GRAVITY;
use crate::flame_worm::FRAME;
use crate::force_field::{ForceField, raise_field};
use crate::hanging::chance;
use crate::player::bros::damage_ground_range;
use crate::player::bros::ground_wave::{WaveKind, spawn_ground_wave};
use crate::terrain::move_and_collide;
use crate::triggers::LevelCue;
use crate::vehicles::Engine;
use crate::vfx::{DustKind, LAND_DUST_MIN_FALL, VfxEvent, puff_dust};
use crate::weather::Sky;

use super::systems::Cave;
use super::{
    AIR_FRAME, Act, BODY, DOOM_FRAME, GET_UP_FRAME, GET_UP_TIME, GREET_TIME, JUMP_FORCE, Plan,
    RISE_FRAME, SHIELD_RISE, SHIELD_SPEED, SMASH_LOCK, SMASH_RANGE, SPEED, Satan, Stage, THRONE,
    TURN_TIME, WINDUP_TIME, sheet,
};

impl Satan {
    /// `StartStage2Transformation` up to `SetSatanStage2`. True in the end.
    pub(super) fn turn(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) -> bool {
        let Stage::Turns(left) = &mut self.stage else {
            return false;
        };
        if !self.is_grounded && feet.y > 0.0 {
            return false;
        }
        *left -= dt;
        if *left > 0.0 {
            return false;
        }
        self.stage = Stage::Fights;
        self.is_second = true;
        self.health = self.max_health;
        self.greeting = GREET_TIME;
        (self.locked, self.getting_up, self.last) = (0.0, 0.0, None);
        let pos = feet + Vec2::new(0.0, 12.0);
        cave.show(VfxEvent::Explosion { pos, radius: 60.0 });
        cave.show(VfxEvent::HotFlash { pos, strength: 2.0 });
        cave.sound(Sfx::Explosion);
        cave.shake(1.0);
        for spark in 0..30 {
            let way = Vec2::from_angle(chance(self.age + spark as f32) * 2.0 * PI);
            let far = chance(self.age + spark as f32 + 0.5).sqrt();
            let pos = pos + way * far * 24.0;
            cave.show(if spark < 11 {
                VfxEvent::FlamePuff { pos }
            } else {
                VfxEvent::BarrelSparks { pos }
            });
        }
        if let Some(weather) = cave.weather.as_deref_mut() {
            weather.switch(Sky::Burning);
        }
        true
    }

    /// `StartDeathRattle`.
    pub(super) fn start_end(&mut self, cave: &mut Cave) {
        self.stage = Stage::Ends;
        self.health = 0;
        self.queue.clear();
        cave.sound(Sfx::FireSatanDeath);
        if let Some(cues) = cave.cues.as_deref_mut() {
            // `Sound.FadeOutMusic`.
            cues.write(LevelCue { kind: 12, arg: 0 });
        }
    }

    /// `deathRising` and `selfDestructing`.
    pub(super) fn end(&mut self, cave: &mut Cave, feet: Vec2, dt: f32, voice: &mut Engine) {
        let throne = self.home + THRONE;
        let doom = &mut self.doom;
        doom.time += dt;
        if doom.time <= TURN_TIME {
            cave.look_at(feet);
            return;
        }
        if self.is_grounded {
            self.vel.y = 40.0;
        }
        // `RunDeathRisingGravity`.
        let vel = &mut self.vel;
        if feet.y < throne.y - 64.0 {
            vel.y = vel.y.max(40.0) + 140.0 * dt;
        } else if feet.y < throne.y {
            vel.y = (vel.y + 90.0 * dt) * (1.0 - dt);
        } else if feet.y > throne.y + 16.0 {
            vel.y = (vel.y - 70.0 * dt) * (1.0 - 3.0 * dt);
        } else {
            vel.y *= 1.0 - 3.0 * dt;
        }
        let is_low = feet.y <= throne.y || vel.y > 60.0;
        let way = throne.x - feet.x;
        let is_aside = way.abs() > 8.0 || vel.x.abs() > 10.0;
        if doom.field.is_none() && (is_low || is_aside) {
            let (grid, fb) = (&mut cave.grid, &mut cave.fb);
            damage_ground_range(grid, fb, feet + Vec2::new(0.0, 6.0), 24.0, 15);
            if is_low {
                vel.x *= 1.0 - 3.0 * dt;
            } else {
                if way.abs() > 8.0 {
                    vel.x += way.signum() * 250.0 * dt;
                }
                vel.x *= 1.0 - 5.0 * dt;
            }
            if doom.rest <= 1.0 {
                cave.look_at(feet);
            }
            return;
        }
        vel.x *= 1.0 - 12.0 * dt;
        let before = doom.rest;
        doom.rest += dt;
        if doom.rest <= 1.0 {
            cave.look_at(feet);
        } else if before <= 1.0
            && let Some((camera, _)) = cave.view()
            && let Some(triggers) = cave.triggers.as_deref_mut()
        {
            triggers.release_boss_view(camera);
        }

        if !self.is_primed {
            if doom.shake == 0.0 {
                (voice.volume, voice.pitch) = (0.4, 0.3);
            } else if voice.volume < 1.0 {
                voice.volume += 0.25 * dt;
                voice.pitch += 0.05 * dt;
            } else if voice.pitch < 0.75 {
                voice.pitch += 0.1 * dt;
            }
            let tenths = |time: f32| (time * 10.0) as i32;
            if tenths(doom.shake) != tenths(doom.shake + dt) {
                cave.shake(voice.volume);
            }
            doom.shake += dt;
            return;
        }
        doom.fuse += dt;
        let Some(field) = doom.field else {
            if doom.fuse >= 2.0 {
                let at = feet + Vec2::new(0.0, 16.0);
                let (commands, art) = (&mut cave.commands, cave.field_art.as_deref());
                doom.field = Some(raise_field(
                    commands,
                    art,
                    at,
                    ForceField::doom(self.is_hard),
                ));
                doom.growth = 2.0;
                (voice.volume, voice.pitch) = (0.66, 1.0);
                vel.x = 0.0;
            }
            return;
        };
        doom.growth -= dt;
        if doom.growth <= 0.0 {
            doom.growth = 2.5;
            if let Ok((mut field, _)) = cave.fields.get_mut(field) {
                field.grow *= 1.333;
            }
        }
    }

    /// `RunMovement`, `CalculateMovement`, `ApplyFallingGravity`, and `Land`.
    pub(super) fn go(&mut self, cave: &mut Cave, feet: &mut Vec2, dt: f32) {
        if self.stage != Stage::Ends || self.doom.time <= TURN_TIME {
            if self.call.is_some() {
                return;
            }
            self.set_course(cave, *feet, dt);
        }
        let fall = -self.vel.y;
        let (at, _, hit_y) = move_and_collide(&cave.grid, *feet, BODY, self.vel * dt);
        *feet = at;
        let was_grounded = self.is_grounded;
        self.is_grounded = hit_y && fall >= 0.0;
        if hit_y {
            self.vel.y = 0.0;
        }
        if self.is_grounded && !was_grounded {
            if fall > LAND_DUST_MIN_FALL {
                cave.show(puff_dust(
                    DustKind::Land,
                    at,
                    self.vel.x,
                    self.facing,
                    false,
                ));
            }
            if self.stage == Stage::Fights {
                self.land(cave, at);
            }
        }
    }

    fn set_course(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        if let Some(shield) = &self.shield {
            let is_rising = self.act() == Some(Act::Shield) && shield.time < SHIELD_RISE;
            self.vel = Vec2::new(0.0, if is_rising { SHIELD_SPEED } else { 0.0 });
            return;
        }
        if self.hang > 0.0 {
            self.hang -= dt;
            self.vel = Vec2::ZERO;
            return;
        }
        if let Some(leap) = &mut self.leap {
            leap.windup -= dt;
            if leap.windup <= 0.0 {
                (self.speed, self.lift) = (leap.speed, leap.lift);
                self.vel = Vec2::new(self.speed * self.facing, JUMP_FORCE);
                self.leap = None;
                let dust = puff_dust(DustKind::Jump, feet, self.vel.x, self.facing, false);
                cave.show(dust);
                return;
            }
        }

        let act = self.act();
        let is_leaping = matches!(act, Some(Act::Jump(..) | Act::Stomp));
        if self.locked > 0.0 || (self.is_grounded && self.vel.y <= 0.0) {
            self.vel.x = 0.0;
        } else if is_leaping {
            // `AddSpeedLeft`.
            let mut speed = (self.vel.x * self.facing).max(25.0) + self.speed * 2.0 * dt;
            if speed > self.speed {
                speed = self.speed;
            } else if speed < 50.0 {
                speed += self.speed * 2.6 * dt;
            }
            self.vel.x = speed * self.facing;
        }
        // `ConstrainSpeedToSidesOfScreen`.
        if let Some((middle, half)) = cave.view() {
            let way = feet.x - middle.x;
            if way.abs() >= half.x - 8.0 && way * self.vel.x > 0.0 {
                self.vel.x = 0.0;
            }
        }

        self.lift -= dt;
        let (gravity, limit) = match act {
            Some(Act::Stomp) => (3.0 * MOOK_GRAVITY, 1100.0),
            _ => (MOOK_GRAVITY, 660.0),
        };
        if self.lift > 0.0 && matches!(act, Some(Act::Jump(..))) {
            self.vel.y = JUMP_FORCE;
        } else {
            self.vel.y = (self.vel.y - gravity * dt).max(-limit);
        }
    }

    fn land(&mut self, cave: &mut Cave, feet: Vec2) {
        let is_stomping = self.act() == Some(Act::Stomp);
        // `SatanMinibossAI.Land`.
        if self.plan == Plan::Idle {
            self.queue.clear();
        }
        if is_stomping || self.queue.iter().any(|(act, _)| *act == Act::Stomp) {
            self.queue.clear();
            if is_stomping && self.smashes {
                self.guard = 0.1;
                let commands = &mut cave.commands;
                spawn_ground_wave(commands, WaveKind::Satan, feet, SMASH_RANGE, true, true);
                cave.sound(self.sound(Sfx::SatanLand, Sfx::FireSatanLand));
            }
            self.smashes = false;
            self.locked = SMASH_LOCK;
            self.speed = SPEED;
            self.getting_up = GET_UP_TIME;
        } else if self.plan == Plan::Worms {
            self.queue.clear();
        }
    }

    /// The fires on the second form, and its greeting.
    pub(super) fn smoulder(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        if !self.is_second || self.health <= 0 {
            return;
        }
        if self.greeting > 0.0 {
            self.greeting -= dt;
            if self.greeting <= 0.0 {
                cave.sound(Sfx::FireSatanGreet);
            }
        }
        if self.act() == Some(Act::Vanish) {
            return;
        }
        self.burn += dt;
        if self.burn <= FRAME {
            return;
        }
        self.burn -= FRAME;
        for (i, (x, spread, y, height)) in [
            (17.0, 3.0, 8.0, 7.0),
            (-17.0, 3.0, 8.0, 7.0),
            (5.0, 6.0, 17.0, 8.0),
            (-5.0, 6.0, 17.0, 8.0),
            (5.0, 6.0, 17.0, 8.0),
        ]
        .into_iter()
        .enumerate()
        {
            let seed = self.age + i as f32;
            let x = x + spread * (chance(seed) * 2.0 - 1.0);
            let pos = feet + Vec2::new(x, y + height * chance(seed + 0.5));
            cave.show(VfxEvent::FlamePuff { pos });
        }
    }

    /// `forceFieldAudio`. A new clip waits for a frame: the old one ends first.
    pub(super) fn sing(&self, voice: &mut Engine) {
        let is_rattling = self.stage == Stage::Ends && self.doom.rest > 0.0;
        let clip = if is_rattling && self.doom.field.is_none() {
            bro_audio::WORLD_SATAN_SKULL[0]
        } else {
            bro_audio::WORLD_SATAN_CHANT[self.song]
        };
        voice.runs = voice.clip == clip && (self.shield.is_some() || is_rattling);
        voice.clip = clip;
    }

    /// `AnimateIdle`, `AnimateJumping`, and `AnimateDeath`: the cell of his sheet.
    pub(super) fn look(&mut self, dt: f32) -> Rect {
        let is_rising = self.vel.y > 40.0;
        self.flight = if self.is_grounded || self.flight.0 != is_rising {
            (is_rising, 0.0)
        } else {
            (is_rising, self.flight.1 + dt)
        };
        let frame = |time: f32, seconds: f32| (time / seconds) as usize;
        match self.stage {
            Stage::Waits(_) => return sheet(0, 7),
            Stage::Rises(time) => return sheet(frame(time, RISE_FRAME).min(31), 7),
            Stage::Turns(_) => return sheet(if self.is_grounded { 5 } else { 4 }, 1),
            Stage::Ends => {
                let frame = frame(self.doom.time, DOOM_FRAME).min(55);
                return sheet(frame % 32, 9 + frame / 32);
            }
            Stage::Fights => {}
        }
        if self.stun > 0.0 && self.getting_up < GET_UP_TIME * 0.5 {
            self.getting_up = 0.0;
        }
        if let Some((_, col)) = self.call {
            sheet(col, 11)
        } else if let Some(shield) = &self.shield
            && self.act() == Some(Act::Shield)
        {
            sheet(shield.frame.saturating_sub(1) % 9, 4)
        } else if let Some(leap) = &self.leap {
            let frame = frame(WINDUP_TIME - leap.windup, 0.045);
            sheet(10 + frame.min(2), 4)
        } else if !self.is_grounded {
            let frame = frame(self.flight.1, AIR_FRAME);
            sheet(
                if is_rising {
                    frame.min(1)
                } else {
                    (1 + frame).min(5)
                },
                3,
            )
        } else if let Some((frame, _)) = self.blast {
            sheet(9 + frame % 12, 5)
        } else if self.getting_up > 0.0 {
            let frame = frame(GET_UP_TIME - self.getting_up, GET_UP_FRAME);
            sheet(frame.min(9), 8)
        } else if self.stun > 0.0 {
            sheet(frame(self.age, 0.045) % 8, 5)
        } else {
            sheet(0, 1)
        }
    }
}
