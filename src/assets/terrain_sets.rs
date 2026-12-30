// The field layout matches BlockForegroundPrefabs / BlockBackgroundPrefabs.

use std::path::Path;

use bevy::prelude::*;

use super::level1_prefabs::PieceDef;
use super::terrain_prefabs;
use super::{L1Piece, load_list};

/// `BLOOD_STAGES` of the extractor.
const BLOOD_STAGES: f32 = 49.0;

/// The blood that comes through one edge: all its stages in a row.
#[derive(Clone)]
pub struct BloodStrip {
    pub piece: L1Piece,
    /// The size of one stage in the picture.
    pub stage: Vec2,
}

/// The blood for the edges of one kind of block, in the order of the edges.
#[derive(Default)]
pub struct EdgeBlood {
    pub top_open: Vec<BloodStrip>,
    pub top: Vec<BloodStrip>,
    pub bottom: Vec<BloodStrip>,
    pub left: Vec<BloodStrip>,
    pub right: Vec<BloodStrip>,
    pub vines: Vec<BloodStrip>,
}

impl EdgeBlood {
    fn load(root: &Path, images: &mut Assets<Image>, defs: [&[PieceDef]; 6]) -> Self {
        let [top_open, top, bottom, left, right, vines] = defs.map(|defs| {
            let pieces = load_list(root, defs, images, false).into_iter();
            let strips = pieces.map(|piece| {
                let size = images.get(&piece.image).map(Image::size_f32);
                let stage = size.unwrap_or_default() / Vec2::new(BLOOD_STAGES, 1.0);
                BloodStrip { piece, stage }
            });
            strips.collect()
        });
        Self {
            top_open,
            top,
            bottom,
            left,
            right,
            vines,
        }
    }
}

#[derive(Default)]
pub struct ForegroundSet {
    pub solid_deeps: Vec<L1Piece>,
    pub solid_shallows: Vec<L1Piece>,
    pub solid_deep_decorations: Vec<L1Piece>,
    pub top_decorations: Vec<L1Piece>,
    pub top_decorations_large: Vec<L1Piece>,
    pub top_edges_open: Vec<L1Piece>,
    pub top_edges: Vec<L1Piece>,
    pub bottom_edges: Vec<L1Piece>,
    pub bottom_decorations: Vec<L1Piece>,
    pub left_edges_open: Vec<L1Piece>,
    pub left_edges: Vec<L1Piece>,
    pub right_edges_open: Vec<L1Piece>,
    pub right_edges: Vec<L1Piece>,
    pub blood: EdgeBlood,
}

impl ForegroundSet {
    /// `defs`: the lists in the order of the fields.
    fn load(root: &Path, images: &mut Assets<Image>, defs: [&[PieceDef]; 13]) -> Self {
        let [
            solid_deeps,
            solid_shallows,
            solid_deep_decorations,
            top_decorations,
            top_decorations_large,
            top_edges_open,
            top_edges,
            bottom_edges,
            bottom_decorations,
            left_edges_open,
            left_edges,
            right_edges_open,
            right_edges,
        ] = defs.map(|defs| load_list(root, defs, images, false));
        Self {
            solid_deeps,
            solid_shallows,
            solid_deep_decorations,
            top_decorations,
            top_decorations_large,
            top_edges_open,
            top_edges,
            bottom_edges,
            bottom_decorations,
            left_edges_open,
            left_edges,
            right_edges_open,
            right_edges,
            blood: default(),
        }
    }
}

