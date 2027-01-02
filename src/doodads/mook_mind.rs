//! `PolymorphicAI` of the soldiers: a queue of actions, and a thought as soon as it
//! is empty. A soldier looks for the hero only when an action tells him to.

mod runners;
mod senses;

use std::collections::VecDeque;

use bevy::prelude::*;

pub(super) use self::senses::blind_wait;
use self::senses::{Class, EYES, is_open};
pub use self::senses::{Foe, Nature, Senses, Word};
use crate::hanging::{cell_of, chance};
use crate::hearing::{TURNS_AFTER, is_behind, side_of, turns_round};
use crate::idle::free_cells;
use crate::parallax::TILE;
use crate::pathing::{Cell, cell_at};
use crate::scenes::Deed;
#[cfg(test)]
use crate::terrain::TerrainGrid;

/// `patrolBlocksRadius`.
const PATROL: i32 = 2;
/// `minIdleWaitDuration`.
const SHORTEST_WAIT: f32 = 0.3;
/// `RunQueue`: `FacePoint` ends this late, how long he runs against a wall, and how
/// long he stays in one cell on his way.
const LOOKS_ON: f32 = 0.05;
const WALL_TIME: f32 = 0.3;
const SPOT_TIME: f32 = 2.0;
/// `DoIdleThink` of `SuicideAI`: the time of a cigarette.
const SMOKES: f32 = 1.5;

/// `MentalState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mood {
    #[default]
    Calm,
    Curious,
    Alert,
    Panicked,
    /// To a turkey or to a corpse.
    Attracted,
}

/// `EnemyActionType`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Wait(f32),
    Walk(Cell),
    /// To a column, for so long already.
    Face(i32, f32),
    Look,
    Ask,
    Greet,
    Laugh,
    Fire(f32),
    /// `PlaySpecialSound` of one who runs at the hero.
    Scream,
    /// `UseSpecial` of an undead bomber.
    Leap,
    /// `UseSpecial2`: a bomber smokes, for so long yet.
    Smoke(f32),
    CalmDown,
    /// `UndeadTrooperAI.FinishResurrecting`.
    Rise,
    /// `Mook.SetSpawnState`: he knows where the hero is.
    Rouse,
}

#[derive(Clone, Debug, Default)]
pub struct Mind {
    mood: Mood,
    /// `actionQueue`.
    steps: VecDeque<Step>,
    /// `availableGridPoints`: empty until he looks round where he is.
    cells: Vec<Cell>,
    /// `walkDirection`: where an alerted one looks for the hero. He may face the
    /// other way.
    side: f32,
    seen: Foe,
    /// `thoughtsSincePlayerSeen` and `suspciousThinkCount`.
    unseen: u8,
    looks: u8,
    /// `attackingDirection` of a big guy.
    aims: f32,
    /// The column of `attractPoint`.
    lure: i32,
    /// `timeStuckAgainstWall`, `timeOnSameSpot`, and the cell of it.
    at_wall: f32,
    on_spot: f32,
    cell: Cell,
    /// `suicideTimer` and `suicideDelay`: for how long his fuse has burnt.
    burnt: Option<f32>,
    /// `hasCharged`.
    has_screamed: bool,
    /// The keys that one who runs at the hero still holds in the air.
    course: f32,
    /// `fireDelay` and `holdFireTime` of a dog: the rest of his pounce.
    pounce: f32,
    rolls: u32,
    /// What he has just said.
    pub says: Option<Word>,
}

impl Mind {
    pub fn is_alert(&self) -> bool {
        self.mood == Mood::Alert
    }

    /// `MentalState.Suspicious`.
    pub fn is_curious(&self) -> bool {
        self.mood == Mood::Curious
    }

    /// `PolymorphicAI.GetPlayerRange`.
    pub fn knows_hero(&self) -> bool {
        self.seen_hero().is_some()
    }

    /// Where the hero is whom he has seen last.
    pub fn seen_hero(&self) -> Option<Vec2> {
        match self.seen {
            Foe::Hero(at) => Some(at),
            _ => None,
        }
    }

    /// `MentalState.Attracted`.
    pub fn is_attracted(&self) -> bool {
        self.mood == Mood::Attracted
    }

