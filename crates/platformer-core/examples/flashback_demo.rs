//! Titan Station: a playable two-room showcase of `platformer-core`.
//!
//! ```sh
//! make demo
//! ```
//!
//! Controls: `A`/`D` or arrows move, `W`/`S` climb, crouch and pull up,
//! `Space`/`Z` jump (hold to reach a ledge), `X`/left `Shift` roll, `E`/`F`
//! interact, `C` switches the camera mode, `M` swaps the map between LDtk and
//! Tiled, `Space`/`Enter`/`Esc` skip a cutscene. Saved edits of the map, the
//! cutscene and the PNGs are picked up while the demo runs.
//!
//! Automation: `DEMO_MAP=ldtk|tmj`, `DEMO_CAM_MODE=room|smooth`,
//! `DEMO_ROOM=1|2`, `DEMO_AUTO_CUTSCENE=1`, `DEMO_WALK_PICKUP=1`, and
//! `DEMO_SCREENSHOT=<png>` with `DEMO_SHOT_DELAY=<secs>`, which renders
//! offscreen without a window or sound, saves one frame and exits.

use std::collections::HashMap;
use std::env;
use std::path::PathBuf;
use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::audio::{GlobalVolume, Volume};
use bevy::camera::{ImageRenderTarget, RenderTarget, ScalingMode};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::sprite::{Anchor, Text2dShadow};
use bevy::text::TextBackgroundColor;
use bevy::window::{ExitCondition, WindowResolution};
use bevy::winit::WinitPlugin;

use platformer_core::assets::{PngAssetCache, SpriteSheet};
use platformer_core::camera::{CameraMode, CameraRig, CameraTarget, find_room_for_point};
use platformer_core::cutscene::{
    CutsceneDirector, CutsceneInput, CutsceneLibrary, PlayCutsceneEvent, validate_pcm_wav,
};
use platformer_core::hot_reload::{HotReloadWatcher, MapLoaderConfig, ReloadEvent};
use platformer_core::interact::{
    DoorLockedEvent, Elevator, EntitySpriteRegistry, EntitySpriteSpec, Interactable,
    InteractableKind, Inventory, PickupEvent, PreservedWorldState, spawn_world_entities,
};
use platformer_core::ldtk::{LdtkMapping, load_ldtk};
use platformer_core::physics::{LedgeState, MoveInput, MoveResult, PhysicsConfig, PlatformerBody};
use platformer_core::tiled::{TiledMapping, load_tiled};
use platformer_core::tilemap::{
    CameraModePreset, FieldValue, MapLoadError, WorldMap, spawn_tilemap_visuals,
};
use platformer_core::{CoreSystemSet, PlatformerCorePlugin};

/// World pixels on screen, and screen pixels per world pixel.
const VIEW: Vec2 = Vec2::new(320.0, 192.0);
const SCALE: u32 = 4;

const PLAYER_Z: f32 = 250.0;
/// Where `DEMO_ROOM=2` puts the explorer: past the airlock, before the door.
const ROOM_2_ENTRANCE: Vec2 = Vec2::new(344.0, 16.0);
/// The physics keeps this gap under the feet; the sprite closes it.
const FEET_GAP: f32 = 0.05;

const CUTSCENE_ID: &str = "holocube_memory";
const CUTSCENE_FILE: &str = "cutscenes/holocube_memory.cutscene.json";
const IMAGES: [&str; 4] = [
    "tileset.png",
    "explorer.png",
    "props.png",
    "holocube_bg.png",
];

const LEFT: [KeyCode; 2] = [KeyCode::KeyA, KeyCode::ArrowLeft];
const RIGHT: [KeyCode; 2] = [KeyCode::KeyD, KeyCode::ArrowRight];
const UP: [KeyCode; 2] = [KeyCode::KeyW, KeyCode::ArrowUp];
const DOWN: [KeyCode; 2] = [KeyCode::KeyS, KeyCode::ArrowDown];
const JUMP: [KeyCode; 2] = [KeyCode::Space, KeyCode::KeyZ];
const ROLL: [KeyCode; 2] = [KeyCode::KeyX, KeyCode::ShiftLeft];
const INTERACT: [KeyCode; 2] = [KeyCode::KeyE, KeyCode::KeyF];
const SKIP: [KeyCode; 3] = [KeyCode::Space, KeyCode::Enter, KeyCode::Escape];

