//! **Lee Broxmas (`id = 42`)** — exact 1-to-1 parity module for Lee Broxmas's
//! sequential 3-knife primary throw, mid-air frozen 15-knife parabolic
//! `BroxmasSpecialKnife` spray, and `BroBase` combat knife melee.
//!
//! Sources:
//! - `LeeBroxmas.cs:15-19, 32-91, 353-357` (`UseFire`, `StartFiring`,
//!   `FireWeapon`, `RunGun`, `ReleaseFire`: `fireDelay` `-0.01` when
//!   `gunFrame <= 3` else `0.5`; `UseFire` sets `gunFrame = 9` and `fireDelay =
//!   0.42` when `fireCount % 3 == 0`; `RunGun` steps `0.0334 s`, throws on
//!   frames `7`, `5`, `3` from `(X + 10*dir, Y + 8..=10)` at `270*dir`,
//!   `vy = +20 / 0 / -20` for `fireCount % 3 == 0 / 1 / 2`, subtracts `0.015 s`
//!   from `gunCounter` on each throw; `ReleaseFire` resets `fireCount = 0`)
//! - `LeeBroxmas.cs:93-97, 115-173, 220-293, 317-351` (`ThrowMachete`,
//!   `PressSpecial`, `SetGunPosition` `+5`, `AnimateSpecial4Frame`,
//!   `AnimateSpecial`, `Stop`, `Damage`, `Death`, `GetKnifeSprayAngle`,
//!   `CalculateMovement`, `UseSpecial`: freezes hero in place `xI = 0, yI = 0`,
//!   body cells `(4 + clamp(FL, 0, 3), 7)`, throws on FL1/FL2/FL3, loops
//!   FL4 -> FL0 while `passes_left > 0` with `0.0334 s` then `0.02 s` step,
//!   5 passes = 15 knives at angle `45 - 18.25 + 9.5*(n%3) + 4.5*(n%6)` deg
//!   (mirrored around `135°` for left), spawn `(X + 10*dx, Y + 8*dy + 8)`,
//!   speed `420`, x factor `0.95..1.125`, y factor `0.9..1.125`, spends 1 ammo
//!   at FL5 or on `Stop`/death)
//! - `LeeBroxmas.cs:359-373` (`SetGunSprite`)
//! - `BrocheteMachete.cs:1-179` (shared impaling machete & `superMachete`
//!   `12 px` afterimage trail via `MacheteProjectile` and
//!   `update_brochete_machetes`)
//! - `BroxmasSpecialKnife.cs:1-16` (`RunProjectile` gravity `1400`,
//!   `SetRotation`, `ProjectileApplyDamageToBlock` damage `2`)
//! - `LeeBroxmas` prefab (`speed = 110`, `_jumpForce = 260`, `fireRate = 0.1`,
//!   `originalSpecialAmmo = 3`, `meleeType = 0` combat knife,
//!   `knifeSpeed = 270`, `knifeSpraySpeed = 420`, `knifeSprayCount = 4`;
//!   primary `BrocheteMachete` `damage = 4`, `life = 0.5`,
//!   `maxPenetrations = 1`, `superMachete = false`; special
//!   `BroxmasSpecialKnife` `damage = 3`, `life = 2.5`, `maxPenetrations = 1`,
//!   `superMachete = true`, `unimpalementDamage = 8`)
//!
//! Unreachable / out-of-scope original code not ported:
//! - `AnimateSpecial6Frame` (`LeeBroxmas.cs:175-206, 226-235`) and editor
//!   toggle `test6Frames` (`LeeBroxmas.cs:208-218`): requires a horizontal
//!   spray angle (`|x| * 0.25 > |y|`), which is unreachable because
//!   `GetKnifeSprayAngle` (`LeeBroxmas.cs:317-323`) always returns `45°` or
//!   `135°` (`0.177 > 0.707` is always false).
//! - `Map.DisturbWildLife` (`LeeBroxmas.cs:85`, no wildlife entities).
//! - `AnimatePushing` (`LeeBroxmas.cs:99-113`, no block-pushing mechanic).
//! - `SetGunSprite` one-armed ladder hang / zipline `+ 12` column branch
//!   (`LeeBroxmas.cs:361-368`, no one-armed ladder hang or zipline entities).

