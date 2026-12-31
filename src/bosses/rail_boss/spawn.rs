//! Spawners for `Expendabros Boss Rail Vertical` track segments and `Vertical Boss Machine`.

use bevy::prelude::*;

use super::super::InteractiveSprites;
use super::layout_specs::{BATTERY_SPECS, BG_SPECS, BgTex, SAW_SPECS, SHEATHED_SPECS};
use super::solid_specs::SOLID_SPECS;
use super::state::{
    AttachedSaw, BatteryState, BossRailSegment, RailBoss, RailBossVisual, SheathedPieceState,
    SolidPieceState, battery_frame_rect, rect_from_llp, sheathed_frame_rect,
};
use super::{
    BATTERY_THINK_RATE, MOVER_SPEED_MAX, MOVER_STAY_Y_MAX, WEAK_SPOT_LOCAL, WEAK_SPOT_MAX_HP,
    WEAK_TV_LOCAL, Z_BOSS_BATTERY_BASE, Z_BOSS_BG_BASE, Z_BOSS_SAW_BASE, Z_BOSS_SOLID_BASE,
    Z_BOSS_WEAK_SPOT, Z_BOSS_WEAK_TV, Z_RAIL_TRACK,
};
use crate::parallax::TILE;
use crate::saw_blade::mount_attached_blade;

