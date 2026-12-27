//! Trucks that bring troopers (`MookTruck`, `MookTruckPolyAI`). Some stand on a
//! level from its start, the others come with a `SpawnMooks` event.

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::Shell;
use crate::boss_strikes::Bulk;
use crate::decor::layer;
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, ThrownMook, spawn_mook_with_vel,
};
use crate::flame_worm::enemy_step;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Player, PlayerFeedback};
use crate::terrain::{OneWayPlatform, TerrainGrid};
use crate::vehicles::{Chassis, Engine, Lookout, Roofs, blow_up, is_near};

/// Behind the blocks.
pub const Z_TRUCK: f32 = layer(10.2);
const HEALTH: i32 = 20;
const CELL: Vec2 = Vec2::new(74.0, 64.0);
const FRAME_TIME: f32 = 0.0334;
const WRECK: usize = 2;
/// `SpriteSM.offset`.
const SPRITE_OFFSET: Vec2 = Vec2::new(4.0, 32.0);
/// `BackCollider`.
const HULL_CENTER: Vec2 = Vec2::new(0.0, 23.0);
const HULL_HALF: Vec2 = Vec2::new(29.0, 21.5);
/// Its upper edge is a platform, and it hangs lower on a wreck.
const ROOF: f32 = HULL_CENTER.y + HULL_HALF.y;
const WRECK_SAG: f32 = 2.0;
/// `BounceOnDeath`.
const BOUNCE: f32 = 250.0;
/// `Tank.RunStanding`.
const OUT_OF_MAP: f32 = -40.0;
const SPEED: f32 = 80.0;
/// `CheckNearbyBlocks`, in columns.
const LONGEST_ROAD: i32 = 15;
/// How far beyond the picture it sets out (`LookForEnemy`), and freezes on the
/// way (`DisableWhenOffCamera`).
const START_MARGIN: Vec2 = Vec2::new(128.0, 24.0);
const ACTIVE_MARGIN: Vec2 = Vec2::new(160.0, 128.0);
/// `sightRangeX` and `sightRangeY`.
const SIGHT: Vec2 = Vec2::new(120.0, 20.0);
/// `IsAtActionGridpoint`.
const ARRIVAL: f32 = 4.0;
/// `timeOnSameSpot`.
const PATIENCE: f32 = 2.0;

const TROOPERS: u32 = 7;
const TROOPER_PAUSE: f32 = 0.6;
const TAILGATE: Vec2 = Vec2::new(28.0, 32.0);

const ENGINE: Engine = Engine {
    clip: bro_audio::WORLD_TRUCK_ENGINE[0],
    volume: 0.604,
    pitch: 1.0,
    near: 50.0,
    far: 180.0,
    runs: false,
};

#[derive(Debug, Clone, PartialEq)]
enum Order {
    Wait(Lookout),
    /// To the end of the road. How long it has been in the same column.
    Drive {
        column: i32,
        stuck: f32,
    },
    Unload {
        /// It has met the hero.
        is_alerted: bool,
    },
}

#[derive(Component, Debug, Clone)]
#[require(Engine = ENGINE, Roofs)]
pub struct MookTruck {
    pub hp: i32,
    pub dead: bool,
    pub chassis: Chassis,
    order: Order,
    /// Time up to the next trooper.
    delay: f32,
    /// Found at the first moment, like the original does.
    road_end: Option<f32>,
    /// It is not wrecked by a fall.
    bounces: bool,
    thrown_out: u32,
    roll_time: f32,
}

impl Default for MookTruck {
    fn default() -> Self {
        Self {
            hp: HEALTH,
            dead: false,
            chassis: Chassis::default(),
            order: Order::Wait(Lookout::default()),
            delay: TROOPER_PAUSE,
            road_end: None,
            bounces: true,
            thrown_out: 0,
            roll_time: 0.0,
        }
    }
}

impl MookTruck {
    pub fn feet(tf: &Transform) -> Vec2 {
        tf.translation.truncate() - SPRITE_OFFSET
    }

    /// `MookTruckPolyAI`. True when it throws out a trooper.
    fn think(
        &mut self,
        feet: Vec2,
        road_end: f32,
        hero: Option<Vec2>,
        view: &Transform,
        dt: f32,
    ) -> bool {
        self.chassis.vel.x = 0.0;
        match &mut self.order {
            Order::Wait(lookout) => {
                if lookout.sets_out(feet, view, START_MARGIN, dt) {
                    self.order = Order::Drive {
                        column: cell_of(feet.x),
                        stuck: 0.0,
                    };
                }
            }
            Order::Drive { column, stuck } if is_near(view, feet, ACTIVE_MARGIN) => {
                *stuck += dt;
                if *column != cell_of(feet.x) {
                    (*column, *stuck) = (cell_of(feet.x), 0.0);
                }
                let is_alerted = hero.is_some_and(|hero| {
                    let away = feet - hero;
                    away.x > 0.0 && away.abs().cmple(SIGHT).all()
                });
                if is_alerted || feet.x - road_end < ARRIVAL || *stuck > PATIENCE {
                    self.order = Order::Unload { is_alerted };
                } else if self.chassis.is_grounded {
                    self.chassis.vel.x = -SPEED;
                }
            }
            Order::Unload { .. }
                if self.chassis.is_grounded
                    && self.thrown_out < TROOPERS
                    && is_near(view, feet, ACTIVE_MARGIN) =>
            {
                self.delay -= dt;
                if self.delay < 0.0 {
                    self.delay = TROOPER_PAUSE;
                    self.thrown_out += 1;
                    return true;
                }
            }
            _ => {}
        }
        false
    }

