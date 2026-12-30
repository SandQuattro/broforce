//! Dedicated modules for bros with deep, self-contained mechanics.

use std::collections::HashSet;

use bevy::prelude::*;

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::DoodadBlow;
use crate::doodads::GAS_GRENADE;
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, cells_in_circle, damage_terrain_cell, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{ActiveSpecialBuffs, BODY_SIZE, Bullet, Player, PlayerFeedback, PlayerLife, Z_BULLET};

pub mod anderbro;
pub mod ash;
pub mod boondock;
pub mod brade;
pub mod bro_caesar;
pub mod bro_lee;
pub mod bro_max;
pub mod brobocop;
pub mod broc_snipes;
pub mod brochete;
pub mod brocketeer;
pub mod brodator;
pub mod broddock;
pub mod brodell;
pub mod broden;
pub mod brofessional;
pub mod broffy;
pub mod brohard;
pub mod broheart;
pub mod broinblack;
pub mod brolander;
pub mod brominator;
pub mod brommando;
pub mod bronan;
pub mod broney_ross;
pub mod broniversal;
pub mod bronnar_jensen;
pub mod broracus;
pub mod burt_brommer;
pub mod cherry;
pub mod demolition_bro;
pub mod desperabro;
pub mod dirty_brory;
pub mod double_bro_seven;
pub mod dredd;
pub mod electric_zap;
pub mod flame_wall;
pub mod ground_wave;
pub mod indiana;
pub mod lee_broxmas;
pub mod macbrover;
pub mod punch;
pub mod rambro;
pub mod return_zone;
pub mod ripbro;
pub mod seth_brondle;
pub mod snake;
pub mod tank_bro;
pub mod tank_bro_tank;
pub mod the_brode;
pub mod time_bro;
pub mod toll_broad;
pub mod trent_broser;
pub mod van_damme_kick;
pub mod xebro;

/// Stationary single-frame hitbox attached to an invisible `Bullet` by [`spawn_strike`].
#[derive(Component, Debug, Clone, Copy)]
pub struct StrikeBox {
    pub half: Vec2,
    pub force: Vec2,
    pub tag: &'static str,
}

impl StrikeBox {
    /// The melees and the like, which do not call `Map.DisturbWildLife`.
    pub fn is_quiet(&self) -> bool {
        matches!(
            self.tag,
            "knife"
                | "tazer"
                | GAS_GRENADE
                | "broffy_knife"
                | "desperabro_knife"
                | "punch"
                | "pickaxe"
                | "brofessional_stab"
                | "van_damme_kick"
                | "cherry_kick"
                | "broden_uppercut"
                | "brolander_shock_punch"
        )
    }

    /// Melees and blade swings whose doodad hits come from [`DoodadBlow`] (or
    /// which do not call `Map.DamageDoodads`), plus a falling gas grenade.
    pub fn spares_doodads(&self) -> bool {
        matches!(
            self.tag,
            rambro::KNIFE
                | dredd::TAZER
                | GAS_GRENADE
                | "punch"
                | "brolander_shock_punch"
                | "broffy_knife"
                | "desperabro_knife"
                | "brofessional_stab"
                | "cherry_kick"
                | "van_damme_kick"
                | "broden_uppercut"
                | "bronan_uppercut"
                | "bronan_air_smash"
                | "bronan_ground_swing"
                | "brolander_sword"
                | "broheart_sword"
                | "broheart_fist"
                | "xebro_sword"
                | "broc_neutral"
                | "broc_forward"
                | "broc_up"
                | "broc_down"
                | "pickaxe"
        )
    }

    /// Attacks that do not call `KickDoors` or `ConstrainToFragileBarriers`.
    pub fn spares_doors(&self) -> bool {
        matches!(self.tag, dredd::TAZER | GAS_GRENADE)
    }

    /// The report on a target that has survived.
    pub fn hit(&self, target: Entity, pos: Vec2, max_hp: i32) -> StrikeHit {
        StrikeHit {
            tag: self.tag,
            target,
            pos,
            killed: false,
            max_hp,
        }
    }
}

/// Whether a shot or strike skips direct doodad hits because [`DoodadBlow`]
/// handles `Map.DamageDoodads` (or the original never calls it).
pub fn spares_doodads(def: &bro_defs::ProjectileDef, strike: Option<&StrikeBox>) -> bool {
    if let Some(strike) = strike {
        return strike.spares_doodads();
    }
    def.sprite.is_none()
        && matches!(
            def.class,
            "BroracusPunch"
                | "BrobocopPunch"
                | "ChuckRoundhouseKick"
                | "PistolWhip"
                | "SnakeBaseballBat"
                | "BrominatorUppercut"
                | "BrominatorSmash"
                | "BrocheteDisembowel"
                | "AshChainsaw"
                | "BradeSword"
        )
}

/// `Map.DamageDoodads(3, ..., at, 0, 0, 6f)` of a melee or blade strike.
pub(crate) fn blow_doodads(fb: &mut PlayerFeedback, at: Vec2) {
    blow_doodads_at(&mut fb.doodad_blows, at);
}

