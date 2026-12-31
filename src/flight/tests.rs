use super::land::{Row, land_of, spawn_land};
use super::*;
use crate::assets::{L1Background, local_assets_dir};
use crate::audio::tests::silent_bank;
use crate::audio::{HeliLoopAudio, MusicPlayer, MusicState};
use crate::extraction::{ExtractionPhase, ExtractionSprites, ExtractionState};
use crate::flow::{MissionFail, Reveal, reveal};
use crate::level::{CAMPAIGN_MISSIONS, CampaignState, LevelMeta};
use crate::parallax::{Lcg, ParallaxCamera, ParallaxXOffset, update_parallax_layers};
use crate::vfx::DistortionWaves;
use crate::weather::Weather;

const FRAME: f32 = 1.0 / 60.0;

fn mission(id: &str) -> usize {
    CAMPAIGN_MISSIONS.iter().position(|m| m.id == id).unwrap()
}

/// On the way to a mission, after its level was asked for.
fn flight_to(id: &str) -> App {
    let mut images = Assets::<Image>::default();
    let sprites = ExtractionSprites::load(&local_assets_dir(), &mut images);
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ExtractionState>()
        .init_resource::<MusicState>()
        .init_resource::<ParallaxXOffset>()
        .init_resource::<DistortionWaves>()
        .insert_resource(Flight { is_due: true })
        .insert_resource(CampaignState { index: mission(id) })
        .insert_resource(GameScreen::Playing)
        .insert_resource(MissionFail {
            restart: true,
            ..default()
        })
        .insert_resource(Weather::new(
            BiomeTheme::Hell,
            &LevelMeta {
                ambience: 11,
                ..default()
            },
        ))
        .insert_resource(images)
        .insert_resource(sprites)
        .insert_resource(silent_bank())
        .add_systems(
            Update,
            (
                take_off,
                reveal,
                (fly, update_parallax_layers).chain().run_if(is_flying),
            )
                .chain(),
        );
    let world = app.world_mut();
    world.spawn((ParallaxCamera, Transform::from_xyz(700.0, 300.0, 5.0)));
    app
}

fn frames(app: &mut App, seconds: f32) {
    for _ in 0..(seconds / FRAME).round() as u32 {
        let step = Duration::from_secs_f32(FRAME);
        app.world_mut().resource_mut::<Time>().advance_by(step);
        app.update();
    }
}

fn helicopter(app: &mut App) -> (Vec2, f32) {
    let mut helicopters = app.world_mut().query::<&Helicopter>();
    let helicopter = helicopters.single(app.world()).unwrap();
    (helicopter.place, helicopter.tilt)
}

fn starts_level(app: &App) -> bool {
    let is_asked = app.world().resource::<MissionFail>().restart;
    is_asked && *app.world().resource::<GameScreen>() == GameScreen::Playing
}

/// Seconds until the level starts.
fn duration(app: &mut App) -> f32 {
    let mut seconds = 0.0;
    loop {
        frames(app, FRAME);
        seconds += FRAME;
        if starts_level(app) {
            return seconds;
        }
        assert!(seconds < 20.0);
    }
}

#[test]
fn a_flight_takes_the_place_of_the_level() {
    let mut app = flight_to("level1a");
    let soldier = app.world_mut().spawn(Transform::default()).id();
    let song = app.world_mut().spawn(MusicPlayer).id();
    // What is left of the last level.
    let world = app.world_mut();
    world.resource_mut::<ExtractionState>().phase = ExtractionPhase::Won;
    let mut waves = world.resource_mut::<DistortionWaves>();
    waves.spawn_noisy_wobble(Vec2::ZERO);
    frames(&mut app, FRAME);
    let world = app.world_mut();
    assert_eq!(*world.resource::<GameScreen>(), GameScreen::Flight);
    assert!(!world.resource::<MissionFail>().restart);
    assert!(!world.resource::<Flight>().is_due);
    assert_eq!(world.resource::<Weather>().ambience, None);
    assert!(world.get_entity(soldier).is_err() && world.get_entity(song).is_err());
    let mut views = world.query_filtered::<&Transform, With<ParallaxCamera>>();
    let view = views.single(world).unwrap().translation;
    assert_eq!(view, Vec3::new(0.0, 0.0, 5.0));
    let phase = world.resource::<ExtractionState>().phase;
    assert_eq!(phase, ExtractionPhase::Inactive);
    assert!(world.resource::<DistortionWaves>().waves.is_empty());
    let mut covers = world.query::<&Reveal>();
    assert_eq!(covers.iter(world).count(), 1);

    // The start of the level follows, and not another flight.
    duration(&mut app);
    frames(&mut app, FRAME);
    assert!(starts_level(&app));
}

