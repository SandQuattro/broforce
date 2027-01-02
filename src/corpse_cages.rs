//! Cages with corpses that hang on chains over the pits of Hell:
//! `HangingCorpseCage`, a `DoodadDestroyable`.

use std::collections::HashSet;

use bevy::prelude::*;

use crate::assets::hanging_prefabs::{self as prefabs, CORPSE_CAGES};
use crate::audio::{Sfx, emit_sfx};
use crate::beehive::is_beehive;
use crate::blows::DoodadBlow;
use crate::chains::{Bouncy, Chain, ChainLink, piece_sprite, throw};
use crate::coop::{Inputs, MAX_LOCAL_PLAYERS, PlayerSlot, slot_of};
use crate::doodads::{CAGE_HALF, Cage, DoodadSprites, EnemyBullet, EnemyClock, MookKind, Z_DOODAD};
use crate::hanging::{cell_of, chance, is_frozen};
use crate::level::{BiomeTheme, Doodad, LevelData};
use crate::parallax::TILE;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, StrikeBox,
    bros::spawn_strike, spares_doodads,
};
use crate::soul_turret::pit_cells;
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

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
    chain: Chain,
    bouncy: Bouncy,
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
        .chain(crate::hell_temple::covered_cells(level))
        .collect()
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
    let foot = Vec2::new(pos.x, pos.y + prefab.chain_y);
    let depths = [Z_CAGE - 0.01, Z_CAGE - 0.02];
    let chain = if grid.raw(d.x, d.y - 1) == 0 {
        Chain::hang(commands, &sprites.chain, grid, foot, depths)
    } else {
        Chain::default()
    };

    let cage = CorpseCage {
        prefab,
        pos,
        motion: Motion::Hangs,
        health: HEALTH,
        hurt: false,
        guard: 0.0,
        chain,
        bouncy: Bouncy::default(),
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
        self.chain.let_go();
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
}

/// Does the hero step on the cage, cling to its side, or bump into it from
/// below? `landed` is true in the frame in which he comes down on something.
fn strains(
    (center, half): (Vec2, Vec2),
    player: &Player,
    feet: Vec2,
    landed: bool,
    holds_up: bool,
) -> bool {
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

/// What the bullets, the blasts and the steps of the hero do to the cages, those of
/// the captive bros too, and their chains (`Map.DamageDoodads`, `Bouncy.StepOn`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn strike_cages(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    inputs: Inputs,
    mut last: Local<[(bool, f32); MAX_LOCAL_PLAYERS]>,
    mut booms: MessageReader<Explosion>,
    mut enemy_booms: MessageReader<EnemyExplosion>,
    mut blows: MessageReader<DoodadBlow>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    heroes: Query<(
        Option<&PlayerSlot>,
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    mut shots: Query<(&mut Bullet, &Transform, Option<&StrikeBox>)>,
    enemy_shots: Query<(&EnemyBullet, &Transform)>,
    mut cages: Query<&mut CorpseCage>,
    mut prisons: Query<(&mut Cage, &Transform), Without<Player>>,
    mut links: Query<&mut Sprite, With<ChainLink>>,
) {
    if cages.is_empty() && prisons.is_empty() || is_frozen(&clock) {
        return;
    }
    let blasts: Vec<_> = (booms.read().map(|b| (b.pos, b.radius, b.damage)))
        .chain(enemy_booms.read().map(|b| (b.pos, b.radius, b.damage)))
        .collect();
    let dt = time.delta_secs().clamp(0.0, 0.0334);

    let present = |intro: Option<&PlayerIntro>, life: Option<&PlayerLife>| {
        !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
    };
    for (slot, player, tf, intro, life) in &heroes {
        let slot = slot_of(slot);
        let now = (player.grounded, player.vel.y);
        let (stood, speed) = std::mem::replace(&mut last[slot.index()], now);
        let landed = player.grounded && !stood && speed < -50.0;
        let input = inputs.of(slot);
        let holds_up = input.jump_held || input.move_y > 0.0;
        let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let strained =
            |bounds| present(intro, life) && strains(bounds, player, feet, landed, holds_up);
        for mut cage in &mut cages {
            if strained(cage.bounds()) && cage.is_whole() {
                let CorpseCage { chain, bouncy, .. } = &mut *cage;
                bouncy.step(std::slice::from_mut(chain), &mut links, &mut sfx);
            }
        }
        for (mut cage, tf) in &mut prisons {
            if !cage.broken && strained((tf.translation.truncate(), CAGE_HALF)) {
                let Cage {
                    chains,
                    bouncy,
                    quiver,
                    ..
                } = &mut *cage;
                bouncy.step(chains, &mut links, &mut sfx);
                if let Some(quiver) = quiver {
                    quiver.start();
                }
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
        for chain in prisons
            .iter_mut()
            .flat_map(|(cage, _)| cage.into_inner().chains.iter_mut())
        {
            chain.strike(near);
        }
        // The cells of a cage that falls no longer stop a bullet.
        let mut stopped = false;
        for mut cage in &mut cages {
            cage.chain.strike(near);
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
    for DoodadBlow(at) in blows.read() {
        hit(&[*at], Vec2::splat(DoodadBlow::REACH), DoodadBlow::DAMAGE);
    }
    for (mut shot, tf, strike) in &mut shots {
        if spares_doodads(&shot.def, strike) {
            continue;
        }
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
    mut heroes: Query<
        (
            Option<&PlayerSlot>,
            &Transform,
            Option<&PlayerIntro>,
            &mut PlayerLife,
        ),
        With<Player>,
    >,
) {
    let Some(sprites) = sprites else {
        return;
    };
    if is_frozen(&clock) {
        return;
    }
    let boarded = clock.extraction.is_some_and(|e| e.is_boarded());
    let now = time.elapsed_secs();
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (entity, mut cage, mut tf, mut vis) in &mut cages {
        let cage = &mut *cage;
        cage.guard -= dt;
        let lift = cage.bouncy.lift(dt);
        let chain = &mut cage.chain;
        if chain.update(&mut commands, &sprites.chain, &grid, &mut links, lift, dt) {
            cage.let_go();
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
                    for (slot, tf, intro, mut life) in &mut heroes {
                        let body = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
                            + Vec2::new(0.0, 9.5);
                        let reach = CRUSH_HALF + Vec2::new(7.5, 11.5);
                        let under = (body - below).abs().cmplt(reach).all() && body.y < below.y;
                        let safe =
                            boarded || clock.buffs.is(slot_of(slot), |b| b.is_out_of_reach());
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
            cage.chain.let_go();
            for gib in cage.prefab.gibs {
                let vel = Vec2::from(gib.vel) + Vec2::new(0.0, speed);
                let image = &sprites.corpse_cages;
                throw(&mut commands, image, &gib.sprite, cage.pos, vel, gib.life);
            }
            emit_vfx(&mut vfx, corpse_blood(cage.pos));
            emit_sfx(&mut sfx, Sfx::CageBurst);
        }
        if cage.motion == Motion::Gone && cage.chain.is_gone() {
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
