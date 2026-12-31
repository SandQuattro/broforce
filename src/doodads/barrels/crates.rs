use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{DoodadSprites, EnemyBullet, WildBullet, Z_ENEMY};
use crate::parallax::TILE;
use crate::player::PlayerFeedback;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

/// `DoodadCrate.RunBurnLogic` and `DoodadCrate.CreateExplosion`:
/// flashes cooking `Doodad Small Crate 3 Explosives`, sprays 26 wild
/// `Bullet Mook Short Damage` rounds (`500 px/s`, `life = 0.23 s`, `damage = 3`)
/// across the upper hemisphere after `1.33 s`, and detonates both cells when destroyed.
#[allow(clippy::too_many_arguments)]
pub fn update_explosive_crates(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
) {
    let Some(dt) = crate::flame_worm::enemy_step(&fb, &time) else {
        return;
    };

    // Ignite any explosive crate whose cells are currently burning.
    let burning_doodads: Vec<usize> = grid
        .crates
        .iter()
        .filter(|w| w.is_explosive() && w.cells().any(|c| grid.fires.is_burning(c)))
        .map(|w| w.doodad)
        .collect();
    for doodad in burning_doodads {
        grid.ignite_explosive_crate(doodad);
    }

    // Step cooking explosive crates.
    let mut to_collapse: Vec<(usize, usize)> = Vec::new();
    let mut flash_dirty = false;
    let crate_lookup: Vec<(usize, usize, usize, i32)> = grid
        .crates
        .iter()
        .filter(|w| w.is_explosive())
        .map(|w| (w.doodad, w.col, w.row, w.hp()))
        .collect();

    for (doodad, col, row, hp) in crate_lookup {
        let Some(cook) = grid.cooking_crates.get_mut(&doodad) else {
            continue;
        };
        cook.flash_counter += dt;
        if cook.flash_counter > 0.066 {
            cook.flash_counter -= 0.066;
            if cook.flash_count.is_multiple_of(2) && cook.counter < 1.33 {
                emit_sfx(&mut fb.sfx, Sfx::TargetBeep);
            }
            cook.flash_count += 1;
            flash_dirty = true;
        }
        // `health <= 0 && explosiveAmmunitionCounter > 0.2f` (`hp == 1` maps to `health == 0`).
        if hp <= 1 && cook.counter > 0.2 {
            to_collapse.push((col, row));
            continue;
        }
        cook.counter += dt;
        if cook.counter > 1.33 {
            cook.counter -= 0.07;
            if let Some(&dir) = cook.directions.get(cook.shots_fired) {
                let origin = Vec2::new(
                    (col + (cook.shots_fired % 2)) as f32 * TILE,
                    row as f32 * TILE + 11.5,
                );
                let vel = dir * 500.0;
                if let Some(sprites) = sprites.as_deref() {
                    commands.spawn((
                        EnemyBullet { vel, life: 0.23 },
                        WildBullet(3),
                        Sprite {
                            image: sprites.bullet.clone(),
                            custom_size: Some(Vec2::new(8.0, 4.0)),
                            flip_x: vel.x < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(origin.x, origin.y, Z_ENEMY + 0.05),
                    ));
                }
                emit_sfx(&mut fb.sfx, Sfx::Rifle);
                emit_vfx(&mut fb.vfx, VfxEvent::BarrelSparks { pos: origin });
            }
            cook.shots_fired += 1;
            if cook.shots_fired >= crate::terrain::ExplosiveCook::TOTAL_SHOTS {
                to_collapse.push((col, row));
            }
        }
    }

    if flash_dirty && let Some(dirty) = fb.dirty.as_deref_mut() {
        dirty.0 = true;
    }

    for (col, row) in to_collapse {
        grid.collapse_cell(col, row);
        if let Some(dirty) = fb.dirty.as_deref_mut() {
            dirty.0 = true;
        }
    }

    // Detonate both cells of any explosive crate that collapsed this frame (`CreateExplosion`).
    let blasts = std::mem::take(&mut grid.explosive_crate_blasts);
    for pos in blasts {
        crate::player::bros::damage_ground_range(&mut grid, &mut fb, pos, 32.0, 16);
        crate::block_fires::light_blocks(&mut grid, pos, 32.0);
        if let Some(booms) = fb.booms.as_deref_mut() {
            booms.write(crate::player::Explosion {
                pos,
                radius: 32.0,
                damage: 12,
                ..default()
            });
        }
        if let Some(ebooms) = enemy_booms.as_deref_mut() {
            ebooms.write(crate::player::EnemyExplosion {
                pos,
                radius: 42.0,
                damage: 12,
            });
        }
        emit_sfx(&mut fb.sfx, Sfx::Explosion);
        emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius: 32.0 });
        emit_vfx(&mut fb.vfx, VfxEvent::BarrelSparks { pos });
    }
}
