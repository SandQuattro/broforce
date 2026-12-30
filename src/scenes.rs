//! What the people of a level do in its scenes (`CharacterAction`,
//! `ExecuteFunctionAction`, `PolymorphicAI.RunQueue`).

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::doodads::wall_ahead;
use crate::parallax::TILE;
use crate::pathing::Cell;
use crate::terrain::TerrainGrid;
use crate::triggers::hero_cell;

/// The cell where the level places him. Its events call him by that.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Role(pub Cell);

/// `ExecuteFunctionAction`: a function of the object itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    /// Of an elevator.
    GoUp,
    /// Of an elevator (`Elevator` or `GiantElevator`).
    GoDown,
    /// He is gone without a trace.
    DestroyUnit,
    /// `Unit.QuietDeath`: turns a living mook silently into a corpse on the ground.
    QuietDeath,
    /// `Mook.Death()`: kills a mook with death vocal and leaves a corpse.
    Death,
    /// `Mook.Gib()`: instantly gibs a mook into gore chunks.
    Gib,
    /// `AlienMinibossSandWorm.Activate` / `AlarmSystem.Activate` / `WallOfGuns.Activate`.
    Activate,
    /// `AlienMinibossSandWorm.Deactivate`: resets and disables a worm until activated.
    Deactivate,
    /// `RollingBoulder.Launch`: launches a waiting rolling boulder (`Trap(13|14)`).
    Launch,
}

impl Call {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "GoUp" => Some(Self::GoUp),
            "GoDown" => Some(Self::GoDown),
            "DestroyUnit" | "DestroyCharacter" => Some(Self::DestroyUnit),
            "QuietDeath" => Some(Self::QuietDeath),
            "Death" => Some(Self::Death),
            "Gib" => Some(Self::Gib),
            "Activate" => Some(Self::Activate),
            "Deactivate" => Some(Self::Deactivate),
            "Launch" => Some(Self::Launch),
            _ => None,
        }
    }
}

/// `CharacterCommand` with its `EnemyActionType`. The times are in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    Wait(f32),
    Fire(f32),
    Move(Cell),
    /// `CharacterCommandType.Move`: navigate via `PathAgent` (used by climbing aliens).
    Path(Cell),
    /// `EnemyActionType.LookForEnemy`: scan for heroes or NPC enemies and alert if seen.
    Look,
    /// `EnemyActionType.GreetPlayer`: greeting voice clip + exclamation bubble.
    Greet,
    /// `EnemyActionType.QuestionMark`: confused vocal + `?` bubble.
    Question,
    /// The column to look at.
    Face(i32, f32),
    /// `EnemyActionType.UseSpecial` (e.g. Satan laughing in `"Zoom Crucifix"`).
    Special(f32),
    /// `EnemyActionType.PlaySpecialSound`: plays the unit's special vocal cue.
    SpecialSound,
    Alert,
    Panic(f32),
    /// `EnemyActionType.Laugh`: mocking laugh vocal + `!` bubble.
    Laugh,
    Idle,
}

impl Order {
    /// A word of the level file, such as `face:26,2.0`.
    pub fn parse(word: &str) -> Option<Self> {
        let (name, values) = word.split_once(':').unwrap_or((word, ""));
        let (first, second) = values.split_once(',').unwrap_or((values, ""));
        Some(match name {
            "wait" => Self::Wait(first.parse().ok()?),
            "fire" => Self::Fire(first.parse().ok()?),
            "move" => Self::Move((first.parse().ok()?, second.parse().ok()?)),
            "path" => Self::Path((first.parse().ok()?, second.parse().ok()?)),
            "look" => Self::Look,
            "greet" => Self::Greet,
            "question" => Self::Question,
            "face" => Self::Face(first.parse().ok()?, second.parse().ok()?),
            "special" => Self::Special(first.parse().ok()?),
            "sound" => Self::SpecialSound,
            "alert" => Self::Alert,
            "panic" => Self::Panic(first.parse().ok()?),
            "laugh" => Self::Laugh,
            "idle" => Self::Idle,
            _ => return None,
        })
    }
}

/// Whoever has it obeys the level and does not think for himself, also far from
/// the picture.
#[derive(Component, Debug, Clone, Default)]
pub struct Acting {
    orders: VecDeque<Order>,
    /// The time of the current order, how long he has run against a wall, and how
    /// long he has been in this cell.
    clock: f32,
    at_wall: f32,
    on_spot: f32,
    cell: Cell,
    pub is_alerted: bool,
}

/// How the unit stands.
#[derive(Debug, Clone, Copy)]
pub struct Stance {
    pub feet: Vec2,
    pub facing: f32,
    pub grounded: bool,
    /// `HalfWidth` of an enemy. Others do not notice a wall.
    pub half_width: Option<f32>,
}

