//! Headless scenarios that drive `PlatformerCorePlugin` through its schedule:
//! no window, camera plugins, render assets or audio.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::schedule::{LogLevel, ScheduleBuildSettings};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use platformer_core::assets::{PngAssetCache, decode_png_bytes};
use platformer_core::camera::{CameraRig, CameraShake};
use platformer_core::cutscene::{
    CutsceneDef, CutsceneDirector, CutsceneFinishedEvent, CutsceneInput, CutsceneLibrary,
    CutsceneOverlay, CutsceneSfxEntity, PlayCutsceneEvent, load_cutscene_file, parse_cutscene_json,
    validate_pcm_wav,
};
use platformer_core::hot_reload::{HotReloadWatcher, MapLoaderConfig, ReloadEvent};
use platformer_core::interact::{
    DoorLockedEvent, Elevator, EntitySpriteRegistry, Interactable, InteractableKind, Inventory,
    PendingSceneActions, PickupEvent, PickupItem, PreservedWorldState, SceneActionEvent,
    TriggerVolume, WorldEntity, spawn_world_entities,
};
use platformer_core::ldtk::{LdtkMapping, load_ldtk};
use platformer_core::physics::{
    MoveInput, MoveResult, MovingPlatforms, PhysicsClock, PlatformerBody,
};
use platformer_core::tiled::{TiledMapping, load_tiled};
use platformer_core::tilemap::{
    EntitySpawn, FieldValue, MapTileVisual, RoomBounds, SceneAction, TileKind, TileMap,
    TileMapDirty, TriggerEvent, TriggerZone, VisualTile, WorldMap, spawn_tilemap_visuals,
};
use platformer_core::{CoreSystemSet, PlatformerCorePlugin};

const TS: f32 = 16.0;
/// Slightly over one 60 Hz substep, so that every frame runs exactly one.
const FRAME: Duration = Duration::from_nanos(16_666_700);
/// Feet height of a body resting on the floor row.
const FLOOR: f32 = TS + 0.05;

/// The buttons of the next frame.
#[derive(Resource, Default)]
struct Pad {
    move_x: f32,
    jump: bool,
    interact: bool,
}

/// Presses are only raised here, never lowered, so one that the core fails to
/// drop stays visible.
fn write_input(mut pad: ResMut<Pad>, mut inputs: Query<&mut MoveInput>) {
    let jump = std::mem::take(&mut pad.jump);
    let interact = std::mem::take(&mut pad.interact);
    for mut input in &mut inputs {
        input.move_x = pad.move_x;
        input.jump_held = jump;
        input.jump_just_pressed |= jump;
        input.interact_just_pressed |= interact;
    }
}

/// Every message of one type sent so far.
#[derive(Resource)]
struct Sent<M: Message>(Vec<M>);

fn record<M: Message + Clone>(mut reader: MessageReader<M>, mut sent: ResMut<Sent<M>>) {
    sent.0.extend(reader.read().cloned());
}

fn watch<M: Message + Clone>(app: &mut App) {
    app.insert_resource(Sent::<M>(Vec::new()))
        .add_systems(Last, record::<M>);
}

fn sent<M: Message + Clone>(app: &App) -> Vec<M> {
    app.world().resource::<Sent<M>>().0.clone()
}

fn spawn_map_entities(
    mut commands: Commands,
    mut world_map: ResMut<WorldMap>,
    inventory: Res<Inventory>,
) {
    let preserved = PreservedWorldState::default();
    spawn_world_entities(
        &mut commands,
        &mut world_map,
        None,
        None,
        None,
        &inventory,
        &preserved,
    );
}

/// An app playing `map`, with a player standing on the floor at `player_x`.
fn game(map: WorldMap, player_x: f32) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(PlatformerCorePlugin)
        .insert_resource(map)
        .init_resource::<Pad>()
        .add_systems(Startup, spawn_map_entities)
        .add_systems(Update, write_input.in_set(CoreSystemSet::Input));
    let body = PlatformerBody {
        pos: Vec2::new(player_x, FLOOR),
        grounded: true,
        ..default()
    };
    let player = app
        .world_mut()
        .spawn((
            body,
            MoveInput::default(),
            MoveResult::default(),
            Transform::default(),
        ))
        .id();
    (app, player)
}

/// A `width` by 12 map with a solid floor row.
fn floor(width: usize) -> TileMap {
    let mut tilemap = TileMap::new(width, 12, TS);
    for col in 0..width {
        tilemap.set(col, 0, TileKind::Solid);
    }
    tilemap
}

fn world_map(
    tilemap: TileMap,
    rooms: Vec<RoomBounds>,
    entities: Vec<EntitySpawn>,
    triggers: Vec<TriggerZone>,
) -> WorldMap {
    WorldMap {
        tile_size: TS,
        tilemap,
        rooms,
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
        id: id.into(),
        kind: kind.into(),
        pos: pos.into(),
        size: size.into(),
        fields: fields
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect::<HashMap<_, _>>(),
    }
}

fn text(value: &str) -> FieldValue {
    FieldValue::String(value.into())
}

/// An elevator deck running between `waypoints`.
fn lift(waypoints: [(f32, f32); 2], speed: f64, active: bool) -> EntitySpawn {
    let points = waypoints.map(|point| FieldValue::Point(point.into()));
    entity(
        "Elevator",
        "lift",
        waypoints[0],
        (48.0, 8.0),
        &[
            ("waypoints", FieldValue::Array(points.to_vec())),
            ("speed", FieldValue::Float(speed)),
            ("wait_secs", FieldValue::Float(0.0)),
            ("active", FieldValue::Bool(active)),
        ],
    )
}

/// A switch toggling the elevator.
fn lever(x: f32) -> EntitySpawn {
    let targets = FieldValue::Array(vec![text("lift")]);
    entity(
        "Switch",
        "lever",
        (x, TS),
        (0.0, 0.0),
        &[("targets", targets)],
    )
}

fn frame(app: &mut App) {
    app.world_mut().resource_mut::<Time>().advance_by(FRAME);
    app.update();
}

