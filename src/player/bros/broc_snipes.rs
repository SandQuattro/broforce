//! **BrocSnipes family core + Broctor Death (`id = 45`)** — exact 1-to-1 parity
//! module for the directional sword-combo family (`BrocSnipes`, shared with
//! `TheBrode` and `BroLee`) and Broctor Death's impale dash special.
//!
//! Sources:
//! - `BrocSnipes.cs:20-52` (default fields: `enemySwordDamage = 5`, strike
//!   frames `2 / 3 / 3`, `sliceVolume = 0.7`, `wallHitVolume = 0.3`)
//! - `BrocSnipes.cs:70-185` (`UseFire`, `FireWeapon`, `FireWeaponGround`,
//!   `SwingSwordGround`, `SwingSwordEnemies`: neutral gun frame `6`, ground
//!   damage `2`, enemy damage `5`, enemy radius `13`, ground radius `5`,
//!   force `(420*dir, 360)`, wall rays `19 px` at `Y+12` and `Y+17`, shake
//!   `0.15`, `MakeEffects` spark/puff)
//! - `BrocSnipes.cs:190-314` (`RunFiring`: active frames Forward `3..=5`, Up
//!   `2..=5`, Down `3..=6`; hit centres `(+7,+7)`, `(+6,+12)`, `(+6,+4)` with
//!   radius `13`; forces `(420*dir, 160)`, `(80*dir, 1100)`, `(120*dir, 100)`;
//!   wall rays; resetting the other two `hasAttacked` flags on enemy hit)
//! - `BrocSnipes.cs:332-439` (`StartFiring`, `ClearCurrentAttackVariables`,
//!   `IsOverLadder`: directional priority Up -> Down -> Left -> Right ->
//!   Neutral, directional ground damage `5`, `queued` press before `strike + 1`,
//!   start velocities, ladder exclusion during directional attacks)
//! - `BrocSnipes.cs:441-485, 806-834` (`RunMovement`, `ChangeFrame`,
//!   `UseSpecial`: impale dash `-1` ammo, cooldown `0.55 s`, `0.5 s` at
//!   `(240*dir, 0)` with locked Y, `0.3 s` invulnerability, `16 px` deflect,
//!   every `0.0333 s` ground damage `3` radius `8` at `(X + 16*dir, Y + 7)`,
//!   impale first unit within `16 px` of `(X + 24*dir, Y + 4)` carried at
//!   `(X + 8*dir, Y)`, cells `(23 + FL % 2, 0)`, gun cell `(11, 0)`; dash end
//!   unimpales for `5` damage with `vy` in `250..500`, shake `0.6`, hero
//!   `vy = jump_force`, `vx = 0`, chimney flip from `FL11`)
//! - `BrocSnipes.cs:493-670, 737-782` (`AnimateAttackUpwards/Downwards/Forwards`,
//!   `Land`, `StopAirDashing`, `CanAddXSpeed`, `StopBrocAttack`, `HitCeiling`,
//!   `ApplyFallingGravity`: cells `(FL, 6)`, `(23+FL, 7)`, `(24+FL, 5)`; end
//!   frames `10 / 9 / 8` or `6` when queued; gravity multipliers `0.5` Up
//!   from strike, `0.3` Down before strike, `0.0` Forward through strike)
//! - `BrocSnipes.cs:842-953` (`MakeEffects`, sounds, `DeflectProjectiles`
//!   radius `10` at `(X + 6*dir, Y + 6)`, `RunGun` step `0.0334 s` with
//!   `+0.5/s` deflect recharge capped at `0.45`, `SetGunPosition` `+4 px`)
//! - `TestVanDammeAnim.cs:3892-3903, 4592-4595` (`AnimateChimneyFlip`: cell
//!   `(22 - chimneyFlipFrames, 6)` at `0.033 s`, gun hidden)
//! - `Map.cs:1596-1600, 2201-2224` (`HitUnits` / `GetFirstUnit`: Unity Mook
//!   center `Y + 8`, half `(8, 8)` mapped to `doodads.rs` `Y + 13`, `(9, 11)`)
//! - `BroctorDeath` prefab (`speed = 120`, `jumpForce = 260`, `fireRate = 0.2`,
//!   `specialAmmo = 3`, `Broc_anim` 32×32, `Broc_gun_anim` 32×32)
//!
//! Unreachable / out-of-scope original code not ported:
//! - `Map.DisturbWildLife` / `Map.HurtWildLife` (no wildlife system)
//! - `ConstrainToFragileBarriers` (no fragile barrier collider layer)
//! - `attachedToZipline` / `AnimateZipline` (no zipline entities)
//! - `Inseminate` (`AlienFaceHugger` not present)
//! - `IsAttacking` front-melee/drill damage override (enemy attacks in this
//!   port are `EnemyBullet`, handled via `DeflectProjectiles`)
//! - Multiplayer `IsMine` / `MapController.Damage_Networked` RPCs

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::terrain::move_and_collide;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::frame_rect;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Player, SPRITE_OFFSET_Y, TERRAIN_HALF, Z_PLAYER,
};
use super::brade::BradeAfterimage;
use super::{BodyLook, BroCtx, GunLook, Motion, damage_ground_range, spawn_strike, strike_wall};

