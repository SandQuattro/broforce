//! Tiled JSON (`.tmj`, `.json`) loader.
//!
//! Loads finite orthogonal maps with embedded or external JSON tilesets into a
//! [`WorldMap`], which describes the coordinate system of the result.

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
/// cannot overflow, and `f32` holds each integer among them exactly.
const MAX_COORD: i64 = 1 << 24;

const FLIP_X: u32 = 0x8000_0000;
const FLIP_Y: u32 = 0x4000_0000;
const FLIP_DIAGONAL: u32 = 0x2000_0000;
/// Also drops the hexagonal rotation bit `0x1000_0000`.
const GID_MASK: u32 = 0x0FFF_FFFF;

/// Maps tiles of collision layers to collision kinds.
///
/// A tile is looked up by its local id in `by_local_id`, then by the lowercased
/// class of the tile in `by_class`, then by local id: 0 solid, 1 one-way,
/// 2 ladder, 3 hazard, 4 destructible.
#[derive(Debug, Clone)]
pub struct TiledMapping {
    pub by_local_id: HashMap<u32, TileKind>,
    /// Keys must be lowercase.
    pub by_class: HashMap<String, TileKind>,
}

impl Default for TiledMapping {
    fn default() -> Self {
        let by_class = [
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
            by_local_id: HashMap::new(),
            by_class,
        }
    }
}

/// Reads and parses a Tiled map. Tileset paths are resolved against its
/// directory.
pub fn load_tiled(path: &Path, mapping: &TiledMapping) -> Result<WorldMap, MapLoadError> {
    let json = read_file(path)?;
    parse_tiled_str(&json, path.parent().unwrap_or(Path::new("")), mapping)
}

/// Parses a Tiled map whose relative paths start at `source_dir`. External
/// tilesets are read from disk.
pub fn parse_tiled_str(
    json: &str,
    source_dir: &Path,
    mapping: &TiledMapping,
) -> Result<WorldMap, MapLoadError> {
    let root = parse_json(json).map_err(MapLoadError::Json)?;
    if string(&root, "orientation")? != "orthogonal" {
        return Err(MapLoadError::UnsupportedFeature(
            "non_orthogonal_orientation",
        ));
    }
    if flag(&root, "infinite", false)? {
        return Err(MapLoadError::UnsupportedFeature("infinite_map"));
    }
    let tile_size = unsigned(&root, "tilewidth")?;
    let tile_height = unsigned(&root, "tileheight")?;
    if tile_size == 0 || tile_size != tile_height {
        return Err(dimensions(format!("tile size {tile_size} x {tile_height}")));
    }
    let cols = unsigned(&root, "width")? as usize;
    let rows = unsigned(&root, "height")? as usize;
    let fits = cols
        .checked_mul(rows)
        .is_some_and(|cells| (1..=MAX_MAP_CELLS).contains(&cells));
    if !fits {
        return Err(dimensions(format!("{cols} x {rows} cells")));
    }
    let (tilesets, dependencies) = read_tilesets(&root, source_dir)?;

    let tilemap = TileMap::new(cols, rows, tile_size as f32);
    let world_size = tilemap.world_size();
    let mut builder = Builder {
        mapping,
        tile_size: f64::from(tile_size),
        world_height: rows as f64 * f64::from(tile_size),
        tilesets,
        tilemap,
        layers: Vec::new(),
        rooms: Vec::new(),
        entities: Vec::new(),
        triggers: Vec::new(),
        ids: HashSet::new(),
    };
    let top = Inherited {
        offset: DVec2::ZERO,
        visible: true,
        opacity: 1.0,
    };
    builder.add_layers(array(&root, "layers")?, top)?;
    if builder.rooms.is_empty() {
        builder.rooms.push(RoomBounds {
            id: "default".to_owned(),
            min: Vec2::ZERO,
            max: world_size,
        });
    }

    Ok(WorldMap {
        tile_size: tile_size as f32,
        tilemap: builder.tilemap,
        rooms: builder.rooms,
        layers: builder.layers,
        tilesets: builder.tilesets.into_iter().map(|t| t.image).collect(),
        entities: builder.entities,
        triggers: builder.triggers,
        source_dir: source_dir.to_path_buf(),
        dependencies,
    })
}

struct Tileset {
    first_gid: u32,
    image: TilesetRef,
    /// `objectalignment`; empty when not set.
    alignment: String,
    /// Lowercased tile classes by local id.
    classes: HashMap<u32, String>,
}

/// Reads the tilesets of a map and returns them with the external files read.
fn read_tilesets(
    root: &JsonValue,
    source_dir: &Path,
) -> Result<(Vec<Tileset>, Vec<PathBuf>), MapLoadError> {
    let mut tilesets: Vec<Tileset> = Vec::new();
    let mut dependencies = Vec::new();
    for entry in array(root, "tilesets")? {
        let first_gid = unsigned(entry, "firstgid")?;
        let tileset = if optional(entry, "source").is_none() {
            read_tileset(entry, Path::new(""), first_gid)?
        } else {
            let source = Path::new(string(entry, "source")?);
            let extension = source.extension().unwrap_or_default();
            if extension.eq_ignore_ascii_case("tsx") {
                return Err(MapLoadError::UnsupportedFeature("tsx_xml_tileset"));
            }
            if !extension.eq_ignore_ascii_case("tsj") && !extension.eq_ignore_ascii_case("json") {
                return Err(MapLoadError::UnsupportedFeature("unknown_tileset_format"));
            }
            let path = source_dir.join(source);
            let document = parse_json(&read_file(&path)?).map_err(|mut err| {
                err.message = format!("{}: {}", path.display(), err.message);
                MapLoadError::Json(err)
            })?;
            dependencies.push(path);
            // The image path is relative to the tileset file.
            let base = source.parent().unwrap_or(Path::new(""));
            read_tileset(&document, base, first_gid)?
        };
        // Visual tiles refer to their tileset by name.
        let name = &tileset.image.id;
        if tilesets.iter().any(|other| other.image.id == *name) {
            return Err(MapLoadError::InvalidReference(format!(
                "two tilesets are named {name:?}"
            )));
        }
        tilesets.push(tileset);
    }
    Ok((tilesets, dependencies))
}

/// Reads one tileset definition whose image path starts at `base`.
fn read_tileset(def: &JsonValue, base: &Path, first_gid: u32) -> Result<Tileset, MapLoadError> {
    let image = text(def, "image")?;
    let columns = unsigned_or(def, "columns", 0)?;
    if columns == 0 || image.is_empty() {
        return Err(MapLoadError::UnsupportedFeature("image_collection_tileset"));
    }
    let tile_size = UVec2::new(unsigned(def, "tilewidth")?, unsigned(def, "tileheight")?);
    if tile_size.x == 0 || tile_size.y == 0 {
        return Err(dimensions("tileset tile size"));
    }
    let mut classes = HashMap::new();
    if optional(def, "tiles").is_some() {
        for tile in array(def, "tiles")? {
            let class = class_of(tile)?;
            if !class.is_empty() {
                classes.insert(unsigned(tile, "id")?, class.to_ascii_lowercase());
            }
        }
    }
    Ok(Tileset {
        first_gid,
        image: TilesetRef {
            id: string(def, "name")?.to_owned(),
            rel_path: base.join(image),
            tile_size,
            columns,
            tile_count: unsigned(def, "tilecount")?,
            margin: unsigned_or(def, "margin", 0)?,
            spacing: unsigned_or(def, "spacing", 0)?,
            image_size: UVec2::new(unsigned(def, "imagewidth")?, unsigned(def, "imageheight")?),
        },
        alignment: text(def, "objectalignment")?.to_owned(),
        classes,
    })
}

