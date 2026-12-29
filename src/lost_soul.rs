//! The lost soul of Hell (`HellLostSoul`, `LostSoulAI`): a burning skull that
//! drifts about, dives at the hero it sees, and goes off like a bomb.

use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, EnemyClock, HeroPlace, MOOK_GRAVITY, MOOK_HALF, MOOK_MAX_FALL, Mook, MookCorpse,
    MookExtra, MookKind, ThrownMook, batter_mook, feet_of, frame_rect, unit_in_reach,
};
use crate::gore;
use crate::hanging::{cell_of, chance, is_frozen};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::damage_ground_range;
use crate::player::bros::return_zone::{ReturnZone, Reversal};
use crate::player::{
    EnemyExplosion, Explosion, HeroThrow, Player, PlayerFeedback, raycast_solid_terrain,
};
use crate::spikes::Impaled;
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};

/// `SpriteSM.offset`.
const OFFSET_Y: f32 = 8.0;
const CELL: f32 = 32.0;

/// `flyingSpeed`, and its factor for an alerted one.
const SPEED: f32 = 15.0;
const ALERTED: f32 = 1.33;
/// `takeOffDelay` and `StartFlying`.
const TAKE_OFF_DELAY: f32 = 0.33;
const TAKE_OFF_SPEED: f32 = 60.0;
/// `speed` of the prefab.
const PANIC_SPEED: f32 = 25.0;

/// `sightRangeX` and `flyingSightYRange`.
const SIGHT: Vec2 = Vec2::new(240.0, 98.0);
/// The buffers of `SortOfFollow.IsItSortOfVisible` in `LookForEnemy` and of
/// `DisableWhenOffCamera`.
const LOOK_MARGIN: Vec2 = Vec2::new(-8.0, -24.0);
const SLEEP_MARGIN: Vec2 = Vec2::new(160.0, 128.0);
/// `PolymorphicAI.FullyAlert`.
const GREETING_DELAY: f32 = 0.2;
/// Longest way to a cell.
const FLIGHT_TIME: f32 = 4.0;

/// `maxDiveDelay` and `diveDelayDuration`.
const RISE_TIME: f32 = 1.0;
const DIVE_DELAY: f32 = 0.15;
/// `diveSpeed` x 0.8 and x 1.1, `diveSpeedIncrease`, and `diveSpeedMax`.
const DIVE_SPEED: f32 = 56.0;
const HARD_DIVE_SPEED: f32 = 77.0;
const DIVE_GROWTH: f32 = 45.0;
const DIVE_MAX_SPEED: f32 = 270.0;
const FIRST_ANGLE: f32 = PI * 0.6;
/// `seekTurningSpeedM`, `sinWobbleSpeed`, and `sinWobbleRadian`.
const TURNING: f32 = 5.0;
const WOBBLE_SPEED: f32 = 9.0;
const WOBBLE: f32 = 0.4;

/// `onGroundTime` and `deathCounter`.
const LYING_TIME: f32 = 0.4;
/// `explodeRange` of 24: x 1.5 for the enemies, x 0.7 for the hero, whose half
/// width is taken off, and as it is for the ground.
const UNIT_RADIUS: f32 = 36.0;
const HERO_RADIUS: f32 = 9.3;
const NEAR_RADIUS: f32 = 20.0;
const DIG_RANGE: f32 = 24.0;
const DIG_DAMAGE: i32 = 15;
const BLAST_DAMAGE: i32 = 9;

/// `MentalState`.
#[derive(Clone, Copy, PartialEq)]
enum Mood {
    Idle,
    Suspicious,
    Alerted,
}

enum Act {
    Wait(f32),
    Look,
    Turn(f32),
    /// The place it flies to, and the time it has for it.
    Go(Vec2, f32),
}

struct Dive {
    delay: f32,
    speed: f32,
    /// `divingTarget`.
    prey: Vec2,
    /// `currentAngle` and `targetAngle`: from the way up to the right.
    angle: f32,
    goal: f32,
    /// `seekCounter`, `seekSpeedCurrent`, `sinCounter`, and `sinM`.
    seek: f32,
    turning: f32,
    phase: f32,
    wobble: f32,
    /// The way back out of a zone of Mr. Anderbro, and `unHoldDelay`.
    returned: Option<(Reversal, f32)>,
}