/// Directional combo attack mode (`BrocSnipes.cs:25-33`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackDir {
    Neutral,
    Up,
    Down,
    Forward,
}

/// Runtime state for `BrocSnipes` impale dash special + post-dash chimney flip
/// (`BrocSnipes.cs:45-53, 441-485, 806-834`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DashState {
    pub active: bool,
    pub time: f32,
    pub tick: f32,
    pub lock_y: f32,
    pub target: Option<Entity>,
    pub cooldown: f32,
    pub flip_frame: Option<i32>,
}

/// Shared combo + dash runtime state for the `BrocSnipes` family (`id = 45`,
/// and subclasses `TheBrode` / `BroLee`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrocCombo {
    pub attack: Option<AttackDir>,
    pub attack_frame: i32,
    pub attack_counter: f32,
    pub has_attacked: [bool; 3],
    pub queued: bool,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub x_extra: f32,
    pub sprite_row: u8,
    pub pause: f32,
    pub dash: DashState,
    pub attack_has_hit: bool,
    pub has_hit_with_slice: bool,
    pub has_hit_with_wall: bool,
    pub has_played_attack_hit_sound: bool,
    pub deflect_energy: f32,
    pub deflect_counter: f32,
    pub was_grounded: bool,
    pub prev_vel_y: f32,
    pub flip_counter: f32,
    pub dash_frame: i32,
    pub dash_frame_counter: f32,
}

/// Per-bro runtime state for Broctor Death (`id = 45`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrocSnipesState {
    pub combo: BrocCombo,
}

/// Parameter table shared across the `BrocSnipes` combo family.
/// All 3-element arrays follow the order `[Up, Down, Forward]`.
#[derive(Debug, Clone, Copy)]
pub struct ComboParams {
    pub neutral_start: i32,
    pub neutral_step: f32,
    pub strike: [i32; 3],
    pub step: [f32; 3],
    pub end: [i32; 3],
    pub cells: [(usize, usize); 3],
    pub forward_extra: f32,
    pub hit_center: [Vec2; 3],
    pub hit_force: [Vec2; 3],
    pub ground_damage: i32,
    pub enemy_damage: i32,
}

/// Exact `BrocSnipes` (`id = 45`) combo constants (`BrocSnipes.cs:23-39, 70-112, 209-637`).
pub(crate) const BROC_COMBO: ComboParams = ComboParams {
    neutral_start: 6,
    neutral_step: 0.0334,
    strike: [2, 3, 3],
    step: [0.045, 0.045, 0.045],
    end: [10, 9, 8],
    cells: [(0, 6), (23, 7), (24, 5)],
    forward_extra: 90.0,
    hit_center: [
        Vec2::new(6.0, 12.0),
        Vec2::new(6.0, 4.0),
        Vec2::new(7.0, 7.0),
    ],
    hit_force: [
        Vec2::new(80.0, 1100.0),
        Vec2::new(120.0, 100.0),
        Vec2::new(420.0, 160.0),
    ],
    ground_damage: 5,
    enemy_damage: 5,
};

pub(crate) const UP_PRE_STRIKE_STEP: f32 = 0.0667;
const NEUTRAL_GROUND_DAMAGE: i32 = 2;
const NEUTRAL_HIT_CENTER: Vec2 = Vec2::new(10.0, 6.5);
const NEUTRAL_FORCE: Vec2 = Vec2::new(420.0, 360.0);
pub(crate) const ENEMY_HIT_RADIUS: f32 = 13.0;
const GROUND_HIT_RADIUS: f32 = 5.0;
const DEFLECT_MAX_ENERGY: f32 = 0.45;
const DEFLECT_RECHARGE_RATE: f32 = 0.5;
pub(crate) const GUN_X_OFFSET: f32 = 4.0;

const DASH_DURATION: f32 = 0.5;
const DASH_COOLDOWN: f32 = 0.55;
const DASH_SPEED: f32 = 240.0;
const DASH_INVULN: f32 = 0.3;
const DASH_TICK_STEP: f32 = 0.0333;
const DASH_FRAME_RATE: f32 = 0.025;
const DASH_GROUND_DAMAGE: i32 = 3;
const DASH_GROUND_RADIUS: f32 = 8.0;
const DASH_IMPALE_RADIUS: f32 = 16.0;
const DASH_UNIMPALE_DAMAGE: i32 = 5;
const CHIMNEY_FLIP_START: i32 = 11;
const CHIMNEY_FLIP_STEP: f32 = 0.033;

/// Maps Unity `Map.HitUnits(range, x, y)` (`Map.cs:1596-1600`: Mook center at
/// `Y + 8`, half `(8, 8)`) onto `doodads.rs` `StrikeBox` (`Y + 13`, `(9, 11)`).
pub(crate) fn unity_strike_rect(center: Vec2, radius: f32) -> (Vec2, Vec2) {
    (
        Vec2::new(center.x, center.y + 5.0),
        Vec2::new((radius - 1.0).max(1.0), (radius - 3.0).max(1.0)),
    )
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
        0 => "broc_up",
        1 => "broc_down",
        _ => "broc_fwd",
    }
}

