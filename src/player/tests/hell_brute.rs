//! The brute of Hell (`MookHellBigGuy`, `BigGuyAI`) and his wall of flame.

use super::hanging::{furnish, hall};
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, spawn_mook_with_vel, update_enemy_bullets,
    update_mook_corpses, update_mooks,
};
use crate::hell_brute::raise_flames;
use crate::level::Doodad;
use crate::player::bros::flame_wall::{FlameWallExplosion, WallDir};
use crate::player::bros::spawn_strike;

const HELL: u8 = 4;
const FLOOR: f32 = 8.0;

fn cave() -> App {
    let mut app = hall(0, None);
    let raise_flames = raise_flames.after(update_mooks).before(update_mook_corpses);
    app.add_systems(Update, (raise_flames, update_enemy_bullets));
    app
}

/// An enemy `dx` px from the hero, who looks at him.
fn enemy(app: &mut App, kind: MookKind, dx: f32) -> Entity {
    let sprites = DoodadSprites::default();
    let feet = Vec2::new(player_state(app).0.x + dx, FLOOR);
    let world = app.world_mut();
    let commands = &mut world.commands();
    let mook = spawn_mook_with_vel(commands, &sprites, feet, Vec2::ZERO, kind, false, false);
    world.flush();
    world.get_mut::<Mook>(mook).unwrap().facing = -dx.signum();
    mook
}

fn walls(app: &mut App) -> Vec<(Entity, Vec2, WallDir)> {
    let world = app.world_mut();
    let mut walls = world.query::<(Entity, &FlameWallExplosion)>();
    let walls = walls.iter(world);
    walls.map(|(e, wall)| (e, wall.origin, wall.dir)).collect()
}

/// Seconds up to the first wall that is not in `old`.
fn new_wall(app: &mut App, old: &[Entity], seconds: f32) -> Option<(f32, Entity, Vec2, WallDir)> {
    (1..=(seconds * 60.0) as u32).find_map(|frame| {
        step_app(app, PlayerInput::default());
        let (wall, origin, dir) = walls(app).into_iter().find(|w| !old.contains(&w.0))?;
        Some((frame as f32 / 60.0, wall, origin, dir))
    })
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

/// Lets the hero survive the flames.
fn protect_hero(app: &mut App) {
    let world = app.world_mut();
    let mut life = world.query::<&mut PlayerLife>();
    life.single_mut(world).unwrap().invuln = f32::INFINITY;
}

fn strike(app: &mut App, damage: i32) {
    let (at, half) = (Vec2::new(160.0, 16.0), Vec2::new(160.0, 16.0));
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, half, damage, 9, Vec2::ZERO);
}

#[test]
fn hell_places_brutes() {
    let mut app = cave();
    let doodad = Doodad {
        x: 12,
        y: 1,
        dtype: 74,
        variation: 6,
    };
    furnish(&mut app, HELL, doodad);
    let world = app.world_mut();
    let mut mooks = world.query::<(&MookExtra, &Transform)>();
    let (ex, tf) = mooks.single(world).unwrap();
    assert_eq!((ex.kind, ex.hp), (MookKind::HellBigGuy, 40));
    assert_eq!(tf.translation.truncate(), Vec2::new(192.0, 8.0 + 15.0));
}

/// `PolymorphicAI.FullyAlert`: 0.2 s, a greeting, and 0.4 s. `BigGuyAI`: 0.3 s
/// of fire, 0.4 s, and 1 s.
#[test]
fn a_brute_sends_a_wall_of_flame_every_1_7_s() {
    let mut app = cave();
    protect_hero(&mut app);
    let brute = enemy(&mut app, MookKind::HellBigGuy, 200.0);
    let (time, first, origin, dir) = new_wall(&mut app, &[], 3.0).unwrap();
    assert!((0.55..0.75).contains(&time), "{time}");
    let feet = app.world().get::<Transform>(brute).unwrap().translation.x;
    assert_eq!((origin, dir), (Vec2::new(feet - 5.0, 17.0), WallDir::Left));
    assert!(app.world().get::<Mook>(brute).unwrap().gun_frame >= 5);
    let (pause, ..) = new_wall(&mut app, &[first], 3.0).unwrap();
    assert!((1.65..1.8).contains(&pause), "{pause}");
    let tf = app.world().get::<Transform>(brute).unwrap();
    assert_eq!(tf.translation.x, feet);
}

