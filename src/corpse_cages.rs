//! Cages with corpses that hang on chains over the pits of Hell:
//! `HangingCorpseCage`, a `DoodadDestroyable` with `ChainAnchor` and `Bouncy`.

use std::collections::HashSet;
use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use crate::assets::hanging_prefabs::{
    self as prefabs, CHAIN_BIT_FORCE, CHAIN_BITS, CORPSE_CAGES, Piece,
};
use crate::audio::{Sfx, emit_sfx};
use crate::beehive::is_beehive;
use crate::doodads::{DoodadSprites, EnemyBullet, EnemyClock, MookKind, Z_DOODAD};
use crate::hanging::{cell_of, chance, is_frozen};
use crate::input::PlayerInput;
use crate::level::{BiomeTheme, Doodad, LevelData};
use crate::parallax::TILE;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, StrikeBox,
    bros::spawn_strike,
};
use crate::soul_turret::pit_cells;
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{CameraShake, DebrisParticle, VfxEvent, emit_vfx};

const HANGING_DOODAD: u16 = 29;
/// The first of `CORPSE_CAGES` in `hangingDoodads`.
const FIRST_VARIATION: i32 = 2;

const Z_CAGE: f32 = Z_DOODAD + 0.2;
/// In front of the heroes and the enemies, behind the effects.
const Z_FLY: f32 = -79.0;

const HEALTH: i32 = 6;
/// `damageDelay` after the first hit.
const HURT_GUARD: f32 = 0.33;
const SHAKE_TIME: f32 = 0.3;
const FALL_ACCEL: f32 = 800.0;
/// A cage that falls out of the map ends here.
const OUT_OF_MAP: f32 = -64.0;

const LINK_STEP: f32 = 6.0;
const LINK_HALF: Vec2 = Vec2::new(1.5, 2.0);
/// `CollapseDelayed` of the next link.
const LINK_DELAY: f32 = 0.05;
const STEP_INTERVAL: f32 = 0.3;

/// `Projectile.projectileSize`, the reach of a bullet in `Map.DamageDoodads`.
const SHOT_REACH: f32 = 8.0;
/// `BroBase.PerformKnifeMeleeAttack` and the like: 3 to doodads for every bro.
const MELEE_DAMAGE: i32 = 3;
const CRUSH: &str = "CorpseCage";
const CRUSH_HALF: Vec2 = Vec2::new(4.0, 6.0);
const DRIP_INTERVAL: f32 = 3.0;

#[derive(Component)]
pub struct CorpseCage {
    prefab: &'static prefabs::CorpseCage,
    /// The middle of the lowest cell.
    pos: Vec2,
    motion: Motion,
    health: i32,
    hurt: bool,
    guard: f32,
    /// The block that holds the chain.
    block: Option<(i32, i32)>,
    /// From the cage upwards.
    links: Vec<Link>,
    weak: usize,
    /// `strainCount`.
    steps: u32,
    step_wait: f32,
    bounce: Bounce,
    drip: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Motion {
    Hangs,
    Shakes(f32),
    Falls(f32),
    /// With this vertical speed.
    Bursts(f32),
    Gone,
}

struct Link {
    entity: Entity,
    y: f32,
    fuse: Option<f32>,
    gone: bool,
}

#[derive(Default)]
struct Bounce {
    phase: f32,
    speed: f32,
    height: f32,
}

impl Bounce {
    fn start() -> Self {
        Self {
            phase: FRAC_PI_2,
            speed: 20.0,
            height: 1.0,
        }
    }

    fn offset(&mut self, dt: f32) -> f32 {
        self.phase = (self.phase + dt * self.speed) % TAU;
        self.speed -= self.speed * 1.2 * dt;
        self.height -= self.height * 1.2 * dt;
        if self.height < 0.001 {
            self.height = 0.0;
        }
        self.phase.sin() * self.height
    }
}

/// A link of the chain (`DoodadChainLink`).
#[derive(Component)]
pub struct ChainLink;

/// `RealisticFlySimulatorClass`, relative to the cage.
#[derive(Component)]
pub struct Fly {
    home: Vec2,
    at: Vec2,
    vel: Vec2,
    pull: f32,
    age: f32,
}

impl Fly {
    pub fn around(home: Vec2, seed: f32) -> Self {
        let stray = Vec2::new(chance(seed), chance(seed + 0.5)) * 20.0 - 10.0;
        Self {
            home,
            at: home + stray,
            vel: Vec2::ZERO,
            pull: 10.0,
            age: 0.0,
        }
    }

