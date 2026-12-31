//! Sounds of feet on every kind of floor (`SoundHolderFootstep`), and the voice of a bro
//! who jumps, climbs, rolls and pushes (`BroBase.PlayJumpSound` and the like).

use bevy::audio::{AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings, Volume};
use bevy::prelude::*;

use crate::alien_earth::ALIEN_EARTH;
use crate::alien_flesh::ALIEN_FLESH;
use crate::assets::bro_audio::*;
use crate::audio::{ClipSfx, SoundBank};
use crate::decor::Ledge;
use crate::doodads::MookKind;
use crate::eggs::{ACID_EGG, EGG};
use crate::hanging::cell_of;
use crate::level::BiomeTheme;
use crate::mouth_pipes::MOUTH_PIPE;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Action, ActiveBroDef, Player, PlayerLife, TERRAIN_HALF};
use crate::roofs::{BOARDS, HUT};
use crate::save::GameSettings;
use crate::skulls::SKULLS;
use crate::terrain::{
    HEAVY, OneWayPlatform, OneWayPlatforms, PIPE, SANDBAG, SMALL_CAGE, TYRE, TerrainGrid,
};
use crate::triggers::view_half;
use crate::vfx::next_unit;

const STEEL: u8 = 13;

/// `currentFootStepGroundType`: the tag of the collider under the feet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Floor {
    Dirt,
    Stone,
    Metal,
    Wood,
    Grass,
    Slime,
}

impl Floor {
    /// The tag of the prefab of the block in this cell, which is solid.
    pub fn of(grid: &TerrainGrid, (col, row): (i32, i32)) -> Self {
        if grid.caged.contains(&(col, row)) {
            let is_alien = grid.has_alien_cage((col, row));
            return if is_alien { Self::Slime } else { Self::Metal };
        }
        if grid.tank_under(col, row).is_some() {
            return Self::Metal;
        }
        match grid.raw(col, row) {
            1 | 57 if grid.block_ground_type(col, row) == 0 => Self::Grass,
            1 | 7 | 21 | SKULLS | 43 | 45..=48 | 52 | 78 => Self::Dirt,
            4 if grid.theme == BiomeTheme::City => Self::Metal,
            5 if grid.theme == BiomeTheme::Forest => Self::Metal,
            9 | STEEL | 16 | 17 | PIPE | 61 => Self::Metal,
            18 | HEAVY if is_metal_crate(grid, (col, row)) => Self::Metal,
            4 | 5 | 18 | 20 | HUT..=BOARDS | SANDBAG | SMALL_CAGE | TYRE => Self::Wood,
            ALIEN_EARTH | MOUTH_PIPE | EGG | ALIEN_FLESH | 37 | 40 | ACID_EGG => Self::Slime,
            _ if grid.is_ladder(col, row) => Self::Wood,
            _ => Self::Stone,
        }
    }

    /// The clips of a step, a jump, and a landing.
    fn clips(self) -> [&'static [u16]; 3] {
        match self {
            Self::Dirt => [FEET_STEP_DIRT, FEET_JUMP_DIRT, FEET_LAND_DIRT],
            Self::Stone => [FEET_STEP_CONCRETE, FEET_JUMP_CONCRETE, FEET_LAND_CONCRETE],
            Self::Metal => [FEET_STEP_METAL, FEET_JUMP_METAL, FEET_LAND_METAL],
            Self::Wood => [FEET_STEP_BRIDGE, FEET_JUMP_BRIDGE, FEET_LAND_BRIDGE],
            Self::Grass => [FEET_STEP_GRASS, FEET_JUMP_GRASS, FEET_LAND_GRASS],
            Self::Slime => [FEET_STEP_GUNK, FEET_JUMP_GUNK, FEET_LAND_GUNK],
        }
    }
}

/// `Doodad Small Crate 2` and the freight containers.
fn is_metal_crate(grid: &TerrainGrid, (col, row): (i32, i32)) -> bool {
    let wide = grid.crate_at(col as usize, row as usize);
    wide.is_some_and(|i| matches!(grid.crates[i].look, 2 | 5 | 6))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walker {
    Hero,
    Unit(MookKind),
}

/// What somebody does with his feet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Step,
    /// A step on a ladder.
    Rung,
    /// His head meets a ceiling.
    Bump,
    Jump,
    WallJump,
    /// He drives his knife into a wall.
    Stab,
    /// He pulls himself up on it.
    Climb,
    LeaveLadder,
    Land,
    Flip,
    Roll,
    Push,
}

/// A move that one may hear.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Tread {
    pub who: Walker,
    pub what: Move,
    pub feet: Vec2,
}

pub fn emit_tread(out: &mut Option<ResMut<Messages<Tread>>>, who: Walker, what: Move, feet: Vec2) {
    if let Some(treads) = out.as_deref_mut() {
        treads.write(Tread { who, what, feet });
    }
}

