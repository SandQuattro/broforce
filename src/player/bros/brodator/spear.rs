//! `PredabroSpear` projectile terrain crushing, wall sticking, and support tracking.

use bevy::prelude::*;

use crate::audio::Sfx;
use crate::parallax::TILE;
use crate::player::Bullet;
use crate::player::bros::ShotOutcome;
use crate::terrain::{
    TerrainGrid, TerrainHealth, cell_bounds, overlapping_cells, sweep_hit_solid_cell,
};
use crate::vfx::VfxEvent;

use super::{PredabroSpearState, SPEAR_CRUSH_LIFE_BONUS, SPEAR_CRUSH_RADIUS, SPEAR_STICK_OFFSET};

/// Mutable terrain/VFX bundle passed into [`step_spear`] from `update_bullets`.
pub(crate) struct SpearEnv<'a> {
    pub grid: &'a mut TerrainGrid,
    pub terrain_hp: Option<&'a mut TerrainHealth>,
    pub dirty: Option<&'a mut crate::terrain::TerrainDirty>,
    pub sfx: Option<&'a mut Messages<Sfx>>,
    pub vfx: Option<&'a mut Messages<VfxEvent>>,
}

/// Damages every solid terrain cell whose AABB touches `(center, radius)` for
/// `PredabroSpear.Bounce` (`PredabroSpear.cs:26`) inside `update_bullets`.
fn crush_spear_ground(env: &mut SpearEnv, center: Vec2, radius: f32, damage: i32) {
    if env.grid.width == 0 || env.grid.height == 0 {
        return;
    }
    let r2 = radius * radius;
    let (tx0, tx1, ty0, ty1) =
        overlapping_cells(center - Vec2::splat(radius), center + Vec2::splat(radius));
    for ty in ty0.max(0)..=ty1.min(env.grid.height as i32 - 1) {
        for tx in tx0.max(0)..=tx1.min(env.grid.width as i32 - 1) {
            if !env.grid.is_solid(tx, ty) {
                continue;
            }
            let (cmin, cmax) = cell_bounds(tx, ty);
            if center.clamp(cmin, cmax).distance_squared(center) > r2 {
                continue;
            }
            let txu = tx as usize;
            let tyu = ty as usize;
            let hit_pos = Vec2::new(tx as f32 * TILE, ty as f32 * TILE);
            if let Some(hp) = env.terrain_hp.as_deref_mut() {
                match crate::terrain::damage_terrain_cell(env.grid, hp, txu, tyu, damage) {
                    crate::terrain::CellDamageResult::Destroyed(r) => {
                        if let Some(d) = env.dirty.as_deref_mut() {
                            d.0 = true;
                        }
                        let wood = matches!(r, 4 | 18);
                        if let Some(sfx) = env.sfx.as_deref_mut() {
                            sfx.write(if wood {
                                Sfx::TileBreakWood
                            } else if matches!(r, 2 | 8 | 21) {
                                Sfx::TileBreakStone
                            } else {
                                Sfx::TileBreakDirt
                            });
                        }
                        if let Some(vfx) = env.vfx.as_deref_mut() {
                            vfx.write(VfxEvent::TileChip {
                                pos: hit_pos,
                                wood,
                                count: 5,
                            });
                        }
                    }
                    crate::terrain::CellDamageResult::Chipped(r) => {
                        if let Some(vfx) = env.vfx.as_deref_mut() {
                            vfx.write(VfxEvent::TileChip {
                                pos: hit_pos,
                                wood: matches!(r, 4 | 18),
                                count: 2,
                            });
                        }
                    }
                    crate::terrain::CellDamageResult::None
                    | crate::terrain::CellDamageResult::IgnitedBarrel => {}
                }
            }
        }
    }
}

/// Steps a `PredabroSpear` projectile (`PredabroSpear.cs:21-203`):
/// crushes wall cells in `MapController.DamageGround` range `16` (`radius 8`)
/// while `crush_left > 0` (`+0.05 s` life), then sticks `5 px` deep into walls
/// and despawns once its supporting tile or heavy unit is gone.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_spear(
    bullet: &mut Bullet,
    spear: &mut PredabroSpearState,
    transform: &mut Transform,
    sprite: &mut Sprite,
    env: &mut SpearEnv,
    living_targets: &[(Entity, Vec2)],
    world_size: Vec2,
    dt: f32,
) -> ShotOutcome {
    if spear.stuck {
        bullet.vel = Vec2::ZERO;
        let still_supported = if let Some((tx, ty)) = spear.stuck_cell {
            env.grid.is_solid(tx, ty)
        } else if let Some(victim) = spear.stuck_victim {
            living_targets.iter().any(|&(e, _)| e == victim)
        } else {
            false
        };
        if !still_supported {
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::ProjectilePop {
                    pos: transform.translation.truncate(),
                    large: false,
                });
            }
            return ShotOutcome::Despawn;
        }
        return ShotOutcome::Keep;
    }
    bullet.life -= dt;
    bullet.anim_time += dt;
    if bullet.hit_cooldown > 0.0 {
        bullet.hit_cooldown = (bullet.hit_cooldown - dt).max(0.0);
    }
    let prev = transform.translation.truncate();
    let next = prev + bullet.vel * dt;
    if bullet.vel.x.abs() > 1.0 {
        sprite.flip_x = bullet.vel.x < 0.0;
    }

    let half = Vec2::new(3.0, 2.0);
    if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(env.grid, prev, next, half) {
        if spear.crush_left > 0 {
            spear.crush_left -= 1;
            bullet.life += SPEAR_CRUSH_LIFE_BONUS;
            // `MapController.DamageGround(..., 16f)` uses `range * 0.5f` (`MapController.cs:88`).
            crush_spear_ground(
                env,
                hit_pos,
                SPEAR_CRUSH_RADIUS * 0.5,
                bullet.def.damage.max(1),
            );
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::ProjectilePop {
                    pos: hit_pos,
                    large: false,
                });
            }
            transform.translation.x = next.x;
            transform.translation.y = next.y;
        } else {
            // `PredabroSpear.Stick` (`PredabroSpear.cs:37-51`): stick 5 px deep.
            let dir = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
            spear.stuck = true;
            spear.stuck_cell = Some((tx as i32, ty as i32));
            spear.stuck_victim = None;
            spear.just_stuck_at = Some(hit_pos);
            bullet.vel = Vec2::ZERO;
            bullet.pierce_left = 0;
            bullet.life = f32::INFINITY;
            transform.translation.x = hit_pos.x - dir * SPEAR_STICK_OFFSET;
            transform.translation.y = hit_pos.y;
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::ProjectilePop {
                    pos: hit_pos,
                    large: false,
                });
            }
            if let Some(sfx) = env.sfx.as_deref_mut() {
                sfx.write(Sfx::TileBreakWood);
            }
            return ShotOutcome::Keep;
        }
    } else {
        transform.translation.x = next.x;
        transform.translation.y = next.y;
    }

    let cur = transform.translation.truncate();
    let oob = cur.x < 0.0 || cur.y < 0.0 || cur.x > world_size.x || cur.y > world_size.y;
    if bullet.life <= 0.0 || oob {
        return ShotOutcome::Despawn;
    }
    ShotOutcome::Keep
}
