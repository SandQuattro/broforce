//! Desperabro's Mariachi band (**Campa** & **Quino**), dance/blind pulses, and roll deflection.

use bevy::prelude::*;

use crate::assets::{PlayerSprites, bro_defs};
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{PlayerSlot, slot_of};
use crate::doodads::{BlindPulse, EnemyBullet, Mook, MookExtra, PureEvil};
use crate::player::movement::{apply_ground_friction, frame_rect};
use crate::player::weapons::spawn_primary_shot;
use crate::player::{
    BODY_SIZE, BroEntityEnv, Bullet, GRAVITY, GUN_ANIM_STEP, MAX_DT, Player, PlayerLife,
    SPRITE_OFFSET_Y, TERRAIN_HALF, Z_BULLET, Z_PLAYER,
};
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid, sweep_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    BAND_AIR_VX, BAND_DEATH_FIGHT_DURATION, BAND_FIGHT_DURATION, BAND_GROUND_VX, BAND_SCAN_HALF,
    BAND_SCAN_INTERVAL, BandKind, BandMember, BandMemberGun, CAMPA_FIRE_RATE, CAMPA_ROCKET_DAMAGE,
    CAMPA_ROCKET_LIFE, CAMPA_ROCKET_RANGE, CAMPA_ROCKET_SPEED, CAMPA_START_FRAME, EXTRA_CAMPA,
    EXTRA_CAMPA_GUITAR, EXTRA_QUINO, EXTRA_QUINO_GUITAR, GUITAR_MAX_FRAME, MUZZLE_OFFSET_X,
    MUZZLE_OFFSET_Y, QUINO_BULLET_DAMAGE, QUINO_BULLET_LIFE, QUINO_BULLET_SPEED,
    QUINO_BULLET_SPREAD_Y, QUINO_FIRE_RATE, QUINO_START_FRAME, ROLL_DEFLECT_RADIUS,
    SERENADE_BLIND_RANGE, SERENADE_DANCE_HALF, SERENADE_DANCE_TIME, SERENADE_STEP,
    advance_guitar_frame, next_unit,
};