/// `GetGroundHeightGround`: the highest thing that he can stand on, not far below him.
fn floor_below(
    grid: &TerrainGrid,
    platforms: &[OneWayPlatform],
    ledges: &Query<&Ledge>,
    feet: Vec2,
) -> Option<Floor> {
    /// The rays start above the feet, and end so far below them.
    const ABOVE: f32 = 6.0;
    const REACH: f32 = 62.0;
    let is_below = |top: f32| top <= feet.y + ABOVE && top >= feet.y - REACH;
    let block = |aside: f32| {
        let col = cell_of(feet.x + aside);
        let rows = cell_of(feet.y - REACH)..=cell_of(feet.y);
        let is_top = |row: &i32| {
            let is_ladder = grid.is_ladder(col, *row) && !grid.is_ladder(col, *row + 1);
            is_ladder || grid.is_solid(col, *row)
        };
        let tops = rows.rev().filter(is_top);
        let mut tops = tops.map(|row| ((row as f32 + 0.5) * TILE, Floor::of(grid, (col, row))));
        tops.find(|&(top, _)| is_below(top))
    };
    let blocks = [0.0, -4.0, 4.0].into_iter().filter_map(block);
    let platforms = platforms.iter().filter(|platform| {
        is_below(platform.top)
            && feet.x + TERRAIN_HALF.x > platform.min_x
            && feet.x - TERRAIN_HALF.x < platform.max_x
    });
    // Only the floors of the towers are of wood.
    let platforms = platforms.map(|platform| {
        let is_tower = ledges.iter().any(|ledge| ledge.0 == *platform);
        let floor = if is_tower { Floor::Wood } else { Floor::Metal };
        (platform.top, floor)
    });
    let highest = |a: (f32, Floor), b: (f32, Floor)| if b.0 > a.0 { b } else { a };
    blocks
        .chain(platforms)
        .reduce(highest)
        .map(|(_, floor)| floor)
}

/// The first solid one of these places.
fn floor_at(grid: &TerrainGrid, places: impl IntoIterator<Item = Vec2>) -> Option<Floor> {
    let cells = places.into_iter().map(|at| (cell_of(at.x), cell_of(at.y)));
    let mut cells = cells.filter(|&(col, row)| grid.is_solid(col, row));
    cells.next().map(|cell| Floor::of(grid, cell))
}

/// The block that a jump off a wall goes from: at the head, or below it.
fn wall_beside(grid: &TerrainGrid, feet: Vec2) -> Option<Floor> {
    let height = TERRAIN_HALF.y * 2.0;
    let places = [height - 1.0, height * 0.5, 1.0].into_iter();
    let places = places.flat_map(|y| [-10.0, 10.0].map(|x| feet + Vec2::new(x, y)));
    floor_at(grid, places)
}

fn ceiling_above(grid: &TerrainGrid, feet: Vec2) -> Option<Floor> {
    let head = TERRAIN_HALF.y * 2.0 + 2.0;
    floor_at(grid, [0.0, -4.0, 4.0].map(|x| feet + Vec2::new(x, head)))
}

impl Walker {
    /// On the side of the hero (`playerNum >= 0`).
    pub fn is_friend(self) -> bool {
        matches!(self, Self::Hero | Self::Unit(MookKind::Villager(_)))
    }

    /// What the `SoundHolderFootstep` of his prefab has a sound for.
    fn is_heard(self, what: Move) -> bool {
        use MookKind::*;
        match self {
            Self::Hero | Self::Unit(Villager(_) | BigGuy) => true,
            Self::Unit(
                Skinless | HellBigGuy | HellBoomer | SoulCatcher | HellDog | LostSoul
                | AlienFaceHugger | AlienXenomorph | AlienMelter | AlienMosquito | Pig,
            ) => false,
            Self::Unit(_) => what == Move::Land,
        }
    }
}

/// When a bro last raised his voice, and how often he has stabbed a wall.
#[derive(Default)]
pub struct Voice {
    jump: Option<f32>,
    climb: Option<f32>,
    roll: Option<f32>,
    push: Option<f32>,
    stabs: usize,
}

/// Whether less than `gap` seconds have passed since the last time.
fn is_soon(last: &mut Option<f32>, now: f32, gap: f32) -> bool {
    last.replace(now).is_some_and(|at| now - at < gap)
}

