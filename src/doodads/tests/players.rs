//! The enemies, the machines, and the triggers treat every player alike.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use platformer_core::input::{InputDevice, LocalInputSlots};

use crate::app::headless;
use crate::assets::{bro_defs, names, picture_hash};
use crate::coop::{CoopPendingSwitches, CoopRoster, PlayerSlot};
use crate::doodads::ground_top_at;
use crate::flow::MissionFail;
use crate::level::{CAMPAIGN_MISSIONS, CampaignState, LevelData};
use crate::menu::GameScreen;
use crate::parallax::TILE;
use crate::player::{Player, PlayerIntro, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::ziplines::CablePiece;

/// The panels of the players follow the camera.
const Z_PANELS: f32 = 400.0;

/// What chance decides, and what tells the players apart.
const NOISE: [&str; 11] = [
    "bubble",
    "avatar",
    "clouds",
    "blood_drop",
    "flesh_bit",
    "foot_poof",
    "land_mine",
    "dirt_bit",
    "gibs",
    "shrapnel",
    "decor/bits",
];

/// Sparks, drips, and bubbles of slime are smaller.
const MIN_SIDE: f32 = 3.0;

/// Spots that take half a minute: a part of the enemies, the machines, and the bosses.
const SPOTS: &str = "0 doodad 5:-1 ;4 doodad 7:2 ;7 doodad 9:1 ;14 doodad 35:1 ;14 trigger 0 ;\
    15 doodad 6:0 ;17 doodad 44:0 ;18 doodad 7:4 ;19 doodad 47:0 ;21 doodad 67:0 ;\
    22 doodad 80:22 ;22 doodad 73:0 ;26 doodad 11:19 ;38 trigger 5 ;45 doodad 44:2 ;\
    47 doodad 65:1 ;47 doodad 65:4 ;47 doodad 78:0 ;48 doodad 81:0 ;51 doodad 51:25 ;\
    51 doodad 21:6 ;57 trigger 13 ;58 trigger 30 ;65 doodad 54:0 ;65 trigger 2 ;69 doodad 44:3 ;70 trigger 4 ;\
    74 doodad 9:2 ;80 doodad 76:12 ;83 doodad 102:9 ";

/// Where a picture is.
type Scene = BTreeMap<(u32, i32, i32), i32>;

/// A level with two heroes side by side.
struct Two {
    app: App,
}

/// Where the nearer and the farther one stand, and why there.
#[derive(Clone)]
struct Spot {
    level: usize,
    what: String,
    near: Vec2,
    far: Vec2,
}

impl Two {
    fn on(level: usize) -> Self {
        let mut app = headless();
        let tick = Duration::from_secs_f64(1.0 / 60.0);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(tick));
        app.update();
        let world = app.world_mut();
        world.resource_mut::<CampaignState>().index = level;
        world.insert_resource(CoopRoster::with_players(2, 1));
        let [one, two] = [0, 1].map(|half| Some(InputDevice::Keyboard(half)));
        world.insert_resource(LocalInputSlots {
            devices: [one, two, None, None],
        });
        world.resource_mut::<MissionFail>().restart = true;
        world.insert_resource(GameScreen::Playing);
        app.update();
        let mut pending = app.world_mut().resource_mut::<CoopPendingSwitches>();
        for slot in 0..2 {
            pending.queue(slot, *bro_defs::by_id(0).unwrap(), false);
        }
        for _ in 0..10 {
            app.update();
        }
        Self { app }
    }

    /// One spot next to the first thing of every kind.
    fn spots(&self, level: usize) -> Vec<Spot> {
        let world = self.app.world();
        let (data, grid) = (
            world.resource::<LevelData>(),
            world.resource::<TerrainGrid>(),
        );
        let is_free = |at: Vec2| {
            let (x, y) = (
                (at.x / TILE).round() as i32,
                ((at.y + 8.0) / TILE).round() as i32,
            );
            x > 1 && !grid.is_solid(x, y) && !grid.is_solid(x, y + 1)
        };
        let stand = |x: i32, y: i32| {
            (-1..4).find_map(|up| {
                let at = Vec2::new(x as f32, (y + up) as f32) * TILE;
                let feet = Vec2::new(at.x, ground_top_at(grid, at));
                let is_near = (feet.y - at.y).abs() < 6.0 * TILE && feet.y > TILE;
                (is_near && is_free(feet)).then_some(feet)
            })
        };
        let things = data.doodads.iter().map(|d| {
            let what = format!("doodad {}:{}", d.dtype, d.variation);
            (what, (d.x, d.y))
        });
        let areas = data.triggers.iter().enumerate().map(|(i, t)| {
            let (a, b) = (t.bottom_left, t.upper_right);
            (
                format!("trigger {i}"),
                ((a.0 + b.0) / 2 + 4, (a.1 + b.1) / 2),
            )
        });
        let mut known = BTreeSet::new();
        things
            .chain(areas)
            .filter_map(|(what, (x, y))| {
                let place = |side: i32| {
                    let near = stand(x - 4 * side, y).or_else(|| stand(x - 5 * side, y))?;
                    let far = (9..13).find_map(|away| stand(x - away * side, y))?;
                    Some(Spot {
                        level,
                        what: what.clone(),
                        near,
                        // Nothing stands exactly between them.
                        far: far + Vec2::X * 3.0,
                    })
                };
                let spot = place(1).or_else(|| place(-1))?;
                known.insert(what.clone()).then_some(spot)
            })
            .collect()
    }

    fn put(&mut self, places: [Vec2; 2]) {
        let world = self.app.world_mut();
        let mut heroes = world.query::<(
            &mut Transform,
            &mut Player,
            &mut PlayerIntro,
            Option<&PlayerSlot>,
        )>();
        for (mut tf, mut player, mut intro, slot) in heroes.iter_mut(world) {
            intro.pending = false;
            (player.vel, player.grounded) = (Vec2::ZERO, true);
            let feet = places[slot.copied().unwrap_or_default().index()];
            tf.translation.x = feet.x;
            tf.translation.y = feet.y + SPRITE_OFFSET_Y;
        }
    }

    /// The pictures around the place.
    fn scene(&mut self, around: Vec2, seen: &mut HashMap<AssetId<Image>, u32>) -> Scene {
        let world = self.app.world_mut();
        let mut all = world.query::<(&Sprite, &GlobalTransform, &InheritedVisibility)>();
        let images = world.resource::<Assets<Image>>();
        let mut scene = Scene::new();
        for (sprite, at, vis) in all.iter(world) {
            let at = at.translation();
            let is_near = (at.truncate() - around)
                .abs()
                .cmplt(Vec2::new(300.0, 200.0))
                .all();
            let is_speck = sprite
                .custom_size
                .is_some_and(|s| s.max_element() < MIN_SIDE);
            let is_seen = vis.get() && sprite.color.alpha() > 0.0 && !is_speck;
            if !is_seen || at.z >= Z_PANELS || !is_near {
                continue;
            }
            let id = sprite.image.id();
            let hash = match seen.get(&id) {
                Some(hash) => *hash,
                None => {
                    let Some(image) = images.get(id) else {
                        continue;
                    };
                    let Some(data) = image.data.as_deref() else {
                        continue;
                    };
                    let hash = picture_hash(image.width(), image.height(), data);
                    seen.insert(id, hash);
                    hash
                }
            };
            let key = (hash, at.x.round() as i32, at.y.round() as i32);
            *scene.entry(key).or_default() += 1;
        }
        scene
    }
}

