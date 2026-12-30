//! `Vertical Boss Machine` (`DoodadType.ExperimentalTerrainBoss = 54`, `variation = 0`)
//! & `Expendabros Boss Rail Vertical` (`DoodadType.ExpendabrosBoss = 49`, `variation = 4`):
//! the ascending Rail Fortress boss of Kazakhstan Mission 4 (`Boss Fight Vertical New`
//! -> `level_kz_boss`).
//!
//! Ported 1-to-1 from `BossBlocksHolder.cs`, `BossBlocksMover.cs`, `BossBlockPiece.cs`,
//! `BossBlockPieceSheathed.cs`, `BossBlockWeapon.cs`, `BossBlockRocketBattery.cs`,
//! `BossWeakSpot.cs`, and the exact `Vertical Boss Machine` / `Expendabros Boss Rail Vertical`
//! prefabs in `Themeholder Forest`:
//! - `Expendabros Boss Rail Vertical` (`64×256` track segments at `pos + (0, 8)`, behind
//!   terrain) runs vertically up column 47.
//! - `BossBlocksMover` ascends in `64 px` steps along `DirectionEnum.Up` (max climb `832 px`,
//!   lerping `speed: 128 -> 64 px/s` and `stayOutOfYRange: 128 -> 16 px` cubically over
//!   `832 px`, `thinkRate = 0.333 s`, `pauseBeforeMoving = 1.0 s`, `xSensitivityRange = 330 px`).
//! - 54 solid destructible `BossBlockPiece` armor/rail/steel/button tiles (`FinalBoss_Temp`),
//!   43 interior background & decorative tiles (equipment, animated TV screen, spinning rail
//!   gears), 8 `BossBlockPieceSheathed` panels (`sheathedBlock`), 6 `BossBlockRocketBattery`
//!   turrets (4 outer + 2 hidden inner batteries, each firing 3-rocket barrages and breaking
//!   into 4 `Block Broken` tiles), 4 top `SawBlade`s, and the central `BossWeakSpot` core
//!   (`Weak Spot` + animated `Brovil_TV_01`).
//! - Destroying BOTH side red buttons (`Boss Button left` & `Boss Button Right`, `12 HP`,
//!   volatile) satisfies `unsheathTriggerCountRequirement = 2`, unsheathing the 2 hidden
//!   rocket batteries (`0.3 s`) and 8 sheathed blocks (`3.5..3.8 s`).
//! - Destroying the `Weak Spot` (`10 HP`) stops `BossBlocksMover`, deactivates `Weak Spot TV`,
//!   shatters glass, triggers mission victory (`levelFinishDelay = 0.0`), and plays huge
//!   chain explosions across `±96 × ±96` around the core.

use bevy::prelude::*;

use super::{BossFightRes, BossIo, InteractiveSprites};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{Z_DOODAD, Z_ENEMY_BULLET};
use crate::enemies::EnemyRocket;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    EnemyExplosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, TERRAIN_HALF,
};
use crate::saw_blade::{SawBlade, mount_attached_blade};
use crate::terrain::{CellDamageResult, TerrainGrid, Z_TERRAIN, damage_terrain_cell};
use crate::triggers::view_half;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx, next_unit};

// --- Z layers (strictly distinct per sprite) ---------------------------------

/// `Expendabros Boss Rail Vertical` (`SpriteSM.offset.z = 12`): behind terrain & boss.
const Z_RAIL_TRACK: f32 = Z_TERRAIN - 12.0;
const Z_BOSS_BG_BASE: f32 = Z_DOODAD - 8.0;
const Z_BOSS_BROKEN_BASE: f32 = Z_DOODAD - 5.5;
const Z_BOSS_WEAK_SPOT: f32 = Z_DOODAD - 2.0;
const Z_BOSS_WEAK_TV: f32 = Z_DOODAD - 1.5;
const Z_BOSS_SOLID_BASE: f32 = Z_DOODAD + 2.0;
const Z_BOSS_BATTERY_BASE: f32 = Z_DOODAD + 3.5;
const Z_BOSS_SAW_BASE: f32 = Z_DOODAD + 5.0;

// --- `BossBlocksMover` prefab constants on `Vertical Boss Machine` -----------

const MOVER_STAY_Y_MAX: f32 = 128.0;
const MOVER_STAY_Y_MIN: f32 = 16.0;
const MOVER_DISTANCE_LERP: f32 = 832.0;
const MOVER_MAX_DISTANCE: f32 = 832.0;
const MOVER_SPEED_MAX: f32 = 128.0;
const MOVER_SPEED_MIN: f32 = 64.0;
const MOVER_THINK_RATE: f32 = 0.333;
const MOVER_PAUSE_BEFORE_MOVING: f32 = 1.0;
const MOVER_X_SENSITIVITY: f32 = 330.0;
const MOVER_STEP_Y: f32 = 64.0;

// --- Piece / weapon / weak-spot constants ------------------------------------

const HURT_TIME: f32 = 0.05;
const DELAYED_DEATH_TIME: f32 = 0.33;
const FRAME_TIME: f32 = 0.045;
const ANIM_TV_RATE: f32 = 0.0667;

const BATTERY_COLLIDER_HALF: Vec2 = Vec2::new(16.0, 16.0);
const BATTERY_SIGHT_X: f32 = 220.0;
const BATTERY_SIGHT_Y: f32 = 180.0;
const BATTERY_SIGHT_SCREEN_OFF: f32 = -24.0;
const BATTERY_REST_FRAME: usize = 8;
const BATTERY_FIRE_FRAME: usize = 3;
const BATTERY_FRAMES_PER_BARREL: usize = 6;
const BATTERY_BARRAGE_COUNT: usize = 3;
const BATTERY_DELAY_BETWEEN: f32 = 0.333;
const BATTERY_ROCKET_SPEED: f32 = 90.0;
const BATTERY_THINK_RATE: f32 = 0.5;
const BATTERY_UNSHEATH_DELAY: f32 = 0.3;

pub const WEAK_SPOT_MAX_HP: i32 = 10;
const WEAK_SPOT_LOCAL: Vec2 = Vec2::new(8.0, 56.0);
const WEAK_SPOT_HALF: Vec2 = Vec2::new(18.0, 12.0);
const WEAK_TV_LOCAL: Vec2 = Vec2::new(8.0, 53.0);
const WEAK_EXPLOSION_W: f32 = 96.0;
const WEAK_EXPLOSION_H: f32 = 96.0;

/// Exact prefab specification of a solid `BossBlockPiece` child of `Vertical Boss Machine`.
struct SolidSpec {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    off_x: f32,
    llx: f32,
    lly: f32,
    pw: f32,
    ph: f32,
    flip_x: bool,
    col_w: f32,
    col_h: f32,
    hp: i32,
    volatile: bool,
    connected: &'static [usize],
    unsheath_bats: &'static [usize],
    unsheath_sheathed: &'static [usize],
}

/// Exact prefab specification of a `BossBlockPieceSheathed` child.
struct SheathedSpec {
    x: f32,
    y: f32,
    flip_x: bool,
    hp: i32,
    req: u8,
}

/// Exact prefab specification of a `BossBlockRocketBattery` child.
struct BatterySpec {
    x: f32,
    y: f32,
    facing: f32,
    hp: i32,
    sheathed: bool,
    req: u8,
    fire_delay: f32,
}

#[derive(Clone, Copy)]
enum BgTex {
    Blocks,
    Screen,
    RailCircle,
}

/// Exact prefab specification of a non-colliding background/decorative child.
struct BgSpec {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    llx: f32,
    lly: f32,
    pw: f32,
    ph: f32,
    depth: f32,
    tex: BgTex,
}

