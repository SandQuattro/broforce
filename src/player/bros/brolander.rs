//! **The Brolander (`id = 31`)** — exact 1-to-1 parity module for immortal
//! decapitation sword swings, kill-powered Quickening scaling, hold-to-channel
//! mirrored `ElectricZap` Quickening lightning storm, automatic 2-charge
//! resurrection, and charged electric punch melee.
//!
//! Sources:
//! - `TheBrolander.cs:63-87` (`jumpForce`, `CalculateMovement`: `xI *= 1 - t*12`,
//!   `canWallClimb = false` during Quickening)
//! - `TheBrolander.cs:89-127` (`Start`, `IsOverLadder`, `SetGunPosition` `+3 px`,
//!   `RunFiring` semi-auto override, `RunAvatarFiring`)
//! - `TheBrolander.cs:129-167` (`CheckForTraps`, `Damage`, `PressSpecial`)
//! - `TheBrolander.cs:180-300` (`Update`: `electricPunchCharge`, 2.6 s
//!   resurrection with `yI = 260` and `0.5 s` invuln, `levelUpZapTime` zaps,
//!   4/5-charge fader trail & shock aura)
//! - `TheBrolander.cs:317-339` (`StartFiring`: fast-cancel at `ammo > 3`/`== 5`
//!   and `WallDrag` swing, `ReleaseFire`)
//! - `TheBrolander.cs:345-445` (`AnimateSpecial`, `ReleaseSpecial`, `PerformZap`,
//!   `ActuallyZap`: row 10 cells, mirrored zap pairs, `+0.14 rad` up to `pi/2`,
//!   range `100`, damage `5`, `15` zaps per ammo, `0.45 s` invuln, deflect `48`)
//! - `TheBrolander.cs:473-544` (`UseFire` `gunFrame = 7` + grounded `yI = 95`,
//!   `RunGun` step `0.0334 s`, strike at frame `4` from `(X + 15*dir, Y + 6.5)`)
//! - `TheBrolander.cs:552-689` (`SwingSwordGround`, `IncreaseEnmiesSlain`,
//!   `ReduceSpecialAmmo`, `CalculateImmortalValues`, `SwingSwordEnemies` extra
//!   passes at `> 5 / > 12 / > 25` kills, `GetSwingAtGroundPosition`,
//!   `DecapitateUnits`, `FireWeapon`, `DealDamageToGround`)
//! - `TheBrolander.cs:691-733` (`PerformPunchAttack`: 5 / (120, 100) or 15 /
//!   (250, 250) at `ammo >= 2`, plus `electricPunchCharge > 1.5` shock zap)
//! - `TheBrolander.cs:774-807` (`IsAlive`, `Death`, `CanResurrect` `ammo >= 2`,
//!   `CanReduceLives`)
//! - `Blade.cs:81-155` (`FireWeapon`, `TryHitWalls`, `DealDamageToGround`,
//!   `DeflectProjectiles` recharge)
//! - `The Brolander` prefab (`speed = 105`, `_jumpForce = 260`,
//!   `originalSpecialAmmo = 0`, `maxSpecialAmmo = 5`, `enemiesSlainPerPowerValue = 5`,
//!   `enemySwordDamage = 4`, `groundSwordDamage = 5`, `zapRange = 100`,
//!   `meleeType = 1`, `gunSprite` 32×32 at local `(+3, 0)`)
//!
//! Unreachable / adapted original code documented per C8:
//! - `TheBrolander.RunGun` (`TheBrolander.cs:485-544`) overrides `Blade.RunGun`
//!   (`Blade.cs:406-468`), so `Blade.RunGun`'s `BulletShockWave` projectile
//!   spawn (`Blade.cs:459-465`) is unreachable — Brolander never spawns a
//!   visible sword projectile.
//! - `TheBrolander.CreateMinorGroundWave` (`:456-471`), `ShowMaxCharge`
//!   (`:546-550`), `stampDelay` (`:13, 172, 183`), `setupBlastReadiness` (`:9`),
//!   `specialAttackDashTime` (`:487`), `UseSpecial` (`:452-454`), and the
//!   `gunFrame == 10` check in `RunGun` (`:519`) are unreachable in original C#.
//! - `TheBrolander.AnimateSpecial` (`:367-374`) originally checked
//!   `releasedSpecial` only on `zapCount % 15 == 0`; Quickening here terminates
//!   immediately upon Special release (within 1 frame) or when ammo reaches 0.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::{move_and_collide, standing_on_solid, sweep_hit_solid_cell};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::body_frame_with_flags;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, GRAVITY, Player, PlayerLife, TERRAIN_HALF,
};
use super::brade::{HERO_FADER, fader_trail};
use super::electric_zap::{BROLANDER_ZAP, spawn_zap};
use super::punch::{self, PunchParams};
use super::{
    BodyLook, BroCtx, GunLook, Motion, blow_doodads, damage_single_cell, spawn_strike, strike_wall,
};

