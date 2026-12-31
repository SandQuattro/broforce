use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::TERRAIN_HALF;
use crate::player::bros::{BroCtx, Motion, blow_doodads, spawn_strike, strike_wall};
use crate::terrain::move_and_collide;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    AttackDir, BROC_COMBO, BrocCombo, ComboParams, DASH_SPEED, ENEMY_HIT_RADIUS,
    UP_PRE_STRIKE_STEP, arm_deflect, clear_hit_flags, dir_index, dir_tag, spawn_fader_trail,
    unity_strike_rect, wall_ray,
};

const NEUTRAL_GROUND_DAMAGE: i32 = 2;
const NEUTRAL_HIT_CENTER: Vec2 = Vec2::new(10.0, 6.5);
const NEUTRAL_FORCE: Vec2 = Vec2::new(420.0, 360.0);
const GROUND_HIT_RADIUS: f32 = 5.0;
const DEFLECT_MAX_ENERGY: f32 = 0.45;
const DEFLECT_RECHARGE_RATE: f32 = 0.5;
const CHIMNEY_FLIP_STEP: f32 = 0.033;

fn swing_neutral_strike(ctx: &mut BroCtx, p: &ComboParams, radius: f32) {
    let dir = ctx.player.facing;
    let raw_center = ctx.pos + Vec2::new(NEUTRAL_HIT_CENTER.x * dir, NEUTRAL_HIT_CENTER.y);
    let (center, half) = unity_strike_rect(raw_center, radius);
    spawn_strike(
        ctx.commands,
        "broc_neutral",
        center,
        half,
        p.enemy_damage,
        16,
        Vec2::new(NEUTRAL_FORCE.x * dir, NEUTRAL_FORCE.y),
    );
}

pub(crate) fn fire_neutral(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    let dir = ctx.player.facing;
    clear_hit_flags(c);
    c.attack = Some(AttackDir::Neutral);
    c.has_played_attack_hit_sound = false;
    c.gun_frame = p.neutral_start;
    c.gun_counter = 0.0;
    c.deflect_counter = c.deflect_energy;
    c.deflect_energy = 0.0;
    arm_deflect(ctx, c.deflect_counter.max(0.06));
    blow_doodads(ctx.fb, ctx.pos + Vec2::new(14.0 * dir, 6.5));
    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);

    // `BrocSnipes.FireWeapon` (`BrocSnipes.cs:96-112`): dual 19 px horizontal
    // wall rays from `(X - 2*dir, Y + 12.0)` and `(X - 2*dir, Y + 17.0)`.
    let hit_wall = [12.0_f32, 17.0].into_iter().any(|y_off| {
        let from = ctx.pos + Vec2::new(-2.0 * dir, y_off);
        let to = from + Vec2::new(19.0 * dir, 0.0);
        strike_wall(ctx.grid, ctx.fb, from, to, NEUTRAL_GROUND_DAMAGE)
    });
    if hit_wall {
        if !c.has_hit_with_wall
            && let Some(sh) = ctx.fb.shake.as_deref_mut()
        {
            sh.add(0.15);
        }
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(12.0 * dir, 12.0),
            },
        );
        c.has_hit_with_wall = true;
        c.attack_has_hit = true;
        swing_neutral_strike(ctx, p, GROUND_HIT_RADIUS);
    } else {
        c.has_hit_with_wall = false;
        swing_neutral_strike(ctx, p, ENEMY_HIT_RADIUS);
    }
}

fn stop_attack(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    c.attack = None;
    c.attack_frame = 0;
    c.attack_counter = 0.0;
    c.x_extra = 0.0;
    ctx.player.using_special = false;
    if ctx.player.grounded {
        c.has_attacked = [false; 3];
    }
    if c.queued {
        c.queued = false;
        start_firing(ctx, c, p);
    }
}

