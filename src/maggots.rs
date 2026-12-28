//! Maggots of a burst boomer and the worm of the aliens (`Worm`, `Maggot`, and
//! `MaggotSmall`).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{DoodadSprites, EnemyClock, Mook, MookCorpse, Z_DOODAD, feet_of};
use crate::hanging::{cell_of, chance, is_frozen};
use crate::player::{Grenade, Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::slime::SlimeSpill;
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::vfx::{VfxEvent, emit_vfx};

const CELL: Vec2 = Vec2::new(16.0, 8.0);
/// `Shrapnel.size`.
const HALF: Vec2 = Vec2::new(4.0, 4.0);
const GRAVITY: f32 = 500.0;
const REST_SPEED: f32 = 10.0;
const BIG: usize = 6;
const SMALL: usize = 10;
/// Nobody squashes it before this age.
const TOUGH_TIME: f32 = 4.0;
/// `wormAIInterval`.
const THINK_TIME: f32 = 0.5;
/// `Map.GeLivingtUnit`.
const FEAR: Vec2 = Vec2::new(48.0, 16.0);
const SQUASH_REACH: f32 = 8.0;
const GRENADE_REACH: f32 = 6.0;
/// `Map.GetNearestVisibleDeadUnit`.
const SMELL: f32 = 500.0;
const NIBBLE_REACH: f32 = 11.5;
const BLOOD: u8 = 10;

const CRAWL_ROW: usize = 1;
const CRAWL_FRAMES: usize = 5;
const TUMBLE_ROW: usize = 3;
const NIBBLE_ROW: usize = 7;

#[derive(Component)]
pub struct Maggot {
    is_small: bool,
    vel: Vec2,
    age: f32,
    think: f32,
    /// `direction`.
    side: f32,
    /// `lastNearbyLivingUnit`.
    flees: bool,
    frame: usize,
    time: f32,
}

/// `MookHellBoomer.CreateGibEffects`.
pub fn spawn_maggots(commands: &mut Commands, sprites: &DoodadSprites, feet: Vec2, seed: f32) {
    for i in 0..BIG + SMALL {
        let is_small = i >= BIG;
        let turn = std::f32::consts::TAU * chance(seed + i as f32);
        let way = Vec2::from_angle(turn) * chance(seed - i as f32).sqrt() + Vec2::Y;
        let at = feet + Vec2::new(0.0, 20.0) + way * 12.0;
        let vel = way * 12.0 * if is_small { 8.0 } else { 10.0 };
        hatch(commands, sheet_of(sprites, is_small), is_small, at, vel, i);
    }
}

/// The maggots of `ThemeHolder.hellDecorations`.
pub fn place_maggot(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2, is_small: bool) {
    let sheet = sheet_of(sprites, is_small);
    hatch(commands, sheet, is_small, pos, Vec2::ZERO, number_at(pos));
}

/// `Worm` among the decorations of the ground of the aliens.
pub fn place_worm(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) {
    hatch(
        commands,
        &sprites.worm,
        false,
        pos,
        Vec2::ZERO,
        number_at(pos),
    );
}

fn number_at(pos: Vec2) -> usize {
    BIG + SMALL + cell_of(pos.x) as usize % 32
}

fn sheet_of(sprites: &DoodadSprites, is_small: bool) -> &Handle<Image> {
    if is_small {
        &sprites.maggot_small
    } else {
        &sprites.maggot
    }
}

/// `number` tells it from the others.
fn hatch(
    commands: &mut Commands,
    sheet: &Handle<Image>,
    is_small: bool,
    at: Vec2,
    vel: Vec2,
    number: usize,
) {
    commands.spawn((
        Maggot {
            is_small,
            vel,
            age: 0.0,
            think: THINK_TIME * chance(at.x + number as f32),
            side: if number.is_multiple_of(2) { 1.0 } else { -1.0 },
            flees: false,
            frame: number % 3,
            time: 0.0,
        },
        Sprite {
            image: sheet.clone(),
            rect: Some(cell(0, CRAWL_ROW)),
            ..default()
        },
        Transform::from_xyz(at.x, at.y, Z_DOODAD + 1.0 + 0.01 * number as f32),
    ));
}

fn cell(col: usize, row: usize) -> Rect {
    let corner = Vec2::new(col as f32, row as f32) * CELL;
    Rect::from_corners(corner, corner + CELL)
}

/// `Worm.Update`: it runs away from the living, nibbles at the dead, and a unit
/// in motion squashes it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn crawl_maggots(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    grid: Res<TerrainGrid>,
    heroes: Query<(&Player, &PlayerLife, &Transform), Without<Maggot>>,
    mooks: Query<(&Mook, &Transform), Without<Maggot>>,
    corpses: Query<(&MookCorpse, &Transform), Without<Maggot>>,
    grenades: Query<&Transform, (With<Grenade>, Without<Maggot>)>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut maggots: Query<(Entity, &mut Maggot, &mut Transform, &mut Sprite)>,
) {
    if is_frozen(&clock) || maggots.is_empty() {
        return;
    }
    let dt = clock.step(&time);
    let heroes = heroes.iter().filter(|(_, life, _)| !life.dead);
    let mooks = mooks.iter().filter(|(mook, _)| mook.alive);
    // The feet of the living, and whether they move.
    let living: Vec<(Vec2, bool)> = heroes
        .map(|(player, _, tf)| (tf, player.vel))
        .chain(mooks.map(|(mook, tf)| (tf, mook.vel)))
        .map(|(tf, vel)| (feet_of(tf, SPRITE_OFFSET_Y), vel != Vec2::ZERO))
        .collect();
    let dead: Vec<Vec2> = corpses.iter().map(|(corpse, tf)| corpse.feet(tf)).collect();
    for (entity, mut maggot, mut tf, mut sprite) in &mut maggots {
        // The bottom of the picture.
        let at = tf.translation.truncate() - Vec2::new(0.0, HALF.y);
        maggot.age += dt;
        maggot.think -= dt;
        let nearest = |a: &Vec2, b: &Vec2| a.distance(at).total_cmp(&b.distance(at));
        let foe = living
            .iter()
            .filter(|(feet, _)| (*feet - at).abs().cmple(FEAR).all())
            .min_by(|a, b| nearest(&a.0, &b.0));
        if maggot.think <= 0.0 {
            maggot.think += THINK_TIME;
            maggot.flees = foe.is_some();
        }
        let foe = foe.filter(|_| maggot.flees);
        let is_trodden =
            foe.is_some_and(|(feet, moves)| *moves && feet.distance(at) <= SQUASH_REACH);
        let is_struck = grenades
            .iter()
            .any(|tf| tf.translation.truncate().distance(at) <= GRENADE_REACH);
        if at.y < 0.0 || (maggot.age > TOUGH_TIME && (is_trodden || is_struck)) {
            commands.entity(entity).try_despawn();
            emit_sfx(&mut sfx, Sfx::MaggotSquish);
            commands.spawn(SlimeSpill::new(6.0, 1).at(tf.translation.truncate()));
            let (count, big) = (BLOOD, false);
            emit_vfx(
                &mut vfx,
                VfxEvent::BloodBurst {
                    pos: at,
                    count,
                    big,
                },
            );
            continue;
        }

        let food = dead
            .iter()
            .filter(|feet| feet.distance(at) < SMELL)
            .min_by(|a, b| nearest(a, b))
            .map(|feet| *feet - at);
        let mut nibbles = false;
        if let Some((feet, _)) = foe {
            maggot.side = -(feet.x - at.x).signum();
        } else if let Some(way) = food.filter(|way| way.y.abs() < 8.0) {
            nibbles = way.x.abs() <= NIBBLE_REACH;
            if way.x.abs() <= 8.0 {
                maggot.side = way.x.signum();
            }
        }
        let (col, row) = (cell_of(at.x), cell_of(at.y + 3.0));
        let wall = |side: i32| grid.is_solid(col + side, row);
        let floor = |side: i32| grid.is_solid(col + side, row - 1);
        if maggot.side <= 0.0 && !floor(-1) {
            maggot.side = 1.0;
        }
        if maggot.side >= 0.0 && (!floor(1) || wall(1)) {
            maggot.side = -1.0;
        }
        if maggot.side <= 0.0 && wall(-1) {
            maggot.side = if wall(1) { 0.0 } else { 1.0 };
        }

        // `Shrapnel.RunMovement` and `Bounce`.
        maggot.vel.y -= GRAVITY * dt;
        let (mut next, hit_x, hit_y) = move_and_collide(&grid, at, HALF, maggot.vel * dt);
        if hit_x {
            maggot.vel *= Vec2::new(-0.6, 0.8);
        }
        if hit_y {
            maggot.vel *= Vec2::new(0.8, -0.4);
            if maggot.vel.y.abs() < REST_SPEED {
                maggot.vel = Vec2::ZERO;
            }
        }

        let is_high = !grid.is_solid(col, cell_of(at.y - 11.0));
        let (row, frames, frame_time) = match maggot.is_small {
            false if nibbles => (NIBBLE_ROW, 8, 0.16),
            false if is_high => (TUMBLE_ROW, 8, 0.06),
            false => (CRAWL_ROW, CRAWL_FRAMES, 0.16),
            true => (CRAWL_ROW, CRAWL_FRAMES, 0.1),
        };
        let crawls = row == CRAWL_ROW;
        let haste = if foe.is_some() || food.is_some() {
            3.0
        } else {
            1.0
        };
        maggot.time += dt * if crawls { haste } else { 1.0 };
        while maggot.time >= frame_time {
            maggot.time -= frame_time;
            maggot.frame = (maggot.frame + 1) % frames;
            if crawls && maggot.frame == 0 {
                next.x += maggot.side * if maggot.is_small { 1.0 } else { 2.0 };
            }
            if row == NIBBLE_ROW && maggot.frame == 3 {
                let (pos, vel) = (at + Vec2::new(0.0, 4.0), Vec2::ZERO);
                emit_vfx(&mut vfx, VfxEvent::BloodDrop { pos, vel });
            }
        }
        sprite.rect = Some(cell(maggot.frame % frames, row));
        // The picture looks to the left.
        sprite.flip_x = maggot.side >= 0.0;
        tf.translation.x = next.x;
        tf.translation.y = next.y + HALF.y;
    }
}
