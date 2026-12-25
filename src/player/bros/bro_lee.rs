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
//!   the point `64 px` away in the held direction (default facing); Melee in
//!   air checks Up -> Right -> Left -> Down `CanAirDash`, else if `airdashTime <= 0`
//!   falls back to `BroBase` combat knife)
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
//! - `Map.DisturbWildLife` / `AnimateZipline` / `FireFlashAvatar` rumble
//! - `TimeBump` global timescale freeze (`SetDeltaTime` timescale division):
//!   post-hit feel is driven by `postAttackHitPauseTime` and screen shake
//!   without freezing `update_player`

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::{TerrainGrid, move_and_collide, overlapping_cells};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::frame_rect;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Player, SPRITE_OFFSET_Y, TERRAIN_HALF, Z_PLAYER,
};
use super::brade::BradeAfterimage;
use super::broc_snipes::{
    AttackDir, BROC_COMBO, BrocCombo, ComboParams, ENEMY_HIT_RADIUS, UP_PRE_STRIKE_STEP,
    arm_deflect, clear_hit_flags, fire_neutral, run_gun, unity_strike_rect, wall_ray,
};
use super::{BodyLook, BroCtx, GunLook, Motion, damage_ground_range, spawn_strike};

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
    let tint = if s.special_active {
        Color::srgba(1.0, 0.85, 0.45, 0.50)
    } else {
        Color::srgba(0.75, 0.85, 1.0, 0.45)
    };
    ctx.commands.spawn((
        BradeAfterimage {
            timer: FADER_TRAIL_LIFE,
            max_time: FADER_TRAIL_LIFE,
        },
        Sprite {
            image: ctx.sprites.body.clone(),
            rect: Some(frame_rect(cell.0, cell.1)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            color: tint,
            flip_x: ctx.player.facing < 0.0,
            ..default()
        },
        Transform::from_xyz(ctx.pos.x, ctx.pos.y + SPRITE_OFFSET_Y, Z_PLAYER - 0.5),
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

fn finish_special(ctx: &mut BroCtx, s: &mut BroLeeState) {
    s.special_active = false;
    s.chain_left = 0;
    s.chain_target = None;
    s.chain_boost = Vec2::ZERO;
    s.special_vel = Vec2::ZERO;
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
    if overlaps_solid(ctx.grid, ctx.pos, TERRAIN_HALF) {
        ctx.pos = s.last_free_pos;
    }
}

fn stop_attack(ctx: &mut BroCtx, s: &mut BroLeeState) {
    let was_hit = s.has_hit_this_attack;
    let was_attacking = s.combo.attack.and_then(dir_index).is_some();
    s.has_hit_this_attack = false;
    s.combo.attack = None;
    s.combo.attack_frame = 0;
    s.combo.attack_counter = 0.0;
    s.combo.x_extra = 0.0;
    s.chain_boost = Vec2::ZERO;
    s.special_vel = Vec2::ZERO;
    if ctx.player.grounded {
        s.combo.has_attacked = [false; 3];
    }
    if !s.special_active && s.combo.queued {
        s.combo.queued = false;
        let dir_flags = held_dirs(ctx, false);
        start_firing_inner(ctx, s, dir_flags, was_attacking, was_hit);
    }
}

#[derive(Clone, Copy)]
struct DirFlags {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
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

fn start_firing_inner(
    ctx: &mut BroCtx,
    s: &mut BroLeeState,
    dirs: DirFlags,
    from_chain: bool,
    prev_hit: bool,
) {
    s.combo.queued = false;
    s.combo.has_played_attack_hit_sound = false;
    s.combo.has_hit_with_wall = false;
    s.combo.has_hit_with_slice = false;
    clear_airdash_active(&mut s.airdash);
    if ctx.player.grounded {
        s.combo.has_attacked = [false; 3];
    }

    if s.combo.attack.and_then(dir_index).is_some() {
        s.combo.queued = true;
        return;
    }

    if dirs.up && !s.combo.has_attacked[0] {
        ctx.player.on_ladder = false;
        s.has_hit_this_attack = false;
        s.combo.pause = 0.0;
        s.combo.attack = Some(AttackDir::Up);
        s.combo.attack_frame = 0;
        s.combo.attack_counter = 0.0;
        s.combo.x_extra = 0.0;
        s.combo.has_attacked[0] = true;
        if s.special_active {
            s.special_vel = Vec2::new(0.0, s.special_vel.y.min(50.0));
        } else if ctx.player.vel.y > 50.0 {
            ctx.player.vel.y = 50.0;
        }
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(&mut s.combo);
        play_kiai(ctx, s);
    } else if dirs.down && !s.combo.has_attacked[1] {
        ctx.player.on_ladder = false;
        ctx.player.grounded = false;
        ctx.player.ducking = false;
        s.has_hit_this_attack = false;
        s.combo.pause = 0.0;
        s.combo.attack = Some(AttackDir::Down);
        s.combo.attack_frame = 0;
        s.combo.attack_counter = 0.0;
        s.combo.x_extra = 0.0;
        s.combo.has_attacked[1] = true;
        if s.special_active {
            s.special_vel = Vec2::new(0.0, -100.0);
        } else {
            ctx.player.vel = Vec2::new(ctx.player.facing * 80.0, 150.0);
        }
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(&mut s.combo);
        play_kiai(ctx, s);
    } else if (dirs.left || dirs.right) && !s.combo.has_attacked[2] {
        let sign = if dirs.left { -1.0 } else { 1.0 };
        ctx.player.facing = sign;
        ctx.player.on_ladder = false;
        s.has_hit_this_attack = false;
        s.combo.sprite_row = (s.combo.sprite_row + 1) % 2;
        s.combo.pause = 0.0;
        s.combo.attack = Some(AttackDir::Forward);
        s.combo.attack_frame = 0;
        s.combo.attack_counter = 0.0;
        s.combo.has_attacked[2] = true;
        if from_chain && !prev_hit {
            s.combo.x_extra = sign * FORWARD_CHAIN_MISS_EXTRA;
        } else if from_chain && prev_hit {
            s.combo.x_extra = sign * FORWARD_HIT_EXTRA;
            play_kiai(ctx, s);
        } else {
            s.combo.x_extra = sign * LEE_COMBO.forward_extra;
            play_kiai(ctx, s);
        }
        if s.special_active {
            s.special_vel = Vec2::ZERO;
        } else {
            ctx.player.vel.y = 0.0;
        }
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(&mut s.combo);
        spawn_fader_trail(ctx, s);
    } else {
        s.has_hit_this_attack = false;
        fire_neutral(ctx, &mut s.combo, &LEE_COMBO);
    }
}

/// Picks the next Dragon Kick target and starts the next chain step (`BroLee.cs:945-1002`).
fn use_special(ctx: &mut BroCtx, s: &mut BroLeeState) {
    if s.chain_left == 0 {
        finish_special(ctx, s);
        return;
    }

    let dirs = held_dirs(ctx, true);
    let probe = if dirs.up {
        ctx.pos + Vec2::new(0.0, SPECIAL_SEARCH_RANGE)
    } else if dirs.down {
        ctx.pos - Vec2::new(0.0, SPECIAL_SEARCH_RANGE)
    } else if dirs.right {
        ctx.pos + Vec2::new(SPECIAL_SEARCH_RANGE, 0.0)
    } else {
        ctx.pos - Vec2::new(SPECIAL_SEARCH_RANGE, 0.0)
    };

    s.chain_target = ctx.fb.strikes.as_deref().and_then(|sh| {
        sh.enemies
            .iter()
            .filter(|&&(_, pos)| pos.distance(probe) <= SPECIAL_SEARCH_RANGE)
            .min_by(|&&(_, a), &&(_, b)| {
                a.distance_squared(ctx.pos)
                    .total_cmp(&b.distance_squared(ctx.pos))
            })
            .map(|&(_, pos)| pos)
    });

    s.combo.attack = None;
    s.combo.attack_frame = 0;
    s.combo.attack_counter = 0.0;
    s.combo.has_attacked = [false; 3];
    s.has_hit_this_attack = false;
    s.chain_boost = Vec2::ZERO;
    s.special_vel = Vec2::ZERO;
    start_firing_inner(ctx, s, dirs, false, false);
    s.chain_left = s.chain_left.saturating_sub(1);
}

fn update_chain_boost(ctx: &BroCtx, s: &mut BroLeeState) {
    s.chain_boost = Vec2::ZERO;
    if !s.special_active || s.combo.attack_has_hit {
        return;
    }
    let Some(target) = s.chain_target else {
        return;
    };
    let dx = target.x - ctx.pos.x;
    let dy = target.y - ctx.pos.y;
    if dx > SPECIAL_BOOST_DEADZONE {
        s.chain_boost.x = SPECIAL_BOOST_SPEED;
    } else if dx < -SPECIAL_BOOST_DEADZONE {
        s.chain_boost.x = -SPECIAL_BOOST_SPEED;
    }
    if dy > SPECIAL_BOOST_DEADZONE {
        s.chain_boost.y = SPECIAL_BOOST_SPEED;
    } else if dy < -SPECIAL_BOOST_DEADZONE {
        s.chain_boost.y = -SPECIAL_BOOST_SPEED;
    }
}

fn step_attack_frames(ctx: &mut BroCtx, s: &mut BroLeeState) {
    if s.combo.attack.and_then(dir_index).is_none() {
        return;
    }

    s.combo.attack_counter += ctx.t;
    while let Some(cur_idx) = s.combo.attack.and_then(dir_index) {
        let rate = match cur_idx {
            0 if s.combo.attack_frame < LEE_COMBO.strike[0] => UP_PRE_STRIKE_STEP,
            1 if s.combo.attack_frame < LEE_COMBO.strike[1] => UP_PRE_STRIKE_STEP,
            1 if s.combo.attack_frame > 5 => DOWN_POST_STRIKE_STEP,
            _ => LEE_COMBO.step[cur_idx],
        };
        if s.combo.attack_counter < rate {
            break;
        }
        s.combo.attack_counter -= rate;
        s.combo.attack_frame += 1;

        match cur_idx {
            0 => {
                // `BroLee.AnimateAttackUpwards` (`BroLee.cs:761-827`).
                if s.combo.attack_frame == LEE_COMBO.strike[0] {
                    let v = Vec2::new(ctx.player.facing * 50.0, 240.0);
                    if s.special_active {
                        s.special_vel = v;
                    } else {
                        ctx.player.vel = v;
                    }
                    ctx.player.grounded = false;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if s.combo.attack_frame < LEE_COMBO.strike[0] + 2 {
                    spawn_fader_trail(ctx, s);
                }
                if s.combo.queued && s.combo.attack_frame == LEE_COMBO.strike[0] + 1 {
                    let prev_hit = s.has_hit_this_attack;
                    s.combo.queued = false;
                    s.combo.attack = None;
                    let dirs = held_dirs(ctx, false);
                    start_firing_inner(ctx, s, dirs, true, prev_hit);
                    break;
                }
                if s.has_hit_this_attack && s.combo.attack_frame == 6 {
                    s.combo.x_extra = 0.0;
                    s.combo.pause = UP_HIT_PAUSE;
                    s.special_vel = Vec2::ZERO;
                    ctx.player.vel = Vec2::ZERO;
                }
                if s.combo.attack_frame == 8 && s.special_active {
                    if !s.has_hit_this_attack {
                        finish_special(ctx, s);
                    } else {
                        use_special(ctx, s);
                        if s.special_active {
                            break;
                        }
                    }
                }
                if s.combo.attack_frame >= LEE_COMBO.end[0]
                    || (s.combo.attack_frame == 8 && s.combo.queued)
                {
                    stop_attack(ctx, s);
                    break;
                }
            }
            1 => {
                // `BroLee.AnimateAttackDownwards` (`BroLee.cs:616-672`).
                if s.combo.attack_frame < LEE_COMBO.strike[1] + 2 {
                    spawn_fader_trail(ctx, s);
                }
                if s.combo.queued && s.combo.attack_frame == LEE_COMBO.strike[1] + 1 {
                    let prev_hit = s.has_hit_this_attack;
                    s.combo.queued = false;
                    s.combo.attack = None;
                    let dirs = held_dirs(ctx, false);
                    start_firing_inner(ctx, s, dirs, true, prev_hit);
                    break;
                }
                if s.combo.attack_frame == LEE_COMBO.strike[1] {
                    if s.special_active {
                        if !s.has_hit_this_attack {
                            s.special_vel.y = -250.0;
                        }
                        s.special_vel.x = ctx.player.facing * 60.0;
                    } else {
                        ctx.player.vel.y = -250.0;
                        ctx.player.vel.x = ctx.player.facing * 60.0;
                    }
                    ctx.player.grounded = false;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if s.combo.attack_frame == 7 && s.special_active {
                    if !s.has_hit_this_attack {
                        finish_special(ctx, s);
                    } else {
                        use_special(ctx, s);
                        if s.special_active {
                            break;
                        }
                    }
                }
                if s.combo.attack_frame >= LEE_COMBO.end[1]
                    || (s.combo.attack_frame == 6 && s.combo.queued)
                {
                    stop_attack(ctx, s);
                    break;
                }
            }
            _ => {
                // `BroLee.AnimateAttackForwards` (`BroLee.cs:695-744`).
                if s.combo.attack_frame < LEE_COMBO.strike[2] + 1 {
                    spawn_fader_trail(ctx, s);
                }
                if s.combo.attack_frame == LEE_COMBO.strike[2] {
                    let dir = ctx.player.facing;
                    let from = ctx.pos + Vec2::new(9.0 * dir, 6.0);
                    let to = from + Vec2::new(8.0 * dir, 0.0);
                    wall_ray(ctx, &mut s.combo, from, to, LEE_COMBO.ground_damage);
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if s.combo.attack_frame == LEE_COMBO.strike[2] + 1 {
                    s.combo.x_extra = 0.0;
                }
                if s.combo.attack_frame == 8 {
                    if s.special_active {
                        if !s.has_hit_this_attack {
                            finish_special(ctx, s);
                        } else {
                            use_special(ctx, s);
                            if s.special_active {
                                break;
                            }
                        }
                    }
                    stop_attack(ctx, s);
                    break;
                }
                if s.combo.attack_frame >= LEE_COMBO.end[2] {
                    stop_attack(ctx, s);
                    break;
                }
            }
        }
    }
}

fn consume_hits(ctx: &mut BroCtx, s: &mut BroLeeState) {
    let mut hit_neutral = false;
    let mut hit_dir: Option<usize> = None;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "broc_neutral" => {
                hit_neutral = true;
                false
            }
            "bro_lee_up" => {
                hit_dir = Some(0);
                false
            }
            "bro_lee_down" => {
                hit_dir = Some(1);
                false
            }
            "bro_lee_fwd" => {
                hit_dir = Some(2);
                false
            }
            _ => true,
        });
    }

    let mut do_shake = false;
    let mut do_slice_sfx = false;
    if hit_neutral {
        if !s.combo.has_hit_with_slice {
            do_shake = true;
        }
        s.combo.has_hit_with_slice = true;
        s.combo.attack_has_hit = true;
        if !s.combo.has_played_attack_hit_sound {
            s.combo.has_played_attack_hit_sound = true;
            do_slice_sfx = true;
        }
    }
    if let Some(idx) = hit_dir {
        if !s.combo.has_hit_with_slice {
            do_slice_sfx = true;
        }
        s.combo.has_hit_with_slice = true;
        s.combo.attack_has_hit = true;
        s.has_hit_this_attack = true;
        s.combo.has_attacked = [false; 3];
        match idx {
            2 => {
                // `BroLee.RunFiring` Forward hit (`BroLee.cs:266-278`):
                // reset all directions, zero velocity & `xIAttackExtra`, pause `0.2 s`.
                s.combo.x_extra = 0.0;
                s.combo.pause = FORWARD_HIT_PAUSE;
                s.special_vel = Vec2::ZERO;
                s.chain_boost = Vec2::ZERO;
                ctx.player.vel = Vec2::ZERO;
            }
            1 => {
                // `BroLee.RunFiring` Down hit (`BroLee.cs:344-354`):
                // zero velocity & `xIAttackExtra`, pause `0.25 s`.
                s.combo.x_extra = 0.0;
                s.combo.pause = DOWN_HIT_PAUSE;
                s.special_vel = Vec2::ZERO;
                s.chain_boost = Vec2::ZERO;
                ctx.player.vel = Vec2::ZERO;
            }
            _ => {
                // `BroLee.RunFiring` Up hit (`BroLee.cs:308-315`): pause triggers at FL6.
            }
        }
    }

    if do_slice_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
    if do_shake && let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(0.15);
    }
}

/// Consumes `StrikeHits` for BroLee's neutral/directional attacks, advances
/// elapsed clock for kiai cooldown, and cancels directional attacks on knife melee.
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.rambro_knife_active
    {
        let c = &mut b.bro_lee.combo;
        c.attack = None;
        c.attack_frame = 0;
        c.attack_counter = 0.0;
        c.x_extra = 0.0;
    }
    with_state(ctx, |ctx, s| {
        s.elapsed += ctx.t;
        s.prev_vel_x = ctx.player.vel.x;
        consume_hits(ctx, s);
    });
}

/// Locks generic player movement/jump/fire input while the Dragon Kick special
/// chain owns BroLee (`ctx.input` still carries real directional steering).
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.bro_lee.special_active
}

/// Advances AirDash, Dragon Kick terrain-bypassing movement, post-hit gravity
/// pause, and directional combo frame progression (`BroLee.cs:145-192, 365-389`,
/// `TestVanDammeAnim.cs:7138-7260`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    with_state(ctx, |ctx, s| {
        s.combo.prev_vel_y = ctx.player.vel.y;

        // 1. Active AirDash (`TestVanDammeAnim.RunAirDashing`, `TestVanDammeAnim.cs:7138-7260`).
        if s.airdash.time > 0.0 {
            if ctx.player.grounded || ctx.player.wall_dir != 0 {
                clear_airdash_active(&mut s.airdash);
                if ctx.player.grounded {
                    s.airdash.used = [false; 4];
                }
            } else {
                let dir_now = s.airdash.dir;
                let going_left = s.airdash.left;
                match dir_now {
                    Some(AttackDir::Forward) if going_left => {
                        if s.airdash.delay > 0.0 {
                            s.airdash.delay -= ctx.t;
                            ctx.player.vel = Vec2::new(AIRDASH_DELAY_PULLBACK, 0.0);
                            ctx.player.facing = -1.0;
                            if s.airdash.delay <= 0.0 {
                                emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                                emit_vfx(
                                    &mut ctx.fb.vfx,
                                    VfxEvent::WhitePop {
                                        pos: ctx.pos + Vec2::new(0.0, 8.0),
                                    },
                                );
                            }
                        } else if ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, -1) {
                            clear_airdash_active(&mut s.airdash);
                            return Motion::default();
                        } else {
                            ctx.player.vel = Vec2::new(-run_speed * AIRDASH_SIDE_MULT, 0.0);
                            ctx.player.facing = -1.0;
                        }
                    }
                    Some(AttackDir::Forward) => {
                        if s.airdash.delay > 0.0 {
                            s.airdash.delay -= ctx.t;
                            ctx.player.vel = Vec2::new(-AIRDASH_DELAY_PULLBACK, 0.0);
                            ctx.player.facing = 1.0;
                            if s.airdash.delay <= 0.0 {
                                emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                                emit_vfx(
                                    &mut ctx.fb.vfx,
                                    VfxEvent::WhitePop {
                                        pos: ctx.pos + Vec2::new(0.0, 8.0),
                                    },
                                );
                            }
                        } else if ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, 1) {
                            clear_airdash_active(&mut s.airdash);
                            return Motion::default();
                        } else {
                            ctx.player.vel = Vec2::new(run_speed * AIRDASH_SIDE_MULT, 0.0);
                            ctx.player.facing = 1.0;
                        }
                    }
                    Some(AttackDir::Up) => {
                        ctx.player.jump_hold = 0.0;
                        ctx.player.vel = Vec2::new(0.0, ctx.def.jump_force * 1.5);
                    }
                    Some(AttackDir::Down) => {
                        let was_above = ctx.player.vel.y > -50.0;
                        let vy = ctx.player.vel.y;
                        let next_vy = (vy - 1500.0 * ctx.t
                            + vy.clamp(-1000.0, 18.0) * 20.0 * ctx.t)
                            .clamp(ctx.def.max_fall_speed * 1.25, 300.0);
                        ctx.player.vel = Vec2::new(0.0, next_vy);
                        if was_above && next_vy <= -50.0 {
                            emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                            emit_vfx(
                                &mut ctx.fb.vfx,
                                VfxEvent::WhitePop {
                                    pos: ctx.pos + Vec2::new(0.0, 8.0),
                                },
                            );
                        }
                    }
                    _ => {
                        clear_airdash_active(&mut s.airdash);
                        return Motion::default();
                    }
                }

                s.airdash.time -= ctx.t;
                if s.airdash.time <= 0.0 {
                    ctx.player.vel.x = ctx.player.vel.x.clamp(-run_speed, run_speed);
                    ctx.player.vel.y = ctx
                        .player
                        .vel
                        .y
                        .clamp(ctx.def.max_fall_speed, -ctx.def.max_fall_speed);
                    if dir_now == Some(AttackDir::Up) && ctx.player.vel.y > ctx.def.jump_force * 0.8
                    {
                        ctx.player.vel.y = ctx.def.jump_force * 0.8;
                    }
                    clear_airdash_active(&mut s.airdash);
                }
                return Motion {
                    gravity: 0.0,
                    max_fall: 1.25,
                };
            }
        }

        // 2. Step directional attack frames (`ChangeFrame` before `RunMovement`).
        step_attack_frames(ctx, s);

        // `BroLee.Update` (`BroLee.cs:183-191`): continuous fader trail while `xIAttackExtra != 0`.
        if s.combo.attack.and_then(dir_index).is_some() && s.combo.x_extra != 0.0 {
            s.fader_trail_delay -= ctx.t;
            if s.fader_trail_delay < 0.0 {
                spawn_fader_trail(ctx, s);
                s.fader_trail_delay = FADER_TRAIL_INTERVAL;
            }
        }

        // 3. Special Dragon Kick movement: no gravity, no terrain collision,
        //    tracks `last_free_pos` so exit never leaves BroLee inside solid terrain
        //    (`BroLee.cs:147, 209-231, 365-389`).
        if s.special_active {
            update_chain_boost(ctx, s);
            let disp = (s.special_vel + Vec2::new(s.combo.x_extra, 0.0) + s.chain_boost) * ctx.t;
            let world_w = ctx.grid.world_size().x;
            ctx.pos.x = (ctx.pos.x + disp.x).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);
            ctx.pos.y = (ctx.pos.y + disp.y).max(-TILE * 2.0);
            if !overlaps_solid(ctx.grid, ctx.pos, TERRAIN_HALF) {
                s.last_free_pos = ctx.pos;
            }
            ctx.player.vel = Vec2::ZERO;
            ctx.player.grounded = false;
            ctx.player.ducking = false;
            ctx.player.wall_dir = 0;
            ctx.player.on_ladder = false;
            if s.combo.pause > 0.0 {
                s.combo.pause = (s.combo.pause - ctx.t).max(0.0);
            }
            return Motion {
                gravity: 0.0,
                max_fall: 1.0,
            };
        }

        // 4. Post-hit pause (`BroLee.cs:145-156, 182`): `ApplyFallingGravity` and
        //    `CanAddXSpeed` check `postAttackHitPauseTime` before `postAttackHitPauseTime -= t`.
        let paused = s.combo.pause > 0.0;
        if paused {
            s.combo.pause = (s.combo.pause - ctx.t).max(0.0);
            ctx.player.vel = Vec2::ZERO;
            return Motion {
                gravity: 0.0,
                max_fall: 1.0,
            };
        }

        let Some(idx) = s.combo.attack.and_then(dir_index) else {
            return Motion::default();
        };
        ctx.player.on_ladder = false;

        match idx {
            0 => {
                // `CanAddXSpeed` is false during `attackUpwards` (`BroLee.cs:155`).
                ctx.player.vel.x = s.prev_vel_x;
                if s.combo.attack_frame >= LEE_COMBO.strike[0] {
                    Motion {
                        gravity: 0.5,
                        max_fall: 1.0,
                    }
                } else {
                    Motion::default()
                }
            }
            1 => {
                // `CanAddXSpeed` is false during `attackDownwards` (`BroLee.cs:155`).
                ctx.player.vel.x = s.prev_vel_x;
                if s.combo.attack_frame < LEE_COMBO.strike[1] {
                    Motion {
                        gravity: 0.3,
                        max_fall: 1.0,
                    }
                } else {
                    Motion::default()
                }
            }
            _ => {
                if s.combo.x_extra.abs() > 0.0 {
                    let (moved, _, _) = move_and_collide(
                        ctx.grid,
                        ctx.pos,
                        TERRAIN_HALF,
                        Vec2::new(s.combo.x_extra * ctx.t, 0.0),
                    );
                    ctx.pos.x = moved.x;
                }
                if s.combo.attack_frame > 4 {
                    let cap = run_speed * 0.5;
                    ctx.player.vel.x = ctx.player.vel.x.clamp(-cap, cap);
                }
                if s.combo.attack_frame <= LEE_COMBO.strike[2] {
                    ctx.player.vel.y = 0.0;
                    Motion {
                        gravity: 0.0,
                        max_fall: 1.0,
                    }
                } else {
                    Motion::default()
                }
            }
        }
    })
}

