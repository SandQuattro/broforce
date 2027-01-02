//! The client shows what the host has written down.

use std::collections::{HashMap, HashSet};

use bevy::camera::ScalingMode;
use bevy::image::ImageAddressMode;
use bevy::math::Affine3A;
use bevy::prelude::*;
use bevy::sprite::Anchor;
use platformer_core::rain::RainShower;

use super::is_mirrored;
use super::parts::{
    Figure, Holder, Kind, NO_PICTURE, Picture, Sampling, View, Words, read_base, read_clip,
    read_name, read_place, read_rain,
};
use super::playhead::Playhead;
use super::shapes::Shapes;
use super::sounds::Speaker;
use super::store::{BASE, FRAME, PLACE, Receiver, Replica};
use crate::ambience::AmbientLoop;
use crate::assets::{load_local_audio, picture_by_name};
use crate::audio::{MusicPlayer, MusicState};
use crate::coop::MAX_LOCAL_PLAYERS;
use crate::flow::{MissionFail, Stage};
use crate::layers::{OverlayCamera, WorldCamera};
use crate::menu::{GameScreen, MenuState};
use crate::net::NetSession;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::rain::{Cover, Downpour, Showers};
use crate::vfx::DistortionUniform;

/// Who is farther away in the next tick has jumped there.
const LEAP: f32 = 64.0;
/// Above all that the host shows.
const Z_BARS: f32 = 890.0;
/// Larger than any screen.
const BAR: f32 = 4000.0;

/// On everything that stands for something of the host.
#[derive(Component)]
pub struct Mirrored;

/// A thing whose top leans so far to the side for its height, which no [`Transform`] can.
#[derive(Component)]
pub struct Lean(f32);

/// The black around the picture of the host on a screen of another shape.
#[derive(Component)]
pub struct Bar;

struct Shown {
    entity: Entity,
    life: u32,
    holder: Holder,
    z: f32,
    /// Half of its way goes to the other side than on the host.
    is_turned: bool,
}

/// A hero of the host at the time of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeroSeen {
    pub at: Vec2,
    pub faces_left: bool,
}

/// The own hero does not wait for the host.
#[derive(Default)]
struct Own {
    slot: u8,
    /// Where he will be as soon as the host knows what his player does. `None` if nobody
    /// can tell.
    ahead: Option<HeroSeen>,
    /// Whether the last picture had him ahead.
    was_ahead: bool,
    /// How far he and all that he holds are from where the host shows them.
    away: Vec2,
    /// What is left of a jump between the two ways of showing him.
    slack: Vec2,
}

impl Own {
    /// Seconds in which most of the slack goes.
    const CATCH_UP: f32 = 0.05;

    fn step(&mut self, seen: Option<HeroSeen>, dt: f32) {
        let ahead = self.ahead.zip(seen).map(|(ahead, seen)| ahead.at - seen.at);
        let target = ahead.unwrap_or_default();
        if ahead.is_some() != self.was_ahead {
            self.was_ahead = ahead.is_some();
            self.slack = self.away - target;
            if self.slack.length() > LEAP {
                self.slack = Vec2::ZERO;
            }
        }
        self.slack *= (-dt / Self::CATCH_UP).exp();
        self.away = target + self.slack;
    }

    /// Where the host's `x` is for him, if he looks to the other side than on the host.
    fn mirror(&self, seen: Option<HeroSeen>) -> Option<f32> {
        let (ahead, seen) = self.ahead.zip(seen)?;
        (ahead.faces_left != seen.faces_left).then_some(seen.at.x)
    }
}

/// What the client knows of the picture of the host.
#[derive(Resource, Default)]
pub struct Mirror {
    pub receiver: Receiver,
    playhead: Playhead,
    shown: HashMap<u16, Shown>,
    /// The last picture of the scene before, until this one begins.
    old: Vec<Entity>,
    /// The pictures of the names of this scene.
    pictures: HashMap<u16, Handle<Image>>,
    clips: HashMap<u16, Handle<AudioSource>>,
    speaker: Speaker,
    pub downpour: Downpour,
    /// Where the last rain ends.
    cover: Cover,
    /// The pictures of this scene and of the one before.
    albums: [HashMap<(String, Sampling), Handle<Image>>; 2],
    heroes: [Option<HeroSeen>; MAX_LOCAL_PLAYERS],
    own: Own,
    /// 0 while nothing of the host is shown.
    half_height: f32,
    /// The level behind the own menus had to go.
    is_homeless: bool,
    shown_at: f64,
}

