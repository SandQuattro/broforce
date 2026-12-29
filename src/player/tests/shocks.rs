//! `BroDredd.PerformTazerMeleeAttack`: what the baton does to the enemies.

use super::barrels::{count, grid, wait_until};
use super::climbers::{alien as enemy, at, cell, feet, long_hall, mook, sounds};
use super::soldiers::{extra, has_gun};
use super::*;
use crate::boomer::{Bursting, burst_boomers};
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, PureEvil, Shock, resolve_doodad_hits,
    run_shocks, spawn_mook_corpse, update_mook_corpses,
};
use crate::gore::burst_bodies;
use crate::undead::{Undead, raise_undead};

/// `SteelBlock` in the raw terrain.
const STEEL: u8 = 13;

/// The hero is Dredd and looks to the right. The enemies are so many pixels before him,
/// look to the right, too, and do not walk about.
pub(super) fn dredd(others: &[(MookKind, f32)]) -> (App, Vec<Entity>) {
    let mut app = long_hall(8, at(5, 1));
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(7).unwrap()));
    app.add_systems(
        Update,
        (
            run_shocks.after(update_player).before(resolve_doodad_hits),
            burst_bodies.after(update_mook_corpses),
        ),
    );
    let others = others.iter().map(|&(kind, gap)| {
        let enemy = enemy(&mut app, kind, at(5, 1) + Vec2::X * gap, false);
        let mut body = app.world_mut().get_mut::<Mook>(enemy).unwrap();
        (body.facing, body.stun) = (1.0, 9.0);
        enemy
    });
    let others = others.collect();
    (app, others)
}

fn melee(is_first: bool) -> PlayerInput {
    PlayerInput {
        melee_just_pressed: is_first,
        melee_held: true,
        ..default()
    }
}

/// Holds the button up to the end of the frame in which the last of the `strikes` lands.
pub(super) fn shock(app: &mut App, strikes: usize) {
    let mut seen = 0;
    for frame in 0..300 {
        step_app(app, melee(frame == 0));
        seen += sounds(app, Sfx::Tazer);
        if seen == strikes {
            // [`run_shocks`] learns of the blow in the next frame.
            step_app(app, melee(false));
            return;
        }
    }
    panic!("only {seen} strikes");
}

/// Lets the button go and strikes on. The count starts anew, but the shocks stay.
fn shock_anew(app: &mut App, strikes: usize) {
    let turn = PlayerInput {
        move_x: 1.0,
        ..melee(false)
    };
    step_app(app, turn);
    shock(app, strikes);
}

/// The enemy looks to the `facing`, and Dredd stands on his other or on this side.
fn beside(kind: MookKind, side: f32, facing: f32) -> (App, Entity) {
    let (mut app, all) = dredd(&[(kind, -10.0 * side)]);
    let world = app.world_mut();
    world
        .query::<&mut Player>()
        .single_mut(world)
        .unwrap()
        .facing = -side;
    world.get_mut::<Mook>(all[0]).unwrap().facing = facing;
    (app, all[0])
}

/// A dead one so many pixels before the hero.
fn lay(app: &mut App, kind: MookKind, gap: f32) -> Entity {
    let sprites = DoodadSprites::default();
    let pos = at(5, 1) + Vec2::new(gap, kind.frame_dims().2);
    let world = app.world_mut();
    let commands = &mut world.commands();
    let body = spawn_mook_corpse(
        commands,
        Some(&sprites),
        pos,
        Vec2::ZERO,
        1.0,
        kind,
        Some(0),
    );
    world.flush();
    body.unwrap()
}

fn is_gone(app: &App, enemy: Entity) -> bool {
    app.world().get::<Mook>(enemy).is_none()
}

fn corpse(app: &mut App) -> &MookCorpse {
    let world = app.world_mut();
    world.query::<&MookCorpse>().single(world).unwrap()
}

fn shows(app: &App, is_it: impl Fn(&VfxEvent) -> bool) -> usize {
    let events = app.world().resource::<Messages<VfxEvent>>();
    let new = events.iter_current_update_messages();
    new.filter(|event| is_it(event)).count()
}

fn is_flash(event: &VfxEvent) -> bool {
    matches!(event, VfxEvent::WhiteFlash { .. })
}

/// `Map.HitClosestUnit` with the ranges 13 and 24 around the point 4 px before him.
#[test]
fn the_baton_reaches_a_little_behind_the_hero() {
    for (gap, reaches) in [(24.5, true), (25.5, false), (-16.5, true), (-17.5, false)] {
        let (mut app, all) = dredd(&[(MookKind::Regular, gap)]);
        shock(&mut app, 1);
        let is_shocked = extra(&app, all[0]).shock.damage > 0;
        assert_eq!(is_shocked, reaches, "{gap}");
    }
}

