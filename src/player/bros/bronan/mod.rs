//! **Bronan the Brobarian (`id = 17`)** — exact 1-to-1 parity module, plus
//! shared leap-slam (`start_slam`/`tick_slam`/`slam_cell`, used by Bro Caesar
//! `id = 44`) and uppercut/meteor-smash (`meleeType = 10`, used by Tank Bro
//! `id = 33`).
//!
//! Sources:
//! - `BronanTheBrobarian.cs:30-49` (`CalculateMovement`, `IsOverLadder`)
//! - `BronanTheBrobarian.cs:54-57` (`SetGunPosition`: `+3 px` gun X offset)
//! - `BronanTheBrobarian.cs:77-109` (`ApplyFallingGravity`, `Damage`, `Death`)
//! - `BronanTheBrobarian.cs:111-170` (`PressSpecial`, `CheckInput`, `Update`)
//! - `BronanTheBrobarian.cs:172-204` (`StartFiring`, `ReleaseFire`)
//! - `BronanTheBrobarian.cs:206-322` (`AnimateSpecial`, `Land`, `UseSpecial`,
//!   `CreateMinorGroundWave`)
//! - `BronanTheBrobarian.cs:324-466` (`UseFire`, `RunGun`, `ShowMaxCharge`,
//!   `SwingSwordGround`, `SwingSwordEnemies`, `FireWeapon`)
//! - `BronanTheBrobarian.cs:468-664` (`PerformUpperCut`, `AnimateBronanPunch`,
//!   `StartCustomMelee`, `AnimateCustomMelee`, `RunCustomMeleeMovement`,
//!   `MakeSmashBlast`)
//! - `Blade.cs:81-155` (`FireWeapon`, `TryHitWalls`, `DealDamageToGround`,
//!   `DeflectProjectiles` recharge)
//! - `BroBase.cs:822-844` (`AnimateMeleeCommon`), `:916-960`
//!   (`RunPunchMovement`), `:1247-1275` (`PerformSmashAttack`)
//! - `BronanAlternative.prefab` (`enemySwordDamage = 0`,
//!   `groundSwordDamage = 3`, `BulletShockWave`: `damage = 3`, `life = 0.11`,
//!   `maxPenetrations = 3`)
//!
//! Unreachable original code documented per C8:
//! - `BronanTheBrobarian.cs:15, 524`: `punchCount` is only read
//!   (`punchCount % 2 == 0`), never written, so `bronanPunchAnimationRow`
//!   stays Unity row 9 (repo row 8) and the grounded uppercut never alternates.
//! - `BronanTheBrobarian.cs:66-68`: empty `if (health > 0) {}` in `RunFiring`.
//! - `BronanTheBrobarian.cs:478-480`: empty `else if (!playMissSound) {}` in
//!   `PerformUpperCut`.

mod slam;
mod smash;
mod sword;

use bevy::prelude::*;

use crate::player::bros::ground_wave::{ExplosionGroundWave, WaveKind, spawn_ground_wave};
use crate::player::bros::{BodyLook, BroCtx, GunLook, Motion};
use crate::player::{Action, ActiveSpecialBuffs, BODY_SIZE, Player};

pub use slam::SlamPhase;
use slam::slam_cell;
pub(crate) use slam::{BRONAN_SLAM, CAESAR_SLAM, tick_slam};
pub use smash::SmashState;
pub(crate) use smash::{
    BRONAN_SMASH, SmashParams, smash_cell, smash_movement, start_smash, tick_smash,
};
pub(crate) use sword::run_primary;

const HEAD_HEIGHT: f32 = 12.0;
const GUN_X_OFFSET: f32 = 3.0;
const DEFLECT_MAX_ENERGY: f32 = 0.45;
const DEFLECT_RECHARGE_RATE: f32 = 0.5;

/// Per-bro runtime state for Bronan (`id = 17`) and shared slam/smash helpers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BronanState {
    pub charging: bool,
    pub hold_time: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub has_shown_max_charge: bool,
    pub release_hop_pending: bool,
    pub deflect_energy: f32,
    pub slam: SlamPhase,
    pub slam_frame: i32,
    pub slam_counter: f32,
    pub slam_facing: f32,
    pub stamp_delay: f32,
    pub smash: SmashState,
}

fn spawn_air_giant_wave(
    commands: &mut Commands,
    origin: Vec2,
    range: f32,
    left: bool,
    right: bool,
) -> Entity {
    let e = spawn_ground_wave(commands, WaveKind::Giant, origin, range, left, right);
    commands.queue(move |world: &mut World| {
        if let Some(mut w) = world.get_mut::<ExplosionGroundWave>(e) {
            w.create_air_waves = true;
        }
    });
    e
}

/// Passive per-frame tick (`BronanTheBrobarian.cs:169-179, 94-102`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    if b.bronan.stamp_delay > 0.0 {
        b.bronan.stamp_delay = (b.bronan.stamp_delay - ctx.t).max(0.0);
    }
    if b.bronan.slam == SlamPhase::Idle {
        b.bronan.deflect_energy =
            (b.bronan.deflect_energy + ctx.t * DEFLECT_RECHARGE_RATE).min(DEFLECT_MAX_ENERGY);
    } else {
        // `IsOverLadder` returns false while `usingSpecial`.
        ctx.player.on_ladder = false;
        // `Damage`: immune while `usingSpecial` (`BronanTheBrobarian.cs:94-102`).
        if let Some(life) = ctx.life.as_deref_mut() {
            life.invuln = life.invuln.max(0.05);
        }
    }
}

/// Locks player movement/actions during `stampDelay`, leap-slam, or custom melee.
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.bronan.stamp_delay > 0.0 || b.bronan.slam != SlamPhase::Idle || b.bronan.smash.active
}

/// Gravity/velocity hook for Bronan's slam (`0.5×` gravity until ready) and
/// custom melee (`smash_movement`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let slam = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.bronan.slam)
        .unwrap_or(SlamPhase::Idle);
    match slam {
        SlamPhase::Leaping => Motion {
            gravity: 0.5,
            max_fall: 1.0,
        },
        SlamPhase::ReadyForBlast => Motion::default(),
        SlamPhase::Landing => {
            ctx.player.vel.x *= (1.0 - ctx.t * 12.0).max(0.0);
            Motion::default()
        }
        SlamPhase::Idle => smash_movement(ctx, run_speed),
    }
}

/// Body sprite override for Bronan (`id = 17`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.bronan.smash.active {
        Some(BodyLook {
            sheet: None,
            cell: smash_cell(&b.bronan.smash),
        })
    } else if b.bronan.slam != SlamPhase::Idle {
        Some(BodyLook {
            sheet: None,
            cell: slam_cell(b),
        })
    } else {
        None
    }
}

/// Gun sprite override for Bronan (`id = 17`): hides sword during melee/slam/
/// ladder/wall, otherwise renders `17_gun.rgba` frames `0..=17` at `+3 px` X
/// (`BronanTheBrobarian.cs:54-57, 324-396`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = b.bronan.smash.active
        || b.bronan.slam != SlamPhase::Idle
        || player.using_special
        || player.on_ladder
        || player.wall_dir != 0;
    let cell = if b.bronan.gun_frame > 0 {
        (b.bronan.gun_frame.clamp(0, 17) as usize, 0)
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
        offset: Vec2::new(GUN_X_OFFSET, 0.0),
        hidden,
    }
}

/// Clears Bronan's special/melee state on death (`BronanTheBrobarian.cs:104-109`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.bronan = BronanState::default();
    }
}
