//! `PolymorphicAI` of the soldiers in the game: what they do about the hero, his
//! bullets, and the noises around them.

use super::barrels::wait_until;
use super::beefy_satan::place_hero;
use super::climbers::{alien as enemy, at, cell, idle, long_hall, mook, sounds};
use super::hearing::{asks, bang};
use super::*;
use crate::alarms::{heed_alerts, touch_enemies};
use crate::doodads::{
    EnemyBullet, Mook, MookExtra, MookGun, MookKind, ThrownMook, apply_panic_pulses,
    update_enemy_bullets, update_mooks, update_thrown_mooks,
};
use crate::hearing::Whisper;
use crate::scenes::{Acting, Order};

/// A long hall with the hero at its left end, and a soldier who looks to the right.
fn post(kind: MookKind, hero: i32, soldier: i32) -> (App, Entity) {
    let mut app = long_hall(8, at(hero, 1));
    app.add_systems(
        Update,
        (
            apply_panic_pulses.before(update_mooks),
            touch_enemies.after(update_mooks).before(heed_alerts),
            update_thrown_mooks.after(update_mooks),
            update_enemy_bullets.after(update_mooks),
        ),
    );
    let soldier = enemy(&mut app, kind, at(soldier, 1), false);
    let mut body = app.world_mut().get_mut::<Mook>(soldier).unwrap();
    body.facing = 1.0;
    (app, soldier)
}

pub(super) fn extra(app: &App, soldier: Entity) -> &MookExtra {
    app.world().get::<MookExtra>(soldier).unwrap()
}

fn x_of(app: &App, soldier: Entity) -> f32 {
    let tf = app.world().get::<Transform>(soldier).unwrap();
    tf.translation.x
}

pub(super) fn has_gun(app: &App, soldier: Entity) -> bool {
    let gun = mook(app, soldier).gun;
    *app.world().get::<Visibility>(gun).unwrap() != Visibility::Hidden
}

