//! Swept AABB terrain collision, one-way platforms, and projectile ray-sweeps.

use bevy::prelude::*;

use super::*;
use crate::parallax::TILE;

pub(super) fn is_solid_gt(gt: u8) -> bool {
    !matches!(gt, 3 | 4 | 8 | 16)
}

/// Returns the world-space bounds of cell `(x, y)`.
pub fn cell_bounds(x: i32, y: i32) -> (Vec2, Vec2) {
    let center = Vec2::new(x as f32 * TILE, y as f32 * TILE);
    (
        center - Vec2::splat(TILE * 0.5),
        center + Vec2::splat(TILE * 0.5),
    )
}

/// Axis-separated swept AABB collision against solid terrain tiles.
///
/// `pos` is the moving AABB bottom-centre and `half` its half extents
/// (so the box spans `[pos.x - half.x, pos.x + half.x]` and
/// `[pos.y, pos.y + half.y * 2]`).
///
/// Large deltas are subdivided into steps of at most `TILE * 0.4` so fast
/// falls or bullets can never tunnel through a single-tile floor/wall, and a
/// tiny vertical/horizontal skin inset prevents adjacent-row snagging.
pub fn move_and_collide(
    grid: &TerrainGrid,
    mut pos: Vec2,
    half: Vec2,
    delta: Vec2,
) -> (Vec2, bool, bool) {
    const SKIN: f32 = 0.05;
    const MAX_STEP: f32 = TILE * 0.4;

    let steps = ((delta.x.abs().max(delta.y.abs()) / MAX_STEP).ceil() as usize).max(1);
    let step = delta / steps as f32;
    let mut hit_x = false;
    let mut hit_y = false;

    for _ in 0..steps {
        if step.x != 0.0 && !hit_x {
            pos.x += step.x;
            let min = Vec2::new(pos.x - half.x, pos.y + SKIN);
            let max = Vec2::new(pos.x + half.x, pos.y + half.y * 2.0 - SKIN);
            let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    if let Some((cmin, cmax)) = grid.solid_part((tx, ty), min, max) {
                        if step.x > 0.0 {
                            pos.x = pos.x.min(cmin.x - half.x);
                        } else {
                            pos.x = pos.x.max(cmax.x + half.x);
                        }
                        hit_x = true;
                    }
                }
            }
        }

        if step.y != 0.0 && !hit_y {
            pos.y += step.y;
            let min = Vec2::new(pos.x - half.x + SKIN, pos.y);
            let max = Vec2::new(pos.x + half.x - SKIN, pos.y + half.y * 2.0);
            let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    if let Some((cmin, cmax)) = grid.solid_part((tx, ty), min, max) {
                        if step.y > 0.0 {
                            pos.y = pos.y.min(cmin.y - half.y * 2.0);
                        } else {
                            pos.y = pos.y.max(cmax.y);
                        }
                        hit_y = true;
                    }
                }
            }
        }
    }

    (pos, hit_x, hit_y)
}

pub fn overlapping_cells(min: Vec2, max: Vec2) -> (i32, i32, i32, i32) {
    const EPS: f32 = 1e-4;
    (
        ((min.x + TILE * 0.5 + EPS) / TILE).floor() as i32,
        ((max.x + TILE * 0.5 - EPS) / TILE).floor() as i32,
        ((min.y + TILE * 0.5 + EPS) / TILE).floor() as i32,
        ((max.y + TILE * 0.5 - EPS) / TILE).floor() as i32,
    )
}

/// One-way top-landing platform (`layer 15: Platform` in original Broforce,
/// e.g. the `HeroTransport` truck's cab roof, canopy roof, and rear tailgate).
/// Entities walk freely through it horizontally and jump upward through it,
/// land on `top` when descending (`vel.y <= 0`), and drop through when holding
/// Down (`TestVanDammeAnim.GetGroundLayer` excludes `platformLayer` when `down`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OneWayPlatform {
    pub min_x: f32,
    pub max_x: f32,
    pub top: f32,
    /// A slab that nobody falls through when he holds Down, or as a bomber who runs
    /// at the hero, and that stops a head from below.
    pub is_floor: bool,
}

