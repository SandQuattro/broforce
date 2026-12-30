//! Delayed block collapse propagation, shaking loose blocks, and falling slabs.

use std::collections::BTreeMap;

use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::*;

use super::crates::loose_sprite;
use super::*;
use crate::alien_earth::{self, ALIEN_EARTH};
use crate::alien_flesh::{self, ALIEN_FLESH};
use crate::assets::L1TerrainSprites;
use crate::big_blocks::{BIG_BRICK, STATUE};
use crate::mouth_pipes::MOUTH_PIPE;
use crate::parallax::TILE;
use crate::player::{GRENADE_HALF, Grenade, SPRITE_OFFSET_Y, TERRAIN_HALF};
use crate::roofs::{BOARDS, is_roof, stand};
use crate::skulls::{self, SKULLS};

/// Seconds until the blocks around a destroyed one give way
/// (`Block.collapseDelayTime`).
pub(super) const COLLAPSE_DELAY: f32 = 0.2;
/// How long a slab shakes before it falls after `StepOnBlock`.
pub(super) const STEP_SHAKE_TIME: f32 = 0.35 * 1.425;
/// `CrumbleSurroundingBridges`: the chance that a falling block gives to those
/// beside it, the one that a slab, a barrel or a crate falls with it, the same of
/// a wide crate, and how much of it they keep.
pub(super) const FALL_PUSH: f32 = 0.5;
pub(super) const PUSH_LOOSE: f32 = 0.4;
pub(super) const PUSH_WIDE: f32 = 0.1;
pub(super) const PUSH_KEPT: f32 = 0.8;
/// `waistHeight` and `toeHeight`: where a hero touches a wall.
const GRIPS: [f32; 2] = [10.0, 4.0];

/// A block that is gone and has yet to bring down the ones around it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Broken {
    pub(super) cell: (usize, usize),
    pub(super) raw: u8,
    /// `collapseChance`: how surely the next one follows.
    pub(super) chance: f32,
    pub(super) delay: f32,
}

/// What comes down with the destroyed blocks.
#[derive(Debug, Clone, Default)]
pub struct Collapse {
    /// The blocks that are gone, for [`COLLAPSE_DELAY`].
    pub(super) broken: Vec<Broken>,
    /// The bridges that have just gone with a block beside them.
    pub(super) crumbled: Vec<((usize, usize), u8)>,
    /// `collapseChance` of the loose blocks where it is no longer 1.
    pub(super) chances: BTreeMap<(usize, usize), f32>,
    /// How many slabs have just begun to shake.
    pub(super) groans: usize,
    pub(super) seed: u32,
}

/// `BridgeBlock`.
pub(super) fn is_bridge(raw: u8) -> bool {
    matches!(raw, 4 | 5 | 40 | 61)
}

/// `BoulderBlock`: the raw value of the boulders and the containers, which are
/// doodads in the levels.
pub const HEAVY: u8 = 90;
/// `SandbagBlock`.
pub const SANDBAG: u8 = 83;
/// `SmallCageBlock`.
pub const SMALL_CAGE: u8 = 53;
/// `TyreBlock`: a crate of rubber. The levels have it as a doodad of the forest.
pub const TYRE: u8 = 19;

/// `FallingBlock`: slabs, sandbags, barrels, tanks, crates, tyres, small cages, boulders,
/// roofs and huts fall whole. The eggs have a system of their own.
pub fn is_loose(raw: u8) -> bool {
    matches!(raw, 12 | 16..=TYRE | HEAVY | SANDBAG | SMALL_CAGE) || is_roof(raw)
}

/// What a loss of the block `below` does to the one `above`, by the rules of
/// `Block.DelayedCollapseAbove`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Follows {
    Never,
    ByChance,
    Always,
}

pub(super) fn follows(below: u8, above: u8) -> Follows {
    // The same `groundType` of the prefabs.
    let kind = |raw| match raw {
        43 | 45 | 46 | 57 => 1,
        3 | 50 | 59 => 2,
        78 => 21,
        raw => raw,
    };
    match (below, above) {
        // The chance of a ladder is 0.
        (_, 0 | 6 | 39 | 63..=65 | 13) => Follows::Never,
        (_, 26 | PIPE | MOUTH_PIPE | 42) | (26 | 42, _) => Follows::Never,
        (_, 31..=33) if is_bridge(below) => Follows::ByChance,
        (_, 31..=33) if matches!(kind(below), 1 | 21 | 47 | 48) => Follows::ByChance,
        (_, 31..=33) => Follows::Never,
        _ if is_bridge(above) || is_loose(above) => Follows::Always,
        _ if is_bridge(below) || matches!(kind(below), 1 | 21 | 47 | 48) => Follows::ByChance,
        _ if kind(below) == kind(above) => Follows::ByChance,
        _ => Follows::Never,
    }
}

