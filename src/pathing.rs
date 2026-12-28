//! `PathfindingController` and `PathAgent`: how a follower finds his way.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use bevy::prelude::*;

use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

/// Column and row.
pub type Cell = (i32, i32);

/// `PathMoveMode`: how he gets into a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Normal,
    ClimbLeft,
    ClimbRight,
    /// Along the ceiling above the cell.
    Roof,
    Jump,
}

impl Mode {
    /// He holds on to a wall or a ceiling.
    fn clings(self) -> bool {
        matches!(self, Self::ClimbLeft | Self::ClimbRight | Self::Roof)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Node {
    pub cell: Cell,
    pub mode: Mode,
}

/// Stands for the time limit of the original.
const MAX_STEPS: usize = 2000;

/// `PathAgentCapabilities`.
#[derive(Clone, Copy, Debug)]
pub struct Skills {
    /// `jumpHeight`, at most 2 for a jump beside a wall.
    jump_height: i32,
    /// `maxDropDistance` of one who does not climb walls. The others drop from
    /// any height.
    max_drop: Option<i32>,
    /// `canRoofClimb`: what a cell under a ceiling costs, less for one with
    /// `preferRoofWalking`. Whoever climbs there takes no ladders.
    roof_cost: Option<u32>,
}

/// A step along the floor.
const STEP: u32 = 10;

impl Skills {
    pub const VILLAGER: Self = Self {
        jump_height: 3,
        max_drop: None,
        roof_cost: None,
    };
    pub const MOOK: Self = Self {
        jump_height: 3,
        max_drop: Some(4),
        roof_cost: None,
    };
    pub const BOMBER: Self = Self {
        jump_height: 4,
        max_drop: Some(5),
        roof_cost: None,
    };
    pub const SCOUT: Self = Self {
        jump_height: 4,
        max_drop: Some(3),
        roof_cost: None,
    };
    /// The facehugger and the melter.
    pub const HUGGER: Self = Self {
        jump_height: 2,
        max_drop: None,
        roof_cost: Some(3),
    };
    pub const XENOMORPH: Self = Self {
        jump_height: 3,
        max_drop: None,
        roof_cost: Some(STEP),
    };

    /// `canWallClimb`.
    pub fn climbs_walls(self) -> bool {
        self.max_drop.is_none()
    }

    /// `preferRoofWalking`.
    pub fn prefers_roofs(self) -> bool {
        self.roof_cost.is_some_and(|cost| cost < STEP)
    }

    /// `agentSize`: how near he comes to the middle of a cell.
    fn reach(self) -> f32 {
        if self.roof_cost.is_some() { 5.0 } else { 9.0 }
    }
}

/// A cell that the search has reached. The costs are in tenths of a cell.
struct Reached {
    node: Node,
    from: Option<usize>,
    cost: u32,
}

/// `PathfindingController.FindPath` for one who walks, jumps and climbs.
/// To the nearest place where he can stand when there is no way.
pub fn find_path(grid: &TerrainGrid, from: Cell, to: Cell, skills: Skills) -> Option<Vec<Node>> {
    let solid = |col, row| is_solid(grid, col, row);
    let gap = |cell: Cell| cell.0.abs_diff(to.0) + cell.1.abs_diff(to.1);
    let climbs = skills.climbs_walls();
    let mode = if solid(from.0, from.1 - 1) {
        Mode::Normal
    } else if skills.roof_cost.is_some() && solid(from.0, from.1 + 1) {
        Mode::Roof
    } else if climbs && solid(from.0 + 1, from.1) {
        Mode::ClimbRight
    } else if climbs && solid(from.0 - 1, from.1) {
        Mode::ClimbLeft
    } else {
        Mode::Jump
    };
    let start = Node { cell: from, mode };
    let mut reached = vec![Reached {
        node: start,
        from: None,
        cost: 0,
    }];
    let mut best = HashMap::from([(start, 0)]);
    let mut done = HashSet::new();
    let mut open = BinaryHeap::from([Reverse((0, 0))]);
    while let Some(Reverse((_, at))) = open.pop() {
        let node = reached[at].node;
        if node.cell == to {
            return Some(way_to(&reached, at));
        }
        if done.len() == MAX_STEPS {
            break;
        }
        if !done.insert(node) {
            continue;
        }
        for (node, cost) in next_steps(grid, &reached, at, skills) {
            let cost = reached[at].cost + cost;
            if done.contains(&node) || best.get(&node).is_some_and(|&known| known <= cost) {
                continue;
            }
            best.insert(node, cost);
            open.push(Reverse((cost + gap(node.cell) * 10, reached.len())));
            reached.push(Reached {
                node,
                from: Some(at),
                cost,
            });
        }
    }
    let stands = |&at: &usize| {
        let Reached { node, from, .. } = &reached[at];
        let leaps = from.is_none_or(|from| reached[from].node.mode == Mode::Jump);
        node.mode == Mode::Normal
            && node.cell != start.cell
            && !leaps
            && solid(node.cell.0, node.cell.1 - 1)
    };
    let nearest = (0..reached.len())
        .filter(stands)
        .min_by_key(|&at| gap(reached[at].node.cell))?;
    Some(way_to(&reached, nearest))
}

/// `Map.IsBlockSolid`: there is no way out of the map.
fn is_solid(grid: &TerrainGrid, col: i32, row: i32) -> bool {
    let is_inside = (0..grid.width as i32).contains(&col) && (0..grid.height as i32).contains(&row);
    !is_inside || grid.is_solid(col, row)
}

/// `ConstructPath`.
fn way_to(reached: &[Reached], last: usize) -> Vec<Node> {
    let back = std::iter::successors(Some(last), |&at| reached[at].from);
    let mut way: Vec<Node> = back.map(|at| reached[at].node).collect();
    way.reverse();
    way
}

/// `GetAccessiblePoints`, with the cost of each step.
fn next_steps(
    grid: &TerrainGrid,
    reached: &[Reached],
    at: usize,
    skills: Skills,
) -> Vec<(Node, u32)> {
    let Node {
        cell: (col, row),
        mode,
    } = reached[at].node;
    let solid = |dx, dy| is_solid(grid, col + dx, row + dy);
    let ladder = |dy| grid.is_ladder(col, row + dy);
    let climbs_ladders = skills.roof_cost.is_none();
    // `roofGCostPleaseDoJumpMultiplier`.
    let to_roof = |is_under_roof: bool, cost: u32| {
        if is_under_roof && skills.prefers_roofs() {
            cost * 3 / 10
        } else {
            cost
        }
    };
    let mut steps = Vec::new();
    let mut go = |dx, dy, mode, cost| {
        let cell = (col + dx, row + dy);
        steps.push((Node { cell, mode }, cost));
    };
    let sides = [(1, Mode::ClimbRight), (-1, Mode::ClimbLeft)];
    if solid(0, -1) || ladder(-1) {
        for (side, _) in sides {
            if !solid(side, 0) {
                go(side, 0, Mode::Normal, 10);
            }
        }
        if !ladder(0) {
            for up in (1..skills.jump_height).take_while(|&up| !solid(0, up)) {
                let cost = to_roof(solid(0, up + 1), 20 + 10 * up as u32);
                go(0, up, Mode::Jump, cost);
            }
        }
        for (side, _) in sides {
            let height = skills
                .jump_height
                .min(if solid(side, 0) { 2 } else { i32::MAX });
            let is_free = |&up: &i32| {
                let has_room = skills.prefers_roofs() || !solid(side * up, up + 1);
                has_room && !solid(side * up, up) && !solid(side * (up - 1), up)
            };
            for up in (1..height).take_while(is_free) {
                let cost = to_roof(solid(side * up, up + 1), 15 + 15 * up as u32);
                go(side * up, up, Mode::Jump, cost);
            }
        }
    } else {
        // One who has just left the ground flies on sideways.
        let before = std::iter::successors(Some(at), |&at| reached[at].from).skip(1);
        let flies = before.take(2).any(|at| {
            let Node { cell, mode } = reached[at].node;
            mode == Mode::Jump || is_solid(grid, cell.0, cell.1 - 1)
        });
        if flies || at == 0 || reached[at].from == Some(0) {
            for (side, _) in sides {
                if !solid(side, 0) && !solid(side, -1) {
                    go(side, -1, Mode::Normal, 15);
                }
            }
        }
    }
    let is_inside = col > 0 && col < grid.width as i32 - 1;
    if ladder(0) {
        if climbs_ladders && !solid(0, 1) {
            go(0, 1, Mode::Normal, 8);
        }
    } else if skills.climbs_walls() && is_inside && (mode != Mode::Normal || !solid(0, -1)) {
        for (side, climb) in sides {
            if !solid(side, 0) {
                continue;
            }
            if !solid(side, 1) {
                go(side, 1, climb, 20);
            } else if !solid(0, 1) && !solid(0, 2) {
                // Between two walls he does not change from one to the other.
                let changes = mode != climb && mode != Mode::Normal && mode != Mode::Jump;
                if !(changes && solid(-side, 1)) {
                    go(0, 1, climb, 20);
                }
            }
            if skills.roof_cost.is_some() && !solid(0, -1) {
                if solid(side, -1) && !solid(0, -2) {
                    go(0, -1, climb, 10);
                } else if !solid(side, -1) && mode == climb {
                    go(0, -1, climb, 20);
                }
            }
        }
    }
    let may_drop = || {
        let depth = (1..row).find(|&down| solid(0, -down)).unwrap_or(row);
        skills.max_drop.is_none_or(|limit| depth < limit)
    };
    if ladder(-1) {
        if climbs_ladders {
            go(0, -1, Mode::Normal, 10);
        }
    } else if !solid(0, -1) && may_drop() {
        go(0, -1, Mode::Normal, 10);
    }
    let Some(roof_cost) = skills.roof_cost else {
        return steps;
    };
    for (side, climb) in sides {
        if solid(0, 1) && !solid(0, -1) && solid(side, 1) && !solid(side, 0) && !solid(side, -1) {
            go(side, 0, Mode::Roof, roof_cost);
        }
        if mode == climb && solid(side, 1) {
            if !solid(0, 1) && solid(0, 2) {
                go(0, 1, Mode::Roof, 12);
            }
            if !solid(side, 0) {
                // Around the lower edge of the wall.
                go(side, 0, Mode::Roof, 12);
            }
        }
        if mode == Mode::Roof {
            if solid(0, 1) && !solid(side, 0) && !solid(side, 1) {
                // Beyond the end of the ceiling, and up beside it.
                go(side, 0, Mode::Roof, 12);
            }
            let before = reached[at].from.map(|from| reached[from].node.cell.0);
            let has_come = before.is_some_and(|before| (before - col) * side > 0);
            if has_come && !solid(0, 1) && solid(side, 1) {
                go(0, 1, climb, 12);
            }
        }
    }
    steps
}

/// How far above a cell of a wall he climbs, and how far below it he slides.
const CLIMBS_PAST: f32 = 12.0;
const SLIDES_PAST: f32 = 10.0;

/// The keys that he holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Keys {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub jump: bool,
    /// `climbButton`: he holds on to walls and ceilings.
    pub climb: bool,
    /// `!wasButtonJump`: the jump was not held before.
    pub leaps: bool,
    /// He slows down at his goal, as no key does.
    pub brakes: bool,
}

impl Keys {
    /// Holds only the key of this side.
    pub fn turn(&mut self, side: f32) {
        (self.left, self.right) = (side < 0.0, side > 0.0);
    }

