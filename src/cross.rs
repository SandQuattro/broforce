//! `Torture cross X`: a captive of Hell and the seagulls on his cross.

use bevy::ecs::message::MessageCursor;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::alarm_wave::AlarmWave;
use crate::assets::decor_prefabs::Perch;
use crate::audio::{Sfx, emit_sfx};
use crate::decor::layer;
use crate::doodads::{DoodadSprites, EnemyBullet, Z_DOODAD};
use crate::flame_worm::enemy_step;
use crate::hanging::{cell_of, chance};
use crate::hearing::Whisper;
use crate::parallax::TILE;
use crate::player::{AcidExplosion, Bullet, Explosion, PlayerFeedback, StrikeBox};
use crate::terrain::{TerrainGrid, Z_BACKWALL};
use crate::vehicles::hero_truck::HeroTruck;
use crate::vfx::{Breakable, VfxEvent, emit_vfx};
use crate::villagers::{Captive, crucify, crucify_villager};

const Z_CROSS: f32 = Z_DOODAD + 0.32;
const Z_GULL: f32 = Z_DOODAD + 0.36;
/// `zOffset`: one in the air is behind the level.
const Z_GULL_IN_AIR: f32 = Z_BACKWALL - 1.0;

const BEAMS: Rect = Rect {
    min: Vec2::new(2.0, 5.0),
    max: Vec2::new(28.0, 48.0),
};
/// The middle of the picture.
const MIDDLE: Vec2 = Vec2::new(0.0, 12.0);

/// `Torture DoodadCrucifix` wooden beams (`jungle_destructables`, `ll=(0,160), pd=(32,48)`).
const CRUCIFIX_BEAMS: Rect = Rect {
    min: Vec2::new(0.0, 112.0),
    max: Vec2::new(32.0, 160.0),
};
/// `Torture DoodadCrucifix Skeleton` (`jungle_destructables`, `ll=(80,237), pd=(16,20)`).
const CRUCIFIX_SKELETON: Rect = Rect {
    min: Vec2::new(80.0, 217.0),
    max: Vec2::new(96.0, 237.0),
};
const CRUCIFIX_SEATS: [Perch; 2] = [
    Perch {
        at: [10.01, 27.03],
        lift: 8.0,
        chance: 0.7,
    },
    Perch {
        at: [-11.02, 27.03],
        lift: 8.0,
        chance: 0.7,
    },
];

#[derive(Component)]
pub struct Cross {
    /// Its place, 8 px over the ground.
    at: Vec2,
    captive: Option<Entity>,
    /// The time left before it falls, once its ground is gone.
    shakes: Option<f32>,
    speed: f32,
}

pub fn raise_cross(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) {
    let z = pos.x.rem_euclid(1000.0) * 1e-5;
    let captive = crucify(commands, sprites, pos);
    commands.spawn((
        Cross {
            at: pos,
            captive: Some(captive),
            shakes: None,
            speed: 0.0,
        },
        Sprite {
            image: sprites.torture_devices.clone(),
            rect: Some(BEAMS),
            custom_size: Some(BEAMS.size()),
            ..default()
        },
        Transform::from_translation((pos + MIDDLE).extend(Z_CROSS + z)),
    ));
    for (i, perch) in SEATS.iter().enumerate() {
        let seed = pos.x + pos.y * 0.7 + i as f32;
        let z = Z_GULL + z + 0.01 * i as f32;
        let image = &sprites.seagull;
        seat_gull(commands, image, perch, pos.extend(z), seed, i == 1, true);
    }
}

/// `Torture DoodadCrucifix` (`DoodadType.VillagerCaptured` var 0) and
/// `Torture DoodadCrucifix Skeleton` (var 5).
pub fn raise_crucifix(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    pos: Vec2,
    is_skeleton: bool,
) {
    let z = pos.x.rem_euclid(1000.0) * 1e-5;
    let captive = (!is_skeleton).then(|| crucify_villager(commands, sprites, pos));
    let mut beam = commands.spawn((
        Cross {
            at: pos,
            captive,
            shakes: None,
            speed: 0.0,
        },
        Sprite {
            image: sprites.beehive.clone(),
            rect: Some(CRUCIFIX_BEAMS),
            custom_size: Some(CRUCIFIX_BEAMS.size()),
            ..default()
        },
        Transform::from_translation((pos + MIDDLE).extend(Z_CROSS + z)),
    ));
    if is_skeleton {
        // Child `CrucifiedMook` at `(-0.19, 10)` + `offset (0, 8)` = `(-0.19, 18)`,
        // i.e. `(-0.19, 6)` relative to the beam centre `(0, 12)`.
        beam.with_child((
            Sprite {
                image: sprites.beehive.clone(),
                rect: Some(CRUCIFIX_SKELETON),
                custom_size: Some(CRUCIFIX_SKELETON.size()),
                ..default()
            },
            Transform::from_xyz(-0.19, 6.0, 0.01),
        ));
    }
    for (i, perch) in CRUCIFIX_SEATS.iter().enumerate() {
        let seed = pos.x + pos.y * 0.7 + i as f32;
        let z = Z_GULL + z + 0.01 * i as f32;
        let image = &sprites.seagull;
        seat_gull(commands, image, perch, pos.extend(z), seed, i == 1, true);
    }
}

