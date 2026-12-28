//! `TestVanDammeAnim` without the moves of a bro: how a follower of the hero
//! runs, jumps, and climbs ladders and walls.

use bevy::prelude::*;

use super::movement::{
    animate_knife_wall_climb, apply_ground_friction, body_frame_with_flags, gun_offset,
    near_ground, wall_climb_frame, wall_drag_frame,
};
use super::{
    Action, GRAVITY, GUN_ANIM_STEP, IDLE_FRAME_RATE, KNIFE_CLIMB_STAB_HEIGHT, LADDER_FRAME_RATE,
    Player, RUN_FRAME_RATE, TERRAIN_HALF, WALL_CLIMB_FRAME_RATE, WALL_DRAG_MAX_FALL,
    WALL_GRIP_MAX_RISE,
};
use crate::footsteps::Move;
use crate::parallax::TILE;
use crate::pathing::{Keys, Place};
use crate::terrain::{
    OneWayPlatform, TerrainGrid, land_on_one_way_platforms, move_and_collide,
    standing_on_one_way_platform, standing_on_solid,
};

/// `maxFallSpeed`.
pub(crate) const MAX_FALL: f32 = -400.0;
/// `JUMP_TIME`, and `jumpTime` of one who is on a ladder.
pub(crate) const JUMP_TIME: f32 = 0.123;
const LADDER_JUMP_TIME: f32 = 0.07;

/// `pressedJumpInAirSoJumpIfTouchGroundGrace`.
pub(super) const LEAP_GRACE: f32 = 0.2;

/// `speed` and `_jumpForce` of the prefab.
pub(crate) struct Gait {
    pub speed: f32,
    pub jump: f32,
    /// `JUMP_TIME`: how long a held jump goes on.
    pub jump_time: f32,
    /// `maxFallSpeed`, or that under a parachute.
    pub max_fall: f32,
    /// `canWallClimb`.
    pub climbs_walls: bool,
}

/// `Map` as one who moves meets it.
#[derive(Clone, Copy)]
pub(crate) struct Ground<'a> {
    pub grid: &'a TerrainGrid,
    pub platforms: &'a [OneWayPlatform],
}

/// `AddSpeedLeft` and `AddSpeedRight` of one who moves at `x` px/s.
pub(crate) fn speed_up(x: f32, side: f32, speed: f32, t: f32) -> f32 {
    let mut x = (x * side).max(25.0) + speed * 2.0 * t;
    if x < 50.0 {
        x += speed * 2.6 * t;
    }
    x.min(speed) * side
}

impl Player {
    pub(crate) fn standing(spawn: Vec2) -> Self {
        Self {
            spawn,
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: false,
            ducking: false,
            on_ladder: false,
            wall_dir: 0,
            action: Action::Idle,
            frame: 0,
            frame_counter: 0.0,
            frame_rate: IDLE_FRAME_RATE,
            coyote: 0.0,
            jump_buffer: 0.0,
            jump_hold: 0.0,
            fire_counter: 0.0,
            was_fire: false,
            gun_frame: 0,
            gun_counter: 0.0,
            knife_hand: 0,
            last_knife_stab_y: 0.0,
            special_ammo: 0,
            using_special: false,
            special_thrown: false,
        }
    }

    pub(crate) fn place(&self, feet: Vec2) -> Place {
        Place {
            feet,
            grounded: self.grounded,
            airborne: !self.grounded && !self.on_ladder,
            on_wall: self.wall_dir != 0,
            on_roof: false,
        }
    }