/// Split-borrow variant of [`blow_doodads`] when `fb.buffs` is already borrowed.
pub(crate) fn blow_doodads_at(blows: &mut Option<ResMut<Messages<DoodadBlow>>>, at: Vec2) {
    if let Some(blows) = blows.as_deref_mut() {
        blows.write(DoodadBlow(at));
    }
}

/// Recorded unit hit produced by a [`StrikeBox`] during `resolve_doodad_hits`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrikeHit {
    pub tag: &'static str,
    pub target: Entity,
    pub pos: Vec2,
    pub killed: bool,
    pub max_hp: i32,
}

/// Shared hit-feedback resource filled by `resolve_doodad_hits` and consumed by
/// bro hooks on the next `update_player`.
#[derive(Resource, Default, Debug, Clone)]
pub struct StrikeHits {
    pub hits: Vec<StrikeHit>,
    pub enemies: Vec<(Entity, Vec2)>,
    /// The living enemies but the aliens (`playerNum` -1) with their feet and `unit_size`.
    pub soldiers: Vec<(Entity, Vec2, Vec2)>,
    /// Missiles that an attack can damage, filled by `hit_missiles`.
    pub missiles: Vec<Vec2>,
}

impl StrikeHits {
    /// True with the feet of an enemy inside the box around `center`.
    pub(crate) fn has_enemy_within(&self, center: Vec2, half: Vec2) -> bool {
        self.enemies.iter().any(|&(_, feet)| {
            (feet.x - center.x).abs() <= half.x && (feet.y - center.y).abs() <= half.y
        })
    }
}

/// Per-shot state for `BulletShockWave`: fades sprite alpha in over lifetime
/// and drops damage by 1 on each penetration.
#[derive(Component, Debug, Clone, Copy)]
pub struct ShockWaveState {
    pub full_life: f32,
    pub last_pierce: i32,
}

/// Outcome returned by bro-specific projectile steppers in `update_bullets`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotOutcome {
    Keep,
    Despawn,
    Caught,
}

/// Nested query element appended to `update_bullets` for bro-specific shot states.
pub type BroShotQuery = (
    Option<&'static StrikeBox>,
    Option<&'static mut ShockWaveState>,
    Option<&'static mut xebro::ChakramState>,
    Option<&'static mut toll_broad::DragonPellet>,
    Option<&'static mut bro_max::BoomerangState>,
    Option<&'static broddock::CookedGrenade>,
    Option<&'static demolition_bro::DemolitionBomb>,
    Option<&'static mut bronnar_jensen::StickyPrimaryGrenade>,
    Option<&'static mut brodator::PredabroSpearState>,
    Option<&'static seth_brondle::SlimeShot>,
    Option<&'static mut burt_brommer::GuidedShot>,
    Option<&'static mut burt_brommer::WallPierce>,
    Option<&'static tank_bro_tank::TankShell>,
);

/// Nested query element appended to `update_grenades` for bro-specific grenade states.
pub type BroGrenadeQuery = (
    Option<&'static mut super::specials::ClusterWaves>,
    Option<&'static mut super::specials::MolotovFire>,
    Option<&'static demolition_bro::FreezeBomb>,
    Option<&'static broney_ross::SwarmSticky>,
    Option<&'static mut broney_ross::StickyUnit>,
    Option<&'static broffy::HolyWaterVial>,
    Option<&'static double_bro_seven::MartiniShard>,
    Option<&'static tank_bro::TankBeacon>,
);

/// Spawns an invisible, stationary single-frame [`Bullet`] with [`StrikeBox`].
/// Resolved in `resolve_doodad_hits` and immediately despawned in `update_bullets`.
pub fn spawn_strike(
    commands: &mut Commands,
    tag: &'static str,
    center: Vec2,
    half: Vec2,
    damage: i32,
    pierce: i32,
    force: Vec2,
) -> Entity {
    let pierce_clamped = pierce.max(1);
    let def = bro_defs::ProjectileDef {
        class: "StrikeBox",
        sprite: None,
        frame_w: 1.0,
        frame_h: 1.0,
        frames: 1,
        draw_w: 1.0,
        draw_h: 1.0,
        damage,
        life: 0.05,
        size: 8.0,
        affect_scenery: false,
        wide: false,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: pierce_clamped as u32,
    };
    commands
        .spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: def.life,
                anim_time: 0.0,
                def,
                pierce_left: pierce_clamped,
                hit_cooldown: 0.0,
            },
            StrikeBox { half, force, tag },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(center.x, center.y, Z_BULLET),
        ))
        .id()
}

/// Applies melee/ground-wave damage to a single terrain cell `(tx, ty)`,
/// igniting barrels and scheduling bridge/collapse cascades just like
/// `rambro::try_knife_terrain`.
pub(crate) fn damage_single_cell(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    tx: usize,
    ty: usize,
    hit_pos: Vec2,
    damage: i32,
) -> bool {
    if tx >= grid.width || ty >= grid.height {
        return false;
    }
    if let Some(hp) = fb.terrain_hp.as_deref_mut() {
        let hit = damage_terrain_cell(grid, hp, tx, ty, damage);
        grid.shove((tx, ty), hit_pos.x);
        match hit {
            CellDamageResult::Destroyed(raw) => {
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                let wood = matches!(raw, 4 | 18);
                emit_sfx(
                    &mut fb.sfx,
                    if wood {
                        Sfx::TileBreakWood
                    } else if matches!(raw, 2 | 8 | 21) {
                        Sfx::TileBreakStone
                    } else {
                        Sfx::TileBreakDirt
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood,
                        count: 5,
                    },
                );
                return true;
            }
            CellDamageResult::Chipped(raw) => {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood: matches!(raw, 4 | 18),
                        count: 2,
                    },
                );
                return true;
            }
            CellDamageResult::IgnitedBarrel => return true,
            CellDamageResult::None => {}
        }
    }
    false
}

