//! Shared `ExplosionGroundWave` system (`ExplosionGroundWave.cs`):
//! crawling terrain shockwaves (`Poof`, `Stun`, `Musical`, `Giant`) that follow
//! floor geometry, climb one-cell steps, jump configured gaps, and optionally
//! chew through walls and cross air (`create_air_waves`).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{HeroPlace, Mook, MookExtra, MookKind, stun, unit_in_reach};
use crate::flame_worm::strike_hero;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::{EnemyExplosion, MAX_DT, PlayerFeedback};
use super::{damage_single_cell, spawn_strike};

/// Ground-wave prefab variants matching `ExplosionGroundWave`,
/// `ExplosionShockWave`, `ExplosionMusicalShockWave`, and
/// `ExplosionShockWave Giant`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveKind {
    Poof,
    Stun,
    Musical,
    Giant,
    /// The giant one of Satan: it strikes the hero, and not the enemies.
    Satan,
}

impl WaveKind {
    const fn params(self) -> (f32, f32, f32, i32) {
        // (wave_rate, vertical_range, max_height_loss, ignore_gap_count)
        match self {
            WaveKind::Poof => (0.11, 32.0, 15.0, 0),
            WaveKind::Stun => (0.18, 64.0, 8.0, 1),
            WaveKind::Musical => (0.18, 64.0, 8.0, 1),
            WaveKind::Giant | WaveKind::Satan => (0.08, 80.0, 16.0, 2),
        }
    }

    const fn shake_amount(self) -> f32 {
        match self {
            WaveKind::Musical => 0.3,
            WaveKind::Giant | WaveKind::Satan => 0.4,
            WaveKind::Poof | WaveKind::Stun => 0.0,
        }
    }

    const fn knocks_and_stuns(self) -> bool {
        matches!(self, WaveKind::Stun | WaveKind::Musical)
    }

    const fn damages_ground(self) -> bool {
        matches!(self, WaveKind::Giant | WaveKind::Satan)
    }
}

/// Crawling ground-wave entity stepping 16 px columns outward from `origin`.
#[derive(Component, Debug, Clone)]
pub struct ExplosionGroundWave {
    pub kind: WaveKind,
    pub origin: Vec2,
    pub range: f32,
    pub left_wave: bool,
    pub right_wave: bool,
    pub create_air_waves: bool,
    pub wave_rate: f32,
    pub vertical_range: f32,
    pub max_height_loss: f32,
    pub ignore_gap_count: i32,
    initialized: bool,
    cur_vert_range: f32,
    wave_counter: f32,
    left_col: i32,
    right_col: i32,
    left_row: i32,
    right_row: i32,
    left_count: i32,
    right_count: i32,
    max_count: i32,
    left_gap_count: i32,
    right_gap_count: i32,
    start_eating_terrain: bool,
    marked_cells: Vec<(usize, usize)>,
}

/// Spawns a new `ExplosionGroundWave` crawling left and/or right from `origin`
/// up to `range` world pixels.
pub fn spawn_ground_wave(
    commands: &mut Commands,
    kind: WaveKind,
    origin: Vec2,
    range: f32,
    left: bool,
    right: bool,
) -> Entity {
    let (wave_rate, vertical_range, max_height_loss, ignore_gap_count) = kind.params();
    let max_count = (range / TILE).round().max(1.0) as i32;
    commands
        .spawn((
            ExplosionGroundWave {
                kind,
                origin,
                range,
                left_wave: left,
                right_wave: right,
                create_air_waves: false,
                wave_rate,
                vertical_range,
                max_height_loss,
                ignore_gap_count,
                initialized: false,
                cur_vert_range: vertical_range,
                wave_counter: 0.0,
                left_col: 0,
                right_col: 0,
                left_row: 0,
                right_row: 0,
                left_count: 0,
                right_count: 0,
                max_count,
                left_gap_count: 0,
                right_gap_count: 0,
                start_eating_terrain: kind == WaveKind::Satan,
                marked_cells: Vec::new(),
            },
            Transform::from_xyz(origin.x, origin.y, 0.0),
        ))
        .id()
}

