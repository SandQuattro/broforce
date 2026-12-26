//! Polls watched map, cutscene and image files and reloads what changed while
//! the game runs. A map is swapped only when all of it can be applied, so a
//! broken or half written file leaves the game as it was.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::PngAssetCache;
use crate::camera::CameraRig;
use crate::cutscene::{CutsceneLibrary, load_cutscene_file};
use crate::interact::{
    Elevator, EntitySpriteRegistry, Interactable, InteractableKind, Inventory, PreservedElevator,
    PreservedWorldState, TriggerVolume, WorldEntity, door_cells, door_open, spawn_world_entities,
};
use crate::json::parse_json;
use crate::ldtk::{LdtkMapping, load_ldtk};
use crate::physics::{LedgeState, MovingPlatforms, PlatformerBody, SKIN, reaches_ladder};
use crate::tiled::{TiledMapping, load_tiled};
use crate::tilemap::{
    MapLoadError, MapTileVisual, TileKind, TileMap, TileMapDirty, WorldMap, spawn_tilemap_visuals,
};

/// How far a body that no longer fits is moved, in tiles.
const SEARCH_TILES: i32 = 4;

/// How a watched map is loaded.
#[derive(Debug, Clone)]
pub enum MapLoaderConfig {
    Ldtk(LdtkMapping),
    Tiled(TiledMapping),
}

impl MapLoaderConfig {
    fn load(&self, path: &Path) -> Result<WorldMap, MapLoadError> {
        match self {
            Self::Ldtk(mapping) => load_ldtk(path, mapping),
            Self::Tiled(mapping) => load_tiled(path, mapping),
        }
    }

    /// The other files the map at `path` names, known even when it fails to
    /// load. `None` when that cannot be told.
    fn referenced_files(&self, path: &Path) -> Option<Vec<PathBuf>> {
        // Only Tiled maps are spread over several files.
        let Self::Tiled(_) = self else {
            return None;
        };
        let root = parse_json(&fs::read_to_string(path).ok()?).ok()?;
        let dir = path.parent().unwrap_or(Path::new(""));
        let tilesets = root.get("tilesets")?.as_array()?;
        let sources = tilesets
            .iter()
            .filter_map(|tileset| tileset.get("source")?.as_str());
        Some(sources.map(|source| dir.join(source)).collect())
    }
}

/// What a watched file is.
#[derive(Debug, Clone)]
pub enum WatchKind {
    Map {
        path: PathBuf,
        format: MapLoaderConfig,
        /// Files besides `path` whose changes reload the map.
        dependencies: Vec<PathBuf>,
    },
    Cutscene {
        id: String,
        path: PathBuf,
    },
    Image(PathBuf),
}

/// A changed file was applied to the running game.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum ReloadEvent {
    MapReloaded { path: PathBuf },
    CutsceneReloaded { id: String, path: PathBuf },
    ImageReloaded { path: PathBuf },
}

/// Identifies one version of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileFingerprint {
    pub mtime_nanos: u128,
    pub len: u64,
    pub content_hash: u64,
}

/// 64-bit FNV-1a.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Describes the file, or `None` while it cannot be read, as during the gap of
/// an atomic save. Unless `force` is set, a file that still has the time and
/// length of `seen` is not read again.
fn fingerprint(
    path: &Path,
    seen: Option<&FileFingerprint>,
    force: bool,
) -> Option<FileFingerprint> {
    let read = || -> io::Result<FileFingerprint> {
        let metadata = fs::metadata(path)?;
        let mtime_nanos = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_nanos());
        if let Some(seen) = seen
            && !force
            && (seen.mtime_nanos, seen.len) == (mtime_nanos, metadata.len())
        {
            return Ok(*seen);
        }
        let bytes = fs::read(path)?;
        Ok(FileFingerprint {
            mtime_nanos,
            len: bytes.len() as u64,
            content_hash: fnv1a_64(&bytes),
        })
    };
    read()
        .map_err(|err| debug!("cannot read {}: {err}", path.display()))
        .ok()
}

#[derive(Debug)]
struct Watch {
    kind: WatchKind,
    /// The files as of the last load attempt; a file missing then has no entry.
    seen: HashMap<PathBuf, FileFingerprint>,
    /// The last map was sound but had no room for a body; it is tried again.
    rejected: bool,
}

impl Watch {
    /// A watch that takes the files as they are now for loaded.
    fn new(kind: WatchKind) -> Self {
        let mut watch = Self {
            kind,
            seen: HashMap::new(),
            rejected: false,
        };
        watch.changed(true);
        watch
    }

    /// True when a file differs from the last load attempt, which `seen` then
    /// describes anew. Nothing changes while the main file cannot be read, and a
    /// missing dependency alone is no change.
    fn changed(&mut self, force: bool) -> bool {
        let (path, dependencies) = match &self.kind {
            WatchKind::Map {
                path, dependencies, ..
            } => (path, dependencies.as_slice()),
            WatchKind::Cutscene { path, .. } | WatchKind::Image(path) => (path, &[][..]),
        };
        let read = |path: &PathBuf| {
            let found = fingerprint(path, self.seen.get(path), force)?;
            Some((path.clone(), found))
        };
        let Some(main) = read(path) else {
            return false;
        };
        let mut current = HashMap::from([main]);
        current.extend(dependencies.iter().filter_map(read));
        let changed = current.iter().any(|(path, now)| {
            self.seen
                .get(path)
                .is_none_or(|seen| (seen.len, seen.content_hash) != (now.len, now.content_hash))
        });
        if changed {
            self.seen = current;
        } else {
            // Keeps a missing dependency and remembers new modification times.
            self.seen.extend(current);
        }
        changed
    }

    /// Loads the changed files and applies them.
    fn reload(&mut self, live: &mut LiveWorld, reloaded: &mut MessageWriter<ReloadEvent>) {
        let was_rejected = std::mem::take(&mut self.rejected);
        match &mut self.kind {
            WatchKind::Map {
                path,
                format,
                dependencies,
            } => {
                // Taken before loading, so that no later write is missed, and
                // kept after a failure, so that fixing one of them retries.
                if let Some(files) = format.referenced_files(path) {
                    for file in &files {
                        match fingerprint(file, None, true) {
                            Some(found) => self.seen.insert(file.clone(), found),
                            None => self.seen.remove(file),
                        };
                    }
                    *dependencies = files;
                }
                let staged = match format.load(path) {
                    Ok(staged) => staged,
                    Err(err) => {
                        warn!("keeping the live map, {} failed: {err}", path.display());
                        return;
                    }
                };
                let files = staged.dependencies.clone();
                if live.swap_map(staged) {
                    *dependencies = files;
                    reloaded.write(ReloadEvent::MapReloaded { path: path.clone() });
                } else {
                    self.rejected = true;
                    if !was_rejected {
                        warn!(
                            "keeping the live map, {} leaves no room for a body",
                            path.display()
                        );
                    }
                }
            }
            WatchKind::Cutscene { path, .. } => match load_cutscene_file(path) {
                Ok((def, base_dir)) => {
                    if let Some(library) = &mut live.cutscenes {
                        let id = def.id.clone();
                        // A playing cutscene holds its own copy.
                        library.insert(def, base_dir);
                        let path = path.clone();
                        reloaded.write(ReloadEvent::CutsceneReloaded { id, path });
                    }
                }
                Err(err) => warn!(
                    "keeping the live cutscene, {} failed: {err}",
                    path.display()
                ),
            },
            WatchKind::Image(path) => {
                if let (Some(cache), Some(images)) = (&mut live.png_cache, &mut live.images)
                    && let Err(err) = cache.reload_png(path, images)
                {
                    warn!("keeping the live image, {} failed: {err}", path.display());
                } else {
                    reloaded.write(ReloadEvent::ImageReloaded { path: path.clone() });
                }
            }
        }
    }
}

