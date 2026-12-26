//! **Brominator (`id = 10`, `Brominator.cs` + `Brominator.prefab`)** & shared
//! minigun logic for **BroCaesar (`id = 44`, `BroCeasar.cs`)** — exact 1-to-1
//! parity module.
//!
//! Extracted from `Brominator.cs` and serialized `Brominator.prefab` /
//! `Bullet Brominator.prefab`:
//! - **Primary (Minigun — `RunGun` / `RunFiring` / `FireWeapon`):**
//!   - Spin-up delay `miniGunFireDelay = 0.35 s` (`0.35 / 3 = 0.1167 s` in
//!     T-800 Metal Mode; `0.45 s` for BroCaesar), playing `MinigunWindup2` on
//!     press and `MiniGunWindown` on release with `1.5 s` decelerating spin-down.
//!   - Exact `10_gun.rgba` row 0 frames (`RunGun`): `cols 7..=8` winding up &
//!     spinning down, `cols 3..=6` firing muzzle flashes, `cols 3 -> 2 -> 1 -> 0`
//!     recoil decay on release.
//!   - Fires `Bullet Brominator` (`damage = 2`, `life = 0.30 s`) at `0.033 s`
//!     (`30 rps`), ejects spinning brass `ShellCasing`s, and ramps
//!     `pushBackForceM` (`1.0 -> 12.0` at `+6/s`):
//!     - Human mode: backward kickback + midair upward lift (`clamp(3*M, 3, 16)`).
//!     - **T-800 Metal Mode:** heavier recoil without midair hover lift, AND
//!       holding forward overrides recoil (`AddSpeedLeft/Right` clamps blast to
//!       `0.12 * speed`) so T-800 marches forward unstoppably while firing!
//! - **Special (T-800 Metal Mode — `UseSpecialRPC` / `Update`):**
//!   - Cannot re-spend ammo while already in Metal Mode (`if (!brominatorMode)`).
//!   - `5.5 s` full metallic T-800 endoskeleton (`10_metal_body.rgba`,
//!     `10_metal_gun.rgba`, `avatar_10_metal.rgba`), `0.7×` heavy march speed,
//!     `1/3` minigun spin-up, full damage immunity while active, and `0.5 s`
//!     invulnerability grace period (`SetInvulnerable(0.5f)`) upon reverting.
//! - **Custom Melee (`meleeType = 10` — `AnimateBronanPunch` / `MakeSmashBlast`):**
//!   - **Ground Uppercut:** alternates `row 8` / `row 9` (`cols 24..=31`),
//!     combo follow-up chaining (`meleeFollowUp`), impact pause on frame 4,
//!     strikes at frame 3 (`damage = 4`, launching Mooks skyward at `+750 px/s`,
//!     carving adjacent terrain / breaking cages).
//!   - **Airborne T-800 Meteor Smash:** `row 10` (`cols 24..=31`), accelerates
//!     downward (`yI -= 1100*t`, `maxFallSpeed = -520`) holding frame 4 until
//!     impact; landing triggers `MakeSmashBlast` (`25 px` / `15 dmg` floor
//!     crater, `64 px` / `10 dmg` crush shockwave, distortion ring, `0.2 s`
//!     invulnerability, and `0.2 s` superhero landing hold).

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, damage_terrain_cell, schedule_bridge_crumble,
    schedule_collapse_above, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::{spawn_primary_shot, spread_next};
use super::super::*;

/// Serialized `Brominator.prefab` & `Brominator.cs` constants.
pub(crate) const BROMINATOR_WINDUP: f32 = 0.35;
pub(crate) const BROCAESAR_WINDUP: f32 = 0.45;
pub(crate) const METAL_DURATION: f32 = 5.5;
pub(crate) const METAL_END_INVULN: f32 = 0.5;
pub(crate) const MELEE_FRAME_STEP: f32 = 0.0334;
pub(crate) const UPPERCUT_DAMAGE: i32 = 4;
pub(crate) const UPPERCUT_LAUNCH_VY: f32 = 750.0;
pub(crate) const SMASH_EXTRA_GRAVITY: f32 = 1100.0;
pub(crate) const SMASH_MAX_FALL: f32 = -520.0; // -400 * 1.3
pub(crate) const SMASH_GROUND_RANGE: f32 = 25.0;
pub(crate) const SMASH_GROUND_DAMAGE: i32 = 15;
pub(crate) const SMASH_CRUSH_RANGE: f32 = 64.0;
pub(crate) const SMASH_CRUSH_DAMAGE: i32 = 10;
pub(crate) const SMASH_LAND_INVULN: f32 = 0.2;

