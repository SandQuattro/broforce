//! The bullets of the enemies.

use bevy::prelude::*;

use super::blindness::Stray;
use super::brutes::batter_mook;
use super::hits::{bullet_strikes, bullet_sweep_samples};
use super::mooks::{Mook, MookExtra};
use super::thrown_mooks::ThrownMook;
use super::{DoodadSprites, feet_of, rect_contains};
use crate::coop::{PlayerSlot, slot_of};
use crate::flame_worm::enemy_step;
use crate::gore;
use crate::hearing::{Whisper, emit_whisper};
use crate::player::bros::damage_single_cell;
use crate::player::parachute::Parachute;
use crate::player::rider::OnBack;
use crate::player::{
    HERO_MIDDLE, Player, PlayerFeedback, PlayerIntro, SPRITE_OFFSET_Y, reset_to_spawn, ring_at_wall,
};
use crate::terrain::{TerrainGrid, sweep_hit_solid_cell};
use crate::vfx::{VfxEvent, emit_vfx};

/// `Mook.UseFire` and `MookBigGuy.UseFire`, and the `life` of `Bullet Mook`.
pub(super) const ENEMY_BULLET_SPEED: f32 = 400.0;
pub(super) const ENEMY_BULLET_LIFE: f32 = 0.45;

#[derive(Component)]
pub struct EnemyBullet {
    pub vel: Vec2,
    pub life: f32,
}

/// Neutral wild projectile (`firingPlayerNum = -15`, e.g. cooking explosive
/// ammunition crates): hurts both heroes and all mooks with the given damage.
#[derive(Component, Clone, Copy, Debug)]
pub struct WildBullet(pub i32);

