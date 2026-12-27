//! Drill carriers (`DrillCarrier`): they dig a shaft from below the level up to
//! its ground, open their doors, and throw troopers out.

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, ThrownMook, spawn_mook_with_vel,
    unit_in_reach, wall_ahead,
};
use crate::flame_worm::{enemy_step, strike_all};
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::damage_ground_range;
use crate::player::{EnemyExplosion, Player, PlayerFeedback};
use crate::terrain::{TerrainGrid, Z_TERRAIN};
use crate::vehicles::{Armor, Engine, GRAVITY, OUT_OF_MAP, blow_up, is_near};

/// Behind the ground, so that it is seen only in its shaft.
pub const Z_DRILL_CARRIER: f32 = Z_TERRAIN - 5.0;
const HEALTH: i32 = 40;
const CELL: Vec2 = Vec2::new(64.0, 96.0);
/// The row of the sheet, and that of the tracks.
const ROW_TOP: f32 = 32.0;
const TRACKS_TOP: f32 = 122.0;
const TRACKS_CELL: Vec2 = Vec2::new(64.0, 22.0);
const TRACKS_FRAMES: usize = 4;
const DRILL_CELL: Vec2 = Vec2::new(64.0, 16.0);
const DRILL_FRAMES: usize = 3;
const FRAME_TIME: f32 = 0.0334;
/// `SpriteSM.offset`, and the places of the drill and the tracks.
const SPRITE_OFFSET: Vec2 = Vec2::new(0.0, 30.0);
const DRILL_AT: Vec2 = Vec2::new(0.0, 67.9);
const TRACKS_AT: Vec2 = Vec2::new(0.0, -23.0);
/// The columns of the sheet: the wreck, and one with open doors.
const WRECK: usize = 6;
const OPEN_WRECK: usize = 7;
/// `Colliders`: the roof, the floor, and the tracks, with their halves.
const WALLS: [(Vec2, Vec2); 3] = [
    (Vec2::new(0.0, 52.0), Vec2::new(24.0, 8.0)),
    (Vec2::new(0.0, 4.0), Vec2::new(27.0, 8.0)),
    (Vec2::new(0.0, -8.0), Vec2::new(24.0, 20.0)),
];

/// `FindLowestGroundPoint`.
const START: f32 = -64.0;
/// It looks at the ground this far to both sides, and stands 12 px deep in it.
const SIDE: f32 = 32.0;
const DEPTH: f32 = 12.0;
/// It looks at its sides only above this height.
const LOWEST_LOOK: f32 = 16.0;
const SPEED: f32 = 40.0;
/// `CreateActivateAction`.
const HALF_WIDTH: f32 = 16.0;
/// `DisableWhenOffCamera`.
const ACTIVE_MARGIN: Vec2 = Vec2::new(160.0, 128.0);
/// How far it may be above its place when it stops.
const SLACK: f32 = 24.0;
const SNAP: f32 = 8.0;

/// `HitUnits`.
const CRUSH_DAMAGE: i32 = 20;
const CRUSH_AT: Vec2 = Vec2::new(0.0, 66.0);
const CRUSH_REACH: Vec2 = Vec2::new(24.0, 8.0);
/// `DamageGround`, in turn: the places and the range.
const DIG_DAMAGE: i32 = 10;
const EDGES: ([Vec2; 2], f32) = ([Vec2::new(-8.0, 60.0), Vec2::new(8.0, 60.0)], 9.0);
const TIP: ([Vec2; 1], f32) = ([Vec2::new(0.0, 72.0)], 4.0);

const TROOPERS: u32 = 8;
const TROOPER_PAUSE: f32 = 0.5;
/// 32 px up in the original, where the head of our trooper is in the roof.
const DOOR: Vec2 = Vec2::new(8.0, 25.0);
/// Whether a wall is ahead: the height, and the length from the other door.
const WALL_RAY: f32 = 24.0;
const WALL_REACH: f32 = 64.0;
/// `spawnFrame`.
const FLASH_TIME: f32 = 0.0444;
/// `BounceOnDeath`.
const DEATH_BOUNCE: f32 = 125.0;

const ENGINE: Engine = Engine {
    clip: bro_audio::WORLD_DRILL[0],
    volume: 0.173,
    pitch: 0.9,
    near: 120.0,
    far: 250.0,
    runs: false,
};

