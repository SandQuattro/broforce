//! **Xebro (`id = 35`)** — exact 1-to-1 parity module for Xebro's 48×48 sword
//! swing with 32 px wall rays and sweep frames, acrobatic flip attack (with
//! mid-flip slash, 0.7× gravity, 0.5 s invulnerability, and 0.2 s landing
//! chain window), shared `DEFAULT_PUNCH` melee that switches to flip while the
//! Chakram is out, and the ricocheting returning Chakram special.
//!
//! Sources:
//! - `Xebro.cs:40-59` (`WallDrag`: clears `_hasFlipped`, cancels melee, blocks
//!   wall-drag while `gunFrame > 0`)
//! - `Xebro.cs:62-75, 588-599` (`OnDisable`, `Death`: destroys active Chakram)
//! - `Xebro.cs:130-140` (`UseFire`: `gunFrame = 8`, resets hit flags)
//! - `Xebro.cs:142-212` (`PressHighFiveMelee`, `StartFiring`: Fire + direction
//!   starts flip attack when not ducking and no wall within 24 px and
//!   `gunFrame <= 4`; mid-flip Fire strikes for 5 dmg, radius 19 at
//!   `(X + 5*dir, Y - 5)`, force `(220*dir, 260)`)
//! - `Xebro.cs:214-248` (`AttackWithNormalSword`, `RunFiring`, `IsAttacking`,
//!   `CanStartNewMelee`, `IsLockedInMelee`)
//! - `Xebro.cs:250-303` (`StartCustomMelee`, `Land`, `RunCustomMeleeMovement`,
//!   `HitCeiling`: grounded start FL3 -> FL9 launch `vy = 160 * 1.2`, speed
//!   `1.33×`; airborne start FL2 `vy = 160`; `invulnerableTime = 0.5 s`)
//! - `Xebro.cs:304-392` (`AnimateCustomMelee`, `CancelMelee`: cells
//!   `(19 + FL % 12, 10)` at `0.025 s`, 0.2 s landing chain window within
//!   34 px of ground)
//! - `Xebro.cs:432-496` (`MakeEffects`, sounds, `UseSpecial`, `ThrowChakram`,
//!   `CatchChakram`: spawn at `(X + 6.5*dir, Y + 6.5)`, dir `(dir, -1)`
//!   normalised, switches melee to flip while out, catch restores +1 ammo)
//! - `Xebro.cs:497-666` (`RunGun`: step `0.04 s`, sound at 6, grounded freeze
//!   at 5, `DealSwordDamage` at 4 with 32 px rays, deflect + `SwingSwordGround`
//!   + `SwingSwordEnemies` below 4; `SetGunPosition` `(+5, +4)`, `SetGunSprite`)
//! - `Xebro.cs:678-688` (`ApplyFallingGravity`: `0.7×` gravity while flipping)
//! - `Chakram.cs:105-458` (`Update`, `Fire`, `RunProjectile`, `HitUnits`,
//!   `Bounce`, `Richochet`, `TryReturnFromOffScreen`, `RunChakramCatch`,
//!   `RunLife`: never expires, accelerates 140 -> 200 at 400 px/s², returns
//!   after 6 bounces or unit hit, off-screen return after 1.5 s, catchable
//!   after >1 bounce or while returning within `|dx| < 9, |dy| < 14` of
//!   `Y + 10`, panics enemies within 32 px)
//! - `Xebro` prefab (`speed = 110`, `_jumpForce = 260`,
//!   `originalSpecialAmmo = 1`, `groundSwordDamage = 4`,
//!   `enemySwordDamage = 5`, `horizontalKnockForce = 120`,
//!   `verticalKnockForce = 150`, `flipJumpYI = 160`, `flipGravityM = 0.7`,
//!   `wallInFrontAttackDistance = 24`, `gunSprite` 48×48 at local `(+5, +4)`)
//! - `Chakram` prefab (`startingSpeed = 140`, `maxSpeed = 200`,
//!   `acceleration = 400`, `returningTargettingSpeed = 3`, `spinSpeed = -2000`,
//!   `damage = 6`, `projectileSize = 5`, `bouncesToReturn = 6`,
//!   `maxTargetsToKillToReturn = 6`, `offScreenReturnDelay = 1.5`,
//!   `causePanic = 1`, `panicRadius = 32`)
//! - `MapController.cs:88` (`DamageGround` uses `OverlapSphere` radius
//!   `range * 0.5f`, so Xebro's `range = 6` extra ground sweep uses radius 3)

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::hearing::{Whisper, emit_whisper};
use crate::terrain::{
    TerrainGrid, standing_on_one_way_platform, standing_on_solid, sweep_hit_solid_cell,
    sweep_solid_centered,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::{Action, ActiveSpecialBuffs, Bullet, Player, TERRAIN_HALF, Z_BULLET};
use super::punch;
use super::{
    BodyLook, BroCtx, GunLook, Motion, ShotOutcome, blow_doodads, damage_ground, spawn_strike,
    strike_wall,
};

const GUN_SIZE: Vec2 = Vec2::splat(48.0);
const GUN_OFFSET: Vec2 = Vec2::new(5.0, 4.0);
const GUN_STEP: f32 = 0.04;

const GROUND_SWORD_DAMAGE: i32 = 4;
const ENEMY_SWORD_DAMAGE: i32 = 5;
const HORIZONTAL_KNOCK_FORCE: f32 = 120.0;
const VERTICAL_KNOCK_FORCE: f32 = 150.0;
const SWORD_RAY_LEN: f32 = 32.0;

const WALL_IN_FRONT_ATTACK_DIST: f32 = 24.0;
const FLIP_JUMP_VY: f32 = 160.0;
const FLIP_GRAVITY_M: f32 = 0.7;
const FLIP_INVULN: f32 = 0.5;
const FLIP_CHAIN_WINDOW: f32 = 0.2;
const FLIP_FRAME_RATE: f32 = 0.025;
const FLIP_WINDUP_FAST_RATE: f32 = 0.022;
const FLIP_WINDUP_SLOW_RATE: f32 = 0.033;

const CHAKRAM_START_SPEED: f32 = 140.0;
const CHAKRAM_MAX_SPEED: f32 = 200.0;
const CHAKRAM_ACCEL: f32 = 400.0;
const CHAKRAM_RETURN_TURN_SPEED: f32 = 3.0;
const CHAKRAM_SPIN_DEG_PER_SEC: f32 = -2000.0;
const CHAKRAM_DAMAGE: i32 = 6;
const CHAKRAM_SIZE: f32 = 5.0;
const CHAKRAM_HALF: Vec2 = Vec2::splat(2.5);
const CHAKRAM_BOUNCES_TO_RETURN: u8 = 6;
const CHAKRAM_OFFSCREEN_DELAY: f32 = 1.5;
const CHAKRAM_PIERCE_POOL: i32 = 10_000;
/// Panic radius around an active visible Chakram (`Chakram` prefab `panicRadius = 32`).
pub(crate) const CHAKRAM_PANIC_RADIUS: f32 = 32.0;
pub(crate) const CHAKRAM_PANIC_TIME: f32 = 0.1;

/// Per-bro runtime state for Xebro (`id = 35`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct XebroState {
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub flipping: bool,
    pub flip_frame: i32,
    pub flip_counter: f32,
    pub chakram_out: bool,
    pub chakram_caught: bool,
    /// True during both the grounded flip windup (`FL3..=8`) and airborne flip.
    pub flip_melee: bool,
    /// `Xebro._hasFlipped` (`Xebro.cs:34, 258`): prevents double airborne launch.
    pub has_flipped: bool,
    /// Remaining countdown (seconds) of the `0.2 s` landing flip-chain window
    /// (`Xebro._lastXebroFlipAttackPressTime`, `Xebro.cs:149, 323`).
    pub flip_press_window: f32,
    pub has_hit_with_slice: bool,
    pub has_hit_with_wall: bool,
    pub has_played_attack_hit_sound: bool,
    pub was_grounded: bool,
    pub prev_vel_y: f32,
    pub flip_speed_mult: f32,
}