/// Frames of `props.png`.
const PICKUP_FRAMES: [(&str, u32); 3] = [("holocube", 0), ("keycard", 1), ("sector2_beacon", 6)];
const SWITCH_OFF: u32 = 2;
const SWITCH_ON: u32 = 3;
const DOOR: u32 = 4;
const DECK: u32 = 5;
const TELEPORTER: u32 = 7;

/// Seconds a HUD message stays up.
const NOTICE_SECS: f32 = 2.0;
/// HUD text is laid out at this size and scaled down, so it stays sharp.
const FONT_PX: f32 = 32.0;
const TEXT_SCALE: f32 = 0.25;

fn asset_root() -> PathBuf {
    let root = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/demos/flashback"
    ));
    root.canonicalize().unwrap_or(root)
}

fn asset(file: &str) -> PathBuf {
    asset_root().join(file)
}

/// The two editor formats of the same station.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MapFormat {
    Ldtk,
    Tiled,
}

impl MapFormat {
    fn other(self) -> Self {
        match self {
            Self::Ldtk => Self::Tiled,
            Self::Tiled => Self::Ldtk,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Ldtk => "LDTK",
            Self::Tiled => "TMJ",
        }
    }

    fn file_name(self) -> &'static str {
        match self {
            Self::Ldtk => "titan_station.ldtk",
            Self::Tiled => "titan_station.tmj",
        }
    }

    fn path(self) -> PathBuf {
        asset("maps").join(self.file_name())
    }

    fn loader(self) -> MapLoaderConfig {
        match self {
            Self::Ldtk => MapLoaderConfig::Ldtk(LdtkMapping::default()),
            Self::Tiled => MapLoaderConfig::Tiled(TiledMapping::default()),
        }
    }

    fn load(self) -> Result<WorldMap, MapLoadError> {
        match self {
            Self::Ldtk => load_ldtk(&self.path(), &LdtkMapping::default()),
            Self::Tiled => load_tiled(&self.path(), &TiledMapping::default()),
        }
    }
}

/// The map formats in play. They differ while a reload of the watched file is
/// pending or was rejected.
#[derive(Resource)]
struct Maps {
    live: MapFormat,
    watched: MapFormat,
}

/// The `DEMO_*` environment hooks.
#[derive(Resource, Clone)]
struct Options {
    map: MapFormat,
    smooth_camera: bool,
    second_room: bool,
    auto_cutscene: bool,
    walk_to_pickup: bool,
    screenshot: Option<PathBuf>,
    shot_delay: f32,
}

impl Options {
    fn from_env() -> Result<Self, String> {
        let choice = |name: &str, choices: [&str; 2]| match env::var(name) {
            Err(_) => Ok(false),
            Ok(value) if value == choices[0] => Ok(false),
            Ok(value) if value == choices[1] => Ok(true),
            Ok(value) => Err(format!(
                "{name} must be {} or {}, not {value:?}",
                choices[0], choices[1]
            )),
        };
        let shot_delay = match env::var("DEMO_SHOT_DELAY") {
            Err(_) => 0.6,
            Ok(value) => value
                .parse::<f32>()
                .ok()
                .filter(|secs| secs.is_finite() && *secs >= 0.0)
                .ok_or_else(|| format!("DEMO_SHOT_DELAY must be seconds, not {value:?}"))?,
        };
        Ok(Self {
            map: if choice("DEMO_MAP", ["ldtk", "tmj"])? {
                MapFormat::Tiled
            } else {
                MapFormat::Ldtk
            },
            smooth_camera: choice("DEMO_CAM_MODE", ["room", "smooth"])?,
            second_room: choice("DEMO_ROOM", ["1", "2"])?,
            auto_cutscene: choice("DEMO_AUTO_CUTSCENE", ["0", "1"])?,
            walk_to_pickup: choice("DEMO_WALK_PICKUP", ["0", "1"])?,
            screenshot: env::var_os("DEMO_SCREENSHOT").map(PathBuf::from),
            shot_delay,
        })
    }
}

#[derive(Component)]
struct Explorer;

#[derive(Resource)]
struct ExplorerSheet(SpriteSheet);

#[derive(Resource)]
struct Sounds {
    pickup: Option<Handle<AudioSource>>,
    door: Option<Handle<AudioSource>>,
}

