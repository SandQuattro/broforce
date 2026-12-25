//! **Dirty Brory (`id = 32`)** — exact 1-to-1 parity module for Dirty Brory's
//! 6-shot `.44 Magnum` revolver with staged `1.6 s` cylinder reload, standard
//! `BroBase` punch melee, and `GrenadeMolotov` incendiary bottle special
//! (detonation and `MolotovFire` split handled in `specials.rs`).
//!
//! Sources:
//! - `DirtyHarry.cs:11-23` (`Awake`, `AnimateZipline`)
//! - `DirtyHarry.cs:25-35` (`UseFire`: `fireDelay = 0.15f`, muzzle
//!   `(X + 14*dir, Y + 8.5)`, velocity `(750*dir, 0)`, `PlayAttackSound(0.666f)`,
//!   `SortOfFollow.Shake(0.15f)`)
//! - `DirtyHarry.cs:37-47` (`StartFiring`: press while `fireDelay > 0.55f`
//!   plays dry-fire click `PlaySpecial3Sound` and sets `gunFrame = 2`;
//!   otherwise calls `base.StartFiring()` when `fireDelay <= 0`)
//! - `DirtyHarry.cs:49-60` (`FireWeapon`: `gunFrame = 3`, `SetGunSprite(3, 0)`,
//!   `CreateMuzzleFlashMediumEffect`, `vy` jitter `-10..+10`, after 6th round
//!   `reloadDelay = reloadDelayDuration`, `fireDelay = reloadDelayDuration - 0.14f`)
//! - `DirtyHarry.cs:62-105` (`Update`: staged reload — at `0.6 s` left:
//!   `SetGunSprite(11, 0)` + 6 `bulletShell` shrapnel at `(X + 2*dir, Y + 13)` +
//!   `PlaySpecial4Sound`; at `0.45 s` left: `PlaySpecial2Sound`; at `0.1 s` left:
//!   `PlayAttack2Sound` + `SetGunSprite(0, 0)`)
//! - `GrenadeMolotov.cs:1-84` (`MakeEffects`: fire/smoke puffs + `Shake(0.2f)`,
//!   `Death`: `BurnGround` radius `64`, 3 fire damage radius `12`, 4
//!   `GrenadeMolotovFire` children at `base + (0, 0.8, 1.6, 2.4)` rad + up to
//!   `0.2` rad with speed `210..260`, `RunMovement`: unit proximity `24 px` for
//!   1 fire damage -> `Death`, `Bounce` -> `Death`)
//! - `GrenadeMolotovFire.cs:11-95` (`Bounce` -> `Death`, 1 fire damage radius
//!   `24`, `BurnGround` radius `15`, fire trail)
//! - `BroBase.cs:870-1152` (`StartPunch`, `AnimatePunch`, `RunPunchMovement`,
//!   `PerformPunchAttack`: row `8` cols `25..=33`, `4` damage, force `(250, 250)`)
//! - `TestVanDammeAnim.cs:6123-6136, 6618-6645, 9535-9546` (`StartFiring`,
//!   `RunFiring`, `RunGun` `0.0334 s` step)
//! - `DirtyHarry` prefab (`reloadDelayDuration = 1.6`, `fireRate = 0.1`,
//!   `originalSpecialAmmo = 3`, `meleeType = Punch` (`1`), `BulletSnakeBroskin`
//!   `damage = 4`, `life = 0.3`, `maxPenetrations = 2`, `GrenadeMolotov`
//!   `damage = 25`, `range = 64`)
//!
//! Unreachable original code (not ported):
//! - `DirtyHarry.StartCustomMelee`, `AnimateCustomMelee`,
//!   `RunCustomMeleeMovement`, `PerformBaseBallBatHit` (`DirtyHarry.cs:107-204`):
//!   the shipped `DirtyHarry` prefab sets `meleeType = Punch` (`1`), never
//!   `Custom`, so the baseball bat melee path is dead code in the original game.
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`DirtyHarry.cs:30`, `GrenadeMolotov.cs:43`, no
//!   wildlife entities).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::spawn_primary_shot;
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, GUN_ANIM_STEP, Player};
use super::{BodyLook, BroCtx, GunLook, Motion, punch};

