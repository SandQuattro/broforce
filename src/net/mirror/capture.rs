//! The host writes down what he shows, 60 times a second.

use std::collections::HashMap;

use bevy::asset::AssetId;
use bevy::ecs::system::SystemParam;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler};
use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::parts::{
    Birth, Figure, Holder, Kind, NO_PICTURE, Picture, Sampling, Sound, View, Words, turn_and_scale,
    write_base, write_clip, write_hero, write_name, write_place, write_rain,
};
use super::shapes::Figures;
use super::sounds::Ears;
use super::store::{Draft, Sender};
use super::{Private, is_mirrored};
use crate::coop::{PlayerSlot, slot_of};
use crate::glow::{CardLook, Glow};
use crate::grade::Grade;
use crate::heat_haze::HeatHaze;
use crate::layers::{OffStage, OverlayCamera, WorldCamera};
use crate::menu::GameScreen;
use crate::net::{NetMsg, NetSession};
use crate::parallax::ParallaxCamera;
use crate::player::{GunVisual, IndianaWhipVisual, Player, PlayerBubble};
use crate::rain::{Cover, Downpour};
use crate::terrain::TerrainGrid;
use crate::vfx::{DistortionUniform, picture_half};
use crate::weather::Weather;

const TICK: f32 = 1.0 / 60.0;
/// A datagram without the byte that names the message.
pub const LONGEST: usize = 1149;
/// Bytes of a tick, for the lines with the lowest limits.
const BUDGET: usize = 12_000;
/// Pixels around the picture that the clients know already.
const MARGIN: f32 = 48.0;

/// How soon an entry is sent: the names first.
const FIRST: u8 = 0;
const NEAR: u8 = 1;
const FAR: u8 = 2;

/// An entity may show a picture and something else.
type Thing = (Entity, Kind);

struct Known {
    id: u16,
    seen: u32,
}

/// Those that are not known yet.
struct Fresh {
    thing: Thing,
    rank: u8,
    draft: Draft,
}

/// What the host tells the clients of his picture.
#[derive(Resource, Default)]
pub struct Stagehand {
    pub sender: Sender,
    scene: u32,
    tick: u32,
    /// Seconds since the last tick.
    waited: f32,
    known: HashMap<Thing, Known>,
    fresh: Vec<Fresh>,
    draft: Draft,
    names: HashMap<(&'static str, Sampling), u16>,
    pictures: HashMap<AssetId<Image>, u16>,
    clips: HashMap<String, u16>,
    /// All sounds that play; those of the menu of the host have no birth.
    sounds: HashMap<Entity, Option<Birth>>,
    /// How many have been born.
    births: u32,
}

impl Stagehand {
    fn clear(&mut self) {
        self.sender.clear();
        self.known.clear();
        self.names.clear();
        self.pictures.clear();
        self.clips.clear();
    }

    /// The number of the name of a picture, `None` if it cannot be shown.
    fn picture(&mut self, images: &Assets<Image>, image: &Handle<Image>) -> Option<u16> {
        if *image == Handle::default() {
            return Some(NO_PICTURE);
        }
        if let Some(number) = self.pictures.get(&image.id()) {
            return Some(*number);
        }
        let picture = images.get(image)?;
        let Some(name) = picture.texture_descriptor.label else {
            warn_once!("a picture without a name is not shown to the clients");
            return None;
        };
        let sampling = sampling_of(&picture.sampler);
        let number = *self.names.entry((name, sampling)).or_insert_with(|| {
            let number = self.sender.add(FIRST, false);
            write_name(self.draft.clear(), name, sampling);
            self.sender.put(number, &self.draft);
            number
        });
        self.pictures.insert(image.id(), number);
        Some(number)
    }

    /// The number of the path of a clip.
    fn clip(&mut self, path: String) -> u16 {
        *self.clips.entry(path).or_insert_with_key(|path| {
            let number = self.sender.add(FIRST, false);
            write_clip(self.draft.clear(), path);
            self.sender.put(number, &self.draft);
            number
        })
    }

