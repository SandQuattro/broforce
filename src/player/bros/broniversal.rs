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

use std::sync::atomic::{AtomicU32, Ordering};

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{DoodadSprites, EnemyBullet, MookCorpse, revive_corpse};
use crate::parallax::TILE;
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, Z_VFX, emit_vfx};

use super::super::movement::{apply_ground_friction, frame_rect};
use super::super::weapons::spawn_primary_shot;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, BroEntityEnv, GRAVITY, GUN_ANIM_STEP, MAX_DT, Player,
    PlayerLife, SPRITE_OFFSET_Y, TERRAIN_HALF,
};
use super::{BodyLook, BroCtx, GunLook, Motion, van_damme_kick};

/// Index into `PlayerSprites.extra` for Broniversal Soldier (`id = 20`).
/// Extracted and loaded per C5 spec; unused in campaign per C11.
#[allow(dead_code)]
pub(crate) const EXTRA_DISARMED: usize = 0;

const BASE_SPEED: f32 = 110.0;
const SERUM_SPEED: f32 = 135.0;
const SERUM_DURATION: f32 = 6.5;
const SERUM_REVIVE_INTERVAL: f32 = 0.1;
const SERUM_REVIVE_RANGE: f32 = 15.0;
const SERUM_KICK_FORCE_MULT: f32 = 1.8;

const BURST_INTERVAL: f32 = 0.07;
const EXTRA_FIRE_DELAY: f32 = 0.30;
const SERUM_DELAY_MULT: f32 = 0.33;
const MUZZLE_OFFSET_X: f32 = 14.0;
const MUZZLE_OFFSET_Y: f32 = 8.5;
const BULLET_SPEED_X: f32 = 420.0;
const BULLET_SPREAD_Y: f32 = 10.0;

const DEATH_GRACE_PERIOD: f32 = 0.66;
const DEATH_GRACE_CUTOFF_MARGIN: f32 = 0.0333;
const SELF_REVIVE_VY: f32 = 110.0;
const SELF_REVIVE_INVULN: f32 = 0.2;
const SELF_REVIVE_SERUM: f32 = 0.2;

const REVIVE_BLAST_START_RANGE: f32 = 20.0;
const REVIVE_BLAST_GROW_RATE: f32 = 170.0;
const REVIVE_BLAST_LIFE: f32 = 0.36;
const REVIVE_BLAST_TICK: f32 = 0.0334;
const REVIVE_BLAST_PAUSE: f32 = 0.15;
const REVIVE_BLAST_FRAME_PX: f32 = 128.0;

const FIRING_HISTORY_CAP: usize = 56;
const ALLY_RUN_SPEED: f32 = 90.0;
const ALLY_JUMP_VY: f32 = 240.0;
const ALLY_FIRE_DELAY: f32 = 0.35;
const ALLY_BULLET_SPEED: f32 = 350.0;

static BLAST_Z_SEQ: AtomicU32 = AtomicU32::new(0);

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

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xB401_2020;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn spawn_revive_blast(commands: &mut Commands, origin: Vec2) {
    let seq = BLAST_Z_SEQ.fetch_add(1, Ordering::Relaxed) % 500;
    commands.spawn((
        ReviveBlast {
            origin,
            range: REVIVE_BLAST_START_RANGE,
            life: REVIVE_BLAST_LIFE,
            tick: 0.0,
            life_start: REVIVE_BLAST_LIFE,
            pause: 0.0,
            revive_count: 0,
            initial_try_done: false,
        },
        Sprite {
            rect: Some(Rect::new(
                0.0,
                0.0,
                REVIVE_BLAST_FRAME_PX,
                REVIVE_BLAST_FRAME_PX,
            )),
            custom_size: Some(Vec2::splat(REVIVE_BLAST_FRAME_PX)),
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_VFX + 1.2 + (seq as f32) * 1e-4),
    ));
}

