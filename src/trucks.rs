//! Trucks that bring troopers (`MookTruck`, `MookTruckPolyAI`). Some stand on a
//! level from its start, the others come with a `SpawnMooks` event.

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, SoundBank, emit_sfx};
use crate::blows::Shell;
use crate::boss_strikes::Bulk;
use crate::doodads::{
    DoodadSprites, HeroPlace, MookKind, ThrownMook, Z_ENEMY, spawn_mook_with_vel, wall_ahead,
};
use crate::flame_worm::enemy_step;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::damage_single_cell;
use crate::player::{Explosion, Player, PlayerFeedback};
use crate::save::GameSettings;
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::triggers::view_half;

pub const Z_TRUCK: f32 = Z_ENEMY - 1.5;
const HEALTH: i32 = 20;
const CELL: Vec2 = Vec2::new(74.0, 64.0);
const FRAME_TIME: f32 = 0.0334;
const WRECK: usize = 2;
/// `SpriteSM.offset`.
const SPRITE_OFFSET: Vec2 = Vec2::new(4.0, 32.0);
/// `BackCollider`.
const HULL_CENTER: Vec2 = Vec2::new(0.0, 23.0);
const HULL_HALF: Vec2 = Vec2::new(29.0, 21.5);
/// `Tank.GetGroundHeight` looks 24 px to both sides.
const WHEELS: Vec2 = Vec2::new(24.0, 14.0);
/// `widthAgainstTerrain`.
const BUMPER: f32 = 32.0;
/// The rays of `Tank.ConstrainToBlocks`, and whether the truck crushes what the
/// ray hits.
const WALL_RAYS: [(f32, bool); 2] = [(22.0, false), (8.0, true)];
const CRUSH_DAMAGE: i32 = 5;

const SPEED: f32 = 80.0;
const GRAVITY: f32 = 800.0;
const MAX_FALL: f32 = -380.0;
/// `CheckNearbyBlocks`, in columns.
const LONGEST_ROAD: i32 = 15;
/// `DoIdleThink`: it waits before and after every look around.
const FIRST_LOOK: f32 = 0.4;
const LOOK_PAUSE: f32 = 0.8;
/// How far beyond the picture a waiting truck thinks (`PolymorphicAI.Update`),
/// from where it sets out (`LookForEnemy`), and where it freezes on the way
/// (`DisableWhenOffCamera`).
const THINK_MARGIN: Vec2 = Vec2::splat(128.0);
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

