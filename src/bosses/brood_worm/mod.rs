//! `AlienWormFacehuggerLauncher` (`DoodadType::AlienGiantSandWorm = 44`,
//! variations `1` and `2`): Brood Worms that erupt from underground, wiggle
//! their segmented necks, and launch leaping facehuggers at the hero.
//!
//! - Variation `1` (`alienSandWormFacehuggerSpitter`): activates ahead of the
//!   hero (`activationOffset = (0, -48)`, `activationScreenOffset = -64`) with
//!   vertically flipped sprites (`h = -32`) so it faces left upright.
//! - Variation `2` (`alienSandWormFacehuggerSpitterBehind`): activates once the
//!   hero passes 250 px beyond it (`activationOffset = (250, -32)`,
//!   `activationScreenOffset = -32`) with unflipped sprites (`h = +32`) so it
//!   ambushes from behind facing right upright.

mod behavior;
mod combat;
mod update;
mod visuals;

use bevy::prelude::*;

use crate::doodads::MookKind;
use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::player::PlayerFeedback;
use crate::player::bros::damage_single_cell;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

pub use combat::strike_brood_worms;
pub use update::update_brood_worms;
pub use visuals::draw_brood_worms;
pub(super) use visuals::spawn;

/// Exact prefab constants from `alienSandWormFacehuggerSpitter` and
/// `alienSandWormFacehuggerSpitterBehind`.
pub const BROOD_WORM_HEALTH: i32 = 15;
const RISE_SPEED: f32 = 200.0;
const GAP: f32 = 6.0;
const DEFAULT_NECK: usize = 8;
const WORM_BALLS: usize = 55;
const HEIGHT_ABOVE_GROUND: f32 = 24.0;
const DEPTH: f32 = -64.0;
const DELAY: f32 = 0.2;

const FRONT_ACTIVATION_OFFSET: Vec2 = Vec2::new(0.0, -48.0);
const BEHIND_ACTIVATION_OFFSET: Vec2 = Vec2::new(250.0, -32.0);
const FRONT_SCREEN_OFFSET: f32 = -64.0;
const BEHIND_SCREEN_OFFSET: f32 = -32.0;

/// `damageGroundRadius = 11`, `damageGroundAheadDistance = 17`.
const DIG_RADIUS: f32 = 11.0;
const DIG_AHEAD: f32 = 17.0;
const DIG_DAMAGE: i32 = 10;
const CRUSH_REACH: f32 = DIG_RADIUS * 0.5;
const SHAKE_TIME: f32 = 0.1;
const SHAKE: f32 = 0.18;

/// Sprite & collider geometry from `alienSandWormFacehuggerSpitter`.
const HEAD_CELL: f32 = 32.0;
const BODY_SIZE: f32 = 24.0;
const HEAD_OFFSET: Vec2 = Vec2::new(10.0, 2.0);
const HEAD_BOX_CENTER: Vec2 = Vec2::new(4.0, 0.0);
const HEAD_BOX_HALF: Vec2 = Vec2::new(12.0, 10.0);
const BODY_BOX_HALF: Vec2 = Vec2::new(8.0, 9.0);
const SWALLOW_REACH: f32 = 14.0;

/// `AlienMinibossSandWorm` wiggle / aiming / firing parameters.
const MAX_WIGGLE_ANGLE: f32 = 120.0;
const MIN_WIGGLE_ANGLE: f32 = 45.0;
const MAX_WIGGLE_SPEED: f32 = 7.0;
const MIN_WIGGLE_SPEED: f32 = 2.0;
const MAX_ROT_SPEED: f32 = 140.0;
const MIN_ROT_SPEED: f32 = 60.0;
const AIM_BY_DIST_SQRT: f32 = -0.2;
const AIM_BY_X_SQRT: f32 = -3.5;

const FIRST_FIRE_DELAY: f32 = 3.0;
const FIRE_RATE: f32 = 2.0;
const BASE_FIRE_SPEED: f32 = 75.0;
const FIRE_SPEED_PER_X: f32 = 1.15;
const MAX_RANGE: f32 = 250.0;
const THROAT_BULGE_SPEED: f32 = 1.5;

const BITE_DAMAGE: i32 = 30;
const BITE_FORCE: f32 = 150.0;
const BITE_AT: f32 = 30.0;

const HEAD_STUN_DAMAGE: i32 = 8;
const DEATH_DELAY: f32 = 0.66;
const NECK_RUPTURES: usize = 20;
const HANG_TIME: f32 = 1.7;
const DEATH_JUMP: f32 = 90.0;
const GRAVITY: f32 = 700.0;

/// Green alien blood color (`BloodColor.Green`).
const ALIEN_BLOOD: MookKind = MookKind::AlienFaceHugger;

/// Top-down pixel rects inside `alien_Wurm_Facehugger_sheet` (`128x128`).
const RECT_BALL: Rect = Rect {
    min: Vec2::new(0.0, 32.0),
    max: Vec2::new(24.0, 56.0),
};
const RECT_SHELL: Rect = Rect {
    min: Vec2::new(25.0, 32.0),
    max: Vec2::new(49.0, 56.0),
};
const RECT_BUM: Rect = Rect {
    min: Vec2::new(0.0, 56.0),
    max: Vec2::new(24.0, 80.0),
};

/// Animations on `alien_Wurm_Facehugger_face_anim` (`512x128`, 32x32 cells).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Clip {
    Idle,
    Bite,
    Spit,
    Dead,
    Swallow,
}