fn record_fire_input(st: &mut BroniversalState, firing: bool) {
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
    let can_fire =
        !ctx.player.on_ladder && ctx.player.wall_dir == 0 && !ctx.player.using_special && !busy;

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
            spawn_revive_blast(ctx.commands, blast_origin);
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

/// Holds life deduction during the `0.66 s` frenzy death grace window
/// (`BroniversalSoldier.cs:251-269`).
pub(crate) fn intercept_death(
    b: &mut ActiveSpecialBuffs,
    life: &mut PlayerLife,
    _player: &mut Player,
) -> bool {
    let st = &mut b.broniversal;
    if st.grace_expired {
        return false;
    }
    if st.in_death_grace {
        return st.death_grace > 0.0;
    }
    if st.serum_time > 0.0 && !st.self_revive_used {
        st.in_death_grace = true;
        st.death_grace = DEATH_GRACE_PERIOD;
        life.hit_applied = false;
        return true;
    }
    false
}

/// Ticks the `0.66 s` death grace window while downed: pressing Special within
/// the first `0.6267 s` (`deathGracePeriod - 0.0333`) self-revives with
/// `vy = 110`, `invuln = 0.2 s`, `serum_time = 0.2 s`, and zero lives spent
/// (`BroniversalSoldier.cs:139-161, 209-225`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;

    let mut do_self_revive = false;
    let in_grace;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        van_damme_kick::cancel_kick(b);
        let st = &mut b.broniversal;
        record_fire_input(st, false);
        st.burst_left = 0;
        st.burst_timer = 0.0;
        st.pending_serum_revive = None;

        // Out-of-bounds pit fall always kills immediately (`BroniversalSoldier.cs:275`).
        if ctx.pos.y < -TILE * 3.0 {
            st.in_death_grace = false;
            st.death_grace = 0.0;
            st.grace_expired = true;
            st.serum_time = 0.0;
            return;
        }

        if st.serum_time > 0.0 && !st.in_death_grace && !st.grace_expired && !st.self_revive_used {
            st.in_death_grace = true;
            st.death_grace = DEATH_GRACE_PERIOD;
        }

        if st.in_death_grace {
            if ctx.input.special_just_pressed
                && st.death_grace > DEATH_GRACE_CUTOFF_MARGIN
                && ctx.player.special_ammo > 0
            {
                st.in_death_grace = false;
                st.death_grace = 0.0;
                st.grace_expired = false;
                st.self_revive_used = true;
                st.serum_time = SELF_REVIVE_SERUM;
                st.revive_tick = 0.0;
                do_self_revive = true;
            } else {
                st.death_grace = (st.death_grace - ctx.t).max(0.0);
                if st.death_grace <= 0.0 {
                    st.in_death_grace = false;
                    st.grace_expired = true;
                    st.serum_time = 0.0;
                }
            }
        }
        in_grace = st.in_death_grace;
    } else {
        in_grace = false;
    }

    if do_self_revive {
        ctx.player.special_ammo -= 1;
        if let Some(life) = ctx.life.as_deref_mut() {
            life.dead = false;
            life.hit_applied = false;
            life.timer = 0.0;
            life.invuln = SELF_REVIVE_INVULN;
        }
        ctx.player.vel.y = SELF_REVIVE_VY;
        ctx.player.grounded = false;
        let blast_origin = ctx.pos + Vec2::new(0.0, 8.0);
        spawn_revive_blast(ctx.commands, blast_origin);
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_sfx(&mut ctx.fb.sfx, Sfx::Rescue);
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: blast_origin });
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks { pos: blast_origin },
        );
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::DistortionRing { pos: blast_origin },
        );
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.25);
        }
        return;
    }

    // Settle airborne downed body onto terrain during the death grace window.
    if in_grace {
        if ctx.player.grounded && !standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x) {
            ctx.player.grounded = false;
        }
        if !ctx.player.grounded {
            ctx.player.vel.x = apply_ground_friction(ctx.player.vel.x, ctx.t);
            ctx.player.vel.y = (ctx.player.vel.y - GRAVITY * ctx.t).max(-400.0);
            let (moved, _, hit_y) =
                move_and_collide(ctx.grid, ctx.pos, TERRAIN_HALF, ctx.player.vel * ctx.t);
            ctx.pos = moved;
            if (hit_y && ctx.player.vel.y < 0.0)
                || standing_on_solid(ctx.grid, moved, TERRAIN_HALF.x)
            {
                ctx.player.grounded = true;
                ctx.player.vel = Vec2::ZERO;
            }
        }
    }
}

struct ReviveCtx<'a, 'w, 's, 'f> {
    commands: &'a mut Commands<'w, 's>,
    doodad_sprites: Option<&'a DoodadSprites>,
    corpses: &'a [(Entity, Vec2)],
    already_revived: &'a mut Vec<Entity>,
    hero_facing: f32,
    seed: &'a mut u32,
    sfx: &'a mut Option<ResMut<'f, Messages<Sfx>>>,
    vfx: &'a mut Option<ResMut<'f, Messages<VfxEvent>>>,
}

