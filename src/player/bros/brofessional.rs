//! **The Brofessional (`id = 29`)** — exact 1-to-1 parity module for Leon's
//! silenced pistol primary, `MatildaTargettingWave` marking/execution special,
//! and stealth shadow-teleport + knife stab custom melee (`meleeType = 14`).
//!
//! Sources:
//! - `TheBrofessional.cs:30-34` (`Update`: `meleeDelay -= t`)
//! - `TheBrofessional.cs:36-47` (`UseFire` / `FireWeapon`: muzzle
//!   `(X + 14*dir, Y + 9.5)`, velocity `(250*dir, 0)`, `gunFrame = 3`,
//!   `CreateMuzzleFlashEffect`, silent `BulletBroHard` projectile)
//! - `TheBrofessional.cs:49-105` (`AnimateSpecial` / `PressSpecial` /
//!   `UseSpecial`: cells `(25 + clamp(FL, 0, 6), 4)` at `0.0334 s`, FL0
//!   `+0.033 s`, FL4 ceiling-clamped `MatildaTargettingWave` spawn at
//!   `(X + 5*dir, Y + 9)` then `+0.2 s`, ends FL6, `meleeFollowUp` handoff)
//! - `TheBrofessional.cs:107-155` (`PressHighFiveMelee` / `StartCustomMelee`:
//!   `meleeDelay <= 0 || grounded`, target within `(12, 12)` stabs directly,
//!   else `TeleportPhase::Out` with invulnerability and ninja smoke)
//! - `TheBrofessional.cs:157-187` (`CalculateTeleportTarget`: Up/Down vertical
//!   `(40, 96)`, else front `(160, 12)`, behind `(15, 12)`, air `(100, 24)`)
//! - `TheBrofessional.cs:189-231` (`CanTeleportTo`: rejects `>= maxSolidBlocks`
//!   solid cells between hero column and target column)
//! - `TheBrofessional.cs:233-255` (`Land` clears `meleeDelay`;
//!   `RunKnifeMeleeMovement`: gravity + `xI *= 1 - t * 25`)
//! - `TheBrofessional.cs:256-334` (`AnimateCustomMelee`: teleport out
//!   `(23 + clamp(FL, 0, 8), 6)` @ `0.025 s`, FL9 holds up to 30 frames while
//!   Melee is held with Up/Down read during first 15; wall check `CanTeleportTo(.., 4)`;
//!   teleport in `(28 - clamp(FL, 0, 6), 6)` @ `0.033 s` for 5 frames -> stab at FL2)
//! - `TheBrofessional.cs:336-377` (`AnimateKnifeMelee`: cells
//!   `(21 + clamp(FL, 0, 10), 0)`, `0.025 s` below FL4 then `0.033 s`,
//!   FL3 `+0.045 s`, hit at FL4 / air FL1, FL8 `+0.033 s`, ends FL10)
//! - `TheBrofessional.cs:342-438` (`Teleport`: 15 px behind target facing it,
//!   else in front, else on target; no-target Up `36/48/64/72` (`vy 125/160`),
//!   Down `32/48/63`, forward `32` or wall-skip `48/32`/up to wall; `meleeDelay = 0.5`)
//! - `TheBrofessional.cs:535-606` (`PerformKnifeMeleeAttack`: damage `8`, half
//!   `(24, 24)` at `(X + 8*dir, Y + 8)`, force `(200*dir, 0)`, `TryMeleeTerrain`
//!   `2` dmg; `IsInStealthMode`, `MustIgnoreHighFiveMeleePress` queues melee
//!   during special, `0.25 s` post-teleport damage immunity)
//! - `MatildaTargettingWave.cs:1-58`, `MatildaTarget.cs:1-64`
//! - Prefabs `TheBrofessional` (`fireRate = 0.27`, `originalSpecialAmmo = 3`,
//!   `maxTeleportHoldFrames = 30`, `headHeight = 15`), `BulletBroHard` (`damage = 4`,
//!   `life = 0.27`, `damageType = SilencedBullet`), `MatildaTargettingWallWave`
//!   (`maxCollumns = 16`, `maxRows = 3`, `totalExplosions = 52`, `explosionRate = 0.07`,
//!   `TargettingWaveEffect` 16×64 × 32 @ `0.011 s`), `MatildaTarget`
//!   (`assasinationTime = 1.25 ± 30%`).
//!
//! Out-of-scope original code not ported:
//! - `skinnedMookOnMyBack` / `ThrowBackMook` (`TheBrofessional.cs:117-123`, no skinned-mook carry)
//! - `KickDoors` / `Map.DamageDoodads` (`TheBrofessional.cs:537-538`, no door entities)
//! - `CanInseminate` (`TheBrofessional.cs:600-606`, no alien facehugger status)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::{
    TerrainGrid, collides_solid_centered, standing_on_solid, sweep_solid_centered,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::spawn_primary_shot;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, GUN_ANIM_STEP, Player, PlayerLife, TERRAIN_HALF,
};
use super::flame_wall::{MATILDA_WAVE, WallDir, spawn_flame_wall};
use super::{BodyLook, BroCtx, GunLook, Motion, blow_doodads, spawn_strike, strike_wall};

