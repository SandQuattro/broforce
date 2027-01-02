//! The balls of fire that bosses throw (`FireBall`, `FireballBombardment`).

use bevy::prelude::*;

use crate::assets::bro_defs::{BROS, ProjectileDef};
use crate::audio::{Sfx, emit_sfx};
use crate::block_fires::Ignition;
use crate::doodads::{
    Blaze, DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, Z_ENEMY_BULLET, frame_rect,
    unit_in_reach,
};
use crate::enemies::EnemyRocket;
use crate::flame_worm::{FRAME, enemy_step, strike_all, strike_hero};
use crate::hanging::{cell_of, chance};
use crate::parallax::TILE;
use crate::player::bros::burt_brommer::WallPierce;
use crate::player::bros::return_zone::{Shot, returned_damage};
use crate::player::bros::{damage_ground, damage_ground_range};
use crate::player::{EnemyExplosion, Player, PlayerFeedback, raycast_solid_terrain};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

const LIFE: f32 = 5.0;
/// `explosionRange`, `groundDamage`, and the blow to the units.
const BLAST_RANGE: f32 = 32.0;
const BLAST_DIG: i32 = 15;
pub const BLAST_DAMAGE: i32 = 9;
const BLAST_FORCE: Vec2 = Vec2::new(120.0, 300.0);
/// `dropAfterTime` of those that fall.
const FLIGHT: f32 = 0.2;
const GRAVITY: f32 = 200.0;
const DRAG: f32 = 0.5;

#[derive(Clone, Copy, PartialEq)]
pub enum FireKind {
    /// `Fireball Boneworm`.
    Worm,
    /// `Fireball Satan`.
    Ball,
    /// `Fireball Satan Flames`.
    Flame,
    /// `Fireball Bombardment`.
    Bombardment,
}

/// The fields of the prefab of a kind.
struct Look {
    /// `projectileSize`.
    size: f32,
    /// `wallsToCrush`: the steps in the ground up to the end.
    walls: u8,
    /// `explodeAtDeath`.
    blasts: bool,
    /// `flameRate`.
    trail: f32,
    /// The size of the sprite, and how far ahead it lies.
    picture: f32,
    ahead: f32,
    /// `burnRange` and `burnAroundChance`.
    burns: (f32, f32),
}

impl FireKind {
    /// `damage`.
    fn damage(self) -> i32 {
        match self {
            Self::Worm => 1,
            Self::Ball => 15,
            Self::Flame => 3,
            Self::Bombardment => 10,
        }
    }

    fn look(self) -> Look {
        let (size, walls, blasts, trail, picture, ahead, burns) = match self {
            Self::Worm => (8.0, 1, false, 0.02, 24.0, 3.0, (25.0, 0.1)),
            Self::Ball => (10.0, 3, true, 0.02, 24.0, 3.0, (41.0, 1.0)),
            Self::Flame => (8.0, 1, false, 0.0167, 24.0, 3.0, (41.0, 1.0)),
            // It makes three steps in a frame.
            Self::Bombardment => (9.0, 1, true, 0.05, 16.0, 6.0, (41.0, 0.3)),
        };
        Look {
            size,
            walls,
            blasts,
            trail,
            picture,
            ahead,
            burns,
        }
    }

    fn falls(self) -> bool {
        matches!(self, Self::Worm | Self::Flame)
    }
}

#[derive(Component)]
pub struct Fireball {
    kind: FireKind,
    vel: Vec2,
    age: f32,
    flame: f32,
    walls: u8,
}

impl Fireball {
    /// The velocity and the shot that a zone of Mr. Anderbro turns it into.
    pub fn returned(&self, ball: &mut EntityCommands) -> (Vec2, Shot, ProjectileDef) {
        let look = self.kind.look();
        if self.walls > 1 {
            ball.insert(WallPierce {
                left: i32::from(self.walls) - 1,
                last_cell: None,
            });
        }
        let shot = Shot::Fire {
            trail: look.trail,
            drops_in: self.kind.falls().then_some(FLIGHT - self.age),
        };
        let def = ProjectileDef {
            class: "FireBall",
            sprite: Some("biomes/enemies/worm_fireball.rgba"),
            frame_w: 32.0,
            frame_h: 32.0,
            frames: 16,
            draw_w: look.picture,
            draw_h: look.picture,
            damage: returned_damage(self.kind.damage()),
            life: LIFE - self.age,
            size: look.size,
            explode_range: if look.blasts { BLAST_RANGE } else { 0.0 },
            ..BROS[0].projectile
        };
        (self.vel, shot, def)
    }
}

/// `FireBall.Update` after `dropAfterTime`.
pub fn sink(vel: Vec2, dt: f32) -> Vec2 {
    (vel - Vec2::new(0.0, GRAVITY * dt)) * (1.0 - DRAG * dt)
}

