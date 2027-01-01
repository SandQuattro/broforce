use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{Mook, MookKind};
use crate::hearing::{Doubt, Doubts, Whisper, ask, ears, emit_whisper, is_behind, side_of};
use crate::idle::Idle;
use crate::parallax::TILE;
use crate::pathing::{Cell, Keys, cell_at};
use crate::player::PlayerFeedback;
use crate::scout::Errand;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    BITE_TIME, COMING_TIME, CRY_REACH, Climber, DEEP_FALL, FALL_REST, FALL_STUN, FORCED_CLIMB,
    GREETS_AT, HALF_WIDTH, LANDING_REST, LEAP_TIME, LEAPS_EACH, LEAPS_WITHIN, LUNGE_TIME,
    MELTER_DEEP_FALL, Me, Mind, NEAR, Nature, PATIENCE, Prey, REACTS_AT, RUN_REST, RUN_TIME,
    RUNS_PAST, STRAYS, STRIKES_EACH,
};

impl Climber {
    pub(super) fn new(kind: MookKind, feet: Vec2, alerted: bool) -> Self {
        Self {
            mind: if alerted {
                Mind::Hunts(None)
            } else {
                Mind::Calm
            },
            prey: Prey {
                at: feet,
                is_hero: true,
            },
            unseen: 0,
            numb: 0.0,
            hp: kind.health(),
            strike: 0.0,
            rested: LEAPS_EACH,
            winds_up: false,
        }
    }

    /// `FullyAlert` of a new one: it comes from here and knows of the hero.
    pub fn roused(kind: MookKind, at: Vec2) -> Self {
        let mut climber = Self::new(kind, at, false);
        climber.alert(climber.prey);
        climber
    }

    /// A new one that goes to a cell.
    pub fn sent(kind: MookKind, feet: Vec2, goal: Cell) -> Self {
        let mut climber = Self::new(kind, feet, false);
        if let Some(nature) = Nature::of(kind) {
            climber.mind = Mind::Comes(Errand::to(goal, nature.skills), COMING_TIME);
        }
        climber
    }

    pub(super) fn is_calm(&self) -> bool {
        matches!(self.mind, Mind::Calm | Mind::Comes(..) | Mind::Wonders(..))
    }

    /// Whether [`crate::doodads::update_mooks`] does not lead a melter yet.
    pub(super) fn is_led(&self) -> bool {
        matches!(self.mind, Mind::Comes(..) | Mind::Wonders(..))
    }

    /// `FullyAlert`.
    pub fn alert(&mut self, prey: Prey) {
        if self.is_calm() {
            self.prey = prey;
            self.unseen = 0;
            self.mind = Mind::Greets(0.0);
        }
    }

    /// `PolymorphicAI.BecomeAlert`: enters `MentalState.Alerted` directly so
    /// `XenomorphAI.DoAlertedThink` hunts the nearest hero without a greeting delay.
    pub fn become_alert(&mut self, prey: Prey) {
        self.prey = prey;
        self.unseen = 0;
        self.mind = Mind::Hunts(None);
    }

    #[cfg(test)]
    pub fn is_hunting(&self) -> bool {
        matches!(
            self.mind,
            Mind::Greets(_) | Mind::Hunts(_) | Mind::Runs(..) | Mind::Rests(_) | Mind::Drops
        )
    }

    #[cfg(test)]
    pub fn is_coming(&self) -> bool {
        matches!(self.mind, Mind::Comes(..))
    }

    /// `XenomorphAI.HearSound` and `FacehuggerAI.HearSound`.
    pub fn hear(&mut self, sound: Vec2, (kind, feet): (MookKind, Vec2), mook: &Mook, seed: f32) {
        let near = ears(kind).unwrap_or_default() * 0.5;
        if (sound - feet).abs().cmplt(near).all() {
            self.alert(Prey {
                at: sound,
                is_hero: true,
            });
            return;
        }
        match &mut self.mind {
            Mind::Calm | Mind::Comes(..) => {
                self.mind = Mind::Wonders(crate::hearing::alien_doubts(sound, feet, seed), None);
            }
            Mind::Wonders(doubts, _) if mook.grounded => {
                doubts.follow(crate::pathing::cell_at(sound), seed);
            }
            Mind::Wonders(..) => {}
            _ if kind == MookKind::AlienFaceHugger => {}
            mind => {
                self.unseen = 0;
                let is_busy = match mind {
                    Mind::Greets(_) | Mind::Drops => true,
                    Mind::Turns(doubts) => doubts.turns(),
                    _ => false,
                };
                if !is_busy && is_behind(sound, feet, mook.facing) {
                    *mind = Mind::Turns(crate::hearing::turning_doubts(sound, feet, seed));
                }
            }
        }
    }

