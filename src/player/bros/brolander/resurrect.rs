use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::player::bros::electric_zap::{BROLANDER_ZAP, spawn_zap};
use crate::player::bros::{BroCtx, punch, spawn_strike};
use crate::player::{ActiveSpecialBuffs, GRAVITY, Player, PlayerLife, TERRAIN_HALF};
use crate::terrain::{move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{ZAP_RANGE, next_seed, next_unit};

const RESURRECT_DURATION: f32 = 2.6;
const RESURRECT_JUMP_VY: f32 = 260.0;
const RESURRECT_INVULN: f32 = 0.5;

/// Intercepts death in `update_player_life` when `special_ammo >= 2` so no life
/// is deducted while Brolander waits 2.6 s to resurrect (`TheBrolander.cs:793-801`).
pub(crate) fn intercept_death(
    b: &mut ActiveSpecialBuffs,
    life: &mut PlayerLife,
    player: &mut Player,
) -> bool {
    b.brolander.zapping = false;
    player.using_special = false;
    punch::cancel_punch(b);
    if player.special_ammo >= 2 {
        if !b.brolander.resurrecting {
            b.brolander.resurrecting = true;
            b.brolander.resurrect_timer = 0.0;
            b.brolander.level_up_zap_time = RESURRECT_DURATION + 0.5;
            b.brolander.level_up_zap_counter = 0.0;
        }
        life.hit_applied = false;
        true
    } else {
        b.brolander.resurrecting = false;
        b.brolander.resurrect_timer = 0.0;
        false
    }
}

/// Advances the 2.6 s resurrection countdown and sky lightning while dead with
/// 2 or more Quickening charges (`TheBrolander.cs:200-256`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if ctx.player.special_ammo < 2 {
        ctx.player.using_special = false;
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.brolander.zapping = false;
            b.brolander.resurrecting = false;
            b.brolander.resurrect_timer = 0.0;
            punch::cancel_punch(b);
        }
        return;
    }

    // Settle airborne corpse onto solid ground while charging resurrection.
    if ctx.pos.y > -TILE * 3.0 {
        if ctx.player.grounded && !standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x) {
            ctx.player.grounded = false;
        }
        if !ctx.player.grounded {
            ctx.player.vel.x *= (1.0 - ctx.t * 10.0).max(0.0);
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

    let mut spawn_sky_zap = false;
    let mut do_zap_puff = false;
    let mut do_aura = false;
    let mut finish_resurrect = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        punch::cancel_punch(b);
        let bl = &mut b.brolander;
        bl.zapping = false;
        ctx.player.using_special = false;
        if !bl.resurrecting {
            bl.resurrecting = true;
            bl.resurrect_timer = 0.0;
            bl.level_up_zap_time = RESURRECT_DURATION + 0.5;
            bl.level_up_zap_counter = 0.0;
        }
        bl.resurrect_timer += ctx.t;
        bl.level_up_zap_time = 1.0;
        bl.level_up_zap_counter += ctx.t * 0.5;
        if bl.level_up_zap_counter > 0.2 {
            bl.level_up_zap_counter -= 0.2;
            do_zap_puff = true;
            if bl.resurrect_timer > 0.5 {
                spawn_sky_zap = true;
            }
            bl.level_up_zap_count += 1;
            if bl.level_up_zap_count.is_multiple_of(2) {
                do_aura = true;
            }
        }
        if bl.resurrect_timer >= RESURRECT_DURATION {
            finish_resurrect = true;
            bl.resurrecting = false;
            bl.resurrect_timer = 0.0;
            bl.kills = 0;
            bl.ammo = 0;
            bl.level_up_zap_time = 1.0;
            bl.level_up_zap_counter = 0.0;
        }
    }

    if spawn_sky_zap {
        let ang = -std::f32::consts::PI * 0.4
            + std::f32::consts::PI * 0.8 * next_unit(ctx.rng)
            + FRAC_PI_2;
        let dir = Vec2::new(ang.cos(), ang.sin());
        let body = Vec2::new(ctx.pos.x, ctx.pos.y + 9.0);
        let seed = next_seed(ctx.rng);
        spawn_zap(
            ctx.commands,
            body + dir * ZAP_RANGE,
            body,
            BROLANDER_ZAP,
            seed,
        );
    }

    if do_zap_puff {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
        if do_aura {
            spawn_strike(
                ctx.commands,
                "brolander_aura",
                ctx.pos + Vec2::new(0.0, 4.0),
                Vec2::new(14.0, 10.0),
                3,
                8,
                Vec2::ZERO,
            );
        }
    }

    if finish_resurrect {
        if let Some(life) = ctx.life.as_deref_mut() {
            life.dead = false;
            life.hit_applied = false;
            life.timer = 0.0;
            life.invuln = RESURRECT_INVULN;
        }
        ctx.player.vel = Vec2::new(0.0, RESURRECT_JUMP_VY);
        ctx.player.grounded = false;
        ctx.player.special_ammo = 0;
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.3);
        }
    }
}
