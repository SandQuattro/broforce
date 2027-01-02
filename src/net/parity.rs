//! Two whole games in one process: what the host shows, the client must show too.

use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;
use platformer_core::rain::RainShower;

use super::NetSession;
use super::mirror::Private;
use super::mirror::capture::capture_scene;
use super::mirror::shapes::{Figures, Seen};
use super::mirror::show::{Bar, Mirror};
use crate::app::headless;
use crate::assets::boss_cutscenes::BOSS_CUTSCENES;
use crate::assets::{bro_defs, bro_intros};
use crate::coop::{CoopPendingSwitches, CoopRoster};
use crate::credits::Credits;
use crate::cutscene::CutsceneQueue;
use crate::extraction::ExtractionState;
use crate::flight::Flight;
use crate::flow::MissionFail;
use crate::glow::{CardLook, Glow};
use crate::grade::Grade;
use crate::heat_haze::HeatHaze;
use crate::layers::{OffStage, OverlayCamera, WorldCamera};
use crate::level::{CAMPAIGN_MISSIONS, CampaignState, LevelData};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Player, PlayerLife};
use crate::rain::Downpour;
use crate::versus::{VersusKind, VersusState};
use crate::vfx::{DistortionUniform, picture_half};
use crate::weather::Weather;

/// Melee, fire, and special of the player at this machine.
const KEYS: [KeyCode; 3] = [KeyCode::KeyV, KeyCode::KeyZ, KeyCode::KeyX];

/// One thing on a screen.
#[derive(Clone, Debug)]
struct Drawn {
    /// Where the corners of its picture are, or the anchor of a text with its axes.
    corners: [Vec2; 4],
    z: f32,
    color: [f32; 4],
    /// Otherwise it only touches the edge, where the other one may not show it.
    is_inside: bool,
}

impl Drawn {
    fn distance(&self, other: &Self) -> f32 {
        let corners = self.corners.iter().zip(&other.corners);
        corners.map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
    }

    fn is_like(&self, other: &Self) -> bool {
        let is_tinted = |(a, b): (&f32, &f32)| (a - b).abs() < 0.005;
        (self.z - other.z).abs() < 1e-3
            && self.distance(other) < 0.06
            && self.color.iter().zip(&other.color).all(is_tinted)
    }

    /// Takes the nearest one that is like this one out of `others`.
    fn take_out_of(&self, others: &mut Vec<Self>) -> Option<Self> {
        let alike = others.iter().enumerate();
        let alike = alike.filter(|(_, other)| self.is_like(other));
        let nearest = alike.min_by(|(_, a), (_, b)| self.distance(a).total_cmp(&self.distance(b)));
        let (nearest, _) = nearest?;
        Some(others.swap_remove(nearest))
    }

    fn of(place: &GlobalTransform, corners: [Vec2; 4], color: Color) -> Self {
        Self {
            corners: corners.map(|corner| place.transform_point(corner.extend(0.0)).truncate()),
            z: place.translation().z,
            color: color.to_srgba().to_f32_array(),
            is_inside: true,
        }
    }

    fn is_within(&self, middle: Vec2, half: Vec2) -> bool {
        let shown = Rect::from_center_half_size(middle, half);
        let all = self
            .corners
            .map(|corner| Rect::from_corners(corner, corner));
        let own = all.into_iter().reduce(|a, b| a.union(b)).unwrap();
        !shown.intersect(own).is_empty() || shown.contains(own.center())
    }
}

