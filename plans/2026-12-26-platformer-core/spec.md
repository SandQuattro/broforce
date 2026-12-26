# Reusable 2D Platformer Engine Core & Flashback Showcase

**Date:** 2026-12-26
**Scope:** /Users/sand/MyFiles/Projects/MyProjects/broforce-rs
**Status:** approved

## TL;DR

### P1 — Workspace, JSON Parser, Map IR, LDtk/Tiled & PNG Loaders
- **What:** Convert the repository into a Cargo workspace with a standalone `crates/platformer-core` library (strict RFC 8259 JSON parser, `WorldMap` IR + `TriggerEvent`/`SceneAction` types, LDtk v1.5.3 `.ldtk` and Tiled `.tmj`/`.tsj` loaders, PNG tileset/spritesheet loader, `camera::CameraShake`, base `PlatformerCorePlugin`) and share `sample_curve` and `CameraShake` back into `broforce-rs`.
- **Why:** Level loading, PNG sprites, curves, and camera shake are currently locked to Broforce's `.full`/`BRGA` formats and single-crate layout, blocking reuse for other 2D platformers.
- **You decide:** Approve the workspace layout and adding the local `platformer-core` member entry to `Cargo.lock` via a single offline lockfile update (zero external crate downloads).
- **Does NOT:** Rewrite Broforce's terrain, player, doodads, triggers, or `.full` level loader.

### P2 — Deterministic Fixed-Step Tile Physics & Flashback Ledge-Grab State Machine
- **What:** Implement fixed-timestep (`60 Hz`) swept-AABB tile physics (`PlatformerBody`, `PhysicsConfig`, `PhysicsConfigOverride`, `MoveResult`) with high-refresh-rate input latching, solids, thin-floor anti-tunneling, static & moving one-way decks (`MovingPlatforms`), ladders with top exit, Flashback-style overhang-safe ledge grab & climb-up, coyote time, jump buffering, variable jump height, ceiling-safe crouch/roll, and destructible tile HP with visual sync.
- **Why:** `src/terrain.rs` hardcodes Broforce `u8` cell IDs and fixed 16 px cells and lacks reusable ledge-grab/climb-up, ceiling-checked crouch/roll, moving elevator decks, and arbitrary tile sizes.
- **You decide:** Nothing (physics defaults are data-driven in `PhysicsConfig` and tunable per game).
- **Does NOT:** Replace `broforce-rs` player physics or add slopes/rigid-body rotation.

### P3 — Dual-Mode Camera, Interactions & Data-Driven Cutscene Director
- **What:** Extend `camera.rs` with `SmoothFollow` and Flashback-style `RoomSnap`, add a unified `spawn_world_entities` runtime (`Inventory`, `EntitySpriteRegistry`, `PreservedWorldState`, `PickupItem`, switches, locked doors, fixed-step waypoint elevators, teleporters, `TriggerVolume`, `SceneAction` dispatcher), and add a `.cutscene.json` director with screen-locked letterbox bars, XY-only zoomed stage root, keyframed sprites, step-switched 2D vector polygons, crisp `Text2d` typewriter dialogue, `hound`-validated PCM WAV SFX, and leak-free skip-lock.
- **Why:** Current camera, trigger, and cutscene code only handles Broforce scrolling, Mook spawns, and the hardcoded `BroIntroRoot` US-flag splash.
- **You decide:** Nothing.
- **Does NOT:** Build a GUI cutscene/map editor or change Broforce's `BroIntroRoot` cutscene visuals.

### P4 — Live File Hot-Reload & Full `PlatformerCorePlugin`
- **What:** Add a zero-dependency `Res<Time>`-driven `HotReloadWatcher` for active `.ldtk`/`.tmj` maps (plus `.tsj` dependencies), `.cutscene.json` files, and PNGs with atomic door-aware staged validation, tile visual respawning, world-state preservation, active-cutscene snapshot safety, and last-good-state recovery on invalid/mid-write edits.
- **Why:** Editing levels, cutscenes, or sprites currently requires restarting or rebuilding the binary.
- **You decide:** Nothing.
- **Does NOT:** Add OS-specific filesystem watcher crates (`notify`) or hot-reload Rust code.

### P5 — Flashback Showcase Demo, Original Procedural Assets & Visual Verification
- **What:** Add a deterministic Python generator for original pixel-art PNGs and synthesized PCM WAVs (`assets/demos/flashback/`), hand-authored 2-room `.ldtk` and companion `.tmj` Titan Station maps with full-world parity tests, a Holocube pickup `.cutscene.json`, `make demo`, and the runnable `flashback_demo` example (`1280×768` / `320×192` fixed 5:3 viewport) with offscreen screenshot hooks.
- **Why:** Proves every engine subsystem end-to-end on real standard-editor files and gives visual verification parity with `broforce-rs`.
- **You decide:** Nothing.
- **Does NOT:** Include any copyrighted Flashback (1993) or Broforce sprites, maps, or audio.

---

## Problem(s)

1. **Single-crate layout prevents engine reuse.** `Cargo.toml:1-13` defines a single `broforce-rs` binary package with no library crate boundary. Any future 2D platformer (such as a standalone Flashback remake) cannot depend on the Bevy `0.20.1` platformer primitives without copying code or dragging in Broforce's 48 bros, bosses, and campaign tables.
2. **Level and sprite formats are locked to Broforce extraction artifacts.** `src/level.rs:1-15` and `src/level.rs:199-227` parse only custom `.full` ASCII/`RAWFG`/`RAWBG` files tied to `CAMPAIGN_MISSIONS` and `LevelMeta`, while `src/assets/mod.rs:1-10` and `src/assets/mod.rs:30-60` read custom `BRGA` `.rgba` files from gitignored `assets/local/`. Standard 2D editor formats (LDtk `.ldtk`, Tiled `.tmj`) and standard PNG tilesets/spritesheets are unsupported.
3. **No general-purpose JSON parser is available in the locked dependency tree.** `Cargo.lock` pins `bevy 0.20.1`, `image 0.25.10`, `png 0.18.1`, and `serde 1.0.230`, while `serde_json` is absent. Existing JSON parsing in `src/save.rs:480-520` is a flat key scanner (`find_key_value`, `extract_u32`, `extract_string`) that cannot parse nested LDtk, Tiled, or cutscene JSON documents.
4. **Tile physics are coupled to Broforce cell bytes and lack cinematic platformer mechanics.** While `src/player/update.rs:795-820` implements Broforce-specific coyote time, jump buffering, and hold-to-jump, `src/terrain.rs:477-535` and `src/terrain.rs:929-1070` couple `move_and_collide`, `OneWayPlatforms`, and `damage_terrain_cell` to `TerrainGrid`'s raw `u8` Broforce block IDs (`raw == 6` ladders, `raw == 13` steel, `raw == 16 | 17` barrels) and hardcoded `TILE = 16.0`. Reusable mechanics needed for Flashback-style platformers—ledge grab & climb-up, ceiling-checked crouch/roll, moving elevator decks, and arbitrary tile sizes—do not exist in a standalone module.
5. **Camera, triggers, and cutscenes are hardcoded to Broforce gameplay.** `src/player/mod.rs:1585-1660` (`follow_camera`) only supports smooth scrolling with Broforce overrides (`RemoteRocketState`, `SethBrondle`) and has no room-by-room snap mode. `src/triggers.rs:1-250` only dispatches Broforce actions (`SpawnMooks`, `Collapse`, `Burn`, `Explosion`), and `src/cutscene.rs:130-450` hardcodes the `BroIntroRoot` US-flag intro (`CutscenePart::FlagBase`, `Figure`, `Title`, `Subtitle`) instead of a data-driven cutscene director with dialogue, vector silhouettes, and pickup triggers.
6. **No live hot-reload exists for maps, cutscenes, or sprites.** `src/main.rs:367-412` loads all levels, sprites, and audio once during `Startup` with no reload watcher. Changing level geometry, cutscene timing, or sprite art requires restarting the binary.

---

## Goals

1. **Standalone reusable crate (`crates/platformer-core`):** Provide a zero-Broforce-dependency Bevy `0.20.1` library crate inside a Cargo workspace, directly consumable by external repositories (addresses Problem 1).
2. **Offline dependency hygiene:** Reuse the exact locked `bevy = { version = "=0.20.1", default-features = false, features = ["2d", "bevy_audio", "wav"] }` stack with a zero-dependency RFC 8259 JSON parser so zero external registry crates are added to `Cargo.lock` (addresses Problems 1, 3).
3. **Standard editor & PNG pipeline:** Load multi-room LDtk v1.5.3 (`.ldtk`) and Tiled JSON (`.tmj` + `.tsj`) maps into a unified `WorldMap` IR and decode PNG tilesets/spritesheets with pixel-crisp nearest filtering (addresses Problems 2, 3).
4. **Deterministic fixed-step cinematic-platformer physics:** Deliver `60 Hz` fixed-timestep swept-AABB collision (bit-identical for identical per-tick input sequences, with zero dropped edge inputs at 120/144 Hz) supporting thin-floor anti-tunneling, static & moving one-way decks, ladders, Flashback-style ledge grab & climb-up, coyote time, jump buffer, variable jump, ceiling-safe crouch/roll, and destructible tiles (addresses Problem 4).
5. **Reusable camera, interactions, and Flashback cutscene director:** Provide `SmoothFollow` + `RoomSnap` camera modes + `CameraShake`, a unified LDtk/Tiled entity & trigger contract (`Inventory`, `EntitySpriteRegistry`, `PickupItem`, `Switch`, `Door`, `Elevator`, `Teleporter`, `TriggerVolume`, `SceneAction`), and a `.cutscene.json` director supporting screen-locked letterbox bars, XY-only zoomed stage root, keyframed sprites, step-switched 2D vector polygons, crisp `Text2d` typewriter dialogue, fade, `hound`-validated PCM WAV SFX, and leak-free skip-lock (addresses Problem 5).
6. **Resilient live hot-reload:** Poll active maps (with `.tsj` dependencies), cutscenes, and PNGs with zero external crates, validating staged maps atomically (including closed doors) before swap, preserving world/inventory state, and surviving mid-write or invalid edits without crashing (addresses Problem 6).
7. **Playable Flashback showcase & zero `broforce-rs` regressions:** Ship an interactive 2-room Titan Station demo with original procedural PNGs/WAVs and offscreen screenshot hooks while keeping `broforce-rs` 100% green (`make check`, `make build`, `make verify-level`, all 307 tests) and sharing `sample_curve` and `CameraShake` (addresses Problems 1–6).

