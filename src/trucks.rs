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
    unit_in_reach, wall_ahead,
};
use crate::flame_worm::{enemy_step, strike_all};
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::{damage_ground_range, damage_single_cell};
use crate::player::{
    ActiveSpecialBuffs, EnemyExplosion, Player, PlayerFeedback, SPRITE_OFFSET_Y, TERRAIN_HALF,
};
use crate::terrain::{
    OneWayPlatform, OneWayPlatforms, TerrainGrid, move_and_collide, standing_on_one_way_platform,
};
use crate::vehicles::{Engine, Footing, GRAVITY, Lookout, blow_up, is_near};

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
/// `Tank.GetGroundHeight`, from the left ray to the right one.
const RAYS: [f32; 4] = [-24.0, -8.0, 8.0, 24.0];
/// `delayDestroyTime`: it does not break the ground at first.
const LIGHT_TIME: f32 = 4.0;
/// `ShakeBeforeFalling`.
const SHAKE_TIME: f32 = 0.3;
/// `Tank.Land`: from which speed on a fall does which damage.
const FALLS: [(f32, i32); 3] = [(500.0, 90), (340.0, 40), (HARD_FALL, 15)];
const HARD_FALL: f32 = 210.0;
const SOFT_FALL_DAMAGE: i32 = 5;
/// `RunHitUnits`: from which speed on it crushes the enemies, and the hero too.
const CRUSH_SPEEDS: [f32; 2] = [70.0, 220.0];
const CRUSH_UNITS: i32 = 20;
const CRUSH_AT: Vec2 = Vec2::new(0.0, -8.0);
const CRUSH_REACH: [Vec2; 2] = [Vec2::splat(21.0), Vec2::new(18.0, 2.0)];
/// `CrushGroundAbove`.
const HEAD_AT: [Vec2; 2] = [Vec2::new(-16.0, 32.0), Vec2::new(16.0, 32.0)];
const HEAD_REACH: f32 = 17.0;
const HEAD_DAMAGE: i32 = 10;
/// `BounceOnDeath`.
const BOUNCE: f32 = 250.0;
/// `Tank.RunStanding`.
const OUT_OF_MAP: f32 = -40.0;
/// `widthAgainstTerrain`.
const BUMPER: f32 = 32.0;
/// The rays of `Tank.ConstrainToBlocks`, and whether the truck crushes what the
/// ray hits.
const WALL_RAYS: [(f32, bool); 2] = [(22.0, false), (8.0, true)];
const CRUSH_DAMAGE: i32 = 5;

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
#[require(Engine = ENGINE)]
pub struct MookTruck {
    pub hp: i32,
    pub dead: bool,
    pub vel: Vec2,
    order: Order,
    /// Time up to the next trooper.
    delay: f32,
    /// Found at the first moment, like the original does.
    road_end: Option<f32>,
    is_grounded: bool,
    /// `settled`: it has not begun to fall.
    is_settled: bool,
    shake: f32,
    light: f32,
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
            vel: Vec2::ZERO,
            order: Order::Wait(Lookout::default()),
            delay: TROOPER_PAUSE,
            road_end: None,
            is_grounded: true,
            is_settled: true,
            shake: 0.0,
            light: LIGHT_TIME,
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
        self.vel.x = 0.0;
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
                } else if self.is_grounded {
                    self.vel.x = -SPEED;
                }
            }
            Order::Unload { .. }
                if self.is_grounded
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

    /// `DamageGroundBelow`.
    fn press(&mut self, footing: &Footing<4>, grid: &mut TerrainGrid, fb: &mut PlayerFeedback) {
        if self.light > 0.0 {
            return;
        }
        if footing.bears.contains(&true) {
            self.vel.y = 0.0;
        }
        footing.press(footing.bears, grid, fb);
    }

    /// `Tank.RunStanding`. Returns how far it shakes to the side.
    fn stand(
        &mut self,
        feet: &mut Vec2,
        grid: &mut TerrainGrid,
        fb: &mut PlayerFeedback,
        dt: f32,
    ) -> f32 {
        if self.shake > 0.0 {
            self.shake -= dt;
            self.is_settled = false;
            return (self.shake * 60.0).sin() * 1.5;
        }
        let footing = Footing::feel(grid, *feet, RAYS);
        if footing.bears.iter().filter(|bears| !**bears).count() >= 2 {
            self.press(&footing, grid, fb);
        }
        self.is_grounded = feet.y <= footing.ground && self.vel.y <= 0.0;
        if self.is_grounded {
            return 0.0;
        }
        if self.is_settled {
            self.is_settled = false;
            self.shake = SHAKE_TIME;
            return 0.0;
        }
        self.vel.y -= GRAVITY * dt;
        feet.y += self.vel.y * dt;
        if feet.y <= footing.ground {
            feet.y = footing.ground;
            self.land(&footing, grid, fb);
        }
        0.0
    }

    /// `Tank.Land`.
    fn land(&mut self, footing: &Footing<4>, grid: &mut TerrainGrid, fb: &mut PlayerFeedback) {
        let speed = -self.vel.y;
        let hard = FALLS.iter().find(|(from, _)| speed > *from);
        self.hp -= hard.map_or(SOFT_FALL_DAMAGE, |(_, damage)| *damage);
        if hard.is_some() {
            self.press(footing, grid, fb);
        } else {
            self.is_settled = true;
        }
        self.bounces = self.hp > 0;
        self.vel.y = 0.0;
        emit_sfx(&mut fb.sfx, Sfx::CarLand);
        if let Some(camera) = fb.shake.as_deref_mut() {
            camera.add(0.3);
        }
    }

    fn roof(&self, tf: &Transform) -> OneWayPlatform {
        let feet = Self::feet(tf);
        OneWayPlatform {
            min_x: feet.x - HULL_HALF.x,
            max_x: feet.x + HULL_HALF.x,
            top: feet.y + ROOF - if self.dead { WRECK_SAG } else { 0.0 },
        }
    }

    fn cell(&self) -> usize {
        match (self.dead, self.vel.x != 0.0) {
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
        (&mut MookTruck, &mut Engine, &mut Transform, &mut Sprite),
        (Without<Player>, Without<Mook>),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let hero = hero.feet();
    for (mut truck, mut engine, mut tf, mut sprite) in &mut trucks {
        let mut feet = MookTruck::feet(&tf);
        let road_end = *truck.road_end.get_or_insert_with(|| road_end(&grid, feet));
        if !truck.dead && (truck.hp <= 0 || feet.y < OUT_OF_MAP) {
            truck.dead = true;
            truck.is_settled = false;
            truck.vel = Vec2::new(0.0, if truck.bounces { BOUNCE } else { 0.0 });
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
        truck.light -= dt;
        let was_rolling = truck.vel.x != 0.0;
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
        if was_rolling && truck.vel.x == 0.0 {
            emit_sfx(&mut fb.sfx, Sfx::TruckStop);
        }

        let mut step = truck.vel.x * dt;
        if step < 0.0 {
            let wall = WALL_RAYS.iter().find_map(|&(height, crushes)| {
                let from = feet + Vec2::new(0.0, height);
                let (col, row) = wall_ahead(&grid, from, -1.0, BUMPER - step)?;
                Some((col, row, crushes))
            });
            if let Some((col, row, crushes)) = wall {
                let wall = Vec2::new(col as f32, row as f32) * TILE;
                step = (wall.x + TILE * 0.5 + BUMPER - feet.x).clamp(step, 0.0);
                if crushes {
                    let (col, row) = (col as usize, row as usize);
                    damage_single_cell(&mut grid, &mut fb, col, row, wall, CRUSH_DAMAGE);
                }
            }
        }
        feet.x += step;
        let aside = truck.stand(&mut feet, &mut grid, &mut fb, dt);
        if truck.vel.y > 10.0 {
            for at in HEAD_AT {
                damage_ground_range(&mut grid, &mut fb, feet + at, HEAD_REACH, HEAD_DAMAGE);
            }
        }
        if truck.vel.y < -CRUSH_SPEEDS[0] {
            let is_fast = truck.vel.y < -CRUSH_SPEEDS[1];
            let reach = CRUSH_REACH[usize::from(is_fast)];
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                &mut mooks,
                hero.filter(|_| is_fast),
                (CRUSH_UNITS, Vec2::new(0.0, truck.vel.y)),
                |kind, prey| unit_in_reach(feet + CRUSH_AT, reach, prey, kind.unit_size()),
            );
        }
        let at = feet + SPRITE_OFFSET;
        (tf.translation.x, tf.translation.y) = (at.x + aside, at.y);
        truck.roll_time += dt;
        engine.runs = truck.vel.x != 0.0;
        sprite.rect = Some(frame_rect(truck.cell()));
    }
}

/// The hero on the roof of a truck goes along with it, and keeps a part of its
/// speed when he leaves it (`ShiftUnitWithParent`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn ride_trucks(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    platforms: Option<ResMut<OneWayPlatforms>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut roofs: Local<Vec<(Entity, OneWayPlatform)>>,
    mut ride: Local<Vec2>,
    trucks: Query<(Entity, &MookTruck, &Transform), Without<Player>>,
    mut heroes: Query<(&mut Player, &mut Transform)>,
) {
    let Some(mut platforms) = platforms else {
        return;
    };
    if trucks.is_empty() && roofs.is_empty() {
        return;
    }
    let before = std::mem::take(&mut *roofs);
    *roofs = trucks
        .iter()
        .map(|(id, truck, tf)| (id, truck.roof(tf)))
        .collect();
    let mut laid = before.iter().map(|(_, roof)| *roof).collect();
    platforms.lay(&mut laid, roofs.iter().map(|(_, roof)| *roof));
    let Ok((mut hero, mut tf)) = heroes.single_mut() else {
        return;
    };
    let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
    let is_below = |roof: &OneWayPlatform| {
        standing_on_one_way_platform(&[*roof], feet, TERRAIN_HALF.x, !hero.grounded).is_some()
    };
    let old = before.iter().find(|(_, roof)| is_below(roof));
    let new = old.and_then(|(id, _)| roofs.iter().find(|(other, _)| other == id));
    if let (Some((_, old)), Some((_, new))) = (old, new) {
        let shift = Vec2::new(new.min_x - old.min_x, new.top - old.top);
        let (moved, ..) = move_and_collide(&grid, feet, TERRAIN_HALF, shift);
        (tf.translation.x, tf.translation.y) = (moved + Vec2::Y * SPRITE_OFFSET_Y).into();
        *ride = shift / time.delta_secs().max(f32::EPSILON);
    } else {
        let left = std::mem::take(&mut *ride);
        if left.x != 0.0 {
            hero.vel.y += left.y;
            if let Some(buffs) = buffs.as_deref_mut() {
                buffs.blast_x += left.x * 0.5;
            }
        }
    }
}
