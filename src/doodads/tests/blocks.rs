//! Barrels, tanks, crates, fire, and blasts.

use std::time::Duration;

use bevy::prelude::*;

use super::{count, real_level, spawn_world, test_player};
use crate::audio::Sfx;
use crate::doodads::Z_ENEMY;
use crate::doodads::barrels::{
    PropaneRocket, update_lit_barrels, update_propane_rockets, update_rolling_barrels,
};
use crate::doodads::enemy_bullets::update_enemy_bullets;
use crate::doodads::explosions::{apply_explosions, throw_heroes_up};
use crate::doodads::falling_blocks::update_falling_blocks;
use crate::doodads::fire::{FirePatch, burn_units, update_fire_patches};
use crate::doodads::mooks::{Mook, MookExtra};
use crate::parallax::TILE;
use crate::player::{Bullet, Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;

#[test]
fn explosion_carves_real_level_terrain() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let center = {
        let grid = app.world().resource::<TerrainGrid>();
        let col = 30i32;
        let mut row = None;
        for y in 0..grid.height as i32 {
            if grid.is_solid(col, y) && !grid.is_solid(col, y + 1) {
                row = Some(y);
                break;
            }
        }
        Vec2::new(col as f32 * TILE, row.unwrap() as f32 * TILE)
    };
    app.world_mut()
        .resource_mut::<Messages<crate::player::Explosion>>()
        .write(crate::player::Explosion {
            pos: center,
            radius: 20.0,
            damage: 25,
            ..default()
        });
    let hp = crate::terrain::TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(hp);
    app.add_systems(Update, apply_explosions);
    app.update();
    let grid = app.world().resource::<TerrainGrid>();
    assert_eq!(grid.raw(30, (center.y / TILE) as i32), 0, "dirt carved");
    assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
}

/// Real bullet/fuse/rocket systems around one block at cell `(4, 1)`, with
/// one Rambro bullet flying right at height `bullet_y`.
fn shot_block_app(raw: u8, bullet_y: f32) -> App {
    let mut grid = TerrainGrid {
        width: 8,
        height: 40,
        cells: vec![vec![0; 8]; 40],
        back: vec![vec![0; 8]; 40],
        ..default()
    };
    grid.cells[1][4] = raw;
    let mut app = App::new();
    app.add_message::<crate::player::Explosion>();
    app.add_message::<crate::player::FlashStun>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(crate::terrain::TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::new(400.0, 0.0),
            life: 0.45,
            anim_time: 0.0,
            def: crate::assets::bro_defs::BROS[0].projectile,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Sprite::default(),
        Transform::from_xyz(40.0, bullet_y, 0.0),
    ));
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::player::update_bullets,
            update_lit_barrels,
            crate::player::update_barrel_explosions,
            update_propane_rockets,
        )
            .chain(),
    );
    app
}

#[test]
fn a_bullet_lights_the_barrel() {
    let mut app = shot_block_app(16, 16.0);
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 16);
    assert_eq!(app.world().resource::<TerrainGrid>().lit_barrels.len(), 1);
    let mut booms = 0;
    for _ in 0..12 {
        app.update();
        let mut all = app
            .world_mut()
            .resource_mut::<Messages<crate::player::Explosion>>();
        booms += all.drain().count();
    }
    assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 0);
    assert_eq!(booms, 1);
}

/// Runs up to `frames` frames and reports whether anything exploded.
fn explodes_within(app: &mut App, frames: usize) -> bool {
    (0..frames).any(|_| {
        app.update();
        !app.world()
            .resource::<Messages<crate::player::Explosion>>()
            .is_empty()
    })
}