---

## Non-goals

- Porting `broforce-rs` terrain (`src/terrain.rs`), player movement (`src/player/`), doodads (`src/doodads.rs`), triggers (`src/triggers.rs`), or `.full` level parsing (`src/level.rs`) onto `platformer-core`.
- Adding external registry crates (`serde_json`, `notify`, `ldtk_rust`, `tiled`, `lyon`, `earcutr`) to `Cargo.lock`.
- Supporting Tiled XML maps (`.tmx`), Tiled XML tilesets (`.tsx`), image-collection tilesets, infinite chunked maps, base64/zlib/zstd compressed tile data, isometric/hexagonal/staggered projections, diagonal-flipped orthogonal tiles, non-`unspecified`/`bottomleft`/`center` tile-object alignments, or LDtk `externalLevels: true` (`.ldtkl`), `MultiWorlds` (`worlds[]`), offset collision `IntGrid` layers, or v0.x schemas.
- Building an in-engine GUI level or cutscene editor, skeletal/rotoscope IK animation, gamepad remapping UI, or multiplayer networking.
- Committing any copyrighted Flashback (1993) or Broforce assets.

---

## Workspace & Dependency Architecture

### Cargo Workspace Layout

The root `Cargo.toml` becomes a Cargo workspace (`resolver = "3"`, matching Rust edition 2024) while keeping `[package] name = "broforce-rs"` at the root so existing paths (`assets/local/`, `target/release/broforce-rs`, `make run`, `make verify-level`) remain unchanged:

```text
broforce-rs/
  Cargo.toml                         # [workspace] + [workspace.dependencies] + [package] broforce-rs
  Cargo.lock                         # Adds only local platformer-core package + path edge; zero registry additions
  Makefile                           # fmt --all, clippy/test --workspace; adds `make demo` in P5
  assets/demos/flashback/            # Committed original procedural PNGs, WAVs, .ldtk, .tmj, .cutscene.json
  scripts/gen_flashback_demo_assets.py
  crates/platformer-core/
    Cargo.toml                       # edition = "2024", bevy = { workspace = true }
    src/
      lib.rs                         # PlatformerCorePlugin, CoreSystemSet, public re-exports
      json.rs                        # Strict zero-dep RFC 8259 JSON parser (exact i64 + f64, line:col errors)
      curve.rs                       # Keyframe, Easing, sample_curve, sample_eased_curve
      tilemap.rs                     # WorldMap, RoomBounds, TileMap, TileMapDirty, TileKind, TileLayer, TriggerEvent, SceneAction, parse_scene_action
      ldtk.rs                        # LDtk v1.5.3 (.ldtk) loader -> WorldMap
      tiled.rs                       # Tiled JSON (.tmj/.json + .tsj) loader -> WorldMap
      assets.rs                      # PNG decoder, PngAssetCache (ancestor-normalized, per-path fallback), SpriteSheet
      physics.rs                     # PhysicsClock (60 Hz), PlatformerBody, PhysicsConfig, PhysicsConfigOverride, MovingPlatforms, LedgeState
      camera.rs                      # CameraShake (P1) + CameraMode (SmoothFollow | RoomSnap), CameraRig (P3)
      interact.rs                    # EntitySpriteRegistry, PreservedWorldState, spawn_world_entities, Inventory, PickupItem, Interactable, TriggerVolume
      cutscene.rs                    # CutsceneDef, CutsceneInput, .cutscene.json parser, ear-clipper, hound-safe WAV validator, CutsceneDirector
      hot_reload.rs                  # Zero-dep Res<Time>-driven HotReloadWatcher + atomic door-aware map swap
    tests/
      integration.rs                 # Headless ECS integration tests (inline fixtures P1/P3/P4; demo parity P5)
    examples/
      flashback_demo.rs              # Playable 2-room Titan Station showcase with offscreen capture hooks
```

### Dependency & Bevy `0.20.1` Feature Verification

- Root `Cargo.toml` defines:
  ```toml
  [workspace]
  members = [".", "crates/platformer-core"]
  resolver = "3"

  [workspace.dependencies]
  bevy = { version = "=0.20.1", default-features = false, features = ["2d", "bevy_audio", "wav"] }
  ```
  Both `[package] broforce-rs` and `crates/platformer-core/Cargo.toml` depend on `bevy = { workspace = true }`.
- **Why `default-features = false` is mandatory:** In `bevy-0.20.1`, default features include `"audio"` which enables `"vorbis"` (`rodio/lewton`), pulling crates absent from `Cargo.lock`. Disabling defaults matches `Cargo.toml:7` exactly and enables `bevy_image` (`png`), `bevy_sprite`, `bevy_mesh`, `bevy_material`, `bevy_text` (`Text2d` + `default_font`), `bevy_window`, and `bevy_audio` (`wav`).
- **One-time offline lockfile update in P1:** After updating `Cargo.toml` and creating `crates/platformer-core/Cargo.toml`, run `cargo check --workspace --offline` once and verify `git diff <base-commit> -- Cargo.lock` adds ONLY the local `platformer-core` package and `broforce-rs -> platformer-core` edge (zero external registry diffs). Every subsequent command (`make check`, `make build`, `make demo`) runs with `--locked`.
- **Makefile updates:**
  - P1: `fmt` -> `cargo fmt --all`, `check` -> `cargo fmt --all --check` + `cargo clippy --workspace --locked --all-targets -- -D warnings` + `cargo test --workspace --locked`, `test` -> `cargo test --workspace --locked`.
  - P5 (when `examples/flashback_demo.rs` is added): add `.PHONY` target `demo`:
    ```makefile
    demo: ## Build release and launch the Flashback engine showcase demo
    	cargo run --locked --release -p platformer-core --example flashback_demo
    ```

### Minimal `broforce-rs` Integration

- Root `Cargo.toml` adds `platformer-core = { path = "crates/platformer-core" }`.
- `src/vfx.rs:173-200` (doc comment, `#[derive(Resource, Default, Debug, Clone)]`, `pub struct CameraShake`, and `impl CameraShake`) is replaced by `pub use platformer_core::camera::CameraShake;`. `platformer_core::camera::CameraShake` preserves `#[derive(Resource, Default, Debug, Clone)]`, the exact public fields (`trauma: f32`, `timer: f32`, `last_offset: Vec2`), and the exact `add` / `step` formulas (`clamp(0.0, 1.35)`, `(trauma * trauma) * 7.5`, `(timer * 73.0).sin()`, `(timer * 97.0 + 1.3).cos()`, decay `2.6 * dt`).
- `src/cutscene.rs:72-89` (doc comment and `fn sample_curve`) is replaced by `use platformer_core::curve::sample_curve;`.

### Plugin System Schedule & Headless ECS Safety

`PlatformerCorePlugin` grows incrementally across phases so every phase builds and passes `make check` independently:

- **P1:** initializes `Time` (idempotent alongside `TimePlugin`; headless tests advance via `time.advance_by(dt)`), `TileMapDirty`, `CameraShake`, `PngAssetCache`.
- **P2 adds:** `PhysicsConfig`, `PhysicsClock`, `MovingPlatforms`, and `CoreSystemSet::{Input, Physics}` (`step_fixed_simulation -> sync_tilemap_visuals`).
- **P3 adds:** `EntitySpriteRegistry`, `Inventory`, `CameraRig`, `CutsceneLibrary`, `CutsceneDirector`, `CutsceneInput`, all `Messages` (`PickupEvent`, `DoorLockedEvent`, `PlayCutsceneEvent`, `CutsceneFinishedEvent`, `SceneActionEvent`), and `CoreSystemSet::{Interact, Cutscene, Camera}` (plus fixed-step `Elevator` advancement inside `step_fixed_simulation`).
- **P4 adds:** `HotReloadWatcher`, `ReloadEvent`, and `CoreSystemSet::HotReload` (`poll_hot_reload`).

Full P4+ `Update` chain:

```text
CoreSystemSet::HotReload  (poll_hot_reload)
       │
       ▼
CoreSystemSet::Input      (game-defined input writers populate MoveInput / CutsceneInput)
       │
       ▼
CoreSystemSet::Interact   (update_pickups -> update_interactables [switches/doors/teleporters]
       │                   -> update_trigger_volumes -> dispatch_scene_actions
       │                   [all skipped while CutsceneDirector::is_active()];
       │                   clears MoveInput.interact_just_pressed at end of Interact)
       ▼
CoreSystemSet::Cutscene   (start_cutscene_director -> update_cutscene_director)
       │
       ▼
CoreSystemSet::Physics    (step_fixed_simulation [60 Hz accumulator: advances Elevators +
       │                   publishes MovingPlatforms + carries riders + steps PlatformerBodies;
       │                   skipped while CutsceneDirector::is_active() || ended_this_frame]
       │                   -> sync_tilemap_visuals)
       ▼
CoreSystemSet::Camera     (update_platformer_camera)
```

- **Single authoritative map resource:** `WorldMap` (holding `pub tilemap: TileMap`) is the sole map resource (`Option<ResMut<WorldMap>>` / `Option<Res<WorldMap>>`). There is NO separate duplicate `TileMap` resource. Systems return early cleanly when `WorldMap` is absent.
- **Headless ECS safety:** Every Bevy render/audio/input resource (`Assets<Image>`, `Assets<Mesh>`, `Assets<ColorMaterial>`, `Assets<AudioSource>`, `ButtonInput<KeyCode>`) is accessed via `Option<Res<...>>` / `Option<ResMut<...>>`. Thus `App::new().add_plugins(PlatformerCorePlugin)` runs `app.update()` headlessly with zero panics even before any map is loaded.
- **Bevy `0.20.1` Resource/Component rule:** Because `Resource: Component` in Bevy `0.20.1`, NO engine type doubles as both a `Resource` and an entity `Component`; per-entity overrides use dedicated wrapper components (e.g. `PhysicsConfigOverride(pub PhysicsConfig)`).

---

## Map Schema, LDtk & Tiled Loaders

### Coordinate System & `WorldMap` IR (`tilemap.rs`)

