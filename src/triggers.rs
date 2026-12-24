//! Level trigger engine ported from `TriggerManager.cs` / `Trigger.cs`.
//!
//! Evaluates `LevelData.triggers` (`Area`, `OnScreen`, `Time`) and executes
//! delayed `TriggerActionDef` actions (`Collapse`, `Burn`, `Explosion`,
//! `SpawnMooks`, `Bombardment`, `CameraMove`, `LevelEvent`).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::doodads::{DoodadSprites, FirePatch, MookKind, spawn_mook_entity};
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::level::{LevelData, TriggerActionDef, TriggerKind};
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::player::{Explosion, Player, PlayerIntro, SPRITE_OFFSET_Y};
use crate::terrain::{
    PendingBlockCollapse, PendingBridgeCollapse, TerrainDirty, TerrainGrid, TerrainHealth,
    damage_terrain_cell, schedule_bridge_crumble, schedule_collapse_above,
};
use crate::vfx::{VfxEvent, emit_vfx};

#[derive(Debug, Clone)]
pub struct ScriptedCamera {
    pub target: Vec2,
    pub timer: f32,
}

#[derive(Debug, Clone)]
struct PendingTriggerAction {
    timer: f32,
    action: TriggerActionDef,
}

/// Runtime state of all triggers on the active level.
#[derive(Resource, Default, Debug)]
pub struct TriggerRuntime {
    pub fired: Vec<bool>,
    pending: Vec<PendingTriggerAction>,
    pub elapsed: f32,
    pub camera_override: Option<ScriptedCamera>,
}

impl TriggerRuntime {
    pub fn reset(&mut self, count: usize) {
        self.fired = vec![false; count];
        self.pending.clear();
        self.elapsed = 0.0;
        self.camera_override = None;
    }
}

#[derive(SystemParam)]
pub struct TriggerWorld<'w> {
    pub grid: ResMut<'w, TerrainGrid>,
    pub terrain_hp: ResMut<'w, TerrainHealth>,
    pub dirty: ResMut<'w, TerrainDirty>,
    pub bridges: ResMut<'w, PendingBridgeCollapse>,
    pub collapses: ResMut<'w, PendingBlockCollapse>,
    pub doodad_sprites: Option<Res<'w, DoodadSprites>>,
    pub extraction: Option<ResMut<'w, ExtractionState>>,
    pub booms: Option<ResMut<'w, Messages<Explosion>>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
}