fn spawn_fader_trail(ctx: &mut BroCtx, c: &BrocCombo, p: &ComboParams) {
    // `TheBrode.CreateFaderTrailInstance` (`TheBrode.cs:109-115`): only spawns
    // fader trails while `usingSpecial` is active.
    if ctx.def.id == 24 && !ctx.player.using_special {
        return;
    }
    let cell = combo_cell(c, p).unwrap_or((0, 0));
    ctx.commands.spawn((
        BradeAfterimage {
            timer: 0.14,
            max_time: 0.14,
        },
        Sprite {
            image: ctx.sprites.body.clone(),
            rect: Some(frame_rect(cell.0, cell.1)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            color: Color::srgba(0.75, 0.85, 1.0, 0.45),
            flip_x: ctx.player.facing < 0.0,
            ..default()
        },
        Transform::from_xyz(ctx.pos.x, ctx.pos.y + SPRITE_OFFSET_Y, Z_PLAYER - 0.5),
    ));
}

pub(crate) fn clear_hit_flags(c: &mut BrocCombo) {
    c.attack_has_hit = false;
    c.has_hit_with_slice = false;
    c.has_hit_with_wall = false;
}

pub(crate) fn arm_deflect(ctx: &mut BroCtx, duration: f32) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.deflect_timer = b.deflect_timer.max(duration);
    }
}

pub(crate) fn wall_ray(
    ctx: &mut BroCtx,
    c: &mut BrocCombo,
    from: Vec2,
    to: Vec2,
    damage: i32,
) -> bool {
    if strike_wall(ctx.commands, ctx.grid, ctx.fb, from, to, damage) {
        if !c.has_hit_with_wall {
            if let Some(sh) = ctx.fb.shake.as_deref_mut() {
                sh.add(0.15);
            }
            emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: to });
        }
        c.has_hit_with_wall = true;
        c.attack_has_hit = true;
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        true
    } else {
        false
    }
}

fn swing_neutral_strike(ctx: &mut BroCtx, p: &ComboParams, radius: f32) {
    let dir = ctx.player.facing;
    let raw_center = ctx.pos + Vec2::new(NEUTRAL_HIT_CENTER.x * dir, NEUTRAL_HIT_CENTER.y);
    let (center, half) = unity_strike_rect(raw_center, radius);
    spawn_strike(
        ctx.commands,
        "broc_neutral",
        center,
        half,
        p.enemy_damage,
        16,
        Vec2::new(NEUTRAL_FORCE.x * dir, NEUTRAL_FORCE.y),
    );
}

pub(crate) fn fire_neutral(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    let dir = ctx.player.facing;
    clear_hit_flags(c);
    c.attack = Some(AttackDir::Neutral);
    c.has_played_attack_hit_sound = false;
    c.gun_frame = p.neutral_start;
    c.gun_counter = 0.0;
    c.deflect_counter = c.deflect_energy;
    c.deflect_energy = 0.0;
    arm_deflect(ctx, c.deflect_counter.max(0.06));
    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);

    // `BrocSnipes.FireWeapon` (`BrocSnipes.cs:96-112`): dual 19 px horizontal
    // wall rays from `(X - 2*dir, Y + 12.0)` and `(X - 2*dir, Y + 17.0)`.
    let hit_wall = [12.0_f32, 17.0].into_iter().any(|y_off| {
        let from = ctx.pos + Vec2::new(-2.0 * dir, y_off);
        let to = from + Vec2::new(19.0 * dir, 0.0);
        strike_wall(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            from,
            to,
            NEUTRAL_GROUND_DAMAGE,
        )
    });
    if hit_wall {
        if !c.has_hit_with_wall
            && let Some(sh) = ctx.fb.shake.as_deref_mut()
        {
            sh.add(0.15);
        }
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(12.0 * dir, 12.0),
            },
        );
        c.has_hit_with_wall = true;
        c.attack_has_hit = true;
        swing_neutral_strike(ctx, p, GROUND_HIT_RADIUS);
    } else {
        c.has_hit_with_wall = false;
        swing_neutral_strike(ctx, p, ENEMY_HIT_RADIUS);
    }
}

fn stop_attack(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    c.attack = None;
    c.attack_frame = 0;
    c.attack_counter = 0.0;
    c.x_extra = 0.0;
    ctx.player.using_special = false;
    if ctx.player.grounded {
        c.has_attacked = [false; 3];
    }
    if c.queued {
        c.queued = false;
        start_firing(ctx, c, p);
    }
}