fn main() -> AppExit {
    let options = match Options::from_env() {
        Ok(options) => options,
        Err(err) => {
            eprintln!("flashback_demo: {err}");
            return AppExit::error();
        }
    };
    let headless = options.screenshot.is_some();
    let window = (!headless).then(|| Window {
        title: "Titan Station - platformer-core demo".into(),
        resolution: WindowResolution::new(VIEW.x as u32 * SCALE, VIEW.y as u32 * SCALE),
        // Any other size would break the integer pixel scale.
        resizable: false,
        ..default()
    });
    let mut plugins = DefaultPlugins
        .set(ImagePlugin::default_nearest())
        .set(WindowPlugin {
            primary_window: window,
            exit_condition: if headless {
                ExitCondition::DontExit
            } else {
                ExitCondition::OnAllClosed
            },
            ..default()
        });
    if headless {
        plugins = plugins.disable::<WinitPlugin>();
    }

    let mut app = App::new();
    app.add_plugins(plugins);
    if headless {
        app.add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(GlobalVolume::new(Volume::SILENT))
        .add_systems(Update, capture.after(CoreSystemSet::Camera));
    }
    app.add_plugins(PlatformerCorePlugin)
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(Maps {
            live: options.map,
            watched: options.map,
        })
        .insert_resource(options)
        .init_resource::<Notice>()
        .add_systems(Startup, (setup_world, setup_screen).chain())
        .add_systems(
            Update,
            (read_input, toggle_camera, swap_map).in_set(CoreSystemSet::Input),
        )
        .add_systems(
            Update,
            (
                follow_reloads,
                play_sounds,
                show_entity_state,
                animate_explorer,
                snap_to_screen_pixels,
                update_hud,
                update_hud_items,
                update_prompt,
                update_notice,
            )
                .chain()
                .after(CoreSystemSet::Camera),
        )
        .run()
}

/// Loads the station, the cutscene and the sprites, spawns the explorer and
/// starts watching every file.
#[allow(clippy::too_many_arguments)]
fn setup_world(
    mut commands: Commands,
    options: Res<Options>,
    mut images: ResMut<Assets<Image>>,
    mut png_cache: ResMut<PngAssetCache>,
    mut sprites: ResMut<EntitySpriteRegistry>,
    mut library: ResMut<CutsceneLibrary>,
    mut inventory: ResMut<Inventory>,
    mut watcher: ResMut<HotReloadWatcher>,
    mut audio: ResMut<Assets<AudioSource>>,
    mut cutscenes: MessageWriter<PlayCutsceneEvent>,
) -> Result {
    register_props(&mut sprites);
    for file in IMAGES {
        if png_cache.load_png(&asset(file), &mut images).is_fallback {
            return Err(format!("cannot load {}", asset(file).display()).into());
        }
        watcher.watch_image(asset(file));
    }
    library.load_file(&asset(CUTSCENE_FILE))?;
    watcher.watch_cutscene(CUTSCENE_ID, asset(CUTSCENE_FILE));

    let mut map = options.map.load()?;
    let spawn = if options.second_room {
        // The door cannot be opened from this side without it.
        inventory.insert("keycard");
        ROOM_2_ENTRANCE
    } else {
        map.entities
            .iter()
            .find(|entity| entity.kind == "PlayerSpawn")
            .ok_or("the map has no PlayerSpawn")?
            .pos
    };
    let dependencies = map.dependencies.clone();
    spawn_tilemap_visuals(&mut commands, &map, &mut png_cache, &mut images);
    spawn_world_entities(
        &mut commands,
        &mut map,
        Some(&sprites),
        Some(&mut images),
        Some(&mut png_cache),
        &inventory,
        &PreservedWorldState::default(),
    );
    watcher.watch_map(options.map.path(), options.map.loader(), dependencies);
    commands.insert_resource(map);

    let sheet = SpriteSheet {
        image: png_cache
            .load_png(&asset("explorer.png"), &mut images)
            .handle,
        tile_size: UVec2::new(24, 32),
        columns: 8,
        rows: 2,
    };
    commands.spawn((
        Explorer,
        CameraTarget,
        PlatformerBody {
            pos: spawn,
            visual_offset: Vec2::new(0.0, -FEET_GAP),
            ..default()
        },
        MoveInput::default(),
        MoveResult::default(),
        Sprite {
            image: sheet.image.clone(),
            rect: Some(sheet.frame_rect_index(0)),
            ..default()
        },
        Anchor::BOTTOM_CENTER,
        Transform::from_translation(spawn.extend(PLAYER_Z)),
    ));
    commands.insert_resource(ExplorerSheet(sheet));
    commands.insert_resource(Sounds {
        pickup: load_sound("sfx/pickup.wav", &mut audio),
        door: load_sound("sfx/door_open.wav", &mut audio),
    });

    if options.auto_cutscene {
        cutscenes.write(PlayCutsceneEvent {
            id: CUTSCENE_ID.into(),
        });
    }
    Ok(())
}

