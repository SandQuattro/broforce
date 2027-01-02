//! Combat hit resolution (`strike_giant_boss_worms`), AI/attack/death update
//! (`update_giant_boss_worms`), and visual posing for [`AlienGiantBossSandworm`].

use std::f32::consts::FRAC_PI_2;

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use super::super::InteractiveSprites;
use super::boss_worm::{AlienGiantBossSandworm, BossHeadAnim, ground_height_in_front};
use super::*;
use crate::audio::{Sfx, emit_sfx};
use crate::boomer::Vomit;
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, Z_ENEMY_BULLET, nearest,
    spawn_mook_entity, unit_in_reach,
};
use crate::enemies::EnemyRocket;
use crate::flame_worm::{CRUSH_DAMAGE, FRAME, enemy_step, strike_all};
use crate::hanging::chance;
use crate::parallax::ParallaxCamera;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Grenade, Player, PlayerFeedback, StrikeBox, end_shot,
};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};

/// Applies player bullets, melee strikes, grenades, and explosions to `AlienGiantBossSandworm`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn strike_giant_boss_worms(
    mut commands: Commands,
    mut fb: PlayerFeedback,
    mut boom_cursor: Local<MessageCursor<Explosion>>,
    mut worms: Query<&mut AlienGiantBossSandworm>,
    mut bullets: Query<(Entity, &mut Bullet, &Transform), Without<StrikeBox>>,
    strikes: Query<(&Bullet, &Transform), With<StrikeBox>>,
    grenades: Query<(Entity, &Grenade, &Transform)>,
) {
    let blasts: Vec<Explosion> = fb
        .booms
        .as_deref()
        .map(|m| boom_cursor.read(m).copied().collect())
        .unwrap_or_default();

    for mut worm in &mut worms {
        if !worm.activated || worm.hp <= 0 {
            continue;
        }
        let (head, balls) = worm.pose();

        // Player projectiles.
        for (be, mut bullet, tf) in &mut bullets {
            let pos = tf.translation.truncate();
            if let Some(is_head) = worm.hit_test(head, &balls, pos, 4.0) {
                let dmg = bullet.def.damage.max(1);
                worm.take_damage(dmg, is_head, pos, bullet.vel, &mut fb);
                bullet.pierce_left -= 1;
                if bullet.pierce_left <= 0 {
                    end_shot(&mut commands, &mut fb.sfx, &mut fb.vfx, be, &bullet, pos);
                }
            }
        }

        // Melee strikes.
        for (strike, tf) in &strikes {
            let pos = tf.translation.truncate();
            if let Some(is_head) = worm.hit_test(head, &balls, pos, 10.0) {
                worm.take_damage(strike.def.damage.max(1), is_head, pos, strike.vel, &mut fb);
            }
        }

        // Grenades hitting head (`grenadeInstantDeath = false`: deals 2x grenade damage + stun).
        for (ge, gren, tf) in &grenades {
            let pos = tf.translation.truncate();
            if pos.distance(head.0) <= 28.0 {
                let dmg = (gren.def.damage.max(10)) * 2;
                worm.stun(0.3, &mut fb);
                worm.take_damage(dmg, true, pos, gren.vel, &mut fb);
                emit_sfx(&mut fb.sfx, Sfx::Explosion);
                emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius: 40.0 });
                commands.entity(ge).try_despawn();
            }
        }

        // Explosions.
        for blast in &blasts {
            if let Some(is_head) = worm.hit_test(head, &balls, blast.pos, blast.radius) {
                worm.take_damage(
                    blast.damage.max(12),
                    is_head,
                    blast.pos,
                    Vec2::ZERO,
                    &mut fb,
                );
            }
        }
    }
}

