//! LDtk v1.5.3 (`.ldtk`) loader.
//!
//! Loads single-world projects with embedded levels into a [`WorldMap`], which
//! describes the coordinate system of the result.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use bevy::math::DVec2;
use bevy::prelude::*;

use crate::json::{JsonValue, parse_json};
use crate::tilemap::{
    EntitySpawn, FieldValue, MAX_MAP_CELLS, MAX_TILES_PER_LAYER, MAX_VISUAL_LAYERS, MapLoadError,
    RoomBounds, TileKind, TileLayer, TileMap, TilesetRef, TriggerEvent, TriggerZone, VisualTile,
    WorldMap, Z_LAYER_BASE, Z_LAYER_STEP, parse_scene_action, parse_trigger_event,
};

const DESTRUCTIBLE: TileKind = TileKind::Destructible { hp: 3, max_hp: 3 };

/// Largest accepted magnitude of a coordinate or size. Sums of such values
/// cannot overflow, and `f32` holds each of them exactly.
const MAX_COORD: i64 = 1 << 24;

/// Maps `IntGrid` values to collision kinds.
///
/// A value is looked up in `by_value`, then by the lowercased identifier of the
/// value in `by_identifier`, then by number: 1 solid, 2 one-way, 3 ladder,
/// 4 hazard, 5 destructible.
#[derive(Debug, Clone)]
pub struct LdtkMapping {
    pub by_value: HashMap<i64, TileKind>,
    /// Keys must be lowercase.
    pub by_identifier: HashMap<String, TileKind>,
}

impl Default for LdtkMapping {
    fn default() -> Self {
        let by_identifier = [
            ("solid", TileKind::Solid),
            ("oneway", TileKind::OneWay),
            ("one_way", TileKind::OneWay),
            ("ladder", TileKind::Ladder),
            ("hazard", TileKind::Hazard),
            ("spikes", TileKind::Hazard),
            ("destructible", DESTRUCTIBLE),
            ("breakable", DESTRUCTIBLE),
        ]
        .into_iter()
        .map(|(name, kind)| (name.to_owned(), kind))
        .collect();
        Self {
            by_value: HashMap::new(),
            by_identifier,
        }
    }
}

/// Reads and parses a `.ldtk` file. Tileset paths are resolved against its
/// directory.
pub fn load_ldtk(path: &Path, mapping: &LdtkMapping) -> Result<WorldMap, MapLoadError> {
    let json = std::fs::read_to_string(path)
        .map_err(|err| MapLoadError::Io(format!("{}: {err}", path.display())))?;
    parse_ldtk_str(&json, path.parent().unwrap_or(Path::new("")), mapping)
}

/// Parses a `.ldtk` document whose relative paths start at `source_dir`.
pub fn parse_ldtk_str(
    json: &str,
    source_dir: &Path,
    mapping: &LdtkMapping,
) -> Result<WorldMap, MapLoadError> {
    let root = parse_json(json).map_err(MapLoadError::Json)?;
    check_features(&root)?;
    let mut levels = read_levels(&root)?;
    let tile_size = read_tile_size(&root, &levels)?;
    let world = normalize_levels(&mut levels, tile_size)?;
    let layer_defs = read_layer_defs(&root)?;
    let tilesets = read_tilesets(&root)?;

    let mut builder = Builder {
        mapping,
        tile_size,
        world_height: world.height,
        visuals: vec![None; layer_defs.len()],
        layer_defs,
        tilesets,
        tilemap: TileMap::new(world.cols, world.rows, tile_size as f32),
        entities: Vec::new(),
        triggers: Vec::new(),
        ids: HashSet::new(),
    };
    let mut rooms = Vec::with_capacity(levels.len());
    for level in &levels {
        let min = builder.to_world(DVec2::new(level.x as f64, (level.y + level.height) as f64));
        rooms.push(RoomBounds {
            id: level.name.to_owned(),
            min,
            max: min + Vec2::new(level.width as f32, level.height as f32),
        });
        builder.add_level(level)?;
    }

    let layers = order_layers(builder.visuals)?;
    Ok(WorldMap {
        tile_size: tile_size as f32,
        tilemap: builder.tilemap,
        rooms,
        layers,
        tilesets: builder.tilesets.into_iter().map(|(_, t)| t).collect(),
        entities: builder.entities,
        triggers: builder.triggers,
        source_dir: source_dir.to_path_buf(),
        dependencies: Vec::new(),
    })
}

/// A level; `x` and `y` are its top-left corner in editor space (Y down).
struct Level<'a> {
    name: &'a str,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    layers: &'a [JsonValue],
}

/// Extent of the box around all levels.
struct WorldSize {
    cols: usize,
    rows: usize,
    /// In pixels.
    height: i64,
}

struct LayerDef<'a> {
    uid: i64,
    name: &'a str,
    /// Whether the tiles are generated from an `IntGrid` layer.
    auto_source: bool,
    value_names: HashMap<i64, &'a str>,
}

fn check_features(root: &JsonValue) -> Result<(), MapLoadError> {
    if !string(root, "jsonVersion")?.starts_with("1.") {
        return Err(MapLoadError::UnsupportedFeature("ldtk_schema_version"));
    }
    if flag(root, "externalLevels", false)? {
        return Err(MapLoadError::UnsupportedFeature("external_levels"));
    }
    if optional(root, "worlds").is_some() && !array(root, "worlds")?.is_empty() {
        return Err(MapLoadError::UnsupportedFeature("multi_worlds"));
    }
    Ok(())
}

/// Reads the levels and places them according to the world layout.
fn read_levels(root: &JsonValue) -> Result<Vec<Level<'_>>, MapLoadError> {
    let raw_levels = array(root, "levels")?;
    if raw_levels.is_empty() {
        return Err(dimensions("the project has no levels"));
    }
    let layout = string(root, "worldLayout")?;
    // Linear layouts do not store positions: levels follow each other.
    let mut next = 0;
    raw_levels
        .iter()
        .map(|raw| {
            let width = int(raw, "pxWid")?;
            let height = int(raw, "pxHei")?;
            let (x, y) = match layout {
                "Free" | "GridVania" => (int(raw, "worldX")?, int(raw, "worldY")?),
                "LinearHorizontal" => {
                    next += width;
                    (next - width, 0)
                }
                "LinearVertical" => {
                    next += height;
                    (0, next - height)
                }
                _ => return Err(MapLoadError::UnsupportedFeature("world_layout")),
            };
            Ok(Level {
                name: string(raw, "identifier")?,
                x,
                y,
                width,
                height,
                layers: array(raw, "layerInstances")?,
            })
        })
        .collect()
}

fn read_tile_size(root: &JsonValue, levels: &[Level]) -> Result<i64, MapLoadError> {
    let tile_size = match optional(root, "defaultGridSize") {
        Some(value) => coord(value, "defaultGridSize")?,
        None => {
            let int_grid = levels
                .iter()
                .flat_map(|level| level.layers)
                .find(|layer| layer.get("__type").and_then(JsonValue::as_str) == Some("IntGrid"))
                .ok_or_else(|| MapLoadError::MissingField("defaultGridSize".to_owned()))?;
            int(int_grid, "__gridSize")?
        }
    };
    if tile_size <= 0 {
        return Err(dimensions(format!("tile size {tile_size}")));
    }
    Ok(tile_size)
}

