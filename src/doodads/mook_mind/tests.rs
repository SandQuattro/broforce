use super::*;
use crate::doodads::MookKind;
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
        let turned = stage.run(0.5).contains(&(0.0, Event::Turns(-1.0))) || stage.facing == -1.0;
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