fn start_firing(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    c.queued = false;
    c.has_played_attack_hit_sound = false;
    c.has_hit_with_wall = false;
    c.has_hit_with_slice = false;
    if ctx.player.grounded {
        c.has_attacked = [false; 3];
    }

    // Queue follow-up if Fire is pressed before `strike + 1` (`BrocSnipes.cs:346-349`).
    if let Some(active_dir) = c.attack
        && let Some(idx) = dir_index(active_dir)
        && c.attack_frame < p.strike[idx] + 1
    {
        c.queued = true;
        return;
    }

    let up = ctx.input.move_y > 0.1;
    let down = ctx.input.move_y < -0.1;
    let left = ctx.input.move_x < -0.1;
    let right = ctx.input.move_x > 0.1;

    if up && !c.has_attacked[0] {
        ctx.player.on_ladder = false;
        c.attack = Some(AttackDir::Up);
        c.attack_frame = 0;
        c.attack_counter = 0.0;
        c.x_extra = 0.0;
        c.has_attacked[0] = true;
        if ctx.player.vel.y > 50.0 {
            ctx.player.vel.y = 50.0;
        }
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(c);
    } else if down && !c.has_attacked[1] {
        ctx.player.on_ladder = false;
        ctx.player.grounded = false;
        ctx.player.ducking = false;
        c.attack = Some(AttackDir::Down);
        c.attack_frame = 0;
        c.attack_counter = 0.0;
        c.x_extra = 0.0;
        c.has_attacked[1] = true;
        ctx.player.vel.y = 150.0;
        ctx.player.vel.x = ctx.player.facing * 80.0;
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(c);
    } else if (left || right) && !c.has_attacked[2] {
        let sign = if left { -1.0 } else { 1.0 };
        ctx.player.facing = sign;
        ctx.player.on_ladder = false;
        c.attack = Some(AttackDir::Forward);
        c.attack_frame = 0;
        c.attack_counter = 0.0;
        c.has_attacked[2] = true;
        c.x_extra = sign * p.forward_extra;
        ctx.player.vel.y = 0.0;
        ctx.player.jump_hold = 0.0;
        clear_hit_flags(c);
        spawn_fader_trail(ctx, c, p);
    } else {
        fire_neutral(ctx, c, p);
    }
}

