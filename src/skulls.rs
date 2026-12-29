//! Skulls of Hell: the blocks crumble under the feet and take the ones around with them
//! (`SandBlock`, `SkullsBlock`), and blows throw the skulls off a pile
//! (`DoodadSkullPile`).

use std::collections::BTreeMap;

use bevy::prelude::*;

use crate::assets::decor_prefabs::{Bits, HEAP_SKULL_DEPTH, HeapSkull, SKULL_HEAPS, SKULL_PILE};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::decor::{SHOT_REACH, base, layer, picture};
use crate::doodads::DoodadSprites;
use crate::flame_worm::enemy_step;
use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

type Cell = (usize, usize);

pub const SKULLS: u8 = 44;

/// `collapseDelayTime`: how soon the ones around follow, and how soon if it was a lost
/// neighbour that brought these down.
const DELAY: f32 = 0.05;
const DELAY_BESIDE: f32 = 0.15;
/// `CrumbleBridge(-1)`.
const DELAY_BELOW: f32 = 0.02;
/// `StepOnBlock`.
const DELAY_STEP: f32 = 0.24;

#[derive(Debug, Clone, Default)]
pub struct Skulls {
    /// The disturbed ones: seconds until they break, and their `collapseDelayTime`.
    crumbling: BTreeMap<Cell, (f32, f32)>,
    /// Those that have just been shot, and the damage of the last blow.
    pub shot: Vec<(Cell, i32)>,
}

impl Skulls {
    /// How long the ones around wait for a block that breaks now.
    pub fn delay(&self, cell: Cell) -> f32 {
        self.crumbling.get(&cell).map_or(DELAY, |&(_, after)| after)
    }

    pub fn clear(&mut self, cell: Cell) {
        self.crumbling.remove(&cell);
    }

    pub fn step_on(&mut self, cell: Cell) {
        self.crumbling.entry(cell).or_insert((DELAY_STEP, DELAY));
    }

    /// `CrumbleBridge`.
    pub fn crumble(&mut self, cell: Cell, chance: f32) {
        let delays = if chance <= 0.0 {
            (DELAY_BELOW, DELAY)
        } else {
            (DELAY_BESIDE, DELAY_BESIDE)
        };
        self.crumbling.entry(cell).or_insert(delays);
    }

    /// Those that break in this frame.
    pub fn broken(&mut self, dt: f32) -> Vec<Cell> {
        for (left, _) in self.crumbling.values_mut() {
            *left -= dt;
        }
        let ready = self.crumbling.iter().filter(|(_, (left, _))| *left <= 0.0);
        ready.map(|(&cell, _)| cell).collect()
    }
}

/// `EffectsDestroyed` of a blow with its damage, or `EffectsCollapse`.
pub fn scatter(
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    pos: Vec2,
    blow: Option<i32>,
) {
    let (spread, force, up, skull_force, skull_up) = match blow {
        Some(damage) => {
            let force = (65 + 24 * damage) as f32;
            (5.0, force, 40.0, force, 50.0)
        }
        None => (7.0, 40.0, 0.0, 10.0, 20.0),
    };
    let bits = |bits, force, up| VfxEvent::Bits {
        bits,
        pos,
        spread,
        force,
        vel: Vec2::new(0.0, up),
    };
    emit_vfx(vfx, bits(Bits::Skull, skull_force, skull_up));
    // `CreateBoneParticles`.
    emit_vfx(vfx, bits(Bits::SmallBone, force, up));
    let colors = [(0.51, 0.49, 0.482), (0.384, 0.369, 0.416)];
    for (r, g, b) in colors {
        let dots = VfxEvent::Dots {
            color: Color::srgb(r, g, b),
            pos,
            spread: Vec2::splat(spread),
            force: force * 1.4,
            vel: Vec2::new(0.0, up),
            count: if blow.is_some() { 11 } else { 9 },
        };
        emit_vfx(vfx, dots);
    }
    emit_sfx(sfx, Sfx::SandBreak);
}

/// `PopOffSkull`: the time between two of them, and `skullpPopOffChance`.
const POP_DELAY: f32 = 0.2;
const POP_CHANCE: f32 = 0.5;
/// `gibForce` and 30 more.
const SCATTER: Vec2 = Vec2::new(40.0, 50.0);

