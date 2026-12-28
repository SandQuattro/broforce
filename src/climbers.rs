//! `AlienClimber`: how an alien holds on to walls and ceilings, moves along them,
//! and gets around their corners.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::doodads::{MookKind, frame_rect, wall_ahead};
use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::pathing::{Cell, Keys};
use crate::player::walker::speed_up;
use crate::player::{SPRITE_OFFSET_Y, raycast_solid_terrain};
use crate::terrain::TerrainGrid;

/// `halfWidth`: the feet are this far from a wall, and `headHeight` below a
/// ceiling.
const OFF_WALL: f32 = 8.0;
const BELOW_ROOF: f32 = 12.0;
/// `waistHeight`, and where the rays to a ceiling start.
const WAIST: f32 = 8.0;
const NECK: f32 = 5.0;
/// `wallStickDistance`, less 2 px for a new hold, and `roofStickDistance`.
const WALL_REACH: f32 = 15.0;
const GRIP_REACH: f32 = 13.0;
const ROOF_REACH: f32 = 12.0;
/// Whoever climbs down lets go this high above the ground.
const LETS_GO_ABOVE: f32 = 17.0;
const CLIMB_SPEED: f32 = 90.0;
const TURN_SPEED: f32 = 40.0;
/// How long the keys of a turn stay held after it (`holdUpTime`).
const TURN_KEYS: f32 = 0.075;
/// The frames of a turn.
const TURN_FRAMES: i32 = 6;
/// `InitialSetup`: a ceiling this near holds it, unless there is ground this
/// near below.
const CEILING_WITHIN: f32 = 18.0;
const GROUND_WITHIN: f32 = 8.0;

/// `wallAttachDirection`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Left,
    Right,
    Roof,
}

impl Hold {
    fn wall(side: f32) -> Self {
        if side < 0.0 { Self::Left } else { Self::Right }
    }
}

/// Its way around a corner (`wallTransitionToAttachDirection`).
#[derive(Clone, Copy, Debug)]
struct Turn {
    /// None: on the floor above the wall.
    to: Option<Hold>,
    /// `wallTransitionTravelDirection`.
    rises: bool,
    side: f32,
    /// `wallTransistionToPoint`.
    at: Vec2,
}

/// How a kind of alien climbs.
#[derive(Clone, Copy, Debug)]
pub struct Climbing {
    speed: f32,
    /// `maxRoofClimbSpeedMod`.
    roof_pace: f32,
    /// `slowRoofClimb`.
    is_slow: bool,
}

impl Climbing {
    /// `speed` is that of its last steps on the ground.
    pub fn of(kind: MookKind, speed: f32) -> Self {
        let is_slow = kind == MookKind::AlienXenomorph;
        Self {
            speed,
            roof_pace: if is_slow { 0.8 } else { 1.5 },
            is_slow,
        }
    }
}

/// It holds on to a wall or a ceiling, and nothing else moves it.
#[derive(Component, Clone, Debug)]
pub struct Dangling {
    pub hold: Hold,
    turn: Option<Turn>,
    /// `blockCurrentlyStandingOn`.
    block: Cell,
    /// How long the keys of the last turn stay held, whether up, and the side.
    held: (f32, bool, f32),
    frame: i32,
    clock: f32,
    cell: (usize, usize),
    /// `SetSpriteOffset`.
    shift: Vec2,
    /// `localScale.x` on a wall.
    nose: f32,
}

/// The first solid cell above `from`, not farther than `reach`.
fn roof_above(grid: &TerrainGrid, from: Vec2, reach: f32) -> Option<Cell> {
    let col = cell_of(from.x);
    let mut rows = cell_of(from.y) + 1..=cell_of(from.y + reach);
    rows.find(|&row| grid.is_solid(col, row))
        .map(|row| (col, row))
}

fn floor_below(grid: &TerrainGrid, from: Vec2, reach: f32) -> Option<Cell> {
    let col = cell_of(from.x);
    let mut rows = (cell_of(from.y - reach)..cell_of(from.y)).rev();
    rows.find(|&row| grid.is_solid(col, row))
        .map(|row| (col, row))
}