    pub fn look(&self, z: f32) -> (Sprite, Transform) {
        (
            Sprite::from_color(Color::BLACK, Vec2::ONE),
            Transform::from_translation(self.at.round().extend(z)),
        )
    }
}

fn prefab_of(level: &LevelData, d: &Doodad) -> Option<&'static prefabs::CorpseCage> {
    if d.dtype != HANGING_DOODAD || level.biome_theme() != BiomeTheme::Hell {
        return None;
    }
    CORPSE_CAGES.get(usize::try_from(d.variation - FIRST_VARIATION).ok()?)
}

/// [`TerrainGrid::caged`] at the start of a level.
pub fn covered_cells(level: &LevelData) -> HashSet<(i32, i32)> {
    let cages = level.doodads.iter();
    let hives = level.doodads.iter().filter(|d| is_beehive(level, d));
    cages
        .filter_map(|d| Some((d, prefab_of(level, d)?)))
        .flat_map(|(d, prefab)| (0..prefab.rows).map(|row| (d.x, d.y + row)))
        .chain(hives.map(|d| (d.x, d.y)))
        .chain(level.doodads.iter().flat_map(pit_cells))
        .collect()
}

fn piece_sprite(image: &Handle<Image>, piece: &Piece) -> Sprite {
    let [left, top, w, h] = piece.rect;
    Sprite {
        image: image.clone(),
        rect: Some(Rect::new(left, top, left + w, top + h)),
        ..default()
    }
}

/// `ChainAnchor.Start` hangs the cage from the block above, unless it stands
/// on one.
pub fn spawn_corpse_cage(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    level: &LevelData,
    d: &Doodad,
) {
    let Some(prefab) = prefab_of(level, d) else {
        return;
    };
    let pos = Vec2::new(d.x as f32, d.y as f32) * TILE;
    let mut links: Vec<Link> = Vec::new();
    let mut block = None;
    let mut y = pos.y + prefab.chain_y;
    while grid.raw(d.x, d.y - 1) == 0 && block.is_none() && y < grid.world_size().y {
        // The lower row of the sheet lies in front of the upper one.
        let front = links.len().is_multiple_of(2);
        let top = if front { 8.0 } else { 0.0 };
        let sprite = Sprite {
            image: sprites.chain.clone(),
            rect: Some(Rect::new(0.0, top, 8.0, top + 8.0)),
            ..default()
        };
        let z = Z_CAGE - if front { 0.01 } else { 0.02 };
        let entity = commands
            .spawn((ChainLink, sprite, Transform::from_xyz(pos.x, y, z)))
            .id();
        links.push(Link {
            entity,
            y,
            fuse: None,
            gone: false,
        });
        let above = (d.x, cell_of(y + 4.0));
        block = (grid.raw(above.0, above.1) != 0).then_some(above);
        y += LINK_STEP;
    }
    // One of the upper row, 5 to 11 links up or the last but one.
    let far = 2 * (2 + (chance(pos.x + 7.0 * pos.y) * 4.0) as usize) + 1;
    let weak = far.min(links.len().saturating_sub(1));
    let weak = if weak > 0 && weak.is_multiple_of(2) {
        weak - 1
    } else {
        weak
    };

    let cage = CorpseCage {
        prefab,
        pos,
        motion: Motion::Hangs,
        health: HEALTH,
        hurt: false,
        guard: 0.0,
        block,
        links,
        weak,
        steps: 0,
        step_wait: 0.0,
        bounce: Bounce::default(),
        drip: 0.2 + chance(pos.x),
    };
    let at = Transform::from_translation(pos.extend(Z_CAGE));
    commands
        .spawn((cage, at, Visibility::Inherited))
        .with_children(|parent| {
            let solid = std::iter::once(&prefab.body).chain(prefab.guts);
            for (i, piece) in solid.enumerate() {
                let [x, y] = piece.at;
                parent.spawn((
                    piece_sprite(&sprites.corpse_cages, piece),
                    Transform::from_xyz(x, y, i as f32 * 1e-3),
                ));
            }
            for (i, &home) in prefab.flies.iter().enumerate() {
                let fly = Fly::around(Vec2::from(home), pos.x + i as f32);
                let look = fly.look(Z_FLY - Z_CAGE + i as f32 * 1e-3);
                parent.spawn((fly, look));
            }
        });
}

