//! Dogs (`MookDog`, `HellDog`, `DogAI`): they care for corpses more than for
//! heroes. Over a finished corpse a dog of Hell gives birth, and an ordinary dog
//! grows into a mega dog, who eats no more.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, Dropped, EnemyClock, Mook, MookCorpse, MookExtra, MookKind, Z_ENEMY,
    drop_another, feet_of, frame_rect, settle, spawn_mook_entity, unit_in_reach, wall_ahead,
};
use crate::doors::HALF_WIDTH;
use crate::hanging::{Strung, cell_of, chance, is_frozen};
use crate::parallax::TILE;
use crate::player::bros::macbrover::SachelPackSticky;
use crate::player::{Grenade, SPRITE_OFFSET_Y, raycast_solid_terrain};
use crate::scenes::Acting;
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::undead::Undead;
use crate::vfx::{VfxEvent, emit_vfx};

/// `Map.RegisterFetchObject`: how far a grenade calls the dogs.
const CALLS: Vec2 = Vec2::new(112.0, 48.0);
/// `Map.CheckForCorpse`.
const NOSE: Vec2 = Vec2::new(128.0, 15.0);
/// The jump force of 160 is enough for the original, whose units step up onto
/// an edge that they almost reach.
pub(crate) const HOP: f32 = 200.0;
const LABOUR_TIME: f32 = 0.077;
const BITE_REACH: Vec2 = Vec2::splat(8.0);
/// `Map.GetUnitCountInRange` before a birth.
const CROWD_REACH: Vec2 = Vec2::new(36.0, 24.0);
const CROWD: usize = 10;
const LITTER: u32 = 4;
/// `GrowFromEgg`.
const LITTER_FROM_EGG: u32 = 2;
/// The speeds of the last egg, the one before it, and so on.
const EGG_SPEEDS: [f32; 4] = [-75.0, 75.0, -150.0, 150.0];
const EGG_GRAVITY: f32 = 1100.0;
const EGG_LIFE: f32 = 4.0;
const EGG_HALF: Vec2 = Vec2::splat(2.0);
const DRIP_TIME: f32 = 0.05;
const GROW_FRAME_TIME: f32 = 0.0667;
const GROW_FRAMES: usize = 9;
const CHEST_FRAMES: usize = 8;
/// `AddAction(EnemyActionType.Wait, 1f)`.
const GROW_TIME: f32 = 1.0;
const HOWL_FRAME_TIME: f32 = 0.077;

/// How a dog eats.
struct Manners {
    /// `specialAfterEatingTime`.
    meal_time: f32,
    frame_time: f32,
    /// The first cell of the chewing frames, their count, and the one that bites.
    cell: (usize, usize),
    frames: usize,
    bites_in: usize,
    /// `corpseEatingSatisfactionCount`.
    bites: u32,
    sound: Sfx,
}

impl Manners {
    fn of(kind: MookKind) -> Self {
        if kind == MookKind::HellDog {
            Self {
                meal_time: 10.0,
                frame_time: 0.07774,
                cell: (15, 1),
                frames: 5,
                bites_in: 3,
                bites: 6,
                sound: Sfx::HellDogMunch,
            }
        } else {
            Self {
                meal_time: 3.0,
                frame_time: 0.1334,
                cell: (28, 0),
                frames: 2,
                bites_in: 1,
                bites: 16,
                sound: Sfx::DogMunch,
            }
        }
    }
}

/// A dog who looks for corpses (`DogWillCheckForCorpses`).
#[derive(Component)]
pub struct CorpseEater {
    /// `babiesToMake`: the eggs of the only birth.
    pub litter: u32,
    /// `babiesLeftToSpit` after the start of the birth.
    eggs: Option<u32>,
    bites: u32,
    /// The corpse he has smelt.
    prey: Option<Entity>,
}

impl CorpseEater {
    fn new(litter: u32) -> Self {
        Self {
            litter,
            eggs: None,
            bites: 0,
            prey: None,
        }
    }
}