use bevy::prelude::*;

use crate::assets::{PlayerSprites, bro_defs};
use crate::audio::{Sfx, emit_sfx};

use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Bullet, GUN_ANIM_STEP, Player, Z_BULLET,
};
use super::brochete::{self, MacheteProjectile};
use super::{BodyLook, BroCtx, GunLook, Motion};

const KNIFE_SPEED: f32 = 270.0;
const KNIFE_SPRAY_SPEED: f32 = 420.0;
const KNIFE_SPRAY_COUNT: u8 = 4;
const GUN_THROW_START_FRAME: i32 = 9;
const GUN_THROW_PAUSE: f32 = 0.015;
const FIRE_DELAY_SERIES: f32 = 0.42;
const FIRE_DELAY_RESET: f32 = -0.01;
const FIRE_DELAY_BUSY: f32 = 0.5;
const GUN_OFFSET_X: f32 = 5.0;
const SPRAY_FRAME_RATE: f32 = 0.0334;
const SPRAY_FAST_RATE: f32 = 0.02;
const SPECIAL_KNIFE_LIFE: f32 = 2.5;
const SPECIAL_KNIFE_GRAVITY: f32 = 1400.0;
pub(crate) const SPECIAL_KNIFE_BLOCK_DAMAGE: i32 = 2;

/// Per-bro runtime state for Lee Broxmas (`id = 42`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LeeBroxmasState {
    pub fire_count: u32,
    pub fire_delay: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub spray_frame: Option<i32>,
    pub spray_counter: f32,
    pub passes_left: u8,
    pub spray_count: i32,
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0x42B0_0815;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn spawn_special_knife(
    commands: &mut Commands,
    def: &bro_defs::BroDef,
    sprites: &PlayerSprites,
    origin: Vec2,
    vel: Vec2,
) {
    let sdef = def.special;
    let pdef = bro_defs::ProjectileDef {
        class: "BroxmasSpecialKnife",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: sdef.frames,
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: sdef.damage,
        life: SPECIAL_KNIFE_LIFE,
        size: 8.0,
        affect_scenery: true,
        wide: false,
        horizontal: true,
        explode_range: 0.0,
        gravity: SPECIAL_KNIFE_GRAVITY,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 1,
    };
    let image = sprites
        .special
        .clone()
        .or_else(|| sprites.projectile.clone())
        .unwrap_or_default();
    let angle = if vel.x >= 0.0 {
        vel.y.atan2(vel.x.max(0.01))
    } else {
        (-vel.y).atan2(-vel.x)
    };
    commands.spawn((
        Bullet {
            vel,
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        MacheteProjectile {
            super_machete: true,
            last_trail_pos: origin,
            impaled: None,
            unimpale_damage: brochete::UNIMPALE_DAMAGE,
        },
        Sprite {
            image,
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            flip_x: vel.x >= 0.0,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET)
            .with_rotation(Quat::from_rotation_z(angle)),
    ));
}

/// Locks movement/action input while Lee Broxmas is spraying
/// (`LeeBroxmas.CalculateMovement`, `LeeBroxmas.cs:325-336`).
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.lee_broxmas.spray_frame.is_some()
}

/// Freezes Lee Broxmas in place (`xI = 0, yI = 0`, zero gravity) throughout
/// the special spray, including the activation frame (`LeeBroxmas.cs:325-336`).
pub(crate) fn run_movement(ctx: &mut BroCtx, _run_speed: f32) -> Motion {
    let spraying = (ctx.player.using_special && ctx.player.special_ammo > 0)
        || ctx
            .fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.lee_broxmas.spray_frame.is_some());
    if spraying {
        ctx.player.vel = Vec2::ZERO;
        ctx.player.jump_hold = 0.0;
        Motion {
            gravity: 0.0,
            max_fall: 0.0,
        }
    } else {
        Motion::default()
    }
}