/// Updates `AlienGiantBossSandworm` AI, rising, acid vomit, rocket battery, bite, legs,
/// rupture death, and sprite poses.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_giant_boss_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    inter_sprites: Option<Res<InteractiveSprites>>,
    roster: Option<Res<crate::coop::CoopRoster>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<HawaiiWormPart>)>,
    mut worms: Query<&mut AlienGiantBossSandworm>,
    mut parts: Query<
        (&mut Transform, &mut Sprite),
        (
            With<HawaiiWormPart>,
            Without<ParallaxCamera>,
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
        ),
    >,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let cam = cameras.single().ok();
    let players = roster.as_deref().map_or(1, |r| r.joined_count());
    let heroes = hero.all_feet();
    let middles = heroes.iter().map(|feet| *feet + Vec2::new(0.0, 9.5));

    for mut worm in &mut worms {
        if !worm.coop_scaled {
            worm.coop_scaled = true;
            if players > 1 {
                let scaled = crate::boss_strikes::scale_coop_hp(worm.max_hp, players, 0.33);
                worm.hp = scaled;
                worm.max_hp = scaled;
            }
        }
        if !worm.activated {
            let act_pt = Vec2::new(worm.start_x, worm.start_y);
            let visible = cam.is_none_or(|c| {
                let away = (act_pt - c.translation.truncate()).abs();
                away.cmple(view_half(c) + Vec2::splat(BOSS_ACTIVATION_OFFSET))
                    .all()
            });
            if visible {
                worm.delay -= dt;
                if worm.delay <= 0.0 {
                    worm.activated = true;
                    emit_sfx(&mut fb.sfx, Sfx::WormGreet);
                    worm.play_anim(BossHeadAnim::Bite);
                }
            }
            continue;
        }

        worm.step_anim(dt);
        worm.hurt_flash = (worm.hurt_flash - dt).max(0.0);
        worm.fire_delay -= dt;
        worm.bite_cooldown = (worm.bite_cooldown - dt).max(0.0);
        worm.secondary_hold_time -= dt;
        worm.secondary_fire_delay -= dt;

        // 1) Rising phase (`Y < highestPoint && health > 0`).
        if worm.y < worm.highest_point && worm.hp > 0 {
            worm.y = (worm.y + BOSS_RISE_SPEED * dt).min(worm.highest_point);
            if worm.y >= worm.highest_point {
                worm.y = worm.highest_point;
                worm.battery.reveal();
                worm.anim_playing = false;
            }
            // Carve terrain while rising.
            worm.damage_ground_counter += dt;
            if worm.damage_ground_counter > 0.033 {
                worm.damage_ground_counter -= FRAME;
                let (head, _) = worm.pose();
                let ahead = Vec2::from_angle(head.1);
                let at = Vec2::new(worm.x, worm.y) + ahead * BOSS_DAMAGE_AHEAD;
                carve_ground(&mut grid, &mut fb, at, BOSS_DAMAGE_RADIUS, 10);
                strike_all(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    doodad_sprites.as_deref(),
                    &mut mooks,
                    &heroes,
                    (CRUSH_DAMAGE, Vec2::new(0.0, 100.0)),
                    |kind, feet| {
                        unit_in_reach(
                            at,
                            Vec2::splat(BOSS_DAMAGE_RADIUS * 0.5),
                            feet,
                            kind.unit_size(),
                        )
                    },
                );
            }
            if worm.y >= worm.highest_point - 64.0 {
                worm.target_angle = 0.0;
                worm.sin_counter += worm.sin_current_wiggle_speed * dt;
                worm.set_current_angle(dt);
            }
            worm.shake_counter += dt;
            if worm.shake_counter > BOSS_SHAKE_TIME {
                worm.shake_counter -= BOSS_SHAKE_TIME;
                if let Some(shake) = fb.shake.as_deref_mut() {
                    shake.trauma = shake.trauma.max(BOSS_SHAKE);
                }
            }
            pose_boss_visuals(
                &mut worm,
                &mut parts,
                inter_sprites.as_deref(),
                dt,
                &heroes,
                &mut enemy_booms,
            );
            continue;
        }

        worm.has_reached_top = true;

        // 2) Wiggle values (`RunWiggleValues`).
        worm.wiggle_counter += dt;
        if worm.hp < worm.max_hp {
            worm.rotation_speed +=
                (worm.max_rotation_speed * 1.5 - worm.rotation_speed) * (dt * 5.0).min(1.0);
        } else if worm.wiggle_counter >= 1.25 {
            worm.rotation_speed += (BOSS_MIN_ROT_SPEED - worm.rotation_speed) * (dt * 3.0).min(1.0);
        } else if worm.wiggle_counter >= 0.5 {
            worm.rotation_speed +=
                (worm.max_rotation_speed - worm.rotation_speed) * (dt * 2.0).min(1.0);
        }
        if worm.wiggle_counter < 1.0 {
            worm.sin_current_wiggle_angle +=
                (BOSS_SIN_MAX_ANGLE - worm.sin_current_wiggle_angle) * (dt * 4.0).min(1.0);
            worm.sin_current_wiggle_speed +=
                (BOSS_SIN_MAX_SPEED - worm.sin_current_wiggle_speed) * (dt * 4.0).min(1.0);
        } else {
            worm.sin_current_wiggle_angle +=
                (BOSS_SIN_MIN_ANGLE - worm.sin_current_wiggle_angle) * (dt * 2.0).min(1.0);
            worm.sin_current_wiggle_speed +=
                (BOSS_SIN_MIN_SPEED - worm.sin_current_wiggle_speed) * (dt * 2.0).min(1.0);
        }
        worm.sin_counter += worm.sin_current_wiggle_speed * dt;

        // 3) Spewing slime when stunned or dying (`RunSpewingSlime`).
        let (head, _) = worm.pose();
        let head_right = Vec2::from_angle(head.1);
        if worm.y > -50.0 && worm.spew_slime_time > 0.0 {
            worm.spew_slime_time -= dt;
            worm.spew_slime_counter += dt;
            if worm.spew_slime_counter >= 0.045 {
                worm.spew_slime_counter -= 0.045;
                let at = head.0 + head_right * 16.0;
                emit_alien_slime(&mut fb, at, 10, 90.0, head_right * 210.0);
            }
        }

        // 4) Dead vs Alive logic.
        if worm.hp <= 0 {
            if worm.death_delay > 0.0 {
                worm.death_delay -= dt;
                if worm.death_delay <= 0.0 {
                    worm.play_anim(BossHeadAnim::Dead);
                }
            } else {
                worm.death_counter += dt;
                if worm.death_counter > 0.1 {
                    let jitter = chance(time.elapsed_secs() + worm.death_ball_count as f32) * 0.045;
                    worm.death_counter -= 0.066 - jitter;
                    if worm.death_ball_count < BOSS_NECK_RUPTURE_COUNT.min(WORM_BALLS) {
                        let seg_idx = worm.death_ball_count;
                        worm.ruptured_mask[seg_idx] = true;
                        let (_, balls) = worm.pose();
                        let pos = balls[seg_idx].0;
                        emit_sfx(&mut fb.sfx, Sfx::GibSplat);
                        emit_alien_slime(&mut fb, pos, 20, 120.0, Vec2::ZERO);
                    }
                    worm.death_ball_count += 1;
                }
            }
            if worm.death_drop_delay < 1.0 {
                let target_wiggle =
                    (worm.sin_current_wiggle_angle * worm.death_drop_delay).max(0.0);
                worm.sin_current_wiggle_angle +=
                    (target_wiggle - worm.sin_current_wiggle_angle) * (dt * 16.0).min(1.0);
            }
            worm.target_angle = worm.sin_counter.sin() * worm.sin_current_wiggle_angle * 0.33;
            worm.set_current_angle(dt);
            worm.death_drop_delay -= dt;
            if worm.death_drop_delay <= 0.0 {
                worm.y_vel -= BOSS_DEATH_GRAVITY * dt;
                worm.y += worm.y_vel * dt;
            }
            pose_boss_visuals(
                &mut worm,
                &mut parts,
                inter_sprites.as_deref(),
                dt,
                &heroes,
                &mut enemy_booms,
            );
            continue;
        }

        // 5) Alive: bite check, vomit update, secondary rocket battery, targeting.
        let bite_pt = head.0 + head_right * BOSS_BITE_AHEAD;
        if worm.waiting_for_bite && worm.anim_playing && worm.anim_frame >= 6 {
            worm.waiting_for_bite = false;
            let force = head_right * BOSS_BITE_FORCE;
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                doodad_sprites.as_deref(),
                &mut mooks,
                &heroes,
                (BOSS_BITE_DAMAGE, force),
                |kind, feet| unit_in_reach(bite_pt, Vec2::splat(20.0), feet, kind.unit_size()),
            );
        } else if !worm.waiting_for_bite && worm.bite_cooldown <= 0.0 {
            let prey_near = heroes.iter().any(|&feet| {
                unit_in_reach(
                    bite_pt,
                    Vec2::splat(30.0),
                    feet,
                    MookKind::Regular.unit_size(),
                )
            });
            if prey_near {
                worm.bite_cooldown = BOSS_BITE_COOLDOWN;
                worm.waiting_for_bite = true;
                worm.play_anim(BossHeadAnim::Bite);
            }
        }

        // Step rocket battery (`BossBlockRocketBattery`, rotated 180° around Y on `Head`,
        // so `-transform.right == +head.right` fires rockets forward out of the pods).
        if let Some(barrel) = worm.battery.step(dt) {
            let head_up = Vec2::from_angle(head.1 + FRAC_PI_2);
            let local_fire = Vec2::new(13.0, 5.0 + 8.0 - (barrel as f32) * 10.0);
            let spawn_pos = head.0 + head_right * local_fire.x + head_up * local_fire.y;
            let vel = head_right * BOSS_ROCKET_SPEED;
            let img = doodad_sprites
                .as_deref()
                .map(|s| s.enemy_rocket.clone())
                .unwrap_or_default();
            let seed = chance(time.elapsed_secs() + barrel as f32 * 0.37);
            EnemyRocket::seeking(vel, seed).launch(
                &mut commands,
                img,
                spawn_pos.extend(Z_ENEMY_BULLET),
            );
            emit_sfx(&mut fb.sfx, Sfx::Rocket);
        }

        // Step active acid vomit (`RunVomitting`).
        if worm.vomitting {
            worm.vomit_time -= dt;
            if worm.vomit_time <= 0.0 {
                worm.vomitting = false;
                worm.firing_counter = worm.fire_rate;
                worm.play_anim(BossHeadAnim::Idle);
            } else if worm.vomit_time < 1.0 && worm.y > worm.highest_point && !worm.quick_spit {
                worm.y -= 24.0 * dt;
            }
            if worm.quick_spit {
                if worm.y > worm.highest_point {
                    worm.y -= 24.0 * dt;
                }
                worm.current_fire_speed = worm.fire_speed;
                let ramp = if worm.enraged { 0.5 } else { 1.0 };
                let max_spd = BOSS_FIRE_SPEED * if worm.enraged { 2.0 } else { 2.5 };
                worm.fire_speed =
                    (worm.fire_speed + BOSS_FIRE_SPEED * dt * ramp).clamp(BOSS_FIRE_SPEED, max_spd);
            }
            let anim_ready = !worm.waiting_for_anim_to_fire
                || (worm.anim_playing && worm.anim_frame + 2 >= worm.head_anim_frames_len());
            if anim_ready {
                worm.vomit_counter += dt;
                if worm.vomit_counter >= worm.vomit_rate {
                    if worm.vomit_counter > worm.vomit_rate * 3.0 {
                        worm.vomit_counter = worm.vomit_rate;
                    }
                    worm.vomit_counter -= worm.vomit_rate;
                    let head_up = Vec2::from_angle(head.1 + FRAC_PI_2);
                    let muzzle = head.0
                        + head_right * BOSS_HEAD_FIRE_OFFSET.x
                        + head_up * BOSS_HEAD_FIRE_OFFSET.y;
                    let vel = head_right * worm.current_fire_speed;
                    Vomit::spit(&mut commands, doodad_sprites.as_deref(), muzzle, vel);
                    emit_alien_slime(&mut fb, muzzle, 6, 100.0, vel * 0.7);
                    worm.waiting_for_anim_to_fire = false;
                    worm.fire_projectile_count += 1;
                    if worm.fire_projectile_count % 2 == 0
                        && let Some(shake) = fb.shake.as_deref_mut()
                    {
                        shake.trauma = shake.trauma.max(0.28);
                    }
                    if worm.fire_projectile_count % 6 == 1 {
                        emit_sfx(&mut fb.sfx, Sfx::WormVomit);
                    }
                }
            }
        } else if !worm.vomitting_setup {
            worm.max_rotation_speed +=
                (BOSS_MAX_ROT_SPEED - worm.max_rotation_speed) * (dt * 4.0).min(1.0);
        }

        // Aim & attack decision (`RunWormActivated` + `RunReadyToAttackLogic`).
        if worm.wiggle_counter < 0.0 {
            worm.target_angle = worm.sin_counter.sin() * worm.sin_current_wiggle_angle * 0.33;
            worm.set_current_angle(dt);
        } else if let Some(prey) = nearest(middles.clone(), head.0) {
            let mut diff = prey - head.0;
            let diff_centre = prey - Vec2::new(worm.x, worm.highest_point - 24.0);
            if diff.x.signum() != diff_centre.x.signum() {
                diff.x = diff_centre.x;
            }
            let dist = diff.length();
            let mut target = (-diff.x).atan2(diff.y).to_degrees() + BOSS_FIRING_ANGLE_OFFSET;
            if target > 180.0 {
                target -= 360.0;
            }
            if target < -180.0 {
                target += 360.0;
            }
            worm.target_angle = target;
            worm.current_fire_speed = worm.fire_speed;
            worm.set_current_angle(dt);

            // `RunReadyToAttackLogic`
            if worm.fire_delay < 0.0 && !worm.vomitting_setup && !worm.vomitting {
                worm.firing_counter -= dt;
                if worm.firing_counter <= 0.0 {
                    if !worm.enraged && worm.health_percentage() < 0.55 {
                        worm.enraged = true;
                        worm.vomit_frequency = worm.vomit_frequency.saturating_sub(1).clamp(2, 5);
                        worm.fire_rate *= 0.66;
                        emit_sfx(&mut fb.sfx, Sfx::WormGreet);
                        worm.firing_counter += 1.0;
                        worm.wiggle_counter = -0.5;
                        worm.vomit_angle_speed *= 1.333;
                        worm.vomit_rate *= 0.7;
                    } else if diff_centre.x.abs() < 128.0 && diff.y < 0.0 {
                        if diff_centre.x < 0.0 {
                            worm.play_anim(BossHeadAnim::Spit);
                            worm.vomitting_setup = true;
                            worm.vomitting_backwards = false;
                            worm.vomit_counter += BOSS_VOMIT_SETUP_TIME;
                        } else {
                            worm.vomitting_setup = true;
                            worm.vomitting_backwards = true;
                            worm.vomit_counter += BOSS_VOMIT_SETUP_TIME;
                        }
                    } else if worm.secondary_fire_delay <= 0.0
                        && (worm.target_angle - worm.current_angle).abs() < 5.0
                        && dist < BOSS_MAX_RANGE
                    {
                        let ground_h = ground_height_in_front(&grid, worm.x, worm.highest_point);
                        if ground_h < worm.highest_point - 224.0 {
                            worm.highest_point -= 16.0;
                        }
                        // Parachute mook calls (`MinibossParachuteCall`).
                        if let Some(ds) = doodad_sprites.as_deref() {
                            let sky_y = cam
                                .map(|c| c.translation.y + view_half(c).y + 64.0)
                                .unwrap_or(worm.highest_point + 160.0);
                            let seed =
                                chance(time.elapsed_secs() + worm.secondary_fire_count as f32);
                            let call_x = worm.x - 192.0 - (1.0 + (seed * 3.0).floor()) * TILE;
                            if worm.health_percentage() < 0.3 && worm.secondary_fire_count % 2 == 0
                            {
                                for i in 0..2 {
                                    spawn_mook_entity(
                                        &mut commands,
                                        ds,
                                        Vec2::new(call_x - 32.0 + 64.0 * i as f32, sky_y),
                                        MookKind::Regular,
                                        true,
                                        false,
                                    );
                                    spawn_mook_entity(
                                        &mut commands,
                                        ds,
                                        Vec2::new(call_x - 16.0 + 32.0 * i as f32, sky_y + 12.0),
                                        MookKind::Suicide,
                                        true,
                                        false,
                                    );
                                }
                            } else if worm.health_percentage() < 0.6
                                && worm.secondary_fire_count % 3 == 0
                            {
                                for i in 0..2 {
                                    spawn_mook_entity(
                                        &mut commands,
                                        ds,
                                        Vec2::new(call_x - 16.0 + 32.0 * i as f32, sky_y),
                                        MookKind::Regular,
                                        true,
                                        false,
                                    );
                                }
                            }
                        }
                        worm.secondary_fire_count += 1;
                        if worm.secondary_fire_count % worm.vomit_frequency != 0 {
                            worm.firing_counter += BOSS_SECONDARY_DURATION;
                            worm.secondary_fire_delay =
                                BOSS_SECONDARY_DURATION + BOSS_SECONDARY_DELAY_EXTRA;
                            worm.secondary_hold_time = BOSS_SECONDARY_DURATION;
                            worm.battery.force_start_firing();
                        } else {
                            worm.quick_spit();
                        }
                    } else {
                        worm.firing_counter += 0.5;
                    }
                }
            }
        }

        // Ongoing ground carve near head (`AlienGiantBossSandworm.RunDamageTerrain`).
        worm.damage_ground_counter += dt;
        if worm.damage_ground_counter > 0.033 {
            worm.damage_ground_counter -= FRAME;
            let at = Vec2::new(worm.x, worm.y) + head_right * BOSS_DAMAGE_AHEAD;
            carve_ground(&mut grid, &mut fb, at, BOSS_DAMAGE_RADIUS, 10);
        }

        pose_boss_visuals(
            &mut worm,
            &mut parts,
            inter_sprites.as_deref(),
            dt,
            &heroes,
            &mut enemy_booms,
        );
    }
}