    /// One who enters the level alerted.
    pub fn roused() -> Self {
        Self {
            steps: [Step::Rouse].into(),
            ..default()
        }
    }

    /// Whether something waits in his queue.
    pub fn is_busy(&self) -> bool {
        !self.steps.is_empty()
    }

    /// `ReadyToThink`: a panic or a lure leads him.
    fn is_led(&self) -> bool {
        matches!(self.mood, Mood::Panicked | Mood::Attracted)
    }

    fn roll(&mut self, seed: f32) -> f32 {
        self.rolls = self.rolls.wrapping_add(1);
        chance(seed + self.rolls as f32 * 1.7)
    }

    fn random_side(&mut self, seed: f32) -> f32 {
        if self.roll(seed) > 0.5 { 1.0 } else { -1.0 }
    }

    /// `SetMentalState`.
    fn become_(&mut self, mood: Mood) {
        self.mood = mood;
        if mood == Mood::Curious {
            self.looks = 0;
        }
        if mood != Mood::Alert {
            self.aims = 0.0;
        }
    }

    /// `PolymorphicAI.Reassess`: he walks around the place where he is now.
    pub fn reassess(&mut self) {
        self.cells.clear();
    }

    /// `EnemyActionType.BecomeIdle`.
    fn calm_down(&mut self) {
        if self.mood != Mood::Calm {
            self.become_(Mood::Calm);
            self.reassess();
        }
        self.steps.clear();
    }

    /// `PolymorphicAI.FullyAlert` by something at `at`.
    pub fn alert(&mut self, nature: &Nature, feet: Vec2, at: Vec2, foe: Foe, seed: f32) {
        if self.is_led() || nature.class.charges() && self.is_alert() {
            return;
        }
        self.seen = foe;
        if self.mood != Mood::Alert {
            self.steps = [Step::Wait(0.2), Step::Greet, Step::Wait(nature.reaction)].into();
            // `HeroController.GetPlayerPosition`.
            let hero = match foe {
                Foe::Hero(at) => Some(at.x),
                Foe::Villager => Some(0.0),
                Foe::Alien | Foe::Nobody => None,
            };
            if let Some(x) = hero {
                self.side = side_of(x, feet.x);
                self.steps.push_back(Step::Face(cell_of(x), 0.0));
            } else {
                self.side = self.random_side(seed);
            }
            if nature.class.charges() {
                self.steps.push_back(Step::Scream);
            }
            self.become_(Mood::Alert);
        }
        if nature.class == Class::BigGuy {
            if foe.is_player() && (at.x - feet.x).abs() > 8.0 {
                self.aims = side_of(at.x, feet.x);
            }
            self.unseen = 0;
        }
    }

    /// `PolymorphicAI.HearSound`. Only a dog cares where the `hero` is.
    pub fn hear(
        &mut self,
        nature: &Nature,
        sound: Vec2,
        (feet, facing): (Vec2, f32),
        hero: Option<Vec2>,
        seed: f32,
    ) {
        if nature.class == Class::Dog {
            self.prick_up(nature, sound, feet, hero, seed);
            return;
        }
        if nature.class.charges() && self.is_alert() {
            return;
        }
        (self.unseen, self.looks) = (0, 0);
        let there = Step::Face(cell_of(sound.x), 0.0);
        let turns = |steps: &VecDeque<Step>| steps.iter().any(|s| matches!(s, Step::Face(..)));
        if self.mood == Mood::Calm {
            self.become_(Mood::Curious);
            self.steps.clear();
            if side_of(sound.x, feet.x) == facing {
                self.steps.push_back(Step::Look);
            }
            let wait = 0.2 + 0.9 * self.roll(seed);
            let steps = [Step::Wait(wait), Step::Ask, there, Step::Wait(0.4)];
            self.steps.extend(steps);
        } else if !self.is_led() && is_behind(sound, feet, facing) && !turns(&self.steps) {
            // `FaceDirectionWhileAlerted`.
            self.side = side_of(sound.x, feet.x);
            if nature.class == Class::BigGuy {
                self.aims = self.side;
            }
            let looks_for = nature.reaction * 0.3 + 0.1 + 0.4 * self.roll(seed);
            self.steps = [Step::Wait(TURNS_AFTER), there, Step::Wait(looks_for)].into();
        }
    }

