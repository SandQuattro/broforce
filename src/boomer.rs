//! The boomer of Hell (`MookHellBoomer`, `BoomerAI`): he vomits acid at the
//! hero, and his body bursts into bombers and maggots.

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::acid::Acid;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, EnemyClock, Mook, MookExtra, MookKind, ThrownMook, Z_ENEMY_BULLET, feet_of,
    frame_rect, spawn_mook_with_vel, unit_in_reach,
};
use crate::hanging::{cell_of, chance, is_frozen};
use crate::level::LevelData;
use crate::maggots::spawn_maggots;
use crate::parallax::TILE;
use crate::player::bros::seth_brondle::{SlimeEnv, slime_damage_cell};
use crate::player::{
    EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y,
    raycast_solid_terrain,
};
use crate::terrain::{
    PendingBlockCollapse, PendingBridgeCollapse, TerrainDirty, TerrainGrid, TerrainHealth,
    sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

/// Width and height of a cell of his sheet.
pub const CELL: f32 = 36.0;

/// `sightRangeX` and `sightRangeY`.
const SIGHT: Vec2 = Vec2::new(300.0, 20.0);
/// The waits of `PolymorphicAI.FullyAlert`.
const GREETING_DELAY: f32 = 0.2;
const SIGHT_DELAY: f32 = 0.8;
const ATTACK_TIME: f32 = 1.2;
/// `delayBetweenFiring`.
const REST: f32 = 1.4;
const STEP_PAUSE: f32 = 0.4;
/// `timeOnSameSpot`.
const STEP_TIME: f32 = 2.0;

const FRAME_TIME: f32 = 0.05;
const MOUTH_ROW: usize = 4;
const FIRE_RATE: f32 = 0.07;
const HURT_FRAME_TIME: f32 = 0.033;

const VOMIT_LIFE: f32 = 6.0;
const VOMIT_GRAVITY: f32 = 300.0;
const VOMIT_GRAVITY_GROWTH: f32 = 150.0;
const VOMIT_FRAME_TIME: f32 = 0.0333;
/// `projectileSize` and its half.
const VOMIT_REACH: Vec2 = Vec2::new(5.0, 2.5);
/// `slimeTouchGroundDamage` and `slimeGroundDamage`.
const VOMIT_DAMAGE: i32 = 2;
const COVER_DAMAGE: i32 = 1;

const DYING_ROW: usize = 5;
/// `invulnerableTime`.
const SAFE_TIME: f32 = 0.2;
/// `warningTime`.
const SWELL_TIME: f32 = 1.2;
/// `gibThreshold`.
const BURSTS_BELOW: i32 = -25;
/// `MapController.DamageGround` with a range of 46 x 1.33 reaches half as far
/// from the nearest side of a block, which is this far from its centre.
const GROUND_RADIUS: f32 = 40.0;
/// `explosionRange` of 46 from his feet to the middle of the hero, without the
/// half width of the hero.
const UNIT_RADIUS: f32 = 38.5;
const BLAST_DAMAGE: i32 = 9;
/// `SpawnMooksOnDeath`: the places from his feet and the speeds.
const BOMBERS: [(f32, f32, Vec2); 3] = [
    (-10.0, 3.0, Vec2::new(-200.0, 250.0)),
    (0.0, 12.0, Vec2::new(0.0, 300.0)),
    (10.0, 3.0, Vec2::new(200.0, 250.0)),
];
/// `warningMaterial`.
const WARNING: Color = Color::linear_rgb(2.0, 0.35, 0.35);

enum Act {
    Wait(f32),
    Greet,
    Vomit(f32),
    /// The place he walks to, and the time he has for it.
    Go(f32, f32),
    Forget,
}

/// `firingFrame`.
struct Mouth {
    frame: i32,
    time: f32,
    reload: f32,
    drops: u32,
}

/// He has seen the hero (`MentalState.Alerted`).
#[derive(Component)]
pub struct Alerted {
    plan: VecDeque<Act>,
    /// `walkDirection`.
    side: f32,
    /// `thoughtsSincePlayerSeen`.
    lost: u32,
    mouth: Option<Mouth>,
}

/// `Slime Vomit Drop`.
#[derive(Component)]
pub struct Vomit {
    pub vel: Vec2,
    age: f32,
    trail: f32,
}

/// The body of a boomer, which bursts.
#[derive(Component)]
pub struct Bursting {
    time: f32,
    health: i32,
    /// `DamageType.Crush`: neither a blast nor bombers.
    crushed: bool,
    /// The blast is over, and only the bombers are left to come.
    is_empty: bool,
}

impl Bursting {
    /// Of a body with this health.
    pub fn new(health: i32) -> Self {
        let bursts = health < BURSTS_BELOW;
        Self {
            time: if bursts { SWELL_TIME } else { 0.0 },
            health: -1,
            crushed: false,
            is_empty: false,
        }
    }

    pub fn is_safe(&self) -> bool {
        self.time < SAFE_TIME
    }

    pub fn hurt(&mut self, damage: i32) {
        if self.is_safe() {
            return;
        }
        self.health -= damage;
        if self.health < BURSTS_BELOW {
            self.time = SWELL_TIME;
        }
    }
}

/// What a boomer under a heavy load leaves behind.
pub fn squash(commands: &mut Commands, feet: Vec2) {
    let bursting = Bursting {
        time: SWELL_TIME,
        health: -1,
        crushed: true,
        is_empty: false,
    };
    let at = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
    commands.spawn((bursting, Transform::from_translation(at.extend(0.0))));
}

/// The bottom of the picture is 1 px below his feet, like that of every enemy.
pub fn anchor() -> bevy::sprite::Anchor {
    bevy::sprite::Anchor(Vec2::new(0.0, -2.0 / CELL))
}

impl Alerted {
    fn new(side: f32) -> Self {
        let plan = [
            Act::Wait(GREETING_DELAY),
            Act::Greet,
            Act::Wait(SIGHT_DELAY),
        ];
        Self {
            plan: plan.into(),
            side,
            lost: 0,
            mouth: None,
        }
    }

    /// `BoomerAI.DoAlertedThink`.
    fn think(&mut self, grid: &TerrainGrid, feet: Vec2, sees: bool, hard: bool, seed: f32) {
        self.lost = if sees { 0 } else { self.lost + 1 };
        if self.lost > 2 {
            self.side = if chance(seed) > 0.5 { 1.0 } else { -1.0 };
        }
        if self.lost > 6 {
            self.plan.push_back(Act::Forget);
        }
        let (attack, rest) = if hard { (2.0, 1.5) } else { (1.0, 1.0) };
        if self.lost < 2 {
            self.plan.push_back(Act::Vomit(ATTACK_TIME * attack));
        }
        let (col, row) = (cell_of(feet.x) + self.side as i32, cell_of(feet.y));
        // `IsGridPointAvailable`.
        let is_free =
            grid.is_solid(col, row - 1) && !grid.is_solid(col, row) && !grid.is_solid(col, row + 1);
        for i in 1..=3 {
            if is_free && chance(seed + i as f32) > 0.75 {
                self.plan.push_back(Act::Go(col as f32 * TILE, STEP_TIME));
            }
            self.plan.push_back(Act::Wait(STEP_PAUSE));
        }
        self.plan.push_back(Act::Wait(REST * rest));
    }
}

impl Mouth {
    /// `RunFiring` and `ChangeFrame`. The column to show and whether a drop
    /// comes out, or `None` after the last frame.
    fn step(&mut self, fires: bool, dt: f32) -> Option<(usize, bool)> {
        if !fires {
            self.frame = self.frame.min(3);
        }
        self.time += dt;
        while self.time >= FRAME_TIME {
            self.time -= FRAME_TIME;
            self.frame -= 1;
            if fires && self.frame < 3 {
                self.frame = 6;
            }
        }
        if fires && self.frame <= 6 {
            self.reload += dt;
        }
        let drops = self.reload >= FIRE_RATE;
        if drops {
            self.reload -= FIRE_RATE;
            self.drops += 1;
        }
        (self.frame >= 0).then_some(((13 - self.frame) as usize, drops))
    }
}

/// `HeroController.CanSeePlayer`.
fn sees(grid: &TerrainGrid, feet: Vec2, side: f32, hero: Vec2) -> bool {
    let way = hero - feet;
    let eye = feet + Vec2::new(0.0, 10.0);
    way.x.abs() < SIGHT.x
        && (way.y - 10.0).abs() <= SIGHT.y
        && way.x * side > -5.0
        && raycast_solid_terrain(grid, eye, way, way.length()).is_none()
}

/// `BoomerAI`, `RunFiring`, and the frames of a hurt boomer.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn vomit_at_hero(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    hero: crate::doodads::HeroPlace,
    sprites: Option<Res<DoodadSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut boomers: Query<
        (
            Entity,
            Option<&mut Alerted>,
            &mut Mook,
            &mut MookExtra,
            &Transform,
            &mut Sprite,
        ),
        Without<ThrownMook>,
    >,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    let hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let hero = hero.feet();
    for (entity, alerted, mut mook, mut ex, tf, mut sprite) in &mut boomers {
        if ex.kind != MookKind::HellBoomer || !mook.alive {
            continue;
        }
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        let upset = mook.stun > 0.0 || ex.panic > 0.0 || ex.burning > 0.0 || ex.dance > 0.0;
        let Some(mut alerted) = alerted else {
            let prey = hero.filter(|&hero| !upset && sees(&grid, feet, mook.facing, hero));
            if let Some(prey) = prey {
                let side = if prey.x < feet.x { -1.0 } else { 1.0 };
                commands.entity(entity).insert(Alerted::new(side));
                ex.lure = Some(feet);
            }
            continue;
        };
        if upset {
            commands.entity(entity).remove::<Alerted>();
            ex.lure = None;
            continue;
        }

        // He stands still unless he walks somewhere.
        ex.lure = Some(feet);
        let mut fires = false;
        match alerted.plan.front_mut() {
            Some(Act::Wait(left)) => {
                *left -= dt;
                if *left <= 0.0 {
                    alerted.plan.pop_front();
                }
            }
            Some(Act::Greet) => {
                alerted.plan.pop_front();
                emit_sfx(&mut sfx, Sfx::BoomerAlert);
                let pos = feet + Vec2::new(0.0, 28.0);
                emit_vfx(&mut vfx, VfxEvent::AlertBubble { pos });
                mook.facing = alerted.side;
            }
            Some(Act::Vomit(left)) => {
                *left -= dt;
                fires = mook.grounded && *left > 0.0;
                if *left <= 0.0 {
                    alerted.plan.pop_front();
                }
            }
            Some(Act::Go(x, left)) => {
                *left -= dt;
                if (*x - feet.x).abs() > 1.0 && *left > 0.0 {
                    ex.lure = Some(Vec2::new(*x, feet.y));
                } else {
                    alerted.plan.pop_front();
                }
            }
            Some(Act::Forget) => {
                commands.entity(entity).remove::<Alerted>();
                ex.lure = None;
                continue;
            }
            None => {
                let sees = hero.is_some_and(|hero| sees(&grid, feet, alerted.side, hero));
                let seed = time.elapsed_secs() + feet.x;
                alerted.think(&grid, feet, sees, hard, seed);
            }
        }

        if fires && alerted.mouth.is_none() {
            alerted.mouth = Some(Mouth {
                frame: 12,
                time: 0.0,
                reload: 0.0,
                drops: 0,
            });
        }
        let Some(mouth) = &mut alerted.mouth else {
            continue;
        };
        let Some((col, drops)) = mouth.step(fires, dt) else {
            alerted.mouth = None;
            continue;
        };
        sprite.rect = Some(frame_rect(col, MOUTH_ROW, CELL));
        sprite.flip_x = mook.facing < 0.0;
        if drops {
            let n = mouth.drops as f32;
            let side = mook.facing;
            emit_sfx(&mut sfx, Sfx::BoomerVomit);
            commands.spawn((
                Vomit {
                    vel: Vec2::new(side * (15.0 * n + 65.0), 30.0 + 3.0 * n),
                    age: 0.0,
                    trail: 0.0,
                },
                Sprite {
                    image: sprites
                        .as_deref()
                        .map(|s| s.vomit.clone())
                        .unwrap_or_default(),
                    rect: Some(frame_rect(0, 0, TILE)),
                    ..default()
                },
                Transform::from_xyz(feet.x + side * 10.0, feet.y + 18.0, Z_ENEMY_BULLET),
            ));
        }
    }
}

