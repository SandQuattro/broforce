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

mod quickening;
mod resurrect;
mod sword;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::brade::{HERO_FADER, fader_trail};
use crate::player::bros::electric_zap::{BROLANDER_ZAP, spawn_zap};
use crate::player::bros::punch::{self, PunchParams};
use crate::player::bros::{BodyLook, BroCtx, GunLook, Motion, spawn_strike};
use crate::player::movement::body_frame_with_flags;
use crate::player::{Action, ActiveSpecialBuffs, BODY_SIZE, Player};
use crate::vfx::{VfxEvent, emit_vfx};

pub(crate) use quickening::run_special;
pub(crate) use resurrect::{intercept_death, run_dead};
pub(crate) use sword::run_primary;

pub const ID: usize = 31;
const MAX_SPECIAL_AMMO: u8 = 5;
const KILLS_PER_POWER: u32 = 5;
const GUN_X_OFFSET: f32 = 3.0;
const ZAP_RANGE: f32 = 100.0;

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
