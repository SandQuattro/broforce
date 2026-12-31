use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::terrain::{TerrainGrid, sweep_hit_solid_cell};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::super::TERRAIN_HALF;
use super::super::{BroCtx, blow_doodads, damage_ground, spawn_strike, strike_wall};
use super::melee::{cancel_melee, start_flip_attack};
use super::{
    ENEMY_SWORD_DAMAGE, FLIP_CHAIN_WINDOW, GROUND_SWORD_DAMAGE, GUN_STEP, HORIZONTAL_KNOCK_FORCE,
    SWORD_RAY_LEN, VERTICAL_KNOCK_FORCE, WALL_IN_FRONT_ATTACK_DIST,
};

/// Runs `Xebro.RunGun` and `Xebro.StartFiring` (`Xebro.cs:130-232, 497-666`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    run_gun(ctx);

    if !ctx.player.using_special && ctx.input.fire_just_pressed {
        start_firing(ctx);
    }

    true
}

fn is_wall_in_front_of_head(grid: &TerrainGrid, pos: Vec2, dir: f32, dist: f32) -> bool {
    let from = pos + Vec2::new(0.0, 17.0);
    let to = from + Vec2::new(dir * dist, 0.0);
    sweep_hit_solid_cell(grid, from, to, Vec2::splat(1.0)).is_some()
}

/// `Xebro.StartFiring` (`Xebro.cs:147-212`).
fn start_firing(ctx: &mut BroCtx) {
    let moving_horiz = ctx.input.move_x.abs() > 0.1;
    let dir = ctx.player.facing;
    let push_dir = if ctx.input.move_x > 0.1 {
        1
    } else if ctx.input.move_x < -0.1 {
        -1
    } else {
        0
    };
    let touching_wall = push_dir != 0 && ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, push_dir);

    let (doing_melee, flipping, gun_frame) = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        b.xebro.flip_press_window = FLIP_CHAIN_WINDOW;
        (
            b.punch.active || b.xebro.flip_melee,
            b.xebro.flipping,
            b.xebro.gun_frame,
        )
    };

    if !doing_melee || !moving_horiz {
        if doing_melee && let Some(b) = ctx.fb.buffs.as_deref_mut() {
            cancel_melee(b);
        }
        if gun_frame <= 4 {
            let can_flip = moving_horiz
                && !ctx.player.on_ladder
                && ctx.player.wall_dir == 0
                && !touching_wall
                && !ctx.player.ducking
                && !is_wall_in_front_of_head(ctx.grid, ctx.pos, dir, WALL_IN_FRONT_ATTACK_DIST);
            if can_flip {
                start_flip_attack(ctx);
            } else {
                attack_with_normal_sword(ctx);
            }
        }
    } else {
        if !flipping {
            return;
        }
        if touching_wall || ctx.player.on_ladder {
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                cancel_melee(b);
            }
            attack_with_normal_sword(ctx);
            return;
        }
        // Mid-flip Fire strike (`Xebro.cs:195-204`).
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(dir * 10.0, 8.0),
            },
        );
        spawn_strike(
            ctx.commands,
            "xebro_flip",
            ctx.pos + Vec2::new(dir * 5.0, -5.0),
            Vec2::splat(19.0),
            5,
            16,
            Vec2::new(dir * 220.0, 260.0),
        );
        if let Some(b) = ctx.fb.buffs.as_deref_mut()
            && b.xebro.flip_frame > 24
        {
            b.xebro.flip_frame -= 12;
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
}

/// `Xebro.AttackWithNormalSword` + `UseFire` (`Xebro.cs:130-140, 214-224`).
fn attack_with_normal_sword(ctx: &mut BroCtx) {
    ctx.player.wall_dir = 0;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let x = &mut b.xebro;
        x.has_hit_with_wall = false;
        x.has_hit_with_slice = false;
        x.has_played_attack_hit_sound = false;
        x.gun_frame = 8;
        x.gun_counter = 0.0;
    }
}

