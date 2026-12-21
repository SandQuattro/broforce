use bevy::math::Vec2;

use crate::constants::TILE_SIZE;
use crate::world::tilemap::TileMap;

/// Result of resolving an AABB's movement against the tilemap for one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MoveResult {
    pub pos: Vec2,
    pub vel: Vec2,
    pub on_ground: bool,
    pub hit_ceiling: bool,
    pub hit_wall_left: bool,
    pub hit_wall_right: bool,
}

/// Resolves horizontal then vertical AABB movement against solid tiles in `map`.
/// Uses a tiny skin inset so grazing adjacent parallel tiles doesn't snag.
pub fn move_and_collide(
    map: &TileMap,
    pos: Vec2,
    vel: Vec2,
    half_extents: Vec2,
    dt: f32,
) -> MoveResult {
    // A long frame must not carry a falling actor across an entire tile.
    let steps = ((vel.abs().max_element() * dt / TILE_SIZE).ceil() as usize).max(1);
    let mut result = MoveResult {
        pos,
        vel,
        ..Default::default()
    };
    for _ in 0..steps {
        result = move_step(map, result.pos, result.vel, half_extents, dt / steps as f32);
    }
    // De-penetrate: in corridors shorter than the actor the ceiling and floor
    // resolvers push against each other until the core ends up inside solid
    // tile. Pop the actor out on top of the pile instead of entombing it.
    let (ctx, mut cty) = TileMap::world_to_tile(result.pos);
    if map.is_solid(ctx, cty) {
        let top = map.height as i32;
        while cty < top && map.is_solid(ctx, cty) {
            cty += 1;
        }
        result.pos.y = cty as f32 * TILE_SIZE + half_extents.y + 0.05;
        result.vel.y = result.vel.y.min(0.0);
        result.on_ground = true;
    }
    result
}

fn move_step(map: &TileMap, pos: Vec2, vel: Vec2, half_extents: Vec2, dt: f32) -> MoveResult {
    let skin = 0.05;
    let mut new_pos = pos;
    let mut new_vel = vel;
    let mut on_ground = false;
    let mut hit_ceiling = false;
    let mut hit_wall_left = false;
    let mut hit_wall_right = false;

    // 1. Horizontal axis
    let dx = new_vel.x * dt;
    if dx.abs() > 0.0 {
        new_pos.x += dx;
        let min_ty = ((new_pos.y - half_extents.y + skin) / TILE_SIZE).floor() as i32;
        let max_ty = ((new_pos.y + half_extents.y - skin) / TILE_SIZE).floor() as i32;

        if dx > 0.0 {
            let right_tx = ((new_pos.x + half_extents.x) / TILE_SIZE).floor() as i32;
            for ty in min_ty..=max_ty {
                if map.is_solid(right_tx, ty) {
                    new_pos.x = right_tx as f32 * TILE_SIZE - half_extents.x - skin;
                    new_vel.x = 0.0;
                    hit_wall_right = true;
                    break;
                }
            }
        } else {
            let left_tx = ((new_pos.x - half_extents.x) / TILE_SIZE).floor() as i32;
            for ty in min_ty..=max_ty {
                if map.is_solid(left_tx, ty) {
                    new_pos.x = (left_tx + 1) as f32 * TILE_SIZE + half_extents.x + skin;
                    new_vel.x = 0.0;
                    hit_wall_left = true;
                    break;
                }
            }
        }
    }

    // 2. Vertical axis
    let dy = new_vel.y * dt;
    if dy.abs() > 0.0 {
        new_pos.y += dy;
        let min_tx = ((new_pos.x - half_extents.x + skin) / TILE_SIZE).floor() as i32;
        let max_tx = ((new_pos.x + half_extents.x - skin) / TILE_SIZE).floor() as i32;

        if dy > 0.0 {
            let top_ty = ((new_pos.y + half_extents.y) / TILE_SIZE).floor() as i32;
            for tx in min_tx..=max_tx {
                if map.is_solid(tx, top_ty) {
                    new_pos.y = top_ty as f32 * TILE_SIZE - half_extents.y - skin;
                    new_vel.y = 0.0;
                    hit_ceiling = true;
                    break;
                }
            }
        } else {
            let bot_ty = ((new_pos.y - half_extents.y) / TILE_SIZE).floor() as i32;
            for tx in min_tx..=max_tx {
                if map.is_solid(tx, bot_ty) {
                    new_pos.y = (bot_ty + 1) as f32 * TILE_SIZE + half_extents.y + skin;
                    new_vel.y = 0.0;
                    on_ground = true;
                    break;
                }
            }
        }
    }

    // Ground probe if dy == 0 (or resting on floor)
    if !on_ground && new_vel.y <= 0.0 {
        let probe_y = new_pos.y - half_extents.y - 0.5;
        let bot_ty = (probe_y / TILE_SIZE).floor() as i32;
        let min_tx = ((new_pos.x - half_extents.x + skin) / TILE_SIZE).floor() as i32;
        let max_tx = ((new_pos.x + half_extents.x - skin) / TILE_SIZE).floor() as i32;
        for tx in min_tx..=max_tx {
            if map.is_solid(tx, bot_ty) {
                on_ground = true;
                break;
            }
        }
    }

    // Side wall probes for wall-slide / wall-climb even when vx is 0
    if !hit_wall_right {
        hit_wall_right = touches_wall_side(map, new_pos, half_extents, 1);
    }
    if !hit_wall_left {
        hit_wall_left = touches_wall_side(map, new_pos, half_extents, -1);
    }

    MoveResult {
        pos: new_pos,
        vel: new_vel,
        on_ground,
        hit_ceiling,
        hit_wall_left,
        hit_wall_right,
    }
}

