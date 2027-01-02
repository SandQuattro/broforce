//! The truck that brings the heroes (`HeroTransport`). It drives in from the
//! edge of the level, breaks what is in its way, and falls when the ground
//! below it is gone.

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, unit_in_reach};
use crate::flame_worm::{enemy_step, strike_all};
use crate::level::CampaignState;
use crate::parallax::ParallaxCamera;
use crate::player::bros::damage_ground_range;
use crate::player::{EnemyExplosion, Player, PlayerFeedback};
use crate::save::CampaignProgress;
use crate::terrain::{OneWayPlatform, OneWayPlatforms, TerrainGrid, Z_FOREGROUND_DOODADS};
use crate::vehicles::{Engine, Footing, is_near};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

/// `Truck` renders at Unity z 15, in front of trees (45) and bushes (43.5).
/// Decor sprites add a per-sprite z step that grows with the level size, so the
/// truck needs a wide gap above `Z_FOREGROUND_DOODADS`, not a fraction of a unit.
pub const Z_HERO_TRUCK: f32 = Z_FOREGROUND_DOODADS + 8.0;
const CELL: Vec2 = Vec2::new(96.0, 64.0);
const SPRITE_OFFSET: Vec2 = Vec2::new(2.0, 31.0);
/// The column of a clean truck. The ones before it have more and more blood.
const CLEAN: u32 = 10;
const FRAME_TIME: f32 = 0.0667;

/// `SetStartPosition`.
const START: f32 = -24.0;
const SPEED: f32 = 130.0;
/// Its share per second of the way to `SPEED`.
const PULL: f32 = 10.0;
/// It looks at the ground only when it is this far in the level.
const INSIDE: f32 = 16.0;
/// A truck that falls out of the level lets the heroes out from here on.
const ENTERED: f32 = 4.0;
/// `DisableWhenOffCamera`.
const ACTIVE_MARGIN: Vec2 = Vec2::splat(128.0);

/// `HitLivingUnits` of the driving truck.
const RAM: (i32, Vec2) = (3, Vec2::new(60.0, 40.0));
const RAM_AT: Vec2 = Vec2::new(16.0, 8.0);
const RAM_REACH: Vec2 = Vec2::splat(24.0);
/// `DamageGround`.
const DIG_DAMAGE: i32 = 10;
const DIG_AT: [Vec2; 2] = [Vec2::new(24.0, 24.0), Vec2::new(24.0, 48.0)];
const DIG_RANGE: f32 = 24.0;

/// `bloodDrip1` and `bloodDrip2` of a truck with the most blood.
const DRIPS: [Vec2; 2] = [Vec2::new(32.94, 18.47), Vec2::new(44.19, 18.47)];
/// `ParticleSpawner.delay` and `xRange`.
const DRIP_TIME: f32 = 3.0;
const DRIP_REACH: f32 = 3.0;

/// `GetGroundHeight`: the rays, from the left one to the right one.
const RAYS: [f32; 5] = [-32.0, -16.0, 0.0, 16.0, 32.0];

/// `RunFalling`.
const SHAKE_TIME: f32 = 0.3;
const GRAVITY: f32 = 700.0;
const CRUSH_SPEED: f32 = 70.0;
const CRUSH_DAMAGE: i32 = 20;
const CRUSH_AT: Vec2 = Vec2::new(-8.0, -8.0);
const CRUSH_REACH: Vec2 = Vec2::new(21.0, 2.0);

const ENGINE: Engine = Engine {
    clip: bro_audio::WORLD_HERO_TRUCK[0],
    volume: 1.0,
    pitch: 1.0,
    near: 1.0,
    far: 400.0,
    runs: true,
};

#[derive(Component)]
#[require(Engine = ENGINE)]
pub struct HeroTruck {
    pub feet: Vec2,
    vel: Vec2,
    /// `destinationX`.
    stop: f32,
    /// `enteringLevel`.
    pub is_driving: bool,
    /// `groundHeight`.
    ground: f32,
    is_settled: bool,
    shake: f32,
    time: f32,
    /// The time up to the next drop of each of the `DRIPS`.
    drips: [Option<f32>; 2],
    pub fx_spawned: bool,
    pub has_released: bool,
}

