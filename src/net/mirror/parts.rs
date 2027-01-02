//! The bytes of the entries.

use bevy::prelude::*;
use bevy::sprite::{Anchor, BorderRect, SliceScaleMode, SpriteImageMode, TextureSlicer};
use platformer_core::net::{WireReader, WireWriter};

use platformer_core::distortion::MAX_DISTORTION_WAVES;

use super::store::{BASE, Draft, FRAME, PLACE, Replica};
use crate::glow::{CardLook, Glow};
use crate::grade::Grade;
use crate::heat_haze::HeatHaze;
use crate::rain::{Cover, Downpour};

/// The groups of what is drawn, after those that every entry has.
pub const LOOK: usize = 3;
pub const TINT: usize = 4;
pub const TURN: usize = 5;
pub const SIZE: usize = 6;

/// The picture of the engine itself: a white dot.
pub const NO_PICTURE: u16 = u16::MAX;

/// The first byte of an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Kind {
    /// Of a picture; the sprites mean it by the number of its entry.
    Name,
    /// The same for the sounds.
    Clip,
    Camera,
    Hero,
    Sprite,
    Text,
    Shape,
    Rain,
    Sound,
}

impl Kind {
    pub fn of(entry: &Replica) -> Option<Self> {
        const ALL: [Kind; 9] = [
            Kind::Name,
            Kind::Clip,
            Kind::Camera,
            Kind::Hero,
            Kind::Sprite,
            Kind::Text,
            Kind::Shape,
            Kind::Rain,
            Kind::Sound,
        ];
        let first = entry.is_whole().then(|| entry.group(BASE).first())??;
        ALL.into_iter().find(|kind| *kind as u8 == *first)
    }
}

/// What a thing moves with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    World,
    Camera,
    Hero(u8),
    /// It moves with the hero of this slot, but does not turn with him.
    Above(u8),
}

impl Holder {
    /// The first code of each that names a slot.
    const HERO: u8 = 2;
    const ABOVE: u8 = 16;

    fn code(self) -> u8 {
        match self {
            Self::World => 0,
            Self::Camera => 1,
            Self::Hero(slot) => Self::HERO + slot,
            Self::Above(slot) => Self::ABOVE + slot,
        }
    }

    fn of(code: u8) -> Self {
        match code {
            0 => Self::World,
            1 => Self::Camera,
            hero @ Self::HERO..Self::ABOVE => Self::Hero(hero - Self::HERO),
            hero => Self::Above(hero - Self::ABOVE),
        }
    }
}

/// A name and how the picture is sampled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sampling {
    pub is_linear: bool,
    pub repeats: bool,
}

pub fn write_name(draft: &mut Draft, name: &str, sampling: Sampling) {
    draft.group(BASE, |out| {
        out.write_u8(Kind::Name as u8);
        out.write_u8(u8::from(sampling.is_linear) | u8::from(sampling.repeats) << 1);
        out.write_raw(name.as_bytes());
    });
}

pub fn read_name(entry: &Replica) -> Option<(&str, Sampling)> {
    let [_, sampling, name @ ..] = entry.group(BASE) else {
        return None;
    };
    let sampling = Sampling {
        is_linear: sampling & 1 != 0,
        repeats: sampling & 2 != 0,
    };
    Some((std::str::from_utf8(name).ok()?, sampling))
}

/// The path of a clip among the assets, without its ending: it depends on the machine.
pub fn write_clip(draft: &mut Draft, path: &str) {
    draft.group(BASE, |out| {
        out.write_u8(Kind::Clip as u8);
        out.write_raw(path.as_bytes());
    });
}

pub fn read_clip(entry: &Replica) -> Option<&str> {
    std::str::from_utf8(entry.group(BASE).get(1..)?).ok()
}

/// The base of what is drawn.
pub fn write_base(draft: &mut Draft, kind: Kind, holder: Holder, z: f32) {
    draft.group(BASE, |out| {
        out.write_u8(kind as u8);
        out.write_u8(holder.code());
        out.write_f32(z);
    });
}

pub fn read_base(entry: &Replica) -> Option<(Holder, f32)> {
    let mut from = WireReader::new(entry.group(BASE).get(1..)?);
    Some((Holder::of(from.read_u8()?), from.read_f32()?))
}

/// Parts of a pixel in a place.
const FINE: f32 = 64.0;