/// Checks if an AABB is within 1.5 px of a solid wall on `dir` (-1 = left, +1 = right).
pub fn touches_wall_side(map: &TileMap, pos: Vec2, half_extents: Vec2, dir: i32) -> bool {
    let probe_x = if dir > 0 {
        pos.x + half_extents.x + 1.5
    } else {
        pos.x - half_extents.x - 1.5
    };
    let tx = (probe_x / TILE_SIZE).floor() as i32;
    let min_ty = ((pos.y - half_extents.y + 2.0) / TILE_SIZE).floor() as i32;
    let max_ty = ((pos.y + half_extents.y - 2.0) / TILE_SIZE).floor() as i32;
    for ty in min_ty..=max_ty {
        if map.is_solid(tx, ty) {
            return true;
        }
    }
    false
}

/// Checks if an AABB overlaps any ladder tile.
pub fn overlaps_ladder(map: &TileMap, pos: Vec2, half_extents: Vec2) -> bool {
    let min_tx = ((pos.x - half_extents.x * 0.6) / TILE_SIZE).floor() as i32;
    let max_tx = ((pos.x + half_extents.x * 0.6) / TILE_SIZE).floor() as i32;
    let min_ty = ((pos.y - half_extents.y + 1.0) / TILE_SIZE).floor() as i32;
    let max_ty = ((pos.y + half_extents.y - 1.0) / TILE_SIZE).floor() as i32;
    for ty in min_ty..=max_ty {
        for tx in min_tx..=max_tx {
            if map.is_ladder(tx, ty) {
                return true;
            }
        }
    }
    false
}

/// Checks if an AABB overlaps any spike hazard tile (using a forgiving inner hitbox).
pub fn overlaps_hazard(map: &TileMap, pos: Vec2, half_extents: Vec2) -> bool {
    let shrink = 2.0;
    let min_tx = ((pos.x - (half_extents.x - shrink).max(1.0)) / TILE_SIZE).floor() as i32;
    let max_tx = ((pos.x + (half_extents.x - shrink).max(1.0)) / TILE_SIZE).floor() as i32;
    let min_ty = ((pos.y - (half_extents.y - shrink).max(1.0)) / TILE_SIZE).floor() as i32;
    let max_ty = ((pos.y + (half_extents.y - shrink).max(1.0)) / TILE_SIZE).floor() as i32;
    for ty in min_ty..=max_ty {
        for tx in min_tx..=max_tx {
            if map.is_hazard(tx, ty) {
                return true;
            }
        }
    }
    false
}

/// Checks whether there is solid floor directly ahead of an actor moving in `dir` (-1 or +1).
pub fn has_floor_ahead(map: &TileMap, pos: Vec2, half_extents: Vec2, dir: f32) -> bool {
    let look_x = pos.x + dir.signum() * (half_extents.x + 4.0);
    let look_y = pos.y - half_extents.y - 4.0;
    let (tx, ty) = TileMap::world_to_tile(Vec2::new(look_x, look_y));
    map.is_solid(tx, ty)
}