enum State {
    Waits,
    /// The time since the start, and how often it has bitten the ground.
    Drills {
        time: f32,
        bites: u32,
    },
    /// The time since the stop, and how many troopers are out.
    Stands {
        time: f32,
        thrown: u32,
    },
    /// Its speed, and the column of the sheet.
    Falls {
        speed: f32,
        frame: usize,
    },
}

#[derive(Component)]
#[require(Engine = ENGINE)]
pub struct DrillCarrier {
    pub feet: Vec2,
    /// `targetY`.
    target: f32,
    armor: Armor,
    state: State,
    /// Those that it covers while it stands.
    cells: Vec<(i32, i32)>,
    drill: Entity,
    tracks: Entity,
}

/// A ray down: the top of the first block below the cell of `from`.
fn ground_below(grid: &TerrainGrid, from: Vec2, reach: f32) -> Option<f32> {
    let (col, row) = (cell_of(from.x), cell_of(from.y));
    let rows = (0..row).rev().filter(|&row| grid.is_solid(col, row));
    let top = |row: i32| (row as f32 + 0.5) * TILE;
    rows.map(top).next().filter(|top| from.y - top <= reach)
}

pub fn spawn_drill_carrier(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    feet: Vec2,
    z: f32,
) -> Entity {
    let ground = [-SIDE, SIDE].iter().fold(feet.y, |ground, side| {
        let from = Vec2::new(feet.x + side, ground + 24.0);
        ground_below(grid, from, 48.0).map_or(ground, |top| top.max(ground))
    });
    let feet = Vec2::new(feet.x, START);
    let body = Sprite {
        image: sprites.drill_carrier.clone(),
        rect: Some(frame_rect(0)),
        ..default()
    };
    let at = Transform::from_translation((feet + SPRITE_OFFSET).extend(z));
    let carrier = commands.spawn((body, at)).id();
    let mut part = |image: &Handle<Image>, at: Vec2, z: f32| {
        let sprite = Sprite::from_image(image.clone());
        let at = Transform::from_translation((at - SPRITE_OFFSET).extend(z));
        let part = (sprite, at, Visibility::Hidden, ChildOf(carrier));
        commands.spawn(part).id()
    };
    let drill = part(&sprites.drill_top, DRILL_AT, 0.001);
    let tracks = part(&sprites.drill_carrier, TRACKS_AT, 0.002);
    commands.entity(carrier).insert(DrillCarrier {
        feet,
        target: ground - DEPTH,
        armor: Armor::new(HEALTH),
        state: State::Waits,
        cells: vec![],
        drill,
        tracks,
    });
    carrier
}

fn frame_rect(col: usize) -> Rect {
    let corner = Vec2::new(col as f32 * CELL.x, ROW_TOP);
    Rect::from_corners(corner, corner + CELL)
}

/// The doors open, and a light flashes at every throw (`SetSpawnFrame`).
fn door_frame(time: f32) -> usize {
    let opening = (time / FRAME_TIME) as usize;
    if opening < 3 {
        return opening;
    }
    let throws = (time / TROOPER_PAUSE).floor().min(TROOPERS as f32);
    let (first, since) = if throws < 1.0 {
        (2, time - 3.0 * FRAME_TIME)
    } else {
        (5, time - throws * TROOPER_PAUSE)
    };
    match first - (since / FLASH_TIME) as i32 {
        5 | 1 => 4,
        2..=4 => 3,
        _ => 5,
    }
}

impl DrillCarrier {
    fn falls(&self) -> bool {
        matches!(self.state, State::Falls { .. })
    }

    fn shells(&self) -> [Shell; 3] {
        WALLS.map(|(center, half)| Shell {
            center: self.feet + center,
            half,
            round: 0.0,
        })
    }

    fn frame(&self) -> usize {
        match self.state {
            State::Waits | State::Drills { .. } => 0,
            State::Stands { time, .. } => door_frame(time),
            State::Falls { frame, .. } => frame,
        }
    }

