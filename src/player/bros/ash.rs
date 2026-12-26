//! Ash Brolliams (`id = 13`, `AshBrolliams.cs`):
//! - Primary: double-barrel Boomstick (exact 5-pellet `300 px/s` fan with
//!   `0.94..0.98x` velocity and `±50 / ±25 / ±3` vertical spread, automatic
//!   2-shot burst + `0.50 s` reload ejecting 2 shotgun shells at `0.15 s` left).
//! - Special: `5.5 s` Chainsaw Rampage (auto-charge `1.3x` / hold-forward `1.6x`
//!   sprint, `0.03334 s` enemy shred + terrain carving + bullet deflection +
//!   `64 px` panic, exact `13_gun.rgba` row 0 cols `11..=14` / chopping `14..=17`,
//!   and `0.5 s` post-rampage invulnerability grace).
//! - Custom Melee: impaling ground chainsaw (`row 8 cols 24..=31`, 5 saw loops,
//!   `damage = 4` + `80 px` panic + `damage = 8` wall carving) and jumping
//!   overhead chainsaw slam (`row 9 cols 24..=31`, hold-to-slam in mid-air).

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

pub(crate) const BOOMSTICK_SPEED: f32 = 300.0;
pub(crate) const BOOMSTICK_RELOAD_TIME: f32 = 0.50;
pub(crate) const BOOMSTICK_SHELL_EJECT_AT: f32 = 0.15;
pub(crate) const RAMPAGE_DURATION: f32 = 5.5;
pub(crate) const RAMPAGE_DAMAGE_STEP: f32 = 0.03334;
pub(crate) const RAMPAGE_FRAME_STEP: f32 = 0.02;
pub(crate) const RAMPAGE_POST_INVULN: f32 = 0.5;
pub(crate) const CHAINSAW_MELEE_DAMAGE: i32 = 4;
pub(crate) const CHAINSAW_MELEE_TERRAIN_DAMAGE: i32 = 8;

/// Apply chainsaw damage to one terrain cell (igniting barrels and crumbling
/// bridges/overhangs cleanly).
fn damage_cell_with_chainsaw(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    tx: usize,
    ty: usize,
    hit_pos: Vec2,
    dmg: i32,
) -> bool {
    if grid.raw(tx as i32, ty as i32) == 16 {
        let variant = crate::terrain::barrel_variant_at(grid, fb.level.as_deref(), tx, ty);
        grid.cells[ty][tx] = 0;
        if let Some(hp) = fb.terrain_hp.as_deref_mut()
            && ty < hp.height
            && tx < hp.width
        {
            hp.hp[ty][tx] = 0;
        }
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
        emit_vfx(
            &mut fb.vfx,
            VfxEvent::BarrelSparks {
                pos: Vec2::new(tx as f32 * TILE, ty as f32 * TILE),
            },
        );
        return true;
    }
    if let Some(hp) = fb.terrain_hp.as_deref_mut() {
        match damage_terrain_cell(grid, hp, tx, ty, dmg) {
            CellDamageResult::IgnitedBarrel => return true,
            CellDamageResult::Destroyed(raw) => {
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                if let Some(bp) = fb.bridges.as_deref_mut() {
                    schedule_bridge_crumble(grid, bp, tx, ty, raw == 4);
                }
                if let Some(cp) = fb.collapses.as_deref_mut() {
                    schedule_collapse_above(grid, cp, tx, ty, raw, 0.55);
                }
                let wood = matches!(raw, 4 | 18);
                emit_sfx(
                    &mut fb.sfx,
                    if wood {
                        Sfx::TileBreakWood
                    } else if matches!(raw, 2 | 8 | 21) {
                        Sfx::TileBreakStone
                    } else {
                        Sfx::TileBreakDirt
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood,
                        count: 4,
                    },
                );
                return true;
            }
            CellDamageResult::Chipped(raw) => {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: hit_pos,
                        wood: matches!(raw, 4 | 18),
                        count: 2,
                    },
                );
                return true;
            }
            CellDamageResult::None => {}
        }
    }
    false
}

