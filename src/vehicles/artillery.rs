//! Mobile artillery trucks (`MookArtilleryTruck`, `MookArtilleryTruckPolyAI`):
//! they roll forward onto clear ground, unfold their heavy mortar cannon across
//! 59 frames, turn toward the hero, and fire 3-shell arcing `HeavyShell` volleys.

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{DoodadSprites, HeroPlace, Mook, MookExtra, Z_ENEMY_BULLET, nearest};
use crate::enemies::EnemyRocket;
use crate::flame_worm::enemy_step;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Player, PlayerFeedback};
use crate::terrain::{OneWayPlatform, TerrainGrid};
use crate::vehicles::{
    Armor, Chassis, Engine, Lookout, OUT_OF_MAP, Roofs, blow_up, is_near, wreck_at,
};
use crate::vfx::next_unit;

const HEALTH: i32 = 25;
const CELL: Vec2 = Vec2::new(64.0, 96.0);
const ROLL_FRAME_TIME: f32 = 0.0334;
const UNFOLD_FRAME_TIME: f32 = 0.02;
const FIRE_FRAME_TIME: f32 = 0.0334;
const TURN_FRAME_TIME: f32 = 0.067;
/// `SpriteSM` `anchor = 7` (bottom-center), `offset = (0, -1)` -> center at `y = 47`.
const SPRITE_OFFSET: Vec2 = Vec2::new(0.0, 47.0);
/// `BackCollider` (`(0, 31) + (0, -5)`, `size (32, 46)`),
/// `FrontCollider` (`(-18, 31) + (8, -9)`, `size (18, 42)`),
/// `BonnetCollider` (`(-18, 31) + (-3, -12)`, `size (14, 24)`).
const BACK_CENTER: Vec2 = Vec2::new(0.0, 26.0);
const BACK_HALF: Vec2 = Vec2::new(16.0, 23.0);
const FRONT_CENTER: Vec2 = Vec2::new(-10.0, 22.0);
const FRONT_HALF: Vec2 = Vec2::new(9.0, 21.0);
const BONNET_CENTER: Vec2 = Vec2::new(-21.0, 19.0);
const BONNET_HALF: Vec2 = Vec2::new(7.0, 12.0);
const ROOF_TOP: f32 = BACK_CENTER.y + BACK_HALF.y;
const WRECK_SAG: f32 = 2.0;
const BOUNCE: f32 = 250.0;
const SPEED: f32 = 80.0;
const LONGEST_ROAD: i32 = 15;
const ARRIVAL: f32 = 6.0;
const PATIENCE: f32 = 2.0;
/// `MookArtilleryTruckPolyAI`: `sightRangeX = 256`, `sightRangeY = 128`,
/// `sightDelay = 0.25`, `attackTime = 0.8`.
const SIGHT: Vec2 = Vec2::new(256.0, 128.0);
const SIGHT_DELAY: f32 = 0.25;
const VOLLEY_PAUSE: f32 = 3.0;
const SHELLS_PER_VOLLEY: u8 = 3;
/// `SortOfFollow.IsItSortOfVisible(pos + (0, 16), 48, 12)`.
const START_MARGIN: Vec2 = Vec2::new(48.0, 12.0);
const ACTIVE_MARGIN: Vec2 = Vec2::new(160.0, 128.0);

/// Row indices of `Artillery_truck` (`4096×512`, `64×96` cells):
/// row 0 = idle/rolling/unfold (`0..=59`), row 2 = firing (`0..=11`),
/// row 3 = turning (`0..=4`), row 4 = death (`0` folded, `1` unfolded).
const ROW_UNFOLD: f32 = 0.0;
const ROW_FIRE: f32 = 2.0 * CELL.y;
const ROW_TURN: f32 = 3.0 * CELL.y;
const ROW_DEATH: f32 = 4.0 * CELL.y;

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
    Drive { column: i32, stuck: f32 },
    Alert { cooldown: f32 },
}

#[derive(Component, Debug, Clone)]
#[require(Engine = ENGINE, Roofs)]
pub struct MookArtilleryTruck {
    pub armor: Armor,
    pub dead: bool,
    pub chassis: Chassis,
    pub facing: f32,
    order: Order,
    road_end: Option<f32>,
    bounces: bool,
    roll_time: f32,
    pub unfold_frame: usize,
    pub firing: bool,
    firing_frame: usize,
    fire_count: u8,
    frame_counter: f32,
    turn_frame: usize,
    turn_flip: bool,
    target_pos: Vec2,
    has_already_fired: bool,
    rng: u32,
}

