use bevy::prelude::*;

use crate::acid::AcidSplash;
use crate::audio::{Sfx, emit_sfx};
use crate::terrain::{CellDamageResult, damage_terrain_cell, sweep_hit_solid_cell};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::super::weapons::{ring_at_wall, spawn_primary_shot};
use super::super::super::{BULLET_ANIM_RATE, Bullet};
use super::super::{BroCtx, ShotOutcome};
use super::{
    HANG_MUZZLE_DROP, OPEN_MOUTH_DURATION, SLIME_BASE_SPEED, SLIME_DROP_VX_MULT,
    SLIME_EXTRA_UNIT_DAMAGE, SLIME_GRAVITY_GROWTH, SLIME_GROUND_DAMAGE, SLIME_TOUCH_DAMAGE,
    SLIME_VY_DROP, SLIME_VY_NORMAL, SlimeEnv, SlimeShot, with_state,
};

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0x5345_5448;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

/// Primary weapon: corrosive `SlimeDrop` spit (`BrondleFly.FireWeapon`,
/// `BrondleFly.cs:102-146, 164-167`, `SlimeDrop.cs:1-200`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let fire_rate = ctx.def.fire_rate.max(0.033);
    let knife_active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active);
    let can_fire = !ctx.player.using_special && !knife_active;
    let fire = can_fire && ctx.input.fire_held;

    if !fire {
        // `BrondleFly.Update` (`BrondleFly.cs:164-167`): fast recharge when not firing.
        if ctx.player.fire_counter < fire_rate {
            ctx.player.fire_counter = (ctx.player.fire_counter + ctx.t * 2.0).min(fire_rate);
        }
        return true;
    }

    if !ctx.player.was_fire || ctx.input.fire_just_pressed {
        // `BrondleFly.StartFiring` (`BrondleFly.cs:102-106`): immediate first spit.
        ctx.player.fire_counter = fire_rate;
    }
    ctx.player.fire_counter += ctx.t;
    let mut shots = 0usize;
    while ctx.player.fire_counter >= fire_rate {
        ctx.player.fire_counter -= fire_rate;
        shots += 1;
    }

    with_state(ctx, |ctx, st| {
        for _ in 0..shots {
            let dir = ctx.player.facing;
            let hovering = st.hovering;
            let ducking = ctx.player.ducking;
            let hanging = st.hanging;
            let drop_down = ctx.input.move_y < 0.0 || (hanging && st.hang_aim <= 0.0);

            // `BrondleFly.FireWeapon` (`BrondleFly.cs:128-129`) + `TestVanDammeAnim.UseFire` (`y = Y + 8`).
            let spawn_x = ctx.pos.x
                + dir * (if hovering { 8.0 } else { 7.0 } + if ducking { 3.0 } else { 0.0 });
            let spawn_y = ctx.pos.y
                + 8.0
                + if !hovering && !ducking { 6.0 } else { 0.0 }
                + if hanging { -HANG_MUZZLE_DROP } else { 0.0 };

            let r_mult = 1.0 + next_unit(ctx.rng) * 0.1; // 1.0..1.1
            let r_spread = 0.85 + next_unit(ctx.rng) * 0.3; // 0.85..1.15
            let y_jitter = (next_unit(ctx.rng) * 2.0 - 1.0) * 20.0 * 1.2; // Random.Range(-20, 20) * 1.2
            let vx = dir
                * SLIME_BASE_SPEED
                * r_mult
                * r_spread
                * if drop_down { SLIME_DROP_VX_MULT } else { 1.0 }
                + ctx.player.vel.x * 0.7;
            let vy = y_jitter
                + if drop_down {
                    SLIME_VY_DROP
                } else {
                    SLIME_VY_NORMAL
                }
                + ctx.player.vel.y.max(0.0) * 0.5;

            // `SlimeDrop.Awake` + `SlimeDrop.HitUnits` (`SlimeDrop.cs:39, 65-69`):
            // `unitDamage = damage (5) + extraUnitDamage (6) = 11`, player hit size `3 * 2 = 6`.
            let mut pdef = ctx.def.projectile;
            pdef.damage += SLIME_EXTRA_UNIT_DAMAGE;
            pdef.size *= 2.0;

            let shot = spawn_primary_shot(
                ctx.commands,
                Vec2::new(spawn_x, spawn_y),
                Vec2::new(vx, vy),
                pdef,
                1,
                ctx.sprites.projectile.clone(),
                Color::WHITE,
                dir < 0.0,
            );
            ctx.commands.entity(shot).insert(SlimeShot);

            // Open-mouth animation for `0.2 s` (`BrondleFly.cs:134-143`).
            st.mouth_time = OPEN_MOUTH_DURATION;
            st.mouth_frame = 0;
            st.mouth_counter = 0.0;
            ctx.player.gun_frame = 3;
            ctx.player.gun_counter = 0.0;

            // Vomit muzzle puff & spit audio (`BrondleFly.cs:144-145, 213-231`).
            let puff_x = ctx.pos.x
                + dir * (if hovering { 3.0 } else { 2.0 } + if ducking { 3.0 } else { 0.0 });
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::MuzzleFlash {
                    pos: Vec2::new(puff_x, spawn_y),
                    facing: dir,
                },
            );
            emit_sfx(&mut ctx.fb.sfx, Sfx::BroPrimary);
        }
    });

    true
}

