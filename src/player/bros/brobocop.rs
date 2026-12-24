//! BroboCop (`id = 11`) — Auto-9 charge-to-burst rifle and `RobrocopTargetingSystem`
//! lock-on volley (`Brobocop.cs`).

use crate::assets::PlayerSprites;
use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::input::PlayerInput;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::{spawn_primary_shot, spread_next};
use super::super::*;
use crate::assets::bro_defs::BroDef;

/// `RobrocopTargetingSystem` active state for Brobocop (`id=11`) special:
/// sweeps a neon-green crosshair & scan lines at `125 px/s`, locks green `[ ]`
/// reticles onto Mooks/Satan/Cages within range, and fires a rapid homing Auto-9
/// volley at every locked target on 2nd Special press or timer/range expiry.
#[derive(Component)]
pub struct BrobocopTargeting {
    pub pos: Vec2,
    pub dir: Vec2,
    pub timer: f32,
    pub beep_timer: f32,
    pub text_visible: bool,
    pub firing: bool,
    pub fire_timer: f32,
    pub visuals_spawned: bool,
    pub h_line: Option<Entity>,
    pub v_line: Option<Entity>,
    pub reticle: Option<Entity>,
    pub label: Option<Entity>,
    pub locked: Vec<Entity>,
    pub lock_markers: Vec<(Entity, Entity)>,
}

impl BrobocopTargeting {
    pub fn new(pos: Vec2, dir: Vec2) -> Self {
        Self {
            pos,
            dir: if dir.length_squared() > 0.01 {
                dir.normalize()
            } else {
                Vec2::X
            },
            timer: 5.0,
            beep_timer: 0.333,
            text_visible: true,
            firing: false,
            fire_timer: 0.0,
            visuals_spawned: false,
            h_line: None,
            v_line: None,
            reticle: None,
            label: None,
            locked: Vec::new(),
            lock_markers: Vec::new(),
        }
    }
}

/// Tag on Brobocop's green scan lines, crosshair box, `TARGETING.` label, and
/// locked-enemy `[ ]` brackets so they never conflict with gameplay queries.
#[derive(Component)]
pub struct BrobocopTargetVisual;