#[test]
fn the_baton_shocks_only_the_closest_enemy() {
    let (mut app, all) = dredd(&[(MookKind::Regular, 18.0), (MookKind::Regular, 10.0)]);
    shock(&mut app, 2);
    assert_eq!(extra(&app, all[1]).shock.damage, 2);
    assert_eq!(extra(&app, all[0]).shock, Shock::default());
}

/// `stunTime`, and `Stop` of those whom `immuneToPlasmaShock` does not save.
#[test]
fn a_shock_stops_him_for_a_moment() {
    for (kind, time, stops) in [
        (MookKind::Regular, 0.7, true),
        (MookKind::Dog, 0.7, true),
        (MookKind::BigGuy, 0.33, false),
        (MookKind::HellBoomer, 0.33, false),
        (MookKind::AlienBrute, 0.33, false),
    ] {
        let (mut app, all) = dredd(&[(kind, 10.0)]);
        shock(&mut app, 1);
        let mut body = app.world_mut().get_mut::<Mook>(all[0]).unwrap();
        (body.vel.x, body.stun) = (60.0, 0.01);
        shock(&mut app, 1);
        let body = mook(&app, all[0]);
        assert!((time - 0.02..=time).contains(&body.stun), "{kind:?}");
        assert_eq!(body.vel.x == 0.0, stops, "{kind:?}: {}", body.vel.x);
        // Stars without a moan.
        let body = extra(&app, all[0]);
        assert!(body.dazed > time - 0.05, "{kind:?}");
        assert_eq!(body.moans_in, 0.0);
        assert_eq!(body.hp, kind.health());
    }
}

/// `shockCounter`: he takes what has gathered when no shock follows for 0.5 s.
#[test]
fn the_shocks_hurt_when_they_are_over() {
    for (kind, dies) in [(MookKind::Regular, true), (MookKind::BigGuy, false)] {
        let (mut app, all) = dredd(&[(kind, 10.0)]);
        // A short press: seven strikes.
        step_app(&mut app, melee(true));
        let (mut strikes, mut last) = (0, 0);
        for frame in 0..100 {
            if is_gone(&app, all[0]) || extra(&app, all[0]).hp < kind.health() {
                assert!(
                    (29..=33).contains(&(frame - last)),
                    "{kind:?}: {last}, {frame}"
                );
                break;
            }
            step_app(&mut app, PlayerInput::default());
            let new = sounds(&app, Sfx::Tazer);
            if new > 0 {
                (strikes, last) = (strikes + new, frame);
            }
        }
        assert_eq!(strikes, 7);
        assert_eq!(is_gone(&app, all[0]), dies, "{kind:?}");
        if dies {
            assert_eq!(corpse(&mut app).hp, -4);
        } else {
            assert_eq!(extra(&app, all[0]).hp, 18);
            assert_eq!(extra(&app, all[0]).shock, Shock::default());
        }
    }
}

/// `shockDamage > 28`: `GibOnImpact`.
#[test]
fn many_shocks_burst_him_whatever_his_health() {
    let (mut app, all) = dredd(&[(MookKind::HellBigGuy, 10.0)]);
    shock(&mut app, 28);
    // Twenty of the plasma, too.
    assert_eq!(extra(&app, all[0]).hp, 40 - 18);
    let frames = wait_until_held(&mut app, |app| is_gone(app, all[0]));
    assert!(frames <= 5, "{frames}");
    // The plasma on him flashes, but does not blow up.
    assert_eq!(shows(&app, is_flash), 1);
    let gibs = |event: &VfxEvent| matches!(event, VfxEvent::Gibs { .. });
    assert_eq!(shows(&app, gibs), 1);
    assert_eq!(app.world().resource::<Messages<WreckBlast>>().len(), 0);

    // `canGib` of the brute is off.
    let (mut app, all) = dredd(&[(MookKind::AlienBrute, 10.0)]);
    shock(&mut app, 29);
    assert_eq!(extra(&app, all[0]).hp, 100 - 20 - 29);
    assert_eq!(extra(&app, all[0]).shock.damage, 0);
}

fn wait_until_held(app: &mut App, done: impl Fn(&App) -> bool) -> usize {
    for frame in 0..60 {
        if done(app) {
            return frame;
        }
        step_app(app, melee(false));
    }
    panic!("nothing happens");
}

