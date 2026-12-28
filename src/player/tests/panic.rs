//! Enemies run away from the abilities of the bros (`Map.PanicUnits`).

use super::bros::{give_special_ammo, press_melee, press_special};
use super::*;
use crate::doodads::{Mook, MookExtra, MookKind};

/// Panic time, direction, and stun of an enemy.
fn fright(app: &App, enemy: Entity) -> (f32, f32, f32) {
    let extra = app.world().get::<MookExtra>(enemy).unwrap();
    let mook = app.world().get::<Mook>(enemy).unwrap();
    (extra.panic, extra.panic_dir, mook.stun)
}

/// An enemy that no attack of the test kills.
fn tough_mook(app: &mut App, feet: Vec2) -> Entity {
    spawn_mook(app, feet, 10_000)
}

fn wide_bro_app(id: usize) -> App {
    let mut app = bro_app(id);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.width = 60;
    let row_count = grid.cells.len();
    for row in 0..row_count {
        grid.cells[row].resize(60, 0);
        grid.back[row].resize(60, 0);
        if row > 0 {
            grid.cells[row].fill(0);
        }
    }
    grid.cells[0].fill(2);
    run_for(&mut app, 0.1, PlayerInput::default());
    give_special_ammo(&mut app);
    app
}

fn hero_feet(app: &mut App) -> Vec2 {
    player_state(app).0
}

/// Runs until the enemy panics.
fn wait_for_panic(app: &mut App, enemy: Entity, seconds: f32) -> (f32, f32, f32) {
    for _ in 0..(seconds * 60.0) as usize {
        step_app(app, PlayerInput::default());
        if fright(app, enemy).0 > 0.0 {
            break;
        }
    }
    fright(app, enemy)
}

/// `RemoteRocket.Update`: 35 px, 0.1 s, away from the rocket.
#[test]
fn enemies_run_away_from_the_rocket_of_dredd() {
    let mut app = wide_bro_app(7);
    let feet = hero_feet(&mut app);
    let above_the_path = tough_mook(&mut app, feet + Vec2::new(90.0, 34.0));
    let far = tough_mook(&mut app, feet + Vec2::new(90.0, 90.0));
    step_app(&mut app, press_special());
    assert_eq!(
        wait_for_panic(&mut app, above_the_path, 1.5),
        (0.1, 1.0, 0.0)
    );
    run_for(&mut app, 1.0, PlayerInput::default());
    let (_, dir, stun) = fright(&app, above_the_path);
    assert_eq!(
        (dir, stun),
        (1.0, 0.0),
        "the rocket passed, the way remains"
    );
    assert_eq!(fright(&app, far), (0.0, 0.0, 0.0));
}

/// `AshBrolliams.Update`: 64 x 16 px, 0.5 s, to the facing side of Ash.
#[test]
fn enemies_run_ahead_of_the_chainsaw_rampage() {
    let mut app = wide_bro_app(13);
    let feet = hero_feet(&mut app);
    let ahead = tough_mook(&mut app, feet + Vec2::new(70.0, 0.0));
    let behind = tough_mook(&mut app, feet - Vec2::new(30.0, 0.0));
    step_app(&mut app, press_special());
    assert_eq!(wait_for_panic(&mut app, ahead, 0.5), (0.5, 1.0, 0.0));
    assert_eq!(fright(&app, behind), (0.5, 1.0, 0.0));
}