pub fn write_place(draft: &mut Draft, at: Vec2) {
    draft.group(PLACE, |out| {
        for value in at.to_array() {
            let value = (value * FINE).round() as i32;
            out.write_raw(&value.clamp(-(1 << 23), (1 << 23) - 1).to_be_bytes()[1..]);
        }
    });
}

pub fn read_place(bytes: &[u8]) -> Option<Vec2> {
    let [a, b, c, d, e, f] = *bytes else {
        return None;
    };
    let value = |bytes: [u8; 3]| {
        let [a, b, c] = bytes;
        // The sign comes down from above.
        (i32::from_be_bytes([a, b, c, 0]) >> 8) as f32 / FINE
    };
    Some(Vec2::new(value([a, b, c]), value([d, e, f])))
}

/// Nothing for white, a byte for every channel of an ordinary colour.
pub fn write_tint(draft: &mut Draft, color: Color) {
    let channels = color.to_srgba().to_f32_array();
    draft.group(TINT, |out| {
        if channels == [1.0; 4] {
            return;
        }
        if channels.iter().all(|value| (0.0..=1.0).contains(value)) {
            for value in channels {
                out.write_u8((value * 255.0).round() as u8);
            }
        } else {
            for value in channels {
                out.write_f32(value);
            }
        }
    });
}

pub fn read_tint(entry: &Replica) -> Option<Color> {
    let bytes = entry.group(TINT);
    if bytes.is_empty() {
        return Some(Color::WHITE);
    }
    let mut from = WireReader::new(bytes);
    let mut channels = [0.0; 4];
    for channel in &mut channels {
        *channel = match bytes.len() {
            4 => f32::from(from.read_u8()?) / 255.0,
            _ => from.read_f32()?,
        };
    }
    Some(Srgba::from_f32_array(channels).into())
}

/// The turn of a thing, and the lengths of its axes. The second one is negative if it
/// is mirrored.
pub fn turn_and_scale(matrix: Mat2) -> (f32, Vec2) {
    let along = matrix.x_axis.length();
    let across = matrix.determinant() / along.max(1e-9);
    (matrix.x_axis.to_angle(), Vec2::new(along, across))
}

/// How far a thing leans to the side for its height: a shear, as grass has in the wind.
fn lean_of(matrix: Mat2) -> f32 {
    let (turn, scale) = turn_and_scale(matrix);
    let lean = Vec2::from_angle(turn).dot(matrix.y_axis) / scale.y;
    if lean.is_finite() { lean } else { 0.0 }
}

const HALF_TURN: f32 = 32767.0 / std::f32::consts::PI;
const WHOLE_LEAN: f32 = 4096.0;

pub fn write_turn(draft: &mut Draft, turn: f32, lean: f32) {
    let turn = (turn * HALF_TURN).round() as i16;
    let lean = (lean * WHOLE_LEAN).round() as i16;
    draft.group(TURN, |out| {
        if turn != 0 || lean != 0 {
            out.write_i16(turn);
        }
        if lean != 0 {
            out.write_i16(lean);
        }
    });
}

pub fn read_turn(entry: &Replica) -> f32 {
    let turn = WireReader::new(entry.group(TURN)).read_i16();
    f32::from(turn.unwrap_or(0)) / HALF_TURN
}

fn read_lean(entry: &Replica) -> f32 {
    let mut from = WireReader::new(entry.group(TURN));
    let lean = from.read_i16().and_then(|_| from.read_i16());
    f32::from(lean.unwrap_or(0)) / WHOLE_LEAN
}

/// A short form for sizes in sixteenths of a pixel.
fn write_size(draft: &mut Draft, size: Vec2) {
    let short = size.to_array().map(|value| (value * 16.0).round());
    let is_exact = |(value, short): (f32, f32)| {
        (value * 16.0 - short).abs() < 1e-3 && (0.0..=65535.0).contains(&short)
    };
    let fits = size.to_array().into_iter().zip(short).all(is_exact);
    draft.group(SIZE, |out| {
        if fits {
            for value in short {
                out.write_u16(value as u16);
            }
        } else {
            for value in size.to_array() {
                out.write_f32(value);
            }
        }
    });
}