/// `AshBrolliams.RunFiring` + `FireWeapon` (`AshBrolliams.cs:187-253`):
/// fires the double-barrel Boomstick (2-shot burst with exact 5-pellet `300 px/s`
/// spread, followed by a `0.50 s` reload that ejects 2 shotgun shells and plays
/// `Sfx::Reload` at `0.15 s` remaining).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_boomstick_firing(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    rng: &mut u32,
    new_pos: Vec2,
    fire: bool,
    fire_rate: f32,
    can_fire: bool,
    t: f32,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if b.rampage_timer > 0.0 || !can_fire {
        return;
    }

    let mut shots_now = 0u8;
    if b.ash_reload_timer > 0.0 {
        let prev = b.ash_reload_timer;
        b.ash_reload_timer = (b.ash_reload_timer - t).max(0.0);
        // `AshBrolliams.cs:212-220`: eject 2 shells & play reload at 0.15 s left.
        if prev > BOOMSTICK_SHELL_EJECT_AT && b.ash_reload_timer <= BOOMSTICK_SHELL_EJECT_AT {
            emit_sfx(&mut fb.sfx, Sfx::Reload);
            for dx in [4.0_f32, 7.0] {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::ShellCasing {
                        pos: new_pos + Vec2::new(player.facing * dx, 8.0),
                        facing: player.facing,
                    },
                );
            }
        }
        if b.ash_reload_timer <= 0.0 {
            b.ash_shots_left = 2;
        }
    } else {
        if b.ash_shots_left == 0 {
            b.ash_shots_left = 2;
        }
        if fire && (!player.was_fire) {
            player.fire_counter = fire_rate - GUN_ANIM_STEP;
        }
        if fire || b.ash_auto_second {
            player.fire_counter += t;
            while player.fire_counter >= fire_rate {
                player.fire_counter -= fire_rate;
                shots_now += 1;
                b.ash_shots_left = b.ash_shots_left.saturating_sub(1);
                if b.ash_shots_left == 0 {
                    b.ash_reload_timer = BOOMSTICK_RELOAD_TIME;
                    b.ash_auto_second = false;
                    break;
                } else {
                    b.ash_auto_second = true;
                }
            }
        }
    }

    if shots_now == 0 {
        return;
    }
    let sign = player.facing.signum();
    let origin = new_pos + Vec2::new(sign * 14.0, if player.ducking { 6.0 } else { 8.5 });
    let x_speed = sign * BOOMSTICK_SPEED;
    let img = sprites.projectile.clone();
    // Exact 5-pellet Boomstick fan (`AshBrolliams.cs:247-251`).
    for _ in 0..shots_now {
        player.gun_frame = 3;
        player.gun_counter = 0.0;
        let pellets: [(f32, f32, f32); 5] = [
            (0.94, 50.0, 2.5),
            (0.96, 25.0, 5.0),
            (0.98, 0.0, 3.0),
            (0.96, -25.0, 5.0),
            (0.94, -50.0, 2.5),
        ];
        for (xm, y_base, y_jit) in pellets {
            let jitter = (spread_next(rng) / BULLET_SPREAD) * y_jit;
            let vel = Vec2::new(x_speed * xm, y_base + jitter);
            spawn_primary_shot(
                commands,
                origin,
                vel,
                def.projectile,
                1,
                img.clone(),
                Color::WHITE,
                sign < 0.0,
            );
        }
        emit_sfx(&mut fb.sfx, Sfx::Shotgun);
        emit_vfx(
            &mut fb.vfx,
            VfxEvent::MuzzleFlash {
                pos: origin,
                facing: sign,
            },
        );
    }
}

