//! **Toll Broad (`id = 46`)** — exact 1-to-1 parity module for Toll Broad's
//! AA-12 dragon's-breath shotgun (`fire_dragon_breath`, shared with `BroMax`
//! `id = 23`), close-range blast + enemy-bullet clearing, per-unit
//! `DragonPellet` tracking, `BroBase` combat knife melee, and three-wave
//! `GrenadeCluster` incendiary special (implemented in `specials.rs`).
//!
//! Sources:
//! - `TollBroad.cs:8-19` (`Awake`, `UseFire`: muzzle `(X + 10*dir, Y + 8)`,
//!   `xs = 300*dir`, `ys = Random.Range(-20, 20)`, `PlayAttackSound`,
//!   `fireDelay = 0.4f`)
//! - `TollBroad.cs:21-50` (`FireWeapon`: `gunFrame = 5`, `gunCounter = 0`,
//!   sparks + medium muzzle flash at `(x + 1, y + 1)`, close `HitUnits` 1 fire
//!   damage half `(18, 12)` at `+13*dir` and 3 explosion damage half `(11, 12)`
//!   at `+5*dir` force `(600*dir, ys + 90)`, `DamageGround` 15/10/7/5 radius 4
//!   at `+4/+10/+16/+22*dir`, `HitProjectiles` radius 10 at `(+7*dir, +10)` and
//!   `(+21*dir, +10)`, four `flameProjectiles` + one main
//!   `FlameShotgunProjectile` at `+6*dir`)
//! - `FlameShotgunProjectile.cs:11-48` (`Start`, `Update` flame puff every
//!   `> 8 px` at `(X, Y + 6)`, `HitUnits` 3 explosion damage per unit with
//!   knock `(xI, 120)` and `alreadyHit` per-unit list)
//! - `FlameBullet.cs:56-64` (`HitUnits`: `penetrates: true`, `knock: false`,
//!   destroys on hit)
//! - `GrenadeCluster.cs:6-41` (`wavesOfClusters = 3`, `waveDelay = 0.2`,
//!   `forceM = 0.5` growing `× 1.6`, 3 children per wave at
//!   `PI/2 + (±0.1, -0.2..-0.5, +0.2..+0.5)`, speed `200 + (40..115) * forceM`,
//!   final wave calls `base.Death()`)
//! - `GrenadeMolotovFire.cs:11-95` (`Bounce` -> `Death`, 1 fire damage radius
//!   24, `BurnGround` radius 15, fire puffs)
//! - `TestVanDammeAnim.cs:6123-6136, 6618-6645, 9535-9546` (`StartFiring`,
//!   `RunFiring`, `RunGun` `0.0334 s` step)
//! - `TollBroad` prefab (`fireRate = 0.1`, `originalSpecialAmmo = 3`,
//!   `meleeType = 0` combat knife, `flameProjectiles` lives `0.35 / 0.36 / 0.35`
//!   with prefab damage `1`, main `FlameShotgunProjectile` life `0.15`,
//!   `GrenadeCluster` damage `25`, range `35`)
//!
//! Original quirks preserved:
//! - `TollBroad.cs:41-45`: the 3rd `flameProjectiles` spawn omits `projectile =`
//!   before `ProjectileController.SpawnProjectileLocally(...)`, so line 44 calls
//!   `projectile.SetDamage(5)` on pellet 2 a second time and leaves pellet 3 at
//!   its prefab damage `1`.
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`TollBroad.cs:17`, no wildlife entities)
//! - `FullScreenFlashEffect.FlashHot` (`TollBroad.cs:25`, no warm fullscreen
//!   tint post-process)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::spawn_primary_shot;
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, GUN_ANIM_STEP, Player};
use super::{BroCtx, GunLook, damage_ground_range, spawn_strike};

pub(crate) const MUZZLE_OFFSET_X: f32 = 10.0;
pub(crate) const MUZZLE_OFFSET_Y: f32 = 8.0;
const BASE_SPEED_X: f32 = 300.0;
pub(crate) const FIRE_DELAY: f32 = 0.4;
const GUN_RECOIL_FRAME: i32 = 5;

const FLAME_PELLET_LIVES: [f32; 3] = [0.35, 0.36, 0.35];
const MAIN_PROJECTILE_LIFE: f32 = 0.15;
pub(crate) const MAIN_UNIT_DAMAGE: i32 = 3;
pub(crate) const MAIN_KNOCK_Y: f32 = 120.0;
pub(crate) const PUFF_DISTANCE: f32 = 8.0;