- World space is **Y-up** in pixels with origin `(0, 0)` at the bottom-left of the normalized world bounding box (`(min_world_x, min_world_y)` shifted to `(0, 0)`).
- Tile `(col, row)` (`row = 0` at bottom) spans `[col * ts, (col + 1) * ts] × [row * ts, (row + 1) * ts]`, with center `((col + 0.5) * ts, (row + 0.5) * ts)` and solid top `(row + 1) * ts`.
- Editor Y-down coordinates convert via `world_x = editor_x - min_world_x`, `world_y = world_height_px - (editor_y - min_world_y)`. For an editor top-left rect `(x, y, w, h)`: `min = (wx, world_h - wy - h)`, `max = (wx + w, world_h - wy)`.
- **Deterministic Z bands & `f32` precision:**
  - Map tile layers live in `[-200.0, 120.0)` with `Z_LAYER_STEP = 10.0` (capped at `MAX_VISUAL_LAYERS = 32`; `z_order = -200.0 + layer_idx as f32 * 10.0`), world entities/player in `[200.0, 300.0)`, HUD in `[400.0, 450.0)`, and cutscene overlays in `[500.0, 595.0]`.
  - Allocation guard caps `width.checked_mul(height) <= MAX_MAP_CELLS` (`262_144`, e.g. `512 × 512`), `layers.len() <= 32`, and visual tiles per layer `<= 65_536` (`MapLoadError::InvalidDimensions`). Within each layer, tile `i` gets `z = layer.z_order + (i as f32) * 1e-4` (span `<= 6.55 < 10.0`; at `|z| <= 200.0`, `f32` ULP `<= 1.53e-5 < 1e-4`, so every tile Z is strictly distinct).

Core IR types in `tilemap.rs` (all defined in **P1**):

- `TileKind`: `Empty | Solid | OneWay | Ladder | Hazard | Destructible { hp: i32, max_hp: i32 }`
- `TileMap`: `width: usize`, `height: usize`, `tile_size: f32`, `cells: Vec<TileKind>` (row-major `row * width + col`), plus `get`, `set`, `is_solid`, `is_one_way`, `is_ladder`, `is_hazard`, `world_to_cell`, `cell_bounds`, `world_size`.
- `TileMapDirty` resource: `pub destroyed_cells: Vec<UVec2>`.
- `MapTileVisual` component: `pub col: usize`, `pub row: usize`, `pub collision_synced: bool`.
- `RoomBounds`: `id: String`, `min: Vec2`, `max: Vec2`.
- `TilesetRef`: `id: String`, `rel_path: PathBuf`, `tile_size: UVec2`, `columns: u32`, `tile_count: u32`, `margin: u32`, `spacing: u32`, `image_size: UVec2`.
- `VisualTile`: `col: usize`, `row: usize`, `world_pos: Vec2`, `tileset_id: String`, `src_px: UVec2`, `src_size: UVec2`, `flip_x: bool`, `flip_y: bool`, `alpha: f32` (default `1.0`).
- `TileLayer`: `name: String`, `z_order: f32`, `opacity: f32` (default `1.0`), `collision_synced: bool`, `tiles: Vec<VisualTile>`.
- `FieldValue`: `Int(i64) | Float(f64) | Bool(bool) | String(String) | Point(Vec2) | Array(Vec<FieldValue>)`.
- `EntitySpawn`: `id: String`, `kind: String`, `pos: Vec2` (bottom-center), `size: Vec2`, `fields: HashMap<String, FieldValue>`.
- `TriggerEvent`: `OnEnter | OnInteract | OnItemPickup(String)` + `parse_trigger_event(&str) -> Option<TriggerEvent>`.
- `CameraModePreset`: `RoomSnap { transition_secs: f32 } | SmoothFollow` (lightweight P1 enum converted to `CameraMode` in P3 so `tilemap.rs` stays acyclic!).
- `SceneAction`: `PlayCutscene(String) | OpenDoor(String) | CloseDoor(String) | ToggleTarget(String) | ActivateElevator(String) | GiveItem(String) | CameraShake(f32) | SetCameraMode(CameraModePreset) | Custom { name: String, payload: String }` + `parse_scene_action(&str) -> Option<SceneAction>`.
- `TriggerZone`: `id: String`, `min: Vec2`, `max: Vec2`, `event: TriggerEvent`, `actions: Vec<SceneAction>`, `once: bool`.
- `WorldMap` (`#[derive(Resource, Clone, Debug)]`): `tile_size: f32`, `tilemap: TileMap`, `rooms: Vec<RoomBounds>`, `layers: Vec<TileLayer>`, `tilesets: Vec<TilesetRef>`, `entities: Vec<EntitySpawn>`, `triggers: Vec<TriggerZone>`, `source_dir: PathBuf`, `dependencies: Vec<PathBuf>`.
- `pub fn spawn_tilemap_visuals(commands: &mut Commands, world_map: &WorldMap, png_cache: &mut PngAssetCache, images: &mut Assets<Image>)` spawns `MapTileVisual` sprites applying `layer.opacity * tile.alpha` and unique per-layer Z.

### Strict Zero-Dep JSON Parser (`json.rs`)

- Recursive-descent RFC 8259 parser returning `Result<JsonValue, JsonError>` (`{ line, col, message }`).
- `JsonNumber` is `Int(i64) | Float(f64)`: integer tokens without `.`/`e`/`E` parse as exact `i64` first (preserving `9007199254740993`), falling back to finite `f64`; non-finite numbers fail with `JsonError`.
- Objects use `BTreeMap<String, JsonValue>` (last-key-wins on duplicate keys); supports `\uXXXX` + UTF-16 surrogate pairs; rejects trailing tokens and nesting depth > 128.

### LDtk v1.5.3 Loader (`ldtk.rs`)

```rust
#[derive(Debug, Clone)]
pub struct LdtkMapping {
    pub by_value: HashMap<i64, TileKind>,         // Default: EMPTY (explicit user overrides only!)
    pub by_identifier: HashMap<String, TileKind>, // Default: solid/oneway/ladder/hazard/destructible
}
pub fn load_ldtk(path: &Path, mapping: &LdtkMapping) -> Result<WorldMap, MapLoadError>;
```

- Validates `jsonVersion` starts with `"1."`, `externalLevels != true`, `worlds` is absent/empty (`UnsupportedFeature("multi_worlds")`), and `levels[]` is non-empty (`InvalidDimensions`).
- **World `tile_size`:** From `defaultGridSize` (fallback: first `IntGrid.__gridSize`); rejects `<= 0` or level `pxWid`/`pxHei` not divisible by `tile_size`.
- **Multi-room layouts & `RoomBounds.id`:** Supports `"Free"`/`"GridVania"` (`worldX`, `worldY`), `"LinearHorizontal"`, and `"LinearVertical"`, normalized by `(min_x, min_y)`. Each level produces `RoomBounds { id: level.identifier, min, max }`.
- **Tilesets:** Reads `defs.tilesets[]`; skips internal icon tilesets where `relPath` is `null` or empty.
- **Cross-room layer merging & visibility:** Visual layers merge across `levels[]` by reversed `defs.layers[]` order (capped at `<= 32` visual layers). Hidden visual layers (`visible == false`) are skipped from `WorldMap.layers` while hidden `IntGrid` layers still populate collision! Preserves layer `__opacity` (`layer.opacity`) and per-tile `a` (`tile.alpha`).
- **Collision (`IntGrid`):** Validates `__gridSize == world.tile_size`, `__pxTotalOffsetX == 0 && __pxTotalOffsetY == 0` (`UnsupportedFeature("offset_collision_layer")`), and `intGridCsv.len() == __cWid * __cHei`. Multiple `IntGrid` layers merge back-to-front with non-zero-wins (`0` never overwrites non-`Empty`). Priority order for non-zero values: (1) explicit `mapping.by_value` override (empty by default!), (2) case-insensitive `intGridValues[].identifier` in `mapping.by_identifier`, (3) built-in numeric fallback (`1=Solid, 2=OneWay, 3=Ladder, 4=Hazard, 5=Destructible(3)`), (4) `Empty` + `warn!`. If visible and `autoLayerTiles` is non-empty with valid `__tilesetDefUid`, emits visual tiles with `collision_synced = true`.
- **Visual `Tiles`/`AutoLayer`:** Reads `px`, `src`, `f`, `a`, `__tilesetDefUid`, adding `__pxTotalOffsetX`/`Y`; sets `collision_synced = true` if layer name is `"Foreground"`/`"Destructible"` (case-insensitive) OR linked via `autoSourceLayerDefUid` with matching grid & zero offset.
- **Entities (`entityInstances`) & `fieldInstances[]`:** Applies `__pxTotalOffsetX`/`Y` to both entity `px` and `Point`/`Array<Point>` coordinates (`bc_x = level_x + ox + px[0] + (0.5 - pivot[0]) * w - min_x`, `bc_y = world_h - (level_y + oy + px[1] + (1.0 - pivot[1]) * h - min_y)`). Decodes `fieldInstances[]` by `__type`:
  - `"__value": null` -> omitted from `EntitySpawn.fields`.
  - `"Int"` -> `FieldValue::Int(i64)`, `"Float"` -> `FieldValue::Float(f64)` (coercing whole JSON numbers like `60` to `60.0`!), `"Bool"` -> `FieldValue::Bool`, `"String"`/`"LocalEnum.*"` -> `FieldValue::String`, `"Point"` -> `FieldValue::Point` (grid-to-world converted), `"Array<T>"` -> `FieldValue::Array(...)`; unsupported types (`EntityRef`, `Tile`, `Color`) log `warn!` and skip.
  - **Routing (identical to Tiled):** `"Trigger"` / `"TriggerVolume"` -> `WorldMap.triggers` ONLY (never `WorldMap.entities`); all other entities -> `WorldMap.entities`. Validates uniqueness of ALL **final normalized IDs** across entities and triggers (`MapLoadError::DuplicateEntityId`).

### Tiled JSON Loader (`tiled.rs`)

```rust
#[derive(Debug, Clone)]
pub struct TiledMapping {
    pub by_local_id: HashMap<u32, TileKind>, // Default: EMPTY (explicit user overrides only!)
    pub by_class: HashMap<String, TileKind>, // Default: solid/oneway/ladder/hazard/destructible
}
pub fn load_tiled(path: &Path, mapping: &TiledMapping) -> Result<WorldMap, MapLoadError>;
```

