use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::SPRITE_OFFSET_Y;
use crate::player::bros::{BroCtx, blow_doodads, damage_ground_range, spawn_strike};

use super::{
    BROC_COMBO, BrocCombo, DASH_SPEED, DashState, arm_deflect, clear_hit_flags, spawn_fader_trail,
};

const DASH_DURATION: f32 = 0.5;
const DASH_COOLDOWN: f32 = 0.55;
const DASH_INVULN: f32 = 0.3;
const DASH_TICK_STEP: f32 = 0.0333;
const DASH_FRAME_RATE: f32 = 0.025;
const DASH_GROUND_DAMAGE: i32 = 3;
const DASH_GROUND_RADIUS: f32 = 8.0;
const DASH_IMPALE_RADIUS: f32 = 16.0;
const DASH_UNIMPALE_DAMAGE: i32 = 5;
const CHIMNEY_FLIP_START: i32 = 11;

/// Starts `BrocSnipes.UseSpecial` impale dash (`BrocSnipes.cs:806-834`).
pub(super) fn start_impale_dash(ctx: &mut BroCtx, c: &mut BrocCombo) -> bool {
    if c.dash.active || c.dash.cooldown > 0.0 || ctx.player.special_ammo == 0 {
        ctx.player.using_special = false;
        return false;
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.ride = None;
    }
    clear_hit_flags(c);
    c.attack = None;
    c.attack_frame = 0;
    c.attack_counter = 0.0;
    c.x_extra = 0.0;
    c.queued = false;
    c.has_attacked = [false; 3];
    ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
    ctx.player.using_special = false;
    ctx.player.grounded = false;
    ctx.player.ducking = false;
    ctx.player.wall_dir = 0;
    ctx.player.on_ladder = false;
    c.dash = DashState {
        active: true,
        time: DASH_DURATION,
        tick: 0.0,
        lock_y: ctx.pos.y,
        target: None,
        cooldown: DASH_COOLDOWN,
        flip_frame: None,
    };
    c.dash_frame = 0;
    c.dash_frame_counter = 0.0;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(DASH_INVULN);
    }
    arm_deflect(ctx, DASH_DURATION);
    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    true
}

/// Steps `BrocSnipes` impale dash cooldown, terrain carving, first-unit impale
/// carry, and dash-end unimpale + chimney flip (`BrocSnipes.cs:428-484`).
pub(super) fn tick_impale_dash(ctx: &mut BroCtx, c: &mut BrocCombo) -> bool {
    if c.dash.cooldown > 0.0 {
        c.dash.cooldown = (c.dash.cooldown - ctx.t).max(0.0);
    }
    if !c.dash.active {
        return false;
    }

    let dir = ctx.player.facing;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(DASH_INVULN);
    }
    ctx.pos.y = c.dash.lock_y;
    ctx.player.vel = Vec2::new(DASH_SPEED * dir, 0.0);
    arm_deflect(ctx, 0.06);

    c.dash_frame_counter += ctx.t;
    while c.dash_frame_counter >= DASH_FRAME_RATE {
        c.dash_frame_counter -= DASH_FRAME_RATE;
        c.dash_frame += 1;
    }

    c.dash.time -= ctx.t;
    c.dash.tick += ctx.t;
    while c.dash.tick >= DASH_TICK_STEP {
        c.dash.tick -= DASH_TICK_STEP;
        blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);
        damage_ground_range(
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(16.0 * dir, 7.0),
            DASH_GROUND_RADIUS,
            DASH_GROUND_DAMAGE,
        );
        if c.dash.target.is_none()
            && let Some(sh) = ctx.fb.strikes.as_deref()
        {
            let probe = ctx.pos + Vec2::new(24.0 * dir, 4.0);
            if let Some(&(enemy, _)) = sh
                .enemies
                .iter()
                .find(|&&(_, feet)| feet.distance(probe) <= DASH_IMPALE_RADIUS)
            {
                c.dash.target = Some(enemy);
            }
        }
        spawn_fader_trail(ctx, c, &BROC_COMBO);
    }

    if let Some(target) = c.dash.target {
        let carry_x = ctx.pos.x + dir * 8.0;
        let carry_y = ctx.pos.y + SPRITE_OFFSET_Y;
        ctx.commands.queue(move |world: &mut World| {
            let gun_entity = if let Ok(mut e) = world.get_entity_mut(target) {
                let gun = if let Some(mut mook) = e.get_mut::<crate::doodads::Mook>() {
                    if !mook.alive {
                        return;
                    }
                    mook.vel = Vec2::ZERO;
                    mook.stun = mook.stun.max(0.15);
                    mook.grounded = false;
                    Some(mook.gun)
                } else {
                    None
                };
                if let Some(mut tf) = e.get_mut::<Transform>() {
                    tf.translation.x = carry_x;
                    tf.translation.y = carry_y;
                }
                gun
            } else {
                None
            };
            if let Some(ge) = gun_entity
                && let Ok(mut gtf) = world.get_entity_mut(ge)
                && let Some(mut tf) = gtf.get_mut::<Transform>()
            {
                tf.translation.x = carry_x;
                tf.translation.y = carry_y;
            }
        });
    }

    if c.dash.time <= 0.0 {
        c.dash.active = false;
        c.gun_frame = 0;
        if c.dash.target.take().is_some() {
            *ctx.rng = ctx.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let frac = ((*ctx.rng >> 16) as f32) / 65_535.0;
            let unimpale_vy = 250.0 + frac * 250.0;
            spawn_strike(
                ctx.commands,
                "broc_dash_unimpale",
                ctx.pos + Vec2::new(8.0 * dir, 13.0),
                Vec2::splat(16.0),
                DASH_UNIMPALE_DAMAGE,
                1,
                Vec2::new(dir * 24.0, unimpale_vy),
            );
            if let Some(sh) = ctx.fb.shake.as_deref_mut() {
                sh.add(0.6);
            }
            emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        }
        ctx.player.vel.y = ctx.def.jump_force;
        ctx.player.vel.x = 0.0;
        ctx.player.grounded = false;
        c.dash.flip_frame = Some(CHIMNEY_FLIP_START);
        c.flip_counter = 0.0;
    }

    true
}
