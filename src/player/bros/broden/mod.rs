//! **Broden (`id = 30`)** — exact 1-to-1 parity module for Raiden's 4-shock
//! branching chain-lightning primary, horizontal lightning impale dash with
//! explosive finish and backflip spin, custom uppercut melee, and double-down
//! stealth teleport.
//!
//! Sources:
//! - `Broden.cs:56-60` (`WallDrag` setter clears `postDashSpinning`)
//! - `Broden.cs:73-93` (`RunFiring`: `electricShocks` 4-shock burst at
//!   `fireRate = 0.1 s`, `UseFire`)
//! - `Broden.cs:104-124` (`CalculateMovement`: grounded slow `xI *= 1 - 25*t`
//!   while `electricShocks >= 3`; `postDashSpinningUpTime` holds `yI = jumpForce`
//!   until ceiling bonk or expiry)
//! - `Broden.cs:126-216` (`RunMovement`, `UnimpaleAllImpaledUnits`,
//!   `ExplosiveEndToSpecialAttack`: `0.5 s` dash at `240 * dir`, locked `Y`,
//!   `0.3 s` invuln, deflect radius `16` at `(X + dir, Y + 6)`, `0.0333 s` tick
//!   with `DamageGround(3, 12)` -> sphere radius `6` (`MapController.cs:88`) at
//!   `(X + 4*dir, Y + 7)`, wall-stop after `0.2 s`, impale radius `8` at
//!   `(X + 12*dir, Y + 4)`, fader trail; end: `DamageGround(15, 24)` -> sphere
//!   radius `12` at `(X + 6*dir, Y + 7)` + `WhitePop` + `Shake(1.0)`, unimpale
//!   `5` (`+10` heavy) + `Shake(0.6)` + `special2Sounds`, `yI = jumpForce` for
//!   `0.11 s`, `xIBlast = -170 * dir`, `postDashSpinning = true`)
//! - `Broden.cs:219-341` (`ChangeFrame`: teleport cells `(FL, 12)` for `1..=12`
//!   then `(25 - FL, 12)` at `0.025 s`, at FL12 `teleportFrame += 5`, `yI = 160`,
//!   target nearest Mook within `(32, 32)` else `(90, 44)` at `24`/`14`/`8 px`
//!   behind it and flip facing, else free-cell fallback at `60/44/72` (`±16` y)
//!   and `88/28/12/6` using original `GetCollumn(X + dx)` without `dir`, ends
//!   at FL25; dash cell `(11, 8)`)
//! - `Broden.cs:344-426` (`StartFiring`, `PressSpecial`, `UseSpecial` `0.55 s`
//!   cooldown, `AddSpeedLeft`/`AddSpeedRight` blocked while `electricShocks >= 2`)
//! - `Broden.cs:433-465` (`UseFire` `gunFrame = 6` from `(X + 10*dir, Y + 6.5)`;
//!   `FireWeapon`: close `HitUnits` dmg `3` half `(20, 10)` at `(x + 9*dir, y + 4)`
//!   force `(25*dir, 25)`; nearest enemy within `lightningRange + 35 = 95` gets
//!   `ElectricZap` dmg `3` force `(50*dir, 25)` branching up to 2 levels within
//!   `chainLightningRange = 50` (`* 0.66` per hop, `ElectricZapLineElement.cs:62-70`);
//!   else 4 wall rays length `lightningRange + 12 = 72` for `8` dmg; else visual
//!   zap; destroys enemy bullets in half `(32, 12)`)
//! - `Broden.cs:478-589` (`Damage` dash immunity; `AnimateCustomMelee` /
//!   `PerformUpperCut`: cells `(22 + clamp(FL, 0, 9), 7)` at `0.033 s`, FL7 hold
//!   `-0.066 s`, FL5/FL6 strike radius `9` at `(X + 8*dir, Y + 16)` dmg `8`
//!   force `(vx + 80*dir, vy + 700)` + terrain dmg `10`, ends FL9; idle spark
//!   puffs; `Land` clears spin; `AnimateActualJumpingFrames` spin cells
//!   `(11 + 9 - FL % 10, 9)` at `0.025 s`)
//! - `Broden.cs:591-629` (`CheckInput` double-Down within `0.2 s`,
//!   `StartTeleporting`, `IsInStealthMode`)
//! - `Broden` prefab (`speed = 120`, `_jumpForce = 260`, `fireRate = 0.1`,
//!   `originalSpecialAmmo = 4`, `maxElectricShocks = 4`, `lightningRange = 60`,
//!   `chainLightningRange = 50`, `zapperXOffset = -12`, `zapperYOffset = -8`,
//!   `upperCutAnimationRow = 8` -> repo row `7`, `meleeType = 5`, `gunSprite`
//!   32×32 at local `(0, 0)`, `ZAPPER` reposition `0.03..0.033 s`)
//!
//! Out-of-scope original code not ported:
//! - `RunAvatarFiring` (`Broden.cs:95-102`, HUD manages avatar state)
//! - `OpenDoorsAndBreakWindows` / `Map.HurtWildLife` / `Map.DamageDoodads`
//!   (`Broden.cs:142, 173, 467-476`, no door/window/wildlife entities)

