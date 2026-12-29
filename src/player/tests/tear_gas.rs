//! `GrenadeTearGas`: the cloud, and the enemies who choke on it.

use std::collections::HashSet;

use super::barrels::count;
use super::blindness::watch;
use super::climbers::{alien as enemy, at, cell, feet, idle, long_hall, mook, sounds};
use super::shocks::{dredd, shock};
use super::soldiers::{extra, has_gun};
use super::*;
use crate::doodads::{
    GasCloud, GasVent, Mook, MookCorpse, MookExtra, MookKind, burst_gas, run_blindness,
    run_tear_gas, update_mooks,
};
use crate::vfx::AnimatedVfx;

/// The gas spreads from this cell of a long hall with the floor in row 0.
fn gas(app: &mut App, col: i32, row: i32) {
    // The game runs it last, so the others come after it in the next frame.
    let gas_first = run_tear_gas.before(run_blindness).before(update_mooks);
    app.add_systems(Update, gas_first);
    let cloud = GasCloud::from(Vec2::new(col as f32, row as f32) * TILE);
    app.world_mut().spawn(cloud);
}

/// The cells that smoke.
fn vents(app: &mut App) -> HashSet<(i32, i32)> {
    let world = app.world_mut();
    let mut vents = world.query::<&GasVent>();
    let cell = |vent: &GasVent| {
        assert_eq!(vent.at.y.rem_euclid(TILE), 12.0);
        ((vent.at.x / TILE) as i32, (vent.at.y / TILE).round() as i32)
    };
    vents.iter(world).map(cell).collect()
}

/// How many frames it takes. The first of them has the `input`.
fn wait(app: &mut App, mut input: PlayerInput, mut done: impl FnMut(&mut App) -> bool) -> usize {
    for frame in 1..400 {
        step_app(app, input);
        input.special_just_pressed = false;
        if done(app) {
            return frame;
        }
    }
    panic!("it never happens");
}

/// `RunPoints` with `canMoveIntoAir` off: twelve cells of the lowest row.
#[test]
fn the_gas_creeps_along_the_floor() {
    let mut app = long_hall(8, at(2, 1));
    gas(&mut app, 20, 1);
    let mut news = vec![];
    for _ in 0..80 {
        step_app(&mut app, idle());
        news.push(sounds(&app, Sfx::TearGas));
    }
    // To both sides, and every fifth time a cell more.
    assert!((2..=4).contains(&news[0]), "{news:?}");
    let first = news.iter().skip(1).position(|&new| new > 0);
    assert_eq!(first, Some(5), "{news:?}");
    let vents = vents(&mut app);
    assert!((12..=14).contains(&vents.len()), "{vents:?}");
    assert_eq!(news.iter().sum::<usize>(), vents.len());
    assert!(vents.iter().all(|cell| cell.1 == 1), "{vents:?}");
    assert_eq!(count::<GasCloud>(&mut app), 0);
}

#[test]
fn the_gas_sinks_but_does_not_fly() {
    for (row, reaches_floor) in [(3, true), (5, false)] {
        let mut app = long_hall(8, at(2, 1));
        gas(&mut app, 20, row);
        run_for(&mut app, 1.4, idle());
        let vents = vents(&mut app);
        assert_eq!(vents.contains(&(20, 1)), reaches_floor, "{vents:?}");
        assert_eq!(vents.is_empty(), !reaches_floor);
        assert_eq!(count::<GasCloud>(&mut app), 0);
    }
}

