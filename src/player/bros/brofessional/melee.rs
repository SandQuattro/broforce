use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::{BroCtx, blow_doodads, spawn_strike, strike_wall};
use crate::vfx::{VfxEvent, emit_vfx};

use super::teleport::{calculate_teleport_target, can_teleport_to, execute_teleport};
use super::{BrofessionalState, TELEPORT_LUNGE_SPEED, TeleportPhase, with_state};

const TELEPORT_OUT_RATE: f32 = 0.025;
const TELEPORT_IN_RATE: f32 = 0.033;
const MAX_TELEPORT_HOLD_FRAMES: u8 = 30;
const DIRECTION_READ_HOLD_LIMIT: u8 = 15;
const TELEPORT_MAX_SOLID: u32 = 4;
const TELEPORT_NO_TARGET_DELAY: f32 = 0.5;

const STAB_FAST_RATE: f32 = 0.025;
const STAB_SLOW_RATE: f32 = 0.033;
const STAB_FL3_EXTRA: f32 = 0.045;
const STAB_FL8_EXTRA: f32 = 0.033;
const STAB_DAMAGE: i32 = 8;
const STAB_HALF: Vec2 = Vec2::new(24.0, 24.0);
const STAB_FORCE_X: f32 = 200.0;
const STAB_TERRAIN_DAMAGE: i32 = 2;

pub(super) fn start_custom_melee(ctx: &mut BroCtx, st: &mut BrofessionalState) {
    if st.teleport != TeleportPhase::None || (st.stab_frame.is_some() && !st.stab_hit) {
        return;
    }
    if st.melee_delay > 0.0 && !ctx.player.grounded {
        return;
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.sprint.active = false;
    }
    st.pressed_down = ctx.input.move_y < -0.5;
    st.pressed_up = ctx.input.move_y > 0.5;
    let target = calculate_teleport_target(ctx, st);
    st.target = target.map(|(e, _)| e);

    let close_enough_to_stab = target.is_some_and(|(_, tpos)| {
        (tpos.x - ctx.pos.x).abs() <= 12.0 && (tpos.y - ctx.pos.y).abs() <= 12.0
    });
    let is_over_pig = ctx.fb.buffs.as_deref().is_some_and(|b| b.is_over_pig);
    if close_enough_to_stab || is_over_pig {
        st.stab_frame = Some(0);
        st.stab_counter = -0.05;
        st.stab_hit = false;
        ctx.player.vel = Vec2::ZERO;
    } else {
        st.teleport = TeleportPhase::Out;
        st.teleport_frame = 0;
        st.teleport_counter = 0.0;
        st.hold_frames = 0;
        st.dir = ctx.player.facing;
        st.stab_frame = None;
        st.stab_counter = 0.0;
        st.stab_hit = false;
        ctx.player.vel = Vec2::ZERO;
        if let Some(life) = ctx.life.as_deref_mut() {
            life.invuln = life.invuln.max(0.05);
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
    }
}

/// Starts Brofessional's stealth teleport melee (`TheBrofessional.cs:107-155`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, st| {
        start_custom_melee(ctx, st);
        true
    })
}

fn perform_knife_melee(
    ctx: &mut BroCtx,
    st: &mut BrofessionalState,
    try_terrain: bool,
    play_miss: bool,
) {
    let dir = ctx.player.facing;
    blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);
    spawn_strike(
        ctx.commands,
        "brofessional_stab",
        ctx.pos + Vec2::new(dir * 8.0, 8.0),
        STAB_HALF,
        STAB_DAMAGE,
        1,
        Vec2::new(dir * STAB_FORCE_X, 0.0),
    );
    if play_miss {
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
    if try_terrain {
        let from = ctx.pos + Vec2::new(-dir * 4.0, 4.0);
        let to = ctx.pos + Vec2::new(dir * 12.0, 4.0);
        if strike_wall(ctx.grid, ctx.fb, from, to, STAB_TERRAIN_DAMAGE) {
            st.stab_hit = true;
        }
    }
}

