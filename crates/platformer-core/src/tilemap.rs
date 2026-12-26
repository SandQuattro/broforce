//! Editor-independent map representation produced by the map loaders.
//!
//! World space is Y-up in pixels with `(0, 0)` at the bottom-left of the map.
//! Cell `(col, row)` counts from the bottom-left corner.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

use bevy::prelude::*;

use crate::assets::PngAssetCache;
use crate::json::JsonError;

/// Largest accepted `width * height` of a map.
pub const MAX_MAP_CELLS: usize = 262_144;
/// Largest accepted number of visual layers.
pub const MAX_VISUAL_LAYERS: usize = 32;
/// Largest accepted number of visual tiles in one layer.
pub const MAX_TILES_PER_LAYER: usize = 65_536;
/// Z of the backmost visual layer.
pub const Z_LAYER_BASE: f32 = -200.0;
/// Z distance between adjacent visual layers.
pub const Z_LAYER_STEP: f32 = 10.0;
/// Z distance between adjacent tiles of one layer, so that no two tiles tie.
pub const Z_TILE_STRIDE: f32 = 1e-4;

/// Transition length of `camera_mode:room` without an explicit value.
const DEFAULT_ROOM_TRANSITION_SECS: f32 = 0.35;

/// Why a map could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapLoadError {
    Io(String),
    Json(JsonError),
    MissingField(String),
    InvalidType(String),
    InvalidDimensions(String),
    UnsupportedFeature(&'static str),
    DuplicateEntityId(String),
    InvalidReference(String),
}

impl fmt::Display for MapLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "map I/O error: {err}"),
            Self::Json(err) => write!(f, "invalid map JSON: {err}"),
            Self::MissingField(field) => write!(f, "missing map field: {field}"),
            Self::InvalidType(what) => write!(f, "invalid type in map: {what}"),
            Self::InvalidDimensions(what) => write!(f, "invalid map dimensions: {what}"),
            Self::UnsupportedFeature(feature) => write!(f, "unsupported map feature: {feature}"),
            Self::DuplicateEntityId(id) => write!(f, "duplicate entity id: {id}"),
            Self::InvalidReference(what) => write!(f, "invalid map reference: {what}"),
        }
    }
}

impl std::error::Error for MapLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(err) => Some(err),
            _ => None,
        }
    }
}

/// Collision behavior of one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TileKind {
    #[default]
    Empty,
    Solid,
    OneWay,
    Ladder,
    Hazard,
    Destructible {
        hp: i32,
        max_hp: i32,
    },
}

/// Collision grid, stored row-major as `row * width + col`.
#[derive(Debug, Clone, PartialEq)]
pub struct TileMap {
    pub width: usize,
    pub height: usize,
    pub tile_size: f32,
    pub cells: Vec<TileKind>,
}

impl TileMap {
    /// Creates an empty grid.
    pub fn new(width: usize, height: usize, tile_size: f32) -> Self {
        Self {
            width,
            height,
            tile_size,
            cells: vec![TileKind::Empty; width * height],
        }
    }

    fn index(&self, col: isize, row: isize) -> Option<usize> {
        let col = usize::try_from(col).ok().filter(|&c| c < self.width)?;
        let row = usize::try_from(row).ok().filter(|&r| r < self.height)?;
        Some(row * self.width + col)
    }

    /// Returns the cell, or `Empty` outside the map.
    pub fn get(&self, col: isize, row: isize) -> TileKind {
        self.index(col, row)
            .and_then(|i| self.cells.get(i))
            .copied()
            .unwrap_or_default()
    }

    /// Writes a cell. Writes outside the map are ignored.
    pub fn set(&mut self, col: usize, row: usize, kind: TileKind) {
        let index = self.index(col as isize, row as isize);
        if let Some(cell) = index.and_then(|i| self.cells.get_mut(i)) {
            *cell = kind;
        }
    }

    /// True for `Solid` and `Destructible` cells.
    pub fn is_solid(&self, col: isize, row: isize) -> bool {
        matches!(
            self.get(col, row),
            TileKind::Solid | TileKind::Destructible { .. }
        )
    }

    pub fn is_one_way(&self, col: isize, row: isize) -> bool {
        self.get(col, row) == TileKind::OneWay
    }

    pub fn is_ladder(&self, col: isize, row: isize) -> bool {
        self.get(col, row) == TileKind::Ladder
    }

    pub fn is_hazard(&self, col: isize, row: isize) -> bool {
        self.get(col, row) == TileKind::Hazard
    }