fn props_frame(frame: u32) -> Rect {
    let min = Vec2::new(frame as f32 * 16.0, 0.0);
    Rect::from_corners(min, min + Vec2::splat(16.0))
}

fn register_props(sprites: &mut EntitySpriteRegistry) {
    let spec = |frame, size, anchor| EntitySpriteSpec {
        path: asset("props.png"),
        rect: Some(props_frame(frame)),
        size,
        anchor,
    };
    let tile = Vec2::splat(16.0);
    for (item, frame) in PICKUP_FRAMES {
        let pickup = spec(frame, tile, Anchor::BOTTOM_CENTER);
        sprites.register("Pickup", Some(item.into()), pickup);
    }
    for (kind, frame, size, anchor) in [
        ("Switch", SWITCH_OFF, tile, Anchor::BOTTOM_CENTER),
        ("Door", DOOR, Vec2::new(16.0, 32.0), Anchor::BOTTOM_CENTER),
        ("Elevator", DECK, Vec2::new(32.0, 8.0), Anchor::CENTER),
        ("Teleporter", TELEPORTER, tile, Anchor::BOTTOM_CENTER),
    ] {
        sprites.register(kind, None, spec(frame, size, anchor));
    }
}

/// A broken or missing sound leaves the demo silent, not broken.
fn load_sound(file: &str, audio: &mut Assets<AudioSource>) -> Option<Handle<AudioSource>> {
    let path = asset(file);
    let bytes = std::fs::read(&path)
        .map_err(|err| err.to_string())
        .and_then(|bytes| validate_pcm_wav(&bytes).map(|()| bytes));
    match bytes {
        Ok(bytes) => Some(audio.add(AudioSource {
            bytes: bytes.into(),
        })),
        Err(err) => {
            warn!("no sound from {}: {err}", path.display());
            None
        }
    }
}

/// The offscreen frame a `DEMO_SCREENSHOT` run saves.
#[derive(Resource)]
struct Capture {
    target: Handle<Image>,
    path: PathBuf,
    delay: f32,
    elapsed: f32,
    requested: bool,
    saved_for: f32,
}

/// Spawns the camera, already in place, and the HUD on top of it.
fn setup_screen(
    mut commands: Commands,
    options: Res<Options>,
    mut images: ResMut<Assets<Image>>,
    mut rig: ResMut<CameraRig>,
    world_map: Res<WorldMap>,
    explorer: Single<&PlatformerBody, With<Explorer>>,
) -> Result {
    let start = explorer.pos;
    let world = world_map.tilemap.world_size();
    let room = find_room_for_point(&world_map.rooms, start, world);
    let mut center = room.map_or(VIEW * 0.5, |room| (room.min + room.max) * 0.5);
    if options.smooth_camera {
        rig.mode = CameraModePreset::SmoothFollow.into();
        if let CameraMode::SmoothFollow { lookahead, .. } = rig.mode {
            // Otherwise the camera would glide in from the map corner.
            rig.settled_pos = start + lookahead;
            center = rig.settled_pos;
        }
    }
    let mut camera = commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::Fixed {
                width: VIEW.x,
                height: VIEW.y,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_translation(center.extend(0.0)),
    ));
    if let Some(path) = &options.screenshot {
        // A stale file would pass for the new frame.
        if let Err(err) = std::fs::remove_file(path)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(format!("cannot replace {}: {err}", path.display()).into());
        }
        let mut image = Image::new_target_texture(
            VIEW.x as u32 * SCALE,
            VIEW.y as u32 * SCALE,
            TextureFormat::Rgba8UnormSrgb,
            None,
        );
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let target = images.add(image);
        camera.insert(RenderTarget::Image(ImageRenderTarget {
            handle: target.clone(),
            scale_factor: 1.0,
        }));
        let capture = Capture {
            target,
            path: path.clone(),
            delay: options.shot_delay,
            elapsed: 0.0,
            requested: false,
            saved_for: 0.0,
        };
        camera.commands().insert_resource(capture);
    }
    let camera = camera.id();
    spawn_hud(&mut commands, camera);
    Ok(())
}

