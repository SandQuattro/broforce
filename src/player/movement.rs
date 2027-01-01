//! Player animation frame selection, knife wall-climb kinematics, horizontal
//! friction/acceleration, and terrain raycasting helpers.

use bevy::prelude::*;

use crate::assets::bro_defs::BroDef;
use crate::footsteps::Move;
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{
    OneWayPlatform, TerrainGrid, land_on_one_way_platforms, overlapping_cells, standing_on_solid,
};
use crate::vfx::{VfxEvent, foot_dust, run_dust};

use super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, GROUND_FRICTION, KNIFE_RESET_CLIMB, Player, RUN_ACCEL,
    RUN_FRAME_RATE, RUN_REVERSE_ACCEL, TERRAIN_HALF, WALL_CLIMB_BOOST, WALL_CLIMB_BOOST_RATE,
    WALL_CLIMB_FRAME_RATE, WALL_CLIMB_HOLD_RATE, WALL_GRIP_MIN_HEIGHT,
};

/// `TestVanDammeAnim.RollOnLand`: 13 cells at the run rate.
const ROLL_FRAMES: i32 = 13;
/// Fall speed that turns a landing into a roll (`CanDoRollOnLand`).
pub(super) const ROLL_MIN_FALL: f32 = 350.0;
/// `TestVanDammeAnim.Land`: the enemies hear a faster fall.
pub(super) const LOUD_LANDING: f32 = 150.0;
/// Ground friction of a roll without a held direction (`RunGroundFriction`).
const ROLL_FRICTION: f32 = 5.0;
/// `chimneyFlipFrames` and its rate, `AnimateChimneyFlip`.
const FLIP_FRAMES: i32 = 11;
const FLIP_FRAME_RATE: f32 = 0.033;
/// The flip carries the bro while more frames than this are left.
const FLIP_DRIVEN_FRAMES: i32 = 5;
const FLIP_SPEED: f32 = 100.0;
/// `minDashTapTime`: longest pause between the two taps of a dash.
const DASH_TAP_TIME: f32 = 0.33;
/// `dashSpeedM`.
pub(super) const DASH_SPEED: f32 = 1.33;
/// `BroBase.maxCardioDuration`, `BecomeExhausted`, `GetSpeed`.
const MAX_CARDIO: f32 = 2.5;
const EXHAUSTED_TIME: f32 = 2.3;
const EXHAUSTED_SPEED: f32 = 0.75;
const SWEAT_INTERVAL: f32 = 0.0667;
/// Feet to ceiling contact of the port's collision box.
const HEAD_HEIGHT: f32 = TERRAIN_HALF.y * 2.0;

pub(super) fn frame_rect(col: usize, row: usize) -> Rect {
    Rect::new(
        col as f32 * BODY_SIZE,
        row as f32 * BODY_SIZE,
        (col + 1) as f32 * BODY_SIZE,
        (row + 1) as f32 * BODY_SIZE,
    )
}

/// `TestVanDammeAnim.AnimateWallDrag` knifing frames (row 2): hand even uses
/// cols 12..16, odd uses 22..26; while rising fast (`yI > 100`) the frame is
/// clamped to 0..1 (`set_frame(1)`).
pub(super) fn wall_drag_frame(frame: i32, knife_hand: i32, vel_y: f32) -> (usize, usize) {
    let f = frame.max(0);
    let base = if knife_hand.rem_euclid(2) == 0 {
        12
    } else {
        22
    };
    if vel_y > 100.0 {
        (base + f.min(1) as usize, 2)
    } else {
        (base + f.min(4) as usize, 2)
    }
}

/// Frame of a hero who pulls himself up on the knife (`AnimateWallAnticipation`).
pub(super) const WALL_PULL_FRAME: i32 = -2;