const FIRE_RATE: f32 = 0.27;
const MUZZLE_OFFSET_X: f32 = 14.0;
const MUZZLE_OFFSET_Y: f32 = 9.5;
const BULLET_SPEED: f32 = 250.0;

const SPECIAL_FRAME_RATE: f32 = 0.0334;
const SPECIAL_FL0_EXTRA: f32 = 0.033;
const SPECIAL_FL4_EXTRA: f32 = 0.2;
const WAVE_OFFSET_X: f32 = 5.0;
const WAVE_OFFSET_Y: f32 = 9.0;
const CEILING_MARGIN: f32 = 20.0;

const TELEPORT_OUT_RATE: f32 = 0.025;
const TELEPORT_IN_RATE: f32 = 0.033;
const MAX_TELEPORT_HOLD_FRAMES: u8 = 30;
const DIRECTION_READ_HOLD_LIMIT: u8 = 15;
const TELEPORT_MAX_SOLID: u32 = 4;
const TELEPORT_ARRIVAL_OFFSET: f32 = 15.0;
const TELEPORT_LUNGE_SPEED: f32 = 50.0;
const TELEPORT_NO_TARGET_DELAY: f32 = 0.5;
const POST_TELEPORT_INVULN: f32 = 0.25;
const HEAD_HEIGHT: f32 = 15.0;
const HALF_WIDTH: f32 = 6.0;

const STAB_FAST_RATE: f32 = 0.025;
const STAB_SLOW_RATE: f32 = 0.033;
const STAB_FL3_EXTRA: f32 = 0.045;
const STAB_FL8_EXTRA: f32 = 0.033;
const STAB_DAMAGE: i32 = 8;
const STAB_HALF: Vec2 = Vec2::new(24.0, 24.0);
const STAB_FORCE_X: f32 = 200.0;
const STAB_TERRAIN_DAMAGE: i32 = 2;

/// Active phase of Brofessional's stealth teleport melee (`TheBrofessional.cs:256-334`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TeleportPhase {
    #[default]
    None,
    Out,
    In,
}

/// Per-bro runtime state for The Brofessional (`id = 29`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrofessionalState {
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub special_frame: Option<i32>,
    pub special_counter: f32,
    pub melee_queued: bool,
    pub teleport: TeleportPhase,
    pub teleport_frame: i32,
    pub teleport_counter: f32,
    pub hold_frames: u8,
    pub target: Option<Entity>,
    pub dir: f32,
    pub stab_frame: Option<i32>,
    pub stab_counter: f32,
    pub stab_hit: bool,
    pub melee_delay: f32,
    pub pressed_up: bool,
    pub pressed_down: bool,
}

fn get_col(x: f32) -> i32 {
    ((x + TILE * 0.5) / TILE).floor() as i32
}

fn get_row(y: f32) -> i32 {
    ((y + TILE * 0.5) / TILE).floor() as i32
}

fn is_solid_world(grid: &TerrainGrid, x: f32, y: f32) -> bool {
    let col = get_col(x);
    let row = get_row(y);
    if col < 0 || row < 0 || col >= grid.width as i32 || row >= grid.height as i32 {
        return true;
    }
    grid.is_solid(col, row)
}

fn teleport_pos_clear(grid: &TerrainGrid, feet: Vec2) -> bool {
    let world = grid.world_size();
    if feet.x < TERRAIN_HALF.x
        || feet.x > world.x - TERRAIN_HALF.x
        || feet.y < 0.0
        || feet.y + TERRAIN_HALF.y * 2.0 > world.y
    {
        return false;
    }
    !collides_solid_centered(grid, feet + Vec2::new(0.0, TERRAIN_HALF.y), TERRAIN_HALF)
}