/// `AudioSource` of the engine: its volume, and the distances at which it
/// begins to fade and is silent.
const ENGINE_VOLUME: f32 = 0.604;
const ENGINE_NEAR: f32 = 50.0;
const ENGINE_FAR: f32 = 180.0;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Order {
    Wait,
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
pub struct MookTruck {
    pub hp: i32,
    pub dead: bool,
    pub vel: Vec2,
    order: Order,
    /// Time up to the next look around, or to the next trooper.
    delay: f32,
    /// Found at the first moment, like the original does.
    road_end: Option<f32>,
    is_grounded: bool,
    thrown_out: u32,
    roll_time: f32,
}

impl Default for MookTruck {
    fn default() -> Self {
        Self {
            hp: HEALTH,
            dead: false,
            vel: Vec2::ZERO,
            order: Order::Wait,
            delay: FIRST_LOOK,
            road_end: None,
            is_grounded: true,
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
        let is_near = |at: Vec2, margin: Vec2| {
            let away = (at - view.translation.truncate()).abs();
            away.cmple(view_half(view) + margin).all()
        };
        self.vel.x = 0.0;
        match &mut self.order {
            Order::Wait if is_near(feet, THINK_MARGIN) => {
                self.delay -= dt;
                if self.delay <= 0.0 {
                    self.delay += LOOK_PAUSE;
                    if is_near(feet + Vec2::new(0.0, 16.0), START_MARGIN) {
                        self.delay = TROOPER_PAUSE;
                        self.order = Order::Drive {
                            column: cell_of(feet.x),
                            stuck: 0.0,
                        };
                    }
                }
            }
            Order::Drive { column, stuck } if is_near(feet, ACTIVE_MARGIN) => {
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
                    && is_near(feet, ACTIVE_MARGIN) =>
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
    mut trucks: Query<(&mut MookTruck, &mut Transform, &mut Sprite), Without<Player>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let hero = hero.feet();
    for (mut truck, mut tf, mut sprite) in &mut trucks {
        let mut feet = MookTruck::feet(&tf);
        let road_end = *truck.road_end.get_or_insert_with(|| road_end(&grid, feet));
        if !truck.dead && truck.hp <= 0 {
            truck.dead = true;
            // `BounceOnDeath`.
            truck.vel = Vec2::new(0.0, 250.0);
            feet.y += 4.0;
            let pos = tf.translation.truncate();
            if let Some(booms) = fb.booms.as_deref_mut() {
                booms.write(Explosion {
                    pos,
                    radius: 48.0,
                    damage: 25,
                });
            }
            emit_sfx(&mut fb.sfx, Sfx::Explosion);
        }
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

        truck.vel.y = (truck.vel.y - GRAVITY * dt).max(MAX_FALL);
        let mut step = truck.vel * dt;
        if step.x < 0.0 {
            let wall = WALL_RAYS.iter().find_map(|&(height, crushes)| {
                let from = feet + Vec2::new(0.0, height);
                let (col, row) = wall_ahead(&grid, from, -1.0, BUMPER - step.x)?;
                Some((col, row, crushes))
            });
            if let Some((col, row, crushes)) = wall {
                let wall = Vec2::new(col as f32, row as f32) * TILE;
                step.x = (wall.x + TILE * 0.5 + BUMPER - feet.x).clamp(step.x, 0.0);
                if crushes {
                    let (col, row) = (col as usize, row as usize);
                    damage_single_cell(
                        &mut commands,
                        &mut grid,
                        &mut fb,
                        col,
                        row,
                        wall,
                        CRUSH_DAMAGE,
                    );
                }
            }
        }
        let (moved, _, hit_y) = move_and_collide(&grid, feet, WHEELS, step);
        truck.is_grounded = hit_y && truck.vel.y < 0.0;
        if hit_y {
            truck.vel.y = 0.0;
        }
        (tf.translation.x, tf.translation.y) = (moved + SPRITE_OFFSET).into();
        truck.roll_time += dt;
        sprite.rect = Some(frame_rect(truck.cell()));
    }
}

/// `Tank.PlayRollingClip`.
#[allow(clippy::type_complexity)]
pub fn sound_engines(
    mut commands: Commands,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut trucks: Query<(
        Entity,
        &MookTruck,
        &Transform,
        Has<AudioPlayer>,
        Option<&mut AudioSink>,
    )>,
) {
    let (Some(bank), Ok(camera)) = (bank, cameras.single()) else {
        return;
    };
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    for (entity, truck, tf, sounds, sink) in &mut trucks {
        if truck.vel.x == 0.0 {
            if sounds {
                let mut truck = commands.entity(entity);
                truck.remove::<(AudioPlayer, PlaybackSettings, AudioSink)>();
            }
            continue;
        }
        let far = (tf.translation - camera.translation).truncate().length();
        let near = 1.0 - ((far - ENGINE_NEAR) / (ENGINE_FAR - ENGINE_NEAR)).clamp(0.0, 1.0);
        let volume = Volume::Linear(ENGINE_VOLUME * near * scale);
        if let Some(mut sink) = sink {
            sink.set_volume(volume);
        } else if !sounds {
            let clip = bank.bank[usize::from(bro_audio::WORLD_TRUCK_ENGINE[0])].clone();
            let settings = PlaybackSettings::LOOP.with_volume(volume);
            commands
                .entity(entity)
                .insert((AudioPlayer::new(clip), settings));
        }
    }
}
