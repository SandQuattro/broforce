//! Cages, their bubbles, and the rescue.

use std::time::Duration;

use bevy::prelude::*;

use super::{advance_app, count, real_level, spawn_world, test_player};
use crate::assets::{HudSprites, L1TerrainSprites, local_assets_dir};
use crate::cutscene::{CutsceneQueue, SeenIntros};
use crate::doodads::cages::{
    Cage, CageCanopy, Rescue, spawn_parachuted_cage, strike_canopies, update_rescue,
    update_rescue_cages,
};
use crate::doodads::explosions::apply_explosions;
use crate::doodads::hits::resolve_doodad_hits;
use crate::doodads::mooks::Mook;
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::hud::HudLivesText;
use crate::parallax::TILE;
use crate::player::{ActiveBroDef, BroUnlocks, PendingBroSwitch, PlayerLives, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;

#[test]
fn shooting_breaks_cage_through_real_player_fire() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    // A soldier stands before the cage.
    let mut mooks = app.world_mut().query_filtered::<Entity, With<Mook>>();
    let mooks: Vec<_> = mooks.iter(app.world()).collect();
    for mook in mooks {
        app.world_mut().despawn(mook);
    }
    let (player, tf) = test_player(Vec2::new(760.0, 280.0));
    app.world_mut().spawn((player, tf, Sprite::default()));
    app.insert_resource(crate::input::PlayerInput::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(ButtonInput::<MouseButton>::default());
    app.insert_resource(crate::assets::PlayerSprites {
        body: Handle::default(),
        gun: Handle::default(),
        alt_body: None,
        alt_gun: None,
        extra: Vec::new(),
        projectile: Some(Handle::default()),
        special: None,
        alt_special: None,
        indicator: Handle::default(),
        grenade: Handle::default(),
    });
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::input::read_player_input,
            crate::player::update_player,
            resolve_doodad_hits,
            crate::player::update_bullets,
            update_rescue_cages,
        )
            .chain(),
    );
    // It takes five of his bullets.
    for _ in 0..45 {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyZ);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear_just_pressed(KeyCode::KeyZ);
    }
    let (broken_count, hidden) = {
        let mut q = app.world_mut().query::<(&Cage, &Visibility)>();
        q.iter(app.world()).fold((0, false), |(n, h), (c, v)| {
            (
                n + usize::from(c.broken),
                h || (c.broken && *v == Visibility::Hidden),
            )
        })
    };
    assert_eq!(broken_count, 1, "holding Z must shoot and break the cage");
    assert!(
        hidden,
        "destroyed cage bars disappear like Block.SetCollapsedVisuals"
    );
}

#[test]
fn freed_hobro_rescue_animation_grants_life_and_queues_swap() {
    let Some(level) = real_level() else {
        return;
    };
    let root = local_assets_dir();
    let mut images = Assets::<Image>::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let doodads = DoodadSprites::load(&root, &mut images);
    let render = doodads.clone();
    let grid = TerrainGrid::from_level(&level);
    let spawn_grid = grid.clone();
    let hud = HudSprites::load(&root, &mut images, &crate::assets::bro_defs::BROS[0]);
    let mut app = App::new();
    app.add_message::<crate::player::Explosion>();
    app.add_message::<crate::player::FlashStun>();
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(images);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(doodads);
    app.insert_resource(hud);
    app.insert_resource(ActiveBroDef(crate::assets::bro_defs::BROS[0]));
    app.insert_resource(BroUnlocks::default());
    app.insert_resource(PlayerLives(1));
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(SeenIntros::default());
    app.add_systems(Startup, move |mut commands: Commands| {
        spawn_doodads(&mut commands, &render, &terrain, &spawn_grid, &level);
    });
    app.update();
    let (hobro_tf, hobro_e) = {
        let mut q = app.world_mut().query::<(Entity, &Transform, &Rescue)>();
        let (e, tf, _) = q.iter(app.world()).next().expect("rescue hobro");
        (tf.translation.truncate(), e)
    };
    app.world_mut().get_mut::<Rescue>(hobro_e).unwrap().freed = true;
    let (player, tf) = test_player(hobro_tf - Vec2::new(0.0, SPRITE_OFFSET_Y));
    app.world_mut().spawn((player, tf, Sprite::default()));
    let life_sprite = app
        .world_mut()
        .spawn((Sprite::default(), HudLivesText))
        .id();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_rescue,
        )
            .chain(),
    );
    for _ in 0..120 {
        app.update();
    }
    let r = app.world().get::<Rescue>(hobro_e).unwrap();
    assert!(r.done, "rescue animation completed");
    assert_eq!(app.world().resource::<PlayerLives>().0, 2);
    assert_ne!(
        app.world().get::<Sprite>(life_sprite).unwrap().image,
        Handle::default()
    );
    let pending = app.world().resource::<PendingBroSwitch>();
    assert_eq!(pending.0.map(|d| d.id), Some(1));
    assert!(!pending.1, "cage rescue swaps bro in place");
    assert_eq!(app.world().resource::<CutsceneQueue>().0, Some(1));
}

