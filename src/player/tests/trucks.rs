//! Trucks with troopers (`MookTruck`, `MookTruckPolyAI`) and the alerted
//! bombers of the `SpawnMooks` events.

use super::blast_throws::wrecks;
use super::hero_truck::{fill, is_alive, soldier};
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, ThrownMook, spawn_mook_entity, update_mooks,
};
use crate::enemies::update_vehicles_and_bosses;
use crate::parallax::ParallaxCamera;
use crate::terrain::OneWayPlatforms;
use crate::vehicles::ride_roofs;
use crate::vehicles::trucks::{MookTruck, drive_trucks, spawn_truck};

pub(super) const FLOOR: f32 = 8.0;
/// The middle of a road of 60 cells.
const TRUCK: f32 = 640.0;

/// A road with the hero at `hero` and a camera at `camera`.
pub(super) fn empty_road(hero: f32, camera: f32) -> App {
    let mut app = bro_app(0);
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.width = 60;
        let height = grid.height;
        grid.cells = vec![vec![0; 60]; height];
        grid.back = vec![vec![0; 60]; height];
        grid.cells[0].fill(2);
    }
    let health = TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(health);
    app.init_resource::<DoodadSprites>();
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    heroes.single_mut(world).unwrap().translation.x = hero;
    world.spawn((ParallaxCamera, Transform::from_xyz(camera, 100.0, 0.0)));
    app
}

/// The same with a truck at [`TRUCK`].
fn road(hero: f32, camera: f32) -> (App, Entity) {
    let mut app = empty_road(hero, camera);
    app.init_resource::<OneWayPlatforms>();
    app.add_systems(
        Update,
        (update_vehicles_and_bosses, drive_trucks, ride_roofs)
            .chain()
            .before(update_bullets),
    );
    let world = app.world_mut();
    let truck = spawn_truck(
        &mut world.commands(),
        &DoodadSprites::default(),
        Vec2::new(TRUCK, FLOOR),
        0.0,
    );
    world.flush();
    (app, truck)
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn feet(app: &App, truck: Entity) -> Vec2 {
    MookTruck::feet(app.world().get::<Transform>(truck).unwrap())
}

fn troopers(app: &mut App) -> Vec<(Vec2, bool)> {
    let world = app.world_mut();
    let mut troopers = world.query_filtered::<(&Mook, &MookExtra), With<ThrownMook>>();
    troopers
        .iter(world)
        .map(|(mook, ex)| (mook.vel, ex.mind.is_busy()))
        .collect()
}

#[test]
fn a_truck_drives_240_px_and_throws_out_seven_troopers() {
    let (mut app, truck) = road(48.0, 560.0);
    wait(&mut app, 0.35);
    assert_eq!(feet(&app, truck).x, TRUCK, "it looks around first");
    wait(&mut app, 1.05);
    let x = feet(&app, truck).x;
    assert!((x - (TRUCK - 80.0)).abs() < 3.0, "80 px/s: {x}");
    wait(&mut app, 2.2);
    let x = feet(&app, truck).x;
    assert!((x - (TRUCK - 240.0)).abs() < 5.0, "{x}");
    wait(&mut app, 0.4);
    let first = troopers(&mut app);
    assert_eq!(first.len(), 1, "one per 0.6 s");
    assert_eq!(first[0].0, Vec2::new(70.0, 150.0));
    assert!(!first[0].1, "nobody has alerted him");
    wait(&mut app, 7.0);
    assert_eq!(troopers(&mut app).len(), 7);
    assert_eq!(feet(&app, truck).x, x, "it stays there");
}

#[test]
fn a_truck_stops_before_the_hero_and_alerts_its_troopers() {
    let (mut app, truck) = road(420.0, 560.0);
    wait(&mut app, 3.0);
    let x = feet(&app, truck).x;
    assert!((x - 540.0).abs() < 3.0, "120 px before the hero: {x}");
    let out = troopers(&mut app);
    assert!(!out.is_empty());
    assert!(out[0].1, "he knows where the hero is");
}

/// `IsPlayerNearby` looks 20 px up and only ahead.
#[test]
fn a_truck_overlooks_a_hero_above_it_or_behind_it() {
    for (x, y) in [(520.0, 40.0), (700.0, 0.0)] {
        let (mut app, truck) = road(x, 560.0);
        // The hero hangs in the air.
        let hold = move |mut heroes: Query<&mut Transform, With<Player>>| {
            heroes.single_mut().unwrap().translation = Vec3::new(x, FLOOR + 15.0 + y, 0.0);
        };
        let turn = hold.after(update_player).before(update_vehicles_and_bosses);
        app.add_systems(Update, turn);
        wait(&mut app, 3.6);
        let at = feet(&app, truck).x;
        assert!((at - 400.0).abs() < 5.0, "hero at {x}, {y}: {at}");
    }
}

/// `CheckNearbyBlocks`: it keeps two columns away from the end of the road.
#[test]
fn a_truck_stops_before_a_pit_a_wall_and_a_low_ceiling() {
    // The column 30, 10 columns before the truck.
    for (rows, cell, stop) in [(0..1, 0, 32.0), (1..3, 2, 32.5), (3..4, 2, 33.0)] {
        let (mut app, truck) = road(48.0, 560.0);
        for row in rows.clone() {
            app.world_mut().resource_mut::<TerrainGrid>().cells[row][30] = cell;
        }
        wait(&mut app, 2.6);
        let x = feet(&app, truck).x / 16.0;
        assert!((x - stop).abs() < 0.3, "{rows:?}: column {x}, not {stop}");
        // It gives up after 2 s before a wall.
        wait(&mut app, 2.6);
        assert!(!troopers(&mut app).is_empty(), "{rows:?}");
    }
}

/// `Tank.ConstrainToBlocks`.
#[test]
fn a_truck_crushes_a_wall_of_one_block() {
    let (mut app, truck) = road(48.0, 560.0);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][30] = 1;
    wait(&mut app, 2.6);
    let x = feet(&app, truck).x / 16.0;
    assert!((x - 32.2).abs() < 0.1, "column {x}");
    assert!(!app.world().resource::<TerrainGrid>().is_solid(30, 1));
}