pub const ID: usize = 31;
const MAX_SPECIAL_AMMO: u8 = 5;
const KILLS_PER_POWER: u32 = 5;
const ENEMY_SWORD_DAMAGE: i32 = 4;
const GUN_X_OFFSET: f32 = 3.0;
const DEFLECT_MAX_ENERGY: f32 = 0.45;
const DEFLECT_RECHARGE_RATE: f32 = 0.5;
const ZAP_RANGE: f32 = 100.0;
const ZAP_DAMAGE: i32 = 5;
const ZAP_ANGLE_STEP: f32 = 0.14;
const ZAPS_PER_AMMO: u32 = 15;
const QUICKENING_INVULN: f32 = 0.45;
const RESURRECT_DURATION: f32 = 2.6;
const RESURRECT_JUMP_VY: f32 = 260.0;
const RESURRECT_INVULN: f32 = 0.5;

/// Per-bro runtime state for Brolander (`id = 31`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BrolanderState {
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub kills: u32,
    pub zapping: bool,
    pub zap_frame: i32,
    pub zap_counter: f32,
    pub zaps: u32,
    pub zap_angle: f32,
    pub resurrect_timer: f32,
    pub punch_charge: f32,
    pub ammo: u8,
    pub resurrecting: bool,
    pub deflect_energy: f32,
    pub deflect_counter: f32,
    pub has_hit_with_slice: bool,
    pub has_hit_with_wall: bool,
    pub level_up_zap_time: f32,
    pub level_up_zap_counter: f32,
    pub level_up_zap_count: u32,
    pub leveled_up_counter: f32,
    pub leveled_up_trail_count: u32,
    pub last_zapped: Option<Entity>,
}