/// `WildLife.Start`: it is not always there.
fn seat_gull(
    commands: &mut Commands,
    image: &Handle<Image>,
    perch: &Perch,
    pos: Vec3,
    seed: f32,
    is_mirrored: bool,
    pecks: bool,
) {
    if chance(seed) > perch.chance {
        return;
    }
    let at = pos + Vec2::from(perch.at).extend(0.0);
    let first_peck = if pecks {
        pause(chance(seed + 0.3))
    } else {
        f32::INFINITY
    };
    commands.spawn((
        Gull {
            at: at.truncate(),
            clock: -first_peck,
            rolls: seed,
            flight: None,
        },
        Sprite {
            image: image.clone(),
            rect: Some(gull_cell(0, 0)),
            custom_size: Some(GULL),
            flip_x: is_mirrored,
            ..default()
        },
        Transform::from_translation(at + Vec3::Y * perch.lift),
    ));
}

/// One in a tree or on an impaled mook: it looks to any side and does not peck.
pub fn perch_gull(commands: &mut Commands, image: &Handle<Image>, perch: &Perch, pos: Vec3) {
    let seed = pos.x + pos.y * 0.7 + perch.at[0];
    let is_mirrored = chance(seed + 0.6) > 0.5;
    seat_gull(commands, image, perch, pos, seed, is_mirrored, false);
}

/// One on the ground looks to any side and pecks.
pub fn land_gull(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) {
    let seed = pos.x + pos.y * 0.7;
    let (is_mirrored, place) = (chance(seed + 0.6) > 0.5, pos.extend(layer(-6.0)));
    let gull = &sprites.seagull;
    seat_gull(commands, gull, &ON_GROUND, place, seed, is_mirrored, true);
}

/// `DoodadDestroyable`: a cross without ground falls and breaks.
#[allow(clippy::too_many_arguments)]
pub fn update_crosses(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    sprites: Option<Res<DoodadSprites>>,
    grid: Res<TerrainGrid>,
    mut crosses: Query<(Entity, &mut Cross, &mut Transform)>,
    mut captives: Query<(&Captive, &mut Transform), Without<Cross>>,
) {
    const SHAKE_TIME: f32 = 0.3;
    const GRAVITY: f32 = 800.0;

    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    for (entity, mut cross, mut tf) in &mut crosses {
        let (col, row) = (cell_of(cross.at.x), cell_of(cross.at.y));
        let has_ground = grid.is_solid(col, row - 1);
        let Some(shakes) = cross.shakes else {
            if !has_ground {
                cross.shakes = Some(SHAKE_TIME);
            }
            continue;
        };
        let before = tf.translation;
        cross.shakes = Some(shakes - dt);
        let mut aside = 0.0;
        if shakes > 0.0 {
            aside = (shakes * 60.0).sin() * 1.5;
        } else {
            cross.speed += GRAVITY * dt;
            cross.at.y -= cross.speed * dt;
        }
        let place = cross.at + MIDDLE + Vec2::new(aside, 0.0);
        tf.translation = place.extend(before.z);
        let captive = cross
            .captive
            .and_then(|id| captives.get_mut(id).ok().map(|c| (id, c)));
        let is_down = cross.speed > 0.0 && has_ground && cross.at.y <= row as f32 * TILE;
        if !is_down && cross.at.y > 0.0 {
            if let Some((_, (_, mut tf_captive))) = captive {
                tf_captive.translation += tf.translation - before;
            }
            continue;
        }
        if let Some((id, (captive, tf))) = captive {
            let at = tf.translation.truncate();
            captive.free(&mut commands, &sprites, id, at, false);
        }
        commands.entity(entity).try_despawn();
        let gibs = VfxEvent::DoodadGibs {
            doodad: Breakable::Cross,
            pos: cross.at,
            force: Vec2::ZERO,
            vel: Vec2::new(3.0, 56.0),
        };
        emit_vfx(&mut fb.vfx, gibs);
    }
}

const GULL: Vec2 = Vec2::splat(16.0);
const SEATS: [Perch; 2] = [
    Perch {
        at: [7.36, 29.47],
        lift: 8.0,
        chance: 0.7,
    },
    Perch {
        at: [-7.51, 29.44],
        lift: 8.0,
        chance: 0.7,
    },
];

