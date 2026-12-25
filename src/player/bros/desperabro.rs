//! **Desperabro (`id = 40`)** and his Mariachi band (**Campa** & **Quino**) —
//! exact 1-to-1 parity module matching `Desperabro.cs` and `Desperabro` prefab
//! in `Assembly-CSharp.dll`.
//!
//! Sources:
//! - `Desperabro.cs:126-226` (`Update`: `handResetTimer`, `slideExtraSpeed`
//!   decay, slide-roll 8 px projectile deflection at `(X + 6*dir, Y + 6)`,
//!   dash + Down roll trigger with `0.7 s` cooldown, `4.2 s` serenade timer,
//!   `0.0334 s` `Map.MakeMooksDance(X, Y, 200, 64, 0.2)` pulse, `WallDrag = false`,
//!   band death-fight `5.0 s` takeover, band `0.5 s` enemy scan in half `(160, 16)`
//!   on both sides with `1.5 s` `gunFightFireTimer`, jump clears `rollingFrames`)
//! - `Desperabro.cs:227-244` (`AnimateGuitarSprite`, `NextGuitarFrame`:
//!   `0.0334 s` step, cells `(27 - n, 0)` on `Desperabro_guitar_anim`)
//! - `Desperabro.cs:246-301` (`UseFire`, `FireWeapon`: early-ends serenade on
//!   Fire; alternating `firingHand` `+1 / -1`, muzzle `(X + 11*dir + 6*hand*dir, Y + 8)`,
//!   4 pellets `(240*dir, ±75)` and `(264*dir, ±25)`, `handResetTimer = 0.2`,
//!   `fireDelay = 0.05` after hand `+1` flips to `-1` and `0.4` after hand `-1`
//!   flips to `+1`; Campa `Rocket` `150 px/s` dmg 10 range 32 every `0.7 s`,
//!   Quino `BulletRambro` `400 px/s` `vy` `±10` dmg 1 every `0.1 s`, band gun row 1)
//! - `Desperabro.cs:304-322` (`UseSpecial`: spends 1 ammo to start serenade,
//!   or ends serenade early if already serenading)
//! - `Desperabro.cs:332-409` (`Jump`, `StartDashing` `0.6 s` cooldown /
//!   `rollingFrames = 13` / `slideExtraSpeed = 0.5 * defaultSpeed`, `Land` +
//!   `CanDoRollOnLand` `< -180 px/s` adds `0.3 * |vy|`, `AnimateRolling`
//!   cells `(13 - n, 10)` at `0.025 s` / `0.08 s` mid-slide)
//! - `Desperabro.cs:428-489` (`AnimateKnifeMelee`, `StartMelee`,
//!   `PerformKnifeMeleeAttack`: ends serenade early on Melee; FL2/FL3 at
//!   `0.0125 s`, FL3 hold `0.066 s`, damage 4 half `(14, 24)` at `(X + 8*dir, Y + 8)`
//!   force `(200*dir, 500)`, ends FL7, cells `(25 + clamp(FL, 0, 6), 0)` standing
//!   or `(17 + clamp(FL, 0, 6), 5)` jumping/dashing)
//! - `Desperabro.cs:509-657` (`StartSerenading`, `FinishSerenadingAndUnleashHell`,
//!   `StopSerenading`, `SpawnMariachiBand`, `SetupMariachiBro`: no duck / no wall
//!   climb while serenading; end blinds Mooks within `200 px`, spawns `Musical`
//!   ground wave of range `64` at `Y + headHeight (15)`, flashes hot, jumps when
//!   grounded; Campa/Quino spawn at `X` with `vx = ∓300` (`∓30` in air), Campa
//!   starts guitar frame `7`, Quino starts frame `15`; new band replaces old)
//! - `Desperabro.cs:715-835` (`CheckInput`, `Death`, `SetGunSprite`,
//!   `AnimateActualIdleFrames` idle guitar after > 5 idle frames, > 1.0 s since
//!   serenade end, > 1.6 s since last attack, idle dance `112x28` for `0.666 s`)
//! - `Desperabro` prefab (`speed = 110`, `_jumpForce = 260`, `fireRate = 0.1`,
//!   `bulletSpeed = 240`, `headHeight = 15`, `originalSpecialAmmo = 1`,
//!   `BulletDesperabro` `damage = 3`, `life = 0.15`, `campaBroProjectile` `Rocket`
//!   `damage = 10`, `life = 0.62`, `range = 32`, `quinoBroProjectile` `BulletRambro`
//!   `damage = 1`, `life = 0.45`, `guitarGunSprite` 32x32 offset `(0, 15)`)
//!
//! Out-of-scope original code not ported:
//! - `Sound.StartDippingMusicVolume` / `StopDippingMusicVolume` (`Desperabro.cs:524, 566`,
//!   no per-ability music ducking channel)
//! - `StatisticsController.AddBrotality` / `Map.DisturbWildLife` /
//!   `HeroController.FlashSpecialAmmo` (`Desperabro.cs:255, 321, 539`)

use bevy::prelude::*;

use crate::assets::PlayerSprites;
use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{EnemyBullet, Mook, MookExtra, PureEvil};
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid, sweep_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{apply_ground_friction, frame_rect};
use super::super::weapons::spawn_primary_shot;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, BroEntityEnv, Bullet, GRAVITY, GUN_ANIM_STEP,
    IDLE_FRAME_RATE, MAX_DT, Player, PlayerLife, SPRITE_OFFSET_Y, TERRAIN_HALF, Z_BULLET, Z_PLAYER,
};
use super::ground_wave::{WaveKind, spawn_ground_wave};
use super::{BodyLook, BroCtx, GunLook, Motion, spawn_strike, strike_wall};

/// Indices into `PlayerSprites.extra` for Desperabro (`id = 40`).
/// Must match `EXTRA_SHEETS[40]` in `scripts/extract_bro_defs.py` and
/// `extra_sheets(40)` in `src/assets/mod.rs`.
pub const EXTRA_GUITAR: usize = 0;
pub const EXTRA_CAMPA: usize = 1;
pub const EXTRA_CAMPA_GUITAR: usize = 2;
pub const EXTRA_QUINO: usize = 3;
pub const EXTRA_QUINO_GUITAR: usize = 4;

const BULLET_SPEED: f32 = 240.0;
const PELLET_DAMAGE: i32 = 3;
const PELLET_LIFE: f32 = 0.15;
const MUZZLE_OFFSET_X: f32 = 11.0;
const MUZZLE_OFFSET_Y: f32 = 8.0;
const HAND_MUZZLE_STEP: f32 = 6.0;
const HAND_RESET_TIME: f32 = 0.2;
const DELAY_AFTER_HAND_POS: f32 = 0.05;
const DELAY_AFTER_HAND_NEG: f32 = 0.4;