    /// `PolymorphicAI.HearSilencedSound`.
    pub fn wonder(&mut self, seed: f32) {
        if self.is_led() || self.mood == Mood::Alert || self.steps.contains(&Step::Ask) {
            return;
        }
        let wait = Step::Wait(0.3 + 0.5 * self.roll(seed));
        self.steps = [Step::Wait(0.25), Step::Ask, wait].into();
    }

    /// `PolymorphicAI.Panic`.
    pub fn panic(&mut self, forgets: bool) {
        if self.mood != Mood::Panicked {
            self.become_(Mood::Panicked);
            self.steps.clear();
            if forgets {
                self.seen = Foe::Nobody;
            }
        }
    }

    /// `PolymorphicAI.Attract`.
    pub fn attract(&mut self, at: Vec2, seed: f32) {
        self.lure = cell_of(at.x);
        if self.mood != Mood::Attracted {
            self.become_(Mood::Attracted);
            self.seen = Foe::Nobody;
            self.steps = [Step::Wait(0.3 * self.roll(seed))].into();
        }
    }

    /// `StopPanicking`.
    pub fn recover(&mut self) {
        if self.mood == Mood::Panicked {
            self.steps.clear();
            self.become_(if self.seen == Foe::Nobody {
                Mood::Calm
            } else {
                Mood::Alert
            });
        }
    }

    /// `PolymorphicAI.Blind`.
    pub fn blind(&mut self, nature: &Nature, seed: f32) {
        self.become_(Mood::Alert);
        (self.seen, self.aims) = (Foe::Nobody, 0.0);
        self.steps = [Step::Wait(blind_wait(self.roll(seed)))].into();
        if nature.class.charges() {
            self.steps.push_back(Step::Scream);
        }
    }

    /// `StopBeingBlind`.
    pub fn open_eyes(&mut self) {
        if self.is_alert() {
            self.steps = [Step::CalmDown].into();
        }
    }

    /// `Mook.FallOnFace`.
    pub fn fall_on_face(&mut self) {
        self.reassess();
        self.become_(Mood::Calm);
        self.steps = [Step::Wait(0.5)].into();
    }

    /// `Mook.Land` of one who bounces.
    pub fn bounce(&mut self) {
        self.steps = [Step::Wait(0.5)].into();
    }

    /// `UndeadTrooper.FinishResurrecting`.
    pub fn rise(&mut self) {
        self.become_(Mood::Curious);
        self.steps = [Step::Rise].into();
    }

    /// `PolymorphicAI.FullyAlert` of one who hides, for the time after his leap.
    pub fn leap_out(&mut self, hero: Vec2, side: f32, wait: f32) {
        self.become_(Mood::Alert);
        (self.seen, self.side) = (Foe::Hero(hero), side);
        self.steps = [Step::Wait(wait)].into();
    }

    /// The end of a scene of the level: `BecomeAlert` or `BecomeIdle`.
    pub fn end_scene(&mut self, is_alerted: bool) {
        if is_alerted {
            self.become_(Mood::Alert);
        } else {
            self.calm_down();
        }
    }

    /// `PolymorphicAI.TryLaughAtDeadPlayer`. `turn` is the number of those who have
    /// laughed before him.
    pub fn mourn(&mut self, nature: &Nature, facing: f32, turn: Option<&mut u32>, seed: f32) {
        let is_lit = nature.fuse.is_some() && self.is_alert();
        if !matches!(self.seen, Foe::Hero(_)) || self.is_led() || is_lit {
            return;
        }
        let Some(turn) = turn.filter(|_| self.mood == Mood::Alert) else {
            self.steps.push_back(Step::CalmDown);
            return;
        };
        *turn += 1;
        if nature.class == Class::BigGuy && matches!(self.steps.front(), Some(Step::Fire(_))) {
            // `BecomeIdle` takes the laughter out of the queue again.
            self.steps.push_back(Step::CalmDown);
            return;
        }
        self.become_(Mood::Calm);
        let wait = 0.3 + 0.2 * self.roll(seed) + (*turn % 4) as f32 * 0.4;
        let laughs = [Step::Wait(wait), Step::Laugh, Step::Wait(0.8), Step::Look];
        self.steps = laughs.into();
        if self.roll(seed) > 0.5 {
            let wait = Step::Wait(0.3 + 0.5 * self.roll(seed));
            let back = Step::Face(self.cell.0 - facing as i32 * 6, 0.0);
            self.steps.extend([wait, back, Step::Look, Step::Wait(0.3)]);
        }
    }