/// `tasedCount > 12`: `DamageType.Plasma`, of which the first one does no harm.
#[test]
fn a_long_blow_charges_him_with_plasma() {
    let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0)]);
    shock(&mut app, 13);
    assert_eq!(extra(&app, all[0]).shock.plasma, 0);
    shock(&mut app, 1);
    assert_eq!(extra(&app, all[0]).shock.plasma, 1);
    assert_eq!(sounds(&app, Sfx::Zapped), 1);
    assert_eq!(extra(&app, all[0]).hp, 25);
    shock(&mut app, 2);
    assert_eq!(extra(&app, all[0]).shock.plasma, 3);
    assert_eq!(extra(&app, all[0]).hp, 23);
}

/// `plasmaDamage > 1` in `Mook.Update`.
#[test]
fn a_single_charge_goes_out() {
    let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0)]);
    shock(&mut app, 14);
    run_for(&mut app, 0.4, PlayerInput::default());
    assert_eq!(extra(&app, all[0]).shock.plasma, 0);
    assert_eq!(extra(&app, all[0]).hp, 25);
}

/// `plasmaCounter` of 0.33 s, and of 0.1 s from seven on.
#[test]
fn much_plasma_blows_up_sooner() {
    for (strikes, usual) in [(19, 18..=22), (20, 3..=8)] {
        let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0)]);
        shock(&mut app, strikes);
        let frames = wait_until(&mut app, "he dies", |app| is_gone(app, all[0]));
        assert!(usual.contains(&frames), "{strikes}: {frames}");
    }
}

/// `CheckPlasmaDeath` wants the plasma and a body in pieces.
#[test]
fn whoever_only_dies_or_has_no_plasma_does_not_flash() {
    // 30 points of the plasma for 23 of health, and twenty shocks for three.
    for (kind, first, second, leaves_body) in [
        (MookKind::BigGuy, 16, 0, true),
        (MookKind::Regular, 8, 12, false),
    ] {
        let (mut app, all) = dredd(&[(kind, 10.0)]);
        shock(&mut app, first);
        if second > 0 {
            shock_anew(&mut app, second);
        }
        let mut flashes = 0;
        for _ in 0..40 {
            step_app(&mut app, PlayerInput::default());
            flashes += shows(&app, is_flash);
        }
        assert!(is_gone(&app, all[0]), "{kind:?}");
        assert_eq!(flashes, 0, "{kind:?}");
        assert_eq!(count::<MookCorpse>(&mut app) > 0, leaves_body, "{kind:?}");
    }
}

/// `tasedCount` of `BroDredd.Update` and of another unit.
#[test]
fn a_step_or_another_enemy_resets_the_count() {
    let charged = |app: &App, enemy: Entity| extra(app, enemy).shock.plasma;
    let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0)]);
    shock(&mut app, 8);
    shock_anew(&mut app, 12);
    assert_eq!(charged(&app, all[0]), 0);
    shock(&mut app, 1);
    assert_eq!(charged(&app, all[0]), 1);

    let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0), (MookKind::BigGuy, 90.0)]);
    shock(&mut app, 8);
    for (enemy, x) in [(all[0], 90.0), (all[1], 5.0)] {
        let mut place = app.world_mut().get_mut::<Transform>(enemy).unwrap();
        place.translation.x = at(5, 1).x + x;
    }
    shock(&mut app, 13);
    assert_eq!([charged(&app, all[0]), charged(&app, all[1])], [0, 0]);
    shock(&mut app, 1);
    assert_eq!([charged(&app, all[0]), charged(&app, all[1])], [0, 1]);
}

/// `plasmaCounter` and `CheckPlasmaDeath`.
#[test]
fn a_charged_one_blows_up_and_charges_those_around() {
    let kind = MookKind::Regular;
    let others = [(MookKind::BigGuy, 10.0), (kind, 38.0), (kind, 64.0)];
    let (mut app, all) = dredd(&others);
    let grid = &mut *app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[0].fill(STEEL);
    let health = TerrainHealth::from_grid(grid);
    app.insert_resource(health);
    let far = enemy(&mut app, kind, at(16, 1), false);
    app.world_mut().get_mut::<Mook>(far).unwrap().stun = 9.0;
    // Four of the plasma: 40 points.
    shock(&mut app, 17);
    let mut times = vec![];
    for enemy in all {
        let frames = wait_until(&mut app, "he dies", |app| is_gone(app, enemy));
        times.push(frames);
    }
    // The first one bursts 0.33 s after the last strike, and the second one falls.
    assert!((18..=22).contains(&times[0]), "{times:?}");
    assert!(times[1] <= 2, "{times:?}");
    // The third one was out of reach of the first blast.
    assert!((18..=23).contains(&times[2]), "{times:?}");
    run_for(&mut app, 0.5, PlayerInput::default());
    assert!(!is_gone(&app, far));
    // Not even bodies are left.
    assert_eq!(count::<MookCorpse>(&mut app), 0);
    let world = app.world_mut();
    assert!(!world.query::<&PlayerLife>().single(world).unwrap().dead);
}