impl CorpseCage {
    /// The box collider.
    fn bounds(&self) -> (Vec2, Vec2) {
        let half = Vec2::new(8.0, self.prefab.rows as f32 * 8.0);
        (self.pos + Vec2::new(0.0, half.y - 8.0), half)
    }

    fn is_whole(&self) -> bool {
        !matches!(self.motion, Motion::Bursts(_) | Motion::Gone)
    }

    /// `Doodad.Collapse` of the lowest link and `StartFalling`.
    fn let_go(&mut self) {
        if self.motion == Motion::Hangs {
            self.motion = Motion::Shakes(SHAKE_TIME);
        }
        if let Some(link) = self.links.first_mut() {
            link.fuse.get_or_insert(0.0);
        }
    }

    /// `DoodadDestroyable.Damage`. True when it draws the first blood.
    fn strike(&mut self, damage: i32) -> bool {
        if self.guard > 0.0 || !self.is_whole() {
            return false;
        }
        self.health -= damage;
        if self.health <= 0 {
            let speed = match self.motion {
                Motion::Falls(speed) => speed,
                _ => 0.0,
            };
            self.motion = Motion::Bursts(speed);
            return false;
        }
        self.let_go();
        self.guard = if self.hurt { 0.0 } else { HURT_GUARD };
        !std::mem::replace(&mut self.hurt, true)
    }

    /// `Bouncy.StepOn` and `ChainAnchor.StrainChain`. False when it is too
    /// soon after the last step, or without a chain.
    fn step(&mut self) -> bool {
        if self.links.is_empty() || self.step_wait > 0.0 || !self.is_whole() {
            return false;
        }
        self.step_wait = STEP_INTERVAL;
        self.bounce = Bounce::start();
        self.steps += 1;
        if self.steps == 3 {
            self.links[self.weak].fuse.get_or_insert(0.0);
        }
        true
    }
}

/// Does the hero step on the cage, cling to its side, or bump into it from
/// below? `landed` is true in the frame in which he comes down on something.
fn strains(cage: &CorpseCage, player: &Player, feet: Vec2, landed: bool, holds_up: bool) -> bool {
    let (center, half) = cage.bounds();
    let gap = (feet.x - center.x).abs() - half.x;
    let (top, bottom) = (center.y + half.y, center.y - half.y);
    let height = crate::player::TERRAIN_HALF.y * 2.0;
    if landed {
        // Rays 6 px to each side of him.
        return gap < 6.0 && (feet.y - top).abs() < 3.0;
    }
    if player.wall_dir != 0 {
        let ahead = (center.x - feet.x) * player.wall_dir as f32 > 0.0;
        return ahead && gap < 10.0 && feet.y < top && feet.y + height > bottom;
    }
    let bumps = !player.grounded && player.vel.y == 0.0 && (feet.y + height - bottom).abs() < 1.0;
    holds_up && bumps && gap < 5.0
}