#[test]
fn shot_propane_tank_burns_launches_and_explodes() {
    // The tank is two cells tall: hits on both halves must light it.
    for bullet_y in [16.0, 32.0] {
        let mut app = shot_block_app(17, bullet_y);
        // Checked right after the first contact, before any ricochet.
        assert!(!explodes_within(&mut app, 5));
        let grid = app.world().resource::<TerrainGrid>();
        assert!(grid.lit_barrels.contains_key(&(4, 1)), "y={bullet_y}");
        assert!(!explodes_within(&mut app, 25));
        assert_eq!(
            app.world().resource::<TerrainGrid>().raw(4, 1),
            17,
            "a lit tank stays in place while it burns (y={bullet_y})"
        );
        assert_eq!(count::<PropaneRocket>(&mut app), 0);

        assert!(!explodes_within(&mut app, 40));
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 0);
        assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
        assert_eq!(
            count::<PropaneRocket>(&mut app),
            1,
            "the tank must launch after its 1 s fuse (y={bullet_y})"
        );
        assert!(explodes_within(&mut app, 90), "y={bullet_y}");
    }
}

#[test]
fn a_barrel_rolled_as_propane_becomes_a_two_cell_tank() {
    let Some(mut level) = real_level() else {
        return;
    };
    for row in &mut level.raw_terrain {
        row[0] = 0;
    }
    // Column 0 makes the propane roll 0, below any chance.
    level.meta.propane_prob = 0.4;
    level.raw_terrain[1][0] = 16;
    let mut grid = TerrainGrid::from_level(&level);
    assert_eq!(grid.raw(0, 1), 17);
    assert!(grid.is_solid(0, 2));
    // A hit on the empty cell above the base lights the tank.
    let mut hp = crate::terrain::TerrainHealth::from_grid(&grid);
    let hit = crate::terrain::damage_terrain_cell(&mut grid, &mut hp, 0, 2, 1);
    assert_eq!(hit, crate::terrain::CellDamageResult::IgnitedBarrel);
    assert!(grid.lit_barrels.contains_key(&(0, 1)));
    // The fuse goes with the cell.
    grid.collapse_cell(0, 1);
    assert!(grid.lit_barrels.is_empty());
}

/// A tank at `(3, 5)` on a ledge that ends after column `ledge_end`, above
/// a floor in row 0, with the hero pushing it right.
fn pushed_tank_app(ledge_end: usize) -> App {
    let mut grid = TerrainGrid {
        width: 10,
        height: 40,
        cells: vec![vec![0; 10]; 40],
        back: vec![vec![0; 10]; 40],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[4][1..=ledge_end].fill(1);
    grid.cells[5][3] = 17;
    let mut app = App::new();
    app.add_message::<crate::player::Explosion>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(crate::terrain::TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(crate::terrain::BarrelPushState::default());
    app.insert_resource(crate::input::PlayerInput {
        move_x: 1.0,
        ..Default::default()
    });
    let (mut player, ptf) = test_player(Vec2::new(35.0, 72.0));
    player.grounded = true;
    app.world_mut()
        .spawn((player, ptf, Sprite::default(), PlayerLife::default()));
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_rolling_barrels,
            update_lit_barrels,
        )
            .chain(),
    );
    app
}

/// Frames until `done`, with nothing blowing up or burning on the way.
fn frames_until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) -> usize {
    for frame in 0..240 {
        if done(app) {
            return frame;
        }
        assert!(!explodes_within(app, 1), "exploded before {what}");
        assert_eq!(count::<FirePatch>(app), 0);
    }
    panic!("never: {what}");
}

#[test]
fn a_tank_falling_off_a_ledge_burns_where_it_lands_and_launches() {
    let mut app = pushed_tank_app(3);
    frames_until(&mut app, "landing", |app| {
        let mut barrels = app.world_mut().query::<&crate::terrain::RollingBarrel>();
        barrels
            .iter(app.world())
            .any(|b| b.phase == crate::terrain::BarrelPhase::Landed)
    });
    frames_until(&mut app, "launch", |app| count::<PropaneRocket>(app) == 1);
    assert_eq!(count::<crate::terrain::RollingBarrel>(&mut app), 0);
}