fn frames(app: &mut App, count: usize) {
    for _ in 0..count {
        frame(app);
    }
}

fn frames_until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) {
    for _ in 0..600 {
        if done(app) {
            return;
        }
        frame(app);
    }
    panic!("never happened: {what}");
}

/// A frame with the Space key going down.
fn frame_with_space(app: &mut App) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.press(KeyCode::Space);
    frame(app);
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(KeyCode::Space);
    keys.clear();
}

fn pad(app: &mut App) -> Mut<'_, Pad> {
    app.world_mut().resource_mut::<Pad>()
}

fn get<C: Component + Clone>(app: &App, entity: Entity) -> C {
    app.world().get::<C>(entity).expect("component").clone()
}

fn all<C: Component + Clone>(app: &mut App) -> Vec<C> {
    let world = app.world_mut();
    world.query::<&C>().iter(world).cloned().collect()
}

fn only<C: Component + Clone>(app: &mut App) -> C {
    let mut found = all::<C>(app);
    assert_eq!(found.len(), 1);
    found.remove(0)
}

fn interactable(app: &mut App, id: &str) -> InteractableKind {
    all::<Interactable>(app)
        .into_iter()
        .find(|interactable| interactable.id == id)
        .expect("interactable")
        .kind
}

fn director(app: &App) -> &CutsceneDirector {
    app.world().resource::<CutsceneDirector>()
}

fn elapsed(app: &App) -> f32 {
    director(app).active.as_ref().expect("cutscene").elapsed
}

/// The body and the elevator are where they were when the cutscene paused them,
/// and no press is left waiting.
fn assert_frozen(app: &mut App, player: Entity, body: &PlatformerBody, deck: &Elevator) {
    let now = get::<PlatformerBody>(app, player);
    assert_eq!((now.pos, now.vel), (body.pos, body.vel));
    assert!(!now.pending_jump && !now.pending_up && !now.pending_roll);
    assert_eq!(now.jump_buffer_timer, 0.0);
    assert_eq!(get::<MoveResult>(app, player), MoveResult::default());
    let input = get::<MoveInput>(app, player);
    assert!(!input.jump_just_pressed && !input.interact_just_pressed);
    let now = only::<Elevator>(app);
    assert_eq!((now.pos, now.wait_timer), (deck.pos, deck.wait_timer));
}

#[test]
fn plugin_updates_headless_app_without_a_map() {
    let mut app = App::new();
    app.add_plugins(PlatformerCorePlugin);
    // Unordered systems with conflicting access fail the schedule build.
    app.edit_schedule(Update, |schedule| {
        schedule.set_build_settings(ScheduleBuildSettings {
            ambiguity_detection: LogLevel::Error,
            ..default()
        });
    });

    app.update();
    app.update();

    let world = app.world();
    assert!(world.contains_resource::<Time>());
    assert!(world.contains_resource::<TileMapDirty>());
    assert!(world.contains_resource::<CameraShake>());
    assert!(world.contains_resource::<PngAssetCache>());
    assert!(world.contains_resource::<EntitySpriteRegistry>());
    assert!(world.contains_resource::<Inventory>());
    assert!(world.contains_resource::<PendingSceneActions>());
    assert!(world.contains_resource::<CameraRig>());
    assert!(world.contains_resource::<CutsceneLibrary>());
    assert!(world.contains_resource::<CutsceneDirector>());
    assert!(world.contains_resource::<CutsceneInput>());
    assert!(world.contains_resource::<Messages<PickupEvent>>());
    assert!(world.contains_resource::<Messages<DoorLockedEvent>>());
    assert!(world.contains_resource::<Messages<PlayCutsceneEvent>>());
    assert!(world.contains_resource::<Messages<CutsceneFinishedEvent>>());
    assert!(world.contains_resource::<Messages<SceneActionEvent>>());
    assert!(world.contains_resource::<HotReloadWatcher>());
    assert!(world.contains_resource::<Messages<ReloadEvent>>());
}

