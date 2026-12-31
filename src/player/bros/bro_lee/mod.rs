//! **BroLee (`id = 34`)** — exact 1-to-1 parity module for Bruce Lee's
//! `BrocSnipes` martial-arts directional combo, post-hit pause & direction
//! reset, 15-hit Dragon Kick special chain, and 4-way air dash with combat
//! knife fallback.
//!
//! Sources:
//! - `BroLee.cs:28-107` (`RunGun`, `UseFire`: neutral `gunFrame = 11`, step
//!   `0.015 s`, dual 19 px wall rays, deflect energy recharge `+0.5/s` max `0.45`)
//! - `BroLee.cs:109-143` (`AirDashRight/Left/Up/Down`, `SetGunPosition`,
//!   `Awake`: `defaultAirdashDelay = 0.075`, `attackForwardsStrikeFrame = 2`,
//!   `AirDashUp` lasts `airdashMaxTime * 0.5`, air dashes reset `hasAttacked*`,
//!   gun local X offset `0` instead of `BrocSnipes` `+4`)
//! - `BroLee.cs:145-192` (`ApplyFallingGravity`, `CanAddXSpeed`, `Update`:
//!   gravity & horizontal acceleration suppressed while `postAttackHitPauseTime > 0`
//!   or `usingSpecial`; fader trail every `0.034 s` while `xIAttackExtra != 0`)
//! - `BroLee.cs:194-363` (`RunFiring`: during `usingSpecial`, `DamageGround(10, 8f)`
//!   at `(X, Y + 4)` per tick and `±128 px/s` boost toward `specialTargetUnit`
//!   when `|dx| > 8` / `|dy| > 8`; active strike frames Forward `2..=5`, Up
//!   `2..=5`, Down `3..=6` with radius `13`; on hit: Forward pauses `0.2 s`
//!   with zero velocity, Down pauses `0.25 s` with zero velocity, Up pauses
//!   `0.25 s` at FL6, all `hasAttacked*` flags reset)
//! - `BroLee.cs:365-419` (`ConstrainToFloor/Walls/Ceiling`, `HitCeiling`,
//!   `MakeBroceLeeSound`: terrain collision bypassed while `usingSpecial`,
//!   0.3 s kiai cooldown except during special)
//! - `BroLee.cs:422-579` (`StartFiring`, `StopBrocAttack`: cancels air dash,
//!   alternating forward `attackSpriteRow` rows 7/8, `xIAttackExtra = 200*dir`,
//!   `300*dir` after a hit, `20*dir` when chaining without a hit; Down during
//!   special starts at `(0, -100)`)
//! - `BroLee.cs:581-827` (`AnimateAirdash`, `AnimateAttackDownwards/Forwards/Upwards`,
//!   `Jump`, `Land`, `CreateFaderTrailInstance`: AirDash cells `(18, 5)` in
//!   delay then `(0, 5)`, `(1, 5)`, `(2, 5)`; Forward `(24 + clamp(FL,0,7), 7|8)`,
//!   Up `(24 + clamp(FL,0,7), 9)`, Down `(24 + clamp(FL,0,7), 10)`, special
//!   first col `0` for Forward/Up; chain continues at FL8 Forward/Up and FL7
//!   Down only when `hasHitThisAttack`; fader trail `0.15 s`)
//! - `BroLee.cs:829-1002` (`PressSpecial`, `PressHighFiveMelee`, `UseSpecial`:
//!   `specialHitsLeft = 15`, ammo `-1`, nearest living enemy within `64 px` of
//!   the point `64 px` away in the held direction (default facing); Melee
//!   with a free direction dashes, `Airdash` picks Right -> Left -> Down -> Up, else
//!   if `airdashTime <= 0` falls back to `BroBase` combat knife)
//! - `TestVanDammeAnim.cs:5391-5409, 5797-5898, 7138-7260, 8561-8567`
//!   (`CanAirDash`, `AirDash*`, `RunAirDashing`, `StopAirDashing`: side delay
//!   pullback `±50 px/s`, side speed `speed * 2.3`, up `jumpForce * 1.5` clamped
//!   to `0.8` on exit, down `jumpForce * 0.8` then `-1500*t + clamp(vy,-1000,18)*20*t`)
//! - `BroLee` prefab (`speed = 120`, `_jumpForce = 260`, `fireRate = 0.2`,
//!   `originalSpecialAmmo = 2`, `enemySwordDamage = 5`, `groundSwordDamage = 1`,
//!   `canAirdash = 1`, `airdashMaxTime = 0.225`, `BroLee_anim` 32×32,
//!   `BroLee_gun_anim` 32×32)
//!
//! Unreachable / out-of-scope original code not ported:
//! - `Map.DisturbWildLife` / `FireFlashAvatar` rumble
//! - `TimeBump` global timescale freeze (`SetDeltaTime` timescale division):
//!   post-hit feel is driven by `postAttackHitPauseTime` and screen shake
//!   without freezing `update_player`