/// `MapController.DamageGround` with 5 points.
#[test]
fn the_plasma_breaks_the_ground_under_him() {
    for (strikes, is_broken) in [(17, true), (14, false)] {
        let (mut app, _) = dredd(&[(MookKind::BigGuy, 16.0)]);
        shock(&mut app, strikes);
        run_for(&mut app, 0.4, PlayerInput::default());
        assert_eq!(grid(&app).raw(6, 0) == 0, is_broken, "{strikes}");
    }
}

/// `EffectsController.CreateElectricShock`, and `CreateWhiteFlashPop`.
#[test]
fn the_shocks_are_seen_and_heard() {
    let puffs = |app: &App| {
        let events = app.world().resource::<Messages<VfxEvent>>();
        let new = events.iter_current_update_messages();
        let puffs = new.filter_map(|event| match event {
            VfxEvent::ElectricShock { pos } => Some(pos.y),
            _ => None,
        });
        puffs.collect::<Vec<_>>()
    };
    for (kind, height) in [(MookKind::Regular, 8.0), (MookKind::BigGuy, 14.0)] {
        let (mut app, all) = dredd(&[(kind, 10.0)]);
        shock(&mut app, 1);
        let [y] = puffs(&app)[..] else {
            panic!("{kind:?}");
        };
        let gap = y - feet(&app, all[0]).y - height;
        assert!(gap.abs() <= 1.0, "{kind:?}: {gap}");
        assert_eq!(sounds(&app, kind.voice(Sfx::GibSplat)), 1, "{kind:?}");
    }
}

/// `Mook.AnimateIdle`.
#[test]
fn a_shocked_one_trembles_without_his_gun() {
    for kind in [
        MookKind::Regular,
        MookKind::BigGuy,
        MookKind::Dog,
        MookKind::AlienBrute,
    ] {
        let (mut app, all) = dredd(&[(kind, 10.0)]);
        shock(&mut app, 2);
        let mut cells = vec![];
        for _ in 0..12 {
            step_app(&mut app, melee(false));
            cells.push(cell(&app, all[0]));
            assert!(!has_gun(&app, all[0]), "{kind:?}");
        }
        cells.dedup();
        assert!(cells.len() > 4, "{kind:?}: {cells:?}");
        assert!(
            cells.iter().all(|cell| [(6, 3), (7, 3)].contains(cell)),
            "{kind:?}: {cells:?}"
        );
    }
    // It is over with the last shock.
    let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0)]);
    step_app(&mut app, melee(true));
    run_for(&mut app, 1.3, PlayerInput::default());
    assert_ne!(cell(&app, all[0]).1, 3);
    assert!(has_gun(&app, all[0]));
}

/// `HitClosestUnit` takes the dead when nobody is alive, and `ShowDeadElectrifiedFrame`.
#[test]
fn the_baton_shocks_a_body_too() {
    let body_cells = |app: &mut App| {
        let mut cells = std::collections::BTreeSet::new();
        for _ in 0..12 {
            step_app(app, melee(false));
            let world = app.world_mut();
            let mut bodies = world.query::<(&Sprite, &MookCorpse)>();
            let (sprite, body) = bodies.single(world).unwrap();
            let rect = sprite.rect.unwrap();
            let corner = rect.min / rect.size();
            if body.grounded {
                cells.insert((corner.x as usize, corner.y as usize));
            }
        }
        cells
    };
    for (kind, lying) in [
        (MookKind::Regular, [(17, 3), (18, 3)]),
        (MookKind::AlienXenomorph, [(16, 0), (18, 0)]),
    ] {
        let (mut app, all) = dredd(&[(kind, 10.0)]);
        // He falls after the first press, and lies there.
        step_app(&mut app, melee(true));
        wait_until(&mut app, "he dies", |app| is_gone(app, all[0]));
        run_for(&mut app, 0.4, PlayerInput::default());
        let hp = corpse(&mut app).hp;
        assert!(corpse(&mut app).grounded);
        shock(&mut app, 2);
        assert!(!corpse(&mut app).grounded, "he hops");
        assert_eq!(corpse(&mut app).shock.damage, 2, "{kind:?}");
        assert_eq!(body_cells(&mut app), lying.into(), "{kind:?}");
        // Only the living take the shocks when they are over.
        run_for(&mut app, 1.0, PlayerInput::default());
        assert!(corpse(&mut app).shock.damage > 2, "{kind:?}");
        assert_eq!(corpse(&mut app).hp, hp);
        // A living one comes first.
        let near = enemy(&mut app, kind, at(5, 1) + Vec2::X * 20.0, false);
        app.world_mut().get_mut::<Mook>(near).unwrap().stun = 9.0;
        shock(&mut app, 2);
        assert_eq!(extra(&app, near).shock.damage, 2, "{kind:?}");
    }
}