impl Clip {
    /// `(row, first_col, frame_count, loop_clip, first_frame_times)`.
    fn spec(self) -> (usize, usize, usize, bool, &'static [f32]) {
        match self {
            Self::Idle => (1, 0, 1, false, &[]),
            Self::Bite => (1, 0, 7, true, &[]),
            Self::Spit => (0, 0, 10, false, &[0.045, 0.045, 0.045]),
            Self::Dead => (1, 10, 2, false, &[0.045, 0.045]),
            Self::Swallow => (2, 0, 4, false, &[0.045; 4]),
        }
    }
}

struct Meal {
    class: &'static str,
    damage: i32,
    range: f32,
    life: f32,
}

struct Blow {
    at: Vec2,
    damage: i32,
    force: Vec2,
    is_head: bool,
}

#[derive(Component)]
pub struct BroodWorm {
    hp: i32,
    max_hp: i32,
    behind: bool,
    enabled: bool,
    x: f32,
    y: f32,
    start_y: f32,
    top: f32,
    neck_balls: usize,
    delay: f32,
    is_awake: bool,
    dig: f32,
    shake: f32,
    mood: f32,
    sway: f32,
    sway_speed: f32,
    phase: f32,
    angle: f32,
    turn: f32,
    fire_delay: f32,
    fire_counter: f32,
    current_fire_speed: f32,
    clip: Clip,
    clip_time: f32,
    spits: bool,
    spits_count: u32,
    bites: bool,
    bite_delay: f32,
    bulge: f32,
    swells: bool,
    stun_damage: i32,
    pain: f32,
    blind_time: f32,
    gore: f32,
    gush: f32,
    meal: Option<Meal>,
    death_delay: f32,
    rot: f32,
    ruptured: usize,
    hang: f32,
    fall: f32,
    is_headless: bool,
    /// Head (`[0]`) followed by `WORM_BALLS` body parts (`[1..=55]`).
    parts: Vec<Entity>,
}

impl BroodWorm {
    /// Packs BroodWorm pose/damage state for remote Client `draw_brood_worms`.
    pub(crate) fn net_pack_state(&self) -> (u8, i8) {
        let clip_bits = match self.clip {
            Clip::Idle => 0,
            Clip::Bite => 1,
            Clip::Spit => 2,
            Clip::Dead => 3,
            Clip::Swallow => 4,
        };
        let extra = (clip_bits & 0x07)
            | (u8::from(self.is_headless) << 3)
            | (u8::from(self.pain > 0.0) << 4)
            | (u8::from(self.is_awake) << 5);
        // Pack `ruptured (0..55)` + aim angle quantization (`-60..+60` via `rot_mrad`).
        let ruptured = self.ruptured.min(120) as i8;
        (extra, ruptured)
    }

    pub(crate) fn net_rot_mrad(&self) -> i16 {
        (self.angle.to_radians() * 1000.0)
            .round()
            .clamp(-3142.0, 3142.0) as i16
    }

    pub(crate) fn net_apply_state(
        &mut self,
        pos: Vec2,
        rot_mrad: i16,
        extra: u8,
        ladder_px: i8,
        dt: f32,
    ) {
        self.x = pos.x;
        self.y = pos.y;
        self.angle = (rot_mrad as f32 / 1000.0).to_degrees();
        self.phase += dt * self.sway_speed.max(2.0);
        self.clip_time += dt;
        self.clip = match extra & 0x07 {
            1 => Clip::Bite,
            2 => Clip::Spit,
            3 => Clip::Dead,
            4 => Clip::Swallow,
            _ => Clip::Idle,
        };
        self.is_headless = (extra & 0x08) != 0;
        self.pain = if (extra & 0x10) != 0 { 0.1 } else { 0.0 };
        self.is_awake = (extra & 0x20) != 0;
        self.ruptured = ladder_px.max(0) as usize;
    }
}

#[derive(Component)]
pub struct BroodWormPart;

fn ease(from: f32, to: f32, step: f32) -> f32 {
    from + (to - from) * step.min(1.0)
}

fn local((at, angle): (Vec2, f32), offset: Vec2) -> Vec2 {
    at + Vec2::from_angle(angle).rotate(offset)
}

fn is_alien_kind(kind: MookKind) -> bool {
    matches!(
        kind,
        MookKind::AlienFaceHugger
            | MookKind::AlienXenomorph
            | MookKind::AlienBrute
            | MookKind::AlienMelter
            | MookKind::AlienMosquito
    )
}

/// Raycast down from `pos + (0, 32)` up to `100 px` matching
/// `AlienMinibossSandWorm.Start`.
fn find_ground_below(grid: &TerrainGrid, pos: Vec2) -> Option<f32> {
    let col = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
    let start_y = pos.y + 32.0;
    let end_y = start_y - 100.0;
    let top_row = ((start_y + TILE * 0.5) / TILE).floor() as i32;
    let bot_row = ((end_y + TILE * 0.5) / TILE).floor() as i32;
    for row in (bot_row..=top_row).rev() {
        if grid.is_solid(col, row) {
            let block_top = row as f32 * TILE + TILE * 0.5;
            if block_top <= start_y && block_top >= end_y {
                return Some(block_top);
            }
        }
    }
    None
}

fn bleed_slime(fb: &mut PlayerFeedback, pos: Vec2, count: u8, force: f32, vel: Vec2) {
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::Blood {
            kind: ALIEN_BLOOD,
            pos,
            count,
            force,
            vel,
        },
    );
}

fn dig_brood(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, at: Vec2) {
    let cells = |v: f32| cell_of(v - DIG_RADIUS).max(0)..=cell_of(v + DIG_RADIUS);
    for row in cells(at.y) {
        for col in cells(at.x) {
            let block = Vec2::new(col as f32, row as f32) * TILE;
            if block.distance(at) <= DIG_RADIUS && grid.is_solid(col, row) {
                damage_single_cell(grid, fb, col as usize, row as usize, block, DIG_DAMAGE);
            }
        }
    }
}