/// `TestVanDammeAnim.AnimateWallClimb` knifing frames (row 2):
/// frames 0..8 -> cols 12..16 / 22..26; frames >= 8 stretch the arm upward
/// through cols 16..21 / 26..31 as the unit rises from the last stab.
pub(super) fn wall_climb_frame(
    frame: i32,
    knife_hand: i32,
    climbed_since_stab: f32,
) -> (usize, usize) {
    let even = knife_hand.rem_euclid(2) == 0;
    if frame < 8 && frame != WALL_PULL_FRAME {
        let base = if even { 12 } else { 22 };
        (base + frame.clamp(0, 4) as usize, 2)
    } else {
        let step = if frame == WALL_PULL_FRAME { 3.0 } else { 2.0 };
        let reach = (climbed_since_stab / step).clamp(0.0, 5.0) as usize;
        let base = if even { 16 } else { 26 };
        (base + reach, 2)
    }
}

/// Body frame `(column, row)` in `RAMBO_anim` for the current action/velocity.
///
/// Row 0 col 0 is the single standing idle frame (`AnimateActualIdleFrames` uses
/// `frame % 1`, whereas col 1 is a jump/stride pose); row 0 col 6 is the single
/// crouching idle frame (`AnimateActualIdleDuckingFrames` uses `6 + frame % 1`).
#[cfg(test)]
pub(super) fn body_frame(action: Action, frame: i32, vel: Vec2) -> (usize, usize) {
    body_frame_with_flags(action, frame, vel, true)
}

pub(super) fn body_frame_with_flags(
    action: Action,
    frame: i32,
    vel: Vec2,
    use_new_ducking_frames: bool,
) -> (usize, usize) {
    let f = frame.max(0);
    match action {
        Action::Idle => (0, 0),
        Action::Run => ((f % 8) as usize, 1),
        Action::Sprint => ((f % 8) as usize, 3),
        Action::DuckIdle => (6, 0),
        Action::DuckRun => {
            if use_new_ducking_frames {
                (8 + (f % 8) as usize, 1)
            } else {
                (6 + (f % 4) as usize, 0)
            }
        }
        Action::Ladder => {
            if vel.y < 0.0 {
                (8 + (f % 3) as usize, 5)
            } else {
                ((f % 8) as usize, 5)
            }
        }
        Action::WallDrag => wall_drag_frame(f, 0, 0.0),
        Action::WallClimb => wall_climb_frame(f, 0, 0.0),
        Action::Air => {
            // Rambo has `useNewFrames = 1`: rising uses frames 0..2 (moving)
            // or 6..8 (static); falling/near-peak uses 3..5 or 9..11.
            if vel.y > 20.0 {
                if vel.x.abs() > 50.0 {
                    ((f % 3) as usize, 2)
                } else {
                    (6 + (f % 3) as usize, 2)
                }
            } else if vel.x.abs() > 50.0 {
                (3 + (f % 3) as usize, 2)
            } else {
                (9 + (f % 3) as usize, 2)
            }
        }
    }
}

/// State updates from `TestVanDammeAnim.AnimateWallClimb` (new knife frames):
/// frame 8 launches a 190 px/s upward stab and records the stab height;
/// frame 1 holds the wind-up while rising fast; once the unit has climbed
/// 12 px past the last stab, the animation resets and the other hand takes over.
pub(super) fn animate_knife_wall_climb(player: &mut Player, y: f32, stab_height: f32) {
    if player.frame == 8 {
        player.vel.y = WALL_CLIMB_BOOST;
        player.frame_rate = WALL_CLIMB_BOOST_RATE;
        player.last_knife_stab_y = y + stab_height;
    }
    if player.frame < 8 {
        if player.frame == 1 {
            player.frame_rate = WALL_CLIMB_HOLD_RATE;
            if player.vel.y > 16.0 {
                player.frame -= 1;
            } else {
                player.frame_rate = WALL_CLIMB_FRAME_RATE;
            }
        }
    } else {
        let climbed = y + stab_height - player.last_knife_stab_y;
        if climbed > KNIFE_RESET_CLIMB {
            player.frame = -1;
            player.knife_hand += 1;
        }
    }
}

