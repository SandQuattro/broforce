//! Blocks of skulls: they crumble under the feet and take the ones around with them
//! (`SandBlock`, `SkullsBlock`).

use std::collections::BTreeMap;

use bevy::prelude::*;

use crate::assets::decor_prefabs::Bits;
use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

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