- Validates `orientation == "orthogonal"`, `infinite != true`, `tilewidth == tileheight > 0`, integer-array `data[]` (`UnsupportedFeature("compressed_tile_data")` on base64).
- **Tilesets:** Supports embedded + external `.tsj`/`.json` (recorded in `WorldMap.dependencies`; `.tsx` -> `UnsupportedFeature("tsx_xml_tileset")`; `columns == 0` or missing `image` -> `UnsupportedFeature("image_collection_tileset")`). Resolves `.tsj` image paths relative to the `.tsj` parent dir. `src_px` applies `margin` and `spacing`.
- **Recursive `group` traversal:** Accumulates `(offsetx, offsety)`, effective `visible = parent_visible && layer.visible`, and effective `opacity = parent_opacity * layer.opacity` across nested `type == "group"` layers onto child `tilelayer`s and `objectgroup`s! `type == "imagelayer"` logs `warn!` and skips.
- **Tile layers:** Validates `data.len() == width * height`, parses entries as `u32`, masks raw ID with **`0x0FFF_FFFF`**, rejects diagonal `0x2000_0000` (`UnsupportedFeature("diagonal_tile_flip")`), resolves tileset per tile via max `firstgid <= raw_gid` (`local_id < tile_count`). Collision layers (`"Collision"` or `collision == true`) reject non-zero offset (`UnsupportedFeature("offset_collision_layer")`), process even if hidden, and merge non-zero-wins in priority order: (1) explicit `mapping.by_local_id` (empty by default!), (2) 0-based tileset `tiles[].id` `class`/`type` in `mapping.by_class`, (3) built-in 0-based numeric fallback (`0=Solid..4=Destructible(3)`), (4) `Empty` + `warn!`. Visible visual layers (capped at `<= 32`) emit `TileLayer` with effective `opacity`.
- **Object groups:** Applies accumulated `(ox, oy)`.
  - Rectangles: editor top-left `(ex, ey) = (x + ox, y + oy)`, world `bc = (ex + w/2, world_h - (ey + h))`.
  - Tile objects (`"gid"` present, masked with `0x0FFF_FFFF`): `"unspecified"`/`"bottomleft"` -> editor top-left `(ex, ey - h)`, world `bc = (ex + w/2, world_h - ey)`; `"center"` -> editor top-left `(ex - w/2, ey - h/2)`, world `bc = (ex, world_h - (ey + h/2))`; other alignments -> `UnsupportedFeature("unsupported_object_alignment")`.
  - Point objects: `size = ZERO`, `bc = (ex, world_h - ey)`.
  - Polyline objects: each vertex `(ex + pt.x, world_h - (ey + pt.y))` stored in `fields["waypoints"] = FieldValue::Array(Point)`.
  - Property typing & normalization: honors Tiled `type` (`"float"` coerces whole numbers to `FieldValue::Float`, `"int"` -> `Int`, `"bool"` -> `Bool`, `"string"` -> `String`). Normalizes `"waypoints"` (`"x1,y1;x2,y2"` -> Y-up `Array(Point)`), `"dest"` (`"x,y"` -> Y-up `Point`), and **`"targets"`** (`"a;b"` -> `Array(String)`, skipping empty segments) directly inside `tiled.rs` so LDtk and Tiled produce identical `EntitySpawn.fields`!
  - **Routing (identical to LDtk):** `"Room"` -> `WorldMap.rooms` ONLY (fallback `"default"` full-map room); `"Trigger"`/`"TriggerVolume"` -> `WorldMap.triggers` ONLY; all other objects -> `WorldMap.entities`. Validates uniqueness of ALL **final normalized IDs** (`MapLoadError::DuplicateEntityId`).

### Entity, Trigger & `SceneAction` Contract (`interact.rs`, P3)

`EntitySpriteRegistry` (`Resource`) maps `(kind, Option<sub_key>) -> EntitySpriteSpec { path, rect, size, anchor }`.
`PreservedWorldState` (`#[derive(Default, Debug, Clone)]`, defined in `interact.rs` P3) holds `doors: HashMap<String, bool>`, `switches: HashMap<String, bool>`, `triggers: HashMap<String, bool>`, and `elevators: HashMap<String, PreservedElevator { active: bool, current: usize, direction: i8, pos: Vec2 }>`.
`spawn_world_entities(&mut commands, &mut world_map, sprites, images, png_cache, &inventory, &preserved)` spawns all entities/triggers from `world_map` (one `TriggerVolume` per `world_map.triggers` entry). Stable ID rule: explicit non-empty `"id"` field -> else LDtk `iid` / Tiled `format!("obj_{}", obj.id)`.

| `kind` | Fields | Defaults | Spawned Component / Effect |
| --- | --- | --- | --- |
| `PlayerSpawn` | none | `pos` | Initial spawn & hot-reload fallback |
| `Pickup` | `item_id` (req), `label`, `cutscene`, `require_interact` | `label = item_id`, `cutscene = None`, `require_interact = false` | `PickupItem` (skipped if `inventory.contains(item_id)`) |
| `Switch` | `targets` (`Array<String>`), `one_shot`, `radius`, `prompt` | `targets = []`, `one_shot = false`, `radius = 24.0`, `prompt = "USE"` | `Interactable { kind: Switch }` |
| `Door` | `required_item`, `open`, `manual_open`, `radius`, `prompt` | `required_item = None`, `open = false`, `manual_open = true`, `radius = 24.0`, `prompt = "OPEN"` | `Interactable { kind: Door { .., pending_close: false } }`; derives `cells` from AABB, saves original `TileKind`, stamps `Solid` when `!open` |
| `Elevator` | `waypoints` (`Array<Point>`), `deck_w`/`deck_h`, `speed`, `active`, `wait_secs`, `mode` (`ping_pong`/`loop`/`once`) | `waypoints = [center]`, `deck = (ts*2, 8)` if `size == 0`, `speed = 60`, `active = true`, `wait_secs = 0.6`, `mode = PingPong`, `current = 1` (or `0`), `direction = 1` | Standalone `Elevator` component (NOT directly player-interactable; controlled via `Switch`/triggers/`SceneAction`) so standing on an elevator never steals `interact_just_pressed` from adjacent switches/doors! |
| `Teleporter` | `dest` (`Point`), `required_item`, `radius`, `prompt` | `dest = pos`, `required_item = None`, `radius = 24.0`, `prompt = "TELEPORT"` | `Interactable { kind: Teleporter }` |
| `Trigger` / `TriggerVolume` (`WorldMap.triggers` ONLY) | `event`, `actions`, `once` | `event = OnEnter`, `actions = []`, `once = true` | `TriggerVolume` |

- Nearest eligible `Interactable` (`Switch`, `Door { manual_open: true }`, `Teleporter`) within `radius` wins `interact_just_pressed` (tie-broken lexicographically by `id`).
- `SceneAction` grammar: `play_cutscene:<id>`, `open_door:<id>`, `close_door:<id>`, `toggle:<id>`, `activate_elevator:<id>`, `give_item:<item_id>`, `shake:<f32>`, `camera_mode:room[:<secs>]`, `camera_mode:smooth`, `custom:<name>:<payload>`.

### PNG Asset & Tileset Loader (`assets.rs`)

- Synchronous PNG decode via `bevy::image::Image::from_buffer(..., ImageSampler::nearest(), RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD)`.
- **macOS-safe path normalization:** `normalize_asset_path` canonicalizes the longest existing ancestor directory + remaining components so `/var/...` and `/private/var/...` match before and after file creation.
- **Per-path fallback handle:** Missing/corrupt PNGs allocate a dedicated 2×2 magenta `Handle<Image>` per path (`warn!`); `reload_png` updates via `if let Some(mut img) = images.get_mut(&handle) { *img = decoded; }`, preserving the handle and updating `CachedImage.size`.

---

## Deterministic Physics & Ledge-Grab State Machine

### Data Types (`physics.rs`, P2)

- `PhysicsClock` resource: `fixed_dt: 1.0 / 60.0`, `accumulator: f32`, `max_substeps: 6`.
- `MovingPlatforms` resource: `platforms: Vec<MovingPlatform { id, min_x, max_x, prev_top_y, cur_top_y, delta }>`. In P2 unit tests, populated directly; in P3+, updated inside every `60 Hz` substep for **all** `Elevator`s (including `active == false` with `delta = ZERO`, `prev_top_y = cur_top_y`).
- `PhysicsConfig` (`Resource` ONLY) + `#[derive(Component, Clone, Debug)] pub struct PhysicsConfigOverride(pub PhysicsConfig);` (`override_cfg.map_or(&*global_cfg, |o| &o.0)`):
  - `gravity: 780.0`, `max_fall_speed: 340.0`, `run_speed: 115.0`, `crouch_speed: 55.0`, `ground_accel: 900.0`, `ground_decel: 1100.0`, `air_accel: 520.0`, `jump_velocity: 215.0` (apex `29.6 px` -> `hand_y = 51.6 px` at `vel.y = 0`, catching a 3-tile `48 px` ledge cleanly at apex), `jump_cut_multiplier: 0.48`, `coyote_time: 0.10`, `jump_buffer_time: 0.10`, `drop_through_time: 0.18`, `ladder_speed: 85.0`, `ladder_top_hop: 90.0`, `roll_speed: 155.0`, `roll_duration: 0.32`, `ledge_grab_enabled: true`, `hand_offset_y: 22.0`, `ledge_probe_x: 3.0`, `ledge_reach_below: 6.0`, `ledge_reach_above: 4.0`, `ledge_hang_offset: (6.0, 22.0)`, `ledge_target_inset_x: 7.0`, `ledge_climb_duration: 0.34`, `ledge_kick_velocity: (120.0, 210.0)`.
- `PlatformerBody` component: `pos`, `visual_offset`, `vel`, `facing`, `standing_half` `(5.5, 13.0)`, `crouch_half` `(5.5, 7.0)`, `grounded`, `on_moving_platform: Option<String>`, `on_ladder`, `crouching`, `rolling`, `roll_timer`, `coyote_timer`, `jump_buffer_timer`, `jump_cut_applied`, `drop_through_timer`, `ledge_cooldown`, `ledge: LedgeState`, plus `pending_jump`, `pending_up`, `pending_roll`.
- `MoveInput` component (written in `CoreSystemSet::Input`): `move_x`, `move_y`, `up_just_pressed`, `jump_held`, `jump_just_pressed`, `roll_just_pressed`, `interact_just_pressed`.
- `MoveResult` component: `hit_x`, `hit_y`, `landed`, `jumped`, `grabbed_ledge`, `climbed_ledge`, `touched_hazard`.

### Fixed-Step Execution, Input Latching & Movement Rules