    /// `PolymorphicAI.TryLooseSightOfPlayer`.
    pub fn lose_sight(&mut self, facing: f32, seed: f32) {
        if !matches!(self.seen, Foe::Hero(_)) {
            return;
        }
        self.seen = Foe::Nobody;
        if self.mood != Mood::Alert {
            return;
        }
        self.become_(Mood::Calm);
        self.steps = [
            Step::Wait(0.3 + 0.3 * self.roll(seed)),
            Step::Ask,
            Step::Wait(0.6),
            Step::Look,
            Step::Wait(0.1 + self.roll(seed)),
        ]
        .into();
        for (turn, side) in [-facing, facing, -facing, facing].into_iter().enumerate() {
            let there = Step::Face(self.cell.0 + side as i32 * 6, 0.0);
            let last = 0.4 + self.roll(seed);
            let wait = Step::Wait(if turn == 3 { 0.5 } else { last });
            self.steps.extend([there, Step::Look, wait]);
        }
    }

    /// `Update`, `GetInput`, and `RunQueue`: one action for each frame.
    pub fn step(&mut self, nature: &Nature, senses: &Senses, facing: f32, dt: f32) -> Deed {
        // `HeroController.GetPlayerPos`: he knows where that hero goes.
        if let Some(hero) = self.seen_hero().and_then(|at| senses.nearest_hero(at)) {
            self.seen = Foe::Hero(hero);
        }
        let mut deed = self.act(nature, senses, facing, dt * nature.pace);
        if nature.class.charges() {
            self.keep_course(nature, senses, &mut deed, dt);
        } else if nature.class == Class::Dog {
            self.run_pounce(facing, &mut deed, dt);
        }
        deed
    }

    fn act(&mut self, nature: &Nature, senses: &Senses, facing: f32, dt: f32) -> Deed {
        let here = cell_at(senses.feet);
        if self.cells.is_empty() {
            let cols = free_cells(senses.grid, here, PATROL, false);
            self.cells = cols.into_iter().map(|col| (col, here.1)).collect();
            self.cell = here;
        }
        if self.side == 0.0 {
            self.side = facing;
        }
        if self.steps.is_empty() {
            self.think(nature, senses, facing);
        }
        let mut deed = Deed::default();
        let Some(mut step) = self.steps.pop_front() else {
            return deed;
        };
        let is_done = match &mut step {
            Step::Wait(left) | Step::Smoke(left) => {
                *left -= dt;
                *left <= 0.0
            }
            Step::Fire(left) => {
                deed.fires = senses.stands;
                *left -= dt;
                *left <= 0.0
            }
            Step::Face(col, time) => {
                let side = (*col - here.0).signum() as f32;
                if senses.stands && side == -facing {
                    deed.side = side;
                }
                *time += dt;
                *time > LOOKS_ON
            }
            Step::Walk(cell) => {
                deed.side = self.go(cell.0, senses, facing);
                self.has_arrived(nature, *cell, senses, dt)
            }
            _ => true,
        };
        if !is_done {
            self.steps.push_front(step);
            return deed;
        }
        match step {
            Step::Look => self.look(nature, senses, facing),
            Step::Ask => self.says = Some(Word::Question),
            Step::Greet => self.says = Some(Word::Greeting),
            Step::Laugh => self.says = Some(Word::Laugh),
            Step::Scream => (self.says, self.has_screamed) = (Some(Word::Scream), true),
            Step::Leap => deed.leaps = senses.stands,
            Step::CalmDown => self.calm_down(),
            Step::Rise => deed.side = self.look_round(nature, senses, facing),
            Step::Rouse => {
                if let Some(hero) = senses.nearest_hero(senses.feet) {
                    self.alert(nature, senses.feet, hero, Foe::Hero(hero), senses.seed);
                    deed.side = if self.side == facing { 0.0 } else { self.side };
                }
            }
            _ => {}
        }
        deed
    }

