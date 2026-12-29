//! The bullets of the enemies.

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use super::brutes::batter_mook;
use super::hits::{bullet_strikes, bullet_sweep_samples};
use super::mooks::{Mook, MookExtra};
use super::thrown_mooks::ThrownMook;
use super::{DoodadSprites, feet_of, rect_contains};
use crate::flame_worm::enemy_step;
use crate::gore;
use crate::hearing::{Whisper, emit_whisper};
use crate::player::bros::damage_single_cell;
use crate::player::parachute::Parachute;
use crate::player::rider::OnBack;
use crate::player::{
    Explosion, GrenadeBlast, Player, PlayerFeedback, PlayerIntro, SPRITE_OFFSET_Y, reset_to_spawn,
    ring_at_wall,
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
    mut bullets: Query<(Entity, &mut EnemyBullet, &mut Transform, &mut Sprite), Without<Player>>,
    mut riders: Query<(&mut OnBack, &Transform), (Without<Player>, Without<EnemyBullet>)>,
    mut thrown: Query<(&mut ThrownMook, &Transform), (Without<Player>, Without<EnemyBullet>)>,
    mut aliens: Query<
        (Entity, &mut Mook, &mut MookExtra, &Transform),
        (Without<Player>, Without<EnemyBullet>),
    >,
    sprites: Option<Res<DoodadSprites>>,
    mut enemy_booms: Option<MessageReader<crate::player::EnemyExplosion>>,
    mut own_booms: Local<MessageCursor<Explosion>>,
    mut grenades: Option<MessageReader<GrenadeBlast>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let boarded = fb.extraction.as_deref().is_some_and(|e| e.is_boarded());
    let world_size = grid.world_size();
    let piloted_tank = fb.buffs.as_deref().and_then(|b| b.tank_bro.piloting);
    let mut rider = riders.single_mut().ok().map(|(back, tf)| {
        let center = feet_of(tf, SPRITE_OFFSET_Y) + Vec2::new(0.0, 9.5);
        (back, center)
    });
    if let Some(reader) = enemy_booms.as_mut() {
        let buff_invuln = fb.buffs.as_deref().is_some_and(|b| b.is_invulnerable());
        for &eb in reader.read() {
            if let Some((back, center)) = &mut rider
                && center.distance(eb.pos) <= eb.radius + 7.5
            {
                let away_x = if center.x >= eb.pos.x { 1.0 } else { -1.0 };
                back.kill(Vec2::new(away_x * 200.0, 220.0));
            }
            for (te, mut tank, ttf) in &mut tanks {
                let tank_feet = ttf.translation.truncate()
                    - Vec2::new(0.0, crate::player::bros::tank_bro_tank::TANK_OFFSET_Y);
                let tank_center = tank_feet + Vec2::new(0.0, 14.0);
                if tank_center.distance(eb.pos) <= eb.radius + 15.0 {
                    let is_piloted = piloted_tank == Some(te);
                    crate::player::bros::tank_bro_tank::damage_tank(
                        &mut tank, eb.damage, false, is_piloted,
                    );
                }
            }
            if !boarded
                && piloted_tank.is_none()
                && !buff_invuln
                && let Ok((mut player, mut player_tf, intro, life, _)) = player_q.single_mut()
                && !intro.is_some_and(|i| i.pending)
                && !life.as_deref().is_some_and(|l| l.dead)
            {
                let feet = feet_of(&player_tf, SPRITE_OFFSET_Y);
                let center = feet + Vec2::new(0.0, 9.5);
                if center.distance(eb.pos) <= eb.radius + 7.5 {
                    if let Some(mut life) = life {
                        if !life.dead && life.invuln <= 0.0 {
                            life.dead = true;
                            life.timer = 1.8;
                            life.hit_applied = false;
                            let away_x = if center.x >= eb.pos.x { 1.0 } else { -1.0 };
                            player.vel = Vec2::new(away_x * 200.0, 220.0);
                        }
                    } else {
                        reset_to_spawn(&mut player, &mut player_tf);
                    }
                }
            }
        }
    }
    for (entity, mut bullet, mut tf, _sprite) in &mut bullets {
        bullet.life -= dt;
        let prev = tf.translation.truncate();
        let next = prev + bullet.vel * dt;
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        let out = next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y;
        let samples = bullet_sweep_samples(Some(&grid), prev, next, Vec2::splat(3.0), true);
        let mut hit = false;
        // Both piloted and pilotless TankBroTank entities absorb enemy bullets.
        for (te, mut tank, ttf) in &mut tanks {
            let tank_feet = ttf.translation.truncate()
                - Vec2::new(0.0, crate::player::bros::tank_bro_tank::TANK_OFFSET_Y);
            let tank_center = tank_feet + Vec2::new(0.0, 14.0);
            if samples
                .iter()
                .any(|&sp| rect_contains(tank_center, Vec2::new(15.0, 15.0), sp))
            {
                let is_piloted = piloted_tank == Some(te);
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
        if !hit
            && !boarded
            && piloted_tank.is_none()
            && let Ok((mut player, mut player_tf, intro, life, mut chute)) = player_q.single_mut()
            && !intro.is_some_and(|i| i.pending)
            && !life.as_deref().is_some_and(|l| l.dead)
        {
            let feet = feet_of(&player_tf, SPRITE_OFFSET_Y);
            let center = feet + Vec2::new(0.0, 9.5);
            let half = Vec2::new(7.5, 11.5);
            // `Map.HitUnits` leaves out the invulnerable: shots fly through them.
            let is_safe = life.as_deref().is_some_and(|l| l.invuln > 0.0);
            // The mook on his back takes the bullets from behind.
            let first = samples.iter().find_map(|&sp| {
                let shields = rider
                    .as_ref()
                    .is_some_and(|(_, center)| rect_contains(*center, half, sp));
                (shields || !is_safe && rect_contains(center, half, sp)).then_some(shields)
            });
            if first == Some(true)
                && let Some((back, _)) = &mut rider
            {
                back.kill(Vec2::new(bullet.vel.x * 0.3, 90.0));
                hit = true;
            } else if first.is_some() {
                if let Some(mut life) = life {
                    life.dead = true;
                    life.timer = 1.8; // HeroController.broRespawnDelay
                    life.hit_applied = false;
                } else {
                    reset_to_spawn(&mut player, &mut player_tf);
                }
                hit = true;
            } else {
                hit = chute.takes_shot(feet, &samples, life.map(Mut::into_inner));
            }
        }
        let struck = samples.iter().filter(|_| !hit).find_map(|&at| {
            let is_struck = |(_, mook, ex, tf): &(Entity, &Mook, &MookExtra, &Transform)| {
                let feet = feet_of(tf, ex.kind.frame_dims().2);
                let size = ex.kind.unit_size();
                let is_foe = mook.alive && ex.kind.is_enemy_of_mooks();
                is_foe && bullet_strikes(at, ENEMY_BULLET_REACH, feet, size)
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
                ENEMY_BULLET_DAMAGE,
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
                damage_single_cell(&mut grid, &mut fb, tx, ty, at, ENEMY_BULLET_DAMAGE);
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

    // `Map.ExplodeUnits` (`Map.cs:3919-3926`): player's own rockets/
    // dynamite do NOT deal friendly-fire damage in Campaign, but `knockSelf: true`
    // launches the hero with the blast shockwave (enabling rocket-jumps & bomb knockback).
    // A grenade does it in `throw_heroes_up`.
    let grenades: Vec<Vec2> = (grenades.iter_mut())
        .flat_map(|blasts| blasts.read().map(|blast| blast.pos))
        .collect();
    if let Some(booms) = fb.booms.as_deref() {
        for boom in own_booms.read(booms) {
            if grenades.contains(&boom.pos) {
                continue;
            }
            if !boarded
                && piloted_tank.is_none()
                && let Ok((mut player, player_tf, intro, life, mut chute)) = player_q.single_mut()
                && !intro.is_some_and(|i| i.pending)
                && !life.as_deref().is_some_and(|l| l.dead)
            {
                let feet = feet_of(&player_tf, SPRITE_OFFSET_Y);
                let center = feet + Vec2::new(0.0, 9.5);
                let diff = center - boom.pos;
                let dist = diff.length();
                if dist < boom.radius * 1.15 {
                    let denom = dist.max(65.0);
                    let kx = (diff.x / denom) * 240.0;
                    let ky = (diff.y / denom) * 240.0 + 220.0;
                    player.vel.x = (player.vel.x + kx).clamp(-280.0, 280.0);
                    player.vel.y = (player.vel.y + ky).clamp(-400.0, 340.0);
                    player.grounded = false;
                    chute.knock(ky, life.map(Mut::into_inner));
                }
            }
        }
    }
}
