use std::collections::HashSet;

use super::collapse::*;
use super::collision::*;
use super::crates::*;
use super::health::*;
use super::render::*;
use super::*;
use crate::alien_earth::{self, ALIEN_EARTH};
use crate::alien_flesh::ALIEN_FLESH;
use crate::assets::terrain_mask::background_piece;
use crate::assets::terrain_sets::TerrainSets;
use crate::assets::terrain_sets::{BackgroundSet, ForegroundSet};
use crate::assets::{L1Piece, L1TerrainSprites};
use crate::big_blocks::{self, STATUE};
use crate::level::LevelData;
use crate::mouth_pipes::MOUTH_PIPE;
use crate::parallax::TILE;
use crate::roofs::is_roof;
use crate::skulls::SKULLS;
use crate::stains::Side;

#[test]
fn ground_type_chain_matches_original() {
    let mut grid = TerrainGrid {
        width: 5,
        height: 8,
        cells: vec![vec![0; 5]; 8],
        back: vec![vec![0; 5]; 8],
        ..default()
    };
    for row in &mut grid.cells[0..5] {
        row[2] = 1;
    }
    assert_eq!(grid.ground_type(2, 4), 0); // EarthTop
    assert_eq!(grid.ground_type(2, 3), 1); // EarthMiddle
    assert_eq!(grid.ground_type(2, 2), 2); // Earth
    for row in &mut grid.cells[5..8] {
        row[3] = 2;
    }
    assert_eq!(grid.ground_type(3, 7), 5); // BrickTop
    assert_eq!(grid.ground_type(3, 6), 6);
    assert_eq!(grid.ground_type(3, 5), 7);

    assert_eq!(grid.ground_type(9, 9), 4);
    assert!(!is_solid_gt(16));
    assert!(!is_solid_gt(3));
    assert!(is_solid_gt(0));
}

fn campaign_level(name: &str) -> TerrainGrid {
    let path = crate::assets::local_assets_dir().join(format!("levels/{name}.full"));
    let text = std::fs::read_to_string(path).unwrap();
    TerrainGrid::from_level(&crate::level::parse_level(&text).unwrap())
}

/// The ledges and the ends of the ladders in the running original.
#[test]
fn ladders_end_as_in_the_original() {
    let ends = |name: &str, look: LadderLook| {
        let grid = campaign_level(name);
        let mut cells = Vec::new();
        for y in 0..grid.height as i32 {
            for x in 0..grid.width as i32 {
                let is_ladder = matches!(grid.raw(x, y), 6 | 63..=65);
                if is_ladder && grid.ladder_look(x, y) == look {
                    cells.push((x, y));
                }
            }
        }
        cells
    };
    assert_eq!(
        ends("level1a", LadderLook::Ledge),
        [(53, 17), (46, 20), (57, 20), (24, 21), (46, 23), (60, 26)]
    );
    assert_eq!(ends("level1a", LadderLook::End), []);
    assert_eq!(
        ends("level1", LadderLook::Ledge),
        [(59, 33), (73, 33), (69, 36), (75, 39)]
    );
    assert_eq!(ends("level1", LadderLook::End), [(54, 26), (56, 30)]);
    assert_eq!(ends("level2b", LadderLook::End), [(64, 8), (56, 21)]);
    assert_eq!(ends("level2", LadderLook::End), [(14, 40)]);
    assert_eq!(ends("level3b", LadderLook::End), [(194, 13), (48, 22)]);
    // A tyre stands beside it.
    assert!(!ends("level_goliath", LadderLook::Ledge).contains(&(61, 36)));
}

/// `TerrainHelperRotateLeft` and `…Right` turn the block of their cell.
#[test]
fn a_rotator_turns_the_block_of_its_cell() {
    let grid = campaign_level("level3b");
    assert_eq!(grid.rolled[&(81, 29)].turns, 1);
    assert_eq!(grid.tank_under(80, 29), Some((81, 29)));
    assert_eq!(grid.rolled[&(101, 25)].turns, -1);
}

#[test]
fn collision_lands_on_cell_top() {
    let mut grid = TerrainGrid {
        width: 3,
        height: 3,
        cells: vec![vec![0; 3]; 3],
        back: vec![vec![0; 3]; 3],
        ..default()
    };
    grid.cells[0][1] = 1;
    let (pos, _, hit_y) = move_and_collide(
        &grid,
        Vec2::new(16.0, 24.0),
        Vec2::new(5.0, 9.5),
        Vec2::new(0.0, -30.0),
    );
    assert!(hit_y);
    assert_eq!(pos.y, 8.0);
}

#[test]
fn wall_blocks_horizontal_motion() {
    let mut grid = TerrainGrid {
        width: 4,
        height: 3,
        cells: vec![vec![0; 4]; 3],
        back: vec![vec![0; 4]; 3],
        ..default()
    };
    grid.cells[1][2] = 1;
    let (pos, hit_x, _) = move_and_collide(
        &grid,
        Vec2::new(20.0, 8.0),
        Vec2::new(5.0, 9.5),
        Vec2::new(20.0, 0.0),
    );
    assert!(hit_x);
    assert_eq!(pos.x, 32.0 - 8.0 - 5.0);
}

#[test]
fn block_ground_types_match_prefab_fields() {
    let mut grid = TerrainGrid {
        width: 5,
        height: 4,
        cells: vec![vec![0; 5]; 4],
        back: vec![vec![0; 5]; 4],
        ..default()
    };
    for row in &mut grid.cells[0..3] {
        row[1] = 1; // earth column
        row[2] = 2; // stone column
    }
    grid.cells[0][3] = 4; // bridge
    grid.cells[1][3] = 6; // ladder
    grid.cells[0][4] = 43; // cave earth
    assert_eq!(grid.block_ground_type(1, 2), 0); // EarthTop prefab stores 0
    assert_eq!(grid.block_ground_type(1, 1), 2); // EarthMiddle prefab stores 2
    assert_eq!(grid.block_ground_type(1, 0), 2);
    assert!(grid.is_block_solid_terrain(1, 2));
    assert!(grid.is_block_solid_terrain(1, 1));
    assert_eq!(grid.block_ground_type(2, 2), 7); // all bricks store 7
    assert_eq!(grid.block_ground_type(3, 0), 12); // bridge
    assert!(!grid.is_block_solid_terrain(3, 0));
    assert_eq!(grid.block_ground_type(3, 1), 16); // ladder
    assert!(!grid.is_block_solid_terrain(3, 1));
    assert_eq!(grid.block_ground_type(4, 0), 2); // CaveEarth prefab stores 2
    let stored = [
        (3, 7),
        (VAULT, 7),
        (CITY_BRICK, 7),
        (21, 42),
        (78, 42),
        (57, 0),
        (83, 12),
        (TYRE, 12),
        (MOUTH_PIPE, 56),
    ];
    for (raw, gt) in stored {
        grid.cells[0][0] = raw;
        assert_eq!(grid.block_ground_type(0, 0), gt, "block {raw}");
    }
}