/// The first step at which the two games differ, and what is different there.
fn difference(spot: &Spot) -> Option<String> {
    const STEPS: usize = 240;
    const ENOUGH: usize = 3;
    let ways = [[spot.near, spot.far], [spot.far, spot.near]];
    let mut games = ways.map(|places| {
        let mut game = Two::on(spot.level);
        // Nobody lands from the jump out of the truck there.
        game.put(places.map(|at| at + Vec2::Y * TILE));
        game.app.update();
        game.put(places);
        game
    });
    let mut seen = [HashMap::new(), HashMap::new()];
    let mut count = 0;
    for step in 0..STEPS {
        let mut scenes = [Scene::new(), Scene::new()];
        for (i, game) in games.iter_mut().enumerate() {
            game.app.update();
            scenes[i] = game.scene(spot.near, &mut seen[i]);
        }
        let [one, mut two] = scenes;
        let mut lost = vec![];
        for (key, n) in one {
            let other = two.remove(&key).unwrap_or(0);
            if other != n {
                lost.push((key, n - other));
            }
        }
        lost.extend(two.into_iter().map(|(key, n)| (key, -n)));
        let lost: Vec<_> = lost
            .into_iter()
            .map(|((hash, x, y), n)| (names::of(hash), x, y, n))
            .filter(|(name, ..)| !NOISE.iter().any(|n| name.contains(n)))
            .collect();
        count = if lost.is_empty() { 0 } else { count + 1 };
        if count == ENOUGH {
            let mut names = BTreeMap::<&str, Vec<_>>::new();
            for (name, x, y, n) in &lost {
                names.entry(name).or_default().push((x, y, n));
            }
            let is_behind = |name: &str| name.contains("parallax") || name.contains("background");
            let (behind, rest): (Vec<_>, Vec<_>) =
                names.into_iter().partition(|(name, _)| is_behind(name));
            let rest = rest.into_iter().take(8).map(|(name, mut places)| {
                places.truncate(2);
                format!("{name} {places:?}")
            });
            let rest = rest.collect::<Vec<_>>().join(", ");
            return Some(format!("step {step}: {} behind, {rest}", behind.len()));
        }
    }
    None
}