fn read_size(entry: &Replica) -> Option<Vec2> {
    let bytes = entry.group(SIZE);
    let mut from = WireReader::new(bytes);
    let mut next = || match bytes.len() {
        4 => Some(f32::from(from.read_u16()?) / 16.0),
        _ => from.read_f32(),
    };
    Some(Vec2::new(next()?, next()?))
}

fn write_vec(out: &mut WireWriter, value: Vec2) {
    out.write_f32(value.x);
    out.write_f32(value.y);
}

fn read_vec(from: &mut WireReader) -> Option<Vec2> {
    Some(Vec2::new(from.read_f32()?, from.read_f32()?))
}

fn write_numbers(out: &mut WireWriter, numbers: &[f32]) {
    for number in numbers {
        out.write_f32(*number);
    }
}

fn read_numbers(bytes: &[u8]) -> Vec<f32> {
    let mut from = WireReader::new(bytes);
    std::iter::from_fn(|| from.read_f32()).collect()
}

/// The place of a hero and his side.
pub fn write_hero(draft: &mut Draft, slot: u8, at: Vec2, faces_left: bool) {
    write_base(draft, Kind::Hero, Holder::Hero(slot), 0.0);
    write_place(draft, at);
    draft.group(FRAME, |out| out.write_u8(u8::from(faces_left)));
}

/// The camera of the host and the effects on his picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    /// The place and the zoom.
    pub at: Vec3,
    /// Half of the height of the picture at a zoom of 1.
    pub half_height: f32,
    /// Of the cameras in front and of the world.
    pub grades: [Option<Grade>; 2],
    /// Of the cameras in front and of the interface.
    pub glows: [Option<Glow>; 2],
    pub card: Option<CardLook>,
    /// The waves that bend the picture, and the hot air, for a picture of this height.
    pub waves: [Vec4; MAX_DISTORTION_WAVES],
    pub haze: Option<HeatHaze>,
}

impl View {
    /// The groups of the waves and of the hot air.
    const WAVES: usize = TINT;
    const HAZE: usize = TURN;

    pub fn write(&self, draft: &mut Draft) {
        draft.group(BASE, |out| out.write_u8(Kind::Camera as u8));
        draft.group(PLACE, |out| {
            for value in self.at.to_array() {
                out.write_f32(value);
            }
        });
        draft.group(FRAME, |out| out.write_f32(self.half_height));
        draft.group(LOOK, |out| {
            for grade in self.grades {
                out.write_u8(u8::from(grade.is_some()));
                if let Some(grade) = grade {
                    for value in grade.light.to_array() {
                        out.write_f32(value);
                    }
                    out.write_f32(grade.blend);
                    for number in [grade.from, grade.to, grade.own] {
                        out.write_u8(number as u8);
                    }
                }
            }
            for glow in self.glows {
                let glow = glow.map_or([-1.0, 0.0], |glow| [glow.intensity, glow.threshold]);
                for value in glow {
                    out.write_f32(value);
                }
            }
            out.write_u8(self.card.map_or(0, |look| look.0 as u8));
        });
        draft.group(Self::WAVES, |out| {
            for wave in self.waves.iter().filter(|wave| **wave != Vec4::ZERO) {
                write_numbers(out, &wave.to_array());
            }
        });
        draft.group(Self::HAZE, |out| {
            let Some(haze) = &self.haze else { return };
            out.write_f32(haze.scroll.y);
            let all = haze.areas.iter().zip(&haze.looks);
            for (area, look) in all.filter(|(area, _)| area.z > 0.0) {
                write_numbers(out, &area.to_array());
                write_numbers(out, &[look.x, look.y]);
            }
        });
    }