1. **Unconditional `MoveResult` reset & high-Hz latching:** At the top of `step_fixed_simulation`, unconditionally reset `*result = MoveResult::default()` for every `PlatformerBody` (including `substeps == 0` and cutscene-paused frames so per-frame listeners never double-fire!).
   - If `CutsceneDirector.is_active() || CutsceneDirector.ended_this_frame`: do NOT advance `clock.accumulator`; clear `input.{jump_just_pressed, up_just_pressed, roll_just_pressed}`, clear `body.{pending_jump, pending_up, pending_roll}`, set `body.jump_buffer_timer = 0.0`, and return.
   - Otherwise: latch `body.pending_jump |= input.jump_just_pressed` (and `up`/`roll`), immediately clear `input.{jump_just_pressed, up_just_pressed, roll_just_pressed}`, advance `clock.accumulator += dt.min(0.1)`, execute `substeps = (accumulator / fixed_dt).floor().min(max_substeps)`, consume and clear `pending_*` on substep `0`, OR-combine `MoveResult` across executed substeps, and always sync `Transform = body.pos + body.visual_offset`.
   - **Determinism contract:** Given an identical per-tick input sequence, `step_body` produces bit-identical trajectories regardless of render FPS, and 0-substep frames at 120/144 Hz never drop edge inputs.
2. **Swept anti-tunneling:** Each `60 Hz` substep subdivides displacement into chunks `<= tile_size * 0.4` (X then Y) with `SKIN = 0.05` px.
3. **Jump polish:** Leaving ground without jumping sets `coyote_timer`; `pending_jump` sets `jump_buffer_timer`; jump triggers on `jump_buffer_timer > 0 && (grounded || coyote_timer > 0)` (when not dropping through); releasing `jump_held` while `vel.y > 0 && !jump_cut_applied` scales `vel.y *= jump_cut_multiplier` once.
4. **Unified `OneWay` & `MovingPlatforms` + drop-through:** Pressing `move_y < -0.5 && pending_jump` while standing on a static `OneWay`, ladder top, OR `MovingPlatform` sets `drop_through_timer = cfg.drop_through_time` (instead of jumping) and detaches from the deck. While `drop_through_timer <= 0.0`, downward sweeps catch static `OneWay`/ladder-tops (`prev_feet_y >= tile_top - 4.0 && next_feet_y <= tile_top`) and `MovingPlatforms` (`prev_feet_y >= platform.prev_top_y - 4.0 && next_feet_y <= platform.cur_top_y`, setting `grounded = true`, `on_moving_platform = Some(id)`).
5. **Ladders (explicit state transitions):**
   - **Enter:** (a) overlapping a `Ladder` cell at chest `(pos.x, pos.y + standing_half.y)` with `move_y > 0.5`, OR (b) standing on top of a `Ladder` cell `(col, r)` (where `(col, r+1)` is not a ladder) with `move_y < -0.5` -> sets `on_ladder = true`, `drop_through_timer = cfg.drop_through_time`, `crouching = false`, `rolling = false`, `vel = ZERO`.
   - **Climb:** zero gravity; smoothly pulls `pos.x` toward ladder column center `(col + 0.5) * ts` at `120 px/s`; `vel.y = move_y * cfg.ladder_speed`; resolved against solid tiles.
   - **Exit:** (a) `pending_jump` -> `on_ladder = false`, normal jump `vel.y = cfg.jump_velocity`; (b) reaching ground while pressing `Down` -> `on_ladder = false`, `grounded = true`; (c) climbing past top (`!is_ladder` at chest while `move_y > 0.5`) -> snaps feet onto top of ladder cell, `on_ladder = false`, applies `vel.y = cfg.ladder_top_hop` (if `> 0`, else `grounded = true`).
6. **Crouch & roll (explicit state transitions):**
   - **Crouch:** on ground and `!on_ladder`, `move_y < -0.5` sets `crouching = true` (`active_half = crouch_half`, horizontal speed capped at `cfg.crouch_speed`). Releasing `Down` checks `standing_half` clearance against solid tiles; stays `crouching = true` if headroom is blocked.
   - **Roll:** on ground and `!on_ladder` and `!rolling`, `pending_roll` sets `rolling = true`, `roll_timer = cfg.roll_duration`, `vel.x = facing * cfg.roll_speed`, `active_half = crouch_half` (allowed while already crouched under a low ceiling). Priority: `pending_jump` (when standing headroom is clear) cancels crouch/roll into jump; otherwise roll runs until `roll_timer <= 0`, then transitions to standing if `standing_half` is clear else remains `crouching = true`.
7. **Hazards & destructible tiles:** `TileKind::Hazard` is non-solid pass-through setting `MoveResult.touched_hazard = true`. `damage_tile(tilemap, dirty, col, row, damage)` records destroyed cells in `dirty.destroyed_cells`; `sync_tilemap_visuals` despawns matching `MapTileVisual { collision_synced: true }` entities while preserving background tiles.

### Ledge Grab & Climb-Up State Machine

- **Detection (`LedgeState::None`, airborne, `vel.y <= 40.0`, `move_y >= 0.0`, `ledge_cooldown <= 0.0`):**
  - `wall_col = world_to_cell_x(pos.x + facing * (standing_half.x + cfg.ledge_probe_x))`, `hand_y = pos.y + cfg.hand_offset_y`.
  - Candidate solid/destructible `(wall_col, r)` requires: `ledge_top = (r + 1) * ts` in `[hand_y - reach_below, hand_y + reach_above]`, BOTH `(wall_col, r + 1)` AND `(wall_col - facing, r + 1)` non-solid, AND **`hang_pos` AABB with `standing_half` completely clear of all solid/destructible tiles**. Pick highest matching `r`.
  - `corner = (if facing > 0 { wall_col * ts } else { (wall_col + 1) * ts }, ledge_top)`, `hang_pos = (corner.x - facing * hang_offset.x, corner.y - hang_offset.y)`, `target = (corner.x + facing * target_inset_x, corner.y)`.
- **Hanging (`active_half = standing_half`) strict priority:**
  1. Support `(wall_col, r)` no longer solid -> `LedgeState::None`.
  2. `move_y < -0.5` -> `LedgeState::None`, `ledge_cooldown = 0.22`.
  3. `move_x * facing < -0.5 && pending_jump` -> kick-off jump (`facing = -facing`, `vel = (facing * kick.x, kick.y)`, `ledge_cooldown = 0.22`).
  4. `pending_up || pending_jump` -> continuous swept clearance with `crouch_half`: Segment 1 union AABB `[hang_pos.x ± crouch_half.x] × [hang_pos.y, target.y + 2*crouch_half.y]` AND Segment 2 union AABB `[min..max ± crouch_half.x] × [target.y, target.y + 2*crouch_half.y]` must contain zero solid/destructible cells; destination `target` picks `standing_half` (`end_crouched = false`) else `crouch_half` (`end_crouched = true`).
- **Climbing (`active_half = crouch_half`):** tracks `last_safe_pos = pos`. `0..60%` pulls vertically, `60..100%` steps horizontally. If support disappears or a solid cell overlaps `crouch_half` mid-climb, restores `pos = last_safe_pos` and aborts to `LedgeState::None`. At `100%`, **re-checks** `standing_half` vs `crouch_half` clearance at `target` (updating `end_crouched` live if a ceiling appeared mid-climb; if even `crouch_half` is blocked, restores `last_safe_pos` and drops to `LedgeState::None`).

---

## Camera, Interactions & Flashback Cutscene Director

### Dual-Mode Camera (`camera.rs`)

- `CameraRig` resource: `mode: CameraMode`, `current_room`, `transition`, `fallback_viewport: (320, 192)`, `clamp_shake_to_room: false`, `settled_pos`.
- **Bevy `0.20.1` viewport resolution order:** (1) `ScalingMode::Fixed { width, height }` -> `Vec2::new(width, height) * ortho.scale`; (2) `ortho.area.size()` ONLY when `camera.logical_viewport_size().is_some() && ortho.area.size().min_element() > 2.5`; (3) `rig.fallback_viewport`.
- `CameraMode::SmoothFollow { deadzone, lookahead, smoothing }`: exponential damping clamped to world bounds.
- `CameraMode::RoomSnap { transition_secs }`: half-open room bounds `[min.x, max.x) × [min.y, max.y)` (inclusive on global max edges); holds `current_room` if outside all rooms; retargets smoothly from `settled_pos` mid-transition. Per-axis target inside a room: if `room_extent >= viewport_extent`, follow target clamped to `[room.min + vp/2, room.max - vp/2]`; if `room_extent < viewport_extent`, center on `(room.min + room.max) * 0.5`. Zero adjacent-room bleed holds strictly for settled rooms where `room_extent >= viewport_extent` and shake is zero (or `clamp_shake_to_room == true`); mid-pan transitions intentionally pan across the shared border, and undersized rooms (`< viewport`) naturally show surrounding space.
- `CameraShake`: exact resource shared with `broforce-rs` (`P1`).

### Inventory, Pickups, Interactables & Triggers (`interact.rs`, P3)

- `Inventory`, `PickupItem`, `Switch`, `Door` (`pending_close`, `manual_open`, original `TileKind` restore), `Teleporter`, `TriggerVolume` (`player_inside` edge detection), `dispatch_scene_actions`.
- Standalone `Elevator` component advances inside the `60 Hz` fixed loop (`step_fixed_simulation`): `ElevatorMode::{PingPong, Loop, Once}`, `direction`, `wait_timer`, ceiling-pin pause (if carrying a standing rider upward hits a solid ceiling, pauses `dpos = ZERO`), and always publishes `MovingPlatforms` even when `active == false`.

### Flashback-Style Data-Driven Cutscene Director (`cutscene.rs`, P3)

- `CutsceneLibrary` (`load_file`, `insert`); unknown IDs log `warn!` and no-op.
- `CutsceneInput` resource: `#[derive(Resource, Default, Debug)] pub struct CutsceneInput { pub skip_just_pressed: bool }` — written in `CoreSystemSet::Input` (or directly in headless tests) and cleared (`false`) at the end of `update_cutscene_director`.
- `CutsceneDirector` resource: `active: Option<ActiveCutscene { id, def, base_dir, elapsed, sfx_handles: Vec<Option<Handle<AudioSource>>>, sfx_fired: Vec<bool> }>`, `ended_this_frame: bool`.
  - `update_cutscene_director` resets `director.ended_this_frame = false` at entry every frame.
  - Immutable cloned `CutsceneDef` snapshot isolates playback from live hot-reload; duplicate `PlayCutsceneEvent` while active is ignored with `debug!`; starts cleanly even without `Camera2d` in headless tests.
  - Skip triggers when `elapsed >= def.skip_lock` AND (`cutscene_input.skip_just_pressed` OR `Option<Res<ButtonInput<KeyCode>>>` has `Space`/`Enter`/`Escape` just pressed).
  - **Single `finish_cutscene` exit path:** despawns all `CutsceneOverlay` AND `CutsceneSfxEntity` entities (immediately stopping active SFX on skip), clears `director.active = None`, sets `director.ended_this_frame = true`, and emits `CutsceneFinishedEvent { id, skipped }` once.