/// Per-bro runtime state for Toll Broad (`id = 46`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TollBroadState {
    pub fire_delay: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    /// Two `Map.HitProjectiles` centres (`+7*dir`, `+21*dir` at `origin.y + 10`)
    /// queued by [`fire_dragon_breath`] and cleared on `update_special_buffs`.
    pub bullet_clear: Option<[Vec2; 2]>,
}

/// Per-shot state for Toll Broad / Bro Max dragon's-breath pellets: tracks units
/// already hit (`FlameShotgunProjectile.alreadyHit`) so each pellet hits each
/// unit at most once, and tracks distance since the last flame puff (`> 8 px`).
#[derive(Component, Debug, Clone, Default)]
pub struct DragonPellet {
    pub hit: Vec<Entity>,
    pub puff_dist: f32,
}

fn next_unit(rng: &mut u32) -> f32 {
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn pick_flame_life(rng: &mut u32) -> f32 {
    let idx = ((next_unit(rng) * FLAME_PELLET_LIVES.len() as f32) as usize)
        .min(FLAME_PELLET_LIVES.len() - 1);
    FLAME_PELLET_LIVES[idx]
}

/// Executes `TollBroad.FireWeapon` (`TollBroad.cs:21-50`): close-range fire &
/// blast strikes, 4 terrain damage probes, 2 enemy-bullet clearing zones, 4
/// `flameProjectiles`, and 1 main `FlameShotgunProjectile`. Shared with
/// `BroMax` (`id = 23`).
pub(crate) fn fire_dragon_breath(ctx: &mut BroCtx, origin: Vec2) {
    let dir = ctx.player.facing;
    let xs = BASE_SPEED_X * dir;
    let ys = next_unit(ctx.rng) * 40.0 - 20.0;

    ctx.player.gun_frame = GUN_RECOIL_FRAME;
    ctx.player.gun_counter = 0.0;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = if ctx.def.id == 23 {
            &mut b.bro_max.shotgun
        } else {
            &mut b.toll_broad
        };
        st.gun_frame = GUN_RECOIL_FRAME;
        st.gun_counter = 0.0;
        st.bullet_clear = Some([
            origin + Vec2::new(7.0 * dir, 10.0),
            origin + Vec2::new(21.0 * dir, 10.0),
        ]);
    }

    // Close blast unit hits (`TollBroad.cs:29-30`).
    spawn_strike(
        ctx.commands,
        "toll_broad_fire",
        origin + Vec2::new(13.0 * dir, 0.0),
        Vec2::new(18.0, 12.0),
        1,
        1,
        Vec2::new(xs * 2.0, ys),
    );
    spawn_strike(
        ctx.commands,
        "toll_broad_blast",
        origin + Vec2::new(5.0 * dir, 0.0),
        Vec2::new(11.0, 12.0),
        3,
        16,
        Vec2::new(600.0 * dir, ys + 90.0),
    );

    // Close blast terrain erosion (`TollBroad.cs:31-34`).
    for (dx, dmg) in [(4.0_f32, 15), (10.0, 10), (16.0, 7), (22.0, 5)] {
        damage_ground_range(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            origin + Vec2::new(dx * dir, 0.0),
            4.0,
            dmg,
        );
    }

    // VFX & SFX (`TollBroad.cs:16, 26-28`).
    emit_sfx(&mut ctx.fb.sfx, Sfx::Shotgun);
    let flash_pos = origin + Vec2::new(1.0, 1.0);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: flash_pos,
            facing: dir,
        },
    );
    emit_vfx(&mut ctx.fb.vfx, VfxEvent::BarrelSparks { pos: flash_pos });
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::FlamePuff {
            pos: origin + Vec2::new(dir * 4.0, 0.0),
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ShellCasing {
            pos: origin - Vec2::new(dir * 6.0, 0.0),
            facing: dir,
        },
    );

    let image = ctx.sprites.projectile.clone();
    let facing_left = dir < 0.0;
    let base_def = ctx.def.projectile;

    // Four `flameProjectiles` (`TollBroad.cs:39-46`).
    // Pellet 3 intentionally retains prefab damage 1 because `TollBroad.cs:43-44`
    // omits assigning `projectile =` and calls `SetDamage(5)` on pellet 2 again.
    let pellets: [(f32, f32, i32); 4] = [
        (0.66 * xs * 0.9, ys + 2.0 + next_unit(ctx.rng) * 15.0, 3),
        (0.66 * xs * 0.9, ys - 2.0 - next_unit(ctx.rng) * 15.0, 5),
        (0.66 * xs * 0.85, ys - 40.0 - next_unit(ctx.rng) * 35.0, 1),
        (0.33 * xs * 0.9, ys - next_unit(ctx.rng) * 15.0, 5),
    ];
    for (vx, vy, dmg) in pellets {
        let mut pdef = base_def;
        pdef.class = "FlameBullet";
        pdef.damage = dmg;
        pdef.life = pick_flame_life(ctx.rng);
        let e = spawn_primary_shot(
            ctx.commands,
            origin,
            Vec2::new(vx, vy),
            pdef,
            1,
            image.clone(),
            Color::WHITE,
            facing_left,
        );
        ctx.commands.entity(e).insert(DragonPellet::default());
    }

    // Main `FlameShotgunProjectile` at `+6*dir` (`TollBroad.cs:47-48`).
    let mut main_def = base_def;
    main_def.class = "FlameShotgunProjectile";
    main_def.damage = 5;
    main_def.life = MAIN_PROJECTILE_LIFE;
    let main_pos = origin + Vec2::new(6.0 * dir, 0.0);
    let main_vel = Vec2::new(xs * 1.2, ys - 2.0 - next_unit(ctx.rng) * 15.0);
    let main_entity = spawn_primary_shot(
        ctx.commands,
        main_pos,
        main_vel,
        main_def,
        16,
        image,
        Color::WHITE,
        facing_left,
    );
    ctx.commands
        .entity(main_entity)
        .insert(DragonPellet::default());
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::FlamePuff {
            pos: main_pos + Vec2::new(0.0, 6.0),
        },
    );
}