    /// `RunMovementInput`.
    fn go(&mut self, col: i32, senses: &Senses, facing: f32) -> f32 {
        let way = col as f32 * TILE - senses.feet.x;
        let side = if senses.stands && way.abs() > 1.0 {
            way.signum()
        } else {
            0.0
        };
        self.side = if side == 0.0 { facing } else { side };
        side
    }

    /// `EnemyActionType.Move` of `RunQueue`: he is there, or he gives it up.
    fn has_arrived(&mut self, nature: &Nature, (col, row): Cell, senses: &Senses, dt: f32) -> bool {
        let here = cell_at(senses.feet);
        let on_any_row = matches!(nature.class, Class::Bomber | Class::Dog);
        let is_there = (col as f32 * TILE - senses.feet.x).abs() < nature.half_width
            && (on_any_row || here.1 == row);
        if is_there {
            (self.at_wall, self.on_spot) = (0.0, 0.0);
        }
        let mut gives_up = false;
        if self.is_blocked(nature, senses) {
            if nature.class == Class::Dog && self.is_open_above(senses, nature.half_width + 8.0) {
                // `JumpOverStep`.
                self.steps = self.pounces(nature, senses, self.side).into();
                return true;
            }
            self.at_wall += dt;
            if self.at_wall > WALL_TIME {
                (self.at_wall, gives_up) = (0.0, true);
            }
        }
        if here == self.cell {
            self.on_spot += dt;
            if self.on_spot > SPOT_TIME {
                (self.on_spot, gives_up) = (0.0, true);
            }
        } else {
            (self.cell, self.on_spot) = (here, 0.0);
        }
        is_there || gives_up
    }

    /// `IsBlockedForward`.
    fn is_blocked(&self, nature: &Nature, senses: &Senses) -> bool {
        !self.is_open_ahead(senses, EYES, nature.half_width + 5.0)
    }

    /// Whether his way is free at this height.
    fn is_open_ahead(&self, senses: &Senses, height: f32, reach: f32) -> bool {
        let from = senses.feet + Vec2::new(-3.0 * self.side, height);
        is_open(senses.grid, from, from + Vec2::X * self.side * reach)
    }

    /// `PolymorphicAI.LookForEnemy`.
    fn look(&mut self, nature: &Nature, senses: &Senses, side: f32) {
        let (feet, seed) = (senses.feet, senses.seed);
        if let Some(hero) = senses.hero_in_sight(side, nature.sight) {
            self.alert(nature, feet, hero, Foe::Hero(hero), seed);
        }
        if self.mood != Mood::Alert
            && let Some((foe, at)) = senses.other_in_sight(side, nature.sight)
        {
            self.alert(nature, feet, at, foe, seed);
        }
    }

    /// `UndeadTrooperAI.FinishResurrecting`: he looks to both sides. One who sees
    /// somebody turns his back on him at first.
    fn look_round(&mut self, nature: &Nature, senses: &Senses, facing: f32) -> f32 {
        self.look(nature, senses, facing);
        if self.is_alert() {
            self.side = -facing;
            return -facing;
        }
        self.look(nature, senses, -facing);
        if self.is_alert() {
            self.side = facing;
        } else {
            self.side = -facing;
            self.steps.extend([Step::Ask, Step::Wait(0.3)]);
        }
        0.0
    }

    /// `Think`.
    fn think(&mut self, nature: &Nature, senses: &Senses, facing: f32) {
        match (self.mood, nature.class) {
            (Mood::Alert, Class::Trooper) => self.fight_as_trooper(nature, senses, facing),
            (Mood::Alert, Class::Bazooka) => self.fight_with_bazooka(nature, senses),
            (Mood::Alert, Class::BigGuy) => self.fight_as_big_guy(nature, senses, facing),
            (Mood::Alert, Class::Plain) => self.fight(nature, senses),
            (Mood::Alert, Class::Dog) => self.hunt(nature, senses, facing),
            (Mood::Alert, _) => self.charge(nature, senses),
            (Mood::Attracted, Class::Dog) => self.steps.push_back(Step::CalmDown),
            (Mood::Curious, _) => self.doubt(senses, facing),
            (Mood::Attracted, _) => self.follow_lure(senses),
            _ => self.idle(nature, senses, facing),
        }
    }

