//! Level trigger engine ported from `TriggerManager.cs` / `Trigger.cs`.
//!
//! Evaluates `LevelData.triggers` (`Area`, `OnScreen`, `Time`, `Entity`) and executes
//! delayed `TriggerActionDef` actions (`Collapse`, `Explosion`, `SpawnMooks`,
//! `Bombardment`, `CameraMove`, `LevelEvent`).

use std::collections::{HashMap, HashSet, VecDeque};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::alarms::AlarmTower;
use crate::ambush::Ambush;
use crate::assets::L1TerrainSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::bombardment::Bombardment;
use crate::bone_worm::BoneWorm;
use crate::boss_cutscene;
use crate::bosses::{
    AlienGiantBossSandworm, AlienGiantSandWorm, BroodWorm, Elevator, GiantElevator,
    WallOfGunsTurret,
};
use crate::brotality::Brotality;
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{
    Blaze, DoodadSprites, Mook, MookExtra, MookKind, PureEvil, SatanAi, spawn_mook_corpse,
    spawn_mook_entity, spawn_parachuted_ammo_crate, spawn_parachuted_cage,
};
use crate::enemies::ground_top_at;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::level::{BroCall, LevelData, TriggerActionDef, TriggerDef, TriggerKind};
use crate::menu::{GameScreen, is_playing};
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::pathing::Cell;
use crate::player::{
    EnemyExplosion, Explosion, ImmuneToOutOfBounds, Player, PlayerIntro, PlayerLife, PlayerLives,
    SPRITE_OFFSET_Y, UnitBlast,
};
use crate::scenes::{Acting, Call, Role};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth, crush_terrain_cell};
use crate::vehicles::tanks::MookTank;
use crate::vehicles::trucks::{Z_TRUCK, spawn_truck};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};
use crate::villagers::{Villager, kill_quietly};
use crate::weather::Weather;

/// `HiddenExplosives`.
pub const HIDDEN_EXPLOSIVES: UnitBlast = UnitBlast::new(69.6, 58.0, 640.0, 300.0);
const VIEW_HALF_HEIGHT: f32 = 135.0;
/// `SortOfFollow.IsItSortOfVisible`.
const SIGHT_MARGIN: f32 = 28.0;

/// `Mathf.Clamp(Time.deltaTime, 0, 0.03334)` of `TriggerManager` and its actions.
const MAX_DT: f32 = 0.03334;
/// `CameraMoveAction.Update`: speed of the game while the fire button is held.
const FAST_FORWARD: f32 = 3.0;

/// `LevelEventAction` for the boss of the level: `LevelEventActionType` and its
/// argument.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct LevelCue {
    pub kind: i32,
    pub arg: i32,
}

#[derive(Debug, Clone, Copy)]
struct Leg {
    to: Vec2,
    seconds: f32,
    zoom: f32,
}

/// `CameraMoveAction`: the camera runs through its targets at constant speeds.
#[derive(Debug, Clone)]
pub struct ScriptedCamera {
    from: Vec2,
    from_zoom: f32,
    /// Targets still to reach.
    legs: VecDeque<Leg>,
    /// Seconds left of the current leg.
    left: f32,
    /// Seconds since the start.
    age: f32,
    hold: bool,
    lock_zoom: bool,
    lock_x: bool,
    lock_y: bool,
    /// A move with further targets always ends at the normal zoom.
    several: bool,
}

impl ScriptedCamera {
    /// Target and zoom of the current moment.
    fn aim(&self) -> (Vec2, f32) {
        let leg = self.legs[0];
        let done = 1.0 - (self.left / leg.seconds.max(f32::EPSILON)).clamp(0.0, 1.0);
        (
            self.from.lerp(leg.to, done),
            self.from_zoom.lerp(leg.zoom, done),
        )
    }
}

/// `SortOfFollow.snapBackTime`: the way from a scripted picture to the usual one.
#[derive(Debug, Clone)]
struct SnapBack {
    /// `None` if only the zoom changes.
    from: Option<Vec2>,
    size: f32,
    left: f32,
    seconds: f32,
}

impl SnapBack {
    fn progress(&self) -> f32 {
        1.0 - self.left / self.seconds
    }
}

/// The zoom of `SortOfFollow`.
#[derive(Debug, Clone)]
pub struct CameraView {
    /// Shown part of the level, 1 = 454 units, smaller = closer.
    pub size: f32,
    /// `zoomLevel`: the size the view is heading for.
    goal: f32,
    /// `zoomLevelLocked`: a boss fight keeps its size.
    locked: bool,
    /// `lockedCameraX`: the middle of the picture while the hero has the camera.
    pub lock_x: Option<f32>,
    /// `lockedCameraY`: locked vertical camera center.
    pub lock_y: Option<f32>,
    snap_back: Option<SnapBack>,
}

impl Default for CameraView {
    fn default() -> Self {
        Self {
            size: 1.0,
            goal: 1.0,
            locked: false,
            lock_x: None,
            lock_y: None,
            snap_back: None,
        }
    }
}

impl CameraView {
    fn set_goal(&mut self, zoom: f32) {
        if !self.locked {
            self.goal = zoom;
        }
    }

    /// The end of a scripted move at `from`.
    fn release(&mut self, from: Vec2, zoom: f32, lock: bool, lock_x: bool, lock_y: bool) {
        if lock {
            if !self.locked {
                self.size = zoom;
            }
            self.goal = zoom;
        } else {
            self.set_goal(zoom);
            if let Some(snap) = &self.snap_back {
                self.goal = snap.size.lerp(self.goal, snap.progress());
            }
        }
        self.locked = lock;
        self.lock_x = lock_x.then_some(from.x);
        self.lock_y = lock_y.then_some(from.y);
        self.glide_from(from);
    }

    fn glide_from(&mut self, from: Vec2) {
        self.snap_back = Some(SnapBack {
            from: Some(from),
            size: self.goal,
            left: 1.0,
            seconds: 1.0,
        });
    }

    /// `SortOfFollow.ForceSlowSnapBackZoom`.
    pub fn ease_to(&mut self, zoom: f32, seconds: f32) {
        self.locked = false;
        self.snap_back = Some(SnapBack {
            from: None,
            size: self.goal,
            left: seconds,
            seconds,
        });
        self.goal = zoom;
    }

    pub(crate) fn advance(&mut self, dt: f32) {
        if !self.locked {
            self.size = match &self.snap_back {
                Some(snap) => snap.size.lerp(self.goal, snap.progress()),
                None => self.goal,
            };
        }
        if let Some(snap) = &mut self.snap_back {
            snap.left -= dt;
            if snap.left <= 0.0 {
                self.snap_back = None;
            }
        }
    }

