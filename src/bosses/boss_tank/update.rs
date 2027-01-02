//! Combat hit resolution (`strike_boss_tank`), main boss update loop
//! (`update_boss_tank`), and airstrike rocket lifecycle (`update_boss_airstrike_rockets`).

use bevy::prelude::*;

use super::super::{BossFightRes, BossIo};
use super::ai::*;
use super::*;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::Blows;
use crate::doodads::{HeroPlace, Mook, MookExtra, Z_ENEMY_BULLET, feet_of};
use crate::enemies::EnemyRocket;
use crate::fireballs::mark_fall;
use crate::hanging::chance;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::player::{
    Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, UnitBlast, raycast_solid_terrain,
};
use crate::triggers::TriggerRuntime;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx, next_unit};

/// Applies bullets, melee `StrikeBox`es, and explosions (`Blows`) to every
/// intact piece of `BossTankBoss`.
pub fn strike_boss_tank(mut blows: Blows, mut bosses: Query<(Entity, &mut BossTankBoss)>) {
    let mut boss_list: Vec<_> = bosses.iter_mut().collect();
    let mut targets = Vec::new();
    let mut bodies = Vec::new();
    for (bi, (entity, boss)) in boss_list.iter().enumerate() {
        for (part, hp, shell) in boss.active_shells() {
            targets.push((bi, part));
            bodies.push((*entity, hp, shell));
        }
    }
    if bodies.is_empty() {
        return;
    }
    for (idx, dmg, at) in blows.at_bodies(&bodies) {
        let (bi, part) = targets[idx];
        let boss = &mut *boss_list[bi].1;
        if boss.apply_damage(part, dmg) {
            emit_sfx(&mut blows.fb.sfx, Sfx::TileBreakStone);
            emit_vfx(&mut blows.fb.vfx, VfxEvent::BarrelSparks { pos: at });
        }
    }
}

