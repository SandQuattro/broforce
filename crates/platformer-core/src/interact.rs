//! Map entities and their interactions: pickups, switches, doors, teleporters,
//! elevators and triggers.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::assets::PngAssetCache;
use crate::camera::{CameraRig, CameraShake};
use crate::cutscene::PlayCutsceneEvent;
use crate::physics::{LedgeState, MoveInput, MovingPlatform, MovingPlatforms, PlatformerBody};
use crate::tilemap::{
    EntitySpawn, FieldValue, SceneAction, TileKind, TileMap, TriggerEvent, WorldMap,
};

/// Spawned entities get unique depths in `[Z_BASE, Z_BASE + Z_SPAN)`.
const Z_BASE: f32 = 200.0;
const Z_SPAN: f32 = 90.0;
/// Depth between two spawned entities, shrunk when they would not fit.
const Z_STEP: f32 = 0.05;
/// Overlap of a door with a cell below this does not cover the cell.
const CELL_EPS: f32 = 1e-3;
/// Distance at which an elevator counts as arrived.
const ARRIVAL_EPS: f32 = 1e-3;
/// A wait shorter than this is over.
const WAIT_EPS: f32 = 1e-4;
const DEFAULT_RADIUS: f32 = 24.0;
const DEFAULT_ELEVATOR_SPEED: f32 = 60.0;
const DEFAULT_ELEVATOR_WAIT: f32 = 0.6;
const DEFAULT_DECK_HEIGHT: f32 = 8.0;

/// An item was picked up.
#[derive(Message, Debug, Clone)]
pub struct PickupEvent {
    pub item_id: String,
    pub label: String,
    pub cutscene: Option<String>,
}

/// A locked door or teleporter was used without its item.
#[derive(Message, Debug, Clone)]
pub struct DoorLockedEvent {
    pub door_id: String,
    pub required_item: String,
}

/// A `custom:<name>:<payload>` scene action, for the game to handle.
#[derive(Message, Debug, Clone)]
pub struct SceneActionEvent {
    pub name: String,
    pub payload: String,
}

/// How an entity kind looks.
#[derive(Debug, Clone)]
pub struct EntitySpriteSpec {
    pub path: PathBuf,
    pub rect: Option<Rect>,
    pub size: Vec2,
    pub anchor: Anchor,
}

/// Sprites by entity kind and optional sub key.
#[derive(Resource, Default, Debug, Clone)]
pub struct EntitySpriteRegistry {
    specs: HashMap<String, HashMap<Option<String>, EntitySpriteSpec>>,
}

impl EntitySpriteRegistry {
    pub fn register(
        &mut self,
        kind: impl Into<String>,
        sub_key: Option<String>,
        spec: EntitySpriteSpec,
    ) {
        self.specs
            .entry(kind.into())
            .or_default()
            .insert(sub_key, spec);
    }

    /// The sprite of `(kind, sub_key)`, else the one of `kind` alone.
    pub fn resolve(&self, kind: &str, sub_key: Option<&str>) -> Option<&EntitySpriteSpec> {
        let specs = self.specs.get(kind)?;
        specs
            .get(&sub_key.map(str::to_owned))
            .or_else(|| specs.get(&None))
    }
}

/// Items the player owns.
#[derive(Resource, Default, Debug, Clone)]
pub struct Inventory {
    pub items: HashSet<String>,
}

impl Inventory {
    /// Returns `false` when the item was already owned.
    pub fn insert(&mut self, id: impl Into<String>) -> bool {
        self.items.insert(id.into())
    }

    pub fn contains(&self, id: &str) -> bool {
        self.items.contains(id)
    }
}

