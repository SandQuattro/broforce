//! The pipes of the aliens (`AssMouthBlock`): their mouths swallow the hero, the shots,
//! and the grenades, and throw them out at the other end.

use std::collections::{BTreeSet, HashMap};
use std::f32::consts::PI;

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::alien_earth::{BLOOD, splatter};
use crate::alien_flesh::show_pictures;
use crate::assets::{L1TerrainSprites, bro_audio};
use crate::audio::{Sfx, SoundBank, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::decor::layer;
use crate::doodads::{EnemyBullet, feet_of};
use crate::flame_worm::enemy_step;
use crate::parallax::TILE;
use crate::player::{
    Bullet, Grenade, GunVisual, Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y,
    StrikeBox, end_shot,
};
use crate::save::GameSettings;
use crate::stains::Side;
use crate::terrain::{PIPE, TerrainGrid, damage_terrain_cell, places_of, quarter_turns};
use crate::vfx::{Breakable, VfxEvent, emit_vfx, next_unit};

type Cell = (i32, i32);

pub const MOUTH_PIPE: u8 = 15;
/// `explodeDelayTime`.
pub const FUSE: f32 = 0.1;
/// `Explode`: to the pipes beside it.
const BLAST_DAMAGE: i32 = 10;
const Z_MOUTH: f32 = layer(-1.0);
const Z_BULGE: f32 = layer(-25.0);
/// `Setup`: a load is behind everything.
const Z_LOAD: f32 = layer(20.0);
/// `Mouth`: the cell of its sheet, and how far it stands out.
const PICTURE: Vec2 = Vec2::new(64.0, 32.0);
const PICTURE_LIFT: f32 = 8.0;
const FRAME_TIME: f32 = 0.1;
const CHEWING_FRAMES: f32 = 7.0;
const SWALLOW_TIME: f32 = 4.0 * FRAME_TIME;
/// `Doodad.width` and `height`.
const MOUTH_HALF: Vec2 = Vec2::splat(14.0);
/// `TryConsumeObject`: how near a shot must come to be swallowed, and another load.
const SHOT_REACH: f32 = 10.0;
const REACH: f32 = 8.0;
/// `recentlyExpelledObjects`.
const SPIT_TIME: f32 = 0.5;
const SPIT_SPEED: f32 = 350.0;

fn centre((x, y): Cell) -> Vec2 {
    Vec2::new(x as f32, y as f32) * TILE
}

/// The pipes of a level, apart from their blocks.
#[derive(Clone, Debug, Default)]
pub struct Pipes {
    /// Where they were at the start: a load goes on even if its way is broken.
    home: BTreeSet<Cell>,
    /// `deathPitch`: every blast of a chain sounds higher.
    pitches: HashMap<Cell, f32>,
    /// The blocks that have blown up in this frame.
    pub broken: Vec<(usize, usize)>,
}

impl Pipes {
    /// The pipes among the blocks of a new level.
    pub fn of(cells: &[Vec<u8>]) -> Self {
        Self {
            home: places_of(MOUTH_PIPE, cells),
            ..default()
        }
    }

    pub fn pitch(&self, cell: Cell) -> f32 {
        self.pitches.get(&cell).copied().unwrap_or(1.0)
    }

    fn is_beside(&self, cell: Cell, side: Side) -> bool {
        self.home.contains(&side.beside(cell))
    }

    /// `IsEndCap`: the ends, and the sides that their mouths look to.
    fn ends(&self) -> impl Iterator<Item = (Cell, Side)> {
        self.home.iter().filter_map(|&cell| {
            let mut same = Side::ALL
                .into_iter()
                .filter(|&side| self.is_beside(cell, side));
            match (same.next(), same.next()) {
                (Some(side), None) => Some((cell, side.opposite())),
                _ => None,
            }
        })
    }

    /// `GetNextBlock`: straight on, or round the corner to a block that is still there.
    fn next(&self, grid: &TerrainGrid, block: Cell, last: Option<Cell>) -> Option<Cell> {
        let ahead = last.map(|last| (2 * block.0 - last.0, 2 * block.1 - last.1));
        ahead.filter(|cell| self.home.contains(cell)).or_else(|| {
            let mut beside = Side::ALL.map(|side| side.beside(block)).into_iter();
            beside.find(|&cell| Some(cell) != last && grid.raw(cell.0, cell.1) == MOUTH_PIPE)
        })
    }

    /// `RunEngorgement`: the pictures over the blocks that have a load near them.
    fn bulges(&self, grid: &TerrainGrid, loads: &[Vec2]) -> Vec<(Bulge, Rect, Transform)> {
        /// The others are empty.
        const PICTURES: f32 = 4.0;
        let mut bulges = vec![];
        let blocks = self.home.iter().copied();
        for cell in blocks.filter(|&(x, y)| grid.raw(x, y) == MOUTH_PIPE) {
            let has = |sides: [Side; 2]| sides.into_iter().any(|side| self.is_beside(cell, side));
            let (way, turns) = match (
                has([Side::Top, Side::Bottom]),
                has([Side::Left, Side::Right]),
            ) {
                (true, false) => (Vec2::Y, 0),
                (false, true) => (Vec2::X, -1),
                _ => continue,
            };
            for end in [-1, 1] {
                let at = centre(cell) + way * (4 * end) as f32;
                let gaps = loads.iter().map(|&load| load - at);
                let on_line =
                    gaps.filter(|gap| gap.min_element() == 0.0 || gap.max_element() == 0.0);
                let Some(gap) = on_line.map(Vec2::length).min_by(f32::total_cmp) else {
                    continue;
                };
                let row = (gap / 5.0).round();
                if row < PICTURES {
                    let picture = Rect::new(0.0, row * 8.0, 32.0, (row + 1.0) * 8.0);
                    let place = Transform::from_translation(at.extend(Z_BULGE))
                        .with_rotation(quarter_turns(turns));
                    bulges.push((Bulge { cell, end }, picture, place));
                }
            }
        }
        bulges
    }
}

/// `Shake`, along the lips.
#[derive(Default)]
struct Quiver {
    phase: f32,
    frequency: f32,
    amplitude: f32,
    /// `damping`, and `applyDampimg`.
    damping: f32,
    fades: bool,
}

impl Quiver {
    /// `Shake.AddShake`.
    fn start(&mut self, amplitude: f32, pace: f32, rng: &mut u32) {
        self.amplitude = amplitude;
        self.frequency = (32.0 + 34.0 * next_unit(rng)) * pace;
        self.phase = PI * pace;
    }

    fn step(&mut self, dt: f32) {
        self.phase += self.frequency * dt;
        if self.fades {
            self.amplitude = (self.amplitude - self.damping * dt).max(0.0);
        }
    }

    fn offset(&self) -> f32 {
        self.phase.sin() * self.amplitude
    }
}

/// `AssMouthOrifice`.
#[derive(Component)]
pub struct Mouth {
    /// The end of the pipe, and the side of it that the mouth is on.
    pub root: Cell,
    pub side: Side,
    health: i32,
    /// `damageDelay`: only the first wound brings it.
    spared: Option<f32>,
    /// `openess`.
    openness: f32,
    is_open: bool,
    closes_in: f32,
    /// The ages of the pictures.
    chewing: f32,
    swallowing: Option<f32>,
    quiver: Quiver,
    /// What has come out, for a while.
    spat: Vec<(Entity, f32)>,
}

impl Mouth {
    fn new(root: Cell, side: Side) -> Self {
        Self {
            root,
            side,
            health: 15,
            spared: None,
            openness: 0.0,
            is_open: false,
            closes_in: 0.0,
            chewing: 0.0,
            swallowing: None,
            quiver: Quiver {
                damping: 10.0,
                ..default()
            },
            spat: vec![],
        }
    }

    fn centre(&self) -> Vec2 {
        centre(self.side.beside(self.root))
    }

    /// `TryConsumeObject`: what comes from outside, and is near enough.
    fn catches(&self, at: Vec2, vel: Vec2, reach: Vec2) -> bool {
        let way = self.side.way();
        let gap = (at - (self.centre() - way)).abs();
        gap.cmple(reach).all() && vel.dot(way) <= 0.0
    }

    /// `Quiver`.
    fn flinch(&mut self, rng: &mut u32) {
        self.quiver.start(1.0, 0.4, rng);
        self.quiver.damping = 2.0;
        self.quiver.fades = true;
    }

    /// `Quiver2`: up to the time when it opens.
    fn wait_for_load(&mut self, rng: &mut u32) {
        self.quiver.start(0.5, 1.0, rng);
        self.quiver.fades = false;
    }

    /// `Damage`. True when it dies.
    fn wound(&mut self, damage: i32) -> bool {
        if self.spared.is_some_and(|left| left > 0.0) {
            return false;
        }
        self.health -= damage;
        self.spared.get_or_insert(0.33);
        self.health <= 0
    }

    fn step(&mut self, dt: f32) {
        if let Some(left) = &mut self.spared {
            *left -= dt;
        }
        for (_, left) in &mut self.spat {
            *left -= dt;
        }
        self.spat.retain(|&(_, left)| left > 0.0);
        if self.is_open {
            self.closes_in = 0.25;
            self.openness += dt * 5.0;
        } else if self.closes_in > 0.0 {
            self.closes_in -= dt;
        } else {
            self.openness -= dt * 5.0;
        }
        if self.openness >= 1.0 {
            self.is_open = false;
        }
        self.openness = self.openness.clamp(0.0, 1.0);
        self.quiver.fades |= self.openness >= 0.5;
        self.quiver.step(dt);
        if let Some(age) = &mut self.swallowing {
            *age += dt;
        } else if self.openness == 0.0 {
            self.chewing += dt;
        }
        self.swallowing = self.swallowing.filter(|&age| age < SWALLOW_TIME);
    }

    fn picture(&self) -> Rect {
        let (column, row) = if let Some(age) = self.swallowing {
            (4.0 + (age / FRAME_TIME).floor(), 0.0)
        } else if self.openness > 0.0 {
            ((self.openness * 2.0).floor(), 0.0)
        } else {
            ((self.chewing / FRAME_TIME).floor() % CHEWING_FRAMES, 1.0)
        };
        let corner = Vec2::new(column, row) * PICTURE;
        Rect::from_corners(corner, corner + PICTURE)
    }

    fn place(&self) -> Transform {
        let turn = quarter_turns(self.side.turns());
        let at = self.centre() + self.side.way() * PICTURE_LIFT;
        let shake = turn * Vec3::X * self.quiver.offset();
        Transform::from_translation(at.extend(Z_MOUTH) + shake).with_rotation(turn)
    }
}

/// `CreateOrifice`.
pub fn spawn_mouths(commands: &mut Commands, art: &Handle<Image>, grid: &TerrainGrid) {
    for (root, side) in grid.pipes.ends() {
        let mouth = Mouth::new(root, side);
        let sprite = Sprite {
            image: art.clone(),
            rect: Some(mouth.picture()),
            flip_x: side == Side::Right,
            ..default()
        };
        let place = mouth.place();
        commands.spawn((mouth, sprite, place));
    }
}

/// `AssMouthBlock.Explode`: no blast, but the pipes beside it follow.
pub fn blow_up_pipes(
    mut commands: Commands,
    (bank, settings): (Option<Res<SoundBank>>, Option<Res<GameSettings>>),
    mut fb: PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut rng: Local<u32>,
) {
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    let grid = &mut *grid;
    for (x, y) in std::mem::take(&mut grid.pipes.broken) {
        let cell = (x as i32, y as i32);
        splatter(&mut fb.vfx, BLOOD, centre(cell), &mut rng);
        let pitch = grid.pipes.pitch(cell);
        if let Some(bank) = bank.as_deref() {
            let clips = bro_audio::WORLD_MOUTH_PIPE_BREAK;
            let clip = clips[(next_unit(&mut rng) * clips.len() as f32) as usize];
            let clip = bank.clip(usize::from(clip)).unwrap_or_default();
            let settings = PlaybackSettings::DESPAWN
                .with_volume(Volume::Linear(scale))
                .with_speed(pitch);
            commands.spawn((AudioPlayer::new(clip), settings));
        }
        // `SetIncrementedDeathPitch`.
        let higher = pitch + ((3.0 - pitch) / 2.0).min(0.15);
        for beside in Side::ALL.map(|side| side.beside(cell)) {
            let raw = grid.raw(beside.0, beside.1);
            if raw == MOUTH_PIPE {
                grid.pipes.pitches.insert(beside, higher);
            }
            if matches!(raw, PIPE | MOUTH_PIPE)
                && let Some(health) = fb.terrain_hp.as_deref_mut()
            {
                let (x, y) = (beside.0 as usize, beside.1 as usize);
                damage_terrain_cell(grid, health, x, y, BLAST_DAMAGE);
            }
        }
    }
}

/// What a mouth can swallow, without its own component on the way: nothing else moves it.
enum Load {
    Hero,
    Shot(Bullet),
    EnemyShot(EnemyBullet),
    Grenade(Grenade),
}

impl Load {
    fn take(entity: &mut EntityWorldMut) -> Self {
        if let Some(shot) = entity.take() {
            Self::Shot(shot)
        } else if let Some(shot) = entity.take() {
            Self::EnemyShot(shot)
        } else if let Some(grenade) = entity.take() {
            Self::Grenade(grenade)
        } else {
            entity.insert(PlayerIntro { pending: true });
            Self::Hero
        }
    }

    /// `ExitAssMouth`.
    fn give_back(self, entity: &mut EntityWorldMut, vel: Vec2) {
        // A shot to the left is mirrored.
        let side = |vel: Vec2| if vel.x < 0.0 { -1.0 } else { 1.0 };
        let turn_from = |entity: &mut EntityWorldMut, before: Vec2| {
            if let Some(mut tf) = entity.get_mut::<Transform>() {
                tf.rotation = Quat::from_rotation_z((vel * side(vel)).to_angle());
            }
            if let Some(mut sprite) = entity.get_mut::<Sprite>() {
                sprite.flip_x ^= side(before) != side(vel);
            }
        };
        match self {
            Self::Hero => {
                if let Some(mut hero) = entity.get_mut::<Player>() {
                    hero.vel = vel;
                }
                entity.insert(PlayerIntro { pending: false });
            }
            Self::Shot(shot) => {
                turn_from(entity, shot.vel);
                entity.insert(Bullet { vel, ..shot });
            }
            Self::EnemyShot(shot) => {
                turn_from(entity, shot.vel);
                entity.insert(EnemyBullet { vel, ..shot });
            }
            Self::Grenade(grenade) => {
                entity.insert(Grenade { vel, ..grenade });
            }
        }
    }
}

/// `AssMouthTransportWrapper`: what is on its way through a pipe.
#[derive(Component)]
pub struct InPipe {
    load: Load,
    entrance: Vec2,
    pub place: Vec2,
    depth: f32,
    /// `digestSpeed`.
    speed: f32,
    /// `PrevAssMouthBlock`, `CurrentAssMouthBlock`, and how far it is from one to the other.
    last: Option<Cell>,
    block: Option<Cell>,
    progress: f32,
    /// The phase of its speed.
    pulse: f32,
    /// `notified`.
    is_expected: bool,
}

/// `AssMouthOrifice.Update`.
#[allow(clippy::type_complexity)]
pub fn feed_mouths(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut mouths: Query<&mut Mouth>,
    loads: Query<
        (
            Entity,
            &Transform,
            AnyOf<(&Player, &Bullet, &EnemyBullet, &Grenade)>,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        Without<StrikeBox>,
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for mut mouth in &mut mouths {
        let mouth = &mut *mouth;
        let way = mouth.side.way();
        let lips = mouth.centre() + way * 8.0;
        for (entity, tf, (hero, shot, enemy_shot, grenade), intro, life) in &loads {
            let mut at = tf.translation.truncate();
            let (vel, reach, is_near) = if let Some(hero) = hero {
                if intro.is_some_and(|i| i.pending) || life.is_some_and(|life| life.dead) {
                    continue;
                }
                at = feet_of(tf, SPRITE_OFFSET_Y);
                let is_near = at.distance(lips - Vec2::Y * 14.0) < 48.0;
                (hero.vel, Vec2::splat(REACH), is_near)
            } else if let Some(grenade) = grenade {
                let is_near = (at - lips).abs().max_element() <= 32.0;
                (grenade.vel, Vec2::splat(REACH), is_near)
            } else {
                let vel = shot.map(|shot| shot.vel);
                let vel = vel.or(enemy_shot.map(|shot| shot.vel)).unwrap_or_default();
                // It opens for the shots of the whole level.
                (vel, Vec2::splat(SHOT_REACH) + way.abs() * 10.0, true)
            };
            mouth.is_open |= is_near;
            let has_left = mouth.spat.iter().any(|&(load, _)| load == entity);
            if has_left || !mouth.catches(at, vel, reach) {
                continue;
            }
            mouth.swallowing = Some(0.0);
            emit_sfx(&mut fb.sfx, Sfx::MouthEnter);
            let is_shot = shot.is_some() || enemy_shot.is_some();
            let speed = if is_shot { vel.length() } else { 0.0 };
            let (root, depth) = (mouth.root, tf.translation.z);
            commands
                .entity(entity)
                .queue(move |mut entity: EntityWorldMut| {
                    let load = Load::take(&mut entity);
                    entity.insert(InPipe {
                        load,
                        entrance: at,
                        place: at,
                        depth,
                        speed: speed.max(SPIT_SPEED),
                        last: None,
                        block: Some(root),
                        progress: 0.0,
                        pulse: PI * 0.75,
                        is_expected: false,
                    });
                });
        }
        mouth.step(dt);
    }
}

/// `DamageOptional`: the shots that it does not swallow, the strikes, and the blasts.
pub fn strike_mouths(
    mut blows: Blows,
    mut grid: ResMut<TerrainGrid>,
    shots: Query<(&Bullet, &Transform)>,
    mut mouths: Query<(Entity, &mut Mouth)>,
    mut rng: Local<u32>,
) {
    let shells = mouths.iter().map(|(_, mouth)| Shell {
        center: mouth.centre(),
        half: MOUTH_HALF,
        round: 0.0,
    });
    let shells: Vec<_> = shells.collect();
    let struck = blows.through(&shells, 0.0);
    for (index, (entity, mut mouth)) in mouths.iter_mut().enumerate() {
        let way = mouth.side.way();
        let mut is_dying = grid.raw(mouth.root.0, mouth.root.1) != MOUTH_PIPE;
        for blow in struck.iter().filter(|blow| blow.index == index) {
            let shot = blow.shot.filter(|_| blow.force != Vec2::ZERO);
            if let Some((shot, Ok((bullet, tf)))) = shot.map(|shot| (shot, shots.get(shot))) {
                let at = tf.translation.truncate();
                let aside = ((at - mouth.centre()) * way.yx()).abs().max_element();
                let comes_in = blow.force.dot(way) <= 0.0 && aside <= SHOT_REACH;
                if comes_in || blow.force.normalize().dot(way) > 0.5 {
                    continue;
                }
                let (sfx, vfx) = (&mut blows.fb.sfx, &mut blows.fb.vfx);
                end_shot(&mut blows.commands, sfx, vfx, shot, bullet, at);
            }
            mouth.flinch(&mut rng);
            is_dying |= mouth.wound(blow.damage);
        }
        if is_dying {
            blows.commands.entity(entity).despawn();
            let gibs = VfxEvent::DoodadGibs {
                doodad: Breakable::Mouth,
                pos: mouth.centre(),
                force: Vec2::new(50.0, 100.0),
                vel: Vec2::new(0.0, 50.0),
            };
            emit_vfx(&mut blows.fb.vfx, gibs);
            emit_sfx(&mut blows.fb.sfx, Sfx::MouthBreak);
            let root = (mouth.root.0 as usize, mouth.root.1 as usize);
            if grid.cells[root.1][root.0] == MOUTH_PIPE {
                grid.lit_barrels.entry(root).or_insert(FUSE);
            }
        }
    }
}

/// `RunAssMouthMovement`.
#[allow(clippy::too_many_arguments)]
pub fn carry_loads(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut mouths: Query<&mut Mouth>,
    mut loads: Query<(Entity, &mut InPipe, &mut Transform, &mut Visibility)>,
    mut guns: Query<&mut Visibility, (With<GunVisual>, Without<InPipe>)>,
    mut rng: Local<u32>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut pipe, mut tf, mut shown) in &mut loads {
        let pipe = &mut *pipe;
        let is_hero = matches!(pipe.load, Load::Hero);
        // From the place of the original to that of the sprite, and to the line of the pipe.
        let (lift, down) = if is_hero {
            for mut gun in &mut guns {
                *gun = Visibility::Hidden;
            }
            (Vec2::Y * SPRITE_OFFSET_Y, Vec2::Y * 8.0)
        } else {
            (Vec2::ZERO, Vec2::ZERO)
        };
        pipe.pulse += dt * 6.0;
        pipe.progress += dt * (1.0 + (pipe.pulse.sin() + 1.0) * 8.0);
        while pipe.progress > 1.0
            && let Some(block) = pipe.block
        {
            pipe.progress -= 1.0;
            pipe.block = grid.pipes.next(&grid, block, pipe.last);
            pipe.last = Some(block);
            emit_sfx(&mut fb.sfx, Sfx::PipeSuck);
        }
        if let Some(block) = pipe.block {
            let from = pipe.last.map_or(pipe.entrance, centre);
            pipe.place = from.lerp(centre(block), pipe.progress);
            let at = tf.translation.truncate();
            let at = at.lerp(pipe.place - down + lift, (dt * 40.0).min(1.0));
            tf.translation = at.extend(Z_LOAD);
            let Some(last) = pipe.last else {
                continue;
            };
            *shown = Visibility::Hidden;
            // `CheckForUpComingOrifice`.
            let mut way = (last, block);
            for step in 1..=7 {
                let Some(next) = grid.pipes.next(&grid, way.1, Some(way.0)) else {
                    break;
                };
                way = (way.1, next);
                let Some(mut mouth) = mouths.iter_mut().find(|mouth| mouth.root == next) else {
                    continue;
                };
                if !std::mem::replace(&mut pipe.is_expected, true) {
                    mouth.wait_for_load(&mut rng);
                }
                mouth.is_open |= step == 1;
            }
            continue;
        }
        let mouth = mouths
            .iter_mut()
            .find(|mouth| Some(mouth.root) == pipe.last);
        let (at, vel) = if let Some(mut mouth) = mouth {
            mouth.spat.push((entity, SPIT_TIME));
            emit_sfx(&mut fb.sfx, Sfx::MouthExit);
            let way = mouth.side.way();
            let at = mouth.centre() + way * 4.0 - down * way.x.abs();
            (at, way * pipe.speed)
        } else {
            (pipe.place, Vec2::ZERO)
        };
        tf.translation = (at + lift).extend(pipe.depth);
        *shown = Visibility::Inherited;
        commands
            .entity(entity)
            .queue(move |mut entity: EntityWorldMut| {
                if let Some(pipe) = entity.take::<InPipe>() {
                    pipe.load.give_back(&mut entity, vel);
                }
            });
    }
}

pub fn show_mouths(mut mouths: Query<(&Mouth, &mut Sprite, &mut Transform)>) {
    for (mouth, mut sprite, mut tf) in &mut mouths {
        sprite.rect = Some(mouth.picture());
        *tf = mouth.place();
    }
}

/// `bulgeAnimHorizontal1` and the like: a picture over one half of a block.
#[derive(Component, Clone, Copy, PartialEq)]
pub struct Bulge {
    cell: Cell,
    end: i32,
}

pub fn show_bulges(
    mut commands: Commands,
    grid: Res<TerrainGrid>,
    art: Option<Res<L1TerrainSprites>>,
    loads: Query<&InPipe>,
    mut shown: Query<(Entity, &Bulge, &mut Sprite)>,
) {
    let loads: Vec<_> = loads.iter().map(|pipe| pipe.place).collect();
    let bulges = if loads.is_empty() {
        vec![]
    } else {
        grid.pipes.bulges(&grid, &loads)
    };
    let art = art.as_deref().map(|art| &art.pipe_bulge);
    show_pictures(&mut commands, art, bulges, &mut shown);
}