/// `PuffSpawner`: a puff before the units every 0.7 s, and one behind them every 0.11 s.
#[test]
fn a_cell_smokes_for_three_seconds() {
    let mut app = long_hall(8, at(2, 1));
    gas(&mut app, 20, 1);
    step_app(&mut app, idle());
    let mut puffs = [0, 0];
    let frames = wait(&mut app, idle(), |app| {
        let events = app.world().resource::<Messages<VfxEvent>>();
        for event in events.iter_current_update_messages() {
            if let VfxEvent::TearGas { pos, in_front } = event {
                puffs[usize::from(*in_front)] += 1;
                assert!((pos.y - 12.0).abs() <= 4.0, "{pos}");
            }
        }
        count::<GasVent>(app) == 0
    });
    // Twelve cells or a little more, the last of them after half a second.
    assert!((200..230).contains(&frames), "{frames}");
    let [behind, before] = puffs;
    assert!((12 * 27..=14 * 38).contains(&behind), "{behind}");
    assert!((12 * 3..=14 * 6).contains(&before), "{before}");
}

/// `Map.TearGasUnits` with the range 18 at the lower edges of the cells.
#[test]
fn the_gas_reaches_whoever_is_near() {
    let mut app = long_hall(8, at(2, 1));
    gas(&mut app, 20, 1);
    step_app(&mut app, idle());
    let cells = vents(&mut app);
    let cols = cells.iter().map(|cell| cell.0);
    let [left, right] = [cols.clone().min(), cols.max()].map(|col| at(col.unwrap(), 1));
    for (feet, reaches) in [
        (right + Vec2::X * 25.9, true),
        (right + Vec2::X * 26.1, false),
        (left - Vec2::X * 25.9, true),
        (left - Vec2::X * 26.1, false),
        (right + Vec2::Y * 17.5, true),
        (right + Vec2::Y * 18.5, false),
    ] {
        let mut app = long_hall(8, at(2, 1));
        let soldier = enemy(&mut app, MookKind::Regular, feet, false);
        gas(&mut app, 20, 1);
        step_app(&mut app, idle());
        assert_eq!(vents(&mut app), cells);
        assert_eq!(extra(&app, soldier).choke.is_some(), reaches, "{feet}");
    }
}

/// `canBeTearGased`.
#[test]
fn some_enemies_do_not_mind_the_gas() {
    for (kind, chokes) in [
        (MookKind::Regular, true),
        (MookKind::Jetpack, true),
        (MookKind::Skinless, true),
        (MookKind::Undead, true),
        (MookKind::Warlock, true),
        (MookKind::Grenadier, false),
        (MookKind::Bazooka, false),
        (MookKind::RiotShield, false),
        (MookKind::Suicide, false),
        (MookKind::UndeadBomber, false),
        (MookKind::Scout, false),
        (MookKind::Dog, false),
        (MookKind::HellDog, false),
        (MookKind::BigGuy, false),
        (MookKind::HellBigGuy, false),
        (MookKind::HellBoomer, false),
        (MookKind::AlienXenomorph, false),
        (MookKind::AlienFaceHugger, false),
        (MookKind::AlienBrute, false),
    ] {
        let (mut app, enemy) = watch(kind, 2, 21);
        app.world_mut().get_mut::<Mook>(enemy).unwrap().vel.x = 50.0;
        gas(&mut app, 20, 1);
        step_app(&mut app, idle());
        let ex = extra(&app, enemy);
        assert_eq!(ex.choke.is_some(), chokes, "{kind:?}");
        assert_eq!(ex.dazed > 3.9, chokes, "{kind:?}");
        assert_eq!(ex.moans_in, 0.0);
        assert_eq!(mook(&app, enemy).stun > 3.9, chokes, "{kind:?}");
        if chokes {
            assert_eq!(mook(&app, enemy).vel.x, 0.0, "{kind:?}");
        }
    }
}