    /// `CalculateMovement` and `RunMovement`. Where his feet are after `t`.
    pub(crate) fn walk(
        &mut self,
        ground: Ground,
        mut feet: Vec2,
        keys: &Keys,
        gait: &Gait,
        t: f32,
    ) -> Vec2 {
        let grid = ground.grid;
        if keys.side() != 0.0 {
            self.facing = keys.side();
        }
        let below = || grid.ladder_below_feet(feet).filter(|_| keys.down);
        let ladder = grid.ladder_at_feet(feet).or_else(below);
        if let Some(col) = ladder
            && !self.on_ladder
            && (keys.up || keys.down)
        {
            self.on_ladder = true;
            self.grounded = false;
            self.wall_dir = 0;
            self.vel = Vec2::ZERO;
            feet.x = col as f32 * TILE;
        }
        self.on_ladder &= ladder.is_some();
        feet = if self.on_ladder {
            self.climb_ladder(grid, feet, keys, gait, t)
        } else {
            self.run(ground, feet, keys, gait, t)
        };
        let width = grid.world_size().x;
        feet.x = feet.x.clamp(TERRAIN_HALF.x, width - TERRAIN_HALF.x);
        self.animate(keys, t);
        feet
    }

    /// `RunClimbingLadder`.
    fn climb_ladder(
        &mut self,
        grid: &TerrainGrid,
        mut feet: Vec2,
        keys: &Keys,
        gait: &Gait,
        t: f32,
    ) -> Vec2 {
        let speed = gait.speed;
        if keys.side() != 0.0 {
            self.vel.x = speed_up(self.vel.x, keys.side(), speed, t);
        } else {
            self.vel.x = 0.0;
        }
        self.vel.x *= (1.0 - 5.0 * t).max(0.0);
        if keys.up {
            let y = self.vel.y.max(speed * 0.45);
            let gain = if y < speed * 1.454 { 300.0 } else { -200.0 };
            self.vel.y = (y + gain * t).min(speed * 2.272);
        } else if keys.down {
            let middle = (feet.x / TILE).round() * TILE;
            feet.x += (middle - feet.x) * (20.0 * t).min(1.0);
            self.vel.y = (self.vel.y.min(-speed * 1.272) - 600.0 * t).max(-speed * 5.0);
        } else {
            self.vel.y = 0.0;
        }
        self.jump_hold = LADDER_JUMP_TIME;
        let (feet, hit_x, hit_y) = move_and_collide(grid, feet, TERRAIN_HALF, self.vel * t);
        if hit_x {
            self.vel.x = 0.0;
        }
        if hit_y {
            self.grounded = self.vel.y < 0.0;
            self.on_ladder = !self.grounded;
            self.vel.y = 0.0;
        } else if grid.ladder_at_feet(feet).is_none() {
            // He jumps off the top.
            self.on_ladder = false;
            if keys.up {
                self.vel.y = self.vel.y.max(gait.jump);
            }
        }
        feet
    }

