//! What burns and smokes in the burning jungle and in Hell: `EmberSpawner`,
//! `FireSpawner`, and the torches of bones.

use std::f32::consts::PI;

use bevy::prelude::*;

use crate::assets::decor_prefabs::{HELICOPTER_WRECK, WRECK_SMOKE};
use crate::audio::{Sfx, emit_sfx};
use crate::block_fires::Ignition;
use crate::blood_pool::{Fluid, fill_pit};
use crate::blows::{Blows, Shell};
use crate::cross::raise_cross;
use crate::decor::layer;
use crate::doodads::{
    Blaze, DoodadSprites, EnemyBullet, EnemyClock, HeroPlace, Mook, MookKind, Z_DOODAD, feet_of,
    frame_rect, unit_in_reach,
};
use crate::flame_worm::strike_hero;
use crate::hanging::{cell_of, chance};
use crate::heat_haze::HAZE_PREFABS;
use crate::level::BiomeTheme;
use crate::maggots::place_maggot;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Bullet, EnemyExplosion, Player, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

/// Behind the ground and before the doodads of its background; a new puff lies
/// on the older ones.
const Z_SMOKE: f32 = -164.9;
/// Before the flame of a torch and behind the units.
const Z_SPARK: f32 = -99.9;
/// Before the whole world.
const Z_EMBER: f32 = -76.9;
/// As many motes have a depth of their own.
const LAYERS: u32 = 4000;
const SMOKE_STEP: f32 = 1e-3;

#[derive(Clone, Copy, PartialEq)]
enum Fire {
    /// `EmberSpawner` with `xRange` and `frequency`.
    Embers { half: f32, pause: f32 },
    /// `FireSpawner.hellSmoke` with `frequency`, `smokeWobbleRate` and
    /// `smokeWobbleXI`.
    Smoke {
        pause: f32,
        wobble: [f32; 2],
        z: f32,
    },
    /// `FireSpawner.fire` with `range` and `frequency`, with or without `sparks`.
    Flame { half: f32, pause: f32, sparks: bool },
}

/// Of the torches.
fn torch_fire(sparks: bool) -> Fire {
    Fire::Flame {
        half: 1.0,
        pause: 0.1,
        sparks,
    }
}

impl Fire {
    /// The time between two particles.
    fn pause(self) -> f32 {
        match self {
            Self::Embers { pause, .. } | Self::Smoke { pause, .. } | Self::Flame { pause, .. } => {
                pause
            }
        }
    }

    /// How far outside of the screen it still burns.
    fn margin(self) -> Vec2 {
        match self {
            Self::Embers { half, .. } => Vec2::new(half + 48.0, 60.0),
            Self::Smoke { .. } => Vec2::new(250.0, 200.0),
            Self::Flame { .. } => Vec2::new(24.0, 36.0),
        }
    }
}

#[derive(Component)]
pub struct Emitter {
    fire: Fire,
    /// Seen from the transform.
    at: Vec2,
    /// The block that carries the smoke away with it.
    block: Option<(i32, i32)>,
    time: f32,
    due: f32,
}

impl Emitter {
    fn new(fire: Fire, at: Vec2) -> Self {
        Self {
            fire,
            at,
            block: None,
            time: 0.0,
            due: 0.0,
        }
    }

    /// `FireSpawner` on `Brazier` (`hangingDoodads[1]` in Hell): `range = 4`,
    /// `frequency = 0.04`, `fire = true`, `sparks = true`, `y = -4.6 + 9.0 = 4.4`.
    pub fn brazier_flame() -> Self {
        Self::new(
            Fire::Flame {
                half: 4.0,
                pause: 0.04,
                sparks: true,
            },
            Vec2::new(0.0, 4.4),
        )
    }
}