/// Activates Brominator's `5.5 s` T-800 Metal Mode (`Brominator.UseSpecialRPC`).
pub(crate) fn activate_metal_mode(
    fb: &mut PlayerFeedback,
    life: Option<&mut PlayerLife>,
    origin: Vec2,
    sign: f32,
) {
    emit_sfx(&mut fb.sfx, Sfx::Shotgun);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin,
            facing: sign,
        },
    );
    if let Some(b) = fb.buffs.as_deref_mut() {
        b.metal_timer = METAL_DURATION;
    }
    if let Some(l) = life {
        l.invuln = l.invuln.max(METAL_DURATION + METAL_END_INVULN);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_minigun_firing(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    rng: &mut u32,
    new_pos: Vec2,
    fire: bool,
    fire_rate: f32,
    metal_on: bool,
    t: f32,
) {
    let base_windup = if def.id == 44 {
        BROCAESAR_WINDUP
    } else {
        BROMINATOR_WINDUP
    };
    let windup_target = if metal_on {
        base_windup / 3.0
    } else {
        base_windup
    };
    let mut should_fire_bullets = false;
    let mut pushback = 1.0_f32;
    if let Some(b) = fb.buffs.as_deref_mut() {
        if fire {
            if !player.was_fire {
                b.minigun_delay = windup_target;
                b.minigun_pushback = 1.0;
                emit_sfx(&mut fb.sfx, Sfx::MinigunWindup);
            }
            b.minigun_wind_down = 1.5;
            b.minigun_wind_counter += t;
            while b.minigun_wind_counter >= 0.0334 {
                b.minigun_wind_counter -= 0.0334;
                b.minigun_wind_frame = b.minigun_wind_frame.wrapping_add(1);
            }
            if b.minigun_delay > 0.0 {
                b.minigun_delay = (b.minigun_delay - t).max(0.0);
                player.fire_counter = 0.0;
            } else {
                should_fire_bullets = true;
                b.minigun_pushback = (b.minigun_pushback + 6.0 * t).clamp(1.0, 12.0);
                pushback = b.minigun_pushback;
            }
        } else {
            if player.was_fire {
                emit_sfx(&mut fb.sfx, Sfx::MinigunWinddown);
            }
            b.minigun_pushback = 1.0;
            b.minigun_delay = windup_target;
            if player.gun_frame == 0 && b.minigun_wind_down > 0.0 {
                b.minigun_wind_down = (b.minigun_wind_down - t).max(0.0);
                b.minigun_wind_counter += t * b.minigun_wind_down;
                while b.minigun_wind_counter >= 0.0667 {
                    b.minigun_wind_counter -= 0.0667;
                    b.minigun_wind_frame = b.minigun_wind_frame.wrapping_add(1);
                }
            }
        }
    } else if fire {
        should_fire_bullets = true;
    }

    if should_fire_bullets {
        let mut pdef = def.projectile;
        if def.id == 10 {
            // Serialized `Bullet Brominator.prefab`: `damage = 2`, `life = 0.30 s`.
            pdef.damage = 2;
            pdef.life = 0.30;
        }
        player.fire_counter += t;
        while player.fire_counter >= fire_rate {
            player.fire_counter -= fire_rate;
            player.gun_frame = 3;
            player.gun_counter = 0.0;
            let muzzle_y = if player.ducking { 6.0 } else { 8.0 };
            let jitter_y = spread_next(rng) * 0.14;
            let origin = new_pos + Vec2::new(player.facing * 12.0, muzzle_y + jitter_y);
            let vel = Vec2::new(player.facing * BULLET_SPEED, spread_next(rng) * 2.5);
            spawn_primary_shot(
                commands,
                origin,
                vel,
                pdef,
                1,
                sprites.projectile.clone(),
                Color::WHITE,
                player.facing < 0.0,
            );
            // `Brominator.FireWeapon` + `AddSpeedLeft/Right`:
            // - Human mode: ramping backward kickback + midair upward lift.
            // - Metal mode: no midair hover lift (heavy T-800), and holding forward
            //   clamps backward recoil so T-800 marches forward unstoppably!
            let pressing_forward = input.move_x * player.facing > 0.1;
            if metal_on && pressing_forward {
                let metal_march = def.speed * 0.7;
                let min_forward = metal_march * 0.55;
                player.vel.x = (player.vel.x - player.facing * (2.5 * pushback))
                    .clamp(-metal_march, metal_march);
                if player.vel.x * player.facing < min_forward {
                    player.vel.x = player.facing * min_forward;
                }
            } else {
                let mult = if metal_on { 12.0 } else { 9.5 };
                let max_slide = if player.grounded { 160.0 } else { 220.0 };
                player.vel.x =
                    (player.vel.x - player.facing * (mult * pushback)).clamp(-max_slide, max_slide);
            }
            if !metal_on && !player.grounded {
                player.vel.y = (player.vel.y + (3.0 * pushback).clamp(3.0, 16.0)).min(220.0);
            }
            emit_sfx(&mut fb.sfx, Sfx::BroPrimary);
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::MuzzleFlash {
                    pos: origin,
                    facing: player.facing,
                },
            );
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::ShellCasing {
                    pos: origin - Vec2::new(player.facing * 5.0, 0.0),
                    facing: player.facing,
                },
            );
        }
    }
}

