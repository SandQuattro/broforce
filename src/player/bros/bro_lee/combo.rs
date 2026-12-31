//! BroLee directional combo state machine, 15-hit Dragon Kick special chain, and hit consumption.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::TERRAIN_HALF;
use crate::player::bros::broc_snipes::{
    AttackDir, ENEMY_HIT_RADIUS, UP_PRE_STRIKE_STEP, arm_deflect, clear_hit_flags, fire_neutral,
    run_gun, unity_strike_rect, wall_ray,
};
use crate::player::bros::{BroCtx, blow_doodads, damage_ground_range, spawn_strike};

use super::{
    BroLeeState, DOWN_HIT_PAUSE, DOWN_POST_STRIKE_STEP, DirFlags, FORWARD_CHAIN_MISS_EXTRA,
    FORWARD_HIT_EXTRA, FORWARD_HIT_PAUSE, LEE_COMBO, SPECIAL_BOOST_DEADZONE, SPECIAL_BOOST_SPEED,
    SPECIAL_CHAIN_HITS, SPECIAL_GROUND_DAMAGE, SPECIAL_GROUND_RADIUS, SPECIAL_SEARCH_RANGE,
    UP_HIT_PAUSE, clear_airdash_active, dir_index, dir_tag, held_dirs, overlaps_solid, play_kiai,
    spawn_fader_trail, with_state,
};

fn finish_special(ctx: &mut BroCtx, s: &mut BroLeeState) {
    s.special_active = false;
    s.chain_left = 0;
    s.chain_target = None;
    s.chain_boost = Vec2::ZERO;
    s.special_vel = Vec2::ZERO;
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
    if overlaps_solid(ctx.grid, ctx.pos, TERRAIN_HALF) {
        ctx.pos = s.last_free_pos;
    }
}

fn stop_attack(ctx: &mut BroCtx, s: &mut BroLeeState) {
    let was_hit = s.has_hit_this_attack;
    let was_attacking = s.combo.attack.and_then(dir_index).is_some();
    s.has_hit_this_attack = false;
    s.combo.attack = None;
    s.combo.attack_frame = 0;
    s.combo.attack_counter = 0.0;
    s.combo.x_extra = 0.0;
    s.chain_boost = Vec2::ZERO;
    s.special_vel = Vec2::ZERO;
    if ctx.player.grounded {
        s.combo.has_attacked = [false; 3];
    }
    if !s.special_active && s.combo.queued {
        s.combo.queued = false;
        let dir_flags = held_dirs(ctx, false);
        start_firing_inner(ctx, s, dir_flags, was_attacking, was_hit);
    }
}