/// `Mook.AnimateActualIdleFrames` with `tearGasChoking`, and `StopBeingStunned`.
#[test]
fn he_chokes_for_four_seconds_and_calms_down() {
    let (mut app, soldier) = watch(MookKind::Regular, 2, 21);
    alert_soldier(&mut app, soldier);
    gas(&mut app, 20, 1);
    step_app(&mut app, idle());
    assert!(!extra(&app, soldier).mind.knows_hero());
    step_app(&mut app, idle());
    let mut looks = vec![];
    let mut has_stars = false;
    let frames = wait(&mut app, idle(), |app| {
        let coughs = sounds(app, Sfx::Choke);
        looks.push((cell(app, soldier), coughs));
        has_stars |= count::<AnimatedVfx>(app) > 0;
        assert!(!has_gun(app, soldier) || extra(app, soldier).choke.is_none());
        extra(app, soldier).choke.is_none()
    });
    // The gas comes to his place up to three steps later again.
    assert!((235..=265).contains(&frames), "{frames}");
    assert!(has_stars);
    looks.pop();
    let mut runs: Vec<((usize, usize), usize, usize)> = vec![];
    for (cell, coughs) in looks {
        match runs.last_mut().filter(|run| run.0 == cell) {
            Some(run) => (run.1, run.2) = (run.1 + 1, run.2 + coughs),
            None => runs.push((cell, 1, coughs)),
        }
    }
    assert!(runs.len() >= 18, "{runs:?}");
    let last = runs.len() - 1;
    for (i, &(cell, frames, coughs)) in runs.iter().enumerate() {
        assert_eq!(cell, (15 + i % 9, 10), "{runs:?}");
        assert_eq!(coughs, usize::from(i % 9 == 4), "{runs:?}");
        let usual = if i % 9 == 0 { 28..=92 } else { 1..=3 };
        assert!(usual.contains(&frames) || i == last, "{runs:?}");
    }
    // His mind goes on in the frame after the stun.
    step_app(&mut app, idle());
    let body = extra(&app, soldier);
    assert!(!body.mind.is_alert() && !body.mind.knows_hero());
    assert_eq!(mook(&app, soldier).stun, 0.0);
    assert_ne!(cell(&app, soldier).1, 10);
}

/// `ChangeFrame` shows other frames of whoever falls.
#[test]
fn he_does_not_cough_in_the_air() {
    let mut app = long_hall(8, at(2, 1));
    let soldier = enemy(&mut app, MookKind::Regular, at(20, 1), false);
    gas(&mut app, 20, 1);
    for _ in 0..120 {
        step_app(&mut app, idle());
        assert_eq!(sounds(&app, Sfx::Choke), 0);
        app.world_mut().get_mut::<Mook>(soldier).unwrap().grounded = false;
    }
    assert!(extra(&app, soldier).choke.is_some());
}

/// `Mook.TearGas` of one who chokes: only the time starts anew.
#[test]
fn more_gas_does_not_interrupt_his_cough() {
    let (mut app, soldier) = watch(MookKind::Regular, 2, 21);
    gas(&mut app, 20, 1);
    let mut cols = vec![];
    for frame in 0..360 {
        if frame % 20 == 19 {
            app.world_mut().spawn(GasCloud::from(at(20, 1)));
        }
        step_app(&mut app, idle());
        if frame > 1 {
            assert_eq!(cell(&app, soldier).1, 10, "he chokes on");
            cols.push(cell(&app, soldier).0);
        }
    }
    cols.dedup();
    assert!(cols.len() > 18);
    let goes_on = |two: &[usize]| two[1] == 15 + (two[0] - 14) % 9;
    assert!(cols.windows(2).all(goes_on), "{cols:?}");
}

/// `GrenadeTearGas.MakeEffects`: a pixel over the place, which may be in the floor.
#[test]
fn a_grenade_on_the_floor_smokes_over_it() {
    let mut app = long_hall(8, at(2, 1));
    app.add_systems(Update, run_tear_gas);
    let floor = at(20, 1) - Vec2::Y * 0.5;
    burst_gas(&mut app.world_mut().commands(), floor, &mut None, &mut None);
    app.world_mut().flush();
    run_for(&mut app, 0.1, idle());
    let vents = vents(&mut app);
    assert!(!vents.is_empty() && vents.iter().all(|cell| cell.1 == 1));
}

