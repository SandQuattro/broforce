//! `GiantElevator`: diagonal cave/alien lift (`GiantElevator.cs`).
//! Casts a 45° down-right ray from `(X, Y - 11)` up to `3500` px:
//! - When solid ground lies along the shaft, stops at `floorY + 40` (`floorY = hit.y + 16`).
//! - When no solid ground is hit (`floorY = -128 < 0`), finishes the level after `0.75 s`.

use bevy::prelude::*;

use super::InteractiveSprites;
use crate::alarms::touch_switch;
use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::coop::InputsMut;
use crate::cutscene::CutsceneState;
use crate::decor::layer;
use crate::doodads::HeroPlace;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::parallax::TILE;
use crate::player::TimeSlow;
use crate::scenes::Role;
use crate::terrain::{OneWayPlatform, TerrainGrid};
use crate::vehicles::{Engine, Roofs};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};
use crate::villagers::{Bubble, GUN, Z_BUBBLE, spawn_bubble};

/// Down to the right.
const SPEED: Vec2 = Vec2::new(33.0, -33.0);
/// `victoryDelay`.
const END_DELAY: f32 = 0.75;
/// `Elevator.elevatorBottom` and `GiantElevator.CheckPosition` defaults.
const BOTTOM: f32 = -11.0;
const MAX_RAY: f32 = 3500.0;
const DEFAULT_FLOOR: f32 = -128.0;

/// `SpriteSM.offset` of the picture. The other places are from the middle of the
/// cell too.
const PICTURE: Vec2 = Vec2::new(-1.0, -7.0);
const SWITCH: Vec2 = Vec2::new(-0.5, 34.0);
/// The bubble hangs 5 px lower than its prefab.
const BUBBLE: Vec2 = Vec2::new(0.0, 48.0 - 5.0);
const ROTORS: [f32; 2] = [-48.5, 48.5];
const ROTOR_Y: f32 = -21.5;
/// The three colliders `Floor`, side by side.
const FLOOR_HALF: f32 = 72.0;
const FLOOR_TOP: f32 = 24.0;
/// All 18 `GiantElevator.rails` transforms from the Jungle prefab, and which
/// of the two rail sprites (`x=0` or `x=96`, `96×112`) each uses.
const RAILS: [(f32, f32, usize); 18] = [
    (-17.2, -53.9, 0),
    (220.0, -192.2, 1),
    (54.1, -123.3, 1),
    (80.0, -53.9, 0),
    (148.4, -122.3, 0),
    (120.4, -192.2, 0),
    (188.2, -261.3, 0),
    (256.8, -330.8, 0),
    (329.0, -400.0, 1),
    (284.0, -262.0, 0),
    (352.0, -333.0, 0),
    (421.0, -401.0, 0),
    (489.8, -469.3, 0),
    (394.4, -468.7, 0),
    (462.7, -537.5, 0),
    (561.3, -537.8, 1),
    (531.1, -606.4, 0),
    (626.7, -605.9, 0),
];

const ENGINE: Engine = Engine {
    clip: bro_audio::WORLD_ELEVATOR_LOOP[0],
    volume: 0.2,
    pitch: 1.0,
    near: 1.0,
    far: 320.0,
    runs: false,
};
const FULL_PITCH: f32 = 4.0;

#[derive(Component)]
#[require(Engine = ENGINE)]
pub struct GiantElevator {
    vel: Vec2,
    target_y: f32,
    is_exit: bool,
    has_done_victory: bool,
    is_moving: bool,
    /// `GoDown` triggered via `ExecuteFunction`.
    called: bool,
    bubble: Entity,
}

impl GiantElevator {
    /// `GiantElevator.GoDown`: queues descent on the next update.
    pub fn send_down(&mut self) {
        self.called = true;
    }

    #[cfg(test)]
    pub fn is_exit(&self) -> bool {
        self.is_exit
    }

    #[cfg(test)]
    pub fn target_y(&self) -> f32 {
        self.target_y
    }

    #[cfg(test)]
    pub fn is_moving(&self) -> bool {
        self.is_moving
    }
}