/// `tasedUnit` stays the same when he dies.
#[test]
fn death_does_not_reset_the_count() {
    let (mut app, all) = dredd(&[(MookKind::Regular, 10.0)]);
    // The second, the third, and the fourth of the plasma take a point each.
    shock(&mut app, 17);
    assert!(is_gone(&app, all[0]));
    shock(&mut app, 1);
    assert_eq!(corpse(&mut app).shock.plasma, 5);
}

/// `Map.ExplodeUnits` with `DamageType.Plasma`, and `ShowDeadElectrifiedFrame`.
#[test]
fn the_blast_charges_a_body() {
    let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0)]);
    let body = lay(&mut app, MookKind::Regular, 38.0);
    shock(&mut app, 17);
    wait_until(&mut app, "he blows up", |app| is_gone(app, all[0]));
    let shock = |app: &App| app.world().get::<MookCorpse>(body).map(|body| body.shock);
    wait_until(&mut app, "the body has it", |app| {
        shock(app).is_some_and(|shock| shock.plasma == 4)
    });
    for _ in 0..10 {
        step_app(&mut app, PlayerInput::default());
        let (col, row) = cell(&app, body);
        assert!(row == 3 && (15..=18).contains(&col), "{col}, {row}");
    }
    let frames = wait_until(&mut app, "it bursts", |app| shock(app).is_none());
    assert!((6..=14).contains(&frames), "{frames}");
}

/// `MookHellBoomer.Damage` of a dead one: the plasma makes him burst before his time.
#[test]
fn the_plasma_bursts_a_boomer() {
    let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0)]);
    app.add_systems(Update, burst_boomers.after(update_mook_corpses));
    shock(&mut app, 17);
    let body = lay(&mut app, MookKind::HellBoomer, 38.0);
    let dies = wait_until(&mut app, "he blows up", |app| is_gone(app, all[0]));
    let bursts = wait_until(&mut app, "the body bursts", |app| {
        app.world().get::<Bursting>(body).is_none()
    });
    // 1.2 s without the plasma.
    assert!((36..=48).contains(&(dies + bursts)), "{dies}, {bursts}");
}

/// `Animal.Damage` knows neither shocks nor plasma.
#[test]
fn a_pig_only_feels_the_blows() {
    let kind = MookKind::Pig;
    let (mut app, all) = dredd(&[(kind, 10.0)]);
    shock(&mut app, 2);
    assert_eq!(extra(&app, all[0]).hp, kind.health() - 2);
    assert_eq!(extra(&app, all[0]).shock, Shock::default());

    let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0), (kind, 38.0)]);
    app.world_mut().get_mut::<MookExtra>(all[1]).unwrap().hp = 60;
    shock(&mut app, 17);
    wait_until(&mut app, "it feels the blast", |app| {
        extra(app, all[1]).hp < 60
    });
    assert_eq!(extra(&app, all[1]).shock, Shock::default());
}

/// `ResetResurrectionDelay`.
#[test]
fn an_undead_does_not_rise_under_the_baton() {
    for is_struck in [true, false] {
        let (mut app, _) = dredd(&[]);
        app.init_resource::<DoodadSprites>();
        app.add_systems(Update, raise_undead.after(run_shocks));
        let body = lay(&mut app, MookKind::Undead, 10.0);
        if is_struck {
            shock(&mut app, 9);
            shock_anew(&mut app, 9);
            shock_anew(&mut app, 9);
        } else {
            run_for(&mut app, 1.7, PlayerInput::default());
        }
        assert_eq!(app.world().get::<Undead>(body).is_some(), is_struck);
    }
}

