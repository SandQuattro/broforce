//! Those who run at the hero: `SkinlessMookAI`, `SuicideAI`, `UndeadSuicideAI`, and
//! `DogAI`.

use bevy::prelude::*;

use super::{Class, EYES, Foe, Mind, Nature, Senses, Step, Word};
use crate::hanging::cell_of;
use crate::hearing::side_of;
use crate::pathing::cell_at;
use crate::scenes::Deed;

/// `suicideDelay`: up to here a burning fuse only burns.
const FUSE_DELAY: f32 = 0.5;
/// How much more of the fuse burns down while he runs against a wall.
const BURNS_AT_WALL: f32 = 2.5;
const BLAST_REACH: Vec2 = Vec2::splat(24.0);
const LEAP_REACH: Vec2 = Vec2::new(54.0, 24.0);
/// `HeroController.CanSeePlayer(unit.X, unit.Y + 2f, …)`.
const LOOKS_FROM: f32 = 2.0;
/// `attackHoldFireDelay` and `attackHoldFireDuration`: a dog runs ahead for so long
/// after his leap, and bites at the end.
const POUNCE_TIME: f32 = 0.27;
const BITE_TIME: f32 = 0.14;
/// `CheckJump`: where he looks for the floor, how high a step may be, and how near
/// the hero is behind a gap.
const EDGE: f32 = 12.0;
const STEP: f32 = 17.0;
const GAP_REACH: Vec2 = Vec2::new(150.0, 64.0);

impl Class {
    /// He runs on until he dies.
    pub(super) fn charges(self) -> bool {
        matches!(self, Self::Skinless | Self::Bomber | Self::UndeadBomber)
    }
}

impl Senses<'_> {
    /// `HeroController.IsPlayerNearby` to one side.
    fn is_hero_near(&self, side: f32, reach: Vec2) -> bool {
        self.heroes.first().is_some_and(|hero| {
            let way = *hero - self.feet;
            side_of(way.x, 0.0) == side && way.abs().cmple(reach).all()
        })
    }
}

impl Mind {
    /// `hasCharged`: sparks fly off his fuse.
    pub fn has_screamed(&self) -> bool {
        self.has_screamed
    }

    /// `MookSuicide.ThrowMook`.
    pub fn light_fuse(&mut self) {
        self.has_screamed = true;
    }

    /// For how long he has smoked.
    pub fn smokes(&self) -> Option<f32> {
        match self.steps.front() {
            Some(Step::Smoke(left)) => Some(super::SMOKES - left),
            _ => None,
        }
    }

    /// `SuicideAI.Update`, whatever he does: whether his fuse is out.
    pub fn burn_fuse(&mut self, nature: &Nature, dt: f32) -> bool {
        let (Some(length), Some(burnt)) = (nature.fuse, &mut self.burnt) else {
            return false;
        };
        *burnt += dt * nature.pace;
        *burnt >= length
    }

    /// `DogAI.CheckForCorpse` and `FetchObject`: [`crate::dogs`] leads him.
    pub fn follow(&mut self) {
        self.become_(super::Mood::Attracted);
        self.steps = [Step::CalmDown].into();
    }

    /// `DogAI.HearSound`: he goes for the hero at once.
    pub(super) fn prick_up(
        &mut self,
        nature: &Nature,
        sound: Vec2,
        feet: Vec2,
        hero: Option<Vec2>,
        seed: f32,
    ) {
        if self.is_led() || self.is_alert() {
            return;
        }
        self.says = Some(Word::Start);
        let foe = match (self.seen, hero) {
            (Foe::Nobody | Foe::Hero(_), Some(hero)) => Foe::Hero(hero),
            (seen, _) => seen,
        };
        self.alert(nature, feet, sound, foe, seed);
    }