/// The files to reload while the game runs, polled by [`poll_hot_reload`].
/// Watching a file takes its current content for loaded.
#[derive(Resource, Debug)]
pub struct HotReloadWatcher {
    /// Seconds between polls.
    pub poll_interval: f32,
    elapsed: f32,
    force_next_poll: bool,
    watches: Vec<Watch>,
}

impl Default for HotReloadWatcher {
    fn default() -> Self {
        Self {
            poll_interval: 0.25,
            elapsed: 0.0,
            force_next_poll: false,
            watches: Vec::new(),
        }
    }
}

impl HotReloadWatcher {
    /// Watches the map of the [`WorldMap`] resource, in place of the one watched
    /// before. Replacing a map by another file loads that file on the next poll.
    pub fn watch_map(
        &mut self,
        path: impl Into<PathBuf>,
        format: MapLoaderConfig,
        dependencies: Vec<PathBuf>,
    ) {
        let path = path.into();
        let switched = self
            .watches
            .iter()
            .any(|watch| matches!(&watch.kind, WatchKind::Map { path: live, .. } if *live != path));
        self.unwatch_map();
        let kind = WatchKind::Map {
            path,
            format,
            dependencies,
        };
        self.watches.push(if switched {
            Watch {
                kind,
                seen: HashMap::new(),
                rejected: false,
            }
        } else {
            Watch::new(kind)
        });
    }

    /// Watches a `.cutscene.json` file, whose new content replaces the entry of
    /// its id in the [`CutsceneLibrary`].
    pub fn watch_cutscene(&mut self, id: impl Into<String>, path: impl Into<PathBuf>) {
        let id = id.into();
        self.watches.retain(
            |watch| !matches!(&watch.kind, WatchKind::Cutscene { id: old, .. } if *old == id),
        );
        let path = path.into();
        self.watches
            .push(Watch::new(WatchKind::Cutscene { id, path }));
    }

    /// Watches an image already loaded through the [`PngAssetCache`].
    pub fn watch_image(&mut self, path: impl Into<PathBuf>) {
        let path = path.into();
        self.watches
            .retain(|watch| !matches!(&watch.kind, WatchKind::Image(old) if *old == path));
        self.watches.push(Watch::new(WatchKind::Image(path)));
    }

    pub fn unwatch_map(&mut self) {
        self.watches
            .retain(|watch| !matches!(watch.kind, WatchKind::Map { .. }));
    }

    pub fn clear(&mut self) {
        self.watches.clear();
    }

    /// Makes the next poll happen at once and compare file contents, which finds
    /// edits that changed neither the length nor the modification time.
    pub fn poll_now(&mut self) {
        self.force_next_poll = true;
    }
}

/// Components of a body that a new map may move.
type PlacedBody = (
    Entity,
    &'static mut PlatformerBody,
    Option<&'static mut Transform>,
);

/// Entities spawned from the map.
type MapSpawned = Or<(With<MapTileVisual>, With<WorldEntity>)>;

/// Everything a reload reads or replaces.
#[derive(SystemParam)]
pub struct LiveWorld<'w, 's> {
    commands: Commands<'w, 's>,
    world_map: Option<ResMut<'w, WorldMap>>,
    inventory: Option<Res<'w, Inventory>>,
    sprites: Option<Res<'w, EntitySpriteRegistry>>,
    images: Option<ResMut<'w, Assets<Image>>>,
    png_cache: Option<ResMut<'w, PngAssetCache>>,
    cutscenes: Option<ResMut<'w, CutsceneLibrary>>,
    dirty: Option<ResMut<'w, TileMapDirty>>,
    moving: Option<ResMut<'w, MovingPlatforms>>,
    rig: Option<ResMut<'w, CameraRig>>,
    bodies: Query<'w, 's, PlacedBody>,
    interactables: Query<'w, 's, &'static Interactable>,
    triggers: Query<'w, 's, &'static TriggerVolume>,
    elevators: Query<'w, 's, &'static Elevator>,
    spawned: Query<'w, 's, Entity, MapSpawned>,
}

impl LiveWorld<'_, '_> {
    /// The entity state that the new map takes over.
    fn preserved(&self) -> PreservedWorldState {
        let mut preserved = PreservedWorldState::default();
        for interactable in &self.interactables {
            let id = interactable.id.clone();
            match interactable.kind {
                InteractableKind::Door { open, .. } => {
                    preserved.doors.insert(id, open);
                }
                InteractableKind::Switch { toggled, .. } => {
                    preserved.switches.insert(id, toggled);
                }
                InteractableKind::Teleporter { .. } => {}
            }
        }
        for trigger in &self.triggers {
            preserved.triggers.insert(trigger.id.clone(), trigger.fired);
        }
        for elevator in &self.elevators {
            let state = PreservedElevator {
                active: elevator.active,
                current: elevator.current,
                direction: elevator.direction,
                pos: elevator.pos,
            };
            preserved.elevators.insert(elevator.id.clone(), state);
        }
        preserved
    }

