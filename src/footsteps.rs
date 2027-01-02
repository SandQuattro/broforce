//! Sounds of feet on every kind of floor (`SoundHolderFootstep`), and the voice of a bro
//! who jumps, climbs, rolls and pushes (`BroBase.PlayJumpSound` and the like).

use bevy::audio::{AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings, Volume};
use bevy::prelude::*;
pub use platformer_core::footsteps::{
    SurfaceKind as Floor, TreadMove as Move, VoiceCooldowns as Voice,
};
use platformer_core::footsteps::{is_soon, probe_ceiling_above, probe_wall_beside};

use crate::alien_earth::ALIEN_EARTH;
use crate::alien_flesh::ALIEN_FLESH;
use crate::assets::bro_audio::*;
use crate::audio::{ClipSfx, SoundBank};
use crate::coop::{Bros, MAX_LOCAL_PLAYERS, PlayerSlot, slot_of};
use crate::decor::Ledge;
use crate::doodads::MookKind;
use crate::eggs::{ACID_EGG, EGG};
use crate::hanging::cell_of;
use crate::level::BiomeTheme;
use crate::mouth_pipes::MOUTH_PIPE;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Action, Player, PlayerLife, TERRAIN_HALF};
use crate::roofs::{BOARDS, HUT};
use crate::save::GameSettings;
use crate::skulls::SKULLS;
use crate::terrain::{
    HEAVY, OneWayPlatform, OneWayPlatforms, PIPE, SANDBAG, SMALL_CAGE, TYRE, TerrainGrid,
};
use crate::triggers::view_half;
use crate::vfx::next_unit;

const STEEL: u8 = 13;

/// Broforce surface classification and sound lookup for [`Floor`].
pub fn floor_of(grid: &TerrainGrid, (col, row): (i32, i32)) -> Floor {
    if grid.caged.contains(&(col, row)) {
        let is_alien = grid.has_alien_cage((col, row));
        return if is_alien { Floor::Slime } else { Floor::Metal };
    }
    if grid.tank_under(col, row).is_some() {
        return Floor::Metal;
    }
    match grid.raw(col, row) {
        1 | 57 if grid.block_ground_type(col, row) == 0 => Floor::Grass,
        1 | 7 | 21 | SKULLS | 43 | 45..=48 | 52 | 78 => Floor::Dirt,
        4 if grid.theme == BiomeTheme::City => Floor::Metal,
        5 if grid.theme == BiomeTheme::Forest => Floor::Metal,
        9 | STEEL | 16 | 17 | PIPE | 61 => Floor::Metal,
        18 | HEAVY if is_metal_crate(grid, (col, row)) => Floor::Metal,
        4 | 5 | 18 | 20 | HUT..=BOARDS | SANDBAG | SMALL_CAGE | TYRE => Floor::Wood,
        ALIEN_EARTH | MOUTH_PIPE | EGG | ALIEN_FLESH | 37 | 40 | ACID_EGG => Floor::Slime,
        _ if grid.is_ladder(col, row) => Floor::Wood,
        _ => Floor::Stone,
    }
}

/// The clips of a step, a jump, and a landing for a [`Floor`].
fn floor_clips(floor: Floor) -> [&'static [u16]; 3] {
    match floor {
        Floor::Dirt => [FEET_STEP_DIRT, FEET_JUMP_DIRT, FEET_LAND_DIRT],
        Floor::Stone => [FEET_STEP_CONCRETE, FEET_JUMP_CONCRETE, FEET_LAND_CONCRETE],
        Floor::Metal => [FEET_STEP_METAL, FEET_JUMP_METAL, FEET_LAND_METAL],
        Floor::Wood => [FEET_STEP_BRIDGE, FEET_JUMP_BRIDGE, FEET_LAND_BRIDGE],
        Floor::Grass => [FEET_STEP_GRASS, FEET_JUMP_GRASS, FEET_LAND_GRASS],
        Floor::Slime => [FEET_STEP_GUNK, FEET_JUMP_GUNK, FEET_LAND_GUNK],
    }
}