#[allow(clippy::too_many_arguments)]
pub fn update_triggers(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<LevelData>,
    mut rt: ResMut<TriggerRuntime>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    mut world: TriggerWorld,
    player_q: Query<(&Transform, Option<&PlayerIntro>), With<Player>>,
    cam_q: Query<&Transform, (With<ParallaxCamera>, Without<Player>)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    if rt.fired.len() != level.triggers.len() {
        rt.fired.resize(level.triggers.len(), false);
    }
    let dt = time.delta_secs().clamp(0.0, 0.05);
    rt.elapsed += dt;

    if let Some(cam) = rt.camera_override.as_mut() {
        cam.timer -= dt;
        if cam.timer <= 0.0 {
            rt.camera_override = None;
        }
    }

    let player_feet = player_q.single().ok().and_then(|(tf, intro)| {
        if intro.is_some_and(|i| i.pending) {
            None
        } else {
            Some(tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
        }
    });
    let cam_pos = cam_q.single().ok().map(|tf| tf.translation.truncate());

    // 1) Evaluate unfired triggers.
    for (idx, tr) in level.triggers.iter().enumerate() {
        if rt.fired[idx] {
            continue;
        }
        let min_x = tr.bottom_left.0 as f32 * TILE - TILE * 0.5;
        let min_y = tr.bottom_left.1 as f32 * TILE - TILE * 0.5;
        let max_x = tr.upper_right.0 as f32 * TILE + TILE * 0.5;
        let max_y = tr.upper_right.1 as f32 * TILE + TILE * 0.5;

        let triggered = match tr.kind {
            TriggerKind::Area => player_feet
                .is_some_and(|p| p.x >= min_x && p.x <= max_x && p.y >= min_y && p.y <= max_y),
            TriggerKind::OnScreen => cam_pos.is_some_and(|c| {
                let half_h = 135.0;
                max_x >= c.x - VIEW_HALF_WIDTH
                    && min_x <= c.x + VIEW_HALF_WIDTH
                    && max_y >= c.y - half_h
                    && min_y <= c.y + half_h
            }),
            TriggerKind::Time => rt.elapsed >= tr.bottom_left.0 as f32,
        };
        if triggered {
            rt.fired[idx] = true;
            for act in &tr.actions {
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
        match act {
            TriggerActionDef::Collapse { col, row, .. } => {
                if col >= 0 && row >= 0 {
                    let (ux, uy) = (col as usize, row as usize);
                    if ux < world.grid.width && uy < world.grid.height {
                        let raw = world.grid.cells[uy][ux];
                        if raw != 0 {
                            let _ = damage_terrain_cell(
                                &mut world.grid,
                                &mut world.terrain_hp,
                                ux,
                                uy,
                                999,
                            );
                            world.dirty.0 = true;
                            let pos = Vec2::new(ux as f32 * TILE, uy as f32 * TILE);
                            emit_sfx(&mut world.sfx, Sfx::TileBreakDirt);
                            emit_vfx(
                                &mut world.vfx,
                                VfxEvent::CeilingDebris {
                                    pos,
                                    stone: matches!(raw, 2 | 8 | 12 | 21),
                                },
                            );
                            schedule_bridge_crumble(
                                &world.grid,
                                &mut world.bridges,
                                ux,
                                uy,
                                raw == 4,
                            );
                            schedule_collapse_above(
                                &world.grid,
                                &mut world.collapses,
                                ux,
                                uy,
                                raw,
                                1.0,
                            );
                        }
                    }
                }
            }
            TriggerActionDef::Burn { col, row, .. } => {
                let pos = Vec2::new(col as f32 * TILE, row as f32 * TILE + TILE * 0.5);
                commands.spawn((
                    FirePatch::new(5.5, 2),
                    Transform::from_xyz(pos.x, pos.y, crate::doodads::Z_DOODAD),
                ));
                emit_vfx(&mut world.vfx, VfxEvent::FlamePuff { pos });
            }
            TriggerActionDef::Explosion {
                col, row, damage, ..
            } => {
                if let Some(booms) = world.booms.as_deref_mut() {
                    booms.write(Explosion {
                        pos: Vec2::new(col as f32 * TILE, row as f32 * TILE),
                        radius: 44.0,
                        damage: damage.max(30),
                    });
                }
            }
            TriggerActionDef::SpawnMooks {
                col,
                row,
                mooks,
                suicide_mooks,
                parachute,
                x_range,
                y_range,
                ..
            } => {
                let Some(sprites) = world.doodad_sprites.as_deref() else {
                    continue;
                };
                let total = (mooks + suicide_mooks).max(1);
                for k in 0..total {
                    let kind = if k < mooks {
                        MookKind::Regular
                    } else {
                        MookKind::Suicide
                    };
                    let frac = if total > 1 {
                        (k as f32 / (total - 1) as f32) - 0.5
                    } else {
                        0.0
                    };
                    let sx = col as f32 * TILE + frac * x_range;
                    let sy = row as f32 * TILE + (k % 2) as f32 * (y_range * 0.25);
                    spawn_mook_entity(
                        &mut commands,
                        sprites,
                        Vec2::new(sx, sy),
                        kind,
                        parachute,
                        true,
                    );
                }
            }
            TriggerActionDef::Bombardment {
                col,
                row,
                fireball,
                damage,
                ..
            } => {
                let center = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                if let Some(booms) = world.booms.as_deref_mut() {
                    booms.write(Explosion {
                        pos: center,
                        radius: 48.0,
                        damage: damage.max(35),
                    });
                }
                if fireball {
                    commands.spawn((
                        FirePatch::new(5.0, 2),
                        Transform::from_xyz(center.x, center.y + 8.0, crate::doodads::Z_DOODAD),
                    ));
                }
            }
            TriggerActionDef::CameraMove {
                col, row, duration, ..
            } => {
                rt.camera_override = Some(ScriptedCamera {
                    target: Vec2::new(col as f32 * TILE, row as f32 * TILE),
                    timer: duration.clamp(0.5, 4.0),
                });
            }
            TriggerActionDef::LevelEvent { action_type, .. } => {
                // `LevelEventActionType::CallHelicopter` (7): call extraction chopper.
                if action_type == 7
                    && let Some(ext) = world.extraction.as_deref_mut()
                    && !ext.heli_active()
                    && let Some(p) = player_feet
                {
                    ext.call(p, world.grid.world_size());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{LevelMeta, TriggerDef};

    #[test]
    fn area_trigger_collapses_and_burns_blocks_with_delay() {
        use std::time::Duration;
        let mut cells = vec![vec![0u8; 30]; 24];
        cells[18][22] = 4; // bridge block
        cells[18][19] = 1; // dirt block
        let level = LevelData {
            width: 30,
            height: 24,
            spawn_tile: (5, 19),
            meta: LevelMeta::default(),
            fg_lines: vec![],
            bg_lines: vec![],
            raw_terrain: cells.clone(),
            raw_back: vec![vec![0; 30]; 24],
            doodads: vec![],
            triggers: vec![TriggerDef {
                kind: TriggerKind::Area,
                bottom_left: (17, 16),
                upper_right: (22, 22),
                only_once: true,
                actions: vec![
                    TriggerActionDef::Collapse {
                        delay: 0.0,
                        col: 22,
                        row: 18,
                    },
                    TriggerActionDef::Burn {
                        delay: 0.2,
                        col: 19,
                        row: 18,
                    },
                ],
            }],
        };
        let grid = TerrainGrid::from_level(&level);
        let hp = TerrainHealth::from_grid(&grid);

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(level);
        app.insert_resource(grid);
        app.insert_resource(hp);
        app.insert_resource(TerrainDirty::default());
        app.insert_resource(PendingBridgeCollapse::default());
        app.insert_resource(PendingBlockCollapse::default());
        app.insert_resource(TriggerRuntime::default());
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(0.05)),
                update_triggers,
            )
                .chain(),
        );
        // Spawn player inside [17,16]..[22,22]
        app.world_mut().spawn((
            Player {
                spawn: Vec2::new(304.0, 288.0),
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: crate::player::Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: 0.1,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 6,
                using_special: false,
                special_thrown: false,
            },
            Transform::from_xyz(19.0 * TILE, 19.0 * TILE + SPRITE_OFFSET_Y, 0.0),
        ));

        app.update();
        assert_eq!(
            app.world().resource::<TerrainGrid>().cells[18][22],
            0,
            "immediate Collapse action destroys bridge cell (22, 18)"
        );
        assert!(app.world().resource::<TerrainDirty>().0);

        // Advance 0.25s -> delayed Burn spawns a FirePatch!
        for _ in 0..5 {
            app.update();
        }
        let fires = app
            .world_mut()
            .query::<&FirePatch>()
            .iter(app.world())
            .count();
        assert_eq!(fires, 1, "delayed Burn action spawns a FirePatch");
    }
}
