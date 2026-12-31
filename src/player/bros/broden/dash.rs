use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::SPRITE_OFFSET_Y;
use crate::player::bros::{BroCtx, blow_doodads, damage_ground, spawn_strike};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{BrodenState, DASH_SPEED, next_unit, spawn_fader_trail, with_state};

const DASH_DURATION: f32 = 0.50;
const DASH_COOLDOWN: f32 = 0.55;
const DASH_TICK_STEP: f32 = 0.0333;
const DASH_WALL_STOP_AFTER: f32 = 0.20;
const DASH_INVULN: f32 = 0.30;
// `MapController.DamageGround` (`MapController.cs:88`) uses `range * 0.5f` as sphere radius.
const DASH_TICK_GROUND_RADIUS: f32 = 6.0; // range 12 * 0.5
const DASH_TICK_GROUND_DAMAGE: i32 = 3;
const DASH_IMPALE_RADIUS: f32 = 8.0;
const DASH_END_GROUND_RADIUS: f32 = 12.0; // range 24 * 0.5
const DASH_END_GROUND_DAMAGE: i32 = 15;
const DASH_UNIMPALE_DAMAGE: i32 = 5;
const DASH_UNIMPALE_HEAVY_BONUS: i32 = 10;
const SPIN_PUSH_SPEED: f32 = 170.0;
const SPIN_UP_TIME: f32 = 0.11;

fn start_dash(ctx: &mut BroCtx, st: &mut BrodenState) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.ride = None;
    }
    ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
    ctx.player.using_special = false;
    ctx.player.grounded = false;
    ctx.player.ducking = false;
    ctx.player.on_ladder = false;
    ctx.player.wall_dir = 0;

    st.dash_time = DASH_DURATION;
    st.dash_cooldown = DASH_COOLDOWN;
    st.dash_elapsed = 0.0;
    st.dash_tick = 0.0;
    st.dash_y = ctx.pos.y;
    st.dash_target = None;
    st.spin_frame = None;
    st.spin_up_time = 0.0;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(DASH_INVULN);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
}

fn carry_impaled(ctx: &mut BroCtx, target: Entity, dir: f32) {
    let carry_x = ctx.pos.x + dir * 8.0;
    let carry_y = ctx.pos.y + SPRITE_OFFSET_Y;
    ctx.commands.queue(move |world: &mut World| {
        let gun_entity = if let Ok(mut e) = world.get_entity_mut(target) {
            let gun = if let Some(mut mook) = e.get_mut::<crate::doodads::Mook>() {
                if !mook.alive {
                    return;
                }
                mook.vel = Vec2::ZERO;
                mook.stun = mook.stun.max(0.15);
                mook.grounded = false;
                Some(mook.gun)
            } else {
                None
            };
            if let Some(mut tf) = e.get_mut::<Transform>() {
                tf.translation.x = carry_x;
                tf.translation.y = carry_y;
            }
            gun
        } else {
            None
        };
        if let Some(ge) = gun_entity
            && let Ok(mut gtf) = world.get_entity_mut(ge)
            && let Some(mut tf) = gtf.get_mut::<Transform>()
        {
            tf.translation.x = carry_x;
            tf.translation.y = carry_y;
        }
    });
}

fn finish_dash(ctx: &mut BroCtx, st: &mut BrodenState) {
    let dir = ctx.player.facing;
    ctx.player.gun_frame = 0;

    // `ExplosiveEndToSpecialAttack` (`Broden.cs:207-215`): 15 ground damage, range 24 (radius 12).
    let end_center = ctx.pos + Vec2::new(6.0 * dir, 7.0);
    if damage_ground(
        ctx.grid,
        ctx.fb,
        end_center,
        DASH_END_GROUND_RADIUS,
        DASH_END_GROUND_DAMAGE,
    ) {
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: end_center });
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(1.0);
        }
    }

    // `UnimpaleAllImpaledUnits` (`Broden.cs:159-165, 190-205`): 5 dmg (+10 heavy).
    if let Some(target) = st.dash_target.take() {
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.6);
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        // Apply +10 heavy bonus on `BigGuy` before the 5-damage strike resolves.
        ctx.commands.queue(move |world: &mut World| {
            if let Ok(mut e) = world.get_entity_mut(target)
                && let Some(mut extra) = e.get_mut::<crate::doodads::MookExtra>()
                && extra.kind.is_heavy()
            {
                extra.hp = (extra.hp - DASH_UNIMPALE_HEAVY_BONUS).max(1);
            }
        });
        let unimpale_vy = 250.0 + next_unit(ctx.rng) * 250.0;
        spawn_strike(
            ctx.commands,
            "broden_unimpale",
            ctx.pos + Vec2::new(8.0 * dir, 13.0),
            Vec2::splat(16.0),
            DASH_UNIMPALE_DAMAGE,
            1,
            Vec2::new(dir * 24.0, unimpale_vy),
        );
    }

    // Backflip spin launch (`Broden.cs:166-171`).
    ctx.player.vel.y = ctx.def.jump_force;
    ctx.player.vel.x = -SPIN_PUSH_SPEED * dir;
    ctx.player.grounded = false;
    st.spin_up_time = SPIN_UP_TIME;
    st.spin_frame = Some(0);
    st.spin_counter = 0.0;
}

pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, st| {
        if st.dash_cooldown > 0.0 {
            st.dash_cooldown = (st.dash_cooldown - ctx.t).max(0.0);
        }

        if st.dash_time > 0.0 {
            let dir = ctx.player.facing;
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(DASH_INVULN);
            }
            ctx.pos.y = st.dash_y;
            ctx.player.vel = Vec2::new(DASH_SPEED * dir, 0.0);

            st.dash_time -= ctx.t;
            st.dash_elapsed += ctx.t;
            st.dash_tick += ctx.t;
            while st.dash_tick >= DASH_TICK_STEP {
                st.dash_tick -= DASH_TICK_STEP;
                blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);
                let hit_wall = damage_ground(
                    ctx.grid,
                    ctx.fb,
                    ctx.pos + Vec2::new(4.0 * dir, 7.0),
                    DASH_TICK_GROUND_RADIUS,
                    DASH_TICK_GROUND_DAMAGE,
                );
                if hit_wall && st.dash_elapsed > DASH_WALL_STOP_AFTER {
                    st.dash_time = 0.0;
                }
                if st.dash_target.is_none()
                    && let Some(sh) = ctx.fb.strikes.as_deref()
                {
                    let probe = ctx.pos + Vec2::new(12.0 * dir, 4.0);
                    if let Some(&(enemy, _)) = sh
                        .enemies
                        .iter()
                        .find(|&&(_, feet)| feet.distance(probe) <= DASH_IMPALE_RADIUS)
                    {
                        st.dash_target = Some(enemy);
                    }
                }
                spawn_fader_trail(ctx, (11, 8));
            }

            if let Some(target) = st.dash_target {
                carry_impaled(ctx, target, dir);
            }

            if st.dash_time <= 0.0 {
                st.dash_time = 0.0;
                finish_dash(ctx, st);
            }
            return;
        }

        if ctx.input.special_just_pressed {
            ctx.player.using_special = false;
            if st.dash_cooldown <= 0.0
                && ctx.player.special_ammo > 0
                && st.uppercut_frame.is_none()
                && st.teleport_frame.is_none()
            {
                start_dash(ctx, st);
            }
        }
    });
    true
}