    /// `GetInput` of those who run at the hero: they do not turn in the air, and what
    /// makes a bomber blow himself up or leap.
    pub(super) fn keep_course(
        &mut self,
        nature: &Nature,
        senses: &Senses,
        deed: &mut Deed,
        dt: f32,
    ) {
        if senses.stands {
            self.course = deed.side;
        } else {
            deed.side = self.course;
        }
        if nature.fuse.is_none() || !self.is_alert() || self.course == 0.0 {
            return;
        }
        if self.burnt.is_none() && senses.stands {
            self.burnt = Some(0.0);
        }
        if self.burnt.is_none_or(|burnt| burnt < FUSE_DELAY) {
            return;
        }
        if self.is_blocked(nature, senses) {
            self.burnt = self
                .burnt
                .map(|burnt| burnt + BURNS_AT_WALL * dt * nature.pace);
        }
        if !self.seen.is_player() {
            deed.fires = senses.is_touched;
        } else if nature.class == Class::UndeadBomber {
            deed.leaps |= senses.stands && senses.is_hero_near(self.side, LEAP_REACH);
        } else {
            deed.fires = senses.is_hero_near(self.side, BLAST_REACH);
        }
    }

    /// `DoAlertedThink` of the same.
    pub(super) fn charge(&mut self, nature: &Nature, senses: &Senses) {
        let feet = senses.feet;
        if self.seen.is_player() {
            let higher = Senses {
                feet: feet + Vec2::Y * LOOKS_FROM,
                ..*senses
            };
            if let Some(hero) = higher.hero_in_sight(0.0, nature.sight) {
                (self.seen, self.side) = (Foe::Hero(hero), side_of(hero.x, feet.x));
            }
        } else if let Some((foe, _)) = senses.other_in_sight(self.side, nature.sight) {
            self.seen = foe;
        } else {
            let turns = match nature.class {
                Class::Skinless => self.roll(senses.seed) < 0.2,
                Class::Bomber => self.is_blocked(nature, senses) && self.roll(senses.seed) < 0.2,
                _ => self.is_blocked(nature, senses),
            };
            if turns {
                self.side = -self.side;
            }
        }
        let (col, row) = cell_at(feet);
        let ahead = |cells: i32| col + self.side as i32 * cells;
        self.steps.push_back(Step::Walk((ahead(1), row)));
        if nature.class == Class::UndeadBomber && !senses.grid.is_solid(ahead(2), row - 1) {
            self.steps.push_back(Step::Leap);
        }
    }

    /// `StartAttackingInput` and `RunJumpAttackingInput`: a dog leaps where another
    /// one would attack.
    pub(super) fn run_pounce(&mut self, facing: f32, deed: &mut Deed, dt: f32) {
        deed.leaps = std::mem::take(&mut deed.fires);
        if deed.leaps {
            self.pounce = POUNCE_TIME;
        }
        if self.pounce > 0.0 {
            deed.side = facing;
            deed.fires = self.pounce <= BITE_TIME;
            self.pounce -= dt;
        }
    }

    /// `DogAI.DoAlertedThink`.
    pub(super) fn hunt(&mut self, nature: &Nature, senses: &Senses, facing: f32) {
        let hero = match (self.seen, senses.heroes.first()) {
            (Foe::Hero(_), Some(hero)) => hero.x,
            (Foe::Hero(at), None) => at.x,
            _ => 0.0,
        };
        let is_player = self.seen.is_player();
        let side = if !senses.stands {
            self.side
        } else if is_player && !self.is_blocked(nature, senses) {
            side_of(hero, senses.feet.x)
        } else if !is_player && senses.other_in_sight(facing, nature.sight).is_some() {
            facing
        } else {
            self.random_side(senses.seed)
        };
        let steps = self.pounces(nature, senses, side);
        let must_leap = senses.stands && self.must_leap(nature, senses);
        let leaps = must_leap || self.roll(senses.seed) < 0.3;
        self.steps.extend(&steps[usize::from(!leaps)..]);
    }

    /// `EnemyActionType.Fire`, and a way of one cell or two.
    pub(super) fn pounces(&mut self, nature: &Nature, senses: &Senses, side: f32) -> [Step; 2] {
        let (col, row) = cell_at(senses.feet);
        let cells = 1 + i32::from(self.roll(senses.seed) >= 0.5);
        [
            Step::Fire(nature.attack),
            Step::Walk((col + side as i32 * cells, row)),
        ]
    }

