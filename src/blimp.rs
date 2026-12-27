//! Blimps (`MookBlimpAuto`): they hang in the air and drop troopers. A shot one
//! burns, sinks, and explodes on the ground.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, ThrownMook, feet_of, spawn_mook_with_vel,
    spawn_parachute,
};
use crate::flame_worm::{enemy_step, strike_all};
use crate::hanging::chance;
use crate::parallax::ParallaxCamera;
use crate::player::bros::damage_ground_range;
use crate::player::{EnemyExplosion, Player, PlayerFeedback, Z_PLAYER, raycast_solid_terrain};
use crate::terrain::{OneWayPlatform, OneWayPlatforms, TerrainGrid, move_and_collide};
use crate::triggers::view_half;
use crate::vehicles::{Armor, THINK_MARGIN, blow_up, is_near};
use crate::vfx::{VfxEvent, emit_vfx};

const HEALTH: i32 = 24;
const BALLOON_CELL: Vec2 = Vec2::new(128.0, 64.0);
const BALLOON_AT: Vec2 = Vec2::new(0.0, 64.0);
/// The columns of the balloon: hurt, and the first and the last of the fire.
const HURT: usize = 1;
const FIRE: (usize, usize) = (2, 13);
const FIRE_FRAME_TIME: f32 = 0.05;
const HURT_TIME: f32 = 0.0334;
/// The two halves of the gondola with the riders between them.
const GONDOLA_CELL: Vec2 = Vec2::new(78.0, 50.0);
const GONDOLA_AT: Vec2 = Vec2::new(0.0, 21.0);
const BACK_TOP: f32 = 108.0;
const FRONT_TOP: f32 = 60.0;
const GONDOLA_LEFT: f32 = 16.0;
/// `destroyedLeftPixelPosition`.
const BURNT_LEFT: f32 = 256.0;

/// `Balloon Damageable` and `Colliders Bottom`.
const SHELLS: [(Vec2, Vec2); 2] = [
    (Vec2::new(0.0, 66.0), Vec2::new(52.0, 20.0)),
    (Vec2::new(0.0, 7.0), Vec2::new(24.5, 4.0)),
];
/// `Colliders` and `Colliders Bottom`: the tops, and half of their widths.
const PLATFORMS: [(f32, f32); 2] = [(89.0, 42.0), (11.0, 24.5)];
/// The shots above this height tear the cloth.
const CLOTH: f32 = 16.0;

const BOB: f32 = 8.0;
const BOB_RATE: f32 = 4.0;
/// `sightRangeX` and `sightRangeY`.
const SIGHT: Vec2 = Vec2::new(80.0, 600.0);
const EYE: Vec2 = Vec2::new(0.0, 10.0);
const BUBBLE: Vec2 = Vec2::new(1.0, 47.0);
const LOOK_PAUSE: f32 = 0.33;
/// `attackTime`, and the two pauses of `DoAlertedThink`.
const VOLLEY: f32 = 1.75;
const REST: f32 = 2.3;
/// `mookSpawnInterval`.
const DROP_PAUSE: f32 = 0.8;
const HATCH: Vec2 = Vec2::new(20.0, 19.2);

/// `ShakeBeforeFalling`.
const SHAKE_TIME: f32 = 0.3;
const FALL_ACCEL: f32 = 100.0;
const MAX_FALL: f32 = 60.0;
const SKID: Vec2 = Vec2::new(24.0, 2.0);
const BLAST_PAUSE: f32 = 0.3;
const FLAME_PAUSE: f32 = 0.035;
/// `RunExploding`: how many fall out of a burning one.
const LAST_TROOPERS: u32 = 10;
/// `Gib`.
const BLAST_DAMAGE: i32 = 45;
const BLAST_REACH: f32 = 70.0;
const DIG: (f32, i32) = (64.0, 25);
/// The balloon is out of the map here.
const OUT_OF_MAP: f32 = -200.0;

/// `Mook.parachuteDelay`, and the least height.
const PARACHUTE_DELAY: f32 = 0.6;
const PARACHUTE_HEIGHT: f32 = 32.0;

enum State {
    /// The time up to the next look.
    Looks(f32),
    Fires(f32),
    Rests(f32),
    /// The time since the death, and the speed.
    Falls {
        time: f32,
        speed: f32,
    },
}

#[derive(Component)]
pub struct Blimp {
    pub feet: Vec2,
    pub armor: Armor,
    /// `targetY` and `bobCounter`.
    height: f32,
    bob: f32,
    state: State,
    /// `willDescendAutomaticallyOnce`: the picture has not reached it yet.
    is_fresh: bool,
    /// `fireCounter` and `spawnCount`.
    clock: f32,
    dropped: u32,
    hurt: f32,
    balloon: Entity,
    gondola: [(Entity, f32); 2],
}

