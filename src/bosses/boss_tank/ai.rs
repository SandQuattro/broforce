//! BossTank AI decision tree (`think`), standing/flying movement, thrusters,
//! terrain & unit crushing, seeking/airstrike rockets, mook hatches, and visual sync.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use super::super::BossIo;
use super::*;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{Mook, MookExtra, MookKind, Z_ENEMY_BULLET, spawn_mook_with_vel};
use crate::enemies::EnemyRocket;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Player, PlayerIntro, PlayerLife, raycast_solid_terrain};
use crate::terrain::{
    CellDamageResult, TerrainDirty, TerrainGrid, TerrainHealth, crush_terrain_cell,
};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

pub(super) fn think(
    boss: &mut BossTankBoss,
    grid: &TerrainGrid,
    hero_feet: Option<Vec2>,
    cam_pos: Vec2,
) {
    boss.think_counter = 1.0;
    boss.think_state += 1;
    match boss.pattern {
        BossTankPattern::Flying => match boss.think_state {
            0 => boss.think_counter = 1.6,
            1 => boss.think_counter = 0.4,
            2 => {
                boss.target_pos.y = boss.start_pos.y + 96.0;
                boss.x_pos_index += 1;
                get_land_position(boss, grid);
                boss.target_pos.x = boss.land_pos_x(boss.current_land_idx);
                boss.think_counter = 6.2;
            }
            3 => {
                if !boss.has_sides {
                    boss.spawning_mooks = true;
                }
                boss.think_counter = 12.0;
            }
            4 => {
                boss.think_counter = 8.0;
                boss.treads_want_open = false;
            }
            5 => boss.set_pattern(BossTankPattern::Standing),
            _ => {}
        },
        BossTankPattern::Standing => {
            if !boss.has_sides {
                if check_flying(boss, hero_feet) || next_unit(&mut boss.rng) > 0.3 {
                    boss.treads_want_open = true;
                    boss.set_pattern(BossTankPattern::Flying);
                }
                return;
            }
            match boss.think_state {
                0 => {
                    if !check_flying(boss, hero_feet) {
                        let dx = boss.pos.x - cam_pos.x;
                        boss.rocket_fire_dir = 0;
                        if dx > 0.0 {
                            if boss.left_hp > 0 {
                                boss.left_cannon_pose = CannonPose::Horizontal;
                                boss.rocket_fire_dir = -1;
                            } else if boss.right_hp > 0 {
                                boss.right_cannon_pose = CannonPose::Horizontal;
                                boss.rocket_fire_dir = 1;
                            }
                        } else if boss.right_hp > 0 {
                            boss.right_cannon_pose = CannonPose::Horizontal;
                            boss.rocket_fire_dir = 1;
                        } else if boss.left_hp > 0 {
                            boss.left_cannon_pose = CannonPose::Horizontal;
                            boss.rocket_fire_dir = -1;
                        }
                        if boss.rocket_fire_dir == 0 {
                            boss.drop_sides();
                        }
                        boss.think_counter = 1.0;
                    } else {
                        boss.treads_want_open = true;
                        boss.set_pattern(BossTankPattern::Flying);
                    }
                }
                1 => {
                    boss.rocket_fire_index = 0;
                    boss.rocket_fire_counter = 0.0;
                    boss.think_counter = 3.0;
                }
                2 => {
                    boss.left_cannon_pose = CannonPose::Closed;
                    boss.right_cannon_pose = CannonPose::Closed;
                }
                3 => {
                    if hero_nearby(hero_feet, boss.pos + Vec2::Y * 128.0, 64.0, 64.0) {
                        boss.spawning_mooks = true;
                        boss.think_counter = 4.4;
                    } else if hero_nearby(hero_feet, boss.pos + Vec2::Y * 80.0, 256.0, 80.0) {
                        boss.spawning_mooks = true;
                        boss.think_counter = 2.4;
                    } else {
                        boss.spawning_mooks = false;
                        boss.think_counter = 0.2;
                    }
                }
                4 => {
                    if !check_flying(boss, hero_feet) {
                        boss.think_counter = 2.0;
                        if boss.left_hp > 0 && boss.right_hp > 0 {
                            boss.left_cannon_pose = CannonPose::Upward;
                            boss.right_cannon_pose = CannonPose::Upward;
                        } else if boss.left_hp > 0 {
                            boss.left_cannon_pose = CannonPose::Upward;
                        } else if boss.right_hp > 0 {
                            boss.right_cannon_pose = CannonPose::Upward;
                        } else {
                            boss.drop_sides();
                        }
                    } else {
                        boss.treads_want_open = true;
                        boss.set_pattern(BossTankPattern::Flying);
                    }
                }
                5 => boss.think_counter = 2.0,
                6 => {
                    boss.left_cannon_pose = CannonPose::Closed;
                    boss.right_cannon_pose = CannonPose::Closed;
                    if boss.left_hp <= 0 && boss.right_hp <= 0 {
                        boss.drop_sides();
                    }
                }
                _ => {
                    let near_right = hero_nearby_dir(
                        hero_feet,
                        boss.pos + Vec2::new(-1.0, 16.0),
                        1,
                        170.0,
                        240.0,
                    );
                    let near_left = hero_nearby_dir(
                        hero_feet,
                        boss.pos + Vec2::new(1.0, 16.0),
                        -1,
                        170.0,
                        240.0,
                    );
                    if near_right || near_left {
                        boss.treads_want_open = true;
                        boss.set_pattern(BossTankPattern::Flying);
                    } else {
                        boss.think_counter = 0.1;
                        boss.think_state = -1;
                    }
                }
            }
        }
        BossTankPattern::ComingDown | BossTankPattern::Dying => {}
    }
}