/// A shot in the back. Returns the side of the shooter.
fn shoot(app: &mut App, soldier: Entity, class: &'static str) -> f32 {
    let side = -mook(app, soldier).facing;
    let def = bro_defs::ProjectileDef {
        class,
        damage: 2,
        ..bro_defs::BROS[0].projectile
    };
    let bullet = Bullet {
        vel: Vec2::new(-side * 300.0, 0.0),
        life: 0.6,
        anim_time: 0.0,
        def,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    let tf = Transform::from_xyz(x_of(app, soldier) + side * 14.0, 14.0, 0.0);
    app.world_mut().spawn((bullet, Sprite::default(), tf));
    side
}

fn is_alert(app: &App, soldier: Entity) -> bool {
    extra(app, soldier).mind.is_alert()
}

/// `MookTrooper.Damage` and `MookBigGuy.Damage`.
#[test]
fn a_bullet_makes_a_soldier_flinch_and_turn_to_it() {
    // A big guy with more than a half of his health keeps his place and his gun.
    for (kind, hp, first, last, is_pushed) in [
        (MookKind::Regular, 3, 20, 26, true),
        (MookKind::Bazooka, 3, 20, 26, true),
        (MookKind::BigGuy, 25, 20, 23, false),
        (MookKind::BigGuy, 12, 24, 27, true),
    ] {
        let (mut app, soldier) = post(kind, 2, 30);
        let mut body = app.world_mut().get_mut::<MookExtra>(soldier).unwrap();
        body.hp = hp;
        let from = x_of(&app, soldier);
        let side = shoot(&mut app, soldier, "BulletRambro");
        wait_until(&mut app, "he is hurt", |app| extra(app, soldier).hp < hp);
        assert_eq!(mook(&app, soldier).facing, side, "{kind:?}");
        if is_pushed {
            // `CheckFacingDirection`.
            app.world_mut().get_mut::<Mook>(soldier).unwrap().facing = -side;
        }
        let mut cells = vec![];
        for _ in 0..30 {
            step_app(&mut app, idle());
            assert_eq!(mook(&app, soldier).facing, side, "{kind:?}");
            let (col, row) = cell(&app, soldier);
            if row == 6 {
                cells.push(col);
                assert_eq!(has_gun(&app, soldier), !is_pushed, "{kind:?}");
            }
        }
        cells.dedup();
        assert_eq!(cells, Vec::from_iter(first..=last), "{kind:?}");
        // `MookTrooper.ChangeFrame` ends his push.
        let slides = extra(&app, soldier).blast_x != 0.0;
        assert_eq!(slides, is_pushed && kind == MookKind::BigGuy, "{kind:?}");
        let gone = (from - x_of(&app, soldier)) * side;
        let expected = if is_pushed { 3.0..8.0 } else { -0.5..0.5 };
        assert!(expected.contains(&gone), "{kind:?} {hp}: {gone}");
    }
}

/// `HearSilencedSound`: he wonders and does not know from where it came.
#[test]
fn a_silent_blow_only_makes_him_ask() {
    let (mut app, soldier) = post(MookKind::Regular, 2, 30);
    step_app(&mut app, idle());
    let side = shoot(&mut app, soldier, "BulletBroHard");
    wait_until(&mut app, "he asks", |app| {
        assert_ne!(cell(app, soldier).1, 6);
        asks(app, soldier)
    });
    assert_eq!(extra(&app, soldier).hp, 1);
    assert_eq!(mook(&app, soldier).facing, -side);
    assert!(!extra(&app, soldier).mind.is_curious());
}

/// `Map.AlertNearbyMooks` of the hero within 8 px, also behind the back.
#[test]
fn he_notices_a_hero_who_touches_him() {
    type Hide = fn(&mut ActiveSpecialBuffs);
    let cases: [(f32, Hide, bool); 5] = [
        (-12.0, |_| {}, true),
        (-20.0, |_| {}, false),
        (-12.0, |buffs| buffs.brodator.stealth_time = 9.0, false),
        (
            -12.0,
            |buffs| buffs.double_bro_seven.balaclava_time = 9.0,
            false,
        ),
        (-12.0, |buffs| buffs.xebro.flipping = true, false),
    ];
    for (i, (away, hide, notices)) in cases.into_iter().enumerate() {
        let (mut app, soldier) = post(MookKind::Regular, 2, 30);
        let hero = at(30, 1) + Vec2::X * away;
        place_hero(&mut app, hero);
        hide(&mut app.world_mut().resource_mut::<ActiveSpecialBuffs>());
        for _ in 0..2 {
            step_app(&mut app, idle());
        }
        assert_eq!(is_alert(&app, soldier), notices, "{i}");
    }
}

#[test]
fn a_stunned_soldier_does_not_notice_who_touches_him() {
    let (mut app, soldier) = post(MookKind::Regular, 2, 30);
    place_hero(&mut app, at(30, 1) - Vec2::X * 12.0);
    app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 0.3;
    run_for(&mut app, 0.2, idle());
    assert!(!is_alert(&app, soldier));
    run_for(&mut app, 0.2, idle());
    assert!(is_alert(&app, soldier));
}

/// `BecomeAlert` and `BecomeIdle` of a scene.
#[test]
fn after_a_scene_he_is_as_it_has_left_him() {
    for (last, fights) in [(Order::Alert, true), (Order::Idle, false)] {
        let (mut app, soldier) = post(MookKind::Regular, 2, 30);
        if !fights {
            alert_soldier(&mut app, soldier);
        }
        let mut body = app.world_mut().entity_mut(soldier);
        body.insert(Acting::new(vec![last, Order::Wait(0.1)]));
        run_for(&mut app, 0.3, idle());
        assert!(app.world().get::<Acting>(soldier).is_none());
        assert_eq!(is_alert(&app, soldier), fights);
    }
}

/// `TryLaughAtDeadPlayer`: only those in the picture who have seen him laugh, one after
/// another.
#[test]
fn they_laugh_at_the_dead_hero() {
    let (mut app, first) = post(MookKind::Regular, 2, 12);
    let second = enemy(&mut app, MookKind::Bazooka, at(14, 1), false);
    let unaware = enemy(&mut app, MookKind::Regular, at(16, 1), false);
    let far = enemy(&mut app, MookKind::Regular, at(36, 1), false);
    let view = Transform::from_translation(at(12, 1).extend(0.0));
    app.world_mut()
        .spawn((crate::parallax::ParallaxCamera, view));
    for soldier in [first, second, far] {
        alert_soldier(&mut app, soldier);
    }
    run_for(&mut app, 0.5, idle());
    let world = app.world_mut();
    let mut lives = world.query::<&mut PlayerLife>();
    lives.single_mut(world).unwrap().dead = true;
    let mut laughs = vec![];
    for i in 0..180 {
        step_app(&mut app, idle());
        if sounds(&app, Sfx::MookMocks) > 0 {
            laughs.push(i as f32 / 60.0);
        }
    }
    assert_eq!(laughs.len(), 2, "{laughs:?}");
    assert!((0.7..=0.95).contains(&laughs[0]), "{laughs:?}");
    assert!((1.1..=1.35).contains(&laughs[1]), "{laughs:?}");
    for soldier in [first, second, unaware, far] {
        assert!(!is_alert(&app, soldier));
    }
}

/// `StopPanicking`: he goes on with the fight unless he has forgotten the hero.
#[test]
fn he_remembers_the_hero_after_a_panic_or_does_not() {
    for forgets in [false, true] {
        let (mut app, soldier) = post(MookKind::Regular, 2, 25);
        alert_soldier(&mut app, soldier);
        step_app(&mut app, idle());
        app.world_mut().write_message(PanicPulse {
            pos: at(25, 1),
            reach: Vec2::splat(20.0),
            flee: Flee::Side(1.0),
            time: 0.5,
            forgets,
        });
        run_for(&mut app, 0.2, idle());
        assert!(extra(&app, soldier).panic > 0.0);
        assert!(!is_alert(&app, soldier));
        run_for(&mut app, 0.4, idle());
        assert_eq!(is_alert(&app, soldier), !forgets);
    }
}

/// `TryLooseSightOfPlayer` of those near a hero who vanishes.
#[test]
fn he_looks_for_a_hero_who_has_vanished() {
    let (mut app, near) = post(MookKind::Regular, 2, 25);
    let far = enemy(&mut app, MookKind::Regular, at(32, 1), false);
    for soldier in [near, far] {
        alert_soldier(&mut app, soldier);
    }
    // Nobody sees him there.
    place_hero(&mut app, at(2, 6));
    app.world_mut().write_message(Whisper::Vanishes {
        at: at(25, 1),
        reach: Vec2::splat(48.0),
    });
    step_app(&mut app, idle());
    assert_eq!([near, far].map(|e| is_alert(&app, e)), [false, true]);
    wait_until(&mut app, "he asks", |app| asks(app, near));
}

/// `Mook.FallOnFace` and `Mook.Land`.
#[test]
fn a_fall_on_the_face_makes_him_forget_the_fight() {
    for (vel, falls) in [(Vec2::new(50.0, 100.0), true), (Vec2::ZERO, false)] {
        let (mut app, soldier) = post(MookKind::Regular, 2, 25);
        alert_soldier(&mut app, soldier);
        let mut body = app.world_mut().get_mut::<Mook>(soldier).unwrap();
        (body.vel, body.grounded) = (vel, vel == Vec2::ZERO);
        if falls {
            let mut body = app.world_mut().entity_mut(soldier);
            body.insert(ThrownMook::new(vel));
        }
        run_for(&mut app, 1.2, idle());
        assert_eq!(is_alert(&app, soldier), !falls, "{vel}");
    }
}

/// `Mook.Land`: he waits after a bounce, but not when he only stops.
#[test]
fn a_bounce_confuses_him() {
    for (speed, waits) in [(250.0, true), (100.0, false)] {
        let (mut app, soldier) = post(MookKind::RiotShield, 2, 25);
        let vel = Vec2::new(speed, 100.0);
        let mut body = app.world_mut().get_mut::<Mook>(soldier).unwrap();
        (body.vel, body.grounded) = (vel, false);
        let mut body = app.world_mut().entity_mut(soldier);
        body.insert(ThrownMook::new(vel));
        step_app(&mut app, idle());
        wait_until(&mut app, "he touches the ground", |app| {
            let slowed = mook(app, soldier).vel.x < speed * 0.8;
            assert!(slowed || !extra(app, soldier).mind.is_busy());
            slowed
        });
        assert_eq!(extra(&app, soldier).mind.is_busy(), waits, "{speed}");
    }
}

/// `PolymorphicAI.Reassess`: he guards the place where he has fallen.
#[test]
fn after_a_flight_he_walks_about_where_he_is() {
    let (mut app, soldier) = post(MookKind::RiotShield, 2, 15);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][5] = 1;
    step_app(&mut app, idle());
    let world = app.world_mut();
    let mut tf = world.get_mut::<Transform>(soldier).unwrap();
    tf.translation.x = at(25, 1).x;
    let mut body = world.entity_mut(soldier);
    body.insert(ThrownMook::new(Vec2::new(100.0, 50.0)));
    let mut body = world.get_mut::<Mook>(soldier).unwrap();
    (body.vel, body.grounded) = (Vec2::new(100.0, 50.0), false);
    // What he had in mind before.
    run_for(&mut app, 20.0, idle());
    let mut cols = vec![];
    for _ in 0..60 * 15 {
        step_app(&mut app, idle());
        cols.push(crate::hanging::cell_of(x_of(&app, soldier)));
    }
    cols.sort();
    cols.dedup();
    assert!(cols.len() > 2 && (24..=28).contains(&cols[0]), "{cols:?}");
}

