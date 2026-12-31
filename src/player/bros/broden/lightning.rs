use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::electric_zap::{BRODEN_ZAP, spawn_zap};
use crate::player::bros::{BroCtx, damage_single_cell, spawn_strike};
use crate::player::emit_missile_hit;
use crate::terrain::sweep_hit_solid_cell;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{BrodenState, SPIN_FRAME_RATE, next_seed, next_unit, with_state};

const MAX_ELECTRIC_SHOCKS: u8 = 4;
const SHOCK_FIRE_RATE: f32 = 0.1;
const LIGHTNING_RANGE: f32 = 60.0;
const CHAIN_LIGHTNING_RANGE: f32 = 50.0;
const ZAPPER_X_OFFSET: f32 = -12.0;
const ZAPPER_Y_OFFSET: f32 = -8.0;

fn find_primary_zap_target(ctx: &BroCtx, fx: f32, fy: f32) -> Option<(Entity, Vec2)> {
    let enemies = &ctx.fb.strikes.as_deref()?.enemies;
    let dir = ctx.player.facing;
    let search_x = fx - 15.0 * dir;
    let x_range = LIGHTNING_RANGE + 35.0;
    let y_range = 10.0;
    let mut best: Option<(f32, Entity, Vec2)> = None;
    for &(entity, feet) in enemies {
        let dx = feet.x - search_x;
        if dx * dir <= 0.0 || dx.abs() > x_range {
            continue;
        }
        let dy = (feet.y + 6.0 - fy).abs();
        if dy > y_range {
            continue;
        }
        let score = dx.abs() + dy;
        if best.is_none_or(|(b, _, _)| score < b) {
            best = Some((score, entity, feet));
        }
    }
    let (_, entity, feet) = best?;
    let dist_x = (feet.x - fx).abs();
    if dist_x >= 16.0 {
        let from = Vec2::new(fx, fy + 8.5);
        let to = Vec2::new(fx + dir * (dist_x - 16.0), fy + 8.5);
        if sweep_hit_solid_cell(ctx.grid, from, to, Vec2::splat(1.0)).is_some() {
            return None;
        }
    }
    Some((entity, feet))
}

fn find_chain_target(
    enemies: &[(Entity, Vec2)],
    visited: &[Entity],
    start: Vec2,
    dir: f32,
    chain_range: f32,
) -> Option<(Entity, Vec2)> {
    let ox = start.x + dir * 4.0;
    let mut best: Option<(f32, Entity, Vec2)> = None;
    for &(entity, feet) in enemies {
        if visited.contains(&entity) {
            continue;
        }
        let dx = feet.x - ox;
        if dx * dir <= 0.0 || dx.abs() > chain_range {
            continue;
        }
        let dy = (feet.y + 6.0 - start.y).abs();
        if dy > 16.0 {
            continue;
        }
        let score = dx.abs() + dy;
        if best.is_none_or(|(b, _, _)| score < b) {
            best = Some((score, entity, feet));
        }
    }
    best.map(|(_, e, p)| (e, p))
}

