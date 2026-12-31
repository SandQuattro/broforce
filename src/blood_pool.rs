//! `DoodadBloodPool`: the pits of Hell that are full of blood, and the sewers of
//! the City.

use std::collections::{HashMap, HashSet};

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use crate::assets::decor_prefabs::{FLOTSAM, SEWAGE};
use crate::blood_falls::Stream;
use crate::decor::picture;
use crate::doodads::{DoodadSprites, EnemyBullet, Mook, MookKind, feet_of};
use crate::flame_worm::enemy_step;
use crate::hanging::{cell_of, chance};
use crate::parallax::TILE;
use crate::player::{Bullet, Explosion, Player, PlayerFeedback, SPRITE_OFFSET_Y, Z_PLAYER};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

/// The units wade in it.
const Z_BLOOD: f32 = Z_PLAYER + 1.5;
/// The pieces of a cell, and the distance between them.
const PIECES: [f32; 4] = [-6.0, -2.0, 2.0, 6.0];
const WIDTH: f32 = 4.0;
/// The surface in the sheet, and the blood under it.
const SURFACE: Vec2 = Vec2::new(16.0, 7.0);
const DEPTH: f32 = 9.0;
/// So far it sinks: `minFullness`.
const LEAST: f32 = 0.1;
const SINKS: f32 = 8.0;

/// `DoodadBloodPool.fluidType`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fluid {
    Blood,
    Water,
    Sewage {
        /// Something swims in it.
        is_littered: bool,
    },
}

/// One piece of a pool.
#[derive(Component)]
pub struct Blood {
    pub fluid: Fluid,
    pub at: Vec2,
    fullness: f32,
    /// `amplitudeTarget`, `amplitude`, and `sinTimer`.
    push: f32,
    swing: f32,
    phase: f32,
    /// `DoodadBloodPool.createBloodBitTimer` (`0.5 s` splash cooldown on shot).
    splash_cd: f32,
}

/// `floatingObjects`: a piece of trash, and its height over the middle of its cell
/// while the pool is full.
#[derive(Component)]
pub struct Flotsam(f32);

pub fn fill_pit(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2, fluid: Fluid) {
    /// `ChanceToSpawn`.
    const CHANCE: f32 = 0.9;

    let (sheet, trash) = match fluid {
        Fluid::Blood => (sprites.blood_pool.clone(), [].as_slice()),
        Fluid::Water => (sprites.water_pool.clone(), [].as_slice()),
        Fluid::Sewage { is_littered } => {
            let trash = if is_littered { FLOTSAM } else { &[] };
            (sprites.decor(SEWAGE), trash)
        }
    };
    for (i, x) in PIECES.into_iter().enumerate() {
        let blood = Blood {
            fluid,
            at: pos + Vec2::new(x, 0.0),
            fullness: 1.0,
            push: 0.0,
            swing: 0.0,
            phase: 0.0,
            splash_cd: 0.0,
        };
        let mut sprite = Sprite::from_image(sheet.clone());
        let mut tf = Transform::from_translation(blood.at.extend(Z_BLOOD + 0.01 * i as f32));
        blood.show(&mut tf, &mut sprite);
        let pool = commands.spawn((blood, sprite, tf)).id();
        for item in trash {
            let (rect, at) = picture(&item.cell, false);
            let seed = pos.x + at.x + pos.y * 0.7;
            if (at.x - x).abs() > WIDTH * 0.5 || chance(seed) > CHANCE {
                continue;
            }
            let sprite = Sprite {
                image: sprites.decor(item.sheet),
                rect: Some(rect),
                ..default()
            };
            let place = Transform::from_xyz(at.x - x, 0.0, -0.1);
            commands.spawn((Flotsam(at.y), sprite, place, ChildOf(pool)));
        }
    }
}

