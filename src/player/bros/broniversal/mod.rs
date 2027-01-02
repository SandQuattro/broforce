//! **Broniversal Soldier (`id = 20`)** and revived zombie allies — exact 1-to-1
//! parity module matching `BroniversalSoldier.cs`, `ReviveBlast.cs`, and the
//! `BroniversalSoldier` / `ReviveBlast` prefabs in `Assembly-CSharp.dll`.
//!
//! Sources:
//! - `BroniversalSoldier.cs:67-82` (`FixedUpdate`: `firingInputs` history up to
//!   55/56 frames for delayed zombie ally fire copying)
//! - `BroniversalSoldier.cs:88-105` (`Update`: `serumTime` decay,
//!   `StopSerumFrenzy`, `0.1 s` `Map.ReviveDeadUnits(X, Y, 15f, ..., 1, ...,
//!   reviveBros: false)`)
//! - `BroniversalSoldier.cs:106-116` (`Update`: 3-round burst follow-ups every
//!   `0.07 s` at `(X + 14*dir, Y + 8.5)`, `vx = 420*dir`)
//! - `BroniversalSoldier.cs:139-161` (`Update`: `deathGracePeriod = 0.66 s`,
//!   frenzy self-revive `vy = 110`, `SetInvulnerable(0.2f)`, `cannotGibTime = 0.2f`,
//!   `serumTime = 0.2f`)
//! - `BroniversalSoldier.cs:209-225` (`PressSpecial`: during death grace
//!   `elapsed < 0.66 - 0.0333 = 0.6267 s && SpecialAmmo > 0`, calls `UseSpecial()`)
//! - `BroniversalSoldier.cs:251-285` (`CanReduceLives`, `Death`, `Gib`: no life
//!   loss and no gibbing during serum frenzy unless out-of-bounds)
//! - `BroniversalSoldier.cs:291-298, 439-447` (`UseFire`, `FireWeapon`: 3-round
//!   burst, `extraFireDelay = 0.30 s` or `× 0.33` in serum frenzy, muzzle
//!   `(X + 14*dir, Y + 8.5)`, `vx = 420*dir`, `vy = ±10`, `gunFrame = 3`, shell
//!   casing + muzzle flash + attack SFX)
//! - `BroniversalSoldier.cs:449-469` (`UseSpecial`: `SpecialAmmo--`,
//!   `ReviveBlast` at `(X, Y + 8)`, `serumTime = serumDuration (6.5 s)`,
//!   `serumFrenzy = true`, `cannotGibTime = 6.5 s`, `PlaySpecial4Sound`)
//! - `BroniversalSoldier.cs:466-532` (`CopyInput`: delayed
//!   `firingInputs[zombieTimerOffset]`, turn toward hero facing when firing with
//!   `0.25 s` `zombieDelay`, maintain horizontal `zombieOffset`)
//! - `BroniversalSoldier.cs:548-551` & `VanDammeBro.cs:7-188` (shared
//!   `van_damme_kick` melee with `CalculateKickForce` `1.0×` normal / `1.8×`
//!   during serum)
//! - `ReviveBlast.cs:1-78` (`range` starts at `20`, `rangeGrowRate = 170`,
//!   `life = 0.36 s`, `range += rangeGrowRate * (0.1 + frac * 0.9) * dt`,
//!   `0.0334 s` revive tick within `range + 4`, `0.15 s` pause per revive,
//!   `puff_ReviveBlast` 16-frame `128×128` blue ring at
//!   `clamp((range - 20) / 2, 0, 15)`)
//! - `TestVanDammeAnim.cs:1144-1145, 3501-3522, 10644-10726` (`zombieOffset`
//!   `±(14..28)`, `zombieTimerOffset` `2..21`, `AnimateSpecial` FL4/FL7
//!   `useNewThrowingFrames = 1`, `Revive` hop `vy = 120`, `|xI| < 100`)
//! - `BroniversalSoldier` prefab (`speed = 110`, `serumSpeed = 135`,
//!   `serumDuration = 6.5`, `_jumpForce = 260`, `fireRate = 0.12`,
//!   `extraFireDelay = 0.30`, `originalSpecialAmmo = 3`, `meleeType = 7`
//!   `VanDammeKick`, `useNewThrowingFrames = 1`, `BulletRambro` `damage = 1`,
//!   `life = 0.45`, `gunSprite` `32×32`)
//!
//! Unused / dead / out-of-scope original code (C8 / C11):
//! - `EXTRA_DISARMED` (`0`, `Broniversal Soldier Gun Disarmed Anim` ->
//!   `bros/20_gun_disarmed.rgba`): extracted and loaded per C5 spec, unused in
//!   campaign per C11 (`BroniversalSoldier.cs:40, 62, 193` never swaps to a
//!   disarmed gun material in campaign).
//! - Unreachable legacy kick code in `BroniversalSoldier.cs`: `RunKicking`
//!   (`:169-185`), `StopKicking` (`:355-363`), `kickFrames > 0` body cell
//!   `(0, 7)` (`:415-419`), and prefab `kickXForce = 330` / `kickYForce = 150`
//!   are dead code because `kickFrames` is never incremented (`meleeType = 7`
//!   uses `VanDammeBro.StartCustomMelee`).
//! - Out-of-scope original calls: `Map.DisturbWildLife`, `Map.ForgetPlayer`,
//!   `HeroController.FlashSpecialAmmo`, `HeroController.SetAvatarCalm`,
//!   `RemoveAcid`.

