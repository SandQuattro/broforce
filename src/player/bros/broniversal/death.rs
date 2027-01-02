//! Broniversal Soldier (`id = 20`) serum frenzy death grace window and self-revive
//! (`BroniversalSoldier.cs:139-161, 209-225, 251-285`).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::{move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::super::movement::apply_ground_friction;
use super::super::super::{ActiveSpecialBuffs, GRAVITY, Player, PlayerLife, TERRAIN_HALF};
use super::super::{BroCtx, van_damme_kick};
use super::record_fire_input;
use super::revive::spawn_revive_blast;

const DEATH_GRACE_PERIOD: f32 = 0.66;
const DEATH_GRACE_CUTOFF_MARGIN: f32 = 0.0333;
const SELF_REVIVE_VY: f32 = 110.0;
const SELF_REVIVE_INVULN: f32 = 0.2;
const SELF_REVIVE_SERUM: f32 = 0.2;

/// Holds life deduction during the `0.66 s` frenzy death grace window
/// (`BroniversalSoldier.cs:251-269`).
pub(crate) fn intercept_death(
    b: &mut ActiveSpecialBuffs,
    life: &mut PlayerLife,
    _player: &mut Player,
) -> bool {
    let st = &mut b.broniversal;
    if st.grace_expired {
        return false;
    }
    if st.in_death_grace {
        return st.death_grace > 0.0;
    }
    if st.serum_time > 0.0 && !st.self_revive_used {
        st.in_death_grace = true;
        st.death_grace = DEATH_GRACE_PERIOD;
        life.hit_applied = false;
        return true;
    }
    false
}

/// Ticks the `0.66 s` death grace window while downed: pressing Special within
/// the first `0.6267 s` (`deathGracePeriod - 0.0333`) self-revives with
/// `vy = 110`, `invuln = 0.2 s`, `serum_time = 0.2 s`, and zero lives spent
/// (`BroniversalSoldier.cs:139-161, 209-225`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;

    let mut do_self_revive = false;
    let in_grace;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        van_damme_kick::cancel_kick(b);
        let st = &mut b.broniversal;
        record_fire_input(st, false);
        st.burst_left = 0;
        st.burst_timer = 0.0;
        st.pending_serum_revive = None;

        // Out-of-bounds pit fall always kills immediately (`BroniversalSoldier.cs:275`).
        if ctx.pos.y < -TILE * 3.0 {
            st.in_death_grace = false;
            st.death_grace = 0.0;
            st.grace_expired = true;
            st.serum_time = 0.0;
            return;
        }

        if st.serum_time > 0.0 && !st.in_death_grace && !st.grace_expired && !st.self_revive_used {
            st.in_death_grace = true;
            st.death_grace = DEATH_GRACE_PERIOD;
        }

        if st.in_death_grace {
            if ctx.input.special_just_pressed
                && st.death_grace > DEATH_GRACE_CUTOFF_MARGIN
                && ctx.player.special_ammo > 0
            {
                st.in_death_grace = false;
                st.death_grace = 0.0;
                st.grace_expired = false;
                st.self_revive_used = true;
                st.serum_time = SELF_REVIVE_SERUM;
                st.revive_tick = 0.0;
                do_self_revive = true;
            } else {
                st.death_grace = (st.death_grace - ctx.t).max(0.0);
                if st.death_grace <= 0.0 {
                    st.in_death_grace = false;
                    st.grace_expired = true;
                    st.serum_time = 0.0;
                }
            }
        }
        in_grace = st.in_death_grace;
    } else {
        in_grace = false;
    }

    if do_self_revive {
        ctx.player.special_ammo -= 1;
        if let Some(life) = ctx.life.as_deref_mut() {
            life.dead = false;
            life.hit_applied = false;
            life.timer = 0.0;
            life.invuln = SELF_REVIVE_INVULN;
        }
        ctx.player.vel.y = SELF_REVIVE_VY;
        ctx.player.grounded = false;
        let blast_origin = ctx.pos + Vec2::new(0.0, 8.0);
        spawn_revive_blast(ctx.commands, ctx.fb.slot(), blast_origin);
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_sfx(&mut ctx.fb.sfx, Sfx::Rescue);
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: blast_origin });
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks { pos: blast_origin },
        );
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::DistortionRing { pos: blast_origin },
        );
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.25);
        }
        return;
    }

    // Settle airborne downed body onto terrain during the death grace window.
    if in_grace {
        if ctx.player.grounded && !standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x) {
            ctx.player.grounded = false;
        }
        if !ctx.player.grounded {
            ctx.player.vel.x = apply_ground_friction(ctx.player.vel.x, ctx.t);
            ctx.player.vel.y = (ctx.player.vel.y - GRAVITY * ctx.t).max(-400.0);
            let (moved, _, hit_y) =
                move_and_collide(ctx.grid, ctx.pos, TERRAIN_HALF, ctx.player.vel * ctx.t);
            ctx.pos = moved;
            if (hit_y && ctx.player.vel.y < 0.0)
                || standing_on_solid(ctx.grid, moved, TERRAIN_HALF.x)
            {
                ctx.player.grounded = true;
                ctx.player.vel = Vec2::ZERO;
            }
        }
    }
}
