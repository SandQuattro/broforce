//! `MentalState.Hiding`: the soldier with a jetpack who lies in the long grass, and
//! `MookJetpack`, who stays on the ground while he is calm.

use super::barrels::wait_until;
use super::beefy_satan::place_hero;
use super::city_props::doodad;
use super::climbers::{alien as enemy, at, cell, feet, idle, long_hall, mook, sounds};
use super::hearing::{asks, bang};
use super::long_grass::plant;
use super::*;
use crate::decor::GRASS;
use crate::doodads::{EnemyBullet, Mook, MookExtra, MookKind, update_mooks};
use crate::hearing::{Whisper, hear_sounds};
use crate::lurker::{hide_soldiers, leap_out, lurk};
use crate::vfx::VfxEvent;

/// Where he lies.
const BED: i32 = 20;
/// The cell of one who lies there and shows nothing.
const HIDDEN: (usize, usize) = (5, 6);
/// How high the jetpack takes him.
const FLIES_AT: f32 = 48.0;

/// A long hall with grass around the bed. The hero is far from it.
fn meadow() -> App {
    let mut app = long_hall(8, at(3, 1));
    let clumps = [BED - 1, BED].map(|x| doodad(GRASS, 0, x, 1));
    plant(&mut app, &clumps);
    app.add_systems(
        Update,
        (
            hide_soldiers.before(hear_sounds),
            (lurk, leap_out).chain().after(update_mooks),
        ),
    );
    app
}

fn soldier(app: &mut App, kind: MookKind, col: i32) -> Entity {
    enemy(app, kind, at(col, 1), false)
}

fn ambush() -> (App, Entity) {
    let mut app = meadow();
    let lurker = soldier(&mut app, MookKind::Jetpack, BED);
    run_for(&mut app, 2.0, idle());
    (app, lurker)
}

/// The hero stands still at `place`, in the air too, for so long or until `done`.
fn stay(
    app: &mut App,
    place: Vec2,
    seconds: f32,
    done: impl Fn(&mut App) -> bool,
) -> Option<usize> {
    (0..(seconds * 60.0) as usize).find(|_| {
        place_hero(app, place);
        let world = app.world_mut();
        let mut heroes = world.query::<&mut Player>();
        heroes.single_mut(world).unwrap().vel = Vec2::ZERO;
        step_app(app, idle());
        done(app)
    })
}

fn kill_hero(app: &mut App) {
    let world = app.world_mut();
    let mut lives = world.query::<&mut PlayerLife>();
    lives.single_mut(world).unwrap().dead = true;
}

fn has_gun(app: &App, soldier: Entity) -> bool {
    let gun = mook(app, soldier).gun;
    *app.world().get::<Visibility>(gun).unwrap() != Visibility::Hidden
}

fn shots(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&EnemyBullet>().iter(world).count()
}

fn is_hidden(app: &App, soldier: Entity) -> bool {
    cell(app, soldier) == HIDDEN && !has_gun(app, soldier)
}

/// `InitialSetup` with `canHideInGrass`.
#[test]
fn only_a_soldier_with_a_jetpack_lies_down_in_the_grass() {
    for (kind, col, hides) in [
        (MookKind::Jetpack, BED, true),
        (MookKind::Jetpack, BED + 3, false),
        (MookKind::Regular, BED, false),
        (MookKind::Bazooka, BED, false),
    ] {
        let mut app = meadow();
        kill_hero(&mut app);
        let soldier = soldier(&mut app, kind, col);
        let from = at(col, 1);
        for i in 0..240 {
            step_app(&mut app, idle());
            assert_eq!(is_hidden(&app, soldier), hides, "{kind:?} at {col}: {i}");
            let gone = feet(&app, soldier) - from;
            assert_eq!(gone.y, 0.0, "{kind:?} at {col} stays on the ground: {i}");
            assert!(!hides || gone.x == 0.0, "{i}");
        }
    }
}