/// The lower edge of a row.
fn bottom_of(row: i32) -> f32 {
    (row as f32 - 0.5) * TILE
}

fn above(feet: Vec2, y: f32) -> Vec2 {
    feet + Vec2::new(0.0, y)
}

/// The feet of one who holds on to a wall on this side.
fn beside(col: i32, side: f32) -> f32 {
    (col as f32 - side * 0.5) * TILE - side * OFF_WALL
}

impl Dangling {
    fn new(hold: Hold, block: Cell) -> Self {
        Self {
            hold,
            turn: None,
            block,
            held: (0.0, false, 0.0),
            frame: 0,
            clock: 0.0,
            cell: (0, 0),
            shift: Vec2::ZERO,
            nose: 1.0,
        }
    }

    /// `RunMovement` with the climb key: takes hold of what is near.
    pub fn grip(
        grid: &TerrainGrid,
        feet: &mut Vec2,
        is_grounded: bool,
        keys: &Keys,
    ) -> Option<Self> {
        let side = keys.side();
        if side != 0.0
            && let Some(wall) = wall_ahead(grid, above(*feet, WAIST), side, GRIP_REACH)
        {
            let lands = keys.down && floor_below(grid, *feet, LETS_GO_ABOVE).is_some();
            return (!lands).then(|| Self::new(Hold::wall(side), wall));
        }
        let is_up = keys.up && !is_grounded;
        is_up.then(|| Self::under_roof(grid, feet)).flatten()
    }

    /// Under the ceiling within reach.
    fn under_roof(grid: &TerrainGrid, feet: &mut Vec2) -> Option<Self> {
        let roof = roof_above(grid, above(*feet, NECK), ROOF_REACH)?;
        feet.y = bottom_of(roof.1) - BELOW_ROOF;
        Some(Self::new(Hold::Roof, roof))
    }

    /// `RunWallClimbTransitionMovement` and `RunWallClimbMovement`. False: it lets
    /// go.
    pub fn climb(
        &mut self,
        grid: &TerrainGrid,
        climbing: &Climbing,
        keys: &Keys,
        feet: &mut Vec2,
        vel: &mut Vec2,
        dt: f32,
    ) -> bool {
        let mut keys = *keys;
        if self.held.0 > 0.0 {
            self.held.0 -= dt;
            (keys.up, keys.down) = (self.held.1, !self.held.1);
            keys.turn(self.held.2);
        }
        let holds = match (self.turn, self.hold) {
            (Some(turn), _) => self.go_around(grid, turn, feet, vel),
            _ if !keys.climb => false,
            (None, Hold::Left) => self.climb_wall(grid, -1.0, &keys, feet, vel),
            (None, Hold::Right) => self.climb_wall(grid, 1.0, &keys, feet, vel),
            (None, Hold::Roof) => self.creep(grid, climbing, &keys, feet, vel, dt),
        };
        if holds {
            *feet += *vel * dt;
        }
        holds
    }

    fn turn(&mut self, to: Option<Hold>, rises: bool, side: f32, at: Vec2) {
        self.frame = 0;
        self.turn = Some(Turn {
            to,
            rises,
            side,
            at,
        });
    }

    fn go_around(
        &mut self,
        grid: &TerrainGrid,
        turn: Turn,
        feet: &mut Vec2,
        vel: &mut Vec2,
    ) -> bool {
        if !grid.is_solid(self.block.0, self.block.1) {
            return false;
        }
        self.held = (TURN_KEYS, turn.rises, turn.side);
        let rise = if turn.rises { 1.0 } else { -1.0 };
        let is_left = |gap: f32, side: f32| {
            if gap * side > 0.0 {
                side * TURN_SPEED
            } else {
                0.0
            }
        };
        let x = is_left(turn.at.x - feet.x, turn.side);
        let y = is_left(turn.at.y - feet.y, rise);
        // First along what it holds on to.
        *vel = match self.hold {
            Hold::Roof if x != 0.0 => Vec2::new(x, 0.0),
            Hold::Roof => Vec2::new(0.0, y),
            _ if y != 0.0 => Vec2::new(0.0, y),
            _ => {
                feet.y = turn.at.y;
                Vec2::new(x, 0.0)
            }
        };
        if *vel != Vec2::ZERO {
            return true;
        }
        (self.turn, self.frame) = (None, 0);
        match turn.to {
            Some(hold) => self.hold = hold,
            None => vel.x = turn.side * TURN_SPEED,
        }
        turn.to.is_some()
    }

