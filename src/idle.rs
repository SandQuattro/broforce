//! `PolymorphicAI.DoIdleThink`: what an enemy does while nobody bothers him.

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::doodads::MookKind;
use crate::hanging::{cell_of, chance};
use crate::hearing::{Doubt, Doubts, is_behind};
use crate::parallax::TILE;
use crate::pathing::{Cell, cell_at};
use crate::terrain::TerrainGrid;

/// `TestVanDammeAnim.halfWidth`.
const HALF_WIDTH: f32 = 6.0;

/// The queue of steps of a calm enemy (`actionQueue`).
#[derive(Component, Clone, Debug, Default)]
pub struct Idle {
    /// Where he was when he calmed down (`SetupAvailableGridPoints`).
    post: Option<f32>,
    steps: VecDeque<Step>,
    rolls: u32,
    /// The cells of a pig, which it does not choose again.
    home: Vec<Cell>,
    /// What he does after a sound.
    doubts: Option<Doubts>,
    /// A question mark appears over him.
    pub asks: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Wait(f32),
    /// To the centre of a column.
    Walk(i32),
    /// Turns to a side.
    Face(f32),
    /// A pig runs to a cell, or for two seconds in one place.
    Trot {
        to: Cell,
        last: Cell,
        time: f32,
    },
}

impl Idle {
    /// Sends him to `x`. He goes on with his usual steps there.
    pub fn walk_to(&mut self, x: f32) {
        self.post = Some(x);
        self.steps = VecDeque::from([Step::Walk(cell_of(x))]);
    }

    /// Gives up the current walk, as in front of a wall.
    pub fn give_up(&mut self) {
        if !matches!(self.steps.front(), Some(Step::Trot { .. })) {
            self.steps.pop_front();
        }
    }

    /// `PolymorphicAI.Reassess`: he stays where he calms down.
    pub fn forget(&mut self) {
        self.post = None;
        self.steps.clear();
        self.doubts = None;
    }

    pub fn rest(&mut self, time: f32) {
        self.steps = VecDeque::from([Step::Wait(time)]);
    }

    /// `PolymorphicAI.HearSound` of one who is not alerted.
    pub fn hear(&mut self, sound: Vec2, feet: Vec2, facing: f32, seed: f32) {
        self.doubts = Some(match self.doubts.take() {
            None => Doubts::of_enemy(sound, feet, seed),
            Some(old) if old.turns() || !is_behind(sound, feet, facing) => old,
            Some(_) => Doubts::turning(sound, feet, seed),
        });
    }

    /// `MentalState.Suspicious`.
    pub fn is_suspicious(&self) -> bool {
        self.doubts.is_some()
    }

    /// The direction of the walk, 0 while he stands.
    pub fn step(
        &mut self,
        dt: f32,
        time: f32,
        grid: &TerrainGrid,
        kind: MookKind,
        feet: Vec2,
        facing: &mut f32,
    ) -> f32 {
        if let Some(doubts) = &mut self.doubts {
            if doubts.is_over() {
                doubts.think(*facing, feet.x + time);
            }
            match doubts.step(dt) {
                Some(Doubt::Ask) => self.asks = true,
                Some(Doubt::Face(side)) => *facing = side,
                _ => {}
            }
            return 0.0;
        }
        if self.steps.is_empty() && kind == MookKind::Pig {
            self.think_as_pig(time, grid, feet);
        } else if self.steps.is_empty() {
            self.think(time, grid, kind, feet, *facing);
        }
        while let Some(step) = self.steps.front_mut() {
            match step {
                Step::Wait(left) => {
                    *left -= dt;
                    if *left > 0.0 {
                        return 0.0;
                    }
                }
                Step::Walk(col) => {
                    let gap = *col as f32 * TILE - feet.x;
                    if gap.abs() >= HALF_WIDTH {
                        *facing = gap.signum();
                        return *facing;
                    }
                }
                Step::Face(side) => *facing = *side,
                Step::Trot { to, last, time } => {
                    let here = cell_at(feet);
                    if here != *last {
                        (*last, *time) = (here, 0.0);
                    }
                    *time += dt;
                    let gap = to.0 as f32 * TILE - feet.x;
                    let is_there = gap.abs() < 4.0 && here.1 == to.1;
                    // `timeOnSameSpot`.
                    if !is_there && *time < 2.0 {
                        if gap.abs() <= 1.0 {
                            return 0.0;
                        }
                        *facing = gap.signum();
                        return *facing;
                    }
                }
            }
            self.steps.pop_front();
        }
        0.0
    }