/// Actions waiting for [`dispatch_scene_actions`].
#[derive(Resource, Default, Debug, Clone)]
pub struct PendingSceneActions {
    pub actions: Vec<SceneAction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreservedElevator {
    pub active: bool,
    pub current: usize,
    pub direction: i8,
    pub pos: Vec2,
}

/// Entity state by id that outlives a map reload.
#[derive(Default, Debug, Clone)]
pub struct PreservedWorldState {
    pub doors: HashMap<String, bool>,
    pub switches: HashMap<String, bool>,
    pub triggers: HashMap<String, bool>,
    pub elevators: HashMap<String, PreservedElevator>,
}

/// Marks every entity spawned by [`spawn_world_entities`].
#[derive(Component, Debug, Clone, Copy)]
pub struct WorldEntity;

#[derive(Component, Debug, Clone)]
pub struct PickupItem {
    pub id: String,
    pub item_id: String,
    pub label: String,
    pub cutscene: Option<String>,
    pub require_interact: bool,
    pub pos: Vec2,
    pub size: Vec2,
}

#[derive(Debug, Clone)]
pub enum InteractableKind {
    Switch {
        targets: Vec<String>,
        toggled: bool,
        one_shot: bool,
    },
    Door {
        required_item: Option<String>,
        open: bool,
        manual_open: bool,
        pending_close: bool,
        cells: Vec<(usize, usize)>,
        original_cells: Vec<(usize, usize, TileKind)>,
        bounds: Rect,
    },
    Teleporter {
        dest: Vec2,
        required_item: Option<String>,
    },
}

/// Something a body uses with the interact button.
#[derive(Component, Debug, Clone)]
pub struct Interactable {
    pub id: String,
    pub pos: Vec2,
    pub radius: f32,
    pub prompt: String,
    pub kind: InteractableKind,
}

impl Interactable {
    /// Whether the interact button does anything here.
    fn usable(&self) -> bool {
        match self.kind {
            InteractableKind::Switch {
                toggled, one_shot, ..
            } => !(one_shot && toggled),
            InteractableKind::Door { manual_open, .. } => manual_open,
            InteractableKind::Teleporter { .. } => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ElevatorMode {
    #[default]
    PingPong,
    Loop,
    Once,
}

/// A one-way deck moving between waypoints.
#[derive(Component, Debug, Clone)]
pub struct Elevator {
    pub id: String,
    pub waypoints: Vec<Vec2>,
    pub current: usize,
    pub direction: i8,
    pub speed: f32,
    pub wait_secs: f32,
    pub wait_timer: f32,
    pub mode: ElevatorMode,
    pub active: bool,
    /// Center of the deck.
    pub pos: Vec2,
    pub deck_size: Vec2,
}

impl Elevator {
    /// Applies state saved before a reload. The position is kept only while it
    /// still fits the path, `margin` around the waypoints included.
    fn restore(&mut self, saved: &PreservedElevator, margin: f32) {
        let last = self.waypoints.len().saturating_sub(1);
        let min = self.waypoints.iter().copied().reduce(Vec2::min);
        let max = self.waypoints.iter().copied().reduce(Vec2::max);
        let on_path = min.zip(max).is_some_and(|(min, max)| {
            Rect::from_corners(min - margin, max + margin).contains(saved.pos)
        });
        self.active = saved.active;
        self.current = saved.current.min(last);
        self.direction = if saved.direction < 0 { -1 } else { 1 };
        // An index past the end means the path got shorter.
        if on_path && saved.current <= last {
            self.pos = saved.pos;
        }
    }

    /// Moves one step towards the current waypoint and returns the
    /// displacement. A rising step that `pinned` rejects is not taken.
    fn advance(&mut self, dt: f32, pinned: impl FnOnce(Vec2) -> bool) -> Vec2 {
        if !self.active || self.waypoints.len() < 2 || dt <= 0.0 {
            return Vec2::ZERO;
        }
        if self.wait_timer > WAIT_EPS {
            self.wait_timer -= dt;
            return Vec2::ZERO;
        }
        let reach = self.speed * dt;
        if reach.is_nan() || reach <= 0.0 {
            return Vec2::ZERO;
        }
        let target = self.waypoints[self.current.min(self.waypoints.len() - 1)];
        let remaining = target - self.pos;
        let arrives = remaining.length() <= reach + ARRIVAL_EPS;
        let delta = if arrives {
            remaining
        } else {
            remaining.normalize() * reach
        };
        if delta.y > 0.0 && pinned(delta) {
            return Vec2::ZERO;
        }
        if arrives {
            self.pos = target;
            self.wait_timer = self.wait_secs.max(0.0);
            self.next_waypoint();
        } else {
            self.pos += delta;
        }
        delta
    }

    fn next_waypoint(&mut self) {
        let last = self.waypoints.len() - 1;
        let current = self.current.min(last);
        let forward = self.direction >= 0;
        let at_end = current == if forward { last } else { 0 };
        let onward = |forward: bool| if forward { current + 1 } else { current - 1 };
        match self.mode {
            ElevatorMode::Once if at_end => self.active = false,
            ElevatorMode::Loop if at_end => self.current = if forward { 0 } else { last },
            ElevatorMode::PingPong if at_end => {
                self.direction = if forward { -1 } else { 1 };
                self.current = onward(!forward);
            }
            _ => self.current = onward(forward),
        }
    }
}

#[derive(Component, Debug, Clone)]
pub struct TriggerVolume {
    pub id: String,
    pub min: Vec2,
    pub max: Vec2,
    pub event: TriggerEvent,
    pub actions: Vec<SceneAction>,
    pub once: bool,
    pub fired: bool,
    pub player_inside: bool,
}

/// Spawns the entities and triggers of `world_map` and stamps closed doors into
/// its tilemap. The map has to be freshly loaded: door cells remember what they
/// covered. Sprites are attached when all three render arguments are present.
pub fn spawn_world_entities(
    commands: &mut Commands,
    world_map: &mut WorldMap,
    sprites: Option<&EntitySpriteRegistry>,
    images: Option<&mut Assets<Image>>,
    png_cache: Option<&mut PngAssetCache>,
    inventory: &Inventory,
    preserved: &PreservedWorldState,
) {
    let count = world_map.entities.len() + world_map.triggers.len();
    let tile_size = world_map.tilemap.tile_size;
    let mut spawner = Spawner {
        commands,
        visuals: match (sprites, images, png_cache) {
            (Some(sprites), Some(images), Some(cache)) => Some((sprites, images, cache)),
            _ => None,
        },
        z_step: (Z_SPAN / count.max(1) as f32).min(Z_STEP),
        spawned: 0,
    };
    // Stamped after the loop, so that every door sees the unstamped map.
    let mut closed_cells = Vec::new();

    for spawn in &world_map.entities {
        match spawn.kind.as_str() {
            "PlayerSpawn" => {}
            "Pickup" => {
                let Some(pickup) = pickup_item(spawn, tile_size) else {
                    warn!("skipping pickup {:?} without an item_id", spawn.id);
                    continue;
                };
                if !inventory.contains(&pickup.item_id) {
                    let sub_key = Some(pickup.item_id.as_str());
                    spawner.spawn(spawn.pos, "Pickup", sub_key).insert(pickup);
                }
            }
            "Switch" => {
                let toggled = preserved.switches.get(&spawn.id).copied();
                let kind = InteractableKind::Switch {
                    targets: list(spawn, "targets", "an array of strings", |v| match v {
                        FieldValue::String(id) if !id.is_empty() => Some(id.clone()),
                        _ => None,
                    }),
                    toggled: toggled.unwrap_or(false),
                    one_shot: flag(spawn, "one_shot", false),
                };
                spawner
                    .spawn(spawn.pos, "Switch", None)
                    .insert(interactable(spawn, "USE", kind));
            }
            "Door" => {
                let cells = door_cells(&world_map.tilemap, spawn);
                if spawn.size.min_element() <= 0.0 {
                    warn!("door {:?} has no size and covers no cell", spawn.id);
                }
                let original_cells = cells
                    .iter()
                    .map(|&(col, row)| {
                        let kind = world_map.tilemap.get(col as isize, row as isize);
                        (col, row, kind)
                    })
                    .collect();
                // The stamped cells, so that no body in one of them is missed.
                let bounds = cells
                    .iter()
                    .map(|&(col, row)| world_map.tilemap.cell_bounds(col, row))
                    .reduce(|all, cell| all.union(cell))
                    .unwrap_or_else(|| area(spawn.pos, spawn.size));
                let open = door_open(spawn, preserved);
                if !open {
                    closed_cells.extend_from_slice(&cells);
                }
                let kind = InteractableKind::Door {
                    required_item: text(spawn, "required_item").map(str::to_owned),
                    open,
                    manual_open: flag(spawn, "manual_open", true),
                    pending_close: false,
                    cells,
                    original_cells,
                    bounds,
                };
                spawner
                    .spawn(spawn.pos, "Door", None)
                    .insert(interactable(spawn, "OPEN", kind));
            }
            "Teleporter" => {
                let dest = field(spawn, "dest", "a point", |v| match v {
                    FieldValue::Point(point) => Some(*point),
                    _ => None,
                });
                let kind = InteractableKind::Teleporter {
                    dest: dest.unwrap_or(spawn.pos),
                    required_item: text(spawn, "required_item").map(str::to_owned),
                };
                spawner
                    .spawn(spawn.pos, "Teleporter", None)
                    .insert(interactable(spawn, "TELEPORT", kind));
            }
            "Elevator" => {
                let mut elevator = elevator(spawn, tile_size);
                if let Some(saved) = preserved.elevators.get(&spawn.id) {
                    elevator.restore(saved, tile_size);
                }
                spawner
                    .spawn(elevator.pos, "Elevator", None)
                    .insert(elevator);
            }
            other => debug!("no component for entity {:?} of kind {other:?}", spawn.id),
        }
    }

    for zone in &world_map.triggers {
        let fired = preserved.triggers.get(&zone.id).copied();
        spawner
            .spawn((zone.min + zone.max) * 0.5, "Trigger", None)
            .insert(TriggerVolume {
                id: zone.id.clone(),
                min: zone.min,
                max: zone.max,
                event: zone.event.clone(),
                actions: zone.actions.clone(),
                once: zone.once,
                fired: fired.unwrap_or(false),
                player_inside: false,
            });
    }

    for (col, row) in closed_cells {
        world_map.tilemap.set(col, row, TileKind::Solid);
    }
}

/// Spawns world entities, each at its own depth and with its sprite.
struct Spawner<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    visuals: Option<(
        &'a EntitySpriteRegistry,
        &'a mut Assets<Image>,
        &'a mut PngAssetCache,
    )>,
    z_step: f32,
    spawned: usize,
}

impl Spawner<'_, '_, '_> {
    fn spawn(&mut self, at: Vec2, kind: &str, sub_key: Option<&str>) -> EntityCommands<'_> {
        let z = Z_BASE + self.spawned as f32 * self.z_step;
        self.spawned += 1;
        let mut entity = self
            .commands
            .spawn((WorldEntity, Transform::from_translation(at.extend(z))));
        if let Some((sprites, images, cache)) = &mut self.visuals
            && let Some(spec) = sprites.resolve(kind, sub_key)
        {
            let sprite = Sprite {
                image: cache.load_png(&spec.path, images).handle,
                rect: spec.rect,
                custom_size: Some(spec.size),
                ..default()
            };
            entity.insert((sprite, spec.anchor));
        }
        entity
    }
}

/// Reads an optional field. A value `read` rejects is reported and ignored.
fn field<'a, T>(
    spawn: &'a EntitySpawn,
    name: &str,
    expected: &str,
    read: impl FnOnce(&'a FieldValue) -> Option<T>,
) -> Option<T> {
    let value = read(spawn.fields.get(name)?);
    if value.is_none() {
        warn!(
            "{} {:?}: field {name:?} must be {expected}; using the default",
            spawn.kind, spawn.id
        );
    }
    value
}

fn flag(spawn: &EntitySpawn, name: &str, default: bool) -> bool {
    field(spawn, name, "a bool", |value| match value {
        FieldValue::Bool(flag) => Some(*flag),
        _ => None,
    })
    .unwrap_or(default)
}

fn number(spawn: &EntitySpawn, name: &str) -> Option<f32> {
    field(spawn, name, "a number", |value| {
        let number = match value {
            FieldValue::Float(number) => *number as f32,
            FieldValue::Int(number) => *number as f32,
            _ => return None,
        };
        number.is_finite().then_some(number)
    })
}

/// An empty string counts as unset.
fn text<'a>(spawn: &'a EntitySpawn, name: &str) -> Option<&'a str> {
    field(spawn, name, "a string", |value| match value {
        FieldValue::String(text) => Some(text.as_str()),
        _ => None,
    })
    .filter(|text| !text.is_empty())
}

/// The items of an array field that `item` accepts.
fn list<T>(
    spawn: &EntitySpawn,
    name: &str,
    expected: &str,
    item: impl Fn(&FieldValue) -> Option<T>,
) -> Vec<T> {
    let items = field(spawn, name, expected, |value| match value {
        FieldValue::Array(items) => Some(items),
        _ => None,
    });
    let Some(items) = items else {
        return Vec::new();
    };
    let read: Vec<T> = items.iter().filter_map(item).collect();
    if read.len() < items.len() {
        warn!(
            "{} {:?}: field {name:?} must be {expected}; skipping the other items",
            spawn.kind, spawn.id
        );
    }
    read
}

/// The cells a door covers; none when it has no size.
pub(crate) fn door_cells(tilemap: &TileMap, door: &EntitySpawn) -> Vec<(usize, usize)> {
    if door.size.min_element() > 0.0 {
        cells_in(tilemap, area(door.pos, door.size))
    } else {
        Vec::new()
    }
}

/// Whether a door spawns open: as saved before a reload, else as authored.
pub(crate) fn door_open(door: &EntitySpawn, preserved: &PreservedWorldState) -> bool {
    let authored = flag(door, "open", false);
    preserved.doors.get(&door.id).copied().unwrap_or(authored)
}

/// The box of an entity placed at its bottom center.
fn area(pos: Vec2, size: Vec2) -> Rect {
    Rect::new(
        pos.x - size.x * 0.5,
        pos.y,
        pos.x + size.x * 0.5,
        pos.y + size.y,
    )
}

/// True when the boxes share some area; touching edges do not count.
fn overlaps(a: Rect, b: Rect) -> bool {
    a.min.cmplt(b.max).all() && a.max.cmpgt(b.min).all()
}

/// Cells of the map that `area` overlaps.
fn cells_in(tilemap: &TileMap, area: Rect) -> Vec<(usize, usize)> {
    let ts = tilemap.tile_size;
    // Clamped to the map before iterating: the area may be arbitrarily large.
    let axis = |min: f32, max: f32, len: usize| {
        let first = ((min + CELL_EPS) / ts).floor().max(0.0) as usize;
        let end = ((max - CELL_EPS) / ts).ceil().clamp(0.0, len as f32) as usize;
        first..end
    };
    let cols = axis(area.min.x, area.max.x, tilemap.width);
    axis(area.min.y, area.max.y, tilemap.height)
        .flat_map(|row| cols.clone().map(move |col| (col, row)))
        .collect()
}

fn pickup_item(spawn: &EntitySpawn, tile_size: f32) -> Option<PickupItem> {
    let item_id = text(spawn, "item_id")?;
    // A point object still has to be reachable.
    let side = |side: f32| if side > 0.0 { side } else { tile_size };
    Some(PickupItem {
        id: spawn.id.clone(),
        item_id: item_id.to_owned(),
        label: text(spawn, "label").unwrap_or(item_id).to_owned(),
        cutscene: text(spawn, "cutscene").map(str::to_owned),
        require_interact: flag(spawn, "require_interact", false),
        pos: spawn.pos,
        size: Vec2::new(side(spawn.size.x), side(spawn.size.y)),
    })
}

fn interactable(spawn: &EntitySpawn, prompt: &str, kind: InteractableKind) -> Interactable {
    Interactable {
        id: spawn.id.clone(),
        pos: spawn.pos,
        radius: number(spawn, "radius").unwrap_or(DEFAULT_RADIUS),
        prompt: text(spawn, "prompt").unwrap_or(prompt).to_owned(),
        kind,
    }
}

