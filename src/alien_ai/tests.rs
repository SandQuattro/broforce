use super::*;
use crate::doodads::Mook;
use crate::hearing::Doubt;
use crate::idle::Idle;
use crate::parallax::TILE;
use crate::pathing::tests::map;

const FEET: Vec2 = Vec2::new(10.0 * TILE, 8.0);

fn hall() -> TerrainGrid {
    let (rock, air) = ("#".repeat(40), ".".repeat(40));
    map(&[&rock, &air, &air, &rock])
}

fn hero(away: Vec2) -> Prey {
    Prey {
        at: FEET + away,
        is_hero: true,
    }
}

/// One that stands at `FEET` and looks to the left.
fn me<'a>(grid: &'a TerrainGrid, kind: MookKind, prey: &'a [Prey]) -> Me<'a> {
    Me {
        id: Entity::PLACEHOLDER,
        grid,
        kind,
        nature: Nature::of(kind).unwrap(),
        feet: FEET,
        facing: -1.0,
        place: Place {
            feet: FEET,
            grounded: true,
            airborne: false,
            on_wall: false,
            on_roof: false,
        },
        hold: None,
        prey,
    }
}

fn hunter(kind: MookKind) -> Climber {
    Climber::new(kind, FEET, true)
}

/// `XenomorphAI.Update`: three columns on, for 1 s; a facehugger leaps instead
/// if its last attack was 1.5 s ago.
#[test]
fn it_runs_past_its_prey() {
    let grid = hall();
    for (kind, rested, leaps) in [
        (MookKind::AlienXenomorph, 9.0, false),
        (MookKind::AlienFaceHugger, 1.4, false),
        (MookKind::AlienFaceHugger, 1.5, true),
    ] {
        let mut alien = hunter(kind);
        alien.rested = rested;
        alien.attack(&me(&grid, kind, &[]), -1.0);
        assert_eq!((alien.winds_up, alien.rested), (leaps, 0.0), "{rested}");
        match alien.mind {
            Mind::Runs(col, left) => assert_eq!((col, left, leaps), (7, 1.0, false)),
            Mind::Rests(left) => assert_eq!((left, leaps), (1.55, true)),
            _ => panic!("{kind:?}"),
        }
        assert_eq!(alien.strike > 0.0, !leaps);
    }
}

/// `DoAlertedThink` with `nearDistance`.
#[test]
fn it_steps_through_who_is_too_near() {
    let grid = hall();
    for (way, steps) in [(-8.0, Some(8)), (8.0, Some(12)), (10.0, None)] {
        let prey = [hero(Vec2::new(way, 0.0))];
        let kind = MookKind::AlienXenomorph;
        let mind = hunter(kind).think(&me(&grid, kind, &prey));
        let runs = match mind {
            Mind::Runs(col, left) => Some((col, left)),
            _ => None,
        };
        assert_eq!(runs, steps.map(|col| (col, 1.0)), "{way}");
    }
}

/// `XenomorphAI.Update`: its way must end near the hero.
#[test]
fn it_gives_up_a_way_that_leads_elsewhere() {
    let grid = hall();
    let kind = MookKind::AlienXenomorph;
    let me = me(&grid, kind, &[]);
    for (away, follows) in [(63.0, true), (66.0, false)] {
        let mut alien = hunter(kind);
        let errand = Errand::to((20, 1), me.nature.skills);
        alien.prey.at = errand.end() + Vec2::X * away;
        alien.mind = Mind::Hunts(Some(errand));
        assert_eq!(alien.follow(&me, 0.01).is_some(), follows, "{away}");
    }
}

fn standing(facing: f32) -> Mook {
    Mook {
        vel: Vec2::ZERO,
        facing,
        grounded: true,
        frame: 0,
        frame_counter: 0.0,
        gun_frame: 0,
        fire_timer: 0.0,
        fire_anim: 0.0,
        alive: true,
        gun: Entity::PLACEHOLDER,
        stun: 0.0,
    }
}

