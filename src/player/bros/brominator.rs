//! Brominator (`id = 10`) & BroCaesar (`id = 44`) — minigun barrel spin-up,
//! brass shell ejection, ramping backward recoil (`pushBackForceM`), and spin-down.

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::BroDef;
use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::{spawn_primary_shot, spread_next};
use super::super::*;

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_minigun_firing(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    rng: &mut u32,
    new_pos: Vec2,
    fire: bool,
    fire_rate: f32,
    metal_on: bool,
    t: f32,
) {
    // `Brominator` (10) & `BroCeasar` (44) `RunFiring` / `RunGun`:
    // 1) Holding fire plays `MinigunWindup2` and spins up barrel (`0.35s`
    //    Brominator / `0.45s` BroCaesar; `1/3` in Metal Mode) before bullets fire.
    // 2) Once spun up, roars at `0.033s` (30 rps), ejects spinning brass shells,
    //    and ramps `pushBackForceM` (`1.0 -> 12.0` at `+6/s`) pushing the bro
    //    backward (and slightly upward in mid-air)!
    // 3) Releasing fire plays `MiniGunWindown` and winds the barrel down over 1.5s.
    let base_windup = if def.id == 44 { 0.45 } else { 0.35 };
    let windup_target = if metal_on {
        base_windup / 3.0
    } else {
        base_windup
    };
    let mut should_fire_bullets = false;
    let mut pushback = 1.0_f32;
    if let Some(b) = fb.buffs.as_deref_mut() {
        if fire {
            if !player.was_fire {
                b.minigun_delay = windup_target;
                b.minigun_pushback = 1.0;
                emit_sfx(&mut fb.sfx, Sfx::MinigunWindup);
            }
            b.minigun_wind_down = 1.5;
            b.minigun_wind_counter += t;
            while b.minigun_wind_counter >= 0.0334 {
                b.minigun_wind_counter -= 0.0334;
                b.minigun_wind_frame = b.minigun_wind_frame.wrapping_add(1);
            }
            if b.minigun_delay > 0.0 {
                b.minigun_delay = (b.minigun_delay - t).max(0.0);
                player.fire_counter = 0.0;
            } else {
                should_fire_bullets = true;
                b.minigun_pushback = (b.minigun_pushback + 6.0 * t).clamp(1.0, 12.0);
                pushback = b.minigun_pushback;
            }
        } else {
            if player.was_fire {
                emit_sfx(&mut fb.sfx, Sfx::MinigunWinddown);
            }
            b.minigun_pushback = 1.0;
            b.minigun_delay = windup_target;
            if b.minigun_wind_down > 0.0 {
                b.minigun_wind_down = (b.minigun_wind_down - t).max(0.0);
                b.minigun_wind_counter += t * b.minigun_wind_down;
                while b.minigun_wind_counter >= 0.0667 {
                    b.minigun_wind_counter -= 0.0667;
                    b.minigun_wind_frame = b.minigun_wind_frame.wrapping_add(1);
                }
            }
        }
    } else if fire {
        should_fire_bullets = true;
    }
    if should_fire_bullets {
        player.fire_counter += t;
        while player.fire_counter >= fire_rate {
            player.fire_counter -= fire_rate;
            player.gun_frame = 3;
            player.gun_counter = 0.0;
            let muzzle_y = if player.ducking { 6.0 } else { 8.0 };
            let jitter_y = spread_next(rng) * 0.14;
            let origin = new_pos + Vec2::new(player.facing * 12.0, muzzle_y + jitter_y);
            let vel = Vec2::new(player.facing * BULLET_SPEED, spread_next(rng) * 2.5);
            spawn_primary_shot(
                commands,
                origin,
                vel,
                def.projectile,
                1,
                sprites.projectile.clone(),
                Color::WHITE,
                player.facing < 0.0,
            );
            // `Brominator.FireWeapon`: ramping backward pushback & mid-air lift!
            let mult = if metal_on { 12.0 } else { 9.5 };
            let max_slide = if player.grounded { 160.0 } else { 220.0 };
            player.vel.x =
                (player.vel.x - player.facing * (mult * pushback)).clamp(-max_slide, max_slide);
            if !player.grounded {
                player.vel.y = (player.vel.y + (3.5 * pushback).clamp(4.0, 18.0)).min(220.0);
            }
            emit_sfx(&mut fb.sfx, Sfx::Rifle);
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::MuzzleFlash {
                    pos: origin,
                    facing: player.facing,
                },
            );
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::ShellCasing {
                    pos: origin - Vec2::new(player.facing * 5.0, 0.0),
                    facing: player.facing,
                },
            );
        }
    }
}

/// Select minigun barrel/muzzle frame (`row 0 cols 1..=7` firing, `row 1 cols 0..=14` spinning).
pub(crate) fn minigun_gun_frame(b: &ActiveSpecialBuffs, fire: bool) -> (usize, usize) {
    if fire && b.minigun_delay <= 0.0 {
        (1 + (b.minigun_wind_frame % 7), 0)
    } else if (fire && b.minigun_delay > 0.0) || b.minigun_wind_down > 0.0 {
        (b.minigun_wind_frame % 15, 1)
    } else {
        (0, 0)
    }
}