/// `SetSpawnState` with an alerted `MentalState`.
#[test]
fn one_who_comes_alerted_notices_the_hero_behind_him() {
    for alerted in [true, false] {
        let mut app = long_hall(8, at(30, 1));
        let soldier = enemy(&mut app, MookKind::Regular, at(20, 1), alerted);
        assert_eq!(mook(&app, soldier).facing, -1.0);
        step_app(&mut app, idle());
        assert_eq!(is_alert(&app, soldier), alerted);
    }
}

/// `StopBeingBlind`: he has forgotten the hero. A blow or ice does not do that.
#[test]
fn a_flash_makes_him_forget_the_hero() {
    let ice = Color::srgb(0.5, 0.8, 1.0);
    for (stun, color, forgets) in [
        (1.0, Color::WHITE, true),
        (0.4, Color::WHITE, false),
        (1.0, ice, false),
    ] {
        let (mut app, soldier) = post(MookKind::Regular, 2, 25);
        alert_soldier(&mut app, soldier);
        step_app(&mut app, idle());
        app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = stun;
        app.world_mut().get_mut::<Sprite>(soldier).unwrap().color = color;
        place_hero(&mut app, at(2, 6));
        run_for(&mut app, 1.1, idle());
        assert_eq!(is_alert(&app, soldier), !forgets, "{stun} {color:?}");
    }
}