impl Mirror {
    /// Another scene begins.
    pub fn clear(&mut self, scene: u32) {
        self.receiver.clear(scene);
        self.old
            .extend(self.shown.drain().map(|(_, was)| was.entity));
        self.pictures.clear();
        self.clips.clear();
        self.albums.swap(0, 1);
        self.albums[0].clear();
        self.heroes = default();
        self.own = default();
    }

    /// A packet of the host has come.
    pub fn take(&mut self, now: f64, packet: &[u8]) {
        if let Some(sent) = self.receiver.take(packet) {
            self.playhead.note(now, sent);
        }
    }

    /// The host was there at the time `sent`, even if nothing has changed.
    pub fn note(&mut self, now: f64, sent: f64) {
        self.playhead.note(now, sent);
    }

    /// The time of the host to show now.
    pub fn time(&mut self, now: f64) -> f64 {
        self.playhead.at(now)
    }

    /// Another host, or the same one once more. His clock and the numbers of his packets
    /// begin anew, and no packet counts before he has named the scene.
    pub fn meet_host(&mut self) {
        self.clear(0);
        self.receiver = default();
        self.playhead.clear();
    }

    /// Where the hero of this slot will be when the host has heard of the last input.
    pub fn predict(&mut self, slot: u8, ahead: Option<HeroSeen>) {
        (self.own.slot, self.own.ahead) = (slot, ahead);
    }

    fn picture(
        &mut self,
        images: &mut Assets<Image>,
        name: &str,
        sampling: Sampling,
    ) -> Handle<Image> {
        let key = (name.to_owned(), sampling);
        if let Some(known) = self.albums[0].get(&key) {
            return known.clone();
        }
        let handle = self.albums[1].remove(&key).unwrap_or_else(|| {
            let Some(mut image) = picture_by_name(name, sampling.is_linear) else {
                error!("the host shows {name}, which this game does not have");
                return Handle::default();
            };
            if sampling.repeats {
                let sampler = image.sampler.get_or_init_descriptor();
                sampler.address_mode_u = ImageAddressMode::Repeat;
                sampler.address_mode_v = ImageAddressMode::Repeat;
            }
            images.add(image)
        });
        self.albums[0].insert(key, handle.clone());
        handle
    }

    /// Everything that was shown goes.
    fn empty(&mut self, world: &mut World) {
        let shown = self.shown.drain().map(|(_, shown)| shown.entity);
        for entity in shown.chain(self.old.drain(..)) {
            world.try_despawn(entity).ok();
        }
        self.speaker.stop(world);
        self.downpour = default();
        let mut showers = world.query_filtered::<Entity, With<RainShower>>();
        for shower in showers.iter(world).collect::<Vec<_>>() {
            world.despawn(shower);
        }
    }

    fn show(&mut self, world: &mut World, now: f64) {
        let Ok(camera) = world
            .query_filtered::<Entity, With<ParallaxCamera>>()
            .single(world)
        else {
            return;
        };
        let time = self.playhead.at(now);
        self.receiver.run(time);
        self.read_names(world);

        let (mut view, mut things) = (None, HashSet::new());
        self.heroes = default();
        self.downpour = default();
        for (id, entry) in self.receiver.entries() {
            match Kind::of(entry) {
                Some(Kind::Camera) => view = view_of(entry, time),
                Some(Kind::Hero) => {
                    if let Some((Holder::Hero(slot), _)) = read_base(entry)
                        && let Some(hero) = self.heroes.get_mut(usize::from(slot))
                    {
                        *hero = place_of(entry, time).map(|at| HeroSeen {
                            at,
                            faces_left: entry.group(FRAME) == [1],
                        });
                    }
                }
                Some(Kind::Sprite | Kind::Text | Kind::Shape) => {
                    things.insert(id);
                }
                Some(Kind::Rain) => {
                    if let Some(rain) = read_rain(entry) {
                        (self.downpour, self.cover) = rain;
                    }
                }
                Some(Kind::Name | Kind::Clip | Kind::Sound) | None => {}
            }
        }
        let Some(view) = view else {
            return;
        };
        for entity in self.old.drain(..) {
            world.try_despawn(entity).ok();
        }
        if !std::mem::replace(&mut self.is_homeless, true)
            && let Err(error) = world.run_system_cached(clear_stage)
        {
            error!("the own level stays in the picture of the host: {error}");
        }
        if self.half_height == 0.0 {
            world.run_system_cached(silence).ok();
        }
        let place = view.at.truncate().extend(0.0);
        let place =
            Transform::from_translation(place).with_scale(Vec2::splat(view.at.z).extend(1.0));
        if let Some(mut now) = world.get_mut::<Transform>(camera) {
            now.set_if_neq(place);
        }
        set_effects(world, &view);
        if self.half_height != view.half_height {
            self.half_height = view.half_height;
            frame(world, Some(view.half_height));
        }

        let seen = self
            .heroes
            .get(usize::from(self.own.slot))
            .copied()
            .flatten();
        let dt = (now - std::mem::replace(&mut self.shown_at, now)).clamp(0.0, 0.1);
        self.own.step(seen, dt as f32);
        self.shown.retain(|id, shown| {
            let stays = things.contains(id);
            if !stays {
                world.try_despawn(shown.entity).ok();
            }
            stays
        });
        let scene = Scene {
            pictures: &self.pictures,
            camera,
            own: &self.own,
            mirror: self.own.mirror(seen),
            time,
        };
        for (id, entry) in self.receiver.entries() {
            if things.contains(&id) {
                scene.show(world, &mut self.shown, id, entry);
            }
        }
        let speaker = &mut self.speaker;
        speaker.play(world, &self.clips, &mut self.receiver, time);
    }

