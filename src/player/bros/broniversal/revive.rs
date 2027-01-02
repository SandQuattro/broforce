//! Broniversal Soldier (`id = 20`) `ReviveBlast` expanding blue rings, serum
//! proximity corpse revives, and `RevivedAlly` zombie companions
//! (`ReviveBlast.cs:1-78`, `BroniversalSoldier.cs:96-104, 466-532`).

use std::sync::atomic::{AtomicU32, Ordering};

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopRoster, PlayerSlot, slot_of};
use crate::doodads::{DoodadSprites, EnemyBullet, MookCorpse, revive_corpse};
use crate::parallax::TILE;
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, Z_VFX, emit_vfx};

use super::super::super::movement::{apply_ground_friction, frame_rect};
use super::super::super::weapons::spawn_primary_shot;
use super::super::super::{
    BroEntityEnv, GRAVITY, GUN_ANIM_STEP, MAX_DT, Player, PlayerLife, SPRITE_OFFSET_Y, TERRAIN_HALF,
};
use super::{ReviveBlast, RevivedAlly, RevivedAllyGun, next_unit};

const SERUM_REVIVE_RANGE: f32 = 15.0;

const REVIVE_BLAST_START_RANGE: f32 = 20.0;
const REVIVE_BLAST_GROW_RATE: f32 = 170.0;
const REVIVE_BLAST_LIFE: f32 = 0.36;
const REVIVE_BLAST_TICK: f32 = 0.0334;
const REVIVE_BLAST_PAUSE: f32 = 0.15;
const REVIVE_BLAST_FRAME_PX: f32 = 128.0;

const ALLY_RUN_SPEED: f32 = 90.0;
const ALLY_JUMP_VY: f32 = 240.0;
const ALLY_FIRE_DELAY: f32 = 0.35;
const ALLY_BULLET_SPEED: f32 = 350.0;

static BLAST_Z_SEQ: AtomicU32 = AtomicU32::new(0);

pub(super) fn spawn_revive_blast(commands: &mut Commands, owner: PlayerSlot, origin: Vec2) {
    let seq = BLAST_Z_SEQ.fetch_add(1, Ordering::Relaxed) % 500;
    commands.spawn((
        owner,
        ReviveBlast {
            origin,
            range: REVIVE_BLAST_START_RANGE,
            life: REVIVE_BLAST_LIFE,
            tick: 0.0,
            life_start: REVIVE_BLAST_LIFE,
            pause: 0.0,
            revive_count: 0,
            initial_try_done: false,
        },
        Sprite {
            rect: Some(Rect::new(
                0.0,
                0.0,
                REVIVE_BLAST_FRAME_PX,
                REVIVE_BLAST_FRAME_PX,
            )),
            custom_size: Some(Vec2::splat(REVIVE_BLAST_FRAME_PX)),
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_VFX + 1.2 + (seq as f32) * 1e-4),
    ));
}

struct ReviveCtx<'a, 'w, 's, 'f> {
    commands: &'a mut Commands<'w, 's>,
    doodad_sprites: Option<&'a DoodadSprites>,
    corpses: &'a [(Entity, Vec2)],
    already_revived: &'a mut Vec<Entity>,
    dead_bros: &'a [(Entity, u8, Vec2)],
    revived_bros: &'a mut Vec<(Entity, u8)>,
    owner: PlayerSlot,
    hero_facing: f32,
    seed: &'a mut u32,
    sfx: &'a mut Option<ResMut<'f, Messages<Sfx>>>,
    vfx: &'a mut Option<ResMut<'f, Messages<VfxEvent>>>,
}

