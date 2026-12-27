//! The tanks of the mooks (`Tank`, `TankWeapon`): what carries the hero on them,
//! their wrecks, and their looks.

use super::hero_truck::{fill, is_alive, soldier};
use super::trucks::{FLOOR, empty_road};
use super::*;
use crate::boss_strikes::Bulk;
use crate::doodads::DoodadSprites;
use crate::enemies::{EnemyRocket, MookTank, TankKind, update_tanks_and_ziplines};
use crate::tanks::{TankTurret, dress_tanks, spawn_tank, wreck_tanks};
use crate::terrain::OneWayPlatforms;
use crate::vehicles::ride_roofs;

/// The middle of a road of 60 cells.
const TANK: f32 = 640.0;

/// A road with a tank and the hero in the air at `hero` from it.
fn road(kind: TankKind, hero: Vec2) -> (App, Entity) {
    let mut app = empty_road(TANK + hero.x, TANK);
    app.init_resource::<OneWayPlatforms>();
    app.add_systems(
        Update,
        (
            update_tanks_and_ziplines,
            wreck_tanks,
            dress_tanks,
            ride_roofs,
        )
            .chain()
            .before(update_bullets),
    );
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    heroes.single_mut(world).unwrap().translation.y = FLOOR + hero.y + SPRITE_OFFSET_Y;
    let sprites = DoodadSprites::default();
    let feet = Vec2::new(TANK, FLOOR);
    let tank = spawn_tank(&mut world.commands(), &sprites, kind, (40, 1), feet, 0.0);
    world.flush();
    app.world_mut()
        .get_mut::<MookTank>(tank)
        .unwrap()
        .fire_timer = 9.0;
    (app, tank)
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// The feet of the hero from the ground below the middle of the tank, if he
/// stands.
fn hero(app: &mut App) -> Option<Vec2> {
    let (feet, is_grounded, _) = player_state(app);
    is_grounded.then(|| feet - Vec2::new(TANK, FLOOR))
}

fn tank_at(app: &App, tank: Entity) -> Vec2 {
    let at = app.world().get::<Transform>(tank).unwrap().translation;
    at.truncate() - Vec2::new(TANK, FLOOR + 21.0)
}

fn wreck(app: &mut App, tank: Entity) {
    app.world_mut().get_mut::<MookTank>(tank).unwrap().hp = 0;
}

fn turret(app: &mut App) -> Sprite {
    let world = app.world_mut();
    let mut turrets = world.query_filtered::<&Sprite, With<TankTurret>>();
    turrets.single(world).unwrap().clone()
}

/// The hull is 58 px wide and the turret stands to one side of its middle. The
/// tank faces the hero, and its turret turns with it.
#[test]
fn the_hull_and_the_turret_of_a_tank_carry_the_hero() {
    use TankKind::{MookLauncher, Rocket};
    for (kind, x, height) in [
        (Rocket, 0.0, 54.0),
        (Rocket, -20.0, 54.0),
        (Rocket, 20.0, 54.0),
        (Rocket, -27.0, 24.0),
        (Rocket, 27.0, 24.0),
        (Rocket, -40.0, 0.0),
        (MookLauncher, 0.0, 55.25),
        (MookLauncher, -20.0, 24.0),
        (MookLauncher, 20.0, 24.0),
        (MookLauncher, 40.0, 0.0),
    ] {
        let (mut app, _) = road(kind, Vec2::new(x, 62.0));
        wait(&mut app, 0.6);
        let at = hero(&mut app);
        assert_eq!(at, Some(Vec2::new(x, height)), "{kind:?} at {x}");
    }
}

/// `GetGroundLayer`: Down leads through both of them.
#[test]
fn the_hero_drops_through_a_tank() {
    let (mut app, _) = road(TankKind::Rocket, Vec2::new(0.0, 62.0));
    wait(&mut app, 0.6);
    assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 54.0)));
    run_for(&mut app, 0.7, super::hold(false, true, false, false));
    assert_eq!(hero(&mut app), Some(Vec2::ZERO));
}

/// `ShiftUnitWithParent` looks at the place of the turret, which stays the same
/// when the tank turns.
#[test]
fn a_turn_of_the_tank_does_not_shift_the_hero() {
    let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(0.0, 62.0));
    wait(&mut app, 0.6);
    for facing in [1.0, -1.0] {
        app.world_mut().get_mut::<MookTank>(tank).unwrap().facing = facing;
        wait(&mut app, 0.1);
        assert_eq!(turret(&mut app).flip_x, facing > 0.0);
        assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 55.25)));
    }
}

#[test]
fn the_hero_goes_down_with_a_tank() {
    let (mut app, tank) = road(TankKind::Rocket, Vec2::new(0.0, 142.0));
    fill(&mut app, 0..60, 0..6, 1);
    let mut tf = app.world_mut().get_mut::<Transform>(tank).unwrap();
    tf.translation.y += 80.0;
    wait(&mut app, 0.6);
    assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 134.0)));
    fill(&mut app, 36..45, 3..6, 0);
    for _ in 0..40 {
        wait(&mut app, 1.0 / 60.0);
        let above = tank_at(&app, tank).y + 54.0;
        let at = hero(&mut app).expect("he stands");
        assert!((at.y - above).abs() < 0.1, "{at}, the turret at {above}");
    }
    assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 86.0)));
}