/// `LookForEnemy` with `hidingLookXRange`: he does not mind on which side.
#[test]
fn he_jumps_out_when_the_hero_is_near() {
    for (away, sees) in [
        (Vec2::new(-62.0, 0.0), true),
        (Vec2::new(62.0, 0.0), true),
        (Vec2::new(-66.0, 0.0), false),
        (Vec2::new(66.0, 0.0), false),
        (Vec2::new(-40.0, 27.0), true),
        (Vec2::new(-40.0, 30.0), false),
    ] {
        let (mut app, lurker) = ambush();
        let hero = feet(&app, lurker) + away;
        let leaps = stay(&mut app, hero, 1.5, |app| !mook(app, lurker).grounded);
        assert_eq!(leaps.is_some(), sees, "{away}");
        assert_eq!(is_hidden(&app, lurker), !sees, "{away}");
        if sees {
            let soldier = mook(&app, lurker);
            assert_eq!(soldier.facing, away.x.signum(), "{away}");
            assert_eq!(soldier.vel.x, away.x.signum() * 5.0, "{away}");
            assert_eq!(sounds(&app, Sfx::MookLaugh), 1, "{away}");
        }
    }
}

#[test]
fn he_does_not_mind_a_dead_hero() {
    let (mut app, lurker) = ambush();
    kill_hero(&mut app);
    let hero = feet(&app, lurker) - Vec2::X * 30.0;
    let leaps = stay(&mut app, hero, 1.5, |app| !is_hidden(app, lurker));
    assert_eq!(leaps, None);
}

/// `JumpOutOfHiding`, `AnimateActualJumpingFrames`, and `jetpacksDelay`.
#[test]
fn he_leaps_with_a_somersault_and_takes_off() {
    let (mut app, lurker) = ambush();
    let bed = feet(&app, lurker);
    let hero = bed - Vec2::X * 40.0;
    stay(&mut app, hero, 1.0, |app| !mook(app, lurker).grounded).unwrap();
    let (mut top, mut rolls) = (0.0f32, vec![]);
    let mut heard = 0;
    for i in 1.. {
        stay(&mut app, hero, 0.02, |_| false);
        heard += sounds(&app, Sfx::MookAlert);
        let soldier = mook(&app, lurker);
        if soldier.grounded {
            assert!((28..=32).contains(&i), "he lands after {i}");
            break;
        }
        top = top.max(feet(&app, lurker).y - bed.y);
        if soldier.vel.y >= -150.0 {
            rolls.push(cell(&app, lurker));
            assert!(!has_gun(&app, lurker), "{i}");
        } else {
            assert_eq!(cell(&app, lurker).1, 2, "{i}");
            assert!(cell(&app, lurker).0 < 12, "{i}");
        }
        assert!(i < 60, "he stays in the air");
    }
    assert!((28.0..36.0).contains(&top), "{top}");
    assert!(
        rolls
            .iter()
            .all(|&(col, row)| (21..31).contains(&col) && row == 2)
    );
    rolls.dedup();
    assert!((12..=16).contains(&rolls.len()), "{rolls:?}");
    let flies = stay(&mut app, hero, 0.5, |app| !mook(app, lurker).grounded).unwrap();
    assert!((1..=5).contains(&flies), "{flies}");
    assert!(has_gun(&app, lurker));
    assert_eq!(shots(&mut app), 0);
    // `Wait` for 1 to 1.1 s.
    let shoots = stay(&mut app, hero, 1.0, |app| shots(app) > 0).unwrap();
    assert!((24..=36).contains(&shoots), "{shoots}");
    assert_eq!(heard, 0, "he only laughs");
    stay(&mut app, hero, 1.0, |_| false);
    let height = feet(&app, lurker).y - bed.y;
    assert!((height - FLIES_AT).abs() < 10.0, "{height}");
}

