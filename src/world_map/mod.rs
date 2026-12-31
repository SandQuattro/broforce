//! `WorldMap3D`: the globe on which the player flies to the next territory.
//!
//! The map has two cameras of its own, one for the globe and one for its
//! interface; those of the game sleep. The original draws in gamma space, and
//! so do these cameras.

mod art;
mod clips;
mod downwash;
mod events;
mod figures;
mod gulls;
mod helicopter;
mod meter;
mod panel;
mod particles;
mod portal;
pub mod progress;
mod shadows;
mod ssao;

use std::f32::consts::TAU;

use bevy::audio::Volume;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{CompositingSpace, RenderTarget, ScalingMode};
use bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;

use crate::assets::hero_type_to_bro_id;
use crate::assets::world_map::{
    EMBERS, FIRE, MAGIC, PIECES, SMOKE, TERRITORIES, TerritoryDef, VARIANTS,
};
use crate::flight::{Flight, take_off};
use crate::flow::{LONGEST_STEP, MissionFail, Remains};
use crate::input::{PlayerInput, read_player_input};
use crate::layers::OffStage;
use crate::level::CampaignState;
use crate::menu::{GameScreen, MenuState, update_menu_and_pause};
use crate::parallax::ParallaxCamera;
use crate::player::BroUnlocks;
use crate::save::{CampaignProgress, GameSettings};
use crate::vfx::next_unit;
use art::{Art, MapMaterial, Shelf, load_hull};
use clips::move_limbs;
use downwash::{spawn_downwash, stir_up};
use events::{Change, Land, News, Props, change_lands, drop_flags, shown_before, tell_news};
use figures::{move_enemies, spawn_enemies};
use gulls::{move_gulls, spawn_gulls};
use helicopter::{Helicopter, Phase, Watcher, feels, look_rotation};
use meter::{Kind, Meter, draw_meter, spawn_meter};
use panel::{General, HALF_HEIGHT, Icon, Spot, View};
use particles::{Cloud, move_clouds, sources, spawn_cloud};
use portal::{Swirl, bend_picture, open_portal};
use progress::{
    Journey, State, States, is_covert, music, next_mission, seen_before_with, start_with,
    states_with, turn,
};

/// The layers after those of [`crate::layers::Layer`].
const GLOBE: usize = 4;
const INTERFACE: usize = 5;

/// `Fader`: a second takes so many times the black.
const FADE_IN: f32 = 3.0;
const FADE_OUT: f32 = 2.0;
/// Degrees of the rotors in a second.
const ROTOR_SPEED: f32 = 1000.0;
const ENGINE_VOLUME: f32 = 0.222;
const VOICE_VOLUME: f32 = 0.6;
const MUSIC_VOLUME: f32 = 0.33;
/// `musicFadeSpeed`; a layer rises a fifth faster than it falls.
const MUSIC_FADE: f32 = 0.2;
const MUSIC_RISE: f32 = 1.2;

pub struct WorldMapPlugin;

impl Plugin for WorldMapPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<MapMaterial>::default())
            .add_plugins(FullscreenMaterialPlugin::<Swirl>::default())
            .add_plugins(ssao::SsaoPlugin)
            .init_resource::<Shelf>()
            .init_resource::<Journey>()
            .add_systems(
                Update,
                (
                    (
                        open.run_if(not(resource_exists::<Globe>)),
                        read_player_input,
                        tell_news,
                        fly,
                        arrive,
                        (drop_flags, change_lands, move_enemies, move_gulls),
                        (open_portal, move_limbs, stir_up),
                        (draw_globe, draw_icons, draw_general, draw_meter),
                        bend_picture,
                        (move_clouds, speak, play_music),
                    )
                        .chain()
                        .run_if(is_shown),
                    close.run_if(resource_exists::<Globe>.and_then(not(is_shown))),
                )
                    .chain()
                    .after(update_menu_and_pause)
                    .before(take_off),
            );
    }
}

fn is_shown(screen: Res<GameScreen>) -> bool {
    *screen == GameScreen::Map
}

/// The state of the open map.
#[derive(Resource)]
struct Globe {
    /// `previousProperties`: what the player knew when the map opened.
    seen: States,
    states: States,
    news: News,
    changes: Vec<Change>,
    hulls: Vec<Vec<[Vec3; 3]>>,
    /// The territory under the helicopter, if it may land there.
    below: Option<usize>,
    /// The mission to which it has flown.
    mission: Option<usize>,
    /// The share of the black over the picture.
    black: f32,
    /// The cameras of the game, which sleep.
    sleepers: Vec<Entity>,
}

/// Everything that lives only while the map is open.
#[derive(Component)]
struct OnMap;

/// The part of the helicopter that leans.
#[derive(Component)]
struct Model;

#[derive(Component, Clone, Copy)]
enum Rotor {
    Main,
    Side,
}

/// `Outline`: the borders of a territory.
#[derive(Component)]
struct Border(usize);

#[derive(Component)]
struct InterfaceCamera;

/// The parts of an icon.
#[derive(Component, PartialEq)]
enum IconPart {
    Face,
    Arrow,
}

/// The parts of the general's appearance.
#[derive(Component, Clone, Copy)]
enum Part {
    Bottom,
    Top,
    Threat,
    Body,
    Head,
    Words,
}

/// The black over the picture.
#[derive(Component)]
struct Cover;

/// A layer of the music with its volume.
#[derive(Component)]
struct Layer(&'static str, f32);

#[derive(Component)]
struct Engine;

/// The general speaks.
#[derive(Component)]
struct Voice;

/// Plays the sounds of the events.
#[derive(SystemParam)]
struct Speaker<'w, 's> {
    commands: Commands<'w, 's>,
    files: Res<'w, AssetServer>,
    settings: Res<'w, GameSettings>,
}

impl Speaker<'_, '_> {
    fn play(&mut self, name: &str, volume: f32) -> Entity {
        let loudness = Volume::Linear(volume * self.settings.volume_scale());
        let clip = self.files.load(format!("local/map/{name}.wav"));
        let once = PlaybackSettings::DESPAWN.with_volume(loudness);
        self.commands
            .spawn((OnMap, AudioPlayer::new(clip), once))
            .id()
    }

    /// How a sound that has just begun is played.
    fn change(
        &mut self,
        sound: Entity,
        how: impl FnOnce(&mut PlaybackSettings) + Send + Sync + 'static,
    ) {
        let mut sound = self.commands.entity(sound);
        sound
            .entry::<PlaybackSettings>()
            .and_modify(move |mut settings| how(&mut settings));
    }

    /// One of the variants of a sound.
    fn one_of(&mut self, name: &str, volume: f32, seed: &mut u32) -> Entity {
        let count = VARIANTS.iter().find(|variants| variants.0 == name);
        let count = count.map_or(1, |variants| variants.1);
        let variant = (next_unit(seed) * count as f32) as u32;
        self.play(&format!("{name}_{variant}"), volume)
    }
}

/// `Random.onUnitSphere`.
fn any_direction(seed: &mut u32) -> Vec3 {
    let y = next_unit(seed) * 2.0 - 1.0;
    let around = Vec2::from_angle(next_unit(seed) * TAU) * (1.0 - y * y).sqrt();
    Vec3::new(around.x, y, around.y)
}

/// Debug hook: `BF_MAP=<id>` starts above a territory whose turn comes now,
/// after the liberation of the one before it.
fn debug_start(
    journey: &mut Journey,
    progress: &mut CampaignProgress,
    mut unlocks: Option<&mut BroUnlocks>,
    ironbro: bool,
) -> Option<&'static TerritoryDef> {
    let id = std::env::var("BF_MAP").ok()?;
    let norm = id.replace('_', "");
    let start = TERRITORIES
        .iter()
        .find(|def| def.id == id || def.id == norm)?;
    if let (Some(hero_type), Some(u)) = (start.required_hero, unlocks.as_deref_mut())
        && let Some(bro_id) = hero_type_to_bro_id(hero_type)
    {
        u.ensure_unlocked(bro_id);
    }
    if start.required_pickup != 0 {
        for def in TERRITORIES
            .iter()
            .filter(|def| def.unlocked_pickup == start.required_pickup)
        {
            while let Some(mission) = next_mission(def.territory, progress) {
                progress.completed_missions.push(mission);
            }
        }
    }
    let bros = unlocks.as_deref().map(|u| u.unlocked.as_slice());
    for def in TERRITORIES
        .iter()
        .filter(|def| !is_covert(def) && !def.is_white_house && def.turn < start.turn)
    {
        journey.seen = Some(states_with(progress, bros, ironbro));
        while let Some(mission) = next_mission(def.territory, progress) {
            progress.completed_missions.push(mission);
        }
    }
    Some(start)
}