/// Updates `BossTankBoss` AI, movement, weapons, terrain crushing, visual part
/// animations, and death/victory sequence.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_boss_tank(
    mut commands: Commands,
    time: Res<Time>,
    mut io: BossIo,
    mut res: BossFightRes,
    mut triggers: Option<ResMut<TriggerRuntime>>,
    mut shake: Option<ResMut<CameraShake>>,
    cam_q: Query<
        &Transform,
        (
            With<ParallaxCamera>,
            Without<BossTankBoss>,
            Without<BossTankPart>,
        ),
    >,
    mut hero_lives: Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mut mooks: Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
    mut bosses: Query<
        (Entity, &mut BossTankBoss, &mut Transform),
        (
            Without<BossTankPart>,
            Without<Player>,
            Without<Mook>,
            Without<ParallaxCamera>,
        ),
    >,
    mut parts: Query<
        (&BossTankPart, &mut Sprite, &mut Transform, &mut Visibility),
        (
            Without<BossTankBoss>,
            Without<Player>,
            Without<Mook>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let heroes: Vec<Vec2> = hero_lives
        .iter()
        .filter(|(_, intro, life)| !intro.is_some_and(|i| i.pending) && !life.dead)
        .map(|(tf, ..)| feet_of(tf, SPRITE_OFFSET_Y))
        .collect();
    let cam_pos = cam_q
        .single()
        .ok()
        .map(|t| t.translation.truncate())
        .or(heroes.first().copied())
        .unwrap_or(Vec2::ZERO);

    for (entity, mut boss, mut tf) in &mut bosses {
        // Finished sequence: pan camera upward for 2.0 s, then trigger LevelFinish(Success).
        if boss.finished {
            if let Some(rt) = triggers.as_deref_mut() {
                let base = rt.boss_view.unwrap_or(boss.pos + Vec2::Y * 24.0);
                rt.boss_view = Some(base + Vec2::Y * 60.0 * dt);
            }
            if boss.finished_counter > 0.0 {
                boss.finished_counter -= dt;
                if boss.finished_counter <= 0.0 && !boss.victory_triggered {
                    boss.victory_triggered = true;
                    if let Some(end) = res.extraction.as_deref_mut() {
                        end.finish_in(0.0);
                    }
                }
            }
            sync_parts(entity, &boss, &mut parts);
            continue;
        }

        // Decay hurt flashes.
        boss.left_hurt = (boss.left_hurt - dt).max(0.0);
        boss.right_hurt = (boss.right_hurt - dt).max(0.0);
        boss.center_hurt = (boss.center_hurt - dt).max(0.0);
        boss.tread_left_hurt = (boss.tread_left_hurt - dt).max(0.0);
        boss.tread_right_hurt = (boss.tread_right_hurt - dt).max(0.0);

        // Think timer (`Boss.Update`).
        boss.think_counter -= dt;
        if boss.think_counter <= 0.0 {
            think(&mut boss, &io.grid, &heroes, cam_pos);
        }

        // `MakeDropSidesEffects` when `drop_sides` was queued.
        if boss.has_sides && boss.drop_sides_pending {
            boss.has_sides = false;
            boss.left_hp = 0;
            boss.right_hp = 0;
            boss.tread_left_hp = 0;
            boss.tread_right_hp = 0;
            let lp = boss.pos + LEFT_SIDE_SMOKE_OFFSET;
            let rp = boss.pos + RIGHT_SIDE_SMOKE_OFFSET;
            for p in [lp, rp, lp - Vec2::Y * 32.0, rp - Vec2::Y * 32.0] {
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::Explosion {
                        pos: p,
                        radius: 24.0,
                    },
                );
                emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos: p });
            }
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            if let Some(s) = shake.as_deref_mut() {
                s.trauma = s.trauma.max(0.7);
            }
        }

        // Center destroyed -> `BossTankPattern::Dying` explosion chain.
        if boss.center_hp <= 0 {
            for (_, _, mut life) in &mut hero_lives {
                life.invuln = life.invuln.max(30.0);
            }
            if boss.pattern != BossTankPattern::Dying {
                boss.set_pattern(BossTankPattern::Dying);
            }
            if boss.camera_exploding_time > 0.0 {
                boss.camera_exploding_time -= dt;
            } else if let Some(rt) = triggers.as_deref_mut() {
                let cur = rt.boss_view.unwrap_or(cam_pos);
                let goal = boss.pos + Vec2::Y * 24.0;
                rt.boss_view = Some(cur.lerp(goal, (dt * 7.0).min(1.0)));
            }
            boss.exploding_time -= dt;
            if boss.exploding_time <= 0.0 {
                let center_blast = boss.pos + Vec2::Y * 32.0;
                for radius in [32.0, 48.0, 48.0] {
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::Explosion {
                            pos: center_blast,
                            radius,
                        },
                    );
                }
                for _ in 0..4 {
                    emit_vfx(&mut io.vfx, VfxEvent::Scrap { pos: center_blast });
                }
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::HotFlash {
                        pos: center_blast,
                        strength: 1.0,
                    },
                );
                emit_sfx(&mut io.sfx, Sfx::Explosion);
                if let Some(s) = shake.as_deref_mut() {
                    s.trauma = s.trauma.max(1.2);
                }
                boss.finished = true;
                sync_parts(entity, &boss, &mut parts);
                continue;
            }
            boss.exploding_counter += dt;
            if boss.exploding_counter > 0.0 {
                let r1 = next_unit(&mut boss.rng);
                boss.exploding_counter -= 0.2 - r1 * 0.2;
                for _ in 0..2 {
                    let rx = next_unit(&mut boss.rng);
                    let ry = next_unit(&mut boss.rng);
                    let pos = Vec2::new(boss.pos.x - 32.0 + rx * 64.0, boss.pos.y + ry * 64.0);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 22.0 });
                }
                if next_unit(&mut boss.rng) > 0.6 {
                    let rx = next_unit(&mut boss.rng);
                    let ry = next_unit(&mut boss.rng);
                    let pos = Vec2::new(boss.pos.x - 32.0 + rx * 64.0, boss.pos.y + ry * 64.0);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 22.0 });
                }
                emit_sfx(&mut io.sfx, Sfx::Explosion);
            }
        }

        // `RunBurning`: black smoke from dead hull pieces.
        boss.burn_counter += dt;
        if boss.burn_counter > 0.067 {
            boss.burn_counter -= 0.067;
            if boss.center_hp <= 0 {
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::RocketSmoke {
                        pos: boss.pos + CENTER_SMOKE_OFFSET,
                    },
                );
            }
            if boss.has_sides && boss.right_hp <= 0 {
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::RocketSmoke {
                        pos: boss.pos + RIGHT_SIDE_SMOKE_OFFSET,
                    },
                );
            }
            if boss.has_sides && boss.left_hp <= 0 {
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::RocketSmoke {
                        pos: boss.pos + LEFT_SIDE_SMOKE_OFFSET,
                    },
                );
            }
        }

        // `RunCrushingTerrainToSides`.
        if boss.has_sides {
            let lpos = boss.pos + LEFT_SIDE_SMOKE_OFFSET - Vec2::Y * 8.0;
            let rpos = boss.pos + RIGHT_SIDE_SMOKE_OFFSET - Vec2::Y * 8.0;
            crush_blocks_at(
                &mut io.grid,
                io.terrain_hp.as_deref_mut(),
                io.dirty.as_deref_mut(),
                lpos,
            );
            crush_blocks_at(
                &mut io.grid,
                io.terrain_hp.as_deref_mut(),
                io.dirty.as_deref_mut(),
                rpos,
            );
        }

        // `RunHasNoSidesYOffset`.
        if !boss.has_sides && boss.no_sides_y_offset > -16.0 {
            boss.no_sides_yi -= GRAVITY * dt;
            boss.no_sides_y_offset += boss.no_sides_yi * dt;
            if boss.no_sides_y_offset <= -16.0 {
                boss.no_sides_y_offset = -16.0;
                if let Some(s) = shake.as_deref_mut() {
                    s.trauma = s.trauma.max(0.7);
                }
                crush_ground(&mut boss, &mut io);
            }
        }

        // Main pattern state machine (`BossTank.Update`).
        match boss.pattern {
            BossTankPattern::Dying => {
                run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                let target_y = (boss.start_pos.y + 48.0).max(boss.pos.y);
                let target_x = boss.pos.x;
                run_flying(&mut boss, target_y, target_x, dt);
                run_spawning_mooks(&mut commands, &mut boss, dt, res.doodad_sprites.as_deref());
            }
            BossTankPattern::ComingDown => {
                run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                boss.vel.y = -40.0;
                get_ground_height(&mut boss, &mut io);
                let dy = boss.vel.y * dt;
                if boss.pos.y + dy < boss.ground_height {
                    boss.vel.y = 0.0;
                    boss.pos.y = boss.ground_height;
                    boss.settled = true;
                    crush_ground(&mut boss, &mut io);
                    emit_sfx(&mut io.sfx, Sfx::CarLand);
                    boss.set_pattern(BossTankPattern::Standing);
                    boss.think_counter = 1.8;
                } else {
                    boss.pos.y += dy;
                }
                boss.shake_counter += dt * 3.0;
                boss.shake_x = boss.shake_counter.sin() * 4.0;
            }
            BossTankPattern::Flying => {
                let state = boss.think_state;
                match state {
                    1 => {
                        run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                    }
                    2 => {
                        run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        let ty = boss.target_pos.y;
                        let tx = boss.pos.x;
                        run_flying(&mut boss, ty, tx, dt);
                    }
                    3 => {
                        if !boss.has_sides && boss.spawning_mooks {
                            run_spawning_mooks(
                                &mut commands,
                                &mut boss,
                                dt,
                                res.doodad_sprites.as_deref(),
                            );
                        }
                        run_thrusters(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        let ty = boss.target_pos.y;
                        let tx = boss.target_pos.x;
                        run_flying(&mut boss, ty, tx, dt);
                    }
                    _ => {
                        let cap = if boss.has_sides { 0.5 } else { 1.0 };
                        if boss.ground_height > boss.pos.y - 8.0 && boss.think_counter > cap {
                            boss.think_counter = cap;
                        }
                        run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                    }
                }
            }
            BossTankPattern::Standing => {
                if !boss.has_sides {
                    if boss.spawning_mooks {
                        run_spawning_mooks(
                            &mut commands,
                            &mut boss,
                            dt,
                            res.doodad_sprites.as_deref(),
                        );
                    }
                } else {
                    match boss.think_state {
                        1 => {
                            boss.rocket_fire_counter -= dt;
                            if boss.rocket_fire_counter < 0.0 {
                                boss.rocket_fire_counter = 0.75;
                                if boss.rocket_fire_index <= 3 {
                                    fire_seeking_rocket(
                                        &mut commands,
                                        &mut boss,
                                        res.doodad_sprites.as_deref(),
                                        &mut io,
                                    );
                                }
                            }
                            run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        }
                        3 => {
                            run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                            if boss.spawning_mooks {
                                run_spawning_mooks(
                                    &mut commands,
                                    &mut boss,
                                    dt,
                                    res.doodad_sprites.as_deref(),
                                );
                            }
                        }
                        5 => {
                            boss.rocket_fire_counter -= dt;
                            if boss.rocket_fire_counter < 0.0 {
                                boss.rocket_fire_counter = 0.32;
                                launch_airstrike_rocket(
                                    &mut commands,
                                    &mut boss,
                                    res.doodad_sprites.as_deref(),
                                    &mut io,
                                );
                            }
                            run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        }
                        _ => {
                            run_standing(&mut boss, dt, &mut io, &mut hero_lives, &mut mooks);
                        }
                    }
                }
            }
        }

        // Advance smooth visual poses (`TreadsOpen`/`Close`, cannons, recoil).
        let move_toward = |cur: f32, goal: f32, rate: f32| {
            if cur < goal {
                (cur + rate * dt).min(goal)
            } else {
                (cur - rate * dt).max(goal)
            }
        };
        boss.treads_open = move_toward(
            boss.treads_open,
            if boss.treads_want_open { 1.0 } else { 0.0 },
            if boss.treads_want_open { 1.0 } else { 2.0 },
        );
        boss.left_cannon_open = move_toward(
            boss.left_cannon_open,
            if boss.left_cannon_pose != CannonPose::Closed {
                1.0
            } else {
                0.0
            },
            1.4,
        );
        boss.right_cannon_open = move_toward(
            boss.right_cannon_open,
            if boss.right_cannon_pose != CannonPose::Closed {
                1.0
            } else {
                0.0
            },
            1.4,
        );
        boss.left_cannon_up = move_toward(
            boss.left_cannon_up,
            if boss.left_cannon_pose == CannonPose::Upward {
                1.0
            } else {
                0.0
            },
            1.6,
        );
        boss.right_cannon_up = move_toward(
            boss.right_cannon_up,
            if boss.right_cannon_pose == CannonPose::Upward {
                1.0
            } else {
                0.0
            },
            1.6,
        );
        boss.left_recoil = (boss.left_recoil - dt * 5.0).max(0.0);
        boss.right_recoil = (boss.right_recoil - dt * 5.0).max(0.0);

        tf.translation.x = boss.pos.x + boss.shake_x;
        tf.translation.y = boss.pos.y;
        sync_parts(entity, &boss, &mut parts);
    }
}

