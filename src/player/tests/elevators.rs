//! `Elevator` of the City with its two buttons.

use super::beefy_satan::place_hero;
use super::level_end::{campaign, press};
use super::spikes::count_lives;
use super::villagers::wait;
use super::*;
use crate::bosses::{
    Elevator, InteractiveSprites, Wires, press_elevator_buttons, run_elevators,
    spawn_interactive_and_bosses,
};
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookKind, spawn_mook_corpse, update_mook_corpses, update_mooks,
};
use crate::level::LevelData;
use crate::parallax::ParallaxCamera;
use crate::scenes::{Acting, Order};
use crate::terrain::OneWayPlatforms;
use crate::vehicles::ride_roofs;

/// The one of "City Assault", its floor, and the floors of the house.
const CABIN: Vec2 = Vec2::new(48.0 * TILE, 12.0 * TILE);
const FLOOR: f32 = -7.5;
const STOREYS: f32 = 4.0 * TILE;
const UP: f32 = -16.5;
const DOWN: f32 = 16.5;

/// The hero in the cabin, this far from its middle.
fn cabin(x: f32) -> Option<App> {
    let mut app = campaign("level_city1", (20, 20))?;
    app.world_mut().resource_mut::<LevelData>().triggers.clear();
    app.init_resource::<OneWayPlatforms>();
    app.init_resource::<DoodadSprites>();
    app.add_systems(
        Update,
        (
            press_elevator_buttons.before(update_player),
            (update_mooks, run_elevators, ride_roofs, update_mook_corpses)
                .chain()
                .after(update_player),
        ),
    );
    let level = app.world().resource::<LevelData>().clone();
    let grid = app.world().resource::<TerrainGrid>().clone();
    let world = app.world_mut();
    let sprites = InteractiveSprites::default();
    spawn_interactive_and_bosses(&mut world.commands(), &sprites, &grid, &level);
    let camera = Transform::from_translation(CABIN.extend(0.0));
    world.spawn((ParallaxCamera, camera));
    world.flush();
    place_hero(&mut app, CABIN + Vec2::new(x, FLOOR));
    wait(&mut app, 0.2);
    Some(app)
}

fn height(app: &mut App) -> f32 {
    let world = app.world_mut();
    let mut cabins = world.query_filtered::<&Transform, With<Elevator>>();
    cabins.single(world).unwrap().translation.y - CABIN.y
}

fn hero(app: &mut App) -> Vec2 {
    player_state(app).0 - CABIN - Vec2::new(0.0, FLOOR)
}

#[test]
fn the_buttons_send_the_cabin_to_the_next_floor_and_back() {
    let Some(mut app) = cabin(UP) else {
        return;
    };
    assert_eq!((height(&mut app), hero(&mut app).y), (0.0, 0.0));
    press(&mut app);
    wait(&mut app, 0.3);
    // `speed` is 120 after 0.1 s.
    let on_way = height(&mut app);
    assert!((25.0..36.0).contains(&on_way), "{on_way}");
    assert!((hero(&mut app).y - on_way).abs() < 0.1);
    assert!(player_state(&mut app).1);
    // It does not listen on its way.
    press(&mut app);
    wait(&mut app, 0.6);
    assert_eq!((height(&mut app), hero(&mut app).y), (STOREYS, STOREYS));
    place_hero(&mut app, CABIN + Vec2::new(DOWN, STOREYS + FLOOR));
    press(&mut app);
    wait(&mut app, 0.9);
    assert_eq!((height(&mut app), hero(&mut app).y), (0.0, 0.0));
}

/// It stands on the bottom of the shaft.
#[test]
fn down_does_nothing_at_the_bottom() {
    let Some(mut app) = cabin(DOWN) else {
        return;
    };
    press(&mut app);
    wait(&mut app, 0.5);
    assert_eq!(height(&mut app), 0.0);
}

/// The keys "up" and "down" mean nothing to it.
#[test]
fn it_waits_for_a_button() {
    let Some(mut app) = cabin(0.0) else {
        return;
    };
    run_for(&mut app, 0.5, hold(true, false, false, false));
    wait(&mut app, 0.6);
    assert_eq!((height(&mut app), hero(&mut app).y), (0.0, 0.0));
}