/// Returns `true` when fewer than `max_solid` solid cells stand at hero waist row
/// between `from.x` and `x` (`TheBrofessional.CanTeleportTo`, `TheBrofessional.cs:189-231`).
pub fn can_teleport_to(grid: &TerrainGrid, from: Vec2, x: f32, max_solid: u32) -> bool {
    let target_col = get_col(x);
    let mut cur_col = get_col(from.x);
    // `TestVanDammeAnim.cs:1322`: `row = (int)(Y + 12f) / 16`.
    let row = ((from.y + 12.0) / TILE).floor() as i32;
    let mut solid_count = 0u32;
    if target_col < cur_col {
        let mut steps = 0;
        while cur_col > target_col && steps < 40 {
            cur_col -= 1;
            if grid.is_solid(cur_col, row) {
                solid_count += 1;
            }
            if solid_count >= max_solid {
                return false;
            }
            steps += 1;
        }
    } else if target_col > cur_col {
        let mut steps = 0;
        while cur_col < target_col && steps < 40 {
            cur_col += 1;
            if grid.is_solid(cur_col, row) {
                solid_count += 1;
            }
            if solid_count >= max_solid {
                return false;
            }
            steps += 1;
        }
    }
    true
}

fn calculate_ceiling_height(grid: &TerrainGrid, feet: Vec2) -> f32 {
    let mut best = 1000.0_f32;
    let start_row = get_row(feet.y + 1.0).max(0);
    let max_row = get_row(feet.y + HEAD_HEIGHT + 400.0).min(grid.height as i32 - 1);
    for dx in [0.0, HALF_WIDTH, -HALF_WIDTH] {
        let col = get_col(feet.x + dx);
        if col < 0 || col >= grid.width as i32 {
            continue;
        }
        for row in start_row..=max_row {
            if grid.is_solid(col, row) {
                let bottom = row as f32 * TILE - TILE * 0.5;
                if bottom > feet.y + 1.0 && bottom < best {
                    best = bottom;
                }
                break;
            }
        }
    }
    best
}

fn find_floor_below(grid: &TerrainGrid, x: f32, y: f32, dist: f32) -> bool {
    sweep_solid_centered(
        grid,
        Vec2::new(x, y),
        Vec2::new(x, y - dist),
        Vec2::splat(1.0),
    )
}

fn raycast_wall_x(grid: &TerrainGrid, start: Vec2, dir: f32, dist: f32) -> Option<f32> {
    let steps = (dist.ceil() as i32).max(1);
    for i in 1..=steps {
        let d = (i as f32).min(dist);
        let px = start.x + dir * d;
        if is_solid_world(grid, px, start.y) {
            let col = get_col(px);
            let edge = if dir > 0.0 {
                col as f32 * TILE - TILE * 0.5
            } else {
                col as f32 * TILE + TILE * 0.5
            };
            return Some(edge);
        }
    }
    None
}

fn with_state<R>(ctx: &mut BroCtx, f: impl FnOnce(&mut BroCtx, &mut BrofessionalState) -> R) -> R {
    let mut st = ctx
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.brofessional))
        .unwrap_or_default();
    let out = f(ctx, &mut st);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brofessional = st;
    }
    out
}

fn find_nearby_mook(
    enemies: &[(Entity, Vec2)],
    x_range: f32,
    y_range: f32,
    from: Vec2,
    dir: f32,
) -> Option<(Entity, Vec2)> {
    let mut best: Option<(f32, Entity, Vec2)> = None;
    let limit = x_range.max(y_range) + 1.0;
    for &(e, feet) in enemies {
        let dx = feet.x - from.x;
        let same_side = if dir > 0.0 { dx >= 0.0 } else { dx < 0.0 };
        if dx.abs() <= x_range && same_side {
            let dy = feet.y - from.y;
            if dy.abs() <= y_range {
                let dist = dx.abs() + dy.abs();
                if dist < limit && best.is_none_or(|(b, _, _)| dist < b) {
                    best = Some((dist, e, feet));
                }
            }
        }
    }
    best.map(|(_, e, feet)| (e, feet))
}

fn find_nearby_mook_vertical(
    enemies: &[(Entity, Vec2)],
    x_range: f32,
    y_range: f32,
    from: Vec2,
    vdir: f32,
) -> Option<(Entity, Vec2)> {
    let mut best: Option<(f32, Entity, Vec2)> = None;
    let limit = x_range.max(y_range) + 1.0;
    for &(e, feet) in enemies {
        let dx = feet.x - from.x;
        if dx.abs() <= x_range {
            let dy = feet.y - from.y;
            let same_dir = if vdir > 0.0 { dy > 0.0 } else { dy < 0.0 };
            if dy.abs() <= y_range && same_dir {
                let dist = dx.abs() + dy.abs();
                if dist < limit && best.is_none_or(|(b, _, _)| dist < b) {
                    best = Some((dist, e, feet));
                }
            }
        }
    }
    best.map(|(_, e, feet)| (e, feet))
}

