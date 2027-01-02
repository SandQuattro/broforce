//! Alien eggs (`AlienEggBlock`, `AlienEggExplosive`, `AlienEggListener`): a
//! facehugger or a melter hatches out of a block of the level.

use std::ops::ControlFlow;

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::audio::{Sfx, emit_sfx};
use crate::boomer::Vomit;
use crate::coop::{Inputs, PlayerSlot, slot_of};
use crate::cross::{Noise, Noises};
use crate::doodads::{
    DoodadSprites, EnemyBullet, MOOK_HALF, Mook, MookExtra, MookKind, batter_mook, feet_of,
    nearest, spawn_mook_with_vel, unit_in_reach,
};
use crate::face_hugger::Leap;
use crate::flame_worm::enemy_step;
use crate::hanging::{cell_of, chance};
use crate::parallax::TILE;
use crate::player::{
    BarrelExplosion, Bullet, EnemyExplosion, Player, PlayerFeedback, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, TERRAIN_HALF, raycast_solid_terrain,
};
use crate::terrain::{TerrainGrid, Z_TERRAIN, quarter_turns};
use crate::vfx::{Breakable, SLIME, VfxEvent, emit_vfx, next_unit};

/// Raw blocks: `AlienEggBlock` and `AlienEggExplosive`.
pub const EGG: u8 = 26;
pub const ACID_EGG: u8 = 42;
/// `BarrelExplosion::variant` of an explosive egg.
pub const BLAST: usize = 4;
/// The time between two changes of its colour (`RunExploding`).
const FLASH_TIME: f32 = 0.045;
pub const FUSE_TIME: f32 = 0.27;

const Z_EGG: f32 = Z_TERRAIN + 2.0;
const SHEET_CELL: f32 = 32.0;
/// The picture: from 16 px below the middle of the block up to 24 px above it.
const SIZE: Vec2 = Vec2::new(24.0, 40.0);
const ANCHOR: Anchor = Anchor(Vec2::new(0.0, -0.1));
/// `Alien Egg Base`: the last cell of the sheet.
const BASE_FRAME: u32 = 13;
/// The rows of an egg that lies on its side.
const LYING_ROW: f32 = 64.0;

const PULSE_FRAME_TIME: f32 = 0.1;
/// `warningFrames`.
const PULSE_FRAMES: u32 = 5;
const HATCHES_AT: u32 = 7;
const GONE_AT: u32 = 12;
const LOOK_PAUSE: f32 = 0.1;
/// `IsPlayerNearby`: 9 px to the sides and 48 px around a point below.
const DRIP_REACH: Vec2 = Vec2::new(9.0, 48.0);

/// `xHearingRangeM` and `yHearingRangeM` of the two kinds.
const HEARS: Vec2 = Vec2::new(0.66, 1.0);
const ACID_EGG_HEARS: Vec2 = Vec2::new(0.4, 0.3);
/// A blast this near opens it at once.
const BLAST_REACH: Vec2 = Vec2::splat(64.0);

/// `shakeTime` after `StartFalling` of a disturbed egg.
const SHAKE_TIME: f32 = 0.35;
const GRAVITY: f32 = 1000.0;
const MAX_FALL: f32 = 1200.0;
/// `yI` of an egg that rolls over an edge.
const ROLLED_OFF: f32 = 100.0;
/// `bounceThreshold`.
const FREES_ALIEN: f32 = 200.0;
const CRUSHES: f32 = 40.0;
/// `forceRequiredToRoll`.
const PUSH_TIME: f32 = 0.1;

enum Motion {
    /// It is a block of the level.
    Rest,
    Shake(f32),
    /// Speed downwards.
    Fall(f32),
    /// Already in its next cell: the side it goes to, its angle in degrees up to
    /// 90, and their change.
    Roll {
        dir: f32,
        angle: f32,
        speed: f32,
    },
}

