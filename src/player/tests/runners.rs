//! Those who run at the hero in the game: the mooks without a skin, the bombers, and
//! the dogs (`SkinlessMookAI`, `SuicideAI`, `DogAI`).

use super::barrels::wait_until;
use super::beefy_satan::place_hero;
use super::climbers::{alien as enemy, at, cell, idle, long_hall, mook, sounds};
use super::hearing::{asks, bang};
use super::*;
use crate::alarms::Alert;
use crate::doodads::{Mook, MookCorpse, MookExtra, MookKind, ThrownMook};
use crate::hearing::Whisper;
use crate::player::bros::spawn_strike;
use crate::scenes::{Acting, Order};
use crate::terrain::{OneWayPlatform, OneWayPlatforms};

const RUNNERS: [MookKind; 6] = [
    MookKind::Skinless,
    MookKind::Suicide,
    MookKind::UndeadBomber,
    MookKind::Dog,
    MookKind::MegaDog,
    MookKind::HellDog,
];

/// A long hall with the hero at its left end, and an enemy who looks to the right.
fn post(kind: MookKind, col: i32) -> (App, Entity) {
    let mut app = long_hall(8, at(2, 1));
    let foe = enemy(&mut app, kind, at(col, 1), false);
    app.world_mut().get_mut::<Mook>(foe).unwrap().facing = 1.0;
    (app, foe)
}

fn extra(app: &App, foe: Entity) -> &MookExtra {
    app.world().get::<MookExtra>(foe).unwrap()
}

fn place(app: &App, foe: Entity) -> Vec2 {
    let below = extra(app, foe).kind.frame_dims().2;
    let tf = app.world().get::<Transform>(foe).unwrap();
    tf.translation.truncate() - Vec2::Y * below
}

