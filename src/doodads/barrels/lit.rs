use bevy::prelude::*;

use crate::assets::L1TerrainSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::doodads::DoodadSprites;
use crate::eggs;
use crate::mouth_pipes::MOUTH_PIPE;
use crate::parallax::TILE;
use crate::terrain::{PIPE, TerrainGrid};
use crate::vfx::{VfxEvent, emit_vfx};

use super::propane::launch_propane;

/// Burns down the fuses lit by `damage_terrain_cell` (`BarrelBlock.RunExploding`):
/// the block stays in place throwing sparks, then propane launches and
/// everything else explodes.
#[allow(clippy::too_many_arguments)]
pub fn update_lit_barrels(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    sprites: Option<Res<DoodadSprites>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    mut dirty: ResMut<crate::terrain::TerrainDirty>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut spark_tick: Local<f32>,
) {
    if grid.lit_barrels.is_empty()
        || cutscene.is_some_and(|c| c.active)
        || fail.is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    *spark_tick -= dt;
    let emit_spark = *spark_tick <= 0.0;
    if emit_spark {
        *spark_tick = 0.0667;
    }
    let mut burnt = Vec::new();
    let grid = &mut *grid;
    for (&cell, fuse) in &mut grid.lit_barrels {
        *fuse -= dt;
        if *fuse <= 0.0 {
            burnt.push(cell);
        } else if emit_spark
            && !matches!(
                grid.cells[cell.1][cell.0],
                eggs::ACID_EGG | PIPE | MOUTH_PIPE
            )
        {
            emit_vfx(
                &mut vfx,
                VfxEvent::BarrelSparks {
                    pos: Vec2::new(cell.0 as f32, cell.1 as f32) * TILE,
                },
            );
        }
    }
    for (x, y) in burnt {
        grid.lit_barrels.remove(&(x, y));
        let raw = grid.cells[y][x];
        let crate::terrain::Rolled { variant, turns } = match raw {
            16 | 17 | 37 | eggs::ACID_EGG => {
                grid.destroyed += 1;
                grid.burn_out(x, y, 0.0)
            }
            PIPE | MOUTH_PIPE => {
                grid.collapse_cell(x, y);
                default()
            }
            // An explosion or a collapse already set it off.
            _ => continue,
        };
        if let Some(hp) = terrain_hp.as_deref_mut() {
            hp.hp[y][x] = 0;
        }
        dirty.0 = true;
        if raw == MOUTH_PIPE {
            grid.pipes.broken.push((x, y));
            continue;
        }
        let pos = Vec2::new(x as f32, y as f32) * TILE;
        let variant = match raw {
            eggs::ACID_EGG => eggs::BLAST,
            PIPE => crate::player::PIPE_BLAST,
            _ => variant,
        };
        if raw == 17 {
            launch_propane(&mut commands, sprites.as_deref(), pos, turns);
            emit_sfx(&mut sfx, Sfx::Rocket);
        } else {
            commands.spawn((
                crate::player::BarrelExplosion { variant },
                Transform::from_xyz(pos.x, pos.y, 0.0),
            ));
        }
    }
}

/// The bright paint over the lit barrel in the cell
/// (`BarrelBlock.warningMaterial`).
#[derive(Component)]
pub struct BarrelWarning((usize, usize));

/// Whether a barrel flashes `left` s before the blast (`BarrelBlock.RunWarning`).
fn is_flashing(variant: usize, left: f32) -> bool {
    if variant == 0 {
        // Its whole fuse is 0.12 s.
        return left <= 0.053;
    }
    [(0.458, 0.5), (0.216, 0.283), (0.083, 0.15), (0.0, 0.017)]
        .iter()
        .any(|&(end, start)| left > end && left <= start)
}

pub fn flash_lit_barrels(
    mut commands: Commands,
    art: Option<Res<L1TerrainSprites>>,
    grid: Res<TerrainGrid>,
    shown: Query<(Entity, &BarrelWarning)>,
) {
    let flashes = |cell: (usize, usize), left: f32| {
        let raw = grid.cells[cell.1][cell.0];
        let variant = match raw {
            17 => 2,
            _ => crate::terrain::barrel_variant_at(&grid, cell.0, cell.1),
        };
        (matches!(raw, 16 | 17) && is_flashing(variant, left)).then_some((raw, variant))
    };
    for (paint, BarrelWarning(cell)) in &shown {
        let left = grid.lit_barrels.get(cell);
        if left.is_none_or(|&left| flashes(*cell, left).is_none()) {
            commands.entity(paint).try_despawn();
        }
    }
    for (&cell, &left) in &grid.lit_barrels {
        let Some((raw, variant)) = flashes(cell, left) else {
            continue;
        };
        if shown.iter().any(|(_, warning)| warning.0 == cell) {
            continue;
        }
        let turns = grid.rolled.get(&cell).map_or(0, |rolled| rolled.turns);
        let z = crate::terrain::Z_TILE_OVERLAY + cell.0 as f32 * 0.01 + cell.1 as f32 * 0.0001;
        commands.spawn((
            BarrelWarning(cell),
            art.as_deref()
                .map(|art| crate::terrain::warning_sprite(art, raw, variant))
                .unwrap_or_default(),
            Transform::from_xyz(cell.0 as f32 * TILE, cell.1 as f32 * TILE, z)
                .with_rotation(crate::terrain::quarter_turns(turns)),
        ));
    }
}