/// `MookRiotShield.Alert` of one without a shield.
#[test]
fn a_noise_scares_a_soldier_who_has_lost_his_shield() {
    for has_shield in [true, false] {
        let (mut app, soldier) = post(MookKind::RiotShield, 2, 30);
        let mut body = app.world_mut().get_mut::<MookExtra>(soldier).unwrap();
        body.has_shield = has_shield;
        bang(&mut app, at(26, 1));
        run_for(&mut app, 0.1, idle());
        let body = extra(&app, soldier);
        assert_eq!(body.panic > 0.0, !has_shield);
        if !has_shield {
            assert_eq!(body.panic_dir, 1.0, "away from the noise");
        }
    }
}

/// `MookTrooper.AnimateActualIdleFrames` with `lookAroundFrames`.
#[test]
fn a_curious_soldier_looks_round_with_his_rifle_upright() {
    let (mut app, soldier) = post(MookKind::Regular, 2, 30);
    bang(&mut app, at(28, 1));
    let mut cells = vec![];
    for _ in 0..360 {
        step_app(&mut app, idle());
        let stands = mook(&app, soldier).vel.x.abs() < 5.0;
        if extra(&app, soldier).mind.is_curious() && stands {
            let (col, row) = cell(&app, soldier);
            assert_eq!(row, 7);
            cells.push(col);
            let gun = mook(&app, soldier).gun;
            assert!(app.world().get::<MookGun>(gun).is_some());
            assert_eq!(cell(&app, gun), (0, 2));
        }
    }
    cells.dedup();
    assert!(cells.starts_with(&Vec::from_iter(0..=9)), "{cells:?}");
}

/// `Mook.UseFire`: `SetResolutionCamera.IsItVisible`.
#[test]
fn he_does_not_fire_outside_the_picture() {
    for (camera, fires) in [(20, true), (60, false)] {
        let (mut app, soldier) = post(MookKind::Regular, 12, 20);
        let view = Transform::from_translation(at(camera, 1).extend(0.0));
        app.world_mut()
            .spawn((crate::parallax::ParallaxCamera, view));
        alert_soldier(&mut app, soldier);
        let fired = (0..150).any(|_| {
            step_app(&mut app, idle());
            let mut shots = app.world_mut().query::<&EnemyBullet>();
            shots.iter(app.world()).count() > 0
        });
        assert_eq!(fired, fires, "camera at {camera}");
    }
}