/// Everything within the picture, by what it is.
fn picture(app: &mut App) -> BTreeMap<String, Vec<Drawn>> {
    let world = app.world_mut();
    let figures = |figures: Figures| figures.seen().collect::<Vec<_>>();
    let figures = world.run_system_cached(figures).unwrap();
    let mut cameras = world.query_filtered::<(&Camera, &Transform), With<ParallaxCamera>>();
    let (camera, place) = cameras.single(world).unwrap();
    let (middle, half) = (place.translation.truncate(), picture_half(camera, place));

    let mut all = BTreeMap::<String, Vec<Drawn>>::new();
    let axes = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    let mut meshes = world.query_filtered::<(
        Entity,
        &InheritedVisibility,
    ), (With<Mesh2d>, Without<Sprite>, Without<RainShower>)>();
    for (mesh, is_visible) in meshes.iter(world) {
        let is_known = figures.iter().any(|figure| figure.entity == mesh);
        assert!(
            is_known || !is_visible.get(),
            "a mesh without a number among the shapes"
        );
    }
    for Seen {
        shape,
        numbers,
        place,
        ..
    } in figures
    {
        let what = format!("shape {shape} {numbers:?}");
        let drawn = Drawn::of(&place, axes, Color::WHITE);
        if drawn.corners[0] != drawn.corners[2] {
            all.entry(what).or_default().push(drawn);
        }
    }
    let mut things = world.query_filtered::<(
        Entity,
        Option<&Sprite>,
        Option<(&Text2d, &TextFont, &TextColor)>,
        &Anchor,
        &GlobalTransform,
        &InheritedVisibility,
    ), (Without<Bar>, Without<OffStage>)>();
    let images = world.resource::<Assets<Image>>();
    for (entity, sprite, text, anchor, place, is_visible) in things.iter(world) {
        let mut family = std::iter::successors(Some(entity), |child| {
            world.get::<ChildOf>(*child).map(ChildOf::parent)
        });
        if !is_visible.get() || family.any(|member| world.get::<Private>(member).is_some()) {
            continue;
        }
        let (what, drawn) = if let Some(sprite) = sprite {
            let image = images.get(&sprite.image);
            let name = image.and_then(|image| image.texture_descriptor.label);
            let size = image.map_or(Vec2::ONE, Image::size_f32);
            let size = sprite.rect.map_or(size, |rect| rect.size());
            let size = sprite.custom_size.unwrap_or(size);
            // Of the picture itself: who flips it, moves them.
            let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(x, y)| {
                let (x, y) = (
                    if sprite.flip_x { 1.0 - x } else { x },
                    if sprite.flip_y { 1.0 - y } else { y },
                );
                (Vec2::new(x, y) - 0.5 - anchor.as_vec()) * size
            });
            let (rect, mode) = (sprite.rect, &sprite.image_mode);
            let what = format!("{} {rect:?} {mode:?}", name.unwrap_or("-"));
            (what, Drawn::of(place, corners, sprite.color))
        } else if let Some((text, font, color)) = text {
            let from = -anchor.as_vec();
            let corners = [from, from + Vec2::X, from + Vec2::ONE, from + Vec2::Y];
            let what = format!("text {:?} {:?}", text.0, font.font_size);
            (what, Drawn::of(place, corners, color.0))
        } else {
            continue;
        };
        if drawn.color[3] > 0.002 && drawn.is_within(middle, half + 1.0) {
            let is_inside = drawn.is_within(middle, half);
            all.entry(what)
                .or_default()
                .push(Drawn { is_inside, ..drawn });
        }
    }
    all
}

pub(crate) fn press(app: &mut App, key: KeyCode, state: ButtonState) {
    let world = app.world_mut();
    let mut windows = world.query_filtered::<Entity, With<PrimaryWindow>>();
    let window = windows.single(world).unwrap();
    world.write_message(KeyboardInput {
        key_code: key,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state,
        text: None,
        repeat: false,
        window,
    });
}

/// What bends and colours the whole picture.
fn effects(app: &mut App) -> Vec<String> {
    type Of = (
        Option<&'static Grade>,
        Option<&'static Glow>,
        Option<&'static CardLook>,
        Option<&'static DistortionUniform>,
        Option<&'static HeatHaze>,
    );
    let world = app.world_mut();
    let mut front = world.query_filtered::<(Of, &Transform), With<ParallaxCamera>>();
    let mut middle = world.query_filtered::<Of, With<WorldCamera>>();
    let mut overlay = world.query_filtered::<Of, With<OverlayCamera>>();
    let ((grade, glow, _, waves, haze), place) = front.single(world).unwrap();
    let waves = waves.map(|waves| waves.waves);
    vec![
        format!("{place:.3?} {grade:.3?} {glow:.3?} {waves:.3?} {haze:.3?}"),
        format!("{:.3?}", middle.single(world).unwrap().0),
        format!("{:.3?}", overlay.single(world).map(|of| (of.1, of.2))),
    ]
}

/// The sounds that have begun.
#[derive(Default)]
struct Tape {
    known: HashSet<Entity>,
    clips: BTreeMap<String, usize>,
}