/// A particle: a square of one colour, or a puff with a sheet of its life.
#[derive(Component)]
pub struct Mote {
    vel: Vec2,
    /// The vertical acceleration, `damping` and `randomMotion` in a second.
    lift: f32,
    drag: f32,
    jitter: f32,
    age: f32,
    life: f32,
    /// It ends in the ground.
    lands: bool,
    /// So many of its frames lie side by side in its square sheet.
    frames: usize,
}

/// `CreateSparkParticles`: from yellow to red.
fn spark(red: f32, size: f32) -> Sprite {
    let color = Color::srgb(1.0, 1.0 - red, 0.3 * (1.0 - red));
    Sprite::from_color(color, Vec2::splat(size))
}

/// `sparkParticleFire`.
fn ember(vel: Vec2, life: f32) -> Mote {
    Mote {
        vel,
        lift: 40.0,
        drag: 0.4,
        jitter: 100.0,
        age: 0.0,
        life: 1.0 + life,
        lands: false,
        frames: 0,
    }
}

/// `BoneTorch1`.
#[derive(Component)]
pub struct Torch {
    /// The block under it.
    floor: Option<(i32, i32)>,
    /// `DoodadPiece`: the speed of its fall.
    fall: Option<f32>,
}

/// `JigglyBit` of `BoneTorch5`.
#[derive(Component)]
pub struct Lantern {
    /// `jiggleTimer` and `lerp`.
    phase: f32,
    swing: f32,
    /// Time since the last push.
    rest: f32,
}

/// The place of a part in the chain of a lantern.
#[derive(Component)]
pub struct Link(f32);

const TORCH: Rect = Rect {
    min: Vec2::new(35.0, 0.0),
    max: Vec2::new(51.0, 32.0),
};
/// `BoneTorch3` (`hellDecorations[17]`): `lowerLeftPixel = (64, 32)` wraps to `0` on the `64×64` sheet.
const TORCH_3: Rect = Rect {
    min: Vec2::new(0.0, 0.0),
    max: Vec2::new(16.0, 32.0),
};
/// The bottom of its picture and of the piece that falls.
const TORCH_FOOT: f32 = -10.0;
const TORCH_FALL_FOOT: f32 = -17.0;
/// The sheet repeats after 64 px.
const LINK: Rect = Rect {
    min: Vec2::new(22.0, 42.0),
    max: Vec2::new(25.0, 46.0),
};
const LAMP: Rect = Rect {
    min: Vec2::new(19.0, 47.0),
    max: Vec2::new(28.0, 57.0),
};
/// The bottoms of the links and of the lamp.
const LINKS: [f32; 4] = [5.9, 1.9, -2.1, -6.1];
const LAMP_FOOT: f32 = -14.97;
/// `Doodad.width` and `height` of the lantern, and its middle.
const LANTERN_HALF: Vec2 = Vec2::new(8.0, 20.0);
const LANTERN_MIDDLE: Vec2 = Vec2::new(0.0, 1.5);

/// `Wall Mannacle` (`hellDecorations[10]`): mount, 5 alternating chain links, and cuff
/// from `Torture Devices` (`sprites.torture_devices`).
const MANACLE_MOUNT: Rect = Rect {
    min: Vec2::new(63.0, 53.0),
    max: Vec2::new(68.0, 60.0),
};
const MANACLE_LINK_A: Rect = Rect {
    min: Vec2::new(43.0, 73.0),
    max: Vec2::new(46.0, 76.0),
};
const MANACLE_LINK_B: Rect = Rect {
    min: Vec2::new(43.0, 69.0),
    max: Vec2::new(46.0, 72.0),
};
const MANACLE_CUFF: Rect = Rect {
    min: Vec2::new(48.0, 54.0),
    max: Vec2::new(53.0, 59.0),
};
const MANACLE_PARTS: [(Rect, f32, f32); 7] = [
    (MANACLE_MOUNT, 0.0, 0.0),
    (MANACLE_LINK_A, -3.9, 1.0),
    (MANACLE_LINK_B, -5.9, 2.0),
    (MANACLE_LINK_A, -7.9, 3.0),
    (MANACLE_LINK_B, -9.9, 4.0),
    (MANACLE_LINK_A, -11.9, 5.0),
    (MANACLE_CUFF, -14.9, 6.0),
];