mod dash;
mod lightning;
mod teleport;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::brade::{HERO_FADER, fader_trail};
use crate::player::bros::{
    BodyLook, BroCtx, GunLook, Motion, blow_doodads, spawn_strike, strike_wall,
};
use crate::player::movement::apply_ground_friction;
use crate::player::{Action, ActiveSpecialBuffs, BODY_SIZE, Player, PlayerLife};
use crate::vfx::{VfxEvent, emit_vfx};

pub(crate) use dash::run_special;
pub(crate) use lightning::run_primary;
use teleport::{TELEPORT_DOUBLE_TAP_WINDOW, TELEPORT_FRAME_RATE, execute_teleport, start_teleport};

const DASH_SPEED: f32 = 240.0;
const SPIN_FRAME_RATE: f32 = 0.025;

const UPPERCUT_FRAME_RATE: f32 = 0.033;
const UPPERCUT_HOLD_FL7: f32 = -0.066;
const UPPERCUT_DAMAGE: i32 = 8;
const UPPERCUT_TERRAIN_DAMAGE: i32 = 10;

/// Per-bro runtime state for Broden (`id = 30`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrodenState {
    pub shocks: u8,
    pub shock_counter: f32,
    pub dash_time: f32,
    pub dash_tick: f32,
    pub dash_y: f32,
    pub dash_cooldown: f32,
    pub dash_target: Option<Entity>,
    pub spin_frame: Option<i32>,
    pub uppercut_frame: Option<i32>,
    pub uppercut_counter: f32,
    pub teleport_frame: Option<i32>,
    pub teleport_to: Vec2,
    pub last_down_press: f32,
    // Small helper fields for exact C# state transitions.
    pub has_electrified_unit: bool,
    pub dash_elapsed: f32,
    pub spin_counter: f32,
    pub spin_up_time: f32,
    pub uppercut_hit: bool,
    pub uppercut_played_sound: bool,
    pub uppercut_followup: bool,
    pub uppercut_last_try_frame: i32,
    pub teleport_counter: f32,
    pub was_down: bool,
    pub prev_vel_x: f32,
    pub prev_vel_y: f32,
    pub idle_spark_counter: f32,
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xB40D_E430;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn next_seed(rng: &mut u32) -> u32 {
    if *rng == 0 {
        *rng = 0xB40D_E430;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*rng).max(1)
}

fn with_state<R>(ctx: &mut BroCtx, f: impl FnOnce(&mut BroCtx, &mut BrodenState) -> R) -> R {
    let mut st = ctx
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.broden))
        .unwrap_or_default();
    let out = f(ctx, &mut st);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broden = st;
    }
    out
}

fn spawn_fader_trail(ctx: &mut BroCtx, cell: (usize, usize)) {
    ctx.commands.spawn(fader_trail(
        ctx.sprites,
        cell,
        ctx.player.facing,
        ctx.pos,
        HERO_FADER,
    ));
}