    /// `DoIdleThink`.
    fn idle(&mut self, nature: &Nature, senses: &Senses, facing: f32) {
        let seed = senses.seed;
        let here = cell_at(senses.feet);
        let others: Vec<Cell> = self.cells.iter().copied().filter(|c| *c != here).collect();
        let back = Step::Face(here.0 - facing as i32 * 2, 0.0);
        // `alwaysLookAround`: he turns back before a wait and after a walk.
        let looks_back = nature.class == Class::BigGuy;
        let mut round = 0;
        while round < 3 + (self.roll(seed) * 3.0) as u32 {
            round += 1;
            let mut wait = || {
                let more = (nature.longest_wait - SHORTEST_WAIT) * self.roll(seed);
                Step::Wait(SHORTEST_WAIT + more)
            };
            let (first, second, third) = (wait(), wait(), wait());
            if self.roll(seed) > 0.5 {
                // `GetNewGridPoint`.
                let i = (self.roll(seed) * others.len() as f32) as usize;
                let cell = others.get(i).copied().unwrap_or(here);
                self.steps.push_back(Step::Walk(cell));
                if looks_back && side_of(cell.0 as f32, here.0 as f32) == facing {
                    self.steps.extend([second, Step::Look, back, third]);
                }
            } else {
                if looks_back {
                    self.steps.push_back(back);
                }
                self.steps.push_back(first);
            }
            self.steps.push_back(Step::Look);
        }
        if matches!(nature.class, Class::Skinless | Class::Bomber) && self.roll(seed) < 0.2 {
            self.steps.push_back(Step::Smoke(SMOKES));
        }
    }

    /// `DoAttractedThink`.
    fn follow_lure(&mut self, senses: &Senses) {
        let (col, row) = cell_at(senses.feet);
        let side = if self.lure < col { -1 } else { 1 };
        if self.roll(senses.seed) < 0.7 {
            self.steps.push_back(Step::Ask);
        }
        let way = side * (2 + i32::from(self.roll(senses.seed) >= 0.5));
        let walk = Step::Walk((col + way, row));
        let steps = [Step::Wait(0.3), walk, Step::CalmDown];
        self.steps.extend(steps);
    }

    /// `DoSuspiciousThink`.
    fn doubt(&mut self, senses: &Senses, facing: f32) {
        self.steps.extend([Step::Wait(0.3), Step::Look]);
        let seed = self.roll(senses.seed);
        if turns_round(&mut self.looks, seed) {
            let back = cell_of(senses.feet.x) - facing as i32 * 2;
            self.steps.push_back(Step::Face(back, 0.0));
        }
        self.steps.push_back(Step::Wait(0.3));
    }

    /// `HeroController.CanSeePlayer` or `Map.CanSeeNPCEnemyUnit`, after whom he has
    /// noticed.
    fn sees_foe(&mut self, nature: &Nature, senses: &Senses) -> bool {
        if !self.seen.is_player() {
            let Some((foe, _)) = senses.other_in_sight(self.side, nature.sight) else {
                return false;
            };
            self.seen = foe;
            if !foe.is_player() {
                return true;
            }
        }
        self.sees_hero(nature, senses)
    }

    fn sees_hero(&mut self, nature: &Nature, senses: &Senses) -> bool {
        let hero = senses.hero_in_sight(self.side, nature.sight);
        if let Some(hero) = hero {
            self.seen = Foe::Hero(hero);
        }
        hero.is_some()
    }

    /// `HeroController.IsPlayerThisWay`: the way to the hero if he is on that side.
    fn way_to_hero(&self, senses: &Senses) -> Option<Vec2> {
        let hero = senses.nearest_hero(self.seen_hero()?)?;
        let way = hero - senses.feet;
        (side_of(way.x, 0.0) == self.side).then_some(way)
    }