mod death;
mod revive;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::spawn_primary_shot;
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, Player};
use super::{BodyLook, BroCtx, GunLook, Motion, van_damme_kick};

pub(crate) use death::{intercept_death, run_dead};
pub use revive::update_revived_allies;

/// Index into `PlayerSprites.extra` for Broniversal Soldier (`id = 20`).
/// Extracted and loaded per C5 spec; unused in campaign per C11.
#[allow(dead_code)]
pub(crate) const EXTRA_DISARMED: usize = 0;

const BASE_SPEED: f32 = 110.0;
const SERUM_SPEED: f32 = 135.0;
const SERUM_DURATION: f32 = 6.5;
const SERUM_REVIVE_INTERVAL: f32 = 0.1;
const SERUM_KICK_FORCE_MULT: f32 = 1.8;

const BURST_INTERVAL: f32 = 0.07;
const EXTRA_FIRE_DELAY: f32 = 0.30;
const SERUM_DELAY_MULT: f32 = 0.33;
const MUZZLE_OFFSET_X: f32 = 14.0;
const MUZZLE_OFFSET_Y: f32 = 8.5;
const BULLET_SPEED_X: f32 = 420.0;
const BULLET_SPREAD_Y: f32 = 10.0;

const FIRING_HISTORY_CAP: usize = 56;

/// Per-bro runtime state for Broniversal Soldier (`id = 20`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BroniversalState {
    pub burst_left: u8,
    pub burst_timer: f32,
    pub fire_delay: f32,
    pub serum_time: f32,
    pub revive_tick: f32,
    pub death_grace: f32,
    pub self_revive_used: bool,
    pub frenzy_kills: u32,
    pub in_death_grace: bool,
    pub grace_expired: bool,
    pub serum_fx_tick: f32,
    pub firing_inputs: Vec<bool>,
    pub pending_serum_revive: Option<Vec2>,
}

/// Expanding blue revive ring spawned by Broniversal Soldier's Special
/// (`ReviveBlast.cs:1-78`).
#[derive(Component, Debug, Clone)]
pub struct ReviveBlast {
    pub origin: Vec2,
    pub range: f32,
    pub life: f32,
    pub tick: f32,
    pub life_start: f32,
    pub pause: f32,
    pub revive_count: u32,
    pub initial_try_done: bool,
}