/// `AlienEggListener`.
enum Ear {
    Listens,
    Waits(f32),
    Deaf,
}

/// `RunAnimation`.
struct Opening {
    /// `warningLoops`.
    loops: u32,
    frame_time: f32,
    time: f32,
    /// Frames since the start, those of the pulses too.
    step: u32,
}

impl Opening {
    fn frame(&self) -> u32 {
        let warns = self.loops * PULSE_FRAMES;
        match self.step.checked_sub(warns) {
            Some(frame) => frame,
            None => self.step % PULSE_FRAMES,
        }
    }
}

#[derive(Component)]
pub struct Egg {
    raw: u8,
    cell: (usize, usize),
    /// Its middle, without the shaking.
    at: Vec2,
    /// Quarter turns to the left. 2: it hangs.
    turns: i32,
    hp: i32,
    /// `belowBlock` in the last frame.
    stood: bool,
    motion: Motion,
    ear: Ear,
    /// `randomPulseTimer`.
    calm: f32,
    /// Time since the start of a pulse.
    pulse: Option<f32>,
    opening: Option<Opening>,
    /// Its alien is out, and nothing can touch the shell.
    hatched: bool,
    push: f32,
}

/// The bottom of a common egg, which stays on the block at `holder`.
#[derive(Component)]
pub struct EggBase {
    holder: (i32, i32),
}

/// `AlienEggExplosive.SetEggRotation`: quarter turns to the left.
pub fn upright(grid: &TerrainGrid, x: usize, y: usize) -> i32 {
    let near = |dx, dy| grid.raw(x as i32 + dx, y as i32 + dy);
    let [above, below, left, right] = [(0, 1), (0, -1), (-1, 0), (1, 0)].map(|(x, y)| near(x, y));
    let holds = |raw: u8| raw != 0 && raw != EGG;
    if above != 0 && below != 0 && right == 0 && left != 0 {
        -1
    } else if above != 0 && below != 0 && left == 0 && right != 0 {
        1
    } else if holds(below) {
        0
    } else if holds(above) {
        2
    } else if holds(right) {
        1
    } else if holds(left) {
        -1
    } else {
        0
    }
}

fn frame_rect(frame: u32, top: f32) -> Rect {
    let corner = Vec2::new(4.0 + SHEET_CELL * frame as f32, top);
    Rect::from_corners(corner, corner + SIZE)
}

/// Puts an [`Egg`] on every such block of the level.
pub fn spawn_eggs(commands: &mut Commands, sprites: &DoodadSprites, grid: &TerrainGrid) {
    for (y, row) in grid.cells.iter().enumerate() {
        for (x, &raw) in row.iter().enumerate() {
            if raw != EGG && raw != ACID_EGG {
                continue;
            }
            let turns = upright(grid, x, y);
            let at = Vec2::new(x as f32, y as f32) * TILE;
            let z = Z_EGG + x as f32 * 0.01 + y as f32 * 0.0001;
            let look = |frame| Sprite {
                image: if raw == EGG {
                    sprites.egg.clone()
                } else {
                    sprites.acid_egg.clone()
                },
                rect: Some(frame_rect(frame, 0.0)),
                custom_size: Some(SIZE),
                ..default()
            };
            let place =
                |z| Transform::from_translation(at.extend(z)).with_rotation(quarter_turns(turns));
            let egg = Egg {
                raw,
                cell: (x, y),
                at,
                turns,
                hp: grid.health_of(raw),
                stood: grid.is_solid(x as i32, y as i32 - 1),
                motion: Motion::Rest,
                ear: Ear::Listens,
                calm: 2.0 + (chance(at.x + 3.0 * at.y) * 4.0).floor(),
                pulse: None,
                opening: None,
                hatched: false,
                push: 0.0,
            };
            commands.spawn((egg, look(0), ANCHOR, place(z)));
            if raw == EGG {
                let root = Vec2::from_angle(turns as f32 * std::f32::consts::FRAC_PI_2)
                    .rotate(Vec2::NEG_Y);
                let holder = (
                    x as i32 + root.x.round() as i32,
                    y as i32 + root.y.round() as i32,
                );
                commands.spawn((
                    EggBase { holder },
                    look(BASE_FRAME),
                    ANCHOR,
                    place(z - 0.001),
                ));
            }
        }
    }
}

