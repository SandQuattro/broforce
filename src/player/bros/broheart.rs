//! **Broheart (`id = 28`)** — exact 1-to-1 parity module for Claymore melee
//! slashes, throwable/recoverable spinning `BroveheartSword`, disarmed fist
//! combat, and the 6.7 s FREEDOM panic warcry aura.
//!
//! Sources:
//! - `BroveHeart.cs:66-99` (`SetDisarmed`: 48×48 armed / 32×32 disarmed gun swap)
//! - `BroveHeart.cs:101-120` (`UseFire`, `Awake`: `fireRate = 0`, `gunFrame = 6`)
//! - `BroveHeart.cs:122-255` (`StartFiring`, `StartFiringDisarmed`,
//!   `SwingSwordGround`, `SwingSwordEnemies`, `SwingFistGround`, `SwingFistEnemies`)
//! - `BroveHeart.cs:344-396` (`MakeEffects`, `PlaySliceSound`, `PlayWallSound`,
//!   `PlayAttackSound`, `DeflectProjectiles`)
//! - `BroveHeart.cs:401-456` (`Update`: 6.7 s FREEDOM aura, first tick 0.15 s,
//!   radius 24 -> 96 while > 2 s else -> 32 in ±4 steps every 0.0667 s, 1 s panic)
//! - `BroveHeart.cs:460-662` (`RunGun`, `RunGunDisarmed`, `SetGunPosition`:
//!   armed `(+5, +4)`, disarmed `(+3, 0)`)
//! - `BroveHeart.cs:672-698` (`UseSpecial`, `Death`)
//! - `BroveHeart.cs:699-808` (`StartMelee`, `AnimateMelee`, `ReturnSword`)
//! - `BroveheartSword.cs:48-392` (`Fire`, `Update` 3 substeps, `RunProjectile`,
//!   `HitWalls`, `CheckStuck`, `CheckUnstuck`, `SwitchToPhysicsObject`,
//!   `HitUnits`, `CheckReturnSword`, `ReturnSword`, `ApplyGravity`)
//! - `BROVEHEART_anim.prefab` (`groundSwordDamage = 10`, `enemySwordDamage = 8`,
//!   `fireRate = 0`, `originalSpecialAmmo = 2`)
//! - `BroveheartSword.prefab` (`damage = 4`, `projectileSize = 12`,
//!   `dropDelay = 0.31`, `rotationSpeed = 1800`, `bounceXM = 0.33`,
//!   `bounceYM = 0.40`, `frictionM = 0.30`, `heightOffGround = 5`)

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{EnemyBullet, Mook, MookExtra};
use crate::parallax::TILE;
use crate::terrain::{
    TerrainGrid, collides_solid_centered, move_and_collide, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::{
    Action, ActiveSpecialBuffs, BroEntityEnv, Bullet, MAX_DT, Player, PlayerLife, SPRITE_OFFSET_Y,
    Z_BULLET,
};
use super::punch;
use super::{BodyLook, BroCtx, GunLook, Motion, damage_ground_range, spawn_strike, strike_wall};

/// Index of `BROVEHEART_gun_anim_disarmed` in `PlayerSprites.extra` (C5).
pub(crate) const EXTRA_DISARMED: usize = 0;

const ARMED_GUN_SIZE: Vec2 = Vec2::splat(48.0);
const ARMED_GUN_OFFSET: Vec2 = Vec2::new(5.0, 4.0);
const DISARMED_GUN_SIZE: Vec2 = Vec2::splat(32.0);
const DISARMED_GUN_OFFSET: Vec2 = Vec2::new(3.0, 0.0);

const GROUND_SWORD_DAMAGE: i32 = 10;
const ENEMY_SWORD_DAMAGE: i32 = 8;
const DEFLECT_MAX_ENERGY: f32 = 0.45;
const DEFLECT_RECHARGE_RATE: f32 = 0.5;
const THROW_FRAME_RATE: f32 = 0.025;

const FREEDOM_DURATION: f32 = 6.7;
const FREEDOM_FIRST_TICK: f32 = 0.15;
const FREEDOM_TICK_RATE: f32 = 0.0667;
const FREEDOM_RADIUS_START: f32 = 24.0;
const FREEDOM_RADIUS_MAX: f32 = 96.0;
const FREEDOM_RADIUS_MIN: f32 = 32.0;
const FREEDOM_RADIUS_STEP: f32 = 4.0;
const FREEDOM_PANIC_TIME: f32 = 1.0;

const SWORD_PROJ_DAMAGE: i32 = 4;
const SWORD_PROJ_SIZE: f32 = 12.0;
const SWORD_DROP_DELAY: f32 = 0.31;
const SWORD_ROTATION_DEG: f32 = 1800.0;
const SWORD_GRAVITY: f32 = 600.0;
const SWORD_BOUNCE_X: f32 = 0.33;
const SWORD_BOUNCE_Y: f32 = 0.40;
const SWORD_FRICTION: f32 = 0.30;
const SWORD_HEIGHT_OFF_GROUND: f32 = 5.0;
const SWORD_TIP_LEN: f32 = 11.0;
const SWORD_HIT_DELAY: f32 = 0.034;
const SWORD_DEFLECT_RADIUS: f32 = 16.0;

/// Melee stance captured when Broheart begins throwing his Claymore
/// (`BroveHeart.cs:741-769`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThrowStance {
    #[default]
    Standing,
    Jumping,
    Dashing,
}

