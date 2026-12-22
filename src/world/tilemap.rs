use bevy::math::Vec2;

use crate::constants::{DIRT_HP, STONE_HP, TILE_SIZE, WOOD_HP};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TileKind {
    Empty,
    GrassDirt,
    Dirt,
    Stone,
    Bedrock,
    Wood,
    Ice,
    Ladder,
    Spikes,
}

impl TileKind {
    /// Solid tiles block movement in all directions.
    pub fn is_solid(self) -> bool {
        matches!(
            self,
            TileKind::GrassDirt
                | TileKind::Dirt
                | TileKind::Stone
                | TileKind::Bedrock
                | TileKind::Wood
                | TileKind::Ice
        )
    }

    pub fn is_destructible(self) -> bool {
        matches!(
            self,
            TileKind::GrassDirt | TileKind::Dirt | TileKind::Stone | TileKind::Wood | TileKind::Ice
        )
    }

    pub fn is_ladder(self) -> bool {
        matches!(self, TileKind::Ladder)
    }

    pub fn is_hazard(self) -> bool {
        matches!(self, TileKind::Spikes)
    }

    /// Whether bullets deal reduced chip damage (stone/concrete resists small arms, yields to explosives).
    pub fn bullet_damage_multiplier(self) -> f32 {
        match self {
            TileKind::Stone => 0.25,
            TileKind::Ice => 0.5,
            _ => 1.0,
        }
    }

