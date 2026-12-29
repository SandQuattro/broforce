//! How enemies come in, under a canopy or on their feet.

use std::time::Duration;

use bevy::prelude::*;

use super::{count, enemy_on_floor, top_speed};
use crate::doodads::DoodadSprites;
use crate::doodads::explosions::apply_explosions;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mook_spawn::{spawn_mook_entity, spawn_mook_with_vel};
use crate::doodads::mooks::{Mook, MookExtra, MookParachute, update_mooks};
use crate::parallax::TILE;
use crate::player::SPRITE_OFFSET_Y;
use crate::terrain::TerrainGrid;

/// `ZMook.prefab`: `Parachute` at 1.7 px, and the picture is 32 px high.
#[test]
fn a_canopy_hangs_at_the_shoulders_of_an_enemy() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(TerrainGrid {
        width: 12,
        height: 14,
        cells: vec![vec![0; 12]; 14],
        back: vec![vec![0; 12]; 14],
        ..default()
    });
    app.add_systems(Update, update_mooks);
    let sprites = DoodadSprites::default();
    app.insert_resource(sprites.clone());
    let feet = Vec2::new(64.0, 112.0);
    let world = app.world_mut();
    let commands = &mut world.commands();
    let mook = spawn_mook_entity(commands, &sprites, feet, MookKind::Regular, true, false);
    world.flush();
    for _ in 0..5 {
        let world = app.world_mut();
        let mut canopies = world.query_filtered::<&Transform, With<MookParachute>>();
        let canopy = canopies.single(world).unwrap().translation;
        let body = world.get::<Transform>(mook).unwrap().translation;
        let over = canopy.y - (body.y - SPRITE_OFFSET_Y);
        assert!((over - 17.7).abs() < 0.01, "{over}");
        let mut time = world.resource_mut::<Time>();
        time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }
}

#[test]
fn parachuting_mook_lands_safely_and_never_leaves_orphaned_parachutes() {
    let mut grid = TerrainGrid {
        width: 12,
        height: 14,
        cells: vec![vec![0; 12]; 14],
        back: vec![vec![0; 12]; 14],
        ..default()
    };
    grid.cells[0].fill(1);
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(DoodadSprites::default());
    app.add_message::<crate::player::Explosion>();
    app.add_systems(Update, (update_mooks, apply_explosions).chain());

    // 1) Spawn a parachuting Mook 100 px above the floor (> 56 px fall-death height):
    // it must drift gently down, survive landing, and immediately despawn its parachute!
    let mook_a = {
        let w = app.world_mut();
        let sprites = w.resource::<DoodadSprites>().clone();
        let mut cmds = w.commands();
        let e = spawn_mook_entity(
            &mut cmds,
            &sprites,
            Vec2::new(4.0 * TILE, 112.0),
            MookKind::Regular,
            true,
            false,
        );
        w.flush();
        e
    };
    assert_eq!(count::<MookParachute>(&mut app), 1);

    // Descend ~2.5 s at -48 px/s until landing on y = 8.
    for _ in 0..160 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }
    assert!(
        app.world()
            .get::<Mook>(mook_a)
            .is_some_and(|m| m.alive && m.grounded),
        "parachuting Mook survives >56 px descent and lands alive"
    );
    assert_eq!(
        count::<MookParachute>(&mut app),
        0,
        "parachute despawns cleanly once the Mook touches ground"
    );

    // 2) Spawn a 2nd parachuting Mook and blow it up midair -> parachute must ALSO vanish!
    let _mook_b = {
        let w = app.world_mut();
        let sprites = w.resource::<DoodadSprites>().clone();
        let mut cmds = w.commands();
        let e = spawn_mook_entity(
            &mut cmds,
            &sprites,
            Vec2::new(7.0 * TILE, 112.0),
            MookKind::Regular,
            true,
            false,
        );
        w.flush();
        e
    };
    assert_eq!(count::<MookParachute>(&mut app), 1);
    app.world_mut()
        .resource_mut::<Messages<crate::player::Explosion>>()
        .write(crate::player::Explosion {
            pos: Vec2::new(7.0 * TILE, 112.0 + SPRITE_OFFSET_Y),
            radius: 48.0,
            damage: 25,
            units: crate::player::UnitBlast::new(60.0, 48.0, 200.0, 300.0),
            ..default()
        });
    for _ in 0..3 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }
    assert_eq!(
        count::<MookParachute>(&mut app),
        0,
        "midair explosion never leaves an orphaned parachute hanging in the sky"
    );
}

/// `Mook.AnimateJumping` under a parachute.
#[test]
fn a_burning_paratrooper_raises_his_hands() {
    let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 120.0, None, |_, ex| {
        ex.burning = 9.0;
        ex.parachute = Some(Entity::PLACEHOLDER);
    });
    for _ in 0..10 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }
    let rect = app.world().get::<Sprite>(enemy).unwrap().rect.unwrap();
    assert_eq!(rect.min.y, 0.0);
    assert!((21.0..29.0).contains(&(rect.min.x / 32.0)), "{rect:?}");
}

/// `zOffset`: 0.05 of the hero against at least 0.08 of a mook, and more is
/// farther from the camera.
#[test]
fn enemies_are_drawn_behind_the_hero() {
    let mut app = App::new();
    app.init_resource::<DoodadSprites>();
    // The depth runs through all its steps.
    app.add_systems(
        Update,
        |mut commands: Commands, sprites: Res<DoodadSprites>| {
            for _ in 0..500 {
                spawn_mook_with_vel(
                    &mut commands,
                    &sprites,
                    Vec2::ZERO,
                    Vec2::ZERO,
                    MookKind::BigGuy,
                    true,
                    false,
                );
            }
        },
    );
    app.update();
    let world = app.world_mut();
    let nearest = world
        .query::<&Transform>()
        .iter(world)
        .map(|tf| tf.translation.z)
        .fold(f32::MIN, f32::max);
    // Up to 0.5 behind him are his clone and the mook on his back.
    assert!(nearest < crate::player::Z_PLAYER - 0.5, "{nearest}");
}

/// `Mook.AddSpeedLeft`: 40 % of the speed under a parachute.
#[test]
fn a_parachute_slows_the_enemy_down() {
    let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 90.0, None, |_, ex| {
        (ex.panic, ex.panic_dir) = (9.0, 1.0);
    });
    let canopy = app.world_mut().spawn_empty().id();
    app.world_mut()
        .get_mut::<MookExtra>(enemy)
        .unwrap()
        .parachute = Some(canopy);
    let top = top_speed(&mut app, enemy);
    assert!((top - 28.0).abs() < 0.1, "{top}");
}