#[derive(Default)]
pub struct BackgroundSet {
    pub error_pieces: Vec<L1Piece>,
    pub solid_deeps: Vec<L1Piece>,
    pub solid_shallows: Vec<L1Piece>,
    pub solid_decorations: Vec<L1Piece>,
    pub top_edges: Vec<L1Piece>,
    pub bottom_edges: Vec<L1Piece>,
    pub left_edges: Vec<L1Piece>,
    pub right_edges: Vec<L1Piece>,
    pub top_left_corner: Vec<L1Piece>,
    pub top_right_corner: Vec<L1Piece>,
    pub bottom_left_corner: Vec<L1Piece>,
    pub bottom_right_corner: Vec<L1Piece>,
    pub top_left_inner_corner: Vec<L1Piece>,
    pub top_right_inner_corner: Vec<L1Piece>,
    pub bottom_left_inner_corner: Vec<L1Piece>,
    pub bottom_right_inner_corner: Vec<L1Piece>,
    pub top_bottom_edges: Vec<L1Piece>,
    pub left_right_edges: Vec<L1Piece>,
    pub top_bottom_left_edges: Vec<L1Piece>,
    pub top_bottom_right_edges: Vec<L1Piece>,
    pub top_left_right_edges: Vec<L1Piece>,
    pub bottom_left_right_edges: Vec<L1Piece>,
    pub all_alone_edges: Vec<L1Piece>,
    pub top_left_corner_single: Vec<L1Piece>,
    pub top_right_corner_single: Vec<L1Piece>,
    pub bottom_left_corner_single: Vec<L1Piece>,
    pub bottom_right_corner_single: Vec<L1Piece>,
    pub t_junction_top: Vec<L1Piece>,
    pub t_junction_left: Vec<L1Piece>,
    pub t_junction_right: Vec<L1Piece>,
    pub t_junction_bottom: Vec<L1Piece>,
    pub t_junction_solid_top: Vec<L1Piece>,
    pub t_junction_solid_bottom: Vec<L1Piece>,
    pub t_junction_solid_left: Vec<L1Piece>,
    pub t_junction_solid_right: Vec<L1Piece>,
    pub l_intersection_left_top_left: Vec<L1Piece>,
    pub l_intersection_left_bottom_left: Vec<L1Piece>,
    pub l_intersection_top_top_left: Vec<L1Piece>,
    pub l_intersection_top_top_right: Vec<L1Piece>,
    pub l_intersection_bottom_bottom_left: Vec<L1Piece>,
    pub l_intersection_bottom_bottom_right: Vec<L1Piece>,
    pub l_intersection_right_top_right: Vec<L1Piece>,
    pub l_intersection_right_bottom_right: Vec<L1Piece>,
    pub four_way_junction: Vec<L1Piece>,
    pub solid_two_by_twos: Vec<L1Piece>,
}

impl BackgroundSet {
    /// Whether the piece is for a block with others all around.
    pub fn is_inside(&self, piece: &L1Piece) -> bool {
        let lists = [
            &self.solid_shallows,
            &self.solid_deeps,
            &self.solid_decorations,
        ];
        let mut inside = lists.into_iter().flatten();
        inside.any(|inside| inside.image == piece.image)
    }

    /// `defs`: the lists in the order of the fields.
    fn load(root: &Path, images: &mut Assets<Image>, defs: [&[PieceDef]; 45]) -> Self {
        let [
            error_pieces,
            solid_deeps,
            solid_shallows,
            solid_decorations,
            top_edges,
            bottom_edges,
            left_edges,
            right_edges,
            top_left_corner,
            top_right_corner,
            bottom_left_corner,
            bottom_right_corner,
            top_left_inner_corner,
            top_right_inner_corner,
            bottom_left_inner_corner,
            bottom_right_inner_corner,
            top_bottom_edges,
            left_right_edges,
            top_bottom_left_edges,
            top_bottom_right_edges,
            top_left_right_edges,
            bottom_left_right_edges,
            all_alone_edges,
            top_left_corner_single,
            top_right_corner_single,
            bottom_left_corner_single,
            bottom_right_corner_single,
            t_junction_top,
            t_junction_left,
            t_junction_right,
            t_junction_bottom,
            t_junction_solid_top,
            t_junction_solid_bottom,
            t_junction_solid_left,
            t_junction_solid_right,
            l_intersection_left_top_left,
            l_intersection_left_bottom_left,
            l_intersection_top_top_left,
            l_intersection_top_top_right,
            l_intersection_bottom_bottom_left,
            l_intersection_bottom_bottom_right,
            l_intersection_right_top_right,
            l_intersection_right_bottom_right,
            four_way_junction,
            solid_two_by_twos,
        ] = defs.map(|defs| load_list(root, defs, images, false));
        Self {
            error_pieces,
            solid_deeps,
            solid_shallows,
            solid_decorations,
            top_edges,
            bottom_edges,
            left_edges,
            right_edges,
            top_left_corner,
            top_right_corner,
            bottom_left_corner,
            bottom_right_corner,
            top_left_inner_corner,
            top_right_inner_corner,
            bottom_left_inner_corner,
            bottom_right_inner_corner,
            top_bottom_edges,
            left_right_edges,
            top_bottom_left_edges,
            top_bottom_right_edges,
            top_left_right_edges,
            bottom_left_right_edges,
            all_alone_edges,
            top_left_corner_single,
            top_right_corner_single,
            bottom_left_corner_single,
            bottom_right_corner_single,
            t_junction_top,
            t_junction_left,
            t_junction_right,
            t_junction_bottom,
            t_junction_solid_top,
            t_junction_solid_bottom,
            t_junction_solid_left,
            t_junction_solid_right,
            l_intersection_left_top_left,
            l_intersection_left_bottom_left,
            l_intersection_top_top_left,
            l_intersection_top_top_right,
            l_intersection_bottom_bottom_left,
            l_intersection_bottom_bottom_right,
            l_intersection_right_top_right,
            l_intersection_right_bottom_right,
            four_way_junction,
            solid_two_by_twos,
        }
    }
}

