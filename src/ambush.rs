//! Aliens that come for the hero: hidden nests (`AlienSpawner`) and attacks from
//! outside of the picture (`AlienTriggerSpawnDoodad`, `AlienSpawnAction`).

use bevy::prelude::*;

use crate::alien_ai::Climber;
use crate::doodads::{
    DoodadSprites, EnemyClock, HeroPlace, Mook, MookExtra, MookKind, spawn_mook_entity,
    spawn_mook_with_vel,
};
use crate::enemies::ground_top_at;
use crate::level::{Doodad, TriggerActionDef, TriggerDef, TriggerKind};
use crate::parallax::{ParallaxCamera, TILE};
use crate::pathing::Cell;
use crate::terrain::TerrainGrid;
use crate::triggers::{corner, view_half};
use crate::vehicles::is_near;
use crate::vfx::next_unit;

/// `DoodadType.AlienSpawner` and `AlienTriggerSpawn`.
pub const NEST: u16 = 45;
const AMBUSH: u16 = 72;

/// `spawningCounter` and `spawningRate`: the time to the first alien of a nest, and
/// from one to the next.
const FIRST: f32 = 0.2;
const EACH: f32 = 1.2;
/// How far outside of the picture a nest wakes up, and where it is seen.
const WAKES_WITHIN: Vec2 = Vec2::new(80.0, 32.0);
const SEEN_WITHIN: Vec2 = Vec2::splat(8.0);
/// `GetNearestPlayer`.
const REACH: Vec2 = Vec2::new(400.0, 200.0);
const NEST_HEIGHT: f32 = 6.0;

/// `CreateAlienSpawnAttack`: how many columns it looks at on each side.
const COLUMNS: i32 = 10;
/// `CreateAlienSpawnAttack`: distance beyond the screen edge when `spawnOffScreen` is set.
const OFFSCREEN_MARGIN: f32 = 64.0;

/// `AlienSpawner`: a place out of which aliens crawl while nobody sees it.
#[derive(Component)]
pub struct Nest {
    kind: MookKind,
    /// The time to the next one.
    wait: f32,
}

pub fn dig_nest(commands: &mut Commands, doodad: &Doodad, at: Vec2) {
    let kinds = [MookKind::AlienXenomorph, MookKind::AlienFaceHugger];
    let kind = kinds[doodad.variant_index(kinds.len())];
    let nest = Nest { kind, wait: FIRST };
    commands.spawn((nest, Transform::from_translation(at.extend(0.0))));
}

/// `AlienSpawner.Update` and `Collapse`.
#[allow(clippy::too_many_arguments)]
pub fn run_nests(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    grid: Res<TerrainGrid>,
    sprites: Res<DoodadSprites>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    hero: HeroPlace,
    mut nests: Query<(Entity, &Transform, &mut Nest)>,
) {
    let Ok(view) = cameras.single() else {
        return;
    };
    let dt = clock.step(&time);
    for (entity, tf, mut nest) in &mut nests {
        let at = tf.translation.truncate();
        let ground = (at / TILE).as_ivec2() - IVec2::Y;
        if !grid.is_solid(ground.x, ground.y) {
            commands.entity(entity).despawn();
            continue;
        }
        if !is_near(view, at, WAKES_WITHIN) || is_near(view, at, SEEN_WITHIN) {
            continue;
        }
        nest.wait -= dt;
        if nest.wait >= 0.0 {
            continue;
        }
        nest.wait += EACH;
        let is_close = |hero: Vec2| (hero - at).abs().cmple(REACH).all();
        if hero.all_feet().into_iter().any(is_close) {
            let feet = at + Vec2::Y * NEST_HEIGHT;
            let alien = spawn_mook_entity(&mut commands, &sprites, feet, nest.kind, false, false);
            commands
                .entity(alien)
                .insert(Climber::roused(nest.kind, at));
        }
    }
}

/// `DirectionEnum` of an attack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// `DirectionEnum.Up` (2): out of the ground below the picture.
    Up,
    /// `DirectionEnum.Down` (3): swooping down from above the top of the picture.
    Down,
    /// `DirectionEnum.Left` (4): from the right / target moving left.
    Left,
    /// `DirectionEnum.Right` (5): from the left / target moving right.
    Right,
}

