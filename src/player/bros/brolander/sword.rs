use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::{BroCtx, blow_doodads, spawn_strike, strike_wall};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{KILLS_PER_POWER, MAX_SPECIAL_AMMO};

const ENEMY_SWORD_DAMAGE: i32 = 4;
const DEFLECT_MAX_ENERGY: f32 = 0.45;
const DEFLECT_RECHARGE_RATE: f32 = 0.5;

/// Terrain damage scaled by Quickening charges (`TheBrolander.cs:599-608`).
fn ground_sword_damage(ammo: u8) -> i32 {
    let n = (ammo.min(MAX_SPECIAL_AMMO) as u32) * KILLS_PER_POWER;
    if n >= 25 {
        20
    } else if n >= 10 {
        10
    } else {
        5
    }
}

/// Semi-auto sword swings (`TheBrolander.cs:110-117, 317-331, 473-544`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let (zapping, punch_active) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| (b.brolander.zapping, b.punch.active))
        .unwrap_or((false, false));

    let can_fire = !ctx.player.using_special && !zapping && !punch_active;
    let fire = can_fire && ctx.input.fire_held;

    let mut do_fire_weapon = false;
    let mut wall_drag_hop = false;
    let mut ground_swing_hop = false;
    let mut synced_gun_frame = 0;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let bl = &mut b.brolander;

        // `TheBrolander.StartFiring` (`:317-331`): tap-to-swing with fast-cancel
        // at high Quickening charges (`ammo > 3` or `ammo == 5`).
        if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) {
            let ammo = ctx.player.special_ammo;
            if bl.gun_frame <= 0
                || (ammo > 3 && bl.gun_frame < 3)
                || (ammo >= MAX_SPECIAL_AMMO && bl.gun_frame < 4)
            {
                if ctx.player.grounded {
                    ground_swing_hop = true;
                }
                bl.gun_frame = 7;
                bl.gun_counter = 0.0;
                if ctx.player.wall_dir != 0 {
                    do_fire_weapon = true;
                    bl.gun_frame = 4;
                    wall_drag_hop = true;
                }
            }
        }

        // `TheBrolander.RunGun` (`:485-544`): overrides `Blade.RunGun` (no projectile).
        if !bl.zapping && !ctx.player.using_special {
            bl.deflect_energy =
                (bl.deflect_energy + ctx.t * DEFLECT_RECHARGE_RATE).min(DEFLECT_MAX_ENERGY);
            bl.deflect_counter = (bl.deflect_counter - ctx.t).max(0.0);

            if ctx.player.wall_dir == 0 && bl.gun_frame > 0 {
                if bl.deflect_counter > 0.0 {
                    b.deflect_timer = b.deflect_timer.max(bl.deflect_counter);
                }
                bl.gun_counter += ctx.t;
                if bl.gun_counter > 0.033 {
                    bl.gun_counter -= 0.0334;
                    bl.gun_frame -= 1;
                    if bl.gun_frame == 4 {
                        do_fire_weapon = true;
                    }
                    if bl.gun_frame < 0 {
                        bl.gun_frame = 0;
                    }
                }
            }
        }

        synced_gun_frame = bl.gun_frame;
    }

    if ground_swing_hop {
        ctx.player.vel.y = 95.0;
        ctx.player.vel.x += ctx.player.facing * 20.0;
        ctx.player.grounded = false;
    } else if wall_drag_hop {
        ctx.player.vel.y = 50.0;
    }

    if do_fire_weapon {
        fire_weapon(ctx);
    }

    ctx.player.gun_frame = synced_gun_frame;
    ctx.player.was_fire = fire;
    true
}

/// Sword strike at gun frame 4 (`TheBrolander.cs:523, 552-555, 611-680`, `Blade.cs:81-155`).
fn fire_weapon(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let fx = ctx.pos.x + 15.0 * dir;
    let fy = ctx.pos.y + 6.5;
    let ground_dmg = ground_sword_damage(ctx.player.special_ammo);

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brolander.deflect_counter = b.brolander.deflect_energy;
        b.brolander.deflect_energy = 0.0;
        b.deflect_timer = b.deflect_timer.max(b.brolander.deflect_counter.max(0.12));
        b.brolander.has_hit_with_slice = false;
    }

    // `Blade.TryHitWalls` with `TheBrolander.GetSwingAtGroundPosition` (`:629-632`):
    // two 19 px rays at `(fx - 12*dir, fy + 1.5)` and `(fx - 12*dir, fy + 10.5)`.
    let rays = [
        (
            Vec2::new(fx - 12.0 * dir, fy + 1.5),
            Vec2::new(fx + 7.0 * dir, fy + 1.5),
        ),
        (
            Vec2::new(fx - 12.0 * dir, fy + 10.5),
            Vec2::new(fx + 7.0 * dir, fy + 10.5),
        ),
    ];
    let hit_wall = rays
        .into_iter()
        .any(|(from, to)| strike_wall(ctx.grid, ctx.fb, from, to, ground_dmg));

    if hit_wall {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.brolander.has_hit_with_wall = true;
        }
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::TileBreakStone);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: Vec2::new(fx, fy + 1.5),
            },
        );
    } else if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brolander.has_hit_with_wall = false;
    }

    // `TheBrolander.FireWeapon` -> `Blade.FireWeapon(X + 15*dir, Y + 6.5)`
    // (`TheBrolander.cs:524, 676`, `Blade.cs:108`).
    blow_doodads(ctx.fb, ctx.pos + Vec2::new(19.0 * dir, 6.5));
    // `SwingSwordGround` delegates to `SwingSwordEnemies` (`TheBrolander.cs:552-555, 611-627`):
    // 1 base decapitation pass + 1 extra each above 5, 12, and 25 kills.
    let kills = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.brolander.kills)
        .unwrap_or(0);
    let passes = 1 + usize::from(kills > 5) + usize::from(kills > 12) + usize::from(kills > 25);
    let center = ctx.pos + Vec2::new(4.0 * dir, 4.0);
    let half = Vec2::new(14.0, 9.0);
    let force = Vec2::new(100.0 * dir, 100.0);
    for _ in 0..passes {
        spawn_strike(
            ctx.commands,
            "brolander_sword",
            center,
            half,
            ENEMY_SWORD_DAMAGE,
            1,
            force,
        );
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
}