pub(super) fn apply_ground_friction(vel_x: f32, t: f32) -> f32 {
    vel_x * (1.0 - GROUND_FRICTION * t).max(0.0)
}

pub(super) fn accel_right(vel_x: f32, max_speed: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x < 25.0 {
        x = 25.0;
    }
    x += RUN_ACCEL * t;
    if x > max_speed {
        x = max_speed;
    } else if x < 50.0 {
        x += RUN_REVERSE_ACCEL * t;
        x = x.min(max_speed);
    }
    x
}

pub(super) fn accel_left(vel_x: f32, max_speed: f32, t: f32) -> f32 {
    -accel_right(-vel_x, max_speed, t)
}

/// Speed of a bro who runs towards `dir` (`AddSpeedLeft`, `AddSpeedRight`): a
/// dash raises the limit and doubles the acceleration, exhaustion lowers the
/// limit (`BroBase.GetSpeed`).
pub(super) fn run_towards(
    player: &Player,
    buffs: Option<&ActiveSpecialBuffs>,
    dir: f32,
    speed: f32,
    t: f32,
) -> f32 {
    let mut x = player.vel.x * dir.signum();
    let mut limit = speed;
    if let Some(sprint) = buffs.map(|b| &b.sprint) {
        if sprint.exhausted > 0.0 {
            limit *= EXHAUSTED_SPEED;
        }
        if sprint.active && !player.ducking {
            limit *= DASH_SPEED;
            x = x.max(25.0) + RUN_ACCEL * t;
        }
    }
    accel_right(x, limit, t) * dir.signum()
}

/// `SetGunPosition(x, y)` offsets applied by the original animation states:
/// ducking uses (2, -1); jumping uses (0, 0) rising, (0, 2) fast fall and
/// (0, 1) neutral air; a dash uses (1, 0); idle/run/wall/ladder use (0, 0).
pub(super) fn gun_offset(action: Action, vel_y: f32) -> Vec2 {
    match action {
        Action::DuckIdle | Action::DuckRun => Vec2::new(2.0, -1.0),
        Action::Sprint => Vec2::X,
        Action::Air => {
            if vel_y > 20.0 {
                Vec2::ZERO
            } else if vel_y < -55.0 {
                Vec2::new(0.0, 2.0)
            } else {
                Vec2::new(0.0, 1.0)
            }
        }
        _ => Vec2::ZERO,
    }
}

/// Landing roll, chimney flip, and wall grip shared by every bro
/// (`TestVanDammeAnim.rollingFrames`, `chimneyFlip`, `chimneyFlipFrames`).
#[derive(Debug, Default)]
pub struct Acrobatics {
    /// Time left without sliding down the wall (`wallDragTime`).
    pub wall_hold: f32,
    /// The knife climb goes on: only its start resets the animation.
    pub wall_climbing: bool,
    /// Jump kicked the hero off a wall in this frame (`Jump(wallJump: true)`).
    pub wall_jumped: bool,
    /// Time until a rising hero may jump off the same wall again.
    pub wall_jump_wait: f32,
    /// Time since the hero came down (`lastLandTime`).
    pub landed_ago: f32,
    pub roll_frames: i32,
    pub flipping: bool,
    pub flip_frames: i32,
    flip_dir: f32,
    counter: f32,
}

impl Acrobatics {
    /// `TestVanDammeAnim.RollOnLand`.
    pub(super) fn start_roll(&mut self) {
        self.roll_frames = ROLL_FRAMES;
        self.counter = 0.0;
    }

    pub(super) fn stop_roll(&mut self) {
        self.roll_frames = 0;
    }

