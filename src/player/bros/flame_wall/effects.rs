//! Per-cell payload effects (Fire, Blast, Freeze, HolyWater, Matilda Mark) and
//! delayed Matilda sniper target resolution.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::block_fires::Ignition;
use crate::coop::{Bros, PlayerSlot, slot_of};
use crate::parallax::TILE;
use crate::player::bros::{damage_ground_range, demolition_bro, spawn_strike};
use crate::player::{
    Flee, FreezePulse, Player, PlayerFeedback, PlayerLife, SPRITE_OFFSET_Y, emit_missile_hit,
    emit_panic,
};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, Z_VFX, emit_vfx};

use super::{
    BLAST_BONUS_KNOCK_RADIUS, BLAST_BONUS_KNOCK_Y, BLAST_GROUND_RADIUS, BLAST_SHOT_HIT_RADIUS,
    FORCE_DAMAGE_GROUND_CHANCE, FREEZE_PANIC_RADIUS, FREEZE_PANIC_TIME, FREEZE_RADIUS,
    FlameWallExplosion, FloodEffect, HELL_FLAME, HOLY_WATER_BLESS_DURATION,
    HOLY_WATER_BLESS_RADIUS, MATILDA_FOLLOWUP_MAX, MATILDA_FOLLOWUP_MIN, MATILDA_FORCE_X,
    MATILDA_FORCE_Y, MATILDA_MARK_RANGE, MATILDA_MAX_SHOTS, MATILDA_OBJECT_DAMAGE, MATILDA_TIME,
    MATILDA_UNIT_DAMAGE, MATILDA_VARIANCE, MAX_PUFF_DELAY, MatildaTarget, SHOT_HIT_RADIUS,
    UNIT_HIT_RADIUS, WallDir, next_unit, spawn_puddle_visual,
};

