//! Player animation frame selection, knife wall-climb kinematics, horizontal
//! friction/acceleration, and terrain raycasting helpers.

use bevy::prelude::*;

use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

use super::{
    Action, BODY_SIZE, GROUND_FRICTION, KNIFE_RESET_CLIMB, Player, RUN_ACCEL, RUN_REVERSE_ACCEL,
    WALL_CLIMB_BOOST, WALL_CLIMB_BOOST_RATE, WALL_CLIMB_FRAME_RATE, WALL_CLIMB_HOLD_RATE,
};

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

/// `TestVanDammeAnim.AnimateWallClimb` knifing frames (row 2):
/// frames 0..8 -> cols 12..16 / 22..26; frames >= 8 stretch the arm upward
/// through cols 16..21 / 26..31 as the unit rises from the last stab.
pub(super) fn wall_climb_frame(
    frame: i32,
    knife_hand: i32,
    climbed_since_stab: f32,
) -> (usize, usize) {
    let even = knife_hand.rem_euclid(2) == 0;
    if frame < 8 {
        let base = if even { 12 } else { 22 };
        (base + frame.clamp(0, 4) as usize, 2)
    } else {
        let reach = (climbed_since_stab * 0.5).clamp(0.0, 5.0) as usize;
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
    let mut x = vel_x;
    if x > -25.0 {
        x = -25.0;
    }
    x -= RUN_ACCEL * t;
    if x < -max_speed {
        x = -max_speed;
    } else if x > -50.0 {
        x -= RUN_REVERSE_ACCEL * t;
        x = x.max(-max_speed);
    }
    x
}

/// `SetGunPosition(x, y)` offsets applied by the original animation states:
/// ducking uses (2, -1); jumping uses (0, 0) rising, (0, 2) fast fall and
/// (0, 1) neutral air; idle/run/wall/ladder use (0, 0).
pub(super) fn gun_offset(action: Action, vel_y: f32) -> Vec2 {
    match action {
        Action::DuckIdle | Action::DuckRun => Vec2::new(2.0, -1.0),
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

pub(super) fn raycast_solid_terrain(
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
