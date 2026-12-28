//! `AddDripsToCeilingDoodad`: water and slime that drip from the ceilings.

use std::collections::BTreeMap;

use bevy::prelude::*;

use crate::doodads::MookKind;
use crate::hanging::{cell_of, chance};
use crate::level::Doodad;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

/// `DoodadType.Effects`.
const EFFECTS: u16 = 71;
const SLIME: i32 = 1;
/// `IncreaseDripRate`.
const SHORTEST: f32 = 0.5;

/// `ParticleSpawner` on the lower side of a block.
#[derive(Component)]
pub struct Drip {
    is_slimy: bool,
    delay: f32,
    wait: f32,
}

/// `AddDripsToCeilingDoodad.Start`.
pub fn wet_ceilings(commands: &mut Commands, grid: &TerrainGrid, doodads: &[Doodad]) {
    /// How many cells up the ray finds a ceiling.
    const REACH: i32 = 3;

    let mut drips: BTreeMap<(i32, i32), (Vec2, Drip)> = BTreeMap::new();
    for (n, doodad) in doodads.iter().enumerate() {
        if doodad.dtype != EFFECTS {
            continue;
        }
        let tries = (0..5).flat_map(|i| [i, -i]).chain([0]);
        for (i, aside) in tries.enumerate() {
            let col = doodad.x + aside;
            let seed = n as f32 * 3.1 + i as f32 * 0.7 + col as f32;
            if chance(seed) > 0.3 {
                continue;
            }
            let mut above = (1..=REACH).map(|up| (col, doodad.y + up));
            let ceiling = above.find(|&(col, row)| grid.is_solid(col, row));
            // The drops of a covered block are not seen.
            let bare = ceiling.filter(|&(col, row)| !grid.is_solid(col, row - 1));
            let Some(cell) = bare else {
                continue;
            };
            let new = || {
                let aside = (chance(seed + 0.1) * 14.0).floor() - 7.0;
                let at = Vec2::new(cell.0 as f32 * TILE + aside, (cell.1 as f32 - 0.5) * TILE);
                let drip = Drip {
                    is_slimy: doodad.variation == SLIME,
                    delay: SHORTEST + chance(seed + 0.2) * 3.5,
                    wait: 0.2 + chance(seed + 0.3),
                };
                (at, drip)
            };
            drips
                .entry(cell)
                .and_modify(|(_, drip)| drip.delay = (drip.delay - 1.0).max(SHORTEST))
                .or_insert_with(new);
        }
    }
    for (at, drip) in drips.into_values() {
        commands.spawn((drip, Transform::from_translation(at.extend(0.0))));
    }
}

/// `ParticleSpawner.Update`.
pub fn drip_from_ceilings(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut seed: Local<u32>,
    mut drips: Query<(Entity, &mut Drip, &Transform)>,
) {
    let dt = time.delta_secs().min(0.0334);
    for (entity, mut drip, tf) in &mut drips {
        let pos = tf.translation.truncate();
        if !grid.is_solid(cell_of(pos.x), cell_of(pos.y)) {
            commands.entity(entity).try_despawn();
            continue;
        }
        drip.wait -= dt;
        if drip.wait >= 0.0 {
            continue;
        }
        drip.wait = drip.delay;
        // A drop must not touch its block.
        let pos = pos - Vec2::Y * 0.7;
        let drop = if drip.is_slimy {
            // `xRange`.
            let aside = 3.0 * (next_unit(&mut seed) * 2.0 - 1.0);
            VfxEvent::BloodDrip {
                kind: MookKind::AlienMelter,
                pos: pos + Vec2::X * aside,
            }
        } else {
            VfxEvent::WaterDrip { pos }
        };
        emit_vfx(&mut vfx, drop);
    }
}
