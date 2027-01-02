use std::collections::{HashMap, HashSet};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::camera::{CameraView, LetterBox, ScriptedCamera};
use crate::alarms::AlarmTower;
use crate::ambush::Ambush;
use crate::assets::L1TerrainSprites;
use crate::audio::Sfx;
use crate::bombardment::Bombardment;
use crate::bone_worm::BoneWorm;
use crate::bosses::{
    AlienGiantBossSandworm, AlienGiantSandWorm, BroodWorm, Elevator, GiantElevator,
    WallOfGunsTurret,
};
use crate::brotality::Brotality;
use crate::coop::MAX_LOCAL_PLAYERS;
use crate::cutscene::CutsceneQueue;
use crate::doodads::{DoodadSprites, Mook, MookExtra, PureEvil, SatanAi};
use crate::extraction::ExtractionState;
use crate::level::{TriggerActionDef, TriggerDef};
use crate::parallax::ParallaxCamera;
use crate::pathing::Cell;
use crate::player::{EnemyExplosion, Explosion, Player, PlayerLives};
use crate::scenes::Role;
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::vfx::VfxEvent;
use crate::villagers::Villager;
use crate::weather::Weather;

/// argument.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct LevelCue {
    pub kind: i32,
    pub arg: i32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Walk {
    pub(super) cell: (i32, i32),
    pub(super) left: f32,
    /// Who has come to the place.
    pub(super) arrived: [bool; MAX_LOCAL_PLAYERS],
}

#[derive(Debug, Clone)]
pub(super) struct PendingTriggerAction {
    pub(super) timer: f32,
    pub(super) action: TriggerActionDef,
}

/// Active continuous `VariableAction` (`IncrementOverTime` / `DecrementOverTime`).
#[derive(Debug, Clone)]
pub(super) struct VariableRate {
    pub(super) name: String,
    pub(super) rate: f32,
}

/// Active `LevelEventActionType.TextDisplayContinuous` action.
#[derive(Debug, Clone)]
pub(super) struct ActiveTextDisplay {
    pub(super) action_name: String,
    pub(super) display_decimals: bool,
    pub(super) template: String,
}

/// Active `SandwormCallAction`: waits until `pos` is visible (`-80, +48` buffer)
/// and an `AlienGiantSandWorm` is available to reposition and restart.
#[derive(Debug, Clone, Copy)]
pub(super) struct PendingSandwormCall {
    pub(super) pos: Vec2,
    pub(super) direction: i32,
}

/// `TimeController.StopTime`: smooth slowdown and recovery of `time_scale`.
#[derive(Debug, Clone, Copy)]
pub(super) struct TimeSlowState {
    pub(super) left: f32,
    pub(super) elapsed: f32,
    pub(super) target: f32,
    pub(super) scaling_down: bool,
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
    pub(super) terrain_snapshots: Vec<Option<Vec<bool>>>,
    /// Tracks which cells of each `TriggerKind::Entity` have been observed
    /// alive in the world so despawned units trigger `entity == null`.
    pub(super) entity_seen: Vec<Vec<bool>>,
    /// Alive enemy entities (`Mook` and `MookTank`) seen last frame for `TriggerKind::EnemyDeath`.
    pub(super) tracked_enemies: HashSet<Entity>,
    /// Per-trigger `Trigger.enemyDeathCount` for `TriggerKind::EnemyDeath`.
    pub(super) enemy_death_counts: Vec<i32>,
    pub(super) pending: Vec<PendingTriggerAction>,
    pub elapsed: f32,
    /// Running moves; the oldest one has the camera.
    pub(super) cameras: Vec<ScriptedCamera>,
    pub view: CameraView,
    pub letterbox: LetterBox,
    /// A camera move with black bars hides the HUD until it is over.
    pub hud_hidden: bool,
    /// Speed of the game, above 1 while the player skips through a camera move.
    pub time_scale: f32,
    /// `TimeController.StopTime` active slowdown state.
    pub(super) time_slow: Option<TimeSlowState>,
    /// A boss that draws the camera to itself.
    pub boss_view: Option<Vec2>,
    pub(super) walk: Option<Walk>,
    pub(super) bombardments: Vec<Bombardment>,
    pub(super) ambushes: Vec<Ambush>,
    pub(super) sandworm_calls: Vec<PendingSandwormCall>,
    /// `TriggerManager.triggerVariables`.
    pub(super) variables: HashMap<String, f32>,
    pub(super) variable_rates: Vec<VariableRate>,
    pub(super) text_displays: Vec<ActiveTextDisplay>,
    /// `TopTextDisplay`: current top-center HUD text and `vanishDelay` (0.25 s).
    pub top_text: Option<String>,
    pub(super) top_text_vanish: f32,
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
    pub(super) fn advance_time_slow(&mut self, unscaled_dt: f32) {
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

    pub(super) fn advance_cameras(&mut self, dt: f32) {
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
    pub(super) roles: Query<'w, 's, (Entity, &'static Role)>,
    pub(super) elevators: Query<'w, 's, &'static mut Elevator>,
    pub(super) giant_elevators: Query<'w, 's, &'static mut GiantElevator>,
    pub(super) mooks: Query<'w, 's, QuietVictim, NotHeroOrCam>,
    pub(super) villagers: Query<'w, 's, QuietVillager, NotHeroOrCam>,
    pub(super) evils: Query<'w, 's, TaggedEvil, NotHeroOrCam>,
    pub(super) worms: Query<'w, 's, &'static mut BoneWorm>,
    pub(super) brood_worms: Query<'w, 's, &'static mut BroodWorm>,
    pub(super) alarms: Query<'w, 's, &'static mut AlarmTower>,
    pub(super) giant_worms: Query<'w, 's, &'static mut AlienGiantSandWorm>,
    pub(super) boss_worms: Query<'w, 's, &'static AlienGiantBossSandworm>,
    pub(super) walls_of_guns: Query<'w, 's, &'static mut WallOfGunsTurret>,
    pub(super) rolling_boulders: Query<'w, 's, &'static mut crate::rolling_boulder::RollingBoulder>,
}

impl Cast<'_, '_> {
    pub(super) fn find(&self, cell: Cell) -> Option<Entity> {
        let mut roles = self.roles.iter();
        roles.find_map(|(entity, role)| (role.0 == cell).then_some(entity))
    }
}

/// `Trigger.PassesBrotalityCheck`: the level of the meter without which the action
/// is dropped for good.
pub(super) fn needed_brotality(action: &TriggerActionDef) -> usize {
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