/// `AshBrolliams.UseSpecial` (`AshBrolliams.cs:255-268`): enter `5.5 s`
/// Chainsaw Rampage immediately.
pub(crate) fn start_rampage(
    player: &mut Player,
    fb: &mut PlayerFeedback,
    life: Option<&mut PlayerLife>,
) {
    emit_sfx(&mut fb.sfx, Sfx::Chainsaw);
    if let Some(b) = fb.buffs.as_deref_mut() {
        b.rampage_timer = RAMPAGE_DURATION;
        b.rampage_tick = 0.0;
        b.ash_rampage_frame = 0;
        b.ash_rampage_frame_delay = 0.0;
        b.ash_rampage_hit_last = false;
        b.ash_melee_active = false;
    }
    if let Some(l) = life {
        l.invuln = l.invuln.max(RAMPAGE_DURATION);
    }
    player.vel.x = player.facing.signum() * 190.0;
}

/// `AshBrolliams.CalculateMovement` (`AshBrolliams.cs:281-312`): auto-charge
/// forward at `1.3x` normal speed during Rampage, or `1.6x` when holding
/// forward; holding opposite direction lets Ash reverse charge!
pub(crate) fn rampage_move_and_speed(
    facing: f32,
    input_move_x: f32,
    base_speed: f32,
) -> (f32, f32) {
    let sign = if facing < 0.0 { -1.0 } else { 1.0 };
    if (sign > 0.0 && input_move_x > 0.1) || (sign < 0.0 && input_move_x < -0.1) {
        (sign, base_speed * 1.6)
    } else if (sign > 0.0 && input_move_x < -0.1) || (sign < 0.0 && input_move_x > 0.1) {
        (input_move_x, base_speed * 1.3)
    } else {
        (sign, base_speed * 1.3)
    }
}

/// `AshBrolliams.Update` + `ChangeFrame` (`AshBrolliams.cs:110-185, 270-280`):
/// ticks the `5.5 s` Chainsaw Rampage, grants `0.5 s` post-rampage invuln,
/// shreds enemies + carves terrain + deflects bullets + panics Mooks every
/// `0.03334 s`, and animates the chainsaw gun frames (`cols 11..=14` / `14..=17`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_rampage(
    commands: &mut Commands,
    player: &Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    life: Option<&mut PlayerLife>,
    new_pos: Vec2,
    t: f32,
) {
    let (active, ended_now, do_damage_tick) = {
        let Some(b) = fb.buffs.as_deref_mut() else {
            return;
        };
        if b.rampage_timer <= 0.0 {
            return;
        }
        b.rampage_timer = (b.rampage_timer - t).max(0.0);
        if b.rampage_timer <= 0.0 {
            (false, true, false)
        } else {
            b.deflect_timer = b.deflect_timer.max(0.08);
            b.ash_rampage_frame_delay -= t;
            if b.ash_rampage_frame_delay <= 0.0 {
                b.ash_rampage_frame_delay = RAMPAGE_FRAME_STEP;
                b.ash_rampage_frame = (b.ash_rampage_frame + 1) % 4;
            }
            b.rampage_tick -= t;
            let tick = if b.rampage_tick <= 0.0 {
                b.rampage_tick += RAMPAGE_DAMAGE_STEP;
                true
            } else {
                false
            };
            (true, false, tick)
        }
    };

    if ended_now {
        if let Some(l) = life {
            l.invuln = l.invuln.max(RAMPAGE_POST_INVULN);
        }
        return;
    }
    if !active || !do_damage_tick {
        return;
    }

    let sign = player.facing.signum();
    let saw_pos = new_pos + Vec2::new(sign * 10.0, 9.0);
    let saw_def = bro_defs::ProjectileDef {
        class: "None",
        sprite: None,
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 1,
        draw_w: 22.0,
        draw_h: 22.0,
        damage: 2,
        life: 0.05,
        size: 16.0,
        affect_scenery: false,
        wide: true,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 8,
    };
    commands.spawn((
        Bullet {
            vel: Vec2::new(sign * 70.0, 0.0),
            life: saw_def.life,
            anim_time: 0.0,
            def: saw_def,
            pierce_left: 8,
            hit_cooldown: 0.0,
        },
        Sprite {
            color: Color::NONE,
            ..default()
        },
        Transform::from_xyz(saw_pos.x, saw_pos.y, Z_BULLET),
    ));

    // `MapController.DamageGround(3, 4f)` directly ahead of the chainsaw!
    let mut hit_something = false;
    if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(
        grid,
        new_pos + Vec2::new(0.0, 9.0),
        saw_pos + Vec2::new(sign * 4.0, 0.0),
        Vec2::splat(4.0),
    ) {
        hit_something = damage_cell_with_chainsaw(commands, grid, fb, tx, ty, hit_pos, 3);
    }
    if let Some(b) = fb.buffs.as_deref_mut() {
        b.ash_rampage_hit_last = hit_something;
    }
    // `AshBrolliams.Update` (`AshBrolliams.cs:167`).
    emit_panic(
        &mut fb.panics,
        new_pos,
        Vec2::new(64.0, 16.0),
        Flee::Side(sign),
        0.5,
    );
}