/// The bricks of the city, of the sewers, of the vaults and of Hell, and the pipes of the
/// aliens.
pub struct BrickSet {
    pub body: BackgroundSet,
    pub edges: ForegroundSet,
    pub broken: BackgroundSet,
}

/// `PipeBlock`.
pub struct PipeSet {
    pub body: BackgroundSet,
    pub broken: BackgroundSet,
    /// The pictures of one turn in a row.
    pub machines: Vec<L1Piece>,
    pub tops: Vec<L1Piece>,
}

/// All terrain prefab sets.
pub struct TerrainSets {
    pub earth_fg: ForegroundSet,
    pub brick_surf: ForegroundSet,
    pub cave_rock_fg: ForegroundSet,
    pub cave_earth_fg: ForegroundSet,
    pub brick_body: BackgroundSet,
    pub big_body: BackgroundSet,
    pub earth_back: BackgroundSet,
    pub brick_back: BackgroundSet,
    pub city_earth: ForegroundSet,
    pub city_road: ForegroundSet,
    pub america_road: ForegroundSet,
    pub city_earth_back: BackgroundSet,
    pub city_brick: BrickSet,
    pub sewer: BrickSet,
    pub vault: BrickSet,
    pub hell_earth: ForegroundSet,
    pub hell_rock: ForegroundSet,
    pub skulls: ForegroundSet,
    pub hell_brick: BrickSet,
    /// `backgroundEdgesPrefabs`: the edges of a broken one.
    pub hell_brick_dark: ForegroundSet,
    pub pipe: PipeSet,
    /// `AssMouthBlock`.
    pub mouth_pipe: BrickSet,
    pub hell_earth_back: BackgroundSet,
    pub hell_brick_back: BackgroundSet,
    /// The pieces for its inside stand for [`super::L1TerrainSprites::alien_centre`].
    pub alien_earth: BackgroundSet,
    pub alien_earth_back: BackgroundSet,
    pub alien_flesh: ForegroundSet,
    pub sewer_back: BackgroundSet,
    pub vault_back: BackgroundSet,
    pub factory_back: BackgroundSet,
    pub desert_earth_back: BackgroundSet,
    pub desert_brick_back: BackgroundSet,
    pub desert_earth: ForegroundSet,
    pub desert_sand: ForegroundSet,
    pub quicksand: ForegroundSet,
    pub sacred_temple: BrickSet,
    pub sacred_temple_gold: BrickSet,
    pub desert_brick: BrickSet,
    pub sacred_big_body: BackgroundSet,
    pub metal: BrickSet,
    pub oil_pipe: PipeSet,
    pub hut: crate::roofs::HutPieces,
    pub wood: Vec<L1Piece>,
    pub barrels: Vec<L1Piece>,
    /// [`Self::barrels`] in the flashes before the blast.
    pub barrel_warnings: Vec<L1Piece>,
    pub ladder_top_middle: Vec<L1Piece>,
    pub ladder_top_alone: Vec<L1Piece>,
    pub city_ladder: Vec<L1Piece>,
    pub hell_ladder: Vec<L1Piece>,
    pub hell_ladder_top: Vec<L1Piece>,
    pub metal_ladder: Vec<L1Piece>,
    pub metal_ladder_top_middle: Vec<L1Piece>,
    pub metal_ladder_top_alone: Vec<L1Piece>,
    pub desert_ladder: Vec<L1Piece>,
    pub desert_ladder_top_middle: Vec<L1Piece>,
    pub desert_ladder_top_alone: Vec<L1Piece>,
    /// `BloodySpray` of the blocks without edges of earth.
    pub spray_blood: EdgeBlood,
}