#[derive(Resource, Default, Debug, Clone)]
pub struct OneWayPlatforms(pub Vec<OneWayPlatform>);

impl OneWayPlatforms {
    /// Puts the platforms of something that moves in place of those that it had.
    pub fn lay(
        &mut self,
        laid: &mut Vec<OneWayPlatform>,
        platforms: impl IntoIterator<Item = OneWayPlatform>,
    ) {
        self.0.retain(|platform| !laid.contains(platform));
        laid.clear();
        laid.extend(platforms);
        self.0.extend_from_slice(laid);
    }
}

/// Resolves landing or stepping onto any [`OneWayPlatform`] during a movement
/// step `prev_pos -> next_pos`. Returns the highest platform `top` that catches
/// the feet, or `None` when `ignore` is true (e.g. holding Down) or rising.
pub fn land_on_one_way_platforms(
    platforms: &[OneWayPlatform],
    prev_pos: Vec2,
    next_pos: Vec2,
    half_width: f32,
    ignore: bool,
) -> Option<f32> {
    const SKIN: f32 = 0.05;
    // Matches `TestVanDammeAnim.GetGroundHeightGround` stepping smoothly across
    // small roof height differences (e.g. truck cab +44 -> canopy +47 = 3 px)
    // without ever snapping up onto a higher tier (+27 px canopy above tailgate).
    const STEP_UP: f32 = 4.0;
    if next_pos.y > prev_pos.y + 0.05 {
        return None;
    }
    let min_x = next_pos.x - half_width + SKIN;
    let max_x = next_pos.x + half_width - SKIN;
    let mut best: Option<f32> = None;
    for p in platforms {
        if max_x <= p.min_x || min_x >= p.max_x || (ignore && !p.is_floor) {
            continue;
        }
        if prev_pos.y >= p.top - STEP_UP && next_pos.y <= p.top + 0.5 {
            best = Some(best.map_or(p.top, |b| b.max(p.top)));
        }
    }
    best
}

/// Returns the highest [`OneWayPlatform`] top directly under `pos` (unless
/// `ignore` is true, e.g. holding Down to drop through).
pub fn standing_on_one_way_platform(
    platforms: &[OneWayPlatform],
    pos: Vec2,
    half_width: f32,
    ignore: bool,
) -> Option<f32> {
    const SKIN: f32 = 0.05;
    let min_x = pos.x - half_width + SKIN;
    let max_x = pos.x + half_width - SKIN;
    let mut best: Option<f32> = None;
    for p in platforms {
        if max_x <= p.min_x || min_x >= p.max_x || (ignore && !p.is_floor) {
            continue;
        }
        if (pos.y - p.top).abs() <= 0.8 {
            best = Some(best.map_or(p.top, |b| b.max(p.top)));
        }
    }
    best
}

/// [`standing_on_solid`] for those who never hold Down: the enemies and the dead.
pub fn standing_on_floor(
    grid: &TerrainGrid,
    platforms: &[OneWayPlatform],
    pos: Vec2,
    half_width: f32,
) -> bool {
    standing_on_solid(grid, pos, half_width)
        || standing_on_one_way_platform(platforms, pos, half_width, false).is_some()
}

/// [`move_and_collide`] for those who never hold Down: the enemies and the dead.
pub fn move_on_floors(
    grid: &TerrainGrid,
    platforms: &[OneWayPlatform],
    pos: Vec2,
    half: Vec2,
    delta: Vec2,
) -> (Vec2, bool, bool) {
    let (mut moved, hit_x, hit_y) = move_and_collide(grid, pos, half, delta);
    let floor = land_on_one_way_platforms(platforms, pos, moved, half.x, false);
    if let Some(top) = floor.filter(|_| delta.y < 0.0) {
        moved.y = top;
        return (moved, hit_x, true);
    }
    (moved, hit_x, hit_y)
}