    /// Takes the draft for this thing.
    fn put(&mut self, thing: Thing, rank: u8, draft: Draft) {
        match self.known.get_mut(&thing) {
            Some(known) => {
                known.seen = self.tick;
                self.sender.put(known.id, &draft);
            }
            None => self.fresh.push(Fresh { thing, rank, draft }),
        }
    }

    /// Gives numbers to the new ones, and ends those that are gone. The ground is laid
    /// anew with every hole in it: who stands where another one was takes his number.
    fn settle(&mut self) {
        let mut gone: HashMap<u64, Vec<u16>> = HashMap::new();
        let (tick, sender) = (self.tick, &mut self.sender);
        self.known.retain(|(_, kind), known| {
            let stays = known.seen == tick;
            if !stays && *kind == Kind::Sound {
                sender.remove(known.id);
            } else if !stays {
                let spot = sender.spot(known.id).unwrap_or_default();
                gone.entry(spot).or_default().push(known.id);
            }
            stays
        });
        for Fresh { thing, rank, draft } in self.fresh.drain(..) {
            let old = gone.get_mut(&draft.spot()).and_then(Vec::pop);
            let is_sound = thing.1 == Kind::Sound;
            let id = old.unwrap_or_else(|| sender.add(rank, is_sound));
            sender.put(id, &draft);
            self.known.insert(thing, Known { id, seen: tick });
        }
        for id in gone.into_values().flatten() {
            sender.remove(id);
        }
    }
}

fn sampling_of(sampler: &ImageSampler) -> Sampling {
    let ImageSampler::Descriptor(sampler) = sampler else {
        return Sampling {
            is_linear: false,
            repeats: false,
        };
    };
    Sampling {
        is_linear: sampler.mag_filter == ImageFilterMode::Linear,
        repeats: sampler.address_mode_u == ImageAddressMode::Repeat,
    }
}

/// Who moves with what.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Family<'w, 's> {
    members: Query<'w, 's, (Option<&'static ChildOf>, Has<Private>, Has<Camera>)>,
    followers: Query<
        'w,
        's,
        (Option<&'static PlayerSlot>, Has<PlayerBubble>),
        Or<(
            With<Player>,
            With<GunVisual>,
            With<IndianaWhipVisual>,
            With<PlayerBubble>,
        )>,
    >,
}

impl Family<'_, '_> {
    /// `None` for what only the host himself sees.
    fn holder(&self, entity: Entity) -> Option<Holder> {
        let mut holder = Holder::World;
        let mut next = Some(entity);
        while let Some(member) = next {
            let Ok((parent, is_private, is_camera)) = self.members.get(member) else {
                break;
            };
            if is_private {
                return None;
            }
            if is_camera {
                holder = Holder::Camera;
            } else if let Ok((slot, is_above)) = self.followers.get(member) {
                let slot = slot_of(slot).0;
                holder = match is_above {
                    true => Holder::Above(slot),
                    false => Holder::Hero(slot),
                };
            }
            next = parent.map(ChildOf::parent);
        }
        Some(holder)
    }
}

/// The cameras and all that they see.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Sight<'w, 's> {
    images: Res<'w, Assets<Image>>,
    family: Family<'w, 's>,
    camera: Query<
        'w,
        's,
        (
            Entity,
            &'static Camera,
            &'static Transform,
            Option<&'static Grade>,
            Option<&'static Glow>,
            Option<&'static DistortionUniform>,
            Option<&'static HeatHaze>,
        ),
        With<ParallaxCamera>,
    >,
    world_camera: Query<'w, 's, Option<&'static Grade>, With<WorldCamera>>,
    overlay_camera:
        Query<'w, 's, (Option<&'static Glow>, Option<&'static CardLook>), With<OverlayCamera>>,
    heroes: Query<
        'w,
        's,
        (
            Entity,
            &'static Player,
            Option<&'static PlayerSlot>,
            &'static Transform,
        ),
    >,
    sprites: Query<
        'w,
        's,
        (
            Entity,
            &'static Sprite,
            &'static Anchor,
            &'static GlobalTransform,
            &'static InheritedVisibility,
        ),
        Without<OffStage>,
    >,
    texts: Query<
        'w,
        's,
        (
            Entity,
            &'static Text2d,
            &'static TextFont,
            &'static TextColor,
            &'static Anchor,
            &'static GlobalTransform,
            &'static InheritedVisibility,
        ),
        Without<OffStage>,
    >,
    figures: Figures<'w, 's>,
    weather: Res<'w, Weather>,
    grid: Res<'w, TerrainGrid>,
}

/// The picture of this tick.
struct Frame {
    camera: GlobalTransform,
    half: Vec2,
}

impl Frame {
    /// Where a thing is for its holder.
    fn place(&self, holder: Holder, place: &GlobalTransform) -> GlobalTransform {
        match holder {
            Holder::Camera => (self.camera.affine().inverse() * place.affine()).into(),
            _ => *place,
        }
    }

