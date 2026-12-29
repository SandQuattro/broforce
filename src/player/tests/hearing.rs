//! `HearSound` of the aliens: a sound makes a calm one curious and turns an
//! alerted one round.

use super::barrels::wait_until;
use super::beefy_satan::place_hero;
use super::climbers::{alien, at, cave, feet, hanging, hunts, idle, long_hall, mook};
use super::*;
use crate::alarms::Alert;
use crate::doodads::{Mook, MookExtra, MookKind};
use crate::hearing::Whisper;

const HUGGER: MookKind = MookKind::AlienFaceHugger;
const XENOMORPH: MookKind = MookKind::AlienXenomorph;
const MELTER: MookKind = MookKind::AlienMelter;
const BRUTE: MookKind = MookKind::AlienBrute;

/// The hero is shut in on the left; nobody in the hall on the right sees him.
fn den() -> App {
    let rock = "#".repeat(60);
    let air = format!("#...#{}#", ".".repeat(54));
    let mut rows = vec![rock.as_str()];
    rows.extend([air.as_str(); 5]);
    rows.push(&rock);
    cave(&rows, at(2, 1))
}

/// A blast is heard 120 px away.
pub(super) fn bang(app: &mut App, pos: Vec2) {
    app.world_mut().write_message(Explosion {
        pos,
        radius: 1.0,
        damage: 0,
        ..default()
    });
}

fn face(app: &mut App, alien: Entity, side: f32) {
    app.world_mut().get_mut::<Mook>(alien).unwrap().facing = side;
}

/// The hero holds the keys of a press for some frames.
fn press(app: &mut App, mut keys: PlayerInput) {
    for _ in 0..4 {
        step_app(app, keys);
        (keys.fire_just_pressed, keys.melee_just_pressed) = (false, false);
    }
}

fn heard(app: &App, sfx: Sfx) -> usize {
    let sounds = app.world().resource::<Messages<Sfx>>();
    let new = sounds.iter_current_update_messages();
    new.filter(|&&sound| sound == sfx).count()
}

/// The question marks over `alien` in the last frame.
pub(super) fn asks(app: &App, alien: Entity) -> bool {
    let signs = app.world().resource::<Messages<VfxEvent>>();
    let mut new = signs.iter_current_update_messages();
    new.any(|sign| matches!(sign, VfxEvent::QuestionBubble { whom, .. } if *whom == alien))
}

fn whispers(app: &App) -> Vec<Whisper> {
    let all = app.world().resource::<Messages<Whisper>>();
    all.iter_current_update_messages().copied().collect()
}

fn around(whisper: &Whisper) -> (Vec2, Vec2) {
    let Whisper::Around { at, reach } = whisper else {
        panic!("{whisper:?}");
    };
    (*at, *reach)
}

/// Whether it asks within `seconds`.
fn wonders(app: &mut App, alien: Entity, seconds: f32) -> bool {
    (0..(seconds * 60.0) as usize).any(|_| {
        step_app(app, idle());
        asks(app, alien)
    })
}

/// `XenomorphAI.HearSound` of a calm one.
#[test]
fn a_curious_alien_goes_to_the_sound() {
    for (kind, voice, speed) in [
        (XENOMORPH, Sfx::XenoConfused, 90.0),
        (HUGGER, Sfx::HuggerConfused, 90.0),
        (MELTER, Sfx::MelterConfused, 45.0),
    ] {
        let mut app = den();
        let alien = alien(&mut app, kind, at(20, 1), false);
        face(&mut app, alien, -1.0);
        step_app(&mut app, idle());
        let sound = at(28, 1);
        bang(&mut app, sound);
        step_app(&mut app, idle());
        let wait = wait_until(&mut app, "it asks", |app| asks(app, alien));
        assert!((4..=68).contains(&wait), "{kind:?}: {wait}");
        assert_eq!(heard(&app, voice), 1, "{kind:?}");
        let stands_at = feet(&app, alien);
        wait_until(&mut app, "it turns", |app| mook(app, alien).facing > 0.0);
        assert!((feet(&app, alien).x - stands_at.x).abs() < 1.0, "{kind:?}");
        wait_until(&mut app, "it goes", |app| mook(app, alien).vel.x == speed);
        wait_until(&mut app, "it is there", |app| {
            let gap = feet(app, alien).x - sound.x;
            gap.abs() < 8.0
        });
        assert!(!hunts(&app, alien), "{kind:?}");
        // It stays there, looks round, and does not mind other sounds.
        run_for(&mut app, 2.0, idle());
        bang(&mut app, sound + Vec2::X * 80.0);
        assert!(!wonders(&mut app, alien, 0.5), "{kind:?}");
        let side = mook(&app, alien).facing;
        let turns = (0..1200).any(|_| {
            step_app(&mut app, idle());
            mook(&app, alien).facing != side
        });
        assert!(turns, "{kind:?}");
        assert!((feet(&app, alien).x - sound.x).abs() < 16.0, "{kind:?}");
    }
}