/// A trooper who opens his parachute a little later (`SetCanParachute`).
#[derive(Component)]
pub struct LateParachute(f32);

pub fn spawn_blimp(commands: &mut Commands, sprites: &DoodadSprites, feet: Vec2, z: f32) -> Entity {
    let at = Transform::from_translation(feet.extend(z));
    let blimp = commands.spawn((at, Visibility::default())).id();
    let mut part = |image: &Handle<Image>, rect: Rect, at: Vec2, z: f32| {
        let sprite = Sprite {
            image: image.clone(),
            rect: Some(rect),
            ..default()
        };
        let at = Transform::from_translation(at.extend(z));
        commands.spawn((sprite, at, ChildOf(blimp))).id()
    };
    let front = Z_PLAYER + 1.0 - z;
    let balloon = part(&sprites.blimp_balloon, balloon_rect(0), BALLOON_AT, 0.002);
    let gondola = [(BACK_TOP, 0.001), (FRONT_TOP, front)].map(|(top, z)| {
        let rect = gondola_rect(GONDOLA_LEFT, top);
        (part(&sprites.blimp, rect, GONDOLA_AT, z), top)
    });
    commands.entity(blimp).insert(Blimp {
        feet,
        armor: Armor::new(HEALTH),
        height: feet.y,
        bob: 0.0,
        state: State::Looks(0.0),
        is_fresh: true,
        clock: 0.0,
        dropped: 0,
        hurt: 0.0,
        balloon,
        gondola,
    });
    blimp
}

fn balloon_rect(col: usize) -> Rect {
    let corner = Vec2::new(col as f32 * BALLOON_CELL.x, 0.0);
    Rect::from_corners(corner, corner + BALLOON_CELL)
}

fn gondola_rect(left: f32, top: f32) -> Rect {
    let corner = Vec2::new(left, top);
    Rect::from_corners(corner, corner + GONDOLA_CELL)
}

/// Whether a clock with this pause has struck within the last `dt`.
fn strikes(time: f32, dt: f32, pause: f32) -> bool {
    (time / pause) as u32 != ((time - dt).max(0.0) / pause) as u32
}

impl Blimp {
    fn burns(&self) -> bool {
        matches!(self.state, State::Falls { .. })
    }

    fn shells(&self) -> [Shell; 2] {
        SHELLS.map(|(center, half)| Shell {
            center: self.feet + center,
            half,
            round: 0.0,
        })
    }

    /// `MookBlimpAI`. `sees` is asked only when it looks around. True when it
    /// meets the hero.
    fn think(&mut self, dt: f32, sees: impl Fn(&Self) -> bool) -> bool {
        match &mut self.state {
            State::Looks(left) => {
                *left -= dt;
                if *left <= 0.0 {
                    *left += LOOK_PAUSE;
                    if sees(self) {
                        self.is_fresh = false;
                        self.state = State::Fires(VOLLEY);
                        return true;
                    }
                }
            }
            State::Fires(left) => {
                *left -= dt;
                self.clock += dt;
                if *left <= 0.0 {
                    self.state = State::Rests(REST);
                }
            }
            State::Rests(left) => {
                *left -= dt;
                self.dropped = 0;
                if *left <= 0.0 {
                    self.state = State::Looks(0.0);
                }
            }
            State::Falls { .. } => {}
        }
        false
    }

    /// `FireWeapon`: the feet and the speed of the next trooper.
    fn drop_one(&mut self) -> Option<(Vec2, Vec2)> {
        if self.clock <= DROP_PAUSE {
            return None;
        }
        self.clock -= DROP_PAUSE;
        self.dropped += 1;
        let side = if self.dropped % 2 == 1 { 1.0 } else { -1.0 };
        let speed = if self.dropped % 4 <= 1 { 37.0 } else { 47.0 };
        let (push, lift) = if self.burns() {
            (1.4, 190.0)
        } else {
            (1.0, 220.0)
        };
        let vel = Vec2::new(side * speed * push, lift + speed * 2.0);
        Some((self.feet + Vec2::new(side * HATCH.x, HATCH.y), vel))
    }

