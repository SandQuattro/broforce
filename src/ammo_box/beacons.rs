use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::flame_worm::enemy_step;
use crate::player::PlayerFeedback;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

const BEACON_GRAVITY: f32 = 500.0;
const BEACON_HALF: Vec2 = Vec2::splat(3.5);
const MECH_DROP_FUSE: f32 = 0.85;
const PHEROMONE_LIFE: f32 = 2.0;
const PHEROMONE_DELAY: f32 = 0.3;
pub const PHEROMONE_X_RANGE: f32 = 128.0;
pub const PHEROMONE_Y_RANGE: f32 = 96.0;
pub const PHEROMONE_Y_OFFSET: f32 = 32.0;

/// Thrown `GrenadeAirstrike { callInMech: true }` flare that summons a dropped
/// empty American-painted pilotable `MookMech` from above the screen.
#[derive(Component, Debug, Clone)]
pub struct MechDropBeacon {
    pub vel: Vec2,
    pub life: f32,
    pub smoke_timer: f32,
}

/// Thrown `GrenaderAlienPheromones` sticky lure (`GrenaderAlienPheromones.cs`):
/// sticks to terrain, emits purple smoke plumes, and attracts aliens within
/// `128 × 96` px around `pos + (0, 32)`.
#[derive(Component, Debug, Clone)]
pub struct AlienPheromoneLure {
    pub vel: Vec2,
    pub life: f32,
    pub delay: f32,
    pub stuck: bool,
    pub smoke_timer: f32,
}

impl AlienPheromoneLure {
    pub fn is_active(&self) -> bool {
        self.delay <= 0.0 && self.life > 0.0
    }
}

pub fn spawn_mech_drop_beacon(
    commands: &mut Commands,
    image: Handle<Image>,
    ducking: bool,
    grounded: bool,
    pos: Vec2,
    dir: f32,
) {
    let (gx, gy, vx, vy) = if ducking && grounded {
        (pos.x + dir * 6.0, pos.y + 3.0, dir * 30.0, 70.0)
    } else {
        (pos.x + dir * 8.0, pos.y + 8.0, dir * 200.0, 150.0)
    };
    commands.spawn((
        MechDropBeacon {
            vel: Vec2::new(vx, vy),
            life: MECH_DROP_FUSE,
            smoke_timer: 0.0,
        },
        Sprite {
            image,
            custom_size: Some(Vec2::splat(16.0)),
            color: Color::srgb(0.45, 0.78, 1.0),
            ..default()
        },
        Transform::from_xyz(gx, gy, crate::player::Z_BULLET - 0.2),
    ));
}

pub fn spawn_pheromone_lure(
    commands: &mut Commands,
    image: Handle<Image>,
    ducking: bool,
    grounded: bool,
    pos: Vec2,
    dir: f32,
) {
    let (gx, gy, vx, vy) = if ducking && grounded {
        (pos.x + dir * 6.0, pos.y + 3.0, dir * 30.0, 70.0)
    } else {
        (pos.x + dir * 8.0, pos.y + 8.0, dir * 200.0, 150.0)
    };
    commands.spawn((
        AlienPheromoneLure {
            vel: Vec2::new(vx, vy),
            life: PHEROMONE_LIFE,
            delay: PHEROMONE_DELAY,
            stuck: false,
            smoke_timer: 0.0,
        },
        Sprite {
            image,
            custom_size: Some(Vec2::splat(16.0)),
            ..default()
        },
        Transform::from_xyz(gx, gy, crate::player::Z_BULLET - 0.2),
    ));
}

/// Steps active [`MechDropBeacon`] flares and [`AlienPheromoneLure`] sticky grenades.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_supply_beacons(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    interactive: Option<Res<crate::bosses::InteractiveSprites>>,
    cameras: Query<&Transform, With<crate::parallax::ParallaxCamera>>,
    mut fb: PlayerFeedback,
    mut beacons: Query<
        (Entity, &mut MechDropBeacon, &mut Transform),
        (
            Without<AlienPheromoneLure>,
            Without<crate::parallax::ParallaxCamera>,
        ),
    >,
    mut lures: Query<
        (Entity, &mut AlienPheromoneLure, &mut Transform),
        (
            Without<MechDropBeacon>,
            Without<crate::parallax::ParallaxCamera>,
        ),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let cam_top = cameras.single().map_or(240.0, |c| {
        c.translation.y + crate::parallax::VIEW_HALF_WIDTH * 9.0 / 16.0
    });

    for (entity, mut beacon, mut tf) in &mut beacons {
        let prev = tf.translation.truncate();
        beacon.vel.y -= BEACON_GRAVITY * dt;
        let mut next = prev + beacon.vel * dt;
        if crate::terrain::collides_solid_centered(&grid, Vec2::new(next.x, prev.y), BEACON_HALF) {
            beacon.vel.x *= -0.6;
            beacon.vel.y *= 0.8;
            next.x = prev.x;
        }
        if crate::terrain::collides_solid_centered(&grid, Vec2::new(next.x, next.y), BEACON_HALF) {
            if beacon.vel.y < 0.0 {
                beacon.vel.x *= 0.48;
            }
            beacon.vel.y *= -0.4;
            next.y = prev.y;
        }
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        tf.rotate_z(-beacon.vel.x.signum() * 5.0 * dt);
        beacon.smoke_timer += dt;
        if beacon.smoke_timer >= 0.06 {
            beacon.smoke_timer -= 0.06;
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::PuffDisappear {
                    pos: next + Vec2::Y * 4.0,
                },
            );
        }
        beacon.life -= dt;
        if beacon.life <= 0.0 {
            crate::bosses::spawn_dropped_mech(
                &mut commands,
                interactive.as_deref(),
                next.x,
                cam_top + 200.0,
            );
            emit_sfx(&mut fb.sfx, Sfx::Explosion);
            emit_vfx(&mut fb.vfx, VfxEvent::PuffRing { pos: next });
            commands.entity(entity).try_despawn();
        }
    }

    for (entity, mut lure, mut tf) in &mut lures {
        let prev = tf.translation.truncate();
        if lure.stuck {
            if !crate::terrain::collides_solid_centered(&grid, prev, BEACON_HALF * 2.0) {
                lure.stuck = false;
            }
        } else {
            lure.vel.y -= BEACON_GRAVITY * dt;
            let next = prev + lure.vel * dt;
            if crate::terrain::collides_solid_centered(&grid, next, BEACON_HALF) {
                lure.stuck = true;
                lure.vel = Vec2::ZERO;
            } else {
                tf.translation.x = next.x;
                tf.translation.y = next.y;
                tf.rotate_z(-lure.vel.x.signum() * 8.0 * dt);
            }
        }
        if lure.delay > 0.0 {
            lure.delay = (lure.delay - dt).max(0.0);
        }
        let rate = if lure.stuck { 0.034 } else { 0.1 };
        lure.smoke_timer += dt;
        if lure.smoke_timer >= rate {
            lure.smoke_timer -= rate;
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::PuffDisappear {
                    pos: tf.translation.truncate() + Vec2::Y * 4.0,
                },
            );
        }
        lure.life -= dt;
        if lure.life <= 0.0 {
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::PuffRing {
                    pos: tf.translation.truncate(),
                },
            );
            commands.entity(entity).try_despawn();
        }
    }
}