#[derive(Component)]
pub struct LostSoul {
    hp: i32,
    mood: Mood,
    flies: bool,
    take_off: f32,
    plan: VecDeque<Act>,
    /// `suspciousThinkCount` and `lastFlyingRow`.
    thoughts: u32,
    last_row: i32,
    /// `lastSeenPlayerPos`, and `divePositionCounter` since then.
    prey: Vec2,
    rise: f32,
    greeting: Option<f32>,
    dive: Option<Dive>,
    lying: f32,
    /// `forcedFlyingVelocity` and `forcedFlyingInDirectionTime`.
    flight: Option<(Vec2, f32)>,
    /// Time of the frames, and up to the next flame.
    anim: f32,
    flame: f32,
}

/// The body of a soul, and the time since its death.
#[derive(Component, Default)]
pub struct DeadSoul(f32);

/// A soul goes off here.
#[derive(Component)]
pub struct SoulBlast {
    spares_hero: bool,
}

pub fn go_off(commands: &mut Commands, feet: Vec2, spares_hero: bool) {
    let tf = Transform::from_translation(feet.extend(0.0));
    commands.spawn((SoulBlast { spares_hero }, tf));
}

impl LostSoul {
    /// An unhurt one: in the air of a level, or out of a soul catcher.
    pub fn new(hp: i32, is_alerted: bool) -> Self {
        Self {
            hp,
            mood: if is_alerted {
                Mood::Alerted
            } else {
                Mood::Suspicious
            },
            flies: !is_alerted,
            take_off: TAKE_OFF_DELAY,
            plan: VecDeque::new(),
            thoughts: 0,
            last_row: -1,
            prey: Vec2::ZERO,
            rise: 0.0,
            greeting: None,
            dive: None,
            lying: 0.0,
            flight: None,
            anim: 0.0,
            flame: 0.0,
        }
    }

    /// `FlyInDirection` out of the mouth of a bone worm or a turret. He dives
    /// after that `time`.
    pub fn spat(hp: i32, vel: Vec2, time: f32) -> Self {
        Self {
            flies: true,
            flight: Some((vel, time)),
            ..Self::new(hp, true)
        }
    }

    #[cfg(test)]
    pub fn is_alerted(&self) -> bool {
        self.mood == Mood::Alerted
    }

    fn fall(&mut self) {
        self.flight = None;
        self.flies = false;
        self.dive = None;
    }

    /// `LostSoulAI.DoSuspiciousThink`.
    fn think(&mut self, grid: &TerrainGrid, feet: Vec2, seed: f32) {
        self.thoughts += 1;
        self.plan.extend([Act::Wait(0.3), Act::Look]);
        if self.thoughts > 2
            && chance(seed) > 0.3
            && let Some((col, row)) = self.next_cell(grid, feet, chance(seed + 1.0))
        {
            let to = Vec2::new(col as f32 * TILE, row as f32 * TILE + 4.0);
            let side = (to.x - feet.x).signum();
            let way = [Act::Turn(side), Act::Wait(0.1), Act::Go(to, FLIGHT_TIME)];
            self.plan.extend(way);
            self.last_row = row;
        }
        self.plan.extend([Act::Wait(0.2), Act::Look]);
    }

    /// `SetupAvailableGridPoints` and `GetNewGridPoint`.
    fn next_cell(&self, grid: &TerrainGrid, feet: Vec2, pick: f32) -> Option<(i32, i32)> {
        let (col, row) = (cell_of(feet.x), cell_of(feet.y));
        let middle = |col: i32, row: i32| Vec2::new(col as f32, row as f32) * TILE;
        let cells = [(-1, 0), (-1, 1), (1, 0), (1, 1)]
            .map(|(side, up)| (side, col + side, row + up))
            .into_iter()
            .filter(|&(side, to, up)| {
                let (from, way) = (middle(col, row), middle(to, up) - middle(col, row));
                !grid.is_solid(to, up)
                    && !grid.is_solid(to + side, up)
                    && raycast_solid_terrain(grid, from, way, way.length()).is_none()
            })
            .map(|(_, col, row)| (col, row));
        let cells: Vec<_> = cells.collect();
        let new: Vec<_> = cells.iter().filter(|c| c.1 != self.last_row).collect();
        let pick = |count: usize| (pick * count as f32) as usize;
        match new.len() {
            0 => cells.get(pick(cells.len())).copied(),
            count => new.get(pick(count)).map(|&&cell| cell),
        }
    }