- **Screen-locked hierarchy & monotonic Z bands (children of `Camera2d`):**
  - `CutsceneBackdrop` (`z = 500.0`)
  - `CutsceneStageRoot` (`z = 505.0`): receives `camera_zoom` via **`Transform.scale = Vec3::new(zoom, zoom, 1.0)`**. All stage sprites and vector polygons are ordered by `(layer.z, layer_idx, prim_idx)` and assigned strictly monotonic local Z `seq as f32 * 0.01` (capped at `4,999` primitives -> world `z` strictly in `[505.0, 555.0)` with zero ties even when two layers share `z = 0`!).
  - `LetterboxTop` (`z = 570.0`), `LetterboxBottom` (`z = 571.0`), `BlackFade` (`z = 590.0`) — siblings outside `CutsceneStageRoot`.
  - `DialogueSpeaker` (`z = 580.0`) & `DialogueBody` (`z = 581.0`) — `FontSize::Px(32.0)` + `Transform.scale = Vec3::new(0.25, 0.25, 1.0)` + `TextBounds::from(Vec2::new((viewport_w - 20.0) * 4.0, (letterbox_h - 6.0) * 4.0))` + UTF-8 `.chars().take(n)`.
- **2D Vector Polygon Triangulator:** Step-switched frames (sorted by `t`, duplicate `t` last-wins), pre-triangulated on start. `triangulate_polygon` normalizes CW -> CCW and resets `failed_checks = 0` after every clipped ear, bailing out with `warn!` when `failed_checks >= remaining.len()`.
- **`hound 3.5.1`-safe PCM WAV validator (`validate_pcm_wav`):** Both `layers[].image` and `sfx[].path` resolve relative to the `.cutscene.json` parent dir. Before inserting `AudioSource { bytes }` (whose `decoder()` calls `.build().unwrap()` in Bevy `0.20.1`), `validate_pcm_wav` enforces every `hound 3.5.1` invariant:
  1. `RIFF` header + `WAVE` format tag within bounds;
  2. `fmt ` chunk precedes `data` chunk, with chunk size `16`, `18`, or `40`;
  3. `audio_format == 1` (PCM), `channels` in `1..=2`, `sample_rate` in `8000..=96000`, `bits_per_sample` in `{8, 16}`;
  4. `block_align == channels * (bits_per_sample / 8)` AND `byte_rate == sample_rate * block_align as u32`;
  5. any `fact` chunk before `data` has exact size `4`;
  6. `data` chunk has `data_offset + data_len <= bytes.len()`, `data_len > 0`, and `data_len % block_align as u32 == 0` (rejecting incomplete stereo frames!).
  Invalid WAVs log `warn!` and store `None` in `sfx_handles`.
- **Nested `.cutscene.json` fields:** Root (`id` req, `duration` req > 0, `skip_lock = 0.45`, `letterbox_height = 32`, `backdrop_color = [0,0,0,0.92]`, `camera_zoom = [[0,1]]`, `fade = [[0,0]]`, `layers = []`, `dialogue = []`, `sfx = []`); `sprite` (`image`/`size` req, `z = 0`, `x/y = [[0,0]]`, `alpha = [[0,1]]`); `vector` (`frames` req, `z = 0`, `x/y = [[0,0]]`); `dialogue` (`start`/`end`/`text` req, `speaker = ""`, `chars_per_sec = 32`); `sfx` (`t`/`path` req).

Concrete `.cutscene.json` example (`assets/demos/flashback/cutscenes/holocube_memory.cutscene.json`):

```json
{
  "id": "holocube_memory",
  "duration": 5.5,
  "skip_lock": 0.45,
  "letterbox_height": 34.0,
  "backdrop_color": [0.02, 0.05, 0.10, 0.94],
  "camera_zoom": [[0.0, 1.04], [2.5, 1.0], [5.5, 1.08]],
  "fade": [[0.0, 1.0], [0.35, 0.0], [5.0, 0.0], [5.5, 1.0]],
  "layers": [
    {
      "type": "sprite",
      "image": "../holocube_bg.png",
      "size": [320.0, 128.0],
      "z": 10.0,
      "x": [[0.0, 0.0]],
      "y": [[0.0, 4.0]],
      "alpha": [[0.0, 0.0], [0.4, 0.75], [5.0, 0.75], [5.5, 0.0]]
    },
    {
      "type": "vector",
      "z": 20.0,
      "frames": [
        {
          "t": 0.0,
          "polygons": [
            { "color": [0.10, 0.85, 0.95, 0.92], "points": [[-24, -36], [24, -36], [18, 20], [-18, 20]] },
            { "color": [0.65, 0.98, 1.00, 0.98], "points": [[-10, 22], [10, 22], [8, 42], [-8, 42]] }
          ]
        },
        {
          "t": 1.8,
          "polygons": [
            { "color": [0.15, 0.92, 1.00, 0.95], "points": [[-26, -36], [26, -36], [20, 22], [-20, 22]] },
            { "color": [0.80, 1.00, 1.00, 1.00], "points": [[-11, 24], [11, 24], [9, 44], [-9, 44]] }
          ]
        }
      ]
    }
  ],
  "dialogue": [
    { "start": 0.4, "end": 2.3, "speaker": "HOLOCUBE", "text": "CONRAD... YOUR MEMORY WAS WIPED.", "chars_per_sec": 34.0 },
    { "start": 2.5, "end": 5.0, "speaker": "HOLOCUBE", "text": "FIND THE KEYCARD AND REACH THE SECTOR 2 ELEVATOR.", "chars_per_sec": 34.0 }
  ],
  "sfx": [
    { "t": 0.15, "path": "../sfx/holocube_chime.wav" }
  ]
}
```

---

## Live Hot-Reload Pipeline

`HotReloadWatcher` (`hot_reload.rs`, P4) polls via `Res<Time>` (`poll_interval = 0.25 s`) plus `poll_now()` (forces FNV-1a content hash). `WatchKind::Map` stores `{ path, format: MapLoaderConfig (Ldtk(LdtkMapping) | Tiled(TiledMapping)), dependencies: Vec<PathBuf> }`:

```text
  Every poll_interval (Res<Time>) or poll_now()
         │
         ▼
  Check (mtime, byte_len) [and FNV-1a content hash on change or poll_now()]:
    • WatchKind::Map { path, format, dependencies }   (.ldtk / .tmj + .tsj)
    • WatchKind::Cutscene { id, path }                (.cutscene.json)
    • WatchKind::Image(PathBuf)                       (.png)
         │
         ├── temporarily missing (atomic-save gap) ──► keep live state; retry next tick
         ├── unchanged ──────────────────────────────► skip
         └── changed ───► read & parse into staging object
                              │
                              ├── Err(err) ──► warn!; keep last-good live state
                              └── Ok(staged)
                                     ├─► Image:    reload_png() via Assets<Image>::get_mut
                                     ├─► Cutscene: swap CutsceneDef in CutsceneLibrary
                                     └─► Map (atomic door-aware staged commit):
                                           1. Snapshot PreservedWorldState by stable entity id
                                              (Door.open, Switch.toggled, Trigger.fired,
                                               Elevator active/current/direction/pos; Inventory intact).
                                              Clamp preserved Elevator.current to new waypoints.len()-1
                                              (resetting pos = waypoints[0] if waypoints shrank/changed).
                                              Note: destructible TileMap HP resets to edited terrain.
                                           2. Build preview TileMap = staged.tilemap WITH final closed
                                              Door cells (respecting PreservedWorldState.doors) stamped
                                              Solid, then pre-validate EVERY PlatformerBody AABB against
                                              preview TileMap (keep pos -> nearest clear cell within
                                              4 tiles -> clear PlayerSpawn).
                                              If ANY body has no valid placement, ABORT reload with
                                              warn! and keep previous live map untouched!
                                           3. Commit: refresh WatchKind::Map.dependencies from
                                              staged.dependencies, swap WorldMap, clear TileMapDirty
                                              and stale MovingPlatforms / body.on_moving_platform,
                                              despawn old MapTileVisual / PickupItem / Interactable /
                                              Elevator / TriggerVolume entities, respawn visuals via
                                              spawn_tilemap_visuals (when Assets<Image> present),
                                              run spawn_world_entities, apply validated body positions
                                              (resetting invalid LedgeState/on_ladder), emit ReloadEvent.
```

---

## Flashback Showcase Demo

### Procedural Original Assets (`scripts/gen_flashback_demo_assets.py`)

Deterministic generator (`uv run --with Pillow python3 scripts/gen_flashback_demo_assets.py`) creates and commits original pixel art PNGs and 16-bit PCM WAVs under `assets/demos/flashback/`:

- `tileset.png` (`16×16` grid, 16 tiles), `explorer.png` (`24×32` grid, `Anchor::BOTTOM_CENTER`, `standing_half = (5.5, 13.0)`, `crouch_half = (5.5, 7.0)`), `props.png` (`16×16` grid), `holocube_bg.png`, and `sfx/{pickup,holocube_chime,door_open}.wav`.

### Interactive 2-Room Titan Station Scene (`examples/flashback_demo.rs`)

Hand-authored standard files `assets/demos/flashback/maps/titan_station.ldtk` (LDtk v1.5.3) and `assets/demos/flashback/maps/titan_station.tmj` (Tiled 1.10) encode the exact same 2-room layout (`320 × 192` px per room = `20 × 12` tiles, `640 × 192` px total world). Both `examples/flashback_demo.rs` and `crates/platformer-core/tests/integration.rs` resolve the asset root via `concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/demos/flashback")`.