/// `MookRiotShield.Damage` with the `direction` of the plasma, which is that of Dredd.
#[test]
fn a_shield_keeps_the_plasma_off_the_front() {
    for (facing, shocks, plasma) in [(1.0, 15, 0), (-1.0, 0, 2)] {
        let (mut app, soldier) = beside(MookKind::RiotShield, 1.0, facing);
        shock(&mut app, 14);
        // He would turn round without it.
        app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 0.3;
        shock(&mut app, 1);
        let shock = extra(&app, soldier).shock;
        assert_eq!((shock.damage, shock.plasma), (shocks, plasma), "{facing}");
        let stun = mook(&app, soldier).stun;
        let usual = if shocks > 0 { 0.68..=0.7 } else { 0.48..=0.5 };
        assert!(usual.contains(&stun), "{facing}: {stun}");
    }
}

/// The plasma of a blast does not hurt him either if he looks at it.
#[test]
fn a_shield_keeps_a_blast_of_plasma_off() {
    for (facing, dies) in [(-1.0, false), (1.0, true)] {
        let (mut app, all) = dredd(&[(MookKind::BigGuy, 10.0), (MookKind::RiotShield, 38.0)]);
        app.world_mut().get_mut::<Mook>(all[1]).unwrap().facing = facing;
        shock(&mut app, 17);
        wait_until(&mut app, "he blows up", |app| is_gone(app, all[0]));
        run_for(&mut app, 0.5, PlayerInput::default());
        assert_eq!(is_gone(&app, all[1]), dies, "{facing}");
    }
}

/// The same with `blindTime > 0` or `fireAmount > 35`.
#[test]
fn panic_or_fire_opens_his_guard() {
    for (panic, fire, shocks) in [(5.0, 0, 1), (0.0, 36, 1), (0.0, 35, 0)] {
        let (mut app, soldier) = beside(MookKind::RiotShield, -1.0, -1.0);
        let mut body = app.world_mut().get_mut::<MookExtra>(soldier).unwrap();
        (body.panic, body.fire_on_shield) = (panic, fire);
        shock(&mut app, 1);
        let shock = extra(&app, soldier).shock;
        assert_eq!(shock.damage, shocks, "{panic}, {fire}");
    }
}

/// `DisarmShield`: after more than 35 points, or after a blast.
#[test]
fn the_shocks_or_the_blast_take_his_shield() {
    for (strikes, before, stays) in [(1, 34, true), (1, 35, false), (15, 0, false)] {
        let (mut app, soldier) = beside(MookKind::RiotShield, -1.0, 1.0);
        shock(&mut app, strikes);
        let body = |app: &App| extra(app, soldier).clone();
        app.world_mut()
            .get_mut::<MookExtra>(soldier)
            .unwrap()
            .shield_damage = before;
        // The release takes some strikes more, unless he is out of reach.
        let place = &mut app.world_mut().get_mut::<Transform>(soldier).unwrap();
        place.translation.x += 200.0;
        app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 9.0;
        let time = if strikes == 1 { 0.6 } else { 0.4 };
        run_for(&mut app, time, PlayerInput::default());
        assert_eq!(body(&app).has_shield, stays, "{strikes}, {before}");
        let hp = if strikes == 1 { 3 } else { 2 };
        assert_eq!(body(&app).hp, hp, "it saves him");
    }
}

/// `MookRiotShield.Damage`: the shock comes from the left for him, wherever Dredd
/// stands, and what has gathered never comes past the shield.
#[test]
fn a_shield_keeps_the_shocks_off() {
    for (facing, feels) in [(1.0, true), (-1.0, false)] {
        let (mut app, all) = dredd(&[(MookKind::RiotShield, 10.0)]);
        app.world_mut().get_mut::<Mook>(all[0]).unwrap().facing = facing;
        step_app(&mut app, melee(true));
        for _ in 0..70 {
            step_app(&mut app, PlayerInput::default());
            app.world_mut().get_mut::<Mook>(all[0]).unwrap().facing = facing;
        }
        let body = extra(&app, all[0]);
        assert_eq!(body.hp, 3, "{facing}");
        // Seven shocks, and those that have gathered.
        assert_eq!(body.shield_damage, if feels { 14 } else { 7 });
        assert!(body.has_shield);
    }
}

/// The others, whom [`run_shocks`] does not know, take the damage at once.
#[test]
fn a_boss_takes_the_shocks_at_once() {
    for (gap, reaches) in [(12.0, true), (26.5, false)] {
        let (mut app, _) = dredd(&[]);
        let evil = PureEvil {
            health: 100,
            alive: true,
            vel_y: 0.0,
            anim_counter: 0.0,
        };
        let place = at(5, 1) + Vec2::new(gap, SPRITE_OFFSET_Y);
        let tf = Transform::from_translation(place.extend(0.0));
        let evil = app.world_mut().spawn((evil, Sprite::default(), tf)).id();
        for (strikes, damage) in [(13, 13), (3, 13 + 6)] {
            shock(&mut app, strikes);
            let health = app.world().get::<PureEvil>(evil).unwrap().health;
            assert_eq!(health, if reaches { 100 - damage } else { 100 }, "{gap}");
        }
    }
}