    /// `Alien.FallDamage`.
    pub(super) fn land(&mut self, kind: MookKind, fall_speed: f32, idle: &mut Idle) {
        let limit = if kind == MookKind::AlienMelter {
            MELTER_DEEP_FALL
        } else {
            DEEP_FALL
        };
        if fall_speed <= limit {
            return;
        }
        self.mind = match self.mind {
            Mind::Calm | Mind::Comes(..) => {
                idle.rest(LANDING_REST);
                Mind::Calm
            }
            Mind::Wonders(..) => Mind::Wonders(Doubts::pausing(LANDING_REST), None),
            _ => Mind::Rests(LANDING_REST),
        };
    }

    /// `AlienClimber.Damage`, and that of the small ones who hang.
    pub(super) fn feel(&mut self, mook: &mut Mook, hp: i32, falls: bool, dt: f32) {
        self.numb -= dt;
        self.rested += dt;
        let damage = std::mem::replace(&mut self.hp, hp) - hp;
        if damage <= 0 {
            return;
        }
        self.numb = 0.1 + 0.2 * damage as f32;
        if falls {
            mook.stun = mook.stun.max(FALL_STUN);
            if let Mind::Wonders(..) = self.mind {
                self.mind = Mind::Wonders(Doubts::pausing(FALL_REST), None);
            } else if !self.is_calm() {
                self.mind = Mind::Rests(FALL_REST);
            }
        }
    }

    /// Something else moves it. It goes on with a new thought.
    pub(super) fn pause(&mut self) {
        self.strike = 0.0;
        if matches!(self.mind, Mind::Hunts(_) | Mind::Runs(..)) {
            self.mind = Mind::Hunts(None);
        }
    }

    fn can_leap(&self, kind: MookKind) -> bool {
        kind == MookKind::AlienFaceHugger && self.rested >= LEAPS_EACH
    }

    /// `XenomorphAI.Update`: the prey is right before it.
    pub(super) fn attack(&mut self, me: &Me, facing: f32) {
        if self.can_leap(me.kind) {
            self.winds_up = true;
            self.mind = Mind::Rests(LEAP_TIME);
        } else {
            self.strike = LUNGE_TIME + BITE_TIME;
            self.mind = Mind::Runs(cell_at(me.feet).0 + RUNS_PAST * facing as i32, RUN_TIME);
        }
        self.rested = 0.0;
    }

    /// `DoAlertedThink`.
    pub(super) fn think(&mut self, me: &Me) -> Mind {
        let seen = me.sees();
        if let Some(prey) = seen {
            (self.prey, self.unseen) = (prey, 0);
            let way = prey.at - me.feet;
            if way.length() < NEAR {
                let col = cell_at(me.feet).0 + 2 * side_of(prey.at.x, me.feet.x) as i32;
                return Mind::Runs(col, RUN_TIME);
            }
            if me.place.grounded && way.x.abs() <= LEAPS_WITHIN && self.can_leap(me.kind) {
                self.winds_up = true;
                return Mind::Rests(LEAP_TIME);
            }
        } else {
            if self.prey.is_hero {
                let Some(hero) = me.prey.iter().find(|prey| prey.is_hero) else {
                    return Mind::Calm;
                };
                self.prey = *hero;
            }
            self.unseen += 1;
            if self.unseen > PATIENCE {
                return Mind::Calm;
            }
        }
        let goal = match seen {
            Some(prey) => me.goal_at(prey.at),
            None => cell_at(self.prey.at),
        };
        Mind::Hunts(Some(Errand::to(goal, me.nature.skills)))
    }

    /// `RunQueue` with a way to go. None: it is not on its way.
    pub(super) fn follow(&mut self, me: &Me, dt: f32) -> Option<Keys> {
        let Mind::Hunts(Some(errand)) = &mut self.mind else {
            return None;
        };
        let is_far = errand.end().distance(self.prey.at) > STRAYS;
        (!is_far).then(|| errand.keys(me.grid, &me.place, dt))?
    }

