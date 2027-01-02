use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::terrain::{TerrainGrid, sweep_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::super::{Bullet, Z_BULLET};
use super::super::{BroCtx, ShotOutcome};
use super::{
    CHAKRAM_ACCEL, CHAKRAM_BOUNCES_TO_RETURN, CHAKRAM_DAMAGE, CHAKRAM_HALF, CHAKRAM_MAX_SPEED,
    CHAKRAM_OFFSCREEN_DELAY, CHAKRAM_PIERCE_POOL, CHAKRAM_RETURN_TURN_SPEED, CHAKRAM_SIZE,
    CHAKRAM_SPIN_DEG_PER_SEC, CHAKRAM_START_SPEED, ChakramState,
};

/// `Xebro.UseSpecial` / `ThrowChakram` (`Xebro.cs:465-490`, `Chakram.cs:126-143`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if !ctx.player.using_special {
        return true;
    }
    if ctx.player.frame >= 4 && !ctx.player.special_thrown {
        ctx.player.special_thrown = true;
        if ctx.player.special_ammo > 0 {
            ctx.player.special_ammo -= 1;
            throw_chakram(ctx);
        }
    }
    if ctx.player.frame >= 7 {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    true
}

fn throw_chakram(ctx: &mut BroCtx) {
    let facing = ctx.player.facing;
    let dir = Vec2::new(facing, -1.0).normalize();
    let speed = ctx.player.vel.length().max(CHAKRAM_START_SPEED);
    let vel = dir * speed;
    let origin = ctx.pos + Vec2::new(facing * 6.5, 6.5);
    let sdef = ctx.def.special;
    let pdef = bro_defs::ProjectileDef {
        class: "Chakram",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: 1,
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: CHAKRAM_DAMAGE,
        life: 20.0,
        size: CHAKRAM_SIZE,
        affect_scenery: true,
        wide: false,
        horizontal: false,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 6,
    };

    ctx.commands.spawn((
        Bullet {
            vel,
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: CHAKRAM_PIERCE_POOL,
            hit_cooldown: 0.0,
        },
        ctx.fb.slot(),
        ChakramState {
            dir,
            speed,
            bounces: 0,
            returning: false,
            hidden_for: 0.0,
            last_pierce: CHAKRAM_PIERCE_POOL,
            returning_from_offscreen: false,
            can_be_caught: false,
            spin_angle: 0.0,
            bloodiness: 0,
            bounce_fx_cooldown: 0.0,
            played_return_swoosh: false,
        },
        Sprite {
            image: ctx.sprites.special.clone().unwrap_or_default(),
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET),
    ));

    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.xebro.chakram_out = true;
    }
}

fn rotate_towards_2d(cur: Vec2, target: Vec2, max_rad: f32, max_mag_delta: f32) -> Vec2 {
    let cur_len = cur.length();
    let tgt_len = target.length();
    if cur_len < 1e-4 {
        return target.normalize_or_zero() * max_mag_delta.min(tgt_len);
    }
    if tgt_len < 1e-4 {
        return cur.normalize_or_zero() * (cur_len - max_mag_delta).max(0.0);
    }
    let cur_dir = cur / cur_len;
    let tgt_dir = target / tgt_len;
    let angle = cur_dir.angle_to(tgt_dir).clamp(-max_rad, max_rad);
    let new_dir = Vec2::from_angle(angle).rotate(cur_dir);
    let new_len = if cur_len < tgt_len {
        (cur_len + max_mag_delta).min(tgt_len)
    } else {
        (cur_len - max_mag_delta).max(tgt_len)
    };
    new_dir * new_len
}

fn try_return_from_offscreen(
    grid: &TerrainGrid,
    pfeet: Vec2,
    world_size: Vec2,
) -> Option<(Vec2, Vec2)> {
    let target = Vec2::new(pfeet.x, pfeet.y + 6.0);
    let dist = 160.0_f32.min(world_size.x * 0.45).max(48.0);
    for deg in (0..360).step_by(6) {
        let rad = (deg as f32).to_radians();
        let ray_dir = Vec2::new(rad.cos(), rad.sin());
        let spawn = target + ray_dir * dist;
        if spawn.x < 8.0
            || spawn.y < 8.0
            || spawn.x > world_size.x - 8.0
            || spawn.y > world_size.y - 8.0
        {
            continue;
        }
        if !sweep_solid_centered(grid, target, spawn, CHAKRAM_HALF) {
            return Some((spawn, -ray_dir));
        }
    }
    // Fallback: return directly from just above Xebro if fully boxed in.
    let fallback = Vec2::new(
        (target.x + 24.0).clamp(8.0, (world_size.x - 8.0).max(8.0)),
        (target.y + 16.0).clamp(8.0, (world_size.y - 8.0).max(8.0)),
    );
    let dir = (target - fallback).normalize_or_zero();
    Some((
        fallback,
        if dir.length_squared() > 0.0 {
            dir
        } else {
            Vec2::NEG_X
        },
    ))
}

