//! Motorbikes with a driver and a bomber (`MookMotorBike`,
//! `MookMotorBikePolyAI`): they race to the left up to a wall.

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, ThrownMook, spawn_mook_with_vel,
    unit_in_reach, wall_ahead,
};
use crate::flame_worm::{enemy_step, strike_all};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Player, PlayerFeedback};
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid};
use crate::vehicles::{Armor, Engine, GRAVITY, Lookout, OUT_OF_MAP, blow_up, is_near};

const HEALTH: i32 = 6;
const CELL: Vec2 = Vec2::new(64.0, 32.0);
/// The row of the sheet.
const ROW_TOP: f32 = 32.0;
const FRAME_TIME: f32 = 0.0334;
const WRECK: usize = 2;
/// `SpriteSM.offset`.
const SPRITE_OFFSET: Vec2 = Vec2::new(0.0, 16.0);
/// `width` and `height`, and the middle that `Map.HitUnits` takes.
const HULL_HALF: Vec2 = Vec2::new(16.0, 12.0);
const HULL_CENTER: Vec2 = Vec2::new(0.0, 10.0);
/// `GetGroundHeight` looks 8 px to both sides.
const WHEELS: Vec2 = Vec2::new(8.0, 6.0);
/// `widthAgainstTerrain`, and how high up it looks for a wall.
const BUMPER: f32 = 14.0;
const WALL_RAY: f32 = 8.0;

/// The seats of the driver and of the bomber, their cell and its place.
const DRIVER_SEAT: Vec2 = Vec2::new(0.0, 5.0);
const BOMBER_SEAT: Vec2 = Vec2::new(8.0, 5.0);
const RIDER_CELL: Rect = Rect {
    min: Vec2::new(0.0, 384.0),
    max: Vec2::new(32.0, 416.0),
};
const RIDER_OFFSET: Vec2 = Vec2::new(0.0, 15.0);

const SPEED: f32 = 150.0;
/// How far beyond the picture it sets out (`LookForEnemy`), and freezes on the
/// way (`DisableWhenOffCamera`).
const START_MARGIN: Vec2 = Vec2::new(48.0, 12.0);
const ACTIVE_MARGIN: Vec2 = Vec2::new(200.0, 128.0);
/// `hootDelay`.
const HOOT_DELAY: f32 = 0.4;
/// `IsPlayerNearby`: the bomber jumps off this near to the hero.
const HERO_NEAR: Vec2 = Vec2::new(56.0, 32.0);
const JUMP_HEIGHT: f32 = 6.0;
/// `mookJumpForce`.
const JUMP_SPEED: f32 = 310.0;
/// `HitUnits`.
const RUN_OVER_DAMAGE: i32 = 3;
const RUN_OVER_AT: Vec2 = Vec2::new(3.0, 2.0);
const RUN_OVER_REACH: Vec2 = Vec2::new(8.0, 4.0);
const RUN_OVER_LIFT: f32 = 70.0;
/// `Land`: speeds after which it bounces and takes damage.
const BOUNCE_SPEED: f32 = 120.0;
const HARD_LANDING: f32 = 360.0;
const LANDING_DAMAGE: i32 = 3;
/// `BounceOnDeath`.
const DEATH_BOUNCE: f32 = 250.0;
const BOUNCE_LIFT: f32 = 4.0;
/// Its angle in the air, and how fast it turns there.
const TILT: f32 = -15.0;
const TILT_RATE: f32 = 15.0;
/// How long the bomber of a wreck burns.
const BURNING: f32 = 1.6;

const ENGINE: Engine = Engine {
    clip: bro_audio::WORLD_BIKE_ENGINE[0],
    volume: 0.604,
    pitch: 1.0,
    near: 50.0,
    far: 180.0,
    runs: false,
};

enum State {
    Waits(Lookout),
    /// With the time since the start.
    Rides(f32),
    Wreck,
}

#[derive(Component)]
#[require(Engine = ENGINE)]
pub struct MotorBike {
    pub feet: Vec2,
    pub vel: Vec2,
    pub armor: Armor,
    state: State,
    is_grounded: bool,
    /// In degrees.
    tilt: f32,
    driver: Entity,
    /// `None` after he has jumped off.
    bomber: Option<Entity>,
}