/// Steps Brofessional's teleport-out, teleport-in, and knife stab phases
/// (`TheBrofessional.cs:256-377`).
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    with_state(ctx, |ctx, st| match st.teleport {
        TeleportPhase::Out => {
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(0.05);
            }
            st.teleport_counter += ctx.t;
            while st.teleport_counter >= TELEPORT_OUT_RATE {
                st.teleport_counter -= TELEPORT_OUT_RATE;
                st.teleport_frame += 1;
                if st.teleport_frame == 9 && ctx.input.melee_held {
                    st.hold_frames = st.hold_frames.saturating_add(1);
                    if st.hold_frames < MAX_TELEPORT_HOLD_FRAMES {
                        st.teleport_frame -= 1;
                        ctx.player.vel = Vec2::ZERO;
                        if st.hold_frames < DIRECTION_READ_HOLD_LIMIT {
                            st.pressed_up = ctx.input.move_y > 0.5;
                            st.pressed_down = ctx.input.move_y < -0.5;
                        }
                        continue;
                    }
                }
                if st.teleport_frame >= 9 {
                    ctx.player.vel = Vec2::ZERO;
                    ctx.player.jump_hold = 0.0;

                    let mut target_pos = st.target.and_then(|te| {
                        ctx.fb
                            .strikes
                            .as_deref()
                            .and_then(|sh| sh.enemies.iter().find(|&&(e, _)| e == te))
                            .map(|&(_, p)| p)
                    });
                    if target_pos.is_none() {
                        st.target = None;
                    }
                    if let Some(tpos) = target_pos
                        && (tpos.y - ctx.pos.y).abs() < 20.0
                        && !can_teleport_to(ctx.grid, ctx.pos, tpos.x, TELEPORT_MAX_SOLID)
                    {
                        st.target = None;
                        target_pos = None;
                    }
                    if target_pos.is_none() {
                        st.melee_delay = TELEPORT_NO_TARGET_DELAY;
                    }
                    execute_teleport(ctx, st, target_pos);
                    st.teleport = TeleportPhase::In;
                    st.teleport_frame = 1;
                    st.teleport_counter = 0.0;
                    break;
                }
            }
        }
        TeleportPhase::In => {
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(0.05);
            }
            st.teleport_counter += ctx.t;
            while st.teleport_counter >= TELEPORT_IN_RATE {
                st.teleport_counter -= TELEPORT_IN_RATE;
                st.teleport_frame += 1;
                if st.teleport_frame >= 5 {
                    st.teleport = TeleportPhase::None;
                    st.teleport_frame = 0;
                    st.teleport_counter = 0.0;
                    if st.target.take().is_some() {
                        if st.dir != 0.0 {
                            ctx.player.facing = -st.dir;
                        }
                        st.stab_frame = Some(2);
                        st.stab_counter = 0.0;
                        st.stab_hit = false;
                        ctx.player.vel.x = -st.dir * TELEPORT_LUNGE_SPEED;
                        if !ctx.player.grounded {
                            perform_knife_melee(ctx, st, false, false);
                        }
                    }
                    break;
                }
            }
        }
        TeleportPhase::None => {
            if let Some(mut fl) = st.stab_frame {
                st.stab_counter += ctx.t;
                loop {
                    let rate = if fl < 4 {
                        STAB_FAST_RATE
                    } else {
                        STAB_SLOW_RATE
                    };
                    if st.stab_counter < rate {
                        break;
                    }
                    st.stab_counter -= rate;
                    fl += 1;
                    if fl == 3 {
                        st.stab_counter -= STAB_FL3_EXTRA;
                    }
                    let hit_fl = if ctx.player.grounded { 4 } else { 1 };
                    if fl == hit_fl {
                        perform_knife_melee(ctx, st, true, true);
                    } else if fl > hit_fl && !st.stab_hit {
                        perform_knife_melee(ctx, st, false, false);
                    }
                    if fl == 8 {
                        st.stab_counter -= STAB_FL8_EXTRA;
                    }
                    if fl >= 10 {
                        st.stab_frame = None;
                        st.stab_counter = 0.0;
                        st.stab_hit = false;
                        return;
                    }
                }
                st.stab_frame = Some(fl);
            }
        }
    });
}