/// Friendly undead Mook revived by `ReviveBlast` or Broniversal's serum aura
/// (`BroniversalSoldier.cs:466-532`, `TestVanDammeAnim.cs:10644-10726`).
#[derive(Component, Debug, Clone)]
pub struct RevivedAlly {
    pub vel: Vec2,
    pub facing: f32,
    pub fire_delay: f32,
    pub copy_delay: f32,
    pub offset_x: f32,
    pub grounded: bool,
    pub life: i32,
    pub timer_offset: usize,
    pub gun_entity: Option<Entity>,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub run_time: f32,
    pub rng: u32,
}

/// Child gun sprite belonging to a [`RevivedAlly`].
#[derive(Component, Debug, Default)]
pub struct RevivedAllyGun;

pub(super) fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xB401_2020;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

pub(super) fn record_fire_input(st: &mut BroniversalState, firing: bool) {
    if st.firing_inputs.len() >= FIRING_HISTORY_CAP {
        st.firing_inputs.pop();
    }
    st.firing_inputs.insert(0, firing);
}

/// Speed multiplier during super-soldier serum (`serumSpeed = 135` vs `speed = 110`).
pub(crate) fn stat_scale(b: &ActiveSpecialBuffs) -> (f32, f32) {
    if b.broniversal.serum_time > 0.0 {
        (SERUM_SPEED / BASE_SPEED, 1.0)
    } else {
        (1.0, 1.0)
    }
}

/// Per-frame live update: records fire history, tracks frenzy kills, ticks
/// serum duration and `0.1 s` proximity corpse revive (`BroniversalSoldier.cs:67-105`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let strike_kills = ctx
        .fb
        .strikes
        .as_deref()
        .map(|s| s.hits.iter().filter(|h| h.killed).count() as u32)
        .unwrap_or(0);
    let firing = ctx.input.fire_held || ctx.input.fire_just_pressed;
    let mut emit_sparks = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.broniversal;
        st.in_death_grace = false;
        st.grace_expired = false;
        st.death_grace = 0.0;
        record_fire_input(st, firing);

        if st.serum_time > 0.0 {
            st.frenzy_kills = st.frenzy_kills.saturating_add(strike_kills);
            st.serum_time = (st.serum_time - ctx.t).max(0.0);
            if st.serum_time <= 0.0 {
                st.revive_tick = 0.0;
                st.serum_fx_tick = 0.0;
            } else {
                st.revive_tick += ctx.t;
                if st.revive_tick >= SERUM_REVIVE_INTERVAL {
                    st.revive_tick -= SERUM_REVIVE_INTERVAL;
                    st.pending_serum_revive = Some(ctx.pos);
                }
                st.serum_fx_tick += ctx.t;
                if st.serum_fx_tick >= 0.22 {
                    st.serum_fx_tick -= 0.22;
                    emit_sparks = true;
                }
            }
        }
    }

    if emit_sparks {
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: ctx.pos + Vec2::new(0.0, 10.0),
            },
        );
    }
}

/// Applies shared Van Damme kick movement when kicking (`VanDammeBro.cs:7-39`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.van_damme_kick.active)
    {
        van_damme_kick::kick_movement(ctx, run_speed);
    }
    Motion::default()
}

/// Runs Broniversal Soldier's 3-round burst rifle (`BroniversalSoldier.cs:106-116,
/// 291-298, 439-447`): 3 rounds `0.07 s` apart at `420 * dir`, then `extraFireDelay`
/// `0.30 s` (`× 0.33` while serum is active).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.van_damme_kick.active);
    let can_fire = !ctx.player.using_special && !busy;

    let fire = ctx.input.fire_held || ctx.input.fire_just_pressed;
    let mut should_fire = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.broniversal;
        if st.burst_left == 0 && st.fire_delay > 0.0 {
            st.fire_delay = (st.fire_delay - ctx.t).max(0.0);
        }
        if can_fire {
            if st.burst_left > 0 {
                st.burst_timer += ctx.t;
                if st.burst_timer >= BURST_INTERVAL {
                    st.burst_timer -= BURST_INTERVAL;
                    st.burst_left -= 1;
                    should_fire = true;
                    if st.burst_left == 0 {
                        st.burst_timer = 0.0;
                        st.fire_delay = if st.serum_time > 0.0 {
                            EXTRA_FIRE_DELAY * SERUM_DELAY_MULT
                        } else {
                            EXTRA_FIRE_DELAY
                        };
                    }
                }
            } else if fire && st.fire_delay <= 0.0 {
                st.burst_left = 2;
                st.burst_timer = 0.0;
                should_fire = true;
            }
        }
    }

    if should_fire {
        fire_round(ctx);
    }
    true
}