fn world_to_cell(v: f32) -> i32 {
    ((v + TILE * 0.5) / TILE).floor() as i32
}

fn find_ground_row(grid: &TerrainGrid, col: i32, start_row: i32, vert_range: f32) -> Option<i32> {
    if col < 0 || col >= grid.width as i32 || grid.height == 0 {
        return None;
    }
    let start_y = start_row as f32 * TILE;
    let min_y = start_y - vert_range;
    let top_row = start_row.min(grid.height as i32 - 1);
    let min_row = world_to_cell(min_y - TILE * 0.5).max(0);
    for row in (min_row..=top_row).rev() {
        if grid.is_solid(col, row) {
            let top_surface = row as f32 * TILE + TILE * 0.5;
            if start_y - top_surface <= vert_range + 0.5 {
                return Some(row);
            }
        }
    }
    None
}

fn destroy_marked_cells(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    marked: &mut Vec<(usize, usize)>,
) {
    for (tx, ty) in marked.drain(..).rev() {
        let hit_pos = Vec2::new(tx as f32 * TILE, ty as f32 * TILE);
        damage_single_cell(grid, fb, tx, ty, hit_pos, 15);
    }
}

fn mark_or_damage_column(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    marked: &mut Vec<(usize, usize)>,
    col: i32,
    row: i32,
    instant: bool,
) {
    if col < 0 || col >= grid.width as i32 {
        return;
    }
    let tx = col as usize;
    for r in (row - 1)..=(row + 2) {
        if r < 0 || r >= grid.height as i32 {
            continue;
        }
        let ty = r as usize;
        if !grid.is_solid(col, r) {
            continue;
        }
        if instant {
            let hit_pos = Vec2::new(tx as f32 * TILE, ty as f32 * TILE);
            damage_single_cell(grid, fb, tx, ty, hit_pos, 5);
        } else if !marked.contains(&(tx, ty)) {
            marked.push((tx, ty));
        }
    }
}

/// The hero for the wave of an enemy.
struct Prey<'a, 'w> {
    feet: Option<Vec2>,
    booms: &'a mut Option<ResMut<'w, Messages<EnemyExplosion>>>,
}

