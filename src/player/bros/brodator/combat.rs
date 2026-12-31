//! Brodator stealth frame, charged spear throw, cloak activation, visuals, and self-destruct.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::{BodyLook, BroCtx, GunLook, damage_ground_range, rambro, spawn_strike};
use crate::player::movement::{
    apply_ground_friction, body_frame_with_flags, wall_climb_frame, wall_drag_frame,
};
use crate::player::weapons::spawn_primary_shot;
use crate::player::{
    Action, ActiveSpecialBuffs, BODY_SIZE, GRAVITY, Player, PlayerLife, TERRAIN_HALF,
};
use crate::terrain::{move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    BEEP_INITIAL_INTERVAL, BEEP_INTERVAL_DEC, BEEP_MIN_INTERVAL, BrodatorState, EXTRA_GLITCH,
    GLITCH_STEP, PredabroSpearState, SELF_DESTRUCT_DAMAGE, SELF_DESTRUCT_FORCE,
    SELF_DESTRUCT_RADIUS, SELF_DESTRUCT_UNIT_X, SELF_DESTRUCT_UNIT_Y, SPEAR_CHARGE_THRESHOLD,
    SPEAR_CHARGED_CRUSH, SPEAR_CHARGED_DAMAGE, SPEAR_CHARGED_PENETRATIONS, SPEAR_CHARGED_SPEED,
    SPEAR_CRUSH, SPEAR_DAMAGE, SPEAR_FIRE_DELAY, SPEAR_LIFE, SPEAR_PENETRATIONS, SPEAR_SPEED,
    SPEAR_THROW_TIME, STEALTH_DURATION, next_rand01,
};

/// 8-level grey stealth tint (`Predabro.RunStealthGlitch`, `Predabro.cs:324-328`).
pub(crate) fn stealth_glitch_color(st: &BrodatorState) -> Color {
    let grey = 0.25 + (st.glitch_frame as f32 / 8.0) * 0.5;
    Color::srgba(grey, grey, grey, 1.0)
}

/// Per-frame stealth timer and 8-level grey glitch step (`Predabro.cs:316-329`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let st = &mut b.brodator;
    if st.stealth_time > 0.0 {
        st.stealth_time = (st.stealth_time - ctx.t).max(0.0);
        st.glitch_timer += ctx.t;
        if st.glitch_timer > GLITCH_STEP {
            let r = next_rand01(ctx.rng);
            st.glitch_timer = -r * GLITCH_STEP;
            let step = if (*ctx.rng & 1) == 0 { 1 } else { 2 };
            st.glitch_frame = (st.glitch_frame + step) % 8;
        }
    } else {
        st.glitch_timer = 0.0;
    }
}

/// `Predabro.RunFiring` & `FireWeapon` (`Predabro.cs:137-196`):
/// hold Fire to draw the spear, release to throw uncharged (`< 0.5 s`) or
/// charged (`>= 0.5 s`) `PredabroSpear`.
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return true;
    };
    let melee_active = b.rambro_knife_active;
    let st = &mut b.brodator;
    if st.throw_time > 0.0 {
        st.throw_time = (st.throw_time - ctx.t).max(0.0);
    }
    if st.fire_delay > 0.0 {
        st.fire_delay = (st.fire_delay - ctx.t).max(0.0);
    }
    let can_fire = !ctx.player.using_special && !melee_active && !st.scanning;
    let fire = can_fire && ctx.input.fire_held;

    if st.throw_time > 0.0 {
        if !can_fire {
            st.holding = false;
            st.charge_time = 0.0;
        }
        return true;
    }

    if fire {
        st.holding = true;
        st.charge_time += ctx.t;
        ctx.player.gun_frame = 0;
        return true;
    }

    if st.holding {
        let charged = st.charge_time >= SPEAR_CHARGE_THRESHOLD;
        st.holding = false;
        st.charge_time = 0.0;
        st.fire_delay = SPEAR_FIRE_DELAY;
        st.throw_time = SPEAR_THROW_TIME;
        ctx.player.gun_frame = 0;
        ctx.player.gun_counter = 0.0;

        let dir = ctx.player.facing;
        let origin = ctx.pos + Vec2::new(dir * 14.0, if ctx.player.ducking { 8.0 } else { 11.0 });
        let mut sp = ctx.def.projectile;
        sp.life = SPEAR_LIFE;
        let (speed, pierce, crush, tint) = if charged {
            sp.damage = SPEAR_CHARGED_DAMAGE;
            sp.max_penetrations = SPEAR_CHARGED_PENETRATIONS as u32;
            (
                SPEAR_CHARGED_SPEED,
                SPEAR_CHARGED_PENETRATIONS,
                SPEAR_CHARGED_CRUSH,
                Color::srgb(0.75, 0.96, 1.0),
            )
        } else {
            sp.damage = SPEAR_DAMAGE;
            sp.max_penetrations = SPEAR_PENETRATIONS as u32;
            (SPEAR_SPEED, SPEAR_PENETRATIONS, SPEAR_CRUSH, Color::WHITE)
        };
        let spear_e = spawn_primary_shot(
            ctx.commands,
            origin,
            Vec2::new(dir * speed, 0.0),
            sp,
            pierce,
            ctx.sprites.projectile.clone(),
            tint,
            dir < 0.0,
        );
        ctx.commands.entity(spear_e).insert(PredabroSpearState {
            crush_left: crush,
            stuck: false,
            charged,
            stuck_cell: None,
            stuck_victim: None,
            just_stuck_at: None,
        });
        emit_sfx(&mut ctx.fb.sfx, Sfx::BroPrimary);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::MuzzleFlash {
                pos: origin,
                facing: dir,
            },
        );
    }

    true
}

