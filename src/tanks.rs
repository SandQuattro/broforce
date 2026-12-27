//! The turrets of the tanks, their wrecks, and what carries the hero on them
//! (`Tank`, `TankWeapon`).

use bevy::prelude::*;

use crate::doodads::{DoodadSprites, Mook, MookExtra};
use crate::enemies::{MookTank, TankKind};
use crate::flame_worm::enemy_step;
use crate::player::{EnemyExplosion, PlayerFeedback};
use crate::terrain::OneWayPlatform;
use crate::vehicles::{Roofs, blow_up, blow_up_around};

const CELL: f32 = 64.0;
/// `SpriteSM.offset`: the middles of the pictures above the ground.
const HULL_SPRITE: f32 = 21.0;
const TURRET_SPRITE: f32 = 39.0;
/// The colliders of the prefabs, which are platforms.
const HULL_HALF: f32 = 29.0;
const HULL_TOP: f32 = 24.0;
const TURRET_WRECK: usize = 5;
/// `DeathAtDelay`, and the blast of `TankWeapon.MakeEffectsDeath`.
const TURRET_FUSE: f32 = 0.6;
const TURRET_BLAST: Vec2 = Vec2::new(0.0, 31.0);
const TURRET_REACH: Vec2 = Vec2::new(32.0, 16.0);
const TURRET_LIFT: f32 = 300.0;
/// `rocketHoles` from the middle of the tank to its front, and where the rocket
/// appears before a hole.
const ROCKET_HOLES: [Vec2; 4] = [
    Vec2::new(14.0, 44.0),
    Vec2::new(5.0, 44.0),
    Vec2::new(14.0, 33.0),
    Vec2::new(5.0, 33.0),
];
const ROCKET_OFFSET: Vec2 = Vec2::new(5.0, 1.0);
pub const ROCKETS: u8 = ROCKET_HOLES.len() as u8;

#[derive(Component)]
pub struct TankTurret;

impl MookTank {
    pub fn feet(tf: &Transform) -> Vec2 {
        tf.translation.truncate() - Vec2::Y * HULL_SPRITE
    }

    pub fn put(tf: &mut Transform, feet: Vec2) {
        (tf.translation.x, tf.translation.y) = (feet.x, feet.y + HULL_SPRITE);
    }

    /// Where a rocket starts that leaves `wave_left` others in the salvo.
    pub fn muzzle(&self, feet: Vec2) -> Vec2 {
        let hole = ROCKET_HOLES[usize::from(ROCKETS - 1 - self.wave_left)] + ROCKET_OFFSET;
        feet + Vec2::new(hole.x * self.facing, hole.y)
    }

    fn roofs(&self, feet: Vec2) -> [OneWayPlatform; 2] {
        // From the middle of the tank to its front, half the width, and the top.
        let (front, half, top) = match self.kind {
            TankKind::Rocket => (2.0, 16.0, 54.0),
            TankKind::MookLauncher => (-7.0, 17.0, 55.25),
        };
        [(0.0, HULL_HALF, HULL_TOP), (front, half, top)].map(|(front, half, top)| {
            let x = feet.x + front * self.facing;
            OneWayPlatform {
                min_x: x - half,
                max_x: x + half,
                top: feet.y + top,
                is_floor: false,
            }
        })
    }
}

pub fn frame_rect(frame: usize) -> Rect {
    let left = frame as f32 * CELL;
    Rect::new(left, 0.0, left + CELL, CELL)
}

pub fn spawn_tank(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    kind: TankKind,
    cell: (i32, i32),
    feet: Vec2,
    z: f32,
) -> Entity {
    let part = |image: &Handle<Image>| Sprite {
        image: image.clone(),
        rect: Some(frame_rect(0)),
        ..default()
    };
    // The hull covers the turret.
    let above = Vec3::new(0.0, TURRET_SPRITE - HULL_SPRITE, -0.002);
    let turret = part(&sprites.mook_tank_turrets[kind as usize]);
    commands
        .spawn((
            MookTank::new(kind, cell),
            part(&sprites.mook_tank_chassis),
            Transform::from_xyz(feet.x, feet.y + HULL_SPRITE, z),
        ))
        .with_child((TankTurret, turret, Transform::from_translation(above)))
        .id()
}

/// `Tank.Death`, and `TankWeapon.Death` a little later.
pub fn wreck_tanks(
    mut commands: Commands,
    time: Res<Time>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut tanks: Query<(&mut MookTank, &Transform), Without<Mook>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (mut tank, tf) in &mut tanks {
        let feet = MookTank::feet(tf);
        if !tank.dead && tank.hp <= 0 {
            tank.dead = true;
            tank.vel.x = 0.0;
            tank.turret_fuse = TURRET_FUSE;
            blow_up(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                &mut mooks,
                feet,
            );
        } else if tank.turret_fuse > 0.0 {
            tank.turret_fuse -= dt;
            if tank.turret_fuse <= 0.0 {
                blow_up_around(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    &mut mooks,
                    feet + TURRET_BLAST,
                    (TURRET_REACH, TURRET_LIFT),
                );
            }
        }
    }
}

/// Turns the turret with the hull, shows its wreck, and puts the platforms on
/// their places.
pub fn dress_tanks(
    mut tanks: Query<(&MookTank, &Transform, &mut Roofs, &Children)>,
    mut turrets: Query<&mut Sprite, With<TankTurret>>,
) {
    for (tank, tf, mut roofs, parts) in &mut tanks {
        roofs.0 = tank.roofs(MookTank::feet(tf)).to_vec();
        let is_wreck = tank.dead && tank.turret_fuse <= 0.0;
        for part in parts {
            if let Ok(mut turret) = turrets.get_mut(*part) {
                turret.flip_x = tank.facing > 0.0;
                turret.rect = Some(frame_rect(if is_wreck { TURRET_WRECK } else { 0 }));
            }
        }
    }
}