#[allow(clippy::too_many_arguments)]
fn create_ground_poof(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    mooks: &mut Query<(&mut Mook, &mut MookExtra, &Transform)>,
    prey: &mut Prey,
    wave: &mut ExplosionGroundWave,
    direction: i32,
    height_loss: f32,
) -> bool {
    let (mut cur_col, mut cur_row) = if direction < 0 {
        (wave.left_col, wave.left_row)
    } else {
        (wave.right_col, wave.right_row)
    };
    let next_col = cur_col + direction;
    if next_col < 0 || next_col >= grid.width as i32 {
        return false;
    }

    let damage_ground = wave.kind.damages_ground();
    let mut damaged_this_step = false;

    // Horizontal step/wall check (`ExplosionGroundWave.CreateGroundPoof`).
    if direction != 0 && grid.is_solid(next_col, cur_row) {
        if !grid.is_solid(next_col, cur_row + 1) {
            // One-cell step up: climb onto it cleanly.
            cur_row += 1;
        } else {
            if !damage_ground {
                return false;
            }
            // Giant wave eats into a multi-cell wall.
            cur_row += 1;
            wave.start_eating_terrain = true;
            mark_or_damage_column(grid, fb, &mut wave.marked_cells, next_col, cur_row, true);
            damaged_this_step = true;
        }
    }

    let ground_row = find_ground_row(grid, next_col, cur_row, wave.cur_vert_range);
    if damage_ground && wave.start_eating_terrain && !damaged_this_step {
        let dmg_row = ground_row.map(|g| g + 1).unwrap_or(cur_row);
        mark_or_damage_column(grid, fb, &mut wave.marked_cells, next_col, dmg_row, false);
        damaged_this_step = true;
    }
    if !damaged_this_step && damage_ground && wave.create_air_waves {
        mark_or_damage_column(grid, fb, &mut wave.marked_cells, next_col, cur_row, false);
    }

    let mut ground_y = cur_row as f32 * TILE - TILE * 0.5;
    let mut hit_ground = false;
    if let Some(gy) = ground_row {
        cur_col = next_col;
        ground_y = gy as f32 * TILE + TILE * 0.5;
        cur_row = gy + 1;
        hit_ground = true;
    } else if wave.create_air_waves {
        cur_col = next_col;
    }

    if direction < 0 {
        wave.left_col = cur_col;
        wave.left_row = cur_row;
    } else {
        wave.right_col = cur_col;
        wave.right_row = cur_row;
    }

    if hit_ground || wave.create_air_waves {
        let x_next = cur_col as f32 * TILE;
        if wave.kind == WaveKind::Satan {
            let at = Vec2::new(x_next, ground_y + 10.0);
            let size = MookKind::Regular.unit_size();
            if let Some(feet) = prey.feet
                && unit_in_reach(at, Vec2::new(8.0, 10.0), feet, size)
            {
                strike_hero(prey.booms, feet, 15);
            }
        } else if wave.kind.damages_ground() {
            spawn_strike(
                commands,
                "ground_wave",
                Vec2::new(x_next, ground_y + 24.0),
                Vec2::new(8.0, 24.0),
                15,
                16,
                Vec2::new(0.0, 100.0),
            );
        } else if wave.kind.knocks_and_stuns() {
            let center = Vec2::new(x_next, ground_y + 8.0);
            for (mut mook, mut ex, mtf) in mooks.iter_mut() {
                if !mook.alive {
                    continue;
                }
                let mpos = mtf.translation.truncate();
                if mpos.distance(center) <= 32.0 {
                    let push = if direction != 0 {
                        direction as f32
                    } else if mpos.x >= x_next {
                        1.0
                    } else {
                        -1.0
                    };
                    mook.vel.x = push * 250.0;
                    mook.vel.y = mook.vel.y.max(80.0);
                    mook.grounded = false;
                    stun(&mut mook, &mut ex, 1.2, mpos.x);
                }
            }
        }

        let shake = wave.kind.shake_amount();
        if shake > 0.0
            && let Some(cam_shake) = fb.shake.as_deref_mut()
        {
            cam_shake.add(shake);
        }
        emit_sfx(
            &mut fb.sfx,
            if wave.kind.damages_ground() {
                Sfx::TileBreakStone
            } else {
                Sfx::TileBreakDirt
            },
        );
        emit_vfx(
            &mut fb.vfx,
            VfxEvent::GroundWavePoof {
                pos: Vec2::new(x_next, ground_y),
                height_loss,
                giant: wave.kind.damages_ground(),
            },
        );

        wave.start_eating_terrain = true;
        if direction > 0 {
            wave.right_gap_count = 0;
        } else if direction < 0 {
            wave.left_gap_count = 0;
        }
        if wave.cur_vert_range > 50.0 {
            wave.cur_vert_range -= 8.0;
        }
        return true;
    }

    // Gap handling (`ignorGapCount`).
    if direction < 0 {
        wave.left_gap_count += 1;
        wave.left_col = next_col;
        return wave.left_gap_count <= wave.ignore_gap_count;
    }
    if direction > 0 {
        wave.right_gap_count += 1;
        wave.right_col = next_col;
        return wave.right_gap_count <= wave.ignore_gap_count;
    }
    false
}