    /// Speed of a roll without a held direction: it slides on and stops at an
    /// edge (`RunGroundFriction`, `DontSlipOverEdges`).
    pub(super) fn slide(
        &mut self,
        grid: &TerrainGrid,
        feet: Vec2,
        facing: f32,
        vel_x: f32,
        t: f32,
    ) -> f32 {
        let (col, row) = (cell_of(feet.x + facing * 4.0), cell_of(feet.y - 1.0));
        if grid.is_solid(col, row) || grid.is_ladder(col, row) {
            vel_x * (1.0 - ROLL_FRICTION * t).max(0.0)
        } else {
            self.stop_roll();
            0.0
        }
    }

    /// Counts the frames of the active move (`IncreaseFrame`). True when a roll is halfway
    /// through and he groans.
    pub(super) fn tick(&mut self, t: f32) -> bool {
        const GROAN: i32 = 7;
        if !self.flipping && self.roll_frames == 0 {
            return false;
        }
        let rate = if self.flipping {
            FLIP_FRAME_RATE
        } else {
            RUN_FRAME_RATE
        };
        self.counter += t;
        if self.counter <= rate {
            return false;
        }
        self.counter -= rate;
        if !self.flipping {
            self.roll_frames -= 1;
            return self.roll_frames == GROAN;
        }
        if self.flip_frames > 0 {
            self.flip_frames -= 1;
        } else {
            self.flipping = false;
        }
        false
    }

    /// Body cell of the active move, or `None` for the ordinary frames
    /// (`AnimateRolling`, `AnimateChimneyFlip`).
    pub(crate) fn body_cell(&self, player: &Player) -> Option<(usize, usize)> {
        if player.on_ladder {
            None
        } else if player.grounded {
            (self.roll_frames > 0).then(|| (19 + (ROLL_FRAMES - self.roll_frames) as usize, 1))
        } else {
            self.flipping
                .then(|| (11 + (FLIP_FRAMES - self.flip_frames) as usize, 6))
        }
    }

    /// Swings a rising bro round the edge of a ceiling while Up or Jump is held
    /// (`TestVanDammeAnim.ConstrainToCeiling`). `step_y` is the vertical motion
    /// of this frame. Returns `true` while the flip drives the bro, so a ceiling
    /// hit must not stop it.
    pub(super) fn step_flip(
        &mut self,
        grid: &TerrainGrid,
        player: &mut Player,
        pos: Vec2,
        input: &PlayerInput,
        step_y: f32,
        t: f32,
    ) -> bool {
        // The original probes 4 px aside; the port collides with a 5 px half width.
        const PROBE_X: f32 = TERRAIN_HALF.x - 0.1;
        let under_ceiling =
            |dx: f32| solid_above(grid, pos + Vec2::new(dx, 1.0), HEAD_HEIGHT - 1.0 + step_y);
        let up = input.move_y > 0.0 || input.jump_held;
        let rising = player.vel.y >= 0.0 || player.wall_dir != 0;
        let trailing = -player.facing * PROBE_X;
        let turning_back = input.move_x * player.facing < 0.0;
        if rising && up && !turning_back && under_ceiling(trailing) {
            if self.flipping {
                player.jump_hold = 0.03;
            } else if let Some(dir) = flip_direction(grid, pos, player.facing, input.move_x, step_y)
            {
                self.flipping = true;
                self.flip_frames = FLIP_FRAMES;
                self.flip_dir = dir;
                self.counter = 0.0;
                player.jump_hold = 0.05;
            }
            if self.flipping {
                player.vel = Vec2::new(self.flip_dir * FLIP_SPEED, FLIP_SPEED);
                return true;
            }
        }
        if !self.flipping || self.flip_frames <= FLIP_DRIVEN_FRAMES {
            return false;
        }
        if up {
            player.vel = Vec2::new(self.flip_dir * FLIP_SPEED, FLIP_SPEED);
            player.jump_hold = t + 0.001;
        } else if !(rising && (under_ceiling(PROBE_X) || under_ceiling(-PROBE_X))) {
            player.vel.x = self.flip_dir * FLIP_SPEED;
        }
        up
    }
}

