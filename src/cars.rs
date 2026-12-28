//! The cars of the City (`DoodadDestroyable`): the hero stands on them, shots and
//! falls wreck them, and a wrecked one explodes. The wreck of a helicopter in Hell
//! only falls.

use bevy::prelude::*;

use crate::assets::decor_prefabs::{ASHES_CAR, Bits, CarDef};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::decor::{SHOT_REACH, layer, picture};
use crate::doodads::{DoodadSprites, EnemyBullet, HeroPlace, Mook, MookExtra, unit_in_reach};
use crate::flame_worm::{enemy_step, strike_all};
use crate::parallax::ParallaxCamera;
use crate::player::{Bullet, EnemyExplosion, Player, PlayerFeedback};
use crate::terrain::TerrainGrid;
use crate::vehicles::{Footing, GRAVITY, Roofs, SHAKE_TIME, blow_up_around, is_near};
use crate::vfx::{VfxEvent, emit_vfx};

/// `bottomLeftOffset` and `widthInBlocks`.
const RAYS: [f32; 4] = [-24.0, -8.0, 8.0, 24.0];
/// How high over the ground its cell has its middle.
const LOW: f32 = 8.0;
/// `IsItSortOfVisible`: farther from the picture it does not fall.
pub const ACTIVE_MARGIN: Vec2 = Vec2::new(160.0, 128.0);
/// It takes no damage so long after the first blow.
pub const DAMAGE_DELAY: f32 = 0.33;
/// The slowest fall that wrecks it.
const DEADLY_FALL: f32 = 40.0;
/// `CreateExplosion`: its reach, and the speed to throw the enemies up.
const BLAST: (Vec2, f32) = (Vec2::new(48.0, 32.0), 300.0);
/// `HitUnits`.
pub const CRUSH_DAMAGE: i32 = 18;
pub const CRUSH_AT: Vec2 = Vec2::new(0.0, -6.0);
const CRUSH_REACH: Vec2 = Vec2::new(17.0, 6.0);

pub const WHOLE: usize = 0;
pub const DAMAGED: usize = 1;
pub const WRECK: usize = 2;

/// How a `DoodadDestroyable` leaves its place.
pub struct Fall {
    /// The middle of its cell.
    pub at: Vec2,
    is_settled: bool,
    shake: f32,
    pub speed: f32,
}

impl Fall {
    pub fn from(at: Vec2) -> Self {
        Self {
            at,
            is_settled: true,
            shake: 0.0,
            speed: 0.0,
        }
    }

    /// It shakes, and falls down to `ground`. Returns the speed at which it lands.
    pub fn go(&mut self, ground: f32, dt: f32) -> Option<f32> {
        self.shake -= dt;
        let low = ground + LOW;
        if self.shake > 0.0 || self.at.y <= low {
            return None;
        }
        if self.is_settled {
            self.is_settled = false;
            self.shake = SHAKE_TIME;
            return None;
        }
        self.speed -= GRAVITY * dt;
        self.at.y += self.speed * dt;
        if self.at.y > low {
            return None;
        }
        self.at.y = low;
        self.is_settled = true;
        Some(-std::mem::take(&mut self.speed))
    }

    /// Where its picture is while it shakes.
    pub fn seen_at(&self) -> Vec2 {
        self.at + Vec2::X * (self.shake.max(0.0) * 60.0).sin() * 1.5
    }
}

#[derive(Component)]
#[require(Roofs)]
pub struct Car {
    def: &'static CarDef,
    /// Its picture from the middle of its cell.
    picture: Vec2,
    fall: Fall,
    look: usize,
    health: i32,
    spared: f32,
    /// The shots in it. Each of them hurts it once.
    shots: Vec<Entity>,
}

impl Car {
    pub fn new(def: &'static CarDef, at: Vec2, picture: Vec2) -> Self {
        Self {
            def,
            picture,
            fall: Fall::from(at),
            look: WHOLE,
            health: def.health,
            spared: 0.0,
            shots: vec![],
        }
    }

    fn shell(&self) -> Shell {
        Shell {
            center: self.fall.at + self.picture,
            half: Vec2::from(self.def.half) + SHOT_REACH,
            round: 0.0,
        }
    }

    /// `Damage`. True when it looks worse after it.
    fn take(&mut self, damage: i32) -> bool {
        if self.spared > 0.0 || self.look == WRECK {
            return false;
        }
        let before = self.look;
        self.health -= damage;
        if self.health <= 0 {
            self.look = WRECK;
        } else if self.look == WHOLE {
            self.look = DAMAGED;
            self.spared = DAMAGE_DELAY;
        }
        self.look != before
    }