impl BrolanderState {
    /// `ResetSpecialAmmo`: a box of ammo is worth one charge. False if he has
    /// all of them.
    pub fn charge(&mut self, player: &mut Player) -> bool {
        let is_needed = player.special_ammo < MAX_SPECIAL_AMMO;
        if is_needed {
            player.special_ammo += 1;
            self.kills += KILLS_PER_POWER;
            self.level_up_zap_time = 1.0;
        }
        is_needed
    }
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xB401_A4D3;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn next_seed(rng: &mut u32) -> u32 {
    if *rng == 0 {
        *rng = 0xB401_A4D3;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*rng).max(1)
}

/// Terrain damage scaled by Quickening charges (`TheBrolander.cs:599-608`).
fn ground_sword_damage(ammo: u8) -> i32 {
    let n = (ammo.min(MAX_SPECIAL_AMMO) as u32) * KILLS_PER_POWER;
    if n >= 25 {
        20
    } else if n >= 10 {
        10
    } else {
        5
    }
}

/// Punch melee parameters (`TheBrolander.cs:697-701`).
fn punch_params(ammo: u8) -> PunchParams {
    if ammo < 2 {
        PunchParams {
            damage: 5,
            force: Vec2::new(120.0, 100.0),
            jetpack: false,
            blow_offset: Vec2::new(8.0, 0.0),
        }
    } else {
        PunchParams {
            damage: 15,
            force: Vec2::new(250.0, 250.0),
            jetpack: false,
            blow_offset: Vec2::new(8.0, 0.0),
        }
    }
}

/// Speed and jump multipliers from `TheBrolander.CalculateImmortalValues`
/// (`TheBrolander.cs:585-609`): `n = ammo * 5`.
pub(crate) fn stat_scale(b: &ActiveSpecialBuffs) -> (f32, f32) {
    let n = (b.brolander.ammo.min(MAX_SPECIAL_AMMO) as u32 * KILLS_PER_POWER) as f32;
    let speed = 0.85 + (0.035 * n.sqrt() + 0.012 * n).clamp(0.0, 0.66);
    let jump = 0.95 + (0.025 * n.sqrt() + 0.002 * n).clamp(0.0, 0.5);
    (speed, jump)
}

/// Consumes `StrikeHits` for decapitation kills, updates Quickening charges,
/// ticks electric punch charge, level-up zaps, and high-charge fader trails
/// (`TheBrolander.cs:180-300, 557-573, 634-672`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut sliced = false;
    let mut added_kills: u32 = 0;
    let mut zap_hit_positions: Vec<Vec2> = Vec::new();

    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "brolander_sword" => {
                sliced = true;
                if h.killed {
                    added_kills += if h.max_hp >= 10 { 3 } else { 1 };
                } else if h.max_hp > 10 {
                    added_kills += 1;
                }
                false
            }
            "brolander_zap" => {
                zap_hit_positions.push(h.pos);
                false
            }
            "brolander_aura" | "brolander_shock_punch" => false,
            _ => true,
        });
    }

    for zpos in zap_hit_positions {
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: zpos + Vec2::new(0.0, 9.0),
            },
        );
    }

    if sliced {
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
    }

    let mut leveled_up = false;
    let mut do_level_zap = false;
    let mut do_level_aura = false;
    let mut spawn_trail = false;
    let mut do_trail_zap = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let bl = &mut b.brolander;
        bl.resurrecting = false;
        bl.resurrect_timer = 0.0;
        if sliced {
            bl.has_hit_with_slice = true;
        }
        if added_kills > 0 {
            bl.kills = bl.kills.saturating_add(added_kills);
            let earned = (bl.kills / KILLS_PER_POWER).min(MAX_SPECIAL_AMMO as u32) as u8;
            if earned > ctx.player.special_ammo {
                ctx.player.special_ammo = earned.min(MAX_SPECIAL_AMMO);
                bl.level_up_zap_time = 1.0;
                bl.level_up_zap_counter = 0.0;
                leveled_up = true;
            }
        }
        bl.ammo = ctx.player.special_ammo.min(MAX_SPECIAL_AMMO);
        bl.punch_charge += ctx.t * (1.0 + bl.kills as f32 * 0.2);

        if bl.zapping {
            ctx.player.on_ladder = false;
            ctx.player.wall_dir = 0;
            if let Some(life) = ctx.life.as_deref_mut() {
                life.invuln = life.invuln.max(0.05);
            }
        }

        if bl.level_up_zap_time > 0.0 {
            bl.level_up_zap_time = (bl.level_up_zap_time - ctx.t).max(0.0);
            bl.level_up_zap_counter += ctx.t;
            if bl.level_up_zap_counter > 0.2 {
                bl.level_up_zap_counter -= 0.2;
                do_level_zap = true;
                bl.level_up_zap_count += 1;
                if bl.level_up_zap_count.is_multiple_of(2) {
                    do_level_aura = true;
                }
            }
        }

        if bl.ammo >= MAX_SPECIAL_AMMO {
            bl.leveled_up_counter += ctx.t;
            if bl.leveled_up_counter > 0.045 {
                bl.leveled_up_counter -= 0.045;
                spawn_trail = true;
                bl.leveled_up_trail_count += 1;
                if bl.leveled_up_trail_count.is_multiple_of(15) {
                    do_trail_zap = true;
                }
            }
        } else if bl.ammo >= MAX_SPECIAL_AMMO - 1 {
            bl.leveled_up_counter += ctx.t;
            if bl.leveled_up_counter > 0.1 {
                bl.leveled_up_counter -= 0.1;
                spawn_trail = true;
                bl.leveled_up_trail_count += 1;
                if bl.leveled_up_trail_count.is_multiple_of(25) {
                    do_trail_zap = true;
                }
            }
        }
    }

    if leveled_up {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: ctx.pos + Vec2::new(0.0, 12.0),
            },
        );
    }

    if do_level_zap {
        if let Some(life) = ctx.life.as_deref_mut()
            && life.invuln <= 0.0
        {
            life.invuln = 0.25;
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
        if do_level_aura {
            spawn_strike(
                ctx.commands,
                "brolander_aura",
                ctx.pos + Vec2::new(0.0, 4.0),
                Vec2::new(14.0, 10.0),
                3,
                8,
                Vec2::ZERO,
            );
        }
    }

    if spawn_trail {
        let (col, row) = body_frame_with_flags(
            ctx.player.action,
            ctx.player.frame,
            ctx.player.vel,
            ctx.def.use_new_ducking_frames,
        );
        ctx.commands.spawn(fader_trail(
            ctx.sprites,
            (col, row),
            ctx.player.facing,
            ctx.pos,
            HERO_FADER,
        ));
    }

    if do_trail_zap {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
        spawn_strike(
            ctx.commands,
            "brolander_aura",
            ctx.pos + Vec2::new(0.0, 4.0),
            Vec2::new(14.0, 10.0),
            3,
            8,
            Vec2::ZERO,
        );
    }
}