    /// `HellLostSoul.StartDiving`.
    fn dive(&mut self, feet: Vec2, speed: f32) {
        let mut dive = Dive {
            delay: DIVE_DELAY,
            speed,
            prey: self.prey,
            angle: if self.prey.x > feet.x {
                FIRST_ANGLE
            } else {
                -FIRST_ANGLE
            },
            goal: 0.0,
            seek: 0.0,
            turning: 0.0,
            phase: 0.0,
            wobble: 0.0,
            returned: None,
        };
        dive.aim(feet);
        dive.turn(0.5);
        self.dive = Some(dive);
    }

    fn cell(&self, mook: &Mook, is_dancing: bool) -> (usize, usize) {
        let frame = |time: f32| (self.anim / time) as usize;
        let vel = mook.vel;
        match &self.dive {
            Some(dive) if dive.delay <= 0.0 => {
                let way = vel.y.atan2(vel.x.abs()) / PI + 0.5;
                return (9 - (way * 9.99) as usize, 13);
            }
            _ if mook.grounded => return (frame(0.0667) % 4, 0),
            _ if !self.flies => return (frame(0.033).min(if vel.y > 20.0 { 2 } else { 7 }), 2),
            _ if is_dancing && vel.y.abs() < 16.0 => return (frame(0.03) % 7, 14),
            _ => {}
        }
        let steps = [60.0, 30.0, 10.0, -10.0, -30.0, -50.0, -70.0];
        let col = steps.iter().filter(|&&step| vel.y <= step).count();
        (col, 9 + frame(0.033) % 4)
    }
}

impl Dive {
    /// `CalculateSeek`.
    fn aim(&mut self, feet: Vec2) {
        let way = self.prey - feet;
        self.goal = way.x.atan2(way.y);
    }

    fn turn(&mut self, step: f32) {
        if self.goal > self.angle + PI {
            self.angle += TAU;
        } else if self.goal < self.angle - PI {
            self.angle -= TAU;
        }
        self.angle += (self.goal - self.angle) * step.min(1.0);
    }

    /// `CalculateDiveMovement`.
    fn fly(&mut self, feet: Vec2, hero: Option<Vec2>, dt: f32) -> Vec2 {
        self.prey = hero.unwrap_or(self.prey);
        self.seek += dt;
        if self.seek > 0.1 {
            self.seek -= 0.1;
            self.aim(feet);
        }
        self.phase += WOBBLE_SPEED * dt;
        self.wobble += (1.0 - self.wobble) * 5.0 * dt;
        self.turning += (TURNING - self.turning) * 3.0 * dt;
        self.turn(self.turning * dt);
        let angle = self.angle + self.phase.sin() * WOBBLE * self.wobble;
        let vel = Vec2::new(angle.sin(), angle.cos()) * self.speed;
        self.speed = (self.speed + DIVE_GROWTH * dt).min(DIVE_MAX_SPEED);
        vel
    }
}

/// `AddSpeedUp`, `AddSpeedDown`, and `RunAirFriction` without gravity.
fn steer(vel: Vec2, input: Vec2, speed: f32, dt: f32) -> Vec2 {
    let slower = 1.0 - 4.0 * dt;
    let x = match input.x {
        0.0 => vel.x * slower,
        side => side * speed,
    };
    let y = match input.y {
        0.0 => vel.y * slower,
        side => {
            let mut rise = vel.y * side + speed * 2.0 * dt;
            if rise < speed * 0.5 {
                rise += speed * 2.6 * dt;
            }
            rise.min(speed) * side
        }
    };
    Vec2::new(x, y)
}