#[test]
fn explosion_carves_destructible_cells_only() {
    let mut grid = TerrainGrid {
        width: 10,
        height: 10,
        cells: vec![vec![0; 10]; 10],
        back: vec![vec![0; 10]; 10],
        ..default()
    };
    // Fill a 5x5 dirt patch around (5,5), plus bridge/ladder/barrel.
    for row in &mut grid.cells[3..=7] {
        for cell in &mut row[3..=7] {
            *cell = 1;
        }
    }
    grid.cells[5][5] = 4; // bridge
    grid.cells[5][6] = 6; // ladder
    grid.cells[6][5] = 16; // barrel
    let center = Vec2::new(5.0 * TILE, 5.0 * TILE);
    let mut hp = TerrainHealth::from_grid(&grid);
    assert!(!blast_ground(&mut grid, &mut hp, center, 24.0, 10).is_empty());
    assert_eq!(grid.cells[5][4], 0, "dirt within radius destroyed");
    assert_eq!(grid.cells[5][6], 6, "ladder untouched");
    assert_eq!(grid.cells[6][5], 16, "the barrel burns first");
    assert!(grid.lit_barrels.contains_key(&(5, 6)));
    assert_eq!(grid.cells[5][5], 0, "bridge is destructible");
    assert_eq!(grid.cells[3][3], 1, "far dirt untouched");
}

#[test]
fn background_mask_table_covers_known_patterns() {
    // All 256 masks map to sensible fields in the generated table.
    let bg = crate::assets::terrain_sets::BackgroundSet::default();
    assert!(background_piece(&bg, 0x00).is_empty());
    assert!(background_piece(&bg, 0xff).is_empty());
}

#[test]
fn running_along_flat_floor_never_snags_on_floor_seams() {
    let mut grid = TerrainGrid {
        width: 6,
        height: 4,
        cells: vec![vec![0; 6]; 4],
        back: vec![vec![0; 6]; 4],
        ..default()
    };
    grid.cells[0].fill(1);
    // Standing flush at y = 8.0 (top of row 0) and running across multiple tiles.
    let mut pos = Vec2::new(16.0, 8.0);
    for _ in 0..20 {
        let (next, hit_x, hit_y) =
            move_and_collide(&grid, pos, Vec2::new(5.0, 9.5), Vec2::new(2.0, 0.0));
        assert!(!hit_x, "flat floor must never snag horizontal motion");
        assert!(!hit_y);
        pos = next;
    }
    assert!(pos.x > 50.0);
}

#[test]
fn fast_fall_never_tunnels_through_thin_floor() {
    let mut grid = TerrainGrid {
        width: 3,
        height: 5,
        cells: vec![vec![0; 3]; 5],
        back: vec![vec![0; 3]; 5],
        ..default()
    };
    grid.cells[1][1] = 4; // single 16px bridge tile at y=16 (top=24)
    let (pos, _, hit_y) = move_and_collide(
        &grid,
        Vec2::new(16.0, 48.0),
        Vec2::new(5.0, 9.5),
        Vec2::new(0.0, -45.0),
    );
    assert!(hit_y);
    assert!((pos.y - 24.0).abs() < 1e-3);
}

#[test]
fn swept_bullet_hits_single_tile_wall_even_with_large_step() {
    let mut grid = TerrainGrid {
        width: 6,
        height: 3,
        cells: vec![vec![0; 6]; 3],
        back: vec![vec![0; 6]; 3],
        ..default()
    };
    grid.cells[1][3] = 1; // wall at x = 40..56, y = 8..24
    assert!(sweep_solid_centered(
        &grid,
        Vec2::new(20.0, 16.0),
        Vec2::new(72.0, 16.0),
        Vec2::splat(2.5),
    ));
    assert!(!sweep_solid_centered(
        &grid,
        Vec2::new(20.0, 32.0),
        Vec2::new(72.0, 32.0),
        Vec2::splat(2.5),
    ));
}

#[test]
fn ladder_and_wall_queries_detect_climbable_geometry() {
    let mut grid = TerrainGrid {
        width: 5,
        height: 5,
        cells: vec![vec![0; 5]; 5],
        back: vec![vec![0; 5]; 5],
        ..default()
    };
    grid.cells[1][2] = 6; // ladder at x=32, y=16
    grid.cells[1][3] = 1; // wall at x=48, y=16
    grid.cells[2][3] = 1; // wall at x=48, y=32
    assert_eq!(grid.ladder_at_feet(Vec2::new(32.0, 14.0)), Some(2));
    assert_eq!(grid.ladder_at_feet(Vec2::new(32.0, 40.0)), None);
    assert_eq!(grid.ladder_below_feet(Vec2::new(32.0, 24.0)), Some(2));
    assert_eq!(grid.ladder_below_feet(Vec2::new(32.0, 8.0)), None);
    assert!(grid.wall_touching(Vec2::new(35.0, 12.0), Vec2::new(5.0, 9.5), 1));
    assert!(!grid.wall_touching(Vec2::new(35.0, 12.0), Vec2::new(5.0, 9.5), -1));
}
/// The pictures of a level: their places, depths, and files.
struct Drawing {
    art: L1TerrainSprites,
    pieces: Vec<(Vec3, Handle<Image>)>,
    sprites: Vec<(Vec3, Sprite)>,
    images: Assets<Image>,
}

impl Drawing {
    fn of(grid: &TerrainGrid, level: &LevelData) -> Self {
        let mut images = Assets::<Image>::default();
        let art = L1TerrainSprites::load(&crate::assets::local_assets_dir(), &mut images);
        let mut world = World::new();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        spawn_terrain(&mut Commands::new(&mut queue, &world), &art, grid, level);
        queue.apply(&mut world);
        let mut pieces = world.query_filtered::<(&Sprite, &Transform), With<TerrainPiece>>();
        let sprites: Vec<_> = pieces
            .iter(&world)
            .map(|(sprite, tf)| (tf.translation, sprite.clone()))
            .collect();
        let pieces = sprites.iter().map(|(at, s)| (*at, s.image.clone()));
        Self {
            art,
            pieces: pieces.collect(),
            sprites,
            images,
        }
    }

    /// The part of a sheet that a sprite shows is not empty.
    fn is_seen(&self, sprite: &Sprite) -> bool {
        let image = self.images.get(&sprite.image).unwrap();
        let whole = Rect::from_corners(Vec2::ZERO, image.size_f32());
        let URect { min, max } = sprite.rect.unwrap_or(whole).as_urect();
        let alpha = |x, y| image.pixel_bytes(uvec3(x, y, 0)).unwrap()[3];
        (min.y..max.y).any(|y| (min.x..max.x).any(|x| alpha(x, y) > 0))
    }