    /// Replaces the map and everything spawned from it. Changes nothing and
    /// returns `false` when some body would have no room in the new map.
    fn swap_map(&mut self, mut staged: WorldMap) -> bool {
        let preserved = self.preserved();
        // The new map as it will collide, with its closed doors.
        let mut preview = staged.tilemap.clone();
        let doors = staged.entities.iter().filter(|e| e.kind == "Door");
        for door in doors.filter(|door| !door_open(door, &preserved)) {
            for (col, row) in door_cells(&staged.tilemap, door) {
                preview.set(col, row, TileKind::Solid);
            }
        }
        let spawns: Vec<Vec2> = staged
            .entities
            .iter()
            .filter(|e| e.kind == "PlayerSpawn")
            .map(|e| e.pos)
            .collect();
        let placed: Option<Vec<_>> = self
            .bodies
            .iter()
            .map(|(entity, body, _)| Some((entity, place(body, &preview, &spawns)?)))
            .collect();
        let Some(placed) = placed else {
            return false;
        };

        if let Some(dirty) = &mut self.dirty {
            dirty.destroyed_cells.clear();
        }
        if let Some(moving) = &mut self.moving {
            moving.platforms.clear();
        }
        // The room may be gone; the camera shows the new one at once.
        if let Some(rig) = &mut self.rig {
            rig.current_room = None;
            rig.transition = None;
        }
        for entity in &self.spawned {
            self.commands.entity(entity).despawn();
        }
        if let (Some(cache), Some(images)) = (&mut self.png_cache, &mut self.images) {
            spawn_tilemap_visuals(&mut self.commands, &staged, cache, images);
        }
        spawn_world_entities(
            &mut self.commands,
            &mut staged,
            self.sprites.as_deref(),
            self.images.as_deref_mut(),
            self.png_cache.as_deref_mut(),
            self.inventory.as_deref().unwrap_or(&Inventory::default()),
            &preserved,
        );
        match &mut self.world_map {
            Some(world_map) => **world_map = staged,
            None => self.commands.insert_resource(staged),
        }
        for (entity, placed) in placed {
            let Ok((_, mut body, transform)) = self.bodies.get_mut(entity) else {
                continue;
            };
            // Physics does not synchronize during a cutscene.
            if let Some(mut transform) = transform {
                let shown = placed.pos + placed.visual_offset;
                transform.translation.x = shown.x;
                transform.translation.y = shown.y;
            }
            *body = placed;
        }
        true
    }
}

/// The body as it goes on in `tilemap`: where it is if it still fits, else on the
/// nearest clear floor within reach, else at a clear player spawn. `None` when
/// there is no such place.
fn place(body: &PlatformerBody, tilemap: &TileMap, spawns: &[Vec2]) -> Option<PlatformerBody> {
    let size = tilemap.world_size();
    // Beyond the sides or the bottom of the map there is no way back. Above it
    // a body falls back in.
    let fits = |pos: Vec2, half: Vec2| {
        (0.0..=size.x).contains(&pos.x)
            && pos.y >= 0.0
            && PlatformerBody::is_aabb_clear(tilemap, pos, half)
    };
    let mut body = body.clone();
    body.on_moving_platform = None;

    if let LedgeState::Hanging {
        wall_col, wall_row, ..
    }
    | LedgeState::Climbing {
        wall_col, wall_row, ..
    } = body.ledge
    {
        let (col, row) = (wall_col as isize, wall_row as isize);
        let held = tilemap.is_solid(col, row)
            && !tilemap.is_solid(col, row + 1)
            && fits(body.pos, body.active_half());
        if !held {
            // A climber may have no room to stand where it is let go.
            if matches!(body.ledge, LedgeState::Climbing { .. }) {
                body.crouching =
                    !PlatformerBody::is_aabb_clear(tilemap, body.pos, body.standing_half);
            }
            body.ledge = LedgeState::None;
        }
    }

    let half = body.active_half();
    if !fits(body.pos, half) {
        body.pos = nearest_floor(tilemap, body.pos, |pos| fits(pos, half))
            .or_else(|| spawns.iter().copied().find(|&spawn| fits(spawn, half)))?;
        body.vel = Vec2::ZERO;
        body.grounded = false;
        body.on_ladder = false;
    }
    body.on_ladder &= reaches_ladder(tilemap, body.pos, body.standing_half);
    Some(body)
}

/// The nearest position that `fits` among the floor centers of the cells within
/// [`SEARCH_TILES`] of `from`.
fn nearest_floor(tilemap: &TileMap, from: Vec2, fits: impl Fn(Vec2) -> bool) -> Option<Vec2> {
    let origin = tilemap.world_to_cell(from);
    let range = -SEARCH_TILES..=SEARCH_TILES;
    range
        .clone()
        .flat_map(|row| range.clone().map(move |col| IVec2::new(col, row)))
        .filter(|offset| offset.length_squared() <= SEARCH_TILES * SEARCH_TILES)
        .map(|offset| origin.saturating_add(offset))
        .filter(|cell| {
            (0..tilemap.width as i32).contains(&cell.x)
                && (0..tilemap.height as i32).contains(&cell.y)
        })
        .map(|cell| {
            let floor = cell.as_vec2() + Vec2::new(0.5, 0.0);
            floor * tilemap.tile_size + Vec2::new(0.0, SKIN)
        })
        .filter(|&pos| fits(pos))
        .min_by(|a, b| {
            from.distance_squared(*a)
                .total_cmp(&from.distance_squared(*b))
        })
}

