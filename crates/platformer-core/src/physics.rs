//! Fixed-step tile physics for platformer bodies.
//!
//! A body is an axis-aligned box anchored at the bottom center of its feet.
//! Movement is swept against the tile grid, so no speed tunnels through it.

use std::collections::HashSet;
use std::ops::RangeInclusive;

use bevy::prelude::*;

use crate::cutscene::CutsceneDirector;
use crate::interact::{Elevator, step_elevators_substep};
use crate::tilemap::{MapTileVisual, TileKind, TileMap, TileMapDirty, WorldMap};

/// Overlap below this is contact, not penetration.
const CONTACT_EPS: f32 = 1e-3;
/// Gap kept between a body and the surface that stopped it.
pub(crate) const SKIN: f32 = 0.05;
/// Largest sweep chunk, in tiles.
const MAX_CHUNK_TILES: f32 = 0.4;
/// How far below a deck top the feet may start and still land on it.
const LANDING_TOLERANCE: f32 = 4.0;
/// Horizontal speed that pulls a climbing body to the ladder center.
const LADDER_CENTER_SPEED: f32 = 120.0;
/// A body rising faster than this passes a ledge without grabbing it.
const LEDGE_MAX_RISE_SPEED: f32 = 40.0;
/// Time after letting go of a ledge during which none is grabbed.
const LEDGE_RELEASE_COOLDOWN: f32 = 0.22;
/// Share of a ledge climb spent pulling up, before stepping onto the ledge.
const LEDGE_PULL_SHARE: f32 = 0.6;

/// Fixed-step accumulator of the simulation.
#[derive(Resource, Debug, Clone)]
pub struct PhysicsClock {
    pub fixed_dt: f32,
    pub accumulator: f32,
    /// Substeps one frame may run; time beyond them is dropped.
    pub max_substeps: u32,
}

impl Default for PhysicsClock {
    fn default() -> Self {
        Self {
            fixed_dt: 1.0 / 60.0,
            accumulator: 0.0,
            max_substeps: 6,
        }
    }
}

/// A one-way deck that carries the bodies standing on it.
#[derive(Debug, Clone, PartialEq)]
pub struct MovingPlatform {
    pub id: String,
    pub min_x: f32,
    pub max_x: f32,
    /// Deck height before the current substep.
    pub prev_top_y: f32,
    /// Deck height during the current substep.
    pub cur_top_y: f32,
    /// Displacement of the current substep; zero for a parked deck.
    pub delta: Vec2,
}

/// All decks of the current substep.
#[derive(Resource, Default, Debug, Clone)]
pub struct MovingPlatforms {
    pub platforms: Vec<MovingPlatform>,
}

/// Movement tuning in pixels and seconds. [`PhysicsConfigOverride`] replaces it
/// for a single body.
#[derive(Resource, Debug, Clone)]
pub struct PhysicsConfig {
    pub gravity: f32,
    pub max_fall_speed: f32,
    pub run_speed: f32,
    pub crouch_speed: f32,
    pub ground_accel: f32,
    pub ground_decel: f32,
    pub air_accel: f32,
    pub jump_velocity: f32,
    /// Applied once to the rising speed when jump is released.
    pub jump_cut_multiplier: f32,
    pub coyote_time: f32,
    pub jump_buffer_time: f32,
    pub drop_through_time: f32,
    pub ladder_speed: f32,
    pub ladder_top_hop: f32,
    pub roll_speed: f32,
    pub roll_duration: f32,
    pub ledge_grab_enabled: bool,
    pub hand_offset_y: f32,
    pub ledge_probe_x: f32,
    pub ledge_reach_below: f32,
    pub ledge_reach_above: f32,
    pub ledge_hang_offset: Vec2,
    pub ledge_target_inset_x: f32,
    pub ledge_climb_duration: f32,
    pub ledge_kick_velocity: Vec2,
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        Self {
            gravity: 780.0,
            max_fall_speed: 340.0,
            run_speed: 115.0,
            crouch_speed: 55.0,
            ground_accel: 900.0,
            ground_decel: 1100.0,
            air_accel: 520.0,
            jump_velocity: 215.0,
            jump_cut_multiplier: 0.48,
            coyote_time: 0.10,
            jump_buffer_time: 0.10,
            drop_through_time: 0.18,
            ladder_speed: 85.0,
            ladder_top_hop: 90.0,
            roll_speed: 155.0,
            roll_duration: 0.32,
            ledge_grab_enabled: true,
            hand_offset_y: 22.0,
            ledge_probe_x: 3.0,
            ledge_reach_below: 6.0,
            ledge_reach_above: 4.0,
            ledge_hang_offset: Vec2::new(6.0, 22.0),
            ledge_target_inset_x: 7.0,
            ledge_climb_duration: 0.34,
            ledge_kick_velocity: Vec2::new(120.0, 210.0),
        }
    }
}

/// Per-body replacement of the [`PhysicsConfig`] resource.
#[derive(Component, Debug, Clone)]
pub struct PhysicsConfigOverride(pub PhysicsConfig);

/// Ledge interaction of a body.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LedgeState {
    #[default]
    None,
    Hanging {
        wall_col: i32,
        wall_row: i32,
        facing: f32,
        corner: Vec2,
        hang_pos: Vec2,
        target: Vec2,
    },
    Climbing {
        wall_col: i32,
        wall_row: i32,
        start: Vec2,
        target: Vec2,
        last_safe_pos: Vec2,
        elapsed: f32,
        duration: f32,
        end_crouched: bool,
    },
}

/// A simulated platformer body.
#[derive(Component, Debug, Clone)]
pub struct PlatformerBody {
    /// Bottom center of the feet in world pixels.
    pub pos: Vec2,
    /// Added to `pos` when the `Transform` is synchronized.
    pub visual_offset: Vec2,
    pub vel: Vec2,
    /// `1.0` faces right, `-1.0` faces left.
    pub facing: f32,
    pub standing_half: Vec2,
    pub crouch_half: Vec2,
    pub grounded: bool,
    pub on_moving_platform: Option<String>,
    pub on_ladder: bool,
    pub crouching: bool,
    pub rolling: bool,
    pub roll_timer: f32,
    pub coyote_timer: f32,
    pub jump_buffer_timer: f32,
    pub jump_cut_applied: bool,
    /// While positive, one-way decks and ladder tops do not catch the body.
    pub drop_through_timer: f32,
    pub ledge_cooldown: f32,
    pub ledge: LedgeState,
    /// Button edges waiting for the next fixed substep.
    pub pending_jump: bool,
    pub pending_up: bool,
    pub pending_roll: bool,
}

impl Default for PlatformerBody {
    fn default() -> Self {
        Self {
            pos: Vec2::ZERO,
            visual_offset: Vec2::ZERO,
            vel: Vec2::ZERO,
            facing: 1.0,
            standing_half: Vec2::new(5.5, 13.0),
            crouch_half: Vec2::new(5.5, 7.0),
            grounded: false,
            on_moving_platform: None,
            on_ladder: false,
            crouching: false,
            rolling: false,
            roll_timer: 0.0,
            coyote_timer: 0.0,
            jump_buffer_timer: 0.0,
            jump_cut_applied: false,
            drop_through_timer: 0.0,
            ledge_cooldown: 0.0,
            ledge: LedgeState::None,
            pending_jump: false,
            pending_up: false,
            pending_roll: false,
        }
    }
}

impl PlatformerBody {
    /// Half extents of the box for the current posture.
    pub fn active_half(&self) -> Vec2 {
        let low = match self.ledge {
            LedgeState::None => self.crouching || self.rolling,
            LedgeState::Hanging { .. } => false,
            LedgeState::Climbing { .. } => true,
        };
        if low {
            self.crouch_half
        } else {
            self.standing_half
        }
    }

    pub fn aabb(&self) -> Rect {
        let half = self.active_half();
        Rect::new(
            self.pos.x - half.x,
            self.pos.y,
            self.pos.x + half.x,
            self.pos.y + 2.0 * half.y,
        )
    }

    /// True when a box standing at `pos` overlaps no solid or destructible cell.
    pub fn is_aabb_clear(tilemap: &TileMap, pos: Vec2, half: Vec2) -> bool {
        !overlapped_cells(tilemap, pos, half).any(|(col, row)| tilemap.is_solid(col, row))
    }
}

/// Input of one body, written before [`crate::CoreSystemSet::Physics`].
#[derive(Component, Default, Debug, Clone)]
pub struct MoveInput {
    /// `-1.0..=1.0`, positive is right.
    pub move_x: f32,
    /// `-1.0..=1.0`, positive is up.
    pub move_y: f32,
    pub up_just_pressed: bool,
    pub jump_held: bool,
    pub jump_just_pressed: bool,
    pub roll_just_pressed: bool,
    pub interact_just_pressed: bool,
}

/// What happened to a body during the last frame.
#[derive(Component, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveResult {
    pub hit_x: bool,
    pub hit_y: bool,
    pub landed: bool,
    pub jumped: bool,
    pub grabbed_ledge: bool,
    pub climbed_ledge: bool,
    pub touched_hazard: bool,
}

impl MoveResult {
    /// Adds the events of another substep.
    pub fn combine(&mut self, other: MoveResult) {
        self.hit_x |= other.hit_x;
        self.hit_y |= other.hit_y;
        self.landed |= other.landed;
        self.jumped |= other.jumped;
        self.grabbed_ledge |= other.grabbed_ledge;
        self.climbed_ledge |= other.climbed_ledge;
        self.touched_hazard |= other.touched_hazard;
    }
}