/// `TriggerManager.CreateScriptedBlock` and `Cage.Update`.
#[test]
fn a_cage_comes_down_whole_under_its_parachute() {
    let Some(level) = real_level() else {
        return;
    };
    let app = |shot: bool| {
        let mut app = spawn_world(level.clone());
        let old: Vec<Entity> = {
            let mut cages = app.world_mut().query_filtered::<Entity, With<Cage>>();
            cages.iter(app.world()).collect()
        };
        for cage in old {
            app.world_mut().despawn(cage);
        }
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells {
            row[1..5].fill(0);
        }
        grid.cells[2][1..5].fill(2);
        advance_app(&mut app);
        let world = app.world_mut();
        let mut images = world.resource_mut::<Assets<Image>>();
        let art = L1TerrainSprites::load(&local_assets_dir(), &mut images);
        let sprites = world.resource::<DoodadSprites>().clone();
        let corner = Vec2::new(2.0, 12.0) * TILE;
        spawn_parachuted_cage(&mut world.commands(), &sprites, &art, corner);
        world.flush();
        app.add_plugins(TransformPlugin);
        app.add_systems(Update, (strike_canopies, update_rescue_cages).chain());
        app.update();
        if shot {
            app.world_mut()
                .resource_mut::<Messages<crate::player::Explosion>>()
                .write(crate::player::Explosion {
                    pos: Vec2::new(40.0, 220.0),
                    radius: 16.0,
                    damage: 5,
                    ..default()
                });
        }
        app
    };
    let cage = |app: &mut App| {
        let mut cages = app.world_mut().query::<(&Cage, &Transform)>();
        let (cage, at) = cages.single(app.world()).unwrap();
        (cage.broken, at.translation.truncate())
    };
    let frames = |app: &mut App, count: u32| (0..count).for_each(|_| app.update());

    let mut whole = app(false);
    assert_eq!(cage(&mut whole).1.x, 40.0);
    frames(&mut whole, 60);
    let (broken, at) = cage(&mut whole);
    assert!(!broken && at.y > 75.0 && at.y < 80.0, "{at}");
    frames(&mut whole, 60);
    assert_eq!(cage(&mut whole), (false, Vec2::new(40.0, 56.0)));
    assert_eq!(count::<CageCanopy>(&mut whole), 0);
    // It is a block from now on (`PlaceCageBlocks`).
    let cells = [(2, 3), (3, 3), (2, 4), (3, 4)];
    let covered = |app: &App| {
        let grid = app.world().resource::<TerrainGrid>();
        cells.map(|(x, y)| grid.is_solid(x, y))
    };
    assert_eq!(covered(&whole), [true; 4]);
    let grid = whole.world().resource::<TerrainGrid>();
    assert!(!grid.has_alien_cage(cells[0]), "it is made of metal");
    whole.world_mut().resource_mut::<TerrainGrid>().cells[2][3] = 0;
    frames(&mut whole, 1);
    assert!(cage(&mut whole).0, "it has lost a block below it");
    assert_eq!(covered(&whole), [false; 4]);

    let mut torn = app(true);
    frames(&mut torn, 60);
    assert!(cage(&mut torn).0, "it has fallen to pieces");

    // The blast that tears the canopy is too far from the bars, and this one is not.
    let mut shot = app(false);
    let at = cage(&mut shot).1;
    let blast = crate::player::Explosion {
        pos: at - Vec2::new(0.0, 20.0),
        radius: 10.0,
        damage: crate::terrain::CAGE_HEALTH,
        ..default()
    };
    shot.world_mut().write_message(blast);
    frames(&mut shot, 2);
    assert!(cage(&mut shot).0 && cage(&mut shot).1.y > 150.0);
    assert_eq!(count::<CageCanopy>(&mut shot), 0);
}

#[test]
fn explosion_breaks_nearby_cage_and_frees_hobro() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let cage_pos = {
        let mut q = app.world_mut().query::<(&Cage, &Transform)>();
        q.iter(app.world())
            .find(|(c, _)| !c.broken)
            .map(|(_, tf)| tf.translation.truncate())
            .unwrap()
    };
    app.world_mut()
        .resource_mut::<Messages<crate::player::Explosion>>()
        .write(crate::player::Explosion {
            pos: cage_pos + Vec2::new(20.0, 0.0),
            radius: 32.0,
            damage: 25,
            ..default()
        });
    app.add_systems(Update, (apply_explosions, update_rescue_cages).chain());
    app.update();
    let broken = app
        .world_mut()
        .query::<&Cage>()
        .iter(app.world())
        .filter(|c| c.broken)
        .count();
    let freed = app
        .world_mut()
        .query::<&Rescue>()
        .iter(app.world())
        .filter(|r| r.freed)
        .count();
    assert_eq!(broken, 1, "explosion breaks cage");
    assert_eq!(freed, 1, "breaking cage frees its hobro");
}