fn hero_dies(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn whispers(app: &App) -> Vec<Whisper> {
    let all = app.world().resource::<Messages<Whisper>>();
    all.iter_current_update_messages().copied().collect()
}

/// Where he was until he blew himself up.
pub(super) fn last_place(app: &mut App, bomber: Entity) -> Vec2 {
    let mut last = place(app, bomber);
    for _ in 0..300 {
        step_app(app, idle());
        if app.world().get::<MookExtra>(bomber).is_none() {
            return last;
        }
        last = place(app, bomber);
    }
    panic!("he is still there: {last}");
}

/// He does nothing but press the trigger.
fn bite(app: &mut App, dog: Entity) {
    let bites = Acting::new(vec![Order::Fire(9.0)]);
    app.world_mut().entity_mut(dog).insert(bites);
}

/// `PlaySpecialSound`: 20 px before him, and heard 70 px away.
#[test]
fn the_scream_of_a_runner_is_heard_around_him() {
    for (kind, scream) in [
        (MookKind::Skinless, Sfx::SkinlessScream),
        (MookKind::Suicide, Sfx::SuicideScream),
        (MookKind::UndeadBomber, Sfx::BomberCharge),
    ] {
        let (mut app, runner) = post(kind, 30);
        alert_soldier(&mut app, runner);
        wait_until(&mut app, "he screams", |app| sounds(app, scream) > 0);
        let [Whisper::Cry { at, range }] = whispers(&app)[..] else {
            panic!("{kind:?}: {:?}", whispers(&app));
        };
        let gap = at - place(&app, runner);
        assert!((gap.x + 20.0).abs() < 1.0 && gap.y.abs() < 1.0, "{gap}");
        assert_eq!(range, 70.0);
        assert!(extra(&app, runner).mind.has_screamed());
    }
}

/// `MookDog.PlayGreetingSound`.
#[test]
fn the_bark_of_a_dog_rouses_the_others() {
    for (kind, bark) in [
        (MookKind::Dog, Sfx::DogAlert),
        (MookKind::HellDog, Sfx::HellDogAlert),
    ] {
        let (mut app, dog) = post(kind, 30);
        alert_soldier(&mut app, dog);
        wait_until(&mut app, "he barks", |app| sounds(app, bark) > 0);
        let [Whisper::Around { at, reach }] = whispers(&app)[..] else {
            panic!("{:?}", whispers(&app));
        };
        assert_eq!((at, reach), (place(&app, dog), Vec2::new(80.0, 32.0)));
    }
    let (mut app, soldier) = post(MookKind::Regular, 30);
    alert_soldier(&mut app, soldier);
    wait_until(&mut app, "he greets", |app| sounds(app, Sfx::MookAlert) > 0);
    assert_eq!(whispers(&app).len(), 0);
}

/// `hearingRangeX` and `hearingRangeY`, and the 120 px of a blast.
#[test]
fn everybody_has_his_own_ears() {
    use MookKind::*;
    for (kind, reach) in [
        (Skinless, Vec2::new(170.0, 120.0)),
        (Suicide, Vec2::new(220.0, 170.0)),
        (UndeadBomber, Vec2::new(220.0, 170.0)),
        (Dog, Vec2::new(220.0, 170.0)),
        (MegaDog, Vec2::new(220.0, 170.0)),
        (HellDog, Vec2::new(220.0, 170.0)),
        (Warlock, Vec2::new(170.0, 120.0)),
        (HellBoomer, Vec2::new(120.0, 120.0)),
        (SoulCatcher, Vec2::new(120.0, 120.0)),
        (HellBigGuy, Vec2::new(120.0, 120.0)),
        (Scout, Vec2::new(470.0, 270.0)),
    ] {
        for (axis, by, hears) in [
            (Vec2::X, -1.0, true),
            (Vec2::X, 1.0, false),
            (Vec2::Y, -1.0, true),
            (Vec2::Y, 1.0, false),
        ] {
            let mut app = long_hall(20, at(37, 1));
            // Nobody sees him.
            app.world_mut()
                .resource_mut::<ActiveSpecialBuffs>()
                .brodator
                .stealth_time = 99.0;
            let foe = enemy(&mut app, kind, at(5, 1), false);
            step_app(&mut app, idle());
            let from = place(&app, foe);
            bang(&mut app, from + axis * (reach + by));
            let mut notices = false;
            for _ in 0..75 {
                step_app(&mut app, idle());
                let ex = extra(&app, foe);
                notices |= asks(&app, foe) || ex.mind.is_curious() || ex.mind.is_alert();
            }
            assert_eq!(notices, hears, "{kind:?} {axis} {by}");
        }
    }
}

/// `MookDog.RunFiring`: only the jaws of one who leaps are dangerous.
#[test]
fn a_dog_bites_only_at_the_end_of_his_leap() {
    for kind in [MookKind::Dog, MookKind::MegaDog, MookKind::HellDog] {
        let (mut app, dog) = post(kind, 12);
        rouse(&mut app, dog);
        let mut leap = None;
        for frame in 0..600 {
            step_app(&mut app, idle());
            if hero_dies(&mut app) {
                let time = (frame - leap.unwrap()) as f32 / 60.0;
                assert!((0.11..0.29).contains(&time), "{kind:?}: {time}");
                break;
            }
            let cry = kind.leap_cry();
            if sounds(&app, cry) > 0 {
                leap = Some(frame);
            }
        }
        assert!(hero_dies(&mut app), "{kind:?}");

        let (mut app, dog) = post(kind, 12);
        let hero = player_state(&mut app).0;
        let beside = place(&app, dog) - Vec2::X * 6.0;
        place_hero(&mut app, beside);
        let mut ex = app.world_mut().get_mut::<MookExtra>(dog).unwrap();
        ex.mind.leap_out(hero, -1.0, 1.0);
        run_for(&mut app, 0.8, idle());
        assert!(!hero_dies(&mut app), "{kind:?} only stands beside him");
        bite(&mut app, dog);
        run_for(&mut app, 0.1, idle());
        assert!(hero_dies(&mut app), "{kind:?}");
    }
}

/// `MookDog.Damage`: `damagedDisableAttackTime` after a blow.
#[test]
fn a_dog_cannot_bite_right_after_a_blow() {
    for (is_blow, time) in [(true, 0.3), (false, 0.0)] {
        let (mut app, dog) = post(MookKind::MegaDog, 12);
        let beside = place(&app, dog) - Vec2::X * 6.0;
        place_hero(&mut app, beside);
        let from = place(&app, dog) + Vec2::Y * 8.0;
        let world = app.world_mut();
        if is_blow {
            let commands = &mut world.commands();
            spawn_strike(commands, "", from, Vec2::splat(4.0), 1, 1, Vec2::ZERO);
        } else {
            let bullet = Bullet {
                vel: Vec2::ZERO,
                life: 0.1,
                anim_time: 0.0,
                def: bro_defs::BROS[0].projectile,
                pierce_left: 1,
                hit_cooldown: 0.0,
            };
            let tf = Transform::from_translation(from.extend(0.0));
            world.spawn((bullet, Sprite::default(), tf));
        }
        bite(&mut app, dog);
        let whole = extra(&app, dog).hp;
        let frames = wait_until(&mut app, "he bites", hero_dies);
        assert!(extra(&app, dog).hp < whole);
        let bites = frames as f32 / 60.0;
        assert!((bites - time).abs() < 0.05, "{is_blow}: {bites}");
    }
}

/// `DogAI.GetInput`: he presses nothing as long as a blow carries him away.
#[test]
fn a_blown_dog_does_not_steer() {
    let (mut app, dog) = post(MookKind::Dog, 30);
    rouse(&mut app, dog);
    wait_until(&mut app, "he runs", |app| mook(app, dog).vel.x < -100.0);
    for (blast, runs) in [(30.0, true), (300.0, false)] {
        let mut ex = app.world_mut().get_mut::<MookExtra>(dog).unwrap();
        ex.blast_x = blast;
        run_for(&mut app, 0.3, idle());
        let speed = mook(&app, dog).vel.x;
        assert_eq!(speed < -100.0, runs, "{blast}: {speed}");
    }
}

/// Nothing slows one down who flies and presses nothing.
#[test]
fn a_soldier_in_the_air_keeps_his_speed() {
    let (mut app, foe) = post(MookKind::Regular, 20);
    let mut soldier = app.world_mut().get_mut::<Mook>(foe).unwrap();
    (soldier.vel, soldier.grounded) = (Vec2::new(40.0, 200.0), false);
    run_for(&mut app, 0.2, idle());
    assert!(!mook(&app, foe).grounded);
    assert_eq!(mook(&app, foe).vel.x, 40.0);
}

/// `MookDog.PlayGreetingSound` comes later, and the sign of `HearSound` at once.
#[test]
fn a_dog_who_hears_a_shot_starts_at_once() {
    let (mut app, dog) = post(MookKind::Dog, 30);
    step_app(&mut app, idle());
    let from = place(&app, dog) + Vec2::X * 100.0;
    bang(&mut app, from);
    let mut signs = 0;
    for _ in 0..4 {
        step_app(&mut app, idle());
        let all = app.world().resource::<Messages<VfxEvent>>();
        let new = all.iter_current_update_messages();
        signs += new
            .filter(|sign| matches!(sign, VfxEvent::AlertBubble { .. }))
            .count();
        assert_eq!(sounds(&app, Sfx::DogAlert), 0);
    }
    assert_eq!(signs, 1);
}

/// `TestVanDammeAnim.IsIncapacitated`: his fuse burns down, and nobody presses the
/// trigger until he comes round.
#[test]
fn a_stunned_bomber_blows_himself_up_when_he_comes_round() {
    for paint in [Color::WHITE, Color::srgb(0.5, 0.8, 1.0)] {
        let (mut app, bomber) = post(MookKind::Suicide, 36);
        rouse(&mut app, bomber);
        run_for(&mut app, 1.0, idle());
        app.world_mut().get_mut::<Mook>(bomber).unwrap().stun = 5.0;
        app.world_mut().get_mut::<Sprite>(bomber).unwrap().color = paint;
        run_for(&mut app, 4.9, idle());
        assert!(app.world().get::<MookExtra>(bomber).is_some());
        run_for(&mut app, 0.2, idle());
        assert!(app.world().get::<MookExtra>(bomber).is_none());
    }
}

/// `MookSuicideUndead.Land` after `hasCharged`.
#[test]
fn only_a_leap_of_his_charge_ends_an_undead_bomber() {
    for screams in [false, true] {
        let (mut app, bomber) = post(MookKind::UndeadBomber, 36);
        if screams {
            let mut ex = app.world_mut().get_mut::<MookExtra>(bomber).unwrap();
            ex.mind.light_fuse();
        }
        let mut tf = app.world_mut().get_mut::<Transform>(bomber).unwrap();
        tf.translation.y += 30.0;
        app.world_mut().get_mut::<Mook>(bomber).unwrap().grounded = false;
        run_for(&mut app, 0.6, idle());
        let is_gone = app.world().get::<MookExtra>(bomber).is_none();
        assert_eq!(is_gone, screams);
    }
}

/// `MookDog.AnimateRunning`: he runs at the hero on other cells.
#[test]
fn an_alerted_dog_runs_faster_than_a_calm_one() {
    for (alerted, row, top) in [(true, 3, 155.0), (false, 1, 100.0)] {
        let (mut app, dog) = post(MookKind::Dog, 36);
        if alerted {
            rouse(&mut app, dog);
        } else {
            let way = Acting::new(vec![Order::Move((10, 1))]);
            app.world_mut().entity_mut(dog).insert(way);
        }
        let (mut fastest, mut cols) = (0.0_f32, vec![]);
        for _ in 0..40 {
            step_app(&mut app, idle());
            let speed = mook(&app, dog).vel.x.abs();
            fastest = fastest.max(speed);
            if mook(&app, dog).grounded && speed > 5.0 {
                let (col, at) = cell(&app, dog);
                assert_eq!(at, row);
                cols.push(col);
            }
        }
        cols.sort();
        cols.dedup();
        assert_eq!(cols, Vec::from_iter(0..8));
        assert!((fastest - top).abs() < 0.1, "{fastest}");
    }
}

/// `DogAI.CheckJump`.
#[test]
fn a_dog_leaps_onto_a_step_on_his_way_to_the_hero() {
    let (mut app, dog) = post(MookKind::Dog, 20);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][..14].fill(1);
    place_hero(&mut app, at(4, 2));
    rouse(&mut app, dog);
    wait_until(&mut app, "he is on it", |app| place(app, dog).x < 200.0);
}