fn fire_round(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let muzzle = ctx.pos + Vec2::new(dir * MUZZLE_OFFSET_X, MUZZLE_OFFSET_Y);
    let vy = (next_unit(ctx.rng) * 2.0 - 1.0) * BULLET_SPREAD_Y;
    let vel = Vec2::new(dir * BULLET_SPEED_X, vy);

    ctx.player.gun_frame = 3;
    ctx.player.gun_counter = 0.0;
    spawn_primary_shot(
        ctx.commands,
        muzzle,
        vel,
        ctx.def.projectile,
        1,
        ctx.sprites.projectile.clone(),
        Color::WHITE,
        dir < 0.0,
    );
    emit_sfx(&mut ctx.fb.sfx, Sfx::BroPrimary);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing: dir,
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::RambroShellCasing {
            pos: Vec2::new(muzzle.x - dir * 15.0, muzzle.y + 3.0),
            facing: dir,
        },
    );
}

/// Steps Broniversal Soldier's `AnimateSpecial` (`useNewThrowingFrames = 1`,
/// FL4 calls `UseSpecial` -> `ReviveBlast` + `6.5 s` serum, FL7 ends;
/// `BroniversalSoldier.cs:449-469`, `TestVanDammeAnim.cs:3501-3522`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if !ctx.player.using_special {
        return true;
    }
    if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.van_damme_kick.active)
    {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        return true;
    }
    if ctx.player.frame >= 4 && !ctx.player.special_thrown {
        ctx.player.special_thrown = true;
        if ctx.player.special_ammo > 0 {
            ctx.player.special_ammo -= 1;
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                let st = &mut b.broniversal;
                st.serum_time = SERUM_DURATION;
                st.revive_tick = 0.0;
                st.serum_fx_tick = 0.0;
                st.self_revive_used = false;
                st.frenzy_kills = 0;
            }
            let blast_origin = ctx.pos + Vec2::new(0.0, 8.0);
            revive::spawn_revive_blast(ctx.commands, ctx.fb.slot(), blast_origin);
            emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::ElectricSparks { pos: blast_origin },
            );
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::DistortionRing { pos: blast_origin },
            );
            if let Some(sh) = ctx.fb.shake.as_deref_mut() {
                sh.add(0.2);
            }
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

/// Starts Broniversal Soldier's shared Van Damme kick (`VanDammeBro.cs:105-123`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    van_damme_kick::start_kick(ctx);
    true
}

/// Steps shared Van Damme kick with `1.8×` kick force while serum is active
/// (`BroniversalSoldier.cs:548-551`).
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    let force_scale = if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.broniversal.serum_time > 0.0)
    {
        SERUM_KICK_FORCE_MULT
    } else {
        1.0
    };
    van_damme_kick::tick_kick(ctx, force_scale);
}

/// Body sprite override during Van Damme kick (`VanDammeBro.cs:84-95`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.van_damme_kick.active {
        return Some(BodyLook {
            sheet: None,
            cell: van_damme_kick::kick_cell(b),
        });
    }
    None
}

/// Gun sprite override (C5; `BroniversalSoldier.cs:443`,
/// `TestVanDammeAnim.cs:9544`): hidden during special, kick, ladders, and wall-cling.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden =
        player.using_special || b.van_damme_kick.active || player.on_ladder || player.wall_dir != 0;
    let cell = if player.gun_frame > 0 {
        (player.gun_frame.clamp(0, 7) as usize, 0)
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