fn elevator(spawn: &EntitySpawn, tile_size: f32) -> Elevator {
    let side = |name: &str, size: f32, fallback: f32| {
        number(spawn, name)
            .filter(|&side| side > 0.0)
            .or(Some(size).filter(|&side| side > 0.0))
            .unwrap_or(fallback)
    };
    let deck_size = Vec2::new(
        side("deck_w", spawn.size.x, tile_size * 2.0),
        side("deck_h", spawn.size.y, DEFAULT_DECK_HEIGHT),
    );
    let mut waypoints = list(spawn, "waypoints", "an array of points", |v| match v {
        FieldValue::Point(point) => Some(*point),
        _ => None,
    });
    if waypoints.is_empty() {
        waypoints.push(spawn.pos + Vec2::new(0.0, deck_size.y * 0.5));
    }
    let mode = match text(spawn, "mode") {
        None | Some("ping_pong") => ElevatorMode::PingPong,
        Some("loop") => ElevatorMode::Loop,
        Some("once") => ElevatorMode::Once,
        Some(other) => {
            warn!("elevator {:?}: unknown mode {other:?}", spawn.id);
            ElevatorMode::PingPong
        }
    };
    Elevator {
        id: spawn.id.clone(),
        current: usize::from(waypoints.len() > 1),
        direction: 1,
        speed: number(spawn, "speed").unwrap_or(DEFAULT_ELEVATOR_SPEED),
        wait_secs: number(spawn, "wait_secs").unwrap_or(DEFAULT_ELEVATOR_WAIT),
        wait_timer: 0.0,
        mode,
        active: flag(spawn, "active", true),
        pos: waypoints[0],
        deck_size,
        waypoints,
    }
}

/// Opens or closes a door. Closing waits while a body is in the doorway.
/// Returns the cells to rewrite when the door moved.
fn move_door(
    kind: &mut InteractableKind,
    open_wanted: bool,
    bodies: &[Rect],
    world_map: &Option<ResMut<WorldMap>>,
) -> Vec<(usize, usize, TileKind)> {
    let InteractableKind::Door {
        open,
        pending_close,
        original_cells,
        bounds,
        ..
    } = kind
    else {
        return Vec::new();
    };
    *pending_close = !open_wanted && *open && bodies.iter().any(|&body| overlaps(body, *bounds));
    if *pending_close || *open == open_wanted {
        return Vec::new();
    }
    *open = open_wanted;
    if !open_wanted && let Some(world_map) = world_map {
        // The doorway may have changed while it was open, as when a tile in it
        // was destroyed. A solid cell may belong to another closed door.
        for (col, row, original) in original_cells.iter_mut() {
            let kind = world_map.tilemap.get(*col as isize, *row as isize);
            if kind != TileKind::Solid {
                *original = kind;
            }
        }
    }
    original_cells.clone()
}

/// Rewrites door cells: solid while any closed door covers one, else what the
/// map had there.
fn stamp_doors(
    world_map: &mut Option<ResMut<WorldMap>>,
    interactables: &Query<&mut Interactable>,
    cells: &[(usize, usize, TileKind)],
) {
    let Some(world_map) = world_map else {
        return;
    };
    for &(col, row, original) in cells {
        let covered = interactables.iter().any(|interactable| {
            matches!(
                &interactable.kind,
                InteractableKind::Door { open: false, cells, .. } if cells.contains(&(col, row))
            )
        });
        let kind = if covered { TileKind::Solid } else { original };
        world_map.tilemap.set(col, row, kind);
    }
}

/// Collects the pickups that bodies overlap. A pickup with `require_interact`
/// also needs the interact button.
pub fn update_pickups(
    mut commands: Commands,
    mut inventory: ResMut<Inventory>,
    pickups: Query<(Entity, &PickupItem)>,
    bodies: Query<(&PlatformerBody, &MoveInput)>,
    mut picked: MessageWriter<PickupEvent>,
    mut cutscenes: MessageWriter<PlayCutsceneEvent>,
) {
    for (entity, pickup) in &pickups {
        let area = area(pickup.pos, pickup.size);
        let taken = bodies.iter().any(|(body, input)| {
            overlaps(body.aabb(), area) && (!pickup.require_interact || input.interact_just_pressed)
        });
        if !taken {
            continue;
        }
        inventory.insert(pickup.item_id.clone());
        picked.write(PickupEvent {
            item_id: pickup.item_id.clone(),
            label: pickup.label.clone(),
            cutscene: pickup.cutscene.clone(),
        });
        if let Some(id) = &pickup.cutscene {
            cutscenes.write(PlayCutsceneEvent { id: id.clone() });
        }
        commands.entity(entity).despawn();
    }
}

/// Finishes pending door closes, then gives each interact press to the nearest
/// usable [`Interactable`] in reach, ties going to the lowest id. A used press is
/// consumed.
pub fn update_interactables(
    mut world_map: Option<ResMut<WorldMap>>,
    inventory: Res<Inventory>,
    mut pending: ResMut<PendingSceneActions>,
    mut interactables: Query<&mut Interactable>,
    mut bodies: Query<(&mut PlatformerBody, &mut MoveInput)>,
    mut locked: MessageWriter<DoorLockedEvent>,
) {
    let areas: Vec<Rect> = bodies.iter().map(|(body, _)| body.aabb()).collect();
    let mut moved_cells = Vec::new();

    for mut interactable in &mut interactables {
        if let InteractableKind::Door {
            pending_close: true,
            ..
        } = interactable.kind
        {
            moved_cells.extend(move_door(&mut interactable.kind, false, &areas, &world_map));
        }
    }

    for (mut body, mut input) in &mut bodies {
        if !input.interact_just_pressed {
            continue;
        }
        let from = body.pos;
        let nearest = interactables
            .iter_mut()
            .filter(|i| i.usable() && from.distance(i.pos) <= i.radius)
            .min_by(|a, b| {
                let by_distance = from.distance(a.pos).total_cmp(&from.distance(b.pos));
                by_distance.then_with(|| a.id.cmp(&b.id))
            });
        let Some(nearest) = nearest else {
            continue;
        };
        input.interact_just_pressed = false;

        let nearest = nearest.into_inner();
        let mut lock = |required_item: &str| {
            locked.write(DoorLockedEvent {
                door_id: nearest.id.clone(),
                required_item: required_item.to_owned(),
            });
        };
        match &mut nearest.kind {
            InteractableKind::Switch {
                targets, toggled, ..
            } => {
                *toggled = !*toggled;
                let toggles = targets.iter().cloned().map(SceneAction::ToggleTarget);
                pending.actions.extend(toggles);
            }
            InteractableKind::Door {
                required_item,
                open,
                pending_close,
                ..
            } => {
                let opening = !*open || *pending_close;
                let missing = required_item
                    .as_deref()
                    .filter(|item| opening && !inventory.contains(item));
                if let Some(item) = missing {
                    lock(item);
                } else {
                    moved_cells.extend(move_door(&mut nearest.kind, opening, &areas, &world_map));
                }
            }
            InteractableKind::Teleporter {
                dest,
                required_item,
            } => {
                let missing = required_item
                    .as_deref()
                    .filter(|item| !inventory.contains(item));
                if let Some(item) = missing {
                    lock(item);
                } else {
                    body.pos = *dest;
                    body.vel = Vec2::ZERO;
                    // Nothing held or stood on comes along.
                    body.ledge = LedgeState::None;
                    body.on_ladder = false;
                    body.on_moving_platform = None;
                    body.grounded = false;
                }
            }
        }
    }

    stamp_doors(&mut world_map, &interactables, &moved_cells);
}

/// Queues the actions of triggers activated this frame.
pub fn update_trigger_volumes(
    mut triggers: Query<&mut TriggerVolume>,
    bodies: Query<(&PlatformerBody, &MoveInput)>,
    mut picked: MessageReader<PickupEvent>,
    mut pending: ResMut<PendingSceneActions>,
) {
    let picked: Vec<&PickupEvent> = picked.read().collect();
    for mut trigger in &mut triggers {
        let area = Rect::from_corners(trigger.min, trigger.max);
        let (mut inside, mut pressed) = (false, false);
        for (body, input) in &bodies {
            if overlaps(body.aabb(), area) {
                inside = true;
                pressed |= input.interact_just_pressed;
            }
        }
        let activated = match &trigger.event {
            TriggerEvent::OnEnter => inside && !trigger.player_inside,
            TriggerEvent::OnInteract => pressed,
            TriggerEvent::OnItemPickup(item) => picked.iter().any(|e| &e.item_id == item),
        };
        trigger.player_inside = inside;
        if activated && !(trigger.once && trigger.fired) {
            pending.actions.extend_from_slice(&trigger.actions);
            trigger.fired = trigger.once;
        }
    }
}

/// Drops interact presses that nothing used, so none leaks into a later frame.
pub fn clear_interact_inputs(mut bodies: Query<&mut MoveInput>) {
    for mut input in &mut bodies {
        input.interact_just_pressed = false;
    }
}