/// Updates upward `Rocket Launch Airstrike` rockets, spawning falling
/// `RocketBombardment` shells above the hero once they reach altitude.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_boss_airstrike_rockets(
    mut commands: Commands,
    time: Res<Time>,
    mut io: BossIo,
    res: BossFightRes,
    heroes: HeroPlace,
    cam_q: Query<&Transform, (With<ParallaxCamera>, Without<BossAirstrikeRocket>)>,
    mut rockets: Query<
        (Entity, &mut BossAirstrikeRocket, &mut Transform),
        (Without<Player>, Without<ParallaxCamera>),
    >,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let mut heroes = heroes.all_feet();
    heroes.sort_by(|a, b| a.x.total_cmp(&b.x));
    let view_half_height = VIEW_HALF_WIDTH * 9.0 / 16.0;
    let screen_top = cam_q
        .single()
        .ok()
        .map(|t| t.translation.y + view_half_height)
        .unwrap_or_else(|| heroes.first().map_or(240.0, |h| h.y + view_half_height));

    for (entity, mut rocket, mut tf) in &mut rockets {
        rocket.life -= dt;
        tf.translation.x += rocket.vel.x * dt;
        tf.translation.y += rocket.vel.y * dt;
        let pos = tf.translation.truncate();

        rocket.smoke_tick += dt;
        if rocket.smoke_tick >= 0.035 {
            rocket.smoke_tick = 0.0;
            emit_vfx(&mut io.vfx, VfxEvent::RocketSmoke { pos });
        }

        let hit_ceiling = raycast_solid_terrain(&io.grid, pos, Vec2::Y, 10.0).is_some();
        if rocket.life <= 0.0 || hit_ceiling {
            if hit_ceiling {
                io.booms.write(Explosion {
                    pos,
                    radius: 28.0,
                    damage: 10,
                    units: UnitBlast::new(42.0, 22.0, 20.0, 300.0),
                    ..default()
                });
                emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 28.0 });
                emit_sfx(&mut io.sfx, Sfx::Explosion);
            }
            // `RocketLaunch.MakeEffects` (`seekPlayer == true`): spawn downward
            // `RocketBombardment` at `(round(hero_x/16)*16 + 16*slot*side, screen_top + 500)`.
            // `GetRandomPlayerPos`.
            let pick = (chance(time.elapsed_secs() + pos.x) * heroes.len() as f32) as usize;
            if let Some(hf) = heroes.get(pick) {
                let raw_x = hf.x + (16 * rocket.offset_slot * rocket.offset_side) as f32;
                let drop_x = (raw_x / TILE).round() * TILE;
                let drop_y = screen_top + 500.0;
                let from = Vec2::new(drop_x, drop_y);
                let vel = Vec2::new(0.0, -300.0);
                let img = res
                    .doodad_sprites
                    .as_deref()
                    .map(|s| s.enemy_rocket.clone())
                    .unwrap_or_default();
                let shell = EnemyRocket::shell(vel).launch(
                    &mut commands,
                    img,
                    from.extend(Z_ENEMY_BULLET + 0.12),
                );
                mark_fall(&mut commands, shell, from, vel, AIRSTRIKE_MARK);
            }
            commands.entity(entity).try_despawn();
        }
    }
}
