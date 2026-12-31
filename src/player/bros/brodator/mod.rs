//! **Brodator (`id = 26`, `Predabro.cs` + `PredabroSpear.cs` +
//! `BulletPredabroShoulderCannon.cs` + `PredabroTarget.cs` + `PredabroSymbol.cs`)**
//! — exact 1-to-1 parity module.
//!
//! Extracted from `Predabro.cs:137-719`, `PredabroSpear.cs:1-204`,
//! `BulletPredabroShoulderCannon.cs:1-125`, `PredabroTarget.cs:1-96`,
//! `PredabroSymbol.cs:1-29`, and serialized `Predabro.prefab` /
//! `PredabroSpear` / `chargedSpearProectilePrefab` / `shoulderCannonBullet`:
//! - **Primary (Charged Spear — `Predabro.RunFiring` / `FireWeapon`, `:137-196`):**
//!   - Hold Fire to draw spear (gun cell `(11, 0)` from `SetLowerLeftPixel(352, 32)`).
//!   - Release throws from `(X + 14*dir, Y + 11)` (`Y + 8` ducking), sets
//!     `fireDelay = 0.4 s`, throw pose `throwSpearDelay = 0.066 s`, body pose
//!     `(22, 4)`.
//!   - Below `0.5 s` (`fullyChargedDuration = 0.5`): `400 px/s`, `damage = 5`,
//!     `life = 0.3 s`, `maxPenetrations = 1`, `groundLayersCrushLeft = 1`.
//!   - From `0.5 s`: `664 px/s` (`400 * 1.66`), `damage = 13`, `life = 0.3 s`,
//!     `maxPenetrations = 4`, `groundLayersCrushLeft = 2`.
//!   - `PredabroSpear.Bounce` / `Stick` / `HitUnits` (`PredabroSpear.cs:21-168`):
//!     crushes terrain in radius `16 px` (`life += 0.05 s`) while `crush_left > 0`,
//!     then sticks `5 px` deep into walls and heavy units (`MookKind::BigGuy`),
//!     and gains `+0.15 s` life on normal unit hits.
//! - **Special (Stealth Cloak + Radar Search Ring + Shoulder Cannon —
//!   `Predabro.TurnOnStealthMode` / `StopUsingSpecialRPC` /
//!   `RunShoulderCannonAutoTarget` / `GetClosesetInSightUnitAndRemoveOutOfSightUnits`,
//!   `:198-588`):**
//!   - Spends 1 special ammo, enables `4.0 s` stealth (`stealthModeDuration = 4.0`),
//!     triggers `Map.ForgetPlayer`, swaps body to `EXTRA_GLITCH` (`bros/26_glitch.rgba`)
//!     with 8-level grey glitch stepping every `0.025 s` (`glitchFrameRate = 0.025`).
//!   - Radar pulse grows at `pulse_timer += 0.9 * dt`, radius `250 * min(pulse_timer, 1)`,
//!     rendering `EXTRA_RING` (`bros/26_ring.rgba`), `EXTRA_CANNON` (`bros/26_cannon.rgba`),
//!     and rotating `EXTRA_TARGET` reticles (`bros/26_target.rgba`).
//!   - Targets living enemies and enemy projectiles inside the pulse, on screen,
//!     in front of Brodator (unless wall-climbing/dragging), with clear line of sight
//!     (radius `3 px`) to `feet + (0, 10)`. Each target is fired at once.
//!   - Lock-on grows `6/s`, fires `BulletPredabroShoulderCannon` (`700 px/s`,
//!     `damage = 10`, `life = 1.0 s`, shake `0.15`) at `1.0`, cooldown `0.5 s`.
//!   - Ends at `pulse_timer > 3.3` or `pulse_timer > 1.3` with no active target;
//!     if no target was ever acquired, refunds `+1` special ammo (`:239-241`).
//! - **Self-Destruct (`Predabro.RunSelfDestructTimer` / `SelfDestructRPC` /
//!   `IsAlive`, `:590-693`):**
//!   - `intercept_death` keeps the round running (`notConsideredDead`) while
//!     `beeps <= 5` and `!self_destructed`.
//!   - First beep at `1.0 s`, each interval `0.2 s` shorter, floor `0.3 s`.
//!     Each beep attracts Mooks within `(200, 100)`, emits red warning pulse +
//!     floating `PredabroSymbol` (`EXTRA_SYMBOLS`), and counts down HUD ammo.
//!   - Pressing Fire after `beeps > 1`, or reaching beep 7, detonates: ground
//!     damage `25` radius `100`, unit strike `(150, 133)` damage `25` force
//!     `(100, 400)`, plus `Explosion { radius: 100, damage: 25 }`.
//! - **Melee (`meleeType = 0`):** standard `BroBase` combat knife (`uses_knife`).

