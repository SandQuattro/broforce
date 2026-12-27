//! Burning ground.

use bevy::prelude::*;

use super::mooks::{Mook, MookExtra};
use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

/// Burning ground patch spawned by oil barrels, Molotovs, and flamethrowers:
/// flickers with `FlamePuff` flames, ignites Mooks into burning panic, burns
/// through wooden bridges/crates, and spreads to adjacent flammable tiles!
#[derive(Component, Clone, Copy, Debug)]
pub struct FirePatch {
    pub life: f32,
    pub fx_tick: f32,
    pub damage_tick: f32,
    pub spread_timer: f32,
    pub spread_left: u8,
}

impl FirePatch {
    pub fn new(life: f32, spread_left: u8) -> Self {
        Self {
            life,
            fx_tick: 0.0,
            damage_tick: 0.15,
            spread_timer: 0.65,
            spread_left,
        }
    }
}

/// Steps [`FirePatch`] ground fires: emits flames, ignites Mooks into burning
/// panic, burns through wooden bridges/crates, and spreads to neighbor tiles.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_fire_patches(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    mut dirty: Option<ResMut<crate::terrain::TerrainDirty>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut patches: Query<(Entity, &mut FirePatch, &mut Transform)>,
    mut mooks: Query<(&mut Mook, Option<&mut MookExtra>, &Transform), Without<FirePatch>>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let active_count = patches.iter().count();
    let mut occupied_cols: Vec<(i32, i32)> = patches
        .iter()
        .map(|(_, _, tf)| {
            (
                ((tf.translation.x + TILE * 0.5) / TILE).floor() as i32,
                ((tf.translation.y + TILE * 0.5) / TILE).floor() as i32,
            )
        })
        .collect();
    let mut to_spawn: Vec<(Vec2, u8)> = Vec::new();

    for (ent, mut fp, mut tf) in &mut patches {
        fp.life -= dt;
        if fp.life <= 0.0 {
            commands.entity(ent).try_despawn();
            continue;
        }
        let col = ((tf.translation.x + TILE * 0.5) / TILE).floor() as i32;
        let start_row = ((tf.translation.y + TILE * 0.5) / TILE).floor() as i32;
        // Snap onto the top of a supporting solid tile within 2 cells below.
        let mut floor_row = None;
        for dy in 0..=2 {
            let r = start_row - dy;
            if grid.is_solid(col, r) && !grid.is_solid(col, r + 1) {
                floor_row = Some(r);
                break;
            }
        }
        let Some(row) = floor_row else {
            commands.entity(ent).try_despawn();
            continue;
        };
        let surface_pos = Vec2::new(col as f32 * TILE, row as f32 * TILE + TILE * 0.5 + 3.0);
        tf.translation.x = surface_pos.x;
        tf.translation.y = surface_pos.y;

        fp.fx_tick -= dt;
        if fp.fx_tick <= 0.0 {
            fp.fx_tick = 0.18;
            emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: surface_pos });
        }

        fp.damage_tick -= dt;
        if fp.damage_tick <= 0.0 {
            fp.damage_tick = 0.28;
            // Ignite Mooks stepping through fire!
            for (mook, mut extra, mtf) in &mut mooks {
                if !mook.alive {
                    continue;
                }
                if mtf.translation.truncate().distance(surface_pos) <= 18.0
                    && let Some(ex) = extra.as_deref_mut()
                {
                    let was_burning = ex.burning > 0.0;
                    ex.burning = ex.burning.max(2.2);
                    ex.panic = ex.panic.max(2.0);
                    if ex.panic_dir == 0.0 {
                        ex.panic_dir = if mook.facing >= 0.0 { 1.0 } else { -1.0 };
                    }
                    if !was_burning {
                        emit_sfx(&mut sfx, ex.kind.voice(Sfx::MookPanic));
                    }
                }
            }
            // Slowly burn through wooden bridges and crates underneath!
            let raw = grid.raw(col, row);
            if matches!(raw, 4 | 18)
                && let Some(hp) = terrain_hp.as_deref_mut()
                && col >= 0
                && row >= 0
            {
                let (ux, uy) = (col as usize, row as usize);
                if let crate::terrain::CellDamageResult::Destroyed(_) =
                    crate::terrain::damage_terrain_cell(&mut grid, hp, ux, uy, 1)
                {
                    if let Some(d) = dirty.as_deref_mut() {
                        d.0 = true;
                    }
                    emit_sfx(&mut sfx, Sfx::TileBreakWood);
                }
            }
        }

        // Spread fire to adjacent flammable grass/wood/bridge tiles!
        if fp.spread_left > 0 {
            fp.spread_timer -= dt;
            if fp.spread_timer <= 0.0 {
                fp.spread_timer = 0.70;
                for dc in [-1_i32, 1] {
                    if active_count + to_spawn.len() >= 14 {
                        break;
                    }
                    let nc = col + dc;
                    if matches!(grid.raw(nc, row), 1 | 4 | 18 | 43)
                        && !grid.is_solid(nc, row + 1)
                        && !occupied_cols.contains(&(nc, row))
                    {
                        occupied_cols.push((nc, row));
                        to_spawn.push((
                            Vec2::new(nc as f32 * TILE, row as f32 * TILE + TILE * 0.5 + 3.0),
                            fp.spread_left - 1,
                        ));
                    }
                }
                fp.spread_left = 0;
            }
        }
    }

    for (pos, spread) in to_spawn {
        commands.spawn((
            FirePatch::new(2.2, spread),
            Transform::from_xyz(pos.x, pos.y, 0.0),
        ));
    }
}