impl Egg {
    fn kind(&self) -> MookKind {
        if self.raw == EGG {
            MookKind::AlienFaceHugger
        } else {
            MookKind::AlienMelter
        }
    }

    /// `OpenEgg`.
    fn open(&mut self, rng: &mut u32) {
        if self.opening.is_none() {
            self.pulse = None;
            self.opening = Some(Opening {
                loops: 3 + (next_unit(rng) * 3.0) as u32,
                frame_time: 0.05 + 0.05 * next_unit(rng),
                time: 0.0,
                step: 0,
            });
        }
    }

    /// `FallingBlock.Disturb`: only an egg without a block below it falls.
    fn disturb(&mut self, grid: &TerrainGrid) {
        let (x, y) = (self.cell.0 as i32, self.cell.1 as i32);
        if matches!(self.motion, Motion::Rest) && !grid.is_solid(x, y - 1) {
            self.motion = Motion::Shake(SHAKE_TIME);
        }
    }

    /// Its block is no longer one of the level.
    fn leave_grid(&self, grid: &mut TerrainGrid, fb: &mut PlayerFeedback) {
        let (x, y) = self.cell;
        grid.cells[y][x] = 0;
        grid.lit_barrels.remove(&self.cell);
        if let Some(health) = fb.terrain_hp.as_deref_mut() {
            health.hp[y][x] = 0;
        }
        if let Some(dirty) = fb.dirty.as_deref_mut() {
            dirty.0 = true;
        }
    }

    /// `LaunchFaceHugger`.
    fn hatch(
        &mut self,
        commands: &mut Commands,
        grid: &TerrainGrid,
        fb: &mut PlayerFeedback,
        sprites: Option<&DoodadSprites>,
        in_place: bool,
        rng: &mut u32,
    ) {
        if std::mem::replace(&mut self.hatched, true) {
            return;
        }
        let vel = match self.turns {
            _ if in_place => Vec2::new(0.0, 10.0),
            1 => Vec2::new(-280.0, 100.0),
            -1 => Vec2::new(280.0, 100.0),
            2 => Vec2::ZERO,
            _ => Vec2::new(200.0 * next_unit(rng) - 100.0, 250.0),
        };
        if let Some(sprites) = sprites {
            let kind = self.kind();
            let mut feet = self.at;
            if grid.is_solid(self.cell.0 as i32, cell_of(feet.y) + 1) {
                feet.y -= kind.half().y;
            }
            let alien = spawn_mook_with_vel(commands, sprites, feet, vel, kind, false, false);
            let mut alien = commands.entity(alien);
            if in_place {
                alien.entry::<Mook>().and_modify(|mut mook| mook.stun = 2.0);
                alien
                    .entry::<MookExtra>()
                    .and_modify(|mut ex| ex.dazed = 2.0);
            } else if kind == MookKind::AlienFaceHugger {
                alien.insert(Leap::launched());
            }
        }
        let drops = VfxEvent::Dots {
            color: SLIME,
            pos: self.at,
            spread: Vec2::splat(8.0),
            force: 140.0,
            vel: vel * 0.5,
            count: 45,
        };
        emit_vfx(&mut fb.vfx, drops);
        emit_sfx(&mut fb.sfx, Sfx::EggOpen);
    }