fn step_attack_frames(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    if c.pause > 0.0 {
        c.pause = (c.pause - ctx.t).max(0.0);
        return;
    }

    // Advance post-dash chimney flip (`TestVanDammeAnim.cs:3892-3903, 4592`).
    if c.dash.flip_frame.is_some() {
        c.flip_counter += ctx.t;
        while c.flip_counter >= CHIMNEY_FLIP_STEP {
            c.flip_counter -= CHIMNEY_FLIP_STEP;
            let Some(ff) = c.dash.flip_frame else {
                break;
            };
            let next = ff - 1;
            if next <= 0 {
                c.dash.flip_frame = None;
                break;
            }
            c.dash.flip_frame = Some(next);
        }
    }

    if c.attack.and_then(dir_index).is_none() {
        return;
    }

    c.attack_counter += ctx.t;
    while let Some(cur_idx) = c.attack.and_then(dir_index) {
        let rate = if cur_idx == 0 && c.attack_frame < p.strike[0] {
            UP_PRE_STRIKE_STEP
        } else if cur_idx == 2 && c.attack_frame < p.strike[2] {
            // Pre-strike forward cadence stays `0.045 s` even when a subclass
            // overrides post-strike forward cadence (`TheBrode.cs:178-194`).
            BROC_COMBO.step[2]
        } else {
            p.step[cur_idx]
        };
        if c.attack_counter < rate {
            break;
        }
        c.attack_counter -= rate;
        c.attack_frame += 1;

        match cur_idx {
            0 => {
                // `AnimateAttackUpwards` (`BrocSnipes.cs:493-533`).
                if c.attack_frame == p.strike[0] {
                    ctx.player.vel.x = ctx.player.facing * 50.0;
                    ctx.player.vel.y = 240.0;
                    ctx.player.grounded = false;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if c.attack_frame < p.strike[0] + 2 {
                    spawn_fader_trail(ctx, c, p);
                }
                if c.queued && c.attack_frame == p.strike[0] + 1 {
                    c.queued = false;
                    start_firing(ctx, c, p);
                    break;
                }
                if c.attack_frame >= p.end[0] || (c.attack_frame == 6 && c.queued) {
                    stop_attack(ctx, c, p);
                    break;
                }
            }
            1 => {
                // `AnimateAttackDownwards` (`BrocSnipes.cs:559-592`).
                if c.attack_frame < p.strike[1] + 2 {
                    spawn_fader_trail(ctx, c, p);
                }
                if c.queued && c.attack_frame == p.strike[1] + 1 {
                    c.queued = false;
                    start_firing(ctx, c, p);
                    break;
                }
                if c.attack_frame == p.strike[1] {
                    ctx.player.vel.y = -250.0;
                    ctx.player.vel.x = ctx.player.facing * 60.0;
                    ctx.player.grounded = false;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if c.attack_frame >= p.end[1] || (c.attack_frame == 6 && c.queued) {
                    stop_attack(ctx, c, p);
                    break;
                }
            }
            _ => {
                // `AnimateAttackForwards` (`BrocSnipes.cs:594-637`).
                if c.attack_frame < p.strike[2] + 1 {
                    spawn_fader_trail(ctx, c, p);
                }
                if c.attack_frame == p.strike[2] {
                    let dir = ctx.player.facing;
                    let from = ctx.pos + Vec2::new(9.0 * dir, 6.0);
                    let to = from + Vec2::new(8.0 * dir, 0.0);
                    wall_ray(ctx, c, from, to, p.ground_damage);
                    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
                }
                if c.attack_frame == p.strike[2] + 1 {
                    c.x_extra = 0.0;
                    if c.queued {
                        c.queued = false;
                        start_firing(ctx, c, p);
                        break;
                    }
                }
                if c.attack_frame >= p.end[2] || (c.attack_frame == 6 && c.queued) {
                    stop_attack(ctx, c, p);
                    break;
                }
            }
        }
    }
}

pub(crate) fn run_gun(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    if c.dash.active {
        return;
    }
    c.deflect_energy = (c.deflect_energy + ctx.t * DEFLECT_RECHARGE_RATE).min(DEFLECT_MAX_ENERGY);
    c.deflect_counter = (c.deflect_counter - ctx.t).max(0.0);
    if ctx.player.wall_dir != 0 || c.gun_frame <= 0 {
        return;
    }
    if c.deflect_counter > 0.0 {
        arm_deflect(ctx, 0.06);
    }
    c.gun_counter += ctx.t;
    if c.gun_counter <= p.neutral_step {
        return;
    }
    c.gun_counter -= p.neutral_step;
    c.gun_frame = (c.gun_frame - 1).max(0);
    if c.gun_frame == 0 && c.attack == Some(AttackDir::Neutral) {
        c.attack = None;
    }

    if !c.has_played_attack_hit_sound {
        if c.has_hit_with_slice {
            emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
            c.has_played_attack_hit_sound = true;
        } else if c.has_hit_with_wall {
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
            c.has_played_attack_hit_sound = true;
        }
    }
    if c.gun_frame >= 3 && !c.has_hit_with_slice {
        let radius = if c.has_hit_with_wall {
            GROUND_HIT_RADIUS
        } else {
            ENEMY_HIT_RADIUS
        };
        swing_neutral_strike(ctx, p, radius);
    }
}

/// Runs `BrocSnipes` neutral gun tick, landing/ceiling hooks, Fire input, and
/// active directional hit frames (`BrocSnipes.cs:190-430, 535-557, 737-753, 893-948`).
pub(crate) fn run_combo(ctx: &mut BroCtx, c: &mut BrocCombo, p: &ComboParams) {
    let dir = ctx.player.facing;

    // `Land` (`BrocSnipes.cs:535-557`): downward ground rays + reset `has_attacked`.
    if ctx.player.grounded && !c.was_grounded {
        if c.attack == Some(AttackDir::Down) {
            if !c.attack_has_hit && c.attack_frame < 7 {
                let len = 18.0 + (c.prev_vel_y * ctx.t).abs();
                let from1 = ctx.pos + Vec2::new(16.5 * dir, 16.5);
                wall_ray(ctx, c, from1, from1 + Vec2::new(0.0, -len), p.ground_damage);
                if !c.attack_has_hit {
                    let from2 = ctx.pos + Vec2::new(5.5 * dir, 16.5);
                    wall_ray(ctx, c, from2, from2 + Vec2::new(0.0, -len), p.ground_damage);
                }
            }
            c.attack = None;
            c.attack_frame = 0;
            c.attack_counter = 0.0;
        }
        c.has_attacked = [false; 3];
        c.dash.flip_frame = None;
    } else if ctx.player.grounded && c.attack.is_none() {
        c.has_attacked = [false; 3];
    }

    // `HitCeiling` (`BrocSnipes.cs:737-753`): upward ground rays on ceiling bonk
    // (`update.rs:948` zeroes `vel.y` from a large positive `prev_vel_y`).
    if c.attack == Some(AttackDir::Up)
        && c.prev_vel_y > 25.0
        && ctx.player.vel.y == 0.0
        && !ctx.player.grounded
    {
        if !c.attack_has_hit && c.attack_frame < 7 {
            let len = 18.0 + (c.prev_vel_y * ctx.t).abs();
            let from1 = ctx.pos + Vec2::new(16.5 * dir, 2.0);
            wall_ray(ctx, c, from1, from1 + Vec2::new(0.0, len), p.ground_damage);
            if !c.attack_has_hit {
                let from2 = ctx.pos + Vec2::new(4.5 * dir, 2.0);
                wall_ray(ctx, c, from2, from2 + Vec2::new(0.0, len), p.ground_damage);
            }
        }
        c.attack = None;
        c.attack_frame = 0;
        c.attack_counter = 0.0;
    }

    c.was_grounded = ctx.player.grounded;

    run_gun(ctx, c, p);

    if c.dash.active {
        return;
    }

    if !ctx.player.on_ladder
        && ctx.player.wall_dir == 0
        && !ctx.player.using_special
        && ctx.input.fire_just_pressed
    {
        start_firing(ctx, c, p);
    }

    let Some(active_dir) = c.attack else {
        return;
    };
    let Some(idx) = dir_index(active_dir) else {
        return;
    };

    // Pre-strike projectile deflection (`BrocSnipes.cs:195-208`).
    if !c.attack_has_hit && c.attack_frame >= p.strike[idx] - 1 {
        arm_deflect(ctx, 0.06);
    }

    let max_active = match idx {
        0 => 5, // Up: 2..=5 (`BrocSnipes.cs:234`)
        1 => 6, // Down: 3..=6 (`BrocSnipes.cs:260`)
        _ => 5, // Forward: 3..=5 (`BrocSnipes.cs:209`)
    };
    if c.attack_frame < p.strike[idx] || c.attack_frame > max_active {
        return;
    }

    let cur_dir = ctx.player.facing;
    let raw_center = ctx.pos + Vec2::new(p.hit_center[idx].x * cur_dir, p.hit_center[idx].y);
    let (center, half) = unity_strike_rect(raw_center, ENEMY_HIT_RADIUS);
    let force = Vec2::new(p.hit_force[idx].x * cur_dir, p.hit_force[idx].y);
    if !c.has_hit_with_slice {
        spawn_strike(
            ctx.commands,
            dir_tag(idx),
            center,
            half,
            p.enemy_damage,
            16,
            force,
        );
    }

    if !c.attack_has_hit {
        arm_deflect(ctx, 0.06);
        match idx {
            0 => {
                // Up wall rays: (0.5*dir, 1) and (1*dir, 0.5), 12 px (`BrocSnipes.cs:254-255`).
                let from = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                let r1 = Vec2::new(0.5 * cur_dir, 1.0).normalize() * 12.0;
                let r2 = Vec2::new(cur_dir, 0.5).normalize() * 12.0;
                wall_ray(ctx, c, from, from + r1, p.ground_damage);
                wall_ray(ctx, c, from, from + r2, p.ground_damage);
            }
            1 => {
                // Down wall rays: (0.4*dir, -1) 14 px, (0.8*dir, -0.2) 12 px (`BrocSnipes.cs:280-281`).
                let from = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                let r1 = Vec2::new(0.4 * cur_dir, -1.0).normalize() * 14.0;
                let r2 = Vec2::new(0.8 * cur_dir, -0.2).normalize() * 12.0;
                wall_ray(ctx, c, from, from + r1, p.ground_damage);
                wall_ray(ctx, c, from, from + r2, p.ground_damage);
            }
            _ => {
                // Forward wall rays: 9 px at +6 and +12 (`BrocSnipes.cs:229-230`).
                let f1 = ctx.pos + Vec2::new(3.0 * cur_dir, 6.0);
                let f2 = ctx.pos + Vec2::new(3.0 * cur_dir, 12.0);
                wall_ray(
                    ctx,
                    c,
                    f1,
                    f1 + Vec2::new(9.0 * cur_dir, 0.0),
                    p.ground_damage,
                );
                wall_ray(
                    ctx,
                    c,
                    f2,
                    f2 + Vec2::new(9.0 * cur_dir, 0.0),
                    p.ground_damage,
                );
            }
        }
    }
}

/// Applies `BrocSnipes` attack-frame progression, `xIAttackExtra`, dash velocity
/// lock, and directional gravity multipliers (`BrocSnipes.cs:441-485, 639-782`).
pub(crate) fn combo_movement(
    ctx: &mut BroCtx,
    c: &mut BrocCombo,
    p: &ComboParams,
    run_speed: f32,
) -> Motion {
    c.prev_vel_y = ctx.player.vel.y;

    if c.dash.active {
        let dir = ctx.player.facing;
        ctx.player.vel = Vec2::new(DASH_SPEED * dir, 0.0);
        ctx.pos.y = c.dash.lock_y;
        ctx.player.grounded = false;
        ctx.player.ducking = false;
        ctx.player.wall_dir = 0;
        ctx.player.on_ladder = false;
        return Motion {
            gravity: 0.0,
            max_fall: 1.0,
        };
    }

    // Advance directional attack frames & chimney flip before `move_and_collide`,
    // matching Unity's `ChangeFrame` -> `RunMovement` -> `RunFiring` order.
    step_attack_frames(ctx, c, p);

    let Some(active_dir) = c.attack else {
        return Motion::default();
    };
    let Some(idx) = dir_index(active_dir) else {
        return Motion::default();
    };

    ctx.player.on_ladder = false;

    match idx {
        0 => {
            if c.attack_frame >= p.strike[0] {
                Motion {
                    gravity: 0.5,
                    max_fall: 1.0,
                }
            } else {
                Motion::default()
            }
        }
        1 => {
            if c.attack_frame < p.strike[1] {
                Motion {
                    gravity: 0.3,
                    max_fall: 1.0,
                }
            } else {
                Motion::default()
            }
        }
        _ => {
            if c.x_extra.abs() > 0.0 {
                let (moved, _, _) = move_and_collide(
                    ctx.grid,
                    ctx.pos,
                    TERRAIN_HALF,
                    Vec2::new(c.x_extra * ctx.t, 0.0),
                );
                ctx.pos.x = moved.x;
            }
            if c.attack_frame > 4 {
                let cap = run_speed * 0.5;
                ctx.player.vel.x = ctx.player.vel.x.clamp(-cap, cap);
            }
            if c.attack_frame <= p.strike[2] {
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
}

/// Returns the active body sprite cell `(col, row)` for dash, post-dash chimney
/// flip, or directional combo attack (`BrocSnipes.cs:482, 531, 590, 635`).
pub(crate) fn combo_cell(c: &BrocCombo, p: &ComboParams) -> Option<(usize, usize)> {
    if c.dash.active {
        return Some((23 + (c.dash_frame.max(0) as usize % 2), 0));
    }
    if let Some(ff) = c.dash.flip_frame {
        let col = (22 - ff).clamp(0, 31) as usize;
        return Some((col, 6));
    }
    let idx = dir_index(c.attack?)?;
    let (base_col, base_row) = p.cells[idx];
    let row = if c.sprite_row != 0 {
        c.sprite_row as usize
    } else {
        base_row
    };
    let col = (base_col + c.attack_frame.max(0) as usize).min(31);
    Some((col, row))
}

/// Starts `BrocSnipes.UseSpecial` impale dash (`BrocSnipes.cs:806-834`).
pub(crate) fn start_impale_dash(ctx: &mut BroCtx, c: &mut BrocCombo) -> bool {
    if c.dash.active || c.dash.cooldown > 0.0 || ctx.player.special_ammo == 0 {
        ctx.player.using_special = false;
        return false;
    }
    clear_hit_flags(c);
    c.attack = None;
    c.attack_frame = 0;
    c.attack_counter = 0.0;
    c.x_extra = 0.0;
    c.queued = false;
    c.has_attacked = [false; 3];
    ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
    ctx.player.using_special = false;
    ctx.player.grounded = false;
    ctx.player.ducking = false;
    ctx.player.wall_dir = 0;
    ctx.player.on_ladder = false;
    c.dash = DashState {
        active: true,
        time: DASH_DURATION,
        tick: 0.0,
        lock_y: ctx.pos.y,
        target: None,
        cooldown: DASH_COOLDOWN,
        flip_frame: None,
    };
    c.dash_frame = 0;
    c.dash_frame_counter = 0.0;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(DASH_INVULN);
    }
    arm_deflect(ctx, DASH_DURATION);
    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    true
}

/// Steps `BrocSnipes` impale dash cooldown, terrain carving, first-unit impale
/// carry, and dash-end unimpale + chimney flip (`BrocSnipes.cs:428-484`).
pub(crate) fn tick_impale_dash(ctx: &mut BroCtx, c: &mut BrocCombo) -> bool {
    if c.dash.cooldown > 0.0 {
        c.dash.cooldown = (c.dash.cooldown - ctx.t).max(0.0);
    }
    if !c.dash.active {
        return false;
    }

    let dir = ctx.player.facing;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(DASH_INVULN);
    }
    ctx.pos.y = c.dash.lock_y;
    ctx.player.vel = Vec2::new(DASH_SPEED * dir, 0.0);
    arm_deflect(ctx, 0.06);

    c.dash_frame_counter += ctx.t;
    while c.dash_frame_counter >= DASH_FRAME_RATE {
        c.dash_frame_counter -= DASH_FRAME_RATE;
        c.dash_frame += 1;
    }

    c.dash.time -= ctx.t;
    c.dash.tick += ctx.t;
    while c.dash.tick >= DASH_TICK_STEP {
        c.dash.tick -= DASH_TICK_STEP;
        damage_ground_range(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(16.0 * dir, 7.0),
            DASH_GROUND_RADIUS,
            DASH_GROUND_DAMAGE,
        );
        if c.dash.target.is_none()
            && let Some(sh) = ctx.fb.strikes.as_deref()
        {
            let probe = ctx.pos + Vec2::new(24.0 * dir, 4.0);
            if let Some(&(enemy, _)) = sh
                .enemies
                .iter()
                .find(|&&(_, feet)| feet.distance(probe) <= DASH_IMPALE_RADIUS)
            {
                c.dash.target = Some(enemy);
            }
        }
        spawn_fader_trail(ctx, c, &BROC_COMBO);
    }

    if let Some(target) = c.dash.target {
        let carry_x = ctx.pos.x + dir * 8.0;
        let carry_y = ctx.pos.y + SPRITE_OFFSET_Y;
        ctx.commands.queue(move |world: &mut World| {
            let gun_entity = if let Ok(mut e) = world.get_entity_mut(target) {
                let gun = if let Some(mut mook) = e.get_mut::<crate::doodads::Mook>() {
                    if !mook.alive {
                        return;
                    }
                    mook.vel = Vec2::ZERO;
                    mook.stun = mook.stun.max(0.15);
                    mook.grounded = false;
                    Some(mook.gun)
                } else {
                    None
                };
                if let Some(mut tf) = e.get_mut::<Transform>() {
                    tf.translation.x = carry_x;
                    tf.translation.y = carry_y;
                }
                gun
            } else {
                None
            };
            if let Some(ge) = gun_entity
                && let Ok(mut gtf) = world.get_entity_mut(ge)
                && let Some(mut tf) = gtf.get_mut::<Transform>()
            {
                tf.translation.x = carry_x;
                tf.translation.y = carry_y;
            }
        });
    }

    if c.dash.time <= 0.0 {
        c.dash.active = false;
        c.gun_frame = 0;
        if c.dash.target.take().is_some() {
            *ctx.rng = ctx.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let frac = ((*ctx.rng >> 16) as f32) / 65_535.0;
            let unimpale_vy = 250.0 + frac * 250.0;
            spawn_strike(
                ctx.commands,
                "broc_dash_unimpale",
                ctx.pos + Vec2::new(8.0 * dir, 13.0),
                Vec2::splat(16.0),
                DASH_UNIMPALE_DAMAGE,
                1,
                Vec2::new(dir * 24.0, unimpale_vy),
            );
            if let Some(sh) = ctx.fb.shake.as_deref_mut() {
                sh.add(0.6);
            }
            emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        }
        ctx.player.vel.y = ctx.def.jump_force;
        ctx.player.vel.x = 0.0;
        ctx.player.grounded = false;
        c.dash.flip_frame = Some(CHIMNEY_FLIP_START);
        c.flip_counter = 0.0;
    }

    true
}

fn with_combo<R>(ctx: &mut BroCtx, f: impl FnOnce(&mut BroCtx, &mut BrocCombo) -> R) -> R {
    let mut combo = ctx
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.broc_snipes.combo))
        .unwrap_or_default();
    let out = f(ctx, &mut combo);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broc_snipes.combo = combo;
    }
    out
}