type NoShot = (Without<Bullet>, Without<EnemyBullet>, Without<Player>);

/// Everything that `ThemeHolder.hellDecorations` places: the air of Hell, its
/// torches and lanterns, and the maggots, pools and crosses of other modules.
pub fn place_decoration(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    theme: BiomeTheme,
    variation: i32,
    pos: Vec2,
) {
    match (theme, variation) {
        (BiomeTheme::Hell, 0) => {
            // `Fly Buzz Doodad` (`hellDecorations[0]`): 18 buzzing flies (`RealisticFlySimulatorClass`).
            for i in 0..18 {
                let fly = crate::corpse_cages::Fly::around(pos, pos.x + pos.y + i as f32 * 0.37);
                let look = fly.look(Z_DOODAD + 0.4 + i as f32 * 1e-4);
                commands.spawn((fly, look));
            }
            return;
        }
        (BiomeTheme::Hell, 1 | 2) => return place_maggot(commands, sprites, pos, variation == 2),
        (BiomeTheme::Hell, 4 | 5) => return fill_pit(commands, sprites, pos, Fluid::Blood),
        (BiomeTheme::Desert, 29) => return fill_pit(commands, sprites, pos, Fluid::Water),
        (BiomeTheme::Hell, 6) => return raise_cross(commands, sprites, pos),
        _ => {}
    }
    // The array of Hell ends with that of the burning jungle.
    let common = match theme {
        BiomeTheme::BurningJungle => variation,
        BiomeTheme::Hell => variation - 20,
        _ => return,
    };
    let embers = |half, pause| Emitter::new(Fire::Embers { half, pause }, Vec2::ZERO);
    let emitter = match common {
        0..=3 => {
            commands.spawn((
                HAZE_PREFABS[common as usize],
                Transform::from_translation(pos.extend(0.0)),
            ));
            return;
        }
        4 => embers(64.0, 0.1),
        5 => embers(16.0, 0.3),
        6 => {
            let cell = (cell_of(pos.x), cell_of(pos.y));
            let smoke = Fire::Smoke {
                pause: 0.025,
                wobble: [2.3, 3.5],
                z: Z_SMOKE,
            };
            Emitter {
                block: grid.is_solid(cell.0, cell.1).then_some(cell),
                ..Emitter::new(smoke, Vec2::splat(4.0))
            }
        }
        _ if theme == BiomeTheme::Hell => {
            place_torch(commands, sprites, grid, variation, pos);
            return;
        }
        _ => return,
    };
    commands.spawn((emitter, Transform::from_translation(pos.extend(0.0))));
}