    pub fn side(&self) -> f32 {
        f32::from(self.right) - f32::from(self.left)
    }
}

/// Where he is.
#[derive(Clone, Copy)]
pub struct Place {
    pub feet: Vec2,
    pub grounded: bool,
    /// `ActionState.Jumping`, also on a wall.
    pub airborne: bool,
    pub on_wall: bool,
    /// `wallAttachDirection` is up.
    pub on_roof: bool,
}

impl Place {
    pub fn cell(&self) -> Cell {
        cell_at(self.feet)
    }

    /// `ActionState.Hanging`, or on a ladder.
    fn hangs(&self) -> bool {
        !self.grounded && !self.airborne
    }
}

/// The cell of one who stands at `feet`.
pub fn cell_at(feet: Vec2) -> Cell {
    (cell_of(feet.x), cell_of(feet.y + 1.0))
}

fn middle_of((col, row): Cell) -> Vec2 {
    Vec2::new(col as f32, row as f32) * TILE
}

/// `PathAgent`: leads a unit along a path.
#[derive(Debug)]
pub struct PathAgent {
    skills: Skills,
    way: Vec<Node>,
    at: usize,
    /// `timeStuckOnThisNode`.
    stuck: f32,
    /// `haveReachedCenter`: he has room for the run-up to his jump.
    is_ready: bool,
    /// `jitterPreventionLastMoveDirection`: he does not turn round in the air.
    flies_to: f32,
}

impl PathAgent {
    pub fn new(skills: Skills) -> Self {
        Self {
            skills,
            way: Vec::new(),
            at: 0,
            stuck: 0.0,
            is_ready: false,
            flies_to: 0.0,
        }
    }

