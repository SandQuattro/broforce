//! Slime that covers blocks and eats into them (`EffectsController.CreateSlimeCover`,
//! `Map.AddSlime`, `SlimeGroundCover`).

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{EnemyClock, MookCorpse, MookKind};
use crate::hanging::{cell_of, is_frozen};
use crate::level::LevelData;
use crate::parallax::TILE;
use crate::player::bros::seth_brondle::{SlimeEnv, slime_damage_cell};
use crate::stains::{Side, cast, is_open};
use crate::terrain::{
    PendingBlockCollapse, PendingBridgeCollapse, TerrainDirty, TerrainGrid, TerrainHealth,
};
use crate::vfx::{SLIME, VfxEvent, VfxSprites, emit_vfx, next_unit};

/// Before the units and behind the shots.
const Z_SLIME: f32 = -88.0;
const MAX_AGE: f32 = 2.0;
/// More than this does not wait for the end.
const TOO_MUCH: i32 = 15;
const COVER_FRAMES: f32 = 56.0;
const COVER_FRAME_TIME: f32 = 0.0334;
const BITE_SIZE: Vec2 = Vec2::new(16.0, 8.0);
const BITE_FRAME_TIME: f32 = 0.5;
/// `deathFrame` 3 of the brute.
const BRUTE_BLEEDS: f32 = 0.135;

/// `EffectsController.CreateSlimeCover`: covers the blocks around and is gone.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SlimeSpill {
    pub radius: f32,
    pub damage: i32,
    /// `onlyDownward`.
    pub is_downward: bool,
}

/// `SlimeGroundCover`: slime on one side of a block.
#[derive(Component)]
pub struct SlimeCover {
    pub cell: (i32, i32),
    pub side: Side,
    pub damage: i32,
    /// The block that it is on.
    raw: u8,
    /// `slimeTimer`.
    age: f32,
    bubble: f32,
    /// `AnimatedTexture`.
    time: f32,
}

/// `AcidEatingIn`: the trails that grow into the block, and their time.
#[derive(Component)]
pub struct Bite(f32);

/// A corpse that has spilled its slime.
#[derive(Component)]
pub struct Bled;

impl SlimeSpill {
    pub fn new(radius: f32, damage: i32) -> Self {
        Self {
            radius,
            damage,
            is_downward: false,
        }
    }

    pub fn at(self, pos: Vec2) -> (Self, Transform) {
        (self, Transform::from_translation(pos.extend(0.0)))
    }
}

impl SlimeCover {
    /// `SlimeGroundCover.AddSlime`.
    fn add(&mut self, damage: i32, rng: &mut u32) {
        self.damage += damage;
        self.age = if self.damage > TOO_MUCH && damage <= TOO_MUCH {
            f32::INFINITY
        } else {
            -next_unit(rng)
        };
    }

    fn middle(&self) -> Vec2 {
        Vec2::new(self.cell.0 as f32, self.cell.1 as f32) * TILE
    }

    fn rect(&self) -> Rect {
        let frame = (self.time / COVER_FRAME_TIME).floor() % COVER_FRAMES;
        let corner = Vec2::new(frame * TILE, 0.0);
        Rect::from_corners(corner, corner + TILE)
    }
}

/// `SlimeDrop.MakeEffects` without its sound.
pub fn burst_drop(
    commands: &mut Commands,
    vfx: Option<&mut Messages<VfxEvent>>,
    pos: Vec2,
    damage: i32,
) {
    commands.spawn(SlimeSpill::new(16.0, damage).at(pos));
    if let Some(vfx) = vfx {
        // `EffectsController.CreateSlimeExplosionSmall`.
        vfx.write(VfxEvent::SlimePop { pos });
        vfx.write(VfxEvent::Dots {
            color: SLIME,
            pos,
            spread: Vec2::ZERO,
            force: 120.0,
            vel: Vec2::new(0.0, 120.0),
            count: 3,
        });
    }
}

/// `AlienXenomorph.Death` and `AlienBrute.AnimateActualDeath`.
pub fn bleed_slime(
    mut commands: Commands,
    bodies: Query<(Entity, &MookCorpse, &Transform, &Sprite), Without<Bled>>,
) {
    for (entity, body, tf, sprite) in &bodies {
        let (at, spill) = match body.kind {
            MookKind::AlienXenomorph => {
                let at = Vec2::new(body.blow.x * 0.1, 2.0);
                (at, SlimeSpill::new(24.0, 15))
            }
            MookKind::AlienBrute if body.grounded && body.time >= BRUTE_BLEEDS => {
                let spill = SlimeSpill {
                    radius: 17.0,
                    damage: 12,
                    is_downward: true,
                };
                let ahead = if sprite.flip_x { -8.0 } else { 8.0 };
                (Vec2::new(ahead, 4.0), spill)
            }
            _ => continue,
        };
        commands.entity(entity).insert(Bled);
        commands.spawn(spill.at(body.feet(tf) + at));
    }
}