#[test]
fn a_truck_waits_until_it_is_near_the_picture() {
    // The picture ends 227 px from the camera.
    for (gap, drives) in [(100.0, true), (150.0, false)] {
        let (mut app, truck) = road(48.0, TRUCK - 227.0 - gap);
        wait(&mut app, 2.0);
        assert_eq!(feet(&app, truck).x < TRUCK, drives, "{gap} px off");
        assert_eq!(troopers(&mut app).len(), 0);
    }
}

/// `Tank.MakeEffectsDeath`, and `MookTruck.GiveHeroesDeathGrace` that gives none.
#[test]
fn a_dead_truck_blows_up_and_throws_out_nobody() {
    let (mut app, truck) = road(48.0, 560.0);
    app.world_mut().get_mut::<MookTruck>(truck).unwrap().hp = 0;
    let wreck = WreckBlast {
        pos: Vec2::new(TRUCK, FLOOR),
        damage: 12,
        units: UnitBlast::new(48.0, 32.0, 200.0, 120.0),
        gives_grace: false,
    };
    assert_eq!(wrecks(&mut app, 0.1), [wreck]);
    wait(&mut app, 6.0);
    assert_eq!(feet(&app, truck).x, TRUCK);
    assert_eq!(troopers(&mut app).len(), 0);
}

/// `SpawnMooksActionInfo.isAlert`: he charges from a place where he does not
/// see the hero, after his greeting (0.2 s and `sightDelay` of 0.55 s).
#[test]
fn an_alerted_bomber_charges() {
    for alerted in [true, false] {
        let (mut app, _) = road(100.0, 560.0);
        app.add_systems(Update, update_mooks.before(update_bullets));
        let world = app.world_mut();
        // Even one who patrols the road does not come in sight of the hero.
        let at = Vec2::new(450.0, FLOOR);
        let sprites = DoodadSprites::default();
        let kind = MookKind::Suicide;
        let bomber = spawn_mook_entity(&mut world.commands(), &sprites, at, kind, false, alerted);
        world.flush();
        wait(&mut app, 1.3);
        let mind = &app.world().get::<MookExtra>(bomber).unwrap().mind;
        assert_eq!(mind.has_screamed(), alerted);
        let x = app.world().get::<Transform>(bomber).unwrap().translation.x;
        assert_eq!(x < 420.0, alerted, "{x}");
    }
}