/// Locks standard walking/jumping/ladders while channeling Quickening or punching.
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.brolander.zapping || b.punch.active
}

/// Quickening horizontal drag (`TheBrolander.cs:78-82`) and shared punch movement.
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let zapping = ctx.fb.buffs.as_deref().is_some_and(|b| b.brolander.zapping);
    if zapping {
        ctx.player.vel.x *= (1.0 - ctx.t * 12.0).max(0.0);
        ctx.player.wall_dir = 0;
        return Motion::default();
    }
    punch::punch_movement(ctx, run_speed);
    Motion::default()
}

/// Semi-auto sword swings (`TheBrolander.cs:110-117, 317-331, 473-544`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let (zapping, punch_active) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| (b.brolander.zapping, b.punch.active))
        .unwrap_or((false, false));

    let can_fire = !ctx.player.using_special && !zapping && !punch_active;
    let fire = can_fire && ctx.input.fire_held;

    let mut do_fire_weapon = false;
    let mut wall_drag_hop = false;
    let mut ground_swing_hop = false;
    let mut synced_gun_frame = 0;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let bl = &mut b.brolander;

        // `TheBrolander.StartFiring` (`:317-331`): tap-to-swing with fast-cancel
        // at high Quickening charges (`ammo > 3` or `ammo == 5`).
        if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) {
            let ammo = ctx.player.special_ammo;
            if bl.gun_frame <= 0
                || (ammo > 3 && bl.gun_frame < 3)
                || (ammo >= MAX_SPECIAL_AMMO && bl.gun_frame < 4)
            {
                if ctx.player.grounded {
                    ground_swing_hop = true;
                }
                bl.gun_frame = 7;
                bl.gun_counter = 0.0;
                if ctx.player.wall_dir != 0 {
                    do_fire_weapon = true;
                    bl.gun_frame = 4;
                    wall_drag_hop = true;
                }
            }
        }

        // `TheBrolander.RunGun` (`:485-544`): overrides `Blade.RunGun` (no projectile).
        if !bl.zapping && !ctx.player.using_special {
            bl.deflect_energy =
                (bl.deflect_energy + ctx.t * DEFLECT_RECHARGE_RATE).min(DEFLECT_MAX_ENERGY);
            bl.deflect_counter = (bl.deflect_counter - ctx.t).max(0.0);

            if ctx.player.wall_dir == 0 && bl.gun_frame > 0 {
                if bl.deflect_counter > 0.0 {
                    b.deflect_timer = b.deflect_timer.max(bl.deflect_counter);
                }
                bl.gun_counter += ctx.t;
                if bl.gun_counter > 0.033 {
                    bl.gun_counter -= 0.0334;
                    bl.gun_frame -= 1;
                    if bl.gun_frame == 4 {
                        do_fire_weapon = true;
                    }
                    if bl.gun_frame < 0 {
                        bl.gun_frame = 0;
                    }
                }
            }
        }

        synced_gun_frame = bl.gun_frame;
    }

    if ground_swing_hop {
        ctx.player.vel.y = 95.0;
        ctx.player.vel.x += ctx.player.facing * 20.0;
        ctx.player.grounded = false;
    } else if wall_drag_hop {
        ctx.player.vel.y = 50.0;
    }

    if do_fire_weapon {
        fire_weapon(ctx);
    }

    ctx.player.gun_frame = synced_gun_frame;
    ctx.player.was_fire = fire;
    true
}