/// Steps `TollBroad` gun recoil animation (`TestVanDammeAnim.RunGun`,
/// `TestVanDammeAnim.cs:9535-9546`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.toll_broad;
        if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
            }
        }
        ctx.player.gun_frame = st.gun_frame;
        ctx.player.gun_counter = st.gun_counter;
    }
}

/// Handles `TollBroad` primary firing (`TollBroad.cs:13-50`,
/// `TestVanDammeAnim.cs:6123-6136, 6618-6645`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let knife_busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active);
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.toll_broad.fire_delay > 0.0
    {
        b.toll_broad.fire_delay = (b.toll_broad.fire_delay - ctx.t).max(0.0);
    }

    let can_fire = !ctx.player.on_ladder
        && ctx.player.wall_dir == 0
        && !ctx.player.using_special
        && !knife_busy;
    let fire = can_fire && ctx.input.fire_held;
    let fire_rate = if ctx.def.fire_rate > 0.0 {
        ctx.def.fire_rate
    } else {
        0.1
    };
    let delay = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.toll_broad.fire_delay)
        .unwrap_or(0.0);

    // `TestVanDammeAnim.StartFiring`: pre-load `fireCounter = fireRate` when
    // `fireDelay <= 0` and `fireRate < 0.3` so the first tap fires immediately.
    if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) && delay <= 0.0 {
        ctx.player.fire_counter = fire_rate;
    }
    if !fire || delay > 0.0 {
        return true;
    }

    ctx.player.fire_counter += ctx.t;
    if ctx.player.fire_counter >= fire_rate {
        ctx.player.fire_counter -= fire_rate;
        let origin = ctx.pos + Vec2::new(ctx.player.facing * MUZZLE_OFFSET_X, MUZZLE_OFFSET_Y);
        fire_dragon_breath(ctx, origin);
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.toll_broad.fire_delay = FIRE_DELAY;
        }
    }
    true
}

/// Gun sprite override: hidden during knife melee, special throw, ladder, and
/// wall climb/drag (C5); otherwise renders recoil frames `5..=1` on row 0.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden =
        player.using_special || b.rambro_knife_active || player.on_ladder || player.wall_dir != 0;
    let cell = if b.toll_broad.gun_frame > 0 {
        (b.toll_broad.gun_frame.clamp(0, 7) as usize, 0)
    } else if player.action == Action::DuckRun {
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
        offset: Vec2::ZERO,
        hidden,
    }
}

/// Resets transient Toll Broad state on death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.toll_broad = TollBroadState::default();
    }
}