pub(super) fn check_flying(boss: &mut BossTankBoss, hero_feet: Option<Vec2>) -> bool {
    if hero_nearby(hero_feet, boss.pos + Vec2::Y * 16.0, 70.0, 48.0) {
        return true;
    }
    if hero_nearby(hero_feet, boss.pos - Vec2::Y * 140.0, 80.0, 128.0) {
        boss.flying_check_count += 1;
        if boss.flying_check_count >= 3 {
            boss.flying_check_count = 0;
            return true;
        }
    }
    false
}

pub(super) fn hero_nearby(
    hero_feet: Option<Vec2>,
    origin: Vec2,
    x_range: f32,
    y_range: f32,
) -> bool {
    hero_feet
        .is_some_and(|h| (h.x - origin.x).abs() <= x_range && (h.y - origin.y).abs() <= y_range)
}

pub(super) fn hero_nearby_dir(
    hero_feet: Option<Vec2>,
    origin: Vec2,
    dir: i32,
    x_range: f32,
    y_range: f32,
) -> bool {
    hero_feet.is_some_and(|h| {
        let dx = (h.x - origin.x) * dir as f32;
        dx >= 0.0 && dx <= x_range && (h.y - origin.y).abs() <= y_range
    })
}

pub(super) fn get_land_position(boss: &mut BossTankBoss, grid: &TerrainGrid) {
    boss.current_land_idx = boss.min_land_idx;
    let mut tries = 9;
    let mut ok = false;
    while tries > 0 && !ok {
        tries -= 1;
        boss.current_land_idx =
            (boss.min_land_idx + (boss.x_pos_index % 2)).min(LAND_POS_COUNT - 1);
        let lx = boss.land_pos_x(boss.current_land_idx);
        let ceiling_blocked = raycast_ground_y(grid, lx - 24.0, boss.start_pos.y + 80.0, 48.0)
            .is_some()
            || raycast_ground_y(grid, lx + 24.0, boss.start_pos.y + 80.0, 48.0).is_some();
        let floor_missing = raycast_ground_y(grid, lx - 24.0, boss.start_pos.y + 48.0, 80.0)
            .is_none()
            || raycast_ground_y(grid, lx + 24.0, boss.start_pos.y + 48.0, 80.0).is_none();
        if ceiling_blocked || floor_missing {
            boss.min_land_idx = (boss.min_land_idx + 1).min(LAND_POS_COUNT - 1);
        } else {
            ok = true;
        }
    }
    if !ok {
        let back = (next_unit(&mut boss.rng) * 4.0) as usize;
        boss.current_land_idx = boss.min_land_idx.saturating_sub(back);
    }
}

