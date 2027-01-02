//! Brodator stealth radar scan, shoulder cannon auto-targeting, reticles, and Mook forget/attract.

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{PlayerSlot, slot_of};
use crate::doodads::{EnemyBullet, Mook, MookExtra, PureEvil};
use crate::idle::Idle;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::player::{
    BroEntityEnv, Bullet, MAX_DT, Player, PlayerLife, SPRITE_OFFSET_Y, Z_BULLET, Z_PLAYER,
};
use crate::terrain::{TerrainGrid, sweep_hit_solid_cell};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    ATTRACT_RANGE_X, ATTRACT_RANGE_Y, BrodatorTargeting, BrodatorVisual, CANNON_BULLET_DAMAGE,
    CANNON_BULLET_LIFE, CANNON_BULLET_SPEED, CANNON_COOLDOWN, CANNON_LOCK_RATE, CANNON_SHAKE,
    CannonPhase, EXTRA_CANNON, EXTRA_RING, EXTRA_SYMBOLS, EXTRA_TARGET, LOS_SPHERE_RADIUS,
    PULSE_END_NO_TARGET, PULSE_END_WITH_TARGET, PULSE_MAX_RADIUS, PULSE_RATE, SHOULDER_OFFSET,
    TARGET_UNIT_Y_OFFSET,
};

#[derive(Clone, Copy)]
struct TargetCandidate {
    entity: Entity,
    feet: Vec2,
    aim: Vec2,
    is_unit: bool,
}