#[allow(clippy::too_many_arguments)]
fn spawn_band_member(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    owner: PlayerSlot,
    kind: BandKind,
    pos: Vec2,
    vx: f32,
    facing: f32,
) -> Entity {
    let (body_idx, guitar_idx, start_frame, fire_delay, z_bias, seed) = match kind {
        BandKind::Campa => (
            EXTRA_CAMPA,
            EXTRA_CAMPA_GUITAR,
            CAMPA_START_FRAME,
            CAMPA_FIRE_RATE,
            -0.18,
            0xCA17_9A01,
        ),
        BandKind::Quino => (
            EXTRA_QUINO,
            EXTRA_QUINO_GUITAR,
            QUINO_START_FRAME,
            QUINO_FIRE_RATE,
            -0.34,
            0x9014_0002,
        ),
    };
    let body_img = sprites
        .extra
        .get(body_idx)
        .cloned()
        .unwrap_or_else(|| sprites.body.clone());
    let guitar_img = sprites
        .extra
        .get(guitar_idx)
        .cloned()
        .unwrap_or_else(|| sprites.gun.clone());

    let gun = commands
        .spawn((
            Sprite {
                image: guitar_img,
                rect: Some(frame_rect(start_frame as usize, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                flip_x: facing < 0.0,
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.05),
            BandMemberGun,
        ))
        .id();

    let parent = commands
        .spawn((
            Sprite {
                image: body_img,
                rect: Some(frame_rect(0, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                flip_x: facing < 0.0,
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y + SPRITE_OFFSET_Y, Z_PLAYER + z_bias),
            owner,
            BandMember {
                kind,
                vel: Vec2::new(vx, 0.0),
                facing,
                guitar_frame: start_frame,
                fire_delay,
                scan_delay: 0.0,
                fight_time: 0.0,
                grounded: false,
                life: 1,
                default_facing: facing,
                serenading: true,
                guitar_counter: 0.0,
                dance_tick: 0.0,
                gun_frame: 0,
                gun_counter: 0.0,
                gun_entity: Some(gun),
                run_time: 0.0,
                rng: seed,
            },
        ))
        .id();
    commands.entity(parent).add_child(gun);
    parent
}

fn spawn_band_shot(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    band: &mut BandMember,
    pos: Vec2,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    let dir = band.facing;
    let muzzle = Vec2::new(pos.x + dir * MUZZLE_OFFSET_X, pos.y + MUZZLE_OFFSET_Y);
    band.gun_frame = 3;
    band.gun_counter = 0.0;

    match band.kind {
        BandKind::Campa => {
            band.fire_delay = CAMPA_FIRE_RATE;
            let mut rdef = bro_defs::BROS[40].projectile;
            rdef.class = "Rocket";
            rdef.draw_w = 12.0;
            rdef.draw_h = 8.0;
            rdef.damage = CAMPA_ROCKET_DAMAGE;
            rdef.life = CAMPA_ROCKET_LIFE;
            rdef.explode_range = CAMPA_ROCKET_RANGE;
            rdef.size = 8.0;
            rdef.affect_scenery = true;
            let image = sprites.projectile.clone();
            spawn_primary_shot(
                commands,
                muzzle,
                Vec2::new(dir * CAMPA_ROCKET_SPEED, 0.0),
                rdef,
                1,
                image,
                Color::WHITE,
                dir < 0.0,
            );
            emit_sfx(sfx, Sfx::Rocket);
            emit_vfx(
                vfx,
                VfxEvent::MuzzleFlash {
                    pos: muzzle,
                    facing: dir,
                },
            );
        }
        BandKind::Quino => {
            band.fire_delay = QUINO_FIRE_RATE;
            let mut bdef = bro_defs::BROS[40].projectile;
            bdef.class = "BulletRambro";
            bdef.damage = QUINO_BULLET_DAMAGE;
            bdef.life = QUINO_BULLET_LIFE;
            bdef.explode_range = 0.0;
            bdef.size = 8.0;
            bdef.affect_scenery = true;
            let vy = (next_unit(&mut band.rng) * 2.0 - 1.0) * QUINO_BULLET_SPREAD_Y;
            let image = sprites.projectile.clone();
            spawn_primary_shot(
                commands,
                muzzle,
                Vec2::new(dir * QUINO_BULLET_SPEED, vy),
                bdef,
                1,
                image,
                Color::WHITE,
                dir < 0.0,
            );
            emit_sfx(sfx, Sfx::Rifle);
            emit_vfx(
                vfx,
                VfxEvent::MuzzleFlash {
                    pos: muzzle,
                    facing: dir,
                },
            );
            emit_vfx(
                vfx,
                VfxEvent::ShellCasing {
                    pos: Vec2::new(muzzle.x - dir * 2.0, muzzle.y + 6.0),
                    facing: dir,
                },
            );
        }
    }
}

fn enemy_in_band_scan(grid: &TerrainGrid, origin: Vec2, side: f32, enemies: &[Vec2]) -> bool {
    let eye = origin + Vec2::new(0.0, 6.0);
    enemies.iter().any(|&ep| {
        let dx = ep.x - eye.x;
        let dy = (ep.y + 8.0) - eye.y;
        let on_side = if side >= 0.0 { dx >= 0.0 } else { dx <= 0.0 };
        on_side
            && dx.abs() <= BAND_SCAN_HALF.x
            && dy.abs() <= BAND_SCAN_HALF.y
            && !sweep_solid_centered(grid, eye, ep + Vec2::new(0.0, 6.0), Vec2::splat(2.0))
    })
}

/// Steps Desperabro's Mariachi band (**Campa** & **Quino**), Mook dancing/blinding
/// pulses, and slide-roll projectile deflection (`Desperabro.cs:145-220, 535-657`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_desperabro_band(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut env: BroEntityEnv,
    mut blinds: Option<ResMut<Messages<BlindPulse>>>,
    player_q: Query<
        (Option<&PlayerLife>, Option<&PlayerSlot>),
        (
            With<Player>,
            Without<BandMember>,
            Without<BandMemberGun>,
            Without<Mook>,
            Without<PureEvil>,
            Without<EnemyBullet>,
        ),
    >,
    mut band_q: Query<
        (
            Entity,
            &mut BandMember,
            &mut Transform,
            &mut Sprite,
            Option<&PlayerSlot>,
        ),
        (
            Without<Player>,
            Without<BandMemberGun>,
            Without<Mook>,
            Without<PureEvil>,
            Without<EnemyBullet>,
        ),
    >,
    mut band_guns: Query<
        (&mut Sprite, &mut Transform),
        (
            With<BandMemberGun>,
            Without<BandMember>,
            Without<Player>,
            Without<Mook>,
            Without<PureEvil>,
            Without<EnemyBullet>,
        ),
    >,
    mut mooks: Query<
        (&mut Mook, Option<&mut MookExtra>, &Transform),
        (
            Without<Player>,
            Without<BandMember>,
            Without<BandMemberGun>,
            Without<PureEvil>,
            Without<EnemyBullet>,
        ),
    >,
    evils: Query<
        (&PureEvil, &Transform),
        (
            Without<Player>,
            Without<BandMember>,
            Without<BandMemberGun>,
            Without<Mook>,
            Without<EnemyBullet>,
        ),
    >,
    enemy_bullets: Query<
        (Entity, &Transform),
        (
            With<EnemyBullet>,
            Without<Player>,
            Without<BandMember>,
            Without<BandMemberGun>,
            Without<Mook>,
            Without<PureEvil>,
        ),
    >,
) {
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world_w = grid.world_size().x;
    let mut consumed_bullets: Vec<Entity> = Vec::new();

    env.for_each_player(|env| {
        let me = env.slot();
        if !env.plays(40) {
            for (member, .., owner) in &band_q {
                if slot_of(owner) == me {
                    commands.entity(member).try_despawn();
                }
            }
            return;
        }
        if env.paused() {
            return;
        }
        let Some(sprites) = env.bros.sprites(me) else {
            return;
        };
        let hero_dead = (player_q.iter())
            .any(|(life, slot)| slot_of(slot) == me && life.is_some_and(|l| l.dead));

        let (spawn_req, serenade_end_pos, death_fight, hero_dance_pulse, roll_deflect) =
            if let Some(b) = env.fb.buffs.as_deref_mut() {
                let st = &mut b.desperabro;
                (
                    st.pending_band_spawn.take(),
                    st.pending_serenade_end.take(),
                    std::mem::take(&mut st.pending_death_band_fight),
                    st.pending_dance_pulse.take(),
                    st.roll_deflect_pos.take(),
                )
            } else {
                (None, None, false, None, None)
            };

        // --- Slide-roll 8 px projectile deflection (`Desperabro.cs:145-154`) ---
        if let Some((center, dir)) = roll_deflect {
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
            for (be, btf) in &enemy_bullets {
                let bp = btf.translation.truncate();
                if bp.distance(center) <= ROLL_DEFLECT_RADIUS {
                    consumed_bullets.push(be);
                    commands.entity(be).try_despawn();
                    commands.spawn((
                        Bullet {
                            vel: Vec2::new(dir * 200.0, 0.0),
                            life: rdef.life,
                            anim_time: 0.0,
                            def: rdef,
                            pierce_left: 1,
                            hit_cooldown: 0.0,
                        },
                        Sprite {
                            color: Color::srgb(1.0, 0.95, 0.65),
                            custom_size: Some(Vec2::new(10.0, 3.0)),
                            ..default()
                        },
                        Transform::from_xyz(bp.x, bp.y, Z_BULLET),
                    ));
                    emit_sfx(&mut env.fb.sfx, Sfx::SwordSlash);
                    emit_vfx(&mut env.fb.vfx, VfxEvent::WhitePop { pos: center });
                }
            }
        }

        // --- Spawn new Mariachi band, replacing any old one (`Desperabro.cs:590-625`) ---
        let mut replaced_band = false;
        if let Some((spawn_pos, on_ground)) = spawn_req {
            replaced_band = true;
            for (member, .., owner) in &band_q {
                if slot_of(owner) == me {
                    commands.entity(member).try_despawn();
                }
            }
            let vx = if on_ground {
                BAND_GROUND_VX
            } else {
                BAND_AIR_VX
            };
            spawn_band_member(
                &mut commands,
                sprites,
                me,
                BandKind::Campa,
                spawn_pos,
                -vx,
                -1.0,
            );
            spawn_band_member(
                &mut commands,
                sprites,
                me,
                BandKind::Quino,
                spawn_pos,
                vx,
                1.0,
            );
        }

        // --- End serenade: stop band serenade & blind Mooks within 200 px (`Desperabro.cs:541-551`) ---
        if let Some(end_pos) = serenade_end_pos {
            for (_, mut band, .., owner) in &mut band_q {
                if slot_of(owner) == me {
                    band.serenading = false;
                    band.scan_delay = 0.0;
                }
            }
            if let Some(blinds) = blinds.as_deref_mut() {
                let (pos, reach) = (end_pos, SERENADE_BLIND_RANGE);
                blinds.write(BlindPulse { pos, reach });
            }
        }

        // --- Hero dance pulse (serenade or idle guitar) ---
        let mut dance_pulses: Vec<(Vec2, Vec2, f32)> = Vec::new();
        if let Some(p) = hero_dance_pulse {
            dance_pulses.push(p);
        }

        // Collect live enemy positions for band post-serenade scanning.
        let mut live_enemies: Vec<Vec2> = Vec::new();
        for (mook, _, mtf) in &mooks {
            if mook.alive {
                live_enemies.push(mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y));
            }
        }
        for (evil, etf) in &evils {
            if evil.alive {
                live_enemies.push(etf.translation.truncate() - Vec2::new(0.0, 12.0));
            }
        }

        // --- Step Campa & Quino (`Desperabro.cs:161-215`) ---
        if !replaced_band {
            for (entity, mut band, mut tf, mut sprite, owner) in &mut band_q {
                if slot_of(owner) != me {
                    continue;
                }
                let mut pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);

                // Desperabro death: band stops serenading and fights for 5 more seconds.
                if death_fight || (hero_dead && band.serenading) {
                    band.serenading = false;
                    band.fight_time = band.fight_time.max(BAND_DEATH_FIGHT_DURATION);
                }

                // Enemy bullet hits on band member (they can die).
                let hit_center = pos + Vec2::new(0.0, 10.0);
                for (be, btf) in &enemy_bullets {
                    if consumed_bullets.contains(&be) {
                        continue;
                    }
                    if btf.translation.truncate().distance(hit_center) <= 10.0 {
                        consumed_bullets.push(be);
                        commands.entity(be).try_despawn();
                        band.life -= 1;
                        break;
                    }
                }
                if band.life <= 0 || pos.y < -64.0 {
                    emit_sfx(&mut env.fb.sfx, Sfx::Hurt);
                    emit_vfx(
                        &mut env.fb.vfx,
                        VfxEvent::BloodBurst {
                            pos: hit_center,
                            count: 10,
                            big: true,
                        },
                    );
                    commands.entity(entity).try_despawn();
                    continue;
                }

                // Horizontal friction & gravity.
                if band.grounded {
                    band.vel.x = apply_ground_friction(band.vel.x, dt);
                } else {
                    band.vel.x *= (1.0 - 2.0 * dt).max(0.0);
                }
                band.vel.y = (band.vel.y - GRAVITY * dt).max(-400.0);
                let (moved, hit_x, hit_y) =
                    move_and_collide(&grid, pos, TERRAIN_HALF, band.vel * dt);
                pos = moved;
                if hit_x {
                    band.vel.x = 0.0;
                }
                if hit_y {
                    band.vel.y = 0.0;
                }
                pos.x = pos.x.clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);
                band.grounded = standing_on_solid(&grid, pos, TERRAIN_HALF.x);

                if band.serenading {
                    band.guitar_counter += dt;
                    while band.guitar_counter > SERENADE_STEP {
                        band.guitar_counter -= SERENADE_STEP;
                        advance_guitar_frame(&mut band.guitar_frame);
                    }
                    band.dance_tick += dt;
                    if band.dance_tick >= SERENADE_STEP {
                        band.dance_tick -= SERENADE_STEP;
                        dance_pulses.push((pos, SERENADE_DANCE_HALF, SERENADE_DANCE_TIME));
                    }
                } else {
                    // Scan every 0.5 s within half (160, 16) on both sides (`Desperabro.cs:190-213`).
                    band.scan_delay -= dt;
                    if band.scan_delay <= 0.0 {
                        band.scan_delay = BAND_SCAN_INTERVAL;
                        let def_side = band.default_facing;
                        if enemy_in_band_scan(&grid, pos, def_side, &live_enemies) {
                            band.facing = def_side;
                            band.fight_time = BAND_FIGHT_DURATION;
                        } else if enemy_in_band_scan(&grid, pos, -def_side, &live_enemies) {
                            band.facing = -def_side;
                            band.fight_time = BAND_FIGHT_DURATION;
                        } else {
                            band.facing = def_side;
                        }
                    }

                    // Gun recoil decay (`TestVanDammeAnim.RunGun`).
                    if band.gun_frame > 0 {
                        band.gun_counter += dt;
                        while band.gun_counter > GUN_ANIM_STEP && band.gun_frame > 0 {
                            band.gun_counter -= GUN_ANIM_STEP;
                            band.gun_frame -= 1;
                        }
                    }

                    // Fire while gunfight timer is active (`Desperabro.cs:214, 718-719`).
                    if band.fight_time > 0.0 {
                        band.fight_time = (band.fight_time - dt).max(0.0);
                        band.fire_delay -= dt;
                        if band.fire_delay <= 0.0 {
                            spawn_band_shot(
                                &mut commands,
                                sprites,
                                &mut band,
                                pos,
                                &mut env.fb.sfx,
                                &mut env.fb.vfx,
                            );
                        }
                    }
                }

                // Body & child gun/guitar visuals.
                tf.translation.x = pos.x;
                tf.translation.y = pos.y + SPRITE_OFFSET_Y;
                sprite.flip_x = band.facing < 0.0;
                let (body_col, body_row) = if !band.grounded {
                    (if band.vel.y >= 0.0 { 1 } else { 5 }, 2)
                } else if band.vel.x.abs() > 5.0 {
                    band.run_time += dt;
                    (((band.run_time / 0.025) as usize) % 8, 1)
                } else {
                    (0, 0)
                };
                sprite.rect = Some(frame_rect(body_col, body_row));

                if let Some(gun_e) = band.gun_entity
                    && let Ok((mut gsp, mut gtf)) = band_guns.get_mut(gun_e)
                {
                    gsp.flip_x = band.facing < 0.0;
                    gtf.translation.x = 0.0;
                    gtf.translation.y = 0.0;
                    if band.serenading {
                        let col = band.guitar_frame.clamp(0, GUITAR_MAX_FRAME) as usize;
                        gsp.rect = Some(frame_rect(col, 0));
                    } else {
                        // `Desperabro.SetGunSprite` (`Desperabro.cs:780`): band gun uses row 1.
                        let col = band.gun_frame.clamp(0, 3) as usize;
                        gsp.rect = Some(frame_rect(col, 1));
                    }
                }
            }
        }

        // --- Apply queued Mook dance pulses (`Map.MakeMooksDance`) ---
        if !dance_pulses.is_empty() {
            for (mook, extra, mtf) in &mut mooks {
                if !mook.alive {
                    continue;
                }
                let Some(mut ex) = extra else {
                    continue;
                };
                let mfeet = mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                for &(origin, half, dur) in &dance_pulses {
                    if (mfeet.x - origin.x).abs() <= half.x && (mfeet.y - origin.y).abs() <= half.y
                    {
                        ex.dance = ex.dance.max(dur);
                    }
                }
            }
        }
    });
}
