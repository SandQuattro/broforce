//! Blimps that drop troopers (`MookBlimp`).

use super::blast_throws::wrecks;
use super::trucks::{FLOOR, empty_road};
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, ThrownMook, update_enemy_bullets, update_mooks,
    update_thrown_mooks,
};
use crate::terrain::OneWayPlatforms;
use crate::vehicles::blimp::{
    Blimp, fly_blimps, lay_blimp_platforms, open_parachutes, spawn_blimp, strike_blimps,
};
use crate::vehicles::wreck_at;

const BLIMP: Vec2 = Vec2::new(640.0, 120.0);
/// Its right edge does not reach the blimp.
const FAR: f32 = BLIMP.x - 227.0 - 30.0;

fn sky(hero: f32, camera: f32) -> (App, Entity) {
    let mut app = empty_road(hero, camera);
    app.init_resource::<OneWayPlatforms>();
    // High enough for the shots at the balloon.
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.height = 20;
    grid.cells.resize(20, vec![0; 60]);
    grid.back.resize(20, vec![0; 60]);
    let health = TerrainHealth::from_grid(&grid);
    app.insert_resource(health);
    app.add_systems(
        Update,
        (strike_blimps, fly_blimps, lay_blimp_platforms)
            .chain()
            .before(update_bullets),
    );
    let sprites = DoodadSprites::default();
    let world = app.world_mut();
    let blimp = spawn_blimp(&mut world.commands(), &sprites, BLIMP, 0.0);
    world.flush();
    (app, blimp)
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn blimp_of(app: &App, blimp: Entity) -> &Blimp {
    app.world().get::<Blimp>(blimp).unwrap()
}

/// Nobody moves them in most of the tests.
fn troopers(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut troopers = world.query_filtered::<&Mook, With<ThrownMook>>();
    troopers.iter(world).map(|mook| mook.vel).collect()
}

#[test]
fn a_blimp_bobs_in_the_air() {
    let (mut app, blimp) = sky(48.0, FAR);
    let mut heights = vec![];
    for _ in 0..70 {
        wait(&mut app, 0.1);
        let feet = blimp_of(&app, blimp).feet;
        assert_eq!(feet.x, BLIMP.x);
        heights.push(feet.y - BLIMP.y);
    }
    let low = heights.iter().copied().fold(f32::MAX, f32::min);
    let high = heights.iter().copied().fold(f32::MIN, f32::max);
    assert!((-8.0..-7.0).contains(&low) && (7.0..8.0).contains(&high));
}

/// `willDescendAutomaticallyOnce`: the first volley comes in any case, and the
/// next one only at the sight of the hero.
#[test]
fn a_blimp_drops_two_troopers_per_volley() {
    let right = Vec2::new(37.0, 294.0);
    let left = Vec2::new(-47.0, 314.0);
    for (hero, count) in [(48.0, 2), (600.0, 4)] {
        let (mut app, _) = sky(hero, 600.0);
        wait(&mut app, 0.75);
        assert!(troopers(&mut app).is_empty());
        wait(&mut app, 0.1);
        assert_eq!(troopers(&mut app), [right]);
        wait(&mut app, 0.8);
        assert_eq!(troopers(&mut app), [right, left]);
        wait(&mut app, 2.3);
        assert_eq!(troopers(&mut app).len(), 2, "it rests for 2.3 s");
        wait(&mut app, 2.0);
        let all = [right, left, right, left];
        assert_eq!(troopers(&mut app), all[..count], "hero at {hero}");
    }
}

/// `HeroController.CanSeePlayer`: 80 px to both sides.
#[test]
fn a_blimp_beyond_the_picture_waits_for_the_hero() {
    for (hero, has_roof, attacks) in [
        (600.0, false, true),
        (600.0, true, false),
        (540.0, false, false),
    ] {
        let (mut app, _) = sky(hero, FAR);
        if has_roof {
            app.world_mut().resource_mut::<TerrainGrid>().cells[4].fill(2);
        }
        wait(&mut app, 2.0);
        let is_empty = troopers(&mut app).is_empty();
        assert_eq!(!is_empty, attacks, "hero at {hero}, roof: {has_roof}");
    }
}

/// `Mook.SetCanParachute`.
#[test]
fn an_unhurt_trooper_opens_his_parachute_late() {
    for is_hurt in [false, true] {
        let (mut app, _) = sky(48.0, 600.0);
        app.add_systems(
            Update,
            (open_parachutes, update_mooks, update_thrown_mooks)
                .chain()
                .before(update_bullets),
        );
        wait(&mut app, 0.9);
        let world = app.world_mut();
        let mut mooks = world.query::<(Entity, &mut MookExtra)>();
        let (trooper, mut ex) = mooks.single_mut(world).unwrap();
        ex.hp -= i32::from(is_hurt);
        let has_canopy = |app: &App| {
            let ex = app.world().get::<MookExtra>(trooper).unwrap();
            ex.parachute.is_some()
        };
        wait(&mut app, 0.4);
        assert!(!has_canopy(&app));
        wait(&mut app, 0.2);
        assert_eq!(has_canopy(&app), !is_hurt);
        let is_thrown = app.world().get::<ThrownMook>(trooper).is_some();
        assert_eq!(is_thrown, is_hurt);
        if !is_hurt {
            wait(&mut app, 6.0);
            assert!(app.world().get::<Mook>(trooper).unwrap().alive);
            assert!(!has_canopy(&app), "he has landed");
        }
    }
}

/// `Colliders` and `Colliders Bottom`.
#[test]
fn the_hero_stands_on_the_balloon_and_in_the_gondola() {
    for (from, top) in [(100.0, 89.0), (30.0, 11.0)] {
        let (mut app, blimp) = sky(BLIMP.x, FAR);
        let world = app.world_mut();
        let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
        heroes.single_mut(world).unwrap().translation.y = BLIMP.y + from + SPRITE_OFFSET_Y;
        wait(&mut app, 0.5);
        for _ in 0..40 {
            wait(&mut app, 0.1);
            let above = player_state(&mut app).0.y - blimp_of(&app, blimp).feet.y;
            assert!((above - top).abs() < 1.0, "{above}, not {top}");
        }
        // It lays its platforms anew, and leaves none behind.
        assert_eq!(app.world().resource::<OneWayPlatforms>().0.len(), 2);
    }
}

#[test]
fn shots_into_the_balloon_bring_a_blimp_down() {
    let (mut app, blimp) = sky(48.0, FAR);
    for damage in [23, 1] {
        assert!(blimp_of(&app, blimp).feet.y > BLIMP.y - 1.0);
        let shot = Bullet {
            vel: Vec2::new(300.0, 0.0),
            life: 1.0,
            anim_time: 0.0,
            def: bro_defs::ProjectileDef {
                damage,
                ..bro_defs::BROS[0].projectile
            },
            pierce_left: 1,
            hit_cooldown: 0.0,
        };
        let at = Transform::from_xyz(BLIMP.x - 70.0, BLIMP.y + 66.0, 0.0);
        app.world_mut().spawn((shot, Sprite::default(), at));
        wait(&mut app, 0.2);
    }
    wait(&mut app, 1.0);
    let feet = blimp_of(&app, blimp).feet;
    assert!((60.0..BLIMP.y - 10.0).contains(&feet.y), "{feet}");
}

#[test]
fn a_burning_blimp_loses_ten_troopers() {
    let (mut app, blimp) = sky(48.0, FAR);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[0].fill(0);
    app.world_mut().get_mut::<Blimp>(blimp).unwrap().armor.hp = 0;
    wait(&mut app, 0.25);
    let y = blimp_of(&app, blimp).feet.y;
    assert!((y - BLIMP.y).abs() < 1.5, "it shakes first: {y}");
    wait(&mut app, 0.55);
    assert!(troopers(&mut app).is_empty());
    wait(&mut app, 0.15);
    let first = troopers(&mut app);
    assert_eq!(first.len(), 1);
    assert!((first[0] - Vec2::new(51.8, 264.0)).length() < 0.1);
    wait(&mut app, 0.4);
    assert_eq!(troopers(&mut app).len(), 2);
    wait(&mut app, 1.0);
    let y = blimp_of(&app, blimp).feet.y;
    wait(&mut app, 1.0);
    let speed = y - blimp_of(&app, blimp).feet.y;
    assert!((speed - 60.0).abs() < 1.0, "{speed}");
    wait(&mut app, 6.0);
    assert_eq!(troopers(&mut app).len(), 10);
    assert!(app.world().get_entity(blimp).is_err());
}

/// `Tank.MakeEffectsDeath` and `MookBlimp.Gib`.
#[test]
fn a_blimp_blows_up_in_the_air_and_on_the_ground() {
    let (mut app, blimp) = sky(48.0, FAR);
    wait(&mut app, 0.1);
    let feet = blimp_of(&app, blimp).feet;
    app.world_mut().get_mut::<Blimp>(blimp).unwrap().armor.hp = 0;
    assert_eq!(wrecks(&mut app, 0.5), [wreck_at(feet).giving_grace()]);
    let end = WreckBlast {
        pos: Vec2::new(BLIMP.x, FLOOR),
        damage: 45,
        units: UnitBlast::new(96.0, 70.0, 350.0, 300.0),
        gives_grace: false,
    };
    assert_eq!(wrecks(&mut app, 3.0), [end]);
}

/// `ExplodeBlimp`: `killRange` of 70, also for the hero.
#[test]
fn a_burning_blimp_explodes_on_the_ground() {
    for (away, kills) in [(68.0, true), (72.0, false)] {
        let (mut app, blimp) = sky(BLIMP.x - away, FAR);
        app.add_systems(Update, update_enemy_bullets.after(update_bullets));
        app.world_mut().resource_mut::<TerrainGrid>().cells[0].fill(1);
        app.world_mut().get_mut::<Blimp>(blimp).unwrap().armor.hp = 0;
        let is_dead = |app: &mut App| {
            let world = app.world_mut();
            world.query::<&PlayerLife>().single(world).unwrap().dead
        };
        let fall = BLIMP.y - FLOOR - 18.0;
        wait(&mut app, 0.3 + 0.6 + fall / 60.0 - 0.2);
        assert!(!is_dead(&mut app));
        wait(&mut app, 0.4);
        assert_eq!(is_dead(&mut app), kills, "{away}");
        assert!(app.world().get_entity(blimp).is_err());
        assert!(app.world().resource::<OneWayPlatforms>().0.is_empty());
        let grid = app.world().resource::<TerrainGrid>();
        assert!(!grid.is_solid(40, 0) && grid.is_solid(44, 0));
    }
}