/// Damages the first solid terrain cell intersected by the ray `from..=to`.
pub fn strike_wall(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    from: Vec2,
    to: Vec2,
    damage: i32,
) -> bool {
    let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(grid, from, to, Vec2::splat(3.0)) else {
        return false;
    };
    let damage = grid.melee_damage((tx, ty), damage);
    damage_single_cell(grid, fb, tx, ty, hit_pos, damage)
}

/// Damages every solid block that touches the circle `(center, radius)`, once,
/// igniting any barrels hit.
pub fn damage_ground(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    center: Vec2,
    radius: f32,
    damage: i32,
) -> bool {
    let mut struck = HashSet::new();
    let mut hit_any = false;
    for (tx, ty) in cells_in_circle(grid, center, radius) {
        if struck.insert(grid.whole_block((tx, ty))) {
            let hit_pos = Vec2::new(tx as f32, ty as f32) * TILE;
            hit_any |= damage_single_cell(grid, fb, tx, ty, hit_pos, damage);
            grid.shove((tx, ty), center.x);
        }
    }
    hit_any
}

/// Matches Unity `MapController.DamageGround(..., float range, ...)`
/// (`MapController.cs:88`), which queries `Physics.OverlapSphere(..., range * 0.5f)`.
pub(crate) fn damage_ground_range(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    center: Vec2,
    range: f32,
    damage: i32,
) -> bool {
    damage_ground(grid, fb, center, range * 0.5, damage)
}

/// Shared mutable context passed to per-bro hooks from `update_player`.
pub(crate) struct BroCtx<'a, 'w, 's, 'f> {
    pub commands: &'a mut Commands<'w, 's>,
    pub player: &'a mut Player,
    pub def: &'a BroDef,
    pub sprites: &'a PlayerSprites,
    pub grid: &'a mut TerrainGrid,
    pub fb: &'a mut PlayerFeedback<'f>,
    pub input: &'a PlayerInput,
    pub life: Option<&'a mut PlayerLife>,
    pub rng: &'a mut u32,
    /// Hero feet position in world pixels (writable).
    pub pos: Vec2,
    pub t: f32,
}

/// Gravity and terminal-velocity multipliers returned by [`run_movement`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Motion {
    pub gravity: f32,
    pub max_fall: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            gravity: 1.0,
            max_fall: 1.0,
        }
    }
}

/// Body sprite override returned by [`body_look`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BodyLook {
    /// Optional index into `PlayerSprites.extra`.
    pub sheet: Option<usize>,
    pub cell: (usize, usize),
}

/// Gun sprite override returned by [`gun_look`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GunLook {
    /// Optional index into `PlayerSprites.extra`.
    pub sheet: Option<usize>,
    pub cell: (usize, usize),
    pub size: Vec2,
    pub offset: Vec2,
    pub hidden: bool,
}

/// Returns `true` for bros that reuse the 3-stance `BroBase` combat knife
/// (`rambro::*_knife_*`).
pub(crate) fn uses_knife(id: usize) -> bool {
    matches!(
        id,
        0 | 1 | 8 | 14 | 18 | 26 | 34 | 36 | 38 | 41 | 42 | 43 | 44 | 45 | 46 | 47
    )
}

/// Returns `true` for `BrocSnipes`-lineage combo bros with close-range
/// 10 px deflect (`BrocSnipes.cs:195-208`).
pub(crate) fn uses_broc_deflect(id: usize) -> bool {
    matches!(id, 24 | 34 | 45)
}