#[test]
fn a_tank_rolled_onto_firm_ground_lights_up_and_cannot_be_pushed_again() {
    let mut app = pushed_tank_app(8);
    let settled = |app: &mut App| app.world().resource::<TerrainGrid>().raw(4, 5) == 17;
    frames_until(&mut app, "settling", settled);
    let grid = app.world().resource::<TerrainGrid>();
    assert!(grid.lit_barrels.contains_key(&(4, 5)));
    // Up against the burning tank.
    let mut players = app.world_mut().query::<(&Player, &mut Transform)>();
    for (_, mut tf) in players.iter_mut(app.world_mut()) {
        tf.translation.x = 51.0;
    }
    let burning = frames_until(&mut app, "launch", |app| count::<PropaneRocket>(app) == 1);
    assert!((55..=62).contains(&burning), "{burning} frames");
    assert_eq!(count::<crate::terrain::RollingBarrel>(&mut app), 0);
}

#[test]
fn shot_exploding_flesh_never_vanishes_silently() {
    let mut app = shot_block_app(37, 16.0);
    assert!(explodes_within(&mut app, 80));
    assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 0);
    assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
}

#[test]
fn falling_crate_crushes_mook_into_gibs_and_shatters_on_floor() {
    let mut grid = TerrainGrid {
        width: 8,
        height: 8,
        cells: vec![vec![0; 8]; 8],
        back: vec![vec![0; 8]; 8],
        ..default()
    };
    grid.cells[0].fill(1);
    let mut app = App::new();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.add_systems(Update, update_falling_blocks);

    // Mook standing on floor at col=3 (x=48, y=14), FallingBlock overhead at y=44.
    let gun = app.world_mut().spawn_empty().id();
    app.world_mut().spawn((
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
        Transform::from_xyz(48.0, 14.0, 0.0),
    ));
    app.world_mut().spawn((
        crate::terrain::FallingBlock {
            vel_y: -40.0,
            raw: 18,
            variant: 0,
            home: (3, 3),
        },
        Transform::from_xyz(48.0, 44.0, 0.0),
    ));

    let mut got_gib = false;
    for _ in 0..25 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
        for ev in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
            if matches!(ev, VfxEvent::Gibs { crushed: true, .. }) {
                got_gib = true;
            }
        }
    }
    assert!(got_gib, "falling crate tears Mook apart");
    assert_eq!(count::<Mook>(&mut app), 0, "crushed Mook despawned");
    assert_eq!(
        count::<crate::terrain::FallingBlock>(&mut app),
        0,
        "falling block shattered on floor impact"
    );
}

#[test]
fn fire_patch_ignites_mook_burns_wood_and_spreads_to_neighbors() {
    let mut grid = TerrainGrid {
        width: 8,
        height: 6,
        cells: vec![vec![0; 8]; 6],
        back: vec![vec![0; 8]; 6],
        ..default()
    };
    grid.cells[1][1..7].fill(4); // flammable wooden bridge planks
    let hp = crate::terrain::TerrainHealth::from_grid(&grid);
    let mut app = App::new();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.add_systems(Update, (update_fire_patches, burn_units).chain());

    let gun = app.world_mut().spawn_empty().id();
    let me = app
        .world_mut()
        .spawn((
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
            MookExtra::default(),
            Transform::from_xyz(48.0, 26.0, 0.0),
        ))
        .id();
    app.world_mut()
        .spawn((FirePatch::new(3.0, 2), Transform::from_xyz(48.0, 26.0, 0.0)));

    for _ in 0..90 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
    }
    let ex = app.world().get::<MookExtra>(me).unwrap();
    assert!(
        ex.burning > 0.0 && ex.panic_dir != 0.0,
        "FirePatch ignites Mook into burning panic ({ex:?})"
    );
    assert!(
        count::<FirePatch>(&mut app) >= 2,
        "FirePatch spreads to adjacent flammable bridge planks"
    );
    assert!(
        app.world().resource::<crate::terrain::TerrainDirty>().0,
        "FirePatch burns through wooden bridge plank underneath"
    );
}