/// Takes out the blocks that have shaken long enough.
fn shaken(shaking: &mut BTreeMap<(usize, usize), f32>, dt: f32) -> Vec<(usize, usize)> {
    let mut done = Vec::new();
    shaking.retain(|&cell, left| {
        *left -= dt;
        if *left <= 0.0 {
            done.push(cell);
        }
        *left > 0.0
    });
    done
}

/// The blocks around the destroyed ones give way, and the loose ones shake and
/// fall.
#[allow(clippy::too_many_arguments)]
pub fn update_block_collapse(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<crate::cutscene::CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    terrain_art: Option<Res<L1TerrainSprites>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: ResMut<TerrainDirty>,
    mut sfx: Option<ResMut<Messages<crate::audio::Sfx>>>,
    mut vfx: Option<ResMut<Messages<crate::vfx::VfxEvent>>>,
    mut z_seq: Local<u32>,
    mut rng: Local<u32>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (cell, raw) in grid.crumble(dt) {
        if let Some(hp) = terrain_hp.as_deref_mut() {
            hp.hp[cell.1][cell.0] = 0;
        }
        dirty.0 = true;
        let pos = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
        if raw == SKULLS {
            skulls::scatter(&mut sfx, &mut vfx, pos, None);
            continue;
        }
        if raw == ALIEN_EARTH {
            alien_earth::burst(&mut sfx, &mut vfx, pos, &mut rng);
            continue;
        }
        if raw == ALIEN_FLESH {
            alien_flesh::burst(&mut sfx, &mut vfx, pos, &mut rng);
            continue;
        }
        let stone = matches!(raw, 2 | BIG_BRICK | 21 | STATUE);
        let sound = if is_bridge(raw) {
            crate::audio::Sfx::TileBreakWood
        } else if stone {
            crate::audio::Sfx::TileBreakStone
        } else {
            crate::audio::Sfx::TileBreakDirt
        };
        crate::audio::emit_sfx(&mut sfx, sound);
        let look = if is_bridge(raw) {
            crate::vfx::VfxEvent::WoodDebris { pos }
        } else {
            crate::vfx::VfxEvent::CeilingDebris { pos, stone }
        };
        crate::vfx::emit_vfx(&mut vfx, look);
    }
    dirty.0 |= !grid.crate_debris.is_empty();
    for ((x, y), raw) in std::mem::take(&mut grid.roofs.debris) {
        dirty.0 = true;
        let pos = Vec2::new(x as f32, y as f32) * TILE;
        crate::roofs::break_up(&mut sfx, &mut vfx, raw, pos);
    }
    for ((x, y), damage) in std::mem::take(&mut grid.skulls.shot) {
        dirty.0 = true;
        let pos = Vec2::new(x as f32, y as f32) * TILE;
        skulls::scatter(&mut sfx, &mut vfx, pos, Some(damage));
    }
    for wound in std::mem::take(&mut grid.wounds) {
        dirty.0 |= wound.is_broken;
        wound.bleed(&mut sfx, &mut vfx, &mut rng);
    }
    for (x, y) in std::mem::take(&mut grid.flesh.broken) {
        dirty.0 = true;
        let pos = Vec2::new(x as f32, y as f32) * TILE;
        alien_flesh::burst(&mut sfx, &mut vfx, pos, &mut rng);
    }
    for _ in 0..std::mem::take(&mut grid.collapse.groans) {
        crate::audio::emit_sfx(&mut sfx, crate::audio::Sfx::SlabShake);
    }
    for cell in shaken(&mut grid.roofs.shaking, dt) {
        *z_seq = z_seq.wrapping_add(1);
        let art = terrain_art.as_deref();
        let hp = terrain_hp.as_deref_mut();
        dirty.0 |= drop_behind(&mut commands, art, &mut grid, hp, cell, *z_seq);
    }
    for cell in shaken(&mut grid.shaking, dt) {
        *z_seq = z_seq.wrapping_add(1);
        let art = terrain_art.as_deref();
        let has_fallen = match grid.crate_at(cell.0, cell.1) {
            Some(i) => drop_wide_crate(
                &mut commands,
                art,
                &mut grid,
                terrain_hp.as_deref_mut(),
                i,
                *z_seq,
            ),
            None => {
                drop_block(&mut commands, art, &mut grid, cell, *z_seq);
                true
            }
        };
        if let Some(hp) = terrain_hp.as_deref_mut()
            && has_fallen
        {
            hp.hp[cell.1][cell.0] = 0;
        }
        dirty.0 = true;
    }
}