/// Simple tile-stepping line-of-sight check between two world points.
pub fn has_line_of_sight(map: &TileMap, from: Vec2, to: Vec2) -> bool {
    let diff = to - from;
    let dist = diff.length();
    if dist < 1.0 {
        return true;
    }
    let steps = (dist / (TILE_SIZE * 0.45)).ceil() as i32;
    let step_vec = diff / steps as f32;
    for i in 1..steps {
        let p = from + step_vec * i as f32;
        let (tx, ty) = TileMap::world_to_tile(p);
        if map.is_solid(tx, ty) {
            return false;
        }
    }
    true
}

/// Basic AABB overlap helper for entity-vs-entity collisions.
pub fn aabb_overlaps(pos_a: Vec2, half_a: Vec2, pos_b: Vec2, half_b: Vec2) -> bool {
    (pos_a.x - pos_b.x).abs() < (half_a.x + half_b.x)
        && (pos_a.y - pos_b.y).abs() < (half_a.y + half_b.y)
}

/// Checks whether tile `(tx, ty)` is a safe standing spot: non-solid, non-hazard,
/// with solid non-hazard floor within 2 tiles directly beneath it.
fn is_safe_stand_cell(map: &TileMap, tx: i32, ty: i32) -> bool {
    if !map.in_bounds(tx, ty) {
        return false;
    }
    let here = map.get_kind(tx, ty);
    if here.is_solid() || here.is_hazard() {
        return false;
    }
    for dy in 1..=2 {
        let below = map.get_kind(tx, ty - dy);
        if below.is_hazard() {
            return false;
        }
        if below.is_solid() {
            return true;
        }
    }
    false
}