/// Per-shot component for Xebro's Chakram (`Chakram.cs`).
#[derive(Component, Debug, Clone, Copy)]
pub struct ChakramState {
    pub dir: Vec2,
    pub speed: f32,
    pub bounces: u8,
    pub returning: bool,
    pub hidden_for: f32,
    pub last_pierce: i32,
    pub returning_from_offscreen: bool,
    pub can_be_caught: bool,
    pub spin_angle: f32,
    pub bloodiness: u8,
    pub bounce_fx_cooldown: f32,
    pub played_return_swoosh: bool,
}

/// Consumes `StrikeHits` for sword/flip hits, ticks the 0.2 s flip-chain
/// window, and applies caught-Chakram ammo restoration (`Xebro.cs:492-496`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut sliced = false;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "xebro_sword" => {
                sliced = true;
                false
            }
            "xebro_flip" => false,
            _ => true,
        });
    }

    let mut play_slice_sfx = false;
    let mut do_shake = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let x = &mut b.xebro;
        if x.flip_press_window > 0.0 {
            x.flip_press_window = (x.flip_press_window - ctx.t).max(0.0);
        }
        if x.chakram_caught {
            x.chakram_caught = false;
            x.chakram_out = false;
            ctx.player.special_ammo = ctx.player.special_ammo.saturating_add(1);
        }
        if sliced {
            if !x.has_hit_with_slice {
                do_shake = true;
            }
            x.has_hit_with_slice = true;
            if !x.has_played_attack_hit_sound {
                x.has_played_attack_hit_sound = true;
                play_slice_sfx = true;
            }
        }
    }

    if play_slice_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
    if do_shake && let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(0.15);
    }
}

/// Applies punch movement or flip-attack air lerp & 0.7× gravity
/// (`Xebro.cs:40-59, 288-302, 678-688`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let (punch_active, flip_melee, flipping, gun_frame) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.punch.active,
                b.xebro.flip_melee,
                b.xebro.flipping,
                b.xebro.gun_frame,
            )
        })
        .unwrap_or((false, false, false, 0));

    // `Xebro.WallDrag` (`Xebro.cs:54-57`): ignore wall drag while swinging sword.
    if gun_frame > 0 {
        ctx.player.wall_dir = 0;
    }

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.xebro.prev_vel_y = ctx.player.vel.y;
    }

    if punch_active {
        punch::punch_movement(ctx, run_speed);
        return Motion::default();
    }

    if flip_melee {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            let x = &mut b.xebro;
            if !ctx.player.grounded {
                let mult = if x.flip_speed_mult > 0.0 {
                    x.flip_speed_mult
                } else {
                    1.25
                };
                let target_vx = (ctx.def.speed * mult) * 1.26 * ctx.player.facing;
                let k = (ctx.t * 15.0).clamp(0.0, 1.0);
                ctx.player.vel.x += (target_vx - ctx.player.vel.x) * k;
                x.flip_speed_mult = 1.25;
            } else {
                x.flip_speed_mult = 1.0;
                if x.flip_frame <= 2 {
                    ctx.player.vel = Vec2::ZERO;
                }
            }
        }
        if flipping {
            return Motion {
                gravity: FLIP_GRAVITY_M,
                max_fall: 1.0,
            };
        }
    }

    Motion::default()
}