/// Handles Lee Broxmas's `RunGun`, `ReleaseFire`, `StartFiring`, `RunFiring`,
/// and `UseFire` (`LeeBroxmas.cs:32-91, 353-357`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let spraying = ctx.player.using_special
        || ctx
            .fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.lee_broxmas.spray_frame.is_some());

    // 1) `LeeBroxmas.RunGun` (`LeeBroxmas.cs:69-91`): decay `gunFrame` 9 -> 0
    //    at `0.0334 s`, flinging knives on frames 7, 5, and 3 with a `0.015 s`
    //    counter pause on each throw.
    let mut pending_throws: Vec<u32> = Vec::new();
    if !spraying && let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.lee_broxmas;
        if st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
                if matches!(st.gun_frame, 7 | 5 | 3) {
                    pending_throws.push(st.fire_count);
                    st.fire_count = st.fire_count.wrapping_add(1);
                    st.gun_counter -= GUN_THROW_PAUSE;
                }
            }
        }
    }

    let dir = ctx.player.facing;
    for fc in pending_throws {
        let vy = match fc % 3 {
            0 => 20.0,
            2 => -20.0,
            _ => 0.0,
        };
        let y_rand = (next_unit(ctx.rng) * 3.0).floor();
        let origin = Vec2::new(ctx.pos.x + dir * 10.0, ctx.pos.y + 8.0 + y_rand);
        brochete::spawn_machete(
            ctx.commands,
            ctx.def,
            ctx.sprites,
            origin,
            Vec2::new(dir * KNIFE_SPEED, vy),
            false,
        );
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    }

    // 2) `ReleaseFire`, `StartFiring`, `RunFiring`, `UseFire`
    //    (`LeeBroxmas.cs:32-53, 353-357`, `TestVanDammeAnim.cs:6123-6136, 6618-6645`).
    let knife_busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active);
    let can_fire = ctx.player.wall_dir == 0 && !spraying && !knife_busy;
    let fire = can_fire && ctx.input.fire_held;
    let fire_rate = if ctx.def.fire_rate > 0.0 {
        ctx.def.fire_rate
    } else {
        0.1
    };

    if !fire
        && ctx.player.was_fire
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
    {
        b.lee_broxmas.fire_count = 0;
    }

    if fire
        && (!ctx.player.was_fire || ctx.input.fire_just_pressed)
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
    {
        let st = &mut b.lee_broxmas;
        st.fire_delay = if st.gun_frame <= 3 {
            FIRE_DELAY_RESET
        } else {
            FIRE_DELAY_BUSY
        };
        if st.fire_delay <= 0.0 {
            ctx.player.fire_counter = fire_rate;
        }
    }

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.lee_broxmas.fire_delay = (b.lee_broxmas.fire_delay - ctx.t).max(-1.0);
    }
    let delay = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.lee_broxmas.fire_delay)
        .unwrap_or(0.0);

    if fire && delay <= 0.0 {
        ctx.player.fire_counter += ctx.t;
        if ctx.player.fire_counter >= fire_rate {
            ctx.player.fire_counter -= fire_rate;
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                let st = &mut b.lee_broxmas;
                st.gun_frame = GUN_THROW_START_FRAME;
                if st.fire_count.is_multiple_of(3) {
                    st.fire_delay = FIRE_DELAY_SERIES;
                }
            }
        }
    }

    if let Some(b) = ctx.fb.buffs.as_deref() {
        ctx.player.gun_frame = b.lee_broxmas.gun_frame;
        ctx.player.gun_counter = b.lee_broxmas.gun_counter;
    }
    true
}