/// Finds a safe respawn position near `preferred` (e.g. a checkpoint flag whose floor
/// may have been blasted into spikes/pit). Searches outward horizontally for the nearest
/// intact ledge before falling back safely to `fallback` (the level's initial spawn).
pub fn find_safe_respawn_pos(map: &TileMap, preferred: Vec2, fallback: Vec2) -> Vec2 {
    let (ptx, pty) = TileMap::world_to_tile(preferred);
    if is_safe_stand_cell(map, ptx, pty) {
        return preferred;
    }

    for dist in 1..=6 {
        for dx in [-dist, dist] {
            for dy in [0, 1, -1, 2] {
                let cx = ptx + dx;
                let cy = pty + dy;
                if is_safe_stand_cell(map, cx, cy) {
                    return TileMap::tile_to_world(cx as usize, cy as usize);
                }
            }
        }
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::tilemap::TileKind;

    #[test]
    fn landing_on_floor_sets_on_ground_and_stops_fall() {
        let mut map = TileMap::new(10, 10);
        for x in 0..10 {
            map.set(x, 1, TileKind::Dirt);
        }

        let half = Vec2::new(5.0, 7.0);
        // Floor top is at y = 2 * TILE_SIZE = 32.0
        let start = Vec2::new(5.0 * TILE_SIZE, 42.0);
        let res = move_and_collide(&map, start, Vec2::new(0.0, -300.0), half, 0.05);

        assert!(res.on_ground);
        assert_eq!(res.vel.y, 0.0);
        assert!((res.pos.y - (32.0 + half.y)).abs() < 0.2);
    }

    #[test]
    fn destroying_floor_beneath_actor_causes_fall() {
        let mut map = TileMap::new(10, 10);
        map.set(4, 2, TileKind::Dirt);
        map.set(5, 2, TileKind::Dirt);

        let half = Vec2::new(5.0, 7.0);
        let pos = Vec2::new(4.5 * TILE_SIZE, 3.0 * TILE_SIZE + half.y + 0.05);

        // Standing solidly before destruction
        let res1 = move_and_collide(&map, pos, Vec2::new(0.0, -50.0), half, 0.016);
        assert!(res1.on_ground);

        // Destroy tiles underfoot
        map.set(4, 2, TileKind::Empty);
        map.set(5, 2, TileKind::Empty);

        let res2 = move_and_collide(&map, res1.pos, Vec2::new(0.0, -100.0), half, 0.05);
        assert!(!res2.on_ground);
        assert!(res2.pos.y < res1.pos.y);
    }

    #[test]
    fn wall_collision_and_wall_probe_work_for_wall_climb() {
        let mut map = TileMap::new(10, 10);
        for y in 0..8 {
            map.set(6, y, TileKind::Stone);
        }

        let half = Vec2::new(5.0, 7.0);
        let start = Vec2::new(5.5 * TILE_SIZE, 4.0 * TILE_SIZE);
        let res = move_and_collide(&map, start, Vec2::new(200.0, 0.0), half, 0.05);

        assert!(res.hit_wall_right);
        assert_eq!(res.vel.x, 0.0);
        assert!(touches_wall_side(&map, res.pos, half, 1));
        assert!(!touches_wall_side(&map, res.pos, half, -1));
    }

    #[test]
    fn ladder_and_hazard_detection() {
        let mut map = TileMap::new(10, 10);
        map.set(3, 3, TileKind::Ladder);
        map.set(5, 2, TileKind::Spikes);

        let half = Vec2::new(5.0, 7.0);
        assert!(overlaps_ladder(&map, TileMap::tile_to_world(3, 3), half));
        assert!(!overlaps_ladder(&map, TileMap::tile_to_world(1, 3), half));
        assert!(overlaps_hazard(&map, TileMap::tile_to_world(5, 2), half));
    }

    #[test]
    fn line_of_sight_blocked_by_solid_wall() {
        let mut map = TileMap::new(10, 10);
        let a = TileMap::tile_to_world(1, 3);
        let b = TileMap::tile_to_world(7, 3);
        assert!(has_line_of_sight(&map, a, b));

        map.set(4, 3, TileKind::Stone);
        assert!(!has_line_of_sight(&map, a, b));
    }

    #[test]
    fn fast_fall_cannot_skip_a_thin_platform() {
        let mut map = TileMap::new(6, 8);
        map.set(2, 1, TileKind::Wood);
        let result = move_and_collide(
            &map,
            Vec2::new(40.0, 40.0),
            Vec2::new(0.0, -420.0),
            Vec2::new(5.0, 7.0),
            0.05,
        );
        assert!(result.on_ground);
        assert!(result.pos.y >= 39.0);
    }

    #[test]
    fn actor_squeezed_into_solid_gets_pushed_out_on_top() {
        // A corridor shorter than the actor: bedrock floor with a solid slab
        // directly overhead. The ceiling and floor resolvers fight until the
        // core ends up inside solid tile; the de-penetration pops the actor
        // out on top of the slab instead of entombing it.
        let mut map = TileMap::new(8, 8);
        map.set(4, 3, TileKind::Stone);
        map.set(4, 1, TileKind::Bedrock);
        let half = Vec2::new(5.0, 7.0);
        let start = Vec2::new(4.5 * TILE_SIZE, 2.0 * TILE_SIZE);
        let res = move_and_collide(&map, start, Vec2::new(0.0, -60.0), half, 0.016);
        let (tx, ty) = TileMap::world_to_tile(res.pos);
        assert!(!map.is_solid(tx, ty), "core must leave solid tile");
        assert!(res.on_ground);
    }

    #[test]
    fn safe_respawn_relocates_when_checkpoint_floor_is_destroyed() {
        let mut map = TileMap::new(14, 8);
        for x in 1..13 {
            map.set(x, 2, TileKind::Dirt);
        }
        let spawn = TileMap::tile_to_world(2, 3);
        let flag = TileMap::tile_to_world(7, 3);
        assert_eq!(find_safe_respawn_pos(&map, flag, spawn), flag);

        // Blow out floor under flag (leaving spikes below) -> must step to intact neighbor
        map.set(7, 2, TileKind::Empty);
        map.set(7, 1, TileKind::Spikes);
        let moved = find_safe_respawn_pos(&map, flag, spawn);
        assert_ne!(moved, flag);
        let (mx, my) = TileMap::world_to_tile(moved);
        assert!(
            map.is_solid(mx, my - 1),
            "relocated spot must have solid floor"
        );

        // Destroy the entire surrounding area -> falls back to initial safe spawn
        for x in 1..13 {
            map.set(x, 2, TileKind::Empty);
        }
        assert_eq!(find_safe_respawn_pos(&map, flag, spawn), spawn);
    }
}