impl Default for CorpseEater {
    fn default() -> Self {
        Self::new(LITTER)
    }
}

/// He eats or gives birth (`EnemyActionType.UseSpecial`).
#[derive(Component)]
pub struct Feast {
    left: f32,
    frame: usize,
    time: f32,
}

/// He grows out of an egg (`growingFrames`), or howls as a new mega dog
/// (`isHowling`). An [`MookKind::AlienXenomorph`] grows out of a chest.
#[derive(Component)]
pub struct Growing {
    age: f32,
    end: f32,
}

impl Growing {
    pub fn up() -> Self {
        Self {
            age: 0.0,
            end: GROW_TIME,
        }
    }
}

/// An egg in flight.
#[derive(Component)]
pub struct HellDogEgg {
    pub vel: Vec2,
    life: f32,
    drip: f32,
}

impl HellDogEgg {
    pub fn new(vel: Vec2) -> Self {
        Self {
            vel,
            life: EGG_LIFE,
            drip: 0.0,
        }
    }
}

/// `DogAI.FetchObject`: he runs to and fro where a grenade lies.
#[derive(Component)]
pub struct Fetch {
    what: Entity,
    /// The end of his way. None: he thinks where to go.
    to: Option<f32>,
}

fn is_upset(mook: &Mook, ex: &MookExtra) -> bool {
    mook.stun > 0.0 || ex.panic > 0.0 || ex.burning > 0.0 || ex.dance > 0.0
}

/// `DogAI.CheckForCorpse`, `FetchObject`, and `DoAttractedThink`: shows
/// [`crate::doodads::update_mooks`] the way to a grenade or to the nearest corpse,
/// and starts the meal there.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn lead_dogs(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut dogs: Query<
        (
            Entity,
            Option<&mut CorpseEater>,
            Option<&mut Fetch>,
            &mut Mook,
            &mut MookExtra,
            &Transform,
        ),
        (Without<Feast>, Without<Growing>, Without<Acting>),
    >,
    corpses: Query<(Entity, &MookCorpse, &Transform), Without<Strung>>,
    launched: Query<(Entity, &Transform), Or<(Added<Grenade>, Added<SachelPackSticky>)>>,
    grenades: Query<&Transform, Or<(With<Grenade>, With<SachelPackSticky>)>>,
) {
    if is_frozen(&clock) {
        return;
    }
    for (entity, dog, fetch, mut mook, mut ex, tf) in &mut dogs {
        if !ex.kind.is_dog() {
            continue;
        }
        ex.lure = None;
        let feet = feet_of(tf, ex.kind.frame_dims().2);
        let body = feet + Vec2::Y * (ex.kind.unit_size().y * 0.5 + 3.0);
        // `Map.RegisterFetchObject`.
        let calls = |at: &Vec3| (body - at.truncate()).abs().cmplt(CALLS).all();
        if let Some((what, _)) = launched.iter().find(|(_, tf)| calls(&tf.translation)) {
            commands.entity(entity).insert(Fetch { what, to: None });
        }
        if is_upset(&mook, &ex) {
            continue;
        }
        if let Some(mut fetch) = fetch {
            let Ok(grenade) = grenades.get(fetch.what) else {
                commands.entity(entity).remove::<Fetch>();
                continue;
            };
            let half_width = ex.kind.half_width().unwrap_or(HALF_WIDTH);
            let to = fetch.to.filter(|to| (to - feet.x).abs() >= half_width);
            let to = to.unwrap_or_else(|| {
                let col = cell_of(feet.x);
                let side = if cell_of(grenade.translation.x) < col {
                    -1
                } else {
                    1
                };
                let is_far = chance(feet.x + time.elapsed_secs()) >= 0.5;
                (col + side * (1 + i32::from(is_far))) as f32 * TILE
            });
            ex.lure = Some(Vec2::new(to, feet.y));
            let is_blocked = hop(&grid, &mut mook, (ex.kind, feet), to, &mut sfx);
            fetch.to = (!is_blocked).then_some(to);
            continue;
        }
        let Some(mut dog) = dog else {
            continue;
        };
        let smelt = |at: Vec2, kind: MookKind| {
            let above = at.y + kind.unit_size().y * 0.5 + 3.0 - feet.y;
            let eye = feet + Vec2::new(0.0, 6.0);
            let way = at - eye;
            (at.x - feet.x).abs() < NOSE.x
                && above.abs() < NOSE.y
                && (way.abs().cmplt(Vec2::splat(8.0)).all()
                    || raycast_solid_terrain(&grid, eye, way, way.length() - 6.0).is_none())
        };
        let has_none = dog.prey.is_none_or(|prey| !corpses.contains(prey));
        if has_none && ex.mind.is_busy() {
            continue;
        }
        if has_none {
            dog.prey = corpses
                .iter()
                .map(|(entity, corpse, tf)| (entity, corpse.kind, corpse.feet(tf)))
                .filter(|&(_, kind, at)| smelt(at, kind))
                .min_by(|a, b| {
                    let [a, b] = [a, b].map(|(.., at)| (at.x - feet.x).abs());
                    a.total_cmp(&b)
                })
                .map(|(entity, ..)| entity);
        }
        let Some((.., tf)) = dog.prey.and_then(|prey| corpses.get(prey).ok()) else {
            continue;
        };
        let cell = |at: Vec2| (cell_of(at.x), cell_of(at.y));
        let goal = cell(feet_of(tf, SPRITE_OFFSET_Y));
        let place = Vec2::new(goal.0 as f32 * TILE, feet.y);
        ex.lure = Some(place);
        if !mook.grounded {
            continue;
        }
        if goal == cell(feet) {
            commands.entity(entity).insert(Feast {
                left: Manners::of(ex.kind).meal_time,
                frame: 0,
                time: 0.0,
            });
            continue;
        }
        hop(&grid, &mut mook, (ex.kind, feet), place.x, &mut sfx);
    }
}