#[allow(clippy::too_many_arguments)]
fn open(
    mut commands: Commands,
    mut journey: ResMut<Journey>,
    mut progress: ResMut<CampaignProgress>,
    mut unlocks: Option<ResMut<BroUnlocks>>,
    settings: Option<Res<GameSettings>>,
    mut remains: Remains,
    mut art: Art,
    mut speaker: Speaker,
    target: Query<&RenderTarget, With<ParallaxCamera>>,
    mut cameras: Query<(Entity, &mut Camera)>,
    mut seed: Local<u32>,
) {
    remains.clear(&mut commands);
    let mut sleepers = vec![];
    for (entity, mut camera) in &mut cameras {
        if std::mem::take(&mut camera.is_active) {
            sleepers.push(entity);
        }
    }
    let ironbro = settings.as_deref().is_some_and(|s| s.mode.is_ironbro());
    let start =
        debug_start(&mut journey, &mut progress, unlocks.as_deref_mut(), ironbro).or_else(|| {
            let bros = unlocks.as_deref().map(|u| u.unlocked.as_slice());
            start_with(*journey, &progress, bros, ironbro)
        });
    let bros = unlocks.as_deref().map(|u| u.unlocked.as_slice());
    let now = states_with(&progress, bros, ironbro);
    let seen = journey
        .seen
        .unwrap_or_else(|| seen_before_with(&progress, bros, ironbro));
    let shown = shown_before(&seen, &now);
    journey.seen = Some(shown);
    let hulls = TERRITORIES.iter().map(|def| {
        load_hull(def.id).unwrap_or_else(|err| {
            error!(%err, "the helicopter cannot land there");
            vec![]
        })
    });

    let helicopter = Helicopter::over(start.map(|def| Vec3::from(def.landing)));
    let target = target.single().ok();
    let mut watcher = Watcher::new(helicopter.place);
    let mut globe = Globe {
        seen,
        states: shown,
        news: News::new(&seen, &now),
        changes: vec![],
        hulls: hulls.collect(),
        below: None,
        mission: None,
        black: 1.0,
        sleepers,
    };
    let mut terror = 0;
    for (index, def) in TERRITORIES.iter().enumerate() {
        if !shown[index].is_open() {
            continue;
        }
        terror += def.terror;
        // The gate to Hell is always news; secret Muscle Temples show their glowing crate instead.
        if shown[index] != State::Hell && !def.is_secret {
            spawn_icon(&mut commands, &mut art, index);
        }
        // The aliens take their land again each time.
        if shown[index] == State::Infested {
            watcher.focus_on(def.centre.into());
            globe.change_land(index, State::Empty, State::Infested, &mut art, &mut speaker);
        }
    }
    spawn_cameras(&mut commands, &mut art, watcher, target);
    spawn_globe(&mut commands, &mut art, &seen);
    spawn_fires(&mut commands, &mut art, &mut seed);
    spawn_downwash(&mut commands, &mut art);
    spawn_enemies(&mut commands, &mut art, &mut seed);
    spawn_gulls(&mut commands, &mut art, &mut seed);
    spawn_helicopter(&mut commands, &mut art, helicopter);
    spawn_interface(&mut commands, &mut art);
    spawn_meter(
        &mut commands,
        Meter::new(Kind::of_turn(turn(&progress)), terror),
    );
    spawn_sounds(&mut commands, &speaker.files, &now);
    commands.insert_resource(globe);
}

fn spawn_cameras(
    commands: &mut Commands,
    art: &mut Art,
    watcher: Watcher,
    target: Option<&RenderTarget>,
) {
    let look = |order: isize, clear_color: ClearColorConfig, layer: usize| {
        let camera = Camera {
            order,
            clear_color,
            ..default()
        };
        let space = CompositingSpace::Srgb;
        let layer = RenderLayers::layer(layer);
        (Camera2d, camera, space, Msaa::Off, layer, OnMap)
    };
    let ocean = ClearColorConfig::Custom(Color::srgb(0.0, 0.048, 0.103));
    let view_depth = art.view_depth();
    commands.insert_resource(ssao::DepthImage(view_depth.clone()));
    let mut globe = commands.spawn((
        look(0, ocean, GLOBE),
        watcher,
        Transform::default(),
        Projection::Perspective(PerspectiveProjection {
            near: 0.3,
            far: 18.0,
            ..default()
        }),
        ssao::WorldMapSsao::new(30.0_f32.to_radians(), 16.0 / 9.0),
    ));
    // The glow around the globe and that over it, before the camera, which
    // looks along -z.
    let light = shadows::light(art.shadows());
    let depth_cam = ssao::depth_camera(view_depth);
    let mut glow = |name: &str, size: f32, distance: f32| {
        (
            thing(art.quad(Vec2::splat(size)), art.material(name)),
            Transform::from_xyz(0.0, 0.0, -distance),
        )
    };
    globe.with_children(|camera| {
        camera.spawn(glow("backgroundglow", 12.5, 16.62));
        camera.spawn(glow("worldglow", 30.0 * 0.288, 10.74));
        camera.spawn(light);
        camera.spawn(depth_cam);
    });
    if let Some(target) = target {
        globe.insert(target.clone());
    }
    let mut interface = commands.spawn((
        look(1, ClearColorConfig::None, INTERFACE),
        InterfaceCamera,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 2.0 * HALF_HEIGHT,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));
    if let Some(target) = target {
        interface.insert(target.clone());
    }
}

/// The layers of what casts a shadow.
fn casters() -> RenderLayers {
    RenderLayers::from_layers(&[GLOBE, shadows::CASTERS])
}

/// A mesh of the globe that casts a shadow.
fn solid(mesh: Handle<Mesh>, material: Handle<MapMaterial>) -> impl Bundle {
    (
        Mesh2d(mesh),
        MeshMaterial2d(material),
        NoFrustumCulling,
        OffStage,
        casters(),
    )
}

/// A mesh of the globe.
fn thing(mesh: Handle<Mesh>, material: Handle<MapMaterial>) -> impl Bundle {
    (
        Mesh2d(mesh),
        MeshMaterial2d(material),
        NoFrustumCulling,
        OffStage,
        RenderLayers::layer(GLOBE),
    )
}

fn spawn_globe(commands: &mut Commands, art: &mut Art, seen: &States) {
    for (group, material) in PIECES {
        let owner = group.rsplit_once('_').and_then(|(id, kind)| {
            let index = TERRITORIES.iter().position(|def| def.id == id)?;
            Some((index, kind))
        });
        let mesh = art.mesh(&format!("{group}__{material}"));
        let material = art.material(material);
        let casts = art.casts(&material);
        let piece = (thing(mesh, material), Transform::default(), OnMap);
        let mut piece = commands.spawn(piece);
        if casts {
            piece.insert(casters());
        }
        // What is seen of them follows from the state.
        match owner {
            Some((index, "outline")) => piece.insert((Border(index), Visibility::Hidden)),
            Some((index, "land")) => piece.insert(Land(index)),
            Some((index, kind)) => piece.insert((Props(index, kind), Visibility::Hidden)),
            None => &mut piece,
        };
    }
    // The flag of the last liberated territory is still to fall.
    for (def, state) in TERRITORIES.iter().zip(seen) {
        if *state == State::Liberated {
            spawn_flag(commands, art, def, def.flag.0.into());
        }
    }
}

/// The fires of a burning land, and the sparks above the training grounds.
fn spawn_fires(commands: &mut Commands, art: &mut Art, seed: &mut u32) {
    let mut spawn = |kind| {
        let clouds = sources(kind, Transform::default());
        clouds
            .map(|source| {
                let at = source.translation;
                let cloud = Cloud::new(kind, source).going_on(seed);
                (spawn_cloud(commands, art, cloud), at)
            })
            .collect::<Vec<(Entity, Vec3)>>()
    };
    let magics = spawn(&MAGIC);
    let fires = [&FIRE, &EMBERS, &SMOKE].map(&mut spawn).concat();
    for (magic, at) in magics {
        if let Some((index, _)) = TERRITORIES
            .iter()
            .enumerate()
            .filter(|(_, def)| def.is_secret)
            .min_by(|(_, a), (_, b)| {
                at.distance_squared(a.centre.into())
                    .total_cmp(&at.distance_squared(b.centre.into()))
            })
        {
            let look = (Props(index, "secret"), Visibility::Hidden);
            commands.entity(magic).insert(look);
        }
    }
    for (fire, at) in fires {
        if let Some((index, _)) = TERRITORIES
            .iter()
            .enumerate()
            .filter(|(_, def)| def.is_burning)
            .min_by(|(_, a), (_, b)| {
                at.distance_squared(a.centre.into())
                    .total_cmp(&at.distance_squared(b.centre.into()))
            })
        {
            let look = (Props(index, "burning"), Visibility::Hidden);
            commands.entity(fire).insert(look);
        }
    }
}

fn spawn_flag(commands: &mut Commands, art: &mut Art, def: &TerritoryDef, place: Vec3) -> Entity {
    let (_, turn, scale) = def.flag;
    let pole = art.material("worldprops_no_lightmap");
    commands
        .spawn((
            OnMap,
            Visibility::default(),
            Transform {
                translation: place,
                rotation: Quat::from_array(turn),
                scale: Vec3::splat(scale),
            },
            children![
                solid(art.mesh("flag_pole"), pole),
                solid(art.mesh("flag"), art.material("wavingflag")),
            ],
        ))
        .id()
}

/// The prefab `Helicopter` with the places and the turns of its parts.
fn spawn_helicopter(commands: &mut Commands, art: &mut Art, helicopter: Helicopter) {
    let metal = art.material("helicopter");
    let mut part = |name: &str| solid(art.mesh(name), metal.clone());
    let side = Quat::from_xyzw(0.491, 0.509, -0.491, 0.509);
    let quarter = std::f32::consts::FRAC_PI_2;
    let rotor = Transform::from_scale(Vec3::splat(3.333));
    commands.spawn((
        OnMap,
        helicopter,
        Visibility::default(),
        Transform::from_scale(Vec3::splat(0.25)),
        children![(
            Model,
            Visibility::default(),
            Transform::from_scale(Vec3::splat(3.0)),
            children![(
                part("helicopter"),
                Transform::from_xyz(0.0, 0.02, 0.0)
                    .with_rotation(Quat::from_rotation_y(-std::f32::consts::PI * 0.5)),
                children![
                    (
                        Rotor::Main,
                        Visibility::default(),
                        Transform::from_xyz(-0.049, 0.226, -0.002).with_scale(Vec3::splat(0.3)),
                        children![(
                            part("main_rotor"),
                            rotor.with_rotation(Quat::from_rotation_x(quarter)),
                        )],
                    ),
                    (
                        Visibility::default(),
                        Transform::from_xyz(-0.315, 0.059, 0.093)
                            .with_rotation(side.normalize())
                            .with_scale(Vec3::splat(0.3)),
                        children![(
                            Rotor::Side,
                            Visibility::default(),
                            Transform::default(),
                            children![(
                                part("side_rotor"),
                                rotor.with_rotation(Quat::from_rotation_y(quarter)),
                            )],
                        )],
                    ),
                ],
            )],
        )],
    ));
}

/// A picture of the interface.
fn picture(sprite: Sprite) -> impl Bundle {
    (sprite, OffStage, RenderLayers::layer(INTERFACE))
}

