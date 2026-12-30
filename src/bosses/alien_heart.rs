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

use bevy::prelude::*;

use super::{BossFightRes, BossIo, InteractiveSprites, fill_boss_bar, spawn_named_boss_bar};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{HeroPlace, Z_DOODAD};
use crate::enemies::BossHpBarFill;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Player};
use crate::terrain::{CellDamageResult, TerrainGrid, damage_terrain_cell};
use crate::triggers::view_half;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx, next_unit};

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

/// Exact prefab specification for each of the 9 spine stacks (`Stack 0..=8`).
struct StackSpec {
    init_y: f32,
    open_amount: f32,
    open_speed: f32,
    delay: f32,
    in_wogs: bool,
    motor_hp: i32,
    /// `(left, top, width, height)` in `Alien Heart Elevator` (128x512).
    motor_rect: [f32; 4],
    motor_sprite_off: Vec2,
    motor_box_center: Vec2,
    motor_box_half: Vec2,
    tendon_rect: [f32; 4],
    tendon_sprite_off: Vec2,
    /// Bottom Y of the 2x4 `BrokenState` block grid in `Alien Heart Elevator Damaged`.
    rubble_lly_top: f32,
    rubble_rows: usize,
    rubble_base_y: f32,
    has_legs: bool,
}

const STACK_SPECS: [StackSpec; 9] = [
    // Stack 0: 64x64 deep base anchor (box [-64..0], sprite 64x80 at off (0,-24)).
    StackSpec {
        init_y: -8.0,
        open_amount: 16.0,
        open_speed: 80.0,
        delay: 0.0,
        in_wogs: false,
        motor_hp: 90,
        motor_rect: [0.0, 432.0, 64.0, 80.0],
        motor_sprite_off: Vec2::new(0.0, -24.0),
        motor_box_center: Vec2::new(0.0, -32.0),
        motor_box_half: Vec2::new(32.0, 32.0),
        tendon_rect: [0.0, 96.0, 64.0, 48.0],
        tendon_sprite_off: Vec2::new(0.0, 22.5),
        rubble_lly_top: 416.0,
        rubble_rows: 4,
        rubble_base_y: -64.0,
        has_legs: false,
    },
    // Stack 1..5: standard 64x32 body segments (sprite 64x64 llp=(0,416)).
    StackSpec {
        init_y: -8.0,
        open_amount: 16.0,
        open_speed: 80.0,
        delay: 0.0,
        in_wogs: true,
        motor_hp: 65,
        motor_rect: [0.0, 352.0, 64.0, 64.0],
        motor_sprite_off: Vec2::new(0.0, 16.0),
        motor_box_center: Vec2::new(0.0, 16.0),
        motor_box_half: Vec2::new(32.0, 16.0),
        tendon_rect: [0.0, 88.0, 64.0, 56.0],
        tendon_sprite_off: Vec2::new(0.0, 28.0),
        rubble_lly_top: 416.0,
        rubble_rows: 2,
        rubble_base_y: 0.0,
        has_legs: false,
    },
    StackSpec {
        init_y: 24.0,
        open_amount: 16.0,
        open_speed: 80.0,
        delay: 0.5,
        in_wogs: true,
        motor_hp: 65,
        motor_rect: [0.0, 352.0, 64.0, 64.0],
        motor_sprite_off: Vec2::new(0.0, 16.0),
        motor_box_center: Vec2::new(0.0, 16.0),
        motor_box_half: Vec2::new(32.0, 16.0),
        tendon_rect: [0.0, 88.0, 64.0, 56.0],
        tendon_sprite_off: Vec2::new(0.0, 28.0),
        rubble_lly_top: 416.0,
        rubble_rows: 2,
        rubble_base_y: 0.0,
        has_legs: true,
    },
    StackSpec {
        init_y: 56.0,
        open_amount: 16.0,
        open_speed: 80.0,
        delay: 1.0,
        in_wogs: true,
        motor_hp: 65,
        motor_rect: [0.0, 352.0, 64.0, 64.0],
        motor_sprite_off: Vec2::new(0.0, 16.0),
        motor_box_center: Vec2::new(0.0, 16.0),
        motor_box_half: Vec2::new(32.0, 16.0),
        tendon_rect: [0.0, 88.0, 64.0, 56.0],
        tendon_sprite_off: Vec2::new(0.0, 28.0),
        rubble_lly_top: 416.0,
        rubble_rows: 2,
        rubble_base_y: 0.0,
        has_legs: true,
    },
    StackSpec {
        init_y: 88.0,
        open_amount: 16.0,
        open_speed: 80.0,
        delay: 1.5,
        in_wogs: true,
        motor_hp: 65,
        motor_rect: [0.0, 352.0, 64.0, 64.0],
        motor_sprite_off: Vec2::new(0.0, 16.0),
        motor_box_center: Vec2::new(0.0, 16.0),
        motor_box_half: Vec2::new(32.0, 16.0),
        tendon_rect: [0.0, 88.0, 64.0, 56.0],
        tendon_sprite_off: Vec2::new(0.0, 28.0),
        rubble_lly_top: 416.0,
        rubble_rows: 2,
        rubble_base_y: 0.0,
        has_legs: true,
    },
    StackSpec {
        init_y: 120.0,
        open_amount: 16.0,
        open_speed: 80.0,
        delay: 2.0,
        in_wogs: true,
        motor_hp: 65,
        motor_rect: [0.0, 352.0, 64.0, 64.0],
        motor_sprite_off: Vec2::new(0.0, 16.0),
        motor_box_center: Vec2::new(0.0, 16.0),
        motor_box_half: Vec2::new(32.0, 16.0),
        tendon_rect: [0.0, 88.0, 64.0, 56.0],
        tendon_sprite_off: Vec2::new(0.0, 28.0),
        rubble_lly_top: 416.0,
        rubble_rows: 2,
        rubble_base_y: 0.0,
        has_legs: true,
    },
    // Stack 6: upper rib transition (llp=(0,352), 64x64).
    StackSpec {
        init_y: 152.0,
        open_amount: 16.0,
        open_speed: 80.0,
        delay: 2.5,
        in_wogs: true,
        motor_hp: 65,
        motor_rect: [0.0, 288.0, 64.0, 64.0],
        motor_sprite_off: Vec2::new(0.0, 16.0),
        motor_box_center: Vec2::new(0.0, 16.0),
        motor_box_half: Vec2::new(32.0, 16.0),
        tendon_rect: [0.0, 88.0, 64.0, 56.0],
        tendon_sprite_off: Vec2::new(0.0, 28.0),
        rubble_lly_top: 384.0,
        rubble_rows: 2,
        rubble_base_y: 0.0,
        has_legs: true,
    },
    // Stack 7: neck segment (llp=(0,288), 64x32).
    StackSpec {
        init_y: 184.0,
        open_amount: 32.0,
        open_speed: 80.0,
        delay: 3.0,
        in_wogs: false,
        motor_hp: 65,
        motor_rect: [0.0, 256.0, 64.0, 32.0],
        motor_sprite_off: Vec2::new(0.0, 16.0),
        motor_box_center: Vec2::new(0.0, 16.0),
        motor_box_half: Vec2::new(32.0, 16.0),
        tendon_rect: [0.0, 88.0, 64.0, 56.0],
        tendon_sprite_off: Vec2::new(0.0, 28.0),
        rubble_lly_top: 272.0,
        rubble_rows: 2,
        rubble_base_y: 0.0,
        has_legs: true,
    },
    // Stack 8: jaw collar right below the Heart crown (llp=(0,256), 64x32).
    StackSpec {
        init_y: 216.0,
        open_amount: 32.0,
        open_speed: 80.0,
        delay: 3.5,
        in_wogs: false,
        motor_hp: 65,
        motor_rect: [0.0, 224.0, 64.0, 32.0],
        motor_sprite_off: Vec2::new(0.0, 16.0),
        motor_box_center: Vec2::new(0.0, 16.0),
        motor_box_half: Vec2::new(32.0, 16.0),
        tendon_rect: [0.0, 96.0, 64.0, 48.0],
        tendon_sprite_off: Vec2::new(0.0, 24.0),
        rubble_lly_top: 240.0,
        rubble_rows: 2,
        rubble_base_y: 0.0,
        has_legs: false,
    },
];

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