mod combat;
mod spear;
mod targeting;

pub(crate) use combat::{
    body_look, gun_look, intercept_death, run_dead, run_frame, run_primary, run_special,
    stealth_glitch_color,
};
pub(crate) use spear::{SpearEnv, step_spear};
pub use targeting::update_brodator_targeting;

use bevy::prelude::*;

/// Indices into `PlayerSprites.extra` matching `EXTRA_SHEETS[26]` and `extra_sheets(26)`.
pub const EXTRA_CANNON: usize = 0;
pub const EXTRA_RING: usize = 1;
pub const EXTRA_GLITCH: usize = 2;
pub const EXTRA_TARGET: usize = 3;
pub const EXTRA_SYMBOLS: usize = 4;

// --- Primary: Charged Spear (`Predabro.cs:137-196`, `PredabroSpear.cs:1-204`) ---
pub const SPEAR_CHARGE_THRESHOLD: f32 = 0.5;
pub const SPEAR_SPEED: f32 = 400.0;
pub const SPEAR_CHARGED_MULT: f32 = 1.66;
pub const SPEAR_CHARGED_SPEED: f32 = SPEAR_SPEED * SPEAR_CHARGED_MULT; // 664.0
pub const SPEAR_DAMAGE: i32 = 5;
pub const SPEAR_CHARGED_DAMAGE: i32 = 13;
pub const SPEAR_PENETRATIONS: i32 = 1;
pub const SPEAR_CHARGED_PENETRATIONS: i32 = 4;
pub const SPEAR_CRUSH: u8 = 1;
pub const SPEAR_CHARGED_CRUSH: u8 = 2;
pub const SPEAR_LIFE: f32 = 0.3;
pub const SPEAR_FIRE_DELAY: f32 = 0.4;
pub const SPEAR_THROW_TIME: f32 = 0.066;
pub const SPEAR_STICK_OFFSET: f32 = 5.0;
pub const SPEAR_NEARBY_DESTROY_RADIUS: f32 = 9.0;
pub const SPEAR_CRUSH_RADIUS: f32 = 16.0;
pub const SPEAR_CRUSH_LIFE_BONUS: f32 = 0.05;
pub const SPEAR_UNIT_LIFE_BONUS: f32 = 0.15;

// --- Special: Stealth + Radar + Shoulder Cannon (`Predabro.cs:198-588`) ---
pub const STEALTH_DURATION: f32 = 4.0;
pub const GLITCH_STEP: f32 = 0.025;
pub const PULSE_MAX_RADIUS: f32 = 250.0;
pub const PULSE_RATE: f32 = 0.9;
pub const PULSE_END_WITH_TARGET: f32 = 3.3;
pub const PULSE_END_NO_TARGET: f32 = 1.3;
pub const CANNON_LOCK_RATE: f32 = 6.0;
pub const CANNON_COOLDOWN: f32 = 0.5;
pub const CANNON_BULLET_SPEED: f32 = 700.0;
pub const CANNON_BULLET_DAMAGE: i32 = 10;
pub const CANNON_BULLET_LIFE: f32 = 1.0;
pub const CANNON_SHAKE: f32 = 0.15;
pub const LOS_SPHERE_RADIUS: f32 = 3.0;
pub const TARGET_UNIT_Y_OFFSET: f32 = 10.0;
const SHOULDER_OFFSET: Vec2 = Vec2::new(3.0, 13.8);