impl Tape {
    fn listen(&mut self, app: &mut App) {
        let world = app.world_mut();
        for (sound, player) in world.query::<(Entity, &AudioPlayer)>().iter(world) {
            if self.known.insert(sound) {
                let clip = player.0.path().map(ToString::to_string);
                *self.clips.entry(clip.unwrap_or_default()).or_default() += 1;
            }
        }
    }
}

/// A host and his only client, side by side.
pub(crate) struct Pair {
    pub host: App,
    pub client: App,
    /// Of the host and the client.
    tapes: [Tape; 2],
}

impl Pair {
    /// In the lobby.
    pub fn new() -> Self {
        let mut pair = Self {
            host: Self::game(),
            client: Self::game(),
            tapes: default(),
        };
        pair.open();
        pair.join();
        pair
    }

    /// A game of its own in the lobby.
    fn game() -> App {
        let mut app = headless();
        let tick = Duration::from_secs_f64(1.0 / 60.0);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(tick));
        app.insert_resource(GameScreen::Online);
        app
    }

    fn open(&mut self) {
        let mut net = self.host.world_mut().resource_mut::<NetSession>();
        net.tailscale_probed = true;
        net.start_host(0).expect("a free port");
    }

    fn join(&mut self) {
        let net = self.host.world().resource::<NetSession>();
        let port = net.peer.as_ref().unwrap().local_addr().port();
        let mut net = self.client.world_mut().resource_mut::<NetSession>();
        net.start_client(&format!("127.0.0.1:{port}"))
            .expect("a client");
        self.run(40);
        assert_eq!(self.host.world().resource::<NetSession>().client_mask(), 2);
        // What was played before does not count.
        self.tapes.iter_mut().for_each(|tape| tape.clips.clear());
    }

    pub fn on_level(index: usize) -> Self {
        let mut pair = Self::new();
        pair.start(index);
        pair
    }

    fn start(&mut self, index: usize) {
        let world = self.host.world_mut();
        world.resource_mut::<CampaignState>().index = index;
        let mut roster = CoopRoster::single_player(1);
        roster.join(1, 1);
        world.insert_resource(roster);
        world.resource_mut::<MissionFail>().restart = true;
        world.insert_resource(GameScreen::Playing);
    }

    pub fn step_client(&mut self) {
        self.client.update();
        self.tapes[1].listen(&mut self.client);
    }

    pub fn step_host(&mut self) {
        self.host.update();
        self.tapes[0].listen(&mut self.host);
    }

    pub fn run(&mut self, steps: usize) {
        for _ in 0..steps {
            self.step_client();
            self.step_host();
        }
    }

    /// Nobody dies, and the pockets are full.
    fn cheer_up(&mut self) {
        let world = self.host.world_mut();
        for mut life in world.query::<&mut PlayerLife>().iter_mut(world) {
            life.invuln = f32::MAX;
        }
        for mut hero in world.query::<&mut Player>().iter_mut(world) {
            hero.special_ammo = 3;
        }
    }

    /// What only one of them has heard, or more often than the other.
    pub fn unheard(&self) -> Option<String> {
        let [host, client] = [[0, 1], [1, 0]].map(|[one, other]| {
            let (one, other) = (&self.tapes[one].clips, &self.tapes[other].clips);
            let lost = one.iter().filter(|(clip, n)| other.get(*clip) != Some(n));
            lost.collect::<Vec<_>>()
        });
        let is_same = host.is_empty() && client.is_empty();
        (!is_same).then(|| format!("heard by the host {host:?}, by the client {client:?}"))
    }

    /// What one of them shows and the other does not, once the client has shown the
    /// last tick of the host.
    fn differences(&mut self) -> Vec<String> {
        // What did not fit into the last tick is told in the next ones.
        for _ in 0..8 {
            let world = self.host.world_mut();
            world.resource_mut::<NetSession>().clock += 1.0 / 60.0;
            world.run_system_cached(capture_scene).unwrap();
            self.step_client();
        }
        // The last words of the host come. The own hero must not stay ahead of them.
        self.step_client();
        let mut net = self.client.world_mut().resource_mut::<NetSession>();
        (net.pred_state, net.latest_world) = (None, None);
        for _ in 0..30 {
            self.step_client();
        }
        // The time of both has gone by.
        let world = self.host.world_mut();
        world.resource_mut::<NetSession>().clock += 31.0 / 60.0;
        let (host, mut client) = (picture(&mut self.host), picture(&mut self.client));
        assert!(host.len() > 1, "the host shows next to nothing");
        let mut all = vec![];
        let effects = effects(&mut self.host)
            .into_iter()
            .zip(effects(&mut self.client));
        for (one, other) in effects.filter(|(one, other)| one != other) {
            all.push(format!("{one} of the host is not {other}"));
        }
        let rain = Downpour::of(self.host.world().resource::<Weather>()).unwrap_or_default();
        let other = self.client.world().resource::<Mirror>().downpour;
        if rain != other {
            all.push(format!("{rain:?} of the host is not {other:?}"));
        }
        all.extend(self.unheard());
        for (what, drawn) in host {
            let others = client.entry(what.clone()).or_default();
            for one in drawn {
                if one.take_out_of(others).is_none() && one.is_inside {
                    all.push(format!("only the host: {what} {one:?}"));
                }
            }
        }
        for (what, drawn) in client {
            let extra = drawn.into_iter().filter(|one| one.is_inside);
            all.extend(extra.map(|one| format!("only the client: {what} {one:?}")));
        }
        all
    }
}