/// `ShowElectrifiedFrame` comes first.
#[test]
fn current_makes_him_forget_to_cough() {
    let (mut app, all) = dredd(&[(MookKind::Regular, 10.0)]);
    gas(&mut app, 5, 1);
    shock(&mut app, 1);
    let choke = |app: &App| format!("{:?}", extra(app, all[0]).choke);
    let before = choke(&app);
    run_for(&mut app, 0.1, idle());
    assert_eq!(choke(&app), before);
    assert_eq!(cell(&app, all[0]).1, 3);
}

/// `GrenadeTearGas.Bounce` and `Death`.
#[test]
fn the_grenade_bursts_at_the_first_touch() {
    let mut app = long_hall(8, at(2, 1));
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(25).unwrap()));
    app.add_systems(Update, run_tear_gas.after(update_grenades));
    let soldier = enemy(&mut app, MookKind::Regular, at(12, 1), false);
    let hp = extra(&app, soldier).hp;
    let world = app.world_mut();
    let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
    hero.special_ammo = 5;
    let input = PlayerInput {
        special_just_pressed: true,
        special_held: true,
        ..default()
    };
    let mut flies = 0;
    let mut speed = Vec2::ZERO;
    wait(&mut app, input, |app| {
        let world = app.world_mut();
        let mut grenades = world.query::<&Grenade>();
        if let Ok(grenade) = grenades.single(world) {
            if flies == 0 {
                assert!((1.9..3.0).contains(&grenade.life), "{}", grenade.life);
            } else {
                assert!(grenade.vel.y < speed.y, "it does not bounce");
            }
            (flies, speed) = (flies + 1, grenade.vel);
        }
        flies > 0 && grenades.iter(world).count() == 0
    });
    assert_eq!(sounds(&app, Sfx::TearGasBurst), 1);
    let events = app.world().resource::<Messages<VfxEvent>>();
    let is_puff = |event: &VfxEvent| matches!(event, VfxEvent::TearGas { in_front: true, .. });
    assert!(events.iter_current_update_messages().any(is_puff));
    run_for(&mut app, 1.0, idle());
    assert!(vents(&mut app).len() >= 12);
    let body = extra(&app, soldier);
    assert!(body.choke.is_some());
    assert_eq!(body.hp, hp);
}

/// A grenade so many pixels from the feet of the enemy, with this speed.
fn drop_on(app: &mut App, enemy: Entity, gap: Vec2, vel: Vec2) -> Entity {
    let at = feet(app, enemy) + gap;
    let special = bro_defs::by_id(25).unwrap().special;
    let class = "GrenadeTearGas";
    let grenade = Grenade {
        vel,
        life: 2.0,
        spin: 0.0,
        def: bro_defs::SpecialDef { class, ..special },
        stuck: false,
    };
    let at = Transform::from_translation(at.extend(Z_BULLET));
    app.world_mut().spawn((grenade, Sprite::default(), at)).id()
}

/// `Grenade.BounceOffEnemies` with the size 3 and the offset 2: `HitAllLivingUnits`, and
/// `GrenadeTearGas.Bounce` ends it.
#[test]
fn a_falling_grenade_bursts_on_an_enemy() {
    let falls = Vec2::new(60.0, -121.0);
    for (gap, vel, bursts) in [
        (Vec2::new(0.0, 12.9), falls, true),
        (Vec2::new(0.0, 13.1), falls, false),
        (Vec2::new(10.9, 8.0), falls, true),
        (Vec2::new(-11.1, 8.0), falls, false),
        // `CanBounceOnEnemies`.
        (Vec2::new(0.0, 8.0), Vec2::new(60.0, -119.0), false),
    ] {
        let (mut app, soldier) = watch(MookKind::Regular, 2, 21);
        let at = feet(&app, soldier) + gap;
        let grenade = drop_on(&mut app, soldier, gap, vel);
        step_app(&mut app, idle());
        assert_eq!(app.world().get_entity(grenade).is_err(), bursts, "{gap}");
        assert_eq!(count::<GasCloud>(&mut app), usize::from(bursts), "{gap}");
        let events = app.world().resource::<Messages<VfxEvent>>();
        let ring = |event: &VfxEvent| match event {
            VfxEvent::ProjectilePop { pos, large: false } => Some(*pos),
            _ => None,
        };
        let rings: Vec<_> = events
            .iter_current_update_messages()
            .filter_map(ring)
            .collect();
        let ring = bursts.then_some(at - Vec2::Y * 1.5);
        assert_eq!(rings, Vec::from_iter(ring), "{gap}");
        step_app(&mut app, idle());
        let world = app.world_mut();
        let mut bodies = world.query::<&MookCorpse>();
        let body = bodies.iter(world).next();
        assert_eq!(body.is_some(), bursts, "{gap}");
        assert!(body.is_none_or(|body| body.vel.x > 0.0), "{gap}");
    }
}