    fn read_names(&mut self, world: &mut World) {
        let server = world.resource::<AssetServer>();
        for (id, entry) in self.receiver.entries() {
            if Kind::of(entry) == Some(Kind::Clip)
                && !self.clips.contains_key(&id)
                && let Some(path) = read_clip(entry)
            {
                let clip = load_local_audio(server, &format!("{path}.wav"));
                self.clips.insert(id, clip);
            }
        }
        let mut new = vec![];
        for (id, entry) in self.receiver.entries() {
            if Kind::of(entry) == Some(Kind::Name)
                && !self.pictures.contains_key(&id)
                && let Some((name, sampling)) = read_name(entry)
            {
                new.push((id, name.to_owned(), sampling));
            }
        }
        let mut images = world.resource_mut::<Assets<Image>>();
        for (id, name, sampling) in new {
            let picture = self.picture(&mut images, &name, sampling);
            self.pictures.insert(id, picture);
        }
    }
}

fn clear_stage(mut commands: Commands, stage: Stage) {
    stage.clear(&mut commands);
}

/// The music and the air of the own menu end.
#[allow(clippy::type_complexity)]
fn silence(
    mut commands: Commands,
    mut music: ResMut<MusicState>,
    sounds: Query<Entity, Or<(With<MusicPlayer>, With<AmbientLoop>)>>,
) {
    *music = default();
    for sound in &sounds {
        commands.entity(sound).despawn();
    }
}

/// Where an entry is at this time.
fn place_of(entry: &Replica, time: f64) -> Option<Vec2> {
    let at = read_place(entry.group(PLACE))?;
    let way = entry
        .way(time)
        .and_then(|way| Some((read_place(way.to)?, way.share)));
    Some(match way {
        Some((to, share)) if at.distance(to) <= LEAP => at.lerp(to, share),
        _ => at,
    })
}

fn view_of(entry: &Replica, time: f64) -> Option<View> {
    let mut view = View::read(entry)?;
    if let Some(way) = entry.way(time)
        && let Some(to) = View::read_place(way.to)
        && view.at.distance(to) <= LEAP
    {
        view.at = view.at.lerp(to, way.share);
    }
    Some(view)
}

/// What all things of one picture share.
struct Scene<'a> {
    pictures: &'a HashMap<u16, Handle<Image>>,
    camera: Entity,
    own: &'a Own,
    /// The line at which the things of the own hero change sides.
    mirror: Option<f32>,
    time: f64,
}

