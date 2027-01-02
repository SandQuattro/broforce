use crate::audio::{Sfx, emit_sfx};
use crate::coop::{MAX_LOCAL_PLAYERS, PlayerSlot, all_slots, slot_of};
use crate::cutscene::CutsceneState;
use crate::doodads::Blaze;
use crate::slime::SlimeSpill;
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid};
use crate::vfx::{SLIME, VfxEvent, emit_vfx};

use super::super::*;
use super::*;

/// enemy fire, or `10 s` fuse expiry (`RemoteControlExplosiveCar.cs:20-113`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rc_cars(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    (mut buffs, mut coop_buffs): (
        Option<ResMut<ActiveSpecialBuffs>>,
        Option<ResMut<CoopBuffs>>,
    ),
    mut booms: MessageWriter<Explosion>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut panics: Option<ResMut<Messages<PanicPulse>>>,
    mut missile_hits: Option<ResMut<Messages<MissileHit>>>,
    mut set: ParamSet<(
        Query<(
            Entity,
            &mut RemoteControlCar,
            &mut Transform,
            &mut Sprite,
            Option<&PlayerSlot>,
        )>,
        Query<
            (
                Entity,
                &crate::doodads::Mook,
                Option<&mut crate::doodads::MookExtra>,
                &Transform,
            ),
            Without<RemoteControlCar>,
        >,
        Query<(Entity, &Transform), With<crate::doodads::EnemyBullet>>,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }

    let Some(p1_buffs) = buffs.as_deref_mut() else {
        return;
    };

    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world = grid.world_size();
    let enemy_shots: Vec<(Entity, Vec2)> = set
        .p2()
        .iter()
        .map(|(e, tf)| (e, tf.translation.truncate()))
        .collect();

    let car_half = Vec2::new(7.0, 6.0);
    let mut detonations: Vec<(Vec2, i32, f32)> = Vec::new();
    let mut drivers: Vec<PlayerSlot> = Vec::new();

    for (entity, mut car, mut tf, mut sprite, owner) in &mut set.p0() {
        let owner = slot_of(owner);
        let of_owner = CoopBuffs::get(owner.0, p1_buffs, coop_buffs.as_deref());
        let (drive, explode_req) = {
            let st = &of_owner.bronnar_jensen;
            (st.drive, st.explode)
        };
        // He owns no car any more (e.g. `clear_modes` of a bro switch).
        if of_owner.bronnar_jensen.car.is_none() {
            commands.entity(entity).try_despawn();
            continue;
        }
        car.life -= dt;
        car.anim_time += dt;

        // Player-driven horizontal acceleration & ground friction
        // (`TestVanDammeAnim.CalculateMovement`, `speed = 130`).
        if drive.left && !drive.right {
            car.dir = -1.0;
            car.vel.x = crate::player::movement::accel_left(
                car.vel.x,
                crate::player::bros::bronnar_jensen::CAR_SPEED,
                dt,
            );
        } else if drive.right && !drive.left {
            car.dir = 1.0;
            car.vel.x = crate::player::movement::accel_right(
                car.vel.x,
                crate::player::bros::bronnar_jensen::CAR_SPEED,
                dt,
            );
        } else if car.grounded {
            car.vel.x = apply_ground_friction(car.vel.x, dt);
        }

        // Player-driven jump (`_jumpForce = 260`, `jumpTime = 0.123`).
        let jump_pressed = drive.jump && !car.was_jump;
        if jump_pressed && car.grounded {
            car.vel.y = crate::player::bros::bronnar_jensen::CAR_JUMP_FORCE;
            car.grounded = false;
            car.jump_hold = crate::player::bros::bronnar_jensen::CAR_JUMP_TIME;
            emit_sfx(&mut sfx, Sfx::Jump);
        }
        if drive.jump && !car.grounded && car.jump_hold > 0.0 {
            car.vel.y = car
                .vel
                .y
                .max(crate::player::bros::bronnar_jensen::CAR_JUMP_FORCE);
            car.jump_hold = (car.jump_hold - dt).max(0.0);
        } else {
            car.jump_hold = 0.0;
        }
        car.was_jump = drive.jump;

        car.vel.y =
            (car.vel.y - GRAVITY * dt).max(crate::player::bros::bronnar_jensen::CAR_MAX_FALL_SPEED);

        let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let (moved, hit_x, hit_y) = move_and_collide(&grid, feet, car_half, car.vel * dt);
        if hit_x {
            car.vel.x = 0.0;
        }
        if hit_y && car.vel.y > 0.0 {
            car.vel.y = 0.0;
            car.jump_hold = 0.0;
        }
        let grounded = (hit_y && car.vel.y <= 0.0)
            || (standing_on_solid(&grid, moved, car_half.x) && car.vel.y <= 0.0);
        if grounded {
            car.vel.y = 0.0;
            car.jump_hold = 0.0;
        }
        car.grounded = grounded;

        let center = moved + Vec2::new(0.0, 6.0);
        let hit_by_shot = enemy_shots.iter().find_map(|&(se, sp)| {
            if (sp.x - center.x).abs() <= car_half.x + 3.0
                && (sp.y - center.y).abs() <= car_half.y + 3.0
            {
                Some(se)
            } else {
                None
            }
        });
        if let Some(se) = hit_by_shot {
            commands.entity(se).try_despawn();
        }

        let out = moved.x < -32.0 || moved.y < -64.0 || moved.x > world.x + 32.0;
        if explode_req || car.life <= 0.0 || hit_by_shot.is_some() || out {
            if !out {
                crate::player::bros::bronnar_jensen::detonate_rc_car(
                    &mut commands,
                    center,
                    car.damage,
                    car.range,
                    &mut booms,
                    &mut sfx,
                    &mut vfx,
                    &mut shake,
                );
                detonations.push((center, car.damage, car.range));
            }
            commands.entity(entity).try_despawn();
            continue;
        }

        drivers.push(owner);
        car.noise_delay -= dt;
        if car.noise_delay < 0.0 {
            emit_panic(
                &mut panics,
                moved,
                Vec2::splat(crate::player::bros::bronnar_jensen::CAR_PANIC_RADIUS),
                Flee::Away,
                (crate::player::bros::bronnar_jensen::CAR_PANIC_TIME, true),
            );
            car.noise_delay = crate::player::bros::bronnar_jensen::CAR_PANIC_INTERVAL;
        }

        tf.translation.x = moved.x;
        tf.translation.y = moved.y + SPRITE_OFFSET_Y;
        sprite.flip_x = car.dir < 0.0;
        let frame = if car.vel.x.abs() > 5.0 {
            ((car.anim_time / 0.025) as usize) % 4
        } else {
            0
        };
        sprite.rect = Some(Rect::new(
            frame as f32 * 32.0,
            0.0,
            (frame + 1) as f32 * 32.0,
            32.0,
        ));
    }

    for slot in all_slots().filter(|slot| !drivers.contains(slot)) {
        let b = CoopBuffs::get_mut(slot.0, p1_buffs, coop_buffs.as_deref_mut());
        if b.slot == slot {
            b.bronnar_jensen.car = None;
            b.bronnar_jensen.explode = false;
            b.bronnar_jensen.drive = crate::player::bros::bronnar_jensen::DriveInput::default();
        }
    }

    // `RemoteControlExplosiveCar.cs:107`.
    for (at, damage, range) in detonations {
        emit_missile_hit(&mut missile_hits, at, Vec2::splat(range), damage, 0.25);
    }
}