    fn climb_wall(
        &mut self,
        grid: &TerrainGrid,
        side: f32,
        keys: &Keys,
        feet: &mut Vec2,
        vel: &mut Vec2,
    ) -> bool {
        let wall = |y: f32| wall_ahead(grid, above(*feet, y), side, WALL_REACH);
        let beyond = |y: f32| *feet + Vec2::new(16.0 * side, y);
        let seen = if keys.up {
            wall(WAIST)
        } else if keys.down {
            wall(0.0)
        } else {
            wall(WAIST).or_else(|| wall(0.0))
        };
        vel.x = 0.0;
        vel.y = CLIMB_SPEED * (f32::from(keys.up) - f32::from(keys.down && !keys.up));
        match seen {
            Some((col, _)) => feet.x = beside(col, side),
            None if keys.up => {
                let Some(floor) = floor_below(grid, beyond(WAIST), WALL_REACH) else {
                    return false;
                };
                self.block = floor;
                let at = Vec2::new(feet.x + 6.0 * side, bottom_of(floor.1 + 1));
                self.turn(None, true, side, at);
            }
            None if keys.down => {
                let Some(roof) = roof_above(grid, beyond(0.0), ROOF_REACH) else {
                    return false;
                };
                self.block = roof;
                let at = Vec2::new(feet.x + 8.0 * side, bottom_of(roof.1) - BELOW_ROOF + 1.0);
                self.turn(Some(Hold::Roof), false, side, at);
            }
            None => return false,
        }
        if keys.up
            && let Some(roof) = roof_above(grid, above(*feet, NECK), ROOF_REACH)
        {
            self.block = roof;
            let at = Vec2::new(feet.x - 4.0 * side, bottom_of(roof.1) - BELOW_ROOF);
            self.turn(Some(Hold::Roof), true, -side, at);
        }
        !(vel.y < 0.0 && floor_below(grid, *feet, LETS_GO_ABOVE).is_some())
    }

    /// Along a ceiling.
    fn creep(
        &mut self,
        grid: &TerrainGrid,
        climbing: &Climbing,
        keys: &Keys,
        feet: &mut Vec2,
        vel: &mut Vec2,
        dt: f32,
    ) -> bool {
        let roof = |x: f32| roof_above(grid, *feet + Vec2::new(x, NECK), ROOF_REACH);
        match roof(0.0) {
            Some(block) => self.block = block,
            None if !grid.is_solid(self.block.0, self.block.1) => return false,
            None => {}
        }
        let side = keys.side();
        let Climbing {
            speed, roof_pace, ..
        } = *climbing;
        let mut x = vel.x;
        if side != 0.0 {
            x = speed_up(x, side, speed, dt);
        }
        let top = speed
            * match self.frame % 6 {
                0 => roof_pace - 0.8,
                1 => roof_pace,
                _ => roof_pace * 0.75,
            };
        x = x.clamp(-top, top);
        if side == 0.0 {
            x *= 1.0 - dt * 17.0;
        } else if climbing.is_slow {
            x *= 1.0 - dt * 8.0;
        }
        *vel = Vec2::new(x, 0.0);
        if side == 0.0 {
            return true;
        }
        if roof(2.0 * side).is_none() {
            // Around the end of the ceiling, up on the wall over it.
            let at = *feet + Vec2::new(8.0 * side, 5.0);
            self.turn(Some(Hold::wall(-side)), true, side, at);
        } else if let Some(wall) = wall_ahead(grid, above(*feet, WAIST), side, GRIP_REACH) {
            self.block = wall;
            let at = Vec2::new(beside(wall.0, side), feet.y - 6.0);
            self.turn(Some(Hold::wall(side)), false, side, at);
        }
        true
    }

