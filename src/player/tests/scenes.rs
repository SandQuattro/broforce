//! What the people of a level do when its events command them.

use super::level_end::campaign;
use super::villagers::{VILLAGER, count, feet, place, settle, wait};
use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::bosses::{InteractiveSprites, run_elevators, spawn_interactive_and_bosses};
use crate::doodads::{
    DoodadSprites, MookGun, PureEvil, spawn_doodads, update_enemy_bullets, update_mook_corpses,
    update_mooks, update_pure_evil,
};
use crate::level::{LevelData, TriggerActionDef, TriggerDef, TriggerKind};
use crate::parallax::ParallaxCamera;
use crate::pathing::Cell;
use crate::pathing::tests::spot;
use crate::scenes::{Call, Order};
use crate::triggers::{TriggerRuntime, update_triggers};
use crate::vehicles::ride_roofs;
use crate::vfx::AnimatedVfx;
use crate::villagers::{Villager, run_villagers, strike_villagers};

const SATAN: u16 = 4;
const MOOK: u16 = 5;
const TROOPER: i32 = 0;
const BIG_GUY: i32 = 3;

const SQUARE: [&str; 4] = [
    "...............................",
    "...............................",
    "..h.........v..................",
    "###############################",
];

/// The hero at `h`, one unit of the level at `v`, and an event for it.
fn scene(dtype: u16, variation: i32, action: impl Fn(Cell) -> TriggerActionDef) -> App {
    let mut app = settle(&SQUARE, 'v', dtype, variation);
    app.init_resource::<TriggerRuntime>();
    app.add_systems(Update, update_triggers.before(update_player));
    let action = action(spot(&SQUARE, 'v'));
    let mut level = app.world_mut().resource_mut::<LevelData>();
    level.triggers.push(TriggerDef {
        kind: TriggerKind::Time,
        bottom_left: (0, 0),
        upper_right: (0, 0),
        only_once: true,
        needs_brotality: false,
        start_enabled: true,
        actions: vec![action],
    });
    app
}

fn ordered(dtype: u16, variation: i32, orders: &[Order]) -> App {
    scene(dtype, variation, |cell| TriggerActionDef::Orders {
        delay: 0.0,
        cell,
        orders: orders.to_vec(),
    })
}

/// How often the sound is heard in this time.
fn listen(app: &mut App, seconds: f32, sound: Sfx) -> usize {
    let mut times = 0;
    for _ in 0..(seconds * 60.0).round() as usize {
        step_app(app, PlayerInput::default());
        let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
        times += sounds.drain().filter(|&s| s == sound).count();
    }
    times
}

#[test]
fn a_villager_screams_and_runs_where_the_scene_wants_him() {
    let mut app = ordered(VILLAGER, 2, &[Order::Panic(1.2), Order::Move((20, 1))]);
    assert_eq!(listen(&mut app, 0.9, Sfx::VillagerPanic), 1);
    // `RunBlindStars`: after 0.1 s and then every 0.5 s.
    assert_eq!(count::<AnimatedVfx>(&mut app), 2);
    let on_way = feet(&mut app)[0];
    assert!(on_way.x > place((15, 1)).x, "{on_way}");
    wait(&mut app, 0.8);
    let there = feet(&mut app)[0];
    assert!((there.x - 20.0 * TILE).abs() < 8.0, "{there}");
}

#[test]
fn an_actor_does_not_wait_for_the_camera() {
    for (orders, moves) in [(vec![Order::Move((20, 1))], true), (vec![], false)] {
        let mut app = ordered(VILLAGER, 2, &orders);
        let far = Transform::from_xyz(5000.0, 0.0, 0.0);
        app.world_mut().spawn((ParallaxCamera, far));
        wait(&mut app, 2.0);
        let gone = feet(&mut app)[0].x > place((18, 1)).x;
        assert_eq!(gone, moves);
    }
}

