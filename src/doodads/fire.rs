//! Fire that burns the units.

use bevy::prelude::*;

use super::feet_of;
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra, unit_in_reach};
use super::pulses::disarm_shield;
use crate::audio::{Sfx, emit_sfx};
use crate::block_fires::light_blocks;
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;
use crate::warlock::Lifted;

/// `MapController.BurnUnitsAround`: flames that lick at the enemies around them once.
#[derive(Component, Clone, Copy, Debug)]
pub struct Blaze {
    range: f32,
    damage: i32,
    /// `playerNum` is -1: the soldiers are on the same side.
    is_of_mooks: bool,
    /// `setGroundAlight`.
    lights_blocks: bool,
}

/// `DamageType.Fire` of the shots.
pub fn is_flame(class: &str) -> bool {
    matches!(class, "FlameBullet" | "FlameShotgunProjectile")
}

impl Blaze {
    pub const fn new(range: f32, damage: i32) -> Self {
        Self {
            range,
            damage,
            is_of_mooks: false,
            lights_blocks: false,
        }
    }

    pub const fn of_mooks(range: f32) -> Self {
        Self {
            is_of_mooks: true,
            ..Self::new(range, 1)
        }
    }

    pub const fn lighting_blocks(self) -> Self {
        Self {
            lights_blocks: true,
            ..self
        }
    }

    pub fn at(self, place: Vec2) -> (Self, Transform) {
        (self, Transform::from_translation(place.extend(0.0)))
    }
}

/// `MookRiotShield`: the shield keeps off this much.
const SHIELD_LIMIT: i32 = 35;
/// `burnTime` of a new fire.
const BURN_TIME: f32 = 1.0;
const BURN_TIME_MAX: f32 = 2.0;
/// `Block.RunBurnLogic`.
pub const GROUND_FIRE: Blaze = Blaze::new(12.0, 1);
pub const GROUND_FIRE_RATE: f32 = 0.25;

impl MookExtra {
    /// `Damage` by fire: how much of it he takes at once.
    pub(super) fn gather_heat(&mut self, damage: i32) -> i32 {
        // `canBeSetOnFire`.
        if self.kind == MookKind::HellBigGuy {
            return damage;
        }
        if self.burn_damage > self.hp * 5 {
            return self.burn_damage + damage;
        }
        self.burn_damage += damage;
        0
    }

    /// The same before his shield, which keeps off only what comes from the front, though
    /// the fire counts from every side. `None`: it has kept that off.
    pub(super) fn feel_fire(&mut self, damage: i32, is_in_front: bool) -> Option<i32> {
        self.fire_on_shield += damage;
        let is_covered = self.kind == MookKind::RiotShield
            && self.has_shield
            && self.panic <= 0.0
            && is_in_front;
        let is_kept_off = is_covered && self.fire_on_shield <= SHIELD_LIMIT;
        (!is_kept_off).then(|| self.gather_heat(damage))
    }

    /// He comes out of a burning door or off a wreck: 3 points of fire hit him.
    pub(crate) fn start_on_fire(&mut self) {
        self.gather_heat(3);
        self.burning = BURN_TIME;
    }
}

/// `PanicAI` before the flames that come to `side`, and `burnTime`. `strikes`: they hit
/// him (`Damage`), and do not only lick at him (`BurnInternal`).
pub(super) fn set_alight(
    (mook, ex, center): (&mut Mook, &mut MookExtra, Vec2),
    strikes: bool,
    side: f32,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    // `AlienBruteAI.Panic` and `willPanicWhenOnFire`.
    let is_fearless = ex.kind == MookKind::AlienBrute;
    if ex.acid.is_some() || !strikes && (is_fearless || ex.burning > 0.0) {
        return;
    }
    let is_calm = ex.panic <= 0.0 && ex.burning <= 0.0;
    // `AnimalAI.Panic` begins anew each time.
    if is_calm || is_fearless || ex.kind == MookKind::Pig {
        ex.burning = (ex.burning + 0.1).clamp(BURN_TIME, BURN_TIME_MAX);
    }
    if is_fearless {
        return;
    }
    ex.panic_dir = side;
    if is_calm {
        emit_sfx(sfx, ex.kind.voice(Sfx::MookPanic));
        if ex.has_shield {
            disarm_shield(mook, ex, center, sfx, vfx);
        }
    }
}

/// `Map.BurnUnitsAround_Local`.
pub fn burn_units(
    mut commands: Commands,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut grid: ResMut<TerrainGrid>,
    blazes: Query<(Entity, &Blaze, &Transform)>,
    // `MookSuicideUndead.BurnInternal`.
    mut mooks: Query<(&mut Mook, &mut MookExtra, &Transform), Without<Lifted>>,
) {
    for (entity, blaze, tf) in &blazes {
        commands.entity(entity).try_despawn();
        let at = tf.translation.truncate();
        if blaze.lights_blocks {
            light_blocks(&mut grid, at, blaze.range / 1.5);
        }
        for (mut mook, mut ex, tf) in &mut mooks {
            let feet = feet_of(tf, ex.kind.frame_dims().2);
            if !mook.alive
                || blaze.is_of_mooks && !ex.kind.is_enemy_of_mooks()
                || !unit_in_reach(at, Vec2::splat(blaze.range), feet, ex.kind.unit_size())
            {
                continue;
            }
            // `MookHellBigGuy.BurnInternal`.
            if ex.kind == MookKind::HellBigGuy && blaze.damage == 0 {
                continue;
            }
            if ex.kind == MookKind::RiotShield {
                ex.fire_on_shield += blaze.damage;
                if ex.fire_on_shield <= SHIELD_LIMIT {
                    continue;
                }
            }
            ex.burn_damage += blaze.damage;
            let side = if feet.x >= at.x { 1.0 } else { -1.0 };
            let center = tf.translation.truncate();
            let unit = (&mut *mook, &mut *ex, center);
            set_alight(unit, false, side, &mut sfx, &mut vfx);
        }
    }
}