/// `GetGroundLayer` has the `Platform` layer, and `MookSuicide.GetGroundHeightGround`
/// of one who runs at the hero does not.
#[test]
fn only_an_alerted_bomber_falls_through_a_platform() {
    for (kind, alerted, is_floor, falls) in [
        (MookKind::Suicide, true, false, true),
        (MookKind::Suicide, true, true, false),
        (MookKind::Suicide, false, false, false),
        (MookKind::UndeadBomber, true, false, true),
        (MookKind::Skinless, true, false, false),
        (MookKind::Regular, false, false, false),
    ] {
        let (mut app, foe) = post(kind, 20);
        app.insert_resource(OneWayPlatforms(vec![OneWayPlatform {
            min_x: 100.0,
            max_x: 500.0,
            top: 72.0,
            is_floor,
        }]));
        let mut tf = app.world_mut().get_mut::<Transform>(foe).unwrap();
        tf.translation.y += 64.0;
        if alerted {
            rouse(&mut app, foe);
        }
        let mut y = 72.0;
        for _ in 0..24 {
            step_app(&mut app, idle());
            if app.world().get_entity(foe).is_err() {
                // The fall has killed him.
                break;
            }
            y = place(&app, foe).y;
        }
        assert_eq!(y < 60.0, falls, "{kind:?} {alerted} {is_floor}: {y}");
    }
}