const MAX_ROUNDS: u8 = 6;
const FIRE_RATE: f32 = 0.1;
const SHOT_FIRE_DELAY: f32 = 0.15;
const RELOAD_DURATION: f32 = 1.6;
const RELOAD_FIRE_DELAY: f32 = RELOAD_DURATION - 0.14;
const DRY_FIRE_DELAY_MIN: f32 = 0.55;
const RELOAD_EJECT_AT: f32 = 0.6;
const RELOAD_SOUND_AT: f32 = 0.45;
const RELOAD_FINISH_AT: f32 = 0.1;
const RELOAD_GUN_FRAME: i32 = 11;
const MUZZLE_OFFSET_X: f32 = 14.0;
const MUZZLE_OFFSET_Y: f32 = 8.5;
const BULLET_SPEED: f32 = 750.0;
const SPREAD_Y: f32 = 10.0;
const FIRE_SHAKE: f32 = 0.15;

/// Per-bro runtime state for Dirty Brory (`id = 32`).
#[derive(Debug, Clone, PartialEq)]
pub struct DirtyBroryState {
    pub rounds: u8,
    pub fire_delay: f32,
    pub reload_delay: f32,
    pub reload_stage: u8,
    pub gun_frame: i32,
    pub gun_counter: f32,
}

impl Default for DirtyBroryState {
    fn default() -> Self {
        Self {
            rounds: MAX_ROUNDS,
            fire_delay: 0.0,
            reload_delay: 0.0,
            reload_stage: 0,
            gun_frame: 0,
            gun_counter: 0.0,
        }
    }
}

fn next_unit(rng: &mut u32) -> f32 {
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn next_spread_y(rng: &mut u32) -> f32 {
    (next_unit(rng) * 2.0 - 1.0) * SPREAD_Y
}

/// Steps Dirty Brory's recoil/click gun animation (`TestVanDammeAnim.RunGun`)
/// and staged `1.6 s` cylinder reload (`DirtyHarry.cs:62-105`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let mut eject_shells = false;
    let mut play_reload = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.dirty_brory;

        // `TestVanDammeAnim.RunGun`: step recoil/click frame down toward 0,
        // except while cylinder-open reload pose holds frame 11 (`0.1 < reload_delay <= 0.6`).
        if ctx.player.wall_dir == 0 && st.gun_frame > 0 && !matches!(st.reload_stage, 1 | 2) {
            st.gun_counter += ctx.t;
            while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
            }
        }

        // `DirtyHarry.Update` (`DirtyHarry.cs:62-105`): staged 1.6 s reload.
        if st.reload_delay > 0.0 {
            let prev = st.reload_delay;
            st.reload_delay = (st.reload_delay - ctx.t).max(0.0);

            if prev > RELOAD_EJECT_AT && st.reload_delay <= RELOAD_EJECT_AT {
                st.reload_stage = 1;
                st.gun_frame = RELOAD_GUN_FRAME;
                st.gun_counter = 0.0;
                eject_shells = true;
            }
            if prev > RELOAD_SOUND_AT && st.reload_delay <= RELOAD_SOUND_AT {
                st.reload_stage = 2;
                st.rounds = MAX_ROUNDS;
                st.gun_frame = RELOAD_GUN_FRAME;
                play_reload = true;
            }
            if prev > RELOAD_FINISH_AT && st.reload_delay <= RELOAD_FINISH_AT {
                st.reload_stage = 3;
                st.gun_frame = 0;
                st.gun_counter = 0.0;
            }
            if st.reload_delay <= 0.0 {
                st.reload_stage = 0;
                if st.rounds == 0 {
                    st.rounds = MAX_ROUNDS;
                }
            }
        }

        ctx.player.gun_frame = st.gun_frame;
        ctx.player.gun_counter = st.gun_counter;
    }

    if eject_shells {
        // `DirtyHarry.cs:76`: 6 spent shells from `(X + 2*dir, Y + 13)`.
        let base = ctx.pos + Vec2::new(dir * 2.0, 13.0);
        for i in 0..MAX_ROUNDS {
            let jitter = Vec2::new((i as f32 - 2.5) * 0.6, (next_unit(ctx.rng) - 0.5) * 2.0);
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::ShellCasing {
                    pos: base + jitter,
                    facing: dir,
                },
            );
        }
    }
    if play_reload {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Reload);
    }
}

/// Applies shared `BroBase` punch movement when punching.
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active) {
        punch::punch_movement(ctx, run_speed);
    }
    Motion::default()
}