/// Where the falling blocks are drawn: the crates before the units, and the
/// slabs behind them.
fn falling_z(raw: u8, z_seq: u32) -> f32 {
    let z = if matches!(raw, 12 | SANDBAG) {
        layer(2.0)
    } else {
        crate::vfx::Z_VFX + 0.45
    };
    z + z_seq as f32 * Z_UNIQUE_STEP
}

/// `FallingBlock.StartFalling` of a block of one cell.
fn drop_block(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    grid: &mut TerrainGrid,
    (x, y): (usize, usize),
    z_seq: u32,
) {
    let raw = grid.cells[y][x];
    let Rolled { variant, turns } = grid.release_cell(x, y);
    let pos = Vec2::new(x as f32, y as f32) * TILE;
    if matches!(raw, 16 | 17) {
        let barrel = RollingBarrel {
            raw,
            variant,
            turns,
            phase: BarrelPhase::Falling,
            z_angle: 0.0,
            z_angle_vel: 0.0,
            z_angle_target: 0.0,
            pivot: pos,
            start_pos: pos,
            start_col: x,
            row: y,
            roll_dir: 0,
            rolled_onto_units: false,
            vel_y: 0.0,
            fuse: None,
        };
        spawn_rolling_barrel(commands, art, barrel, pos, z_seq);
        return;
    }
    let block = FallingBlock {
        vel_y: 0.0,
        raw,
        variant,
        home: (x, y),
    };
    if is_roof(raw) {
        drop_roof(commands, art, grid.is_city, block, z_seq);
        return;
    }
    let sprite = art.map(|art| loose_sprite(art, grid.is_hell, raw, variant).0);
    let tf = Transform::from_translation(pos.extend(falling_z(raw, z_seq)))
        .with_rotation(quarter_turns(turns));
    commands.spawn((block, sprite.unwrap_or_default(), tf));
}

/// The same of a board or a post of a hut. Returns `false` if it has nowhere to
/// fall to.
fn drop_behind(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    grid: &mut TerrainGrid,
    terrain_hp: Option<&mut TerrainHealth>,
    cell: (usize, usize),
    z_seq: u32,
) -> bool {
    let (x, y) = cell;
    let raw = grid.back[y][x];
    if raw == BOARDS && is_barrel_supported(grid, x, y) {
        // `CrateBlock.Land` breaks only what is fast.
        if let Some(board) = grid.roofs.behind.get_mut(&cell) {
            board.is_settled = true;
        }
        grid.let_go(cell, raw, FALL_PUSH);
        // `landDamage`.
        let hit = terrain_hp.map(|hp| crush_terrain_cell(grid, hp, x, y - 1, 1));
        if let Some(CellDamageResult::Destroyed(raw)) = hit {
            grid.collapse.crumbled.push(((x, y - 1), raw));
        }
        // `RoofBlock.Land`.
        grid.disturb(x as i32, y as i32 - 1);
        return false;
    }
    let Some(piece) = grid.roofs.behind.remove(&cell) else {
        return false;
    };
    grid.back[y][x] = 0;
    if raw == BOARDS {
        grid.let_go(cell, raw, FALL_PUSH);
    } else {
        // `canCollapseAboveBlocks` of the posts is off.
        grid.pull(cell, FALL_PUSH);
    }
    let block = FallingBlock {
        vel_y: 0.0,
        raw,
        variant: piece.look,
        home: cell,
    };
    drop_roof(commands, art, grid.is_city, block, z_seq);
    true
}

fn drop_roof(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    is_city: bool,
    block: FallingBlock,
    z_seq: u32,
) {
    let (x, y) = block.home;
    let at = Vec2::new(x as f32, y as f32) * TILE;
    let look = (block.raw, block.variant);
    // Between two of those that stand.
    let lift = (z_seq as f32 + 0.5) * Z_UNIQUE_STEP;
    let roof = stand(commands, art, is_city, look, at, lift);
    commands.entity(roof).insert(block);
}