    /// `ChangeFrame` and what it calls.
    pub fn animate(&mut self, kind: MookKind, keys: &Keys, dt: f32) {
        let is_big = kind == MookKind::AlienXenomorph;
        let is_wall = self.hold != Hold::Roof;
        let (up, down) = match self.turn {
            Some(turn) => (turn.rises, !turn.rises),
            None => (keys.up, keys.down),
        };
        if is_wall && (up || down) {
            self.nose = if up { -1.0 } else { 1.0 };
        }
        let still = if is_wall { -OFF_WALL } else { -BELOW_ROOF };
        let mut rate = 0.045;
        if let Some(turn) = self.turn {
            let to_roof = turn.to == Some(Hold::Roof);
            let is_outer = turn.to.is_none() || (to_roof != turn.rises);
            rate = match (is_big, is_outer) {
                (true, true) if to_roof => 0.06,
                (true, _) => 0.05,
                (false, true) if !to_roof => 0.045,
                (false, _) => 0.06,
            };
            // The first frame shows what was there before.
            if self.frame > 0 {
                let frame = self.frame.min(TURN_FRAMES);
                self.cell = match (is_big, is_outer) {
                    (true, outer) => (24 + frame as usize, 1 + usize::from(outer)),
                    (false, outer) => (9 + frame as usize, 4 + usize::from(outer)),
                };
                if is_outer {
                    let [from, to] = match (is_big, turn.to) {
                        (true, Some(Hold::Roof)) => [(-8.0, -8.0), (-12.0, -14.0)],
                        (true, Some(_)) => [(0.0, -14.0), (-6.0, -16.0)],
                        (true, None) => [(0.0, -14.0), (0.0, -16.0)],
                        (false, Some(Hold::Roof)) => [(-4.0, -16.0), (-6.0, -14.0)],
                        (false, Some(_)) => [(0.0, -20.0), (0.0, -16.0)],
                        (false, None) => [(0.0, -14.0), (8.0, -16.0)],
                    };
                    let part = frame as f32 / TURN_FRAMES as f32;
                    self.shift = Vec2::from(from).lerp(to.into(), part);
                }
            }
        } else {
            self.shift = Vec2::new(0.0, still);
            let moves = if is_wall {
                up || down
            } else {
                keys.side() != 0.0
            };
            if moves {
                rate = if is_wall { 0.0445 } else { 0.0667 };
                let frames = if is_big { 24 } else { 4 };
                self.cell = ((self.frame % frames) as usize, 1);
            } else {
                (self.cell, self.frame) = ((0, 0), 0);
            }
        }
        self.clock += dt;
        if self.clock > rate {
            self.clock -= rate;
            self.frame += 1;
        }
    }

    /// `eulerAngles`, `localScale` and `SpriteSM.offset` of one who looks to
    /// `facing` on a ceiling.
    pub fn pose(
        &self,
        kind: MookKind,
        facing: f32,
        tf: &mut Transform,
        sprite: &mut Sprite,
        anchor: &mut Anchor,
    ) {
        let (size, _, height) = kind.frame_dims();
        let is_wall = self.hold != Hold::Roof;
        let nose = if is_wall { self.nose } else { facing };
        sprite.flip_x = nose < 0.0;
        sprite.flip_y = self.hold != Hold::Left;
        sprite.rect = Some(frame_rect(self.cell.0, self.cell.1, size));
        let scale = Vec2::new(nose, if sprite.flip_y { -1.0 } else { 1.0 });
        let middle = (self.shift + Vec2::new(0.0, height)) * scale;
        // The transform is `height` over the feet, seen from the turned picture.
        let (angle, over_feet) = if is_wall {
            (-std::f32::consts::FRAC_PI_2, Vec2::new(-height, 0.0))
        } else {
            (0.0, Vec2::new(0.0, height))
        };
        tf.rotation = Quat::from_rotation_z(angle);
        *anchor = Anchor((over_feet - middle) / size);
    }
}