/// `Doodad Small Crate 2` and the freight containers.
fn is_metal_crate(grid: &TerrainGrid, (col, row): (i32, i32)) -> bool {
    let wide = grid.crate_at(col as usize, row as usize);
    wide.is_some_and(|i| matches!(grid.crates[i].look, 2 | 5 | 6))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walker {
    Hero(PlayerSlot),
    Unit(MookKind),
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
        let mut tops = tops.map(|row| ((row as f32 + 0.5) * TILE, floor_of(grid, (col, row))));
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

/// The block that a jump off a wall goes from: at the head, or below it.
fn wall_beside(grid: &TerrainGrid, feet: Vec2) -> Option<Floor> {
    probe_wall_beside(
        feet,
        TERRAIN_HALF.y * 2.0,
        10.0,
        |at| (cell_of(at.x), cell_of(at.y)),
        |(col, row)| grid.is_solid(col, row),
        |cell| floor_of(grid, cell),
    )
}

fn ceiling_above(grid: &TerrainGrid, feet: Vec2) -> Option<Floor> {
    probe_ceiling_above(
        feet,
        TERRAIN_HALF.y * 2.0,
        4.0,
        |at| (cell_of(at.x), cell_of(at.y)),
        |(col, row)| grid.is_solid(col, row),
        |cell| floor_of(grid, cell),
    )
}

impl Walker {
    /// On the side of the hero (`playerNum >= 0`).
    pub fn is_friend(self) -> bool {
        matches!(self, Self::Hero(_) | Self::Unit(MookKind::Villager(_)))
    }

    /// What the `SoundHolderFootstep` of his prefab has a sound for.
    fn is_heard(self, what: Move) -> bool {
        use MookKind::*;
        match self {
            Self::Hero(_) | Self::Unit(Villager(_) | BigGuy) => true,
            Self::Unit(
                Skinless | HellBigGuy | HellBoomer | SoulCatcher | HellDog | LostSoul
                | AlienFaceHugger | AlienXenomorph | AlienMelter | AlienMosquito | Pig,
            ) => false,
            Self::Unit(_) => what == Move::Land,
        }
    }
}

/// Turns the moves into clips.
#[allow(clippy::too_many_arguments)]
pub fn sound_treads(
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    platforms: Option<Res<OneWayPlatforms>>,
    ledges: Query<&Ledge>,
    bros: Bros,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut treads: MessageReader<Tread>,
    mut clips: MessageWriter<ClipSfx>,
    mut voices: Local<[Voice; MAX_LOCAL_PLAYERS]>,
    mut rng: Local<u32>,
) {
    let Some(grid) = grid else {
        treads.clear();
        return;
    };
    let platforms = platforms.as_deref().map_or(&[][..], |all| &all.0);
    let now = time.elapsed_secs();
    for &Tread { who, what, feet } in treads.read() {
        let is_seen = cameras.iter().all(|camera| {
            let away = (feet - camera.translation.truncate()).abs();
            away.cmple(view_half(camera)).all()
        });
        let hero = match who {
            Walker::Hero(slot) => Some(slot),
            Walker::Unit(_) => None,
        };
        if !who.is_heard(what) || (hero.is_none() && !is_seen) {
            continue;
        }
        let slot = hero.unwrap_or_default();
        let bro = bros.def(slot).and_then(|def| BRO_AUDIO.get(def.id));
        let bro = bro.unwrap_or(&BRO_AUDIO[0]);
        let voice = &mut voices[slot.index()];
        if hero.is_some() {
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
        let [step, jump, land] = floor.map_or([&[][..]; 3], floor_clips);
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
    pub hero: PlayerSlot,
    pub volume: f32,
    pub pitch: f32,
}

impl Scrape {
    const PITCH: f32 = 0.7;
    const LOUD: f32 = 0.08;

    const fn new(hero: PlayerSlot) -> Self {
        Self {
            hero,
            volume: 0.0,
            pitch: Self::PITCH,
        }
    }

    /// `RunWallDraggingAudio`.
    fn run(&mut self, slides: bool, t: f32) {
        if !slides {
            *self = Self::new(self.hero);
            return;
        }
        let share = (t * 5.0).min(1.0);
        self.volume += (Self::LOUD - self.volume) * share;
        self.pitch += (1.0 - self.pitch) * share;
    }
}

pub fn scrape_walls(
    mut commands: Commands,
    time: Res<Time>,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    heroes: Query<(Option<&PlayerSlot>, &Player, Option<&PlayerLife>)>,
    mut loops: Query<(Entity, &mut Scrape, Option<&mut AudioSink>)>,
) {
    let Some(bank) = bank else {
        return;
    };
    let on_wall = |(_, hero, life): &(_, &Player, Option<&PlayerLife>)| {
        hero.wall_dir != 0 && life.is_none_or(|life| !life.dead)
    };
    let heroes: Vec<(PlayerSlot, &Player)> = (heroes.iter().filter(on_wall))
        .map(|(slot, hero, _)| (slot_of(slot), hero))
        .collect();
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    for (entity, mut scrape, sink) in &mut loops {
        let Some((_, hero)) = heroes.iter().find(|(slot, _)| *slot == scrape.hero) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        let slides = hero.action != Action::WallClimb && hero.vel.y <= -20.0;
        scrape.run(slides, time.delta_secs());
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(scrape.volume * scale));
            sink.set_speed(scrape.pitch);
        }
    }
    for (slot, _) in heroes {
        if loops.iter().any(|(_, scrape, _)| scrape.hero == slot) {
            continue;
        }
        let clip = bank
            .clip(usize::from(FEET_WALL_DRAG[0]))
            .unwrap_or_default();
        let playback = PlaybackSettings::LOOP
            .with_volume(Volume::SILENT)
            .with_speed(Scrape::PITCH);
        commands.spawn((AudioPlayer::new(clip), playback, Scrape::new(slot)));
    }
}