/// Exact `Brominator.RunGun` / `BroCeasar.RunGun` sprite frames on `10_gun.rgba` row 0:
/// - Winding up (`fire && delay > 0`): `cols 7..=8`
/// - Firing (`fire && delay <= 0`): `cols 3..=6`
/// - Post-fire recoil decay (`!fire && gun_frame > 0`): `gun_frame` (`3 -> 2 -> 1 -> 0`)
/// - Spinning down (`!fire && wind_down > 0`): `cols 7..=8`
pub(crate) fn minigun_gun_frame(
    player: &Player,
    b: &ActiveSpecialBuffs,
    fire: bool,
) -> (usize, usize) {
    if fire && b.minigun_delay > 0.0 {
        (7 + (b.minigun_wind_frame % 2), 0)
    } else if fire && b.minigun_delay <= 0.0 {
        (3 + (b.minigun_wind_frame % 4), 0)
    } else if player.gun_frame > 0 {
        (player.gun_frame.clamp(0, 3) as usize, 0)
    } else if b.minigun_wind_down > 0.0 {
        (7 + (b.minigun_wind_frame % 2), 0)
    } else {
        (0, 0)
    }
}

/// `Brominator.StartCustomMelee`: starts either an alternating Ground Uppercut
/// (`row 8` / `row 9`, `cols 24..=31`) or an Airborne T-800 Meteor Smash (`row 10`,
/// `cols 24..=31`). Tapping melee again before frame 4 chains a follow-up punch.
pub(crate) fn start_custom_melee(player: &Player, fb: &mut PlayerFeedback) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if b.brominator_melee_active && !b.brominator_melee_smashing && b.brominator_melee_frame <= 4 {
        b.brominator_melee_followup = true;
        return;
    }
    let smashing = !player.grounded && !player.on_ladder;
    b.brominator_punch_alt = !b.brominator_punch_alt;
    b.brominator_melee_active = true;
    b.brominator_melee_smashing = smashing;
    b.brominator_melee_frame = 0;
    b.brominator_melee_counter = -0.05;
    b.brominator_melee_row = if smashing {
        10
    } else if b.brominator_punch_alt {
        8
    } else {
        9
    };
    b.brominator_melee_hit = false;
    b.brominator_melee_followup = false;
    b.brominator_smash_blasted = false;
    emit_sfx(&mut fb.sfx, Sfx::Melee);
}

/// Applies `Brominator.RunCustomMeleeMovement` airborne meteor-smash acceleration
/// (`maxFallSpeed * 1.3`, `yI -= 1100 * t`, horizontal damping) prior to terrain step.
pub(crate) fn apply_smash_gravity(player: &mut Player, b: &ActiveSpecialBuffs, t: f32) {
    if !b.brominator_melee_active || !b.brominator_melee_smashing || player.grounded {
        return;
    }
    if b.brominator_melee_frame > 2 {
        player.vel.y = (player.vel.y - SMASH_EXTRA_GRAVITY * t).max(SMASH_MAX_FALL);
    }
    player.vel.x *= (1.0 - 6.0 * t).max(0.0);
}