/// Moves a box through the tile grid, X before Y. Returns the new position and
/// whether a solid cell stopped the X and the Y movement.
pub fn move_against_tiles(
    pos: Vec2,
    half: Vec2,
    delta: Vec2,
    tilemap: &TileMap,
) -> (Vec2, bool, bool) {
    let chunk = tilemap.tile_size * MAX_CHUNK_TILES;
    let chunks = (delta.abs().max_element() / chunk).ceil().max(1.0);
    let mut step = delta / chunks;
    let (mut pos, mut hit_x, mut hit_y) = (pos, false, false);
    for _ in 0..chunks as u32 {
        let (next, stopped) = sweep_axis(tilemap, pos, half, 0, step.x);
        pos = next;
        if stopped {
            hit_x = true;
            step.x = 0.0;
        }
        let (next, stopped) = sweep_axis(tilemap, pos, half, 1, step.y);
        pos = next;
        if stopped {
            hit_y = true;
            step.y = 0.0;
        }
    }
    (pos, hit_x, hit_y)
}

/// Moves along one axis (`0` is X, `1` is Y), stopping [`SKIN`] short of the
/// first solid cell ahead.
fn sweep_axis(
    tilemap: &TileMap,
    mut pos: Vec2,
    half: Vec2,
    axis: usize,
    delta: f32,
) -> (Vec2, bool) {
    if delta == 0.0 {
        return (pos, false);
    }
    let ts = tilemap.tile_size;
    let min = Vec2::new(pos.x - half.x, pos.y);
    let max = Vec2::new(pos.x + half.x, pos.y + 2.0 * half.y);
    let other = 1 - axis;
    let direction = delta.signum();
    let edge = if delta > 0.0 { max[axis] } else { min[axis] };
    let limit = edge + delta + direction * SKIN;
    // Grid line `line * ts` is the near face of the next cell ahead.
    let mut line = if delta > 0.0 {
        ((edge - CONTACT_EPS) / ts).ceil() as isize
    } else {
        ((edge + CONTACT_EPS) / ts).floor() as isize
    };
    while (limit - line as f32 * ts) * direction > 0.0 {
        let cell = if delta > 0.0 { line } else { line - 1 };
        let blocked = span(min[other], max[other], ts).any(|cross| {
            let (col, row) = if axis == 0 {
                (cell, cross)
            } else {
                (cross, cell)
            };
            tilemap.is_solid(col, row)
        });
        if blocked {
            pos[axis] = line as f32 * ts - direction * SKIN - (edge - pos[axis]);
            return (pos, true);
        }
        line += direction as isize;
    }
    pos[axis] += delta;
    (pos, false)
}

/// Cell indices overlapped by the open interval `(min, max)`.
fn span(min: f32, max: f32, ts: f32) -> RangeInclusive<isize> {
    ((min + CONTACT_EPS) / ts).floor() as isize..=((max - CONTACT_EPS) / ts).floor() as isize
}

/// `(col, row)` of every cell overlapped by a box.
fn overlapped_cells(
    tilemap: &TileMap,
    pos: Vec2,
    half: Vec2,
) -> impl Iterator<Item = (isize, isize)> {
    let ts = tilemap.tile_size;
    let cols = span(pos.x - half.x, pos.x + half.x, ts);
    span(pos.y, pos.y + 2.0 * half.y, ts)
        .flat_map(move |row| cols.clone().map(move |col| (col, row)))
}

/// Row of the cells whose top face the feet rest on.
fn row_under_feet(tilemap: &TileMap, feet_y: f32) -> Option<isize> {
    let line = (feet_y / tilemap.tile_size).round();
    let resting = (feet_y - line * tilemap.tile_size).abs() <= 2.0 * SKIN;
    resting.then_some(line as isize - 1)
}

/// A ladder cell with no ladder above it is stood on like a one-way deck.
fn is_ladder_top(tilemap: &TileMap, col: isize, row: isize) -> bool {
    tilemap.is_ladder(col, row) && !tilemap.is_ladder(col, row + 1)
}

/// True when only one-way surfaces or a moving deck hold the body up.
fn stands_on_deck_only(body: &PlatformerBody, tilemap: &TileMap) -> bool {
    let riding = body.on_moving_platform.is_some();
    let Some(row) = row_under_feet(tilemap, body.pos.y) else {
        return riding;
    };
    let half = body.active_half();
    let mut cols = span(body.pos.x - half.x, body.pos.x + half.x, tilemap.tile_size);
    let on_deck = riding
        || cols
            .clone()
            .any(|col| tilemap.is_one_way(col, row) || is_ladder_top(tilemap, col, row));
    on_deck && !cols.any(|col| tilemap.is_solid(col, row))
}

