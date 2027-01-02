//! Scene spawners for the 3D world map globe, cameras, flags, helicopter,
//! territory icons, general briefing HUD, and music/engine audio layers.

use bevy::audio::Volume;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{CompositingSpace, RenderTarget, ScalingMode};
use bevy::prelude::*;

use crate::assets::hero_type_to_bro_id;
use crate::assets::load_local_audio;
use crate::assets::world_map::{EMBERS, FIRE, MAGIC, PIECES, SMOKE, TERRITORIES, TerritoryDef};
use crate::flow::Remains;
use crate::layers::OffStage;
use crate::parallax::ParallaxCamera;
use crate::player::BroUnlocks;
use crate::save::{CampaignProgress, GameSettings};

use super::art::{Art, MapMaterial, load_hull};
use super::downwash::spawn_downwash;
use super::events::{Land, News, Props, shown_before};
use super::figures::spawn_enemies;
use super::gulls::spawn_gulls;
use super::helicopter::{Helicopter, Watcher};
use super::meter::{Kind, Meter, spawn_meter};
use super::online::{HostMap, Plan};
use super::panel::{General, HALF_HEIGHT, Icon};
use super::particles::{Cloud, sources, spawn_cloud};
use super::progress::{
    Journey, State, States, is_covert, music, next_mission, seen_before_with, start_with,
    states_with, turn,
};
use super::{
    Border, Cover, Engine, GLOBE, Globe, INTERFACE, IconPart, InterfaceCamera, Layer, MUSIC_VOLUME,
    Model, OnMap, Part, Rotor, Speaker, shadows, ssao,
};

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
pub(super) fn open(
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
    (host, mut own_seed): (Res<HostMap>, Local<u32>),
) {
    remains.clear(&mut commands);
    let mut sleepers = vec![];
    for (entity, mut camera) in &mut cameras {
        if std::mem::take(&mut camera.is_active) {
            sleepers.push(entity);
        }
    }
    let ironbro = settings.as_deref().is_some_and(|s| s.mode.is_ironbro());
    let host = host.shown.as_ref();
    let plan = host.map(|view| view.plan).unwrap_or_else(|| {
        let start = debug_start(&mut journey, &mut progress, unlocks.as_deref_mut(), ironbro)
            .or_else(|| {
                let bros = unlocks.as_deref().map(|u| u.unlocked.as_slice());
                start_with(*journey, &progress, bros, ironbro)
            });
        let bros = unlocks.as_deref().map(|u| u.unlocked.as_slice());
        let now = states_with(&progress, bros, ironbro);
        let seen = journey
            .seen
            .unwrap_or_else(|| seen_before_with(&progress, bros, ironbro));
        journey.seen = Some(shown_before(&seen, &now));
        Plan {
            start: start.and_then(|start| TERRITORIES.iter().position(|def| def.id == start.id)),
            seen,
            now,
            turn: turn(&progress),
            seed: *own_seed,
        }
    });
    let Plan { seen, now, .. } = plan;
    let shown = shown_before(&seen, &now);
    let mut seed = plan.seed;
    let hulls = TERRITORIES.iter().map(|def| {
        load_hull(def.id).unwrap_or_else(|err| {
            error!(%err, "the helicopter cannot land there");
            vec![]
        })
    });

    let helicopter = plan.start.map(|start| TERRITORIES[start].landing.into());
    let helicopter = Helicopter::over(helicopter);
    let target = target.single().ok();
    let mut watcher = Watcher::new(helicopter.place);
    let mut globe = Globe {
        plan,
        seen,
        states: shown,
        news: News::new(&seen, &now),
        changes: vec![],
        hulls: hulls.collect(),
        below: None,
        mission: None,
        black: 1.0,
        seed,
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
    spawn_gulls(&mut commands, &mut art, &mut seed, host);
    *own_seed = seed;
    spawn_helicopter(&mut commands, &mut art, helicopter);
    spawn_interface(&mut commands, &mut art);
    spawn_meter(&mut commands, Meter::new(Kind::of_turn(plan.turn), terror));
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
        #[cfg(target_arch = "wasm32")]
        let space = CompositingSpace::Linear;
        #[cfg(not(target_arch = "wasm32"))]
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
pub(super) fn solid(mesh: Handle<Mesh>, material: Handle<MapMaterial>) -> impl Bundle {
    (
        Mesh2d(mesh),
        MeshMaterial2d(material),
        NoFrustumCulling,
        OffStage,
        casters(),
    )
}

/// A mesh of the globe.
pub(super) fn thing(mesh: Handle<Mesh>, material: Handle<MapMaterial>) -> impl Bundle {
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

pub(super) fn spawn_flag(
    commands: &mut Commands,
    art: &mut Art,
    def: &TerritoryDef,
    place: Vec3,
) -> Entity {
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
pub(super) fn picture(sprite: Sprite) -> impl Bundle {
    (sprite, OffStage, RenderLayers::layer(INTERFACE))
}

pub(super) fn image(image: Handle<Image>, size: Vec2) -> Sprite {
    Sprite {
        image,
        custom_size: Some(size),
        ..default()
    }
}

/// Pixels of the texts in one unit: the sizes of the fonts of the original.
pub(super) const WORDS: f32 = 1223.0 / 114.32;
pub(super) const THREAT: f32 = 30.0 / 2.1;
const NUMBER: f32 = 30.0 / 4.5;

pub(super) fn spawn_icon(commands: &mut Commands, art: &mut Art, territory: usize) {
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
    let clip = |name: &str| AudioPlayer::new(load_local_audio(sounds, &format!("map/{name}.wav")));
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