/// Per-bro runtime state for Broheart (`id = 28`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BroheartState {
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub disarmed: bool,
    pub throw_frame: i32,
    pub throw_counter: f32,
    pub freedom_time: f32,
    pub aura_radius: f32,
    pub aura_tick: f32,
    pub throwing_sword: bool,
    pub throw_stance: ThrowStance,
    pub sword_spawned: bool,
    pub has_started_firing: bool,
    pub has_hit_with_slice: bool,
    pub has_hit_with_wall: bool,
    pub has_played_attack_hit_sound: bool,
    pub deflect_energy: f32,
    pub deflect_counter: f32,
}

/// Thrown spinning Claymore entity (`BroveheartSword.cs:1-392`).
#[derive(Component, Debug, Clone)]
pub struct BroveheartSword {
    pub vel: Vec2,
    pub drop_delay: f32,
    pub stuck: bool,
    pub landed: bool,
    pub hit_tick: f32,
    pub rotation: f32,
    pub spin_speed: f32,
    pub dir: f32,
    pub dropping: bool,
    pub angular_vel: f32,
    pub oscillate_amount: f32,
    pub oscillate_counter: f32,
}

/// Consumes previous-frame `StrikeHits` for Broheart's melee swings and thrown
/// sword, triggering slice audio, hit sparks, and screen shake (`BroveHeart.cs:201-255`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut hit_melee = false;
    let mut sword_hit_positions: Vec<Vec2> = Vec::new();
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "broheart_sword" | "broheart_fist" => {
                hit_melee = true;
                false
            }
            "broheart_sword_proj" => {
                sword_hit_positions.push(h.pos);
                false
            }
            _ => true,
        });
    }

    for pos in sword_hit_positions {
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: pos + Vec2::new(0.0, 8.0),
            },
        );
    }

    if hit_melee {
        let mut play_slice: Option<bool> = None;
        let mut do_shake = false;
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            let bh = &mut b.broheart;
            if !bh.has_hit_with_slice {
                do_shake = true;
            }
            bh.has_hit_with_slice = true;
            if !bh.has_played_attack_hit_sound {
                bh.has_played_attack_hit_sound = true;
                play_slice = Some(bh.disarmed);
            }
        }
        if do_shake && let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        if let Some(disarmed) = play_slice {
            emit_sfx(
                &mut ctx.fb.sfx,
                if disarmed {
                    Sfx::Melee
                } else {
                    Sfx::SwordSlash
                },
            );
        }
    }
}

/// Movement overrides for Broheart (`BroveHeart.cs:486-534`):
/// - Grounded armed frame 5 freezes feet (`vel = 0`).
/// - Grounded armed frames 4..=1 enforce minimum `|vx| >= 60` in facing direction.
/// - Grounded standing sword throw holds feet in place.
/// - The disarmed punch lunges (`BroBase.RunPunchMovement`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    punch::punch_movement(ctx, run_speed);
    let Some(b) = ctx.fb.buffs.as_deref() else {
        return Motion::default();
    };
    let bh = &b.broheart;
    if bh.throwing_sword && bh.throw_stance == ThrowStance::Standing && ctx.player.grounded {
        ctx.player.vel.x = 0.0;
        return Motion::default();
    }
    if !bh.disarmed && !bh.throwing_sword && ctx.player.grounded {
        if bh.gun_frame == 5 {
            ctx.player.vel = Vec2::ZERO;
        } else if (1..=4).contains(&bh.gun_frame) {
            if ctx.player.facing < 0.0 {
                ctx.player.vel.x = ctx.player.vel.x.min(-60.0);
            } else {
                ctx.player.vel.x = ctx.player.vel.x.max(60.0);
            }
        }
    }
    Motion::default()
}