- **Viewport & projection:** `1280 × 768` (`4×` integer scale of `320 × 192`, exact 5:3) for both `Window` and offscreen `RenderTarget::Image` with `ScalingMode::Fixed { width: 320.0, height: 192.0 }`. HUD uses `FontSize::Px(32.0)` + `scale = 0.25`.
- **Room 1 (`Room_Jungle_Ledge`):** mossy ground -> jump to grab/climb 3-tile (`48 px`) ledge -> ladder -> one-way catwalk -> **Holocube** pickup launching `holocube_memory.cutscene.json` -> **Access Keycard** / console switch.
- **Room 2 (`Room_Station_Bay`):** crossing `x = 320` triggers `RoomSnap` (`C` toggles `RoomSnap`/`SmoothFollow`; `M` hot-swaps `.ldtk`/`.tmj`) -> unlock **Security Door** -> crouch/roll through 4-tile (`64 px`) 1-tile-tall (`16 px`) duct -> ride **Waypoint Elevator** to Sector 2 beacon.
- **Automation hooks:** `DEMO_SCREENSHOT`, `DEMO_SHOT_DELAY`, `DEMO_MAP=ldtk|tmj`, `DEMO_CAM_MODE=room|smooth`, `DEMO_ROOM=1|2`, `DEMO_AUTO_CUTSCENE=1`, and `DEMO_WALK_PICKUP=1`.

---

## File-level changes

| File | Change |
| --- | --- |
| `Cargo.toml` | Add `[workspace]` (`members = [".", "crates/platformer-core"]`, `resolver = "3"`), `[workspace.dependencies]` (`bevy = "=0.20.1"`, `default-features = false`, `features = ["2d", "bevy_audio", "wav"]`), and `platformer-core = { path = "crates/platformer-core" }`. |
| `Cargo.lock` | Record local workspace member `platformer-core` via single offline `cargo check --workspace --offline` (verified against base commit for zero external registry diffs). |
| `Makefile` | P1: update `fmt` (`cargo fmt --all`), `check` (`cargo fmt --all --check` + workspace clippy/test), `test` (`--workspace`). P5: add `.PHONY` target `demo`. |
| `src/vfx.rs` | Replace `src/vfx.rs:173-200` (doc comment, derive, `CameraShake` struct + impl) with `pub use platformer_core::camera::CameraShake;`. |
| `src/cutscene.rs` | Replace `src/cutscene.rs:72-89` (doc comment + `fn sample_curve`) with `use platformer_core::curve::sample_curve;`. |
| `crates/platformer-core/Cargo.toml` | New standalone library crate depending only on `bevy = { workspace = true }` (registers `flashback_demo` in P5). |
| `crates/platformer-core/src/lib.rs` | Export modules, `CoreSystemSet` (including `Input`), and incremental `PlatformerCorePlugin` (P1–P4). |
| `crates/platformer-core/src/json.rs` | Strict zero-dep RFC 8259 JSON parser (`JsonValue`, `JsonNumber::Int(i64)|Float(f64)`, `JsonError` with line:col). |
| `crates/platformer-core/src/curve.rs` | `sample_curve`, `Easing`, and `sample_eased_curve`. |
| `crates/platformer-core/src/tilemap.rs` | `WorldMap` (`Resource`), `RoomBounds`, `TileMap`, `TileMapDirty`, `MapTileVisual`, `TileKind`, `TileLayer` (`opacity`), `VisualTile` (`alpha`), `TilesetRef`, `EntitySpawn`, `TriggerZone`, `TriggerEvent`, `CameraModePreset`, `SceneAction`, `parse_trigger_event`, `parse_scene_action`, `spawn_tilemap_visuals`. |
| `crates/platformer-core/src/ldtk.rs` | `LdtkMapping` (empty `by_value` default), `load_ldtk` (v1.5.3 layouts, cross-room layer merge, visibility/opacity/`a`, dual `IntGrid`+`autoLayerTiles`, non-zero-wins merge, `__pxTotalOffsetX/Y`, `__pivot`, `__type` field decoding + `null` skip, `relPath: null` skip, trigger-only routing, final ID uniqueness). |
| `crates/platformer-core/src/tiled.rs` | `TiledMapping` (empty `by_local_id` default), `load_tiled` (`0x0FFF_FFFF`, diagonal/image-collection/`.tsx` rejection, recursive `group` offsets/visibility/opacity, multi-tileset layers, `margin`/`spacing`, `.tsj` dependencies, 0-based `tiles[].id`, explicit `gid` alignment formulas, polyline + `"waypoints"`/`"dest"`/`"targets"` normalization, trigger-only routing, final ID uniqueness, fallback `RoomBounds`). |
| `crates/platformer-core/src/assets.rs` | Synchronous PNG decode (`ImageSampler::nearest()`), `PngAssetCache` (longest-existing-ancestor keys, per-path fallback handles, `AssetMut` reload), `SpriteSheet`. |
| `crates/platformer-core/src/physics.rs` | `PhysicsClock` (`60 Hz`), `MovingPlatforms`, `PlatformerBody` (edge latches + unconditional `MoveResult` reset + `MoveInput` clear), `PhysicsConfig` + `PhysicsConfigOverride`, explicit ladder/crouch/roll/drop-through & overhang-safe `LedgeState` (with end-of-climb headroom re-check), `damage_tile`, `sync_tilemap_visuals`. |
| `crates/platformer-core/src/camera.rs` | `CameraShake` (P1) + `CameraMode` (`SmoothFollow`, `RoomSnap` with half-open bounds, per-axis sizing & Bevy `0.20.1` viewport fallback), `CameraRig`, `update_platformer_camera` (P3). |
| `crates/platformer-core/src/interact.rs` | `EntitySpriteRegistry`, `PreservedWorldState`, `spawn_world_entities`, `Inventory`, `PickupItem`, `Interactable` (`Switch`, `Door` with `pending_close`/`manual_open`, `Teleporter`), standalone `Elevator` (`mode`/`direction`), `TriggerVolume`, `dispatch_scene_actions`. |
| `crates/platformer-core/src/cutscene.rs` | `CutsceneInput`, `.cutscene.json` parser, CCW ear-clipper (`failed_checks` reset per ear), `hound`-safe `validate_pcm_wav`, `CutsceneLibrary`, `CutsceneDirector` (snapshot isolation, `ended_this_frame`, monotonic stage Z + XY-only zoom, crisp `FontSize::Px(32.0)` + `0.25` scale `Text2d`, `CutsceneSfxEntity` stop-on-skip, headless no-camera start). |
| `crates/platformer-core/src/hot_reload.rs` | `Res<Time>`-driven `HotReloadWatcher` (+ `poll_now()`), `MapLoaderConfig`, `.tsj` refresh, atomic door-aware pre-validated map swap + `spawn_tilemap_visuals` + `Elevator.current` clamping, corrupt/missing file resilience. |
| `crates/platformer-core/tests/integration.rs` | Headless ECS integration tests using `CARGO_MANIFEST_DIR` (empty-app update in P1, inline fixtures in P3/P4, full `titan_station.ldtk` <-> `.tmj` parity & real pickup-cutscene test in P5). |
| `crates/platformer-core/examples/flashback_demo.rs` | Playable 2-room Titan Station showcase (`1280×768`, `Fixed(320, 192)`) with LDtk/Tiled swap, camera toggle, hot-reload toast, and offscreen screenshot hooks. |
| `scripts/gen_flashback_demo_assets.py` | Deterministic generator for original pixel-art PNGs and synthesized 16-bit PCM WAV SFX under `assets/demos/flashback/`. |
| `assets/demos/flashback/**` | Committed generated PNGs/WAVs plus hand-authored `maps/titan_station.ldtk`, `maps/titan_station.tmj`, and `cutscenes/holocube_memory.cutscene.json`. |
| `README.md` | Document `crates/platformer-core` and `make demo`. |

---

## Tests

### Unit Tests (`crates/platformer-core/src/*.rs`)