    fn run(&mut self, ground: Ground, feet: Vec2, keys: &Keys, gait: &Gait, t: f32) -> Vec2 {
        let Ground { grid, platforms } = ground;
        let side = keys.side();
        if side != 0.0 {
            self.vel.x = speed_up(self.vel.x, side, gait.speed, t);
        } else if self.grounded {
            self.vel.x = apply_ground_friction(self.vel.x, t);
        }
        if keys.brakes {
            self.vel.x *= 0.5;
        }
        if keys.down && !standing_on_solid(grid, feet, TERRAIN_HALF.x) {
            self.grounded = false;
        }
        let holds_up = keys.up || keys.jump;
        let was_on_wall = self.wall_dir != 0;
        self.wall_dir = 0;
        if gait.climbs_walls
            && !self.grounded
            && side != 0.0
            && grid.wall_touching(feet, TERRAIN_HALF, side as i32)
            && (self.vel.y <= WALL_GRIP_MAX_RISE || was_on_wall && holds_up)
            && !near_ground(grid, platforms, feet, keys.down)
        {
            self.wall_dir = side as i32;
        }
        self.jump_buffer -= t;
        if keys.jump && self.grounded && (keys.leaps || self.jump_buffer > 0.0) {
            self.vel.y = gait.jump;
            self.grounded = false;
            self.jump_hold = gait.jump_time;
        } else if keys.leaps {
            self.jump_buffer = LEAP_GRACE;
        }
        if holds_up && !self.grounded && self.jump_hold > 0.0 {
            self.vel.y = self.vel.y.max(gait.jump);
            self.jump_hold -= t;
        } else {
            self.jump_hold = 0.0;
        }
        if self.wall_dir != 0 && holds_up {
            self.climb_wall(feet.y, t);
        } else if !self.grounded {
            let max_fall = if self.wall_dir != 0 {
                WALL_DRAG_MAX_FALL
            } else {
                gait.max_fall
            };
            self.vel.y = (self.vel.y - GRAVITY * t).max(max_fall);
        }

        let before = feet;
        let (mut feet, hit_x, hit_y) = move_and_collide(grid, feet, TERRAIN_HALF, self.vel * t);
        if hit_x {
            self.vel.x = 0.0;
        }
        if hit_y && self.vel.y > 0.0 {
            self.vel.y = 0.0;
            self.jump_hold = 0.0;
        }
        let half_width = TERRAIN_HALF.x;
        if self.vel.y <= 0.0 {
            let floor = land_on_one_way_platforms(platforms, before, feet, half_width, keys.down);
            let ladder = grid.land_on_ladder_top(before, feet, half_width, keys.down);
            if let Some(top) = floor.into_iter().chain(ladder).reduce(f32::max) {
                feet.y = top;
                self.vel.y = 0.0;
            }
        }
        self.grounded = self.vel.y <= 0.0
            && (standing_on_solid(grid, feet, half_width)
                || standing_on_one_way_platform(platforms, feet, half_width, keys.down).is_some()
                || grid.standing_on_ladder_top(feet, half_width, keys.down));
        if self.grounded {
            self.vel.y = 0.0;
            self.wall_dir = 0;
        }
        feet
    }

    /// `AnimateWallClimb` and `ClampWallDragYI`.
    fn climb_wall(&mut self, y: f32, t: f32) {
        if self.action != Action::WallClimb {
            self.frame = 0;
            self.frame_counter = 0.0;
            self.frame_rate = WALL_CLIMB_FRAME_RATE;
            self.last_knife_stab_y = y + KNIFE_CLIMB_STAB_HEIGHT;
        }
        animate_knife_wall_climb(self, y, KNIFE_CLIMB_STAB_HEIGHT);
        self.vel.y = if self.frame <= 7 {
            (self.vel.y - GRAVITY * t).max(0.0)
        } else {
            (self.vel.y - GRAVITY * 0.66 * t).max(30.0)
        };
    }

    /// `ChangeFrame` and `RunGun`.
    fn animate(&mut self, keys: &Keys, t: f32) {
        self.action = if self.on_ladder {
            Action::Ladder
        } else if self.wall_dir != 0 && (keys.up || keys.jump) {
            Action::WallClimb
        } else if self.wall_dir != 0 {
            Action::WallDrag
        } else if !self.grounded {
            Action::Air
        } else if self.vel.x.abs() > 5.0 {
            Action::Run
        } else {
            Action::Idle
        };
        match self.action {
            Action::Idle => self.frame_rate = IDLE_FRAME_RATE,
            Action::Run => self.frame_rate = RUN_FRAME_RATE,
            Action::Ladder => self.frame_rate = LADDER_FRAME_RATE,
            _ => {}
        }
        self.frame_counter += t;
        if self.frame_counter > self.frame_rate {
            self.frame_counter -= self.frame_rate;
            self.frame += 1;
        }
        self.gun_counter += t;
        if self.gun_counter > GUN_ANIM_STEP {
            self.gun_counter -= GUN_ANIM_STEP;
            self.gun_frame = (self.gun_frame - 1).max(0);
        }
    }