    /// `RunExploding` and `RunFlameTrail`.
    fn burn(&self, fb: &mut PlayerFeedback, time: f32, dt: f32) {
        let random = |seed: f32| chance(time + seed);
        if strikes(time, dt, BLAST_PAUSE) {
            let pos = self.feet + Vec2::new(random(0.0) * 64.0 - 32.0, 32.0);
            emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius: 16.0 });
            emit_sfx(&mut fb.sfx, Sfx::Explosion);
        }
        if strikes(time, dt, FLAME_PAUSE) {
            let ways = [
                Vec2::new(-20.0 - random(0.1) * 20.0, 38.0 + random(0.2) * 20.0),
                Vec2::new(-20.0 + random(0.3) * 40.0, 28.0 + random(0.4) * 30.0),
                Vec2::new(20.0 + random(0.5) * 20.0, 38.0 + random(0.6) * 20.0),
            ];
            for way in ways {
                let pos = self.feet + way;
                emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos });
            }
        }
    }

    fn balloon_frame(&self) -> usize {
        match self.state {
            State::Falls { time, .. } => (FIRE.0 + (time / FIRE_FRAME_TIME) as usize).min(FIRE.1),
            _ if self.hurt > 0.0 => HURT,
            _ => 0,
        }
    }
}

fn tear_cloth(fb: &mut PlayerFeedback, pos: Vec2, spread: f32, force: f32, count: u8) {
    let shreds = VfxEvent::Dots {
        color: Color::srgb(0.42, 0.29, 0.18),
        pos,
        spread: Vec2::splat(spread),
        force,
        vel: Vec2::new(0.0, 15.0),
        count,
    };
    emit_vfx(&mut fb.vfx, shreds);
}

/// The blows to the blimps.
pub fn strike_blimps(mut blows: Blows, mut blimps: Query<&mut Blimp>) {
    let mut blimps: Vec<_> = blimps.iter_mut().collect();
    let shells: Vec<_> = blimps.iter().flat_map(|blimp| blimp.shells()).collect();
    for (i, damage, at) in blows.places(&shells) {
        let blimp = &mut blimps[i / SHELLS.len()];
        if i % SHELLS.len() == 0 {
            emit_sfx(&mut blows.fb.sfx, Sfx::BalloonTear);
        }
        if at.y > blimp.feet.y + CLOTH {
            let count = 2 * (2 + damage / 4).clamp(0, 20) as u8;
            tear_cloth(&mut blows.fb, at, 3.0, 25.0, count);
        }
        if !blimp.burns() {
            blimp.armor.take(damage);
            blimp.hurt = HURT_TIME;
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly_blimps(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<Blimp>)>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut blimps: Query<(Entity, &mut Blimp, &mut Transform), (Without<Player>, Without<Mook>)>,
    mut parts: Query<&mut Sprite>,
) {
    let (Some(dt), Ok(view), Some(sprites)) =
        (enemy_step(&fb, &time), cameras.single(), sprites.as_deref())
    else {
        return;
    };
    let hero = hero.feet();
    for (entity, mut blimp, mut tf) in &mut blimps {
        blimp.armor.cool(dt);
        blimp.hurt -= dt;
        if blimp.armor.hp <= 0 && !blimp.burns() {
            blimp.state = State::Falls {
                time: 0.0,
                speed: 0.0,
            };
            (blimp.clock, blimp.dropped) = (-1.0, 0);
            for (half, top) in blimp.gondola {
                if let Ok(mut sprite) = parts.get_mut(half) {
                    sprite.rect = Some(gondola_rect(BURNT_LEFT, top));
                }
            }
            blow_up(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                Some(sprites),
                &mut mooks,
                blimp.feet,
            );
        }

        let mut shake = 0.0;
        if let State::Falls { time, speed } = &mut blimp.state {
            *time += dt;
            let time = *time;
            let mut step = 0.0;
            if time < SHAKE_TIME {
                shake = (time * 60.0).sin() * 1.5;
            } else {
                *speed = (*speed + FALL_ACCEL * dt).min(MAX_FALL);
                step = *speed * dt;
            }
            let fall = Vec2::new(0.0, -step);
            let (feet, _, lands) = move_and_collide(&grid, blimp.feet, SKID, fall);
            blimp.feet = feet;
            blimp.burn(&mut fb, time, dt);
            if blimp.dropped < LAST_TROOPERS {
                // Two timers run there.
                blimp.clock += dt * 2.0;
            }
            if lands {
                explode(
                    &mut commands,
                    &mut grid,
                    &mut fb,
                    &mut enemy_booms,
                    sprites,
                    &mut mooks,
                    hero,
                    feet,
                );
            }
            if lands || feet.y < OUT_OF_MAP {
                commands.entity(entity).try_despawn();
                continue;
            }
        } else {
            blimp.bob += dt;
            let goal = blimp.height + blimp.bob.sin() * BOB;
            blimp.feet.y += (goal - blimp.feet.y) * dt * BOB_RATE;
            let sees = |blimp: &Blimp| {
                let edge = view.translation.x + view_half(view).x;
                let eye = blimp.feet + EYE;
                blimp.is_fresh && edge > blimp.feet.x
                    || hero.is_some_and(|hero| {
                        let way = hero + EYE - eye;
                        way.abs().cmplt(SIGHT).all()
                            && raycast_solid_terrain(&grid, eye, way, way.length()).is_none()
                    })
            };
            if is_near(view, blimp.feet, THINK_MARGIN) && blimp.think(dt, sees) {
                let pos = blimp.feet + BUBBLE;
                emit_vfx(&mut fb.vfx, VfxEvent::AlertBubble { pos });
                emit_sfx(&mut fb.sfx, Sfx::MookAlert);
            }
        }

        if let Some((feet, vel)) = blimp.drop_one() {
            let kind = MookKind::Regular;
            let trooper =
                spawn_mook_with_vel(&mut commands, sprites, feet, vel, kind, false, false);
            let mut trooper = commands.entity(trooper);
            trooper.insert(ThrownMook::rolling());
            if !blimp.burns() {
                trooper.insert(LateParachute(PARACHUTE_DELAY));
            }
        }
        (tf.translation.x, tf.translation.y) = (blimp.feet.x + shake, blimp.feet.y);
        if let Ok(mut sprite) = parts.get_mut(blimp.balloon) {
            sprite.rect = Some(balloon_rect(blimp.balloon_frame()));
        }
    }
}

/// `ExplodeBlimp`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn explode(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: &DoodadSprites,
    mooks: &mut Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    hero: Option<Vec2>,
    at: Vec2,
) {
    damage_ground_range(grid, fb, at, DIG.0, DIG.1);
    strike_all(
        commands,
        fb,
        enemy_booms,
        Some(sprites),
        mooks,
        hero,
        (BLAST_DAMAGE, Vec2::new(0.0, 300.0)),
        |kind, feet| {
            let middle = feet + Vec2::new(0.0, kind.unit_size().y * 0.5);
            middle.distance(at) < BLAST_REACH
        },
    );
    let blasts = [
        (0.0, 8.0, 64.0),
        (-40.0, 32.0, 40.0),
        (0.0, 32.0, 40.0),
        (40.0, 32.0, 40.0),
    ];
    for (x, y, radius) in blasts {
        let pos = at + Vec2::new(x, y);
        emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius });
    }
    let flash = VfxEvent::HotFlash {
        pos: at,
        strength: 0.33,
    };
    emit_vfx(&mut fb.vfx, flash);
    for x in [-20.0, 20.0] {
        tear_cloth(fb, at + Vec2::new(x, 32.0), 32.0, 120.0, 40);
    }
    emit_sfx(&mut fb.sfx, Sfx::Explosion);
    if let Some(camera) = fb.shake.as_deref_mut() {
        camera.add(0.5);
    }
}