/// Moves the levels so that the box around them starts at the editor origin,
/// and checks that they fit the tile grid and the cell limit.
fn normalize_levels(levels: &mut [Level], tile_size: i64) -> Result<WorldSize, MapLoadError> {
    let min_x = levels.iter().map(|l| l.x).min().unwrap_or_default();
    let min_y = levels.iter().map(|l| l.y).min().unwrap_or_default();
    let (mut width, mut height) = (0, 0);
    for level in levels {
        level.x -= min_x;
        level.y -= min_y;
        let aligned = [level.x, level.y, level.width, level.height]
            .iter()
            .all(|v| v % tile_size == 0);
        if level.width <= 0 || level.height <= 0 || !aligned {
            return Err(dimensions(format!(
                "level {:?} does not fit the {tile_size} px grid",
                level.name
            )));
        }
        width = width.max(level.x + level.width);
        height = height.max(level.y + level.height);
    }
    let cols = (width / tile_size) as usize;
    let rows = (height / tile_size) as usize;
    if cols
        .checked_mul(rows)
        .is_none_or(|cells| cells > MAX_MAP_CELLS)
    {
        return Err(dimensions(format!("{cols} x {rows} cells")));
    }
    Ok(WorldSize { cols, rows, height })
}

fn read_layer_defs(root: &JsonValue) -> Result<Vec<LayerDef<'_>>, MapLoadError> {
    array(required(root, "defs")?, "layers")?
        .iter()
        .map(|def| {
            let mut value_names = HashMap::new();
            if optional(def, "intGridValues").is_some() {
                for entry in array(def, "intGridValues")? {
                    if optional(entry, "identifier").is_some() {
                        value_names.insert(int(entry, "value")?, string(entry, "identifier")?);
                    }
                }
            }
            Ok(LayerDef {
                uid: int(def, "uid")?,
                name: string(def, "identifier")?,
                auto_source: optional(def, "autoSourceLayerDefUid").is_some(),
                value_names,
            })
        })
        .collect()
}

/// Reads the tilesets that have an image, each with its definition uid.
fn read_tilesets(root: &JsonValue) -> Result<Vec<(i64, TilesetRef)>, MapLoadError> {
    let mut tilesets = Vec::new();
    for def in array(required(root, "defs")?, "tilesets")? {
        // The built-in icon atlas has no image file.
        if optional(def, "relPath").is_none() || string(def, "relPath")?.is_empty() {
            continue;
        }
        let tile_size = unsigned(def, "tileGridSize")?;
        let columns = unsigned(def, "__cWid")?;
        let tile_count = columns
            .checked_mul(unsigned(def, "__cHei")?)
            .filter(|_| tile_size > 0)
            .ok_or_else(|| dimensions("tileset grid"))?;
        let tileset = TilesetRef {
            id: string(def, "identifier")?.to_owned(),
            rel_path: PathBuf::from(string(def, "relPath")?),
            tile_size: UVec2::splat(tile_size),
            columns,
            tile_count,
            margin: unsigned(def, "padding")?,
            spacing: unsigned(def, "spacing")?,
            image_size: UVec2::new(unsigned(def, "pxWid")?, unsigned(def, "pxHei")?),
        };
        tilesets.push((int(def, "uid")?, tileset));
    }
    Ok(tilesets)
}

/// Accumulates the content of all levels into one map.
struct Builder<'a> {
    mapping: &'a LdtkMapping,
    tile_size: i64,
    world_height: i64,
    layer_defs: Vec<LayerDef<'a>>,
    tilesets: Vec<(i64, TilesetRef)>,
    /// Merged visual layers, indexed like `layer_defs`.
    visuals: Vec<Option<TileLayer>>,
    tilemap: TileMap,
    entities: Vec<EntitySpawn>,
    triggers: Vec<TriggerZone>,
    /// Ids taken by entities and triggers.
    ids: HashSet<String>,
}

