//! The doors of the houses (`DoorDoodad`). A closed one stops the shots and the
//! looks of both sides, and breaks at the first hit.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::decor::layer;
use crate::doodads::{
    DoodadSprites, EnemyBullet, Mook, MookExtra, batter_mook, feet_of, unit_in_reach,
};
use crate::enemies::EnemyRocket;
use crate::flame_worm::enemy_step;
use crate::level::{BiomeTheme, Doodad};
use crate::parallax::TILE;
use crate::player::{
    Bullet, EnemyExplosion, Grenade, Player, PlayerFeedback, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, StrikeBox, end_shot,
};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::Villager;

/// Before the units while it is closed, and behind the blocks after that.
const Z_CLOSED: f32 = layer(-7.0);
const Z_OPEN: f32 = layer(15.0);
const SIZE: Vec2 = Vec2::new(16.0, 32.0);
/// Its collider.
const HALF: Vec2 = Vec2::new(3.0, 16.0);
/// How far the picture of an open door is from that of a closed one.
const SWING: f32 = 6.0;
/// From the edge of its wall to the middle of its column.
const EDGE: f32 = 4.0;
/// `EarthBehind`, `BrickBehind`, `WoodenBehind` and the like behind a room.
const ROOMS: [u8; 9] = [7, 9, 11, 29, 33, 41, 66, 68, 69];

/// `waistHeight` and `halfWidth` of a unit.
const WAIST: f32 = 10.0;
pub const HALF_WIDTH: f32 = 6.0;
/// The hero closes a door that he leaves at least at this speed.
const CLOSING_SPEED: f32 = 25.0;
const CLOSING_DELAY: f32 = 0.1;
/// `projectileSize` of the enemies.
const SHOT_SIZE: f32 = 8.0;

const SLAM_DAMAGE: i32 = 8;
const SLAM_REACH: f32 = 6.0;
const SLAM_FORCE: Vec2 = Vec2::new(100.0, 27.0);

#[derive(Component)]
pub struct Door {
    /// The middle of the closed door.
    middle: Vec2,
    /// The sheet shows it with the hinges on the other side.
    is_mirrored: bool,
    state: State,
    /// The blocks below and above it.
    holds: Vec<(i32, i32)>,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Closed,
    /// To this side, for so long.
    Open(f32, f32),
    /// With the picture so far from the middle.
    Broken(f32),
}

impl Door {
    fn is_closed(&self) -> bool {
        self.state == State::Closed
    }

    fn bounds(&self) -> Rect {
        Rect::from_center_half_size(self.middle, HALF)
    }

    /// The cell of the sheet, its offset, and whether it is mirrored.
    fn picture(&self) -> (f32, f32, bool) {
        match self.state {
            State::Closed => (0.0, 0.0, self.is_mirrored),
            State::Open(side, _) => (1.0, SWING * side, side > 0.0),
            State::Broken(offset) => (2.0, offset, self.is_mirrored),
        }
    }
}

/// `DoorDoodad.Start`.
pub fn hang_door(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    theme: BiomeTheme,
    doodad: &Doodad,
) {
    let (col, row) = (doodad.x, doodad.y);
    let is_room = |col: i32| ROOMS.contains(&grid.back_raw(col, row));
    let edge = match (is_room(col - 1), is_room(col + 1)) {
        (true, false) => EDGE,
        (false, true) => -EDGE,
        _ => 0.0,
    };
    let sheet = match theme {
        BiomeTheme::City => 2,
        BiomeTheme::Jungle | BiomeTheme::BurningJungle => doodad.variant_index(2),
        BiomeTheme::Forest | BiomeTheme::Hell => 0,
    };
    let door = Door {
        middle: Vec2::new(col as f32, row as f32 + 0.5) * TILE + Vec2::new(edge, 0.0),
        is_mirrored: edge > 0.0,
        state: State::Closed,
        holds: [row - 1, row + 2]
            .map(|row| (col, row))
            .into_iter()
            .filter(|&(col, row)| grid.is_solid(col, row))
            .collect(),
    };
    let sprite = Sprite {
        image: sprites.doors[sheet].clone(),
        ..default()
    };
    let tf = Transform::from_translation(door.middle.extend(Z_CLOSED));
    commands.spawn((door, sprite, tf));
}