/// The same for the dead, and for one whom a scene leads.
#[test]
fn a_platform_is_a_floor_for_the_others_too() {
    let deck = |app: &mut App| {
        app.insert_resource(OneWayPlatforms(vec![OneWayPlatform {
            min_x: 100.0,
            max_x: 500.0,
            top: 72.0,
            is_floor: false,
        }]));
    };
    let mut app = long_hall(8, at(2, 1));
    deck(&mut app);
    let corpse = MookCorpse {
        kind: MookKind::Regular,
        headless: false,
        hp: 0,
        vel: Vec2::ZERO,
        blow: Vec2::ZERO,
        life: 9.0,
        grounded: true,
        time: 0.0,
        is_hurt: false,
        shock: default(),
    };
    let tf = Transform::from_xyz(300.0, 72.0 + SPRITE_OFFSET_Y, 0.0);
    let body = app.world_mut().spawn((corpse, Sprite::default(), tf)).id();
    for _ in 0..10 {
        step_app(&mut app, idle());
        assert!(app.world().get::<MookCorpse>(body).unwrap().grounded);
    }
    // He does not fall again and again.
    assert!(app.world().get::<MookCorpse>(body).unwrap().time > 0.1);

    let (mut app, foe) = post(MookKind::Regular, 20);
    deck(&mut app);
    let way = Acting::new(vec![Order::Move((12, 5))]);
    app.world_mut().entity_mut(foe).insert(way);
    let mut tf = app.world_mut().get_mut::<Transform>(foe).unwrap();
    tf.translation.y += 64.0;
    wait_until(&mut app, "he is there", |app| place(app, foe).x < 200.0);
    assert_eq!(place(&app, foe).y, 72.0);
}