/// `TheBrofessional.CalculateTeleportTarget` (`TheBrofessional.cs:157-187`).
fn calculate_teleport_target(ctx: &BroCtx, st: &BrofessionalState) -> Option<(Entity, Vec2)> {
    let enemies = &ctx.fb.strikes.as_deref()?.enemies;
    let mut found = if st.pressed_up {
        find_nearby_mook_vertical(enemies, 40.0, 96.0, ctx.pos, 1.0)
    } else if st.pressed_down {
        find_nearby_mook_vertical(enemies, 40.0, 96.0, ctx.pos, -1.0)
    } else {
        None
    };
    let look_dir = if ctx.input.move_x < -0.5 {
        -1.0
    } else if ctx.input.move_x > 0.5 {
        1.0
    } else {
        ctx.player.facing
    };
    let up = ctx.input.move_y > 0.5;
    let down = ctx.input.move_y < -0.5;
    if found.is_none() && !up && !down {
        found = find_nearby_mook(enemies, 160.0, 12.0, ctx.pos, look_dir);
    }
    if found.is_none() && !up && !down {
        found = find_nearby_mook(enemies, 15.0, 12.0, ctx.pos, -look_dir);
    }
    if found.is_none() && !ctx.player.grounded {
        let probe = if ctx.player.vel.y > 20.0 {
            ctx.pos + Vec2::new(0.0, 12.0)
        } else if ctx.player.vel.y < -20.0 {
            ctx.pos - Vec2::new(0.0, 12.0)
        } else {
            ctx.pos
        };
        found = find_nearby_mook(enemies, 100.0, 24.0, probe, look_dir);
    }
    found
}

fn start_custom_melee(ctx: &mut BroCtx, st: &mut BrofessionalState) {
    if st.teleport != TeleportPhase::None || (st.stab_frame.is_some() && !st.stab_hit) {
        return;
    }
    if st.melee_delay > 0.0 && !ctx.player.grounded {
        return;
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.sprint.active = false;
    }
    st.pressed_down = ctx.input.move_y < -0.5;
    st.pressed_up = ctx.input.move_y > 0.5;
    let target = calculate_teleport_target(ctx, st);
    st.target = target.map(|(e, _)| e);

    let close_enough_to_stab = target.is_some_and(|(_, tpos)| {
        (tpos.x - ctx.pos.x).abs() <= 12.0 && (tpos.y - ctx.pos.y).abs() <= 12.0
    });
    let is_over_pig = ctx.fb.buffs.as_deref().is_some_and(|b| b.is_over_pig);
    if close_enough_to_stab || is_over_pig {
        st.stab_frame = Some(0);
        st.stab_counter = -0.05;
        st.stab_hit = false;
        ctx.player.vel = Vec2::ZERO;
    } else {
        st.teleport = TeleportPhase::Out;
        st.teleport_frame = 0;
        st.teleport_counter = 0.0;
        st.hold_frames = 0;
        st.dir = ctx.player.facing;
        st.stab_frame = None;
        st.stab_counter = 0.0;
        st.stab_hit = false;
        ctx.player.vel = Vec2::ZERO;
        if let Some(life) = ctx.life.as_deref_mut() {
            life.invuln = life.invuln.max(0.05);
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
    }
}

/// Consumes `StrikeHits`, ticks `melee_delay` and `gun_frame`, and queues melee
/// pressed while the Matilda special runs (`TheBrofessional.cs:30-34, 233-240, 578-584`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut stab_hit_now = false;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "brofessional_stab" => {
                stab_hit_now = true;
                false
            }
            "matilda_shot" | "matilda_obj" => false,
            _ => true,
        });
    }
    if stab_hit_now {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    }

    with_state(ctx, |ctx, st| {
        if stab_hit_now {
            st.stab_hit = true;
        }
        if st.melee_delay > 0.0 {
            st.melee_delay = (st.melee_delay - ctx.t).max(0.0);
        }
        if ctx.player.grounded && st.melee_delay > 0.0 {
            st.melee_delay = 0.0;
        }

        // Decay Brofessional's gun recoil frames at `GUN_ANIM_STEP`.
        if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
            }
        }

        // `TheBrofessional.MustIgnoreHighFiveMeleePress` (`TheBrofessional.cs:578-584`):
        // pressing Melee while the special animation runs queues melee right after it.
        if (st.special_frame.is_some() || ctx.player.using_special) && ctx.input.melee_just_pressed
        {
            st.melee_queued = true;
        }

        // Follow-up melee after a connected stab (`TheBrofessional.cs:126`).
        if st.stab_frame.is_some()
            && st.stab_hit
            && ctx.input.melee_just_pressed
            && st.teleport == TeleportPhase::None
        {
            start_custom_melee(ctx, st);
        }
    });
}