pub fn spawn_motorbike(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    z: f32,
) -> Entity {
    let body = Sprite {
        image: sprites.motorbike.clone(),
        rect: Some(frame_rect(0)),
        ..default()
    };
    let at = Transform::from_translation((feet + SPRITE_OFFSET).extend(z));
    let bike = commands.spawn((body, at)).id();
    let mut seat = |image: &Handle<Image>, at: Vec2, z: f32| {
        let rider = Sprite {
            image: image.clone(),
            rect: Some(RIDER_CELL),
            flip_x: true,
            ..default()
        };
        let at = Transform::from_translation(rider_place(at, 0).extend(z));
        commands.spawn((rider, at, ChildOf(bike))).id()
    };
    let driver = seat(&sprites.mook_body, DRIVER_SEAT, 0.003);
    let bomber = Some(seat(&sprites.mook_suicide, BOMBER_SEAT, 0.002));
    commands.entity(bike).insert(MotorBike {
        feet,
        vel: Vec2::ZERO,
        armor: Armor::new(HEALTH),
        state: State::Waits(Lookout::default()),
        is_grounded: true,
        tilt: 0.0,
        driver,
        bomber,
    });
    bike
}

fn frame_rect(col: usize) -> Rect {
    let corner = Vec2::new(col as f32 * CELL.x, ROW_TOP);
    Rect::from_corners(corner, corner + CELL)
}

/// The place in the sprite of the bike. A rider bobs with its frames.
fn rider_place(seat: Vec2, frame: usize) -> Vec2 {
    seat + RIDER_OFFSET - SPRITE_OFFSET - Vec2::new(0.0, frame as f32)
}

/// `SpawnSuicideMook` and `SpawnMookTrooper` instead of the `rider`.
fn throw_off(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    rider: Entity,
    kind: MookKind,
    feet: Vec2,
    vel: Vec2,
) -> Entity {
    commands.entity(rider).try_despawn();
    let back = if kind == MookKind::Suicide {
        BOMBER_SEAT.x
    } else {
        0.0
    };
    let at = feet + Vec2::new(back, JUMP_HEIGHT);
    let mook = spawn_mook_with_vel(commands, sprites, at, vel, kind, false, true);
    commands.entity(mook).insert(ThrownMook::leaping());
    mook
}

impl MotorBike {
    pub fn is_wreck(&self) -> bool {
        matches!(self.state, State::Wreck)
    }

    fn frame(&self) -> usize {
        match self.state {
            State::Waits(_) => 0,
            State::Rides(time) => (time / FRAME_TIME) as usize % 2,
            State::Wreck => WRECK,
        }
    }

    /// `MookMotorBikePolyAI` and `RunInput`.
    fn think(&mut self, view: &Transform, dt: f32) -> Option<Sfx> {
        match &mut self.state {
            State::Waits(lookout) => {
                if lookout.sets_out(self.feet, view, START_MARGIN, dt) {
                    self.state = State::Rides(0.0);
                }
            }
            State::Rides(time) => {
                let hoots = *time < HOOT_DELAY && *time + dt >= HOOT_DELAY;
                *time += dt;
                if self.is_grounded {
                    self.vel.x = -SPEED;
                }
                return hoots.then_some(Sfx::BikeHoot);
            }
            State::Wreck => {}
        }
        None
    }

    /// `RunMovement`, `RunStanding`, and `Land`.
    fn roll(&mut self, grid: &TerrainGrid, dt: f32) -> Option<Sfx> {
        self.vel.y -= GRAVITY * dt;
        let mut step = self.vel * dt;
        if step.x < 0.0 {
            let from = self.feet + Vec2::new(0.0, WALL_RAY);
            if let Some((col, _)) = wall_ahead(grid, from, -1.0, BUMPER - step.x) {
                let wall = (col as f32 + 0.5) * TILE;
                step.x = (wall + BUMPER - self.feet.x).clamp(step.x, 0.0);
                self.armor.hp = 0;
            }
        }
        let was_grounded = self.is_grounded;
        let (moved, _, hit_y) = move_and_collide(grid, self.feet, WHEELS, step);
        self.feet = moved;
        self.is_grounded = hit_y && self.vel.y < 0.0;
        if !hit_y {
            return None;
        }
        let fall = -self.vel.y;
        self.vel.y = 0.0;
        if !self.is_grounded || was_grounded {
            return None;
        }
        if fall > HARD_LANDING {
            self.armor.take(LANDING_DAMAGE);
        }
        if fall > BOUNCE_SPEED {
            self.vel.y = fall * 0.5;
            self.feet.y += BOUNCE_LIFT;
            self.is_grounded = false;
        } else if self.is_wreck() {
            self.vel.x = 0.0;
        }
        Some(Sfx::CarLand)
    }
}