    /// The three chances to go to the next cell after an attack.
    fn advance(&mut self, class: Class, senses: &Senses) {
        let (col, row) = cell_at(senses.feet);
        let next = (col + self.side as i32, row);
        let goes_anywhere = class == Class::Plain && senses.is_blind;
        for _ in 0..3 {
            if self.roll(senses.seed) > 0.7 && (goes_anywhere || self.cells.contains(&next)) {
                if class == Class::Trooper {
                    self.steps.push_back(Step::Wait(0.2));
                }
                self.steps.extend([Step::Walk(next), Step::Wait(0.4)]);
            } else if self.roll(senses.seed) <= 0.5
                || matches!(self.steps.back(), Some(Step::Fire(_)))
            {
                self.steps.push_back(Step::Wait(0.4));
            }
        }
    }

    /// `MookTrooperAI.DoAlertedThink`.
    fn fight_as_trooper(&mut self, nature: &Nature, senses: &Senses, facing: f32) {
        let seed = senses.seed;
        if senses.is_blind {
            // He turns from every player before him, seen or not.
            let is_before_him = |hero: &Vec2| side_of(hero.x, senses.feet.x) == facing;
            if senses.heroes.iter().any(is_before_him) {
                self.side = -self.side;
            }
        } else if !self.sees_hero(nature, senses) {
            self.unseen = self.unseen.saturating_add(1);
            if self.unseen > 2 {
                self.side = self.random_side(seed);
            }
        } else {
            self.unseen = 0;
            if self.way_to_hero(senses).is_none() {
                self.side = -self.side;
                let (col, row) = cell_at(senses.feet);
                let next = Step::Walk((col + self.side as i32, row));
                self.steps.extend([next, Step::Wait(nature.reaction)]);
            }
        }
        self.steps.push_back(Step::Fire(nature.attack));
        if self.unseen > 1
            && self.roll(seed) > 0.7
            && (self.way_to_hero(senses)).is_some_and(|way| way.y.abs() < 36.0)
        {
            let again = [Step::Wait(0.27), Step::Fire(nature.attack)];
            self.steps.extend(again);
        }
        self.advance(nature.class, senses);
        self.steps.push_back(Step::Wait(nature.pause));
    }

    /// `MookBazookaAi.DoAlertedThink`.
    fn fight_with_bazooka(&mut self, nature: &Nature, senses: &Senses) {
        if self.sees_hero(nature, senses) {
            self.unseen = 0;
        } else {
            self.unseen += 1;
            if self.unseen > 1 {
                self.become_(Mood::Curious);
                self.steps.push_back(Step::Wait(0.5));
                self.says = Some(Word::Question);
                self.unseen = 0;
            }
        }
        if self.is_alert() {
            let half = Step::Wait(nature.pause * 0.5);
            self.steps.extend([half, Step::Fire(nature.attack), half]);
        }
        self.advance(nature.class, senses);
    }

    /// `BigGuyAI.DoAlertedThink`.
    fn fight_as_big_guy(&mut self, nature: &Nature, senses: &Senses, facing: f32) {
        if self.aims == -facing {
            let back = Step::Face(self.cell.0 - facing as i32 * 6, 0.0);
            self.steps.extend([back, Step::Wait(nature.reaction)]);
        }
        self.steps.push_back(Step::Fire(nature.attack));
        if self.sees_foe(nature, senses) {
            (self.unseen, self.aims) = (0, self.side);
        } else {
            self.count_unseen(senses);
        }
        let waits = [Step::Wait(0.4), Step::Wait(nature.pause)];
        self.steps.extend(waits);
    }

    /// `PolymorphicAI.DoAlertedThink`.
    fn fight(&mut self, nature: &Nature, senses: &Senses) {
        self.steps.push_back(Step::Fire(nature.attack));
        if self.sees_foe(nature, senses) {
            self.unseen = 0;
        } else {
            self.count_unseen(senses);
        }
        self.advance(nature.class, senses);
        self.steps.push_back(Step::Wait(nature.pause));
    }

    /// One more thought without a foe in sight. After six of them he calms down.
    fn count_unseen(&mut self, senses: &Senses) {
        self.unseen = self.unseen.saturating_add(1);
        if self.unseen > 2 {
            self.side = self.random_side(senses.seed);
            self.aims = 0.0;
        }
        if self.unseen > 6 {
            self.steps.push_back(Step::CalmDown);
        }
    }
}

#[cfg(test)]
mod tests;
