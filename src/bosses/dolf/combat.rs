//! Dolf terrain crush, landing shockwave blast, and incoming hit detection (`strike_dolf`).

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::bosses::BossIo;
use crate::doodads::{BlindPulse, MookKind};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Bullet, EnemyExplosion, Explosion, StrikeBox, UnitBlast};
use crate::terrain::{CellDamageResult, crush_terrain_cell};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

use super::{DolfAction, DolfBoss, HALF_WIDTH, is_visible};

pub(super) fn crush_cell(io: &mut BossIo, col: i32, row: i32) {
    if col >= 0
        && row >= 0
        && io.grid.is_solid(col, row)
        && let Some(hp) = io.terrain_hp.as_deref_mut()
        && crush_terrain_cell(&mut io.grid, hp, col as usize, row as usize, 10)
            != CellDamageResult::None
        && let Some(d) = io.dirty.as_deref_mut()
    {
        d.0 = true;
    }
}

pub(super) fn make_land_blast(
    boss: &mut DolfBoss,
    io: &mut BossIo,
    shake: &mut Option<ResMut<CameraShake>>,
    hero_feet: Option<Vec2>,
) {
    let blast_pos = Vec2::new(boss.feet.x, boss.feet.y + 16.0);
    io.booms.write(Explosion {
        pos: blast_pos,
        radius: 32.0,
        damage: 25,
        units: UnitBlast::new(32.0, 20.0, 150.0, 90.0),
        ..default()
    });
    if let Some(eb) = io.enemy_booms.as_deref_mut() {
        eb.write(EnemyExplosion {
            pos: blast_pos,
            radius: 32.0,
            damage: 25,
        });
    }
    let base_col = ((blast_pos.x + TILE * 0.5) / TILE).floor() as i32;
    let base_row = ((blast_pos.y + TILE * 0.5) / TILE).floor() as i32;
    for dc in -3..=3 {
        for dr in -3..=3 {
            let cell_pos = Vec2::new((base_col + dc) as f32 * TILE, (base_row + dr) as f32 * TILE);
            if cell_pos.distance(blast_pos) <= 56.0 {
                crush_cell(io, base_col + dc, base_row + dr);
            }
        }
    }
    emit_vfx(
        &mut io.vfx,
        VfxEvent::Explosion {
            pos: boss.feet + Vec2::Y * 4.0,
            radius: 40.0,
        },
    );
    if let Some(s) = shake.as_deref_mut() {
        s.trauma = s.trauma.max(0.85);
    }
    emit_sfx(&mut io.sfx, Sfx::SatanStomp);
    if hero_feet
        .is_some_and(|h| (h.x - boss.feet.x).abs() < 48.0 && (h.y - boss.feet.y).abs() < 48.0)
    {
        emit_sfx(&mut io.sfx, Sfx::DolfLand);
    }
    boss.crouch_time = 0.33;
}

/// Player bullets, explosions, and flashbangs hitting Dolf.
#[allow(clippy::too_many_arguments)]
pub fn strike_dolf(
    mut commands: Commands,
    mut booms: Local<MessageCursor<Explosion>>,
    mut blinds: Local<MessageCursor<BlindPulse>>,
    all_booms: Option<Res<Messages<Explosion>>>,
    all_blinds: Option<Res<Messages<BlindPulse>>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    cam_q: Query<&Transform, With<ParallaxCamera>>,
    mut dolfs: Query<&mut DolfBoss>,
    shots: Query<(Entity, &Bullet, &Transform, Option<&StrikeBox>)>,
) {
    let explosions: Vec<Explosion> = all_booms
        .as_deref()
        .map_or(vec![], |m| booms.read(m).copied().collect());
    let blind_pulses: Vec<BlindPulse> = all_blinds
        .as_deref()
        .map_or(vec![], |m| blinds.read(m).copied().collect());
    let cam = cam_q.single().ok().map(|t| t.translation.truncate());

    for mut boss in &mut dolfs {
        if boss.dead {
            continue;
        }
        let body = boss.body_rect();
        let center = body.center();
        let visible = cam.is_none_or(|c| is_visible(c, boss.feet + Vec2::Y * 10.0, 24.0, 32.0));

        for pulse in &blind_pulses {
            if center.distance(pulse.pos) <= pulse.reach + HALF_WIDTH {
                boss.blind_time = 1.8;
                boss.action_queue.clear();
                let wait = 1.0 + boss.rand_unit();
                boss.action_queue.push_back(DolfAction::Wait(wait));
            }
        }

        if !visible {
            continue;
        }

        for boom in &explosions {
            let delta = center - boom.pos;
            let dist = delta.length();
            if dist <= boom.radius + HALF_WIDTH {
                let falloff = (1.0 - dist / (boom.radius + HALF_WIDTH + 8.0)).clamp(0.25, 1.0);
                let dmg = ((boom.damage as f32) * falloff).ceil() as i32;
                let dir_x = if delta.x.abs() > 1.0 {
                    delta.x.signum()
                } else {
                    1.0
                };
                if boss.damage(dmg, dir_x * boom.units.force * 0.5, boom.units.lift) {
                    emit_sfx(&mut sfx, Sfx::DolfHit);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::Blood {
                            kind: MookKind::BigGuy,
                            pos: center,
                            count: 6,
                            force: 80.0,
                            vel: Vec2::new(dir_x * 60.0, 40.0),
                        },
                    );
                }
            }
        }

        for (entity, bullet, tf, strike) in &shots {
            let pos = tf.translation.truncate();
            let hit = if let Some(s) = strike {
                let b_rect = Rect::from_center_half_size(pos, s.half);
                !body.intersect(b_rect).is_empty()
            } else {
                body.contains(pos)
            };
            if hit {
                let knock_x = bullet.vel.x.signum() * 30.0;
                if boss.damage(bullet.def.damage.max(1), knock_x, 80.0) {
                    emit_sfx(&mut sfx, Sfx::DolfHit);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::Blood {
                            kind: MookKind::BigGuy,
                            pos,
                            count: 4,
                            force: 60.0,
                            vel: bullet.vel * 0.2,
                        },
                    );
                }
                if strike.is_none() {
                    commands.entity(entity).despawn();
                }
            }
        }
    }
}
