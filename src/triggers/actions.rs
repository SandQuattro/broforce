use std::collections::VecDeque;

use bevy::prelude::*;

use super::HIDDEN_EXPLOSIVES;
use super::camera::{Leg, ScriptedCamera, view_half};
use super::evaluate::{corner, place_in_row, truck_place};
use super::runtime::{
    ActiveTextDisplay, Cast, LevelCue, PendingSandwormCall, TimeSlowState, TriggerRuntime,
    TriggerWorld, VariableRate, Walk,
};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::bombardment::Bombardment;
use crate::boss_cutscene;
use crate::doodads::{
    Blaze, MookKind, spawn_mook_corpse, spawn_mook_entity, spawn_parachuted_ammo_crate,
    spawn_parachuted_cage,
};
use crate::enemies::ground_top_at;
use crate::level::{BroCall, TriggerActionDef};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    EnemyExplosion, Explosion, ImmuneToOutOfBounds, Player, PlayerIntro, SPRITE_OFFSET_Y,
};
use crate::scenes::{Acting, Call, Role};
use crate::terrain::crush_terrain_cell;
use crate::vehicles::trucks::{Z_TRUCK, spawn_truck};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};
use crate::villagers::kill_quietly;

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_action(
    act: TriggerActionDef,
    commands: &mut Commands,
    rt: &mut TriggerRuntime,
    world: &mut TriggerWorld,
    rng: &mut u32,
    player_q: &mut Query<(Entity, &mut Player, &mut Transform, Option<&PlayerIntro>)>,
    dt: f32,
    cam: Option<&Transform>,
    cam_pos: Option<Vec2>,
    cam_q: &mut Query<&mut Transform, (With<ParallaxCamera>, Without<Player>)>,
    cast: &mut Cast,
) {
    match act {
        TriggerActionDef::Collapse { col, row, .. } => {
            if col >= 0 && row >= 0 {
                let (ux, uy) = (col as usize, row as usize);
                if ux < world.grid.width && uy < world.grid.height {
                    let raw = world.grid.cells[uy][ux];
                    if raw != 0 {
                        let _ =
                            crush_terrain_cell(&mut world.grid, &mut world.terrain_hp, ux, uy, 999);
                        world.dirty.0 = true;
                        let pos = Vec2::new(ux as f32 * TILE, uy as f32 * TILE);
                        emit_sfx(&mut world.sfx, Sfx::TileBreakDirt);
                        emit_vfx(
                            &mut world.vfx,
                            VfxEvent::CeilingDebris {
                                pos,
                                stone: matches!(raw, 2 | 8 | 12 | 21),
                            },
                        );
                    }
                }
            }
        }
        TriggerActionDef::Explosion {
            col, row, damage, ..
        } => {
            let pos = Vec2::new(col as f32, row as f32) * TILE;
            let radius = HIDDEN_EXPLOSIVES.kill;
            commands.spawn(Blaze::of_mooks(HIDDEN_EXPLOSIVES.kill * 4.0).at(pos));
            if let Some(booms) = world.booms.as_deref_mut() {
                booms.write(Explosion {
                    pos,
                    radius,
                    damage,
                    units: HIDDEN_EXPLOSIVES,
                    ..default()
                });
            }
            if let Some(booms) = world.enemy_booms.as_deref_mut() {
                booms.write(EnemyExplosion {
                    pos,
                    radius,
                    damage,
                });
            }
        }
        TriggerActionDef::SpawnMooks {
            col,
            row,
            mooks,
            suicide_mooks,
            parachute,
            x_range,
            y_range,
            alert,
            truck,
            undead,
            boomer,
            satan,
            ..
        } => {
            if undead {
                if mooks > 0 || suicide_mooks > 0 {
                    crate::warlock::spawn_portals(
                        commands,
                        world.doodad_sprites.as_deref(),
                        &world.grid,
                        col,
                        row,
                        mooks,
                        suicide_mooks,
                        false,
                        8,
                        3,
                        0.333,
                        rng,
                    );
                }
                if boomer {
                    crate::warlock::spawn_portals(
                        commands,
                        world.doodad_sprites.as_deref(),
                        &world.grid,
                        col,
                        row,
                        0,
                        0,
                        true,
                        2,
                        0,
                        0.333,
                        rng,
                    );
                }
            } else if truck {
                if let Some(sprites) = world.doodad_sprites.as_deref() {
                    let at = corner((col, row));
                    if let Some(feet) = cam
                        .as_ref()
                        .and_then(|cam| truck_place(&world.grid, cam, at))
                    {
                        // The trucks of the level lie below it.
                        spawn_truck(commands, sprites, feet, Z_TRUCK + 0.9);
                    }
                }
            } else if let Some(sprites) = world.doodad_sprites.as_deref() {
                let range = Vec2::new(x_range, y_range);
                // `Mook.Start`: nobody sees a parachute open.
                let sky = cam.filter(|_| parachute).map(|cam| {
                    let (middle, half) = (cam.translation.truncate(), view_half(cam));
                    Rect::from_center_half_size(middle, half)
                });
                let (mook_kind, mook_count) = if satan {
                    // `SpawnMooksAction.Start` (`SpawnMooksAction.cs:48-68`):
                    // `spawnSatan && mooksCount > 0` spawns `mookBigGuy`.
                    (MookKind::BigGuy, mooks)
                } else if mooks >= 200 {
                    // `SpawnMooksAction.cs:82`: `mooksCount >= 200` spawns `evilAgent` (`mooksCount - 200`).
                    (MookKind::Agent, mooks - 200)
                } else if mooks >= 100 {
                    // `SpawnMooksAction.cs:71`: `100..200` spawns `mookStrong` (`mooksCount - 100`).
                    (MookKind::Regular, mooks - 100)
                } else {
                    (MookKind::Regular, mooks)
                };
                for (kind, count) in [(mook_kind, mook_count), (MookKind::Suicide, suicide_mooks)] {
                    for i in 0..count {
                        let mut feet = corner((col, row)) + place_in_row(i, count, range, rng);
                        if let Some(view) = sky.filter(|v| v.min.x < feet.x && feet.x < v.max.x) {
                            feet.y = feet.y.max(view.max.y + 4.0);
                        }
                        spawn_mook_entity(commands, sprites, feet, kind, parachute, alert);
                    }
                }
            }
            // `SpawnMooksAction.Start` (`SpawnMooksAction.cs:145-148`): runs after
            // `spawnUndead`/`spawnTruck`, spawning `PureEvil` (`ZSatan`).
            if satan
                && mooks == 0
                && let Some(sprites) = world.doodad_sprites.as_deref()
            {
                let pos = corner((col, row))
                    + Vec2::new(
                        -x_range * 0.5 + x_range * next_unit(rng),
                        -y_range * 0.5 + y_range * next_unit(rng),
                    );
                let ground = ground_top_at(&world.grid, pos);
                let fade_in = cam.is_none_or(|c| {
                    let (mid, half) = (c.translation.truncate(), view_half(c));
                    (pos.x - mid.x).abs() <= half.x + 16.0
                        && (ground - mid.y).abs() <= half.y + 16.0
                });
                crate::doodads::spawn_satan(
                    commands,
                    sprites,
                    pos,
                    ground,
                    fade_in,
                    &mut world.vfx,
                );
            }
        }
        TriggerActionDef::Bombardment {
            col,
            row,
            repeat,
            bomb,
            ..
        } => {
            let target = corner((col, row));
            bomb.send(commands, world.doodad_sprites.as_deref(), target);
            if repeat {
                rt.bombardments.push(Bombardment::new(target, bomb));
            }
        }
        TriggerActionDef::Ambush(ambush) => {
            rt.ambushes.push(ambush);
        }
        TriggerActionDef::CameraMove {
            hold,
            letterbox,
            lock_zoom,
            lock_x,
            lock_y,
            legs,
            ..
        } => {
            let legs: VecDeque<Leg> = legs
                .iter()
                .map(|l| Leg {
                    to: Vec2::new(l.col as f32 * TILE, l.row as f32 * TILE),
                    seconds: l.seconds,
                    zoom: l.zoom,
                })
                .collect();
            let first = legs[0];
            let from_zoom = rt.view.goal;
            rt.cameras.push(ScriptedCamera {
                from: cam_pos.unwrap_or(first.to),
                from_zoom,
                several: legs.len() > 2,
                legs,
                // The first step belongs to this frame.
                left: first.seconds - dt,
                age: 0.0,
                hold,
                lock_zoom,
                lock_x,
                lock_y,
            });
            if let Some(amount) = letterbox {
                rt.letterbox.move_to(amount, first.seconds);
                rt.hud_hidden = amount > 0.0;
            }
        }
        TriggerActionDef::CameraZoom { zoom, seconds, .. } => {
            rt.view.ease_to(zoom, seconds);
        }
        TriggerActionDef::TimeSlowdown {
            scale, duration, ..
        } => {
            rt.time_slow = Some(TimeSlowState {
                left: duration.max(0.0),
                elapsed: 0.0,
                target: scale.clamp(0.05, 1.0),
                scaling_down: true,
            });
        }
        // `LevelEventActionType.PlayCutscene`.
        TriggerActionDef::LevelEvent {
            action_type: 2,
            cutscene,
            ..
        } => {
            let card = boss_cutscene::by_id(cutscene as usize);
            if let (Some(card), Some(queue)) = (card, world.cutscenes.as_deref_mut()) {
                queue.0 = Some(card.id);
            }
        }
        // `LevelEventActionType.ActivateTrigger`.
        TriggerActionDef::LevelEvent {
            action_type: 4,
            cutscene: index,
            ..
        } => {
            if let Some(enabled) = rt.enabled.get_mut(index as usize) {
                *enabled = true;
            }
            if let Some(fired) = rt.fired.get_mut(index as usize) {
                *fired = false;
            }
        }
        // `LevelEventActionType.DeactivateTrigger`.
        TriggerActionDef::LevelEvent {
            action_type: 5,
            cutscene: index,
            ..
        } => {
            if let Some(enabled) = rt.enabled.get_mut(index as usize) {
                *enabled = false;
            }
        }
        TriggerActionDef::Weather {
            weather,
            rain,
            ambience,
            ..
        } => {
            if let Some(sky) = world.weather.as_deref_mut() {
                sky.change(weather, rain, ambience);
            }
        }
        TriggerActionDef::Bloom {
            intensity,
            threshold,
            ..
        } => {
            if let Some(sky) = world.weather.as_deref_mut() {
                sky.set_glow(intensity, threshold);
            }
        }
        TriggerActionDef::Cage { col, row, .. } => {
            if let (Some(sprites), Some(art)) = (
                world.doodad_sprites.as_deref(),
                world.terrain_art.as_deref(),
            ) {
                let corner = Vec2::new(col as f32, row as f32) * TILE;
                spawn_parachuted_cage(commands, sprites, art, corner);
            }
        }
        TriggerActionDef::AmmoCrate { col, row, .. } => {
            spawn_parachuted_ammo_crate(
                commands,
                world.doodad_sprites.as_deref(),
                world.terrain_art.as_deref(),
                world.grid.is_hell,
                col,
                row,
            );
        }
        TriggerActionDef::Walk {
            col, row, seconds, ..
        } => {
            rt.walk = Some(Walk {
                cell: (col, row),
                left: seconds,
                arrived: default(),
            });
        }
        TriggerActionDef::Orders { cell, orders, .. } => {
            if let Some(actor) = cast.find(cell) {
                commands.entity(actor).insert(Acting::new(orders));
            }
        }
        TriggerActionDef::Call { cell, function, .. } => {
            let Some(actor) = cast.find(cell) else {
                return;
            };
            match function {
                Call::DestroyUnit => commands.entity(actor).despawn(),
                Call::GoUp => {
                    if let Ok(mut elevator) = cast.elevators.get_mut(actor) {
                        elevator.send_up();
                    }
                }
                Call::GoDown => {
                    if let Ok(mut elevator) = cast.elevators.get_mut(actor) {
                        elevator.send_down();
                    } else if let Ok(mut giant) = cast.giant_elevators.get_mut(actor) {
                        giant.send_down();
                    }
                }
                Call::QuietDeath => {
                    if let Ok((_, mut mook, mut extra, tf)) = cast.mooks.get_mut(actor)
                        && mook.alive
                    {
                        mook.alive = false;
                        if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                            commands.entity(para).try_despawn();
                        }
                        let who = Victim::of(extra.as_deref());
                        spawn_mook_corpse(
                            commands,
                            world.doodad_sprites.as_deref(),
                            tf.translation.truncate(),
                            Vec2::ZERO,
                            mook.facing,
                            who,
                            Some(0),
                        );
                        commands.entity(mook.gun).try_despawn();
                        commands.entity(actor).try_despawn();
                    } else if let Ok((villager, tf)) = cast.villagers.get(actor) {
                        kill_quietly(
                            commands,
                            world.doodad_sprites.as_deref(),
                            actor,
                            villager,
                            tf.translation.truncate(),
                        );
                    }
                }
                Call::Death => {
                    if let Ok((_, mut mook, mut extra, tf)) = cast.mooks.get_mut(actor)
                        && mook.alive
                    {
                        mook.alive = false;
                        if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                            commands.entity(para).try_despawn();
                        }
                        let who = Victim::of(extra.as_deref());
                        let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                        let vx = -3.0 + 6.0 * next_unit(rng);
                        spawn_mook_corpse(
                            commands,
                            world.doodad_sprites.as_deref(),
                            tf.translation.truncate(),
                            Vec2::new(vx, 0.0),
                            mook.facing,
                            who,
                            Some(0),
                        );
                        emit_sfx(&mut world.sfx, kind.voice(Sfx::MookDeath));
                        commands.entity(mook.gun).try_despawn();
                        commands.entity(actor).try_despawn();
                    }
                }
                Call::Gib => {
                    if let Ok((_, mut mook, mut extra, tf)) = cast.mooks.get_mut(actor)
                        && mook.alive
                    {
                        mook.alive = false;
                        if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                            commands.entity(para).try_despawn();
                        }
                        let pos = tf.translation.truncate();
                        emit_sfx(&mut world.sfx, Sfx::GibSplat);
                        emit_vfx(
                            &mut world.vfx,
                            VfxEvent::GibSplat {
                                pos,
                                vel: Vec2::ZERO,
                            },
                        );
                        commands.entity(mook.gun).try_despawn();
                        commands.entity(actor).try_despawn();
                    }
                }
                Call::Activate => {
                    if let Ok(mut worm) = cast.worms.get_mut(actor) {
                        worm.activate(&mut world.sfx);
                    } else if let Ok(mut brood) = cast.brood_worms.get_mut(actor) {
                        brood.activate(&mut world.sfx);
                    } else if let Ok(mut alarm) = cast.alarms.get_mut(actor) {
                        alarm.activate();
                    } else if let Ok(mut turret) = cast.walls_of_guns.get_mut(actor) {
                        turret.activate(&mut world.sfx);
                    }
                }
                Call::Deactivate => {
                    if let Ok(mut worm) = cast.worms.get_mut(actor) {
                        worm.deactivate();
                    } else if let Ok(mut brood) = cast.brood_worms.get_mut(actor) {
                        brood.deactivate();
                    }
                }
                Call::Launch => {
                    if let Ok(mut boulder) = cast.rolling_boulders.get_mut(actor) {
                        boulder.launch();
                        emit_sfx(&mut world.sfx, Sfx::SlabHit);
                    }
                }
            }
        }
        TriggerActionDef::CallHelicopter { col, row, .. } => {
            if let Some(end) = world.extraction.as_deref_mut() {
                end.call_at(Vec2::new(col as f32 * TILE, row as f32 * TILE));
            }
        }
        TriggerActionDef::CallFakeHelicopter { col, row, .. } => {
            if let Some(end) = world.extraction.as_deref_mut() {
                end.call_fake_at(Vec2::new(col as f32 * TILE, row as f32 * TILE));
            }
        }
        TriggerActionDef::CallHellPortal { col, row, .. } => {
            let pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
            crate::exit_portal::spawn_exit_portal(commands, pos);
        }
        TriggerActionDef::DamageUnit { cell, damage, .. } => {
            let Some(actor) = cast.find(cell) else {
                return;
            };
            if let Ok((mut evil, mut sai, tf)) = cast.evils.get_mut(actor)
                && evil.alive
            {
                let dmg = damage.max(1);
                evil.health -= dmg;
                let pos = tf.translation.truncate();
                if evil.health <= 0 {
                    evil.alive = false;
                    emit_sfx(&mut world.sfx, Sfx::SatanDeath);
                    if dmg >= 6 || sai.is_none() {
                        commands.entity(actor).try_despawn();
                        emit_sfx(&mut world.sfx, Sfx::GibSplat);
                        emit_vfx(
                            &mut world.vfx,
                            VfxEvent::GibSplat {
                                pos,
                                vel: Vec2::ZERO,
                            },
                        );
                        emit_vfx(&mut world.vfx, VfxEvent::EvilSpunk { pos, count: 8 });
                    } else if let Some(s) = sai.as_deref_mut() {
                        s.using_special = false;
                        s.vel_x = -s.facing * 45.0;
                        evil.vel_y = 95.0;
                        s.dead_frames = 0;
                        s.death_frame = 0;
                        s.death_counter = 0.0;
                        emit_vfx(
                            &mut world.vfx,
                            VfxEvent::BloodBurst {
                                pos,
                                count: 8,
                                big: false,
                            },
                        );
                    }
                } else if let Some(s) = sai.as_deref_mut() {
                    s.using_special = false;
                    s.panic_timer = 1.6;
                    s.flee_dir = -s.facing;
                }
            } else if let Ok((_, mut mook, mut extra, tf)) = cast.mooks.get_mut(actor)
                && mook.alive
            {
                let dmg = damage.max(1);
                let survived = if let Some(ex) = extra.as_deref_mut() {
                    ex.hp -= dmg;
                    ex.hp > 0
                } else {
                    false
                };
                if !survived {
                    mook.alive = false;
                    if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                        commands.entity(para).try_despawn();
                    }
                    let who = Victim::of(extra.as_deref());
                    let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                    spawn_mook_corpse(
                        commands,
                        world.doodad_sprites.as_deref(),
                        tf.translation.truncate(),
                        Vec2::ZERO,
                        mook.facing,
                        who,
                        extra.as_deref().map(|e| e.hp),
                    );
                    emit_sfx(&mut world.sfx, kind.voice(Sfx::MookDeath));
                    commands.entity(mook.gun).try_despawn();
                    commands.entity(actor).try_despawn();
                }
            }
        }
        TriggerActionDef::SpawnAlien { col, row, kind, .. } => {
            if let Some(sprites) = world.doodad_sprites.as_deref() {
                let pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                let feet = Vec2::new(pos.x, ground_top_at(&world.grid, pos));
                let alien_kind = match kind {
                    0 => MookKind::AlienFaceHugger,
                    2 => MookKind::AlienBrute,
                    3 => MookKind::AlienMelter,
                    _ => MookKind::AlienXenomorph,
                };
                let alien = spawn_mook_entity(commands, sprites, feet, alien_kind, false, false);
                commands.entity(alien).insert(Role((col, row)));
            }
        }
        TriggerActionDef::SpawnBossTank { col, row, .. } => {
            crate::bosses::spawn_boss_tank(
                commands,
                world.interactive_sprites.as_deref(),
                &world.grid,
                col,
                row,
            );
        }
        TriggerActionDef::Lives { count, .. } => {
            if let Some(lives) = world.lives.as_deref_mut() {
                lives.0 = count;
            }
        }
        TriggerActionDef::Specials { count, .. } => {
            for (_, mut player, ..) in player_q.iter_mut() {
                player.special_ammo = count.min(u8::MAX as u32) as u8;
            }
        }
        TriggerActionDef::Variable {
            manipulation,
            amount,
            name,
            ..
        } => match manipulation {
            0 => *rt.variables.entry(name).or_insert(0.0) += amount,
            1 => *rt.variables.entry(name).or_insert(0.0) -= amount,
            2 => {
                rt.variables.insert(name, amount);
            }
            3 => rt.variable_rates.push(VariableRate { name, rate: amount }),
            4 => rt.variable_rates.push(VariableRate {
                name,
                rate: -amount,
            }),
            _ => {}
        },
        TriggerActionDef::TextDisplayContinuous {
            action_name,
            display_decimals,
            template,
            ..
        } => {
            rt.text_displays.push(ActiveTextDisplay {
                action_name,
                display_decimals,
                template,
            });
        }
        TriggerActionDef::StopTriggerAction { action_name, .. } => {
            rt.text_displays.retain(|d| d.action_name != action_name);
        }
        TriggerActionDef::CallLaserBeam {
            col,
            row,
            col2,
            row2,
            target_heli,
            ..
        } => {
            let origin = Vec2::new(col as f32 * TILE, row as f32 * TILE);
            let aim = Vec2::new(col2 as f32 * TILE, row2 as f32 * TILE);
            crate::laser_beam::spawn_laser_beam(commands, origin, aim, target_heli, 1.0);
        }
        TriggerActionDef::CallBros { function, .. } => match function {
            BroCall::SetImmuneToOutOfBounds => {
                for (entity, ..) in player_q.iter() {
                    commands.entity(entity).insert(ImmuneToOutOfBounds);
                }
            }
            BroCall::Stun => {
                for (entity, mut player, ..) in player_q.iter_mut() {
                    player.vel.x = 0.0;
                    commands
                        .entity(entity)
                        .insert(crate::player::PlayerStun(0.33));
                }
            }
        },
        TriggerActionDef::TeleportBros { col, row, .. } => {
            let target = Vec2::new(col as f32 * TILE, row as f32 * TILE);
            for (idx, (_, mut player, mut tf, _)) in player_q.iter_mut().enumerate() {
                tf.translation.x = target.x + idx as f32 * 8.0;
                tf.translation.y = target.y + SPRITE_OFFSET_Y;
                player.vel = Vec2::ZERO;
            }
            rt.walk = None;
            if let Ok(mut cam_tf) = cam_q.single_mut() {
                cam_tf.translation.x = target.x;
                cam_tf.translation.y = target.y;
            }
        }
        TriggerActionDef::CameraShake { amount, .. } => {
            if let Some(shake) = world.shake.as_deref_mut() {
                shake.add(amount);
            }
        }
        TriggerActionDef::CallSandworm {
            col,
            row,
            direction,
            ..
        } => {
            rt.sandworm_calls.push(PendingSandwormCall {
                pos: Vec2::new(col as f32 * TILE, row as f32 * TILE),
                direction,
            });
        }
        TriggerActionDef::LevelEvent {
            action_type,
            cutscene,
            ..
        } => {
            if let Some(cues) = world.cues.as_deref_mut() {
                cues.write(LevelCue {
                    kind: action_type,
                    arg: cutscene,
                });
            }
            // `LevelEventActionType.SatanLaugh (30)`: `Announcer.SatanLaugh`.
            if action_type == 30 {
                emit_sfx(&mut world.sfx, Sfx::AnnouncerSatanLaugh);
            }
            // `LevelEventActionType.LevelEndSuccess`.
            if action_type == 0
                && let Some(end) = world.extraction.as_deref_mut()
            {
                end.finish_in(0.0);
            }
        }
    }
}