#[test]
fn he_waits_in_the_air_and_leaves_to_the_right() {
    let mut app = flight_to("level1a");
    frames(&mut app, FRAME);
    let (corner, _) = helicopter(&mut app);
    assert!(corner.distance(START) < 5.0, "{corner}");
    frames(&mut app, 0.4);
    assert!(helicopter(&mut app).1 < -2.0, "leans forward");
    frames(&mut app, 2.5);
    let (place, tilt) = helicopter(&mut app);
    assert!(place.distance(REST) < 5.0, "{place}");
    assert!(tilt.abs() < 0.5, "{tilt}");
    frames(&mut app, 1.0);
    let (place, tilt) = helicopter(&mut app);
    assert!(place.x > 0.0 && tilt < -8.0, "{place} {tilt}");
    assert!(!starts_level(&app));
}

#[test]
fn the_flight_to_hell_is_the_longest() {
    let city = duration(&mut flight_to("level_city1"));
    assert!((4.7..5.2).contains(&city), "{city}");
    let hell = duration(&mut flight_to("level_hell1"));
    assert!((hell - city - 4.0).abs() < 0.1, "{hell}");
}

#[test]
fn a_key_ends_the_flight_but_not_its_first_moment() {
    for (key, ends) in [
        (KeyCode::Escape, true),
        (KeyCode::KeyZ, true),
        (KeyCode::ArrowLeft, false),
    ] {
        let mut app = flight_to("level1a");
        let press = |app: &mut App| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(key);
            frames(app, FRAME);
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
        };
        frames(&mut app, 0.2);
        press(&mut app);
        frames(&mut app, 0.6);
        assert!(!starts_level(&app));
        press(&mut app);
        frames(&mut app, 0.6);
        assert_eq!(starts_level(&app), ends, "{key:?}");
    }
}

#[test]
fn the_black_comes_from_the_left_and_covers_all() {
    let mut app = flight_to("level1a");
    let black = |app: &mut App| {
        let mut curtains = app
            .world_mut()
            .query_filtered::<(&Transform, &Sprite), With<Curtain>>();
        let (place, sprite) = curtains.single(app.world()).unwrap();
        let half = sprite.custom_size.unwrap().x * 0.5;
        (place.translation.x - half, place.translation.x + half)
    };
    frames(&mut app, 4.0);
    assert!(black(&mut app).1 < -VIEW_HALF_WIDTH);
    let mut edges = vec![];
    while !starts_level(&app) {
        assert!(edges.len() < 120);
        frames(&mut app, FRAME);
        edges.push(black(&mut app).1);
    }
    assert!(edges.is_sorted());
    assert!(edges.iter().any(|edge| edge.abs() < 20.0));
    let (left, right) = black(&mut app);
    assert!(left < -VIEW_HALF_WIDTH && right > VIEW_HALF_WIDTH);
}