fn try_revive_one(rctx: &mut ReviveCtx, origin: Vec2, range: f32, revive_bros: bool) -> bool {
    // `ReviveBlast.cs:70` (`reviveBros: true`): revive a fallen co-op teammate
    // inside the blast ring before Mook corpses (`Map.ReviveDeadUnits`).
    if revive_bros {
        let mut best_bro: Option<(f32, Entity, u8, Vec2)> = None;
        for &(be, slot, b_feet) in rctx.dead_bros {
            if rctx.revived_bros.iter().any(|&(e, _)| e == be) {
                continue;
            }
            let b_center = b_feet + Vec2::new(0.0, 6.0);
            let dist = b_center.distance(origin).min(b_feet.distance(origin));
            if dist <= range && best_bro.is_none_or(|(b, ..)| dist < b) {
                best_bro = Some((dist, be, slot, b_feet));
            }
        }
        if let Some((_, be, slot, b_feet)) = best_bro {
            rctx.revived_bros.push((be, slot));
            emit_sfx(rctx.sfx, Sfx::Rescue);
            emit_vfx(
                rctx.vfx,
                VfxEvent::ElectricSparks {
                    pos: b_feet + Vec2::new(0.0, 10.0),
                },
            );
            emit_vfx(
                rctx.vfx,
                VfxEvent::WhitePop {
                    pos: b_feet + Vec2::new(0.0, 10.0),
                },
            );
            return true;
        }
    }
    let mut best: Option<(f32, Entity, Vec2)> = None;
    for &(ce, c_feet) in rctx.corpses {
        if rctx.already_revived.contains(&ce) {
            continue;
        }
        let c_center = c_feet + Vec2::new(0.0, 6.0);
        let dist = c_center.distance(origin).min(c_feet.distance(origin));
        if dist <= range && best.is_none_or(|(b, _, _)| dist < b) {
            best = Some((dist, ce, c_feet));
        }
    }
    let Some((_, ce, c_feet)) = best else {
        return false;
    };
    rctx.already_revived.push(ce);
    *rctx.seed = rctx
        .seed
        .wrapping_mul(1_664_525)
        .wrapping_add(1_013_904_223);
    let ally = revive_corpse(
        rctx.commands,
        rctx.doodad_sprites,
        ce,
        c_feet,
        rctx.hero_facing,
        *rctx.seed,
    );
    rctx.commands.entity(ally).insert(rctx.owner);
    emit_sfx(rctx.sfx, Sfx::Rescue);
    emit_vfx(
        rctx.vfx,
        VfxEvent::ElectricSparks {
            pos: c_feet + Vec2::new(0.0, 10.0),
        },
    );
    emit_vfx(
        rctx.vfx,
        VfxEvent::WhitePop {
            pos: c_feet + Vec2::new(0.0, 10.0),
        },
    );
    true
}