/// Over what stands in his way to `x` (`PolymorphicAI.IsBlockedForward`). False:
/// nothing does.
fn hop(
    grid: &TerrainGrid,
    mook: &mut Mook,
    (kind, feet): (MookKind, Vec2),
    x: f32,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
) -> bool {
    let (eyes, side) = (feet + Vec2::new(0.0, 6.0), (x - feet.x).signum());
    let is_blocked = mook.grounded && wall_ahead(grid, eyes, side, 10.0).is_some();
    if is_blocked {
        mook.vel.y = HOP;
        mook.grounded = false;
        emit_sfx(sfx, kind.leap_cry());
    }
    is_blocked
}

/// `HellDog.AnimateSpecial`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn feed_dogs(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut dogs: Query<(
        Entity,
        &mut CorpseEater,
        &mut Feast,
        &mut Mook,
        &mut MookExtra,
        &mut Transform,
        &mut Sprite,
    )>,
    units: Query<(&Mook, &MookExtra, &Transform), Without<Feast>>,
    mut corpses: Query<
        (
            Entity,
            &mut MookCorpse,
            &mut Transform,
            Option<&mut Undead>,
            Option<&Dropped>,
        ),
        (Without<Strung>, Without<Mook>),
    >,
) {
    let (Some(sprites), false) = (sprites, is_frozen(&clock)) else {
        return;
    };
    let dt = clock.step(&time);
    let eaters: Vec<Vec2> = dogs
        .iter()
        .map(|(.., tf, _)| feet_of(tf, SPRITE_OFFSET_Y))
        .collect();
    for (entity, mut dog, mut feast, mut mook, mut ex, mut tf, mut sprite) in &mut dogs {
        settle(&grid, &mut mook, &mut tf, SPRITE_OFFSET_Y, dt);
        feast.left -= dt;
        if feast.left <= 0.0 || !mook.grounded || is_upset(&mook, &ex) {
            commands.entity(entity).remove::<Feast>();
            continue;
        }
        feast.time += dt;
        let manners = Manners::of(ex.kind);
        let frame_time = if dog.eggs.is_some() {
            LABOUR_TIME
        } else {
            manners.frame_time
        };
        if feast.time < frame_time {
            continue;
        }
        feast.time -= frame_time;
        feast.frame += 1;
        let feet = feet_of(&tf, SPRITE_OFFSET_Y);
        if let Some(eggs) = dog.eggs {
            if eggs == 0 {
                feast.frame = 0;
            }
            sprite.rect = Some(frame_rect(feast.frame, 7, 32.0));
            if feast.frame == 10 {
                feast.frame = 0;
                dog.eggs = Some(eggs - 1);
                let rise = 300.0 + 100.0 * chance(feet.x + time.elapsed_secs());
                let vel = Vec2::new(EGG_SPEEDS[eggs as usize - 1], rise);
                emit_sfx(&mut sfx, Sfx::HellDogSpit);
                commands.spawn((
                    HellDogEgg::new(vel),
                    Sprite::from_image(sprites.hell_dog_egg.clone()),
                    Transform::from_xyz(feet.x, feet.y + 12.0, Z_ENEMY + 3.0),
                ));
            }
            continue;
        }
        let step = feast.frame % manners.frames;
        let (col, row) = manners.cell;
        sprite.rect = Some(frame_rect(col + step, row, 32.0));
        if step != manners.bites_in {
            continue;
        }
        dog.bites += 1;
        let sated = dog.bites.is_multiple_of(manners.bites);
        let count = 1 + (dog.bites % 2) as u8;
        let blood = VfxEvent::Blood {
            kind: ex.kind,
            pos: feet + Vec2::new(0.0, 3.0),
            count,
            force: 40.0,
            vel: Vec2::new(0.0, 100.0),
        };
        emit_vfx(&mut vfx, blood);
        let meal = corpses.iter_mut().find(|(_, corpse, tf, ..)| {
            unit_in_reach(feet, BITE_REACH, corpse.feet(tf), corpse.kind.unit_size())
        });
        let Some((meal, mut corpse, mut meal_tf, undead, grenade)) = meal else {
            commands.entity(entity).remove::<Feast>();
            continue;
        };
        emit_sfx(&mut sfx, manners.sound);
        if !sated {
            // `TestVanDammeAnim.Death` lifts the body.
            corpse.vel = Vec2::new(0.0, 25.0);
            corpse.grounded = false;
            meal_tf.translation.y += 5.0;
            if let Some(mut undead) = undead {
                undead.doze();
            }
            continue;
        }
        commands.entity(meal).try_despawn();
        if let Some(first) = grenade {
            drop_another(&mut commands, &corpse, corpse.feet(&meal_tf), first);
        }
        emit_sfx(&mut sfx, Sfx::GibSplat);
        let gibs = VfxEvent::Gibs {
            kind: corpse.kind,
            headless: corpse.headless,
            feet: corpse.feet(&meal_tf),
            vel: Vec2::ZERO,
            crushed: false,
        };
        emit_vfx(&mut vfx, gibs);
        if ex.kind == MookKind::Dog {
            // `TransformIntoMegaDog`.
            let kind = MookKind::MegaDog;
            let (size, _, offset_y) = kind.frame_dims();
            (ex.kind, ex.hp, ex.lure) = (kind, kind.health(), None);
            sprite.image = sprites.mega_dog.clone();
            sprite.rect = Some(howl_cell(0));
            sprite.custom_size = Some(Vec2::splat(size));
            tf.translation.y = feet.y + offset_y;
            let howl = Growing {
                age: 0.0,
                end: feast.left,
            };
            let mut dog = commands.entity(entity);
            dog.remove::<(Feast, CorpseEater)>().insert(howl);
            continue;
        }
        let near =
            |at: Vec2, kind: MookKind| unit_in_reach(feet, CROWD_REACH, at, kind.unit_size());
        let eaters = eaters.iter().filter(|&&at| near(at, MookKind::HellDog));
        let others = units.iter().filter(|(mook, ex, tf)| {
            mook.alive && near(feet_of(tf, ex.kind.frame_dims().2), ex.kind)
        });
        if eaters.count() + others.count() < CROWD {
            dog.eggs = Some(dog.litter);
            feast.frame = 0;
            emit_sfx(&mut sfx, Sfx::HellDogBirth);
        }
    }
}