pub(super) fn run_standing(
    boss: &mut BossTankBoss,
    dt: f32,
    io: &mut BossIo,
    hero_lives: &mut Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mooks: &mut Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
) {
    get_ground_height(boss, io);
    if boss.pos.y > boss.ground_height + 1.0 && boss.settled {
        boss.settled = false;
        boss.shake_counter = 0.3;
    }
    if !boss.settled {
        if boss.shake_counter > 0.0 {
            boss.shake_counter -= dt;
            boss.shake_x = (boss.shake_counter * 60.0).sin() * 2.0;
            return;
        }
        boss.vel.y -= GRAVITY * dt;
        let dy = boss.vel.y * dt;
        if boss.pos.y + dy < boss.ground_height {
            if boss.vel.y < -200.0 {
                boss.vel.y = 0.0;
                crush_ground(boss, io);
                emit_sfx(&mut io.sfx, Sfx::CarLand);
            } else {
                boss.pos.y = boss.ground_height;
                boss.settled = true;
                boss.vel.y = 0.0;
            }
        } else {
            boss.pos.y += dy;
        }
        boss.shake_x = 0.0;
        squash_units(boss, io, hero_lives, mooks);
    } else {
        boss.shake_x = 0.0;
    }
    if boss.pattern == BossTankPattern::Standing && boss.pos.y < MIN_Y_VALUE {
        boss.set_pattern(BossTankPattern::Flying);
    }
}

pub(super) fn run_flying(boss: &mut BossTankBoss, target_y: f32, target_x: f32, dt: f32) {
    let dx = target_x - boss.pos.x;
    let dy = target_y - boss.pos.y;
    if dy > 128.0 && boss.vel.y.abs() < 80.0 {
        boss.vel.y += dy * dt * 3.0;
    }
    if boss.vel.y.abs() < 50.0 {
        boss.vel.y += dy * dt * 8.0;
    } else {
        boss.vel.y += dy * dt * 3.0;
    }
    boss.vel.y *= 1.0 - dt * 4.0;

    if dx.abs() > 128.0 && boss.vel.x.abs() < 120.0 {
        boss.vel.x += dx * dt * 3.0;
    }
    if boss.vel.x.abs() < 60.0 {
        boss.vel.x += dx * dt * 4.0;
    } else {
        boss.vel.x += dx * dt * 2.0;
    }
    boss.vel.x *= 1.0 - dt * 3.0;

    boss.pos += boss.vel * dt;
    boss.shake_counter -= dt;
    boss.shake_x = (boss.shake_counter * 20.0).sin() * 2.0;
    if dx.abs() < 25.0 && dy.abs() < 25.0 && boss.think_counter > 0.6 {
        boss.think_counter = 0.6;
    }
}

pub(super) fn run_thrusters(
    boss: &mut BossTankBoss,
    dt: f32,
    io: &mut BossIo,
    hero_lives: &mut Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mooks: &mut Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
) {
    if boss.vel.y < -40.0 {
        boss.vel.y = -40.0;
    }
    boss.thruster_counter += dt;
    if boss.thruster_counter < 0.0334 {
        return;
    }
    boss.thruster_counter = 0.0;
    let y_off = boss.no_sides_y_offset;
    let lp = boss.pos + THRUSTER_LEFT_OFFSET + Vec2::Y * y_off;
    let rp = boss.pos + THRUSTER_RIGHT_OFFSET + Vec2::Y * y_off;
    for dx in [0.0, 4.0, 8.0] {
        emit_vfx(
            &mut io.vfx,
            VfxEvent::FlamePuff {
                pos: lp + Vec2::X * dx,
            },
        );
        emit_vfx(
            &mut io.vfx,
            VfxEvent::FlamePuff {
                pos: rp - Vec2::X * dx,
            },
        );
    }
    let (center, half) = if boss.has_sides {
        (boss.pos + Vec2::Y * 8.0, Vec2::new(24.0, 24.0))
    } else {
        (
            boss.pos - Vec2::Y * (boss.no_sides_y_offset + 8.0),
            Vec2::new(18.0, 16.0),
        )
    };
    crush_units_in_box(center, half, io, hero_lives, mooks);
}