/// Runs `Xebro.RunGun` and `Xebro.StartFiring` (`Xebro.cs:130-232, 497-666`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    run_gun(ctx);

    if !ctx.player.using_special && ctx.input.fire_just_pressed {
        start_firing(ctx);
    }

    true
}

fn is_wall_in_front_of_head(grid: &TerrainGrid, pos: Vec2, dir: f32, dist: f32) -> bool {
    let from = pos + Vec2::new(0.0, 17.0);
    let to = from + Vec2::new(dir * dist, 0.0);
    sweep_hit_solid_cell(grid, from, to, Vec2::splat(1.0)).is_some()
}

fn is_ground_below_at_x(ctx: &BroCtx, x_offset: f32) -> bool {
    let probe = Vec2::new(ctx.pos.x + x_offset, ctx.pos.y);
    if standing_on_solid(ctx.grid, probe, 0.5) {
        return true;
    }
    let plats = ctx
        .fb
        .platforms
        .as_deref()
        .map(|p| p.0.as_slice())
        .unwrap_or(&[]);
    standing_on_one_way_platform(plats, probe, 0.5, false).is_some()
        || ctx.grid.standing_on_ladder_top(probe, 0.5, false)
}

fn is_near_ground(ctx: &BroCtx, max_offset: f32) -> bool {
    if ctx.player.grounded {
        return true;
    }
    let from = ctx.pos;
    let to = ctx.pos - Vec2::new(0.0, max_offset);
    if sweep_hit_solid_cell(ctx.grid, from, to, Vec2::new(TERRAIN_HALF.x, 0.5)).is_some() {
        return true;
    }
    let plats = ctx
        .fb
        .platforms
        .as_deref()
        .map(|p| p.0.as_slice())
        .unwrap_or(&[]);
    plats.iter().any(|p| {
        ctx.pos.x + TERRAIN_HALF.x > p.min_x
            && ctx.pos.x - TERRAIN_HALF.x < p.max_x
            && ctx.pos.y >= p.top - 1.0
            && ctx.pos.y - max_offset <= p.top
    })
}

fn cancel_melee(b: &mut ActiveSpecialBuffs) {
    punch::cancel_punch(b);
    b.xebro.flip_melee = false;
    b.xebro.flipping = false;
    b.xebro.flip_frame = 0;
    b.xebro.flip_counter = 0.0;
    b.xebro.flip_speed_mult = 1.0;
}

/// `Xebro.StartFiring` (`Xebro.cs:147-212`).
fn start_firing(ctx: &mut BroCtx) {
    let moving_horiz = ctx.input.move_x.abs() > 0.1;
    let dir = ctx.player.facing;
    let push_dir = if ctx.input.move_x > 0.1 {
        1
    } else if ctx.input.move_x < -0.1 {
        -1
    } else {
        0
    };
    let touching_wall = push_dir != 0 && ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, push_dir);

    let (doing_melee, flipping, gun_frame) = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        b.xebro.flip_press_window = FLIP_CHAIN_WINDOW;
        (
            b.punch.active || b.xebro.flip_melee,
            b.xebro.flipping,
            b.xebro.gun_frame,
        )
    };

    if !doing_melee || !moving_horiz {
        if doing_melee && let Some(b) = ctx.fb.buffs.as_deref_mut() {
            cancel_melee(b);
        }
        if gun_frame <= 4 {
            let can_flip = moving_horiz
                && !ctx.player.on_ladder
                && ctx.player.wall_dir == 0
                && !touching_wall
                && !ctx.player.ducking
                && !is_wall_in_front_of_head(ctx.grid, ctx.pos, dir, WALL_IN_FRONT_ATTACK_DIST);
            if can_flip {
                start_flip_attack(ctx);
            } else {
                attack_with_normal_sword(ctx);
            }
        }
    } else {
        if !flipping {
            return;
        }
        if touching_wall || ctx.player.on_ladder {
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                cancel_melee(b);
            }
            attack_with_normal_sword(ctx);
            return;
        }
        // Mid-flip Fire strike (`Xebro.cs:195-204`).
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(dir * 10.0, 8.0),
            },
        );
        spawn_strike(
            ctx.commands,
            "xebro_flip",
            ctx.pos + Vec2::new(dir * 5.0, -5.0),
            Vec2::splat(19.0),
            5,
            16,
            Vec2::new(dir * 220.0, 260.0),
        );
        if let Some(b) = ctx.fb.buffs.as_deref_mut()
            && b.xebro.flip_frame > 24
        {
            b.xebro.flip_frame -= 12;
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
}