/// All 54 active solid `BossBlockPiece` nodes extracted verbatim from `Vertical Boss Machine`.
const SOLID_SPECS: [SolidSpec; 54] = [
    // [ 0] #14 Boss Piece3
    SolidSpec {
        x: -16.0,
        y: 112.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 64.0,
        lly: 32.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [ 1] #18 Boss Piece Left Rail
    SolidSpec {
        x: 24.0,
        y: -32.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 224.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[18],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [ 2] #19 Boss Piece Right Rail
    SolidSpec {
        x: -8.0,
        y: -32.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 160.0,
        lly: 224.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[17, 3, 5],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [ 3] #20 Boss Piece Right Rail
    SolidSpec {
        x: 8.0,
        y: -32.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 176.0,
        lly: 224.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [ 4] #21 Boss Piece Right Rail
    SolidSpec {
        x: 8.0,
        y: -16.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 176.0,
        lly: 206.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [ 5] #22 Boss Piece Right Rail
    SolidSpec {
        x: -8.0,
        y: -16.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 160.0,
        lly: 206.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[19],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [ 6] #23 Boss Piece3
    SolidSpec {
        x: -16.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 64.0,
        lly: 16.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [ 7] #50 Boss Piece3
    SolidSpec {
        x: 16.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 80.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [ 8] #51 Boss Piece3
    SolidSpec {
        x: 32.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 80.0,
        lly: 16.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [ 9] #52 Boss Piece3
    SolidSpec {
        x: 16.0,
        y: 112.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 80.0,
        lly: 112.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [10] #53 Boss Piece3
    SolidSpec {
        x: 32.0,
        y: 112.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 80.0,
        lly: 32.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [11] #54 Boss Piece3
    SolidSpec {
        x: 32.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 208.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [12] #55 Boss Piece3
    SolidSpec {
        x: 16.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [13] #56 Boss Piece3
    SolidSpec {
        x: -16.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [14] #57 Boss Piece3
    SolidSpec {
        x: 0.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 208.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [15] #58 Boss Piece Mid Bottom
    SolidSpec {
        x: 48.0,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 160.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: true,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [16] #59 Boss Piece Right Rail
    SolidSpec {
        x: 24.0,
        y: -16.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 206.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 30,
        volatile: false,
        connected: &[20],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [17] #60 Boss Piece3
    SolidSpec {
        x: -24.0,
        y: -24.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 160.0,
        lly: 192.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 45,
        volatile: false,
        connected: &[19],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [18] #61 Boss Piece3
    SolidSpec {
        x: 40.0,
        y: -24.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 192.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 45,
        volatile: false,
        connected: &[20],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [19] #62 Boss Piece3
    SolidSpec {
        x: -24.0,
        y: -12.0,
        w: 16.0,
        h: 8.0,
        off_x: 0.0,
        llx: 160.0,
        lly: 176.0,
        pw: 16.0,
        ph: 8.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 8.0,
        hp: 45,
        volatile: false,
        connected: &[17],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [20] #63 Boss Piece3
    SolidSpec {
        x: 40.0,
        y: -12.0,
        w: 16.0,
        h: 8.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 176.0,
        pw: 16.0,
        ph: 8.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 8.0,
        hp: 45,
        volatile: false,
        connected: &[18],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [21] #76 Boss Piece Mid Bottom
    SolidSpec {
        x: 48.0,
        y: 96.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 160.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: true,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [22] #77 Boss Piece Mid Bottom
    SolidSpec {
        x: -32.0,
        y: 96.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 176.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [23] #99 Boss Piece6
    SolidSpec {
        x: 0.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 64.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [24] #100 Boss Piece7
    SolidSpec {
        x: 0.0,
        y: 112.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 64.0,
        lly: 112.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [25] #101 Boss Button left (lower)
    SolidSpec {
        x: -64.0,
        y: 48.0,
        w: 20.0,
        h: 16.0,
        off_x: -2.0,
        llx: 204.0,
        lly: 48.0,
        pw: 20.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 12,
        volatile: true,
        connected: &[26, 28],
        unsheath_bats: &[],
        unsheath_sheathed: &[1, 3, 4, 6],
    },
    // [26] #102 Boss Button left (upper)
    SolidSpec {
        x: -64.0,
        y: 64.0,
        w: 20.0,
        h: 16.0,
        off_x: -2.0,
        llx: 204.0,
        lly: 32.0,
        pw: 20.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 12,
        volatile: true,
        connected: &[25, 27],
        unsheath_bats: &[0, 1],
        unsheath_sheathed: &[0, 2, 5, 7],
    },
    // [27] #103 Boss Piece Mid Bottom 5
    SolidSpec {
        x: -64.0,
        y: 80.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 208.0,
        lly: 16.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[26],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [28] #104 Boss Piece Mid Bottom 7
    SolidSpec {
        x: -64.0,
        y: 32.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 208.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[25],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [29] #105 Boss Button Right (lower)
    SolidSpec {
        x: 80.0,
        y: 48.0,
        w: 20.0,
        h: 16.0,
        off_x: 2.0,
        llx: 224.0,
        lly: 48.0,
        pw: 20.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 12,
        volatile: true,
        connected: &[30, 32],
        unsheath_bats: &[],
        unsheath_sheathed: &[3, 1, 4, 6],
    },
    // [30] #106 Boss Button Right (upper)
    SolidSpec {
        x: 80.0,
        y: 64.0,
        w: 20.0,
        h: 16.0,
        off_x: 2.0,
        llx: 224.0,
        lly: 32.0,
        pw: 20.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 12,
        volatile: true,
        connected: &[29, 31],
        unsheath_bats: &[0, 1],
        unsheath_sheathed: &[0, 2, 5, 7],
    },
    // [31] #107 Boss Piece Mid Bottom 8
    SolidSpec {
        x: 80.0,
        y: 80.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 224.0,
        lly: 16.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[30],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [32] #108 Boss Piece Mid Bottom 10
    SolidSpec {
        x: 80.0,
        y: 32.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 224.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[29],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [33] #109 Boss Piece Mid Bottom 1
    SolidSpec {
        x: -32.0,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 176.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [34..45] Steel framing blocks (5000 HP)
    SolidSpec {
        x: -48.3,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: -48.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: -48.0,
        y: 96.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: -48.0,
        y: 112.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: 48.0,
        y: 112.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: 48.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: 64.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: 64.0,
        y: 112.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: 64.0,
        y: 96.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: 64.0,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: -32.0,
        y: 112.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: -32.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [46..51] Upper hull armor
    SolidSpec {
        x: -16.0,
        y: 96.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 176.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: 32.0,
        y: 96.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 160.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: true,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: -48.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 176.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: 32.0,
        y: 144.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 176.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: 64.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 160.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: true,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: -16.0,
        y: 144.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 160.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: true,
        col_w: 16.0,
        col_h: 16.0,
        hp: 20,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    // [52..53] Top steel blocks
    SolidSpec {
        x: 48.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
    SolidSpec {
        x: -32.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        off_x: 0.0,
        llx: 192.0,
        lly: 96.0,
        pw: 16.0,
        ph: 16.0,
        flip_x: false,
        col_w: 16.0,
        col_h: 16.0,
        hp: 5000,
        volatile: false,
        connected: &[],
        unsheath_bats: &[],
        unsheath_sheathed: &[],
    },
];

/// All 8 `BossBlockPieceSheathed` panels (`unsheathedTriggerCountRequirement = 2`).
const SHEATHED_SPECS: [SheathedSpec; 8] = [
    SheathedSpec {
        x: -48.0,
        y: 80.0,
        flip_x: false,
        hp: 20,
        req: 2,
    },
    SheathedSpec {
        x: -48.0,
        y: 32.0,
        flip_x: false,
        hp: 20,
        req: 2,
    },
    SheathedSpec {
        x: 64.0,
        y: 80.0,
        flip_x: true,
        hp: 20,
        req: 2,
    },
    SheathedSpec {
        x: 64.0,
        y: 32.0,
        flip_x: true,
        hp: 20,
        req: 2,
    },
    SheathedSpec {
        x: -32.0,
        y: 32.0,
        flip_x: false,
        hp: 20,
        req: 2,
    },
    SheathedSpec {
        x: -32.0,
        y: 80.0,
        flip_x: false,
        hp: 20,
        req: 2,
    },
    SheathedSpec {
        x: 48.0,
        y: 32.0,
        flip_x: true,
        hp: 20,
        req: 2,
    },
    SheathedSpec {
        x: 48.0,
        y: 80.0,
        flip_x: true,
        hp: 20,
        req: 2,
    },
];

/// All 6 `BossBlockRocketBattery` turrets (2 hidden inner + 4 outer).
const BATTERY_SPECS: [BatterySpec; 6] = [
    BatterySpec {
        x: 56.0,
        y: 56.0,
        facing: 1.0,
        hp: 40,
        sheathed: true,
        req: 2,
        fire_delay: 2.0,
    },
    BatterySpec {
        x: -40.0,
        y: 56.0,
        facing: -1.0,
        hp: 40,
        sheathed: true,
        req: 2,
        fire_delay: 5.0,
    },
    BatterySpec {
        x: 88.0,
        y: 8.0,
        facing: 1.0,
        hp: 40,
        sheathed: false,
        req: 1,
        fire_delay: 5.0,
    },
    BatterySpec {
        x: 88.0,
        y: 104.0,
        facing: 1.0,
        hp: 40,
        sheathed: false,
        req: 1,
        fire_delay: 2.0,
    },
    BatterySpec {
        x: -71.6,
        y: 104.0,
        facing: -1.0,
        hp: 40,
        sheathed: false,
        req: 1,
        fire_delay: 5.0,
    },
    BatterySpec {
        x: -72.1,
        y: 8.0,
        facing: -1.0,
        hp: 40,
        sheathed: false,
        req: 1,
        fire_delay: 5.0,
    },
];

/// All 43 active interior background & decorative pieces of `Vertical Boss Machine`.
const BG_SPECS: [BgSpec; 43] = [
    BgSpec {
        x: -16.0,
        y: 48.0,
        w: 16.0,
        h: 16.0,
        llx: 48.0,
        lly: 48.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 0.0,
        y: 32.0,
        w: 16.0,
        h: 16.0,
        llx: 64.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 16.0,
        y: 32.0,
        w: 16.0,
        h: 16.0,
        llx: 80.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 32.0,
        y: 32.0,
        w: 16.0,
        h: 16.0,
        llx: 96.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 48.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        llx: 112.0,
        lly: 80.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 48.0,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        llx: 112.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 0.0,
        y: 48.0,
        w: 16.0,
        h: 16.0,
        llx: 64.0,
        lly: 48.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 16.0,
        y: 48.0,
        w: 16.0,
        h: 16.0,
        llx: 80.0,
        lly: 48.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 32.0,
        y: 48.0,
        w: 16.0,
        h: 16.0,
        llx: 96.0,
        lly: 48.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -16.0,
        y: 32.0,
        w: 16.0,
        h: 16.0,
        llx: 48.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -32.0,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        llx: 32.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -32.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
        llx: 32.0,
        lly: 80.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 8.0,
        y: 16.0,
        w: 36.0,
        h: 44.0,
        llx: 0.0,
        lly: 224.0,
        pw: 36.0,
        ph: 44.0,
        depth: 8.8,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 8.0,
        y: 22.0,
        w: 32.0,
        h: 16.0,
        llx: 0.0,
        lly: 16.0,
        pw: 32.0,
        ph: 16.0,
        depth: 8.7,
        tex: BgTex::Screen,
    },
    BgSpec {
        x: -6.0,
        y: -40.0,
        w: 32.0,
        h: 32.0,
        llx: 0.0,
        lly: 32.0,
        pw: 32.0,
        ph: 32.0,
        depth: 8.8,
        tex: BgTex::RailCircle,
    },
    BgSpec {
        x: 22.0,
        y: -40.0,
        w: 32.0,
        h: 32.0,
        llx: 0.0,
        lly: 32.0,
        pw: 32.0,
        ph: 32.0,
        depth: 8.8,
        tex: BgTex::RailCircle,
    },
    BgSpec {
        x: -16.0,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        llx: 48.0,
        lly: 80.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 32.0,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        llx: 96.0,
        lly: 80.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 16.0,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        llx: 80.0,
        lly: 80.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 0.0,
        y: 16.0,
        w: 16.0,
        h: 16.0,
        llx: 64.0,
        lly: 80.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -16.0,
        y: 64.0,
        w: 16.0,
        h: 16.0,
        llx: 48.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 32.0,
        y: 80.0,
        w: 16.0,
        h: 16.0,
        llx: 96.0,
        lly: 48.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 16.0,
        y: 80.0,
        w: 16.0,
        h: 16.0,
        llx: 80.0,
        lly: 48.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 0.0,
        y: 80.0,
        w: 16.0,
        h: 16.0,
        llx: 64.0,
        lly: 48.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 32.0,
        y: 64.0,
        w: 16.0,
        h: 16.0,
        llx: 96.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 16.0,
        y: 64.0,
        w: 16.0,
        h: 16.0,
        llx: 80.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 0.0,
        y: 64.0,
        w: 16.0,
        h: 16.0,
        llx: 64.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -16.0,
        y: 80.0,
        w: 16.0,
        h: 16.0,
        llx: 48.0,
        lly: 48.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 8.0,
        y: 56.0,
        w: 148.5,
        h: 112.0,
        llx: 70.0,
        lly: 46.0,
        pw: 1.0,
        ph: 1.0,
        depth: 11.5,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 0.0,
        y: 96.0,
        w: 16.0,
        h: 16.0,
        llx: 48.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 16.0,
        y: 96.0,
        w: 16.0,
        h: 16.0,
        llx: 64.0,
        lly: 64.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -64.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 160.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -64.0,
        y: 144.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -32.0,
        y: 144.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 80.0,
        y: 144.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 80.0,
        y: 128.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 160.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 48.0,
        y: 144.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -48.0,
        y: 176.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -16.0,
        y: 176.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: -16.0,
        y: 160.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 160.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 32.0,
        y: 160.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 160.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 32.0,
        y: 176.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
    BgSpec {
        x: 64.0,
        y: 176.0,
        w: 16.0,
        h: 16.0,
        llx: 240.0,
        lly: 144.0,
        pw: 16.0,
        ph: 16.0,
        depth: 9.0,
        tex: BgTex::Blocks,
    },
];

/// Four top-mounted `SawBlade`s on `Vertical Boss Machine`: `(local_x, local_y, side)`.
const SAW_SPECS: [(f32, f32, f32); 4] = [
    (64.0, 160.0, 1.0),
    (-48.0, 160.0, -1.0),
    (48.0, 192.0, 1.0),
    (-32.0, 192.0, -1.0),
];

/// 2×2 `BrokenState` block offsets and `ExperimentalRocketCannonBattery` `llp` coordinates.
const BROKEN_BATTERY_QUADS: [(Vec2, f32, f32); 4] = [
    (Vec2::new(-8.0, -8.0), 1312.0, 32.0),
    (Vec2::new(-8.0, 8.0), 1312.0, 16.0),
    (Vec2::new(8.0, 8.0), 1328.0, 16.0),
    (Vec2::new(8.0, -8.0), 1328.0, 32.0),
];

/// `Expendabros Boss Rail Vertical` (`DoodadType.ExpendabrosBoss = 49`, `variation = 4`):
/// visual vertical track segment behind terrain.
#[derive(Component, Debug, Clone, Copy)]
pub struct BossRailSegment {
    #[allow(dead_code)]
    pub cell: (i32, i32),
}

/// Marker on visual child sprites of [`RailBoss`].
#[derive(Component)]
pub struct RailBossVisual;

struct SolidPieceState {
    spec_idx: usize,
    hp: i32,
    dead: bool,
    hurt: f32,
    delayed_death: Option<f32>,
    sprite: Entity,
}

struct SheathedPieceState {
    spec_idx: usize,
    hp: i32,
    dead: bool,
    hurt: f32,
    indestructible: bool,
    trigger_count: u8,
    unsheath_delay: f32,
    unsheath_frames: u8,
    unsheath_counter: f32,
    sprite: Entity,
}

struct BrokenBatteryBlock {
    local: Vec2,
    hp: i32,
    dead: bool,
    hurt: f32,
    delayed_death: Option<f32>,
    sprite: Entity,
}

struct BatteryState {
    spec_idx: usize,
    hp: i32,
    dead: bool,
    hurt: f32,
    indestructible: bool,
    trigger_count: u8,
    unsheath_delay: f32,
    unsheath_frames: u8,
    revealed: bool,
    revealing: bool,
    firing: bool,
    frame: usize,
    frame_counter: f32,
    think_counter: f32,
    barrage_count: usize,
    sprite: Entity,
    broken: Vec<BrokenBatteryBlock>,
}

struct AttachedSaw {
    local: Vec2,
    holder: Entity,
    blade: Entity,
}

#[derive(Clone, Copy)]
enum RailHitTarget {
    Solid(usize),
    Sheathed(usize),
    Battery(usize),
    BrokenBattery(usize, usize),
    WeakSpot,
}

/// Runtime state of `Vertical Boss Machine` (`ExperimentalTerrainBoss`, 54/0).
#[derive(Component)]
pub struct RailBoss {
    pub pos: Vec2,
    pub start_pos: Vec2,
    pub target_y: f32,
    pub moving: bool,
    pub mover_enabled: bool,
    pub speed: f32,
    pub stay_out_y: f32,
    pub think_counter: f32,
    pub movement_delay: f32,

    pub weak_hp: i32,
    pub weak_dead: bool,
    pub weak_hurt: f32,
    pub victory_triggered: bool,
    explosion_counter: f32,
    wheel_angle: f32,
    tv_timer: f32,
    tv_frame: usize,
    screen_timer: f32,
    screen_frame: usize,
    rng: u32,

    solids: Vec<SolidPieceState>,
    sheathed: Vec<SheathedPieceState>,
    batteries: Vec<BatteryState>,
    saws: Vec<AttachedSaw>,
    weak_sprite: Entity,
    weak_tv_sprite: Entity,
    screen_sprite: Entity,
    rail_wheels: [Entity; 2],
    cells: Vec<(i32, i32)>,
    cells_dirty: bool,
}

impl RailBoss {
    /// World center of the central `Weak Spot` core (`(8, 56)` local).
    pub fn weak_spot_world(&self) -> Vec2 {
        self.pos + WEAK_SPOT_LOCAL
    }

    /// World center of the left red button (`#101/#102` at `(-64, 56)` local).
    #[cfg(test)]
    pub fn left_button_world(&self) -> Vec2 {
        self.pos + Vec2::new(-64.0, 56.0)
    }

    /// World center of the right red button (`#105/#106` at `(80, 56)` local).
    #[cfg(test)]
    pub fn right_button_world(&self) -> Vec2 {
        self.pos + Vec2::new(80.0, 56.0)
    }

    /// Overall destructible core health ratio (`0..=1`) for `HealthBar` integration.
    pub fn health_percentage(&self) -> f32 {
        if self.weak_dead {
            return 0.0;
        }
        (self.weak_hp.clamp(0, WEAK_SPOT_MAX_HP) as f32 / WEAK_SPOT_MAX_HP as f32).clamp(0.0, 1.0)
    }

    #[cfg(test)]
    pub fn intact_solid_count(&self) -> usize {
        self.solids.iter().filter(|s| !s.dead).count()
    }

    #[cfg(test)]
    pub fn intact_battery_count(&self) -> usize {
        self.batteries.iter().filter(|b| !b.dead).count()
    }

    #[cfg(test)]
    pub fn unsheathed_block_count(&self) -> usize {
        self.sheathed
            .iter()
            .filter(|s| !s.indestructible && !s.dead)
            .count()
    }

    #[cfg(test)]
    pub fn hidden_batteries_unsheathed(&self) -> usize {
        self.batteries
            .iter()
            .take(2)
            .filter(|b| !b.indestructible && !b.dead)
            .count()
    }

    #[cfg(test)]
    pub fn broken_battery_block_count(&self) -> usize {
        self.batteries
            .iter()
            .flat_map(|b| b.broken.iter())
            .filter(|bk| !bk.dead)
            .count()
    }

    fn active_shells(&self) -> Vec<(RailHitTarget, Shell)> {
        let mut out = Vec::with_capacity(80);
        for (i, p) in self.solids.iter().enumerate() {
            if !p.dead {
                let s = &SOLID_SPECS[p.spec_idx];
                out.push((
                    RailHitTarget::Solid(i),
                    Shell {
                        center: self.pos + Vec2::new(s.x, s.y),
                        half: Vec2::new(s.col_w * 0.5, s.col_h * 0.5),
                        round: 0.0,
                    },
                ));
            }
        }
        for (i, p) in self.sheathed.iter().enumerate() {
            if !p.dead {
                let s = &SHEATHED_SPECS[p.spec_idx];
                out.push((
                    RailHitTarget::Sheathed(i),
                    Shell {
                        center: self.pos + Vec2::new(s.x, s.y),
                        half: Vec2::splat(8.0),
                        round: 0.0,
                    },
                ));
            }
        }
        for (bi, b) in self.batteries.iter().enumerate() {
            let s = &BATTERY_SPECS[b.spec_idx];
            let base = self.pos + Vec2::new(s.x, s.y);
            if !b.dead {
                out.push((
                    RailHitTarget::Battery(bi),
                    Shell {
                        center: base,
                        half: BATTERY_COLLIDER_HALF,
                        round: 0.0,
                    },
                ));
            } else {
                for (ki, bk) in b.broken.iter().enumerate() {
                    if !bk.dead {
                        out.push((
                            RailHitTarget::BrokenBattery(bi, ki),
                            Shell {
                                center: base + bk.local,
                                half: Vec2::splat(8.0),
                                round: 0.0,
                            },
                        ));
                    }
                }
            }
        }
        // Weak spot placed last so bullets hit surrounding intact armor first.
        if !self.weak_dead {
            out.push((
                RailHitTarget::WeakSpot,
                Shell {
                    center: self.weak_spot_world(),
                    half: WEAK_SPOT_HALF,
                    round: 0.0,
                },
            ));
        }
        out
    }

    fn solid_colliders(&self) -> Vec<(Vec2, Vec2)> {
        let mut out = Vec::with_capacity(72);
        for p in &self.solids {
            if !p.dead {
                let s = &SOLID_SPECS[p.spec_idx];
                out.push((
                    self.pos + Vec2::new(s.x, s.y),
                    Vec2::new(s.col_w * 0.5, s.col_h * 0.5),
                ));
            }
        }
        for p in &self.sheathed {
            if !p.dead {
                let s = &SHEATHED_SPECS[p.spec_idx];
                out.push((self.pos + Vec2::new(s.x, s.y), Vec2::splat(8.0)));
            }
        }
        for b in &self.batteries {
            let s = &BATTERY_SPECS[b.spec_idx];
            let base = self.pos + Vec2::new(s.x, s.y);
            if !b.dead {
                out.push((base, BATTERY_COLLIDER_HALF));
            } else {
                for bk in &b.broken {
                    if !bk.dead {
                        out.push((base + bk.local, Vec2::splat(8.0)));
                    }
                }
            }
        }
        out
    }

    fn update_cells(&mut self, grid: &mut TerrainGrid) {
        for cell in &self.cells {
            grid.caged.remove(cell);
        }
        self.cells.clear();
        let boxes = self.solid_colliders();
        if boxes.is_empty() {
            return;
        }
        let min_col = cell_of(self.pos.x - 108.0).max(0);
        let max_col = cell_of(self.pos.x + 124.0).min(grid.width as i32 - 1);
        let min_row = cell_of(self.pos.y - 48.0).max(0);
        let max_row = cell_of(self.pos.y + 168.0).min(grid.height as i32 - 1);
        for row in min_row..=max_row {
            for col in min_col..=max_col {
                if grid.is_solid_cell_only(col, row) {
                    continue;
                }
                let mid = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                if boxes
                    .iter()
                    .any(|&(c, half)| (mid - c).abs().cmplt(half).all())
                {
                    grid.caged.insert((col, row));
                    self.cells.push((col, row));
                }
            }
        }
    }

    fn lerp_mover_variables(&mut self) {
        let dy = self.pos.y - self.start_pos.y;
        let t = (dy / MOVER_DISTANCE_LERP).clamp(0.0, 1.0);
        let t3 = t * t * t;
        self.speed = MOVER_SPEED_MAX * (1.0 - t3) + MOVER_SPEED_MIN * t3;
        self.stay_out_y = MOVER_STAY_Y_MAX * (1.0 - t3) + MOVER_STAY_Y_MIN * t3;
    }
}

fn rect_from_llp(llx: f32, lly: f32, w: f32, h: f32) -> Rect {
    Rect::new(llx, lly - h, llx + w, lly)
}

fn battery_frame_rect(frame: usize) -> Rect {
    let x = (frame.min(41) as f32) * 48.0;
    Rect::new(x, 0.0, x + 48.0, 32.0)
}

fn sheathed_frame_rect(frame: u8) -> Rect {
    let x = (frame.min(7) as f32) * 16.0;
    Rect::new(x, 0.0, x + 16.0, 16.0)
}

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

/// Applies bullets, melee `StrikeBox`es, and explosions (`Blows`) to every
/// intact block, sheathed panel, rocket battery, broken block, and weak spot.
pub fn strike_rail_boss(mut blows: Blows, mut bosses: Query<&mut RailBoss>) {
    let mut boss_list: Vec<_> = bosses.iter_mut().collect();
    let mut targets = Vec::new();
    let mut shells = Vec::new();
    for (bi, boss) in boss_list.iter().enumerate() {
        for (target, shell) in boss.active_shells() {
            targets.push((bi, target));
            shells.push(shell);
        }
    }
    if shells.is_empty() {
        return;
    }
    for (idx, dmg, at) in blows.places(&shells) {
        let (bi, target) = targets[idx];
        let boss = &mut *boss_list[bi];
        let dmg = dmg.max(1);
        let mut damaged = false;
        match target {
            RailHitTarget::Solid(si) => {
                let p = &mut boss.solids[si];
                if !p.dead {
                    p.hp -= dmg;
                    p.hurt = HURT_TIME;
                    damaged = true;
                }
            }
            RailHitTarget::Sheathed(si) => {
                let p = &mut boss.sheathed[si];
                if !p.dead && !p.indestructible {
                    p.hp -= dmg;
                    p.hurt = HURT_TIME;
                    damaged = true;
                }
            }
            RailHitTarget::Battery(bi_idx) => {
                let b = &mut boss.batteries[bi_idx];
                if !b.dead && !b.indestructible {
                    b.hp -= dmg;
                    b.hurt = HURT_TIME;
                    damaged = true;
                }
            }
            RailHitTarget::BrokenBattery(bi_idx, ki) => {
                if let Some(bk) = boss.batteries[bi_idx].broken.get_mut(ki)
                    && !bk.dead
                {
                    bk.hp -= dmg;
                    bk.hurt = HURT_TIME;
                    damaged = true;
                }
            }
            RailHitTarget::WeakSpot => {
                if !boss.weak_dead {
                    boss.weak_hp -= dmg;
                    boss.weak_hurt = HURT_TIME;
                    damaged = true;
                }
            }
        }
        emit_sfx(&mut blows.fb.sfx, Sfx::TileBreakStone);
        if damaged {
            emit_vfx(&mut blows.fb.vfx, VfxEvent::BarrelSparks { pos: at });
        }
    }
}

fn emit_metal_scrap(io: &mut BossIo, pos: Vec2, rng: &mut u32) {
    emit_sfx(&mut io.sfx, Sfx::MetalBreak);
    emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos });
    emit_vfx(&mut io.vfx, VfxEvent::BarrelSparks { pos });
    if next_unit(rng) > 0.2 {
        emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 14.0 });
    }
}

fn spawn_broken_battery_blocks(
    commands: &mut Commands,
    sprites: Option<&InteractiveSprites>,
    root: Entity,
    battery_idx: usize,
    base_local: Vec2,
) -> Vec<BrokenBatteryBlock> {
    let image = sprites
        .map(|s| s.rail_boss_rocket_battery.clone())
        .unwrap_or_default();
    let mut blocks = Vec::with_capacity(4);
    for (qi, &(off, llx, lly)) in BROKEN_BATTERY_QUADS.iter().enumerate() {
        let z = Z_BOSS_BATTERY_BASE + battery_idx as f32 * 0.01 + qi as f32 * 0.001;
        let sprite = commands
            .spawn((
                RailBossVisual,
                Sprite {
                    image: image.clone(),
                    rect: Some(rect_from_llp(llx, lly, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    ..default()
                },
                Transform::from_xyz(base_local.x + off.x, base_local.y + off.y, z),
                ChildOf(root),
            ))
            .id();
        blocks.push(BrokenBatteryBlock {
            local: off,
            hp: 5,
            dead: false,
            hurt: 0.0,
            delayed_death: None,
            sprite,
        });
    }
    blocks
}

fn can_see_hero(
    origin: Vec2,
    facing: f32,
    hero_feet: Option<Vec2>,
    cam_pos: Option<Vec2>,
    cam_half: Vec2,
) -> bool {
    let Some(hero) = hero_feet else {
        return false;
    };
    if let Some(cam) = cam_pos {
        let away = (origin - cam).abs();
        let limit = cam_half + Vec2::splat(BATTERY_SIGHT_SCREEN_OFF);
        if away.x > limit.x || away.y > limit.y {
            return false;
        }
    }
    let sight_origin = origin + Vec2::new(facing * 24.0, 0.0);
    let dx = (hero.x - sight_origin.x) * facing;
    let dy = (hero.y + 8.0 - sight_origin.y).abs();
    (-16.0..=BATTERY_SIGHT_X).contains(&dx) && dy <= BATTERY_SIGHT_Y
}

/// Updates `RailBoss` (`BossBlocksMover`, piece deaths & `connectedPieces` chains,
/// button unsheathing, `BossBlockRocketBattery` firing, attached `SawBlade` carry,
/// `BossWeakSpot` destruction & victory, and dynamic `grid.caged` collision).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rail_boss(
    mut commands: Commands,
    time: Res<Time>,
    sprites: Option<Res<InteractiveSprites>>,
    mut io: BossIo,
    mut res: BossFightRes,
    mut shake: Option<ResMut<CameraShake>>,
    cam_q: Query<
        &Transform,
        (
            With<ParallaxCamera>,
            Without<RailBoss>,
            Without<RailBossVisual>,
            Without<Player>,
            Without<SawBlade>,
        ),
    >,
    mut player_q: Query<
        (&mut Transform, Option<&PlayerIntro>, &PlayerLife),
        (
            With<Player>,
            Without<RailBoss>,
            Without<RailBossVisual>,
            Without<ParallaxCamera>,
            Without<SawBlade>,
        ),
    >,
    mut bosses: Query<
        (Entity, &mut RailBoss, &mut Transform),
        (
            Without<RailBossVisual>,
            Without<Player>,
            Without<ParallaxCamera>,
            Without<SawBlade>,
        ),
    >,
    mut visuals: Query<
        (&mut Sprite, &mut Transform, &mut Visibility),
        (
            With<RailBossVisual>,
            Without<RailBoss>,
            Without<Player>,
            Without<ParallaxCamera>,
            Without<SawBlade>,
        ),
    >,
    mut saw_transforms: Query<
        (&mut Transform, Option<&SawBlade>),
        (
            Without<RailBoss>,
            Without<RailBossVisual>,
            Without<Player>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let cam_tf = cam_q.single().ok();
    let cam_pos = cam_tf.map(|t| t.translation.truncate());
    let cam_half = cam_tf.map_or(Vec2::new(220.0, 128.0), view_half);

    let hero_feet = player_q.single().ok().and_then(|(tf, intro, life)| {
        let waiting = intro.is_some_and(|i| i.pending);
        (!waiting && !life.dead)
            .then(|| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
    });

    for (root_entity, mut boss, mut root_tf) in &mut bosses {
        let mut cells_dirty = std::mem::take(&mut boss.cells_dirty);

        // 1. `BossBlocksMover.Update`: vertical rail ascent.
        let old_y = boss.pos.y;
        if boss.mover_enabled {
            boss.think_counter += dt;
            if boss.think_counter > MOVER_THINK_RATE {
                boss.think_counter -= MOVER_THINK_RATE;
                if !boss.moving
                    && let Some(hf) = hero_feet
                    && (hf.x - boss.pos.x).abs() < MOVER_X_SENSITIVITY
                    && hf.y > boss.pos.y - boss.stay_out_y
                    && (boss.pos.y - boss.start_pos.y) < MOVER_MAX_DISTANCE
                {
                    boss.target_y += MOVER_STEP_Y;
                    boss.movement_delay = MOVER_PAUSE_BEFORE_MOVING;
                    boss.moving = true;
                }
            }
            if boss.movement_delay > 0.0 {
                boss.movement_delay -= dt;
            } else if boss.moving && boss.target_y > boss.pos.y {
                boss.pos.y += boss.speed * dt;
                if boss.pos.y >= boss.target_y {
                    boss.pos.y = boss.target_y;
                    boss.moving = false;
                }
                boss.lerp_mover_variables();
            }
        }
        let dy = boss.pos.y - old_y;
        if dy.abs() > f32::EPSILON {
            cells_dirty = true;
            boss.wheel_angle -= dy * 0.08;
            // Carry player smoothly if standing on top of any intact boss ledge.
            if let Ok((mut ptf, intro, life)) = player_q.single_mut() {
                let waiting = intro.is_some_and(|i| i.pending);
                if !waiting && !life.dead {
                    let feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                    let colliders = boss.solid_colliders();
                    let riding = colliders.iter().any(|&(c, half)| {
                        let old_top = c.y - dy + half.y;
                        let new_top = c.y + half.y;
                        (feet.x - c.x).abs() <= half.x + TERRAIN_HALF.x
                            && feet.y >= old_top - 4.0
                            && feet.y <= new_top + 4.0
                    });
                    if riding {
                        ptf.translation.y += dy;
                    }
                }
            }
        }
        root_tf.translation.x = boss.pos.x;
        root_tf.translation.y = boss.pos.y;

        // 2. Sync attached `SawBlade`s (while `!saw.is_loose()`).
        for saw in &boss.saws {
            let world_pos = boss.pos + saw.local;
            let blade_loose = saw_transforms
                .get(saw.blade)
                .ok()
                .and_then(|(_, s)| s.map(SawBlade::is_loose))
                .unwrap_or(true);
            if let Ok((mut htf, _)) = saw_transforms.get_mut(saw.holder) {
                htf.translation.x = world_pos.x;
                htf.translation.y = world_pos.y;
            }
            if !blade_loose && let Ok((mut btf, _)) = saw_transforms.get_mut(saw.blade) {
                btf.translation.x = world_pos.x;
                btf.translation.y = world_pos.y;
            }
        }

        // 3. Process solid `BossBlockPiece` delayed deaths, deaths, chains, and unsheathing.
        let mut newly_dead_solids = Vec::new();
        for i in 0..boss.solids.len() {
            let p = &mut boss.solids[i];
            if p.hurt > 0.0 {
                p.hurt = (p.hurt - dt).max(0.0);
            }
            if !p.dead
                && let Some(rem) = p.delayed_death.as_mut()
            {
                *rem -= dt;
                if *rem <= 0.0 {
                    p.hp = 0;
                    p.delayed_death = None;
                }
            }
            if !p.dead && p.hp <= 0 {
                p.dead = true;
                p.hurt = 0.0;
                newly_dead_solids.push(i);
            }
        }
        for si in newly_dead_solids {
            cells_dirty = true;
            let spec = &SOLID_SPECS[boss.solids[si].spec_idx];
            let world_pos = boss.pos + Vec2::new(spec.x, spec.y);
            let sprite_e = boss.solids[si].sprite;
            if let Ok((mut sp, mut tf, _)) = visuals.get_mut(sprite_e) {
                if let Some(s) = sprites.as_deref() {
                    sp.image = s.rail_boss_blocks_destroyed.clone();
                }
                sp.color = Color::WHITE;
                tf.translation.z = Z_BOSS_BROKEN_BASE + si as f32 * 0.002;
            }
            emit_metal_scrap(&mut io, world_pos, &mut boss.rng);
            if spec.volatile {
                emit_sfx(&mut io.sfx, Sfx::Explosion);
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::Explosion {
                        pos: world_pos,
                        radius: 28.0,
                    },
                );
            }
            for &conn in spec.connected {
                if let Some(other) = boss.solids.get_mut(conn)
                    && !other.dead
                    && other.delayed_death.is_none()
                {
                    other.delayed_death = Some(DELAYED_DEATH_TIME);
                }
            }
            for &bat_idx in spec.unsheath_bats {
                if let Some(b) = boss.batteries.get_mut(bat_idx)
                    && b.indestructible
                {
                    b.trigger_count = b.trigger_count.saturating_add(1);
                    let req = BATTERY_SPECS[b.spec_idx].req;
                    if b.trigger_count >= req && b.unsheath_frames == 0 {
                        b.think_counter = 1.4;
                        b.unsheath_delay = BATTERY_UNSHEATH_DELAY;
                        b.unsheath_frames = 8;
                    }
                }
            }
            for &sh_idx in spec.unsheath_sheathed {
                let jitter = next_unit(&mut boss.rng) * 0.3;
                if let Some(sh) = boss.sheathed.get_mut(sh_idx)
                    && sh.indestructible
                {
                    sh.trigger_count = sh.trigger_count.saturating_add(1);
                    let req = SHEATHED_SPECS[sh.spec_idx].req;
                    if sh.trigger_count >= req && sh.unsheath_frames == 0 {
                        sh.unsheath_delay = 3.5 + jitter;
                        sh.unsheath_frames = 8;
                    }
                }
            }
        }

        // 4. Process `BossBlockPieceSheathed` unsheathing & death.
        let boss_pos = boss.pos;
        for i in 0..boss.sheathed.len() {
            let dead_now = {
                let p = &mut boss.sheathed[i];
                if p.hurt > 0.0 {
                    p.hurt = (p.hurt - dt).max(0.0);
                }
                if !p.dead && p.indestructible && p.unsheath_frames > 0 {
                    if p.unsheath_delay > 0.0 {
                        p.unsheath_delay -= dt;
                        if p.unsheath_delay <= 0.0 {
                            emit_sfx(&mut io.sfx, Sfx::TurretRise);
                        }
                    } else {
                        p.unsheath_counter += dt;
                        if p.unsheath_counter > FRAME_TIME {
                            p.unsheath_counter -= FRAME_TIME;
                            p.unsheath_frames -= 1;
                            let frame = p.unsheath_frames;
                            if let Ok((mut sp, ..)) = visuals.get_mut(p.sprite) {
                                sp.rect = Some(sheathed_frame_rect(frame));
                            }
                            if p.unsheath_frames == 0 {
                                p.indestructible = false;
                            }
                        }
                    }
                }
                if !p.dead && p.hp <= 0 {
                    p.dead = true;
                    p.hurt = 0.0;
                    Some((p.spec_idx, p.sprite))
                } else {
                    None
                }
            };
            if let Some((spec_idx, sprite_e)) = dead_now {
                cells_dirty = true;
                let spec = &SHEATHED_SPECS[spec_idx];
                let world_pos = boss_pos + Vec2::new(spec.x, spec.y);
                if let Ok((mut sp, mut tf, _)) = visuals.get_mut(sprite_e) {
                    if let Some(s) = sprites.as_deref() {
                        sp.image = s.rail_boss_sheathed_destroyed.clone();
                    }
                    sp.color = Color::WHITE;
                    tf.translation.z = Z_BOSS_BROKEN_BASE + 0.5 + i as f32 * 0.002;
                }
                emit_metal_scrap(&mut io, world_pos, &mut boss.rng);
            }
        }

        // 5. Process `BossBlockRocketBattery` unsheathing, revealing, firing, death & broken blocks.
        let rocket_img = res
            .doodad_sprites
            .as_deref()
            .map(|s| s.enemy_rocket.clone())
            .unwrap_or_default();
        for bi in 0..boss.batteries.len() {
            let spec = &BATTERY_SPECS[boss.batteries[bi].spec_idx];
            let base_local = Vec2::new(spec.x, spec.y);
            let world_base = boss.pos + base_local;

            let dead_now = {
                let b = &mut boss.batteries[bi];
                if b.hurt > 0.0 {
                    b.hurt = (b.hurt - dt).max(0.0);
                }
                if !b.dead && b.hp <= 0 {
                    b.dead = true;
                    b.hurt = 0.0;
                    true
                } else {
                    false
                }
            };

            if dead_now {
                cells_dirty = true;
                let sprite_e = boss.batteries[bi].sprite;
                if let Ok((_, _, mut vis)) = visuals.get_mut(sprite_e) {
                    *vis = Visibility::Hidden;
                }
                emit_sfx(&mut io.sfx, Sfx::Explosion);
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::Explosion {
                        pos: world_base,
                        radius: 32.0,
                    },
                );
                emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos: world_base });
                boss.batteries[bi].broken = spawn_broken_battery_blocks(
                    &mut commands,
                    sprites.as_deref(),
                    root_entity,
                    bi,
                    base_local,
                );
                continue;
            }

            if boss.batteries[bi].dead {
                // Update 4 mutually connected `Block Broken` tiles (`5 HP` each).
                let mut newly_dead_broken = Vec::new();
                for ki in 0..boss.batteries[bi].broken.len() {
                    let bk = &mut boss.batteries[bi].broken[ki];
                    if bk.hurt > 0.0 {
                        bk.hurt = (bk.hurt - dt).max(0.0);
                    }
                    if !bk.dead
                        && let Some(rem) = bk.delayed_death.as_mut()
                    {
                        *rem -= dt;
                        if *rem <= 0.0 {
                            bk.hp = 0;
                            bk.delayed_death = None;
                        }
                    }
                    if !bk.dead && bk.hp <= 0 {
                        bk.dead = true;
                        bk.hurt = 0.0;
                        newly_dead_broken.push(ki);
                    }
                }
                for ki in newly_dead_broken {
                    cells_dirty = true;
                    let bk_pos = world_base + boss.batteries[bi].broken[ki].local;
                    let bk_sp = boss.batteries[bi].broken[ki].sprite;
                    if let Ok((_, _, mut vis)) = visuals.get_mut(bk_sp) {
                        *vis = Visibility::Hidden;
                    }
                    emit_metal_scrap(&mut io, bk_pos, &mut boss.rng);
                    // Chain to adjacent quads in the 2×2 ring (0-1-2-3-0).
                    let neighbors = [(ki + 1) % 4, (ki + 3) % 4];
                    for n in neighbors {
                        if let Some(other) = boss.batteries[bi].broken.get_mut(n)
                            && !other.dead
                            && other.delayed_death.is_none()
                        {
                            other.delayed_death = Some(DELAYED_DEATH_TIME);
                        }
                    }
                }
                continue;
            }

            // Alive battery state machine (`BossBlockWeapon.Update` + `BossBlockRocketBattery`).
            let wobble = next_unit(&mut boss.rng);
            let b = &mut boss.batteries[bi];
            let mut fire_muzzle: Option<Vec2> = None;

            if b.unsheath_frames > 0 {
                if b.unsheath_delay > 0.0 {
                    b.unsheath_delay -= dt;
                    if b.unsheath_delay <= 0.0 {
                        emit_sfx(&mut io.sfx, Sfx::TurretRise);
                    }
                } else {
                    b.frame_counter += dt;
                    if b.frame_counter >= FRAME_TIME {
                        b.frame_counter -= FRAME_TIME;
                        b.unsheath_frames -= 1;
                        if b.unsheath_frames == 0 {
                            b.frame = 0;
                            b.indestructible = false;
                        } else {
                            b.frame = 37 - usize::from(b.unsheath_frames);
                        }
                    }
                }
            } else if !b.revealed && !b.indestructible {
                b.think_counter -= dt;
                if b.think_counter <= 0.0 {
                    b.think_counter += BATTERY_THINK_RATE;
                    if can_see_hero(world_base, spec.facing, hero_feet, cam_pos, cam_half) {
                        b.revealing = true;
                        b.revealed = true;
                        b.frame = 0;
                    }
                }
            } else if b.revealing {
                b.frame_counter += dt;
                if b.frame_counter >= FRAME_TIME {
                    b.frame_counter -= FRAME_TIME;
                    b.frame += 1;
                    if b.frame >= BATTERY_REST_FRAME {
                        b.frame = BATTERY_REST_FRAME;
                        b.revealing = false;
                    }
                }
            } else if b.revealed && !b.firing {
                b.think_counter -= dt;
                if b.think_counter <= 0.0 {
                    b.think_counter += 0.25;
                    if can_see_hero(world_base, spec.facing, hero_feet, cam_pos, cam_half) {
                        b.firing = true;
                        b.frame = 0;
                        b.frame_counter = 0.0;
                    } else {
                        b.think_counter += 0.25;
                    }
                }
            } else if b.revealed && b.firing {
                b.frame_counter += dt;
                if b.frame_counter >= FRAME_TIME {
                    b.frame_counter -= FRAME_TIME;
                    b.frame += 1;
                    if b.frame == BATTERY_FIRE_FRAME {
                        let y_off = 2.0 + 8.0 - ((b.barrage_count % 3) as f32) * 10.0;
                        fire_muzzle = Some(world_base + Vec2::new(spec.facing * 14.0, y_off));
                    }
                    if b.frame >= BATTERY_FRAMES_PER_BARREL {
                        b.barrage_count += 1;
                        if b.barrage_count >= BATTERY_BARRAGE_COUNT {
                            b.firing = false;
                            b.barrage_count = 0;
                            b.think_counter = spec.fire_delay;
                            b.frame = BATTERY_REST_FRAME;
                        } else {
                            b.frame_counter -= BATTERY_DELAY_BETWEEN;
                            b.frame = 0;
                        }
                    }
                }
            }

            let draw_frame = if b.firing {
                BATTERY_REST_FRAME + (b.barrage_count % 3) * BATTERY_FRAMES_PER_BARREL + b.frame
            } else {
                b.frame
            };
            if let Ok((mut sp, ..)) = visuals.get_mut(b.sprite) {
                sp.rect = Some(battery_frame_rect(draw_frame));
            }

            if let Some(muzzle) = fire_muzzle {
                let vel = Vec2::new(spec.facing * BATTERY_ROCKET_SPEED, 0.0);
                EnemyRocket::seeking(vel, wobble).launch(
                    &mut commands,
                    rocket_img.clone(),
                    muzzle.extend(Z_ENEMY_BULLET + 0.15),
                );
                emit_sfx(&mut io.sfx, Sfx::Rocket);
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: muzzle,
                        facing: spec.facing,
                    },
                );
            }
        }

        // 6. `BossWeakSpot`: death -> stop mover, hide TV, victory, continuous chain explosions.
        if boss.weak_hurt > 0.0 {
            boss.weak_hurt = (boss.weak_hurt - dt).max(0.0);
        }
        if !boss.weak_dead && boss.weak_hp <= 0 {
            boss.weak_dead = true;
            boss.weak_hurt = 0.0;
            boss.mover_enabled = false;
            boss.moving = false;
            let core_pos = boss.weak_spot_world();
            if let Ok((mut sp, ..)) = visuals.get_mut(boss.weak_sprite) {
                if let Some(s) = sprites.as_deref() {
                    sp.image = s.rail_boss_blocks_destroyed.clone();
                }
                sp.color = Color::WHITE;
            }
            if let Ok((_, _, mut vis)) = visuals.get_mut(boss.weak_tv_sprite) {
                *vis = Visibility::Hidden;
            }
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            emit_vfx(
                &mut io.vfx,
                VfxEvent::Explosion {
                    pos: core_pos,
                    radius: 48.0,
                },
            );
            emit_vfx(&mut io.vfx, VfxEvent::BarrelSparks { pos: core_pos });
            emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos: core_pos });
            if let Some(s) = shake.as_deref_mut() {
                s.trauma = s.trauma.max(1.0);
            }
            if !boss.victory_triggered {
                boss.victory_triggered = true;
                if let Some(end) = res.extraction.as_deref_mut() {
                    end.finish_in(0.0);
                }
            }
        }

        if boss.weak_dead {
            boss.explosion_counter += dt;
            if boss.explosion_counter > 0.2 {
                let jitter = next_unit(&mut boss.rng) * 0.12;
                boss.explosion_counter -= 0.2 + jitter;
                let rx = (next_unit(&mut boss.rng) * 2.0 - 1.0) * WEAK_EXPLOSION_W;
                let ry = (next_unit(&mut boss.rng) * 2.0 - 1.0) * WEAK_EXPLOSION_H;
                let blast_pos = boss.weak_spot_world() + Vec2::new(rx, ry);
                emit_sfx(&mut io.sfx, Sfx::Explosion);
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::Explosion {
                        pos: blast_pos,
                        radius: 42.0,
                    },
                );
                if let Some(s) = shake.as_deref_mut() {
                    s.trauma = s.trauma.max(0.5);
                }
                if let Some(eb) = io.enemy_booms.as_deref_mut() {
                    eb.write(EnemyExplosion {
                        pos: blast_pos,
                        radius: 32.0,
                        damage: 25,
                    });
                }
                if let Some(thp) = io.terrain_hp.as_deref_mut() {
                    let cx = cell_of(blast_pos.x);
                    let cy = cell_of(blast_pos.y);
                    for dy_c in -1..=1 {
                        for dx_c in -1..=1 {
                            let tx = cx + dx_c;
                            let ty = cy + dy_c;
                            if tx >= 0
                                && ty >= 0
                                && (tx as usize) < io.grid.width
                                && (ty as usize) < io.grid.height
                                && matches!(
                                    damage_terrain_cell(
                                        &mut io.grid,
                                        thp,
                                        tx as usize,
                                        ty as usize,
                                        55,
                                    ),
                                    CellDamageResult::Destroyed(_)
                                )
                                && let Some(dirty) = io.dirty.as_deref_mut()
                            {
                                dirty.0 = true;
                            }
                        }
                    }
                }
            }
        }

        // 7. Decorative animations (`Brovil_TV_01`, `televisions2`, rail gears) & hurt flash tints.
        boss.tv_timer += dt;
        if boss.tv_timer >= ANIM_TV_RATE {
            boss.tv_timer -= ANIM_TV_RATE;
            boss.tv_frame = (boss.tv_frame + 1) % 16;
            if !boss.weak_dead
                && let Ok((mut sp, ..)) = visuals.get_mut(boss.weak_tv_sprite)
            {
                let x = (boss.tv_frame as f32) * 32.0;
                sp.rect = Some(Rect::new(x, 0.0, x + 32.0, 32.0));
            }
        }
        boss.screen_timer += dt;
        if boss.screen_timer >= ANIM_TV_RATE {
            boss.screen_timer -= ANIM_TV_RATE;
            boss.screen_frame = (boss.screen_frame + 1) % 16;
            if let Ok((mut sp, ..)) = visuals.get_mut(boss.screen_sprite) {
                let x = (boss.screen_frame as f32) * 32.0;
                sp.rect = Some(Rect::new(x, 0.0, x + 32.0, 16.0));
            }
        }
        for &wheel in &boss.rail_wheels {
            if let Ok((_, mut tf, _)) = visuals.get_mut(wheel) {
                tf.rotation = Quat::from_rotation_z(boss.wheel_angle);
            }
        }

        let hurt_color = |h: f32| {
            if h > 0.0 {
                Color::srgb(2.0, 0.75, 0.75)
            } else {
                Color::WHITE
            }
        };
        for p in &boss.solids {
            if !p.dead
                && let Ok((mut sp, ..)) = visuals.get_mut(p.sprite)
            {
                sp.color = hurt_color(p.hurt);
            }
        }
        for p in &boss.sheathed {
            if !p.dead
                && let Ok((mut sp, ..)) = visuals.get_mut(p.sprite)
            {
                sp.color = hurt_color(p.hurt);
            }
        }
        for b in &boss.batteries {
            if !b.dead {
                if let Ok((mut sp, ..)) = visuals.get_mut(b.sprite) {
                    sp.color = hurt_color(b.hurt);
                }
            } else {
                for bk in &b.broken {
                    if !bk.dead
                        && let Ok((mut sp, ..)) = visuals.get_mut(bk.sprite)
                    {
                        sp.color = hurt_color(bk.hurt);
                    }
                }
            }
        }
        if !boss.weak_dead
            && let Ok((mut sp, ..)) = visuals.get_mut(boss.weak_sprite)
        {
            sp.color = hurt_color(boss.weak_hurt);
        }

        // 8. Refresh dynamic `grid.caged` cells whenever boss moved or blocks broke.
        if cells_dirty {
            boss.update_cells(&mut io.grid);
        }
    }
}