/// The gull that a level places (`DoodadType.Animal`), with regard to the cell.
const ON_GROUND: Perch = Perch {
    at: [0.0, 0.0],
    lift: -4.0,
    chance: 0.7,
};

/// `JungleSeagull` and `JungleSeagullSmart`.
#[derive(Component)]
pub struct Gull {
    at: Vec2,
    clock: f32,
    rolls: f32,
    flight: Option<Flight>,
}

struct Flight {
    frame: usize,
    vel: Vec2,
    /// `target`, and `xDiff` with `yDiff`.
    goal: Vec2,
    gap: Vec2,
    /// `returnForce` and `xTargetM`.
    pull: f32,
    haste: f32,
    squawk: f32,
    flap: f32,
}

fn gull_cell(col: usize, row: usize) -> Rect {
    let corner = Vec2::new(col as f32, row as f32) * GULL;
    Rect::from_corners(corner, corner + GULL)
}

/// Before one pecks again: `pauseTime` and `pauseTimeRandomAddition`.
fn pause(roll: f32) -> f32 {
    10.0 + 10.0 * roll
}

impl Gull {
    fn roll(&mut self) -> f32 {
        self.rolls += 1.7;
        chance(self.rolls)
    }

    /// `Disturb`.
    fn take_off(&mut self) {
        const START: f32 = 10.0;
        let jolt = Vec2::new(self.roll(), self.roll()) * 32.0 - 16.0;
        let haste = 0.75 + 0.5 * self.roll();
        self.flight = Some(Flight {
            frame: 0,
            vel: Vec2::splat(START) + jolt,
            goal: self.at + Vec2::new(haste, 1.0) * START * 0.8,
            gap: Vec2::ZERO,
            pull: 0.56 + 0.6 * self.roll(),
            haste,
            squawk: self.roll() * self.roll() * 3.6,
            flap: self.roll() * self.roll() * 0.3,
        });
        self.clock = 0.0;
    }

    fn peck(&mut self, dt: f32) -> Rect {
        const FRAME: f32 = 0.15;
        const FRAMES: f32 = 4.0;
        self.clock += dt;
        if self.clock >= FRAME * FRAMES {
            self.clock = -pause(self.roll());
        }
        gull_cell((self.clock.max(0.0) / FRAME) as usize, 0)
    }

    /// `JungleSeagull.Update`.
    fn fly(&mut self, dt: f32) {
        const FRAME: f32 = 0.0334;
        const DRAG: f32 = 2.2;
        const GRAVITY: f32 = 280.0;
        let rolls = [(); 6].map(|()| self.roll());
        let Some(flight) = &mut self.flight else {
            return;
        };
        self.clock += dt;
        if self.clock >= FRAME {
            self.clock -= FRAME;
            flight.frame += 1;
            // One beat of the wings.
            if flight.frame % 8 == 4 {
                flight.goal.x += (15.0 + 4.0 * rolls[0]) * flight.haste;
                flight.goal.y += 10.0 + 7.0 * rolls[1];
                if rolls[2] < 0.3 {
                    flight.pull = 3.0 + 1.2 * rolls[3];
                    let jolt = Vec2::new(rolls[4], rolls[5]) * 32.0 - 16.0;
                    flight.vel = flight.vel * 0.93 + jolt;
                }
                flight.vel += flight.gap * flight.pull + Vec2::new(0.0, 120.0);
            }
        }
        flight.vel.y -= GRAVITY * dt;
        flight.gap = flight.goal - self.at;
        flight.vel *= 1.0 - DRAG * dt;
        self.at += flight.vel * dt;
    }
}

/// Something loud (`Map.DisturbWildLife`).
#[derive(Default)]
pub struct Noise {
    pub at: Vec2,
    pub range: f32,
    pub is_blast: bool,
    /// A shot of an enemy.
    pub is_hostile: bool,
    /// Not a shot or a blast: the eggs do not hear it.
    pub is_cry: bool,
}

/// The shots and the blasts since the last frame.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Noises<'w, 's> {
    heard: Local<
        's,
        (
            MessageCursor<Explosion>,
            MessageCursor<AcidExplosion>,
            MessageCursor<Whisper>,
        ),
    >,
    acid: Option<Res<'w, Messages<AcidExplosion>>>,
    shots: Query<
        'w,
        's,
        (
            &'static Transform,
            Has<EnemyBullet>,
            Option<&'static StrikeBox>,
        ),
        Or<(Added<Bullet>, Added<EnemyBullet>)>,
    >,
}