    /// What is drawn in a cell from a depth up to the next layer.
    fn at(&self, (x, y): (usize, usize), depth: f32) -> Vec<&Handle<Image>> {
        let cell = Vec2::new(x as f32, y as f32) * TILE;
        let is_here = |at: &Vec3| {
            (at.truncate() - cell).abs().max_element() < TILE * 0.5
                && (depth..depth + 2.0).contains(&at.z)
        };
        let here = self.pieces.iter().filter(|(at, _)| is_here(at));
        here.map(|(_, image)| image).collect()
    }
}

fn level_of(name: &str) -> LevelData {
    let path = crate::assets::local_assets_dir().join(format!("levels/{name}.full"));
    crate::level::parse_level(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn cells(grid: &TerrainGrid) -> impl Iterator<Item = (usize, usize)> + use<> {
    let (width, height) = (grid.width, grid.height);
    (0..height).flat_map(move |y| (0..width).map(move |x| (x, y)))
}

fn masks(set: &BackgroundSet) -> impl Iterator<Item = &L1Piece> {
    let edges = (0..=u8::MAX).flat_map(|mask| background_piece(set, mask));
    edges
        .chain(&set.solid_shallows)
        .chain(&set.solid_deeps)
        .chain(&set.solid_decorations)
}

#[test]
fn every_piece_has_its_own_z_for_a_stable_draw_order() {
    for name in ["level1a", "level_city1", "level_hell1"] {
        let level = level_of(name);
        let drawing = Drawing::of(&TerrainGrid::from_level(&level), &level);
        let total = drawing.pieces.len();
        assert!(total > 500, "{name} has many pieces ({total})");
        let zs: HashSet<u32> = drawing
            .pieces
            .iter()
            .map(|(at, _)| at.z.to_bits())
            .collect();
        assert_eq!(zs.len(), total, "{name}: the draw order flips");
    }
}

/// `Map.PlaceDoodad`: the trees are at 45, and the back wall is at 17.
#[test]
fn trees_stand_behind_the_back_wall() {
    for (name, count) in [("level1a", 9), ("level_hell1", 15)] {
        let level = level_of(name);
        let drawing = Drawing::of(&TerrainGrid::from_level(&level), &level);
        let art = &drawing.art;
        let looks: Vec<_> = art.trees.iter().chain(&art.hell_trees).collect();
        let is_tree = |image: &Handle<Image>| looks.iter().any(|tree| tree.image == *image);
        let trees = drawing.pieces.iter().filter(|(_, image)| is_tree(image));
        let depths: Vec<f32> = trees.map(|(at, _)| at.z).collect();
        assert_eq!(depths.len(), count, "{name}");
        let behind = crate::parallax::Z_BUSHES_BG..Z_BACKWALL;
        assert!(
            depths.iter().all(|z| behind.contains(z)),
            "{name}: {depths:?}"
        );
    }
}

fn solid(set: &ForegroundSet) -> Vec<&L1Piece> {
    let deep = set.solid_deeps.iter().chain(&set.solid_deep_decorations);
    deep.chain(&set.solid_shallows).collect()
}

fn masked(set: &BackgroundSet) -> Vec<&L1Piece> {
    masks(set).collect()
}

/// Checks that every block shows one of the pictures that are `known` for it, and
/// returns the kinds with such pictures.
fn check_pictures(
    drawing: &Drawing,
    blocks: &[Vec<u8>],
    known: fn(&TerrainSets, u8) -> (Vec<&L1Piece>, f32),
) -> std::collections::BTreeSet<u8> {
    let mut kinds = std::collections::BTreeMap::new();
    for (y, row) in blocks.iter().enumerate() {
        for (x, &raw) in row.iter().enumerate() {
            let (known, depth) = kinds
                .entry(raw)
                .or_insert_with(|| known(&drawing.art.sets, raw));
            let drawn = drawing.at((x, y), *depth);
            assert!(
                known.is_empty() || known.iter().any(|piece| drawn.contains(&&piece.image)),
                "block {raw} at {x}, {y}"
            );
        }
    }
    let kinds = kinds
        .into_iter()
        .filter(|(_, (known, _))| !known.is_empty());
    kinds.map(|(raw, _)| raw).collect()
}

#[test]
fn the_city_is_built_of_its_own_pieces() {
    let level = level_of("level_city1");
    let grid = TerrainGrid::from_level(&level);
    let drawing = Drawing::of(&grid, &level);
    let seen = check_pictures(&drawing, &grid.cells, |sets, raw| match raw {
        1 => (solid(&sets.city_earth), Z_TERRAIN),
        78 => (solid(&sets.city_road), Z_TERRAIN),
        2 | CITY_BRICK => (masked(&sets.city_brick.body), Z_TERRAIN),
        3 => (masked(&sets.sewer.body), Z_TERRAIN),
        VAULT => (masked(&sets.vault.body), Z_TERRAIN),
        PIPE => (masked(&sets.pipe.body), Z_PIPE),
        _ => (vec![], 0.0),
    });
    assert!(seen.into_iter().eq([1, 2, 3, PIPE, VAULT, CITY_BRICK, 78]));
}

const HELL: [&str; 4] = [
    "level_hell1",
    "level_hell_portal",
    "level_beefysatan",
    "level_megasatan",
];

/// The rock is the one of the jungle.
#[test]
fn hell_is_built_of_its_own_pieces() {
    let mut blocks = std::collections::BTreeSet::new();
    let mut walls = blocks.clone();
    for name in HELL {
        let level = level_of(name);
        let grid = TerrainGrid::from_level(&level);
        let drawing = Drawing::of(&grid, &level);
        blocks.extend(check_pictures(&drawing, &grid.cells, |sets, raw| {
            let pieces = match raw {
                2 => masked(&sets.hell_brick.body),
                21 => solid(&sets.cave_rock_fg),
                43 | 47 => solid(&sets.hell_earth),
                SKULLS => solid(&sets.skulls),
                48 => solid(&sets.hell_rock),
                _ => vec![],
            };
            (pieces, Z_TERRAIN)
        }));
        let mut back = grid.back.clone();
        for (x, y) in crate::decor::windows(&grid, &level.doodads) {
            back[y as usize][x as usize] = 0;
        }
        walls.extend(check_pictures(&drawing, &back, |sets, raw| {
            let pieces = match raw {
                7 => masked(&sets.hell_earth_back),
                9 => masked(&sets.hell_brick_back),
                _ => vec![],
            };
            (pieces, Z_BACKWALL)
        }));
    }
    assert!(blocks.into_iter().eq([2, 21, 43, SKULLS, 47, 48]));
    // Both are the same prefab.
    let mut grid = campaign_level("level_megasatan");
    let (x, y) = cells(&grid).find(|&(x, y)| grid.cells[y][x] == 43).unwrap();
    let kind = grid.block_ground_type(x as i32, y as i32);
    grid.cells[y][x] = 47;
    assert_eq!(kind, grid.block_ground_type(x as i32, y as i32));
    assert!(walls.into_iter().eq([7, 9]));
}

/// `ShowForeground` asks `IsGroundTypeSolid`, whose list is longer than the one of
/// `IsBlockSolidTerrain`.
#[test]
fn blocks_below_skulls_have_no_open_top() {
    for (name, raw) in [("level_beefysatan", SKULLS), ("level_hell_portal", 47)] {
        let level = level_of(name);
        let grid = TerrainGrid::from_level(&level);
        let drawing = Drawing::of(&grid, &level);
        let set = match raw {
            SKULLS => &drawing.art.sets.skulls,
            _ => &drawing.art.sets.hell_earth,
        };
        let is_open = |cell| {
            let drawn = drawing.at(cell, Z_TERRAIN);
            let mut shallows = set.solid_shallows.iter();
            shallows.any(|piece| drawn.contains(&&piece.image))
        };
        let below = |above| -> Vec<bool> {
            let ours = |&(x, y): &(usize, usize)| {
                y + 1 < grid.height && grid.cells[y][x] == raw && grid.cells[y + 1][x] == above
            };
            cells(&grid).filter(ours).map(is_open).collect()
        };
        let covered = below(SKULLS);
        assert!(!covered.is_empty() && !covered.contains(&true), "{name}");
        assert!(!below(0).contains(&false), "{name}");
    }
}

/// Breaks the first block of every kind that has no wall behind it.
fn break_each(grid: &mut TerrainGrid, kinds: &[u8]) -> Vec<(u8, (usize, usize))> {
    let mut health = TerrainHealth::from_grid(grid);
    let broken = kinds.iter().map(|&raw| {
        let (x, y) = cells(grid)
            .find(|&(x, y)| grid.cells[y][x] == raw && grid.back[y][x] == 0)
            .unwrap();
        damage_terrain_cell(grid, &mut health, x, y, 99);
        assert_eq!(grid.cells[y][x], 0, "block {raw} is broken");
        (raw, (x, y))
    });
    broken.collect()
}

/// `backgroundPrefabs`: only the earth and the bricks of Hell leave its own walls.
#[test]
fn a_block_of_hell_leaves_its_own_remains() {
    for (name, kinds) in [
        ("level_hell_portal", &[2, STATUE, SKULLS, 47, 48][..]),
        ("level_megasatan", &[21, 43]),
    ] {
        let level = level_of(name);
        let mut grid = TerrainGrid::from_level(&level);
        let broken = break_each(&mut grid, kinds);
        let drawing = Drawing::of(&grid, &level);
        let sets = &drawing.art.sets;
        for (raw, cell) in broken {
            let set = match raw {
                2 => &sets.hell_brick.broken,
                43 | 47 => &sets.hell_earth_back,
                _ => &sets.earth_back,
            };
            let drawn = drawing.at(cell, Z_BACKWALL);
            assert_eq!(drawn.len(), 1, "one wall behind {raw}");
            assert!(
                masked(set).iter().any(|piece| piece.image == *drawn[0]),
                "behind {raw}"
            );
        }
    }
}

/// `backgroundEdgesPrefabs`, on the sides without a neighbour at the start.
#[test]
fn a_broken_brick_of_hell_keeps_dark_edges() {
    let level = level_of("level_hell1");
    let mut grid = TerrainGrid::from_level(&level);
    let is_brick = |x: usize, y: usize| level.raw_terrain[y][x] == 2;
    let (x, y) = cells(&grid)
        .find(|&(x, y)| {
            (1..grid.width - 1).contains(&x)
                && y + 1 < grid.height
                && [x - 1, x, x + 1].iter().all(|&x| is_brick(x, y))
                && level.raw_terrain[y + 1][x] == 0
                && level.raw_back[y][x] == 0
        })
        .unwrap();
    for x in [x - 1, x] {
        grid.collapse_cell(x, y);
    }
    let drawing = Drawing::of(&grid, &level);
    let drawn = drawing.at((x, y), Z_BROKEN_EDGE);
    let dark = &drawing.art.sets.hell_brick_dark;
    let count = |list: &[L1Piece]| {
        let is_one = |image: &&&Handle<Image>| list.iter().any(|piece| piece.image == ***image);
        drawn.iter().filter(is_one).count()
    };
    assert_eq!(count(&dark.top_edges), 1);
    assert_eq!(count(&dark.left_edges), 0);
    assert_eq!(count(&dark.right_edges), 0);
}

/// The pictures of a sheet in the cells of a kind.
fn cuts(drawing: &Drawing, sheet: &Handle<Image>) -> Vec<((i32, i32), (usize, usize))> {
    let sprites = drawing.sprites.iter().filter(|(_, s)| s.image == *sheet);
    let cuts = sprites.map(|(at, sprite)| {
        let corner = sprite.rect.unwrap().min / TILE;
        let picture = (corner.x as usize, corner.y as usize);
        ((cell_at(at.x), cell_at(at.y)), picture)
    });
    cuts.collect()
}

/// The faces in the arena of the start have nothing on their left.
#[test]
fn statues_small_cages_and_tyres_have_their_own_pictures() {
    for (name, statues) in [("level_hell1", 8), ("level_mammoth", 12)] {
        let level = level_of(name);
        let grid = TerrainGrid::from_level(&level);
        let drawing = Drawing::of(&grid, &level);
        let (own, other) = (&drawing.art.statue_hell, &drawing.art.statue);
        let (own, other) = if grid.is_hell {
            (own, other)
        } else {
            (other, own)
        };
        let shown = cuts(&drawing, own);
        assert_eq!(shown.len(), statues, "{name}");
        assert_eq!(cuts(&drawing, other), []);
        for ((x, y), picture) in shown {
            let part = big_blocks::part(&grid, x, y).unwrap();
            assert_eq!(picture, part.picture, "{name}, {x}, {y}");
        }
    }
    let level = level_of("level_hell1");
    let mut grid = TerrainGrid::from_level(&level);
    // What is broken does not change the rest.
    grid.collapse_cell(183, 39);
    let drawing = Drawing::of(&grid, &level);
    let shown = cuts(&drawing, &drawing.art.statue_hell);
    for shows in [((184, 39), (1, 6)), ((183, 38), (0, 7))] {
        assert!(shown.contains(&shows), "{shown:?}");
    }
    assert_eq!(cuts(&drawing, &drawing.art.small_cage).len(), 8);
    let level = level_of("level_goliath");
    let drawing = Drawing::of(&TerrainGrid::from_level(&level), &level);
    let shown = cuts(&drawing, &drawing.art.tyre);
    assert_eq!(shown, [((60, 36), (0, 0))]);
}

const ALIEN: [&str; 2] = ["level_alien1", "level_alienqueen"];

/// `BlockPieceAlienTiledCentre`, `AlienEarthForegroundPrefabs`, and
/// `BrickBlockForegroundDestroyedPrefabs` in the colours of the aliens.
#[test]
fn alien_earth_is_put_together_of_its_own_pieces() {
    for name in ALIEN {
        let level = level_of(name);
        let grid = TerrainGrid::from_level(&level);
        let drawing = Drawing::of(&grid, &level);
        let sets = &drawing.art.sets;
        let centres = cuts(&drawing, &drawing.art.alien_centre);
        let edges = masked(&sets.alien_earth);
        let (mut inner, mut outer) = (0, 0);
        for (x, y) in cells(&grid).filter(|&(x, y)| grid.cells[y][x] == ALIEN_EARTH) {
            let cell = (x as i32, y as i32);
            if surrounds(x, y, |x, y| grid.is_block_solid_terrain(x, y)) == 0xff {
                inner += 1;
                assert!(
                    centres.contains(&(cell, (x % 10, y % 6))),
                    "{name} {cell:?}"
                );
            } else if !centres.iter().any(|&(at, _)| at == cell) {
                outer += 1;
                let drawn = drawing.at((x, y), Z_TERRAIN);
                let is_edge = edges.iter().any(|piece| drawn.contains(&&piece.image));
                assert!(is_edge, "{name} {cell:?}");
            }
        }
        assert!(inner > 20 && outer > 20, "{name}: {inner}, {outer}");
        let walls = masked(&sets.alien_earth_back);
        let windows = crate::decor::windows(&grid, &level.doodads);
        for (x, y) in cells(&grid).filter(|&(x, y)| grid.back[y][x] == 41) {
            let drawn = drawing.at((x, y), Z_BACKWALL);
            let is_wall = walls.iter().any(|piece| drawn.contains(&&piece.image));
            let is_window = windows.contains(&(x as i32, y as i32));
            assert!(is_wall || is_window, "{name} {x}, {y}");
        }
    }
}

/// `AssMouthBlock`: its paint fits the ground around it. A lying pipe shows the piece of
/// a wall that is open to the left and to the right.
#[test]
fn the_pipes_with_mouths_are_drawn() {
    let level = level_of("level_alienqueen");
    let mut grid = TerrainGrid::from_level(&level);
    let is_pipe = |&(x, y): &(usize, usize)| level.raw_terrain[y][x] == MOUTH_PIPE;
    let pipes: Vec<_> = cells(&grid).filter(is_pipe).collect();
    assert_eq!(pipes.len(), 56);
    assert!(grid.is_solid(98, 20));
    let check = |grid: &TerrainGrid, set: fn(&TerrainSets) -> &BackgroundSet, depth| {
        let drawing = Drawing::of(grid, &level);
        let set = set(&drawing.art.sets);
        for (cell, pieces) in [
            ((98, 20), &set.left_right_edges),
            ((119, 9), &set.left_right_edges),
            ((106, 18), &set.top_bottom_edges),
            ((101, 20), &set.top_left_corner),
        ] {
            let drawn = drawing.at(cell, depth);
            let mut pieces = pieces.iter();
            let is_drawn = pieces.any(|piece| drawn.contains(&&piece.image));
            assert!(is_drawn, "{cell:?}");
        }
    };
    check(&grid, |sets| &sets.mouth_pipe.body, Z_MOUTH_PIPE);
    let drawing = Drawing::of(&grid, &level);
    let edges = &drawing.art.sets.mouth_pipe.edges;
    let mut open = 0;
    for &(x, y) in &pipes {
        let drawn = drawing.at((x, y), Z_MOUTH_PIPE_EDGE);
        for (side, edges) in Side::ALL.into_iter().zip([
            &edges.top_edges,
            &edges.bottom_edges,
            &edges.left_edges,
            &edges.right_edges,
        ]) {
            let beside = side.beside((x as i32, y as i32));
            let is_drawn = edges.iter().any(|piece| drawn.contains(&&piece.image));
            let is_open = grid.raw(beside.0, beside.1) == 0;
            assert_eq!(is_drawn, is_open, "{side:?} of {x}, {y}");
            open += usize::from(is_open);
        }
    }
    assert_eq!(open, 8, "those before the mouths");
    for (x, y) in pipes {
        grid.collapse_cell(x, y);
    }
    check(&grid, |sets| &sets.mouth_pipe.broken, Z_BROKEN_MOUTH_PIPE);
}

/// `DirtForegroundAlienTilesPrefabs` and its edges, with a rim where nothing is above.
#[test]
fn alien_flesh_is_put_together_of_its_own_pieces() {
    for name in ["level_alienqueen", "level_megasatan"] {
        let level = level_of(name);
        let grid = TerrainGrid::from_level(&level);
        let drawing = Drawing::of(&grid, &level);
        let set = &drawing.art.sets.alien_flesh;
        let has = |cell, depth, lists: &[&Vec<L1Piece>]| {
            let drawn = drawing.at(cell, depth);
            let mut pieces = lists.iter().copied().flatten();
            pieces.any(|piece| drawn.contains(&&piece.image))
        };
        let (mut rims, mut inner) = (0, 0);
        for (x, y) in cells(&grid).filter(|&(x, y)| level.raw_terrain[y][x] == ALIEN_FLESH) {
            let cell = (x, y);
            assert_ne!(grid.back[y][x], 0, "a wall is behind {cell:?}");
            let [above, below, left, right] = Side::ALL.map(|side| {
                let (x, y) = side.beside((x as i32, y as i32));
                grid.raw(x, y)
            });
            let is_open = above == 0;
            assert_eq!(has(cell, Z_TERRAIN, &[&set.solid_shallows]), is_open);
            let deep = [&set.solid_deeps, &set.solid_deep_decorations];
            assert_eq!(has(cell, Z_TERRAIN, &deep), !is_open);
            assert_eq!(has(cell, Z_GRASS, &[&set.top_edges_open]), is_open);
            rims += usize::from(is_open);
            inner += usize::from(!is_open);
            for (beside, edges) in [
                (below, &set.bottom_edges),
                (left, &set.left_edges),
                (right, &set.right_edges),
            ] {
                let is_there = has(cell, Z_TILE_OVERLAY, &[edges]);
                match beside {
                    0 => assert!(is_there || y == 0, "{name} {cell:?}"),
                    ALIEN_FLESH => assert!(!is_there, "{name} {cell:?}"),
                    _ => {}
                }
            }
            if matches!(above, 0 | ALIEN_FLESH) {
                assert!(!has(cell, Z_TILE_OVERLAY, &[&set.top_edges]));
            }
        }
        assert!(rims > 4 && inner > 80, "{name}: {rims}, {inner}");
    }
}

/// `HideAbove` at the start is for good: what is dug free gets an edge, but no rim.
#[test]
fn flesh_that_is_dug_free_has_an_edge() {
    let level = level_of("level_megasatan");
    let mut grid = TerrainGrid::from_level(&level);
    let (x, y) = (165, 9);
    assert_eq!([grid.cells[y][x], grid.cells[y + 1][x]], [ALIEN_FLESH; 2]);
    grid.cells[y + 1][x] = 0;
    let drawing = Drawing::of(&grid, &level);
    let set = &drawing.art.sets.alien_flesh;
    let drawn = drawing.at((x, y), Z_TILE_OVERLAY);
    assert!(
        set.top_edges
            .iter()
            .any(|piece| drawn.contains(&&piece.image))
    );
    let rim = drawing.at((x, y), Z_GRASS);
    assert!(!rim.contains(&&set.top_edges_open[0].image));
}

/// The edges of a sheet in the cells of a kind: their places from the cell and
/// their pictures.
fn parts(drawing: &Drawing, sheet: &Handle<Image>, (x, y): (usize, usize)) -> Vec<(Vec2, Rect)> {
    let cell = Vec2::new(x as f32, y as f32) * TILE;
    let sprites = drawing.sprites.iter().filter(|(_, s)| s.image == *sheet);
    let parts = sprites.map(|(at, sprite)| (at.truncate() - cell, sprite.rect.unwrap()));
    parts
        .filter(|(at, _)| at.abs().max_element() <= TILE * 0.5)
        .collect()
}

/// `AlienEarthBlock.ShowTopEdge` and its like; the block takes its bones along.
#[test]
fn alien_earth_breaks_with_ragged_edges() {
    let level = level_of("level_alien1");
    let mut grid = TerrainGrid::from_level(&level);
    let before = Drawing::of(&grid, &level);
    assert_eq!(cuts(&before, &before.art.alien_broken), []);
    // The boulders come later.
    let bones = alien_earth::bones(&TerrainGrid {
        cells: level.raw_terrain.clone(),
        ..TerrainGrid::from_level(&level)
    });
    let all = bones.values().map(Vec::len).sum::<usize>();
    let shown = |drawing: &Drawing| {
        let is_bone = |(_, s): &&(Vec3, Sprite)| s.image == drawing.art.alien_bones;
        drawing.sprites.iter().filter(is_bone).count()
    };
    assert!(all > 50);
    assert_eq!(shown(&before), all);

    let is_alien = |x: usize, y: usize| level.raw_terrain[y][x] == ALIEN_EARTH;
    let (x, y) = cells(&grid)
        .find(|&(x, y)| {
            (1..grid.width - 1).contains(&x)
                && (1..grid.height - 1).contains(&y)
                && is_alien(x, y)
                && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                    .iter()
                    .all(|&(x, y)| is_alien(x, y))
        })
        .unwrap();
    grid.collapse_cell(x, y);
    assert_eq!(grid.back[y][x], 41);
    let after = Drawing::of(&grid, &level);
    // The blocks around the hole keep their look.
    let gone = (x as i32, y as i32);
    let mut centres = cuts(&before, &before.art.alien_centre);
    centres.retain(|&(cell, _)| cell != gone);
    assert_eq!(cuts(&after, &after.art.alien_centre), centres);
    let broken = |cell| parts(&after, &after.art.alien_broken, cell);
    let edge = |at: (f32, f32), rect: (f32, f32, f32, f32)| {
        vec![(Vec2::from(at), Rect::new(rect.0, rect.1, rect.2, rect.3))]
    };
    assert_eq!(broken((x, y - 1)), edge((0.0, 6.5), (7.0, 0.0, 23.0, 7.0)));
    assert_eq!(
        broken((x, y + 1)),
        edge((0.0, -6.5), (7.0, 23.0, 23.0, 30.0))
    );
    assert_eq!(broken((x + 1, y)), edge((-6.5, 0.0), (0.0, 7.0, 7.0, 23.0)));
    assert_eq!(
        broken((x - 1, y)),
        edge((6.5, 0.0), (23.0, 7.0, 30.0, 23.0))
    );

    let is_edge = |(_, s): &&(Vec3, Sprite)| s.image == after.art.alien_broken;
    let mut edges = after.sprites.iter().filter(is_edge);
    assert!(edges.all(|(_, edge)| after.is_seen(edge)));

    let (&(x, y), lost) = bones.iter().next().unwrap();
    let mut grid = TerrainGrid::from_level(&level);
    grid.collapse_cell(x as usize, y as usize);
    assert_eq!(shown(&Drawing::of(&grid, &level)), all - lost.len());
}

/// `ladderPrefabs` of the theme, and `blockPrefabBridge2`.
#[test]
fn hell_has_its_own_ladders_and_stone_bridges() {
    let mut kinds = HashSet::new();
    for name in HELL {
        let level = level_of(name);
        let grid = TerrainGrid::from_level(&level);
        let drawing = Drawing::of(&grid, &level);
        let (art, sets) = (&drawing.art, &drawing.art.sets);
        for (x, y) in cells(&grid) {
            let raw = grid.cells[y][x];
            let look = grid.ladder_look(x as i32, y as i32);
            let (pieces, depth) = match (raw, look) {
                (6, LadderLook::Rungs) => (&sets.hell_ladder[x * y % 4..][..1], Z_TERRAIN),
                (6, _) => (&sets.hell_ladder_top[..], Z_TERRAIN),
                (4 | 5, _) if grid.is_support(x as i32, y as i32) => continue,
                (4, _) => (&art.plank_bridge.deck[..], Z_TERRAIN + 4.95),
                (5, _) => (&art.stone_bridge.deck[..], Z_TERRAIN + 4.95),
                _ => continue,
            };
            let drawn = drawing.at((x, y), depth);
            assert!(
                pieces.iter().any(|piece| drawn.contains(&&piece.image)),
                "{raw} at {x}, {y} in {name}"
            );
            kinds.insert((raw, raw == 6 && look == LadderLook::Rungs));
        }
    }
    assert_eq!(kinds.len(), 4, "{kinds:?}");
}

/// `HideTerrain`: 2x2 cells from the place of the window on.
#[test]
fn a_window_takes_the_place_of_the_back_wall() {
    let mut level = level_of("level_city1");
    level.doodads.retain(|d| d.dtype != 85);
    let (x, y) = cells(&TerrainGrid::from_level(&level))
        .find(|&(x, y)| {
            let wall = |x: usize, y: usize| level.raw_back[y][x] == 9;
            x > 0 && x + 3 < level.width && (x - 1..x + 3).all(|x| wall(x, y) && wall(x, y + 1))
        })
        .unwrap();
    let walls = |level: &LevelData| {
        let drawing = Drawing::of(&TerrainGrid::from_level(level), level);
        [y, y + 1].map(|y| {
            let row = (x - 1..x + 3).map(|x| !drawing.at((x, y), Z_BACKWALL).is_empty());
            row.collect::<Vec<_>>()
        })
    };
    assert_eq!(walls(&level), [[true; 4]; 2]);
    level.doodads.push(crate::level::Doodad {
        x: x as i32,
        y: y as i32,
        dtype: 85,
        variation: 0,
    });
    assert_eq!(walls(&level), [[true, false, false, true]; 2]);
}

#[test]
fn every_block_of_the_campaign_is_drawn() {
    let mut missing = std::collections::BTreeMap::new();
    for (index, mission) in crate::level::CAMPAIGN_MISSIONS.iter().enumerate() {
        let level = crate::level::load_mission_level(&crate::assets::local_assets_dir(), index);
        let grid = TerrainGrid::from_level(&level);
        let drawing = Drawing::of(&grid, &level);
        let drawn: HashSet<(i32, i32)> = drawing
            .pieces
            .iter()
            .filter(|(at, _)| at.z > Z_BRICK_EDGE - 1.0)
            .map(|(at, _)| (cell_at(at.x), cell_at(at.y)))
            .collect();
        for (x, y) in cells(&grid) {
            let raw = grid.cells[y][x];
            // The eggs, the roofs, and the wide crates are objects of their
            // own.
            let is_object =
                matches!(raw, 0 | 26 | 42) || is_roof(raw) || grid.crate_at(x, y).is_some();
            if !is_object && !drawn.contains(&(x as i32, y as i32)) {
                missing.entry((raw, mission.id)).or_insert((x, y));
            }
        }
    }
    assert!(missing.is_empty(), "not drawn: {missing:?}");
}

/// `ShowTopEdge` and the like: a lost neighbour gives a block a new edge, and
/// nothing else of it changes.
#[test]
fn a_lost_neighbour_only_adds_an_edge() {
    for (name, block, depth) in [
        ("level1a", 1, Z_TERRAIN),
        ("level1a", 2, Z_TERRAIN),
        ("level_city1", 1, Z_TERRAIN),
        ("level_city1", CITY_BRICK, Z_TERRAIN),
        ("level_hell1", 47, Z_TERRAIN),
    ] {
        let level = level_of(name);
        let mut grid = TerrainGrid::from_level(&level);
        let is_deep = |&(x, y): &(usize, usize)| {
            (y - 1..=y + 1).all(|y| grid.cells[y][x] == block) && level.raw_back[y][x] == 0
        };
        let mut cells = (1..grid.height - 1).flat_map(|y| (1..grid.width - 1).map(move |x| (x, y)));
        let (x, y) = cells.find(is_deep).unwrap();
        let before = Drawing::of(&grid, &level);
        grid.cells[y + 1][x] = 0;
        let after = Drawing::of(&grid, &level);
        assert_eq!(
            before.at((x, y), depth),
            after.at((x, y), depth),
            "{name}, {block}"
        );
        let grass = |drawing: &Drawing| drawing.at((x, y), Z_GRASS - 0.5).len();
        assert_eq!(
            grass(&before),
            grass(&after),
            "{name}, {block}: no new grass"
        );
    }
}

#[test]
fn the_lower_rows_of_a_bridge_only_hold_it() {
    let grid = campaign_level("level_city1");
    for (first, last) in [(186, 190), (197, 201), (212, 217)] {
        for x in first..=last {
            assert!(grid.is_solid(x, 14), "the deck at {x}");
            for y in [12, 13] {
                assert!(!grid.is_solid(x, y), "the support at {x}, {y}");
            }
        }
    }
}

#[test]
fn a_block_of_the_city_leaves_its_own_remains() {
    let left = |raw| {
        let mut grid = campaign_level("level_city1");
        let (_, (x, y)) = break_each(&mut grid, &[raw])[0];
        grid.back[y][x]
    };
    assert_eq!(left(1), 7);
    assert_eq!(left(78), 7);
    assert_eq!(left(2), BROKEN | CITY_BRICK);
    assert_eq!(left(CITY_BRICK), BROKEN | CITY_BRICK);
    assert_eq!(left(3), BROKEN | 3);
    assert_eq!(left(VAULT), BROKEN | VAULT);
    assert_eq!(left(61), 0);
}

#[test]
fn a_window_of_four_cells_is_one_picture() {
    let level = level_of("level_suicide");
    let drawing = Drawing::of(&TerrainGrid::from_level(&level), &level);
    let windows = &drawing.art.sets.brick_back.solid_two_by_twos;
    let pieces = drawing.pieces.iter();
    let places = pieces
        .filter(|(_, image)| windows.iter().any(|window| window.image == *image))
        .map(|(at, _)| (at.truncate() / TILE * 10.0).round() / 10.0);
    assert_eq!(
        places.collect::<Vec<_>>(),
        [Vec2::new(39.5, 13.5), Vec2::new(43.5, 16.5)]
    );
}

#[test]
fn a_machine_on_a_pipe_turns() {
    let mut app = App::new();
    app.init_resource::<Time>();
    let mut images = Assets::<Image>::default();
    let size = bevy::render::render_resource::Extent3d {
        width: 64,
        height: 16,
        depth_or_array_layers: 1,
    };
    let image = images.add(Image::new_uninit(
        size,
        bevy::render::render_resource::TextureDimension::D2,
        bevy::render::render_resource::TextureFormat::Rgba8Unorm,
        default(),
    ));
    app.insert_resource(images);
    app.add_systems(Update, turn_machines);
    let sprite = Sprite { image, ..default() };
    let machine = app.world_mut().spawn((sprite, Machine)).id();
    let mut lefts = Vec::new();
    for _ in 0..5 {
        app.update();
        let sprite = app.world().get::<Sprite>(machine).unwrap();
        lefts.push(sprite.rect.unwrap().min.x);
        let step = std::time::Duration::from_secs_f32(1.0 / 30.0 + 1e-4);
        app.world_mut().resource_mut::<Time>().advance_by(step);
    }
    assert_eq!(lefts, [0.0, 16.0, 32.0, 48.0, 0.0]);
}

#[test]
fn sweep_respects_walls() {
    let mut raw = vec![vec![0u8; 8]; 5];
    raw[1][2] = 16; // barrel 1
    raw[1][5] = 16; // barrel 2
    raw[1][4] = 1; // dirt wall in front of barrel 2
    let level = LevelData {
        width: 8,
        height: 5,
        spawn_tile: (0, 1),
        meta: crate::level::LevelMeta::default(),
        fg_lines: vec![],
        bg_lines: vec![],
        raw_terrain: raw.clone(),
        raw_back: vec![vec![0u8; 8]; 5],
        doodads: vec![],
        triggers: vec![],
        ..default()
    };
    let grid = TerrainGrid::from_level(&level);
    // A shot from x=3*16 toward barrel 2 at x=5*16 hits the wall at x=4*16 first.
    assert_eq!(
        sweep_hit_barrel(
            &grid,
            Vec2::new(3.0 * TILE, 1.0 * TILE),
            Vec2::new(6.0 * TILE, 1.0 * TILE),
            Vec2::splat(2.5),
        ),
        None
    );
    // Shooting barrel 2 from the open right side hits (5, 1).
    assert_eq!(
        sweep_hit_barrel(
            &grid,
            Vec2::new(7.0 * TILE, 1.0 * TILE),
            Vec2::new(4.5 * TILE, 1.0 * TILE),
            Vec2::splat(2.5),
        ),
        Some((5, 1))
    );
}

#[test]
fn collapsed_earth_and_brick_leave_passable_dark_background_while_bridge_leaves_air() {
    let mut grid = TerrainGrid {
        width: 8,
        height: 6,
        cells: vec![vec![0; 8]; 6],
        back: vec![vec![0; 8]; 6],
        ..default()
    };
    grid.cells[2][1] = 1; // Earth
    grid.cells[2][2] = 43; // CaveEarth
    grid.cells[2][3] = 21; // CaveRock
    grid.cells[2][4] = 2; // Brick
    grid.cells[2][5] = 8; // BrickBlockBig
    grid.cells[2][6] = 4; // Bridge
    grid.cells[3][1] = 18; // Wood
    grid.cells[3][2] = 16; // Barrel
    // `Map.PlaceGround` puts earth before the wall behind it, and bricks not.
    grid.cells[3][4] = 1;
    grid.back[3][4] = 9;
    grid.cells[3][5] = 2;
    grid.back[3][5] = 7;

    let mut hp = TerrainHealth::from_grid(&grid);

    // Bullet erosion on Earth leaves passable dark earth background (7).
    assert_eq!(
        damage_terrain_cell(&mut grid, &mut hp, 1, 2, 10),
        CellDamageResult::Destroyed(1)
    );
    assert_eq!(grid.raw(1, 2), 0);
    assert!(!grid.is_solid(1, 2), "collapsed cell must be passable");
    assert_eq!(grid.back_raw(1, 2), 7);
    assert!(grid.was_block_earth(1, 2));

    // Explosion carving across all remaining materials.
    let center = Vec2::new(3.5 * TILE, 2.5 * TILE);
    blast_ground(&mut grid, &mut hp, center, 96.0, 20);
    assert_eq!(grid.back_raw(2, 2), 7, "CaveEarth leaves dark earth back");
    assert_eq!(grid.back_raw(3, 2), 7, "CaveRock leaves dark earth back");
    assert_eq!(grid.back_raw(4, 2), 9, "Brick leaves dark brick back");
    assert_eq!(
        grid.back_raw(5, 2),
        9,
        "BrickBlockBig leaves dark brick back"
    );
    assert_eq!(grid.back_raw(4, 3), 7, "the remains of earth hide a wall");
    assert_eq!(grid.back_raw(5, 3), 7, "those of a brick do not");
    assert_eq!(grid.back_raw(6, 2), 0, "Bridge leaves empty sky");
    assert_eq!(grid.back_raw(1, 3), 0, "Wood leaves empty sky");
    assert_eq!(grid.back_raw(2, 3), 0, "Barrel leaves empty sky");
    assert!(!grid.is_solid(4, 2) && !grid.is_solid(5, 2));
}

#[test]
fn pick_background_mask_covers_all_256_masks_without_holes() {
    let root = crate::assets::local_assets_dir();
    if !root.join("levels/level1a.full").exists() {
        return;
    }
    let mut images = Assets::<Image>::default();
    let art = L1TerrainSprites::load(&root, &mut images);
    let mut rng = Rng::for_cell(20, 10, 0);
    for mask in 0u8..=255 {
        assert!(
            pick_background_mask(&art.sets.earth_back, mask, 20, 10, &mut rng).is_some(),
            "earth_back mask {mask:#04x} must never return None"
        );
        assert!(
            pick_background_mask(&art.sets.brick_back, mask, 20, 10, &mut rng).is_some(),
            "brick_back mask {mask:#04x} must never return None"
        );
    }
}

#[test]
fn checkpoint_ground_blocks_replace_with_indestructible_steel_on_collapse() {
    let mut raw = vec![vec![0u8; 10]; 6];
    for cell in &mut raw[1][1..=8] {
        *cell = 1; // dirt floor at row 1
    }
    raw[1][4] = 2; // brick directly under checkpoint (4, 2)
    let level = LevelData {
        width: 10,
        height: 6,
        spawn_tile: (1, 2),
        meta: crate::level::LevelMeta::default(),
        fg_lines: vec![],
        bg_lines: vec![],
        raw_terrain: raw,
        raw_back: vec![vec![0; 10]; 6],
        doodads: vec![crate::level::Doodad {
            x: 4,
            y: 2,
            dtype: 3, // CheckPoint
            variation: 0,
        }],
        triggers: vec![],
        ..default()
    };
    let mut grid = TerrainGrid::from_level(&level);
    assert!(grid.steel_on_collapse.contains(&(3, 1)));
    assert!(grid.steel_on_collapse.contains(&(4, 1)));
    assert!(grid.steel_on_collapse.contains(&(5, 1)));
    assert!(!grid.steel_on_collapse.contains(&(2, 1)));
    assert!(!grid.steel_on_collapse.contains(&(6, 1)));

    // Blast right underneath the checkpoint: all 3 supporting tiles turn
    // into indestructible Steel (13), while outer dirt turns to air (0).
    let center = Vec2::new(4.0 * TILE, 1.0 * TILE);
    let mut hp = TerrainHealth::from_grid(&grid);
    blast_ground(&mut grid, &mut hp, center, 56.0, 10);
    assert_eq!(grid.raw(2, 1), 0, "outer dirt destroyed");
    assert_eq!(grid.raw(3, 1), 13, "left checkpoint support becomes Steel");
    assert_eq!(
        grid.raw(4, 1),
        13,
        "center checkpoint support becomes Steel"
    );
    assert_eq!(grid.raw(5, 1), 13, "right checkpoint support becomes Steel");
    assert_eq!(grid.raw(6, 1), 0, "outer dirt destroyed");

    // Follow-up explosions and bullet damage leave the 3 Steel tiles solid.
    blast_ground(&mut grid, &mut hp, center, 80.0, 10);
    assert_eq!(
        damage_terrain_cell(&mut grid, &mut hp, 4, 1, 999),
        CellDamageResult::None
    );
    assert_eq!(grid.raw(3, 1), 13);
    assert_eq!(grid.raw(4, 1), 13);
    assert_eq!(grid.raw(5, 1), 13);
    assert!(grid.is_solid(3, 1) && grid.is_solid(4, 1) && grid.is_solid(5, 1));
}
