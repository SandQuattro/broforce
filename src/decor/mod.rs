//! The breakable decorations of a level (`Doodad`, `DoodadScaffolding`): bushes,
//! pots, skulls, fences, and scaffolds.

mod catalog;
mod spawn;
mod systems;

use bevy::prelude::*;

use crate::assets::decor_prefabs::{Body, DecorDef, DecorPiece};
use crate::assets::hanging_prefabs::Piece;
use crate::doodads::Z_DOODAD;
use crate::parallax::TILE;
use crate::player::Z_PLAYER;
use crate::terrain::{OneWayPlatform, TerrainGrid, Z_BACKWALL, Z_FOREGROUND_DOODADS};

#[cfg(test)]
pub use catalog::prefabs;
pub use catalog::{is_wire, sheets, sheets_for_level, windows};
pub use spawn::{perch_gulls, raise_towers, spawn_decor};
pub use systems::{crumble, drop_piece, drop_pieces, lay_ledges, slide_impaled, strike_decor};

pub type Cell = (i32, i32);

/// `Projectile` and `Map.DamageDoodads`: how far a shot reaches.
pub const SHOT_REACH: f32 = 8.0;
/// `Doodad.DamageOptional`: this much over its health ruins a doodad at once.
const RUIN: i32 = 4;
/// `DoodadScaffolding.Collapse`: to the next scaffold and the blocks that it holds,
/// and to the blocks beside those.
const NEXT: f32 = 0.25;
const BESIDE: f32 = 0.5;
/// `Map.PlaceDoodad`: how many kinds of the scaffolds behind it chooses from.
const RANDOM_BEHIND: usize = 3;
/// `DoodadType.Tree`.
const TREE: u16 = 14;
/// `DoodadType.HorizontalCheckPoint`.
pub const TOWER: u16 = 33;
/// `DoodadType.TreeBushForeground`: the long grass; the pools of the City; the pile of
/// skulls of Hell.
pub const GRASS: u16 = 53;
/// `DoodadType.Fence`.
const FENCE: u16 = 22;
/// Their first variations are no pictures.
const REFUGEES: u16 = 92;
/// `DoodadType.AlienTerrainDecoration`, of which only the webs are here: every other
/// variation from the first one on.
const ALIEN_GROUND: u16 = 70;
const FIRST_WEB: i32 = 9;
const FIRST_REFUGEE: i32 = 3;
/// `DoodadType.BackgroundWindowStone`.
pub const STONE_WINDOW: u16 = 51;
/// `DoodadType.BackgroundWindowFactory`.
const FACTORY_WINDOW: u16 = 50;
/// `DoodadType.TutorialObject`: arrow signs and the crashed helicopter.
const TUTORIAL: u16 = 56;
const WRECK: i32 = 15;
/// `Map.PlaceBlock`: the depth of the back wall.
const BACK_WALL: f32 = 17.0;
/// Of the trees, and of the seagulls in them.
pub const TREE_DEPTH: f32 = 45.0;
const GULL_DEPTH: f32 = 42.5;
/// Between two decorations of the same depth.
const LIFT: f32 = 5e-5;
/// A block that falls apart whatever its health is.
const FORCED: i32 = 999;

#[derive(Component)]
pub struct Decor {
    def: &'static DecorDef,
    cell: Cell,
    sheet: &'static str,
    is_mirrored: bool,
    health: i32,
    /// The time while the blows do nothing.
    spared: f32,
    /// Nothing is left to break but the ground below.
    is_bare: bool,
    /// The blocks that it stands on.
    bases: Vec<Cell>,
    /// The scaffold on top.
    above: Option<Entity>,
    /// The block that hangs on it.
    roof: Option<(usize, usize)>,
    /// The time to its fall.
    falls: Option<f32>,
    clock: f32,
}

impl Decor {
    fn new(def: &'static DecorDef, cell: Cell) -> Self {
        Self {
            def,
            cell,
            sheet: def.sheet,
            is_mirrored: false,
            health: def.toughness.as_ref().map_or(0, |tough| tough.health),
            spared: 0.0,
            is_bare: def.toughness.is_none(),
            bases: vec![],
            above: None,
            roof: None,
            falls: None,
            clock: 0.0,
        }
    }

    #[cfg(test)]
    pub fn sheet(&self) -> &'static str {
        self.sheet
    }
}

/// Something of a level that one can stand on and that never moves.
#[derive(Component)]
pub struct Ledge(pub OneWayPlatform);

/// `DoodadPiece`.
#[derive(Component)]
pub struct FallingPiece {
    piece: &'static DecorPiece,
    at: Vec2,
    speed: f32,
    shakes: f32,
}

/// `SlideDownOnStep`: an impaled mook.
#[derive(Component)]
pub struct Impaled {
    body: &'static Body,
    /// The centre of its cell in the level, and how far it has slid from there.
    at: Vec2,
    slid: f32,
    speed: f32,
    is_stepped: bool,
    clock: f32,
}

/// `Invoke("CollapseForced")` of a block.
#[derive(Component)]
pub struct Crumbling {
    cell: Cell,
    left: f32,
}

/// Where the depth of the original is here: the units are at 0, the blocks between
/// 6.8 and 10, and the back wall at 17.
pub const fn layer(depth: f32) -> f32 {
    match depth {
        ..0.0 => Z_PLAYER + 1.0 - depth * 0.2,
        ..10.0 => Z_DOODAD + 3.0 - depth * 0.4,
        ..=BACK_WALL => Z_FOREGROUND_DOODADS + 0.5 - depth * 0.02,
        _ => Z_BACKWALL - depth * 0.02,
    }
}

pub fn center(cell: Cell) -> Vec2 {
    Vec2::new(cell.0 as f32, cell.1 as f32) * TILE
}

/// The place of a picture in a sheet and in the level.
pub fn picture(piece: &Piece, is_mirrored: bool) -> (Rect, Vec2) {
    let [left, top, w, h] = piece.rect;
    let [x, y] = piece.at;
    let side = if is_mirrored { -1.0 } else { 1.0 };
    (
        Rect::new(left, top, left + w, top + h),
        Vec2::new(x * side, y),
    )
}

/// `Doodad.AttachDownwards`: the first block down to `reach` cells below.
pub fn base(grid: &TerrainGrid, (col, row): Cell, reach: i32) -> Option<Cell> {
    let below = (1..=reach).map(|down| (col, row - down));
    below
        .into_iter()
        .find(|&(col, row)| grid.is_solid(col, row))
}