/// Dash that every bro has (`StartDashing`, `CheckDashing`, `BroBase.Update`).
#[derive(Debug, Default)]
pub struct Sprint {
    pub active: bool,
    /// Asked for in the air: the next landing starts it (`delayedDashing`).
    delayed: bool,
    /// Time in which one more press of left or right starts a dash.
    tap_window: [f32; 2],
    dir_held: [bool; 2],
    button_held: bool,
    /// `cardioTime` and `exhaustedTime`.
    cardio: f32,
    exhausted: f32,
    sweat_counter: f32,
}

impl Sprint {
    /// The dash button goes down (`!wasdashButton`).
    pub(super) fn button_pressed(&self, input: &PlayerInput) -> bool {
        self.wants_dash(input) && !self.button_held
    }

    /// `BroBase.GetSprintValue`: a tired bro ignores the button.
    fn wants_dash(&self, input: &PlayerInput) -> bool {
        input.dash_held && self.exhausted <= 0.0
    }

    /// Reads the button and the taps (`CheckDashing`, `CalculateMovement`).
    /// Returns `true` when a dash starts.
    pub(super) fn steer(
        &mut self,
        player: &Player,
        input: &PlayerInput,
        hanging: bool,
        t: f32,
    ) -> bool {
        let airborne = !player.grounded && !player.on_ladder && !hanging;
        let [left, right] = [input.move_x < 0.0, input.move_x > 0.0];
        let mut starts = false;

        let button = self.wants_dash(input);
        if button && !self.active && (left || right) {
            starts |= self.start(airborne);
        } else if !button && self.button_held {
            self.active = false;
        }
        self.button_held = button;
        if player.grounded && !left && !right {
            self.active = false;
        }
        for (side, held) in [left, right].into_iter().enumerate() {
            self.tap_window[side] = (self.tap_window[side] - t).max(0.0);
            if held && !self.dir_held[side] {
                if !self.active && self.tap_window[side] > 0.0 {
                    starts |= self.start(airborne);
                }
                self.tap_window[side] = DASH_TAP_TIME;
            }
        }
        // The original checks only right here; in the air a dash to the left
        // outlives its key.
        if self.dir_held[1] && !right {
            self.active = false;
        }
        self.dir_held = [left, right];
        starts
    }

    fn start(&mut self, airborne: bool) -> bool {
        self.delayed = airborne;
        self.active |= !airborne;
        !airborne
    }

    /// A landing with a held direction starts the delayed dash or renews the
    /// current one (`TestVanDammeAnim.Land`). Returns `true` for a new puff.
    pub(super) fn land(&mut self) -> bool {
        (self.delayed || (self.active && self.tap_window == [0.0; 2])) && self.start(false)
    }

    pub(crate) fn is_exhausted(&self) -> bool {
        self.exhausted > 0.0
    }

    /// Breath of the bro. Returns `true` when he loses a drop of sweat.
    pub(super) fn tire(&mut self, grounded: bool, tireless: bool, t: f32) -> bool {
        if self.exhausted > 0.0 {
            self.active = false;
            self.exhausted -= t;
            self.sweat_counter += t;
            if self.sweat_counter >= SWEAT_INTERVAL {
                self.sweat_counter -= SWEAT_INTERVAL;
                return true;
            }
        } else if self.active {
            self.cardio += t;
            if self.cardio > MAX_CARDIO && grounded && !tireless {
                self.active = false;
                self.exhausted = EXHAUSTED_TIME;
                self.cardio = 0.0;
            }
        } else {
            self.cardio = (self.cardio - t).clamp(0.0, 3.0);
        }
        false
    }
}

