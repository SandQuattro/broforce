//! `AlienFaceHugger`, `FacehuggerAI`, and the flex of the hero.

use super::barrels::{count, wait_until};
use super::beefy_satan::place_hero;
use super::hanging::hall;
use super::spikes::count_lives;
use super::*;
use crate::alien_ai::run_climbers;
use crate::climbers::{Dangling, cling};
use crate::dogs::grow_dogs;
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, feet_of, spawn_mook_with_vel,
};
use crate::face_hugger::{Leap, OnFace, hug_heroes, leap_face_huggers};

const HUGGER: MookKind = MookKind::AlienFaceHugger;
/// The feet of the hero, who looks to the right.
const HERO: Vec2 = Vec2::new(48.0, 8.0);

/// Bro `id` in a hall whose ceiling is row 6, without enemies.
fn den(id: usize) -> App {
    let mut app = hall(id, Some(6));
    count_lives(&mut app);
    app.add_systems(
        Update,
        (
            run_climbers,
            leap_face_huggers,
            hug_heroes,
            update_player_life,
            grow_dogs,
        )
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    app
}

fn idle() -> PlayerInput {
    PlayerInput::default()
}

fn flex() -> PlayerInput {
    PlayerInput {
        flex_held: true,
        flex_just_pressed: true,
        ..default()
    }
}

/// An enemy with his feet `dx` px to the right of the hero.
fn place(app: &mut App, kind: MookKind, dx: f32) -> Entity {
    place_at(app, kind, HERO + Vec2::new(dx, 0.0))
}

fn place_at(app: &mut App, kind: MookKind, feet: Vec2) -> Entity {
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    let still = Vec2::ZERO;
    let commands = &mut world.commands();
    let mook = spawn_mook_with_vel(commands, &sprites, feet, still, kind, false, false);
    world.flush();
    mook
}

fn hugged(app: &App) -> bool {
    let buffs = app.world().resource::<ActiveSpecialBuffs>();
    buffs.hug.hugger.is_some()
}

fn life(app: &mut App) -> &PlayerLife {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap()
}

fn lives(app: &App) -> u32 {
    app.world().resource::<PlayerLives>().0
}

fn feet(app: &App, mook: Entity) -> Vec2 {
    let world = app.world();
    let kind = world.get::<MookExtra>(mook).unwrap().kind;
    feet_of(world.get::<Transform>(mook).unwrap(), kind.frame_dims().2)
}

fn cell(app: &App, sprite: Entity) -> (usize, usize) {
    let corner = app.world().get::<Sprite>(sprite).unwrap().rect.unwrap().min / BODY_SIZE;
    (corner.x as usize, corner.y as usize)
}

/// Lets a hugger beside the hero take hold of him.
fn hug(app: &mut App) -> Entity {
    let mook = place(app, HUGGER, 16.0);
    wait_until(app, "it takes hold", |app| hugged(app));
    mook
}

fn hero(app: &mut App) -> Entity {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<Entity, With<Player>>();
    heroes.single(world).unwrap()
}

/// `PressSpecial`, `UseSpecial`, and `ConnectToFaceRPC`.
#[test]
fn a_facehugger_winds_up_and_leaps_at_the_face() {
    let mut app = den(0);
    let mook = place(&mut app, HUGGER, 86.0);
    wait_until(&mut app, "it winds up", |app| {
        app.world().get::<Leap>(mook).is_some()
    });
    let start = feet(&app, mook);
    run_for(&mut app, 0.6, idle());
    assert_eq!(cell(&app, mook), (14, 2));
    let moved = feet(&app, mook).distance(start);
    assert!(moved < 4.0, "{moved}");
    wait_until(&mut app, "it leaps", |app| {
        app.world().get::<Mook>(mook).unwrap().vel.y > 100.0
    });
    assert_eq!(app.world().get::<Mook>(mook).unwrap().vel.x, -320.0);
    let flight = wait_until(&mut app, "it takes hold", |app| hugged(app));
    assert!(flight < 20, "{flight}");
    assert!(
        app.world().get::<Mook>(mook).is_none(),
        "no longer a target"
    );
    assert!(!life(&mut app).dead);
}

/// `AlienFaceHugger.RunFiring` with `firingPlayerNum`.
#[test]
fn a_blind_facehugger_does_not_take_the_hero() {
    let mut app = den(0);
    let mook = place(&mut app, HUGGER, 16.0);
    app.world_mut().get_mut::<MookExtra>(mook).unwrap().blind = 9.0;
    run_for(&mut app, 2.0, idle());
    assert!(!hugged(&app));
}

/// `FacehuggerAI`: one leap in 1.5 s, and it waits until then.
#[test]
fn a_facehugger_that_misses_waits() {
    let mut app = den(0);
    place_hero(&mut app, HERO + Vec2::X * 112.0);
    let mook = place(&mut app, HUGGER, 180.0);
    let hero = hero(&mut app);
    app.world_mut().get_mut::<PlayerLife>(hero).unwrap().invuln = 60.0;
    let leaps = |app: &mut App| app.world().get::<Leap>(mook).is_some();
    wait_until(&mut app, "it winds up", leaps);
    let mut frames = wait_until(&mut app, "it leaps", |app| {
        !app.world().get::<Mook>(mook).unwrap().grounded
    });
    frames += wait_until(&mut app, "it lands", |app| {
        app.world().get::<Mook>(mook).unwrap().grounded
    });
    assert!(!hugged(&app), "he is invulnerable");
    let landed = feet(&app, mook);
    step_app(&mut app, idle());
    assert!(!leaps(&mut app));
    frames += 1 + wait_until(&mut app, "it winds up again", leaps);
    assert!((89..=96).contains(&frames), "{frames}");
    assert!(feet(&app, mook).distance(landed) < 4.0);
}

/// `inseminationCounter`, `inseminatedCounter`, and `BurstChest`.
#[test]
fn a_hugged_hero_dies_and_a_xenomorph_comes_out_of_his_chest() {
    let mut app = den(0);
    let mook = hug(&mut app);
    let hero = hero(&mut app);
    // He can still run, and it stays on his face.
    let mut dash = hold(false, false, false, true);
    dash.dash_held = true;
    run_for(&mut app, 0.5, dash);
    let world = app.world();
    let hero_tf = world.get::<Transform>(hero).unwrap().translation;
    let mook_tf = world.get::<Transform>(mook).unwrap().translation;
    assert_eq!(mook_tf.truncate(), hero_tf.truncate());
    assert!(mook_tf.z > hero_tf.z);
    let vel = world.get::<Player>(hero).unwrap().vel.x;
    let speed = bro_defs::BROS[0].speed;
    assert!(vel > 0.0 && vel <= speed, "{vel}: no dash");
    assert!(!life(&mut app).dead);

    let dies = wait_until(&mut app, "he dies", |app| life(app).dead);
    let time = 0.5 + dies as f32 / 60.0;
    assert!((1.9..=2.05).contains(&time), "{time}");
    run_for(&mut app, 0.05, idle());
    assert_eq!(lives(&app), 2);
    assert_eq!(cell(&app, mook), (28, 1));
    // `DisConnectFaceHugger` 2.33 s after the start.
    let falls = wait_until(&mut app, "it falls off", |app| count::<OnFace>(app) == 0);
    assert!((14..=20).contains(&falls), "{falls}");
    assert_eq!(count::<MookCorpse>(&mut app), 1, "the hugger dies too");
    run_for(&mut app, 1.3 - falls as f32 / 60.0, idle());
    assert_eq!(cell(&app, hero).1, 7, "something moves in his chest");
    let born = |app: &mut App| {
        let world = app.world_mut();
        let mut mooks = world.query::<(&Mook, &MookExtra)>();
        let kinds = mooks.iter(world).map(|(_, ex)| ex.kind);
        kinds.collect::<Vec<_>>() == [MookKind::AlienXenomorph]
    };
    let birth = wait_until(&mut app, "it comes out", born);
    let time = 1.35 + birth as f32 / 60.0;
    assert!((1.45..=1.6).contains(&time), "{time}");
    let shown = *app.world().get::<Visibility>(hero).unwrap();
    assert_eq!(shown, Visibility::Hidden, "nothing is left of him");

    wait_until(&mut app, "the next bro", |app| !life(app).dead);
    assert_eq!(lives(&app), 2);
    assert!(!hugged(&app));
}

/// `AnimateGesture` and `DisConnectFaceHugger`.
#[test]
fn a_flex_throws_the_facehugger_off() {
    let mut app = den(0);
    let mook = hug(&mut app);
    let hero = hero(&mut app);
    step_app(&mut app, flex());
    run_for(&mut app, 0.2, idle());
    assert_eq!(cell(&app, hero).1, 11);
    let thrown = wait_until(&mut app, "it lets go", |app| !hugged(app));
    let time = 0.22 + thrown as f32 / 60.0;
    // Seven frames of 0.0667 s, and one of 0.24 s.
    assert!((0.66..=0.78).contains(&time), "{time}");
    step_app(&mut app, idle());
    assert!(app.world().get_entity(mook).is_err());
    assert_eq!(count::<MookCorpse>(&mut app), 1);
    run_for(&mut app, 3.5, idle());
    assert!(!life(&mut app).dead);
    assert_eq!(lives(&app), 3);
}

/// The seven guests from `The Expendabros` have no pictures of it.
#[test]
fn a_bro_without_the_pictures_stays_visible() {
    let mut app = den(41);
    hug(&mut app);
    let hero = hero(&mut app);
    step_app(&mut app, flex());
    run_for(&mut app, 0.2, idle());
    assert!(cell(&app, hero).1 < 8, "{:?}", cell(&app, hero));
    wait_until(&mut app, "it lets go", |app| !hugged(app));
}

/// `SetGestureAnimation(None)`: he walks out of the pose.
#[test]
fn a_flex_ends_when_the_hero_moves() {
    let mut app = den(0);
    let hero = hero(&mut app);
    step_app(&mut app, flex());
    run_for(&mut app, 1.0, idle());
    assert_eq!(cell(&app, hero).1, 11);
    run_for(&mut app, 2.0, idle());
    assert_eq!(cell(&app, hero), (23, 11), "he holds the last frame");
    step_app(&mut app, hold(false, false, false, true));
    run_for(&mut app, 0.3, idle());
    assert_eq!(cell(&app, hero), (0, 0));
}

/// `TestVanDammeAnim.Damage` with an `inseminatorUnit`.
#[test]
fn the_facehugger_takes_a_blow_for_the_hero() {
    let mut app = den(0);
    hug(&mut app);
    let hero = hero(&mut app);
    let mut state = app.world_mut().get_mut::<PlayerLife>(hero).unwrap();
    state.dead = true;
    state.timer = 1.8;
    run_for(&mut app, 0.05, idle());
    assert!(!life(&mut app).dead);
    assert!(life(&mut app).invuln > 0.2);
    assert!(!hugged(&app));
    assert_eq!(count::<MookCorpse>(&mut app), 1);
    assert_eq!(lives(&app), 3);
}

/// `AlienFaceHugger.Damage`, and `canUnFreeze`.
#[test]
fn a_blow_stops_the_leap() {
    let mut app = den(0);
    let mook = place(&mut app, HUGGER, 60.0);
    wait_until(&mut app, "it winds up", |app| {
        app.world().get::<Leap>(mook).is_some()
    });
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 1.0;
    run_for(&mut app, 0.9, idle());
    assert!(app.world().get::<Leap>(mook).is_none());
    let mook = app.world().get::<Mook>(mook).unwrap();
    assert!(mook.grounded && !hugged(&app));
}

/// `CanInseminate` of `Blade`, `Broheart`, `Xebro` and `BrocSnipes`.
#[test]
fn a_sword_in_front_keeps_the_facehugger_off() {
    for (id, held) in [(0, true), (6, false)] {
        let mut app = den(id);
        let mook = place(&mut app, HUGGER, 60.0);
        app.world_mut().get_mut::<MookExtra>(mook).unwrap().hp = 1000;
        let mut fire = idle();
        fire.fire_held = true;
        wait_until(&mut app, "it leaps", |app| {
            let mook = app.world().get::<Mook>(mook).unwrap();
            mook.vel.y > 100.0
        });
        let mut found = false;
        for _ in 0..30 {
            step_app(&mut app, fire);
            found |= hugged(&app);
        }
        assert_eq!(found, held, "bro {id}");
    }
}

/// `InitialSetup`, `IsAboveAnEnemy` and `GetInputDropDownHoldFire`.
#[test]
fn a_facehugger_under_the_ceiling_drops_on_the_hero() {
    let ceiling = 6.0 * TILE - 8.0;
    for (dx, held) in [(0.0, true), (60.0, false)] {
        let mut app = den(0);
        let at = HERO + Vec2::new(dx, ceiling - 16.0 - HERO.y);
        let mook = place_at(&mut app, HUGGER, at);
        let world = app.world_mut();
        world.resource_scope(|world, grid: Mut<TerrainGrid>| {
            cling(&mut world.commands(), &grid, mook, at);
        });
        world.flush();
        assert!(app.world().get::<Dangling>(mook).is_some());
        run_for(&mut app, 0.05, idle());
        if held {
            wait_until(&mut app, "it falls on him", |app| hugged(app));
        } else {
            run_for(&mut app, 1.0, idle());
            assert_eq!(feet(&app, mook).y, ceiling - 12.0);
            assert!(app.world().get::<Dangling>(mook).is_some());
        }
    }
}

/// `Map.InseminateUnits` of a hugger that runs into the hero.
#[test]
fn a_facehugger_takes_hold_at_a_touch() {
    let mut app = den(0);
    place(&mut app, HUGGER, 10.0);
    let time = wait_until(&mut app, "it takes hold", |app| hugged(app));
    assert!(time < 40, "{time}");
}