/// Turns the moves into clips.
#[allow(clippy::too_many_arguments)]
pub fn sound_treads(
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    platforms: Option<Res<OneWayPlatforms>>,
    ledges: Query<&Ledge>,
    bro: Option<Res<ActiveBroDef>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut treads: MessageReader<Tread>,
    mut clips: MessageWriter<ClipSfx>,
    mut voice: Local<Voice>,
    mut rng: Local<u32>,
) {
    let Some(grid) = grid else {
        treads.clear();
        return;
    };
    let platforms = platforms.as_deref().map_or(&[][..], |all| &all.0);
    let bro = bro.and_then(|bro| BRO_AUDIO.get(bro.0.id));
    let bro = bro.unwrap_or(&BRO_AUDIO[0]);
    let now = time.elapsed_secs();
    for &Tread { who, what, feet } in treads.read() {
        let is_seen = cameras.iter().all(|camera| {
            let away = (feet - camera.translation.truncate()).abs();
            away.cmple(view_half(camera)).all()
        });
        if !who.is_heard(what) || (who != Walker::Hero && !is_seen) {
            continue;
        }
        if who == Walker::Hero {
            let chance = next_unit(&mut rng);
            let (words, volume) = match what {
                Move::Jump => {
                    let is_again = is_soon(&mut voice.jump, now, 2.5);
                    let share = if is_again { 0.66 } else { 1.0 };
                    (bro.jump, 0.2 * share * bro.voice)
                }
                Move::WallJump | Move::Climb => {
                    let is_again = is_soon(&mut voice.climb, now, 1.5);
                    let share = if is_again { 0.66 } else { 1.0 };
                    (bro.climb, (0.23 + chance * 0.05) * share * bro.voice)
                }
                Move::Roll if !is_soon(&mut voice.roll, now, 2.0) => {
                    (bro.fall, (0.1 + chance * 0.02) * bro.voice)
                }
                Move::Push => {
                    let is_again = is_soon(&mut voice.push, now, 1.7);
                    let share = if is_again { 0.6 } else { 1.0 };
                    (bro.push, (0.14 + chance * 0.02) * share * bro.grunt)
                }
                Move::Flip => (bro.backflip, 0.12 * bro.voice),
                _ => (&[][..], 0.0),
            };
            if !words.is_empty() {
                clips.write(ClipSfx {
                    clips: words,
                    volume,
                    pitch: 1.0,
                    at: Some(feet),
                });
            }
        }
        let floor = match what {
            Move::Bump => ceiling_above(&grid, feet),
            Move::WallJump => wall_beside(&grid, feet),
            _ => floor_below(&grid, platforms, &ledges, feet),
        };
        let [step, jump, land] = floor.map_or([&[][..]; 3], Floor::clips);
        let soft = if floor == Some(Floor::Slime) {
            0.7
        } else {
            1.0
        };
        let (sound, volume, pitch) = match what {
            Move::Step => (step, 0.4 * soft, 1.0),
            Move::Bump => (step, 0.2 * soft, 0.6),
            Move::Rung => (FEET_LADDER, 0.075, 0.9 + next_unit(&mut rng) * 0.2),
            Move::Jump | Move::WallJump | Move::Climb | Move::LeaveLadder => (jump, 0.65, 1.0),
            Move::Stab => {
                voice.stabs += 1;
                let clip = voice.stabs % bro.knife.len();
                (&bro.knife[clip..=clip], 0.2, 1.0)
            }
            Move::Land => (land, 0.6, 1.0),
            Move::Flip | Move::Roll | Move::Push => continue,
        };
        if !sound.is_empty() {
            clips.write(ClipSfx {
                clips: sound,
                volume: if who.is_friend() {
                    volume
                } else {
                    volume * 0.5
                },
                pitch,
                at: Some(feet),
            });
        }
    }
}

/// `wallDragAudio`: the loop of a bro who slides down a wall on his knife.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Scrape {
    pub volume: f32,
    pub pitch: f32,
}

impl Scrape {
    const QUIET: Self = Self {
        volume: 0.0,
        pitch: 0.7,
    };
    const LOUD: Self = Self {
        volume: 0.08,
        pitch: 1.0,
    };

    /// `RunWallDraggingAudio`.
    fn run(&mut self, slides: bool, t: f32) {
        if !slides {
            *self = Self::QUIET;
            return;
        }
        let share = (t * 5.0).min(1.0);
        self.volume += (Self::LOUD.volume - self.volume) * share;
        self.pitch += (Self::LOUD.pitch - self.pitch) * share;
    }
}

pub fn scrape_walls(
    mut commands: Commands,
    time: Res<Time>,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    heroes: Query<(&Player, Option<&PlayerLife>)>,
    mut loops: Query<(Entity, &mut Scrape, Option<&mut AudioSink>)>,
) {
    let Some(bank) = bank else {
        return;
    };
    let mut heroes = heroes.iter();
    let hero = heroes.find(|(hero, life)| hero.wall_dir != 0 && life.is_none_or(|life| !life.dead));
    let Some((hero, _)) = hero else {
        for (scrape, ..) in &loops {
            commands.entity(scrape).try_despawn();
        }
        return;
    };
    if loops.is_empty() {
        let clip = bank.bank[usize::from(FEET_WALL_DRAG[0])].clone();
        let playback = PlaybackSettings::LOOP
            .with_volume(Volume::SILENT)
            .with_speed(Scrape::QUIET.pitch);
        commands.spawn((AudioPlayer::new(clip), playback, Scrape::QUIET));
        return;
    }
    let slides = hero.action != Action::WallClimb && hero.vel.y <= -20.0;
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    for (_, mut scrape, sink) in &mut loops {
        scrape.run(slides, time.delta_secs());
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(scrape.volume * scale));
            sink.set_speed(scrape.pitch);
        }
    }
}
