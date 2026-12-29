//! `HeroLevelExitPortal`, the way out of Hell.

use super::barrels::count;
use super::beefy_satan::place_hero;
use super::*;
use crate::audio::{MusicState, Sfx};
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, ThrownMook, update_mook_corpses,
    update_mooks, update_thrown_mooks,
};
use crate::exit_portal::{
    ExitPortal, Part, PortalArt, SelfLitMaterial, Sucked, TendrilsMaterial, Zap,
    blow_to_exit_portal, draw_exit_portal, draw_portals, dress_portals, enter_exit_portal,
    run_exit_portal, strike_exit_portal,
};
use crate::extraction::{ExtractionState, blow_up_level, update_extraction};
use crate::flow::MissionFail;
use crate::gore::{BloodDrop, burst_bodies, fly_drops, spawn_gore};
use crate::level::{BiomeTheme, LevelMeta};
use crate::triggers::HIDDEN_EXPLOSIVES;
use crate::vehicles::Engine;
use crate::vfx::VfxSprites;
use crate::warlock::{Lifted, Portal, run_portals};
use crate::weather::Weather;

const FLOOR: f32 = 8.0;
/// Over the floor in the middle of the cave.
const PORTAL: Vec2 = Vec2::new(20.0 * TILE, 8.0 * TILE);
/// Out of the wind and too far away for the portals of the bombers.
const AWAY: Vec2 = Vec2::new(2.0 * TILE, FLOOR);

