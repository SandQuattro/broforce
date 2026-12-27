//! Checkpoints and their flags.

use bevy::prelude::*;

use super::{advance_app, real_level, spawn_world, test_player};
use crate::doodads::checkpoints::{Checkpoint, update_checkpoint_flags, update_checkpoints};
use crate::doodads::feet_of;
use crate::doodads::hits::resolve_doodad_hits;
use crate::doodads::mooks::Mook;
use crate::doodads::pure_evil::PureEvil;
use crate::extraction::ExtractionState;
use crate::parallax::TILE;
use crate::player::{Bullet, Player, SPRITE_OFFSET_Y};

#[test]
fn checkpoint_activates_and_plays_flag_raise() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    // Checkpoint at doodad (27, 22) = world (432, 352); feet on the ground.
    let cp_cell = Vec2::new(27.0 * TILE, 22.0 * TILE);
    let (player, tf) = test_player(Vec2::new(cp_cell.x, cp_cell.y - 8.0));
    let player_entity = app.world_mut().spawn((player, tf, Sprite::default())).id();
    advance_app(&mut app);
    app.add_systems(
        Update,
        (update_checkpoints, update_checkpoint_flags).chain(),
    );
    app.update();

    let mut cp_q = app.world_mut().query::<&Checkpoint>();
    let cp = cp_q.iter(app.world()).find(|c| c.cell == cp_cell).unwrap();
    assert!(cp.activated, "checkpoint activated on proximity");
    let flag = cp.flag;
    let mut flag_q = app.world_mut().query::<(&Visibility, &Transform)>();
    let (vis, before) = flag_q.get(app.world(), flag).unwrap();
    assert_eq!(*vis, Visibility::Inherited, "flag becomes visible");
    let before_y = before.translation.y;
    let mut player_q = app.world_mut().query::<&Player>();
    assert_eq!(
        player_q.get(app.world(), player_entity).unwrap().spawn,
        cp_cell + Vec2::new(8.0, 16.0)
    );

    for _ in 0..30 {
        app.update();
    }
    let (_, after) = flag_q.get(app.world(), flag).unwrap();
    assert!(
        after.translation.y > before_y + 20.0,
        "flag rises (before={before_y}, after={})",
        after.translation.y
    );
}

#[test]
fn final_checkpoint_calls_extraction_helicopter_and_emits_sfx() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    app.add_message::<crate::audio::Sfx>();
    app.insert_resource(ExtractionState::default());

    let evil_pos = {
        let mut q = app.world_mut().query::<(&PureEvil, &Transform)>();
        q.single(app.world()).unwrap().1.translation.truncate()
    };
    let mook_positions: Vec<Vec2> = {
        let mut q = app.world_mut().query::<(&Mook, &Transform)>();
        q.iter(app.world())
            .map(|(_, tf)| feet_of(tf, SPRITE_OFFSET_Y) + Vec2::new(0.0, 7.0))
            .collect()
    };
    let final_cp = Vec2::new(49.0 * TILE, 27.0 * TILE);
    let (player, ptf) = test_player(Vec2::new(final_cp.x, final_cp.y - 8.0));
    app.world_mut().spawn((player, ptf, Sprite::default()));
    // Clear Satan and guarding mooks so the final checkpoint unlocks.
    let mut pdef = crate::assets::bro_defs::BROS[0].projectile;
    pdef.damage = 10;
    for target in std::iter::once(evil_pos).chain(mook_positions) {
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: 1.0,
                anim_time: 0.0,
                def: pdef,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(target.x, target.y, 0.0),
        ));
    }
    advance_app(&mut app);
    app.add_systems(Update, (resolve_doodad_hits, update_checkpoints).chain());
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<ExtractionState>().phase,
        crate::extraction::ExtractionPhase::Approaching,
        "activating the final checkpoint summons the extraction helicopter"
    );
    let sfx: Vec<_> = app
        .world_mut()
        .resource_mut::<Messages<crate::audio::Sfx>>()
        .drain()
        .collect();
    assert!(sfx.contains(&crate::audio::Sfx::SatanDeath));
    assert!(sfx.contains(&crate::audio::Sfx::GibSplat));
    assert!(sfx.contains(&crate::audio::Sfx::Checkpoint));
}