/// Where a ray enters a box. It does not see a box that it starts in.
fn entry(bounds: Rect, from: Vec2, to: Vec2) -> Option<f32> {
    let way = to - from;
    let (mut enter, mut leave) = (f32::MIN, 1.0_f32);
    for axis in 0..2 {
        let (min, max) = (bounds.min[axis] - from[axis], bounds.max[axis] - from[axis]);
        if way[axis] == 0.0 {
            if min > 0.0 || max < 0.0 {
                return None;
            }
        } else {
            let (a, b) = (min / way[axis], max / way[axis]);
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
        }
    }
    (enter >= 0.0 && enter <= leave).then(|| enter * way.length())
}

/// How far it is to the first closed door between two points.
pub fn door_on_way(grid: &TerrainGrid, from: Vec2, to: Vec2) -> Option<f32> {
    grid.doors
        .iter()
        .filter_map(|&door| entry(door, from, to))
        .min_by(f32::total_cmp)
}

/// Whoever may run into a door.
struct Walker {
    unit: Entity,
    feet: Vec2,
    vel: Vec2,
    is_hero: bool,
}

/// What strikes a closed door this frame.
enum Hit {
    /// `Open` to a side. It does not hurt the unit that does it.
    Push(f32, Option<Entity>),
    /// Damage of a shot.
    Shot,
    /// `KickDoors`.
    Kick(f32),
}

fn side_of(vel_x: f32) -> f32 {
    if vel_x < 0.0 { -1.0 } else { 1.0 }
}

/// `DoorDoodad.MakeEffectsDeath`.
fn splinter(fb: &mut PlayerFeedback, pos: Vec2) {
    emit_sfx(&mut fb.sfx, Sfx::DoorBreak);
    emit_vfx(&mut fb.vfx, VfxEvent::WoodDebris { pos });
}

