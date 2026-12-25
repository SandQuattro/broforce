//! **TheBrode (`id = 24`)** — exact 1-to-1 parity module for Beatrix Kiddo's
//! `BrocSnipes` directional katana combo, Five-Point Palm Exploding Heart
//! Technique special, and `ThrowingKnife` custom melee.
//!
//! Sources:
//! - `TheBrode.cs:20-39` (`UseSpecial`: `Map.FivePointPalmExplodingHeartTechnique`
//!   with `damage = 3`, half `(8, 8)` at `(X + 8*dir, Y + 13)`, force
//!   `(480*dir, 220)`, `penetrates = false`; on hit: `Shake(0.6)`,
//!   `special3Sounds`, `xI = 0`, `SpecialAmmo--`, `invulnerable = true`,
//!   `invulnerableTime = 2.0`; on miss: `punchHoldFrames++`, repeats FL3 up to
//!   10 tries via `frame--`, then sets `specialDelay = 1.5` without spending ammo)
//! - `Map.cs:2069-2095` & `ExplodingHeartCountDown.cs:7-33` (`0.7 s` countdown
//!   detonating with `DamageGround(25, 64f)` and `ExplodeUnits(30, 90f, 60f)`)
//! - `TheBrode.cs:53-60` (`RunMovement`: while `usingSpecial && !hasHitSpecial`
//!   on `frame == 2 || frame == 3`, `xI = 300 * dir`)
//! - `TheBrode.cs:77-97, 109-115` (`AnimateSpecial` & `CreateFaderTrailInstance`:
//!   `DeactivateGun`, `frameRate = 0.0334`, cells `(25 + clamp(FL, 0, 6), 6)`,
//!   FL3 spawns fader trail + runs `UseSpecial`, ends at FL7)
//! - `TheBrode.cs:117-176` (`PressSpecial`, `AddSpeedLeft`, `AddSpeedRight`,
//!   `AnimateActualNewRunningFrames`, `Update`: starts only when `specialDelay <= 0`,
//!   dismounts ladder, plays `specialAttackSounds`; while `specialDelay > 0`,
//!   run speed is clamped to `speed * 0.5` and run `frameRate` is doubled)
//! - `TheBrode.cs:178-194` (`AnimateAttackForwards`: `0.045 s` before strike
//!   frame 3, `0.033 s` from strike onward)
//! - `TheBrode.cs:196-255` (`StartCustomMelee`, `AnimateCustomMelee`,
//!   `ThrowKnife`: `counter = -0.05`, FL1 `counter -= 0.0334`, `frameRate = 0.025`,
//!   cells `(25 + clamp(FL, 0, 6), 8)`, FL3 throws `ThrowingKnife` at
//!   `(X + 16*dir, Y + 10)` with `(vx + 250*dir, 0)` and `PlayAttackSound(0.44)`,
//!   FL6 follow-up restarts at FL1 with `counter -= 0.08`, else ends at FL6)
//! - `BrocSnipes.cs` (inherited directional sword combo, `DeflectProjectiles`,
//!   `RunGun`, `SetGunPosition` `+4 px`)
//! - `TheBrode` prefab (`speed = 120`, `_jumpForce = 260`, `fireRate = 0.2`,
//!   `originalSpecialAmmo = 5`, `enemySwordDamage = 5`, `groundSwordDamage = 1`)
//! - `throwingKnife` prefab (`ThrowingKnife.cs:4-44`: `damage = 3`, `life = 0.2`,
//!   `projectileSize = 8`, `affectScenery = true`)
//!
//! Unreachable / out-of-scope original code not ported:
//! - `SetGunSprite` zipline branch (`TheBrode.cs:41-51`, no zipline entities)
//! - `Damage` front-melee/knife immunity (`TheBrode.cs:69-75`, enemy attacks in
//!   this port are `EnemyBullet`, handled via `DeflectProjectiles`)
//! - `RunAvatarFiring` (`TheBrode.cs:99-107`, HUD handles avatar state)
//! - `nearbyMook.CanBeThrown()` throwback (`TheBrode.cs:248-252`, no grab-throw)
//! - `ThrowingKnifeEmbedded` hilt child (`ThrowingKnife.cs:27-42`)

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::frame_rect;
use super::super::specials::DelayExplosion;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Bullet, Player, RUN_FRAME_RATE, SPRITE_OFFSET_Y,
    Z_BULLET, Z_PLAYER,
};
use super::brade::BradeAfterimage;
use super::broc_snipes::{
    AttackDir, BROC_COMBO, BrocCombo, ComboParams, GUN_X_OFFSET, combo_cell, combo_movement,
    consume_combo_hits, run_combo,
};
use super::{BodyLook, BroCtx, GunLook, Motion, spawn_strike};