#[allow(clippy::type_complexity)]
pub(super) fn bless_hero_in_puddle(
    wall: &FlameWallExplosion,
    fb: &mut PlayerFeedback,
    player_q: &Query<
        (
            &mut Player,
            &Transform,
            Option<&PlayerLife>,
            Option<&PlayerSlot>,
        ),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::Cage>,
        ),
    >,
) {
    for (_, ptf, life, slot) in player_q {
        if life.is_some_and(|l| l.dead) {
            continue;
        }
        let hero_feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let inside = wall.persistent.iter().any(|&(c, r)| {
            let cell = Vec2::new(c as f32 * TILE, r as f32 * TILE);
            (hero_feet.x - cell.x).abs() < HOLY_WATER_BLESS_RADIUS
                && (hero_feet.y - cell.y).abs() < HOLY_WATER_BLESS_RADIUS
        });
        if inside && let Some(b) = fb.buffs_for_mut(slot_of(slot).0) {
            b.broffy.blessed = b.broffy.blessed.max(HOLY_WATER_BLESS_DURATION);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn apply_cell_effect(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    vfx_sprites: Option<&crate::vfx::VfxSprites>,
    freezes: &mut Option<MessageWriter<FreezePulse>>,
    mooks: &mut Query<
        (
            Entity,
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<Player>,
            Without<crate::doodads::Cage>,
        ),
    >,
    cages: &Query<
        (Entity, &crate::doodads::Cage, &Transform),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<Player>,
        ),
    >,
    player_q: &mut Query<
        (
            &mut Player,
            &Transform,
            Option<&PlayerLife>,
            Option<&PlayerSlot>,
        ),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::Cage>,
        ),
    >,
    bros: &Bros,
    wall: &mut FlameWallExplosion,
    col: i32,
    row: i32,
    dir_col: i32,
    dir_row: i32,
) {
    let center = Vec2::new(col as f32 * TILE, row as f32 * TILE);
    match wall.params.effect {
        FloodEffect::Fire => {
            // Unit fire damage + doodad/cage damage in radius 12 (`FlameWallExplosion.cs:374, 396`).
            let tag = if wall.params.hostile {
                wall.scorched.push(center);
                HELL_FLAME
            } else {
                "flame_wall"
            };
            spawn_strike(
                commands,
                tag,
                center,
                Vec2::splat(UNIT_HIT_RADIUS),
                wall.params.damage,
                16,
                Vec2::new(25.0 * dir_col as f32, 100.0 * dir_row as f32),
            );

            // Destroy enemy projectiles within radius 9 (`FlameWallExplosion.cs:378`).
            if wall.params.damage_shots {
                let reach = Vec2::splat(SHOT_HIT_RADIUS);
                let delay = next_unit(&mut wall.rng) * 0.1;
                emit_missile_hit(&mut fb.missile_hits, center, reach, 10, delay);
            }

            // Around the cell that the flame comes from, and its lower left corner.
            if wall.params.burn_ground {
                let from = center - Vec2::new(dir_col as f32, dir_row as f32) * TILE;
                let is_forced = next_unit(&mut wall.rng) < FORCE_DAMAGE_GROUND_CHANCE;
                commands.spawn(Ignition::Beside { is_forced }.at(from));
                commands.spawn(Ignition::Lick(5).at(from - TILE * 0.5));
            }

            // Spawn one of the 3 `FlameWallTestFlame*` puffs (`FlameWallExplosion.cs:342`).
            let delay = next_unit(&mut wall.rng) * MAX_PUFF_DELAY;
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::FlameWallPuff {
                    pos: Vec2::new(center.x, center.y - 4.0),
                    dir: dir_col,
                    delay,
                    hellish: wall.params.hostile,
                },
            );
        }
        FloodEffect::Blast => {
            // `BombermanStyleExplosion.CreateFlashBangPoint` (`BombermanStyleExplosion.cs:16-19`):
            // bonus knock-up `100` within `32 px` on living Mooks and the hero.
            for (_, mut mook, _, mtf) in mooks.iter_mut() {
                if !mook.alive {
                    continue;
                }
                let mpos = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                if (mpos.x - center.x).abs() <= BLAST_BONUS_KNOCK_RADIUS
                    && (mpos.y - center.y).abs() <= BLAST_BONUS_KNOCK_RADIUS
                {
                    mook.vel.y += BLAST_BONUS_KNOCK_Y;
                    mook.grounded = false;
                }
            }
            for (mut player, ptf, life, slot) in player_q.iter_mut() {
                if life.is_some_and(|l| l.dead) {
                    continue;
                }
                let pcenter = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y - 8.0);
                if (pcenter.x - center.x).abs() <= BLAST_BONUS_KNOCK_RADIUS
                    && (pcenter.y - center.y).abs() <= BLAST_BONUS_KNOCK_RADIUS
                {
                    player.vel.y += BLAST_BONUS_KNOCK_Y;
                    player.grounded = false;
                    let slot = slot_of(slot);
                    if bros.plays(slot, 36)
                        && let Some(b) = fb.buffs_for_mut(slot.0)
                    {
                        demolition_bro::roll_over(&player, b);
                    }
                }
            }

            // `FlashBangExplosion.CreateFlashBangPoint` (`FlashBangExplosion.cs:447-469`):
            // unit damage `5` in radius `12`, ground damage `3` and missile damage `3` in radius `16`.
            spawn_strike(
                commands,
                "bomberman_blast",
                center,
                Vec2::splat(UNIT_HIT_RADIUS),
                wall.params.damage,
                16,
                Vec2::new(100.0 * dir_col as f32, 100.0 * dir_row as f32),
            );
            if wall.params.block_damage > 0 {
                damage_ground_range(
                    grid,
                    fb,
                    center,
                    BLAST_GROUND_RADIUS,
                    wall.params.block_damage,
                );
            }
            if wall.params.damage_shots {
                let reach = Vec2::splat(BLAST_SHOT_HIT_RADIUS);
                let damage = wall.params.block_damage;
                emit_missile_hit(&mut fb.missile_hits, center, reach, damage, 0.1);
            }
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::Explosion {
                    pos: center,
                    radius: BLAST_GROUND_RADIUS,
                },
            );
        }
        FloodEffect::Freeze => {
            // `FlashBangExplosion.CreateFlashBangPoint` (`FlashBangExplosion.cs:477-484`):
            // `FreezeUnits` radius `24` (duration `2.5 s`) via `FreezePulse` + `PanicUnits` radius `32`.
            if let Some(fr) = freezes.as_mut() {
                fr.write(FreezePulse {
                    pos: center,
                    radius: FREEZE_RADIUS,
                });
            }
            let fr2 = FREEZE_RADIUS * FREEZE_RADIUS;
            emit_panic(
                &mut fb.panics,
                center,
                Vec2::splat(FREEZE_PANIC_RADIUS),
                Flee::Away,
                (FREEZE_PANIC_TIME, false),
            );
            for (_, mut mook, _, mtf) in mooks.iter_mut() {
                let mpos = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                if mook.alive && mpos.distance_squared(center) <= fr2 {
                    mook.vel.x = 0.0;
                }
            }
            emit_vfx(&mut fb.vfx, VfxEvent::FreezeSpreadPuff { pos: center });
        }
        FloodEffect::HolyWater => {
            // `HolyWaterExplosion.RunPoints` (`HolyWaterExplosion.cs:71-96`):
            // records persistent wet floor cell and emits holy shimmer VFX.
            // Normal Mooks take no damage (hell-unit damage is out of scope).
            if !wall.persistent.contains(&(col, row)) {
                wall.persistent.push((col, row));
                let z_jit = (wall.puddle_visuals.len() as f32) * 1e-4;
                let ve = spawn_puddle_visual(commands, col, row, z_jit);
                wall.puddle_visuals.push(((col, row), ve));
            }
            emit_vfx(&mut fb.vfx, VfxEvent::ElectricSparks { pos: center });
        }
        FloodEffect::Mark => {
            // `MatildaTargettingWave.TryAssassinateUnits` (`MatildaTargettingWave.cs:17-57`,
            // `FlameWallExplosion.cs:321-337, 384`): emit `TargettingWaveEffect` and mark
            // the next closest unmarked Mook (or object) within `(20, 20)`.
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::TargettingWavePuff {
                    pos: center,
                    dir_col,
                    dir_row,
                },
            );
            if bros.plays(wall.owner, 29) {
                let mark_y = center.y - TILE * 0.5;
                let shot_dir = if wall.dir == WallDir::Left { -1.0 } else { 1.0 };
                let mut best_mook: Option<(f32, Entity, Vec2)> = None;
                for (me, mook, _, mtf) in mooks.iter() {
                    if !mook.alive || wall.marked_units.contains(&me) {
                        continue;
                    }
                    let mfeet = mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                    let in_dir = match wall.dir {
                        WallDir::Right => mfeet.x >= wall.origin.x - 5.0,
                        WallDir::Left => mfeet.x <= wall.origin.x + 5.0,
                        WallDir::Any => true,
                    };
                    if !in_dir {
                        continue;
                    }
                    let dx = (mfeet.x - center.x).abs();
                    let dy = (mfeet.y - mark_y).abs();
                    if dx <= MATILDA_MARK_RANGE && dy <= MATILDA_MARK_RANGE {
                        let dist = dx + dy;
                        if best_mook.is_none_or(|(b, _, _)| dist < b) {
                            best_mook = Some((dist, me, mfeet));
                        }
                    }
                }
                if let Some((_, victim, mfeet)) = best_mook {
                    wall.marked_units.push(victim);
                    let delay = MATILDA_TIME
                        * (1.0 - MATILDA_VARIANCE
                            + next_unit(&mut wall.rng) * MATILDA_VARIANCE * 2.0);
                    let sprite = if let Some(vs) = vfx_sprites {
                        Sprite {
                            image: vs.brobocop_targeting.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(16.0)),
                            color: Color::srgba(1.0, 0.25, 0.25, 0.9),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: Color::NONE,
                            ..default()
                        }
                    };
                    let target_z = Z_VFX
                        + 1.5
                        + (wall.marked_units.len() + wall.marked_objects.len()) as f32 * 0.001;
                    commands.spawn((
                        MatildaTarget {
                            owner: wall.owner,
                            victim,
                            delay,
                            shots_left: MATILDA_MAX_SHOTS,
                            dir: shot_dir,
                        },
                        sprite,
                        Transform::from_xyz(mfeet.x, mfeet.y + 8.0, target_z),
                    ));
                    emit_sfx(&mut fb.sfx, Sfx::TargetBeep);
                } else {
                    let mut best_obj: Option<(f32, Entity, Vec2)> = None;
                    for (ce, cage, ctf) in cages.iter() {
                        if cage.broken || wall.marked_objects.contains(&ce) {
                            continue;
                        }
                        let cpos = ctf.translation.truncate();
                        let dx = (cpos.x - center.x).abs();
                        let dy = (cpos.y - center.y).abs();
                        if dx <= MATILDA_MARK_RANGE && dy <= MATILDA_MARK_RANGE {
                            let dist = dx + dy;
                            if best_obj.is_none_or(|(b, _, _)| dist < b) {
                                best_obj = Some((dist, ce, cpos));
                            }
                        }
                    }
                    if let Some((_, victim, cpos)) = best_obj {
                        wall.marked_objects.push(victim);
                        let delay = MATILDA_TIME
                            * (1.0 - MATILDA_VARIANCE
                                + next_unit(&mut wall.rng) * MATILDA_VARIANCE * 2.0);
                        let target_z = Z_VFX
                            + 1.5
                            + (wall.marked_units.len() + wall.marked_objects.len()) as f32 * 0.001;
                        commands.spawn((
                            MatildaTarget {
                                owner: wall.owner,
                                victim,
                                delay,
                                shots_left: 1,
                                dir: shot_dir,
                            },
                            Sprite {
                                color: Color::NONE,
                                ..default()
                            },
                            Transform::from_xyz(cpos.x, cpos.y, target_z),
                        ));
                        emit_sfx(&mut fb.sfx, Sfx::TargetBeep);
                    }
                }
            }
        }
    }
    wall.explosions_remaining -= 1;
}

