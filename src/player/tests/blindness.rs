//! `Mook.Blind` and `Mook.Stun`: what a flash does to the enemies.

use super::barrels::{count, wait_until};
use super::beefy_satan::place_hero;
use super::climbers::{alien as enemy, at, cave, cell, feet, idle, mook, sounds};
use super::hearing::bang;
use super::soldiers::{extra, has_gun, post};
use super::*;
use crate::boomer::vomit_at_hero;
use crate::doodads::{
    BlindPulse, DoodadSprites, EnemyBullet, Mook, MookCorpse, MookExtra, MookKind, Stray,
    run_blindness, update_mooks,
};
use crate::enemies::{EnemyRocket, update_rockets};
use crate::player::bros::brohard::FlashBangCloud;
use crate::player::bros::tank_bro_tank::{TANK_OFFSET_Y, TankBroTank};
use crate::vfx::AnimatedVfx;

/// A soldier who looks to the right in a long hall.
pub(super) fn watch(kind: MookKind, hero: i32, col: i32) -> (App, Entity) {
    let (mut app, soldier) = post(kind, hero, col);
    app.init_resource::<DoodadSprites>();
    app.add_systems(
        Update,
        (
            run_blindness.before(update_mooks),
            vomit_at_hero.after(update_mooks),
        ),
    );
    (app, soldier)
}

fn flash(app: &mut App, pos: Vec2, reach: f32) {
    app.world_mut().write_message(BlindPulse { pos, reach });
    step_app(app, idle());
}

/// The same with a flash in his eyes.
fn blinded(kind: MookKind, hero: i32, col: i32) -> (App, Entity) {
    let (mut app, soldier) = watch(kind, hero, col);
    flash(&mut app, at(col, 1), 24.0);
    assert!(extra(&app, soldier).blind > 8.9, "{kind:?}");
    (app, soldier)
}

fn blind_now(app: &mut App, soldier: Entity) {
    let feet = feet(app, soldier);
    flash(app, feet, 1.0);
    assert!(extra(app, soldier).blind > 8.9);
}

fn body(app: &mut App, soldier: Entity) -> Mut<'_, MookExtra> {
    app.world_mut().get_mut::<MookExtra>(soldier).unwrap()
}

fn is_hero_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

/// `Map.BlindUnits`: a soldier is 8 px to each side and 6 px up and down from the
/// point 6 px over his feet.
#[test]
fn a_flash_reaches_whoever_is_in_its_square() {
    for (way, reaches) in [
        (Vec2::new(25.9, 6.0), true),
        (Vec2::new(26.1, 6.0), false),
        (Vec2::new(-25.9, 6.0), true),
        (Vec2::new(0.0, 6.0 + 23.9), true),
        (Vec2::new(0.0, 6.0 + 24.1), false),
        (Vec2::new(0.0, 6.0 - 23.9), true),
    ] {
        let (mut app, soldier) = watch(MookKind::Regular, 2, 20);
        app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 1.0;
        flash(&mut app, at(20, 1) + way, 18.0);
        assert_eq!(extra(&app, soldier).blind > 0.0, reaches, "{way}");
    }
}

/// `PolymorphicAI.Blind` and `MookTrooper.FireWeapon` with `firingPlayerNum` 5.
#[test]
fn a_blind_soldier_waits_and_then_shoots_at_nobody() {
    let (mut app, soldier) = blinded(MookKind::Regular, 12, 20);
    let frames = wait_until(&mut app, "he fires", |app| count::<EnemyBullet>(app) > 0);
    assert!((60..125).contains(&frames), "{frames}");
    let mut strays = app.world_mut().query::<(&Stray, &EnemyBullet)>();
    let (stray, _) = strays.single(app.world()).unwrap();
    assert_eq!(stray.0, soldier);

    let (mut app, soldier) = watch(MookKind::Regular, 12, 20);
    alert_soldier(&mut app, soldier);
    wait_until(&mut app, "he fires", |app| count::<EnemyBullet>(app) > 0);
    assert_eq!(count::<Stray>(&mut app), 0);
}