/// `HellDogEgg`: it bounces off walls and ceilings, and hatches on the ground.
pub fn update_hell_dog_eggs(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut eggs: Query<(Entity, &mut HellDogEgg, &mut Transform)>,
) {
    let (Some(sprites), false) = (sprites, is_frozen(&clock)) else {
        return;
    };
    let dt = clock.step(&time);
    for (entity, mut egg, mut tf) in &mut eggs {
        egg.drip -= dt;
        if egg.drip < 0.0 {
            egg.drip = DRIP_TIME;
            let (pos, vel) = (tf.translation.truncate(), egg.vel * 0.5);
            emit_vfx(&mut vfx, VfxEvent::BloodDrop { pos, vel });
        }
        egg.vel.y -= EGG_GRAVITY * dt;
        egg.life -= dt;
        let low = Vec2::new(0.0, EGG_HALF.y);
        let from = tf.translation.truncate() - low;
        let (feet, wall, floor) = move_and_collide(&grid, from, EGG_HALF, egg.vel * dt);
        tf.translation = (feet + low).extend(tf.translation.z);
        if floor && egg.vel.y < 0.0 || egg.life <= 0.0 {
            commands.entity(entity).try_despawn();
            let kind = MookKind::HellDog;
            let child = spawn_mook_entity(&mut commands, &sprites, feet, kind, false, false);
            commands
                .entity(child)
                .insert((CorpseEater::new(LITTER_FROM_EGG), Growing::up()));
            continue;
        }
        if floor {
            egg.vel *= Vec2::new(0.75, -0.5);
        }
        if wall {
            egg.vel.x *= -0.4;
        }
    }
}

