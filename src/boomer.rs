//! The boomer of Hell (`MookHellBoomer`, `BoomerAI`): he vomits acid at the
//! hero, and his body bursts into bombers and maggots. The soul catcher
//! (`MookHellSoulCatcher`) bursts into lost souls at the sight of the hero.

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::acid::{Acid, is_in_play};
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{PlayerSlot, slot_of};
use crate::doodads::{
    DoodadSprites, EnemyClock, Mook, MookExtra, MookKind, ThrownMook, Z_ENEMY_BULLET, feet_of,
    frame_rect, nearest, show_debris, spawn_mook_corpse, spawn_mook_with_vel, unit_in_reach,
};
use crate::gore;
use crate::hanging::{cell_of, chance, is_frozen};
use crate::level::LevelData;
use crate::maggots::spawn_maggots;
use crate::parallax::TILE;
use crate::player::bros::seth_brondle::{SlimeEnv, slime_damage_cell};
use crate::player::{
    EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, UnitBlast,
    raycast_solid_terrain, ring_at_wall,
};
use crate::slime::burst_drop;
use crate::terrain::{
    TerrainDirty, TerrainGrid, TerrainHealth, blast_ground, sweep_hit_solid_cell,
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
const BLIND_FRAME: f32 = 0.045;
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
/// `gibThreshold`.
const BURSTS_BELOW: i32 = -25;
const BLAST_DAMAGE: i32 = 9;
const DIG_DAMAGE: i32 = 15;

/// The numbers of a prefab.
struct Burst {
    /// `warningTime`.
    swell_time: f32,
    /// `explosionRange`.
    range: f32,
    /// Of the [`Explosion`].
    radius: f32,
    /// `mookSpawnPrefabs`.
    young: MookKind,
    /// `SpawnMooksOnDeath`: the places from his feet and the speeds.
    leaps: &'static [(f32, f32, Vec2)],
}

const BOOMER: Burst = Burst {
    swell_time: 1.2,
    range: 46.0,
    radius: 40.0,
    young: MookKind::UndeadBomber,
    leaps: &[
        (-10.0, 3.0, Vec2::new(-200.0, 250.0)),
        (0.0, 12.0, Vec2::new(0.0, 300.0)),
        (10.0, 3.0, Vec2::new(200.0, 250.0)),
    ],
};
const SOUL_CATCHER: Burst = Burst {
    swell_time: 0.4,
    range: 32.0,
    radius: 29.3,
    young: MookKind::LostSoul,
    leaps: &[
        (-10.0, 3.0, Vec2::new(-200.0, 250.0)),
        (0.0, 12.0, Vec2::new(0.0, 300.0)),
        (10.0, 3.0, Vec2::new(200.0, 250.0)),
        (10.0, 3.0, Vec2::new(-100.0, 350.0)),
        (10.0, 3.0, Vec2::new(100.0, 350.0)),
    ],
};

impl Burst {
    fn of(kind: MookKind) -> &'static Self {
        match kind {
            MookKind::SoulCatcher => &SOUL_CATCHER,
            _ => &BOOMER,
        }
    }
}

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
    /// `slimeGroundDamage`.
    cover: i32,
    age: f32,
    trail: f32,
}

impl Vomit {
    /// `Slime Drop` of an egg.
    pub fn drip(commands: &mut Commands, sprites: Option<&DoodadSprites>, at: Vec2) {
        let drop = Vomit {
            vel: Vec2::ZERO,
            cover: 5,
            age: 0.0,
            trail: 0.0,
        };
        let image = sprites.map(|s| s.slime_drop.clone()).unwrap_or_default();
        let sprite = Sprite {
            image,
            rect: Some(frame_rect(0, 0, TILE)),
            ..default()
        };
        let tf = Transform::from_translation(at.extend(Z_ENEMY_BULLET));
        commands.spawn((drop, sprite, tf));
    }

    /// `Slime Vomit Drop` fired by `AlienGiantBossSandworm`.
    pub fn spit(commands: &mut Commands, sprites: Option<&DoodadSprites>, at: Vec2, vel: Vec2) {
        let drop = Vomit {
            vel,
            cover: COVER_DAMAGE,
            age: 0.0,
            trail: 0.0,
        };
        let image = sprites.map(|s| s.vomit.clone()).unwrap_or_default();
        let sprite = Sprite {
            image,
            rect: Some(frame_rect(0, 0, TILE)),
            ..default()
        };
        let tf = Transform::from_translation(at.extend(Z_ENEMY_BULLET));
        commands.spawn((drop, sprite, tf));
    }
}

