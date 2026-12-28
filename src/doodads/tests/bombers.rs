//! The bombers.

use std::time::Duration;

use bevy::prelude::*;

use super::{count, enemy_on_floor, step, test_player};
use crate::audio::Sfx;
use crate::doodads::DoodadSprites;
use crate::doodads::enemy_bullets::update_enemy_bullets;
use crate::doodads::fire::FirePatch;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mook_mind::Mind;
use crate::doodads::mook_spawn::spawn_mook_entity;
use crate::doodads::mooks::{Mook, MookExtra, update_mooks};
use crate::parallax::TILE;
use crate::player::{EnemyExplosion, Player, PlayerLife, SPRITE_OFFSET_Y};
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

        // A bomber who runs at the hero.
        {
            let w = app.world_mut();
            let sprites = w.resource::<DoodadSprites>().clone();
            let mut cmds = w.commands();
            let bomber = spawn_mook_entity(
                &mut cmds,
                &sprites,
                Vec2::new(3.0 * TILE + 90.0, 8.0),
                MookKind::Suicide,
                false,
                false,
            );
            w.flush();
            let mut extra = w.get_mut::<MookExtra>(bomber).unwrap();
            extra.mind.leap_out(Vec2::new(3.0 * TILE, 8.0), -1.0, 0.0);
        }

        app.add_systems(Update, (update_mooks, update_enemy_bullets).chain());
        (app, pe, tank_e)
    };

    // 1) Vulnerable hero is killed and knocked back by charging MookSuicide.
    let (mut app, pe, _) = setup_app(grid.clone(), 0.0, false);
    for _ in 0..60 {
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
    for _ in 0..60 {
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
    for _ in 0..60 {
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
    let mut mind = Mind::default();
    mind.leap_out(Vec2::new(136.0, 72.0), 1.0, 0.0);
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
                mind,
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

/// `SuicideAI.Update`: the fuse burns on while he runs away, and at a wall as slowly as
/// elsewhere.
#[test]
fn a_scared_bomber_runs_away_with_the_burning_fuse() {
    let hero = Vec2::new(60.0, 8.0);
    let (mut app, bomber) = enemy_on_floor(MookKind::Suicide, 8.0, Some(hero), |_, ex| {
        ex.mind.leap_out(hero, -1.0, 0.0);
    });
    for row in &mut app.world_mut().resource_mut::<TerrainGrid>().cells[1..] {
        row[22] = 1;
    }
    let mut farthest = 0.0_f32;
    let mut frames = 0;
    while app.world().get_entity(bomber).is_ok() {
        frames += 1;
        assert!(frames < 600, "he does not explode");
        if frames == 10 {
            let mut extra = app.world_mut().get_mut::<MookExtra>(bomber).unwrap();
            (extra.panic, extra.panic_dir) = (9.0, 1.0);
        }
        let place = app.world().get::<Transform>(bomber).unwrap().translation;
        farthest = farthest.max(place.x);
        step(&mut app);
    }
    assert!(farthest > 335.0, "{farthest}");
    let blasts = app.world().resource::<Messages<EnemyExplosion>>();
    assert_eq!(blasts.len(), 1);
    // `suicideTimer`.
    let time = frames as f32 / 60.0;
    assert!((time - 4.0).abs() < 0.1, "{time}");
}
