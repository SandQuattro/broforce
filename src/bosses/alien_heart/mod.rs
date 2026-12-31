//! `Elevator Stack Alien Heart` (`DoodadType.AlienBoss = 67`, `variation = 1`):
//! the towering segmented alien spine supporting `BossSlugHeart` (`SLUG _ HEART ^_^`)
//! in Amazon Mission 5 (`Mosquito Boss` / `level_amazon_boss`).
//!
//! Ported 1-to-1 from `WallOfGunStacks.cs`, `GunStack.cs`, `BossBlockPiece.cs`,
//! `DamageRelay.cs`, `BossWeakSpot.cs`, and `BossSlugHeart.cs`:
//! - 10 stacked `GunStack` segments (`Stack 0..=9`) at `root + (24, y)` spanning 4 columns
//!   (64 px wide), with articulated `WormLeg` appendages on `Stack 2..=7`, `Jaw Tendons`
//!   behind each `Motor`, and `Teeth` + `ForegroundPies 1` framing `BossSlugHeart` atop `Stack 9`.
//! - When the player approaches (`WallOfGunStacks`: `lookOff=(-16, 128)`, `rng=(160, 256)`,
//!   `dir=-1`), `Stack 1..=6` open upward in a staggered wave (`0.0..2.5 s`).
//! - Destroying a stack's `Motor` (volatile explosion, `90 HP` base / `65 HP` segments) spawns
//!   its `BrokenState` (`16x16` rubble blocks, `5 HP` each) and collapses that stack's extension.
//!   Once its rubble clears, every stack above falls under gravity (`1000 px/s²`), bringing
//!   `BossSlugHeart` (`60 HP`) down into firing range.
//! - `BossSlugHeart` pulses through its 10-frame `128x128` sheet (`0.045 s/frame`, `0.275 s`
//!   pause on frame 0), emitting `Sfx::HeartBeat` on frame 1. Destroying it swaps to the
//!   damaged heart sheet, hides `ForegroundPies 1`, plays chain explosions across `±48 px`
//!   for `6.0 s` (`levelFinishDelay`), and completes the mission.

mod spawn;
mod specs;
mod update;
mod visuals;

use bevy::prelude::*;

use crate::blows::Shell;
use crate::doodads::Z_DOODAD;
use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

use specs::STACK_SPECS;

pub use spawn::spawn;
pub use update::{strike_alien_heart, update_alien_heart};

const Z_HEART_BASE: f32 = Z_DOODAD + 1.5;

/// `WallOfGunStacks` sight parameters on `Elevator Stack Alien Heart`.
const LOOK_OFFSET: Vec2 = Vec2::new(-16.0, 128.0);
const LOOK_RANGE: Vec2 = Vec2::new(160.0, 256.0);
const THINK_RATE: f32 = 0.25;

/// `GunStack` physics constants.
const STACK_X_OFFSET: f32 = 24.0;
const FALL_GRAVITY: f32 = 1000.0;
const MAX_FALL_SPEED: f32 = 800.0;
const HURT_TIME: f32 = 0.05;

/// `BossSlugHeart` constants from `Elevator Stack Alien Heart` prefab.
pub const HEART_MAX_HP: i32 = 60;
const HEART_LOCAL_POS: Vec2 = Vec2::new(0.0, 70.0);
const HEART_SPRITE_OFFSET: Vec2 = Vec2::new(-1.0, 0.0);
const HEART_COLLIDER_CENTER: Vec2 = Vec2::new(1.5, -8.0);
const HEART_COLLIDER_HALF: Vec2 = Vec2::new(25.5, 24.5);
const HEART_FRAME_TIME: f32 = 0.045;
const HEART_PAUSE_TIME: f32 = 0.275;
const HEART_FRAMES: usize = 10;
const HEART_FINISH_DELAY: f32 = 6.0;
const HEART_EXPLOSION_W: f32 = 48.0;
const HEART_EXPLOSION_H: f32 = 48.0;
const HEART_EXPLOSION_OFF_Y: f32 = -32.0;

struct RubbleBlock {
    local_pos: Vec2,
    hp: i32,
    hurt: f32,
    sprite: Entity,
}

struct LegVisual {
    side: f32,
    phase: f32,
    segs: [Entity; 3],
}

struct SpineStack {
    spec_idx: usize,
    y: f32,
    vel_y: f32,
    open_offset: f32,
    open_vel: f32,
    opening: bool,
    delay: f32,
    motor_hp: i32,
    motor_alive: bool,
    motor_hurt: f32,
    motor_sprite: Entity,
    tendon_sprite: Entity,
    legs: Vec<LegVisual>,
    rubble: Vec<RubbleBlock>,
}

struct CrownTooth {
    local_x: f32,
    hp: i32,
    hurt: f32,
    sprite: Entity,
}

#[derive(Component)]
pub struct AlienHeartBoss {
    pub root: Vec2,
    pub opened: bool,
    think_timer: f32,
    stacks: Vec<SpineStack>,
    /// `Stack 9`: carries the 4 teeth, `ForegroundPies 1`, and `BossSlugHeart`.
    pub crown_y: f32,
    crown_vel_y: f32,
    teeth: Vec<CrownTooth>,
    pub heart_hp: i32,
    pub heart_max_hp: i32,
    heart_hurt: f32,
    pub dead: bool,
    heart_sprite: Entity,
    pipes_sprite: Option<Entity>,
    heart_frame: usize,
    heart_last_frame: Option<usize>,
    heart_anim_timer: f32,
    heart_pause_timer: f32,
    hp_bar_spawned: bool,
    death_timer: f32,
    explosion_timer: f32,
    rng: u32,
    leg_clock: f32,
    cells: Vec<(i32, i32)>,
}