#[test]
fn a_pickup_cutscene_freezes_the_world_and_skipping_it_never_jumps() {
    let chip = entity(
        "Pickup",
        "chip",
        (120.0, TS),
        (16.0, 16.0),
        &[("item_id", text("chip")), ("cutscene", text("memory"))],
    );
    let deck = lift([(240.0, 40.0), (240.0, 120.0)], 30.0, true);
    let map = world_map(
        floor(20),
        Vec::new(),
        vec![chip, lever(112.0), deck],
        Vec::new(),
    );
    let (mut app, player) = game(map, 40.0);
    app.init_resource::<ButtonInput<KeyCode>>();
    watch::<CutsceneFinishedEvent>(&mut app);
    let def = parse_cutscene_json(
        r#"{"id": "memory", "duration": 5.0,
            "dialogue": [{"start": 0.0, "end": 4.0, "text": "Signal found."}]}"#,
    )
    .expect("cutscene");
    let skip_lock = def.skip_lock;
    app.world_mut()
        .resource_mut::<CutsceneLibrary>()
        .insert(def, PathBuf::new());

    // Walking into the pickup starts its cutscene, without any camera.
    pad(&mut app).move_x = 1.0;
    frames_until(&mut app, "the cutscene starts", |app| {
        director(app).is_active()
    });
    assert!(app.world().resource::<Inventory>().contains("chip"));
    assert!(all::<PickupItem>(&mut app).is_empty());
    assert!(all::<Camera2d>(&mut app).is_empty());
    assert!(
        app.world_mut()
            .query::<&CutsceneOverlay>()
            .iter(app.world())
            .next()
            .is_none()
    );

    let body = get::<PlatformerBody>(&app, player);
    let deck = only::<Elevator>(&mut app);
    let accumulator = app.world().resource::<PhysicsClock>().accumulator;
    assert!(deck.active && deck.pos.y > 40.0, "the elevator was moving");

    // Early presses: the skip is still locked and gameplay buttons are dropped.
    pad(&mut app).jump = true;
    pad(&mut app).interact = true;
    frame_with_space(&mut app);
    assert!(director(&app).is_active());
    assert!(sent::<CutsceneFinishedEvent>(&app).is_empty());
    assert_frozen(&mut app, player, &body, &deck);

    // The direction stays held all along and moves nothing.
    frames_until(&mut app, "the skip unlocks", |app| {
        elapsed(app) >= skip_lock
    });
    assert_frozen(&mut app, player, &body, &deck);
    assert_eq!(
        app.world().resource::<PhysicsClock>().accumulator,
        accumulator
    );

    // Stands for a sound still playing: a headless app loads none.
    app.world_mut().spawn(CutsceneSfxEntity);
    pad(&mut app).move_x = 0.0;
    pad(&mut app).jump = true;
    frame_with_space(&mut app);
    let finished = sent::<CutsceneFinishedEvent>(&app);
    assert_eq!(finished.len(), 1);
    assert_eq!(
        (finished[0].id.as_str(), finished[0].skipped),
        ("memory", true)
    );
    assert!(!director(&app).is_active());
    assert!(director(&app).ended_this_frame);
    assert!(
        app.world_mut()
            .query::<&CutsceneSfxEntity>()
            .iter(app.world())
            .next()
            .is_none()
    );
    assert_frozen(&mut app, player, &body, &deck);

    // The frame after the skip: no jump, and one substep of elevator travel.
    frame(&mut app);
    let now = get::<PlatformerBody>(&app, player);
    assert!(now.grounded);
    assert_eq!((now.pos.y, now.vel.y), (FLOOR, 0.0));
    assert!(!get::<MoveResult>(&app, player).jumped);
    let travel = only::<Elevator>(&mut app).pos.y - deck.pos.y;
    assert!((travel - 30.0 / 60.0).abs() < 1e-3, "travelled {travel}");

    // The interact pressed during the cutscene never reached the switch.
    frames(&mut app, 30);
    assert!(matches!(
        interactable(&mut app, "lever"),
        InteractableKind::Switch { toggled: false, .. }
    ));
    assert!(only::<Elevator>(&mut app).active);
    assert!(get::<PlatformerBody>(&app, player).grounded);

    // A real press does jump, and the cutscene can be played again.
    pad(&mut app).jump = true;
    frame(&mut app);
    assert!(get::<MoveResult>(&app, player).jumped);
    frames(&mut app, 3);
    app.world_mut().write_message(PlayCutsceneEvent {
        id: "memory".into(),
    });
    frame(&mut app);
    assert!(director(&app).is_active());
    assert!(!director(&app).ended_this_frame);
    assert!(elapsed(&app) < 2.0 * FRAME.as_secs_f32(), "starts over");
    let body = get::<PlatformerBody>(&app, player);
    let deck = only::<Elevator>(&mut app);
    assert!(!body.grounded, "paused mid-air");
    frame_with_space(&mut app);
    assert!(director(&app).is_active(), "the skip is locked again");
    assert_frozen(&mut app, player, &body, &deck);

    frames_until(&mut app, "the skip unlocks", |app| {
        elapsed(app) >= skip_lock
    });
    frame_with_space(&mut app);
    assert!(!director(&app).is_active());
    assert_eq!(sent::<CutsceneFinishedEvent>(&app).len(), 2);

    // The switch was in reach all along.
    frames_until(&mut app, "the player lands", |app| {
        get::<PlatformerBody>(app, player).grounded
    });
    pad(&mut app).interact = true;
    frame(&mut app);
    assert!(!only::<Elevator>(&mut app).active);
}

const DOOR_COL: usize = 10;

fn door_cells(app: &App) -> [TileKind; 3] {
    let tilemap = &app.world().resource::<WorldMap>().tilemap;
    [1, 2, 3].map(|row| tilemap.get(DOOR_COL as isize, row))
}

/// `(open, pending_close)` of the door.
fn door(app: &mut App) -> (bool, bool) {
    match interactable(app, "gate") {
        InteractableKind::Door {
            open,
            pending_close,
            ..
        } => (open, pending_close),
        other => panic!("not a door: {other:?}"),
    }
}

/// Holds a direction until `done` accepts the body, then lets the body stop.
fn walk(app: &mut App, player: Entity, move_x: f32, done: impl Fn(&PlatformerBody) -> bool) {
    pad(app).move_x = move_x;
    frames_until(app, "the body gets there", |app| {
        done(&get::<PlatformerBody>(app, player))
    });
    pad(app).move_x = 0.0;
    frames(app, 15);
}

fn press_interact(app: &mut App) {
    pad(app).interact = true;
    frame(app);
}

/// A map of two rooms: a locked door, a keycard, an elevator under a ceiling and
/// its switch in the first one, and a trigger in the second.
fn station() -> WorldMap {
    let mut tilemap = floor(40);
    // What the door covers: the closed door hides it, opening brings it back.
    tilemap.set(DOOR_COL, 3, TileKind::OneWay);
    // Ceiling above the elevator shaft.
    for col in 13..17 {
        tilemap.set(col, 7, TileKind::Solid);
    }
    let room = |id: &str, x: f32| RoomBounds {
        id: id.into(),
        min: Vec2::new(x, 0.0),
        max: Vec2::new(x + 320.0, 192.0),
    };
    let gate = entity(
        "Door",
        "gate",
        (168.0, TS),
        (16.0, 48.0),
        &[("required_item", text("keycard"))],
    );
    let card = entity(
        "Pickup",
        "card",
        (60.0, TS),
        (16.0, 16.0),
        &[("item_id", text("keycard"))],
    );
    let zone = |id: &str, min: (f32, f32), max: (f32, f32), event: TriggerEvent| TriggerZone {
        id: id.into(),
        min: min.into(),
        max: max.into(),
        event,
        actions: vec![SceneAction::Custom {
            name: "log".into(),
            payload: id.into(),
        }],
        once: true,
    };
    let card_taken = TriggerEvent::OnItemPickup("keycard".into());
    world_map(
        tilemap,
        vec![room("a", 0.0), room("b", 320.0)],
        vec![
            gate,
            card,
            lift([(240.0, 12.0), (240.0, 108.0)], 60.0, false),
            lever(252.0),
        ],
        vec![
            zone("card-taken", (0.0, 0.0), (1.0, 1.0), card_taken),
            zone("hall", (336.0, 16.0), (368.0, 64.0), TriggerEvent::OnEnter),
        ],
    )
}