/// Runs the queued [`SceneAction`]s.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_scene_actions(
    mut pending: ResMut<PendingSceneActions>,
    mut world_map: Option<ResMut<WorldMap>>,
    mut inventory: ResMut<Inventory>,
    mut shake: Option<ResMut<CameraShake>>,
    mut rig: Option<ResMut<CameraRig>>,
    mut interactables: Query<&mut Interactable>,
    mut elevators: Query<&mut Elevator>,
    bodies: Query<&PlatformerBody>,
    mut cutscenes: MessageWriter<PlayCutsceneEvent>,
    mut custom: MessageWriter<SceneActionEvent>,
) {
    if pending.actions.is_empty() {
        return;
    }
    let areas: Vec<Rect> = bodies.iter().map(PlatformerBody::aabb).collect();
    let mut moved_cells = Vec::new();

    for action in std::mem::take(&mut pending.actions) {
        // `None` toggles a door.
        let (target, open_wanted) = match &action {
            SceneAction::OpenDoor(id) => (id, Some(true)),
            SceneAction::CloseDoor(id) => (id, Some(false)),
            SceneAction::ToggleTarget(id) => (id, None),
            SceneAction::ActivateElevator(id) => {
                let mut found = false;
                for mut elevator in elevators.iter_mut().filter(|e| &e.id == id) {
                    elevator.active = true;
                    found = true;
                }
                if !found {
                    warn!("no elevator {id:?} to activate");
                }
                continue;
            }
            SceneAction::PlayCutscene(id) => {
                cutscenes.write(PlayCutsceneEvent { id: id.clone() });
                continue;
            }
            SceneAction::GiveItem(item) => {
                inventory.insert(item.clone());
                continue;
            }
            SceneAction::CameraShake(amount) => {
                if let Some(shake) = &mut shake {
                    shake.add(*amount);
                }
                continue;
            }
            SceneAction::SetCameraMode(preset) => {
                if let Some(rig) = &mut rig {
                    rig.mode = (*preset).into();
                }
                continue;
            }
            SceneAction::Custom { name, payload } => {
                custom.write(SceneActionEvent {
                    name: name.clone(),
                    payload: payload.clone(),
                });
                continue;
            }
        };

        let mut found = false;
        for mut interactable in &mut interactables {
            if &interactable.id == target
                && let InteractableKind::Door {
                    open,
                    pending_close,
                    ..
                } = interactable.kind
            {
                let open_wanted = open_wanted.unwrap_or(!open || pending_close);
                moved_cells.extend(move_door(
                    &mut interactable.kind,
                    open_wanted,
                    &areas,
                    &world_map,
                ));
                found = true;
            }
        }
        if open_wanted.is_none() {
            for mut elevator in elevators.iter_mut().filter(|e| &e.id == target) {
                elevator.active = !elevator.active;
                found = true;
            }
        }
        if !found {
            warn!("no target {target:?} for {action:?}");
        }
    }

    stamp_doors(&mut world_map, &interactables, &moved_cells);
}