/// The platforms move with the blimps.
pub fn lay_blimp_platforms(
    blimps: Query<&Blimp>,
    platforms: Option<ResMut<OneWayPlatforms>>,
    mut laid: Local<Vec<OneWayPlatform>>,
) {
    let Some(mut platforms) = platforms else {
        return;
    };
    if blimps.is_empty() && laid.is_empty() {
        return;
    }
    platforms.0.retain(|platform| !laid.contains(platform));
    *laid = blimps
        .iter()
        .flat_map(|blimp| {
            PLATFORMS.map(|(top, half)| OneWayPlatform {
                min_x: blimp.feet.x - half,
                max_x: blimp.feet.x + half,
                top: blimp.feet.y + top,
                is_floor: false,
            })
        })
        .collect();
    platforms.0.extend_from_slice(&laid);
}

/// `Mook.CheckForParachute`.
pub fn open_parachutes(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    fb: PlayerFeedback,
    mut troopers: Query<(
        Entity,
        &mut LateParachute,
        &mut Mook,
        &mut MookExtra,
        &Transform,
    )>,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    for (entity, mut parachute, mut mook, mut ex, tf) in &mut troopers {
        parachute.0 -= dt;
        if parachute.0 > 0.0 {
            continue;
        }
        commands.entity(entity).remove::<LateParachute>();
        let feet = feet_of(tf, ex.kind.frame_dims().2);
        let ground = raycast_solid_terrain(&grid, feet, Vec2::NEG_Y, PARACHUTE_HEIGHT);
        if mook.alive && ex.hp >= ex.kind.health() && ground.is_none() {
            ex.parachute = Some(spawn_parachute(&mut commands, &sprites, entity, tf));
            ex.was_grounded = false;
            mook.vel.x *= 0.5;
            commands.entity(entity).remove::<ThrownMook>();
        }
    }
}
