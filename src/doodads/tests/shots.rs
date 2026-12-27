//! Shots, pulses, and what they hit.

use std::time::Duration;

use bevy::prelude::*;

use super::{advance_app, count, real_level, spawn_world, test_player};
use crate::cutscene::CutsceneState;
use crate::doodads::cages::Cage;
use crate::doodads::checkpoints::{Checkpoint, update_checkpoint_flags, update_checkpoints};
use crate::doodads::enemy_bullets::{EnemyBullet, update_enemy_bullets};
use crate::doodads::hits::resolve_doodad_hits;
use crate::doodads::mooks::Mook;
use crate::doodads::pulses::{apply_flash_stun, apply_freeze_pulse};
use crate::doodads::pure_evil::PureEvil;
use crate::parallax::TILE;
use crate::player::{Bullet, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;

#[test]
fn bullets_break_cages_and_kill_mooks_and_pure_evil() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let cage_pos = {
        let mut q = app.world_mut().query::<(&Cage, &Transform)>();
        q.iter(app.world())
            .next()
            .map(|(_, tf)| tf.translation.truncate())
            .unwrap()
    };
    let mook_positions: Vec<Vec2> = {
        let mut q = app.world_mut().query::<(&Mook, &Transform)>();
        q.iter(app.world())
            .map(|(_, tf)| tf.translation.truncate())
            .collect()
    };
    let evil_pos = {
        let mut q = app.world_mut().query::<(&PureEvil, &Transform)>();
        q.iter(app.world())
            .next()
            .map(|(_, tf)| tf.translation.truncate())
            .unwrap()
    };
    let final_cp_cell = Vec2::new(49.0 * TILE, 27.0 * TILE);
    let (player, tf) = test_player(Vec2::new(final_cp_cell.x, final_cp_cell.y - 8.0));
    app.world_mut().spawn((player, tf, Sprite::default()));
    advance_app(&mut app);
    app.add_systems(
        Update,
        (
            resolve_doodad_hits,
            update_checkpoints,
            update_checkpoint_flags,
        )
            .chain(),
    );

    // Final checkpoint is blocked by Satan while he is alive.
    app.update();
    {
        let mut q = app.world_mut().query::<&Checkpoint>();
        let cp = q
            .iter(app.world())
            .find(|c| c.cell == final_cp_cell)
            .unwrap();
        assert!(!cp.activated, "checkpoint blocked by Satan");
    }

    let spawn_bullet = |app: &mut App, pos: Vec2| {
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: 1.0,
                anim_time: 0.0,
                def: crate::assets::bro_defs::ProjectileDef {
                    damage: 3,
                    ..crate::assets::bro_defs::BROS[0].projectile
                },
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(pos.x, pos.y, 0.0),
        ));
    };

    spawn_bullet(&mut app, cage_pos);
    app.update();
    {
        let mut q = app.world_mut().query::<&Cage>();
        assert!(q.iter(app.world()).filter(|c| c.broken).count() == 1);
    }

    // Below the head.
    let breast = Vec2::new(0.0, 7.0 - SPRITE_OFFSET_Y);
    spawn_bullet(&mut app, mook_positions[0] + breast);
    app.update();
    assert_eq!(count::<Mook>(&mut app), 3, "bullet kills one mook");
    for pos in &mook_positions[1..] {
        spawn_bullet(&mut app, *pos + breast);
        app.update();
    }
    assert_eq!(count::<Mook>(&mut app), 0, "all mooks killed");

    for _ in 0..3 {
        spawn_bullet(&mut app, evil_pos);
        app.update();
    }
    assert!(
        app.world_mut()
            .query::<&PureEvil>()
            .iter(app.world())
            .all(|e| !e.alive),
        "3 rifle bullets kill PureEvil (Satan)"
    );
    app.update();
    {
        let mut q = app.world_mut().query::<&Checkpoint>();
        let cp = q
            .iter(app.world())
            .find(|c| c.cell == final_cp_cell)
            .unwrap();
        assert!(
            cp.activated,
            "checkpoint unlocks immediately after Satan dies"
        );
    }
}

#[test]
fn explosive_projectile_emits_prefab_explosion_on_death() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let rocket = crate::assets::bro_defs::BROS[1].projectile;
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::ZERO,
            life: 0.001,
            anim_time: 0.0,
            def: rocket,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Transform::from_xyz(200.0, 200.0, 0.0),
        Sprite::default(),
    ));
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::player::update_bullets,
        )
            .chain(),
    );
    app.update();
    let booms: Vec<_> = app
        .world_mut()
        .resource_mut::<Messages<crate::player::Explosion>>()
        .drain()
        .collect();
    assert_eq!(booms.len(), 1);
    assert_eq!(booms[0].radius, 32.0);
    assert_eq!(booms[0].damage, 10);
    assert!(
        app.world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .next()
            .is_none()
    );
}

