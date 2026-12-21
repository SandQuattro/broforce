use std::collections::{HashMap, HashSet, VecDeque};

use bevy::prelude::*;

use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    BARREL_HALF_H, BARREL_HALF_W, ENEMY_HALF_H, ENEMY_HALF_W, GRAVITY, MAX_FALL_SPEED, TILE_SIZE,
    Z_PROPS,
};
use crate::entities::boss::{ArmoredBoss, handle_boss_damage_outcome};
use crate::entities::enemy::Enemy;
use crate::entities::props::ExplosiveBarrel;
use crate::game_state::{ExplosionEvent, GameProgress, LevelEntity};
use crate::juice::{Hitstop, ScreenShake, spawn_blood_splatter, spawn_tile_debris};
use crate::world::LevelWorld;
use crate::world::fire::TileFireState;
use crate::world::physics::aabb_overlaps;
use crate::world::tilemap::{TileKind, TileMap};

/// Telegraph tremor duration before an unsupported wooden section detaches and falls.
pub const COLLAPSE_TELEGRAPH_TIME: f32 = 0.18;

/// Dynamic world state for collapsing structures and spreading tile fires.
/// Cleared completely on level load / restart.
#[derive(Resource, Default)]
pub struct WorldDynamics {
    pub pending_collapse: HashMap<(usize, usize), f32>,
    pub fires: HashMap<(usize, usize), TileFireState>,
}

impl WorldDynamics {
    pub fn clear(&mut self) {
        self.pending_collapse.clear();
        self.fires.clear();
    }
}

/// Physical falling wooden deck/crate section after its supports are destroyed.
/// Deals crush damage on its first impact, ignites barrels, then shatters into safe debris.
#[derive(Component)]
pub struct FallingBlock {
    pub vel: Vec2,
    pub has_struck: bool,
}

/// Returns true if a ladder tile at `(lx, ly)` connects straight down to solid ground.
fn ladder_reaches_solid(map: &TileMap, lx: i32, ly: i32) -> bool {
    if map.get_kind(lx, ly) != TileKind::Ladder {
        return false;
    }
    let mut y = ly - 1;
    while y >= 0 {
        let k = map.get_kind(lx, y);
        if k.is_solid() && k != TileKind::Wood {
            return true;
        }
        if k != TileKind::Ladder {
            return false;
        }
        y -= 1;
    }
    false
}

/// Pure structural stability check for wooden bridges, roofs, and crates.
/// A 4-connected group of `TileKind::Wood` tiles remains standing if at least one tile
/// in the group is anchored to a non-wood solid block (or a grounded ladder post) on its
/// left, right, or underside. Returns every unsupported wood tile coordinate.
pub fn find_unsupported_wood(map: &TileMap) -> Vec<(usize, usize)> {
    let mut visited = HashSet::new();
    let mut unsupported = Vec::new();

    for y in 0..map.height {
        for x in 0..map.width {
            if map.get_kind(x as i32, y as i32) != TileKind::Wood || visited.contains(&(x, y)) {
                continue;
            }

            // Flood-fill this 4-connected wooden span
            let mut component = Vec::new();
            let mut queue = VecDeque::new();
            let mut supported = false;
            visited.insert((x, y));
            queue.push_back((x, y));

            while let Some((cx, cy)) = queue.pop_front() {
                component.push((cx, cy));
                let ix = cx as i32;
                let iy = cy as i32;

                // Check structural anchors on Left, Right, and Bottom
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1)] {
                    let nx = ix + dx;
                    let ny = iy + dy;
                    let nk = map.get_kind(nx, ny);
                    if (nk.is_solid() && nk != TileKind::Wood) || ladder_reaches_solid(map, nx, ny)
                    {
                        supported = true;
                    }
                }

                // Expand to 4-connected neighboring Wood tiles
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let nx = ix + dx;
                    let ny = iy + dy;
                    if map.in_bounds(nx, ny) {
                        let key = (nx as usize, ny as usize);
                        if map.get_kind(nx, ny) == TileKind::Wood && visited.insert(key) {
                            queue.push_back(key);
                        }
                    }
                }
            }

            if !supported {
                unsupported.extend(component);
            }
        }
    }

    unsupported
}