const SERENADE_DURATION: f32 = 4.2;
const SERENADE_STEP: f32 = 0.0334;
const SERENADE_DANCE_HALF: Vec2 = Vec2::new(200.0, 64.0);
const SERENADE_DANCE_TIME: f32 = 0.2;
const SERENADE_BLIND_RANGE: f32 = 200.0;
const SERENADE_BLIND_TIME: f32 = 9.0;
const SERENADE_WAVE_RANGE: f32 = 64.0;
const HEAD_HEIGHT: f32 = 15.0;

const GUITAR_MAX_FRAME: i32 = 27;
const CAMPA_START_FRAME: i32 = 7;
const QUINO_START_FRAME: i32 = 15;
const BAND_GROUND_VX: f32 = 300.0;
const BAND_AIR_VX: f32 = 30.0;
const BAND_SCAN_INTERVAL: f32 = 0.5;
const BAND_SCAN_HALF: Vec2 = Vec2::new(160.0, 16.0);
const BAND_FIGHT_DURATION: f32 = 1.5;
const BAND_DEATH_FIGHT_DURATION: f32 = 5.0;
const CAMPA_FIRE_RATE: f32 = 0.7;
const CAMPA_ROCKET_SPEED: f32 = 150.0;
const CAMPA_ROCKET_DAMAGE: i32 = 10;
const CAMPA_ROCKET_RANGE: f32 = 32.0;
const CAMPA_ROCKET_LIFE: f32 = 0.62;
const QUINO_FIRE_RATE: f32 = 0.1;
const QUINO_BULLET_SPEED: f32 = 400.0;
const QUINO_BULLET_SPREAD_Y: f32 = 10.0;
const QUINO_BULLET_DAMAGE: i32 = 1;
const QUINO_BULLET_LIFE: f32 = 0.45;

const ROLL_FRAMES: i32 = 13;
const ROLL_RATE_FAST: f32 = 0.025;
const ROLL_RATE_MID: f32 = 0.08;
const ROLL_DEFLECT_RADIUS: f32 = 8.0;
const LAND_ROLL_MIN_VY: f32 = -180.0;
const LAND_ROLL_EXTRA_M: f32 = 0.3;
const DASH_TAP_WINDOW: f32 = 0.30;
const DASH_COOLDOWN_START: f32 = 0.6;
const DASH_COOLDOWN_DOWN: f32 = 0.7;

const MELEE_BASE_RATE: f32 = 0.025;
const MELEE_FAST_RATE: f32 = 0.0125;
const MELEE_FL3_HOLD: f32 = 0.066;
const MELEE_DASH_HOLD: f32 = 0.0334;
const MELEE_DAMAGE: i32 = 4;
const MELEE_HALF: Vec2 = Vec2::new(14.0, 24.0);
const MELEE_OFFSET: Vec2 = Vec2::new(8.0, 8.0);
const MELEE_FORCE: Vec2 = Vec2::new(200.0, 500.0);

const IDLE_DANCE_HALF: Vec2 = Vec2::new(112.0, 28.0);
const IDLE_DANCE_TIME: f32 = 0.666;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MeleeStance {
    #[default]
    Standing,
    Dashing,
    Jumping,
}

/// Companion identity for Desperabro's Mariachi band (`Desperabro.MariachiBroType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandKind {
    Campa,
    Quino,
}

/// Autonomous Mariachi companion (Campa rocket launcher or Quino machine-gun guitar).
#[derive(Component, Debug, Clone)]
pub struct BandMember {
    pub kind: BandKind,
    pub vel: Vec2,
    pub facing: f32,
    pub guitar_frame: i32,
    pub fire_delay: f32,
    pub scan_delay: f32,
    pub fight_time: f32,
    pub grounded: bool,
    pub life: i32,
    pub default_facing: f32,
    pub serenading: bool,
    pub guitar_counter: f32,
    pub dance_tick: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub gun_entity: Option<Entity>,
    pub run_time: f32,
    pub rng: u32,
}

/// Child gun/guitar sprite belonging to a [`BandMember`].
#[derive(Component, Debug, Default)]
pub struct BandMemberGun;

/// Per-bro runtime state for Desperabro (`id = 40`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DesperabroState {
    pub hand: i8,
    pub hand_reset: f32,
    pub fire_delay: f32,
    pub serenade_time: f32,
    pub dance_tick: f32,
    pub guitar_frame: i32,
    pub idle_time: f32,
    pub rolling_frames: i32,
    pub roll_counter: f32,
    pub dash_cooldown: f32,
    pub gunfight_time: f32,
    pub serenading: bool,
    pub guitar_counter: f32,
    pub slide_extra_speed: f32,
    pub dashing: bool,
    pub was_dashing: bool,
    pub last_tap_dir: i8,
    pub tap_timer: f32,
    pub was_move_x: i8,
    pub was_grounded: bool,
    pub prev_vel_y: f32,
    pub roll_deflect_pos: Option<(Vec2, f32)>,
    pub melee_active: bool,
    pub melee_frame: i32,
    pub melee_counter: f32,
    pub melee_hit: bool,
    pub melee_followup: bool,
    pub melee_stance: MeleeStance,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub finish_serenade_cooldown: f32,
    pub last_attack_cooldown: f32,
    pub idle_guitar_playing: bool,
    pub idle_guitar_elapsed: f32,
    pub idle_frame_accum: f32,
    pub idle_frames: i32,
    pub ended_serenade_this_frame: bool,
    pub pending_band_spawn: Option<(Vec2, bool)>,
    pub pending_serenade_end: Option<Vec2>,
    pub pending_death_band_fight: bool,
    pub death_band_triggered: bool,
    pub pending_dance_pulse: Option<(Vec2, Vec2, f32)>,
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xD359_E4A0;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn advance_guitar_frame(frame: &mut i32) {
    *frame -= 1;
    if *frame <= 0 {
        *frame = GUITAR_MAX_FRAME;
    }
}

/// Returns `false` while serenading (`Desperabro.StartSerenading`: `canDuck = false`).
pub(crate) fn can_duck(b: &ActiveSpecialBuffs) -> bool {
    !b.desperabro.serenading
}

/// Returns `false` while serenading (`Desperabro.StartSerenading`: `canWallClimb = false`).
pub(crate) fn can_wall_climb(b: &ActiveSpecialBuffs) -> bool {
    !b.desperabro.serenading
}

/// Speed multiplier from `Desperabro.Update` (`speed = defaultSpeed + slideExtraSpeed`).
pub(crate) fn stat_scale(b: &ActiveSpecialBuffs) -> (f32, f32) {
    let extra = b.desperabro.slide_extra_speed.max(0.0);
    (1.0 + extra / 110.0, 1.0)
}