/// Consumes `StrikeHits`, checks double-down teleport trigger, advances active
/// teleport animation, and emits idle electric spark puffs (`Broden.cs:219-331,
/// 561-569, 591-621`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut uppercut_hit_now = false;
    let mut zap_hit_positions: Vec<Vec2> = Vec::new();
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "broden_uppercut" => {
                uppercut_hit_now = true;
                false
            }
            "broden_zap" => {
                zap_hit_positions.push(h.pos);
                false
            }
            "broden_shock" | "broden_unimpale" => false,
            _ => true,
        });
    }

    for zpos in zap_hit_positions {
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: zpos + Vec2::new(0.0, 9.0),
            },
        );
    }

    if uppercut_hit_now {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.3);
        }
    }

    with_state(ctx, |ctx, st| {
        if uppercut_hit_now {
            st.uppercut_hit = true;
        }
        st.prev_vel_x = ctx.player.vel.x;
        st.prev_vel_y = ctx.player.vel.y;

        if st.last_down_press > 0.0 {
            st.last_down_press = (st.last_down_press - ctx.t).max(0.0);
        }

        // `Broden.CheckInput` (`Broden.cs:591-603`): double-Down within 0.2 s.
        let down = ctx.input.move_y < -0.5;
        if down
            && !st.was_down
            && !ctx.player.on_ladder
            && st.teleport_frame.is_none()
            && st.dash_time <= 0.0
        {
            if st.last_down_press > 0.0 {
                start_teleport(ctx, st);
            } else {
                st.last_down_press = TELEPORT_DOUBLE_TAP_WINDOW;
            }
        }
        st.was_down = down;

        // `Broden.ChangeFrame` teleport progression (`Broden.cs:221-331`).
        if let Some(mut fl) = st.teleport_frame {
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(0.05);
            }
            st.teleport_counter += ctx.t;
            while st.teleport_counter >= TELEPORT_FRAME_RATE {
                st.teleport_counter -= TELEPORT_FRAME_RATE;
                fl += 1;
                if fl == 12 {
                    fl += 5;
                    execute_teleport(ctx, st);
                }
                if fl >= 25 {
                    st.teleport_frame = None;
                    st.teleport_counter = 0.0;
                    st.last_down_press = 0.0;
                    if let Some(life) = ctx.life.as_deref_mut() {
                        life.invuln = 0.0;
                    }
                    emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
                    return;
                }
            }
            st.teleport_frame = Some(fl);
            return;
        }

        // `Broden.AnimateActualIdleFrames` (`Broden.cs:561-569`): ambient sparks.
        if ctx.player.action == Action::Idle
            && st.dash_time <= 0.0
            && st.uppercut_frame.is_none()
            && st.spin_frame.is_none()
        {
            st.idle_spark_counter += ctx.t;
            if st.idle_spark_counter > 0.4 {
                st.idle_spark_counter -= 0.4 + next_unit(ctx.rng);
                emit_vfx(
                    &mut ctx.fb.vfx,
                    VfxEvent::ElectricSparks {
                        pos: ctx.pos + Vec2::new(0.0, 9.0),
                    },
                );
            }
        }
    });
}

pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.broden.dash_time > 0.0 || b.broden.teleport_frame.is_some()
}

pub(crate) fn run_movement(ctx: &mut BroCtx, _run_speed: f32) -> Motion {
    with_state(ctx, |ctx, st| {
        if let Some(fl) = st.teleport_frame {
            ctx.player.vel.x = 0.0;
            ctx.player.ducking = false;
            ctx.player.on_ladder = false;
            ctx.player.wall_dir = 0;
            if fl < 17 {
                ctx.player.vel.y = 0.0;
                return Motion {
                    gravity: 0.0,
                    max_fall: 1.0,
                };
            }
            return Motion::default();
        }

        if st.dash_time > 0.0 {
            let dir = ctx.player.facing;
            ctx.player.vel = Vec2::new(DASH_SPEED * dir, 0.0);
            ctx.pos.y = st.dash_y;
            ctx.player.grounded = false;
            ctx.player.ducking = false;
            ctx.player.on_ladder = false;
            ctx.player.wall_dir = 0;
            return Motion {
                gravity: 0.0,
                max_fall: 1.0,
            };
        }

        // `Broden.CalculateMovement` (`Broden.cs:106-123`): post-dash spin jump boost.
        if st.spin_up_time > 0.0 {
            st.spin_up_time = (st.spin_up_time - ctx.t).max(0.0);
        }
        if st.prev_vel_y > 25.0 && ctx.player.vel.y == 0.0 && !ctx.player.grounded {
            st.spin_up_time = 0.0;
        }
        if st.spin_frame.is_some() && st.spin_up_time > 0.0 {
            ctx.player.vel.y = ctx.def.jump_force;
        }

        // `Broden.AddSpeedLeft/Right` (`Broden.cs:412-426`): no steering while >= 2 shocks remain.
        if st.shocks >= 2 {
            ctx.player.vel.x = if ctx.player.grounded {
                apply_ground_friction(st.prev_vel_x, ctx.t)
            } else {
                st.prev_vel_x
            };
        }
        // `Broden.CalculateMovement` (`Broden.cs:109-112`): grounded slow while >= 3 shocks remain.
        if ctx.player.grounded && st.shocks >= 3 {
            ctx.player.vel.x *= (1.0 - 25.0 * ctx.t).max(0.0);
        }

        Motion::default()
    })
}

pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, st| {
        if st.dash_time > 0.0 || st.teleport_frame.is_some() {
            return;
        }
        if st.uppercut_frame.is_none() {
            st.uppercut_frame = Some(0);
            st.uppercut_counter = 0.0;
            st.uppercut_hit = false;
            st.uppercut_played_sound = false;
            st.uppercut_followup = false;
            st.uppercut_last_try_frame = -1;
            st.spin_frame = None;
            st.spin_up_time = 0.0;
            ctx.player.using_special = false;
        } else if st.uppercut_frame.is_some_and(|f| f >= 5) {
            st.uppercut_followup = true;
        }
    });
    true
}

pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    with_state(ctx, |ctx, st| {
        let Some(mut fl) = st.uppercut_frame else {
            return;
        };
        if st.dash_time > 0.0 || st.teleport_frame.is_some() {
            st.uppercut_frame = None;
            return;
        }

        st.uppercut_counter += ctx.t;
        while st.uppercut_counter >= UPPERCUT_FRAME_RATE {
            st.uppercut_counter -= UPPERCUT_FRAME_RATE;
            fl += 1;
            if fl == 7 {
                st.uppercut_counter = UPPERCUT_HOLD_FL7;
            }
            if fl >= 9 {
                if st.uppercut_followup {
                    fl = 0;
                    st.uppercut_counter = 0.0;
                    st.uppercut_hit = false;
                    st.uppercut_played_sound = false;
                    st.uppercut_followup = false;
                    st.uppercut_last_try_frame = -1;
                } else {
                    st.uppercut_frame = None;
                    return;
                }
            }
        }
        st.uppercut_frame = Some(fl);

        if fl > 1 && !st.uppercut_hit && !st.uppercut_played_sound {
            st.uppercut_played_sound = true;
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        }

        if (5..7).contains(&fl) && !st.uppercut_hit && st.uppercut_last_try_frame != fl {
            st.uppercut_last_try_frame = fl;
            let dir = ctx.player.facing;
            blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);
            spawn_strike(
                ctx.commands,
                "broden_uppercut",
                ctx.pos + Vec2::new(8.0 * dir, 16.0),
                Vec2::splat(9.0),
                UPPERCUT_DAMAGE,
                1,
                Vec2::new(ctx.player.vel.x + 80.0 * dir, ctx.player.vel.y + 700.0),
            );
            let from = ctx.pos + Vec2::new(0.0, 12.0);
            let to = ctx.pos + Vec2::new(14.0 * dir, 12.0);
            if strike_wall(ctx.grid, ctx.fb, from, to, UPPERCUT_TERRAIN_DAMAGE) {
                st.uppercut_hit = true;
            }
        }
    });
}

pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    let st = &b.broden;
    if let Some(fl) = st.teleport_frame {
        let col = if fl <= 12 {
            fl.max(0) as usize
        } else {
            (25 - fl).max(0) as usize
        };
        return Some(BodyLook {
            sheet: None,
            cell: (col, 12),
        });
    }
    if st.dash_time > 0.0 {
        return Some(BodyLook {
            sheet: None,
            cell: (11, 8),
        });
    }
    if let Some(fl) = st.uppercut_frame {
        return Some(BodyLook {
            sheet: None,
            cell: (22 + fl.clamp(0, 9) as usize, 7),
        });
    }
    if let Some(fl) = st.spin_frame {
        return Some(BodyLook {
            sheet: None,
            cell: (11 + (9 - fl.rem_euclid(10) as usize), 9),
        });
    }
    None
}

pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.broden;
    if st.dash_time > 0.0
        || st.spin_frame.is_some()
        || st.uppercut_frame.is_some()
        || st.teleport_frame.is_some()
        || player.on_ladder
        || player.wall_dir != 0
        || player.using_special
    {
        return GunLook {
            sheet: None,
            cell: (0, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: Vec2::ZERO,
            hidden: true,
        };
    }

    let cell = if player.gun_frame > 0 {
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
        hidden: false,
    }
}

pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broden = BrodenState::default();
    }
}

pub(crate) fn intercept_death(b: &ActiveSpecialBuffs, life: &mut PlayerLife) -> bool {
    if b.broden.dash_time > 0.0 || b.broden.teleport_frame.is_some() {
        life.dead = false;
        life.hit_applied = false;
        life.invuln = life.invuln.max(0.05);
        true
    } else {
        false
    }
}