    /// Whether something that reaches so far is worth telling.
    fn sees(&self, holder: Holder, at: Vec2, reach: f32) -> bool {
        let away = (at - self.camera.translation().truncate()).abs();
        holder == Holder::Camera || away.cmple(self.half + MARGIN + reach).all()
    }
}

fn rank_of(holder: Holder) -> u8 {
    match holder {
        Holder::World => FAR,
        _ => NEAR,
    }
}

impl Stagehand {
    fn look(&mut self, sight: &Sight) -> Option<()> {
        let (entity, camera, place, grade, glow, waves, haze) = sight.camera.single().ok()?;
        let half = picture_half(camera, place);
        let frame = Frame {
            camera: (*place).into(),
            half,
        };
        let (overlay_glow, card) = sight.overlay_camera.single().unwrap_or_default();
        let view = View {
            at: place.translation.truncate().extend(place.scale.x),
            half_height: half.y / place.scale.x,
            grades: [grade, sight.world_camera.single().unwrap_or_default()]
                .map(Option::<&_>::copied),
            glows: [glow, overlay_glow].map(Option::<&_>::copied),
            card: card.copied(),
            waves: waves.map(|waves| waves.waves).unwrap_or_default(),
            haze: haze.copied(),
        };
        let mut draft = Draft::default();
        view.write(&mut draft);
        self.put((entity, Kind::Camera), FIRST, draft);

        for (entity, hero, slot, place) in &sight.heroes {
            let mut draft = Draft::default();
            let at = place.translation.truncate();
            write_hero(&mut draft, slot_of(slot).0, at, hero.facing < 0.0);
            self.put((entity, Kind::Hero), FIRST, draft);
        }
        for (entity, sprite, anchor, place, is_visible) in &sight.sprites {
            if !is_visible.get() || sprite.color.alpha() <= 0.002 {
                continue;
            }
            let Some(holder) = sight.family.holder(entity) else {
                continue;
            };
            let place = frame.place(holder, place);
            let Some(image) = self.picture(&sight.images, &sprite.image) else {
                continue;
            };
            let full = sight.images.get(&sprite.image).map(Image::size_f32);
            let matrix = Mat2::from_mat3a(place.affine().matrix3);
            let full = full.unwrap_or(Vec2::ONE);
            let picture = Picture::of(sprite, anchor, image, full, matrix);
            let at = place.translation();
            if !frame.sees(holder, at.truncate(), picture.reach()) {
                continue;
            }
            let mut draft = Draft::default();
            write_base(&mut draft, Kind::Sprite, holder, at.z);
            write_place(&mut draft, at.truncate());
            picture.write(&mut draft);
            self.put((entity, Kind::Sprite), rank_of(holder), draft);
        }
        for (entity, text, font, color, anchor, place, is_visible) in &sight.texts {
            if !is_visible.get() || text.is_empty() {
                continue;
            }
            let (Some(holder), FontSize::Px(font_size)) =
                (sight.family.holder(entity), font.font_size)
            else {
                continue;
            };
            let place = frame.place(holder, place);
            let (turn, scale) = turn_and_scale(Mat2::from_mat3a(place.affine().matrix3));
            let words = Words {
                text: text.0.clone(),
                font_size,
                anchor: anchor.as_vec(),
                scale,
                turn,
                color: color.0,
            };
            let at = place.translation();
            if !frame.sees(holder, at.truncate(), words.reach()) {
                continue;
            }
            let mut draft = Draft::default();
            write_base(&mut draft, Kind::Text, holder, at.z);
            write_place(&mut draft, at.truncate());
            words.write(&mut draft);
            self.put((entity, Kind::Text), rank_of(holder), draft);
        }
        for seen in sight.figures.seen() {
            let Some(holder) = sight.family.holder(seen.entity) else {
                continue;
            };
            let place = frame.place(holder, &seen.place);
            let (turn, scale) = turn_and_scale(Mat2::from_mat3a(place.affine().matrix3));
            if scale == Vec2::ZERO {
                continue;
            }
            let figure = Figure {
                shape: seen.shape,
                numbers: seen.numbers,
                turn,
                scale,
            };
            let at = place.translation();
            let mut draft = Draft::default();
            write_base(&mut draft, Kind::Shape, holder, at.z);
            write_place(&mut draft, at.truncate());
            figure.write(&mut draft);
            self.put((seen.entity, Kind::Shape), rank_of(holder), draft);
        }
        if let Some(downpour) = Downpour::of(&sight.weather) {
            let mut draft = Draft::default();
            let cover = Cover::around(&sight.grid, view.at.truncate());
            write_rain(&mut draft, downpour, &cover);
            self.put((entity, Kind::Rain), NEAR, draft);
        }
        Some(())
    }