#[test]
fn door_elevator_camera_and_triggers_work_together() {
    let (mut app, player) = game(station(), 120.0);
    watch::<DoorLockedEvent>(&mut app);
    watch::<SceneActionEvent>(&mut app);
    let camera = app.world_mut().spawn((Camera2d, Transform::default())).id();

    // Before any substep is due, the parked deck is already published.
    app.update();
    let decks = app.world().resource::<MovingPlatforms>().platforms.clone();
    assert_eq!(decks.len(), 1);
    assert_eq!(
        (decks[0].id.as_str(), decks[0].cur_top_y, decks[0].delta),
        ("lift", 16.0, Vec2::ZERO)
    );
    let mut triggers: Vec<String> = all::<TriggerVolume>(&mut app)
        .into_iter()
        .map(|trigger| trigger.id)
        .collect();
    triggers.sort();
    assert_eq!(triggers, ["card-taken", "hall"]);
    assert_eq!(door_cells(&app), [TileKind::Solid; 3]);

    // The closed door blocks the way and asks for the keycard.
    walk(&mut app, player, 1.0, |body| body.pos.x >= 154.4);
    assert!(get::<PlatformerBody>(&app, player).aabb().max.x <= 160.0);
    press_interact(&mut app);
    let locked = sent::<DoorLockedEvent>(&app);
    assert_eq!(locked.len(), 1);
    assert_eq!(
        (locked[0].door_id.as_str(), locked[0].required_item.as_str()),
        ("gate", "keycard")
    );
    assert_eq!(door(&mut app), (false, false));

    // With the keycard it opens and the covered cells come back.
    walk(&mut app, player, -1.0, |body| body.pos.x <= 72.0);
    assert!(app.world().resource::<Inventory>().contains("keycard"));
    walk(&mut app, player, 1.0, |body| body.pos.x >= 154.4);
    press_interact(&mut app);
    assert_eq!(door(&mut app), (true, false));
    let open_cells = [TileKind::Empty, TileKind::Empty, TileKind::OneWay];
    assert_eq!(door_cells(&app), open_cells);

    // Closing from the doorway waits until the player is out of it.
    walk(&mut app, player, 1.0, |body| body.pos.x >= 164.0);
    press_interact(&mut app);
    assert_eq!(door(&mut app), (true, true));
    pad(&mut app).move_x = 1.0;
    while get::<PlatformerBody>(&app, player).aabb().min.x < 176.0 {
        assert_eq!(door(&mut app), (true, true));
        assert_eq!(door_cells(&app), open_cells);
        frame(&mut app);
    }
    frame(&mut app);
    assert_eq!(door(&mut app), (false, false));
    assert_eq!(door_cells(&app), [TileKind::Solid; 3]);

    // On the parked elevator the interact button still reaches the switch.
    walk(&mut app, player, 1.0, |body| body.pos.x >= 236.0);
    let riding = get::<PlatformerBody>(&app, player).on_moving_platform;
    assert_eq!(riding.as_deref(), Some("lift"));
    let deck = only::<Elevator>(&mut app);
    assert_eq!((deck.active, deck.pos), (false, Vec2::new(240.0, 12.0)));
    press_interact(&mut app);
    assert!(matches!(
        interactable(&mut app, "lever"),
        InteractableKind::Switch { toggled: true, .. }
    ));
    assert!(only::<Elevator>(&mut app).active);

    // The elevator rises until the ceiling would crush its rider, then waits.
    for _ in 0..150 {
        frame(&mut app);
        let body = get::<PlatformerBody>(&app, player);
        let tilemap = &app.world().resource::<WorldMap>().tilemap;
        assert!(PlatformerBody::is_aabb_clear(
            tilemap,
            body.pos,
            body.active_half()
        ));
    }
    let pinned = only::<Elevator>(&mut app);
    assert!(pinned.active);
    assert!((pinned.pos.y - 81.0).abs() < 1.01, "at {}", pinned.pos.y);
    frames(&mut app, 30);
    assert_eq!(only::<Elevator>(&mut app).pos, pinned.pos);
    let body = get::<PlatformerBody>(&app, player);
    assert_eq!(body.on_moving_platform.as_deref(), Some("lift"));
    assert!((body.pos.y - (pinned.pos.y + 4.0)).abs() < 0.1);

    // Stepping off frees the elevator; crossing into the next room pans there.
    let view = |app: &App| get::<Transform>(app, camera).translation;
    assert_eq!(view(&app), Vec3::new(160.0, 96.0, 0.0));
    pad(&mut app).move_x = 1.0;
    frames_until(&mut app, "the player leaves the deck", |app| {
        get::<PlatformerBody>(app, player).pos.x >= 280.0
    });
    assert!(only::<Elevator>(&mut app).pos.y > pinned.pos.y);
    let mut last = view(&app).x;
    let mut panning = 0;
    frames_until(&mut app, "the pan starts", |app| {
        app.world().resource::<CameraRig>().transition.is_some()
    });
    while app.world().resource::<CameraRig>().transition.is_some() {
        let x = view(&app).x;
        assert!((0.0..30.0).contains(&(x - last)), "jumped {last} -> {x}");
        assert!(x < 480.0);
        last = x;
        panning += 1;
        frame(&mut app);
    }
    assert!(panning >= 15, "panned for {panning} frames");
    assert!(480.0 - last < 30.0);
    assert_eq!(view(&app), Vec3::new(480.0, 96.0, 0.0));
    let current = app.world().resource::<CameraRig>().current_room.clone();
    assert_eq!(current.as_deref(), Some("b"));

    // Each trigger ran its actions exactly once.
    walk(&mut app, player, 1.0, |body| body.pos.x >= 390.0);
    let actions: Vec<String> = sent::<SceneActionEvent>(&app)
        .into_iter()
        .map(|action| action.payload)
        .collect();
    assert_eq!(actions, ["card-taken", "hall"]);
    assert_eq!(all::<TriggerVolume>(&mut app).len(), 2);
}

