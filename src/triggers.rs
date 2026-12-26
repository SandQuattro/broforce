//! Level trigger engine ported from `TriggerManager.cs` / `Trigger.cs`.
//!
//! Evaluates `LevelData.triggers` (`Area`, `OnScreen`, `Time`) and executes
//! delayed `TriggerActionDef` actions (`Collapse`, `Burn`, `Explosion`,
//! `SpawnMooks`, `Bombardment`, `CameraMove`, `LevelEvent`).

use std::collections::VecDeque;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::boss_cutscene;
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, FirePatch, MookKind, spawn_mook_entity};
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::level::{LevelData, TriggerActionDef, TriggerKind};
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::player::{Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::{
    PendingBlockCollapse, PendingBridgeCollapse, TerrainDirty, TerrainGrid, TerrainHealth,
    damage_terrain_cell, schedule_bridge_crumble, schedule_collapse_above,
};
use crate::vfx::{VfxEvent, emit_vfx};

const VIEW_HALF_HEIGHT: f32 = 135.0;

/// `CameraMoveAction`: the camera runs through its targets at constant speeds.
#[derive(Debug, Clone)]
pub struct ScriptedCamera {
    from: Vec2,
    /// Targets still to reach and the seconds for each.
    legs: VecDeque<(Vec2, f32)>,
    /// Seconds since the start of the current leg.
    elapsed: f32,
    hold: bool,
}

impl ScriptedCamera {
    pub fn target(&self) -> Vec2 {
        let (to, seconds) = self.legs[0];
        self.from
            .lerp(to, (self.elapsed / seconds.max(f32::EPSILON)).min(1.0))
    }

    /// Returns `false` once the last target has been reached.
    fn advance(&mut self, dt: f32) -> bool {
        self.elapsed += dt;
        while let Some(&(to, seconds)) = self.legs.front()
            && self.elapsed >= seconds
        {
            self.elapsed -= seconds;
            self.from = to;
            self.legs.pop_front();
        }
        !self.legs.is_empty()
    }
}

/// `LetterBoxController`: height of the black bars, 1 = full.
#[derive(Debug, Clone, Default)]
pub struct LetterBox {
    from: f32,
    to: f32,
    elapsed: f32,
    seconds: f32,
}

impl LetterBox {
    #[cfg(test)]
    pub fn at(amount: f32) -> Self {
        Self {
            to: amount,
            ..default()
        }
    }

    pub fn amount(&self) -> f32 {
        if self.elapsed >= self.seconds {
            return self.to;
        }
        self.from + (self.to - self.from) * self.elapsed / self.seconds
    }

    fn move_to(&mut self, amount: f32, seconds: f32) {
        *self = Self {
            from: self.amount(),
            to: amount,
            elapsed: 0.0,
            seconds,
        };
    }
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
    pub letterbox: LetterBox,
    /// A camera move with black bars hides the HUD until it is over.
    pub hud_hidden: bool,
}

impl TriggerRuntime {
    pub fn reset(&mut self, count: usize) {
        self.fired = vec![false; count];
        self.pending.clear();
        self.elapsed = 0.0;
        self.camera_override = None;
        self.letterbox = LetterBox::default();
        self.hud_hidden = false;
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
    pub cutscenes: Option<ResMut<'w, CutsceneQueue>>,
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

    rt.letterbox.elapsed += dt;
    if rt.camera_override.as_mut().is_some_and(|c| !c.advance(dt)) {
        rt.camera_override = None;
        rt.letterbox.move_to(0.0, 1.25);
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
                max_x >= c.x - VIEW_HALF_WIDTH
                    && min_x <= c.x + VIEW_HALF_WIDTH
                    && max_y >= c.y - VIEW_HALF_HEIGHT
                    && min_y <= c.y + VIEW_HALF_HEIGHT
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
                col,
                row,
                duration,
                hold,
                letterbox,
                legs,
                ..
            } => {
                let cell = |col, row| Vec2::new(col as f32 * TILE, row as f32 * TILE);
                let first = (cell(col, row), duration);
                let legs = legs.iter().map(|&(c, r, seconds)| (cell(c, r), seconds));
                rt.camera_override = Some(ScriptedCamera {
                    from: cam_pos.unwrap_or(first.0),
                    legs: std::iter::once(first).chain(legs).collect(),
                    elapsed: 0.0,
                    hold,
                });
                if let Some(amount) = letterbox {
                    rt.letterbox.move_to(amount, duration);
                    rt.hud_hidden = amount > 0.0;
                }
            }
            // `LevelEventActionType.PlayCutscene`.
            TriggerActionDef::LevelEvent {
                action_type: 2,
                cutscene,
                ..
            } => {
                let card = boss_cutscene::by_id(cutscene as usize);
                if let (Some(card), Some(queue)) = (card, world.cutscenes.as_deref_mut()) {
                    queue.0 = Some(card.id);
                }
            }
            // `LevelEventActionType.DeactivateTrigger`.
            TriggerActionDef::LevelEvent {
                action_type: 5,
                cutscene: index,
                ..
            } => {
                if let Some(fired) = rt.fired.get_mut(index as usize) {
                    *fired = true;
                }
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
    if rt.camera_override.is_none() {
        rt.hud_hidden = false;
    }
}

/// `CutsceneController.HoldPlayersStill` and the protection of the heroes while
/// a `CameraMoveAction` has the camera.
pub fn hold_players_still(
    rt: Res<TriggerRuntime>,
    cutscene: Res<CutsceneState>,
    mut input: ResMut<PlayerInput>,
    cam_q: Query<&Transform, (With<ParallaxCamera>, Without<Player>)>,
    mut heroes: Query<(&Transform, &mut PlayerLife), With<Player>>,
) {
    let Some(camera) = rt.camera_override.as_ref().filter(|_| !cutscene.active) else {
        return;
    };
    for (tf, mut life) in &mut heroes {
        // `SortOfFollow.IsItSortOfVisible` with its buffer of 28 units.
        let visible = cam_q.single().is_ok_and(|cam| {
            let away = (tf.translation - cam.translation).abs();
            away.x <= VIEW_HALF_WIDTH + 28.0 && away.y <= VIEW_HALF_HEIGHT + 28.0
        });
        if camera.hold {
            let left = camera.legs[0].1 - camera.elapsed;
            life.invuln = life.invuln.max(left + 1.0);
        } else if !visible {
            life.invuln = life.invuln.max(1.5);
        }
    }
    if camera.hold {
        *input = PlayerInput::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{LevelMeta, TriggerDef};
    use std::time::Duration;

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
            hero(),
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

    fn hero() -> Player {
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
        }
    }

    /// Level with a single trigger that fires at once.
    fn level_with(actions: Vec<TriggerActionDef>) -> LevelData {
        let cells = vec![vec![0u8; 100]; 60];
        LevelData {
            width: 100,
            height: 60,
            spawn_tile: (5, 19),
            meta: LevelMeta::default(),
            fg_lines: vec![],
            bg_lines: vec![],
            raw_terrain: cells.clone(),
            raw_back: cells,
            doodads: vec![],
            triggers: vec![TriggerDef {
                kind: TriggerKind::Time,
                bottom_left: (0, 0),
                upper_right: (0, 0),
                only_once: true,
                actions,
            }],
        }
    }

    /// Headless app that advances by 0.05 s per update.
    fn trigger_app(actions: Vec<TriggerActionDef>) -> App {
        let level = level_with(actions);
        let grid = TerrainGrid::from_level(&level);
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .insert_resource(TerrainHealth::from_grid(&grid))
            .insert_resource(level)
            .insert_resource(grid)
            .init_resource::<TerrainDirty>()
            .init_resource::<PendingBridgeCollapse>()
            .init_resource::<PendingBlockCollapse>()
            .init_resource::<TriggerRuntime>()
            .init_resource::<CutsceneQueue>()
            .init_resource::<CutsceneState>()
            .init_resource::<PlayerInput>()
            .add_systems(
                Update,
                (
                    |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(0.05)),
                    hold_players_still,
                    update_triggers,
                )
                    .chain(),
            );
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(368.0, 464.0, 0.0)));
        app
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(seconds / 0.05).round() as u32 {
            app.update();
        }
    }

    #[test]
    fn cutscene_event_queues_the_boss_card_once() {
        let mut app = trigger_app(vec![TriggerActionDef::LevelEvent {
            delay: 0.2,
            action_type: 2,
            cutscene: 105,
        }]);
        run(&mut app, 0.15);
        assert_eq!(app.world().resource::<CutsceneQueue>().0, None);
        run(&mut app, 0.15);
        let queued = app.world_mut().resource_mut::<CutsceneQueue>().0.take();
        assert_eq!(queued, Some(105));
        run(&mut app, 1.0);
        assert_eq!(app.world().resource::<CutsceneQueue>().0, None);
    }

    #[test]
    fn deactivated_trigger_does_not_fire() {
        let mut app = trigger_app(vec![TriggerActionDef::LevelEvent {
            delay: 0.0,
            action_type: 5,
            cutscene: 1,
        }]);
        // As in `level_beefysatan`: the camera of the second try.
        app.world_mut()
            .resource_mut::<LevelData>()
            .triggers
            .push(TriggerDef {
                kind: TriggerKind::Time,
                bottom_left: (1, 0),
                upper_right: (0, 0),
                only_once: false,
                actions: vec![boss_camera(false)],
            });
        run(&mut app, 1.5);
        let runtime = app.world().resource::<TriggerRuntime>();
        assert!(runtime.camera_override.is_none());
    }

    /// The way of the `level_hell_portal` camera, shortened.
    fn boss_camera(hold: bool) -> TriggerActionDef {
        TriggerActionDef::CameraMove {
            delay: 0.0,
            col: 63,
            row: 29,
            zoom: 1.0,
            duration: 1.0,
            hold,
            letterbox: Some(1.0),
            legs: vec![(63, 29, 2.0), (63, 39, 0.5)],
        }
    }

    #[test]
    fn camera_move_runs_through_all_legs_at_constant_speed() {
        let mut app = trigger_app(vec![boss_camera(true)]);
        let target = |app: &App| {
            let camera = &app.world().resource::<TriggerRuntime>().camera_override;
            camera.as_ref().map(ScriptedCamera::target)
        };
        run(&mut app, 0.55);
        // Starts at x 368 and needs one second to 1008.
        let half_way = target(&app).unwrap();
        assert!((half_way.x - 688.0).abs() < 40.0, "{half_way}");
        assert_eq!(half_way.y, 464.0);
        run(&mut app, 2.0);
        assert_eq!(target(&app), Some(Vec2::new(1008.0, 464.0)), "it waits");
        run(&mut app, 0.75);
        let up = target(&app).unwrap();
        assert!(up.y > 480.0 && up.y < 624.0, "{up}");
        run(&mut app, 0.4);
        assert_eq!(target(&app), None, "the hero has the camera back");
    }

    #[test]
    fn held_hero_ignores_input_and_enemies_until_the_camera_returns() {
        let mut app = trigger_app(vec![boss_camera(true)]);
        let hero = (hero(), PlayerLife::default(), Transform::default());
        let hero = app.world_mut().spawn(hero).id();
        let press = |app: &mut App| {
            app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
            app.update();
            app.world().resource::<PlayerInput>().fire_held
        };
        run(&mut app, 0.1);
        assert!(!press(&mut app), "held");
        let life = app.world().get::<PlayerLife>(hero).unwrap();
        assert!(life.invuln > 1.0);
        // The card itself still has to see the button.
        app.world_mut().resource_mut::<CutsceneState>().active = true;
        assert!(press(&mut app));
        app.world_mut().resource_mut::<CutsceneState>().active = false;
        run(&mut app, 4.0);
        assert!(press(&mut app), "released");
    }

    #[test]
    fn camera_move_without_hold_protects_only_a_hero_out_of_view() {
        let mut app = trigger_app(vec![boss_camera(false)]);
        let mut spawn = |x: f32| {
            let at = Transform::from_xyz(x, 464.0, 0.0);
            app.world_mut()
                .spawn((hero(), PlayerLife::default(), at))
                .id()
        };
        let (seen, unseen) = (spawn(400.0), spawn(1200.0));
        app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
        run(&mut app, 0.1);
        assert!(app.world().resource::<PlayerInput>().fire_held);
        let invuln = |e| app.world().get::<PlayerLife>(e).unwrap().invuln;
        assert_eq!(invuln(seen), 0.0);
        assert_eq!(invuln(unseen), 1.5);
    }

    #[test]
    fn letterbox_slides_in_with_the_camera_and_out_after_it() {
        let mut app = trigger_app(vec![boss_camera(true)]);
        let bars = |app: &App| app.world().resource::<TriggerRuntime>().letterbox.amount();
        run(&mut app, 0.55);
        assert!((bars(&app) - 0.5).abs() < 0.06, "{}", bars(&app));
        assert!(app.world().resource::<TriggerRuntime>().hud_hidden);
        run(&mut app, 2.0);
        assert_eq!(bars(&app), 1.0);
        run(&mut app, 1.2);
        assert!(!app.world().resource::<TriggerRuntime>().hud_hidden);
        assert!(bars(&app) > 0.5);
        run(&mut app, 1.3);
        assert_eq!(bars(&app), 0.0);
    }
}