    /// `Explode`.
    fn burst(&self, commands: &mut Commands, fb: &mut PlayerFeedback) {
        if self.raw == ACID_EGG {
            let blast = BarrelExplosion { variant: BLAST };
            commands.spawn((blast, Transform::from_translation(self.at.extend(0.0))));
            return;
        }
        let gibs = VfxEvent::DoodadGibs {
            doodad: Breakable::Egg,
            pos: self.at,
            force: Vec2::splat(5.0),
            vel: Vec2::ZERO,
        };
        emit_vfx(&mut fb.vfx, gibs);
        let drops = VfxEvent::Dots {
            color: SLIME,
            pos: self.at + Vec2::new(0.0, 6.0),
            spread: Vec2::splat(5.0),
            force: 120.0,
            vel: Vec2::ZERO,
            count: 100,
        };
        emit_vfx(&mut fb.vfx, drops);
        emit_sfx(&mut fb.sfx, Sfx::EggDeath);
    }

    /// `RunPulse`. True when a drop of slime comes out.
    fn step_pulse(&mut self, dt: f32, fb: &mut PlayerFeedback) -> bool {
        let Some(time) = &mut self.pulse else {
            return false;
        };
        let before = (*time / PULSE_FRAME_TIME) as u32;
        *time += dt;
        let frame = (*time / PULSE_FRAME_TIME) as u32;
        if frame >= PULSE_FRAMES {
            self.pulse = None;
        }
        if frame == before {
            return false;
        }
        if frame == 1 {
            emit_sfx(&mut fb.sfx, Sfx::EggPulse);
        }
        frame == PULSE_FRAMES - 1 && self.turns == 2 && self.raw == ACID_EGG
    }

    /// Starts the pulses of a calm egg. One that hangs waits for a hero below.
    fn rest(&mut self, dt: f32, grid: &TerrainGrid, hero: Option<Vec2>, rng: &mut u32) {
        if self.pulse.is_some() {
            return;
        }
        self.calm -= dt;
        if self.calm > 0.0 {
            return;
        }
        if self.turns != 2 {
            self.pulse = Some(0.0);
            self.calm += 10.0 + 20.0 * next_unit(rng);
            return;
        }
        self.calm += LOOK_PAUSE;
        let below = self.at - Vec2::new(0.0, 48.0);
        let from = self.at - Vec2::new(0.0, TILE * 0.5 + 1.0);
        let sees = |hero: Vec2| {
            let way = hero + Vec2::new(0.0, 8.0) - from;
            (hero - below).abs().cmple(DRIP_REACH).all()
                && raycast_solid_terrain(grid, from, way, way.length()).is_none()
        };
        if hero.is_some_and(sees) {
            self.pulse = Some(0.0);
            self.calm += 0.5;
        }
    }

    /// Whether somebody with this half width stands on it.
    fn carries(&self, feet: Vec2, half_width: f32) -> bool {
        let gap = feet - self.at;
        (gap.y - TILE * 0.5).abs() < 1.0 && gap.x.abs() < TILE * 0.5 + half_width
    }

    fn sheet_rect(&self, grid: &TerrainGrid) -> Rect {
        let Some(opening) = &self.opening else {
            let time = self.pulse.unwrap_or(0.0);
            return frame_rect((time / PULSE_FRAME_TIME) as u32, 0.0);
        };
        let (x, y) = (self.cell.0 as i32, self.cell.1 as i32);
        let lies = self.turns.abs() == 1 && grid.is_solid(x, y - 1);
        let top = if lies { LYING_ROW } else { 0.0 };
        frame_rect(opening.frame().min(GONE_AT), top)
    }
}

