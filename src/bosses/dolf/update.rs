//! Per-frame Dolf runtime system: scripted orders, AI execution, siege weapons,
//! revives, pit slow-motion victory, and body/gun/glow animation.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::bombardment::Bomb;
use crate::bosses::{BossFightRes, BossIo, Z_BOSS_BIG};
use crate::doodads::{launch_medium_grenade, nearest};
use crate::enemies::EnemyRocket;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::scenes::{Acting, Stance};
use crate::terrain::move_and_collide;
use crate::triggers::TriggerRuntime;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

use super::ai::{do_alerted_think, on_revived, start_bombardment};
use super::combat::{crush_cell, make_land_blast};
use super::{
    BODY_HEIGHT, BODY_OFFSET_Y, DOLF_REVIVE_HP, DolfAction, DolfBoss, DolfGlow, DolfGun, FIRE_RATE,
    GLOW_LOCAL_X, GLOW_LOCAL_Y, GRAVITY, GRENADE_SPEED_M, GUN_LOCAL_X, GUN_LOCAL_Y, HALF_WIDTH,
    HEAD_HEIGHT, JUMP_FORCE, MAX_FALL_SPEED, MOVE_SPEED, PIT_KILL_Y, SUPER_JUMP_VY, SlowMoState,
    body_frame, ground_below, gun_frame, is_visible,
};