/// `MookBazooka.FireWeapon`: whoever sees no hero does not call `Target`, and the
/// missile turns to the zero point of the map.
#[test]
fn the_missile_of_a_blind_one_does_not_seek_the_hero() {
    for is_blind in [true, false] {
        let (rock, air) = ("#".repeat(40), format!("#{}#", ".".repeat(38)));
        let ledge = format!("#{}{}#", ".".repeat(32), "#".repeat(6));
        let mut rows = vec![rock.as_str()];
        rows.extend([air.as_str(); 10]);
        rows.push(&ledge);
        rows.extend([air.as_str(); 18]);
        rows.push(&rock);
        let mut app = cave(&rows, at(36, 20));
        app.init_resource::<DoodadSprites>();
        app.add_systems(Update, update_rockets.after(update_mooks));
        let soldier = enemy(&mut app, MookKind::Bazooka, at(10, 1), false);
        if is_blind {
            blind_now(&mut app, soldier);
        } else {
            alert_soldier(&mut app, soldier);
        }
        wait_until(&mut app, "he fires", |app| count::<EnemyRocket>(app) > 0);
        let mut missiles = app.world_mut().query::<(&EnemyRocket, &mut Transform)>();
        let (_, mut tf) = missiles.single_mut(app.world_mut()).unwrap();
        (tf.translation.x, tf.translation.y) = (320.0, 320.0);
        run_for(&mut app, 2.5, idle());
        let (missile, tf) = missiles.single(app.world()).unwrap();
        let way = missile.vel.normalize();
        let flies_to = |goal: Vec2| {
            let goal = goal - tf.translation.truncate();
            way.dot(goal.normalize()) > 0.4
        };
        assert_eq!(flies_to(Vec2::ZERO), is_blind, "{way}");
        assert_eq!(flies_to(at(36, 20)), !is_blind, "{way}");
    }
}

/// `RunBlindStars`: after 0.1 s and then every 0.5 s.
#[test]
fn stars_rise_from_the_head_of_a_dizzy_one() {
    let makes_dizzy: [fn(&mut MookExtra); 3] = [
        |body| body.blind = 9.0,
        |body| body.panic = 9.0,
        |body| body.dazed = 9.0,
    ];
    for make_dizzy in makes_dizzy {
        let (mut app, soldier) = watch(MookKind::Regular, 2, 20);
        make_dizzy(&mut body(&mut app, soldier));
        let mut seen = std::collections::HashSet::new();
        let mut times = vec![];
        for frame in 0..100 {
            step_app(&mut app, idle());
            let world = app.world_mut();
            let mut stars = world.query::<(Entity, &AnimatedVfx, &ChildOf, &Transform)>();
            for (star, _, head, tf) in stars.iter(world) {
                if seen.insert(star) {
                    assert_eq!(head.parent(), soldier);
                    // `Y + 6 + height * 1.4`, and he is drawn 15 px over his feet.
                    assert!((tf.translation.y + 0.6).abs() < 0.5, "{tf:?}");
                    times.push(frame);
                }
            }
        }
        assert_eq!(times.len(), 4, "{times:?}");
        assert!((5..8).contains(&times[0]), "{times:?}");
        let gaps = times.windows(2).map(|two| two[1] - two[0]);
        assert!(
            gaps.clone().all(|gap| (29..=31).contains(&gap)),
            "{times:?}"
        );
    }
}