/// `AlienEggExplosive.Update`, `FallingBlock.Update` and `FallingBlock.Push`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_eggs(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut noises: Noises,
    sprites: Option<Res<DoodadSprites>>,
    inputs: Inputs,
    heroes: Query<(
        Option<&PlayerSlot>,
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform), Without<Player>>,
    mut eggs: Query<
        (Entity, &mut Egg, &mut Transform, &mut Sprite),
        (
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
            Without<EnemyBullet>,
        ),
    >,
    bases: Query<(Entity, &EggBase)>,
    mut rng: Local<u32>,
) {
    let mut noises = noises.listen(&fb);
    noises.retain(|noise| !noise.is_cry);
    for (_, mut egg, ..) in eggs.iter_mut().filter(|_| !noises.is_empty()) {
        egg.hear(&noises, &mut rng);
    }
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let sprites = sprites.as_deref();
    let heroes: Vec<(bool, Vec2, f32)> = heroes
        .iter()
        .filter(|(.., intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
        })
        .map(|(slot, player, tf, ..)| {
            let walks = inputs.of(slot_of(slot)).move_x;
            (player.grounded, feet_of(tf, SPRITE_OFFSET_Y), walks)
        })
        .collect();
    for (entity, mut egg, mut tf, mut sprite) in &mut eggs {
        let egg_pos = tf.translation.truncate();
        let hero_feet = nearest(heroes.iter().map(|hero| hero.1), egg_pos);
        let egg = &mut *egg;
        let (x, y) = egg.cell;
        let is_block = !egg.hatched && !matches!(egg.motion, Motion::Fall(_));
        if is_block {
            if grid.cells[y][x] != egg.raw {
                // `update_lit_barrels` has set an explosive one off.
                if egg.raw == EGG {
                    egg.burst(&mut commands, &mut fb);
                }
                commands.entity(entity).try_despawn();
                continue;
            }
            let hp = fb.terrain_hp.as_deref().map_or(egg.hp, |hp| hp.hp[y][x]);
            let stands = grid.is_solid(x as i32, y as i32 - 1);
            let is_lit = grid.lit_barrels.contains_key(&egg.cell);
            if hp < egg.hp || is_lit || egg.stood && !stands {
                egg.disturb(&grid);
            }
            (egg.hp, egg.stood) = (hp, stands);
            if let Ear::Waits(left) = &mut egg.ear {
                *left -= dt;
                if *left <= 0.0 {
                    egg.ear = Ear::Deaf;
                    egg.open(&mut rng);
                }
            }

            let is_carrying = (heroes.iter())
                .any(|&(on_ground, feet, _)| on_ground && egg.carries(feet, TERRAIN_HALF.x))
                || mooks.iter().any(|(_, mook, ex, tf)| {
                    let feet = feet_of(tf, ex.kind.frame_dims().2);
                    mook.alive && mook.grounded && egg.carries(feet, MOOK_HALF.x)
                });
            if is_carrying {
                egg.open(&mut rng);
            }
            let push = heroes.iter().find_map(|&(on_ground, feet, walks)| {
                let side = walks.signum();
                let hand = feet + Vec2::new(side * (TERRAIN_HALF.x + 3.0), 8.0);
                let pushes = on_ground
                    && walks.abs() > 0.1
                    && (cell_of(hand.x), cell_of(hand.y)) == (x as i32, y as i32);
                pushes.then_some(side)
            });
            egg.push = if push.is_some() { egg.push + dt } else { 0.0 };
            if egg.push >= PUSH_TIME
                && let Some(side) = push
            {
                egg.roll(side, &mut grid, &mut fb);
            }
        }

        if egg.opening.is_some() {
            if egg.step_opening(dt, &mut fb).is_break() {
                let gibs = VfxEvent::DoodadGibs {
                    doodad: Breakable::OpenEgg(egg.turns),
                    pos: egg.at,
                    force: Vec2::splat(10.0),
                    vel: Vec2::ZERO,
                };
                emit_vfx(&mut fb.vfx, gibs);
                commands.entity(entity).try_despawn();
                continue;
            }
            let frame = egg.opening.as_ref().map_or(0, Opening::frame);
            if frame >= HATCHES_AT && !egg.hatched && egg.is_past_warning() {
                if is_block {
                    egg.leave_grid(&mut grid, &mut fb);
                }
                egg.hatch(&mut commands, &grid, &mut fb, sprites, false, &mut rng);
            }
        } else {
            egg.rest(dt, &grid, hero_feet, &mut rng);
            if egg.step_pulse(dt, &mut fb) {
                let at = egg.at - Vec2::new(0.0, TILE * 0.5 + 2.0);
                Vomit::drip(&mut commands, sprites, at);
                emit_sfx(&mut fb.sfx, Sfx::EggDrip);
            }
        }

        let mut lean = 0.0;
        let mut middle = egg.at;
        match &mut egg.motion {
            Motion::Rest => {}
            Motion::Shake(left) => {
                *left -= dt;
                if *left > 0.15 {
                    middle.x += (60.0 * (SHAKE_TIME - *left)).sin();
                }
                if *left <= 0.0 {
                    egg.motion = Motion::Fall(0.0);
                    if !egg.hatched {
                        egg.leave_grid(&mut grid, &mut fb);
                    }
                }
            }
            Motion::Roll { dir, angle, speed } => {
                *angle += *speed * dt;
                *speed += if 90.0 - *angle > 55.0 { 120.0 } else { 1200.0 } * dt;
                let (dir, angle) = (*dir, *angle);
                if angle >= 90.0 {
                    egg.motion = Motion::Rest;
                    egg.open(&mut rng);
                    if !grid.is_solid(x as i32, y as i32 - 1) {
                        egg.leave_grid(&mut grid, &mut fb);
                        egg.motion = Motion::Fall(ROLLED_OFF);
                    }
                } else {
                    // The turn is that of the end.
                    lean = dir * (90.0 - angle).to_radians();
                    let edge = egg.at - Vec2::splat(TILE * 0.5) * Vec2::new(dir, 1.0);
                    middle = edge + Vec2::from_angle(lean).rotate(egg.at - edge);
                }
            }
            Motion::Fall(speed) => {
                let strikes = *speed > CRUSHES;
                *speed = (*speed + GRAVITY * dt).min(MAX_FALL);
                let speed = *speed;
                let low = egg.at.y - TILE * 0.5 - speed * dt;
                let row = cell_of(low);
                let lands = grid.is_solid(x as i32, row);
                egg.at.y = if lands {
                    (row + 1) as f32 * TILE
                } else {
                    egg.at.y - speed * dt
                };
                middle = egg.at;
                let mut bursts = lands;
                if strikes && !egg.hatched {
                    let under = egg.at - Vec2::new(0.0, 12.0);
                    let force = Vec2::new(0.0, -speed);
                    for (mook, mut state, mut ex, tf) in &mut mooks {
                        let (size, feet) =
                            (ex.kind.unit_size(), feet_of(tf, ex.kind.frame_dims().2));
                        if state.alive && unit_in_reach(under, Vec2::splat(6.0), feet, size) {
                            let victim = (mook, &mut *state, &mut *ex, tf);
                            batter_mook(
                                &mut commands,
                                &mut fb,
                                &mut enemy_booms,
                                sprites,
                                victim,
                                20,
                                force,
                            );
                            bursts = true;
                        }
                    }
                    let head = egg.at - Vec2::new(0.0, 8.0);
                    let size = MookKind::Regular.unit_size();
                    bursts |= hero_feet
                        .is_some_and(|feet| unit_in_reach(head, Vec2::splat(6.0), feet, size));
                }
                if bursts {
                    if lands && speed > FREES_ALIEN && !egg.hatched {
                        egg.hatch(&mut commands, &grid, &mut fb, sprites, true, &mut rng);
                    }
                    egg.burst(&mut commands, &mut fb);
                }
                if bursts || egg.at.y < -140.0 {
                    commands.entity(entity).try_despawn();
                    continue;
                }
            }
        }

        let rect = egg.sheet_rect(&grid);
        if sprite.rect != Some(rect) {
            sprite.rect = Some(rect);
        }
        if let Some(sprites) = sprites.filter(|_| egg.raw == ACID_EGG) {
            let left = grid.lit_barrels.get(&egg.cell);
            let changes = left.map_or(0, |left| ((FUSE_TIME - left) / FLASH_TIME) as u32);
            let sheet = if changes > 0 && changes.is_multiple_of(2) {
                &sprites.acid_egg_warning
            } else {
                &sprites.acid_egg
            };
            if sprite.image != *sheet {
                sprite.image = sheet.clone();
            }
        }
        let place = Transform::from_translation(middle.extend(tf.translation.z))
            .with_rotation(quarter_turns(egg.turns) * Quat::from_rotation_z(lean));
        tf.set_if_neq(place);
    }
    if grid.is_changed() {
        for (entity, base) in &bases {
            if !grid.is_solid(base.holder.0, base.holder.1) {
                commands.entity(entity).try_despawn();
            }
        }
    }
}