    pub fn read(entry: &Replica) -> Option<Self> {
        let at = Self::read_place(entry.group(PLACE))?;
        let half_height = WireReader::new(entry.group(FRAME)).read_f32()?;
        let mut from = WireReader::new(entry.group(LOOK));
        let mut grades = [None; 2];
        for grade in &mut grades {
            if from.read_u8()? == 1 {
                *grade = Some(Grade {
                    light: Vec3::new(from.read_f32()?, from.read_f32()?, from.read_f32()?),
                    blend: from.read_f32()?,
                    from: from.read_u8()?.into(),
                    to: from.read_u8()?.into(),
                    own: from.read_u8()?.into(),
                });
            }
        }
        let mut glows = [None; 2];
        for glow in &mut glows {
            let (intensity, threshold) = (from.read_f32()?, from.read_f32()?);
            *glow = (intensity >= 0.0).then_some(Glow {
                intensity,
                threshold,
            });
        }
        let card = from.read_u8()?;
        let mut waves = [Vec4::ZERO; MAX_DISTORTION_WAVES];
        let sent = read_numbers(entry.group(Self::WAVES));
        for (wave, sent) in waves.iter_mut().zip(sent.as_chunks().0) {
            *wave = Vec4::from_array(*sent);
        }
        let hazes = read_numbers(entry.group(Self::HAZE));
        let haze = hazes.split_first().map(|(scroll, hazes)| {
            let mut haze = HeatHaze {
                scroll: Vec4::new(0.0, *scroll, 0.0, 0.0),
                ..default()
            };
            let slots = haze.areas.iter_mut().zip(&mut haze.looks);
            for ((area, look), sent) in slots.zip(hazes.as_chunks().0) {
                let [x, y, half_x, half_y, strength, even_to] = *sent;
                *area = Vec4::new(x, y, half_x, half_y);
                *look = Vec4::new(strength, even_to, 0.0, 0.0);
            }
            haze
        });
        Some(Self {
            at,
            half_height,
            grades,
            glows,
            card: (card > 0).then(|| CardLook(card.into())),
            waves,
            haze,
        })
    }

    pub fn read_place(bytes: &[u8]) -> Option<Vec3> {
        let mut from = WireReader::new(bytes);
        Some(Vec3::new(
            from.read_f32()?,
            from.read_f32()?,
            from.read_f32()?,
        ))
    }
}

/// A sprite without its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// The entry with the name of the image.
    pub image: u16,
    pub rect: Option<Rect>,
    pub flip: BVec2,
    pub anchor: Vec2,
    pub mode: SpriteImageMode,
    pub size: Vec2,
    /// One, except for a mode that cuts the image to pieces of its own size.
    pub scale: Vec2,
    pub turn: f32,
    pub lean: f32,
    pub color: Color,
}

impl Picture {
    /// `matrix` turns and stretches the sprite, `full` is the size of the image.
    pub fn of(sprite: &Sprite, anchor: &Anchor, image: u16, full: Vec2, matrix: Mat2) -> Self {
        let own = sprite.rect.map_or(full, |rect| rect.size());
        let own = sprite.custom_size.unwrap_or(own);
        let (turn, scale) = turn_and_scale(matrix);
        let drawn = own * scale;
        let back = drawn.cmplt(Vec2::ZERO);
        let is_cut = sprite.image_mode.uses_slices();
        Self {
            image,
            rect: sprite.rect,
            flip: BVec2::new(sprite.flip_x ^ back.x, sprite.flip_y ^ back.y),
            anchor: Vec2::select(back, -anchor.as_vec(), anchor.as_vec()),
            mode: sprite.image_mode.clone(),
            size: if is_cut { own.abs() } else { drawn.abs() },
            scale: if is_cut { scale.abs() } else { Vec2::ONE },
            turn,
            lean: lean_of(matrix),
            color: sprite.color,
        }
    }

    /// How far from its place it reaches.
    pub fn reach(&self) -> f32 {
        let side = self.anchor.abs().max_element() + 0.5;
        (self.size * self.scale).length() * side
    }

    pub fn write(&self, draft: &mut Draft) {
        draft.group(FRAME, |out| {
            out.write_u16(self.image);
            let corners = self
                .rect
                .map(|rect| [rect.min, rect.max].map(|corner| corner.to_array()));
            let corners = corners.as_ref().map(|corners| corners.as_flattened());
            let is_short = |value: &f32| value.fract() == 0.0 && (0.0..=65535.0).contains(value);
            let is_short = corners.is_some_and(|c| c.iter().all(is_short));
            let flags = [self.flip.x, self.flip.y, corners.is_some(), is_short];
            out.write_u8(
                flags
                    .iter()
                    .rev()
                    .fold(0, |f, flag| f << 1 | u8::from(*flag)),
            );
            for &value in corners.unwrap_or_default() {
                if is_short {
                    out.write_u16(value as u16);
                } else {
                    out.write_f32(value);
                }
            }
        });
        draft.group(LOOK, |out| self.write_look(out));
        write_tint(draft, self.color);
        write_turn(draft, self.turn, self.lean);
        write_size(draft, self.size);
    }

