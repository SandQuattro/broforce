//! Hell laser beam (`LaserBeam.cs`, `LaserBeamVisuals.cs`, `BossLaserBeam` prefab).
//!
//! Summoned by `LevelEventActionType.CallLaserBeam (21)` (e.g., shooting down
//! the fake extraction helicopter at the end of `Satan Run`).
//!
//! Prefab constants (`BossLaserBeam` in `sharedObjectsReference.laserBeamPrefab`):
//! - `beamStartupDelayDelay = 1.0` s (charge-up telegraph tracking the target)
//! - `duration = 1.0` s (active firing phase dealing `15` damage every `0.025` s)
//! - `disappateTime = 0.4` s (fade-out & despawn)
//! - `beamWidth = 20.0`, `damageBeamWidth = 10.0`, `maxLength = 1000.0`

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, feet_of};
use crate::extraction::Z_HELI;
use crate::flame_worm::{enemy_step, strike_all};
use crate::helicopter::Helicopter;
use crate::parallax::TILE;
use crate::player::bros::damage_ground;
use crate::player::{EnemyExplosion, Player, PlayerFeedback, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

/// Rendered just in front of the extraction helicopter (`Z_HELI = -70.0`).
const Z_BEAM: f32 = Z_HELI + 0.8;
const STARTUP_DELAY: f32 = 1.0;
const DISSIPATE_TIME: f32 = 0.4;
const BEAM_WIDTH: f32 = 20.0;
const DAMAGE_WIDTH: f32 = 10.0;
const DAMAGE: i32 = 15;
const UNIT_DAMAGE: i32 = 12;
const DAMAGE_RATE: f32 = 0.025;
const MAX_LENGTH: f32 = 1000.0;
const HELI_AIM_OFFSET_Y: f32 = 16.0;
const HELI_HIT_OFFSET_Y: f32 = 20.0;
const HELI_HIT_RADIUS: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaserPhase {
    Charging,
    Firing,
    Dissipating,
}

#[derive(Component, Debug)]
#[require(Transform, Visibility)]
pub struct LaserBeam {
    pub origin: Vec2,
    pub direction: Vec2,
    pub target_heli: bool,
    pub length: f32,
    pub startup: f32,
    pub life: f32,
    pub dissipate: f32,
    pub phase: LaserPhase,
    damage_counter: f32,
    shake_counter: f32,
    sound_started: bool,
    dissipate_sound: bool,
}

#[derive(Component)]
pub enum BeamPart {
    Outer,
    Mid,
    Core,
    OriginFlare,
}

impl LaserBeam {
    pub fn end_point(&self) -> Vec2 {
        self.origin + self.direction * self.length
    }

    fn visual_width(&self) -> (f32, f32) {
        match self.phase {
            LaserPhase::Charging => {
                let t = (self.startup / STARTUP_DELAY).clamp(0.0, 1.0);
                // Thin crimson-orange charge-up beam building toward ignition.
                (BEAM_WIDTH * (0.12 + 0.38 * t), 0.35 + 0.45 * t)
            }
            LaserPhase::Firing => (BEAM_WIDTH, 1.0),
            LaserPhase::Dissipating => {
                let t = (self.dissipate / DISSIPATE_TIME).clamp(0.0, 1.0);
                (BEAM_WIDTH * t, t)
            }
        }
    }
}

/// Spawns a `BossLaserBeam` at `origin` either tracking the active extraction
/// `Helicopter` (`target_heli == true`) or aimed toward `aim_point`.
pub fn spawn_laser_beam(
    commands: &mut Commands,
    origin: Vec2,
    aim_point: Vec2,
    target_heli: bool,
    duration: f32,
) -> Entity {
    let dir = (aim_point - origin).normalize_or(Vec2::NEG_X);
    let angle = dir.y.atan2(dir.x);
    let tf = Transform::from_translation(origin.extend(Z_BEAM))
        .with_rotation(Quat::from_rotation_z(angle));
    let beam = LaserBeam {
        origin,
        direction: dir,
        target_heli,
        length: MAX_LENGTH,
        startup: 0.0,
        life: duration.max(0.05),
        dissipate: DISSIPATE_TIME,
        phase: LaserPhase::Charging,
        damage_counter: 0.0,
        shake_counter: 0.0,
        sound_started: false,
        dissipate_sound: false,
    };
    commands
        .spawn((beam, tf))
        .with_children(|parts| {
            // Outer crimson aura (`TintColour` fiery red-orange).
            parts.spawn((
                BeamPart::Outer,
                Sprite::from_color(
                    Color::srgba(0.95, 0.12, 0.04, 0.45),
                    Vec2::new(MAX_LENGTH, BEAM_WIDTH),
                ),
                Anchor::CENTER_LEFT,
                Transform::from_xyz(0.0, 0.0, 0.0),
            ));
            // Mid blazing orange-crimson shaft.
            parts.spawn((
                BeamPart::Mid,
                Sprite::from_color(
                    Color::srgba(1.0, 0.46, 0.08, 0.85),
                    Vec2::new(MAX_LENGTH, BEAM_WIDTH * 0.55),
                ),
                Anchor::CENTER_LEFT,
                Transform::from_xyz(0.0, 0.0, 0.05),
            ));
            // Inner white-hot core.
            parts.spawn((
                BeamPart::Core,
                Sprite::from_color(
                    Color::srgba(1.0, 0.96, 0.85, 0.95),
                    Vec2::new(MAX_LENGTH, BEAM_WIDTH * 0.24),
                ),
                Anchor::CENTER_LEFT,
                Transform::from_xyz(0.0, 0.0, 0.1),
            ));
            // Glowing source flare at `origin`.
            parts.spawn((
                BeamPart::OriginFlare,
                Sprite::from_color(
                    Color::srgba(1.0, 0.35, 0.06, 0.75),
                    Vec2::splat(BEAM_WIDTH * 1.6),
                ),
                Transform::from_xyz(0.0, 0.0, 0.12),
            ));
        })
        .id()
}

/// Raycasts `TerrainGrid` up to `MAX_LENGTH` along `dir` to match
/// `LaserBeam.RunLength` (`Physics.Raycast(..., 1000f, Map.groundLayerStrict)`).
fn raycast_terrain(grid: &TerrainGrid, origin: Vec2, dir: Vec2) -> (f32, bool) {
    const STEP: f32 = 4.0;
    let mut dist = 0.0;
    while dist < MAX_LENGTH {
        let p = origin + dir * dist;
        let col = ((p.x + TILE * 0.5) / TILE).floor() as i32;
        let row = ((p.y + TILE * 0.5) / TILE).floor() as i32;
        if grid.is_solid(col, row) {
            return (dist.max(4.0), true);
        }
        dist += STEP;
    }
    (MAX_LENGTH, false)
}

/// Shortest distance from `point` to line segment `a..=b`.
fn point_to_segment_dist(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq <= f32::EPSILON {
        return point.distance(a);
    }
    let t = ((point - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    point.distance(a + ab * t)
}

/// `LaserBeam.Update` + `LaserBeamVisuals.LateUpdate`: tracks target helicopter,
/// ticks charge-up -> firing -> dissipation, destroys targeted helicopters,
/// damages terrain & units along the beam, and animates visual beam widths.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_laser_beams(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    mut helicopters: Query<(&mut Helicopter, &Transform), Without<LaserBeam>>,
    heroes: Query<(&Transform, Option<&PlayerLife>), (With<Player>, Without<LaserBeam>)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut beams: Query<
        (Entity, &mut LaserBeam, &mut Transform, Option<&Children>),
        (Without<Mook>, Without<Helicopter>, Without<Player>),
    >,
    mut parts: Query<(&BeamPart, &mut Sprite), Without<LaserBeam>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let hero_feet = heroes
        .single()
        .ok()
        .filter(|(_, life)| !life.is_some_and(|l| l.dead))
        .map(|(tf, _)| feet_of(tf, SPRITE_OFFSET_Y));

    for (entity, mut beam, mut tf, children) in &mut beams {
        if !beam.sound_started {
            beam.sound_started = true;
            emit_sfx(&mut fb.sfx, Sfx::LaserBeam);
        }

        // `RunAngle`: track active extraction helicopter while `target_heli`.
        if beam.target_heli
            && let Some((_, heli_tf)) = helicopters
                .iter()
                .find(|(h, _)| !h.is_crashing())
                .or_else(|| helicopters.iter().next())
        {
            let target = heli_tf.translation.truncate() + Vec2::Y * HELI_AIM_OFFSET_Y;
            let delta = target - beam.origin;
            if delta.length_squared() > f32::EPSILON {
                beam.direction = delta.normalize();
            }
        }

        let (length, hit_ground) = raycast_terrain(&grid, beam.origin, beam.direction);
        beam.length = length;

        match beam.phase {
            LaserPhase::Charging => {
                beam.startup += dt;
                if beam.startup >= STARTUP_DELAY {
                    beam.phase = LaserPhase::Firing;
                    emit_sfx(&mut fb.sfx, Sfx::LaserBeam);
                    if let Some(shake) = fb.shake.as_deref_mut() {
                        shake.add(0.25);
                    }
                }
            }
            LaserPhase::Firing => {
                beam.life -= dt;
                beam.shake_counter += dt;
                if beam.shake_counter >= 0.1 {
                    beam.shake_counter -= 0.1;
                    if let Some(shake) = fb.shake.as_deref_mut() {
                        shake.add(0.2);
                    }
                }
                beam.damage_counter += dt;
                if beam.damage_counter >= DAMAGE_RATE {
                    beam.damage_counter -= DAMAGE_RATE;
                    let start = beam.origin;
                    let end = beam.end_point();
                    let reach = DAMAGE_WIDTH * 0.5;

                    // Destroy any helicopter intersected by the beam (`Helicopter.Damage`).
                    for (mut heli, heli_tf) in &mut helicopters {
                        if heli.is_crashing() {
                            continue;
                        }
                        let center = heli_tf.translation.truncate() + Vec2::Y * HELI_HIT_OFFSET_Y;
                        if point_to_segment_dist(center, start, end) <= HELI_HIT_RADIUS + reach {
                            heli.health -= DAMAGE;
                            emit_sfx(&mut fb.sfx, Sfx::Explosion);
                            emit_vfx(
                                &mut fb.vfx,
                                VfxEvent::Explosion {
                                    pos: center,
                                    radius: 32.0,
                                },
                            );
                        }
                    }

                    // `Map.HitUnits` along the beam.
                    strike_all(
                        &mut commands,
                        &mut fb,
                        &mut enemy_booms,
                        sprites.as_deref(),
                        &mut mooks,
                        hero_feet,
                        (UNIT_DAMAGE, beam.direction * 120.0),
                        |kind: MookKind, feet: Vec2| {
                            let mid = feet + Vec2::new(0.0, kind.unit_size().y * 0.5);
                            point_to_segment_dist(mid, start, end) <= reach + 6.0
                        },
                    );

                    // Damage terrain at the impact tip when blocked by solid ground.
                    if hit_ground {
                        damage_ground(&mut grid, &mut fb, end, DAMAGE_WIDTH, DAMAGE);
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::Explosion {
                                pos: end,
                                radius: 12.0,
                            },
                        );
                    }
                }
                if beam.life <= 0.0 {
                    beam.phase = LaserPhase::Dissipating;
                }
            }
            LaserPhase::Dissipating => {
                if !beam.dissipate_sound {
                    beam.dissipate_sound = true;
                }
                beam.dissipate -= dt;
                if beam.dissipate <= 0.0 {
                    commands.entity(entity).try_despawn();
                    continue;
                }
            }
        }

        // Update beam transform & visual child sizes/alphas.
        let angle = beam.direction.y.atan2(beam.direction.x);
        tf.translation = beam.origin.extend(Z_BEAM);
        tf.rotation = Quat::from_rotation_z(angle);
        let (width, alpha) = beam.visual_width();
        let flicker = if beam.phase == LaserPhase::Firing {
            0.9 + 0.2 * ((beam.life * 60.0).sin().abs())
        } else {
            1.0
        };
        if let Some(children) = children {
            for &child in children {
                let Ok((part, mut sprite)) = parts.get_mut(child) else {
                    continue;
                };
                match part {
                    BeamPart::Outer => {
                        sprite.custom_size = Some(Vec2::new(beam.length, width * 1.4 * flicker));
                        sprite.color = Color::srgba(0.95, 0.12, 0.04, 0.45 * alpha);
                    }
                    BeamPart::Mid => {
                        sprite.custom_size = Some(Vec2::new(beam.length, width * 0.65 * flicker));
                        sprite.color = Color::srgba(1.0, 0.46, 0.08, 0.85 * alpha);
                    }
                    BeamPart::Core => {
                        sprite.custom_size = Some(Vec2::new(beam.length, width * 0.28 * flicker));
                        sprite.color = Color::srgba(1.0, 0.96, 0.85, 0.95 * alpha);
                    }
                    BeamPart::OriginFlare => {
                        sprite.custom_size = Some(Vec2::splat(width * 1.8 * flicker));
                        sprite.color = Color::srgba(1.0, 0.35, 0.06, 0.75 * alpha);
                    }
                }
            }
        }
    }
}