#[test]
fn a_call_removes_the_unit_without_a_trace() {
    let mut app = scene(VILLAGER, 2, |cell| TriggerActionDef::Call {
        delay: 0.5,
        cell,
        function: Call::DestroyUnit,
    });
    wait(&mut app, 0.4);
    assert_eq!(count::<Villager>(&mut app), 1);
    wait(&mut app, 0.2);
    assert_eq!(count::<Villager>(&mut app), 0);
    assert_eq!(count::<crate::doodads::MookCorpse>(&mut app), 0);
}

/// How many shots the enemy at `v` fires at nobody within 3 s, with the hero
/// behind his back.
fn shots(variation: i32) -> usize {
    let orders = [
        Order::Face(29, 0.0),
        Order::Alert,
        Order::Fire(3.0),
        Order::Wait(5.0),
    ];
    let mut app = ordered(MOOK, variation, &orders);
    listen(&mut app, 4.0, Sfx::Rifle)
}

/// `MookTrooper.UseFire` stops for 0.6 s after two shots.
#[test]
fn a_soldier_fires_as_long_as_the_scene_wants() {
    assert_eq!(shots(TROOPER), 8);
    let brute = shots(BIG_GUY);
    assert!((41..=44).contains(&brute), "{brute}");
}

#[test]
fn a_soldier_in_a_scene_does_not_see_the_hero() {
    let mut app = ordered(MOOK, TROOPER, &[Order::Wait(2.0)]);
    assert_eq!(listen(&mut app, 1.9, Sfx::Rifle), 0);
    assert!(listen(&mut app, 10.0, Sfx::Rifle) > 0);
}

/// `RunGun` of a trooper on guard and of a calm one.
#[test]
fn a_soldier_lowers_his_rifle_for_the_scene() {
    let row = |app: &mut App| {
        let world = app.world_mut();
        let mut guns = world.query_filtered::<&Sprite, With<MookGun>>();
        guns.single(world).unwrap().rect.unwrap().min.y / BODY_SIZE
    };
    let mut app = ordered(
        MOOK,
        TROOPER,
        &[Order::Wait(0.2), Order::Alert, Order::Wait(1.0)],
    );
    wait(&mut app, 0.1);
    assert_eq!(row(&mut app), 2.0);
    wait(&mut app, 0.9);
    assert_eq!(row(&mut app), 0.0);
}

/// The column of his picture and where he stands.
fn satan(app: &mut App) -> (f32, f32) {
    let world = app.world_mut();
    let mut evil = world.query_filtered::<(&Sprite, &Transform), With<PureEvil>>();
    let (sprite, tf) = evil.single(world).unwrap();
    (sprite.rect.unwrap().min.x / BODY_SIZE, tf.translation.x)
}

/// `SatanAI.GetInput`: he laughs instead of firing, also while he walks on
/// (`Satan.AnimateRunning`).
#[test]
fn satan_laughs_on_his_way() {
    let orders = [Order::Move((16, 1)), Order::Fire(0.5), Order::Move((20, 1))];
    let mut app = ordered(SATAN, 0, &orders);
    app.add_systems(Update, update_pure_evil.after(update_player));
    let from = satan(&mut app).1;
    assert_eq!(listen(&mut app, 0.5, Sfx::SatanLaugh), 0);
    let (picture, x) = satan(&mut app);
    // `speed` is 70.
    assert!((x - from - 35.0).abs() < 3.0, "{}", x - from);
    assert!((1.0..=3.0).contains(&picture), "{picture}");
    assert_eq!(listen(&mut app, 1.0, Sfx::SatanLaugh), 1);
    let (_, x) = satan(&mut app);
    wait(&mut app, 0.4);
    let (picture, on_way) = satan(&mut app);
    assert!(on_way > x + 10.0, "{x} {on_way}");
    assert!((17.0..=20.0).contains(&picture), "{picture}");
}