/// Whether a foot meets the ground in the frame that has just been drawn: on every
/// fourth one (`AnimateActualNewRunningFrames`, `AnimateActualDuckingRunning`). Any other
/// cell, such as a melee or a roll, is not a stride.
fn is_stride(player: &Player, def: &BroDef, cell: (usize, usize)) -> bool {
    let new_ducking = def.use_new_ducking_frames;
    if !matches!(
        player.action,
        Action::Run | Action::Sprint | Action::DuckRun
    ) {
        return false;
    }
    let every = if player.action == Action::DuckRun && !new_ducking {
        2
    } else {
        4
    };
    let stride = body_frame_with_flags(player.action, player.frame, player.vel, new_ducking);
    cell == stride && player.frame % every == 0
}

/// Whether he slides down a wall on his knife (`AnimateWallDrag`).
fn is_dragged(player: &Player, cell: (usize, usize)) -> bool {
    player.action == Action::WallDrag
        && player.vel.y <= 100.0
        && cell == wall_drag_frame(player.frame, player.knife_hand, player.vel.y)
}

/// Dust of the frame that has just been drawn: strides raise it, and the knife scrapes it
/// off a wall.
pub(super) fn stride_dust(
    player: &Player,
    def: &BroDef,
    feet: Vec2,
    cell: (usize, usize),
) -> Option<VfxEvent> {
    if is_stride(player, def, cell) {
        return Some(run_dust(feet, player.facing, false));
    }
    let scraped = feet + Vec2::new(player.facing * 6.0, 16.0);
    is_dragged(player, cell).then(|| foot_dust(scraped, Vec2::Y, false))
}

/// What one hears of the frame that has just been drawn. `holds_way`: a direction key is
/// down.
pub(super) fn stride(
    player: &Player,
    def: &BroDef,
    cell: (usize, usize),
    holds_way: bool,
) -> Option<Move> {
    let climbs = player.action == Action::WallClimb && cell.1 == 2;
    match player.frame {
        _ if is_stride(player, def, cell) => Some(Move::Step),
        2 if climbs || is_dragged(player, cell) => Some(Move::Stab),
        8 if climbs => Some(Move::Climb),
        frame if player.action == Action::Ladder => {
            (holds_way && cell == (0, 0) && frame % 4 == 0).then_some(Move::Rung)
        }
        _ => None,
    }
}

/// Side on which a bro below a ceiling can swing up, or `None` when the block
/// above has no free edge there.
fn flip_direction(
    grid: &TerrainGrid,
    pos: Vec2,
    facing: f32,
    move_x: f32,
    step_y: f32,
) -> Option<f32> {
    // `IsNearbyLadder`: a 4 px probe in front of the feet.
    let near_ladder = |dist: f32| {
        let c = pos + Vec2::new(facing * dist, 2.0);
        let (x0, x1, y0, y1) = overlapping_cells(c - 4.0, c + 4.0);
        (x0..=x1).any(|x| (y0..=y1).any(|y| grid.is_ladder(x, y)))
    };
    if move_x == 0.0 {
        return [1.0, -1.0].into_iter().find(|dir| {
            !solid_above(
                grid,
                pos + Vec2::new(dir * 5.0, 1.0),
                HEAD_HEIGHT + TILE + step_y,
            ) && !near_ladder(5.0)
        });
    }
    let dir = move_x.signum();
    let brow = pos + Vec2::new(0.0, HEAD_HEIGHT - 6.0);
    let row = cell_of(brow.y);
    let (from, to) = (cell_of(pos.x - dir * 4.0), cell_of(pos.x + dir * 12.0));
    let wall_ahead = (from.min(to)..=from.max(to)).any(|col| grid.is_solid(col, row));
    let ceiling_ahead = solid_above(grid, brow + Vec2::new(dir * 12.0, 0.0), 10.0 + step_y);
    (!wall_ahead && !ceiling_ahead && !near_ladder(10.0)).then_some(dir)
}

/// Whether a solid cell starts less than `dist` above `from`. The cell that
/// contains `from` does not count, as in `Physics.Raycast`.
pub(super) fn solid_above(grid: &TerrainGrid, from: Vec2, dist: f32) -> bool {
    let col = cell_of(from.x);
    let top = from.y + dist;
    (cell_of(from.y) + 1..)
        .take_while(|&row| row as f32 * TILE - TILE * 0.5 < top)
        .any(|row| grid.is_solid(col, row))
}