/// Called each live frame before input is applied (passive timers, Fire-to-cancel).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        if ctx.def.id != 37
            && (b.burt_brommer.reticle_entity.is_some() || !b.burt_brommer.mark_entities.is_empty())
        {
            burt_brommer::despawn_markers(ctx.commands, &mut b.burt_brommer);
            b.burt_brommer.aiming = false;
        }
        // Pocketed `RemoteControlCar` controls for any non-Bronnar bro.
        if ctx.def.id != 43 && (b.bronnar_jensen.car.is_some() || b.bronnar_jensen.lock_time > 0.0)
        {
            bronnar_jensen::tick_pocketed_car(b, ctx.input, ctx.t);
        }
        // Pocketed `TimeSlow` hero speed boost decay for non-TimeBro heroes.
        if ctx.def.id != 19 && b.time_bro.boost_time > 0.0 {
            b.time_bro.boost_time = (b.time_bro.boost_time - ctx.t).max(0.0);
        }
        // Pocketed `Steroids` (`BroBase.Update`: 10 s duration, sweat + flex grunts every 0.0667 s).
        if b.steroids_timer > 0.0 {
            b.steroids_timer = (b.steroids_timer - ctx.t).max(0.0);
            b.steroids_counter += ctx.t;
            while b.steroids_counter >= 0.0667 {
                b.steroids_counter -= 0.0667;
                b.steroids_grunts = b.steroids_grunts.wrapping_add(1);
                if (b.steroids_grunts + 2).is_multiple_of(16)
                    && ctx.player.vel.length_squared() > 1.0
                {
                    crate::audio::emit_sfx(&mut ctx.fb.sfx, crate::audio::Sfx::BroFlex);
                }
            }
        }
    }
    match ctx.def.id {
        17 => bronan::run_frame(ctx),
        18 => ripbro::run_frame(ctx),
        19 => time_bro::run_frame(ctx),
        20 => broniversal::run_frame(ctx),
        21 => broddock::run_frame(ctx),
        22 => cherry::run_frame(ctx),
        23 => bro_max::run_frame(ctx),
        24 => the_brode::run_frame(ctx),
        25 => double_bro_seven::run_frame(ctx),
        26 => brodator::run_frame(ctx),
        27 => brocketeer::run_frame(ctx),
        28 => broheart::run_frame(ctx),
        29 => brofessional::run_frame(ctx),
        30 => broden::run_frame(ctx),
        31 => brolander::run_frame(ctx),
        32 => dirty_brory::run_frame(ctx),
        33 => tank_bro::run_frame(ctx),
        34 => bro_lee::run_frame(ctx),
        35 => xebro::run_frame(ctx),
        36 => demolition_bro::run_frame(ctx),
        37 => burt_brommer::run_frame(ctx),
        38 => seth_brondle::run_frame(ctx),
        39 => broffy::run_frame(ctx),
        40 => desperabro::run_frame(ctx),
        41 => broney_ross::run_frame(ctx),
        43 => bronnar_jensen::run_frame(ctx),
        44 => bro_caesar::run_frame(ctx),
        45 => broc_snipes::run_frame(ctx),
        46 => toll_broad::run_frame(ctx),
        _ => {}
    }
}

/// Returning `true` replaces the hero's input with `PlayerInput::default()` while
/// `ctx.input` keeps the real input.
pub(crate) fn input_locked(id: usize, b: &ActiveSpecialBuffs) -> bool {
    if b.bronnar_jensen.car.is_some()
        || b.bronnar_jensen.lock_time > 0.0
        || b.flex.teleport_target.is_some()
    {
        return true;
    }
    match id {
        17 => bronan::input_locked(b),
        24 => the_brode::input_locked(b),
        25 => double_bro_seven::input_locked(b),
        29 => brofessional::input_locked(b),
        30 => broden::input_locked(b),
        31 => brolander::input_locked(b),
        33 => tank_bro::input_locked(b),
        34 => bro_lee::input_locked(b),
        37 => burt_brommer::input_locked(b),
        42 => lee_broxmas::input_locked(b),
        43 => bronnar_jensen::input_locked(b),
        44 => bro_caesar::input_locked(b),
        45 => broc_snipes::input_locked(b),
        _ => false,
    }
}

/// Returns `false` when a bro temporarily disables ducking (e.g., Desperabro serenade).
pub(crate) fn can_duck(id: usize, b: &ActiveSpecialBuffs) -> bool {
    match id {
        40 => desperabro::can_duck(b),
        _ => true,
    }
}

/// Returns `true` when only a melee, a knife spray, or The Brode's palm holds
/// [`input_locked`], so the directions still work on a ladder and on a wall
/// (`TestVanDammeAnim.RunMovement`, `ConstrainToWalls`).
pub(crate) fn climbs_while_locked(id: usize, b: &ActiveSpecialBuffs) -> bool {
    match id {
        17 => b.bronan.smash.active && b.bronan.stamp_delay <= 0.0,
        24 | 29 | 42 => true,
        31 => !b.brolander.zapping,
        33 => b.tank_bro.piloting.is_none(),
        _ => false,
    }
}

/// Returns `false` during a dash (`airdashTime > 0`) and during a directional
/// combo attack, which jumps off the ladder (`IsOverLadder` in `BrocSnipes`,
/// `TheBrode`, and `BroLee`).
pub(crate) fn can_grab_ladder(id: usize, b: &ActiveSpecialBuffs) -> bool {
    match id {
        6 => b.brade_dash_timer <= 0.0,
        14 => b.anderbro_airdash_dir == super::AirDashDir::None,
        24 => b.the_brode.combo.attack.is_none(),
        27 => b.brocketeer.dive == brocketeer::DivePhase::None,
        34 => b.bro_lee.combo.attack.is_none() && b.bro_lee.airdash.time <= 0.0,
        45 => b.broc_snipes.combo.attack.is_none(),
        _ => true,
    }
}

/// Returns `false` when a bro temporarily disables wall climbing/dragging.
pub(crate) fn can_wall_climb(id: usize, b: &ActiveSpecialBuffs) -> bool {
    match id {
        17 => b.bronan.slam == bronan::SlamPhase::Idle,
        27 => brocketeer::can_wall_climb(b),
        38 => !b.seth_brondle.hanging,
        40 => desperabro::can_wall_climb(b),
        44 => bro_caesar::can_wall_climb(b),
        _ => true,
    }
}

