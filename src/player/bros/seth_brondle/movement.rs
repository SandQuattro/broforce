use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::audio::{Sfx, emit_sfx};
use crate::input::PlayerInput;
use crate::parallax::TILE;

use super::super::super::movement::solid_above;
use super::super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, CoopBuffs, GRAVITY, Player, TERRAIN_HALF,
};
use super::super::{BroCtx, Motion};
use super::{
    AIR_JUMP_DELAY, CEILING_HANG_RADIUS, FLOAT, HANG_GRACE, HANG_PRESS_GRACE, HANG_PRESS_VY,
    HANG_REACH_MAX_FALL, HANG_REACH_VY, HEAD_HEIGHT, HOVER_CANCEL_VY, HOVER_DURATION, HOVER_END_VY,
    HOVER_FRAME_RATE, HOVER_START_VY_MULT, HOVER_VX_IDLE_DAMP, HOVER_VX_MOVE_DAMP, HOVER_VY_DAMP,
    SethBrondleState, with_state,
};
use crate::coop::PlayerSlot;

/// `BrondleFly.CanCheckClimbAlongCeiling`: solid ground touches the head.
fn can_hang(ctx: &BroCtx) -> bool {
    let radius = CEILING_HANG_RADIUS - if ctx.player.vel.y > 0.0 { 2.0 } else { 0.0 };
    let head = ctx.pos + Vec2::new(0.0, HEAD_HEIGHT);
    let cell = |v: f32| ((v + TILE * 0.5) / TILE).floor() as i32;
    let touches = |col: i32, row: i32| {
        let center = Vec2::new(col as f32, row as f32) * TILE;
        let gap = ((head - center).abs() - TILE * 0.5).max(Vec2::ZERO);
        ctx.grid.is_solid(col, row) && gap.length() <= radius
    };
    !ctx.player.using_special
        && ctx.input.move_y >= 0.0
        && (cell(head.y - radius)..=cell(head.y + radius))
            .any(|row| (cell(head.x - radius)..=cell(head.x + radius)).any(|col| touches(col, row)))
}

/// Whether the ground above starts less than `reach` over the chest, `dx` aside.
fn ceiling_above(ctx: &BroCtx, dx: f32, reach: f32) -> bool {
    solid_above(ctx.grid, ctx.pos + Vec2::new(dx, 5.0), reach)
}

/// `TestVanDammeAnim.HitCeiling`: Up or Jump grabs the ceiling, and so does a
/// hero who has just swung off a wall.
pub(crate) fn hit_ceiling(b: &mut ActiveSpecialBuffs, player: &Player, input: &PlayerInput) {
    let st = &mut b.seth_brondle;
    let up = input.move_y > 0.0 || input.jump_held;
    if st.hang_grace > 0.0 || (up && input.move_y >= 0.0 && !player.using_special) {
        st.hanging = true;
        st.hovering = false;
        st.hover_time = 0.0;
        st.hovered = false;
    }
}

/// `TestVanDammeAnim.RunHanging`. Returns `false` when Seth lets go.
fn run_hanging(ctx: &mut BroCtx, st: &mut SethBrondleState, run_speed: f32) -> bool {
    let up = ctx.input.move_y > 0.0 || ctx.input.jump_held;
    // `StopLeftRightInputFromHanging`.
    let crawls = ctx.input.move_x != 0.0 && !ctx.input.fire_held;
    let player = &mut *ctx.player;
    player.jump_hold = 0.0;
    player.vel.y = if up { HANG_PRESS_VY } else { 0.0 };
    let pull = match player.frame.rem_euclid(6) {
        0 => 0.0,
        1 => 0.8,
        _ => 0.6,
    };
    let drag = if crawls { 8.0 } else { 17.0 };
    player.vel.x =
        player.vel.x.clamp(-pull * run_speed, pull * run_speed) * (1.0 - drag * ctx.t).max(0.0);
    // `AnimateHanging`.
    player.frame_rate = if crawls { 0.0667 } else { 0.045 };
    if st.crawling && !crawls {
        player.frame = 0;
        player.frame_counter = 0.0;
    }
    st.crawling = crawls;
    if up {
        st.hang_grace = HANG_PRESS_GRACE;
    }
    if !can_hang(ctx) {
        st.hang_grace = 0.0;
        return false;
    }
    ceiling_above(ctx, 4.0, HEAD_HEIGHT) || ceiling_above(ctx, -4.0, HEAD_HEIGHT)
}