/// Puts one who lets go on its feet.
pub fn let_go(
    grid: &TerrainGrid,
    kind: MookKind,
    feet: &mut Vec2,
    tf: &mut Transform,
    sprite: &mut Sprite,
    anchor: &mut Anchor,
) {
    // Its box is higher than `headHeight`.
    let height = 2.0 * kind.half().y;
    if let Some((_, row)) = roof_above(grid, *feet, height) {
        feet.y = feet.y.min(bottom_of(row) - height);
    }
    tf.rotation = Quat::IDENTITY;
    sprite.flip_y = false;
    *anchor = Anchor::CENTER;
}

/// `FacehuggerAI.InitialSetup`: a new alien with these feet sticks to a ceiling
/// that is near.
pub fn cling(commands: &mut Commands, grid: &TerrainGrid, alien: Entity, feet: Vec2) {
    if raycast_solid_terrain(grid, feet, Vec2::NEG_Y, GROUND_WITHIN).is_some() {
        return;
    }
    let Some((_, col, row)) = raycast_solid_terrain(grid, feet, Vec2::Y, CEILING_WITHIN) else {
        return;
    };
    let feet_y = bottom_of(row as i32) - BELOW_ROOF;
    let grip = Dangling::new(Hold::Roof, (col as i32, row as i32));
    let mut alien = commands.entity(alien);
    alien.insert(grip);
    alien
        .entry::<Transform>()
        .and_modify(move |mut tf| tf.translation.y = feet_y + SPRITE_OFFSET_Y);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pathing::tests::map;

    const T: f32 = 1.0 / 60.0;
    const HUGGER: MookKind = MookKind::AlienFaceHugger;
    const XENOMORPH: MookKind = MookKind::AlienXenomorph;

    fn keys(dx: f32, dy: f32) -> Keys {
        let mut keys = Keys {
            up: dy > 0.0,
            down: dy < 0.0,
            climb: true,
            ..default()
        };
        keys.turn(dx);
        keys
    }

    /// One who holds on to something on a small map.
    struct Alien {
        grid: TerrainGrid,
        grip: Dangling,
        climbing: Climbing,
        feet: Vec2,
        vel: Vec2,
    }

    impl Alien {
        fn at(rows: &[&str], feet: Vec2, keys: Keys) -> Self {
            let (grid, mut feet) = (map(rows), feet);
            let grip = Dangling::grip(&grid, &mut feet, false, &keys).expect("a hold");
            Self {
                grid,
                grip,
                climbing: Climbing::of(HUGGER, 135.0),
                feet,
                vel: Vec2::ZERO,
            }
        }

        fn step(&mut self, keys: Keys) -> bool {
            let Self {
                grid,
                grip,
                climbing,
                feet,
                vel,
            } = self;
            grip.climb(grid, climbing, &keys, feet, vel, T)
        }

        /// Holds the keys until it has another hold. How long it took.
        fn until(&mut self, hold: Hold, keys: Keys) -> f32 {
            let is_there = |alien: &Self| alien.grip.hold == hold && alien.grip.turn.is_none();
            for frame in 0..300 {
                if is_there(self) {
                    return frame as f32 * T;
                }
                assert!(self.step(keys), "lets go at {}", self.feet);
            }
            panic!("no {hold:?}: {:?} at {}", self.grip, self.feet);
        }
    }

    /// A slab in columns 4 to 8 and rows 4 and 5, below a ceiling at 9.
    const SLAB: [&str; 10] = [
        "############", //
        "............",
        "............",
        "............",
        "....#####...",
        "....#####...",
        "............",
        "............",
        "............",
        "############",
    ];
    /// The faces of the slab.
    const LEFT: f32 = 3.5 * TILE;
    const RIGHT: f32 = 8.5 * TILE;
    const TOP: f32 = 5.5 * TILE;
    const UNDER: f32 = 3.5 * TILE;

    #[test]
    fn it_takes_hold_of_walls_and_ceilings_within_reach() {
        let grid = map(&SLAB);
        let grip = |x: f32, y: f32, grounded: bool, keys: Keys| {
            let mut feet = Vec2::new(x, y);
            let grip = Dangling::grip(&grid, &mut feet, grounded, &keys);
            grip.map(|grip| (grip.hold, feet))
        };
        let wall = |x: f32| grip(x, 64.0, false, keys(1.0, 1.0)).map(|(hold, _)| hold);
        assert_eq!(wall(LEFT - 13.0), Some(Hold::Right));
        assert_eq!(wall(LEFT - 14.0), None);
        let left = grip(RIGHT + 9.0, 64.0, false, keys(-1.0, 0.0));
        assert_eq!(left.unwrap().0, Hold::Left);
        assert_eq!(grip(LEFT - 9.0, 64.0, false, keys(0.0, 0.0)), None);
        // On a ceiling only from the air.
        let under = Vec2::new(96.0, UNDER - 12.0);
        let up = keys(0.0, 1.0);
        assert_eq!(
            grip(96.0, UNDER - 17.0, false, up),
            Some((Hold::Roof, under))
        );
        assert_eq!(grip(96.0, UNDER - 17.0, true, up), None);
        assert_eq!(grip(96.0, UNDER - 18.0, false, up), None);
        // Not down along a wall that ends at the floor below it.
        assert_eq!(
            grip(LEFT - 9.0, 48.0, false, keys(1.0, -1.0)).map(|_| ()),
            Some(())
        );
        let floor = map(&["...#", "...#", "...#", "####"]);
        let mut feet = Vec2::new(32.0, 20.0);
        let falls = Dangling::grip(&floor, &mut feet, false, &keys(1.0, -1.0));
        assert!(falls.is_none());
    }

    /// `RunWallClimbMovement`.
    #[test]
    fn it_runs_up_a_wall_and_over_the_edge() {
        for (side, face) in [(1.0, LEFT), (-1.0, RIGHT)] {
            let up = keys(side, 1.0);
            let start = Vec2::new(face - side * 11.0, UNDER);
            let mut alien = Alien::at(&SLAB, start, up);
            alien.step(up);
            assert_eq!(alien.feet, Vec2::new(face - side * 8.0, UNDER + 1.5));
            assert_eq!(alien.vel, Vec2::new(0.0, 90.0));
            let still = alien.feet;
            assert!(alien.step(keys(side, 0.0)));
            assert_eq!(alien.feet, still);
            let mut time = 0.0;
            while alien.step(up) {
                time += T;
                assert!(time < 2.0, "{}", alien.feet);
            }
            // 22 px at 90 px/s, then 8 up and 6 aside at 40.
            assert!((0.55..0.65).contains(&time), "{time}");
            assert_eq!(alien.feet.y, TOP);
            let aside = (alien.feet.x - face) * side;
            assert!((-2.0..-1.0).contains(&aside), "{aside}");
            assert_eq!(alien.vel.x, side * 40.0);
        }
    }

    #[test]
    fn it_gets_from_a_wall_under_the_ceiling_at_its_end() {
        for (side, face) in [(1.0, LEFT), (-1.0, RIGHT)] {
            let down = keys(side, -1.0);
            let start = Vec2::new(face - side * 8.0, UNDER + 4.0);
            let mut alien = Alien::at(&SLAB, start, down);
            alien.until(Hold::Roof, down);
            assert_eq!(alien.feet.y, UNDER - 11.0);
            let under = (alien.feet.x - face) * side;
            assert!((0.0..1.0).contains(&under), "{under}");
        }
    }

    #[test]
    fn it_gets_from_a_wall_to_the_ceiling_over_it_and_back() {
        let rows = [
            "########", //
            "#......#", "#......#", "#......#", "#......#", "########",
        ];
        let roof = 4.5 * TILE;
        for (side, x) in [(1.0, 6.5 * TILE - 8.0), (-1.0, 0.5 * TILE + 8.0)] {
            let up = keys(side, 1.0);
            let mut alien = Alien::at(&rows, Vec2::new(x, 40.0), up);
            alien.until(Hold::Roof, up);
            assert_eq!(alien.feet.y, roof - 12.0);
            let away = (x - alien.feet.x) * side;
            assert!((4.0..5.0).contains(&away), "{away}");
            // The keys of the turn: it goes on from the wall for a moment.
            alien.step(up);
            assert!(alien.grip.turn.is_none(), "{:?}", alien.grip);
            alien.until(Hold::wall(side), keys(side, 0.0));
            let fall = roof - 12.0 - alien.feet.y;
            assert!((6.0..7.0).contains(&fall), "{fall}");
            assert!((alien.feet.x - x).abs() < 1.0, "{}", alien.feet);
        }
    }

    #[test]
    fn it_gets_around_the_end_of_a_ceiling() {
        for (side, face) in [(1.0, RIGHT), (-1.0, LEFT)] {
            let on = keys(side, 1.0);
            let start = Vec2::new(face - side * 20.0, UNDER - 14.0);
            let mut alien = Alien::at(&SLAB, start, keys(0.0, 1.0));
            assert_eq!(alien.grip.hold, Hold::Roof);
            alien.until(Hold::wall(-side), on);
            alien.step(keys(-side, 1.0));
            assert_eq!(alien.feet.x, face + side * 8.0);
            let up = alien.feet.y - UNDER;
            assert!((-7.0..-4.0).contains(&up), "{up}");
        }
    }

    /// `maxRoofClimbSpeedMod` and `slowRoofClimb`.
    #[test]
    fn a_hugger_is_fast_under_a_ceiling_and_a_xenomorph_slow() {
        let hall = [
            "################################",
            "................................",
        ];
        let mut rows = vec![hall[0]];
        rows.extend([hall[1]; 4]);
        let speeds = [(HUGGER, 135.0), (XENOMORPH, 120.0)].map(|(kind, speed)| {
            let mut alien = Alien::at(&rows, Vec2::new(32.0, 40.0), keys(0.0, 1.0));
            alien.climbing = Climbing::of(kind, speed);
            for _ in 0..60 {
                assert!(alien.step(keys(1.0, 0.0)));
                alien.grip.animate(kind, &keys(1.0, 0.0), T);
            }
            assert_eq!(alien.vel.y, 0.0);
            let x = alien.feet.x - 32.0;
            for _ in 0..30 {
                alien.step(keys(0.0, 0.0));
            }
            assert!(alien.vel.x < 1.0, "{}", alien.vel);
            x
        });
        assert!((100.0..115.0).contains(&speeds[0]), "{speeds:?}");
        assert!((30.0..40.0).contains(&speeds[1]), "{speeds:?}");
    }

    #[test]
    fn it_lets_go() {
        let up = keys(1.0, 1.0);
        let start = Vec2::new(LEFT - 8.0, UNDER);
        let grip = || Alien::at(&SLAB, start, up);
        // Without the climb key.
        let mut alien = grip();
        assert!(!alien.step(Keys { climb: false, ..up }));
        // In front of a hole.
        let mut alien = grip();
        for row in [4, 5] {
            alien.grid.cells[row].fill(0);
        }
        assert!(!alien.step(keys(1.0, 0.0)));
        // When the block goes that it is getting around.
        let mut alien = grip();
        while alien.grip.turn.is_none() {
            assert!(alien.step(up));
        }
        assert!(alien.step(Keys::default()), "a turn needs no key");
        for row in [4, 5] {
            alien.grid.cells[row].fill(0);
        }
        assert!(!alien.step(up));
        // From a ceiling without its block.
        let mut alien = Alien::at(&SLAB, Vec2::new(96.0, 40.0), keys(0.0, 1.0));
        assert!(alien.step(keys(0.0, 0.0)));
        alien.grid.cells[4].fill(0);
        assert!(!alien.step(keys(0.0, 0.0)));
        // Down a wall, a little above the ground.
        let shaft = ["...#", "...#", "...#", "...#", "...#", "####"];
        let down = keys(1.0, -1.0);
        let mut alien = Alien::at(&shaft, Vec2::new(32.0, 60.0), down);
        while alien.step(down) {}
        let left = alien.feet.y - 8.0;
        assert!((15.0..=17.0).contains(&left), "{left}");
    }

    /// The middle of the picture, from the feet.
    fn drawn(kind: MookKind, grip: &Dangling, facing: f32) -> (Vec2, Transform, Sprite) {
        let height = kind.frame_dims().2;
        let mut tf = Transform::from_xyz(0.0, height, 0.0);
        let mut sprite = Sprite::default();
        let mut anchor = Anchor::CENTER;
        grip.pose(kind, facing, &mut tf, &mut sprite, &mut anchor);
        let size = kind.frame_dims().0;
        let middle = tf.transform_point((-anchor.0 * size).extend(0.0));
        (middle.truncate(), tf, sprite)
    }

    /// `AnimateWallClimb` and `AnimateHanging`.
    #[test]
    fn its_feet_are_on_the_wall_and_on_the_ceiling() {
        for (kind, height) in [
            (MookKind::AlienFaceHugger, 15.0),
            (MookKind::AlienXenomorph, 23.0),
        ] {
            let pose = |hold: Hold, keys: Keys| {
                let mut grip = Dangling::new(hold, (0, 0));
                grip.animate(kind, &keys, T);
                drawn(kind, &grip, 1.0)
            };
            let near = |at: Vec2, x: f32, y: f32| {
                assert!(at.distance(Vec2::new(x, y)) < 0.01, "{kind:?} {at}");
            };
            // 8 px from a wall and 12 px below a ceiling.
            let (at, tf, sprite) = pose(Hold::Left, keys(-1.0, 1.0));
            near(at, height - 8.0, 0.0);
            let head = tf.rotation * Vec3::Y;
            assert!(head.x > 0.99 && !sprite.flip_y, "{head}");
            assert!(sprite.flip_x, "up");
            let (at, _, sprite) = pose(Hold::Right, keys(1.0, -1.0));
            near(at, 8.0 - height, 0.0);
            assert!(sprite.flip_y && !sprite.flip_x, "down");
            let (at, tf, sprite) = pose(Hold::Roof, keys(1.0, 0.0));
            near(at, 0.0, 12.0 - height);
            assert!(sprite.flip_y && tf.rotation == Quat::IDENTITY);
        }
    }

    #[test]
    fn it_runs_and_turns_in_its_frames() {
        let frames = |kind: MookKind, turn: Option<Turn>, keys: Keys| {
            let hold = match turn {
                Some(Turn { to, .. }) if to != Some(Hold::Roof) && to.is_some() => Hold::Roof,
                _ => Hold::Left,
            };
            let mut grip = Dangling::new(hold, (0, 0));
            grip.turn = turn;
            let mut cells = vec![];
            for _ in 0..90 {
                grip.animate(kind, &keys, T);
                if cells.last() != Some(&grip.cell) {
                    cells.push(grip.cell);
                }
            }
            cells
        };
        let (hugger, big) = (MookKind::AlienFaceHugger, MookKind::AlienXenomorph);
        let run = frames(hugger, None, keys(-1.0, 1.0));
        assert_eq!(run[..5], [(0, 1), (1, 1), (2, 1), (3, 1), (0, 1)]);
        let run = frames(big, None, keys(-1.0, 1.0));
        assert_eq!(run[22..26], [(22, 1), (23, 1), (0, 1), (1, 1)]);
        assert_eq!(frames(big, None, keys(-1.0, 0.0)), [(0, 0)]);
        let turn = |to: Option<Hold>, rises: bool| {
            Some(Turn {
                to,
                rises,
                side: 1.0,
                at: Vec2::ZERO,
            })
        };
        for (to, rises, row, big_row) in [
            (None, true, 5, 2),
            (Some(Hold::Roof), true, 4, 1),
            (Some(Hold::Roof), false, 5, 2),
            (Some(Hold::Left), true, 5, 2),
            (Some(Hold::Left), false, 4, 1),
        ] {
            let around = |col: usize, row: usize| {
                let mut cells = vec![(0, 0)];
                cells.extend((1..=6).map(|frame| (col + frame, row)));
                cells
            };
            let on = keys(0.0, 0.0);
            assert_eq!(frames(hugger, turn(to, rises), on), around(9, row));
            assert_eq!(frames(big, turn(to, rises), on), around(24, big_row));
        }
    }
}