/// Triggers `Desperabro.StartSerenading` (`Desperabro.cs:509-533`).
fn start_serenading(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let st = &mut b.desperabro;
    st.serenading = true;
    st.serenade_time = 0.0;
    st.dance_tick = 0.0;
    st.guitar_counter = 0.0;
    st.guitar_frame = GUITAR_MAX_FRAME;
    st.rolling_frames = 0;
    st.slide_extra_speed = 0.0;
    st.idle_guitar_playing = false;
    st.idle_frames = 0;
    st.idle_time = 0.0;
    st.idle_guitar_elapsed = 0.0;
    st.pending_band_spawn = Some((ctx.pos, ctx.player.grounded));
    ctx.player.ducking = false;
    ctx.player.wall_dir = 0;
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
    emit_sfx(&mut ctx.fb.sfx, Sfx::MariachiJingle);
}

/// Triggers `Desperabro.FinishSerenadingAndUnleashHell` (`Desperabro.cs:535-561`):
/// stops serenade, signals band to begin gunfight & blinds Mooks within 200 px,
/// spawns a `Musical` ground wave of range 64 at head height (`Y + 15`), flashes
/// hot, and jumps when grounded.
fn finish_serenading_and_unleash_hell(ctx: &mut BroCtx) {
    let was_serenading = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.desperabro.serenading);
    if !was_serenading {
        return;
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        st.serenading = false;
        st.serenade_time = 0.0;
        st.dance_tick = 0.0;
        st.pending_dance_pulse = None;
        st.pending_serenade_end = Some(ctx.pos);
        st.finish_serenade_cooldown = 1.0;
        st.ended_serenade_this_frame = true;
        st.rolling_frames = 0;
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;

    spawn_ground_wave(
        ctx.commands,
        WaveKind::Musical,
        ctx.pos + Vec2::new(0.0, HEAD_HEIGHT),
        SERENADE_WAVE_RANGE,
        true,
        true,
    );
    if let Some(flash) = ctx.fb.flash.as_deref_mut() {
        flash.timer = flash.timer.max(0.25);
    }
    if let Some(shake) = ctx.fb.shake.as_deref_mut() {
        shake.add(0.35);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);

    if ctx.player.grounded {
        ctx.player.vel.y = ctx.def.jump_force;
        ctx.player.grounded = false;
        ctx.player.ducking = false;
        ctx.player.coyote = 0.0;
        ctx.player.jump_hold = ctx.def.jump_time;
        emit_sfx(&mut ctx.fb.sfx, Sfx::Jump);
    }
}