/// Steps all active [`ExplosionGroundWave`] entities column by column.
#[allow(clippy::too_many_arguments)]
pub fn update_ground_waves(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut waves: Query<(Entity, &mut ExplosionGroundWave)>,
    mut mooks: Query<(&mut Mook, &mut MookExtra, &Transform)>,
    hero: HeroPlace,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let mut prey = Prey {
        feet: hero.feet(),
        booms: &mut enemy_booms,
    };

    for (entity, mut wave) in &mut waves {
        if !wave.initialized {
            wave.initialized = true;
            wave.max_count = (wave.range / TILE).round().max(1.0) as i32;
            let col = world_to_cell(wave.origin.x);
            let mut row = world_to_cell(wave.origin.y + 2.0);
            // `Awake`: if no low ceiling within 32 px above origin, raise vertical scan by 16 px.
            if !grid.is_solid(col, row + 1) && !grid.is_solid(col, row + 2) {
                wave.cur_vert_range = wave.vertical_range + TILE;
            } else {
                wave.cur_vert_range = wave.vertical_range;
            }
            if let Some(gy) = find_ground_row(&grid, col, row + 1, wave.cur_vert_range) {
                row = gy + 1;
            }
            wave.left_col = col;
            wave.right_col = col;
            wave.left_row = row;
            wave.right_row = row;

            if wave.left_wave && wave.right_wave {
                create_ground_poof(
                    &mut commands,
                    &mut grid,
                    &mut fb,
                    &mut mooks,
                    &mut prey,
                    &mut wave,
                    0,
                    0.0,
                );
                // `instantPoofsCount`.
                let instant = if wave.kind == WaveKind::Satan { 2 } else { 0 };
                for direction in [-1, 1].repeat(instant) {
                    if !(if direction < 0 {
                        wave.left_wave
                    } else {
                        wave.right_wave
                    }) {
                        continue;
                    }
                    let goes_on = create_ground_poof(
                        &mut commands,
                        &mut grid,
                        &mut fb,
                        &mut mooks,
                        &mut prey,
                        &mut wave,
                        direction,
                        0.0,
                    );
                    if direction < 0 {
                        wave.left_wave = goes_on;
                        wave.left_count += 1;
                    } else {
                        wave.right_wave = goes_on;
                        wave.right_count += 1;
                    }
                }
            } else if wave.right_wave {
                wave.right_wave = create_ground_poof(
                    &mut commands,
                    &mut grid,
                    &mut fb,
                    &mut mooks,
                    &mut prey,
                    &mut wave,
                    1,
                    0.0,
                );
                wave.right_count += 1;
                if wave.right_count >= wave.max_count {
                    wave.right_wave = false;
                }
            } else if wave.left_wave {
                wave.left_wave = create_ground_poof(
                    &mut commands,
                    &mut grid,
                    &mut fb,
                    &mut mooks,
                    &mut prey,
                    &mut wave,
                    -1,
                    0.0,
                );
                wave.left_count += 1;
                if wave.left_count >= wave.max_count {
                    wave.left_wave = false;
                }
            }
            continue;
        }

        wave.wave_counter += dt;
        if wave.wave_counter < wave.wave_rate {
            continue;
        }
        wave.wave_counter -= wave.wave_rate;
        destroy_marked_cells(&mut grid, &mut fb, &mut wave.marked_cells);

        if !wave.left_wave && !wave.right_wave {
            commands.entity(entity).try_despawn();
            continue;
        }
        if wave.left_wave {
            let frac = wave.left_count as f32 / wave.max_count.max(1) as f32;
            let loss = wave.max_height_loss * frac;
            wave.left_wave = create_ground_poof(
                &mut commands,
                &mut grid,
                &mut fb,
                &mut mooks,
                &mut prey,
                &mut wave,
                -1,
                loss,
            );
            wave.left_count += 1;
            if wave.left_count >= wave.max_count {
                wave.left_wave = false;
            }
        }
        if wave.right_wave {
            let frac = wave.right_count as f32 / wave.max_count.max(1) as f32;
            let loss = wave.max_height_loss * frac;
            wave.right_wave = create_ground_poof(
                &mut commands,
                &mut grid,
                &mut fb,
                &mut mooks,
                &mut prey,
                &mut wave,
                1,
                loss,
            );
            wave.right_count += 1;
            if wave.right_count >= wave.max_count {
                wave.right_wave = false;
            }
        }
    }
}