impl Way {
    pub fn from_raw(dir: i32) -> Self {
        match dir {
            3 => Self::Down,
            4 => Self::Left,
            5 => Self::Right,
            _ => Self::Up,
        }
    }
}

/// `AlienSpawnAction`: aliens that come one after the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ambush {
    pub delay: f32,
    pub target: Cell,
    pub kind: MookKind,
    pub way: Way,
    /// How many are still to come, how often, and the time to the next one.
    pub count: u32,
    pub rate: f32,
    pub wait: f32,
    pub check_screen: bool,
    /// `spawnOffScreen`: spawn 64 px beyond the left/right camera edge.
    pub offscreen: bool,
}

impl Ambush {
    /// `AlienTriggerSpawnDoodad.Setup` for all `sharedObjectsReference.triggerAlienObjects[0..9]`.
    pub fn trigger(doodad: &Doodad) -> Option<TriggerDef> {
        if doodad.dtype != AMBUSH {
            return None;
        }
        let (col, row) = (doodad.x, doodad.y);
        // Exact prefab values from `sharedObjectsReference.triggerAlienObjects`:
        // 3 & 4 are `CallSandwormDoodad` (not `AlienTriggerSpawnDoodad`).
        let (kind, way, count, rate, aside, half, offscreen) = match doodad.variant_index(9) {
            0 => (MookKind::AlienFaceHugger, Way::Up, 2, 1.5, 0, (3, 2), false),
            1 => (MookKind::AlienMelter, Way::Up, 1, 1.5, 0, (3, 2), false),
            2 => (MookKind::AlienMelter, Way::Left, 1, 0.5, 2, (3, 2), false),
            5 => (
                MookKind::AlienMelter,
                Way::Right,
                12,
                0.5,
                -16,
                (1, 5),
                true,
            ),
            6 => (MookKind::AlienMelter, Way::Left, 8, 0.5, 18, (1, 5), true),
            7 => (MookKind::AlienMelter, Way::Right, 4, 0.5, -16, (1, 6), true),
            8 => (MookKind::AlienMelter, Way::Left, 4, 0.5, 18, (1, 6), true),
            _ => return None,
        };
        // `AlienTriggerSpawnDoodad.Setup`: `Up` -> `Area`, `Left` -> `OnScreen`,
        // `Right` leaves `TriggerInfo.type` at default (`Area`).
        let trigger_kind = match way {
            Way::Left => TriggerKind::OnScreen,
            Way::Up | Way::Down | Way::Right => TriggerKind::Area,
        };
        let ambush = Self {
            delay: 0.0,
            target: (col + aside, row),
            kind,
            way,
            count,
            rate,
            wait: 0.0,
            check_screen: false,
            offscreen,
        };
        Some(TriggerDef {
            kind: trigger_kind,
            bottom_left: (col - half.0, row - half.1),
            upper_right: (col + half.0, row + half.1),
            only_once: false,
            needs_brotality: false,
            start_enabled: true,
            actions: vec![TriggerActionDef::Ambush(ambush)],
        })
    }

    /// Whether the next one comes now.
    pub fn is_due(&mut self, dt: f32) -> bool {
        self.wait -= dt;
        let is_due = self.wait < 0.0;
        if is_due {
            self.wait += self.rate;
            self.count -= 1;
        }
        is_due
    }