/// `BigGuyAI.sightRangeX` and `HeroController.CanSeePlayer`.
#[test]
fn a_brute_does_not_see_behind_himself() {
    let mut app = cave();
    let brute = enemy(&mut app, MookKind::HellBigGuy, 100.0);
    app.world_mut().get_mut::<Mook>(brute).unwrap().stun = 0.5;
    app.world_mut().get_mut::<Mook>(brute).unwrap().facing = 1.0;
    assert!(new_wall(&mut app, &[], 0.9).is_none());
}

/// The wall runs 14 columns, one in 0.14 s, and is 2 rows high.
#[test]
fn the_flames_kill_the_hero_and_other_enemies_but_not_the_brute() {
    let mut app = cave();
    let brute = enemy(&mut app, MookKind::HellBigGuy, 150.0);
    let mook = enemy(&mut app, MookKind::Regular, 80.0);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
    new_wall(&mut app, &[], 3.0).unwrap();
    run_for(&mut app, 0.2, PlayerInput::default());
    let burns = |app: &App| Some(app.world().get::<MookExtra>(mook)?.burning > 0.0);
    assert_eq!(burns(&app), Some(false));
    run_for(&mut app, 0.3, PlayerInput::default());
    assert_eq!(burns(&app), Some(true));
    run_for(&mut app, 0.4, PlayerInput::default());
    assert_eq!(burns(&app), None);
    assert!(!is_dead(&mut app));
    run_for(&mut app, 0.3, PlayerInput::default());
    assert!(is_dead(&mut app));
    assert_eq!(app.world().get::<MookExtra>(brute).unwrap().hp, 40);
}

/// `Map.HitUnits` adds the half of him to its 12 px: he burns 17 px away from the middle
/// of the nearest flame, but not 20.
#[test]
fn the_flames_reach_the_side_of_the_hero() {
    for (x, gap) in [(47.0, 17.0), (44.0, 4.0)] {
        let mut app = cave();
        let world = app.world_mut();
        let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
        heroes.single_mut(world).unwrap().translation.x = x;
        enemy(&mut app, MookKind::HellBigGuy, 150.0);
        let mut nearest = f32::MAX;
        for _ in 0..300 {
            step_app(&mut app, PlayerInput::default());
            let blasts = app.world().resource::<Messages<EnemyExplosion>>();
            let gaps = blasts.iter_current_update_messages().map(|b| b.pos.x - x);
            nearest = gaps.fold(nearest, f32::min);
            if is_dead(&mut app) {
                break;
            }
        }
        assert_eq!((is_dead(&mut app), nearest), (true, gap));
    }
}

/// `MookHellBigGuy.Damage`.
#[test]
fn more_than_7_damage_stuns_a_brute() {
    for (damage, stuns) in [(7, false), (8, true)] {
        let mut app = cave();
        protect_hero(&mut app);
        let brute = enemy(&mut app, MookKind::HellBigGuy, 200.0);
        run_for(&mut app, 0.1, PlayerInput::default());
        strike(&mut app, damage);
        run_for(&mut app, 0.1, PlayerInput::default());
        let body = app.world().get::<MookExtra>(brute).unwrap();
        assert_eq!(body.hp, 40 - damage);
        assert_eq!(body.dazed > 0.0, stuns, "stars");
        let wall = new_wall(&mut app, &[], 2.8);
        assert_eq!(wall.is_none(), stuns, "{damage}");
    }
}

/// `canBeSetOnFire` is off: the fire frightens him and is over.
#[test]
fn a_brute_survives_the_fire() {
    let mut app = cave();
    let brute = enemy(&mut app, MookKind::HellBigGuy, 200.0);
    let mut ex = app.world_mut().get_mut::<MookExtra>(brute).unwrap();
    (ex.burning, ex.panic) = (0.5, 0.5);
    assert!(new_wall(&mut app, &[], 0.5).is_none());
    run_for(&mut app, 0.5, PlayerInput::default());
    assert!(app.world().get_entity(brute).is_ok());
}