/// `BroveHeart.RunGun` / `RunGunDisarmed` / `RunFiring` / `UseFire`
/// (`BroveHeart.cs:101-287, 460-652`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let throwing = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.broheart.throwing_sword || b.punch.active);
    let can_fire = ctx.player.wall_dir == 0 && !ctx.player.using_special && !throwing;
    let fire = can_fire && ctx.input.fire_held;

    let mut trigger_start_firing: Option<bool> = None;
    let mut play_hit_sound: Option<(bool, bool)> = None; // (is_slice, disarmed)
    let mut freeze_feet = false;
    let mut min_strike_vx = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let bh = &mut b.broheart;
        if !bh.disarmed {
            bh.deflect_energy =
                (bh.deflect_energy + ctx.t * DEFLECT_RECHARGE_RATE).min(DEFLECT_MAX_ENERGY);
            bh.deflect_counter = (bh.deflect_counter - ctx.t).max(0.0);

            if bh.gun_frame == 6 {
                bh.gun_counter += ctx.t;
                let step = if bh.freedom_time > 0.0 { 0.0334 } else { 0.05 };
                if bh.gun_counter > step {
                    bh.gun_counter -= step;
                    bh.gun_frame -= 1;
                }
            } else if bh.gun_frame == 5 {
                bh.gun_counter += ctx.t;
                if ctx.player.grounded {
                    freeze_feet = true;
                }
                let step = if bh.freedom_time > 0.0 { 0.034 } else { 0.125 };
                if bh.gun_counter > step {
                    bh.gun_counter -= step;
                    bh.gun_frame -= 1;
                }
            } else if bh.gun_frame > 0 {
                if !bh.has_started_firing {
                    bh.has_started_firing = true;
                    bh.deflect_counter = bh.deflect_energy;
                    bh.deflect_energy = 0.0;
                    trigger_start_firing = Some(false);
                }
                if ctx.player.grounded {
                    min_strike_vx = true;
                }
                if bh.deflect_counter > 0.0 {
                    b.deflect_timer = b.deflect_timer.max(bh.deflect_counter);
                }
                bh.gun_counter += ctx.t;
                if bh.gun_counter > 0.05 {
                    bh.gun_counter -= 0.05;
                    bh.gun_frame = (bh.gun_frame - 1).max(0);
                    if !bh.has_played_attack_hit_sound {
                        if bh.has_hit_with_slice {
                            play_hit_sound = Some((true, false));
                            bh.has_played_attack_hit_sound = true;
                        } else if bh.has_hit_with_wall {
                            play_hit_sound = Some((false, false));
                            bh.has_played_attack_hit_sound = true;
                        }
                    }
                }
            }
        } else if bh.gun_frame > 0 {
            // `RunGunDisarmed` (`BroveHeart.cs:607-652`): punches immediately on
            // frame 6, then steps down every 0.034 s.
            if !bh.has_started_firing {
                bh.has_started_firing = true;
                trigger_start_firing = Some(true);
            }
            bh.gun_counter += ctx.t;
            if bh.gun_counter > 0.034 {
                bh.gun_counter -= 0.034;
                bh.gun_frame = (bh.gun_frame - 1).max(0);
                if !bh.has_played_attack_hit_sound {
                    if bh.has_hit_with_slice {
                        play_hit_sound = Some((true, true));
                        bh.has_played_attack_hit_sound = true;
                    } else if bh.has_hit_with_wall {
                        play_hit_sound = Some((false, true));
                        bh.has_played_attack_hit_sound = true;
                    }
                }
            }
        }

        // `RunFiring` (`BroveHeart.cs:281-287`) + `UseFire` (`:101-112`):
        // prefab `fireRate = 0`, starts a new swing only when `gunFrame <= 0`.
        if fire && bh.gun_frame <= 0 {
            bh.has_hit_with_wall = false;
            bh.has_hit_with_slice = false;
            bh.has_started_firing = false;
            bh.has_played_attack_hit_sound = false;
            bh.gun_frame = 6;
            bh.gun_counter = 0.0;
        }
    }

    if freeze_feet {
        ctx.player.vel = Vec2::ZERO;
    } else if min_strike_vx {
        if ctx.player.facing < 0.0 {
            ctx.player.vel.x = ctx.player.vel.x.min(-60.0);
        } else {
            ctx.player.vel.x = ctx.player.vel.x.max(60.0);
        }
    }

    if let Some(is_disarmed) = trigger_start_firing {
        if is_disarmed {
            start_firing_disarmed(ctx);
        } else {
            start_firing_armed(ctx);
        }
    }

    if let Some((is_slice, disarmed)) = play_hit_sound {
        let sfx = match (is_slice, disarmed) {
            (true, false) => Sfx::SwordSlash,
            (false, false) => Sfx::TileBreakStone,
            (_, true) => Sfx::Melee,
        };
        emit_sfx(&mut ctx.fb.sfx, sfx);
    }

    ctx.player.was_fire = fire;
    true
}