impl Default for MookArtilleryTruck {
    fn default() -> Self {
        Self {
            armor: Armor::new(HEALTH),
            dead: false,
            chassis: Chassis::default(),
            facing: -1.0,
            order: Order::Wait(Lookout::default()),
            road_end: None,
            bounces: true,
            roll_time: 0.0,
            unfold_frame: 0,
            firing: false,
            firing_frame: 0,
            fire_count: 0,
            frame_counter: 0.0,
            turn_frame: 0,
            turn_flip: false,
            target_pos: Vec2::ZERO,
            has_already_fired: false,
            rng: 0xA171_311E,
        }
    }
}

impl MookArtilleryTruck {
    pub fn feet(tf: &Transform) -> Vec2 {
        tf.translation.truncate() - SPRITE_OFFSET
    }

    fn shells(&self, feet: Vec2) -> [Shell; 3] {
        let sign = -self.facing;
        [
            Shell {
                center: feet + BACK_CENTER,
                half: BACK_HALF,
                round: 0.0,
            },
            Shell {
                center: feet + Vec2::new(FRONT_CENTER.x * sign, FRONT_CENTER.y),
                half: FRONT_HALF,
                round: 0.0,
            },
            Shell {
                center: feet + Vec2::new(BONNET_CENTER.x * sign, BONNET_CENTER.y),
                half: BONNET_HALF,
                round: 0.0,
            },
        ]
    }

    fn roof(&self, feet: Vec2) -> OneWayPlatform {
        let sag = if self.dead { WRECK_SAG } else { 0.0 };
        OneWayPlatform {
            min_x: feet.x - 24.0,
            max_x: feet.x + 24.0,
            top: feet.y + ROOF_TOP - sag,
            is_floor: false,
        }
    }

    /// `MookArtilleryTruckPolyAI.CheckNearbyBlocks`.
    fn road_end(&mut self, grid: &TerrainGrid, feet: Vec2) -> f32 {
        *self.road_end.get_or_insert_with(|| {
            let col = cell_of(feet.x);
            let row = cell_of(feet.y + 4.0);
            let steps = (3..=LONGEST_ROAD + 1).find(|&k| {
                !grid.is_solid(col - k, row - 1)
                    || grid.is_solid(col - k, row)
                    || grid.is_solid(col - k - 1, row + 2)
            });
            feet.x - (steps.map_or(LONGEST_ROAD, |k| k - 2) as f32) * TILE
        })
    }

    fn can_see_hero(feet: Vec2, facing: f32, hero: Vec2) -> bool {
        let delta = hero - (feet + Vec2::new(0.0, 32.0));
        delta.x * facing >= 0.0 && delta.x.abs() <= SIGHT.x && delta.y.abs() <= SIGHT.y
    }

    /// `MookArtilleryTruck.AnimateIdle`: returns `Some((muzzle, vel))` on frame 6
    /// of each shot in the 3-shell volley.
    fn step_cannon(
        &mut self,
        feet: Vec2,
        fb: &mut PlayerFeedback,
        dt: f32,
    ) -> Option<(Vec2, Vec2)> {
        if !self.firing {
            return None;
        }
        self.frame_counter += dt;
        if self.frame_counter <= FIRE_FRAME_TIME {
            return None;
        }
        if self.unfold_frame < 59 {
            self.frame_counter -= UNFOLD_FRAME_TIME;
            if self.unfold_frame < 30 {
                self.unfold_frame += 2;
            } else {
                self.unfold_frame += 1;
            }
            if self.unfold_frame == 1 || self.unfold_frame == 2 {
                emit_sfx(&mut fb.sfx, Sfx::ArtilleryUnfold);
            }
            return None;
        }
        self.frame_counter -= FIRE_FRAME_TIME;
        self.firing_frame += 1;
        let mut shot = None;
        if self.firing_frame == 6 {
            let mut power = 0.7 + next_unit(&mut self.rng) * 0.2;
            if self.target_pos.x > 0.0 {
                let dx = (self.target_pos.x - feet.x).abs();
                let dy = self.target_pos.y - feet.y;
                power = (0.2 + dx / 180.0 + dy / 300.0).max(0.5);
            }
            let spread = 0.85 + next_unit(&mut self.rng) * 0.3;
            let muzzle = Vec2::new(feet.x + self.facing * 9.0, feet.y + 68.0);
            let vel = Vec2::new(self.facing * 150.0 * power * spread, 150.0 * power);
            emit_sfx(&mut fb.sfx, Sfx::ArtilleryFire);
            shot = Some((muzzle, vel));
        }
        if self.firing_frame >= 12 {
            self.firing_frame = 0;
            self.fire_count += 1;
            if self.fire_count >= SHELLS_PER_VOLLEY {
                self.firing = false;
                self.fire_count = 0;
            }
        }
        shot
    }