/// Drives Brodator's stealth radar scan, shoulder cannon auto-targeting,
/// `PredabroTarget` reticles, `Predabro Search Ring`, `PredabroSymbol` glyphs,
/// and Mook forget/attract triggers (`Predabro.cs:223-642`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_brodator_targeting(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut env: BroEntityEnv,
    mut set: ParamSet<(
        Query<(
            &mut Player,
            &Transform,
            Option<&PlayerLife>,
            Option<&PlayerSlot>,
        )>,
        Query<(
            Entity,
            &mut BrodatorTargeting,
            &mut Transform,
            &mut Sprite,
            Option<&PlayerSlot>,
        )>,
        Query<(
            Entity,
            &mut BrodatorVisual,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
            Option<&PlayerSlot>,
        )>,
        Query<(
            Entity,
            &mut Mook,
            Option<&mut MookExtra>,
            &Transform,
            &mut Idle,
        )>,
        Query<(Entity, &PureEvil, &Transform)>,
        Query<(Entity, &EnemyBullet, &Transform)>,
        Query<(Entity, &Bullet, &Transform, Option<&PlayerSlot>)>,
        Query<&Transform, With<ParallaxCamera>>,
    )>,
) {
    env.for_each_player(|env| {
        let me = env.slot();
        if !env.plays(26) {
            for (e, .., slot) in &set.p1() {
                if slot_of(slot) == me {
                    commands.entity(e).try_despawn();
                }
            }
            for (e, .., slot) in &set.p2() {
                if slot_of(slot) == me {
                    commands.entity(e).try_despawn();
                }
            }
            return;
        }
        if env.paused() {
            return;
        }

        let dt = time.delta_secs().clamp(0.0, MAX_DT);

        let hero_info = {
            let pq = set.p0();
            let mine = pq.iter().find(|(.., slot)| slot_of(*slot) == me);
            mine.map(|(p, tf, life, _)| {
                (
                    tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
                    p.facing,
                    p.wall_dir,
                    life.is_none_or(|l| !l.dead),
                )
            })
        };
        let Some((hero_feet, hero_facing, hero_wall_dir, hero_alive)) = hero_info else {
            return;
        };

        let (forget_pending, attract_pending, symbol_frame, start_scan, scanning_now) =
            if let Some(b) = env.fb.buffs.as_deref_mut() {
                let st = &mut b.brodator;
                (
                    std::mem::take(&mut st.forget_mooks_pending),
                    std::mem::take(&mut st.attract_mooks_pending),
                    st.spawn_symbol_pending.take(),
                    std::mem::take(&mut st.start_scan_pending),
                    st.scanning,
                )
            } else {
                (false, false, None, false, false)
            };

        // 1) `Map.ForgetPlayer` on entering stealth (`Predabro.cs:248`).
        if forget_pending {
            for (_, mut mook, mut extra, tf, _) in &mut set.p3() {
                if !mook.alive {
                    continue;
                }
                mook.fire_timer = mook.fire_timer.max(1.2);
                if let Some(ex) = extra.as_deref_mut() {
                    ex.attracted = false;
                    let seed = time.elapsed_secs() + tf.translation.x;
                    ex.mind.lose_sight(mook.facing, seed);
                }
            }
        }

        // 2) `Map.AttractMooks(X, Y, 200f, 100f)` on each self-destruct beep (`Predabro.cs:625`).
        if attract_pending {
            for (_, mut mook, mut extra, tf, mut idle) in &mut set.p3() {
                if !mook.alive {
                    continue;
                }
                let mfeet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                if (mfeet.x - hero_feet.x).abs() <= ATTRACT_RANGE_X
                    && (mfeet.y - hero_feet.y).abs() <= ATTRACT_RANGE_Y
                {
                    let dx = hero_feet.x - mfeet.x;
                    if dx.abs() > 2.0 {
                        mook.facing = dx.signum();
                    }
                    idle.walk_to(hero_feet.x);
                    if let Some(ex) = extra.as_deref_mut()
                        && !ex.attracted
                    {
                        ex.attracted = true;
                        ex.mind.attract(hero_feet, hero_feet.x + mfeet.x);
                        emit_sfx(&mut env.fb.sfx, Sfx::MookAlert);
                        emit_vfx(
                            &mut env.fb.vfx,
                            VfxEvent::AlertBubble {
                                pos: mfeet + Vec2::new(0.0, 28.0),
                            },
                        );
                    }
                }
            }
        }

        // 3) Spawn floating `PredabroSymbol` on beep (`PredabroSymbol.cs:10-28`).
        if let Some(sym_frame) = symbol_frame {
            let sym_img = env
                .sprites()
                .and_then(|s| s.extra.get(EXTRA_SYMBOLS))
                .cloned()
                .unwrap_or_default();
            let f = (sym_frame as usize).min(7);
            commands.spawn((
                BrodatorVisual::Symbol { lerp: 0.0 },
                me,
                Sprite {
                    image: sym_img,
                    rect: Some(Rect::new(f as f32 * 16.0, 0.0, (f + 1) as f32 * 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    ..default()
                },
                Transform::from_xyz(hero_feet.x, hero_feet.y + 28.0, Z_BULLET + 4.0),
                Visibility::Inherited,
            ));
        }

        // 4) Intercept enemy projectiles hit by `BulletPredabroShoulderCannon`.
        {
            let cannon_shots: Vec<(Entity, Vec2)> = set
                .p6()
                .iter()
                .filter(|(_, b, _, slot)| {
                    b.def.class == "BulletPredabroShoulderCannon" && slot_of(*slot) == me
                })
                .map(|(e, _, tf, _)| (e, tf.translation.truncate()))
                .collect();
            if !cannon_shots.is_empty() {
                let mut hit_pairs = Vec::new();
                for (eb_e, _, eb_tf) in &set.p5() {
                    let eb_pos = eb_tf.translation.truncate();
                    if let Some(&(cs_e, _)) = cannon_shots
                        .iter()
                        .find(|&&(_, cpos)| cpos.distance_squared(eb_pos) <= 14.0 * 14.0)
                    {
                        hit_pairs.push((cs_e, eb_e, eb_pos));
                    }
                }
                for (cs_e, eb_e, pos) in hit_pairs {
                    commands.entity(cs_e).try_despawn();
                    commands.entity(eb_e).try_despawn();
                    emit_vfx(&mut env.fb.vfx, VfxEvent::WhitePop { pos });
                    emit_vfx(&mut env.fb.vfx, VfxEvent::ElectricSparks { pos });
                }
            }
        }

        // 5) Snapshot living candidate targets (Mooks, PureEvil, EnemyBullets).
        let mut all_targets: Vec<TargetCandidate> = Vec::new();
        for (e, m, _, tf, _) in &set.p3() {
            if m.alive {
                let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                all_targets.push(TargetCandidate {
                    entity: e,
                    feet,
                    aim: feet + Vec2::new(0.0, TARGET_UNIT_Y_OFFSET),
                    is_unit: true,
                });
            }
        }
        for (e, ev, tf) in &set.p4() {
            if ev.alive {
                let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                all_targets.push(TargetCandidate {
                    entity: e,
                    feet,
                    aim: feet + Vec2::new(0.0, TARGET_UNIT_Y_OFFSET),
                    is_unit: true,
                });
            }
        }
        for (e, _, tf) in &set.p5() {
            let p = tf.translation.truncate();
            all_targets.push(TargetCandidate {
                entity: e,
                feet: p,
                aim: p,
                is_unit: false,
            });
        }

        // 6) Step `PredabroSymbol` and `PredabroTarget` visual entities (even when dead).
        {
            for (ve, mut vis_kind, mut tf, mut sprite, _, slot) in &mut set.p2() {
                if slot_of(slot) != me {
                    continue;
                }
                match &mut *vis_kind {
                    BrodatorVisual::Symbol { lerp } => {
                        *lerp += dt * 3.0;
                        tf.translation.y += dt * 70.0;
                        tf.scale += Vec3::splat(dt * 2.0);
                        sprite.color = Color::srgba(1.0, 1.0, 1.0, (1.0 - *lerp).clamp(0.0, 1.0));
                        if *lerp >= 1.0 {
                            commands.entity(ve).try_despawn();
                        }
                    }
                    BrodatorVisual::TargetMarker {
                        target,
                        frame,
                        anim_timer,
                        destroy_timer,
                    } => {
                        *destroy_timer -= dt;
                        if let Some(cand) = all_targets.iter().find(|c| c.entity == *target) {
                            tf.translation.x = cand.aim.x;
                            tf.translation.y = cand.aim.y;
                        } else {
                            *destroy_timer = 0.0;
                        }
                        tf.rotate_z(dt * std::f32::consts::PI);
                        *anim_timer += dt;
                        let fading = *destroy_timer <= 0.0;
                        if *anim_timer > 0.03 {
                            *anim_timer -= 0.03;
                            if fading {
                                *frame = (*frame - 1).max(0);
                            } else {
                                *frame = (*frame + 1).min(4);
                            }
                            let f = *frame as f32;
                            sprite.rect = Some(Rect::new(f * 32.0, 0.0, (f + 1.0) * 32.0, 32.0));
                        }
                        if fading && *frame == 0 {
                            commands.entity(ve).try_despawn();
                        }
                    }
                    BrodatorVisual::SearchRing | BrodatorVisual::LaserSight => {}
                }
            }
        }

        // 7) If hero died or is no longer scanning, tear down cannon / ring / laser.
        if !hero_alive || (!scanning_now && !start_scan) {
            if !hero_alive && let Some(b) = env.fb.buffs.as_deref_mut() {
                b.brodator.scanning = false;
                b.brodator.stealth_time = 0.0;
                b.brodator.pulse_timer = 0.0;
            }
            for (e, .., slot) in &set.p1() {
                if slot_of(slot) == me {
                    commands.entity(e).try_despawn();
                }
            }
            for (e, vis_kind, .., slot) in &set.p2() {
                if slot_of(slot) == me
                    && matches!(
                        vis_kind,
                        BrodatorVisual::SearchRing | BrodatorVisual::LaserSight
                    )
                {
                    commands.entity(e).try_despawn();
                }
            }
            return;
        }

        let cannon_pos = hero_feet + Vec2::new(SHOULDER_OFFSET.x * hero_facing, SHOULDER_OFFSET.y);

        // 8) Spawn shoulder cannon, search ring, and laser sight on scan start.
        if start_scan {
            for (e, .., slot) in &set.p1() {
                if slot_of(slot) == me {
                    commands.entity(e).try_despawn();
                }
            }
            for (e, vis_kind, .., slot) in &set.p2() {
                if slot_of(slot) == me
                    && matches!(
                        vis_kind,
                        BrodatorVisual::SearchRing | BrodatorVisual::LaserSight
                    )
                {
                    commands.entity(e).try_despawn();
                }
            }
            let cannon_img = env
                .sprites()
                .and_then(|s| s.extra.get(EXTRA_CANNON))
                .cloned()
                .unwrap_or_default();
            let ring_img = env
                .sprites()
                .and_then(|s| s.extra.get(EXTRA_RING))
                .cloned()
                .unwrap_or_default();
            commands.spawn((
                BrodatorTargeting::default(),
                me,
                Sprite {
                    image: cannon_img,
                    rect: Some(Rect::new(1.0, 1.0, 7.0, 4.0)),
                    custom_size: Some(Vec2::new(6.0, 3.0)),
                    flip_x: hero_facing < 0.0,
                    ..default()
                },
                Transform::from_xyz(cannon_pos.x, cannon_pos.y, Z_PLAYER + 0.15),
            ));
            commands.spawn((
                BrodatorVisual::SearchRing,
                me,
                Sprite {
                    image: ring_img,
                    custom_size: Some(Vec2::splat(2.0)),
                    color: Color::srgba(1.0, 1.0, 1.0, 1.0),
                    ..default()
                },
                Transform::from_xyz(
                    hero_feet.x + hero_facing,
                    hero_feet.y + 10.0,
                    Z_BULLET + 2.0,
                ),
                Visibility::Inherited,
            ));
            commands.spawn((
                BrodatorVisual::LaserSight,
                me,
                Sprite::from_color(Color::srgba(1.0, 0.12, 0.12, 0.85), Vec2::new(1.0, 1.5)),
                Transform::from_xyz(cannon_pos.x, cannon_pos.y, Z_PLAYER + 0.14),
                Visibility::Hidden,
            ));
            // Entities spawned via Commands appear next frame; advance `pulse_timer`
            // on the subsequent tick so the first frame shows the freshly spawned ring.
            return;
        }

        let (cam_center, zoom) = set
            .p7()
            .iter()
            .next()
            .map(|tf| (tf.translation.truncate(), tf.scale.x))
            .unwrap_or((hero_feet, 1.0));
        let half_w = VIEW_HALF_WIDTH * zoom;
        let half_h = half_w / (16.0 / 9.0);

        // 9) Advance radar pulse & shoulder cannon state machine.
        let mut pulse_timer = env
            .fb
            .buffs
            .as_deref()
            .map(|b| b.brodator.pulse_timer)
            .unwrap_or(0.0);
        pulse_timer += dt * PULSE_RATE;

        let mut stop_scan = false;
        let mut found_any_now = false;
        let mut visible_targets: Vec<TargetCandidate> = Vec::new();
        let mut cannon_dist = 0.0_f32;
        let mut cannon_angle = 0.0_f32;
        let mut shots_to_spawn: Vec<(Vec2, Vec2)> = Vec::new();

        {
            let mut tq = set.p1();
            let mine = tq.iter_mut().find(|(.., slot)| slot_of(*slot) == me);
            if let Some((_, mut tgt, mut ctf, mut cspr, _)) = mine {
                if pulse_timer > PULSE_END_WITH_TARGET
                    || (pulse_timer > PULSE_END_NO_TARGET && !tgt.had_targets)
                {
                    stop_scan = true;
                } else {
                    let pulse_radius = PULSE_MAX_RADIUS * pulse_timer.min(1.0);
                    let mut closest: Option<(f32, TargetCandidate)> = None;

                    for &cand in &all_targets {
                        if tgt.fired_at.contains(&cand.entity) {
                            continue;
                        }
                        if cand.feet.distance(hero_feet) > pulse_radius {
                            continue;
                        }
                        // On-screen viewport check (`Predabro.cs:539-543`).
                        if (cand.aim.x - cam_center.x).abs() > half_w
                            || (cand.aim.y - cam_center.y).abs() > half_h
                        {
                            continue;
                        }
                        // In front of Brodator unless wall-climbing / wall-dragging (`Predabro.cs:544-549`).
                        if hero_wall_dir == 0 && (cand.feet.x - hero_feet.x) * hero_facing < 0.0 {
                            continue;
                        }
                        // Clear line of sight (radius 3) from cannon to target aim (`Predabro.cs:553-568`).
                        let to = cand.aim - cannon_pos;
                        let dist = to.length();
                        if let Some((_, _, hit_pos)) = sweep_hit_solid_cell(
                            &grid,
                            cannon_pos,
                            cand.aim,
                            Vec2::splat(LOS_SPHERE_RADIUS),
                        ) {
                            let margin = if cand.is_unit { 5.0 } else { 8.0 };
                            if hit_pos.distance(cannon_pos) < dist - margin {
                                continue;
                            }
                        }
                        visible_targets.push(cand);
                        if closest.is_none_or(|(best_d, _)| dist < best_d) {
                            closest = Some((dist, cand));
                        }
                    }

                    tgt.had_targets = !visible_targets.is_empty();
                    found_any_now = tgt.had_targets;

                    tgt.cooldown = (tgt.cooldown - dt).max(0.0);
                    match tgt.phase {
                        CannonPhase::Wait => {
                            if closest.is_some() {
                                if tgt.dist <= 0.02 {
                                    tgt.target_angle = 0.0;
                                }
                                tgt.phase = CannonPhase::Acquire;
                            }
                            tgt.target_dist = 0.0;
                        }
                        CannonPhase::Acquire => {
                            if let Some((_, cand)) = closest {
                                tgt.target = Some(cand.entity);
                                tgt.prev_dist = tgt.dist;
                                tgt.prev_angle = tgt.angle;
                                tgt.lock_on = 0.0;
                                tgt.phase = CannonPhase::LockOn;
                                tgt.cooldown = CANNON_COOLDOWN;
                                emit_sfx(&mut env.fb.sfx, Sfx::TargetLock);
                            } else {
                                tgt.phase = CannonPhase::Clear;
                            }
                        }
                        CannonPhase::LockOn => {
                            let active_cand = tgt.target.and_then(|te| {
                                all_targets.iter().copied().find(|c| c.entity == te)
                            });
                            if let Some(cand) = active_cand {
                                if !tgt.fired_at.contains(&cand.entity) {
                                    let muzzle = cannon_pos + Vec2::new(hero_facing * 4.0, 0.0);
                                    let to = cand.aim - muzzle;
                                    let mag = to.length();
                                    tgt.target_dist = (mag - 4.0).max(0.0);
                                    let dir = to.normalize_or_zero();
                                    let local_x = dir.x * hero_facing;
                                    tgt.target_angle = dir.y.atan2(local_x);
                                    if tgt.lock_on >= 1.0 {
                                        shots_to_spawn.push((muzzle, dir * CANNON_BULLET_SPEED));
                                        tgt.fired_at.push(cand.entity);
                                    }
                                }
                            } else {
                                tgt.target = None;
                            }
                            let fired_done = tgt.lock_on >= 1.0
                                && (tgt.target.is_none()
                                    || tgt.target.is_some_and(|te| tgt.fired_at.contains(&te)));
                            if tgt.cooldown <= 0.0 || (fired_done && tgt.target.is_none()) {
                                tgt.phase = CannonPhase::Clear;
                            }
                        }
                        CannonPhase::Clear => {
                            tgt.target_dist = 0.0;
                            tgt.lock_on = 0.0;
                            tgt.prev_dist = tgt.dist;
                            tgt.prev_angle = tgt.angle;
                            tgt.target = None;
                            tgt.phase = if scanning_now {
                                CannonPhase::Wait
                            } else {
                                CannonPhase::Finish
                            };
                        }
                        CannonPhase::Finish => {
                            tgt.target_angle = 0.0;
                            tgt.target_dist = 0.0;
                        }
                    }

                    tgt.lock_on = (tgt.lock_on + dt * CANNON_LOCK_RATE).clamp(0.0, 1.0);
                    tgt.dist = tgt.prev_dist + (tgt.target_dist - tgt.prev_dist) * tgt.lock_on;
                    tgt.angle = tgt.prev_angle + (tgt.target_angle - tgt.prev_angle) * tgt.lock_on;

                    cannon_dist = tgt.dist;
                    cannon_angle = tgt.angle;
                    ctf.translation.x = cannon_pos.x;
                    ctf.translation.y = cannon_pos.y;
                    ctf.rotation = Quat::from_rotation_z(tgt.angle * hero_facing);
                    cspr.flip_x = hero_facing < 0.0;
                }
            }
        }

        // Spawn fired shoulder cannon plasma bolts (`FireShoulderCannonAtUnit`, `Predabro.cs:296-314`).
        if !shots_to_spawn.is_empty() {
            let sdef = env
                .def()
                .map(|def| def.special)
                .unwrap_or(bro_defs::BROS[26].special);
            let simage = env
                .sprites()
                .and_then(|s| s.special.clone())
                .unwrap_or_default();
            let bdef = bro_defs::ProjectileDef {
                class: "BulletPredabroShoulderCannon",
                sprite: sdef.sprite,
                frame_w: sdef.frame_w,
                frame_h: sdef.frame_h,
                frames: sdef.frames,
                draw_w: sdef.draw_w,
                draw_h: sdef.draw_h,
                damage: CANNON_BULLET_DAMAGE,
                life: CANNON_BULLET_LIFE,
                size: 4.0,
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
            for (muzzle, vel) in shots_to_spawn {
                let rot = if vel.x >= 0.0 {
                    vel.y.atan2(vel.x.max(0.01))
                } else {
                    (-vel.y).atan2(-vel.x)
                };
                commands.spawn((
                    Bullet {
                        vel,
                        life: bdef.life,
                        anim_time: 0.0,
                        def: bdef,
                        pierce_left: 1,
                        hit_cooldown: 0.0,
                    },
                    me,
                    Sprite {
                        image: simage.clone(),
                        rect: Some(Rect::new(0.0, 0.0, bdef.frame_w, bdef.frame_h)),
                        custom_size: Some(Vec2::new(bdef.draw_w, bdef.draw_h)),
                        flip_x: vel.x > 0.0,
                        ..default()
                    },
                    Transform::from_xyz(muzzle.x, muzzle.y, Z_BULLET)
                        .with_rotation(Quat::from_rotation_z(rot)),
                ));
                emit_sfx(&mut env.fb.sfx, Sfx::NoisyCricket);
                emit_vfx(
                    &mut env.fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: muzzle,
                        facing: hero_facing,
                    },
                );
                emit_vfx(&mut env.fb.vfx, VfxEvent::ElectricSparks { pos: muzzle });
                if let Some(sh) = env.fb.shake.as_deref_mut() {
                    sh.add(CANNON_SHAKE);
                }
            }
        }

        // 10) Sync `SearchRing`, `LaserSight`, and spawn/refresh `TargetMarker` reticles.
        if stop_scan {
            let refund = if let Some(b) = env.fb.buffs.as_deref_mut() {
                let st = &mut b.brodator;
                st.scanning = false;
                st.stealth_time = 0.0;
                st.pulse_timer = 0.0;
                !st.found_target
            } else {
                false
            };
            if refund {
                for (mut player, .., slot) in &mut set.p0() {
                    if slot_of(slot) == me {
                        player.special_ammo = player.special_ammo.saturating_add(1);
                    }
                }
            }
            emit_sfx(&mut env.fb.sfx, Sfx::Electric);
            for (e, .., slot) in &set.p1() {
                if slot_of(slot) == me {
                    commands.entity(e).try_despawn();
                }
            }
            for (e, vis_kind, .., slot) in &set.p2() {
                if slot_of(slot) == me
                    && matches!(
                        vis_kind,
                        BrodatorVisual::SearchRing | BrodatorVisual::LaserSight
                    )
                {
                    commands.entity(e).try_despawn();
                }
            }
            return;
        }

        if let Some(b) = env.fb.buffs.as_deref_mut() {
            b.brodator.pulse_timer = pulse_timer;
            if found_any_now {
                b.brodator.found_target = true;
            }
        }

        let mut marked: Vec<Entity> = Vec::new();
        {
            let pulse_radius = PULSE_MAX_RADIUS * pulse_timer.min(1.0);
            for (_, mut vis_kind, mut tf, mut sprite, mut vis, slot) in &mut set.p2() {
                if slot_of(slot) != me {
                    continue;
                }
                match &mut *vis_kind {
                    BrodatorVisual::SearchRing => {
                        tf.translation.x = hero_feet.x + hero_facing;
                        tf.translation.y = hero_feet.y + 10.0;
                        if pulse_timer > 1.0 {
                            *vis = Visibility::Hidden;
                        } else {
                            *vis = Visibility::Inherited;
                            sprite.custom_size = Some(Vec2::splat((pulse_radius * 2.0).max(2.0)));
                            let alpha = ((1.0 - pulse_timer) * 4.0).clamp(0.0, 1.0);
                            sprite.color = Color::srgba(1.0, 1.0, 1.0, alpha);
                        }
                    }
                    BrodatorVisual::LaserSight => {
                        if cannon_dist <= 1.0 {
                            *vis = Visibility::Hidden;
                        } else {
                            *vis = Visibility::Inherited;
                            let dir =
                                Vec2::new(hero_facing * cannon_angle.cos(), cannon_angle.sin());
                            let mid = cannon_pos + dir * (cannon_dist * 0.5 + 4.0);
                            tf.translation.x = mid.x;
                            tf.translation.y = mid.y;
                            tf.rotation = Quat::from_rotation_z(dir.y.atan2(dir.x));
                            sprite.custom_size = Some(Vec2::new(cannon_dist, 1.5));
                        }
                    }
                    BrodatorVisual::TargetMarker {
                        target,
                        destroy_timer,
                        ..
                    } => {
                        if visible_targets.iter().any(|c| c.entity == *target) {
                            *destroy_timer = 0.15;
                            marked.push(*target);
                        }
                    }
                    BrodatorVisual::Symbol { .. } => {}
                }
            }
        }

        let target_img = env
            .sprites()
            .and_then(|s| s.extra.get(EXTRA_TARGET))
            .cloned()
            .unwrap_or_default();
        for cand in visible_targets {
            if !marked.contains(&cand.entity) {
                commands.spawn((
                    BrodatorVisual::TargetMarker {
                        target: cand.entity,
                        frame: 0,
                        anim_timer: 0.0,
                        destroy_timer: 0.15,
                    },
                    me,
                    Sprite {
                        image: target_img.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        ..default()
                    },
                    Transform::from_xyz(cand.aim.x, cand.aim.y, Z_BULLET + 3.0),
                    Visibility::Inherited,
                ));
            }
        }
    });
}
