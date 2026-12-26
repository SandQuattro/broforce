//! Headless scenarios that drive `PlatformerCorePlugin` through its schedule:
//! no window, camera plugins, render assets or audio.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use bevy::ecs::schedule::{LogLevel, ScheduleBuildSettings};
use bevy::prelude::*;
use platformer_core::assets::PngAssetCache;
use platformer_core::camera::{CameraRig, CameraShake};
use platformer_core::cutscene::{
    CutsceneDirector, CutsceneFinishedEvent, CutsceneInput, CutsceneLibrary, CutsceneOverlay,
    CutsceneSfxEntity, PlayCutsceneEvent, parse_cutscene_json,
};
use platformer_core::interact::{
    DoorLockedEvent, Elevator, EntitySpriteRegistry, Interactable, InteractableKind, Inventory,
    PendingSceneActions, PickupEvent, PickupItem, PreservedWorldState, SceneActionEvent,
    TriggerVolume, spawn_world_entities,
};
use platformer_core::physics::{
    MoveInput, MoveResult, MovingPlatforms, PhysicsClock, PlatformerBody,
};
use platformer_core::tilemap::{
    EntitySpawn, FieldValue, RoomBounds, SceneAction, TileKind, TileMap, TileMapDirty,
    TriggerEvent, TriggerZone, WorldMap,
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