fn place_torch(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    variation: i32,
    pos: Vec2,
) {
    let part = |rect: Rect, foot: f32| {
        let sprite = Sprite {
            image: sprites.bone_torches.clone(),
            rect: Some(rect),
            custom_size: Some(rect.size()),
            ..default()
        };
        (sprite, foot + rect.height() * 0.5)
    };
    // Of its own for every torch in the level.
    let z = Z_DOODAD - 0.5 + pos.x.rem_euclid(4096.0) * 1e-5;
    match variation {
        10 => {
            let lantern = Lantern {
                phase: 1.0,
                swing: 1.0,
                rest: 0.0,
            };
            commands
                .spawn((
                    lantern,
                    Transform::from_translation(pos.extend(z)),
                    Visibility::default(),
                ))
                .with_children(|chain| {
                    for (i, (rect, y, weight)) in MANACLE_PARTS.into_iter().enumerate() {
                        let sprite = Sprite {
                            image: sprites.torture_devices.clone(),
                            rect: Some(rect),
                            custom_size: Some(rect.size()),
                            ..default()
                        };
                        let place = Transform::from_xyz(0.0, y, i as f32 * 1e-6);
                        if weight > 0.0 {
                            chain.spawn((Link(weight), sprite, place));
                        } else {
                            chain.spawn((sprite, place));
                        }
                    }
                });
        }
        14 | 17 => {
            let col = cell_of(pos.x);
            let row = cell_of(pos.y);
            let floor = (row - 3..=row).rev().find(|&row| grid.is_solid(col, row));
            let (rect, fire_at) = if variation == 17 {
                (TORCH_3, Vec2::new(0.45, 15.45))
            } else {
                (TORCH, Vec2::new(0.55, 15.7))
            };
            let (sprite, y) = part(rect, TORCH_FOOT);
            commands.spawn((
                Torch {
                    floor: floor.map(|row| (col, row)),
                    fall: None,
                },
                sprite,
                Transform::from_xyz(pos.x, pos.y + y, z),
                Emitter::new(torch_fire(true), Vec2::new(fire_at.x, fire_at.y - y)),
            ));
        }
        18 => {
            let lantern = Lantern {
                phase: 1.0,
                swing: 1.0,
                rest: 0.0,
            };
            let parts = LINKS.map(|foot| part(LINK, foot)).into_iter();
            let parts = parts.chain([part(LAMP, LAMP_FOOT)]).enumerate();
            commands
                .spawn((
                    lantern,
                    Emitter::new(torch_fire(true), Vec2::new(0.0, -3.27)),
                    Transform::from_translation(pos.extend(z)),
                    Visibility::default(),
                ))
                .with_children(|chain| {
                    for (i, (sprite, y)) in parts {
                        let i = i as f32;
                        let place = Transform::from_xyz(0.0, y, i * 1e-6);
                        chain.spawn((Link(i + 1.0), sprite, place));
                    }
                });
        }
        _ => {}
    }
}