pub fn spawn(commands: &mut Commands, sprites: &InteractiveSprites, root: Vec2) {
    let cx = root.x + STACK_X_OFFSET;
    let mut stacks = Vec::with_capacity(STACK_SPECS.len());

    for (si, spec) in STACK_SPECS.iter().enumerate() {
        let y = root.y + spec.init_y;
        let tendon_z = Z_HEART_BASE - 0.30 + si as f32 * 0.005;
        let motor_z = Z_HEART_BASE + si as f32 * 0.02;

        let [tl, tt, tw, th] = spec.tendon_rect;
        let tendon_sprite = commands
            .spawn((
                Sprite {
                    image: sprites.alien_heart_elevator.clone(),
                    rect: Some(Rect::new(tl, tt, tl + tw, tt + th)),
                    custom_size: Some(Vec2::new(tw, th)),
                    ..default()
                },
                Transform::from_xyz(
                    cx + spec.tendon_sprite_off.x,
                    y + spec.tendon_sprite_off.y,
                    tendon_z,
                ),
            ))
            .id();

        let [ml, mt, mw, mh] = spec.motor_rect;
        let motor_sprite = commands
            .spawn((
                Sprite {
                    image: sprites.alien_heart_elevator.clone(),
                    rect: Some(Rect::new(ml, mt, ml + mw, mt + mh)),
                    custom_size: Some(Vec2::new(mw, mh)),
                    ..default()
                },
                Transform::from_xyz(
                    cx + spec.motor_sprite_off.x,
                    y + spec.motor_sprite_off.y,
                    motor_z,
                ),
            ))
            .id();

        let mut legs = Vec::new();
        if spec.has_legs {
            // `WormLeg1` (right, side=+1) & `WormLeg2` (left, side=-1) at `(±26, +22)`.
            for (li, side) in [1.0_f32, -1.0_f32].into_iter().enumerate() {
                let leg_z = Z_HEART_BASE + 0.30 + si as f32 * 0.01 + li as f32 * 0.004;
                let seg_rects = [
                    rect_from_llp(67.0, 510.0, 22.0, 8.0),
                    rect_from_llp(90.0, 510.0, 17.0, 8.0),
                    rect_from_llp(110.0, 510.0, 18.0, 8.0),
                ];
                let seg_sizes = [
                    Vec2::new(22.0, 8.0),
                    Vec2::new(17.0, 8.0),
                    Vec2::new(18.0, 8.0),
                ];
                let mut segs = [Entity::PLACEHOLDER; 3];
                for j in 0..3 {
                    segs[j] = commands
                        .spawn((
                            Sprite {
                                image: sprites.alien_heart_elevator.clone(),
                                rect: Some(seg_rects[j]),
                                custom_size: Some(seg_sizes[j]),
                                flip_x: side < 0.0,
                                ..default()
                            },
                            Transform::from_xyz(
                                cx + side * (26.0 + j as f32 * 12.0),
                                y + 22.0,
                                leg_z + j as f32 * 0.001,
                            ),
                        ))
                        .id();
                }
                legs.push(LegVisual {
                    side,
                    phase: si as f32 * 0.9 + li as f32 * 1.7,
                    segs,
                });
            }
        }

        stacks.push(SpineStack {
            spec_idx: si,
            y,
            vel_y: 0.0,
            open_offset: 0.0,
            open_vel: 0.0,
            opening: false,
            delay: spec.delay,
            motor_hp: spec.motor_hp,
            motor_alive: true,
            motor_hurt: 0.0,
            motor_sprite,
            tendon_sprite,
            legs,
            rubble: Vec::new(),
        });
    }

    let crown_y = root.y + 248.0;
    let mut teeth = Vec::with_capacity(4);
    for (ti, (lx, llx)) in [
        (-24.0_f32, 0.0_f32),
        (-8.0, 16.0),
        (8.0, 32.0),
        (24.0, 48.0),
    ]
    .into_iter()
    .enumerate()
    {
        let sprite = commands
            .spawn((
                Sprite {
                    image: sprites.alien_heart_elevator.clone(),
                    rect: Some(rect_from_llp(llx, 224.0, 16.0, 28.0)),
                    custom_size: Some(Vec2::new(16.0, 28.0)),
                    ..default()
                },
                Transform::from_xyz(
                    cx + lx,
                    crown_y + 14.0,
                    Z_HEART_BASE + 0.70 + ti as f32 * 0.005,
                ),
            ))
            .id();
        teeth.push(CrownTooth {
            local_x: lx,
            hp: 15,
            hurt: 0.0,
            sprite,
        });
    }

    let heart_pos = Vec2::new(cx, crown_y) + HEART_LOCAL_POS + HEART_SPRITE_OFFSET;
    let heart_sprite = commands
        .spawn((
            Sprite {
                image: sprites.alien_heart_bottom.clone(),
                rect: Some(heart_frame_rect(0)),
                custom_size: Some(Vec2::new(128.0, 128.0)),
                ..default()
            },
            Transform::from_xyz(heart_pos.x, heart_pos.y, Z_HEART_BASE + 0.40),
        ))
        .id();

    let pipes_pos = Vec2::new(cx + 2.0 - 1.0, crown_y + 10.0 + 32.0);
    let pipes_sprite = commands
        .spawn((
            Sprite {
                image: sprites.alien_heart_pipes.clone(),
                rect: Some(Rect::new(0.0, 0.0, 128.0, 64.0)),
                custom_size: Some(Vec2::new(128.0, 64.0)),
                ..default()
            },
            Transform::from_xyz(pipes_pos.x, pipes_pos.y, Z_HEART_BASE + 0.60),
        ))
        .id();

    commands.spawn((
        AlienHeartBoss {
            root,
            opened: false,
            think_timer: 0.0,
            stacks,
            crown_y,
            crown_vel_y: 0.0,
            teeth,
            heart_hp: HEART_MAX_HP,
            heart_max_hp: HEART_MAX_HP,
            heart_hurt: 0.0,
            dead: false,
            heart_sprite,
            pipes_sprite: Some(pipes_sprite),
            heart_frame: 0,
            heart_last_frame: None,
            heart_anim_timer: 0.0,
            heart_pause_timer: 0.0,
            hp_bar_spawned: false,
            death_timer: 0.0,
            explosion_timer: 0.0,
            rng: 0xA11E_4EA7,
            leg_clock: 0.0,
            cells: Vec::new(),
        },
        Transform::from_xyz(root.x, root.y, Z_HEART_BASE),
    ));
}