/// `XenomorphAI.Update` of one that follows a path.
#[test]
fn on_its_way_to_a_sound_it_notices_the_hero() {
    let mut app = den();
    let alien = alien(&mut app, XENOMORPH, at(20, 1), false);
    bang(&mut app, at(30, 1));
    wait_until(&mut app, "it goes", |app| mook(app, alien).vel.x == 90.0);
    run_for(&mut app, 0.2, idle());
    assert!(!hunts(&app, alien));
    place_hero(&mut app, at(40, 1));
    run_for(&mut app, 0.1, idle());
    assert!(hunts(&app, alien));
}

#[test]
fn a_stunned_alien_does_not_listen() {
    let mut app = den();
    let alien = alien(&mut app, XENOMORPH, at(20, 1), false);
    app.world_mut().get_mut::<Mook>(alien).unwrap().stun = 0.5;
    bang(&mut app, at(27, 1));
    assert!(!wonders(&mut app, alien, 2.0));
}

/// `hearingRangeX` and `hearingRangeY` with the 120 px of a blast.
#[test]
fn an_alien_hears_only_what_is_near() {
    for (kind, away, hears) in [
        (XENOMORPH, Vec2::new(215.0, 0.0), true),
        (XENOMORPH, Vec2::new(225.0, 0.0), false),
        (XENOMORPH, Vec2::new(100.0, 165.0), true),
        (XENOMORPH, Vec2::new(100.0, 175.0), false),
        (HUGGER, Vec2::new(155.0, 0.0), true),
        (HUGGER, Vec2::new(165.0, 0.0), false),
        (HUGGER, Vec2::new(30.0, 115.0), true),
        (HUGGER, Vec2::new(30.0, 125.0), false),
        (MELTER, Vec2::new(155.0, 0.0), true),
        (MELTER, Vec2::new(165.0, 0.0), false),
        (BRUTE, Vec2::new(215.0, 0.0), true),
        (BRUTE, Vec2::new(225.0, 0.0), false),
        (MookKind::Pig, Vec2::new(40.0, 0.0), false),
    ] {
        let mut app = den();
        let alien = alien(&mut app, kind, at(20, 1), false);
        let from = feet(&app, alien);
        bang(&mut app, from + away);
        assert_eq!(wonders(&mut app, alien, 1.3), hears, "{kind:?} {away}");
    }
}

/// `XenomorphAI.HearSound` within half of its hearing range.
#[test]
fn a_sound_beside_a_xenomorph_alerts_it() {
    for (kind, away, alerts) in [
        (XENOMORPH, Vec2::new(45.0, 20.0), true),
        (XENOMORPH, Vec2::new(55.0, 20.0), false),
        (XENOMORPH, Vec2::new(45.0, 30.0), false),
        (HUGGER, Vec2::new(10.0, 0.0), false),
    ] {
        let mut app = den();
        let alien = alien(&mut app, kind, at(20, 1), false);
        let from = feet(&app, alien);
        bang(&mut app, from + away);
        run_for(&mut app, 0.05, idle());
        assert_eq!(hunts(&app, alien), alerts, "{kind:?} {away}");
    }
}

/// `wallAttachDirection`.
#[test]
fn an_alien_on_a_ceiling_does_not_listen() {
    let mut app = den();
    let alien = hanging(&mut app, HUGGER, at(20, 5));
    let from = feet(&app, alien);
    bang(&mut app, from + Vec2::X * 40.0);
    assert!(!wonders(&mut app, alien, 1.5));
}

/// The hero at column 30, and a step at column 24 where an alien has no room to
/// walk about.
fn step() -> App {
    let (rock, air) = ("#".repeat(40), format!("#{}#", ".".repeat(38)));
    let step = format!("#{}#{}#", ".".repeat(23), ".".repeat(14));
    cave(&[&rock, &air, &air, &air, &step, &rock], at(30, 1))
}

