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

mod combat;
mod sword;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::punch;
use crate::player::bros::{BodyLook, BroCtx, GunLook, Motion};
use crate::player::{Action, ActiveSpecialBuffs, Player, Z_BULLET};
use crate::vfx::{VfxEvent, emit_vfx};

pub(crate) use combat::run_primary;
pub use sword::update_broveheart_sword;

/// Index of `BROVEHEART_gun_anim_disarmed` in `PlayerSprites.extra` (C5).
const EXTRA_DISARMED: usize = 0;

const ARMED_GUN_SIZE: Vec2 = Vec2::splat(48.0);
const ARMED_GUN_OFFSET: Vec2 = Vec2::new(5.0, 4.0);
const DISARMED_GUN_SIZE: Vec2 = Vec2::splat(32.0);
const DISARMED_GUN_OFFSET: Vec2 = Vec2::new(3.0, 0.0);

const THROW_FRAME_RATE: f32 = 0.025;

const FREEDOM_DURATION: f32 = 6.7;
const FREEDOM_FIRST_TICK: f32 = 0.15;
const FREEDOM_RADIUS_START: f32 = 24.0;

const SWORD_DROP_DELAY: f32 = 0.31;
const SWORD_ROTATION_DEG: f32 = 1800.0;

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
                crate::player::CoopBuffs::boost_all_high_five(
                    b,
                    ctx.fb.coop_buffs.as_deref_mut(),
                    5.0,
                );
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
            ctx.fb.slot(),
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
    } else if player.action.is_run() {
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