/// Five-Point Palm Exploding Heart Technique execution phase (`TheBrode.cs:20-97`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PalmPhase {
    #[default]
    None,
    Lunge,
    Hit,
}

/// Per-bro runtime state for TheBrode (`id = 24`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TheBrodeState {
    pub combo: BrocCombo,
    pub palm: PalmPhase,
    pub palm_frame: i32,
    pub palm_counter: f32,
    pub palm_tries: u8,
    pub special_delay: f32,
    pub knife_frame: Option<i32>,
    pub knife_counter: f32,
    pub palm_check_pending: bool,
    pub knife_thrown: bool,
    pub knife_followup: bool,
}

/// `TheBrode` directional combo parameters: identical to `BROC_COMBO` with
/// `0.033 s` forward post-strike step (`TheBrode.cs:178-194`).
pub(crate) const BRODE_COMBO: ComboParams = ComboParams {
    step: [0.045, 0.045, 0.033],
    ..BROC_COMBO
};

const PALM_FRAME_RATE: f32 = 0.0334;
const PALM_LUNGE_SPEED: f32 = 300.0;
const PALM_DAMAGE: i32 = 3;
const PALM_HALF: Vec2 = Vec2::new(8.0, 8.0);
const PALM_OFFSET: Vec2 = Vec2::new(8.0, 13.0);
const PALM_FORCE: Vec2 = Vec2::new(480.0, 220.0);
const PALM_INVULN: f32 = 2.0;
const PALM_SHAKE: f32 = 0.6;
const PALM_MAX_TRIES: u8 = 10;
const SPECIAL_DELAY: f32 = 1.5;
const EXPLODING_HEART_FUSE: f32 = 0.7;
const EXPLODING_HEART_RADIUS: f32 = 64.0;
const EXPLODING_HEART_DAMAGE: i32 = 30;

const KNIFE_START_COUNTER: f32 = -0.05;
const KNIFE_FL1_HOLD: f32 = 0.0334;
const KNIFE_FOLLOWUP_HOLD: f32 = 0.08;
const KNIFE_FRAME_RATE: f32 = 0.025;
const KNIFE_SPEED: f32 = 250.0;
const KNIFE_LIFE: f32 = 0.2;
const KNIFE_DAMAGE: i32 = 3;
const KNIFE_OFFSET: Vec2 = Vec2::new(16.0, 10.0);

fn with_combo<R>(ctx: &mut BroCtx, f: impl FnOnce(&mut BroCtx, &mut BrocCombo) -> R) -> R {
    let mut combo = ctx
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.the_brode.combo))
        .unwrap_or_default();
    let out = f(ctx, &mut combo);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.the_brode.combo = combo;
    }
    out
}