#[test]
fn seeking_bullet_steers_toward_nearest_enemy() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let target = Vec2::new(200.0, 200.0);
    app.world_mut().spawn((
        Mook {
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: true,
            frame: 0,
            frame_counter: 0.0,
            gun_frame: 0,
            fire_timer: 0.0,
            fire_anim: 0.0,
            alive: true,
            gun: Entity::PLACEHOLDER,
            stun: 0.0,
        },
        Transform::from_xyz(target.x, target.y, 0.0),
    ));
    let seeking = crate::assets::bro_defs::BROS[7].projectile;
    assert_eq!(seeking.class, "BulletSeeking");
    let start = target + Vec2::new(40.0, 24.0);
    let bullet_e = app
        .world_mut()
        .spawn((
            Bullet {
                vel: Vec2::new(0.0, 400.0),
                life: seeking.life,
                anim_time: 0.0,
                def: seeking,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(start.x, start.y, 0.0),
            Sprite::default(),
        ))
        .id();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::player::update_bullets,
        )
            .chain(),
    );
    app.update();
    let bullet = app.world().get::<Bullet>(bullet_e).expect("bullet alive");
    assert!(
        bullet.vel.x < 0.0,
        "steers left toward target: {:?}",
        bullet.vel
    );
    assert!(
        bullet.vel.y < 400.0,
        "steers down toward target: {:?}",
        bullet.vel
    );
}

#[test]
fn slime_drop_falls_with_prefab_gravity() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let slime = crate::assets::bro_defs::BROS[38].projectile;
    assert_eq!(slime.gravity, 1800.0);
    let bullet_e = app
        .world_mut()
        .spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: slime.life,
                anim_time: 0.0,
                def: slime,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(200.0, 200.0, 0.0),
            Sprite::default(),
        ))
        .id();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::player::update_bullets,
        )
            .chain(),
    );
    app.update();
    let bullet = app.world().get::<Bullet>(bullet_e).expect("slime alive");
    assert!(bullet.vel.y < -20.0, "gravity pulls down: {:?}", bullet.vel);
}

#[test]
fn bouncing_bomb_reverses_off_the_floor() {
    let Some(level) = real_level() else {
        return;
    };
    let grid = TerrainGrid::from_level(&level);
    let col = 30i32;
    let mut floor_row = None;
    for row in 0..level.height as i32 {
        if grid.is_solid(col, row) && !grid.is_solid(col, row + 1) && !grid.is_solid(col, row + 2) {
            floor_row = Some(row);
            break;
        }
    }
    let floor_top = floor_row.expect("open floor tile") as f32 * TILE + 8.0;
    let mut app = spawn_world(level);
    let bomb = crate::assets::bro_defs::BROS[36].projectile;
    assert_eq!(bomb.class, "DemolitionBroBomb");
    let half_y = 2.5 * (bomb.size / 8.0);
    let bullet_e = app
        .world_mut()
        .spawn((
            Bullet {
                vel: Vec2::new(0.0, -100.0),
                life: bomb.life,
                anim_time: 0.0,
                def: bomb,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(col as f32 * TILE, floor_top + half_y + 1.0, 0.0),
            Sprite::default(),
        ))
        .id();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::player::update_bullets,
        )
            .chain(),
    );
    app.update();
    let bullet = app
        .world()
        .get::<Bullet>(bullet_e)
        .expect("bomb survives bounce");
    assert!(bullet.vel.y > 0.0, "bounces up: {:?}", bullet.vel);
}

#[test]
fn piercing_projectile_hits_multiple_mooks() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let pos = Vec2::new(200.0, 200.0);
    let mut mooks = vec![];
    for _ in 0..3 {
        let gun = app.world_mut().spawn(()).id();
        let e = app
            .world_mut()
            .spawn((
                Mook {
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    frame: 0,
                    frame_counter: 0.0,
                    gun_frame: 0,
                    fire_timer: 0.0,
                    fire_anim: 0.0,
                    alive: true,
                    gun,
                    stun: 0.0,
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, 0.0),
            ))
            .id();
        mooks.push(e);
    }
    let def = crate::assets::bro_defs::BROS[12].projectile;
    assert_eq!(def.class, "BulletSnakeBroskin");
    assert_eq!(def.max_penetrations, 8);
    let bullet_e = app
        .world_mut()
        .spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: def.life,
                anim_time: 0.0,
                def,
                pierce_left: def.max_penetrations as i32,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(pos.x, pos.y, 0.0),
        ))
        .id();
    app.add_systems(Update, resolve_doodad_hits);
    app.update();
    for e in mooks {
        assert!(app.world().get_entity(e).is_err(), "mook killed by pierce");
    }
    let bullet = app
        .world()
        .get::<Bullet>(bullet_e)
        .expect("bullet survives");
    assert_eq!(bullet.pierce_left, 5);
    assert!(bullet.hit_cooldown > 0.0);
}