#[test]
fn no_stars_rise_from_one_who_has_no_head_or_dances() {
    let ice = Color::srgb(0.5, 0.8, 1.0);
    let quiet: [fn(&mut App, Entity); 4] = [
        |app, soldier| body(app, soldier).headless = Some(3.0),
        |app, soldier| body(app, soldier).dance = 9.0,
        |app, _| place_camera(app, 200),
        |app, soldier| body(app, soldier).blind = 0.0,
    ];
    for (i, silence) in quiet.into_iter().enumerate() {
        let (mut app, soldier) = blinded(MookKind::Regular, 2, 20);
        silence(&mut app, soldier);
        run_for(&mut app, 0.6, idle());
        assert_eq!(count::<AnimatedVfx>(&mut app), 0, "{i}");
    }
    // A stunned one whom the frost has caught.
    let (mut app, soldier) = watch(MookKind::Regular, 2, 20);
    body(&mut app, soldier).dazed = 9.0;
    app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 9.0;
    app.world_mut().get_mut::<Sprite>(soldier).unwrap().color = ice;
    run_for(&mut app, 0.6, idle());
    assert_eq!(count::<AnimatedVfx>(&mut app), 0);
    // The frost does not hide the stars of a blind one.
    body(&mut app, soldier).blind = 9.0;
    run_for(&mut app, 0.6, idle());
    assert!(count::<AnimatedVfx>(&mut app) > 0);
}

fn place_camera(app: &mut App, col: i32) {
    let view = Transform::from_translation(at(col, 1).extend(0.0));
    let view = (crate::parallax::ParallaxCamera, view);
    app.world_mut().spawn(view);
}

/// `StopBeingStunned`.
#[test]
fn the_end_of_a_stun_calms_him_down() {
    for is_stunned in [false, true] {
        let (mut app, soldier) = watch(MookKind::Regular, 2, 20);
        alert_soldier(&mut app, soldier);
        body(&mut app, soldier).dazed = if is_stunned { 0.1 } else { 0.0 };
        app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 0.1;
        run_for(&mut app, 0.08, idle());
        assert!(extra(&app, soldier).mind.is_alert());
        run_for(&mut app, 0.1, idle());
        assert_eq!(extra(&app, soldier).mind.is_alert(), !is_stunned);
    }
}

/// `stunVocalDelay` and `PlayStunnedSound`.
#[test]
fn a_dizzy_one_moans_once() {
    for (kind, moan) in [
        (MookKind::Regular, Sfx::MookDizzy),
        (MookKind::BigGuy, Sfx::BigGuyDizzy),
        (MookKind::Undead, Sfx::UndeadDizzy),
        (MookKind::HellDog, Sfx::HellDogDizzy),
        (MookKind::HellBoomer, Sfx::BoomerDizzy),
        (MookKind::HellBigGuy, Sfx::HellBruteDizzy),
        (MookKind::Warlock, Sfx::WarlockDizzy),
    ] {
        let (mut app, _) = blinded(kind, 2, 20);
        let mut times = vec![];
        for frame in 0..200 {
            step_app(&mut app, idle());
            times.extend(vec![frame; sounds(&app, moan)]);
        }
        assert_eq!(times.len(), 1, "{kind:?}");
        // 9 s in the dark: 0.7 s.
        assert!((40..44).contains(&times[0]), "{kind:?}: {times:?}");
    }
}

/// `AnimateRunning` with `blindTime > 0`, and no `CreateFootPoofEffect`.
#[test]
fn a_blind_one_runs_about_with_raised_hands() {
    let (mut app, soldier) = blinded(MookKind::Regular, 2, 20);
    body(&mut app, soldier).blind = 60.0;
    let mut cells = std::collections::BTreeSet::new();
    let mut puffs = 0;
    for _ in 0..900 {
        app.world_mut().resource_mut::<Messages<VfxEvent>>().clear();
        step_app(&mut app, idle());
        let events = app.world().resource::<Messages<VfxEvent>>();
        let mut events = events.iter_current_update_messages();
        puffs += usize::from(events.any(|event| matches!(event, VfxEvent::Dust { .. })));
        if mook(&app, soldier).vel.x.abs() > 20.0 {
            cells.insert(cell(&app, soldier));
            assert!(!has_gun(&app, soldier));
        }
    }
    let raised = (21..29).map(|col| (col, 0));
    assert_eq!(Vec::from_iter(cells), Vec::from_iter(raised));
    assert_eq!(puffs, 0);
}