/// The places of the heroes.
fn feet(game: &mut Two) -> [Vec2; 2] {
    let world = game.app.world_mut();
    let mut heroes = world.query_filtered::<(&Transform, Option<&PlayerSlot>), With<Player>>();
    let mut places = [Vec2::ZERO; 2];
    for (tf, slot) in heroes.iter(world) {
        let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
        places[slot.copied().unwrap_or_default().index()] = feet;
    }
    places
}

/// The first event of the fifteenth mission leads the camera away for four seconds.
#[test]
fn nobody_is_pulled_to_a_partner_whom_the_camera_does_not_show() {
    let mut game = Two::on(14);
    let places = [Vec2::new(2528.0, 216.0), Vec2::new(2448.0, 216.0)];
    game.put(places);
    for _ in 0..240 {
        game.app.update();
        assert_eq!(feet(&mut game), places);
    }
}

/// `ZipLine.DrawLine`.
#[test]
fn a_cable_runs_through_the_hands_of_everybody_who_hangs_on_it() {
    let mut game = Two::on(14);
    game.put([Vec2::new(64.0, 304.0), Vec2::new(144.0, 304.0)]);
    for _ in 0..30 {
        game.app.update();
    }
    let heroes = feet(&mut game);
    let world = game.app.world_mut();
    let mut pieces = world.query_filtered::<(&Transform, &Sprite), With<CablePiece>>();
    let ends: Vec<Vec2> = pieces
        .iter(world)
        .map(|(tf, sprite)| {
            let half = sprite.custom_size.unwrap().x * 0.5;
            tf.transform_point(Vec3::X * half).truncate()
        })
        .collect();
    for hero in heroes {
        let hand = hero + Vec2::new(4.0, 19.0);
        let is_held = ends.iter().any(|end| end.distance(hand) < 0.1);
        assert!(is_held, "{hand}: {ends:?}");
    }
}

/// The places of the nearest and the farther hero swap between two games: the
/// same things must happen. `SPOT=` looks at all of the 1562 spots (20 minutes),
/// `SPOT="47 doodad 65:1;14 trigger 0"` at some of them.
#[test]
fn the_level_treats_every_player_alike() {
    let only = std::env::var("SPOT").unwrap_or(SPOTS.into());
    let is_wanted = |name: String| only.split(';').any(|only| name.starts_with(only));
    let next = AtomicUsize::new(0);
    let spots = Mutex::new(vec![]);
    let on_all_threads = |work: &(dyn Fn() + Sync)| {
        std::thread::scope(|scope| {
            for _ in 0..10 {
                scope.spawn(work);
            }
        });
    };
    on_all_threads(&|| {
        loop {
            let level = next.fetch_add(1, Ordering::Relaxed);
            if level >= CAMPAIGN_MISSIONS.len() {
                break;
            }
            let is_named = |spot: &str| spot.split(' ').next() == Some(&level.to_string());
            if !only.is_empty() && !only.split(';').any(is_named) {
                continue;
            }
            let here = Two::on(level).spots(level);
            spots.lock().unwrap().extend(here);
        }
    });
    let mut spots = spots.into_inner().unwrap();
    spots.sort_by_key(|s| s.level);
    let mut known = BTreeSet::new();
    spots.retain(|s| s.what.starts_with("trigger") || known.insert(s.what.clone()));
    spots.retain(|s| is_wanted(format!("{} {} ", s.level, s.what)));
    println!("{} spots", spots.len());
    let next = AtomicUsize::new(0);
    let differences = Mutex::new(vec![]);
    on_all_threads(&|| {
        while let Some(spot) = spots.get(next.fetch_add(1, Ordering::Relaxed)) {
            if let Some(what) = difference(spot) {
                let line = format!("{:2} {} at {}: {what}", spot.level, spot.what, spot.near);
                differences.lock().unwrap().push(line);
            }
        }
    });
    let mut differences = differences.into_inner().unwrap();
    differences.sort();
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
