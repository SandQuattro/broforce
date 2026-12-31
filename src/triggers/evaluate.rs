use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

use super::actions::execute_action;
use super::camera::view_half;
use super::runtime::{Cast, PendingTriggerAction, TriggerRuntime, TriggerWorld, needed_brotality};
use super::{MAX_DT, SIGHT_MARGIN};
use crate::brotality::Brotality;
use crate::cutscene::CutsceneState;
use crate::enemies::ground_top_at;
use crate::flow::MissionFail;
use crate::level::{LevelData, TriggerKind};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Player, PlayerIntro, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vehicles::tanks::MookTank;
use crate::vfx::next_unit;

#[allow(clippy::too_many_arguments)]
pub fn update_triggers(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<LevelData>,
    mut rt: ResMut<TriggerRuntime>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    mut world: TriggerWorld,
    mut rng: Local<u32>,
    mut player_q: Query<(Entity, &mut Player, &mut Transform, Option<&PlayerIntro>)>,
    mut cam_q: Query<&mut Transform, (With<ParallaxCamera>, Without<Player>)>,
    tanks: Query<(Entity, &MookTank)>,
    altars: Query<&crate::hell_temple::BloodAltar>,
    mut cast: Cast,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    if rt.fired.len() != level.triggers.len() {
        rt.fired.resize(level.triggers.len(), false);
    }
    if rt.enabled.len() != level.triggers.len() {
        rt.enabled = level.triggers.iter().map(|tr| tr.start_enabled).collect();
    }
    if rt.enemy_death_counts.len() != level.triggers.len() {
        rt.enemy_death_counts.resize(level.triggers.len(), 0);
    }
    if rt.entity_seen.len() != level.triggers.len() {
        rt.entity_seen = level
            .triggers
            .iter()
            .map(|tr| match &tr.kind {
                TriggerKind::Entity(cells) => vec![false; cells.len()],
                _ => Vec::new(),
            })
            .collect();
    }
    if rt.terrain_snapshots.len() != level.triggers.len() {
        rt.terrain_snapshots = level
            .triggers
            .iter()
            .map(|tr| match tr.kind {
                TriggerKind::CheckTerrain { .. } => {
                    let (min, max) = (tr.bottom_left, tr.upper_right);
                    let mut snap = Vec::new();
                    for col in min.0..=max.0 {
                        for row in min.1..=max.1 {
                            snap.push(world.grid.is_solid(col, row));
                        }
                    }
                    Some(snap)
                }
                _ => None,
            })
            .collect();
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let unscaled_dt = (dt / rt.time_scale.max(0.05)).clamp(0.0, MAX_DT);
    rt.elapsed += dt;
    rt.letterbox.elapsed += dt;
    rt.advance_time_slow(unscaled_dt);
    rt.advance_cameras(dt);

    let player_positions: Vec<Vec2> = player_q
        .iter()
        .filter_map(|(_, _, tf, intro)| {
            if intro.is_some_and(|i| i.pending) {
                None
            } else {
                Some(tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
            }
        })
        .collect();
    let cam = cam_q.single().ok().copied();
    let cam_pos = cam.map(|tf| tf.translation.truncate());

    // Detect enemy deaths (`Map.EnemyDeathEvent` on `Mook` / `MookTank`) since the last frame.
    let mut alive_enemies = HashSet::new();
    for (ent, mook, ..) in &cast.mooks {
        if mook.alive {
            alive_enemies.insert(ent);
        }
    }
    for (ent, tank) in &tanks {
        if !tank.dead {
            alive_enemies.insert(ent);
        }
    }
    let deaths_this_frame = rt
        .tracked_enemies
        .iter()
        .filter(|e| !alive_enemies.contains(e))
        .count();
    rt.tracked_enemies = alive_enemies;

    // 1) Evaluate unfired enabled triggers.
    for (idx, tr) in level.triggers.iter().enumerate() {
        if !rt.enabled[idx] || rt.fired[idx] {
            continue;
        }
        if let TriggerKind::EnemyDeath { frequency } = tr.kind {
            if deaths_this_frame > 0 {
                let brotality = world.brotality.as_deref().map_or(0, Brotality::level);
                let comes = |act: &&_| !tr.needs_brotality || brotality >= needed_brotality(act);
                for _ in 0..deaths_this_frame {
                    rt.enemy_death_counts[idx] += 1;
                    if frequency <= 0 || rt.enemy_death_counts[idx] % frequency == 0 {
                        for act in tr.actions.iter().filter(comes) {
                            rt.pending.push(PendingTriggerAction {
                                timer: act.delay().max(0.0),
                                action: act.clone(),
                            });
                        }
                        if tr.only_once {
                            rt.fired[idx] = true;
                            break;
                        }
                    }
                }
            }
            continue;
        }
        let triggered = match &tr.kind {
            TriggerKind::EnemyDeath { .. } => unreachable!(),
            TriggerKind::Area => player_positions.iter().any(|&feet| {
                let (min, max) = (tr.bottom_left, tr.upper_right);
                let (col, row) = hero_cell(feet);
                (min.0..=max.0).contains(&col) && (min.1..=max.1).contains(&row)
            }),
            TriggerKind::OnScreen => cam.as_ref().is_some_and(|cam| {
                let (min, max) = (corner(tr.bottom_left), corner(tr.upper_right));
                let (middle, half) = (cam.translation.truncate(), view_half(cam));
                min.cmplt(middle + half + Vec2::new(16.0, 32.0)).all()
                    && max.cmpgt(middle - half - Vec2::new(16.0, 64.0)).all()
            }),
            TriggerKind::Time => rt.elapsed >= tr.bottom_left.0 as f32,
            TriggerKind::Entity(cells) => {
                let seen = &mut rt.entity_seen[idx];
                if seen.len() != cells.len() {
                    seen.resize(cells.len(), false);
                }
                let mut any_dead = false;
                for (k, &cell) in cells.iter().enumerate() {
                    if let Some((_, tank)) = tanks.iter().find(|(_, t)| t.cell == cell) {
                        if tank.dead {
                            any_dead = true;
                        } else {
                            seen[k] = true;
                        }
                    } else if let Some(actor) = cast.find(cell) {
                        seen[k] = true;
                        if let Ok((_, mook, ..)) = cast.mooks.get(actor)
                            && !mook.alive
                        {
                            any_dead = true;
                        } else if let Ok(worm) = cast.worms.get(actor)
                            && !worm.is_alive()
                        {
                            any_dead = true;
                        } else if let Ok(worm) = cast.brood_worms.get(actor)
                            && !worm.is_alive()
                        {
                            any_dead = true;
                        } else if let Ok(boss) = cast.boss_worms.get(actor)
                            && !boss.is_alive()
                        {
                            any_dead = true;
                        }
                    } else if world.grid.raw(cell.0, cell.1) != 0 {
                        // Breakable terrain/crate doodad (e.g. `AmmoCrate(8)` tagged `Crate` in MuscleTemple_1).
                        seen[k] = true;
                    } else if seen[k] {
                        any_dead = true;
                    }
                }
                any_dead
            }
            TriggerKind::Altar(cell) => altars.iter().any(|a| a.cell == *cell && a.triggered),
            TriggerKind::Variable {
                name,
                value,
                smaller,
            } => match rt.variables.get(name) {
                Some(&cur) if !*smaller => cur >= *value,
                Some(&cur) => cur <= *value,
                None => !*smaller && *value < 0.0,
            },
            TriggerKind::CheckTerrain { is_terrain_empty } => rt
                .terrain_snapshots
                .get(idx)
                .and_then(Option::as_deref)
                .is_some_and(|snap| {
                    let (min, max) = (tr.bottom_left, tr.upper_right);
                    let mut k = 0;
                    for col in min.0..=max.0 {
                        for row in min.1..=max.1 {
                            let was_solid = snap[k];
                            let now_solid = world.grid.is_solid(col, row);
                            k += 1;
                            if (*is_terrain_empty && was_solid && !now_solid)
                                || (!*is_terrain_empty && !was_solid && now_solid)
                            {
                                return true;
                            }
                        }
                    }
                    false
                }),
        };
        if triggered {
            rt.fired[idx] = true;
            let brotality = world.brotality.as_deref().map_or(0, Brotality::level);
            let comes = |act: &&_| !tr.needs_brotality || brotality >= needed_brotality(act);
            for act in tr.actions.iter().filter(comes) {
                rt.pending.push(PendingTriggerAction {
                    timer: act.delay().max(0.0),
                    action: act.clone(),
                });
            }
        }
    }

    // 2) Tick delayed actions and execute those whose timer reached 0.
    let mut ready = Vec::new();
    let mut i = 0;
    while i < rt.pending.len() {
        rt.pending[i].timer -= dt;
        if rt.pending[i].timer <= 0.0 {
            ready.push(rt.pending.swap_remove(i).action);
        } else {
            i += 1;
        }
    }

    for act in ready {
        execute_action(
            act,
            &mut commands,
            &mut rt,
            &mut world,
            &mut rng,
            &mut player_q,
            dt,
            cam.as_ref(),
            cam_pos,
            &mut cam_q,
            &mut cast,
        );
    }

    // Tick continuous variable actions (`VariableAction.Update`).
    let rates = rt.variable_rates.clone();
    for vr in &rates {
        *rt.variables.entry(vr.name.clone()).or_insert(0.0) += vr.rate * dt;
    }
    // Tick continuous top text displays (`LevelEventAction.Update` + `TopTextDisplay`).
    if let Some(display) = rt.text_displays.last() {
        rt.top_text = Some(format_top_text(
            &display.template,
            display.display_decimals,
            &rt.variables,
        ));
        rt.top_text_vanish = 0.25;
    } else if rt.top_text.is_some() {
        rt.top_text_vanish -= dt;
        if rt.top_text_vanish <= 0.0 {
            rt.top_text = None;
        }
    }
    for repeated in &mut rt.bombardments {
        if let Some(target) = repeated.run(cam.as_ref(), &mut rng, dt) {
            let sprites = world.doodad_sprites.as_deref();
            repeated.bomb.send(&mut commands, sprites, target);
        }
    }
    for ambush in &mut rt.ambushes {
        if ambush.is_due(dt)
            && let (Some(sprites), Some(cam)) = (world.doodad_sprites.as_deref(), cam.as_ref())
        {
            ambush.send(&mut commands, sprites, &world.grid, cam, &mut rng);
        }
    }
    rt.ambushes.retain(|ambush| ambush.count > 0);
    // Tick pending `SandwormCallAction`s (`SortOfFollow.IsItSortOfVisible(pos, -80, 48)`).
    rt.sandworm_calls.retain(|call| {
        let visible = cam.as_ref().is_none_or(|c| {
            let mid = c.translation.truncate();
            let half = view_half(c);
            let dx = (call.pos.x - mid.x).abs();
            let dy = (call.pos.y - mid.y).abs();
            dx <= (half.x - 80.0).max(0.0) && dy <= half.y + 48.0
        });
        if !visible {
            return true;
        }
        for mut worm in &mut cast.giant_worms {
            if worm.is_available_for_call(cam.as_ref()) {
                worm.reposition_and_restart(call.pos.x, call.pos.y, call.direction);
                return false;
            }
        }
        true
    });
    rt.view.advance(dt);
}

/// `LevelEventAction.FormatString` / `GetVariableValue`.
pub(super) fn format_top_text(
    template: &str,
    display_decimals: bool,
    variables: &HashMap<String, f32>,
) -> String {
    let Some(start) = template.find('%') else {
        return template.to_string();
    };
    let rest = &template[start + 1..];
    let end = rest.find(' ').unwrap_or(rest.len());
    let var_name = &rest[..end];
    let formatted = variables
        .get(var_name)
        .map(|&v| {
            if display_decimals {
                format!("{v:.1}")
            } else {
                format!("{:.0}", v.max(0.0))
            }
        })
        .unwrap_or_default();
    format!("{}{}{}", &template[..start], formatted, &rest[end..])
}

/// `Map.GetBlocksX` and `GetBlocksY`: the lower left corner of a cell.
pub(crate) fn corner((col, row): (i32, i32)) -> Vec2 {
    Vec2::new(col as f32, row as f32) * TILE - TILE * 0.5
}

/// `collumn` and `row` of `TestVanDammeAnim`.
pub(crate) fn hero_cell(feet: Vec2) -> (i32, i32) {
    let cell = (feet + Vec2::new(TILE * 0.5, TILE)) / TILE;
    (cell.x as i32, cell.y as i32)
}

/// `SpawnMooksAction`: `count` enemies stand evenly over the width of `range`, a
/// single one at random.
pub(super) fn place_in_row(i: u32, count: u32, range: Vec2, rng: &mut u32) -> Vec2 {
    let across = if count > 1 {
        (range.x / (count - 1) as f32).trunc() * i as f32
    } else {
        range.x * next_unit(rng)
    };
    Vec2::new(across, range.y * next_unit(rng)) - range * 0.5
}

/// `SpawnMooksAction.SpawnTruck`: beyond the right edge of the picture if the
/// road goes on there, otherwise at its place if nobody sees it.
pub(super) fn truck_place(grid: &TerrainGrid, camera: &Transform, at: Vec2) -> Option<Vec2> {
    let above = |x: f32| Vec2::new(x, at.y + TILE);
    let ground = ground_top_at(grid, above(at.x));
    let half = view_half(camera);
    let edge = camera.translation.x + half.x;
    let mut x = at.x;
    if edge > at.x - 24.0 {
        let away = (at - camera.translation.truncate()).abs();
        if ground_top_at(grid, above(edge + 24.0)) == ground {
            x = edge + 24.0;
        } else if away.cmple(half + SIGHT_MARGIN).all() {
            return None;
        }
    }
    Some(Vec2::new(x, ground))
}
