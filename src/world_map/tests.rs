use bevy::app::TaskPoolPlugin;
use bevy::audio::PlaybackMode;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::RunSystemOnce;
use bevy::sprite_render::Material2d;

use super::art::Paint;
use super::clips::Limb;
use super::events::{FallingFlag, Land, Props};
use super::figures::Enemy;
use super::gulls::Gull;
use super::helicopter::{Helicopter, Phase, Watcher};
use super::meter::Meter;
use super::panel::Icon;
use super::particles::Cloud;
use super::portal::{Piece, Portal};
use super::progress::State;
use super::*;
use crate::assets::world_map::{
    BLOOD, CHARGE, DOWNWASH, EMBERS, Emitter, FIRE, FIREWORKS, FLASH, LANDING, LEAVES, MAGIC, ORBS,
    PORTAL, RIPPLES, SMOKE, SPECKS, TERRITORIES,
};
use crate::audio::MusicState;
use crate::extraction::ExtractionState;
use crate::flight::Flight;
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, CampaignState, LevelMeta, Territory};
use crate::menu::MenuState;
use crate::parallax::{ParallaxCamera, ParallaxXOffset};
use crate::save::CampaignProgress;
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
    let mut looks = app
        .world_mut()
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