/// Animates and expires short-lived special VFX sprites (`BrondleFly_teleport`,
/// `indierope`, twin bro summon, and Brodell Walker's Red/White/Blue airstrike lasers).
#[allow(clippy::type_complexity)]
pub fn update_teleport_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<
        (Entity, &mut TeleportFx, &mut Sprite),
        Without<crate::player::bros::brodell::AirstrikeLaserBeam>,
    >,
    mut airstrike_lasers: Query<
        (
            Entity,
            &mut crate::player::bros::brodell::AirstrikeLaserBeam,
            &mut Sprite,
            &mut Transform,
        ),
        Without<TeleportFx>,
    >,
) {
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut fx, mut sprite) in &mut q {
        fx.timer -= dt;
        if fx.timer <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        if fx.frames > 1 && fx.duration > 0.0 {
            let progress = 1.0 - (fx.timer / fx.duration).clamp(0.0, 1.0);
            let f = ((progress * fx.frames as f32) as u32).min(fx.frames - 1);
            // `BrondleFly_teleport` is a vertical strip (64×256, 64×32 frames).
            sprite.rect = Some(Rect::new(
                0.0,
                f as f32 * fx.frame_h,
                fx.frame_w,
                (f + 1) as f32 * fx.frame_h,
            ));
        }
    }
    crate::player::bros::brodell::tick_airstrike_lasers(&mut commands, &mut airstrike_lasers, dt);
}