#[test]
fn the_engine_is_heard_at_once_and_the_music_a_little_later() {
    let mut app = flight_to("level1a");
    for clip in ["flight_engine", "music_flight"] {
        let file = local_assets_dir().join(format!("audio/{clip}.wav"));
        assert!(file.exists(), "{clip}");
    }
    let sounds = |app: &mut App| {
        let world = app.world_mut();
        let mut engines = world.query_filtered::<&PlaybackSettings, With<HeliLoopAudio>>();
        let engines = engines.iter(world).count();
        let mut songs = world.query_filtered::<&PlaybackSettings, With<MusicPlayer>>();
        let songs = songs.iter(world).map(|song| song.start_position);
        (engines, songs.collect::<Vec<_>>())
    };
    frames(&mut app, 0.5);
    assert_eq!(sounds(&mut app), (1, vec![]));
    frames(&mut app, 0.2);
    let song = Some(Duration::from_millis(35_550));
    assert_eq!(sounds(&mut app), (1, vec![song]));
    frames(&mut app, 1.0);
    assert_eq!(sounds(&mut app), (1, vec![song]));
}

#[test]
fn the_rotor_and_the_tail_turn() {
    let mut app = flight_to("level1a");
    let looks = |app: &mut App| {
        let mut blades = app.world_mut().query::<(&Blades, &Transform, &Sprite)>();
        let mut looks = (0.0, Vec2::ZERO);
        for (blades, place, sprite) in blades.iter(app.world()) {
            match blades {
                Blades::Tail => looks.0 = place.rotation.to_euler(EulerRot::ZYX).0,
                Blades::Main => looks.1 = sprite.rect.unwrap().min,
            }
        }
        looks
    };
    frames(&mut app, FRAME);
    let mut seen = vec![];
    for _ in 0..8 {
        let old = looks(&mut app);
        frames(&mut app, FRAME);
        let new = looks(&mut app);
        assert!((new.0 - old.0).abs() > 0.5);
        seen.push(new.1.x);
    }
    seen.sort_by(f32::total_cmp);
    seen.dedup();
    assert_eq!(seen, [0.0, 96.0, 192.0, 288.0]);
}

fn rows(theme: BiomeTheme) -> &'static [Row] {
    land_of(theme).0
}

#[test]
fn the_rows_use_the_pictures_of_their_land() {
    let mut images = Assets::<Image>::default();
    for mission in CAMPAIGN_MISSIONS {
        let to = mission.territory;
        let land = L1Background::load_for_flight(&local_assets_dir(), to, &mut images);
        let (rows, clouds) = land_of(to.theme());
        assert!(land.sky.is_some(), "{to:?}");
        assert_eq!(land.parallax_clouds.len(), clouds.len(), "{to:?}");
        for (i, row) in rows.iter().enumerate() {
            let count = (row.list)(&land).len();
            let known = row.pieces.iter().all(|&(number, _)| number < count);
            assert!(known, "{to:?} {i}");
        }
    }
}

#[test]
fn a_row_keeps_its_distances() {
    let mut rng = Lcg(7);
    let row = rows(BiomeTheme::Jungle)[1].lay(&mut rng);
    assert!(row[0].2.x > -1024.0 / 0.3 && row.last().unwrap().2.x >= 10_000.0);
    for pair in row.windows(2) {
        let step = pair[1].2.x - pair[0].2.x;
        assert!((76.7..115.3).contains(&step), "{step}");
    }
    assert!(row.iter().all(|(.., at)| (-50.0..0.0).contains(&at.y)));
    let numbers = |n| row.iter().filter(|(number, ..)| *number == n).count();
    assert!((0..3).all(|n| numbers(n) > row.len() / 6));

    // The houses of a city stand on a grid.
    let row = rows(BiomeTheme::City)[1].lay(&mut rng);
    for pair in row.windows(2) {
        let step = pair[1].2.x - pair[0].2.x;
        assert!([96.0, 112.0, 128.0].contains(&step), "{step}");
    }
    let on_grid = |y: f32| [-288.0, -272.0, -256.0].contains(&y);
    assert!(row.iter().all(|(.., at)| on_grid(at.y)));

    // The ruins of Hell come in turn.
    let row = rows(BiomeTheme::Hell)[1].lay(&mut rng);
    for pair in row.windows(2) {
        assert_eq!((pair[1].0 - 4), (pair[0].0 - 4 + 1) % 7);
    }

    // Every third step in the burning jungle is as long as three.
    let row = rows(BiomeTheme::BurningJungle)[5].lay(&mut rng);
    for (i, pair) in row.windows(2).enumerate() {
        let step = pair[1].2.x - pair[0].2.x;
        let least = 153.6 + ((i + 1) % 3) as f32 * 120.0;
        assert!((least - 0.1..least + 25.7).contains(&step), "{i} {step}");
    }
}