/// `Xebro.AttackWithNormalSword` + `UseFire` (`Xebro.cs:130-140, 214-224`).
fn attack_with_normal_sword(ctx: &mut BroCtx) {
    ctx.player.wall_dir = 0;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let x = &mut b.xebro;
        x.has_hit_with_wall = false;
        x.has_hit_with_slice = false;
        x.has_played_attack_hit_sound = false;
        x.gun_frame = 8;
        x.gun_counter = 0.0;
    }
}

/// `Xebro.StartCustomMelee` (`Xebro.cs:250-278`).
fn start_flip_attack(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let moving_horiz = ctx.input.move_x.abs() > 0.1;
    let ground_ahead = is_ground_below_at_x(ctx, dir * (TERRAIN_HALF.x + 0.2));
    let grounded_start = ctx.player.grounded && (!moving_horiz || ground_ahead);

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        punch::cancel_punch(b);
        let x = &mut b.xebro;
        x.flip_melee = true;
        x.flip_counter = 0.0;
        if grounded_start {
            x.flipping = false;
            x.flip_frame = 3;
            x.flip_speed_mult = 1.0;
        } else {
            if !x.has_flipped && ctx.player.vel.y < FLIP_JUMP_VY {
                ctx.player.vel.y = FLIP_JUMP_VY;
            }
            ctx.player.grounded = false;
            x.has_flipped = true;
            x.flipping = true;
            x.flip_frame = 2;
            x.flip_speed_mult = 1.33;
        }
    }
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(FLIP_INVULN);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Jump);
}

/// `Xebro.RunGun` (`Xebro.cs:497-557`).
fn run_gun(ctx: &mut BroCtx) {
    if ctx.player.wall_dir != 0 {
        return;
    }
    let stepped_frame = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        let x = &mut b.xebro;
        if x.gun_frame <= 0 {
            return;
        }
        x.gun_counter += ctx.t;
        if x.gun_counter > GUN_STEP {
            x.gun_counter -= GUN_STEP;
            x.gun_frame = (x.gun_frame - 1).max(0);
            Some(x.gun_frame)
        } else {
            None
        }
    };

    let Some(frame) = stepped_frame else {
        return;
    };

    if frame == 6 {
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
    if frame == 5 && ctx.player.grounded {
        ctx.player.vel = Vec2::ZERO;
    }
    if frame == 4 {
        deal_sword_damage(ctx);
    } else if frame < 4 {
        let (hit_wall, hit_slice) = ctx
            .fb
            .buffs
            .as_deref()
            .map(|b| (b.xebro.has_hit_with_wall, b.xebro.has_hit_with_slice))
            .unwrap_or((false, false));
        if !hit_wall
            && !hit_slice
            && let Some(b) = ctx.fb.buffs.as_deref_mut()
        {
            // `Xebro.DeflectProjectiles` (`Xebro.cs:535, 559-564`).
            b.deflect_timer = b.deflect_timer.max(0.06);
        }
        if !hit_slice {
            // `Xebro.cs:537-542`: extra ground sweep + single enemy strike pass
            // (matches `alreadyHit` deduplication across `SwingSwordGround` / `SwingSwordEnemies`).
            let dir = ctx.player.facing;
            if damage_ground(
                ctx.grid,
                ctx.fb,
                ctx.pos + Vec2::new(18.0 * dir, 7.0),
                3.0,
                3,
            ) && let Some(b) = ctx.fb.buffs.as_deref_mut()
            {
                b.xebro.has_hit_with_wall = true;
            }
            swing_sword_enemies(ctx);
        }
    }

    let play_wall_sfx = ctx.fb.buffs.as_deref_mut().is_some_and(|b| {
        if !b.xebro.has_played_attack_hit_sound && b.xebro.has_hit_with_wall {
            b.xebro.has_played_attack_hit_sound = true;
            true
        } else {
            false
        }
    });
    if play_wall_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::TileBreakStone);
    }
}

/// `Xebro.DealSwordDamage` (`Xebro.cs:602-624`): three 32 px horizontal wall
/// rays; on hit deals `groundSwordDamage = 4`, shakes `0.15`, emits spark/puff,
/// and follows up with `SwingSwordGround`; otherwise `SwingSwordEnemies`.
fn deal_sword_damage(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let rays = [
        (
            ctx.pos + Vec2::new(-12.0 * dir, 5.5),
            ctx.pos + Vec2::new((-12.0 + SWORD_RAY_LEN) * dir, 5.5),
        ),
        (
            ctx.pos + Vec2::new(-12.0 * dir, 10.5),
            ctx.pos + Vec2::new((-12.0 + SWORD_RAY_LEN) * dir, 10.5),
        ),
        (
            ctx.pos + Vec2::new(-4.0 * dir, 5.5),
            ctx.pos + Vec2::new((-4.0 + SWORD_RAY_LEN) * dir, 5.5),
        ),
    ];

    let mut hit_pos: Option<Vec2> = None;
    blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);
    for (from, to) in rays {
        if let Some((_, _, p)) = sweep_hit_solid_cell(ctx.grid, from, to, Vec2::splat(3.0))
            && strike_wall(ctx.grid, ctx.fb, from, to, GROUND_SWORD_DAMAGE)
        {
            hit_pos = Some(p);
            break;
        }
    }

    if let Some(p) = hit_pos {
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: p });
        let first_wall_hit = ctx.fb.buffs.as_deref_mut().is_some_and(|b| {
            let first = !b.xebro.has_hit_with_wall;
            b.xebro.has_hit_with_wall = true;
            first
        });
        if first_wall_hit && let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        swing_sword_ground(ctx);
    } else {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.xebro.has_hit_with_wall = false;
        }
        swing_sword_enemies(ctx);
    }
}