    fn write_look(&self, out: &mut WireWriter) {
        let is_cut = self.mode.uses_slices();
        if self.anchor == Vec2::ZERO && !is_cut {
            return;
        }
        write_vec(out, self.anchor);
        if is_cut {
            write_vec(out, self.scale);
        }
        match &self.mode {
            SpriteImageMode::Tiled {
                tile_x,
                tile_y,
                stretch_value,
            } => {
                out.write_u8(u8::from(*tile_x) | u8::from(*tile_y) << 1);
                out.write_f32(*stretch_value);
            }
            SpriteImageMode::Sliced(cut) => {
                write_vec(out, cut.border.min_inset);
                write_vec(out, cut.border.max_inset);
                out.write_f32(cut.max_corner_scale);
                for mode in [cut.center_scale_mode, cut.sides_scale_mode] {
                    out.write_f32(match mode {
                        SliceScaleMode::Stretch => 0.0,
                        SliceScaleMode::Tile { stretch_value } => stretch_value,
                    });
                }
            }
            _ => {}
        }
    }

    pub fn read(entry: &Replica) -> Option<Self> {
        let mut from = WireReader::new(entry.group(FRAME));
        let (image, flags) = (from.read_u16()?, from.read_u8()?);
        let flag = |bit: u8| flags >> bit & 1 != 0;
        let mut corner = || {
            let mut next = || match flag(3) {
                true => from.read_u16().map(f32::from),
                false => from.read_f32(),
            };
            Some(Vec2::new(next()?, next()?))
        };
        let rect = match flag(2) {
            true => Some(Rect {
                min: corner()?,
                max: corner()?,
            }),
            false => None,
        };
        let look = entry.group(LOOK);
        let mut from = WireReader::new(look);
        let (mut anchor, mut scale) = (Vec2::ZERO, Vec2::ONE);
        let mut mode = SpriteImageMode::Auto;
        if !look.is_empty() {
            anchor = read_vec(&mut from)?;
        }
        if from.remaining() > 0 {
            scale = read_vec(&mut from)?;
            mode = match from.remaining() {
                5 => {
                    let tiles = from.read_u8()?;
                    SpriteImageMode::Tiled {
                        tile_x: tiles & 1 != 0,
                        tile_y: tiles & 2 != 0,
                        stretch_value: from.read_f32()?,
                    }
                }
                _ => {
                    let border = BorderRect {
                        min_inset: read_vec(&mut from)?,
                        max_inset: read_vec(&mut from)?,
                    };
                    let max_corner_scale = from.read_f32()?;
                    let mut side = || {
                        Some(match from.read_f32()? {
                            0.0 => SliceScaleMode::Stretch,
                            stretch_value => SliceScaleMode::Tile { stretch_value },
                        })
                    };
                    SpriteImageMode::Sliced(TextureSlicer {
                        border,
                        center_scale_mode: side()?,
                        sides_scale_mode: side()?,
                        max_corner_scale,
                    })
                }
            };
        }
        Some(Self {
            image,
            rect,
            flip: BVec2::new(flag(0), flag(1)),
            anchor,
            mode,
            size: read_size(entry)?,
            scale,
            turn: read_turn(entry),
            lean: read_lean(entry),
            color: read_tint(entry)?,
        })
    }

    /// Turns it to the other side.
    pub fn mirrored(mut self) -> Self {
        self.flip.x = !self.flip.x;
        self.anchor.x = -self.anchor.x;
        self.turn = -self.turn;
        self.lean = -self.lean;
        self
    }
}

/// A text without its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub text: String,
    pub font_size: f32,
    pub anchor: Vec2,
    pub scale: Vec2,
    pub turn: f32,
    pub color: Color,
}

impl Words {
    /// More than far enough from its place.
    pub fn reach(&self) -> f32 {
        self.text.len() as f32 * self.font_size * self.scale.abs().max_element()
    }

    pub fn write(&self, draft: &mut Draft) {
        draft.group(FRAME, |out| {
            out.write_f32(self.font_size);
            out.write_raw(self.text.as_bytes());
        });
        draft.group(LOOK, |out| write_vec(out, self.anchor));
        write_tint(draft, self.color);
        write_turn(draft, self.turn, 0.0);
        draft.group(SIZE, |out| write_vec(out, self.scale));
    }

