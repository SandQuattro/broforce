use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::{BroCtx, blow_doodads, damage_ground_range, spawn_strike, strike_wall};
use crate::vfx::{VfxEvent, emit_vfx};

const GROUND_SWORD_DAMAGE: i32 = 10;
const ENEMY_SWORD_DAMAGE: i32 = 8;
const DEFLECT_MAX_ENERGY: f32 = 0.45;
const DEFLECT_RECHARGE_RATE: f32 = 0.5;

/// `BroveHeart.RunGun` / `RunGunDisarmed` / `RunFiring` / `UseFire`
/// (`BroveHeart.cs:101-287, 460-652`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let throwing = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.broheart.throwing_sword || b.punch.active);
    let can_fire = !ctx.player.using_special && !throwing;
    let fire = can_fire && ctx.input.fire_held;

    let mut trigger_start_firing: Option<bool> = None;
    let mut play_hit_sound: Option<(bool, bool)> = None; // (is_slice, disarmed)
    let mut freeze_feet = false;
    let mut min_strike_vx = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let bh = &mut b.broheart;
        if !bh.disarmed {
            bh.deflect_energy =
                (bh.deflect_energy + ctx.t * DEFLECT_RECHARGE_RATE).min(DEFLECT_MAX_ENERGY);
            bh.deflect_counter = (bh.deflect_counter - ctx.t).max(0.0);

            if bh.gun_frame == 6 {
                bh.gun_counter += ctx.t;
                let step = if bh.freedom_time > 0.0 { 0.0334 } else { 0.05 };
                if bh.gun_counter > step {
                    bh.gun_counter -= step;
                    bh.gun_frame -= 1;
                }
            } else if bh.gun_frame == 5 {
                bh.gun_counter += ctx.t;
                if ctx.player.grounded {
                    freeze_feet = true;
                }
                let step = if bh.freedom_time > 0.0 { 0.034 } else { 0.125 };
                if bh.gun_counter > step {
                    bh.gun_counter -= step;
                    bh.gun_frame -= 1;
                }
            } else if bh.gun_frame > 0 {
                if !bh.has_started_firing {
                    bh.has_started_firing = true;
                    bh.deflect_counter = bh.deflect_energy;
                    bh.deflect_energy = 0.0;
                    trigger_start_firing = Some(false);
                }
                if ctx.player.grounded {
                    min_strike_vx = true;
                }
                if bh.deflect_counter > 0.0 {
                    b.deflect_timer = b.deflect_timer.max(bh.deflect_counter);
                }
                bh.gun_counter += ctx.t;
                if bh.gun_counter > 0.05 {
                    bh.gun_counter -= 0.05;
                    bh.gun_frame = (bh.gun_frame - 1).max(0);
                    if !bh.has_played_attack_hit_sound {
                        if bh.has_hit_with_slice {
                            play_hit_sound = Some((true, false));
                            bh.has_played_attack_hit_sound = true;
                        } else if bh.has_hit_with_wall {
                            play_hit_sound = Some((false, false));
                            bh.has_played_attack_hit_sound = true;
                        }
                    }
                }
            }
        } else if bh.gun_frame > 0 {
            // `RunGunDisarmed` (`BroveHeart.cs:607-652`): punches immediately on
            // frame 6, then steps down every 0.034 s.
            if !bh.has_started_firing {
                bh.has_started_firing = true;
                trigger_start_firing = Some(true);
            }
            bh.gun_counter += ctx.t;
            if bh.gun_counter > 0.034 {
                bh.gun_counter -= 0.034;
                bh.gun_frame = (bh.gun_frame - 1).max(0);
                if !bh.has_played_attack_hit_sound {
                    if bh.has_hit_with_slice {
                        play_hit_sound = Some((true, true));
                        bh.has_played_attack_hit_sound = true;
                    } else if bh.has_hit_with_wall {
                        play_hit_sound = Some((false, true));
                        bh.has_played_attack_hit_sound = true;
                    }
                }
            }
        }

        // `RunFiring` (`BroveHeart.cs:281-287`) + `UseFire` (`:101-112`):
        // prefab `fireRate = 0`, starts a new swing only when `gunFrame <= 0`.
        if fire && bh.gun_frame <= 0 {
            bh.has_hit_with_wall = false;
            bh.has_hit_with_slice = false;
            bh.has_started_firing = false;
            bh.has_played_attack_hit_sound = false;
            bh.gun_frame = 6;
            bh.gun_counter = 0.0;
        }
    }

    if freeze_feet {
        ctx.player.vel = Vec2::ZERO;
    } else if min_strike_vx {
        if ctx.player.facing < 0.0 {
            ctx.player.vel.x = ctx.player.vel.x.min(-60.0);
        } else {
            ctx.player.vel.x = ctx.player.vel.x.max(60.0);
        }
    }

    if let Some(is_disarmed) = trigger_start_firing {
        if is_disarmed {
            start_firing_disarmed(ctx);
        } else {
            start_firing_armed(ctx);
        }
    }

    if let Some((is_slice, disarmed)) = play_hit_sound {
        let sfx = match (is_slice, disarmed) {
            (true, false) => Sfx::SwordSlash,
            (false, false) => Sfx::TileBreakStone,
            (_, true) => Sfx::Melee,
        };
        emit_sfx(&mut ctx.fb.sfx, sfx);
    }

    ctx.player.was_fire = fire;
    true
}