/// Detects newly unsupported wooden spans, telegraphs them with cracks & tremor,
/// then detaches them from the tilemap into physical `FallingBlock` entities.
#[allow(clippy::too_many_arguments)]
pub fn detect_and_step_collapses(
    mut commands: Commands,
    time: Res<Time>,
    hitstop: Res<Hitstop>,
    mut level_world: ResMut<LevelWorld>,
    mut dynamics: ResMut<WorldDynamics>,
    mut progress: ResMut<GameProgress>,
    sprites: Res<GameSprites>,
    mut tile_q: Query<(&mut Transform, &mut Sprite)>,
) {
    if hitstop.is_active() {
        return;
    }

    // 1. Register any newly unsupported wood tiles (never duplicates an already pending tile)
    let unsupported = find_unsupported_wood(&level_world.map);
    for (x, y) in unsupported {
        if let std::collections::hash_map::Entry::Vacant(entry) =
            dynamics.pending_collapse.entry((x, y))
        {
            entry.insert(COLLAPSE_TELEGRAPH_TIME);
            if let Some(&ent) = level_world.tile_entities.get(&(x, y))
                && let Ok((_, mut sprite)) = tile_q.get_mut(ent)
            {
                sprite.image = sprites.env.wood_cracked.clone();
            }
            spawn_tile_debris(
                &mut commands,
                &sprites,
                &mut progress,
                TileMap::tile_to_world(x, y),
                TileKind::Wood,
                2,
            );
        }
    }

    if dynamics.pending_collapse.is_empty() {
        return;
    }

    // 2. Step tremor timers & spawn physical FallingBlocks when ready
    let dt = time.delta_secs().min(0.05);
    let t_now = time.elapsed_secs();
    let mut ready = Vec::new();
    let mut gone = Vec::new();

    for (&(x, y), timer) in &mut dynamics.pending_collapse {
        if level_world.map.get_kind(x as i32, y as i32) != TileKind::Wood {
            gone.push((x, y));
            continue;
        }
        *timer -= dt;
        if *timer <= 0.0 {
            ready.push((x, y));
        } else if let Some(&ent) = level_world.tile_entities.get(&(x, y))
            && let Ok((mut tf, _)) = tile_q.get_mut(ent)
        {
            let base = TileMap::tile_to_world(x, y);
            let jitter = ((t_now * 90.0 + (x as f32) * 3.1).sin()) * 1.4;
            tf.translation.x = base.x + jitter;
            tf.translation.y = base.y - 0.5;
        }
    }

    for key in gone {
        dynamics.pending_collapse.remove(&key);
    }

    for (x, y) in ready {
        dynamics.pending_collapse.remove(&(x, y));
        if level_world.map.get_kind(x as i32, y as i32) != TileKind::Wood {
            continue;
        }
        // Clear old solid collision immediately and drop a single FallingBlock
        level_world.map.set(x, y, TileKind::Empty);
        let pos = TileMap::tile_to_world(x, y);
        commands.spawn((
            LevelEntity,
            FallingBlock {
                vel: Vec2::new(0.0, -24.0),
                has_struck: false,
            },
            Sprite {
                image: sprites.env.wood_cracked.clone(),
                custom_size: Some(Vec2::splat(TILE_SIZE)),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, Z_PROPS + 1.0),
        ));
    }
}

type FallingBossFilter = (Without<FallingBlock>, Without<Enemy>);
type FallingBarrelFilter = (Without<FallingBlock>, Without<Enemy>, Without<ArmoredBoss>);