/// The blows to the bikes.
pub fn strike_motorbikes(mut blows: Blows, mut bikes: Query<&mut MotorBike>) {
    let mut bikes: Vec<_> = bikes.iter_mut().filter(|bike| !bike.is_wreck()).collect();
    let shell = |bike: &Mut<MotorBike>| Shell {
        center: bike.feet + HULL_CENTER,
        half: HULL_HALF,
        round: 0.0,
    };
    let shells: Vec<_> = bikes.iter().map(shell).collect();
    for (i, damage) in blows.at_enemy(&shells) {
        bikes[i].armor.take(damage);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn ride_motorbikes(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<MotorBike>)>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut bikes: Query<
        (
            Entity,
            &mut MotorBike,
            &mut Engine,
            &mut Transform,
            &mut Sprite,
        ),
        (Without<Player>, Without<Mook>),
    >,
    mut riders: Query<
        &mut Transform,
        (
            Without<MotorBike>,
            Without<Player>,
            Without<Mook>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    let (Some(dt), Ok(view), Some(sprites)) =
        (enemy_step(&fb, &time), cameras.single(), sprites.as_deref())
    else {
        return;
    };
    let hero = hero.feet();
    for (entity, mut bike, mut engine, mut tf, mut sprite) in &mut bikes {
        if !is_near(view, bike.feet, ACTIVE_MARGIN) {
            continue;
        }
        if bike.feet.y < OUT_OF_MAP {
            commands.entity(entity).try_despawn();
            continue;
        }
        bike.armor.cool(dt);
        let sounds = [bike.think(view, dt), bike.roll(&grid, dt)];
        for sfx in sounds.into_iter().flatten() {
            emit_sfx(&mut fb.sfx, sfx);
        }
        let feet = bike.feet;
        let meets_hero = hero.is_some_and(|hero| {
            let away = hero - feet + Vec2::new(16.0, 0.0);
            away.abs().cmplt(HERO_NEAR).all()
        });
        if bike.armor.hp <= 0 && !bike.is_wreck() {
            bike.state = State::Wreck;
            bike.vel = Vec2::new(0.0, DEATH_BOUNCE);
            bike.feet.y += BOUNCE_LIFT;
            bike.is_grounded = false;
            if let Some(bomber) = bike.bomber.take() {
                let vel = Vec2::new(-110.0, JUMP_SPEED);
                let kind = MookKind::Suicide;
                let bomber = throw_off(&mut commands, sprites, bomber, kind, feet, vel);
                let ignite = |mut ex: Mut<MookExtra>| ex.burning = BURNING;
                commands
                    .entity(bomber)
                    .entry::<MookExtra>()
                    .and_modify(ignite);
            }
            let vel = Vec2::new(-66.0, JUMP_SPEED * 0.8);
            let kind = MookKind::Regular;
            throw_off(&mut commands, sprites, bike.driver, kind, feet, vel);
            blow_up(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                Some(sprites),
                &mut mooks,
                feet,
            );
        } else if matches!(bike.state, State::Rides(_))
            && meets_hero
            && let Some(bomber) = bike.bomber.take()
        {
            let vel = Vec2::new(-40.0, JUMP_SPEED);
            let kind = MookKind::Suicide;
            throw_off(&mut commands, sprites, bomber, kind, feet, vel);
        }
        if bike.vel.x < 0.0 {
            let force = Vec2::new(bike.vel.x, RUN_OVER_LIFT);
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                Some(sprites),
                &mut mooks,
                hero,
                (RUN_OVER_DAMAGE, force),
                |kind, prey| {
                    standing_on_solid(&grid, prey, 4.0)
                        && unit_in_reach(feet + RUN_OVER_AT, RUN_OVER_REACH, prey, kind.unit_size())
                },
            );
        }

        let tilt = if bike.is_grounded || bike.is_wreck() {
            0.0
        } else {
            TILT
        };
        bike.tilt += (tilt - bike.tilt) * (dt * TILT_RATE).min(1.0);
        tf.rotation = Quat::from_rotation_z(bike.tilt.to_radians());
        let middle = bike.feet + (tf.rotation * SPRITE_OFFSET.extend(0.0)).truncate();
        (tf.translation.x, tf.translation.y) = middle.into();
        let frame = bike.frame();
        sprite.rect = Some(frame_rect(frame));
        for (rider, seat) in [(Some(bike.driver), DRIVER_SEAT), (bike.bomber, BOMBER_SEAT)] {
            if let Some(mut tf) = rider.and_then(|rider| riders.get_mut(rider).ok()) {
                (tf.translation.x, tf.translation.y) = rider_place(seat, frame).into();
            }
        }
        engine.runs = matches!(bike.state, State::Rides(_));
    }
}