#[test]
fn the_client_shows_the_level_of_the_host() {
    let mut pair = Pair::on_level(0);
    for _ in 0..6 {
        pair.run(70);
        let world = pair.client.world_mut();
        assert_eq!(*world.resource::<GameScreen>(), GameScreen::Playing);
        assert_eq!(world.query::<&Player>().iter(world).count(), 0);
        let differences = pair.differences();
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }
}

/// The differences while both players do everything that this hero can.
fn differences_of(bro: usize) -> Vec<String> {
    let mut pair = Pair::on_level(0);
    pair.run(400);
    let world = pair.host.world_mut();
    let mut pending = world.resource_mut::<CoopPendingSwitches>();
    for slot in [0, 1] {
        pending.queue(slot, *bro_defs::by_id(bro).unwrap(), false);
    }
    pair.run(30);
    let mut all = vec![];
    for key in KEYS {
        pair.cheer_up();
        for (step, state) in [
            (2, Some(ButtonState::Pressed)),
            (4, None),
            (7, None),
            (20, None),
            (40, Some(ButtonState::Released)),
            (60, None),
        ] {
            if let Some(state) = state {
                press(&mut pair.host, key, state);
                press(&mut pair.client, key, state);
            }
            pair.run(step);
            let of_what = |line| format!("{bro} {key:?} +{step}: {line}");
            all.extend(pair.differences().into_iter().take(4).map(of_what));
        }
    }
    all
}

/// Collects what is wrong in all cases, or in those of the variable `CASES`.
fn check_all(count: usize, differences: impl Fn(usize) -> Vec<String> + Sync) {
    let (next, all) = (AtomicUsize::new(0), Mutex::new(vec![]));
    let cases: Vec<usize> = match std::env::var("CASES") {
        Ok(few) => few.split(',').map(|id| id.parse().unwrap()).collect(),
        Err(_) => (0..count).collect(),
    };
    std::thread::scope(|scope| {
        for _ in 0..10 {
            scope.spawn(|| {
                while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let differences = differences(*case);
                    all.lock().unwrap().extend(differences);
                }
            });
        }
    });
    let all = all.into_inner().unwrap();
    assert!(all.is_empty(), "{}", all.join("\n"));
}

#[test]
fn the_client_shows_every_deed_of_every_hero() {
    check_all(bro_defs::BROS.len(), differences_of);
}

#[test]
fn the_client_shows_every_level() {
    check_all(CAMPAIGN_MISSIONS.len(), |level| {
        let mut pair = Pair::on_level(level);
        pair.run(60);
        let mut all = vec![];
        for step in 0..3 {
            if step > 0 {
                let world = pair.host.world_mut();
                let mut doodads = world.resource::<LevelData>().doodads.clone();
                doodads.sort_by_key(|doodad| doodad.x);
                let at = &doodads[step * (doodads.len() - 1) / 2];
                let at = Vec2::new(at.x as f32, at.y as f32 + 1.0) * TILE;
                let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
                for mut place in heroes.iter_mut(world) {
                    place.translation = at.extend(place.translation.z);
                }
            }
            pair.cheer_up();
            pair.run(60);
            let differences = pair.differences().into_iter().take(5);
            all.extend(differences.map(|line| format!("{level} P0 step {step}: {line}")));
        }
        all
    });
}

