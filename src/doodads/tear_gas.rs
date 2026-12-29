//! `GrenadeTearGas`: the gas of Double Bro Seven, and the enemies who choke on it.

use bevy::prelude::*;

use super::feet_of;
use super::mook_kinds::MookKind;
use super::mook_mind::Nature;
use super::mooks::{Mook, MookExtra, unit_in_reach};
use super::reflexes::Pose;
use crate::audio::{Sfx, emit_sfx};
use crate::decor::{Cell, center};
use crate::flame_worm::enemy_step;
use crate::flood::{Flood, Spread};
use crate::parallax::TILE;
use crate::player::PlayerFeedback;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

/// `tearGasTime`.
const TIME: f32 = 4.0;
/// The range of `Map.TearGasUnits`.
const REACH: f32 = 18.0;
/// `foregroundSpawnRate` and `backgroundSpawnRate`.
const FRONT_RATE: f32 = 0.7;
const BACK_RATE: f32 = 0.11;
const FRAME_TIME: f32 = 0.033;

fn cell_at(pos: Vec2) -> Cell {
    let cell = (pos / TILE).round();
    (cell.x as i32, cell.y as i32)
}

/// `TearGasExplosion`.
#[derive(Component)]
pub struct GasCloud(Flood);

impl GasCloud {
    pub fn from(pos: Vec2) -> Self {
        let spread = Spread {
            cells: 12,
            step: 0.1,
            needs_ground: true,
        };
        Self(Flood::from(cell_at(pos), spread))
    }
}

/// `TearGasSpawner`: a cell that smokes.
#[derive(Component)]
pub struct GasVent {
    pub at: Vec2,
    left: f32,
    front: f32,
    back: f32,
}

impl GasVent {
    fn over(cell: Cell, roll: f32) -> Self {
        Self {
            at: center(cell) - Vec2::Y * 4.0,
            left: 3.1,
            front: FRONT_RATE * (0.75 - 0.5 * roll),
            back: FRONT_RATE,
        }
    }
}

/// The tag of the blow of a grenade that falls on an enemy.
pub const GAS_GRENADE: &str = "gas_grenade";

/// `GrenadeTearGas.MakeEffects`.
pub(crate) fn burst_gas(
    commands: &mut Commands,
    pos: Vec2,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    commands.spawn((GasCloud::from(pos + Vec2::Y), Transform::default()));
    let pos = center(cell_at(pos));
    emit_vfx(
        vfx,
        VfxEvent::TearGas {
            pos,
            in_front: true,
        },
    );
    emit_sfx(sfx, Sfx::TearGasBurst);
}

/// `tearGasChoking`: the frame, and how long it stays.
#[derive(Clone, Copy, Debug)]
pub struct Choke {
    frame: usize,
    left: f32,
}

impl Choke {
    fn new(roll: f32) -> Self {
        Self {
            frame: 0,
            left: 0.5 + roll,
        }
    }

    /// `AnimateActualIdleFrames`. Whether he coughs now.
    fn run(&mut self, roll: &mut impl FnMut() -> f32, dt: f32) -> bool {
        self.left -= dt;
        if self.left > 0.0 {
            return false;
        }
        self.frame = (self.frame + 1) % 9;
        self.left += if self.frame == 0 {
            0.5 + roll()
        } else {
            FRAME_TIME
        };
        self.frame == 4
    }

    pub(super) fn pose(&self) -> Pose {
        Pose {
            cell: (15 + self.frame, 10),
            frame_time: FRAME_TIME,
            hides_gun: true,
        }
    }
}

/// `canBeTearGased` of the prefabs.
fn has_weak_lungs(kind: MookKind) -> bool {
    matches!(
        kind,
        MookKind::Regular
            | MookKind::Jetpack
            | MookKind::Skinless
            | MookKind::Undead
            | MookKind::Warlock
    )
}

/// `Mook.TearGas`.
fn gas(mook: &mut Mook, ex: &mut MookExtra, roll: f32, seed: f32) {
    mook.vel.x = 0.0;
    mook.stun = mook.stun.max(TIME);
    ex.dazed = TIME;
    ex.choke.get_or_insert(Choke::new(roll));
    if let Some(nature) = Nature::of(ex.kind, false) {
        ex.mind.blind(&nature, seed);
    }
}

/// `TearGasExplosion`, `TearGasSpawner`, and those who choke.
#[allow(clippy::too_many_arguments)]
pub fn run_tear_gas(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut rng: Local<u32>,
    mut clouds: Query<(Entity, &mut GasCloud)>,
    mut vents: Query<(Entity, &mut GasVent)>,
    mut mooks: Query<(&mut Mook, &mut MookExtra, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let mut roll = || next_unit(&mut rng);
    for (entity, mut vent) in &mut vents {
        vent.left -= dt;
        vent.front += dt;
        vent.back += dt;
        let vent = &mut *vent;
        for (in_front, clock, rate) in [
            (true, &mut vent.front, FRONT_RATE),
            (false, &mut vent.back, BACK_RATE),
        ] {
            if *clock > rate {
                *clock -= rate * (0.75 + 0.5 * roll());
                let way = Vec2::new(roll(), roll()) * 2.0 - 1.0;
                let pos = vent.at + way * Vec2::new(8.0, 4.0);
                emit_vfx(&mut fb.vfx, VfxEvent::TearGas { pos, in_front });
            }
        }
        if vent.left <= 0.0 {
            commands.entity(entity).try_despawn();
        }
    }
    for (mook, mut ex, _) in &mut mooks {
        // Whoever falls or is under current shows other frames.
        let chokes = mook.alive && mook.grounded && !ex.shock.is_on();
        if let Some(choke) = ex.choke.as_mut().filter(|_| chokes)
            && choke.run(&mut roll, dt)
        {
            emit_sfx(&mut fb.sfx, Sfx::Choke);
        }
    }
    for (entity, mut cloud) in &mut clouds {
        for point in cloud.0.run(&grid, &mut roll, dt) {
            commands.spawn((GasVent::over(point.cell, roll()), Transform::default()));
            emit_sfx(&mut fb.sfx, Sfx::TearGas);
            let at = center(point.cell) - Vec2::Y * TILE * 0.5;
            for (mut mook, mut ex, tf) in &mut mooks {
                let feet = feet_of(tf, ex.kind.frame_dims().2);
                let size = ex.kind.unit_size();
                if mook.alive
                    && has_weak_lungs(ex.kind)
                    && unit_in_reach(at, Vec2::splat(REACH), feet, size)
                {
                    gas(&mut mook, &mut ex, roll(), time.elapsed_secs() + feet.x);
                }
            }
        }
        if cloud.0.is_over() {
            commands.entity(entity).try_despawn();
        }
    }
}