pub(super) fn squash_units(
    boss: &BossTankBoss,
    io: &mut BossIo,
    hero_lives: &mut Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mooks: &mut Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
) {
    if boss.has_sides {
        let tread_shift = (1.0 - boss.treads_open) * TREAD_CLOSE_DELTA;
        let lx = boss.pos.x - 58.8 + tread_shift;
        let rx = boss.pos.x + 59.0 - tread_shift;
        crush_units_in_box(
            Vec2::new(lx, boss.pos.y - 8.0),
            Vec2::new(24.0, 8.0),
            io,
            hero_lives,
            mooks,
        );
        crush_units_in_box(
            Vec2::new(rx, boss.pos.y - 8.0),
            Vec2::new(24.0, 8.0),
            io,
            hero_lives,
            mooks,
        );
    } else {
        let y = boss.pos.y - boss.no_sides_y_offset - 8.0;
        crush_units_in_box(
            Vec2::new(boss.pos.x + THRUSTER_LEFT_OFFSET.x, y),
            Vec2::new(12.0, 8.0),
            io,
            hero_lives,
            mooks,
        );
        crush_units_in_box(
            Vec2::new(boss.pos.x + THRUSTER_RIGHT_OFFSET.x, y),
            Vec2::new(12.0, 8.0),
            io,
            hero_lives,
            mooks,
        );
    }
}

pub(super) fn crush_units_in_box(
    center: Vec2,
    half: Vec2,
    io: &mut BossIo,
    hero_lives: &mut Query<(&Transform, Option<&PlayerIntro>, &mut PlayerLife), With<Player>>,
    mooks: &mut Query<(&Transform, &mut Mook, Option<&mut MookExtra>), Without<Player>>,
) {
    for (ptf, _, life) in hero_lives.iter_mut() {
        if !life.dead && life.invuln <= 0.0 {
            let d = (ptf.translation.truncate() - center).abs();
            if d.x <= half.x + 8.0
                && d.y <= half.y + 12.0
                && let Some(eb) = io.enemy_booms.as_deref_mut()
            {
                eb.write(EnemyExplosion {
                    pos: center,
                    radius: half.x.max(half.y) + 12.0,
                    damage: 20,
                });
            }
        }
    }
    for (mtf, mut mook, mut extra) in mooks.iter_mut() {
        if !mook.alive {
            continue;
        }
        let d = (mtf.translation.truncate() - center).abs();
        if d.x <= half.x + 8.0 && d.y <= half.y + 12.0 {
            mook.alive = false;
            if let Some(ex) = extra.as_deref_mut() {
                ex.hp = 0;
            }
        }
    }
}

pub(super) fn fire_seeking_rocket(
    commands: &mut Commands,
    boss: &mut BossTankBoss,
    doodad_sprites: Option<&crate::doodads::DoodadSprites>,
    io: &mut BossIo,
) {
    let muzzle = if boss.rocket_fire_dir < 0 {
        if boss.left_hp > 0 {
            Some(boss.pos + Vec2::new(-63.0, 57.0))
        } else {
            None
        }
    } else if boss.rocket_fire_dir > 0 {
        if boss.right_hp > 0 {
            Some(boss.pos + Vec2::new(65.0, 57.0))
        } else {
            None
        }
    } else {
        boss.think_counter = 0.0;
        None
    };
    if let Some(pos) = muzzle {
        let img = doodad_sprites
            .map(|s| s.enemy_rocket.clone())
            .unwrap_or_default();
        let vel = Vec2::new(boss.rocket_fire_dir as f32 * 100.0, 0.0);
        let wobble = next_unit(&mut boss.rng);
        let mut rocket = EnemyRocket::seeking(vel, wobble);
        rocket.life = 6.0;
        rocket.health = 9;
        rocket.launch(commands, img, pos.extend(Z_ENEMY_BULLET + 0.1));
        emit_sfx(&mut io.sfx, Sfx::Rocket);
        emit_vfx(
            &mut io.vfx,
            VfxEvent::MuzzleFlash {
                pos,
                facing: boss.rocket_fire_dir as f32,
            },
        );
    }
    boss.rocket_fire_index += 1;
}