/// Per-frame Desperabro passive state update (`Desperabro.cs:126-226, 345-409, 787-835`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut serenade_expired = false;
    let mut roll_strum_sfx = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        st.ended_serenade_this_frame = false;
        st.death_band_triggered = false;
        st.roll_deflect_pos = None;

        // `Desperabro.Update`: hand reset timer (`0.2 s`).
        if st.hand_reset > 0.0 {
            st.hand_reset -= ctx.t;
            if st.hand_reset <= 0.0 {
                st.hand_reset = 0.0;
                st.hand = 1;
            }
        }
        if st.fire_delay > 0.0 {
            st.fire_delay = (st.fire_delay - ctx.t).max(0.0);
        }
        if st.dash_cooldown > 0.0 {
            st.dash_cooldown = (st.dash_cooldown - ctx.t).max(0.0);
        }
        if st.finish_serenade_cooldown > 0.0 {
            st.finish_serenade_cooldown = (st.finish_serenade_cooldown - ctx.t).max(0.0);
        }
        if st.last_attack_cooldown > 0.0 {
            st.last_attack_cooldown = (st.last_attack_cooldown - ctx.t).max(0.0);
        }

        // Gun recoil frame decay (`TestVanDammeAnim.RunGun`, `0.0334 s`).
        if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
            }
        }
        ctx.player.gun_frame = st.gun_frame;
        ctx.player.gun_counter = st.gun_counter;

        // Double-tap horizontal dash detection (`TestVanDammeAnim.CalculateMovement`).
        let cur_dir: i8 = if ctx.input.move_x > 0.0 {
            1
        } else if ctx.input.move_x < 0.0 {
            -1
        } else {
            0
        };
        st.tap_timer += ctx.t;
        if cur_dir != 0 && cur_dir != st.was_move_x {
            if cur_dir == st.last_tap_dir && st.tap_timer <= DASH_TAP_WINDOW {
                st.dashing = true;
            } else {
                st.last_tap_dir = cur_dir;
                st.tap_timer = 0.0;
            }
        }
        if cur_dir == 0 {
            st.dashing = false;
        }
        // Reversing direction cancels roll (`Desperabro.CheckInput`, `:715-720`).
        if cur_dir != 0 && (cur_dir as f32) != ctx.player.facing {
            st.rolling_frames = 0;
        }

        // Landing roll below -180 px/s (`Desperabro.Land` + `CanDoRollOnLand`, `:358-380`).
        if !st.was_grounded
            && ctx.player.grounded
            && !st.serenading
            && !st.melee_active
            && st.prev_vel_y < LAND_ROLL_MIN_VY
            && cur_dir != 0
        {
            st.rolling_frames = ROLL_FRAMES;
            st.roll_counter = 0.0;
            st.slide_extra_speed = st.prev_vel_y.abs() * LAND_ROLL_EXTRA_M;
        }

        // Dash start triggers slide roll (`Desperabro.StartDashing`, `:345-356`).
        if !st.was_dashing
            && st.dashing
            && ctx.player.grounded
            && !st.serenading
            && !st.melee_active
            && st.dash_cooldown <= 0.0
            && st.rolling_frames <= 0
        {
            st.slide_extra_speed = ctx.def.speed * 0.5;
            st.rolling_frames = ROLL_FRAMES;
            st.roll_counter = 0.0;
            st.dash_cooldown = DASH_COOLDOWN_START;
        }

        // Dash + Down triggers slide roll (`Desperabro.Update`, `:155-160`).
        if st.rolling_frames == 0
            && !st.serenading
            && !st.melee_active
            && ctx.player.grounded
            && st.dash_cooldown <= 0.0
            && st.dashing
            && ctx.input.move_y < 0.0
        {
            st.rolling_frames = ROLL_FRAMES;
            st.roll_counter = 0.0;
            st.dash_cooldown = DASH_COOLDOWN_DOWN;
        }

        st.was_dashing = st.dashing;
        st.was_move_x = cur_dir;

        // Jumping clears rolling (`Desperabro.Update`, `:221-224`, `:337`).
        if !ctx.player.grounded {
            st.rolling_frames = 0;
        }

        // Slide extra speed exponential decay (`Desperabro.Update`, `:135-143`).
        if st.slide_extra_speed > 0.0 {
            st.slide_extra_speed += (0.0 - st.slide_extra_speed) * (ctx.t * 5.0).min(1.0);
            if st.slide_extra_speed <= 0.01 || st.rolling_frames <= 0 {
                st.slide_extra_speed = 0.0;
            }
        }

        // Step rolling frames (`Desperabro.AnimateRolling`, `:391-409`).
        if st.rolling_frames > 0 {
            let rate = if (3..=11).contains(&st.rolling_frames) {
                ROLL_RATE_MID
            } else {
                ROLL_RATE_FAST
            };
            st.roll_counter += ctx.t;
            while st.roll_counter >= rate && st.rolling_frames > 0 {
                st.roll_counter -= rate;
                st.rolling_frames -= 1;
                if st.rolling_frames == 10 {
                    roll_strum_sfx = true;
                }
            }
        }

        // Slide-roll projectile deflection window (`Desperabro.Update`, `:145-154`).
        let pre_land_roll =
            !st.serenading && !ctx.player.grounded && ctx.player.vel.y < -350.0 && cur_dir != 0;
        if st.rolling_frames > 0 || pre_land_roll {
            st.roll_deflect_pos = Some((
                ctx.pos + Vec2::new(ctx.player.facing * 6.0, 6.0),
                ctx.player.facing,
            ));
        }

        // Fire cancels active melee immediately (`TestVanDammeAnim.UseFire`).
        if st.melee_active
            && ctx.input.fire_held
            && !ctx.player.on_ladder
            && ctx.player.wall_dir == 0
        {
            st.melee_active = false;
            st.melee_frame = 0;
            st.melee_counter = 0.0;
        }

        // Active serenade ticking (`Desperabro.Update`, `:161-176`).
        if st.serenading {
            st.dance_tick += ctx.t;
            if st.dance_tick >= SERENADE_STEP {
                st.dance_tick -= SERENADE_STEP;
                st.pending_dance_pulse = Some((ctx.pos, SERENADE_DANCE_HALF, SERENADE_DANCE_TIME));
            }
            st.guitar_counter += ctx.t;
            while st.guitar_counter > SERENADE_STEP {
                st.guitar_counter -= SERENADE_STEP;
                advance_guitar_frame(&mut st.guitar_frame);
            }
            st.serenade_time += ctx.t;
            if st.serenade_time >= SERENADE_DURATION {
                serenade_expired = true;
            }
            ctx.player.ducking = false;
            ctx.player.wall_dir = 0;
        } else {
            // Idle guitar strumming (`Desperabro.AnimateActualIdleFrames`, `:787-835`).
            let active_input = ctx.input.move_x != 0.0
                || ctx.input.move_y != 0.0
                || ctx.input.jump_held
                || ctx.input.jump_just_pressed
                || ctx.input.fire_held
                || ctx.input.special_held
                || ctx.input.melee_held;
            if active_input
                || !ctx.player.grounded
                || ctx.player.vel.x.abs() > 5.0
                || ctx.player.ducking
                || st.melee_active
                || st.rolling_frames > 0
            {
                st.idle_frames = 0;
                st.idle_time = 0.0;
                st.idle_frame_accum = 0.0;
                st.idle_guitar_playing = false;
                st.idle_guitar_elapsed = 0.0;
            } else {
                st.idle_time += ctx.t;
                st.idle_frame_accum += ctx.t;
                while st.idle_frame_accum >= IDLE_FRAME_RATE {
                    st.idle_frame_accum -= IDLE_FRAME_RATE;
                    st.idle_frames += 1;
                    if st.idle_frames > 5
                        && st.finish_serenade_cooldown <= 0.0
                        && st.last_attack_cooldown <= 0.0
                    {
                        if !st.idle_guitar_playing {
                            st.idle_guitar_playing = true;
                            st.guitar_frame = GUITAR_MAX_FRAME;
                        }
                        advance_guitar_frame(&mut st.guitar_frame);
                    }
                }
                if st.idle_guitar_playing {
                    st.idle_guitar_elapsed += ctx.t;
                    if st.idle_guitar_elapsed > 1.0 {
                        st.pending_dance_pulse = Some((ctx.pos, IDLE_DANCE_HALF, IDLE_DANCE_TIME));
                    }
                }
            }
        }
    }

    if roll_strum_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::GuitarMelee);
    }
    if serenade_expired {
        finish_serenading_and_unleash_hell(ctx);
    }
}

/// Applies Desperabro melee movement and records pre-landing velocity for roll-on-land.
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        if st.serenading {
            ctx.player.ducking = false;
            ctx.player.wall_dir = 0;
        }
        if st.melee_active {
            match st.melee_stance {
                MeleeStance::Standing => {
                    ctx.player.vel.x = 0.0;
                }
                MeleeStance::Dashing => {
                    let dir = ctx.player.facing;
                    ctx.player.vel.x = match st.melee_frame {
                        0 | 1 => 0.0,
                        2 | 3 => dir * run_speed,
                        4 | 5 => dir * run_speed * 0.3,
                        _ => 0.0,
                    };
                }
                MeleeStance::Jumping => {}
            }
        }
        st.was_grounded = ctx.player.grounded;
        st.prev_vel_y = ctx.player.vel.y;
    }
    Motion::default()
}

/// Runs Desperabro's alternating dual sawed-off shotguns (`Desperabro.cs:246-285`)
/// and handles Fire-to-end-serenade early cancellation.
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let (serenading, ended_now, melee_active, delay) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            let s = &b.desperabro;
            (
                s.serenading,
                s.ended_serenade_this_frame,
                s.melee_active,
                s.fire_delay,
            )
        })
        .unwrap_or((false, false, false, 0.0));

    // Fire during serenade ends it early without firing pellets (`Desperabro.cs:248-252`).
    if serenading {
        if ctx.input.fire_just_pressed || (ctx.input.fire_held && !ctx.player.was_fire) {
            finish_serenading_and_unleash_hell(ctx);
        }
        return true;
    }
    if ended_now {
        return true;
    }

    let can_fire = !ctx.player.on_ladder
        && ctx.player.wall_dir == 0
        && !ctx.player.using_special
        && !melee_active;
    let fire = can_fire && ctx.input.fire_held;
    if fire && let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.desperabro.rolling_frames = 0;
    }
    let fire_rate = if ctx.def.fire_rate > 0.0 {
        ctx.def.fire_rate
    } else {
        0.1
    };

    if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) && delay <= 0.0 {
        ctx.player.fire_counter = fire_rate;
    }
    if !fire || delay > 0.0 {
        return true;
    }

    ctx.player.fire_counter += ctx.t;
    if ctx.player.fire_counter >= fire_rate {
        ctx.player.fire_counter -= fire_rate;
        fire_desperabro_shotgun(ctx);
    }
    true
}