/// The trash stays on the surface.
pub fn float_trash(
    pools: Query<&Sprite, With<Blood>>,
    mut trash: Query<(&Flotsam, &ChildOf, &mut Transform)>,
) {
    for (item, pool, mut tf) in &mut trash {
        let height = pools
            .get(pool.parent())
            .ok()
            .and_then(|pool| pool.custom_size);
        if let Some(size) = height {
            // The middle of the pool rises half as fast as its surface.
            let y = item.0 + size.y - DEPTH - (size.y - TILE) * 0.5;
            let place = tf.with_translation(tf.translation.with_y(y));
            tf.set_if_neq(place);
        }
    }
}

impl Blood {
    pub fn cell(&self) -> (i32, i32) {
        (cell_of(self.at.x), cell_of(self.at.y))
    }

    fn key(at: Vec2) -> (i32, i32) {
        (at.x.round() as i32, at.y.round() as i32)
    }

    /// `Drain`: whether it runs out to this side.
    fn leaks(&self, side: f32, levels: &HashMap<(i32, i32), f32>, grid: &TerrainGrid) -> bool {
        let beside = self.at + Vec2::new(side * WIDTH, 0.0);
        match levels.get(&Self::key(beside)) {
            Some(&level) => level < self.fullness && (self.fullness < 1.0 || level < 0.9),
            None => {
                let wall = self.at + Vec2::new(side * TILE, WIDTH);
                !grid.is_solid(cell_of(wall.x), cell_of(wall.y))
            }
        }
    }

    /// `RunRipple`.
    fn swell(&mut self, dt: f32) {
        const PACE: f32 = 10.0;
        self.push -= self.push * dt;
        self.swing += (self.push - self.swing) * 10.0 * dt;
        if self.swing < 0.001 {
            self.swing = 0.0;
        }
        self.phase += PACE * dt;
    }

    fn show(&self, tf: &mut Transform, sprite: &mut Sprite) {
        let wave = (self.phase + self.at.x).sin() * self.swing;
        let height = DEPTH + wave - SINKS * (1.0 - self.fullness);
        let size = Vec2::new(WIDTH, height);
        sprite.rect = Some(Rect::from_corners(SURFACE, SURFACE + size));
        sprite.custom_size = Some(size);
        tf.translation.y = self.at.y + (height - TILE) * 0.5;
    }
}

/// `Map.ShakeTrees` and `Map.JiggleDoodads`: how far a blast shakes what grows and
/// what swims.
pub fn shake_reach(radius: f32) -> Vec2 {
    if radius >= 40.0 {
        Vec2::new(256.0, 64.0)
    } else {
        Vec2::new(128.0, 48.0)
    }
}

/// `WavyGrassEffector`: the cell over the block that somebody stands on, or has nearly
/// reached (`IsNearGround`).
pub fn wades_in(feet: Vec2) -> Option<(i32, i32)> {
    const NEAR_GROUND: f32 = 4.0;
    let (col, row) = (cell_of(feet.x), cell_of(feet.y + NEAR_GROUND));
    let ground = (row as f32 - 0.5) * TILE;
    (feet.y - ground <= NEAR_GROUND).then_some((col, row))
}