pub(super) const ENEMY_BULLET_DAMAGE: i32 = 1;
/// `projectileSize`, and a half of it above and below.
const ENEMY_BULLET_REACH: Vec2 = Vec2::new(8.0, 4.0);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_enemy_bullets(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut player_q: Query<(
        Option<&PlayerSlot>,
        &mut Player,
        &mut Transform,
        Option<&PlayerIntro>,
        Option<&mut crate::player::PlayerLife>,
        &mut Parachute,
    )>,
    mut tanks: Query<
        (
            Entity,
            &mut crate::player::bros::tank_bro_tank::TankBroTank,
            &Transform,
        ),
        (Without<Player>, Without<EnemyBullet>),
    >,
    mut bullets: Query<
        (
            Entity,
            &mut EnemyBullet,
            &mut Transform,
            Option<&Stray>,
            Option<&WildBullet>,
        ),
        Without<Player>,
    >,
    mut riders: Query<(&mut OnBack, &Transform), (Without<Player>, Without<EnemyBullet>)>,
    mut thrown: Query<(&mut ThrownMook, &Transform), (Without<Player>, Without<EnemyBullet>)>,
    mut aliens: Query<
        (Entity, &mut Mook, &mut MookExtra, &Transform),
        (Without<Player>, Without<EnemyBullet>),
    >,
    sprites: Option<Res<DoodadSprites>>,
    mut enemy_booms: Option<MessageReader<crate::player::EnemyExplosion>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let boarded = fb.extraction.as_deref().is_some_and(|e| e.is_boarded());
    let world_size = grid.world_size();
    let piloted_tanks: Vec<Entity> = fb.all_buffs().filter_map(|b| b.tank_bro.piloting).collect();
    let pilots = |slot: Option<&PlayerSlot>, fb: &PlayerFeedback| {
        let buffs = fb.buffs_for(slot_of(slot).0);
        buffs.is_some_and(|b| b.tank_bro.piloting.is_some())
    };
    if let Some(reader) = enemy_booms.as_mut() {
        for &eb in reader.read() {
            for (mut back, tf) in &mut riders {
                let feet = feet_of(tf, SPRITE_OFFSET_Y);
                if (feet + HERO_MIDDLE).distance(eb.pos) < eb.radius {
                    let away_x = if feet.x >= eb.pos.x { 1.0 } else { -1.0 };
                    back.kill(Vec2::new(away_x * 200.0, 220.0));
                }
            }
            for (te, mut tank, ttf) in &mut tanks {
                let tank_feet = ttf.translation.truncate()
                    - Vec2::new(0.0, crate::player::bros::tank_bro_tank::TANK_OFFSET_Y);
                let tank_center = tank_feet + Vec2::new(0.0, 14.0);
                if tank_center.distance(eb.pos) < eb.radius {
                    let is_piloted = piloted_tanks.contains(&te);
                    crate::player::bros::tank_bro_tank::damage_tank(
                        &mut tank, eb.damage, false, is_piloted,
                    );
                }
            }
            if !boarded {
                for (slot, mut player, mut player_tf, intro, life, _) in &mut player_q {
                    let buffs = fb.buffs_for(slot_of(slot).0);
                    let is_safe = buffs.is_some_and(|b| b.is_out_of_reach());
                    if is_safe
                        || intro.is_some_and(|i| i.pending)
                        || life.as_deref().is_some_and(|l| l.dead)
                    {
                        continue;
                    }
                    let feet = feet_of(&player_tf, SPRITE_OFFSET_Y);
                    if (feet + HERO_MIDDLE).distance(eb.pos) < eb.radius {
                        if let Some(mut life) = life {
                            if !life.dead && life.invuln <= 0.0 {
                                life.dead = true;
                                life.timer = 1.8;
                                life.hit_applied = false;
                                let away_x = if feet.x >= eb.pos.x { 1.0 } else { -1.0 };
                                player.vel = Vec2::new(away_x * 200.0, 220.0);
                            }
                        } else {
                            reset_to_spawn(&mut player, &mut player_tf);
                        }
                    }
                }
            }
        }
    }
    for (entity, mut bullet, mut tf, stray, wild) in &mut bullets {
        let dmg = wild.map_or(ENEMY_BULLET_DAMAGE, |w| w.0);
        bullet.life -= dt;
        let prev = tf.translation.truncate();
        let next = prev + bullet.vel * dt;
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        let out = next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y;
        let samples = bullet_sweep_samples(Some(&grid), prev, next, Vec2::splat(3.0), true);
        let mut hit = false;
        // Both piloted and pilotless TankBroTank entities absorb enemy bullets.
        for (te, mut tank, ttf) in tanks.iter_mut().filter(|_| stray.is_none()) {
            let tank_feet = ttf.translation.truncate()
                - Vec2::new(0.0, crate::player::bros::tank_bro_tank::TANK_OFFSET_Y);
            let tank_center = tank_feet + Vec2::new(0.0, 14.0);
            if samples
                .iter()
                .any(|&sp| rect_contains(tank_center, Vec2::new(15.0, 15.0), sp))
            {
                let is_piloted = piloted_tanks.contains(&te);
                crate::player::bros::tank_bro_tank::damage_tank(&mut tank, 1, false, is_piloted);
                hit = true;
                break;
            }
        }
        for (mut thrown, mtf) in thrown.iter_mut().filter(|(t, _)| t.catches_bullets) {
            let center = feet_of(mtf, SPRITE_OFFSET_Y) + Vec2::new(0.0, 6.0);
            let half = Vec2::new(8.0, 9.0);
            if !hit && samples.iter().any(|&sp| rect_contains(center, half, sp)) {
                thrown.shot = Some(Vec2::new(bullet.vel.x * 0.3, 90.0));
                hit = true;
            }
        }
        if !hit && stray.is_none() && !boarded {
            let chest = Vec2::new(0.0, 9.5);
            let half = Vec2::new(7.5, 11.5);
            for (slot, mut player, mut player_tf, intro, life, mut chute) in &mut player_q {
                let mut rider = (riders.iter_mut())
                    .find(|(back, _)| back.hero() == slot_of(slot))
                    .map(|(back, tf)| (back, feet_of(tf, SPRITE_OFFSET_Y)));
                if pilots(slot, &fb)
                    || intro.is_some_and(|i| i.pending)
                    || life.as_deref().is_some_and(|l| l.dead)
                {
                    continue;
                }
                let feet = feet_of(&player_tf, SPRITE_OFFSET_Y);
                // `Map.HitUnits` leaves out the invulnerable: shots fly through them.
                let is_safe = life.as_deref().is_some_and(|l| l.invuln > 0.0);
                // The mook on his back takes the bullets from behind.
                let first = samples.iter().find_map(|&sp| {
                    let shields = rider
                        .as_ref()
                        .is_some_and(|(_, feet)| rect_contains(*feet + chest, half, sp));
                    (shields || !is_safe && rect_contains(feet + chest, half, sp))
                        .then_some(shields)
                });
                if first == Some(true)
                    && let Some((back, _)) = &mut rider
                {
                    back.kill(Vec2::new(bullet.vel.x * 0.3, 90.0));
                    hit = true;
                    break;
                } else if first.is_some() {
                    if let Some(mut life) = life {
                        life.dead = true;
                        life.timer = 1.8; // HeroController.broRespawnDelay
                        life.hit_applied = false;
                    } else {
                        reset_to_spawn(&mut player, &mut player_tf);
                    }
                    hit = true;
                    break;
                } else if chute.takes_shot(feet, &samples, life.map(Mut::into_inner)) {
                    hit = true;
                    break;
                }
            }
        }
        let struck = samples.iter().filter(|_| !hit).find_map(|&at| {
            let is_struck = |(who, mook, ex, tf): &(Entity, &Mook, &MookExtra, &Transform)| {
                let feet = feet_of(tf, ex.kind.frame_dims().2);
                let size = ex.kind.unit_size();
                let is_foe = match stray {
                    Some(Stray(shooter)) => who != shooter,
                    None if wild.is_some() => true,
                    None => ex.kind.is_enemy_of_mooks(),
                };
                mook.alive && is_foe && bullet_strikes(at, ENEMY_BULLET_REACH, feet, size)
            };
            Some((aliens.iter().find(is_struck)?.0, at.y))
        });
        if let Some((alien, height)) = struck
            && let Ok((_, mut mook, mut ex, tf)) = aliens.get_mut(alien)
        {
            hit = true;
            let feet = feet_of(tf, ex.kind.frame_dims().2);
            gore::gush(&mut fb.vfx, ex.kind, feet, height, bullet.vel);
            batter_mook(
                &mut commands,
                &mut fb,
                &mut None,
                sprites.as_deref(),
                (alien, &mut mook, &mut ex, tf),
                dmg,
                gore::thrown_by(bullet.vel),
            );
            if mook.alive {
                let by = bullet.vel.x;
                emit_whisper(&mut fb.whispers, Whisper::Blow { whom: alien, by });
            }
        }
        let mut end = next;
        if !hit {
            if let Some((tx, ty, at)) = sweep_hit_solid_cell(&grid, prev, next, Vec2::splat(3.0)) {
                hit = true;
                end = ring_at_wall(prev, at, (tx, ty));
                damage_single_cell(&mut grid, &mut fb, tx, ty, at, dmg);
            }
            hit |= bullet.life <= 0.0 || out;
        }
        if hit {
            if !out {
                let pop = VfxEvent::ProjectilePop {
                    pos: end,
                    large: false,
                };
                emit_vfx(&mut fb.vfx, pop);
            }
            commands.entity(entity).try_despawn();
        }
    }
}