/// `PolymorphicAI.HearSound` of an alerted one; `FacehuggerAI` does nothing.
#[test]
fn a_hunter_turns_to_a_sound_behind_it() {
    let turned = || Mind::Turns(Doubts::pausing(0.1));
    let turning = || Mind::Turns(crate::hearing::turning_doubts(FEET + Vec2::X, FEET, 0.0));
    let (xenomorph, hugger) = (MookKind::AlienXenomorph, MookKind::AlienFaceHugger);
    for (i, (kind, mind, away, turns)) in [
        (xenomorph, Mind::Hunts(None), 80.0, true),
        (xenomorph, Mind::Hunts(None), -80.0, false),
        (xenomorph, Mind::Runs(3, 1.0), 80.0, true),
        (xenomorph, Mind::Rests(1.0), 80.0, true),
        (xenomorph, Mind::Greets(0.0), 80.0, false),
        (xenomorph, turned(), 80.0, true),
        (xenomorph, turning(), 80.0, false),
        (hugger, Mind::Hunts(None), 80.0, false),
    ]
    .into_iter()
    .enumerate()
    {
        let mut alien = hunter(kind);
        (alien.mind, alien.unseen) = (mind, 5);
        let sound = FEET + Vec2::X * away;
        alien.hear(sound, (kind, FEET), &standing(-1.0), 7.0);
        assert_eq!(alien.unseen, if kind == hugger { 5 } else { 0 }, "{i}");
        // A new queue starts with 0.35 s.
        let Mind::Turns(doubts) = &mut alien.mind else {
            assert!(!turns, "{i}");
            continue;
        };
        let is_new = doubts.step(0.34).is_none() && doubts.step(0.02).is_none();
        let starts = is_new && doubts.step(0.0) == Some(Doubt::Face(1.0));
        assert!(starts, "{i}");
        assert_eq!(turns, i != 6, "{i}");
    }
}

/// `Alien.FallDamage`, and `AlienClimber.Damage` of a curious one.
#[test]
fn a_fall_cuts_its_deeds_short() {
    let waits = |mind: &mut Mind, time: f32| {
        let Mind::Wonders(doubts, None) = mind else {
            return false;
        };
        let starts = doubts.step(time - 0.01).is_none() && !doubts.is_over();
        starts && doubts.step(0.02).is_none() && doubts.is_over()
    };
    let sound = FEET + Vec2::X * 80.0;
    let wonders = || Mind::Wonders(crate::hearing::alien_doubts(sound, FEET, 0.0), None);
    let (xenomorph, melter) = (MookKind::AlienXenomorph, MookKind::AlienMelter);
    for (kind, fall_speed, is_deep) in [
        (xenomorph, 345.0, false),
        (xenomorph, 355.0, true),
        (melter, 365.0, false),
        (melter, 375.0, true),
    ] {
        let land = |mind: Mind| {
            let mut alien = hunter(kind);
            alien.mind = mind;
            alien.land(kind, fall_speed, &mut Idle::default());
            alien.mind
        };
        let hunts = land(Mind::Runs(1, 1.0));
        let rests = matches!(hunts, Mind::Rests(left) if left == 0.4);
        assert_eq!(rests, is_deep, "{kind:?} {fall_speed}");
        assert_eq!(waits(&mut land(wonders()), 0.4), is_deep);
        let comes = Errand::to((20, 1), XENOMORPH);
        let calms_down = matches!(land(Mind::Comes(comes, 1.0)), Mind::Calm);
        assert_eq!(calms_down, is_deep);
    }
    let mut alien = hunter(melter);
    alien.mind = wonders();
    let hp = alien.hp - 1;
    alien.feel(&mut standing(-1.0), hp, true, 0.01);
    assert!(waits(&mut alien.mind, 0.7));
}

/// `AlienClimber.Damage`.
#[test]
fn a_blow_that_knocks_it_down_makes_it_wait() {
    for (alerted, falls, rests) in [
        (true, true, true),
        (true, false, false),
        (false, true, false),
    ] {
        let mut alien = Climber::new(MookKind::AlienMelter, FEET, alerted);
        let mut mook = standing(-1.0);
        let hp = alien.hp - 2;
        alien.feel(&mut mook, hp, falls, 0.01);
        assert!((alien.numb - 0.5).abs() < 0.001, "{}", alien.numb);
        assert_eq!(mook.stun, if falls { 0.3 } else { 0.0 });
        let waits = matches!(alien.mind, Mind::Rests(left) if left == 0.7);
        assert_eq!(waits, rests, "{alerted} {falls}");
        alien.feel(&mut mook, hp, falls, 0.5);
        assert!(alien.numb <= 0.001, "only once");
    }
}

/// `IsAboveAnEnemy`: from the edge of a ceiling it does not see a hero in the
/// air above it.
#[test]
fn it_does_not_drop_on_whom_is_above() {
    let grid = map(&["....", "....", "##..", "....", "....", "####"]);
    for (at, falls) in [(Vec2::new(29.0, 8.0), true), (Vec2::new(38.0, 60.0), false)] {
        let prey = [Prey { at, is_hero: true }];
        let mut me = me(&grid, MookKind::AlienFaceHugger, &prey);
        (me.feet, me.facing) = (Vec2::new(24.0, 28.0), 1.0);
        assert_eq!(me.is_above().is_some(), falls, "{at}");
    }
}
