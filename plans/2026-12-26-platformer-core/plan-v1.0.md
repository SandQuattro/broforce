# Reusable 2D Platformer Engine Core Implementation Plan v1.0

**Date:** 2026-12-26
**Status:** in-progress
**Spec:** ./spec.md
**Goal:** Convert `broforce-rs` into a Cargo workspace housing a standalone, zero-extra-dependency Bevy `0.20.1` 2D platformer engine crate (`crates/platformer-core`) with LDtk/Tiled/PNG loading, fixed-step cinematic platformer physics, dual-mode camera, interactions, Flashback-style cutscenes, live hot-reload, and a runnable 2-room Flashback showcase demo while preserving full `broforce-rs` parity.
**Architecture:** A root Cargo workspace (`resolver = "3"`) keeps `broforce-rs` at `.` and adds `crates/platformer-core`, sharing `sample_curve` and `CameraShake` back into `broforce-rs` without touching Broforce's gameplay or level loaders. `PlatformerCorePlugin` chains six `CoreSystemSet` stages (`HotReload -> Input -> Interact -> Cutscene -> Physics -> Camera`) over one authoritative `WorldMap` resource and optional Bevy render/audio resources so every system runs cleanly in headless tests and rendered Metal builds.
**Tech Stack:** Rust `1.100.0` (edition 2024), Bevy `=0.20.1` (`default-features = false, features = ["2d", "bevy_audio", "wav"]`), Python 3 + Pillow (`uv run --with Pillow`) for deterministic original demo asset generation.

> For agentic workers: implement task-by-task. Checkbox syntax for tracking. Implementers do not commit; the orchestrator validates each diff, runs tests, and commits.

## File Map

### Modify
- `Cargo.toml`
- `Cargo.lock`
- `Makefile`
- `src/vfx.rs`
- `src/cutscene.rs`
- `README.md`

### Create
- `crates/platformer-core/Cargo.toml`
- `crates/platformer-core/src/lib.rs`
- `crates/platformer-core/src/json.rs`
- `crates/platformer-core/src/curve.rs`
- `crates/platformer-core/src/tilemap.rs`
- `crates/platformer-core/src/ldtk.rs`
- `crates/platformer-core/src/tiled.rs`
- `crates/platformer-core/src/assets.rs`
- `crates/platformer-core/src/physics.rs`
- `crates/platformer-core/src/camera.rs`
- `crates/platformer-core/src/interact.rs`
- `crates/platformer-core/src/cutscene.rs`
- `crates/platformer-core/src/hot_reload.rs`
- `crates/platformer-core/tests/integration.rs`
- `crates/platformer-core/examples/flashback_demo.rs`
- `scripts/gen_flashback_demo_assets.py`
- `assets/demos/flashback/tileset.png`
- `assets/demos/flashback/explorer.png`
- `assets/demos/flashback/props.png`
- `assets/demos/flashback/holocube_bg.png`
- `assets/demos/flashback/sfx/pickup.wav`
- `assets/demos/flashback/sfx/holocube_chime.wav`
- `assets/demos/flashback/sfx/door_open.wav`
- `assets/demos/flashback/maps/titan_station.ldtk`
- `assets/demos/flashback/maps/titan_station.tmj`
- `assets/demos/flashback/cutscenes/holocube_memory.cutscene.json`

### Out-of-scope
- `src/main.rs`, `src/terrain.rs`, `src/player/**`, `src/doodads.rs`, `src/triggers.rs`, `src/level.rs`, `src/assets/**`, `src/enemies.rs`, `src/bosses.rs`, `src/final_bosses.rs`, `src/audio.rs`, `src/hud.rs`, `src/menu.rs`, `src/intro.rs`, `src/extraction.rs`, `src/flow.rs`, `src/input.rs`, `src/parallax.rs`, `src/save.rs`, `assets/local/**` (untouched Broforce gameplay, UI, and extracted local assets).

---

## Tasks

### Baseline

#### `T0.0` (`gate`) — Verify clean baseline and capture Broforce reference frames
**Files:**
- Read-only check (no repository files edited)

**Contracts:**
- Base branch is clean except `plans/` files; `make check`, `make build`, and `make verify-level` must already pass before any task starts.
- Capture two baseline offscreen PNGs of `broforce-rs` in `/tmp` for visual comparison after P1 and P5.

**Steps:**
- [ ] Run `make check && make build && make verify-level`. Expect exit code `0`, zero clippy warnings, all 307 `broforce-rs` tests passing, and byte-for-byte `Level1a` verification success. If red, STOP and report.
- [ ] Capture baseline start frame:
  ```bash
  rm -f /tmp/bf_baseline_start.png && BF_SCREENSHOT=/tmp/bf_baseline_start.png BF_SHOT_DELAY=1.5 ./target/release/broforce-rs >/tmp/bf_base_start.log 2>&1 & PID=$!; for _ in $(seq 1 60); do [ -s /tmp/bf_baseline_start.png ] && break; sleep 0.25; done; kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; ls -lh /tmp/bf_baseline_start.png
  ```
  Expect non-empty `/tmp/bf_baseline_start.png` and zero panics in `/tmp/bf_base_start.log`.
- [ ] Capture baseline `BF_CUTSCENE=0` frame:
  ```bash
  rm -f /tmp/bf_baseline_cutscene0.png && BF_CUTSCENE=0 BF_SCREENSHOT=/tmp/bf_baseline_cutscene0.png BF_SHOT_DELAY=1.5 ./target/release/broforce-rs >/tmp/bf_base_cut.log 2>&1 & PID=$!; for _ in $(seq 1 60); do [ -s /tmp/bf_baseline_cutscene0.png ] && break; sleep 0.25; done; kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; ls -lh /tmp/bf_baseline_cutscene0.png
  ```
  Expect non-empty `/tmp/bf_baseline_cutscene0.png` and zero panics in `/tmp/bf_base_cut.log`.

---

### P1 — Workspace, JSON Parser, Map IR, LDtk/Tiled & PNG Loaders

#### `T1.1` (`heavy`) — Set up Cargo workspace, shared utilities (`json`, `curve`, `CameraShake`), and `broforce-rs` re-exports
**Files:**
- Modify: `Cargo.toml`, `Cargo.lock`, `Makefile`, `src/vfx.rs`, `src/cutscene.rs`
- Create: `crates/platformer-core/Cargo.toml`, `crates/platformer-core/src/lib.rs`, `crates/platformer-core/src/json.rs`, `crates/platformer-core/src/curve.rs`, `crates/platformer-core/src/camera.rs`
- Test: unit tests inside `crates/platformer-core/src/json.rs`, `crates/platformer-core/src/curve.rs`, `crates/platformer-core/src/camera.rs`, plus existing `broforce-rs` tests in `src/vfx.rs` and `src/cutscene.rs`

**Contracts:**
- **Root `Cargo.toml`:** Add `[workspace]` with `members = [".", "crates/platformer-core"]` and `resolver = "3"`; add `[workspace.dependencies]` with `bevy = { version = "=0.20.1", default-features = false, features = ["2d", "bevy_audio", "wav"] }`; in `[dependencies]` set `bevy = { workspace = true }` and `platformer-core = { path = "crates/platformer-core" }`. Keep `[package] name = "broforce-rs"` and dev profile settings intact.
- **`crates/platformer-core/Cargo.toml`:** `[package] name = "platformer-core"`, `version = "0.1.0"`, `edition = "2024"`; `[dependencies]` contains ONLY `bevy = { workspace = true }`.
- **`Cargo.lock`:** Update via a single `cargo check --workspace --offline`. `git diff master -- Cargo.lock` must show ONLY the new local `platformer-core` package entry and the `broforce-rs -> platformer-core` dependency edge (zero external registry crates added or modified).
- **`Makefile`:** Update `fmt` to `cargo fmt --all`, `test` to `cargo test --workspace --locked`, and `check` to `cargo fmt --all --check` + `cargo clippy --workspace --locked --all-targets -- -D warnings` + `cargo test --workspace --locked`.
- **`json.rs`:**
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct JsonError { pub line: usize, pub col: usize, pub message: String }` implementing `Display` and `std::error::Error`.
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub enum JsonNumber { Int(i64), Float(f64) }` with `pub fn as_i64(&self) -> Option<i64>`, `pub fn as_u64(&self) -> Option<u64>`, `pub fn as_f64(&self) -> f64`.
  - `#[derive(Debug, Clone, PartialEq)] pub enum JsonValue { Null, Bool(bool), Number(JsonNumber), String(String), Array(Vec<JsonValue>), Object(BTreeMap<String, JsonValue>) }` with accessors (`is_null`, `as_bool`, `as_i64`, `as_u64`, `as_f64`, `as_str`, `as_array`, `as_object`, `get(&str) -> Option<&JsonValue>`).
  - `pub fn parse_json(input: &str) -> Result<JsonValue, JsonError>`: strict RFC 8259 recursive-descent parser; integer tokens without `.`/`e`/`E` parse as exact `i64` first (preserving `9007199254740993`), falling back to finite `f64`; non-finite floats return `Err`; duplicate object keys use last-key-wins; `\uXXXX` escapes decode UTF-16 surrogate pairs and reject lone surrogates/unescaped control chars; rejects trailing non-whitespace tokens and nesting depth `> 128`.
