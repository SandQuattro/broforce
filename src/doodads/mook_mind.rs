//! `PolymorphicAI` of the soldiers: a queue of actions, and a thought as soon as it
//! is empty. A soldier looks for the hero only when an action tells him to.

mod runners;

use std::collections::VecDeque;

use bevy::prelude::*;

use super::mook_kinds::MookKind;
use crate::doors::{HALF_WIDTH, door_on_way};
use crate::hanging::{cell_of, chance};
use crate::hearing::{TURNS_AFTER, is_behind, side_of, turns_round};
use crate::idle::free_cells;
use crate::parallax::TILE;
use crate::pathing::{Cell, cell_at};
use crate::scenes::Deed;
use crate::terrain::{TerrainGrid, sweep_solid_centered};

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
/// `CanSeePlayer`: the eyes over the feet, how much nearer to him his sight begins,
/// and how far above the feet its middle is.
const EYES: f32 = 6.0;
const BESIDE: f32 = 5.0;
const SIGHT_MIDDLE: f32 = 10.0;

/// `DoAlertedThink` of his `PolymorphicAI`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Trooper,
    /// `MookBazookaAi`, which the grenadier has, too.
    Bazooka,
    BigGuy,
    /// `PolymorphicAI` itself.
    Plain,
    /// `SkinlessMookAI`, `SuicideAI`, and `UndeadSuicideAI`: they run at the hero.
    Skinless,
    Bomber,
    UndeadBomber,
    /// `DogAI`.
    Dog,
}

/// The numbers of his prefab.
#[derive(Clone, Copy, Debug)]
pub struct Nature {
    class: Class,
    /// `sightRangeX` and `sightRangeY`.
    sight: Vec2,
    /// `attackTime`, `sightDelay`, and `delayBetweenFiring`.
    attack: f32,
    reaction: f32,
    pause: f32,
    /// `maxIdleWaitDuration`.
    longest_wait: f32,
    /// `HalfWidth`.
    half_width: f32,
    /// `suicideTimer`.
    fuse: Option<f32>,
    /// `PolymorphicAI.Update`: how fast his time goes.
    pace: f32,
}

impl Nature {
    /// None: he does not think with a [`Mind`].
    pub fn of(kind: MookKind, is_hard: bool) -> Option<Self> {
        let (class, sight_y, [mut attack, reaction, mut pause]) = match kind {
            MookKind::Regular | MookKind::Undead => (Class::Trooper, 20.0, [0.06, 1.66, 1.78]),
            MookKind::Jetpack => (Class::Trooper, 48.0, [0.06, 0.6, 0.33]),
            MookKind::Bazooka => (Class::Bazooka, 64.0, [0.3, 1.66, 1.76]),
            MookKind::Grenadier => (Class::Bazooka, 64.0, [0.5, 0.5, 1.25]),
            MookKind::BigGuy => (Class::BigGuy, 20.0, [1.2, 0.667, 1.8]),
            MookKind::RiotShield => (Class::Plain, 20.0, [7.0, 0.55, 1.25]),
            MookKind::Skinless => (Class::Skinless, 20.0, [0.06, 1.66, 1.78]),
            MookKind::Suicide => (Class::Bomber, 20.0, [7.0, 0.55, 1.25]),
            MookKind::SuicideBig => (Class::Bomber, 20.0, [1.2, 0.5, 1.8]),
            MookKind::UndeadBomber => (Class::UndeadBomber, 20.0, [7.0, 0.55, 1.25]),
            MookKind::Dog | MookKind::MegaDog | MookKind::HellDog => {
                (Class::Dog, 20.0, [0.1, 0.22, 1.1])
            }
            _ => return None,
        };
        if is_hard && class == Class::BigGuy {
            (attack, pause) = (attack * 2.0, pause * 1.5);
        }
        Some(Self {
            class,
            sight: Vec2::new(300.0, sight_y),
            attack,
            reaction,
            pause,
            longest_wait: if class == Class::BigGuy || kind == MookKind::SuicideBig {
                0.8
            } else {
                1.0
            },
            half_width: match kind {
                MookKind::Suicide => 4.0,
                MookKind::SuicideBig => 6.0,
                MookKind::MegaDog => 10.0,
                _ => HALF_WIDTH,
            },
            fuse: match class {
                Class::Bomber => Some(4.0),
                Class::UndeadBomber => Some(8.0),
                _ => None,
            },
            pace: if is_hard { 2.5 } else { 1.0 },
        })
    }

    /// Whether he shoots when he fires. A dog bites, a bomber blows himself up, and
    /// `UseFire` of the others is empty.
    pub fn has_gun(&self) -> bool {
        matches!(self.class, Class::Trooper | Class::Bazooka | Class::BigGuy)
    }
}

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

/// Whom he has noticed (`seenEnemyNum`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Foe {
    #[default]
    Nobody,
    Alien,
    /// He gets the number of a player who does not exist.
    Villager,
    /// The hero or his hologram, and the place.
    Hero(Vec2),
}

impl Foe {
    /// `seenEnemyNum >= 0`.
    fn is_player(self) -> bool {
        matches!(self, Self::Villager | Self::Hero(_))
    }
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

/// What he says, with the bubble over him.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Greeting,
    Question,
    Laugh,
    Scream,
    /// Only the bubble.
    Start,
}