mod airdash;
mod combo;
mod movement;

pub(crate) use airdash::{skims_floor, start_melee};
pub(crate) use combo::{run_frame, run_primary, run_special};
pub(crate) use movement::{input_locked, run_movement};

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::brade::fader_trail;
use crate::player::bros::broc_snipes::{AttackDir, BROC_COMBO, BrocCombo, ComboParams};
use crate::player::bros::{BodyLook, BroCtx, GunLook};
use crate::player::{Action, ActiveSpecialBuffs, BODY_SIZE, Player};
use crate::terrain::{TerrainGrid, overlapping_cells};

/// 4-way air-dash runtime state (`BroLee.cs:109-143, 581-614, 864-898`,
/// `TestVanDammeAnim.cs:5797-5898, 7138-7260`).
///
/// `used` indices: `0 = Up`, `1 = Down`, `2 = Right`, `3 = Left`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AirDash {
    pub dir: Option<AttackDir>,
    pub left: bool,
    pub time: f32,
    pub delay: f32,
    pub used: [bool; 4],
}

/// Per-bro runtime state for BroLee (`id = 34`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BroLeeState {
    pub combo: BrocCombo,
    pub chain_left: u8,
    pub chain_target: Option<Vec2>,
    pub airdash: AirDash,
    pub special_active: bool,
    pub has_hit_this_attack: bool,
    pub special_vel: Vec2,
    pub chain_boost: Vec2,
    pub last_free_pos: Vec2,
    pub fader_trail_delay: f32,
    pub elapsed: f32,
    pub last_kiai_time: f32,
    pub prev_vel_x: f32,
}

/// Exact `BroLee` (`id = 34`) combo parameters (`BroLee.cs:46, 99, 143, 620-827`).
pub(crate) const LEE_COMBO: ComboParams = ComboParams {
    neutral_start: 11,
    neutral_step: 0.015,
    strike: [2, 3, 2],
    step: [0.045, 0.045, 0.045],
    end: [10, 9, 8],
    cells: [(24, 9), (24, 10), (24, 7)],
    forward_extra: 200.0,
    hit_center: BROC_COMBO.hit_center,
    hit_force: BROC_COMBO.hit_force,
    ground_damage: 5,
    enemy_damage: 5,
};

const FORWARD_HIT_EXTRA: f32 = 300.0;
const FORWARD_CHAIN_MISS_EXTRA: f32 = 20.0;
const FORWARD_HIT_PAUSE: f32 = 0.2;
const DOWN_HIT_PAUSE: f32 = 0.25;
const UP_HIT_PAUSE: f32 = 0.25;
const DOWN_POST_STRIKE_STEP: f32 = 0.066;
const FADER_TRAIL_LIFE: f32 = 0.15;
const FADER_TRAIL_ALPHA: f32 = 0.15;
const FADER_TRAIL_INTERVAL: f32 = 0.034;
const KIAI_COOLDOWN: f32 = 0.3;

const SPECIAL_CHAIN_HITS: u8 = 15;
const SPECIAL_SEARCH_RANGE: f32 = 64.0;
const SPECIAL_BOOST_SPEED: f32 = 128.0;
const SPECIAL_BOOST_DEADZONE: f32 = 8.0;
const SPECIAL_GROUND_DAMAGE: i32 = 10;
const SPECIAL_GROUND_RADIUS: f32 = 8.0;

const AIRDASH_MAX_TIME: f32 = 0.225;
const AIRDASH_DELAY: f32 = 0.075;
const AIRDASH_SIDE_MULT: f32 = 2.3;
const AIRDASH_DELAY_PULLBACK: f32 = 50.0;
const AIRDASH_UP_TIME_MULT: f32 = 0.5;
const AIRDASH_DOWN_TIME_MULT: f32 = 5.0;

#[derive(Clone, Copy)]
struct DirFlags {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
}

fn dir_index(d: AttackDir) -> Option<usize> {
    match d {
        AttackDir::Up => Some(0),
        AttackDir::Down => Some(1),
        AttackDir::Forward => Some(2),
        AttackDir::Neutral => None,
    }
}

fn dir_tag(idx: usize) -> &'static str {
    match idx {
        0 => "bro_lee_up",
        1 => "bro_lee_down",
        _ => "bro_lee_fwd",
    }
}

fn with_state<R>(ctx: &mut BroCtx, f: impl FnOnce(&mut BroCtx, &mut BroLeeState) -> R) -> R {
    let mut state = ctx
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.bro_lee))
        .unwrap_or_default();
    let out = f(ctx, &mut state);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.bro_lee = state;
    }
    out
}