/// `Predabro.UseSpecial` / `TurnOnStealthMode` (`Predabro.cs:207-263`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if ctx.player.using_special && ctx.player.frame >= 7 {
        // `AnimateSpecial` ends long before the stealth does.
        ctx.player.using_special = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return true;
    };
    if !ctx.input.special_just_pressed {
        return true;
    }
    if ctx.player.special_ammo == 0 || b.brodator.scanning {
        return true;
    }
    ctx.player.special_ammo -= 1;
    let st = &mut b.brodator;
    st.stealth_time = STEALTH_DURATION;
    st.pulse_timer = 0.0;
    st.scanning = true;
    st.found_target = false;
    st.glitch_timer = 0.0;
    st.glitch_frame = 0;
    st.holding = false;
    st.charge_time = 0.0;
    st.forget_mooks_pending = true;
    st.start_scan_pending = true;
    emit_sfx(&mut ctx.fb.sfx, Sfx::BroSpecial);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::WhitePop {
            pos: ctx.pos + Vec2::new(0.0, 12.0),
        },
    );
    true
}

/// Body sprite override: uses `EXTRA_GLITCH` (`bros/26_glitch.rgba`, 32×8 grid)
/// while stealthed, or throw pose `(22, 4)` during `throw_time` (`Predabro.cs:180-182`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    let st = &b.brodator;
    if st.stealth_time > 0.0 {
        let (col, row) = if b.rambro_knife_active {
            rambro::knife_body_frame(b)
        } else if st.throw_time > 0.0 {
            (22, 4)
        } else if let Some(cell) = b.acrobatics.body_cell(player) {
            cell
        } else {
            match player.action {
                Action::WallDrag => wall_drag_frame(player.frame, player.knife_hand, player.vel.y),
                Action::WallClimb => wall_climb_frame(player.frame, player.knife_hand, 0.0),
                _ => body_frame_with_flags(player.action, player.frame, player.vel, true),
            }
        };
        return Some(BodyLook {
            sheet: Some(EXTRA_GLITCH),
            cell: (col, row.min(7)),
        });
    }
    if st.throw_time > 0.0 && !b.rambro_knife_active {
        return Some(BodyLook {
            sheet: None,
            cell: (22, 4),
        });
    }
    None
}

/// Gun sprite override (`Predabro.cs:156-184`, `256`):
/// hides gun during knife melee, stealth scanning, ladders, and wall-cling;
/// draws cell `(11, 0)` (`SetLowerLeftPixel(352, 32)`) while holding Fire.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.brodator;
    let hidden = b.rambro_knife_active
        || st.scanning
        || player.on_ladder
        || player.wall_dir != 0
        || player.using_special;
    let cell = if st.holding {
        (11, 0)
    } else if st.throw_time > 0.0 {
        (0, 0)
    } else if player.gun_frame > 0 {
        (player.gun_frame as usize, 0)
    } else if player.action == Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action.is_run() {
        ((player.frame.max(0) % 8) as usize, 1)
    } else {
        (0, 0)
    };
    GunLook {
        sheet: None,
        cell,
        size: Vec2::splat(BODY_SIZE),
        offset: Vec2::ZERO,
        hidden,
    }
}

/// `Predabro.IsAlive()` & `RunSelfDestructTimer` (`Predabro.cs:629-632, 666-672`):
/// keeps the round running (`notConsideredDead`) while `beeps <= 5` and
/// `!self_destructed`, cancelling any active stealth scan on death.
pub(crate) fn intercept_death(
    b: &mut ActiveSpecialBuffs,
    life: &mut PlayerLife,
    _player: &mut Player,
) -> bool {
    let st = &mut b.brodator;
    if st.scanning || st.stealth_time > 0.0 {
        st.scanning = false;
        st.stealth_time = 0.0;
        st.pulse_timer = 0.0;
    }
    if !st.self_destructed && st.beeps <= 5 {
        life.timer = life.timer.max(1.8);
        return true;
    }
    false
}