/// What a layer inherits from the groups around it.
#[derive(Clone, Copy)]
struct Inherited {
    /// In editor pixels (Y down).
    offset: DVec2,
    visible: bool,
    opacity: f64,
}

/// Accumulates the content of all layers into one map.
struct Builder<'a> {
    mapping: &'a TiledMapping,
    tile_size: f64,
    /// In pixels.
    world_height: f64,
    tilesets: Vec<Tileset>,
    tilemap: TileMap,
    layers: Vec<TileLayer>,
    rooms: Vec<RoomBounds>,
    entities: Vec<EntitySpawn>,
    triggers: Vec<TriggerZone>,
    /// Ids taken by entities and triggers.
    ids: HashSet<String>,
}

impl Builder<'_> {
    /// Converts an editor position (Y down) to world space (Y up).
    fn to_world(&self, editor: DVec2) -> Vec2 {
        DVec2::new(editor.x, self.world_height - editor.y).as_vec2()
    }

    /// Adds layers listed back to front. Groups recurse; the JSON parser bounds
    /// the nesting depth.
    fn add_layers(&mut self, layers: &[JsonValue], parent: Inherited) -> Result<(), MapLoadError> {
        for layer in layers {
            let offset = DVec2::new(real(layer, "offsetx")?, real(layer, "offsety")?);
            let state = Inherited {
                offset: parent.offset + offset,
                visible: flag(layer, "visible", true)? && parent.visible,
                opacity: parent.opacity * number(layer, "opacity", 1.0)?,
            };
            match string(layer, "type")? {
                "group" => self.add_layers(array(layer, "layers")?, state)?,
                "tilelayer" => self.add_tile_layer(layer, state)?,
                // Objects are game logic: hidden groups keep them.
                "objectgroup" => {
                    for object in array(layer, "objects")? {
                        self.add_object(object, state.offset)?;
                    }
                }
                "imagelayer" => warn!("skipping image layer {:?}", text(layer, "name")?),
                other => {
                    return Err(MapLoadError::InvalidType(format!("layer type {other:?}")));
                }
            }
        }
        Ok(())
    }

    /// Writes a collision layer into the tile map, draws a visible layer, or
    /// both.
    fn add_tile_layer(&mut self, layer: &JsonValue, state: Inherited) -> Result<(), MapLoadError> {
        let name = text(layer, "name")?;
        let collision =
            name.eq_ignore_ascii_case("collision") || bool_property(layer, "collision")?;
        if collision && state.offset != DVec2::ZERO {
            return Err(MapLoadError::UnsupportedFeature("offset_collision_layer"));
        }
        let visual = state.visible && (!collision || bool_property(layer, "render")?);
        if !collision && !visual {
            return Ok(());
        }
        let data = match required(layer, "data")? {
            JsonValue::Array(data) => data,
            // Base64, possibly compressed.
            JsonValue::String(_) => {
                return Err(MapLoadError::UnsupportedFeature("compressed_tile_data"));
            }
            _ => return Err(MapLoadError::InvalidType("data".to_owned())),
        };
        let (cols, rows) = (self.tilemap.width, self.tilemap.height);
        if data.len() != cols * rows {
            return Err(dimensions(format!(
                "layer {name:?}: {} values for {cols} x {rows} cells",
                data.len()
            )));
        }

        let mut tiles = Vec::new();
        // Resolved once per id, so that an unknown one is reported once.
        let mut kinds = HashMap::new();
        for (i, value) in data.iter().enumerate() {
            let raw = gid_value(value, "data")?;
            if raw & FLIP_DIAGONAL != 0 {
                return Err(MapLoadError::UnsupportedFeature("diagonal_tile_flip"));
            }
            let gid = raw & GID_MASK;
            if gid == 0 {
                continue;
            }
            let (tileset, local_id) = resolve(&self.tilesets, gid)?;
            // Values run from the top row down.
            let (col, row) = (i % cols, rows - 1 - i / cols);
            if collision {
                let kind = *kinds
                    .entry(gid)
                    .or_insert_with(|| collision_kind(self.mapping, tileset, local_id, name));
                self.tilemap.set(col, row, kind);
            }
            if visual {
                if tiles.len() == MAX_TILES_PER_LAYER {
                    return Err(dimensions(format!("too many tiles in layer {name:?}")));
                }
                let size = self.tile_size;
                let left = col as f64 * size + state.offset.x;
                let bottom = row as f64 * size - state.offset.y;
                // The cell that contains the center of the shifted cell,
                // clamped to the map origin.
                let cell = |edge: f64| (edge / size + 0.5).floor().max(0.0) as usize;
                tiles.push(VisualTile {
                    col: cell(left),
                    row: cell(bottom),
                    world_pos: DVec2::new(left, bottom).as_vec2(),
                    tileset_id: tileset.image.id.clone(),
                    src_px: source_px(&tileset.image, local_id)?,
                    src_size: tileset.image.tile_size,
                    flip_x: raw & FLIP_X != 0,
                    flip_y: raw & FLIP_Y != 0,
                    alpha: 1.0,
                });
            }
        }

        if tiles.is_empty() {
            return Ok(());
        }
        if self.layers.len() == MAX_VISUAL_LAYERS {
            return Err(dimensions(format!(
                "more than {MAX_VISUAL_LAYERS} visual layers"
            )));
        }
        let collision_synced = name.eq_ignore_ascii_case("Foreground")
            || name.eq_ignore_ascii_case("Destructible")
            || bool_property(layer, "collision_synced")?
            || bool_property(layer, "destructible")?;
        self.layers.push(TileLayer {
            name: name.to_owned(),
            z_order: Z_LAYER_BASE + self.layers.len() as f32 * Z_LAYER_STEP,
            opacity: state.opacity as f32,
            collision_synced,
            tiles,
        });
        Ok(())
    }

    /// Adds a room, a trigger or an entity. `offset` is that of its layer.
    fn add_object(&mut self, object: &JsonValue, offset: DVec2) -> Result<(), MapLoadError> {
        let number_id = int(object, "id")?;
        let kind = class_of(object)?;
        if flag(object, "ellipse", false)? || optional(object, "polygon").is_some() {
            warn!("skipping object {number_id}: polygons and ellipses are not supported");
            return Ok(());
        }
        let position = DVec2::new(real(object, "x")?, real(object, "y")?) + offset;
        let extent = DVec2::new(real(object, "width")?, real(object, "height")?);
        let half_width = DVec2::new(extent.x * 0.5, 0.0);

        let mut waypoints = None;
        // The bottom-center in editor space, and the size.
        let (anchor, size) = if let Some(gid) = optional(object, "gid") {
            let (tileset, _) = resolve(&self.tilesets, gid_value(gid, "gid")? & GID_MASK)?;
            let anchor = match tileset.alignment.as_str() {
                "" | "unspecified" | "bottomleft" => position + half_width,
                "center" => position + DVec2::new(0.0, extent.y * 0.5),
                _ => {
                    return Err(MapLoadError::UnsupportedFeature(
                        "unsupported_object_alignment",
                    ));
                }
            };
            (anchor, extent)
        } else if flag(object, "point", false)? {
            (position, DVec2::ZERO)
        } else if optional(object, "polyline").is_some() {
            let vertices = array(object, "polyline")?.iter().map(|vertex| {
                let vertex = DVec2::new(real(vertex, "x")?, real(vertex, "y")?);
                Ok(FieldValue::Point(self.to_world(position + vertex)))
            });
            waypoints = Some(vertices.collect::<Result<_, MapLoadError>>()?);
            (position, DVec2::ZERO)
        } else {
            (position + half_width + DVec2::new(0.0, extent.y), extent)
        };
        let pos = self.to_world(anchor);
        let size = size.as_vec2();

        let mut fields = self.read_fields(object, kind)?;
        if let Some(waypoints) = waypoints {
            fields.insert("waypoints".to_owned(), FieldValue::Array(waypoints));
        }
        let name = text(object, "name")?;
        let id = match fields.get("id") {
            Some(FieldValue::String(id)) if !id.is_empty() => id.clone(),
            _ if kind == "Room" && !name.is_empty() => name.to_owned(),
            _ => format!("obj_{number_id}"),
        };

        if kind == "Room" {
            if self.rooms.iter().any(|room| room.id == id) {
                return Err(MapLoadError::DuplicateEntityId(id));
            }
            let min = pos - Vec2::new(size.x * 0.5, 0.0);
            self.rooms.push(RoomBounds {
                id,
                min,
                max: min + size,
            });
            return Ok(());
        }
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

    /// Reads the custom properties of an object.
    fn read_fields(
        &self,
        object: &JsonValue,
        kind: &str,
    ) -> Result<HashMap<String, FieldValue>, MapLoadError> {
        let mut fields = HashMap::new();
        for property in properties(object)? {
            let name = string(property, "name")?;
            let declared = match text(property, "type")? {
                "" => "string",
                declared => declared,
            };
            let Some(value) = optional(property, "value") else {
                continue;
            };
            let invalid =
                || MapLoadError::InvalidType(format!("property {name:?} of {kind:?} object"));
            let field = match declared {
                "int" => value.as_i64().map(FieldValue::Int),
                "float" => value.as_f64().map(FieldValue::Float),
                "bool" => value.as_bool().map(FieldValue::Bool),
                "string" => {
                    let raw = value.as_str().ok_or_else(invalid)?;
                    // Tiled cannot leave a string unset, only empty.
                    if name == "dest" && raw.trim().is_empty() {
                        continue;
                    }
                    self.string_field(name, raw)
                }
                _ => {
                    warn!("skipping property {name:?} of {kind:?}: unsupported type {declared:?}");
                    continue;
                }
            };
            fields.insert(name.to_owned(), field.ok_or_else(invalid)?);
        }
        Ok(fields)
    }

    /// Decodes a string property into the value LDtk would give the same field.
    /// Returns `None` when `raw` is malformed.
    fn string_field(&self, name: &str, raw: &str) -> Option<FieldValue> {
        let point = |raw: &str| {
            let (x, y) = raw.split_once(',')?;
            let axis = |text: &str| {
                let limit = MAX_COORD as f64;
                // The range also rejects NaN and infinities.
                let value = text.trim().parse::<f64>().ok();
                value.filter(|v| (-limit..=limit).contains(v))
            };
            Some(FieldValue::Point(
                self.to_world(DVec2::new(axis(x)?, axis(y)?)),
            ))
        };
        let segments = raw.split(';').map(str::trim).filter(|s| !s.is_empty());
        match name {
            "waypoints" => segments
                .map(point)
                .collect::<Option<_>>()
                .map(FieldValue::Array),
            "dest" => point(raw),
            "targets" => Some(FieldValue::Array(
                segments.map(|s| FieldValue::String(s.to_owned())).collect(),
            )),
            _ => Some(FieldValue::String(raw.to_owned())),
        }
    }
}