pub(super) fn launch_airstrike_rocket(
    commands: &mut Commands,
    boss: &mut BossTankBoss,
    doodad_sprites: Option<&crate::doodads::DoodadSprites>,
    io: &mut BossIo,
) {
    let left_muzzle = boss.pos + Vec2::new(-40.0, 89.0);
    let right_muzzle = boss.pos + Vec2::new(40.0, 89.0);
    let chosen = if boss.rocket_fire_index % 2 == 0 {
        if boss.left_hp > 0 {
            boss.left_recoil = 1.0;
            Some(left_muzzle)
        } else if boss.right_hp > 0 {
            boss.right_recoil = 1.0;
            Some(right_muzzle)
        } else {
            None
        }
    } else if boss.right_hp > 0 {
        boss.right_recoil = 1.0;
        Some(right_muzzle)
    } else if boss.left_hp > 0 {
        boss.left_recoil = 1.0;
        Some(left_muzzle)
    } else {
        None
    };

    if let Some(pos) = chosen {
        let img = doodad_sprites
            .map(|s| s.enemy_rocket.clone())
            .unwrap_or_default();
        let slot = boss.airstrike_offset_amount % 7;
        let side = boss.airstrike_offset_side;
        boss.airstrike_offset_amount += 1 + (next_unit(&mut boss.rng) * 2.0) as i32;
        boss.airstrike_offset_side *= -1;
        commands.spawn((
            BossAirstrikeRocket {
                vel: Vec2::new(0.0, 200.0),
                life: 0.8,
                smoke_tick: 0.0,
                offset_side: side,
                offset_slot: slot,
            },
            Sprite {
                image: img,
                rect: Some(Rect::new(0.0, 0.0, 32.0, 16.0)),
                custom_size: Some(Vec2::new(32.0, 16.0)),
                ..default()
            },
            Transform::from_translation(pos.extend(Z_ENEMY_BULLET + 0.11))
                .with_rotation(Quat::from_rotation_z(-FRAC_PI_2)),
        ));
        emit_sfx(&mut io.sfx, Sfx::Rocket);
        emit_vfx(&mut io.vfx, VfxEvent::FlamePuff { pos });
    }
    boss.rocket_fire_index += 1;
}

pub(super) fn run_spawning_mooks(
    commands: &mut Commands,
    boss: &mut BossTankBoss,
    dt: f32,
    doodad_sprites: Option<&crate::doodads::DoodadSprites>,
) {
    boss.spawn_mook_counter += dt;
    if boss.spawn_mook_counter > 0.2 {
        if let Some(sprites) = doodad_sprites {
            let kind = if next_unit(&mut boss.rng) >= 0.66 {
                MookKind::Suicide
            } else {
                MookKind::Regular
            };
            if boss.has_sides {
                spawn_mook_with_vel(
                    commands,
                    sprites,
                    boss.pos + MOOK_LAUNCH_OFFSET,
                    Vec2::ZERO,
                    kind,
                    false,
                    true,
                );
            } else {
                boss.mook_spawn_index += 1;
                let dir = if boss.mook_spawn_index % 2 == 0 {
                    -1.0
                } else {
                    1.0
                };
                let parachute = boss.center_hp > 0 && next_unit(&mut boss.rng) > 0.05;
                spawn_mook_with_vel(
                    commands,
                    sprites,
                    boss.pos + Vec2::Y * 48.0,
                    Vec2::new(dir * 180.0, 400.0),
                    kind,
                    parachute,
                    false,
                );
            }
        }
        boss.spawn_mook_counter -= if boss.has_sides { 0.4 } else { 0.16 };
    }
    if boss.think_counter < 1.8 {
        boss.spawning_mooks = false;
    }
}

