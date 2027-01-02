//! Double Bro Seven (`id = 25`) ammo-selected spy gadget specials: Martini,
//! Jetpack, Laser Wrist Watch, Balaclava, and Tear Gas
//! (`DoubleBroSeven.cs:103-175, 315-586`).

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::hanging::chance;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::super::specials::Grenade;
use super::super::super::{GRENADE_LIFE, Z_BULLET};
use super::super::BroCtx;
use super::super::flame_wall::{LIFTOFF_WALL_SMALL, WallDir, spawn_flame_wall};
use super::laser::{
    LASER_ACCEL, LASER_END_ANGLE, LASER_START_ANGLE, LASER_START_SPEED, step_laser,
};
use super::{Gadget, MartiniShard, gadget_for_ammo, stop_using_special, with_state};

const SPECIAL_FRAME_RATE: f32 = 0.0334;
const MARTINI_FL5_HOLD: f32 = 0.25;
const MARTINI_THROW_OFFSET: Vec2 = Vec2::new(6.0, 10.0);
const MARTINI_THROW_VEL: Vec2 = Vec2::new(100.0, 110.0);
const TEARGAS_THROW_VEL: Vec2 = Vec2::new(200.0, 150.0);

const JETPACK_FUEL: f32 = 0.8;
const JETPACK_LIFTOFF_VY: f32 = 250.0;
const JETPACK_WALL_OFFSET: Vec2 = Vec2::new(-5.0, 9.0);

const BALACLAVA_DURATION: f32 = 5.0;

