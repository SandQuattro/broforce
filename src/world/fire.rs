use bevy::prelude::*;

use crate::assets::GameSprites;
use crate::constants::{ENEMY_HALF_H, ENEMY_HALF_W, TILE_SIZE, Z_OVERHANG};
use crate::entities::enemy::Enemy;
use crate::entities::props::ExplosiveBarrel;
use crate::game_state::{GameProgress, LevelEntity};
use crate::juice::{Hitstop, spawn_burst_particles, spawn_smoke_puff, spawn_tile_debris};
use crate::world::LevelWorld;
use crate::world::collapse::WorldDynamics;
use crate::world::physics::aabb_overlaps;
use crate::world::tilemap::{TileKind, TileMap};

const WOOD_BURN_TIME: f32 = 1.85;
const GRASS_BURN_TIME: f32 = 1.25;
const FIRE_SPREAD_INTERVAL: f32 = 0.42;

/// Per-tile burning state managed inside `WorldDynamics::fires`.
#[derive(Debug, Clone)]
pub struct TileFireState {
    pub fuel: f32,
    pub spread_timer: f32,
    pub fx_timer: f32,
    pub damage_timer: f32,
    pub visual: Option<Entity>,
}

/// Marker component for flickering tile fire overlay sprites.
#[derive(Component)]
pub struct TileFireVisual;

/// Returns true for combustible terrain materials (wood structures & surface grass).
/// Stone, concrete, bedrock, ice, and air are non-flammable and block fire spread.
pub fn is_flammable(kind: TileKind) -> bool {
    matches!(kind, TileKind::Wood | TileKind::GrassDirt)
}

/// Ignites a single flammable tile if it isn't already burning.
/// Returns `true` if a new fire started.
pub fn ignite_tile(
    commands: &mut Commands,
    sprites: &GameSprites,
    dynamics: &mut WorldDynamics,
    map: &TileMap,
    x: i32,
    y: i32,
) -> bool {
    if !map.in_bounds(x, y) {
        return false;
    }
    let kind = map.get_kind(x, y);
    if !is_flammable(kind) {
        return false;
    }
    let key = (x as usize, y as usize);
    if dynamics.fires.contains_key(&key) {
        return false;
    }

    let fuel = match kind {
        TileKind::Wood => WOOD_BURN_TIME,
        TileKind::GrassDirt => GRASS_BURN_TIME,
        _ => return false,
    };

    let pos = TileMap::tile_to_world(key.0, key.1);
    let y_offset = if kind == TileKind::GrassDirt {
        6.0
    } else {
        2.0
    };
    let visual = commands
        .spawn((
            LevelEntity,
            TileFireVisual,
            Sprite {
                image: sprites.flame.clone(),
                custom_size: Some(Vec2::new(14.0, 14.0)),
                color: Color::srgb(1.0, 0.85, 0.45),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y + y_offset, Z_OVERHANG + 0.6),
        ))
        .id();

    dynamics.fires.insert(
        key,
        TileFireState {
            fuel,
            spread_timer: FIRE_SPREAD_INTERVAL,
            fx_timer: 0.08,
            damage_timer: 0.15,
            visual: Some(visual),
        },
    );
    true
}

/// Ignites all flammable tiles within `radius` of a world-space point (e.g. explosion rim).
pub fn ignite_tiles_in_radius(
    commands: &mut Commands,
    sprites: &GameSprites,
    dynamics: &mut WorldDynamics,
    map: &TileMap,
    center: Vec2,
    radius: f32,
) {
    let min_tx = ((center.x - radius) / TILE_SIZE).floor() as i32;
    let max_tx = ((center.x + radius) / TILE_SIZE).floor() as i32;
    let min_ty = ((center.y - radius) / TILE_SIZE).floor() as i32;
    let max_ty = ((center.y + radius) / TILE_SIZE).floor() as i32;

    for ty in min_ty..=max_ty {
        for tx in min_tx..=max_tx {
            if !map.in_bounds(tx, ty) {
                continue;
            }
            let tile_center = TileMap::tile_to_world(tx as usize, ty as usize);
            if tile_center.distance(center) <= radius {
                ignite_tile(commands, sprites, dynamics, map, tx, ty);
            }
        }
    }
}

/// Pure fire spread helper: returns orthogonal flammable neighbors of `(x, y)`.
/// Fire strictly cannot pass through stone, bedrock, ice, or empty air.
pub fn flammable_neighbors(map: &TileMap, x: usize, y: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
        let nx = x as i32 + dx;
        let ny = y as i32 + dy;
        if map.in_bounds(nx, ny) && is_flammable(map.get_kind(nx, ny)) {
            out.push((nx as usize, ny as usize));
        }
    }
    out
}