/// Locks standard walking/jumping/firing while teleporting or stabbing.
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.brofessional.teleport != TeleportPhase::None || b.brofessional.stab_frame.is_some()
}

/// `TheBrofessional.ApplyFallingGravity` + `RunKnifeMeleeMovement`
/// (`TheBrofessional.cs:249-255, 559-565`).
pub(crate) fn run_movement(ctx: &mut BroCtx, _run_speed: f32) -> Motion {
    let (tp, stabbing) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| (b.brofessional.teleport, b.brofessional.stab_frame.is_some()))
        .unwrap_or((TeleportPhase::None, false));

    match tp {
        TeleportPhase::Out => {
            ctx.player.vel = Vec2::ZERO;
            Motion {
                gravity: 0.0,
                max_fall: 0.0,
            }
        }
        TeleportPhase::In => {
            ctx.player.vel.x *= (1.0 - ctx.t * 25.0).max(0.0);
            Motion::default()
        }
        TeleportPhase::None if stabbing => {
            ctx.player.vel.x *= (1.0 - ctx.t * 25.0).max(0.0);
            Motion::default()
        }
        TeleportPhase::None => Motion::default(),
    }
}

/// Fires Brofessional's silenced pistol (`(X + 14*dir, Y + 9.5)`, `250*dir`,
/// `fireRate 0.27`, prefab `damage 4`, `life 0.27`, silent;
/// `TheBrofessional.cs:36-47`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let busy = ctx.fb.buffs.as_deref().is_some_and(|b| {
        b.brofessional.special_frame.is_some()
            || b.brofessional.teleport != TeleportPhase::None
            || b.brofessional.stab_frame.is_some()
    });
    let can_fire = !ctx.player.using_special && !busy;
    let fire = can_fire && ctx.input.fire_held;
    if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) {
        ctx.player.fire_counter = FIRE_RATE - GUN_ANIM_STEP;
    }
    if !fire {
        return true;
    }
    ctx.player.fire_counter += ctx.t;
    while ctx.player.fire_counter >= FIRE_RATE {
        ctx.player.fire_counter -= FIRE_RATE;
        let dir = ctx.player.facing;
        ctx.player.gun_frame = 3;
        ctx.player.gun_counter = 0.0;
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.brofessional.gun_frame = 3;
            b.brofessional.gun_counter = 0.0;
        }
        let muzzle = ctx.pos + Vec2::new(dir * MUZZLE_OFFSET_X, MUZZLE_OFFSET_Y);
        let vel = Vec2::new(dir * BULLET_SPEED, 0.0);
        // Silent `BulletBroHard` (`DamageType.SilencedBullet`): does not alert Mooks.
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
    }
    true
}

/// Steps Brofessional's `MatildaTargettingWave` special (`TheBrofessional.cs:49-105`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, st| {
        if st.special_frame.is_none() {
            if !ctx.player.using_special {
                return true;
            }
            if ctx.player.special_ammo == 0
                || st.teleport != TeleportPhase::None
                || st.stab_frame.is_some()
            {
                ctx.player.using_special = false;
                ctx.player.special_thrown = false;
                return true;
            }
            st.special_frame = Some(0);
            st.special_counter = -SPECIAL_FL0_EXTRA;
        }

        let mut finished = false;
        if let Some(mut fl) = st.special_frame {
            st.special_counter += ctx.t;
            while st.special_counter >= SPECIAL_FRAME_RATE {
                st.special_counter -= SPECIAL_FRAME_RATE;
                fl += 1;
                if fl == 4 {
                    if ctx.player.special_ammo > 0 {
                        let ceiling_h = calculate_ceiling_height(ctx.grid, ctx.pos);
                        let ground_h = ctx.pos.y;
                        let mut spawn_y = ctx.pos.y + WAVE_OFFSET_Y;
                        if ceiling_h - CEILING_MARGIN >= ground_h + WAVE_OFFSET_Y
                            && ceiling_h - CEILING_MARGIN < spawn_y
                        {
                            spawn_y = ceiling_h - CEILING_MARGIN;
                        }
                        ctx.player.special_ammo -= 1;
                        let dir = ctx.player.facing;
                        let origin = Vec2::new(ctx.pos.x + dir * WAVE_OFFSET_X, spawn_y);
                        let wall_dir = if ctx.input.move_x > 0.5 {
                            WallDir::Right
                        } else if ctx.input.move_x < -0.5 {
                            WallDir::Left
                        } else if dir > 0.0 {
                            WallDir::Right
                        } else {
                            WallDir::Left
                        };
                        spawn_flame_wall(ctx.commands, &MATILDA_WAVE, origin, wall_dir);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::TargetLock);
                    }
                    st.special_counter -= SPECIAL_FL4_EXTRA;
                }
                if fl >= 6 {
                    st.special_frame = None;
                    st.special_counter = 0.0;
                    finished = true;
                    break;
                }
                st.special_frame = Some(fl);
            }
        }

        if finished {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            ctx.player.frame = 0;
            ctx.player.frame_counter = 0.0;
            if st.melee_queued {
                st.melee_queued = false;
                start_custom_melee(ctx, st);
            }
        }
        true
    })
}