/// `Xebro.SwingSwordGround` (`Xebro.cs:631-647`): extra ground damage 3 at
/// `(+18*dir, +7)` with `range = 6` (`OverlapSphere` radius `range * 0.5 = 3`
/// per `MapController.cs:88`), plus unit strike damage 4 radius 16 at `(X + 5*dir, Y)`.
fn swing_sword_ground(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let extra_hit = damage_ground(
        ctx.grid,
        ctx.fb,
        ctx.pos + Vec2::new(18.0 * dir, 7.0),
        3.0,
        3,
    );
    if extra_hit && let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.xebro.has_hit_with_wall = true;
    }
    spawn_strike(
        ctx.commands,
        "xebro_sword",
        ctx.pos + Vec2::new(5.0 * dir, 0.0),
        Vec2::splat(16.0),
        GROUND_SWORD_DAMAGE,
        16,
        Vec2::new(dir * HORIZONTAL_KNOCK_FORCE, VERTICAL_KNOCK_FORCE),
    );
}

/// `Xebro.SwingSwordEnemies` (`Xebro.cs:649-665`): union of radius 16 at
/// `(X + 8*dir, Y + 6)` and `(X + 8*dir, Y + 12)` so each target is struck
/// once per swing for `enemySwordDamage = 5`.
fn swing_sword_enemies(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    spawn_strike(
        ctx.commands,
        "xebro_sword",
        ctx.pos + Vec2::new(8.0 * dir, 9.0),
        Vec2::new(16.0, 19.0),
        ENEMY_SWORD_DAMAGE,
        16,
        Vec2::new(dir * HORIZONTAL_KNOCK_FORCE, VERTICAL_KNOCK_FORCE),
    );
}

/// `Xebro.UseSpecial` / `ThrowChakram` (`Xebro.cs:465-490`, `Chakram.cs:126-143`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if !ctx.player.using_special {
        return true;
    }
    if ctx.player.frame >= 4 && !ctx.player.special_thrown {
        ctx.player.special_thrown = true;
        if ctx.player.special_ammo > 0 {
            ctx.player.special_ammo -= 1;
            throw_chakram(ctx);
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

fn throw_chakram(ctx: &mut BroCtx) {
    let facing = ctx.player.facing;
    let dir = Vec2::new(facing, -1.0).normalize();
    let speed = ctx.player.vel.length().max(CHAKRAM_START_SPEED);
    let vel = dir * speed;
    let origin = ctx.pos + Vec2::new(facing * 6.5, 6.5);
    let sdef = ctx.def.special;
    let pdef = bro_defs::ProjectileDef {
        class: "Chakram",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: 1,
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: CHAKRAM_DAMAGE,
        life: 20.0,
        size: CHAKRAM_SIZE,
        affect_scenery: true,
        wide: false,
        horizontal: false,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 6,
    };

    ctx.commands.spawn((
        Bullet {
            vel,
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: CHAKRAM_PIERCE_POOL,
            hit_cooldown: 0.0,
        },
        ChakramState {
            dir,
            speed,
            bounces: 0,
            returning: false,
            hidden_for: 0.0,
            last_pierce: CHAKRAM_PIERCE_POOL,
            returning_from_offscreen: false,
            can_be_caught: false,
            spin_angle: 0.0,
            bloodiness: 0,
            bounce_fx_cooldown: 0.0,
            played_return_swoosh: false,
        },
        Sprite {
            image: ctx.sprites.special.clone().unwrap_or_default(),
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET),
    ));

    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.xebro.chakram_out = true;
    }
}

/// Melee entry point (`Xebro.cs:142-148, 488, 493`): punch by default, or flip
/// attack while the Chakram is out.
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    let (chakram_out, flip_melee) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| (b.xebro.chakram_out, b.xebro.flip_melee))
        .unwrap_or((false, false));
    if flip_melee {
        return true;
    }
    if chakram_out {
        start_flip_attack(ctx);
    } else {
        punch::start_punch(ctx, &punch::DEFAULT_PUNCH);
    }
    true
}

fn has_mook_in_range(ctx: &BroCtx, center: Vec2, rx: f32, ry: f32) -> bool {
    ctx.fb
        .strikes
        .as_deref()
        .is_some_and(|s| s.has_enemy_within(center, Vec2::new(rx, ry)))
}