/// Armed Claymore strike on gun frame 4 (`BroveHeart.cs:122-160, 195-225`).
fn start_firing_armed(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.deflect_timer = b.deflect_timer.max(0.12);
    }

    // Three 36 px wall rays (`BroveHeart.cs:144`):
    // 1. (X - 12*dir, Y + 5.5) -> +36*dir
    // 2. (X - 12*dir, Y + 10.5) -> +36*dir
    // 3. (X - 4*dir, Y + 5.5) -> normalize(dir, 1) * 36
    let diag = Vec2::new(dir, 1.0).normalize() * 36.0;
    let rays = [
        (
            ctx.pos + Vec2::new(-12.0 * dir, 5.5),
            ctx.pos + Vec2::new(24.0 * dir, 5.5),
        ),
        (
            ctx.pos + Vec2::new(-12.0 * dir, 10.5),
            ctx.pos + Vec2::new(24.0 * dir, 10.5),
        ),
        (
            ctx.pos + Vec2::new(-4.0 * dir, 5.5),
            ctx.pos + Vec2::new(-4.0 * dir, 5.5) + diag,
        ),
    ];
    let hit_wall = rays.into_iter().any(|(from, to)| {
        strike_wall(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            from,
            to,
            GROUND_SWORD_DAMAGE,
        )
    });

    if hit_wall {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.broheart.has_hit_with_wall = true;
        }
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(16.0 * dir, 8.0),
            },
        );
        // `SwingSwordGround` (`BroveHeart.cs:195-210`):
        // extra ground damage 6 r=17 at (+9, +9) and 4 r=8 at (+20, +5),
        // plus unit cleave damage 10 r=20 at (+5*dir, 0), force (420*dir, 360).
        damage_ground_range(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(9.0 * dir, 9.0),
            17.0,
            6,
        );
        damage_ground_range(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(20.0 * dir, 5.0),
            8.0,
            4,
        );
        spawn_strike(
            ctx.commands,
            "broheart_sword",
            ctx.pos + Vec2::new(5.0 * dir, 0.0),
            Vec2::new(20.0, 20.0),
            GROUND_SWORD_DAMAGE,
            8,
            Vec2::new(dir * 420.0, 360.0),
        );
    } else {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.broheart.has_hit_with_wall = false;
        }
        // `SwingSwordEnemies` (`BroveHeart.cs:212-225`):
        // single StrikeBox spanning the union of radius 21 at `(X + 5*dir, Y + 6)`
        // and `(X + 8*dir, Y + 12)` so each target is struck once for 8 damage.
        spawn_strike(
            ctx.commands,
            "broheart_sword",
            ctx.pos + Vec2::new(6.5 * dir, 9.0),
            Vec2::new(22.5, 24.0),
            ENEMY_SWORD_DAMAGE,
            8,
            Vec2::new(dir * 420.0, 360.0),
        );
    }
}

/// Disarmed fist strike (`BroveHeart.cs:162-189, 227-255`).
fn start_firing_disarmed(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);

    let rays = [
        (
            ctx.pos + Vec2::new(-12.0 * dir, 5.5),
            ctx.pos + Vec2::new(8.0 * dir, 5.5),
        ),
        (
            ctx.pos + Vec2::new(-12.0 * dir, 10.5),
            ctx.pos + Vec2::new(8.0 * dir, 10.5),
        ),
    ];
    let hit_wall = rays
        .into_iter()
        .any(|(from, to)| strike_wall(ctx.commands, ctx.grid, ctx.fb, from, to, 1));

    if hit_wall {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.broheart.has_hit_with_wall = true;
        }
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(8.0 * dir, 8.0),
            },
        );
        // `SwingFistGround`: damage 2, radius 12 at (X, Y), force (200*dir, 160).
        spawn_strike(
            ctx.commands,
            "broheart_fist",
            ctx.pos,
            Vec2::new(12.0, 12.0),
            2,
            8,
            Vec2::new(dir * 200.0, 160.0),
        );
    } else {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.broheart.has_hit_with_wall = false;
        }
        // `SwingFistEnemies`: damage 5, radius 12 at (X, Y + 6), force (200*dir, 160).
        spawn_strike(
            ctx.commands,
            "broheart_fist",
            ctx.pos + Vec2::new(0.0, 6.0),
            Vec2::new(12.0, 12.0),
            5,
            8,
            Vec2::new(dir * 200.0, 160.0),
        );
    }
}

/// `TestVanDammeAnim.AnimateSpecial` -> `BroveHeart.UseSpecial`
/// (`BroveHeart.cs:672-691`, `TestVanDammeAnim.cs:3505-3522`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if !ctx.player.using_special {
        return true;
    }
    if ctx.player.frame >= 4 && !ctx.player.special_thrown {
        ctx.player.special_thrown = true;
        if ctx.player.special_ammo > 0 {
            ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                b.broheart.freedom_time = FREEDOM_DURATION;
                b.broheart.aura_radius = FREEDOM_RADIUS_START;
                b.broheart.aura_tick = FREEDOM_FIRST_TICK;
            }
            emit_sfx(&mut ctx.fb.sfx, Sfx::Rescue);
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::DistortionRing {
                    pos: ctx.pos + Vec2::new(0.0, 16.0),
                },
            );
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::WhitePop {
                    pos: ctx.pos + Vec2::new(0.0, 16.0),
                },
            );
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