/// `MookHellBoomer.Damage`: four frames of a wobble.
#[derive(Component)]
pub struct Wobble {
    hp: i32,
    time: f32,
}

impl Wobble {
    /// Of an unhurt boomer with this health.
    pub fn new(hp: i32) -> Self {
        let time = f32::INFINITY;
        Self { hp, time }
    }
}

pub fn wobble_boomers(
    time: Res<Time>,
    clock: EnemyClock,
    mut boomers: Query<(&Mook, &MookExtra, &mut Sprite, &mut Wobble)>,
) {
    if is_frozen(&clock) {
        return;
    }
    for (mook, ex, mut sprite, mut wobble) in &mut boomers {
        if ex.hp < wobble.hp {
            wobble.time = 0.0;
        }
        wobble.hp = ex.hp;
        let frame = (wobble.time / HURT_FRAME_TIME) as usize;
        let is_idle = sprite.rect == Some(frame_rect(0, 0, CELL));
        if frame < 4 && mook.grounded && is_idle {
            sprite.rect = Some(frame_rect(frame, 1, CELL));
        }
        wobble.time += clock.step(&time);
    }
}

/// `SlimeDrop.RunProjectile` and `MakeEffects`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly_vomit(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    level: Option<Res<LevelData>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: Option<ResMut<TerrainDirty>>,
    mut bridges: Option<ResMut<PendingBridgeCollapse>>,
    mut collapses: Option<ResMut<PendingBlockCollapse>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut drops: Query<(Entity, &mut Vomit, &mut Transform, &mut Sprite), Without<Player>>,
    heroes: Query<
        (
            Entity,
            &Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
            Has<Acid>,
        ),
        With<Player>,
    >,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    let buffs = clock.buffs.as_deref();
    let hero = heroes.single().ok().filter(|(_, _, intro, life, _)| {
        !intro.is_some_and(|i| i.pending)
            && !life.is_some_and(|life| life.dead)
            && buffs.is_none_or(|b| b.tank_bro.piloting.is_none())
            && !clock.extraction.as_deref().is_some_and(|e| e.is_boarded())
    });
    for (entity, mut vomit, mut tf, mut sprite) in &mut drops {
        vomit.age += dt;
        vomit.vel *= 1.0 - dt;
        let weight = (VOMIT_LIFE - vomit.age).clamp(0.0, 1.0);
        vomit.vel.y -= (VOMIT_GRAVITY + VOMIT_GRAVITY_GROWTH * vomit.age) * weight * dt;
        let from = tf.translation.truncate();
        let to = from + vomit.vel * dt;
        let size = MookKind::Regular.unit_size();
        let struck = hero.filter(|(_, tf, ..)| {
            unit_in_reach(to, VOMIT_REACH, feet_of(tf, SPRITE_OFFSET_Y), size)
        });
        let ground = sweep_hit_solid_cell(&grid, from, to, Vec2::splat(1.5));
        if let Some((hero, _, _, life, covered)) = struck {
            let safe = life.is_some_and(|life| life.invuln > 0.0)
                || buffs.is_some_and(|b| b.is_invulnerable());
            if !safe && !covered {
                let acid = Acid::new(time.elapsed_secs() + to.x);
                commands.entity(hero).insert(acid);
            }
        } else if let Some((col, row, at)) = ground {
            let mut env = SlimeEnv {
                commands: &mut commands,
                grid: &mut grid,
                terrain_hp: terrain_hp.as_deref_mut(),
                dirty: dirty.as_deref_mut(),
                bridges: bridges.as_deref_mut(),
                collapses: collapses.as_deref_mut(),
                level: level.as_deref(),
                sfx: sfx.as_deref_mut(),
                vfx: vfx.as_deref_mut(),
            };
            slime_damage_cell(&mut env, col, row, at, VOMIT_DAMAGE + COVER_DAMAGE);
            // `EffectsController.CreateSlimeCover`.
            for col in [col.wrapping_sub(1), col + 1] {
                if env.grid.is_solid(col as i32, row as i32) {
                    slime_damage_cell(&mut env, col, row, at, COVER_DAMAGE);
                }
            }
        }
        if struck.is_some() || ground.is_some() || vomit.age > VOMIT_LIFE || to.y < -TILE {
            commands.entity(entity).try_despawn();
            emit_sfx(&mut sfx, Sfx::VomitSplat);
            // `EffectsController.CreateSlimeExplosionSmall`.
            emit_vfx(&mut vfx, VfxEvent::SlimePop { pos: from });
            let drops = VfxEvent::Slime {
                pos: from,
                spread: Vec2::splat(3.0),
                force: 120.0,
                vel: Vec2::new(0.0, 120.0),
                count: 8,
            };
            emit_vfx(&mut vfx, drops);
            continue;
        }
        vomit.trail += from.distance(to);
        while vomit.trail >= 3.0 {
            vomit.trail -= 3.0;
            let pos = from - vomit.vel.normalize_or_zero() * 5.0;
            emit_vfx(&mut vfx, VfxEvent::SlimeTrail { pos });
        }
        tf.translation.x = to.x;
        tf.translation.y = to.y;
        tf.rotation = Quat::from_rotation_z(vomit.vel.to_angle());
        let frame = (vomit.age / VOMIT_FRAME_TIME) as usize % 4;
        sprite.rect = Some(frame_rect(frame, 0, TILE));
    }
}