/// Advances every elevator by one fixed step and replaces the decks in `moving`.
/// Call it before stepping the bodies; `dt = 0.0` only publishes the decks.
///
/// An elevator stops rising while that would push one of its riders into a solid
/// cell.
pub fn step_elevators_substep(
    tilemap: &TileMap,
    moving: &mut MovingPlatforms,
    elevators: &mut Query<(&mut Elevator, Option<&mut Transform>)>,
    bodies: &mut Query<&mut PlatformerBody>,
    dt: f32,
) {
    moving.platforms.clear();
    for (mut elevator, transform) in elevators.iter_mut() {
        let half = elevator.deck_size * 0.5;
        let prev_top_y = elevator.pos.y + half.y;
        let id = elevator.id.clone();
        let delta = elevator.advance(dt, |delta| {
            bodies.iter().any(|body| {
                body.on_moving_platform.as_deref() == Some(id.as_str())
                    && !PlatformerBody::is_aabb_clear(tilemap, body.pos + delta, body.active_half())
            })
        });
        let pos = elevator.pos;
        if let Some(mut transform) = transform {
            transform.translation.x = pos.x;
            transform.translation.y = pos.y;
        }
        moving.platforms.push(MovingPlatform {
            id,
            min_x: pos.x - half.x,
            max_x: pos.x + half.x,
            prev_top_y,
            cur_top_y: pos.y + half.y,
            delta,
        });
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::world::CommandQueue;

    use super::*;
    use crate::physics::{PhysicsConfig, step_body};
    use crate::tilemap::{CameraModePreset, TriggerZone};

    const DT: f32 = 1.0 / 60.0;
    /// Feet height of a body standing on the floor row.
    const FLOOR: f32 = 16.05;

    /// A 20x12 map of 16 px tiles with a solid floor in row 0.
    fn world_map(entities: Vec<EntitySpawn>, triggers: Vec<TriggerZone>) -> WorldMap {
        let mut tilemap = TileMap::new(20, 12, 16.0);
        for col in 0..20 {
            tilemap.set(col, 0, TileKind::Solid);
        }
        WorldMap {
            tile_size: 16.0,
            tilemap,
            rooms: Vec::new(),
            layers: Vec::new(),
            tilesets: Vec::new(),
            entities,
            triggers,
            source_dir: PathBuf::new(),
            dependencies: Vec::new(),
        }
    }

    fn entity(
        kind: &str,
        id: &str,
        pos: (f32, f32),
        size: (f32, f32),
        fields: &[(&str, FieldValue)],
    ) -> EntitySpawn {
        EntitySpawn {
            id: id.to_owned(),
            kind: kind.to_owned(),
            pos: pos.into(),
            size: size.into(),
            fields: fields
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
        }
    }

    fn text(value: &str) -> FieldValue {
        FieldValue::String(value.to_owned())
    }

    fn texts(values: &[&str]) -> FieldValue {
        FieldValue::Array(values.iter().map(|v| text(v)).collect())
    }

    fn points(values: &[(f32, f32)]) -> FieldValue {
        FieldValue::Array(
            values
                .iter()
                .map(|&v| FieldValue::Point(v.into()))
                .collect(),
        )
    }

    fn zone(
        id: &str,
        x: (f32, f32),
        event: TriggerEvent,
        actions: Vec<SceneAction>,
        once: bool,
    ) -> TriggerZone {
        TriggerZone {
            id: id.to_owned(),
            min: Vec2::new(x.0, 16.0),
            max: Vec2::new(x.1, 64.0),
            event,
            actions,
            once,
        }
    }

    /// A one tile wide, two tile high door in column `col`, on the floor.
    fn door(id: &str, col: usize, fields: &[(&str, FieldValue)]) -> EntitySpawn {
        let x = col as f32 * 16.0 + 8.0;
        entity("Door", id, (x, 16.0), (16.0, 32.0), fields)
    }

    fn switch(id: &str, x: f32, targets: &[&str]) -> EntitySpawn {
        entity(
            "Switch",
            id,
            (x, 16.0),
            (16.0, 16.0),
            &[("targets", texts(targets))],
        )
    }

    /// An elevator with a 32x8 deck whose center starts at the first waypoint.
    fn lift(id: &str, waypoints: &[(f32, f32)], fields: &[(&str, FieldValue)]) -> EntitySpawn {
        let mut fields: Vec<(&str, FieldValue)> = fields.to_vec();
        fields.push(("waypoints", points(waypoints)));
        entity("Elevator", id, waypoints[0], (32.0, 8.0), &fields)
    }

    /// Elevators and bodies stepped the way the physics schedule has to do it:
    /// both queries write `Transform`, so bodies exclude elevators.
    fn simulate(
        world_map: Res<WorldMap>,
        mut moving: ResMut<MovingPlatforms>,
        mut elevators: Query<(&mut Elevator, Option<&mut Transform>)>,
        mut bodies: Query<
            (&mut PlatformerBody, &MoveInput, Option<&mut Transform>),
            Without<Elevator>,
        >,
    ) {
        step_elevators_substep(
            &world_map.tilemap,
            &mut moving,
            &mut elevators,
            &mut bodies.transmute_lens::<&mut PlatformerBody>().query(),
            DT,
        );
        for (mut body, input, _) in &mut bodies {
            step_body(
                &mut body,
                input,
                &PhysicsConfig::default(),
                &world_map.tilemap,
                &moving,
                DT,
                true,
            );
        }
    }

    /// An app running the interaction chain, with no render or audio resources.
    fn app_without_map() -> App {
        let mut app = App::new();
        app.init_resource::<Inventory>()
            .init_resource::<PendingSceneActions>()
            .init_resource::<CameraShake>()
            .init_resource::<CameraRig>()
            .init_resource::<MovingPlatforms>()
            .add_message::<PickupEvent>()
            .add_message::<DoorLockedEvent>()
            .add_message::<SceneActionEvent>()
            .add_message::<PlayCutsceneEvent>()
            .add_systems(
                Update,
                (
                    update_pickups,
                    update_interactables,
                    update_trigger_volumes,
                    dispatch_scene_actions,
                    clear_interact_inputs,
                    simulate.run_if(resource_exists::<WorldMap>),
                )
                    .chain(),
            );
        app
    }

    /// Spawns the entities of `map` and makes it the live map.
    fn spawn(app: &mut App, mut map: WorldMap, preserved: &PreservedWorldState) {
        let inventory = app.world().resource::<Inventory>().clone();
        let mut queue = CommandQueue::default();
        spawn_world_entities(
            &mut Commands::new(&mut queue, app.world()),
            &mut map,
            None,
            None,
            None,
            &inventory,
            preserved,
        );
        queue.apply(app.world_mut());
        app.insert_resource(map);
    }

    fn app_with(entities: Vec<EntitySpawn>, triggers: Vec<TriggerZone>) -> App {
        let mut app = app_without_map();
        spawn(
            &mut app,
            world_map(entities, triggers),
            &PreservedWorldState::default(),
        );
        app
    }

    fn add_body(app: &mut App, x: f32) -> Entity {
        let body = PlatformerBody {
            pos: Vec2::new(x, FLOOR),
            grounded: true,
            ..default()
        };
        app.world_mut().spawn((body, MoveInput::default())).id()
    }

    fn body(app: &App, entity: Entity) -> &PlatformerBody {
        app.world().get::<PlatformerBody>(entity).expect("body")
    }

    fn move_to(app: &mut App, entity: Entity, x: f32) {
        let mut body = app.world_mut().get_mut::<PlatformerBody>(entity).unwrap();
        body.pos = Vec2::new(x, FLOOR);
        body.vel = Vec2::ZERO;
    }

    fn press(app: &mut App, entity: Entity) {
        app.world_mut()
            .get_mut::<MoveInput>(entity)
            .unwrap()
            .interact_just_pressed = true;
    }

    fn pressed(app: &App, entity: Entity) -> bool {
        app.world()
            .get::<MoveInput>(entity)
            .unwrap()
            .interact_just_pressed
    }

    /// Presses interact and runs one frame.
    fn interact(app: &mut App, entity: Entity) {
        press(app, entity);
        app.update();
    }

    fn drain<M: Message>(app: &mut App) -> Vec<M> {
        app.world_mut()
            .resource_mut::<Messages<M>>()
            .drain()
            .collect()
    }

    fn act(app: &mut App, actions: &[SceneAction]) {
        app.world_mut()
            .resource_mut::<PendingSceneActions>()
            .actions
            .extend_from_slice(actions);
        app.update();
    }

    fn all<C: Component + Clone>(app: &mut App) -> Vec<C> {
        app.world_mut()
            .query::<&C>()
            .iter(app.world())
            .cloned()
            .collect()
    }

    fn interactable(app: &mut App, id: &str) -> Interactable {
        all::<Interactable>(app)
            .into_iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("no interactable {id}"))
    }

    /// `(open, pending_close)` of a door.
    fn door_state(app: &mut App, id: &str) -> (bool, bool) {
        match interactable(app, id).kind {
            InteractableKind::Door {
                open,
                pending_close,
                ..
            } => (open, pending_close),
            other => panic!("{id} is not a door: {other:?}"),
        }
    }

    fn toggled(app: &mut App, id: &str) -> bool {
        match interactable(app, id).kind {
            InteractableKind::Switch { toggled, .. } => toggled,
            other => panic!("{id} is not a switch: {other:?}"),
        }
    }

    fn elevator(app: &mut App, id: &str) -> Elevator {
        all::<Elevator>(app)
            .into_iter()
            .find(|e| e.id == id)
            .unwrap_or_else(|| panic!("no elevator {id}"))
    }

    fn cell(app: &App, col: isize, row: isize) -> TileKind {
        app.world().resource::<WorldMap>().tilemap.get(col, row)
    }

    #[test]
    fn registry_resolves_the_sub_key_and_falls_back_to_the_kind() {
        let spec = |path: &str| EntitySpriteSpec {
            path: PathBuf::from(path),
            rect: None,
            size: Vec2::splat(16.0),
            anchor: Anchor::BOTTOM_CENTER,
        };
        let mut registry = EntitySpriteRegistry::default();
        registry.register("Pickup", None, spec("any.png"));
        registry.register("Pickup", Some("key".to_owned()), spec("key.png"));

        for (kind, sub_key, expected) in [
            ("Pickup", Some("key"), Some("key.png")),
            ("Pickup", Some("cube"), Some("any.png")),
            ("Pickup", None, Some("any.png")),
            ("Door", Some("key"), None),
        ] {
            let path = registry
                .resolve(kind, sub_key)
                .map(|s| s.path.to_str().unwrap());
            assert_eq!(path, expected, "{kind} {sub_key:?}");
        }
    }

    #[test]
    fn inventory_reports_new_items_once() {
        let mut inventory = Inventory::default();
        assert!(!inventory.contains("key"));
        assert!(inventory.insert("key"));
        assert!(!inventory.insert("key".to_owned()));
        assert!(inventory.contains("key"));
    }

    #[test]
    fn spawned_entities_have_defaults_a_marker_and_unique_z() {
        let entities = vec![
            entity("PlayerSpawn", "start", (40.0, 16.0), (0.0, 0.0), &[]),
            entity(
                "Pickup",
                "p",
                (40.0, 16.0),
                (8.0, 8.0),
                &[("item_id", text("key"))],
            ),
            entity("Switch", "s", (56.0, 16.0), (16.0, 16.0), &[]),
            door("d", 6, &[]),
            entity("Elevator", "e", (160.0, 16.0), (0.0, 0.0), &[]),
            entity("Teleporter", "t", (200.0, 16.0), (16.0, 32.0), &[]),
        ];
        let triggers = vec![zone("z", (0.0, 16.0), TriggerEvent::OnEnter, vec![], true)];
        let mut app = app_with(entities, triggers);

        let pickup = all::<PickupItem>(&mut app).remove(0);
        assert_eq!((pickup.label.as_str(), pickup.cutscene), ("key", None));
        assert!(!pickup.require_interact);

        for (id, prompt) in [("s", "USE"), ("d", "OPEN"), ("t", "TELEPORT")] {
            let found = interactable(&mut app, id);
            assert_eq!((found.radius, found.prompt.as_str()), (24.0, prompt));
        }
        let InteractableKind::Door {
            required_item,
            open,
            manual_open,
            cells,
            ..
        } = interactable(&mut app, "d").kind
        else {
            panic!("door expected");
        };
        assert_eq!((required_item, open, manual_open), (None, false, true));
        assert_eq!(cells, [(6, 1), (6, 2)]);
        let InteractableKind::Teleporter { dest, .. } = interactable(&mut app, "t").kind else {
            panic!("teleporter expected");
        };
        assert_eq!(dest, Vec2::new(200.0, 16.0));

        let lift = elevator(&mut app, "e");
        assert_eq!(lift.deck_size, Vec2::new(32.0, 8.0));
        assert_eq!(lift.pos, Vec2::new(160.0, 20.0));
        assert_eq!(lift.waypoints, [Vec2::new(160.0, 20.0)]);
        assert_eq!((lift.speed, lift.wait_secs), (60.0, 0.6));
        assert_eq!((lift.current, lift.direction), (0, 1));
        assert_eq!((lift.mode, lift.active), (ElevatorMode::PingPong, true));

        assert_eq!(all::<TriggerVolume>(&mut app).len(), 1);

        let mut query = app.world_mut().query::<(&Transform, Has<WorldEntity>)>();
        let mut depths = Vec::new();
        for (transform, marked) in query.iter(app.world()) {
            assert!(marked);
            depths.push(transform.translation.z);
        }
        assert_eq!(depths.len(), 6, "PlayerSpawn is not an entity");
        depths.sort_by(f32::total_cmp);
        assert!(depths.windows(2).all(|w| w[0] < w[1]), "{depths:?}");
        assert!(depths.iter().all(|z| (200.0..290.0).contains(z)));
    }

    #[test]
    fn z_stays_unique_and_in_range_for_many_entities() {
        let entities = (0..4000)
            .map(|i| entity("Switch", &format!("s{i}"), (8.0, 16.0), (0.0, 0.0), &[]))
            .collect();
        let mut app = app_with(entities, vec![]);
        let mut depths: Vec<f32> = all::<Transform>(&mut app)
            .iter()
            .map(|t| t.translation.z)
            .collect();
        depths.sort_by(f32::total_cmp);
        assert_eq!(depths.len(), 4000);
        assert!(depths.windows(2).all(|w| w[0] < w[1]));
        assert!(depths.iter().all(|z| (200.0..290.0).contains(z)));
    }

    #[test]
    fn missing_and_malformed_fields_fall_back_to_defaults() {
        let number = FieldValue::Int(7);
        let entities = vec![
            entity("Pickup", "no_item", (40.0, 16.0), (8.0, 8.0), &[]),
            entity(
                "Pickup",
                "bad_item",
                (40.0, 16.0),
                (8.0, 8.0),
                &[("item_id", number.clone())],
            ),
            entity(
                "Pickup",
                "point",
                (40.0, 16.0),
                (0.0, 0.0),
                &[
                    ("item_id", text("gem")),
                    ("label", number.clone()),
                    ("require_interact", text("yes")),
                    ("cutscene", text("")),
                ],
            ),
            entity(
                "Switch",
                "s",
                (56.0, 16.0),
                (16.0, 16.0),
                &[
                    ("targets", text("d")),
                    ("radius", text("far")),
                    ("one_shot", number.clone()),
                ],
            ),
            door(
                "d",
                6,
                &[("open", text("true")), ("required_item", text(""))],
            ),
            entity("Door", "flat", (140.0, 16.0), (0.0, 0.0), &[]),
            entity(
                "Elevator",
                "e",
                (160.0, 16.0),
                (0.0, 0.0),
                &[
                    ("waypoints", texts(&["1,2"])),
                    ("speed", FieldValue::Float(-5.0)),
                    ("mode", text("sideways")),
                    ("deck_w", FieldValue::Int(48)),
                    ("wait_secs", FieldValue::Float(-1.0)),
                ],
            ),
            entity(
                "Teleporter",
                "t",
                (200.0, 16.0),
                (16.0, 32.0),
                &[("dest", text("0,0"))],
            ),
            entity("Unknown", "u", (8.0, 16.0), (8.0, 8.0), &[]),
        ];
        let mut app = app_with(entities, vec![]);

        let pickups = all::<PickupItem>(&mut app);
        assert_eq!(pickups.len(), 1, "a pickup needs an item_id");
        assert_eq!(pickups[0].label, "gem");
        assert_eq!(pickups[0].cutscene, None);
        assert!(!pickups[0].require_interact);
        assert_eq!(pickups[0].size, Vec2::splat(16.0));

        let InteractableKind::Switch {
            targets, one_shot, ..
        } = interactable(&mut app, "s").kind
        else {
            panic!("switch expected");
        };
        assert!(targets.is_empty() && !one_shot);
        assert_eq!(interactable(&mut app, "s").radius, 24.0);
        assert_eq!(door_state(&mut app, "d"), (false, false));
        let InteractableKind::Door { required_item, .. } = interactable(&mut app, "d").kind else {
            panic!("door expected");
        };
        assert_eq!(required_item, None);
        let InteractableKind::Door { cells, .. } = interactable(&mut app, "flat").kind else {
            panic!("door expected");
        };
        assert!(cells.is_empty());

        let lift = elevator(&mut app, "e");
        assert_eq!(lift.deck_size, Vec2::new(48.0, 8.0));
        assert_eq!(lift.waypoints.len(), 1);
        assert_eq!((lift.speed, lift.wait_secs), (-5.0, -1.0));
        assert_eq!(lift.mode, ElevatorMode::PingPong);

        let InteractableKind::Teleporter { dest, .. } = interactable(&mut app, "t").kind else {
            panic!("teleporter expected");
        };
        assert_eq!(dest, Vec2::new(200.0, 16.0));
        app.update();
    }

    #[test]
    fn sprites_are_attached_when_render_resources_exist() {
        let spec = |name: &str| EntitySpriteSpec {
            path: std::env::temp_dir().join(format!("platformer-core-no-such-{name}.png")),
            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
            size: Vec2::splat(12.0),
            anchor: Anchor::BOTTOM_CENTER,
        };
        let mut registry = EntitySpriteRegistry::default();
        registry.register("Pickup", None, spec("any"));
        registry.register("Pickup", Some("key".to_owned()), spec("key"));
        let mut map = world_map(
            vec![
                entity(
                    "Pickup",
                    "p",
                    (40.0, 16.0),
                    (8.0, 8.0),
                    &[("item_id", text("key"))],
                ),
                entity("Switch", "s", (56.0, 16.0), (16.0, 16.0), &[]),
            ],
            vec![],
        );
        let mut images = Assets::<Image>::default();
        let mut cache = PngAssetCache::default();
        let mut world = World::new();
        let mut queue = CommandQueue::default();

        spawn_world_entities(
            &mut Commands::new(&mut queue, &world),
            &mut map,
            Some(&registry),
            Some(&mut images),
            Some(&mut cache),
            &Inventory::default(),
            &PreservedWorldState::default(),
        );
        queue.apply(&mut world);

        let image = cache
            .get(&spec("key").path)
            .expect("sub key sprite")
            .handle
            .clone();
        let mut query = world.query::<(&Sprite, &Anchor, &Transform)>();
        let spawned: Vec<_> = query.iter(&world).collect();
        assert_eq!(spawned.len(), 1, "the switch has no sprite registered");
        let (sprite, anchor, transform) = spawned[0];
        assert_eq!(sprite.image, image);
        assert_eq!(sprite.rect, Some(Rect::new(0.0, 0.0, 16.0, 16.0)));
        assert_eq!(sprite.custom_size, Some(Vec2::splat(12.0)));
        assert_eq!(*anchor, Anchor::BOTTOM_CENTER);
        assert_eq!(transform.translation.truncate(), Vec2::new(40.0, 16.0));
    }

    #[test]
    fn preserved_state_overrides_the_map() {
        let mut preserved = PreservedWorldState::default();
        preserved.switches.insert("s".to_owned(), true);
        preserved.doors.insert("d".to_owned(), true);
        preserved.triggers.insert("z".to_owned(), true);
        let saved = |current, pos: (f32, f32)| PreservedElevator {
            active: false,
            current,
            direction: -1,
            pos: pos.into(),
        };
        preserved
            .elevators
            .insert("kept".to_owned(), saved(0, (40.0, 60.0)));
        preserved
            .elevators
            .insert("shrunk".to_owned(), saved(3, (40.0, 60.0)));
        preserved
            .elevators
            .insert("moved".to_owned(), saved(1, (300.0, 60.0)));
        let path = [(40.0, 40.0), (40.0, 80.0)];
        let entities = vec![
            entity(
                "Pickup",
                "p",
                (40.0, 16.0),
                (8.0, 8.0),
                &[("item_id", text("key"))],
            ),
            switch("s", 56.0, &[]),
            door("d", 6, &[]),
            lift("kept", &path, &[]),
            lift("shrunk", &path, &[]),
            lift("moved", &path, &[]),
        ];
        let triggers = vec![zone("z", (0.0, 16.0), TriggerEvent::OnEnter, vec![], true)];
        let mut app = app_without_map();
        app.world_mut().resource_mut::<Inventory>().insert("key");
        spawn(&mut app, world_map(entities, triggers), &preserved);

        assert!(all::<PickupItem>(&mut app).is_empty(), "already collected");
        assert!(toggled(&mut app, "s"));
        assert_eq!(door_state(&mut app, "d"), (true, false));
        assert_eq!(cell(&app, 6, 1), TileKind::Empty);
        assert!(all::<TriggerVolume>(&mut app)[0].fired);
        for (id, current, pos) in [
            ("kept", 0, Vec2::new(40.0, 60.0)),
            ("shrunk", 1, Vec2::new(40.0, 40.0)),
            ("moved", 1, Vec2::new(40.0, 40.0)),
        ] {
            let lift = elevator(&mut app, id);
            assert_eq!((lift.current, lift.pos), (current, pos), "{id}");
            assert_eq!((lift.active, lift.direction), (false, -1), "{id}");
        }
    }

    #[test]
    fn doors_stamp_solid_cells_and_restore_the_original_ones() {
        let mut map = world_map(vec![door("d", 6, &[])], vec![]);
        map.tilemap.set(6, 1, TileKind::Ladder);
        map.tilemap.set(6, 2, TileKind::OneWay);
        let mut app = app_without_map();
        spawn(&mut app, map, &PreservedWorldState::default());
        assert_eq!(cell(&app, 6, 1), TileKind::Solid);
        assert_eq!(cell(&app, 6, 2), TileKind::Solid);
        assert_eq!(cell(&app, 6, 3), TileKind::Empty);

        let open = SceneAction::OpenDoor("d".to_owned());
        let close = SceneAction::CloseDoor("d".to_owned());
        for round in 0..2 {
            act(&mut app, &[open.clone(), open.clone()]);
            assert_eq!(cell(&app, 6, 1), TileKind::Ladder, "round {round}");
            assert_eq!(cell(&app, 6, 2), TileKind::OneWay);
            act(&mut app, &[close.clone(), close.clone()]);
            assert_eq!(cell(&app, 6, 1), TileKind::Solid);
            assert_eq!(cell(&app, 6, 2), TileKind::Solid);
        }
        act(&mut app, &[open, close.clone(), close]);
        assert_eq!(door_state(&mut app, "d"), (false, false));
    }

    #[test]
    fn a_tile_destroyed_in_an_open_doorway_stays_destroyed() {
        let mut map = world_map(vec![door("d", 6, &[])], vec![]);
        map.tilemap
            .set(6, 1, TileKind::Destructible { hp: 2, max_hp: 2 });
        let mut app = app_without_map();
        spawn(&mut app, map, &PreservedWorldState::default());
        let open = SceneAction::OpenDoor("d".to_owned());
        act(&mut app, std::slice::from_ref(&open));
        assert_eq!(
            cell(&app, 6, 1),
            TileKind::Destructible { hp: 2, max_hp: 2 }
        );

        let mut world_map = app.world_mut().resource_mut::<WorldMap>();
        world_map.tilemap.set(6, 1, TileKind::Empty);
        act(&mut app, &[SceneAction::CloseDoor("d".to_owned())]);
        assert_eq!(cell(&app, 6, 1), TileKind::Solid);
        act(&mut app, &[open]);
        assert_eq!(cell(&app, 6, 1), TileKind::Empty);
    }

    #[test]
    fn overlapping_doors_keep_shared_cells_solid_until_both_open() {
        let tall = entity("Door", "tall", (104.0, 16.0), (16.0, 48.0), &[]);
        let mut app = app_with(vec![door("low", 6, &[]), tall], vec![]);
        let open = |id: &str| SceneAction::OpenDoor(id.to_owned());
        let cells = |app: &App| [1, 2, 3].map(|row| cell(app, 6, row) == TileKind::Solid);

        act(&mut app, &[open("tall")]);
        assert_eq!(cells(&app), [true, true, false]);
        act(&mut app, &[open("low")]);
        assert_eq!(cells(&app), [false, false, false]);
        act(&mut app, &[SceneAction::CloseDoor("low".to_owned())]);
        assert_eq!(cells(&app), [true, true, false]);
    }

    #[test]
    fn a_door_partly_outside_the_map_covers_only_inside_cells() {
        let entities = vec![
            entity("Door", "left", (0.0, 16.0), (32.0, 16.0), &[]),
            entity("Door", "top", (168.0, 176.0), (16.0, 64.0), &[]),
            entity("Door", "gone", (-200.0, 16.0), (16.0, 32.0), &[]),
            entity(
                "Door",
                "huge",
                (40.0, 160.0),
                (1.0e9, 1.0e9),
                &[("open", FieldValue::Bool(true))],
            ),
        ];
        let mut app = app_with(entities, vec![]);
        for (id, expected) in [
            ("left", vec![(0, 1)]),
            ("top", vec![(10, 11)]),
            ("gone", vec![]),
        ] {
            let InteractableKind::Door { cells, .. } = interactable(&mut app, id).kind else {
                panic!("door expected");
            };
            assert_eq!(cells, expected, "{id}");
        }
        act(&mut app, &[SceneAction::OpenDoor("left".to_owned())]);
        assert_eq!(cell(&app, 0, 1), TileKind::Empty);
    }

    #[test]
    fn a_door_waits_to_close_until_the_doorway_is_free() {
        let fields = [("open", FieldValue::Bool(true))];
        let mut app = app_with(vec![door("d", 6, &fields)], vec![]);
        let player = add_body(&mut app, 104.0);

        interact(&mut app, player);
        assert_eq!(door_state(&mut app, "d"), (true, true));
        assert_eq!(cell(&app, 6, 1), TileKind::Empty);
        app.update();
        assert_eq!(door_state(&mut app, "d"), (true, true));

        move_to(&mut app, player, 40.0);
        app.update();
        assert_eq!(door_state(&mut app, "d"), (false, false));
        assert_eq!(cell(&app, 6, 1), TileKind::Solid);
    }

    #[test]
    fn opening_or_toggling_cancels_a_pending_close() {
        let id = || "d".to_owned();
        for again in [SceneAction::OpenDoor(id()), SceneAction::ToggleTarget(id())] {
            let fields = [("open", FieldValue::Bool(true))];
            let mut app = app_with(vec![door("d", 6, &fields)], vec![]);
            let player = add_body(&mut app, 104.0);
            act(&mut app, &[SceneAction::CloseDoor(id())]);
            assert_eq!(door_state(&mut app, "d"), (true, true));

            act(&mut app, std::slice::from_ref(&again));
            move_to(&mut app, player, 40.0);
            app.update();
            assert_eq!(door_state(&mut app, "d"), (true, false), "{again:?}");
            assert_eq!(cell(&app, 6, 1), TileKind::Empty);
        }
    }

    #[test]
    fn a_locked_door_needs_its_item_and_a_remote_door_ignores_the_button() {
        let locked = [("required_item", text("keycard"))];
        let remote = [("manual_open", FieldValue::Bool(false))];
        let mut app = app_with(
            vec![door("locked", 6, &locked), door("remote", 12, &remote)],
            vec![],
        );
        let player = add_body(&mut app, 90.0);

        interact(&mut app, player);
        let events = drain::<DoorLockedEvent>(&mut app);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].door_id, "locked");
        assert_eq!(events[0].required_item, "keycard");
        assert_eq!(door_state(&mut app, "locked"), (false, false));

        app.world_mut()
            .resource_mut::<Inventory>()
            .insert("keycard");
        interact(&mut app, player);
        assert_eq!(door_state(&mut app, "locked"), (true, false));
        assert!(drain::<DoorLockedEvent>(&mut app).is_empty());

        move_to(&mut app, player, 182.0);
        press(&mut app, player);
        app.update();
        assert_eq!(door_state(&mut app, "remote"), (false, false));
    }

    #[test]
    fn a_switch_toggles_its_doors_and_elevators() {
        let remote = [("manual_open", FieldValue::Bool(false))];
        let parked = [("active", FieldValue::Bool(false))];
        let entities = vec![
            switch("s", 40.0, &["d", "e"]),
            door("d", 12, &remote),
            lift("e", &[(280.0, 20.0), (280.0, 80.0)], &parked),
        ];
        let mut app = app_with(entities, vec![]);
        let player = add_body(&mut app, 40.0);

        interact(&mut app, player);
        assert!(toggled(&mut app, "s"));
        assert_eq!(door_state(&mut app, "d"), (true, false));
        assert!(elevator(&mut app, "e").active);
        interact(&mut app, player);
        assert!(!toggled(&mut app, "s"));
        assert_eq!(door_state(&mut app, "d"), (false, false));
        assert!(!elevator(&mut app, "e").active);
    }

    #[test]
    fn a_spent_one_shot_switch_leaves_the_press_to_others() {
        let once = entity(
            "Switch",
            "a",
            (40.0, 16.0),
            (16.0, 16.0),
            &[("one_shot", FieldValue::Bool(true))],
        );
        let mut app = app_with(vec![once, switch("b", 48.0, &[])], vec![]);
        let player = add_body(&mut app, 40.0);

        interact(&mut app, player);
        assert_eq!(
            (toggled(&mut app, "a"), toggled(&mut app, "b")),
            (true, false)
        );
        interact(&mut app, player);
        assert_eq!(
            (toggled(&mut app, "a"), toggled(&mut app, "b")),
            (true, true)
        );
    }

    #[test]
    fn the_nearest_interactable_in_radius_takes_the_press() {
        let entities = vec![
            switch("far", 60.0, &[]),
            switch("tie_b", 48.0, &[]),
            switch("tie_a", 32.0, &[]),
        ];
        let triggers = vec![zone(
            "z",
            (0.0, 400.0),
            TriggerEvent::OnInteract,
            vec![SceneAction::GiveItem("heard".to_owned())],
            false,
        )];
        let mut app = app_with(entities, triggers);
        let player = add_body(&mut app, 40.0);

        interact(&mut app, player);
        assert!(toggled(&mut app, "tie_a"));
        assert!(!toggled(&mut app, "tie_b") && !toggled(&mut app, "far"));
        assert!(!pressed(&app, player));
        assert!(!app.world().resource::<Inventory>().contains("heard"));

        move_to(&mut app, player, 200.0);
        interact(&mut app, player);
        assert!(!toggled(&mut app, "far"));
        assert!(app.world().resource::<Inventory>().contains("heard"));
    }

    #[test]
    fn a_press_nothing_uses_is_cleared_in_the_same_frame() {
        let mut app = app_with(vec![], vec![]);
        let player = add_body(&mut app, 40.0);
        interact(&mut app, player);
        assert!(!pressed(&app, player));
    }

    #[test]
    fn standing_on_an_elevator_does_not_steal_the_switch_next_to_it() {
        let parked = [("active", FieldValue::Bool(false))];
        let entities = vec![
            lift("e", &[(40.0, 20.0), (40.0, 80.0)], &parked),
            switch("s", 60.0, &["e"]),
        ];
        let mut app = app_with(entities, vec![]);
        let player = add_body(&mut app, 40.0);
        app.world_mut()
            .get_mut::<PlatformerBody>(player)
            .unwrap()
            .pos
            .y = 24.05;
        app.update();
        assert_eq!(body(&app, player).on_moving_platform.as_deref(), Some("e"));

        interact(&mut app, player);
        assert!(toggled(&mut app, "s"));
        assert!(elevator(&mut app, "e").active);
    }

    #[test]
    fn a_teleporter_moves_the_body_when_its_item_is_owned() {
        let fields = [
            ("dest", FieldValue::Point(Vec2::new(280.0, 16.0))),
            ("required_item", text("pass")),
        ];
        let pad = entity("Teleporter", "t", (40.0, 16.0), (16.0, 32.0), &fields);
        let mut app = app_with(vec![pad], vec![]);
        let player = add_body(&mut app, 40.0);

        interact(&mut app, player);
        assert_eq!(body(&app, player).pos.x, 40.0);
        assert_eq!(drain::<DoorLockedEvent>(&mut app)[0].door_id, "t");

        app.world_mut().resource_mut::<Inventory>().insert("pass");
        app.world_mut()
            .get_mut::<PlatformerBody>(player)
            .unwrap()
            .vel = Vec2::new(90.0, -20.0);
        app.world_mut()
            .get_mut::<PlatformerBody>(player)
            .unwrap()
            .on_ladder = true;
        press(&mut app, player);
        // Run alone, so that physics does not move the body afterwards.
        app.world_mut()
            .run_system_cached(update_interactables)
            .unwrap();
        let moved = body(&app, player);
        assert_eq!((moved.pos, moved.vel), (Vec2::new(280.0, 16.0), Vec2::ZERO));
        assert!(!moved.on_ladder && moved.ledge == crate::physics::LedgeState::None);
    }

    #[test]
    fn pickups_are_collected_and_announce_their_cutscene() {
        let auto = [
            ("item_id", text("cube")),
            ("label", text("Memory Cube")),
            ("cutscene", text("memory")),
        ];
        let manual = [
            ("item_id", text("card")),
            ("require_interact", FieldValue::Bool(true)),
        ];
        let entities = vec![
            entity("Pickup", "auto", (104.0, 16.0), (8.0, 8.0), &auto),
            entity("Pickup", "manual", (200.0, 16.0), (8.0, 8.0), &manual),
        ];
        let mut app = app_with(entities, vec![]);
        let player = add_body(&mut app, 40.0);
        app.update();
        assert_eq!(all::<PickupItem>(&mut app).len(), 2);

        move_to(&mut app, player, 104.0);
        app.update();
        let picked = drain::<PickupEvent>(&mut app);
        assert_eq!(picked.len(), 1);
        assert_eq!(
            (picked[0].item_id.as_str(), picked[0].label.as_str()),
            ("cube", "Memory Cube")
        );
        assert_eq!(picked[0].cutscene.as_deref(), Some("memory"));
        let played: Vec<String> = drain::<PlayCutsceneEvent>(&mut app)
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(played, ["memory"]);
        assert!(app.world().resource::<Inventory>().contains("cube"));
        assert_eq!(all::<PickupItem>(&mut app).len(), 1);

        move_to(&mut app, player, 200.0);
        app.update();
        assert!(
            drain::<PickupEvent>(&mut app).is_empty(),
            "needs the button"
        );
        interact(&mut app, player);
        assert_eq!(drain::<PickupEvent>(&mut app)[0].item_id, "card");
        assert!(drain::<PlayCutsceneEvent>(&mut app).is_empty());
        assert!(all::<PickupItem>(&mut app).is_empty());
    }

    #[test]
    fn enter_triggers_fire_on_the_edge_and_once_only_when_asked() {
        let custom = |name: &str| SceneAction::Custom {
            name: name.to_owned(),
            payload: String::new(),
        };
        let triggers = vec![
            zone(
                "once",
                (80.0, 120.0),
                TriggerEvent::OnEnter,
                vec![custom("once")],
                true,
            ),
            zone(
                "every",
                (80.0, 120.0),
                TriggerEvent::OnEnter,
                vec![custom("every")],
                false,
            ),
        ];
        let mut app = app_with(vec![], triggers);
        let player = add_body(&mut app, 40.0);
        let mut fired = Vec::new();
        for x in [40.0, 100.0, 100.0, 40.0, 100.0] {
            move_to(&mut app, player, x);
            app.update();
            let mut names: Vec<String> = drain::<SceneActionEvent>(&mut app)
                .into_iter()
                .map(|e| e.name)
                .collect();
            names.sort();
            fired.push(names.join(","));
        }
        assert_eq!(fired, ["", "every,once", "", "", "every"]);
    }

    #[test]
    fn pickup_and_interact_triggers_react_to_their_events() {
        let give = |item: &str| vec![SceneAction::GiveItem(item.to_owned())];
        let pickup = TriggerEvent::OnItemPickup("cube".to_owned());
        let triggers = vec![
            zone("pick", (0.0, 8.0), pickup, give("reward"), true),
            zone(
                "use",
                (200.0, 240.0),
                TriggerEvent::OnInteract,
                give("used"),
                true,
            ),
        ];
        let cube = entity(
            "Pickup",
            "p",
            (104.0, 16.0),
            (8.0, 8.0),
            &[("item_id", text("cube"))],
        );
        let mut app = app_with(vec![cube], triggers);
        let player = add_body(&mut app, 40.0);
        let owns = |app: &App, item: &str| app.world().resource::<Inventory>().contains(item);

        interact(&mut app, player);
        assert!(!owns(&app, "used"), "pressed outside the zone");
        move_to(&mut app, player, 104.0);
        app.update();
        assert!(owns(&app, "reward"));
        move_to(&mut app, player, 220.0);
        app.update();
        assert!(!owns(&app, "used"), "inside without the button");
        interact(&mut app, player);
        assert!(owns(&app, "used"));
    }

    #[test]
    fn scene_actions_reach_cutscenes_camera_inventory_and_the_game() {
        let parked = [("active", FieldValue::Bool(false))];
        let mut app = app_with(
            vec![lift("e", &[(40.0, 20.0), (40.0, 80.0)], &parked)],
            vec![],
        );
        act(
            &mut app,
            &[
                SceneAction::PlayCutscene("intro".to_owned()),
                SceneAction::CameraShake(0.5),
                SceneAction::SetCameraMode(CameraModePreset::SmoothFollow),
                SceneAction::GiveItem("map".to_owned()),
                SceneAction::ActivateElevator("e".to_owned()),
                SceneAction::Custom {
                    name: "boss".to_owned(),
                    payload: "2".to_owned(),
                },
            ],
        );
        assert_eq!(drain::<PlayCutsceneEvent>(&mut app)[0].id, "intro");
        assert_eq!(app.world().resource::<CameraShake>().trauma, 0.5);
        assert_eq!(
            app.world().resource::<CameraRig>().mode,
            CameraModePreset::SmoothFollow.into()
        );
        assert!(app.world().resource::<Inventory>().contains("map"));
        assert!(elevator(&mut app, "e").active);
        let custom = drain::<SceneActionEvent>(&mut app);
        assert_eq!(
            (custom[0].name.as_str(), custom[0].payload.as_str()),
            ("boss", "2")
        );
        assert!(
            app.world()
                .resource::<PendingSceneActions>()
                .actions
                .is_empty()
        );
    }

    #[test]
    fn unknown_targets_and_a_missing_map_do_not_panic() {
        let nobody = || "nobody".to_owned();
        let actions = [
            SceneAction::OpenDoor(nobody()),
            SceneAction::CloseDoor(nobody()),
            SceneAction::ToggleTarget(nobody()),
            SceneAction::ActivateElevator(nobody()),
        ];
        let mut app = app_without_map();
        add_body(&mut app, 40.0);
        act(&mut app, &actions);
        app.world_mut().remove_resource::<CameraRig>();
        act(
            &mut app,
            &[SceneAction::SetCameraMode(CameraModePreset::SmoothFollow)],
        );
        assert!(
            app.world()
                .resource::<PendingSceneActions>()
                .actions
                .is_empty()
        );
    }

    #[test]
    fn elevators_follow_their_mode() {
        let path = [(40.0, 40.0), (40.0, 41.0), (40.0, 42.0)];
        for (mode, expected, active) in [
            ("ping_pong", [41.0, 42.0, 41.0, 40.0, 41.0, 42.0], true),
            ("loop", [41.0, 42.0, 40.0, 41.0, 42.0, 40.0], true),
            ("once", [41.0, 42.0, 42.0, 42.0, 42.0, 42.0], false),
        ] {
            let fields = [
                ("mode", text(mode)),
                ("wait_secs", FieldValue::Float(0.0)),
                // Longer than any leg, so every step arrives.
                ("speed", FieldValue::Int(600)),
            ];
            let mut app = app_with(vec![lift("e", &path, &fields)], vec![]);
            let visited: Vec<f32> = (0..6)
                .map(|_| {
                    app.update();
                    elevator(&mut app, "e").pos.y
                })
                .collect();
            assert_eq!(visited, expected, "{mode}");
            assert_eq!(elevator(&mut app, "e").active, active, "{mode}");
        }
    }

    #[test]
    fn an_elevator_moves_at_its_speed_and_waits_at_each_stop() {
        let fields = [("wait_secs", FieldValue::Float(f64::from(3.0 * DT)))];
        let mut app = app_with(
            vec![lift("e", &[(40.0, 40.0), (40.0, 42.0)], &fields)],
            vec![],
        );
        let visited: Vec<f32> = (0..7)
            .map(|_| {
                app.update();
                (elevator(&mut app, "e").pos.y * 100.0).round() / 100.0
            })
            .collect();
        assert_eq!(visited, [41.0, 42.0, 42.0, 42.0, 42.0, 41.0, 40.0]);
        let mut query = app.world_mut().query::<(&Elevator, &Transform)>();
        let (lift, transform) = query.single(app.world()).unwrap();
        assert_eq!(transform.translation.truncate(), lift.pos);
        assert!((200.0..290.0).contains(&transform.translation.z));
    }

    #[test]
    fn every_elevator_publishes_one_deck_per_step() {
        let parked = [("active", FieldValue::Bool(false))];
        let mut app = app_with(
            vec![
                lift("parked", &[(40.0, 40.0), (40.0, 80.0)], &parked),
                lift("moving", &[(120.0, 40.0), (120.0, 80.0)], &[]),
            ],
            vec![],
        );
        app.update();
        app.update();
        let decks = app.world().resource::<MovingPlatforms>().platforms.clone();
        assert_eq!(decks.len(), 2);
        let deck = |id: &str| decks.iter().find(|d| d.id == id).unwrap().clone();
        assert_eq!(
            deck("parked"),
            MovingPlatform {
                id: "parked".to_owned(),
                min_x: 24.0,
                max_x: 56.0,
                prev_top_y: 44.0,
                cur_top_y: 44.0,
                delta: Vec2::ZERO,
            }
        );
        let moving = deck("moving");
        assert!((moving.delta.y - 1.0).abs() < 1e-4);
        assert!((moving.cur_top_y - moving.prev_top_y - 1.0).abs() < 1e-4);
    }

    #[test]
    fn a_zero_dt_step_publishes_decks_without_advancing() {
        fn publish(
            world_map: Res<WorldMap>,
            mut moving: ResMut<MovingPlatforms>,
            mut elevators: Query<(&mut Elevator, Option<&mut Transform>)>,
            mut bodies: Query<&mut PlatformerBody>,
        ) {
            step_elevators_substep(
                &world_map.tilemap,
                &mut moving,
                &mut elevators,
                &mut bodies,
                0.0,
            );
        }
        let path = [(40.0, 40.0), (40.0, 40.0)];
        let mut app = app_with(vec![lift("e", &path, &[])], vec![]);
        app.world_mut().run_system_cached(publish).unwrap();
        let lift = elevator(&mut app, "e");
        assert_eq!((lift.current, lift.wait_timer), (1, 0.0));
        let decks = &app.world().resource::<MovingPlatforms>().platforms;
        assert_eq!(decks.len(), 1);
        assert_eq!(decks[0].delta, Vec2::ZERO);
    }

    #[test]
    fn degenerate_elevators_stay_finite() {
        let same = [(40.0, 40.0), (40.0, 40.0)];
        let path = [(120.0, 40.0), (120.0, 80.0)];
        let speed = |value: f64| [("speed", FieldValue::Float(value))];
        let mut app = app_with(
            vec![
                lift(
                    "zero_length",
                    &same,
                    &[("wait_secs", FieldValue::Float(0.0))],
                ),
                lift("stopped", &path, &speed(0.0)),
                lift("backwards", &path, &speed(-60.0)),
            ],
            vec![],
        );
        for _ in 0..10 {
            app.update();
        }
        let lifts = all::<Elevator>(&mut app);
        assert_eq!(lifts.len(), 3);
        for lift in lifts {
            assert!(lift.pos.is_finite(), "{}", lift.id);
            assert_eq!(lift.pos.y, 40.0, "{}", lift.id);
        }
        let decks = &app.world().resource::<MovingPlatforms>().platforms;
        assert_eq!(decks.len(), 3);
        for deck in decks {
            assert_eq!(deck.delta, Vec2::ZERO, "{}", deck.id);
        }
    }

    #[test]
    fn a_rider_pinned_to_the_ceiling_pauses_the_elevator() {
        let path = [(40.0, 20.0), (40.0, 120.0)];
        let mut map = world_map(vec![lift("e", &path, &[])], vec![]);
        // The ceiling starts at y = 80, the rider is 26 px high.
        for col in 0..5 {
            map.tilemap.set(col, 5, TileKind::Solid);
        }
        let mut app = app_without_map();
        spawn(&mut app, map, &PreservedWorldState::default());
        let player = add_body(&mut app, 40.0);
        app.world_mut()
            .get_mut::<PlatformerBody>(player)
            .unwrap()
            .pos
            .y = 24.05;

        for _ in 0..120 {
            app.update();
        }
        let pinned = elevator(&mut app, "e").pos.y;
        let rider = body(&app, player);
        assert_eq!(rider.on_moving_platform.as_deref(), Some("e"));
        assert!(rider.aabb().max.y <= 80.0 + 1e-3, "{:?}", rider.aabb());
        assert!((48.0..=50.0).contains(&pinned), "{pinned}");
        app.update();
        assert_eq!(elevator(&mut app, "e").pos.y, pinned);
        let deck = &app.world().resource::<MovingPlatforms>().platforms[0];
        assert_eq!((deck.delta, deck.prev_top_y), (Vec2::ZERO, deck.cur_top_y));

        move_to(&mut app, player, 200.0);
        app.world_mut()
            .get_mut::<PlatformerBody>(player)
            .unwrap()
            .on_moving_platform = None;
        app.update();
        assert!(elevator(&mut app, "e").pos.y > pinned);
    }
}