/// The three `Smoke` of `Crashed Helicopter Doodad` and its own flame, which is in
/// the middle of the `picture`. They fall with the wreck.
pub fn burn_wreck(commands: &mut Commands, wreck: Entity, picture: Vec2) {
    let flame = Fire::Flame {
        half: 20.0,
        pause: 0.04,
        sparks: true,
    };
    let mut wreck = commands.entity(wreck);
    wreck.insert(Emitter::new(flame, Vec2::ZERO));
    for &(at, pause, depth) in WRECK_SMOKE {
        let is_behind = depth > HELICOPTER_WRECK.depth;
        let smoke = Fire::Smoke {
            pause,
            wobble: [1.0, 5.0],
            z: if is_behind {
                layer(depth) - LAYERS as f32 * SMOKE_STEP
            } else {
                Z_SMOKE
            },
        };
        let emitter = Emitter::new(smoke, Vec2::from(at) - picture);
        wreck.with_child((emitter, Transform::default()));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_emitters(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut emitters: Query<(Entity, &mut Emitter, &Transform, Option<&ChildOf>)>,
    carriers: Query<&Transform>,
    mut rng: Local<u32>,
    mut layer: Local<u32>,
) {
    let (Ok(camera), Some(sprites)) = (cameras.single(), sprites) else {
        return;
    };
    let dt = clock.step(&time);
    let mut roll = || next_unit(&mut rng);
    for (entity, mut emitter, tf, carrier) in &mut emitters {
        if emitter.block.is_some_and(|(x, y)| !grid.is_solid(x, y)) {
            commands.entity(entity).try_despawn();
            continue;
        }
        let carrier = carrier.and_then(|carrier| carriers.get(carrier.parent()).ok());
        let carrier = carrier.map_or(Vec3::ZERO, |tf| tf.translation);
        let at = (carrier + tf.translation).truncate() + emitter.at;
        let away = (at - camera.translation.truncate()).abs();
        if !away.cmple(view_half(camera) + emitter.fire.margin()).all() {
            continue;
        }
        emitter.time += dt;
        emitter.due += dt;
        while emitter.due >= emitter.fire.pause() {
            emitter.due -= emitter.fire.pause();
            let aside = Vec2::new(roll(), roll()) * 2.0 - 1.0;
            let push = Vec2::from_angle(roll() * PI * 2.0) * roll().sqrt();
            let (sprite, at, z, mote) = match emitter.fire {
                Fire::Embers { half, .. } => (
                    spark(0.6 * roll(), 1.0),
                    at + aside * Vec2::new(half, 4.0),
                    Z_EMBER,
                    ember(Vec2::splat(30.0) + push * 5.0, roll()),
                ),
                Fire::Smoke { wobble, z, .. } => {
                    // `smokeXI`, `smokeYI` and `baseLifetime`.
                    let rate = wobble[0] * (0.85 + 0.3 * chance(at.x + at.y));
                    let side = 15.0 + wobble[1] * (emitter.time * rate).sin();
                    let puff = Sprite {
                        image: sprites.hell_smoke.clone(),
                        rect: Some(frame_rect(0, 0, 16.0)),
                        color: Color::srgb_u8(255, 148, 133),
                        ..default()
                    };
                    let mote = Mote {
                        vel: Vec2::new(side, 20.0) + push * 2.0,
                        lift: 5.0,
                        drag: 0.051,
                        jitter: 0.0,
                        age: 0.0,
                        life: (0.35 + 0.2 * roll()) * (14.0 + 3.0 * roll()),
                        lands: false,
                        frames: 8,
                    };
                    (puff, at + aside * 6.0, z, mote)
                }
                Fire::Flame { half, sparks, .. } => {
                    let pos = at + aside * half;
                    emit_vfx(&mut vfx, VfxEvent::BackFlame { pos });
                    if !sparks {
                        continue;
                    }
                    let mote = Mote {
                        vel: push * half,
                        lift: -250.0,
                        drag: 1.0,
                        jitter: 1200.0,
                        age: 0.0,
                        life: 0.25 + 0.25 * roll(),
                        lands: true,
                        frames: 0,
                    };
                    let red = (0.4 + 0.3 * roll()) * roll();
                    let size = 1.0 + 0.5 * roll();
                    (spark(red, size), at + push * half, Z_SPARK, mote)
                }
            };
            let is_smoke = matches!(emitter.fire, Fire::Smoke { .. });
            let step = if is_smoke { SMOKE_STEP } else { 1e-4 };
            let z = z + *layer as f32 * step;
            *layer = (*layer + 1) % LAYERS;
            commands.spawn((mote, sprite, Transform::from_translation(at.extend(z))));
        }
    }
}

/// `Helicopter.Update` of a falling one: `CreateBlackPlumeParticle` over it and
/// `CreateFireSparks`, two of each.
pub fn smoulder(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    at: Vec2,
    rng: &mut u32,
    order: &mut u32,
) {
    let mut roll = || next_unit(rng);
    let mut puffs = vec![];
    for left in [-5.0, 1.0] {
        let push = Vec2::from_angle(roll() * PI * 2.0) * roll().sqrt();
        let puff = Sprite {
            image: sprites.black_smoke[usize::from(roll() < 0.5)].clone(),
            rect: Some(frame_rect(0, 0, 16.0)),
            ..default()
        };
        let mote = Mote {
            vel: Vec2::Y * 45.0 + push * 16.0,
            lift: 15.0,
            drag: 0.1,
            jitter: 0.0,
            age: 0.0,
            life: (0.35 + 0.2 * roll()) * 1.5,
            lands: false,
            frames: 4,
        };
        let place = at + Vec2::new(left + 8.0 * roll(), 24.0);
        puffs.push((mote, puff, place, layer(0.0)));
    }
    for left in [-5.0, -1.0] {
        let push = Vec2::from_angle(roll() * PI * 2.0) * roll().sqrt();
        let mote = ember(Vec2::Y * 15.0 + push * 7.0, roll());
        let place = at + Vec2::X * (left + 10.0 * roll()) + push * 10.0;
        puffs.push((mote, spark(0.65 * roll(), 1.0), place, layer(1.0)));
    }
    for (mote, sprite, at, z) in puffs {
        let place = at.extend(z + *order as f32 * 1e-4);
        *order = (*order + 1) % 1000;
        commands.spawn((mote, sprite, Transform::from_translation(place)));
    }
}

pub fn drift_motes(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    grid: Res<TerrainGrid>,
    mut motes: Query<(Entity, &mut Mote, &mut Transform, &mut Sprite)>,
    mut rng: Local<u32>,
) {
    let dt = clock.step(&time);
    for (entity, mut mote, mut tf, mut sprite) in &mut motes {
        mote.age += dt;
        let way = Vec2::new(next_unit(&mut rng), next_unit(&mut rng)) * 2.0 - 1.0;
        let push = Vec2::new(0.0, mote.lift) + way * mote.jitter;
        mote.vel += push * dt;
        let kept = 1.0 - mote.drag * dt;
        mote.vel *= kept;
        tf.translation += (mote.vel * dt).extend(0.0);
        let cell = (cell_of(tf.translation.x), cell_of(tf.translation.y));
        if mote.age >= mote.life || (mote.lands && grid.is_solid(cell.0, cell.1)) {
            commands.entity(entity).try_despawn();
        } else if mote.frames > 0 {
            let side = mote.frames;
            let frame = (mote.age / mote.life * (side * side) as f32) as usize;
            sprite.rect = Some(frame_rect(frame % side, frame / side, 16.0));
        }
    }
}

/// A shot breaks a torch at once; without its floor it breaks where it falls
/// down. Both set the ground and those near it alight (`DoodadPieceFirey.Death`).
pub fn break_torches(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut blows: Blows,
    hero: HeroPlace,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut torches: Query<(Entity, &mut Torch, &mut Emitter, &mut Transform), NoShot>,
) {
    /// `DoodadPiece`: the gravity and half of `size`.
    const GRAVITY: f32 = 900.0;
    const PIECE: f32 = 1.5;
    let standing = torches.iter().filter(|(_, torch, ..)| torch.fall.is_none());
    let (standing, shells): (Vec<Entity>, Vec<Shell>) = standing
        .map(|(entity, _, _, tf)| {
            let shell = Shell {
                center: tf.translation.truncate(),
                half: TORCH.size() * 0.5,
                round: 0.0,
            };
            (entity, shell)
        })
        .unzip();
    let struck = blows.through(&shells, 0.0);
    let struck: Vec<Entity> = struck.iter().map(|blow| standing[blow.index]).collect();
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (entity, mut torch, mut emitter, mut tf) in &mut torches {
        let half = TORCH.height() * 0.5;
        let sink = TORCH_FALL_FOOT - TORCH_FOOT;
        let mut foot = tf.translation.y - half;
        let mut breaks = struck.contains(&entity);
        if breaks {
            foot += sink;
        } else if let Some(speed) = &mut torch.fall {
            *speed += GRAVITY * dt;
            foot -= *speed * dt;
            let (col, row) = (cell_of(tf.translation.x), cell_of(foot - PIECE));
            if grid.is_solid(col, row) {
                foot = row as f32 * TILE + TILE * 0.5 + PIECE;
                breaks = true;
            }
        } else if torch.floor.is_some_and(|(x, y)| !grid.is_solid(x, y)) {
            torch.fall = Some(0.0);
            emitter.fire = torch_fire(false);
            emitter.at = Vec2::new(0.0, 9.0 - half);
            foot += sink;
        }
        tf.translation.y = foot + half;
        if !breaks && foot > -64.0 {
            continue;
        }
        blows.commands.entity(entity).try_despawn();
        if breaks {
            let pos = Vec2::new(tf.translation.x, foot);
            let fb = &mut blows.fb;
            emit_sfx(&mut fb.sfx, Sfx::TurretBreak);
            emit_vfx(&mut fb.vfx, VfxEvent::Scrap { pos });
            // `paperBit`.
            let paper = VfxEvent::Dots {
                color: Color::srgb(0.657, 0.657, 0.657),
                pos,
                spread: Vec2::splat(3.0),
                force: 80.0,
                vel: Vec2::new(0.0, 56.0),
                count: 28,
            };
            emit_vfx(&mut fb.vfx, paper);
            blows.commands.spawn(Ignition::Rays(24.0).at(pos));
            // `HitLivingUnits`, which does not spare the hero.
            blows.commands.spawn(Blaze::new(12.0, 3).at(pos));
            let size = MookKind::Regular.unit_size();
            for feet in hero.all_feet() {
                if unit_in_reach(pos, Vec2::splat(12.0), feet, size) {
                    strike_hero(&mut enemy_booms, feet, 3);
                }
            }
        }
    }
}

/// `JigglyBit.RunJiggle`, and `WavyGrassEffector` of those who pass.
#[allow(clippy::type_complexity)]
pub fn sway_lanterns(
    time: Res<Time>,
    mut blows: Blows,
    heroes: Query<(&Player, &Transform), Without<Link>>,
    mooks: Query<(&Mook, &Transform), Without<Link>>,
    mut lanterns: Query<(&mut Lantern, &Transform, &Children), Without<Link>>,
    mut links: Query<(&Link, &mut Transform), NoShot>,
) {
    /// `startFrequency`, `startAmplitude` and `damping`.
    const PACE: f32 = 7.0;
    const WIDTH: f32 = 0.2;
    const DAMPING: f32 = 0.5;
    const PUSH_TIME: f32 = 0.4;
    let shells: Vec<Shell> = lanterns
        .iter()
        .map(|(_, tf, _)| Shell {
            center: tf.translation.truncate() + LANTERN_MIDDLE,
            half: LANTERN_HALF,
            round: 0.0,
        })
        .collect();
    let struck = blows.through(&shells, 0.0);
    let heroes = heroes.iter().map(|(hero, tf)| (hero.vel, tf));
    let mooks = mooks.iter().map(|(mook, tf)| (mook.vel, tf));
    let passers: Vec<Vec2> = heroes
        .chain(mooks)
        .filter(|(vel, _)| vel.x.abs() > 10.0 || vel.y.abs() > 5.0)
        .map(|(_, tf)| feet_of(tf, SPRITE_OFFSET_Y))
        .collect();
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (i, (mut lantern, tf, children)) in lanterns.iter_mut().enumerate() {
        let middle = tf.translation.truncate() + LANTERN_MIDDLE;
        let passer = passers.iter().find(|feet| {
            let gap = **feet - middle;
            gap.x.abs() <= LANTERN_HALF.x
                && (-LANTERN_HALF.y - 16.0..=LANTERN_HALF.y).contains(&gap.y)
        });
        let is_struck = struck.iter().any(|blow| blow.index == i);
        let push = passer.map(|feet| middle.x - feet.x);
        let push = push.or(is_struck.then_some(1.0));
        lantern.rest += dt;
        if let Some(push) = push.filter(|_| lantern.rest > PUSH_TIME) {
            lantern.rest = 0.0;
            lantern.phase = if push > 0.0 { 0.0 } else { PI };
            lantern.swing = (lantern.swing + push.abs() + 0.3).min(1.0);
        }
        lantern.phase += PACE * dt;
        lantern.swing = (lantern.swing - DAMPING * dt).max(0.0);
        let side = lantern.phase.sin() * WIDTH * lantern.swing;
        for &part in children {
            if let Ok((link, mut tf)) = links.get_mut(part) {
                tf.translation.x = side * link.0;
            }
        }
    }
}