/// `AnimateSpecial` of a new mega dog: he rears up and howls.
fn howl_cell(step: usize) -> Rect {
    let col = if step < 14 { 14 + step } else { 28 + step % 2 };
    frame_rect(col, 1, 48.0)
}

/// `HellDog.GrowFromEgg` and the howl of a new mega dog.
pub fn grow_dogs(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut dogs: Query<(
        Entity,
        &mut Growing,
        &mut Mook,
        &MookExtra,
        &mut Transform,
        &mut Sprite,
    )>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (entity, mut growing, mut mook, ex, mut tf, mut sprite) in &mut dogs {
        settle(&grid, &mut mook, &mut tf, ex.kind.frame_dims().2, dt);
        let age = growing.age;
        growing.age += dt;
        let grown = (age / GROW_FRAME_TIME) as usize;
        sprite.rect = Some(if ex.kind == MookKind::AlienXenomorph {
            match grown {
                frame @ 0..CHEST_FRAMES => frame_rect(16 + frame, 4, 48.0),
                _ => frame_rect(0, 0, 48.0),
            }
        } else if ex.kind == MookKind::MegaDog {
            let step = |age: f32| (age / HOWL_FRAME_TIME) as usize;
            if step(age) < 12 && step(growing.age) >= 12 {
                emit_sfx(&mut sfx, Sfx::DogHowl);
            }
            howl_cell(step(age))
        } else {
            match grown {
                frame @ 0..GROW_FRAMES => frame_rect(frame, 9, 32.0),
                _ => frame_rect(0, 0, 32.0),
            }
        });
        if growing.age > growing.end || is_upset(&mook, ex) {
            commands.entity(entity).remove::<Growing>();
        }
    }
}