/// Sword strike at gun frame 4 (`TheBrolander.cs:523, 552-555, 611-680`, `Blade.cs:81-155`).
fn fire_weapon(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let fx = ctx.pos.x + 15.0 * dir;
    let fy = ctx.pos.y + 6.5;
    let ground_dmg = ground_sword_damage(ctx.player.special_ammo);

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brolander.deflect_counter = b.brolander.deflect_energy;
        b.brolander.deflect_energy = 0.0;
        b.deflect_timer = b.deflect_timer.max(b.brolander.deflect_counter.max(0.12));
        b.brolander.has_hit_with_slice = false;
    }

    // `Blade.TryHitWalls` with `TheBrolander.GetSwingAtGroundPosition` (`:629-632`):
    // two 19 px rays at `(fx - 12*dir, fy + 1.5)` and `(fx - 12*dir, fy + 10.5)`.
    let rays = [
        (
            Vec2::new(fx - 12.0 * dir, fy + 1.5),
            Vec2::new(fx + 7.0 * dir, fy + 1.5),
        ),
        (
            Vec2::new(fx - 12.0 * dir, fy + 10.5),
            Vec2::new(fx + 7.0 * dir, fy + 10.5),
        ),
    ];
    let hit_wall = rays
        .into_iter()
        .any(|(from, to)| strike_wall(ctx.grid, ctx.fb, from, to, ground_dmg));

    if hit_wall {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.brolander.has_hit_with_wall = true;
        }
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::TileBreakStone);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: Vec2::new(fx, fy + 1.5),
            },
        );
    } else if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brolander.has_hit_with_wall = false;
    }

    // `TheBrolander.FireWeapon` -> `Blade.FireWeapon(X + 15*dir, Y + 6.5)`
    // (`TheBrolander.cs:524, 676`, `Blade.cs:108`).
    blow_doodads(ctx.fb, ctx.pos + Vec2::new(19.0 * dir, 6.5));
    // `SwingSwordGround` delegates to `SwingSwordEnemies` (`TheBrolander.cs:552-555, 611-627`):
    // 1 base decapitation pass + 1 extra each above 5, 12, and 25 kills.
    let kills = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.brolander.kills)
        .unwrap_or(0);
    let passes = 1 + usize::from(kills > 5) + usize::from(kills > 12) + usize::from(kills > 25);
    let center = ctx.pos + Vec2::new(4.0 * dir, 4.0);
    let half = Vec2::new(14.0, 9.0);
    let force = Vec2::new(100.0 * dir, 100.0);
    for _ in 0..passes {
        spawn_strike(
            ctx.commands,
            "brolander_sword",
            center,
            half,
            ENEMY_SWORD_DAMAGE,
            1,
            force,
        );
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
}

/// Hold-to-channel Quickening lightning storm (`TheBrolander.cs:149-167, 345-445`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let (zapping, punch_active) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| (b.brolander.zapping, b.punch.active))
        .unwrap_or((false, false));

    if !zapping {
        if !ctx.player.using_special {
            return true;
        }
        if ctx.player.special_ammo == 0 || punch_active {
            ctx.player.using_special = false;
            return true;
        }
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            let bl = &mut b.brolander;
            bl.zapping = true;
            bl.zap_frame = 0;
            bl.zap_counter = 0.0;
            bl.zaps = 0;
            bl.zap_angle = 0.0;
            bl.last_zapped = None;
        }
    }

    // Release Special or run out of ammo -> end Quickening immediately.
    if (!ctx.input.special_held && !ctx.input.special_just_pressed) || ctx.player.special_ammo == 0
    {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.brolander.zapping = false;
        }
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
        return true;
    }

    let mut zap_ticks = 0u32;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let bl = &mut b.brolander;
        bl.zap_counter += ctx.t;
        loop {
            let step = if bl.zap_frame < 7 { 0.045 } else { 0.025 };
            if bl.zap_counter < step {
                break;
            }
            bl.zap_counter -= step;
            bl.zap_frame += 1;
            if bl.zap_frame > 3 && bl.zap_frame % 3 == 0 && ctx.player.special_ammo > 0 {
                zap_ticks += 1;
            }
        }
    }

    for _ in 0..zap_ticks {
        if ctx.player.special_ammo == 0 {
            break;
        }
        if let Some(life) = ctx.life.as_deref_mut() {
            life.invuln = life.invuln.max(QUICKENING_INVULN);
        }
        perform_zap(ctx);

        let drained_to_zero = if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            let bl = &mut b.brolander;
            bl.zaps += 1;
            bl.zap_angle = (bl.zap_angle + ZAP_ANGLE_STEP).min(FRAC_PI_2);
            if bl.zaps.is_multiple_of(ZAPS_PER_AMMO) {
                ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                bl.kills = bl.kills.saturating_sub(KILLS_PER_POWER);
                bl.ammo = ctx.player.special_ammo;
            }
            ctx.player.special_ammo == 0
        } else {
            true
        };

        if drained_to_zero {
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                b.brolander.zapping = false;
            }
            ctx.player.using_special = false;
            ctx.player.frame = 0;
            ctx.player.frame_counter = 0.0;
            break;
        }
    }

    true
}