/// `LookForEnemy`.
#[test]
fn a_calm_melter_sees_only_what_is_in_front() {
    for (side, sees) in [(-1.0, false), (1.0, true)] {
        let mut app = step();
        let alien = alien(&mut app, MELTER, at(24, 2), false);
        face(&mut app, alien, side);
        run_for(&mut app, 1.0, idle());
        let ex = app.world().get::<MookExtra>(alien).unwrap();
        assert_eq!(ex.suicide_armed, sees, "{side}");
    }
}

/// The hero stands behind it and shoots.
#[test]
fn a_shot_shows_an_alien_where_the_hero_is() {
    for (keys, turns) in [
        (PlayerInput::default(), false),
        (
            PlayerInput {
                fire_held: true,
                fire_just_pressed: true,
                ..Default::default()
            },
            true,
        ),
        (
            PlayerInput {
                melee_held: true,
                melee_just_pressed: true,
                ..Default::default()
            },
            false,
        ),
    ] {
        let mut app = step();
        let alien = alien(&mut app, XENOMORPH, at(24, 2), false);
        face(&mut app, alien, -1.0);
        press(&mut app, keys);
        let has_asked = wonders(&mut app, alien, 1.2);
        assert_eq!(has_asked, turns);
        if turns {
            let wait = wait_until(&mut app, "it sees him", |app| hunts(app, alien));
            assert!(wait <= 28, "it looks before it goes: {wait}");
        }
    }
}

/// `AlienXenomorph.PlayGreetingSound` and `Map.BotherNearbyMooks`.
#[test]
fn the_cry_of_a_xenomorph_draws_the_others() {
    let mut app = den();
    let [crier, near, far] = [20, 25, 29].map(|col| alien(&mut app, XENOMORPH, at(col, 1), false));
    for alien in [near, far] {
        face(&mut app, alien, 1.0);
    }
    app.world_mut().write_message(Alert {
        at: at(20, 1),
        reach: Vec2::splat(8.0),
        hero: None,
    });
    wait_until(&mut app, "it cries", |app| heard(app, Sfx::XenoAlert) == 1);
    let cries: Vec<_> = whispers(&app).iter().map(around).collect();
    assert_eq!(cries, [(feet(&app, crier), Vec2::new(80.0, 32.0))]);
    let mut asked = [false; 2];
    for _ in 0..75 {
        step_app(&mut app, idle());
        for (asked, alien) in asked.iter_mut().zip([near, far]) {
            *asked |= asks(&app, alien);
        }
    }
    let place = |alien| feet(&app, alien).x;
    assert_eq!(asked, [true, false], "{}", place(near));
}

/// `TestVanDammeAnim.Land` and `Mook.Damage`.
#[test]
fn a_hard_landing_and_a_blow_are_whispers() {
    for (height, is_heard) in [(8.0, false), (16.0, true)] {
        let mut app = long_hall(5, at(5, 1) + Vec2::Y * height);
        let mut heard = vec![];
        for _ in 0..40 {
            step_app(&mut app, idle());
            heard.extend(whispers(&app));
        }
        assert_eq!(!heard.is_empty(), is_heard, "{height}: {heard:?}");
        if let Some(whisper) = heard.first() {
            let (place, reach) = around(whisper);
            assert!((place - at(5, 1)).length() < 1.0, "{place}");
            assert_eq!(reach, Vec2::new(24.0, 16.0));
        }
    }
    // A bullet of the hero in one who survives it.
    let mut app = long_hall(5, at(5, 1));
    let foe = alien(&mut app, BRUTE, at(9, 1), false);
    let shot = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..Default::default()
    };
    press(&mut app, shot);
    wait_until(&mut app, "it hits", |app| !whispers(app).is_empty());
    let hits = whispers(&app);
    let from = |whisper: &Whisper| match whisper {
        Whisper::Blow { whom, by } if *whom == foe => *by,
        _ => panic!("{whisper:?}"),
    };
    assert!(hits.iter().map(from).all(|by| by > 200.0), "{hits:?}");
}

/// `Mook.Damage`: it hears a shot that has come from far away.
#[test]
fn a_struck_xenomorph_looks_for_the_shooter() {
    for by in [-300.0_f32, 300.0] {
        let mut app = den();
        let alien = alien(&mut app, XENOMORPH, at(30, 1), false);
        face(&mut app, alien, by.signum());
        app.world_mut()
            .write_message(Whisper::Blow { whom: alien, by });
        assert!(wonders(&mut app, alien, 1.3), "{by}");
        run_for(&mut app, 1.4, idle());
        assert_eq!(mook(&app, alien).facing, -by.signum(), "{by}");
        assert!(mook(&app, alien).vel.x * by < 0.0, "{by}");
    }
}