/// Steps active [`MatildaTarget`] marks (`MatildaTarget.cs:29-62`); despawns all
/// marks immediately when their player no longer plays Brofessional.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn step_matilda_targets(
    commands: &mut Commands,
    dt: f32,
    bros: &Bros,
    fb: &mut PlayerFeedback,
    matilda_rng: &mut u32,
    matilda_targets: &mut Query<
        (Entity, &mut MatildaTarget, &mut Transform),
        (
            Without<FlameWallExplosion>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::Cage>,
            Without<Player>,
        ),
    >,
    mooks: &Query<
        (
            Entity,
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<Player>,
            Without<crate::doodads::Cage>,
        ),
    >,
    cages: &Query<
        (Entity, &crate::doodads::Cage, &Transform),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<Player>,
        ),
    >,
) {
    for (te, mut mt, mut ttf) in matilda_targets.iter_mut() {
        if !bros.plays(mt.owner, 29) {
            commands.entity(te).try_despawn();
            continue;
        }
        if let Ok((_, mook, extra, mtf)) = mooks.get(mt.victim) {
            if !mook.alive {
                commands.entity(te).try_despawn();
                continue;
            }
            let mfeet = mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            ttf.translation.x = mfeet.x;
            ttf.translation.y = mfeet.y + 8.0;
            mt.delay -= dt;
            if mt.delay <= 0.0 {
                let hit_pos = mfeet + Vec2::new(0.0, 8.0);
                spawn_strike(
                    commands,
                    "matilda_shot",
                    hit_pos,
                    Vec2::splat(6.0),
                    MATILDA_UNIT_DAMAGE,
                    1,
                    Vec2::new(MATILDA_FORCE_X * mt.dir, MATILDA_FORCE_Y),
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::WhitePop {
                        pos: hit_pos + Vec2::new(0.0, 2.0),
                    },
                );
                fb.emit_voice(mt.owner, Sfx::Sniper);
                mt.shots_left = mt.shots_left.saturating_sub(1);
                let cur_hp = extra.map(|e| e.hp).unwrap_or(1);
                if cur_hp > MATILDA_UNIT_DAMAGE && mt.shots_left > 0 {
                    mt.delay = MATILDA_FOLLOWUP_MIN
                        + next_unit(matilda_rng) * (MATILDA_FOLLOWUP_MAX - MATILDA_FOLLOWUP_MIN);
                } else {
                    commands.entity(te).try_despawn();
                }
            }
        } else if let Ok((_, cage, ctf)) = cages.get(mt.victim) {
            if cage.broken {
                commands.entity(te).try_despawn();
                continue;
            }
            let cpos = ctf.translation.truncate();
            ttf.translation.x = cpos.x;
            ttf.translation.y = cpos.y;
            mt.delay -= dt;
            if mt.delay <= 0.0 {
                spawn_strike(
                    commands,
                    "matilda_obj",
                    cpos,
                    Vec2::splat(8.0),
                    MATILDA_OBJECT_DAMAGE,
                    1,
                    Vec2::ZERO,
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::WhitePop {
                        pos: cpos + Vec2::new(0.0, 2.0),
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::BarrelSparks {
                        pos: cpos + Vec2::new(0.0, 2.0),
                    },
                );
                fb.emit_voice(mt.owner, Sfx::Sniper);
                commands.entity(te).try_despawn();
            }
        } else {
            commands.entity(te).try_despawn();
        }
    }
}