fn spawn_palm_fader(ctx: &mut BroCtx, palm_frame: i32) {
    let col = 25 + palm_frame.clamp(0, 6) as usize;
    ctx.commands.spawn((
        BradeAfterimage {
            timer: 0.14,
            max_time: 0.14,
        },
        Sprite {
            image: ctx.sprites.body.clone(),
            rect: Some(frame_rect(col, 6)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            color: Color::srgba(0.95, 0.9, 0.55, 0.45),
            flip_x: ctx.player.facing < 0.0,
            ..default()
        },
        Transform::from_xyz(ctx.pos.x, ctx.pos.y + SPRITE_OFFSET_Y, Z_PLAYER - 0.5),
    ));
}

/// Decrements `special_delay`, consumes `BrocSnipes` combo `StrikeHits`, and
/// resolves pending `"brode_palm"` hits/misses from `resolve_doodad_hits`
/// (`TheBrode.cs:20-39, 168-176`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.the_brode.special_delay > 0.0
    {
        b.the_brode.special_delay = (b.the_brode.special_delay - ctx.t).max(0.0);
    }

    with_combo(ctx, consume_combo_hits);

    let pending = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.the_brode.palm_check_pending);
    let mut palm_hit_pos: Option<Vec2> = None;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| {
            if h.tag == "brode_palm" {
                if palm_hit_pos.is_none() {
                    palm_hit_pos = Some(h.pos);
                }
                false
            } else {
                true
            }
        });
    }

    if !pending {
        return;
    }

    if let Some(hit_pos) = palm_hit_pos {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.the_brode.palm = PalmPhase::Hit;
            b.the_brode.palm_check_pending = false;
        }
        ctx.player.vel.x = 0.0;
        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
        if let Some(life) = ctx.life.as_deref_mut() {
            life.invuln = life.invuln.max(PALM_INVULN);
        }
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(PALM_SHAKE);
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: hit_pos + Vec2::new(0.0, 12.0),
            },
        );
        // `Map.FivePointPalmExplodingHeartTechnique` (`Map.cs:2089`,
        // `ExplodingHeartCountDown.cs:7-32`): 0.7 s delayed exploding heart blast.
        ctx.commands.spawn((
            DelayExplosion {
                timer: EXPLODING_HEART_FUSE,
                radius: EXPLODING_HEART_RADIUS,
                damage: EXPLODING_HEART_DAMAGE,
            },
            Transform::from_xyz(hit_pos.x, hit_pos.y + 8.0, 0.0),
        ));
    } else if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let s = &mut b.the_brode;
        s.palm_check_pending = false;
        s.palm_tries = s.palm_tries.saturating_add(1);
        if s.palm_tries < PALM_MAX_TRIES {
            s.palm_frame = 2;
        } else {
            s.special_delay = SPECIAL_DELAY;
        }
    }
}

/// Locks player input while executing Five-Point Palm (`TheBrode.cs:53-97`).
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.the_brode.palm != PalmPhase::None
}

/// Halves run speed while `special_delay > 0` (`TheBrode.cs:138-157`).
pub(crate) fn stat_scale(b: &ActiveSpecialBuffs) -> (f32, f32) {
    if b.the_brode.special_delay > 0.0 {
        (0.5, 1.0)
    } else {
        (1.0, 1.0)
    }
}

/// Applies Five-Point Palm lunge velocity (`300*dir` on FL2/FL3 until hit) or
/// delegates to `BrocSnipes` directional combo movement (`TheBrode.cs:53-60`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let (palm, palm_frame, knife_active) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.the_brode.palm,
                b.the_brode.palm_frame,
                b.the_brode.knife_frame.is_some(),
            )
        })
        .unwrap_or((PalmPhase::None, 0, false));

    if palm != PalmPhase::None {
        if palm == PalmPhase::Lunge && (palm_frame == 2 || palm_frame == 3) {
            ctx.player.vel.x = ctx.player.facing * PALM_LUNGE_SPEED;
        }
        return Motion::default();
    }
    if knife_active {
        return Motion::default();
    }
    with_combo(ctx, |ctx, c| {
        combo_movement(ctx, c, &BRODE_COMBO, run_speed)
    })
}

/// Runs `BrocSnipes` directional sword combo with `BRODE_COMBO` and doubles the
/// running animation cadence while `special_delay > 0` (`TheBrode.cs:159-166`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let (delayed, busy) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.the_brode.special_delay > 0.0,
                b.the_brode.palm != PalmPhase::None || b.the_brode.knife_frame.is_some(),
            )
        })
        .unwrap_or((false, false));

    if delayed && ctx.player.action == Action::Run {
        ctx.player.frame_rate = RUN_FRAME_RATE * 2.0;
    }
    if busy {
        return true;
    }
    with_combo(ctx, |ctx, c| run_combo(ctx, c, &BRODE_COMBO));
    true
}