/// `PolymorphicAI.HearSound` and `DoSuspiciousThink` of the brute.
#[test]
fn a_brute_turns_to_a_sound_and_stays() {
    let mut app = den();
    let brute = alien(&mut app, BRUTE, at(20, 1), false);
    step_app(&mut app, idle());
    let from = feet(&app, brute);
    bang(&mut app, from + Vec2::X * 40.0);
    step_app(&mut app, idle());
    let wait = wait_until(&mut app, "it asks", |app| asks(app, brute));
    assert!((10..=68).contains(&wait), "{wait}");
    assert_eq!(heard(&app, Sfx::BruteConfused), 1);
    for _ in 0..180 {
        step_app(&mut app, idle());
        assert_eq!(mook(&app, brute).vel.x, 0.0);
    }
    assert_eq!(mook(&app, brute).facing, 1.0);
    let ex = app.world().get::<MookExtra>(brute).unwrap();
    assert!(!ex.brute.on);
    // Once more, from the other side.
    bang(&mut app, from - Vec2::X * 40.0);
    let turns = wait_until(&mut app, "it turns", |app| mook(app, brute).facing < 0.0);
    assert!((20..=25).contains(&turns), "after 0.35 s: {turns}");
}

/// `PolymorphicAI.HearSound` of an alerted one.
#[test]
fn an_alerted_brute_turns_to_a_sound_behind_him() {
    for (away, turns) in [(60.0, true), (10.0, false), (-60.0, false)] {
        let mut app = den();
        let brute = alien(&mut app, BRUTE, at(30, 1), false);
        face(&mut app, brute, -1.0);
        app.world_mut()
            .get_mut::<MookExtra>(brute)
            .unwrap()
            .brute
            .on = true;
        run_for(&mut app, 0.2, idle());
        assert!(mook(&app, brute).vel.x < 0.0, "it walks to the hero");
        let from = feet(&app, brute);
        bang(&mut app, from + Vec2::X * away);
        let mut sides = vec![];
        for _ in 0..34 {
            step_app(&mut app, idle());
            sides.push(mook(&app, brute).facing);
        }
        let at = sides.iter().position(|&side| side > 0.0);
        assert_eq!(at.is_some(), turns, "{away}");
        if let Some(frame) = at {
            assert!((20..=25).contains(&frame), "{away}: {frame}");
            assert_eq!(sides.last(), Some(&1.0), "he looks there for a while");
            assert!(mook(&app, brute).vel.x.abs() < 0.1);
        }
    }
}

/// `AlienMelterAI.HearSound`.
#[test]
fn a_melter_rolls_to_a_sound() {
    for (away, side) in [(40.0, 1.0), (10.0, -1.0)] {
        let mut app = den();
        let melter = alien(&mut app, MELTER, at(30, 1), false);
        face(&mut app, melter, -1.0);
        let mut ex = app.world_mut().get_mut::<MookExtra>(melter).unwrap();
        (ex.suicide_armed, ex.suicide_timer) = (true, 3.0);
        step_app(&mut app, idle());
        let from = feet(&app, melter);
        bang(&mut app, from + Vec2::X * away);
        run_for(&mut app, 0.05, idle());
        assert_eq!(mook(&app, melter).facing, side, "{away}");
    }
}

/// `Alien.FallDamage`: it runs off an edge after the hero.
#[test]
fn a_deep_fall_makes_an_alien_wait() {
    for (kind, height, waits) in [
        (XENOMORPH, 3, false),
        (XENOMORPH, 5, true),
        (HUGGER, 3, false),
        (HUGGER, 5, true),
    ] {
        let (rock, air) = ("#".repeat(40), format!("#{}#", ".".repeat(38)));
        let cliff = format!("#{}{}", ".".repeat(24), "#".repeat(15));
        let mut rows = vec![rock.as_str(), &air, &air, &air];
        rows.extend(vec![cliff.as_str(); height]);
        rows.push(&rock);
        let mut app = cave(&rows, at(6, 1));
        let alien = alien(&mut app, kind, at(27, 1 + height as i32), true);
        wait_until(&mut app, "it falls", |app| mook(app, alien).vel.y < -200.0);
        wait_until(&mut app, "it lands", |app| mook(app, alien).grounded);
        let mut stands = 0;
        for _ in 0..60 {
            step_app(&mut app, idle());
            stands += usize::from(mook(&app, alien).vel.x.abs() < 1.0);
        }
        let expected = if waits { 10..=24 } else { 0..=0 };
        assert!(expected.contains(&stands), "{kind:?} {height}: {stands}");
    }
}