    /// The keys that it holds. It may turn round.
    pub(super) fn act(
        &mut self,
        me: &Me,
        idle: &mut Idle,
        facing: &mut f32,
        fb: &mut PlayerFeedback,
        (now, dt): (f32, f32),
    ) -> Keys {
        let mut keys = Keys::default();
        if me.sticks()
            && let Some(prey) = me.is_above()
        {
            (self.prey, self.mind) = (prey, Mind::Drops);
            emit_sfx(&mut fb.sfx, me.kind.voice(Sfx::HuggerDrop));
            return keys;
        }
        let looks_out = match self.mind {
            Mind::Calm => true,
            Mind::Comes(..) => me.place.grounded,
            Mind::Wonders(ref doubts, _) => me.place.grounded && doubts.goes(),
            _ => false,
        };
        if looks_out && let Some(prey) = me.notices() {
            self.alert(prey);
        }
        if !(self.is_calm() || matches!(self.mind, Mind::Drops))
            && self.rested > STRIKES_EACH
            && let Some(prey) = me.reaches()
        {
            self.prey = prey;
            self.attack(me, *facing);
            keys.leaps = self.strike > 0.0;
        }
        if !self.is_calm()
            && let Some(prey) = me.sees()
        {
            self.prey = prey;
        }
        let mut follows = false;
        let mut looks = false;
        match &mut self.mind {
            Mind::Calm if me.sticks() => {
                keys.turn(idle.step(dt, now, me.grid, me.kind, me.feet, facing));
            }
            Mind::Calm => {}
            Mind::Comes(errand, left) => {
                *left -= dt;
                let way = errand.keys(me.grid, &me.place, dt);
                if let Some(way) = way.filter(|_| *left > 0.0) {
                    (keys, follows) = (way, true);
                    keys.climb |= *left > COMING_TIME - FORCED_CLIMB;
                } else {
                    self.mind = Mind::Calm;
                }
            }
            Mind::Wonders(doubts, errand) => {
                if doubts.is_over() {
                    doubts.think(*facing, me.feet.x + now);
                }
                match doubts.step(dt) {
                    Some(Doubt::Ask) => ask(&mut fb.sfx, &mut fb.vfx, me.id, me.kind),
                    Some(Doubt::Face(side)) => *facing = side,
                    Some(Doubt::Look) => looks = true,
                    Some(Doubt::Go(cell)) => {
                        let way = errand
                            .get_or_insert_with(|| Errand::to(cell, me.nature.skills))
                            .keys(me.grid, &me.place, dt);
                        follows = way.is_some();
                        keys = way.unwrap_or_default();
                        if !follows {
                            doubts.arrive();
                            *errand = None;
                        }
                    }
                    _ => {}
                }
            }
            Mind::Turns(doubts) => {
                if let Some(Doubt::Face(side)) = doubts.step(dt) {
                    *facing = side;
                }
                if doubts.is_over() {
                    self.mind = Mind::Hunts(None);
                }
            }
            Mind::Greets(age) => {
                let has_greeted = *age >= GREETS_AT;
                *age += dt;
                if !has_greeted && *age >= GREETS_AT {
                    emit_sfx(&mut fb.sfx, me.kind.voice(Sfx::MookAlert));
                    let pos = me.feet + Vec2::new(0.0, 28.0);
                    emit_vfx(&mut fb.vfx, VfxEvent::AlertBubble { pos });
                    if me.kind == MookKind::AlienXenomorph {
                        let cry = Whisper::Around {
                            at: me.feet,
                            reach: CRY_REACH,
                        };
                        emit_whisper(&mut fb.whispers, cry);
                    }
                }
                if *age >= REACTS_AT {
                    *facing = side_of(self.prey.at.x, me.feet.x);
                    self.mind = Mind::Hunts(None);
                }
            }
            Mind::Hunts(_) => {
                let way = self.follow(me, dt).or_else(|| {
                    self.mind = self.think(me);
                    self.follow(me, dt)
                });
                follows = way.is_some();
                keys = way.unwrap_or_default();
            }
            Mind::Runs(col, left) => {
                let gap = *col as f32 * TILE - me.feet.x;
                *left -= dt;
                keys.turn(gap);
                if *left <= 0.0 || gap.abs() < HALF_WIDTH {
                    self.mind = Mind::Rests(RUN_REST);
                }
            }
            Mind::Rests(left) => {
                *left -= dt;
                if *left <= 0.0 {
                    self.mind = Mind::Hunts(None);
                }
            }
            Mind::Drops => {
                if me.place.grounded {
                    self.mind = Mind::Hunts(None);
                }
            }
        }
        if looks && let Some(prey) = me.notices() {
            self.alert(prey);
        }
        if self.winds_up {
            self.rested = 0.0;
            *facing = side_of(self.prey.at.x, me.feet.x);
        }
        if self.strike > 0.0 {
            // `RunJumpAttackingInput`.
            keys.turn(*facing);
            keys.jump = self.strike > BITE_TIME;
            self.strike -= dt;
        }
        if me.sticks() && !follows {
            (keys.up, keys.climb) = (true, true);
        }
        keys
    }
}