    /// `CheckJump`: a gap between him and the hero, or a step.
    fn must_leap(&self, nature: &Nature, senses: &Senses) -> bool {
        let edge = senses.feet + Vec2::new(self.side * EDGE, EYES);
        let (col, row) = (cell_of(edge.x), cell_of(edge.y));
        let has_floor = senses.grid.is_solid(col, row - 1) || senses.grid.is_ladder(col, row - 1);
        let reach = nature.half_width + 6.0;
        if has_floor {
            !self.is_open_ahead(senses, EYES, reach) && self.is_open_above(senses, reach)
        } else {
            let is_near = |hero: &Vec2| (*hero - senses.feet).abs().cmplt(GAP_REACH).all();
            senses.heroes.first().is_some_and(is_near)
        }
    }

    /// Whether what stands in his way is only a step.
    pub(super) fn is_open_above(&self, senses: &Senses, reach: f32) -> bool {
        self.is_open_ahead(senses, STEP, reach)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{DT, Event, POST, Stage, idle_thoughts, near};
    use super::super::{Mood, SMOKES};
    use super::*;
    use crate::doodads::MookKind::{self, *};
    use crate::parallax::TILE;

    const RUNNERS: [MookKind; 3] = [Skinless, Suicide, UndeadBomber];

    /// One who already runs at the hero.
    fn charging(kind: MookKind, dx: f32) -> Stage {
        let mut stage = Stage::with_hero(kind, dx);
        let hero = stage.heroes[0];
        stage.mind.leap_out(hero, side_of(dx, 0.0), 0.0);
        stage
    }

    fn wall(stage: &mut Stage, col: usize, height: usize) {
        for row in &mut stage.grid.cells[1..=height] {
            row[col] = 1;
        }
    }

    /// When his fuse is out, or he blows himself up.
    fn blows_up(stage: &mut Stage) -> f32 {
        let start = stage.time;
        while stage.time < start + 10.0 {
            let is_out = stage.mind.burn_fuse(&stage.nature, DT);
            if is_out || stage.step().contains(&Event::Fires) {
                break;
            }
        }
        stage.time - start
    }

    /// `PolymorphicAI.FullyAlert`, `AddAction(EnemyActionType.PlaySpecialSound)`.
    #[test]
    fn they_greet_scream_and_run() {
        for (kind, scream) in [(Skinless, 1.92), (Suicide, 0.81), (UndeadBomber, 0.81)] {
            let mut stage = Stage::with_hero(kind, -200.0);
            stage.alert();
            let events = stage.run(3.0);
            let expected = [
                (0.2, Event::Says(Word::Greeting)),
                (scream - 0.06, Event::Turns(-1.0)),
                (scream, Event::Says(Word::Scream)),
            ];
            assert_eq!(events.len(), 3, "{kind:?}: {events:?}");
            for ((at, event), (time, wanted)) in events.into_iter().zip(expected) {
                assert!(
                    event == wanted && near(at, time),
                    "{kind:?}: {event:?} {at}"
                );
            }
            assert!(stage.mind.has_screamed());
            assert!(stage.feet.x < POST.x - 50.0, "{kind:?}");
        }
        let mut stage = Stage::with_hero(Dog, 200.0);
        stage.alert();
        assert_eq!(stage.first(Event::Says(Word::Scream)), None);
    }

    /// `Blind` of the same: `AddAction(EnemyActionType.PlaySpecialSound)`.
    #[test]
    fn blinded_they_scream_and_run_on() {
        for kind in RUNNERS {
            let mut stage = charging(kind, 200.0);
            stage.blind();
            let events = stage.run(3.0);
            let (at, event) = events[0];
            assert_eq!(event, Event::Says(Word::Scream), "{kind:?}");
            assert!((1.0..1.9).contains(&at), "{kind:?}: {at}");
            assert!((stage.feet.x - POST.x).abs() > 20.0, "{kind:?}");
            assert_eq!(stage.mind.seen, Foe::Nobody, "{kind:?}");
        }
        let mut stage = charging(Dog, 200.0);
        stage.blind();
        assert_eq!(stage.first(Event::Says(Word::Scream)), None);
    }

    /// `HeroController.CanSeePlayer(unit.X, unit.Y + 2f, …)`: to both sides.
    #[test]
    fn he_turns_after_the_hero_as_long_as_he_sees_him() {
        for kind in RUNNERS {
            for (dy, turns) in [(0.0, true), (32.0, true), (33.0, false)] {
                let mut stage = charging(kind, 200.0);
                stage.run(0.3);
                stage.heroes[0] = stage.feet + Vec2::new(-150.0, dy);
                stage.run(0.5);
                assert_eq!(
                    stage.facing,
                    if turns { -1.0 } else { 1.0 },
                    "{kind:?} {dy}"
                );
            }
        }
    }

    /// `GetInput` of one in the air holds the same keys.
    #[test]
    fn he_does_not_turn_in_the_air() {
        for kind in RUNNERS {
            let mut stage = charging(kind, 200.0);
            stage.run(0.3);
            stage.flies = true;
            stage.heroes[0] = stage.feet - Vec2::X * 150.0;
            let x = stage.feet.x;
            stage.run(0.5);
            assert!(stage.feet.x > x + 30.0, "{kind:?}");
            stage.flies = false;
            stage.run(0.5);
            assert_eq!(stage.facing, -1.0, "{kind:?}");
        }
    }

    /// `DoAlertedThink` of one whom an alien has alerted: how often he turns.
    #[test]
    fn without_a_hero_he_turns_by_his_kind() {
        for (kind, at_wall, often) in [
            (Skinless, false, 0.1..0.3),
            (Skinless, true, 0.1..0.3),
            (Suicide, false, 0.0..0.01),
            (Suicide, true, 0.1..0.3),
            (UndeadBomber, false, 0.0..0.01),
            (UndeadBomber, true, 0.99..1.01),
        ] {
            let mut stage = Stage::new(kind);
            if at_wall {
                wall(&mut stage, 21, 5);
                stage.feet.x += 3.0;
            }
            let turned = (0..300).filter(|i| {
                let mut mind = Mind::default();
                (mind.mood, mind.seen, mind.side) = (Mood::Alert, Foe::Alien, 1.0);
                stage.time = *i as f32 * 0.7;
                mind.charge(&stage.nature, &stage.senses());
                let side = mind.side;
                assert_eq!(mind.steps[0], Step::Walk((20 + side as i32, 1)));
                side < 0.0
            });
            let share = turned.count() as f32 / 300.0;
            assert!(often.contains(&share), "{kind:?} {at_wall}: {share}");
        }
    }

    /// `Map.CanSeeNPCEnemyUnit`.
    #[test]
    fn he_goes_from_an_alien_over_to_a_villager() {
        let mut stage = Stage::new(Suicide);
        stage.others = vec![(Foe::Villager, POST + Vec2::new(100.0, 8.0))];
        (stage.mind.mood, stage.mind.seen) = (Mood::Alert, Foe::Alien);
        stage.step();
        assert_eq!(stage.mind.seen, Foe::Villager);
    }

    /// `hasLitFuse`.
    #[test]
    fn his_first_step_lights_the_fuse() {
        let mut stage = Stage::with_hero(Suicide, -200.0);
        stage.alert();
        stage.run(0.6);
        assert_eq!(stage.mind.burnt, None);
        stage.run(0.4);
        assert!(stage.mind.burnt.is_some());

        // Alerted while he falls off an edge on his walk.
        stage = charging(Suicide, 200.0);
        (stage.mind.course, stage.flies) = (1.0, true);
        stage.run(0.3);
        assert_eq!(stage.mind.burnt, None);
    }

    /// `suicideTimer`: it burns 3.5 times as fast at a wall, and on the hardest
    /// difficulty everything goes 2.5 times as fast.
    #[test]
    fn a_fuse_burns_for_seconds() {
        for (kind, is_hard, at_wall, time) in [
            (Suicide, false, false, 4.0),
            (Suicide, true, false, 1.6),
            (Suicide, false, true, 1.5),
            (Suicide, true, true, 0.6),
            (UndeadBomber, false, false, 8.0),
            (UndeadBomber, false, true, 0.5 + 7.5 / 3.5),
        ] {
            let mut stage = charging(kind, 5000.0);
            stage.nature = Nature::of(kind, is_hard).unwrap();
            if at_wall {
                wall(&mut stage, 21, 5);
            }
            let burns = blows_up(&mut stage);
            assert!(near(burns, time), "{kind:?} {is_hard} {at_wall}: {burns}");
        }
        for kind in [Skinless, Regular, Dog] {
            let mut stage = charging(kind, 200.0);
            assert_eq!(blows_up(&mut stage) > 9.0, kind == Skinless, "{kind:?}");
            assert!(stage.mind.burnt.is_none());
        }
    }

    /// `SuicideAI.GetInput`: 24 px in front of him, after half a second.
    #[test]
    fn a_bomber_blows_himself_up_beside_the_hero() {
        for (dx, dy, blows) in [
            (24.0, 0.0, true),
            (25.0, 0.0, false),
            (-10.0, 0.0, false),
            (20.0, 24.0, true),
            (20.0, 25.0, false),
        ] {
            let mut stage = charging(Suicide, 5000.0);
            stage.run(0.6);
            stage.heroes[0] = stage.feet + Vec2::new(dx, dy);
            let mut deed = Deed {
                side: 1.0,
                ..default()
            };
            let mut mind = stage.mind.clone();
            mind.keep_course(&stage.nature, &stage.senses(), &mut deed, 0.0);
            // He has not seen the hero yet.
            mind.burnt = Some(0.6);
            mind.keep_course(&stage.nature, &stage.senses(), &mut deed, 0.0);
            assert_eq!((deed.fires, deed.leaps), (blows, false), "{dx} {dy}");
        }
        let time = blows_up(&mut charging(Suicide, 20.0));
        assert!(near(time, 0.5), "{time}");
    }

    /// `Map.IsEnemyUnitNearby`: against those who are no players a touch is enough.
    #[test]
    fn a_bomber_blows_himself_up_beside_an_alien() {
        for (kind, is_touched) in [(Suicide, true), (Suicide, false), (UndeadBomber, true)] {
            let mut stage = Stage::new(kind);
            (stage.mind.mood, stage.mind.seen) = (Mood::Alert, Foe::Alien);
            stage.is_touched = is_touched;
            let time = blows_up(&mut stage);
            assert_eq!(near(time, 0.5), is_touched, "{kind:?}: {time}");
        }
    }

    /// `UndeadSuicideAI.GetInput` and `DoAlertedThink`.
    #[test]
    fn an_undead_bomber_leaps_at_the_hero_and_over_gaps() {
        for (dx, dy, flies, leaps) in [
            (54.0, 0.0, false, true),
            (55.0, 0.0, false, false),
            (-20.0, 0.0, false, false),
            (50.0, 24.0, false, true),
            (50.0, 25.0, false, false),
            (54.0, 0.0, true, false),
        ] {
            let mut stage = charging(UndeadBomber, 5000.0);
            stage.run(0.3);
            stage.mind.burnt = Some(0.6);
            stage.heroes[0] = stage.feet + Vec2::new(dx, dy);
            stage.flies = flies;
            let mut deed = Deed {
                side: 1.0,
                ..default()
            };
            let mut mind = stage.mind.clone();
            mind.keep_course(&stage.nature, &stage.senses(), &mut deed, DT);
            assert_eq!(
                (deed.fires, deed.leaps),
                (false, leaps),
                "{dx} {dy} {flies}"
            );
        }
        for (kind, leaps) in [(UndeadBomber, true), (Suicide, false)] {
            let mut stage = charging(kind, 200.0);
            stage.grid.cells[0][23] = 0;
            let leap = stage.first(Event::Leaps);
            assert_eq!(leap.is_some(), leaps, "{kind:?}");
            if leaps {
                // From the cell before the gap.
                stage = charging(kind, 200.0);
                stage.grid.cells[0][23] = 0;
                while !stage.step().contains(&Event::Leaps) {}
                assert!(
                    (21.0..22.5).contains(&(stage.feet.x / TILE)),
                    "{}",
                    stage.feet
                );
            }
        }
    }

    /// `TryLaughAtDeadPlayer` of the bombers.
    #[test]
    fn a_bomber_with_a_burning_fuse_does_not_mourn() {
        for (kind, calms) in [(Suicide, false), (UndeadBomber, false), (Skinless, true)] {
            let mut stage = charging(kind, 200.0);
            stage.run(0.3);
            stage.mind.mourn(&stage.nature, 1.0, Some(&mut 0), 0.0);
            assert_eq!(!stage.mind.is_alert(), calms, "{kind:?}");
        }
    }

    /// `HearSound` and `FullyAlert`: nothing disturbs one who charges.
    #[test]
    fn he_charges_on_whatever_he_hears_or_sees() {
        for kind in RUNNERS {
            let mut stage = charging(kind, 200.0);
            stage.run(0.3);
            let steps = stage.mind.steps.clone();
            stage.hear(stage.feet - Vec2::X * 30.0);
            let (nature, feet) = (stage.nature, stage.feet);
            stage.mind.alert(&nature, feet, feet, Foe::Alien, 0.0);
            assert_eq!(stage.mind.steps, steps, "{kind:?}");
            assert!(matches!(stage.mind.seen, Foe::Hero(_)), "{kind:?}");
        }
    }

    /// `DogAI.HearSound`.
    #[test]
    fn a_dog_starts_at_a_sound_and_hunts() {
        for hero in [Some(Vec2::new(-200.0, 0.0)), None] {
            let mut stage = Stage::new(Dog);
            stage.heroes.extend(hero.map(|way| POST + way));
            stage.hear(POST + Vec2::X * 50.0);
            assert!(stage.mind.is_alert());
            let seen = hero.map_or(Foe::Nobody, |way| Foe::Hero(POST + way));
            assert_eq!(stage.mind.seen, seen);
            assert_eq!(stage.step(), [Event::Says(Word::Start)]);
            let greeting = stage.first(Event::Says(Word::Greeting));
            assert!(near(greeting.unwrap(), 0.2));
            // The next one says nothing to him.
            stage.hear(POST + Vec2::X * 50.0);
            assert_eq!(stage.mind.says, None);
        }
        let mut led = Stage::with_hero(Dog, 200.0);
        led.mind.follow();
        led.hear(POST + Vec2::X * 50.0);
        assert!(led.mind.is_attracted());
        // He forgets the corpse as soon as nobody leads him.
        led.run(0.1);
        assert!(!led.mind.is_attracted());
    }

    /// `attackHoldFireDelay` of 0.13 s and `attackHoldFireDuration` of 0.14 s.
    #[test]
    fn a_dog_bites_at_the_end_of_his_leap() {
        let mut stage = charging(Dog, 300.0);
        stage.heroes[0].x = POST.x + 5000.0;
        while !stage.step().contains(&Event::Leaps) {
            assert!(stage.time < 10.0);
        }
        // The hero is behind him now.
        stage.flies = true;
        stage.heroes[0].x = POST.x - 200.0;
        let x = stage.feet.x;
        let events = stage.run(0.6);
        let bites: Vec<_> = events
            .iter()
            .filter(|(_, event)| matches!(event, Event::Fires | Event::Rests))
            .collect();
        assert!(
            matches!(bites[..], [(from, Event::Fires), (to, Event::Rests)]
                if near(*from, 0.13) && near(*to, 0.27)),
            "{bites:?}"
        );
        let way = stage.feet.x - x;
        assert!((17.0..22.0).contains(&way), "{way}");
        assert_eq!(stage.facing, 1.0);
    }

    /// The thoughts of an alerted dog: how many of them begin with a leap, and the
    /// ways of them in cells.
    fn hunts(stage: &mut Stage, side: f32) -> (f32, Vec<i32>) {
        let (mut leaps, mut ways) = (0, vec![]);
        for i in 0..300 {
            stage.time = i as f32 * 0.7;
            let mut mind = Mind::default();
            (mind.mood, mind.side) = (Mood::Alert, side);
            mind.seen = stage.heroes.first().map_or(Foe::Alien, |&at| Foe::Hero(at));
            mind.hunt(&stage.nature, &stage.senses(), side);
            leaps += i32::from(mind.steps.front() == Some(&Step::Fire(0.1)));
            let Some(Step::Walk((col, 1))) = mind.steps.back() else {
                panic!("{:?}", mind.steps);
            };
            ways.push(col - 20);
        }
        ways.sort();
        ways.dedup();
        (leaps as f32 / 300.0, ways)
    }

    /// `DogAI.DoAlertedThink` and `CheckJump`.
    #[test]
    fn a_dog_leaps_now_and_then_and_wherever_he_has_to() {
        let sometimes = 0.2..0.4;
        let (share, ways) = hunts(&mut charging(Dog, 200.0), 1.0);
        assert!(sometimes.contains(&share), "{share}");
        assert_eq!(ways, [1, 2]);
        let (_, ways) = hunts(&mut charging(Dog, -200.0), 1.0);
        assert_eq!(ways, [-2, -1]);

        // A gap before the hero.
        for (hero, leaps) in [
            (Vec2::new(149.0, 0.0), true),
            (Vec2::new(151.0, 0.0), false),
            (Vec2::new(100.0, 63.0), true),
            (Vec2::new(100.0, 65.0), false),
        ] {
            let mut stage = charging(Dog, 0.0);
            stage.heroes[0] = POST + hero;
            stage.grid.cells[0][21] = 0;
            let (share, _) = hunts(&mut stage, 1.0);
            assert_eq!(share == 1.0, leaps, "{hero}: {share}");
        }
        // A ladder down is no gap.
        let mut stage = charging(Dog, 100.0);
        stage.grid.cells[0][21] = 6;
        let (share, _) = hunts(&mut stage, 1.0);
        assert!(sometimes.contains(&share), "{share}");
        // A step, and a wall.
        for (height, leaps) in [(1, true), (2, false)] {
            let mut stage = charging(Dog, 200.0);
            stage.feet.x += 4.0;
            wall(&mut stage, 21, height);
            let (share, ways) = hunts(&mut stage, 1.0);
            assert_eq!(share == 1.0, leaps, "{height}: {share}");
            assert_eq!(ways, [-2, -1, 1, 2], "{height}");
        }
        // Nobody leaps in the air.
        let mut stage = charging(Dog, -100.0);
        stage.grid.cells[0][21] = 0;
        stage.flies = true;
        let (share, ways) = hunts(&mut stage, 1.0);
        assert!(share < 1.0, "{share}");
        assert_eq!(ways, [1, 2]);
    }

    #[test]
    fn a_dog_hunts_aliens_in_front_of_him() {
        let mut stage = Stage::new(HellDog);
        let (_, ways) = hunts(&mut stage, 1.0);
        assert_eq!(ways, [-2, -1, 1, 2]);
        stage.others = vec![(Foe::Alien, POST + Vec2::new(100.0, 8.0))];
        let (_, ways) = hunts(&mut stage, 1.0);
        assert_eq!(ways, [1, 2]);
    }

    /// `JumpOverStep`.
    #[test]
    fn a_calm_dog_leaps_over_a_step_on_his_way() {
        for (kind, height, leaps) in [(Dog, 1, true), (Dog, 3, false), (Suicide, 1, false)] {
            let mut stage = Stage::new(kind);
            wall(&mut stage, 22, height);
            stage.step();
            stage.mind.steps = [Step::Walk((25, 1))].into();
            let events = stage.run(1.0);
            let has_leapt = events.iter().any(|(_, event)| *event == Event::Leaps);
            assert_eq!(has_leapt, leaps, "{kind:?} {height}");
        }
    }

    /// `DoIdleThink` of `SuicideAI` and `SkinlessMookAI`.
    #[test]
    fn some_of_them_smoke() {
        for (kind, smokes) in [
            (Skinless, true),
            (Suicide, true),
            (UndeadBomber, false),
            (Regular, false),
            (Dog, false),
        ] {
            let thoughts = idle_thoughts(kind);
            let smoke = |thought: &&Vec<Step>| thought.last() == Some(&Step::Smoke(SMOKES));
            let share = thoughts.iter().filter(smoke).count() as f32 / thoughts.len() as f32;
            let expected = if smokes { 0.1..0.3 } else { 0.0..0.01 };
            assert!(expected.contains(&share), "{kind:?}: {share}");
        }
        let mut stage = Stage::new(Suicide);
        stage.mind.steps = [Step::Smoke(SMOKES)].into();
        assert_eq!(stage.mind.smokes(), Some(0.0));
        stage.run(1.0);
        assert!(near(stage.mind.smokes().unwrap(), 1.0));
        assert_eq!(stage.feet, POST);
        stage.run(0.6);
        assert_eq!(stage.mind.smokes(), None);
    }
}