/// Fires 4 `BulletDesperabro` pellets from the alternating hand muzzle
/// (`Desperabro.cs:246-285`).
fn fire_desperabro_shotgun(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let hand = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            if b.desperabro.hand == 0 {
                1
            } else {
                b.desperabro.hand
            }
        })
        .unwrap_or(1);

    let muzzle = Vec2::new(
        ctx.pos.x + (MUZZLE_OFFSET_X + HAND_MUZZLE_STEP * hand as f32) * dir,
        ctx.pos.y + MUZZLE_OFFSET_Y,
    );

    let mut pdef = ctx.def.projectile;
    pdef.damage = PELLET_DAMAGE;
    pdef.life = PELLET_LIFE;
    let image = ctx.sprites.projectile.clone();
    let facing_left = dir < 0.0;

    for (vx_mult, vy) in [(1.0_f32, 75.0_f32), (1.1, 25.0), (1.1, -25.0), (1.0, -75.0)] {
        spawn_primary_shot(
            ctx.commands,
            muzzle,
            Vec2::new(dir * BULLET_SPEED * vx_mult, vy),
            pdef,
            1,
            image.clone(),
            Color::WHITE,
            facing_left,
        );
    }

    ctx.player.gun_frame = 3;
    ctx.player.gun_counter = 0.0;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        st.gun_frame = 3;
        st.gun_counter = 0.0;
        st.hand = -hand;
        st.hand_reset = HAND_RESET_TIME;
        // `Desperabro.UseFire` checks `firingHand` AFTER `FireWeapon` flipped it:
        // hand +1 flips to -1 -> `0.05 s`; hand -1 flips to +1 -> `0.4 s`.
        st.fire_delay = if st.hand == 1 {
            DELAY_AFTER_HAND_NEG
        } else {
            DELAY_AFTER_HAND_POS
        };
        st.last_attack_cooldown = 1.6;
        st.idle_frames = 0;
        st.idle_guitar_playing = false;
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::Shotgun);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ShellCasing {
            pos: muzzle,
            facing: dir,
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing: dir,
        },
    );
    for i in 0..2 {
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::RocketSmoke {
                pos: muzzle + Vec2::new(i as f32 * 2.0 * dir, (i as f32 - 0.5) * 2.0),
            },
        );
    }
}

/// Starts or ends Desperabro's Mariachi Serenade (`Desperabro.cs:304-322`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let (serenading, ended_now, melee_active) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.desperabro.serenading,
                b.desperabro.ended_serenade_this_frame,
                b.desperabro.melee_active,
            )
        })
        .unwrap_or((false, false, false));

    if ended_now {
        ctx.player.using_special = false;
        return true;
    }

    if serenading {
        if ctx.input.special_just_pressed {
            finish_serenading_and_unleash_hell(ctx);
        }
        return true;
    }

    if ctx.player.using_special {
        if !melee_active && ctx.player.special_ammo > 0 {
            ctx.player.special_ammo -= 1;
            start_serenading(ctx);
        } else {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
        }
    }
    true
}

/// Starts Desperabro's custom knife melee or ends serenade early (`Desperabro.cs:466-477`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.desperabro.serenading)
    {
        finish_serenading_and_unleash_hell(ctx);
        return true;
    }
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return false;
    };
    let st = &mut b.desperabro;
    if st.melee_active {
        if st.melee_frame <= 3 {
            st.melee_followup = true;
        }
        return true;
    }
    st.melee_active = true;
    st.melee_frame = 0;
    st.melee_counter = 0.0;
    st.melee_hit = false;
    st.melee_followup = false;
    st.rolling_frames = 0;
    st.last_attack_cooldown = 1.6;
    st.idle_frames = 0;
    st.idle_guitar_playing = false;
    st.melee_stance = if !ctx.player.grounded {
        MeleeStance::Jumping
    } else if ctx.player.vel.x.abs() > 5.0 || ctx.input.move_x.abs() > 0.0 {
        MeleeStance::Dashing
    } else {
        MeleeStance::Standing
    };
    emit_sfx(&mut ctx.fb.sfx, Sfx::GuitarMelee);
    true
}

/// Steps Desperabro's custom knife melee (`Desperabro.cs:428-489`):
/// FL2/FL3 at `0.0125 s`, FL3 hold `0.066 s`, damage 4 half `(14, 24)` at
/// `(X + 8*dir, Y + 8)` force `(200*dir, 500)`, ends FL7.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    let mut hit_from_strike = false;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        let before = sh.hits.len();
        sh.hits.retain(|h| h.tag != "desperabro_knife");
        hit_from_strike = sh.hits.len() < before;
    }
    if hit_from_strike
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && !b.desperabro.melee_hit
    {
        b.desperabro.melee_hit = true;
        emit_sfx(&mut ctx.fb.sfx, Sfx::GuitarMelee);
    }

    let active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.desperabro.melee_active);
    if !active {
        return;
    }

    let dir = ctx.player.facing;
    let mut strike_unit = false;
    let mut strike_terrain = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        let rate = if st.melee_frame == 2 || st.melee_frame == 3 {
            MELEE_FAST_RATE
        } else {
            MELEE_BASE_RATE
        };
        st.melee_counter += ctx.t;
        while st.melee_counter >= rate {
            st.melee_counter -= rate;
            st.melee_frame += 1;
            if st.melee_stance == MeleeStance::Dashing
                && (st.melee_frame == 4 || st.melee_frame == 5)
            {
                st.melee_counter -= MELEE_DASH_HOLD;
            }
            if st.melee_frame == 3 {
                st.melee_counter -= MELEE_FL3_HOLD;
                strike_unit = true;
                strike_terrain = true;
            } else if st.melee_frame > 3 && st.melee_frame < 7 && !st.melee_hit {
                strike_unit = true;
            }
            if st.melee_frame == 6 && st.melee_followup {
                st.melee_frame = 1;
                st.melee_counter -= 0.08;
                st.melee_followup = false;
                st.melee_hit = false;
                break;
            }
            if st.melee_frame >= 7 {
                st.melee_active = false;
                st.melee_frame = 0;
                st.melee_counter = 0.0;
                st.melee_followup = false;
                break;
            }
        }
    }

    if strike_unit {
        spawn_strike(
            ctx.commands,
            "desperabro_knife",
            ctx.pos + Vec2::new(MELEE_OFFSET.x * dir, MELEE_OFFSET.y),
            MELEE_HALF,
            MELEE_DAMAGE,
            1,
            Vec2::new(MELEE_FORCE.x * dir, MELEE_FORCE.y),
        );
    }
    if strike_terrain {
        let wall_hit = strike_wall(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(0.0, 8.0),
            ctx.pos + Vec2::new(14.0 * dir, 8.0),
            2,
        );
        if wall_hit && let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.desperabro.melee_hit = true;
        }
    }
}