/// Emits one mirrored pair of Quickening `ElectricZap` arcs plus flash, shake,
/// sparks, and close-range plasma cleave (`TheBrolander.cs:387-445`).
fn perform_zap(ctx: &mut BroCtx) {
    let zap_angle = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.brolander.zap_angle)
        .unwrap_or(0.0);
    let num = -zap_angle + zap_angle * 2.0 * next_unit(ctx.rng);
    let start = Vec2::new(ctx.pos.x, ctx.pos.y + 9.0);

    let a1 = num + FRAC_PI_2;
    let dir1 = Vec2::new(a1.cos(), a1.sin());
    let side1 = if dir1.x < 0.0 { -1.0 } else { 1.0 };
    actually_zap(ctx, dir1, start, side1);

    let a2 = -num + FRAC_PI_2;
    let dir2 = Vec2::new(a2.cos(), a2.sin());
    actually_zap(ctx, dir2, start, -side1);

    let next_count = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.brolander.zaps + 1)
        .unwrap_or(1);
    if next_count.is_multiple_of(4) {
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: ctx.pos + Vec2::new(ctx.player.facing * 3.0, 9.0),
            },
        );
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
    if let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(0.2);
    }
    emit_vfx(&mut ctx.fb.vfx, VfxEvent::Lightning { strength: 0.3 });
    if next_count % 3 == 1 {
        spawn_strike(
            ctx.commands,
            "brolander_aura",
            ctx.pos + Vec2::new(0.0, 4.0),
            Vec2::new(20.0, 16.0),
            2,
            8,
            Vec2::ZERO,
        );
    }
}

fn find_nearest_zap_enemy(
    ctx: &BroCtx,
    start: Vec2,
    side: f32,
    avoid: Option<Entity>,
) -> Option<(Entity, Vec2)> {
    let strikes = ctx.fb.strikes.as_deref()?;
    let search_cx = ctx.pos.x - side * 10.0;
    let search_cy = ctx.pos.y + ZAP_RANGE * 0.35;
    let range_x = ZAP_RANGE + 16.0;
    let range_y = ZAP_RANGE * 0.5;

    let mut best: Option<(Entity, Vec2, f32)> = None;
    for &(entity, feet) in &strikes.enemies {
        if Some(entity) == avoid || feet.y <= ctx.pos.y - 16.0 {
            continue;
        }
        let rel_x = (feet.x - search_cx) * side;
        if !(0.0..=range_x).contains(&rel_x) {
            continue;
        }
        if (feet.y - search_cy).abs() > range_y {
            continue;
        }
        let target = feet + Vec2::new(0.0, 9.0);
        let dist = target.distance(start);
        if dist >= ZAP_RANGE + 16.0 {
            continue;
        }
        if best.is_none_or(|(_, _, bd)| dist < bd) {
            best = Some((entity, feet, dist));
        }
    }
    best.map(|(e, f, _)| (e, f))
}

/// Fires one Quickening lightning arc toward the nearest enemy or terrain/sky
/// (`TheBrolander.cs:418-445`).
fn actually_zap(ctx: &mut BroCtx, direction: Vec2, start: Vec2, side: f32) {
    let avoid = ctx
        .fb
        .buffs
        .as_deref()
        .and_then(|b| b.brolander.last_zapped);
    let nearest = find_nearest_zap_enemy(ctx, start, side, avoid);
    let seed = next_seed(ctx.rng);

    let mut next_last = None;
    if let Some((enemy, feet)) = nearest {
        let target_body = feet + Vec2::new(0.0, 9.0);
        let delta = target_body - start;
        let mag = delta.length();
        let los_end = if mag > 8.0 {
            start + delta * ((mag - 8.0) / mag)
        } else {
            target_body
        };
        if let Some((tx, ty, hit_pos)) =
            sweep_hit_solid_cell(ctx.grid, start, los_end, Vec2::splat(1.0))
        {
            damage_single_cell(ctx.grid, ctx.fb, tx, ty, hit_pos, ZAP_DAMAGE);
            spawn_zap(ctx.commands, start, hit_pos, BROLANDER_ZAP, seed);
        } else {
            next_last = Some(enemy);
            spawn_zap(ctx.commands, start, target_body, BROLANDER_ZAP, seed);
            spawn_strike(
                ctx.commands,
                "brolander_zap",
                target_body,
                Vec2::new(10.0, 12.0),
                ZAP_DAMAGE,
                1,
                Vec2::ZERO,
            );
        }
    } else if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(
        ctx.grid,
        start,
        start + direction * ZAP_RANGE,
        Vec2::splat(1.0),
    ) {
        damage_single_cell(ctx.grid, ctx.fb, tx, ty, hit_pos, ZAP_DAMAGE);
        spawn_zap(ctx.commands, start, hit_pos, BROLANDER_ZAP, seed);
    } else {
        spawn_zap(
            ctx.commands,
            start,
            start + direction * (ZAP_RANGE * 0.8),
            BROLANDER_ZAP,
            seed,
        );
    }

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.brolander.last_zapped = next_last;
    }
}