    /// What begins while the host is in his menu belongs to it.
    fn listen(&mut self, ears: &Ears, now: f64, is_in_menu: bool) {
        let old = std::mem::take(&mut self.sounds);
        for heard in ears.heard() {
            let birth = old.get(&heard.entity).copied().unwrap_or_else(|| {
                self.births += 1;
                (!is_in_menu).then_some(Birth {
                    number: self.births,
                    at: now - heard.age,
                })
            });
            self.sounds.insert(heard.entity, birth);
            if let Some(birth) = birth {
                let clip = self.clip(heard.path);
                let mut draft = Draft::default();
                let sound = Sound {
                    birth,
                    clip,
                    ..heard.sound
                };
                sound.write(&mut draft);
                self.put((heard.entity, Kind::Sound), NEAR, draft);
            }
        }
    }
}

/// Runs on the host after all places are known, and sends what has changed.
pub fn capture_scene(
    time: Res<Time<Real>>,
    screen: Res<GameScreen>,
    mut net: ResMut<NetSession>,
    mut stagehand: ResMut<Stagehand>,
    (sight, ears): (Sight, Ears),
) {
    let peers = net.client_mask();
    if !net.is_host() || peers == 0 || !is_mirrored(*screen) {
        stagehand.clear();
        return;
    }
    // The frames of a fast screen come more often, those of an uneven one a bit early.
    stagehand.waited += time.delta_secs();
    if stagehand.waited < 0.75 * TICK {
        return;
    }
    stagehand.waited = (stagehand.waited - TICK).min(TICK);
    if stagehand.scene != net.active_scene_gen {
        stagehand.clear();
        stagehand.scene = net.active_scene_gen;
    }
    stagehand.tick = stagehand.tick.wrapping_add(1);
    stagehand.sender.begin(net.clock, peers);
    stagehand.look(&sight);
    stagehand.listen(&ears, net.clock, *screen == GameScreen::Paused);
    stagehand.settle();

    let (scene, again) = (stagehand.scene, net.ticks_to_answer());
    let packets = stagehand.sender.pack(scene, LONGEST, BUDGET, again);
    let Some(peer) = &mut net.peer else {
        return;
    };
    for packet in packets {
        peer.broadcast_unreliable(&NetMsg::Mirror(packet).encode(), false);
    }
}