/// `HeadShotUnit`, and `MookRiotShield.Damage`: `Bounce` does not take the shield away.
#[test]
fn a_grenade_hurts_whom_it_falls_on() {
    let falls = |x| Vec2::new(x, -200.0);
    for (kind, gap, vel, damage) in [
        (MookKind::BigGuy, 12.0, falls(60.0), 4),
        (MookKind::BigGuy, 21.0, falls(60.0), 12),
        (MookKind::AlienBrute, 12.0, falls(60.0), 4),
        (MookKind::RiotShield, 8.0, falls(60.0), 0),
        (MookKind::RiotShield, 8.0, falls(-60.0), 4),
    ] {
        let (mut app, enemy) = watch(kind, 2, 21);
        app.world_mut().get_mut::<Mook>(enemy).unwrap().facing = -1.0;
        drop_on(&mut app, enemy, Vec2::Y * gap, vel);
        for _ in 0..2 {
            step_app(&mut app, idle());
        }
        assert_eq!(count::<Grenade>(&mut app), 0, "{kind:?}");
        let body = app.world().get::<MookExtra>(enemy);
        let left = body.map_or(0, |body| body.hp);
        assert_eq!(left, (kind.health() - damage).max(0), "{kind:?} {gap}");
        if kind == MookKind::RiotShield && damage == 0 {
            let body = body.unwrap();
            assert!(body.has_shield && body.shield_damage == 4);
        }
    }
}

/// `penetrates` is off.
#[test]
fn a_grenade_hurts_only_one_of_two() {
    let (mut app, first) = watch(MookKind::BigGuy, 2, 21);
    let other = enemy(&mut app, MookKind::BigGuy, at(21, 1), false);
    drop_on(&mut app, first, Vec2::Y * 12.0, Vec2::new(60.0, -200.0));
    for _ in 0..4 {
        step_app(&mut app, idle());
    }
    let health = MookKind::BigGuy.health();
    let left = [first, other].map(|enemy| extra(&app, enemy).hp);
    assert_eq!(left.iter().sum::<i32>(), 2 * health - 4, "{left:?}");
}

/// `HitAllLivingUnits`.
#[test]
fn a_grenade_passes_the_dead() {
    let (mut app, soldier) = watch(MookKind::Regular, 2, 21);
    app.world_mut().get_mut::<Mook>(soldier).unwrap().alive = false;
    let falls = Vec2::new(0.0, -200.0);
    let grenade = drop_on(&mut app, soldier, Vec2::Y * 12.0, falls);
    step_app(&mut app, idle());
    assert!(app.world().get_entity(grenade).is_ok());
}

/// `bounceOffEnemies` of the holy water is off.
#[test]
fn a_vial_does_not_burst_on_an_enemy() {
    let (mut app, soldier) = watch(MookKind::Regular, 2, 21);
    let falls = Vec2::new(0.0, -200.0);
    let vial = drop_on(&mut app, soldier, Vec2::Y * 12.0, falls);
    let mark = crate::player::bros::broffy::HolyWaterVial;
    app.world_mut().entity_mut(vial).insert(mark);
    step_app(&mut app, idle());
    assert!(app.world().get_entity(vial).is_ok());
}