fn try_revive_one(rctx: &mut ReviveCtx, origin: Vec2, range: f32) -> bool {
    let mut best: Option<(f32, Entity, Vec2)> = None;
    for &(ce, c_feet) in rctx.corpses {
        if rctx.already_revived.contains(&ce) {
            continue;
        }
        let c_center = c_feet + Vec2::new(0.0, 6.0);
        let dist = c_center.distance(origin).min(c_feet.distance(origin));
        if dist <= range && best.is_none_or(|(b, _, _)| dist < b) {
            best = Some((dist, ce, c_feet));
        }
    }
    let Some((_, ce, c_feet)) = best else {
        return false;
    };
    rctx.already_revived.push(ce);
    *rctx.seed = rctx
        .seed
        .wrapping_mul(1_664_525)
        .wrapping_add(1_013_904_223);
    revive_corpse(
        rctx.commands,
        rctx.doodad_sprites,
        ce,
        c_feet,
        rctx.hero_facing,
        *rctx.seed,
    );
    emit_sfx(rctx.sfx, Sfx::Rescue);
    emit_vfx(
        rctx.vfx,
        VfxEvent::ElectricSparks {
            pos: c_feet + Vec2::new(0.0, 10.0),
        },
    );
    emit_vfx(
        rctx.vfx,
        VfxEvent::WhitePop {
            pos: c_feet + Vec2::new(0.0, 10.0),
        },
    );
    true
}

