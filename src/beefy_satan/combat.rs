use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_8, PI};

use bevy::prelude::*;

use crate::audio::Sfx;
use crate::fireballs::FireKind;
use crate::flame_worm::{FRAME, WormCall};
use crate::force_field::{ForceField, raise_field};
use crate::hanging::{cell_of, chance};
use crate::parallax::TILE;
use crate::vfx::VfxEvent;

use super::systems::Cave;
use super::{
    Act, BALL_SPEED, BOMB_FALL, FLAME_RATE, FLAME_SPEED, FLAME_TURN, Flames, GET_UP_TIME,
    JUMP_FORCE, JUMP_TIME, LEAP_TIME, Leap, Plan, RISE_FRAME, RISE_TIME, SHIELD_FRAME, STOMP_SPEED,
    STUN_TIME, Satan, Shield, Stage, TURN_TIME, WINDUP_TIME,
};

impl Satan {
    /// `FullyAlert`, and `TryLaughAtDeadPlayer`.
    pub(super) fn watch(&mut self, cave: &mut Cave, feet: Vec2, hero: Option<Vec2>) {
        if self.sees_hero && hero.is_none() && self.health > 0 {
            cave.sound(self.sound(Sfx::SatanLaugh, Sfx::FireSatanLaugh));
        }
        self.sees_hero = hero.is_some();
        self.prey = hero;
        if self.is_alert || !self.is_grounded || !cave.shows(feet, Vec2::splat(32.0)) {
            return;
        }
        self.is_alert = true;
        self.plan = Plan::Idle;
        let col = cell_of(hero.unwrap_or(feet).x);
        self.queue = VecDeque::from([
            (Act::Wait, 0.2),
            (Act::Greet, 0.0),
            (Act::Wait, 0.1),
            (Act::Face(col), 0.0),
        ]);
    }

    /// `AnimateIdle` up to `FinishReveal`.
    pub(super) fn rise(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        match &mut self.stage {
            Stage::Waits(left) => {
                if cave.shows(feet, Vec2::new(-16.0, 0.0)) {
                    *left -= dt;
                    if *left <= 0.0 {
                        self.stage = Stage::Rises(0.0);
                    }
                }
            }
            Stage::Rises(time) => {
                let frame = |time: f32| (time / RISE_FRAME) as usize;
                let before = frame(*time);
                *time += dt;
                let (now, is_over) = (frame(*time), *time > RISE_TIME);
                if now != before {
                    match now {
                        3 => cave.sound(Sfx::BassDrop),
                        6 | 16 => cave.sound(Sfx::SatanArm),
                        10 | 20 => {
                            cave.shake(1.0);
                            cave.sound(Sfx::SatanStomp);
                        }
                        _ => {}
                    }
                }
                if is_over {
                    self.finish_rise();
                }
            }
            _ => {}
        }
    }

    pub(super) fn finish_rise(&mut self) {
        self.stage = Stage::Fights;
        self.getting_up = GET_UP_TIME;
    }

    /// `Blind`.
    pub(super) fn go_blind(&mut self, time: f32) {
        if self.stage == Stage::Fights {
            self.blind = time;
            self.queue.clear();
        }
    }

    pub(super) fn fight(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        if self.health <= 0 {
            self.queue.clear();
            (self.leap, self.flames, self.blast) = (None, None, None);
            (self.lift, self.hang, self.stun) = (0.0, 0.0, 0.0);
            if self.is_second {
                self.start_end(cave);
            } else {
                // `StartStage2Transformation`.
                self.stage = Stage::Turns(TURN_TIME);
                self.plan = Plan::Jumping;
                cave.sound(Sfx::SatanDeath);
                cave.sound(Sfx::BassDrop);
            }
            return;
        }
        for left in [
            &mut self.guard,
            &mut self.locked,
            &mut self.getting_up,
            &mut self.stun,
            &mut self.blind,
        ] {
            *left = (*left - dt).max(0.0);
        }
        // `enemyAI.enabled`.
        if self.is_alert && self.blind <= 0.0 && !(self.hang > 0.0 && self.is_second) {
            self.think(if self.is_hard { dt * 2.5 } else { dt });
        }
        self.begin(cave, feet);
        self.breathe(cave, feet, dt);
        if let Some((mut call, _)) = self.call.take() {
            let (commands, sprites) = (&mut cave.commands, cave.sprites.as_deref());
            let col = call.step(commands, sprites, self.prey.unwrap_or(feet), dt);
            self.call = col.map(|col| (call, col));
        }
    }

    /// `PolymorphicAI.Update` and `RunQueue`.
    fn think(&mut self, dt: f32) {
        if self.queue.is_empty() {
            self.make_plans();
        }
        if self.stun > 0.0 {
            return;
        }
        if let Some((act, left)) = self.queue.front_mut() {
            *left -= dt;
            let is_over = match act {
                Act::Greet => true,
                Act::Face(_) => *left < -0.05,
                Act::Jump(..) => *left < 0.0,
                _ => *left <= 0.0,
            };
            if is_over {
                self.queue.pop_front();
            }
        }
    }

