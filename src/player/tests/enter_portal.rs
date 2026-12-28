//! `HeroLevelEnterPortal`, the way into Hell.

use super::barrels::count;
use super::*;
use crate::assets::decor_prefabs::ASHES_CAR;
use crate::audio::Sfx;
use crate::cars::{Car, run_cars};
use crate::decor::sheets;
use crate::doodads::DoodadSprites;
use crate::enter_portal::{Crumb, EnterPortal, draw_enter_portal};
use crate::exit_portal::{
    Part, PortalArt, SelfLitMaterial, TendrilsMaterial, draw_portals, dress_portals,
};
use crate::intro::{IntroSwipe, update_heli_and_portal_intro};
use crate::level::{BiomeTheme, LevelMeta};
use crate::sky_portal::{Bolt, draw_sky_portal};
use crate::vehicles::{Engine, Roofs};
use crate::weather::{Sky, Weather};

const PORTAL: Vec2 = Vec2::new(20.0 * TILE, 8.0 * TILE);
const FLOOR: f32 = 8.0;
const ASH: usize = 13;

/// A cave with a floor in row 0, and a hero who is on his way through the portal.
fn cave(id: usize) -> App {
    let mut app = bro_app(id);
    let mut grid = TerrainGrid {
        width: 40,
        height: 30,
        cells: vec![vec![0; 40]; 30],
        back: vec![vec![0; 40]; 30],
        ..default()
    };
    grid.cells[0].fill(2);
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.init_resource::<DoodadSprites>();
    app.init_resource::<PortalArt>();
    let mut swirls = Assets::<TendrilsMaterial>::default();
    let shared = Handle::<TendrilsMaterial>::default();
    swirls.insert(&shared, default()).unwrap();
    app.insert_resource(swirls);
    app.init_resource::<Assets<SelfLitMaterial>>();
    app.insert_resource(Weather::new(BiomeTheme::Hell, &LevelMeta::default()));
    app.add_message::<Sfx>();
    let intro = (
        update_heli_and_portal_intro,
        run_cars,
        dress_portals,
        draw_enter_portal,
        draw_portals,
        draw_sky_portal,
    );
    app.add_systems(Update, intro.chain().before(update_player));
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<Entity, With<Player>>();
    let hero = heroes.single(world).unwrap();
    let hidden = (PlayerIntro { pending: true }, Visibility::Hidden);
    world.entity_mut(hero).insert(hidden);
    world.spawn(EnterPortal::at(PORTAL));
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn is_inside(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut heroes = world.query::<&PlayerIntro>();
    heroes.single(world).unwrap().pending
}

fn sky(app: &App) -> Option<Sky> {
    app.world().resource::<Weather>().sky
}

fn heard(app: &mut App, sound: Sfx) -> usize {
    let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
    sounds.drain().filter(|&sfx| sfx == sound).count()
}

fn scale(app: &mut App, part: Part) -> f32 {
    let world = app.world_mut();
    let mut parts = world.query::<(&Part, &Transform)>();
    let mut found = parts.iter(world).filter(|(p, _)| **p == part);
    found.next().unwrap().1.scale.x
}

/// `ReleaseBros` after `enterCounter`.
#[test]
fn it_throws_the_hero_out_and_is_gone() {
    let mut app = cave(0);
    wait(&mut app, 2.1);
    assert!(is_inside(&mut app));
    let mut frames = 0;
    while is_inside(&mut app) && frames < 12 {
        step_app(&mut app, PlayerInput::default());
        frames += 1;
    }
    assert!((3..=9).contains(&frames), "{frames}");
    let (hero, feet) = player_full(&mut app);
    // The gravity has already begun.
    assert_eq!(hero.vel.x, 60.0);
    assert!((330.0..=430.0).contains(&hero.vel.y), "{}", hero.vel);
    assert!(feet.distance(PORTAL) < 10.0, "{feet}");
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<(&PlayerLife, &Visibility), With<Player>>();
    let (life, sight) = heroes.single(world).unwrap();
    assert!((0.9..=1.0).contains(&life.invuln), "{}", life.invuln);
    assert_eq!(*sight, Visibility::Inherited);
    wait(&mut app, 2.0);
    assert_eq!(count::<EnterPortal>(&mut app), 1);
    wait(&mut app, 0.3);
    assert_eq!(count::<EnterPortal>(&mut app), 0);
    assert_eq!(count::<Part>(&mut app), 0);
}

#[test]
fn one_curtain_opens_the_level() {
    let mut app = cave(0);
    let view = Transform::from_translation(PORTAL.extend(0.0));
    app.world_mut().spawn((ParallaxCamera, view));
    app.init_resource::<Assets<Image>>();
    wait(&mut app, 0.1);
    assert_eq!(count::<IntroSwipe>(&mut app), 2, "its edge and its middle");
}

#[test]
fn the_night_lasts_as_long_as_it_is_open() {
    let mut app = cave(0);
    wait(&mut app, 0.1);
    assert_eq!(sky(&app), Some(Sky::Night));
    wait(&mut app, 1.9);
    assert_eq!(heard(&mut app, Sfx::EnterPortalClose), 0);
    assert_eq!(sky(&app), Some(Sky::Night));
    let mut closed = 0;
    for _ in 0..30 {
        step_app(&mut app, PlayerInput::default());
        closed += heard(&mut app, Sfx::EnterPortalClose);
    }
    assert_eq!(closed, 1);
    assert_eq!(sky(&app), Some(Sky::Day));
}

/// `portalAppear`, `portalDisappear`, and `ping`.
#[test]
fn its_pictures_grow_shrink_and_end_in_a_star() {
    let mut app = cave(0);
    wait(&mut app, 0.2);
    let small = scale(&mut app, Part::Disc);
    assert!((0.4..0.6).contains(&small), "{small}");
    assert!(scale(&mut app, Part::Flash) > 0.2);
    assert!(scale(&mut app, Part::Ring) > 0.8);
    wait(&mut app, 1.7);
    let whole = [Part::Disc, Part::Tendrils].map(|part| scale(&mut app, part));
    assert_eq!(whole, [1.0, 45.0]);
    let rest = [Part::Flash, Part::Ring, Part::Star, Part::Core, Part::Dot];
    assert!(rest.iter().all(|&part| scale(&mut app, part) == 0.0));
    // 0.17 s after its end.
    wait(&mut app, 0.47);
    let [disc, tendrils] = [Part::Disc, Part::Tendrils].map(|part| scale(&mut app, part));
    assert!((0.4..0.6).contains(&disc), "{disc}");
    assert!((tendrils - 45.0 * disc).abs() < 0.01);
    wait(&mut app, 0.25);
    assert_eq!(scale(&mut app, Part::Disc), 0.0);
    assert_eq!(scale(&mut app, Part::Star), 0.0);
    wait(&mut app, 0.17);
    let star = scale(&mut app, Part::Star);
    assert!((0.95..=1.0).contains(&star), "0.08 s old: {star}");
    wait(&mut app, 0.45);
    assert_eq!(scale(&mut app, Part::Star), 0.0);
}

/// `HellEndPortal.Update`.
#[test]
fn lightnings_strike_in_it() {
    let mut app = cave(0);
    let white = |app: &App| {
        let swirls = app.world().resource::<Assets<TendrilsMaterial>>();
        swirls.get(&Handle::default()).unwrap().state.y
    };
    let mut pauses = vec![];
    let mut since = 0;
    for _ in 0..126 {
        step_app(&mut app, PlayerInput::default());
        since += 1;
        if heard(&mut app, Sfx::EnterPortalZap) > 0 {
            pauses.push(since);
            since = 0;
            let world = app.world_mut();
            let mut bolts = world.query_filtered::<&Transform, With<Bolt>>();
            let far = bolts
                .iter(world)
                .map(|tf| tf.translation.truncate().length());
            assert!(far.clone().all(|far| far <= 33.15));
            assert_eq!(far.count(), 1);
            assert_eq!(white(&app), 0.05);
        }
        if since == 12 {
            assert!(white(&app) > 0.9, "{}", white(&app));
        }
    }
    assert_eq!(pauses[0], 1, "the first one strikes at once");
    assert!(pauses.len() > 1);
    assert!(pauses[1..].iter().all(|pause| (29..=181).contains(pause)));
}

#[test]
fn nothing_strikes_when_it_closes() {
    let mut app = cave(0);
    wait(&mut app, 2.1);
    let world = app.world_mut();
    let mut portals = world.query_filtered::<Entity, With<EnterPortal>>();
    let portal = portals.single(world).unwrap();
    let lasting = Bolt::strike(default(), 9.0, 50.0, &mut 1);
    world.entity_mut(portal).with_child(lasting);
    wait(&mut app, 0.2);
    heard(&mut app, Sfx::EnterPortalZap);
    assert_eq!(count::<Bolt>(&mut app), 0);
    wait(&mut app, 0.5);
    assert_eq!(count::<Crumb>(&mut app), 0);
    let mut strikes = 0;
    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
        strikes += heard(&mut app, Sfx::EnterPortalZap);
    }
    assert_eq!(strikes, 0);
}