fn start_firing_inner(
    ctx: &mut BroCtx,
    s: &mut BroLeeState,
    dirs: DirFlags,
    from_chain: bool,
    prev_hit: bool,
) {
    s.combo.queued = false;
    s.combo.has_played_attack_hit_sound = false;
    s.combo.has_hit_with_wall = false;
    s.combo.has_hit_with_slice = false;
    clear_airdash_active(&mut s.airdash);
    if ctx.player.grounded {
        s.combo.has_attacked = [false; 3];
    }

    if s.combo.attack.and_then(dir_index).is_some() {
        s.combo.queued = true;
        return;
    }

    if dirs.up && !s.combo.has_attacked[0] {
        ctx.player.on_ladder = false;
        s.has_hit_this_attack = false;
        s.combo.pause = 0.0;
        s.combo.attack = Some(AttackDir::Up);
        s.combo.attack_frame = 0;
        s.combo.attack_counter = 0.0;
        s.combo.x_extra = 0.0;
        s.combo.has_attacked[0] = true;
        if s.special_active {
            s.special_vel = Vec2::new(0.0, s.special_vel.y.min(50.0));
        } else if ctx.player.vel.y > 50.0 {
            ctx.player.vel.y = 50.0;
        }
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(&mut s.combo);
        play_kiai(ctx, s);
    } else if dirs.down && !s.combo.has_attacked[1] {
        ctx.player.on_ladder = false;
        ctx.player.grounded = false;
        ctx.player.ducking = false;
        s.has_hit_this_attack = false;
        s.combo.pause = 0.0;
        s.combo.attack = Some(AttackDir::Down);
        s.combo.attack_frame = 0;
        s.combo.attack_counter = 0.0;
        s.combo.x_extra = 0.0;
        s.combo.has_attacked[1] = true;
        if s.special_active {
            s.special_vel = Vec2::new(0.0, -100.0);
        } else {
            ctx.player.vel = Vec2::new(ctx.player.facing * 80.0, 150.0);
        }
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(&mut s.combo);
        play_kiai(ctx, s);
    } else if (dirs.left || dirs.right) && !s.combo.has_attacked[2] {
        let sign = if dirs.left { -1.0 } else { 1.0 };
        ctx.player.facing = sign;
        ctx.player.on_ladder = false;
        s.has_hit_this_attack = false;
        s.combo.sprite_row = (s.combo.sprite_row + 1) % 2;
        s.combo.pause = 0.0;
        s.combo.attack = Some(AttackDir::Forward);
        s.combo.attack_frame = 0;
        s.combo.attack_counter = 0.0;
        s.combo.has_attacked[2] = true;
        if from_chain && !prev_hit {
            s.combo.x_extra = sign * FORWARD_CHAIN_MISS_EXTRA;
        } else if from_chain && prev_hit {
            s.combo.x_extra = sign * FORWARD_HIT_EXTRA;
            play_kiai(ctx, s);
        } else {
            s.combo.x_extra = sign * LEE_COMBO.forward_extra;
            play_kiai(ctx, s);
        }
        if s.special_active {
            s.special_vel = Vec2::ZERO;
        } else {
            ctx.player.vel.y = 0.0;
        }
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(&mut s.combo);
        spawn_fader_trail(ctx, s);
    } else {
        s.has_hit_this_attack = false;
        fire_neutral(ctx, &mut s.combo, &LEE_COMBO);
    }
}

/// Picks the next Dragon Kick target and starts the next chain step (`BroLee.cs:945-1002`).
fn use_special(ctx: &mut BroCtx, s: &mut BroLeeState) {
    if s.chain_left == 0 {
        finish_special(ctx, s);
        return;
    }

    let dirs = held_dirs(ctx, true);
    let probe = if dirs.up {
        ctx.pos + Vec2::new(0.0, SPECIAL_SEARCH_RANGE)
    } else if dirs.down {
        ctx.pos - Vec2::new(0.0, SPECIAL_SEARCH_RANGE)
    } else if dirs.right {
        ctx.pos + Vec2::new(SPECIAL_SEARCH_RANGE, 0.0)
    } else {
        ctx.pos - Vec2::new(SPECIAL_SEARCH_RANGE, 0.0)
    };

    s.chain_target = ctx.fb.strikes.as_deref().and_then(|sh| {
        sh.enemies
            .iter()
            .filter(|&&(_, pos)| pos.distance(probe) <= SPECIAL_SEARCH_RANGE)
            .min_by(|&&(_, a), &&(_, b)| {
                a.distance_squared(ctx.pos)
                    .total_cmp(&b.distance_squared(ctx.pos))
            })
            .map(|&(_, pos)| pos)
    });

    s.combo.attack = None;
    s.combo.attack_frame = 0;
    s.combo.attack_counter = 0.0;
    s.combo.has_attacked = [false; 3];
    s.has_hit_this_attack = false;
    s.chain_boost = Vec2::ZERO;
    s.special_vel = Vec2::ZERO;
    start_firing_inner(ctx, s, dirs, false, false);
    s.chain_left = s.chain_left.saturating_sub(1);
}