/// Dredd has seen the enemies.
fn ready(others: &[(MookKind, f32)]) -> (App, Vec<Entity>) {
    let (mut app, others) = dredd(others);
    step_app(&mut app, PlayerInput::default());
    (app, others)
}

fn run_up(is_first: bool) -> PlayerInput {
    PlayerInput {
        move_x: 1.0,
        ..melee(is_first)
    }
}

/// The row of the sheet of the hero.
fn body_row(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&Sprite, With<Player>>();
    let sprite = heroes.single(world).unwrap();
    (sprite.rect.unwrap().min.y / 32.0) as usize
}

/// `dashingMelee`: with a direction he runs up to 8 px before the soldier whom he chose
/// with the press, but only for three frames of the animation.
#[test]
fn dredd_runs_up_to_his_victim() {
    use MookKind::{AlienXenomorph, Regular};
    for (enemy, way) in [
        (None, 16.5),
        (Some((Regular, 50.0)), 27.8),
        (Some((Regular, 30.0)), 17.6),
        (Some((Regular, 20.0)), 9.7),
        (Some((Regular, 8.0)), 0.0),
        // He turns around to the one behind him.
        (Some((Regular, -15.0)), -6.1),
        // `IsUnitNearby` of 28 px around the point 16 px before him: too far.
        (Some((Regular, 55.0)), 16.5),
        (Some((Regular, -21.0)), 16.5),
        // Not a soldier.
        (Some((AlienXenomorph, 20.0)), 16.5),
    ] {
        let (mut app, _) = ready(enemy.as_slice());
        let start = player_state(&mut app).0.x;
        for frame in 0..30 {
            let waits = frame == 0 || buffs(&app).dredd_tazer_frame < 2;
            step_app(&mut app, run_up(frame == 0));
            let gone = player_state(&mut app).0.x - start;
            assert!(!waits || gone == 0.0, "{enemy:?}: {gone}");
        }
        let gone = player_state(&mut app).0.x - start;
        assert!((gone - way).abs() < 2.0, "{enemy:?}: {gone}");
        // The direction that is still held turns him back.
        assert_eq!(player_full(&mut app).0.facing, 1.0);
    }
}

#[test]
fn dredd_goes_to_the_nearest_of_two_and_follows_him() {
    let (mut app, all) = ready(&[(MookKind::Regular, 40.0), (MookKind::Regular, 20.0)]);
    let start = player_state(&mut app).0.x;
    step_app(&mut app, run_up(true));
    for _ in 0..30 {
        let world = app.world_mut();
        world.get_mut::<Transform>(all[1]).unwrap().translation.x = start + 14.0;
        step_app(&mut app, run_up(false));
    }
    let gone = player_state(&mut app).0.x - start;
    assert!((3.5..6.0).contains(&gone), "{gone}");
}

#[test]
fn dredd_chooses_anew_with_the_next_blow() {
    use MookKind::BigGuy;
    let (mut app, all) = ready(&[(BigGuy, 20.0), (BigGuy, 45.0)]);
    let start = player_state(&mut app).0.x;
    step_app(&mut app, melee(true));
    while buffs(&app).dredd_tazer_active {
        step_app(&mut app, PlayerInput::default());
    }
    for frame in 0..30 {
        for (enemy, gap) in all.iter().zip([45.0, 20.0]) {
            let mut tf = app.world_mut().get_mut::<Transform>(*enemy).unwrap();
            tf.translation.x = start + gap;
        }
        // He has to see them in their new places.
        let input = if frame == 0 {
            PlayerInput::default()
        } else {
            run_up(frame == 1)
        };
        step_app(&mut app, input);
    }
    let gone = player_state(&mut app).0.x - start;
    assert!((8.5..11.0).contains(&gone), "{gone}");
}

/// Without his victim he runs on as if there had been none.
#[test]
fn dredd_runs_on_when_the_victim_is_gone() {
    let (mut app, all) = ready(&[(MookKind::Regular, 8.0)]);
    let start = player_state(&mut app).0.x;
    step_app(&mut app, run_up(true));
    app.world_mut().despawn(all[0]);
    for _ in 0..30 {
        step_app(&mut app, run_up(false));
    }
    let gone = player_state(&mut app).0.x - start;
    assert!((14.5..18.5).contains(&gone), "{gone}");
}