/// `FullyAlert`: he shoots where the hero was.
#[test]
fn he_stays_alert_when_the_hero_slips_away() {
    let (mut app, lurker) = ambush();
    let hero = feet(&app, lurker) - Vec2::X * 40.0;
    stay(&mut app, hero, 1.0, |app| !mook(app, lurker).grounded).unwrap();
    let shoots = stay(&mut app, at(3, 1), 1.5, |app| shots(app) > 0).unwrap();
    assert!((56..=70).contains(&shoots), "{shoots}");
    assert_eq!(mook(&app, lurker).facing, -1.0);
    assert!(!mook(&app, lurker).grounded, "he flies");
}

#[test]
fn he_falls_with_the_ground_under_him() {
    let (mut app, lurker) = ambush();
    let bed = feet(&app, lurker);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[0].fill(0);
    run_for(&mut app, 0.5, idle());
    assert!(feet(&app, lurker).y < bed.y - 30.0);
}

/// Whether he rolls in the air.
fn rolls(app: &App, soldier: Entity) -> bool {
    matches!(cell(app, soldier), (21..31, 2))
}

/// `lastHidingTime`: without a landing he rolls for two seconds.
#[test]
fn he_does_not_roll_for_ever() {
    let (mut app, lurker) = ambush();
    let hero = feet(&app, lurker) - Vec2::X * 40.0;
    stay(&mut app, hero, 1.0, |app| rolls(app, lurker)).unwrap();
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[0].fill(0);
    stay(&mut app, hero, 1.9, |_| false);
    assert!(rolls(&app, lurker));
    stay(&mut app, hero, 0.2, |_| false);
    assert!(!rolls(&app, lurker) && has_gun(&app, lurker));
    assert!(!mook(&app, lurker).grounded, "he flies");
}

#[test]
fn a_stun_ends_the_somersault() {
    let (mut app, lurker) = ambush();
    let hero = feet(&app, lurker) - Vec2::X * 40.0;
    stay(&mut app, hero, 1.0, |app| rolls(app, lurker)).unwrap();
    app.world_mut().get_mut::<Mook>(lurker).unwrap().stun = 1.0;
    stay(&mut app, hero, 0.05, |_| false);
    assert!(!rolls(&app, lurker) && has_gun(&app, lurker));
}

/// `HearSound` and `PerformHearSoundAnimation`.
#[test]
fn a_sound_makes_him_look_out_of_the_grass() {
    let (mut app, lurker) = ambush();
    let bed = feet(&app, lurker);
    bang(&mut app, bed + Vec2::X * 165.0);
    let asks_after = wait_until(&mut app, "he asks", |app| asks(app, lurker));
    assert!((5..=68).contains(&asks_after), "{asks_after}");
    assert_eq!(sounds(&app, Sfx::MookConfused), 1);
    let mut looks = vec![];
    for _ in 0..90 {
        looks.push(cell(&app, lurker));
        assert!(!has_gun(&app, lurker));
        assert_eq!(feet(&app, lurker), bed);
        step_app(&mut app, idle());
    }
    let peeps = looks.iter().rposition(|&look| look != HIDDEN).unwrap();
    assert!((71..=75).contains(&peeps), "{peeps}");
    let still = looks.iter().filter(|look| [9, 11, 14].contains(&look.0));
    assert!((43..=47).contains(&still.count()), "{looks:?}");
    looks.dedup();
    let cells: Vec<_> = (5..20).map(|col| (col, 6)).chain([HIDDEN]).collect();
    assert_eq!(looks, cells);
    // He is still on the watch.
    let leaps = |app: &mut App| !mook(app, lurker).grounded;
    assert!(stay(&mut app, bed - Vec2::X * 40.0, 1.0, leaps).is_some());
}

/// `hearingRangeX` of 50 px and `hearingRangeY` of 0 with the 120 px of a blast.
#[test]
fn he_hears_only_what_is_near() {
    for (away, hears) in [
        (Vec2::new(175.0, 0.0), false),
        (Vec2::new(-165.0, 0.0), true),
        (Vec2::new(100.0, 115.0), true),
        (Vec2::new(100.0, 125.0), false),
    ] {
        let (mut app, lurker) = ambush();
        let bed = feet(&app, lurker);
        bang(&mut app, bed + away);
        let asked = (0..75).any(|_| {
            step_app(&mut app, idle());
            asks(&app, lurker)
        });
        assert_eq!(asked, hears, "{away}");
    }
}