/// Steps Brominator's Ground Uppercut (`AnimateBronanPunch` / `PerformUpperCut`)
/// and Airborne T-800 Meteor Smash (`AnimateCustomMelee` / `MakeSmashBlast`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_custom_melee(
    commands: &mut Commands,
    player: &Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    life: Option<&mut PlayerLife>,
    feet: Vec2,
    t: f32,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if !b.brominator_melee_active {
        return;
    }

    b.brominator_melee_counter += t;
    while b.brominator_melee_counter >= MELEE_FRAME_STEP {
        b.brominator_melee_counter -= MELEE_FRAME_STEP;
        b.brominator_melee_frame += 1;

        if !b.brominator_melee_smashing {
            // `AnimateBronanPunch`: impact pause on frame 4.
            if b.brominator_melee_frame == 4 {
                b.brominator_melee_counter = -0.066;
            }
        } else {
            // `AnimateCustomMelee` (airborne meteor smash): hold frame 4 until ground impact.
            if b.brominator_melee_frame == 4 && !player.grounded {
                b.brominator_melee_counter -= 0.05;
            }
            if b.brominator_melee_frame > 4 && !player.grounded {
                b.brominator_melee_frame = 4;
            }
        }
    }

    if !b.brominator_melee_smashing {
        // Ground Uppercut hit on frame 3 (`PerformUpperCut`).
        if b.brominator_melee_frame >= 3 && !b.brominator_melee_hit {
            b.brominator_melee_hit = true;
            let hit_pos = feet + Vec2::new(player.facing * 8.0, 8.0);
            let uppercut_def = bro_defs::ProjectileDef {
                class: "BrominatorUppercut",
                sprite: None,
                frame_w: 16.0,
                frame_h: 16.0,
                frames: 1,
                draw_w: 16.0,
                draw_h: 16.0,
                damage: UPPERCUT_DAMAGE,
                life: 0.06,
                size: 12.0,
                affect_scenery: false,
                wide: true,
                horizontal: false,
                explode_range: 0.0,
                gravity: 0.0,
                bounce_x: 0.0,
                bounce_y: 0.0,
                friction: 0.0,
                max_penetrations: 1,
            };
            commands.spawn((
                Bullet {
                    vel: Vec2::new(player.facing * 10.0, UPPERCUT_LAUNCH_VY),
                    life: uppercut_def.life,
                    anim_time: 0.0,
                    def: uppercut_def,
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Sprite {
                    color: Color::NONE,
                    ..default()
                },
                Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
            ));
            // `TryMeleeTerrain`: uppercut carves soft adjacent walls / ignites barrels.
            if let Some((tx, ty, tile_hit)) = sweep_hit_solid_cell(
                grid,
                feet + Vec2::new(0.0, 8.0),
                feet + Vec2::new(player.facing * 16.0, 8.0),
                Vec2::splat(3.5),
            ) {
                if grid.raw(tx as i32, ty as i32) == 16 {
                    let variant =
                        crate::terrain::barrel_variant_at(grid, fb.level.as_deref(), tx, ty);
                    grid.cells[ty][tx] = 0;
                    if let Some(d) = fb.dirty.as_deref_mut() {
                        d.0 = true;
                    }
                    let (radius, fire) = match variant {
                        2 => (64.0, false),
                        1 => (48.0, true),
                        _ => (48.0, false),
                    };
                    commands.spawn((
                        BarrelExplosion {
                            timer: 0.24,
                            radius,
                            damage: crate::player::BARREL_DAMAGE,
                            fire,
                        },
                        Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                    ));
                } else if let Some(hp) = fb.terrain_hp.as_deref_mut()
                    && let CellDamageResult::Destroyed(raw) =
                        damage_terrain_cell(grid, hp, tx, ty, 3)
                {
                    if let Some(d) = fb.dirty.as_deref_mut() {
                        d.0 = true;
                    }
                    if let Some(pending) = fb.bridges.as_deref_mut() {
                        schedule_bridge_crumble(grid, pending, tx, ty, raw == 4);
                    }
                    if let Some(pending) = fb.collapses.as_deref_mut() {
                        schedule_collapse_above(grid, pending, tx, ty, raw, 0.55);
                    }
                    let wood = matches!(raw, 4 | 18);
                    emit_sfx(
                        &mut fb.sfx,
                        if wood {
                            Sfx::TileBreakWood
                        } else {
                            Sfx::TileBreakDirt
                        },
                    );
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::TileChip {
                            pos: tile_hit,
                            wood,
                            count: 4,
                        },
                    );
                }
            }
        }
        if b.brominator_melee_frame >= 7 {
            if b.brominator_melee_followup {
                b.brominator_punch_alt = !b.brominator_punch_alt;
                b.brominator_melee_row = if b.brominator_punch_alt { 8 } else { 9 };
                b.brominator_melee_frame = 0;
                b.brominator_melee_counter = -0.05;
                b.brominator_melee_hit = false;
                b.brominator_melee_followup = false;
                emit_sfx(&mut fb.sfx, Sfx::Melee);
            } else {
                b.brominator_melee_active = false;
                b.brominator_melee_frame = 0;
            }
        }
    } else {
        // Airborne Meteor Smash: midair body slam hitbox on frame 4 + landing `MakeSmashBlast`.
        if b.brominator_melee_frame == 4 && !b.brominator_melee_hit && !player.grounded {
            b.brominator_melee_hit = true;
            let slam_def = bro_defs::ProjectileDef {
                class: "BrominatorSmash",
                sprite: None,
                frame_w: 16.0,
                frame_h: 16.0,
                frames: 1,
                draw_w: 20.0,
                draw_h: 20.0,
                damage: 6,
                life: 0.06,
                size: 14.0,
                affect_scenery: false,
                wide: true,
                horizontal: false,
                explode_range: 0.0,
                gravity: 0.0,
                bounce_x: 0.0,
                bounce_y: 0.0,
                friction: 0.0,
                max_penetrations: 8,
            };
            commands.spawn((
                Bullet {
                    vel: Vec2::new(0.0, -240.0),
                    life: slam_def.life,
                    anim_time: 0.0,
                    def: slam_def,
                    pierce_left: 8,
                    hit_cooldown: 0.0,
                },
                Sprite {
                    color: Color::NONE,
                    ..default()
                },
                Transform::from_xyz(feet.x, feet.y + 4.0, Z_BULLET),
            ));
        }

        if player.grounded {
            if b.brominator_melee_frame < 5 {
                b.brominator_melee_frame = 5;
                b.brominator_melee_counter = 0.0;
            }
            if !b.brominator_smash_blasted {
                b.brominator_smash_blasted = true;
                b.brominator_melee_counter = -0.20;
                if let Some(l) = life {
                    l.invuln = l.invuln.max(SMASH_LAND_INVULN);
                }
                // `MakeSmashBlast`: `25 px` ground crater (`15 dmg`) + `64 px`
                // enemy crush shockwave (`10 dmg`) + distortion wave!
                if let Some(booms) = fb.booms.as_deref_mut() {
                    booms.write(Explosion {
                        pos: feet,
                        radius: SMASH_GROUND_RANGE,
                        damage: SMASH_GROUND_DAMAGE,
                    });
                }
                let wave_def = bro_defs::ProjectileDef {
                    class: "BrominatorSmashWave",
                    sprite: None,
                    frame_w: 16.0,
                    frame_h: 16.0,
                    frames: 1,
                    draw_w: 64.0,
                    draw_h: 24.0,
                    damage: SMASH_CRUSH_DAMAGE,
                    life: 0.05,
                    size: SMASH_CRUSH_RANGE,
                    affect_scenery: false,
                    wide: true,
                    horizontal: true,
                    explode_range: 0.0,
                    gravity: 0.0,
                    bounce_x: 0.0,
                    bounce_y: 0.0,
                    friction: 0.0,
                    max_penetrations: 16,
                };
                commands.spawn((
                    Bullet {
                        vel: Vec2::ZERO,
                        life: wave_def.life,
                        anim_time: 0.0,
                        def: wave_def,
                        pierce_left: 16,
                        hit_cooldown: 0.0,
                    },
                    Sprite {
                        color: Color::NONE,
                        ..default()
                    },
                    Transform::from_xyz(feet.x, feet.y + 8.0, Z_BULLET),
                ));
                emit_sfx(&mut fb.sfx, Sfx::Explosion);
                emit_vfx(&mut fb.vfx, VfxEvent::DistortionRing { pos: feet });
            }
            if b.brominator_melee_frame >= 7 {
                b.brominator_melee_active = false;
                b.brominator_melee_smashing = false;
                b.brominator_melee_frame = 0;
            }
        }
    }
}

/// Body sprite frame for Brominator's custom melee (`cols 24..=31`, `row 8/9`
/// ground uppercut, `row 10` airborne meteor smash).
pub(crate) fn melee_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (
        24 + b.brominator_melee_frame.clamp(0, 7) as usize,
        b.brominator_melee_row,
    )
}