/// Starts and steps Bond's ammo-selected spy gadget specials
/// (`DoubleBroSeven.cs:103-175, 315-586`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let punch_busy = ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active);
    with_state(ctx, |ctx, st| {
        // Start a new gadget when `update.rs` latched `player.using_special`.
        let starting_new = ctx.player.using_special
            && (st.gadget == Gadget::None
                || (st.gadget == Gadget::Balaclava
                    && !st.removing
                    && st.balaclava_time > 0.0
                    && st.frame >= 5));
        if starting_new {
            if punch_busy || ctx.player.special_ammo == 0 {
                ctx.player.using_special = false;
                ctx.player.special_thrown = false;
                return;
            }
            let next = gadget_for_ammo(ctx.player.special_ammo);
            if next == Gadget::None {
                ctx.player.using_special = false;
                ctx.player.special_thrown = false;
                return;
            }
            st.gadget = next;
            st.frame = 0;
            st.counter = 0.0;
            st.removing = false;
            st.jetpack_activated = false;
            st.teargas_thrown = false;
            st.balaclava_time = 0.0;
            match next {
                Gadget::Jetpack => {
                    st.fuel = JETPACK_FUEL;
                    st.plume_timer = 0.0;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
                }
                Gadget::Laser => {
                    st.laser_angle = LASER_START_ANGLE;
                    st.laser_speed = LASER_START_SPEED;
                    st.laser_target = None;
                    st.laser_unit_target = None;
                    st.laser_repeat = 0;
                    st.laser_last_hit = None;
                    st.laser_sfx_timer = 0.0;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::TargetBeep);
                }
                Gadget::Balaclava => {
                    st.balaclava_time = BALACLAVA_DURATION;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
                }
                Gadget::Martini | Gadget::TearGas | Gadget::None => {}
            }
        }

        match st.gadget {
            Gadget::None => {}
            Gadget::Martini => {
                st.counter += ctx.t;
                loop {
                    let rate = if st.frame == 5 {
                        MARTINI_FL5_HOLD
                    } else {
                        SPECIAL_FRAME_RATE
                    };
                    if st.counter < rate {
                        break;
                    }
                    st.counter -= rate;
                    st.frame += 1;
                    if st.frame == 5 {
                        st.martinis = st.martinis.saturating_add(1);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
                    } else if st.frame == 10 {
                        let dir = ctx.player.facing;
                        let origin = ctx.pos
                            + Vec2::new(MARTINI_THROW_OFFSET.x * dir, MARTINI_THROW_OFFSET.y);
                        let image = ctx
                            .sprites
                            .special
                            .clone()
                            .unwrap_or_else(|| ctx.sprites.grenade.clone());
                        let sdef = ctx.def.special;
                        ctx.commands.spawn((
                            Grenade {
                                vel: Vec2::new(MARTINI_THROW_VEL.x * dir, MARTINI_THROW_VEL.y),
                                life: GRENADE_LIFE,
                                spin: dir * 12.0,
                                def: sdef,
                                stuck: false,
                            },
                            ctx.fb.slot(),
                            MartiniShard,
                            Sprite {
                                image,
                                rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                                custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                                ..default()
                            },
                            Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                        ));
                        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
                    } else if st.frame >= 11 {
                        stop_using_special(ctx.player, st);
                        break;
                    }
                }
            }
            Gadget::Jetpack => {
                st.counter += ctx.t;
                while st.counter >= SPECIAL_FRAME_RATE {
                    st.counter -= SPECIAL_FRAME_RATE;
                    st.frame += 1;
                    if st.frame == 5 && !st.jetpack_activated {
                        st.jetpack_activated = true;
                        let dir = ctx.player.facing;
                        ctx.player.vel.y = JETPACK_LIFTOFF_VY;
                        ctx.player.grounded = false;
                        let wall_pos =
                            ctx.pos + Vec2::new(JETPACK_WALL_OFFSET.x * dir, JETPACK_WALL_OFFSET.y);
                        spawn_flame_wall(
                            ctx.commands,
                            &LIFTOFF_WALL_SMALL,
                            ctx.fb.slot(),
                            wall_pos,
                            WallDir::Any,
                        );
                        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
                        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
                            sh.add(0.25);
                        }
                    }
                }
                st.fuel -= ctx.t;
                if st.fuel <= 0.0 {
                    stop_using_special(ctx.player, st);
                } else if st.frame >= 5 {
                    st.plume_timer -= ctx.t;
                    if st.plume_timer <= 0.0 {
                        st.plume_timer = 0.04;
                        let dir = ctx.player.facing;
                        emit_vfx(
                            &mut ctx.fb.vfx,
                            VfxEvent::RocketSmoke {
                                pos: ctx.pos + Vec2::new(-5.0 * dir, 5.0),
                            },
                        );
                        emit_vfx(
                            &mut ctx.fb.vfx,
                            VfxEvent::RocketSmoke {
                                pos: ctx.pos + Vec2::new(4.0 * dir, 5.0),
                            },
                        );
                    }
                }
            }
            Gadget::Laser => {
                st.counter += ctx.t;
                while st.counter >= SPECIAL_FRAME_RATE {
                    st.counter -= SPECIAL_FRAME_RATE;
                    st.frame += 1;
                    if st.frame == 9 {
                        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                    }
                }
                if st.frame >= 9 {
                    st.laser_sfx_timer -= ctx.t;
                    if st.laser_sfx_timer <= 0.0 {
                        st.laser_sfx_timer = 0.14;
                        emit_sfx(&mut ctx.fb.sfx, Sfx::LaserBeam);
                    }
                    st.laser_speed += LASER_ACCEL * ctx.t;
                    let next_angle = st.laser_angle - st.laser_speed * ctx.t;
                    if st.laser_angle > LASER_END_ANGLE {
                        step_laser(ctx, st, next_angle);
                    }
                    if st.laser_angle <= LASER_END_ANGLE {
                        stop_using_special(ctx.player, st);
                    }
                }
            }
            Gadget::Balaclava => {
                if st.removing {
                    st.counter += ctx.t;
                    while st.counter >= SPECIAL_FRAME_RATE {
                        st.counter -= SPECIAL_FRAME_RATE;
                        st.frame += 1;
                        if st.frame >= 5 {
                            stop_using_special(ctx.player, st);
                            break;
                        }
                    }
                } else if ctx.player.using_special {
                    st.counter += ctx.t;
                    while st.counter >= SPECIAL_FRAME_RATE {
                        st.counter -= SPECIAL_FRAME_RATE;
                        st.frame += 1;
                        if st.frame == 5 {
                            st.forget_mooks_pending = true;
                            ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                            ctx.player.using_special = false;
                            ctx.player.special_thrown = false;
                            break;
                        }
                    }
                }
            }
            Gadget::TearGas => {
                // `DoubleBroSeven.cs:445-451`: unreachable with prefab max ammo 4,
                // kept for 1-to-1 parity when 5 ammo is held.
                st.counter += ctx.t;
                while st.counter >= SPECIAL_FRAME_RATE {
                    st.counter -= SPECIAL_FRAME_RATE;
                    st.frame += 1;
                    if st.frame == 4 && !st.teargas_thrown {
                        st.teargas_thrown = true;
                        let dir = ctx.player.facing;
                        let origin = ctx.pos
                            + Vec2::new(MARTINI_THROW_OFFSET.x * dir, MARTINI_THROW_OFFSET.y);
                        let image = ctx
                            .sprites
                            .alt_special
                            .clone()
                            .or_else(|| ctx.sprites.special.clone())
                            .unwrap_or_else(|| ctx.sprites.grenade.clone());
                        let tg_def = bro_defs::SpecialDef {
                            class: "GrenadeTearGas",
                            range: 64.0,
                            ..ctx.def.special
                        };
                        ctx.commands.spawn((
                            Grenade {
                                vel: Vec2::new(TEARGAS_THROW_VEL.x * dir, TEARGAS_THROW_VEL.y),
                                life: 2.0 + chance(origin.x),
                                spin: dir * 12.0,
                                def: tg_def,
                                stuck: false,
                            },
                            ctx.fb.slot(),
                            Sprite {
                                image,
                                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                custom_size: Some(Vec2::splat(16.0)),
                                ..default()
                            },
                            Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                        ));
                        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
                    }
                    if st.frame >= 8 {
                        stop_using_special(ctx.player, st);
                        break;
                    }
                }
            }
        }
    });
    true
}