/// Returns `false` when Jump must not kick a bro off a wall (`Desperabro.Jump`).
/// The minigun of Bro Caesar only stops the climb.
pub(crate) fn can_wall_jump(id: usize, b: &ActiveSpecialBuffs) -> bool {
    id == 44 || can_wall_climb(id, b)
}

/// Run-speed and jump-force multipliers applied to `run_speed` and `jump_force`.
pub(crate) fn stat_scale(id: usize, b: &ActiveSpecialBuffs) -> (f32, f32) {
    let (sx, sy) = match id {
        20 => broniversal::stat_scale(b),
        24 => the_brode::stat_scale(b),
        31 => brolander::stat_scale(b),
        40 => desperabro::stat_scale(b),
        _ => (1.0, 1.0),
    };
    if b.steroids_timer > 0.0 {
        // `BroBase.AddSpeedLeft/Right` (1.2x) and `BroBase.jumpForce` (1.1x).
        (sx * 1.2, sy * 1.1)
    } else {
        (sx, sy)
    }
}

/// Called after horizontal input and before gravity; may write `ctx.player.vel`.
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    match ctx.def.id {
        5 => macbrover::run_movement(ctx, run_speed),
        17 => bronan::run_movement(ctx, run_speed),
        19 => time_bro::run_movement(ctx, run_speed),
        20 => broniversal::run_movement(ctx, run_speed),
        21 => broddock::run_movement(ctx, run_speed),
        22 => cherry::run_movement(ctx, run_speed),
        23 => bro_max::run_movement(ctx, run_speed),
        24 => the_brode::run_movement(ctx, run_speed),
        25 => double_bro_seven::run_movement(ctx, run_speed),
        27 => brocketeer::run_movement(ctx, run_speed),
        28 => broheart::run_movement(ctx, run_speed),
        29 => brofessional::run_movement(ctx, run_speed),
        30 => broden::run_movement(ctx, run_speed),
        31 => brolander::run_movement(ctx, run_speed),
        32 => dirty_brory::run_movement(ctx, run_speed),
        33 => tank_bro::run_movement(ctx, run_speed),
        34 => bro_lee::run_movement(ctx, run_speed),
        35 => xebro::run_movement(ctx, run_speed),
        37 => burt_brommer::run_movement(ctx, run_speed),
        38 => seth_brondle::run_movement(ctx, run_speed),
        39 => broffy::run_movement(ctx, run_speed),
        40 => desperabro::run_movement(ctx, run_speed),
        42 => lee_broxmas::run_movement(ctx, run_speed),
        44 => bro_caesar::run_movement(ctx, run_speed),
        45 => broc_snipes::run_movement(ctx, run_speed),
        _ => Motion::default(),
    }
}

/// Returning `true` skips the generic primary firing block.
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    match ctx.def.id {
        17 => bronan::run_primary(ctx),
        18 => ripbro::run_primary(ctx),
        19 => time_bro::run_primary(ctx),
        20 => broniversal::run_primary(ctx),
        21 => broddock::run_primary(ctx),
        22 => cherry::run_primary(ctx),
        23 => bro_max::run_primary(ctx),
        24 => the_brode::run_primary(ctx),
        25 => double_bro_seven::run_primary(ctx),
        26 => brodator::run_primary(ctx),
        27 => brocketeer::run_primary(ctx),
        28 => broheart::run_primary(ctx),
        29 => brofessional::run_primary(ctx),
        30 => broden::run_primary(ctx),
        31 => brolander::run_primary(ctx),
        32 => dirty_brory::run_primary(ctx),
        33 => tank_bro::run_primary(ctx),
        34 => bro_lee::run_primary(ctx),
        35 => xebro::run_primary(ctx),
        36 => demolition_bro::run_primary(ctx),
        37 => burt_brommer::run_primary(ctx),
        38 => seth_brondle::run_primary(ctx),
        39 => broffy::run_primary(ctx),
        40 => desperabro::run_primary(ctx),
        41 => broney_ross::run_primary(ctx),
        42 => lee_broxmas::run_primary(ctx),
        43 => bronnar_jensen::run_primary(ctx),
        44 => bro_caesar::run_primary(ctx),
        45 => broc_snipes::run_primary(ctx),
        46 => toll_broad::run_primary(ctx),
        47 => trent_broser::run_primary(ctx),
        _ => false,
    }
}