fn fire_shock(ctx: &mut BroCtx, st: &mut BrodenState) {
    let dir = ctx.player.facing;
    ctx.player.gun_frame = 6;
    ctx.player.gun_counter = 0.0;

    let fx = ctx.pos.x + dir * 10.0;
    let fy = ctx.pos.y + 6.5;
    let zap_start = Vec2::new(
        fx + dir * (3.0 + ZAPPER_X_OFFSET),
        fy + 12.0 + ZAPPER_Y_OFFSET,
    );

    // Close-range shock hitbox (`Broden.cs:443`): dmg 3, half (20, 10), force (25*dir, 25).
    spawn_strike(
        ctx.commands,
        "broden_shock",
        Vec2::new(fx + dir * 9.0, fy + 4.0),
        Vec2::new(20.0, 10.0),
        3,
        16,
        Vec2::new(25.0 * dir, 25.0),
    );

    emit_vfx(&mut ctx.fb.vfx, VfxEvent::Lightning { strength: 0.3 });

    if let Some((target_entity, target_feet)) = find_primary_zap_target(ctx, fx, fy) {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        let end = Vec2::new(
            target_feet.x,
            target_feet.y + 8.0 + next_unit(ctx.rng) * 4.0,
        );
        let seed = next_seed(ctx.rng);
        spawn_zap(ctx.commands, zap_start, end, BRODEN_ZAP, seed);
        spawn_strike(
            ctx.commands,
            "broden_zap",
            target_feet + Vec2::new(0.0, 10.0),
            Vec2::new(6.0, 8.0),
            3,
            1,
            Vec2::new(50.0 * dir, 25.0),
        );
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.1);
        }

        // Branch up to 2 levels within `chainLightningRange = 50` (`Broden.cs:449`,
        // `ElectricZapLineElement.cs:62-70`).
        if !st.has_electrified_unit {
            let snapshot: Vec<(Entity, Vec2)> = ctx
                .fb
                .strikes
                .as_deref()
                .map(|s| s.enemies.clone())
                .unwrap_or_default();
            let mut visited = vec![target_entity];
            let mut cur_pos = end;
            let mut chain_range = CHAIN_LIGHTNING_RANGE;
            for _ in 0..2 {
                let Some((next_e, next_feet)) =
                    find_chain_target(&snapshot, &visited, cur_pos, dir, chain_range)
                else {
                    break;
                };
                let next_end = Vec2::new(next_feet.x, next_feet.y + 9.0 + next_unit(ctx.rng) * 7.0);
                let cseed = next_seed(ctx.rng);
                spawn_zap(ctx.commands, cur_pos, next_end, BRODEN_ZAP, cseed);
                spawn_strike(
                    ctx.commands,
                    "broden_zap",
                    next_feet + Vec2::new(0.0, 10.0),
                    Vec2::new(6.0, 8.0),
                    3,
                    1,
                    Vec2::new(50.0 * dir, 25.0),
                );
                visited.push(next_e);
                cur_pos = next_end;
                chain_range *= 0.66;
            }
        }
        st.has_electrified_unit = true;
    } else {
        // `Broden.cs:456, 463`.
        let ahead = Vec2::new(fx + dir * 32.0, fy + 12.0);
        let reach = Vec2::new(32.0, 12.0);
        emit_missile_hit(&mut ctx.fb.missile_hits, ahead, reach, 10, 0.1);
        // Wall check: 4 rays of length `lightningRange + 12 = 72 px` (`Broden.cs:451-456`).
        let mut wall_hit: Option<(usize, usize, Vec2)> = None;
        for y_off in [8.5_f32, 3.5, 12.5, 17.5] {
            let from = Vec2::new(fx - dir * 12.0, fy + y_off);
            let to = from + Vec2::new(dir * (LIGHTNING_RANGE + 12.0), 0.0);
            if let Some(hit) = sweep_hit_solid_cell(ctx.grid, from, to, Vec2::splat(1.0)) {
                wall_hit = Some(hit);
                break;
            }
        }
        if let Some((tx, ty, hit_pos)) = wall_hit {
            damage_single_cell(ctx.grid, ctx.fb, tx, ty, hit_pos, 8);
            let seed = next_seed(ctx.rng);
            spawn_zap(
                ctx.commands,
                zap_start,
                hit_pos - Vec2::new(0.0, 4.0),
                BRODEN_ZAP,
                seed,
            );
            emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: hit_pos });
            emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        } else {
            let end = Vec2::new(
                fx + dir * (LIGHTNING_RANGE - 4.0 + next_unit(ctx.rng) * 8.0),
                fy + 5.0 + next_unit(ctx.rng) * 5.0,
            );
            let seed = next_seed(ctx.rng);
            spawn_zap(ctx.commands, zap_start, end, BRODEN_ZAP, seed);
            emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
        }
    }
}

pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, st| {
        // Post-dash spin progression & landing/wall-drag clear (`Broden.cs:56-60, 575-589`).
        if let Some(fl) = st.spin_frame.as_mut() {
            if (ctx.player.grounded && st.spin_up_time <= 0.0)
                || ctx.player.wall_dir != 0
                || ctx.player.on_ladder
            {
                st.spin_frame = None;
                st.spin_counter = 0.0;
            } else {
                st.spin_counter += ctx.t;
                while st.spin_counter >= SPIN_FRAME_RATE {
                    st.spin_counter -= SPIN_FRAME_RATE;
                    *fl += 1;
                }
            }
        }

        let can_start = !ctx.player.using_special
            && st.dash_time <= 0.0
            && st.teleport_frame.is_none()
            && st.uppercut_frame.is_none();
        let pressed = ctx.input.fire_just_pressed || (ctx.input.fire_held && !ctx.player.was_fire);
        if can_start && pressed {
            st.has_electrified_unit = false;
            st.shocks = MAX_ELECTRIC_SHOCKS;
            st.shock_counter = SHOCK_FIRE_RATE;
            st.spin_frame = None;
            st.spin_up_time = 0.0;
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::ElectricSparks {
                    pos: ctx.pos + Vec2::new(0.0, 9.0),
                },
            );
        }

        if st.shocks > 0 && st.dash_time <= 0.0 && st.teleport_frame.is_none() {
            st.shock_counter += ctx.t;
            while st.shocks > 0 && st.shock_counter >= SHOCK_FIRE_RATE {
                st.shock_counter -= SHOCK_FIRE_RATE;
                fire_shock(ctx, st);
                st.shocks -= 1;
            }
        }
    });
    true
}