/// The body of a boomer, which bursts.
#[derive(Component)]
pub struct Bursting {
    kind: MookKind,
    time: f32,
    health: i32,
    /// `DamageType.Crush`: neither a blast nor bombers.
    crushed: bool,
    /// The blast is over, and only the bombers are left to come.
    is_empty: bool,
}

impl Bursting {
    /// Of a body with this health.
    pub fn new(kind: MookKind, health: i32) -> Self {
        let bursts = health < BURSTS_BELOW;
        Self {
            kind,
            time: if bursts {
                Burst::of(kind).swell_time
            } else {
                0.0
            },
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
            self.time = Burst::of(self.kind).swell_time;
        }
    }
}

/// What a boomer under a heavy load leaves behind.
pub fn squash(commands: &mut Commands, kind: MookKind, feet: Vec2) {
    let bursting = Bursting {
        kind,
        time: Burst::of(kind).swell_time,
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
pub fn sees(grid: &TerrainGrid, feet: Vec2, side: f32, hero: Vec2) -> bool {
    sees_within(SIGHT, grid, feet, side, hero)
}

/// The same with another `sightRangeX` and `sightRangeY`.
pub fn sees_within(sight: Vec2, grid: &TerrainGrid, feet: Vec2, side: f32, hero: Vec2) -> bool {
    let way = hero - feet;
    let eye = feet + Vec2::new(0.0, 10.0);
    way.x.abs() < sight.x
        && (way.y - 10.0).abs() <= sight.y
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
        (Without<ThrownMook>, Without<crate::warlock::Lifted>),
    >,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    let hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let heroes = hero.all_feet();
    for (entity, alerted, mut mook, mut ex, tf, mut sprite) in &mut boomers {
        if !ex.kind.is_boomer() || !mook.alive {
            continue;
        }
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        let upset = mook.stun > 0.0 || ex.panic > 0.0 || ex.burning > 0.0 || ex.dance > 0.0;
        let Some(mut alerted) = alerted else {
            let seen = heroes.iter().copied();
            let seen = seen.filter(|&hero| !upset && sees(&grid, feet, mook.facing, hero));
            let prey = nearest(seen, feet);
            // `SoulCatcherAI.GetInput`: a flash alerts it, too.
            if ex.kind == MookKind::SoulCatcher && (prey.is_some() || ex.blind > 0.0) {
                mook.alive = false;
                commands.entity(entity).try_despawn();
                commands.entity(mook.gun).try_despawn();
                let (at, kind) = (tf.translation.truncate(), ex.kind);
                let (vel, left) = (gore::thrown_by(Vec2::ZERO), Some(-1));
                let sprites = sprites.as_deref();
                spawn_mook_corpse(&mut commands, sprites, at, vel, mook.facing, kind, left);
                gore::bleed(&mut vfx, kind, feet, vel);
                emit_sfx(&mut sfx, kind.voice(Sfx::MookDeath));
            } else if let Some(prey) = prey {
                let side = if prey.x < feet.x { -1.0 } else { 1.0 };
                commands.entity(entity).insert(Alerted::new(side));
                ex.lure = Some(feet);
            } else if ex.kind == MookKind::HellBoomer && ex.blind > 0.0 && ex.burning <= 0.0 {
                // `MookHellBoomer.AnimateIdle`.
                let frame = (time.elapsed_secs() / BLIND_FRAME) as usize % 5;
                sprite.rect = Some(frame_rect(8 + frame, 6, CELL));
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
                let sees = (heroes.iter()).any(|&hero| sees(&grid, feet, alerted.side, hero));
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
                    cover: COVER_DAMAGE,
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
    _level: Option<Res<LevelData>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: Option<ResMut<TerrainDirty>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut drops: Query<(Entity, &mut Vomit, &mut Transform, &mut Sprite), Without<Player>>,
    heroes: Query<
        (
            Entity,
            &Transform,
            Option<&PlayerSlot>,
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
    let active_heroes: Vec<_> = heroes
        .iter()
        .filter(|(_, _, slot, intro, life, _)| is_in_play(&clock, slot_of(*slot), *intro, *life))
        .collect();
    for (entity, mut vomit, mut tf, mut sprite) in &mut drops {
        vomit.age += dt;
        vomit.vel *= 1.0 - dt;
        let weight = (VOMIT_LIFE - vomit.age).clamp(0.0, 1.0);
        vomit.vel.y -= (VOMIT_GRAVITY + VOMIT_GRAVITY_GROWTH * vomit.age) * weight * dt;
        let from = tf.translation.truncate();
        let to = from + vomit.vel * dt;
        let size = MookKind::Regular.unit_size();
        let struck = active_heroes
            .iter()
            .copied()
            .find(|(_, tf, ..)| unit_in_reach(to, VOMIT_REACH, feet_of(tf, SPRITE_OFFSET_Y), size));
        let ground = sweep_hit_solid_cell(&grid, from, to, Vec2::splat(1.5));
        if let Some((hero, _, slot, _, life, covered)) = struck {
            let safe = life.is_some_and(|life| life.invuln > 0.0)
                || clock.buffs.is(slot_of(slot), |b| b.is_invulnerable());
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
                sfx: sfx.as_deref_mut(),
                vfx: vfx.as_deref_mut(),
            };
            slime_damage_cell(&mut env, col, row, at, VOMIT_DAMAGE);
        }
        if struck.is_some() || ground.is_some() || vomit.age > VOMIT_LIFE || to.y < -TILE {
            commands.entity(entity).try_despawn();
            emit_sfx(&mut sfx, Sfx::VomitSplat);
            let at = ground.map_or(from, |(col, row, at)| ring_at_wall(from, at, (col, row)));
            burst_drop(&mut commands, vfx.as_deref_mut(), at, vomit.cover);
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
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: Option<ResMut<TerrainDirty>>,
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
        let burst = Burst::of(body.kind);
        if body.time < burst.swell_time {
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
            for &(x, y, vel) in burst.leaps {
                let (Some(sprites), kind) = (sprites.as_deref(), burst.young) else {
                    continue;
                };
                let feet = feet + Vec2::new(x, y);
                // `canTumble` of the souls is off.
                let (alerted, leap) = match kind {
                    MookKind::LostSoul => (true, ThrownMook::knocked()),
                    _ => (false, ThrownMook::rolling()),
                };
                let young =
                    spawn_mook_with_vel(&mut commands, sprites, feet, vel, kind, false, alerted);
                commands.entity(young).insert(leap);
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
        // `CreateGibEffects`: a blast throws the parts of a crushed one, too.
        let sets: &[bool] = if body.crushed {
            &[true]
        } else {
            &[true, false, false]
        };
        for &crushed in sets {
            let gibs = VfxEvent::Gibs {
                kind: body.kind,
                headless: false,
                feet,
                vel: Vec2::ZERO,
                crushed,
            };
            emit_vfx(&mut vfx, gibs);
        }
        let kind = body.kind;
        emit_vfx(&mut vfx, VfxEvent::BloodBlast { kind, feet });
        if let Some(sprites) = sprites.as_deref() {
            let seed = time.elapsed_secs() + feet.x;
            spawn_maggots(&mut commands, sprites, feet, seed);
        }
        if body.crushed {
            continue;
        }
        let center = feet + Vec2::new(0.0, 8.0);
        if let Some(hp) = terrain_hp.as_deref_mut() {
            let destroyed = blast_ground(&mut grid, hp, center, burst.range * 1.33, DIG_DAMAGE);
            show_debris(&destroyed, center, &mut sfx, &mut vfx);
            if let Some(dirty) = dirty.as_deref_mut() {
                dirty.0 |= !destroyed.is_empty();
            }
        }
        if let Some(booms) = booms.as_deref_mut() {
            booms.write(Explosion {
                pos: center,
                radius: burst.radius,
                damage: BLAST_DAMAGE,
                units: UnitBlast::new(burst.range * 1.25, burst.range, 460.0, 200.0).raised(-8.0),
                ..default()
            });
        }
        if let Some(booms) = enemy_booms.as_deref_mut() {
            booms.write(EnemyExplosion {
                pos: feet,
                radius: burst.range,
                damage: BLAST_DAMAGE,
            });
        }
    }
}