/// `BroveHeart.StartMelee` (`BroveHeart.cs:699-724`):
/// - While armed: begins the 6-frame Claymore throw animation.
/// - While disarmed: the prefab's `meleeType = Punch` (`base.StartMelee()`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return false;
    };
    let bh = &mut b.broheart;
    if bh.disarmed {
        punch::start_punch(ctx, &punch::DEFAULT_PUNCH);
        return true;
    }
    if bh.throwing_sword {
        return true;
    }
    bh.throwing_sword = true;
    bh.throw_frame = 0;
    bh.throw_counter = 0.0;
    bh.sword_spawned = false;
    bh.gun_frame = 0;
    bh.gun_counter = 0.0;
    bh.throw_stance = if !ctx.player.grounded {
        ThrowStance::Jumping
    } else if ctx.player.vel.x.abs() > ctx.def.speed * 0.5 {
        ThrowStance::Dashing
    } else {
        ThrowStance::Standing
    };
    true
}

/// `BroveHeart.AnimateMelee` (`BroveHeart.cs:726-792`):
/// steps at `0.025 s`, spawns `BroveheartSword` at FL4, and switches to
/// disarmed at FL6.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    punch::tick_punch(ctx, &punch::DEFAULT_PUNCH);
    let mut spawn_sword_now = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let bh = &mut b.broheart;
        if !bh.throwing_sword {
            return;
        }
        bh.throw_counter += ctx.t;
        while bh.throw_counter >= THROW_FRAME_RATE {
            bh.throw_counter -= THROW_FRAME_RATE;
            bh.throw_frame += 1;
            if bh.throw_frame == 1 {
                bh.throw_counter -= 0.0334;
            }
            if bh.throw_stance == ThrowStance::Dashing
                && (bh.throw_frame == 4 || bh.throw_frame == 5)
            {
                bh.throw_counter -= 0.0334;
            }
            if bh.throw_frame == 4 && !bh.sword_spawned {
                bh.sword_spawned = true;
                spawn_sword_now = true;
            }
            if bh.throw_frame >= 6 {
                bh.throw_frame = 0;
                bh.throw_counter = 0.0;
                bh.throwing_sword = false;
                bh.sword_spawned = false;
                bh.disarmed = true;
                bh.gun_frame = 0;
                bh.gun_counter = 0.0;
                break;
            }
        }
    }

    if spawn_sword_now {
        let dir = ctx.player.facing;
        let down = ctx.input.move_y < -0.1;
        let spawn_pos = Vec2::new(ctx.pos.x + 6.0 * dir, ctx.pos.y + 15.0);
        let vel = if down {
            Vec2::new(50.0 * dir, -25.0)
        } else {
            Vec2::new(270.0 * dir, 0.0)
        };
        let spin_rad = SWORD_ROTATION_DEG.to_radians();
        let spin_speed = if vel.x > 0.0 { -spin_rad } else { spin_rad };
        let img = ctx
            .sprites
            .special
            .clone()
            .unwrap_or_else(|| ctx.sprites.grenade.clone());
        let sdef = ctx.def.special;
        ctx.commands.spawn((
            BroveheartSword {
                vel,
                drop_delay: SWORD_DROP_DELAY,
                stuck: false,
                landed: false,
                hit_tick: 0.0,
                rotation: 0.0,
                spin_speed,
                dir,
                dropping: false,
                angular_vel: 0.0,
                oscillate_amount: 0.0,
                oscillate_counter: 0.0,
            },
            Sprite {
                image: img,
                rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                // `BroveheartSword` texture points left at rest; flip when facing right.
                flip_x: dir > 0.0,
                ..default()
            },
            Transform::from_xyz(spawn_pos.x, spawn_pos.y, Z_BULLET),
        ));
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    }
}

/// Body sprite override while throwing the Claymore (`BroveHeart.cs:741-760`)
/// or punching.
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.punch.active {
        return Some(BodyLook {
            sheet: None,
            cell: punch::punch_cell(b),
        });
    }
    let bh = &b.broheart;
    if !bh.throwing_sword {
        return None;
    }
    let fl = bh.throw_frame.clamp(0, 6) as usize;
    let cell = match bh.throw_stance {
        ThrowStance::Standing => (25 + fl, 0),
        ThrowStance::Jumping | ThrowStance::Dashing => (17 + fl, 5),
    };
    Some(BodyLook { sheet: None, cell })
}