/// `AnimateHanging` calls `SetSpriteOffset(0, -2)`; one more px makes up for the
/// head of the port, which is 1 px lower than [`HEAD_HEIGHT`].
pub fn lower_hanging_body(
    buffs: Res<ActiveSpecialBuffs>,
    coop_buffs: Option<Res<CoopBuffs>>,
    mut bodies: Query<(Option<&PlayerSlot>, &mut Anchor), With<Player>>,
) {
    for (slot, mut anchor) in &mut bodies {
        let s = slot.copied().unwrap_or(PlayerSlot::P1).0;
        let lower = if CoopBuffs::get(s, &buffs, coop_buffs.as_deref())
            .seth_brondle
            .hanging
        {
            3.0
        } else {
            0.0
        };
        anchor.set_if_neq(Anchor(Vec2::new(0.0, lower / BODY_SIZE)));
    }
}

/// Swings Seth round the lower edge of a wall onto the ceiling beyond it
/// (`CheckClimbAlongCeiling`, `RunCheckHanging`). Returns `true` while he rises.
fn reach_ceiling(ctx: &mut BroCtx, st: &mut SethBrondleState, left_wall: bool) -> bool {
    let dir = ctx.input.move_x;
    if left_wall && can_hang(ctx) {
        let up = ctx.input.move_y > 0.0 || ctx.input.jump_held;
        let side = dir * (TERRAIN_HALF.x + 4.0);
        if up && ceiling_above(ctx, 0.0, HEAD_HEIGHT + 16.0) {
            st.hang_grace = HANG_GRACE * 1.33;
            ctx.player.vel.y = 50.0;
        } else if dir != 0.0 && ceiling_above(ctx, side, HEAD_HEIGHT + 14.0) {
            st.hang_grace = HANG_GRACE;
            let low = ceiling_above(ctx, side, HEAD_HEIGHT - 5.0);
            ctx.player.vel.y = if low { 0.0 } else { 50.0 };
        }
    }
    if st.hang_grace <= 0.0
        || dir == 0.0
        || st.wall_side != 0
        || !can_hang(ctx)
        || !ceiling_above(ctx, dir * (TERRAIN_HALF.x + 1.0), HEAD_HEIGHT + 5.0)
    {
        return false;
    }
    let slowest = if ceiling_above(ctx, dir * 4.0, HEAD_HEIGHT + 5.0) {
        HANG_REACH_VY
    } else {
        HANG_REACH_MAX_FALL
    };
    ctx.player.vel.y = (ctx.player.vel.y - GRAVITY * ctx.t).max(slowest);
    true
}