/// What a step of a fall does.
enum Fall {
    Shakes(f32),
    Drops,
    Lands,
}

pub fn spawn_hero_truck(commands: &mut Commands, image: Handle<Image>, stop: Vec2) -> Entity {
    let feet = Vec2::new(START, stop.y);
    commands.insert_resource(OneWayPlatforms::default());
    let sprite = Sprite {
        image,
        rect: Some(frame_rect(0, 0)),
        custom_size: Some(CELL),
        ..default()
    };
    let truck = HeroTruck {
        feet,
        vel: Vec2::ZERO,
        stop: stop.x,
        is_driving: true,
        ground: stop.y,
        is_settled: true,
        shake: 0.0,
        time: 0.0,
        drips: [None; 2],
        fx_spawned: false,
        has_released: false,
    };
    let at = (feet + SPRITE_OFFSET).extend(Z_HERO_TRUCK);
    commands
        .spawn((truck, sprite, Transform::from_translation(at)))
        .id()
}

/// `PlayFrame`.
fn frame_rect(blood: u32, frame: usize) -> Rect {
    let col = CLEAN.saturating_sub(blood) as f32;
    let row = if frame.is_multiple_of(2) { 1.0 } else { 0.0 };
    let corner = Vec2::new(col, row) * CELL;
    Rect::from_corners(corner, corner + CELL)
}

/// The colliders of its canopy, its cab, and its tailgate (`Truck`).
pub fn truck_platforms(feet: Vec2) -> [OneWayPlatform; 3] {
    [
        (-15.0, 35.0, 47.0),
        (-40.0, -15.0, 44.0),
        (21.525, 47.075, 20.1),
    ]
    .map(|(min_x, max_x, top)| OneWayPlatform {
        min_x: feet.x + min_x,
        max_x: feet.x + max_x,
        top: feet.y + top,
        is_floor: false,
    })
}

/// Reconstructs the truck's [`OneWayPlatform`] colliders from its replicated
/// `Transform.translation` on remote Clients.
pub fn truck_platforms_from_transform(pos: Vec2) -> [OneWayPlatform; 3] {
    truck_platforms(pos - SPRITE_OFFSET)
}

impl HeroTruck {
    /// `GetGroundHeight` and `DamageGroundBelow`: what bears the truck breaks
    /// when it does not stand on both of its halves.
    fn feel_ground(&mut self, grid: &mut TerrainGrid, fb: &mut PlayerFeedback) {
        let footing = Footing::feel(grid, self.feet, RAYS);
        let (tops, bears) = (footing.tops, footing.bears);
        self.ground = footing.ground;
        let [left, mid_left, _, mid_right, right] = bears;
        if (left || mid_left) && (right || mid_right) && (mid_left || mid_right) {
            return;
        }
        if bears.contains(&true) {
            self.vel.y = 0.0;
        }
        let pressed = [
            left,
            mid_left && tops[0].is_some(),
            bears[2],
            mid_right && tops[4].is_some(),
            right,
        ];
        footing.press(pressed, grid, fb);
    }