/// Runs BroLee's neutral gun tick, landing/ceiling hooks, Fire input, and
/// active directional/special hitboxes (`BroLee.cs:28-107, 194-363, 391-409, 678-693`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, s| {
        let dir = ctx.player.facing;

        if !s.special_active {
            // `BroLee.Land` (`BroLee.cs:678-693`): downward ground rays + reset flags & air dashes.
            if ctx.player.grounded && !s.combo.was_grounded {
                if s.combo.attack == Some(AttackDir::Down) {
                    if !s.combo.attack_has_hit && s.combo.attack_frame < 7 {
                        let len = 18.0 + (s.combo.prev_vel_y * ctx.t).abs();
                        let from1 = ctx.pos + Vec2::new(16.5 * dir, 16.5);
                        wall_ray(
                            ctx,
                            &mut s.combo,
                            from1,
                            from1 + Vec2::new(0.0, -len),
                            LEE_COMBO.ground_damage,
                        );
                        if !s.combo.attack_has_hit {
                            let from2 = ctx.pos + Vec2::new(5.5 * dir, 16.5);
                            wall_ray(
                                ctx,
                                &mut s.combo,
                                from2,
                                from2 + Vec2::new(0.0, -len),
                                LEE_COMBO.ground_damage,
                            );
                        }
                    }
                    s.combo.attack = None;
                    s.combo.attack_frame = 0;
                    s.combo.attack_counter = 0.0;
                }
                s.combo.has_attacked = [false; 3];
                clear_airdash_active(&mut s.airdash);
                s.airdash.used = [false; 4];
            } else if ctx.player.grounded {
                if s.combo.attack.is_none() {
                    s.combo.has_attacked = [false; 3];
                }
                s.airdash.used = [false; 4];
            }

            // `BroLee.HitCeiling` (`BroLee.cs:391-409`): upward ground rays on ceiling bonk.
            if s.combo.attack == Some(AttackDir::Up)
                && s.combo.prev_vel_y > 25.0
                && ctx.player.vel.y == 0.0
                && !ctx.player.grounded
            {
                if !s.combo.attack_has_hit && s.combo.attack_frame < 7 {
                    let len = 18.0 + (s.combo.prev_vel_y * ctx.t).abs();
                    let from1 = ctx.pos + Vec2::new(16.5 * dir, 2.0);
                    wall_ray(
                        ctx,
                        &mut s.combo,
                        from1,
                        from1 + Vec2::new(0.0, len),
                        LEE_COMBO.ground_damage,
                    );
                    if !s.combo.attack_has_hit {
                        let from2 = ctx.pos + Vec2::new(4.5 * dir, 2.0);
                        wall_ray(
                            ctx,
                            &mut s.combo,
                            from2,
                            from2 + Vec2::new(0.0, len),
                            LEE_COMBO.ground_damage,
                        );
                    }
                }
                s.combo.attack = None;
                s.combo.attack_frame = 0;
                s.combo.attack_counter = 0.0;
            }
        }

        s.combo.was_grounded = ctx.player.grounded;

        run_gun(ctx, &mut s.combo, &LEE_COMBO);

        if !s.special_active
            && !ctx.player.on_ladder
            && ctx.player.wall_dir == 0
            && !ctx.player.using_special
            && ctx.input.fire_just_pressed
        {
            let dirs = held_dirs(ctx, false);
            start_firing_inner(ctx, s, dirs, false, false);
        }

        let Some(idx) = s.combo.attack.and_then(dir_index) else {
            return;
        };

        // `BroLee.RunFiring` (`BroLee.cs:204-207`): carve ground every tick while in special.
        if s.special_active {
            damage_ground_range(
                ctx.commands,
                ctx.grid,
                ctx.fb,
                ctx.pos + Vec2::new(0.0, 4.0),
                SPECIAL_GROUND_RADIUS,
                SPECIAL_GROUND_DAMAGE,
            );
        }

        // Pre-strike projectile deflection (`BroLee.cs:233-246`).
        if !s.combo.attack_has_hit && s.combo.attack_frame >= LEE_COMBO.strike[idx] - 1 {
            arm_deflect(ctx, 0.06);
        }

        let max_active = match idx {
            0 => 5, // Up: 2..=5 (`BroLee.cs:296`)
            1 => 6, // Down: 3..=6 (`BroLee.cs:331`)
            _ => 5, // Forward: 2..=5 (`BroLee.cs:254`)
        };
        if s.combo.attack_frame < LEE_COMBO.strike[idx] || s.combo.attack_frame > max_active {
            return;
        }

        let cur_dir = ctx.player.facing;
        let raw_center = ctx.pos
            + Vec2::new(
                LEE_COMBO.hit_center[idx].x * cur_dir,
                LEE_COMBO.hit_center[idx].y,
            );
        let (center, half) = unity_strike_rect(raw_center, ENEMY_HIT_RADIUS);
        let force = Vec2::new(
            LEE_COMBO.hit_force[idx].x * cur_dir,
            LEE_COMBO.hit_force[idx].y,
        );
        if !s.combo.has_hit_with_slice {
            spawn_strike(
                ctx.commands,
                dir_tag(idx),
                center,
                half,
                LEE_COMBO.enemy_damage,
                16,
                force,
            );
        }

        if !s.combo.attack_has_hit {
            arm_deflect(ctx, 0.06);
            match idx {
                0 => {
                    let from = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                    let r1 = Vec2::new(0.5 * cur_dir, 1.0).normalize() * 12.0;
                    let r2 = Vec2::new(cur_dir, 0.5).normalize() * 12.0;
                    wall_ray(ctx, &mut s.combo, from, from + r1, LEE_COMBO.ground_damage);
                    wall_ray(ctx, &mut s.combo, from, from + r2, LEE_COMBO.ground_damage);
                }
                1 => {
                    let from = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                    let r1 = Vec2::new(0.4 * cur_dir, -1.0).normalize() * 14.0;
                    let r2 = Vec2::new(0.8 * cur_dir, -0.2).normalize() * 12.0;
                    wall_ray(ctx, &mut s.combo, from, from + r1, LEE_COMBO.ground_damage);
                    wall_ray(ctx, &mut s.combo, from, from + r2, LEE_COMBO.ground_damage);
                }
                _ => {
                    let f1 = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                    let f2 = ctx.pos + Vec2::new(3.0 * cur_dir, 12.0);
                    wall_ray(
                        ctx,
                        &mut s.combo,
                        f1,
                        f1 + Vec2::new(9.0 * cur_dir, 0.0),
                        LEE_COMBO.ground_damage,
                    );
                    wall_ray(
                        ctx,
                        &mut s.combo,
                        f2,
                        f2 + Vec2::new(9.0 * cur_dir, 0.0),
                        LEE_COMBO.ground_damage,
                    );
                }
            }
        }
    });
    true
}