/// Saves the frame after the delay and exits once the file is there.
fn capture(
    time: Res<Time>,
    mut capture: ResMut<Capture>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    /// Seconds given to the file to reach the disk, and to appear at all.
    const FLUSH: f32 = 0.2;
    const TIMEOUT: f32 = 10.0;

    capture.elapsed += time.delta_secs();
    if !capture.requested {
        if capture.elapsed >= capture.delay {
            capture.requested = true;
            commands
                .spawn(Screenshot::image(capture.target.clone()))
                .observe(save_to_disk(capture.path.clone()));
        }
    } else if std::fs::metadata(&capture.path).is_ok_and(|file| file.len() > 0) {
        capture.saved_for += time.delta_secs();
        if capture.saved_for >= FLUSH {
            exit.write(AppExit::Success);
        }
    } else if capture.elapsed > capture.delay + TIMEOUT {
        error!("no screenshot at {}", capture.path.display());
        exit.write(AppExit::error());
    }
}

fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    options: Res<Options>,
    inventory: Res<Inventory>,
    mut cutscene: ResMut<CutsceneInput>,
    mut input: Single<&mut MoveInput, With<Explorer>>,
) {
    let axis = |negative, positive| {
        f32::from(i8::from(keys.any_pressed(positive)) - i8::from(keys.any_pressed(negative)))
    };
    input.move_x = axis(LEFT, RIGHT);
    input.move_y = axis(DOWN, UP);
    input.up_just_pressed = keys.any_just_pressed(UP);
    input.jump_held = keys.any_pressed(JUMP);
    input.jump_just_pressed = keys.any_just_pressed(JUMP);
    input.roll_just_pressed = keys.any_just_pressed(ROLL);
    input.interact_just_pressed = keys.any_just_pressed(INTERACT);
    cutscene.skip_just_pressed |= keys.any_just_pressed(SKIP);

    if options.walk_to_pickup && !inventory.contains("holocube") {
        input.move_x = 1.0;
    }
}

fn toggle_camera(keys: Res<ButtonInput<KeyCode>>, mut rig: ResMut<CameraRig>) {
    if keys.just_pressed(KeyCode::KeyC) {
        rig.mode = match rig.mode {
            CameraMode::RoomSnap { .. } => CameraModePreset::SmoothFollow.into(),
            CameraMode::SmoothFollow { .. } => CameraMode::RoomSnap {
                transition_secs: 0.35,
            },
        };
    }
}

fn swap_map(
    keys: Res<ButtonInput<KeyCode>>,
    mut maps: ResMut<Maps>,
    mut watcher: ResMut<HotReloadWatcher>,
) {
    if keys.just_pressed(KeyCode::KeyM) {
        // Away from the watched file, so a second press leaves a rejected one.
        maps.watched = maps.watched.other();
        let map = maps.watched;
        watcher.watch_map(map.path(), map.loader(), Vec::new());
        watcher.poll_now();
    }
}

/// The message under the top bar.
#[derive(Resource, Default)]
struct Notice {
    text: String,
    left: f32,
}

impl Notice {
    fn show(&mut self, text: String) {
        self.text = text;
        self.left = NOTICE_SECS;
    }
}