pub(super) fn raycast_ground_y(grid: &TerrainGrid, x: f32, y: f32, max_dist: f32) -> Option<f32> {
    raycast_solid_terrain(grid, Vec2::new(x, y), -Vec2::Y, max_dist).map(|(hit, ..)| hit.y)
}

pub(super) fn get_ground_height(boss: &mut BossTankBoss, io: &mut BossIo) {
    boss.ground_height = -200.0;
    let tread_shift = (1.0 - boss.treads_open) * TREAD_CLOSE_DELTA;
    let offsets: Vec<f32> = if boss.has_sides {
        let lx = -58.8 + tread_shift;
        let rx = 59.0 - tread_shift;
        vec![lx - 8.0, lx + 8.0, rx - 8.0, rx + 8.0]
    } else {
        vec![-32.0, -16.0, 0.0, 16.0, 32.0]
    };
    let mut checks = Vec::with_capacity(offsets.len());
    for ox in offsets {
        if let Some(hy) = raycast_ground_y(&io.grid, boss.pos.x + ox, boss.pos.y + 6.0, 64.0) {
            if hy > boss.ground_height {
                boss.ground_height = hy;
            }
            checks.push(hy > boss.pos.y - 9.0);
        } else {
            checks.push(false);
        }
    }
    let left_ok =
        checks.first().copied().unwrap_or(false) || checks.get(1).copied().unwrap_or(false);
    let right_ok =
        checks.get(2).copied().unwrap_or(false) || checks.get(3).copied().unwrap_or(false);
    let any_ok = checks.iter().copied().any(|b| b);
    let acceptable = !((!left_ok || !right_ok) && any_ok);
    if !acceptable {
        crush_ground(boss, io);
    }
}

pub(super) fn crush_ground(boss: &mut BossTankBoss, io: &mut BossIo) {
    let count = if boss.has_sides { 10 } else { 5 };
    for i in 0..count {
        let ox = (count as f32 - 1.0) * 0.5 * -TILE + i as f32 * TILE;
        if let Some((hit, col, row)) = raycast_solid_terrain(
            &io.grid,
            Vec2::new(boss.pos.x + ox, boss.pos.y + 6.0),
            -Vec2::Y,
            48.0,
        ) && hit.y > boss.pos.y - 12.0
        {
            if let Some(hp) = io.terrain_hp.as_deref_mut()
                && crush_terrain_cell(&mut io.grid, hp, col, row, 5) != CellDamageResult::None
                && let Some(dirty) = io.dirty.as_deref_mut()
            {
                dirty.0 = true;
            }
            boss.vel.y = 0.0;
        }
    }
}

pub(super) fn crush_blocks_at(
    grid: &mut TerrainGrid,
    mut terrain_hp: Option<&mut TerrainHealth>,
    mut dirty: Option<&mut TerrainDirty>,
    pos: Vec2,
) {
    for (dx, dy) in [(-8.0, 8.0), (8.0, 8.0), (-8.0, -8.0), (8.0, -8.0)] {
        let col = ((pos.x + dx + TILE * 0.5) / TILE).floor() as i32;
        let row = ((pos.y + dy + TILE * 0.5) / TILE).floor() as i32;
        if col >= 0
            && row >= 0
            && grid.is_solid(col, row)
            && let Some(hp) = terrain_hp.as_deref_mut()
            && crush_terrain_cell(grid, hp, col as usize, row as usize, 5) != CellDamageResult::None
            && let Some(d) = dirty.as_deref_mut()
        {
            d.0 = true;
        }
    }
}