/// `StopBeingBlind`.
#[test]
fn he_calms_down_as_soon_as_he_sees_again() {
    let (mut app, soldier) = blinded(MookKind::Regular, 20, 24);
    run_for(&mut app, 8.9, idle());
    assert!(extra(&app, soldier).mind.is_alert());
    place_hero(&mut app, at(2, 7));
    run_for(&mut app, 0.2, idle());
    assert_eq!(extra(&app, soldier).blind, 0.0);
    assert!(!extra(&app, soldier).mind.is_alert());
}

/// `Stop`.
#[test]
fn whoever_sees_again_in_the_air_falls_straight_down() {
    let (mut app, soldier) = blinded(MookKind::Regular, 2, 20);
    body(&mut app, soldier).blind = 0.05;
    let mut flier = app.world_mut().get_mut::<Mook>(soldier).unwrap();
    (flier.vel, flier.grounded) = (Vec2::new(60.0, 200.0), false);
    run_for(&mut app, 0.1, idle());
    let flier = mook(&app, soldier);
    assert!(!flier.grounded);
    assert_eq!(flier.vel.x, 0.0);
}

#[test]
fn a_dazed_one_comes_round() {
    let (mut app, soldier) = watch(MookKind::Regular, 2, 20);
    body(&mut app, soldier).dazed = 0.3;
    run_for(&mut app, 0.4, idle());
    assert_eq!(extra(&app, soldier).dazed, 0.0);
}

/// `MookDog.AddSpeedLeft` with `blindTime > 0`.
#[test]
fn a_blind_dog_is_slow() {
    for (kind, top) in [(MookKind::Dog, 70.0), (MookKind::Skinless, 140.0)] {
        let (mut app, runner) = blinded(kind, 2, 20);
        let mut fastest = 0.0_f32;
        for _ in 0..240 {
            step_app(&mut app, idle());
            fastest = fastest.max(mook(&app, runner).vel.x.abs());
        }
        assert_eq!(fastest, top, "{kind:?}");
    }
}

/// `Mook.Panic` and `Blind` share `blindTime`.
#[test]
fn a_blind_one_is_not_scared_any_more() {
    let fright = |at| PanicPulse {
        pos: at,
        reach: Vec2::splat(60.0),
        flee: Flee::Away,
        time: 2.0,
        forgets: false,
    };
    let (mut app, soldier) = blinded(MookKind::Regular, 2, 20);
    app.world_mut().write_message(fright(at(20, 1)));
    step_app(&mut app, idle());
    assert_eq!(extra(&app, soldier).panic, 0.0);
    assert!(extra(&app, soldier).blind > 8.8);
    body(&mut app, soldier).blind = 0.5;
    app.world_mut().write_message(fright(at(20, 1)));
    step_app(&mut app, idle());
    assert_eq!(extra(&app, soldier).panic, 0.0);
    assert!(extra(&app, soldier).blind > 1.9);

    let (mut app, soldier) = watch(MookKind::Regular, 2, 20);
    body(&mut app, soldier).panic = 20.0;
    flash(&mut app, at(20, 1), 24.0);
    assert_eq!(extra(&app, soldier).panic, 0.0);
    assert!(extra(&app, soldier).blind > 19.0);
}

/// A bullet that flies from `soldier` to the left, past the hero and one of his own.
fn shoot(is_stray: bool) -> (App, Entity, Entity) {
    let (mut app, shooter) = watch(MookKind::Regular, 20, 24);
    let other = enemy(&mut app, MookKind::Regular, at(16, 1), false);
    let still = |app: &mut App, who| {
        app.world_mut().get_mut::<Mook>(who).unwrap().stun = 9.0;
    };
    still(&mut app, shooter);
    still(&mut app, other);
    step_app(&mut app, idle());
    let shot = EnemyBullet {
        vel: Vec2::new(-300.0, 0.0),
        life: 1.0,
    };
    let place = Transform::from_translation((at(24, 1) + Vec2::Y * 8.0).extend(0.0));
    let mut shot = app.world_mut().spawn((shot, Sprite::default(), place));
    if is_stray {
        shot.insert(Stray(shooter));
    }
    run_for(&mut app, 0.6, idle());
    (app, shooter, other)
}