/// `Xebro.RunGun` (`Xebro.cs:497-557`).
fn run_gun(ctx: &mut BroCtx) {
    if ctx.player.wall_dir != 0 {
        return;
    }
    let stepped_frame = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        let x = &mut b.xebro;
        if x.gun_frame <= 0 {
            return;
        }
        x.gun_counter += ctx.t;
        if x.gun_counter > GUN_STEP {
            x.gun_counter -= GUN_STEP;
            x.gun_frame = (x.gun_frame - 1).max(0);
            Some(x.gun_frame)
        } else {
            None
        }
    };

    let Some(frame) = stepped_frame else {
        return;
    };

    if frame == 6 {
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
    if frame == 5 && ctx.player.grounded {
        ctx.player.vel = Vec2::ZERO;
    }
    if frame == 4 {
        deal_sword_damage(ctx);
    } else if frame < 4 {
        let (hit_wall, hit_slice) = ctx
            .fb
            .buffs
            .as_deref()
            .map(|b| (b.xebro.has_hit_with_wall, b.xebro.has_hit_with_slice))
            .unwrap_or((false, false));
        if !hit_wall
            && !hit_slice
            && let Some(b) = ctx.fb.buffs.as_deref_mut()
        {
            // `Xebro.DeflectProjectiles` (`Xebro.cs:535, 559-564`).
            b.deflect_timer = b.deflect_timer.max(0.06);
        }
        if !hit_slice {
            // `Xebro.cs:537-542`: extra ground sweep + single enemy strike pass
            // (matches `alreadyHit` deduplication across `SwingSwordGround` / `SwingSwordEnemies`).
            let dir = ctx.player.facing;
            if damage_ground(
                ctx.grid,
                ctx.fb,
                ctx.pos + Vec2::new(18.0 * dir, 7.0),
                3.0,
                3,
            ) && let Some(b) = ctx.fb.buffs.as_deref_mut()
            {
                b.xebro.has_hit_with_wall = true;
            }
            swing_sword_enemies(ctx);
        }
    }

    let play_wall_sfx = ctx.fb.buffs.as_deref_mut().is_some_and(|b| {
        if !b.xebro.has_played_attack_hit_sound && b.xebro.has_hit_with_wall {
            b.xebro.has_played_attack_hit_sound = true;
            true
        } else {
            false
        }
    });
    if play_wall_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::TileBreakStone);
    }
}

/// `Xebro.DealSwordDamage` (`Xebro.cs:602-624`): three 32 px horizontal wall
/// rays; on hit deals `groundSwordDamage = 4`, shakes `0.15`, emits spark/puff,
/// and follows up with `SwingSwordGround`; otherwise `SwingSwordEnemies`.
fn deal_sword_damage(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let rays = [
        (
            ctx.pos + Vec2::new(-12.0 * dir, 5.5),
            ctx.pos + Vec2::new((-12.0 + SWORD_RAY_LEN) * dir, 5.5),
        ),
        (
            ctx.pos + Vec2::new(-12.0 * dir, 10.5),
            ctx.pos + Vec2::new((-12.0 + SWORD_RAY_LEN) * dir, 10.5),
        ),
        (
            ctx.pos + Vec2::new(-4.0 * dir, 5.5),
            ctx.pos + Vec2::new((-4.0 + SWORD_RAY_LEN) * dir, 5.5),
        ),
    ];

    let mut hit_pos: Option<Vec2> = None;
    blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);
    for (from, to) in rays {
        if let Some((_, _, p)) = sweep_hit_solid_cell(ctx.grid, from, to, Vec2::splat(3.0))
            && strike_wall(ctx.grid, ctx.fb, from, to, GROUND_SWORD_DAMAGE)
        {
            hit_pos = Some(p);
            break;
        }
    }

    if let Some(p) = hit_pos {
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: p });
        let first_wall_hit = ctx.fb.buffs.as_deref_mut().is_some_and(|b| {
            let first = !b.xebro.has_hit_with_wall;
            b.xebro.has_hit_with_wall = true;
            first
        });
        if first_wall_hit && let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        swing_sword_ground(ctx);
    } else {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.xebro.has_hit_with_wall = false;
        }
        swing_sword_enemies(ctx);
    }
}

/// `Xebro.SwingSwordGround` (`Xebro.cs:631-647`): extra ground damage 3 at
/// `(+18*dir, +7)` with `range = 6` (`OverlapSphere` radius `range * 0.5 = 3`
/// per `MapController.cs:88`), plus unit strike damage 4 radius 16 at `(X + 5*dir, Y)`.
fn swing_sword_ground(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let extra_hit = damage_ground(
        ctx.grid,
        ctx.fb,
        ctx.pos + Vec2::new(18.0 * dir, 7.0),
        3.0,
        3,
    );
    if extra_hit && let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.xebro.has_hit_with_wall = true;
    }
    spawn_strike(
        ctx.commands,
        "xebro_sword",
        ctx.pos + Vec2::new(5.0 * dir, 0.0),
        Vec2::splat(16.0),
        GROUND_SWORD_DAMAGE,
        16,
        Vec2::new(dir * HORIZONTAL_KNOCK_FORCE, VERTICAL_KNOCK_FORCE),
    );
}

/// `Xebro.SwingSwordEnemies` (`Xebro.cs:649-665`): union of radius 16 at
/// `(X + 8*dir, Y + 6)` and `(X + 8*dir, Y + 12)` so each target is struck
/// once per swing for `enemySwordDamage = 5`.
fn swing_sword_enemies(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    spawn_strike(
        ctx.commands,
        "xebro_sword",
        ctx.pos + Vec2::new(8.0 * dir, 9.0),
        Vec2::new(16.0, 19.0),
        ENEMY_SWORD_DAMAGE,
        16,
        Vec2::new(dir * HORIZONTAL_KNOCK_FORCE, VERTICAL_KNOCK_FORCE),
    );
}