impl Scene<'_> {
    fn show(
        &self,
        world: &mut World,
        all: &mut HashMap<u16, Shown>,
        id: u16,
        entry: &mut Replica,
    ) -> Option<()> {
        let mut at = place_of(entry, self.time)?;
        let changed = entry.look();
        let old = all.get(&id).filter(|shown| {
            shown.life == entry.life() && world.entities().contains_spawned(shown.entity)
        });
        let (holder, z) = match old {
            Some(shown) if changed & 1 << BASE == 0 => (shown.holder, shown.z),
            _ => read_base(entry)?,
        };
        let is_held = |holder: Holder| holder == Holder::Camera;
        let old = old.filter(|shown| is_held(shown.holder) == is_held(holder));
        let mut is_turned = false;
        if let Holder::Hero(slot) | Holder::Above(slot) = holder
            && slot == self.own.slot
        {
            if let (Some(line), Holder::Hero(_)) = (self.mirror, holder) {
                at.x = 2.0 * line - at.x;
                is_turned = true;
            }
            at += self.own.away;
        }
        if let Some(shown) = old
            && changed & !(1 << PLACE) == 0
            && shown.is_turned == is_turned
        {
            let mut place = world.get_mut::<Transform>(shown.entity)?;
            let to = at.extend(z);
            if place.translation != to {
                place.translation = to;
            }
            return Some(());
        }
        let picture = match Kind::of(entry) {
            Some(Kind::Sprite) => Some(Picture::read(entry)?),
            _ => None,
        };
        let image = match picture.as_ref().map(|picture| picture.image) {
            Some(NO_PICTURE) | None => Handle::default(),
            Some(number) => match self.pictures.get(&number) {
                Some(image) => image.clone(),
                // Its name is still on the way.
                None => {
                    entry.put_off(changed);
                    return None;
                }
            },
        };
        let entity = match old {
            Some(shown) => shown.entity,
            None => {
                if let Some(shown) = all.remove(&id) {
                    world.try_despawn(shown.entity).ok();
                }
                let entity = world.spawn(Mirrored).id();
                if holder == Holder::Camera {
                    world.entity_mut(entity).insert(ChildOf(self.camera));
                }
                entity
            }
        };
        let place = Transform::from_translation(at.extend(z));
        if let Some(mut picture) = picture {
            if is_turned {
                picture = picture.mirrored();
            }
            let place = place
                .with_rotation(Quat::from_rotation_z(picture.turn))
                .with_scale(picture.scale.extend(1.0));
            let sprite = Sprite {
                image,
                rect: picture.rect,
                flip_x: picture.flip.x,
                flip_y: picture.flip.y,
                custom_size: Some(picture.size),
                image_mode: picture.mode,
                color: picture.color,
                ..default()
            };
            let look = (sprite, Anchor(picture.anchor), place);
            world.entity_mut(entity).insert(look);
            match picture.lean {
                0.0 => world.entity_mut(entity).remove::<Lean>(),
                lean => world.entity_mut(entity).insert(Lean(lean)),
            };
        } else if Kind::of(entry) == Some(Kind::Shape) {
            let figure = Figure::read(entry)?;
            let place = place
                .with_rotation(Quat::from_rotation_z(figure.turn))
                .with_scale(figure.scale.extend(1.0));
            world.entity_mut(entity).insert(place);
            Shapes::dress(world, entity, figure.shape, &figure.numbers);
        } else {
            let words = Words::read(entry)?;
            let place = place
                .with_rotation(Quat::from_rotation_z(words.turn))
                .with_scale(words.scale.extend(1.0));
            let font = TextFont {
                font_size: FontSize::Px(words.font_size),
                ..default()
            };
            let look = (font, TextColor(words.color), Anchor(words.anchor), place);
            world.entity_mut(entity).insert((Text2d(words.text), look));
        }
        let shown = Shown {
            entity,
            life: entry.life(),
            holder,
            z,
            is_turned,
        };
        all.insert(id, shown);
        Some(())
    }
}

/// Puts an effect on a camera, or takes it away.
fn set_effect<T: Component + PartialEq + Copy>(
    world: &mut World,
    camera: Entity,
    effect: Option<T>,
) {
    if world.get::<T>(camera).copied() == effect {
        return;
    }
    let mut camera = world.entity_mut(camera);
    match effect {
        Some(effect) => camera.insert(effect),
        None => camera.remove::<T>(),
    };
}

/// Sets the effects of all cameras.
fn set_effects(world: &mut World, view: &View) {
    let mut front = world.query_filtered::<Entity, With<ParallaxCamera>>();
    if let Ok(camera) = front.single(world) {
        set_effect(world, camera, view.grades[0]);
        set_effect(world, camera, view.glows[0]);
        bend(world, camera, view);
    }
    let mut of_world = world.query_filtered::<Entity, With<WorldCamera>>();
    if let Ok(camera) = of_world.single(world) {
        set_effect(world, camera, view.grades[1]);
    }
    let mut overlay = world.query_filtered::<Entity, With<OverlayCamera>>();
    if let Ok(camera) = overlay.single(world) {
        set_effect(world, camera, view.glows[1]);
        set_effect(world, camera, view.card);
    }
}