/// `GameModeController.DoesPlayerNumDamage(5, …)`.
#[test]
fn the_bullet_of_a_blind_one_hurts_his_own_and_passes_the_hero() {
    let (mut app, shooter, other) = shoot(true);
    let health = MookKind::Regular.health();
    assert_eq!(extra(&app, shooter).hp, health);
    let is_hurt = app.world().get::<MookExtra>(other);
    assert!(is_hurt.is_none_or(|ex| ex.hp < health));
    assert!(!is_hero_dead(&mut app));
    assert_eq!(count::<EnemyBullet>(&mut app), 0);

    let (mut app, _, other) = shoot(false);
    assert_eq!(extra(&app, other).hp, health);
    assert!(is_hero_dead(&mut app));
}

/// The tank of Tank Bro belongs to the hero.
#[test]
fn a_stray_bullet_passes_the_tank_of_the_hero() {
    for is_stray in [true, false] {
        let (mut app, soldier) = watch(MookKind::Regular, 2, 30);
        let tank = TankBroTank::default();
        let health = tank.hp;
        let place = at(20, 1) + Vec2::Y * TANK_OFFSET_Y;
        let place = Transform::from_translation(place.extend(0.0));
        let tank = app.world_mut().spawn((tank, place, Sprite::default())).id();
        let vel = Vec2::new(-300.0, 0.0);
        let place = at(24, 1) + Vec2::Y * 8.0;
        let place = Transform::from_translation(place.extend(0.0));
        let shot = EnemyBullet { vel, life: 0.5 };
        let mut shot = app.world_mut().spawn((shot, Sprite::default(), place));
        if is_stray {
            shot.insert(Stray(soldier));
        }
        run_for(&mut app, 0.4, idle());
        let tank = app.world().get::<TankBroTank>(tank).unwrap();
        assert_eq!(tank.hp == health, is_stray);
    }
}

/// `MookDog.RunFiring` with `firingPlayerNum`.
#[test]
fn the_bite_of_a_blind_dog_does_not_hurt_the_hero() {
    for is_blind in [true, false] {
        let (mut app, dog) = watch(MookKind::Dog, 16, 24);
        alert_soldier(&mut app, dog);
        if is_blind {
            // Its eyes fail in the middle of the hunt.
            body(&mut app, dog).blind = 9.0;
        }
        let mut leaps = 0;
        for _ in 0..150 {
            step_app(&mut app, idle());
            leaps += sounds(&app, Sfx::DogLeap);
        }
        assert!(leaps > 0);
        assert_eq!(is_hero_dead(&mut app), !is_blind);
    }
}

/// `AlienBrute` strikes with his own `playerNum`.
#[test]
fn a_blind_brute_still_hurts_the_hero() {
    let (mut app, brute) = watch(MookKind::AlienBrute, 16, 24);
    app.world_mut().get_mut::<Mook>(brute).unwrap().facing = -1.0;
    body(&mut app, brute).blind = 9.0;
    wait_until(&mut app, "he strikes", is_hero_dead);
}

/// `MookHellBoomer.Blind` and `MookHellBigGuy.Blind` turn the AI off, and the others
/// only wait.
#[test]
fn some_stand_still_as_long_as_they_are_blind() {
    for (kind, holds) in [
        (MookKind::HellBoomer, 9.0..9.1),
        (MookKind::HellBigGuy, 9.0..9.1),
        (MookKind::Warlock, 9.0..9.1),
        (MookKind::LostSoul, 9.0..9.1),
        (MookKind::Scout, 1.0..1.86),
        (MookKind::AlienXenomorph, 1.0..1.86),
    ] {
        let (mut app, soldier) = blinded(kind, 2, 20);
        let stun = mook(&app, soldier).stun + 0.02;
        assert!(holds.contains(&stun), "{kind:?}: {stun}");
        let place = feet(&app, soldier).x;
        run_for(&mut app, 0.9, idle());
        assert_eq!(feet(&app, soldier).x, place, "{kind:?}");
    }
}