/// The highest deck crossed by feet that moved from `prev_feet` down to
/// `pos.y`: its height and, for a moving platform, its id.
fn find_deck<'a>(
    tilemap: &TileMap,
    moving: &'a MovingPlatforms,
    pos: Vec2,
    half: Vec2,
    prev_feet: f32,
) -> Option<(f32, Option<&'a str>)> {
    let ts = tilemap.tile_size;
    let crossed = |prev_top: f32, cur_top: f32| {
        prev_feet >= prev_top - LANDING_TOLERANCE && pos.y <= cur_top + SKIN
    };
    let cols = span(pos.x - half.x, pos.x + half.x, ts);
    let lowest = ((pos.y - SKIN) / ts).floor() as isize - 1;
    let highest = ((prev_feet + LANDING_TOLERANCE) / ts).floor() as isize - 1;
    let fixed = (lowest..=highest)
        .filter(|&row| {
            cols.clone()
                .any(|col| tilemap.is_one_way(col, row) || is_ladder_top(tilemap, col, row))
        })
        .map(|row| (row + 1) as f32 * ts)
        .filter(|&top| crossed(top, top))
        .map(|top| (top, None));
    let carried = moving
        .platforms
        .iter()
        .filter(|deck| pos.x + half.x > deck.min_x && pos.x - half.x < deck.max_x)
        .filter(|deck| crossed(deck.prev_top_y, deck.cur_top_y))
        .map(|deck| (deck.cur_top_y, Some(deck.id.as_str())));
    fixed
        .chain(carried)
        .filter(|&(top, _)| {
            PlatformerBody::is_aabb_clear(tilemap, Vec2::new(pos.x, top + SKIN), half)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Advances one body by one fixed step. Button edges, both from `input` and
/// latched on the body, act only when `consume_edges` is set.
pub fn step_body(
    body: &mut PlatformerBody,
    input: &MoveInput,
    cfg: &PhysicsConfig,
    tilemap: &TileMap,
    moving: &MovingPlatforms,
    dt: f32,
    consume_edges: bool,
) -> MoveResult {
    let mut input = input.clone();
    input.jump_just_pressed = consume_edges && (input.jump_just_pressed || body.pending_jump);
    input.roll_just_pressed = consume_edges && (input.roll_just_pressed || body.pending_roll);
    input.up_just_pressed = consume_edges && (input.up_just_pressed || body.pending_up);
    if consume_edges {
        body.pending_jump = false;
        body.pending_up = false;
        body.pending_roll = false;
    }

    for timer in [
        &mut body.roll_timer,
        &mut body.coyote_timer,
        &mut body.jump_buffer_timer,
        &mut body.drop_through_timer,
        &mut body.ledge_cooldown,
    ] {
        *timer = (*timer - dt).max(0.0);
    }

    let mut result = MoveResult::default();
    match body.ledge {
        LedgeState::None => {
            result = step_locomotion(body, &input, cfg, tilemap, moving, dt);
            try_grab_ledge(body, &input, cfg, tilemap, &mut result);
        }
        LedgeState::Hanging { .. } => step_hanging(body, &input, cfg, tilemap, &mut result),
        LedgeState::Climbing { .. } => step_climbing(body, tilemap, dt, &mut result),
    }
    result.touched_hazard = overlapped_cells(tilemap, body.pos, body.active_half())
        .any(|(col, row)| tilemap.is_hazard(col, row));
    result
}

/// Ground, air and ladder movement of a body that holds no ledge.
fn step_locomotion(
    body: &mut PlatformerBody,
    input: &MoveInput,
    cfg: &PhysicsConfig,
    tilemap: &TileMap,
    moving: &MovingPlatforms,
    dt: f32,
) -> MoveResult {
    let mut result = MoveResult::default();
    let mut jump_pressed = input.jump_just_pressed;

    if !body.on_ladder {
        try_enter_ladder(body, input, cfg, tilemap);
    }
    if body.on_ladder {
        if !jump_pressed {
            step_ladder(body, input, cfg, tilemap, dt, &mut result);
            return result;
        }
        body.on_ladder = false;
        body.vel = Vec2::new(0.0, cfg.jump_velocity);
        body.jump_cut_applied = false;
        // Keeps a held `Up` from grabbing the ladder again right away.
        body.drop_through_timer = cfg.drop_through_time;
        result.jumped = true;
        jump_pressed = false;
    }

    let was_grounded = body.grounded;
    let prev_feet = body.pos.y;

    let deck = body
        .on_moving_platform
        .as_ref()
        .and_then(|id| moving.platforms.iter().find(|deck| &deck.id == id));
    if let Some(deck) = deck {
        let (pos, hit_x, _) = move_against_tiles(body.pos, body.active_half(), deck.delta, tilemap);
        body.pos = pos;
        result.hit_x |= hit_x;
    }

    if !body.rolling && input.move_x != 0.0 {
        body.facing = input.move_x.signum();
    }
    update_posture(body, input, cfg, tilemap);

    if jump_pressed {
        body.jump_buffer_timer = cfg.jump_buffer_time;
    }
    let dropped =
        jump_pressed && input.move_y < -0.5 && body.grounded && stands_on_deck_only(body, tilemap);
    if dropped {
        body.drop_through_timer = cfg.drop_through_time;
        body.on_moving_platform = None;
        body.grounded = false;
        body.coyote_timer = 0.0;
        body.jump_buffer_timer = 0.0;
    } else if body.jump_buffer_timer > 0.0
        && (body.grounded || body.coyote_timer > 0.0)
        && body.drop_through_timer <= 0.0
        && (!(body.crouching || body.rolling)
            || PlatformerBody::is_aabb_clear(tilemap, body.pos, body.standing_half))
    {
        body.crouching = false;
        body.rolling = false;
        body.roll_timer = 0.0;
        body.vel.y = cfg.jump_velocity;
        body.jump_cut_applied = false;
        body.grounded = false;
        body.on_moving_platform = None;
        body.coyote_timer = 0.0;
        body.jump_buffer_timer = 0.0;
        result.jumped = true;
    }

    update_run_speed(body, input, cfg, dt);

    if body.vel.y > 0.0 && !input.jump_held && !body.jump_cut_applied {
        body.vel.y *= cfg.jump_cut_multiplier;
        body.jump_cut_applied = true;
    }
    body.vel.y = (body.vel.y - cfg.gravity * dt).max(-cfg.max_fall_speed);

    let half = body.active_half();
    let falling = body.vel.y <= 0.0;
    let (pos, hit_x, hit_y) = move_against_tiles(body.pos, half, body.vel * dt, tilemap);
    body.pos = pos;
    if hit_x {
        body.vel.x = 0.0;
    }
    if hit_y {
        body.vel.y = 0.0;
    }
    result.hit_x |= hit_x;
    result.hit_y |= hit_y;
    body.grounded = hit_y && falling;
    body.on_moving_platform = None;

    if falling
        && body.drop_through_timer <= 0.0
        && let Some((top, id)) = find_deck(tilemap, moving, body.pos, half, prev_feet)
    {
        body.pos.y = top + SKIN;
        body.vel.y = 0.0;
        body.grounded = true;
        body.on_moving_platform = id.map(str::to_owned);
        result.hit_y = true;
    }

    result.landed |= body.grounded && !was_grounded;
    if body.grounded {
        body.coyote_timer = 0.0;
    } else if was_grounded && !result.jumped && !dropped {
        body.coyote_timer = cfg.coyote_time;
    }
    result
}

/// Starts and ends rolls and crouches, never standing up into a ceiling.
fn update_posture(
    body: &mut PlatformerBody,
    input: &MoveInput,
    cfg: &PhysicsConfig,
    tilemap: &TileMap,
) {
    if body.rolling && body.roll_timer <= 0.0 {
        body.rolling = false;
    }
    if input.roll_just_pressed && body.grounded && !body.rolling {
        body.rolling = true;
        body.roll_timer = cfg.roll_duration;
        // A roll ends crouched; the check below stands the body up if it can.
        body.crouching = true;
    }
    if body.rolling {
        return;
    }
    if input.move_y < -0.5 {
        body.crouching |= body.grounded;
    } else if body.crouching && PlatformerBody::is_aabb_clear(tilemap, body.pos, body.standing_half)
    {
        body.crouching = false;
    }
}

fn update_run_speed(body: &mut PlatformerBody, input: &MoveInput, cfg: &PhysicsConfig, dt: f32) {
    if body.rolling {
        body.vel.x = body.facing * cfg.roll_speed;
        return;
    }
    let top_speed = if body.crouching {
        cfg.crouch_speed
    } else {
        cfg.run_speed
    };
    let target = input.move_x.clamp(-1.0, 1.0) * top_speed;
    let speeding_up = target * body.vel.x >= 0.0 && target.abs() > body.vel.x.abs();
    let accel = match (body.grounded, speeding_up) {
        (false, _) => cfg.air_accel,
        (true, true) => cfg.ground_accel,
        (true, false) => cfg.ground_decel,
    };
    body.vel.x += (target - body.vel.x).clamp(-accel * dt, accel * dt);
    if body.crouching && body.grounded {
        body.vel.x = body.vel.x.clamp(-top_speed, top_speed);
    }
}

/// Grabs a ladder from the chest with `Up`, or from its top with `Down`.
fn try_enter_ladder(
    body: &mut PlatformerBody,
    input: &MoveInput,
    cfg: &PhysicsConfig,
    tilemap: &TileMap,
) {
    let chest = tilemap.world_to_cell(body.pos + Vec2::new(0.0, body.standing_half.y));
    let from_chest = input.move_y > 0.5
        && body.drop_through_timer <= 0.0
        && tilemap.is_ladder(chest.x as isize, chest.y as isize);
    // `Down` pressed together with jump drops through the top instead.
    let from_top = input.move_y < -0.5
        && body.grounded
        && !input.jump_just_pressed
        && row_under_feet(tilemap, body.pos.y)
            .is_some_and(|row| is_ladder_top(tilemap, chest.x as isize, row));
    if (from_chest || from_top)
        && PlatformerBody::is_aabb_clear(tilemap, body.pos, body.standing_half)
    {
        body.on_ladder = true;
        body.drop_through_timer = cfg.drop_through_time;
        body.vel = Vec2::ZERO;
        body.grounded = false;
        body.on_moving_platform = None;
        body.crouching = false;
        body.rolling = false;
        body.roll_timer = 0.0;
        body.coyote_timer = 0.0;
        body.jump_buffer_timer = 0.0;
    }
}

/// True while the column of a body has a ladder cell between its feet and its
/// chest, which keeps it on the ladder.
pub(crate) fn reaches_ladder(tilemap: &TileMap, pos: Vec2, half: Vec2) -> bool {
    let ts = tilemap.tile_size;
    let col = (pos.x / ts).floor() as isize;
    let feet_row = ((pos.y - 2.0 * SKIN) / ts).floor() as isize;
    let chest_row = ((pos.y + half.y) / ts).floor() as isize;
    (feet_row..=chest_row).any(|row| tilemap.is_ladder(col, row))
}

/// Climbs, and leaves the ladder at the ground, past its top or past its end.
fn step_ladder(
    body: &mut PlatformerBody,
    input: &MoveInput,
    cfg: &PhysicsConfig,
    tilemap: &TileMap,
    dt: f32,
    result: &mut MoveResult,
) {
    let ts = tilemap.tile_size;
    let half = body.standing_half;
    let col = (body.pos.x / ts).floor() as isize;
    let center = (col as f32 + 0.5) * ts;
    let max_pull = LADDER_CENTER_SPEED * dt;
    let pull = Vec2::new((center - body.pos.x).clamp(-max_pull, max_pull), 0.0);
    let (pos, hit_x, _) = move_against_tiles(body.pos, half, pull, tilemap);

    let climb = input.move_y.clamp(-1.0, 1.0) * cfg.ladder_speed;
    let (pos, _, hit_y) = move_against_tiles(pos, half, Vec2::new(0.0, climb * dt), tilemap);
    body.pos = pos;
    body.vel = Vec2::new(0.0, if hit_y { 0.0 } else { climb });
    result.hit_x = hit_x;
    result.hit_y = hit_y;

    let feet_row = ((pos.y - 2.0 * SKIN) / ts).floor() as isize;
    let chest_row = ((pos.y + half.y) / ts).floor() as isize;

    // Off center the body may rest on the rim of a shaft, which is not ground.
    if climb < 0.0 && hit_y && (pos.x - center).abs() < SKIN {
        body.on_ladder = false;
        body.grounded = true;
        body.drop_through_timer = 0.0;
        result.landed = true;
        return;
    }

    if input.move_y > 0.5
        && !tilemap.is_ladder(col, chest_row)
        && let Some(top_row) = (feet_row..chest_row)
            .rev()
            .find(|&row| tilemap.is_ladder(col, row))
    {
        let rise = Vec2::new(0.0, (top_row + 1) as f32 * ts + SKIN - pos.y);
        let (pos, _, blocked) = move_against_tiles(pos, half, rise, tilemap);
        body.pos = pos;
        if !blocked {
            body.on_ladder = false;
            body.drop_through_timer = 0.0;
            body.vel.y = cfg.ladder_top_hop.max(0.0);
            body.jump_cut_applied = true;
            body.grounded = body.vel.y == 0.0;
            return;
        }
    }

    if !reaches_ladder(tilemap, pos, half) {
        body.on_ladder = false;
        body.drop_through_timer = 0.0;
    }
}

/// Hangs an airborne body from the highest ledge in reach of its hands.
fn try_grab_ledge(
    body: &mut PlatformerBody,
    input: &MoveInput,
    cfg: &PhysicsConfig,
    tilemap: &TileMap,
    result: &mut MoveResult,
) {
    if !cfg.ledge_grab_enabled
        || body.grounded
        || body.on_ladder
        || body.vel.y > LEDGE_MAX_RISE_SPEED
        || input.move_y < 0.0
        || body.ledge_cooldown > 0.0
    {
        return;
    }
    let ts = tilemap.tile_size;
    let side: isize = if body.facing >= 0.0 { 1 } else { -1 };
    let facing = side as f32;
    let probe_x = body.pos.x + facing * (body.standing_half.x + cfg.ledge_probe_x);
    let col = (probe_x / ts).floor() as isize;
    let wall_x = if side > 0 { col } else { col + 1 } as f32 * ts;
    let hand_y = body.pos.y + cfg.hand_offset_y;
    // Rows whose top face is within reach.
    let lowest = ((hand_y - cfg.ledge_reach_below) / ts).ceil() as isize - 1;
    let highest = ((hand_y + cfg.ledge_reach_above) / ts).floor() as isize - 1;

    let ledge = (lowest..=highest).rev().find_map(|row| {
        let corner = Vec2::new(wall_x, (row + 1) as f32 * ts);
        let hang_pos =
            corner - Vec2::new(facing * cfg.ledge_hang_offset.x, cfg.ledge_hang_offset.y);
        (tilemap.is_solid(col, row)
            && !tilemap.is_solid(col, row + 1)
            && !tilemap.is_solid(col - side, row + 1)
            && PlatformerBody::is_aabb_clear(tilemap, hang_pos, body.standing_half))
        .then_some((row, corner, hang_pos))
    });
    let Some((row, corner, hang_pos)) = ledge else {
        return;
    };

    body.ledge = LedgeState::Hanging {
        wall_col: col as i32,
        wall_row: row as i32,
        facing,
        corner,
        hang_pos,
        target: corner + Vec2::new(facing * cfg.ledge_target_inset_x, 0.0),
    };
    body.pos = hang_pos;
    body.vel = Vec2::ZERO;
    body.grounded = false;
    body.on_moving_platform = None;
    body.crouching = false;
    body.rolling = false;
    body.roll_timer = 0.0;
    body.coyote_timer = 0.0;
    body.jump_buffer_timer = 0.0;
    result.grabbed_ledge = true;
}

/// Holds the ledge until it breaks or the input drops, kicks off or climbs.
fn step_hanging(
    body: &mut PlatformerBody,
    input: &MoveInput,
    cfg: &PhysicsConfig,
    tilemap: &TileMap,
    result: &mut MoveResult,
) {
    let LedgeState::Hanging {
        wall_col,
        wall_row,
        facing,
        hang_pos,
        target,
        ..
    } = body.ledge
    else {
        return;
    };

    if !tilemap.is_solid(wall_col as isize, wall_row as isize) {
        body.ledge = LedgeState::None;
        body.vel = Vec2::ZERO;
    } else if input.move_y < -0.5 {
        body.ledge = LedgeState::None;
        body.ledge_cooldown = LEDGE_RELEASE_COOLDOWN;
    } else if input.move_x * facing < -0.5 && input.jump_just_pressed {
        body.ledge = LedgeState::None;
        body.ledge_cooldown = LEDGE_RELEASE_COOLDOWN;
        body.facing = -facing;
        body.vel = Vec2::new(
            body.facing * cfg.ledge_kick_velocity.x,
            cfg.ledge_kick_velocity.y,
        );
        body.jump_cut_applied = false;
        result.jumped = true;
    } else if input.up_just_pressed || input.jump_just_pressed {
        // The crouched box sweeps straight up and then across to `target`; the
        // union of each leg must be free.
        let half = body.crouch_half;
        let up_half = Vec2::new(half.x, (target.y - hang_pos.y) / 2.0 + half.y);
        let across = Vec2::new((hang_pos.x + target.x) / 2.0, target.y);
        let across_half = Vec2::new((target.x - hang_pos.x).abs() / 2.0 + half.x, half.y);
        if PlatformerBody::is_aabb_clear(tilemap, hang_pos, up_half)
            && PlatformerBody::is_aabb_clear(tilemap, across, across_half)
        {
            body.ledge = LedgeState::Climbing {
                wall_col,
                wall_row,
                start: hang_pos,
                target,
                last_safe_pos: hang_pos,
                elapsed: 0.0,
                duration: cfg.ledge_climb_duration.max(1e-4),
                end_crouched: !PlatformerBody::is_aabb_clear(tilemap, target, body.standing_half),
            };
        }
    }
}

/// Pulls up and steps onto the ledge, letting go when the way closes.
fn step_climbing(body: &mut PlatformerBody, tilemap: &TileMap, dt: f32, result: &mut MoveResult) {
    let LedgeState::Climbing {
        wall_col,
        wall_row,
        start,
        target,
        last_safe_pos,
        elapsed,
        duration,
        ..
    } = body.ledge
    else {
        return;
    };
    let elapsed = elapsed + dt;
    let frac = (elapsed / duration).clamp(0.0, 1.0);
    let top_of_pull = Vec2::new(start.x, target.y);
    let next = if frac >= 1.0 {
        target
    } else if frac <= LEDGE_PULL_SHARE {
        start.lerp(top_of_pull, frac / LEDGE_PULL_SHARE)
    } else {
        top_of_pull.lerp(target, (frac - LEDGE_PULL_SHARE) / (1.0 - LEDGE_PULL_SHARE))
    };
    body.vel = Vec2::ZERO;

    if !tilemap.is_solid(wall_col as isize, wall_row as isize)
        || !PlatformerBody::is_aabb_clear(tilemap, next, body.crouch_half)
    {
        body.pos = last_safe_pos;
        body.ledge = LedgeState::None;
        // There may be no room to stand where the climb stopped.
        body.crouching = !PlatformerBody::is_aabb_clear(tilemap, last_safe_pos, body.standing_half);
        return;
    }
    if frac >= 1.0 {
        body.ledge = LedgeState::None;
        body.grounded = true;
        // Checked now: the ceiling may have changed during the climb.
        body.crouching = !PlatformerBody::is_aabb_clear(tilemap, target, body.standing_half);
        result.climbed_ledge = true;
    } else if let LedgeState::Climbing {
        last_safe_pos,
        elapsed: spent,
        ..
    } = &mut body.ledge
    {
        *last_safe_pos = body.pos;
        *spent = elapsed;
    }
    body.pos = next;
}

/// Components of one simulated body.
type SimulatedBody = (
    &'static mut PlatformerBody,
    &'static mut MoveInput,
    &'static mut MoveResult,
    Option<&'static PhysicsConfigOverride>,
    Option<&'static mut Transform>,
);

/// Runs the fixed substeps due this frame and synchronizes transforms.
/// [`MoveResult`] describes this frame only. Without a [`WorldMap`] nothing
/// moves and button presses are discarded.
///
/// Each substep advances the elevators before the bodies. While there is no
/// [`Elevator`], `moving` is left to the game.
///
/// A playing cutscene pauses the simulation, including the frame it ends on, and
/// drops button presses, so that none of them fires afterwards.
#[allow(clippy::too_many_arguments)]
pub fn step_fixed_simulation(
    time: Res<Time>,
    mut clock: ResMut<PhysicsClock>,
    config: Res<PhysicsConfig>,
    mut moving: ResMut<MovingPlatforms>,
    world_map: Option<Res<WorldMap>>,
    cutscene: Option<Res<CutsceneDirector>>,
    mut bodies: Query<SimulatedBody, Without<Elevator>>,
    mut elevators: Query<(&mut Elevator, Option<&mut Transform>)>,
) {
    for (_, _, mut result, _, _) in &mut bodies {
        *result = MoveResult::default();
    }

    if cutscene.is_some_and(|c| c.is_active() || c.ended_this_frame) {
        for (mut body, mut input, ..) in &mut bodies {
            input.jump_just_pressed = false;
            input.up_just_pressed = false;
            input.roll_just_pressed = false;
            body.pending_jump = false;
            body.pending_up = false;
            body.pending_roll = false;
            body.jump_buffer_timer = 0.0;
        }
        return;
    }

    for (mut body, mut input, ..) in &mut bodies {
        body.pending_jump |= std::mem::take(&mut input.jump_just_pressed);
        body.pending_up |= std::mem::take(&mut input.up_just_pressed);
        body.pending_roll |= std::mem::take(&mut input.roll_just_pressed);
    }

    if let Some(world_map) = &world_map {
        clock.accumulator += time.delta_secs().min(0.1);
        let substeps =
            ((clock.accumulator / clock.fixed_dt).floor() as u32).min(clock.max_substeps);
        let remainder = clock.accumulator - substeps as f32 * clock.fixed_dt;
        // Time beyond the substep cap is dropped instead of piling up.
        clock.accumulator = remainder.min(clock.fixed_dt);

        for substep in 0..substeps {
            if !elevators.is_empty() {
                step_elevators_substep(
                    &world_map.tilemap,
                    &mut moving,
                    &mut elevators,
                    &mut bodies.transmute_lens::<&mut PlatformerBody>().query(),
                    clock.fixed_dt,
                );
            }
            for (mut body, input, mut result, config_override, _) in &mut bodies {
                let cfg = config_override.map_or(&*config, |o| &o.0);
                result.combine(step_body(
                    &mut body,
                    &input,
                    cfg,
                    &world_map.tilemap,
                    &moving,
                    clock.fixed_dt,
                    substep == 0,
                ));
            }
        }
        // Decks exist from the first frame, even before a substep is due.
        if substeps == 0 && !elevators.is_empty() && moving.platforms.is_empty() {
            step_elevators_substep(
                &world_map.tilemap,
                &mut moving,
                &mut elevators,
                &mut bodies.transmute_lens::<&mut PlatformerBody>().query(),
                0.0,
            );
        }
    } else {
        for (mut body, ..) in &mut bodies {
            body.pending_jump = false;
            body.pending_up = false;
            body.pending_roll = false;
        }
    }

    for (body, _, _, _, transform) in &mut bodies {
        if let Some(mut transform) = transform {
            let shown = body.pos + body.visual_offset;
            transform.translation.x = shown.x;
            transform.translation.y = shown.y;
        }
    }
}

/// Damages a destructible cell. Returns `true` when this call destroyed it.
pub fn damage_tile(
    tilemap: &mut TileMap,
    dirty: &mut TileMapDirty,
    col: usize,
    row: usize,
    damage: i32,
) -> bool {
    let TileKind::Destructible { hp, max_hp } = tilemap.get(col as isize, row as isize) else {
        return false;
    };
    let hp = hp.saturating_sub(damage);
    if hp > 0 {
        tilemap.set(col, row, TileKind::Destructible { hp, max_hp });
        return false;
    }
    tilemap.set(col, row, TileKind::Empty);
    dirty
        .destroyed_cells
        .push(UVec2::new(col as u32, row as u32));
    true
}

/// Despawns the collision-synced sprites of destroyed cells.
pub fn sync_tilemap_visuals(
    mut commands: Commands,
    mut dirty: ResMut<TileMapDirty>,
    visuals: Query<(Entity, &MapTileVisual)>,
) {
    if dirty.destroyed_cells.is_empty() {
        return;
    }
    let destroyed: HashSet<UVec2> = dirty.destroyed_cells.drain(..).collect();
    for (entity, visual) in &visuals {
        let cell = UVec2::new(visual.col as u32, visual.row as u32);
        if visual.collision_synced && destroyed.contains(&cell) {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;
    use crate::PlatformerCorePlugin;

    const DT: f32 = 1.0 / 60.0;
    const TS: f32 = 16.0;
    /// Feet height of a body resting on the bottom row of a map.
    const FLOOR: f32 = TS + SKIN;

    /// Builds a grid from rows listed top to bottom: `#` solid, `-` one-way,
    /// `H` ladder, `^` hazard.
    fn grid(rows: &[&str]) -> TileMap {
        let mut map = TileMap::new(rows[0].len(), rows.len(), TS);
        for (row, line) in rows.iter().rev().enumerate() {
            for (col, symbol) in line.chars().enumerate() {
                let kind = match symbol {
                    '#' => TileKind::Solid,
                    '-' => TileKind::OneWay,
                    'H' => TileKind::Ladder,
                    '^' => TileKind::Hazard,
                    _ => TileKind::Empty,
                };
                map.set(col, row, kind);
            }
        }
        map
    }

    fn open_floor() -> TileMap {
        grid(&[
            "....................",
            "....................",
            "....................",
            "....................",
            "....................",
            "####################",
        ])
    }

    fn standing(x: f32, y: f32) -> PlatformerBody {
        PlatformerBody {
            pos: Vec2::new(x, y),
            grounded: true,
            ..default()
        }
    }

    fn hold(move_x: f32, move_y: f32) -> MoveInput {
        MoveInput {
            move_x,
            move_y,
            ..default()
        }
    }

    fn jump(move_y: f32) -> MoveInput {
        MoveInput {
            move_y,
            jump_held: true,
            jump_just_pressed: true,
            ..default()
        }
    }

    fn jump_held() -> MoveInput {
        MoveInput {
            jump_held: true,
            ..default()
        }
    }

    fn roll() -> MoveInput {
        MoveInput {
            roll_just_pressed: true,
            ..default()
        }
    }

    struct Sim {
        body: PlatformerBody,
        cfg: PhysicsConfig,
        map: TileMap,
        moving: MovingPlatforms,
    }

    impl Sim {
        fn new(map: TileMap, body: PlatformerBody) -> Self {
            Self {
                body,
                cfg: PhysicsConfig::default(),
                map,
                moving: MovingPlatforms::default(),
            }
        }

        fn tick(&mut self, input: &MoveInput) -> MoveResult {
            step_body(
                &mut self.body,
                input,
                &self.cfg,
                &self.map,
                &self.moving,
                DT,
                true,
            )
        }

        /// Holds `input` for `ticks` and combines what happened.
        fn run(&mut self, ticks: usize, input: &MoveInput) -> MoveResult {
            let mut total = MoveResult::default();
            for _ in 0..ticks {
                total.combine(self.tick(input));
            }
            total
        }

        /// Moves the only deck by `delta` and simulates one tick.
        fn tick_deck(&mut self, delta: Vec2) -> MoveResult {
            let deck = &mut self.moving.platforms[0];
            deck.delta = delta;
            deck.min_x += delta.x;
            deck.max_x += delta.x;
            deck.prev_top_y = deck.cur_top_y;
            deck.cur_top_y += delta.y;
            self.tick(&MoveInput::default())
        }
    }

    fn assert_near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.01,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn sweeps_stop_short_of_solid_cells_in_every_direction() {
        let map = grid(&["#####", "#...#", "#...#", "#...#", "#####"]);
        let half = Vec2::new(5.5, 7.0);
        let start = Vec2::new(40.0, 40.0);
        for (delta, expected, hits) in [
            (Vec2::new(500.0, 0.0), Vec2::new(58.45, 40.0), (true, false)),
            (
                Vec2::new(-500.0, 0.0),
                Vec2::new(21.55, 40.0),
                (true, false),
            ),
            (Vec2::new(0.0, 500.0), Vec2::new(40.0, 49.95), (false, true)),
            (
                Vec2::new(0.0, -500.0),
                Vec2::new(40.0, 16.05),
                (false, true),
            ),
            (Vec2::new(3.0, -2.0), Vec2::new(43.0, 38.0), (false, false)),
        ] {
            let (pos, hit_x, hit_y) = move_against_tiles(start, half, delta, &map);
            assert!(pos.abs_diff_eq(expected, 0.01), "{delta:?} -> {pos:?}");
            assert_eq!((hit_x, hit_y), hits, "{delta:?}");
            assert!(PlatformerBody::is_aabb_clear(&map, pos, half));
        }
        assert!(!PlatformerBody::is_aabb_clear(
            &map,
            Vec2::new(20.0, 40.0),
            half
        ));
    }

    #[test]
    fn a_fast_fall_does_not_tunnel_through_a_thin_floor() {
        let mut map = TileMap::new(20, 40, 4.0);
        for col in 0..20 {
            map.set(col, 10, TileKind::Solid);
        }
        let mut sim = Sim::new(
            map,
            PlatformerBody {
                pos: Vec2::new(40.0, 100.0),
                vel: Vec2::new(0.0, -900.0),
                ..default()
            },
        );
        sim.cfg.max_fall_speed = 1200.0;
        for _ in 0..10 {
            sim.tick(&MoveInput::default());
            assert!(sim.body.pos.y >= 44.0, "tunneled to {}", sim.body.pos.y);
        }
        assert_near(sim.body.pos.y, 44.0 + SKIN);
        assert!(sim.body.grounded);
        assert_eq!(sim.body.vel.y, 0.0);
    }

    #[test]
    fn identical_input_yields_bit_identical_trajectories() {
        let trajectory = || {
            let mut sim = Sim::new(open_floor(), standing(40.0, FLOOR));
            (0..240)
                .map(|tick| {
                    let mut input = hold(if tick < 120 { 1.0 } else { -0.7 }, 0.0);
                    input.jump_just_pressed = tick % 50 == 10;
                    input.jump_held = tick % 50 < 20;
                    input.roll_just_pressed = tick % 90 == 70;
                    sim.tick(&input);
                    [sim.body.pos, sim.body.vel].map(|v| [v.x.to_bits(), v.y.to_bits()])
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(trajectory(), trajectory());
    }

    #[test]
    fn releasing_jump_cuts_the_rise_once() {
        let mut sim = Sim::new(open_floor(), standing(40.0, FLOOR));
        assert!(sim.tick(&jump(0.0)).jumped);
        let rising = sim.body.vel.y;
        sim.tick(&MoveInput::default());
        assert_near(sim.body.vel.y, rising * 0.48 - 780.0 * DT);
        let cut = sim.body.vel.y;
        sim.tick(&MoveInput::default());
        assert_near(sim.body.vel.y, cut - 780.0 * DT);
    }

    #[test]
    fn coyote_time_allows_a_late_jump_only_briefly() {
        let map = grid(&["..........", "..........", "#####....."]);
        for (late_ticks, expected) in [(3, true), (8, false)] {
            let mut sim = Sim::new(map.clone(), standing(78.0, FLOOR));
            while sim.body.grounded {
                sim.tick(&hold(1.0, 0.0));
            }
            sim.run(late_ticks, &MoveInput::default());
            assert_eq!(sim.tick(&jump(0.0)).jumped, expected, "{late_ticks}");
        }
    }

    #[test]
    fn a_jump_pressed_just_before_landing_is_buffered() {
        let mut sim = Sim::new(
            open_floor(),
            PlatformerBody {
                pos: Vec2::new(40.0, FLOOR + 6.0),
                vel: Vec2::new(0.0, -100.0),
                ..default()
            },
        );
        assert!(!sim.tick(&jump(0.0)).jumped);
        assert!(sim.run(5, &jump_held()).jumped);
    }

    #[test]
    fn one_way_decks_are_passed_from_below_and_dropped_through() {
        let map = grid(&[
            "..........",
            "..........",
            "..........",
            "..........",
            "----------",
            "##########",
        ]);
        let mut sim = Sim::new(map, standing(40.0, FLOOR));
        sim.tick(&jump(0.0));
        let flight = sim.run(60, &jump_held());
        assert!(flight.landed && !flight.hit_x);
        assert_near(sim.body.pos.y, 2.0 * TS + SKIN);

        let drop = sim.tick(&jump(-1.0));
        assert!(!drop.jumped);
        assert!(sim.body.drop_through_timer > 0.0);
        sim.run(30, &MoveInput::default());
        assert_near(sim.body.pos.y, FLOOR);
        assert!(sim.body.grounded);

        // Solid ground cannot be dropped through, so the same buttons jump.
        assert!(sim.tick(&jump(-1.0)).jumped);
    }

    #[test]
    fn moving_platforms_catch_carry_and_release_riders() {
        let mut sim = Sim::new(
            open_floor(),
            PlatformerBody {
                pos: Vec2::new(40.0, 80.0),
                ..default()
            },
        );
        sim.moving.platforms.push(MovingPlatform {
            id: "lift".to_owned(),
            min_x: 16.0,
            max_x: 64.0,
            prev_top_y: 48.0,
            cur_top_y: 48.0,
            delta: Vec2::ZERO,
        });

        // A parked deck catches the fall.
        let fall = sim.run(30, &MoveInput::default());
        assert!(fall.landed);
        assert_eq!(sim.body.on_moving_platform.as_deref(), Some("lift"));
        assert_near(sim.body.pos.y, 48.0 + SKIN);

        // Carried sideways and up, then down faster than the landing tolerance.
        for delta in [Vec2::new(2.0, 3.0), Vec2::new(-1.0, -5.0)] {
            for _ in 0..5 {
                let x = sim.body.pos.x;
                let result = sim.tick_deck(delta);
                assert!(!result.landed, "{delta:?}");
                assert!(sim.body.grounded, "{delta:?}");
                assert_near(sim.body.pos.x, x + delta.x);
                assert_near(sim.body.pos.y, sim.moving.platforms[0].cur_top_y + SKIN);
            }
        }

        sim.tick_deck(Vec2::ZERO);
        assert!(!sim.tick(&jump(-1.0)).jumped);
        sim.run(30, &MoveInput::default());
        assert_eq!(sim.body.on_moving_platform, None);
        assert_near(sim.body.pos.y, FLOOR);
    }

    #[test]
    fn a_rising_platform_scoops_up_a_standing_body() {
        let mut sim = Sim::new(open_floor(), standing(40.0, FLOOR));
        sim.moving.platforms.push(MovingPlatform {
            id: "lift".to_owned(),
            min_x: 16.0,
            max_x: 64.0,
            prev_top_y: 14.0,
            cur_top_y: 14.0,
            delta: Vec2::ZERO,
        });
        for _ in 0..10 {
            sim.tick_deck(Vec2::new(0.0, 2.0));
        }
        assert_eq!(sim.body.on_moving_platform.as_deref(), Some("lift"));
        assert_near(sim.body.pos.y, 34.0 + SKIN);
    }

    fn ladder_map() -> TileMap {
        grid(&[
            "........", "........", "........", "...H....", "...H....", "...H....", "...H....",
            "########",
        ])
    }

    /// Top of the ladder in [`ladder_map`].
    const LADDER_TOP: f32 = 5.0 * TS;

    #[test]
    fn ladders_are_climbed_exited_at_the_top_and_descended() {
        let mut sim = Sim::new(ladder_map(), standing(52.0, FLOOR));
        sim.run(10, &hold(0.0, 1.0));
        assert!(sim.body.on_ladder);
        assert_near(sim.body.pos.x, 56.0);
        assert_eq!(sim.body.vel, Vec2::new(0.0, 85.0));
        let height = sim.body.pos.y;
        sim.run(10, &MoveInput::default());
        assert_eq!(sim.body.pos.y, height, "no gravity on a ladder");

        sim.run(90, &hold(0.0, 1.0));
        assert!(!sim.body.on_ladder);
        assert!(sim.body.grounded);
        assert_near(sim.body.pos.y, LADDER_TOP + SKIN);

        sim.tick(&hold(0.0, -1.0));
        assert!(sim.body.on_ladder);
        let descent = sim.run(90, &hold(0.0, -1.0));
        assert!(descent.landed);
        assert!(!sim.body.on_ladder);
        assert_near(sim.body.pos.y, FLOOR);
    }

    #[test]
    fn jumping_leaves_a_ladder_even_while_up_is_held() {
        let mut sim = Sim::new(ladder_map(), standing(56.0, FLOOR));
        sim.run(10, &hold(0.0, 1.0));
        assert!(sim.tick(&jump(1.0)).jumped);
        for _ in 0..5 {
            assert!(!sim.body.on_ladder);
            assert!(sim.body.vel.y > 0.0);
            let mut input = hold(0.0, 1.0);
            input.jump_held = true;
            sim.tick(&input);
        }
    }

    #[test]
    fn a_one_tile_shaft_is_entered_off_center() {
        let map = grid(&[
            "........", "........", "###H####", "...H....", "...H....", "########",
        ]);
        let mut sim = Sim::new(map, standing(50.0, 4.0 * TS + SKIN));
        sim.run(10, &hold(0.0, -1.0));
        assert!(sim.body.on_ladder);
        assert_near(sim.body.pos.x, 56.0);
        sim.run(60, &hold(0.0, -1.0));
        assert_near(sim.body.pos.y, FLOOR);
        assert!(!sim.body.on_ladder);
    }

    #[test]
    fn down_and_jump_pressed_together_drop_through_a_ladder_top() {
        let mut sim = Sim::new(ladder_map(), standing(56.0, LADDER_TOP + SKIN));
        sim.tick(&jump(-1.0));
        assert!(!sim.body.on_ladder);
        sim.run(60, &MoveInput::default());
        assert_near(sim.body.pos.y, FLOOR);
    }

    #[test]
    fn climbing_off_the_lower_end_of_a_hanging_ladder_falls() {
        let map = grid(&[
            "........", "...H....", "...H....", "........", "........", "########",
        ]);
        let mut sim = Sim::new(
            map,
            PlatformerBody {
                pos: Vec2::new(56.0, 3.0 * TS),
                ..default()
            },
        );
        sim.tick(&hold(0.0, 1.0));
        assert!(sim.body.on_ladder);
        sim.run(60, &hold(0.0, -1.0));
        assert!(!sim.body.on_ladder);
        assert!(sim.body.grounded);
        assert_near(sim.body.pos.y, FLOOR);
    }

    fn tunnel_map() -> TileMap {
        grid(&[
            "....................",
            "....################",
            "....................",
            "####################",
        ])
    }

    #[test]
    fn a_low_tunnel_requires_crouching_and_allows_repeated_rolls() {
        let mut sim = Sim::new(tunnel_map(), standing(40.0, FLOOR));
        assert!(sim.run(30, &hold(1.0, 0.0)).hit_x);
        assert_near(sim.body.pos.x, 64.0 - 5.5 - SKIN);

        sim.run(30, &hold(1.0, -1.0));
        assert!(sim.body.crouching);
        assert_eq!(sim.body.vel.x, 55.0);
        assert!(sim.body.pos.x > 70.0);

        sim.run(10, &MoveInput::default());
        assert!(sim.body.crouching, "no headroom to stand up");
        assert!(!sim.tick(&jump(0.0)).jumped);
        sim.run(10, &MoveInput::default());

        for _ in 0..2 {
            let x = sim.body.pos.x;
            sim.tick(&roll());
            assert!(sim.body.rolling);
            assert_eq!(sim.body.vel.x, 155.0);
            assert_eq!(sim.body.active_half(), sim.body.crouch_half);
            sim.run(30, &MoveInput::default());
            assert!(!sim.body.rolling && sim.body.crouching);
            assert!(sim.body.pos.x > x + 45.0);
        }

        sim.run(200, &hold(-1.0, 0.0));
        assert!(sim.body.pos.x < 58.0);
        assert!(!sim.body.crouching);
        assert_eq!(sim.body.facing, -1.0);
    }

    #[test]
    fn jump_cancels_a_roll_in_the_open() {
        let mut sim = Sim::new(open_floor(), standing(40.0, FLOOR));
        sim.tick(&roll());
        assert!(sim.body.rolling);
        assert!(sim.tick(&jump(0.0)).jumped);
        assert!(!sim.body.rolling && !sim.body.crouching);
    }

    #[test]
    fn hazards_are_reported_without_blocking() {
        let map = grid(&["..........", "..........", "....^.....", "##########"]);
        let mut sim = Sim::new(map, standing(30.0, FLOOR));
        assert!(!sim.tick(&hold(1.0, 0.0)).touched_hazard);
        let walk = sim.run(60, &hold(1.0, 0.0));
        assert!(walk.touched_hazard && !walk.hit_x);
        assert!(sim.body.pos.x > 90.0);
    }

    fn world_map(tilemap: TileMap) -> WorldMap {
        WorldMap {
            tile_size: tilemap.tile_size,
            tilemap,
            rooms: Vec::new(),
            layers: Vec::new(),
            tilesets: Vec::new(),
            entities: Vec::new(),
            triggers: Vec::new(),
            source_dir: PathBuf::new(),
            dependencies: Vec::new(),
        }
    }

    fn app_with(tilemap: TileMap) -> App {
        let mut app = App::new();
        app.add_plugins(PlatformerCorePlugin)
            .insert_resource(world_map(tilemap));
        app
    }

    fn spawn(app: &mut App, body: PlatformerBody) -> Entity {
        app.world_mut()
            .spawn((
                body,
                MoveInput::default(),
                MoveResult::default(),
                Transform::from_xyz(0.0, 0.0, 7.0),
            ))
            .id()
    }

    fn frame(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.update();
    }

    fn get<C: Component + Clone>(app: &App, entity: Entity) -> C {
        app.world().get::<C>(entity).expect("component").clone()
    }

    fn press_jump(app: &mut App, entity: Entity) {
        let mut input = app.world_mut().get_mut::<MoveInput>(entity).expect("input");
        input.jump_just_pressed = true;
        input.jump_held = true;
    }

    #[test]
    fn edges_wait_for_a_substep_and_results_pulse_for_one_frame() {
        let mut app = app_with(open_floor());
        let body = PlatformerBody {
            visual_offset: Vec2::new(1.0, 2.0),
            ..standing(40.0, FLOOR)
        };
        let entity = spawn(&mut app, body);
        press_jump(&mut app, entity);

        for _ in 0..2 {
            frame(&mut app, 1.0 / 144.0);
            assert!(get::<PlatformerBody>(&app, entity).pending_jump);
            assert!(!get::<MoveInput>(&app, entity).jump_just_pressed);
            assert_eq!(get::<MoveResult>(&app, entity), MoveResult::default());
            assert_eq!(
                get::<Transform>(&app, entity).translation,
                Vec3::new(41.0, FLOOR + 2.0, 7.0)
            );
        }

        frame(&mut app, 1.0 / 144.0);
        assert!(get::<MoveResult>(&app, entity).jumped);
        let body = get::<PlatformerBody>(&app, entity);
        assert!(!body.pending_jump);
        assert_eq!(
            get::<Transform>(&app, entity).translation,
            (body.pos + body.visual_offset).extend(7.0)
        );

        frame(&mut app, 1.0 / 144.0);
        assert_eq!(get::<MoveResult>(&app, entity), MoveResult::default());
    }

    #[test]
    fn results_of_all_substeps_of_a_frame_are_combined() {
        let mut app = app_with(open_floor());
        let entity = spawn(&mut app, standing(40.0, FLOOR));
        press_jump(&mut app, entity);
        frame(&mut app, 1.0 / 30.0 + 0.001);
        // Only the first of the two substeps jumps.
        assert!(get::<MoveResult>(&app, entity).jumped);
        assert_near(
            get::<PlatformerBody>(&app, entity).vel.y,
            215.0 - 2.0 * 780.0 * DT,
        );
    }

    #[test]
    fn a_long_frame_runs_a_bounded_number_of_substeps() {
        let mut app = app_with(TileMap::new(4, 4, TS));
        let entity = spawn(&mut app, PlatformerBody::default());
        frame(&mut app, 5.0);
        assert_near(get::<PlatformerBody>(&app, entity).vel.y, -780.0 * 0.1);
        let clock = app.world().resource::<PhysicsClock>();
        assert!(clock.accumulator < clock.fixed_dt);
    }

    #[test]
    fn a_config_override_replaces_the_global_config_for_one_body() {
        let mut app = app_with(open_floor());
        let normal = spawn(&mut app, standing(40.0, FLOOR));
        let slow = spawn(&mut app, standing(40.0, FLOOR));
        app.world_mut()
            .entity_mut(slow)
            .insert(PhysicsConfigOverride(PhysicsConfig {
                run_speed: 30.0,
                ..default()
            }));
        for entity in [normal, slow] {
            app.world_mut()
                .get_mut::<MoveInput>(entity)
                .expect("input")
                .move_x = 1.0;
        }
        for _ in 0..30 {
            frame(&mut app, DT);
        }
        assert_eq!(get::<PlatformerBody>(&app, normal).vel.x, 115.0);
        assert_eq!(get::<PlatformerBody>(&app, slow).vel.x, 30.0);
    }

    #[test]
    fn without_a_map_bodies_hold_still_and_presses_are_discarded() {
        let mut app = App::new();
        app.add_plugins(PlatformerCorePlugin);
        let entity = spawn(&mut app, standing(40.0, FLOOR));
        press_jump(&mut app, entity);
        frame(&mut app, 0.05);
        let body = get::<PlatformerBody>(&app, entity);
        assert_eq!(body.pos, Vec2::new(40.0, FLOOR));
        assert!(!body.pending_jump);
        assert!(!get::<MoveInput>(&app, entity).jump_just_pressed);
        assert_eq!(app.world().resource::<PhysicsClock>().accumulator, 0.0);
        assert_eq!(
            get::<Transform>(&app, entity).translation,
            Vec3::new(40.0, FLOOR, 7.0)
        );
    }

    #[test]
    fn decks_of_the_game_are_kept_while_there_is_no_elevator() {
        let mut app = app_with(open_floor());
        let deck = MovingPlatform {
            id: "raft".into(),
            min_x: 24.0,
            max_x: 56.0,
            prev_top_y: 48.0,
            cur_top_y: 48.0,
            delta: Vec2::ZERO,
        };
        app.world_mut()
            .resource_mut::<MovingPlatforms>()
            .platforms
            .push(deck.clone());
        let entity = spawn(&mut app, standing(40.0, 48.0 + SKIN));
        for _ in 0..3 {
            frame(&mut app, DT);
        }
        let body = get::<PlatformerBody>(&app, entity);
        assert_eq!(body.on_moving_platform.as_deref(), Some("raft"));
        assert_eq!(app.world().resource::<MovingPlatforms>().platforms, [deck]);
    }

    #[test]
    fn destroyed_cells_lose_only_their_collision_synced_sprites() {
        let mut map = TileMap::new(3, 1, TS);
        map.set(0, 0, TileKind::Solid);
        map.set(1, 0, TileKind::Destructible { hp: 3, max_hp: 3 });
        let mut dirty = TileMapDirty::default();

        assert!(!damage_tile(&mut map, &mut dirty, 0, 0, 9), "solid");
        assert!(!damage_tile(&mut map, &mut dirty, 9, 9, 9), "outside");
        assert!(!damage_tile(&mut map, &mut dirty, 1, 0, 1));
        assert_eq!(map.get(1, 0), TileKind::Destructible { hp: 2, max_hp: 3 });
        assert!(damage_tile(&mut map, &mut dirty, 1, 0, 2));
        assert!(!damage_tile(&mut map, &mut dirty, 1, 0, 2), "already gone");
        assert_eq!(map.get(1, 0), TileKind::Empty);
        assert_eq!(dirty.destroyed_cells, [UVec2::new(1, 0)]);

        let mut app = app_with(map);
        app.insert_resource(dirty);
        let mut visual = |col, collision_synced| {
            app.world_mut()
                .spawn(MapTileVisual {
                    col,
                    row: 0,
                    collision_synced,
                })
                .id()
        };
        let destroyed = visual(1, true);
        let background = visual(1, false);
        let neighbor = visual(0, true);
        app.update();

        assert!(app.world().get_entity(destroyed).is_err());
        assert!(app.world().get_entity(background).is_ok());
        assert!(app.world().get_entity(neighbor).is_ok());
        assert!(
            app.world()
                .resource::<TileMapDirty>()
                .destroyed_cells
                .is_empty()
        );
    }

    /// A terrace three tiles above the floor whose left face is at `x = 96`.
    const TERRACE: [&str; 8] = [
        "............",
        "............",
        "............",
        "............",
        "......######",
        "......######",
        "......######",
        "############",
    ];
    const TERRACE_TOP: f32 = 4.0 * TS;
    const HANG: Vec2 = Vec2::new(90.0, 42.0);
    const STAND_ON_TOP: Vec2 = Vec2::new(103.0, TERRACE_TOP);

    /// [`TERRACE`] with extra solid cells.
    fn terrace_with(cells: &[(usize, usize)]) -> TileMap {
        let mut map = grid(&TERRACE);
        for &(col, row) in cells {
            map.set(col, row, TileKind::Solid);
        }
        map
    }

    /// Jumps from the floor and holds the button until the ledge is grabbed.
    fn jump_onto_ledge(sim: &mut Sim) -> bool {
        sim.tick(&jump(0.0));
        (0..30).any(|_| sim.tick(&jump_held()).grabbed_ledge)
    }

    fn hanging_on(map: TileMap) -> Sim {
        let mut sim = Sim::new(map, standing(88.0, FLOOR));
        assert!(jump_onto_ledge(&mut sim), "no grab at {:?}", sim.body.pos);
        sim
    }

    fn press_up() -> MoveInput {
        MoveInput {
            move_y: 1.0,
            up_just_pressed: true,
            ..default()
        }
    }

    /// Starts the climb and advances it by `ticks`.
    fn climbing_on(map: TileMap, ticks: usize) -> Sim {
        let mut sim = hanging_on(map);
        sim.tick(&press_up());
        sim.run(ticks, &MoveInput::default());
        assert!(matches!(sim.body.ledge, LedgeState::Climbing { .. }));
        sim
    }

    fn assert_clear(sim: &Sim) {
        let body = &sim.body;
        assert!(
            PlatformerBody::is_aabb_clear(&sim.map, body.pos, body.active_half()),
            "embedded at {:?}",
            body.pos
        );
    }

    #[test]
    fn ledge_three_tiles_up_is_grabbed_climbed_and_stood_on() {
        let mut sim = hanging_on(grid(&TERRACE));
        assert_eq!(
            sim.body.ledge,
            LedgeState::Hanging {
                wall_col: 6,
                wall_row: 3,
                facing: 1.0,
                corner: Vec2::new(96.0, TERRACE_TOP),
                hang_pos: HANG,
                target: STAND_ON_TOP,
            }
        );
        sim.run(30, &MoveInput::default());
        assert_eq!((sim.body.pos, sim.body.vel), (HANG, Vec2::ZERO));
        assert_eq!(sim.body.active_half(), sim.body.standing_half);

        // A press latched between substeps starts the climb.
        sim.body.pending_up = true;
        assert!(!sim.tick(&MoveInput::default()).climbed_ledge);
        assert_eq!(sim.body.active_half(), sim.body.crouch_half);
        let mut climbed = false;
        for _ in 0..30 {
            climbed |= sim.tick(&MoveInput::default()).climbed_ledge;
            if climbed {
                break;
            }
            // Up the face first, then onto the terrace.
            assert!(sim.body.pos.x == HANG.x || sim.body.pos.y == TERRACE_TOP);
            assert_clear(&sim);
        }
        assert!(climbed);
        assert_eq!(sim.body.ledge, LedgeState::None);
        assert_eq!(sim.body.pos, STAND_ON_TOP);
        assert!(sim.body.grounded && !sim.body.crouching);

        for _ in 0..10 {
            let result = sim.tick(&MoveInput::default());
            assert!(sim.body.grounded && !result.landed);
            assert_near(sim.body.pos.y, TERRACE_TOP + SKIN);
        }
    }

    #[test]
    fn ledge_hang_is_refused_when_it_would_clip_the_floor() {
        // A long reach lets a hop beside a one-tile step see its corner.
        let grabs = |rows: &[&str]| {
            let mut sim = Sim::new(
                grid(rows),
                PlatformerBody {
                    pos: Vec2::new(88.0, 20.0),
                    ..default()
                },
            );
            sim.cfg.ledge_reach_below = 14.0;
            sim.tick(&MoveInput::default()).grabbed_ledge
        };
        assert!(!grabs(&["............", "......######", "############"]));
        // The same corner over a pit leaves room to hang.
        assert!(grabs(&["............", "......######", "#####.######"]));
    }

    #[test]
    fn ledge_grabs_are_refused_without_headroom_input_or_permission() {
        assert!(jump_onto_ledge(&mut Sim::new(
            grid(&TERRACE),
            standing(88.0, FLOOR)
        )));
        // A cell above the corner, and an overhang beside it.
        for blocked in [(6, 4), (5, 4)] {
            let mut sim = Sim::new(terrace_with(&[blocked]), standing(88.0, FLOOR));
            assert!(!jump_onto_ledge(&mut sim), "{blocked:?}");
        }

        let mut disabled = Sim::new(grid(&TERRACE), standing(88.0, FLOOR));
        disabled.cfg.ledge_grab_enabled = false;
        assert!(!jump_onto_ledge(&mut disabled));
        assert_eq!(disabled.body.ledge, LedgeState::None);

        let mut holding_down = Sim::new(grid(&TERRACE), standing(88.0, FLOOR));
        holding_down.tick(&jump(0.0));
        let mut input = hold(0.0, -1.0);
        input.jump_held = true;
        assert!(!holding_down.run(30, &input).grabbed_ledge);
    }

    #[test]
    fn ledge_climb_is_refused_when_the_swept_path_is_blocked() {
        // A cell appearing over the climber, then one over the terrace.
        for blocked in [(5, 4), (6, 4)] {
            let mut sim = hanging_on(grid(&TERRACE));
            sim.map.set(blocked.0, blocked.1, TileKind::Solid);
            sim.tick(&press_up());
            assert!(
                matches!(sim.body.ledge, LedgeState::Hanging { .. }),
                "{blocked:?}"
            );
            assert_eq!(sim.body.pos, HANG);
        }

        // Both ends of a long pull-up are clear, the middle is not.
        let mut sim = Sim::new(terrace_with(&[(7, 4)]), standing(88.0, FLOOR));
        sim.cfg.ledge_target_inset_x = 39.0;
        assert!(jump_onto_ledge(&mut sim));
        sim.tick(&press_up());
        assert!(matches!(sim.body.ledge, LedgeState::Hanging { .. }));
    }

    #[test]
    fn ledge_climb_under_a_one_tile_gap_ends_crouched() {
        let mut sim = climbing_on(grid(&TERRACE), 3);
        sim.map.set(6, 5, TileKind::Solid);
        assert!(sim.run(30, &MoveInput::default()).climbed_ledge);
        assert!(sim.body.crouching && sim.body.grounded);
        assert_near(sim.body.pos.x, STAND_ON_TOP.x);
        assert_clear(&sim);
    }

    #[test]
    fn ledge_climb_aborts_to_the_last_safe_position_when_the_gap_closes() {
        // Closed over the terrace and, separately, over the climber.
        for blocked in [(6, 4), (5, 4)] {
            let mut sim = climbing_on(grid(&TERRACE), 3);
            sim.map.set(blocked.0, blocked.1, TileKind::Solid);
            let mut aborted = false;
            for _ in 0..30 {
                let LedgeState::Climbing { last_safe_pos, .. } = sim.body.ledge else {
                    break;
                };
                assert!(!sim.tick(&MoveInput::default()).climbed_ledge);
                if sim.body.ledge == LedgeState::None {
                    assert_eq!((sim.body.pos, sim.body.vel), (last_safe_pos, Vec2::ZERO));
                    aborted = true;
                }
            }
            assert!(aborted, "{blocked:?}");
            assert_clear(&sim);
        }
    }

    #[test]
    fn ledge_kick_off_takes_priority_over_climbing() {
        let mut sim = hanging_on(grid(&TERRACE));
        let result = sim.tick(&MoveInput {
            move_x: -1.0,
            up_just_pressed: true,
            jump_held: true,
            jump_just_pressed: true,
            ..default()
        });
        assert!(result.jumped);
        assert_eq!(sim.body.ledge, LedgeState::None);
        assert_eq!(sim.body.facing, -1.0);
        assert_eq!(sim.body.vel, Vec2::new(-120.0, 210.0));
        assert_eq!(sim.body.ledge_cooldown, 0.22);

        // Without the away direction the same button climbs.
        let mut sim = hanging_on(grid(&TERRACE));
        assert!(!sim.tick(&jump(0.0)).jumped);
        assert!(matches!(sim.body.ledge, LedgeState::Climbing { .. }));
    }

    #[test]
    fn ledge_drop_does_not_grab_again_right_away() {
        let mut sim = hanging_on(grid(&TERRACE));
        sim.tick(&hold(0.0, -1.0));
        assert_eq!(sim.body.ledge, LedgeState::None);
        assert_eq!(sim.body.ledge_cooldown, 0.22);
        let fall = sim.run(60, &MoveInput::default());
        assert!(fall.landed && !fall.grabbed_ledge);
        assert_near(sim.body.pos.y, FLOOR);
    }

    #[test]
    fn ledge_is_released_when_its_support_is_destroyed() {
        let hanging = hanging_on(grid(&TERRACE));
        let climbing = climbing_on(grid(&TERRACE), 8);
        for mut sim in [hanging, climbing] {
            // The whole face, so that no lower corner is caught on the way down.
            for row in 1..4 {
                sim.map.set(6, row, TileKind::Empty);
            }
            sim.tick(&MoveInput::default());
            assert_eq!(sim.body.ledge, LedgeState::None);
            assert_eq!(sim.body.vel, Vec2::ZERO);
            assert!(sim.run(60, &MoveInput::default()).landed);
            assert_near(sim.body.pos.y, FLOOR);
        }
    }

    #[test]
    fn ledge_abort_under_a_high_overhang_leaves_the_body_crouched() {
        // The overhang clears the hang and the climb but not a body standing
        // halfway up.
        let mut sim = climbing_on(terrace_with(&[(5, 5)]), 8);
        sim.map.set(6, 3, TileKind::Empty);
        sim.tick(&MoveInput::default());
        assert_eq!(sim.body.ledge, LedgeState::None);
        assert!(sim.body.crouching);
        assert_clear(&sim);
    }

    #[test]
    fn ledge_grabs_mirror_when_facing_left() {
        let map = grid(&[
            "............",
            "............",
            "............",
            "............",
            "######......",
            "######......",
            "######......",
            "############",
        ]);
        let mut sim = Sim::new(
            map,
            PlatformerBody {
                facing: -1.0,
                ..standing(104.0, FLOOR)
            },
        );
        assert!(jump_onto_ledge(&mut sim));
        assert_eq!(sim.body.pos, Vec2::new(102.0, 42.0));
        sim.tick(&press_up());
        assert!(sim.run(30, &MoveInput::default()).climbed_ledge);
        assert!(sim.body.grounded);
        assert_near(sim.body.pos.x, 89.0);
        assert_near(sim.body.pos.y, TERRACE_TOP + SKIN);
    }
}
