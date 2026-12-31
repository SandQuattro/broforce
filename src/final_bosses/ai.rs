#![allow(clippy::too_many_arguments)]

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{DoodadSprites, EnemyBullet, MookKind, Z_ENEMY_BULLET, spawn_mook_entity};
use crate::enemies::{EnemyBomb, EnemyRocket};
use crate::hanging::chance;
use crate::terrain::{TerrainGrid, move_and_collide};

use super::{FinalBoss, FinalBossKind, FinalBossSprites, GRAVITY, SatanLaserBeam};

pub(super) fn step_boss_ai(
    commands: &mut Commands,
    boss: &mut FinalBoss,
    tf: &mut Transform,
    sp: &mut Sprite,
    pos: Vec2,
    hf: Vec2,
    dx: f32,
    elapsed: f32,
    dt: f32,
    grid: &TerrainGrid,
    doodad_sprites: Option<&DoodadSprites>,
    boss_sprites: Option<&FinalBossSprites>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
) {
    match boss.kind {
        FinalBossKind::MammothKopter => {
            let target = Vec2::new(
                boss.home.x + (elapsed * 0.85).sin() * 130.0,
                boss.home.y + (elapsed * 1.9).sin() * 18.0,
            );
            let to = target - pos;
            let cur_vel = boss.vel;
            boss.vel += (to * 2.5 - cur_vel) * (dt * 3.0).min(1.0);
            tf.translation.x += boss.vel.x * dt;
            tf.translation.y += boss.vel.y * dt;
            sp.flip_x = boss.facing > 0.0;
            if boss.attack_timer <= 0.0 {
                boss.attack_cycle = boss.attack_cycle.wrapping_add(1);
                boss.attack_timer = if boss.phase2 { 0.85 } else { 1.15 };
                let dir = (hf - pos).normalize_or_zero();
                if boss.attack_cycle.is_multiple_of(3) {
                    // 3-rocket volley!
                    let rimg = doodad_sprites
                        .map(|s| s.enemy_rocket.clone())
                        .unwrap_or_default();
                    for spread in [-16.0, 0.0, 16.0] {
                        EnemyRocket::new(dir * 165.0 + Vec2::new(0.0, spread), 2.4).launch(
                            commands,
                            rimg.clone(),
                            Vec3::new(pos.x, pos.y - 14.0, Z_ENEMY_BULLET + 0.2),
                        );
                    }
                    emit_sfx(sfx, Sfx::Rocket);
                } else {
                    // Twin minigun sweep!
                    let bimg = doodad_sprites.map(|s| s.bullet.clone()).unwrap_or_default();
                    for off in [-14.0, 14.0] {
                        commands.spawn((
                            EnemyBullet {
                                vel: dir * 280.0 + Vec2::new(off, 0.0),
                                life: 1.5,
                            },
                            Sprite {
                                image: bimg.clone(),
                                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                custom_size: Some(Vec2::splat(13.0)),
                                color: Color::srgb(1.0, 0.72, 0.25),
                                ..default()
                            },
                            Transform::from_xyz(pos.x + off, pos.y - 18.0, Z_ENEMY_BULLET),
                        ));
                    }
                    emit_sfx(sfx, Sfx::Rifle);
                }
            }
        }
        FinalBossKind::GoliathMech => {
            let mut feet = pos - Vec2::new(0.0, 38.0);
            boss.vel.x = if dx.abs() > 110.0 {
                boss.facing * 44.0
            } else {
                0.0
            };
            boss.vel.y = (boss.vel.y - GRAVITY * dt).max(-420.0);
            let (moved, _, hit_y) =
                move_and_collide(grid, feet, Vec2::new(42.0, 34.0), boss.vel * dt);
            if hit_y {
                boss.vel.y = 0.0;
            }
            feet = moved;
            tf.translation.x = feet.x;
            tf.translation.y = feet.y + 38.0;
            sp.flip_x = boss.facing > 0.0;
            if boss.attack_timer <= 0.0 {
                boss.attack_cycle = boss.attack_cycle.wrapping_add(1);
                boss.attack_timer = if boss.phase2 { 0.75 } else { 1.05 };
                if boss.attack_cycle.is_multiple_of(3) && hit_y {
                    // Leaping shockwave stomp!
                    boss.vel.y = 260.0;
                    emit_sfx(sfx, Sfx::Explosion);
                } else {
                    let rimg = doodad_sprites
                        .map(|s| s.enemy_rocket.clone())
                        .unwrap_or_default();
                    for dy in [-12.0, 12.0] {
                        let vel = Vec2::new(boss.facing * 90.0, 0.0);
                        EnemyRocket::seeking(vel, chance(elapsed + dy)).launch(
                            commands,
                            rimg.clone(),
                            Vec3::new(
                                feet.x + boss.facing * 42.0,
                                feet.y + 42.0 + dy * 0.5,
                                Z_ENEMY_BULLET + 0.1,
                            ),
                        );
                    }
                    emit_sfx(sfx, Sfx::Rocket);
                }
            }
        }
        FinalBossKind::AlienQueen => {
            // Subtle organic breathing pulse.
            tf.translation.y = boss.home.y + (elapsed * 3.0).sin() * 2.5;
            if boss.attack_timer <= 0.0 {
                boss.attack_cycle = boss.attack_cycle.wrapping_add(1);
                boss.attack_timer = if boss.phase2 { 1.15 } else { 1.55 };
                if boss.attack_cycle.is_multiple_of(3)
                    && let Some(dsp) = doodad_sprites
                {
                    // Spawn leaping Facehugger or Xenomorph!
                    let kind = if boss.phase2 {
                        MookKind::AlienXenomorph
                    } else {
                        MookKind::AlienFaceHugger
                    };
                    spawn_mook_entity(
                        commands,
                        dsp,
                        Vec2::new(pos.x - 86.0, pos.y - 20.0),
                        kind,
                        false,
                        true,
                    );
                    emit_sfx(sfx, Sfx::MookAlert);
                } else {
                    // Arcing green acid glob barrage!
                    let bimg = doodad_sprites.map(|s| s.bullet.clone()).unwrap_or_default();
                    for vx in [-110.0, -165.0, -220.0] {
                        commands.spawn((
                            EnemyBomb {
                                vel: Vec2::new(vx, 195.0),
                                life: 2.3,
                            },
                            Sprite {
                                image: bimg.clone(),
                                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                custom_size: Some(Vec2::splat(14.0)),
                                color: Color::srgb(0.32, 1.0, 0.22),
                                ..default()
                            },
                            Transform::from_xyz(pos.x - 92.0, pos.y + 4.0, Z_ENEMY_BULLET + 0.1),
                        ));
                    }
                    emit_sfx(sfx, Sfx::BroThrow);
                }
            }
        }
        FinalBossKind::MegaSatan => {
            // Towering final boss hovers/looms ominously over Hell!
            tf.translation.y = boss.home.y + (elapsed * 1.8).sin() * 6.0;
            if boss.attack_timer <= 0.0 {
                boss.attack_cycle = boss.attack_cycle.wrapping_add(1);
                boss.attack_timer = if boss.phase2 { 0.95 } else { 1.35 };
                let eye_pos = pos + Vec2::new(0.0, 56.0);
                let dir = (hf + Vec2::new(0.0, 10.0) - eye_pos).normalize_or_zero();
                if boss.attack_cycle.is_multiple_of(2) {
                    // Third-eye sweeping `Laser Satan Ray` fan!
                    if let Some(fbs) = boss_sprites {
                        let count: &[f32] = if boss.phase2 {
                            &[-0.24, -0.12, 0.0, 0.12, 0.24]
                        } else {
                            &[-0.16, 0.0, 0.16]
                        };
                        for &ang in count {
                            let v = Vec2::from_angle(ang).rotate(dir) * 285.0;
                            commands.spawn((
                                SatanLaserBeam { vel: v, life: 1.8 },
                                Sprite {
                                    image: fbs.satan_laser.clone(),
                                    custom_size: Some(Vec2::new(40.0, 14.0)),
                                    ..default()
                                },
                                Transform::from_xyz(eye_pos.x, eye_pos.y, Z_ENEMY_BULLET + 0.35)
                                    .with_rotation(Quat::from_rotation_z(v.y.atan2(v.x))),
                            ));
                        }
                    }
                    emit_sfx(sfx, Sfx::LaserBeam);
                } else {
                    // `BossSatanRainOfFire`: fiery meteors arcing toward hero!
                    let bimg = doodad_sprites.map(|s| s.bullet.clone()).unwrap_or_default();
                    for offset in [-110.0, -45.0, 20.0, 85.0] {
                        commands.spawn((
                            EnemyBomb {
                                vel: Vec2::new((hf.x + offset - pos.x).clamp(-220.0, 220.0), 210.0),
                                life: 2.6,
                            },
                            Sprite {
                                image: bimg.clone(),
                                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                custom_size: Some(Vec2::splat(16.0)),
                                color: Color::srgb(1.0, 0.38, 0.10),
                                ..default()
                            },
                            Transform::from_xyz(
                                pos.x + offset * 0.4,
                                pos.y + 72.0,
                                Z_ENEMY_BULLET + 0.2,
                            ),
                        ));
                    }
                    emit_sfx(sfx, Sfx::SatanLaugh);
                }
            }
        }
    }
}