/// Whether a pressed Jump is a wall jump (`CalculateMovement`): on the wall,
/// away from a wall that is close enough to touch (`canTouchLeftWalls`), or into
/// a wall that goes on overhead.
pub(super) fn can_wall_jump(
    grid: &TerrainGrid,
    player: &Player,
    feet: Vec2,
    input: &PlayerInput,
    rested: bool,
) -> bool {
    const TOUCH: f32 = 4.0;
    const TOE_HEIGHT: f32 = 4.0;
    const WAIST_HEIGHT: f32 = 10.0;
    const HANG_MAX_RISE: f32 = 25.0;
    const OVERHEAD_FROM: Vec2 = Vec2::new(8.0, 10.0);
    const OVERHEAD_REACH: f32 = 15.0;

    let dir = input.move_x;
    if dir == 0.0 {
        return false;
    }
    let behind = feet.x - dir * (TERRAIN_HALF.x + TOUCH);
    let touches_behind = [TOE_HEIGHT, WAIST_HEIGHT]
        .iter()
        .any(|height| grid.is_solid(cell_of(behind), cell_of(feet.y + height)));
    (player.wall_dir != 0 && player.vel.y < HANG_MAX_RISE)
        || (input.jump_just_pressed && touches_behind)
        || (rested
            && solid_above(
                grid,
                feet + OVERHEAD_FROM * Vec2::new(dir, 1.0),
                OVERHEAD_REACH,
            ))
}

/// `Y - groundHeight <= 6`: too low for a grip on the wall.
pub(super) fn near_ground(
    grid: &TerrainGrid,
    platforms: &[OneWayPlatform],
    feet: Vec2,
    drop_through: bool,
) -> bool {
    let low = feet - Vec2::Y * WALL_GRIP_MIN_HEIGHT;
    let half_width = TERRAIN_HALF.x;
    standing_on_solid(grid, low, half_width)
        || land_on_one_way_platforms(platforms, feet, low, half_width, drop_through).is_some()
        || grid
            .land_on_ladder_top(feet, low, half_width, drop_through)
            .is_some()
}

fn cell_of(v: f32) -> i32 {
    ((v + TILE * 0.5) / TILE).floor() as i32
}

pub(crate) fn raycast_solid_terrain(
    grid: &TerrainGrid,
    origin: Vec2,
    dir: Vec2,
    max_dist: f32,
) -> Option<(Vec2, usize, usize)> {
    let d = dir.normalize_or_zero();
    if d.length_squared() < 1e-6 || max_dist <= 0.0 {
        return None;
    }
    let steps = ((max_dist / 2.0).ceil() as usize).max(1);
    for i in 2..=steps {
        let dist = (i as f32 * 2.0).min(max_dist);
        let p = origin + d * dist;
        let col = ((p.x + TILE * 0.5) / TILE).floor() as i32;
        let row = ((p.y + TILE * 0.5) / TILE).floor() as i32;
        if grid.is_solid(col, row) {
            return Some((p, col as usize, row as usize));
        }
    }
    None
}

/// `TestVanDammeAnim.CheckForTraps` in barbed wire: it breaks a fall, and stops a
/// hero as soon as he runs at his full speed. True if it cuts him.
pub(super) fn catch_on_wire(vel: &mut Vec2, blast_x: &mut f32, run_speed: f32, dir: f32) -> bool {
    if vel.y < -120.0 {
        vel.y *= 0.2;
        return true;
    }
    let speed = vel.x + *blast_x;
    let is_caught = vel.y.abs() < 50.0 && speed * dir > 0.0 && speed.abs() > run_speed - 2.0;
    if is_caught {
        *blast_x -= vel.x * 0.4;
        vel.x = 0.0;
    }
    is_caught
}