/// A cave of 40x30 cells with a floor in row 0, a portal, and a hero who is away.
fn cave() -> App {
    let mut app = bro_app(0);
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
    app.init_resource::<VfxSprites>();
    app.init_resource::<ExtractionState>();
    app.init_resource::<MissionFail>();
    app.add_systems(Update, blow_to_exit_portal.before(update_player));
    app.add_systems(
        Update,
        (
            update_mooks,
            run_portals,
            update_thrown_mooks,
            strike_exit_portal,
            update_mook_corpses,
        )
            .chain()
            .after(update_player)
            .before(update_bullets),
    );
    app.add_systems(
        Update,
        (
            dress_portals,
            run_exit_portal,
            draw_exit_portal,
            draw_portals,
            enter_exit_portal,
            blow_up_level,
            update_extraction,
            burst_bodies,
            spawn_gore,
            fly_drops,
        )
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    let world = app.world_mut();
    world.spawn((
        ExitPortal::default(),
        Transform::from_translation(PORTAL.extend(0.0)),
    ));
    place_hero(&mut app, AWAY);
    app
}

fn look_at_portal(app: &mut App) {
    let view = Transform::from_translation(PORTAL.extend(0.0));
    app.world_mut().spawn((ParallaxCamera, view));
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn portal(app: &mut App) -> (Mut<'_, ExitPortal>, Vec2) {
    let world = app.world_mut();
    let mut portals = world.query::<(&mut ExitPortal, &Transform)>();
    let (portal, tf) = portals.single_mut(world).unwrap();
    (portal, tf.translation.truncate())
}

fn stain(app: &mut App, drops: usize) {
    for _ in 0..drops {
        portal(app).0.stain();
    }
}

fn opened() -> App {
    let mut app = cave();
    stain(&mut app, 50);
    wait(&mut app, 0.1);
    assert!(portal(&mut app).0.is_open());
    app
}

fn blast(app: &mut App, pos: Vec2) {
    app.world_mut().write_message(Explosion {
        pos,
        radius: 20.0,
        damage: 5,
        ..default()
    });
    wait(app, 0.1);
}

#[test]
fn the_sight_of_it_fills_the_portal_but_only_a_blow_opens_it() {
    let mut app = cave();
    wait(&mut app, 3.0);
    assert_eq!(portal(&mut app).0.blood(), 0.0);
    look_at_portal(&mut app);
    wait(&mut app, 3.6);
    assert_eq!(portal(&mut app).0.blood(), 10.0);
    blast(&mut app, PORTAL);
    assert!(!portal(&mut app).0.is_open());
    wait(&mut app, 15.0);
    assert!(portal(&mut app).0.blood() > 50.0);
    assert!(!portal(&mut app).0.is_open());
    blast(&mut app, PORTAL + Vec2::new(60.0, 0.0));
    assert!(!portal(&mut app).0.is_open());
    blast(&mut app, PORTAL);
    assert!(portal(&mut app).0.is_open());
}

#[test]
fn fifty_drops_of_blood_open_it() {
    let mut app = cave();
    stain(&mut app, 49);
    wait(&mut app, 0.1);
    assert!(!portal(&mut app).0.is_open());
    stain(&mut app, 1);
    wait(&mut app, 0.1);
    assert!(portal(&mut app).0.is_open());
}

/// `ParticleCollisionAnimator`: the wind instead of the gravity.
#[test]
fn it_sucks_the_blood_of_the_dead_in() {
    let mut app = cave();
    let blood = VfxEvent::Blood {
        kind: MookKind::Regular,
        pos: PORTAL - Vec2::new(0.0, 60.0),
        count: 20,
        force: 10.0,
        vel: Vec2::ZERO,
    };
    app.world_mut().write_message(blood);
    wait(&mut app, 0.1);
    assert!(count::<BloodDrop>(&mut app) > 10);
    wait(&mut app, 2.0);
    let blood = portal(&mut app).0.blood();
    assert!(blood >= 5.0, "{blood}");
}

fn shoot(app: &mut App) -> Entity {
    let bullet = Bullet {
        vel: Vec2::new(300.0, 0.0),
        life: 1.0,
        anim_time: 0.0,
        def: bro_defs::BROS[0].projectile,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    let tf = Transform::from_translation((PORTAL - Vec2::new(40.0, 0.0)).extend(0.0));
    app.world_mut().spawn((bullet, tf, Sprite::default())).id()
}

#[test]
fn the_closed_one_stops_shots_and_the_open_one_does_not() {
    for (mut app, stops) in [(cave(), true), (opened(), false)] {
        let shot = shoot(&mut app);
        wait(&mut app, 0.2);
        assert_eq!(app.world().get_entity(shot).is_err(), stops);
    }
}

/// `WindController.AddWindSuction`.
#[test]
fn the_wind_blows_to_the_portal() {
    let mut app = cave();
    app.world_mut().resource_mut::<TerrainGrid>().cells[8][15] = 2;
    let grid = app.world().resource::<TerrainGrid>().clone();
    let closed = ExitPortal::default();
    let wind = |cells: Vec2| closed.wind(&grid, PORTAL, PORTAL + cells * TILE);
    let near = |a: Option<Vec2>, b: Vec2| a.is_some_and(|a| a.distance(b) < 0.1);
    assert!(near(wind(Vec2::new(0.0, -1.0)), Vec2::new(0.0, 624.0)));
    // 80 - 16 px of 160 px.
    assert!(near(wind(Vec2::new(5.0, 0.0)), Vec2::new(-374.4, 0.0)));
    assert_eq!(wind(Vec2::new(-5.0, 0.0)), None, "a block is in the way");
    assert!(wind(Vec2::new(-10.0, 0.0)).is_some());
    assert_eq!(wind(Vec2::new(10.0, 0.0)), None);
    let mut app = opened();
    let (open, _) = portal(&mut app);
    let wind = open.wind(&grid, PORTAL, PORTAL - Vec2::new(0.0, TILE));
    assert!(near(wind, Vec2::new(0.0, 1560.0 * 1.3)));
}

/// `xIBlast` loses 4 parts of itself in a second.
#[test]
fn the_wind_drags_the_hero_and_the_enemies_along_the_floor() {
    let mut app = cave();
    let feet = Vec2::new(PORTAL.x - 80.0, FLOOR);
    place_hero(&mut app, feet);
    let mook = spawn_mook(&mut app, Vec2::new(PORTAL.x + 80.0, FLOOR), 3);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
    wait(&mut app, 0.5);
    let hero = player_state(&mut app);
    assert!((5.0..30.0).contains(&(hero.0.x - feet.x)), "{}", hero.0);
    assert!(hero.1, "he stands");
    let x = app.world().get::<Transform>(mook).unwrap().translation.x;
    assert!((5.0..30.0).contains(&(PORTAL.x + 80.0 - x)), "{x}");
}

#[test]
fn the_open_portal_draws_a_jumping_hero_in() {
    let mut app = opened();
    place_hero(&mut app, PORTAL - Vec2::new(0.0, 70.0));
    wait(&mut app, 0.8);
    assert_eq!(count::<Sucked>(&mut app), 1);
}

/// `Map.HitUnits` with 25 of `Crush`.
#[test]
fn it_tears_enemies_apart_and_keeps_the_hero_out() {
    let mut app = cave();
    wait(&mut app, 0.1);
    let mook = spawn_mook(&mut app, PORTAL + Vec2::new(10.0, 0.0), 20);
    place_hero(&mut app, PORTAL - Vec2::new(12.0, 8.0));
    wait(&mut app, 0.1);
    assert!(app.world().get_entity(mook).is_err());
    let hero = player_state(&mut app).0;
    assert!(hero.x < PORTAL.x - 12.5, "{hero}");
    let world = app.world_mut();
    assert!(!world.query::<&PlayerLife>().single(world).unwrap().dead);
    assert!(!world.resource::<ExtractionState>().is_over());
}

/// `WarlockPortalController.SpawnPortals`.
#[test]
fn it_calls_two_bombers_every_two_seconds_near_a_hero() {
    let mut app = cave();
    wait(&mut app, 3.0);
    assert_eq!(count::<Portal>(&mut app), 0, "nobody is near");
    place_hero(&mut app, Vec2::new(PORTAL.x - 100.0, FLOOR));
    wait(&mut app, 0.1);
    let world = app.world_mut();
    let mut calls = world.query::<(&Portal, &Transform)>();
    let places: Vec<_> = calls.iter(world).map(|(_, tf)| tf.translation).collect();
    assert_eq!(places.len(), 2);
    assert_ne!(places[0].x, places[1].x);
    for place in places {
        assert_eq!(place.y, TILE);
        assert!((place.x - PORTAL.x).abs() <= 8.0 * TILE);
    }
    wait(&mut app, 0.5);
    let world = app.world_mut();
    let mut bombers = world.query_filtered::<&MookExtra, With<Lifted>>();
    let kinds: Vec<_> = bombers.iter(world).map(|ex| ex.kind).collect();
    assert_eq!(kinds, [MookKind::UndeadBomber; 2]);
    wait(&mut app, 1.2);
    assert!(count::<ThrownMook>(&mut app) > 0, "they are thrown");
}

/// `Map.IsBlockSolid` one, two, and three cells above the ground.
#[test]
fn a_bomber_needs_room_over_the_ground() {
    let mut app = cave();
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[2].fill(2);
    grid.cells[2][19..=21].fill(0);
    place_hero(&mut app, Vec2::new(PORTAL.x + 100.0, 2.5 * TILE));
    let mut places = vec![];
    for _ in 0..12 {
        let world = app.world_mut();
        let mut lives = world.query::<&mut PlayerLife>();
        lives.single_mut(world).unwrap().invuln = 9.0;
        wait(&mut app, 0.5);
        let world = app.world_mut();
        let mut calls = world.query_filtered::<&Transform, With<Portal>>();
        places.extend(calls.iter(world).map(|tf| tf.translation));
    }
    assert!(places.len() >= 6, "{places:?}");
    let has_room = |at: &Vec3| at.y > TILE || (at.x - PORTAL.x).abs() <= TILE;
    assert!(places.iter().all(has_room), "{places:?}");
}

#[test]
fn every_stain_crackles() {
    let mut app = cave();
    app.add_message::<Sfx>();
    let heard = |app: &mut App, sound: Sfx| {
        let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
        sounds.drain().filter(|&sfx| sfx == sound).count()
    };
    step_app(&mut app, PlayerInput::default());
    assert_eq!(heard(&mut app, Sfx::ExitPortalSpawn), 1);
    let crackles = |app: &mut App, drops: usize| {
        stain(app, drops);
        step_app(app, PlayerInput::default());
        heard(app, Sfx::ExitPortalZap)
    };
    let counts = [0, 3, 0, 1].map(|drops| crackles(&mut app, drops));
    assert_eq!(counts, [0, 1, 0, 0], "not oftener than ten times a second");
    wait(&mut app, 0.2);
    assert_eq!(crackles(&mut app, 1), 1);
    stain(&mut app, 45);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(heard(&mut app, Sfx::ExitPortalOpen), 1);
}

/// `CalculateDesiredHeight`.
#[test]
fn it_sinks_to_the_ground_below_it() {
    let mut app = cave();
    let world = app.world_mut();
    let mut portals = world.query_filtered::<&mut Transform, With<ExitPortal>>();
    portals.single_mut(world).unwrap().translation.y = 200.0;
    wait(&mut app, 1.0);
    let y = portal(&mut app).1.y;
    assert!((y - 168.0).abs() < 1.0, "32 px/s: {y}");
    wait(&mut app, 2.0);
    let y = portal(&mut app).1.y;
    assert!((127.0..=128.5).contains(&y), "120 px over the floor: {y}");

    // A pillar three columns away does not hold it, and one two columns away does.
    for (col, stays) in [(23, false), (22, true)] {
        let mut app = cave();
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        (0..10).for_each(|row| grid.cells[row][col] = 2);
        let world = app.world_mut();
        let mut portals = world.query_filtered::<&mut Transform, With<ExitPortal>>();
        portals.single_mut(world).unwrap().translation.y = 270.0;
        wait(&mut app, 0.5);
        assert_eq!(portal(&mut app).1.y == 270.0, stays);
    }
}

#[test]
fn night_falls_and_the_music_fades() {
    let mut app = cave();
    let meta = LevelMeta::default();
    app.insert_resource(Weather::new(BiomeTheme::Hell, &meta));
    app.init_resource::<MusicState>();
    wait(&mut app, 0.1);
    let sky = format!("{:?}", app.world().resource::<Weather>());
    assert!(sky.contains("Night"), "{sky}");
    assert!(!app.world().resource::<MusicState>().is_fading());
    stain(&mut app, 50);
    wait(&mut app, 0.1);
    assert!(app.world().resource::<MusicState>().is_fading());
    let rings = &app.world().resource::<crate::vfx::DistortionWaves>().waves;
    assert_eq!(rings.len(), 1);
}

/// `SpinAndScaleDown` and `GameModeController.LevelFinish`.
#[test]
fn the_hero_spins_away_and_the_level_ends() {
    let mut app = opened();
    let feet = PORTAL - Vec2::new(0.0, 25.0);
    place_hero(&mut app, feet);
    let mut bubble = PlayerBubble::default();
    bubble.show();
    let bubble = app.world_mut().spawn(bubble).id();
    let hero = |app: &mut App| {
        let world = app.world_mut();
        let mut heroes = world.query_filtered::<&Transform, With<Player>>();
        *heroes.single(world).unwrap()
    };
    step_app(&mut app, PlayerInput::default());
    let end = |app: &App| {
        let end = app.world().resource::<ExtractionState>();
        (end.is_over(), end.is_boarded(), end.flights > 0)
    };
    assert_eq!(end(&app), (false, false, false), "it is 25 px away");
    let frame = |app: &App| app.world().get::<PlayerBubble>(bubble).unwrap().frame;
    assert_eq!(frame(&app), 0);
    wait(&mut app, 0.2);
    assert_eq!(end(&app), (true, true, false));
    assert_eq!(frame(&app), 12, "it goes away");
    let whole = hero(&mut app);
    wait(&mut app, 0.1);
    let turned = whole.rotation.angle_between(hero(&mut app).rotation);
    // -720 + 40 degrees in a second.
    assert!((turned.to_degrees() - 68.0).abs() < 3.0, "{turned}");
    wait(&mut app, 1.5);
    let small = hero(&mut app);
    assert!((0.45..0.75).contains(&small.scale.x), "{small:?}");
    assert!(small.translation.truncate().distance(PORTAL) < 35.0);
    let world = app.world_mut();
    let mut guns = world.query_filtered::<&Visibility, With<GunVisual>>();
    assert_eq!(*guns.single(world).unwrap(), Visibility::Hidden);
    assert!(world.query::<&PlayerLife>().single(world).unwrap().invuln > 0.0);
    wait(&mut app, 2.5);
    let gone = hero(&mut app);
    assert_eq!(gone.scale.x, 0.0);
    assert!(gone.translation.truncate().distance(PORTAL) < 1.0);
}

/// `Map.DoLevelEndExplosions`.
#[test]
fn hell_blows_up_behind_the_hero() {
    let mut app = opened();
    look_at_portal(&mut app);
    let pits = |app: &mut App| {
        let grid = app.world().resource::<TerrainGrid>();
        grid.cells[0].iter().filter(|&&cell| cell == 0).count()
    };
    wait(&mut app, 2.0);
    assert_eq!(pits(&mut app), 0);
    place_hero(&mut app, PORTAL);
    let mut blasts = 0;
    for _ in 0..240 {
        app.update();
        let booms = app.world().resource::<Messages<Explosion>>();
        for boom in booms.iter_current_update_messages() {
            assert_eq!(boom.units, HIDDEN_EXPLOSIVES);
            blasts += 1;
        }
    }
    assert!(blasts > 3);
    assert!(pits(&mut app) > 3);
}

#[test]
fn its_pictures_follow_it() {
    let mut app = cave();
    app.init_resource::<PortalArt>();
    app.init_resource::<Assets<TendrilsMaterial>>();
    app.init_resource::<Assets<SelfLitMaterial>>();
    let scale = |app: &mut App, part: Part| {
        let world = app.world_mut();
        let mut parts = world.query::<(&Part, &Transform)>();
        let mut found = parts.iter(world).filter(|(p, _)| **p == part);
        found.next().unwrap().1.scale.x
    };
    let is_red = |app: &mut App| {
        let world = app.world_mut();
        let mut parts = world.query::<(&Part, &Visibility)>();
        parts
            .iter(world)
            .any(|look| look == (&Part::Core, &Visibility::Inherited))
    };
    wait(&mut app, 0.17);
    assert!((0.4..0.6).contains(&scale(&mut app, Part::Disc)));
    wait(&mut app, 0.2);
    assert_eq!(scale(&mut app, Part::Tendrils), 0.0);
    wait(&mut app, 1.0);
    assert_eq!(scale(&mut app, Part::Tendrils), 20.0);
    assert_eq!(scale(&mut app, Part::Core), 0.0);
    stain(&mut app, 25);
    wait(&mut app, 0.1);
    assert_eq!(count::<Zap>(&mut app), 1);
    assert!(is_red(&mut app));
    wait(&mut app, 1.4);
    assert!(!is_red(&mut app));
    assert_eq!(count::<Zap>(&mut app), 0);
    assert!((0.45..=0.5).contains(&scale(&mut app, Part::Core)));
    stain(&mut app, 25);
    wait(&mut app, 1.0);
    assert_eq!(scale(&mut app, Part::Tendrils), 45.0);
    assert_eq!(scale(&mut app, Part::Disc), 1.0);
    assert_eq!(scale(&mut app, Part::Dot), 0.0);
    assert_eq!(scale(&mut app, Part::Core), 0.0);
    let world = app.world_mut();
    let voice = world.query::<&Engine>().single(world).unwrap();
    assert!((voice.volume - 1.2).abs() < 0.01 && voice.pitch > 1.2);
    assert_eq!((voice.near, voice.far), (250.0, 500.0));
}

#[test]
fn a_body_in_the_portal_bursts() {
    let mut app = cave();
    let corpse = MookCorpse {
        kind: MookKind::Regular,
        headless: false,
        hp: 0,
        vel: Vec2::ZERO,
        blow: Vec2::ZERO,
        life: 9.0,
        grounded: false,
        time: 0.0,
        is_hurt: false,
        shock: default(),
    };
    let tf = Transform::from_translation((PORTAL + Vec2::new(0.0, 5.0)).extend(0.0));
    app.world_mut().spawn((corpse, Sprite::default(), tf));
    wait(&mut app, 0.1);
    assert_eq!(count::<MookCorpse>(&mut app), 0);
}