    pub fn max_hp(self) -> i32 {
        match self {
            TileKind::GrassDirt | TileKind::Dirt => DIRT_HP,
            TileKind::Stone => STONE_HP,
            TileKind::Wood => WOOD_HP,
            TileKind::Ice => DIRT_HP,
            TileKind::Bedrock | TileKind::Empty | TileKind::Ladder | TileKind::Spikes => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileCell {
    pub kind: TileKind,
    pub hp: i32,
    /// Raw Broforce `TerrainType` byte from the original level grid (0 = empty).
    pub terrain: u8,
}

impl TileCell {
    pub fn new(kind: TileKind) -> Self {
        Self {
            kind,
            hp: kind.max_hp(),
            terrain: match kind {
                TileKind::Empty => 0,
                TileKind::GrassDirt | TileKind::Dirt => 1,
                TileKind::Stone | TileKind::Bedrock | TileKind::Ice => 2,
                TileKind::Wood => 18,
                TileKind::Ladder => 6,
                TileKind::Spikes => 0,
            },
        }
    }

    pub fn empty() -> Self {
        Self {
            kind: TileKind::Empty,
            hp: 0,
            terrain: 0,
        }
    }

    /// Returns true if the tile has taken visible damage.
    pub fn is_damaged(self) -> bool {
        let max = self.kind.max_hp();
        max > 0 && self.hp > 0 && self.hp < (max * 2) / 3
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageSource {
    Bullet,
    Explosion,
    Melee,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileDamageResult {
    pub x: usize,
    pub y: usize,
    pub old_kind: TileKind,
    pub destroyed: bool,
}

/// Core 2D destructible tile grid.
/// Coordinate system: (0, 0) is bottom-left tile; `y` increases upward to match Bevy world coordinates.
#[derive(Debug, Clone)]
pub struct TileMap {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<TileCell>,
    /// Tiles modified since last visual sync.
    pub dirty_tiles: Vec<(usize, usize)>,
}

impl TileMap {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            cells: vec![TileCell::empty(); width * height],
            dirty_tiles: Vec::new(),
        }
    }

    #[inline]
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height
    }

    #[inline]
    fn idx(&self, x: usize, y: usize) -> usize {
        y * self.width + x
    }

    pub fn get(&self, x: i32, y: i32) -> TileCell {
        if !self.in_bounds(x, y) {
            return TileCell::empty();
        }
        self.cells[self.idx(x as usize, y as usize)]
    }

    pub fn get_kind(&self, x: i32, y: i32) -> TileKind {
        self.get(x, y).kind
    }

    pub fn set(&mut self, x: usize, y: usize, kind: TileKind) {
        if x < self.width && y < self.height {
            let idx = self.idx(x, y);
            self.cells[idx] = TileCell::new(kind);
            self.dirty_tiles.push((x, y));
        }
    }

    /// Sets both the gameplay tile kind and the original raw TerrainType byte.
    pub fn set_raw(&mut self, x: usize, y: usize, kind: TileKind, terrain: u8) {
        if x < self.width && y < self.height {
            let idx = y * self.width + x;
            let mut cell = TileCell::new(kind);
            cell.terrain = terrain;
            self.cells[idx] = cell;
            self.dirty_tiles.push((x, y));
        }
    }

    /// Updates only the raw TerrainType byte (used by the lossless level loader).
    pub fn set_cell_terrain(&mut self, x: usize, y: usize, terrain: u8) {
        if x < self.width && y < self.height {
            let idx = y * self.width + x;
            self.cells[idx].terrain = terrain;
        }
    }

    /// Changes the gameplay kind while preserving the original raw TerrainType byte.
    pub fn set_kind_keep_terrain(&mut self, x: usize, y: usize, kind: TileKind) {
        if x < self.width && y < self.height {
            let idx = y * self.width + x;
            let terrain = self.cells[idx].terrain;
            let mut cell = TileCell::new(kind);
            cell.terrain = terrain;
            self.cells[idx] = cell;
            self.dirty_tiles.push((x, y));
        }
    }

    pub fn terrain_at(&self, x: i32, y: i32) -> u8 {
        if !self.in_bounds(x, y) {
            return 0;
        }
        self.cells[self.idx(x as usize, y as usize)].terrain
    }

    pub fn is_solid(&self, x: i32, y: i32) -> bool {
        // Left/right outer boundaries act as solid walls; bottom below 0 is a deadly pit.
        if x < 0 || x >= self.width as i32 {
            return true;
        }
        if y < 0 || y >= self.height as i32 {
            return false;
        }
        self.get_kind(x, y).is_solid()
    }

    pub fn is_ladder(&self, x: i32, y: i32) -> bool {
        self.get_kind(x, y).is_ladder()
    }

    pub fn is_hazard(&self, x: i32, y: i32) -> bool {
        self.get_kind(x, y).is_hazard()
    }

    /// World-space center of tile `(x, y)`.
    pub fn tile_to_world(x: usize, y: usize) -> Vec2 {
        Vec2::new((x as f32 + 0.5) * TILE_SIZE, (y as f32 + 0.5) * TILE_SIZE)
    }

    /// Grid cell `(x, y)` containing world point `pos`.
    pub fn world_to_tile(pos: Vec2) -> (i32, i32) {
        (
            (pos.x / TILE_SIZE).floor() as i32,
            (pos.y / TILE_SIZE).floor() as i32,
        )
    }

    pub fn world_bounds(&self) -> Vec2 {
        Vec2::new(
            self.width as f32 * TILE_SIZE,
            self.height as f32 * TILE_SIZE,
        )
    }

    /// Apply damage to a single tile. Returns `Some(TileDamageResult)` if the tile was affected.
    pub fn damage_tile(
        &mut self,
        x: i32,
        y: i32,
        raw_damage: i32,
        source: DamageSource,
    ) -> Option<TileDamageResult> {
        if !self.in_bounds(x, y) || raw_damage <= 0 {
            return None;
        }
        let ux = x as usize;
        let uy = y as usize;
        let idx = self.idx(ux, uy);
        let cell = self.cells[idx];
        if !cell.kind.is_destructible() {
            return None;
        }

        let effective_damage = match source {
            DamageSource::Bullet => {
                ((raw_damage as f32) * cell.kind.bullet_damage_multiplier()).round() as i32
            }
            DamageSource::Explosion | DamageSource::Melee => raw_damage,
        };
        if effective_damage <= 0 {
            return None;
        }

        let old_kind = cell.kind;
        let new_hp = cell.hp - effective_damage;
        let destroyed = new_hp <= 0;
        if destroyed {
            self.cells[idx] = TileCell::empty();
        } else {
            self.cells[idx].hp = new_hp;
        }
        if destroyed || cell.is_damaged() != self.cells[idx].is_damaged() {
            self.dirty_tiles.push((ux, uy));
        }

        Some(TileDamageResult {
            x: ux,
            y: uy,
            old_kind,
            destroyed,
        })
    }

    /// Apply circular explosion damage with distance falloff to all destructible tiles in radius.
    pub fn apply_explosion(
        &mut self,
        center: Vec2,
        radius: f32,
        base_damage: i32,
    ) -> Vec<TileDamageResult> {
        let mut results = Vec::new();
        if radius <= 0.0 || base_damage <= 0 {
            return results;
        }

        let min_tx = ((center.x - radius) / TILE_SIZE).floor() as i32;
        let max_tx = ((center.x + radius) / TILE_SIZE).floor() as i32;
        let min_ty = ((center.y - radius) / TILE_SIZE).floor() as i32;
        let max_ty = ((center.y + radius) / TILE_SIZE).floor() as i32;

        for ty in min_ty..=max_ty {
            for tx in min_tx..=max_tx {
                if !self.in_bounds(tx, ty) {
                    continue;
                }
                let tile_center = Self::tile_to_world(tx as usize, ty as usize);
                let dist = tile_center.distance(center);
                if dist <= radius {
                    // Linear falloff: 100% at center down to 35% at rim so blast edges feel crisp
                    let falloff = 1.0 - 0.65 * (dist / radius);
                    let dmg = ((base_damage as f32) * falloff).round() as i32;
                    if let Some(res) = self.damage_tile(tx, ty, dmg, DamageSource::Explosion) {
                        results.push(res);
                    }
                }
            }
        }
        results
    }

    pub fn take_dirty_tiles(&mut self) -> Vec<(usize, usize)> {
        std::mem::take(&mut self.dirty_tiles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirt_is_destroyed_by_bullets_and_stone_resists_more() {
        let mut map = TileMap::new(10, 10);
        map.set(2, 2, TileKind::Dirt);
        map.set(3, 2, TileKind::Stone);
        map.set(4, 2, TileKind::Bedrock);

        // Two 14-dmg bullets destroy dirt (24 HP)
        let r1 = map.damage_tile(2, 2, 14, DamageSource::Bullet).unwrap();
        assert!(!r1.destroyed);
        assert_eq!(map.get_kind(2, 2), TileKind::Dirt);

        let r2 = map.damage_tile(2, 2, 14, DamageSource::Bullet).unwrap();
        assert!(r2.destroyed);
        assert_eq!(map.get_kind(2, 2), TileKind::Empty);

        // Same bullets barely chip stone (85 HP, 0.25x bullet multiplier)
        let s1 = map.damage_tile(3, 2, 14, DamageSource::Bullet).unwrap();
        assert!(!s1.destroyed);
        assert!(map.get(3, 2).hp > 75);

        // Explosion easily shatters stone
        let s2 = map.damage_tile(3, 2, 95, DamageSource::Explosion).unwrap();
        assert!(s2.destroyed);
        assert_eq!(map.get_kind(3, 2), TileKind::Empty);

        // Bedrock is indestructible
        assert!(
            map.damage_tile(4, 2, 999, DamageSource::Explosion)
                .is_none()
        );
        assert_eq!(map.get_kind(4, 2), TileKind::Bedrock);
    }

    #[test]
    fn explosion_destroys_tiles_within_radius_and_spares_distant_tiles() {
        let mut map = TileMap::new(15, 15);
        for y in 0..15 {
            for x in 0..15 {
                map.set(x, y, TileKind::Dirt);
            }
        }

        let center = TileMap::tile_to_world(7, 7);
        let results = map.apply_explosion(center, 2.1 * TILE_SIZE, 90);
        assert!(!results.is_empty());

        // Center and immediate neighbors destroyed
        assert_eq!(map.get_kind(7, 7), TileKind::Empty);
        assert_eq!(map.get_kind(6, 7), TileKind::Empty);
        assert_eq!(map.get_kind(8, 7), TileKind::Empty);
        assert_eq!(map.get_kind(7, 6), TileKind::Empty);
        assert_eq!(map.get_kind(7, 8), TileKind::Empty);

        // Far corners untouched
        assert_eq!(map.get_kind(0, 0), TileKind::Dirt);
        assert_eq!(map.get_kind(14, 14), TileKind::Dirt);
    }
}