pub(super) fn state_frame(hp: i32, max_hp: i32) -> f32 {
    if hp <= 0 {
        2.0
    } else if (hp as f32) < (max_hp as f32) * DAMAGED_RATIO {
        1.0
    } else {
        0.0
    }
}

#[allow(clippy::type_complexity)]
pub(super) fn sync_parts(
    owner: Entity,
    boss: &BossTankBoss,
    parts: &mut Query<
        (&BossTankPart, &mut Sprite, &mut Transform, &mut Visibility),
        (
            Without<BossTankBoss>,
            Without<Player>,
            Without<Mook>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    let tread_shift = (1.0 - boss.treads_open) * TREAD_CLOSE_DELTA;
    for (part, mut sprite, mut tf, mut vis) in parts.iter_mut() {
        if part.owner != owner {
            continue;
        }
        let (shown, frame, hurt, pos, rot) = match part.kind {
            BossTankPartKind::Center => (
                !boss.finished,
                state_frame(boss.center_hp, CENTER_MAX_HP),
                boss.center_hurt > 0.0,
                CENTER_POS + Vec2::Y * boss.no_sides_y_offset,
                0.0,
            ),
            BossTankPartKind::LeftSide => (
                !boss.finished && boss.has_sides,
                state_frame(boss.left_hp, LEFT_SIDE_MAX_HP),
                boss.left_hurt > 0.0,
                LEFT_SIDE_POS,
                0.0,
            ),
            BossTankPartKind::RightSide => (
                !boss.finished && boss.has_sides,
                state_frame(boss.right_hp, RIGHT_SIDE_MAX_HP),
                boss.right_hurt > 0.0,
                RIGHT_SIDE_POS,
                0.0,
            ),
            BossTankPartKind::LeftCannon => {
                let slide = -31.0 * boss.left_cannon_open;
                let rot = -FRAC_PI_2 * boss.left_cannon_up;
                let recoil = Vec2::new(0.0, -5.0 * boss.left_recoil);
                (
                    !boss.finished && boss.has_sides && boss.left_cannon_open > 0.01,
                    state_frame(boss.left_hp, LEFT_SIDE_MAX_HP),
                    boss.left_hurt > 0.0,
                    LEFT_CANNON_REST + Vec2::X * slide + recoil,
                    rot,
                )
            }
            BossTankPartKind::RightCannon => {
                let slide = 31.0 * boss.right_cannon_open;
                let rot = FRAC_PI_2 * boss.right_cannon_up;
                let recoil = Vec2::new(0.0, -5.0 * boss.right_recoil);
                (
                    !boss.finished && boss.has_sides && boss.right_cannon_open > 0.01,
                    state_frame(boss.right_hp, RIGHT_SIDE_MAX_HP),
                    boss.right_hurt > 0.0,
                    RIGHT_CANNON_REST + Vec2::X * slide + recoil,
                    rot,
                )
            }
            BossTankPartKind::TreadLeft => (
                !boss.finished && boss.has_sides,
                state_frame(boss.tread_left_hp, TREAD_MAX_HP),
                boss.tread_left_hurt > 0.0,
                TREAD_LEFT_OPEN + Vec2::X * tread_shift,
                0.0,
            ),
            BossTankPartKind::TreadRight => (
                !boss.finished && boss.has_sides,
                state_frame(boss.tread_right_hp, TREAD_MAX_HP),
                boss.tread_right_hurt > 0.0,
                TREAD_RIGHT_OPEN - Vec2::X * tread_shift,
                0.0,
            ),
        };
        vis.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let x0 = frame * part.frame_w;
        sprite.rect = Some(Rect::new(x0, 0.0, x0 + part.frame_w, part.frame_h));
        sprite.color = if hurt {
            Color::srgb(2.2, 2.2, 2.2)
        } else {
            Color::WHITE
        };
        tf.translation.x = pos.x;
        tf.translation.y = pos.y;
        tf.rotation = Quat::from_rotation_z(rot);
    }
}