/// `Projectile.HitFragile`, `Grenade.HitFragile`, `BroBase.KickDoors`,
/// `TestVanDammeAnim.ConstrainToFragileBarriers`, and the doors themselves.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_doors(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut doors: Query<(Entity, &mut Door, &mut Transform, &mut Sprite)>,
    mut shots: Query<
        (
            Entity,
            &Transform,
            AnyOf<(&Bullet, &Grenade, &EnemyBullet, &mut EnemyRocket)>,
            Option<&StrikeBox>,
        ),
        Without<Door>,
    >,
    heroes: Query<
        (
            Entity,
            &Player,
            &Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        Without<Door>,
    >,
    villagers: Query<(Entity, &Villager, &Transform), Without<Door>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform), Without<Door>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let mut hits: Vec<(Entity, Hit)> = vec![];

    for (shot, tf, (bullet, grenade, enemy_bullet, rocket), strike) in &mut shots {
        let at = tf.translation.truncate();
        if let Some(strike) = strike {
            let reach = Rect::from_center_half_size(at, strike.half);
            let struck = doors
                .iter()
                .filter(|(_, door, ..)| door.is_closed())
                .filter(|(_, door, ..)| !door.bounds().intersect(reach).is_empty());
            let side = side_of(strike.force.x);
            hits.extend(struck.map(|(door, ..)| (door, Hit::Kick(side))));
            continue;
        }
        let (vel, size, bounces) = match (bullet, grenade, enemy_bullet, &rocket) {
            (Some(shot), ..) => (shot.vel, shot.def.size, shot.def.bounce_x > 0.0),
            (_, Some(shot), ..) => (shot.vel, SHOT_SIZE * 0.5, true),
            (_, _, Some(shot), _) => (shot.vel, SHOT_SIZE, false),
            (.., Some(shot)) => (shot.vel, SHOT_SIZE, false),
            _ => continue,
        };
        let ahead = vel.normalize_or_zero();
        // The next frame begins where this one ends.
        let to = at + ahead * size.max(vel.length() * dt);
        let struck = doors
            .iter()
            .filter(|(_, door, ..)| door.is_closed())
            .find(|(_, door, ..)| entry(door.bounds(), at - ahead * size, to).is_some());
        let Some((door, ..)) = struck else {
            continue;
        };
        if bounces {
            hits.push((door, Hit::Push(side_of(vel.x), None)));
            continue;
        }
        hits.push((door, Hit::Shot));
        if let Some(bullet) = bullet {
            end_shot(
                &mut commands,
                &mut fb.sfx,
                &mut fb.vfx,
                shot,
                &bullet.def,
                at,
            );
        } else if let Some(mut rocket) = rocket {
            rocket.life = 0.0;
        } else {
            let pop = VfxEvent::ProjectilePop {
                pos: at,
                large: false,
            };
            emit_vfx(&mut fb.vfx, pop);
            commands.entity(shot).try_despawn();
        }
    }

    let hero = heroes.single().ok().filter(|(.., intro, life)| {
        !intro.is_some_and(|intro| intro.pending) && !life.is_some_and(|life| life.dead)
    });
    let hero = hero.map(|(unit, player, tf, ..)| Walker {
        unit,
        feet: feet_of(tf, SPRITE_OFFSET_Y),
        vel: player.vel,
        is_hero: true,
    });
    let crowd = mooks.iter().filter(|(_, mook, ..)| mook.alive);
    let crowd = crowd.map(|(unit, mook, ex, tf)| Walker {
        unit,
        feet: feet_of(tf, ex.kind.frame_dims().2),
        vel: mook.vel,
        is_hero: false,
    });
    let people = villagers.iter().map(|(unit, villager, tf)| Walker {
        unit,
        feet: feet_of(tf, SPRITE_OFFSET_Y),
        vel: villager.vel(),
        is_hero: false,
    });
    for walker in hero.into_iter().chain(people).chain(crowd) {
        if walker.vel.x == 0.0 {
            continue;
        }
        let side = side_of(walker.vel.x);
        let step = walker.vel.x.abs() * dt;
        let waist = walker.feet + Vec2::new(0.0, WAIST);
        for (entity, mut door, ..) in &mut doors {
            let bounds = door.bounds();
            let meets = |from: f32, to: f32| {
                let along = |x: f32| waist + Vec2::new(x * side, 0.0);
                entry(bounds, along(from), along(to)).is_some()
            };
            match door.state {
                State::Closed if meets(-2.0, HALF_WIDTH - 2.0 + step) => {
                    hits.push((entity, Hit::Push(side, Some(walker.unit))));
                }
                // `DoorDoodad.Use`.
                State::Open(opened_to, age)
                    if walker.is_hero
                        && walker.vel.x.abs() > CLOSING_SPEED
                        && age > CLOSING_DELAY
                        && opened_to != side
                        && meets(-12.0 - step, -7.0) =>
                {
                    door.state = State::Closed;
                    emit_sfx(&mut fb.sfx, Sfx::DoorClose);
                }
                _ => {}
            }
        }
    }

    for (entity, hit) in hits {
        let Ok((_, mut door, ..)) = doors.get_mut(entity) else {
            continue;
        };
        if !door.is_closed() {
            continue;
        }
        let slam = match hit {
            Hit::Push(side, unit) => Some((side, unit)),
            Hit::Kick(side) => Some((side, None)),
            Hit::Shot => None,
        };
        if let Some((side, opener)) = slam {
            door.state = State::Open(side, 0.0);
            emit_sfx(&mut fb.sfx, Sfx::DoorOpen);
            let at = door.middle + Vec2::new(SLAM_REACH * side, -TILE * 0.5);
            for (victim, mut mook, mut ex, tf) in &mut mooks {
                let feet = feet_of(tf, ex.kind.frame_dims().2);
                let size = ex.kind.unit_size();
                if !mook.alive
                    || opener == Some(victim)
                    || !unit_in_reach(at, Vec2::splat(SLAM_REACH), feet, size)
                {
                    continue;
                }
                // `DamageType.Knock` does not tear a body to pieces.
                let damage = SLAM_DAMAGE.min(ex.hp + 2);
                batter_mook(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    (victim, &mut mook, &mut ex, tf),
                    damage,
                    SLAM_FORCE * Vec2::new(side, 1.0),
                );
            }
        }
        if !matches!(hit, Hit::Push(..)) {
            let (_, offset, _) = door.picture();
            door.state = State::Broken(offset);
            splinter(&mut fb, door.middle);
        }
    }

    let mut closed = vec![];
    for (entity, mut door, mut tf, mut sprite) in &mut doors {
        if !door.holds.iter().all(|&(col, row)| grid.is_solid(col, row)) {
            // `DoodadDestroyable.Collapse`.
            commands.entity(entity).try_despawn();
            splinter(&mut fb, door.middle);
            continue;
        }
        if let State::Open(_, age) = &mut door.state {
            *age += dt;
        }
        if door.is_closed() {
            closed.push(door.bounds());
        }
        let (cell, offset, is_mirrored) = door.picture();
        let corner = Vec2::new(cell * SIZE.x, 0.0);
        sprite.rect = Some(Rect::from_corners(corner, corner + SIZE));
        sprite.flip_x = is_mirrored;
        tf.translation.x = door.middle.x + offset;
        let z = if door.is_closed() { Z_CLOSED } else { Z_OPEN };
        tf.translation.z = z + door.middle.x * 1e-5;
    }
    if grid.doors != closed {
        grid.doors = closed;
    }
}