pub(super) fn update_chain_boost(ctx: &BroCtx, s: &mut BroLeeState) {
    s.chain_boost = Vec2::ZERO;
    if !s.special_active || s.combo.attack_has_hit {
        return;
    }
    let Some(target) = s.chain_target else {
        return;
    };
    let dx = target.x - ctx.pos.x;
    let dy = target.y - ctx.pos.y;
    if dx > SPECIAL_BOOST_DEADZONE {
        s.chain_boost.x = SPECIAL_BOOST_SPEED;
    } else if dx < -SPECIAL_BOOST_DEADZONE {
        s.chain_boost.x = -SPECIAL_BOOST_SPEED;
    }
    if dy > SPECIAL_BOOST_DEADZONE {
        s.chain_boost.y = SPECIAL_BOOST_SPEED;
    } else if dy < -SPECIAL_BOOST_DEADZONE {
        s.chain_boost.y = -SPECIAL_BOOST_SPEED;
    }
}

pub(super) fn step_attack_frames(ctx: &mut BroCtx, s: &mut BroLeeState) {
    if s.combo.attack.and_then(dir_index).is_none() {
        return;
    }

    s.combo.attack_counter += ctx.t;
    while let Some(cur_idx) = s.combo.attack.and_then(dir_index) {
        let rate = match cur_idx {
            0 if s.combo.attack_frame < LEE_COMBO.strike[0] => UP_PRE_STRIKE_STEP,
            1 if s.combo.attack_frame < LEE_COMBO.strike[1] => UP_PRE_STRIKE_STEP,
            1 if s.combo.attack_frame > 5 => DOWN_POST_STRIKE_STEP,
            _ => LEE_COMBO.step[cur_idx],
        };
        if s.combo.attack_counter < rate {
            break;
        }
        s.combo.attack_counter -= rate;
        s.combo.attack_frame += 1;

        match cur_idx {
            0 => {
                // `BroLee.AnimateAttackUpwards` (`BroLee.cs:761-827`).
                if s.combo.attack_frame == LEE_COMBO.strike[0] {
                    let v = Vec2::new(ctx.player.facing * 50.0, 240.0);
                    if s.special_active {
                        s.special_vel = v;
                    } else {
                        ctx.player.vel = v;
                    }
                    ctx.player.grounded = false;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if s.combo.attack_frame < LEE_COMBO.strike[0] + 2 {
                    spawn_fader_trail(ctx, s);
                }
                if s.combo.queued && s.combo.attack_frame == LEE_COMBO.strike[0] + 1 {
                    let prev_hit = s.has_hit_this_attack;
                    s.combo.queued = false;
                    s.combo.attack = None;
                    let dirs = held_dirs(ctx, false);
                    start_firing_inner(ctx, s, dirs, true, prev_hit);
                    break;
                }
                if s.has_hit_this_attack && s.combo.attack_frame == 6 {
                    s.combo.x_extra = 0.0;
                    s.combo.pause = UP_HIT_PAUSE;
                    s.special_vel = Vec2::ZERO;
                    ctx.player.vel = Vec2::ZERO;
                }
                if s.combo.attack_frame == 8 && s.special_active {
                    if !s.has_hit_this_attack {
                        finish_special(ctx, s);
                    } else {
                        use_special(ctx, s);
                        if s.special_active {
                            break;
                        }
                    }
                }
                if s.combo.attack_frame >= LEE_COMBO.end[0]
                    || (s.combo.attack_frame == 8 && s.combo.queued)
                {
                    stop_attack(ctx, s);
                    break;
                }
            }
            1 => {
                // `BroLee.AnimateAttackDownwards` (`BroLee.cs:616-672`).
                if s.combo.attack_frame < LEE_COMBO.strike[1] + 2 {
                    spawn_fader_trail(ctx, s);
                }
                if s.combo.queued && s.combo.attack_frame == LEE_COMBO.strike[1] + 1 {
                    let prev_hit = s.has_hit_this_attack;
                    s.combo.queued = false;
                    s.combo.attack = None;
                    let dirs = held_dirs(ctx, false);
                    start_firing_inner(ctx, s, dirs, true, prev_hit);
                    break;
                }
                if s.combo.attack_frame == LEE_COMBO.strike[1] {
                    if s.special_active {
                        if !s.has_hit_this_attack {
                            s.special_vel.y = -250.0;
                        }
                        s.special_vel.x = ctx.player.facing * 60.0;
                    } else {
                        ctx.player.vel.y = -250.0;
                        ctx.player.vel.x = ctx.player.facing * 60.0;
                    }
                    ctx.player.grounded = false;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if s.combo.attack_frame == 7 && s.special_active {
                    if !s.has_hit_this_attack {
                        finish_special(ctx, s);
                    } else {
                        use_special(ctx, s);
                        if s.special_active {
                            break;
                        }
                    }
                }
                if s.combo.attack_frame >= LEE_COMBO.end[1]
                    || (s.combo.attack_frame == 6 && s.combo.queued)
                {
                    stop_attack(ctx, s);
                    break;
                }
            }
            _ => {
                // `BroLee.AnimateAttackForwards` (`BroLee.cs:695-744`).
                if s.combo.attack_frame < LEE_COMBO.strike[2] + 1 {
                    spawn_fader_trail(ctx, s);
                }
                if s.combo.attack_frame == LEE_COMBO.strike[2] {
                    let dir = ctx.player.facing;
                    let from = ctx.pos + Vec2::new(9.0 * dir, 6.0);
                    let to = from + Vec2::new(8.0 * dir, 0.0);
                    wall_ray(ctx, &mut s.combo, from, to, LEE_COMBO.ground_damage);
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if s.combo.attack_frame == LEE_COMBO.strike[2] + 1 {
                    s.combo.x_extra = 0.0;
                }
                if s.combo.attack_frame == 8 {
                    if s.special_active {
                        if !s.has_hit_this_attack {
                            finish_special(ctx, s);
                        } else {
                            use_special(ctx, s);
                            if s.special_active {
                                break;
                            }
                        }
                    }
                    stop_attack(ctx, s);
                    break;
                }
                if s.combo.attack_frame >= LEE_COMBO.end[2] {
                    stop_attack(ctx, s);
                    break;
                }
            }
        }
    }
}

fn consume_hits(ctx: &mut BroCtx, s: &mut BroLeeState) {
    let mut hit_neutral = false;
    let mut hit_dir: Option<usize> = None;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "broc_neutral" => {
                hit_neutral = true;
                false
            }
            "bro_lee_up" => {
                hit_dir = Some(0);
                false
            }
            "bro_lee_down" => {
                hit_dir = Some(1);
                false
            }
            "bro_lee_fwd" => {
                hit_dir = Some(2);
                false
            }
            _ => true,
        });
    }

    let mut do_shake = false;
    let mut do_slice_sfx = false;
    if hit_neutral {
        if !s.combo.has_hit_with_slice {
            do_shake = true;
        }
        s.combo.has_hit_with_slice = true;
        s.combo.attack_has_hit = true;
        if !s.combo.has_played_attack_hit_sound {
            s.combo.has_played_attack_hit_sound = true;
            do_slice_sfx = true;
        }
    }
    if let Some(idx) = hit_dir {
        if !s.combo.has_hit_with_slice {
            do_slice_sfx = true;
        }
        s.combo.has_hit_with_slice = true;
        s.combo.attack_has_hit = true;
        s.has_hit_this_attack = true;
        s.combo.has_attacked = [false; 3];
        match idx {
            2 => {
                // `BroLee.RunFiring` Forward hit (`BroLee.cs:266-278`):
                // reset all directions, zero velocity & `xIAttackExtra`, pause `0.2 s`.
                s.combo.x_extra = 0.0;
                s.combo.pause = FORWARD_HIT_PAUSE;
                s.special_vel = Vec2::ZERO;
                s.chain_boost = Vec2::ZERO;
                ctx.player.vel = Vec2::ZERO;
            }
            1 => {
                // `BroLee.RunFiring` Down hit (`BroLee.cs:344-354`):
                // zero velocity & `xIAttackExtra`, pause `0.25 s`.
                s.combo.x_extra = 0.0;
                s.combo.pause = DOWN_HIT_PAUSE;
                s.special_vel = Vec2::ZERO;
                s.chain_boost = Vec2::ZERO;
                ctx.player.vel = Vec2::ZERO;
            }
            _ => {
                // `BroLee.RunFiring` Up hit (`BroLee.cs:308-315`): pause triggers at FL6.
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

/// Consumes `StrikeHits` for BroLee's neutral/directional attacks, advances
/// elapsed clock for kiai cooldown, and cancels directional attacks on knife melee.
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.rambro_knife_active
    {
        let c = &mut b.bro_lee.combo;
        c.attack = None;
        c.attack_frame = 0;
        c.attack_counter = 0.0;
        c.x_extra = 0.0;
    }
    with_state(ctx, |ctx, s| {
        s.elapsed += ctx.t;
        s.prev_vel_x = ctx.player.vel.x;
        consume_hits(ctx, s);
    });
}

/// Runs BroLee's neutral gun tick, landing/ceiling hooks, Fire input, and
/// active directional/special hitboxes (`BroLee.cs:28-107, 194-363, 391-409, 678-693`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, s| {
        let dir = ctx.player.facing;

        if !s.special_active {
            // `BroLee.Land` (`BroLee.cs:678-693`): downward ground rays + reset flags & air dashes.
            if ctx.player.grounded && !s.combo.was_grounded {
                if s.combo.attack == Some(AttackDir::Down) {
                    if !s.combo.attack_has_hit && s.combo.attack_frame < 7 {
                        let len = 18.0 + (s.combo.prev_vel_y * ctx.t).abs();
                        let from1 = ctx.pos + Vec2::new(16.5 * dir, 16.5);
                        wall_ray(
                            ctx,
                            &mut s.combo,
                            from1,
                            from1 + Vec2::new(0.0, -len),
                            LEE_COMBO.ground_damage,
                        );
                        if !s.combo.attack_has_hit {
                            let from2 = ctx.pos + Vec2::new(5.5 * dir, 16.5);
                            wall_ray(
                                ctx,
                                &mut s.combo,
                                from2,
                                from2 + Vec2::new(0.0, -len),
                                LEE_COMBO.ground_damage,
                            );
                        }
                    }
                    s.combo.attack = None;
                    s.combo.attack_frame = 0;
                    s.combo.attack_counter = 0.0;
                }
                s.combo.has_attacked = [false; 3];
                clear_airdash_active(&mut s.airdash);
                s.airdash.used = [false; 4];
            } else if ctx.player.grounded {
                if s.combo.attack.is_none() {
                    s.combo.has_attacked = [false; 3];
                }
                s.airdash.used = [false; 4];
            }

            // `BroLee.HitCeiling` (`BroLee.cs:391-409`): upward ground rays on ceiling bonk.
            if s.combo.attack == Some(AttackDir::Up)
                && s.combo.prev_vel_y > 25.0
                && ctx.player.vel.y == 0.0
                && !ctx.player.grounded
            {
                if !s.combo.attack_has_hit && s.combo.attack_frame < 7 {
                    let len = 18.0 + (s.combo.prev_vel_y * ctx.t).abs();
                    let from1 = ctx.pos + Vec2::new(16.5 * dir, 2.0);
                    wall_ray(
                        ctx,
                        &mut s.combo,
                        from1,
                        from1 + Vec2::new(0.0, len),
                        LEE_COMBO.ground_damage,
                    );
                    if !s.combo.attack_has_hit {
                        let from2 = ctx.pos + Vec2::new(4.5 * dir, 2.0);
                        wall_ray(
                            ctx,
                            &mut s.combo,
                            from2,
                            from2 + Vec2::new(0.0, len),
                            LEE_COMBO.ground_damage,
                        );
                    }
                }
                s.combo.attack = None;
                s.combo.attack_frame = 0;
                s.combo.attack_counter = 0.0;
            }
        }

        s.combo.was_grounded = ctx.player.grounded;

        run_gun(ctx, &mut s.combo, &LEE_COMBO);

        if !s.special_active && !ctx.player.using_special && ctx.input.fire_just_pressed {
            let dirs = held_dirs(ctx, false);
            start_firing_inner(ctx, s, dirs, false, false);
        }

        let Some(idx) = s.combo.attack.and_then(dir_index) else {
            return;
        };

        // `BroLee.RunFiring` (`BroLee.cs:204-207`): carve ground every tick while in special.
        if s.special_active {
            damage_ground_range(
                ctx.grid,
                ctx.fb,
                ctx.pos + Vec2::new(0.0, 4.0),
                SPECIAL_GROUND_RADIUS,
                SPECIAL_GROUND_DAMAGE,
            );
        }

        // Pre-strike projectile deflection (`BroLee.cs:233-246`).
        if !s.combo.attack_has_hit && s.combo.attack_frame >= LEE_COMBO.strike[idx] - 1 {
            arm_deflect(ctx, 0.06);
        }

        let max_active = match idx {
            0 => 5, // Up: 2..=5 (`BroLee.cs:296`)
            1 => 6, // Down: 3..=6 (`BroLee.cs:331`)
            _ => 5, // Forward: 2..=5 (`BroLee.cs:254`)
        };
        if s.combo.attack_frame < LEE_COMBO.strike[idx] || s.combo.attack_frame > max_active {
            return;
        }

        let cur_dir = ctx.player.facing;
        blow_doodads(ctx.fb, ctx.pos + Vec2::X * cur_dir * 4.0);
        let raw_center = ctx.pos
            + Vec2::new(
                LEE_COMBO.hit_center[idx].x * cur_dir,
                LEE_COMBO.hit_center[idx].y,
            );
        let (center, half) = unity_strike_rect(raw_center, ENEMY_HIT_RADIUS);
        let force = Vec2::new(
            LEE_COMBO.hit_force[idx].x * cur_dir,
            LEE_COMBO.hit_force[idx].y,
        );
        if !s.combo.has_hit_with_slice {
            spawn_strike(
                ctx.commands,
                dir_tag(idx),
                center,
                half,
                LEE_COMBO.enemy_damage,
                16,
                force,
            );
        }

        if !s.combo.attack_has_hit {
            arm_deflect(ctx, 0.06);
            match idx {
                0 => {
                    let from = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                    let r1 = Vec2::new(0.5 * cur_dir, 1.0).normalize() * 12.0;
                    let r2 = Vec2::new(cur_dir, 0.5).normalize() * 12.0;
                    wall_ray(ctx, &mut s.combo, from, from + r1, LEE_COMBO.ground_damage);
                    wall_ray(ctx, &mut s.combo, from, from + r2, LEE_COMBO.ground_damage);
                }
                1 => {
                    let from = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                    let r1 = Vec2::new(0.4 * cur_dir, -1.0).normalize() * 14.0;
                    let r2 = Vec2::new(0.8 * cur_dir, -0.2).normalize() * 12.0;
                    wall_ray(ctx, &mut s.combo, from, from + r1, LEE_COMBO.ground_damage);
                    wall_ray(ctx, &mut s.combo, from, from + r2, LEE_COMBO.ground_damage);
                }
                _ => {
                    let f1 = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                    let f2 = ctx.pos + Vec2::new(3.0 * cur_dir, 12.0);
                    wall_ray(
                        ctx,
                        &mut s.combo,
                        f1,
                        f1 + Vec2::new(9.0 * cur_dir, 0.0),
                        LEE_COMBO.ground_damage,
                    );
                    wall_ray(
                        ctx,
                        &mut s.combo,
                        f2,
                        f2 + Vec2::new(9.0 * cur_dir, 0.0),
                        LEE_COMBO.ground_damage,
                    );
                }
            }
        }
    });
    true
}

/// Starts BroLee's 15-hit Dragon Kick special chain (`BroLee.cs:829-849, 945-1002`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let knife_active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active);
    with_state(ctx, |ctx, s| {
        if s.special_active {
            ctx.player.using_special = true;
            return;
        }
        if !ctx.player.using_special {
            return;
        }
        if knife_active || ctx.player.special_ammo == 0 {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            return;
        }
        ctx.player.on_ladder = false;
        ctx.player.using_special = true;
        ctx.player.special_thrown = false;
        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
        clear_airdash_active(&mut s.airdash);
        s.special_active = true;
        s.chain_left = SPECIAL_CHAIN_HITS;
        s.last_free_pos = ctx.pos;
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        use_special(ctx, s);
    });
    true
}