/// Where the feet stay when the head meets a floor on the way up.
pub fn bump_into_floor(
    platforms: &[OneWayPlatform],
    prev_pos: Vec2,
    next_pos: Vec2,
    half: Vec2,
) -> Option<f32> {
    const DEPTH: f32 = 5.0;
    /// A cabin on its way down comes to meet the head.
    const SLACK: f32 = 4.0;
    if next_pos.y <= prev_pos.y {
        return None;
    }
    platforms
        .iter()
        .filter(|p| p.is_floor && next_pos.x + half.x > p.min_x && next_pos.x - half.x < p.max_x)
        .map(|p| p.top - DEPTH - half.y * 2.0)
        .filter(|&y| next_pos.y > y && prev_pos.y <= y + SLACK)
        .reduce(f32::min)
}

/// True if there is solid ground immediately under the feet at `pos`.
pub fn standing_on_solid(grid: &TerrainGrid, pos: Vec2, half_width: f32) -> bool {
    const SKIN: f32 = 0.05;
    let probe = pos - Vec2::new(0.0, 0.5);
    let ty = ((probe.y + TILE * 0.5) / TILE).floor() as i32;
    let tx0 = ((probe.x - half_width + SKIN + TILE * 0.5) / TILE).floor() as i32;
    let tx1 = ((probe.x + half_width - SKIN + TILE * 0.5) / TILE).floor() as i32;
    let reach = Vec2::new(half_width - SKIN, 0.0);
    (tx0..=tx1).any(|tx| {
        let part = grid.solid_part((tx, ty), probe - reach, probe + reach);
        part.is_some()
    })
}

/// True if any solid cell overlaps the centre-origin AABB `center ± half`
/// (used for bullets and small projectiles).
pub fn collides_solid_centered(grid: &TerrainGrid, center: Vec2, half: Vec2) -> bool {
    let min = center - half;
    let max = center + half;
    let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
    for ty in ty0..=ty1 {
        for tx in tx0..=tx1 {
            if grid.solid_part((tx, ty), min, max).is_some() {
                return true;
            }
        }
    }
    false
}

/// Swept ray/box probe along `from -> to` so fast projectiles cannot tunnel
/// through 16px walls on frame drops (includes `from` for point-blank shots).
pub fn sweep_solid_centered(grid: &TerrainGrid, from: Vec2, to: Vec2, half: Vec2) -> bool {
    let diff = to - from;
    let steps = ((diff.length() / 4.0).ceil() as usize).max(1);
    for i in 0..=steps {
        let p = from + diff * (i as f32 / steps as f32);
        if collides_solid_centered(grid, p, half) {
            return true;
        }
    }
    false
}

/// Swept ray/box probe along `from -> to` that returns the first hit solid
/// cell `(tx, ty)` and the world-space impact point.
pub fn sweep_hit_solid_cell(
    grid: &TerrainGrid,
    from: Vec2,
    to: Vec2,
    half: Vec2,
) -> Option<(usize, usize, Vec2)> {
    let diff = to - from;
    let steps = ((diff.length() / 4.0).ceil() as usize).max(1);
    for i in 0..=steps {
        let p = from + diff * (i as f32 / steps as f32);
        let (tx0, tx1, ty0, ty1) = overlapping_cells(p - half, p + half);
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                if grid.solid_part((tx, ty), p - half, p + half).is_some() {
                    let cell = (tx as usize, ty as usize);
                    let (tx, ty) = grid.tank_under(tx, ty).unwrap_or(cell);
                    return Some((tx, ty, p));
                }
            }
        }
    }
    None
}

/// Swept ray/box probe along `from -> to` that returns the first hit barrel
/// cell (`raw` 16 or 17), stopping if a non-barrel solid wall blocks the path first.
#[cfg(test)]
pub fn sweep_hit_barrel(
    grid: &TerrainGrid,
    from: Vec2,
    to: Vec2,
    half: Vec2,
) -> Option<(usize, usize)> {
    let diff = to - from;
    let steps = ((diff.length() / 4.0).ceil() as usize).max(1);
    for i in 1..=steps {
        let p = from + diff * (i as f32 / steps as f32);
        let (tx0, tx1, ty0, ty1) = overlapping_cells(p - half, p + half);
        let mut hit_solid = false;
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                if matches!(grid.raw(tx, ty), 16 | 17) {
                    return Some((tx as usize, ty as usize));
                }
                if grid.is_solid(tx, ty) {
                    hit_solid = true;
                }
            }
        }
        if hit_solid {
            return None;
        }
    }
    None
}