/// `GiantElevator.CheckPosition`: 45° down-right raycast from `(at.x, at.y + BOTTOM)`
/// up to `3500` px against solid terrain cells.
fn floor_y(grid: &TerrainGrid, at: Vec2) -> f32 {
    let (x0, y0) = (at.x, at.y + BOTTOM);
    let max_s = MAX_RAY * std::f32::consts::FRAC_1_SQRT_2;
    let min_col = (((x0 - TILE * 0.5) / TILE).floor() as i32).max(0);
    let max_col = (((x0 + max_s + TILE * 0.5) / TILE).ceil() as i32).min(grid.width as i32 - 1);
    let mut best_s = f32::INFINITY;
    for col in min_col..=max_col {
        let mid_s = col as f32 * TILE - x0;
        let mid_row = ((y0 - mid_s) / TILE).round() as i32;
        for row in (mid_row - 2).max(0)..=(mid_row + 2).min((grid.height as i32) - 1) {
            if !grid.is_solid(col, row) {
                continue;
            }
            let cx = col as f32 * TILE;
            let cy = row as f32 * TILE;
            let s_enter = ((cx - TILE * 0.5) - x0)
                .max(y0 - (cy + TILE * 0.5))
                .max(0.0);
            let s_exit = ((cx + TILE * 0.5) - x0).min(y0 - (cy - TILE * 0.5));
            if s_enter <= s_exit && s_enter <= max_s && s_enter < best_s {
                best_s = s_enter;
            }
        }
    }
    if best_s.is_finite() {
        ((y0 - best_s) + TILE).max(DEFAULT_FLOOR)
    } else {
        DEFAULT_FLOOR
    }
}

pub(super) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    cell: (i32, i32),
) {
    let at = Vec2::new(cell.0 as f32 * TILE, cell.1 as f32 * TILE);
    let part = |rect: Rect| Sprite {
        image: sprites.giant_elevator.clone(),
        rect: Some(rect),
        ..default()
    };
    for (i, (x, y, picture)) in RAILS.into_iter().enumerate() {
        let left = picture as f32 * 96.0;
        let place = at + Vec2::new(x - 1.0, y);
        commands.spawn((
            part(Rect::new(left, 128.0, left + 96.0, 240.0)),
            Transform::from_translation(place.extend(layer(8.2 + i as f32 * 0.005))),
        ));
    }
    let z = layer(8.0);
    let bubble = BUBBLE.extend(Z_BUBBLE - z);
    let bubble = spawn_bubble(commands, sprites.down_bubble.clone(), &GUN, bubble);
    let floor = floor_y(grid, at);
    let elevator = GiantElevator {
        vel: Vec2::ZERO,
        target_y: floor + 40.0,
        is_exit: floor < 0.0,
        has_done_victory: false,
        is_moving: false,
        called: false,
        bubble,
    };
    let mut car = commands.spawn((
        elevator,
        Role(cell),
        roof(at),
        Transform::from_translation(at.extend(z)),
        Visibility::Inherited,
    ));
    car.with_children(|car| {
        let mut show = |rect, place: Vec2, depth| {
            car.spawn((
                part(rect),
                Transform::from_translation(place.extend(layer(depth) - z)),
            ));
        };
        show(Rect::new(0.0, 36.0, 160.0, 132.0), PICTURE, 8.0);
        show(Rect::new(22.0, 0.0, 35.0, 16.0), SWITCH, 7.5);
        for x in ROTORS {
            let rotor = Rect::new(192.0, 146.0, 234.0, 188.0);
            show(rotor, Vec2::new(x - 1.0, ROTOR_Y), 8.1);
        }
    });
    car.add_child(bubble);
}

/// Surface `y` of a `GiantElevator` deck when `pos` starts on or above it.
pub fn floor_top_at(elevator_pos: Vec2, pos: Vec2) -> Option<f32> {
    let top = elevator_pos.y + FLOOR_TOP;
    ((pos.x - elevator_pos.x).abs() <= FLOOR_HALF && pos.y >= top).then_some(top)
}