/// Returning `true` skips `execute_special_release`.
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    match ctx.def.id {
        14 => anderbro::run_special(ctx),
        16 => brochete::tick_machete_spray(
            ctx.commands,
            ctx.player,
            ctx.def,
            ctx.sprites,
            ctx.input,
            ctx.fb,
            ctx.pos,
            ctx.t,
        ),
        17 => {
            bronan::tick_slam(ctx, &bronan::BRONAN_SLAM, |_| {});
            true
        }
        18 => ripbro::run_special(ctx),
        19 => time_bro::run_special(ctx),
        20 => broniversal::run_special(ctx),
        21 => broddock::run_special(ctx),
        22 => cherry::run_special(ctx),
        23 => bro_max::run_special(ctx),
        24 => the_brode::run_special(ctx),
        25 => double_bro_seven::run_special(ctx),
        26 => brodator::run_special(ctx),
        27 => brocketeer::run_special(ctx),
        28 => broheart::run_special(ctx),
        29 => brofessional::run_special(ctx),
        30 => broden::run_special(ctx),
        31 => brolander::run_special(ctx),
        34 => bro_lee::run_special(ctx),
        35 => xebro::run_special(ctx),
        37 => burt_brommer::run_special(ctx),
        38 => seth_brondle::run_special(ctx),
        39 => broffy::run_special(ctx),
        40 => desperabro::run_special(ctx),
        41 => broney_ross::run_special(ctx),
        42 => lee_broxmas::run_special(ctx),
        43 => bronnar_jensen::run_special(ctx),
        44 => bro_caesar::run_special(ctx),
        45 => broc_snipes::run_special(ctx),
        _ => false,
    }
}

/// Returning `true` skips the generic knife slash and sets `m.cooldown = 0.0`.
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    if draws_borrowed_knife(ctx) {
        rambro::start_knife_melee(ctx.player, ctx.input, ctx.fb);
        return true;
    }
    match ctx.def.id {
        5 => macbrover::start_melee(ctx),
        14 => anderbro::start_melee(ctx),
        17 => {
            bronan::start_smash(ctx);
            true
        }
        19 => time_bro::start_melee(ctx),
        20 => broniversal::start_melee(ctx),
        21 => broddock::start_melee(ctx),
        22 => cherry::start_melee(ctx),
        23 => bro_max::start_melee(ctx),
        24 => the_brode::start_melee(ctx),
        25 => double_bro_seven::start_melee(ctx),
        27 => brocketeer::start_melee(ctx),
        28 => broheart::start_melee(ctx),
        29 => brofessional::start_melee(ctx),
        30 => broden::start_melee(ctx),
        31 => brolander::start_melee(ctx),
        32 => dirty_brory::start_melee(ctx),
        33 => tank_bro::start_melee(ctx),
        34 => bro_lee::start_melee(ctx),
        35 => xebro::start_melee(ctx),
        37 => burt_brommer::start_melee(ctx),
        38 => seth_brondle::start_melee(ctx),
        39 => broffy::start_melee(ctx),
        40 => desperabro::start_melee(ctx),
        _ => false,
    }
}

/// `BroBase.StartMelee`: whoever stands on a pig strikes with a knife.
fn draws_borrowed_knife(ctx: &BroCtx) -> bool {
    let id = ctx.def.id;
    let Some(b) = ctx.fb.buffs.as_deref() else {
        return false;
    };
    let has_own_blade = match id {
        12 | 29 | 39 | 40 => true,
        28 => !b.broheart.disarmed,
        _ => uses_knife(id),
    };
    !has_own_blade && (b.rambro_knife_active || b.is_over_pig && !melee_running(id, b))
}

/// The knife of a bro who has another melee on the ground.
fn has_borrowed_knife(id: usize, b: &ActiveSpecialBuffs) -> bool {
    b.rambro_knife_active && !uses_knife(id)
}

/// Per-frame melee update called after movement.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    match ctx.def.id {
        5 => macbrover::tick_melee(ctx),
        17 => bronan::tick_smash(ctx, &bronan::BRONAN_SMASH),
        19 => time_bro::tick_melee(ctx),
        20 => broniversal::tick_melee(ctx),
        21 => broddock::tick_melee(ctx),
        22 => cherry::tick_melee(ctx),
        23 => bro_max::tick_melee(ctx),
        24 => the_brode::tick_melee(ctx),
        25 => double_bro_seven::tick_melee(ctx),
        27 => brocketeer::tick_melee(ctx),
        28 => broheart::tick_melee(ctx),
        29 => brofessional::tick_melee(ctx),
        30 => broden::tick_melee(ctx),
        31 => brolander::tick_melee(ctx),
        32 => dirty_brory::tick_melee(ctx),
        33 => tank_bro::tick_melee(ctx),
        35 => xebro::tick_melee(ctx),
        37 => burt_brommer::tick_melee(ctx),
        39 => broffy::tick_melee(ctx),
        40 => desperabro::tick_melee(ctx),
        _ => {}
    }
}

/// `meleeHasHit` and `CancelMelee` of the melee that bro `id` is performing.
type RunningMelee = (bool, fn(&mut ActiveSpecialBuffs));