/// Per-frame melee update (`Xebro.cs:40-59, 280-286, 301-373`) plus shared
/// `DEFAULT_PUNCH` ticking.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    // WallDrag resets `_hasFlipped` and cancels melee (`Xebro.cs:47-53`).
    if ctx.player.wall_dir != 0
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
    {
        b.xebro.has_flipped = false;
        if b.xebro.flip_melee || b.punch.active {
            cancel_melee(b);
        }
    }

    // Ceiling bonk clears flip-chain press window (`Xebro.HitCeiling`, `Xebro.cs:301`).
    if !ctx.player.grounded
        && ctx.player.vel.y == 0.0
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.xebro.prev_vel_y > 10.0
    {
        b.xebro.flip_press_window = 0.0;
    }

    // Detect landing (`Xebro.Land`, `Xebro.cs:280-286`).
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let landed = ctx.player.grounded && !b.xebro.was_grounded;
        b.xebro.was_grounded = ctx.player.grounded;
        if landed {
            b.xebro.flipping = false;
            b.xebro.has_flipped = false;
            b.xebro.flip_speed_mult = 1.0;
        }
    }

    let (punch_active, flip_melee) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| (b.punch.active, b.xebro.flip_melee))
        .unwrap_or((false, false));

    if punch_active {
        punch::tick_punch(ctx, &punch::DEFAULT_PUNCH);
        return;
    }

    if !flip_melee {
        return;
    }

    // `Xebro.AnimateCustomMelee` (`Xebro.cs:304-373`).
    let near_ground = is_near_ground(ctx, 34.0);
    let moving_horiz = ctx.input.move_x.abs() > 0.1;
    let mook_ahead = has_mook_in_range(
        ctx,
        ctx.pos + Vec2::new(ctx.player.facing * 7.0, 0.0),
        13.0,
        18.0,
    );
    let mut launched = false;
    let mut vanishes = None;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let x = &mut b.xebro;
        x.flip_counter += ctx.t;
        loop {
            let rate = if x.flipping {
                FLIP_FRAME_RATE
            } else if x.flip_frame < 8 {
                FLIP_WINDUP_FAST_RATE
            } else {
                FLIP_WINDUP_SLOW_RATE
            };
            if x.flip_counter < rate {
                break;
            }
            x.flip_counter -= rate;
            x.flip_frame += 1;

            if (x.flip_frame == 9 || x.flip_frame == 10) && ctx.player.grounded && !x.flipping {
                x.flip_speed_mult = 1.33;
                ctx.player.vel.x = ctx.def.speed * 1.33 * ctx.player.facing;
                ctx.player.vel.y = FLIP_JUMP_VY * 1.2;
                ctx.player.grounded = false;
                x.flipping = true;
                x.has_flipped = true;
                launched = true;
                vanishes = Some(Vec2::splat(32.0));
            }

            if x.flipping
                && (x.flip_frame > 21 || ctx.player.vel.y < -80.0)
                && x.flip_press_window > 0.0
                && moving_horiz
                && near_ground
                && ctx.player.vel.y < 0.0
            {
                vanishes = Some(Vec2::new(48.0, 24.0));
                if !mook_ahead {
                    x.flip_frame = if ctx.player.vel.y > -80.0 { 2 } else { 3 };
                    x.flipping = false;
                } else {
                    x.flip_speed_mult = 1.33;
                    x.flipping = true;
                    ctx.player.vel.x = ctx.def.speed * 1.33 * ctx.player.facing;
                    ctx.player.vel.y = FLIP_JUMP_VY * 1.2;
                    x.flip_frame = (x.flip_frame - 12).max(0);
                    launched = true;
                }
                x.flip_press_window = 0.0;
            }

            if (!x.flipping && x.flip_frame > 13) || (x.flipping && x.flip_frame > 21) {
                x.flip_frame = 0;
                x.flip_melee = false;
                x.flipping = false;
                x.flip_speed_mult = 1.0;
                break;
            }
        }
    }

    if launched {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Jump);
    }
    if let Some(reach) = vanishes {
        let at = ctx.pos;
        emit_whisper(&mut ctx.fb.whispers, Whisper::Vanishes { at, reach });
    }
}

/// Body sprite override for flip attack (`row 10`) and shared punch melee
/// (`Xebro.cs:356, 365-372`, `BroBase.cs:870`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.xebro.flip_melee {
        let cell = if b.xebro.flipping {
            (19 + (b.xebro.flip_frame.max(0) as usize) % 12, 10)
        } else {
            (b.xebro.flip_frame.clamp(0, 15) as usize, 10)
        };
        return Some(BodyLook { sheet: None, cell });
    }
    if b.punch.active {
        return Some(BodyLook {
            sheet: None,
            cell: punch::punch_cell(b),
        });
    }
    None
}

/// Gun sprite override (`Xebro.cs:565-586`, C5): 48×48 sheet at `(+5, +4)`,
/// hidden while meleeing (punch or flip), throwing Chakram, on ladders, or
/// wall-dragging.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let x = &b.xebro;
    let hidden = x.flip_melee
        || b.punch.active
        || player.using_special
        || player.on_ladder
        || (player.wall_dir != 0 && x.gun_frame <= 0);
    let cell = if x.gun_frame > 0 {
        (x.gun_frame.clamp(0, 8) as usize, 0)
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
        size: GUN_SIZE,
        offset: GUN_OFFSET,
        hidden,
    }
}

/// Clears Xebro state on death (`Xebro.cs:62-75, 588-599`). Active Chakrams
/// are despawned by `step_chakram` when `player_feet` is `None`.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.xebro = XebroState::default();
        punch::cancel_punch(b);
    }
}