impl Noises<'_, '_> {
    pub fn listen(&mut self, fb: &PlayerFeedback) -> Vec<Noise> {
        let shots = self.shots.iter();
        let loud = shots.filter(|shot| !shot.2.is_some_and(StrikeBox::is_quiet));
        let shots = loud.map(|(tf, is_enemy, _)| Noise {
            at: tf.translation.truncate(),
            range: if is_enemy { 40.0 } else { 80.0 },
            is_hostile: is_enemy,
            ..default()
        });
        let mut noises: Vec<Noise> = shots.collect();
        let blast = |blast: &Explosion| Noise {
            at: blast.pos,
            range: 120.0,
            is_blast: true,
            ..default()
        };
        let (plain, acid, cries) = &mut *self.heard;
        if let Some(booms) = fb.booms.as_deref() {
            noises.extend(plain.read(booms).map(blast));
        }
        if let Some(booms) = self.acid.as_deref() {
            noises.extend(acid.read(booms).map(|acid| blast(&acid.blast)));
        }
        if let Some(whispers) = fb.whispers.as_deref() {
            noises.extend(cries.read(whispers).filter_map(|whisper| match *whisper {
                Whisper::Cry { at, range } => Some(Noise {
                    at,
                    range,
                    is_cry: true,
                    ..default()
                }),
                _ => None,
            }));
        }
        noises
    }
}

/// `Map.DisturbWildLife` and `Map.HurtWildLife`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly_gulls(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut noises: Noises,
    in_air: Query<(&Transform, Has<StrikeBox>), Or<(With<Bullet>, With<EnemyBullet>)>>,
    crosses: Query<&Cross>,
    trucks: Query<&HeroTruck>,
    sirens: Query<&AlarmWave, Added<AlarmWave>>,
    mut gulls: Query<
        (Entity, &mut Gull, &mut Transform, &mut Sprite),
        (Without<Bullet>, Without<EnemyBullet>),
    >,
) {
    /// `yHearingRangeM`.
    const HEARS: Vec2 = Vec2::new(1.0, 3.0);
    /// Up there it is gone.
    const AWAY: f32 = 2000.0;

    let Some(dt) = enemy_step(&fb, &time).filter(|_| !gulls.is_empty()) else {
        return;
    };
    let falling = crosses.iter().filter(|cross| cross.shakes.is_some());
    let falling = falling.map(|cross| Noise {
        at: cross.at,
        range: 60.0,
        ..default()
    });
    let mut noises = noises.listen(&fb);
    noises.extend(falling);
    // `HeroTransport.EnteringLevel`.
    let driving = trucks.iter().filter(|truck| truck.is_driving);
    noises.extend(driving.map(|truck| Noise {
        at: truck.feet + Vec2::new(16.0, 0.0),
        range: 120.0,
        ..default()
    }));
    // `AlarmSystem.Update`.
    noises.extend(sirens.iter().map(|wave| Noise {
        at: wave.at,
        range: 200.0,
        ..default()
    }));
    for (entity, mut gull, mut tf, mut sprite) in &mut gulls {
        let at = gull.at;
        let hears = |noise: &Noise| (at - noise.at).abs().cmple(HEARS * noise.range).all();
        if gull.flight.is_none() && noises.iter().any(hears) {
            gull.take_off();
            tf.translation.z = Z_GULL_IN_AIR + at.x.rem_euclid(100.0) * 1e-3;
        } else if gull.flight.is_none() {
            let cell = gull.peck(dt);
            if sprite.rect != Some(cell) {
                sprite.rect = Some(cell);
            }
            continue;
        }
        let is_struck = in_air.iter().any(|(shot, is_blade)| {
            let reach = if is_blade { 12.0 } else { 4.0 };
            let gap = (shot.translation.truncate() - at).abs();
            gap.cmple(HEARS * reach).all()
        });
        gull.fly(dt);
        let at = gull.at;
        let Some(flight) = &mut gull.flight else {
            continue;
        };
        if is_struck {
            emit_sfx(&mut fb.sfx, Sfx::GullSquawk);
            for (color, spread, force, lift, count) in [
                (Color::srgb_u8(183, 13, 35), 3.0, 100.0, 20.0, 20),
                (Color::WHITE, 2.0, 50.0, 30.0, 10),
            ] {
                let vel = Vec2::new(0.0, lift);
                let bits = VfxEvent::Dots {
                    color,
                    pos: at,
                    spread: Vec2::splat(spread),
                    force,
                    vel,
                    count,
                };
                emit_vfx(&mut fb.vfx, bits);
            }
        }
        if is_struck || flight.goal.y > AWAY {
            commands.entity(entity).try_despawn();
            continue;
        }
        let sounds = [
            (&mut flight.squawk, Sfx::GullSquawk),
            (&mut flight.flap, Sfx::GullFlap),
        ];
        for (delay, sound) in sounds {
            if *delay > 0.0 {
                *delay -= dt;
                if *delay <= 0.0 {
                    emit_sfx(&mut fb.sfx, sound);
                }
            }
        }
        sprite.rect = Some(gull_cell(flight.frame % 8, 1));
        sprite.flip_x = false;
        tf.translation = at.round().extend(tf.translation.z);
    }
}