    /// `GetGroundHeight` and `Land`. True when the fall wrecks it.
    fn stand(&mut self, grid: &mut TerrainGrid, fb: &mut PlayerFeedback, dt: f32) -> bool {
        let footing = Footing::feel(grid, self.fall.at, RAYS);
        if footing.bears.iter().filter(|bears| **bears).count() * 2 <= RAYS.len() {
            footing.press(footing.bears, grid, fb);
        }
        let Some(speed) = self.fall.go(footing.ground, dt) else {
            return false;
        };
        emit_sfx(&mut fb.sfx, Sfx::CarLand);
        shake(fb, 0.3);
        let is_hard = speed > DEADLY_FALL && self.def.is_fragile;
        is_hard && std::mem::replace(&mut self.look, WRECK) != WRECK
    }
}

/// `HeroLevelEnterPortal.SpawnAshesCar`.
pub fn throw_ashes_car(commands: &mut Commands, sprites: Option<&DoodadSprites>, at: Vec2) {
    let Some(def) = &ASHES_CAR.car else {
        return;
    };
    let (rect, picture) = picture(&ASHES_CAR.cell, false);
    let sprite = Sprite {
        image: sprites.map_or(default(), |sprites| sprites.decor(ASHES_CAR.sheet)),
        rect: Some(rect),
        flip_x: ASHES_CAR.mirrored[0],
        ..default()
    };
    let place = Transform::from_translation((at + picture).extend(layer(ASHES_CAR.depth)));
    commands.spawn((Car::new(def, at, picture), sprite, place));
}

pub fn shake(fb: &mut PlayerFeedback, strength: f32) {
    if let Some(camera) = fb.shake.as_deref_mut() {
        camera.add(strength);
    }
}

/// `CreateGlassShards`.
pub fn break_glass(fb: &mut PlayerFeedback, pos: Vec2, spread: f32, force: f32, vel: Vec2) {
    let glass = VfxEvent::Bits {
        bits: Bits::Shards,
        pos,
        spread,
        force,
        vel,
    };
    emit_vfx(&mut fb.vfx, glass);
    emit_sfx(&mut fb.sfx, Sfx::CageBurst);
}

/// `DoodadDestroyable.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_cars(
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut blows: Blows,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    views: Query<&Transform, (With<ParallaxCamera>, Without<Car>)>,
    mut cars: Query<
        (&mut Car, &mut Sprite, &mut Roofs, &mut Transform),
        (
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
            Without<EnemyBullet>,
        ),
    >,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
) {
    let shells: Vec<Shell> = cars.iter().map(|(car, ..)| car.shell()).collect();
    let struck = blows.through(&shells);
    let Some(dt) = enemy_step(&blows.fb, &time) else {
        return;
    };
    let hero = hero.feet();
    let sprites = sprites.as_deref();
    let (commands, fb) = (&mut blows.commands, &mut blows.fb);
    for (i, (mut car, mut sprite, mut roofs, mut tf)) in cars.iter_mut().enumerate() {
        car.spared -= dt;
        let before = car.look;
        let blows = || struck.iter().filter(|blow| blow.index == i);
        for blow in blows() {
            let is_new = blow.shot.is_none_or(|shot| !car.shots.contains(&shot));
            if is_new && car.take(blow.damage) && car.look == DAMAGED {
                let vel = Vec2::new(0.0, 60.0) + blow.force * 0.3;
                break_glass(fb, shells[i].center, 15.0, 90.0, vel);
                shake(fb, 0.5);
            }
        }
        car.shots = blows().filter_map(|blow| blow.shot).collect();
        let mut is_wrecked = car.look == WRECK && before != WRECK;
        let is_active = views
            .single()
            .map_or(true, |view| is_near(view, car.fall.at, ACTIVE_MARGIN));
        if is_active {
            is_wrecked |= car.stand(&mut grid, fb, dt);
        }
        if is_wrecked {
            break_glass(
                fb,
                car.fall.at + car.picture,
                15.0,
                180.0,
                Vec2::new(0.0, 100.0),
            );
            blow_up_around(
                commands,
                fb,
                &mut enemy_booms,
                sprites,
                &mut mooks,
                car.fall.at,
                BLAST,
            );
        }
        if is_active && car.fall.speed < 0.0 {
            let point = car.fall.at + CRUSH_AT;
            strike_all(
                commands,
                fb,
                &mut enemy_booms,
                sprites,
                &mut mooks,
                hero,
                (CRUSH_DAMAGE, Vec2::new(0.0, car.fall.speed)),
                |kind, feet| unit_in_reach(point, CRUSH_REACH, feet, kind.unit_size()),
            );
        }
        let is_new = car.look != before && car.def.is_fragile;
        if let Some(rect) = sprite.rect.as_mut().filter(|_| is_new) {
            let aside = Vec2::X * rect.width() * (car.look - before) as f32;
            *rect = Rect::from_corners(rect.min + aside, rect.max + aside);
        }
        *roofs = Roofs::over(car.fall.at, car.def.ledges[car.look]);
        let at = car.fall.seen_at() + car.picture;
        (tf.translation.x, tf.translation.y) = at.into();
    }
}