/// Starts Brofessional's stealth teleport melee (`TheBrofessional.cs:107-155`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, st| {
        start_custom_melee(ctx, st);
        true
    })
}

fn execute_teleport(ctx: &mut BroCtx, st: &mut BrofessionalState, target_pos: Option<Vec2>) {
    let world_w = ctx.grid.world_size().x;
    if let Some(tpos) = target_pos {
        let mut tdir = if st.dir < 0.0 { -1.0 } else { 1.0 };
        if (st.pressed_down || st.pressed_up) && (tpos.y - ctx.pos.y).abs() > 8.0 {
            tdir = (tpos.y - ctx.pos.y).signum();
            if is_solid_world(
                ctx.grid,
                tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET,
                tpos.y + 2.0,
            ) {
                tdir = -tdir;
            }
            if is_solid_world(
                ctx.grid,
                tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET,
                tpos.y + 2.0,
            ) {
                tdir = 0.0;
            }
        } else {
            let ray_dist = (ctx.pos.x - tpos.x).abs() + HALF_WIDTH + TELEPORT_ARRIVAL_OFFSET;
            let wall_between = raycast_wall_x(
                ctx.grid,
                Vec2::new(ctx.pos.x, ctx.pos.y + HEAD_HEIGHT - 2.0),
                tdir,
                ray_dist,
            )
            .is_some();
            if wall_between {
                if !is_solid_world(
                    ctx.grid,
                    tpos.x - tdir * TELEPORT_ARRIVAL_OFFSET,
                    tpos.y + 2.0,
                ) {
                    tdir = -tdir;
                } else if !is_solid_world(
                    ctx.grid,
                    tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET,
                    tpos.y + 2.0,
                ) {
                    tdir = 0.0;
                }
            } else if !find_floor_below(
                ctx.grid,
                tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET,
                tpos.y + 2.0,
                8.0,
            ) {
                if find_floor_below(
                    ctx.grid,
                    tpos.x - tdir * TELEPORT_ARRIVAL_OFFSET,
                    tpos.y + 2.0,
                    8.0,
                ) {
                    tdir = -tdir;
                } else {
                    tdir = 0.0;
                }
            }
        }

        // Guaranteed non-solid arrival: behind -> in front -> on target -> stay put.
        let primary = Vec2::new(
            (tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET)
                .clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
            tpos.y,
        );
        let alt = Vec2::new(
            (tpos.x - tdir * TELEPORT_ARRIVAL_OFFSET)
                .clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
            tpos.y,
        );
        let on_target = Vec2::new(
            tpos.x.clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
            tpos.y,
        );

        let dest = if teleport_pos_clear(ctx.grid, primary) {
            primary
        } else if tdir != 0.0 && teleport_pos_clear(ctx.grid, alt) {
            tdir = -tdir;
            alt
        } else if teleport_pos_clear(ctx.grid, on_target) {
            tdir = 0.0;
            on_target
        } else {
            ctx.pos
        };
        ctx.pos = dest;
        st.dir = tdir;
        ctx.player.vel.x = -tdir * TELEPORT_LUNGE_SPEED;
        if tdir != 0.0 {
            ctx.player.facing = -tdir;
        }
    } else {
        let tdir = if st.dir < 0.0 { -1.0 } else { 1.0 };
        let mut moved = false;
        if st.pressed_up {
            for &(dy, vy) in &[(36.0, 125.0), (48.0, 125.0), (64.0, 160.0), (72.0, 160.0)] {
                let cand = Vec2::new(ctx.pos.x, ctx.pos.y + dy);
                if !is_solid_world(ctx.grid, cand.x, cand.y) && teleport_pos_clear(ctx.grid, cand) {
                    ctx.pos = cand;
                    ctx.player.vel.y = vy;
                    ctx.player.grounded = false;
                    moved = true;
                    break;
                }
            }
        }
        if !moved && st.pressed_down {
            for &dy in &[32.0, 48.0, 63.0] {
                let cand = Vec2::new(ctx.pos.x, ctx.pos.y - dy);
                if !is_solid_world(ctx.grid, cand.x, cand.y) && teleport_pos_clear(ctx.grid, cand) {
                    ctx.pos = cand;
                    ctx.player.grounded = false;
                    moved = true;
                    break;
                }
            }
        }
        if !moved {
            let hit_head = raycast_wall_x(
                ctx.grid,
                Vec2::new(ctx.pos.x, ctx.pos.y + HEAD_HEIGHT - 2.0),
                tdir,
                32.0 + HALF_WIDTH,
            );
            let hit_feet = raycast_wall_x(
                ctx.grid,
                Vec2::new(ctx.pos.x, ctx.pos.y + 2.0),
                tdir,
                32.0 + HALF_WIDTH,
            );
            let wall_hit = match (hit_head, hit_feet) {
                (Some(a), Some(b)) => Some(if tdir > 0.0 { a.min(b) } else { a.max(b) }),
                (a, b) => a.or(b),
            };
            if let Some(hit_x) = wall_hit {
                let cand_48 = Vec2::new(
                    (ctx.pos.x + tdir * 48.0).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                    ctx.pos.y,
                );
                let cand_32 = Vec2::new(
                    (ctx.pos.x + tdir * 32.0).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                    ctx.pos.y,
                );
                let cand_wall = Vec2::new(
                    (hit_x - tdir * HALF_WIDTH).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                    ctx.pos.y,
                );
                if !is_solid_world(ctx.grid, cand_48.x, cand_48.y + 2.0)
                    && teleport_pos_clear(ctx.grid, cand_48)
                {
                    ctx.pos = cand_48;
                } else if !is_solid_world(ctx.grid, cand_32.x, cand_32.y + 2.0)
                    && teleport_pos_clear(ctx.grid, cand_32)
                {
                    ctx.pos = cand_32;
                } else if teleport_pos_clear(ctx.grid, cand_wall) {
                    ctx.pos = cand_wall;
                }
            } else {
                let cand_32 = Vec2::new(
                    (ctx.pos.x + tdir * 32.0).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                    ctx.pos.y,
                );
                if teleport_pos_clear(ctx.grid, cand_32) {
                    ctx.pos = cand_32;
                }
            }
        }
        ctx.player.vel.x = 0.0;
    }

    ctx.player.grounded =
        standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x) && ctx.player.vel.y <= 0.0;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(POST_TELEPORT_INVULN);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::WhitePop {
            pos: ctx.pos + Vec2::new(0.0, 9.0),
        },
    );
}