fn rotate_towards_2d(cur: Vec2, target: Vec2, max_rad: f32, max_mag_delta: f32) -> Vec2 {
    let cur_len = cur.length();
    let tgt_len = target.length();
    if cur_len < 1e-4 {
        return target.normalize_or_zero() * max_mag_delta.min(tgt_len);
    }
    if tgt_len < 1e-4 {
        return cur.normalize_or_zero() * (cur_len - max_mag_delta).max(0.0);
    }
    let cur_dir = cur / cur_len;
    let tgt_dir = target / tgt_len;
    let angle = cur_dir.angle_to(tgt_dir).clamp(-max_rad, max_rad);
    let new_dir = Vec2::from_angle(angle).rotate(cur_dir);
    let new_len = if cur_len < tgt_len {
        (cur_len + max_mag_delta).min(tgt_len)
    } else {
        (cur_len - max_mag_delta).max(tgt_len)
    };
    new_dir * new_len
}

fn try_return_from_offscreen(
    grid: &TerrainGrid,
    pfeet: Vec2,
    world_size: Vec2,
) -> Option<(Vec2, Vec2)> {
    let target = Vec2::new(pfeet.x, pfeet.y + 6.0);
    let dist = 160.0_f32.min(world_size.x * 0.45).max(48.0);
    for deg in (0..360).step_by(6) {
        let rad = (deg as f32).to_radians();
        let ray_dir = Vec2::new(rad.cos(), rad.sin());
        let spawn = target + ray_dir * dist;
        if spawn.x < 8.0
            || spawn.y < 8.0
            || spawn.x > world_size.x - 8.0
            || spawn.y > world_size.y - 8.0
        {
            continue;
        }
        if !sweep_solid_centered(grid, target, spawn, CHAKRAM_HALF) {
            return Some((spawn, -ray_dir));
        }
    }
    // Fallback: return directly from just above Xebro if fully boxed in.
    let fallback = Vec2::new(
        (target.x + 24.0).clamp(8.0, (world_size.x - 8.0).max(8.0)),
        (target.y + 16.0).clamp(8.0, (world_size.y - 8.0).max(8.0)),
    );
    let dir = (target - fallback).normalize_or_zero();
    Some((
        fallback,
        if dir.length_squared() > 0.0 {
            dir
        } else {
            Vec2::NEG_X
        },
    ))
}