/// A uniquely named directory that is removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("platformer-core-p4-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }

    fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }

    fn write(&self, file: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(file);
        fs::write(&path, contents).expect("write");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const WIDTH: usize = 20;
const HEIGHT: f32 = 12.0 * TS;
const PIXELS: usize = 64 * 32;

/// Tile ids of a Tiled map, bottom row first. Without a class in the tileset,
/// id 1 is solid and id 2 one-way.
type Grid = [[u32; WIDTH]; 12];

fn grid() -> Grid {
    let mut grid = [[0; WIDTH]; 12];
    grid[0] = [1; WIDTH];
    grid
}

fn tileset_members(image: &str, tiles: &str) -> String {
    format!(
        r#""name":"tiles","tilewidth":16,"tileheight":16,"columns":4,"tilecount":8,
            "image":"{image}","imagewidth":64,"imageheight":32,"tiles":[{tiles}]"#
    )
}

fn embedded() -> String {
    format!("{{\"firstgid\":1,{}}}", tileset_members("tiles.png", ""))
}

fn tmj(grid: &Grid, tileset: &str, objects: &[String]) -> String {
    let data: Vec<String> = grid.iter().rev().flatten().map(u32::to_string).collect();
    let data = data.join(",");
    let objects: Vec<String> = objects
        .iter()
        .enumerate()
        .map(|(i, members)| format!("{{\"id\":{},{members}}}", i + 1))
        .collect();
    format!(
        r#"{{"orientation":"orthogonal","width":{WIDTH},"height":12,
            "tilewidth":16,"tileheight":16,"tilesets":[{tileset}],"layers":[
            {{"type":"tilelayer","name":"Collision","data":[{data}]}},
            {{"type":"tilelayer","name":"Foreground","data":[{data}]}},
            {{"type":"objectgroup","name":"objects","objects":[{}]}}]}}"#,
        objects.join(","),
    )
}

/// A Tiled object with its bottom center at `pos`; a zero size is a point.
fn object(
    class: &str,
    id: &str,
    pos: (f32, f32),
    size: (f32, f32),
    properties: &[String],
) -> String {
    let (x, y) = (pos.0 - size.0 * 0.5, HEIGHT - pos.1 - size.1);
    let mut all = vec![string("id", id)];
    all.extend_from_slice(properties);
    format!(
        r#""name":"","type":"{class}","point":{},"x":{x},"y":{y},"width":{},"height":{},
            "properties":[{}]"#,
        size == (0.0, 0.0),
        size.0,
        size.1,
        all.join(","),
    )
}