#[test]
fn the_land_never_ends_during_a_flight() {
    for (id, near) in [("level1a", 4), ("level_hell1", 4), ("level_turrets", 2)] {
        let mut app = flight_to(id);
        frames(&mut app, FRAME);
        let mut before = None;
        while !starts_level(&app) {
            assert!(before.is_none_or(|wind| wind > -200.0));
            frames(&mut app, 0.5);
            let world = app.world_mut();
            let mut pieces = world.query::<(&crate::parallax::ParallaxLayer, &Transform)>();
            let low = pieces.iter(world).filter(|(layer, place)| {
                layer.factor.x < 0.35 && place.translation.x.abs() < VIEW_HALF_WIDTH
            });
            let count = low.count();
            assert!(count >= near, "{id}: {count}");
            let wind = world.resource::<ParallaxXOffset>().0;
            assert!(before.is_none_or(|old| wind < old));
            before = Some(wind);
        }
    }
}

#[test]
fn hell_is_overcast_on_the_way_to_it() {
    let root = local_assets_dir();
    let mut images = Assets::<Image>::default();
    let land = L1Background::load_for_flight(&root, Territory::America, &mut images);
    let file = root.join("weather/hell/overcast/sky_0.rgba");
    let (_, _, pixels) = crate::assets::read_rgba_file(&file).unwrap();
    let sky = images.get(&land.sky.unwrap().image).unwrap();
    assert_eq!(sky.data.as_ref(), Some(&pixels));
}

#[test]
fn the_far_city_stands_low_behind_the_near_one() {
    let mut images = Assets::<Image>::default();
    let to = Territory::HongKong;
    let mut land = L1Background::load_for_flight(&local_assets_dir(), to, &mut images);
    let far = land.parallax3.remove(0);
    // Only the far city is left.
    (land.parallax1, land.parallax2) = default();
    land.parallax_clouds.clear();
    land.parallax3 = vec![far];
    land.sky = None;
    let mut world = World::new();
    spawn_land(&mut world.commands(), to.theme(), &land, &mut Lcg(7));
    world.flush();
    let mut layers = world.query::<&crate::parallax::ParallaxLayer>();
    let mut places: Vec<Vec2> = layers.iter(&world).map(|layer| layer.base).collect();
    places.sort_by(|a, b| a.x.total_cmp(&b.x));
    let [left, right] = places[..] else {
        panic!("{places:?}");
    };
    assert!((-384.0..=0.0).contains(&left.x) && right.x - left.x == 768.0);
    assert!(
        [left, right]
            .iter()
            .all(|at| (-256.0..=-206.0).contains(&at.y))
    );
}

#[test]
fn desert_and_america_flights_use_their_own_parallax_layouts() {
    assert_eq!(Territory::MuscleTemple4.theme(), BiomeTheme::Desert);
    assert_eq!(Territory::CovertMacBrover.sky(), crate::weather::Sky::Night);
    for id in ["level_temple4_dig", "level_whitehouse"] {
        let mut app = flight_to(id);
        frames(&mut app, 0.5);
        let world = app.world_mut();
        let count = world
            .query::<&crate::parallax::ParallaxLayer>()
            .iter(world)
            .count();
        assert!(
            count >= 20,
            "{id}: expected populated flight layers, got {count}"
        );
    }
}

#[test]
fn flight_engine_rolloff_fades_with_distance_from_listener() {
    let at_start = flight_engine_rolloff(START);
    let at_rest = flight_engine_rolloff(REST);
    let far_right = flight_engine_rolloff(Vec2::new(360.0, 0.0));
    assert!(at_rest > 0.95 && at_rest <= 1.0, "rest={at_rest}");
    assert!(at_start > 0.0 && at_start < at_rest, "start={at_start}");
    assert_eq!(far_right, 0.0, "far_right={far_right}");
}