/// Spawns `Expendabros Boss Rail Vertical` (`DoodadType.ExpendabrosBoss = 49`, `var = 4`).
pub fn spawn_rail_segment(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    cell: (i32, i32),
    seq: u32,
) {
    let pos = Vec2::new(cell.0 as f32 * TILE, cell.1 as f32 * TILE + 8.0);
    let z = Z_RAIL_TRACK + seq as f32 * 0.002;
    commands.spawn((
        BossRailSegment { cell },
        Sprite {
            image: sprites.boss_rail_vertical.clone(),
            custom_size: Some(Vec2::new(64.0, 256.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, z),
    ));
}

/// Spawns `Vertical Boss Machine` (`DoodadType.ExperimentalTerrainBoss = 54`, `var = 0`).
pub fn spawn(commands: &mut Commands, sprites: &InteractiveSprites, pos: Vec2) -> Entity {
    let root = commands
        .spawn((
            Transform::from_xyz(pos.x, pos.y, 0.0),
            Visibility::Inherited,
        ))
        .id();

    let mut screen_sprite = Entity::PLACEHOLDER;
    let mut rail_wheels = [Entity::PLACEHOLDER; 2];
    let mut wheel_idx = 0usize;

    for (i, bg) in BG_SPECS.iter().enumerate() {
        let (image, rect) = match bg.tex {
            BgTex::Blocks => (
                sprites.rail_boss_blocks.clone(),
                rect_from_llp(bg.llx, bg.lly, bg.pw, bg.ph),
            ),
            BgTex::Screen => (
                sprites.rail_boss_screen.clone(),
                Rect::new(0.0, 0.0, 32.0, 16.0),
            ),
            BgTex::RailCircle => (
                sprites.boss_rail_circles.clone(),
                Rect::new(0.0, 0.0, 32.0, 32.0),
            ),
        };
        // Higher Unity `depth` = further back.
        let z = Z_BOSS_BG_BASE + (12.0 - bg.depth) * 0.5 + i as f32 * 0.002;
        let e = commands
            .spawn((
                RailBossVisual,
                Sprite {
                    image,
                    rect: Some(rect),
                    custom_size: Some(Vec2::new(bg.w, bg.h)),
                    ..default()
                },
                Transform::from_xyz(bg.x, bg.y, z),
                ChildOf(root),
            ))
            .id();
        match bg.tex {
            BgTex::Screen => screen_sprite = e,
            BgTex::RailCircle if wheel_idx < 2 => {
                rail_wheels[wheel_idx] = e;
                wheel_idx += 1;
            }
            _ => {}
        }
    }

    let weak_sprite = commands
        .spawn((
            RailBossVisual,
            Sprite {
                image: sprites.rail_boss_blocks.clone(),
                rect: Some(rect_from_llp(62.0, 208.0, 40.0, 32.0)),
                custom_size: Some(Vec2::new(40.0, 32.0)),
                ..default()
            },
            Transform::from_xyz(WEAK_SPOT_LOCAL.x, WEAK_SPOT_LOCAL.y, Z_BOSS_WEAK_SPOT),
            ChildOf(root),
        ))
        .id();

    let weak_tv_sprite = commands
        .spawn((
            RailBossVisual,
            Sprite {
                image: sprites.rail_boss_brovil_tv.clone(),
                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                custom_size: Some(Vec2::new(36.0, 32.0)),
                ..default()
            },
            Transform::from_xyz(WEAK_TV_LOCAL.x, WEAK_TV_LOCAL.y, Z_BOSS_WEAK_TV),
            ChildOf(root),
        ))
        .id();

    let mut solids = Vec::with_capacity(SOLID_SPECS.len());
    for (i, s) in SOLID_SPECS.iter().enumerate() {
        let z = Z_BOSS_SOLID_BASE + i as f32 * 0.002;
        let sprite = commands
            .spawn((
                RailBossVisual,
                Sprite {
                    image: sprites.rail_boss_blocks.clone(),
                    rect: Some(rect_from_llp(s.llx, s.lly, s.pw, s.ph)),
                    custom_size: Some(Vec2::new(s.w, s.h)),
                    flip_x: s.flip_x,
                    ..default()
                },
                Transform::from_xyz(s.x + s.off_x, s.y, z),
                ChildOf(root),
            ))
            .id();
        solids.push(SolidPieceState {
            spec_idx: i,
            hp: s.hp,
            dead: false,
            hurt: 0.0,
            delayed_death: None,
            sprite,
        });
    }

    let mut sheathed = Vec::with_capacity(SHEATHED_SPECS.len());
    for (i, s) in SHEATHED_SPECS.iter().enumerate() {
        let z = Z_BOSS_SOLID_BASE + 0.5 + i as f32 * 0.002;
        let sprite = commands
            .spawn((
                RailBossVisual,
                Sprite {
                    image: sprites.rail_boss_sheathed.clone(),
                    rect: Some(sheathed_frame_rect(7)),
                    custom_size: Some(Vec2::splat(16.0)),
                    flip_x: s.flip_x,
                    ..default()
                },
                Transform::from_xyz(s.x, s.y, z),
                ChildOf(root),
            ))
            .id();
        sheathed.push(SheathedPieceState {
            spec_idx: i,
            hp: s.hp,
            dead: false,
            hurt: 0.0,
            indestructible: true,
            trigger_count: 0,
            unsheath_delay: 0.0,
            unsheath_frames: 0,
            unsheath_counter: 0.0,
            sprite,
        });
    }

    let mut batteries = Vec::with_capacity(BATTERY_SPECS.len());
    for (i, s) in BATTERY_SPECS.iter().enumerate() {
        let z = Z_BOSS_BATTERY_BASE + i as f32 * 0.01;
        let init_frame = if s.sheathed { 29 } else { 0 };
        let sprite_x = s.x + s.facing * 8.0;
        let sprite = commands
            .spawn((
                RailBossVisual,
                Sprite {
                    image: sprites.rail_boss_rocket_battery.clone(),
                    rect: Some(battery_frame_rect(init_frame)),
                    custom_size: Some(Vec2::new(48.0, 32.0)),
                    flip_x: s.facing > 0.0,
                    ..default()
                },
                Transform::from_xyz(sprite_x, s.y, z),
                ChildOf(root),
            ))
            .id();
        batteries.push(BatteryState {
            spec_idx: i,
            hp: s.hp,
            dead: false,
            hurt: 0.0,
            indestructible: s.sheathed,
            trigger_count: 0,
            unsheath_delay: 0.0,
            unsheath_frames: 0,
            revealed: false,
            revealing: false,
            firing: false,
            frame: init_frame,
            frame_counter: 0.0,
            think_counter: BATTERY_THINK_RATE,
            barrage_count: 0,
            sprite,
            broken: Vec::new(),
        });
    }

    let mut saws = Vec::with_capacity(SAW_SPECS.len());
    for (i, &(lx, ly, side)) in SAW_SPECS.iter().enumerate() {
        let z = Z_BOSS_SAW_BASE + i as f32 * 0.01;
        let (holder, blade) = mount_attached_blade(
            commands,
            &sprites.saw_blade,
            pos + Vec2::new(lx, ly),
            side,
            z,
        );
        saws.push(AttachedSaw {
            local: Vec2::new(lx, ly),
            holder,
            blade,
        });
    }

    let boss = RailBoss {
        pos,
        start_pos: pos,
        target_y: pos.y,
        moving: false,
        mover_enabled: true,
        speed: MOVER_SPEED_MAX,
        stay_out_y: MOVER_STAY_Y_MAX,
        think_counter: 0.0,
        movement_delay: 0.0,
        weak_hp: WEAK_SPOT_MAX_HP,
        weak_dead: false,
        weak_hurt: 0.0,
        victory_triggered: false,
        explosion_counter: 0.0,
        wheel_angle: 0.0,
        tv_timer: 0.0,
        tv_frame: 0,
        screen_timer: 0.0,
        screen_frame: 0,
        rng: 0x5411_B055,
        solids,
        sheathed,
        batteries,
        saws,
        weak_sprite,
        weak_tv_sprite,
        screen_sprite,
        rail_wheels,
        cells: Vec::new(),
        cells_dirty: true,
    };
    commands.entity(root).insert(boss);
    root
}