#[test]
fn xebro_sword_hitbox_hits_multiple_mooks() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let pos = Vec2::new(200.0, 200.0);
    let mut mooks = vec![];
    for _ in 0..2 {
        let gun = app.world_mut().spawn(()).id();
        let e = app
            .world_mut()
            .spawn((
                Mook {
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    frame: 0,
                    frame_counter: 0.0,
                    gun_frame: 0,
                    fire_timer: 0.0,
                    fire_anim: 0.0,
                    alive: true,
                    gun,
                    stun: 0.0,
                },
                Transform::from_xyz(pos.x, pos.y + 2.0, 0.0),
            ))
            .id();
        mooks.push(e);
    }
    let def = crate::assets::bro_defs::BROS[35].projectile;
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::ZERO,
            life: def.life,
            anim_time: 0.0,
            def,
            pierce_left: def.max_penetrations as i32,
            hit_cooldown: 0.0,
        },
        Transform::from_xyz(pos.x, pos.y, 0.0),
        Sprite::default(),
    ));
    app.add_systems(Update, resolve_doodad_hits);
    app.update();
    for e in mooks {
        assert!(app.world().get_entity(e).is_err(), "sword kills mook");
    }
}

#[test]
fn flashbang_stun_pulse_blinds_nearby_mooks() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let pos = Vec2::new(200.0, 200.0);
    let gun = app.world_mut().spawn(()).id();
    let mook_e = app
        .world_mut()
        .spawn((
            Mook {
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 0.0,
                fire_anim: 0.0,
                alive: true,
                gun,
                stun: 0.0,
            },
            Transform::from_xyz(pos.x, pos.y + 2.0, 0.0),
        ))
        .id();
    app.world_mut()
        .resource_mut::<Messages<crate::player::FlashStun>>()
        .write(crate::player::FlashStun { pos, radius: 48.0 });
    app.add_systems(Update, apply_flash_stun);
    app.update();
    assert_eq!(app.world().get::<Mook>(mook_e).unwrap().stun, 3.0);
}

#[test]
fn freeze_pulse_freezes_mooks_blue() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    app.add_message::<crate::player::FreezePulse>();
    let pos = Vec2::new(200.0, 200.0);
    let gun = app.world_mut().spawn(()).id();
    let mook_e = app
        .world_mut()
        .spawn((
            Mook {
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 0.0,
                fire_anim: 0.0,
                alive: true,
                gun,
                stun: 0.0,
            },
            Sprite::default(),
            Transform::from_xyz(pos.x, pos.y, 0.0),
        ))
        .id();
    app.world_mut()
        .resource_mut::<Messages<crate::player::FreezePulse>>()
        .write(crate::player::FreezePulse { pos, radius: 64.0 });
    app.add_systems(Update, apply_freeze_pulse);
    app.update();
    assert_eq!(app.world().get::<Mook>(mook_e).unwrap().stun, 4.5);
    assert_ne!(
        app.world().get::<Sprite>(mook_e).unwrap().color,
        Color::WHITE,
        "frozen Mook is tinted icy blue"
    );
}

#[test]
fn cutscene_freezes_enemy_bullets() {
    let grid = TerrainGrid {
        width: 10,
        height: 6,
        cells: vec![vec![0; 10]; 6],
        back: vec![vec![0; 10]; 6],
        ..default()
    };
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(CutsceneState {
        active: true,
        timer: 0.0,
        ..default()
    });
    let (player, ptf) = test_player(Vec2::new(64.0, 32.0));
    let pe = app
        .world_mut()
        .spawn((player, ptf, Sprite::default(), PlayerLife::default()))
        .id();
    let be = app
        .world_mut()
        .spawn((
            EnemyBullet {
                vel: Vec2::new(-170.0, 0.0),
                life: 1.0,
            },
            Transform::from_xyz(68.0, 40.0, 0.0),
            Sprite::default(),
        ))
        .id();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_enemy_bullets,
        )
            .chain(),
    );
    app.update();
    assert!(
        !app.world().get::<PlayerLife>(pe).unwrap().dead,
        "frozen hero cannot be killed during a cutscene"
    );
    let btf = app.world().get::<Transform>(be).unwrap();
    assert!((btf.translation.x - 68.0).abs() < 0.01);
}