/// Hover, ceiling hang, and custom wall-climb cadence (`BrondleFly.cs:75-124,
/// 168-211, 397-556`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    with_state(ctx, |ctx, st| {
        let jump_pressed = ctx.input.jump_just_pressed || ctx.input.jump_button_just_pressed;

        // Detect a ground/coyote/wall jump that `update.rs` just executed this frame
        // (`BrondleFly.cs:456`: `Time.time - lastJumpTime > 0.05f`).
        let just_jumped_from_surface = ((st.was_grounded || st.was_coyote) && !ctx.player.grounded)
            || ctx
                .fb
                .buffs
                .as_deref()
                .is_some_and(|b| b.acrobatics.wall_jumped);
        if just_jumped_from_surface {
            st.jump_cooldown = AIR_JUMP_DELAY;
        }

        let push = ctx.input.move_x as i32;
        let wall_side = i32::from(ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, push)) * push;
        let left_wall = std::mem::replace(&mut st.wall_side, wall_side) != 0 && wall_side == 0;

        // `BrondleFly.WallDrag` setter (`BrondleFly.cs:75-91`): wall cling ends hover
        // and refreshes `hovered` so Seth can hover again after wall-jumping.
        if ctx.player.wall_dir != 0 {
            st.hovering = false;
            st.hover_time = 0.0;
            st.hovered = false;
            st.hanging = false;
            if ctx.player.action == Action::WallClimb {
                // `BrondleFly.AnimateWallClimb` (`BrondleFly.cs:400-445`):
                // 160 px/s boost on FL8 and 0.0225 s cadence for FL < 8 (!= 1).
                if ctx.player.frame == 8 && ctx.player.vel.y > 160.0 {
                    ctx.player.vel.y = 160.0;
                }
                if ctx.player.frame < 8 && ctx.player.frame != 1 {
                    ctx.player.frame_rate = 0.0225;
                }
                st.wall_climbed = (ctx.pos.y + ctx.def.knife_climb_stab_height
                    - ctx.player.last_knife_stab_y)
                    .max(0.0);
            }
            return Motion::default();
        }

        if ctx.player.grounded || ctx.player.on_ladder {
            st.hovering = false;
            st.hover_time = 0.0;
            st.hovered = false;
            st.hanging = false;
            return Motion::default();
        }

        if st.hanging {
            st.hanging = run_hanging(ctx, st, run_speed);
            return FLOAT;
        }
        if reach_ceiling(ctx, st, left_wall) {
            return FLOAT;
        }

        // --- Hover (`BrondleFly.AirJump`, `BrondleFly.cs:454-489`). ---
        if jump_pressed && !just_jumped_from_surface && st.jump_cooldown <= 0.0 {
            if !st.hovered {
                st.hovered = true;
                st.hovering = true;
                st.hover_time = HOVER_DURATION;
                st.hover_frame = 0;
                st.hover_counter = 0.0;
                ctx.player.jump_hold = 0.0;
                ctx.player.jump_buffer = 0.0;
                ctx.player.vel.y *= HOVER_START_VY_MULT;
                emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
            } else if st.hovering && st.hover_time > 0.0 {
                st.hovering = false;
                st.hover_time = 0.0;
                ctx.player.jump_buffer = 0.0;
                ctx.player.vel.y += HOVER_CANCEL_VY;
                emit_sfx(&mut ctx.fb.sfx, Sfx::Jump);
            }
        }

        if st.hovering {
            st.hover_time -= ctx.t;
            if st.hover_time <= 0.0 {
                st.hovering = false;
                st.hover_time = 0.0;
                ctx.player.vel.y += HOVER_END_VY;
                return Motion::default();
            }
            // `BrondleFly.ApplyFallingGravity` (`BrondleFly.cs:513`): `yI *= 1 - 12*t`.
            ctx.player.vel.y *= (1.0 - HOVER_VY_DAMP * ctx.t).max(0.0);
            // `BrondleFly.CalculateMovement` / `AddSpeedLeft` / `AddSpeedRight`.
            if ctx.input.move_x == 0.0 {
                ctx.player.vel.x *= (1.0 - HOVER_VX_IDLE_DAMP * ctx.t).max(0.0);
            } else {
                ctx.player.vel.x = (st.prev_vel_x + ctx.input.move_x.signum() * run_speed * ctx.t)
                    * (1.0 - HOVER_VX_MOVE_DAMP * ctx.t).max(0.0);
            }
            // `BrondleFly.AnimateHovering` (`BrondleFly.cs:551-556`): 0.033 s cadence.
            st.hover_counter += ctx.t;
            while st.hover_counter >= HOVER_FRAME_RATE {
                st.hover_counter -= HOVER_FRAME_RATE;
                st.hover_frame += 1;
            }
            return FLOAT;
        }

        Motion::default()
    })
}