fn spawn_stack_rubble(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    stack: &mut SpineStack,
    cx: f32,
) {
    let spec = &STACK_SPECS[stack.spec_idx];
    let z_base = Z_HEART_BASE + stack.spec_idx as f32 * 0.02;
    let mut seq = 0u32;
    for row in 0..spec.rubble_rows {
        let local_y = spec.rubble_base_y + 8.0 + row as f32 * 16.0;
        let lly = spec.rubble_lly_top + 16.0 - row as f32 * 16.0;
        for col in 0..4 {
            let local_x = -24.0 + col as f32 * 16.0;
            let llx = col as f32 * 16.0;
            let sprite = commands
                .spawn((
                    Sprite {
                        image: sprites.alien_heart_elevator_damaged.clone(),
                        rect: Some(rect_from_llp(llx, lly.clamp(16.0, 512.0), 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        ..default()
                    },
                    Transform::from_xyz(
                        cx + local_x,
                        stack.y + stack.open_offset + local_y,
                        z_base + seq as f32 * 0.001,
                    ),
                ))
                .id();
            seq += 1;
            stack.rubble.push(RubbleBlock {
                local_pos: Vec2::new(local_x, local_y),
                hp: 5,
                hurt: 0.0,
                sprite,
            });
        }
    }
}

/// Applies bullets, melee `StrikeBox`es, and explosions (`Blows`) to every
/// intact `Motor`, `BrokenState` rubble block, `Teeth` piece, and `BossSlugHeart`.
pub fn strike_alien_heart(mut blows: Blows, mut bosses: Query<&mut AlienHeartBoss>) {
    let mut boss_list: Vec<_> = bosses.iter_mut().collect();
    let mut targets = Vec::new();
    let mut shells = Vec::new();
    for (bi, boss) in boss_list.iter().enumerate() {
        for (t, sh) in boss.active_shells() {
            targets.push((bi, t));
            shells.push(sh);
        }
    }
    if shells.is_empty() {
        return;
    }
    for (idx, dmg) in blows.at(&shells) {
        let (bi, target) = targets[idx];
        let boss = &mut *boss_list[bi];
        match target {
            HeartHitTarget::Motor(si) => {
                let s = &mut boss.stacks[si];
                if s.motor_alive {
                    s.motor_hp -= dmg;
                    s.motor_hurt = HURT_TIME;
                }
            }
            HeartHitTarget::Rubble(si, ri) => {
                if let Some(r) = boss.stacks[si].rubble.get_mut(ri) {
                    r.hp -= dmg;
                    r.hurt = HURT_TIME;
                }
            }
            HeartHitTarget::Tooth(ti) => {
                if let Some(t) = boss.teeth.get_mut(ti) {
                    t.hp -= dmg;
                    t.hurt = HURT_TIME;
                }
            }
            HeartHitTarget::Heart => {
                if !boss.dead {
                    boss.heart_hp -= dmg;
                    boss.heart_hurt = HURT_TIME;
                }
            }
        }
    }
}

/// Updates `AlienHeartBoss`: `WallOfGunStacks` wakeup, `GunStack` opening &
/// gravity collapse, `BossSlugHeart` animation + heartbeat SFX, damage/rubble
/// transitions, death chain explosions, and mission victory after `6.0 s`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_alien_heart(
    mut commands: Commands,
    time: Res<Time>,
    sprites: Option<Res<InteractiveSprites>>,
    mut io: BossIo,
    mut res: BossFightRes,
    mut shake: Option<ResMut<CameraShake>>,
    hero: HeroPlace,
    cam_q: Query<(Entity, &Transform), With<ParallaxCamera>>,
    mut bosses: Query<&mut AlienHeartBoss>,
    mut bars: Query<
        (&BossHpBarFill, &mut Sprite, &mut Transform),
        (Without<Player>, Without<ParallaxCamera>),
    >,
    mut visuals: Query<
        (&mut Transform, &mut Sprite),
        (
            Without<Player>,
            Without<ParallaxCamera>,
            Without<BossHpBarFill>,
        ),
    >,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let hero_feet = hero.feet();
    let cam = cam_q.single().ok();

    for mut boss in &mut bosses {
        let boss = &mut *boss;
        let cx = boss.stack_center_x();
        boss.leg_clock += dt;

        // 1. `WallOfGunStacks.Update` / `Think`: open `Stack 1..=6` when player approaches.
        if !boss.opened {
            boss.think_timer += dt;
            if boss.think_timer >= THINK_RATE {
                boss.think_timer -= THINK_RATE;
                let near = hero_feet.is_some_and(|hf| {
                    let look = boss.root + LOOK_OFFSET;
                    let d = hf - look;
                    d.x <= 8.0 && d.x >= -LOOK_RANGE.x && d.y.abs() <= LOOK_RANGE.y
                });
                let hurt = boss.heart_hp < boss.heart_max_hp
                    || boss
                        .stacks
                        .iter()
                        .any(|s| s.motor_hp < STACK_SPECS[s.spec_idx].motor_hp);
                if near || hurt {
                    boss.opened = true;
                    for s in &mut boss.stacks {
                        if STACK_SPECS[s.spec_idx].in_wogs {
                            s.opening = true;
                        }
                    }
                }
            }
        }

        // Spawn boss HP bar once awakened.
        if boss.opened && !boss.hp_bar_spawned {
            boss.hp_bar_spawned = true;
            if let Some((cam_e, _)) = cam {
                spawn_named_boss_bar(
                    &mut commands,
                    cam_e,
                    res.hud.as_deref(),
                    "HEART OF THE HIVE",
                );
            }
        }

        // 2. Process destroyed motors, rubble, and teeth.
        for si in 0..boss.stacks.len() {
            let mut broke_motor = false;
            {
                let s = &mut boss.stacks[si];
                s.motor_hurt = (s.motor_hurt - dt).max(0.0);
                if s.motor_alive && s.motor_hp <= 0 {
                    s.motor_alive = false;
                    s.opening = false;
                    broke_motor = true;
                    commands.entity(s.motor_sprite).try_despawn();
                    for leg in s.legs.drain(..) {
                        for e in leg.segs {
                            commands.entity(e).try_despawn();
                        }
                    }
                    let pos = Vec2::new(cx, s.y + s.open_offset + 16.0);
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 24.0 });
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::BloodDrop {
                            pos,
                            vel: Vec2::new(-40.0, 90.0),
                        },
                    );
                    if let Some(sh) = shake.as_deref_mut() {
                        sh.add(0.25);
                    }
                }
            }
            if broke_motor && let Some(sp) = sprites.as_deref() {
                spawn_stack_rubble(&mut commands, sp, &mut boss.stacks[si], cx);
            }

            let s = &mut boss.stacks[si];
            let mut i = 0;
            while i < s.rubble.len() {
                s.rubble[i].hurt = (s.rubble[i].hurt - dt).max(0.0);
                if s.rubble[i].hp <= 0 {
                    let r = s.rubble.remove(i);
                    let pos = Vec2::new(cx + r.local_pos.x, s.y + s.open_offset + r.local_pos.y);
                    commands.entity(r.sprite).try_despawn();
                    emit_sfx(&mut io.sfx, Sfx::FleshBreak);
                    emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos });
                } else {
                    i += 1;
                }
            }
        }

        let mut ti = 0;
        while ti < boss.teeth.len() {
            boss.teeth[ti].hurt = (boss.teeth[ti].hurt - dt).max(0.0);
            if boss.teeth[ti].hp <= 0 {
                let t = boss.teeth.remove(ti);
                let pos = Vec2::new(cx + t.local_x, boss.crown_y + 12.0);
                commands.entity(t.sprite).try_despawn();
                emit_sfx(&mut io.sfx, Sfx::FleshBreak);
                emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos });
            } else {
                ti += 1;
            }
        }

        // 3. `GunStack.Update`: vertical support & gravity collapse bottom-up (`Stack 0..=8`, then `Stack 9`).
        let mut support_top = boss.terrain_floor_y(&io.grid, boss.stacks[0].y - 64.0);
        for si in 0..boss.stacks.len() {
            let spec = &STACK_SPECS[boss.stacks[si].spec_idx];
            let terrain_y = if si == 0 {
                boss.terrain_floor_y(&io.grid, boss.stacks[si].y - 64.0) + 64.0
            } else {
                boss.terrain_floor_y(&io.grid, boss.stacks[si].y)
            };
            let ground_h = if si == 0 {
                terrain_y.max(boss.root.y + spec.init_y)
            } else {
                terrain_y.max(support_top)
            };

            let s = &mut boss.stacks[si];
            if s.y > ground_h && s.y > -200.0 {
                s.vel_y = (s.vel_y - FALL_GRAVITY * dt).max(-MAX_FALL_SPEED);
                s.y += s.vel_y * dt;
                if s.y <= ground_h {
                    s.y = ground_h;
                    s.vel_y = 0.0;
                }
            } else if s.y < ground_h {
                s.y = ground_h;
                s.vel_y = 0.0;
            }

            // Extension (`open_offset`) when motor alive, collapse back to 0 when motor destroyed.
            if s.motor_alive {
                if s.opening {
                    if s.delay > 0.0 {
                        s.delay -= dt;
                    } else if s.open_offset < spec.open_amount {
                        s.open_vel = spec.open_speed;
                        s.open_offset += s.open_vel * dt;
                        if s.open_offset >= spec.open_amount {
                            s.open_offset = spec.open_amount;
                            s.open_vel = 0.0;
                            s.opening = false;
                        }
                    }
                }
            } else if s.open_offset > 0.0 {
                s.open_vel = (s.open_vel - FALL_GRAVITY * dt).max(-MAX_FALL_SPEED);
                s.open_offset += s.open_vel * dt;
                if s.open_offset <= 0.0 {
                    s.open_offset = 0.0;
                    s.open_vel = 0.0;
                }
            }

            if let Some(top) = boss.stack_top(&boss.stacks[si]) {
                support_top = support_top.max(top);
            }
        }

        // `Stack 9` (the crown carrying the Heart!) rides atop `support_top` (or terrain).
        let crown_ground = boss
            .terrain_floor_y(&io.grid, boss.crown_y)
            .max(support_top);
        if boss.crown_y > crown_ground && boss.crown_y > -200.0 {
            boss.crown_vel_y = (boss.crown_vel_y - FALL_GRAVITY * dt).max(-MAX_FALL_SPEED);
            boss.crown_y += boss.crown_vel_y * dt;
            if boss.crown_y <= crown_ground {
                boss.crown_y = crown_ground;
                boss.crown_vel_y = 0.0;
            }
        } else if boss.crown_y < crown_ground {
            boss.crown_y = crown_ground;
            boss.crown_vel_y = 0.0;
        }

        // 4. `BossSlugHeart.Update` & `Death`: pulsing animation, heartbeat audio, death chain explosions.
        boss.heart_hurt = (boss.heart_hurt - dt).max(0.0);
        if !boss.dead && boss.heart_hp <= 0 {
            boss.dead = true;
            boss.heart_hp = 0;
            boss.heart_frame = 0;
            boss.death_timer = HEART_FINISH_DELAY;
            boss.explosion_timer = 0.0;
            if let Some(pipes) = boss.pipes_sprite.take() {
                commands.entity(pipes).try_despawn();
            }
            if let (Some(sp), Ok((_, mut hsp))) =
                (sprites.as_deref(), visuals.get_mut(boss.heart_sprite))
            {
                hsp.image = sp.alien_heart_bottom_death.clone();
                hsp.rect = Some(heart_frame_rect(0));
                hsp.color = Color::WHITE;
            }
            let hpos = boss.heart_world_pos();
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            emit_vfx(
                &mut io.vfx,
                VfxEvent::Explosion {
                    pos: hpos,
                    radius: 56.0,
                },
            );
            if let Some(sh) = shake.as_deref_mut() {
                sh.add(0.6);
            }
            if let Some(ext) = res.extraction.as_deref_mut() {
                ext.finish_in(HEART_FINISH_DELAY);
            }
        }

        if boss.dead {
            boss.death_timer = (boss.death_timer - dt).max(0.0);
            boss.explosion_timer += dt;
            if boss.explosion_timer > 0.2 {
                boss.explosion_timer -= 0.2 + next_unit(&mut boss.rng) * 0.12;
                let hpos = boss.heart_world_pos();
                let rx = (next_unit(&mut boss.rng) * 2.0 - 1.0) * HEART_EXPLOSION_W;
                let ry = HEART_EXPLOSION_OFF_Y
                    + (next_unit(&mut boss.rng) * 2.0 - 1.0) * HEART_EXPLOSION_H;
                let pos = hpos + Vec2::new(rx, ry);
                emit_sfx(&mut io.sfx, Sfx::Explosion);
                emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 44.0 });
                if let Some(sh) = shake.as_deref_mut() {
                    sh.add(0.45);
                }
                if let Some(eb) = io.enemy_booms.as_deref_mut() {
                    eb.write(EnemyExplosion {
                        pos,
                        radius: 32.0,
                        damage: 25,
                    });
                }
                // `MapController.DamageGround(this, 55, Explosion, 32f, pos.x, pos.y)`
                if let Some(thp) = io.terrain_hp.as_deref_mut() {
                    let cc = cell_of(pos.x);
                    let cr = cell_of(pos.y);
                    for dy in -2..=2 {
                        for dx in -2..=2 {
                            let gx = cc + dx;
                            let gy = cr + dy;
                            if gx < 0
                                || gy < 0
                                || gx >= io.grid.width as i32
                                || gy >= io.grid.height as i32
                            {
                                continue;
                            }
                            let cell_pos = Vec2::new(gx as f32 * TILE, gy as f32 * TILE);
                            if cell_pos.distance(pos) <= 32.0 {
                                let res = damage_terrain_cell(
                                    &mut io.grid,
                                    thp,
                                    gx as usize,
                                    gy as usize,
                                    55,
                                );
                                if matches!(res, CellDamageResult::Destroyed(_))
                                    && let Some(dirty) = io.dirty.as_deref_mut()
                                {
                                    dirty.0 = true;
                                }
                            }
                        }
                    }
                }
            }
        } else {
            // `AnimatedTexture`: 10 frames @ `0.045 s`, pausing `0.275 s` on frame 0.
            if boss.heart_pause_timer > 0.0 {
                boss.heart_pause_timer -= dt;
            } else {
                boss.heart_anim_timer += dt;
                if boss.heart_anim_timer >= HEART_FRAME_TIME {
                    boss.heart_anim_timer -= HEART_FRAME_TIME;
                    boss.heart_frame = (boss.heart_frame + 1) % HEART_FRAMES;
                    if boss.heart_frame == 0 {
                        boss.heart_pause_timer = HEART_PAUSE_TIME;
                    }
                }
            }
            if boss.heart_frame == 1 && boss.heart_last_frame != Some(1) {
                let visible = cam.is_none_or(|(_, ctf)| {
                    let away = (boss.heart_world_pos() - ctf.translation.truncate()).abs();
                    away.cmple(view_half(ctf) + Vec2::splat(64.0)).all()
                });
                if visible {
                    emit_sfx(&mut io.sfx, Sfx::HeartBeat);
                }
            }
            boss.heart_last_frame = Some(boss.heart_frame);
        }

        // Update Boss HP bar.
        if boss.hp_bar_spawned {
            let ratio = (boss.heart_hp as f32 / boss.heart_max_hp.max(1) as f32).clamp(0.0, 1.0);
            fill_boss_bar(&mut bars, ratio);
        }

        // 5. Sync `grid.caged` & all visual transforms/sprites.
        boss.update_cells(&mut io.grid);

        for s in &boss.stacks {
            let spec = &STACK_SPECS[s.spec_idx];
            let base_y = s.y + s.open_offset;
            if let Ok((mut tf, mut sp)) = visuals.get_mut(s.tendon_sprite) {
                tf.translation.x = cx + spec.tendon_sprite_off.x;
                tf.translation.y = s.y + spec.tendon_sprite_off.y;
                sp.color = if s.motor_hurt > 0.0 {
                    Color::srgb(1.0, 0.35, 0.35)
                } else {
                    Color::WHITE
                };
            }
            if s.motor_alive
                && let Ok((mut tf, mut sp)) = visuals.get_mut(s.motor_sprite)
            {
                tf.translation.x = cx + spec.motor_sprite_off.x;
                tf.translation.y = base_y + spec.motor_sprite_off.y;
                sp.color = if s.motor_hurt > 0.0 {
                    Color::srgb(1.0, 0.35, 0.35)
                } else {
                    Color::WHITE
                };
            }
            // Articulated `WormLeg` animation on `Stack 2..=7`.
            for leg in &s.legs {
                let root = Vec2::new(cx + leg.side * 26.0, base_y + 22.0);
                let a0 = (boss.leg_clock * 3.2 + leg.phase).sin() * 0.35 - 0.15;
                let a1 = a0 + (boss.leg_clock * 3.2 + leg.phase - 0.9).sin() * 0.45 - 0.25;
                let a2 = a1 + (boss.leg_clock * 3.2 + leg.phase - 1.8).sin() * 0.40 - 0.20;
                let p0 = root;
                let p1 = p0 + Vec2::new(leg.side * 16.5 * a0.cos(), 16.5 * a0.sin());
                let p2 = p1 + Vec2::new(leg.side * 10.2 * a1.cos(), 10.2 * a1.sin());
                let poses = [
                    (
                        p0 + Vec2::new(leg.side * 8.0 * a0.cos(), 8.0 * a0.sin()),
                        leg.side * a0,
                    ),
                    (
                        p1 + Vec2::new(leg.side * 4.0 * a1.cos(), 4.0 * a1.sin()),
                        leg.side * a1,
                    ),
                    (
                        p2 + Vec2::new(leg.side * 4.0 * a2.cos(), 4.0 * a2.sin()),
                        leg.side * a2,
                    ),
                ];
                for (j, &(pos, ang)) in poses.iter().enumerate() {
                    if let Ok((mut tf, _)) = visuals.get_mut(leg.segs[j]) {
                        tf.translation.x = pos.x;
                        tf.translation.y = pos.y;
                        tf.rotation = Quat::from_rotation_z(ang);
                    }
                }
            }
            for r in &s.rubble {
                if let Ok((mut tf, mut sp)) = visuals.get_mut(r.sprite) {
                    tf.translation.x = cx + r.local_pos.x;
                    tf.translation.y = base_y + r.local_pos.y;
                    sp.color = if r.hurt > 0.0 {
                        Color::srgb(1.0, 0.35, 0.35)
                    } else {
                        Color::WHITE
                    };
                }
            }
        }

        for t in &boss.teeth {
            if let Ok((mut tf, mut sp)) = visuals.get_mut(t.sprite) {
                tf.translation.x = cx + t.local_x;
                tf.translation.y = boss.crown_y + 14.0;
                sp.color = if t.hurt > 0.0 {
                    Color::srgb(1.0, 0.35, 0.35)
                } else {
                    Color::WHITE
                };
            }
        }

        if let Ok((mut tf, mut sp)) = visuals.get_mut(boss.heart_sprite) {
            let hp = boss.heart_world_pos() + HEART_SPRITE_OFFSET;
            tf.translation.x = hp.x;
            tf.translation.y = hp.y;
            if !boss.dead {
                sp.rect = Some(heart_frame_rect(boss.heart_frame));
                sp.color = if boss.heart_hurt > 0.0 {
                    Color::srgb(1.0, 0.35, 0.35)
                } else {
                    Color::WHITE
                };
            }
        }
        if let Some(pipes) = boss.pipes_sprite
            && let Ok((mut tf, _)) = visuals.get_mut(pipes)
        {
            tf.translation.x = cx + 1.0;
            tf.translation.y = boss.crown_y + 42.0;
        }
    }
}