/// Steps Broniversal Soldier's `ReviveBlast` expanding blue rings, serum
/// proximity corpse revives, and `RevivedAlly` zombie companions
/// (`ReviveBlast.cs:1-78`, `BroniversalSoldier.cs:96-104, 466-532`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_revived_allies(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut roster: Option<ResMut<CoopRoster>>,
    mut env: BroEntityEnv,
    mut rng: Local<u32>,
    mut player_q: Query<
        (
            Entity,
            Option<&PlayerSlot>,
            &mut Player,
            &Transform,
            Option<&mut PlayerLife>,
            Option<&mut Visibility>,
        ),
        (
            Without<ReviveBlast>,
            Without<RevivedAlly>,
            Without<RevivedAllyGun>,
            Without<MookCorpse>,
            Without<EnemyBullet>,
        ),
    >,
    mut blasts: Query<
        (Entity, &mut ReviveBlast, &mut Sprite, Option<&PlayerSlot>),
        (
            Without<Player>,
            Without<RevivedAlly>,
            Without<RevivedAllyGun>,
            Without<MookCorpse>,
            Without<EnemyBullet>,
        ),
    >,
    mut allies: Query<
        (
            Entity,
            &mut RevivedAlly,
            &mut Transform,
            &mut Sprite,
            Option<&PlayerSlot>,
        ),
        (
            Without<Player>,
            Without<ReviveBlast>,
            Without<RevivedAllyGun>,
            Without<MookCorpse>,
            Without<EnemyBullet>,
        ),
    >,
    mut ally_guns: Query<
        (&mut Sprite, &mut Transform),
        (
            With<RevivedAllyGun>,
            Without<Player>,
            Without<ReviveBlast>,
            Without<RevivedAlly>,
            Without<MookCorpse>,
            Without<EnemyBullet>,
        ),
    >,
    corpses: Query<
        (Entity, &MookCorpse, &Transform),
        (
            Without<Player>,
            Without<ReviveBlast>,
            Without<RevivedAlly>,
            Without<RevivedAllyGun>,
            Without<EnemyBullet>,
        ),
    >,
    enemy_bullets: Query<
        (Entity, &Transform),
        (
            With<EnemyBullet>,
            Without<Player>,
            Without<ReviveBlast>,
            Without<RevivedAlly>,
            Without<RevivedAllyGun>,
            Without<MookCorpse>,
        ),
    >,
) {
    if *rng == 0 {
        *rng = 0x20A1_1E50;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world_w = grid.world_size().x;
    let mut already_revived: Vec<Entity> = Vec::new();
    let mut consumed_bullets: Vec<Entity> = Vec::new();

    env.for_each_player(|env| {
        let me = env.slot();
        if !env.plays(20) {
            for (blast, .., owner) in &blasts {
                if slot_of(owner) == me {
                    commands.entity(blast).try_despawn();
                }
            }
            for (ally, .., owner) in &allies {
                if slot_of(owner) == me {
                    commands.entity(ally).try_despawn();
                }
            }
            return;
        }
        if env.paused() {
            return;
        }
        let Some((hero_feet, hero_facing, hero_alive)) = player_q
            .iter()
            .find(|(_, slot, ..)| slot_of(*slot) == me)
            .map(|(_, _, hero, hero_tf, hero_life, _)| {
                (
                    hero_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
                    hero.facing,
                    hero_life.is_none_or(|l| !l.dead),
                )
            })
        else {
            return;
        };

        let (pending_serum_revive, firing_inputs) = if let Some(b) = env.fb.buffs.as_deref_mut() {
            (
                b.broniversal.pending_serum_revive.take(),
                b.broniversal.firing_inputs.clone(),
            )
        } else {
            (None, Vec::new())
        };

        let revivable_corpses: Vec<(Entity, Vec2)> = corpses
            .iter()
            .filter(|(_, c, _)| c.vel.x.abs() < 100.0)
            .map(|(ce, c, ctf)| (ce, c.feet(ctf)))
            .collect();
        let dead_bros: Vec<(Entity, u8, Vec2)> = player_q
            .iter()
            .filter_map(|(pe, ps, _, ptf, life, _)| {
                let slot = slot_of(ps);
                let feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                (slot != me && life.is_some_and(|l| l.dead) && feet.y >= -TILE * 3.0)
                    .then_some((pe, slot.0, feet))
            })
            .collect();
        let mut revived_bros: Vec<(Entity, u8)> = Vec::new();

        {
            let mut rctx = ReviveCtx {
                commands: &mut commands,
                doodad_sprites: doodad_sprites.as_deref(),
                corpses: &revivable_corpses,
                already_revived: &mut already_revived,
                dead_bros: &dead_bros,
                revived_bros: &mut revived_bros,
                owner: me,
                hero_facing,
                seed: &mut rng,
                sfx: &mut env.fb.sfx,
                vfx: &mut env.fb.vfx,
            };

            // --- 1. Step `ReviveBlast` expanding blue rings (`ReviveBlast.cs:34-76`) ---
            for (entity, mut blast, mut sprite, owner) in &mut blasts {
                if slot_of(owner) != me {
                    continue;
                }
                if let Some(vs) = env.vfx_sprites.as_deref()
                    && sprite.image == Handle::default()
                {
                    sprite.image = vs.revive_blast.clone();
                }

                if !blast.initial_try_done {
                    blast.initial_try_done = true;
                    if try_revive_one(&mut rctx, blast.origin, blast.range + 4.0, true) {
                        blast.pause = REVIVE_BLAST_PAUSE;
                        blast.tick = REVIVE_BLAST_TICK;
                        blast.revive_count += 1;
                    }
                }

                if blast.pause > 0.0 {
                    blast.pause = (blast.pause - dt).max(0.0);
                    continue;
                }

                blast.life -= dt;
                if blast.life <= 0.0 {
                    try_revive_one(&mut rctx, blast.origin, blast.range + 4.0, true);
                    rctx.commands.entity(entity).try_despawn();
                    continue;
                }

                let frac = (blast.life / blast.life_start.max(1e-4)).clamp(0.0, 1.0);
                blast.range += REVIVE_BLAST_GROW_RATE * (0.1 + frac * 0.9) * dt;
                let frame_idx =
                    ((blast.range - REVIVE_BLAST_START_RANGE) * 0.5).clamp(0.0, 15.0) as usize;
                sprite.rect = Some(Rect::new(
                    frame_idx as f32 * REVIVE_BLAST_FRAME_PX,
                    0.0,
                    (frame_idx + 1) as f32 * REVIVE_BLAST_FRAME_PX,
                    REVIVE_BLAST_FRAME_PX,
                ));

                blast.tick += dt;
                if blast.tick >= REVIVE_BLAST_TICK {
                    blast.tick -= REVIVE_BLAST_TICK;
                    if try_revive_one(&mut rctx, blast.origin, blast.range + 4.0, true) {
                        blast.pause = REVIVE_BLAST_PAUSE;
                        blast.tick = REVIVE_BLAST_TICK;
                        blast.revive_count += 1;
                    }
                }
            }

            // --- 2. Serum `0.1 s` proximity corpse revive within `15 px` (`BroniversalSoldier.cs:96-104`, `reviveBros: false`) ---
            if let Some(serum_pos) = pending_serum_revive {
                try_revive_one(&mut rctx, serum_pos, SERUM_REVIVE_RANGE, false);
            }
        }

        // Apply in-place co-op teammate revivals triggered by `ReviveBlast` (`reviveBros: true`).
        for (be, slot) in revived_bros {
            if let Ok((_, _, mut player, _, mut life, mut vis)) = player_q.get_mut(be) {
                if let Some(l) = life.as_deref_mut() {
                    l.dead = false;
                    l.timer = 0.0;
                    l.hit_applied = false;
                    l.invuln = l.invuln.max(1.0);
                }
                player.vel.y = 120.0;
                player.grounded = false;
                if let Some(v) = vis.as_deref_mut() {
                    *v = Visibility::Inherited;
                }
            }
            if let Some(r) = roster.as_deref_mut() {
                r.mark_alive(slot);
            }
        }

        // --- 3. Step `RevivedAlly` zombie companions (`BroniversalSoldier.cs:466-532`) ---
        let input = env.input();
        let bullet_img = doodad_sprites
            .as_deref()
            .map(|d| d.bullet.clone())
            .or_else(|| env.sprites().and_then(|s| s.projectile.clone()));

        for (entity, mut ally, mut tf, mut sprite, owner) in &mut allies {
            if slot_of(owner) != me {
                continue;
            }
            let mut pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);

            // Enemy bullet collision.
            let hit_center = pos + Vec2::new(0.0, 10.0);
            for (be, btf) in &enemy_bullets {
                if consumed_bullets.contains(&be) {
                    continue;
                }
                if btf.translation.truncate().distance(hit_center) <= 10.0 {
                    consumed_bullets.push(be);
                    commands.entity(be).try_despawn();
                    ally.life -= 1;
                    break;
                }
            }
            if ally.life <= 0 || pos.y < -64.0 {
                emit_sfx(&mut env.fb.sfx, Sfx::MookDeath);
                emit_vfx(
                    &mut env.fb.vfx,
                    VfxEvent::BloodBurst {
                        pos: hit_center,
                        count: 8,
                        big: false,
                    },
                );
                commands.entity(entity).try_despawn();
                continue;
            }

            // `BroniversalSoldier.CopyInput` (`BroniversalSoldier.cs:466-532`).
            ally.copy_delay = (ally.copy_delay - dt).max(0.0);
            let mut left = hero_alive && input.move_x < -0.1;
            let mut right = hero_alive && input.move_x > 0.1;
            let jump = hero_alive && input.jump_just_pressed;
            let ally_fire = if hero_alive {
                firing_inputs
                    .get(ally.timer_offset)
                    .copied()
                    .unwrap_or(false)
            } else {
                false
            };

            if ally_fire {
                if hero_facing < 0.0 && ally.facing > 0.0 {
                    left = true;
                    ally.copy_delay = 0.25;
                }
                if hero_facing > 0.0 && ally.facing < 0.0 {
                    right = true;
                    ally.copy_delay = 0.25;
                }
            }

            if ally.copy_delay <= 0.0 && hero_alive && !left && !right && !ally_fire {
                let target_x = hero_feet.x + hero_facing * ally.offset_x;
                let deadband = ALLY_RUN_SPEED * 0.2;
                if pos.x < target_x - deadband {
                    right = true;
                } else if pos.x > target_x + deadband {
                    left = true;
                }
            }

            if left && !right {
                ally.facing = -1.0;
                ally.vel.x = -ALLY_RUN_SPEED;
            } else if right && !left {
                ally.facing = 1.0;
                ally.vel.x = ALLY_RUN_SPEED;
            } else if ally.grounded {
                ally.vel.x = apply_ground_friction(ally.vel.x, dt);
            }

            if jump && ally.grounded {
                ally.vel.y = ALLY_JUMP_VY;
                ally.grounded = false;
            }

            ally.vel.y = (ally.vel.y - GRAVITY * dt).max(-400.0);
            let (moved, hit_x, hit_y) = move_and_collide(&grid, pos, TERRAIN_HALF, ally.vel * dt);
            pos = moved;
            if hit_x {
                ally.vel.x = 0.0;
            }
            if hit_y {
                ally.vel.y = 0.0;
            }
            pos.x = pos.x.clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);
            ally.grounded = standing_on_solid(&grid, pos, TERRAIN_HALF.x);

            // Gun recoil decay & delayed firing.
            if ally.gun_frame > 0 {
                ally.gun_counter += dt;
                while ally.gun_counter > GUN_ANIM_STEP && ally.gun_frame > 0 {
                    ally.gun_counter -= GUN_ANIM_STEP;
                    ally.gun_frame -= 1;
                }
            }
            ally.fire_delay = (ally.fire_delay - dt).max(0.0);
            if ally_fire && ally.fire_delay <= 0.0 {
                ally.fire_delay = ALLY_FIRE_DELAY;
                ally.gun_frame = 3;
                ally.gun_counter = 0.0;
                let dir = ally.facing;
                let muzzle = pos + Vec2::new(dir * 12.0, 8.5);
                let vy = (next_unit(&mut ally.rng) * 2.0 - 1.0) * 10.0;
                let mut bdef = bro_defs::BROS[20].projectile;
                bdef.class = "BulletMook";
                bdef.damage = 1;
                bdef.life = 0.45;
                spawn_primary_shot(
                    &mut commands,
                    muzzle,
                    Vec2::new(dir * ALLY_BULLET_SPEED, vy),
                    bdef,
                    1,
                    bullet_img.clone(),
                    Color::srgb(0.75, 1.0, 0.8),
                    dir < 0.0,
                );
                emit_sfx(&mut env.fb.sfx, Sfx::Rifle);
                emit_vfx(
                    &mut env.fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: muzzle,
                        facing: dir,
                    },
                );
            }

            // Body & child gun visuals.
            tf.translation.x = pos.x;
            tf.translation.y = pos.y + SPRITE_OFFSET_Y;
            sprite.flip_x = ally.facing < 0.0;
            let (body_col, body_row) = if !ally.grounded {
                (if ally.vel.y >= 0.0 { 1 } else { 5 }, 2)
            } else if ally.vel.x.abs() > 5.0 {
                ally.run_time += dt;
                (((ally.run_time / 0.025) as usize) % 8, 1)
            } else {
                (0, 0)
            };
            sprite.rect = Some(frame_rect(body_col, body_row));

            if let Some(gun_e) = ally.gun_entity
                && let Ok((mut gsp, mut gtf)) = ally_guns.get_mut(gun_e)
            {
                gsp.flip_x = ally.facing < 0.0;
                gtf.translation.x = 0.0;
                gtf.translation.y = 0.0;
                let (gc, gr) = if ally.gun_frame > 0 {
                    (ally.gun_frame.clamp(0, 3) as usize, 0)
                } else if ally.grounded && ally.vel.x.abs() > 5.0 {
                    (body_col, 1)
                } else {
                    (0, 0)
                };
                gsp.rect = Some(frame_rect(gc, gr));
            }
        }
    });
}