fn running_melee(id: usize, b: &ActiveSpecialBuffs) -> Option<RunningMelee> {
    if has_borrowed_knife(id, b) {
        return Some((b.rambro_knife_hit, rambro::cancel_knife_melee));
    }
    let (active, hit, cancel): (bool, bool, fn(&mut ActiveSpecialBuffs)) = match id {
        2 => (b.broracus_melee_active, b.broracus_melee_hit, |b| {
            b.broracus_melee_active = false;
        }),
        3 | 21 => (
            b.brodell_kick_active,
            b.brodell_kick_hit,
            brodell::cancel_roundhouse_kick,
        ),
        4 | 15 => (
            b.brohard_whip_active,
            b.brohard_whip_hit,
            brohard::cancel_pistol_whip,
        ),
        5 | 23 | 25 | 27 | 31 | 32 | 35 | 37 => (b.punch.active, b.punch.hit, punch::cancel_punch),
        6 => (b.brade_knife_active, false, |b| {
            b.brade_knife_active = false
        }),
        // The baton first touches the wall on frame 3.
        7 => (b.dredd_tazer_active, b.dredd_tazer_frame > 2, |b| {
            b.dredd_tazer_active = false;
        }),
        9 => (
            b.snake_bat_active,
            b.snake_bat_hit,
            snake::cancel_baseball_bat,
        ),
        10 => (b.brominator_melee_active, b.brominator_melee_hit, |b| {
            b.brominator_melee_active = false;
            b.brominator_melee_smashing = false;
        }),
        11 => (b.brobocop_melee_active, b.brobocop_melee_hit, |b| {
            b.brobocop_melee_active = false;
        }),
        13 => (b.ash_melee_active, b.ash_melee_jump_struck, |b| {
            b.ash_melee_active = false;
        }),
        16 => (
            b.brochete_melee_active,
            b.brochete_melee_hit,
            brochete::cancel_disembowel_melee,
        ),
        17 => (b.bronan.smash.active, b.bronan.smash.hit, |b| {
            b.bronan.smash = default();
        }),
        19 | 20 => (
            b.van_damme_kick.active,
            b.van_damme_kick.hit,
            van_damme_kick::cancel_kick,
        ),
        22 => (b.cherry.kick_frame.is_some(), b.cherry.kick_hit, |b| {
            cherry::cancel_kick(&mut b.cherry);
        }),
        24 => (b.the_brode.knife_frame.is_some(), false, |b| {
            b.the_brode.knife_frame = None;
        }),
        28 => (
            b.broheart.throwing_sword || b.punch.active,
            b.punch.hit,
            punch::cancel_punch,
        ),
        29 => (
            b.brofessional.stab_frame.is_some(),
            b.brofessional.stab_hit,
            |b| {
                b.brofessional.stab_frame = None;
            },
        ),
        30 => (
            b.broden.uppercut_frame.is_some(),
            b.broden.uppercut_hit,
            |b| {
                b.broden.uppercut_frame = None;
            },
        ),
        33 => (b.tank_bro.smash.active, b.tank_bro.smash.hit, |b| {
            b.tank_bro.smash = default();
        }),
        39 => (b.broffy.melee_frame.is_some(), b.broffy.melee_hit, |b| {
            broffy::cancel_melee(&mut b.broffy);
        }),
        40 => (b.desperabro.melee_active, b.desperabro.melee_hit, |b| {
            b.desperabro.melee_active = false;
        }),
        // `Nebro.HitLeftWall` does not call the base method.
        14 => (b.rambro_knife_active, false, rambro::cancel_knife_melee),
        _ => (
            b.rambro_knife_active,
            b.rambro_knife_hit,
            rambro::cancel_knife_melee,
        ),
    };
    active.then_some((hit, cancel))
}

/// `doingMelee`; Indiana's swing lives in [`PlayerMelee`](super::PlayerMelee).
pub(crate) fn melee_running(id: usize, b: &ActiveSpecialBuffs) -> bool {
    running_melee(id, b).is_some()
}

/// `CancelMelee`.
pub(crate) fn cancel_melee(id: usize, b: &mut ActiveSpecialBuffs) {
    if let Some((_, cancel)) = running_melee(id, b) {
        cancel(b);
    }
}

/// `CancelMelee` for a melee with `meleeHasHit`.
pub(crate) fn end_spent_melee(id: usize, b: &mut ActiveSpecialBuffs) {
    if let Some((true, cancel)) = running_melee(id, b) {
        cancel(b);
    }
}

/// Optional body sprite override checked first in the body frame chain.
pub(crate) fn body_look(id: usize, b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    let look = own_body_look(id, b, player);
    if has_borrowed_knife(id, b) {
        return Some(BodyLook {
            sheet: look.and_then(|look| look.sheet),
            cell: rambro::knife_body_frame(b),
        });
    }
    look
}

fn own_body_look(id: usize, b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    match id {
        5 => macbrover::body_look(b),
        14 => anderbro::body_look(b, player),
        17 => bronan::body_look(b),
        18 => ripbro::body_look(b),
        19 => time_bro::body_look(b),
        20 => broniversal::body_look(b),
        21 => broddock::body_look(b, player),
        22 => cherry::body_look(b, player),
        23 => bro_max::body_look(b),
        24 => the_brode::body_look(b),
        25 => double_bro_seven::body_look(b, player),
        26 => brodator::body_look(b, player),
        27 => brocketeer::body_look(b, player),
        28 => broheart::body_look(b),
        29 => brofessional::body_look(b),
        30 => broden::body_look(b),
        31 => brolander::body_look(b),
        32 => dirty_brory::body_look(b),
        33 => tank_bro::body_look(b),
        34 => bro_lee::body_look(b, player),
        35 => xebro::body_look(b),
        36 => demolition_bro::body_look(b, player),
        37 => burt_brommer::body_look(b),
        38 => seth_brondle::body_look(b, player),
        39 => broffy::body_look(b),
        40 => desperabro::body_look(b),
        41 => broney_ross::body_look(b),
        42 => lee_broxmas::body_look(b),
        44 => bro_caesar::body_look(b),
        45 => broc_snipes::body_look(b),
        _ => None,
    }
}

