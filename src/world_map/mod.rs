//! `WorldMap3D`: the globe on which the player flies to the next territory.
//!
//! The map has two cameras of its own, one for the globe and one for its
//! interface; those of the game sleep. The original draws in gamma space, and
//! so do these cameras.

mod art;
mod helicopter;
mod panel;
pub mod progress;

use bevy::audio::Volume;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{CompositingSpace, RenderTarget, ScalingMode};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;

use crate::assets::world_map::{PIECES, TERRITORIES, TerritoryDef};
use crate::flight::{Flight, take_off};
use crate::flow::{LONGEST_STEP, MissionFail, Remains};
use crate::input::{PlayerInput, read_player_input};
use crate::layers::OffStage;
use crate::level::CampaignState;
use crate::menu::{GameScreen, MenuState, update_menu_and_pause};
use crate::parallax::ParallaxCamera;
use crate::save::{CampaignProgress, GameSettings};
use art::{Art, MapMaterial, Shelf, load_hull};
use helicopter::{Helicopter, Phase, Watcher, feels, look_rotation};
use panel::{General, HALF_HEIGHT, Icon, Spot, View};
use progress::{Journey, State, music, next_mission, start, state};

/// The layers after those of [`crate::layers::Layer`].
const GLOBE: usize = 4;
const INTERFACE: usize = 5;

/// `Fader`: a second takes so many times the black.
const FADE_IN: f32 = 3.0;
const FADE_OUT: f32 = 2.0;
/// Degrees of the rotors in a second.
const ROTOR_SPEED: f32 = 1000.0;
const ENGINE_VOLUME: f32 = 0.222;
const MUSIC_VOLUME: f32 = 0.33;
/// `musicFadeSpeed`; a layer rises a fifth faster than it falls.
const MUSIC_FADE: f32 = 0.2;
const MUSIC_RISE: f32 = 1.2;

pub struct WorldMapPlugin;

