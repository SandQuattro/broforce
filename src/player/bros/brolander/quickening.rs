use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::electric_zap::{BROLANDER_ZAP, spawn_zap};
use crate::player::bros::{BroCtx, damage_single_cell, spawn_strike};
use crate::terrain::sweep_hit_solid_cell;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{KILLS_PER_POWER, ZAP_RANGE, next_seed, next_unit};

const ZAP_DAMAGE: i32 = 5;
const ZAP_ANGLE_STEP: f32 = 0.14;
const ZAPS_PER_AMMO: u32 = 15;
const QUICKENING_INVULN: f32 = 0.45;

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
