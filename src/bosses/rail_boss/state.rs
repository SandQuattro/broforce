//! Runtime state, hit-target shells, and dynamic terrain-cell tracking for [`RailBoss`].

use bevy::prelude::*;

use crate::blows::Shell;
use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

use super::layout_specs::{BATTERY_SPECS, SHEATHED_SPECS};
use super::solid_specs::SOLID_SPECS;
use super::{
    BATTERY_COLLIDER_HALF, MOVER_DISTANCE_LERP, MOVER_SPEED_MAX, MOVER_SPEED_MIN, MOVER_STAY_Y_MAX,
    MOVER_STAY_Y_MIN, WEAK_SPOT_HALF, WEAK_SPOT_LOCAL, WEAK_SPOT_MAX_HP,
};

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

pub(super) struct SolidPieceState {
    pub(super) spec_idx: usize,
    pub(super) hp: i32,
    pub(super) dead: bool,
    pub(super) hurt: f32,
    pub(super) delayed_death: Option<f32>,
    pub(super) sprite: Entity,
}

pub(super) struct SheathedPieceState {
    pub(super) spec_idx: usize,
    pub(super) hp: i32,
    pub(super) dead: bool,
    pub(super) hurt: f32,
    pub(super) indestructible: bool,
    pub(super) trigger_count: u8,
    pub(super) unsheath_delay: f32,
    pub(super) unsheath_frames: u8,
    pub(super) unsheath_counter: f32,
    pub(super) sprite: Entity,
}

pub(super) struct BrokenBatteryBlock {
    pub(super) local: Vec2,
    pub(super) hp: i32,
    pub(super) dead: bool,
    pub(super) hurt: f32,
    pub(super) delayed_death: Option<f32>,
    pub(super) sprite: Entity,
}

pub(super) struct BatteryState {
    pub(super) spec_idx: usize,
    pub(super) hp: i32,
    pub(super) dead: bool,
    pub(super) hurt: f32,
    pub(super) indestructible: bool,
    pub(super) trigger_count: u8,
    pub(super) unsheath_delay: f32,
    pub(super) unsheath_frames: u8,
    pub(super) revealed: bool,
    pub(super) revealing: bool,
    pub(super) firing: bool,
    pub(super) frame: usize,
    pub(super) frame_counter: f32,
    pub(super) think_counter: f32,
    pub(super) barrage_count: usize,
    pub(super) sprite: Entity,
    pub(super) broken: Vec<BrokenBatteryBlock>,
}

pub(super) struct AttachedSaw {
    pub(super) local: Vec2,
    pub(super) holder: Entity,
    pub(super) blade: Entity,
}

#[derive(Clone, Copy)]
pub(super) enum RailHitTarget {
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
    pub(super) explosion_counter: f32,
    pub(super) wheel_angle: f32,
    pub(super) tv_timer: f32,
    pub(super) tv_frame: usize,
    pub(super) screen_timer: f32,
    pub(super) screen_frame: usize,
    pub(super) rng: u32,

    pub(super) solids: Vec<SolidPieceState>,
    pub(super) sheathed: Vec<SheathedPieceState>,
    pub(super) batteries: Vec<BatteryState>,
    pub(super) saws: Vec<AttachedSaw>,
    pub(super) weak_sprite: Entity,
    pub(super) weak_tv_sprite: Entity,
    pub(super) screen_sprite: Entity,
    pub(super) rail_wheels: [Entity; 2],
    pub(super) cells: Vec<(i32, i32)>,
    pub(super) cells_dirty: bool,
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

    pub(super) fn active_shells(&self) -> Vec<(RailHitTarget, Shell)> {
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

    pub(super) fn solid_colliders(&self) -> Vec<(Vec2, Vec2)> {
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

    pub(super) fn update_cells(&mut self, grid: &mut TerrainGrid) {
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

    pub(super) fn lerp_mover_variables(&mut self) {
        let dy = self.pos.y - self.start_pos.y;
        let t = (dy / MOVER_DISTANCE_LERP).clamp(0.0, 1.0);
        let t3 = t * t * t;
        self.speed = MOVER_SPEED_MAX * (1.0 - t3) + MOVER_SPEED_MIN * t3;
        self.stay_out_y = MOVER_STAY_Y_MAX * (1.0 - t3) + MOVER_STAY_Y_MIN * t3;
    }
}

pub(super) fn rect_from_llp(llx: f32, lly: f32, w: f32, h: f32) -> Rect {
    Rect::new(llx, lly - h, llx + w, lly)
}

pub(super) fn battery_frame_rect(frame: usize) -> Rect {
    let x = (frame.min(41) as f32) * 48.0;
    Rect::new(x, 0.0, x + 48.0, 32.0)
}

pub(super) fn sheathed_frame_rect(frame: u8) -> Rect {
    let x = (frame.min(7) as f32) * 16.0;
    Rect::new(x, 0.0, x + 16.0, 16.0)
}