/// `AshBrolliams.PerformChainsawMelee` and `Brochete.PerformDisembowelAttack`:
/// the others panic only when the attack has a victim.
#[test]
fn a_gory_melee_scares_the_witnesses() {
    for (id, reach) in [(13, 80.0), (16, 84.0)] {
        for has_victim in [true, false] {
            let mut app = wide_bro_app(id);
            let feet = hero_feet(&mut app);
            if has_victim {
                tough_mook(&mut app, feet + Vec2::new(16.0, 0.0));
            }
            let right = tough_mook(&mut app, feet + Vec2::new(reach + 6.0, 0.0));
            let left = tough_mook(&mut app, feet - Vec2::new(reach - 30.0, 0.0));
            let far = tough_mook(&mut app, feet + Vec2::new(reach + 40.0, 0.0));
            step_app(&mut app, PlayerInput::default());
            step_app(&mut app, press_melee());
            run_for(&mut app, 0.4, PlayerInput::default());
            let time = if has_victim { 2.0 } else { 0.0 };
            let label = format!("bro {id}, victim: {has_victim}");
            let side = |s: f32| if has_victim { s } else { 0.0 };
            assert_eq!(fright(&app, right), (time, side(1.0), 0.0), "{label}");
            assert_eq!(fright(&app, left), (time, side(-1.0), 0.0), "{label}");
            assert_eq!(fright(&app, far), (0.0, 0.0, 0.0), "{label}");
        }
    }
}

/// `IndianaBrones.UseWhip`: the span of the whip x 12 px, 1 s, to the facing
/// side of Indiana.
#[test]
fn the_crack_of_the_whip_drives_enemies_forward() {
    let mut app = wide_bro_app(12);
    let feet = hero_feet(&mut app);
    let near = tough_mook(&mut app, feet + Vec2::new(12.0, 0.0));
    let behind = tough_mook(&mut app, feet - Vec2::new(40.0, 0.0));
    for i in 0..30 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: i < 2,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    assert_eq!(fright(&app, near), (1.0, 1.0, 0.0));
    assert_eq!(fright(&app, behind), (0.0, 0.0, 0.0));
}

/// `Chakram.Update` (32 px) and `RemoteControlExplosiveCar.Update` (48 px):
/// 0.1 s, away.
#[test]
fn enemies_give_way_to_the_chakram_and_the_car() {
    for (id, height) in [(35, 0.0), (43, 0.0)] {
        let mut app = wide_bro_app(id);
        let feet = hero_feet(&mut app);
        let enemy = tough_mook(&mut app, feet + Vec2::new(70.0, height));
        step_app(&mut app, press_special());
        for _ in 0..60 {
            step_app(
                &mut app,
                PlayerInput {
                    move_x: 1.0,
                    ..Default::default()
                },
            );
            if fright(&app, enemy).0 > 0.0 {
                break;
            }
        }
        assert_eq!(fright(&app, enemy), (0.1, 1.0, 0.0), "bro {id}");
    }
}

/// `Grenade.RunWarnings`: 28 px, 0.9 s in the last half second of the fuse;
/// everybody runs on in the own direction, also towards the grenade.
#[test]
fn enemies_flee_a_grenade_that_is_about_to_explode() {
    let mut tested = 0;
    for def in bro_defs::BROS.iter() {
        if !(def.special.class.starts_with("Grenade") || def.special.class == "FlashBang") {
            continue;
        }
        tested += 1;
        let mut app = wide_bro_app(def.id);
        let pos = Vec2::new(400.0, 11.0);
        let enemy = tough_mook(&mut app, Vec2::new(pos.x + 33.0, 8.0));
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::ZERO,
                life: 0.6,
                spin: 0.0,
                def: def.special,
                stuck: true,
            },
            Sprite::default(),
            Transform::from_xyz(pos.x, pos.y, 0.0),
        ));
        run_for(&mut app, 0.07, PlayerInput::default());
        assert_eq!(fright(&app, enemy), (0.0, 0.0, 0.0), "{}", def.name);
        run_for(&mut app, 0.1, PlayerInput::default());
        assert_eq!(fright(&app, enemy), (0.9, -1.0, 0.0), "{}", def.name);
    }
    assert!(tested > 10, "{tested}");
}

fn pulse(app: &mut App, pos: Vec2, flee: Flee, time: f32) {
    app.world_mut().write_message(PanicPulse {
        pos,
        reach: Vec2::splat(20.0),
        flee,
        time,
        forgets: false,
    });
    step_app(app, PlayerInput::default());
}

