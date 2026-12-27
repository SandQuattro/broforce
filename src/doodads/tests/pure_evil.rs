//! Satan.

use std::time::Duration;

use bevy::prelude::*;

use super::{advance_app, real_level, spawn_world};
use crate::audio::Sfx;
use crate::doodads::corpses::{MookCorpse, update_mook_corpses};
use crate::doodads::enemy_bullets::EnemyBullet;
use crate::doodads::explosions::apply_explosions;
use crate::doodads::ground_top_at;
use crate::doodads::mooks::{Mook, MookExtra, update_mooks};
use crate::doodads::pure_evil::{PureEvil, SatanAi, update_pure_evil};
use crate::parallax::TILE;
use crate::player::{Action, Player, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;

#[test]
fn pure_evil_stands_on_ground_with_prefab_32px_sprite() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    let (y, size) = {
        let mut q = app.world_mut().query::<(&PureEvil, &Transform, &Sprite)>();
        let (_, tf, sprite) = q.single(app.world()).unwrap();
        (tf.translation.y, sprite.custom_size)
    };
    let expected_ground = {
        let grid = app.world().resource::<TerrainGrid>();
        ground_top_at(grid, Vec2::new(50.0 * TILE, 27.0 * TILE))
    };
    assert_eq!(size, Some(Vec2::splat(32.0)), "original SpriteSM 32x32");
    assert_eq!(
        y,
        expected_ground + SPRITE_OFFSET_Y,
        "Satan::Start snaps to CalculateGroundHeight (ground={expected_ground})"
    );
}

#[test]
fn mook_panic_burning_corpse_and_satan_boss_fight_behaviors() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    app.add_message::<VfxEvent>();
    app.add_message::<Sfx>();
    advance_app(&mut app);
    app.add_systems(
        Update,
        (
            apply_explosions,
            update_mooks,
            update_mook_corpses,
            update_pure_evil,
        )
            .chain(),
    );

    // 1. Blast near an existing Mook panics/ignites it (outside lethal radius)
    // and a direct blast kills another Mook and launches a flying MookCorpse!
    let mook_pos = app
        .world_mut()
        .query::<(&Mook, &Transform)>()
        .iter(app.world())
        .next()
        .expect("Level1a has Mooks")
        .1
        .translation
        .truncate();
    app.world_mut()
        .resource_mut::<Messages<crate::player::Explosion>>()
        .write(crate::player::Explosion {
            pos: mook_pos + Vec2::new(56.0, 0.0),
            radius: 44.0,
            damage: 25,
        });
    app.update();
    let panicked = app
        .world_mut()
        .query::<&MookExtra>()
        .iter(app.world())
        .any(|ex| ex.panic > 0.0 && ex.burning > 0.0);
    assert!(panicked, "nearby blast panics and ignites Mook");

    // Direct blast on a Mook spawns a physics MookCorpse.
    app.world_mut()
        .resource_mut::<Messages<crate::player::Explosion>>()
        .write(crate::player::Explosion {
            pos: mook_pos,
            radius: 48.0,
            damage: 25,
        });
    app.update();
    assert!(
        app.world_mut()
            .query::<&MookCorpse>()
            .iter(app.world())
            .count()
            >= 1,
        "fatal blast launches a physics MookCorpse"
    );

    // 2. Authentic `Satan` + `SatanAI` behavior (`Satan.cs` + `SatanAI.cs`):
    // place hero near Satan on the roof -> Satan stops and laughs maniacally
    // (cols 17..20) WITHOUT firing any `EnemyBullet`, panics/flees on hit,
    // and plays his 22-frame dramatic death disintegration (`cols 25..45`)!
    let (evil_e, evil_pos) = app
        .world_mut()
        .query::<(Entity, &PureEvil, &Transform)>()
        .iter(app.world())
        .next()
        .map(|(e, _, tf)| (e, tf.translation.truncate()))
        .expect("Level1a has Satan");
    app.world_mut().spawn((
        Player {
            spawn: evil_pos - Vec2::new(90.0, 0.0),
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: true,
            ducking: false,
            on_ladder: false,
            wall_dir: 0,
            action: Action::Idle,
            frame: 0,
            frame_counter: 0.0,
            frame_rate: 0.0667,
            coyote: 0.0,
            jump_buffer: 0.0,
            jump_hold: 0.0,
            fire_counter: 0.0,
            was_fire: false,
            gun_frame: 0,
            gun_counter: 0.0,
            knife_hand: 0,
            last_knife_stab_y: 0.0,
            special_ammo: 3,
            using_special: false,
            special_thrown: false,
        },
        Transform::from_xyz(evil_pos.x - 90.0, evil_pos.y, 0.0),
    ));
    for _ in 0..8 {
        app.update();
    }
    assert!(
        app.world().get::<SatanAi>(evil_e).unwrap().using_special,
        "SatanAI intercepts Fire into maniacal laugh (special1)"
    );
    assert_eq!(
        app.world_mut()
            .query::<&EnemyBullet>()
            .iter(app.world())
            .count(),
        0,
        "Satan is unarmed (`UseFire() {{}}`) and fires zero bullets"
    );
    // Trigger `AnimateDeath` and advance through all 22 soul-disintegration frames.
    app.world_mut().get_mut::<PureEvil>(evil_e).unwrap().alive = false;
    for _ in 0..110 {
        app.update();
    }
    assert!(
        app.world().get_entity(evil_e).is_err(),
        "Satan despawns cleanly after his 22-frame AnimateDeath sequence"
    );
}

#[test]
fn a_running_satan_kicks_dust_on_every_second_frame() {
    let mut grid = TerrainGrid {
        width: 60,
        height: 8,
        cells: vec![vec![0; 60]; 8],
        back: vec![vec![0; 60]; 8],
        ..default()
    };
    grid.cells[0].fill(1);
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.world_mut().spawn((
        PureEvil {
            health: 1,
            alive: true,
            vel_y: 0.0,
            anim_counter: 0.0,
        },
        SatanAi {
            panic_timer: 5.0,
            flee_dir: 1.0,
            fade_in_frames: 0,
            ..SatanAi::new(300.0)
        },
        Transform::from_xyz(300.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
        Sprite::default(),
    ));
    app.add_systems(Update, update_pure_evil);
    let mut dust = 0;
    for _ in 0..60 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        dust += app
            .world_mut()
            .resource_mut::<Messages<VfxEvent>>()
            .drain()
            .filter(|ev| matches!(ev, VfxEvent::Dust { .. }))
            .count();
    }
    // 0.044455 s per frame: about 11 puffs per second.
    assert!((10..=12).contains(&dust), "dust={dust}");
}
