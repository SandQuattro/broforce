use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::ground_wave::{WaveKind, spawn_ground_wave};
use crate::player::bros::{BroCtx, ShockWaveState, blow_doodads, spawn_strike, strike_wall};
use crate::player::weapons::spawn_primary_shot;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{HEAD_HEIGHT, SlamPhase, spawn_air_giant_wave};

const GROUND_SWORD_DAMAGE: i32 = 3;

/// `BronanTheBrobarian.StartFiring` / `ReleaseFire` / `RunGun` / `FireWeapon`
/// (`BronanTheBrobarian.cs:172-204, 324-466`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let (slam_idle, smash_active, stamp_ready) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.bronan.slam == SlamPhase::Idle,
                b.bronan.smash.active,
                b.bronan.stamp_delay <= 0.0,
            )
        })
        .unwrap_or((true, false, true));

    let can_fire = !ctx.player.using_special && slam_idle && !smash_active && stamp_ready;
    let fire = can_fire && ctx.input.fire_held;
    let on_wall = ctx.player.wall_dir != 0;

    let mut do_fire_hold: Option<f32> = None;
    let mut show_max = false;
    let mut apply_release_hop = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let br = &mut b.bronan;

        if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) {
            br.hold_time = 0.0;
            br.has_shown_max_charge = false;
            br.charging = true;
            br.release_hop_pending = false;
            if br.gun_frame < 4 {
                br.gun_frame = 17;
                br.gun_counter = 0.0;
            }
            if on_wall {
                do_fire_hold = Some(0.0);
                br.gun_frame = 4;
            }
        }

        if !fire && ctx.player.was_fire && can_fire && ctx.player.grounded {
            if br.gun_frame >= 4 {
                br.release_hop_pending = true;
            } else {
                apply_release_hop = true;
            }
        }

        // `RunGun` returns while `WallDrag`.
        if slam_idle && !ctx.player.using_special && !smash_active && !on_wall {
            if br.gun_frame <= 0 {
                br.gun_counter = 0.0;
                br.charging = false;
            } else {
                br.gun_counter += ctx.t;
                if br.gun_counter > 0.033 {
                    let step = if br.hold_time < 0.6 {
                        0.0333
                    } else if br.hold_time < 1.6 {
                        0.0252
                    } else {
                        0.0121
                    };
                    br.gun_counter -= step;
                    br.gun_frame -= 1;
                    if br.gun_frame >= 15 {
                        br.gun_counter -= 0.05;
                    }
                    if br.gun_frame == 4 && fire {
                        br.hold_time += ctx.player.frame_rate * 5.0;
                        br.gun_frame += 5;
                        if br.hold_time >= 4.5 && !br.has_shown_max_charge {
                            br.has_shown_max_charge = true;
                            show_max = true;
                        }
                    }
                    if (4..=15).contains(&br.gun_frame) && !fire {
                        do_fire_hold = Some(br.hold_time);
                        br.gun_frame = 4;
                        br.charging = false;
                        br.hold_time = 0.0;
                        br.has_shown_max_charge = false;
                        if br.release_hop_pending {
                            br.release_hop_pending = false;
                            apply_release_hop = true;
                        }
                    }
                    if br.gun_frame <= 0 {
                        br.gun_frame = 0;
                        br.gun_counter = 0.0;
                        br.charging = false;
                    }
                }
            }
        }
    }

    if show_max {
        emit_sfx(&mut ctx.fb.sfx, Sfx::BrobocopChargeReady);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(0.0, 19.0),
            },
        );
    }

    if let Some(hold_time) = do_fire_hold {
        fire_weapon(ctx, hold_time);
    }

    if apply_release_hop {
        // `BronanTheBrobarian.cs:190-198`: `yI = 95f; xIBlast += dir * 20f;`
        // Applied after `fire_weapon` so `xIBlast` never contaminates the
        // `BulletShockWave` base `xI` term.
        ctx.player.vel.y = 95.0;
        ctx.player.vel.x += ctx.player.facing * 20.0;
        ctx.player.grounded = false;
    }

    ctx.player.was_fire = fire;
    true
}