fn image(image: Handle<Image>, size: Vec2) -> Sprite {
    Sprite {
        image,
        custom_size: Some(size),
        ..default()
    }
}

/// Pixels of the texts in one unit: the sizes of the fonts of the original.
const WORDS: f32 = 1223.0 / 114.32;
const THREAT: f32 = 30.0 / 2.1;
const NUMBER: f32 = 30.0 / 4.5;

fn spawn_icon(commands: &mut Commands, art: &mut Art, territory: usize) {
    let def = &TERRITORIES[territory];
    let face = if is_covert(def) {
        "worldmap_terror_icon_orange"
    } else if def.is_infested {
        "worldmap_terror_icon_purple"
    } else {
        "worldmap_terror_icon"
    };
    let size = Vec2::splat(8.0);
    let face = image(art.sprite(face, false), size);
    let arrow = image(art.sprite("worldmaparrow", false), size);
    let number = art.sprite(&format!("level_{}", def.id), true);
    let number = image(number, Vec2::new(64.0, 40.0) / NUMBER);
    commands.spawn((
        OnMap,
        Icon::new(territory),
        Visibility::default(),
        Transform::default(),
        children![
            (
                IconPart::Face,
                picture(face),
                children![(picture(number), Transform::from_xyz(0.0, 0.0, 0.1))],
            ),
            (IconPart::Arrow, picture(arrow)),
        ],
    ));
}

fn spawn_interface(commands: &mut Commands, art: &mut Art) {
    let bar = || picture(Sprite::from_color(Color::BLACK, Vec2::new(235.0, 15.0)));
    let words = Vec2::new(1223.0, 139.0) / WORDS;
    let threat = Vec2::new(600.0, 48.0) / THREAT;
    let place = |x: f32, z: f32| (OnMap, Transform::from_xyz(x, 0.0, z));
    commands.spawn((OnMap, General::default()));
    commands.spawn((Part::Bottom, bar(), place(2.04, 2.0)));
    commands.spawn((Part::Top, bar(), place(2.0, 2.0)));
    let nothing = |size| picture(image(Handle::default(), size));
    commands.spawn((Part::Threat, nothing(threat), place(1.5, 4.0)));
    commands.spawn((Part::Words, nothing(words), place(0.0, 4.0)));
    let sheet = Vec2::new(1247.0, 192.0);
    let share = |left: f32, bottom: f32, size: Vec2| {
        let corner = Vec2::new(left, bottom) / sheet;
        corner.extend(0.0).extend(0.0) + (size / sheet).extend(0.0).extend(0.0).zwxy()
    };
    let sizes = [Vec2::new(227.0, 192.0), Vec2::splat(60.0)];
    let mut man = |part: Part, size: Vec2, look: Vec4, z: f32| {
        commands.spawn((
            part,
            Mesh2d(art.quad(size)),
            MeshMaterial2d(art.general(look)),
            NoFrustumCulling,
            OffStage,
            RenderLayers::layer(INTERFACE),
            place(0.0, z),
        ));
    };
    let body = Vec2::new(0.7982, 0.675) * 60.0;
    man(Part::Body, body, share(0.0, 0.0, sizes[0]), 3.0);
    let head = Vec2::splat(0.2109 * 60.0);
    man(Part::Head, head, share(227.0, 132.0, sizes[1]), 2.5);
    commands.spawn((
        Cover,
        picture(Sprite::from_color(Color::BLACK, Vec2::splat(400.0))),
        place(0.0, 10.0),
    ));
}

fn spawn_sounds(commands: &mut Commands, sounds: &AssetServer, states: &[State]) {
    let clip = |name: &str| AudioPlayer::new(sounds.load(format!("local/map/{name}.wav")));
    let quiet = PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0));
    commands.spawn((OnMap, Engine, clip("engine"), quiet));
    let mut layers = vec!["worldmap"];
    for (def, state) in TERRITORIES.iter().zip(states) {
        let layer = music(*state, def.territory.theme());
        if !layers.contains(&layer) {
            layers.push(layer);
        }
    }
    // They have one length and begin together, so they stay together.
    for layer in layers {
        let volume = if layer == "worldmap" {
            MUSIC_VOLUME
        } else {
            0.0
        };
        commands.spawn((OnMap, Layer(layer, volume), clip(layer), quiet));
    }
}

/// `Helicopter3D.Update` and `WorldCamera.LateUpdate`.
#[allow(clippy::too_many_arguments)]
fn fly(
    time: Res<Time>,
    input: Res<PlayerInput>,
    keys: Res<ButtonInput<KeyCode>>,
    progress: Res<CampaignProgress>,
    mut screen: ResMut<GameScreen>,
    mut globe: ResMut<Globe>,
    mut helicopter: Single<&mut Helicopter>,
    mut watcher: Single<&mut Watcher>,
    mut general: Single<&mut General>,
    mut icons: Query<&mut Icon>,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    if helicopter.phase == Phase::Flying {
        if keys.just_pressed(KeyCode::Escape) {
            *screen = GameScreen::MainMenu;
        }
        helicopter.fly(Vec2::new(input.move_x, input.move_y), dt);
        let below = globe.territory_below(helicopter.place);
        if below != globe.below {
            globe.below = below;
            match below {
                Some(index) => general.show(index),
                None => general.hide(),
            }
            for mut icon in &mut icons {
                if below == Some(icon.territory) {
                    icon.bounce();
                }
            }
        }
        // The keys that climb are those that jump.
        let jumps = input.jump_button_just_pressed && input.move_y <= 0.0;
        if let Some(index) = below
            && (input.fire_just_pressed || jumps)
            && watcher.follows()
        {
            helicopter.land_at(TERRITORIES[index].landing.into());
        }
    } else if helicopter.descend(dt)
        && let Some(index) = globe.below
    {
        globe.mission = next_mission(TERRITORIES[index].territory, &progress);
    }
    watcher.follow(helicopter.place, dt);
}

impl Globe {
    /// Of the territories in reach the one with the nearest centre.
    fn territory_below(&self, helicopter: Vec3) -> Option<usize> {
        let up = helicopter.normalize();
        let nearness = |index: &usize| Vec3::from(TERRITORIES[*index].centre).normalize().dot(up);
        (0..TERRITORIES.len())
            .filter(|&index| self.states[index].is_open() && feels(helicopter, &self.hulls[index]))
            .max_by(|a, b| nearness(a).total_cmp(&nearness(b)))
    }
}

/// `Fader`: the map comes out of the black, and goes into it for the mission.
#[derive(SystemParam)]
struct Mission<'w> {
    campaign: ResMut<'w, CampaignState>,
    journey: ResMut<'w, Journey>,
    menu: ResMut<'w, MenuState>,
    flight: ResMut<'w, Flight>,
    fail: ResMut<'w, MissionFail>,
    screen: ResMut<'w, GameScreen>,
}