impl Builder<'_> {
    /// Converts an editor position (Y down) to world space (Y up).
    fn to_world(&self, editor: DVec2) -> Vec2 {
        DVec2::new(editor.x, self.world_height as f64 - editor.y).as_vec2()
    }

    fn add_level(&mut self, level: &Level) -> Result<(), MapLoadError> {
        let mut layers = Vec::with_capacity(level.layers.len());
        for layer in level.layers {
            let uid = int(layer, "layerDefUid")?;
            let def = self
                .layer_defs
                .iter()
                .position(|def| def.uid == uid)
                .ok_or_else(|| MapLoadError::InvalidReference(format!("layer definition {uid}")))?;
            layers.push((def, layer));
        }
        // Definitions are listed front to back; process the back ones first.
        layers.sort_by_key(|&(def, _)| std::cmp::Reverse(def));

        for (def, layer) in layers {
            match string(layer, "__type")? {
                "IntGrid" => {
                    self.add_collision(level, def, layer)?;
                    self.add_tiles(level, def, layer, "autoLayerTiles", true)?;
                }
                "AutoLayer" => self.add_tiles(level, def, layer, "autoLayerTiles", false)?,
                "Tiles" => self.add_tiles(level, def, layer, "gridTiles", false)?,
                "Entities" => self.add_entities(level, layer)?,
                other => {
                    return Err(MapLoadError::InvalidType(format!("layer type {other:?}")));
                }
            }
        }
        Ok(())
    }

    /// Writes the non-zero values of an `IntGrid` layer into the tile map.
    fn add_collision(
        &mut self,
        level: &Level,
        def: usize,
        layer: &JsonValue,
    ) -> Result<(), MapLoadError> {
        if int(layer, "__gridSize")? != self.tile_size {
            return Err(MapLoadError::UnsupportedFeature(
                "mismatched_collision_grid",
            ));
        }
        if layer_offset(layer)? != [0, 0] {
            return Err(MapLoadError::UnsupportedFeature("offset_collision_layer"));
        }
        let cols = unsigned(layer, "__cWid")? as usize;
        let rows = unsigned(layer, "__cHei")? as usize;
        let values = array(layer, "intGridCsv")?;
        let fits = cols <= (level.width / self.tile_size) as usize
            && rows <= (level.height / self.tile_size) as usize;
        if !fits || values.len() != cols * rows {
            return Err(dimensions(format!(
                "IntGrid of level {:?}: {cols} x {rows} cells, {} values",
                level.name,
                values.len()
            )));
        }

        let left = (level.x / self.tile_size) as usize;
        let top = ((self.world_height - level.y) / self.tile_size) as usize;
        // Resolved once per value, so that an unknown one is reported once.
        let mut kinds = HashMap::new();
        for (i, value) in values.iter().enumerate() {
            let value = value
                .as_i64()
                .ok_or_else(|| MapLoadError::InvalidType("intGridCsv".to_owned()))?;
            if value == 0 {
                continue;
            }
            let kind = *kinds
                .entry(value)
                .or_insert_with(|| collision_kind(self.mapping, &self.layer_defs[def], value));
            // Values run from the top row down.
            self.tilemap.set(left + i % cols, top - 1 - i / cols, kind);
        }
        Ok(())
    }

    /// Appends the tiles of a visible layer to its merged visual layer.
    fn add_tiles(
        &mut self,
        level: &Level,
        def: usize,
        layer: &JsonValue,
        key: &str,
        from_int_grid: bool,
    ) -> Result<(), MapLoadError> {
        if !flag(layer, "visible", true)? {
            return Ok(());
        }
        let tiles = array(layer, key)?;
        if tiles.is_empty() {
            return Ok(());
        }
        let LayerDef {
            name, auto_source, ..
        } = self.layer_defs[def];
        let uid = optional(layer, "__tilesetDefUid")
            .map(|uid| coord(uid, "__tilesetDefUid"))
            .transpose()?;
        let Some((_, tileset)) = self.tilesets.iter().find(|(id, _)| Some(*id) == uid) else {
            warn!("skipping tiles of layer {name:?}: no tileset image for {uid:?}");
            return Ok(());
        };

        let [offset_x, offset_y] = layer_offset(layer)?;
        let linked = auto_source
            && int(layer, "__gridSize")? == self.tile_size
            && [offset_x, offset_y] == [0, 0];
        let synced = from_int_grid
            || linked
            || name.eq_ignore_ascii_case("Foreground")
            || name.eq_ignore_ascii_case("Destructible");
        let opacity = number(layer, "__opacity", 1.0)? as f32;
        let merged = self.visuals[def].get_or_insert_with(|| TileLayer {
            name: name.to_owned(),
            z_order: Z_LAYER_BASE,
            opacity,
            collision_synced: true,
            tiles: Vec::new(),
        });
        merged.collision_synced &= synced;
        if merged.tiles.len() + tiles.len() > MAX_TILES_PER_LAYER {
            return Err(dimensions(format!("too many tiles in layer {name:?}")));
        }

        let size = i64::from(tileset.tile_size.x);
        // The cell that contains the tile center, clamped to the map origin.
        let cell = |edge: i64| (2 * edge + size).div_euclid(2 * self.tile_size).max(0) as usize;
        for tile in tiles {
            let [x, y] = pair(tile, "px")?;
            let [src_x, src_y] = pair(tile, "src")?;
            let (Ok(src_x), Ok(src_y)) = (u32::try_from(src_x), u32::try_from(src_y)) else {
                return Err(dimensions("negative tile source position"));
            };
            let left = level.x + offset_x + x;
            let bottom = self.world_height - (level.y + offset_y + y + size);
            let flips = int_or(tile, "f", 0)?;
            merged.tiles.push(VisualTile {
                col: cell(left),
                row: cell(bottom),
                world_pos: Vec2::new(left as f32, bottom as f32),
                tileset_id: tileset.id.clone(),
                src_px: UVec2::new(src_x, src_y),
                src_size: tileset.tile_size,
                flip_x: flips & 1 != 0,
                flip_y: flips & 2 != 0,
                alpha: number(tile, "a", 1.0)? as f32,
            });
        }
        Ok(())
    }

    fn add_entities(&mut self, level: &Level, layer: &JsonValue) -> Result<(), MapLoadError> {
        let [offset_x, offset_y] = layer_offset(layer)?;
        let origin = DVec2::new((level.x + offset_x) as f64, (level.y + offset_y) as f64);
        let grid = int(layer, "__gridSize")?;
        for entity in array(layer, "entityInstances")? {
            self.add_entity(entity, origin, grid)?;
        }
        Ok(())
    }

    /// Adds an entity or a trigger. `origin` is the editor position of its layer.
    fn add_entity(
        &mut self,
        entity: &JsonValue,
        origin: DVec2,
        grid: i64,
    ) -> Result<(), MapLoadError> {
        let kind = string(entity, "__identifier")?;
        let [x, y] = pair(entity, "px")?;
        let width = int(entity, "width")? as f64;
        let height = int(entity, "height")? as f64;
        let [pivot_x, pivot_y] = pivot(entity)?;
        let bottom_center = DVec2::new(
            x as f64 + (0.5 - pivot_x) * width,
            y as f64 + (1.0 - pivot_y) * height,
        );
        let pos = self.to_world(origin + bottom_center);
        let size = DVec2::new(width, height).as_vec2();

        let mut fields = HashMap::new();
        for field in array(entity, "fieldInstances")? {
            let name = string(field, "__identifier")?;
            let declared = string(field, "__type")?;
            let Some(value) = optional(field, "__value") else {
                continue;
            };
            let Some((scalar, is_array)) = field_type(declared) else {
                warn!("skipping field {name:?} of {kind:?}: unsupported type {declared:?}");
                continue;
            };
            let decode = |value: &JsonValue| {
                self.scalar_value(scalar, value, origin, grid)?
                    .ok_or_else(|| MapLoadError::InvalidType(format!("field {name:?}")))
            };
            let value = if is_array {
                let items = value
                    .as_array()
                    .ok_or_else(|| MapLoadError::InvalidType(format!("field {name:?}")))?;
                let items = items.iter().filter(|item| !item.is_null()).map(decode);
                FieldValue::Array(items.collect::<Result<_, _>>()?)
            } else {
                decode(value)?
            };
            fields.insert(name.to_owned(), value);
        }

        let id = match fields.get("id") {
            Some(FieldValue::String(id)) if !id.is_empty() => id.clone(),
            _ => string(entity, "iid")?.to_owned(),
        };
        if !self.ids.insert(id.clone()) {
            return Err(MapLoadError::DuplicateEntityId(id));
        }
        if matches!(kind, "Trigger" | "TriggerVolume") {
            self.triggers.push(trigger_zone(id, pos, size, &fields)?);
        } else {
            self.entities.push(EntitySpawn {
                id,
                kind: kind.to_owned(),
                pos,
                size,
                fields,
            });
        }
        Ok(())
    }

    /// Returns `None` when `value` does not match `scalar`.
    fn scalar_value(
        &self,
        scalar: ScalarType,
        value: &JsonValue,
        origin: DVec2,
        grid: i64,
    ) -> Result<Option<FieldValue>, MapLoadError> {
        Ok(match scalar {
            ScalarType::Int => value.as_i64().map(FieldValue::Int),
            ScalarType::Float => value.as_f64().map(FieldValue::Float),
            ScalarType::Bool => value.as_bool().map(FieldValue::Bool),
            ScalarType::String => value.as_str().map(|s| FieldValue::String(s.to_owned())),
            ScalarType::Point => {
                let cell = DVec2::new(int(value, "cx")? as f64, int(value, "cy")? as f64);
                let center = origin + (cell + 0.5) * grid as f64;
                Some(FieldValue::Point(self.to_world(center)))
            }
        })
    }
}

#[derive(Clone, Copy)]
enum ScalarType {
    Int,
    Float,
    Bool,
    String,
    Point,
}

/// Parses `__type` into the item type and whether it is an array.
fn field_type(declared: &str) -> Option<(ScalarType, bool)> {
    let item = declared
        .strip_prefix("Array<")
        .and_then(|rest| rest.strip_suffix('>'));
    let scalar = match item.unwrap_or(declared) {
        "Int" => ScalarType::Int,
        "Float" => ScalarType::Float,
        "Bool" => ScalarType::Bool,
        "String" => ScalarType::String,
        "Point" => ScalarType::Point,
        name if name.starts_with("LocalEnum.") => ScalarType::String,
        _ => return None,
    };
    Some((scalar, item.is_some()))
}