/// `MookHellBoomer.Death`, the frames of a dying one, and `CreateGibEffects`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn burst_boomers(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    mut booms: Option<ResMut<Messages<Explosion>>>,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut bodies: Query<(Entity, &mut Bursting, &Transform, Option<&mut Sprite>), Without<Mook>>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (entity, mut body, tf, sprite) in &mut bodies {
        if body.time < SWELL_TIME {
            if let Some(mut sprite) = sprite {
                let frame = (body.time / FRAME_TIME) as usize;
                let (col, warns) = match frame {
                    0..=6 => (frame, frame == 6),
                    _ => (5 + (frame - 7) % 2, ((frame - 6) / 2).is_multiple_of(2)),
                };
                sprite.rect = Some(frame_rect(col, DYING_ROW, CELL));
                sprite.color = if warns { WARNING } else { Color::WHITE };
            }
            body.time += dt;
            continue;
        }
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        if body.is_empty {
            commands.entity(entity).try_despawn();
            for (x, y, vel) in BOMBERS {
                let (Some(sprites), kind) = (sprites.as_deref(), MookKind::UndeadBomber) else {
                    continue;
                };
                let feet = feet + Vec2::new(x, y);
                let bomber =
                    spawn_mook_with_vel(&mut commands, sprites, feet, vel, kind, false, false);
                commands.entity(bomber).insert(ThrownMook::rolling());
            }
            continue;
        }
        if body.crushed {
            commands.entity(entity).try_despawn();
        } else {
            body.is_empty = true;
            commands.entity(entity).remove::<Sprite>();
        }
        emit_sfx(&mut sfx, Sfx::GibSplat);
        // `CreateGibEffects`: `CreateGibs` twice, or once for a crush.
        for _ in 0..if body.crushed { 1 } else { 2 } {
            let gibs = VfxEvent::Gibs {
                kind: MookKind::HellBoomer,
                feet,
                vel: Vec2::ZERO,
                crushed: body.crushed,
            };
            emit_vfx(&mut vfx, gibs);
        }
        if let Some(sprites) = sprites.as_deref() {
            let seed = time.elapsed_secs() + feet.x;
            spawn_maggots(&mut commands, sprites, feet, seed);
        }
        if body.crushed {
            continue;
        }
        if let Some(booms) = booms.as_deref_mut() {
            booms.write(Explosion {
                pos: feet + Vec2::new(0.0, 8.0),
                radius: GROUND_RADIUS,
                damage: BLAST_DAMAGE,
            });
        }
        if let Some(booms) = enemy_booms.as_deref_mut() {
            booms.write(EnemyExplosion {
                pos: feet,
                radius: UNIT_RADIUS,
                damage: BLAST_DAMAGE,
            });
        }
    }
}