/// Armed Claymore strike on gun frame 4 (`BroveHeart.cs:122-160, 195-225`).
fn start_firing_armed(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.deflect_timer = b.deflect_timer.max(0.12);
    }
    blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);

    // Three 36 px wall rays (`BroveHeart.cs:144`):
    // 1. (X - 12*dir, Y + 5.5) -> +36*dir
    // 2. (X - 12*dir, Y + 10.5) -> +36*dir
    // 3. (X - 4*dir, Y + 5.5) -> normalize(dir, 1) * 36
    let diag = Vec2::new(dir, 1.0).normalize() * 36.0;
    let rays = [
        (
            ctx.pos + Vec2::new(-12.0 * dir, 5.5),
            ctx.pos + Vec2::new(24.0 * dir, 5.5),
        ),
        (
            ctx.pos + Vec2::new(-12.0 * dir, 10.5),
            ctx.pos + Vec2::new(24.0 * dir, 10.5),
        ),
        (
            ctx.pos + Vec2::new(-4.0 * dir, 5.5),
            ctx.pos + Vec2::new(-4.0 * dir, 5.5) + diag,
        ),
    ];
    let hit_wall = rays
        .into_iter()
        .any(|(from, to)| strike_wall(ctx.grid, ctx.fb, from, to, GROUND_SWORD_DAMAGE));

    if hit_wall {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.broheart.has_hit_with_wall = true;
        }
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(16.0 * dir, 8.0),
            },
        );
        // `SwingSwordGround` (`BroveHeart.cs:195-210`):
        // extra ground damage 6 r=17 at (+9, +9) and 4 r=8 at (+20, +5),
        // plus unit cleave damage 10 r=20 at (+5*dir, 0), force (420*dir, 360).
        damage_ground_range(
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(9.0 * dir, 9.0),
            17.0,
            6,
        );
        damage_ground_range(
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(20.0 * dir, 5.0),
            8.0,
            4,
        );
        spawn_strike(
            ctx.commands,
            "broheart_sword",
            ctx.pos + Vec2::new(5.0 * dir, 0.0),
            Vec2::new(20.0, 20.0),
            GROUND_SWORD_DAMAGE,
            8,
            Vec2::new(dir * 420.0, 360.0),
        );
    } else {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.broheart.has_hit_with_wall = false;
        }
        // `SwingSwordEnemies` (`BroveHeart.cs:212-225`):
        // single StrikeBox spanning the union of radius 21 at `(X + 5*dir, Y + 6)`
        // and `(X + 8*dir, Y + 12)` so each target is struck once for 8 damage.
        spawn_strike(
            ctx.commands,
            "broheart_sword",
            ctx.pos + Vec2::new(6.5 * dir, 9.0),
            Vec2::new(22.5, 24.0),
            ENEMY_SWORD_DAMAGE,
            8,
            Vec2::new(dir * 420.0, 360.0),
        );
    }
}

/// Disarmed fist strike (`BroveHeart.cs:162-189, 227-255`).
fn start_firing_disarmed(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);

    let rays = [
        (
            ctx.pos + Vec2::new(-12.0 * dir, 5.5),
            ctx.pos + Vec2::new(8.0 * dir, 5.5),
        ),
        (
            ctx.pos + Vec2::new(-12.0 * dir, 10.5),
            ctx.pos + Vec2::new(8.0 * dir, 10.5),
        ),
    ];
    let hit_wall = rays
        .into_iter()
        .any(|(from, to)| strike_wall(ctx.grid, ctx.fb, from, to, 1));

    if hit_wall {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.broheart.has_hit_with_wall = true;
        }
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(8.0 * dir, 8.0),
            },
        );
        // `SwingFistGround`: damage 2, radius 12 at (X, Y), force (200*dir, 160).
        spawn_strike(
            ctx.commands,
            "broheart_fist",
            ctx.pos,
            Vec2::new(12.0, 12.0),
            2,
            8,
            Vec2::new(dir * 200.0, 160.0),
        );
    } else {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.broheart.has_hit_with_wall = false;
        }
        // `SwingFistEnemies`: damage 5, radius 12 at (X, Y + 6), force (200*dir, 160).
        spawn_strike(
            ctx.commands,
            "broheart_fist",
            ctx.pos + Vec2::new(0.0, 6.0),
            Vec2::new(12.0, 12.0),
            5,
            8,
            Vec2::new(dir * 200.0, 160.0),
        );
    }
}