/// Advances Xebro's Chakram by `dt` (`Chakram.cs:105-458`):
/// - despawns when Xebro dies (`player_feet.is_none()`);
/// - never expires (`RunLife`);
/// - accelerates `140 -> 200` at `400 px/s²` and spins at `-2000 deg/s`;
/// - bounces off terrain with steep-angle correction, returning after 6 bounces
///   or after hitting a unit (`bullet.pierce_left < cs.last_pierce`);
/// - hides for `1.5 s` when off-screen before returning from a clear angle;
/// - returns `ShotOutcome::Caught` when `bounces > 1 || returning` and
///   `|dx| < 9 && |dy| < 14` from `(X, Y + 10)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_chakram(
    bullet: &mut Bullet,
    cs: &mut ChakramState,
    transform: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    player_feet: Option<Vec2>,
    world_size: Vec2,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) -> ShotOutcome {
    let Some(pfeet) = player_feet else {
        return ShotOutcome::Despawn;
    };

    // Never expires (`Chakram.RunLife`, `Chakram.cs:234-238`).
    bullet.life = 20.0;
    bullet.anim_time += dt;
    if bullet.hit_cooldown > 0.0 {
        bullet.hit_cooldown = (bullet.hit_cooldown - dt).max(0.0);
    }
    if cs.bounce_fx_cooldown > 0.0 {
        cs.bounce_fx_cooldown = (cs.bounce_fx_cooldown - dt).max(0.0);
    }

    // Detect unit hits resolved by `resolve_doodad_hits` (`Chakram.HitUnits`, `Chakram.cs:241-260`).
    if bullet.pierce_left < cs.last_pierce {
        let hits = (cs.last_pierce - bullet.pierce_left) as u8;
        cs.last_pierce = bullet.pierce_left;
        cs.returning = true;
        cs.bloodiness = cs.bloodiness.saturating_add(hits).min(5);
        emit_sfx(sfx, Sfx::Melee);
        emit_vfx(
            vfx,
            VfxEvent::ProjectilePop {
                pos: transform.translation.truncate(),
                large: false,
            },
        );
    }
    let fw = bullet.def.frame_w;
    let fh = bullet.def.frame_h;
    let col = (cs.bloodiness as usize).min(5) as f32;
    sprite.rect = Some(Rect::new(col * fw, 0.0, (col + 1.0) * fw, fh));

    // Off-screen hidden return delay (`Chakram.cs:168-189`).
    if cs.hidden_for > 0.0 {
        cs.hidden_for -= dt;
        bullet.vel = Vec2::ZERO;
        sprite.color = Color::NONE;
        if cs.hidden_for <= 0.0 {
            if let Some((spawn_pos, ret_dir)) = try_return_from_offscreen(grid, pfeet, world_size) {
                transform.translation.x = spawn_pos.x;
                transform.translation.y = spawn_pos.y;
                cs.dir = ret_dir;
                cs.speed = CHAKRAM_MAX_SPEED;
                bullet.vel = cs.dir * cs.speed;
                sprite.color = Color::WHITE;
                cs.returning_from_offscreen = true;
                cs.returning = false;
                cs.can_be_caught = true;
            } else {
                cs.hidden_for = CHAKRAM_OFFSCREEN_DELAY;
            }
        }
        return ShotOutcome::Keep;
    }

    // Acceleration & spin (`Chakram.Update`, `Chakram.cs:105-115`).
    if cs.speed < CHAKRAM_MAX_SPEED {
        cs.speed = (cs.speed + CHAKRAM_ACCEL * dt).min(CHAKRAM_MAX_SPEED);
    } else if cs.speed > CHAKRAM_MAX_SPEED {
        cs.speed = (cs.speed - CHAKRAM_ACCEL * dt).max(CHAKRAM_MAX_SPEED);
    }
    bullet.vel = cs.dir.normalize_or_zero() * cs.speed;
    cs.spin_angle += CHAKRAM_SPIN_DEG_PER_SEC.to_radians() * dt;
    transform.rotation = Quat::from_rotation_z(cs.spin_angle);

    let prev = transform.translation.truncate();

    // Homing while returning (`Chakram.RunProjectile`, `Chakram.cs:152-167`).
    if cs.returning {
        let target = Vec2::new(pfeet.x, pfeet.y + 6.0);
        let desired = (target - prev).normalize_or_zero() * CHAKRAM_MAX_SPEED;
        bullet.vel = rotate_towards_2d(
            bullet.vel,
            desired,
            dt * CHAKRAM_RETURN_TURN_SPEED,
            dt * 40.0,
        );
        let len = bullet.vel.length();
        if len > 1e-3 {
            cs.speed = len;
            cs.dir = bullet.vel / len;
        }
    }
    let catchable_now = cs.bounces > 1 || cs.returning || cs.can_be_caught;
    if !cs.played_return_swoosh
        && catchable_now
        && (cs.returning || cs.returning_from_offscreen)
        && prev.distance(pfeet) / CHAKRAM_MAX_SPEED <= 0.45
    {
        emit_sfx(sfx, Sfx::SwordSlash);
        cs.played_return_swoosh = true;
    }

    // Swept terrain bounce & ricochet (`Chakram.Bounce` / `Richochet`, `Chakram.cs:262-346`).
    let dx = bullet.vel.x * dt;
    let dy = bullet.vel.y * dt;
    let hit_x = dx.abs() > 1e-5
        && sweep_solid_centered(grid, prev, Vec2::new(prev.x + dx, prev.y), CHAKRAM_HALF);
    let nx_try = if hit_x { prev.x } else { prev.x + dx };
    let hit_y = dy.abs() > 1e-5
        && sweep_solid_centered(
            grid,
            Vec2::new(nx_try, prev.y),
            Vec2::new(nx_try, prev.y + dy),
            CHAKRAM_HALF,
        );
    let ny_try = if hit_y { prev.y } else { prev.y + dy };
    let next = Vec2::new(nx_try, ny_try);

    if hit_x || hit_y {
        bullet.hit_cooldown = 0.0;
        if cs.bounce_fx_cooldown <= 0.0 {
            emit_vfx(
                vfx,
                VfxEvent::ProjectilePop {
                    pos: next,
                    large: false,
                },
            );
            cs.bounce_fx_cooldown = 0.05;
        }
        emit_sfx(sfx, Sfx::ChakramRicochet);

        if cs.returning_from_offscreen {
            cs.returning_from_offscreen = false;
            cs.returning = true;
        }
        cs.bounces = cs.bounces.saturating_add(1);
        if cs.bounces > 1 {
            cs.can_be_caught = true;
        }
        if cs.bounces >= CHAKRAM_BOUNCES_TO_RETURN {
            cs.returning = true;
        }
        if hit_x {
            bullet.vel.x = -bullet.vel.x;
            if bullet.vel.y.abs() > 1.6 * bullet.vel.x.abs() {
                let sx = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
                bullet.vel.x += bullet.vel.y.abs() * 0.33 * sx;
                bullet.vel.y *= 0.66;
            }
        }
        if hit_y {
            bullet.vel.y = -bullet.vel.y;
            if bullet.vel.x.abs() > 1.6 * bullet.vel.y.abs() {
                let sy = if bullet.vel.y >= 0.0 { 1.0 } else { -1.0 };
                bullet.vel.y += bullet.vel.x.abs() * 0.33 * sy;
                bullet.vel.x *= 0.66;
            }
        }
        let len = bullet.vel.length();
        if len > 1e-3 {
            cs.dir = bullet.vel / len;
            cs.speed = len;
        }
    }

    transform.translation.x = next.x;
    transform.translation.y = next.y;

    // Catch check (`Chakram.RunChakramCatch`, `Chakram.cs:369-384`).
    if cs.bounces > 1 || cs.returning || cs.can_be_caught {
        let cdx = (pfeet.x - next.x).abs();
        let cdy = (pfeet.y + 10.0 - next.y).abs();
        if cdx < 9.0 && cdy < 14.0 {
            emit_sfx(sfx, Sfx::ChakramCatch);
            return ShotOutcome::Caught;
        }
    }

    // Off-screen hide -> 1.5 s return (`Chakram.cs:168-172`).
    let off_screen = (next.x - pfeet.x).abs() > 260.0
        || (next.y - pfeet.y).abs() > 180.0
        || next.x < 0.0
        || next.y < 0.0
        || next.x > world_size.x
        || next.y > world_size.y;
    if off_screen && !cs.returning_from_offscreen {
        cs.hidden_for = CHAKRAM_OFFSCREEN_DELAY;
        bullet.vel = Vec2::ZERO;
        sprite.color = Color::NONE;
    }

    ShotOutcome::Keep
}