    /// `AnimalAI.DoIdleThink`.
    fn think_as_pig(&mut self, time: f32, grid: &TerrainGrid, feet: Vec2) {
        let here = cell_at(feet);
        if self.home.is_empty() {
            let cols = free_cells(grid, here, 2, false).into_iter();
            self.home = cols.map(|col| (col, here.1)).collect();
        }
        self.rolls = self.rolls.wrapping_add(1);
        let seed = feet.x + time + self.rolls as f32 * 1.7;
        let to = self.home[(chance(seed + 0.6) * self.home.len() as f32) as usize];
        let run = Step::Trot {
            to,
            last: here,
            time: 0.0,
        };
        self.steps
            .extend([Step::Wait(0.5 + 3.0 * chance(seed)), run]);
    }

    fn think(&mut self, time: f32, grid: &TerrainGrid, kind: MookKind, feet: Vec2, facing: f32) {
        // `patrolBlocksRadius`.
        let reach = if kind == MookKind::AlienBrute { 4 } else { 2 };
        // A blast or a rope may have taken him away.
        let far = (reach + 1) as f32 * TILE;
        let post = *self.post.insert(match self.post {
            Some(x) if (x - feet.x).abs() <= far => x,
            _ => feet.x,
        });
        let is_crawler = matches!(kind, MookKind::AlienFaceHugger | MookKind::AlienMelter);
        let (col, row) = (cell_of(post), cell_of(feet.y + 1.0));
        let hangs = is_crawler && !grid.is_solid(col, row - 1) && grid.is_solid(col, row + 1);
        let cells = free_cells(grid, (col, row), reach, hangs);
        let here = cell_of(feet.x);
        let mut roll = || {
            self.rolls = self.rolls.wrapping_add(1);
            chance(feet.x + time + self.rolls as f32 * 1.7)
        };
        // `GetNewGridPoint`.
        let other_than = |from: i32, gap: i32, roll: f32| {
            let there: Vec<i32> = cells
                .iter()
                .copied()
                .filter(|col| (col - from).abs() > gap)
                .collect();
            let i = (roll * there.len() as f32) as usize;
            there.get(i).copied()
        };
        let steps = &mut self.steps;
        if is_crawler {
            // `FacehuggerAI`: short rests between runs from side to side.
            let mut last = other_than(here, 0, roll()).unwrap_or(here);
            steps.push_back(Step::Walk(last));
            let mut round = 0;
            while round < 3 + (roll() * 12.0) as u32 {
                round += 1;
                steps.push_back(Step::Wait(0.2));
                if roll() > 0.5 {
                    let far = other_than(last, 1, roll());
                    last = far.or(other_than(last, 0, roll())).unwrap_or(last);
                    steps.push_back(Step::Walk(last));
                }
            }
            return;
        }
        // `minIdleWaitDuration` and `maxIdleWaitDuration`.
        let longest = match kind {
            MookKind::Scout => 0.6,
            MookKind::AlienBrute => 0.75,
            MookKind::BigGuy => 0.8,
            _ => 1.0,
        };
        let wait = |roll: f32| Step::Wait(0.3 + (longest - 0.3) * roll);
        // `alwaysLookAround`: he turns back before a wait and after a walk.
        let looks_back = kind == MookKind::BigGuy;
        let mut round = 0;
        while round < 3 + (roll() * 3.0) as u32 {
            round += 1;
            if roll() > 0.5 {
                let col = other_than(here, 0, roll()).unwrap_or(here);
                steps.push_back(Step::Walk(col));
                if looks_back && (col - here) as f32 * facing > 0.0 {
                    steps.extend([wait(roll()), Step::Face(-facing), wait(roll())]);
                }
            } else {
                if looks_back {
                    steps.push_back(Step::Face(-facing));
                }
                steps.push_back(wait(roll()));
            }
        }
        // `SuicideAI` and `SkinlessMookAI`: `UseSpecial2`, which does nothing.
        if (kind.is_bomber() || kind == MookKind::Skinless) && roll() < 0.2 {
            steps.push_back(Step::Wait(1.5));
        }
    }
}