fn perform_knife_melee(
    ctx: &mut BroCtx,
    st: &mut BrofessionalState,
    try_terrain: bool,
    play_miss: bool,
) {
    let dir = ctx.player.facing;
    blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);
    spawn_strike(
        ctx.commands,
        "brofessional_stab",
        ctx.pos + Vec2::new(dir * 8.0, 8.0),
        STAB_HALF,
        STAB_DAMAGE,
        1,
        Vec2::new(dir * STAB_FORCE_X, 0.0),
    );
    if play_miss {
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
    if try_terrain {
        let from = ctx.pos + Vec2::new(-dir * 4.0, 4.0);
        let to = ctx.pos + Vec2::new(dir * 12.0, 4.0);
        if strike_wall(ctx.grid, ctx.fb, from, to, STAB_TERRAIN_DAMAGE) {
            st.stab_hit = true;
        }
    }
}

/// Steps Brofessional's teleport-out, teleport-in, and knife stab phases
/// (`TheBrofessional.cs:256-377`).
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    with_state(ctx, |ctx, st| match st.teleport {
        TeleportPhase::Out => {
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(0.05);
            }
            st.teleport_counter += ctx.t;
            while st.teleport_counter >= TELEPORT_OUT_RATE {
                st.teleport_counter -= TELEPORT_OUT_RATE;
                st.teleport_frame += 1;
                if st.teleport_frame == 9 && ctx.input.melee_held {
                    st.hold_frames = st.hold_frames.saturating_add(1);
                    if st.hold_frames < MAX_TELEPORT_HOLD_FRAMES {
                        st.teleport_frame -= 1;
                        ctx.player.vel = Vec2::ZERO;
                        if st.hold_frames < DIRECTION_READ_HOLD_LIMIT {
                            st.pressed_up = ctx.input.move_y > 0.5;
                            st.pressed_down = ctx.input.move_y < -0.5;
                        }
                        continue;
                    }
                }
                if st.teleport_frame >= 9 {
                    ctx.player.vel = Vec2::ZERO;
                    ctx.player.jump_hold = 0.0;

                    let mut target_pos = st.target.and_then(|te| {
                        ctx.fb
                            .strikes
                            .as_deref()
                            .and_then(|sh| sh.enemies.iter().find(|&&(e, _)| e == te))
                            .map(|&(_, p)| p)
                    });
                    if target_pos.is_none() {
                        st.target = None;
                    }
                    if let Some(tpos) = target_pos
                        && (tpos.y - ctx.pos.y).abs() < 20.0
                        && !can_teleport_to(ctx.grid, ctx.pos, tpos.x, TELEPORT_MAX_SOLID)
                    {
                        st.target = None;
                        target_pos = None;
                    }
                    if target_pos.is_none() {
                        st.melee_delay = TELEPORT_NO_TARGET_DELAY;
                    }
                    execute_teleport(ctx, st, target_pos);
                    st.teleport = TeleportPhase::In;
                    st.teleport_frame = 1;
                    st.teleport_counter = 0.0;
                    break;
                }
            }
        }
        TeleportPhase::In => {
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(0.05);
            }
            st.teleport_counter += ctx.t;
            while st.teleport_counter >= TELEPORT_IN_RATE {
                st.teleport_counter -= TELEPORT_IN_RATE;
                st.teleport_frame += 1;
                if st.teleport_frame >= 5 {
                    st.teleport = TeleportPhase::None;
                    st.teleport_frame = 0;
                    st.teleport_counter = 0.0;
                    if st.target.take().is_some() {
                        if st.dir != 0.0 {
                            ctx.player.facing = -st.dir;
                        }
                        st.stab_frame = Some(2);
                        st.stab_counter = 0.0;
                        st.stab_hit = false;
                        ctx.player.vel.x = -st.dir * TELEPORT_LUNGE_SPEED;
                        if !ctx.player.grounded {
                            perform_knife_melee(ctx, st, false, false);
                        }
                    }
                    break;
                }
            }
        }
        TeleportPhase::None => {
            if let Some(mut fl) = st.stab_frame {
                st.stab_counter += ctx.t;
                loop {
                    let rate = if fl < 4 {
                        STAB_FAST_RATE
                    } else {
                        STAB_SLOW_RATE
                    };
                    if st.stab_counter < rate {
                        break;
                    }
                    st.stab_counter -= rate;
                    fl += 1;
                    if fl == 3 {
                        st.stab_counter -= STAB_FL3_EXTRA;
                    }
                    let hit_fl = if ctx.player.grounded { 4 } else { 1 };
                    if fl == hit_fl {
                        perform_knife_melee(ctx, st, true, true);
                    } else if fl > hit_fl && !st.stab_hit {
                        perform_knife_melee(ctx, st, false, false);
                    }
                    if fl == 8 {
                        st.stab_counter -= STAB_FL8_EXTRA;
                    }
                    if fl >= 10 {
                        st.stab_frame = None;
                        st.stab_counter = 0.0;
                        st.stab_hit = false;
                        return;
                    }
                }
                st.stab_frame = Some(fl);
            }
        }
    });
}