    /// `TriggerManager.CreateAlienSpawnAttack`.
    pub fn send(
        &self,
        commands: &mut Commands,
        sprites: &DoodadSprites,
        grid: &TerrainGrid,
        view: &Transform,
        rng: &mut u32,
    ) {
        if self.check_screen {
            let at = corner(self.target);
            if !is_near(view, at, Vec2::new(320.0, 80.0)) || is_near(view, at, Vec2::splat(-32.0)) {
                return;
            }
        }
        match self.way {
            Way::Up => {
                let Some(cell) = self.hole(grid, view) else {
                    return;
                };
                let mut feet = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
                if grid.is_solid(cell.0, cell.1 + 1) {
                    feet.y += TILE * 0.5 - 2.0 * self.kind.half().y;
                }
                let alien = spawn_mook_entity(commands, sprites, feet, self.kind, false, false);
                let mind = Climber::sent(self.kind, feet, self.target);
                commands.entity(alien).insert(mind);
            }
            Way::Down => {
                let top = view.translation.y + view_half(view).y;
                let row = ((top + TILE * 0.5) / TILE).floor() as i32 + 1;
                let col = self.target.0 - 1 + (next_unit(rng) * 3.0).floor() as i32;
                let feet = corner((col, row));
                let vel = if self.kind == MookKind::AlienMosquito {
                    Vec2::new(0.0, -60.0)
                } else {
                    Vec2::ZERO
                };
                let alien =
                    spawn_mook_with_vel(commands, sprites, feet, vel, self.kind, false, true);
                if self.kind == MookKind::AlienMosquito {
                    // `AlienMosquito.FlyDownwards(1.25f)`: descend ~75 px into the screen.
                    let hover_y = (self.target.1 as f32 * TILE)
                        .min(feet.y - 75.0)
                        .max(TILE * 4.0);
                    commands
                        .entity(alien)
                        .entry::<MookExtra>()
                        .and_modify(move |mut ex| ex.jetpack_y = hover_y);
                }
            }
            Way::Left | Way::Right => {
                let mut at = corner(self.target);
                if self.offscreen {
                    let half_x = view_half(view).x;
                    at.x = match self.way {
                        Way::Left => view.translation.x + half_x + OFFSCREEN_MARGIN,
                        Way::Right => view.translation.x - half_x - OFFSCREEN_MARGIN,
                        Way::Up | Way::Down => at.x,
                    };
                }
                let feet = at.with_y(ground_top_at(grid, at + Vec2::Y * TILE * 0.5));
                let alien = spawn_mook_entity(commands, sprites, feet, self.kind, false, true);
                let facing = if self.way == Way::Right { 1.0 } else { -1.0 };
                commands
                    .entity(alien)
                    .entry::<Mook>()
                    .and_modify(move |mut m| m.facing = facing);
            }
        }
    }

    /// The nearest cell below the picture that is free and has something to hold on to.
    fn hole(&self, grid: &TerrainGrid, view: &Transform) -> Option<Cell> {
        let bottom = view.translation.y - view_half(view).y;
        let row = (((bottom + TILE * 0.5) / TILE) as i32 - 1).max(0);
        let is_solid = |(col, row): Cell| {
            let is_outside =
                col < 0 || row < 0 || col >= grid.width as i32 || row >= grid.height as i32;
            is_outside || grid.is_solid(col, row)
        };
        let is_hole = |&col: &i32| {
            let around = [
                (col - 1, row),
                (col + 1, row),
                (col, row - 1),
                (col, row + 1),
            ];
            !is_solid((col, row)) && around.into_iter().any(is_solid)
        };
        let middle = self.target.0;
        let mut cols = (0..COLUMNS).flat_map(|i| [middle - i, middle + i]);
        cols.find(is_hole).map(|col| (col, row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pathing::tests::map;

    /// `CreateAlienSpawnAttack`: the nearest hole, the left one of two.
    #[test]
    fn aliens_come_out_of_the_nearest_hole() {
        let hole = |rows: &[&str], bottom: f32| {
            let ambush = Ambush {
                delay: 0.0,
                target: (6, 3),
                kind: MookKind::AlienMelter,
                way: Way::Up,
                count: 1,
                rate: 1.0,
                wait: 0.0,
                check_screen: false,
                offscreen: false,
            };
            let view = Transform::from_xyz(0.0, bottom + 135.0, 0.0);
            ambush.hole(&map(rows), &view)
        };
        let row = 2.0 * TILE - 8.0;
        for (rows, cell) in [
            (["............", "######.#####"], Some((6, 0))),
            (["............", "###.#####.##"], Some((3, 0))),
            (["............", "###.####.###"], Some((8, 0))),
            (["............", "############"], None),
            (["..................", "###############.##"], Some((15, 0))),
            (["..................", "################.#"], None),
        ] {
            assert_eq!(hole(&rows, 0.0), cell, "{rows:?}");
        }
        let floor = [
            "............",
            "............",
            "............",
            "#####.######",
        ];
        assert_eq!(hole(&floor, row - 0.1), Some((5, 0)));
        assert_eq!(hole(&floor, row), Some((6, 1)), "it stands there");
        let free = [
            "............",
            "...........#",
            "............",
            "............",
        ];
        assert_eq!(hole(&free, row), Some((11, 1)), "it hangs");
        assert_eq!(hole(&free, row + TILE), Some((10, 2)), "beside a wall");
    }
}
