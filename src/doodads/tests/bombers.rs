//! The bombers.

use std::time::Duration;

use bevy::prelude::*;

use super::{count, test_player};
use crate::audio::Sfx;
use crate::doodads::DoodadSprites;
use crate::doodads::enemy_bullets::update_enemy_bullets;
use crate::doodads::fire::FirePatch;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mook_spawn::spawn_mook_entity;
use crate::doodads::mooks::{Mook, MookExtra, update_mooks};
use crate::parallax::TILE;
use crate::player::{Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;

#[test]
fn suicide_mook_detonation_kills_player_and_damages_tank() {
    let mut grid = TerrainGrid {
        width: 12,
        height: 6,
        cells: vec![vec![0; 12]; 6],
        back: vec![vec![0; 12]; 6],
        ..default()
    };
    grid.cells[0].fill(1);

    let setup_app = |grid: TerrainGrid, invuln: f32, with_tank: bool| {
        let mut app = App::new();
        app.add_message::<crate::player::Explosion>();
        app.add_message::<crate::player::EnemyExplosion>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(DoodadSprites::default());
        app.insert_resource(crate::player::ActiveSpecialBuffs::default());

        let (player, ptf) = test_player(Vec2::new(3.0 * TILE, 8.0));
        let pe = app
            .world_mut()
            .spawn((
                player,
                ptf,
                Sprite::default(),
                PlayerLife {
                    dead: false,
                    timer: 0.0,
                    invuln,
                    hit_applied: false,
                },
            ))
            .id();

        let tank_e = if with_tank {
            let te = app
                .world_mut()
                .spawn((
                    crate::player::bros::tank_bro_tank::TankBroTank::default(),
                    Transform::from_xyz(
                        3.0 * TILE,
                        8.0 + crate::player::bros::tank_bro_tank::TANK_OFFSET_Y,
                        0.0,
                    ),
                ))
                .id();
            app.world_mut()
                .resource_mut::<crate::player::ActiveSpecialBuffs>()
                .tank_bro
                .piloting = Some(te);
            Some(te)
        } else {
            None
        };

        // Spawn charging MookKind::Suicide within 16 px of the hero.
        {
            let w = app.world_mut();
            let sprites = w.resource::<DoodadSprites>().clone();
            let mut cmds = w.commands();
            spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(3.0 * TILE + 14.0, 8.0),
                MookKind::Suicide,
                false,
                false,
            );
            w.flush();
        }

        app.add_systems(Update, (update_mooks, update_enemy_bullets).chain());
        (app, pe, tank_e)
    };

    // 1) Vulnerable hero is killed and knocked back by charging MookSuicide.
    let (mut app, pe, _) = setup_app(grid.clone(), 0.0, false);
    for _ in 0..5 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }
    assert!(
        app.world().get::<PlayerLife>(pe).unwrap().dead,
        "charging MookSuicide detonation must kill vulnerable hero (MookSuicide.cs:225)"
    );
    assert!(
        app.world().get::<Player>(pe).unwrap().vel.y > 100.0,
        "suicide blast must kick hero away"
    );
    assert!(
        count::<FirePatch>(&mut app) >= 1,
        "suicide blast must ignite the ground (setGroundAlight: true)"
    );

    // 2) Invulnerable hero survives the suicide blast!
    let (mut app, pe, _) = setup_app(grid.clone(), 1.0, false);
    for _ in 0..5 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }
    assert!(
        !app.world().get::<PlayerLife>(pe).unwrap().dead,
        "invulnerable hero (life.invuln > 0) must survive MookSuicide blast"
    );

    // 3) Piloted TankBroTank absorbs damage (9 HP) while keeping the hero alive!
    let (mut app, pe, tank_e) = setup_app(grid, 0.0, true);
    let te = tank_e.unwrap();
    let initial_hp = app
        .world()
        .get::<crate::player::bros::tank_bro_tank::TankBroTank>(te)
        .unwrap()
        .hp;
    for _ in 0..5 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }
    let after_hp = app
        .world()
        .get::<crate::player::bros::tank_bro_tank::TankBroTank>(te)
        .unwrap()
        .hp;
    assert_eq!(
        after_hp,
        initial_hp - 9,
        "MookSuicide blast must deal 9 damage to TankBroTank"
    );
    assert!(
        !app.world().get::<PlayerLife>(pe).unwrap().dead,
        "hero piloting tank must not die directly from MookSuicide blast"
    );
}

