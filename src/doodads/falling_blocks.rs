//! Slabs, crates, and roofs on their way down.

use bevy::prelude::*;

use super::cages::{Cage, Rescue, break_cage};
use super::feet_of;
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra, crush, unit_in_reach};
use super::pure_evil::{PureEvil, SatanAi};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::parallax::TILE;
use crate::player::{Player, PlayerFeedback, SPRITE_OFFSET_Y};
use crate::roofs::{self, BOARDS, is_roof};
use crate::terrain::{FallingBlock, Rolled, SANDBAG, TerrainGrid, WideCrate, crush_terrain_cell};
use crate::vfx::{VfxEvent, emit_vfx};

/// `FallingBlock.yFallingSpeed`, `maxFallSpeed`, and `bounceThreshold`.
const BLOCK_GRAVITY: f32 = 1000.0;
const BLOCK_MAX_FALL: f32 = 1200.0;
const BLOCK_BOUNCE: f32 = 200.0;
/// `bounceThreshold` of a `BoulderBlock`.
const BOULDER_BOUNCE: f32 = 100.0;

/// Falling crates, slabs and roofs: they crush soldiers and the hero, break cages,
/// and hurt Satan. The slabs, the sandbags, the big crates, and the boulders stay on
/// the ground, and the others go to pieces.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_falling_blocks(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: crate::player::PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    mut blocks: Query<(
        Entity,
        &mut crate::terrain::FallingBlock,
        &mut Transform,
        Option<&mut WideCrate>,
    )>,
    heroes: Query<&Transform, (With<Player>, Without<crate::terrain::FallingBlock>)>,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&MookExtra>, &Transform),
        (
            Without<crate::terrain::FallingBlock>,
            Without<PureEvil>,
            Without<Cage>,
        ),
    >,
    mut evils: Query<
        (Entity, &mut PureEvil, Option<&mut SatanAi>, &Transform),
        (Without<crate::terrain::FallingBlock>, Without<Mook>),
    >,
    mut cages: Query<
        (&mut Cage, &Transform, &mut Visibility),
        (
            Without<crate::terrain::FallingBlock>,
            Without<Mook>,
            Without<PureEvil>,
            Without<Rescue>,
        ),
    >,
    mut rescues: Query<&mut Rescue>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let row_of = |y: f32| ((y + TILE * 0.5) / TILE).floor() as i32;
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (ent, mut block, mut tf, wide) in &mut blocks {
        // `FallingBlock.HitUnits`: a slow one hurts nobody, and neither do boards.
        let strikes = block.vel_y < -40.0 && block.raw != BOARDS;
        let is_tough = matches!(block.raw, 12 | SANDBAG);
        block.vel_y = (block.vel_y - BLOCK_GRAVITY * dt).max(-BLOCK_MAX_FALL);
        let from_row = row_of(tf.translation.y);
        tf.translation.y += block.vel_y * dt;
        let tx = row_of(tf.translation.x);
        // A wide crate reaches one column further to the right.
        let extra_cols = wide.as_deref().map_or(0, |wide| wide.width() as i32 - 1);
        let extra_half = extra_cols as f32 * TILE * 0.5;
        // The row it has come to a stop in.
        let landed = (row_of(tf.translation.y - TILE * 0.5)..from_row)
            .rev()
            .find(|&row| (tx..=tx + extra_cols).any(|col| grid.is_solid(col, row)))
            .map(|row| row + 1)
            .filter(|&row| block.vel_y <= 0.0 && tf.translation.y <= row as f32 * TILE);
        if let Some(row) = landed {
            tf.translation.y = row as f32 * TILE;
        }
        let pos = tf.translation.truncate() + Vec2::new(extra_half, 0.0);
        let mut struck = false;
        let (drop, reach) = match extra_cols {
            0 => (12.0, Vec2::splat(6.0)),
            _ => (10.0, Vec2::new(14.0, 6.0)),
        };
        let is_under = |feet: Vec2, kind: MookKind| {
            unit_in_reach(pos - Vec2::new(0.0, drop), reach, feet, kind.unit_size())
        };
        // Crush alive Mooks underneath into instant bloody gibs!
        for (me, mut mook, extra, mtf) in mooks.iter_mut().filter(|_| strikes) {
            if !mook.alive {
                continue;
            }
            let who = Victim::of(extra);
            let feet = feet_of(mtf, who.kind.frame_dims().2);
            if is_under(feet, who.kind) {
                struck = true;
                mook.alive = false;
                commands.entity(me).try_despawn();
                commands.entity(mook.gun).try_despawn();
                crush(&mut commands, &mut fb.vfx, who, feet);
                emit_sfx(&mut fb.sfx, Sfx::MookDeath);
                emit_sfx(&mut fb.sfx, Sfx::GibSplat);
            }
        }
        for htf in heroes.iter().filter(|_| strikes) {
            let feet = feet_of(htf, SPRITE_OFFSET_Y);
            if is_under(feet, MookKind::Regular) {
                struck = true;
                // The small crates only break on him (`CrateBlock.HitUnits`).
                if is_tough || wide.is_some() {
                    crate::flame_worm::strike_hero(
                        &mut enemy_booms,
                        feet,
                        crate::flame_worm::CRUSH_DAMAGE,
                    );
                }
            }
        }
        // Crush cages open!
        for (mut cage, ctf, mut vis) in cages.iter_mut().filter(|_| strikes) {
            if !cage.broken && ctf.translation.truncate().distance(pos) <= 20.0 {
                break_cage(&mut commands, &mut cage, &mut vis, &mut rescues);
                emit_sfx(&mut fb.sfx, Sfx::TileBreakWood);
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::CageDebris {
                        pos: ctf.translation.truncate(),
                    },
                );
            }
        }
        // Damage Satan on direct overhead bonk!
        for (ee, mut evil, sai, etf) in evils.iter_mut().filter(|_| strikes) {
            if !evil.alive || sai.is_some_and(|s| s.invuln > 0.0) {
                continue;
            }
            if etf.translation.truncate().distance(pos) <= 18.0 {
                evil.health -= 15;
                if evil.health <= 0 {
                    evil.alive = false;
                    commands.entity(ee).try_despawn();
                    emit_sfx(&mut fb.sfx, Sfx::SatanDeath);
                    emit_sfx(&mut fb.sfx, Sfx::GibSplat);
                }
            }
        }

        let is_lost = pos.y < -64.0;
        if let Some(mut wide) = wide {
            let is_flat = wide.is_flat();
            if landed.is_some() && !is_flat && block.vel_y < -BOULDER_BOUNCE {
                emit_sfx(&mut fb.sfx, Sfx::SlabHit);
                bounce(&mut block, &mut fb);
                continue;
            }
            if is_lost || landed.is_some() || (struck && is_flat) {
                (wide.col, wide.row) = (tx as usize, landed.unwrap_or(0).max(0) as usize);
                if landed.is_some() && !is_flat && grid.stand_crate(*wide) {
                    if let (Some(hp), Some(damage)) =
                        (fb.terrain_hp.as_deref_mut(), wide.land_damage())
                    {
                        crush_terrain_cell(&mut grid, hp, wide.col, wide.row - 1, damage);
                    }
                    // `BoulderBlock.CheckGroundBelowWhileResting`.
                    grid.disturb(tx, wide.row as i32);
                } else {
                    grid.shatter_crate(*wide);
                    grid.wreck_fallen(block.home, block.raw);
                }
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                if is_flat {
                    emit_sfx(&mut fb.sfx, Sfx::TileBreakStone);
                }
                commands.entity(ent).try_despawn();
            }
            continue;
        }
        if let Some(row) = landed
            && is_tough
        {
            let is_bag = block.raw == SANDBAG;
            let sound = if is_bag {
                Sfx::SandbagLand
            } else {
                Sfx::SlabHit
            };
            emit_sfx(&mut fb.sfx, sound);
            if block.vel_y < -BLOCK_BOUNCE {
                bounce(&mut block, &mut fb);
                continue;
            }
            // `FallingBlock.Land`.
            let (col, row) = (tx as usize, row as usize);
            if let Some(cell) = grid.cells.get_mut(row).and_then(|cells| cells.get_mut(col)) {
                *cell = block.raw;
            }
            if is_bag {
                let variant = block.variant;
                grid.rolled.insert((col, row), Rolled { variant, turns: 0 });
            }
            if let Some(hp) = fb.terrain_hp.as_deref_mut() {
                crush_terrain_cell(&mut grid, hp, col, row - 1, 1);
            }
            if let Some(d) = fb.dirty.as_deref_mut() {
                d.0 = true;
            }
            commands.entity(ent).try_despawn();
            continue;
        }
        // `CrateBlock.HitUnits` breaks the crate.
        if is_lost || landed.is_some() || (struck && !is_tough) {
            grid.wreck_fallen(block.home, block.raw);
            if is_roof(block.raw) || block.raw == BOARDS {
                if let Some(row) = landed {
                    // `RoofBlock.Land`.
                    grid.disturb(tx, row - 1);
                    if let Some(shake) = fb.shake.as_deref_mut() {
                        shake.add(if block.vel_y < -BLOCK_BOUNCE {
                            0.2
                        } else {
                            roofs::weight(block.raw)
                        });
                    }
                }
                roofs::break_up(&mut fb.sfx, &mut fb.vfx, block.raw, pos);
                commands.entity(ent).try_despawn();
                continue;
            }
            let wood = block.raw == 18;
            emit_sfx(
                &mut fb.sfx,
                if wood {
                    Sfx::TileBreakWood
                } else {
                    Sfx::TileBreakStone
                },
            );
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::TileChip {
                    pos,
                    wood,
                    count: 4,
                },
            );
            if wood && block.variant == crate::terrain::AMMO_CRATE {
                grid.spilled.push(pos);
            }
            commands.entity(ent).try_despawn();
        }
    }
}

/// `FallingBlock.Bounce`.
fn bounce(block: &mut FallingBlock, fb: &mut PlayerFeedback) {
    block.vel_y *= -0.25;
    if let Some(shake) = fb.shake.as_deref_mut() {
        shake.add(0.2);
    }
}