/// What the bullets, the blasts and the steps of the hero do to the cages and
/// their chains (`Map.DamageDoodads`, `Bouncy.StepOn`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn strike_cages(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    input: Option<Res<PlayerInput>>,
    mut last: Local<(bool, f32)>,
    mut booms: MessageReader<Explosion>,
    mut enemy_booms: MessageReader<EnemyExplosion>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    hero: Query<(
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    mut shots: Query<(&mut Bullet, &Transform, Option<&StrikeBox>)>,
    enemy_shots: Query<(&EnemyBullet, &Transform)>,
    mut cages: Query<&mut CorpseCage>,
    mut links: Query<&mut Sprite, With<ChainLink>>,
) {
    if cages.is_empty() || is_frozen(&clock) {
        return;
    }
    let blasts: Vec<_> = (booms.read().map(|b| (b.pos, b.radius, b.damage)))
        .chain(enemy_booms.read().map(|b| (b.pos, b.radius, b.damage)))
        .collect();
    let dt = time.delta_secs().clamp(0.0, 0.0334);

    let present = |intro: Option<&PlayerIntro>, life: Option<&PlayerLife>| {
        !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
    };
    if let Ok((player, tf, intro, life)) = hero.single() {
        let (stood, speed) = std::mem::replace(&mut *last, (player.grounded, player.vel.y));
        let landed = player.grounded && !stood && speed < -50.0;
        let holds_up = input.is_some_and(|i| i.jump_held || i.move_y > 0.0);
        let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        for mut cage in &mut cages {
            let strained = present(intro, life) && strains(&cage, player, feet, landed, holds_up);
            if !strained || !cage.step() {
                continue;
            }
            emit_sfx(&mut sfx, Sfx::ChainJangle);
            if cage.steps == 2 || cage.steps == 3 {
                emit_sfx(&mut sfx, Sfx::ChainSnap);
            }
            let weak = cage.links[cage.weak].entity;
            if cage.steps == 2
                && let Ok(mut sprite) = links.get_mut(weak)
            {
                let row = sprite.rect.map_or(0.0, |r| r.min.y);
                sprite.rect = Some(Rect::new(8.0, row, 16.0, row + 8.0));
            }
        }
    }

    // The way of a bullet in this frame, up to the first wall or cage.
    let way = |from: Vec2, vel: Vec2| {
        let steps = (vel.length() * dt / 4.0).ceil().max(1.0);
        let mut path = Vec::new();
        for i in 0..=steps as usize {
            let at = from + vel * dt * (i as f32 / steps);
            path.push(at);
            if collides_solid_centered(&grid, at, Vec2::splat(3.0)) {
                break;
            }
        }
        path
    };
    let mut hit = |path: &[Vec2], reach: Vec2, damage: i32| {
        let near = |center: Vec2, half: Vec2| {
            (path.iter()).any(|at| (at - center).abs().cmplt(half + reach).all())
        };
        // The cells of a cage that falls no longer stop a bullet.
        let mut stopped = false;
        for mut cage in &mut cages {
            let x = cage.pos.x;
            for link in &mut cage.links {
                if !link.gone && near(Vec2::new(x, link.y), LINK_HALF) {
                    link.fuse.get_or_insert(0.0);
                }
            }
            let (center, half) = cage.bounds();
            if cage.is_whole() && near(center, half) {
                stopped |= matches!(cage.motion, Motion::Falls(_));
                if cage.strike(damage) {
                    emit_vfx(&mut vfx, corpse_blood(cage.pos));
                }
            }
        }
        stopped
    };
    for (pos, radius, damage) in blasts {
        hit(&[pos], Vec2::splat(radius), damage);
    }
    for (mut shot, tf, strike) in &mut shots {
        let from = tf.translation.truncate();
        if let Some(strike) = strike {
            if strike.tag != CRUSH {
                hit(&[from], strike.half, shot.def.damage.min(MELEE_DAMAGE));
            }
        } else if shot.def.sprite.is_none() {
            let damage = shot.def.damage.min(MELEE_DAMAGE);
            hit(&way(from, shot.vel), Vec2::splat(10.0), damage);
        } else if hit(
            &way(from, shot.vel),
            Vec2::splat(SHOT_REACH),
            shot.def.damage,
        ) {
            shot.life = shot.life.min(dt * 2.0);
        }
    }
    for (shot, tf) in &enemy_shots {
        let path = way(tf.translation.truncate(), shot.vel);
        hit(&path, Vec2::splat(SHOT_REACH), 1);
    }
}

/// The top of the ground below a cage at `pos`.
fn ground_below(grid: &TerrainGrid, pos: Vec2) -> f32 {
    let col = cell_of(pos.x);
    (0..=cell_of(pos.y))
        .rev()
        .find_map(|row| {
            let top = row as f32 * TILE + 8.0;
            (top < pos.y - 6.0 && grid.is_solid(col, row)).then_some(top)
        })
        .unwrap_or(f32::NEG_INFINITY)
}

