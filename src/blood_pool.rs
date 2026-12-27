//! `DoodadBloodPool`: the pits of Hell that are full of blood.

use std::collections::{HashMap, HashSet};

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use crate::doodads::{DoodadSprites, Mook, MookKind, feet_of};
use crate::flame_worm::enemy_step;
use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::player::{Explosion, Player, PlayerFeedback, SPRITE_OFFSET_Y, Z_PLAYER};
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

/// One piece of a pool.
#[derive(Component)]
pub struct Blood {
    at: Vec2,
    fullness: f32,
    /// `amplitudeTarget`, `amplitude`, and `sinTimer`.
    push: f32,
    swing: f32,
    phase: f32,
}

pub fn fill_pit(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) {
    for (i, x) in PIECES.into_iter().enumerate() {
        let blood = Blood {
            at: pos + Vec2::new(x, 0.0),
            fullness: 1.0,
            push: 0.0,
            swing: 0.0,
            phase: 0.0,
        };
        let mut sprite = Sprite::from_image(sprites.blood_pool.clone());
        let mut tf = Transform::from_translation(blood.at.extend(Z_BLOOD + 0.01 * i as f32));
        blood.show(&mut tf, &mut sprite);
        commands.spawn((blood, sprite, tf));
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
    mut pools: Query<(Entity, &mut Blood, &mut Transform, &mut Sprite)>,
) {
    /// `amplitudeM`.
    const PUSH: f32 = 0.5;
    /// `IsNearGround`.
    const NEAR_GROUND: f32 = 4.0;

    let Some(dt) = enemy_step(&fb, &time).filter(|_| !pools.is_empty()) else {
        return;
    };
    let blasts = fb.booms.as_deref().map(|booms| seen.read(booms));
    // `Map.ShakeTrees`: its place and its reach.
    let blasts: Vec<(Vec2, Vec2)> = blasts
        .into_iter()
        .flatten()
        .map(|blast| {
            let is_great = blast.radius >= 40.0;
            let reach = if is_great {
                [256.0, 64.0]
            } else {
                [128.0, 48.0]
            };
            (blast.pos, reach.into())
        })
        .collect();
    let heroes = heroes.iter().map(|(hero, tf)| (hero.vel, tf));
    let mooks = mooks.iter().map(|(mook, tf)| (mook.vel, tf));
    let waded: HashSet<(i32, i32)> = heroes
        .chain(mooks)
        .filter(|(vel, _)| vel.abs().max_element() > 1.0)
        .filter_map(|(_, tf)| {
            let feet = feet_of(tf, SPRITE_OFFSET_Y);
            let (col, row) = (cell_of(feet.x), cell_of(feet.y + NEAR_GROUND));
            let ground = (row as f32 - 0.5) * TILE;
            (feet.y - ground <= NEAR_GROUND).then_some((col, row))
        })
        .collect();
    let levels: HashMap<(i32, i32), f32> = pools
        .iter()
        .map(|(_, blood, ..)| (Blood::key(blood.at), blood.fullness))
        .collect();
    for (entity, mut blood, mut tf, mut sprite) in &mut pools {
        let (col, row) = blood.cell();
        if !grid.is_solid(col, row - 1) {
            commands.entity(entity).try_despawn();
            let splash = VfxEvent::Blood {
                kind: MookKind::Regular,
                pos: blood.at,
                count: 16,
                force: 100.0,
                vel: Vec2::ZERO,
            };
            emit_vfx(&mut fb.vfx, splash);
            continue;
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