/// Gun sprite override for Broheart (`BroveHeart.cs:66-99, 654-662, 731-739`):
/// - Armed (`!disarmed || throwing_sword`): 48×48 sheet, offset `(+5, +4)`.
/// - Disarmed: 32×32 `EXTRA_DISARMED` sheet, offset `(+3, 0)`.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let bh = &b.broheart;
    if bh.throwing_sword {
        return GunLook {
            sheet: None,
            cell: (9 + bh.throw_frame.clamp(0, 6) as usize, 0),
            size: ARMED_GUN_SIZE,
            offset: ARMED_GUN_OFFSET,
            hidden: false,
        };
    }
    let hidden = player.using_special || b.punch.active || player.on_ladder || player.wall_dir != 0;
    let cell = if bh.gun_frame > 0 {
        (bh.gun_frame.clamp(0, 6) as usize, 0)
    } else if player.action == Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action == Action::Run {
        ((player.frame.max(0) % 8) as usize, 1)
    } else {
        (0, 0)
    };
    if bh.disarmed {
        GunLook {
            sheet: Some(EXTRA_DISARMED),
            cell,
            size: DISARMED_GUN_SIZE,
            offset: DISARMED_GUN_OFFSET,
            hidden,
        }
    } else {
        GunLook {
            sheet: None,
            cell,
            size: ARMED_GUN_SIZE,
            offset: ARMED_GUN_OFFSET,
            hidden,
        }
    }
}

/// Clears Broheart's FREEDOM / throw / weapon state on death (`BroveHeart.cs:693-698`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broheart = BroheartState::default();
        punch::cancel_punch(b);
    }
}

fn tip_position(pos: Vec2, rotation: f32, dir: f32) -> Vec2 {
    pos + Vec2::new(rotation.cos(), rotation.sin()) * (SWORD_TIP_LEN * dir)
}

fn check_tip_stuck(grid: &TerrainGrid, pos: Vec2, rotation: f32, dir: f32) -> bool {
    let tip = tip_position(pos, rotation, dir);
    collides_solid_centered(grid, tip, Vec2::splat(1.0))
}

fn stick_sword(sword: &mut BroveheartSword, sfx: &mut Option<ResMut<Messages<Sfx>>>) {
    sword.stuck = true;
    sword.vel = Vec2::ZERO;
    sword.angular_vel = 0.0;
    sword.oscillate_amount = 1.0;
    sword.oscillate_counter = 0.0;
    emit_sfx(sfx, Sfx::TileBreakStone);
}

