use bevy::prelude::*;

use crate::player::ActiveSpecialBuffs;

use super::{
    BroCtx, anderbro, bro_lee, bro_max, brochete, brocketeer, broddock, brodell, broden,
    brofessional, broffy, brohard, broheart, brolander, bronan, broniversal, burt_brommer, cherry,
    desperabro, dirty_brory, double_bro_seven, macbrover, punch, rambro, seth_brondle, snake,
    tank_bro, the_brode, time_bro, uses_knife, van_damme_kick, xebro,
};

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
pub(super) fn has_borrowed_knife(id: usize, b: &ActiveSpecialBuffs) -> bool {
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

/// `doingMelee`; Indiana's swing lives in [`crate::player::PlayerMelee`].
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