/// Starts Brolander's punch melee (`TheBrolander.cs:691-733`, `meleeType = 1`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    if ctx.fb.buffs.as_deref().is_some_and(|b| b.brolander.zapping) {
        return true;
    }
    let params = punch_params(ctx.player.special_ammo);
    punch::start_punch(ctx, &params);
    true
}

/// Steps Brolander's punch melee and fires the charged electric shock zap on
/// FL3 when `punch_charge > 1.5` (`TheBrolander.cs:691-733`).
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    let pre_strike = if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        if ctx.input.melee_just_pressed && b.punch.active && b.punch.frame >= 4 {
            b.punch.followup = true;
        }
        b.punch.active && b.punch.frame < 3
    } else {
        false
    };

    let params = punch_params(ctx.player.special_ammo);
    punch::tick_punch(ctx, &params);

    let fire_shock = ctx.fb.buffs.as_deref_mut().is_some_and(|b| {
        if pre_strike && b.punch.active && b.punch.frame >= 3 && b.brolander.punch_charge > 1.5 {
            b.brolander.punch_charge = 0.0;
            true
        } else {
            false
        }
    });

    if fire_shock {
        let dir = ctx.player.facing;
        let base = ctx.pos + Vec2::new(8.0 * dir, 0.0);
        let seed = next_seed(ctx.rng);
        spawn_zap(
            ctx.commands,
            base + Vec2::new(0.0, 10.0),
            base + Vec2::new(17.0 * dir, 4.0),
            BROLANDER_ZAP,
            seed,
        );
        spawn_strike(
            ctx.commands,
            "brolander_shock_punch",
            base,
            Vec2::new(22.0, 14.0),
            1,
            8,
            Vec2::new(100.0 * dir, 50.0),
        );
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::Lightning { strength: 0.3 });
    }
}

/// Body sprite override for Quickening (`(FL, 10)` / `(7 + (FL-7)%3, 10)`) and
/// shared punch melee (`TheBrolander.cs:345-360`, `BroBase.cs:870`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.brolander.zapping {
        let fl = b.brolander.zap_frame.max(0) as usize;
        let col = if fl < 7 { fl } else { 7 + (fl - 7) % 3 };
        return Some(BodyLook {
            sheet: None,
            cell: (col, 10),
        });
    }
    if b.punch.active {
        return Some(BodyLook {
            sheet: None,
            cell: punch::punch_cell(b),
        });
    }
    None
}

/// Gun sprite override (`TheBrolander.cs:105-108, 348`): `+3 px` offset, hidden
/// during Quickening and punch melee (C5).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let bl = &b.brolander;
    let hidden = player.using_special
        || bl.zapping
        || b.punch.active
        || player.on_ladder
        || (player.wall_dir != 0 && bl.gun_frame <= 0);
    let cell = if bl.gun_frame > 0 {
        (bl.gun_frame.clamp(0, 7) as usize, 0)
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
        offset: Vec2::new(GUN_X_OFFSET, 0.0),
        hidden,
    }
}

/// Intercepts death in `update_player_life` when `special_ammo >= 2` so no life
/// is deducted while Brolander waits 2.6 s to resurrect (`TheBrolander.cs:793-801`).
pub(crate) fn intercept_death(
    b: &mut ActiveSpecialBuffs,
    life: &mut PlayerLife,
    player: &mut Player,
) -> bool {
    b.brolander.zapping = false;
    player.using_special = false;
    punch::cancel_punch(b);
    if player.special_ammo >= 2 {
        if !b.brolander.resurrecting {
            b.brolander.resurrecting = true;
            b.brolander.resurrect_timer = 0.0;
            b.brolander.level_up_zap_time = RESURRECT_DURATION + 0.5;
            b.brolander.level_up_zap_counter = 0.0;
        }
        life.hit_applied = false;
        true
    } else {
        b.brolander.resurrecting = false;
        b.brolander.resurrect_timer = 0.0;
        false
    }
}