fn roof(at: Vec2) -> Roofs {
    Roofs(vec![OneWayPlatform {
        min_x: at.x - FLOOR_HALF,
        max_x: at.x + FLOOR_HALF,
        top: at.y + FLOOR_TOP,
        is_floor: true,
    }])
}

/// `GiantElevator.GoDown`.
#[allow(clippy::too_many_arguments)]
pub fn press_elevator(
    mut inputs: InputsMut,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut shake: Option<ResMut<CameraShake>>,
    hero: HeroPlace,
    mut elevators: Query<(&mut GiantElevator, &mut Engine, &Transform)>,
    mut bubbles: Query<&mut Bubble>,
    mut end: ResMut<ExtractionState>,
) {
    for (mut elevator, mut engine, tf) in &mut elevators {
        let at = tf.translation.truncate() + SWITCH;
        let mut is_pressed = false;
        for hero in hero.all() {
            let bubble = bubbles.get_mut(elevator.bubble).ok();
            is_pressed |= touch_switch(at, hero, bubble, &mut inputs);
        }
        if !is_pressed {
            continue;
        }
        emit_sfx(&mut sfx, Sfx::AlarmSwitch);
        emit_vfx(&mut vfx, VfxEvent::PuffRing { pos: at });
        if elevator.is_moving || (tf.translation.y - elevator.target_y).abs() <= 0.5 {
            continue;
        }
        elevator.is_moving = true;
        elevator.vel = SPEED * 0.25;
        engine.runs = true;
        if elevator.is_exit && !elevator.has_done_victory {
            elevator.has_done_victory = true;
            end.finish_in(END_DELAY);
        }
        emit_sfx(&mut sfx, Sfx::ElevatorStart);
        if let Some(camera) = shake.as_deref_mut() {
            camera.add(0.25);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_giant_elevator(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    time_slow: Option<Res<TimeSlow>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut end: Option<ResMut<ExtractionState>>,
    mut elevators: Query<(&mut GiantElevator, &mut Engine, &mut Roofs, &mut Transform)>,
) {
    if cutscene.as_deref().is_some_and(|c| c.active) || fail.as_deref().is_some_and(|f| f.active) {
        return;
    }
    let is_slow = time_slow.as_deref().is_some_and(|slow| slow.timer > 0.0);
    let raw_dt = time.delta_secs().clamp(0.0, 0.0334);
    let dt = if is_slow { raw_dt * 0.25 } else { raw_dt };
    for (mut elevator, mut engine, mut roofs, mut tf) in &mut elevators {
        if std::mem::take(&mut elevator.called)
            && !elevator.is_moving
            && (tf.translation.y - elevator.target_y).abs() > 0.5
        {
            elevator.is_moving = true;
            elevator.vel = SPEED * 0.25;
            engine.runs = true;
            if elevator.is_exit
                && !elevator.has_done_victory
                && let Some(end) = end.as_deref_mut()
            {
                elevator.has_done_victory = true;
                end.finish_in(END_DELAY);
            }
            emit_sfx(&mut sfx, Sfx::ElevatorStart);
            if let Some(camera) = shake.as_deref_mut() {
                camera.add(0.25);
            }
        }
        if !elevator.is_moving {
            continue;
        }
        elevator.vel = elevator.vel.lerp(SPEED, (dt * 15.0).min(1.0));
        engine.pitch = engine.pitch.lerp(FULL_PITCH, dt * 5.0);
        let next_y = tf.translation.y + elevator.vel.y * dt;
        if next_y <= elevator.target_y {
            let dy = tf.translation.y - elevator.target_y;
            tf.translation.x += dy;
            tf.translation.y = elevator.target_y;
            elevator.vel = Vec2::ZERO;
            elevator.is_moving = false;
            engine.runs = false;
            engine.pitch = 0.01;
            emit_sfx(&mut sfx, Sfx::ElevatorStop);
            if let Some(camera) = shake.as_deref_mut() {
                camera.add(0.3);
            }
        } else {
            tf.translation += (elevator.vel * dt).extend(0.0);
        }
        *roofs = roof(tf.translation.truncate());
    }
}