/// Drives Brobocop's (`id=11`) authentic `RobrocopTargetingSystem`:
/// sweeps the neon-green laser scan lines & `TARGETING.` reticle at `125 px/s`,
/// locks green `[ ]` brackets onto nearby Mooks/Satan/Cages with `beepTriple`,
/// then unleashes a rapid targeted Auto-9 volley (`ShootSpecialEnumerator`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_brobocop_targeting(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    active_bro: Option<Res<ActiveBroDef>>,
    sprites: Res<PlayerSprites>,
    vfx_sprites: Option<Res<crate::vfx::VfxSprites>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut tgt_q: Query<(Entity, &mut BrobocopTargeting)>,
    mut set: ParamSet<(
        Query<(&mut Player, &Transform, Option<&PlayerLife>), Without<BrobocopTargetVisual>>,
        Query<(&mut Transform, &mut Visibility), With<BrobocopTargetVisual>>,
        Query<
            (Entity, &Transform, &crate::doodads::Mook),
            (Without<BrobocopTargetVisual>, Without<Player>),
        >,
        Query<
            (Entity, &Transform, &crate::doodads::PureEvil),
            (Without<BrobocopTargetVisual>, Without<Player>),
        >,
        Query<
            (Entity, &Transform, &crate::doodads::Cage),
            (Without<BrobocopTargetVisual>, Without<Player>),
        >,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    if tgt_q.is_empty() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let bro_ok = active_bro.as_deref().is_some_and(|a| a.0.id == 11);
    let player_info = {
        let pq = set.p0();
        pq.single().ok().and_then(|(p, tf, life)| {
            if life.is_some_and(|l| l.dead) {
                None
            } else {
                Some((
                    tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
                    p.facing,
                ))
            }
        })
    };
    let Some((player_feet, _player_facing)) = player_info.filter(|_| bro_ok) else {
        // Bro swapped or died: clean up targeting overlay cleanly.
        for (e, tgt) in &tgt_q {
            for h in [tgt.h_line, tgt.v_line, tgt.reticle, tgt.label]
                .into_iter()
                .flatten()
            {
                commands.entity(h).try_despawn();
            }
            for &(_, marker) in &tgt.lock_markers {
                commands.entity(marker).try_despawn();
            }
            commands.entity(e).try_despawn();
        }
        return;
    };

    // Snapshot candidate targets (alive Mooks, alive Satan, unbroken Cages).
    let mut candidates: Vec<(Entity, Vec2)> = Vec::new();
    for (e, tf, m) in &set.p2() {
        if m.alive {
            candidates.push((e, tf.translation.truncate()));
        }
    }
    for (e, tf, ev) in &set.p3() {
        if ev.alive {
            candidates.push((e, tf.translation.truncate()));
        }
    }
    for (e, tf, c) in &set.p4() {
        if !c.broken {
            candidates.push((e, tf.translation.truncate()));
        }
    }

    let z_scan = Z_BULLET + 5.0;
    let green_line = Color::srgba(0.28, 1.0, 0.56, 0.72);
    let tex = vfx_sprites.as_deref().map(|v| v.brobocop_targeting.clone());

    for (entity, mut tgt) in &mut tgt_q {
        if !tgt.visuals_spawned {
            tgt.visuals_spawned = true;
            let h = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_line, Vec2::new(620.0, 1.5)),
                    Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan),
                ))
                .id();
            let v = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_line, Vec2::new(1.5, 420.0)),
                    Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan + 0.01),
                ))
                .id();
            let ret = if let Some(img) = tex.clone() {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite {
                            image: img,
                            rect: Some(Rect::new(16.0, 0.0, 48.0, 32.0)),
                            custom_size: Some(Vec2::splat(34.0)),
                            ..default()
                        },
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan + 0.02),
                    ))
                    .id()
            } else {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite::from_color(green_line, Vec2::splat(20.0)),
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan + 0.02),
                    ))
                    .id()
            };
            let lbl = if let Some(img) = tex.clone() {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite {
                            image: img,
                            rect: Some(Rect::new(1.0, 35.0, 141.0, 48.0)),
                            custom_size: Some(Vec2::new(62.0, 6.0)),
                            ..default()
                        },
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y - 22.0, z_scan + 0.03),
                    ))
                    .id()
            } else {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite::from_color(green_line, Vec2::new(40.0, 4.0)),
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y - 22.0, z_scan + 0.03),
                    ))
                    .id()
            };
            tgt.h_line = Some(h);
            tgt.v_line = Some(v);
            tgt.reticle = Some(ret);
            tgt.label = Some(lbl);
        }

        if !tgt.firing {
            tgt.timer -= dt;
            // Sweep at `RobrocopTargetingSystem.speed = 125 px/s`; arrows/WASD steer!
            let steer = Vec2::new(input.move_x, input.move_y);
            if steer.length_squared() > 0.01 {
                tgt.dir = steer.normalize();
            }
            let dir = tgt.dir;
            tgt.pos += dir * 125.0 * dt;

            // `RobrocopTargetingSystem.Update`: beep + blink `TARGETING.` every 0.333s.
            tgt.beep_timer -= dt;
            if tgt.beep_timer <= 0.0 {
                tgt.beep_timer = 0.333;
                tgt.text_visible = !tgt.text_visible;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }

            // Lock onto nearby Mooks, Satan, and Cages within scanning radius.
            const SCAN_RADIUS: f32 = 34.0;
            for &(cand_e, cand_pos) in &candidates {
                if tgt.locked.len() < 12
                    && !tgt.locked.contains(&cand_e)
                    && cand_pos.distance(tgt.pos) <= SCAN_RADIUS
                {
                    tgt.locked.push(cand_e);
                    let marker = if let Some(img) = tex.clone() {
                        commands
                            .spawn((
                                BrobocopTargetVisual,
                                Sprite {
                                    image: img,
                                    rect: Some(Rect::new(16.0, 0.0, 48.0, 32.0)),
                                    custom_size: Some(Vec2::splat(26.0)),
                                    color: Color::srgb(0.45, 1.0, 0.65),
                                    ..default()
                                },
                                Transform::from_xyz(
                                    cand_pos.x,
                                    cand_pos.y,
                                    z_scan + 0.05 + tgt.locked.len() as f32 * 1e-3,
                                ),
                            ))
                            .id()
                    } else {
                        commands
                            .spawn((
                                BrobocopTargetVisual,
                                Sprite::from_color(green_line, Vec2::splat(16.0)),
                                Transform::from_xyz(cand_pos.x, cand_pos.y, z_scan + 0.05),
                            ))
                            .id()
                    };
                    tgt.lock_markers.push((cand_e, marker));
                    emit_sfx(&mut sfx, Sfx::TargetLock);
                }
            }

            // Sync scan line, crosshair box, label, and locked `[ ]` marker transforms.
            {
                let mut vq = set.p1();
                for h in [tgt.h_line, tgt.v_line, tgt.reticle].into_iter().flatten() {
                    if let Ok((mut tf, _)) = vq.get_mut(h) {
                        tf.translation.x = tgt.pos.x;
                        tf.translation.y = tgt.pos.y;
                    }
                }
                if let Some(lbl) = tgt.label
                    && let Ok((mut tf, mut vis)) = vq.get_mut(lbl)
                {
                    tf.translation.x = tgt.pos.x;
                    tf.translation.y = tgt.pos.y - 22.0;
                    *vis = if tgt.text_visible {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                }
                for &(target_e, marker_e) in &tgt.lock_markers {
                    if let Some(&(_, tpos)) = candidates.iter().find(|&&(e, _)| e == target_e)
                        && let Ok((mut tf, _)) = vq.get_mut(marker_e)
                    {
                        tf.translation.x = tpos.x;
                        tf.translation.y = tpos.y;
                    }
                }
            }

            if tgt.timer <= 0.0 || tgt.pos.distance(player_feet) > 260.0 {
                tgt.firing = true;
                tgt.fire_timer = 0.0;
            }
        } else {
            // `Brobocop.FireSpecial` (`ShootSpecialEnumerator`): hide scanner HUD
            // and rapidly snipe every locked target with lethal Auto-9 rounds!
            for h in [
                tgt.h_line.take(),
                tgt.v_line.take(),
                tgt.reticle.take(),
                tgt.label.take(),
            ]
            .into_iter()
            .flatten()
            {
                commands.entity(h).try_despawn();
            }
            tgt.fire_timer -= dt;
            if tgt.fire_timer <= 0.0 {
                tgt.fire_timer = 0.065;
                let bro_def = active_bro
                    .as_deref()
                    .map(|a| a.0)
                    .unwrap_or(bro_defs::BROS[11]);
                let pimage = sprites.projectile.clone().unwrap_or_default();
                let mut ldef = bro_def.projectile;
                ldef.class = "BulletSeeking";
                ldef.damage = 12;
                ldef.life = 1.1;
                ldef.affect_scenery = false;

                if let Some(next_target) = tgt.locked.first().copied() {
                    tgt.locked.remove(0);
                    if let Some(pos_idx) = tgt
                        .lock_markers
                        .iter()
                        .position(|&(te, _)| te == next_target)
                    {
                        let (_, marker_e) = tgt.lock_markers.remove(pos_idx);
                        commands.entity(marker_e).try_despawn();
                    }
                    let origin = player_feet + Vec2::new(0.0, 9.0);
                    let target_pos = candidates
                        .iter()
                        .find(|&&(e, _)| e == next_target)
                        .map(|&(_, p)| p)
                        .unwrap_or(tgt.pos);
                    let dir = (target_pos - origin).normalize_or_zero();
                    let sign = if dir.x < 0.0 { -1.0 } else { 1.0 };
                    if let Ok((mut p, _, _)) = set.p0().single_mut() {
                        p.facing = sign;
                        p.gun_frame = 3;
                        p.gun_counter = 0.0;
                    }
                    commands.spawn((
                        Bullet {
                            vel: dir * 560.0,
                            life: ldef.life,
                            anim_time: 0.0,
                            def: ldef,
                            pierce_left: 1,
                            hit_cooldown: 0.0,
                        },
                        Sprite {
                            image: pimage,
                            rect: Some(Rect::new(0.0, 0.0, ldef.frame_w, ldef.frame_h)),
                            custom_size: Some(Vec2::new(ldef.draw_w, ldef.draw_h)),
                            flip_x: dir.x < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(origin.x + sign * 10.0, origin.y, Z_BULLET),
                    ));
                    emit_sfx(&mut sfx, Sfx::Rifle);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin + Vec2::new(sign * 10.0, 0.0),
                            facing: sign,
                        },
                    );
                } else {
                    // If fired with zero locks, unleash a quick 5-round seeking fan ahead.
                    if tgt.lock_markers.is_empty() && tgt.timer > 0.0 {
                        let sign = if tgt.dir.x < 0.0 { -1.0 } else { 1.0 };
                        let origin = player_feet + Vec2::new(sign * 10.0, 9.0);
                        for vy in [-80.0_f32, -40.0, 0.0, 40.0, 80.0] {
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(sign * 420.0, vy),
                                    life: 0.85,
                                    anim_time: 0.0,
                                    def: ldef,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: pimage.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, ldef.frame_w, ldef.frame_h)),
                                    custom_size: Some(Vec2::new(ldef.draw_w, ldef.draw_h)),
                                    flip_x: sign < 0.0,
                                    ..default()
                                },
                                Transform::from_xyz(origin.x, origin.y, Z_BULLET),
                            ));
                        }
                        emit_sfx(&mut sfx, Sfx::Rifle);
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::MuzzleFlash {
                                pos: origin,
                                facing: sign,
                            },
                        );
                    }
                    for &(_, marker_e) in &tgt.lock_markers {
                        commands.entity(marker_e).try_despawn();
                    }
                    commands.entity(entity).try_despawn();
                }
            }
        }
    }
}