/// Handles Dirty Brory's `.44 Magnum` firing, dry-fire click while
/// `fire_delay > 0.55`, and 6th-shot `1.6 s` reload trigger (`DirtyHarry.cs:25-60`,
/// `TestVanDammeAnim.cs:6123-6136, 6618-6645`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.dirty_brory.fire_delay > 0.0
    {
        b.dirty_brory.fire_delay = (b.dirty_brory.fire_delay - ctx.t).max(0.0);
    }

    let punch_busy = ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active);
    let can_fire = !ctx.player.on_ladder
        && ctx.player.wall_dir == 0
        && !ctx.player.using_special
        && !punch_busy;
    let fire = can_fire && (ctx.input.fire_held || ctx.input.fire_just_pressed);
    let fire_pressed =
        can_fire && (ctx.input.fire_just_pressed || (ctx.input.fire_held && !ctx.player.was_fire));
    let fire_rate = if ctx.def.fire_rate > 0.0 {
        ctx.def.fire_rate
    } else {
        FIRE_RATE
    };

    let delay = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.dirty_brory.fire_delay)
        .unwrap_or(0.0);

    // `DirtyHarry.StartFiring` (`DirtyHarry.cs:37-47`).
    if fire_pressed {
        if delay > DRY_FIRE_DELAY_MIN {
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                b.dirty_brory.gun_frame = 2;
                b.dirty_brory.gun_counter = 0.0;
            }
            ctx.player.gun_frame = 2;
            ctx.player.gun_counter = 0.0;
            emit_sfx(&mut ctx.fb.sfx, Sfx::Reload);
            return true;
        } else if delay <= 0.0 {
            ctx.player.fire_counter = fire_rate;
        }
    }

    if !fire || delay > 0.0 {
        return true;
    }

    ctx.player.fire_counter += ctx.t;
    if ctx.player.fire_counter >= fire_rate {
        ctx.player.fire_counter -= fire_rate;
        fire_magnum(ctx);
    }
    true
}

fn fire_magnum(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let muzzle = ctx.pos + Vec2::new(dir * MUZZLE_OFFSET_X, MUZZLE_OFFSET_Y);
    let vel = Vec2::new(dir * BULLET_SPEED, next_spread_y(ctx.rng));
    let pdef = ctx.def.projectile;
    let pierce = pdef.max_penetrations.max(1) as i32;

    spawn_primary_shot(
        ctx.commands,
        muzzle,
        vel,
        pdef,
        pierce,
        ctx.sprites.projectile.clone(),
        Color::WHITE,
        dir < 0.0,
    );

    ctx.player.gun_frame = 3;
    ctx.player.gun_counter = 0.0;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.dirty_brory;
        st.gun_frame = 3;
        st.gun_counter = 0.0;
        if st.rounds == 0 {
            st.rounds = MAX_ROUNDS;
        }
        st.rounds -= 1;
        if st.rounds == 0 {
            st.reload_delay = RELOAD_DURATION;
            st.fire_delay = RELOAD_FIRE_DELAY;
            st.reload_stage = 0;
        } else {
            st.fire_delay = SHOT_FIRE_DELAY;
            if st.reload_delay > 0.0 {
                st.reload_delay = 0.0;
                st.reload_stage = 0;
            }
        }
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::Magnum);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing: dir,
        },
    );
    if let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(FIRE_SHAKE);
    }
}

/// Starts Dirty Brory's shared `BroBase` punch melee (`DirtyHarry` prefab
/// `meleeType = Punch`; `DirtyHarry.cs:107-204` bat path is unreachable).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    punch::start_punch(ctx, &punch::DEFAULT_PUNCH);
    true
}

/// Steps Dirty Brory's shared `BroBase` punch melee, cancelling on wall drag.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    if ctx.player.wall_dir != 0
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.punch.active
    {
        punch::cancel_punch(b);
    }
    punch::tick_punch(ctx, &punch::DEFAULT_PUNCH);
}

/// Body sprite override: shared `BroBase` punch melee (`row 8`, cols `25..=33`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.punch.active {
        return Some(BodyLook {
            sheet: None,
            cell: punch::punch_cell(b),
        });
    }
    None
}

/// Gun sprite override: hidden during punch melee, special throw, ladder, and
/// wall climb/drag (C5); otherwise renders reload frame `11`, firing recoil
/// `3..=1`, dry-fire click `2..=1`, or idle/run frames.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = player.using_special || b.punch.active || player.on_ladder || player.wall_dir != 0;
    let cell = if b.dirty_brory.gun_frame > 0 {
        (b.dirty_brory.gun_frame.clamp(0, 15) as usize, 0)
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
        offset: Vec2::ZERO,
        hidden,
    }
}

/// Resets transient Dirty Brory state on death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.dirty_brory = DirtyBroryState::default();
        punch::cancel_punch(b);
    }
}