/// Body sprite override for teleport out/in, knife stab, and Matilda special
/// (`TheBrofessional.cs:54, 293, 326, 339`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    let st = &b.brofessional;
    match st.teleport {
        TeleportPhase::Out => Some(BodyLook {
            sheet: None,
            cell: ((23 + st.teleport_frame.clamp(0, 8)) as usize, 6),
        }),
        TeleportPhase::In => Some(BodyLook {
            sheet: None,
            cell: ((28 - st.teleport_frame.clamp(0, 6)) as usize, 6),
        }),
        TeleportPhase::None => {
            if let Some(fl) = st.stab_frame {
                Some(BodyLook {
                    sheet: None,
                    cell: ((21 + fl.clamp(0, 10)) as usize, 0),
                })
            } else {
                st.special_frame.map(|fl| BodyLook {
                    sheet: None,
                    cell: ((25 + fl.clamp(0, 6)) as usize, 4),
                })
            }
        }
    }
}

/// Gun sprite override: hidden during special, teleport, and stab melee (C5;
/// `TheBrofessional.cs:51, 258, 303, 338`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.brofessional;
    let hidden = player.using_special
        || st.special_frame.is_some()
        || st.teleport != TeleportPhase::None
        || st.stab_frame.is_some()
        || player.on_ladder
        || player.wall_dir != 0;
    let cell = if st.gun_frame > 0 {
        (st.gun_frame.clamp(0, 7) as usize, 0)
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

/// Clears teleport/melee/special state on death (`TheBrofessional.cs:567-571`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brofessional = BrofessionalState::default();
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
}

/// Cancels lethal hits while invulnerable during teleport (`TheBrofessional.cs:260, 587`).
pub(crate) fn intercept_death(b: &ActiveSpecialBuffs, life: &mut PlayerLife) -> bool {
    if b.brofessional.teleport != TeleportPhase::None {
        life.dead = false;
        life.hit_applied = false;
        life.invuln = life.invuln.max(0.05);
        return true;
    }
    false
}