/// `Map.PanicUnits`: the size of the enemy counts, walls do not.
#[test]
fn a_panic_pulse_reaches_the_bounds_of_the_enemy_through_walls() {
    let mut app = wide_bro_app(0);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][25] = 2;
    let pos = Vec2::new(390.0, 14.0);
    let cases = [
        (MookKind::Regular, Vec2::new(27.0, -6.0), true),
        (MookKind::Regular, Vec2::new(29.0, -6.0), false),
        (MookKind::Regular, Vec2::new(5.0, 19.0), true),
        (MookKind::Regular, Vec2::new(5.0, 21.0), false),
        (MookKind::BigGuy, Vec2::new(31.0, -6.0), true),
        (MookKind::BigGuy, Vec2::new(5.0, 22.0), true),
        (MookKind::BigGuy, Vec2::new(5.0, 24.0), false),
        (MookKind::AlienBrute, Vec2::new(5.0, -6.0), false),
    ];
    for (kind, offset, scared) in cases {
        let enemy = tough_mook(&mut app, pos + offset);
        app.world_mut().get_mut::<MookExtra>(enemy).unwrap().kind = kind;
        let center = pos.y + offset.y + kind.frame_dims().2;
        app.world_mut()
            .get_mut::<Transform>(enemy)
            .unwrap()
            .translation
            .y = center;
        pulse(&mut app, pos, Flee::Away, 0.5);
        let expected = if scared { (0.5, 1.0) } else { (0.0, 0.0) };
        let (panic, dir, _) = fright(&app, enemy);
        assert_eq!((panic, dir), expected, "{kind:?} at {offset}");
        app.world_mut().despawn(enemy);
    }
}

/// `Mook.Panic`: while the enemy panics, `blindTime` only grows. The cry
/// (`PolymorphicAI.Panic`) comes once.
#[test]
fn an_enemy_in_panic_keeps_the_direction_and_cries_once() {
    let mut app = wide_bro_app(0);
    let pos = Vec2::new(390.0, 14.0);
    let enemy = tough_mook(&mut app, Vec2::new(400.0, 8.0));
    let mut cries = 0;
    for (flee, time) in [
        (Flee::Away, 0.5),
        (Flee::Side(-1.0), 0.9),
        (Flee::Away, 0.1),
    ] {
        pulse(&mut app, pos, flee, time);
        cries += app
            .world_mut()
            .resource_mut::<Messages<Sfx>>()
            .drain()
            .filter(|s| *s == Sfx::MookPanic)
            .count();
    }
    assert_eq!(fright(&app, enemy), (0.9, 1.0, 0.0));
    assert_eq!(cries, 1);
}

/// `Mook.Panic` does nothing while `frozenTime > 0`, but a short stun does not
/// stop it.
#[test]
fn a_frozen_enemy_does_not_panic() {
    for (stun, expected) in [(2.0, (0.0, 0.0, 2.0)), (0.2, (0.5, 1.0, 0.2))] {
        let mut app = wide_bro_app(0);
        let enemy = tough_mook(&mut app, Vec2::new(400.0, 8.0));
        app.world_mut().get_mut::<Mook>(enemy).unwrap().stun = stun;
        pulse(&mut app, Vec2::new(390.0, 14.0), Flee::Away, 0.5);
        assert_eq!(fright(&app, enemy), expected);
    }
}

/// `MookRiotShield.PanicAI`.
#[test]
fn a_scared_shield_mook_drops_the_shield() {
    let mut app = wide_bro_app(0);
    let enemy = tough_mook(&mut app, Vec2::new(400.0, 8.0));
    {
        let mut extra = app.world_mut().get_mut::<MookExtra>(enemy).unwrap();
        extra.kind = MookKind::RiotShield;
        extra.has_shield = true;
    }
    pulse(&mut app, Vec2::new(390.0, 14.0), Flee::Away, 0.5);
    assert!(!app.world().get::<MookExtra>(enemy).unwrap().has_shield);
    assert_eq!(fright(&app, enemy), (0.5, 1.0, 0.0));
}