fn follow_reloads(
    mut reloads: MessageReader<ReloadEvent>,
    mut maps: ResMut<Maps>,
    mut notice: ResMut<Notice>,
) {
    for reload in reloads.read() {
        let path = match reload {
            ReloadEvent::MapReloaded { path } => {
                // Not `watched`: a press in the same frame may have moved it on.
                maps.live = if *path == MapFormat::Tiled.path() {
                    MapFormat::Tiled
                } else {
                    MapFormat::Ldtk
                };
                path
            }
            ReloadEvent::CutsceneReloaded { path, .. } | ReloadEvent::ImageReloaded { path } => {
                path
            }
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        notice.show(format!("RELOADED {name}"));
    }
}

fn play_sounds(
    mut commands: Commands,
    sounds: Res<Sounds>,
    mut pickups: MessageReader<PickupEvent>,
    interactables: Query<&Interactable>,
    mut doors: Local<HashMap<String, bool>>,
) {
    let mut play = |sound: &Option<Handle<AudioSource>>| {
        if let Some(sound) = sound {
            commands.spawn((AudioPlayer::new(sound.clone()), PlaybackSettings::DESPAWN));
        }
    };
    for _ in pickups.read() {
        play(&sounds.pickup);
    }
    for interactable in &interactables {
        if let InteractableKind::Door { open, .. } = interactable.kind {
            // By id, so that a door respawned open by a reload stays silent.
            let before = doors.insert(interactable.id.clone(), open);
            if open && before == Some(false) {
                play(&sounds.door);
            }
        }
    }
}

/// The core sets sprites only at spawn: hides open doors and shows the lever
/// position of the consoles, also right after a reload.
fn show_entity_state(mut entities: Query<(&Interactable, &mut Sprite, &mut Visibility)>) {
    for (interactable, mut sprite, mut visibility) in &mut entities {
        match interactable.kind {
            InteractableKind::Door { open, .. } => {
                visibility.set_if_neq(if open {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
            }
            InteractableKind::Switch { toggled, .. } => {
                let frame = props_frame(if toggled { SWITCH_ON } else { SWITCH_OFF });
                if sprite.rect != Some(frame) {
                    sprite.rect = Some(frame);
                }
            }
            InteractableKind::Teleporter { .. } => {}
        }
    }
}

/// Frame of `explorer.png` for the state of the body after `secs` of play.
fn explorer_frame(body: &PlatformerBody, roll_duration: f32, secs: f32) -> u32 {
    let step = |phase: f32| phase as u32 % 2;
    match body.ledge {
        LedgeState::Hanging { .. } => return 7,
        LedgeState::Climbing {
            elapsed, duration, ..
        } => return if elapsed < duration * 0.6 { 8 } else { 9 },
        LedgeState::None => {}
    }
    if body.rolling {
        11 + step((roll_duration - body.roll_timer) / 0.08)
    } else if body.on_ladder {
        13 + step(body.pos.y / 8.0)
    } else if !body.grounded {
        if body.vel.y > 0.0 { 5 } else { 6 }
    } else if body.crouching {
        10
    } else if body.vel.x.abs() > 5.0 {
        1 + (secs * 10.0) as u32 % 4
    } else if secs % 3.0 > 2.4 {
        15
    } else {
        0
    }
}

fn animate_explorer(
    time: Res<Time>,
    config: Res<PhysicsConfig>,
    sheet: Res<ExplorerSheet>,
    explorer: Single<(&PlatformerBody, &mut Sprite), With<Explorer>>,
) {
    let (body, mut sprite) = explorer.into_inner();
    let frame = explorer_frame(body, config.roll_duration, time.elapsed_secs());
    sprite.rect = Some(sheet.0.frame_rect_index(frame));
    sprite.flip_x = body.facing < 0.0;
}

fn on_screen_grid(value: f32) -> f32 {
    (value * SCALE as f32).round() / SCALE as f32
}

/// Keeps what moves on whole screen pixels, so that no texel changes size and
/// no seam opens between tiles.
#[allow(clippy::type_complexity)]
fn snap_to_screen_pixels(
    mut moving: Query<&mut Transform, Or<(With<Camera2d>, With<Explorer>, With<Elevator>)>>,
) {
    for mut transform in &mut moving {
        transform.translation.x = on_screen_grid(transform.translation.x);
        transform.translation.y = on_screen_grid(transform.translation.y);
    }
}

#[derive(Component)]
struct Hud;

#[derive(Component)]
struct RoomLabel;

#[derive(Component)]
struct StatusLabel;

#[derive(Component)]
struct PromptLabel;

#[derive(Component)]
struct NoticeLabel;

/// An inventory icon.
#[derive(Component)]
struct HudItem;

fn hud_text(text: &str, color: Color, anchor: Anchor, at: Vec3) -> impl Bundle {
    (
        Text2d::new(text),
        TextFont {
            font_size: FontSize::Px(FONT_PX),
            ..default()
        },
        TextColor(color),
        Text2dShadow {
            offset: Vec2::new(4.0, -4.0),
            color: Color::BLACK,
        },
        anchor,
        Transform::from_translation(at).with_scale(Vec3::new(TEXT_SCALE, TEXT_SCALE, 1.0)),
    )
}

/// Bars over the ceiling and floor rows, where they hide no action. `z` stays
/// in `[400, 450)`.
fn spawn_hud(commands: &mut Commands, camera: Entity) {
    let half = VIEW * 0.5;
    let bar = |height: f32, y: f32, z: f32| {
        (
            Sprite::from_color(
                Color::srgba(0.02, 0.03, 0.06, 0.78),
                Vec2::new(VIEW.x, height),
            ),
            Transform::from_xyz(0.0, y, z),
        )
    };
    let cyan = Color::srgb(0.45, 0.9, 1.0);
    let grey = Color::srgb(0.72, 0.76, 0.82);
    let top = half.y - 8.0;
    commands
        .spawn((
            Hud,
            ChildOf(camera),
            Visibility::default(),
            Transform::from_xyz(0.0, 0.0, 400.0),
        ))
        .with_children(|hud| {
            hud.spawn(bar(16.0, top, 0.0));
            // Stops under the elevator deck, which parks in the floor row.
            hud.spawn(bar(8.0, 4.0 - half.y, 0.1));
            let at = Vec3::new(4.0 - half.x, top, 1.0);
            hud.spawn((RoomLabel, hud_text("", cyan, Anchor::CENTER_LEFT, at)));
            let at = Vec3::new(half.x - 4.0, top, 1.1);
            hud.spawn((StatusLabel, hud_text("", grey, Anchor::CENTER_RIGHT, at)));
            let at = Vec3::new(0.0, 4.0 - half.y, 1.2);
            let hints = "A/D MOVE  W/S CLIMB  SPACE JUMP  X ROLL  E USE  C CAM  M MAP";
            hud.spawn(hud_text(hints, grey, Anchor::CENTER, at));

            let backing = TextBackgroundColor(Color::srgba(0.02, 0.03, 0.06, 0.9));
            let at = Vec3::new(0.0, 0.0, 2.0);
            let prompt = hud_text("", Color::WHITE, Anchor::BOTTOM_CENTER, at);
            hud.spawn((PromptLabel, prompt, backing, Visibility::Hidden));
            let at = Vec3::new(0.0, half.y - 19.0, 2.1);
            let yellow = Color::srgb(1.0, 0.85, 0.35);
            let notice = hud_text("", yellow, Anchor::TOP_CENTER, at);
            hud.spawn((NoticeLabel, notice, backing, Visibility::Hidden));
        });
}

/// What the HUD labels describe.
#[derive(SystemParam)]
struct Status<'w, 's> {
    world_map: Res<'w, WorldMap>,
    maps: Res<'w, Maps>,
    rig: Res<'w, CameraRig>,
    explorer: Single<'w, 's, &'static PlatformerBody, With<Explorer>>,
}

/// Room name and map and camera modes; the whole HUD hides during cutscenes.
fn update_hud(
    status: Status,
    director: Res<CutsceneDirector>,
    mut hud: Single<&mut Visibility, With<Hud>>,
    mut room_label: Single<&mut Text2d, (With<RoomLabel>, Without<StatusLabel>)>,
    mut status_label: Single<&mut Text2d, With<StatusLabel>>,
) {
    hud.set_if_neq(if director.is_active() {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
    let map = &status.world_map;
    let world = map.tilemap.world_size();
    // Outside all rooms the last name is kept.
    if let Some(room) = find_room_for_point(&map.rooms, status.explorer.pos, world) {
        let name = room.id.trim_start_matches("Room_").replace('_', " ");
        set_text(&mut room_label, name.to_uppercase());
    }
    let camera = match status.rig.mode {
        CameraMode::RoomSnap { .. } => "ROOM CAM",
        CameraMode::SmoothFollow { .. } => "SMOOTH CAM",
    };
    set_text(
        &mut status_label,
        format!("{}  {camera}", status.maps.live.label()),
    );
}

/// Writes only on change, to avoid laying the text out every frame.
fn set_text(label: &mut Mut<Text2d>, text: String) {
    if label.0 != text {
        label.0 = text;
    }
}

fn update_hud_items(
    mut commands: Commands,
    inventory: Res<Inventory>,
    sprites: Res<EntitySpriteRegistry>,
    mut images: ResMut<Assets<Image>>,
    mut png_cache: ResMut<PngAssetCache>,
    hud: Single<Entity, With<Hud>>,
    icons: Query<Entity, With<HudItem>>,
) {
    if !inventory.is_changed() {
        return;
    }
    for icon in &icons {
        commands.entity(icon).despawn();
    }
    let mut items: Vec<&String> = inventory.items.iter().collect();
    items.sort();
    let specs = items
        .into_iter()
        .filter_map(|item| sprites.resolve("Pickup", Some(item)));
    for (slot, spec) in specs.enumerate() {
        // Right of the longest room name.
        let at = Vec3::new(
            -76.0 + slot as f32 * 18.0,
            VIEW.y * 0.5 - 8.0,
            3.0 + slot as f32 * 0.1,
        );
        commands.spawn((
            HudItem,
            ChildOf(*hud),
            Sprite {
                image: png_cache.load_png(&spec.path, &mut images).handle,
                rect: spec.rect,
                custom_size: Some(spec.size),
                ..default()
            },
            Transform::from_translation(at),
        ));
    }
}

/// The interactable the next press would use, chosen as the core chooses it.
fn in_reach<'a>(
    from: Vec2,
    interactables: impl Iterator<Item = &'a Interactable>,
) -> Option<&'a Interactable> {
    interactables
        .filter(|target| match target.kind {
            InteractableKind::Switch {
                toggled, one_shot, ..
            } => !(one_shot && toggled),
            InteractableKind::Door { manual_open, .. } => manual_open,
            InteractableKind::Teleporter { .. } => true,
        })
        .filter(|target| from.distance(target.pos) <= target.radius)
        .min_by(|a, b| {
            let by_distance = from.distance(a.pos).total_cmp(&from.distance(b.pos));
            by_distance.then_with(|| a.id.cmp(&b.id))
        })
}

/// Floats the prompt of the interactable in reach above it.
fn update_prompt(
    explorer: Single<&PlatformerBody, With<Explorer>>,
    interactables: Query<&Interactable>,
    camera: Single<&Transform, (With<Camera2d>, Without<PromptLabel>)>,
    label: Single<(&mut Text2d, &mut Transform, &mut Visibility), With<PromptLabel>>,
) {
    let (mut text, mut transform, mut visibility) = label.into_inner();
    let Some(target) = in_reach(explorer.pos, interactables.iter()) else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    // An open door is closed by the same button; its prompt says how to open it.
    let (prompt, height) = match target.kind {
        InteractableKind::Door { open: true, .. } => ("CLOSE", 32.0_f32),
        InteractableKind::Door { .. } => (target.prompt.as_str(), 32.0),
        _ => (target.prompt.as_str(), 16.0),
    };
    let prompt = format!(" [E] {prompt} ");
    // The default font is monospaced, 0.6 em wide.
    let half_width = prompt.chars().count() as f32 * FONT_PX * TEXT_SCALE * 0.3;
    let above = target.pos + Vec2::new(0.0, height.max(26.0) + 4.0);
    let local = above - camera.translation.truncate();
    let limit = (VIEW.x * 0.5 - half_width - 2.0).max(0.0);
    transform.translation.x = on_screen_grid(local.x.clamp(-limit, limit));
    transform.translation.y = on_screen_grid(local.y.clamp(-VIEW.y * 0.5, VIEW.y * 0.5 - 28.0));
    set_text(&mut text, prompt);
    visibility.set_if_neq(Visibility::Inherited);
}

/// Shows reload and locked door messages for a while.
fn update_notice(
    time: Res<Time>,
    world_map: Res<WorldMap>,
    mut locked: MessageReader<DoorLockedEvent>,
    mut notice: ResMut<Notice>,
    label: Single<(&mut Text2d, &mut Visibility), With<NoticeLabel>>,
) {
    for event in locked.read() {
        let item = &event.required_item;
        // The pickup that grants the item knows its name.
        let name = world_map
            .entities
            .iter()
            .filter(|e| e.fields.get("item_id") == Some(&FieldValue::String(item.clone())))
            .find_map(|e| match e.fields.get("label") {
                Some(FieldValue::String(label)) => Some(label.clone()),
                _ => None,
            })
            .unwrap_or_else(|| item.to_uppercase());
        notice.show(format!("LOCKED - NEEDS {name}"));
    }
    let (mut text, mut visibility) = label.into_inner();
    notice.left = (notice.left - time.delta_secs()).max(0.0);
    if notice.left > 0.0 {
        set_text(&mut text, format!(" {} ", notice.text));
        visibility.set_if_neq(Visibility::Inherited);
    } else {
        visibility.set_if_neq(Visibility::Hidden);
    }
}