/// `DoodadBloodPool.Update` and `WavyGrassEffector`.
#[allow(clippy::too_many_arguments)]
pub fn ripple_blood(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut seen: Local<MessageCursor<Explosion>>,
    grid: Res<TerrainGrid>,
    heroes: Query<(&Player, &Transform), Without<Blood>>,
    mooks: Query<(&Mook, &Transform), Without<Blood>>,
    falls: Query<(&Stream, &Transform), Without<Blood>>,
    bullets: Query<(&Bullet, &Transform), Without<Blood>>,
    enemy_bullets: Query<(&EnemyBullet, &Transform), Without<Blood>>,
    mut pools: Query<(Entity, &mut Blood, &mut Transform, &mut Sprite)>,
) {
    /// `amplitudeM`.
    const PUSH: f32 = 0.5;
    /// `DoodadBloodPool.createBloodBitTimer`.
    const SPLASH_COOLDOWN: f32 = 0.5;

    let Some(dt) = enemy_step(&fb, &time).filter(|_| !pools.is_empty()) else {
        return;
    };
    let blasts = fb.booms.as_deref().map(|booms| seen.read(booms));
    let falls = falls.iter();
    let feet = falls.filter_map(|(stream, tf)| stream.foot(tf, &grid));
    // `Map.ShakeTrees` and `Map.JiggleDoodads`: the place and the reach.
    let blasts: Vec<(Vec2, Vec2)> = blasts
        .into_iter()
        .flatten()
        .map(|blast| (blast.pos, shake_reach(blast.radius)))
        .chain(feet.map(|foot| (foot, Vec2::new(10.0, 16.0))))
        .collect();
    let shots: Vec<(Vec2, Vec2)> = bullets
        .iter()
        .map(|(b, tf)| (tf.translation.truncate(), b.vel))
        .chain(
            enemy_bullets
                .iter()
                .map(|(b, tf)| (tf.translation.truncate(), b.vel)),
        )
        .collect();
    let heroes = heroes.iter().map(|(hero, tf)| (hero.vel, tf));
    let mooks = mooks.iter().map(|(mook, tf)| (mook.vel, tf));
    let waded: HashSet<(i32, i32)> = heroes
        .chain(mooks)
        .filter(|(vel, _)| vel.abs().max_element() > 1.0)
        .filter_map(|(_, tf)| wades_in(feet_of(tf, SPRITE_OFFSET_Y)))
        .collect();
    let levels: HashMap<(i32, i32), f32> = pools
        .iter()
        .map(|(_, blood, ..)| (Blood::key(blood.at), blood.fullness))
        .collect();
    for (entity, mut blood, mut tf, mut sprite) in &mut pools {
        let (col, row) = blood.cell();
        if !grid.is_solid(col, row - 1) {
            commands.entity(entity).try_despawn();
            let splash = match blood.fluid {
                Fluid::Blood => Some(VfxEvent::Blood {
                    kind: MookKind::Regular,
                    pos: blood.at,
                    count: 16,
                    force: 100.0,
                    vel: Vec2::ZERO,
                }),
                Fluid::Sewage { .. } => Some(VfxEvent::Sewage {
                    pos: blood.at,
                    count: 8,
                    force: 100.0,
                    vel: Vec2::ZERO,
                }),
                Fluid::Water => None,
            };
            if let Some(splash) = splash {
                emit_vfx(&mut fb.vfx, splash);
            }
            continue;
        }
        if blood.splash_cd > 0.0 {
            blood.splash_cd = (blood.splash_cd - dt).max(0.0);
        }
        let shot_vel = shots.iter().find_map(|&(pos, vel)| {
            ((pos.x - blood.at.x).abs() <= WIDTH && (pos.y - blood.at.y).abs() <= TILE * 0.5)
                .then_some(vel)
        });
        if let Some(vel) = shot_vel {
            blood.push = PUSH;
            if blood.splash_cd <= 0.0 {
                blood.splash_cd = SPLASH_COOLDOWN;
                let splash_vel = Vec2::new(vel.x * 0.25, vel.y.max(40.0));
                let splash = match blood.fluid {
                    Fluid::Blood => Some(VfxEvent::Blood {
                        kind: MookKind::Regular,
                        pos: blood.at,
                        count: 8,
                        force: 100.0,
                        vel: splash_vel,
                    }),
                    Fluid::Sewage { .. } => Some(VfxEvent::Sewage {
                        pos: blood.at,
                        count: 8,
                        force: 100.0,
                        vel: splash_vel,
                    }),
                    Fluid::Water => None,
                };
                if let Some(splash) = splash {
                    emit_vfx(&mut fb.vfx, splash);
                }
            }
        }
        let is_shaken = blasts
            .iter()
            .any(|(pos, reach)| (blood.at - pos).abs().cmple(*reach).all());
        if is_shaken || waded.contains(&(col, row)) {
            blood.push = PUSH;
        }
        let leaks = blood.fullness > LEAST
            && [-1.0, 1.0]
                .iter()
                .any(|&side| blood.leaks(side, &levels, &grid));
        if leaks {
            blood.fullness = (blood.fullness - 3.0 * dt).max(LEAST);
        }
        if leaks || blood.push > 0.001 || blood.swing > 0.0 {
            blood.swell(dt);
            blood.show(&mut tf, &mut sprite);
        }
    }
}