fn trigger_self_destruct(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        if b.brodator.self_destructed {
            return;
        }
        b.brodator.self_destructed = true;
        b.brodator.scanning = false;
        b.brodator.stealth_time = 0.0;
        b.brodator.pulse_timer = 0.0;
    }
    let pos = ctx.pos;
    // `Predabro.SelfDestructRPC` (`Predabro.cs:652-664`):
    // `MapController.DamageGround(..., 100f)` carves terrain in `100 * 0.5 = 50 px`
    // (`MapController.cs:88`), while `Map.ExplodeUnits` hits units within `(150, 133)`
    // for 25 damage and force `(100, 400)`. Do not emit a duplicate `Explosion`
    // message, which would carve terrain a second time at full radius 100.
    damage_ground_range(
        ctx.grid,
        ctx.fb,
        pos,
        SELF_DESTRUCT_RADIUS,
        SELF_DESTRUCT_DAMAGE,
    );
    spawn_strike(
        ctx.commands,
        "brodator_self_destruct",
        pos,
        Vec2::new(SELF_DESTRUCT_UNIT_X, SELF_DESTRUCT_UNIT_Y),
        SELF_DESTRUCT_DAMAGE,
        64,
        SELF_DESTRUCT_FORCE,
    );
    emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);
    emit_sfx(&mut ctx.fb.sfx, Sfx::GibSplat);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::Explosion {
            pos,
            radius: SELF_DESTRUCT_RADIUS,
        },
    );
    emit_vfx(&mut ctx.fb.vfx, VfxEvent::DistortionRing { pos });
    let strength = 0.2;
    emit_vfx(&mut ctx.fb.vfx, VfxEvent::HotFlash { pos, strength });
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::Plumes {
            pos,
            count: 6,
            speed: 250.0,
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::BloodBurst {
            pos,
            count: 14,
            big: true,
        },
    );
    if let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(1.0);
    }
}

/// `Predabro.RunSelfDestructTimer` (`Predabro.cs:605-642`):
/// ticks the accelerating self-destruct countdown while dead, attracts Mooks
/// within `(200, 100)`, reads Fire after `beeps > 1`, and detonates at beep 7.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    // Settle airborne corpse onto terrain during the self-destruct countdown.
    if ctx.player.grounded && !standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x) {
        ctx.player.grounded = false;
    }
    if !ctx.player.grounded {
        ctx.player.vel.x = apply_ground_friction(ctx.player.vel.x, ctx.t);
        ctx.player.vel.y = (ctx.player.vel.y - GRAVITY * ctx.t).max(-400.0);
        let (moved, _, hit_y) =
            move_and_collide(ctx.grid, ctx.pos, TERRAIN_HALF, ctx.player.vel * ctx.t);
        ctx.pos = moved;
        if (hit_y && ctx.player.vel.y < 0.0) || standing_on_solid(ctx.grid, moved, TERRAIN_HALF.x) {
            ctx.player.grounded = true;
            ctx.player.vel = Vec2::ZERO;
        }
    }

    let mut detonate_now = false;
    let mut beeped = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.brodator;
        if st.scanning || st.stealth_time > 0.0 {
            st.scanning = false;
            st.stealth_time = 0.0;
            st.pulse_timer = 0.0;
        }
        if st.self_destructed {
            return;
        }
        if st.beep_interval <= 0.0 {
            st.beep_interval = BEEP_INITIAL_INTERVAL;
        }
        let fire_pressed =
            ctx.input.fire_just_pressed || (ctx.input.fire_held && !st.was_dead_fire);
        st.was_dead_fire = ctx.input.fire_held;
        if fire_pressed && st.beeps > 1 {
            detonate_now = true;
        } else {
            st.beep_timer += ctx.t;
            if st.beep_timer > st.beep_interval {
                st.beeps += 1;
                st.beep_timer = 0.0;
                st.beep_interval = (st.beep_interval - BEEP_INTERVAL_DEC).max(BEEP_MIN_INTERVAL);
                st.attract_mooks_pending = true;
                st.spawn_symbol_pending = Some((st.beeps % 8).max(1));
                ctx.player.special_ammo = if st.beeps < 2 {
                    3
                } else if st.beeps < 4 {
                    2
                } else {
                    1
                };
                beeped = true;
                if st.beeps > 6 {
                    detonate_now = true;
                }
            }
        }
    }
    if beeped {
        emit_sfx(&mut ctx.fb.sfx, Sfx::TargetBeep);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::RedWarningPulse {
                pos: ctx.pos + Vec2::new(0.0, 4.0),
            },
        );
    }
    if detonate_now {
        trigger_self_destruct(ctx);
    }
}