/// `debris`: 50 in a second, each of them for 0.35 s on the average.
#[test]
fn crumbs_fly_out_of_it() {
    let mut app = cave(0);
    wait(&mut app, 1.0);
    let number = count::<Crumb>(&mut app);
    assert!((10..=26).contains(&number), "{number}");
    let places = |app: &mut App| {
        let world = app.world_mut();
        let mut crumbs = world.query_filtered::<(Entity, &Transform, &Sprite), With<Crumb>>();
        let crumbs = crumbs.iter(world);
        let crumbs = crumbs.map(|(id, tf, sprite)| (id, *tf, sprite.custom_size.unwrap()));
        crumbs.collect::<Vec<_>>()
    };
    let mut ways = vec![];
    let mut before = places(&mut app);
    for _ in 0..50 {
        step_app(&mut app, PlayerInput::default());
        let after = places(&mut app);
        for (id, tf, size) in &after {
            assert!(size.y <= 3.5 && (size.x - 7.0 * size.y).abs() < 0.01);
            if let Some((_, old, _)) = before.iter().find(|(old, ..)| old == id) {
                let way = (tf.translation - old.translation).truncate();
                let along = (tf.rotation * Vec3::X).truncate();
                assert!(way.normalize().dot(along) > 0.99, "it points forwards");
                ways.push(way * 60.0);
            }
        }
        before = after;
    }
    // At last a crumb is faster by 650 px/s2 for half a second.
    assert!(ways.iter().all(|way| way.length() < 640.0));
    let mean = ways.iter().sum::<Vec2>() / ways.len() as f32;
    assert!(mean.x.abs() < 40.0, "to all sides: {mean}");
    assert!((70.0..160.0).contains(&mean.y), "but upwards: {mean}");
}