    /// Cell containing `pos`; may lie outside the map.
    pub fn world_to_cell(&self, pos: Vec2) -> IVec2 {
        (pos / self.tile_size).floor().as_ivec2()
    }

    pub fn cell_bounds(&self, col: usize, row: usize) -> Rect {
        let min = Vec2::new(col as f32, row as f32) * self.tile_size;
        Rect::from_corners(min, min + Vec2::splat(self.tile_size))
    }

    pub fn world_size(&self) -> Vec2 {
        Vec2::new(self.width as f32, self.height as f32) * self.tile_size
    }
}

/// Cells destroyed since the visuals were last synchronized.
#[derive(Resource, Default, Debug, Clone)]
pub struct TileMapDirty {
    pub destroyed_cells: Vec<UVec2>,
}

/// Marks a sprite spawned for a map tile.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapTileVisual {
    pub col: usize,
    pub row: usize,
    /// Whether the sprite disappears together with its collision cell.
    pub collision_synced: bool,
}

/// A named camera room.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomBounds {
    pub id: String,
    pub min: Vec2,
    pub max: Vec2,
}

/// A tileset image and its frame grid, in image pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TilesetRef {
    pub id: String,
    /// Relative to [`WorldMap::source_dir`], or absolute.
    pub rel_path: PathBuf,
    pub tile_size: UVec2,
    pub columns: u32,
    pub tile_count: u32,
    pub margin: u32,
    pub spacing: u32,
    pub image_size: UVec2,
}

/// One placed tile sprite.
#[derive(Debug, Clone, PartialEq)]
pub struct VisualTile {
    pub col: usize,
    pub row: usize,
    /// Bottom-left corner in world pixels.
    pub world_pos: Vec2,
    pub tileset_id: String,
    /// Top-left corner of the source region in the tileset image.
    pub src_px: UVec2,
    pub src_size: UVec2,
    pub flip_x: bool,
    pub flip_y: bool,
    pub alpha: f32,
}

/// A visual layer; layers are ordered by `z_order`.
#[derive(Debug, Clone, PartialEq)]
pub struct TileLayer {
    pub name: String,
    pub z_order: f32,
    pub opacity: f32,
    pub collision_synced: bool,
    pub tiles: Vec<VisualTile>,
}

/// A typed custom field of a map entity.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    String(String),
    Point(Vec2),
    Array(Vec<FieldValue>),
}

/// An entity to spawn from the map.
#[derive(Debug, Clone, PartialEq)]
pub struct EntitySpawn {
    pub id: String,
    pub kind: String,
    /// Bottom-center in world pixels.
    pub pos: Vec2,
    pub size: Vec2,
    pub fields: HashMap<String, FieldValue>,
}

/// What activates a trigger zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerEvent {
    OnEnter,
    OnInteract,
    OnItemPickup(String),
}

/// Parses `on_enter`, `on_interact` or `on_item_pickup:<item_id>` and their
/// short forms `enter`, `interact` and `on_pickup:<item_id>`.
pub fn parse_trigger_event(raw: &str) -> Option<TriggerEvent> {
    match raw {
        "on_enter" | "enter" => Some(TriggerEvent::OnEnter),
        "on_interact" | "interact" => Some(TriggerEvent::OnInteract),
        _ => raw
            .strip_prefix("on_item_pickup:")
            .or_else(|| raw.strip_prefix("on_pickup:"))
            .filter(|item| !item.is_empty())
            .map(|item| TriggerEvent::OnItemPickup(item.to_owned())),
    }
}

/// Camera mode requested by a scene action.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraModePreset {
    RoomSnap { transition_secs: f32 },
    SmoothFollow,
}

/// An effect run by a trigger or an interactable.
#[derive(Debug, Clone, PartialEq)]
pub enum SceneAction {
    PlayCutscene(String),
    OpenDoor(String),
    CloseDoor(String),
    ToggleTarget(String),
    ActivateElevator(String),
    GiveItem(String),
    CameraShake(f32),
    SetCameraMode(CameraModePreset),
    Custom { name: String, payload: String },
}

/// Parses one action string:
///
/// - `play_cutscene:<id>`, `open_door:<id>`, `close_door:<id>`, `toggle:<id>`,
///   `activate_elevator:<id>`, `give_item:<item_id>`
/// - `shake:<f32>`
/// - `camera_mode:room[:<secs>]`, `camera_mode:smooth`
/// - `custom:<name>:<payload>`
///
/// Logs a warning and returns `None` for anything else.
pub fn parse_scene_action(raw: &str) -> Option<SceneAction> {
    let action = scene_action(raw);
    if action.is_none() {
        warn!("ignoring unknown or malformed scene action {raw:?}");
    }
    action
}