/// Simulates falling collapsed sections: crushes enemies once, ignites barrels on impact,
/// and shatters cleanly on hitting solid ground.
#[allow(clippy::too_many_arguments)]
pub fn update_falling_blocks(
    mut commands: Commands,
    time: Res<Time>,
    hitstop: Res<Hitstop>,
    level_world: Res<LevelWorld>,
    mut progress: ResMut<GameProgress>,
    mut shake: ResMut<ScreenShake>,
    mut explosions: MessageWriter<ExplosionEvent>,
    sprites: Res<GameSprites>,
    sounds: Res<SoundBank>,
    mut blocks: Query<(Entity, &mut FallingBlock, &mut Transform)>,
    mut enemies: Query<(&mut Enemy, &Transform), Without<FallingBlock>>,
    mut bosses: Query<(&mut ArmoredBoss, &Transform), FallingBossFilter>,
    mut barrels: Query<(&mut ExplosiveBarrel, &Transform), FallingBarrelFilter>,
) {
    if hitstop.is_active() {
        return;
    }

    let dt = time.delta_secs().min(0.05);
    let block_half = Vec2::splat(TILE_SIZE * 0.45);

    for (entity, mut block, mut tf) in &mut blocks {
        block.vel.y = (block.vel.y - GRAVITY * dt).max(-MAX_FALL_SPEED);
        tf.translation.y += block.vel.y * dt;
        tf.rotate_z(2.4 * dt);

        let pos = tf.translation.truncate();

        // 1. Crush enemies on first contact, then shatter into harmless debris
        if !block.has_struck {
            for (mut enemy, etf) in &mut enemies {
                if enemy.hp <= 0 {
                    continue;
                }
                if aabb_overlaps(
                    pos,
                    block_half,
                    etf.translation.truncate(),
                    Vec2::new(ENEMY_HALF_W, ENEMY_HALF_H),
                ) {
                    block.has_struck = true;
                    enemy.hp -= 65;
                    enemy.hurt_flash = 0.2;
                    enemy.vel.y = -120.0;
                    spawn_blood_splatter(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        etf.translation.truncate(),
                    );
                    spawn_tile_debris(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        pos,
                        TileKind::Wood,
                        6,
                    );
                    shake.add_trauma(0.18);
                    sounds.play(&mut commands, sounds.melee.clone(), 0.45);
                    commands.entity(entity).despawn();
                    break;
                }
            }
            if block.has_struck {
                continue;
            }
        }

        // 1b. Dropped timber smashes Armored Boss panels for heavy damage!
        if !block.has_struck {
            for (mut boss, btf) in &mut bosses {
                if boss.is_dead() {
                    continue;
                }
                if aabb_overlaps(
                    pos,
                    block_half,
                    btf.translation.truncate(),
                    boss.half_extents(),
                ) {
                    block.has_struck = true;
                    let kind = boss.kind;
                    let outcome = boss.apply_damage(75);
                    handle_boss_damage_outcome(
                        &mut commands,
                        kind,
                        outcome,
                        btf.translation.truncate(),
                        &mut progress,
                        &mut shake,
                        Some(&mut explosions),
                        &sprites,
                        &sounds,
                    );
                    spawn_tile_debris(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        pos,
                        TileKind::Wood,
                        8,
                    );
                    shake.add_trauma(0.28);
                    sounds.play(&mut commands, sounds.melee.clone(), 0.55);
                    commands.entity(entity).despawn();
                    break;
                }
            }
            if block.has_struck {
                continue;
            }
        }

        // 2. Ignite barrels struck by falling bridge sections (preserving chain delay!)
        let mut hit_barrel = false;
        for (mut barrel, btf) in &mut barrels {
            if aabb_overlaps(
                pos,
                block_half,
                btf.translation.truncate(),
                Vec2::new(BARREL_HALF_W, BARREL_HALF_H),
            ) {
                barrel.ignite_now();
                hit_barrel = true;
                break;
            }
        }
        if hit_barrel {
            spawn_tile_debris(
                &mut commands,
                &sprites,
                &mut progress,
                pos,
                TileKind::Wood,
                5,
            );
            commands.entity(entity).despawn();
            continue;
        }

        // 3. Shatter cleanly upon striking solid ground or falling off the bottom
        let bot_point = Vec2::new(pos.x, pos.y - block_half.y);
        let (tx, ty) = TileMap::world_to_tile(bot_point);
        if pos.y < -24.0 || level_world.map.is_solid(tx, ty) {
            spawn_tile_debris(
                &mut commands,
                &sprites,
                &mut progress,
                pos,
                TileKind::Wood,
                5,
            );
            shake.add_trauma(0.08);
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::levels::{build_level, level_count};

    #[test]
    fn bridge_stays_on_one_support_and_collapses_when_last_support_breaks() {
        let mut map = TileMap::new(12, 8);
        // Two stone pillars at x=2 and x=7 with a 4-tile wooden bridge spanning x=3..=6
        for y in 0..=4 {
            map.set(2, y, TileKind::Stone);
            map.set(7, y, TileKind::Stone);
        }
        for x in 3..=6 {
            map.set(x, 4, TileKind::Wood);
        }

        // Supported on both ends
        assert!(find_unsupported_wood(&map).is_empty());

        // Break left pillar top: bridge still holds on right pillar
        map.set(2, 4, TileKind::Empty);
        assert!(find_unsupported_wood(&map).is_empty());

        // Break right pillar top: entire 4-tile span loses support!
        map.set(7, 4, TileKind::Empty);
        let dropped = find_unsupported_wood(&map);
        assert_eq!(dropped.len(), 4);
        for x in 3..=6 {
            assert!(dropped.contains(&(x, 4)));
        }
    }

    #[test]
    fn all_wood_in_both_levels_is_supported_at_initial_load() {
        for idx in 0..level_count() {
            let lvl = build_level(idx);
            let bad = find_unsupported_wood(&lvl.map);
            assert!(
                bad.is_empty(),
                "level {} has unsupported wood on load: {:?}",
                idx,
                bad
            );
        }
    }
}