/// Reloads the watched files that changed, once per
/// [`HotReloadWatcher::poll_interval`]. A file that fails to load is reported
/// once and tried again when it changes; a map without room for a body is tried
/// again on every poll.
///
/// A new map replaces the [`WorldMap`] at once while its entities are spawned
/// through commands: order systems that read both after this one.
pub fn poll_hot_reload(
    time: Res<Time>,
    mut watcher: ResMut<HotReloadWatcher>,
    mut live: LiveWorld,
    mut reloaded: MessageWriter<ReloadEvent>,
) {
    watcher.elapsed += time.delta_secs();
    if !watcher.force_next_poll && watcher.elapsed < watcher.poll_interval {
        return;
    }
    let force = std::mem::take(&mut watcher.force_next_poll);
    watcher.elapsed = 0.0;
    for watch in &mut watcher.watches {
        if watch.changed(force) || watch.rejected {
            watch.reload(&mut live, &mut reloaded);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::Duration;

    use bevy::ecs::schedule::SingleThreadedExecutor;
    use bevy::ecs::world::CommandQueue;

    use super::*;
    use crate::assets::PngAssetCache;
    use crate::camera::{CameraRig, RoomTransition};
    use crate::cutscene::{
        ActiveCutscene, CutsceneDirector, CutsceneLibrary, PlayCutsceneEvent,
        start_cutscene_director,
    };
    use crate::interact::{
        Elevator, Interactable, InteractableKind, Inventory, PreservedWorldState, TriggerVolume,
        WorldEntity, spawn_world_entities,
    };
    use crate::physics::{LedgeState, MovingPlatform, MovingPlatforms, PlatformerBody};
    use crate::tiled::load_tiled;
    use crate::tilemap::{MapTileVisual, TileMapDirty, WorldMap};

    const TS: f32 = 16.0;

    /// A uniquely named directory that is removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("platformer-core-hot-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self, file: &str) -> PathBuf {
            self.0.join(file)
        }

        fn write(&self, file: &str, contents: impl AsRef<[u8]>) -> PathBuf {
            let path = self.path(file);
            fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A Tiled map drawn as rows from the top: `#` solid, `=` one-way, `H`
    /// ladder, anything else empty. Objects are placed in world coordinates.
    struct Level {
        rows: Vec<Vec<char>>,
        objects: Vec<String>,
        tileset: Option<&'static str>,
    }

    impl Level {
        /// An empty map with a solid floor in row 0.
        fn new(width: usize, height: usize) -> Self {
            let mut rows = vec![vec!['.'; width]; height];
            rows[height - 1] = vec!['#'; width];
            Self {
                rows,
                objects: Vec::new(),
                tileset: None,
            }
        }

        /// Draws the cell `(col, row)`, rows counted from the bottom.
        fn cell(mut self, col: usize, row: usize, tile: char) -> Self {
            let top = self.rows.len() - 1 - row;
            self.rows[top][col] = tile;
            self
        }

        fn fill(mut self, cols: std::ops::Range<usize>, rows: std::ops::Range<usize>) -> Self {
            for row in rows {
                for col in cols.clone() {
                    self = self.cell(col, row, '#');
                }
            }
            self
        }

        /// Takes the tileset from an external file.
        fn external(mut self, source: &'static str) -> Self {
            self.tileset = Some(source);
            self
        }

        /// An object with its bottom center at `pos`; a zero size is a point.
        fn object(
            mut self,
            class: &str,
            id: &str,
            pos: (f32, f32),
            size: (f32, f32),
            props: &str,
        ) -> Self {
            let height = self.rows.len() as f32 * TS;
            let (x, y) = (pos.0 - size.0 * 0.5, height - pos.1 - size.1);
            let point = size == (0.0, 0.0);
            self.objects.push(format!(
                r#"{{"id":{},"name":"","type":"{class}","point":{point},"x":{x},"y":{y},
                    "width":{},"height":{},
                    "properties":[{{"name":"id","type":"string","value":"{id}"}}{props}]}}"#,
                self.objects.len() + 1,
                size.0,
                size.1,
            ));
            self
        }

        /// A one tile wide, two tile high door on the floor of column `col`.
        fn door(self, id: &str, col: usize) -> Self {
            let x = col as f32 * TS + 8.0;
            self.object("Door", id, (x, TS), (16.0, 32.0), "")
        }

        fn player_spawn(self, x: f32) -> Self {
            self.object("PlayerSpawn", "spawn", (x, TS), (0.0, 0.0), "")
        }

        fn json(&self) -> String {
            let data: Vec<&str> = self
                .rows
                .iter()
                .flatten()
                .map(|tile| match tile {
                    '#' => "1",
                    '=' => "2",
                    'H' => "3",
                    _ => "0",
                })
                .collect();
            let data = data.join(",");
            let tileset = match self.tileset {
                Some(source) => format!(r#"{{"firstgid":1,"source":"{source}"}}"#),
                None => format!(r#"{{"firstgid":1,{}}}"#, tileset_members("tiles.png")),
            };
            format!(
                r#"{{"orientation":"orthogonal","width":{},"height":{},
                    "tilewidth":16,"tileheight":16,"tilesets":[{tileset}],"layers":[
                    {{"type":"tilelayer","name":"Collision","data":[{data}]}},
                    {{"type":"tilelayer","name":"Foreground","data":[{data}]}},
                    {{"type":"objectgroup","name":"objects","objects":[{}]}}]}}"#,
                self.rows[0].len(),
                self.rows.len(),
                self.objects.join(","),
            )
        }
    }

    fn tileset_members(image: &str) -> String {
        format!(
            r#""name":"tiles","tilewidth":16,"tileheight":16,"columns":4,"tilecount":8,
                "image":"{image}","imagewidth":64,"imageheight":32"#
        )
    }

    fn tsj(image: &str) -> String {
        format!("{{{}}}", tileset_members(image))
    }

    fn tiled() -> MapLoaderConfig {
        MapLoaderConfig::Tiled(TiledMapping::default())
    }

    /// An app running only the hot reload system.
    fn empty_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<HotReloadWatcher>()
            .add_message::<ReloadEvent>()
            .add_systems(Update, poll_hot_reload);
        app
    }

    fn watcher(app: &mut App) -> Mut<'_, HotReloadWatcher> {
        app.world_mut().resource_mut::<HotReloadWatcher>()
    }

    /// Loads `path` as the running game would and watches it.
    fn play(path: &Path) -> App {
        let mut app = empty_app();
        let mut map = load_tiled(path, &TiledMapping::default()).unwrap();
        let mut queue = CommandQueue::default();
        spawn_world_entities(
            &mut Commands::new(&mut queue, app.world()),
            &mut map,
            None,
            None,
            None,
            &Inventory::default(),
            &PreservedWorldState::default(),
        );
        queue.apply(app.world_mut());
        let dependencies = map.dependencies.clone();
        app.insert_resource(map);
        watcher(&mut app).watch_map(path, tiled(), dependencies);
        app
    }

    /// Writes `level` as the live map of a new app.
    fn start(dir: &TempDir, level: &Level) -> (App, PathBuf) {
        let path = dir.write("map.tmj", level.json());
        (play(&path), path)
    }

    fn events(app: &mut App) -> Vec<ReloadEvent> {
        app.world_mut()
            .resource_mut::<Messages<ReloadEvent>>()
            .drain()
            .collect()
    }

    fn poll(app: &mut App) -> Vec<ReloadEvent> {
        watcher(app).poll_now();
        app.update();
        events(app)
    }

    fn advance(app: &mut App, secs: f32) -> Vec<ReloadEvent> {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.update();
        events(app)
    }

    fn map_reloaded(path: &Path) -> Vec<ReloadEvent> {
        vec![ReloadEvent::MapReloaded {
            path: path.to_path_buf(),
        }]
    }

    fn live(app: &App) -> &WorldMap {
        app.world().resource::<WorldMap>()
    }

    fn solid(app: &App, col: isize, row: isize) -> bool {
        live(app).tilemap.is_solid(col, row)
    }

    fn body(app: &mut App, x: f32, y: f32) -> Entity {
        let body = PlatformerBody {
            pos: Vec2::new(x, y),
            grounded: true,
            ..default()
        };
        app.world_mut().spawn(body).id()
    }

    fn get(app: &App, entity: Entity) -> &PlatformerBody {
        app.world().get::<PlatformerBody>(entity).unwrap()
    }

    fn edit(app: &mut App, entity: Entity) -> Mut<'_, PlatformerBody> {
        app.world_mut().get_mut::<PlatformerBody>(entity).unwrap()
    }

    fn entities<C: Component>(app: &mut App) -> Vec<Entity> {
        let world = app.world_mut();
        let mut found: Vec<Entity> = world
            .query_filtered::<Entity, With<C>>()
            .iter(world)
            .collect();
        found.sort();
        found
    }

    fn door_open(app: &mut App, id: &str) -> bool {
        let world = app.world_mut();
        world
            .query::<&Interactable>()
            .iter(world)
            .find_map(|i| match i.kind {
                InteractableKind::Door { open, .. } if i.id == id => Some(open),
                _ => None,
            })
            .expect("door")
    }

    #[test]
    fn fnv1a_64_matches_the_reference_values_and_tells_contents_apart() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
        assert_ne!(fnv1a_64(b"ab"), fnv1a_64(b"ba"));
    }

    #[test]
    fn a_changed_map_is_picked_up_on_the_poll_interval() {
        let dir = TempDir::new("interval");
        let (mut app, path) = start(&dir, &Level::new(8, 6));
        assert_eq!(watcher(&mut app).poll_interval, 0.25);

        // Longer than before, so that no timestamp is needed to notice it.
        let edited = Level::new(8, 6).cell(3, 2, '#').json() + " ";
        dir.write("map.tmj", edited);
        assert_eq!(advance(&mut app, 0.125), []);
        assert!(!solid(&app, 3, 2));

        assert_eq!(advance(&mut app, 0.125), map_reloaded(&path));
        assert!(solid(&app, 3, 2));
        assert_eq!(advance(&mut app, 0.25), []);
    }

    #[test]
    fn poll_now_finds_an_edit_of_the_same_length_and_nothing_else() {
        let dir = TempDir::new("same-length");
        let before = Level::new(8, 6).cell(3, 2, '#');
        let (mut app, path) = start(&dir, &before);
        assert_eq!(poll(&mut app), []);

        let after = Level::new(8, 6).cell(4, 2, '#');
        assert_eq!(before.json().len(), after.json().len());
        dir.write("map.tmj", after.json());
        assert_eq!(poll(&mut app), map_reloaded(&path));
        assert!(solid(&app, 4, 2) && !solid(&app, 3, 2));

        // Rewriting the same content is not a change.
        dir.write("map.tmj", after.json());
        assert_eq!(poll(&mut app), []);
    }

    #[test]
    fn a_map_missing_during_an_atomic_save_keeps_the_live_one() {
        let dir = TempDir::new("gap");
        let level = Level::new(8, 6).door("door", 5);
        let (mut app, path) = start(&dir, &level);
        let spawned = entities::<WorldEntity>(&mut app);

        fs::remove_file(&path).unwrap();
        assert_eq!(poll(&mut app), []);
        assert_eq!(entities::<WorldEntity>(&mut app), spawned);
        assert!(solid(&app, 5, 1));

        // Back unchanged: nothing to do.
        dir.write("map.tmj", level.json());
        assert_eq!(poll(&mut app), []);

        fs::remove_file(&path).unwrap();
        assert_eq!(poll(&mut app), []);
        dir.write("map.tmj", Level::new(8, 6).json());
        assert_eq!(poll(&mut app), map_reloaded(&path));
        assert!(!solid(&app, 5, 1));
    }

    #[test]
    fn corrupt_maps_change_nothing_and_the_next_version_loads() {
        let dir = TempDir::new("corrupt");
        let (mut app, path) = start(&dir, &Level::new(8, 6).door("door", 5));
        let player = body(&mut app, 24.0, 16.05);
        let spawned = entities::<WorldEntity>(&mut app);
        let cells = live(&app).tilemap.clone();

        for broken in ["{", "{\"orientation\":", "[]"] {
            dir.write("map.tmj", broken);
            assert_eq!(poll(&mut app), [], "{broken}");
            // Saved again unchanged.
            dir.write("map.tmj", broken);
            assert_eq!(poll(&mut app), [], "{broken}");
            assert_eq!(live(&app).tilemap, cells);
            assert_eq!(entities::<WorldEntity>(&mut app), spawned);
            assert_eq!(get(&app, player).pos, Vec2::new(24.0, 16.05));
            // The broken content counts as seen, so it is reported only once.
            assert!(!watcher(&mut app).watches[0].changed(true), "{broken}");
        }

        dir.write("map.tmj", Level::new(8, 6).json());
        assert_eq!(poll(&mut app), map_reloaded(&path));
        assert!(!solid(&app, 5, 1));
    }

    #[test]
    fn a_tileset_edited_alone_reloads_the_map() {
        let dir = TempDir::new("dependency");
        let tileset = dir.write("set.tsj", tsj("a.png"));
        let (mut app, path) = start(&dir, &Level::new(8, 6).external("set.tsj"));

        dir.write("set.tsj", tsj("b.png"));
        assert_eq!(poll(&mut app), map_reloaded(&path));
        assert_eq!(live(&app).tilesets[0].rel_path, Path::new("b.png"));

        // Missing alone is an atomic save in progress.
        fs::remove_file(&tileset).unwrap();
        assert_eq!(poll(&mut app), []);
        dir.write("set.tsj", tsj("b.png"));
        assert_eq!(poll(&mut app), []);
    }

    #[test]
    fn a_change_made_while_a_tileset_is_missing_is_not_lost() {
        let dir = TempDir::new("missing-dependency");
        let tileset = dir.write("set.tsj", tsj("a.png"));
        let (mut app, path) = start(&dir, &Level::new(8, 6).external("set.tsj"));

        fs::remove_file(&tileset).unwrap();
        let edited = Level::new(8, 6).external("set.tsj").cell(3, 2, '#');
        dir.write("map.tmj", edited.json());
        assert_eq!(poll(&mut app), []);
        assert!(!solid(&app, 3, 2));

        dir.write("set.tsj", tsj("a.png"));
        assert_eq!(poll(&mut app), map_reloaded(&path));
        assert!(solid(&app, 3, 2));
    }

    #[test]
    fn fixing_a_newly_referenced_tileset_reloads_the_map() {
        for (name, broken) in [("new-corrupt", Some("{")), ("new-missing", None)] {
            let dir = TempDir::new(name);
            let (mut app, path) = start(&dir, &Level::new(8, 6));

            if let Some(broken) = broken {
                dir.write("new.tsj", broken);
            }
            dir.write("map.tmj", Level::new(8, 6).external("new.tsj").json());
            assert_eq!(poll(&mut app), [], "{name}");

            dir.write("new.tsj", tsj("new.png"));
            assert_eq!(poll(&mut app), map_reloaded(&path), "{name}");
            assert_eq!(live(&app).dependencies, [dir.path("new.tsj")]);

            // The new dependency is watched like the old ones.
            dir.write("new.tsj", tsj("newer.png"));
            assert_eq!(poll(&mut app), map_reloaded(&path), "{name}");
        }
    }

    #[test]
    fn a_reload_replaces_the_entities_and_keeps_their_state() {
        let targets = r#",{"name":"targets","type":"string","value":"lift"}"#;
        let waypoints = r#",{"name":"waypoints","type":"string","value":"100,40;100,8"},
            {"name":"active","type":"bool","value":false}"#;
        let level = |marker: usize| {
            Level::new(12, 6)
                .cell(marker, 4, '#')
                .door("door", 2)
                .object("Switch", "lever", (120.0, TS), (0.0, 0.0), targets)
                .object("Elevator", "lift", (100.0, TS), (32.0, 8.0), waypoints)
                .object(
                    "Trigger",
                    "trap",
                    (160.0, TS),
                    (16.0, 16.0),
                    r#",{"name":"event","type":"string","value":"on_enter"}"#,
                )
        };
        let dir = TempDir::new("state");
        let (mut app, path) = start(&dir, &level(0));
        assert!(solid(&app, 2, 1) && !door_open(&mut app, "door"));

        let world = app.world_mut();
        for mut interactable in world.query::<&mut Interactable>().iter_mut(world) {
            match &mut interactable.kind {
                InteractableKind::Door { open, .. } => *open = true,
                InteractableKind::Switch { toggled, .. } => *toggled = true,
                InteractableKind::Teleporter { .. } => {}
            }
        }
        let mut elevator = world.query::<&mut Elevator>().single_mut(world).unwrap();
        (elevator.active, elevator.current, elevator.direction) = (true, 0, -1);
        elevator.pos = Vec2::new(100.0, 60.0);
        world
            .query::<&mut TriggerVolume>()
            .single_mut(world)
            .unwrap()
            .fired = true;
        app.init_resource::<Inventory>()
            .init_resource::<TileMapDirty>()
            .init_resource::<MovingPlatforms>();
        app.world_mut().resource_mut::<Inventory>().insert("key");
        app.world_mut()
            .resource_mut::<TileMapDirty>()
            .destroyed_cells
            .push(UVec2::new(1, 0));
        app.world_mut()
            .resource_mut::<MovingPlatforms>()
            .platforms
            .push(MovingPlatform {
                id: "lift".to_owned(),
                min_x: 0.0,
                max_x: 1.0,
                prev_top_y: 0.0,
                cur_top_y: 0.0,
                delta: Vec2::ZERO,
            });
        app.insert_resource(CameraRig {
            current_room: Some("gone".to_owned()),
            transition: Some(RoomTransition {
                from: Vec2::ZERO,
                to: Vec2::ONE,
                elapsed: 0.0,
                duration: 1.0,
            }),
            ..default()
        });
        let player = body(&mut app, 100.0, 64.0);
        edit(&mut app, player).on_moving_platform = Some("lift".to_owned());
        app.world_mut()
            .entity_mut(player)
            .insert(Transform::from_xyz(0.0, 0.0, 250.0));
        let before = entities::<WorldEntity>(&mut app);

        dir.write("map.tmj", level(1).json());
        assert_eq!(poll(&mut app), map_reloaded(&path));

        let after = entities::<WorldEntity>(&mut app);
        assert_eq!(after.len(), before.len());
        assert!(after.iter().all(|e| !before.contains(e)));
        assert!(door_open(&mut app, "door") && !solid(&app, 2, 1));
        let world = app.world_mut();
        for interactable in world.query::<&Interactable>().iter(world) {
            if let InteractableKind::Switch { toggled, .. } = interactable.kind {
                assert!(toggled);
            }
        }
        let elevator = world.query::<&Elevator>().single(world).unwrap();
        assert_eq!(
            (elevator.active, elevator.current, elevator.direction),
            (true, 0, -1)
        );
        assert_eq!(elevator.pos, Vec2::new(100.0, 60.0));
        assert!(world.query::<&TriggerVolume>().single(world).unwrap().fired);
        assert!(world.resource::<Inventory>().contains("key"));
        assert!(world.resource::<TileMapDirty>().destroyed_cells.is_empty());
        assert!(world.resource::<MovingPlatforms>().platforms.is_empty());
        let rig = world.resource::<CameraRig>();
        assert_eq!((&rig.current_room, &rig.transition), (&None, &None));
        let transform = world.get::<Transform>(player).unwrap();
        assert_eq!(transform.translation, Vec3::new(100.0, 64.0, 250.0));
        assert_eq!(get(&app, player).on_moving_platform, None);
    }

    #[test]
    fn a_reload_respawns_the_tile_visuals() {
        let dir = TempDir::new("visuals");
        let (mut app, path) = start(&dir, &Level::new(8, 6));
        app.init_resource::<Assets<Image>>()
            .init_resource::<PngAssetCache>();
        dir.write("map.tmj", Level::new(8, 6).cell(3, 2, '#').json());
        assert_eq!(poll(&mut app), map_reloaded(&path));
        let first = entities::<MapTileVisual>(&mut app);
        assert_eq!(first.len(), 9);

        dir.write("map.tmj", Level::new(8, 6).json());
        assert_eq!(poll(&mut app), map_reloaded(&path));
        let second = entities::<MapTileVisual>(&mut app);
        assert_eq!(second.len(), 8);
        assert!(second.iter().all(|e| !first.contains(e)));
    }

    #[test]
    fn a_door_closing_on_a_body_moves_it_to_the_nearest_clear_floor() {
        let dir = TempDir::new("relocate");
        let (mut app, path) = start(&dir, &Level::new(12, 6));
        let player = body(&mut app, 90.0, 16.05);
        {
            let mut body = edit(&mut app, player);
            body.vel = Vec2::new(50.0, -20.0);
        }

        dir.write("map.tmj", Level::new(12, 6).door("door", 5).json());
        assert_eq!(poll(&mut app), map_reloaded(&path));

        let body = get(&app, player);
        assert_eq!(body.pos, Vec2::new(104.0, 16.05));
        assert_eq!((body.vel, body.grounded), (Vec2::ZERO, false));
        assert!(solid(&app, 5, 1) && solid(&app, 5, 2));
    }

    #[test]
    fn a_door_saved_as_open_leaves_the_body_in_place() {
        let dir = TempDir::new("open-door");
        let (mut app, path) = start(&dir, &Level::new(12, 6).door("door", 5));
        let world = app.world_mut();
        for mut interactable in world.query::<&mut Interactable>().iter_mut(world) {
            if let InteractableKind::Door {
                open,
                pending_close,
                ..
            } = &mut interactable.kind
            {
                (*open, *pending_close) = (true, true);
            }
        }
        let player = body(&mut app, 88.0, 16.05);

        dir.write(
            "map.tmj",
            Level::new(12, 6).door("door", 5).cell(0, 3, '#').json(),
        );
        assert_eq!(poll(&mut app), map_reloaded(&path));
        assert_eq!(get(&app, player).pos, Vec2::new(88.0, 16.05));
        assert!(get(&app, player).grounded);
        assert!(!solid(&app, 5, 1));
    }

    #[test]
    fn the_search_reaches_four_tiles_and_no_further() {
        // Everything is solid except the floor cell under test, `free` columns
        // to the right of the body in column 2, and the spawn in column 14.
        for (free, expected) in [(4, 104.0), (5, 232.0)] {
            let dir = TempDir::new(&format!("radius-{free}"));
            let (mut app, path) = start(&dir, &Level::new(16, 8));
            let player = body(&mut app, 40.0, 16.05);
            let blocked = Level::new(16, 8)
                .fill(0..2 + free, 1..8)
                .fill(3 + free..14, 1..8)
                .fill(15..16, 1..8)
                .player_spawn(232.0);

            dir.write("map.tmj", blocked.json());
            assert_eq!(poll(&mut app), map_reloaded(&path));
            let pos = get(&app, player).pos;
            assert_eq!(pos.x, expected, "{free}");
            assert!((pos.y - 16.0).abs() <= 0.05, "{free}: {pos}");
        }
    }

    /// A map whose only free cells are the two above the floor of column 7.
    fn one_gap() -> Level {
        Level::new(10, 6).fill(0..7, 1..6).fill(8..10, 1..6)
    }

    #[test]
    fn a_body_without_room_aborts_the_whole_reload() {
        let dir = TempDir::new("abort");
        let tileset = |image: &str| dir.write("set.tsj", tsj(image));
        tileset("a.png");
        let (mut app, path) = start(&dir, &Level::new(12, 6).external("set.tsj").door("door", 9));
        app.init_resource::<Assets<Image>>()
            .init_resource::<PngAssetCache>()
            .init_resource::<MovingPlatforms>();
        let near = body(&mut app, 120.0, 16.05);
        let far = body(&mut app, 24.0, 16.05);
        edit(&mut app, near).on_moving_platform = Some("lift".to_owned());
        let spawned = entities::<WorldEntity>(&mut app);
        let cells = live(&app).tilemap.clone();

        // `near` fits into column 7, `far` is too far from it.
        dir.write("map.tmj", one_gap().external("set.tsj").json());
        assert_eq!(poll(&mut app), []);

        assert_eq!(live(&app).tilemap, cells);
        assert_eq!(entities::<WorldEntity>(&mut app), spawned);
        assert!(entities::<MapTileVisual>(&mut app).is_empty());
        assert_eq!(get(&app, near).pos, Vec2::new(120.0, 16.05));
        assert_eq!(get(&app, near).on_moving_platform.as_deref(), Some("lift"));
        assert_eq!(get(&app, far).pos, Vec2::new(24.0, 16.05));

        // Applied without another save once there is room.
        assert_eq!(poll(&mut app), []);
        edit(&mut app, far).pos = Vec2::new(88.0, 16.05);
        assert_eq!(poll(&mut app), map_reloaded(&path));
        // Both bodies take the same spot: bodies do not collide.
        assert_eq!(get(&app, near).pos.x, 120.0);
        assert_eq!(get(&app, far).pos.x, 120.0);
    }

    #[test]
    fn a_smaller_map_pulls_outside_bodies_back_in() {
        let dir = TempDir::new("smaller");
        let (mut app, path) = start(&dir, &Level::new(20, 8));
        let near = body(&mut app, 140.0, 16.05);
        let far = body(&mut app, 280.0, 16.05);
        let fallen = body(&mut app, 40.0, -30.0);
        let above = body(&mut app, 40.0, 200.0);

        dir.write("map.tmj", Level::new(8, 6).player_spawn(24.0).json());
        assert_eq!(poll(&mut app), map_reloaded(&path));

        assert_eq!(get(&app, near).pos, Vec2::new(120.0, 16.05));
        assert_eq!(get(&app, far).pos, Vec2::new(24.0, 16.0));
        assert_eq!(get(&app, fallen).pos, Vec2::new(40.0, 16.05));
        // Above the map is open air, from where a body falls back in.
        assert_eq!(get(&app, above).pos, Vec2::new(40.0, 200.0));
    }

    #[test]
    fn a_ledge_or_ladder_that_disappears_lets_the_body_go() {
        let level = |wall: bool, ladder: bool| {
            let mut level = Level::new(12, 8);
            if wall {
                level = level.cell(5, 3, '#');
            }
            if ladder {
                level = level.cell(9, 1, 'H').cell(9, 2, 'H');
            }
            level
        };
        let dir = TempDir::new("support");
        let (mut app, _) = start(&dir, &level(true, true));
        let hanging = body(&mut app, 74.0, 42.0);
        let climbing = body(&mut app, 74.0, 50.0);
        let on_ladder = body(&mut app, 152.0, 20.0);
        let ledge = LedgeState::Hanging {
            wall_col: 5,
            wall_row: 3,
            facing: 1.0,
            corner: Vec2::new(80.0, 64.0),
            hang_pos: Vec2::new(74.0, 42.0),
            target: Vec2::new(87.0, 64.0),
        };
        let climb = LedgeState::Climbing {
            wall_col: 5,
            wall_row: 3,
            start: Vec2::new(74.0, 42.0),
            target: Vec2::new(87.0, 64.0),
            last_safe_pos: Vec2::new(74.0, 50.0),
            elapsed: 0.1,
            duration: 0.34,
            end_crouched: false,
        };
        edit(&mut app, hanging).ledge = ledge;
        edit(&mut app, climbing).ledge = climb;
        edit(&mut app, on_ladder).on_ladder = true;

        // An unrelated edit keeps both supports.
        dir.write("map.tmj", level(true, true).cell(0, 6, '#').json());
        assert_eq!(poll(&mut app).len(), 1);
        assert_eq!(get(&app, hanging).ledge, ledge);
        assert_eq!(get(&app, climbing).ledge, climb);
        assert!(get(&app, on_ladder).on_ladder);

        dir.write("map.tmj", level(false, false).json());
        assert_eq!(poll(&mut app).len(), 1);
        for entity in [hanging, climbing] {
            assert_eq!(get(&app, entity).ledge, LedgeState::None);
            assert!(!get(&app, entity).crouching);
        }
        assert_eq!(get(&app, hanging).pos, Vec2::new(74.0, 42.0));
        assert!(!get(&app, on_ladder).on_ladder);
    }

    #[test]
    fn a_climb_let_go_under_a_ceiling_ends_crouched() {
        let level = Level::new(12, 8).cell(5, 1, '#');
        let dir = TempDir::new("climb-ceiling");
        let (mut app, _) = start(&dir, &level);
        let player = body(&mut app, 74.0, 16.05);
        edit(&mut app, player).ledge = LedgeState::Climbing {
            wall_col: 5,
            wall_row: 1,
            start: Vec2::new(74.0, 10.0),
            target: Vec2::new(87.0, 32.0),
            last_safe_pos: Vec2::new(74.0, 16.05),
            elapsed: 0.1,
            duration: 0.34,
            end_crouched: true,
        };

        // Only a crouched body fits below the new ceiling in row 2.
        dir.write("map.tmj", Level::new(12, 8).cell(4, 2, '#').json());
        assert_eq!(poll(&mut app).len(), 1);
        let body = get(&app, player);
        assert_eq!(body.ledge, LedgeState::None);
        assert!(body.crouching);
        assert_eq!(body.pos, Vec2::new(74.0, 16.05));
    }

    #[test]
    fn watching_another_map_loads_it_on_the_next_poll() {
        let dir = TempDir::new("switch");
        let (mut app, _) = start(&dir, &Level::new(8, 6));
        let other = dir.write("other.tmj", Level::new(8, 6).cell(3, 2, '#').json());

        watcher(&mut app).watch_map(&other, tiled(), Vec::new());
        assert_eq!(poll(&mut app), map_reloaded(&other));
        assert!(solid(&app, 3, 2));

        // Only one map is watched, and watching it again changes nothing.
        dir.write("map.tmj", Level::new(10, 6).json());
        watcher(&mut app).watch_map(&other, tiled(), Vec::new());
        assert_eq!(poll(&mut app), []);

        dir.write("other.tmj", Level::new(10, 6).json());
        watcher(&mut app).unwatch_map();
        assert_eq!(poll(&mut app), []);
        assert_eq!(live(&app).tilemap.width, 8);
    }

    #[test]
    fn a_map_that_did_not_exist_yet_is_inserted() {
        let dir = TempDir::new("late");
        let mut app = empty_app();
        watcher(&mut app).watch_map(dir.path("map.tmj"), tiled(), Vec::new());
        assert_eq!(poll(&mut app), []);

        let path = dir.write("map.tmj", Level::new(8, 6).door("door", 5).json());
        assert_eq!(poll(&mut app), map_reloaded(&path));
        assert!(solid(&app, 5, 1));
        assert_eq!(entities::<WorldEntity>(&mut app).len(), 1);
    }

    #[test]
    fn later_systems_see_the_new_map_only_with_the_new_entities() {
        #[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
        enum Set {
            Reload,
            Empty,
            Game,
        }
        #[derive(Resource, Default)]
        struct Seen(Vec<(usize, usize)>);

        let dir = TempDir::new("same-frame");
        let (mut app, path) = start(&dir, &Level::new(8, 6));
        app.init_resource::<Seen>();
        let mut schedule = Schedule::new(Update);
        schedule.set_executor(SingleThreadedExecutor::new());
        schedule.configure_sets((Set::Reload, Set::Empty, Set::Game).chain());
        schedule.add_systems((
            (|map: Res<WorldMap>, doors: Query<&Interactable>, mut seen: ResMut<Seen>| {
                seen.0.push((map.tilemap.width, doors.iter().count()));
            })
            .in_set(Set::Game),
            poll_hot_reload.in_set(Set::Reload),
        ));
        app.add_schedule(schedule);

        dir.write("map.tmj", Level::new(10, 6).door("door", 5).json());
        assert_eq!(poll(&mut app), map_reloaded(&path));
        assert_eq!(app.world().resource::<Seen>().0, [(10, 1)]);
    }

    fn cutscene(text: &str) -> String {
        format!(
            r#"{{"id": "memory", "duration": 5.0,
                "dialogue": [{{"start": 0.0, "end": 4.0, "text": "{text}"}}]}}"#
        )
    }

    fn line(app: &App) -> String {
        let library = app.world().resource::<CutsceneLibrary>();
        library.get("memory").unwrap().0.dialogue[0].text.clone()
    }

    #[test]
    fn a_cutscene_reload_leaves_the_playing_one_alone() {
        let dir = TempDir::new("cutscene");
        let path = dir.write("memory.cutscene.json", cutscene("first"));
        let mut app = empty_app();
        app.init_resource::<CutsceneLibrary>()
            .init_resource::<CutsceneDirector>()
            .add_message::<PlayCutsceneEvent>()
            .add_systems(Update, start_cutscene_director.after(poll_hot_reload));
        app.world_mut()
            .resource_mut::<CutsceneLibrary>()
            .load_file(&path)
            .unwrap();
        watcher(&mut app).watch_cutscene("memory", &path);
        app.world_mut().write_message(PlayCutsceneEvent {
            id: "memory".to_owned(),
        });
        app.update();

        dir.write("memory.cutscene.json", "{\"id\": \"memory\"");
        assert_eq!(poll(&mut app), []);
        assert_eq!(line(&app), "first");

        dir.write("memory.cutscene.json", cutscene("other"));
        assert_eq!(
            poll(&mut app),
            [ReloadEvent::CutsceneReloaded {
                id: "memory".to_owned(),
                path: path.clone(),
            }]
        );
        assert_eq!(line(&app), "other");
        let director = app.world().resource::<CutsceneDirector>();
        let playing: &ActiveCutscene = director.active.as_ref().unwrap();
        assert_eq!(playing.def.dialogue[0].text, "first");

        watcher(&mut app).clear();
        dir.write("memory.cutscene.json", cutscene("third"));
        assert_eq!(poll(&mut app), []);
    }

    fn png(dir: &TempDir, width: u32) -> Vec<u8> {
        let image = Image::new_fill(
            bevy::render::render_resource::Extent3d {
                width,
                height: 1,
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            &[0, 255, 0, 255],
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::MAIN_WORLD,
        );
        let path = dir.path("encoded.png");
        image.try_into_dynamic().unwrap().save(&path).unwrap();
        fs::read(path).unwrap()
    }

    #[test]
    fn an_image_reload_keeps_the_handle_and_survives_a_corrupt_file() {
        let dir = TempDir::new("image");
        let path = dir.write("a.png", png(&dir, 1));
        let wider = png(&dir, 3);
        let mut app = empty_app();
        app.init_resource::<Assets<Image>>()
            .init_resource::<PngAssetCache>();
        let handle = app
            .world_mut()
            .resource_scope(|world, mut cache: Mut<PngAssetCache>| {
                let mut images = world.resource_mut::<Assets<Image>>();
                cache.load_png(&path, &mut images).handle
            });
        watcher(&mut app).watch_image(&path);
        let width = |app: &App| {
            let images = app.world().resource::<Assets<Image>>();
            images.get(&handle).unwrap().width()
        };
        let reloaded = vec![ReloadEvent::ImageReloaded { path: path.clone() }];

        dir.write("a.png", "half");
        assert_eq!(poll(&mut app), []);
        assert_eq!(width(&app), 1);

        dir.write("a.png", &wider);
        assert_eq!(poll(&mut app), reloaded);
        assert_eq!(width(&app), 3);
    }

    #[test]
    fn an_image_change_is_announced_without_render_resources() {
        let dir = TempDir::new("headless-image");
        let path = dir.write("a.png", "one");
        let mut app = empty_app();
        watcher(&mut app).watch_image(&path);

        dir.write("a.png", "two");
        assert_eq!(poll(&mut app), [ReloadEvent::ImageReloaded { path }]);
    }
}