/// The keys of the unit in this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Deed {
    /// Left, right, or none.
    pub side: f32,
    /// He holds the trigger.
    pub fires: bool,
    /// `UseSpecial` (e.g. Satan laughing).
    pub special: bool,
    /// He presses the key for a jump: a dog, or an undead bomber.
    pub leaps: bool,
    /// `GreetPlayer`: alert voice + exclamation bubble.
    pub greets: bool,
    /// `PlaySpecialSound`: special sound cue (e.g. undead bomber scream).
    pub special_sound: bool,
    /// `Panic`, for so long.
    pub panics: Option<f32>,
    /// `QuestionMark`: confused bubble + vocal.
    pub questions: bool,
    /// `Laugh`: laugh vocal + alert bubble.
    pub laughs: bool,
}

impl Acting {
    pub fn new(orders: Vec<Order>) -> Self {
        Self {
            orders: orders.into(),
            ..default()
        }
    }

    pub fn front(&self) -> Option<Order> {
        self.orders.front().copied()
    }

    pub fn pop_front(&mut self) -> Option<Order> {
        (self.clock, self.at_wall, self.on_spot) = (0.0, 0.0, 0.0);
        self.orders.pop_front()
    }

    pub fn is_empty(&self) -> bool {
        self.orders.is_empty()
    }