/// How long a blinded one does nothing (`PolymorphicAI.Blind`).
pub(super) fn blind_wait(chance: f32) -> f32 {
    1.0 + 0.85 * chance
}

/// What a soldier can see and where he stands.
pub struct Senses<'a> {
    pub grid: &'a TerrainGrid,
    pub feet: Vec2,
    /// On the ground or on his jetpack.
    pub stands: bool,
    /// The feet of the hero, and then of his holograms.
    pub heroes: &'a [Vec2],
    /// The others whom he fights, and the points of them at which he looks.
    pub others: &'a [(Foe, Vec2)],
    /// `Map.IsEnemyUnitNearby`: one of them is next to him.
    pub is_touched: bool,
    /// `blindTime`: he does not see the hero.
    pub is_blind: bool,
    pub seed: f32,
}

/// Whether neither ground nor a closed door is between two points.
fn is_open(grid: &TerrainGrid, from: Vec2, to: Vec2) -> bool {
    !sweep_solid_centered(grid, from, to, Vec2::splat(0.1)) && door_on_way(grid, from, to).is_none()
}

impl Senses<'_> {
    /// `HeroController.CanSeePlayer`. Without a side (0) he sees to both.
    fn hero_in_sight(&self, side: f32, sight: Vec2) -> Option<Vec2> {
        let eyes = self.feet + Vec2::Y * EYES;
        let is_seen = |hero: &Vec2| {
            let way = *hero - self.feet;
            let gap = way + Vec2::new(side * BESIDE, -SIGHT_MIDDLE);
            let reach = way.clamp_length_max((way.length() - 6.0).max(0.0));
            (side == 0.0 || side_of(gap.x, 0.0) == side)
                && gap.abs().cmple(sight).all()
                && is_open(self.grid, eyes, eyes + reach)
        };
        let seen = self.heroes.iter().copied().filter(is_seen);
        seen.min_by(|a, b| {
            let [a, b] = [a, b].map(|hero| (hero.x - self.feet.x).abs());
            a.total_cmp(&b)
        })
    }

    /// `Map.CanSeeNPCEnemyUnit`.
    fn other_in_sight(&self, side: f32, sight: Vec2) -> Option<(Foe, Vec2)> {
        let eyes = self.feet + Vec2::Y * 8.0;
        self.others.iter().copied().find(|&(_, at)| {
            let gap = at - self.feet;
            side_of(gap.x, 0.0) == side
                && gap.abs().cmplt(sight).all()
                && is_open(self.grid, eyes, eyes + gap)
        })
    }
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
        matches!(self.seen, Foe::Hero(_))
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
                if let Some(&hero) = senses.heroes.first() {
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
        let hero = *senses.heroes.first()?;
        let way = hero - senses.feet;
        let knows = matches!(self.seen, Foe::Hero(_));
        (knows && side_of(way.x, 0.0) == self.side).then_some(way)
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
            if senses.heroes.first().is_some_and(is_before_him) {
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
mod tests {
    use super::*;
    use crate::doodads::MookKind::*;

    pub const DT: f32 = 1.0 / 60.0;
    pub const POST: Vec2 = Vec2::new(20.0 * TILE, 8.0);
    const SOLDIERS: [MookKind; 7] = [
        Regular, Undead, Bazooka, Grenadier, Jetpack, RiotShield, BigGuy,
    ];

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Event {
        Says(Word),
        /// He presses the trigger, and lets it go.
        Fires,
        Rests,
        Leaps,
        Turns(f32),
    }

    /// One soldier on a long floor.
    pub struct Stage {
        pub grid: TerrainGrid,
        pub nature: Nature,
        pub mind: Mind,
        pub feet: Vec2,
        pub facing: f32,
        pub heroes: Vec<Vec2>,
        pub others: Vec<(Foe, Vec2)>,
        pub time: f32,
        fires: bool,
        pub flies: bool,
        pub is_touched: bool,
        pub is_blind: bool,
    }

    impl Stage {
        pub fn new(kind: MookKind) -> Self {
            let mut cells = vec![vec![0; 60]; 12];
            cells[0].fill(1);
            Self {
                grid: TerrainGrid {
                    width: 60,
                    height: 12,
                    back: vec![vec![0; 60]; 12],
                    cells,
                    ..default()
                },
                nature: Nature::of(kind, false).unwrap(),
                mind: Mind::default(),
                feet: POST,
                facing: 1.0,
                heroes: vec![],
                others: vec![],
                time: 0.0,
                fires: false,
                flies: false,
                is_touched: false,
                is_blind: false,
            }
        }

        pub fn with_hero(kind: MookKind, dx: f32) -> Self {
            let mut stage = Self::new(kind);
            stage.heroes.push(POST + Vec2::X * dx);
            stage
        }

        pub fn alert(&mut self) {
            let hero = self.heroes[0];
            let (feet, seed) = (self.feet, self.time);
            self.mind
                .alert(&self.nature, feet, hero, Foe::Hero(hero), seed);
        }

        pub fn blind(&mut self) {
            self.is_blind = true;
            self.mind.blind(&self.nature, self.time);
        }

        pub fn hear(&mut self, sound: Vec2) {
            let (place, hero) = ((self.feet, self.facing), self.heroes.first().copied());
            self.mind.hear(&self.nature, sound, place, hero, 0.3);
        }

        pub fn senses(&self) -> Senses<'_> {
            Senses {
                grid: &self.grid,
                feet: self.feet,
                stands: !self.flies,
                heroes: &self.heroes,
                others: &self.others,
                is_touched: self.is_touched,
                is_blind: self.is_blind,
                seed: self.time,
            }
        }

        pub fn step(&mut self) -> Vec<Event> {
            let mut mind = std::mem::take(&mut self.mind);
            let deed = mind.step(&self.nature, &self.senses(), self.facing, DT);
            self.mind = mind;
            let mut events: Vec<_> = self.mind.says.take().map(Event::Says).into_iter().collect();
            if deed.fires != self.fires {
                self.fires = deed.fires;
                events.push(if deed.fires {
                    Event::Fires
                } else {
                    Event::Rests
                });
            }
            if deed.leaps {
                events.push(Event::Leaps);
            }
            if deed.side == -self.facing {
                self.facing = deed.side;
                events.push(Event::Turns(deed.side));
            }
            let next = self.feet + Vec2::X * deed.side * 70.0 * DT;
            if !self.grid.is_solid(cell_of(next.x + deed.side * 5.0), 1) {
                self.feet = next;
            }
            self.time += DT;
            events
        }

        /// What happens within `seconds`, with the time of it.
        pub fn run(&mut self, seconds: f32) -> Vec<(f32, Event)> {
            let end = self.time + seconds;
            let start = self.time;
            let mut all = vec![];
            while self.time < end {
                let at = self.time - start;
                all.extend(self.step().into_iter().map(|event| (at, event)));
            }
            all
        }

        /// The time of the first such event within ten seconds.
        pub fn first(&mut self, wanted: Event) -> Option<f32> {
            let events = self.run(10.0);
            events.iter().find(|(_, e)| *e == wanted).map(|(at, _)| *at)
        }
    }

    pub fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.06
    }

    /// The thoughts of a calm one in the middle of the floor.
    pub fn idle_thoughts(kind: MookKind) -> Vec<Vec<Step>> {
        let mut stage = Stage::new(kind);
        stage.step();
        (0..300)
            .map(|i| {
                stage.time = i as f32 * 0.7;
                let mut mind = std::mem::take(&mut stage.mind);
                mind.steps.clear();
                mind.idle(&stage.nature, &stage.senses(), 1.0);
                stage.mind = mind;
                stage.mind.steps.iter().copied().collect()
            })
            .collect()
    }

    #[test]
    fn a_calm_one_waits_walks_and_looks_after_each() {
        for kind in SOLDIERS {
            let longest = if kind == BigGuy { 0.8 } else { 1.0 };
            let (mut waits, mut cols, mut lengths) = (vec![], vec![], vec![]);
            for thought in idle_thoughts(kind) {
                let looks = thought.iter().filter(|s| **s == Step::Look).count();
                assert_eq!(thought.last(), Some(&Step::Look), "{kind:?}");
                lengths.push(looks);
                for step in thought {
                    match step {
                        Step::Wait(time) => waits.push(time),
                        Step::Walk((col, row)) => {
                            assert_eq!(row, 1);
                            cols.push(col);
                        }
                        _ => {}
                    }
                }
            }
            waits.sort_by(f32::total_cmp);
            assert!((0.3..0.32).contains(&waits[0]), "{kind:?}");
            let last = waits[waits.len() - 1];
            assert!((longest - 0.02..=longest).contains(&last), "{kind:?}");
            cols.sort();
            cols.dedup();
            assert_eq!(cols, [18, 19, 21, 22], "{kind:?}");
            assert!(lengths.contains(&3), "{kind:?}");
        }
    }

    /// `alwaysLookAround`.
    #[test]
    fn only_a_big_guy_looks_back() {
        for thought in idle_thoughts(Regular) {
            assert!(!thought.iter().any(|step| matches!(step, Step::Face(..))));
        }
        for thought in idle_thoughts(BigGuy) {
            let is_back = |step: &Step| *step == Step::Face(18, 0.0);
            for (i, step) in thought.iter().enumerate() {
                match step {
                    Step::Walk((21 | 22, _)) => {
                        let next = &thought[i + 1..i + 5];
                        assert!(matches!(
                            next,
                            [Step::Wait(_), Step::Look, back, Step::Wait(_)] if is_back(back)
                        ));
                    }
                    Step::Face(..) => assert!(is_back(step)),
                    _ => {}
                }
            }
        }
    }

    /// `HeroController.CanSeePlayer`.
    #[test]
    fn he_sees_only_what_is_in_front_of_him() {
        for (kind, dx, dy, sees) in [
            (Regular, 295.0, 0.0, true),
            (Regular, 296.0, 0.0, false),
            (Regular, -5.0, 0.0, true),
            (Regular, -6.0, 0.0, false),
            (Regular, 100.0, 30.0, true),
            (Regular, 100.0, 31.0, false),
            (Regular, 100.0, -11.0, false),
            (Jetpack, 100.0, 58.0, true),
            (Jetpack, 100.0, 59.0, false),
            (Bazooka, 100.0, 74.0, true),
            (Grenadier, 100.0, 75.0, false),
        ] {
            let mut stage = Stage::new(kind);
            // His own cell is free, and the floor does not hide a lower hero.
            stage.grid.cells[0].fill(0);
            stage.feet.y = 72.0;
            stage.heroes = vec![stage.feet + Vec2::new(dx, dy)];
            let seen = stage.senses().hero_in_sight(1.0, stage.nature.sight);
            assert_eq!(seen.is_some(), sees, "{kind:?} {dx} {dy}");
        }
        let mut stage = Stage::with_hero(Regular, 100.0);
        let sight = stage.nature.sight;
        assert!(stage.senses().hero_in_sight(1.0, sight).is_some());
        assert!(stage.senses().hero_in_sight(-1.0, sight).is_none());
        stage.grid.cells[1][23] = 1;
        assert!(stage.senses().hero_in_sight(1.0, sight).is_none(), "a wall");
        stage.grid.cells[1][23] = 0;
        let door = Rect::new(364.0, 8.0, 370.0, 40.0);
        stage.grid.barriers.push(door);
        assert!(stage.senses().hero_in_sight(1.0, sight).is_none(), "a door");
        // The nearest one.
        stage.grid.barriers.clear();
        stage.heroes.push(POST + Vec2::X * 40.0);
        let seen = stage.senses().hero_in_sight(1.0, sight);
        assert_eq!(seen, Some(stage.heroes[1]));
    }

    /// `Map.CanSeeNPCEnemyUnit`.
    #[test]
    fn he_sees_the_others_whom_he_fights() {
        let mut stage = Stage::new(Regular);
        for (dx, dy, sees) in [
            (299.0, 9.0, true),
            (300.0, 9.0, false),
            (-1.0, 9.0, false),
            (100.0, 19.0, true),
            (100.0, 20.0, false),
        ] {
            stage.others = vec![(Foe::Alien, POST + Vec2::new(dx, dy))];
            let seen = stage.senses().other_in_sight(1.0, stage.nature.sight);
            assert_eq!(seen.is_some(), sees, "{dx} {dy}");
        }
        stage.others = vec![(Foe::Alien, POST + Vec2::new(100.0, 9.0))];
        stage.grid.cells[1][23] = 1;
        assert!(
            stage
                .senses()
                .other_in_sight(1.0, stage.nature.sight)
                .is_none()
        );
    }

    /// `sightDelay` after the greeting, then the shot.
    #[test]
    fn he_greets_the_hero_and_shoots_after_his_reaction_time() {
        for (kind, shoots) in [
            (Regular, 1.91),
            (Undead, 1.91),
            (Jetpack, 0.85),
            // They wait for a half of their pause first.
            (Bazooka, 2.79),
            (Grenadier, 1.375),
            (BigGuy, 0.917),
            (RiotShield, 0.8),
        ] {
            let mut stage = Stage::with_hero(kind, 100.0);
            stage.mind.steps = [Step::Look].into();
            stage.step();
            assert!(stage.mind.is_alert(), "{kind:?}");
            let events = stage.run(4.0);
            let (greets, fires) = (events[0], events[1]);
            assert_eq!(greets.1, Event::Says(Word::Greeting), "{kind:?}");
            assert!(near(greets.0, 0.2), "{kind:?}: {}", greets.0);
            assert_eq!(fires.1, Event::Fires, "{kind:?}");
            assert!(near(fires.0, shoots), "{kind:?}: {}", fires.0);
        }
    }

    /// `Mook.SetSpawnState`.
    #[test]
    fn one_who_comes_alerted_knows_where_the_hero_is() {
        for (hero, is_alert, facing) in [
            (Some(-500.0), true, -1.0),
            (Some(500.0), true, 1.0),
            (None, false, 1.0),
        ] {
            let mut stage = Stage::new(Regular);
            stage.heroes.extend(hero.map(|dx| POST + Vec2::X * dx));
            stage.mind = Mind::roused();
            assert!(stage.mind.is_busy());
            stage.step();
            assert_eq!(stage.mind.is_alert(), is_alert, "{hero:?}");
            assert_eq!(stage.facing, facing, "{hero:?}");
        }
    }

    /// `attackTime` and `delayBetweenFiring`.
    #[test]
    fn he_pauses_between_his_attacks() {
        for (kind, holds, shortest) in [
            (Regular, 0.06, 1.78 + 0.4),
            (Jetpack, 0.06, 0.33 + 0.4),
            (Bazooka, 0.3, 1.76),
            (Grenadier, 0.5, 1.25),
            (BigGuy, 1.2, 2.2),
            (RiotShield, 7.0, 1.25 + 0.4),
        ] {
            let mut stage = Stage::with_hero(kind, 200.0);
            stage.alert();
            let events = stage.run(60.0);
            let shots: Vec<_> = (events.iter())
                .filter(|(_, e)| matches!(e, Event::Fires | Event::Rests))
                .map(|(at, _)| *at)
                .collect();
            let held = shots.as_chunks::<2>().0.iter().map(|two| two[1] - two[0]);
            assert!(held.clone().count() > 4, "{kind:?}");
            assert!(held.clone().all(|time| near(time, holds)), "{kind:?}");
            let pauses = shots[1..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|two| two[1] - two[0]);
            let least = pauses.fold(f32::MAX, f32::min);
            assert!(
                (shortest - 0.05..shortest + 0.5).contains(&least),
                "{kind:?}: {least}"
            );
        }
    }

    /// `HearSound` of a calm one.
    #[test]
    fn a_sound_makes_a_calm_one_ask_and_turn_to_it() {
        let mut stage = Stage::new(Regular);
        let sound = POST - Vec2::X * 40.0;
        stage.hear(sound);
        assert!(stage.mind.is_curious());
        let events = stage.run(1.3);
        let [(asks, said), (turns, turned)] = events[..] else {
            panic!("{events:?}");
        };
        assert_eq!(
            (said, turned),
            (Event::Says(Word::Question), Event::Turns(-1.0))
        );
        assert!((0.19..1.12).contains(&asks) && near(turns, asks));
        // He stays curious and stands still.
        stage.run(20.0);
        assert!(stage.mind.is_curious());
        assert!((stage.feet.x - POST.x).abs() < 10.0);
    }

    #[test]
    fn a_sound_in_front_of_a_calm_one_makes_him_look_at_once() {
        for (dx, sees) in [(40.0, true), (-40.0, false)] {
            let mut stage = Stage::with_hero(Regular, 100.0);
            let sound = POST + Vec2::X * dx;
            stage.hear(sound);
            stage.step();
            assert_eq!(stage.mind.is_alert(), sees, "{dx}");
        }
    }

    /// `FaceDirectionWhileAlerted`.
    #[test]
    fn an_alerted_one_turns_only_to_a_sound_behind_him() {
        for (dx, turns) in [(-40.0, true), (-12.0, false), (40.0, false)] {
            let mut stage = Stage::with_hero(Regular, 100.0);
            stage.alert();
            stage.run(2.2);
            let sound = POST + Vec2::X * dx;
            stage.hear(sound);
            let turned =
                stage.run(0.5).contains(&(0.0, Event::Turns(-1.0))) || stage.facing == -1.0;
            assert_eq!(turned, turns, "{dx}");
            assert_eq!(stage.mind.side, if turns { -1.0 } else { 1.0 }, "{dx}");
        }
    }

    #[test]
    fn more_noise_does_not_keep_him_from_turning_to_it() {
        let mut stage = Stage::with_hero(Regular, 100.0);
        stage.alert();
        stage.run(2.2);
        let sound = POST - Vec2::X * 40.0;
        for _ in 0..3 {
            stage.hear(sound);
            stage.run(0.2);
        }
        assert_eq!(stage.facing, -1.0);
    }

    /// `HearSilencedSound`.
    #[test]
    fn a_silent_blow_makes_only_a_calm_one_wonder() {
        let mut stage = Stage::with_hero(Regular, 100.0);
        stage.heroes.clear();
        stage.mind.wonder(0.4);
        let steps = stage.mind.steps.clone();
        stage.mind.wonder(0.7);
        assert_eq!(stage.mind.steps, steps, "he wonders already");
        assert!(near(
            stage.first(Event::Says(Word::Question)).unwrap(),
            0.25
        ));
        stage.heroes.push(POST + Vec2::X * 100.0);
        stage.alert();
        let steps = stage.mind.steps.clone();
        stage.mind.wonder(0.7);
        assert_eq!(stage.mind.steps, steps);
    }

    /// `DoAlertedThink` without a hero in sight.
    #[test]
    fn some_of_them_give_the_hero_up() {
        for (kind, calms_after) in [
            (Regular, None),
            (Jetpack, None),
            (Undead, None),
            (Bazooka, Some(1)),
            (Grenadier, Some(1)),
            (BigGuy, Some(7)),
        ] {
            let mut stage = Stage::with_hero(kind, 100.0);
            stage.alert();
            stage.heroes.clear();
            let mut attacks = 0;
            for _ in 0..60 * 60 {
                if !stage.mind.is_alert() {
                    break;
                }
                attacks += stage.step().iter().filter(|e| **e == Event::Fires).count();
            }
            let calmed = (!stage.mind.is_alert()).then_some(attacks);
            assert_eq!(calmed, calms_after, "{kind:?}");
        }
    }

    #[test]
    fn one_with_a_bazooka_becomes_curious_again() {
        let mut stage = Stage::with_hero(Bazooka, 100.0);
        stage.alert();
        stage.heroes.clear();
        assert!(stage.first(Event::Says(Word::Question)).is_some());
        assert!(stage.mind.is_curious());
    }

    /// `MookTrooperAI`: the hero has jumped over him.
    #[test]
    fn a_trooper_turns_after_the_hero_close_behind_him() {
        let mut stage = Stage::with_hero(Regular, -4.0);
        stage.mind.alert(
            &stage.nature,
            POST,
            stage.heroes[0],
            Foe::Hero(stage.heroes[0]),
            0.0,
        );
        stage.mind.side = 1.0;
        stage.mind.steps.clear();
        let events = stage.run(2.5);
        assert_eq!(events[0].1, Event::Turns(-1.0), "{events:?}");
        assert_eq!(events[1].1, Event::Fires);
        assert!((1.66..2.0).contains(&events[1].0), "{events:?}");
        assert!((8.0..18.0).contains(&(POST.x - stage.feet.x)));
    }

    /// He shoots a second time now and then, when he has lost a hero near him.
    #[test]
    fn a_trooper_who_has_lost_the_hero_shoots_twice() {
        let doubles = |height: f32| {
            let mut stage = Stage::with_hero(Regular, 60.0);
            stage.grid.cells[1][22] = 1;
            stage.heroes[0].y += height;
            stage.alert();
            let events = stage.run(200.0);
            let fires: Vec<f32> = (events.iter())
                .filter(|(_, e)| *e == Event::Fires)
                .map(|(at, _)| *at)
                .collect();
            fires.windows(2).filter(|two| two[1] - two[0] < 0.4).count()
        };
        assert!(doubles(0.0) > 3);
        assert_eq!(doubles(40.0), 0, "36 px are too high");
    }

    #[test]
    fn an_alerted_one_walks_on_only_where_he_has_a_floor() {
        for (hole, farthest) in [(None, 2), (Some(21), 0)] {
            let mut stage = Stage::with_hero(Regular, 200.0);
            if let Some(col) = hole {
                stage.grid.cells[0][col] = 0;
            }
            stage.step();
            stage.alert();
            let mut far = 0;
            for _ in 0..60 * 60 {
                stage.step();
                far = far.max(cell_of(stage.feet.x) - 20);
            }
            assert_eq!(far, farthest, "{hole:?}");
        }
    }

    /// `thoughtsSincePlayerSeen`: after the third thought he tries both sides.
    #[test]
    fn a_trooper_finds_the_lost_hero_behind_him() {
        let mut stage = Stage::with_hero(Regular, 100.0);
        stage.alert();
        stage.run(2.5);
        stage.heroes[0] = POST - Vec2::X * 100.0;
        let turns = stage.first(Event::Turns(-1.0)).unwrap();
        assert!(turns > 4.0, "{turns}");
    }

    /// `attackingDirection`.
    #[test]
    fn a_big_guy_turns_back_to_where_he_attacks() {
        let mut stage = Stage::with_hero(BigGuy, 100.0);
        stage.step();
        stage.alert();
        stage.run(2.3);
        assert_eq!(stage.mind.aims, 1.0);
        stage.facing = -1.0;
        stage.mind.steps.clear();
        let events = stage.run(1.0);
        assert_eq!(events[0].1, Event::Turns(1.0));
        assert!(near(events[1].0, 0.717), "{events:?}");
    }

    /// `IsBlockedForward` and `timeOnSameSpot`.
    #[test]
    fn he_gives_up_a_way_that_he_cannot_go() {
        let mut stage = Stage::new(Regular);
        stage.grid.cells[1][21] = 1;
        stage.step();
        for (col, takes) in [(22, 0.35), (20, 0.0)] {
            stage.feet = POST;
            stage.mind.steps = [Step::Walk((col, 1)), Step::Wait(9.0)].into();
            let start = stage.time;
            while matches!(stage.mind.steps[0], Step::Walk(_)) {
                assert!(stage.time - start < 9.0);
                stage.step();
            }
            let time = stage.time - start;
            assert!((time - takes).abs() < 0.12, "{col}: {time}");
        }
        // Below the cell.
        stage.grid.cells[1][21] = 0;
        stage.mind.steps = [Step::Walk((20, 4)), Step::Wait(9.0)].into();
        stage.mind.on_spot = 0.0;
        let start = stage.time;
        while matches!(stage.mind.steps[0], Step::Walk(_)) {
            assert!(stage.time - start < 9.0);
            stage.step();
        }
        assert!(near(stage.time - start, 2.02));
    }

    /// `TryLaughAtDeadPlayer`.
    #[test]
    fn he_laughs_at_a_dead_hero() {
        let mut turn = 0;
        for waits in [0.7, 1.1, 1.5, 0.3, 0.7] {
            let mut stage = Stage::with_hero(Regular, 100.0);
            stage.alert();
            stage.heroes.clear();
            stage.mind.mourn(&stage.nature, 1.0, Some(&mut turn), 0.3);
            assert!(!stage.mind.is_alert());
            let laughs = stage.first(Event::Says(Word::Laugh)).unwrap();
            assert!(
                (waits - 0.02..waits + 0.25).contains(&laughs),
                "{waits}: {laughs}"
            );
        }
        assert_eq!(turn, 5);
        // Far from the picture he only calms down after what he does.
        let mut stage = Stage::with_hero(Regular, 100.0);
        stage.alert();
        stage.heroes.clear();
        stage.mind.mourn(&stage.nature, 1.0, None, 0.3);
        assert!(stage.mind.is_alert());
        let events = stage.run(5.0);
        assert!(!stage.mind.is_alert());
        assert_eq!(events[0].1, Event::Says(Word::Greeting));
        // Whoever has not seen the hero does not care.
        let mut stage = Stage::new(Regular);
        stage.mind.mourn(&stage.nature, 1.0, Some(&mut turn), 0.3);
        assert!(stage.mind.steps.is_empty());
        assert_eq!(turn, 5);
    }

    #[test]
    fn some_of_them_look_behind_themselves_after_the_laughter() {
        let turns_to = |i: u32| {
            let mut stage = Stage::with_hero(Regular, 100.0);
            stage.alert();
            stage.step();
            (stage.mind).mourn(&stage.nature, 1.0, Some(&mut 0), i as f32);
            stage.mind.steps.iter().find_map(|step| match step {
                Step::Face(col, _) => Some(*col),
                _ => None,
            })
        };
        let cols: Vec<_> = (0..40).filter_map(turns_to).collect();
        assert!((8..32).contains(&cols.len()), "{cols:?}");
        assert!(cols.iter().all(|col| *col == 20 - 6));
    }

    /// `RunMovementInput` and `StartFiring` need the ground.
    #[test]
    fn he_does_nothing_in_the_air() {
        for step in [Step::Face(0, 0.0), Step::Walk((0, 1)), Step::Fire(1.0)] {
            let mut stage = Stage::new(Regular);
            for stands in [false, true] {
                stage.mind.steps = [step].into();
                let mut mind = stage.mind.clone();
                let senses = Senses {
                    stands,
                    ..stage.senses()
                };
                let deed = mind.step(&stage.nature, &senses, 1.0, DT);
                assert_eq!(deed != Deed::default(), stands, "{step:?}");
            }
        }
    }

    #[test]
    fn a_big_guy_does_not_laugh_while_he_fires() {
        let mut stage = Stage::with_hero(BigGuy, 100.0);
        stage.alert();
        stage.run(1.2);
        assert!(stage.fires);
        stage.mind.mourn(&stage.nature, 1.0, Some(&mut 0), 0.3);
        stage.heroes.clear();
        assert_eq!(stage.first(Event::Says(Word::Laugh)), None);
        assert!(!stage.mind.is_alert());
    }

    /// `JumpOutOfHiding`: he has seen the hero.
    #[test]
    fn one_who_has_leapt_out_laughs_at_the_dead_hero() {
        let mut stage = Stage::new(Jetpack);
        stage.mind.leap_out(POST + Vec2::X * 30.0, 1.0, 1.0);
        stage.mind.mourn(&stage.nature, 1.0, Some(&mut 0), 0.3);
        assert!(stage.first(Event::Says(Word::Laugh)).is_some());
    }

    /// `BigGuyAI.FullyAlert`: he does not turn for one who stands within 8 px.
    #[test]
    fn a_big_guy_attacks_ahead_when_the_hero_touches_him() {
        for (dx, facing) in [(-6.0, 1.0), (-10.0, -1.0)] {
            let mut stage = Stage::with_hero(BigGuy, dx);
            stage.alert();
            while !stage.fires {
                stage.step();
            }
            assert_eq!(stage.facing, facing, "{dx}");
        }
    }

    /// `TryLooseSightOfPlayer`.
    #[test]
    fn he_looks_to_both_sides_for_a_hero_who_has_vanished() {
        let mut stage = Stage::with_hero(Regular, 100.0);
        stage.alert();
        stage.run(0.5);
        stage.heroes.clear();
        stage.mind.lose_sight(1.0, 0.3);
        assert!(!stage.mind.is_alert());
        let events: Vec<Event> = stage.run(6.5).into_iter().map(|(_, e)| e).collect();
        let turns = [-1.0, 1.0, -1.0, 1.0].map(Event::Turns);
        assert_eq!(events[0], Event::Says(Word::Question));
        assert_eq!(events[1..5], turns, "{events:?}");
        // He knows nobody any more.
        stage.mind.mourn(&stage.nature, 1.0, Some(&mut 0), 0.3);
        assert!(!stage.mind.steps.contains(&Step::Laugh));
    }

    /// `StopPanicking`.
    #[test]
    fn after_a_panic_he_fights_on_unless_he_has_forgotten_the_hero() {
        for (forgets, fights) in [(false, true), (true, false)] {
            let mut stage = Stage::with_hero(Regular, 100.0);
            stage.alert();
            stage.mind.panic(forgets);
            stage.mind.panic(true);
            assert!(!stage.mind.is_alert());
            stage.alert();
            assert!(!stage.mind.is_alert(), "nothing alerts him");
            stage.mind.recover();
            assert_eq!(stage.mind.is_alert(), fights, "{forgets}");
            assert!(stage.mind.steps.is_empty());
        }
    }

    #[test]
    fn after_a_lure_he_is_calm_where_he_is() {
        let mut stage = Stage::with_hero(Regular, 100.0);
        stage.step();
        stage.alert();
        for _ in 0..3 {
            stage.mind.attract(POST - Vec2::X * 160.0, 0.2);
        }
        assert_eq!(stage.mind.cells[0], (19, 1));
        assert!(stage.mind.is_attracted() && !stage.mind.is_alert());
        stage.alert();
        assert!(stage.mind.is_attracted(), "nothing alerts him");
        stage.heroes.clear();
        let mut time = 0.0;
        while stage.mind.is_attracted() {
            stage.step();
            time += DT;
        }
        let way = (POST.x - stage.feet.x) / TILE;
        assert!((1.5..3.0).contains(&way), "{way}");
        assert!((0.6..1.5).contains(&time), "{time}");
        let col = cell_of(stage.feet.x);
        stage.step();
        assert_eq!(stage.mind.cells[0], (col - 1, 1));
    }

    /// `Blind` and `MookTrooperAI.DoAlertedThink` of a blind one.
    #[test]
    fn a_blind_soldier_shoots_and_goes_away_from_the_hero() {
        let mut fled = 0;
        for i in 0..40 {
            let mut stage = Stage::with_hero(Regular, 100.0);
            stage.time = i as f32 * 0.7;
            stage.alert();
            stage.run(0.5);
            stage.blind();
            let events = stage.run(9.0);
            let fires = events.iter().find(|(_, e)| *e == Event::Fires).unwrap().0;
            assert!((1.0..1.9).contains(&fires), "{i}: {fires}");
            assert_eq!(stage.mind.seen, Foe::Nobody, "{i}");
            assert!(stage.mind.is_alert(), "{i}");
            fled += i32::from(stage.facing < 0.0 && stage.feet.x < POST.x);
        }
        assert!(fled > 30, "{fled}");
    }

    /// `HeroController.IsPlayerThisWay` with `localScale.x`.
    #[test]
    fn a_blind_soldier_turns_only_from_a_hero_before_him() {
        for (dx, side) in [(100.0, -1.0), (-100.0, 1.0)] {
            let mut stage = Stage::with_hero(Undead, dx);
            stage.mind.side = 1.0;
            stage.blind();
            let mut mind = std::mem::take(&mut stage.mind);
            mind.fight_as_trooper(&stage.nature, &stage.senses(), 1.0);
            assert_eq!(mind.side, side, "{dx}");
        }
    }

    /// `PolymorphicAI.DoAlertedThink` with `mook.blindTime > 0`.
    #[test]
    fn only_a_blind_one_with_a_shield_walks_off_an_edge() {
        for (kind, is_blind) in [(RiotShield, true), (RiotShield, false), (Regular, true)] {
            let walks = (0..40).any(|i| {
                let mut stage = Stage::new(kind);
                stage.grid.cells[0][21..].fill(0);
                stage.step();
                (stage.time, stage.is_blind) = (i as f32 * 0.7, is_blind);
                (stage.mind.side, stage.mind.unseen) = (1.0, 0);
                stage.mind.steps.clear();
                let mut mind = std::mem::take(&mut stage.mind);
                let (nature, senses) = (&stage.nature, stage.senses());
                if kind == Regular {
                    mind.fight_as_trooper(nature, &senses, 1.0);
                } else {
                    mind.fight(nature, &senses);
                }
                mind.steps.contains(&Step::Walk((21, 1)))
            });
            assert_eq!(walks, is_blind && kind == RiotShield, "{kind:?}");
        }
    }

    /// `StopBeingBlind`.
    #[test]
    fn as_soon_as_he_sees_again_he_has_forgotten_the_fight() {
        let mut stage = Stage::with_hero(Regular, 100.0);
        stage.alert();
        stage.blind();
        stage.run(2.0);
        stage.heroes.clear();
        stage.mind.open_eyes();
        stage.step();
        assert!(!stage.mind.is_alert());
        assert_eq!(stage.mind.seen, Foe::Nobody);
        // One who has gone after something in the meantime goes on.
        stage.mind.attract(POST + Vec2::X * 50.0, 0.0);
        stage.mind.open_eyes();
        assert!(stage.mind.is_attracted());
        assert!(!stage.mind.steps.contains(&Step::CalmDown));
    }

    /// `UndeadTrooperAI.FinishResurrecting`.
    #[test]
    fn an_undead_looks_to_both_sides_as_soon_as_he_stands() {
        for (dx, turns, side) in [(100.0, true, -1.0), (-100.0, false, 1.0)] {
            let mut stage = Stage::with_hero(Undead, dx);
            stage.mind.rise();
            let events = stage.step();
            assert!(stage.mind.is_alert(), "{dx}");
            assert_eq!(events.contains(&Event::Turns(-1.0)), turns, "{dx}");
            assert_eq!(stage.mind.side, side, "{dx}");
        }
        let mut stage = Stage::new(Undead);
        stage.mind.rise();
        let events = stage.run(0.2);
        assert_eq!(events[0].1, Event::Says(Word::Question));
        assert!(stage.mind.is_curious() && stage.facing == 1.0);
    }

    /// `seenEnemyNum` 5: `HeroController.GetPlayerPosition` answers zero.
    #[test]
    fn a_villager_makes_him_turn_to_the_beginning_of_the_level() {
        let mut stage = Stage::new(Regular);
        stage.others = vec![(Foe::Villager, POST + Vec2::new(60.0, 9.0))];
        stage.mind.steps = [Step::Look].into();
        stage.step();
        assert!(stage.mind.is_alert());
        let events = stage.run(2.0);
        assert!(events.iter().any(|(_, e)| *e == Event::Turns(-1.0)));
    }

    /// `GameModeController.IsInHardMode`.
    #[test]
    fn he_is_faster_in_the_hard_mode() {
        let mut stage = Stage::with_hero(Regular, 100.0);
        stage.nature = Nature::of(Regular, true).unwrap();
        stage.alert();
        let fires = stage.first(Event::Fires).unwrap();
        assert!(near(fires, 1.91 / 2.5), "{fires}");
        let [easy, hard] = [false, true].map(|hard| Nature::of(BigGuy, hard).unwrap());
        assert_eq!(
            (hard.attack, hard.pause),
            (easy.attack * 2.0, easy.pause * 1.5)
        );
    }
}