/// Damages a single solid terrain cell from slime.
pub(crate) fn slime_damage_cell(
    env: &mut SlimeEnv,
    tx: usize,
    ty: usize,
    hit_pos: Vec2,
    damage: i32,
) {
    if tx >= env.grid.width || ty >= env.grid.height {
        return;
    }
    let Some(hp) = env.terrain_hp.as_deref_mut() else {
        return;
    };
    match damage_terrain_cell(env.grid, hp, tx, ty, damage) {
        CellDamageResult::Destroyed(raw) => {
            if let Some(d) = env.dirty.as_deref_mut() {
                d.0 = true;
            }
            let wood = matches!(raw, 4 | 18);
            if let Some(sfx) = env.sfx.as_deref_mut() {
                sfx.write(if wood {
                    Sfx::TileBreakWood
                } else if matches!(raw, 2 | 8 | 21) {
                    Sfx::TileBreakStone
                } else {
                    Sfx::TileBreakDirt
                });
            }
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::TileChip {
                    pos: hit_pos,
                    wood,
                    count: 5,
                });
            }
        }
        CellDamageResult::Chipped(raw) => {
            if let Some(vfx) = env.vfx.as_deref_mut() {
                vfx.write(VfxEvent::TileChip {
                    pos: hit_pos,
                    wood: matches!(raw, 4 | 18),
                    count: 2,
                });
            }
        }
        CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
    }
}

/// Steps one `SlimeShot` (`SlimeDrop.RunProjectile` / `AdjustProjectileValues` /
/// `MakeEffects`, `SlimeDrop.cs:49-190`) inside `update_bullets`.
pub(crate) fn step_slime_shot(
    bullet: &mut Bullet,
    transform: &mut Transform,
    sprite: &mut Sprite,
    env: &mut SlimeEnv,
    world_size: Vec2,
    dt: f32,
) -> ShotOutcome {
    bullet.life -= dt;
    bullet.anim_time += dt;
    if bullet.hit_cooldown > 0.0 {
        bullet.hit_cooldown = (bullet.hit_cooldown - dt).max(0.0);
    }

    // `SlimeDrop.AdjustProjectileValues` (`SlimeDrop.cs:145-151`):
    // `xI *= 1 - t; yI *= 1 - t; yI -= gravityM * clamp(life, 0, 1) * t; gravityM += 150 * t`.
    let grav_m = bullet.def.gravity + SLIME_GRAVITY_GROWTH * bullet.anim_time;
    let drag = (1.0 - dt).max(0.0);
    bullet.vel.x *= drag;
    bullet.vel.y *= drag;
    bullet.vel.y -= grav_m * bullet.life.clamp(0.0, 1.0) * dt;

    let prev = transform.translation.truncate();
    let next = prev + bullet.vel * dt;

    let frames = bullet.def.frames.max(1);
    let frame_idx = ((bullet.anim_time / BULLET_ANIM_RATE) as usize) % frames as usize;
    sprite.rect = Some(Rect::new(
        frame_idx as f32 * bullet.def.frame_w,
        0.0,
        (frame_idx + 1) as f32 * bullet.def.frame_w,
        bullet.def.frame_h,
    ));
    if bullet.vel.length_squared() > 1.0 {
        sprite.flip_x = bullet.vel.x < 0.0;
        let ang = if bullet.vel.x >= 0.0 {
            bullet.vel.y.atan2(bullet.vel.x.max(0.01))
        } else {
            (-bullet.vel.y).atan2(-bullet.vel.x)
        };
        transform.rotation = Quat::from_rotation_z(ang);
    }

    // `SlimeDrop.RunSlimeTrail`: a puff every 3 px.
    let step = next - prev;
    if let Some(vfx) = env.vfx.as_deref_mut() {
        for puff in 0..(step.length() / 3.0) as usize {
            let behind = step.normalize_or_zero() * (5.0 + 3.0 * puff as f32);
            vfx.write(VfxEvent::SlimeTrail { pos: next - behind });
        }
    }

    if let Some((tx, ty, hit)) = sweep_hit_solid_cell(env.grid, prev, next, Vec2::splat(1.5)) {
        slime_damage_cell(env, tx, ty, hit, SLIME_TOUCH_DAMAGE);
        let pos = ring_at_wall(prev, hit, (tx, ty));
        burst_slime(
            env.commands,
            env.sfx.as_deref_mut(),
            env.vfx.as_deref_mut(),
            pos,
        );
        return ShotOutcome::Despawn;
    }

    transform.translation.x = next.x;
    transform.translation.y = next.y;
    if next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y {
        return ShotOutcome::Despawn;
    }
    if bullet.life <= 0.0 {
        burst_slime(
            env.commands,
            env.sfx.as_deref_mut(),
            env.vfx.as_deref_mut(),
            next,
        );
        return ShotOutcome::Despawn;
    }
    ShotOutcome::Keep
}

/// `SlimeDrop.MakeEffects` of `FlyVomit`.
pub(crate) fn burst_slime(
    commands: &mut Commands,
    sfx: Option<&mut Messages<Sfx>>,
    vfx: Option<&mut Messages<VfxEvent>>,
    pos: Vec2,
) {
    if let Some(sfx) = sfx {
        sfx.write(Sfx::SlimeHit);
    }
    commands.spawn((AcidSplash, Transform::from_translation(pos.extend(0.0))));
    crate::slime::burst_drop(commands, vfx, pos, SLIME_GROUND_DAMAGE);
}