    /// `SatanMinibossAI.DoAlertedThink`.
    fn make_plans(&mut self) {
        let prey = self.prey.filter(|feet| feet.y > 0.0);
        let cell = prey.map(|feet| (cell_of(feet.x), cell_of(feet.y)));
        match (self.plan, cell) {
            (Plan::Idle, _) => {
                self.count = 0;
                self.plan = if self.is_second {
                    Plan::Worms
                } else {
                    Plan::Jumping
                };
                self.queue.extend([(Act::Wait, 0.5)]);
            }
            (Plan::Jumping | Plan::Blasting, None) => self.queue.extend([(Act::Wait, 2.0)]),
            (Plan::Jumping, Some((col, row))) => {
                self.count += 1;
                if self.count > 4 {
                    self.plan = Plan::Blasting;
                    self.count = 0;
                }
                self.queue.extend([
                    (Act::Wait, 0.3),
                    (Act::Face(col), 0.1),
                    (Act::Jump(col, row), LEAP_TIME),
                    (Act::Stomp, 4.2),
                    (Act::Wait, 0.3),
                ]);
            }
            (Plan::Blasting, Some((col, _))) => {
                self.count += 1;
                self.queue.extend([
                    (Act::Wait, 0.3),
                    (Act::Face(col), 0.1),
                    (Act::Wait, 0.4),
                    (Act::Fire, 1.3),
                ]);
                if self.count <= 1 {
                    self.queue.extend([(Act::Wait, 0.45)]);
                } else if self.is_second {
                    self.plan = Plan::Worms;
                } else {
                    self.plan = Plan::Shielded;
                }
            }
            (Plan::Shielded, _) => {
                self.plan = Plan::Idle;
                self.queue.extend([(Act::Wait, 0.4), (Act::Shield, 15.0)]);
            }
            (Plan::Worms, _) => {
                self.plan = Plan::Jumping;
                self.queue.extend([
                    (Act::Wait, 0.4),
                    (Act::Vanish, if self.is_hard { 4.5 } else { 9.1 }),
                    (Act::Wait, 3.5),
                ]);
            }
        }
    }

    /// The first frame of an act: `CheckInput`.
    fn begin(&mut self, cave: &mut Cave, feet: Vec2) {
        let act = self.act().filter(|act| match act {
            Act::Face(_) | Act::Fire | Act::Jump(..) => self.is_grounded,
            Act::Stomp => !self.is_grounded,
            _ => true,
        });
        if let Some(Act::Face(col)) = act
            && col != cell_of(feet.x)
        {
            self.facing = (col - cell_of(feet.x)).signum() as f32;
        }
        if act == self.last {
            return;
        }
        self.last = act;
        self.blast = None;
        match act {
            Some(Act::Greet) => {
                cave.sound(self.sound(Sfx::SatanGreet, Sfx::FireSatanGreet));
                let pos = feet + Vec2::new(0.0, 44.0);
                cave.show(VfxEvent::AlertBubble { pos });
            }
            Some(Act::Jump(col, row)) => {
                let goal = Vec2::new(col as f32 - 0.5, row as f32 - 0.5) * TILE;
                let way = goal - feet;
                self.leap = Some(Leap {
                    windup: WINDUP_TIME,
                    speed: way.x.abs() / LEAP_TIME,
                    lift: JUMP_TIME + (way.y / JUMP_FORCE).clamp(0.0, 0.6),
                });
                cave.sound(self.sound(Sfx::SatanJump, Sfx::FireSatanJump));
            }
            Some(Act::Stomp) => {
                self.lift = 0.0;
                self.hang = if self.is_second { 1.8 } else { 0.3 };
                self.speed = STOMP_SPEED;
                self.smashes = true;
                self.guard = 0.0;
                if self.is_second {
                    self.flames = Some(self.aim(feet, if self.is_hard { 1.2 } else { 0.54 }));
                }
            }
            Some(Act::Fire) if self.is_second => {
                self.flames = Some(self.aim(feet, if self.is_hard { 1.5 } else { 0.6 }));
            }
            Some(Act::Fire) => self.blast = Some((0, 0.0)),
            Some(Act::Shield) => {
                self.guard = 0.1;
                self.song = usize::from(chance(self.age) > 0.5);
                let at = feet + Vec2::new(0.0, 16.0);
                let (commands, art) = (&mut cave.commands, cave.field_art.as_deref());
                self.shield = Some(Shield {
                    field: raise_field(commands, art, at, ForceField::shield()),
                    is_broken: false,
                    time: 0.0,
                    frame: 0,
                    pause: 0.0,
                    shots: 0,
                    target: feet,
                });
                cave.sound(Sfx::SatanChant);
            }
            Some(Act::Vanish) => {
                let call = WormCall::new(self.prey.unwrap_or(feet), self.is_hard);
                self.call = Some((call, 0));
                cave.sound(self.sound(Sfx::SatanLaugh, Sfx::FireSatanLaugh));
            }
            _ => {}
        }
    }