impl Plugin for WorldMapPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<MapMaterial>::default())
            .init_resource::<Shelf>()
            .init_resource::<Journey>()
            .add_systems(
                Update,
                (
                    (
                        open.run_if(not(resource_exists::<Globe>)),
                        read_player_input,
                        fly,
                        arrive,
                        (draw_globe, draw_icons, draw_general, play_music),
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
    /// Of [`TERRITORIES`], in their order.
    states: Vec<State>,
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

/// Debug hook: `BF_MAP=<id>` starts above a territory whose turn has come.
fn debug_start(progress: &mut CampaignProgress) -> Option<&'static TerritoryDef> {
    let id = std::env::var("BF_MAP").ok()?;
    let start = TERRITORIES.iter().find(|def| def.id == id)?;
    for def in TERRITORIES.iter().filter(|def| def.turn < start.turn) {
        while let Some(mission) = next_mission(def.territory, progress) {
            progress.completed_missions.push(mission);
        }
    }
    Some(start)
}

#[allow(clippy::too_many_arguments)]
fn open(
    mut commands: Commands,
    journey: Res<Journey>,
    mut progress: ResMut<CampaignProgress>,
    mut remains: Remains,
    mut art: Art,
    sounds: Res<AssetServer>,
    target: Query<&RenderTarget, With<ParallaxCamera>>,
    mut cameras: Query<(Entity, &mut Camera)>,
) {
    remains.clear(&mut commands);
    let mut sleepers = vec![];
    for (entity, mut camera) in &mut cameras {
        if std::mem::take(&mut camera.is_active) {
            sleepers.push(entity);
        }
    }
    let start = debug_start(&mut progress).or_else(|| start(*journey, &progress));
    let states: Vec<State> = TERRITORIES
        .iter()
        .map(|def| state(def, &progress))
        .collect();
    let hulls = TERRITORIES.iter().map(|def| {
        load_hull(def.id).unwrap_or_else(|err| {
            error!(%err, "the helicopter cannot land there");
            vec![]
        })
    });

    let helicopter = Helicopter::over(start.map(|def| Vec3::from(def.landing)));
    let target = target.single().ok();
    spawn_cameras(&mut commands, &mut art, helicopter.place, target);
    spawn_globe(&mut commands, &mut art, &states);
    spawn_helicopter(&mut commands, &mut art, helicopter);
    spawn_interface(&mut commands, &mut art, &states);
    spawn_sounds(&mut commands, &sounds, &states);
    commands.insert_resource(Globe {
        hulls: hulls.collect(),
        states,
        below: None,
        mission: None,
        black: 1.0,
        sleepers,
    });
}

fn spawn_cameras(
    commands: &mut Commands,
    art: &mut Art,
    helicopter: Vec3,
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
    let mut globe = commands.spawn((
        look(0, ocean, GLOBE),
        Watcher::new(helicopter),
        Transform::default(),
        Projection::Perspective(PerspectiveProjection {
            near: 0.3,
            far: 18.0,
            ..default()
        }),
    ));
    // The glow around the globe and that over it, before the camera.
    let mut glow = |name: &str, size: f32, distance: f32| {
        (
            thing(art.quad(Vec2::splat(size)), art.material(name)),
            Transform::from_xyz(0.0, 0.0, distance),
        )
    };
    globe.with_children(|camera| {
        camera.spawn(glow("backgroundglow", 12.5, 16.62));
        camera.spawn(glow("worldglow", 30.0 * 0.288, 10.74));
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

fn spawn_globe(commands: &mut Commands, art: &mut Art, states: &[State]) {
    for (group, material) in PIECES {
        let owner = group.split_once('_').and_then(|(id, kind)| {
            let index = TERRITORIES.iter().position(|def| def.id == id)?;
            Some((index, states[index], kind))
        });
        let mesh = art.mesh(&format!("{group}__{material}"));
        let mut look = *material;
        let mut border = None;
        if let Some((index, state, kind)) = owner {
            let is_there = match kind {
                "alien" => state == State::Infested,
                "burning" => state == State::Burning,
                "normal" => !matches!(state, State::Infested | State::Burning),
                _ => true,
            };
            if !is_there {
                continue;
            }
            match (kind, state) {
                ("outline", _) => border = Some(Border(index)),
                ("land", State::Infested) => look = "continentsalien",
                ("land", State::Burning) => look = "continentsburning",
                _ => {}
            }
        }
        let piece = (thing(mesh, art.material(look)), Transform::default(), OnMap);
        let mut piece = commands.spawn(piece);
        if let Some(border) = border {
            piece.insert((border, Visibility::Hidden));
        }
    }
    for (def, state) in TERRITORIES.iter().zip(states) {
        if *state == State::Liberated {
            let (place, turn, scale) = def.flag;
            commands.spawn((
                OnMap,
                Visibility::default(),
                Transform {
                    translation: place.into(),
                    rotation: Quat::from_array(turn),
                    scale: Vec3::splat(scale),
                },
                children![
                    thing(
                        art.mesh("flag_pole"),
                        art.material("worldprops_no_lightmap")
                    ),
                    thing(art.mesh("flag"), art.material("wavingflag")),
                ],
            ));
        }
    }
}

/// The prefab `Helicopter` with the places and the turns of its parts.
fn spawn_helicopter(commands: &mut Commands, art: &mut Art, helicopter: Helicopter) {
    let metal = art.material("helicopter");
    let mut part = |name: &str| thing(art.mesh(name), metal.clone());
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

fn spawn_interface(commands: &mut Commands, art: &mut Art, states: &[State]) {
    for (index, (def, state)) in TERRITORIES.iter().zip(states).enumerate() {
        if !state.is_open() {
            continue;
        }
        let face = match def.is_infested {
            true => "worldmap_terror_icon_purple",
            false => "worldmap_terror_icon",
        };
        let size = Vec2::splat(8.0);
        let face = image(art.sprite(face, false), size);
        let arrow = image(art.sprite("worldmaparrow", false), size);
        let number = art.sprite(&format!("level_{}", def.id), true);
        let number = image(number, Vec2::new(64.0, 40.0) / NUMBER);
        commands.spawn((
            OnMap,
            Icon::new(index),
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
        (&Watcher, &mut Transform, &mut Projection),
        (Without<Helicopter>, Without<Model>, Without<Rotor>),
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

    let (watcher, mut view, mut projection) = camera.into_inner();
    view.translation = watcher.place();
    view.rotation = look_rotation(-watcher.place(), Vec3::Y);
    // The world is left-handed, and the camera turns the picture back.
    view.scale = Vec3::new(1.0, 1.0, -1.0);
    if let Projection::Perspective(lens) = &mut *projection {
        lens.fov = watcher.field_of_view().to_radians();
    }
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
        let spot = view.spot(TERRITORIES[icon.territory].centre.into());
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

    use super::*;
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
            .add_plugins(WorldMapPlugin);
        let world = app.world_mut();
        world.spawn((ParallaxCamera, Camera::default(), Transform::default()));
        world.spawn((Name::new("soldier"), Transform::default()));
        frames(&mut app, 0.5);
        app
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
        let mut all = TERRITORIES.iter();
        let def = all.find(|def| def.territory == territory).unwrap();
        let goal = Vec3::from(def.landing).normalize();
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
        assert_eq!(count::<Icon>(&mut app), 2);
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