/// Finds the tileset of `gid` and the local id of the tile in it.
fn resolve(tilesets: &[Tileset], gid: u32) -> Result<(&Tileset, u32), MapLoadError> {
    tilesets
        .iter()
        .filter(|tileset| tileset.first_gid <= gid)
        .max_by_key(|tileset| tileset.first_gid)
        .map(|tileset| (tileset, gid - tileset.first_gid))
        .filter(|&(tileset, local_id)| local_id < tileset.image.tile_count)
        .ok_or_else(|| MapLoadError::InvalidReference(format!("tile gid {gid}")))
}

/// Top-left corner of a tile in its tileset image.
fn source_px(tileset: &TilesetRef, local_id: u32) -> Result<UVec2, MapLoadError> {
    let axis = |index: u32, size: u32| {
        index
            .checked_mul(size.checked_add(tileset.spacing)?)?
            .checked_add(tileset.margin)
    };
    let x = axis(local_id % tileset.columns, tileset.tile_size.x);
    let y = axis(local_id / tileset.columns, tileset.tile_size.y);
    match (x, y) {
        (Some(x), Some(y)) => Ok(UVec2::new(x, y)),
        _ => Err(dimensions("tile source position")),
    }
}

fn collision_kind(
    mapping: &TiledMapping,
    tileset: &Tileset,
    local_id: u32,
    layer: &str,
) -> TileKind {
    let by_class = || mapping.by_class.get(tileset.classes.get(&local_id)?);
    if let Some(&kind) = mapping.by_local_id.get(&local_id).or_else(by_class) {
        return kind;
    }
    match local_id {
        0 => TileKind::Solid,
        1 => TileKind::OneWay,
        2 => TileKind::Ladder,
        3 => TileKind::Hazard,
        4 => DESTRUCTIBLE,
        _ => {
            warn!(
                "tile {local_id} of tileset {:?} in layer {layer:?} is unmapped",
                tileset.image.id
            );
            TileKind::Empty
        }
    }
}

/// Builds a trigger from the `event`, `actions` and `once` fields of an object.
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

fn read_file(path: &Path) -> Result<String, MapLoadError> {
    std::fs::read_to_string(path)
        .map_err(|err| MapLoadError::Io(format!("{}: {err}", path.display())))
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

/// An optional string; empty when absent.
fn text<'a>(object: &'a JsonValue, key: &str) -> Result<&'a str, MapLoadError> {
    optional(object, key).map_or(Ok(""), |value| typed(value.as_str(), key))
}