fn scene_action(raw: &str) -> Option<SceneAction> {
    let (verb, arg) = raw.split_once(':')?;
    if arg.is_empty() {
        return None;
    }
    let id = || arg.to_owned();
    let number = |text: &str| text.parse::<f32>().ok().filter(|n| n.is_finite());
    Some(match verb {
        "play_cutscene" => SceneAction::PlayCutscene(id()),
        "open_door" => SceneAction::OpenDoor(id()),
        "close_door" => SceneAction::CloseDoor(id()),
        "toggle" => SceneAction::ToggleTarget(id()),
        "activate_elevator" => SceneAction::ActivateElevator(id()),
        "give_item" => SceneAction::GiveItem(id()),
        "shake" => SceneAction::CameraShake(number(arg)?),
        "camera_mode" => SceneAction::SetCameraMode(match arg.split_once(':') {
            None if arg == "smooth" => CameraModePreset::SmoothFollow,
            None if arg == "room" => CameraModePreset::RoomSnap {
                transition_secs: DEFAULT_ROOM_TRANSITION_SECS,
            },
            Some(("room", secs)) => CameraModePreset::RoomSnap {
                transition_secs: number(secs).filter(|&s| s >= 0.0)?,
            },
            _ => return None,
        }),
        "custom" => {
            let (name, payload) = arg.split_once(':')?;
            if name.is_empty() {
                return None;
            }
            SceneAction::Custom {
                name: name.to_owned(),
                payload: payload.to_owned(),
            }
        }
        _ => return None,
    })
}

/// An invisible rectangle that runs actions.
#[derive(Debug, Clone, PartialEq)]
pub struct TriggerZone {
    pub id: String,
    pub min: Vec2,
    pub max: Vec2,
    pub event: TriggerEvent,
    pub actions: Vec<SceneAction>,
    pub once: bool,
}

/// The loaded map.
#[derive(Resource, Clone, Debug)]
pub struct WorldMap {
    pub tile_size: f32,
    pub tilemap: TileMap,
    pub rooms: Vec<RoomBounds>,
    pub layers: Vec<TileLayer>,
    pub tilesets: Vec<TilesetRef>,
    pub entities: Vec<EntitySpawn>,
    pub triggers: Vec<TriggerZone>,
    /// Directory that relative tileset paths are resolved against.
    pub source_dir: PathBuf,
    /// Additional files the map was built from.
    pub dependencies: Vec<PathBuf>,
}