    /// `CheckTargetY`: it stops lower where the ground beside it is lower.
    fn aim(&mut self, grid: &TerrainGrid) {
        for side in [-SIDE, SIDE] {
            let at = self.feet + Vec2::new(side, 24.0);
            let (col, row) = (cell_of(at.x), cell_of(at.y));
            let is_low = |row: &i32| (*row as f32 - 0.5) * TILE <= at.y + 32.0;
            let mut above = (row + 1..).take_while(is_low);
            if above.any(|row| grid.is_solid(col, row)) {
                continue;
            }
            let from = at + Vec2::new(0.0, 24.0);
            if let Some(ground) = ground_below(grid, from, 80.0) {
                self.target = self.target.min(ground - DEPTH);
            }
        }
    }

    /// `CheckDislodged`.
    fn is_held(&self, grid: &TerrainGrid) -> bool {
        let ground = [-SIDE, SIDE].map(|side| {
            let from = self.feet + Vec2::new(side, 16.0);
            ground_below(grid, from, 32.0)
        });
        match ground {
            [Some(left), Some(right)] => left.max(right) >= self.feet.y,
            _ => false,
        }
    }

    /// `StopDrilling`: its roof and its floor bear from now on.
    fn stop(&mut self, grid: &mut TerrainGrid) {
        if (self.feet.y - self.target).abs() < SNAP {
            self.feet.y = self.target;
        }
        for Shell { center, half, .. } in self.shells() {
            let cells = |middle: f32, half: f32| {
                let near = cell_of(middle - half)..=cell_of(middle + half);
                near.filter(move |&cell| (cell as f32 * TILE - middle).abs() < half)
            };
            for row in cells(center.y, half.y) {
                let cols = cells(center.x, half.x);
                self.cells.extend(cols.map(|col| (col, row)));
            }
        }
        grid.caged.extend(&self.cells);
        self.state = State::Stands {
            time: 0.0,
            thrown: 0,
        };
    }

    fn fall(&mut self, grid: &mut TerrainGrid, speed: f32, frame: usize) {
        for cell in self.cells.drain(..) {
            grid.caged.remove(&cell);
        }
        self.state = State::Falls { speed, frame };
    }

    /// `FireWeapon`: the feet and the speed of a trooper, who are counted from 1.
    fn throw(&self, grid: &TerrainGrid, count: u32) -> (Vec2, Vec2) {
        let is_blocked = |side: f32| {
            let from = self.feet + Vec2::new(-side * DOOR.x, WALL_RAY);
            wall_ahead(grid, from, side, WALL_REACH).is_some()
        };
        let mut side = if count % 2 == 1 { 1.0 } else { -1.0 };
        if is_blocked(side) && !is_blocked(-side) {
            side = -side;
        }
        let at = self.feet + Vec2::new(side * DOOR.x, DOOR.y);
        let speed = 100.0 + (count % 5) as f32 * 25.0;
        (at, Vec2::new(side * speed, 150.0))
    }
}