fn string(name: &str, value: &str) -> String {
    format!(r#"{{"name":"{name}","type":"string","value":"{value}"}}"#)
}

fn float(name: &str, value: f32) -> String {
    format!(r#"{{"name":"{name}","type":"float","value":{value}}}"#)
}

/// Writes a tileset image of one color.
fn write_png(path: &Path, color: [u8; 4]) {
    let size = Extent3d {
        width: 64,
        height: 32,
        depth_or_array_layers: 1,
    };
    Image::new_fill(
        size,
        TextureDimension::D2,
        &color,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD,
    )
    .try_into_dynamic()
    .expect("image")
    .save(path)
    .expect("png");
}

fn spawn_map_visuals(
    mut commands: Commands,
    world_map: Res<WorldMap>,
    mut cache: ResMut<PngAssetCache>,
    mut images: ResMut<Assets<Image>>,
) {
    spawn_tilemap_visuals(&mut commands, &world_map, &mut cache, &mut images);
}

/// A game playing the Tiled map at `path`, loaded and spawned as a game would do
/// it, watched, and one frame in.
fn live_game(path: &Path, player_x: f32) -> (App, Entity) {
    let map = load_tiled(path, &TiledMapping::default()).expect("map");
    let dependencies = map.dependencies.clone();
    let (mut app, player) = game(map, player_x);
    app.init_resource::<Assets<Image>>()
        .add_systems(Startup, spawn_map_visuals);
    app.world_mut()
        .resource_mut::<HotReloadWatcher>()
        .watch_map(
            path,
            MapLoaderConfig::Tiled(TiledMapping::default()),
            dependencies,
        );
    watch::<ReloadEvent>(&mut app);
    frame(&mut app);
    (app, player)
}

/// One frame that polls the watched files, and what it reloaded.
fn poll(app: &mut App) -> Vec<ReloadEvent> {
    app.world_mut()
        .resource_mut::<HotReloadWatcher>()
        .poll_now();
    frame(app);
    std::mem::take(&mut app.world_mut().resource_mut::<Sent<ReloadEvent>>().0)
}

fn ids<C: Component>(app: &mut App) -> Vec<Entity> {
    let world = app.world_mut();
    let mut found: Vec<Entity> = world
        .query_filtered::<Entity, With<C>>()
        .iter(world)
        .collect();
    found.sort();
    found
}

fn cell(app: &App, col: usize, row: usize) -> TileKind {
    let tilemap = &app.world().resource::<WorldMap>().tilemap;
    tilemap.get(col as isize, row as isize)
}

fn cells(app: &App) -> Vec<TileKind> {
    app.world().resource::<WorldMap>().tilemap.cells.clone()
}

/// What a game system of the input set saw of the map in its last run.
#[derive(Resource, Default)]
struct Seen(Option<(TileKind, Vec<Entity>)>);

fn look_at_the_map(
    world_map: Res<WorldMap>,
    tiles: Query<Entity, With<MapTileVisual>>,
    mut seen: ResMut<Seen>,
) {
    let mut tiles: Vec<Entity> = tiles.iter().collect();
    tiles.sort();
    seen.0 = Some((world_map.tilemap.get(5, 3), tiles));
}

#[test]
fn an_edited_tileset_reloads_the_map_and_respawns_its_tiles() {
    let dir = TempDir::new("tileset");
    write_png(&dir.path("tiles.png"), [0, 128, 0, 255]);
    write_png(&dir.path("tiles2.png"), [0, 0, 128, 255]);
    let tsj = |image: &str, tiles: &str| format!("{{{}}}", tileset_members(image, tiles));
    dir.write("tiles.tsj", tsj("tiles.png", ""));
    let mut level = grid();
    level[3][5] = 2;
    let external = r#"{"firstgid":1,"source":"tiles.tsj"}"#;
    let path = dir.write("map.tmj", tmj(&level, external, &[]));
    let (mut app, _) = live_game(&path, 40.0);
    app.init_resource::<Seen>()
        .add_systems(Update, look_at_the_map.in_set(CoreSystemSet::Input));
    frame(&mut app);
    assert_eq!(cell(&app, 5, 3), TileKind::OneWay);
    let before = ids::<MapTileVisual>(&mut app);
    assert_eq!(before.len(), WIDTH + 1);

    dir.write("tiles.tsj", tsj("tiles2.png", r#"{"id":1,"type":"solid"}"#));
    assert_eq!(
        poll(&mut app),
        [ReloadEvent::MapReloaded { path: path.clone() }]
    );

    assert_eq!(cell(&app, 5, 3), TileKind::Solid);
    let tileset = &app.world().resource::<WorldMap>().tilesets[0];
    assert_eq!(tileset.rel_path, Path::new("tiles2.png"));
    let after = ids::<MapTileVisual>(&mut app);
    assert_eq!(after.len(), before.len());
    assert!(after.iter().all(|tile| !before.contains(tile)));
    let cache = app.world().resource::<PngAssetCache>();
    let image = cache.get(&dir.path("tiles2.png")).expect("loaded");
    let handle = image.handle.clone();
    assert!(
        all::<Sprite>(&mut app)
            .iter()
            .all(|sprite| sprite.image == handle)
    );
    // Game systems of the same frame already had the new map and its tiles.
    let seen = app.world().resource::<Seen>().0.clone();
    assert_eq!(seen, Some((TileKind::Solid, after)));
}

/// Duration and dialogue of a cutscene.
fn script(def: &CutsceneDef) -> (f32, Vec<&str>) {
    let lines = def.dialogue.iter().map(|line| line.text.as_str());
    (def.duration, lines.collect())
}

fn playing(app: &App) -> (f32, Vec<&str>) {
    script(&director(app).active.as_ref().expect("cutscene").def)
}

#[test]
fn an_edited_cutscene_waits_for_the_next_time_it_plays() {
    let dir = TempDir::new("cutscene");
    let path = dir.write(
        "memory.cutscene.json",
        r#"{"id": "memory", "duration": 1.0, "dialogue": [
            {"start": 0.0, "end": 0.4, "text": "one"},
            {"start": 0.5, "end": 0.9, "text": "two"}]}"#,
    );
    let mut app = App::new();
    app.add_plugins(PlatformerCorePlugin);
    watch::<ReloadEvent>(&mut app);
    watch::<CutsceneFinishedEvent>(&mut app);
    app.world_mut()
        .resource_mut::<CutsceneLibrary>()
        .load_file(&path)
        .expect("cutscene");
    app.world_mut()
        .resource_mut::<HotReloadWatcher>()
        .watch_cutscene("memory", &path);
    let play = || PlayCutsceneEvent {
        id: "memory".into(),
    };
    app.world_mut().write_message(play());
    frames(&mut app, 6);
    assert_eq!(playing(&app), (1.0, vec!["one", "two"]));

    dir.write(
        "memory.cutscene.json",
        r#"{"id": "memory", "duration": 0.5,
            "dialogue": [{"start": 0.0, "end": 0.4, "text": "new"}]}"#,
    );
    assert_eq!(
        poll(&mut app),
        [ReloadEvent::CutsceneReloaded {
            id: "memory".into(),
            path: path.clone(),
        }]
    );
    assert_eq!(playing(&app), (1.0, vec!["one", "two"]));

    // The playing one outlasts the new duration and ends on its own.
    frames_until(&mut app, "the new duration passes", |app| {
        elapsed(app) > 0.6
    });
    assert_eq!(playing(&app), (1.0, vec!["one", "two"]));
    frames_until(&mut app, "it ends", |app| !director(app).is_active());
    let finished = sent::<CutsceneFinishedEvent>(&app);
    assert_eq!(finished.len(), 1);
    assert!(!finished[0].skipped);

    app.world_mut().write_message(play());
    frame(&mut app);
    assert_eq!(playing(&app), (0.5, vec!["new"]));
}

#[test]
fn an_image_reloads_in_place_and_broken_json_changes_nothing_until_it_is_fixed() {
    let dir = TempDir::new("recovery");
    let image = dir.path("tiles.png");
    write_png(&image, [0, 128, 0, 255]);
    let map = dir.write("map.tmj", tmj(&grid(), &embedded(), &[]));
    let cutscene = dir.write(
        "memory.cutscene.json",
        r#"{"id": "memory", "duration": 1.0}"#,
    );
    let (mut app, _) = live_game(&map, 40.0);
    app.world_mut()
        .resource_mut::<CutsceneLibrary>()
        .load_file(&cutscene)
        .expect("cutscene");
    let mut watcher = app.world_mut().resource_mut::<HotReloadWatcher>();
    watcher.watch_image(&image);
    watcher.watch_cutscene("memory", &cutscene);
    let handle = app
        .world()
        .resource::<PngAssetCache>()
        .get(&image)
        .expect("loaded by the tiles")
        .handle
        .clone();
    let pixels = |app: &App| {
        let images = app.world().resource::<Assets<Image>>();
        images.get(&handle).expect("image").data.clone()
    };
    assert_eq!(pixels(&app), Some([0, 128, 0, 255].repeat(PIXELS)));

    write_png(&image, [200, 0, 0, 255]);
    assert_eq!(
        poll(&mut app),
        [ReloadEvent::ImageReloaded {
            path: image.clone()
        }]
    );
    assert_eq!(pixels(&app), Some([200, 0, 0, 255].repeat(PIXELS)));

    let duration = |app: &App| {
        let library = app.world().resource::<CutsceneLibrary>();
        library.get("memory").expect("cutscene").0.duration
    };
    let mut level = grid();
    level[3][5] = 1;
    let new_map = tmj(&level, &embedded(), &[]);
    let new_cutscene = r#"{"id": "memory", "duration": 2.0}"#;
    let (live_cells, tiles) = (cells(&app), ids::<MapTileVisual>(&mut app));

    // Saved half way.
    dir.write("map.tmj", &new_map[..new_map.len() / 2]);
    dir.write(
        "memory.cutscene.json",
        &new_cutscene[..new_cutscene.len() / 2],
    );
    assert_eq!(poll(&mut app), []);
    assert_eq!(cells(&app), live_cells);
    assert_eq!(ids::<MapTileVisual>(&mut app), tiles);
    assert_eq!(duration(&app), 1.0);

    dir.write("map.tmj", new_map);
    dir.write("memory.cutscene.json", new_cutscene);
    let reloaded = poll(&mut app);
    assert_eq!(reloaded.len(), 2, "{reloaded:?}");
    assert!(reloaded.contains(&ReloadEvent::MapReloaded { path: map.clone() }));
    assert!(reloaded.contains(&ReloadEvent::CutsceneReloaded {
        id: "memory".into(),
        path: cutscene.clone(),
    }));
    assert_eq!(cell(&app, 5, 3), TileKind::Solid);
    assert_eq!(duration(&app), 2.0);
}

/// A keycard, a once trigger, a locked door at column 9 and an elevator running
/// through `stops` heights.
fn vault(stops: &[f32]) -> Vec<String> {
    let waypoints: String = stops
        .iter()
        .map(|y| format!("248,{};", HEIGHT - y))
        .collect();
    vec![
        object("PlayerSpawn", "spawn", (40.0, TS), (0.0, 0.0), &[]),
        object(
            "Pickup",
            "card",
            (72.0, TS),
            (16.0, 16.0),
            &[string("item_id", "keycard")],
        ),
        object(
            "Trigger",
            "hall",
            (112.0, TS),
            (32.0, 48.0),
            &[string("actions", "custom:log:hall")],
        ),
        object(
            "Door",
            "gate",
            (152.0, TS),
            (16.0, 32.0),
            &[string("required_item", "keycard")],
        ),
        object(
            "Elevator",
            "lift",
            (248.0, stops[0]),
            (0.0, 0.0),
            &[
                string("waypoints", &waypoints),
                float("speed", 60.0),
                float("wait_secs", 0.0),
            ],
        ),
    ]
}

/// A door at `col`, on the floor.
fn shutter(col: usize) -> String {
    let x = col as f32 * TS + 8.0;
    object("Door", "shutter", (x, TS), (16.0, 32.0), &[])
}

fn fired(app: &mut App) -> bool {
    only::<TriggerVolume>(app).fired
}

#[test]
fn a_reload_keeps_the_world_state_and_never_closes_a_door_on_the_player() {
    let dir = TempDir::new("state");
    write_png(&dir.path("tiles.png"), [0, 128, 0, 255]);
    let level = grid();
    let four = [40.0, 60.0, 80.0, 100.0];
    let path = dir.write("map.tmj", tmj(&level, &embedded(), &vault(&four)));
    let (mut app, player) = live_game(&path, 40.0);
    watch::<SceneActionEvent>(&mut app);

    // Take the card through the trigger, open the door, let the elevator run.
    walk(&mut app, player, 1.0, |body| body.pos.x >= 138.0);
    press_interact(&mut app);
    assert_eq!(door(&mut app), (true, false));
    assert!(app.world().resource::<Inventory>().contains("keycard"));
    assert!(fired(&mut app));
    frames_until(&mut app, "the last leg", |app| {
        only::<Elevator>(app).current == 3
    });

    let two = [40.0, 60.0];
    dir.write("map.tmj", tmj(&level, &embedded(), &vault(&two)));
    let reloaded = [ReloadEvent::MapReloaded { path: path.clone() }];
    assert_eq!(poll(&mut app), reloaded);
    assert!(app.world().resource::<Inventory>().contains("keycard"));
    assert!(all::<PickupItem>(&mut app).is_empty());
    assert_eq!(door(&mut app), (true, false));
    assert_eq!(cell(&app, 9, 1), TileKind::Empty);
    assert!(fired(&mut app));
    let lift = only::<Elevator>(&mut app);
    assert_eq!((lift.waypoints.len(), lift.current), (2, 1));
    assert!((40.0..=60.0).contains(&lift.pos.y), "at {}", lift.pos.y);
    frames(&mut app, 60);
    // Walking back into the trigger does not run it again.
    walk(&mut app, player, -1.0, |body| body.pos.x <= 112.0);
    assert_eq!(sent::<SceneActionEvent>(&app).len(), 1);

    // A new closed door over the player moves it next to the door.
    let stood = get::<PlatformerBody>(&app, player).pos;
    let col = (stood.x / TS) as usize;
    let mut objects = vault(&two);
    objects.push(shutter(col));
    dir.write("map.tmj", tmj(&level, &embedded(), &objects));
    assert_eq!(poll(&mut app), reloaded);
    assert_eq!(cell(&app, col, 1), TileKind::Solid);
    frames(&mut app, 15);
    let body = get::<PlatformerBody>(&app, player);
    let tilemap = &app.world().resource::<WorldMap>().tilemap;
    assert!(PlatformerBody::is_aabb_clear(
        tilemap,
        body.pos,
        body.active_half()
    ));
    assert!(body.grounded);
    let moved = body.pos.distance(stood);
    assert!(moved > 0.0 && moved <= 4.0 * TS, "moved {moved}");

    // The only free space of the next version is the one its closed door takes:
    // nothing of it is applied.
    let col = (body.pos.x / TS) as usize;
    let mut walled = [[1; WIDTH]; 12];
    walled[1][col] = 0;
    walled[2][col] = 0;
    let spawn_x = col as f32 * TS + 8.0;
    let objects = [
        object("PlayerSpawn", "spawn", (spawn_x, TS), (0.0, 0.0), &[]),
        shutter(col),
    ];
    let live_cells = cells(&app);
    let spawned = ids::<WorldEntity>(&mut app);
    let tiles = ids::<MapTileVisual>(&mut app);
    dir.write("map.tmj", tmj(&walled, &embedded(), &objects));
    assert_eq!(poll(&mut app), []);
    assert_eq!(cells(&app), live_cells);
    assert_eq!(ids::<WorldEntity>(&mut app), spawned);
    assert_eq!(ids::<MapTileVisual>(&mut app), tiles);
    assert_eq!(get::<PlatformerBody>(&app, player).pos, body.pos);
}

/// A file of the demo assets.
fn demo(file: &str) -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/demos/flashback"
    ))
    .join(file)
}