- **`json.rs` (P1):** primitives, nested objects/arrays, unicode + surrogate pairs, exact `i64` (`9007199254740993`), scientific notation, `line:col` errors, trailing tokens, depth > 128 guard.
- **`curve.rs` & `camera::CameraShake` (P1):** curve clamping, exact `broforce-rs` `eval_cam_shake` & `CameraShake::step` numerical parity, `EaseInOut`/`Step`.
- **`tilemap.rs` (P1):** `parse_trigger_event`, `parse_scene_action` (all variants + unknown action warning/None).
- **`ldtk.rs` & `tiled.rs` (P1, inline fixtures):** LDtk negative `worldX`/`worldY`, `LinearHorizontal`, cross-room layer merge, `visible == false` & translucent `a`/`__opacity`, dual `IntGrid`+`autoLayerTiles`, multi-`IntGrid` non-zero-wins, semantic-over-numeric priority (`1 = "Ladder"` -> `Ladder`), offset Entity/Point, `__type` Float coercion (`60` -> `Float(60.0)`) & `null` omission, `relPath: null` skip, `RoomBounds.id = level.identifier`, offset collision rejection; Tiled `0x0FFF_FFFF` mask (`0x1000_0000` cleared), diagonal/image-collection/`.tsx` rejection, recursive `group` offset + hidden-group suppression + inherited `opacity`, multi-tileset layers, `margin`/`spacing`, `.tsj` relative image + `dependencies`, 0-based `tiles[].id` semantic priority, `gid` alignment (`bottomleft` & `center` exact math), polyline + `"waypoints"`/`"dest"`/`"targets"` normalization, final normalized ID collision (`id = "obj_9"` vs object #9), trigger-only routing, fallback `RoomBounds`, `MAX_MAP_CELLS` & `> 32` layers guard.
- **`assets.rs` (P1):** valid PNG decode (`ImageSampler::nearest()`), `SpriteSheet::frame_rect`, in-place `reload_png` via `AssetMut`, initially-missing PNG in `std::env::temp_dir()` (macOS `/var -> /private/var` symlink test) recovering in place.
- **`physics.rs` (P2):** thin-floor anti-tunneling (`-900 px/s`, `max_fall_speed: 1200`), tick determinism + 144 Hz 0-substep input latching + **single-frame `MoveResult` pulse** (not duplicated on next 0-substep frame) + 30 Hz multi-substep `MoveResult` OR-accumulation, `PhysicsConfigOverride`, static & `MovingPlatforms` (active & `active = false`) landing + unified `Down+Jump` drop-through, ladder entry/climb/top-exit/descend-from-top/jump-dismount, crouch walk + repeated roll + blocked stand-up under 1-tile ceiling, 3-tile (`48 px`) ledge grab at apex -> hang -> climb-up, `hang_pos` floor clearance rejection, continuous swept climb rejection, **mid-climb ceiling appearance** forcing `end_crouched = true` or safe `last_safe_pos` abort, `Away+Jump` priority, `Hazard`, `damage_tile` + `sync_tilemap_visuals`.
- **`camera.rs` (P3):** Bevy `0.20.1` `2×2` default `area` fallback, `SmoothFollow`, `RoomSnap` half-open borders, room `< viewport` centering vs `> viewport` clamped follow, out-of-bounds hold, mid-transition retargeting, `clamp_shake_to_room`.
- **`cutscene.rs` (P3):** `.cutscene.json` defaults & validation, ear-clipper on convex, O(n²) concave, CW, self-intersecting (safe bailout), and `< 3`-vert polygons, **`validate_pcm_wav`** rejecting bad `fmt ` size, bad `block_align`/`byte_rate`, `data` before `fmt `, non-4-byte `fact`, and **incomplete 2-byte stereo frame**, UTF-8 `.chars().take()`, monotonic stage Z across equal-`z` layers + XY-only zoom, `CutsceneSfxEntity` stop-on-skip, duplicate play ignore, skip-lock window.

### Headless Integration Tests (`crates/platformer-core/tests/integration.rs`)

- **P1:** `App::new().add_plugins(PlatformerCorePlugin)` runs `app.update()` cleanly with no map loaded and no render/audio plugins.
- **P3 (inline fixtures):**
  - Pickup -> cutscene (without `Camera2d`) -> physics & elevator freeze -> skip on `Space`/`CutsceneInput` after `skip_lock` -> `CutsceneFinishedEvent`, active SFX entity despawned, **player does NOT jump on skip frame or following frame**, and immediate replay succeeds.
  - Switch/keycard -> `Door` (`manual_open`, `pending_close`, original cell restore) -> standing on inactive `Elevator` (does not steal adjacent switch interact!), toggling it on, riding up, ceiling-pin pause -> `RoomSnap` transition -> single `TriggerVolume` spawn per trigger.
- **P4 (temp-dir fixtures + `HotReloadWatcher::poll_now()`):**
  - Live `.tmj` + `.tsj`, `.cutscene.json`, and `.png` reload; corrupt/truncated JSON recovery; active-cutscene snapshot immunity mid-playback; world-state preservation (`Inventory`, open doors, `once` triggers, clamped `Elevator.current` when waypoints shrink); **newly placed closed `Door` over player** triggers relocation or atomic reload abort; `MapTileVisual` entities respawned cleanly after reload.
- **P5 (`CARGO_MANIFEST_DIR/../../assets/demos/flashback`):**
  - **Full parity test:** asserts `titan_station.ldtk` and `titan_station.tmj` match on `RoomBounds`, full `TileMap.cells`, normalized `TileLayer` visuals, entity IDs/kinds/positions/sizes/fields (including `Switch.targets`), and `TriggerZone` geometry/events/actions.
  - **Real pickup-to-cutscene e2e:** loads `titan_station.ldtk` + `holocube_memory.cutscene.json`, walks explorer into Holocube, asserts `CutsceneDirector::is_active()`.

### Regression & Live Visual Verification

- Capture baseline `broforce-rs` frames (`BF_CUTSCENE=0` and start frame) before P1, then after P1 and P5 run `make check` (with `assets/local/` present), `make build`, `make verify-level`, verify `git diff <base-commit> -- Cargo.lock` has zero external registry changes, and compare `broforce-rs` frames before vs after.
- Launch `flashback_demo` (`1280×768`) offscreen and visually inspect:
  1. `DEMO_MAP=ldtk DEMO_SCREENSHOT=/tmp/fb_room1.png DEMO_SHOT_DELAY=0.6`
  2. `DEMO_MAP=tmj DEMO_ROOM=2 DEMO_SCREENSHOT=/tmp/fb_room2.png DEMO_SHOT_DELAY=0.6`
  3. `DEMO_WALK_PICKUP=1 DEMO_SCREENSHOT=/tmp/fb_cutscene.png DEMO_SHOT_DELAY=2.0`

---

## Failure modes & decisions

| Failure | Behaviour |
| --- | --- |
| Editor saves partial/truncated JSON or temporarily unlinks file during atomic save | `HotReloadWatcher` logs `warn!`, retains last-good live state, and retries on next poll/fingerprint change. |
| Missing or corrupted PNG file at load or hot-reload | `PngAssetCache` normalizes paths via longest existing ancestor (macOS symlink safe), allocates a per-path 2×2 magenta fallback on initial load or keeps live texture on reload, and recovers in place via `AssetMut`. |
| `.cutscene.json` hot-reloaded while actively playing | `ActiveCutscene` snapshots `CutsceneDef` on start; current clip finishes cleanly without OOB panics and updated clip plays on next trigger. |
| Staged map hot-reload (including closed `Door` solids) overlaps player or leaves zero safe spots, or shrinks `Elevator.waypoints` | Pre-stamps closed doors into preview `TileMap` before AABB validation (clear cell within 4 tiles -> clear `PlayerSpawn`); aborts reload with `warn!` if no safe position exists; clamps `Elevator.current` to new waypoint count. |
| Ledge hang clips into 1-tile step floor or climb hits overhang / mid-climb ceiling | Hang validates full `standing_half` clearance; climb checks continuous swept `crouch_half` AABBs and re-checks ceiling headroom at `100%` (restoring `last_safe_pos` on mid-climb obstruction). |
| High-refresh-rate (120/144 Hz) frame executes 0 physics substeps | `step_fixed_simulation` resets `MoveResult` every frame, latches physics edges on `PlatformerBody` until an executed `60 Hz` substep, clears `MoveInput` physics edges immediately, and OR-combines `MoveResult` across multi-substep frames. |
| Player skips cutscene with `Space` | `finish_cutscene` stops active SFX entities and sets `ended_this_frame = true`; `step_fixed_simulation` skips stepping, clears `MoveInput` + pending jump latches, and prevents phantom jumps. |
| Inactive `Elevator` under player, or upward `Elevator` pinning rider to ceiling | All `Elevator`s publish `MovingPlatforms` (with `delta = ZERO` when inactive) and are excluded from direct player interact; upward carry pauses if rider hits a ceiling. |
| `Door` attempts to close while occupied | Sets `pending_close = true` and retries each tick until unoccupied; opening restores saved original `TileKind` cells. |
| Self-intersecting, CW-wound, collinear, or `< 3`-vert polygon in `.cutscene.json` | Ear-clipper normalizes CW -> CCW and bails out with `warn!` when `failed_checks >= remaining.len()`, skipping only the invalid polygon. |
| Missing, truncated, incomplete-frame, or non-canonical WAV cue in `.cutscene.json` | `validate_pcm_wav` enforces all `hound 3.5.1` invariants before `AudioSource` creation (preventing Bevy `0.20.1`'s `.build().unwrap()` panic), logs `warn!`, and continues visual playback. |
| Unsupported map feature (`externalLevels`, `MultiWorlds`, `mismatched_collision_grid`, `offset_collision_layer`, `infinite`, `.tsx`, `image_collection_tileset`, base64, `diagonal_tile_flip`, `unsupported_object_alignment`) | Loader returns typed `MapLoadError::UnsupportedFeature(&'static str)`. |

---

## Out of scope

- Migrating `broforce-rs` gameplay systems beyond `sample_curve` and `CameraShake`.
- Sloped tiles, moving solid push-blocks, swim/water physics, or 2D rigid-body physics (Rapier/Avian).
- Dynamic lighting, normal maps, post-processing shaders, or particle VFX editor inside `platformer-core`.
- Localization/RTL text shaping, custom TTF font bundling, or gamepad hot-plug remapping screens.
- Automated publishing to `crates.io`.

---

## Rollout

- **P1:** Workspace manifest, offline `Cargo.lock` update (`git diff <base> -- Cargo.lock` verified), `Makefile` workspace check/fmt/test, base `PlatformerCorePlugin`, `json.rs`, `curve.rs`, `camera.rs` (`CameraShake`), `tilemap.rs` (including `TriggerEvent`/`SceneAction` & `spawn_tilemap_visuals`), `ldtk.rs`, `tiled.rs`, `assets.rs`, and `broforce-rs` `sample_curve`/`CameraShake` sharing — green `make check` + unit tests + baseline vs post-P1 Broforce frames.
- **P2:** `physics.rs` (`60 Hz` fixed loop, high-Hz edge latching, unconditional `MoveResult` reset, `PhysicsConfigOverride`, swept-AABB collision, static & `MovingPlatforms` decks, explicit ladders/crouch/roll/drop-through, `Hazard`, destructible tiles + `sync_tilemap_visuals`, overhang-safe Flashback ledge-grab state machine) — green `make check` + physics unit tests.
- **P3:** `camera.rs` (`SmoothFollow` + `RoomSnap` + Bevy `0.20.1` viewport fallback), `interact.rs` (`EntitySpriteRegistry`, `PreservedWorldState`, `spawn_world_entities`, `Inventory`, pickups, switches, doors, standalone fixed-step elevators, teleporters, triggers, `dispatch_scene_actions`), and `cutscene.rs` (`CutsceneInput`, `.cutscene.json`, CCW ear-clipper, `hound`-safe `validate_pcm_wav`, monotonic stage Z + XY-only zoom, crisp `Text2d`, `ended_this_frame` skip guard) wired into `PlatformerCorePlugin` — green `make check` + headless integration tests (inline fixtures).
- **P4:** `hot_reload.rs` (`Res<Time>`-driven `HotReloadWatcher` + `poll_now()` + `MapLoaderConfig` + `.tsj` refresh + atomic door-aware pre-validated map swap + `spawn_tilemap_visuals` + `Elevator.current` clamping + active-cutscene snapshot safety) wired into `PlatformerCorePlugin` — green `make check` + hot-reload integration tests.
- **P5:** `scripts/gen_flashback_demo_assets.py`, committed `assets/demos/flashback/` art/maps/cutscene/SFX, `examples/flashback_demo.rs`, `Makefile` `make demo`, full `titan_station.ldtk` <-> `.tmj` parity & pickup-cutscene e2e tests, `README.md` update, and complete verification (`make check`, `make build`, `make verify-level`, live offscreen screenshots of `flashback_demo` and `broforce-rs` including `BF_CUTSCENE=0`) — followed by one independent review of the complete branch.