/// Every scene besides the ordinary level, by how the host gets there.
fn scenes() -> Vec<(String, Box<dyn Fn() -> Pair + Sync>)> {
    fn of_host(start: impl Fn(&mut World) + Sync + 'static) -> Box<dyn Fn() -> Pair + Sync> {
        Box::new(move || {
            let mut pair = Pair::on_level(0);
            pair.run(20);
            start(pair.host.world_mut());
            pair
        })
    }
    let mut all = vec![
        (
            "flight".to_string(),
            of_host(|world| world.resource_mut::<Flight>().is_due = true),
        ),
        (
            "credits".to_string(),
            of_host(|world| world.resource_mut::<Credits>().is_due = true),
        ),
        (
            "victory".to_string(),
            of_host(|world| world.resource_mut::<ExtractionState>().finish_in(0.1)),
        ),
        (
            "failure".to_string(),
            of_host(|world| world.resource_mut::<MissionFail>().active = true),
        ),
    ];
    let cards = BOSS_CUTSCENES.iter().map(|card| card.id);
    // All of them are made alike.
    let intros = bro_intros::INTROS.iter().map(|intro| intro.id).step_by(8);
    all.extend(cards.chain(intros).map(|id| {
        let start = of_host(move |world| world.resource_mut::<CutsceneQueue>().0 = Some(id));
        (format!("cutscene {id}"), start)
    }));
    all
}

#[test]
fn the_client_shows_every_scene() {
    let scenes = scenes();
    check_all(scenes.len(), |case| {
        let (name, start) = &scenes[case];
        let mut pair = start();
        let mut all = vec![];
        for step in 0..5 {
            pair.run(45);
            let differences = pair.differences().into_iter().take(4);
            all.extend(differences.map(|line| format!("{name} ({case}) step {step}: {line}")));
        }
        all
    });
}

#[test]
fn a_client_who_comes_back_sees_everything() {
    let mut pair = Pair::on_level(0);
    pair.run(400);
    let mut all = vec![];
    for is_another_host in [false, true] {
        pair.client.world_mut().resource_mut::<NetSession>().stop();
        pair.client.insert_resource(GameScreen::Online);
        pair.run(30);
        if is_another_host {
            pair.host = Pair::game();
            pair.open();
        }
        pair.join();
        if is_another_host {
            pair.start(0);
        }
        pair.run(60);
        pair.tapes.iter_mut().for_each(|tape| tape.clips.clear());
        let differences = pair.differences().into_iter().take(5);
        all.extend(differences.map(|line| format!("another host: {is_another_host}: {line}")));
    }
    assert!(all.is_empty(), "{}", all.join("\n"));
}

#[test]
fn the_client_shows_a_duel() {
    let mut pair = Pair::new();
    // The music of the lobby goes on, and the client begins to hear it.
    pair.tapes[0].known.clear();
    let world = pair.host.world_mut();
    let mut roster = CoopRoster::single_player(1);
    roster.join(1, 1);
    world.insert_resource(roster);
    let mut versus = world.resource_mut::<VersusState>();
    versus.kind = VersusKind::Deathmatch;
    versus.start_session(0);
    world.insert_resource(GameScreen::HeroSelect);
    let mut all = vec![];
    for step in 0..13 {
        let keys: &[KeyCode] = match step {
            1 => &[KeyCode::ArrowRight],
            2.. => &[KeyCode::KeyZ],
            _ => &[],
        };
        for &key in keys {
            press(&mut pair.host, key, ButtonState::Pressed);
            press(&mut pair.client, key, ButtonState::Pressed);
        }
        pair.run(20);
        for &key in keys {
            press(&mut pair.host, key, ButtonState::Released);
            press(&mut pair.client, key, ButtonState::Released);
        }
        if step == 9 {
            let mut versus = pair.host.world_mut().resource_mut::<VersusState>();
            (versus.round_over, versus.winner) = (true, Some(0));
        }
        pair.run(20);
        let screen = *pair.host.world().resource::<GameScreen>();
        let differences = pair.differences().into_iter().take(4);
        all.extend(differences.map(|line| format!("step {step} {screen:?}: {line}")));
    }
    let screen = *pair.host.world().resource::<GameScreen>();
    assert_eq!(screen, GameScreen::HeroSelect, "the scores lead here");
    assert!(all.is_empty(), "{}", all.join("\n"));
}