#[test]
fn its_rumble_fades_when_it_closes() {
    let mut app = cave(0);
    let voice = |app: &mut App| {
        let world = app.world_mut();
        let voice = world.query::<&Engine>().single(world).unwrap();
        (voice.volume, voice.near, voice.far)
    };
    wait(&mut app, 2.1);
    assert_eq!(voice(&mut app), (0.7, 150.0, 400.0));
    wait(&mut app, 0.5);
    assert!(voice(&mut app).0 < 0.05);
}

/// `SpawnAshesCar`.
#[test]
fn ash_brings_his_car() {
    assert!(sheets().contains(ASHES_CAR.sheet));
    let mut app = cave(0);
    wait(&mut app, 2.5);
    assert_eq!(count::<Car>(&mut app), 0);

    let mut app = cave(ASH);
    wait(&mut app, 2.1);
    assert_eq!(count::<Car>(&mut app), 0);
    wait(&mut app, 0.2);
    let look = |app: &mut App| {
        let world = app.world_mut();
        let mut cars = world.query_filtered::<(&Sprite, &Transform, &Roofs), With<Car>>();
        let (sprite, tf, roofs) = cars.single(world).unwrap();
        let at = tf.translation.truncate() - Vec2::new(0.0, 8.0);
        let ends = roofs.0.iter().map(|roof| (roof.min_x, roof.max_x));
        let ends = ends.map(|(left, right)| (left - PORTAL.x, right - PORTAL.x));
        assert_eq!(sprite.rect.unwrap().size(), Vec2::new(68.0, 32.0));
        (sprite.flip_x, at, ends.collect::<Vec<_>>())
    };
    let (is_mirrored, at, roofs) = look(&mut app);
    assert!(is_mirrored && at.distance(PORTAL) < 3.0, "{at}");
    // The roof, the back, and the hood, which is on the left in the picture.
    assert_eq!(roofs.len(), 3);
    assert!(roofs.iter().all(|(left, right)| left < right), "{roofs:?}");
    let hood = roofs.iter().find(|(left, _)| *left < -31.0).unwrap();
    assert!((hood.1 + 19.8).abs() < 0.01, "{roofs:?}");
    wait(&mut app, 2.0);
    assert_eq!(look(&mut app).1, Vec2::new(PORTAL.x, FLOOR + 8.0));
}