impl TerrainSets {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        Self {
            earth_fg: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::EARTH_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::EARTH_TOPEDGES_BLOOD,
                        terrain_prefabs::EARTH_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::EARTH_LEFTEDGES_BLOOD,
                        terrain_prefabs::EARTH_RIGHTEDGES_BLOOD,
                        terrain_prefabs::EARTH_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::EARTH_SET)
            },
            brick_surf: ForegroundSet::load(root, images, terrain_prefabs::BRICK_SURF_SET),
            cave_rock_fg: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::CAVE_ROCK_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::CAVE_ROCK_TOPEDGES_BLOOD,
                        terrain_prefabs::CAVE_ROCK_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::CAVE_ROCK_LEFTEDGES_BLOOD,
                        terrain_prefabs::CAVE_ROCK_RIGHTEDGES_BLOOD,
                        terrain_prefabs::CAVE_ROCK_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::CAVE_ROCK_SET)
            },
            cave_earth_fg: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::CAVE_EARTH_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::CAVE_EARTH_TOPEDGES_BLOOD,
                        terrain_prefabs::CAVE_EARTH_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::CAVE_EARTH_LEFTEDGES_BLOOD,
                        terrain_prefabs::CAVE_EARTH_RIGHTEDGES_BLOOD,
                        terrain_prefabs::CAVE_EARTH_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::CAVE_EARTH_SET)
            },
            brick_body: BackgroundSet::load(root, images, terrain_prefabs::BRICK_FG_SET),
            big_body: BackgroundSet::load(root, images, terrain_prefabs::BIG_FG_SET),
            earth_back: BackgroundSet::load(root, images, terrain_prefabs::EARTH_BG_SET),
            brick_back: BackgroundSet::load(root, images, terrain_prefabs::BRICK_BEHIND_BG_SET),
            city_earth: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::CITY_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::CITY_TOPEDGES_BLOOD,
                        terrain_prefabs::CITY_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::CITY_LEFTEDGES_BLOOD,
                        terrain_prefabs::CITY_RIGHTEDGES_BLOOD,
                        terrain_prefabs::CITY_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::CITY_SET)
            },
            city_road: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::CITY_ROAD_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::CITY_ROAD_TOPEDGES_BLOOD,
                        terrain_prefabs::CITY_ROAD_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::CITY_ROAD_LEFTEDGES_BLOOD,
                        terrain_prefabs::CITY_ROAD_RIGHTEDGES_BLOOD,
                        terrain_prefabs::CITY_ROAD_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::CITY_ROAD_SET)
            },
            america_road: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::AMERICA_ROAD_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::AMERICA_ROAD_TOPEDGES_BLOOD,
                        terrain_prefabs::AMERICA_ROAD_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::AMERICA_ROAD_LEFTEDGES_BLOOD,
                        terrain_prefabs::AMERICA_ROAD_RIGHTEDGES_BLOOD,
                        terrain_prefabs::AMERICA_ROAD_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::AMERICA_ROAD_SET)
            },
            city_earth_back: BackgroundSet::load(root, images, terrain_prefabs::CITY_BG_SET),
            city_brick: BrickSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::CITY_BRICK_FG_SET),
                edges: ForegroundSet::load(root, images, terrain_prefabs::CITY_BRICK_SURF_SET),
                broken: BackgroundSet::load(root, images, terrain_prefabs::CITY_BRICK_BROKEN_SET),
            },
            sewer: BrickSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::SEWER_FG_SET),
                edges: ForegroundSet::load(root, images, terrain_prefabs::SEWER_SURF_SET),
                broken: BackgroundSet::load(root, images, terrain_prefabs::SEWER_BROKEN_SET),
            },
            vault: BrickSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::VAULT_FG_SET),
                edges: ForegroundSet::load(root, images, terrain_prefabs::VAULT_SURF_SET),
                broken: BackgroundSet::load(root, images, terrain_prefabs::VAULT_BROKEN_SET),
            },
            hell_earth: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::HELL_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::HELL_TOPEDGES_BLOOD,
                        terrain_prefabs::HELL_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::HELL_LEFTEDGES_BLOOD,
                        terrain_prefabs::HELL_RIGHTEDGES_BLOOD,
                        terrain_prefabs::HELL_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::HELL_SET)
            },
            hell_rock: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::HELL_ROCK_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::HELL_ROCK_TOPEDGES_BLOOD,
                        terrain_prefabs::HELL_ROCK_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::HELL_ROCK_LEFTEDGES_BLOOD,
                        terrain_prefabs::HELL_ROCK_RIGHTEDGES_BLOOD,
                        terrain_prefabs::HELL_ROCK_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::HELL_ROCK_SET)
            },
            skulls: ForegroundSet::load(root, images, terrain_prefabs::SKULLS_SET),
            hell_brick: BrickSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::HELL_BRICK_FG_SET),
                edges: ForegroundSet::load(root, images, terrain_prefabs::HELL_BRICK_SURF_SET),
                broken: BackgroundSet::load(root, images, terrain_prefabs::HELL_BRICK_BROKEN_SET),
            },
            hell_brick_dark: ForegroundSet::load(
                root,
                images,
                terrain_prefabs::HELL_BRICK_DARK_SET,
            ),
            hell_earth_back: BackgroundSet::load(root, images, terrain_prefabs::HELL_BG_SET),
            hell_brick_back: BackgroundSet::load(
                root,
                images,
                terrain_prefabs::HELL_BRICK_BEHIND_SET,
            ),
            alien_earth: BackgroundSet::load(root, images, terrain_prefabs::ALIEN_FG_SET),
            alien_earth_back: BackgroundSet::load(root, images, terrain_prefabs::ALIEN_BG_SET),
            alien_flesh: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::FLESH_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::FLESH_TOPEDGES_BLOOD,
                        terrain_prefabs::FLESH_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::FLESH_LEFTEDGES_BLOOD,
                        terrain_prefabs::FLESH_RIGHTEDGES_BLOOD,
                        terrain_prefabs::FLESH_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::FLESH_SET)
            },
            pipe: PipeSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::PIPE_FG_SET),
                broken: BackgroundSet::load(root, images, terrain_prefabs::PIPE_BROKEN_SET),
                machines: load_list(root, terrain_prefabs::PIPE_MACHINES, images, false),
                tops: load_list(root, terrain_prefabs::PIPE_TOPS, images, false),
            },
            mouth_pipe: BrickSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::MOUTH_PIPE_FG_SET),
                edges: ForegroundSet::load(root, images, terrain_prefabs::MOUTH_PIPE_SURF_SET),
                broken: BackgroundSet::load(root, images, terrain_prefabs::MOUTH_PIPE_BROKEN_SET),
            },
            sewer_back: BackgroundSet::load(root, images, terrain_prefabs::SEWER_BEHIND_SET),
            vault_back: BackgroundSet::load(root, images, terrain_prefabs::VAULT_BEHIND_SET),
            factory_back: BackgroundSet::load(root, images, terrain_prefabs::FACTORY_BEHIND_SET),
            desert_earth_back: BackgroundSet::load(
                root,
                images,
                terrain_prefabs::DESERT_EARTH_BG_SET,
            ),
            desert_brick_back: BackgroundSet::load(
                root,
                images,
                terrain_prefabs::DESERT_BRICK_BG_SET,
            ),
            desert_earth: ForegroundSet {
                blood: EdgeBlood::load(
                    root,
                    images,
                    [
                        terrain_prefabs::DESERT_EARTH_TOPEDGESOPEN_BLOOD,
                        terrain_prefabs::DESERT_EARTH_TOPEDGES_BLOOD,
                        terrain_prefabs::DESERT_EARTH_BOTTOMEDGES_BLOOD,
                        terrain_prefabs::DESERT_EARTH_LEFTEDGES_BLOOD,
                        terrain_prefabs::DESERT_EARTH_RIGHTEDGES_BLOOD,
                        terrain_prefabs::DESERT_EARTH_BOTTOMDECORATIONS_BLOOD,
                    ],
                ),
                ..ForegroundSet::load(root, images, terrain_prefabs::DESERT_EARTH_SET)
            },
            desert_sand: ForegroundSet::load(root, images, terrain_prefabs::DESERT_SAND_SET),
            quicksand: ForegroundSet::load(root, images, terrain_prefabs::QUICKSAND_SET),
            sacred_temple: BrickSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::SACRED_TEMPLE_FG_SET),
                edges: ForegroundSet::load(root, images, terrain_prefabs::SACRED_TEMPLE_SURF_SET),
                broken: BackgroundSet::load(
                    root,
                    images,
                    terrain_prefabs::SACRED_TEMPLE_BROKEN_SET,
                ),
            },
            sacred_temple_gold: BrickSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::SACRED_TEMPLE_GOLD_FG_SET),
                edges: ForegroundSet::load(
                    root,
                    images,
                    terrain_prefabs::SACRED_TEMPLE_GOLD_SURF_SET,
                ),
                broken: BackgroundSet::load(
                    root,
                    images,
                    terrain_prefabs::SACRED_TEMPLE_GOLD_BROKEN_SET,
                ),
            },
            desert_brick: BrickSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::DESERT_BRICK_FG_SET),
                edges: ForegroundSet::load(root, images, terrain_prefabs::DESERT_BRICK_SURF_SET),
                broken: BackgroundSet::load(root, images, terrain_prefabs::DESERT_BRICK_BROKEN_SET),
            },
            sacred_big_body: BackgroundSet::load(root, images, terrain_prefabs::SACRED_BIG_FG_SET),
            metal: BrickSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::METAL_FG_SET),
                edges: ForegroundSet::load(root, images, terrain_prefabs::METAL_SURF_SET),
                broken: BackgroundSet::load(root, images, terrain_prefabs::METAL_BROKEN_SET),
            },
            oil_pipe: PipeSet {
                body: BackgroundSet::load(root, images, terrain_prefabs::OIL_PIPE_FG_SET),
                broken: BackgroundSet::load(root, images, terrain_prefabs::OIL_PIPE_BROKEN_SET),
                machines: Vec::new(),
                tops: Vec::new(),
            },
            hut: [
                terrain_prefabs::HUT_TOPLEFTCORNERSINGLE,
                terrain_prefabs::HUT_TOPBOTTOMEDGES,
                terrain_prefabs::HUT_TOPRIGHTCORNERSINGLE,
                terrain_prefabs::HUT_LEFTRIGHTEDGES,
                terrain_prefabs::HUT_BOTTOMLEFTRIGHTEDGES,
            ]
            .map(|defs| load_list(root, defs, images, false)),
            wood: load_list(root, terrain_prefabs::WOOD, images, false),
            barrels: load_list(root, terrain_prefabs::BARREL, images, false),
            barrel_warnings: load_list(root, terrain_prefabs::BARREL_WARNING, images, false),
            ladder_top_middle: load_list(root, terrain_prefabs::LADDER_TOP_MIDDLE, images, false),
            ladder_top_alone: load_list(root, terrain_prefabs::LADDER_TOP_ALONE, images, false),
            city_ladder: load_list(root, terrain_prefabs::CITY_LADDER, images, false),
            hell_ladder: load_list(root, terrain_prefabs::HELL_LADDER, images, false),
            hell_ladder_top: load_list(root, terrain_prefabs::HELL_LADDER_TOP, images, false),
            metal_ladder: load_list(root, terrain_prefabs::METAL_LADDER, images, false),
            metal_ladder_top_middle: load_list(
                root,
                terrain_prefabs::METAL_LADDER_TOP_MIDDLE,
                images,
                false,
            ),
            metal_ladder_top_alone: load_list(
                root,
                terrain_prefabs::METAL_LADDER_TOP_ALONE,
                images,
                false,
            ),
            desert_ladder: load_list(root, terrain_prefabs::DESERT_LADDER, images, false),
            desert_ladder_top_middle: load_list(
                root,
                terrain_prefabs::DESERT_LADDER_TOP_MIDDLE,
                images,
                false,
            ),
            desert_ladder_top_alone: load_list(
                root,
                terrain_prefabs::DESERT_LADDER_TOP_ALONE,
                images,
                false,
            ),
            spray_blood: EdgeBlood::load(
                root,
                images,
                [
                    terrain_prefabs::SPRAY_TOP_BLOOD,
                    &[],
                    terrain_prefabs::SPRAY_BOTTOM_BLOOD,
                    terrain_prefabs::SPRAY_LEFT_BLOOD,
                    terrain_prefabs::SPRAY_RIGHT_BLOOD,
                    &[],
                ],
            ),
        }
    }
}