/// Body sprite override for Desperabro melee (`Desperabro.cs:436-455`) and
/// slide roll (`Desperabro.cs:402`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    let st = &b.desperabro;
    if st.melee_active {
        let fl = st.melee_frame.clamp(0, 6) as usize;
        let cell = match st.melee_stance {
            MeleeStance::Standing => (25 + fl, 0),
            MeleeStance::Dashing | MeleeStance::Jumping => (17 + fl, 5),
        };
        return Some(BodyLook { sheet: None, cell });
    }
    if st.rolling_frames > 0 {
        let col = (ROLL_FRAMES - st.rolling_frames).clamp(0, 12) as usize;
        return Some(BodyLook {
            sheet: None,
            cell: (col, 10),
        });
    }
    None
}

/// Gun / guitar sprite override for Desperabro (`Desperabro.cs:236-244, 403, 520-521, 804-806`).
/// Hides gun during melee, rolling, ladder climb, and wall clinging; swaps to
/// `EXTRA_GUITAR` while serenading or playing idle guitar.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.desperabro;
    let hidden = st.melee_active
        || st.rolling_frames > 0
        || player.on_ladder
        || player.wall_dir != 0
        || player.using_special;
    if hidden {
        return GunLook {
            sheet: None,
            cell: (0, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: Vec2::ZERO,
            hidden: true,
        };
    }
    if st.serenading || st.idle_guitar_playing {
        let col = st.guitar_frame.clamp(0, GUITAR_MAX_FRAME) as usize;
        return GunLook {
            sheet: Some(EXTRA_GUITAR),
            cell: (col, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: Vec2::ZERO,
            hidden: false,
        };
    }
    let cell = if st.gun_frame > 0 {
        (st.gun_frame.clamp(0, 3) as usize, 0)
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
        hidden: false,
    }
}

/// Cleans up Desperabro state on death and signals Campa & Quino to fight for
/// 5 more seconds (`Desperabro.cs:175-180, 734-755`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        if !st.death_band_triggered {
            st.death_band_triggered = true;
            st.pending_death_band_fight = true;
        }
        st.serenading = false;
        st.serenade_time = 0.0;
        st.dance_tick = 0.0;
        st.slide_extra_speed = 0.0;
        st.rolling_frames = 0;
        st.melee_active = false;
        st.idle_guitar_playing = false;
        st.pending_dance_pulse = None;
    }
}