/// Exact `AshBrolliams.ChangeFrame` chainsaw gun frame during Rampage:
/// `bros/13_gun.rgba` row 0, `col = 11 + rampage_frame + (hit_last ? 3 : 0)`.
pub(crate) fn rampage_gun_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    let chop = if b.ash_rampage_hit_last { 3 } else { 0 };
    let col = (11 + (b.ash_rampage_frame % 4) + chop).min(17);
    (col, 0)
}

/// `AshBrolliams.StartCustomMelee` (`AshBrolliams.cs:340-369`): impaling ground
/// chainsaw or jumping overhead chainsaw slam (blocked while on Rampage).
pub(crate) fn start_chainsaw_melee(player: &Player, fb: &mut PlayerFeedback) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if b.rampage_timer > 0.0 {
        return;
    }
    if !b.ash_melee_active {
        b.ash_melee_active = true;
        b.ash_melee_frame = 0;
        b.ash_melee_counter = -0.05;
        b.ash_melee_loops = 0;
        b.ash_melee_air = !player.grounded;
        b.ash_melee_hit_timer = 0.0;
        b.ash_melee_jump_struck = false;
        emit_sfx(&mut fb.sfx, Sfx::Chainsaw);
    }
}

/// `AshBrolliams.AnimateCustomMelee` + `PerformChainsawMelee` +
/// `PerformJumpingChainsawMelee` (`AshBrolliams.cs:371-551`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_chainsaw_melee(
    commands: &mut Commands,
    player: &mut Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    new_pos: Vec2,
    t: f32,
) {
    let (strike_ground, strike_air) = {
        let Some(b) = fb.buffs.as_deref_mut() else {
            return;
        };
        if !b.ash_melee_active {
            return;
        }
        b.ash_melee_hit_timer = (b.ash_melee_hit_timer - t).max(0.0);
        if b.ash_melee_air {
            if player.grounded {
                b.ash_melee_active = false;
                b.ash_melee_frame = 0;
                return;
            }
        } else {
            player.vel.x = 0.0;
        }

        b.ash_melee_counter += t;
        let mut hit_ground = false;
        let mut hit_air = false;
        while b.ash_melee_counter >= 0.0334 {
            b.ash_melee_counter -= 0.0334;
            b.ash_melee_frame += 1;
            if b.ash_melee_air {
                if b.ash_melee_frame == 5 {
                    b.ash_melee_counter -= 0.166;
                }
                // A ladder skips `RunMelee`, so the falling slam never lands there.
                if b.ash_melee_frame >= 4 && !b.ash_melee_jump_struck && !player.on_ladder {
                    b.ash_melee_jump_struck = true;
                    hit_air = true;
                }
                if input.melee_held && b.ash_melee_frame > 5 {
                    b.ash_melee_frame = 5;
                }
            } else if b.ash_melee_frame >= 4 {
                if b.ash_melee_loops > 4 {
                    if b.ash_melee_frame < 7 {
                        b.ash_melee_frame = 7;
                    }
                } else {
                    if b.ash_melee_frame > 5 {
                        b.ash_melee_frame = 4;
                        b.ash_melee_loops += 1;
                    }
                    if b.ash_melee_frame == 4 || b.ash_melee_frame == 5 {
                        b.ash_melee_counter -= 0.0334;
                    }
                }
            }
            if (!b.ash_melee_air || (player.on_ladder && !b.ash_melee_jump_struck))
                && b.ash_melee_frame == 5
                && b.ash_melee_hit_timer <= 0.0
            {
                b.ash_melee_jump_struck = true;
                b.ash_melee_hit_timer = 0.10;
                hit_ground = true;
            }
            if b.ash_melee_frame > 7 {
                b.ash_melee_active = false;
                b.ash_melee_frame = 0;
                break;
            }
        }
        (hit_ground, hit_air)
    };

    let sign = player.facing.signum();
    if strike_ground {
        let hit_pos = new_pos + Vec2::new(sign * 14.0, 8.0);
        let impale_def = bro_defs::ProjectileDef {
            class: "None",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 22.0,
            draw_h: 16.0,
            damage: CHAINSAW_MELEE_DAMAGE,
            life: 0.075,
            size: 16.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 4,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: impale_def.life,
                anim_time: 0.0,
                def: impale_def,
                pierce_left: 4,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
        ));
        // `AshBrolliams.PerformChainsawMelee`: the witnesses of a hit panic.
        if fb.strikes.as_deref().is_some_and(|s| {
            s.has_enemy_within(new_pos + Vec2::new(sign * 8.0, 0.0), Vec2::new(22.0, 16.0))
        }) {
            emit_panic(
                &mut fb.panics,
                new_pos,
                Vec2::new(80.0, 24.0),
                Flee::Away,
                2.0,
            );
        }
        // `TryMeleeTerrain(8)`: impaling chainsaw tears straight through walls/barrels!
        if let Some((tx, ty, cell_hit)) = sweep_hit_solid_cell(
            grid,
            new_pos + Vec2::new(0.0, 9.0),
            hit_pos + Vec2::new(sign * 4.0, 0.0),
            Vec2::splat(4.0),
        ) {
            damage_cell_with_chainsaw(
                commands,
                grid,
                fb,
                tx,
                ty,
                cell_hit,
                CHAINSAW_MELEE_TERRAIN_DAMAGE,
            );
        }
    } else if strike_air {
        let hit_pos = new_pos + Vec2::new(sign * 12.0, 2.0);
        let slam_def = bro_defs::ProjectileDef {
            class: "None",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 24.0,
            draw_h: 24.0,
            damage: CHAINSAW_MELEE_DAMAGE,
            life: 0.09,
            size: 16.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 4,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::new(sign * 120.0, -40.0),
                life: slam_def.life,
                anim_time: 0.0,
                def: slam_def,
                pierce_left: 4,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
        ));
        emit_sfx(&mut fb.sfx, Sfx::Melee);
        if let Some((tx, ty, cell_hit)) = sweep_hit_solid_cell(
            grid,
            new_pos + Vec2::new(0.0, 6.0),
            hit_pos + Vec2::new(sign * 4.0, -4.0),
            Vec2::splat(4.0),
        ) {
            damage_cell_with_chainsaw(commands, grid, fb, tx, ty, cell_hit, 3);
        }
    }
}

/// Exact `AshBrolliams.AnimateCustomMelee` body frame (`bros/13_body.rgba`:
/// `row 8 cols 24..=31` standing impale, `row 9 cols 24..=31` jumping slam).
pub(crate) fn melee_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    let col = 24 + b.ash_melee_frame.clamp(0, 7) as usize;
    let row = if b.ash_melee_air { 9 } else { 8 };
    (col, row)
}