    /// `RunFalling`.
    fn fall(&mut self, dt: f32) -> Fall {
        if self.is_settled {
            self.is_settled = false;
            self.shake = SHAKE_TIME;
        }
        if self.shake > 0.0 {
            self.shake -= dt;
            return Fall::Shakes((self.shake * 40.0).sin() * 2.0);
        }
        self.vel.y -= GRAVITY * dt;
        self.feet.y += self.vel.y * dt;
        if self.feet.y > self.ground {
            return Fall::Drops;
        }
        self.feet.y = self.ground;
        self.vel.y = 0.0;
        self.is_settled = true;
        Fall::Lands
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn drive_hero_truck(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<HeroTruck>)>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut trucks: Query<
        (&mut HeroTruck, &mut Engine, &mut Transform, &mut Sprite),
        (Without<Player>, Without<Mook>),
    >,
    campaign: Option<Res<CampaignState>>,
    mut progress: Option<ResMut<CampaignProgress>>,
    mut seed: Local<u32>,
) {
    let (Some(dt), Ok(view)) = (enemy_step(&fb, &time), cameras.single()) else {
        return;
    };
    let heroes = hero.all_feet();
    for (mut truck, mut engine, mut tf, mut sprite) in &mut trucks {
        if !truck.is_driving && !is_near(view, truck.feet, ACTIVE_MARGIN) {
            continue;
        }
        if truck.feet.x > INSIDE {
            truck.feel_ground(&mut grid, &mut fb);
        }
        let mut strike = |reach: (Vec2, Vec2), blow: (i32, Vec2), fb: &mut PlayerFeedback| {
            strike_all(
                &mut commands,
                fb,
                &mut enemy_booms,
                sprites.as_deref(),
                &mut mooks,
                &heroes,
                blow,
                |kind, prey| unit_in_reach(reach.0, reach.1, prey, kind.unit_size()),
            )
        };
        let mut shift = 0.0;
        if truck.feet.y > truck.ground {
            truck.vel.x = 0.0;
            match truck.fall(dt) {
                Fall::Shakes(aside) => shift = aside,
                Fall::Lands => emit_sfx(&mut fb.sfx, Sfx::CarLand),
                Fall::Drops if truck.vel.y < -CRUSH_SPEED => {
                    let force = Vec2::new(0.0, truck.vel.y);
                    let reach = (truck.feet + CRUSH_AT, CRUSH_REACH);
                    strike(reach, (CRUSH_DAMAGE, force), &mut fb);
                }
                Fall::Drops => {}
            }
            truck.is_driving &= truck.ground >= 0.0 || truck.feet.x <= ENTERED;
        } else if truck.is_driving {
            truck.vel.x += (SPEED - truck.vel.x) * (PULL * dt).min(1.0);
            truck.feet.x += truck.vel.x * dt;
            if truck.feet.x > truck.stop {
                truck.feet.x = truck.stop;
                truck.is_driving = false;
                emit_sfx(&mut fb.sfx, Sfx::HeroTruckStop);
            }
            let feet = truck.feet;
            if strike((feet + RAM_AT, RAM_REACH), RAM, &mut fb)
                && let (Some(progress), Some(campaign)) = (progress.as_deref_mut(), &campaign)
            {
                progress.bloody_truck(campaign.index);
            }
            for at in DIG_AT {
                damage_ground_range(&mut grid, &mut fb, feet + at, DIG_RANGE, DIG_DAMAGE);
            }
        }
        let frame = if truck.is_driving {
            truck.time += dt;
            (truck.time / FRAME_TIME) as usize
        } else {
            0
        };
        let blood = progress
            .as_ref()
            .map_or(0, |progress| progress.truck.amount);
        sprite.rect = Some(frame_rect(blood, frame));
        engine.runs = truck.is_driving;
        let feet = truck.feet + Vec2::X * shift;
        let at = feet + SPRITE_OFFSET;
        (tf.translation.x, tf.translation.y) = (at.x, at.y);
        if blood < CLEAN {
            continue;
        }
        for (wait, place) in truck.drips.iter_mut().zip(DRIPS) {
            let left = wait.get_or_insert_with(|| 0.2 + next_unit(&mut seed));
            *left -= dt;
            if *left < 0.0 {
                *left = DRIP_TIME;
                let aside = DRIP_REACH * (next_unit(&mut seed) * 2.0 - 1.0);
                let drop = VfxEvent::BloodDrip {
                    kind: MookKind::Regular,
                    pos: feet + place + Vec2::X * aside,
                };
                emit_vfx(&mut fb.vfx, drop);
            }
        }
    }
}