fn spawn_band_member(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    kind: BandKind,
    pos: Vec2,
    vx: f32,
    facing: f32,
) -> Entity {
    let (body_idx, guitar_idx, start_frame, fire_delay, z_bias, seed) = match kind {
        BandKind::Campa => (
            EXTRA_CAMPA,
            EXTRA_CAMPA_GUITAR,
            CAMPA_START_FRAME,
            CAMPA_FIRE_RATE,
            -0.18,
            0xCA17_9A01,
        ),
        BandKind::Quino => (
            EXTRA_QUINO,
            EXTRA_QUINO_GUITAR,
            QUINO_START_FRAME,
            QUINO_FIRE_RATE,
            -0.34,
            0x9014_0002,
        ),
    };
    let body_img = sprites
        .extra
        .get(body_idx)
        .cloned()
        .unwrap_or_else(|| sprites.body.clone());
    let guitar_img = sprites
        .extra
        .get(guitar_idx)
        .cloned()
        .unwrap_or_else(|| sprites.gun.clone());

    let gun = commands
        .spawn((
            Sprite {
                image: guitar_img,
                rect: Some(frame_rect(start_frame as usize, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                flip_x: facing < 0.0,
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.05),
            BandMemberGun,
        ))
        .id();

    let parent = commands
        .spawn((
            Sprite {
                image: body_img,
                rect: Some(frame_rect(0, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                flip_x: facing < 0.0,
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y + SPRITE_OFFSET_Y, Z_PLAYER + z_bias),
            BandMember {
                kind,
                vel: Vec2::new(vx, 0.0),
                facing,
                guitar_frame: start_frame,
                fire_delay,
                scan_delay: 0.0,
                fight_time: 0.0,
                grounded: false,
                life: 1,
                default_facing: facing,
                serenading: true,
                guitar_counter: 0.0,
                dance_tick: 0.0,
                gun_frame: 0,
                gun_counter: 0.0,
                gun_entity: Some(gun),
                run_time: 0.0,
                rng: seed,
            },
        ))
        .id();
    commands.entity(parent).add_child(gun);
    parent
}

fn spawn_band_shot(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    band: &mut BandMember,
    pos: Vec2,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    let dir = band.facing;
    let muzzle = Vec2::new(pos.x + dir * MUZZLE_OFFSET_X, pos.y + MUZZLE_OFFSET_Y);
    band.gun_frame = 3;
    band.gun_counter = 0.0;

    match band.kind {
        BandKind::Campa => {
            band.fire_delay = CAMPA_FIRE_RATE;
            let mut rdef = bro_defs::BROS[40].projectile;
            rdef.class = "Rocket";
            rdef.draw_w = 12.0;
            rdef.draw_h = 8.0;
            rdef.damage = CAMPA_ROCKET_DAMAGE;
            rdef.life = CAMPA_ROCKET_LIFE;
            rdef.explode_range = CAMPA_ROCKET_RANGE;
            rdef.size = 8.0;
            rdef.affect_scenery = true;
            let image = sprites.projectile.clone();
            spawn_primary_shot(
                commands,
                muzzle,
                Vec2::new(dir * CAMPA_ROCKET_SPEED, 0.0),
                rdef,
                1,
                image,
                Color::WHITE,
                dir < 0.0,
            );
            emit_sfx(sfx, Sfx::Rocket);
            emit_vfx(
                vfx,
                VfxEvent::MuzzleFlash {
                    pos: muzzle,
                    facing: dir,
                },
            );
        }
        BandKind::Quino => {
            band.fire_delay = QUINO_FIRE_RATE;
            let mut bdef = bro_defs::BROS[40].projectile;
            bdef.class = "BulletRambro";
            bdef.damage = QUINO_BULLET_DAMAGE;
            bdef.life = QUINO_BULLET_LIFE;
            bdef.explode_range = 0.0;
            bdef.size = 8.0;
            bdef.affect_scenery = true;
            let vy = (next_unit(&mut band.rng) * 2.0 - 1.0) * QUINO_BULLET_SPREAD_Y;
            let image = sprites.projectile.clone();
            spawn_primary_shot(
                commands,
                muzzle,
                Vec2::new(dir * QUINO_BULLET_SPEED, vy),
                bdef,
                1,
                image,
                Color::WHITE,
                dir < 0.0,
            );
            emit_sfx(sfx, Sfx::Rifle);
            emit_vfx(
                vfx,
                VfxEvent::MuzzleFlash {
                    pos: muzzle,
                    facing: dir,
                },
            );
            emit_vfx(
                vfx,
                VfxEvent::ShellCasing {
                    pos: Vec2::new(muzzle.x - dir * 2.0, muzzle.y + 6.0),
                    facing: dir,
                },
            );
        }
    }
}

fn enemy_in_band_scan(grid: &TerrainGrid, origin: Vec2, side: f32, enemies: &[Vec2]) -> bool {
    let eye = origin + Vec2::new(0.0, 6.0);
    enemies.iter().any(|&ep| {
        let dx = ep.x - eye.x;
        let dy = (ep.y + 8.0) - eye.y;
        let on_side = if side >= 0.0 { dx >= 0.0 } else { dx <= 0.0 };
        on_side
            && dx.abs() <= BAND_SCAN_HALF.x
            && dy.abs() <= BAND_SCAN_HALF.y
            && !sweep_solid_centered(grid, eye, ep + Vec2::new(0.0, 6.0), Vec2::splat(2.0))
    })
}

/// Steps Desperabro's Mariachi band (**Campa** & **Quino**), Mook dancing/blinding
/// pulses, and slide-roll projectile deflection (`Desperabro.cs:145-220, 535-657`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_desperabro_band(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut env: BroEntityEnv,
    player_q: Query<
        Option<&PlayerLife>,
        (
            With<Player>,
            Without<BandMember>,
            Without<BandMemberGun>,
            Without<Mook>,
            Without<PureEvil>,
            Without<EnemyBullet>,
        ),
    >,
    mut band_q: Query<
        (Entity, &mut BandMember, &mut Transform, &mut Sprite),
        (
            Without<Player>,
            Without<BandMemberGun>,
            Without<Mook>,
            Without<PureEvil>,
            Without<EnemyBullet>,
        ),
    >,
    mut band_guns: Query<
        (&mut Sprite, &mut Transform),
        (
            With<BandMemberGun>,
            Without<BandMember>,
            Without<Player>,
            Without<Mook>,
            Without<PureEvil>,
            Without<EnemyBullet>,
        ),
    >,
    mut mooks: Query<
        (&mut Mook, Option<&mut MookExtra>, &Transform),
        (
            Without<Player>,
            Without<BandMember>,
            Without<BandMemberGun>,
            Without<PureEvil>,
            Without<EnemyBullet>,
        ),
    >,
    evils: Query<
        (&PureEvil, &Transform),
        (
            Without<Player>,
            Without<BandMember>,
            Without<BandMemberGun>,
            Without<Mook>,
            Without<EnemyBullet>,
        ),
    >,
    enemy_bullets: Query<
        (Entity, &Transform),
        (
            With<EnemyBullet>,
            Without<Player>,
            Without<BandMember>,
            Without<BandMemberGun>,
            Without<Mook>,
            Without<PureEvil>,
        ),
    >,
) {
    if !env.owner_is(40) {
        for (entity, _, _, _) in &band_q {
            commands.entity(entity).try_despawn();
        }
        return;
    }
    if env.paused() {
        return;
    }
    let Some(sprites) = env.sprites.as_deref() else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world_w = grid.world_size().x;
    let hero_dead = player_q.single().ok().flatten().is_some_and(|l| l.dead);

    let (spawn_req, serenade_end_pos, death_fight, hero_dance_pulse, roll_deflect) =
        if let Some(b) = env.fb.buffs.as_deref_mut() {
            let st = &mut b.desperabro;
            (
                st.pending_band_spawn.take(),
                st.pending_serenade_end.take(),
                std::mem::take(&mut st.pending_death_band_fight),
                st.pending_dance_pulse.take(),
                st.roll_deflect_pos.take(),
            )
        } else {
            (None, None, false, None, None)
        };

    // --- Slide-roll 8 px projectile deflection (`Desperabro.cs:145-154`) ---
    let mut consumed_bullets: Vec<Entity> = Vec::new();
    if let Some((center, dir)) = roll_deflect {
        let rdef = bro_defs::ProjectileDef {
            class: "BulletRambro",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 16.0,
            draw_h: 16.0,
            damage: 8,
            life: 0.8,
            size: 8.0,
            affect_scenery: true,
            wide: false,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 1,
        };
        for (be, btf) in &enemy_bullets {
            let bp = btf.translation.truncate();
            if bp.distance(center) <= ROLL_DEFLECT_RADIUS {
                consumed_bullets.push(be);
                commands.entity(be).try_despawn();
                commands.spawn((
                    Bullet {
                        vel: Vec2::new(dir * 200.0, 0.0),
                        life: rdef.life,
                        anim_time: 0.0,
                        def: rdef,
                        pierce_left: 1,
                        hit_cooldown: 0.0,
                    },
                    Sprite {
                        color: Color::srgb(1.0, 0.95, 0.65),
                        custom_size: Some(Vec2::new(10.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(bp.x, bp.y, Z_BULLET),
                ));
                emit_sfx(&mut env.fb.sfx, Sfx::SwordSlash);
                emit_vfx(&mut env.fb.vfx, VfxEvent::WhitePop { pos: center });
            }
        }
    }

    // --- Spawn new Mariachi band, replacing any old one (`Desperabro.cs:590-625`) ---
    let mut replaced_band = false;
    if let Some((spawn_pos, on_ground)) = spawn_req {
        replaced_band = true;
        for (entity, _, _, _) in &band_q {
            commands.entity(entity).try_despawn();
        }
        let vx = if on_ground {
            BAND_GROUND_VX
        } else {
            BAND_AIR_VX
        };
        spawn_band_member(
            &mut commands,
            sprites,
            BandKind::Campa,
            spawn_pos,
            -vx,
            -1.0,
        );
        spawn_band_member(&mut commands, sprites, BandKind::Quino, spawn_pos, vx, 1.0);
    }

    // --- End serenade: stop band serenade & blind Mooks within 200 px (`Desperabro.cs:541-551`) ---
    if let Some(end_pos) = serenade_end_pos {
        for (_, mut band, _, _) in &mut band_q {
            band.serenading = false;
            band.scan_delay = 0.0;
        }
        for (mut mook, _, mtf) in &mut mooks {
            if !mook.alive {
                continue;
            }
            let mfeet = mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if (mfeet.x - end_pos.x).abs() <= SERENADE_BLIND_RANGE
                && (mfeet.y - end_pos.y).abs() <= SERENADE_BLIND_RANGE
            {
                mook.stun = mook.stun.max(SERENADE_BLIND_TIME);
                emit_vfx(
                    &mut env.fb.vfx,
                    VfxEvent::AlertBubble {
                        pos: mfeet + Vec2::new(0.0, 28.0),
                    },
                );
            }
        }
    }

    // --- Hero dance pulse (serenade or idle guitar) ---
    let mut dance_pulses: Vec<(Vec2, Vec2, f32)> = Vec::new();
    if let Some(p) = hero_dance_pulse {
        dance_pulses.push(p);
    }

    // Collect live enemy positions for band post-serenade scanning.
    let mut live_enemies: Vec<Vec2> = Vec::new();
    for (mook, _, mtf) in &mooks {
        if mook.alive {
            live_enemies.push(mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y));
        }
    }
    for (evil, etf) in &evils {
        if evil.alive {
            live_enemies.push(etf.translation.truncate() - Vec2::new(0.0, 12.0));
        }
    }

    // --- Step Campa & Quino (`Desperabro.cs:161-215`) ---
    if !replaced_band {
        for (entity, mut band, mut tf, mut sprite) in &mut band_q {
            let mut pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);

            // Desperabro death: band stops serenading and fights for 5 more seconds.
            if death_fight || (hero_dead && band.serenading) {
                band.serenading = false;
                band.fight_time = band.fight_time.max(BAND_DEATH_FIGHT_DURATION);
            }

            // Enemy bullet hits on band member (they can die).
            let hit_center = pos + Vec2::new(0.0, 10.0);
            for (be, btf) in &enemy_bullets {
                if consumed_bullets.contains(&be) {
                    continue;
                }
                if btf.translation.truncate().distance(hit_center) <= 10.0 {
                    consumed_bullets.push(be);
                    commands.entity(be).try_despawn();
                    band.life -= 1;
                    break;
                }
            }
            if band.life <= 0 || pos.y < -64.0 {
                emit_sfx(&mut env.fb.sfx, Sfx::Hurt);
                emit_vfx(
                    &mut env.fb.vfx,
                    VfxEvent::BloodBurst {
                        pos: hit_center,
                        count: 10,
                        big: true,
                    },
                );
                commands.entity(entity).try_despawn();
                continue;
            }

            // Horizontal friction & gravity.
            if band.grounded {
                band.vel.x = apply_ground_friction(band.vel.x, dt);
            } else {
                band.vel.x *= (1.0 - 2.0 * dt).max(0.0);
            }
            band.vel.y = (band.vel.y - GRAVITY * dt).max(-400.0);
            let (moved, hit_x, hit_y) = move_and_collide(&grid, pos, TERRAIN_HALF, band.vel * dt);
            pos = moved;
            if hit_x {
                band.vel.x = 0.0;
            }
            if hit_y {
                band.vel.y = 0.0;
            }
            pos.x = pos.x.clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);
            band.grounded = standing_on_solid(&grid, pos, TERRAIN_HALF.x);

            if band.serenading {
                band.guitar_counter += dt;
                while band.guitar_counter > SERENADE_STEP {
                    band.guitar_counter -= SERENADE_STEP;
                    advance_guitar_frame(&mut band.guitar_frame);
                }
                band.dance_tick += dt;
                if band.dance_tick >= SERENADE_STEP {
                    band.dance_tick -= SERENADE_STEP;
                    dance_pulses.push((pos, SERENADE_DANCE_HALF, SERENADE_DANCE_TIME));
                }
            } else {
                // Scan every 0.5 s within half (160, 16) on both sides (`Desperabro.cs:190-213`).
                band.scan_delay -= dt;
                if band.scan_delay <= 0.0 {
                    band.scan_delay = BAND_SCAN_INTERVAL;
                    let def_side = band.default_facing;
                    if enemy_in_band_scan(&grid, pos, def_side, &live_enemies) {
                        band.facing = def_side;
                        band.fight_time = BAND_FIGHT_DURATION;
                    } else if enemy_in_band_scan(&grid, pos, -def_side, &live_enemies) {
                        band.facing = -def_side;
                        band.fight_time = BAND_FIGHT_DURATION;
                    } else {
                        band.facing = def_side;
                    }
                }

                // Gun recoil decay (`TestVanDammeAnim.RunGun`).
                if band.gun_frame > 0 {
                    band.gun_counter += dt;
                    while band.gun_counter > GUN_ANIM_STEP && band.gun_frame > 0 {
                        band.gun_counter -= GUN_ANIM_STEP;
                        band.gun_frame -= 1;
                    }
                }

                // Fire while gunfight timer is active (`Desperabro.cs:214, 718-719`).
                if band.fight_time > 0.0 {
                    band.fight_time = (band.fight_time - dt).max(0.0);
                    band.fire_delay -= dt;
                    if band.fire_delay <= 0.0 {
                        spawn_band_shot(
                            &mut commands,
                            sprites,
                            &mut band,
                            pos,
                            &mut env.fb.sfx,
                            &mut env.fb.vfx,
                        );
                    }
                }
            }

            // Body & child gun/guitar visuals.
            tf.translation.x = pos.x;
            tf.translation.y = pos.y + SPRITE_OFFSET_Y;
            sprite.flip_x = band.facing < 0.0;
            let (body_col, body_row) = if !band.grounded {
                (if band.vel.y >= 0.0 { 1 } else { 5 }, 2)
            } else if band.vel.x.abs() > 5.0 {
                band.run_time += dt;
                (((band.run_time / 0.025) as usize) % 8, 1)
            } else {
                (0, 0)
            };
            sprite.rect = Some(frame_rect(body_col, body_row));

            if let Some(gun_e) = band.gun_entity
                && let Ok((mut gsp, mut gtf)) = band_guns.get_mut(gun_e)
            {
                gsp.flip_x = band.facing < 0.0;
                gtf.translation.x = 0.0;
                gtf.translation.y = 0.0;
                if band.serenading {
                    let col = band.guitar_frame.clamp(0, GUITAR_MAX_FRAME) as usize;
                    gsp.rect = Some(frame_rect(col, 0));
                } else {
                    // `Desperabro.SetGunSprite` (`Desperabro.cs:780`): band gun uses row 1.
                    let col = band.gun_frame.clamp(0, 3) as usize;
                    gsp.rect = Some(frame_rect(col, 1));
                }
            }
        }
    }

    // --- Apply queued Mook dance pulses (`Map.MakeMooksDance`) ---
    if !dance_pulses.is_empty() {
        for (mook, extra, mtf) in &mut mooks {
            if !mook.alive {
                continue;
            }
            let Some(mut ex) = extra else {
                continue;
            };
            let mfeet = mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            for &(origin, half, dur) in &dance_pulses {
                if (mfeet.x - origin.x).abs() <= half.x && (mfeet.y - origin.y).abs() <= half.y {
                    ex.dance = ex.dance.max(dur);
                }
            }
        }
    }
}