/// `Brobocop.RunFiring` & `UseFire`: hold-to-charge Auto-9 burst (`3..=35` rounds at 500 px/s).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_auto9_firing(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    rng: &mut u32,
    new_pos: Vec2,
    fire: bool,
    can_fire: bool,
    t: f32,
) {
    // `Brobocop.RunFiring` & `UseFire`:
    // - Hold fire to charge Auto-9 (`0..2.65s`, `AmmoLoading9` -> `AmmoLoadingFinish1`).
    // - Release fire (or quick tap) to unleash a 3..35-round rapid Auto-9 burst
    //   (`burstDelay = 0.0333s`, 1.25x bullet velocity = 500 px/s)!
    let mut shots_now = 0u32;
    if let Some(b) = fb.buffs.as_deref_mut() {
        if fire && b.brobocop_burst_left == 0 {
            if !b.brobocop_charging {
                b.brobocop_charging = true;
                b.brobocop_charge_time = 0.0;
                b.brobocop_charge_ready = false;
                emit_sfx(&mut fb.sfx, Sfx::BrobocopCharge);
            }
            b.brobocop_charge_time = (b.brobocop_charge_time + t).min(2.65);
            if b.brobocop_charge_time >= 2.65 && !b.brobocop_charge_ready {
                b.brobocop_charge_ready = true;
                emit_sfx(&mut fb.sfx, Sfx::BrobocopChargeReady);
            }
        } else if !fire && b.brobocop_charging {
            b.brobocop_charging = false;
            let total = if b.brobocop_charge_time < 0.25 {
                3
            } else {
                ((b.brobocop_charge_time / 0.075).round() as u32).clamp(3, 35)
            };
            b.brobocop_burst_left = total;
            b.brobocop_burst_round = if total >= 15 { 2 } else { 1 };
            b.brobocop_burst_timer = 0.0;
            b.brobocop_charge_time = 0.0;
            b.brobocop_charge_ready = false;
        }
        if b.brobocop_burst_left > 0 && can_fire {
            b.brobocop_burst_timer -= t;
            if b.brobocop_burst_timer <= 0.0 {
                b.brobocop_burst_timer = 0.0333;
                shots_now = b.brobocop_burst_round.min(b.brobocop_burst_left);
                b.brobocop_burst_left -= shots_now;
            }
        }
    } else if fire && (!player.was_fire || input.fire_just_pressed) {
        shots_now = 1;
    }
    for _ in 0..shots_now {
        player.gun_frame = 3;
        player.gun_counter = 0.0;
        let muzzle_y = if player.ducking { 6.0 } else { 8.5 };
        let origin = new_pos + Vec2::new(player.facing * 10.0, muzzle_y);
        let vel = Vec2::new(
            player.facing * (BULLET_SPEED * 1.25),
            spread_next(rng) * 0.7,
        );
        spawn_primary_shot(
            commands,
            origin,
            vel,
            def.projectile,
            1,
            sprites.projectile.clone(),
            Color::WHITE,
            player.facing < 0.0,
        );
        emit_sfx(&mut fb.sfx, Sfx::Rifle);
        emit_vfx(
            &mut fb.vfx,
            VfxEvent::MuzzleFlash {
                pos: origin,
                facing: player.facing,
            },
        );
    }
}