    /// `StartFlameFiring`.
    fn aim(&self, feet: Vec2, seconds: f32) -> Flames {
        let way = self.prey.unwrap_or(feet) - feet;
        let mut angle = way.to_angle();
        if (angle - FRAC_PI_2).abs() < FRAC_PI_8 {
            angle += if angle > FRAC_PI_2 {
                FRAC_PI_8
            } else {
                -FRAC_PI_8
            };
        }
        let turn = if way.x < 0.0 { -1.0 } else { 1.0 };
        Flames {
            angle: angle - turn * PI * 4.0 / 25.0,
            turn: turn * FLAME_TURN * FLAME_RATE,
            left: seconds,
            pause: 0.0,
        }
    }

    /// `AnimateIdle` and `RunFiring`.
    fn breathe(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        let is_firing = self.is_grounded && self.act() == Some(Act::Fire);
        if let Some(flames) = &mut self.flames {
            let is_over = flames.left <= dt;
            flames.left -= dt;
            flames.pause += dt;
            let (at, turn) = if self.hang > 0.0 {
                (feet, flames.turn)
            } else {
                let mouth = Vec2::new(self.facing * 8.0, 18.0);
                (feet + mouth, flames.turn * 0.5)
            };
            if flames.pause > FLAME_RATE {
                flames.pause -= FLAME_RATE;
                let vel = Vec2::from_angle(flames.angle) * FLAME_SPEED;
                flames.angle += turn;
                cave.throw(FireKind::Flame, at, vel);
                cave.sound(Sfx::FireSatanShot);
            }
            if is_over || !(is_firing || self.hang > 0.0) {
                self.flames = None;
            }
        }
        let Some((frame, time)) = &mut self.blast else {
            return;
        };
        *time += dt;
        if *time <= FRAME {
            return;
        }
        *time -= FRAME;
        let puffs = *frame % 12;
        *frame += 1;
        let is_over = *frame > 23;
        let from = |x: f32, y: f32| feet + Vec2::new(self.facing * x, y);
        if puffs == 9 {
            let vel = Vec2::new(self.facing * BALL_SPEED, 0.0);
            cave.throw(FireKind::Ball, from(30.0, 21.0), vel);
            cave.sound(Sfx::SatanShot);
        } else if (3..=5).contains(&puffs) {
            cave.show(VfxEvent::FlamePuff {
                pos: from(21.0, 35.0),
            });
        }
        if is_over {
            self.queue.clear();
            self.blast = None;
        }
    }

    /// `AnimateForceField` and `ForceFieldDown`.
    pub(super) fn hold_field(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        let middle = feet + Vec2::new(0.0, 16.0);
        if let Some(field) = self.doom.field
            && let Ok((_, mut tf)) = cave.fields.get_mut(field)
        {
            (tf.translation.x, tf.translation.y) = middle.into();
        }
        let is_chanting = self.act() == Some(Act::Shield);
        let Some(shield) = &mut self.shield else {
            return;
        };
        if let Ok((mut field, mut tf)) = cave.fields.get_mut(shield.field) {
            (tf.translation.x, tf.translation.y) = middle.into();
            shield.is_broken = field.is_broken();
            if !is_chanting {
                field.fade(&mut cave.fb);
            }
        } else if shield.time > 0.0 {
            // The commands of the last frame have made it.
            self.queue.clear();
            if shield.is_broken {
                self.stun = STUN_TIME * if self.is_hard { 0.7 } else { 1.0 };
                cave.sound(Sfx::SatanDizzy);
            } else {
                cave.sound(Sfx::SatanChantEnd);
            }
            self.shield = None;
            return;
        }
        shield.time += dt;
        shield.pause -= dt;
        if !is_chanting || shield.pause > 0.0 {
            return;
        }
        let frame = shield.frame;
        shield.frame += 1;
        if frame % 4 != 3 {
            shield.pause += SHIELD_FRAME;
            return;
        }
        let shot = shield.shots % 3;
        shield.pause += if shot == 2 { 0.8 } else { 0.6 };
        if shot == 0
            && let Some(prey) = self.prey
        {
            shield.target = (prey / TILE).round() * TILE + TILE * 0.5;
        }
        if self.prey.is_some() {
            let side = if shield.shots / 3 % 2 == 0 { 1.0 } else { -1.0 };
            let offset = side * (shot as f32 * 48.0 - 48.0);
            let vel = Vec2::new(side * BOMB_FALL.x, BOMB_FALL.y);
            let from = shield.target - vel * 2.5 + Vec2::new(offset, 0.0);
            shield.shots += 1;
            cave.throw(FireKind::Bombardment, from, vel);
        }
    }
}