/// Advances active tile fires: flickers visuals, emits warning smoke, spreads strictly to
/// adjacent flammable tiles, lights touching barrels, scorches nearby enemies, and burns out.
#[allow(clippy::too_many_arguments)]
pub fn step_tile_fires(
    mut commands: Commands,
    time: Res<Time>,
    hitstop: Res<Hitstop>,
    mut level_world: ResMut<LevelWorld>,
    mut dynamics: ResMut<WorldDynamics>,
    mut progress: ResMut<GameProgress>,
    sprites: Res<GameSprites>,
    mut fire_vis_q: Query<(&mut Sprite, &mut Transform), With<TileFireVisual>>,
    mut enemies: Query<(&mut Enemy, &Transform), Without<TileFireVisual>>,
    mut barrels: Query<(&mut ExplosiveBarrel, &Transform), Without<TileFireVisual>>,
) {
    if hitstop.is_active() || dynamics.fires.is_empty() {
        return;
    }

    let dt = time.delta_secs().min(0.05);
    let t_now = time.elapsed_secs();

    let mut to_spread = Vec::new();
    let mut burned_out = Vec::new();
    let mut vanished = Vec::new();
    let mut burn_damage_spots = Vec::new();
    let mut barrel_heat_spots = Vec::new();

    for (&(x, y), fire) in &mut dynamics.fires {
        let kind = level_world.map.get_kind(x as i32, y as i32);
        if !is_flammable(kind) {
            vanished.push((x, y));
            continue;
        }

        let pos = TileMap::tile_to_world(x, y);
        fire.fuel -= dt;
        fire.spread_timer -= dt;
        fire.fx_timer -= dt;
        fire.damage_timer -= dt;

        // Flicker flame overlay so hazard is unmistakable ahead of contact
        if let Some(vis) = fire.visual
            && let Ok((mut spr, mut tf)) = fire_vis_q.get_mut(vis)
        {
            let pulse = 0.88 + 0.24 * (t_now * 22.0 + x as f32 * 1.7).sin().abs();
            tf.scale = Vec3::new(pulse, pulse, 1.0);
            spr.flip_x = ((t_now * 14.0 + y as f32) as u32).is_multiple_of(2);
        }

        if fire.fx_timer <= 0.0 {
            fire.fx_timer = 0.24;
            spawn_smoke_puff(&mut commands, &sprites, pos + Vec2::new(0.0, 7.0));
            spawn_burst_particles(
                &mut commands,
                &sprites,
                &mut progress,
                pos + Vec2::new(0.0, 4.0),
                2,
                Color::srgb(1.0, 0.62, 0.16),
                45.0,
                0.24,
            );
        }

        if fire.spread_timer <= 0.0 {
            fire.spread_timer = FIRE_SPREAD_INTERVAL;
            for (nx, ny) in flammable_neighbors(&level_world.map, x, y) {
                to_spread.push((nx, ny));
            }
        }

        if fire.damage_timer <= 0.0 {
            fire.damage_timer = 0.34;
            burn_damage_spots.push(pos);
        }
        barrel_heat_spots.push(pos);

        if fire.fuel <= 0.0 {
            burned_out.push((x, y, kind));
        }
    }

    // Apply fire heat to touching barrels & enemies
    for bpos in barrel_heat_spots {
        for (mut barrel, btf) in &mut barrels {
            if btf.translation.truncate().distance(bpos) <= TILE_SIZE * 1.05 {
                barrel.ignite_with_delay(0.18);
            }
        }
    }
    for fpos in burn_damage_spots {
        for (mut enemy, etf) in &mut enemies {
            if enemy.hp <= 0 {
                continue;
            }
            if aabb_overlaps(
                fpos + Vec2::Y * 4.0,
                Vec2::splat(TILE_SIZE * 0.55),
                etf.translation.truncate(),
                Vec2::new(ENEMY_HALF_W, ENEMY_HALF_H),
            ) {
                enemy.hp -= 7;
                enemy.hurt_flash = 0.12;
            }
        }
    }

    // Spread to adjacent flammable tiles
    for (nx, ny) in to_spread {
        ignite_tile(
            &mut commands,
            &sprites,
            &mut dynamics,
            &level_world.map,
            nx as i32,
            ny as i32,
        );
    }

    // Clean up fires whose underlying tile was already blasted away
    for key in vanished {
        if let Some(fire) = dynamics.fires.remove(&key)
            && let Some(vis) = fire.visual
        {
            commands.entity(vis).despawn();
        }
    }

    // Extinguish burned-out tiles: Wood burns away completely, Grass chars to Dirt!
    for (x, y, kind) in burned_out {
        if let Some(fire) = dynamics.fires.remove(&(x, y))
            && let Some(vis) = fire.visual
        {
            commands.entity(vis).despawn();
        }
        let pos = TileMap::tile_to_world(x, y);
        match kind {
            TileKind::Wood => {
                level_world.map.set(x, y, TileKind::Empty);
                spawn_tile_debris(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    pos,
                    TileKind::Wood,
                    4,
                );
            }
            TileKind::GrassDirt => {
                level_world.map.set(x, y, TileKind::Dirt);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fire_only_spreads_to_flammable_neighbors_and_never_through_stone() {
        let mut map = TileMap::new(8, 5);
        map.set(2, 2, TileKind::Wood);
        map.set(3, 2, TileKind::Wood);
        map.set(4, 2, TileKind::Stone);
        map.set(5, 2, TileKind::Wood);
        map.set(2, 1, TileKind::GrassDirt);

        let n1 = flammable_neighbors(&map, 2, 2);
        assert!(n1.contains(&(3, 2)));
        assert!(n1.contains(&(2, 1)));
        assert_eq!(n1.len(), 2);

        // Stone at (4, 2) blocks spread to (5, 2)
        let n2 = flammable_neighbors(&map, 3, 2);
        assert!(n2.contains(&(2, 2)));
        assert!(!n2.contains(&(4, 2)));
        assert!(!n2.contains(&(5, 2)));
    }
}