    pub fn follow(&mut self, way: Option<Vec<Node>>) {
        *self = Self {
            way: way.unwrap_or_default(),
            ..Self::new(self.skills)
        };
    }

    pub fn has_way(&self) -> bool {
        !self.way.is_empty()
    }

    pub fn climbs(&self) -> bool {
        let node = self.way.get(self.at);
        node.is_some_and(|node| matches!(node.mode, Mode::ClimbLeft | Mode::ClimbRight))
    }

    fn go_on(&mut self) {
        self.at += 1;
        self.stuck = 0.0;
        self.is_ready = false;
    }

    /// `CheckWhetherToAdvanceNode`: he has got to the current node.
    fn has_arrived(&self, place: &Place, at: Vec2) -> bool {
        let Some(node) = self.way.get(self.at) else {
            return false;
        };
        let gap = middle_of(node.cell) - at;
        let reach = self.skills.reach();
        if node.mode != Mode::Roof {
            return gap.length_squared() < reach * reach;
        }
        let before = self.at.checked_sub(1).map(|at| self.way[at]);
        place.cell() == node.cell
            && match before {
                Some(before) if before.cell.0 == node.cell.0 => {
                    let climbed = matches!(before.mode, Mode::ClimbLeft | Mode::ClimbRight);
                    climbed && place.on_roof
                }
                _ => gap.x.abs() < reach,
            }
    }