/// `HeroController.CanSeePlayer` of somebody below, and `FullyAlert`.
fn sees(grid: &TerrainGrid, feet: Vec2, side: f32, hero: Vec2) -> bool {
    let way = hero - feet;
    way.x * side > -5.0
        && way.x.abs() < SIGHT.x
        && way.y < 0.0
        && (way.y - 10.0).abs() <= SIGHT.y
        && raycast_solid_terrain(grid, feet + Vec2::new(0.0, 6.0), way, way.length()).is_none()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly_souls(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<LostSoul>)>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut souls: Query<
        (
            Entity,
            &mut LostSoul,
            &mut Mook,
            &MookExtra,
            &mut Transform,
            &mut Sprite,
            Has<ThrownMook>,
        ),
        Without<Player>,
    >,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    let hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let zones = clock.buffs.as_deref();
    let zones = zones.map_or(&[][..], |b| &b.return_zones);
    let hero = hero.feet();
    let camera = cameras.single().ok();
    for (entity, mut soul, mut mook, ex, mut tf, mut sprite, is_thrown) in &mut souls {
        if !mook.alive {
            continue;
        }
        let feet = feet_of(&tf, OFFSET_Y);
        let is_near = |margin: Vec2| {
            camera.is_none_or(|camera| {
                let away = (feet - camera.translation.truncate()).abs();
                away.cmple(view_half(camera) + margin).all()
            })
        };
        if soul.flies && soul.dive.is_none() && !is_near(SLEEP_MARGIN) {
            continue;
        }
        let seed = time.elapsed_secs() + feet.x;

        let is_hurt = ex.hp < soul.hp;
        soul.hp = ex.hp;
        if is_hurt {
            // `AlienMosquito.Damage`.
            emit_sfx(&mut sfx, Sfx::LostSoulHit);
            if !is_thrown && !mook.grounded {
                commands.entity(entity).insert(ThrownMook::knocked());
                soul.fall();
            }
        }
        soul.flame -= dt;
        if soul.flame <= 0.0 && soul.dive.is_none() {
            soul.flame = 0.05;
            let spread = Vec2::new(chance(seed), chance(seed + 1.0)) * 10.0 - 5.0;
            let pos = feet + Vec2::new(0.0, 14.0) + spread;
            emit_vfx(&mut vfx, VfxEvent::BackFlame { pos });
        }
        if is_thrown {
            soul.fall();
            continue;
        }

        let is_dancing = ex.dance > 0.0;
        let is_scared = ex.panic > 0.0 || ex.burning > 0.0;
        if mook.stun > 0.0 || is_scared {
            soul.fall();
            soul.mood = Mood::Idle;
        }
        let mut input = Vec2::ZERO;
        if let Some(left) = &mut soul.greeting {
            *left -= dt;
            if *left <= 0.0 {
                soul.greeting = None;
                emit_sfx(&mut sfx, MookKind::LostSoul.voice(Sfx::MookAlert));
                let pos = feet + Vec2::new(0.0, 28.0);
                emit_vfx(&mut vfx, VfxEvent::AlertBubble { pos });
            }
        }
        if is_dancing {
            soul.dive = None;
            soul.flies = true;
        } else if soul.mood != Mood::Idle {
            if soul.take_off > 0.0 {
                soul.take_off -= dt;
            } else if !soul.flies {
                soul.flies = true;
                mook.vel.y = TAKE_OFF_SPEED;
            }
        }
        if let Some((_, left)) = &mut soul.flight {
            *left -= dt;
            if *left <= 0.0 {
                // `ForceStartDiving`.
                soul.flight = None;
                soul.prey = hero.unwrap_or(soul.prey);
                soul.dive(feet, if hard { HARD_DIVE_SPEED } else { DIVE_SPEED });
                if let Some(dive) = &mut soul.dive {
                    dive.delay = 0.0;
                }
                emit_sfx(&mut sfx, Sfx::LostSoulCharge);
            }
        } else if is_dancing || soul.dive.is_some() {
            // He does not think.
        } else if soul.mood == Mood::Alerted {
            // `LostSoulAI.PrepareToDive`.
            soul.rise += dt;
            let ceiling = raycast_solid_terrain(&grid, feet, Vec2::Y, 3.0 * TILE);
            if soul.prey.y - feet.y > -128.0 && ceiling.is_none() {
                input.y = 1.0;
            }
            if soul.rise >= RISE_TIME {
                soul.prey = hero.unwrap_or(soul.prey);
                soul.dive(feet, if hard { HARD_DIVE_SPEED } else { DIVE_SPEED });
                emit_sfx(&mut sfx, Sfx::LostSoulCharge);
            }
        } else if soul.mood == Mood::Suspicious {
            match soul.plan.front_mut() {
                Some(Act::Wait(left)) => {
                    *left -= dt;
                    if *left <= 0.0 {
                        soul.plan.pop_front();
                    }
                }
                Some(&mut Act::Turn(side)) => {
                    mook.facing = side;
                    soul.plan.pop_front();
                }
                Some(Act::Go(to, left)) => {
                    let way = *to - feet;
                    *left -= dt;
                    if *left <= 0.0 || way.abs().cmplt(Vec2::splat(8.0)).all() {
                        soul.plan.pop_front();
                    } else {
                        let step = |way: f32| if way.abs() > 3.0 { way.signum() } else { 0.0 };
                        input = Vec2::new(step(way.x), step(way.y));
                    }
                }
                Some(Act::Look) => {
                    soul.plan.pop_front();
                    let prey = hero.filter(|&hero| sees(&grid, feet, mook.facing, hero));
                    if let Some(prey) = prey.filter(|_| is_near(LOOK_MARGIN)) {
                        soul.mood = Mood::Alerted;
                        soul.prey = prey;
                        soul.greeting = Some(GREETING_DELAY);
                        soul.plan.clear();
                    }
                }
                None => soul.think(&grid, feet, seed),
            }
        }

        let (mut dives, mut is_returned) = (false, false);
        if let Some(dive) = &mut soul.dive {
            if dive.delay > 0.0 {
                dive.delay -= dt;
                mook.vel *= 1.0 - 13.0 * dt;
            } else {
                dives = true;
                if dive.returned.is_none()
                    && let Some(zone) = ReturnZone::find(zones, feet)
                {
                    let way_back = Reversal::new(mook.vel * -2.5, zone, chance(seed));
                    dive.returned = Some((way_back, 0.4 + 0.4 * chance(seed + 1.0)));
                    mook.vel *= 0.7;
                }
                if let Some((way_back, left)) = &mut dive.returned {
                    is_returned = true;
                    let hangs = way_back.hangs(zones, dt);
                    mook.vel = way_back.steer(mook.vel, hangs, 19.0, dt);
                    if !hangs {
                        *left -= dt;
                    }
                    if *left < 0.0 {
                        // `Blind`: it falls from the next frame on.
                        mook.stun = 9.0;
                    }
                } else {
                    mook.vel = dive.fly(feet, hero, dt);
                }
            }
        } else if let Some((vel, _)) = soul.flight {
            mook.vel = vel;
        } else if soul.flies {
            let speed = match soul.mood {
                Mood::Alerted => SPEED * ALERTED,
                _ => SPEED,
            };
            mook.vel = steer(mook.vel, input, speed, dt);
        } else {
            if is_scared {
                mook.facing = if ex.panic_dir < 0.0 { -1.0 } else { 1.0 };
                mook.vel.x = PANIC_SPEED * mook.facing;
            } else if mook.grounded {
                mook.vel.x = 0.0;
            }
            mook.vel.y = (mook.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
        }
        let vel = mook.vel;
        if (soul.flies || dives) && vel.x != 0.0 {
            mook.facing = vel.x.signum();
        }
        let (moved, hit_x, hit_y) = move_and_collide(&grid, feet, MOOK_HALF, vel * dt);
        tf.translation.x = moved.x;
        tf.translation.y = moved.y + OFFSET_Y;
        if dives {
            // A flame per 3 px of the way.
            soul.flame += feet.distance(moved);
            while soul.flame > 3.0 {
                soul.flame -= 3.0;
                let pos = moved + Vec2::new(0.0, 14.0);
                emit_vfx(&mut vfx, VfxEvent::BackFlame { pos });
            }
        }

        let was_grounded = mook.grounded;
        mook.grounded = hit_y && vel.y < 0.0 && !soul.flies && !dives;
        if hit_y {
            mook.vel.y = 0.0;
        }
        if mook.grounded != was_grounded {
            soul.anim = 0.0;
        }
        if mook.grounded && !is_scared {
            soul.lying += dt;
        }
        // `AlienMosquito.RunDiving` and `CanHitEnemyInDive`.
        let point = moved + vel.normalize_or_zero() * 4.0;
        let size = MookKind::Regular.unit_size();
        let strikes = |hero: Vec2| unit_in_reach(point, Vec2::splat(3.0), hero, size);
        let is_low = grid.is_solid(cell_of(moved.x), cell_of(moved.y - 2.0));
        let meets_hero = !is_returned && hero.is_some_and(strikes);
        let crashes = dives && (hit_x || hit_y || is_low || meets_hero);
        if crashes || soul.lying > LYING_TIME || moved.y < -3.0 * TILE {
            mook.alive = false;
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            go_off(&mut commands, moved, false);
            continue;
        }
        soul.anim += dt;
        let (col, row) = soul.cell(&mook, is_dancing);
        sprite.rect = Some(frame_rect(col, row, CELL));
        sprite.flip_x = mook.facing < 0.0;
    }
}

/// `HellLostSoul.MakeEffects`, 0.4 s after the death of a soul or at once.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn burst_souls(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    blasts: Query<(Entity, &SoulBlast, &Transform)>,
    mut bodies: Query<(Entity, &mut DeadSoul, &MookCorpse, &Transform, Has<Impaled>)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let mut places = vec![];
    for (entity, blast, tf) in &blasts {
        commands.entity(entity).try_despawn();
        places.push((tf.translation.truncate(), blast.spares_hero));
    }
    for (entity, mut soul, body, tf, is_impaled) in &mut bodies {
        soul.0 += dt;
        // `AlienMosquito.Gib` makes it a friend of the hero.
        let is_torn = body.hp < gore::BURSTS_BELOW;
        if is_torn || soul.0 >= LYING_TIME && (body.grounded || is_impaled) {
            commands.entity(entity).try_despawn();
            places.push((body.feet(tf), is_torn));
        }
    }
    for (feet, spares_hero) in places {
        damage_ground_range(&mut grid, &mut fb, feet, DIG_RANGE, DIG_DAMAGE);
        if let Some(booms) = fb.booms.as_deref_mut() {
            // This is the throw of the third `ExplodeUnits`. In the original no blast throws
            // a hero from 22.3 to 36 px away (`knockFriendlies`); here there is no such gap.
            booms.write(Explosion {
                pos: feet,
                radius: NEAR_RADIUS,
                damage: BLAST_DAMAGE,
                throw: HeroThrow::new(55.2, 500.0, 300.0).raised(3.0),
            });
        }
        if let Some(booms) = enemy_booms.as_deref_mut()
            && !spares_hero
        {
            booms.write(EnemyExplosion {
                pos: feet + Vec2::new(0.0, 3.0),
                radius: HERO_RADIUS,
                damage: BLAST_DAMAGE,
            });
        }
        if let Some(shake) = fb.shake.as_deref_mut() {
            shake.add(1.0);
        }
        let blood = VfxEvent::Blood {
            kind: MookKind::LostSoul,
            pos: feet + Vec2::new(0.0, 6.0),
            count: 5,
            force: 50.0,
            vel: Vec2::ZERO,
        };
        emit_vfx(&mut fb.vfx, blood);
        for (entity, mut mook, mut ex, tf) in &mut mooks {
            let size = ex.kind.unit_size();
            let way = feet_of(tf, ex.kind.frame_dims().2) + Vec2::new(0.0, size.y * 0.5) - feet;
            // The explosion above strikes the nearer ones.
            if !mook.alive || way.length() <= NEAR_RADIUS || way.length() > UNIT_RADIUS {
                continue;
            }
            let force = way.normalize_or_zero() * 200.0 + Vec2::new(0.0, 300.0);
            batter_mook(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                (entity, &mut mook, &mut ex, tf),
                BLAST_DAMAGE,
                force,
            );
        }
    }
}