fn fire_weapon(ctx: &mut BroCtx, hold_time: f32) {
    let dir = ctx.player.facing;
    let mash = (hold_time * 3.0).floor().max(0.0) as i32;
    let speed_factor = if hold_time > 2.0 {
        1.0
    } else if hold_time > 0.6 {
        2.0 / 3.0
    } else {
        1.0 / 3.0
    };

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.deflect_timer = b.deflect_timer.max(b.bronan.deflect_energy);
        b.bronan.deflect_energy = 0.0;
    }

    // `BronanTheBrobarian.FireWeapon` -> `Blade.FireWeapon(X + 15*dir, Y + 6.5)`
    // (`BronanTheBrobarian.cs:388, 438`, `Blade.cs:108`).
    blow_doodads(ctx.fb, ctx.pos + Vec2::new(19.0 * dir, 6.5));
    // `Blade.TryHitWalls` (`Blade.cs:109-132`): dual horizontal raycasts 19 px
    // ahead (`groundSwordDamage = 3`). If wall hit, `SwingSwordGround` deals
    // 3 dmg in radius 8 (`BronanTheBrobarian.cs:405-417`); otherwise
    // `SwingSwordEnemies` does nothing (`enemySwordDamage = 0`).
    let hit_wall = [12.0_f32, 17.0_f32].into_iter().any(|y_off| {
        strike_wall(
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(3.0 * dir, y_off),
            ctx.pos + Vec2::new(22.0 * dir, y_off),
            GROUND_SWORD_DAMAGE,
        )
    });
    if hit_wall {
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(15.0 * dir, 12.0),
            },
        );
        spawn_strike(
            ctx.commands,
            "bronan_ground_swing",
            ctx.pos + Vec2::new(0.0, 8.0),
            Vec2::new(8.0, 8.0),
            3,
            8,
            Vec2::new(dir * 820.0, 360.0),
        );
    }

    let mut pdef = ctx.def.projectile;
    pdef.damage += (mash * mash * 3).clamp(0, 30);
    if hold_time > 4.0 {
        pdef.life += 0.075;
    }
    if hold_time > 6.0 {
        pdef.life += 0.075;
    }
    let spawn_pos = Vec2::new(ctx.pos.x + 15.0 * dir, ctx.pos.y + 14.0);
    let wave_vel = Vec2::new(ctx.player.vel.x + 250.0 * speed_factor * dir, 0.0);
    let pierce = pdef.max_penetrations.max(1) as i32;
    let shot = spawn_primary_shot(
        ctx.commands,
        spawn_pos,
        wave_vel,
        pdef,
        pierce,
        ctx.sprites.projectile.clone(),
        Color::WHITE,
        dir < 0.0,
    );
    ctx.commands.entity(shot).insert(ShockWaveState {
        full_life: pdef.life,
        last_pierce: pierce,
    });

    if hold_time > 6.0 {
        spawn_air_giant_wave(
            ctx.commands,
            Vec2::new(spawn_pos.x - 12.0 * dir, ctx.pos.y + 6.5 + HEAD_HEIGHT),
            72.0,
            dir < 0.0,
            dir > 0.0,
        );
        emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);

    if mash > 2 {
        let stun_range = 48.0 + ((mash - 2).clamp(0, 11) * 8) as f32;
        spawn_ground_wave(
            ctx.commands,
            WaveKind::Stun,
            Vec2::new(ctx.pos.x - 6.0 * dir, ctx.pos.y + HEAD_HEIGHT),
            stun_range,
            dir < 0.0,
            dir > 0.0,
        );
    }
    if mash > 5
        && let Some(sh) = ctx.fb.shake.as_deref_mut()
    {
        sh.add(0.4);
    }
}