/// The blows to the carriers.
pub fn strike_drill_carriers(mut blows: Blows, mut carriers: Query<&mut DrillCarrier>) {
    let mut carriers: Vec<_> = carriers.iter_mut().filter(|c| !c.falls()).collect();
    let shells: Vec<_> = carriers.iter().flat_map(|c| c.shells()).collect();
    for (i, damage) in blows.at(&shells) {
        carriers[i / WALLS.len()].armor.take(damage);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_drill_carriers(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<DrillCarrier>)>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut carriers: Query<
        (
            Entity,
            &mut DrillCarrier,
            &mut Engine,
            &mut Transform,
            &mut Sprite,
        ),
        (Without<Player>, Without<Mook>),
    >,
    mut parts: Query<(&mut Sprite, &mut Visibility), Without<DrillCarrier>>,
) {
    let (Some(dt), Ok(view), Some(sprites)) =
        (enemy_step(&fb, &time), cameras.single(), sprites.as_deref())
    else {
        return;
    };
    let hero = hero.feet();
    for (entity, mut carrier, mut engine, mut tf, mut sprite) in &mut carriers {
        carrier.armor.cool(dt);
        let feet = carrier.feet;
        if carrier.armor.hp <= 0 && !carrier.falls() {
            let frame = match carrier.state {
                State::Stands { time, .. } if time >= 2.0 * FRAME_TIME => OPEN_WRECK,
                _ => WRECK,
            };
            carrier.fall(&mut grid, DEATH_BOUNCE, frame);
            blow_up(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                Some(sprites),
                &mut mooks,
                feet,
            );
        }
        let mut shake = 0.0;
        match &mut carrier.state {
            State::Waits => {
                let (low, high) = (START, carrier.target);
                let middle = Vec2::new(feet.x, (low + high) * 0.5);
                let half = Vec2::new(HALF_WIDTH, (high - low) * 0.5);
                if is_near(view, middle, half) {
                    carrier.state = State::Drills {
                        time: 0.0,
                        bites: 0,
                    };
                }
            }
            State::Drills { time, bites } => {
                *time += dt;
                let beat = (*time / FRAME_TIME) as u32;
                let bites = std::mem::replace(bites, beat)..beat;
                shake = (*time * 60.0).sin();
                if feet.y > LOWEST_LOOK {
                    carrier.aim(&grid);
                }
                carrier.feet.y += SPEED * dt;
                let feet = carrier.feet;
                let crushes = strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    Some(sprites),
                    &mut mooks,
                    hero,
                    (CRUSH_DAMAGE, Vec2::new(0.0, SPEED)),
                    |kind, prey| {
                        unit_in_reach(feet + CRUSH_AT, CRUSH_REACH, prey, kind.unit_size())
                    },
                );
                if crushes && let Ok((mut drill, _)) = parts.get_mut(carrier.drill) {
                    drill.image = sprites.drill_top_bloody.clone();
                }
                for bite in bites {
                    let (places, range): (&[Vec2], f32) = if bite % 2 == 1 {
                        (&EDGES.0, EDGES.1)
                    } else {
                        (&TIP.0, TIP.1)
                    };
                    for at in places {
                        let at = feet + at;
                        damage_ground_range(
                            &mut commands,
                            &mut grid,
                            &mut fb,
                            at,
                            range,
                            DIG_DAMAGE,
                        );
                    }
                }
                if feet.y > carrier.target + SLACK {
                    carrier.fall(&mut grid, 0.0, 0);
                } else if feet.y >= carrier.target {
                    carrier.stop(&mut grid);
                    emit_sfx(&mut fb.sfx, Sfx::DrillStop);
                }
            }
            State::Stands { .. } if !is_near(view, feet, ACTIVE_MARGIN) => {}
            State::Stands { time, thrown } => {
                *time += dt;
                let due = ((*time / TROOPER_PAUSE) as u32).min(TROOPERS);
                let count = std::mem::replace(thrown, due) + 1..=due;
                for count in count {
                    let (at, vel) = carrier.throw(&grid, count);
                    let kind = MookKind::Regular;
                    let trooper =
                        spawn_mook_with_vel(&mut commands, sprites, at, vel, kind, false, false);
                    commands.entity(trooper).insert(ThrownMook::rolling());
                    emit_sfx(&mut fb.sfx, Sfx::DrillThrow);
                }
                if feet.y > LOWEST_LOOK && !carrier.is_held(&grid) {
                    let frame = carrier.frame();
                    carrier.fall(&mut grid, 0.0, frame);
                }
            }
            State::Falls { speed, .. } => {
                *speed -= GRAVITY * dt;
                carrier.feet.y += *speed * dt;
                if feet.y < OUT_OF_MAP {
                    commands.entity(entity).try_despawn();
                }
            }
        }

        let at = carrier.feet + SPRITE_OFFSET;
        (tf.translation.x, tf.translation.y) = (at.x + shake, at.y);
        sprite.rect = Some(frame_rect(carrier.frame()));
        let drilled = match carrier.state {
            State::Drills { time, .. } => Some((time / FRAME_TIME) as usize),
            _ => None,
        };
        engine.runs = drilled.is_some();
        for (part, top, cell, frames) in [
            (carrier.drill, 0.0, DRILL_CELL, DRILL_FRAMES),
            (carrier.tracks, TRACKS_TOP, TRACKS_CELL, TRACKS_FRAMES),
        ] {
            if let Ok((mut sprite, mut visibility)) = parts.get_mut(part) {
                *visibility = drilled.map_or(Visibility::Hidden, |_| Visibility::Inherited);
                let col = drilled.unwrap_or(0) % frames;
                let corner = Vec2::new(col as f32 * cell.x, top);
                sprite.rect = Some(Rect::from_corners(corner, corner + cell));
            }
        }
    }
}