/// Optional gun sprite override checked first in the gun sprite section.
pub(crate) fn gun_look(id: usize, b: &ActiveSpecialBuffs, player: &Player) -> Option<GunLook> {
    if has_borrowed_knife(id, b) {
        return Some(GunLook {
            sheet: None,
            cell: (0, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: Vec2::ZERO,
            hidden: true,
        });
    }
    match id {
        17 => Some(bronan::gun_look(b, player)),
        18 => Some(ripbro::gun_look(b, player)),
        19 => Some(time_bro::gun_look(b, player)),
        20 => Some(broniversal::gun_look(b, player)),
        21 => Some(broddock::gun_look(b, player)),
        22 => Some(cherry::gun_look(b, player)),
        23 => Some(bro_max::gun_look(b, player)),
        24 => Some(the_brode::gun_look(b, player)),
        25 => Some(double_bro_seven::gun_look(b, player)),
        26 => Some(brodator::gun_look(b, player)),
        27 => Some(brocketeer::gun_look(b, player)),
        28 => Some(broheart::gun_look(b, player)),
        29 => Some(brofessional::gun_look(b, player)),
        30 => Some(broden::gun_look(b, player)),
        31 => Some(brolander::gun_look(b, player)),
        32 => Some(dirty_brory::gun_look(b, player)),
        33 => Some(tank_bro::gun_look(b, player)),
        34 => Some(bro_lee::gun_look(b, player)),
        35 => Some(xebro::gun_look(b, player)),
        36 => Some(demolition_bro::gun_look(b, player)),
        37 => Some(burt_brommer::gun_look(b, player)),
        38 => Some(seth_brondle::gun_look(b, player)),
        39 => Some(broffy::gun_look(b, player)),
        40 => Some(desperabro::gun_look(b, player)),
        41 => Some(broney_ross::gun_look(b, player)),
        42 => Some(lee_broxmas::gun_look(b, player)),
        43 => Some(bronnar_jensen::gun_look(b, player)),
        44 => Some(bro_caesar::gun_look(b, player)),
        45 => Some(broc_snipes::gun_look(b, player)),
        46 => Some(toll_broad::gun_look(b, player)),
        47 => Some(trent_broser::gun_look(b, player)),
        _ => None,
    }
}

/// Called in the `life.dead` early return of `update_player`.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    match ctx.def.id {
        17 => bronan::run_dead(ctx),
        18 => ripbro::run_dead(ctx),
        19 => time_bro::run_dead(ctx),
        20 => broniversal::run_dead(ctx),
        21 => broddock::run_dead(ctx),
        22 => cherry::run_dead(ctx),
        23 => bro_max::run_dead(ctx),
        24 => the_brode::run_dead(ctx),
        25 => double_bro_seven::run_dead(ctx),
        26 => brodator::run_dead(ctx),
        27 => brocketeer::run_dead(ctx),
        28 => broheart::run_dead(ctx),
        29 => brofessional::run_dead(ctx),
        30 => broden::run_dead(ctx),
        31 => brolander::run_dead(ctx),
        32 => dirty_brory::run_dead(ctx),
        33 => tank_bro::run_dead(ctx),
        34 => bro_lee::run_dead(ctx),
        35 => xebro::run_dead(ctx),
        36 => demolition_bro::run_dead(ctx),
        37 => burt_brommer::run_dead(ctx),
        38 => seth_brondle::run_dead(ctx),
        39 => broffy::run_dead(ctx),
        40 => desperabro::run_dead(ctx),
        41 => broney_ross::run_dead(ctx),
        42 => lee_broxmas::run_dead(ctx),
        43 => bronnar_jensen::run_dead(ctx),
        44 => bro_caesar::run_dead(ctx),
        45 => broc_snipes::run_dead(ctx),
        46 => toll_broad::run_dead(ctx),
        _ => {}
    }
}

/// Called in `update_player_life` before `!hit_applied`; returning `true` cancels
/// life loss for this frame.
pub(crate) fn intercept_death(
    id: usize,
    b: &mut ActiveSpecialBuffs,
    life: &mut PlayerLife,
    player: &mut Player,
    _dt: f32,
) -> bool {
    match id {
        17 if b.bronan.slam != bronan::SlamPhase::Idle => {
            life.dead = false;
            life.hit_applied = false;
            life.invuln = life.invuln.max(0.05);
            true
        }
        20 => broniversal::intercept_death(b, life, player),
        26 => brodator::intercept_death(b, life, player),
        29 => brofessional::intercept_death(b, life),
        30 => broden::intercept_death(b, life),
        31 => brolander::intercept_death(b, life, player),
        39 => broffy::intercept_death(b, life, player),
        44 if b.bro_caesar.slam != bronan::SlamPhase::Idle => {
            life.dead = false;
            life.hit_applied = false;
            life.invuln = life.invuln.max(0.05);
            true
        }
        _ => false,
    }
}