/// Steps Broniversal Soldier's `ReviveBlast` expanding blue rings, serum
/// proximity corpse revives, and `RevivedAlly` zombie companions
/// (`ReviveBlast.cs:1-78`, `BroniversalSoldier.cs:96-104, 466-532`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_revived_allies(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut env: BroEntityEnv,
    mut rng: Local<u32>,
    player_q: Query<
        (&Player, &Transform, Option<&PlayerLife>),
        (
            Without<ReviveBlast>,
            Without<RevivedAlly>,
            Without<RevivedAllyGun>,
            Without<MookCorpse>,
            Without<EnemyBullet>,
        ),
    >,
    mut blasts: Query<
        (Entity, &mut ReviveBlast, &mut Sprite),
        (
            Without<Player>,
            Without<RevivedAlly>,
            Without<RevivedAllyGun>,
            Without<MookCorpse>,
            Without<EnemyBullet>,
        ),
    >,
    mut allies: Query<
        (Entity, &mut RevivedAlly, &mut Transform, &mut Sprite),
        (
            Without<Player>,
            Without<ReviveBlast>,
            Without<RevivedAllyGun>,
            Without<MookCorpse>,
            Without<EnemyBullet>,
        ),
    >,
    mut ally_guns: Query<
        (&mut Sprite, &mut Transform),
        (
            With<RevivedAllyGun>,
            Without<Player>,
            Without<ReviveBlast>,
            Without<RevivedAlly>,
            Without<MookCorpse>,
            Without<EnemyBullet>,
        ),
    >,
    corpses: Query<
        (Entity, &MookCorpse, &Transform),
        (
            Without<Player>,
            Without<ReviveBlast>,
            Without<RevivedAlly>,
            Without<RevivedAllyGun>,
            Without<EnemyBullet>,
        ),
    >,
    enemy_bullets: Query<
        (Entity, &Transform),
        (
            With<EnemyBullet>,
            Without<Player>,
            Without<ReviveBlast>,
            Without<RevivedAlly>,
            Without<RevivedAllyGun>,
            Without<MookCorpse>,
        ),
    >,
) {
    if !env.owner_is(20) {
        for (e, _, _) in &blasts {
            commands.entity(e).try_despawn();
        }
        for (e, _, _, _) in &allies {
            commands.entity(e).try_despawn();
        }
        return;
    }
    if env.paused() {
        return;
    }
    if *rng == 0 {
        *rng = 0x20A1_1E50;
    }

    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world_w = grid.world_size().x;
    let Ok((hero, hero_tf, hero_life)) = player_q.single() else {
        return;
    };
    let hero_feet = hero_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let hero_facing = hero.facing;
    let hero_alive = hero_life.is_none_or(|l| !l.dead);

    let (pending_serum_revive, firing_inputs) = if let Some(b) = env.fb.buffs.as_deref_mut() {
        (
            b.broniversal.pending_serum_revive.take(),
            b.broniversal.firing_inputs.clone(),
        )
    } else {
        (None, Vec::new())
    };

    let revivable_corpses: Vec<(Entity, Vec2)> = corpses
        .iter()
        .filter(|(_, c, _)| c.vel.x.abs() < 100.0)
        .map(|(ce, _, ctf)| {
            (
                ce,
                ctf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            )
        })
        .collect();
    let mut already_revived: Vec<Entity> = Vec::new();

    {
        let mut rctx = ReviveCtx {
            commands: &mut commands,
            doodad_sprites: doodad_sprites.as_deref(),
            corpses: &revivable_corpses,
            already_revived: &mut already_revived,
            hero_facing,
            seed: &mut rng,
            sfx: &mut env.fb.sfx,
            vfx: &mut env.fb.vfx,
        };

        // --- 1. Step `ReviveBlast` expanding blue rings (`ReviveBlast.cs:34-76`) ---
        for (entity, mut blast, mut sprite) in &mut blasts {
            if let Some(vs) = env.vfx_sprites.as_deref()
                && sprite.image == Handle::default()
            {
                sprite.image = vs.revive_blast.clone();
            }

            if !blast.initial_try_done {
                blast.initial_try_done = true;
                if try_revive_one(&mut rctx, blast.origin, blast.range + 4.0) {
                    blast.pause = REVIVE_BLAST_PAUSE;
                    blast.tick = REVIVE_BLAST_TICK;
                    blast.revive_count += 1;
                }
            }

            if blast.pause > 0.0 {
                blast.pause = (blast.pause - dt).max(0.0);
                continue;
            }

            blast.life -= dt;
            if blast.life <= 0.0 {
                try_revive_one(&mut rctx, blast.origin, blast.range + 4.0);
                rctx.commands.entity(entity).try_despawn();
                continue;
            }

            let frac = (blast.life / blast.life_start.max(1e-4)).clamp(0.0, 1.0);
            blast.range += REVIVE_BLAST_GROW_RATE * (0.1 + frac * 0.9) * dt;
            let frame_idx =
                ((blast.range - REVIVE_BLAST_START_RANGE) * 0.5).clamp(0.0, 15.0) as usize;
            sprite.rect = Some(Rect::new(
                frame_idx as f32 * REVIVE_BLAST_FRAME_PX,
                0.0,
                (frame_idx + 1) as f32 * REVIVE_BLAST_FRAME_PX,
                REVIVE_BLAST_FRAME_PX,
            ));

            blast.tick += dt;
            if blast.tick >= REVIVE_BLAST_TICK {
                blast.tick -= REVIVE_BLAST_TICK;
                if try_revive_one(&mut rctx, blast.origin, blast.range + 4.0) {
                    blast.pause = REVIVE_BLAST_PAUSE;
                    blast.tick = REVIVE_BLAST_TICK;
                    blast.revive_count += 1;
                }
            }
        }

        // --- 2. Serum `0.1 s` proximity corpse revive within `15 px` (`BroniversalSoldier.cs:96-104`) ---
        if let Some(serum_pos) = pending_serum_revive {
            try_revive_one(&mut rctx, serum_pos, SERUM_REVIVE_RANGE);
        }
    }

    // --- 3. Step `RevivedAlly` zombie companions (`BroniversalSoldier.cs:466-532`) ---
    let input = env.input.as_deref().copied().unwrap_or_default();
    let mut consumed_bullets: Vec<Entity> = Vec::new();
    let bullet_img = doodad_sprites
        .as_deref()
        .map(|d| d.bullet.clone())
        .or_else(|| env.sprites.as_deref().and_then(|s| s.projectile.clone()));

    for (entity, mut ally, mut tf, mut sprite) in &mut allies {
        let mut pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);

        // Enemy bullet collision.
        let hit_center = pos + Vec2::new(0.0, 10.0);
        for (be, btf) in &enemy_bullets {
            if consumed_bullets.contains(&be) {
                continue;
            }
            if btf.translation.truncate().distance(hit_center) <= 10.0 {
                consumed_bullets.push(be);
                commands.entity(be).try_despawn();
                ally.life -= 1;
                break;
            }
        }
        if ally.life <= 0 || pos.y < -64.0 {
            emit_sfx(&mut env.fb.sfx, Sfx::MookDeath);
            emit_vfx(
                &mut env.fb.vfx,
                VfxEvent::BloodBurst {
                    pos: hit_center,
                    count: 8,
                    big: false,
                },
            );
            commands.entity(entity).try_despawn();
            continue;
        }

        // `BroniversalSoldier.CopyInput` (`BroniversalSoldier.cs:466-532`).
        ally.copy_delay = (ally.copy_delay - dt).max(0.0);
        let mut left = hero_alive && input.move_x < -0.1;
        let mut right = hero_alive && input.move_x > 0.1;
        let jump = hero_alive && input.jump_just_pressed;
        let ally_fire = if hero_alive {
            firing_inputs
                .get(ally.timer_offset)
                .copied()
                .unwrap_or(false)
        } else {
            false
        };

        if ally_fire {
            if hero_facing < 0.0 && ally.facing > 0.0 {
                left = true;
                ally.copy_delay = 0.25;
            }
            if hero_facing > 0.0 && ally.facing < 0.0 {
                right = true;
                ally.copy_delay = 0.25;
            }
        }

        if ally.copy_delay <= 0.0 && hero_alive && !left && !right && !ally_fire {
            let target_x = hero_feet.x + hero_facing * ally.offset_x;
            let deadband = ALLY_RUN_SPEED * 0.2;
            if pos.x < target_x - deadband {
                right = true;
            } else if pos.x > target_x + deadband {
                left = true;
            }
        }

        if left && !right {
            ally.facing = -1.0;
            ally.vel.x = -ALLY_RUN_SPEED;
        } else if right && !left {
            ally.facing = 1.0;
            ally.vel.x = ALLY_RUN_SPEED;
        } else if ally.grounded {
            ally.vel.x = apply_ground_friction(ally.vel.x, dt);
        }

        if jump && ally.grounded {
            ally.vel.y = ALLY_JUMP_VY;
            ally.grounded = false;
        }

        ally.vel.y = (ally.vel.y - GRAVITY * dt).max(-400.0);
        let (moved, hit_x, hit_y) = move_and_collide(&grid, pos, TERRAIN_HALF, ally.vel * dt);
        pos = moved;
        if hit_x {
            ally.vel.x = 0.0;
        }
        if hit_y {
            ally.vel.y = 0.0;
        }
        pos.x = pos.x.clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);
        ally.grounded = standing_on_solid(&grid, pos, TERRAIN_HALF.x);

        // Gun recoil decay & delayed firing.
        if ally.gun_frame > 0 {
            ally.gun_counter += dt;
            while ally.gun_counter > GUN_ANIM_STEP && ally.gun_frame > 0 {
                ally.gun_counter -= GUN_ANIM_STEP;
                ally.gun_frame -= 1;
            }
        }
        ally.fire_delay = (ally.fire_delay - dt).max(0.0);
        if ally_fire && ally.fire_delay <= 0.0 {
            ally.fire_delay = ALLY_FIRE_DELAY;
            ally.gun_frame = 3;
            ally.gun_counter = 0.0;
            let dir = ally.facing;
            let muzzle = pos + Vec2::new(dir * 12.0, 8.5);
            let vy = (next_unit(&mut ally.rng) * 2.0 - 1.0) * 10.0;
            let mut bdef = bro_defs::BROS[20].projectile;
            bdef.class = "BulletMook";
            bdef.damage = 1;
            bdef.life = 0.45;
            spawn_primary_shot(
                &mut commands,
                muzzle,
                Vec2::new(dir * ALLY_BULLET_SPEED, vy),
                bdef,
                1,
                bullet_img.clone(),
                Color::srgb(0.75, 1.0, 0.8),
                dir < 0.0,
            );
            emit_sfx(&mut env.fb.sfx, Sfx::Rifle);
            emit_vfx(
                &mut env.fb.vfx,
                VfxEvent::MuzzleFlash {
                    pos: muzzle,
                    facing: dir,
                },
            );
        }

        // Body & child gun visuals.
        tf.translation.x = pos.x;
        tf.translation.y = pos.y + SPRITE_OFFSET_Y;
        sprite.flip_x = ally.facing < 0.0;
        let (body_col, body_row) = if !ally.grounded {
            (if ally.vel.y >= 0.0 { 1 } else { 5 }, 2)
        } else if ally.vel.x.abs() > 5.0 {
            ally.run_time += dt;
            (((ally.run_time / 0.025) as usize) % 8, 1)
        } else {
            (0, 0)
        };
        sprite.rect = Some(frame_rect(body_col, body_row));

        if let Some(gun_e) = ally.gun_entity
            && let Ok((mut gsp, mut gtf)) = ally_guns.get_mut(gun_e)
        {
            gsp.flip_x = ally.facing < 0.0;
            gtf.translation.x = 0.0;
            gtf.translation.y = 0.0;
            let (gc, gr) = if ally.gun_frame > 0 {
                (ally.gun_frame.clamp(0, 3) as usize, 0)
            } else if ally.grounded && ally.vel.x.abs() > 5.0 {
                (body_col, 1)
            } else {
                (0, 0)
            };
            gsp.rect = Some(frame_rect(gc, gr));
        }
    }
}