#[test]
fn suicide_mook_charges_off_cliff_and_ladder_without_stalling() {
    // Ledge at row 4 cols 0..=4, ladder shaft at col 5 (raw=6), solid floor at row 0.
    let mut grid = TerrainGrid {
        width: 12,
        height: 8,
        cells: vec![vec![0; 12]; 8],
        back: vec![vec![0; 12]; 8],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[4][..=4].fill(1);
    for row in &mut grid.cells[1..=4] {
        row[5] = 6; // ladder shaft
    }
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(DoodadSprites::default());
    app.add_message::<crate::player::Explosion>();
    app.add_message::<crate::player::EnemyExplosion>();
    app.add_message::<crate::audio::Sfx>();
    app.add_message::<crate::vfx::VfxEvent>();
    // Hero standing across the ladder shaft on the right.
    let (player, ptf) = test_player(Vec2::new(136.0, 72.0));
    app.world_mut().spawn((player, ptf, Sprite::default()));
    // Suicide Mook standing right next to the ledge/ladder edge at col 4 (x = 64, y = 72).
    let gun = app
        .world_mut()
        .spawn((Sprite::default(), Transform::default(), Visibility::Hidden))
        .id();
    let me = app
        .world_mut()
        .spawn((
            Mook {
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                alive: true,
                fire_timer: 0.5,
                fire_anim: 0.0,
                frame: 0,
                frame_counter: 0.0,
                stun: 0.0,
                gun,
                gun_frame: 0,
            },
            MookExtra {
                kind: MookKind::Suicide,
                hp: 1,
                was_grounded: true,
                ..default()
            },
            Sprite::default(),
            Transform::from_xyz(64.0, 72.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    app.add_systems(Update, update_mooks);

    let mut fell_past_ledge = false;
    let mut detonated = false;
    for _ in 0..90 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        if let Ok(ent) = app.world().get_entity(me)
            && let Some(tf) = ent.get::<Transform>()
            && tf.translation.x > 76.0
            && tf.translation.y - SPRITE_OFFSET_Y < 66.0
        {
            fell_past_ledge = true;
        }
        if !app
            .world_mut()
            .resource_mut::<Messages<crate::player::EnemyExplosion>>()
            .is_empty()
        {
            detonated = true;
            break;
        }
    }
    assert!(
        fell_past_ledge,
        "charging MookSuicide must run straight off the ledge/ladder without stalling"
    );
    assert!(
        detonated,
        "MookSuicide falling down the ladder shaft must detonate on hard impact"
    );
}

/// `SuicideAI.GetInput`: a scared bomber runs away with the burning fuse and
/// turns at a wall, which shortens the fuse only during the attack.
#[test]
fn a_scared_bomber_runs_away_with_the_burning_fuse() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(TerrainGrid {
        width: 20,
        height: 4,
        cells: vec![vec![2; 20], vec![0; 20], vec![0; 20], vec![0; 20]],
        back: vec![vec![0; 20]; 4],
        ..Default::default()
    });
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][15] = 2;
    app.insert_resource(DoodadSprites::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    let (player, tf) = test_player(Vec2::new(150.0, 8.0));
    app.world_mut().spawn((player, tf, Sprite::default()));
    let bomber = {
        let mut cmds = app.world_mut().commands();
        spawn_mook_entity(
            &mut cmds,
            &DoodadSprites::default(),
            Vec2::new(200.0, 8.0),
            MookKind::Suicide,
            false,
            true,
        )
    };
    app.world_mut().flush();
    {
        let mut extra = app.world_mut().get_mut::<MookExtra>(bomber).unwrap();
        extra.suicide_armed = true;
        extra.suicide_timer = 4.0;
        extra.panic = 9.0;
        extra.panic_dir = 1.0;
    }
    app.add_systems(
        Update,
        (
            |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
            update_mooks,
        )
            .chain(),
    );
    let mut farthest = 0.0_f32;
    for _ in 0..60 {
        app.update();
        farthest = farthest.max(app.world().get::<Transform>(bomber).unwrap().translation.x);
    }
    assert!(farthest > 220.0, "{farthest}");
    let extra = app.world().get::<MookExtra>(bomber).unwrap();
    assert_eq!(extra.panic_dir, -1.0, "turned at the wall");
    assert!((extra.suicide_timer - 3.0).abs() < 0.05, "{extra:?}");
}