/// Spawns one sprite per visual tile of the map. Tiles that name an unknown
/// tileset are skipped with a warning.
pub fn spawn_tilemap_visuals(
    commands: &mut Commands,
    world_map: &WorldMap,
    png_cache: &mut PngAssetCache,
    images: &mut Assets<Image>,
) {
    let tileset_images: HashMap<&str, Handle<Image>> = world_map
        .tilesets
        .iter()
        .map(|tileset| {
            let path = world_map.source_dir.join(&tileset.rel_path);
            let image = png_cache.load_png(&path, images).handle;
            (tileset.id.as_str(), image)
        })
        .collect();

    for layer in &world_map.layers {
        for (i, tile) in layer.tiles.iter().enumerate() {
            let Some(image) = tileset_images.get(tile.tileset_id.as_str()) else {
                warn!(
                    "layer {:?} uses unknown tileset {:?}",
                    layer.name, tile.tileset_id
                );
                continue;
            };
            let src_min = tile.src_px.as_vec2();
            let size = tile.src_size.as_vec2();
            let center = tile.world_pos + size * 0.5;
            let alpha = (layer.opacity * tile.alpha).clamp(0.0, 1.0);
            commands.spawn((
                Sprite {
                    image: image.clone(),
                    rect: Some(Rect::from_corners(src_min, src_min + size)),
                    color: Color::WHITE.with_alpha(alpha),
                    flip_x: tile.flip_x,
                    flip_y: tile.flip_y,
                    ..default()
                },
                Transform::from_translation(
                    center.extend(layer.z_order + i as f32 * Z_TILE_STRIDE),
                ),
                MapTileVisual {
                    col: tile.col,
                    row: tile.row,
                    collision_synced: layer.collision_synced,
                },
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::world::CommandQueue;

    use super::*;

    #[test]
    fn cells_are_y_up_and_round_trip_through_world_space() {
        let map = TileMap::new(4, 3, 16.0);
        assert_eq!(map.world_size(), Vec2::new(64.0, 48.0));
        assert_eq!(map.cell_bounds(1, 2), Rect::new(16.0, 32.0, 32.0, 48.0));
        for row in 0..3 {
            for col in 0..4 {
                let center = map.cell_bounds(col, row).center();
                assert_eq!(
                    map.world_to_cell(center),
                    IVec2::new(col as i32, row as i32)
                );
            }
        }
        assert_eq!(map.world_to_cell(Vec2::new(16.0, 0.0)), IVec2::new(1, 0));
        assert_eq!(
            map.world_to_cell(Vec2::new(-0.5, -16.5)),
            IVec2::new(-1, -2)
        );
    }

    #[test]
    fn get_and_set_ignore_cells_outside_the_map() {
        let mut map = TileMap::new(3, 2, 16.0);
        map.set(2, 1, TileKind::Solid);
        assert_eq!(map.get(2, 1), TileKind::Solid);
        assert_eq!(map.cells[5], TileKind::Solid);

        // `(3, 0)` would alias `(0, 1)` if only the flat index were checked.
        map.set(3, 0, TileKind::Hazard);
        map.set(0, 2, TileKind::Hazard);
        assert_eq!(map.get(0, 1), TileKind::Empty);

        for (col, row) in [(-1, 0), (0, -1), (3, 0), (0, 2)] {
            assert_eq!(map.get(col, row), TileKind::Empty, "({col}, {row})");
        }
    }

    #[test]
    fn tile_predicates_match_their_kinds() {
        let destructible = TileKind::Destructible { hp: 3, max_hp: 3 };
        // kind, solid, one-way, ladder, hazard
        for (kind, expected) in [
            (TileKind::Empty, [false, false, false, false]),
            (TileKind::Solid, [true, false, false, false]),
            (destructible, [true, false, false, false]),
            (TileKind::OneWay, [false, true, false, false]),
            (TileKind::Ladder, [false, false, true, false]),
            (TileKind::Hazard, [false, false, false, true]),
        ] {
            let mut map = TileMap::new(1, 1, 16.0);
            map.set(0, 0, kind);
            let actual = [
                map.is_solid(0, 0),
                map.is_one_way(0, 0),
                map.is_ladder(0, 0),
                map.is_hazard(0, 0),
            ];
            assert_eq!(actual, expected, "{kind:?}");
        }
    }

    #[test]
    fn parse_trigger_event_accepts_long_and_short_forms() {
        let pickup = TriggerEvent::OnItemPickup("key".to_owned());
        for (raw, expected) in [
            ("on_enter", Some(TriggerEvent::OnEnter)),
            ("enter", Some(TriggerEvent::OnEnter)),
            ("on_interact", Some(TriggerEvent::OnInteract)),
            ("interact", Some(TriggerEvent::OnInteract)),
            ("on_item_pickup:key", Some(pickup.clone())),
            ("on_pickup:key", Some(pickup)),
            ("on_item_pickup:", None),
            ("on_item_pickup", None),
            ("on_exit", None),
            ("", None),
        ] {
            assert_eq!(parse_trigger_event(raw), expected, "{raw:?}");
        }
    }

    #[test]
    fn parse_scene_action_accepts_every_variant() {
        let id = || "a1".to_owned();
        let room = |transition_secs| {
            SceneAction::SetCameraMode(CameraModePreset::RoomSnap { transition_secs })
        };
        let custom = |payload: &str| SceneAction::Custom {
            name: "boss".to_owned(),
            payload: payload.to_owned(),
        };
        for (raw, expected) in [
            ("play_cutscene:a1", SceneAction::PlayCutscene(id())),
            ("open_door:a1", SceneAction::OpenDoor(id())),
            ("close_door:a1", SceneAction::CloseDoor(id())),
            ("toggle:a1", SceneAction::ToggleTarget(id())),
            ("activate_elevator:a1", SceneAction::ActivateElevator(id())),
            ("give_item:a1", SceneAction::GiveItem(id())),
            ("shake:0.5", SceneAction::CameraShake(0.5)),
            ("camera_mode:room", room(0.35)),
            ("camera_mode:room:1.5", room(1.5)),
            (
                "camera_mode:smooth",
                SceneAction::SetCameraMode(CameraModePreset::SmoothFollow),
            ),
            ("custom:boss:phase:2", custom("phase:2")),
            ("custom:boss:", custom("")),
        ] {
            assert_eq!(parse_scene_action(raw), Some(expected), "{raw:?}");
        }
    }

    #[test]
    fn parse_scene_action_rejects_unknown_and_malformed_input() {
        for raw in [
            "",
            "explode:a1",
            "open_door",
            "open_door:",
            "shake:",
            "shake:hard",
            "shake:NaN",
            "shake:inf",
            "camera_mode:orbit",
            "camera_mode:room:",
            "camera_mode:room:-1",
            "camera_mode:room:inf",
            "camera_mode:smooth:1",
            "custom:boss",
            "custom::x",
        ] {
            assert_eq!(parse_scene_action(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn map_load_error_reports_context_and_json_source() {
        let json = crate::json::parse_json("{").unwrap_err();
        let err = MapLoadError::Json(json.clone());
        assert_eq!(err.to_string(), format!("invalid map JSON: {json}"));
        assert!(std::error::Error::source(&err).is_some());
        assert_eq!(
            MapLoadError::UnsupportedFeature("external_levels").to_string(),
            "unsupported map feature: external_levels"
        );
    }

    fn tile(col: usize, tileset_id: &str, alpha: f32) -> VisualTile {
        VisualTile {
            col,
            row: 1,
            world_pos: Vec2::new(col as f32 * 16.0, 16.0),
            tileset_id: tileset_id.to_owned(),
            src_px: UVec2::new(32, 16),
            src_size: UVec2::new(16, 24),
            flip_x: col == 1,
            flip_y: col == 2,
            alpha,
        }
    }

    #[test]
    fn spawn_tilemap_visuals_places_tiles_with_unique_z_and_combined_alpha() {
        let layer = TileLayer {
            name: "Foreground".to_owned(),
            z_order: Z_LAYER_BASE,
            opacity: 0.5,
            collision_synced: true,
            tiles: vec![
                tile(0, "t", 1.0),
                tile(1, "t", 0.5),
                tile(2, "t", 4.0),
                tile(3, "unknown", 1.0),
            ],
        };
        let world_map = WorldMap {
            tile_size: 16.0,
            tilemap: TileMap::new(4, 2, 16.0),
            rooms: Vec::new(),
            layers: vec![layer],
            tilesets: vec![TilesetRef {
                id: "t".to_owned(),
                rel_path: PathBuf::from("missing.png"),
                tile_size: UVec2::splat(16),
                columns: 4,
                tile_count: 16,
                margin: 0,
                spacing: 0,
                image_size: UVec2::splat(64),
            }],
            entities: Vec::new(),
            triggers: Vec::new(),
            source_dir: std::env::temp_dir().join("platformer-core-no-such-map"),
            dependencies: Vec::new(),
        };
        let mut images = Assets::<Image>::default();
        let mut cache = PngAssetCache::default();
        let mut world = World::new();
        let mut queue = CommandQueue::default();

        spawn_tilemap_visuals(
            &mut Commands::new(&mut queue, &world),
            &world_map,
            &mut cache,
            &mut images,
        );
        queue.apply(&mut world);

        let image = cache
            .get(&world_map.source_dir.join("missing.png"))
            .expect("tileset resolved against source_dir")
            .handle
            .clone();
        let mut query = world.query::<(&MapTileVisual, &Sprite, &Transform)>();
        let mut spawned: Vec<_> = query.iter(&world).collect();
        spawned.sort_by_key(|(visual, ..)| visual.col);
        assert_eq!(spawned.len(), 3, "unknown tileset is skipped");

        for (i, ((visual, sprite, transform), alpha)) in
            spawned.iter().zip([0.5, 0.25, 1.0]).enumerate()
        {
            assert_eq!((visual.col, visual.row), (i, 1));
            assert!(visual.collision_synced);
            assert_eq!(sprite.image, image);
            assert_eq!(sprite.rect, Some(Rect::new(32.0, 16.0, 48.0, 40.0)));
            assert_eq!(sprite.color.alpha(), alpha);
            assert_eq!((sprite.flip_x, sprite.flip_y), (i == 1, i == 2));
            assert_eq!(
                transform.translation,
                Vec3::new(
                    i as f32 * 16.0 + 8.0,
                    28.0,
                    Z_LAYER_BASE + i as f32 * Z_TILE_STRIDE
                )
            );
        }
        assert!(spawned[0].2.translation.z < spawned[1].2.translation.z);
        assert!(spawned[1].2.translation.z < spawned[2].2.translation.z);
    }
}