/// Steps Lee Broxmas's 5-pass, 15-knife parabolic `BroxmasSpecialKnife` spray
/// (`LeeBroxmas.PressSpecial` / `AnimateSpecial4Frame` / `UseSpecial`,
/// `LeeBroxmas.cs:115-173, 220-280, 317-351`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.lee_broxmas.spray_frame.is_some());

    if !active {
        if !ctx.player.using_special {
            return true;
        }
        let knife_busy = ctx
            .fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.rambro_knife_active);
        if ctx.player.special_ammo == 0 || knife_busy {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            return true;
        }
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            let st = &mut b.lee_broxmas;
            st.spray_frame = Some(0);
            st.spray_counter = 0.0;
            st.passes_left = KNIFE_SPRAY_COUNT;
            st.spray_count = -1;
            st.gun_frame = 0;
            st.gun_counter = 0.0;
        }
        ctx.player.vel = Vec2::ZERO;
    }

    ctx.player.vel = Vec2::ZERO;
    let mut pending_knives: Vec<i32> = Vec::new();
    let mut finished = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && let Some(mut fl) = b.lee_broxmas.spray_frame
    {
        let st = &mut b.lee_broxmas;
        st.spray_counter += ctx.t;
        loop {
            let step = if st.passes_left < KNIFE_SPRAY_COUNT {
                SPRAY_FAST_RATE
            } else {
                SPRAY_FRAME_RATE
            };
            if st.spray_counter < step {
                break;
            }
            st.spray_counter -= step;
            fl += 1;
            if matches!(fl, 1..=3) && ctx.player.special_ammo > 0 {
                st.spray_count += 1;
                pending_knives.push(st.spray_count);
            }
            if fl >= 4 && st.passes_left > 0 {
                fl = 0;
                st.passes_left -= 1;
            }
            if fl >= 5 {
                st.spray_frame = None;
                st.spray_counter = 0.0;
                st.passes_left = 0;
                finished = true;
                break;
            }
            st.spray_frame = Some(fl);
        }
    }

    let dir = ctx.player.facing;
    let base_angle = if dir > 0.0 { 45.0_f32 } else { 135.0_f32 };
    for n in pending_knives {
        let n_i = n.max(0);
        let angle_deg =
            720.0 + base_angle - 18.25 + 9.5 * (n_i % 3) as f32 + 4.5 * (n_i % 6) as f32;
        let rad = angle_deg.to_radians();
        let dx = rad.cos();
        let dy = rad.sin();
        let origin = Vec2::new(ctx.pos.x + dx * 10.0, ctx.pos.y + dy * 8.0 + 8.0);
        let x_factor = 0.95 + next_unit(ctx.rng) * (1.125 - 0.95);
        let y_factor = 0.90 + next_unit(ctx.rng) * (1.125 - 0.90);
        let vx = (if dx >= 0.0 { 1.0 } else { -1.0 }) * KNIFE_SPRAY_SPEED * x_factor;
        let vy = dy * KNIFE_SPRAY_SPEED * y_factor;
        spawn_special_knife(
            ctx.commands,
            ctx.def,
            ctx.sprites,
            origin,
            Vec2::new(vx, vy),
        );
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    }

    if finished {
        // `AnimateSpecial4Frame` ends in `ActionState.Jumping`.
        ctx.player.on_ladder = false;
        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    true
}

/// Special spray body cells `(4 + clamp(FL, 0, 3), 7)`
/// (`LeeBroxmas.AnimateSpecial`, `LeeBroxmas.cs:242-254`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    let fl = b.lee_broxmas.spray_frame?;
    Some(BodyLook {
        sheet: None,
        cell: (4 + fl.clamp(0, 3) as usize, 7),
    })
}

/// Gun sprite override: hidden during knife melee, special spray, ladder, and
/// wall climb/drag (C5); gun X offset `+5` (`LeeBroxmas.cs:135-138, 359-373`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = player.using_special
        || b.lee_broxmas.spray_frame.is_some()
        || b.rambro_knife_active
        || player.on_ladder
        || player.wall_dir != 0;
    let cell = if b.lee_broxmas.gun_frame > 0 {
        (b.lee_broxmas.gun_frame.clamp(0, 9) as usize, 0)
    } else if player.action == Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action == Action::Run {
        ((player.frame.max(0) % 8) as usize, 1)
    } else {
        (0, 0)
    };
    GunLook {
        sheet: None,
        cell,
        size: Vec2::splat(BODY_SIZE),
        offset: Vec2::new(GUN_OFFSET_X, 0.0),
        hidden,
    }
}

/// Stops an in-progress spray on death while still consuming 1 special ammo
/// (`LeeBroxmas.Stop` / `Damage` / `Death`, `LeeBroxmas.cs:272-293`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    let was_spraying = ctx.player.using_special
        || ctx
            .fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.lee_broxmas.spray_frame.is_some());
    if was_spraying {
        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.lee_broxmas = LeeBroxmasState::default();
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
}