    /// What one hears of him who a step ago was `before`.
    pub(crate) fn moves_since(
        &self,
        before: &Self,
        keys: &Keys,
    ) -> impl Iterator<Item = Move> + use<> {
        let holds_way = keys.up || keys.down || keys.side() != 0.0;
        let foot = match (self.action, self.frame) {
            _ if self.frame == before.frame => None,
            (Action::Run, frame) if frame % 4 == 0 => Some(Move::Step),
            (Action::Ladder, frame) if frame % 4 == 0 && holds_way => Some(Move::Rung),
            (Action::WallDrag | Action::WallClimb, 2) => Some(Move::Stab),
            (Action::WallClimb, 8) => Some(Move::Climb),
            _ => None,
        };
        let is_up = !self.grounded && !self.on_ladder;
        let jump = (is_up && before.grounded && self.vel.y > 0.0).then_some(Move::Jump);
        let leave = (is_up && before.on_ladder).then_some(Move::LeaveLadder);
        [foot, jump, leave].into_iter().flatten()
    }

    /// Column and row on the sheet of the body.
    pub(crate) fn body_cell(&self, feet: Vec2) -> (usize, usize) {
        match self.action {
            Action::WallDrag => wall_drag_frame(self.frame, self.knife_hand, self.vel.y),
            Action::WallClimb => {
                let climbed = feet.y + KNIFE_CLIMB_STAB_HEIGHT - self.last_knife_stab_y;
                wall_climb_frame(self.frame, self.knife_hand, climbed)
            }
            // `useNewLadderClimbingFrames` is off.
            Action::Ladder if self.vel.y != 0.0 => (self.frame.max(0) as usize % 4, 0),
            Action::Ladder => (0, 0),
            action => body_frame_with_flags(action, self.frame, self.vel, true),
        }
    }

    /// The same for the gun and its shift. None: the knife is in his hands.
    pub(crate) fn gun_cell(&self) -> Option<((usize, usize), Vec2)> {
        let cell = if self.gun_frame > 0 {
            (self.gun_frame as usize, 0)
        } else if self.action == Action::Run {
            (self.frame.max(0) as usize % 8, 1)
        } else {
            (0, 0)
        };
        (self.wall_dir == 0).then(|| (cell, gun_offset(self.action, self.vel.y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pathing::tests::map;

    const T: f32 = 1.0 / 60.0;

    /// `!wasButtonJump`.
    #[test]
    fn a_held_jump_is_one_jump() {
        let grid = map(&["......", "......", "......", "......", "######"]);
        let ground = Ground {
            grid: &grid,
            platforms: &[],
        };
        let gait = Gait {
            speed: 80.0,
            jump: 200.0,
            jump_time: JUMP_TIME,
            max_fall: MAX_FALL,
            climbs_walls: true,
        };
        let mut feet = Vec2::new(48.0, 8.0);
        let mut one = Player::standing(feet);
        let mut jumps = |held: usize| {
            let mut jumps = 0;
            for frame in 0..180 {
                let keys = Keys {
                    jump: frame < held,
                    leaps: frame == 0,
                    ..default()
                };
                let stood = one.grounded;
                feet = one.walk(ground, feet, &keys, &gait, T);
                jumps += usize::from(stood && !one.grounded);
            }
            jumps
        };
        assert_eq!(jumps(0), 0);
        assert_eq!(jumps(180), 1);
    }

    #[test]
    fn only_a_climber_gets_up_a_wall() {
        let grid = map(&[
            "....", "....", "...#", "...#", "...#", "...#", "...#", "...#", "...#", "####",
        ]);
        let ground = Ground {
            grid: &grid,
            platforms: &[],
        };
        let highest = |climbs_walls: bool| {
            let gait = Gait {
                speed: 80.0,
                jump: 200.0,
                jump_time: JUMP_TIME,
                max_fall: MAX_FALL,
                climbs_walls,
            };
            let mut feet = Vec2::new(32.0, 8.0);
            let mut one = Player::standing(feet);
            let heights = (0..240).map(|frame| {
                let keys = Keys {
                    right: true,
                    up: true,
                    jump: true,
                    leaps: frame == 0,
                    ..default()
                };
                feet = one.walk(ground, feet, &keys, &gait, T);
                feet.y
            });
            heights.fold(0.0, f32::max)
        };
        assert!(highest(true) > 7.0 * TILE);
        assert!(highest(false) < 4.0 * TILE);
    }
}