#[test]
fn without_a_direction_dredd_strikes_where_he_stands() {
    let (mut app, _) = ready(&[(MookKind::Regular, 30.0)]);
    let start = player_state(&mut app).0.x;
    for frame in 0..40 {
        // A direction that comes later does not count.
        let input = if frame < 3 { melee } else { run_up };
        step_app(&mut app, input(frame == 0));
        assert_eq!(player_state(&mut app).0.x, start);
        assert_eq!(body_row(&mut app), 8);
    }
}

/// `CheckFacingDirection`.
#[test]
fn a_striking_dredd_turns_around() {
    let (mut app, all) = ready(&[(MookKind::Regular, 20.0), (MookKind::Regular, -20.0)]);
    shock(&mut app, 1);
    let turn = PlayerInput {
        move_x: -1.0,
        ..melee(false)
    };
    let start = player_state(&mut app).0.x;
    for _ in 0..10 {
        step_app(&mut app, turn);
    }
    assert_eq!(player_full(&mut app).0.facing, -1.0);
    assert_eq!(player_state(&mut app).0.x, start);
    assert!(all.iter().all(|&all| extra(&app, all).shock.damage > 0));
}

/// `num = (frame <= 5) ? 10 : 9`.
#[test]
fn a_running_dredd_leans_forward_up_to_the_last_frame() {
    let (mut app, _) = ready(&[]);
    for frame in 0..60 {
        step_app(&mut app, run_up(frame == 0));
        let row = if buffs(&app).dredd_tazer_frame <= 5 {
            9
        } else {
            8
        };
        assert_eq!(body_row(&mut app), row, "{frame}");
    }
}

/// `standingMelee`: `Y > groundHeight + 1`. The one who runs up strikes on.
#[test]
fn a_standing_dredd_stops_striking_when_he_falls() {
    for (press, stops) in [(melee as fn(bool) -> PlayerInput, true), (run_up, false)] {
        let (mut app, _) = ready(&[]);
        for frame in 0..20 {
            step_app(&mut app, press(frame == 0));
        }
        assert!(buffs(&app).dredd_tazer_active);
        app.world_mut().resource_mut::<TerrainGrid>().cells[0][2..12].fill(0);
        for _ in 0..4 {
            step_app(&mut app, press(false));
        }
        assert_eq!(!buffs(&app).dredd_tazer_active, stops);
    }
}

/// `jumpingMelee` ends on the ground, but the strikes go on there.
#[test]
fn a_dredd_who_jumps_strikes_on_after_he_has_landed() {
    let (mut app, _) = ready(&[(MookKind::Regular, 40.0)]);
    let (mut other, _) = ready(&[(MookKind::Regular, 40.0)]);
    let runs = PlayerInput {
        move_x: 1.0,
        ..default()
    };
    let jump = PlayerInput {
        jump_held: true,
        jump_just_pressed: true,
        ..runs
    };
    step_app(&mut app, jump);
    step_app(&mut other, jump);
    for frame in 0..60 {
        step_app(&mut app, run_up(frame == 0));
        step_app(&mut other, runs);
        assert!(buffs(&app).dredd_tazer_active);
        let (at, is_grounded, _) = player_state(&mut app);
        if is_grounded {
            assert!(frame > 5, "he has not jumped");
            step_app(&mut app, run_up(false));
            let landed = player_state(&mut app).0.x;
            step_app(&mut app, run_up(false));
            assert_eq!(player_state(&mut app).0.x, landed);
            assert_eq!(body_row(&mut app), 8);
            return;
        }
        // The direction steers him as in any jump.
        assert_eq!(at, player_state(&mut other).0, "{frame}");
        assert_eq!(body_row(&mut app), 9);
    }
    panic!("he has not landed");
}

/// `Map.DamageDoodads` comes before the enemies, 4 px before him at his feet.
#[test]
fn every_strike_reaches_the_doodads_beside_an_enemy() {
    for enemies in [&[(MookKind::Regular, 10.0)][..], &[]] {
        let (mut app, _) = dredd(enemies);
        let mut blows = 0;
        for frame in 0..60 {
            step_app(&mut app, melee(frame == 0));
            let new = app.world().resource::<Messages<DoodadBlow>>();
            let new: Vec<_> = new.iter_current_update_messages().copied().collect();
            assert_eq!(new.len(), sounds(&app, Sfx::Tazer), "{frame}");
            let place = DoodadBlow(at(5, 1) + Vec2::X * 4.0);
            assert!(new.iter().all(|blow| *blow == place), "{new:?}");
            blows += new.len();
        }
        assert!(blows > 5, "{blows}");
    }
}