/// Handles Five-Point Palm start, frame stepping (`0.0334 s`), FL3 strike box +
/// fader trail, and FL7 completion (`TheBrode.cs:20-39, 77-97, 117-136`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let phase = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.the_brode.palm)
        .unwrap_or(PalmPhase::None);

    if phase == PalmPhase::None {
        let ladder_trigger =
            ctx.input.special_just_pressed && ctx.player.on_ladder && ctx.player.wall_dir == 0;
        if !ctx.player.using_special && !ladder_trigger {
            return true;
        }
        let can_start = ctx.player.special_ammo > 0
            && ctx.fb.buffs.as_deref().is_some_and(|b| {
                b.the_brode.special_delay <= 0.0 && b.the_brode.knife_frame.is_none()
            });
        if !can_start {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            return true;
        }
        ctx.player.on_ladder = false;
        ctx.player.using_special = true;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
        ctx.player.frame_rate = PALM_FRAME_RATE;
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            let s = &mut b.the_brode;
            s.combo.attack = None;
            s.combo.attack_frame = 0;
            s.combo.attack_counter = 0.0;
            s.combo.x_extra = 0.0;
            s.combo.queued = false;
            s.palm = PalmPhase::Lunge;
            s.palm_frame = 0;
            s.palm_counter = 0.0;
            s.palm_tries = 0;
            s.palm_check_pending = false;
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        return true;
    }

    ctx.player.frame_rate = PALM_FRAME_RATE;
    let mut spawn_palm_strike = false;
    let mut ended = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let s = &mut b.the_brode;
        s.palm_counter += ctx.t;
        while s.palm_counter >= PALM_FRAME_RATE {
            s.palm_counter -= PALM_FRAME_RATE;
            s.palm_frame += 1;
            if s.palm_frame == 3 && s.palm == PalmPhase::Lunge {
                s.palm_check_pending = true;
                spawn_palm_strike = true;
                break;
            }
            if s.palm_frame >= 7 {
                s.palm = PalmPhase::None;
                s.palm_frame = 0;
                s.palm_counter = 0.0;
                s.palm_tries = 0;
                s.palm_check_pending = false;
                ended = true;
                break;
            }
        }
    }

    if spawn_palm_strike {
        spawn_palm_fader(ctx, 3);
        let dir = ctx.player.facing;
        spawn_strike(
            ctx.commands,
            "brode_palm",
            ctx.pos + Vec2::new(PALM_OFFSET.x * dir, PALM_OFFSET.y),
            PALM_HALF,
            PALM_DAMAGE,
            1,
            Vec2::new(PALM_FORCE.x * dir, PALM_FORCE.y),
        );
    }

    if ended {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    true
}

/// Starts or queues TheBrode's `ThrowingKnife` custom melee (`TheBrode.cs:196-211`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return true;
    };
    let s = &mut b.the_brode;
    if s.palm != PalmPhase::None {
        return true;
    }
    s.combo.attack = None;
    s.combo.attack_frame = 0;
    s.combo.attack_counter = 0.0;
    s.combo.x_extra = 0.0;
    s.combo.queued = false;
    match s.knife_frame {
        None => {
            s.knife_frame = Some(0);
            s.knife_counter = KNIFE_START_COUNTER;
            s.knife_thrown = false;
            s.knife_followup = false;
        }
        Some(f) if f > 3 => {
            s.knife_frame = Some(0);
            s.knife_counter = KNIFE_START_COUNTER;
            s.knife_thrown = false;
            s.knife_followup = false;
        }
        Some(_) => {
            s.knife_followup = true;
        }
    }
    true
}