/// Advances the 2.6 s resurrection countdown and sky lightning while dead with
/// 2 or more Quickening charges (`TheBrolander.cs:200-256`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if ctx.player.special_ammo < 2 {
        ctx.player.using_special = false;
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.brolander.zapping = false;
            b.brolander.resurrecting = false;
            b.brolander.resurrect_timer = 0.0;
            punch::cancel_punch(b);
        }
        return;
    }

    // Settle airborne corpse onto solid ground while charging resurrection.
    if ctx.pos.y > -TILE * 3.0 {
        if ctx.player.grounded && !standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x) {
            ctx.player.grounded = false;
        }
        if !ctx.player.grounded {
            ctx.player.vel.x *= (1.0 - ctx.t * 10.0).max(0.0);
            ctx.player.vel.y = (ctx.player.vel.y - GRAVITY * ctx.t).max(-400.0);
            let (moved, _, hit_y) =
                move_and_collide(ctx.grid, ctx.pos, TERRAIN_HALF, ctx.player.vel * ctx.t);
            ctx.pos = moved;
            if (hit_y && ctx.player.vel.y < 0.0)
                || standing_on_solid(ctx.grid, moved, TERRAIN_HALF.x)
            {
                ctx.player.grounded = true;
                ctx.player.vel = Vec2::ZERO;
            }
        }
    }

    let mut spawn_sky_zap = false;
    let mut do_zap_puff = false;
    let mut do_aura = false;
    let mut finish_resurrect = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        punch::cancel_punch(b);
        let bl = &mut b.brolander;
        bl.zapping = false;
        ctx.player.using_special = false;
        if !bl.resurrecting {
            bl.resurrecting = true;
            bl.resurrect_timer = 0.0;
            bl.level_up_zap_time = RESURRECT_DURATION + 0.5;
            bl.level_up_zap_counter = 0.0;
        }
        bl.resurrect_timer += ctx.t;
        bl.level_up_zap_time = 1.0;
        bl.level_up_zap_counter += ctx.t * 0.5;
        if bl.level_up_zap_counter > 0.2 {
            bl.level_up_zap_counter -= 0.2;
            do_zap_puff = true;
            if bl.resurrect_timer > 0.5 {
                spawn_sky_zap = true;
            }
            bl.level_up_zap_count += 1;
            if bl.level_up_zap_count.is_multiple_of(2) {
                do_aura = true;
            }
        }
        if bl.resurrect_timer >= RESURRECT_DURATION {
            finish_resurrect = true;
            bl.resurrecting = false;
            bl.resurrect_timer = 0.0;
            bl.kills = 0;
            bl.ammo = 0;
            bl.level_up_zap_time = 1.0;
            bl.level_up_zap_counter = 0.0;
        }
    }

    if spawn_sky_zap {
        let ang = -std::f32::consts::PI * 0.4
            + std::f32::consts::PI * 0.8 * next_unit(ctx.rng)
            + FRAC_PI_2;
        let dir = Vec2::new(ang.cos(), ang.sin());
        let body = Vec2::new(ctx.pos.x, ctx.pos.y + 9.0);
        let seed = next_seed(ctx.rng);
        spawn_zap(
            ctx.commands,
            body + dir * ZAP_RANGE,
            body,
            BROLANDER_ZAP,
            seed,
        );
    }

    if do_zap_puff {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
        if do_aura {
            spawn_strike(
                ctx.commands,
                "brolander_aura",
                ctx.pos + Vec2::new(0.0, 4.0),
                Vec2::new(14.0, 10.0),
                3,
                8,
                Vec2::ZERO,
            );
        }
    }

    if finish_resurrect {
        if let Some(life) = ctx.life.as_deref_mut() {
            life.dead = false;
            life.hit_applied = false;
            life.timer = 0.0;
            life.invuln = RESURRECT_INVULN;
        }
        ctx.player.vel = Vec2::new(0.0, RESURRECT_JUMP_VY);
        ctx.player.grounded = false;
        ctx.player.special_ammo = 0;
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ElectricSparks {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(0.0, 9.0),
            },
        );
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.3);
        }
    }
}