/// Builds a trigger from the `event`, `actions` and `once` fields of an entity.
fn trigger_zone(
    id: String,
    pos: Vec2,
    size: Vec2,
    fields: &HashMap<String, FieldValue>,
) -> Result<TriggerZone, MapLoadError> {
    let invalid =
        |field: &str| MapLoadError::InvalidType(format!("trigger {id:?} field {field:?}"));
    let event = match fields.get("event") {
        None => TriggerEvent::OnEnter,
        Some(FieldValue::String(raw)) => {
            parse_trigger_event(raw).ok_or_else(|| invalid("event"))?
        }
        Some(_) => return Err(invalid("event")),
    };
    let actions = match fields.get("actions") {
        None => Vec::new(),
        Some(FieldValue::String(raw)) => raw
            .split(';')
            .map(str::trim)
            .filter(|action| !action.is_empty())
            .filter_map(parse_scene_action)
            .collect(),
        Some(FieldValue::Array(items)) => {
            let mut actions = Vec::with_capacity(items.len());
            for item in items {
                let FieldValue::String(raw) = item else {
                    return Err(invalid("actions"));
                };
                actions.extend(parse_scene_action(raw));
            }
            actions
        }
        Some(_) => return Err(invalid("actions")),
    };
    let once = match fields.get("once") {
        None => true,
        Some(&FieldValue::Bool(once)) => once,
        Some(_) => return Err(invalid("once")),
    };
    let min = pos - Vec2::new(size.x * 0.5, 0.0);
    Ok(TriggerZone {
        id,
        min,
        max: min + size,
        event,
        actions,
        once,
    })
}

fn collision_kind(mapping: &LdtkMapping, def: &LayerDef, value: i64) -> TileKind {
    let by_name = || {
        let name = def.value_names.get(&value)?.to_ascii_lowercase();
        mapping.by_identifier.get(&name)
    };
    if let Some(&kind) = mapping.by_value.get(&value).or_else(by_name) {
        return kind;
    }
    match value {
        1 => TileKind::Solid,
        2 => TileKind::OneWay,
        3 => TileKind::Ladder,
        4 => TileKind::Hazard,
        5 => DESTRUCTIBLE,
        _ => {
            warn!("IntGrid value {value} of layer {:?} is unmapped", def.name);
            TileKind::Empty
        }
    }
}

/// Orders the merged layers back to front and assigns their `z_order`.
fn order_layers(visuals: Vec<Option<TileLayer>>) -> Result<Vec<TileLayer>, MapLoadError> {
    let mut layers: Vec<TileLayer> = visuals.into_iter().rev().flatten().collect();
    if layers.len() > MAX_VISUAL_LAYERS {
        return Err(dimensions(format!("{} visual layers", layers.len())));
    }
    for (i, layer) in layers.iter_mut().enumerate() {
        layer.z_order = Z_LAYER_BASE + i as f32 * Z_LAYER_STEP;
    }
    Ok(layers)
}

fn dimensions(what: impl Into<String>) -> MapLoadError {
    MapLoadError::InvalidDimensions(what.into())
}

/// Returns the member unless it is missing or `null`.
fn optional<'a>(object: &'a JsonValue, key: &str) -> Option<&'a JsonValue> {
    object.get(key).filter(|value| !value.is_null())
}

fn required<'a>(object: &'a JsonValue, key: &str) -> Result<&'a JsonValue, MapLoadError> {
    optional(object, key).ok_or_else(|| MapLoadError::MissingField(key.to_owned()))
}

fn typed<T>(value: Option<T>, what: &str) -> Result<T, MapLoadError> {
    value.ok_or_else(|| MapLoadError::InvalidType(what.to_owned()))
}

fn string<'a>(object: &'a JsonValue, key: &str) -> Result<&'a str, MapLoadError> {
    typed(required(object, key)?.as_str(), key)
}

fn array<'a>(object: &'a JsonValue, key: &str) -> Result<&'a [JsonValue], MapLoadError> {
    typed(required(object, key)?.as_array(), key)
}

fn flag(object: &JsonValue, key: &str, default: bool) -> Result<bool, MapLoadError> {
    optional(object, key).map_or(Ok(default), |value| typed(value.as_bool(), key))
}

fn number(object: &JsonValue, key: &str, default: f64) -> Result<f64, MapLoadError> {
    optional(object, key).map_or(Ok(default), |value| typed(value.as_f64(), key))
}

/// An integer coordinate or size within [`MAX_COORD`].
fn coord(value: &JsonValue, what: &str) -> Result<i64, MapLoadError> {
    let value = typed(value.as_i64(), what)?;
    if !(-MAX_COORD..=MAX_COORD).contains(&value) {
        return Err(dimensions(format!("{what} = {value}")));
    }
    Ok(value)
}

fn int(object: &JsonValue, key: &str) -> Result<i64, MapLoadError> {
    coord(required(object, key)?, key)
}

fn int_or(object: &JsonValue, key: &str, default: i64) -> Result<i64, MapLoadError> {
    optional(object, key).map_or(Ok(default), |value| coord(value, key))
}

fn unsigned(object: &JsonValue, key: &str) -> Result<u32, MapLoadError> {
    let value = int(object, key)?;
    u32::try_from(value).map_err(|_| dimensions(format!("{key} = {value}")))
}

fn pair(object: &JsonValue, key: &str) -> Result<[i64; 2], MapLoadError> {
    match array(object, key)? {
        [x, y] => Ok([coord(x, key)?, coord(y, key)?]),
        _ => Err(MapLoadError::InvalidType(key.to_owned())),
    }
}

fn pivot(entity: &JsonValue) -> Result<[f64; 2], MapLoadError> {
    match array(entity, "__pivot")? {
        [x, y] => Ok([typed(x.as_f64(), "__pivot")?, typed(y.as_f64(), "__pivot")?]),
        _ => Err(MapLoadError::InvalidType("__pivot".to_owned())),
    }
}