#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn update_hologram_decoys(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    (mut buffs, mut coop_buffs): (
        Option<ResMut<ActiveSpecialBuffs>>,
        Option<ResMut<CoopBuffs>>,
    ),
    mut q: Query<
        (
            Entity,
            &mut HologramDecoy,
            &Transform,
            Option<(&mut crate::player::bros::snake::SnakeHoloDance, &mut Sprite)>,
            Option<&PlayerSlot>,
        ),
        (
            Without<crate::player::bros::snake::SnakeHoloGhost>,
            Without<crate::player::bros::snake::SnakeHoloBg>,
        ),
    >,
    mut bgs: Query<
        &mut Sprite,
        (
            With<crate::player::bros::snake::SnakeHoloBg>,
            Without<HologramDecoy>,
            Without<crate::player::bros::snake::SnakeHoloGhost>,
        ),
    >,
    mut ghosts: Query<
        (
            Entity,
            &mut crate::player::bros::snake::SnakeHoloGhost,
            &mut Sprite,
        ),
        (
            Without<HologramDecoy>,
            Without<crate::player::bros::snake::SnakeHoloBg>,
        ),
    >,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let mut players: [_; MAX_LOCAL_PLAYERS] = std::array::from_fn(|_| (false, None));
    let of_all = |buffs: &mut Option<ResMut<ActiveSpecialBuffs>>,
                  coop_buffs: &mut Option<ResMut<CoopBuffs>>,
                  step: &mut dyn FnMut(&mut ActiveSpecialBuffs)| {
        if let Some(p1) = buffs.as_deref_mut() {
            step(p1);
        }
        if let Some(coop) = coop_buffs.as_deref_mut() {
            coop.slots.iter_mut().for_each(step);
        }
    };
    of_all(&mut buffs, &mut coop_buffs, &mut |b| {
        players[usize::from(b.slot.0)].0 = std::mem::take(&mut b.snake_holo_consume);
    });
    for (entity, mut decoy, tf, dance_opt, owner) in &mut q {
        let (consume, live_pos) = &mut players[usize::from(slot_of(owner).0)];
        decoy.timer -= dt;
        if *consume || decoy.timer <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        live_pos.get_or_insert_with(|| {
            let p = tf.translation.truncate();
            Vec2::new(p.x, (p.y - SPRITE_OFFSET_Y - 2.0).max(8.0))
        });
        if let Some((mut dance, mut sprite)) = dance_opt {
            dance.anim_time += dt;
            let tick =
                (dance.anim_time / crate::player::bros::snake::HOLO_DANCE_FRAME_RATE) as usize;
            let bg_frame = if tick < crate::player::bros::snake::HOLO_INTRO_FRAMES {
                // `DecoyHologram.SetFrame`: intro beam frames `0..5`, Snake hidden.
                sprite.color = Color::srgba(0.15, 1.0, 0.25, 0.0);
                tick
            } else {
                // Active dance: Snake `row 11 cols 0..=27`, projector cone `6..=7`.
                let f = (tick - crate::player::bros::snake::HOLO_INTRO_FRAMES)
                    % crate::player::bros::snake::HOLO_DANCE_FRAMES;
                sprite.rect = Some(crate::player::movement::frame_rect(f, 11));
                sprite.color = crate::player::bros::snake::HOLO_GREEN;
                6 + (f % 2)
            };
            if let Some(bg_ent) = dance.bg
                && let Ok(mut bg_sprite) = bgs.get_mut(bg_ent)
            {
                let sz = crate::player::bros::snake::HOLO_BG_SIZE;
                bg_sprite.rect = Some(Rect::new(
                    bg_frame as f32 * sz,
                    0.0,
                    (bg_frame + 1) as f32 * sz,
                    sz,
                ));
            }
        }
    }
    of_all(&mut buffs, &mut coop_buffs, &mut |b| {
        let live_pos = players[usize::from(b.slot.0)].1;
        b.snake_holo_active = live_pos.is_some();
        if let Some(p) = live_pos {
            b.snake_holo_pos = p;
        }
    });
    for (ge, mut ghost, mut sprite) in &mut ghosts {
        ghost.life -= dt;
        if ghost.life <= 0.0 {
            commands.entity(ge).try_despawn();
            continue;
        }
        let a = (ghost.life / ghost.max_life).clamp(0.0, 1.0) * 0.90;
        sprite.color = Color::srgba(0.15, 1.0, 0.25, a);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_barrel_explosions(
    mut commands: Commands,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut acid_blasts: Option<ResMut<Messages<AcidExplosion>>>,
    mut pipe_blasts: Option<ResMut<Messages<PipeBlast>>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut shake: Option<ResMut<CameraShake>>,
    barrels: Query<(Entity, &BarrelExplosion, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    for (entity, barrel, tf) in &barrels {
        let pos = tf.translation.truncate();
        commands.entity(entity).try_despawn();
        if barrel.variant == PIPE_BLAST {
            // `PipeBlock.Explode`.
            if let Some(blasts) = pipe_blasts.as_deref_mut() {
                blasts.write(PipeBlast(pos));
            }
            if let Some(blasts) = enemy_booms.as_deref_mut() {
                blasts.write(EnemyExplosion {
                    pos: pos - Vec2::new(0.0, 4.0),
                    radius: 20.0,
                    damage: 1,
                });
            }
            commands.spawn(Blaze::new(20.0, 1).lighting_blocks().at(pos));
            if let Some(shake) = shake.as_deref_mut() {
                shake.add(0.33);
            }
            continue;
        }
        emit_vfx(&mut vfx, VfxEvent::DistortionRing { pos });
        let is_oil = barrel.variant == 1;
        let is_acid = barrel.variant == 3;
        if barrel.variant == crate::eggs::BLAST {
            // `AlienEggExplosive.Explode`.
            if let Some(blasts) = acid_blasts.as_deref_mut() {
                blasts.write(AcidExplosion {
                    blast: Explosion {
                        pos: pos - Vec2::new(0.0, 6.0),
                        radius: 32.0,
                        damage: 12,
                        units: UnitBlast::new(44.8, 32.0, 200.0, 300.0),
                        ..default()
                    },
                    heroes: 32.0,
                    ground: (pos, 32.0, 12),
                });
            }
            emit_vfx(&mut vfx, VfxEvent::Explosion { pos, radius: 32.0 });
            commands.spawn(Blaze::of_mooks(64.0).lighting_blocks().at(pos));
            commands.spawn(SlimeSpill::new(48.0, 15).at(pos));
            let drops = VfxEvent::Dots {
                color: SLIME,
                pos: pos + Vec2::new(0.0, 6.0),
                spread: Vec2::ONE,
                force: 400.0,
                vel: Vec2::new(0.0, 250.0),
                count: 250,
            };
            emit_vfx(&mut vfx, drops);
            emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos });
            let (count, speed) = (3, 315.0);
            emit_vfx(&mut vfx, VfxEvent::Plumes { pos, count, speed });
            if let Some(shake) = shake.as_deref_mut() {
                shake.add(1.0);
            }
            emit_sfx(&mut sfx, Sfx::EggDeath);
            continue;
        }
        let radius = if is_oil || is_acid { 44.0 } else { 50.0 };
        let blast = Explosion {
            pos,
            radius,
            damage: BARREL_DAMAGE,
            units: UnitBlast::new(radius * 1.2, radius, 200.0, 300.0),
            ..default()
        };
        if is_acid {
            // `BarrelAcidBlock.Explode`.
            if let Some(blasts) = acid_blasts.as_deref_mut() {
                blasts.write(AcidExplosion {
                    blast: Explosion {
                        pos: pos + Vec2::new(0.0, 8.0),
                        ..blast
                    },
                    heroes: radius,
                    ground: (pos, radius, 12),
                });
            }
            let flash = VfxEvent::Explosion {
                pos: pos + Vec2::new(0.0, 8.0),
                radius: 12.0,
            };
            emit_vfx(&mut vfx, flash);
            emit_sfx(&mut sfx, Sfx::Explosion);
            commands.spawn(SlimeSpill::new(radius + 24.0, 1).at(pos));
            let drops = VfxEvent::Dots {
                color: SLIME,
                pos: pos + Vec2::new(0.0, 6.0),
                spread: Vec2::ONE,
                force: 400.0,
                vel: Vec2::new(0.0, 250.0),
                count: 76,
            };
            emit_vfx(&mut vfx, drops);
            continue;
        }
        // `Y - 6f`.
        let units = blast.units.raised(-6.0);
        booms.write(Explosion {
            is_fire: is_oil,
            units: if is_oil { units.fiery() } else { units },
            ..blast
        });
        // `BarrelOil 1` is not a `fullExplosion`.
        let speed = if is_oil { 270.0 } else { 315.0 };
        let count = 3;
        emit_vfx(&mut vfx, VfxEvent::Plumes { pos, count, speed });
        if let Some(shake) = shake.as_deref_mut() {
            shake.add(1.0);
        }
        // `BarrelBlock.Explode` (`BarrelBlock.cs:131`): barrels also deal lethal
        // `playerNum = -1` blast damage to heroes within `range`.
        if let Some(eb) = enemy_booms.as_deref_mut() {
            eb.write(EnemyExplosion {
                pos: pos - Vec2::new(0.0, 6.0),
                radius,
                damage: 1,
            });
        }
        if is_oil {
            commands.spawn(Blaze::of_mooks(radius * 2.0).lighting_blocks().at(pos));
        }
    }
}

pub fn update_delay_explosions(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut q: Query<(Entity, &mut DelayExplosion, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut d, tf) in &mut q {
        d.timer -= dt;
        if d.timer <= 0.0 {
            booms.write(Explosion {
                pos: tf.translation.truncate(),
                radius: d.radius,
                damage: d.damage,
                units: d.units,
                ..default()
            });
            commands.spawn(d.blaze.at(tf.translation.truncate()));
            commands.entity(entity).try_despawn();
        }
    }
}