/// `EffectsController.CreateSlimeCover` and `Map.AddSlime`.
pub fn spill_slime(
    mut commands: Commands,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<VfxSprites>>,
    spills: Query<(Entity, &SlimeSpill, &Transform)>,
    mut covers: Query<&mut SlimeCover>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut rng: Local<u32>,
) {
    if spills.is_empty() {
        return;
    }
    let mut old: HashMap<_, _> = covers.iter_mut().map(|c| ((c.cell, c.side), c)).collect();
    let mut new = HashMap::<_, SlimeCover>::new();
    for (entity, spill, tf) in &spills {
        commands.entity(entity).try_despawn();
        let at = tf.translation.truncate();
        let up = if spill.is_downward { 0.0 } else { spill.radius };
        let cols = cell_of(at.x - spill.radius)..=cell_of(at.x + spill.radius);
        let rows = cell_of(at.y - spill.radius)..=cell_of(at.y + up);
        for cell in cols.flat_map(|col| rows.clone().map(move |row| (col, row))) {
            let way = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE - at;
            let ray = way.normalize_or_zero() * spill.radius;
            let Some((_, side)) = cast(&grid, at, ray) else {
                continue;
            };
            let key = (cell, side);
            if let Some(cover) = old.get_mut(&key) {
                cover.add(spill.damage, &mut rng);
            } else if let Some(cover) = new.get_mut(&key) {
                cover.add(spill.damage, &mut rng);
            } else if is_open(&grid, cell, side) {
                emit_sfx(&mut sfx, Sfx::SlimeSizzle);
                let cover = SlimeCover {
                    cell,
                    side,
                    damage: spill.damage,
                    raw: grid.raw(cell.0, cell.1),
                    age: next_unit(&mut rng),
                    bubble: 0.0,
                    time: next_unit(&mut rng) * COVER_FRAMES * COVER_FRAME_TIME,
                };
                new.insert(key, cover);
            }
        }
    }
    for (((col, row), side), cover) in new {
        let (look, turn) = match side {
            Side::Top => (0, 0.0),
            Side::Left => (1, FRAC_PI_2),
            Side::Bottom => (1, PI),
            Side::Right => (1, -FRAC_PI_2),
        };
        let place = (row as usize * grid.width + col as usize) * 4 + side as usize;
        let turn = Quat::from_rotation_z(turn);
        let middle = cover.middle().extend(Z_SLIME + place as f32 * 2e-5);
        // `SpriteSM.offset`.
        let tf = Transform::from_translation(middle + turn * Vec3::Y * TILE).with_rotation(turn);
        let picture = |image: Option<&Handle<Image>>, rect| Sprite {
            image: image.cloned().unwrap_or_default(),
            rect: Some(rect),
            ..default()
        };
        let sprites = sprites.as_deref();
        let sprite = picture(sprites.map(|s| &s.slime_covers[look]), cover.rect());
        let bite = Rect::from_corners(Vec2::ZERO, BITE_SIZE);
        let bite = picture(sprites.map(|s| &s.slime_bite), bite);
        // The upper half of the block.
        let inside = Transform::from_xyz(0.0, -12.0, 1e-5);
        commands.spawn((cover, sprite, tf, children![(Bite(0.0), bite, inside)]));
    }
}

/// `SlimeGroundCover.Update` and `Death`.
#[allow(clippy::too_many_arguments)]
pub fn eat_blocks(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    level: Option<Res<LevelData>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: Option<ResMut<TerrainDirty>>,
    mut bridges: Option<ResMut<PendingBridgeCollapse>>,
    mut collapses: Option<ResMut<PendingBlockCollapse>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut covers: Query<(Entity, &mut SlimeCover, &mut Sprite), Without<Bite>>,
    mut bites: Query<(&mut Bite, &mut Sprite)>,
    mut rng: Local<u32>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (mut bite, mut sprite) in &mut bites {
        bite.0 += dt;
        let frame = (bite.0 / BITE_FRAME_TIME).floor().min(7.0);
        let corner = Vec2::new(frame * BITE_SIZE.x, 0.0);
        sprite.rect = Some(Rect::from_corners(corner, corner + BITE_SIZE));
    }
    for (entity, mut cover, mut sprite) in &mut covers {
        let (col, row) = cover.cell;
        if grid.raw(col, row) != cover.raw {
            commands.entity(entity).try_despawn();
            continue;
        }
        cover.age += dt;
        cover.time += dt;
        cover.bubble += dt;
        sprite.rect = Some(cover.rect());
        // `EffectsController.CreateSlimeParticles`.
        let dots = |height: f32, force, count| VfxEvent::Dots {
            color: SLIME,
            pos: cover.middle() + Vec2::new(0.0, height),
            spread: Vec2::ZERO,
            force,
            vel: Vec2::new(0.0, 60.0),
            count,
        };
        let is_over = cover.age > MAX_AGE
            || (cover.age > 0.33 && cover.damage > TOO_MUCH)
            || cover.damage > 2 * TOO_MUCH;
        if is_over {
            emit_vfx(&mut vfx, dots(4.0, 30.0, 2));
            commands.entity(entity).try_despawn();
            let mut env = SlimeEnv {
                commands: &mut commands,
                grid: &mut grid,
                terrain_hp: terrain_hp.as_deref_mut(),
                dirty: dirty.as_deref_mut(),
                bridges: bridges.as_deref_mut(),
                collapses: collapses.as_deref_mut(),
                level: level.as_deref(),
                sfx: sfx.as_deref_mut(),
                vfx: vfx.as_deref_mut(),
            };
            let (at, damage) = (cover.middle(), cover.damage);
            slime_damage_cell(&mut env, col as usize, row as usize, at, damage);
        } else if cover.bubble > 0.0667 {
            let count = 1 + u8::from(next_unit(&mut rng) > 0.5);
            emit_vfx(&mut vfx, dots(2.0, 10.0, count));
            cover.bubble -= 0.133 + 0.5 * next_unit(&mut rng);
        }
    }
}
