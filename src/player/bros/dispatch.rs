use bevy::prelude::*;

use crate::player::{ActiveSpecialBuffs, AirDashDir, BODY_SIZE, Player, PlayerLife};

use super::melee::has_borrowed_knife;
use super::{
    BodyLook, BroCtx, GunLook, Motion, anderbro, bro_caesar, bro_lee, bro_max, broc_snipes,
    brochete, brocketeer, brodator, broddock, broden, brofessional, broffy, broheart, brolander,
    bronan, broney_ross, broniversal, bronnar_jensen, burt_brommer, cherry, demolition_bro,
    desperabro, dirty_brory, double_bro_seven, lee_broxmas, macbrover, rambro, ripbro,
    seth_brondle, tank_bro, the_brode, time_bro, toll_broad, trent_broser, xebro,
};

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
        14 => b.anderbro_airdash_dir == AirDashDir::None,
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