/// `SetupAvailableGridPoints`: the columns around `col` where he has a floor and
/// room for two cells. One who hangs needs a ceiling, room below, and the next
/// column.
fn free_cells(grid: &TerrainGrid, (col, row): Cell, reach: i32, hangs: bool) -> Vec<i32> {
    let solid = |col: i32, row: i32| grid.is_solid(col, row);
    let base = if hangs { 1 } else { -1 };
    let free = |side: i32| {
        move |&col: &i32| {
            solid(col, row + base)
                && !solid(col, row)
                && !solid(col, row - base)
                && !(hangs && solid(col + side, row))
        }
    };
    let left = (col - reach..col).rev().take_while(free(-1));
    let right = (col + 1..=col + reach).take_while(free(1));
    left.chain([col]).chain(right).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FACING: f32 = 1.0;

    /// Row 1 above a floor, with a hole at 3, a wall at 14 and a low ceiling
    /// at 23.
    fn floor() -> TerrainGrid {
        let mut cells = vec![vec![0; 40]; 5];
        cells[0].fill(1);
        cells[0][3] = 0;
        cells[1][14] = 1;
        cells[2][23] = 1;
        TerrainGrid {
            width: 40,
            height: 5,
            back: cells.clone(),
            cells,
            ..default()
        }
    }

    /// The steps of 400 thoughts in the middle of column `col`.
    fn thoughts(kind: MookKind, col: i32) -> Vec<Vec<Step>> {
        let grid = floor();
        let mut idle = Idle::default();
        let feet = Vec2::new(col as f32 * TILE, 8.0);
        let mut think = |i| {
            idle.steps.clear();
            idle.think(i as f32 * 0.7, &grid, kind, feet, FACING);
            idle.steps.iter().copied().collect()
        };
        (0..400).map(&mut think).collect()
    }

    fn waits(thoughts: &[Vec<Step>]) -> (f32, f32) {
        let waits = thoughts.iter().flatten().filter_map(|step| match step {
            Step::Wait(time) => Some(*time),
            _ => None,
        });
        waits.fold((f32::MAX, 0.0), |(a, b), t| (a.min(t), b.max(t)))
    }

    fn columns(thoughts: &[Vec<Step>]) -> Vec<i32> {
        let mut columns: Vec<i32> = thoughts
            .iter()
            .flatten()
            .filter_map(|step| match step {
                Step::Walk(col) => Some(*col),
                _ => None,
            })
            .collect();
        columns.sort();
        columns.dedup();
        columns
    }

    #[test]
    fn he_walks_only_where_he_can_stand() {
        use MookKind::{AlienBrute, AlienFaceHugger, Regular};
        for (kind, col, cells) in [
            (Regular, 30, vec![28, 29, 31, 32]),
            (AlienBrute, 30, vec![26, 27, 28, 29, 31, 32, 33, 34]),
            (AlienFaceHugger, 30, vec![28, 29, 30, 31, 32]),
            // The hole, the wall and the low ceiling.
            (Regular, 5, vec![4, 6, 7]),
            (Regular, 12, vec![10, 11, 13]),
            (Regular, 24, vec![25, 26]),
        ] {
            assert_eq!(columns(&thoughts(kind, col)), cells, "{kind:?} {col}");
        }
        // Over the hole he has nowhere to go from his own cell.
        let mut grid = floor();
        grid.cells[0].fill(0);
        assert_eq!(free_cells(&grid, (20, 1), 2, false), [20]);
        // One who hangs keeps a column away from a wall.
        grid.cells[4].fill(1);
        grid.cells[3][12] = 1;
        assert_eq!(free_cells(&grid, (10, 3), 2, true), [9, 8, 10]);
    }

    #[test]
    fn every_kind_waits_as_long_as_its_prefab_says() {
        use MookKind::*;
        for (kind, longest) in [
            (Regular, 1.0),
            (Undead, 1.0),
            (Scout, 0.6),
            (AlienBrute, 0.75),
            (BigGuy, 0.8),
            (AlienFaceHugger, 0.2),
            (AlienMelter, 0.2),
            (Suicide, 1.5),
            (Skinless, 1.5),
        ] {
            let shortest = f32::min(longest, 0.3);
            let (short, long) = waits(&thoughts(kind, 30));
            assert!((shortest..shortest + 0.02).contains(&short), "{kind:?}");
            assert!((longest - 0.02..=longest).contains(&long), "{kind:?}");
        }
    }

    #[test]
    fn a_pig_rests_and_runs_to_one_of_its_cells() {
        let grid = floor();
        let mut idle = Idle::default();
        let (mut waits, mut cells) = (vec![], vec![]);
        for i in 0..400 {
            // It does not choose other cells where a panic has left it.
            let col = if i == 0 { 5 } else { 30 };
            idle.forget();
            idle.think_as_pig(i as f32 * 0.7, &grid, Vec2::new(col as f32 * TILE, 8.0));
            let [Step::Wait(wait), Step::Trot { to, .. }] = *idle.steps.make_contiguous() else {
                panic!("{:?}", idle.steps);
            };
            waits.push(wait);
            cells.push(to);
        }
        waits.sort_by(f32::total_cmp);
        assert!((0.5..0.52).contains(&waits[0]) && (3.48..=3.5).contains(&waits[399]));
        cells.sort();
        cells.dedup();
        assert_eq!(cells, [(4, 1), (5, 1), (6, 1), (7, 1)]);
    }

    /// It is there within 4 px in the right row; below its cell it stands.
    #[test]
    fn a_pig_knows_when_it_is_there() {
        for (x, row, dir, goes_on) in [
            (-20.0, 1, 1.0, true),
            (4.5, 1, -1.0, true),
            (3.5, 1, 0.0, false),
            (3.5, 2, -1.0, true),
            (-1.5, 2, 1.0, true),
            (0.5, 2, 0.0, true),
        ] {
            let (to, mut facing) = ((30, 1), 0.0);
            let run = Step::Trot {
                to,
                last: to,
                time: 0.0,
            };
            let mut idle = Idle {
                steps: [run, Step::Wait(1.0)].into(),
                ..default()
            };
            let feet = Vec2::new(30.0 * TILE + x, row as f32 * TILE - 8.0);
            let went = idle.step(0.1, 0.0, &floor(), MookKind::Pig, feet, &mut facing);
            assert_eq!((went, facing), (dir, dir), "{x} {row}");
            let runs = matches!(idle.steps[0], Step::Trot { .. });
            assert_eq!(runs, goes_on, "{x} {row}");
        }
    }

    /// `alwaysLookAround` of `ZMookBigGuy`.
    #[test]
    fn only_a_big_guy_looks_back() {
        for thought in thoughts(MookKind::Regular, 30) {
            assert!(!thought.iter().any(|step| matches!(step, Step::Face(_))));
            assert!((3..=5).contains(&thought.len()));
        }
        for thought in thoughts(MookKind::BigGuy, 30) {
            for pair in thought.windows(2) {
                match pair {
                    [Step::Face(side), next] => {
                        assert_eq!(*side, -FACING);
                        assert!(matches!(next, Step::Wait(_)));
                    }
                    [Step::Walk(col), next] if *col > 30 => {
                        assert!(matches!(next, Step::Wait(_)), "{next:?}");
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn he_goes_where_he_is_sent() {
        let grid = floor();
        let mut idle = Idle::default();
        let (mut feet, mut facing) = (Vec2::new(30.0 * TILE, 8.0), 1.0);
        idle.walk_to(20.0 * TILE);
        loop {
            let dir = idle.step(0.01, 0.0, &grid, MookKind::Regular, feet, &mut facing);
            if dir == 0.0 {
                break;
            }
            feet.x += dir;
        }
        assert_eq!((feet.x, facing), (325.0, -1.0));
    }
}
