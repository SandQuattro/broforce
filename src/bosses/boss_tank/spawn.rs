//! Spawner for `Boss/Boss_Tank` (GR666 / Swiss Army Tank) and its 7 articulated parts.

use bevy::prelude::*;

use super::super::{InteractiveSprites, Z_BOSS_BIG};
use super::ai::raycast_ground_y;
use super::*;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

/// Spawns `Boss/Boss_Tank` at world tile `(col, row)` (`SpawnResource('Boss/Boss_Tank')`).
pub fn spawn_boss_tank(
    commands: &mut Commands,
    sprites: Option<&InteractiveSprites>,
    grid: &TerrainGrid,
    col: i32,
    row: i32,
) -> Entity {
    let pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
    let ground_h = raycast_ground_y(grid, pos.x, pos.y, 500.0).unwrap_or(-200.0);
    let coming_down = pos.y > ground_h + 48.0;
    let start_y = if coming_down && ground_h > -199.0 {
        ground_h
    } else {
        pos.y
    };

    let boss = BossTankBoss {
        pattern: if coming_down {
            BossTankPattern::ComingDown
        } else {
            BossTankPattern::Standing
        },
        pos,
        vel: Vec2::ZERO,
        start_pos: Vec2::new(pos.x, start_y),
        target_pos: pos,
        ground_height: ground_h,
        settled: !coming_down,
        shake_counter: 0.0,
        shake_x: 0.0,
        think_state: -1,
        think_counter: if coming_down { 18.0 } else { 2.0 },
        left_hp: LEFT_SIDE_MAX_HP,
        right_hp: RIGHT_SIDE_MAX_HP,
        center_hp: CENTER_MAX_HP,
        tread_left_hp: TREAD_MAX_HP,
        tread_right_hp: TREAD_MAX_HP,
        center_immortal: true,
        left_hurt: 0.0,
        right_hurt: 0.0,
        center_hurt: 0.0,
        tread_left_hurt: 0.0,
        tread_right_hurt: 0.0,
        drop_sides_pending: false,
        has_sides: true,
        no_sides_y_offset: 0.0,
        no_sides_yi: 0.0,
        rocket_fire_dir: 0,
        rocket_fire_counter: 0.0,
        rocket_fire_index: 0,
        airstrike_offset_side: 1,
        airstrike_offset_amount: 0,
        spawning_mooks: false,
        spawn_mook_counter: 0.0,
        mook_spawn_index: 0,
        thruster_counter: 0.0,
        burn_counter: 0.0,
        flying_check_count: 0,
        x_pos_index: 0,
        current_land_idx: 0,
        min_land_idx: 0,
        exploding_time: 7.0,
        camera_exploding_time: 3.0,
        exploding_counter: 0.0,
        finished: false,
        finished_counter: 2.0,
        victory_triggered: false,
        treads_open: 1.0,
        left_cannon_open: 0.0,
        right_cannon_open: 0.0,
        left_cannon_up: 0.0,
        right_cannon_up: 0.0,
        left_recoil: 0.0,
        right_recoil: 0.0,
        left_cannon_pose: CannonPose::Closed,
        right_cannon_pose: CannonPose::Closed,
        treads_want_open: true,
        rng: 0x666_CAFE,
    };

    let root = commands
        .spawn((
            boss,
            Transform::from_xyz(pos.x, pos.y, Z_BOSS_BIG),
            Visibility::Inherited,
        ))
        .id();

    let img =
        |pick: fn(&InteractiveSprites) -> Handle<Image>| sprites.map(pick).unwrap_or_default();
    let parts = [
        (
            BossTankPartKind::LeftCannon,
            img(|s| s.boss_tank_left_cannon.clone()),
            CANNON_SIZE,
            LEFT_CANNON_REST,
            0.00,
        ),
        (
            BossTankPartKind::RightCannon,
            img(|s| s.boss_tank_right_cannon.clone()),
            CANNON_SIZE,
            RIGHT_CANNON_REST,
            0.01,
        ),
        (
            BossTankPartKind::TreadLeft,
            img(|s| s.boss_tank_tread_left.clone()),
            TREAD_LEFT_SIZE,
            TREAD_LEFT_OPEN,
            0.02,
        ),
        (
            BossTankPartKind::TreadRight,
            img(|s| s.boss_tank_tread_right.clone()),
            TREAD_RIGHT_SIZE,
            TREAD_RIGHT_OPEN,
            0.03,
        ),
        (
            BossTankPartKind::LeftSide,
            img(|s| s.boss_tank_left_side.clone()),
            LEFT_SIDE_SIZE,
            LEFT_SIDE_POS,
            0.04,
        ),
        (
            BossTankPartKind::RightSide,
            img(|s| s.boss_tank_right_side.clone()),
            RIGHT_SIDE_SIZE,
            RIGHT_SIDE_POS,
            0.05,
        ),
        (
            BossTankPartKind::Center,
            img(|s| s.boss_tank_center.clone()),
            CENTER_SIZE,
            CENTER_POS,
            0.06,
        ),
    ];
    for (kind, image, size, local, z_off) in parts {
        commands.spawn((
            BossTankPart {
                owner: root,
                kind,
                frame_w: size.x,
                frame_h: size.y,
            },
            Sprite {
                image,
                rect: Some(Rect::new(0.0, 0.0, size.x, size.y)),
                custom_size: Some(size),
                ..default()
            },
            Transform::from_xyz(local.x, local.y, z_off),
            Visibility::Inherited,
            ChildOf(root),
        ));
    }
    root
}