/// `DoodadSkullPile`: a heap of bones with skulls on it.
#[derive(Component)]
pub struct SkullHeap {
    at: Vec2,
    /// The blocks that it leans on.
    bases: Vec<(i32, i32)>,
    /// The highest one is the last.
    skulls: Vec<(Entity, &'static HeapSkull, Vec2)>,
    /// The time since the last blow.
    rested: f32,
}

/// `Skull Pile` with its four heaps.
pub fn pile_skulls(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    pos: Vec2,
) {
    let part = |rect, is_mirrored| Sprite {
        image: sprites.decor(SKULL_PILE),
        rect: Some(rect),
        flip_x: is_mirrored,
        ..default()
    };
    for (i, heap) in SKULL_HEAPS.iter().enumerate() {
        let (rect, offset) = picture(&heap.cell, false);
        let at = pos + offset;
        let (col, row) = (cell_of(at.x), cell_of(at.y));
        if grid.is_solid(col, row) {
            continue;
        }
        let mut skulls: Vec<&HeapSkull> = heap.skulls.iter().collect();
        skulls.sort_by(|a, b| a.cell.at[1].total_cmp(&b.cell.at[1]));
        let z = layer(heap.depth) + i as f32 * 1e-4;
        let above = layer(HEAP_SKULL_DEPTH) - z;
        let skulls = skulls.into_iter().enumerate().map(|(n, skull)| {
            let (rect, place) = picture(&skull.cell, false);
            let above = above + (i * 100 + n) as f32 * 1e-4;
            let place = place - offset;
            let look = part(rect, skull.is_mirrored);
            let entity = commands.spawn((look, Transform::from_translation(place.extend(above))));
            (entity.id(), skull, at + place)
        });
        let skulls: Vec<_> = skulls.collect();
        let children: Vec<Entity> = skulls.iter().map(|(entity, ..)| *entity).collect();
        let beside = [(col - 1, row), (col + 1, row)];
        let beside = beside.into_iter().filter(|&(x, y)| grid.is_solid(x, y));
        let pile = SkullHeap {
            at,
            bases: base(grid, (col, row), 3)
                .into_iter()
                .chain(beside)
                .collect(),
            skulls,
            rested: POP_DELAY,
        };
        let place = Transform::from_translation(at.extend(z));
        commands
            .spawn((pile, part(rect, false), place))
            .add_children(&children);
    }
}

pub fn strike_heaps(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut blows: Blows,
    mut heaps: Query<(Entity, &mut SkullHeap)>,
    mut rng: Local<u32>,
) {
    let shells: Vec<Shell> = heaps
        .iter()
        .map(|(_, heap)| Shell {
            center: heap.at,
            half: Vec2::splat(TILE * 0.5 + SHOT_REACH),
            round: 0.0,
        })
        .collect();
    let struck = blows.through(&shells, SHOT_REACH);
    let Some(dt) = enemy_step(&blows.fb, &time) else {
        return;
    };
    let (commands, vfx) = (&mut blows.commands, &mut blows.fb.vfx);
    let mut roll = || next_unit(&mut rng);
    let bone = |pos, vel, roll: f32| VfxEvent::Bit {
        bits: Bits::Bone,
        kind: (roll * Bits::Bone.cells().len() as f32) as usize,
        pos,
        vel,
    };
    let fly = |(_, skull, pos): (Entity, &HeapSkull, Vec2), vel| VfxEvent::Bit {
        bits: Bits::HeapSkull,
        kind: skull.bit,
        pos,
        vel,
    };
    for (i, (entity, mut heap)) in heaps.iter_mut().enumerate() {
        heap.rested += dt;
        let blow = struck.iter().find(|blow| blow.index == i);
        if let Some(blow) = blow.filter(|_| heap.rested > POP_DELAY) {
            heap.rested = 0.0;
            // `gibInheritedVelocity`, `gibRandomVelocity` and `gibUpwardForce`.
            let aside = Vec2::new(roll(), roll()) * 2.0 - 1.0;
            let vel = blow.force * 0.1 + aside * Vec2::new(25.0, 20.0) + Vec2::Y * 70.0;
            emit_vfx(vfx, bone(heap.at, vel * Vec2::new(1.0, 2.0), roll()));
            if roll() < POP_CHANCE
                && let Some(skull) = heap.skulls.pop()
            {
                commands.entity(skull.0).try_despawn();
                emit_vfx(vfx, fly(skull, vel));
            }
        }
        if heap.bases.iter().all(|&(col, row)| grid.is_solid(col, row)) {
            continue;
        }
        // `DropGibs`.
        let from = heap.at - Vec2::Y * TILE;
        for skull in heap.skulls.drain(..) {
            let spread = Vec2::new(roll(), roll()) * 0.4 + 0.8;
            let vel = (skull.2 - from).normalize_or_zero() * spread * SCATTER;
            emit_vfx(vfx, fly(skull, vel));
        }
        for _ in 0..5 {
            let way = Vec2::from_angle(roll() * std::f32::consts::TAU) * roll().sqrt();
            emit_vfx(vfx, bone(heap.at + way * 30.0, way * 8.0, roll()));
        }
        commands.entity(entity).try_despawn();
    }
}