/// The class of a tile or an object. Tiled 1.9 names it `class`, other versions
/// `type`.
fn class_of(object: &JsonValue) -> Result<&str, MapLoadError> {
    match text(object, "class")? {
        "" => text(object, "type"),
        class => Ok(class),
    }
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

/// An optional coordinate or size within [`MAX_COORD`]; zero when absent.
fn real(object: &JsonValue, key: &str) -> Result<f64, MapLoadError> {
    let value = number(object, key, 0.0)?;
    if value.abs() > MAX_COORD as f64 {
        return Err(dimensions(format!("{key} = {value}")));
    }
    Ok(value)
}

/// An integer coordinate or size within [`MAX_COORD`].
fn int(object: &JsonValue, key: &str) -> Result<i64, MapLoadError> {
    let value = typed(required(object, key)?.as_i64(), key)?;
    if !(-MAX_COORD..=MAX_COORD).contains(&value) {
        return Err(dimensions(format!("{key} = {value}")));
    }
    Ok(value)
}

fn unsigned(object: &JsonValue, key: &str) -> Result<u32, MapLoadError> {
    let value = int(object, key)?;
    u32::try_from(value).map_err(|_| dimensions(format!("{key} = {value}")))
}

fn unsigned_or(object: &JsonValue, key: &str, default: u32) -> Result<u32, MapLoadError> {
    optional(object, key).map_or(Ok(default), |_| unsigned(object, key))
}

/// A global tile id with its flag bits.
fn gid_value(value: &JsonValue, what: &str) -> Result<u32, MapLoadError> {
    typed(value.as_u64().and_then(|v| u32::try_from(v).ok()), what)
}

fn properties(object: &JsonValue) -> Result<&[JsonValue], MapLoadError> {
    optional(object, "properties").map_or(Ok(&[]), |_| array(object, "properties"))
}

/// The value of a boolean custom property; `false` when absent.
fn bool_property(object: &JsonValue, name: &str) -> Result<bool, MapLoadError> {
    for property in properties(object)? {
        if string(property, "name")? == name {
            return flag(property, "value", false);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::tilemap::{
        CameraModePreset, FieldValue, SceneAction, TileLayer, TriggerEvent, Z_LAYER_BASE,
        Z_LAYER_STEP,
    };

    // Fixture builders. The parser keeps the last duplicate key, so `extra`
    // members override the defaults written before them.

    /// A 4x2 cell map of 16 px tiles: 64x32 px.
    fn map_json(extra: &str, tilesets: &[String], layers: &[String]) -> String {
        format!(
            r#"{{"orientation":"orthogonal","infinite":false,"width":4,"height":2,
                "tilewidth":16,"tileheight":16,"tilesets":[{}],"layers":[{}]{extra}}}"#,
            tilesets.join(","),
            layers.join(","),
        )
    }

    fn tileset(first_gid: u32, name: &str, extra: &str) -> String {
        format!(
            r#"{{"firstgid":{first_gid},"name":"{name}","tilewidth":16,"tileheight":16,
                "columns":4,"tilecount":8,"image":"art/{name}.png",
                "imagewidth":64,"imageheight":32{extra}}}"#
        )
    }

    fn terrain() -> Vec<String> {
        vec![tileset(1, "terrain", "")]
    }

    fn tile_layer(name: &str, data: &[u32], extra: &str) -> String {
        let data: Vec<String> = data.iter().map(u32::to_string).collect();
        format!(
            r#"{{"type":"tilelayer","name":"{name}","data":[{}]{extra}}}"#,
            data.join(",")
        )
    }

    fn group(extra: &str, layers: &[String]) -> String {
        format!(
            r#"{{"type":"group","name":"g","layers":[{}]{extra}}}"#,
            layers.join(",")
        )
    }

    fn object_group(extra: &str, objects: &[String]) -> String {
        format!(
            r#"{{"type":"objectgroup","name":"objects","objects":[{}]{extra}}}"#,
            objects.join(",")
        )
    }

    /// An 8x12 px object with its editor top-left corner at (16, 8).
    fn object(id: u32, class: &str, extra: &str) -> String {
        format!(
            r#"{{"id":{id},"name":"","type":"{class}","x":16,"y":8,"width":8,"height":12{extra}}}"#
        )
    }

    fn property(name: &str, kind: &str, value: &str) -> String {
        format!(r#"{{"name":"{name}","type":"{kind}","value":{value}}}"#)
    }

    fn properties(list: &[String]) -> String {
        format!(r#","properties":[{}]"#, list.join(","))
    }

    fn switch(name: &str) -> String {
        properties(&[property(name, "bool", "true")])
    }

    fn objects_map(objects: &[String]) -> String {
        map_json("", &terrain(), &[object_group("", objects)])
    }

    fn try_parse(json: &str) -> Result<WorldMap, MapLoadError> {
        parse_tiled_str(json, Path::new("maps"), &TiledMapping::default())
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

    fn assert_invalid_type(json: &str) {
        let err = error(json);
        assert!(matches!(err, MapLoadError::InvalidType(_)), "{err}");
    }

    fn assert_unsupported(json: &str, feature: &'static str) {
        assert_eq!(error(json), MapLoadError::UnsupportedFeature(feature));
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

    fn names(map: &WorldMap) -> Vec<&str> {
        map.layers.iter().map(|l| l.name.as_str()).collect()
    }

    fn text(value: &str) -> FieldValue {
        FieldValue::String(value.to_owned())
    }

    fn point(x: f32, y: f32) -> FieldValue {
        FieldValue::Point(Vec2::new(x, y))
    }

    /// A temporary directory that is removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("tiled-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, relative: &str, contents: &str) -> PathBuf {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const E: TileKind = TileKind::Empty;
    const S: TileKind = TileKind::Solid;
    const O: TileKind = TileKind::OneWay;
    const L: TileKind = TileKind::Ladder;
    const H: TileKind = TileKind::Hazard;
    const D: TileKind = TileKind::Destructible { hp: 3, max_hp: 3 };

    #[test]
    fn default_mapping_has_semantic_classes_and_no_local_id_overrides() {
        let mapping = TiledMapping::default();
        assert!(mapping.by_local_id.is_empty());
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
        assert_eq!(mapping.by_class.len(), expected.len());
        for (name, kind) in expected {
            assert_eq!(mapping.by_class.get(name), Some(&kind), "{name}");
        }
    }

    #[test]
    fn places_tiles_bottom_up_and_masks_flip_and_rotation_bits() {
        let data = [
            0x1000_0001,
            0x8000_0002,
            0x4000_0003,
            0xC000_0004,
            0,
            0,
            0,
            5,
        ];
        let map = parse(&map_json("", &terrain(), &[tile_layer("Decor", &data, "")]));

        assert_eq!(map.tile_size, 16.0);
        assert_eq!((map.tilemap.width, map.tilemap.height), (4, 2));
        assert_eq!(map.source_dir, PathBuf::from("maps"));
        assert!(map.dependencies.is_empty());
        let layer = &map.layers[0];
        assert_eq!((layer.opacity, layer.z_order), (1.0, Z_LAYER_BASE));
        let decoded: Vec<_> = layer
            .tiles
            .iter()
            .map(|t| (t.world_pos, (t.col, t.row), t.src_px, t.flip_x, t.flip_y))
            .collect();
        let tile = |x, y, col, row, src_x, src_y, flip_x, flip_y| {
            (
                Vec2::new(x, y),
                (col, row),
                UVec2::new(src_x, src_y),
                flip_x,
                flip_y,
            )
        };
        assert_eq!(
            decoded,
            [
                tile(0.0, 16.0, 0, 1, 0, 0, false, false),
                tile(16.0, 16.0, 1, 1, 16, 0, true, false),
                tile(32.0, 16.0, 2, 1, 32, 0, false, true),
                tile(48.0, 16.0, 3, 1, 48, 0, true, true),
                tile(48.0, 0.0, 3, 0, 0, 16, false, false),
            ]
        );
        assert!(layer.tiles.iter().all(|t| t.alpha == 1.0));
        assert!(layer.tiles.iter().all(|t| t.tileset_id == "terrain"));
        assert!(layer.tiles.iter().all(|t| t.src_size == UVec2::splat(16)));
    }

    #[test]
    fn rejects_diagonally_flipped_tiles() {
        for name in ["Decor", "Collision"] {
            let layer = tile_layer(name, &[0x2000_0001, 0, 0, 0, 0, 0, 0, 0], "");
            assert_unsupported(&map_json("", &terrain(), &[layer]), "diagonal_tile_flip");
        }
    }

    #[test]
    fn rejects_unsupported_map_and_tileset_features() {
        let base = |extra: &str| map_json(extra, &terrain(), &[]);
        assert_unsupported(
            &base(r#","orientation":"isometric""#),
            "non_orthogonal_orientation",
        );
        assert_unsupported(&base(r#","infinite":true"#), "infinite_map");

        for name in ["Decor", "Collision"] {
            let encoded = tile_layer(name, &[], r#","encoding":"base64","data":"AQAAAA==""#);
            assert_unsupported(
                &map_json("", &terrain(), &[encoded]),
                "compressed_tile_data",
            );
        }

        for (entry, feature) in [
            (
                r#"{"firstgid":1,"source":"sets/a.tsx"}"#.to_owned(),
                "tsx_xml_tileset",
            ),
            (
                r#"{"firstgid":1,"source":"A.TSX"}"#.to_owned(),
                "tsx_xml_tileset",
            ),
            (
                r#"{"firstgid":1,"source":"a.xml"}"#.to_owned(),
                "unknown_tileset_format",
            ),
            (
                tileset(1, "a", r#","columns":0"#),
                "image_collection_tileset",
            ),
            (
                tileset(1, "a", r#","image":null"#),
                "image_collection_tileset",
            ),
        ] {
            assert_unsupported(&map_json("", &[entry], &[]), feature);
        }
    }

    #[test]
    fn rejects_bad_dimensions() {
        for extra in [
            r#","tileheight":8"#,
            r#","tilewidth":0,"tileheight":0"#,
            r#","tilewidth":-16,"tileheight":-16"#,
            r#","width":0"#,
            r#","height":-2"#,
            r#","width":9223372036854775807"#,
            r#","width":513,"height":512"#,
        ] {
            assert_invalid_dimensions(&map_json(extra, &terrain(), &[]));
        }
        for length in [7, 9] {
            let layer = tile_layer("Decor", &vec![0; length], "");
            assert_invalid_dimensions(&map_json("", &terrain(), &[layer]));
        }
        assert_invalid_dimensions(&map_json("", &[tileset(1, "a", r#","tilewidth":0"#)], &[]));

        // 512 * 512 cells is the limit.
        let map = parse(&map_json(r#","width":512,"height":512"#, &[], &[]));
        assert_eq!(map.tilemap.cells.len(), 262_144);
    }

    #[test]
    fn groups_accumulate_offsets_opacity_and_visibility() {
        let data = [1, 0, 0, 0, 0, 0, 0, 0];
        let layers = [
            group(
                r#","offsetx":10,"offsety":2,"opacity":0.5"#,
                &[group(
                    r#","offsetx":-4,"offsety":3,"opacity":0.5"#,
                    &[
                        tile_layer("Nested", &data, r#","offsetx":1,"opacity":0.8"#),
                        object_group(r#","offsety":1"#, &[object(1, "Prop", "")]),
                    ],
                )],
            ),
            group(
                r#","visible":false"#,
                &[group("", &[tile_layer("Hidden", &data, "")])],
            ),
            tile_layer("Invisible", &data, r#","visible":false"#),
            tile_layer("Top", &data, ""),
        ];
        let map = parse(&map_json("", &terrain(), &layers));

        assert_eq!(names(&map), ["Nested", "Top"]);
        assert_eq!(map.layers[0].opacity, 0.2);
        // Editor offset (7, 5): right by 7, down by 5.
        assert_eq!(positions(&map.layers[0]), [Vec2::new(7.0, 11.0)]);
        assert_eq!(map.layers[1].opacity, 1.0);
        assert_eq!(positions(&map.layers[1]), [Vec2::new(0.0, 16.0)]);
        assert_eq!(map.layers[1].z_order, Z_LAYER_BASE + Z_LAYER_STEP);
        // Offset (6, 6) with the object group's own: bottom-center (26, 26).
        assert_eq!(map.entities[0].pos, Vec2::new(26.0, 6.0));
    }

    #[test]
    fn a_hidden_group_still_provides_collision_and_objects() {
        let layers = [group(
            r#","visible":false"#,
            &[
                tile_layer("COLLISION", &[1, 0, 0, 0, 0, 0, 0, 0], &switch("render")),
                object_group("", &[object(1, "Prop", "")]),
            ],
        )];
        let map = parse(&map_json("", &terrain(), &layers));
        assert_eq!(rows(&map), [[S, E, E, E], [E, E, E, E]]);
        assert!(map.layers.is_empty());
        assert_eq!(map.entities.len(), 1);
    }

    #[test]
    fn rejects_offset_collision_layers() {
        let data = [0; 8];
        for layer in [
            tile_layer("Collision", &data, r#","offsetx":1"#),
            tile_layer("Collision", &data, r#","offsety":-0.5"#),
            group(r#","offsetx":16"#, &[tile_layer("collision", &data, "")]),
            tile_layer(
                "Walls",
                &data,
                &format!(r#","offsety":8{}"#, switch("collision")),
            ),
        ] {
            assert_unsupported(
                &map_json("", &terrain(), &[layer]),
                "offset_collision_layer",
            );
        }
        // Offsets that cancel out are fine.
        let cancelled = group(
            r#","offsetx":16"#,
            &[tile_layer("Collision", &data, r#","offsetx":-16"#)],
        );
        parse(&map_json("", &terrain(), &[cancelled]));
    }

    #[test]
    fn collision_layers_fall_back_to_the_zero_based_local_id() {
        // Local ids 0..=4 have kinds; 5 is unmapped.
        let layer = tile_layer("Collision", &[1, 2, 3, 4, 5, 6, 0, 0], "");
        let map = parse(&map_json("", &terrain(), &[layer]));
        assert_eq!(rows(&map), [[S, O, L, H], [D, E, E, E]]);
        assert!(map.layers.is_empty(), "collision layers are not drawn");
    }

    #[test]
    fn resolves_collision_by_local_id_then_class_then_number() {
        let classes = r#","tiles":[{"id":0,"type":"Ladder"},{"id":1,"class":"SPIKES"},
            {"id":2,"type":"moss"},{"id":5,"type":"breakable"},{"id":6,"type":"one_way"}]"#;
        let json = map_json(
            "",
            &[tileset(1, "terrain", classes)],
            &[tile_layer("Collision", &[1, 2, 3, 4, 5, 6, 7, 8], "")],
        );
        assert_eq!(rows(&parse(&json)), [[L, H, L, H], [D, D, O, E]]);

        let mut mapping = TiledMapping::default();
        mapping.by_local_id.insert(0, H);
        mapping.by_local_id.insert(7, S);
        mapping.by_class.insert("moss".to_owned(), O);
        let map = parse_tiled_str(&json, Path::new(""), &mapping).unwrap();
        assert_eq!(rows(&map), [[H, H, O, H], [D, D, O, S]]);
    }

    #[test]
    fn merges_collision_layers_with_non_empty_cells_on_top() {
        let layers = [
            tile_layer("Collision", &[1, 1, 0, 0, 0, 0, 0, 0], ""),
            tile_layer("Extra", &[4, 0, 3, 0, 0, 0, 0, 0], &switch("collision")),
        ];
        let map = parse(&map_json("", &terrain(), &layers));
        assert_eq!(rows(&map), [[H, S, L, E], [E, E, E, E]]);
    }

    #[test]
    fn render_property_draws_a_collision_layer() {
        let layer = tile_layer("Collision", &[1, 0, 0, 0, 0, 0, 0, 0], &switch("render"));
        let map = parse(&map_json("", &terrain(), &[layer]));
        assert_eq!(names(&map), ["Collision"]);
        assert_eq!(map.tilemap.get(0, 1), S);
        assert!(!map.layers[0].collision_synced);
    }

    #[test]
    fn resolves_each_tile_against_its_tileset() {
        let second_classes = r#","tiles":[{"id":0,"type":"ladder"}]"#;
        // Listed out of order: the largest `firstgid <= gid` still wins.
        let tilesets = [
            tileset(9, "props", second_classes),
            tileset(1, "terrain", ""),
        ];
        let layers = [
            tile_layer("Decor", &[1, 8, 9, 16, 0, 0, 0, 0], ""),
            tile_layer("Collision", &[1, 9, 0, 0, 0, 0, 0, 0], ""),
        ];
        let map = parse(&map_json("", &tilesets, &layers));
        let tiles: Vec<_> = map.layers[0]
            .tiles
            .iter()
            .map(|t| (t.tileset_id.as_str(), t.src_px))
            .collect();
        assert_eq!(
            tiles,
            [
                ("terrain", UVec2::new(0, 0)),
                ("terrain", UVec2::new(48, 16)),
                ("props", UVec2::new(0, 0)),
                ("props", UVec2::new(48, 16)),
            ]
        );
        assert_eq!(rows(&map)[0], [S, L, E, E]);
        assert_eq!(map.tilesets.len(), 2);
    }

    #[test]
    fn rejects_unresolvable_gids_and_ambiguous_tilesets() {
        for (first_gid, gid) in [(1, 9), (5, 4)] {
            let json = map_json(
                "",
                &[tileset(first_gid, "a", "")],
                &[tile_layer("Decor", &[gid, 0, 0, 0, 0, 0, 0, 0], "")],
            );
            let err = error(&json);
            assert!(matches!(err, MapLoadError::InvalidReference(_)), "{err}");
        }
        let twins = [tileset(1, "a", ""), tileset(9, "a", "")];
        let err = error(&map_json("", &twins, &[]));
        assert!(matches!(err, MapLoadError::InvalidReference(_)), "{err}");
    }

    #[test]
    fn computes_source_rects_with_margin_and_spacing() {
        let extra = r#","margin":1,"spacing":2,"tileheight":24,"imagewidth":73,"imageheight":52"#;
        let layer = tile_layer("Decor", &[1, 6, 0, 0, 0, 0, 0, 8], "");
        let map = parse(&map_json("", &[tileset(1, "a", extra)], &[layer]));

        let tiles = &map.layers[0].tiles;
        let sources: Vec<_> = tiles.iter().map(|t| t.src_px).collect();
        assert_eq!(
            sources,
            [UVec2::new(1, 1), UVec2::new(19, 27), UVec2::new(55, 27)]
        );
        assert_eq!(tiles[0].src_size, UVec2::new(16, 24));
        // Taller tiles hang from the bottom-left corner of their cell.
        assert_eq!(tiles[0].world_pos, Vec2::new(0.0, 16.0));
        assert_eq!((tiles[0].col, tiles[0].row), (0, 1));

        let tileset = &map.tilesets[0];
        assert_eq!(tileset.id, "a");
        assert_eq!(tileset.rel_path, PathBuf::from("art/a.png"));
        assert_eq!(tileset.tile_size, UVec2::new(16, 24));
        assert_eq!((tileset.columns, tileset.tile_count), (4, 8));
        assert_eq!((tileset.margin, tileset.spacing), (1, 2));
        assert_eq!(tileset.image_size, UVec2::new(73, 52));
    }

    #[test]
    fn marks_layers_synced_by_name_or_property() {
        for (name, extra, expected) in [
            ("Decor", String::new(), false),
            ("foreGround", String::new(), true),
            ("DESTRUCTIBLE", String::new(), true),
            ("Decor", switch("collision_synced"), true),
            ("Decor", switch("destructible"), true),
            (
                "Decor",
                properties(&[property("destructible", "bool", "false")]),
                false,
            ),
        ] {
            let layer = tile_layer(name, &[1, 0, 0, 0, 0, 0, 0, 0], &extra);
            let map = parse(&map_json("", &terrain(), &[layer]));
            assert_eq!(map.layers[0].collision_synced, expected, "{name} {extra}");
        }
    }

    #[test]
    fn omits_empty_layers_and_skips_image_layers() {
        let layers = [
            tile_layer("Empty", &[0; 8], ""),
            r#"{"type":"imagelayer","name":"sky","image":"sky.png"}"#.to_owned(),
            tile_layer("Back", &[1, 0, 0, 0, 0, 0, 0, 0], ""),
            tile_layer("Front", &[2, 0, 0, 0, 0, 0, 0, 0], ""),
        ];
        let map = parse(&map_json("", &terrain(), &layers));
        let ordered: Vec<_> = map
            .layers
            .iter()
            .map(|l| (l.name.as_str(), l.z_order))
            .collect();
        assert_eq!(
            ordered,
            [
                ("Back", Z_LAYER_BASE),
                ("Front", Z_LAYER_BASE + Z_LAYER_STEP)
            ]
        );
    }

    #[test]
    fn caps_the_number_of_visual_layers() {
        let build = |count: usize| {
            let layers: Vec<_> = (0..count)
                .map(|i| tile_layer(&format!("L{i}"), &[1, 0, 0, 0, 0, 0, 0, 0], ""))
                .collect();
            map_json("", &terrain(), &layers)
        };
        assert_eq!(parse(&build(32)).layers.len(), 32);
        assert_invalid_dimensions(&build(33));
    }

    #[test]
    fn caps_the_number_of_tiles_in_a_layer() {
        let build = |width: usize| {
            let layer = tile_layer("Decor", &vec![1; width * 256], "");
            let size = format!(r#","width":{width},"height":256"#);
            map_json(&size, &terrain(), &[layer])
        };
        assert_eq!(parse(&build(256)).layers[0].tiles.len(), 65_536);
        assert_invalid_dimensions(&build(257));
    }

    #[test]
    fn places_rectangles_and_points_and_skips_polygons_and_ellipses() {
        let objects = [
            object(1, "Prop", ""),
            object(2, "Spawn", r#","point":true,"width":0,"height":0"#),
            object(3, "Zone", r#","polygon":[{"x":0,"y":0}]"#),
            object(4, "Blob", r#","ellipse":true"#),
            object(5, "", r#","x":1.5,"y":0.25,"class":"Crate""#),
        ];
        let layer = object_group(r#","offsetx":4,"offsety":-2"#, &objects);
        let map = parse(&map_json("", &terrain(), &[layer]));

        let placed: Vec<_> = map
            .entities
            .iter()
            .map(|e| (e.id.as_str(), e.kind.as_str(), e.pos, e.size))
            .collect();
        assert_eq!(
            placed,
            [
                ("obj_1", "Prop", Vec2::new(24.0, 14.0), Vec2::new(8.0, 12.0)),
                ("obj_2", "Spawn", Vec2::new(20.0, 26.0), Vec2::ZERO),
                (
                    "obj_5",
                    "Crate",
                    Vec2::new(9.5, 21.75),
                    Vec2::new(8.0, 12.0)
                ),
            ]
        );
    }

    #[test]
    fn places_tile_objects_by_tileset_alignment() {
        // Flip bits do not take part in resolving the tileset.
        let gid = r#","gid":3221225473"#;
        for (alignment, expected) in [
            ("", Vec2::new(20.0, 24.0)),
            (r#","objectalignment":"unspecified""#, Vec2::new(20.0, 24.0)),
            (r#","objectalignment":"bottomleft""#, Vec2::new(20.0, 24.0)),
            (r#","objectalignment":"center""#, Vec2::new(16.0, 18.0)),
        ] {
            let json = map_json(
                "",
                &[tileset(1, "a", alignment)],
                &[object_group("", &[object(1, "Crate", gid)])],
            );
            let map = parse(&json);
            assert_eq!(map.entities[0].pos, expected, "{alignment}");
            assert_eq!(map.entities[0].size, Vec2::new(8.0, 12.0), "{alignment}");
        }

        for alignment in ["topleft", "bottom", "bottomright"] {
            let extra = format!(r#","objectalignment":"{alignment}""#);
            let json = map_json(
                "",
                &[tileset(1, "a", &extra)],
                &[object_group("", &[object(1, "Crate", gid)])],
            );
            assert_unsupported(&json, "unsupported_object_alignment");
        }

        let err = error(&objects_map(&[object(1, "Crate", r#","gid":99"#)]));
        assert!(matches!(err, MapLoadError::InvalidReference(_)), "{err}");
    }

    #[test]
    fn stores_polyline_vertices_as_waypoints() {
        let line = r#","polyline":[{"x":0,"y":0},{"x":8,"y":-4}],"width":0,"height":0"#;
        let layer = object_group(r#","offsetx":2,"offsety":4"#, &[object(1, "Path", line)]);
        let map = parse(&map_json("", &terrain(), &[layer]));
        let path = &map.entities[0];
        assert_eq!((path.pos, path.size), (Vec2::new(18.0, 20.0), Vec2::ZERO));
        assert_eq!(
            path.fields["waypoints"],
            FieldValue::Array(vec![point(18.0, 20.0), point(26.0, 24.0)])
        );
    }

    #[test]
    fn types_properties_and_normalizes_map_space_strings() {
        let list = [
            property("speed", "float", "60"),
            property("wait", "float", "0.5"),
            property("hp", "int", "7"),
            property("on", "bool", "false"),
            property("label", "string", r#""lift""#),
            r#"{"name":"untyped","value":"x"}"#.to_owned(),
            property("tint", "color", r##""#ff0000""##),
            property("ref", "object", "3"),
            property("waypoints", "string", r#""0,0; 16,32;""#),
            property("dest", "string", r#"" 8 , 4 ""#),
            property("targets", "string", r#""a; b;;c;""#),
        ];
        // Map-space strings ignore the offset of their layer.
        let layer = object_group(
            r#","offsetx":100"#,
            &[object(1, "Lift", &properties(&list))],
        );
        let map = parse(&map_json("", &terrain(), &[layer]));
        let expected: HashMap<String, FieldValue> = [
            ("speed", FieldValue::Float(60.0)),
            ("wait", FieldValue::Float(0.5)),
            ("hp", FieldValue::Int(7)),
            ("on", FieldValue::Bool(false)),
            ("label", text("lift")),
            ("untyped", text("x")),
            (
                "waypoints",
                FieldValue::Array(vec![point(0.0, 32.0), point(16.0, 0.0)]),
            ),
            ("dest", point(8.0, 28.0)),
            (
                "targets",
                FieldValue::Array(vec![text("a"), text("b"), text("c")]),
            ),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
        assert_eq!(map.entities[0].fields, expected);
    }

    #[test]
    fn treats_an_empty_dest_as_unset() {
        let extra = properties(&[property("dest", "string", r#""""#)]);
        let map = parse(&objects_map(&[object(1, "Door", &extra)]));
        assert!(map.entities[0].fields.is_empty());
    }

    #[test]
    fn rejects_malformed_property_values() {
        for (name, kind, value) in [
            ("v", "int", "1.5"),
            ("v", "float", r#""1""#),
            ("v", "bool", "0"),
            ("v", "string", "1"),
            ("dest", "string", r#""8""#),
            ("dest", "string", r#""8,4,2""#),
            ("dest", "string", r#""a,b""#),
            ("dest", "string", r#""inf,0""#),
            ("waypoints", "string", r#""0,0;1""#),
        ] {
            let extra = properties(&[property(name, kind, value)]);
            assert_invalid_type(&objects_map(&[object(1, "Prop", &extra)]));
        }
        let layer = tile_layer(
            "Decor",
            &[0; 8],
            &properties(&[property("collision", "string", r#""true""#)]),
        );
        assert_invalid_type(&map_json("", &terrain(), &[layer]));
    }

    #[test]
    fn prefers_an_id_property_then_a_room_name_then_the_object_number() {
        let id = |value: &str| properties(&[property("id", "string", value)]);
        let named = |extra: &str| format!(r#","name":"hall"{extra}"#);
        let map = parse(&objects_map(&[
            object(1, "Door", &named(&id(r#""door_a""#))),
            object(2, "Door", &named("")),
            object(3, "Door", &id(r#""""#)),
            object(4, "Room", &named("")),
            object(5, "Room", &named(&id(r#""cellar""#))),
            object(6, "Room", ""),
        ]));
        let entities: Vec<_> = map.entities.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(entities, ["door_a", "obj_2", "obj_3"]);
        let rooms: Vec<_> = map.rooms.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(rooms, ["hall", "cellar", "obj_6"]);
        assert_eq!(map.rooms[0].min, Vec2::new(16.0, 12.0));
        assert_eq!(map.rooms[0].max, Vec2::new(24.0, 24.0));
    }

    #[test]
    fn rejects_rooms_with_the_same_name() {
        let rooms = [1, 2].map(|number| object(number, "Room", r#","name":"hall""#));
        assert_eq!(
            error(&objects_map(&rooms)),
            MapLoadError::DuplicateEntityId("hall".to_owned())
        );
    }

    #[test]
    fn falls_back_to_one_room_covering_the_map() {
        let map = parse(&objects_map(&[object(1, "Prop", "")]));
        assert_eq!(
            map.rooms,
            [RoomBounds {
                id: "default".to_owned(),
                min: Vec2::ZERO,
                max: Vec2::new(64.0, 32.0),
            }]
        );
    }

    #[test]
    fn routes_triggers_away_from_entities() {
        let configured = properties(&[
            property("id", "string", r#""t1""#),
            property("event", "string", r#""on_interact""#),
            property("actions", "string", r#""open_door:a; bogus:1;shake:2;""#),
            property("once", "bool", "false"),
        ]);
        let map = parse(&objects_map(&[
            object(1, "Trigger", &configured),
            object(
                2,
                "TriggerVolume",
                &properties(&[property("actions", "string", r#""camera_mode:smooth""#)]),
            ),
            object(3, "Door", ""),
        ]));

        let ids: Vec<_> = map.entities.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["obj_3"]);
        assert_eq!(map.triggers.len(), 2);

        let first = &map.triggers[0];
        assert_eq!(first.id, "t1");
        assert_eq!(first.min, Vec2::new(16.0, 12.0));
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
        assert_eq!(second.id, "obj_2");
        assert_eq!(second.event, TriggerEvent::OnEnter);
        assert_eq!(
            second.actions,
            [SceneAction::SetCameraMode(CameraModePreset::SmoothFollow)]
        );
        assert!(second.once);
    }

    #[test]
    fn rejects_malformed_trigger_fields() {
        for bad in [
            property("event", "string", r#""on_intract""#),
            property("event", "int", "1"),
            property("actions", "int", "1"),
            property("once", "string", r#""false""#),
        ] {
            let extra = properties(std::slice::from_ref(&bad));
            assert_invalid_type(&objects_map(&[object(1, "Trigger", &extra)]));
        }
    }

    #[test]
    fn rejects_duplicate_final_ids_across_entities_and_triggers() {
        let id = |value: &str| properties(&[property("id", "string", value)]);
        for (objects, duplicate) in [
            (
                [object(1, "Door", &id(r#""obj_9""#)), object(9, "Door", "")],
                "obj_9",
            ),
            (
                [
                    object(1, "Door", &id(r#""x""#)),
                    object(2, "Trigger", &id(r#""x""#)),
                ],
                "x",
            ),
            (
                [object(3, "Trigger", ""), object(3, "Trigger", "")],
                "obj_3",
            ),
        ] {
            // The objects sit in separate groups.
            let layers = objects.map(|o| object_group("", &[o]));
            assert_eq!(
                error(&map_json("", &terrain(), &layers)),
                MapLoadError::DuplicateEntityId(duplicate.to_owned())
            );
        }
    }

    #[test]
    fn rejects_broken_documents() {
        assert!(matches!(error("{"), MapLoadError::Json(_)));
        assert!(matches!(error("{}"), MapLoadError::MissingField(_)));
        let unknown = r#"{"type":"mystery"}"#.to_owned();
        assert_invalid_type(&map_json("", &terrain(), &[unknown]));
        for data in [
            r#","data":[-1]"#,
            r#","data":[4294967296]"#,
            r#","data":{}"#,
        ] {
            let layer = tile_layer("Decor", &[], &format!(r#","width":1{data}"#));
            assert_invalid_type(&map_json(r#","width":1,"height":1"#, &terrain(), &[layer]));
        }
    }

    #[test]
    fn resolves_external_tileset_images_and_records_dependencies() {
        let dir = TempDir::new("external");
        let png = dir.write("art/props.png", "");
        let tsj = dir.write(
            "sets/props.tsj",
            &tileset(0, "props", r#","image":"../art/props.png""#),
        );
        let other = dir.write("other.json", &tileset(0, "other", ""));
        let entries = [
            r#"{"firstgid":1,"source":"sets/props.tsj"}"#.to_owned(),
            r#"{"firstgid":9,"source":"other.json"}"#.to_owned(),
        ];
        let layer = tile_layer("Decor", &[2, 9, 0, 0, 0, 0, 0, 0], "");
        let path = dir.write("map.tmj", &map_json("", &entries, &[layer]));

        let map = load_tiled(&path, &TiledMapping::default()).unwrap();

        assert_eq!(map.source_dir, dir.0);
        assert_eq!(map.dependencies, [tsj, other]);
        assert_eq!(map.tilesets[0].rel_path, Path::new("sets/../art/props.png"));
        assert_eq!(
            std::fs::canonicalize(map.source_dir.join(&map.tilesets[0].rel_path)).unwrap(),
            std::fs::canonicalize(png).unwrap()
        );
        assert_eq!(map.tilesets[1].rel_path, Path::new("art/other.png"));
        let ids: Vec<_> = map.layers[0]
            .tiles
            .iter()
            .map(|t| t.tileset_id.as_str())
            .collect();
        assert_eq!(ids, ["props", "other"]);
    }

    #[test]
    fn reports_the_file_that_failed_to_load() {
        let dir = TempDir::new("broken");
        let entry = r#"{"firstgid":1,"source":"bad.tsj"}"#.to_owned();
        let path = dir.write("map.tmj", &map_json("", &[entry], &[]));
        let load = |path: &Path| load_tiled(path, &TiledMapping::default()).unwrap_err();

        match load(&path) {
            MapLoadError::Io(message) => assert!(message.contains("bad.tsj"), "{message}"),
            other => panic!("{other}"),
        }
        dir.write("bad.tsj", "{");
        match load(&path) {
            MapLoadError::Json(err) => assert!(err.message.contains("bad.tsj"), "{err}"),
            other => panic!("{other}"),
        }
        match load(&dir.0.join("absent.tmj")) {
            MapLoadError::Io(message) => assert!(message.contains("absent.tmj"), "{message}"),
            other => panic!("{other}"),
        }
    }
}