fn start_firing(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    c.queued = false;
    c.has_played_attack_hit_sound = false;
    c.has_hit_with_wall = false;
    c.has_hit_with_slice = false;
    if ctx.player.grounded {
        c.has_attacked = [false; 3];
    }

    // Queue follow-up if Fire is pressed before `strike + 1` (`BrocSnipes.cs:346-349`).
    if let Some(active_dir) = c.attack
        && let Some(idx) = dir_index(active_dir)
        && c.attack_frame < p.strike[idx] + 1
    {
        c.queued = true;
        return;
    }

    let up = ctx.input.move_y > 0.1;
    let down = ctx.input.move_y < -0.1;
    let left = ctx.input.move_x < -0.1;
    let right = ctx.input.move_x > 0.1;

    if up && !c.has_attacked[0] {
        ctx.player.on_ladder = false;
        c.attack = Some(AttackDir::Up);
        c.attack_frame = 0;
        c.attack_counter = 0.0;
        c.x_extra = 0.0;
        c.has_attacked[0] = true;
        if ctx.player.vel.y > 50.0 {
            ctx.player.vel.y = 50.0;
        }
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(c);
    } else if down && !c.has_attacked[1] {
        ctx.player.on_ladder = false;
        ctx.player.grounded = false;
        ctx.player.ducking = false;
        c.attack = Some(AttackDir::Down);
        c.attack_frame = 0;
        c.attack_counter = 0.0;
        c.x_extra = 0.0;
        c.has_attacked[1] = true;
        ctx.player.vel.y = 150.0;
        ctx.player.vel.x = ctx.player.facing * 80.0;
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(c);
    } else if (left || right) && !c.has_attacked[2] {
        let sign = if left { -1.0 } else { 1.0 };
        ctx.player.facing = sign;
        ctx.player.on_ladder = false;
        c.attack = Some(AttackDir::Forward);
        c.attack_frame = 0;
        c.attack_counter = 0.0;
        c.has_attacked[2] = true;
        c.x_extra = sign * p.forward_extra;
        ctx.player.vel.y = 0.0;
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(c);
        spawn_fader_trail(ctx, c, p);
    } else {
        fire_neutral(ctx, c, p);
    }
}