/// The same of a wide crate. Returns `false` if something still holds it.
fn drop_wide_crate(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    grid: &mut TerrainGrid,
    terrain_hp: Option<&mut TerrainHealth>,
    index: usize,
    z_seq: u32,
) -> bool {
    let wide = grid.crates[index];
    if grid.chained_crates.contains(&wide.doodad) {
        return false;
    }
    // `BoulderBlock.DamageGroundUnderneath`: whatever still holds one half gives
    // way as well, unless it is too hard.
    if let Some(hp) = terrain_hp {
        for col in wide.cols() {
            if is_barrel_supported(grid, col, wide.row) {
                crush_terrain_cell(grid, hp, col, wide.row - 1, 15);
            }
        }
    }
    let mut cols = wide.cols();
    if cols.any(|col| is_barrel_supported(grid, col, wide.row)) {
        return false;
    }
    // `crush_terrain_cell` above can destroy a crate underneath (`swap_remove`),
    // shifting or removing `wide` in `grid.crates`.
    let Some(index) = grid.crate_at(wide.col, wide.row) else {
        return false;
    };
    grid.release_crate(index);
    commands.spawn((
        FallingBlock {
            vel_y: 0.0,
            raw: wide.raw(),
            variant: 0,
            home: (wide.col, wide.row),
        },
        wide,
        wide.sprite(art),
        Transform::from_xyz(
            wide.col as f32 * TILE,
            wide.row as f32 * TILE,
            falling_z(18, z_seq),
        )
        .with_rotation(quarter_turns(wide.turns)),
    ));
    true
}

/// `FallingBlock.StepOn`: a slab begins to shake when somebody lands on it, when
/// the hero holds on to it or jumps against it, and when a grenade touches it. A
/// grenade does nothing to skulls (`SandBlock.StepOn`).
pub fn update_falling_slabs(
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    input: Option<Res<crate::input::PlayerInput>>,
    heroes: Query<(Entity, &crate::player::Player, &Transform)>,
    mooks: Query<(
        Entity,
        &crate::doodads::Mook,
        &crate::doodads::MookExtra,
        &Transform,
    )>,
    grenades: Query<(&Grenade, &Transform)>,
    mut falling: Local<EntityHashSet>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let mut touched = Vec::new();
    let feet_of = |tf: &Transform, offset| tf.translation.truncate() - Vec2::new(0.0, offset);
    let holds_up = input.is_some_and(|input| input.jump_held || input.move_y > 0.0);
    for (_, hero, tf) in &heroes {
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        // `ConstrainToWalls`.
        if hero.wall_dir != 0 {
            let side = hero.wall_dir as f32 * (TERRAIN_HALF.x + 2.0);
            for height in GRIPS {
                touched.push(feet + Vec2::new(side, height));
            }
        }
        // `HitCeiling`.
        if hero.vel.y > 0.0 && holds_up {
            touched.push(feet + Vec2::new(0.0, TERRAIN_HALF.y * 2.0 + hero.vel.y * dt + 1.0));
        }
    }
    let heroes = heroes
        .iter()
        .map(|(who, hero, tf)| (who, hero.vel, feet_of(tf, SPRITE_OFFSET_Y)));
    let mooks = mooks
        .iter()
        .map(|(who, mook, ex, tf)| (who, mook.vel, feet_of(tf, ex.kind.frame_dims().2)));
    // `TestVanDammeAnim.Land`: only a fall counts.
    let fell = std::mem::take(&mut *falling);
    for (who, vel, feet) in heroes.chain(mooks) {
        if vel.y < -50.0 {
            falling.insert(who);
        } else if vel.y >= 0.0
            && fell.contains(&who)
            && standing_on_solid(&grid, feet, TERRAIN_HALF.x)
        {
            touched.extend([0.0, 6.0, -6.0].map(|side| feet + Vec2::new(side, -1.0)));
        }
    }
    for at in &touched {
        let (col, row) = (cell_at(at.x), cell_at(at.y));
        if grid.raw(col, row) == SKULLS {
            grid.skulls.step_on((col as usize, row as usize));
        }
    }
    // `Map.ConstrainToBlocks`.
    for (grenade, tf) in &grenades {
        let at = tf.translation.truncate();
        for way in [Vec2::X, Vec2::Y] {
            let speed = grenade.vel.dot(way);
            if speed != 0.0 {
                touched.push(at + way * (speed * dt + speed.signum() * (GRENADE_HALF.x + 1.0)));
            }
        }
    }
    for at in touched {
        let (col, row) = (cell_at(at.x), cell_at(at.y));
        if matches!(grid.raw(col, row), 12 | SANDBAG) {
            grid.shake(col, row, STEP_SHAKE_TIME);
        }
    }
}

/// Column or row of a coordinate.
pub(super) fn cell_at(at: f32) -> i32 {
    ((at + TILE * 0.5) / TILE).floor() as i32
}
