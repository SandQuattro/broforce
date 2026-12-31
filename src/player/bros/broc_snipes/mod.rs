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
//!   center `Y + 8`, half `(8, 8)` mapped to `doodads/hits.rs` `Y + 13`, `(9, 11)`)
//! - `BroctorDeath` prefab (`speed = 120`, `jumpForce = 260`, `fireRate = 0.2`,
//!   `specialAmmo = 3`, `Broc_anim` 32×32, `Broc_gun_anim` 32×32)
//!
//! Unreachable / out-of-scope original code not ported:
//! - `Map.DisturbWildLife` / `Map.HurtWildLife` (no wildlife system)
//! - `ConstrainToFragileBarriers` (no fragile barrier collider layer)
//! - `Inseminate` (`AlienFaceHugger` not present)
//! - `IsAttacking` front-melee/drill damage override (enemy attacks in this
//!   port are `EnemyBullet`, handled via `DeflectProjectiles`)
//! - Multiplayer `IsMine` / `MapController.Damage_Networked` RPCs

mod combo;
mod dash;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::brade::{HERO_FADER, fader_trail};
use crate::player::bros::{BodyLook, BroCtx, GunLook, Motion, strike_wall};
use crate::player::{Action, ActiveSpecialBuffs, BODY_SIZE, Player};
use crate::vfx::{VfxEvent, emit_vfx};

pub(crate) use combo::{
    combo_cell, combo_movement, consume_combo_hits, fire_neutral, run_combo, run_gun,
};
use dash::{start_impale_dash, tick_impale_dash};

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
pub(crate) const ENEMY_HIT_RADIUS: f32 = 13.0;
pub(crate) const GUN_X_OFFSET: f32 = 4.0;
const DASH_SPEED: f32 = 240.0;

/// Maps Unity `Map.HitUnits(range, x, y)` (`Map.cs:1596-1600`: Mook center at
/// `Y + 8`, half `(8, 8)`) onto `doodads/hits.rs` `StrikeBox` (`Y + 13`, `(9, 11)`).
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
    ctx.commands.spawn(fader_trail(
        ctx.sprites,
        cell,
        ctx.player.facing,
        ctx.pos,
        HERO_FADER,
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
    if strike_wall(ctx.grid, ctx.fb, from, to, damage) {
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
        if !tick_impale_dash(ctx, c) && ctx.input.special_just_pressed {
            start_impale_dash(ctx, c);
        }
    });
    true
}

pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    // `BrocSnipes.ChangeFrame` draws a chimney flip over the combo attacks.
    if b.rambro_knife_active || b.acrobatics.flipping {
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
    } else if player.action.is_run() {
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