fn overlaps_solid(grid: &TerrainGrid, pos: Vec2, half: Vec2) -> bool {
    const SKIN: f32 = 0.05;
    let min = Vec2::new(pos.x - half.x + SKIN, pos.y + SKIN);
    let max = Vec2::new(pos.x + half.x - SKIN, pos.y + half.y * 2.0 - SKIN);
    let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
    for ty in ty0..=ty1 {
        for tx in tx0..=tx1 {
            if grid.is_solid(tx, ty) {
                return true;
            }
        }
    }
    false
}

fn lee_combo_cell(s: &BroLeeState) -> Option<(usize, usize)> {
    let idx = dir_index(s.combo.attack?)?;
    let fl = s.combo.attack_frame.clamp(0, 7) as usize;
    match idx {
        // `BroLee.AnimateAttackUpwards` (`BroLee.cs:824-825`): col 0 during special, 24 normal, row 9.
        0 => {
            let base_col = if s.special_active { 0 } else { 24 };
            Some((base_col + fl, 9))
        }
        // `BroLee.AnimateAttackDownwards` (`BroLee.cs:659-660`): col 24, row 10.
        1 => Some((24 + fl, 10)),
        // `BroLee.AnimateAttackForwards` (`BroLee.cs:742-743`): col 0 during special, 24 normal, row 7/8 alt.
        _ => {
            let base_col = if s.special_active { 0 } else { 24 };
            let row = 7 + (s.combo.sprite_row as usize % 2);
            Some((base_col + fl, row))
        }
    }
}

fn spawn_fader_trail(ctx: &mut BroCtx, s: &BroLeeState) {
    let cell = lee_combo_cell(s).unwrap_or((0, 0));
    ctx.commands.spawn(fader_trail(
        ctx.sprites,
        cell,
        ctx.player.facing,
        ctx.pos,
        (FADER_TRAIL_LIFE, FADER_TRAIL_ALPHA),
    ));
}

fn play_kiai(ctx: &mut BroCtx, s: &mut BroLeeState) {
    if s.elapsed - s.last_kiai_time > KIAI_COOLDOWN || s.special_active {
        s.last_kiai_time = s.elapsed;
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    }
}

fn clear_airdash_active(airdash: &mut AirDash) {
    airdash.dir = None;
    airdash.time = 0.0;
    airdash.delay = 0.0;
}

fn held_dirs(ctx: &BroCtx, default_to_facing: bool) -> DirFlags {
    let up = ctx.input.move_y > 0.1;
    let down = ctx.input.move_y < -0.1;
    let mut left = ctx.input.move_x < -0.1;
    let mut right = ctx.input.move_x > 0.1;
    if default_to_facing && !up && !down && !left && !right {
        if ctx.player.facing >= 0.0 {
            right = true;
        } else {
            left = true;
        }
    }
    DirFlags {
        up,
        down,
        left,
        right,
    }
}

/// Body sprite override: AirDash cells `(18, 5)`, `(0, 5)`, `(1, 5)`, `(2, 5)`,
/// or directional/special kick cells (`BroLee.cs:581-614, 659-660, 742-743, 824-825`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    if b.rambro_knife_active {
        return None;
    }
    let s = &b.bro_lee;
    if s.airdash.time > 0.0 {
        let cell = match s.airdash.dir {
            Some(AttackDir::Forward) => {
                if s.airdash.delay > 0.0 {
                    (18, 5)
                } else {
                    (0, 5)
                }
            }
            Some(AttackDir::Up) => (1, 5),
            Some(AttackDir::Down) => {
                if player.vel.y > -50.0 {
                    return None;
                }
                (2, 5)
            }
            _ => return None,
        };
        return Some(BodyLook { sheet: None, cell });
    }
    lee_combo_cell(s).map(|cell| BodyLook { sheet: None, cell })
}

/// Gun sprite override: `BroLee.SetGunPosition` (`BroLee.cs:134-137`) has zero
/// X bias; hides gun during knife melee (C5), AirDash (`BroLee.cs:587-608`),
/// directional kicks, special chain, ladder, and wall climb.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let s = &b.bro_lee;
    let c = &s.combo;
    let airdash_hides_gun =
        s.airdash.time > 0.0 && !(s.airdash.dir == Some(AttackDir::Down) && player.vel.y > -50.0);
    if b.rambro_knife_active
        || airdash_hides_gun
        || s.special_active
        || player.on_ladder
        || player.wall_dir != 0
        || player.using_special
        || matches!(
            c.attack,
            Some(AttackDir::Up | AttackDir::Down | AttackDir::Forward)
        )
    {
        return GunLook {
            sheet: None,
            cell: (0, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: Vec2::ZERO,
            hidden: true,
        };
    }

    let cell = if c.gun_frame > 0 {
        (c.gun_frame as usize, 0)
    } else if matches!(player.action, Action::DuckRun) {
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

/// Clears BroLee runtime state on hero death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.bro_lee = BroLeeState::default();
    }
}