/// Consumes `StrikeHits` for shared `BrocSnipes` neutral/directional combo
/// strikes and plays hit SFX / screen shake (`BrocSnipes.cs:156-185, 209-282`).
pub(crate) fn consume_combo_hits(ctx: &mut BroCtx, c: &mut BrocCombo) {
    let mut hit_neutral = false;
    let mut hit_dir: Option<usize> = None;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "broc_neutral" => {
                hit_neutral = true;
                false
            }
            "broc_up" => {
                hit_dir = Some(0);
                false
            }
            "broc_down" => {
                hit_dir = Some(1);
                false
            }
            "broc_fwd" => {
                hit_dir = Some(2);
                false
            }
            "broc_dash_unimpale" => false,
            _ => true,
        });
    }

    let mut do_shake = false;
    let mut do_slice_sfx = false;
    if hit_neutral {
        if !c.has_hit_with_slice {
            do_shake = true;
        }
        c.has_hit_with_slice = true;
        c.attack_has_hit = true;
        if !c.has_played_attack_hit_sound {
            c.has_played_attack_hit_sound = true;
            do_slice_sfx = true;
        }
    }
    if let Some(idx) = hit_dir {
        if !c.has_hit_with_slice {
            do_slice_sfx = true;
        }
        c.has_hit_with_slice = true;
        c.attack_has_hit = true;
        for (j, flag) in c.has_attacked.iter_mut().enumerate() {
            if j != idx {
                *flag = false;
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

/// Consumes `StrikeHits` for Broctor Death's neutral/directional/dash strikes
/// and cancels any active directional combo if knife melee starts.
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.rambro_knife_active
    {
        let c = &mut b.broc_snipes.combo;
        c.attack = None;
        c.attack_frame = 0;
        c.attack_counter = 0.0;
        c.x_extra = 0.0;
    }
    with_combo(ctx, consume_combo_hits);
}

pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.broc_snipes.combo.dash.active
}

pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    with_combo(ctx, |ctx, c| combo_movement(ctx, c, &BROC_COMBO, run_speed))
}

pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    with_combo(ctx, |ctx, c| run_combo(ctx, c, &BROC_COMBO));
    true
}

pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    with_combo(ctx, |ctx, c| {
        if !tick_impale_dash(ctx, c)
            && ctx.input.special_just_pressed
            && !ctx.player.on_ladder
            && ctx.player.wall_dir == 0
        {
            start_impale_dash(ctx, c);
        }
    });
    true
}

pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.rambro_knife_active {
        return None;
    }
    combo_cell(&b.broc_snipes.combo, &BROC_COMBO).map(|cell| BodyLook { sheet: None, cell })
}

pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let c = &b.broc_snipes.combo;
    let base_offset = Vec2::new(GUN_X_OFFSET, 0.0);
    if b.rambro_knife_active
        || player.on_ladder
        || player.wall_dir != 0
        || player.using_special
        || c.dash.flip_frame.is_some()
        || matches!(
            c.attack,
            Some(AttackDir::Up | AttackDir::Down | AttackDir::Forward)
        )
    {
        return GunLook {
            sheet: None,
            cell: (0, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: base_offset,
            hidden: true,
        };
    }

    if c.dash.active {
        // `BrocSnipes.RunGun` (`BrocSnipes.cs:895`): `SetLowerLeftPixel(352f, 32f)` -> `(11, 0)`.
        return GunLook {
            sheet: None,
            cell: (11, 0),
            size: Vec2::splat(BODY_SIZE),
            offset: base_offset,
            hidden: false,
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
        offset: base_offset,
        hidden: false,
    }
}

pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broc_snipes.combo = BrocCombo::default();
    }
}