impl Egg {
    /// `AlienEggListener.Disturb`.
    fn hear(&mut self, noises: &[Noise], rng: &mut u32) {
        let hears = if self.raw == EGG {
            HEARS
        } else {
            ACID_EGG_HEARS
        };
        for noise in noises {
            let gap = (noise.at - self.at).abs();
            if noise.is_blast && gap.cmple(BLAST_REACH).all() {
                self.open(rng);
            }
            if matches!(self.ear, Ear::Listens) && gap.cmple(hears * noise.range).all() {
                self.ear = if next_unit(rng) > 0.66 {
                    self.open(rng);
                    Ear::Deaf
                } else {
                    Ear::Waits(0.8 + 3.2 * next_unit(rng))
                };
            }
        }
    }

    /// `FallingBlock.Push`: it goes over into the next cell.
    fn roll(&mut self, dir: f32, grid: &mut TerrainGrid, fb: &mut PlayerFeedback) {
        self.push = 0.0;
        let (x, y) = self.cell;
        let Some(next) = x.checked_add_signed(dir as isize) else {
            return;
        };
        let is_stuck = self.opening.is_some() && self.turns != 0;
        if is_stuck
            || !matches!(self.motion, Motion::Rest)
            || next >= grid.width
            || grid.is_solid(next as i32, y as i32)
        {
            return;
        }
        let fuse = grid.lit_barrels.get(&self.cell).copied();
        self.leave_grid(grid, fb);
        self.cell = (next, y);
        self.at.x += dir * TILE;
        self.stood = grid.is_solid(next as i32, y as i32 - 1);
        self.turns = (self.turns - dir as i32 + 1).rem_euclid(4) - 1;
        grid.cells[y][next] = self.raw;
        if let Some(fuse) = fuse {
            grid.lit_barrels.insert(self.cell, fuse);
        }
        if let Some(health) = fb.terrain_hp.as_deref_mut() {
            health.hp[y][next] = self.hp;
        }
        self.motion = Motion::Roll {
            dir,
            angle: 0.0,
            speed: 420.0,
        };
    }

    fn is_past_warning(&self) -> bool {
        self.opening
            .as_ref()
            .is_some_and(|o| o.step >= o.loops * PULSE_FRAMES)
    }

    /// Breaks off after the last frame.
    fn step_opening(&mut self, dt: f32, fb: &mut PlayerFeedback) -> ControlFlow<()> {
        let Some(opening) = &mut self.opening else {
            return ControlFlow::Continue(());
        };
        opening.time += dt;
        while opening.time >= opening.frame_time {
            opening.time -= opening.frame_time;
            opening.step += 1;
            let warns = opening.step <= opening.loops * PULSE_FRAMES;
            if warns && opening.step.is_multiple_of(PULSE_FRAMES) {
                emit_sfx(&mut fb.sfx, Sfx::EggWarn);
            }
        }
        if self.is_past_warning() && self.opening.as_ref().is_some_and(|o| o.frame() >= GONE_AT) {
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    }
}