fn step_attack_frames(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    if c.pause > 0.0 {
        c.pause = (c.pause - ctx.t).max(0.0);
        return;
    }

    // Advance post-dash chimney flip (`TestVanDammeAnim.cs:3892-3903, 4592`).
    if c.dash.flip_frame.is_some() {
        c.flip_counter += ctx.t;
        while c.flip_counter >= CHIMNEY_FLIP_STEP {
            c.flip_counter -= CHIMNEY_FLIP_STEP;
            let Some(ff) = c.dash.flip_frame else {
                break;
            };
            let next = ff - 1;
            if next <= 0 {
                c.dash.flip_frame = None;
                break;
            }
            c.dash.flip_frame = Some(next);
        }
    }

    if c.attack.and_then(dir_index).is_none() {
        return;
    }

    c.attack_counter += ctx.t;
    while let Some(cur_idx) = c.attack.and_then(dir_index) {
        let rate = if cur_idx == 0 && c.attack_frame < p.strike[0] {
            UP_PRE_STRIKE_STEP
        } else if cur_idx == 2 && c.attack_frame < p.strike[2] {
            // Pre-strike forward cadence stays `0.045 s` even when a subclass
            // overrides post-strike forward cadence (`TheBrode.cs:178-194`).
            BROC_COMBO.step[2]
        } else {
            p.step[cur_idx]
        };
        if c.attack_counter < rate {
            break;
        }
        c.attack_counter -= rate;
        c.attack_frame += 1;

        match cur_idx {
            0 => {
                // `AnimateAttackUpwards` (`BrocSnipes.cs:493-533`).
                if c.attack_frame == p.strike[0] {
                    ctx.player.vel.x = ctx.player.facing * 50.0;
                    ctx.player.vel.y = 240.0;
                    ctx.player.grounded = false;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if c.attack_frame < p.strike[0] + 2 {
                    spawn_fader_trail(ctx, c, p);
                }
                if c.queued && c.attack_frame == p.strike[0] + 1 {
                    c.queued = false;
                    start_firing(ctx, c, p);
                    break;
                }
                if c.attack_frame >= p.end[0] || (c.attack_frame == 6 && c.queued) {
                    stop_attack(ctx, c, p);
                    break;
                }
            }
            1 => {
                // `AnimateAttackDownwards` (`BrocSnipes.cs:559-592`).
                if c.attack_frame < p.strike[1] + 2 {
                    spawn_fader_trail(ctx, c, p);
                }
                if c.queued && c.attack_frame == p.strike[1] + 1 {
                    c.queued = false;
                    start_firing(ctx, c, p);
                    break;
                }
                if c.attack_frame == p.strike[1] {
                    ctx.player.vel.y = -250.0;
                    ctx.player.vel.x = ctx.player.facing * 60.0;
                    ctx.player.grounded = false;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if c.attack_frame >= p.end[1] || (c.attack_frame == 6 && c.queued) {
                    stop_attack(ctx, c, p);
                    break;
                }
            }
            _ => {
                // `AnimateAttackForwards` (`BrocSnipes.cs:594-637`).
                if c.attack_frame < p.strike[2] + 1 {
                    spawn_fader_trail(ctx, c, p);
                }
                if c.attack_frame == p.strike[2] {
                    let dir = ctx.player.facing;
                    let from = ctx.pos + Vec2::new(9.0 * dir, 6.0);
                    let to = from + Vec2::new(8.0 * dir, 0.0);
                    wall_ray(ctx, c, from, to, p.ground_damage);
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if c.attack_frame == p.strike[2] + 1 {
                    c.x_extra = 0.0;
                    if c.queued {
                        c.queued = false;
                        start_firing(ctx, c, p);
                        break;
                    }
                }
                if c.attack_frame >= p.end[2] || (c.attack_frame == 6 && c.queued) {
                    stop_attack(ctx, c, p);
                    break;
                }
            }
        }
    }
}

pub(crate) fn run_gun(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    if c.dash.active {
        return;
    }
    c.deflect_energy = (c.deflect_energy + ctx.t * DEFLECT_RECHARGE_RATE).min(DEFLECT_MAX_ENERGY);
    c.deflect_counter = (c.deflect_counter - ctx.t).max(0.0);
    if ctx.player.wall_dir != 0 || c.gun_frame <= 0 {
        return;
    }
    if c.deflect_counter > 0.0 {
        arm_deflect(ctx, 0.06);
    }
    c.gun_counter += ctx.t;
    if c.gun_counter <= p.neutral_step {
        return;
    }
    c.gun_counter -= p.neutral_step;
    c.gun_frame = (c.gun_frame - 1).max(0);
    if c.gun_frame == 0 && c.attack == Some(AttackDir::Neutral) {
        c.attack = None;
    }

    if !c.has_played_attack_hit_sound {
        if c.has_hit_with_slice {
            emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
            c.has_played_attack_hit_sound = true;
        } else if c.has_hit_with_wall {
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
            c.has_played_attack_hit_sound = true;
        }
    }
    if c.gun_frame >= 3 && !c.has_hit_with_slice {
        let radius = if c.has_hit_with_wall {
            GROUND_HIT_RADIUS
        } else {
            ENEMY_HIT_RADIUS
        };
        swing_neutral_strike(ctx, p, radius);
    }
}

/// Runs `BrocSnipes` neutral gun tick, landing/ceiling hooks, Fire input, and
/// active directional hit frames (`BrocSnipes.cs:190-430, 535-557, 737-753, 893-948`).
pub(crate) fn run_combo(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    let dir = ctx.player.facing;

    // `Land` (`BrocSnipes.cs:535-557`): downward ground rays + reset `has_attacked`.
    if ctx.player.grounded && !c.was_grounded {
        if c.attack == Some(AttackDir::Down) {
            if !c.attack_has_hit && c.attack_frame < 7 {
                let len = 18.0 + (c.prev_vel_y * ctx.t).abs();
                let from1 = ctx.pos + Vec2::new(16.5 * dir, 16.5);
                wall_ray(ctx, c, from1, from1 + Vec2::new(0.0, -len), p.ground_damage);
                if !c.attack_has_hit {
                    let from2 = ctx.pos + Vec2::new(5.5 * dir, 16.5);
                    wall_ray(ctx, c, from2, from2 + Vec2::new(0.0, -len), p.ground_damage);
                }
            }
            c.attack = None;
            c.attack_frame = 0;
            c.attack_counter = 0.0;
        }
        c.has_attacked = [false; 3];
        c.dash.flip_frame = None;
    } else if ctx.player.grounded && c.attack.is_none() {
        c.has_attacked = [false; 3];
    }

    // `HitCeiling` (`BrocSnipes.cs:737-753`): upward ground rays on ceiling bonk
    // (`update.rs:948` zeroes `vel.y` from a large positive `prev_vel_y`).
    if c.attack == Some(AttackDir::Up)
        && c.prev_vel_y > 25.0
        && ctx.player.vel.y == 0.0
        && !ctx.player.grounded
    {
        if !c.attack_has_hit && c.attack_frame < 7 {
            let len = 18.0 + (c.prev_vel_y * ctx.t).abs();
            let from1 = ctx.pos + Vec2::new(16.5 * dir, 2.0);
            wall_ray(ctx, c, from1, from1 + Vec2::new(0.0, len), p.ground_damage);
            if !c.attack_has_hit {
                let from2 = ctx.pos + Vec2::new(4.5 * dir, 2.0);
                wall_ray(ctx, c, from2, from2 + Vec2::new(0.0, len), p.ground_damage);
            }
        }
        c.attack = None;
        c.attack_frame = 0;
        c.attack_counter = 0.0;
    }

    c.was_grounded = ctx.player.grounded;

    run_gun(ctx, c, p);

    if c.dash.active {
        return;
    }

    if !ctx.player.using_special && ctx.input.fire_just_pressed {
        start_firing(ctx, c, p);
    }

    let Some(active_dir) = c.attack else {
        return;
    };
    let Some(idx) = dir_index(active_dir) else {
        return;
    };

    // Pre-strike projectile deflection (`BrocSnipes.cs:195-208`).
    if !c.attack_has_hit && c.attack_frame >= p.strike[idx] - 1 {
        arm_deflect(ctx, 0.06);
    }

    let max_active = match idx {
        0 => 5, // Up: 2..=5 (`BrocSnipes.cs:234`)
        1 => 6, // Down: 3..=6 (`BrocSnipes.cs:260`)
        _ => 5, // Forward: 3..=5 (`BrocSnipes.cs:209`)
    };
    if c.attack_frame < p.strike[idx] || c.attack_frame > max_active {
        return;
    }

    let cur_dir = ctx.player.facing;
    blow_doodads(ctx.fb, ctx.pos + Vec2::X * cur_dir * 4.0);
    let raw_center = ctx.pos + Vec2::new(p.hit_center[idx].x * cur_dir, p.hit_center[idx].y);
    let (center, half) = unity_strike_rect(raw_center, ENEMY_HIT_RADIUS);
    let force = Vec2::new(p.hit_force[idx].x * cur_dir, p.hit_force[idx].y);
    if !c.has_hit_with_slice {
        spawn_strike(
            ctx.commands,
            dir_tag(idx),
            center,
            half,
            p.enemy_damage,
            16,
            force,
        );
    }

    if !c.attack_has_hit {
        arm_deflect(ctx, 0.06);
        match idx {
            0 => {
                // Up wall rays: (0.5*dir, 1) and (1*dir, 0.5), 12 px (`BrocSnipes.cs:254-255`).
                let from = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                let r1 = Vec2::new(0.5 * cur_dir, 1.0).normalize() * 12.0;
                let r2 = Vec2::new(cur_dir, 0.5).normalize() * 12.0;
                wall_ray(ctx, c, from, from + r1, p.ground_damage);
                wall_ray(ctx, c, from, from + r2, p.ground_damage);
            }
            1 => {
                // Down wall rays: (0.4*dir, -1) 14 px, (0.8*dir, -0.2) 12 px (`BrocSnipes.cs:280-281`).
                let from = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                let r1 = Vec2::new(0.4 * cur_dir, -1.0).normalize() * 14.0;
                let r2 = Vec2::new(0.8 * cur_dir, -0.2).normalize() * 12.0;
                wall_ray(ctx, c, from, from + r1, p.ground_damage);
                wall_ray(ctx, c, from, from + r2, p.ground_damage);
            }
            _ => {
                // Forward wall rays: 9 px at +6 and +12 (`BrocSnipes.cs:229-230`).
                let f1 = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                let f2 = ctx.pos + Vec2::new(3.0 * cur_dir, 12.0);
                wall_ray(
                    ctx,
                    c,
                    f1,
                    f1 + Vec2::new(9.0 * cur_dir, 0.0),
                    p.ground_damage,
                );
                wall_ray(
                    ctx,
                    c,
                    f2,
                    f2 + Vec2::new(9.0 * cur_dir, 0.0),
                    p.ground_damage,
                );
            }
        }
    }
}

/// Applies `BrocSnipes` attack-frame progression, `xIAttackExtra`, dash velocity
/// lock, and directional gravity multipliers (`BrocSnipes.cs:441-485, 639-782`).
pub(crate) fn combo_movement(
    ctx: &mut BroCtx,
    c: &mut BrocCombo,
    p: &ComboParams,
    run_speed: f32,
) -> Motion {
    c.prev_vel_y = ctx.player.vel.y;

    if c.dash.active {
        let dir = ctx.player.facing;
        ctx.player.vel = Vec2::new(DASH_SPEED * dir, 0.0);
        ctx.pos.y = c.dash.lock_y;
        ctx.player.grounded = false;
        ctx.player.ducking = false;
        ctx.player.wall_dir = 0;
        ctx.player.on_ladder = false;
        return Motion {
            gravity: 0.0,
            max_fall: 1.0,
        };
    }

    // Advance directional attack frames & chimney flip before `move_and_collide`,
    // matching Unity's `ChangeFrame` -> `RunMovement` -> `RunFiring` order.
    step_attack_frames(ctx, c, p);

    let Some(active_dir) = c.attack else {
        return Motion::default();
    };
    let Some(idx) = dir_index(active_dir) else {
        return Motion::default();
    };

    ctx.player.on_ladder = false;

    match idx {
        0 => {
            if c.attack_frame >= p.strike[0] {
                Motion {
                    gravity: 0.5,
                    max_fall: 1.0,
                }
            } else {
                Motion::default()
            }
        }
        1 => {
            if c.attack_frame < p.strike[1] {
                Motion {
                    gravity: 0.3,
                    max_fall: 1.0,
                }
            } else {
                Motion::default()
            }
        }
        _ => {
            if c.x_extra.abs() > 0.0 {
                let (moved, _, _) = move_and_collide(
                    ctx.grid,
                    ctx.pos,
                    TERRAIN_HALF,
                    Vec2::new(c.x_extra * ctx.t, 0.0),
                );
                ctx.pos.x = moved.x;
            }
            if c.attack_frame > 4 {
                let cap = run_speed * 0.5;
                ctx.player.vel.x = ctx.player.vel.x.clamp(-cap, cap);
            }
            if c.attack_frame <= p.strike[2] {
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
}

/// Returns the active body sprite cell `(col, row)` for dash, post-dash chimney
/// flip, or directional combo attack (`BrocSnipes.cs:482, 531, 590, 635`).
pub(crate) fn combo_cell(c: &BrocCombo, p: &ComboParams) -> Option<(usize, usize)> {
    if c.dash.active {
        return Some((23 + (c.dash_frame.max(0) as usize % 2), 0));
    }
    if let Some(ff) = c.dash.flip_frame {
        let col = (22 - ff).clamp(0, 31) as usize;
        return Some((col, 6));
    }
    let idx = dir_index(c.attack?)?;
    let (base_col, base_row) = p.cells[idx];
    let row = if c.sprite_row != 0 {
        c.sprite_row as usize
    } else {
        base_row
    };
    let col = (base_col + c.attack_frame.max(0) as usize).min(31);
    Some((col, row))
}

/// Consumes `StrikeHits` for shared `BrocSnipes` neutral/directional combo
/// strikes and plays hit SFX / screen shake (`BrocSnipes.cs:156-185, 209-282`).
pub(crate) fn consume_combo_hits(ctx: &mut BroCtx, c: &mut BrocCombo) {
    let mut hit_neutral = false;
    let mut hit_dir: Option<usize> = None;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "broc_neutral" => {
                hit_neutral = true;
                false
            }
            "broc_up" => {
                hit_dir = Some(0);
                false
            }
            "broc_down" => {
                hit_dir = Some(1);
                false
            }
            "broc_fwd" => {
                hit_dir = Some(2);
                false
            }
            "broc_dash_unimpale" => false,
            _ => true,
        });
    }

    let mut do_shake = false;
    let mut do_slice_sfx = false;
    if hit_neutral {
        if !c.has_hit_with_slice {
            do_shake = true;
        }
        c.has_hit_with_slice = true;
        c.attack_has_hit = true;
        if !c.has_played_attack_hit_sound {
            c.has_played_attack_hit_sound = true;
            do_slice_sfx = true;
        }
    }
    if let Some(idx) = hit_dir {
        if !c.has_hit_with_slice {
            do_slice_sfx = true;
        }
        c.has_hit_with_slice = true;
        c.attack_has_hit = true;
        for (j, flag) in c.has_attacked.iter_mut().enumerate() {
            if j != idx {
                *flag = false;
            }
        }
    }

    if do_slice_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
    if do_shake && let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(0.15);
    }
}