    fn step_turn(&mut self, dt: f32) -> bool {
        let want_flip = self.facing > 0.0;
        if self.turn_flip != want_flip {
            self.frame_counter += dt;
            if self.frame_counter > TURN_FRAME_TIME {
                self.frame_counter -= TURN_FRAME_TIME;
                self.turn_frame += 1;
                if self.turn_frame > 4 {
                    self.turn_frame = 3;
                    self.turn_flip = want_flip;
                }
            }
            true
        } else if self.turn_frame > 0 {
            self.frame_counter += dt;
            if self.frame_counter > TURN_FRAME_TIME {
                self.frame_counter -= TURN_FRAME_TIME;
                self.turn_frame -= 1;
            }
            self.turn_frame > 0
        } else {
            false
        }
    }

    fn frame_rect(&self) -> Rect {
        let (col, row_y) = if self.dead {
            (usize::from(self.unfold_frame > 46), ROW_DEATH)
        } else if self.turn_frame > 0 {
            (self.turn_frame.min(4), ROW_TURN)
        } else if self.firing && self.unfold_frame >= 59 {
            (self.firing_frame.min(11), ROW_FIRE)
        } else if self.unfold_frame > 0 {
            (self.unfold_frame.min(63), ROW_UNFOLD)
        } else if self.chassis.vel.x.abs() > 1.0 {
            (
                ((self.roll_time / ROLL_FRAME_TIME) as usize) % 2,
                ROW_UNFOLD,
            )
        } else {
            (0, ROW_UNFOLD)
        };
        let corner = Vec2::new(col as f32 * CELL.x, row_y);
        Rect::from_corners(corner, corner + CELL)
    }
}

pub fn spawn_artillery_truck(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    z: f32,
) -> Entity {
    let mut truck = MookArtilleryTruck::default();
    truck.rng ^= (feet.x.to_bits().wrapping_mul(31)) ^ feet.y.to_bits();
    let sprite = Sprite {
        image: sprites.artillery_truck.clone(),
        rect: Some(truck.frame_rect()),
        custom_size: Some(CELL),
        ..default()
    };
    let at = (feet + SPRITE_OFFSET).extend(z);
    commands
        .spawn((truck, sprite, Transform::from_translation(at)))
        .id()
}

pub fn strike_artillery_trucks(
    mut blows: Blows,
    mut trucks: Query<(Entity, &mut MookArtilleryTruck, &Transform)>,
) {
    let mut live: Vec<(Entity, &mut MookArtilleryTruck, Vec2)> = Vec::new();
    let mut targets: Vec<(Entity, i32, Shell)> = Vec::new();
    let mut owners: Vec<usize> = Vec::new();
    for (entity, truck, tf) in &mut trucks {
        if truck.dead {
            continue;
        }
        let feet = MookArtilleryTruck::feet(tf);
        let idx = live.len();
        let hp = truck.armor.hp;
        for shell in truck.shells(feet) {
            targets.push((entity, hp, shell));
            owners.push(idx);
        }
        live.push((entity, truck.into_inner(), feet));
    }
    if targets.is_empty() {
        return;
    }
    for (i, damage, at) in blows.at_bodies(&targets) {
        live[owners[i]].1.armor.take(damage);
        emit_sfx(&mut blows.fb.sfx, Sfx::TileBreakStone);
        crate::vfx::emit_vfx(
            &mut blows.fb.vfx,
            crate::vfx::VfxEvent::BarrelSparks { pos: at },
        );
    }
}