#[test]
fn the_ceiling_of_the_cabin_stops_a_jump() {
    let Some(mut app) = cabin(0.0) else {
        return;
    };
    let mut highest: f32 = 0.0;
    for i in 0..60 {
        let jump = PlayerInput {
            jump_just_pressed: i == 0,
            jump_held: true,
            ..default()
        };
        step_app(&mut app, jump);
        highest = highest.max(hero(&mut app).y);
    }
    // 42.5 px from the floor to the ceiling, and a body of 14 px.
    assert!((highest - 28.5).abs() < 0.6, "{highest}");
}

#[test]
fn enemies_ride_along() {
    let Some(mut app) = cabin(UP) else {
        return;
    };
    let mook = spawn_mook(&mut app, CABIN + Vec2::new(10.0, FLOOR), 1);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 600.0;
    press(&mut app);
    for time in [0.3, 0.6] {
        wait(&mut app, time);
        let cabin = height(&mut app);
        let (mook, tf) = {
            let mook = app.world().entity(mook);
            (
                mook.get::<Mook>().unwrap(),
                mook.get::<Transform>().unwrap(),
            )
        };
        let feet = tf.translation.y - SPRITE_OFFSET_Y - CABIN.y - FLOOR;
        assert!((feet - cabin).abs() < 0.1, "{feet} {cabin}");
        assert!(mook.grounded);
    }
}

/// `TestVanDammeAnim.RunDeadGravity`.
#[test]
fn the_dead_lie_on_the_floor_of_the_cabin() {
    let Some(mut app) = cabin(UP) else {
        return;
    };
    let world = app.world_mut();
    let at = CABIN + Vec2::new(10.0, FLOOR + SPRITE_OFFSET_Y);
    let kind = MookKind::Regular;
    let sprites = DoodadSprites::default();
    let commands = &mut world.commands();
    spawn_mook_corpse(commands, Some(&sprites), at, Vec2::ZERO, 1.0, kind, Some(0));
    world.flush();
    press(&mut app);
    count_lives(&mut app);
    app.add_systems(Update, update_player_life.after(ride_roofs));
    let mut lives = app.world_mut().query::<&mut PlayerLife>();
    let mut life = lives.single_mut(app.world_mut()).unwrap();
    (life.dead, life.timer) = (true, 5.0);
    for time in [0.3, 0.6] {
        wait(&mut app, time);
        let cabin = height(&mut app);
        assert!(cabin > 20.0);
        let body = hero(&mut app).y;
        assert!((body - cabin).abs() < 0.1, "{body} {cabin}");
        let world = app.world_mut();
        let mut corpses = world.query::<(&MookCorpse, &Transform)>();
        let (corpse, tf) = corpses.single(world).unwrap();
        let feet = corpse.feet(tf).y - CABIN.y - FLOOR;
        assert!((feet - cabin).abs() < 0.1, "{feet} {cabin}");
    }
}

/// Under the floor is a gap of 16 px.
#[test]
fn an_enemy_walks_over_the_floor_of_the_cabin() {
    let Some(mut app) = cabin(0.0) else {
        return;
    };
    let mook = spawn_mook(&mut app, CABIN + Vec2::new(-14.0, FLOOR), 1);
    let orders = Acting::new(vec![Order::Move((49, 12)), Order::Wait(9.0)]);
    app.world_mut().entity_mut(mook).insert(orders);
    wait(&mut app, 1.0);
    let x = app.world().get::<Transform>(mook).unwrap().translation.x - CABIN.x;
    assert!((8.0..16.0).contains(&x), "{x}");
}

#[test]
fn the_wires_reach_the_ceiling_of_the_shaft() {
    let Some(mut app) = cabin(UP) else {
        return;
    };
    let top = |app: &mut App| {
        let cabin = height(app);
        let world = app.world_mut();
        let mut wires = world.query_filtered::<(&Sprite, &Transform), With<Wires>>();
        let (sprite, tf) = wires.single(world).unwrap();
        cabin + tf.translation.y + sprite.custom_size.unwrap().y * 0.5
    };
    let shaft = top(&mut app);
    press(&mut app);
    wait(&mut app, 0.4);
    assert!((top(&mut app) - shaft).abs() < 0.1);
    // `ElevatorWires` begins 51.5 px over the middle of the cabin.
    assert!(shaft > 51.5 + STOREYS, "{shaft}");
}