/// `DoodadDestroyable.MakeEffectsDeath` of a cage with a body in it.
fn corpse_blood(pos: Vec2) -> VfxEvent {
    VfxEvent::Blood {
        kind: MookKind::Regular,
        pos,
        count: 20,
        force: 100.0,
        vel: Vec2::ZERO,
    }
}

/// `Gib.Launch`.
fn throw(
    commands: &mut Commands,
    image: &Handle<Image>,
    piece: &Piece,
    center: Vec2,
    vel: Vec2,
    life: f32,
) {
    let at = center + Vec2::from(piece.at);
    // Pieces of one burst never share a depth.
    let z = Z_CAGE + 0.05 + 1e-3 * (piece.rect[0] + piece.rect[1] * 0.1);
    let size = Vec2::new(piece.rect[2], piece.rect[3]);
    commands.spawn((
        piece_sprite(image, piece),
        Transform::from_translation(at.extend(z)),
        DebrisParticle {
            vel,
            spin: 8.0 * chance(at.x + vel.x) - 4.0,
            life,
            max_life: life,
            half: size * 0.5,
            bounce: 0.4,
        },
    ));
}

/// Moves the cages, their chains and their flies (`DoodadDestroyable.Update`,
/// `ChainAnchor.Update`, `Doodad.CollapseDelayed`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_cages(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut cages: Query<
        (Entity, &mut CorpseCage, &mut Transform, &mut Visibility),
        (Without<Fly>, Without<ChainLink>, Without<Player>),
    >,
    mut links: Query<&mut Transform, (With<ChainLink>, Without<Player>)>,
    mut flies: Query<(&mut Fly, &mut Transform), (Without<ChainLink>, Without<Player>)>,
    mut hero: Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
) {
    let Some(sprites) = sprites else {
        return;
    };
    if is_frozen(&clock) {
        return;
    }
    let safe = clock.extraction.is_some_and(|e| e.is_boarded())
        || (clock.buffs.as_deref())
            .is_some_and(|b| b.is_invulnerable() || b.tank_bro.piloting.is_some());
    let now = time.elapsed_secs();
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (entity, mut cage, mut tf, mut vis) in &mut cages {
        let cage = &mut *cage;
        cage.guard -= dt;
        cage.step_wait -= dt;

        if let (Some((col, row)), Some(top)) = (cage.block, cage.links.last_mut())
            && grid.raw(col, row) == 0
        {
            top.fuse.get_or_insert(0.0);
        }
        let lift = cage.bounce.offset(dt);
        let count = cage.links.len();
        let holds = cage.links.first().is_some_and(|link| !link.gone);
        for i in (0..count).rev() {
            let link = &mut cage.links[i];
            if link.gone {
                continue;
            }
            if holds && let Ok(mut tf) = links.get_mut(link.entity) {
                tf.translation.y = link.y + lift * (count - i) as f32 / count as f32;
            }
            let Some(fuse) = &mut link.fuse else {
                continue;
            };
            *fuse -= dt;
            if *fuse > 0.0 {
                continue;
            }
            link.gone = true;
            commands.entity(link.entity).try_despawn();
            if i % 2 == 1 {
                let at = Vec2::new(cage.pos.x, link.y);
                for bit in &CHAIN_BITS {
                    let force = CHAIN_BIT_FORCE * (0.7 + 0.5 * chance(at.y + bit.at[0]));
                    let vel = Vec2::from(bit.at) * force;
                    throw(&mut commands, &sprites.chain, bit, at, vel, 1.0);
                }
            }
            match i.checked_sub(1) {
                Some(below) => {
                    cage.links[below].fuse.get_or_insert(LINK_DELAY);
                }
                None => cage.let_go(),
            }
        }

        let mut sway = 0.0;
        let ground = ground_below(&grid, cage.pos) + 8.0;
        match &mut cage.motion {
            Motion::Hangs => {
                cage.drip -= dt;
                if cage.drip <= 0.0 {
                    cage.drip = DRIP_INTERVAL;
                    for (i, &drip) in cage.prefab.drips.iter().enumerate() {
                        let aside = 6.0 * chance(now + i as f32) - 3.0;
                        let pos = cage.pos + Vec2::from(drip) + Vec2::new(aside, 0.0);
                        let vel = Vec2::ZERO;
                        emit_vfx(&mut vfx, VfxEvent::BloodDrop { pos, vel });
                    }
                }
            }
            // It cannot fall any further.
            Motion::Shakes(_) if cage.pos.y <= ground => cage.motion = Motion::Bursts(0.0),
            Motion::Shakes(left) => {
                *left -= dt;
                sway = (*left * 60.0).sin() * 1.5;
                if *left <= 0.0 {
                    cage.motion = Motion::Falls(0.0);
                }
            }
            Motion::Falls(speed) => {
                *speed -= FALL_ACCEL * dt;
                let speed = *speed;
                cage.pos.y = (cage.pos.y + speed * dt).max(ground);
                if cage.pos.y < OUT_OF_MAP {
                    cage.motion = Motion::Gone;
                    *vis = Visibility::Hidden;
                } else if cage.pos.y <= ground {
                    cage.motion = Motion::Bursts(speed);
                    emit_sfx(&mut sfx, Sfx::CageLand);
                    if let Some(shake) = shake.as_deref_mut() {
                        shake.add(0.3);
                    }
                } else if cage.pos.y > ground + 1.0 {
                    let below = cage.pos - Vec2::new(0.0, 6.0);
                    let force = Vec2::new(0.0, speed);
                    spawn_strike(&mut commands, CRUSH, below, CRUSH_HALF, 18, 8, force);
                    if let Ok((tf, intro, mut life)) = hero.single_mut() {
                        let body = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
                            + Vec2::new(0.0, 9.5);
                        let reach = CRUSH_HALF + Vec2::new(7.5, 11.5);
                        let under = (body - below).abs().cmplt(reach).all() && body.y < below.y;
                        let mortal = !safe && !life.dead && life.invuln <= 0.0;
                        if under && mortal && !intro.is_some_and(|i| i.pending) {
                            life.dead = true;
                            life.timer = 1.8;
                            life.hit_applied = false;
                        }
                    }
                }
            }
            Motion::Bursts(_) | Motion::Gone => {}
        }
        if !matches!(cage.motion, Motion::Hangs | Motion::Shakes(_)) && !grid.caged.is_empty() {
            let (col, row) = (cell_of(tf.translation.x), cell_of(tf.translation.y));
            for up in 0..cage.prefab.rows {
                grid.caged.remove(&(col, row + up));
            }
        }
        if let Motion::Bursts(speed) = cage.motion {
            cage.motion = Motion::Gone;
            *vis = Visibility::Hidden;
            if let Some(link) = cage.links.first_mut() {
                link.fuse.get_or_insert(0.0);
            }
            for gib in cage.prefab.gibs {
                let vel = Vec2::from(gib.vel) + Vec2::new(0.0, speed);
                let image = &sprites.corpse_cages;
                throw(&mut commands, image, &gib.sprite, cage.pos, vel, gib.life);
            }
            emit_vfx(&mut vfx, corpse_blood(cage.pos));
            emit_sfx(&mut sfx, Sfx::CageBurst);
        }
        if cage.motion == Motion::Gone && cage.links.iter().all(|link| link.gone) {
            commands.entity(entity).try_despawn();
        }
        let at = cage.pos + Vec2::new(sway, lift);
        tf.translation = at.extend(tf.translation.z);
    }

    for (i, (mut fly, mut tf)) in flies.iter_mut().enumerate() {
        let seed = now * 3.0 + i as f32;
        let pull = fly.pull;
        let way = fly.home - fly.at;
        fly.vel += way * pull * dt;
        fly.age += dt;
        if fly.age > 0.1 && chance(seed) < 0.3 {
            let kick = Vec2::new(chance(seed + 0.1), chance(seed + 0.2)) * 32.0 - 16.0;
            fly.vel = fly.vel * 0.8 + kick;
            fly.pull = 1.0 + 24.0 * chance(seed + 0.3);
        }
        let vel = fly.vel * (1.0 - 0.1 * dt);
        fly.vel = vel;
        fly.at += vel * dt;
        tf.translation = fly.at.round().extend(tf.translation.z);
    }
}
