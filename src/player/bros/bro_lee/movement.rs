//! BroLee movement overrides: Dragon Kick terrain bypass, post-hit gravity pause,
//! and directional kick inertia.

use bevy::prelude::*;

use crate::parallax::TILE;
use crate::player::bros::{BroCtx, Motion};
use crate::player::{ActiveSpecialBuffs, TERRAIN_HALF};
use crate::terrain::move_and_collide;

use super::airdash::step_airdash;
use super::combo::{step_attack_frames, update_chain_boost};
use super::{
    FADER_TRAIL_INTERVAL, LEE_COMBO, dir_index, overlaps_solid, spawn_fader_trail, with_state,
};

/// Locks generic player movement/jump/fire input while the Dragon Kick special
/// chain owns BroLee (`ctx.input` still carries real directional steering).
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.bro_lee.special_active
}

/// Advances AirDash, Dragon Kick terrain-bypassing movement, post-hit gravity
/// pause, and directional combo frame progression (`BroLee.cs:145-192, 365-389`,
/// `TestVanDammeAnim.cs:7138-7260`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    with_state(ctx, |ctx, s| {
        s.combo.prev_vel_y = ctx.player.vel.y;

        // 1. Active AirDash (`TestVanDammeAnim.RunAirDashing`, `TestVanDammeAnim.cs:7138-7260`).
        if let Some(motion) = step_airdash(ctx, s, run_speed) {
            return motion;
        }

        // 2. Step directional attack frames (`ChangeFrame` before `RunMovement`).
        step_attack_frames(ctx, s);

        // `BroLee.Update` (`BroLee.cs:183-191`): continuous fader trail while `xIAttackExtra != 0`.
        if s.combo.attack.and_then(dir_index).is_some() && s.combo.x_extra != 0.0 {
            s.fader_trail_delay -= ctx.t;
            if s.fader_trail_delay < 0.0 {
                spawn_fader_trail(ctx, s);
                s.fader_trail_delay = FADER_TRAIL_INTERVAL;
            }
        }

        // 3. Special Dragon Kick movement: no gravity, no terrain collision,
        //    tracks `last_free_pos` so exit never leaves BroLee inside solid terrain
        //    (`BroLee.cs:147, 209-231, 365-389`).
        if s.special_active {
            update_chain_boost(ctx, s);
            let disp = (s.special_vel + Vec2::new(s.combo.x_extra, 0.0) + s.chain_boost) * ctx.t;
            let world_w = ctx.grid.world_size().x;
            ctx.pos.x = (ctx.pos.x + disp.x).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);
            ctx.pos.y = (ctx.pos.y + disp.y).max(-TILE * 2.0);
            if !overlaps_solid(ctx.grid, ctx.pos, TERRAIN_HALF) {
                s.last_free_pos = ctx.pos;
            }
            ctx.player.vel = Vec2::ZERO;
            ctx.player.grounded = false;
            ctx.player.ducking = false;
            ctx.player.wall_dir = 0;
            ctx.player.on_ladder = false;
            if s.combo.pause > 0.0 {
                s.combo.pause = (s.combo.pause - ctx.t).max(0.0);
            }
            return Motion {
                gravity: 0.0,
                max_fall: 1.0,
            };
        }

        // 4. Post-hit pause (`BroLee.cs:145-156, 182`): `ApplyFallingGravity` and
        //    `CanAddXSpeed` check `postAttackHitPauseTime` before `postAttackHitPauseTime -= t`.
        let paused = s.combo.pause > 0.0;
        if paused {
            s.combo.pause = (s.combo.pause - ctx.t).max(0.0);
            ctx.player.vel = Vec2::ZERO;
            return Motion {
                gravity: 0.0,
                max_fall: 1.0,
            };
        }

        let Some(idx) = s.combo.attack.and_then(dir_index) else {
            return Motion::default();
        };
        ctx.player.on_ladder = false;

        match idx {
            0 => {
                // `CanAddXSpeed` is false during `attackUpwards` (`BroLee.cs:155`).
                ctx.player.vel.x = s.prev_vel_x;
                if s.combo.attack_frame >= LEE_COMBO.strike[0] {
                    Motion {
                        gravity: 0.5,
                        max_fall: 1.0,
                    }
                } else {
                    Motion::default()
                }
            }
            1 => {
                // `CanAddXSpeed` is false during `attackDownwards` (`BroLee.cs:155`).
                ctx.player.vel.x = s.prev_vel_x;
                if s.combo.attack_frame < LEE_COMBO.strike[1] {
                    Motion {
                        gravity: 0.3,
                        max_fall: 1.0,
                    }
                } else {
                    Motion::default()
                }
            }
            _ => {
                if s.combo.x_extra.abs() > 0.0 {
                    let (moved, _, _) = move_and_collide(
                        ctx.grid,
                        ctx.pos,
                        TERRAIN_HALF,
                        Vec2::new(s.combo.x_extra * ctx.t, 0.0),
                    );
                    ctx.pos.x = moved.x;
                }
                if s.combo.attack_frame > 4 {
                    let cap = run_speed * 0.5;
                    ctx.player.vel.x = ctx.player.vel.x.clamp(-cap, cap);
                }
                if s.combo.attack_frame <= LEE_COMBO.strike[2] {
                    ctx.player.vel.y = 0.0;
                    Motion {
                        gravity: 0.0,
                        max_fall: 1.0,
                    }
                } else {
                    Motion::default()
                }
            }
        }
    })
}
