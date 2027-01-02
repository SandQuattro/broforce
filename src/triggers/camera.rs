use std::collections::VecDeque;

use bevy::prelude::*;

use super::{FAST_FORWARD, MAX_DT, SIGHT_MARGIN, TriggerRuntime, VIEW_HALF_HEIGHT};
use crate::coop::{InputsMut, PlayerSlot, slot_of};
use crate::cutscene::CutsceneState;
use crate::input::PlayerInput;
use crate::menu::{GameScreen, is_playing};
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::player::{Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;

#[derive(Debug, Clone, Copy)]
pub(super) struct Leg {
    pub(super) to: Vec2,
    pub(super) seconds: f32,
    pub(super) zoom: f32,
}

/// `CameraMoveAction`: the camera runs through its targets at constant speeds.
#[derive(Debug, Clone)]
pub struct ScriptedCamera {
    pub(super) from: Vec2,
    pub(super) from_zoom: f32,
    /// Targets still to reach.
    pub(super) legs: VecDeque<Leg>,
    /// Seconds left of the current leg.
    pub(super) left: f32,
    /// Seconds since the start.
    pub(super) age: f32,
    pub(super) hold: bool,
    pub(super) lock_zoom: bool,
    pub(super) lock_x: bool,
    pub(super) lock_y: bool,
    /// A move with further targets always ends at the normal zoom.
    pub(super) several: bool,
}

impl ScriptedCamera {
    /// Target and zoom of the current moment.
    pub(super) fn aim(&self) -> (Vec2, f32) {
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
pub(super) struct SnapBack {
    /// `None` if only the zoom changes.
    pub(super) from: Option<Vec2>,
    pub(super) size: f32,
    pub(super) left: f32,
    pub(super) seconds: f32,
}

impl SnapBack {
    pub(super) fn progress(&self) -> f32 {
        1.0 - self.left / self.seconds
    }
}

/// The zoom of `SortOfFollow`.
#[derive(Debug, Clone)]
pub struct CameraView {
    /// Shown part of the level, 1 = 454 units, smaller = closer.
    pub size: f32,
    /// `zoomLevel`: the size the view is heading for.
    pub(super) goal: f32,
    /// `zoomLevelLocked`: a boss fight keeps its size.
    pub(super) locked: bool,
    /// `lockedCameraX`: the middle of the picture while the hero has the camera.
    pub lock_x: Option<f32>,
    /// `lockedCameraY`: locked vertical camera center.
    pub lock_y: Option<f32>,
    pub(super) snap_back: Option<SnapBack>,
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
    pub(super) fn set_goal(&mut self, zoom: f32) {
        if !self.locked {
            self.goal = zoom;
        }
    }

    /// The end of a scripted move at `from`.
    pub(super) fn release(
        &mut self,
        from: Vec2,
        zoom: f32,
        lock: bool,
        lock_x: bool,
        lock_y: bool,
    ) {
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

    pub(super) fn glide_from(&mut self, from: Vec2) {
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
    pub(super) from: f32,
    pub(super) to: f32,
    pub(super) elapsed: f32,
    pub(super) seconds: f32,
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

    pub(super) fn move_to(&mut self, amount: f32, seconds: f32) {
        *self = Self {
            from: self.amount(),
            to: amount,
            elapsed: 0.0,
            seconds,
        };
    }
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
    mut inputs: InputsMut,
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
    rt.time_scale = if skippable && inputs.all().any(|input| input.fire_held) {
        let step = (time.delta_secs() * 18.0).min(1.0);
        rt.time_scale.lerp(FAST_FORWARD, step)
    } else {
        1.0
    };
    if left.is_some() {
        inputs.set_all(PlayerInput::default());
    }
}

/// `CharacterAction` and `TestVanDammeAnim.RunMovingCommand`: an event leads the heroes
/// to a place.
pub fn walk_hero(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut rt: ResMut<TriggerRuntime>,
    cutscene: Res<CutsceneState>,
    mut inputs: InputsMut,
    heroes: Query<(Option<&PlayerSlot>, &Transform, &Player)>,
) {
    if cutscene.active {
        return;
    }
    let Some(walk) = rt.walk.as_mut().filter(|_| !heroes.is_empty()) else {
        return;
    };
    walk.left -= time.delta_secs().min(MAX_DT);
    let mut is_over = true;
    for (slot, tf, hero) in &heroes {
        let slot = slot_of(slot);
        let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let cell = |at: f32| ((at + TILE * 0.5) / TILE).floor() as i32;
        let (col, row) = (cell(feet.x), cell(feet.y + 1.0));
        let arrived = &mut walk.arrived[slot.index()];
        *arrived |= walk.left <= 0.0 || (col, row) == walk.cell;
        if *arrived {
            continue;
        }
        is_over = false;
        let way = (walk.cell.0 - col).signum();
        let next = col + way;
        let gap = !grid.is_solid(next, row - 1);
        let jumps = grid.is_solid(next, row) || (gap && way != 0);
        let can_jump = hero.grounded || hero.wall_dir != 0;
        if let Some(input) = inputs.of(slot) {
            *input = PlayerInput {
                move_x: way as f32,
                jump_just_pressed: jumps && can_jump,
                jump_held: jumps || hero.vel.y > 0.0,
                ..default()
            };
        }
    }
    if is_over {
        rt.walk = None;
    }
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