/// Steps all thrown [`BroveheartSword`] entities (3-substep flight, 1800 deg/s
/// spin, gravity after 0.31 s, wall bounce `(-0.2*vx, 200)`, 11 px tip stick,
/// 0.034 s hit passes, 16 px bullet deflection, pickup recovery) and ticks
/// Broheart's 6.7 s FREEDOM panic aura (`BroveHeart.cs:401-456`,
/// `BroveheartSword.cs:81-392`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_broveheart_sword(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut env: BroEntityEnv,
    player_q: Query<
        (&Transform, Option<&PlayerLife>),
        (
            With<Player>,
            Without<BroveheartSword>,
            Without<Mook>,
            Without<EnemyBullet>,
        ),
    >,
    mut swords: Query<
        (Entity, &mut BroveheartSword, &mut Transform),
        (Without<Player>, Without<Mook>, Without<EnemyBullet>),
    >,
    mut mooks: Query<
        (&Mook, Option<&mut MookExtra>, &Transform),
        (
            Without<Player>,
            Without<BroveheartSword>,
            Without<EnemyBullet>,
        ),
    >,
    enemy_bullets: Query<
        (Entity, &EnemyBullet, &Transform),
        (Without<Player>, Without<BroveheartSword>, Without<Mook>),
    >,
) {
    if !env.owner_is(28) {
        for (entity, _, _) in &swords {
            commands.entity(entity).try_despawn();
        }
        return;
    }
    if env.paused() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);

    let player_feet = player_q.single().ok().and_then(|(tf, life)| {
        if life.is_some_and(|l| l.dead) {
            None
        } else {
            Some(tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
        }
    });

    // --- FREEDOM 6.7 s panic aura (`BroveHeart.cs:401-456`) ---
    if let Some(pfeet) = player_feet {
        let mut panic_radius: Option<f32> = None;
        let mut play_end_cry = false;
        if let Some(b) = env.fb.buffs.as_deref_mut()
            && b.broheart.freedom_time > 0.0
        {
            let bh = &mut b.broheart;
            let prev = bh.freedom_time;
            bh.freedom_time = (bh.freedom_time - dt).max(0.0);
            if bh.freedom_time < 1.7 && prev >= 1.7 {
                play_end_cry = true;
            }
            bh.aura_tick -= dt;
            if bh.aura_tick < 0.0 {
                bh.aura_tick = FREEDOM_TICK_RATE;
                panic_radius = Some(bh.aura_radius);
                if bh.freedom_time > 2.0 {
                    bh.aura_radius = (bh.aura_radius + FREEDOM_RADIUS_STEP).min(FREEDOM_RADIUS_MAX);
                } else if bh.aura_radius > FREEDOM_RADIUS_MIN {
                    bh.aura_radius = (bh.aura_radius - FREEDOM_RADIUS_STEP).max(FREEDOM_RADIUS_MIN);
                }
            }
        }
        if play_end_cry {
            emit_sfx(&mut env.fb.sfx, Sfx::SwordSlash);
        }
        if let Some(radius) = panic_radius {
            if let Some(sh) = env.fb.shake.as_deref_mut() {
                sh.add(0.15);
            }
            for (mook, extra, mtf) in &mut mooks {
                if !mook.alive {
                    continue;
                }
                let mfeet = mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                if mfeet.distance(pfeet) <= radius
                    && let Some(mut ex) = extra
                {
                    ex.panic = ex.panic.max(FREEDOM_PANIC_TIME);
                    ex.panic_dir = if mfeet.x >= pfeet.x { 1.0 } else { -1.0 };
                }
            }
        }
    }

    // Collect enemy bullets for 16 px sword deflection (`BroveheartSword.cs:117-131`).
    let mut live_enemy_bullets: Vec<(Entity, Vec2, Vec2)> = enemy_bullets
        .iter()
        .map(|(e, eb, tf)| (e, tf.translation.truncate(), eb.vel))
        .collect();
    let deflect_img = env
        .sprites
        .as_deref()
        .and_then(|s| s.projectile.clone())
        .unwrap_or_default();

    let mut returned_sword = false;
    for (entity, mut sword, mut tf) in &mut swords {
        let mut pos = tf.translation.truncate();

        if !sword.landed && !sword.stuck {
            let sub_t = (dt / 3.0).clamp(0.0, MAX_DT);
            for _ in 0..3 {
                pos += sword.vel * sub_t;
                if sword.dropping {
                    sword.vel.y -= SWORD_GRAVITY * sub_t;
                }
                sword.rotation += sword.spin_speed * sub_t;
                sword.drop_delay -= sub_t;
                if sword.drop_delay < 0.0 && !sword.dropping {
                    sword.dropping = true;
                }

                // One hit pass per 0.034 s while flying (`BroveheartSword.cs:328-341`).
                if sword.hit_tick > 0.0 {
                    sword.hit_tick = (sword.hit_tick - sub_t).max(0.0);
                } else if !sword.dropping {
                    spawn_strike(
                        &mut commands,
                        "broheart_sword_proj",
                        pos,
                        Vec2::new(SWORD_PROJ_SIZE, SWORD_PROJ_SIZE * 1.3),
                        SWORD_PROJ_DAMAGE,
                        8,
                        sword.vel,
                    );
                    sword.hit_tick = SWORD_HIT_DELAY;
                }

                // Wall bounce `(-0.2*vx, 200)` (`BroveheartSword.cs:166-195, 281-287`).
                if sword.vel.x.abs() > 0.01 {
                    let hdir = sword.vel.x.signum();
                    let ray_len = 9.0 + SWORD_HEIGHT_OFF_GROUND;
                    let hit_wall = [-4.0_f32, 4.0].into_iter().any(|dy| {
                        let from = Vec2::new(pos.x - hdir * 4.0, pos.y + dy);
                        let to = Vec2::new(from.x + hdir * ray_len, pos.y + dy);
                        sweep_hit_solid_cell(&grid, from, to, Vec2::splat(1.0)).is_some()
                    });
                    if hit_wall {
                        emit_vfx(
                            &mut env.fb.vfx,
                            VfxEvent::TileChip {
                                pos,
                                wood: false,
                                count: 4,
                            },
                        );
                        emit_sfx(&mut env.fb.sfx, Sfx::TileBreakStone);
                        if check_tip_stuck(&grid, pos, sword.rotation, sword.dir) {
                            stick_sword(&mut sword, &mut env.fb.sfx);
                            break;
                        }
                        let vx = sword.vel.x;
                        sword.landed = true;
                        sword.angular_vel = vx.signum() * 270.0_f32.to_radians();
                        sword.vel = Vec2::new(-0.2 * vx, 200.0);
                        break;
                    }
                }

                // Floor hit while dropping (`BroveheartSword.cs:196-209`).
                if sword.dropping && sword.vel.y < 0.0 {
                    let probe_len = 3.0 + SWORD_HEIGHT_OFF_GROUND - sword.vel.y * sub_t;
                    if let Some((_tx, ty, _)) = sweep_hit_solid_cell(
                        &grid,
                        pos + Vec2::new(0.0, 6.0),
                        pos + Vec2::new(0.0, 6.0 - probe_len),
                        Vec2::new(2.0, 1.0),
                    ) {
                        if check_tip_stuck(&grid, pos, sword.rotation, sword.dir) {
                            stick_sword(&mut sword, &mut env.fb.sfx);
                            break;
                        }
                        let floor_y = ty as f32 * TILE + TILE * 0.5;
                        pos.y = floor_y + SWORD_HEIGHT_OFF_GROUND;
                        let vx = sword.vel.x;
                        sword.landed = true;
                        sword.angular_vel = vx.signum() * 180.0_f32.to_radians();
                        sword.vel = Vec2::new(vx * 0.1, 150.0);
                        emit_sfx(&mut env.fb.sfx, Sfx::TileBreakStone);
                        break;
                    }
                }

                // Floor/wall tip stick when the 11 px tip enters solid ground.
                if check_tip_stuck(&grid, pos, sword.rotation, sword.dir) {
                    stick_sword(&mut sword, &mut env.fb.sfx);
                    break;
                }
            }
        } else if sword.stuck {
            // Oscillate hilt wobble (`BroveheartSword.cs:136-147`) and check unstuck (`:250-260`).
            if sword.oscillate_amount > 0.0 {
                sword.oscillate_amount = (sword.oscillate_amount - dt * 0.5).max(0.0);
                sword.oscillate_counter += dt * 40.0;
                let deg = sword.oscillate_counter.cos() * 270.0 * sword.oscillate_amount * dt;
                sword.rotation += deg.to_radians();
            }
            if !check_tip_stuck(&grid, pos, sword.rotation, sword.dir) {
                sword.stuck = false;
                sword.landed = true;
                sword.dropping = true;
            }
        } else if sword.landed {
            // Physics-controlled bouncing/settling on terrain (`BroveheartSword.cs:262-298`).
            sword.vel.y = (sword.vel.y - SWORD_GRAVITY * dt).max(-400.0);
            let feet = pos - Vec2::new(0.0, SWORD_HEIGHT_OFF_GROUND);
            let (moved, hit_x, hit_y) = move_and_collide(
                &grid,
                feet,
                Vec2::new(5.0, SWORD_HEIGHT_OFF_GROUND),
                sword.vel * dt,
            );
            pos = moved + Vec2::new(0.0, SWORD_HEIGHT_OFF_GROUND);
            if hit_x {
                sword.vel.x = -sword.vel.x * SWORD_BOUNCE_X;
            }
            if hit_y {
                if sword.vel.y < -35.0 {
                    sword.vel.y = -sword.vel.y * SWORD_BOUNCE_Y;
                    sword.vel.x *= 1.0 - SWORD_FRICTION;
                    sword.angular_vel *= 0.5;
                    emit_sfx(&mut env.fb.sfx, Sfx::TileBreakStone);
                } else {
                    sword.vel.y = 0.0;
                    sword.vel.x *= (1.0 - 8.0 * dt).max(0.0);
                    sword.angular_vel = 0.0;
                }
            }
            sword.rotation += sword.angular_vel * dt;
        }

        // Deflect enemy bullets within 16 px (`BroveheartSword.cs:117-131`).
        let deflect_center = pos + Vec2::new(0.0, 6.0);
        let mut idx = 0;
        while idx < live_enemy_bullets.len() {
            let (be, bpos, bvel) = live_enemy_bullets[idx];
            if bpos.distance(deflect_center) <= SWORD_DEFLECT_RADIUS {
                live_enemy_bullets.swap_remove(idx);
                commands.entity(be).try_despawn();
                let rvel = if sword.vel.x.abs() > 40.0 {
                    Vec2::new(sword.vel.x * 1.3, 0.0)
                } else {
                    -bvel.normalize_or_zero() * 320.0
                };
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
                commands.spawn((
                    Bullet {
                        vel: rvel,
                        life: rdef.life,
                        anim_time: 0.0,
                        def: rdef,
                        pierce_left: 2,
                        hit_cooldown: 0.0,
                    },
                    Sprite {
                        image: deflect_img.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        flip_x: rvel.x < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(bpos.x, bpos.y, Z_BULLET),
                ));
                emit_sfx(&mut env.fb.sfx, Sfx::SwordSlash);
                emit_vfx(&mut env.fb.vfx, VfxEvent::WhitePop { pos: bpos });
            } else {
                idx += 1;
            }
        }

        // Pickup when landed or stuck: `|dx| < 9 && |dy| < 14` from `Y + 10`
        // (`BroveheartSword.cs:347-387`).
        if (sword.landed || sword.stuck)
            && let Some(pfeet) = player_feet
        {
            let dx = pfeet.x - pos.x;
            let dy = (pfeet.y + 10.0) - pos.y;
            if dx.abs() < 9.0 && dy.abs() < 14.0 {
                returned_sword = true;
                emit_sfx(&mut env.fb.sfx, Sfx::Rescue);
                emit_vfx(&mut env.fb.vfx, VfxEvent::WhitePop { pos });
                commands.entity(entity).try_despawn();
                continue;
            }
        }

        // Safety cleanup only if fallen into a bottomless chasm.
        if pos.y < -TILE * 8.0 {
            commands.entity(entity).try_despawn();
            continue;
        }

        tf.translation.x = pos.x;
        tf.translation.y = pos.y;
        tf.rotation = Quat::from_rotation_z(sword.rotation);
    }

    if returned_sword && let Some(b) = env.fb.buffs.as_deref_mut() {
        b.broheart.disarmed = false;
        punch::cancel_punch(b);
        if b.broheart.throwing_sword {
            b.broheart.throwing_sword = false;
            b.broheart.throw_frame = 0;
            b.broheart.throw_counter = 0.0;
        }
    }
}