fn station_ldtk() -> WorldMap {
    load_ldtk(&demo("maps/titan_station.ldtk"), &LdtkMapping::default()).expect("LDtk map")
}

fn sorted_entities(map: &WorldMap) -> Vec<EntitySpawn> {
    let mut entities = map.entities.clone();
    entities.sort_by(|a, b| a.id.cmp(&b.id));
    entities
}

/// Tiles in an order that does not depend on the editor.
fn sorted_tiles(tiles: &[VisualTile]) -> Vec<VisualTile> {
    let mut tiles = tiles.to_vec();
    tiles.sort_by_key(|tile| (tile.row, tile.col, tile.src_px.y, tile.src_px.x));
    tiles
}

#[test]
fn titan_station_is_the_same_world_in_ldtk_and_tiled() {
    let ldtk = station_ldtk();
    let tiled =
        load_tiled(&demo("maps/titan_station.tmj"), &TiledMapping::default()).expect("Tiled map");

    let rooms = |map: &WorldMap| {
        let mut rooms = map.rooms.clone();
        rooms.sort_by(|a, b| a.id.cmp(&b.id));
        rooms
    };
    let room = |id: &str, x: f32| RoomBounds {
        id: id.into(),
        min: Vec2::new(x, 0.0),
        max: Vec2::new(x + 320.0, 192.0),
    };
    let expected = [
        room("Room_Jungle_Ledge", 0.0),
        room("Room_Station_Bay", 320.0),
    ];
    assert_eq!(rooms(&ldtk), expected);
    assert_eq!(rooms(&tiled), expected);

    assert_eq!((ldtk.tilemap.width, ldtk.tilemap.height), (40, 12));
    assert_eq!(ldtk.tile_size, tiled.tile_size);
    assert_eq!(ldtk.tilemap, tiled.tilemap);

    assert_eq!(ldtk.tilesets, tiled.tilesets);
    let names: Vec<&str> = ldtk.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Background", "Foreground"]);
    assert_eq!(ldtk.layers.len(), tiled.layers.len());
    for (a, b) in ldtk.layers.iter().zip(&tiled.layers) {
        assert_eq!(
            (&a.name, a.z_order, a.opacity, a.collision_synced),
            (&b.name, b.z_order, b.opacity, b.collision_synced)
        );
        assert_eq!(sorted_tiles(&a.tiles), sorted_tiles(&b.tiles), "{}", a.name);
    }

    let (a, b) = (sorted_entities(&ldtk), sorted_entities(&tiled));
    let kinds: Vec<(&str, &str)> = a.iter().map(|e| (e.id.as_str(), e.kind.as_str())).collect();
    assert_eq!(
        kinds,
        [
            ("door_bay", "Door"),
            ("elevator_bay", "Elevator"),
            ("pickup_beacon", "Pickup"),
            ("pickup_holocube", "Pickup"),
            ("pickup_keycard", "Pickup"),
            ("player_spawn", "PlayerSpawn"),
            ("switch_bay", "Switch"),
            ("switch_elev_local", "Switch"),
        ]
    );
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        assert_eq!((&a.id, &a.kind), (&b.id, &b.kind));
        assert!(
            a.pos.abs_diff_eq(b.pos, 1e-3),
            "{} at {} / {}",
            a.id,
            a.pos,
            b.pos
        );
        assert!(
            a.size.abs_diff_eq(b.size, 1e-3),
            "{}: {} / {}",
            a.id,
            a.size,
            b.size
        );
        assert_eq!(a.fields, b.fields, "{}", a.id);
    }

    let triggers = |map: &WorldMap| {
        let mut triggers = map.triggers.clone();
        triggers.sort_by(|a, b| a.id.cmp(&b.id));
        triggers
    };
    let ids: Vec<String> = triggers(&ldtk).into_iter().map(|t| t.id).collect();
    assert_eq!(ids, ["trig_enter_bay"]);
    assert_eq!(triggers(&ldtk), triggers(&tiled));
}