    /// Where the camera comes from on its way back to the hero, and how much of
    /// that way is done.
    pub fn way_back(&self) -> Option<(Vec2, f32)> {
        let snap = self.snap_back.as_ref()?;
        Some((snap.from?, snap.progress()))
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

/// `CharacterAction` of the heroes: the place and the seconds left.
#[derive(Debug, Clone, Copy)]
struct Walk {
    cell: (i32, i32),
    left: f32,
}

#[derive(Debug, Clone)]
struct PendingTriggerAction {
    timer: f32,
    action: TriggerActionDef,
}

/// Active continuous `VariableAction` (`IncrementOverTime` / `DecrementOverTime`).
#[derive(Debug, Clone)]
struct VariableRate {
    name: String,
    rate: f32,
}

/// Active `LevelEventActionType.TextDisplayContinuous` action.
#[derive(Debug, Clone)]
struct ActiveTextDisplay {
    action_name: String,
    display_decimals: bool,
    template: String,
}

/// Active `SandwormCallAction`: waits until `pos` is visible (`-80, +48` buffer)
/// and an `AlienGiantSandWorm` is available to reposition and restart.
#[derive(Debug, Clone, Copy)]
struct PendingSandwormCall {
    pos: Vec2,
    direction: i32,
}

/// `TimeController.StopTime`: smooth slowdown and recovery of `time_scale`.
#[derive(Debug, Clone, Copy)]
struct TimeSlowState {
    left: f32,
    elapsed: f32,
    target: f32,
    scaling_down: bool,
}

/// Runtime state of all triggers on the active level.
#[derive(Resource, Debug)]
pub struct TriggerRuntime {
    pub fired: Vec<bool>,
    /// `Trigger.enabled`: initialized from `TriggerDef.start_enabled` and toggled
    /// by `LevelEventActionType.ActivateTrigger (4)` / `DeactivateTrigger (5)`.
    pub enabled: Vec<bool>,
    /// Initial `Map.IsBlockSolid` grid snapshots for `CheckTerrain` triggers
    /// (`TriggerFactory.CreateTrigger`).
    terrain_snapshots: Vec<Option<Vec<bool>>>,
    /// Tracks which cells of each `TriggerKind::Entity` have been observed
    /// alive in the world so despawned units trigger `entity == null`.
    entity_seen: Vec<Vec<bool>>,
    /// Alive enemy entities (`Mook` and `MookTank`) seen last frame for `TriggerKind::EnemyDeath`.
    tracked_enemies: HashSet<Entity>,
    /// Per-trigger `Trigger.enemyDeathCount` for `TriggerKind::EnemyDeath`.
    enemy_death_counts: Vec<i32>,
    pending: Vec<PendingTriggerAction>,
    pub elapsed: f32,
    /// Running moves; the oldest one has the camera.
    cameras: Vec<ScriptedCamera>,
    pub view: CameraView,
    pub letterbox: LetterBox,
    /// A camera move with black bars hides the HUD until it is over.
    pub hud_hidden: bool,
    /// Speed of the game, above 1 while the player skips through a camera move.
    pub time_scale: f32,
    /// `TimeController.StopTime` active slowdown state.
    time_slow: Option<TimeSlowState>,
    /// A boss that draws the camera to itself.
    pub boss_view: Option<Vec2>,
    walk: Option<Walk>,
    bombardments: Vec<Bombardment>,
    ambushes: Vec<Ambush>,
    sandworm_calls: Vec<PendingSandwormCall>,
    /// `TriggerManager.triggerVariables`.
    variables: HashMap<String, f32>,
    variable_rates: Vec<VariableRate>,
    text_displays: Vec<ActiveTextDisplay>,
    /// `TopTextDisplay`: current top-center HUD text and `vanishDelay` (0.25 s).
    pub top_text: Option<String>,
    top_text_vanish: f32,
}

impl Default for TriggerRuntime {
    fn default() -> Self {
        Self {
            fired: Vec::new(),
            enabled: Vec::new(),
            terrain_snapshots: Vec::new(),
            entity_seen: Vec::new(),
            tracked_enemies: HashSet::new(),
            enemy_death_counts: Vec::new(),
            pending: Vec::new(),
            elapsed: 0.0,
            cameras: Vec::new(),
            view: CameraView::default(),
            letterbox: LetterBox::default(),
            hud_hidden: false,
            time_scale: 1.0,
            time_slow: None,
            boss_view: None,
            walk: None,
            bombardments: Vec::new(),
            ambushes: Vec::new(),
            sandworm_calls: Vec::new(),
            variables: HashMap::new(),
            variable_rates: Vec::new(),
            text_displays: Vec::new(),
            top_text: None,
            top_text_vanish: 0.0,
        }
    }
}

impl TriggerRuntime {
    pub fn camera_target(&self) -> Option<Vec2> {
        self.cameras.first().map(|c| c.aim().0)
    }

    #[cfg(test)]
    pub fn variable(&self, name: &str) -> Option<f32> {
        self.variables.get(name).copied()
    }

    /// `SortOfFollow.ReturnToNormal`: the hero has the camera back.
    pub fn release_boss_view(&mut self, camera: Vec2) {
        self.boss_view = None;
        self.view.lock_x = None;
        self.view.lock_y = None;
        self.view.set_goal(1.0);
        self.view.glide_from(camera);
    }

    /// `TimeController.Update`: steps active `TimeSlowdown` using unscaled `dt`.
    fn advance_time_slow(&mut self, unscaled_dt: f32) {
        let Some(mut slow) = self.time_slow else {
            return;
        };
        if slow.left > 0.0 {
            slow.left -= unscaled_dt;
            slow.elapsed += unscaled_dt;
            if slow.scaling_down {
                let t = (slow.elapsed * 4.0).clamp(0.0, 1.0);
                self.time_scale = 1.0 + (slow.target - 1.0) * t;
                if self.time_scale <= slow.target {
                    self.time_scale = slow.target;
                    slow.scaling_down = false;
                }
            }
        }
        if slow.left <= 0.0 {
            self.time_scale += unscaled_dt * 5.0;
            if self.time_scale >= 1.0 {
                self.time_scale = 1.0;
                self.time_slow = None;
                return;
            }
        }
        self.time_slow = Some(slow);
    }

    fn advance_cameras(&mut self, dt: f32) {
        let mut ended = false;
        let mut i = 0;
        while i < self.cameras.len() {
            let camera = &mut self.cameras[i];
            camera.left -= dt;
            camera.age += dt;
            let (_, zoom) = camera.aim();
            if i == 0 {
                self.view.set_goal(zoom);
            }
            if camera.left > 0.0 {
                i += 1;
                continue;
            }
            self.time_scale = 1.0;
            let reached = camera.legs[0];
            if let Some(next) = camera.legs.get(1) {
                camera.left = next.seconds;
                camera.from = reached.to;
                camera.from_zoom = self.view.goal;
                camera.legs.pop_front();
                i += 1;
                continue;
            }
            let camera = self.cameras.remove(i);
            ended = true;
            self.letterbox.move_to(0.0, 1.25);
            let locks = (camera.lock_zoom, camera.lock_x, camera.lock_y);
            self.view
                .release(reached.to, reached.zoom, locks.0, locks.1, locks.2);
            if camera.several && !camera.lock_zoom {
                self.view.set_goal(1.0);
            }
        }
        let waiting =
            |p: &PendingTriggerAction| matches!(p.action, TriggerActionDef::CameraMove { .. });
        if ended && self.cameras.is_empty() && !self.pending.iter().any(waiting) {
            self.view.set_goal(1.0);
            self.hud_hidden = false;
        }
    }

    /// The level starts anew. If the hero just tries it `again`, the events that
    /// happen only once are over: they introduce the boss.
    pub fn reset(&mut self, triggers: &[TriggerDef], again: bool) {
        let over = |(i, tr): (usize, &TriggerDef)| {
            again && tr.only_once && self.fired.get(i).is_some_and(|&fired| fired)
        };
        *self = Self {
            fired: triggers.iter().enumerate().map(over).collect(),
            enabled: triggers.iter().map(|tr| tr.start_enabled).collect(),
            ..default()
        };
    }
}

#[derive(SystemParam)]
pub struct TriggerWorld<'w> {
    pub grid: ResMut<'w, TerrainGrid>,
    pub terrain_hp: ResMut<'w, TerrainHealth>,
    pub dirty: ResMut<'w, TerrainDirty>,
    pub doodad_sprites: Option<Res<'w, DoodadSprites>>,
    pub interactive_sprites: Option<Res<'w, crate::bosses::InteractiveSprites>>,
    pub extraction: Option<ResMut<'w, ExtractionState>>,
    pub booms: Option<ResMut<'w, Messages<Explosion>>>,
    pub enemy_booms: Option<ResMut<'w, Messages<EnemyExplosion>>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
    pub cutscenes: Option<ResMut<'w, CutsceneQueue>>,
    pub weather: Option<ResMut<'w, Weather>>,
    pub terrain_art: Option<Res<'w, L1TerrainSprites>>,
    pub lives: Option<ResMut<'w, PlayerLives>>,
    pub cues: Option<ResMut<'w, Messages<LevelCue>>>,
    pub brotality: Option<Res<'w, Brotality>>,
    pub shake: Option<ResMut<'w, crate::vfx::CameraShake>>,
}

type QuietVictim = (
    Entity,
    &'static mut Mook,
    Option<&'static mut MookExtra>,
    &'static Transform,
);
type QuietVillager = (&'static Villager, &'static Transform);
type TaggedEvil = (
    &'static mut PureEvil,
    Option<&'static mut SatanAi>,
    &'static Transform,
);
type NotHeroOrCam = (Without<Player>, Without<ParallaxCamera>);

/// Those whom the events of the level can call.
#[derive(SystemParam)]
pub struct Cast<'w, 's> {
    roles: Query<'w, 's, (Entity, &'static Role)>,
    elevators: Query<'w, 's, &'static mut Elevator>,
    giant_elevators: Query<'w, 's, &'static mut GiantElevator>,
    mooks: Query<'w, 's, QuietVictim, NotHeroOrCam>,
    villagers: Query<'w, 's, QuietVillager, NotHeroOrCam>,
    evils: Query<'w, 's, TaggedEvil, NotHeroOrCam>,
    worms: Query<'w, 's, &'static mut BoneWorm>,
    brood_worms: Query<'w, 's, &'static mut BroodWorm>,
    alarms: Query<'w, 's, &'static mut AlarmTower>,
    giant_worms: Query<'w, 's, &'static mut AlienGiantSandWorm>,
    boss_worms: Query<'w, 's, &'static AlienGiantBossSandworm>,
    walls_of_guns: Query<'w, 's, &'static mut WallOfGunsTurret>,
    rolling_boulders: Query<'w, 's, &'static mut crate::rolling_boulder::RollingBoulder>,
}

impl Cast<'_, '_> {
    fn find(&self, cell: Cell) -> Option<Entity> {
        let mut roles = self.roles.iter();
        roles.find_map(|(entity, role)| (role.0 == cell).then_some(entity))
    }
}

/// `Trigger.PassesBrotalityCheck`: the level of the meter without which the action
/// is dropped for good.
fn needed_brotality(action: &TriggerActionDef) -> usize {
    use TriggerActionDef::{Bombardment, SpawnMooks};
    match action {
        Bombardment { .. } => 3,
        SpawnMooks { truck: true, .. } => 2,
        SpawnMooks {
            parachute: true, ..
        } => 1,
        SpawnMooks { alert: true, .. } => 2,
        SpawnMooks {
            suicide_mooks: 1.., ..
        } => 2,
        SpawnMooks { .. } => 1,
        _ => 0,
    }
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

    let player_feet = player_q.single().ok().and_then(|(_, _, tf, intro)| {
        if intro.is_some_and(|i| i.pending) {
            None
        } else {
            Some(tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
        }
    });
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
            TriggerKind::Area => player_feet.is_some_and(|feet| {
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
        match act {
            TriggerActionDef::Collapse { col, row, .. } => {
                if col >= 0 && row >= 0 {
                    let (ux, uy) = (col as usize, row as usize);
                    if ux < world.grid.width && uy < world.grid.height {
                        let raw = world.grid.cells[uy][ux];
                        if raw != 0 {
                            let _ = crush_terrain_cell(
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
                        }
                    }
                }
            }
            TriggerActionDef::Explosion {
                col, row, damage, ..
            } => {
                let pos = Vec2::new(col as f32, row as f32) * TILE;
                let radius = HIDDEN_EXPLOSIVES.kill;
                commands.spawn(Blaze::of_mooks(HIDDEN_EXPLOSIVES.kill * 4.0).at(pos));
                if let Some(booms) = world.booms.as_deref_mut() {
                    booms.write(Explosion {
                        pos,
                        radius,
                        damage,
                        units: HIDDEN_EXPLOSIVES,
                        ..default()
                    });
                }
                if let Some(booms) = world.enemy_booms.as_deref_mut() {
                    booms.write(EnemyExplosion {
                        pos,
                        radius,
                        damage,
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
                alert,
                truck,
                undead,
                boomer,
                satan,
                ..
            } => {
                if undead {
                    if mooks > 0 || suicide_mooks > 0 {
                        crate::warlock::spawn_portals(
                            &mut commands,
                            world.doodad_sprites.as_deref(),
                            &world.grid,
                            col,
                            row,
                            mooks,
                            suicide_mooks,
                            false,
                            8,
                            3,
                            0.333,
                            &mut rng,
                        );
                    }
                    if boomer {
                        crate::warlock::spawn_portals(
                            &mut commands,
                            world.doodad_sprites.as_deref(),
                            &world.grid,
                            col,
                            row,
                            0,
                            0,
                            true,
                            2,
                            0,
                            0.333,
                            &mut rng,
                        );
                    }
                } else if truck {
                    if let Some(sprites) = world.doodad_sprites.as_deref() {
                        let at = corner((col, row));
                        if let Some(feet) = cam
                            .as_ref()
                            .and_then(|cam| truck_place(&world.grid, cam, at))
                        {
                            // The trucks of the level lie below it.
                            spawn_truck(&mut commands, sprites, feet, Z_TRUCK + 0.9);
                        }
                    }
                } else if let Some(sprites) = world.doodad_sprites.as_deref() {
                    let range = Vec2::new(x_range, y_range);
                    // `Mook.Start`: nobody sees a parachute open.
                    let sky = cam.as_ref().filter(|_| parachute).map(|cam| {
                        let (middle, half) = (cam.translation.truncate(), view_half(cam));
                        Rect::from_center_half_size(middle, half)
                    });
                    let (mook_kind, mook_count) = if satan {
                        // `SpawnMooksAction.Start` (`SpawnMooksAction.cs:48-68`):
                        // `spawnSatan && mooksCount > 0` spawns `mookBigGuy`.
                        (MookKind::BigGuy, mooks)
                    } else if mooks >= 200 {
                        // `SpawnMooksAction.cs:82`: `mooksCount >= 200` spawns `evilAgent` (`mooksCount - 200`).
                        (MookKind::Agent, mooks - 200)
                    } else if mooks >= 100 {
                        // `SpawnMooksAction.cs:71`: `100..200` spawns `mookStrong` (`mooksCount - 100`).
                        (MookKind::Regular, mooks - 100)
                    } else {
                        (MookKind::Regular, mooks)
                    };
                    for (kind, count) in
                        [(mook_kind, mook_count), (MookKind::Suicide, suicide_mooks)]
                    {
                        for i in 0..count {
                            let mut feet =
                                corner((col, row)) + place_in_row(i, count, range, &mut rng);
                            if let Some(view) = sky.filter(|v| v.min.x < feet.x && feet.x < v.max.x)
                            {
                                feet.y = feet.y.max(view.max.y + 4.0);
                            }
                            spawn_mook_entity(&mut commands, sprites, feet, kind, parachute, alert);
                        }
                    }
                }
                // `SpawnMooksAction.Start` (`SpawnMooksAction.cs:145-148`): runs after
                // `spawnUndead`/`spawnTruck`, spawning `PureEvil` (`ZSatan`).
                if satan
                    && mooks == 0
                    && let Some(sprites) = world.doodad_sprites.as_deref()
                {
                    let pos = corner((col, row))
                        + Vec2::new(
                            -x_range * 0.5 + x_range * next_unit(&mut rng),
                            -y_range * 0.5 + y_range * next_unit(&mut rng),
                        );
                    let ground = ground_top_at(&world.grid, pos);
                    let fade_in = cam.is_none_or(|c| {
                        let (mid, half) = (c.translation.truncate(), view_half(&c));
                        (pos.x - mid.x).abs() <= half.x + 16.0
                            && (ground - mid.y).abs() <= half.y + 16.0
                    });
                    crate::doodads::spawn_satan(
                        &mut commands,
                        sprites,
                        pos,
                        ground,
                        fade_in,
                        &mut world.vfx,
                    );
                }
            }
            TriggerActionDef::Bombardment {
                col,
                row,
                repeat,
                bomb,
                ..
            } => {
                let target = corner((col, row));
                bomb.send(&mut commands, world.doodad_sprites.as_deref(), target);
                if repeat {
                    rt.bombardments.push(Bombardment::new(target, bomb));
                }
            }
            TriggerActionDef::Ambush(ambush) => {
                rt.ambushes.push(ambush);
            }
            TriggerActionDef::CameraMove {
                hold,
                letterbox,
                lock_zoom,
                lock_x,
                lock_y,
                legs,
                ..
            } => {
                let legs: VecDeque<Leg> = legs
                    .iter()
                    .map(|l| Leg {
                        to: Vec2::new(l.col as f32 * TILE, l.row as f32 * TILE),
                        seconds: l.seconds,
                        zoom: l.zoom,
                    })
                    .collect();
                let first = legs[0];
                let from_zoom = rt.view.goal;
                rt.cameras.push(ScriptedCamera {
                    from: cam_pos.unwrap_or(first.to),
                    from_zoom,
                    several: legs.len() > 2,
                    legs,
                    // The first step belongs to this frame.
                    left: first.seconds - dt,
                    age: 0.0,
                    hold,
                    lock_zoom,
                    lock_x,
                    lock_y,
                });
                if let Some(amount) = letterbox {
                    rt.letterbox.move_to(amount, first.seconds);
                    rt.hud_hidden = amount > 0.0;
                }
            }
            TriggerActionDef::CameraZoom { zoom, seconds, .. } => {
                rt.view.ease_to(zoom, seconds);
            }
            TriggerActionDef::TimeSlowdown {
                scale, duration, ..
            } => {
                rt.time_slow = Some(TimeSlowState {
                    left: duration.max(0.0),
                    elapsed: 0.0,
                    target: scale.clamp(0.05, 1.0),
                    scaling_down: true,
                });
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
            // `LevelEventActionType.ActivateTrigger`.
            TriggerActionDef::LevelEvent {
                action_type: 4,
                cutscene: index,
                ..
            } => {
                if let Some(enabled) = rt.enabled.get_mut(index as usize) {
                    *enabled = true;
                }
                if let Some(fired) = rt.fired.get_mut(index as usize) {
                    *fired = false;
                }
            }
            // `LevelEventActionType.DeactivateTrigger`.
            TriggerActionDef::LevelEvent {
                action_type: 5,
                cutscene: index,
                ..
            } => {
                if let Some(enabled) = rt.enabled.get_mut(index as usize) {
                    *enabled = false;
                }
            }
            TriggerActionDef::Weather {
                weather,
                rain,
                ambience,
                ..
            } => {
                if let Some(sky) = world.weather.as_deref_mut() {
                    sky.change(weather, rain, ambience);
                }
            }
            TriggerActionDef::Bloom {
                intensity,
                threshold,
                ..
            } => {
                if let Some(sky) = world.weather.as_deref_mut() {
                    sky.set_glow(intensity, threshold);
                }
            }
            TriggerActionDef::Cage { col, row, .. } => {
                if let (Some(sprites), Some(art)) = (
                    world.doodad_sprites.as_deref(),
                    world.terrain_art.as_deref(),
                ) {
                    let corner = Vec2::new(col as f32, row as f32) * TILE;
                    spawn_parachuted_cage(&mut commands, sprites, art, corner);
                }
            }
            TriggerActionDef::AmmoCrate { col, row, .. } => {
                spawn_parachuted_ammo_crate(
                    &mut commands,
                    world.doodad_sprites.as_deref(),
                    world.terrain_art.as_deref(),
                    world.grid.is_hell,
                    col,
                    row,
                );
            }
            TriggerActionDef::Walk {
                col, row, seconds, ..
            } => {
                rt.walk = Some(Walk {
                    cell: (col, row),
                    left: seconds,
                });
            }
            TriggerActionDef::Orders { cell, orders, .. } => {
                if let Some(actor) = cast.find(cell) {
                    commands.entity(actor).insert(Acting::new(orders));
                }
            }
            TriggerActionDef::Call { cell, function, .. } => {
                let Some(actor) = cast.find(cell) else {
                    continue;
                };
                match function {
                    Call::DestroyUnit => commands.entity(actor).despawn(),
                    Call::GoUp => {
                        if let Ok(mut elevator) = cast.elevators.get_mut(actor) {
                            elevator.send_up();
                        }
                    }
                    Call::GoDown => {
                        if let Ok(mut elevator) = cast.elevators.get_mut(actor) {
                            elevator.send_down();
                        } else if let Ok(mut giant) = cast.giant_elevators.get_mut(actor) {
                            giant.send_down();
                        }
                    }
                    Call::QuietDeath => {
                        if let Ok((_, mut mook, mut extra, tf)) = cast.mooks.get_mut(actor)
                            && mook.alive
                        {
                            mook.alive = false;
                            if let Some(para) =
                                extra.as_deref_mut().and_then(|e| e.parachute.take())
                            {
                                commands.entity(para).try_despawn();
                            }
                            let who = Victim::of(extra.as_deref());
                            spawn_mook_corpse(
                                &mut commands,
                                world.doodad_sprites.as_deref(),
                                tf.translation.truncate(),
                                Vec2::ZERO,
                                mook.facing,
                                who,
                                Some(0),
                            );
                            commands.entity(mook.gun).try_despawn();
                            commands.entity(actor).try_despawn();
                        } else if let Ok((villager, tf)) = cast.villagers.get(actor) {
                            kill_quietly(
                                &mut commands,
                                world.doodad_sprites.as_deref(),
                                actor,
                                villager,
                                tf.translation.truncate(),
                            );
                        }
                    }
                    Call::Death => {
                        if let Ok((_, mut mook, mut extra, tf)) = cast.mooks.get_mut(actor)
                            && mook.alive
                        {
                            mook.alive = false;
                            if let Some(para) =
                                extra.as_deref_mut().and_then(|e| e.parachute.take())
                            {
                                commands.entity(para).try_despawn();
                            }
                            let who = Victim::of(extra.as_deref());
                            let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                            let vx = -3.0 + 6.0 * next_unit(&mut rng);
                            spawn_mook_corpse(
                                &mut commands,
                                world.doodad_sprites.as_deref(),
                                tf.translation.truncate(),
                                Vec2::new(vx, 0.0),
                                mook.facing,
                                who,
                                Some(0),
                            );
                            emit_sfx(&mut world.sfx, kind.voice(Sfx::MookDeath));
                            commands.entity(mook.gun).try_despawn();
                            commands.entity(actor).try_despawn();
                        }
                    }
                    Call::Gib => {
                        if let Ok((_, mut mook, mut extra, tf)) = cast.mooks.get_mut(actor)
                            && mook.alive
                        {
                            mook.alive = false;
                            if let Some(para) =
                                extra.as_deref_mut().and_then(|e| e.parachute.take())
                            {
                                commands.entity(para).try_despawn();
                            }
                            let pos = tf.translation.truncate();
                            emit_sfx(&mut world.sfx, Sfx::GibSplat);
                            emit_vfx(
                                &mut world.vfx,
                                VfxEvent::GibSplat {
                                    pos,
                                    vel: Vec2::ZERO,
                                },
                            );
                            commands.entity(mook.gun).try_despawn();
                            commands.entity(actor).try_despawn();
                        }
                    }
                    Call::Activate => {
                        if let Ok(mut worm) = cast.worms.get_mut(actor) {
                            worm.activate(&mut world.sfx);
                        } else if let Ok(mut brood) = cast.brood_worms.get_mut(actor) {
                            brood.activate(&mut world.sfx);
                        } else if let Ok(mut alarm) = cast.alarms.get_mut(actor) {
                            alarm.activate();
                        } else if let Ok(mut turret) = cast.walls_of_guns.get_mut(actor) {
                            turret.activate(&mut world.sfx);
                        }
                    }
                    Call::Deactivate => {
                        if let Ok(mut worm) = cast.worms.get_mut(actor) {
                            worm.deactivate();
                        } else if let Ok(mut brood) = cast.brood_worms.get_mut(actor) {
                            brood.deactivate();
                        }
                    }
                    Call::Launch => {
                        if let Ok(mut boulder) = cast.rolling_boulders.get_mut(actor) {
                            boulder.launch();
                            emit_sfx(&mut world.sfx, Sfx::SlabHit);
                        }
                    }
                }
            }
            TriggerActionDef::CallHelicopter { col, row, .. } => {
                if let Some(end) = world.extraction.as_deref_mut() {
                    end.call_at(Vec2::new(col as f32 * TILE, row as f32 * TILE));
                }
            }
            TriggerActionDef::CallFakeHelicopter { col, row, .. } => {
                if let Some(end) = world.extraction.as_deref_mut() {
                    end.call_fake_at(Vec2::new(col as f32 * TILE, row as f32 * TILE));
                }
            }
            TriggerActionDef::CallHellPortal { col, row, .. } => {
                let pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                crate::exit_portal::spawn_exit_portal(&mut commands, pos);
            }
            TriggerActionDef::DamageUnit { cell, damage, .. } => {
                let Some(actor) = cast.find(cell) else {
                    continue;
                };
                if let Ok((mut evil, mut sai, tf)) = cast.evils.get_mut(actor)
                    && evil.alive
                {
                    let dmg = damage.max(1);
                    evil.health -= dmg;
                    let pos = tf.translation.truncate();
                    if evil.health <= 0 {
                        evil.alive = false;
                        emit_sfx(&mut world.sfx, Sfx::SatanDeath);
                        if dmg >= 6 || sai.is_none() {
                            commands.entity(actor).try_despawn();
                            emit_sfx(&mut world.sfx, Sfx::GibSplat);
                            emit_vfx(
                                &mut world.vfx,
                                VfxEvent::GibSplat {
                                    pos,
                                    vel: Vec2::ZERO,
                                },
                            );
                            emit_vfx(&mut world.vfx, VfxEvent::EvilSpunk { pos, count: 8 });
                        } else if let Some(s) = sai.as_deref_mut() {
                            s.using_special = false;
                            s.vel_x = -s.facing * 45.0;
                            evil.vel_y = 95.0;
                            s.dead_frames = 0;
                            s.death_frame = 0;
                            s.death_counter = 0.0;
                            emit_vfx(
                                &mut world.vfx,
                                VfxEvent::BloodBurst {
                                    pos,
                                    count: 8,
                                    big: false,
                                },
                            );
                        }
                    } else if let Some(s) = sai.as_deref_mut() {
                        s.using_special = false;
                        s.panic_timer = 1.6;
                        s.flee_dir = -s.facing;
                    }
                } else if let Ok((_, mut mook, mut extra, tf)) = cast.mooks.get_mut(actor)
                    && mook.alive
                {
                    let dmg = damage.max(1);
                    let survived = if let Some(ex) = extra.as_deref_mut() {
                        ex.hp -= dmg;
                        ex.hp > 0
                    } else {
                        false
                    };
                    if !survived {
                        mook.alive = false;
                        if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                            commands.entity(para).try_despawn();
                        }
                        let who = Victim::of(extra.as_deref());
                        let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                        spawn_mook_corpse(
                            &mut commands,
                            world.doodad_sprites.as_deref(),
                            tf.translation.truncate(),
                            Vec2::ZERO,
                            mook.facing,
                            who,
                            extra.as_deref().map(|e| e.hp),
                        );
                        emit_sfx(&mut world.sfx, kind.voice(Sfx::MookDeath));
                        commands.entity(mook.gun).try_despawn();
                        commands.entity(actor).try_despawn();
                    }
                }
            }
            TriggerActionDef::SpawnAlien { col, row, kind, .. } => {
                if let Some(sprites) = world.doodad_sprites.as_deref() {
                    let pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                    let feet = Vec2::new(pos.x, ground_top_at(&world.grid, pos));
                    let alien_kind = match kind {
                        0 => MookKind::AlienFaceHugger,
                        2 => MookKind::AlienBrute,
                        3 => MookKind::AlienMelter,
                        _ => MookKind::AlienXenomorph,
                    };
                    let alien =
                        spawn_mook_entity(&mut commands, sprites, feet, alien_kind, false, false);
                    commands.entity(alien).insert(Role((col, row)));
                }
            }
            TriggerActionDef::SpawnBossTank { col, row, .. } => {
                crate::bosses::spawn_boss_tank(
                    &mut commands,
                    world.interactive_sprites.as_deref(),
                    &world.grid,
                    col,
                    row,
                );
            }
            TriggerActionDef::Lives { count, .. } => {
                if let Some(lives) = world.lives.as_deref_mut() {
                    lives.0 = count;
                }
            }
            TriggerActionDef::Specials { count, .. } => {
                for (_, mut player, ..) in &mut player_q {
                    player.special_ammo = count.min(u8::MAX as u32) as u8;
                }
            }
            TriggerActionDef::Variable {
                manipulation,
                amount,
                name,
                ..
            } => match manipulation {
                0 => *rt.variables.entry(name).or_insert(0.0) += amount,
                1 => *rt.variables.entry(name).or_insert(0.0) -= amount,
                2 => {
                    rt.variables.insert(name, amount);
                }
                3 => rt.variable_rates.push(VariableRate { name, rate: amount }),
                4 => rt.variable_rates.push(VariableRate {
                    name,
                    rate: -amount,
                }),
                _ => {}
            },
            TriggerActionDef::TextDisplayContinuous {
                action_name,
                display_decimals,
                template,
                ..
            } => {
                rt.text_displays.push(ActiveTextDisplay {
                    action_name,
                    display_decimals,
                    template,
                });
            }
            TriggerActionDef::StopTriggerAction { action_name, .. } => {
                rt.text_displays.retain(|d| d.action_name != action_name);
            }
            TriggerActionDef::CallLaserBeam {
                col,
                row,
                col2,
                row2,
                target_heli,
                ..
            } => {
                let origin = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                let aim = Vec2::new(col2 as f32 * TILE, row2 as f32 * TILE);
                crate::laser_beam::spawn_laser_beam(&mut commands, origin, aim, target_heli, 1.0);
            }
            TriggerActionDef::CallBros { function, .. } => match function {
                BroCall::SetImmuneToOutOfBounds => {
                    for (entity, ..) in &player_q {
                        commands.entity(entity).insert(ImmuneToOutOfBounds);
                    }
                }
                BroCall::Stun => {
                    for (entity, mut player, ..) in &mut player_q {
                        player.vel.x = 0.0;
                        commands
                            .entity(entity)
                            .insert(crate::player::PlayerStun(0.33));
                    }
                }
            },
            TriggerActionDef::TeleportBros { col, row, .. } => {
                let target = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                if let Ok((_, mut player, mut tf, _)) = player_q.single_mut() {
                    tf.translation.x = target.x;
                    tf.translation.y = target.y + SPRITE_OFFSET_Y;
                    player.vel = Vec2::ZERO;
                }
                rt.walk = None;
                if let Ok(mut cam_tf) = cam_q.single_mut() {
                    cam_tf.translation.x = target.x;
                    cam_tf.translation.y = target.y;
                }
            }
            TriggerActionDef::CameraShake { amount, .. } => {
                if let Some(shake) = world.shake.as_deref_mut() {
                    shake.add(amount);
                }
            }
            TriggerActionDef::CallSandworm {
                col,
                row,
                direction,
                ..
            } => {
                rt.sandworm_calls.push(PendingSandwormCall {
                    pos: Vec2::new(col as f32 * TILE, row as f32 * TILE),
                    direction,
                });
            }
            TriggerActionDef::LevelEvent {
                action_type,
                cutscene,
                ..
            } => {
                if let Some(cues) = world.cues.as_deref_mut() {
                    cues.write(LevelCue {
                        kind: action_type,
                        arg: cutscene,
                    });
                }
                // `LevelEventActionType.SatanLaugh (30)`: `Announcer.SatanLaugh`.
                if action_type == 30 {
                    emit_sfx(&mut world.sfx, Sfx::AnnouncerSatanLaugh);
                }
                // `LevelEventActionType.LevelEndSuccess`.
                if action_type == 0
                    && let Some(end) = world.extraction.as_deref_mut()
                {
                    end.finish_in(0.0);
                }
            }
        }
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
fn format_top_text(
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
fn place_in_row(i: u32, count: u32, range: Vec2, rng: &mut u32) -> Vec2 {
    let across = if count > 1 {
        (range.x / (count - 1) as f32).trunc() * i as f32
    } else {
        range.x * next_unit(rng)
    };
    Vec2::new(across, range.y * next_unit(rng)) - range * 0.5
}

/// `SpawnMooksAction.SpawnTruck`: beyond the right edge of the picture if the
/// road goes on there, otherwise at its place if nobody sees it.
fn truck_place(grid: &TerrainGrid, camera: &Transform, at: Vec2) -> Option<Vec2> {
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

/// Half of the level part that the camera shows.
pub fn view_half(camera: &Transform) -> Vec2 {
    Vec2::new(VIEW_HALF_WIDTH, VIEW_HALF_HEIGHT) * camera.scale.truncate()
}

/// `CutsceneController.HoldPlayersStill`, the protection of the heroes, and the
/// fast-forward while a `CameraMoveAction` has the camera.
pub fn hold_players_still(
    time: Res<Time>,
    mut rt: ResMut<TriggerRuntime>,
    cutscene: Res<CutsceneState>,
    mut input: ResMut<PlayerInput>,
    cam_q: Query<&Transform, (With<ParallaxCamera>, Without<Player>)>,
    mut heroes: Query<(&Transform, &mut PlayerLife), With<Player>>,
) {
    let held = rt.cameras.iter().find(|c| c.hold);
    if rt.cameras.is_empty() || cutscene.active {
        rt.time_scale = 1.0;
        return;
    }
    let left = held.map(|c| c.left);
    let skippable = held.is_some_and(|c| c.age > 0.5);
    for (tf, mut life) in &mut heroes {
        let visible = cam_q.single().is_ok_and(|cam| {
            let away = (tf.translation - cam.translation).truncate().abs();
            away.cmple(view_half(cam) + SIGHT_MARGIN).all()
        });
        if let Some(left) = left {
            life.invuln = life.invuln.max(left + 1.0);
        } else if !visible {
            life.invuln = life.invuln.max(1.5);
        }
    }
    rt.time_scale = if skippable && input.fire_held {
        let step = (time.delta_secs() * 18.0).min(1.0);
        rt.time_scale.lerp(FAST_FORWARD, step)
    } else {
        1.0
    };
    if left.is_some() {
        *input = PlayerInput::default();
    }
}

/// `TestVanDammeAnim.RunMovingCommand`: an event leads the hero to a place.
pub fn walk_hero(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut rt: ResMut<TriggerRuntime>,
    cutscene: Res<CutsceneState>,
    mut input: ResMut<PlayerInput>,
    heroes: Query<(&Transform, &Player)>,
) {
    if cutscene.active {
        return;
    }
    let (Some(walk), Ok((tf, hero))) = (rt.walk.as_mut(), heroes.single()) else {
        return;
    };
    let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let cell = |at: f32| ((at + TILE * 0.5) / TILE).floor() as i32;
    let (col, row) = (cell(feet.x), cell(feet.y + 1.0));
    walk.left -= time.delta_secs().min(MAX_DT);
    if walk.left <= 0.0 || (col, row) == walk.cell {
        rt.walk = None;
        return;
    }
    let way = (walk.cell.0 - col).signum();
    let next = col + way;
    let gap = !grid.is_solid(next, row - 1);
    let jumps = grid.is_solid(next, row) || (gap && way != 0);
    let can_jump = hero.grounded || hero.wall_dir != 0;
    *input = PlayerInput {
        move_x: way as f32,
        jump_just_pressed: jumps && can_jump,
        jump_held: jumps || hero.vel.y > 0.0,
        ..default()
    };
}

/// `Time.timeScale`: only the level itself runs faster, not a card or a menu.
pub fn apply_time_scale(
    screen: Option<Res<GameScreen>>,
    rt: Res<TriggerRuntime>,
    mut time: ResMut<Time<Virtual>>,
) {
    let speed = if is_playing(screen) {
        rt.time_scale
    } else {
        1.0
    };
    if time.relative_speed() != speed {
        time.set_relative_speed(speed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bombardment::Bomb;
    use crate::enemies::EnemyRocket;
    use crate::level::{BiomeTheme, CameraLeg, LevelMeta, TriggerDef};
    use crate::player::follow_camera;
    use crate::vehicles::trucks::MookTruck;
    use crate::weather::{Ambience, Sky};
    use std::time::Duration;

    #[test]
    fn area_trigger_collapses_blocks_with_delay() {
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
                needs_brotality: false,
                start_enabled: true,
                actions: vec![
                    TriggerActionDef::Collapse {
                        delay: 0.0,
                        col: 22,
                        row: 18,
                    },
                    TriggerActionDef::Collapse {
                        delay: 0.2,
                        col: 19,
                        row: 18,
                    },
                ],
            }],
            ..default()
        };
        let grid = TerrainGrid::from_level(&level);
        let hp = TerrainHealth::from_grid(&grid);

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(level);
        app.insert_resource(grid);
        app.insert_resource(hp);
        app.insert_resource(TerrainDirty::default());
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
        let dirt = |app: &App| app.world().resource::<TerrainGrid>().cells[18][19];
        assert_eq!(dirt(&app), 1, "the delayed action waits");
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(dirt(&app), 0);
    }

    /// `Trigger.SingleConditionEvaluation`.
    #[test]
    fn a_trigger_sees_beyond_the_picture() {
        let fires = |corner: (i32, i32), far: (i32, i32)| {
            let mut app = trigger_app(vec![boss_camera(false)]);
            let mut level = app.world_mut().resource_mut::<LevelData>();
            let trigger = &mut level.triggers[0];
            trigger.kind = TriggerKind::OnScreen;
            (trigger.bottom_left, trigger.upper_right) = (corner, far);
            app.update();
            runtime(&app).fired[0]
        };
        // The picture: 141..595 by 329..599. The corners are those of the cells.
        let row = 29;
        assert!(fires((38, row), (50, row)), "600 < 595 + 16");
        assert!(!fires((39, row), (50, row)), "616 > 595 + 16");
        assert!(fires((0, row), (9, row)), "136 > 141 - 16");
        assert!(!fires((0, row), (8, row)), "120 < 141 - 16");
        assert!(fires((23, 39), (23, 50)), "616 < 599 + 32");
        assert!(!fires((23, 40), (23, 50)), "632 > 599 + 32");
        assert!(fires((23, 0), (23, 18)), "280 > 329 - 64");
        assert!(!fires((23, 0), (23, 17)), "264 < 329 - 64");
    }

    /// `character.collumn` and `character.row`.
    #[test]
    fn an_area_asks_for_the_cell_of_the_hero() {
        let fires = |feet: Vec2| {
            let mut app = trigger_app(vec![boss_camera(false)]);
            let mut level = app.world_mut().resource_mut::<LevelData>();
            let trigger = &mut level.triggers[0];
            trigger.kind = TriggerKind::Area;
            (trigger.bottom_left, trigger.upper_right) = ((20, 10), (21, 11));
            let at = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
            app.world_mut()
                .spawn((hero(), Transform::from_translation(at.extend(0.0))));
            app.update();
            runtime(&app).fired[0]
        };
        assert!(fires(Vec2::new(312.0, 144.0)));
        assert!(!fires(Vec2::new(311.9, 144.0)));
        assert!(fires(Vec2::new(343.9, 175.9)));
        assert!(!fires(Vec2::new(344.0, 175.9)));
        assert!(!fires(Vec2::new(320.0, 176.0)));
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
                needs_brotality: false,
                start_enabled: true,
                actions,
            }],
            ..default()
        }
    }

    const STEP: f64 = 0.025;

    /// Headless app that advances by [`STEP`] per update.
    fn trigger_app(actions: Vec<TriggerActionDef>) -> App {
        let level = level_with(actions);
        let grid = TerrainGrid::from_level(&level);
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .insert_resource(TerrainHealth::from_grid(&grid))
            .insert_resource(level)
            .insert_resource(grid)
            .init_resource::<TerrainDirty>()
            .init_resource::<TriggerRuntime>()
            .init_resource::<CutsceneQueue>()
            .init_resource::<CutsceneState>()
            .init_resource::<PlayerInput>()
            .add_systems(
                Update,
                (
                    |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(STEP)),
                    hold_players_still,
                    walk_hero,
                    update_triggers,
                    follow_camera,
                )
                    .chain(),
            );
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(368.0, 464.0, 0.0)));
        app
    }

    #[test]
    fn an_event_changes_the_weather() {
        let mut app = trigger_app(vec![
            TriggerActionDef::Weather {
                delay: 0.1,
                weather: 6,
                rain: 2,
                ambience: 0,
            },
            TriggerActionDef::Bloom {
                delay: 0.1,
                intensity: 1.5,
                threshold: 1.0,
            },
        ]);
        app.insert_resource(Weather::new(BiomeTheme::Forest, &LevelMeta::default()));
        run(&mut app, 0.05);
        assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::Day));
        run(&mut app, 0.1);
        let weather = app.world().resource::<Weather>();
        assert_eq!(weather.sky, Some(Sky::Overcast));
        assert_eq!(weather.ambience, Some(Ambience::HeavyRain));
        assert!(weather.glow.is_some());
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(f64::from(seconds) / STEP).round() as u32 {
            app.update();
        }
    }

    /// `SpawnMooksAction` at column `col` over a floor whose top is at 360.
    fn reinforcements(col: i32, truck: bool) -> App {
        let mut app = trigger_app(vec![TriggerActionDef::SpawnMooks {
            delay: 0.0,
            col,
            row: 23,
            mooks: 0,
            suicide_mooks: 1,
            parachute: false,
            x_range: 0.0,
            y_range: 0.0,
            alert: !truck,
            truck,
            undead: false,
            boomer: false,
            satan: false,
        }]);
        app.init_resource::<DoodadSprites>();
        app.world_mut().resource_mut::<TerrainGrid>().cells[22].fill(2);
        app
    }

    /// The feet of those who come from the sky, `(mooks, bombers)`.
    fn landing(mooks: u32, suicide_mooks: u32, x_range: f32, y_range: f32) -> [Vec<Vec2>; 2] {
        let mut app = trigger_app(vec![TriggerActionDef::SpawnMooks {
            delay: 0.0,
            col: 30,
            row: 44,
            mooks,
            suicide_mooks,
            parachute: true,
            x_range,
            y_range,
            alert: false,
            truck: false,
            undead: false,
            boomer: false,
            satan: false,
        }]);
        app.init_resource::<DoodadSprites>();
        app.update();
        let world = app.world_mut();
        let mut all = world.query::<(&crate::doodads::MookExtra, &Transform)>();
        [MookKind::Regular, MookKind::Suicide].map(|kind| {
            let those = all.iter(world).filter(|(ex, _)| ex.kind == kind);
            let mut feet: Vec<_> = those
                .map(|(_, tf)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
                .collect();
            feet.sort_by(|a, b| a.x.total_cmp(&b.x));
            feet
        })
    }

    /// `SpawnMooksAction.Start`.
    #[test]
    fn reinforcements_land_side_by_side() {
        // `Map.GetBlocksX(30)` and `GetBlocksY(44)`.
        let corner = Vec2::new(472.0, 696.0);
        let [mooks, bombers] = landing(4, 2, 80.0, 0.0);
        // `80 / 3` is 26 there.
        let across = |shifts: &[f32]| -> Vec<Vec2> {
            let place = |&x: &f32| corner + Vec2::new(x, 0.0);
            shifts.iter().map(place).collect()
        };
        assert_eq!(mooks, across(&[-40.0, -14.0, 12.0, 38.0]));
        assert_eq!(bombers, across(&[-40.0, 40.0]));

        // The heights and the place of a single one are random.
        let [mooks, bombers] = landing(3, 1, 48.0, 32.0);
        assert!(mooks.iter().all(|at| (at.y - corner.y).abs() <= 16.0));
        assert!(mooks.iter().any(|at| at.y != mooks[0].y));
        assert_eq!(bombers.len(), 1);
        assert!((bombers[0].x - corner.x).abs() <= 24.0);
    }

    /// `Trigger.PassesBrotalityCheck`.
    #[test]
    fn reinforcements_come_only_to_a_brutal_hero() {
        let mooks = |suicide_mooks, parachute, alert, truck| TriggerActionDef::SpawnMooks {
            delay: 0.0,
            col: 30,
            row: 34,
            mooks: 1,
            suicide_mooks,
            parachute,
            x_range: 0.0,
            y_range: 0.0,
            alert,
            truck,
            undead: false,
            boomer: false,
            satan: false,
        };
        let levels = [
            (mooks(0, false, false, false), 1),
            (mooks(2, true, true, false), 1),
            (mooks(2, false, false, false), 2),
            (mooks(0, false, true, false), 2),
            (mooks(0, true, false, true), 2),
            (boss_camera(false), 0),
        ];
        for (action, level) in levels {
            assert_eq!(needed_brotality(&action), level, "{action:?}");
        }

        // Too early is too late: the second chance never comes.
        let mut app = trigger_app(vec![mooks(0, true, false, false), boss_camera(false)]);
        app.init_resource::<DoodadSprites>()
            .init_resource::<Brotality>();
        app.world_mut().resource_mut::<LevelData>().triggers[0].needs_brotality = true;
        run(&mut app, 0.1);
        assert_eq!(runtime(&app).cameras.len(), 1, "the other actions run");
        app.world_mut().resource_mut::<Brotality>().gain(13.0, 1.0);
        run(&mut app, 0.1);
        let count = |app: &mut App| {
            let world = app.world_mut();
            world.query::<&crate::doodads::Mook>().iter(world).count()
        };
        assert_eq!(count(&mut app), 0);
        app.world_mut().resource_mut::<TriggerRuntime>().fired[0] = false;
        run(&mut app, 0.1);
        assert_eq!(count(&mut app), 1);
    }

    #[test]
    fn the_first_levels_have_their_events() {
        let level = |id: &str| {
            let path = crate::assets::local_assets_dir().join(format!("levels/{id}.full"));
            crate::level::parse_level(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let reinforced = ["level1", "level2b", "level2", "level3b"].map(|id| {
            let triggers = level(id).triggers;
            triggers.iter().filter(|t| t.needs_brotality).count()
        });
        assert_eq!(reinforced, [0, 2, 3, 7]);
    }

    /// `BombardmentRepeat`: again after 3 to 4.5 s, up to 5 blocks aside.
    #[test]
    fn shells_fall_again_and_again_while_the_place_is_seen() {
        let shells = |repeat, col, seconds: f32| {
            let mut app = trigger_app(vec![TriggerActionDef::Bombardment {
                delay: 0.0,
                col,
                row: 29,
                repeat,
                bomb: Bomb::Shell,
            }]);
            run(&mut app, seconds);
            let world = app.world_mut();
            let mut shells = world.query_filtered::<&Transform, With<EnemyRocket>>();
            let places = shells.iter(world).map(|tf| tf.translation.x - 300.0);
            places.collect::<Vec<_>>()
        };
        // Nothing moves them in this test.
        let there = corner((23, 29)).x;
        assert_eq!(shells(false, 23, 30.0), [there]);
        assert_eq!(shells(true, 23, 2.9), [there]);
        assert_eq!(shells(true, 23, 3.2).len(), 2);
        let all = shells(true, 23, 60.0);
        assert!((13..=20).contains(&all.len()), "{}", all.len());
        let asides: Vec<_> = all.iter().map(|x| (x - there) / TILE).collect();
        assert!(
            asides
                .iter()
                .all(|a| (-5.0..=5.0).contains(a) && a.fract() == 0.0)
        );
        assert!(asides.iter().any(|a| a.abs() > 2.0));

        // The picture ends at 595, and the camera never goes there.
        assert_eq!(shells(true, 38, 30.0).len(), shells(true, 23, 30.0).len());
        assert_eq!(shells(true, 40, 30.0).len(), 1);
    }

    /// `Mook.Start`.
    #[test]
    fn paratroopers_come_from_above_the_picture() {
        let feet = |row, col, parachute| {
            let mut app = trigger_app(vec![TriggerActionDef::SpawnMooks {
                delay: 0.0,
                col,
                row,
                mooks: 1,
                suicide_mooks: 0,
                parachute,
                x_range: 0.0,
                y_range: 0.0,
                alert: false,
                truck: false,
                undead: false,
                boomer: false,
                satan: false,
            }]);
            app.init_resource::<DoodadSprites>();
            run(&mut app, 0.1);
            let world = app.world_mut();
            let mut mooks = world.query_filtered::<&Transform, With<crate::doodads::Mook>>();
            mooks.single(world).unwrap().translation.y - SPRITE_OFFSET_Y
        };
        let top = 464.0 + VIEW_HALF_HEIGHT;
        assert_eq!(feet(30, 23, true), top + 4.0);
        assert_eq!(feet(65, 23, true), 1032.0);
        assert_eq!(feet(30, 23, false), 472.0);
        assert_eq!(feet(30, 45, true), 472.0, "nobody sees him there");
    }

    fn trucks(app: &mut App) -> Vec<Vec2> {
        let world = app.world_mut();
        let mut trucks = world.query_filtered::<&Transform, With<MookTruck>>();
        trucks.iter(world).map(MookTruck::feet).collect()
    }

    /// `SpawnMooksAction.SpawnTruck`.
    #[test]
    fn a_truck_of_reinforcements_comes_from_beyond_the_picture() {
        let edge = 368.0 + VIEW_HALF_WIDTH;
        let mut app = reinforcements(30, true);
        run(&mut app, 0.1);
        assert_eq!(trucks(&mut app), [Vec2::new(edge + 24.0, 360.0)]);
        let world = app.world_mut();
        let mooks = world.query::<&crate::doodads::Mook>().iter(world).count();
        assert_eq!(mooks, 0, "nobody comes on foot");

        // A place beyond the picture is as good.
        let mut app = reinforcements(45, true);
        run(&mut app, 0.1);
        assert_eq!(trucks(&mut app), [Vec2::new(712.0, 360.0)]);

        // The road is lower at the edge.
        let mut app = reinforcements(30, true);
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[22][37..42].fill(0);
        grid.cells[20].fill(2);
        run(&mut app, 0.1);
        assert_eq!(trucks(&mut app), []);
    }

    #[test]
    fn an_event_alerts_its_bombers() {
        let mut app = reinforcements(30, false);
        run(&mut app, 0.1);
        let world = app.world_mut();
        let mut bombers = world.query::<&crate::doodads::MookExtra>();
        assert!(bombers.single(world).unwrap().mind.is_busy());
        assert_eq!(trucks(&mut app), []);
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
                needs_brotality: false,
                start_enabled: true,
                actions: vec![boss_camera(false)],
            });
        run(&mut app, 1.5);
        assert!(runtime(&app).cameras.is_empty());
    }

    /// Moves without bars to (column 63, row 29), out of the first view.
    fn camera(delay: f32, legs: &[(f32, f32)]) -> TriggerActionDef {
        let leg = |&(seconds, zoom)| CameraLeg {
            col: 63,
            row: 29,
            seconds,
            zoom,
        };
        TriggerActionDef::CameraMove {
            delay,
            hold: false,
            letterbox: None,
            lock_zoom: false,
            lock_x: false,
            lock_y: false,
            legs: legs.iter().map(leg).collect(),
        }
    }

    /// The way of the `level_hell_portal` camera, shortened.
    fn boss_camera(held: bool) -> TriggerActionDef {
        let mut action = camera(0.0, &[(1.0, 1.0), (2.0, 1.0), (0.5, 1.0)]);
        if let TriggerActionDef::CameraMove {
            hold,
            letterbox,
            legs,
            ..
        } = &mut action
        {
            *hold = held;
            *letterbox = Some(1.0);
            legs[2].row = 39;
        }
        action
    }

    fn runtime(app: &App) -> &TriggerRuntime {
        app.world().resource::<TriggerRuntime>()
    }

    #[test]
    fn camera_move_runs_through_all_legs_at_constant_speed() {
        let mut app = trigger_app(vec![boss_camera(true)]);
        let target = |app: &App| runtime(app).camera_target();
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
        let bars = |app: &App| runtime(app).letterbox.amount();
        run(&mut app, 0.55);
        assert!((bars(&app) - 0.5).abs() < 0.06, "{}", bars(&app));
        assert!(runtime(&app).hud_hidden);
        run(&mut app, 2.0);
        assert_eq!(bars(&app), 1.0);
        run(&mut app, 1.2);
        assert!(!runtime(&app).hud_hidden);
        assert!(bars(&app) > 0.5);
        run(&mut app, 1.3);
        assert_eq!(bars(&app), 0.0);
    }

    #[test]
    fn bars_stay_when_the_next_move_follows_at_once() {
        // `level_skyfortress`: the second move starts in the last frame of the first.
        let mut moves = [camera(0.0, &[(1.0, 1.0)]), camera(1.0, &[(1.0, 1.0)])];
        for action in &mut moves {
            if let TriggerActionDef::CameraMove { letterbox, .. } = action {
                *letterbox = Some(0.6);
            }
        }
        let mut app = trigger_app(moves.to_vec());
        run(&mut app, 1.5);
        assert!((runtime(&app).letterbox.amount() - 0.6).abs() < 0.001);
        assert!(runtime(&app).hud_hidden);
        run(&mut app, 2.0);
        assert_eq!(runtime(&app).letterbox.amount(), 0.0);
        assert!(!runtime(&app).hud_hidden);
    }

    #[test]
    fn view_zooms_with_the_legs_and_returns_in_a_second() {
        let mut app = trigger_app(vec![camera(0.0, &[(1.0, 0.5), (1.0, 0.5), (1.0, 0.8)])]);
        let view = |app: &App| runtime(app).view.size;
        run(&mut app, 0.5);
        assert!((view(&app) - 0.75).abs() < 0.02, "{}", view(&app));
        run(&mut app, 1.0);
        assert_eq!(view(&app), 0.5);
        run(&mut app, 1.0);
        assert!((view(&app) - 0.65).abs() < 0.02, "{}", view(&app));
        run(&mut app, 1.0);
        assert!((view(&app) - 0.9).abs() < 0.02, "{}", view(&app));
        run(&mut app, 0.6);
        assert_eq!(view(&app), 1.0);
    }

    #[test]
    fn zoom_holds_through_consecutive_moves() {
        // `level_kopterboss`.
        let mut app = trigger_app(vec![
            camera(0.0, &[(1.0, 0.7)]),
            camera(1.0, &[(1.0, 0.7)]),
            camera(2.0, &[(1.0, 0.7)]),
        ]);
        run(&mut app, 1.0);
        for _ in 0..70 {
            app.update();
            let size = runtime(&app).view.size;
            assert!((size - 0.7).abs() < 0.001, "{size}");
        }
        run(&mut app, 1.5);
        assert_eq!(runtime(&app).view.size, 1.0);
    }

    #[test]
    fn older_of_two_moves_keeps_the_camera() {
        // `level_beefysatan`: the second move takes over when the first one ends.
        let mut app = trigger_app(vec![
            camera(2.0, &[(2.0, 1.3)]),
            camera(0.0, &[(1.0, 0.5), (2.0, 0.5)]),
        ]);
        run(&mut app, 2.8);
        assert_eq!(runtime(&app).view.size, 0.5);
        run(&mut app, 1.1);
        let size = runtime(&app).view.size;
        assert!(size > 1.0 && size < 1.3, "{size}");
    }

    #[test]
    fn locked_zoom_stays_until_a_zoom_event() {
        let mut lock = camera(0.0, &[(0.5, 1.3)]);
        if let TriggerActionDef::CameraMove { lock_zoom, .. } = &mut lock {
            *lock_zoom = true;
        }
        let mut app = trigger_app(vec![
            lock,
            TriggerActionDef::CameraZoom {
                delay: 3.0,
                zoom: 2.0,
                seconds: 1.0,
            },
        ]);
        run(&mut app, 2.9);
        assert_eq!(runtime(&app).view.size, 1.3);
        run(&mut app, 0.6);
        let size = runtime(&app).view.size;
        assert!((size - 1.65).abs() < 0.05, "{size}");
        run(&mut app, 0.6);
        assert_eq!(runtime(&app).view.size, 2.0);
    }

    /// Where the camera looks.
    fn picture(app: &mut App) -> Vec2 {
        let world = app.world_mut();
        let mut cameras = world.query_filtered::<&Transform, With<ParallaxCamera>>();
        cameras.single(world).unwrap().translation.truncate()
    }

    /// `level_beefysatan`: the arena keeps its middle in the picture.
    #[test]
    fn a_camera_locked_in_x_follows_the_hero_only_up_and_down() {
        let mut lock = camera(0.0, &[(0.5, 1.0)]);
        if let TriggerActionDef::CameraMove { lock_x, .. } = &mut lock {
            *lock_x = true;
        }
        let mut app = trigger_app(vec![lock]);
        let at = Transform::from_xyz(700.0, 600.0 + SPRITE_OFFSET_Y, 0.0);
        app.world_mut().spawn((hero(), at));
        run(&mut app, 3.0);
        let at = picture(&mut app);
        assert!(at.distance(Vec2::new(1008.0, 600.0)) < 1.0, "{at}");
        // The next move without the lock gives him the camera back.
        let mut rt = app.world_mut().resource_mut::<TriggerRuntime>();
        rt.view
            .release(Vec2::new(1008.0, 600.0), 1.0, false, false, false);
        run(&mut app, 2.0);
        let at = picture(&mut app);
        assert!((at.x - 700.0).abs() < 1.0, "{at}");
    }

    /// `SatanMiniboss.ForceCameraToFollow` and `SortOfFollow.ReturnToNormal`.
    #[test]
    fn a_boss_draws_the_camera_slowly_and_gives_it_back() {
        let mut app = trigger_app(vec![]);
        let at = Transform::from_xyz(368.0, 464.0 + SPRITE_OFFSET_Y, 0.0);
        app.world_mut().spawn((hero(), at));
        run(&mut app, 0.5);
        let boss = Vec2::new(1008.0, 464.0);
        for _ in 0..80 {
            app.world_mut().resource_mut::<TriggerRuntime>().boss_view = Some(boss);
            app.update();
        }
        // A half of the way each 2 * ln 2 seconds.
        let seen = picture(&mut app);
        assert!((seen.x - 772.0).abs() < 8.0, "{seen}");
        let mut rt = app.world_mut().resource_mut::<TriggerRuntime>();
        rt.release_boss_view(seen);
        assert_eq!(rt.view.lock_x, None);
        app.update();
        let back = picture(&mut app);
        assert!(back.x < seen.x && back.x > seen.x - 40.0, "{back}");
        run(&mut app, 1.1);
        let at = picture(&mut app);
        assert!((at.x - 368.0).abs() < 4.0, "{at}");
    }

    /// `TestVanDammeAnim.RunMovingCommand`.
    #[test]
    fn an_event_leads_the_hero() {
        let walk = |seconds| TriggerActionDef::Walk {
            delay: 0.0,
            col: 30,
            row: 23,
            seconds,
        };
        let start = |action: TriggerActionDef| {
            let mut app = trigger_app(vec![action]);
            let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
            grid.cells[22].fill(2);
            let at = Transform::from_xyz(320.0, 360.0 + SPRITE_OFFSET_Y, 0.0);
            let hero = app.world_mut().spawn((hero(), at)).id();
            app.update();
            app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
            app.update();
            (app, hero)
        };
        let input = |app: &App| *app.world().resource::<PlayerInput>();
        let (mut app, hero) = start(walk(3.0));
        let right = PlayerInput {
            move_x: 1.0,
            ..default()
        };
        assert_eq!(input(&app), right, "nothing else counts");

        // A block in his way.
        app.world_mut().resource_mut::<TerrainGrid>().cells[23][21] = 2;
        app.update();
        let seen = input(&app);
        assert!(seen.jump_just_pressed && seen.jump_held && seen.move_x == 1.0);

        // A gap in his way.
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[23][21] = 0;
        grid.cells[22][21] = 0;
        app.update();
        assert!(input(&app).jump_held);

        // There: he is his own master.
        let mut at = app.world_mut().get_mut::<Transform>(hero).unwrap();
        at.translation.x = 480.0;
        app.update();
        app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
        app.update();
        assert!(input(&app).fire_held);

        // Or he has not come there in time.
        let (mut app, _) = start(walk(0.5));
        run(&mut app, 0.6);
        app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
        app.update();
        assert!(input(&app).fire_held);
    }

    #[test]
    fn events_for_the_boss_and_the_lives() {
        let event = |action_type, cutscene| TriggerActionDef::LevelEvent {
            delay: 0.0,
            action_type,
            cutscene,
        };
        let lives = TriggerActionDef::Lives {
            delay: 0.0,
            count: 1,
        };
        let mut app = trigger_app(vec![event(23, 2000), event(2, 105), lives]);
        app.init_resource::<Messages<LevelCue>>();
        app.insert_resource(PlayerLives(4));
        run(&mut app, 0.1);
        let mut cues = app.world_mut().resource_mut::<Messages<LevelCue>>();
        let cue = LevelCue {
            kind: 23,
            arg: 2000,
        };
        assert_eq!(
            cues.drain().collect::<Vec<_>>(),
            [cue],
            "the card is not for the boss"
        );
        // `HeroController.SetLives`.
        assert_eq!(app.world().resource::<PlayerLives>().0, 1);
    }

    /// `TriggerManager.alreadyTriggeredTriggerOnceTriggers`.
    #[test]
    fn a_boss_is_introduced_once_a_level() {
        let trigger = |only_once| TriggerDef {
            kind: TriggerKind::Area,
            bottom_left: (0, 0),
            upper_right: (0, 0),
            only_once,
            needs_brotality: false,
            start_enabled: true,
            actions: vec![],
        };
        let triggers = [trigger(true), trigger(true), trigger(false)];
        let mut rt = TriggerRuntime {
            fired: vec![true, false, true],
            ..default()
        };
        rt.reset(&triggers, true);
        assert_eq!(rt.fired, [true, false, false], "the hero tries again");
        rt.reset(&triggers, false);
        assert_eq!(rt.fired, [false; 3], "a new game");
    }

    #[test]
    fn camera_shows_the_zoomed_view_and_glides_back() {
        let mut app = trigger_app(vec![camera(0.0, &[(1.0, 2.0)])]);
        // Level of 1600 x 960, hero near its lower left corner.
        let at = Transform::from_xyz(368.0, 300.0 + SPRITE_OFFSET_Y, 0.0);
        app.world_mut().spawn((hero(), at));
        let camera = |app: &mut App| {
            *app.world_mut()
                .query_filtered::<&Transform, With<ParallaxCamera>>()
                .single(app.world())
                .unwrap()
        };
        run(&mut app, 0.95);
        let tf = camera(&mut app);
        assert!((tf.scale - Vec3::new(1.95, 1.95, 1.0)).length() < 0.03);
        // The way ends at x 1008 and the view reaches 443 units to each side.
        assert!((tf.translation.x - 976.0).abs() < 20.0, "{tf:?}");
        run(&mut app, 0.55);
        let tf = camera(&mut app);
        assert!((tf.translation.x - 688.0).abs() < 30.0, "{tf:?}");
        assert!((tf.scale.x - 1.5).abs() < 0.06, "{tf:?}");
        run(&mut app, 0.7);
        let tf = camera(&mut app);
        assert!((tf.translation.x - 368.0).abs() < 1.0, "{tf:?}");
        assert_eq!(tf.scale, Vec3::ONE);
    }

    #[test]
    fn wide_view_sees_triggers_farther_away() {
        let mut app = trigger_app(vec![]);
        // 300 units to the right of the camera.
        let mut level = app.world_mut().resource_mut::<LevelData>();
        level.triggers[0].kind = TriggerKind::OnScreen;
        level.triggers[0].bottom_left = (42, 29);
        level.triggers[0].upper_right = (43, 30);
        run(&mut app, 0.1);
        assert!(!runtime(&app).fired[0]);
        let mut cameras = app
            .world_mut()
            .query_filtered::<&mut Transform, With<ParallaxCamera>>();
        cameras.single_mut(app.world_mut()).unwrap().scale = Vec3::new(1.5, 1.5, 1.0);
        run(&mut app, 0.1);
        assert!(runtime(&app).fired[0]);
    }

    #[test]
    fn fire_button_speeds_up_a_held_camera_move() {
        let mut app = trigger_app(vec![boss_camera(true)]);
        let hold_fire = |app: &mut App, seconds: f32| {
            for _ in 0..(f64::from(seconds) / STEP).round() as u32 {
                app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
                app.update();
            }
            runtime(app).time_scale
        };
        assert_eq!(
            hold_fire(&mut app, 0.4),
            1.0,
            "not in the first half second"
        );
        let speed = hold_fire(&mut app, 0.5);
        assert!(speed > 2.5 && speed <= 3.0, "{speed}");
        app.update();
        assert_eq!(runtime(&app).time_scale, 1.0, "released");
        hold_fire(&mut app, 0.3);
        app.world_mut().resource_mut::<CutsceneState>().active = true;
        assert_eq!(
            hold_fire(&mut app, 0.1),
            1.0,
            "a card plays at its own speed"
        );
        app.world_mut().resource_mut::<CutsceneState>().active = false;
        assert_eq!(hold_fire(&mut app, 4.0), 1.0, "over");
    }

    #[test]
    fn fire_button_does_not_speed_up_a_free_hero() {
        let mut app = trigger_app(vec![boss_camera(false)]);
        for _ in 0..40 {
            app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
            app.update();
        }
        assert_eq!(runtime(&app).time_scale, 1.0);
    }

    /// `TriggerFactory.CreateTrigger` + `Trigger.SingleConditionEvaluation(CheckTerrain)`:
    /// `is_terrain_empty = true` fires once an initially solid cell becomes empty;
    /// `is_terrain_empty = false` fires once an initially empty cell becomes solid.
    #[test]
    fn check_terrain_trigger_detects_solid_state_flip() {
        let mut app = trigger_app(vec![TriggerActionDef::Collapse {
            delay: 0.0,
            col: 5,
            row: 2,
        }]);
        {
            let mut level = app.world_mut().resource_mut::<LevelData>();
            level.triggers[0].kind = TriggerKind::CheckTerrain {
                is_terrain_empty: true,
            };
            level.triggers[0].bottom_left = (4, 2);
            level.triggers[0].upper_right = (4, 2);
            level.triggers.push(TriggerDef {
                kind: TriggerKind::CheckTerrain {
                    is_terrain_empty: false,
                },
                bottom_left: (6, 4),
                upper_right: (6, 4),
                only_once: false,
                needs_brotality: false,
                start_enabled: true,
                actions: vec![],
            });
        }
        // Make (4, 2) and (5, 2) solid, (6, 4) empty.
        {
            let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
            grid.cells[2][4] = 3;
            grid.cells[2][5] = 1;
            grid.cells[4][6] = 0;
        }
        run(&mut app, 0.05);
        assert!(
            !runtime(&app).fired[0],
            "CheckTerrain(empty) must not fire while (4, 2) is still solid"
        );
        assert!(
            !runtime(&app).fired[1],
            "CheckTerrain(solid) must not fire while (6, 4) is still empty"
        );

        // Destroy (4, 2) -> trigger 0 fires and collapses (5, 2).
        app.world_mut().resource_mut::<TerrainGrid>().cells[2][4] = 0;
        run(&mut app, 0.05);
        assert!(
            runtime(&app).fired[0],
            "CheckTerrain(empty) must fire when initially solid (4, 2) becomes empty"
        );
        assert!(
            !app.world().resource::<TerrainGrid>().is_solid(5, 2),
            "Collapse action from CheckTerrain must destroy (5, 2)"
        );
        assert!(!runtime(&app).fired[1]);

        // Fill (6, 4) -> trigger 1 fires.
        app.world_mut().resource_mut::<TerrainGrid>().cells[4][6] = 1;
        run(&mut app, 0.05);
        assert!(
            runtime(&app).fired[1],
            "CheckTerrain(solid) must fire when initially empty (6, 4) becomes solid"
        );
    }
}