fn layer_offset(layer: &JsonValue) -> Result<[i64; 2], MapLoadError> {
    Ok([
        int_or(layer, "__pxTotalOffsetX", 0)?,
        int_or(layer, "__pxTotalOffsetY", 0)?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tilemap::{CameraModePreset, SceneAction};

    // Fixture builders. The parser keeps the last duplicate key, so `extra`
    // members override the defaults written before them.

    fn project(extra: &str, layer_defs: &[String], levels: &[String]) -> String {
        format!(
            r#"{{"jsonVersion":"1.5.3","externalLevels":false,"worlds":[],
                "worldLayout":"Free","defaultGridSize":16,
                "defs":{{"layers":[{}],"tilesets":[
                    {{"uid":100,"identifier":"Icons","relPath":null}},
                    {{"uid":101,"identifier":"Blank","relPath":""}},
                    {{"uid":10,"identifier":"Terrain","relPath":"art/terrain.png",
                      "pxWid":64,"pxHei":32,"tileGridSize":16,"spacing":2,"padding":1,
                      "__cWid":4,"__cHei":2}}]}},
                "levels":[{}]{extra}}}"#,
            layer_defs.join(","),
            levels.join(","),
        )
    }

    fn layer_def(uid: i64, name: &str, kind: &str, extra: &str) -> String {
        format!(r#"{{"uid":{uid},"identifier":"{name}","__type":"{kind}"{extra}}}"#)
    }

    fn level(name: &str, pos: (i64, i64), size: (i64, i64), layers: &[String]) -> String {
        format!(
            r#"{{"identifier":"{name}","worldX":{},"worldY":{},"pxWid":{},"pxHei":{},
                "layerInstances":[{}]}}"#,
            pos.0,
            pos.1,
            size.0,
            size.1,
            layers.join(","),
        )
    }

    fn layer(uid: i64, kind: &str, extra: &str) -> String {
        format!(
            r#"{{"layerDefUid":{uid},"__type":"{kind}","__gridSize":16,"__opacity":1,
                "visible":true,"__pxTotalOffsetX":0,"__pxTotalOffsetY":0,
                "__tilesetDefUid":10,"intGridCsv":[],"autoLayerTiles":[],"gridTiles":[],
                "entityInstances":[]{extra}}}"#
        )
    }

    fn int_grid(uid: i64, cells: (i64, i64), csv: &[i64], extra: &str) -> String {
        let csv: Vec<String> = csv.iter().map(i64::to_string).collect();
        layer(
            uid,
            "IntGrid",
            &format!(
                r#","__cWid":{},"__cHei":{},"intGridCsv":[{}]{extra}"#,
                cells.0,
                cells.1,
                csv.join(","),
            ),
        )
    }

    fn tile(px: (i64, i64), extra: &str) -> String {
        format!(r#"{{"px":[{},{}],"src":[16,0],"f":0{extra}}}"#, px.0, px.1)
    }

    fn tiles_layer(uid: i64, tiles: &[String], extra: &str) -> String {
        layer(
            uid,
            "Tiles",
            &format!(r#","gridTiles":[{}]{extra}"#, tiles.join(",")),
        )
    }

    fn entities_layer(uid: i64, entities: &[String], extra: &str) -> String {
        layer(
            uid,
            "Entities",
            &format!(r#","entityInstances":[{}]{extra}"#, entities.join(",")),
        )
    }

    fn entity(kind: &str, iid: &str, fields: &[String]) -> String {
        format!(
            r#"{{"__identifier":"{kind}","iid":"{iid}","__pivot":[0.5,1],"px":[16,32],
                "width":16,"height":24,"fieldInstances":[{}]}}"#,
            fields.join(",")
        )
    }

    fn field(name: &str, kind: &str, value: &str) -> String {
        format!(r#"{{"__identifier":"{name}","__type":"{kind}","__value":{value}}}"#)
    }

    /// A 32x32 px project with the given layers in one level at the origin.
    fn one_level(layer_defs: &[String], layers: &[String]) -> String {
        project("", layer_defs, &[level("Room", (0, 0), (32, 32), layers)])
    }

    fn collision_def(uid: i64) -> String {
        layer_def(uid, &format!("Collision{uid}"), "IntGrid", "")
    }

    fn try_parse(json: &str) -> Result<WorldMap, MapLoadError> {
        parse_ldtk_str(json, Path::new("maps"), &LdtkMapping::default())
    }

    fn parse(json: &str) -> WorldMap {
        try_parse(json).unwrap_or_else(|e| panic!("{e}"))
    }

    fn error(json: &str) -> MapLoadError {
        try_parse(json).expect_err("the map must be rejected")
    }

    fn assert_invalid_dimensions(json: &str) {
        let err = error(json);
        assert!(matches!(err, MapLoadError::InvalidDimensions(_)), "{err}");
    }

    /// Cells as rows of the editor view: top row first.
    fn rows(map: &WorldMap) -> Vec<Vec<TileKind>> {
        map.tilemap
            .cells
            .chunks(map.tilemap.width)
            .rev()
            .map(<[TileKind]>::to_vec)
            .collect()
    }

    fn positions(layer: &TileLayer) -> Vec<Vec2> {
        layer.tiles.iter().map(|t| t.world_pos).collect()
    }

    const E: TileKind = TileKind::Empty;
    const S: TileKind = TileKind::Solid;
    const O: TileKind = TileKind::OneWay;
    const L: TileKind = TileKind::Ladder;
    const H: TileKind = TileKind::Hazard;
    const D: TileKind = TileKind::Destructible { hp: 3, max_hp: 3 };

    #[test]
    fn default_mapping_has_semantic_names_and_no_numeric_overrides() {
        let mapping = LdtkMapping::default();
        assert!(mapping.by_value.is_empty());
        let expected = [
            ("solid", S),
            ("oneway", O),
            ("one_way", O),
            ("ladder", L),
            ("hazard", H),
            ("spikes", H),
            ("destructible", D),
            ("breakable", D),
        ];
        assert_eq!(mapping.by_identifier.len(), expected.len());
        for (name, kind) in expected {
            assert_eq!(mapping.by_identifier.get(name), Some(&kind), "{name}");
        }
    }

    #[test]
    fn normalizes_negative_world_coordinates_to_a_y_up_origin() {
        // `Low` is left of and below `High`.
        let json = project(
            "",
            &[collision_def(1)],
            &[
                level(
                    "High",
                    (0, -32),
                    (32, 16),
                    &[int_grid(1, (2, 1), &[1, 0], "")],
                ),
                level(
                    "Low",
                    (-32, -16),
                    (32, 16),
                    &[int_grid(1, (2, 1), &[0, 2], "")],
                ),
            ],
        );
        let map = parse(&json);
        assert_eq!(map.tile_size, 16.0);
        assert_eq!((map.tilemap.width, map.tilemap.height), (4, 2));
        assert_eq!(rows(&map), [[E, E, S, E], [E, O, E, E]]);

        let rooms: Vec<_> = map
            .rooms
            .iter()
            .map(|r| (r.id.as_str(), r.min, r.max))
            .collect();
        assert_eq!(
            rooms,
            [
                ("High", Vec2::new(32.0, 16.0), Vec2::new(64.0, 32.0)),
                ("Low", Vec2::new(0.0, 0.0), Vec2::new(32.0, 16.0)),
            ]
        );
        assert_eq!(map.source_dir, PathBuf::from("maps"));
        assert!(map.dependencies.is_empty());
    }

    #[test]
    fn linear_layouts_stack_levels_and_ignore_world_positions() {
        for (layout, size, expected) in [
            // The first level of a vertical stack is the top one.
            (
                "LinearHorizontal",
                (5, 1),
                [Vec2::new(0.0, 0.0), Vec2::new(32.0, 0.0)],
            ),
            (
                "LinearVertical",
                (3, 2),
                [Vec2::new(0.0, 16.0), Vec2::new(0.0, 0.0)],
            ),
        ] {
            let json = project(
                &format!(r#","worldLayout":"{layout}""#),
                &[],
                &[
                    level("A", (-1, -1), (32, 16), &[]),
                    level("B", (-1, -1), (48, 16), &[]),
                ],
            );
            let map = parse(&json);
            assert_eq!((map.tilemap.width, map.tilemap.height), size, "{layout}");
            let mins: Vec<Vec2> = map.rooms.iter().map(|r| r.min).collect();
            assert_eq!(mins, expected, "{layout}");
        }
    }

    #[test]
    fn merges_visual_layers_across_levels_back_to_front() {
        // LDtk lists the front layer first.
        let defs = [
            layer_def(3, "Front", "Tiles", ""),
            layer_def(2, "Unused", "Tiles", ""),
            layer_def(1, "Back", "Tiles", ""),
        ];
        let layers = [
            tiles_layer(3, &[tile((0, 0), "")], ""),
            tiles_layer(2, &[], ""),
            tiles_layer(1, &[tile((16, 0), "")], ""),
        ];
        let json = project(
            "",
            &defs,
            &[
                level("A", (0, 0), (32, 16), &layers),
                level("B", (32, 0), (32, 16), &layers),
            ],
        );
        let map = parse(&json);
        let names: Vec<_> = map
            .layers
            .iter()
            .map(|l| (l.name.as_str(), l.z_order))
            .collect();
        assert_eq!(
            names,
            [
                ("Back", Z_LAYER_BASE),
                ("Front", Z_LAYER_BASE + Z_LAYER_STEP)
            ]
        );
        assert_eq!(
            positions(&map.layers[0]),
            [Vec2::new(16.0, 0.0), Vec2::new(48.0, 0.0)]
        );
        let cells: Vec<_> = map.layers[1].tiles.iter().map(|t| (t.col, t.row)).collect();
        assert_eq!(cells, [(0, 0), (2, 0)]);
    }

    #[test]
    fn reads_tile_source_flips_alpha_offset_and_tileset() {
        let tiles = [
            tile((0, 0), r#","f":0"#),
            tile((16, 0), r#","f":1,"a":0.25"#),
            tile((0, 16), r#","f":2"#),
            tile((16, 16), r#","f":3"#),
        ];
        let offset = r#","__opacity":0.5,"__pxTotalOffsetX":3,"__pxTotalOffsetY":-5"#;
        let map = parse(&one_level(
            &[layer_def(1, "Decor", "Tiles", "")],
            &[tiles_layer(1, &tiles, offset)],
        ));

        let layer = &map.layers[0];
        assert_eq!(layer.opacity, 0.5);
        let decoded: Vec<_> = layer
            .tiles
            .iter()
            .map(|t| (t.world_pos, t.flip_x, t.flip_y, t.alpha, (t.col, t.row)))
            .collect();
        assert_eq!(
            decoded,
            [
                (Vec2::new(3.0, 21.0), false, false, 1.0, (0, 1)),
                (Vec2::new(19.0, 21.0), true, false, 0.25, (1, 1)),
                (Vec2::new(3.0, 5.0), false, true, 1.0, (0, 0)),
                (Vec2::new(19.0, 5.0), true, true, 1.0, (1, 0)),
            ]
        );
        assert_eq!(layer.tiles[0].tileset_id, "Terrain");
        assert_eq!(layer.tiles[0].src_px, UVec2::new(16, 0));
        assert_eq!(layer.tiles[0].src_size, UVec2::splat(16));

        assert_eq!(map.tilesets.len(), 1, "icon tilesets are skipped");
        let tileset = &map.tilesets[0];
        assert_eq!(tileset.id, "Terrain");
        assert_eq!(tileset.rel_path, PathBuf::from("art/terrain.png"));
        assert_eq!(tileset.tile_size, UVec2::splat(16));
        assert_eq!((tileset.columns, tileset.tile_count), (4, 8));
        assert_eq!((tileset.margin, tileset.spacing), (1, 2));
        assert_eq!(tileset.image_size, UVec2::new(64, 32));
    }

    #[test]
    fn skips_tiles_whose_tileset_has_no_image() {
        for uid in ["100", "101", "999", "null"] {
            let map = parse(&one_level(
                &[layer_def(1, "Decor", "Tiles", "")],
                &[tiles_layer(
                    1,
                    &[tile((0, 0), "")],
                    &format!(r#","__tilesetDefUid":{uid}"#),
                )],
            ));
            assert!(map.layers.is_empty(), "{uid}");
        }
    }

    #[test]
    fn hidden_layers_keep_collision_but_not_visuals() {
        let hidden = r#","visible":false"#;
        let auto = format!(r#","autoLayerTiles":[{}]{hidden}"#, tile((0, 0), ""));
        let map = parse(&one_level(
            &[layer_def(2, "Decor", "Tiles", ""), collision_def(1)],
            &[
                tiles_layer(2, &[tile((0, 0), "")], hidden),
                int_grid(1, (2, 2), &[0, 0, 1, 1], &auto),
            ],
        ));
        assert!(map.layers.is_empty());
        assert_eq!(rows(&map), [[E, E], [S, S]]);
    }

    #[test]
    fn int_grid_with_auto_tiles_yields_collision_and_synced_visuals() {
        let auto = format!(r#","autoLayerTiles":[{}]"#, tile((16, 16), ""));
        let map = parse(&one_level(
            &[collision_def(1)],
            &[int_grid(1, (2, 2), &[0, 0, 0, 1], &auto)],
        ));
        assert_eq!(rows(&map), [[E, E], [E, S]]);
        assert_eq!(map.layers.len(), 1);
        assert_eq!(map.layers[0].name, "Collision1");
        assert!(map.layers[0].collision_synced);
        assert_eq!(positions(&map.layers[0]), [Vec2::new(16.0, 0.0)]);
    }

    #[test]
    fn marks_layers_synced_by_name_or_auto_source() {
        let linked = r#","autoSourceLayerDefUid":1"#;
        for (name, def_extra, layer_extra, expected) in [
            ("Decor", "", "", false),
            ("foreGround", "", "", true),
            ("DESTRUCTIBLE", "", "", true),
            ("Foreground", "", r#","__pxTotalOffsetX":4"#, true),
            ("Decor", linked, "", true),
            ("Decor", linked, r#","__pxTotalOffsetY":4"#, false),
            ("Decor", linked, r#","__gridSize":8"#, false),
        ] {
            let auto = format!(r#","autoLayerTiles":[{}]{layer_extra}"#, tile((0, 0), ""));
            let map = parse(&one_level(
                &[layer_def(2, name, "AutoLayer", def_extra), collision_def(1)],
                &[
                    layer(2, "AutoLayer", &auto),
                    int_grid(1, (2, 2), &[0; 4], ""),
                ],
            ));
            assert_eq!(
                map.layers[0].collision_synced, expected,
                "{name} {def_extra} {layer_extra}"
            );
        }
    }

    #[test]
    fn merges_int_grids_back_to_front_with_non_zero_wins() {
        let map = parse(&one_level(
            &[collision_def(2), collision_def(1)],
            &[
                int_grid(2, (2, 2), &[4, 0, 0, 3], ""),
                int_grid(1, (2, 2), &[1, 1, 0, 1], ""),
            ],
        ));
        assert_eq!(rows(&map), [[H, S], [E, L]]);
    }

    #[test]
    fn resolves_int_grid_values_by_override_then_name_then_number() {
        // Value 1 is named "Ladder", value 9 is named "SPIKES".
        let names = r#","intGridValues":[{"value":1,"identifier":"Ladder"},
            {"value":9,"identifier":"SPIKES"},{"value":2,"identifier":null},
            {"value":3,"identifier":"moss"}]"#;
        let json = project(
            "",
            &[layer_def(1, "Collision", "IntGrid", names)],
            &[level(
                "Room",
                (0, 0),
                (112, 16),
                &[int_grid(1, (7, 1), &[1, 9, 2, 3, 4, 5, 8], "")],
            )],
        );
        assert_eq!(rows(&parse(&json)), [[L, H, O, L, H, D, E]]);

        let mut mapping = LdtkMapping::default();
        mapping.by_value.insert(1, H);
        mapping.by_value.insert(8, S);
        mapping.by_identifier.insert("moss".to_owned(), O);
        let map = parse_ldtk_str(&json, Path::new(""), &mapping).unwrap();
        assert_eq!(rows(&map), [[H, H, O, O, H, D, S]]);
    }

    #[test]
    fn places_entities_by_pivot_and_layer_offset() {
        let offset = r#","__pxTotalOffsetX":5,"__pxTotalOffsetY":-3,"__gridSize":8"#;
        let fields = [
            field("dest", "Point", r#"{"cx":2,"cy":1}"#),
            field("path", "Array<Point>", r#"[{"cx":0,"cy":0},null]"#),
        ];
        let entities = [
            entity("Spawn", "a", &fields),
            entity("Prop", "b", &[]).replace(r#""__pivot":[0.5,1]"#, r#""__pivot":[0,0]"#),
        ];
        // The level sits at (64, 16) relative to the world origin.
        let json = project(
            "",
            &[layer_def(1, "Entities", "Entities", "")],
            &[
                level("Origin", (-64, -16), (64, 64), &[]),
                level(
                    "Room",
                    (0, 0),
                    (64, 48),
                    &[entities_layer(1, &entities, offset)],
                ),
            ],
        );
        let map = parse(&json);
        // World height is 64 px.
        let spawn = &map.entities[0];
        assert_eq!((spawn.id.as_str(), spawn.kind.as_str()), ("a", "Spawn"));
        assert_eq!(spawn.pos, Vec2::new(85.0, 19.0));
        assert_eq!(spawn.size, Vec2::new(16.0, 24.0));
        assert_eq!(
            spawn.fields["dest"],
            FieldValue::Point(Vec2::new(89.0, 39.0))
        );
        assert_eq!(
            spawn.fields["path"],
            FieldValue::Array(vec![FieldValue::Point(Vec2::new(73.0, 47.0))])
        );
        // Top-left pivot: bottom-center is half a width right, a height down.
        assert_eq!(map.entities[1].pos, Vec2::new(93.0, -5.0));
    }

    #[test]
    fn decodes_fields_by_declared_type() {
        let fields = [
            field("speed", "Float", "60"),
            field("wait", "Float", "0.5"),
            field("hp", "Int", "7"),
            field("on", "Bool", "false"),
            field("name", "String", r#""lift""#),
            field("mode", "LocalEnum.Mode", r#""Loop""#),
            field("waits", "Array<Float>", "[1,null,2.5]"),
            field("empty", "Array<Int>", "[]"),
            field("unset", "String", "null"),
            field("ref", "EntityRef", r#"{"entityIid":"x"}"#),
            field("tint", "Color", r##""#FF0000""##),
            field("icons", "Array<Tile>", r#"[{"x":0}]"#),
        ];
        let map = parse(&one_level(
            &[layer_def(1, "Entities", "Entities", "")],
            &[entities_layer(1, &[entity("Elevator", "e", &fields)], "")],
        ));
        let text = |s: &str| FieldValue::String(s.to_owned());
        let expected: HashMap<String, FieldValue> = [
            ("speed", FieldValue::Float(60.0)),
            ("wait", FieldValue::Float(0.5)),
            ("hp", FieldValue::Int(7)),
            ("on", FieldValue::Bool(false)),
            ("name", text("lift")),
            ("mode", text("Loop")),
            (
                "waits",
                FieldValue::Array(vec![FieldValue::Float(1.0), FieldValue::Float(2.5)]),
            ),
            ("empty", FieldValue::Array(Vec::new())),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
        assert_eq!(map.entities[0].fields, expected);
    }

    #[test]
    fn rejects_field_values_that_contradict_their_type() {
        for (kind, value) in [
            ("Int", "1.5"),
            ("Float", r#""1""#),
            ("Bool", "0"),
            ("String", "1"),
            ("Point", "[1,2]"),
            ("Array<Int>", "1"),
        ] {
            let json = one_level(
                &[layer_def(1, "Entities", "Entities", "")],
                &[entities_layer(
                    1,
                    &[entity("Prop", "p", &[field("v", kind, value)])],
                    "",
                )],
            );
            let err = error(&json);
            assert!(
                matches!(
                    err,
                    MapLoadError::InvalidType(_) | MapLoadError::MissingField(_)
                ),
                "{kind} {value}: {err}"
            );
        }
    }

    #[test]
    fn prefers_a_non_empty_id_field_over_the_iid() {
        let entities = [
            entity("Door", "iid-1", &[field("id", "String", r#""door_a""#)]),
            entity("Door", "iid-2", &[field("id", "String", r#""""#)]),
            entity("Door", "iid-3", &[field("id", "String", "null")]),
        ];
        let map = parse(&one_level(
            &[layer_def(1, "Entities", "Entities", "")],
            &[entities_layer(1, &entities, "")],
        ));
        let ids: Vec<_> = map.entities.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["door_a", "iid-2", "iid-3"]);
    }

    #[test]
    fn routes_triggers_away_from_entities() {
        let configured = [
            field("id", "String", r#""t1""#),
            field("event", "String", r#""on_interact""#),
            field(
                "actions",
                "Array<String>",
                r#"["open_door:a","bogus:1","shake:2"]"#,
            ),
            field("once", "Bool", "false"),
        ];
        let delimited = [field(
            "actions",
            "String",
            r#""open_door:b; camera_mode:smooth;""#,
        )];
        let entities = [
            entity("Trigger", "a", &configured),
            entity("TriggerVolume", "b", &delimited),
            entity("Door", "c", &[]),
        ];
        let map = parse(&one_level(
            &[layer_def(1, "Entities", "Entities", "")],
            &[entities_layer(1, &entities, "")],
        ));

        let ids: Vec<_> = map.entities.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["c"]);
        assert_eq!(map.triggers.len(), 2);

        let first = &map.triggers[0];
        assert_eq!(first.id, "t1");
        // 16x24 entity, pivot bottom-center at (16, 32) in a 32 px high level.
        assert_eq!(first.min, Vec2::new(8.0, 0.0));
        assert_eq!(first.max, Vec2::new(24.0, 24.0));
        assert_eq!(first.event, TriggerEvent::OnInteract);
        assert_eq!(
            first.actions,
            [
                SceneAction::OpenDoor("a".to_owned()),
                SceneAction::CameraShake(2.0)
            ]
        );
        assert!(!first.once);

        let second = &map.triggers[1];
        assert_eq!(second.id, "b");
        assert_eq!(second.event, TriggerEvent::OnEnter);
        assert_eq!(
            second.actions,
            [
                SceneAction::OpenDoor("b".to_owned()),
                SceneAction::SetCameraMode(CameraModePreset::SmoothFollow)
            ]
        );
        assert!(second.once);
    }

    #[test]
    fn rejects_malformed_trigger_fields() {
        for bad in [
            field("event", "String", r#""on_intract""#),
            field("event", "Int", "1"),
            field("actions", "Int", "1"),
            field("actions", "Array<Int>", "[1]"),
            field("once", "String", r#""false""#),
        ] {
            let json = one_level(
                &[layer_def(1, "Entities", "Entities", "")],
                &[entities_layer(
                    1,
                    &[entity("Trigger", "t", std::slice::from_ref(&bad))],
                    "",
                )],
            );
            let err = error(&json);
            assert!(matches!(err, MapLoadError::InvalidType(_)), "{bad}: {err}");
        }
    }

    #[test]
    fn rejects_duplicate_final_ids_across_entities_and_triggers() {
        let id = [field("id", "String", r#""x""#)];
        for (first, second) in [
            (entity("Door", "x", &[]), entity("Door", "y", &id)),
            (entity("Door", "a", &id), entity("Trigger", "b", &id)),
            (entity("Trigger", "x", &[]), entity("Trigger", "x", &[])),
        ] {
            let json = one_level(
                &[layer_def(1, "Entities", "Entities", "")],
                &[entities_layer(1, &[first, second], "")],
            );
            assert_eq!(
                error(&json),
                MapLoadError::DuplicateEntityId("x".to_owned())
            );
        }
    }

    #[test]
    fn rejects_offset_or_mismatched_collision_layers() {
        for (extra, feature) in [
            (r#","__pxTotalOffsetX":1"#, "offset_collision_layer"),
            (r#","__pxTotalOffsetY":-1"#, "offset_collision_layer"),
            (r#","__gridSize":8"#, "mismatched_collision_grid"),
        ] {
            let json = one_level(&[collision_def(1)], &[int_grid(1, (2, 2), &[0; 4], extra)]);
            assert_eq!(error(&json), MapLoadError::UnsupportedFeature(feature));
        }
    }

    #[test]
    fn rejects_int_grids_that_do_not_fit_their_level() {
        for (cells, csv) in [
            ((2, 2), &[0; 3][..]),
            ((2, 2), &[0; 5][..]),
            ((3, 2), &[0; 6][..]),
            ((2, 3), &[0; 6][..]),
        ] {
            assert_invalid_dimensions(&one_level(
                &[collision_def(1)],
                &[int_grid(1, cells, csv, "")],
            ));
        }
    }

    #[test]
    fn rejects_unsupported_project_features() {
        for (extra, feature) in [
            (r#","jsonVersion":"0.9.3""#, "ldtk_schema_version"),
            (r#","jsonVersion":"2.0""#, "ldtk_schema_version"),
            (r#","externalLevels":true"#, "external_levels"),
            (r#","worlds":[{}],"worldLayout":null"#, "multi_worlds"),
            (r#","worldLayout":"Spiral""#, "world_layout"),
        ] {
            let json = project(extra, &[], &[level("A", (0, 0), (16, 16), &[])]);
            assert_eq!(error(&json), MapLoadError::UnsupportedFeature(feature));
        }
    }

    #[test]
    fn rejects_bad_level_dimensions() {
        let room = |pos, size| level("A", pos, size, &[]);
        for levels in [
            vec![],
            vec![room((0, 0), (17, 16))],
            vec![room((0, 0), (16, 0))],
            vec![room((0, 0), (-16, 16))],
            vec![room((0, 0), (16, 16)), room((8, 16), (16, 16))],
            vec![room((i64::MIN, 0), (16, 16))],
            vec![room((0, 0), (i64::MAX, 16))],
        ] {
            assert_invalid_dimensions(&project("", &[], &levels));
        }
        for grid in ["0", "-16"] {
            assert_invalid_dimensions(&project(
                &format!(r#","defaultGridSize":{grid}"#),
                &[],
                &[room((0, 0), (16, 16))],
            ));
        }
    }

    #[test]
    fn takes_tile_size_from_the_first_int_grid_without_a_default() {
        let levels = [level(
            "A",
            (0, 0),
            (16, 8),
            &[int_grid(1, (2, 1), &[0, 1], r#","__gridSize":8"#)],
        )];
        let no_default = r#","defaultGridSize":null"#;
        let map = parse(&project(no_default, &[collision_def(1)], &levels));
        assert_eq!(map.tile_size, 8.0);
        assert_eq!(rows(&map), [[E, S]]);

        let err = error(&project(
            no_default,
            &[],
            &[level("A", (0, 0), (16, 16), &[])],
        ));
        assert_eq!(
            err,
            MapLoadError::MissingField("defaultGridSize".to_owned())
        );
    }

    #[test]
    fn caps_the_number_of_map_cells() {
        // 512 * 512 cells is the limit.
        let at_limit = level("A", (0, 0), (8192, 8192), &[]);
        let map = parse(&project("", &[], std::slice::from_ref(&at_limit)));
        assert_eq!(map.tilemap.cells.len(), 262_144);

        let beyond = level("B", (8192, 0), (16, 16), &[]);
        assert_invalid_dimensions(&project("", &[], &[at_limit, beyond]));
    }

    #[test]
    fn caps_the_number_of_visual_layers() {
        let build = |count: i64| {
            let defs: Vec<_> = (0..count)
                .map(|uid| layer_def(uid, &format!("L{uid}"), "Tiles", ""))
                .collect();
            let layers: Vec<_> = (0..count)
                .map(|uid| tiles_layer(uid, &[tile((0, 0), "")], ""))
                .collect();
            one_level(&defs, &layers)
        };
        assert_eq!(parse(&build(32)).layers.len(), 32);
        assert_invalid_dimensions(&build(33));
    }

    #[test]
    fn caps_the_number_of_tiles_in_a_merged_layer() {
        let half = vec![tile((0, 0), ""); 32_768];
        let room =
            |name, x, tiles: &[String]| level(name, (x, 0), (16, 16), &[tiles_layer(1, tiles, "")]);
        let defs = [layer_def(1, "Decor", "Tiles", "")];
        let at_limit = [room("A", 0, &half), room("B", 16, &half)];
        let map = parse(&project("", &defs, &at_limit));
        assert_eq!(map.layers[0].tiles.len(), 65_536);

        let extra = room("C", 32, &half[..1]);
        let [a, b] = at_limit;
        assert_invalid_dimensions(&project("", &defs, &[a, b, extra]));
    }

    #[test]
    fn rejects_broken_documents() {
        assert!(matches!(error("{"), MapLoadError::Json(_)));
        assert!(matches!(error("{}"), MapLoadError::MissingField(_)));
        let unknown_def = one_level(&[], &[int_grid(1, (2, 2), &[0; 4], "")]);
        assert!(matches!(
            error(&unknown_def),
            MapLoadError::InvalidReference(_)
        ));
    }

    #[test]
    fn load_ldtk_resolves_the_source_directory_and_reports_io_errors() {
        let dir = std::env::temp_dir().join(format!("ldtk-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("map.ldtk");
        std::fs::write(&path, one_level(&[], &[])).unwrap();

        let map = load_ldtk(&path, &LdtkMapping::default());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(map.unwrap().source_dir, dir);

        let err = load_ldtk(&path, &LdtkMapping::default()).unwrap_err();
        match err {
            MapLoadError::Io(message) => assert!(message.contains("map.ldtk"), "{message}"),
            other => panic!("{other}"),
        }
    }
}