impl AlienHeartBoss {
    /// World center of the beating heart (`SLUG _ HEART ^_^`).
    pub fn heart_world_pos(&self) -> Vec2 {
        Vec2::new(self.root.x + STACK_X_OFFSET, self.crown_y) + HEART_LOCAL_POS
    }

    /// World-space damage shell of the heart core.
    pub fn heart_shell(&self) -> Shell {
        Shell {
            center: self.heart_world_pos() + HEART_COLLIDER_CENTER,
            half: HEART_COLLIDER_HALF,
            round: 0.0,
        }
    }

    /// Count of still-intact spine stack motors (`Stack 0..=8`).
    #[cfg(test)]
    pub fn intact_motors(&self) -> usize {
        self.stacks.iter().filter(|s| s.motor_alive).count()
    }

    /// Count of still-alive rubble blocks across all broken spine stacks.
    #[cfg(test)]
    pub fn rubble_count(&self) -> usize {
        self.stacks.iter().map(|s| s.rubble.len()).sum()
    }

    fn stack_center_x(&self) -> f32 {
        self.root.x + STACK_X_OFFSET
    }

    fn stack_top(&self, stack: &SpineStack) -> Option<f32> {
        let spec = &STACK_SPECS[stack.spec_idx];
        if stack.motor_alive {
            Some(stack.y + stack.open_offset + spec.motor_box_center.y + spec.motor_box_half.y)
        } else {
            stack
                .rubble
                .iter()
                .map(|r| stack.y + stack.open_offset + r.local_pos.y + 8.0)
                .reduce(f32::max)
        }
    }

    fn terrain_floor_y(&self, grid: &TerrainGrid, from_y: f32) -> f32 {
        let cx = self.stack_center_x();
        let mut best = -300.0_f32;
        for i in 0..4 {
            let sx = cx - 24.0 + i as f32 * TILE;
            let col = cell_of(sx);
            let start_row = cell_of(from_y + 8.0).min(grid.height as i32 - 1);
            let min_row = (start_row - 5).max(0);
            for row in (min_row..=start_row).rev() {
                if grid.is_solid_cell_only(col, row) {
                    let top = row as f32 * TILE + TILE * 0.5;
                    if top <= from_y + 8.5 {
                        best = best.max(top);
                        break;
                    }
                }
            }
        }
        best
    }

    fn active_shells(&self) -> Vec<(HeartHitTarget, Shell)> {
        let mut out = Vec::new();
        let cx = self.stack_center_x();
        for (si, stack) in self.stacks.iter().enumerate() {
            let spec = &STACK_SPECS[stack.spec_idx];
            let base = Vec2::new(cx, stack.y + stack.open_offset);
            if stack.motor_alive {
                out.push((
                    HeartHitTarget::Motor(si),
                    Shell {
                        center: base + spec.motor_box_center,
                        half: spec.motor_box_half,
                        round: 0.0,
                    },
                ));
            } else {
                for (ri, r) in stack.rubble.iter().enumerate() {
                    out.push((
                        HeartHitTarget::Rubble(si, ri),
                        Shell {
                            center: base + r.local_pos,
                            half: Vec2::splat(8.0),
                            round: 0.0,
                        },
                    ));
                }
            }
        }
        for (ti, tooth) in self.teeth.iter().enumerate() {
            out.push((
                HeartHitTarget::Tooth(ti),
                Shell {
                    center: Vec2::new(cx + tooth.local_x, self.crown_y + 8.0),
                    half: Vec2::splat(8.0),
                    round: 0.0,
                },
            ));
        }
        if !self.dead {
            out.push((HeartHitTarget::Heart, self.heart_shell()));
        }
        out
    }

    fn update_cells(&mut self, grid: &mut TerrainGrid) {
        for cell in &self.cells {
            grid.caged.remove(cell);
        }
        self.cells.clear();
        let shells: Vec<Shell> = self
            .active_shells()
            .into_iter()
            .filter(|(t, _)| !matches!(t, HeartHitTarget::Heart))
            .map(|(_, s)| s)
            .collect();
        let min_col = cell_of(self.stack_center_x() - 32.0);
        let max_col = cell_of(self.stack_center_x() + 32.0);
        let min_row = cell_of(self.root.y - 72.0).max(0);
        let max_row = cell_of(self.crown_y + 32.0).min(grid.height as i32 - 1);
        for row in min_row..=max_row {
            for col in min_col..=max_col {
                if grid.is_solid_cell_only(col, row) {
                    continue;
                }
                let mid = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                if shells
                    .iter()
                    .any(|s| (mid - s.center).abs().cmplt(s.half).all())
                {
                    grid.caged.insert((col, row));
                    self.cells.push((col, row));
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
enum HeartHitTarget {
    Motor(usize),
    Rubble(usize, usize),
    Tooth(usize),
    Heart,
}

fn rect_from_llp(llx: f32, lly: f32, w: f32, h: f32) -> Rect {
    Rect::new(llx, lly - h, llx + w, lly)
}

fn heart_frame_rect(frame: usize) -> Rect {
    let col = (frame % 4) as f32;
    let row = (frame / 4) as f32;
    Rect::new(
        col * 128.0,
        row * 128.0,
        (col + 1.0) * 128.0,
        (row + 1.0) * 128.0,
    )
}