pub fn throw(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    kind: FireKind,
    at: Vec2,
    vel: Vec2,
) {
    let look = kind.look();
    let sprite = Sprite {
        image: sprites.map_or_else(default, |sprites| sprites.worm_fireball.clone()),
        rect: Some(frame_rect(0, 0, 32.0)),
        custom_size: Some(Vec2::splat(look.picture)),
        ..default()
    };
    let fire = Fireball {
        kind,
        vel,
        age: 0.0,
        flame: 0.0,
        walls: look.walls,
    };
    let way = vel.normalize_or_zero();
    let tf = Transform::from_translation((at + way * look.ahead).extend(Z_ENEMY_BULLET))
        .with_rotation(Quat::from_rotation_z(way.to_angle()));
    let ball = commands.spawn((fire, sprite, tf)).id();
    if kind == FireKind::Bombardment {
        mark_fall(commands, ball, at, vel, MARK);
    }
}

fn meets_ground(grid: &TerrainGrid, at: Vec2, reach: f32) -> bool {
    let cells = |at: f32| cell_of(at - reach)..=cell_of(at + reach);
    cells(at.y).any(|row| {
        cells(at.x).any(|col| {
            let middle = Vec2::new(col as f32, row as f32) * TILE;
            let gap = (at - middle).abs() - Vec2::splat(TILE * 0.5);
            grid.is_solid(col, row) && gap.max(Vec2::ZERO).length() <= reach
        })
    })
}

/// `FireBall.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly_fireballs(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut fires: Query<
        (Entity, &mut Fireball, &mut Transform, &mut Sprite),
        (Without<Mook>, Without<Player>),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let heroes = hero.all_feet();
    for (entity, mut fire, mut tf, mut sprite) in &mut fires {
        let look = fire.kind.look();
        fire.age += dt;
        if fire.kind.falls() && fire.age > FLIGHT {
            fire.vel = sink(fire.vel, dt);
        }
        let ahead = tf.rotation.mul_vec3(Vec3::X * look.ahead).truncate();
        let at = tf.translation.truncate() - ahead + fire.vel * dt;
        let way = fire.vel.normalize_or_zero();
        tf.rotation = Quat::from_rotation_z(way.to_angle());
        (tf.translation.x, tf.translation.y) = (at + way * look.ahead).into();
        let frame = (fire.age / FRAME) as usize % 16;
        sprite.rect = Some(frame_rect(frame, 0, 32.0));
        fire.flame += dt;
        if fire.flame > look.trail {
            fire.flame -= look.trail;
            emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos: at });
        }

        // `HitWalls`.
        let (back, reach) = (at - way * look.size, look.size * 0.8);
        if meets_ground(&grid, back, reach) {
            damage_ground(&mut grid, &mut fb, back, reach, 1);
            fire.walls -= 1;
        }
        let is_near = |reach: f32| {
            move |kind: MookKind, feet: Vec2| {
                unit_in_reach(at, Vec2::splat(reach), feet, kind.unit_size())
            }
        };
        // `HitUnits`: only the worm is an enemy of the soldiers too.
        let is_hit = if fire.kind == FireKind::Worm {
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                &mut mooks,
                &heroes,
                (1, fire.vel),
                is_near(look.size),
            )
        } else {
            let is_near = is_near(look.size);
            let hit = heroes
                .iter()
                .find(|feet| is_near(MookKind::Regular, **feet));
            if let Some(feet) = hit {
                strike_hero(&mut enemy_booms, *feet, 1);
            }
            hit.is_some()
        };
        if fire.walls > 0 && !is_hit && fire.age <= LIFE {
            continue;
        }
        commands.entity(entity).try_despawn();
        // `MakeEffects`.
        let (burn_range, burns_at) = look.burns;
        if chance(at.x + fire.age) <= burns_at {
            commands.spawn(Blaze::new(burn_range, 1).lighting_blocks().at(at));
            commands.spawn(Ignition::Rays(burn_range).at(at));
        }
        if !look.blasts {
            emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos: at });
            continue;
        }
        let radius = BLAST_RANGE;
        emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos: at, radius });
        emit_sfx(&mut fb.sfx, Sfx::Explosion);
        damage_ground_range(&mut grid, &mut fb, at, radius, BLAST_DIG);
        strike_all(
            &mut commands,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            &mut mooks,
            &[],
            (BLAST_DAMAGE, BLAST_FORCE),
            is_near(radius),
        );
        if let Some(booms) = enemy_booms.as_deref_mut() {
            booms.write(EnemyExplosion {
                pos: at,
                radius,
                damage: BLAST_DAMAGE,
            });
        }
    }
}

/// Under the balls.
const Z_LINE: f32 = Z_ENEMY_BULLET - 0.5;
const Z_CROSS: f32 = Z_ENEMY_BULLET - 0.4;
const LINE_WIDTH: f32 = 8.0;
/// `lineGrowSpeed` in the slow time of `t`.
const LINE_GROW: f32 = 660.0;
const LINE_MAX: f32 = 1500.0;
const LINE_SIGHT: f32 = 1000.0;

/// The look of a [`FallLine`].
#[derive(Clone, Copy)]
pub struct Mark {
    /// The end of `colorGradient`: its beginning is far over the picture.
    pub color: Color,
    /// `lineM` at the hit on the ground.
    pub left: f32,
    /// `lineFadeSpeed` in the slow time of `t`.
    pub fade: f32,
    /// It reaches down when the ground is gone.
    pub follows: bool,
}