/// Advances `ThrowingKnife` melee frames (`0.025 s`, FL1 `-0.0334 s` hold) and
/// spawns `ThrowingKnife` on FL3 (`TheBrode.cs:213-255`).
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    let mut should_throw = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let s = &mut b.the_brode;
        if s.knife_frame.is_some() {
            s.knife_counter += ctx.t;
            while s.knife_counter >= KNIFE_FRAME_RATE {
                let Some(cur) = s.knife_frame else {
                    break;
                };
                s.knife_counter -= KNIFE_FRAME_RATE;
                let next = cur + 1;
                s.knife_frame = Some(next);
                if next == 1 {
                    s.knife_counter -= KNIFE_FL1_HOLD;
                }
                if next == 3 && !s.knife_thrown {
                    s.knife_thrown = true;
                    should_throw = true;
                }
                if next >= 6 {
                    if s.knife_followup {
                        s.knife_followup = false;
                        s.knife_frame = Some(1);
                        s.knife_counter -= KNIFE_FOLLOWUP_HOLD;
                        s.knife_thrown = false;
                    } else {
                        s.knife_frame = None;
                        s.knife_counter = 0.0;
                        s.knife_thrown = false;
                        break;
                    }
                }
            }
        }
    }

    if should_throw {
        let dir = ctx.player.facing;
        let origin = ctx.pos + Vec2::new(KNIFE_OFFSET.x * dir, KNIFE_OFFSET.y);
        let vx = ctx.player.vel.x + KNIFE_SPEED * dir;
        let sdef = ctx.def.special;
        let kdef = bro_defs::ProjectileDef {
            class: "ThrowingKnife",
            sprite: sdef.sprite,
            frame_w: sdef.frame_w,
            frame_h: sdef.frame_h,
            frames: sdef.frames,
            draw_w: sdef.draw_w,
            draw_h: sdef.draw_h,
            damage: KNIFE_DAMAGE,
            life: KNIFE_LIFE,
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
        let img = ctx
            .sprites
            .special
            .clone()
            .or_else(|| ctx.sprites.projectile.clone())
            .unwrap_or_default();
        ctx.commands.spawn((
            Bullet {
                vel: Vec2::new(vx, 0.0),
                life: kdef.life,
                anim_time: 0.0,
                def: kdef,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Sprite {
                image: img,
                rect: Some(Rect::new(0.0, 0.0, kdef.frame_w, kdef.frame_h)),
                custom_size: Some(Vec2::new(kdef.draw_w, kdef.draw_h)),
                flip_x: dir < 0.0,
                ..default()
            },
            Transform::from_xyz(origin.x, origin.y, Z_BULLET),
        ));
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
}

/// Body sprite override: Five-Point Palm `(25 + clamp(FL, 0, 6), 6)`,
/// `ThrowingKnife` `(25 + clamp(FL, 0, 6), 8)`, or directional sword combo
/// (`TheBrode.cs:82-83, 233-237`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    let s = &b.the_brode;
    if s.palm != PalmPhase::None {
        return Some(BodyLook {
            sheet: None,
            cell: (25 + s.palm_frame.clamp(0, 6) as usize, 6),
        });
    }
    if let Some(kf) = s.knife_frame {
        return Some(BodyLook {
            sheet: None,
            cell: (25 + kf.clamp(0, 6) as usize, 8),
        });
    }
    combo_cell(&s.combo, &BRODE_COMBO).map(|cell| BodyLook { sheet: None, cell })
}

/// Gun sprite override: hides gun during Five-Point Palm, `ThrowingKnife` melee
/// (C5), directional sword combos, ladder, and wall climb (`TheBrode.cs:79`,
/// `BrocSnipes.cs:893-953`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let s = &b.the_brode;
    let c = &s.combo;
    let base_offset = Vec2::new(GUN_X_OFFSET, 0.0);
    if s.palm != PalmPhase::None
        || s.knife_frame.is_some()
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
            offset: base_offset,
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
        offset: base_offset,
        hidden: false,
    }
}

/// Clears TheBrode runtime state on hero death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.the_brode = TheBrodeState::default();
    }
}