    /// `GetInput` and `RunQueue`. None: he is free again.
    pub fn step(&mut self, grid: &TerrainGrid, stance: Stance, dt: f32) -> Option<Deed> {
        /// `FacePoint` ends this much later than it says.
        const LOOKS_ON: f32 = 0.05;
        /// How near to the middle of the column a villager stops, how long an
        /// enemy runs against a wall, and how long anybody stays in one cell.
        const VILLAGER_REACH: f32 = 4.0;
        const WALL_TIME: f32 = 0.3;
        const SPOT_TIME: f32 = 2.0;
        /// `waistHeight` and how far ahead `IsBlockedForward` looks.
        const WAIST: Vec2 = Vec2::new(0.0, 6.0);
        const WALL_REACH: f32 = 2.0;

        let order = *self.orders.front()?;
        let Stance {
            feet,
            facing,
            grounded,
            half_width,
        } = stance;
        self.clock += dt;
        let cell = hero_cell(feet);
        let mut deed = Deed::default();
        let is_done = match order {
            Order::Wait(time) => self.clock >= time,
            Order::Fire(time) => {
                deed.fires = grounded;
                self.clock >= time
            }
            Order::Special(time) => {
                deed.special = grounded;
                self.clock >= time
            }
            Order::Face(col, time) => {
                let side = (col - cell.0).signum() as f32;
                if grounded && side == -facing {
                    deed.side = side;
                }
                self.clock > time + LOOKS_ON
            }
            Order::Move((col, row)) | Order::Path((col, row)) => {
                let way = col as f32 * TILE - feet.x;
                if grounded && way.abs() > 1.0 {
                    deed.side = way.signum();
                }
                let meets_wall = |half_width| {
                    wall_ahead(grid, feet + WAIST, facing, half_width + WALL_REACH).is_some()
                };
                if half_width.is_some_and(meets_wall) {
                    self.at_wall += dt;
                }
                self.on_spot += dt;
                if cell != self.cell {
                    (self.cell, self.on_spot) = (cell, 0.0);
                }
                let reach = half_width.unwrap_or(VILLAGER_REACH);
                way.abs() < reach && cell.1 == row
                    || self.at_wall > WALL_TIME
                    || self.on_spot > SPOT_TIME
            }
            Order::Look => true,
            Order::Greet => {
                deed.greets = true;
                true
            }
            Order::SpecialSound => {
                deed.special_sound = true;
                true
            }
            Order::Question => {
                deed.questions = true;
                true
            }
            Order::Alert => {
                self.is_alerted = true;
                true
            }
            Order::Panic(time) => {
                deed.panics = Some(time);
                true
            }
            Order::Laugh => {
                deed.laughs = true;
                true
            }
            Order::Idle => {
                self.is_alerted = false;
                true
            }
        };
        if is_done {
            self.orders.pop_front();
            (self.clock, self.at_wall, self.on_spot) = (0.0, 0.0, 0.0);
        }
        Some(deed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// A floor of 20 cells with a wall in the column 12.
    fn hall() -> TerrainGrid {
        let mut grid = TerrainGrid {
            width: 20,
            height: 8,
            cells: vec![vec![0; 20]; 8],
            back: vec![vec![0; 20]; 8],
            ..default()
        };
        grid.cells[2].fill(1);
        grid.cells[3][12] = 1;
        grid
    }

    fn at(col: i32) -> Stance {
        Stance {
            feet: Vec2::new(col as f32 * TILE, 40.0),
            facing: 1.0,
            grounded: true,
            half_width: Some(6.0),
        }
    }

    /// The unit runs with 60 px/s until it is free. What it did in every frame.
    fn play(orders: &[Order], stance: &mut Stance) -> Vec<Deed> {
        let grid = hall();
        let mut acting = Acting::new(orders.to_vec());
        let mut deeds = Vec::new();
        while let Some(deed) = acting.step(&grid, *stance, DT) {
            assert!(deeds.len() < 1000, "it never ends");
            if deed.side != 0.0 {
                stance.facing = deed.side;
                stance.feet.x = (stance.feet.x + deed.side * 60.0 * DT).min(12.0 * TILE - 14.0);
            }
            deeds.push(deed);
        }
        deeds
    }

    fn seconds(deeds: &[Deed]) -> f32 {
        deeds.len() as f32 * DT
    }

    #[test]
    fn orders_follow_each_other_and_last_their_time() {
        let deeds = play(&[Order::Wait(0.5), Order::Fire(1.0)], &mut at(5));
        assert!((seconds(&deeds) - 1.5).abs() < 0.05, "{}", seconds(&deeds));
        let (waits, fires) = deeds.split_at(31);
        assert!(waits[..29].iter().all(|deed| *deed == Deed::default()));
        assert!(fires.iter().all(|deed| deed.fires));
        assert!((seconds(fires) - 1.0).abs() < 0.05);
    }

    #[test]
    fn he_turns_to_a_column_and_looks_there() {
        let mut stance = at(5);
        let deeds = play(&[Order::Face(2, 0.2)], &mut stance);
        assert_eq!(stance.facing, -1.0);
        assert_eq!(deeds.iter().filter(|deed| deed.side != 0.0).count(), 1);
        assert!((seconds(&deeds) - 0.25).abs() < 0.03);
        let deeds = play(&[Order::Face(2, 0.2)], &mut stance);
        assert!(deeds.iter().all(|deed| deed.side == 0.0));
    }

    #[test]
    fn he_runs_to_a_cell() {
        let mut stance = at(5);
        let deeds = play(&[Order::Move((8, 3))], &mut stance);
        let gap = 8.0 * TILE - stance.feet.x;
        assert!((4.0..6.0).contains(&gap), "{gap}");
        assert!(deeds[..deeds.len() - 1].iter().all(|deed| deed.side == 1.0));
    }

    #[test]
    fn a_wall_ends_the_way_of_an_enemy_sooner_than_that_of_a_villager() {
        let runs = 5.0 * TILE / 60.0;
        for (half_width, waits) in [(Some(6.0), 0.3), (None, 2.0)] {
            let mut stance = Stance {
                half_width,
                ..at(6)
            };
            let deeds = play(&[Order::Move((15, 3))], &mut stance);
            let time = seconds(&deeds) - runs;
            assert!((time - waits).abs() < 0.35, "{half_width:?}: {time}");
        }
    }

    #[test]
    fn in_the_air_he_neither_runs_nor_turns_nor_fires() {
        let grid = hall();
        for order in [Order::Move((8, 3)), Order::Face(2, 1.0), Order::Fire(1.0)] {
            let stance = Stance {
                grounded: false,
                ..at(5)
            };
            let deed = Acting::new(vec![order]).step(&grid, stance, DT);
            assert_eq!(deed, Some(Deed::default()), "{order:?}");
        }
    }

    #[test]
    fn he_panics_while_he_obeys_the_next_order() {
        let deeds = play(&[Order::Panic(1.0), Order::Move((8, 3))], &mut at(5));
        assert_eq!(deeds[0].panics, Some(1.0));
        assert_eq!((deeds[1].side, deeds[1].panics), (1.0, None));
    }

    #[test]
    fn he_is_on_guard_until_he_becomes_idle() {
        let grid = hall();
        let orders = vec![Order::Alert, Order::Wait(0.1), Order::Idle];
        let mut acting = Acting::new(orders);
        acting.step(&grid, at(5), DT);
        assert!(acting.is_alerted);
        while acting.step(&grid, at(5), DT).is_some() {}
        assert!(!acting.is_alerted);
    }

    #[test]
    fn greet_and_special_sound_fire_once_and_advance_queue() {
        assert_eq!(Order::parse("greet"), Some(Order::Greet));
        assert_eq!(Order::parse("sound"), Some(Order::SpecialSound));
        let deeds = play(
            &[Order::Greet, Order::SpecialSound, Order::Wait(0.05)],
            &mut at(5),
        );
        assert!(deeds[0].greets && !deeds[0].special_sound);
        assert!(deeds[1].special_sound && !deeds[1].greets);
        assert!(deeds[2..].iter().all(|d| !d.greets && !d.special_sound));
    }
}