    /// `GetMove`.
    pub fn steer(&mut self, grid: &TerrainGrid, place: &Place, dt: f32) -> Keys {
        let mut keys = Keys::default();
        let here = place.cell();
        let at = place.feet + Vec2::new(0.0, TILE * 0.5);
        if self.has_arrived(place, at) {
            self.go_on();
        }
        if self.at == 0
            && let [first, second, ..] = self.way[..]
            && (first.mode, second.mode) == (Mode::Normal, Mode::Normal)
            && first.cell.1 == second.cell.1
        {
            let [first, second] = [first, second].map(|node| middle_of(node.cell).x - at.x);
            if first * second < 0.0 {
                self.go_on();
            }
        }
        let Some(&node) = self.way.get(self.at) else {
            self.follow(None);
            return keys;
        };
        let goal = middle_of(node.cell);
        let before = self.at.checked_sub(1).map(|at| self.way[at]);
        let from = middle_of(before.map_or(here, |before| before.cell));
        let side = (node.cell.0 - here.0).signum();
        if node.mode == Mode::Jump && !self.is_ready {
            let is_too_far = (at.x - from.x) * side as f32 > 0.0;
            keys.turn(if is_too_far { -side } else { side } as f32);
            let is_in_middle = (at.x - from.x).abs() < 5.0 || side == 0;
            self.is_ready = !is_too_far || is_in_middle && place.grounded;
        } else {
            let gap = goal - at;
            if gap.x.abs() > 0.9 {
                keys.turn(gap.x);
            }
            keys.brakes = side == 0 && gap.x.abs() < 2.0 && place.grounded;
            keys.up = gap.y > 0.0;
            keys.down = gap.y < 0.0;
            if node.mode != Mode::Jump {
                let on_ladder = [here, node.cell]
                    .iter()
                    .any(|&(col, row)| grid.is_ladder(col, row));
                keys.down &= on_ladder || place.on_wall;
            } else if place.airborne {
                keys.jump = gap.y > 0.0;
            } else {
                keys.jump = side == 0
                    || is_solid(grid, here.0 + side, here.1)
                    || (at.x - from.x).abs() > self.skills.reach() * 0.75;
            }
            if node.mode == Mode::Roof {
                let clung = before.filter(|before| before.mode.clings());
                match clung.map(|before| before.cell) {
                    Some((_, row)) if row >= node.cell.1 => {
                        // Around the lower edge of the wall on his left.
                        keys.up |= from.x < goal.x;
                        keys.down |= from.x > goal.x;
                    }
                    _ => (keys.up, keys.jump) = (true, true),
                }
                match before.map(|before| before.mode) {
                    Some(Mode::ClimbRight) if !place.hangs() => keys.turn(1.0),
                    Some(Mode::ClimbLeft) if !place.hangs() => keys.turn(-1.0),
                    _ => {}
                }
            }
            if node.mode == Mode::Normal && before.is_some_and(|before| before.mode == Mode::Roof) {
                keys.down = true;
            }
        }
        let is_past = (goal.x - from.x) * (at.x - goal.x) >= 0.0 && goal.x != from.x;
        if place.airborne && at.y >= goal.y && is_past {
            self.go_on();
            let next = self.way.get(self.at);
            let side = next.map_or(0, |next| (next.cell.0 - here.0).signum());
            if side != 0 {
                keys.turn(side as f32);
            }
        }
        if let Mode::ClimbLeft | Mode::ClimbRight = node.mode {
            keys.turn(if node.mode == Mode::ClimbLeft {
                -1.0
            } else {
                1.0
            });
            let rises = from.y < goal.y;
            (keys.up, keys.jump, keys.down) = (rises, rises, !rises);
            if at.y > goal.y + CLIMBS_PAST && rises || at.y < goal.y - SLIDES_PAST && !rises {
                self.go_on();
            }
        }
        // He may have got farther than the next node.
        let known = self.way.iter().position(|node| node.cell == here);
        if let Some(known) = known.filter(|&known| known > self.at) {
            self.at = known;
            self.stuck = 0.0;
        }
        self.stuck += dt;
        if self.stuck > 1.0 {
            self.follow(None);
        } else if (0.6..0.7).contains(&self.stuck)
            && self
                .way
                .get(self.at)
                .is_some_and(|node| node.mode != Mode::Roof)
        {
            keys = Keys::default();
        }
        let node = self.way.get(self.at);
        keys.climb = node.is_some_and(|node| node.mode.clings());
        if !place.airborne {
            self.flies_to = 0.0;
        } else if keys.side() * self.flies_to < 0.0 {
            keys.turn(0.0);
        } else if keys.side() != 0.0 {
            self.flies_to = keys.side();
        }
        keys
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `#` is a block, `o` a ladder; the last row is row 0.
    pub(crate) fn map(rows: &[&str]) -> TerrainGrid {
        let cells: Vec<Vec<u8>> = rows
            .iter()
            .rev()
            .map(|row| {
                let cell = |c| match c {
                    '#' => 1,
                    'o' => 63,
                    _ => 0,
                };
                row.chars().map(cell).collect()
            })
            .collect();
        TerrainGrid {
            width: cells[0].len(),
            height: cells.len(),
            back: vec![vec![0; cells[0].len()]; cells.len()],
            cells,
            ..default()
        }
    }

    /// Where `mark` stands.
    pub(crate) fn spot(rows: &[&str], mark: char) -> Cell {
        let found = rows.iter().rev().enumerate().find_map(|(row, line)| {
            let col = line.chars().position(|c| c == mark)?;
            Some((col as i32, row as i32))
        });
        found.unwrap()
    }

    /// From `a` to `b`.
    fn way(rows: &[&str]) -> Vec<Node> {
        way_of(Skills::VILLAGER, rows).unwrap()
    }

    fn way_of(skills: Skills, rows: &[&str]) -> Option<Vec<Node>> {
        find_path(&map(rows), spot(rows, 'a'), spot(rows, 'b'), skills)
    }

    fn arrives(skills: Skills, rows: &[&str]) -> bool {
        let way = way_of(skills, rows).unwrap_or_default();
        way.last().is_some_and(|node| node.cell == spot(rows, 'b'))
    }

    fn leads_to(rows: &[&str], mark: char) -> Vec<Mode> {
        let way = way(rows);
        assert_eq!(way.last().unwrap().cell, spot(rows, mark), "{way:?}");
        way.iter().map(|node| node.mode).collect()
    }

    #[test]
    fn he_walks_along_the_floor() {
        let way = way(&[
            "........", //
            ".a...b..", "########",
        ]);
        let cells: Vec<Cell> = way.iter().map(|node| node.cell).collect();
        assert_eq!(cells, [(1, 1), (2, 1), (3, 1), (4, 1), (5, 1)]);
        assert!(way.iter().all(|node| node.mode == Mode::Normal));
    }

    #[test]
    fn he_takes_the_ladder_up_and_down() {
        let up = [
            "..........", //
            "..........",
            "......b...",
            "###o######",
            "...o......",
            "...o......",
            ".a.o......",
            "##########",
        ];
        let modes = leads_to(&up, 'b');
        assert!(modes.iter().all(|&mode| mode == Mode::Normal), "{modes:?}");
        let down = up.map(|row| row.replace('a', "c").replace('b', "a").replace('c', "b"));
        leads_to(&down.each_ref().map(String::as_str), 'b');
    }

    #[test]
    fn he_jumps_on_a_block_and_gets_over_a_pit() {
        let block = [
            ".........", //
            ".........",
            ".........",
            ".....b...",
            ".a...####",
            "#########",
        ];
        assert!(leads_to(&block, 'b').contains(&Mode::Jump));
        let pit = [
            "..........", //
            "..........",
            "..........",
            ".a......b.",
            "####..####",
            "####..####",
            "####..####",
            "..........",
        ];
        leads_to(&pit, 'b');
    }

    #[test]
    fn he_climbs_a_wall_that_is_too_high_for_a_jump() {
        let wall = [
            "...........", //
            "...........",
            "...........",
            "......b....",
            "....#######",
            "....#######",
            "....#######",
            "....#######",
            ".a..#######",
            "###########",
        ];
        assert!(leads_to(&wall, 'b').contains(&Mode::ClimbRight));
    }

    #[test]
    fn he_drops_from_a_ledge() {
        leads_to(
            &[
                "..........", //
                ".a........",
                "####......",
                "####......",
                "####......",
                "####...b..",
                "##########",
            ],
            'b',
        );
    }

    #[test]
    fn he_goes_as_near_as_he_can() {
        // `x` is on the roof of the closed room of `b`.
        leads_to(
            &[
                "......x...", //
                "....#####.",
                "....#.b.#.",
                "....#####.",
                "..........",
                ".a........",
                "##########",
            ],
            'x',
        );
        let shut_in = ["#####", "##a##", "#####", "b...."];
        let grid = map(&shut_in);
        assert_eq!(find_path(&grid, (2, 2), (0, 0), Skills::VILLAGER), None);
    }

    /// `canWallClimb` and `jumpHeight`.
    #[test]
    fn a_mook_climbs_no_walls() {
        let wall = |height: usize| {
            let mut rows = vec![".........", ".........", ".........", "......b.."];
            rows.extend(vec!["....#####"; height - 1]);
            rows.extend([".a..#####", "#########"]);
            rows
        };
        for (skills, highest) in [
            (Skills::VILLAGER, 9),
            (Skills::MOOK, 2),
            (Skills::BOMBER, 3),
            (Skills::SCOUT, 3),
        ] {
            let climbs = (1..10).take_while(|&height| arrives(skills, &wall(height)));
            assert_eq!(climbs.count(), highest, "{skills:?}");
        }
    }

    /// `maxDropDistance`.
    #[test]
    fn a_mook_does_not_drop_from_a_height() {
        let shaft = |height: usize| {
            let mut rows = vec!["..........", ".a........"];
            rows.extend(vec!["####.#####"; height - 1]);
            rows.extend(["####...b..", "##########"]);
            rows
        };
        for (skills, deepest) in [
            (Skills::VILLAGER, 9),
            (Skills::MOOK, 2),
            (Skills::BOMBER, 3),
            (Skills::SCOUT, 1),
        ] {
            let drops = (1..10).take_while(|&height| arrives(skills, &shaft(height)));
            assert_eq!(drops.count(), deepest, "{skills:?}");
        }
    }

    fn modes_of(skills: Skills, rows: &[&str]) -> Vec<Mode> {
        let way = way_of(skills, rows).unwrap();
        way.iter().map(|node| node.mode).collect()
    }

    /// `preferRoofWalking`.
    #[test]
    fn a_hugger_prefers_the_ceiling() {
        let hall = [
            "##########", //
            "........b.",
            ".a........",
            "##########",
        ];
        let modes = modes_of(Skills::HUGGER, &hall);
        assert_eq!(modes[..2], [Mode::Normal, Mode::Jump], "{modes:?}");
        assert!(
            modes[2..].iter().all(|&mode| mode == Mode::Roof),
            "{modes:?}"
        );
        let modes = modes_of(Skills::XENOMORPH, &hall);
        assert!(!modes.contains(&Mode::Roof), "{modes:?}");
    }

    /// `canRoofClimb`: from below around the corners of a slab.
    #[test]
    fn an_alien_gets_on_a_slab_from_below() {
        let rows = [
            "...........", //
            "...........",
            "....b......",
            "...#####...",
            "...#####...",
            "...........",
            "...........",
            ".....a.....",
            "###########",
        ];
        let mirrored = rows.map(|row| row.chars().rev().collect::<String>());
        let mirrored = mirrored.each_ref().map(String::as_str);
        for (rows, climb) in [(rows, Mode::ClimbRight), (mirrored, Mode::ClimbLeft)] {
            assert!(!arrives(Skills::VILLAGER, &rows));
            assert!(arrives(Skills::XENOMORPH, &rows));
            let modes = modes_of(Skills::XENOMORPH, &rows);
            assert!(modes.contains(&Mode::Roof), "{modes:?}");
            assert!(modes.contains(&climb), "{modes:?}");
        }
    }

    /// Down a wall and on under the ceiling at its end.
    #[test]
    fn an_alien_climbs_down_and_around_the_lower_edge() {
        let rows = [
            "............", //
            "............",
            ".a..........",
            "####........",
            "####........",
            "####........",
            "............",
            "............",
        ];
        let grid = map(&rows);
        let way = find_path(&grid, spot(&rows, 'a'), (2, 1), Skills::XENOMORPH).unwrap();
        let modes: Vec<Mode> = way.iter().map(|node| node.mode).collect();
        assert!(modes.contains(&Mode::ClimbLeft), "{modes:?}");
        assert_eq!(way.last().unwrap().mode, Mode::Roof, "{modes:?}");
    }

    /// `canUseLadders` is off.
    #[test]
    fn an_alien_takes_no_ladder() {
        let rows = [
            "..........", //
            "..........",
            "......b...",
            "###o######",
            "...o......",
            "...o......",
            ".a.o......",
            "##########",
        ];
        let takes_it = |skills: Skills| {
            let way = way_of(skills, &rows).unwrap();
            assert_eq!(way.last().unwrap().cell, spot(&rows, 'b'), "{way:?}");
            let rises = |pair: &[Node]| pair[1].cell.1 > pair[0].cell.1;
            way.windows(2)
                .any(|pair| rises(pair) && pair[1].mode == Mode::Normal)
        };
        assert!(takes_it(Skills::VILLAGER));
        assert!(!takes_it(Skills::XENOMORPH), "along the walls of the hole");
    }

    /// `FindPath` from under a ceiling.
    #[test]
    fn an_alien_sets_out_from_a_ceiling() {
        let rows = ["######", "......", "......", "......", "######"];
        for (skills, mode) in [(Skills::HUGGER, Mode::Roof), (Skills::VILLAGER, Mode::Jump)] {
            let way = find_path(&map(&rows), (2, 3), (4, 3), skills).unwrap();
            assert_eq!(way[0].mode, mode);
        }
    }

    /// `roofGCostPleaseDoJumpMultiplier`.
    #[test]
    fn a_jump_to_a_ceiling_costs_a_hugger_little() {
        let grid = map(&["###...", "......", "......", "######"]);
        let jumps = |skills, col| {
            let start = Reached {
                node: Node {
                    cell: (col, 1),
                    mode: Mode::Normal,
                },
                from: None,
                cost: 0,
            };
            let steps = next_steps(&grid, &[start], 0, skills).into_iter();
            let up = steps.filter(|(node, _)| node.cell.1 == 2);
            up.map(|(node, cost)| (node.cell.0 - col, cost))
                .collect::<Vec<_>>()
        };
        assert_eq!(jumps(Skills::HUGGER, 1), [(0, 9), (1, 9), (-1, 9)]);
        assert_eq!(jumps(Skills::HUGGER, 4), [(0, 30), (1, 30), (-1, 30)]);
        assert_eq!(jumps(Skills::XENOMORPH, 4)[0], (0, 30));
    }

    const WALLED: Place = Place {
        feet: Vec2::ZERO,
        grounded: false,
        airborne: true,
        on_wall: true,
        on_roof: false,
    };

    /// The keys for the step between two nodes, `off` the middle of its first cell,
    /// and the node after them.
    fn steers(way: [(Cell, Mode); 2], place: Place, off: Vec2, dt: f32) -> (Keys, usize) {
        let mut agent = PathAgent::new(Skills::XENOMORPH);
        let nodes = way.map(|(cell, mode)| Node { cell, mode });
        agent.follow(Some(nodes.to_vec()));
        agent.at = 1;
        let feet = middle_of(way[0].0) + off - Vec2::new(0.0, TILE * 0.5);
        let grid = map(&["............"; 8]);
        let keys = agent.steer(&grid, &Place { feet, ..place }, dt);
        (keys, agent.at)
    }

    /// `GetMove` for `RoofClimb`.
    #[test]
    fn an_alien_holds_the_keys_to_a_ceiling() {
        use Mode::{ClimbLeft, ClimbRight, Normal, Roof};
        let hanging = Place {
            airborne: false,
            on_wall: false,
            on_roof: true,
            ..WALLED
        };
        let keys = |held: &str| Keys {
            left: held.contains('l'),
            right: held.contains('r'),
            up: held.contains('u'),
            down: held.contains('d'),
            jump: held.contains('j'),
            climb: held.contains('c'),
            ..default()
        };
        let from = (5, 3);
        for (way, place, off, held) in [
            // Around the lower edge of a wall: up to the right, down to the left.
            ([(from, ClimbRight), ((6, 3), Roof)], WALLED, 2.0, "rudc"),
            ([(from, ClimbLeft), ((4, 3), Roof)], WALLED, -2.0, "ludc"),
            // On to the ceiling: he keeps to his wall until he hangs.
            ([(from, ClimbRight), ((5, 4), Roof)], WALLED, 0.0, "rujc"),
            ([(from, ClimbLeft), ((5, 4), Roof)], WALLED, 0.0, "lujc"),
            ([(from, ClimbRight), ((5, 4), Roof)], hanging, 0.0, "lujc"),
            // Off it.
            ([(from, Roof), ((5, 2), Normal)], hanging, 0.0, "ld"),
        ] {
            let found = steers(way, place, Vec2::new(2.0, off), 0.01).0;
            assert_eq!(found, keys(held), "{way:?}");
        }
    }

    /// `CheckWhetherToAdvanceNode`: the cell under the ceiling is not enough.
    #[test]
    fn an_alien_is_on_a_ceiling_when_it_hangs() {
        let way = [((5, 3), Mode::ClimbRight), ((5, 4), Mode::Roof)];
        let up = Vec2::new(0.0, TILE);
        assert_eq!(steers(way, WALLED, up, 0.01).1, 1);
        let hangs = Place {
            on_roof: true,
            ..WALLED
        };
        assert_eq!(steers(way, hangs, up, 0.01).1, 0, "it was the last one");
    }

    /// `timeStuckOnThisNode`: a stop of 0.1 s, but not under a ceiling.
    #[test]
    fn an_alien_that_is_stuck_does_not_let_go_of_a_ceiling() {
        for (mode, holds) in [(Mode::Roof, true), (Mode::Normal, false)] {
            let way = [((5, 3), mode), ((7, 3), mode)];
            let keys = steers(way, WALLED, Vec2::ZERO, 0.65).0;
            assert_eq!(keys.right, holds, "{mode:?}");
        }
    }
}