/// Poses head, rocket battery, 33 body balls/shells (with destroyed texture swap on rupture),
/// and 5 articulated legs for `AlienGiantBossSandworm`.
#[allow(clippy::type_complexity)]
fn pose_boss_visuals(
    worm: &mut AlienGiantBossSandworm,
    parts: &mut Query<
        (&mut Transform, &mut Sprite),
        (
            With<HawaiiWormPart>,
            Without<ParallaxCamera>,
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
        ),
    >,
    inter: Option<&InteractiveSprites>,
    dt: f32,
    heroes: &[Vec2],
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
) {
    let (head, balls) = worm.pose();
    let tint = if worm.hurt_flash > 0.0 {
        Color::srgb(2.0, 0.7, 0.7)
    } else {
        Color::WHITE
    };

    // Head sprite (`SpriteSM.offset = (20, 0, 1)`).
    let head_off = Vec2::from_angle(head.1).rotate(Vec2::new(20.0, 0.0));
    if let Ok((mut tf, mut sp)) = parts.get_mut(worm.head) {
        tf.translation = (head.0 + head_off).extend(worm.z);
        tf.rotation = Quat::from_rotation_z(head.1);
        sp.rect = Some(worm.head_rect());
        sp.color = tint;
    }

    // Rocket Battery sprite (`localPos = (5, 5)`, `localRot = 180° Y`, `SpriteSM.offset = (-8, 0)` -> `+13, +5`).
    let bat_off = Vec2::from_angle(head.1).rotate(Vec2::new(13.0, 5.0));
    let bat_col = worm.battery.sprite_col();
    if let Ok((mut tf, mut sp)) = parts.get_mut(worm.battery_ent) {
        tf.translation = (head.0 + bat_off).extend(worm.z + 0.5);
        tf.rotation = Quat::from_rotation_z(head.1);
        let x0 = bat_col as f32 * 48.0;
        sp.rect = Some(Rect::new(x0, 0.0, x0 + 48.0, 32.0));
        sp.color = tint;
    }

    // 33 body segments.
    for i in 0..WORM_BALLS {
        let dz = 0.08 + 0.01 * (WORM_BALLS + 1 - i) as f32 + ((i + 1) % 2) as f32 * 0.25;
        if let Ok((mut tf, mut sp)) = parts.get_mut(worm.balls[i]) {
            tf.translation = balls[i].0.extend(worm.z - dz);
            tf.rotation = Quat::from_rotation_z(balls[i].1);
            sp.color = tint;
            if worm.ruptured_mask[i]
                && let Some(sprites) = inter
            {
                sp.image = sprites.sandworm_body_destroyed.clone();
            }
        }
    }

    // 5 articulated legs (`AlienMinibossSandWorm.RunLegs`).
    worm.leg_wiggle_counter += BOSS_LEG_WIGGLE_SPEED * dt;
    let player_near_legs = heroes.iter().any(|feet| {
        worm.legs.iter().any(|leg| {
            let (sp, sa) = balls[leg.shell_idx];
            let attach = sp + Vec2::from_angle(sa).rotate(Vec2::new(8.0, 20.0));
            (*feet - attach)
                .abs()
                .cmple(Vec2::splat(BOSS_LEG_PROXIMITY))
                .all()
        })
    });
    if worm.y < worm.highest_point {
        worm.current_leg_wiggle += (0.0 - worm.current_leg_wiggle) * dt.min(1.0);
        worm.current_leg_angle += (BOSS_LEG_REST_ANGLE - worm.current_leg_angle) * dt.min(1.0);
    } else if player_near_legs {
        worm.leg_wiggle_counter += BOSS_LEG_WIGGLE_SPEED * dt;
        worm.current_leg_wiggle +=
            (BOSS_LEG_WIGGLE_AMOUNT * 1.33 - worm.current_leg_wiggle) * (dt * 5.0).min(1.0);
        worm.current_leg_angle +=
            (BOSS_LEG_ATTACK_ANGLE - worm.current_leg_angle) * (dt * 4.0).min(1.0);
    } else if worm.wiggle_counter < 0.5 {
        worm.current_leg_wiggle +=
            (BOSS_LEG_WIGGLE_AMOUNT - worm.current_leg_wiggle) * (dt * 3.0).min(1.0);
        let mid = (BOSS_LEG_REST_ANGLE + BOSS_LEG_ATTACK_ANGLE) * 0.5;
        worm.current_leg_angle += (mid - worm.current_leg_angle) * (dt * 4.0).min(1.0);
    } else {
        worm.current_leg_wiggle += (0.0 - worm.current_leg_wiggle) * dt.min(1.0);
        worm.current_leg_angle += (BOSS_LEG_REST_ANGLE - worm.current_leg_angle) * dt.min(1.0);
    }

    let z_base = worm.z;
    let cur_ang = worm.current_leg_angle;
    let cur_wig = worm.current_leg_wiggle;
    let wig_c = worm.leg_wiggle_counter;
    let mut knock_hero = false;
    for (li, leg) in worm.legs.iter_mut().enumerate() {
        leg.last_angle = leg.angle;
        leg.angle = cur_ang + (wig_c + li as f32 * BOSS_LEG_SIN_OFFSET).sin() * cur_wig;
        let (sp, sa) = balls[leg.shell_idx];
        let segs = leg.poses(sp, sa, Vec2::new(8.0, 20.0), -1.0, BOSS_LEG_ANGLE_OFFSET);
        let seg_z = z_base - 0.04 + 0.002 * (li as f32);
        let seg_offsets = [10.0_f32, 6.0, 6.0];
        let seg_ents = [leg.seg1, leg.seg2, leg.seg3];
        for k in 0..3 {
            if let Ok((mut tf, mut spr)) = parts.get_mut(seg_ents[k]) {
                let off = Vec2::from_angle(segs[k].1).rotate(Vec2::new(seg_offsets[k], 0.0));
                tf.translation = (segs[k].0 + off).extend(seg_z + k as f32 * 0.0005);
                tf.rotation = Quat::from_rotation_z(segs[k].1);
                spr.color = tint;
            }
        }
        if player_near_legs
            && cur_wig > BOSS_LEG_WIGGLE_AMOUNT * 0.5
            && leg.angle < BOSS_LEG_ATTACK_ANGLE
            && leg.last_angle < leg.angle
        {
            knock_hero = true;
        }
    }
    if knock_hero && let Some(booms) = enemy_booms.as_deref_mut() {
        booms.write_batch(heroes.iter().map(|feet| EnemyExplosion {
            pos: feet + Vec2::new(0.0, 8.0),
            radius: BOSS_LEG_PROXIMITY,
            damage: 0,
        }));
    }
}