const MARK: Mark = Mark {
    color: Color::srgba(0.87, 0.0, 0.0, 0.93),
    left: 1.0,
    fade: 1.65,
    follows: true,
};

/// The way of a ball or a shell of the bombardment.
#[derive(Component)]
pub struct FallLine {
    bomb: Entity,
    mark: Mark,
    from: Vec2,
    way: Vec2,
    /// Its length up to the hit on the ground.
    grown: Option<f32>,
    /// What is left of its colour then.
    left: f32,
    cross: Option<Entity>,
}

/// `animatedRestFrame`, `restTime`, and `animatedFinishFrame`.
const CROSS_REST: usize = 8;
const CROSS_TIME: f32 = 2.0;
const CROSS_FRAMES: usize = 18;

/// The place where it will fall (`AnimatedIcon`).
#[derive(Component)]
pub struct FallCross(f32);

impl FallCross {
    /// When it begins to go away.
    const LEAVES: f32 = (CROSS_REST + 1) as f32 * FRAME + CROSS_TIME;

    fn frame(&self) -> usize {
        if self.0 < Self::LEAVES {
            ((self.0 / FRAME) as usize).min(CROSS_REST)
        } else {
            CROSS_REST + 1 + ((self.0 - Self::LEAVES) / FRAME) as usize
        }
    }
}

pub fn mark_fall(commands: &mut Commands, bomb: Entity, from: Vec2, vel: Vec2, mark: Mark) {
    let way = vel.normalize_or_zero();
    let line = FallLine {
        bomb,
        mark,
        from,
        way,
        grown: Some(0.0),
        left: mark.left,
        cross: None,
    };
    let turn = Quat::from_rotation_z(way.to_angle());
    commands.spawn((
        line,
        Sprite::from_color(mark.color, Vec2::ZERO),
        Transform::from_translation(from.extend(Z_LINE)).with_rotation(turn),
    ));
}

/// Where the line meets the ground, or the ground 7 px beside it.
fn landing(grid: &TerrainGrid, from: Vec2, way: Vec2) -> Option<Vec2> {
    [0.0, 7.0, -7.0].into_iter().find_map(|side| {
        let aside = Vec2::new(way.y, -way.x) * side;
        let hit = raycast_solid_terrain(grid, from + aside, way, LINE_SIGHT);
        hit.map(|(at, ..)| at - aside)
    })
}

/// `RunLine` of `FireballBombardment` and `RocketBombardment`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn mark_falls(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    fb: PlayerFeedback,
    sprites: Option<Res<DoodadSprites>>,
    bombs: Query<(), Or<(With<Fireball>, With<EnemyRocket>)>>,
    mut lines: Query<(Entity, &mut FallLine, &mut Transform, &mut Sprite)>,
    mut crosses: Query<(Entity, &mut FallCross, &mut Transform, &mut Sprite), Without<FallLine>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut line, mut tf, mut sprite) in &mut lines {
        let mut cross = line.cross.and_then(|cross| crosses.get_mut(cross).ok());
        if !bombs.contains(line.bomb) {
            commands.entity(entity).try_despawn();
            if let Some((_, cross, ..)) = &mut cross {
                cross.0 = cross.0.max(FallCross::LEAVES);
            }
            continue;
        }
        let end = if let Some(grown) = line.grown {
            let grown = grown + LINE_GROW * dt;
            let end = line.from + line.way * grown;
            line.grown = (grown < LINE_MAX).then_some(grown);
            if raycast_solid_terrain(&grid, line.from, line.way, grown).is_some() {
                line.grown = None;
                let sprite = Sprite {
                    image: sprites
                        .as_deref()
                        .map_or_else(default, |sprites| sprites.fall_cross.clone()),
                    rect: Some(frame_rect(0, 0, 32.0)),
                    ..default()
                };
                let tf = Transform::from_translation(end.extend(Z_CROSS));
                line.cross = Some(commands.spawn((FallCross(0.0), sprite, tf)).id());
            }
            Some(end)
        } else {
            line.left = (line.left - line.mark.fade * dt).max(0.0);
            let follows = line.mark.follows;
            follows
                .then(|| landing(&grid, line.from, line.way))
                .flatten()
        };
        let color = line.mark.color;
        sprite.color = color.with_alpha(color.alpha() * line.left.min(1.0));
        if let Some(end) = end {
            sprite.custom_size = Some(Vec2::new(end.distance(line.from), LINE_WIDTH));
            tf.translation = end.midpoint(line.from).extend(Z_LINE);
            if let Some((_, _, mut tf, _)) = cross {
                tf.translation = end.extend(Z_CROSS);
            }
        }
    }
    for (entity, mut cross, _, mut sprite) in &mut crosses {
        cross.0 += dt;
        sprite.rect = Some(frame_rect(cross.frame(), 0, 32.0));
        if cross.frame() >= CROSS_FRAMES {
            commands.entity(entity).try_despawn();
        }
    }
}