/// Drives Dolf's AI, scripted cutscene orders, weapons, revives, slow-mo pit fall,
/// animations, and victory trigger.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_dolf(
    mut commands: Commands,
    time: Res<Time>,
    _level: Res<LevelData>,
    mut io: BossIo,
    mut res: BossFightRes,
    mut triggers: Option<ResMut<TriggerRuntime>>,
    mut shake: Option<ResMut<CameraShake>>,
    cam_q: Query<
        &Transform,
        (
            With<ParallaxCamera>,
            Without<DolfBoss>,
            Without<DolfGun>,
            Without<DolfGlow>,
        ),
    >,
    hero_q: Query<
        (&Transform, Option<&PlayerIntro>, &PlayerLife),
        (
            With<Player>,
            Without<DolfBoss>,
            Without<DolfGun>,
            Without<DolfGlow>,
        ),
    >,
    mut dolfs: Query<
        (
            Entity,
            &mut DolfBoss,
            &mut Transform,
            &mut Sprite,
            Option<&mut Acting>,
        ),
        (Without<DolfGun>, Without<DolfGlow>),
    >,
    mut guns: Query<(&DolfGun, &mut Transform, &mut Sprite, &mut Visibility), Without<DolfGlow>>,
    mut glows: Query<(&DolfGlow, &mut Transform, &mut Visibility), Without<DolfGun>>,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let players = res.roster.as_deref().map_or(1, |r| r.joined_count());
    // `DolphLundrenSoldier.Start`: `healthReviveAmount = 90 + 30 * players`.
    let revive_hp = if players > 1 {
        90 + 30 * players as i32
    } else {
        DOLF_REVIVE_HP
    };
    let heroes: Vec<Vec2> = (hero_q.iter())
        .filter(|(_, intro, life)| !intro.is_some_and(|i| i.pending) && !life.dead)
        .map(|(tf, ..)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
        .collect();
    let cam = cam_q
        .single()
        .ok()
        .map(|t| t.translation.truncate())
        .or(heroes.first().copied())
        .unwrap_or(Vec2::ZERO);

    for (entity, mut boss, mut tf, mut sprite, mut acting) in &mut dolfs {
        if boss.dead {
            continue;
        }
        let hero_feet = nearest(heroes.iter().copied(), boss.feet);
        boss.hurt_flash = (boss.hurt_flash - dt).max(0.0);
        boss.bonus_health = (boss.bonus_health - dt * revive_hp as f32 * 0.25).max(0.0);
        boss.blind_time = (boss.blind_time - dt).max(0.0);

        // Run active airstrike bombardment queue (`DolfLundgrenAI.RunBombardment`).
        if !boss.bombardment_positions.is_empty() {
            boss.bombardment_counter -= dt;
            if boss.bombardment_counter <= 0.0 {
                boss.bombardment_counter += 1.0;
                if let Some(target) = boss.bombardment_positions.pop_front() {
                    Bomb::Shell.send(&mut commands, res.doodad_sprites.as_deref(), target);
                }
            }
        }

        // Revive animation & timer (`DolphLundrenSoldier.Update`).
        let ground_y = ground_below(&io.grid, boss.feet.x, boss.feet.y);
        if boss.revive_time > 0.0 {
            let speed_mul = if boss.get_up_quick { 2.5 } else { 1.0 };
            boss.revive_time -= dt * speed_mul;
            boss.hp = revive_hp;
            boss.max_hp = revive_hp;
            if boss.revive_time <= 0.0 {
                on_revived(&mut boss, &io.grid);
                if boss.death_count == 1
                    && let Some(rt) = triggers.as_deref_mut()
                {
                    rt.release_boss_view(cam);
                }
            }
        }

        // Knocked down -> revive after 2.0 s on solid ground.
        if boss.hp <= 0 {
            boss.death_down_time += dt;
            if boss.death_down_time > 2.0 && ground_y > boss.feet.y - 1.0 {
                boss.invulnerable = false;
                boss.death_count += 1;
                boss.death_down_time = 0.0;
                boss.hp = revive_hp;
                boss.max_hp = revive_hp;
                boss.bonus_health = revive_hp as f32 * 0.5;
                boss.revive_time = 1.7;
                boss.revive_roar_frame = 0;
                boss.has_laughed = false;
                boss.has_rumbled = false;
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::HotFlash {
                        pos: boss.feet + Vec2::Y * 12.0,
                        strength: 1.0,
                    },
                );
                boss.get_up_quick = boss.death_count > 1
                    && hero_feet.is_some_and(|h| {
                        (h.x - boss.feet.x).abs() < 64.0 && (h.y - boss.feet.y).abs() < 64.0
                    });
                if !boss.get_up_quick {
                    boss.has_rumbled = true;
                    emit_sfx(&mut io.sfx, Sfx::BassDrop);
                } else {
                    emit_sfx(&mut io.sfx, Sfx::DolfRise);
                }
                if boss.death_count == 1 {
                    if is_visible(cam, boss.feet, -32.0, -32.0) {
                        if let Some(rt) = triggers.as_deref_mut() {
                            rt.boss_view = Some(boss.feet + Vec2::Y * 24.0);
                            rt.view.ease_to(0.5, 2.0);
                        }
                    } else {
                        boss.death_count = boss.death_count.saturating_sub(1);
                    }
                }
            }
        }

        // Inputs for this frame.
        let mut move_dir = 0.0f32;
        let mut want_jump = false;
        let mut want_fire = false;
        let mut want_special1 = false;
        let mut want_special2 = false;
        let mut want_special3 = false;

        if boss.hp > 0 && boss.revive_time <= 0.0 {
            if let Some(act) = acting.as_deref_mut() {
                let stance = Stance {
                    feet: boss.feet,
                    facing: boss.facing,
                    grounded: boss.grounded,
                    half_width: Some(HALF_WIDTH),
                };
                if let Some(deed) = act.step(&io.grid, stance, dt) {
                    if deed.side != 0.0 {
                        boss.facing = deed.side.signum();
                    }
                    if act.is_alerted && !boss.alerted {
                        boss.alerted = true;
                        emit_sfx(&mut io.sfx, Sfx::DolfGreet);
                    }
                    if deed.fires {
                        want_fire = true;
                    }
                    if deed.greets {
                        emit_sfx(&mut io.sfx, Sfx::DolfGreet);
                    }
                    if deed.laughs {
                        emit_sfx(&mut io.sfx, Sfx::DolfLaugh);
                    }
                } else {
                    commands.entity(entity).remove::<Acting>();
                }
            } else {
                // Autonomous `DolfLundgrenAI`.
                if !boss.alerted {
                    if is_visible(cam, boss.feet, -64.0, -64.0) && hero_feet.is_some() {
                        boss.alerted = true;
                        boss.action_queue.clear();
                        boss.action_queue.push_back(DolfAction::GreetPlayer);
                        boss.action_queue.push_back(DolfAction::Wait(2.0));
                    }
                } else if boss.crouch_time > 0.0 {
                    boss.crouch_time -= dt;
                    want_special2 = true;
                } else {
                    if boss.action_queue.is_empty() {
                        do_alerted_think(&mut boss, &io.grid, hero_feet, cam);
                    }
                    let col = ((boss.feet.x + TILE * 0.5) / TILE).floor() as i32;
                    let row = ((boss.feet.y + TILE * 0.5) / TILE).floor() as i32;
                    let mut pop_action = false;
                    if let Some(mut front) = boss.action_queue.pop_front() {
                        match &mut front {
                            DolfAction::Wait(t) => {
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::GreetPlayer => {
                                emit_sfx(&mut io.sfx, Sfx::DolfGreet);
                                pop_action = true;
                            }
                            DolfAction::FaceLeft(t) => {
                                boss.facing = -1.0;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::FaceRight(t) => {
                                boss.facing = 1.0;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::Fire(t) => {
                                want_fire = true;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::UseSpecial(t) => {
                                want_special1 = true;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::UseSpecial3(t) => {
                                want_special3 = true;
                                *t -= dt;
                                if *t <= 0.0 {
                                    pop_action = true;
                                }
                            }
                            DolfAction::Move {
                                target_col,
                                duration,
                            } => {
                                let tcol = *target_col;
                                *duration -= dt;
                                move_dir = if tcol < col {
                                    -1.0
                                } else if tcol > col {
                                    1.0
                                } else {
                                    boss.facing
                                };
                                boss.facing = move_dir;
                                let step_c = col + move_dir as i32;
                                let blocked = io.grid.is_solid(step_c, row)
                                    || io.grid.is_solid(step_c, row + 1);
                                if blocked {
                                    let tall = io.grid.is_solid(step_c, row + 2)
                                        || io.grid.is_solid(step_c, row + 3);
                                    if !tall {
                                        want_jump = true;
                                    } else if boss.grounded {
                                        boss.jump_charge_counter = 0.4;
                                        boss.super_jumping = true;
                                    }
                                } else if boss.grounded && !io.grid.is_solid(step_c, row - 1) {
                                    want_jump = true;
                                    boss.jump_held_time = 0.06;
                                }
                                if *duration <= 0.0 || col == tcol {
                                    pop_action = true;
                                }
                            }
                            DolfAction::UseSpecial2 {
                                target_col,
                                target_row,
                                duration,
                            } => {
                                let (tcol, trow) = (*target_col, *target_row);
                                *duration -= dt;
                                if boss.jump_charge_counter > 0.0 {
                                    want_special2 = true;
                                    boss.jump_charge_counter -= dt;
                                    if boss.jump_charge_counter <= 0.0 {
                                        boss.super_jumping = true;
                                        boss.super_jump_counter = 0.35;
                                        boss.has_reached_apex = false;
                                    }
                                } else {
                                    boss.super_jump_counter -= dt;
                                    if row < trow
                                        && !boss.has_reached_apex
                                        && boss.super_jump_counter > 0.0
                                    {
                                        want_jump = true;
                                        boss.vel.y = SUPER_JUMP_VY;
                                        if col < tcol {
                                            move_dir = 1.0;
                                        }
                                    } else {
                                        boss.super_jumping = false;
                                        boss.has_reached_apex = true;
                                        boss.want_to_jump_to_safety = false;
                                    }
                                }
                                if *duration <= 0.0 && boss.grounded {
                                    pop_action = true;
                                }
                            }
                        }
                        if !pop_action {
                            boss.action_queue.push_front(front);
                        }
                    }
                }
            }
        }

        if boss.jump_held_time > 0.0 {
            boss.jump_held_time -= dt;
            want_jump = true;
        }

        // Start specials.
        if want_special1 && !boss.using_special && boss.hp > 0 {
            boss.using_special = true;
            boss.frame = 0;
            boss.anim_counter = 0.0;
        }
        boss.using_special2 = want_special2 && boss.hp > 0;
        if want_special3 && !boss.using_special3 && boss.hp > 0 {
            boss.using_special3 = true;
            boss.frame = 0;
            boss.anim_counter = 0.0;
        }

        // Super jump takeoff VFX & SFX.
        if boss.is_holding_super_jump && boss.vel.y > 200.0 {
            boss.is_holding_super_jump = false;
            emit_vfx(
                &mut io.vfx,
                VfxEvent::Explosion {
                    pos: boss.feet + Vec2::Y * 4.0,
                    radius: 24.0,
                },
            );
            if let Some(s) = shake.as_deref_mut() {
                s.trauma = s.trauma.max(0.5);
            }
            emit_sfx(&mut io.sfx, Sfx::DolfDash);
            emit_sfx(&mut io.sfx, Sfx::DolfJump);
        }

        // Siege firing logic (`DolphLundrenSoldier.RunFiring`).
        boss.fire_delay = (boss.fire_delay - dt).max(0.0);
        if want_fire && boss.hp > 0 && boss.revive_time <= 0.0 {
            if !boss.has_announced_siege {
                boss.has_announced_siege = true;
                emit_sfx(&mut io.sfx, Sfx::DolfSiege);
            }
            if boss.siege_frame < 3 || boss.fire_delay > 0.0 {
                boss.beep_counter += dt;
                if boss.beep_counter > 0.067 {
                    boss.beep_counter -= 0.067;
                    boss.beep_count += 1;
                    boss.gun_frame = 6 + (boss.beep_count % 2);
                    boss.glow_on = boss.beep_count.is_multiple_of(2);
                    if boss.glow_on {
                        emit_sfx(&mut io.sfx, Sfx::TargetBeep);
                    }
                }
            }
            if boss.siege_frame < 3 {
                boss.siege_counter += dt;
                if boss.siege_counter > 0.0667 {
                    boss.siege_counter -= 0.0667;
                    boss.siege_frame += 1;
                    if boss.siege_frame == 3 {
                        boss.fire_delay = 0.5;
                    }
                }
            } else if boss.fire_delay <= 0.0 {
                boss.glow_on = false;
                boss.fire_counter += dt;
                if boss.fire_counter >= FIRE_RATE {
                    boss.fire_counter -= FIRE_RATE;
                    boss.gun_frame = 3;
                    let y_spd = boss.rand_unit() * 45.0 - 15.0;
                    let from = Vec3::new(
                        boss.feet.x + boss.facing * 17.0,
                        boss.feet.y + 18.0,
                        Z_BOSS_BIG + 0.1,
                    );
                    let vel = Vec2::new(boss.facing * 160.0, y_spd);
                    let rocket_img = res
                        .doodad_sprites
                        .as_deref()
                        .map_or_else(default, |s| s.enemy_rocket.clone());
                    EnemyRocket::new(vel, 1.3).launch(&mut commands, rocket_img, from);
                    emit_sfx(&mut io.sfx, Sfx::Rocket);
                }
            }
        } else {
            boss.beep_count = 0;
            boss.glow_on = false;
            if boss.siege_frame > 0 {
                boss.has_announced_siege = false;
                boss.siege_counter += dt;
                if boss.siege_counter > 0.0667 {
                    boss.siege_counter -= 0.0667;
                    boss.siege_frame -= 1;
                }
            }
        }

        // Gun recoil decay (`DolphLundrenSoldier.RunGun`).
        if boss.grounded && boss.gun_frame > 0 && boss.gun_frame <= 3 {
            boss.gun_counter += dt;
            if boss.gun_counter > 0.0334 {
                boss.gun_counter -= 0.0334;
                boss.gun_frame -= 1;
            }
        }

        // Physics & movement.
        if boss.using_special2 || boss.using_special3 {
            boss.vel.x = 0.0;
            boss.x_blast = 0.0;
        } else if boss.hp > 0 && boss.revive_time <= 0.0 && !want_fire {
            boss.vel.x = move_dir * MOVE_SPEED + boss.x_blast;
        } else {
            boss.vel.x = boss.x_blast;
        }
        boss.x_blast *= (1.0 - dt * 6.0).max(0.0);

        if want_jump && boss.grounded && boss.vel.y < JUMP_FORCE {
            boss.vel.y = JUMP_FORCE;
            boss.grounded = false;
        }
        boss.vel.y = (boss.vel.y - GRAVITY * dt).max(MAX_FALL_SPEED);

        // Crush terrain when pinched or jumping (`DolphLundrenSoldier.Update` & `DolfLundgrenAI.GetInput`).
        let col = ((boss.feet.x + TILE * 0.5) / TILE).floor() as i32;
        let row = ((boss.feet.y + 6.0 + TILE * 0.5) / TILE).floor() as i32;
        if io.grid.is_solid(col - 1, row) && io.grid.is_solid(col + 1, row) {
            crush_cell(&mut io, col - 1, row);
            crush_cell(&mut io, col + 1, row);
        }
        if want_jump || boss.super_jumping {
            crush_cell(&mut io, col, row + 1);
            crush_cell(&mut io, col - boss.facing.signum() as i32, row + 1);
            crush_cell(&mut io, col + boss.facing.signum() as i32, row + 1);
        }
        let head_row = ((boss.feet.y + HEAD_HEIGHT - 4.0 + TILE * 0.5) / TILE).floor() as i32;
        if !boss.grounded
            && io.grid.is_solid(col, row + 1)
            && !io
                .grid
                .is_solid(col + boss.facing.signum() as i32, head_row)
            && io.grid.is_solid(col + boss.facing.signum() as i32, row)
        {
            crush_cell(&mut io, col + boss.facing.signum() as i32, row);
        }

        let prev_vy = boss.vel.y;
        let was_grounded = boss.grounded;
        let (new_feet, hit_x, hit_y) = move_and_collide(
            &io.grid,
            boss.feet,
            Vec2::new(HALF_WIDTH * 0.75, BODY_HEIGHT * 0.5),
            boss.vel * dt,
        );
        boss.feet = new_feet;
        if hit_x {
            boss.vel.x = 0.0;
        }
        if hit_y {
            if boss.vel.y <= 0.0 {
                boss.grounded = true;
            }
            boss.vel.y = 0.0;
        } else {
            boss.grounded = false;
        }
        if boss.grounded && !was_grounded && prev_vy < -330.0 {
            make_land_blast(&mut boss, &mut io, &mut shake, hero_feet);
        }

        // Pit fall slow-motion (`DolphLundrenSoldier.Update`: `SlomMoState`).
        let ground_now = ground_below(&io.grid, boss.feet.x, boss.feet.y);
        match boss.slow_state {
            SlowMoState::NotStarted => {
                if boss.vel.y < -100.0
                    && boss.feet.y > ground_now
                    && ground_now <= 0.0
                    && boss.feet.y < 100.0
                {
                    boss.slow_state = SlowMoState::Slowing;
                    if let Some(rt) = triggers.as_deref_mut() {
                        rt.boss_view = Some(Vec2::new(boss.feet.x, 0.0));
                        rt.view.ease_to(0.667, 0.2);
                    }
                }
            }
            SlowMoState::Slowing => {
                if let Some(rt) = triggers.as_deref_mut() {
                    rt.time_scale += (0.1 - rt.time_scale) * (dt * 35.0).clamp(0.0, 1.0);
                    rt.boss_view = Some(Vec2::new(boss.feet.x, 0.0));
                }
                if boss.feet.y < 0.0 || (boss.feet.y - ground_now).abs() < 1.0 {
                    boss.slow_state = SlowMoState::Finished;
                    if let Some(rt) = triggers.as_deref_mut() {
                        rt.time_scale = 1.0;
                        rt.release_boss_view(cam);
                    }
                }
            }
            SlowMoState::Finished => {}
        }

        // Permanent death at bottom of pit (`DolphLundrenSoldier.Gib` -> `LevelFinish(Success)`).
        if boss.feet.y < PIT_KILL_Y {
            boss.dead = true;
            boss.glow_on = false;
            emit_sfx(&mut io.sfx, Sfx::DolfDeath);
            emit_vfx(
                &mut io.vfx,
                VfxEvent::Explosion {
                    pos: boss.feet + Vec2::Y * 16.0,
                    radius: 48.0,
                },
            );
            if let Some(rt) = triggers.as_deref_mut() {
                rt.time_scale = 1.0;
                rt.release_boss_view(cam);
            }
            if !boss.victory_triggered {
                boss.victory_triggered = true;
                if let Some(end) = res.extraction.as_deref_mut() {
                    end.finish_in(0.0);
                }
            }
            commands.entity(entity).despawn();
            continue;
        }

        // Animation frame selection (`DolphLundrenSoldier.Animate*`).
        let mut gun_visible = true;
        let mut gun_shift = Vec2::ZERO;
        let rect = if boss.hp <= 0 {
            gun_visible = false;
            boss.anim_counter += dt;
            if boss.anim_counter >= 0.08 {
                boss.anim_counter = 0.0;
                boss.frame = (boss.frame + 1).min(5);
            }
            body_frame(boss.frame.min(5), 2)
        } else if boss.revive_time > 0.0 {
            gun_visible = false;
            let rate = if boss.revive_time < 0.4 {
                if boss.revive_roar_frame > 4 {
                    0.033
                } else {
                    0.066
                }
            } else {
                0.066
            };
            boss.anim_counter += dt;
            if boss.anim_counter >= rate {
                boss.anim_counter -= rate;
                boss.frame = boss.frame.wrapping_add(1);
                if boss.revive_time < 0.4 {
                    boss.revive_roar_frame = (boss.revive_roar_frame + 1).min(5);
                    if !boss.has_laughed {
                        boss.has_laughed = true;
                        emit_sfx(&mut io.sfx, Sfx::DolfLaugh);
                        if let Some(s) = shake.as_deref_mut() {
                            s.trauma = s.trauma.max(0.3);
                        }
                    }
                }
            }
            if boss.revive_time < 0.4 {
                body_frame(17 + boss.revive_roar_frame.min(3), 3)
            } else if boss.revive_time < 1.0 {
                body_frame(13 + (boss.frame % 4), 3)
            } else {
                body_frame(11 + (boss.frame % 2), 3)
            }
        } else if boss.using_special {
            gun_visible = false;
            let rate = match boss.frame {
                3 | 4 => 0.025,
                5 => 0.12,
                _ => 0.0667,
            };
            boss.anim_counter += dt;
            if boss.anim_counter >= rate {
                boss.anim_counter -= rate;
                boss.frame += 1;
                if boss.frame == 5 {
                    // `DolphLundrenSoldier.UseSpecial`: toss `GrenadeEvilMedium`.
                    emit_sfx(&mut io.sfx, Sfx::DolfThrow);
                    let mut vx = 100.0 + boss.rand_unit() * 10.0;
                    let mut vy = 180.0;
                    if let Some(hero) = hero_feet {
                        let xr = (hero.x - boss.feet.x).abs();
                        let yr = (hero.y - boss.feet.y).max(0.0);
                        let mul = ((50.0 + xr * 0.7 + yr * 0.33) * GRENADE_SPEED_M).clamp(0.5, 1.5);
                        vx *= mul;
                        vy *= mul;
                    }
                    let at = boss.feet + Vec2::new(boss.facing * 18.0, 22.0);
                    launch_medium_grenade(&mut commands, at, Vec2::new(boss.facing * vx, vy));
                }
                if boss.frame >= 9 {
                    boss.frame = 0;
                    boss.using_special = false;
                }
            }
            body_frame(18 + boss.frame.min(8), 0)
        } else if boss.using_special2 {
            boss.is_holding_super_jump = true;
            boss.anim_counter += dt;
            if boss.anim_counter >= 0.0667 {
                boss.anim_counter -= 0.0667;
                boss.frame = (boss.frame + 1).min(4);
            }
            let f = boss.frame.min(4);
            gun_shift = Vec2::new(f as f32, (-(f as i32) + 1).clamp(-3, 0) as f32);
            body_frame(19 + f, 2)
        } else if boss.using_special3 {
            gun_visible = false;
            boss.anim_counter += dt;
            if boss.anim_counter >= 0.0445 {
                boss.anim_counter -= 0.0445;
                boss.frame += 1;
                if boss.frame == 11 {
                    start_bombardment(&mut boss, hero_feet);
                }
                if boss.frame >= 18 {
                    boss.frame = 0;
                    boss.using_special3 = false;
                }
            }
            if boss.frame <= 4 {
                body_frame(23 + boss.frame, 3)
            } else {
                body_frame(28 + ((boss.frame - 5) % 6), 3)
            }
        } else if !boss.grounded {
            if boss.vel.y > 0.0 {
                body_frame(0, 1)
            } else {
                body_frame(4, 1)
            }
        } else if want_fire || boss.siege_frame > 0 {
            let sf = boss.siege_frame.min(3);
            gun_shift = Vec2::new(0.0, -(sf as f32));
            body_frame(11 + sf, 1)
        } else if boss.vel.x.abs() > 8.0 {
            boss.anim_counter += dt;
            if boss.anim_counter >= 0.05 {
                boss.anim_counter = 0.0;
                boss.frame = (boss.frame + 1) % 6;
            }
            body_frame(boss.frame, 0)
        } else {
            body_frame(0, 0)
        };

        // Update transforms & visuals.
        tf.translation.x = boss.feet.x;
        tf.translation.y = boss.feet.y + BODY_OFFSET_Y;
        sprite.rect = Some(rect);
        sprite.flip_x = boss.facing < 0.0;
        sprite.color = if boss.hurt_flash > 0.0 {
            Color::srgb(2.0, 0.7, 0.7)
        } else {
            Color::WHITE
        };

        for (gun, mut gtf, mut gsp, mut gvis) in &mut guns {
            if gun.0 != entity {
                continue;
            }
            *gvis = if gun_visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            gtf.translation.x = (GUN_LOCAL_X + gun_shift.x) * boss.facing;
            gtf.translation.y = GUN_LOCAL_Y + gun_shift.y;
            gsp.flip_x = boss.facing < 0.0;
            gsp.rect = Some(gun_frame(boss.gun_frame));
            gsp.color = sprite.color;
        }
        for (glow, mut ltf, mut lvis) in &mut glows {
            if glow.0 != entity {
                continue;
            }
            *lvis = if boss.glow_on && gun_visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            ltf.translation.x = GLOW_LOCAL_X * boss.facing;
            ltf.translation.y = GLOW_LOCAL_Y + gun_shift.y;
        }
    }
}