/// Starts BroLee's 15-hit Dragon Kick special chain (`BroLee.cs:829-849, 945-1002`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let knife_active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active);
    with_state(ctx, |ctx, s| {
        if s.special_active {
            ctx.player.using_special = true;
            return;
        }
        let ladder_trigger =
            ctx.input.special_just_pressed && ctx.player.on_ladder && ctx.player.wall_dir == 0;
        if !ctx.player.using_special && !ladder_trigger {
            return;
        }
        if knife_active || ctx.player.special_ammo == 0 {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            return;
        }
        ctx.player.on_ladder = false;
        ctx.player.using_special = true;
        ctx.player.special_thrown = false;
        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
        clear_airdash_active(&mut s.airdash);
        s.special_active = true;
        s.chain_left = SPECIAL_CHAIN_HITS;
        s.last_free_pos = ctx.pos;
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        use_special(ctx, s);
    });
    true
}

/// Starts a 4-way air dash when Melee is pressed in the air with an unused
/// direction (`BroLee.cs:109-132, 864-898`). Returns `false` on the ground or
/// when no dash is available so `update_player` falls back to the combat knife.
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, s| {
        if s.special_active {
            return true;
        }
        if ctx.player.grounded {
            return false;
        }

        let up = ctx.input.move_y > 0.1;
        let down = ctx.input.move_y < -0.1;
        let right = ctx.input.move_x > 0.1;
        let left = ctx.input.move_x < -0.1;

        if up && !s.airdash.used[0] {
            s.combo.has_attacked = [false; 3];
            s.combo.attack = None;
            s.combo.attack_frame = 0;
            s.combo.x_extra = 0.0;
            s.airdash.used[0] = true;
            s.airdash.dir = Some(AttackDir::Up);
            s.airdash.left = false;
            s.airdash.delay = 0.0;
            s.airdash.time = AIRDASH_MAX_TIME * AIRDASH_UP_TIME_MULT;
            ctx.player.vel = Vec2::new(0.0, ctx.def.jump_force * 1.5);
            ctx.player.jump_hold = 0.0;
            emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::WhitePop {
                    pos: ctx.pos + Vec2::new(0.0, 8.0),
                },
            );
            true
        } else if right && !s.airdash.used[2] {
            start_side_airdash(ctx, s, false);
            true
        } else if left && !s.airdash.used[3] {
            start_side_airdash(ctx, s, true);
            true
        } else if down && !s.airdash.used[1] {
            s.combo.has_attacked = [false; 3];
            s.combo.attack = None;
            s.combo.attack_frame = 0;
            s.combo.x_extra = 0.0;
            s.airdash.used[1] = true;
            s.airdash.dir = Some(AttackDir::Down);
            s.airdash.left = false;
            s.airdash.delay = 0.0;
            s.airdash.time = AIRDASH_MAX_TIME * AIRDASH_DOWN_TIME_MULT;
            ctx.player.vel = Vec2::new(0.0, ctx.def.jump_force * 0.8);
            ctx.player.jump_hold = 0.0;
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
            true
        } else {
            // `BroLee.PressHighFiveMelee` (`BroLee.cs:894`): do not knife while dashing.
            s.airdash.time > 0.0
        }
    })
}

fn start_side_airdash(ctx: &mut BroCtx, s: &mut BroLeeState, left: bool) {
    s.combo.has_attacked = [false; 3];
    s.combo.attack = None;
    s.combo.attack_frame = 0;
    s.combo.x_extra = 0.0;
    s.airdash.used[if left { 3 } else { 2 }] = true;
    s.airdash.dir = Some(AttackDir::Forward);
    s.airdash.left = left;
    ctx.player.facing = if left { -1.0 } else { 1.0 };
    if s.airdash.time <= 0.0 {
        ctx.player.vel = Vec2::ZERO;
        s.airdash.delay = AIRDASH_DELAY;
        s.airdash.time = AIRDASH_MAX_TIME + AIRDASH_DELAY;
    } else if s.airdash.delay <= 0.0 {
        s.airdash.time = AIRDASH_MAX_TIME;
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(0.0, 8.0),
            },
        );
    }
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(s.airdash.delay + 0.02);
    }
    ctx.player.jump_hold = 0.0;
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

/// Clears BroLee runtime state on hero death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.bro_lee = BroLeeState::default();
    }
}