#[test]
fn walking_right_from_the_station_spawn_plays_the_prism_cutscene() {
    let map = station_ldtk();
    let spawn = map
        .entities
        .iter()
        .find(|entity| entity.kind == "PlayerSpawn")
        .expect("spawn")
        .pos;
    assert_eq!(spawn.y, TS);
    let (mut app, _) = game(map, spawn.x);
    let (def, base_dir) =
        load_cutscene_file(&demo("cutscenes/holocube_memory.cutscene.json")).expect("cutscene");
    app.world_mut()
        .resource_mut::<CutsceneLibrary>()
        .insert(def, base_dir);

    // 41 steps of 60 Hz stay under 0.7 s.
    pad(&mut app).move_x = 1.0;
    for _ in 0..41 {
        if director(&app).is_active() {
            break;
        }
        frame(&mut app);
    }
    assert!(app.world().resource::<Inventory>().contains("holocube"));
    assert!(director(&app).is_active());

    for name in ["pickup", "holocube_chime", "door_open"] {
        let bytes = fs::read(demo(&format!("sfx/{name}.wav"))).expect(name);
        validate_pcm_wav(&bytes).unwrap_or_else(|err| panic!("{name}.wav: {err}"));
    }
    for name in ["tileset", "explorer", "props", "holocube_bg"] {
        let bytes = fs::read(demo(&format!("{name}.png"))).expect(name);
        decode_png_bytes(&bytes).unwrap_or_else(|err| panic!("{name}.png: {err}"));
    }
}
