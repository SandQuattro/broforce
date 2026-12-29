//! Burning ground.

use bevy::prelude::*;

use super::feet_of;
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra, unit_in_reach};
use super::pulses::disarm_shield;
use crate::audio::{Sfx, emit_sfx};
use crate::block_fires::light_blocks;
use crate::cutscene::CutsceneState;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::warlock::Lifted;

/// Burning ground patch spawned by oil barrels, Molotovs, and flamethrowers:
/// flickers with `FlamePuff` flames, ignites Mooks into burning panic, burns
/// through wooden bridges/crates, and spreads to adjacent flammable tiles!
#[derive(Component, Clone, Copy, Debug)]
pub struct FirePatch {
    pub life: f32,
    pub fx_tick: f32,
    pub damage_tick: f32,
    pub spread_timer: f32,
    pub spread_left: u8,
}

impl FirePatch {
    pub fn new(life: f32, spread_left: u8) -> Self {
        Self {
            life,
            fx_tick: 0.0,
            damage_tick: 0.15,
            spread_timer: 0.65,
            spread_left,
        }
    }
}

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
pub(super) const SHIELD_LIMIT: i32 = 35;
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

/// Steps [`FirePatch`] ground fires: emits flames, ignites the enemies, burns through wooden bridges/crates, and spreads to neighbor tiles.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_fire_patches(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<crate::terrain::TerrainHealth>>,
    mut dirty: Option<ResMut<crate::terrain::TerrainDirty>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut patches: Query<(Entity, &mut FirePatch, &mut Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let active_count = patches.iter().count();
    let mut occupied_cols: Vec<(i32, i32)> = patches
        .iter()
        .map(|(_, _, tf)| {
            (
                ((tf.translation.x + TILE * 0.5) / TILE).floor() as i32,
                ((tf.translation.y + TILE * 0.5) / TILE).floor() as i32,
            )
        })
        .collect();
    let mut to_spawn: Vec<(Vec2, u8)> = Vec::new();

    for (ent, mut fp, mut tf) in &mut patches {
        fp.life -= dt;
        if fp.life <= 0.0 {
            commands.entity(ent).try_despawn();
            continue;
        }
        let col = ((tf.translation.x + TILE * 0.5) / TILE).floor() as i32;
        let start_row = ((tf.translation.y + TILE * 0.5) / TILE).floor() as i32;
        // Snap onto the top of a supporting solid tile within 2 cells below.
        let mut floor_row = None;
        for dy in 0..=2 {
            let r = start_row - dy;
            if grid.is_solid(col, r) && !grid.is_solid(col, r + 1) {
                floor_row = Some(r);
                break;
            }
        }
        let Some(row) = floor_row else {
            commands.entity(ent).try_despawn();
            continue;
        };
        let surface_pos = Vec2::new(col as f32 * TILE, row as f32 * TILE + TILE * 0.5 + 3.0);
        tf.translation.x = surface_pos.x;
        tf.translation.y = surface_pos.y;

        fp.fx_tick -= dt;
        if fp.fx_tick <= 0.0 {
            fp.fx_tick = 0.18;
            emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: surface_pos });
        }

        fp.damage_tick -= dt;
        if fp.damage_tick <= 0.0 {
            fp.damage_tick += GROUND_FIRE_RATE;
            commands.spawn(GROUND_FIRE.at(surface_pos));
            // Slowly burn through wooden bridges and crates underneath!
            let raw = grid.raw(col, row);
            if matches!(raw, 4 | 18)
                && let Some(hp) = terrain_hp.as_deref_mut()
                && col >= 0
                && row >= 0
            {
                let (ux, uy) = (col as usize, row as usize);
                if let crate::terrain::CellDamageResult::Destroyed(_) =
                    crate::terrain::damage_terrain_cell(&mut grid, hp, ux, uy, 1)
                {
                    if let Some(d) = dirty.as_deref_mut() {
                        d.0 = true;
                    }
                    emit_sfx(&mut sfx, Sfx::TileBreakWood);
                }
            }
        }

        // Spread fire to adjacent flammable grass/wood/bridge tiles!
        if fp.spread_left > 0 {
            fp.spread_timer -= dt;
            if fp.spread_timer <= 0.0 {
                fp.spread_timer = 0.70;
                for dc in [-1_i32, 1] {
                    if active_count + to_spawn.len() >= 14 {
                        break;
                    }
                    let nc = col + dc;
                    if matches!(grid.raw(nc, row), 1 | 4 | 18 | 43)
                        && !grid.is_solid(nc, row + 1)
                        && !occupied_cols.contains(&(nc, row))
                    {
                        occupied_cols.push((nc, row));
                        to_spawn.push((
                            Vec2::new(nc as f32 * TILE, row as f32 * TILE + TILE * 0.5 + 3.0),
                            fp.spread_left - 1,
                        ));
                    }
                }
                fp.spread_left = 0;
            }
        }
    }

    for (pos, spread) in to_spawn {
        commands.spawn((
            FirePatch::new(2.2, spread),
            Transform::from_xyz(pos.x, pos.y, 0.0),
        ));
    }
}