/// `MookArtilleryTruck` and `MookArtilleryTruckPolyAI`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn drive_artillery_trucks(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<MookArtilleryTruck>)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut trucks: Query<
        (
            Entity,
            &mut MookArtilleryTruck,
            &mut Transform,
            &mut Sprite,
            &mut Engine,
            &mut Roofs,
        ),
        (Without<Player>, Without<Mook>, Without<ParallaxCamera>),
    >,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let view = cameras.single().ok();
    let heroes = hero.all_feet();

    for (entity, mut truck_mut, mut tf, mut sprite, mut engine, mut roofs) in &mut trucks {
        let truck = &mut *truck_mut;
        let mut feet = MookArtilleryTruck::feet(&tf);
        truck.armor.cool(dt);
        if !truck.dead && (truck.armor.hp <= 0 || feet.y < OUT_OF_MAP) {
            truck.dead = true;
            truck.firing = false;
            truck.chassis.is_settled = false;
            truck.chassis.vel = Vec2::new(0.0, if truck.bounces { BOUNCE } else { 0.0 });
            truck.bounces = false;
            let wreck = wreck_at(feet);
            if let Some(booms) = enemy_booms.as_deref_mut() {
                booms.write(EnemyExplosion {
                    pos: wreck.pos,
                    radius: wreck.units.kill,
                    damage: wreck.damage,
                });
            }
            blow_up(&mut commands, &mut fb, wreck);
            feet.y += 4.0;
        }

        let mut shot = None;
        if !truck.dead {
            let hero_feet = nearest(heroes.iter().copied(), feet);
            let road_end = truck.road_end(&grid, feet);
            truck.chassis.vel.x = 0.0;
            let turning = truck.step_turn(dt);
            if !turning {
                let mut next_order = None;
                match &mut truck.order {
                    Order::Wait(lookout) => {
                        if let Some(hf) = hero_feet
                            && MookArtilleryTruck::can_see_hero(feet, truck.facing, hf)
                        {
                            next_order = Some(Order::Alert {
                                cooldown: SIGHT_DELAY,
                            });
                        } else if view.is_some_and(|v| {
                            lookout.sets_out(feet + Vec2::new(0.0, 16.0), v, START_MARGIN, dt)
                        }) {
                            next_order = Some(Order::Drive {
                                column: cell_of(feet.x),
                                stuck: 0.0,
                            });
                        }
                    }
                    Order::Drive { column, stuck } => {
                        let visible = view.is_none_or(|v| is_near(v, feet, ACTIVE_MARGIN));
                        if visible {
                            *stuck += dt;
                            if *column != cell_of(feet.x) {
                                (*column, *stuck) = (cell_of(feet.x), 0.0);
                            }
                            let sees = hero_feet.is_some_and(|hf| {
                                MookArtilleryTruck::can_see_hero(feet, truck.facing, hf)
                            });
                            if sees || feet.x <= road_end + ARRIVAL || *stuck > PATIENCE {
                                next_order = Some(Order::Alert {
                                    cooldown: SIGHT_DELAY,
                                });
                            } else if truck.chassis.is_grounded && truck.unfold_frame == 0 {
                                truck.chassis.vel.x = -SPEED;
                                truck.roll_time += dt;
                            }
                        }
                    }
                    Order::Alert { cooldown } if !truck.firing => {
                        *cooldown -= dt;
                        let visible = view.is_none_or(|v| is_near(v, feet, ACTIVE_MARGIN));
                        if *cooldown <= 0.0 && (visible || truck.has_already_fired) {
                            if let Some(hf) = hero_feet {
                                let front =
                                    MookArtilleryTruck::can_see_hero(feet, truck.facing, hf);
                                let back = visible
                                    && MookArtilleryTruck::can_see_hero(feet, -truck.facing, hf);
                                if front || back {
                                    let want = (hf.x - feet.x).signum();
                                    if want != 0.0 && want != truck.facing {
                                        if truck.unfold_frame == 0 {
                                            truck.facing = want;
                                        } else {
                                            truck.facing = want;
                                            truck.turn_flip = want > 0.0;
                                        }
                                        *cooldown = SIGHT_DELAY;
                                    } else {
                                        truck.target_pos = hf;
                                        truck.has_already_fired = true;
                                        truck.firing = true;
                                        truck.fire_count = 0;
                                        truck.firing_frame = 0;
                                        truck.frame_counter = 0.0;
                                    }
                                } else {
                                    *cooldown = 0.5;
                                }
                            } else {
                                *cooldown = 0.5;
                            }
                        }
                    }
                    Order::Alert { .. } => {}
                }
                if let Some(order) = next_order {
                    truck.order = order;
                }
                if truck.firing {
                    shot = truck.step_cannon(feet, &mut fb, dt);
                    if !truck.firing {
                        truck.order = Order::Alert {
                            cooldown: VOLLEY_PAUSE,
                        };
                    }
                }
            }
        }

        if let Some((muzzle, vel)) = shot {
            let image = sprites
                .as_deref()
                .map_or_else(default, |s| s.heavy_shell.clone());
            EnemyRocket::artillery(vel).launch(
                &mut commands,
                image,
                muzzle.extend(Z_ENEMY_BULLET + 0.1),
            );
        }

        truck.chassis.roll(&mut feet, &mut grid, &mut fb, dt);
        let (aside, hit) = truck.chassis.stand(&mut feet, &mut grid, &mut fb, dt);
        if hit > 0 && !truck.dead {
            truck.armor.take(hit);
            truck.bounces = truck.armor.hp > 0;
        }
        truck.chassis.crush(
            feet,
            &mut commands,
            &mut grid,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            &mut mooks,
            &heroes,
        );
        if feet.y < OUT_OF_MAP {
            commands.entity(entity).try_despawn();
            continue;
        }
        engine.runs = !truck.dead && (truck.chassis.vel.x.abs() > 1.0 || truck.turn_frame > 0);
        roofs.0 = vec![truck.roof(feet)];
        tf.translation.x = feet.x + SPRITE_OFFSET.x + aside;
        tf.translation.y = feet.y + SPRITE_OFFSET.y;
        sprite.flip_x = truck.turn_flip;
        sprite.rect = Some(truck.frame_rect());
    }
}