/// Lays the waves and the hot air over the part of this screen that the picture of the
/// host takes.
fn bend(world: &mut World, camera: Entity, view: &View) {
    let size = world.get::<Camera>(camera);
    let size = size.and_then(Camera::logical_viewport_size);
    let host = Vec2::new(VIEW_HALF_WIDTH, view.half_height.max(1.0));
    let size = size.filter(|size| size.min_element() > 1.0).unwrap_or(host);
    // The larger of the two in each direction, as `frame` sets it.
    let own = size * (host / size).max_element();
    let share = host / own;
    let middle = |x: f32, y: f32| (Vec2::new(x, y) - 0.5) * share + 0.5;
    let mut waves = view.waves;
    for wave in waves.iter_mut().filter(|wave| wave.w > 0.0) {
        *wave = (middle(wave.x, wave.y), wave.zw() * share.y).into();
    }
    let params = Vec4::new(own.x / own.y, 0.0, 0.0, 0.0);
    set_effect(world, camera, Some(DistortionUniform { waves, params }));
    let haze = view.haze.map(|mut haze| {
        for area in haze.areas.iter_mut().filter(|area| area.z > 0.0) {
            *area = (middle(area.x, area.y), area.zw() * share).into();
        }
        haze
    });
    set_effect(world, camera, haze);
}

/// Shows the whole picture of the host on a screen of any shape, with black around it.
/// `None` is the picture of the own game.
fn frame(world: &mut World, half_height: Option<f32>) {
    let width = 2.0 * VIEW_HALF_WIDTH;
    let mut front = world.query_filtered::<Entity, With<ParallaxCamera>>();
    let Ok(camera) = front.single(world) else {
        return;
    };
    let children = world.get::<Children>(camera);
    let children: Vec<_> = children.into_iter().flatten().copied().collect();
    for entity in [camera].into_iter().chain(children) {
        let lens = world.get_mut::<Projection>(entity);
        if let Some(Projection::Orthographic(lens)) = lens.map(Mut::into_inner) {
            lens.scaling_mode = match half_height {
                Some(half) => ScalingMode::AutoMin {
                    min_width: width,
                    min_height: 2.0 * half,
                },
                None => ScalingMode::FixedHorizontal {
                    viewport_width: width,
                },
            };
        }
    }
    let mut bars = world.query_filtered::<Entity, With<Bar>>();
    for bar in bars.iter(world).collect::<Vec<_>>() {
        world.despawn(bar);
    }
    let Some(half) = half_height else {
        return;
    };
    for side in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
        let at = side * (Vec2::new(VIEW_HALF_WIDTH, half) + 0.5 * BAR);
        world.spawn((
            Bar,
            Sprite::from_color(Color::BLACK, Vec2::splat(BAR)),
            Transform::from_translation(at.extend(Z_BARS)),
            ChildOf(camera),
        ));
    }
}

/// Runs on a client in place of the whole level.
pub fn show_mirror(world: &mut World) {
    let net = world.resource::<NetSession>();
    let (is_client, now) = (net.is_client(), net.clock);
    let screen = *world.resource::<GameScreen>();
    if is_client && is_mirrored(screen) {
        world.resource_scope(|world, mut mirror: Mut<Mirror>| mirror.show(world, now));
    }
}

/// Runs after the places of all things are known.
pub fn lean_over(mut things: Query<(&Transform, &Lean, &mut GlobalTransform), Without<ChildOf>>) {
    for (place, lean, mut at) in &mut things {
        let shear = Mat3::from_cols(Vec3::X, Vec3::new(lean.0, 1.0, 0.0), Vec3::Z);
        *at = (place.compute_affine() * Affine3A::from_mat3(shear)).into();
    }
}

/// The drops fall here as the host lets them fall.
pub fn fall_rain_of_host(
    time: Res<Time<Real>>,
    net: Res<NetSession>,
    mirror: Res<Mirror>,
    mut showers: Showers,
) {
    let speed = if net.host_paused {
        0.0
    } else {
        net.host_time_scale
    };
    let dt = time.delta_secs().min(0.1) * speed;
    showers.fall(dt, mirror.downpour, |col, row| {
        mirror.cover.is_solid(col, row)
    });
}

