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

mod melee;
mod teleport;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::player::bros::flame_wall::{MATILDA_WAVE, WallDir, spawn_flame_wall};
use crate::player::bros::{BodyLook, BroCtx, GunLook, Motion};
use crate::player::weapons::spawn_primary_shot;
use crate::player::{Action, ActiveSpecialBuffs, BODY_SIZE, GUN_ANIM_STEP, Player, PlayerLife};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use melee::start_custom_melee;
pub(crate) use melee::{start_melee, tick_melee};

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

const TELEPORT_LUNGE_SPEED: f32 = 50.0;
const HEAD_HEIGHT: f32 = 15.0;
const HALF_WIDTH: f32 = 6.0;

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
                        spawn_flame_wall(
                            ctx.commands,
                            &MATILDA_WAVE,
                            ctx.fb.slot(),
                            origin,
                            wall_dir,
                        );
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