    pub fn read(entry: &Replica) -> Option<Self> {
        let (size, text) = entry.group(FRAME).split_at_checked(4)?;
        Some(Self {
            text: String::from_utf8(text.to_vec()).ok()?,
            font_size: WireReader::new(size).read_f32()?,
            anchor: read_vec(&mut WireReader::new(entry.group(LOOK)))?,
            scale: read_vec(&mut WireReader::new(entry.group(SIZE)))?,
            turn: read_turn(entry),
            color: read_tint(entry)?,
        })
    }
}

/// A mesh with a shader, without its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    /// Which of the [`Shapes`](super::shapes::Shapes) it is.
    pub shape: u8,
    /// What changes in its look.
    pub numbers: Vec<f32>,
    pub turn: f32,
    pub scale: Vec2,
}

impl Figure {
    pub fn write(&self, draft: &mut Draft) {
        draft.group(FRAME, |out| out.write_u8(self.shape));
        draft.group(LOOK, |out| write_numbers(out, &self.numbers));
        write_turn(draft, self.turn, 0.0);
        draft.group(SIZE, |out| write_vec(out, self.scale));
    }

    pub fn read(entry: &Replica) -> Option<Self> {
        Some(Self {
            shape: *entry.group(FRAME).first()?,
            numbers: read_numbers(entry.group(LOOK)),
            turn: read_turn(entry),
            scale: read_vec(&mut WireReader::new(entry.group(SIZE)))?,
        })
    }
}

/// When a sound began, and its number. They stay the same in the next scene.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Birth {
    pub number: u32,
    pub at: f64,
}

/// A sound that plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    pub birth: Birth,
    /// The entry with the path of its clip.
    pub clip: u16,
    pub is_loop: bool,
    /// For a player who hears everything at its full volume.
    pub volume: f32,
    pub speed: f32,
    pub is_paused: bool,
}

impl Sound {
    /// The parts of a volume and of a speed of 1.
    const FINE: f32 = 4096.0;

    pub fn write(&self, draft: &mut Draft) {
        draft.group(BASE, |out| {
            out.write_u8(Kind::Sound as u8);
            out.write_u32(self.birth.number);
            out.write_f64(self.birth.at);
            out.write_u16(self.clip);
            out.write_u8(u8::from(self.is_loop));
        });
        draft.group(FRAME, |out| {
            for value in [self.volume, self.speed] {
                // The cast keeps what is too large within its limits.
                out.write_u16((value * Self::FINE).round() as u16);
            }
            out.write_u8(u8::from(self.is_paused));
        });
    }

    pub fn read(entry: &Replica) -> Option<Self> {
        let mut base = WireReader::new(entry.group(BASE).get(1..)?);
        let mut from = WireReader::new(entry.group(FRAME));
        Some(Self {
            birth: Birth {
                number: base.read_u32()?,
                at: base.read_f64()?,
            },
            clip: base.read_u16()?,
            is_loop: base.read_u8()? == 1,
            volume: f32::from(from.read_u16()?) / Self::FINE,
            speed: f32::from(from.read_u16()?) / Self::FINE,
            is_paused: from.read_u8()? == 1,
        })
    }
}

/// The rain: the drops themselves are everybody's own.
pub fn write_rain(draft: &mut Draft, downpour: Downpour, cover: &Cover) {
    draft.group(BASE, |out| out.write_u8(Kind::Rain as u8));
    draft.group(FRAME, |out| {
        out.write_u8(downpour.veils);
        out.write_f32(downpour.amount);
    });
    draft.group(LOOK, |out| {
        for cell in cover.corner.to_array() {
            out.write_i16(cell as i16);
        }
        out.write_raw(&cover.cells);
    });
}

pub fn read_rain(entry: &Replica) -> Option<(Downpour, Cover)> {
    let mut from = WireReader::new(entry.group(FRAME));
    let downpour = Downpour {
        veils: from.read_u8()?,
        amount: from.read_f32()?,
    };
    let (corner, cells) = entry.group(LOOK).split_at_checked(4)?;
    let mut from = WireReader::new(corner);
    let corner = IVec2::new(from.read_i16()?.into(), from.read_i16()?.into());
    let cells = cells.try_into().ok()?;
    Some((downpour, Cover { corner, cells }))
}
