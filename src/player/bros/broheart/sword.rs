use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{PlayerSlot, slot_of};
use crate::doodads::{EnemyBullet, Mook};
use crate::parallax::TILE;
use crate::player::bros::strikes::strike_for;
use crate::player::bros::{punch, spawn_strike};
use crate::player::{
    BroEntityEnv, Bullet, Flee, MAX_DT, Player, PlayerLife, SPRITE_OFFSET_Y, Z_BULLET, emit_panic,
};
use crate::terrain::{
    TerrainGrid, collides_solid_centered, move_and_collide, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::BroveheartSword;

const FREEDOM_TICK_RATE: f32 = 0.0667;
const FREEDOM_RADIUS_MAX: f32 = 96.0;
const FREEDOM_RADIUS_MIN: f32 = 32.0;
const FREEDOM_RADIUS_STEP: f32 = 4.0;
const FREEDOM_PANIC_TIME: f32 = 1.0;

const SWORD_PROJ_DAMAGE: i32 = 4;
const SWORD_PROJ_SIZE: f32 = 12.0;
const SWORD_GRAVITY: f32 = 600.0;
const SWORD_BOUNCE_X: f32 = 0.33;
const SWORD_BOUNCE_Y: f32 = 0.40;
const SWORD_FRICTION: f32 = 0.30;
const SWORD_HEIGHT_OFF_GROUND: f32 = 5.0;
const SWORD_TIP_LEN: f32 = 11.0;
const SWORD_HIT_DELAY: f32 = 0.034;
const SWORD_DEFLECT_RADIUS: f32 = 16.0;

fn tip_position(pos: Vec2, rotation: f32, dir: f32) -> Vec2 {
    pos + Vec2::new(rotation.cos(), rotation.sin()) * (SWORD_TIP_LEN * dir)
}

fn check_tip_stuck(grid: &TerrainGrid, pos: Vec2, rotation: f32, dir: f32) -> bool {
    let tip = tip_position(pos, rotation, dir);
    collides_solid_centered(grid, tip, Vec2::splat(1.0))
}

fn stick_sword(sword: &mut BroveheartSword, sfx: &mut Option<ResMut<Messages<Sfx>>>) {
    sword.stuck = true;
    sword.vel = Vec2::ZERO;
    sword.angular_vel = 0.0;
    sword.oscillate_amount = 1.0;
    sword.oscillate_counter = 0.0;
    emit_sfx(sfx, Sfx::TileBreakStone);
}

/// Steps all thrown [`BroveheartSword`] entities (3-substep flight, 1800 deg/s
/// spin, gravity after 0.31 s, wall bounce `(-0.2*vx, 200)`, 11 px tip stick,
/// 0.034 s hit passes, 16 px bullet deflection, pickup recovery) and ticks
/// Broheart's 6.7 s FREEDOM panic aura (`BroveHeart.cs:401-456`,
/// `BroveheartSword.cs:81-392`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_broveheart_sword(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut env: BroEntityEnv,
    player_q: Query<
        (&Transform, Option<&PlayerLife>, Option<&PlayerSlot>),
        (
            With<Player>,
            Without<BroveheartSword>,
            Without<Mook>,
            Without<EnemyBullet>,
        ),
    >,
    mut swords: Query<
        (
            Entity,
            &mut BroveheartSword,
            &mut Transform,
            Option<&PlayerSlot>,
        ),
        (Without<Player>, Without<Mook>, Without<EnemyBullet>),
    >,
    enemy_bullets: Query<
        (Entity, &EnemyBullet, &Transform),
        (Without<Player>, Without<BroveheartSword>, Without<Mook>),
    >,
) {
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    // Collect enemy bullets for 16 px sword deflection (`BroveheartSword.cs:117-131`).
    let mut live_enemy_bullets: Vec<(Entity, Vec2, Vec2)> = enemy_bullets
        .iter()
        .map(|(e, eb, tf)| (e, tf.translation.truncate(), eb.vel))
        .collect();

    env.for_each_player(|env| {
        let me = env.slot();
        if !env.plays(28) {
            for (sword, .., owner) in &swords {
                if slot_of(owner) == me {
                    commands.entity(sword).try_despawn();
                }
            }
            return;
        }
        if env.paused() {
            return;
        }

        let player_feet = (player_q.iter())
            .find(|(_, life, slot)| slot_of(*slot) == me && !life.is_some_and(|l| l.dead))
            .map(|(tf, ..)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y));

        // --- FREEDOM 6.7 s panic aura (`BroveHeart.cs:401-456`) ---
        if let Some(pfeet) = player_feet {
            let mut panic_radius: Option<f32> = None;
            let mut play_end_cry = false;
            if let Some(b) = env.fb.buffs.as_deref_mut()
                && b.broheart.freedom_time > 0.0
            {
                let bh = &mut b.broheart;
                let prev = bh.freedom_time;
                bh.freedom_time = (bh.freedom_time - dt).max(0.0);
                if bh.freedom_time < 1.7 && prev >= 1.7 {
                    play_end_cry = true;
                }
                bh.aura_tick -= dt;
                if bh.aura_tick < 0.0 {
                    bh.aura_tick = FREEDOM_TICK_RATE;
                    panic_radius = Some(bh.aura_radius);
                    if bh.freedom_time > 2.0 {
                        bh.aura_radius =
                            (bh.aura_radius + FREEDOM_RADIUS_STEP).min(FREEDOM_RADIUS_MAX);
                    } else if bh.aura_radius > FREEDOM_RADIUS_MIN {
                        bh.aura_radius =
                            (bh.aura_radius - FREEDOM_RADIUS_STEP).max(FREEDOM_RADIUS_MIN);
                    }
                }
            }
            if play_end_cry {
                emit_sfx(&mut env.fb.sfx, Sfx::SwordSlash);
            }
            if let Some(radius) = panic_radius {
                if let Some(sh) = env.fb.shake.as_deref_mut() {
                    sh.add(0.15);
                }
                emit_panic(
                    &mut env.fb.panics,
                    pfeet,
                    Vec2::splat(radius),
                    Flee::Away,
                    (FREEDOM_PANIC_TIME, false),
                );
            }
        }

        let deflect_img = env
            .sprites()
            .and_then(|s| s.projectile.clone())
            .unwrap_or_default();

        let mut returned_sword = false;
        for (entity, mut sword, mut tf, owner) in &mut swords {
            if slot_of(owner) != me {
                continue;
            }
            let mut pos = tf.translation.truncate();

            if !sword.landed && !sword.stuck {
                let sub_t = (dt / 3.0).clamp(0.0, MAX_DT);
                for _ in 0..3 {
                    pos += sword.vel * sub_t;
                    if sword.dropping {
                        sword.vel.y -= SWORD_GRAVITY * sub_t;
                    }
                    sword.rotation += sword.spin_speed * sub_t;
                    sword.drop_delay -= sub_t;
                    if sword.drop_delay < 0.0 && !sword.dropping {
                        sword.dropping = true;
                    }

                    // One hit pass per 0.034 s while flying (`BroveheartSword.cs:328-341`).
                    if sword.hit_tick > 0.0 {
                        sword.hit_tick = (sword.hit_tick - sub_t).max(0.0);
                    } else if !sword.dropping {
                        let strike = spawn_strike(
                            &mut commands,
                            "broheart_sword_proj",
                            pos,
                            Vec2::new(SWORD_PROJ_SIZE, SWORD_PROJ_SIZE * 1.3),
                            SWORD_PROJ_DAMAGE,
                            8,
                            sword.vel,
                        );
                        strike_for(&mut commands, me, strike);
                        sword.hit_tick = SWORD_HIT_DELAY;
                    }

                    // Wall bounce `(-0.2*vx, 200)` (`BroveheartSword.cs:166-195, 281-287`).
                    if sword.vel.x.abs() > 0.01 {
                        let hdir = sword.vel.x.signum();
                        let ray_len = 9.0 + SWORD_HEIGHT_OFF_GROUND;
                        let hit_wall = [-4.0_f32, 4.0].into_iter().any(|dy| {
                            let from = Vec2::new(pos.x - hdir * 4.0, pos.y + dy);
                            let to = Vec2::new(from.x + hdir * ray_len, pos.y + dy);
                            sweep_hit_solid_cell(&grid, from, to, Vec2::splat(1.0)).is_some()
                        });
                        if hit_wall {
                            emit_vfx(
                                &mut env.fb.vfx,
                                VfxEvent::TileChip {
                                    pos,
                                    wood: false,
                                    count: 4,
                                },
                            );
                            emit_sfx(&mut env.fb.sfx, Sfx::TileBreakStone);
                            if check_tip_stuck(&grid, pos, sword.rotation, sword.dir) {
                                stick_sword(&mut sword, &mut env.fb.sfx);
                                break;
                            }
                            let vx = sword.vel.x;
                            sword.landed = true;
                            sword.angular_vel = vx.signum() * 270.0_f32.to_radians();
                            sword.vel = Vec2::new(-0.2 * vx, 200.0);
                            break;
                        }
                    }

                    // Floor hit while dropping (`BroveheartSword.cs:196-209`).
                    if sword.dropping && sword.vel.y < 0.0 {
                        let probe_len = 3.0 + SWORD_HEIGHT_OFF_GROUND - sword.vel.y * sub_t;
                        if let Some((_tx, ty, _)) = sweep_hit_solid_cell(
                            &grid,
                            pos + Vec2::new(0.0, 6.0),
                            pos + Vec2::new(0.0, 6.0 - probe_len),
                            Vec2::new(2.0, 1.0),
                        ) {
                            if check_tip_stuck(&grid, pos, sword.rotation, sword.dir) {
                                stick_sword(&mut sword, &mut env.fb.sfx);
                                break;
                            }
                            let floor_y = ty as f32 * TILE + TILE * 0.5;
                            pos.y = floor_y + SWORD_HEIGHT_OFF_GROUND;
                            let vx = sword.vel.x;
                            sword.landed = true;
                            sword.angular_vel = vx.signum() * 180.0_f32.to_radians();
                            sword.vel = Vec2::new(vx * 0.1, 150.0);
                            emit_sfx(&mut env.fb.sfx, Sfx::TileBreakStone);
                            break;
                        }
                    }

                    // Floor/wall tip stick when the 11 px tip enters solid ground.
                    if check_tip_stuck(&grid, pos, sword.rotation, sword.dir) {
                        stick_sword(&mut sword, &mut env.fb.sfx);
                        break;
                    }
                }
            } else if sword.stuck {
                // Oscillate hilt wobble (`BroveheartSword.cs:136-147`) and check unstuck (`:250-260`).
                if sword.oscillate_amount > 0.0 {
                    sword.oscillate_amount = (sword.oscillate_amount - dt * 0.5).max(0.0);
                    sword.oscillate_counter += dt * 40.0;
                    let deg = sword.oscillate_counter.cos() * 270.0 * sword.oscillate_amount * dt;
                    sword.rotation += deg.to_radians();
                }
                if !check_tip_stuck(&grid, pos, sword.rotation, sword.dir) {
                    sword.stuck = false;
                    sword.landed = true;
                    sword.dropping = true;
                }
            } else if sword.landed {
                // Physics-controlled bouncing/settling on terrain (`BroveheartSword.cs:262-298`).
                sword.vel.y = (sword.vel.y - SWORD_GRAVITY * dt).max(-400.0);
                let feet = pos - Vec2::new(0.0, SWORD_HEIGHT_OFF_GROUND);
                let (moved, hit_x, hit_y) = move_and_collide(
                    &grid,
                    feet,
                    Vec2::new(5.0, SWORD_HEIGHT_OFF_GROUND),
                    sword.vel * dt,
                );
                pos = moved + Vec2::new(0.0, SWORD_HEIGHT_OFF_GROUND);
                if hit_x {
                    sword.vel.x = -sword.vel.x * SWORD_BOUNCE_X;
                }
                if hit_y {
                    if sword.vel.y < -35.0 {
                        sword.vel.y = -sword.vel.y * SWORD_BOUNCE_Y;
                        sword.vel.x *= 1.0 - SWORD_FRICTION;
                        sword.angular_vel *= 0.5;
                        emit_sfx(&mut env.fb.sfx, Sfx::TileBreakStone);
                    } else {
                        sword.vel.y = 0.0;
                        sword.vel.x *= (1.0 - 8.0 * dt).max(0.0);
                        sword.angular_vel = 0.0;
                    }
                }
                sword.rotation += sword.angular_vel * dt;
            }

            // Deflect enemy bullets within 16 px (`BroveheartSword.cs:117-131`).
            let deflect_center = pos + Vec2::new(0.0, 6.0);
            let mut idx = 0;
            while idx < live_enemy_bullets.len() {
                let (be, bpos, bvel) = live_enemy_bullets[idx];
                if bpos.distance(deflect_center) <= SWORD_DEFLECT_RADIUS {
                    live_enemy_bullets.swap_remove(idx);
                    commands.entity(be).try_despawn();
                    let rvel = if sword.vel.x.abs() > 40.0 {
                        Vec2::new(sword.vel.x * 1.3, 0.0)
                    } else {
                        -bvel.normalize_or_zero() * 320.0
                    };
                    let rdef = bro_defs::ProjectileDef {
                        class: "BulletRambro",
                        sprite: None,
                        frame_w: 16.0,
                        frame_h: 16.0,
                        frames: 1,
                        draw_w: 16.0,
                        draw_h: 16.0,
                        damage: 8,
                        life: 0.8,
                        size: 8.0,
                        affect_scenery: true,
                        wide: false,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 1,
                    };
                    commands.spawn((
                        Bullet {
                            vel: rvel,
                            life: rdef.life,
                            anim_time: 0.0,
                            def: rdef,
                            pierce_left: 2,
                            hit_cooldown: 0.0,
                        },
                        Sprite {
                            image: deflect_img.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(16.0)),
                            flip_x: rvel.x < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(bpos.x, bpos.y, Z_BULLET),
                    ));
                    emit_sfx(&mut env.fb.sfx, Sfx::SwordSlash);
                    emit_vfx(&mut env.fb.vfx, VfxEvent::WhitePop { pos: bpos });
                } else {
                    idx += 1;
                }
            }

            // Pickup when landed or stuck: `|dx| < 9 && |dy| < 14` from `Y + 10`
            // (`BroveheartSword.cs:347-387`).
            if (sword.landed || sword.stuck)
                && let Some(pfeet) = player_feet
            {
                let dx = pfeet.x - pos.x;
                let dy = (pfeet.y + 10.0) - pos.y;
                if dx.abs() < 9.0 && dy.abs() < 14.0 {
                    returned_sword = true;
                    emit_sfx(&mut env.fb.sfx, Sfx::Rescue);
                    emit_vfx(&mut env.fb.vfx, VfxEvent::WhitePop { pos });
                    commands.entity(entity).try_despawn();
                    continue;
                }
            }

            // Safety cleanup only if fallen into a bottomless chasm.
            if pos.y < -TILE * 8.0 {
                commands.entity(entity).try_despawn();
                continue;
            }

            tf.translation.x = pos.x;
            tf.translation.y = pos.y;
            tf.rotation = Quat::from_rotation_z(sword.rotation);
        }

        if returned_sword && let Some(b) = env.fb.buffs.as_deref_mut() {
            b.broheart.disarmed = false;
            punch::cancel_punch(b);
            if b.broheart.throwing_sword {
                b.broheart.throwing_sword = false;
                b.broheart.throw_frame = 0;
                b.broheart.throw_counter = 0.0;
            }
        }
    });
}