/// `SetRevealed`: he turns to where the blow came from.
#[test]
fn a_blow_drives_him_out() {
    for by in [-200.0, 200.0] {
        let (mut app, lurker) = ambush();
        kill_hero(&mut app);
        let bed = feet(&app, lurker);
        app.world_mut()
            .write_message(Whisper::Blow { whom: lurker, by });
        run_for(&mut app, 0.05, idle());
        assert!(has_gun(&app, lurker));
        assert_eq!(cell(&app, lurker), (0, 7), "he stands and looks round");
        wait_until(&mut app, "he asks", |app| asks(app, lurker));
        run_for(&mut app, 0.05, idle());
        assert_eq!(mook(&app, lurker).facing, -by.signum());
        // `IsSuspicious`.
        run_for(&mut app, 2.0, idle());
        let height = feet(&app, lurker).y - bed.y;
        assert!((height - FLIES_AT).abs() < 10.0, "{height}");
    }
}

#[test]
fn a_silent_blow_drives_him_out() {
    let (mut app, lurker) = ambush();
    app.world_mut().write_message(Whisper::Prick(lurker));
    run_for(&mut app, 0.05, idle());
    assert!(!is_hidden(&app, lurker));
}

#[test]
fn fear_drives_him_out() {
    type Upset = fn(&mut Mook, &mut MookExtra);
    let upsets: [(&str, Upset); 4] = [
        ("panic", |_, ex| ex.panic = 1.0),
        ("fire", |_, ex| ex.burning = 1.0),
        ("dance", |_, ex| ex.dance = 1.0),
        ("stun", |mook, _| mook.stun = 1.0),
    ];
    for (what, upset) in upsets {
        let (mut app, lurker) = ambush();
        let world = app.world_mut();
        let mut soldiers = world.query::<(&mut Mook, &mut MookExtra)>();
        let (mut mook, mut ex) = soldiers.get_mut(world, lurker).unwrap();
        upset(&mut mook, &mut ex);
        run_for(&mut app, 0.05, idle());
        assert!(!is_hidden(&app, lurker), "{what}");
        run_for(&mut app, 0.5, idle());
        assert!(!is_hidden(&app, lurker), "{what}");
        assert_eq!(feet(&app, lurker).y, 8.0, "{what}");
    }
}

/// `MookJetpack.Update`: the jetpack starts 0.55 s after the alert.
#[test]
fn an_alerted_soldier_takes_off() {
    let mut app = long_hall(8, at(3, 1));
    let soldier = soldier(&mut app, MookKind::Jetpack, 25);
    run_for(&mut app, 1.0, idle());
    assert!(mook(&app, soldier).grounded);
    let ground = feet(&app, soldier);
    let flames = |app: &App| {
        let puffs = app.world().resource::<Messages<VfxEvent>>();
        let mut new = puffs.iter_current_update_messages();
        new.any(|puff| matches!(puff, VfxEvent::FlamePuff { .. }))
    };
    assert!(!flames(&app));
    let hero = Vec2::new(ground.x - 100.0, ground.y);
    place_hero(&mut app, hero);
    alert_soldier(&mut app, soldier);
    let flies = stay(&mut app, hero, 1.0, |app| flames(app)).unwrap();
    assert!((32..=35).contains(&flies), "{flies}");
    stay(&mut app, hero, 1.5, |_| false);
    let height = feet(&app, soldier).y - ground.y;
    assert!((height - FLIES_AT).abs() < 10.0, "{height}");
    // He does not come down when he has lost the hero.
    place_hero(&mut app, at(3, 1));
    run_for(&mut app, 2.0, idle());
    let height = feet(&app, soldier).y - ground.y;
    assert!((height - FLIES_AT).abs() < 10.0, "{height}");
}