/// `Map.PlaceDoodad`.
#[test]
fn the_vehicles_of_a_level_are_not_all_trucks() {
    use super::hanging::set_trap;
    for variation in [2, 4, 7, 9] {
        let mut app = empty_road(48.0, 560.0);
        let vehicle = crate::level::Doodad {
            x: 40,
            y: 5,
            dtype: 7,
            variation,
        };
        set_trap(&mut app, 0, vehicle);
        let world = app.world_mut();
        let trucks = world.query::<&MookTruck>().iter(world).count();
        let mut drills = world.query::<&crate::vehicles::drill_carrier::DrillCarrier>();
        let drills: Vec<_> = drills.iter(world).map(|drill| drill.feet).collect();
        let mut blimps = world.query::<&crate::vehicles::blimp::Blimp>();
        let blimps: Vec<_> = blimps.iter(world).map(|blimp| blimp.feet).collect();
        let mut bikes = world.query::<&crate::vehicles::motorbike::MotorBike>();
        let bikes: Vec<_> = bikes.iter(world).map(|bike| bike.feet).collect();
        let found = (trucks, drills, blimps, bikes);
        let at = |y: f32| vec![Vec2::new(640.0, y)];
        let expected = match variation {
            4 => (0, at(-64.0), vec![], vec![]),
            7 => (0, vec![], at(80.0), vec![]),
            9 => (0, vec![], vec![], at(FLOOR)),
            _ => (1, vec![], vec![], vec![]),
        };
        assert_eq!(found, expected, "variation {variation}");
    }
}

/// `BackCollider` is a platform, and `ShiftUnitWithParent` takes the hero along.
#[test]
fn the_hero_rides_on_the_roof_of_a_truck() {
    let (mut app, truck) = road(TRUCK, 560.0);
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    heroes.single_mut(world).unwrap().translation.y = FLOOR + 60.0 + SPRITE_OFFSET_Y;
    wait(&mut app, 0.38);
    let (at, is_grounded, _) = player_state(&mut app);
    assert!(is_grounded);
    assert_eq!(at, Vec2::new(TRUCK, FLOOR + 44.5));
    wait(&mut app, 1.0);
    let x = feet(&app, truck).x;
    assert!(x < TRUCK - 60.0, "{x}");
    let (at, is_grounded, _) = player_state(&mut app);
    assert!(is_grounded);
    assert!((at.x - x).abs() < 2.0, "{at}, the truck at {x}");
    // `GetGroundLayer`: one drops through it.
    run_for(&mut app, 0.5, super::hold(false, true, false, false));
    assert_eq!(player_state(&mut app).0.y, FLOOR);
}

/// A truck at 400 on six rows of earth, 3.6 s after the start.
fn truck_on_earth() -> (App, Entity) {
    let (mut app, truck) = road(48.0, 560.0);
    fill(&mut app, 0..60, 0..6, 1);
    let world = app.world_mut();
    let mut bodies = world.query_filtered::<&mut Transform, Or<(With<Player>, With<MookTruck>)>>();
    for mut tf in bodies.iter_mut(world) {
        tf.translation.y += 80.0;
    }
    wait(&mut app, 3.6);
    let at = feet(&app, truck);
    assert!((at - Vec2::new(400.0, 88.0)).length() < 5.0, "{at}");
    (app, truck)
}

fn hp(app: &App, truck: Entity) -> i32 {
    app.world().get::<MookTruck>(truck).unwrap().hp
}

/// `CheckCrushGroundWhenStanding`, `delayDestroyTime`, and `Land`.
#[test]
fn a_truck_breaks_the_ground_below_its_other_half() {
    let (mut app, truck) = truck_on_earth();
    fill(&mut app, 24..26, 4..6, 0);
    wait(&mut app, 0.35);
    assert_eq!(feet(&app, truck).y, 88.0, "not in its first 4 s");
    wait(&mut app, 0.3);
    assert_eq!(feet(&app, truck).y, 88.0, "it shakes");
    wait(&mut app, 2.0);
    assert_eq!(feet(&app, truck).y, 56.0);
    assert_eq!(hp(&app, truck), 15, "it comes down softly");
}

#[test]
fn a_deep_fall_wrecks_a_truck_and_crushes_who_is_below() {
    let (mut app, truck) = truck_on_earth();
    fill(&mut app, 24..28, 2..6, 0);
    let below = soldier(&mut app, Vec2::new(400.0, 24.0));
    wait(&mut app, 0.75);
    assert!(!is_alive(&app, below));
    assert_eq!(hp(&app, truck), 5);
    wait(&mut app, 0.5);
    assert!(app.world().get::<MookTruck>(truck).unwrap().dead);
}