fn arrive(
    time: Res<Time>,
    mut globe: ResMut<Globe>,
    mut cover: Single<&mut Sprite, With<Cover>>,
    mut next: Mission,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    globe.black = match globe.mission {
        None => (globe.black - FADE_IN * dt).max(0.0),
        Some(_) => (globe.black + FADE_OUT * dt).min(1.0),
    };
    cover.color.set_alpha(globe.black);
    if let Some(mission) = globe.mission
        && globe.black >= 1.0
    {
        next.campaign.index = mission;
        next.journey.is_on = true;
        next.journey.seen = Some(globe.states);
        next.menu.selected_mission = mission;
        next.menu.keep_bro_on_restart = true;
        next.flight.is_due = true;
        next.fail.restart = true;
        *next.screen = GameScreen::Playing;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_globe(
    time: Res<Time>,
    globe: Res<Globe>,
    mut art: Art,
    helicopter: Single<(&Helicopter, &mut Transform)>,
    model: Single<&mut Transform, (With<Model>, Without<Helicopter>)>,
    mut rotors: Query<(&Rotor, &mut Transform), (Without<Helicopter>, Without<Model>)>,
    camera: Single<
        (
            &Watcher,
            &Camera,
            &mut Transform,
            &mut Projection,
            &mut ssao::WorldMapSsao,
        ),
        (
            Without<Helicopter>,
            Without<Model>,
            Without<Rotor>,
            Without<ssao::DepthCamera>,
        ),
    >,
    mut depth_cams: Query<
        &mut Projection,
        (
            With<ssao::DepthCamera>,
            Without<Watcher>,
            Without<Helicopter>,
            Without<Model>,
            Without<Rotor>,
        ),
    >,
    mut borders: Query<(&Border, &mut Visibility)>,
) {
    let (helicopter, mut place) = helicopter.into_inner();
    place.translation = helicopter.place;
    place.rotation = helicopter.rotation();
    model.into_inner().rotation = helicopter.banking();
    let angle = (time.elapsed_secs_wrapped() * ROTOR_SPEED % 360.0).to_radians();
    for (rotor, mut place) in &mut rotors {
        place.rotation = match rotor {
            Rotor::Main => {
                Quat::from_rotation_y(angle) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
            }
            Rotor::Side => Quat::from_rotation_x(angle),
        };
    }
    art.bend_trees(helicopter.place);

    let (watcher, cam, mut view, mut projection, mut ssao_params) = camera.into_inner();
    view.rotation = look_rotation(-watcher.place(), Vec3::Y);
    view.translation = watcher.place() + watcher.jolt();
    // The world is left-handed, and the camera turns the picture back.
    view.scale = Vec3::new(1.0, 1.0, -1.0);
    let fov = watcher.field_of_view().to_radians();
    if let Projection::Perspective(lens) = &mut *projection {
        lens.fov = fov;
    }
    for mut depth_proj in &mut depth_cams {
        if let Projection::Perspective(lens) = &mut *depth_proj {
            lens.fov = fov;
        }
    }
    *ssao_params = ssao::WorldMapSsao::new(fov, aspect(cam));
    for (border, mut visibility) in &mut borders {
        visibility.set_if_neq(match globe.below == Some(border.0) {
            true => Visibility::Inherited,
            false => Visibility::Hidden,
        });
    }
}

/// The width of the picture of the interface in its heights.
fn aspect(camera: &Camera) -> f32 {
    let size = camera
        .logical_viewport_size()
        .unwrap_or(Vec2::new(16.0, 9.0));
    size.x / size.y
}

fn draw_icons(
    time: Res<Time>,
    camera: Single<&Camera, With<InterfaceCamera>>,
    watcher: Single<&Watcher>,
    mut icons: Query<(&mut Icon, &mut Transform, &Children)>,
    mut parts: Query<(&IconPart, &mut Transform, &mut Visibility), Without<Icon>>,
) {
    let view = View {
        place: watcher.place(),
        field: watcher.field_of_view(),
        aspect: aspect(&camera),
    };
    for (mut icon, mut place, children) in &mut icons {
        icon.step(time.delta_secs());
        // The jolt of the camera shakes the icons with the globe.
        let spot = view.spot(Vec3::from(TERRITORIES[icon.territory].centre) - watcher.jolt());
        let (at, shown, turn) = match spot {
            Spot::Icon(at) => (at, IconPart::Face, 0.0),
            Spot::Arrow(at, turn) => (at, IconPart::Arrow, turn),
        };
        // The later territories lie over the earlier ones.
        *place = Transform::from_translation(at.extend(1.0 + 0.05 * icon.territory as f32))
            .with_scale(Vec3::new(icon.scale, icon.scale, 0.1));
        let mut parts = parts.iter_many_mut(children);
        while let Some(Ok((part, mut place, mut visibility))) = parts.fetch_next() {
            place.rotation = Quat::from_rotation_z(turn);
            visibility.set_if_neq(match *part == shown {
                true => Visibility::Inherited,
                false => Visibility::Hidden,
            });
        }
    }
}

/// `WorldMapUICamera`: what a picture narrower than 16:9 changes.
const WIDE: f32 = 1.7777;

#[allow(clippy::type_complexity)]
fn draw_general(
    time: Res<Time>,
    camera: Single<&Camera, With<InterfaceCamera>>,
    mut general: Single<&mut General>,
    mut art: Art,
    mut parts: Query<(
        &Part,
        &mut Transform,
        Option<&mut Sprite>,
        Option<&MeshMaterial2d<MapMaterial>>,
    )>,
) {
    general.step(time.delta_secs());
    let heights = general.heights();
    let is_wide = aspect(&camera) >= WIDE;
    let aside = if is_wide { 0.0 } else { -12.0 };
    let id = TERRITORIES[general.about].id;
    for (part, mut place, sprite, material) in &mut parts {
        let place = &mut place.translation;
        match part {
            Part::Bottom => place.y = heights.bottom + 7.5,
            Part::Top => place.y = heights.top - 7.5,
            Part::Threat => place.y = heights.top - 8.9,
            Part::Body => (place.x, place.y) = (64.5 + aside, heights.general),
            Part::Head => {
                (place.x, place.y) = (66.48 + aside, heights.general + 13.92);
                if let Some(mut look) = material.and_then(|m| art.materials.get_mut(&m.0)) {
                    look.look.tiles.x = (227.0 + 60.0 * general.frame() as f32) / 1247.0;
                }
            }
            Part::Words => {
                place.x = 64.5 - 85.62 + if is_wide { 0.0 } else { 7.0 };
                place.y = heights.general - 11.47;
            }
        }
        if let Some(mut sprite) = sprite {
            let (name, size) = match part {
                Part::Threat => ("threat", Vec2::new(600.0, 48.0) / THREAT),
                Part::Words => {
                    let scale = if is_wide { 1.0 } else { 0.78 };
                    ("says", Vec2::new(1223.0, 139.0) / WORDS * scale)
                }
                _ => continue,
            };
            sprite.image = art.sprite(&format!("{name}_{id}"), true);
            sprite.custom_size = Some(size);
        }
    }
}

/// `GeneralUI.Update`: one sentence after another.
fn speak(
    general: Single<&General>,
    voices: Query<(), With<Voice>>,
    mut speaker: Speaker,
    mut seed: Local<u32>,
) {
    if general.talks() && voices.is_empty() {
        let voice = speaker.one_of("general", VOICE_VOLUME, &mut seed);
        speaker.commands.entity(voice).insert(Voice);
    }
}

/// `WorldMapMusic`: one layer of the music rises and the others fall.
fn play_music(
    time: Res<Time>,
    globe: Res<Globe>,
    settings: Res<GameSettings>,
    helicopter: Single<&Helicopter>,
    mut layers: Query<(&mut Layer, &mut AudioSink), Without<Engine>>,
    mut engine: Query<&mut AudioSink, With<Engine>>,
) {
    let loudness = settings.volume_scale();
    let wanted = globe.below.map_or("worldmap", |index| {
        music(globe.states[index], TERRITORIES[index].territory.theme())
    });
    let step = MUSIC_FADE * time.delta_secs();
    for (mut layer, mut sink) in &mut layers {
        let most = match layer.0 {
            "jungle" => MUSIC_VOLUME * 1.15,
            _ => MUSIC_VOLUME,
        };
        let change = if layer.0 == wanted {
            step * MUSIC_RISE
        } else {
            -step
        };
        layer.1 = (layer.1 + change).clamp(0.0, most);
        sink.set_volume(Volume::Linear(layer.1 * loudness));
    }
    for mut sink in &mut engine {
        sink.set_volume(Volume::Linear(ENGINE_VOLUME * loudness));
        sink.set_speed(helicopter.pitch());
    }
}

fn close(
    mut commands: Commands,
    globe: Res<Globe>,
    things: Query<Entity, With<OnMap>>,
    mut cameras: Query<&mut Camera>,
) {
    for entity in &things {
        commands.entity(entity).try_despawn();
    }
    for sleeper in &globe.sleepers {
        if let Ok(mut camera) = cameras.get_mut(*sleeper) {
            camera.is_active = true;
        }
    }
    commands.remove_resource::<Globe>();
}

#[cfg(test)]
mod tests {
    use bevy::app::TaskPoolPlugin;
    use bevy::audio::PlaybackMode;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::sprite_render::Material2d;

    use super::art::Paint;
    use super::clips::Limb;
    use super::events::FallingFlag;
    use super::figures::Enemy;
    use super::gulls::Gull;
    use super::portal::{Piece, Portal};
    use super::*;
    use crate::assets::world_map::{
        BLOOD, CHARGE, DOWNWASH, Emitter, FIREWORKS, FLASH, LANDING, LEAVES, ORBS, PORTAL, RIPPLES,
        SPECKS,
    };
    use crate::audio::MusicState;
    use crate::extraction::ExtractionState;
    use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, LevelMeta, Territory};
    use crate::parallax::ParallaxXOffset;
    use crate::vfx::DistortionWaves;
    use crate::weather::Weather;

    const FRAME: f32 = 1.0 / 60.0;

    fn missions(territory: Territory) -> impl Iterator<Item = usize> {
        (0..CAMPAIGN_MISSIONS.len()).filter(move |&i| CAMPAIGN_MISSIONS[i].territory == territory)
    }

    /// The real map, opened after these missions from a level.
    fn map_after(completed: impl IntoIterator<Item = usize>) -> App {
        map_on_the_way(completed, Journey::default())
    }

    fn map_on_the_way(completed: impl IntoIterator<Item = usize>, journey: Journey) -> App {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<Shader>()
            .init_asset::<AudioSource>()
            .init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<PlayerInput>()
            .init_resource::<GameSettings>()
            .init_resource::<MissionFail>()
            .init_resource::<ExtractionState>()
            .init_resource::<MusicState>()
            .init_resource::<ParallaxXOffset>()
            .init_resource::<DistortionWaves>()
            .init_resource::<CampaignState>()
            .init_resource::<MenuState>()
            .init_resource::<Flight>()
            .insert_resource(Weather::new(BiomeTheme::Jungle, &LevelMeta::default()))
            .insert_resource(CampaignProgress {
                completed_missions: completed.into_iter().collect(),
                ..default()
            })
            .insert_resource(GameScreen::Map)
            .insert_resource(journey)
            .add_plugins(WorldMapPlugin);
        let world = app.world_mut();
        world.spawn((ParallaxCamera, Camera::default(), Transform::default()));
        world.spawn((Name::new("soldier"), Transform::default()));
        frames(&mut app, 0.1);
        app
    }

    fn index_of(territory: Territory) -> usize {
        let mut all = TERRITORIES.iter();
        all.position(|def| def.territory == territory).unwrap()
    }

    /// The map as it opens when the last mission of a territory is done, and
    /// those of the earlier ones.
    fn map_after_liberation_of(freed: Territory) -> App {
        let earlier = TERRITORIES[..index_of(freed)].iter();
        let mut progress = CampaignProgress {
            completed_missions: earlier.flat_map(|def| missions(def.territory)).collect(),
            ..default()
        };
        let journey = Journey {
            is_on: true,
            freed: Some(freed),
            seen: Some(progress::states(&progress)),
        };
        progress.completed_missions.extend(missions(freed));
        map_on_the_way(progress.completed_missions, journey)
    }

    fn watcher(app: &mut App) -> Watcher {
        let mut watchers = app.world_mut().query::<&Watcher>();
        watchers.single(app.world()).unwrap().clone()
    }

    /// Until the camera is back above the helicopter.
    fn hear_the_news(app: &mut App) {
        for _ in 0..1200 {
            frames(app, FRAME);
            if watcher(app).follows() {
                return;
            }
        }
        panic!("the news do not end");
    }

    /// `BF_MAP=america`: the gate to Hell is the news.
    fn map_with_the_gate_to_hell() -> App {
        let mut app = map_after_liberation_of(Territory::Amazon);
        for _ in 0..1200 {
            frames(&mut app, FRAME);
            if count::<Portal>(&mut app) > 0 {
                return app;
            }
        }
        panic!("the gate stays closed");
    }

    /// Whether the camera looks down on the territory.
    fn sees(app: &mut App, territory: Territory) -> bool {
        let centre = Vec3::from(TERRITORIES[index_of(territory)].centre);
        watcher(app).place().angle_between(centre) < 0.02
    }

    fn frames(app: &mut App, seconds: f32) {
        for _ in 0..(seconds / FRAME).round() as u32 {
            let step = std::time::Duration::from_secs_f32(FRAME);
            app.world_mut().resource_mut::<Time>().advance_by(step);
            app.update();
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.clear();
        }
    }

    fn press(app: &mut App, keys: &[KeyCode]) {
        for &key in keys {
            let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            input.press(key);
        }
        frames(app, FRAME);
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        input.reset_all();
    }

    fn helicopter(app: &mut App) -> Helicopter {
        let mut helicopters = app.world_mut().query::<&Helicopter>();
        helicopters.single(app.world()).unwrap().clone()
    }

    /// Holds the arrow keys until the helicopter hovers over the territory.
    fn fly_to(app: &mut App, territory: Territory) {
        let goal = Vec3::from(TERRITORIES[index_of(territory)].landing).normalize();
        for _ in 0..1200 {
            let up = helicopter(app).up();
            let east = up.cross(Vec3::Y).dot(goal);
            let north = goal.y - up.y;
            if up.dot(goal) > 0.9999 {
                return;
            }
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            // The other side of the globe is reached by any way.
            if east.abs() > 0.005 || up.dot(goal) < 0.0 {
                keys.press(match east > 0.0 {
                    true => KeyCode::ArrowRight,
                    false => KeyCode::ArrowLeft,
                });
            }
            if north.abs() > 0.005 {
                keys.press(match north > 0.0 {
                    true => KeyCode::ArrowUp,
                    false => KeyCode::ArrowDown,
                });
            }
            frames(app, FRAME);
        }
        panic!("the helicopter does not arrive");
    }

    fn general_tells(app: &mut App) -> Option<Territory> {
        let below = app.world().resource::<Globe>().below;
        below.map(|index| TERRITORIES[index].territory)
    }

    fn camera_is_active(app: &mut App) -> bool {
        let mut cameras = app
            .world_mut()
            .query_filtered::<&Camera, With<ParallaxCamera>>();
        cameras.single(app.world()).unwrap().is_active
    }

    fn count<T: Component>(app: &mut App) -> usize {
        app.world_mut().query::<&T>().iter(app.world()).count()
    }

    #[test]
    fn a_landing_leads_to_the_first_mission_that_is_left() {
        let mut app = map_after([0, 1]);
        assert_eq!(count::<Name>(&mut app), 0, "the level is gone");
        assert!(!camera_is_active(&mut app));
        assert_eq!(general_tells(&mut app), None);

        fly_to(&mut app, Territory::Vietnam);
        assert_eq!(general_tells(&mut app), Some(Territory::Vietnam));
        press(&mut app, &[KeyCode::KeyZ]);
        assert_ne!(helicopter(&mut app).phase, Phase::Flying);
        // The way down takes three seconds, the black half a second.
        frames(&mut app, 3.0);
        while app.world().resource::<Globe>().mission.is_none() {
            frames(&mut app, FRAME);
        }
        frames(&mut app, 0.4);
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Map);
        frames(&mut app, 0.2);

        let world = app.world();
        assert_eq!(*world.resource::<GameScreen>(), GameScreen::Playing);
        assert_eq!(world.resource::<CampaignState>().index, 2);
        assert_eq!(world.resource::<MenuState>().selected_mission, 2);
        assert!(world.resource::<MenuState>().keep_bro_on_restart);
        assert!(world.resource::<MissionFail>().restart);
        assert!(world.resource::<Flight>().is_due);
        assert!(world.resource::<Journey>().is_on);
        assert!(!world.contains_resource::<Globe>());
        assert_eq!(count::<OnMap>(&mut app), 0);
        assert!(camera_is_active(&mut app));
    }

    #[test]
    fn the_glow_surrounds_the_globe() {
        let mut app = map_after([]);
        frames(&mut app, FRAME);
        let world = app.world_mut();
        let mut cameras = world.query_filtered::<(&Transform, &Children), With<Watcher>>();
        let (camera, glows) = cameras.single(world).unwrap();
        let eye = camera.translation;
        let glows: Vec<Entity> = glows.iter().collect();
        let glows = glows
            .into_iter()
            .filter(|glow| world.get::<Mesh2d>(*glow).is_some());
        let glows: Vec<Transform> = glows.map(|glow| *world.get(glow).unwrap()).collect();
        assert_eq!(glows.len(), 2);
        for glow in glows {
            let glow = camera.mul_transform(glow);
            let height = glow.translation.dot(eye.normalize());
            assert!(height < 6.0, "{height} of {}", eye.length());
        }
        assert!(
            matches!(
                world.query::<&ssao::WorldMapSsao>().single(world),
                Ok(params) if (params.intensity - ssao::INTENSITY).abs() < 1e-6
                    && (params.radius - ssao::RADIUS).abs() < 1e-6
            ),
            "globe camera carries ScreenSpaceAmbientObscurance parameters"
        );
        assert_eq!(
            world.query::<&ssao::DepthCamera>().iter(world).count(),
            1,
            "child SSAO depth camera mirrors the globe camera"
        );
    }

    #[test]
    fn what_is_solid_casts_a_shadow() {
        let mut app = map_after_liberation_of(Territory::Indonesia);
        let world = app.world_mut();
        let mut things = world.query::<(&RenderLayers, &MeshMaterial2d<MapMaterial>)>();
        let materials = world.resource::<Assets<MapMaterial>>();
        let light = RenderLayers::layer(shadows::CASTERS);
        let (mut casters, mut flags, mut rest) = (0, 0, vec![]);
        for (layers, material) in things.iter(world) {
            let material = materials.get(&material.0).unwrap();
            let is_shaded = [Paint::Lit, Paint::Tree, Paint::Water].contains(&material.paint);
            assert_eq!(material.shadows.is_some(), is_shaded);
            let is_flag = material.paint == Paint::Cloth;
            match (is_shaded || is_flag, layers.intersects(&light)) {
                (true, true) if is_flag => flags += 1,
                (true, true) => casters += 1,
                (false, false) => {}
                (_, casts) => rest.push((material.look.shadow.w, casts)),
            }
        }
        assert!(casters > 100 && flags > 0, "{casters} and {flags}");
        // The flat grass is cut out of its texture.
        assert!(matches!(rest[..], [(cut, false)] if cut > 0.0), "{rest:?}");
    }

    /// Whatever the camera sees of the globe is in the picture of the shadows,
    /// the nearer to the light the higher.
    #[test]
    fn the_light_sees_what_the_camera_sees() {
        let mut app = map_after([]);
        frames(&mut app, FRAME);
        let world = app.world_mut();
        let mut orders = world.query::<(&Camera, &RenderLayers)>();
        let mut order_of = |layer: usize| {
            let is_it = |camera: &(&Camera, &RenderLayers)| *camera.1 == RenderLayers::layer(layer);
            orders.iter(world).find(is_it).unwrap().0.order
        };
        assert!(order_of(shadows::CASTERS) < order_of(GLOBE), "it is first");
        let mut cameras = world.query::<(&Transform, &Projection, Option<&RenderTarget>)>();
        let mut seen_from = cameras.iter(world).filter(|camera| {
            let target = camera.2;
            matches!(camera.1, Projection::Orthographic(_))
                && matches!(target, Some(RenderTarget::Image(image)) if image.handle != Handle::default())
        });
        let (light, lens, _) = seen_from.next().unwrap();
        let (light, mut lens) = (*light, lens.clone());
        lens.update(2048.0, 2048.0);
        let mut eyes = world.query_filtered::<&Transform, With<Watcher>>();
        let eye = *eyes.single(world).unwrap();
        let light = eye.to_matrix() * light.to_matrix();
        let clip = lens.get_clip_from_view() * light.inverse();
        let up = eye.translation.normalize();
        let mut count = 0;
        for i in 0..2000 {
            let height = 1.0 - (i as f32 + 0.5) / 1000.0;
            let around = Vec2::from_angle(i as f32 * 2.4) * (1.0 - height * height).sqrt();
            let point = around.extend(height) * 5.5;
            if (eye.translation - point).dot(point) < 0.0 {
                continue;
            }
            let seen = clip.project_point3(point);
            assert!(seen.abs().max_element() < 1.0 && seen.z > 0.0, "{seen}");
            let above = clip.project_point3(point + light.z_axis.truncate() * 0.1);
            assert!(above.xy().distance(seen.xy()) < 1e-4 && above.z > seen.z);
            count += 1;
        }
        assert!(count > 500);
        // It comes from above and from behind the camera.
        assert!(light.z_axis.truncate().dot(up) > 0.7);
        let to_light = light.z_axis.truncate();
        assert!(to_light.dot(eye.rotation * Vec3::Y) > 0.6);
    }

    #[test]
    fn a_closed_territory_lets_nobody_land() {
        let mut app = map_after([]);
        fly_to(&mut app, Territory::Cambodia);
        assert_eq!(general_tells(&mut app), None);
        press(&mut app, &[KeyCode::KeyZ]);
        press(&mut app, &[KeyCode::Space]);
        assert_eq!(helicopter(&mut app).phase, Phase::Flying);
    }

    /// The key that climbs does not land the helicopter on its way.
    #[test]
    fn the_jump_lands_too_but_not_with_the_way_up() {
        let mut app = map_after([]);
        hear_the_news(&mut app);
        fly_to(&mut app, Territory::Vietnam);
        press(&mut app, &[KeyCode::Space, KeyCode::ArrowUp]);
        assert_eq!(helicopter(&mut app).phase, Phase::Flying);
        press(&mut app, &[KeyCode::Space]);
        assert_ne!(helicopter(&mut app).phase, Phase::Flying);
    }

    #[test]
    fn a_liberated_territory_has_its_flag_and_the_helicopter() {
        let mut app = map_after(missions(Territory::Vietnam));
        let vietnam = &TERRITORIES[0];
        assert_eq!(vietnam.territory, Territory::Vietnam);
        let place = helicopter(&mut app).up();
        assert!(place.angle_between(Vec3::from(vietnam.landing)) < 1e-3);
        assert_eq!(general_tells(&mut app), None, "nothing is left there");
        let mut poles = app.world_mut().query::<(&OnMap, &Transform)>();
        let flag = Vec3::from(vietnam.flag.0);
        let at_flag = |(_, place): &(&OnMap, &Transform)| place.translation == flag;
        assert_eq!(poles.iter(app.world()).filter(at_flag).count(), 1);
        // Cambodia and Indonesia are next.
        hear_the_news(&mut app);
        assert_eq!(count::<Icon>(&mut app), 2);
    }

    fn fallen_flags(app: &mut App) -> Vec<Vec3> {
        let mut flags = app
            .world_mut()
            .query_filtered::<&Transform, With<FallingFlag>>();
        let places = flags.iter(app.world()).map(|place| place.translation);
        places.collect()
    }

    fn terror(app: &mut App) -> u32 {
        let mut meters = app.world_mut().query::<&Meter>();
        meters.single(app.world()).unwrap().terror
    }

    #[test]
    fn the_flag_falls_before_the_next_enemies_come() {
        let mut app = map_after_liberation_of(Territory::Vietnam);
        let [sky, ground] = TERRITORIES[0].fall.map(Vec3::from);
        let [flag] = fallen_flags(&mut app)[..] else {
            panic!("one flag falls");
        };
        assert!(flag.distance(sky) < 1.0 && flag != sky, "{flag}");
        assert_eq!(terror(&mut app), 0);
        assert_eq!(count::<Icon>(&mut app), 0);
        frames(&mut app, 0.2);
        let [flag] = fallen_flags(&mut app)[..] else {
            panic!("it is in the air");
        };
        assert!(flag.distance(sky) > 1.0 && flag.distance(ground) > 1.0);
        frames(&mut app, FRAME);
        assert_eq!(watcher(&mut app).jolt(), Vec3::ZERO);
        let mut most = 0f32;
        for _ in 0..6 {
            frames(&mut app, FRAME);
            most = most.max(watcher(&mut app).jolt().length());
        }
        assert!(most > 0.1, "it hits the ground: {most}");
        assert!(fallen_flags(&mut app).is_empty(), "it has fallen");
        let mut poles = app
            .world_mut()
            .query_filtered::<&Transform, (With<OnMap>, With<Children>)>();
        let is_there = |place: &&Transform| place.translation.distance(ground) < 1e-3;
        assert_eq!(poles.iter(app.world()).filter(is_there).count(), 1);
        frames(&mut app, 1.2);
        assert!(sees(&mut app, Territory::Vietnam));

        // Two seconds later Cambodia is taken, and then Indonesia.
        frames(&mut app, 0.45);
        assert_eq!(count::<Icon>(&mut app), 1);
        assert_eq!(terror(&mut app), 150);
        frames(&mut app, 1.4);
        assert!(sees(&mut app, Territory::Cambodia));
        frames(&mut app, 0.3);
        assert_eq!(count::<Icon>(&mut app), 2);
        assert_eq!(terror(&mut app), 350);
        frames(&mut app, 1.3);
        assert!(sees(&mut app, Territory::Indonesia));
        assert!(!watcher(&mut app).follows());
        hear_the_news(&mut app);
        assert!(!sees(&mut app, Territory::Indonesia));
    }

    /// The enemies that are seen on a territory.
    fn garrison(app: &mut App, territory: Territory) -> Vec<(Entity, Transform)> {
        let spots = TERRITORIES[index_of(territory)].enemies;
        let mut enemies = app
            .world_mut()
            .query_filtered::<(Entity, &Transform, &Visibility), With<Enemy>>();
        let near = |place: &Transform| {
            let up = place.translation.normalize();
            let is_there = |&spot: &[f32; 3]| up.dot(Vec3::from(spot).normalize()) > 0.999_999;
            spots.iter().any(is_there)
        };
        enemies
            .iter(app.world())
            .filter(|(_, place, visibility)| near(place) && **visibility != Visibility::Hidden)
            .map(|(enemy, place, _)| (enemy, *place))
            .collect()
    }

    #[test]
    fn soldiers_come_with_the_terror() {
        let mut app = map_after_liberation_of(Territory::Cambodia);
        assert!(garrison(&mut app, Territory::Cambodia).is_empty());
        assert_eq!(garrison(&mut app, Territory::Indonesia).len(), 3);
        let mut app = map_after_liberation_of(Territory::Indonesia);
        assert!(garrison(&mut app, Territory::Indonesia).is_empty());
        assert!(garrison(&mut app, Territory::HongKong).is_empty());
        frames(&mut app, 2.2);
        let sizes = |app: &mut App| {
            let enemies = garrison(app, Territory::HongKong).into_iter();
            enemies.map(|enemy| enemy.1.scale.x).collect::<Vec<f32>>()
        };
        assert_eq!(sizes(&mut app).len(), 5);
        assert!(sizes(&mut app).iter().all(|s| (0.8..0.95).contains(s)));
        frames(&mut app, 1.0);
        assert_eq!(sizes(&mut app), [1.0; 5]);
    }

    /// The models look along `y`, forwards or backwards, and stand along `z`.
    #[test]
    fn soldiers_and_aliens_stand_and_look_at_the_helicopter() {
        for (territory, ahead, parts) in [
            (Territory::Vietnam, Vec3::NEG_Y, 1),
            (Territory::Congo, Vec3::Y, 2),
        ] {
            let earlier = TERRITORIES[..index_of(territory)].iter();
            let mut app = map_after(earlier.flat_map(|def| missions(def.territory)));
            hear_the_news(&mut app);
            let above = helicopter(&mut app).place;
            let mut children = app.world_mut().query::<&Children>();
            let enemies = garrison(&mut app, territory);
            assert_eq!(
                enemies.len(),
                TERRITORIES[index_of(territory)].enemies.len()
            );
            for (enemy, place) in enemies {
                let up = place.translation.normalize();
                assert!(place.rotation.mul_vec3(Vec3::Z).dot(up) > 0.999);
                let way = (above - place.translation).reject_from(up).normalize();
                let looks = place.rotation.mul_vec3(ahead).dot(way);
                assert!(looks > 0.999, "{territory:?}: {looks}");
                let children = children.query(app.world());
                assert_eq!(children.iter_descendants(enemy).count(), parts);
            }
        }
    }

    #[test]
    fn a_soldier_has_one_of_ten_cries() {
        let mut app = map_after([]);
        let cry = |mut speaker: Speaker| {
            let mut seed = 0;
            for _ in 0..200 {
                speaker.one_of("mook_huh", 1.0, &mut seed);
            }
        };
        app.world_mut().run_system_once(cry).unwrap();
        for variant in 0..10 {
            let count = sounds(&mut app, &format!("mook_huh_{variant}."));
            assert!((5..=40).contains(&count), "{variant}: {count}");
        }
    }

    /// How often a sound has begun.
    fn sounds(app: &mut App, name: &str) -> usize {
        let mut players = app.world_mut().query::<&AudioPlayer>();
        let files = app.world().resource::<AssetServer>();
        let is_it = |player: &&AudioPlayer| {
            let path = files.get_path(player.0.id());
            path.is_some_and(|path| path.to_string().contains(name))
        };
        players.iter(app.world()).filter(is_it).count()
    }

    #[test]
    fn the_gate_to_hell_bursts_open() {
        let mut app = map_with_the_gate_to_hell();
        let seen = |app: &mut App| {
            let mut pieces = app.world_mut().query::<(&Piece, &Visibility)>();
            let seen = pieces.iter(app.world());
            let seen = seen.filter(|piece| *piece.1 != Visibility::Hidden);
            seen.count()
        };
        let is_bent = |app: &mut App| count::<Swirl>(app) == 1;
        frames(&mut app, 0.5);
        assert_eq!(sounds(&mut app, "zap"), 1);
        assert_eq!(clouds(&mut app, &CHARGE).len(), 1);
        assert!(clouds(&mut app, &ORBS).is_empty());
        frames(&mut app, 3.4);
        assert_eq!(sounds(&mut app, "zap"), 11);
        assert_eq!(seen(&mut app), 0);
        assert_eq!(clouds(&mut app, &ORBS).len(), 1);
        assert_eq!(clouds(&mut app, &SPECKS).len(), 1);
        assert_eq!(clouds(&mut app, &FLASH)[0].0, 1);
        assert!(clouds(&mut app, &CHARGE)[0].0 > 0);
        assert_eq!(sounds(&mut app, "portal"), 0);
        assert!(!is_bent(&mut app) && watcher(&mut app).jolt() == Vec3::ZERO);

        frames(&mut app, 0.15);
        assert_eq!(sounds(&mut app, "zap"), 12);
        assert_eq!(sounds(&mut app, "portal_opens"), 1);
        assert_eq!(sounds(&mut app, "portal.wav"), 1);
        assert!(is_bent(&mut app) && watcher(&mut app).jolt() != Vec3::ZERO);
        assert_eq!(seen(&mut app), 2);
        let mut sounds = app.world_mut().query::<&PlaybackSettings>();
        let speeds = sounds.iter(app.world()).map(|sound| sound.speed);
        assert!(speeds.fold(0f32, f32::max) > 1.8, "the crackle rises");

        frames(&mut app, 1.1);
        assert!(!is_bent(&mut app));
        assert_eq!(seen(&mut app), 4, "the ring is gone");
        let mut looks =
            app.world_mut()
                .query::<(&MeshMaterial2d<MapMaterial>, Option<&Cloud>, Option<&Piece>)>();
        let materials = app.world().resource::<Assets<MapMaterial>>();
        let mut order_of = |is_it: &dyn Fn(Option<&Cloud>, Option<&Piece>) -> bool| {
            let mut looks = looks.iter(app.world());
            let look = looks.find(|look| is_it(look.1, look.2)).unwrap();
            materials.get(look.0).unwrap().depth_bias()
        };
        let mut cloud = |kind: &'static Emitter| {
            order_of(&|cloud, _| cloud.is_some_and(|cloud| std::ptr::eq(cloud.kind, kind)))
        };
        let (flash, orbs) = (cloud(&FLASH), cloud(&ORBS));
        let halo = order_of(&|_, piece| piece.is_some_and(|piece| piece.0 == "glow"));
        assert!(flash < halo && halo < orbs, "{flash}, {halo}, {orbs}");
        let place = Vec3::from(PORTAL.place);
        for (kind, count, middle) in [(&ORBS, 6, -0.03), (&SPECKS, 15, 0.34)] {
            let [cloud] = clouds(&mut app, kind)[..] else {
                panic!("one cloud of each kind");
            };
            assert!(cloud.0.abs_diff(count) < 3, "{} of {count}", cloud.0);
            let height = cloud.1.length() - place.length();
            assert!((height - middle).abs() < 0.22, "{height}");
            assert!(cloud.1.distance(place) < 0.6);
        }
        let hum = app.world().resource::<AssetServer>();
        let hum = hum.get_handle::<AudioSource>("local/map/portal.wav");
        let mut sounds = app.world_mut().query::<(&AudioPlayer, &PlaybackSettings)>();
        let mut sounds = sounds.iter(app.world());
        let hum = sounds.find(|sound| Some(&sound.0.0) == hum.as_ref());
        assert!(matches!(hum.unwrap().1.mode, PlaybackMode::Loop));
    }

    /// Where the picture is bent: between the edges of the quad.
    #[test]
    fn the_picture_is_bent_around_the_portal() {
        let mut app = map_with_the_gate_to_hell();
        frames(&mut app, 4.1);
        let world = app.world_mut();
        let mut eyes = world.query::<(&Swirl, &Transform, &Projection)>();
        let (swirl, view, lens) = eyes.single(world).unwrap();
        let clip = lens.get_clip_from_view() * view.to_matrix().inverse();
        let place = Transform::from_translation(PORTAL.place.into())
            .with_rotation(Quat::from_array(PORTAL.turn));
        // Its width in the scene of the original.
        let half = 3.1705 / 2.0 * PORTAL.scale;
        let depth = -0.379 * PORTAL.scale;
        for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (-0.5, -1.0)] {
            // The quad is turned upside down.
            let corner = Vec3::new(x * half, -y * half, depth);
            let seen = clip.project_point3(place.transform_point(corner));
            let quad = swirl.into_quad * seen.with_z(1.0);
            let quad = quad.xy() / quad.z;
            assert!(quad.distance(Vec2::new(x, y)) < 1e-3, "{quad}");
        }
    }

    #[test]
    fn soldiers_throw_themselves_down_before_the_helicopter() {
        let mut app = map_after([]);
        // How far the soldiers lean who are seen.
        let lies = |app: &mut App| {
            let mut limbs = app
                .world_mut()
                .query_filtered::<(&Transform, &ChildOf), With<Limb>>();
            let is_seen = |part: &ChildOf| {
                let figure = app.world().entity(part.parent());
                let visibility = figure.get::<Visibility>();
                figure.contains::<Enemy>() && visibility != Some(&Visibility::Hidden)
            };
            let seen = limbs.iter(app.world()).filter(|(_, part)| is_seen(part));
            let angle = |place: &Transform| place.rotation.to_axis_angle().1.to_degrees();
            seen.map(|(place, _)| angle(place)).fold(0f32, f32::max)
        };
        assert_eq!(garrison(&mut app, Territory::Vietnam).len(), 2);
        hear_the_news(&mut app);
        assert!(lies(&mut app) < 1.0, "they jump up and down");
        assert_eq!(sounds(&mut app, "mook_huh"), 0);
        fly_to(&mut app, Territory::Vietnam);
        frames(&mut app, 0.6);
        assert!(lies(&mut app) > 85.0);
        assert_eq!(sounds(&mut app, "mook_huh"), 2);
    }

    #[test]
    fn seagulls_fly_around_the_globe_and_die_in_the_rotor() {
        let mut app = map_after([]);
        let count = count::<Gull>(&mut app);
        assert!((20..=50).contains(&count), "{count}");
        frames(&mut app, 2.0);
        let mut gulls = app.world_mut().query_filtered::<&Transform, With<Gull>>();
        let place = gulls.iter(app.world()).next().unwrap().translation;
        assert!((place.length() - 5.8).abs() < 1e-3);
        hover_above(&mut app, place);
        frames(&mut app, FRAME);
        assert_eq!(self::count::<Gull>(&mut app), count - 1);
        assert_eq!(sounds(&mut app, "gull_splat"), 1);
        assert!(watcher(&mut app).jolt() != Vec3::ZERO);
        let [blood] = clouds(&mut app, &BLOOD)[..] else {
            panic!("it bleeds once");
        };
        assert_eq!(blood.0, 26);
        assert!(blood.1.distance(place) < 0.1);
        // The drops rise to the north wherever the gull is.
        frames(&mut app, 0.1);
        let rise = clouds(&mut app, &BLOOD)[0].1 - blood.1;
        assert!((0.05..0.15).contains(&rise.y), "{rise}");
        frames(&mut app, 1.1);
        assert!(clouds(&mut app, &BLOOD).is_empty());
    }

    fn hover_above(app: &mut App, place: Vec3) {
        let mut helicopters = app.world_mut().query::<&mut Helicopter>();
        let mut helicopter = helicopters.single_mut(app.world_mut()).unwrap();
        helicopter.place = place.normalize() * 5.9;
    }

    /// The numbers of the particles in the visible clouds of a kind, and the
    /// middles of these clouds.
    fn clouds(app: &mut App, kind: &'static Emitter) -> Vec<(usize, Vec3)> {
        let mut clouds = app.world_mut().query::<(&Cloud, Option<&Visibility>)>();
        let is_seen = |(cloud, visibility): &(&Cloud, Option<&Visibility>)| {
            std::ptr::eq(cloud.kind, kind) && *visibility != Some(&Visibility::Hidden)
        };
        let of = |cloud: &Cloud| {
            let count = cloud.particles.len();
            let sum: Vec3 = cloud.particles.iter().map(|p| p.place).sum();
            (count, sum / count as f32)
        };
        let seen = clouds.iter(app.world()).filter(is_seen);
        seen.map(|(cloud, _)| of(cloud)).collect()
    }

    #[test]
    fn a_new_flag_raises_dust_and_fireworks() {
        let mut app = map_after_liberation_of(Territory::Vietnam);
        let ground = Vec3::from(TERRITORIES[0].fall[1]);
        frames(&mut app, 0.2);
        assert!(clouds(&mut app, &LANDING).is_empty());
        frames(&mut app, 0.07);
        let [dust] = clouds(&mut app, &LANDING)[..] else {
            panic!("the flag has fallen");
        };
        assert_eq!(dust.0, 20);
        assert!(dust.1.distance(ground) < 0.4, "{}", dust.1.distance(ground));
        frames(&mut app, 0.15);
        let [rockets] = clouds(&mut app, &FIREWORKS)[..] else {
            panic!("there are fireworks");
        };
        assert_eq!(rockets.0, 30);
        let rises = (rockets.1 - ground).dot(ground.normalize());
        assert!((0.3..0.7).contains(&rises), "{rises}");
        frames(&mut app, 0.5);
        let rockets = clouds(&mut app, &FIREWORKS)[0].0;
        assert!(rockets > 4 * 30, "there are sparks: {rockets}");
        frames(&mut app, 2.0);
        assert!(clouds(&mut app, &LANDING).is_empty());
        assert!(clouds(&mut app, &FIREWORKS).is_empty());
    }

    #[test]
    fn india_burns_and_the_training_grounds_sparkle() {
        let fires = [&FIRE, &EMBERS, &SMOKE];
        let mut app = map_after([]);
        assert!(fires.iter().all(|kind| clouds(&mut app, kind).is_empty()));
        // Secret Muscle Temple sparks stay hidden until the temple opens (`ShowTerrorIcon`).
        assert!(clouds(&mut app, &MAGIC).is_empty());

        let india = index_of(Territory::India);
        let earlier = TERRITORIES[..india].iter();
        let mut app = map_after(earlier.flat_map(|def| missions(def.territory)));
        hear_the_news(&mut app);
        for (kind, count) in fires.into_iter().zip([5..=11, 3..=9, 5..=10]) {
            let fires = clouds(&mut app, kind);
            assert_eq!(fires.len(), 2);
            for (particles, place) in fires {
                assert!(count.contains(&particles), "{particles}");
                let centre = Vec3::from(TERRITORIES[india].centre);
                assert!(place.distance(centre) < 1.5, "{}", place.distance(centre));
            }
        }
    }

    #[test]
    fn new_guinea_burns_and_accepts_helicopter_landing() {
        let fires = [&FIRE, &EMBERS, &SMOKE];
        let ng = index_of(Territory::NewGuinea);
        let earlier = TERRITORIES[..ng].iter();
        let mut app = map_after(earlier.flat_map(|def| missions(def.territory)));
        hear_the_news(&mut app);
        for kind in fires {
            let clouds = clouds(&mut app, kind);
            assert_eq!(clouds.len(), 3, "New Guinea has 3 burning particle spots");
            let centre = Vec3::from(TERRITORIES[ng].centre);
            for (particles, place) in clouds {
                assert!(particles >= 2, "{particles}");
                assert!(place.distance(centre) < 1.5, "{}", place.distance(centre));
            }
        }
        fly_to(&mut app, Territory::NewGuinea);
        assert_eq!(general_tells(&mut app), Some(Territory::NewGuinea));
        press(&mut app, &[KeyCode::KeyZ]);
        assert_ne!(helicopter(&mut app).phase, Phase::Flying);
        frames(&mut app, 3.0);
        while app.world().resource::<Globe>().mission.is_none() {
            frames(&mut app, FRAME);
        }
        let first_ng = CAMPAIGN_MISSIONS
            .iter()
            .position(|m| m.id == "level_ng_bombardment")
            .unwrap();
        assert_eq!(app.world().resource::<Globe>().mission, Some(first_ng));
    }

    #[test]
    fn kazakhstan_opens_and_accepts_helicopter_landing() {
        let kz = index_of(Territory::Kazakhstan);
        let earlier = TERRITORIES[..kz].iter();
        let mut app = map_after(earlier.flat_map(|def| missions(def.territory)));
        hear_the_news(&mut app);
        assert_eq!(garrison(&mut app, Territory::Kazakhstan).len(), 6);
        fly_to(&mut app, Territory::Kazakhstan);
        assert_eq!(general_tells(&mut app), Some(Territory::Kazakhstan));
        press(&mut app, &[KeyCode::KeyZ]);
        assert_ne!(helicopter(&mut app).phase, Phase::Flying);
        frames(&mut app, 3.0);
        while app.world().resource::<Globe>().mission.is_none() {
            frames(&mut app, FRAME);
        }
        let first_kz = CAMPAIGN_MISSIONS
            .iter()
            .position(|m| m.id == "level_kz_sawmill")
            .unwrap();
        assert_eq!(app.world().resource::<Globe>().mission, Some(first_kz));
    }

    #[test]
    fn the_rotor_stirs_up_leaves_or_dust_and_the_sea() {
        let mut app = map_after([]);
        let mut stirred_above = |place: [f32; 3]| {
            hover_above(&mut app, place.into());
            frames(&mut app, 1.0);
            [&LEAVES, &DOWNWASH, &RIPPLES].map(|kind| clouds(&mut app, kind)[0].0)
        };
        let [leaves, dust, ripples] = stirred_above([-5.765, -1.021, -0.734]);
        assert_eq!((leaves, dust), (0, 0));
        assert!((8..=12).contains(&ripples), "{ripples}");
        let landing = |territory| TERRITORIES[index_of(territory)].landing;
        let [leaves, dust, _] = stirred_above(landing(Territory::Indonesia));
        assert_eq!(dust, 0);
        assert!((80..=120).contains(&leaves), "{leaves}");
        let [leaves, dust, _] = stirred_above(landing(Territory::Vietnam));
        assert_eq!(leaves, 0);
        assert!((20..=35).contains(&dust), "{dust}");

        // The sea is a little below the ground, and the leaves are blown down.
        let place = helicopter(&mut app).place;
        let ripples = clouds(&mut app, &RIPPLES)[0].1;
        assert!(ripples.distance(place.normalize() * 5.02) < 0.05);
        let dust = clouds(&mut app, &DOWNWASH)[0].1;
        assert!(
            dust.length() > 5.2 && dust.length() < 5.7,
            "{}",
            dust.length()
        );
    }

    /// The camera must be back above the helicopter.
    #[test]
    fn nobody_lands_during_the_news() {
        let mut app = map_after_liberation_of(Territory::Vietnam);
        frames(&mut app, 2.2);
        fly_to(&mut app, Territory::Cambodia);
        assert_eq!(general_tells(&mut app), Some(Territory::Cambodia));
        assert!(!watcher(&mut app).follows());
        press(&mut app, &[KeyCode::KeyZ]);
        assert_eq!(helicopter(&mut app).phase, Phase::Flying);
        hear_the_news(&mut app);
        press(&mut app, &[KeyCode::KeyZ]);
        assert_ne!(helicopter(&mut app).phase, Phase::Flying);
    }

    /// The buildings of a territory that are seen, with their sizes.
    fn buildings(app: &mut App, territory: Territory) -> Vec<(&'static str, f32)> {
        let mut props = app.world_mut().query::<(&Props, &Transform, &Visibility)>();
        let index = index_of(territory);
        let mut seen: Vec<_> = props
            .iter(app.world())
            .filter(|(props, _, visibility)| props.0 == index && **visibility != Visibility::Hidden)
            .map(|(props, place, _)| (props.1, place.scale.x))
            .collect();
        seen.sort_by_key(|&(kind, _)| kind);
        seen.dedup();
        seen
    }

    /// The share of the new land while it changes, or its material.
    fn land(app: &mut App, territory: Territory) -> Result<f32, String> {
        let mut lands = app
            .world_mut()
            .query::<(&Land, &MeshMaterial2d<MapMaterial>)>();
        let index = index_of(territory);
        let mut lands = lands.iter(app.world());
        let handle = &lands.find(|(land, _)| land.0 == index).unwrap().1.0;
        let materials = app.world().resource::<Assets<MapMaterial>>();
        let material = materials.get(handle).unwrap();
        match material.paint {
            Paint::Changing => Ok(material.look.tiles.w),
            _ => Err(format!("{:?}", material.look.rim)),
        }
    }

    #[test]
    fn the_aliens_grow_over_their_land() {
        use Territory::Congo;
        let mut app = map_after_liberation_of(Territory::Panama);
        let normal = land(&mut app, Congo).unwrap_err();
        assert_eq!(buildings(&mut app, Congo), [("normal", 1.0)]);
        // After the flag of Panama.
        frames(&mut app, 2.9);
        let share = land(&mut app, Congo).unwrap();
        assert!(share > 0.4 && share < 0.55, "{share}");
        let [(alien, size), trees] = buildings(&mut app, Congo)[..] else {
            panic!("both are seen");
        };
        assert_eq!((alien, trees), ("alien", ("normal", 1.0)));
        assert!(size > 0.93 && size < 0.98, "{size}");
        frames(&mut app, 1.2);
        assert_eq!(buildings(&mut app, Congo), [("alien", 1.0)]);
        assert_ne!(land(&mut app, Congo).unwrap_err(), normal);
        // Panama has never changed.
        assert_eq!(land(&mut app, Territory::Panama).unwrap_err(), normal);
    }

    #[test]
    fn a_liberated_land_turns_green_again() {
        use Territory::Congo;
        let mut app = map_after_liberation_of(Congo);
        let share = land(&mut app, Congo).unwrap();
        assert!(share > 0.9 && share < 1.0, "{share}");
        assert_eq!(buildings(&mut app, Congo).len(), 2);
        frames(&mut app, 1.0);
        let share = land(&mut app, Congo).unwrap();
        assert!(share > 0.4 && share < 0.55, "{share}");
        frames(&mut app, 1.0);
        assert_eq!(buildings(&mut app, Congo), [("normal", 1.0)]);
        assert!(land(&mut app, Congo).is_err());
    }

    /// The map keeps what the player has seen since the last landing.
    #[test]
    fn the_news_are_told_again_until_a_landing() {
        let mut app = map_after([]);
        let seen = |app: &App| app.world().resource::<Journey>().seen.unwrap()[0];
        assert_eq!(app.world().resource::<Globe>().states[0], State::Terrorists);
        assert_eq!(seen(&app), State::Empty);
        hear_the_news(&mut app);
        press(&mut app, &[KeyCode::Escape]);
        *app.world_mut().resource_mut::<GameScreen>() = GameScreen::Map;
        frames(&mut app, 0.1);
        assert!(!watcher(&mut app).follows(), "Vietnam again");
        assert_eq!(count::<Icon>(&mut app), 1);
        hear_the_news(&mut app);

        fly_to(&mut app, Territory::Vietnam);
        press(&mut app, &[KeyCode::KeyZ]);
        frames(&mut app, 5.0);
        assert!(!app.world().contains_resource::<Globe>());
        assert_eq!(seen(&app), State::Terrorists);
        *app.world_mut().resource_mut::<GameScreen>() = GameScreen::Map;
        frames(&mut app, 0.1);
        assert!(watcher(&mut app).follows(), "nothing is new");
        assert_eq!(count::<Icon>(&mut app), 1);
        assert_eq!(terror(&mut app), 100);
    }

    #[test]
    fn hell_and_the_aliens_come_again_with_every_map() {
        let mut app = map_after_liberation_of(Territory::Amazon);
        hear_the_news(&mut app);
        let again = |app: &mut App, open: &[Territory]| {
            let mut journey = *app.world().resource::<Journey>();
            journey.seen = Some(app.world().resource::<Globe>().states);
            let missions = app.world().resource::<CampaignProgress>();
            let missions = missions.completed_missions.clone();
            let mut app = map_on_the_way(missions, journey);
            assert!(!watcher(&mut app).follows());
            assert_eq!(count::<Icon>(&mut app), open.len());
            let terror_before: u32 = open.iter().map(|&t| TERRITORIES[index_of(t)].terror).sum();
            assert_eq!(terror(&mut app), terror_before);
            app
        };
        let mut hell = again(&mut app, &[Territory::America]);
        frames(&mut hell, 1.5);
        assert!(sees(&mut hell, Territory::America));

        let mut app = map_after_liberation_of(Territory::Panama);
        hear_the_news(&mut app);
        let mut congo = again(&mut app, &[Territory::Congo, Territory::Hawaii]);
        assert!(land(&mut congo, Territory::Congo).is_ok());
        assert!(land(&mut congo, Territory::Hawaii).is_ok());
        frames(&mut congo, 1.1);
        assert!(watcher(&mut congo).follows());
    }

    #[test]
    fn the_general_speaks_one_sentence_after_another() {
        let mut app = map_after([]);
        hear_the_news(&mut app);
        assert_eq!(count::<Voice>(&mut app), 0);
        fly_to(&mut app, Territory::Vietnam);
        frames(&mut app, 0.5);
        assert_eq!(count::<Voice>(&mut app), 1);
        let mut voices = app.world_mut().query_filtered::<Entity, With<Voice>>();
        let voice = voices.single(app.world()).unwrap();
        app.world_mut().despawn(voice);
        frames(&mut app, 0.1);
        assert_eq!(count::<Voice>(&mut app), 1, "the next one");
        frames(&mut app, 2.0);
        let voice = voices.single(app.world()).unwrap();
        app.world_mut().despawn(voice);
        frames(&mut app, 0.1);
        assert_eq!(count::<Voice>(&mut app), 0, "he has said enough");
    }

    #[test]
    fn escape_leads_to_the_menu() {
        let mut app = map_after([]);
        press(&mut app, &[KeyCode::Escape]);
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::MainMenu);
        assert!(!app.world().contains_resource::<Globe>());
        assert_eq!(count::<OnMap>(&mut app), 0);
        assert!(camera_is_active(&mut app));
        assert!(!app.world().resource::<MissionFail>().restart);
    }
}