#[test]
fn barrel_rolls_when_pushed_falls_down_ladder_and_explodes_on_landing() {
    // Layout (10x8 grid):
    // - Row 0: solid floor everywhere (cols 0..10).
    // - Row 4: elevated platform on cols 1..=4, ladder shaft at col 5 (rows 1..=4).
    // - Standing oil barrel (raw=16, variant=1) at (3, 5).
    // - Mook standing on row 0 floor at col 5 (underneath the ladder shaft!).
    let mut grid = TerrainGrid {
        width: 10,
        height: 8,
        cells: vec![vec![0; 10]; 8],
        back: vec![vec![0; 10]; 8],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[4][1..=4].fill(1);
    for row in &mut grid.cells[1..=4] {
        row[5] = 6; // ladder shaft at col 5
    }
    grid.cells[5][3] = 16; // barrel at (3, 5)
    // oil barrel variant
    let (variant, turns) = (1, 0);
    grid.rolled
        .insert((3, 5), crate::terrain::Rolled { variant, turns });

    let mut app = App::new();
    let hp = crate::terrain::TerrainHealth::from_grid(&grid);
    app.add_message::<crate::player::Explosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(crate::terrain::BarrelPushState::default());
    app.insert_resource(crate::vfx::CameraShake::default());
    app.insert_resource(crate::input::PlayerInput {
        move_x: 1.0,
        ..Default::default()
    });

    // Hero standing on row 4 platform (feet.y = 4*16 + 8 = 72) pushing right against (3, 5)
    // Left face of col 3 is x = 48 - 8 = 40; hero stops at x = 40 - 5 = 35.
    let (mut player, ptf) = test_player(Vec2::new(35.0, 72.0));
    player.grounded = true;
    let pe = app
        .world_mut()
        .spawn((player, ptf, Sprite::default(), PlayerLife::default()))
        .id();

    // Mook standing on row 0 floor at col 5 (x = 80, feet.y = 8).
    let gun = app.world_mut().spawn_empty().id();
    let me = app
        .world_mut()
        .spawn((
            Mook {
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                alive: true,
                stun: 0.0,
                gun,
            },
            Sprite::default(),
            Transform::from_xyz(5.0 * TILE, 8.0 + SPRITE_OFFSET_Y, Z_ENEMY),
        ))
        .id();

    app.add_systems(
        Update,
        (
            update_rolling_barrels,
            crate::player::update_barrel_explosions,
        )
            .chain(),
    );

    // 1) Push barrel from (3, 5) right onto supported cell (4, 5).
    let mut saw_rolling = false;
    for _ in 0..35 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        if count::<crate::terrain::RollingBarrel>(&mut app) > 0 {
            saw_rolling = true;
        }
        if app.world().resource::<TerrainGrid>().raw(4, 5) == 16 {
            break;
        }
    }
    assert!(saw_rolling, "pushing barrel must spawn RollingBarrel");
    {
        let g = app.world().resource::<TerrainGrid>();
        assert_eq!(g.raw(3, 5), 0, "original barrel cell cleared");
        assert_eq!(g.raw(4, 5), 16, "barrel settled into (4, 5)");
        assert_eq!(
            crate::terrain::barrel_variant_at(g, 4, 5),
            1,
            "rolled barrel must preserve its variant"
        );
    }
    assert_eq!(
        count::<crate::terrain::RollingBarrel>(&mut app),
        0,
        "settled barrel despawns its RollingBarrel entity"
    );

    // 2) Move hero up to push the barrel from (4, 5) onto ladder shaft col 5!
    app.world_mut()
        .get_mut::<Transform>(pe)
        .unwrap()
        .translation
        .x = 51.0;
    let mut saw_falling = false;
    let mut saw_explosion = false;
    for _ in 0..90 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        {
            let mut q = app.world_mut().query::<&crate::terrain::RollingBarrel>();
            for b in q.iter(app.world()) {
                if b.phase == crate::terrain::BarrelPhase::Falling {
                    saw_falling = true;
                }
            }
        }
        let booms: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<crate::player::Explosion>>()
            .drain()
            .collect();
        if !booms.is_empty() {
            saw_explosion = true;
            break;
        }
    }
    assert!(
        saw_falling,
        "barrel rolled onto ladder shaft (raw=6) must transition to BarrelPhase::Falling"
    );
    assert!(
        saw_explosion,
        "falling barrel must explode upon hitting solid floor at row 0"
    );
    assert_eq!(
        count::<crate::terrain::RollingBarrel>(&mut app),
        0,
        "exploded barrel must despawn"
    );
    assert_eq!(
        app.world().resource::<TerrainGrid>().raw(5, 5),
        0,
        "barrel must NOT settle on top of the ladder"
    );
    assert!(
        app.world().get_entity(me).is_err(),
        "falling barrel must crush the Mook standing at the bottom of the ladder"
    );
    assert!(
        count::<FirePatch>(&mut app) >= 1,
        "oil barrel (variant=1) must spawn a FirePatch on impact detonation"
    );
}