/// Advances Xebro's Chakram by `dt` (`Chakram.cs:105-458`):
/// - despawns when Xebro dies (`player_feet.is_none()`);
/// - never expires (`RunLife`);
/// - accelerates `140 -> 200` at `400 px/s²` and spins at `-2000 deg/s`;
/// - bounces off terrain with steep-angle correction, returning after 6 bounces
///   or after hitting a unit (`bullet.pierce_left < cs.last_pierce`);
/// - hides for `1.5 s` when off-screen before returning from a clear angle;
/// - returns `ShotOutcome::Caught` when `bounces > 1 || returning` and
///   `|dx| < 9 && |dy| < 14` from `(X, Y + 10)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_chakram(
    bullet: &mut Bullet,
    cs: &mut ChakramState,
    transform: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    player_feet: Option<Vec2>,
    world_size: Vec2,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) -> ShotOutcome {
    let Some(pfeet) = player_feet else {
        return ShotOutcome::Despawn;
    };

    // Never expires (`Chakram.RunLife`, `Chakram.cs:234-238`).
    bullet.life = 20.0;
    bullet.anim_time += dt;
    if bullet.hit_cooldown > 0.0 {
        bullet.hit_cooldown = (bullet.hit_cooldown - dt).max(0.0);
    }
    if cs.bounce_fx_cooldown > 0.0 {
        cs.bounce_fx_cooldown = (cs.bounce_fx_cooldown - dt).max(0.0);
    }

    // Detect unit hits resolved by `resolve_doodad_hits` (`Chakram.HitUnits`, `Chakram.cs:241-260`).
    if bullet.pierce_left < cs.last_pierce {
        let hits = (cs.last_pierce - bullet.pierce_left) as u8;
        cs.last_pierce = bullet.pierce_left;
        cs.returning = true;
        cs.bloodiness = cs.bloodiness.saturating_add(hits).min(5);
        emit_sfx(sfx, Sfx::Melee);
        emit_vfx(
            vfx,
            VfxEvent::ProjectilePop {
                pos: transform.translation.truncate(),
                large: false,
            },
        );
    }
    let fw = bullet.def.frame_w;
    let fh = bullet.def.frame_h;
    let col = (cs.bloodiness as usize).min(5) as f32;
    sprite.rect = Some(Rect::new(col * fw, 0.0, (col + 1.0) * fw, fh));

    // Off-screen hidden return delay (`Chakram.cs:168-189`).
    if cs.hidden_for > 0.0 {
        cs.hidden_for -= dt;
        bullet.vel = Vec2::ZERO;
        sprite.color = Color::NONE;
        if cs.hidden_for <= 0.0 {
            if let Some((spawn_pos, ret_dir)) = try_return_from_offscreen(grid, pfeet, world_size) {
                transform.translation.x = spawn_pos.x;
                transform.translation.y = spawn_pos.y;
                cs.dir = ret_dir;
                cs.speed = CHAKRAM_MAX_SPEED;
                bullet.vel = cs.dir * cs.speed;
                sprite.color = Color::WHITE;
                cs.returning_from_offscreen = true;
                cs.returning = false;
                cs.can_be_caught = true;
            } else {
                cs.hidden_for = CHAKRAM_OFFSCREEN_DELAY;
            }
        }
        return ShotOutcome::Keep;
    }

    // Acceleration & spin (`Chakram.Update`, `Chakram.cs:105-115`).
    if cs.speed < CHAKRAM_MAX_SPEED {
        cs.speed = (cs.speed + CHAKRAM_ACCEL * dt).min(CHAKRAM_MAX_SPEED);
    } else if cs.speed > CHAKRAM_MAX_SPEED {
        cs.speed = (cs.speed - CHAKRAM_ACCEL * dt).max(CHAKRAM_MAX_SPEED);
    }
    bullet.vel = cs.dir.normalize_or_zero() * cs.speed;
    cs.spin_angle += CHAKRAM_SPIN_DEG_PER_SEC.to_radians() * dt;
    transform.rotation = Quat::from_rotation_z(cs.spin_angle);

    let prev = transform.translation.truncate();

    // Homing while returning (`Chakram.RunProjectile`, `Chakram.cs:152-167`).
    if cs.returning {
        let target = Vec2::new(pfeet.x, pfeet.y + 6.0);
        let desired = (target - prev).normalize_or_zero() * CHAKRAM_MAX_SPEED;
        bullet.vel = rotate_towards_2d(
            bullet.vel,
            desired,
            dt * CHAKRAM_RETURN_TURN_SPEED,
            dt * 40.0,
        );
        let len = bullet.vel.length();
        if len > 1e-3 {
            cs.speed = len;
            cs.dir = bullet.vel / len;
        }
    }
    let catchable_now = cs.bounces > 1 || cs.returning || cs.can_be_caught;
    if !cs.played_return_swoosh
        && catchable_now
        && (cs.returning || cs.returning_from_offscreen)
        && prev.distance(pfeet) / CHAKRAM_MAX_SPEED <= 0.45
    {
        emit_sfx(sfx, Sfx::SwordSlash);
        cs.played_return_swoosh = true;
    }

    // Swept terrain bounce & ricochet (`Chakram.Bounce` / `Richochet`, `Chakram.cs:262-346`).
    let dx = bullet.vel.x * dt;
    let dy = bullet.vel.y * dt;
    let hit_x = dx.abs() > 1e-5
        && sweep_solid_centered(grid, prev, Vec2::new(prev.x + dx, prev.y), CHAKRAM_HALF);
    let nx_try = if hit_x { prev.x } else { prev.x + dx };
    let hit_y = dy.abs() > 1e-5
        && sweep_solid_centered(
            grid,
            Vec2::new(nx_try, prev.y),
            Vec2::new(nx_try, prev.y + dy),
            CHAKRAM_HALF,
        );
    let ny_try = if hit_y { prev.y } else { prev.y + dy };
    let next = Vec2::new(nx_try, ny_try);

    if hit_x || hit_y {
        bullet.hit_cooldown = 0.0;
        if cs.bounce_fx_cooldown <= 0.0 {
            emit_vfx(
                vfx,
                VfxEvent::ProjectilePop {
                    pos: next,
                    large: false,
                },
            );
            cs.bounce_fx_cooldown = 0.05;
        }
        emit_sfx(sfx, Sfx::ChakramRicochet);

        if cs.returning_from_offscreen {
            cs.returning_from_offscreen = false;
            cs.returning = true;
        }
        cs.bounces = cs.bounces.saturating_add(1);
        if cs.bounces > 1 {
            cs.can_be_caught = true;
        }
        if cs.bounces >= CHAKRAM_BOUNCES_TO_RETURN {
            cs.returning = true;
        }
        if hit_x {
            bullet.vel.x = -bullet.vel.x;
            if bullet.vel.y.abs() > 1.6 * bullet.vel.x.abs() {
                let sx = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
                bullet.vel.x += bullet.vel.y.abs() * 0.33 * sx;
                bullet.vel.y *= 0.66;
            }
        }
        if hit_y {
            bullet.vel.y = -bullet.vel.y;
            if bullet.vel.x.abs() > 1.6 * bullet.vel.y.abs() {
                let sy = if bullet.vel.y >= 0.0 { 1.0 } else { -1.0 };
                bullet.vel.y += bullet.vel.x.abs() * 0.33 * sy;
                bullet.vel.x *= 0.66;
            }
        }
        let len = bullet.vel.length();
        if len > 1e-3 {
            cs.dir = bullet.vel / len;
            cs.speed = len;
        }
    }

    transform.translation.x = next.x;
    transform.translation.y = next.y;

    // Catch check (`Chakram.RunChakramCatch`, `Chakram.cs:369-384`).
    if cs.bounces > 1 || cs.returning || cs.can_be_caught {
        let cdx = (pfeet.x - next.x).abs();
        let cdy = (pfeet.y + 10.0 - next.y).abs();
        if cdx < 9.0 && cdy < 14.0 {
            emit_sfx(sfx, Sfx::ChakramCatch);
            return ShotOutcome::Caught;
        }
    }

    // Off-screen hide -> 1.5 s return (`Chakram.cs:168-172`).
    let off_screen = (next.x - pfeet.x).abs() > 260.0
        || (next.y - pfeet.y).abs() > 180.0
        || next.x < 0.0
        || next.y < 0.0
        || next.x > world_size.x
        || next.y > world_size.y;
    if off_screen && !cs.returning_from_offscreen {
        cs.hidden_for = CHAKRAM_OFFSCREEN_DELAY;
        bullet.vel = Vec2::ZERO;
        sprite.color = Color::NONE;
    }

    ShotOutcome::Keep
}