/// `MookHellBoomer.AnimateIdle`.
#[test]
fn a_blind_boomer_rubs_his_eyes() {
    let (mut app, boomer) = blinded(MookKind::HellBoomer, 2, 20);
    let mut cells = std::collections::BTreeSet::new();
    for _ in 0..60 {
        step_app(&mut app, idle());
        cells.insert(cell(&app, boomer));
    }
    let eyes = (8..13).map(|col| (col, 6));
    assert_eq!(Vec::from_iter(cells), Vec::from_iter(eyes));

    body(&mut app, boomer).burning = 9.0;
    step_app(&mut app, idle());
    let (col, row) = cell(&app, boomer);
    assert!(!(row == 6 && (8..13).contains(&col)), "he burns");
}

/// `SoulCatcherAI.GetInput` of an alerted one.
#[test]
fn a_flash_bursts_a_soul_catcher() {
    // Too far from the hero to see him.
    let (mut app, catcher) = watch(MookKind::SoulCatcher, 2, 30);
    run_for(&mut app, 0.5, idle());
    assert!(app.world().get_entity(catcher).is_ok());
    flash(&mut app, at(30, 1), 24.0);
    step_app(&mut app, idle());
    assert!(app.world().get_entity(catcher).is_err());
    assert_eq!(count::<MookCorpse>(&mut app), 1);
}

/// `MookRiotShield.HearSound`.
#[test]
fn a_blind_one_without_his_shield_does_not_hear() {
    for is_blind in [true, false] {
        let (mut app, soldier) = watch(MookKind::RiotShield, 2, 30);
        body(&mut app, soldier).has_shield = false;
        if is_blind {
            body(&mut app, soldier).blind = 0.2;
        }
        bang(&mut app, at(26, 1));
        run_for(&mut app, 0.1, idle());
        let body = extra(&app, soldier);
        assert_eq!(body.blind.max(body.panic) > 0.2, !is_blind);
    }
}

#[test]
fn a_blind_soldier_turns_to_a_sound_behind_him() {
    let (mut app, soldier) = blinded(MookKind::Regular, 2, 30);
    let side = mook(&app, soldier).facing;
    bang(&mut app, at(30, 1) - Vec2::X * side * 40.0);
    run_for(&mut app, 0.6, idle());
    assert_eq!(mook(&app, soldier).facing, -side);
}

/// `FlashBangExplosion.RunPoints`: `Map.BlindUnits` at the lower edge of each cell.
#[test]
fn the_flash_of_bro_hard_spreads_from_cell_to_cell() {
    let (mut app, _) = watch(MookKind::Regular, 2, 30);
    let grid = app.world().resource::<TerrainGrid>().clone();
    let cloud = FlashBangCloud::new(at(12, 1) + Vec2::Y * 8.0, &grid);
    app.world_mut().spawn((cloud, Transform::default()));
    let mut pulses = vec![];
    for _ in 0..20 {
        step_app(&mut app, idle());
        let mut new = app.world_mut().resource_mut::<Messages<BlindPulse>>();
        pulses.extend(new.drain());
        let mut bubbles = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        assert!(!(bubbles.drain()).any(|event| matches!(event, VfxEvent::AlertBubble { .. })));
    }
    assert!(pulses.len() > 5, "{pulses:?}");
    assert_eq!((pulses[0].pos, pulses[0].reach), (at(12, 1), 18.0));
    assert!(pulses.iter().all(|pulse| pulse.pos.y % TILE == 8.0));
}
