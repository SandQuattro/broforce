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

mod band;
mod combat;
mod frame;

pub use band::update_desperabro_band;
pub(crate) use combat::{run_primary, run_special, start_melee, tick_melee};
pub(crate) use frame::{run_frame, run_movement};

use bevy::prelude::*;

use crate::player::bros::{BodyLook, BroCtx, GunLook};
use crate::player::{Action, ActiveSpecialBuffs, BODY_SIZE, Player};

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
    pub was_dashing: bool,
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