/// `Tank.Death` and `TankWeapon.DeathAtDelay`: the hull and then the turret blow
/// up. They hurt only the enemies, and the wreck still carries the hero.
#[test]
fn a_wreck_stays_where_it_is_and_carries_the_hero() {
    let (mut app, tank) = road(TankKind::Rocket, Vec2::new(0.0, 62.0));
    wait(&mut app, 0.6);
    let near = soldier(&mut app, Vec2::new(TANK - 40.0, FLOOR));
    let far = soldier(&mut app, Vec2::new(TANK - 70.0, FLOOR));
    let ground = app.world().resource::<TerrainGrid>().cells.clone();
    wreck(&mut app, tank);
    wait(&mut app, 0.1);
    assert!(app.world().get::<MookTank>(tank).unwrap().dead);
    assert!(!is_alive(&app, near));
    assert!(is_alive(&app, far));
    assert_eq!(turret(&mut app).rect.unwrap().min.x, 0.0);
    let hull = app.world().get::<Sprite>(tank).unwrap().rect.unwrap();
    assert_eq!(hull.min.x, 8.0 * 64.0);
    for _ in 0..8 {
        wait(&mut app, 0.1);
        assert_eq!(tank_at(&app, tank), Vec2::ZERO);
        assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 54.0)));
    }
    assert_eq!(turret(&mut app).rect.unwrap().min.x, 5.0 * 64.0);
    assert_eq!(app.world().resource::<TerrainGrid>().cells, ground);
}

/// `Tank.RunAnimations`: also in the air.
#[test]
fn a_rolling_tank_stops_when_it_dies() {
    let (mut app, tank) = road(TankKind::Rocket, Vec2::new(-200.0, 0.0));
    wait(&mut app, 0.3);
    let rolled = tank_at(&app, tank);
    assert!(rolled.x < -15.0, "{rolled}");
    fill(&mut app, 36..45, 0..1, 0);
    wreck(&mut app, tank);
    wait(&mut app, 0.05);
    let stopped = tank_at(&app, tank);
    wait(&mut app, 0.1);
    let fallen = tank_at(&app, tank);
    assert_eq!(fallen.x, stopped.x);
    assert!(fallen.y < stopped.y);
}

/// A shot at the turret hurts the tank, too.
#[test]
fn a_tank_is_hit_from_its_tracks_to_the_top_of_its_turret() {
    let (app, tank) = road(TankKind::Rocket, Vec2::new(-200.0, 0.0));
    let tf = app.world().get::<Transform>(tank).unwrap();
    let tank = app.world().get::<MookTank>(tank).unwrap();
    for (y, is_hit) in [(-1.0, false), (1.0, true), (53.0, true), (55.0, false)] {
        let at = Vec2::new(TANK, FLOOR + y);
        assert_eq!(tank.is_hit(tf, at), is_hit, "{y}");
    }
}

/// The turret is 31 px above the ground and reaches 32 px to the sides and 16 px
/// up.
#[test]
fn the_turret_blows_up_after_the_hull() {
    let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(-200.0, 0.0));
    wreck(&mut app, tank);
    wait(&mut app, 0.3);
    let above = soldier(&mut app, Vec2::new(TANK, FLOOR + 40.0));
    let beside = soldier(&mut app, Vec2::new(TANK - 45.0, FLOOR + 40.0));
    wait(&mut app, 0.25);
    assert!(is_alive(&app, above));
    wait(&mut app, 0.1);
    assert!(!is_alive(&app, above));
    assert!(is_alive(&app, beside));
}

/// `TankrocketBattery.rocketHoles`.
#[test]
fn each_rocket_leaves_its_own_hole() {
    for side in [-1.0, 1.0] {
        let (mut app, tank) = road(TankKind::Rocket, Vec2::new(side * 100.0, 0.0));
        wait(&mut app, 0.1);
        app.world_mut()
            .get_mut::<MookTank>(tank)
            .unwrap()
            .fire_timer = 0.0;
        let mut found = vec![];
        for step in 0..90 {
            wait(&mut app, 1.0 / 60.0);
            let world = app.world_mut();
            let mut rockets = world.query_filtered::<(Entity, &Transform), With<EnemyRocket>>();
            let new: Vec<_> = rockets
                .iter(world)
                .map(|(rocket, tf)| (rocket, tf.translation.truncate()))
                .collect();
            for (rocket, at) in new {
                found.push((step, at - Vec2::new(TANK, FLOOR)));
                world.despawn(rocket);
            }
        }
        let holes: Vec<_> = found.iter().map(|(_, at)| (at.x * side, at.y)).collect();
        assert_eq!(
            holes,
            [(19.0, 45.0), (10.0, 45.0), (19.0, 34.0), (10.0, 34.0)]
        );
        assert!((found[1].0 - found[0].0 - 24_i32).abs() <= 1, "0.4 s apart");
    }
}