// --- Self-Destruct (`Predabro.cs:590-693`) ---
pub const BEEP_INITIAL_INTERVAL: f32 = 1.0;
pub const BEEP_INTERVAL_DEC: f32 = 0.2;
pub const BEEP_MIN_INTERVAL: f32 = 0.3;
pub const ATTRACT_RANGE_X: f32 = 200.0;
pub const ATTRACT_RANGE_Y: f32 = 100.0;
pub const SELF_DESTRUCT_RADIUS: f32 = 100.0;
pub const SELF_DESTRUCT_DAMAGE: i32 = 25;
pub const SELF_DESTRUCT_UNIT_X: f32 = 150.0;
pub const SELF_DESTRUCT_UNIT_Y: f32 = 133.0;
pub const SELF_DESTRUCT_FORCE: Vec2 = Vec2::new(100.0, 400.0);

/// Per-bro runtime state for Brodator (`id = 26`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrodatorState {
    pub charge_time: f32,
    pub holding: bool,
    pub fire_delay: f32,
    pub throw_time: f32,
    pub stealth_time: f32,
    pub pulse_timer: f32,
    pub scanning: bool,
    pub found_target: bool,
    pub glitch_timer: f32,
    pub glitch_frame: u8,
    pub beeps: u8,
    pub beep_timer: f32,
    pub beep_interval: f32,
    pub self_destructed: bool,
    pub forget_mooks_pending: bool,
    pub attract_mooks_pending: bool,
    pub spawn_symbol_pending: Option<u8>,
    pub start_scan_pending: bool,
    pub was_dead_fire: bool,
}

/// Shoulder cannon auto-targeting phase (`Predabro.SpecialState`, `Predabro.cs:7-15`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CannonPhase {
    #[default]
    Wait,
    Acquire,
    LockOn,
    Clear,
    Finish,
}

/// Active shoulder cannon entity component (`Predabro.RunShoulderCannonAutoTarget`).
#[derive(Component, Debug, Clone)]
pub struct BrodatorTargeting {
    pub phase: CannonPhase,
    pub target: Option<Entity>,
    pub fired_at: Vec<Entity>,
    pub lock_on: f32,
    pub cooldown: f32,
    pub angle: f32,
    prev_angle: f32,
    target_angle: f32,
    dist: f32,
    prev_dist: f32,
    target_dist: f32,
    had_targets: bool,
}

impl Default for BrodatorTargeting {
    fn default() -> Self {
        Self {
            phase: CannonPhase::Wait,
            target: None,
            fired_at: Vec::new(),
            lock_on: 0.0,
            cooldown: 0.0,
            angle: 0.0,
            prev_angle: 0.0,
            target_angle: 0.0,
            dist: 0.0,
            prev_dist: 0.0,
            target_dist: 0.0,
            had_targets: false,
        }
    }
}

/// Visual entities owned by Brodator (`Predabro Search Ring`, laser sight,
/// `PredabroTarget` reticle, and `PredabroSymbol` countdown glyph).
#[derive(Component, Debug, Clone)]
pub enum BrodatorVisual {
    SearchRing,
    LaserSight,
    TargetMarker {
        target: Entity,
        frame: i32,
        anim_timer: f32,
        destroy_timer: f32,
    },
    Symbol {
        lerp: f32,
    },
}

/// Per-shot state for `PredabroSpear` (`PredabroSpear.cs:5-11`).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct PredabroSpearState {
    pub crush_left: u8,
    pub stuck: bool,
    pub charged: bool,
    /// Solid terrain cell `(tx, ty)` this spear is embedded in (`PredabroSpear.Stick`).
    pub stuck_cell: Option<(i32, i32)>,
    /// Heavy unit entity this spear is embedded in (`PredabroSpear.HitUnits`).
    pub stuck_victim: Option<Entity>,
    /// World point where the spear just stuck, consumed by `update_bullets` to
    /// destroy nearby stuck spears within 9 px (`PredabroSpear.DestroyNearBySpears`).
    pub just_stuck_at: Option<Vec2>,
}

fn next_rand01(rng: &mut u32) -> f32 {
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}
