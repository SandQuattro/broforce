//! Cages, their bubbles, and the rescue.

use std::time::Duration;

use bevy::prelude::*;

use super::{advance_app, count, real_level, spawn_world, test_player};
use crate::assets::{HudSprites, L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::cutscene::{CutsceneQueue, SeenIntros};
use crate::doodads::cages::{
    Cage, CageCanopy, Rescue, SaveMeBubble, spawn_parachuted_cage, strike_canopies,
    update_falling_cages, update_rescue,
};
use crate::doodads::explosions::apply_explosions;
use crate::doodads::hits::resolve_doodad_hits;
use crate::doodads::mooks::Mook;
use crate::doodads::{DoodadSprites, Z_DOODAD, spawn_doodads};
use crate::hud::HudLivesText;
use crate::parallax::TILE;
use crate::player::{ActiveBroDef, BroUnlocks, PendingBroSwitch, PlayerLives, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;

#[test]
fn shooting_breaks_cage_through_real_player_fire() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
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
        )
            .chain(),
    );
    for _ in 0..30 {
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
        app.add_systems(Update, (strike_canopies, update_falling_cages).chain());
        app.update();
        if shot {
            app.world_mut()
                .resource_mut::<Messages<crate::player::Explosion>>()
                .write(crate::player::Explosion {
                    pos: Vec2::new(40.0, 220.0),
                    radius: 16.0,
                    damage: 5,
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

    let mut torn = app(true);
    frames(&mut torn, 60);
    assert!(cage(&mut torn).0, "it has fallen to pieces");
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
        });
    app.add_systems(Update, apply_explosions);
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

#[test]
fn cage_falls_crushes_mook_and_shatters_freeing_hobro_when_floor_breaks() {
    use std::time::Duration;
    let mut grid = TerrainGrid {
        width: 10,
        height: 10,
        cells: vec![vec![0; 10]; 10],
        back: vec![vec![0; 10]; 10],
        ..default()
    };
    grid.cells[0].fill(1); // lower floor at y = 0 (top = 8)
    grid.cells[4][4] = 1; // upper ledge under cage left col
    grid.cells[4][5] = 1; // upper ledge under cage right col

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(crate::vfx::CameraShake::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_falling_cages);

    // Spawn cage resting on row 4 (top = 72 -> cage center y = 88, x = 4*16 + 8 = 72).
    let hobro = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(72.0, 89.0, Z_DOODAD - 0.1),
            Rescue {
                freed: false,
                vel_y: 0.0,
                state: 0,
                frame: 0,
                frame_counter: 0.0,
                timer: 0.0,
                done: false,
            },
        ))
        .id();
    let bubble = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(72.0, 108.0, Z_DOODAD + 0.5),
            SaveMeBubble {
                timer: 0.0,
                anim: 0.0,
            },
        ))
        .id();
    let cage = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(72.0, 88.0, Z_DOODAD),
            Visibility::Inherited,
            Cage {
                broken: false,
                bubble: Some(bubble),
                hobro: Some(hobro),
                rested: false,
                falling: false,
                vel_y: 0.0,
            },
        ))
        .id();
    // Mook patrolling on lower floor directly beneath the cage.
    let gun = app.world_mut().spawn_empty().id();
    let mook = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(72.0, 23.0, Z_DOODAD),
            Mook {
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                alive: true,
                gun,
                stun: 0.0,
            },
        ))
        .id();

    // While supported, cage stays put.
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f64(1.0 / 60.0));
    app.update();
    assert!(!app.world().entity(cage).get::<Cage>().unwrap().falling);

    // Destroy both floor tiles beneath the cage -> cage falls, crushes Mook,
    // lands on lower floor (top = 8 -> center = 24), shatters, and frees Hobro!
    {
        let mut g = app.world_mut().resource_mut::<TerrainGrid>();
        g.cells[4][4] = 0;
        g.cells[4][5] = 0;
    }
    for _ in 0..45 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }
    assert!(
        app.world().get_entity(mook).is_err(),
        "falling cage crushed the Mook underneath"
    );
    let c = app.world().entity(cage).get::<Cage>().unwrap();
    assert!(c.broken, "cage shattered open on ground impact");
    assert!(!c.falling, "cage settled on lower floor");
    assert_eq!(
        *app.world().entity(cage).get::<Visibility>().unwrap(),
        Visibility::Hidden
    );
    let h = app.world().entity(hobro).get::<Rescue>().unwrap();
    assert!(h.freed, "Hobro was freed when the falling cage shattered");
    let h_y = app
        .world()
        .entity(hobro)
        .get::<Transform>()
        .unwrap()
        .translation
        .y;
    assert!(
        h_y < 40.0,
        "Hobro fell down to the lower floor with the cage (y={h_y})"
    );
}