#[test]
fn barrel_explosion_kills_player_while_own_explosion_only_knocks_self() {
    let mut grid = TerrainGrid {
        width: 10,
        height: 6,
        cells: vec![vec![0; 10]; 6],
        back: vec![vec![0; 10]; 6],
        ..default()
    };
    grid.cells[0].fill(1);

    // 1) Own Explosion (rocket/grenade) knocks the hero upward & away without killing!
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid.clone());
    app.insert_resource(crate::player::ActiveSpecialBuffs::default());
    app.add_message::<crate::player::Explosion>();
    app.add_message::<crate::player::EnemyExplosion>();
    let (player, ptf) = test_player(Vec2::new(64.0, 8.0));
    let pe = app
        .world_mut()
        .spawn((
            player,
            ptf,
            Sprite::default(),
            PlayerLife {
                dead: false,
                timer: 0.0,
                invuln: 0.0,
                hit_applied: false,
            },
        ))
        .id();
    app.add_systems(Update, (update_enemy_bullets, throw_heroes_up).chain());
    app.world_mut()
        .resource_mut::<Messages<crate::player::Explosion>>()
        .write(crate::player::Explosion {
            pos: Vec2::new(50.0, 8.0),
            radius: 48.0,
            damage: 25,
            units: crate::player::UnitBlast::new(48.0, 48.0, 400.0, 300.0),
        });
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f64(1.0 / 60.0));
    app.update();
    assert!(
        !app.world().get::<PlayerLife>(pe).unwrap().dead,
        "player's own explosion must NOT kill hero in Campaign (`DoesPlayerNumDamage`)"
    );
    let p = app.world().get::<Player>(pe).unwrap();
    assert!(
        p.vel.x > 30.0 && p.vel.y > 150.0,
        "player's own explosion must launch hero via knockSelf (vel={:?})",
        p.vel
    );

    // 2) BarrelExplosion emits EnemyExplosion (`BarrelBlock.cs:131`) and kills hero in range!
    let mut app2 = App::new();
    app2.insert_resource(Time::<()>::default());
    app2.insert_resource(grid);
    app2.insert_resource(crate::player::ActiveSpecialBuffs::default());
    app2.add_message::<crate::player::Explosion>();
    app2.add_message::<crate::player::EnemyExplosion>();
    app2.add_message::<VfxEvent>();
    let (player2, ptf2) = test_player(Vec2::new(64.0, 8.0));
    let pe2 = app2
        .world_mut()
        .spawn((
            player2,
            ptf2,
            Sprite::default(),
            PlayerLife {
                dead: false,
                timer: 0.0,
                invuln: 0.0,
                hit_applied: false,
            },
        ))
        .id();
    app2.world_mut().spawn((
        crate::player::BarrelExplosion { variant: 0 },
        Transform::from_xyz(52.0, 8.0, 0.0),
    ));
    app2.add_systems(
        Update,
        (
            crate::player::update_barrel_explosions,
            update_enemy_bullets,
        )
            .chain(),
    );
    app2.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f64(1.0 / 60.0));
    app2.update();
    assert!(
        app2.world().get::<PlayerLife>(pe2).unwrap().dead,
        "exploding barrel within range must kill vulnerable hero (`BarrelBlock.cs:131`)"
    );
}