- **`curve.rs`:**
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub enum Easing { #[default] Linear, EaseIn, EaseOut, EaseInOut, Step }`
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub struct Keyframe { pub t: f32, pub value: f32, pub easing: Easing }`
  - `pub fn sample_curve(keys: &[(f32, f32)], t: f32) -> f32` matching `src/cutscene.rs:73-89` exactly (empty -> `0.0`, `t <= first.t` -> `first.v`, window interp with `(t1 - t0).max(1e-5)` clamped `0..=1`, `t > last.t` -> `last.v`).
  - `pub fn sample_eased_curve(keys: &[Keyframe], t: f32) -> f32` applying `Linear` (`u`), `EaseIn` (`u*u`), `EaseOut` (`1 - (1-u)^2`), `EaseInOut` (`u*u*(3 - 2*u)`), `Step` (`0.0` for `t < t1`, snapping at `t >= t1`).
- **`camera.rs` (P1 slice):**
  - `#[derive(Resource, Default, Debug, Clone)] pub struct CameraShake { pub trauma: f32, pub timer: f32, pub last_offset: Vec2 }`
  - `CameraShake::add(&mut self, amount: f32)` clamps to `[0.0, 1.35]`.
  - `CameraShake::step(&mut self, dt: f32) -> Vec2` matches `src/vfx.rs:186-199` identically (`<= 0.001` zeroes, `mag = trauma*trauma*7.5`, `ox = (timer*73.0).sin()*mag`, `oy = (timer*97.0 + 1.3).cos()*mag`, decay `2.6 * dt`).
- **`broforce-rs` sharing:**
  - `src/vfx.rs:173-200` replaced by `pub use platformer_core::camera::CameraShake;`.
  - `src/cutscene.rs:72-89` replaced by `use platformer_core::curve::sample_curve;`.

**Steps:**
- [ ] Update root `Cargo.toml`, create `crates/platformer-core/Cargo.toml`, update `Makefile`, create stub `lib.rs`/`json.rs`/`curve.rs`/`camera.rs` exporting the contracted signatures (`unimplemented!()` bodies), and run `cargo check --workspace --offline` once to update `Cargo.lock`. Verify `git diff master -- Cargo.lock` adds only the local `platformer-core` package and path edge.
- [ ] Write failing unit tests first in `json.rs` (primitives, nested objects/arrays, `\uXXXX` + surrogate pair `😀`, exact `i64` `9007199254740993`, scientific notation, `line:col` errors, trailing token rejection, depth `> 128` rejection), `curve.rs` (clamping, exact `broforce-rs` `eval_cam_shake` sample points, `EaseIn`/`EaseOut`/`EaseInOut`/`Step`), and `camera.rs` (`CameraShake::add` clamping & `CameraShake::step` exact numerical parity).
- [ ] Run `cargo test --locked -p platformer-core` and confirm the new tests fail (red).
- [ ] Implement `json.rs`, `curve.rs`, P1 `camera.rs`, and wire `pub use platformer_core::camera::CameraShake;` in `src/vfx.rs` and `use platformer_core::curve::sample_curve;` in `src/cutscene.rs`.
- [ ] Run `make check`. Expect exit code `0`, all new `platformer-core` unit tests and all 307 `broforce-rs` tests passing, zero clippy warnings.

---

#### `T1.2` (`heavy`) — Implement `WorldMap` IR, PNG asset cache, and base `PlatformerCorePlugin`
**Files:**
- Create: `crates/platformer-core/src/tilemap.rs`, `crates/platformer-core/src/assets.rs`, `crates/platformer-core/tests/integration.rs`
- Modify: `crates/platformer-core/src/lib.rs`
- Test: unit tests in `crates/platformer-core/src/tilemap.rs` and `crates/platformer-core/src/assets.rs`; headless empty-app test in `crates/platformer-core/tests/integration.rs`

**Contracts:**
- **`tilemap.rs` constants & error:**
  - `pub const MAX_MAP_CELLS: usize = 262_144;`
  - `pub const MAX_VISUAL_LAYERS: usize = 32;`
  - `pub const MAX_TILES_PER_LAYER: usize = 65_536;`
  - `pub const Z_LAYER_BASE: f32 = -200.0;`
  - `pub const Z_LAYER_STEP: f32 = 10.0;`
  - `pub const Z_TILE_STRIDE: f32 = 1e-4;`
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub enum MapLoadError { Io(String), Json(JsonError), MissingField(String), InvalidType(String), InvalidDimensions(String), UnsupportedFeature(&'static str), DuplicateEntityId(String), InvalidReference(String) }` implementing `Display` and `std::error::Error`.
- **`tilemap.rs` IR types:**
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub enum TileKind { #[default] Empty, Solid, OneWay, Ladder, Hazard, Destructible { hp: i32, max_hp: i32 } }`
  - `#[derive(Debug, Clone, PartialEq)] pub struct TileMap { pub width: usize, pub height: usize, pub tile_size: f32, pub cells: Vec<TileKind> }` with `new(width, height, tile_size)`, `get(col: isize, row: isize) -> TileKind` (out-of-bounds -> `Empty`), `set(col: usize, row: usize, kind: TileKind)`, `is_solid(col: isize, row: isize) -> bool` (`Solid | Destructible { .. }`), `is_one_way`, `is_ladder`, `is_hazard`, `world_to_cell(pos: Vec2) -> IVec2`, `cell_bounds(col: usize, row: usize) -> Rect`, `world_size() -> Vec2`.
  - `#[derive(Resource, Default, Debug, Clone)] pub struct TileMapDirty { pub destroyed_cells: Vec<UVec2> }`
  - `#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)] pub struct MapTileVisual { pub col: usize, pub row: usize, pub collision_synced: bool }`
  - `#[derive(Debug, Clone, PartialEq)] pub struct RoomBounds { pub id: String, pub min: Vec2, pub max: Vec2 }`
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct TilesetRef { pub id: String, pub rel_path: PathBuf, pub tile_size: UVec2, pub columns: u32, pub tile_count: u32, pub margin: u32, pub spacing: u32, pub image_size: UVec2 }`
  - `#[derive(Debug, Clone, PartialEq)] pub struct VisualTile { pub col: usize, pub row: usize, pub world_pos: Vec2, pub tileset_id: String, pub src_px: UVec2, pub src_size: UVec2, pub flip_x: bool, pub flip_y: bool, pub alpha: f32 }`
  - `#[derive(Debug, Clone, PartialEq)] pub struct TileLayer { pub name: String, pub z_order: f32, pub opacity: f32, pub collision_synced: bool, pub tiles: Vec<VisualTile> }`
  - `#[derive(Debug, Clone, PartialEq)] pub enum FieldValue { Int(i64), Float(f64), Bool(bool), String(String), Point(Vec2), Array(Vec<FieldValue>) }`
  - `#[derive(Debug, Clone, PartialEq)] pub struct EntitySpawn { pub id: String, pub kind: String, pub pos: Vec2, pub size: Vec2, pub fields: HashMap<String, FieldValue> }` (`pos` is bottom-center in world Y-up pixels).
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub enum TriggerEvent { OnEnter, OnInteract, OnItemPickup(String) }` + `pub fn parse_trigger_event(raw: &str) -> Option<TriggerEvent>` (`"on_enter"`/`"enter"`, `"on_interact"`/`"interact"`, `"on_item_pickup:<item_id>"`).
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub enum CameraModePreset { RoomSnap { transition_secs: f32 }, SmoothFollow }`
  - `#[derive(Debug, Clone, PartialEq)] pub enum SceneAction { PlayCutscene(String), OpenDoor(String), CloseDoor(String), ToggleTarget(String), ActivateElevator(String), GiveItem(String), CameraShake(f32), SetCameraMode(CameraModePreset), Custom { name: String, payload: String } }` + `pub fn parse_scene_action(raw: &str) -> Option<SceneAction>` implementing the exact spec grammar (`play_cutscene:<id>`, `open_door:<id>`, `close_door:<id>`, `toggle:<id>`, `activate_elevator:<id>`, `give_item:<item_id>`, `shake:<f32>`, `camera_mode:room[:<secs>]` defaulting to `0.35`, `camera_mode:smooth`, `custom:<name>:<payload>`; logs `warn!` and returns `None` on unknown/malformed actions).
  - `#[derive(Debug, Clone, PartialEq)] pub struct TriggerZone { pub id: String, pub min: Vec2, pub max: Vec2, pub event: TriggerEvent, pub actions: Vec<SceneAction>, pub once: bool }`
  - `#[derive(Resource, Clone, Debug)] pub struct WorldMap { pub tile_size: f32, pub tilemap: TileMap, pub rooms: Vec<RoomBounds>, pub layers: Vec<TileLayer>, pub tilesets: Vec<TilesetRef>, pub entities: Vec<EntitySpawn>, pub triggers: Vec<TriggerZone>, pub source_dir: PathBuf, pub dependencies: Vec<PathBuf> }`
  - `pub fn spawn_tilemap_visuals(commands: &mut Commands, world_map: &WorldMap, png_cache: &mut PngAssetCache, images: &mut Assets<Image>)`: resolves each tileset image via `world_map.source_dir.join(&ts.rel_path)` (which handles both relative and absolute paths), spawns one `Sprite` + `Transform` + `MapTileVisual` per `VisualTile` applying `alpha = (layer.opacity * tile.alpha).clamp(0.0, 1.0)` and `z = layer.z_order + (i as f32) * Z_TILE_STRIDE`.
- **`assets.rs`:**
  - `pub fn normalize_asset_path(path: &Path) -> PathBuf`: walks up to the longest existing ancestor directory, canonicalizes it, and re-appends remaining components (ensuring `/var/...` and `/private/var/...` match on macOS before and after file creation).
  - `pub fn decode_png_bytes(bytes: &[u8]) -> Result<Image, String>`: uses `Image::from_buffer(bytes, ImageType::Format(ImageFormat::Png), CompressedImageFormats::NONE, true, ImageSampler::nearest(), RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD)`.
  - `#[derive(Debug, Clone)] pub struct CachedImage { pub handle: Handle<Image>, pub size: UVec2, pub is_fallback: bool }`
  - `#[derive(Resource, Default, Debug)] pub struct PngAssetCache { ... }` with `load_png(&mut self, path: &Path, images: &mut Assets<Image>) -> CachedImage` (missing/corrupt PNGs log `warn!` and allocate a dedicated per-path 2×2 magenta `[255, 0, 255, 255]` `Handle<Image>` with `is_fallback: true`), `reload_png(&mut self, path: &Path, images: &mut Assets<Image>) -> Result<UVec2, String>` (decodes file, mutates existing handle in place via `images.get_mut(&handle)`, updates `size` and sets `is_fallback = false`, keeps live texture on decode error), and `get(&self, path: &Path) -> Option<&CachedImage>`.
  - `#[derive(Debug, Clone)] pub struct SpriteSheet { pub image: Handle<Image>, pub tile_size: UVec2, pub columns: u32, pub rows: u32 }` with `frame_rect(&self, col: u32, row: u32) -> Rect` and `frame_rect_index(&self, idx: u32) -> Rect`.
- **`lib.rs`:**
  - Exports `pub mod assets; pub mod camera; pub mod curve; pub mod json; pub mod tilemap;` and `pub struct PlatformerCorePlugin;` plus `#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)] pub enum CoreSystemSet { HotReload, Input, Interact, Cutscene, Physics, Camera }`.
  - Base `PlatformerCorePlugin::build`: calls `app.init_resource::<Time>()`, `app.init_resource::<TileMapDirty>()`, `app.init_resource::<CameraShake>()`, `app.init_resource::<PngAssetCache>()`.

**Steps:**
- [ ] Create stub `tilemap.rs`, `assets.rs`, update `lib.rs`, and write failing unit tests in `tilemap.rs` (Y-up cell coordinate roundtrips, `parse_trigger_event`, all `parse_scene_action` variants + unknown returning `None`), `assets.rs` (valid minimal PNG decode with `ImageSampler::nearest()`, `SpriteSheet::frame_rect`, in-place `reload_png` preserving `Handle<Image>`, and macOS `std::env::temp_dir()` initially-missing PNG recovering in place after creation), and `tests/integration.rs` (`App::new().add_plugins(PlatformerCorePlugin)` running `app.update()` cleanly with no map and no render/audio plugins).
- [ ] Run `cargo test --locked -p platformer-core` and confirm the new tests fail (red).
- [ ] Implement `tilemap.rs`, `assets.rs`, and base `PlatformerCorePlugin` in `lib.rs`.
- [ ] Run `make check`. Expect exit code `0`, all `tilemap`, `assets`, and `integration` tests passing with zero warnings.

---

#### `T1.3` (`heavy`) — Implement LDtk v1.5.3 map loader (`ldtk.rs`)
**Files:**
- Create: `crates/platformer-core/src/ldtk.rs`
- Modify: `crates/platformer-core/src/lib.rs`
- Test: inline-fixture unit tests inside `crates/platformer-core/src/ldtk.rs`

**Contracts:**
- **Public API:**
  - `#[derive(Debug, Clone)] pub struct LdtkMapping { pub by_value: HashMap<i64, TileKind>, pub by_identifier: HashMap<String, TileKind> }`
  - `Default for LdtkMapping`: `by_value` is **EMPTY**; `by_identifier` maps lowercase `"solid" -> Solid`, `"oneway"`/`"one_way" -> OneWay`, `"ladder" -> Ladder`, `"hazard"`/`"spikes" -> Hazard`, `"destructible"`/`"breakable" -> Destructible { hp: 3, max_hp: 3 }`.
  - `pub fn load_ldtk(path: &Path, mapping: &LdtkMapping) -> Result<WorldMap, MapLoadError>` and `pub fn parse_ldtk_str(json: &str, source_dir: &Path, mapping: &LdtkMapping) -> Result<WorldMap, MapLoadError>` (cleanly testable with inline fixtures).
- **Schema & layout validation:**
  - Rejects `jsonVersion` not starting with `"1."` (`UnsupportedFeature("ldtk_schema_version")`), `externalLevels == true` (`UnsupportedFeature("external_levels")`), non-empty `worlds[]` (`UnsupportedFeature("multi_worlds")`), and empty `levels[]` (`InvalidDimensions`).
  - Determines world `tile_size` from `defaultGridSize` (fallback: first `IntGrid.__gridSize`); rejects `<= 0` or any level `pxWid`/`pxHei` not divisible by `tile_size` (`InvalidDimensions`).
  - Layouts: `"Free"` / `"GridVania"` use `(worldX, worldY)`; `"LinearHorizontal"` stacks levels along X (`worldY = 0`); `"LinearVertical"` stacks along Y (`worldX = 0`). Normalizes all level coordinates by `(min_world_x, min_world_y)` to `(0, 0)` bottom-left Y-up; checks `width.checked_mul(height) <= MAX_MAP_CELLS`.
  - Emits one `RoomBounds { id: level.identifier, min, max }` per level.
- **Tilesets, layers, and collision:**
  - Reads `defs.tilesets[]`; skips internal icon tilesets where `relPath` is `null` or empty.
  - Merges visual layers across all `levels[]` in reversed `defs.layers[]` order (back-to-front); enforces `<= MAX_VISUAL_LAYERS` (`32`) and `<= MAX_TILES_PER_LAYER` (`65_536`) (`InvalidDimensions`).
  - Skips visual layers with `visible == false` from `WorldMap.layers`, while hidden `IntGrid` layers still populate `TileMap` collision. Preserves `__opacity` on `TileLayer.opacity` and per-tile `a` on `VisualTile.alpha`.
  - For each `IntGrid` layer: validates `__gridSize == world.tile_size` (`UnsupportedFeature("mismatched_collision_grid")`), `__pxTotalOffsetX == 0 && __pxTotalOffsetY == 0` (`UnsupportedFeature("offset_collision_layer")`), and `intGridCsv.len() == __cWid * __cHei`. Merges multiple `IntGrid` layers back-to-front with non-zero-wins (`0` never overwrites non-`Empty`). Priority for non-zero value `v`: (1) `mapping.by_value.get(&v)`, (2) case-insensitive `intGridValues[].identifier` in `mapping.by_identifier`, (3) built-in numeric fallback (`1=Solid, 2=OneWay, 3=Ladder, 4=Hazard, 5=Destructible { hp: 3, max_hp: 3 }`), (4) `Empty` + `warn!`. If `visible == true` and `autoLayerTiles` is non-empty with valid `__tilesetDefUid`, emits visual tiles with `collision_synced = true`.
  - For `Tiles`/`AutoLayer` visual layers: applies `__pxTotalOffsetX`/`Y` to `px`, decodes `f` flip bits (`f & 1 != 0` -> `flip_x`, `f & 2 != 0` -> `flip_y`), sets `collision_synced = true` if name is `"Foreground"`/`"Destructible"` (case-insensitive) OR linked via `autoSourceLayerDefUid` with matching grid and zero offset.
- **Entities, fields, triggers & IDs:**
  - Applies `__pxTotalOffsetX`/`Y` and `__pivot` to compute bottom-center `pos`: `bc_x = level_x + ox + px[0] + (0.5 - pivot[0]) * w - min_x`, `bc_y = world_h - (level_y + oy + px[1] + (1.0 - pivot[1]) * h - min_y)`.
  - Decodes `fieldInstances[]` by `__type`: omits `null` values; `"Int"` -> `Int`, `"Float"` -> `Float` (coercing whole JSON ints like `60` to `60.0`), `"Bool"` -> `Bool`, `"String"`/`"LocalEnum.*"` -> `String`, `"Point"` -> `Point` (grid cell center `(level_x + ox + (cx + 0.5) * grid - min_x, world_h - (level_y + oy + (cy + 0.5) * grid - min_y))`), `"Array<T>"` -> `Array(...)`; unsupported `__type` (`EntityRef`, `Tile`, `Color`) logs `warn!` and skips.
  - Stable ID: explicit non-empty `"id"` string field if present, else `entity.iid`.
  - Routes `"Trigger"` / `"TriggerVolume"` entities exclusively to `WorldMap.triggers` (never `WorldMap.entities`); all other entities go to `WorldMap.entities`. Validates uniqueness of ALL final normalized IDs across both `entities` and `triggers` (`MapLoadError::DuplicateEntityId`).

**Steps:**
- [ ] Export `pub mod ldtk;` in `lib.rs`, create stub `crates/platformer-core/src/ldtk.rs`, and write failing inline-fixture unit tests covering: negative `worldX`/`worldY` normalization, `LinearHorizontal` layout, cross-room layer merge, `visible == false` skipping visuals while keeping `IntGrid`, `__opacity` & per-tile `a`, dual `IntGrid`+`autoLayerTiles`, multi-`IntGrid` non-zero-wins, semantic-over-numeric priority (`1` with identifier `"Ladder"` -> `Ladder`), offset Entity & `Point` field conversion, `__type == "Float"` coercing `60` -> `Float(60.0)` and `null` field omission, `relPath: null` icon tileset skip, `RoomBounds.id == level.identifier`, trigger-only routing, duplicate final ID rejection, offset collision rejection, `externalLevels` / `MultiWorlds` rejection, and `MAX_MAP_CELLS` / `> 32` layers guard.
- [ ] Run `cargo test --locked -p platformer-core ldtk` and confirm tests fail (red).
- [ ] Implement `ldtk.rs`.
- [ ] Run `make check`. Expect exit code `0` and all `ldtk` tests green.

---

#### `T1.4` (`heavy`) — Implement Tiled JSON map loader (`tiled.rs`)
**Files:**
- Create: `crates/platformer-core/src/tiled.rs`
- Modify: `crates/platformer-core/src/lib.rs`
- Test: inline & temp-dir fixture unit tests inside `crates/platformer-core/src/tiled.rs`

**Contracts:**
- **Public API:**
  - `#[derive(Debug, Clone)] pub struct TiledMapping { pub by_local_id: HashMap<u32, TileKind>, pub by_class: HashMap<String, TileKind> }`
  - `Default for TiledMapping`: `by_local_id` is **EMPTY**; `by_class` maps lowercase `"solid"`, `"oneway"`/`"one_way"`, `"ladder"`, `"hazard"`/`"spikes"`, `"destructible"`/`"breakable"`.
  - `pub fn load_tiled(path: &Path, mapping: &TiledMapping) -> Result<WorldMap, MapLoadError>` and `pub fn parse_tiled_str(json: &str, source_dir: &Path, mapping: &TiledMapping) -> Result<WorldMap, MapLoadError>`.
- **Validation & tilesets:**
  - Validates `orientation == "orthogonal"`, `infinite != true`, `tilewidth == tileheight > 0`, `width * height <= MAX_MAP_CELLS`, and integer-array `data[]` (`UnsupportedFeature("compressed_tile_data")` on base64/string `data`).
  - Supports embedded tilesets and external `.tsj`/`.json` tilesets (recorded in `WorldMap.dependencies`; `.tsx` -> `UnsupportedFeature("tsx_xml_tileset")`; `columns == 0` or missing `image` -> `UnsupportedFeature("image_collection_tileset")`). Resolves `.tsj` image paths relative to the `.tsj` parent dir (stored so `world_map.source_dir.join(&ts.rel_path)` resolves directly to the PNG). Computes `src_px` using `margin` and `spacing`: `x = margin + col * (tile_w + spacing)`, `y = margin + row * (tile_h + spacing)`.
- **Recursive `group` & tile layers:**
  - Traverses nested `type == "group"` layers accumulating `(offsetx, offsety)`, `effective_visible = parent_visible && layer.visible`, and `effective_opacity = parent_opacity * layer.opacity` onto child `tilelayer`s and `objectgroup`s. `type == "imagelayer"` logs `warn!` and skips.
  - Tile layers: validates `data.len() == width * height`, parses entries as `u32`, rejects diagonal flip `0x2000_0000` (`UnsupportedFeature("diagonal_tile_flip")`), extracts `flip_x = (raw & 0x8000_0000) != 0`, `flip_y = (raw & 0x4000_0000) != 0`, masks GID with `0x0FFF_FFFF`, resolves tileset via max `firstgid <= gid` checking `local_id < tile_count`.
  - Collision layers (`name.eq_ignore_ascii_case("collision")` OR bool property `collision == true`): reject non-zero accumulated `(ox, oy)` (`UnsupportedFeature("offset_collision_layer")`), process even when `effective_visible == false`, merge non-zero-wins in priority order: (1) `mapping.by_local_id.get(&local_id)`, (2) tileset `tiles[].id == local_id` `class`/`type` in `mapping.by_class`, (3) built-in 0-based fallback (`0=Solid, 1=OneWay, 2=Ladder, 3=Hazard, 4=Destructible { hp: 3, max_hp: 3 }`), (4) `Empty` + `warn!`.
  - Visible visual layers (`<= MAX_VISUAL_LAYERS`, `<= MAX_TILES_PER_LAYER`): emit `TileLayer` with `opacity = effective_opacity`, `collision_synced = true` when name is `"Foreground"`/`"Destructible"` (case-insensitive) or bool property `collision_synced == true`.
- **Object groups, geometry, normalization & routing:**
  - Applies accumulated `(ox, oy)` to every object (`ex = x + ox`, `ey = y + oy`):
    - Rectangle: `bc = (ex + w * 0.5, world_h - (ey + h))`.
    - Tile object (`gid` present, masked `0x0FFF_FFFF`, checking tileset `objectalignment`): `"unspecified"`/`"bottomleft"` -> `bc = (ex + w * 0.5, world_h - ey)`; `"center"` -> `bc = (ex, world_h - (ey + h * 0.5))`; any other alignment -> `UnsupportedFeature("unsupported_object_alignment")`.
    - Point object (`point == true`): `size = Vec2::ZERO`, `bc = (ex, world_h - ey)`.
    - Polyline object (`polyline` array present): stores vertices `(ex + pt.x, world_h - (ey + pt.y))` in `fields["waypoints"] = FieldValue::Array(Point)`.
  - Typed properties: honors Tiled `type` (`"float"` coerces whole numbers to `FieldValue::Float`, `"int"` -> `Int`, `"bool"` -> `Bool`, `"string"` -> `String`). Normalizes string `"waypoints"` (`"x1,y1;x2,y2"` map-space editor px -> Y-up `Array(Point)`), `"dest"` (`"x,y"` map-space editor px -> Y-up `Point`), and `"targets"` (`"a;b"` -> `Array(String)`, skipping empty segments) so LDtk and Tiled emit identical `EntitySpawn.fields`.
  - Stable ID: explicit non-empty `"id"` string property -> else non-empty `obj.name` for `"Room"` objects -> else `format!("obj_{}", obj.id)`.
  - Routing: `"Room"` -> `WorldMap.rooms` ONLY (fallback single `RoomBounds { id: "default", min: ZERO, max: world_size }` when no `"Room"` object exists); `"Trigger"`/`"TriggerVolume"` -> `WorldMap.triggers` ONLY; all others -> `WorldMap.entities`. Validates uniqueness of ALL final normalized IDs across entities and triggers (`MapLoadError::DuplicateEntityId`).

**Steps:**
- [ ] Export `pub mod tiled;` in `lib.rs`, create stub `crates/platformer-core/src/tiled.rs`, and write failing unit tests covering: `0x0FFF_FFFF` mask clearing `0x1000_0000`, diagonal flip / `.tsx` / image-collection / base64 / offset collision / unsupported alignment rejections, recursive `group` offset + hidden-group suppression + inherited `opacity`, multi-tileset layers, `margin`/`spacing` UV math, external `.tsj` relative image resolution + `dependencies`, 0-based `tiles[].id` semantic priority over numeric fallback, `gid` tile object alignment (`bottomleft` and `center`), polyline + `"waypoints"`/`"dest"`/`"targets"` normalization, final normalized ID collision (`id = "obj_9"` vs object #9), trigger-only routing, fallback `"default"` `RoomBounds`, and `MAX_MAP_CELLS` / `> 32` layers guard.
- [ ] Run `cargo test --locked -p platformer-core tiled` and confirm tests fail (red).
- [ ] Implement `tiled.rs`.
- [ ] Run `make check`. Expect exit code `0` and all `tiled` tests green.

---

#### `T1.G` (`gate`) — P1 gate: workspace checks, `Cargo.lock` audit, and Broforce parity verification
**Files:**
- Read-only verification gate

**Contracts:**
- Zero external registry changes in `Cargo.lock`; `make check`, `make build`, `make verify-level` all pass; `broforce-rs` start and `BF_CUTSCENE=0` frames show zero regression from baseline.

**Steps:**
- [ ] Run `git diff master -- Cargo.lock` and verify ONLY the local `platformer-core` package entry and `broforce-rs -> platformer-core` edge were added (zero `source = "registry+..."` additions).
- [ ] Run `make check && make build && make verify-level`. Expect exit code `0`.
- [ ] Capture post-P1 start frame:
  ```bash
  rm -f /tmp/bf_p1_start.png && BF_SCREENSHOT=/tmp/bf_p1_start.png BF_SHOT_DELAY=1.5 ./target/release/broforce-rs >/tmp/bf_p1_start.log 2>&1 & PID=$!; for _ in $(seq 1 60); do [ -s /tmp/bf_p1_start.png ] && break; sleep 0.25; done; kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; ls -lh /tmp/bf_p1_start.png
  ```
  Expect non-empty `/tmp/bf_p1_start.png`, zero panics in `/tmp/bf_p1_start.log`, and visual parity with `/tmp/bf_baseline_start.png`.
- [ ] Capture post-P1 `BF_CUTSCENE=0` frame:
  ```bash
  rm -f /tmp/bf_p1_cutscene0.png && BF_CUTSCENE=0 BF_SCREENSHOT=/tmp/bf_p1_cutscene0.png BF_SHOT_DELAY=1.5 ./target/release/broforce-rs >/tmp/bf_p1_cut.log 2>&1 & PID=$!; for _ in $(seq 1 60); do [ -s /tmp/bf_p1_cutscene0.png ] && break; sleep 0.25; done; kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; ls -lh /tmp/bf_p1_cutscene0.png
  ```
  Expect non-empty `/tmp/bf_p1_cutscene0.png`, zero panics in `/tmp/bf_p1_cut.log`, and visual parity with `/tmp/bf_baseline_cutscene0.png`.

---

### P2 — Deterministic Fixed-Step Tile Physics & Flashback Ledge-Grab State Machine

#### `T2.1` (`heavy`) — Implement fixed-step swept-AABB tile physics, platforms, ladders, crouch/roll, and destructible sync
**Files:**
- Create: `crates/platformer-core/src/physics.rs`
- Modify: `crates/platformer-core/src/lib.rs`
- Test: unit tests inside `crates/platformer-core/src/physics.rs`

**Contracts:**
- **Resources & Components (`physics.rs`):**
  - `#[derive(Resource, Debug, Clone)] pub struct PhysicsClock { pub fixed_dt: f32, pub accumulator: f32, pub max_substeps: u32 }` (`Default`: `1.0 / 60.0`, `0.0`, `6`).
  - `#[derive(Debug, Clone, PartialEq)] pub struct MovingPlatform { pub id: String, pub min_x: f32, pub max_x: f32, pub prev_top_y: f32, pub cur_top_y: f32, pub delta: Vec2 }`
  - `#[derive(Resource, Default, Debug, Clone)] pub struct MovingPlatforms { pub platforms: Vec<MovingPlatform> }`
  - `#[derive(Resource, Debug, Clone)] pub struct PhysicsConfig` (Resource ONLY — NOT a `Component`!) with exact spec defaults: `gravity: 780.0`, `max_fall_speed: 340.0`, `run_speed: 115.0`, `crouch_speed: 55.0`, `ground_accel: 900.0`, `ground_decel: 1100.0`, `air_accel: 520.0`, `jump_velocity: 215.0`, `jump_cut_multiplier: 0.48`, `coyote_time: 0.10`, `jump_buffer_time: 0.10`, `drop_through_time: 0.18`, `ladder_speed: 85.0`, `ladder_top_hop: 90.0`, `roll_speed: 155.0`, `roll_duration: 0.32`, `ledge_grab_enabled: true`, `hand_offset_y: 22.0`, `ledge_probe_x: 3.0`, `ledge_reach_below: 6.0`, `ledge_reach_above: 4.0`, `ledge_hang_offset: Vec2::new(6.0, 22.0)`, `ledge_target_inset_x: 7.0`, `ledge_climb_duration: 0.34`, `ledge_kick_velocity: Vec2::new(120.0, 210.0)`.
  - `#[derive(Component, Debug, Clone)] pub struct PhysicsConfigOverride(pub PhysicsConfig);`
  - `#[derive(Debug, Clone, Copy, PartialEq, Default)] pub enum LedgeState { #[default] None, Hanging { wall_col: i32, wall_row: i32, facing: f32, corner: Vec2, hang_pos: Vec2, target: Vec2 }, Climbing { wall_col: i32, wall_row: i32, start: Vec2, target: Vec2, last_safe_pos: Vec2, elapsed: f32, duration: f32, end_crouched: bool } }`
  - `#[derive(Component, Debug, Clone)] pub struct PlatformerBody`: `pos: Vec2` (bottom-center feet), `visual_offset: Vec2`, `vel: Vec2`, `facing: f32`, `standing_half: Vec2` `(5.5, 13.0)`, `crouch_half: Vec2` `(5.5, 7.0)`, `grounded: bool`, `on_moving_platform: Option<String>`, `on_ladder: bool`, `crouching: bool`, `rolling: bool`, `roll_timer: f32`, `coyote_timer: f32`, `jump_buffer_timer: f32`, `jump_cut_applied: bool`, `drop_through_timer: f32`, `ledge_cooldown: f32`, `ledge: LedgeState`, `pending_jump: bool`, `pending_up: bool`, `pending_roll: bool`. Helper `pub fn active_half(&self) -> Vec2` and `pub fn aabb(&self) -> Rect` (`min = (pos.x - h.x, pos.y)`, `max = (pos.x + h.x, pos.y + 2.0 * h.y)`).
  - `#[derive(Component, Default, Debug, Clone)] pub struct MoveInput`: `move_x: f32`, `move_y: f32`, `up_just_pressed: bool`, `jump_held: bool`, `jump_just_pressed: bool`, `roll_just_pressed: bool`, `interact_just_pressed: bool`.
  - `#[derive(Component, Default, Debug, Clone, Copy, PartialEq, Eq)] pub struct MoveResult`: `hit_x: bool`, `hit_y: bool`, `landed: bool`, `jumped: bool`, `grabbed_ledge: bool`, `climbed_ledge: bool`, `touched_hazard: bool` with `pub fn combine(&mut self, other: MoveResult)`.
- **Simulation & helpers:**
  - `pub fn step_body(body: &mut PlatformerBody, input: &MoveInput, cfg: &PhysicsConfig, tilemap: &TileMap, moving: &MovingPlatforms, dt: f32, consume_edges: bool) -> MoveResult`:
    - Swept X-then-Y collision subdividing displacement into chunks `<= tile_size * 0.4` with `SKIN = 0.05` px.
    - Coyote time, jump buffer, variable jump cut (`jump_cut_multiplier` applied once while `vel.y > 0 && !jump_held`).
    - Unified static `OneWay`/ladder-top & `MovingPlatforms` (both active and `delta == ZERO` inactive decks) landing (`prev_feet_y >= prev_top_y - 4.0 && next_feet_y <= cur_top_y`), rider carry by `platform.delta` (when `on_moving_platform` matches), and unified `move_y < -0.5 && pending_jump` drop-through setting `drop_through_timer = cfg.drop_through_time`.
    - Explicit ladder enter (chest overlap + `move_y > 0.5`, OR standing atop ladder `(col, r)` where `(col, r+1)` is non-ladder + `move_y < -0.5`), climb (`120 px/s` centering toward `(col + 0.5) * ts`, `vel.y = move_y * cfg.ladder_speed`, solid wall/floor resolve), and exit (`pending_jump` -> jump, ground + `Down` -> grounded, top past ladder + `move_y > 0.5` -> snap to ladder top + `ladder_top_hop`).
    - Explicit ceiling-checked crouch (`active_half = crouch_half`, capped at `crouch_speed`, stays crouched when standing headroom blocked) and roll (`pending_roll` on ground & `!on_ladder` & `!rolling`, allowed while already crouched under 1-tile ceiling, jump-cancels when standing headroom clear, reverts to standing or stays crouched when `roll_timer <= 0`).
    - `TileKind::Hazard` pass-through sets `result.touched_hazard = true`.
  - `pub fn step_fixed_simulation(...)`: unconditionally resets `*result = MoveResult::default()` every frame (even on 0-substep frames), latches `body.pending_{jump,up,roll} |= input.{jump,up,roll}_just_pressed` and clears those three fields on `MoveInput` immediately, advances `clock.accumulator += time.delta_secs().min(0.1)`, runs `substeps = (accumulator / fixed_dt).floor().min(max_substeps)` substeps (consuming & clearing `pending_*` on substep 0), OR-combines `MoveResult` across substeps, and syncs `Transform.translation` X/Y to `body.pos + body.visual_offset` (preserving Z).
  - `pub fn damage_tile(tilemap: &mut TileMap, dirty: &mut TileMapDirty, col: usize, row: usize, damage: i32) -> bool`: decrements `TileKind::Destructible { hp, .. }`, sets `Empty` and pushes `UVec2::new(col as u32, row as u32)` to `dirty.destroyed_cells` when `hp <= 0` (returns `true` iff destroyed).
  - `pub fn sync_tilemap_visuals(mut commands: Commands, mut dirty: ResMut<TileMapDirty>, visuals: Query<(Entity, &MapTileVisual)>)`: despawns matching `MapTileVisual { collision_synced: true }` entities for every cell in `dirty.destroyed_cells.drain(..)`, preserving background tiles (`collision_synced: false`).
  - `lib.rs`: export `pub mod physics;`, register `PhysicsConfig`, `PhysicsClock`, `MovingPlatforms`, and configure `CoreSystemSet::Input.before(CoreSystemSet::Physics)` with `(step_fixed_simulation, sync_tilemap_visuals).chain().in_set(CoreSystemSet::Physics)`.

**Steps:**
- [ ] Export `pub mod physics;` in `lib.rs`, create stub `crates/platformer-core/src/physics.rs`, and write failing unit tests covering: thin-floor anti-tunneling (`-900 px/s`, `max_fall_speed: 1200`), bit-identical tick determinism, 144 Hz 0-substep edge latching + single-frame `MoveResult` pulse (not duplicated on the following 0-substep frame), 30 Hz multi-substep `MoveResult` OR-accumulation, `PhysicsConfigOverride`, static `OneWay` & active/inactive `MovingPlatforms` landing + carry + unified `Down+Jump` drop-through, ladder enter/climb/top-exit/descend-from-top/jump-dismount, crouch walk + repeated roll + blocked stand-up under 1-tile ceiling, `Hazard` detection, and `damage_tile` + `sync_tilemap_visuals` (background tiles preserved).
- [ ] Run `cargo test --locked -p platformer-core physics` and confirm tests fail (red).
- [ ] Implement `physics.rs` (with `LedgeState` hook ready for `T2.2`) and wire P2 resources & systems into `PlatformerCorePlugin` in `lib.rs`.
- [ ] Run `make check`. Expect exit code `0` and all P2.1 physics tests passing.

---

#### `T2.2` (`heavy`) — Implement overhang-safe Flashback ledge-grab & climb-up state machine
**Files:**
- Modify: `crates/platformer-core/src/physics.rs`
- Test: ledge-grab unit tests inside `crates/platformer-core/src/physics.rs`

**Contracts:**
- **Detection (`LedgeState::None`, `cfg.ledge_grab_enabled`, `!grounded`, `!on_ladder`, `vel.y <= 40.0`, `move_y >= 0.0`, `ledge_cooldown <= 0.0`):**
  - `wall_col = world_to_cell_x(pos.x + facing * (standing_half.x + cfg.ledge_probe_x))`, `hand_y = pos.y + cfg.hand_offset_y`.
  - Candidate solid/destructible `(wall_col, r)` requires: `ledge_top = (r + 1) * ts` inside `[hand_y - cfg.ledge_reach_below, hand_y + cfg.ledge_reach_above]`, BOTH `(wall_col, r + 1)` AND `(wall_col - facing_sign, r + 1)` non-solid, AND full `standing_half` AABB at `hang_pos` clear of all solid/destructible tiles. Pick highest matching `r`.
  - `corner = (if facing > 0.0 { wall_col * ts } else { (wall_col + 1) * ts }, ledge_top)`, `hang_pos = (corner.x - facing * cfg.ledge_hang_offset.x, corner.y - cfg.ledge_hang_offset.y)`, `target = (corner.x + facing * cfg.ledge_target_inset_x, corner.y)`.
  - Entering `Hanging` snaps `pos = hang_pos`, `vel = Vec2::ZERO`, `crouching = false`, `rolling = false`, sets `result.grabbed_ledge = true`.
- **Hanging (`active_half = standing_half`) strict priority:**
  1. Support `(wall_col, wall_row)` no longer solid -> `LedgeState::None`.
  2. `move_y < -0.5` -> `LedgeState::None`, `ledge_cooldown = 0.22`.
  3. `move_x * facing < -0.5 && pending_jump` -> kick-off jump (`facing = -facing`, `vel = Vec2::new(facing * cfg.ledge_kick_velocity.x, cfg.ledge_kick_velocity.y)`, `ledge_cooldown = 0.22`, `result.jumped = true`).
  4. `pending_up || pending_jump` -> validates continuous swept `crouch_half` clearance: Segment 1 union AABB `[hang_pos.x ± crouch_half.x] × [hang_pos.y, target.y + 2 * crouch_half.y]` AND Segment 2 union AABB `[min(hang_pos.x, target.x) - crouch_half.x, max(hang_pos.x, target.x) + crouch_half.x] × [target.y, target.y + 2 * crouch_half.y]` contain zero solid/destructible cells; sets `end_crouched = !is_aabb_clear(target, standing_half)` (failing climb start if even `crouch_half` at `target` is blocked); transitions to `LedgeState::Climbing { last_safe_pos: hang_pos, duration: cfg.ledge_climb_duration, .. }`.
- **Climbing (`active_half = crouch_half`):**
  - Advances `elapsed += dt`; `frac = (elapsed / duration).clamp(0.0, 1.0)`.
  - `0.0..=0.6`: interpolates Y from `start.y` to `target.y` at `x = start.x`. `0.6..=1.0`: interpolates X from `start.x` to `target.x` at `y = target.y`.
  - Before accepting each substep's `next_pos`: verifies support `(wall_col, wall_row)` is still solid AND `is_aabb_clear(next_pos, crouch_half)` holds; if violated, restores `pos = last_safe_pos`, `vel = Vec2::ZERO`, `ledge = LedgeState::None`. Otherwise updates `last_safe_pos = pos; pos = next_pos`.
  - At `frac >= 1.0`: re-checks `is_aabb_clear(target, standing_half)` vs `is_aabb_clear(target, crouch_half)` live (so a mid-climb ceiling sets `crouching = true`, or if even `crouch_half` is blocked, restores `pos = last_safe_pos` and drops to `LedgeState::None`). On success: `pos = target`, `grounded = true`, `crouching = live_end_crouched`, `ledge = LedgeState::None`, `result.climbed_ledge = true`.

**Steps:**
- [ ] Write failing unit tests in `crates/platformer-core/src/physics.rs` covering: 3-tile (`48 px`) ledge grab at jump apex -> hang -> climb-up onto terrace (`climbed_ledge == true`), `hang_pos` floor clearance rejection on a 1-tile step, continuous swept climb rejection under an overhang, mid-climb ceiling insertion forcing `crouching = true` (1-tile gap) and safe `last_safe_pos` abort (0-tile gap), `Away + Jump` kick-off priority over climb, `Down` drop setting `ledge_cooldown`, and support tile destruction mid-hang and mid-climb.
- [ ] Run `cargo test --locked -p platformer-core ledge` and confirm the new tests fail (red).
- [ ] Implement the ledge-grab & climb-up state machine in `physics.rs`.
- [ ] Run `make check`. Expect exit code `0` and all ledge-grab and physics tests green.

---

#### `T2.G` (`gate`) — P2 gate: workspace checks and physics verification
**Files:**
- Read-only verification gate

**Contracts:**
- Entire workspace builds cleanly with `-D warnings` and every P1 + P2 + `broforce-rs` test passes.

**Steps:**
- [ ] Run `make check`. Expect exit code `0`, zero clippy warnings, all `platformer-core` P1+P2 tests and all 307 `broforce-rs` tests passing.

---

### P3 — Dual-Mode Camera, Interactions & Data-Driven Cutscene Director

#### `T3.1` (`heavy`) — Implement dual-mode `CameraRig` (`SmoothFollow` and `RoomSnap`)
**Files:**
- Modify: `crates/platformer-core/src/camera.rs`
- Test: unit tests inside `crates/platformer-core/src/camera.rs`

**Contracts:**
- **Keep `CameraShake` untouched** (exact fields and `add`/`step` parity with `broforce-rs`).
- **New public types in `camera.rs`:**
  - `#[derive(Component, Default, Debug, Clone, Copy)] pub struct CameraTarget;` (optional marker; `update_platformer_camera` follows the first entity with `(&PlatformerBody, &CameraTarget)`, falling back to the first `&PlatformerBody` if no `CameraTarget` is attached).
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub enum CameraMode { SmoothFollow { deadzone: Vec2, lookahead: Vec2, smoothing: f32 }, RoomSnap { transition_secs: f32 } }` implementing `From<CameraModePreset>` (`SmoothFollow` default deadzone `(16.0, 12.0)`, lookahead `(24.0, 0.0)`, smoothing `8.0`).
  - `#[derive(Debug, Clone, PartialEq)] pub struct RoomTransition { pub from: Vec2, pub to: Vec2, pub elapsed: f32, pub duration: f32 }`
  - `#[derive(Resource, Debug, Clone)] pub struct CameraRig { pub mode: CameraMode, pub current_room: Option<String>, pub transition: Option<RoomTransition>, pub fallback_viewport: Vec2, pub clamp_shake_to_room: bool, pub settled_pos: Vec2 }` (`Default`: `RoomSnap { transition_secs: 0.35 }`, `fallback_viewport: Vec2::new(320.0, 192.0)`, `clamp_shake_to_room: false`).
  - `pub fn resolve_viewport_size(camera: &Camera, projection: Option<&Projection>, fallback: Vec2) -> Vec2`:
    1. `Projection::Orthographic(ortho)` with `ScalingMode::Fixed { width, height }` -> `Vec2::new(width, height) * ortho.scale`.
    2. `Projection::Orthographic(ortho)` when `camera.logical_viewport_size().is_some() && ortho.area.size().min_element() > 2.5` -> `ortho.area.size()`.
    3. Otherwise `fallback`.
  - `pub fn find_room_for_point<'a>(rooms: &'a [RoomBounds], pos: Vec2, world_size: Vec2) -> Option<&'a RoomBounds>`: half-open `[min.x, max.x) × [min.y, max.y)` with inclusive `<=` when `room.max.x >= world_size.x - 1e-3` (and similarly for Y).
  - `pub fn update_platformer_camera(time: Res<Time>, world_map: Option<Res<WorldMap>>, mut rig: ResMut<CameraRig>, mut shake: ResMut<CameraShake>, targets: Query<(&PlatformerBody, Option<&CameraTarget>)>, mut cameras: Query<(&Camera, Option<&Projection>, &mut Transform), With<Camera2d>>)`:
    - `SmoothFollow`: applies deadzone + facing lookahead, exponential damping `1.0 - (-smoothing * dt).exp()`, clamped per axis to world bounds (or centered if `world_size < vp`).
    - `RoomSnap`: looks up target room via `find_room_for_point`; if outside all rooms, holds `rig.current_room`; on room change starts/retargets `RoomTransition` smoothly from current `rig.settled_pos` (smoothstep easing); computes per-axis target inside active room (`room_extent >= vp_extent` -> follow clamped to `[room.min + vp/2, room.max - vp/2]`; `room_extent < vp_extent` -> center `(room.min + room.max) * 0.5`).
    - Steps `CameraShake::step(dt)` and adds offset to `settled_pos`; when `rig.clamp_shake_to_room` and settled in a room with `room_extent >= vp_extent`, clamps final camera position inside `[room.min + vp/2, room.max - vp/2]`. Preserves camera `Transform.translation.z`.

**Steps:**
- [ ] Add failing unit tests in `crates/platformer-core/src/camera.rs` covering: Bevy `0.20.1` `2×2` default `OrthographicProjection.area` falling back to `rig.fallback_viewport`, `ScalingMode::Fixed` scaling, `SmoothFollow` world clamping, `RoomSnap` half-open border assignment (shared `x = 320.0` goes strictly to Room 2; global max edge inclusive), undersized room (`< vp`) centering vs oversized room (`> vp`) clamped follow, out-of-bounds hold, mid-transition retargeting from `settled_pos`, and `clamp_shake_to_room`.
- [ ] Run `cargo test --locked -p platformer-core camera` and confirm new tests fail (red).
- [ ] Implement `CameraTarget`, `CameraMode`, `CameraRig`, `resolve_viewport_size`, `find_room_for_point`, and `update_platformer_camera` in `camera.rs`.
- [ ] Run `make check`. Expect exit code `0` and all `camera` tests green.

---

#### `T3.2` (`heavy`) — Implement data-driven Flashback cutscene director (`cutscene.rs`)
**Files:**
- Create: `crates/platformer-core/src/cutscene.rs`
- Modify: `crates/platformer-core/src/lib.rs`
- Test: unit tests inside `crates/platformer-core/src/cutscene.rs`

**Contracts:**
- **Messages & Resources:**
  - `#[derive(Message, Debug, Clone)] pub struct PlayCutsceneEvent { pub id: String }`
  - `#[derive(Message, Debug, Clone)] pub struct CutsceneFinishedEvent { pub id: String, pub skipped: bool }`
  - `#[derive(Resource, Default, Debug, Clone)] pub struct CutsceneInput { pub skip_just_pressed: bool }`
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub enum CutsceneLoadError { Io(String), Json(JsonError), InvalidField(String) }` implementing `Display` and `std::error::Error`.
  - `#[derive(Debug, Clone, PartialEq)] pub struct CutsceneDef` (with `id`, `duration > 0.0`, `skip_lock` default `0.45`, `letterbox_height` default `32.0`, `backdrop_color` default `[0.0, 0.0, 0.0, 0.92]`, `camera_zoom` default `[(0.0, 1.0)]`, `fade` default `[(0.0, 0.0)]`, `layers: Vec<CutsceneLayer>`, `dialogue: Vec<DialogueLine>`, `sfx: Vec<SfxCue>`).
  - `CutsceneLayer`: `Sprite { image: PathBuf, size: Vec2, z: f32, x: Vec<(f32, f32)>, y: Vec<(f32, f32)>, alpha: Vec<(f32, f32)> } | Vector { z: f32, x: Vec<(f32, f32)>, y: Vec<(f32, f32)>, frames: Vec<VectorFrame> }` (`frames` sorted by `t`, duplicate `t` last-wins).
  - `VectorFrame { pub t: f32, pub polygons: Vec<VectorPolygon> }`, `VectorPolygon { pub color: [f32; 4], pub points: Vec<Vec2> }`.
  - `DialogueLine { pub start: f32, pub end: f32, pub speaker: String, pub text: String, pub chars_per_sec: f32 }` (defaults `speaker = ""`, `chars_per_sec = 32.0`).
  - `SfxCue { pub t: f32, pub path: PathBuf }`.
  - `pub fn parse_cutscene_json(json: &str) -> Result<CutsceneDef, CutsceneLoadError>` and `pub fn load_cutscene_file(path: &Path) -> Result<(CutsceneDef, PathBuf), CutsceneLoadError>` (returns `(def, base_dir)` where `base_dir` is `path.parent()`).
  - `#[derive(Resource, Default, Debug, Clone)] pub struct CutsceneLibrary { ... }` with `load_file(&mut self, path: &Path) -> Result<String, CutsceneLoadError>`, `insert(&mut self, def: CutsceneDef, base_dir: PathBuf)`, `get(&self, id: &str) -> Option<(&CutsceneDef, &Path)>`.
  - `#[derive(Resource, Default, Debug)] pub struct CutsceneDirector { pub active: Option<ActiveCutscene>, pub ended_this_frame: bool }` with `pub fn is_active(&self) -> bool`.
- **Geometry & audio safety functions:**
  - `pub fn triangulate_polygon(points: &[Vec2]) -> Option<Vec<[usize; 3]>>`: rejects `< 3` vertices; computes signed area and reverses CW to CCW (remapping returned indices back to input `points` order); ear-clipping resets `failed_checks = 0` after every clipped ear and bails out with `warn!` returning `None` if `failed_checks >= remaining.len()` (no infinite loop on self-intersecting/collinear polygons).
  - `pub fn validate_pcm_wav(bytes: &[u8]) -> Result<(), String>`: enforces all 6 `hound 3.5.1` invariants before creating `AudioSource { bytes: Arc::from(bytes) }`:
    1. `RIFF` magic + `WAVE` format tag within bounds;
    2. `fmt ` chunk precedes `data` chunk, with chunk size `16`, `18`, or `40`;
    3. `audio_format == 1`, `channels` in `1..=2`, `sample_rate` in `8000..=96000`, `bits_per_sample` in `{8, 16}`;
    4. `block_align == channels * (bits_per_sample / 8)` AND `byte_rate == sample_rate * block_align as u32`;
    5. any `fact` chunk before `data` has exact size `4`;
    6. `data` chunk satisfies `data_offset + data_len <= bytes.len()`, `data_len > 0`, and `data_len % block_align as u32 == 0`.
- **Components & Screen-locked Z hierarchy (children of `Camera2d`, or headless without `Camera2d`):**
  - `#[derive(Component)] pub struct CutsceneOverlay;`
  - `#[derive(Component)] pub struct CutsceneSfxEntity;`
  - `CutsceneBackdrop` (`z = 500.0`)
  - `CutsceneStageRoot` (`z = 505.0`): `Transform.scale = Vec3::new(zoom, zoom, 1.0)` (**XY-only zoom**, Z scale fixed at `1.0`). All stage sprites and pre-triangulated vector polygons are sorted by `(layer.z, layer_idx, prim_idx)` and assigned strictly monotonic local Z `(seq as f32) * 0.01`, capped at `4_999` primitives (world Z strictly in `[505.0, 555.0)` with zero ties even when layers share `z = 0`).
  - `LetterboxTop` (`z = 570.0`), `LetterboxBottom` (`z = 571.0`), `BlackFade` (`z = 590.0`) — siblings outside `CutsceneStageRoot`.
  - `DialogueSpeaker` (`z = 580.0`) and `DialogueBody` (`z = 581.0`) — `Text2d` with `TextFont { font_size: FontSize::Px(32.0), ..default() }`, `Transform.scale = Vec3::new(0.25, 0.25, 1.0)`, `TextBounds::from(Vec2::new((vp.x - 20.0) * 4.0, (letterbox_h - 6.0) * 4.0))`, UTF-8 `.chars().take(n)`.
- **Systems:**
  - `pub fn start_cutscene_director(...)`: reads `PlayCutsceneEvent`; ignores duplicate events while `director.is_active()` (`debug!`); logs `warn!` on unknown ID; snapshots cloned `CutsceneDef`, pre-validates/loads SFX WAVs relative to `base_dir` (storing `None` on invalid/missing WAV), spawns camera-child overlay hierarchy if a `Camera2d` exists (and starts cleanly without `Camera2d` in headless tests).
  - `pub fn update_cutscene_director(...)`: resets `director.ended_this_frame = false` at entry every frame; advances `elapsed += time.delta_secs()`; updates backdrop/zoom/layers/step-switched vector frames/UTF-8 typewriter/SFX (spawning `AudioPlayer::new(handle)` + `PlaybackSettings::DESPAWN` + `CutsceneSfxEntity`); triggers skip when `elapsed >= def.skip_lock` AND (`cutscene_input.skip_just_pressed` OR `keys` has `Space`/`Enter`/`Escape` just pressed); single `finish_cutscene` path despawns ALL `CutsceneOverlay` AND `CutsceneSfxEntity` entities, clears `director.active = None`, sets `director.ended_this_frame = true`, and writes `CutsceneFinishedEvent { id, skipped }`. Always clears `cutscene_input.skip_just_pressed = false` at the end of the system.

**Steps:**
- [ ] Export `pub mod cutscene;` in `lib.rs`, create stub `crates/platformer-core/src/cutscene.rs`, and write failing unit tests covering: `.cutscene.json` defaults & validation (`duration <= 0` rejected), `triangulate_polygon` on convex, concave (testing `failed_checks` reset), CW-wound, self-intersecting (safe bailout), and `< 3`-vert polygons; `validate_pcm_wav` accepting valid 8/16-bit mono/stereo PCM WAV and rejecting bad `fmt ` size, bad `block_align`/`byte_rate`, `data` before `fmt `, non-4-byte `fact`, and incomplete 2-byte stereo frame (`data_len % block_align != 0`); UTF-8 multibyte `.chars().take(n)` typewriter slicing; strictly monotonic stage Z across two equal-`z` layers + XY-only zoom (`scale.z == 1.0`); `CutsceneSfxEntity` despawn on skip; duplicate `PlayCutsceneEvent` ignored; skip-lock window enforced.
- [ ] Run `cargo test --locked -p platformer-core cutscene` and confirm tests fail (red).
- [ ] Implement `cutscene.rs`.
- [ ] Run `make check`. Expect exit code `0` and all `cutscene` unit tests green.

---

#### `T3.3` (`heavy`) — Implement entity spawner, inventory, pickups, interactables, fixed-step elevators, and triggers (`interact.rs`)
**Files:**
- Create: `crates/platformer-core/src/interact.rs`
- Modify: `crates/platformer-core/src/lib.rs`
- Test: unit tests inside `crates/platformer-core/src/interact.rs`

**Contracts:**
- **Messages (`#[derive(Message, Debug, Clone)]`):**
  - `PickupEvent { pub item_id: String, pub label: String, pub cutscene: Option<String> }`
  - `DoorLockedEvent { pub door_id: String, pub required_item: String }`
  - `SceneActionEvent { pub name: String, pub payload: String }`
- **Resources & snapshot state:**
  - `#[derive(Debug, Clone)] pub struct EntitySpriteSpec { pub path: PathBuf, pub rect: Option<Rect>, pub size: Vec2, pub anchor: bevy::sprite::Anchor }` (Note: in Bevy `0.20.1`, `Anchor` is spawned as a **separate `Component`** alongside `Sprite`, not a field on `Sprite`.)
  - `#[derive(Resource, Default, Debug, Clone)] pub struct EntitySpriteRegistry { ... }` with `register(&mut self, kind: impl Into<String>, sub_key: Option<String>, spec: EntitySpriteSpec)` and `resolve(&self, kind: &str, sub_key: Option<&str>) -> Option<&EntitySpriteSpec>` (prefers `(kind, Some(sub_key))`, falls back to `(kind, None)`).
  - `#[derive(Resource, Default, Debug, Clone)] pub struct Inventory { pub items: HashSet<String> }` with `insert(&mut self, id: impl Into<String>) -> bool`, `contains(&self, id: &str) -> bool`.
  - `#[derive(Resource, Default, Debug, Clone)] pub struct PendingSceneActions { pub actions: Vec<SceneAction> }` (internal queue populated by `update_interactables`/`update_trigger_volumes` and drained by `dispatch_scene_actions`).
  - `#[derive(Debug, Clone, PartialEq)] pub struct PreservedElevator { pub active: bool, pub current: usize, pub direction: i8, pub pos: Vec2 }`
  - `#[derive(Default, Debug, Clone)] pub struct PreservedWorldState { pub doors: HashMap<String, bool>, pub switches: HashMap<String, bool>, pub triggers: HashMap<String, bool>, pub elevators: HashMap<String, PreservedElevator> }`
- **Components:**
  - `#[derive(Component, Debug, Clone, Copy)] pub struct WorldEntity;` (marker attached to every entity spawned by `spawn_world_entities` so hot-reload despawns them cleanly).
  - `#[derive(Component, Debug, Clone)] pub struct PickupItem { pub id: String, pub item_id: String, pub label: String, pub cutscene: Option<String>, pub require_interact: bool, pub pos: Vec2, pub size: Vec2 }`
  - `#[derive(Debug, Clone)] pub enum InteractableKind { Switch { targets: Vec<String>, toggled: bool, one_shot: bool }, Door { required_item: Option<String>, open: bool, manual_open: bool, pending_close: bool, cells: Vec<(usize, usize)>, original_cells: Vec<(usize, usize, TileKind)>, bounds: Rect }, Teleporter { dest: Vec2, required_item: Option<String> } }`
  - `#[derive(Component, Debug, Clone)] pub struct Interactable { pub id: String, pub pos: Vec2, pub radius: f32, pub prompt: String, pub kind: InteractableKind }`
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub enum ElevatorMode { #[default] PingPong, Loop, Once }`
  - `#[derive(Component, Debug, Clone)] pub struct Elevator { pub id: String, pub waypoints: Vec<Vec2>, pub current: usize, pub direction: i8, pub speed: f32, pub wait_secs: f32, pub wait_timer: f32, pub mode: ElevatorMode, pub active: bool, pub pos: Vec2, pub deck_size: Vec2 }` (standalone component — NOT an `Interactable`; `pos` is deck center so `top_y = pos.y + deck_size.y * 0.5`).
  - `#[derive(Component, Debug, Clone)] pub struct TriggerVolume { pub id: String, pub min: Vec2, pub max: Vec2, pub event: TriggerEvent, pub actions: Vec<SceneAction>, pub once: bool, pub fired: bool, pub player_inside: bool }`
- **Spawner & Z placement:**
  - `pub fn spawn_world_entities(commands: &mut Commands, world_map: &mut WorldMap, sprites: Option<&EntitySpriteRegistry>, images: Option<&mut Assets<Image>>, png_cache: Option<&mut PngAssetCache>, inventory: &Inventory, preserved: &PreservedWorldState)`:
    - Assigns strictly unique Z inside `[200.0, 290.0)` (`200.0 + idx as f32 * 0.05`) for spawned world entities (player sprites use `z = 250.0` in game code).
    - `Pickup`: skips if `inventory.contains(&item_id)`; resolves sprite sub-key by `item_id`.
    - `Switch`: applies `preserved.switches.get(&id)`, defaults `radius = 24.0`, `prompt = "USE"`.
    - `Door`: derives `cells` from AABB `[pos.x - size.x/2, pos.x + size.x/2] × [pos.y, pos.y + size.y]`, saves `original_cells`, applies `preserved.doors.get(&id)` (else field `open` default `false`), stamps `TileKind::Solid` into `world_map.tilemap` when `!open`, defaults `manual_open = true`, `radius = 24.0`, `prompt = "OPEN"`.
    - `Elevator`: resolves `deck_size` from `deck_w`/`deck_h` fields -> else `spawn.size` if non-zero -> else `(tile_size * 2.0, 8.0)`; default `waypoints = [center]` where `center = Vec2::new(pos.x, pos.y + deck_size.y * 0.5)`; defaults `speed = 60.0`, `active = true`, `wait_secs = 0.6`, `mode = PingPong`, `current = if waypoints.len() > 1 { 1 } else { 0 }`, `direction = 1`; applies `preserved.elevators.get(&id)` clamping `current` to `waypoints.len().saturating_sub(1)` and resetting `pos = waypoints[0]` if preserved `pos` is outside the new waypoint bounding box + `tile_size` or waypoints shrank.
    - `Teleporter`: defaults `dest = pos`, `radius = 24.0`, `prompt = "TELEPORT"`.
    - Spawns exactly ONE `TriggerVolume` per entry in `world_map.triggers`, applying `preserved.triggers.get(&id)` to `fired`.
- **Systems & fixed-step elevator helper:**
  - `pub fn update_pickups(...)`: checks AABB overlap (auto-pickup if `!require_interact`, else requires `interact_just_pressed`); inserts into `Inventory`, emits `PickupEvent`, emits `PlayCutsceneEvent` when `cutscene` is `Some(id)`, despawns pickup.
  - `pub fn update_interactables(...)`: retries any `Door { pending_close: true }` each frame until no `PlatformerBody` overlaps `door.bounds`, then stamps `Solid` and clears `pending_close`; for each body with `interact_just_pressed`, picks the nearest eligible `Interactable` within `radius` (`Switch`, `Door { manual_open: true }`, `Teleporter`; excludes `Elevator` and `Door { manual_open: false }`), tie-breaking lexicographically by `id`, consumes `interact_just_pressed`, and applies effect (`Switch` pushes `SceneAction::ToggleTarget` for each target into `PendingSceneActions`; `Door` opens/closes or emits `DoorLockedEvent`; `Teleporter` moves `body.pos = dest`, `body.vel = ZERO`, checks `required_item`).
  - `pub fn update_trigger_volumes(...)`: evaluates `OnEnter` (`!player_inside && now_inside`), `OnInteract` (`now_inside && input.interact_just_pressed`), and `OnItemPickup(id)` (matching `PickupEvent`s this frame); sets `fired = true` if `once`; appends `actions` into `PendingSceneActions`.
  - `pub fn clear_interact_inputs(mut bodies: Query<&mut MoveInput>)`: clears `interact_just_pressed = false` at the end of `CoreSystemSet::Interact` (runs even while a cutscene is active so queued presses never leak).
  - `pub fn dispatch_scene_actions(...)`: drains `PendingSceneActions` and executes each `SceneAction` against `PlayCutsceneEvent`, `Door`s (open restores `original_cells`, close checks occupancy -> `pending_close`), `Elevator`s (`ToggleTarget` flips `active`, `ActivateElevator` sets `active = true`), `Inventory`, `CameraShake`, `CameraRig.mode`, and `SceneActionEvent`.
  - `pub fn step_elevators_substep(tilemap: &TileMap, moving: &mut MovingPlatforms, elevators: &mut Query<(&mut Elevator, Option<&mut Transform>)>, bodies: &mut Query<&mut PlatformerBody>, dt: f32)`: for every `Elevator`, records `prev_top_y`; if `active && waypoints.len() > 1`, advances `wait_timer` or steps toward `waypoints[current]` by `speed * dt`; before committing upward `dpos.y > 0`, checks whether any rider (`body.on_moving_platform.as_deref() == Some(&elev.id)`) shifted by `dpos` would overlap a solid cell — if pinned, sets `dpos = Vec2::ZERO` (pauses elevator); otherwise advances `elev.pos += dpos`, updates `Transform`, updates `waypoints` index/direction on arrival (`PingPong`, `Loop`, `Once`), and pushes `MovingPlatform` into `moving.platforms` for EVERY elevator (including `active == false` with `delta = Vec2::ZERO`, `prev_top_y = cur_top_y`).

**Steps:**
- [ ] Export `pub mod interact;` in `lib.rs`, create stub `crates/platformer-core/src/interact.rs`, and write failing unit tests covering: `EntitySpriteRegistry` sub-key fallback, `Door` cell stamping + `original_cells` restore + `pending_close` while player overlaps + `manual_open: false` exclusion, `Switch` toggling doors and elevators, `Elevator` `PingPong`/`Loop`/`Once` modes + inactive deck publishing (`delta == ZERO`) + ceiling-pin pause + `Elevator` not stealing adjacent switch interact, `Teleporter` with/without `required_item`, `PickupItem` emitting `PickupEvent` and `PlayCutsceneEvent`, and `TriggerVolume` `OnEnter`/`OnItemPickup` edge + `once` guard.
- [ ] Run `cargo test --locked -p platformer-core interact` and confirm tests fail (red).
- [ ] Implement `interact.rs`.
- [ ] Run `make check`. Expect exit code `0` and all `interact` unit tests green.

---

#### `T3.4` (`heavy`) — Wire P3 systems into `PlatformerCorePlugin` and add headless P3 integration tests
**Files:**
- Modify: `crates/platformer-core/src/physics.rs`, `crates/platformer-core/src/lib.rs`, `crates/platformer-core/tests/integration.rs`
- Test: headless P3 integration suites in `crates/platformer-core/tests/integration.rs`

**Contracts:**
- **`physics.rs` P3 integration:**
  - `step_fixed_simulation` takes `cutscene: Option<Res<CutsceneDirector>>` and `mut elevators: Query<(&mut Elevator, Option<&mut Transform>)>`.
  - Always resets `*result = MoveResult::default()` for every `PlatformerBody` first.
  - When `cutscene.as_deref().is_some_and(|c| c.is_active() || c.ended_this_frame)`: does NOT advance `clock.accumulator`, does NOT advance `Elevator`s, clears `input.{jump_just_pressed, up_just_pressed, roll_just_pressed}`, clears `body.{pending_jump, pending_up, pending_roll}`, sets `body.jump_buffer_timer = 0.0`, and returns early.
  - Otherwise: inside each `60 Hz` substep calls `crate::interact::step_elevators_substep(...)` BEFORE stepping `PlatformerBody`s (and when `substeps == 0` and `!elevators.is_empty()` and `moving.platforms.is_empty()`, publishes initial static decks with `delta = Vec2::ZERO`).
- **`lib.rs` P3 `PlatformerCorePlugin`:**
  - Initializes resources: `EntitySpriteRegistry`, `Inventory`, `PendingSceneActions`, `CameraRig`, `CutsceneLibrary`, `CutsceneDirector`, `CutsceneInput`.
  - Registers `Messages`: `PickupEvent`, `DoorLockedEvent`, `PlayCutsceneEvent`, `CutsceneFinishedEvent`, `SceneActionEvent`.
  - Configures `CoreSystemSet` chain: `Input -> Interact -> Cutscene -> Physics -> Camera`.
  - `Interact` runs `(update_pickups, update_interactables, update_trigger_volumes, dispatch_scene_actions).chain().run_if(|c: Option<Res<CutsceneDirector>>| !c.is_some_and(|d| d.is_active()))` followed unconditionally by `clear_interact_inputs` in `CoreSystemSet::Interact`.
  - `Cutscene` runs `(start_cutscene_director, update_cutscene_director).chain()`.
  - `Physics` runs `(step_fixed_simulation, sync_tilemap_visuals).chain()`.
  - `Camera` runs `update_platformer_camera`.
- **Headless P3 integration tests (`tests/integration.rs`, inline fixtures):**
  1. **Pickup -> Cutscene -> Skip without phantom jump:** Player walks into a `PickupItem` with `cutscene` -> `CutsceneDirector::is_active()` (with NO `Camera2d` spawned), physics body & active `Elevator` stay frozen while active, `Space` before `skip_lock` is ignored, `Space` + `MoveInput.jump_just_pressed = true` after `skip_lock` skips -> `CutsceneFinishedEvent { skipped: true }`, all `CutsceneSfxEntity` despawned, player does NOT jump on the skip frame OR the following frame, and re-triggering `PlayCutsceneEvent` starts cleanly again.
  2. **Switch/Keycard -> Door -> Inactive Elevator -> Ceiling-pin -> RoomSnap -> TriggerVolume:** Player interacts with locked `Door` -> `DoorLockedEvent`; picks up keycard -> opens `Door` (restoring original `TileKind` cells); attempts close while standing in doorway -> `pending_close = true` until player exits, then closes to `Solid`; stands on inactive `Elevator` adjacent to a `Switch` and presses interact -> triggers `Switch` (elevator does NOT steal interact!) toggling `Elevator` active; rides `Elevator` upward until ceiling-pin pauses upward motion; crosses room border -> `RoomSnap` transitions smoothly; asserts exactly one `TriggerVolume` exists per `WorldMap.triggers` entry.

**Steps:**
- [ ] Add the two P3 headless integration test functions to `crates/platformer-core/tests/integration.rs` first.
- [ ] Run `cargo test --locked -p platformer-core --test integration` and confirm they fail (red).
- [ ] Wire `CutsceneDirector` pause & `step_elevators_substep` into `physics.rs`, and wire all P3 resources, messages, and system sets into `PlatformerCorePlugin` in `lib.rs`.
- [ ] Run `make check`. Expect exit code `0`, all P1–P3 unit and integration tests passing.

---

#### `T3.G` (`gate`) — P3 gate: workspace checks and P3 integration verification
**Files:**
- Read-only verification gate

**Contracts:**
- Full workspace compiles cleanly with `-D warnings` and every P1–P3 unit + headless integration test + all 307 `broforce-rs` tests pass.

**Steps:**
- [ ] Run `make check`. Expect exit code `0`, zero warnings, all workspace tests passing.

---

### P4 — Live File Hot-Reload & Full `PlatformerCorePlugin`

#### `T4.1` (`heavy`) — Implement zero-dependency `HotReloadWatcher` with atomic door-aware map swap (`hot_reload.rs`)
**Files:**
- Create: `crates/platformer-core/src/hot_reload.rs`
- Modify: `crates/platformer-core/src/lib.rs`
- Test: unit tests inside `crates/platformer-core/src/hot_reload.rs`

**Contracts:**
- **Public types (`hot_reload.rs`):**
  - `#[derive(Debug, Clone)] pub enum MapLoaderConfig { Ldtk(LdtkMapping), Tiled(TiledMapping) }`
  - `#[derive(Debug, Clone)] pub enum WatchKind { Map { path: PathBuf, format: MapLoaderConfig, dependencies: Vec<PathBuf> }, Cutscene { id: String, path: PathBuf }, Image(PathBuf) }`
  - `#[derive(Message, Debug, Clone, PartialEq, Eq)] pub enum ReloadEvent { MapReloaded { path: PathBuf }, CutsceneReloaded { id: String, path: PathBuf }, ImageReloaded { path: PathBuf } }`
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct FileFingerprint { pub mtime_nanos: u128, pub len: u64, pub content_hash: u64 }`
  - `#[derive(Resource, Debug)] pub struct HotReloadWatcher { pub poll_interval: f32, ... }` (`Default`: `poll_interval = 0.25` s):
    - `pub fn watch_map(&mut self, path: impl Into<PathBuf>, format: MapLoaderConfig, dependencies: Vec<PathBuf>)`
    - `pub fn watch_cutscene(&mut self, id: impl Into<String>, path: impl Into<PathBuf>)`
    - `pub fn watch_image(&mut self, path: impl Into<PathBuf>)`
    - `pub fn unwatch_map(&mut self)` / `pub fn clear(&mut self)`
    - `pub fn poll_now(&mut self)`: sets `force_next_poll = true`, forcing the next `poll_hot_reload` tick to bypass `poll_interval` AND compute FNV-1a 64-bit content hashes for all watched files and dependencies (avoiding 1-second filesystem mtime aliasing).
  - `pub fn fnv1a_64(bytes: &[u8]) -> u64`
- **Atomic door-aware map validation & `poll_hot_reload` system:**
  - `poll_hot_reload` advances `elapsed += time.delta_secs()`; returns early unless `force_next_poll || elapsed >= poll_interval`, then resets `elapsed = 0.0` and `force_next_poll = false`.
  - Temporarily missing file (`NotFound` during editor atomic save): logs `debug!`, preserves last-good state and previous fingerprint, retries next poll.
  - Changed file -> parses into staging object; on `Err`: logs `warn!`, records last-attempted fingerprint (or keeps live state cleanly without crashing), does NOT mutate live resources.
  - `WatchKind::Image(path)`: calls `png_cache.reload_png(&path, &mut images)` (when `Assets<Image>` is present) and writes `ReloadEvent::ImageReloaded { path }`.
  - `WatchKind::Cutscene { id, path }`: parses via `load_cutscene_file(&path)`, replaces entry in `CutsceneLibrary` (leaving any currently playing `CutsceneDirector.active` snapshot completely untouched!), writes `ReloadEvent::CutsceneReloaded { id, path }`.
  - `WatchKind::Map { path, format, dependencies }`: watches `path` AND every path in `dependencies` (e.g. `.tsj` tilesets). On change:
    1. **Snapshot `PreservedWorldState`** from live `Interactable` (`Door.open`, `Switch.toggled`), `TriggerVolume.fired`, and `Elevator` (`active`, `current`, `direction`, `pos`); leaves `Inventory` untouched.
    2. **Pre-validate against door-stamped preview `TileMap`:** clone `staged.tilemap`, stamp `TileKind::Solid` for every `Door` in `staged.entities` whose resolved `open` state (from `preserved.doors` else field default `false`) is `false`; for every `PlatformerBody`, validate placement in priority order: (a) keep current `body.pos` if AABB with `body.active_half()` is clear, (b) nearest clear tile center/floor within 4 tiles (`BFS`/ring search), (c) clear `PlayerSpawn` entity position in `staged.entities`. If **ANY** body has no valid placement, log `warn!` and **ABORT** reload with zero mutations to live `WorldMap` or entities.
    3. **Commit:** refresh `WatchKind::Map.dependencies` from `staged.dependencies` (and re-fingerprint them), swap `*world_map = staged`, clear `TileMapDirty` and `MovingPlatforms`, clear `body.on_moving_platform = None`, despawn all `MapTileVisual` and `WorldEntity` entities, call `spawn_tilemap_visuals` when `Assets<Image>` is present, call `spawn_world_entities` (which clamps `Elevator.current` and stamps closed doors), apply validated body positions (resetting `ledge = LedgeState::None` and `on_ladder = false` if their support/ladder cell is no longer valid), and emit `ReloadEvent::MapReloaded { path }`.

**Steps:**
- [ ] Export `pub mod hot_reload;` in `lib.rs`, create stub `crates/platformer-core/src/hot_reload.rs`, and write failing unit tests covering: `fnv1a_64` change detection, missing-file atomic-save gap resilience, door-stamped preview `TileMap` relocation (within 4 tiles and fallback to `PlayerSpawn`), and atomic abort when a staged map + closed doors leave zero valid body placements.
- [ ] Run `cargo test --locked -p platformer-core hot_reload` and confirm tests fail (red).
- [ ] Implement `hot_reload.rs`.
- [ ] Run `make check`. Expect exit code `0` and all `hot_reload` unit tests green.

---

#### `T4.2` (`heavy`) — Wire `HotReloadWatcher` into `PlatformerCorePlugin` and add P4 hot-reload integration tests
**Files:**
- Modify: `crates/platformer-core/src/lib.rs`, `crates/platformer-core/tests/integration.rs`
- Test: temp-dir P4 integration tests in `crates/platformer-core/tests/integration.rs`

**Contracts:**
- **`lib.rs` P4 `PlatformerCorePlugin`:**
  - Registers `HotReloadWatcher` resource and `ReloadEvent` message.
  - Chains full `Update` pipeline: `CoreSystemSet::HotReload -> Input -> Interact -> Cutscene -> Physics -> Camera`, scheduling `poll_hot_reload.in_set(CoreSystemSet::HotReload)`.
- **P4 integration tests (`tests/integration.rs`, isolated unique temp dirs per test):**
  1. **Live `.tmj` + `.tsj` reload & visual respawn:** load `.tmj` referencing external `.tsj`, spawn visuals (`Assets<Image>` inserted) + entities; edit `.tsj` (or `.tmj`) -> `poll_now()` + `app.update()` -> `ReloadEvent::MapReloaded`, updated `WorldMap` cells/tileset, old `MapTileVisual` entities replaced with fresh `MapTileVisual` entities.
  2. **Live `.cutscene.json` reload with active-cutscene snapshot immunity:** start playing cutscene v1 (2 lines), overwrite `.cutscene.json` on disk with v2 (1 line, shorter duration) -> `poll_now()` + `app.update()` -> `ReloadEvent::CutsceneReloaded`, currently playing `CutsceneDirector.active` still finishes v1 cleanly without panic, and next `PlayCutsceneEvent` plays v2.
  3. **Live `.png` reload & corrupt/truncated JSON recovery:** overwrite watched PNG with a new valid PNG -> `ReloadEvent::ImageReloaded` & `Handle<Image>` pixel bytes updated in place; overwrite watched `.tmj` and `.cutscene.json` with truncated JSON -> no `ReloadEvent`, live `WorldMap` and `CutsceneLibrary` remain intact; restore valid JSON -> next `poll_now()` succeeds.
  4. **World-state preservation & closed-door pre-validation:** preserve `Inventory`, open `Door`, `once` `TriggerVolume.fired`, and clamp `Elevator.current` safely when staged map shrinks `Elevator.waypoints` from 4 to 2; place a new closed `Door` directly over player -> either relocates player to nearest clear cell OR aborts reload atomically when zero clear spots exist (verifying live map & entities remain unchanged on abort).

**Steps:**
- [ ] Add the four P4 hot-reload integration tests to `crates/platformer-core/tests/integration.rs` first.
- [ ] Run `cargo test --locked -p platformer-core --test integration` and confirm the new P4 tests fail (red).
- [ ] Wire `HotReloadWatcher`, `ReloadEvent`, and `CoreSystemSet::HotReload` (`poll_hot_reload`) into `PlatformerCorePlugin` in `lib.rs`.
- [ ] Run `make check`. Expect exit code `0`, all P1–P4 unit and integration tests passing.

---

#### `T4.G` (`gate`) — P4 gate: workspace checks and hot-reload verification
**Files:**
- Read-only verification gate

**Contracts:**
- Full workspace compiles cleanly with `-D warnings` and every P1–P4 unit + integration test + all 307 `broforce-rs` tests pass.

**Steps:**
- [ ] Run `make check`. Expect exit code `0`, zero warnings, all workspace tests passing.

---

### P5 — Flashback Showcase Demo, Original Procedural Assets & Visual Verification

#### `T5.1` (`heavy`) — Create procedural Flashback asset generator, generated PNGs/WAVs, and `holocube_memory.cutscene.json`
**Files:**
- Create: `scripts/gen_flashback_demo_assets.py`
- Create (generated): `assets/demos/flashback/tileset.png`, `assets/demos/flashback/explorer.png`, `assets/demos/flashback/props.png`, `assets/demos/flashback/holocube_bg.png`, `assets/demos/flashback/sfx/pickup.wav`, `assets/demos/flashback/sfx/holocube_chime.wav`, `assets/demos/flashback/sfx/door_open.wav`
- Create (hand-authored): `assets/demos/flashback/cutscenes/holocube_memory.cutscene.json`
- Test: generator determinism check + WAV PCM format check

**Contracts:**
- **Originality:** 100% original procedural pixel art and synthesized audio (zero copyrighted Flashback or Broforce art/SFX).
- **`scripts/gen_flashback_demo_assets.py`:** Deterministic Python 3 + Pillow script (no timestamps/randomness without fixed seed) writing:
  - `assets/demos/flashback/tileset.png`: `16×16` grid, 16 tiles (`128×32`, 8 columns × 2 rows; 0-based indices cleanly covering empty/bg, mossy jungle earth, jungle stone terrace, steel station bulkhead, one-way catwalk grating, industrial ladder rungs, hazard plasma strip, destructible crate/panel, dark cavern backwall, station panel backwall, glowing conduit, vine trim, duct ceiling, duct floor, beacon pedestal, doorway frame).
  - `assets/demos/flashback/explorer.png`: `24×32` grid (e.g. 8 cols × 2 rows: idle, run 0..3, jump, fall, hang, climb 0..1, crouch, roll 0..1, ladder 0..1) aligned to `Anchor::BOTTOM_CENTER` and matching `standing_half = (5.5, 13.0)` (26 px tall standing) and `crouch_half = (5.5, 7.0)` (14 px tall crouched/rolling).
  - `assets/demos/flashback/props.png`: `16×16` grid (e.g. 8×1: Holocube, Access Keycard, Console Switch off, Console Switch on, Security Door closed, Elevator Deck, Sector 2 Beacon, Teleporter pad).
  - `assets/demos/flashback/holocube_bg.png`: `320×128` sci-fi cyan-grid holographic backdrop.
  - `assets/demos/flashback/sfx/{pickup,holocube_chime,door_open}.wav`: canonical 16-bit mono `22050 Hz` PCM WAVs (`RIFF`/`WAVE`, `fmt ` size `16`, `audio_format=1`, exact `block_align`/`byte_rate`, aligned non-empty `data`) that pass `platformer_core::cutscene::validate_pcm_wav`.
- **`assets/demos/flashback/cutscenes/holocube_memory.cutscene.json`:** Matches `spec.md`'s concrete example (`id: "holocube_memory"`, `duration: 5.5`, `skip_lock: 0.45`, `letterbox_height: 34.0`, `camera_zoom`, `fade`, sprite layer `../holocube_bg.png`, 2-frame vector hologram silhouette, 2 typewriter dialogue lines, SFX `../sfx/holocube_chime.wav`).

**Steps:**
- [ ] Write `scripts/gen_flashback_demo_assets.py` and run `uv run --with Pillow python3 scripts/gen_flashback_demo_assets.py`.
- [ ] Verify determinism by hashing the generated files, re-running `uv run --with Pillow python3 scripts/gen_flashback_demo_assets.py`, and confirming identical SHA-256 hashes for all 4 PNGs and 3 WAVs.
- [ ] Hand-author `assets/demos/flashback/cutscenes/holocube_memory.cutscene.json`.
- [ ] Run a quick Python check verifying all 4 PNG dimensions match their sprite grids, all 3 WAVs are valid 16-bit PCM, and `holocube_memory.cutscene.json` is valid JSON referencing existing relative image and WAV paths.

---

#### `T5.2` (`heavy`) — Hand-author `titan_station.ldtk` & `titan_station.tmj` and add P5 full-parity & pickup-to-cutscene e2e tests
**Files:**
- Create: `assets/demos/flashback/maps/titan_station.ldtk`, `assets/demos/flashback/maps/titan_station.tmj`
- Modify: `crates/platformer-core/tests/integration.rs`
- Test: P5 full-parity and real pickup-to-cutscene e2e tests in `crates/platformer-core/tests/integration.rs`

**Contracts:**
- **Shared 2-room Titan Station layout (`640 × 192` px = `40 × 12` tiles of `16×16` px):**
  - **Room 1 (`Room_Jungle_Ledge`, `x: 0..320`, `y: 0..192`, cols `0..20`, rows `0..12`):**
    - `PlayerSpawn` (`id: "player_spawn"`) on mossy ground floor (`row = 1`, top `y = 16`).
    - Jumpable 3-tile (`48 px`) mossy stone ledge terrace (`y = 64`) reachable by jumping and Flashback ledge-grab/climb-up.
    - Industrial `Ladder` column leading to an upper `OneWay` catwalk.
    - `Pickup` **Holocube** (`id: "pickup_holocube"`, `item_id: "holocube"`, `label: "HOLOCUBE"`, `cutscene: "holocube_memory"`, `require_interact: false`) placed on the mossy Room 1 floor ~64 px right of `PlayerSpawn` (so walking right reaches it in `< 0.7 s`, ensuring `DEMO_WALK_PICKUP=1 DEMO_SHOT_DELAY=2.0` captures `holocube_memory` mid-dialogue after fade-in).
    - `Pickup` **Access Keycard** (`id: "pickup_keycard"`, `item_id: "keycard"`, `label: "ACCESS KEYCARD"`, `require_interact: false`) on the upper catwalk.
    - `Switch` **Console** (`id: "switch_bay"`, `targets: ["elevator_bay"]`, `one_shot: false`, `radius: 24.0`, `prompt: "ACTIVATE"`) powering Room 2's elevator.
    - `Trigger` (`id: "trig_enter_bay"`, `event: "on_enter"`, `actions: ["shake:0.2"]`, `once: true`) near the Room 1 -> Room 2 airlock threshold.
  - **Room 2 (`Room_Station_Bay`, `x: 320..640`, `y: 0..192`, cols `20..40`, rows `0..12`):**
    - `Door` **Security Door** (`id: "door_bay"`, `required_item: "keycard"`, `open: false`, `manual_open: true`, `radius: 24.0`, `prompt: "UNLOCK"`, `16×32` px blocking the corridor into the duct).
    - 4-tile-wide (`64 px`), 1-tile-tall (`16 px`) ventilation duct requiring crouch/roll (`standing_half` height `26 > 16`, `crouch_half` height `14 < 16`).
    - `Elevator` (`id: "elevator_bay"`, `active: false`, `mode: "ping_pong"`, `speed: 60.0`, `wait_secs: 0.6`, `deck_w: 32.0`, `deck_h: 8.0`, 2 `waypoints` carrying the explorer up to the Sector 2 upper platform).
    - `Switch` (`id: "switch_elev_local"`, `targets: ["elevator_bay"]`, `radius: 24.0`, `prompt: "CALL LIFT"`) beside the elevator base so Room 2 is also solvable directly when launched with `DEMO_ROOM=2`.
    - `Pickup` **Sector 2 Beacon** (`id: "pickup_beacon"`, `item_id: "sector2_beacon"`, `label: "SECTOR 2 BEACON"`) at the top platform.
- **Exact LDtk v1.5.3 <-> Tiled 1.10 parity:**
  - `titan_station.ldtk` (`jsonVersion: "1.5.3"`, 2 levels `Room_Jungle_Ledge` at `worldX=0` and `Room_Station_Bay` at `worldX=320`, `defs.tilesets` referencing `../tileset.png`, `Background` + `Foreground` visual layers, `Collision` `IntGrid` with semantic identifiers, `Entities` layer).
  - `titan_station.tmj` (Tiled `1.10`, `40×12` orthogonal map, embedded tileset referencing `../tileset.png` with 0-based `tiles[].class`, matching `Background` + `Foreground` visual layers, hidden `Collision` layer, `Rooms` + `Entities` object groups).
- **P5 integration tests in `crates/platformer-core/tests/integration.rs`:**
  - Asset root resolved via `PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/demos/flashback"))`.
  - **Full parity test:** loads both `maps/titan_station.ldtk` and `maps/titan_station.tmj` with default mappings and asserts equality on:
    1. `RoomBounds` (`id`, `min`, `max`),
    2. full `TileMap` (`width`, `height`, `tile_size`, every cell in `cells`),
    3. normalized `TileLayer` visuals (layer count, names, `z_order`, `opacity`, `collision_synced`, and sorted `(col, row, src_px, flip_x, flip_y, alpha)` tiles),
    4. entities sorted by `id` (`id`, `kind`, `pos` within `1e-3`, `size` within `1e-3`, and full `fields` map including `Switch.targets` and `Elevator.waypoints`),
    5. `TriggerZone` entries sorted by `id` (`id`, `min`, `max`, `event`, `actions`, `once`).
  - **Real pickup-to-cutscene e2e & asset validation test:** loads `titan_station.ldtk` + `holocube_memory.cutscene.json` into `App::new().add_plugins(PlatformerCorePlugin)`, spawns explorer at `PlayerSpawn`, drives `MoveInput.move_x = 1.0` across fixed ticks until explorer walks into `pickup_holocube`, asserts `Inventory.contains("holocube")` and `CutsceneDirector::is_active()`; also asserts all 3 WAVs under `assets/demos/flashback/sfx/` pass `validate_pcm_wav` and all 4 PNGs decode cleanly via `decode_png_bytes`.

**Steps:**
- [ ] Add the P5 parity test and real pickup-to-cutscene e2e test to `crates/platformer-core/tests/integration.rs` first.
- [ ] Run `cargo test --locked -p platformer-core --test integration` and confirm the new P5 tests fail (red — map files missing).
- [ ] Hand-author `assets/demos/flashback/maps/titan_station.ldtk` and `assets/demos/flashback/maps/titan_station.tmj` matching the exact 2-room Titan Station layout and entity/trigger contract.
- [ ] Run `make check`. Expect exit code `0` and both new P5 tests passing with 100% LDtk <-> Tiled parity.

---

#### `T5.3` (`heavy`) — Implement `flashback_demo` example, `make demo`, and update `README.md`
**Files:**
- Create: `crates/platformer-core/examples/flashback_demo.rs`
- Modify: `crates/platformer-core/Cargo.toml`, `Makefile`, `README.md`
- Test: compile & offscreen smoke test of `flashback_demo`

**Contracts:**
- **`crates/platformer-core/Cargo.toml`:** Register `[[example]] name = "flashback_demo"` (path `"examples/flashback_demo.rs"`).
- **`Makefile`:** Add `demo` to `.PHONY` and add target:
  ```makefile
  demo: ## Build release and launch the Flashback engine showcase demo
  	cargo run --locked --release -p platformer-core --example flashback_demo
  ```
- **`crates/platformer-core/examples/flashback_demo.rs`:**
  - Resolves assets via `PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/demos/flashback"))`.
  - Window & offscreen `RenderTarget::Image`: exact `1280 × 768` (`4×` integer scale of `320 × 192`), `ImagePlugin::default_nearest()`, `Camera2d` with `Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: 320.0, height: 192.0 }, ..OrthographicProjection::default_2d() })`.
  - Registers `EntitySpriteRegistry` specs for `props.png` (`Pickup` sub-keys `holocube`, `keycard`, `sector2_beacon`, `Switch`, `Door`, `Elevator`, `Teleporter`) and loads `holocube_memory.cutscene.json` into `CutsceneLibrary`.
  - Spawns explorer (`PlatformerBody`, `MoveInput`, `MoveResult`, `CameraTarget`, `Sprite` from `explorer.png` `24×32` `SpriteSheet`, `Anchor::BOTTOM_CENTER`, `Transform::from_xyz(..., 250.0)`) and animates sprite frames from body state (idle, run, jump/fall, hang, climb, crouch, roll, ladder).
  - Input system in `CoreSystemSet::Input`: `A/D` or `Left/Right` move, `W/S` or `Up/Down` ladder/crouch/climb, `Space`/`Z` jump, `X`/`ShiftLeft` roll, `E`/`F` interact, `Space`/`Enter`/`Escape` sets `CutsceneInput.skip_just_pressed`, `C` toggles `CameraRig.mode` between `RoomSnap { transition_secs: 0.35 }` and `SmoothFollow`, `M` hot-swaps active map between `titan_station.ldtk` and `titan_station.tmj` (preserving `Inventory` and `PreservedWorldState`, updating `HotReloadWatcher`).
  - Registers active map, `holocube_memory.cutscene.json`, and PNGs with `HotReloadWatcher`; displays a crisp HUD (`z` in `[400.0, 450.0)`, `FontSize::Px(32.0)` + `scale = 0.25` as camera children) showing room ID, active map format (`LDTK`/`TMJ`), camera mode, inventory items, nearby interact prompt, and a timed hot-reload toast on `ReloadEvent`.
  - Automation env hooks:
    - `DEMO_MAP=ldtk|tmj` (default `ldtk`)
    - `DEMO_CAM_MODE=room|smooth` (default `room`)
    - `DEMO_ROOM=1|2` (default `1`; when `2`, places explorer at Room 2 entrance and grants `keycard` or spawns in Room 2 bay with `CameraRig` snapped to `Room_Station_Bay`)
    - `DEMO_AUTO_CUTSCENE=1` (emits `PlayCutsceneEvent { id: "holocube_memory" }` at startup)
    - `DEMO_WALK_PICKUP=1` (feeds `MoveInput.move_x = 1.0` until `Inventory` contains `"holocube"`, triggering the real pickup -> cutscene path)
    - `DEMO_SCREENSHOT=<path>` + `DEMO_SHOT_DELAY=<secs>` (default `0.6`): creates `1280 × 768` offscreen `RenderTarget::Image` with `TextureUsages::COPY_SRC`, captures via `Screenshot::image` + `save_to_disk`, and sends `AppExit::Success` once the output file is saved (after a brief flush delay) so headless CI/gate runs exit cleanly without hanging.
- **`README.md`:** Add a concise section describing `crates/platformer-core` (workspace layout & capabilities) and `make demo` in the Commands list.

**Steps:**
- [ ] Update `crates/platformer-core/Cargo.toml` and `Makefile`, and implement `crates/platformer-core/examples/flashback_demo.rs`.
- [ ] Update `README.md` to document `crates/platformer-core` and `make demo`.
- [ ] Run `make check && cargo build --locked --release -p platformer-core --example flashback_demo`. Expect exit code `0` and zero warnings.
- [ ] Smoke-test offscreen capture: `DEMO_MAP=ldtk DEMO_SCREENSHOT=/tmp/fb_smoke.png DEMO_SHOT_DELAY=0.5 ./target/release/examples/flashback_demo` and confirm it exits with status `0` and produces a non-empty `1280×768` PNG.

---

#### `T5.G` (`gate`) — Final gate: full verification, lockfile check, and live offscreen visual checks
**Files:**
- Read-only verification gate

**Contracts:**
- All workspace tests (including all 307 `broforce-rs` tests and all P1–P5 `platformer-core` unit & integration tests), release builds, byte-for-byte `Level1a` verification, `Cargo.lock` offline hygiene, and live Metal screenshots of both `flashback_demo` and `broforce-rs` pass with zero errors or visual defects.

**Steps:**
- [ ] Run `make check && make build && make verify-level && cargo build --locked --release -p platformer-core --example flashback_demo`. Expect exit code `0`.
- [ ] Run `git diff master -- Cargo.lock` and verify ONLY the local `platformer-core` workspace member and `broforce-rs -> platformer-core` dependency edge exist (zero external registry crates).
- [ ] Capture and visually inspect all three `flashback_demo` offscreen screenshots (checking stdout/stderr for zero warnings/panics/missing assets):
  1. `DEMO_MAP=ldtk DEMO_SCREENSHOT=/tmp/fb_room1.png DEMO_SHOT_DELAY=0.6 ./target/release/examples/flashback_demo` — verify Room 1 mossy terrain, 3-tile ledge, ladder, catwalk, Holocube/Keycard props, explorer sprite, and crisp HUD.
  2. `DEMO_MAP=tmj DEMO_ROOM=2 DEMO_SCREENSHOT=/tmp/fb_room2.png DEMO_SHOT_DELAY=0.6 ./target/release/examples/flashback_demo` — verify Room 2 station bay from `.tmj`, Security Door, 1-tile crouch duct, Elevator deck, and crisp HUD.
  3. `DEMO_WALK_PICKUP=1 DEMO_SCREENSHOT=/tmp/fb_cutscene.png DEMO_SHOT_DELAY=2.0 ./target/release/examples/flashback_demo` — verify real walk-to-Holocube cutscene with screen-locked letterbox bars, holographic sprite backdrop, 2D vector silhouette, and crisp typewriter dialogue.
- [ ] Capture and visually inspect post-P5 `broforce-rs` start and `BF_CUTSCENE=0` screenshots, confirming visual parity with `/tmp/bf_baseline_start.png` and `/tmp/bf_baseline_cutscene0.png` and zero panics:
  ```bash
  rm -f /tmp/bf_p5_start.png && BF_SCREENSHOT=/tmp/bf_p5_start.png BF_SHOT_DELAY=1.5 ./target/release/broforce-rs >/tmp/bf_p5_start.log 2>&1 & PID=$!; for _ in $(seq 1 60); do [ -s /tmp/bf_p5_start.png ] && break; sleep 0.25; done; kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; ls -lh /tmp/bf_p5_start.png
  rm -f /tmp/bf_p5_cutscene0.png && BF_CUTSCENE=0 BF_SCREENSHOT=/tmp/bf_p5_cutscene0.png BF_SHOT_DELAY=1.5 ./target/release/broforce-rs >/tmp/bf_p5_cut.log 2>&1 & PID=$!; for _ in $(seq 1 60); do [ -s /tmp/bf_p5_cutscene0.png ] && break; sleep 0.25; done; kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; ls -lh /tmp/bf_p5_cutscene0.png
  ```

---

## Type & Name Consistency Check

| Symbol | Kind | Defined In | Referenced In | Verified Consistent |
| --- | --- | --- | --- | --- |
| `PlatformerCorePlugin` | `Plugin` | `lib.rs` (`T1.2`) | `T1.2`, `T2.1`, `T3.4`, `T4.2`, `T5.2`, `T5.3` | Yes |
| `CoreSystemSet::{HotReload, Input, Interact, Cutscene, Physics, Camera}` | `SystemSet` | `lib.rs` (`T1.2`) | `T2.1`, `T3.4`, `T4.2`, `T5.3` | Yes |
| `JsonValue`, `JsonNumber::{Int, Float}`, `JsonError`, `parse_json` | Parser API | `json.rs` (`T1.1`) | `T1.2`, `T1.3`, `T1.4`, `T3.2` | Yes |
| `Keyframe`, `Easing`, `sample_curve`, `sample_eased_curve` | Curve API | `curve.rs` (`T1.1`) | `src/cutscene.rs` (`T1.1`), `cutscene.rs` (`T3.2`) | Yes |
| `CameraShake` (`trauma`, `timer`, `last_offset`, `add`, `step`) | `Resource` | `camera.rs` (`T1.1`) | `src/vfx.rs` (`T1.1`), `T1.2`, `T3.1`, `T3.3` | Yes |
| `CameraTarget`, `CameraMode::{SmoothFollow, RoomSnap}`, `CameraRig`, `update_platformer_camera` | Camera API | `camera.rs` (`T3.1`) | `T3.2`, `T3.3`, `T3.4`, `T5.3` | Yes |
| `WorldMap` (sole map resource), `TileMap`, `TileKind`, `RoomBounds`, `TileLayer`, `VisualTile`, `TilesetRef`, `EntitySpawn`, `FieldValue`, `TriggerZone` | Map IR | `tilemap.rs` (`T1.2`) | `T1.3`, `T1.4`, `T2.1`, `T3.1`, `T3.3`, `T4.1`, `T5.2`, `T5.3` | Yes |
| `TileMapDirty`, `MapTileVisual`, `spawn_tilemap_visuals`, `MapLoadError` | Map runtime/err | `tilemap.rs` (`T1.2`) | `T1.3`, `T1.4`, `T2.1`, `T4.1`, `T4.2`, `T5.3` | Yes |
| `TriggerEvent`, `parse_trigger_event`, `CameraModePreset`, `SceneAction`, `parse_scene_action` | Action IR | `tilemap.rs` (`T1.2`) | `T1.3`, `T1.4`, `T3.1`, `T3.3`, `T5.2` | Yes |
| `PngAssetCache`, `CachedImage`, `SpriteSheet`, `normalize_asset_path`, `decode_png_bytes` | Asset API | `assets.rs` (`T1.2`) | `T1.2`, `T3.2`, `T3.3`, `T4.1`, `T5.2`, `T5.3` | Yes |
| `LdtkMapping` (empty `by_value`), `load_ldtk` | LDtk loader | `ldtk.rs` (`T1.3`) | `T4.1`, `T5.2`, `T5.3` | Yes |
| `TiledMapping` (empty `by_local_id`), `load_tiled` | Tiled loader | `tiled.rs` (`T1.4`) | `T4.1`, `T4.2`, `T5.2`, `T5.3` | Yes |
| `PhysicsClock`, `PhysicsConfig` (`Resource` only), `PhysicsConfigOverride` (`Component`), `MovingPlatform`, `MovingPlatforms` | Physics config | `physics.rs` (`T2.1`) | `T2.2`, `T3.3`, `T3.4`, `T4.1`, `T5.3` | Yes |
| `PlatformerBody`, `MoveInput`, `MoveResult`, `LedgeState`, `step_body`, `step_fixed_simulation`, `damage_tile`, `sync_tilemap_visuals` | Physics runtime | `physics.rs` (`T2.1`/`T2.2`) | `T3.1`, `T3.3`, `T3.4`, `T4.1`, `T5.2`, `T5.3` | Yes |
| `CutsceneDef`, `CutsceneInput`, `CutsceneLibrary`, `CutsceneDirector` (`ended_this_frame`), `CutsceneOverlay`, `CutsceneSfxEntity`, `triangulate_polygon`, `validate_pcm_wav` | Cutscene API | `cutscene.rs` (`T3.2`) | `T3.3`, `T3.4`, `T4.1`, `T4.2`, `T5.2`, `T5.3` | Yes |
| `PlayCutsceneEvent`, `CutsceneFinishedEvent` | `Message` | `cutscene.rs` (`T3.2`) | `T3.3`, `T3.4`, `T5.3` | Yes |
| `EntitySpriteSpec`, `EntitySpriteRegistry`, `Inventory`, `PendingSceneActions`, `PreservedElevator`, `PreservedWorldState`, `WorldEntity`, `spawn_world_entities` | World runtime | `interact.rs` (`T3.3`) | `T3.4`, `T4.1`, `T4.2`, `T5.2`, `T5.3` | Yes |
| `PickupItem`, `Interactable`, `InteractableKind`, `Elevator`, `ElevatorMode`, `TriggerVolume`, `step_elevators_substep` | Entities | `interact.rs` (`T3.3`) | `T3.4`, `T4.1`, `T4.2`, `T5.3` | Yes |
| `PickupEvent`, `DoorLockedEvent`, `SceneActionEvent` | `Message` | `interact.rs` (`T3.3`) | `T3.4`, `T5.3` | Yes |
| `MapLoaderConfig`, `WatchKind`, `HotReloadWatcher` (`poll_now()`), `ReloadEvent`, `poll_hot_reload` | Hot-reload API | `hot_reload.rs` (`T4.1`) | `T4.2`, `T5.3` | Yes |