#[test]
fn satan_rests_far_from_the_picture() {
    for (camera, rests) in [(5000.0, true), (200.0, false)] {
        let mut app = ordered(SATAN, 0, &[]);
        app.add_systems(Update, update_pure_evil.after(update_player));
        let camera = Transform::from_xyz(camera, 0.0, 0.0);
        app.world_mut().spawn((ParallaxCamera, camera));
        wait(&mut app, 0.5);
        // Otherwise he laughs at the hero.
        let (picture, _) = satan(&mut app);
        assert_eq!(picture == 0.0, rests, "{picture}");
    }
}

/// "City Assault" with its people, and the hero in this cell.
fn city(cell: Cell) -> Option<App> {
    let mut app = campaign("level_city1", cell)?;
    app.init_resource::<DoodadSprites>();
    app.add_systems(
        Update,
        (
            update_pure_evil,
            update_mooks,
            run_elevators,
            strike_villagers,
            ride_roofs,
            update_mook_corpses,
            update_enemy_bullets,
            run_villagers,
        )
            .chain()
            .after(update_player),
    );
    let level = app.world().resource::<LevelData>().clone();
    let grid = app.world().resource::<TerrainGrid>().clone();
    let world = app.world_mut();
    let mut commands = world.commands();
    let art = L1TerrainSprites::load(&local_assets_dir(), &mut Assets::<Image>::default());
    spawn_doodads(
        &mut commands,
        &DoodadSprites::default(),
        &art,
        &grid,
        &level,
    );
    let sprites = InteractiveSprites::default();
    spawn_interactive_and_bosses(&mut commands, &sprites, &grid, &level);
    world.flush();
    let camera = Transform::from_xyz(cell.0 as f32 * TILE, cell.1 as f32 * TILE, 0.0);
    world.spawn((ParallaxCamera, camera));
    Some(app)
}

/// The columns and rows of all `T` between the columns `from` and `to`.
fn places<T: Component>(app: &mut App, from: f32, to: f32) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut all = world.query_filtered::<&Transform, With<T>>();
    let place = |tf: &Transform| {
        let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
        (feet + Vec2::Y * TILE * 0.5) / TILE
    };
    let all = all.iter(world).map(place);
    all.filter(|at| (from..to).contains(&at.x)).collect()
}

#[test]
fn satan_has_four_people_shot_and_leaves_by_the_elevator() {
    let Some(mut app) = city((21, 13)) else {
        return;
    };
    // The scene shows the soldiers, who do not fire outside the picture.
    let world = app.world_mut();
    let mut cameras = world.query_filtered::<&mut Transform, With<ParallaxCamera>>();
    cameras.single_mut(world).unwrap().translation.x = 40.0 * TILE;
    let satan = |app: &mut App| places::<PureEvil>(app, 40.0, 60.0).first().copied();
    wait(&mut app, 3.0);
    assert_eq!(places::<Villager>(&mut app, 30.0, 40.0).len(), 4);
    wait(&mut app, 2.0);
    assert_eq!(places::<Villager>(&mut app, 20.0, 40.0), []);
    wait(&mut app, 0.9);
    let in_cabin = satan(&mut app).unwrap();
    assert!((in_cabin - Vec2::new(48.7, 12.0)).length() < 0.3);
    wait(&mut app, 2.5);
    let above = satan(&mut app).unwrap();
    assert!((above - Vec2::new(55.8, 16.0)).length() < 0.3, "{above}");
    wait(&mut app, 0.8);
    assert!(satan(&mut app).is_some());
    wait(&mut app, 0.2);
    assert_eq!(satan(&mut app), None);
}

#[test]
fn the_people_of_the_city_flee_from_the_shells() {
    let Some(mut app) = city((76, 13)) else {
        return;
    };
    let homes = |app: &mut App| places::<Villager>(app, 88.0, 107.0).len();
    let on_road = |app: &mut App| places::<Villager>(app, 60.0, 85.0).len();
    wait(&mut app, 4.0);
    assert_eq!((homes(&mut app), on_road(&mut app)), (9, 0));
    wait(&mut app, 5.5);
    assert_eq!(on_road(&mut app), 2);
}