    fn roof(&self, tf: &Transform) -> OneWayPlatform {
        let feet = Self::feet(tf);
        OneWayPlatform {
            min_x: feet.x - HULL_HALF.x,
            max_x: feet.x + HULL_HALF.x,
            top: feet.y + ROOF - if self.dead { WRECK_SAG } else { 0.0 },
            is_floor: false,
        }
    }

    fn cell(&self) -> usize {
        match (self.dead, self.chassis.vel.x != 0.0) {
            (true, _) => WRECK,
            (false, true) => (self.roll_time / FRAME_TIME) as usize % 2,
            (false, false) => 0,
        }
    }
}

impl Bulk for MookTruck {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        (!self.dead).then(|| Shell {
            center: center - SPRITE_OFFSET + HULL_CENTER,
            half: HULL_HALF,
            round: 0.0,
        })
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }
}

fn frame_rect(col: usize) -> Rect {
    let corner = Vec2::new(col as f32 * CELL.x, 0.0);
    Rect::from_corners(corner, corner + CELL)
}

/// `MookTruckPolyAI.CheckNearbyBlocks`: two columns before a pit, a wall or a
/// ceiling that is too low.
fn road_end(grid: &TerrainGrid, feet: Vec2) -> f32 {
    let (col, row) = (cell_of(feet.x), cell_of(feet.y + 4.0));
    let free = (1..LONGEST_ROAD)
        .find(|free| {
            let next = col - free - 2;
            !grid.is_solid(next, row - 1)
                || grid.is_solid(next, row)
                || grid.is_solid(next - 1, row + 2)
        })
        .unwrap_or(LONGEST_ROAD);
    cell_of(feet.x - free as f32 * TILE) as f32 * TILE
}

pub fn spawn_truck(commands: &mut Commands, sprites: &DoodadSprites, feet: Vec2, z: f32) -> Entity {
    let sprite = Sprite {
        image: sprites.mook_truck.clone(),
        rect: Some(frame_rect(0)),
        custom_size: Some(CELL),
        ..default()
    };
    let at = (feet + SPRITE_OFFSET).extend(z);
    commands
        .spawn((
            MookTruck::default(),
            sprite,
            Transform::from_translation(at),
        ))
        .id()
}

/// `MookTruck`, `MookTruckPolyAI`, and `Tank.RunMovement`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn drive_trucks(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<MookTruck>)>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut trucks: Query<
        (
            &mut MookTruck,
            &mut Engine,
            &mut Roofs,
            &mut Transform,
            &mut Sprite,
        ),
        (Without<Player>, Without<Mook>),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let hero = hero.feet();
    for (mut truck, mut engine, mut roofs, mut tf, mut sprite) in &mut trucks {
        let mut feet = MookTruck::feet(&tf);
        let road_end = *truck.road_end.get_or_insert_with(|| road_end(&grid, feet));
        if !truck.dead && (truck.hp <= 0 || feet.y < OUT_OF_MAP) {
            truck.dead = true;
            truck.chassis.is_settled = false;
            truck.chassis.vel = Vec2::new(0.0, if truck.bounces { BOUNCE } else { 0.0 });
            let sprites = sprites.as_deref();
            blow_up(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites,
                &mut mooks,
                feet,
            );
            feet.y += 4.0;
        }
        // `DisableWhenOffCamera`.
        if cameras
            .single()
            .is_ok_and(|view| !is_near(view, feet, ACTIVE_MARGIN))
        {
            engine.runs = false;
            continue;
        }
        let was_rolling = truck.chassis.vel.x != 0.0;
        if !truck.dead
            && let Ok(view) = cameras.single()
            && truck.think(feet, road_end, hero, view, dt)
            && let Some(sprites) = sprites.as_deref()
        {
            let is_alerted = truck.order == Order::Unload { is_alerted: true };
            let vel = Vec2::new(55.0 + (truck.thrown_out % 4) as f32 * 15.0, 150.0);
            let (kind, at) = (MookKind::Regular, feet + TAILGATE);
            let trooper =
                spawn_mook_with_vel(&mut commands, sprites, at, vel, kind, false, is_alerted);
            commands.entity(trooper).insert(ThrownMook::rolling());
            if is_alerted {
                emit_sfx(&mut fb.sfx, Sfx::MookAlert);
            }
        }
        if was_rolling && truck.chassis.vel.x == 0.0 {
            emit_sfx(&mut fb.sfx, Sfx::TruckStop);
        }

        truck.chassis.roll(&mut feet, &mut grid, &mut fb, dt);
        let (aside, damage) = truck.chassis.stand(&mut feet, &mut grid, &mut fb, dt);
        if damage > 0 {
            truck.hp -= damage;
            truck.bounces = truck.hp > 0;
        }
        truck.chassis.crush(
            feet,
            &mut commands,
            &mut grid,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            &mut mooks,
            hero,
        );
        let at = feet + SPRITE_OFFSET;
        (tf.translation.x, tf.translation.y) = (at.x + aside, at.y);
        truck.roll_time += dt;
        engine.runs = truck.chassis.vel.x != 0.0;
        roofs.0 = vec![truck.roof(&tf)];
        sprite.rect = Some(frame_rect(truck.cell()));
    }
}