/// `CanLaugh`: a dog has no `laughSounds`, but a dog of Hell does.
#[test]
fn only_the_dogs_of_hell_laugh() {
    for (kind, laughs) in [
        (MookKind::Dog, false),
        (MookKind::MegaDog, false),
        (MookKind::HellDog, true),
    ] {
        let (mut app, dog) = post(kind, 30);
        rouse(&mut app, dog);
        step_app(&mut app, idle());
        let world = app.world_mut();
        let mut lives = world.query::<&mut PlayerLife>();
        lives.single_mut(world).unwrap().dead = true;
        let (mut heard, mut bubbles) = (0, 0);
        for _ in 0..120 {
            step_app(&mut app, idle());
            heard += sounds(&app, kind.voice(Sfx::MookMocks));
            let signs = app.world().resource::<Messages<VfxEvent>>();
            let new = signs.iter_current_update_messages();
            bubbles += new
                .filter(|sign| matches!(sign, VfxEvent::AlertBubble { .. }))
                .count();
        }
        let expected = usize::from(laughs);
        assert_eq!((heard, bubbles), (expected, expected), "{kind:?}");
    }
}

/// `UseSpecial2`: the cells of row 7. It has nothing for one without a skin.
#[test]
fn a_bored_bomber_smokes() {
    for (kind, has_cells) in [(MookKind::Suicide, true), (MookKind::Skinless, false)] {
        let (mut app, foe) = post(kind, 30);
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .brodator
            .stealth_time = 99.0;
        let mut cells = vec![];
        for _ in 0..60 * 60 {
            step_app(&mut app, idle());
            let smokes = extra(&app, foe).mind.smokes().is_some();
            if smokes && mook(&app, foe).vel.x.abs() < 5.0 {
                cells.push(cell(&app, foe));
            } else if cells.len() > 60 {
                break;
            }
        }
        assert!(cells.len() > 60, "{kind:?}");
        let rows: Vec<_> = cells.iter().map(|&(_, row)| row == 7).collect();
        let count = rows.iter().filter(|is_smoke| **is_smoke).count();
        assert_eq!(count > 60, has_cells, "{kind:?}: {cells:?}");
    }
}

/// `Map.AlertNearbyMooks` and `FullyAlert`: they know where the hero is.
#[test]
fn an_alarm_sends_all_of_them_to_the_hero() {
    for kind in RUNNERS {
        let (mut app, foe) = post(kind, 25);
        step_app(&mut app, idle());
        let (at, hero) = (place(&app, foe), player_state(&mut app).0);
        app.world_mut().write_message(Alert {
            at,
            reach: Vec2::splat(20.0),
            hero: Some(hero),
        });
        step_app(&mut app, idle());
        assert!(extra(&app, foe).mind.is_alert(), "{kind:?}");
        run_for(&mut app, 2.4, idle());
        assert!(place(&app, foe).x < at.x - 30.0, "{kind:?}");
    }
}

/// `AnimateFallingFrames` of a bomber who has begun his charge, and of a dog.
#[test]
fn a_runner_under_a_parachute() {
    for (kind, screams, cols, row) in [
        (MookKind::Suicide, true, 21..29, 0),
        (MookKind::UndeadBomber, true, 21..25, 0),
        (MookKind::Suicide, false, 0..1, 0),
        (MookKind::Dog, false, 2..3, 3),
    ] {
        let (mut app, foe) = post(kind, 20);
        let canopy = app.world_mut().spawn_empty().id();
        let mut tf = app.world_mut().get_mut::<Transform>(foe).unwrap();
        tf.translation.y += 100.0;
        rouse(&mut app, foe);
        let mut ex = app.world_mut().get_mut::<MookExtra>(foe).unwrap();
        ex.parachute = Some(canopy);
        if screams {
            ex.mind.light_fuse();
        }
        for _ in 0..20 {
            step_app(&mut app, idle());
            let (col, at) = cell(&app, foe);
            assert!(cols.contains(&col) && at == row, "{kind:?}: {col}, {at}");
        }
        assert!(app.world().get::<ThrownMook>(foe).is_none());
    }
}