/// The picture of the host goes with him, and the own game comes back.
pub fn leave_mirror(world: &mut World) {
    let is_client = world.resource::<NetSession>().is_client();
    let screen = *world.resource::<GameScreen>();
    world.resource_scope(|world, mut mirror: Mut<Mirror>| {
        if mirror.half_height != 0.0 && !(is_client && is_mirrored(screen)) {
            mirror.empty(world);
            mirror.half_height = 0.0;
            frame(world, None);
            set_effects(world, &View::default());
            let mut camera = world.query_filtered::<&mut Transform, With<ParallaxCamera>>();
            for mut place in camera.iter_mut(world) {
                place.scale = Vec3::ONE;
            }
        }
        if mirror.is_homeless && !is_client {
            mirror.is_homeless = false;
            world.resource_mut::<MenuState>().keep_bro_on_restart = true;
            world.resource_mut::<MissionFail>().restart = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::mirror::parts::{write_base, write_place};
    use crate::net::mirror::store::{Draft, Sender};

    /// The client has shown a scene with one thing.
    fn show(app: &mut App, scene: u32, number: u32, write: impl Fn(&mut Draft)) -> Entity {
        let now = f64::from(number);
        let mut host = Sender::default();
        let mut mirror = app.world_mut().remove_resource::<Mirror>().unwrap();
        mirror.meet_host();
        mirror.clear(scene);
        host.begin(now, 1);
        let view = View {
            at: 2.0 * Vec3::Z,
            half_height: 100.0,
            ..default()
        };
        let writes: [&dyn Fn(&mut Draft); 2] = [&|draft| view.write(draft), &write];
        for write in writes {
            let id = host.add(0, false);
            let mut draft = Draft::default();
            write(&mut draft);
            host.put(id, &draft);
        }
        for packet in host.pack(scene, 1000, usize::MAX, 1) {
            mirror.take(now, &packet);
        }
        mirror.show(app.world_mut(), now + 1.0);
        let shown: Vec<_> = mirror.shown.values().map(|shown| shown.entity).collect();
        app.insert_resource(mirror);
        assert_eq!(shown.len(), 1, "scene {scene}");
        shown[0]
    }

    #[test]
    fn a_new_scene_does_not_wear_the_old_one() {
        let mut app = crate::app::headless();
        app.update();
        let words = show(&mut app, 1, 1, |draft| {
            write_base(draft, Kind::Text, Holder::World, 1.0);
            write_place(draft, Vec2::ZERO);
            let words = Words {
                text: "GO".into(),
                font_size: 8.0,
                anchor: Vec2::ZERO,
                scale: Vec2::ONE,
                turn: 0.0,
                color: Color::WHITE,
            };
            words.write(draft);
        });
        assert!(app.world().get::<Text2d>(words).is_some());
        let dot = show(&mut app, 2, 2, |draft| {
            write_base(draft, Kind::Sprite, Holder::World, 1.0);
            write_place(draft, Vec2::ZERO);
            let size = Vec2::ONE;
            let (dot, anchor) = (Sprite::from_color(Color::WHITE, size), Anchor::CENTER);
            Picture::of(&dot, &anchor, NO_PICTURE, size, Mat2::IDENTITY).write(draft);
        });
        assert!(app.world().get::<Sprite>(dot).is_some());
        assert!(app.world().get::<Text2d>(dot).is_none());
        assert!(app.world().get_entity(words).is_err());

        let zoom = |app: &mut App| {
            let world = app.world_mut();
            let mut camera = world.query_filtered::<&Transform, With<ParallaxCamera>>();
            camera.single(world).unwrap().scale.x
        };
        assert_eq!(zoom(&mut app), 2.0);
        leave_mirror(app.world_mut());
        assert_eq!(zoom(&mut app), 1.0);
        assert!(app.world().get_entity(dot).is_err());
    }

    #[test]
    fn a_shape_with_too_few_numbers_is_no_panic() {
        let mut app = crate::app::headless();
        app.update();
        for shape in 0..20 {
            let numbers = vec![];
            let entity = app.world_mut().spawn_empty().id();
            Shapes::dress(app.world_mut(), entity, shape, &numbers);
        }
    }
}
