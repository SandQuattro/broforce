use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use super::SpawnCtx;
use crate::vfx::{
    AnimatedVfx, DUST_ALPHA, DUST_TINT, DebrisParticle, DustKind, MAX_DEBRIS, PlumeTrail, PuffDrag,
    RightAngleShrapnel, SWEAT_GRAVITY, VfxEvent, Z_BACK_FLAME, Z_DUST, Z_VFX, next_unit, next_z,
};

pub(super) fn handle(ctx: &mut SpawnCtx, ev: VfxEvent) -> bool {
    let commands = &mut ctx.commands;
    let sprites = ctx.sprites;
    let shake = &mut ctx.shake;
    let distortion = &mut ctx.distortion;
    let mut active_debris = ctx.active_debris;
    let rng = &mut *ctx.rng;
    let seq = &mut *ctx.seq;
    match ev {
        VfxEvent::DistortionRing { pos } => {
            if let Some(dist) = distortion.as_deref_mut() {
                dist.spawn_blast_wobble(pos);
            }
        }
        VfxEvent::GroundWavePoof {
            pos,
            height_loss,
            giant,
        } => {
            let base_h = if giant { 34.0 } else { 22.0 };
            let h = (base_h - height_loss).max(8.0);
            let w = if giant { 24.0 } else { 18.0 };
            commands.spawn((
                Sprite {
                    image: sprites.smoke.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::new(w, h)),
                    color: Color::srgba(0.86, 0.78, 0.66, 0.85),
                    flip_x: next_unit(rng) > 0.5,
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + h * 0.45, next_z(seq, 1.4)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 13,
                    frame_time: 0.026,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::new((next_unit(rng) * 2.0 - 1.0) * 10.0, 22.0),
                },
            ));
            let chips = if giant { 4 } else { 2 };
            for _ in 0..chips {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ang = std::f32::consts::PI * (0.25 + next_unit(rng) * 0.5);
                let spd = (if giant { 90.0 } else { 55.0 }) + next_unit(rng) * 70.0;
                let life = 0.28 + next_unit(rng) * 0.28;
                commands.spawn((
                    Sprite {
                        image: sprites.dirt_bit_dot.clone(),
                        custom_size: Some(Vec2::splat(3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 4.0, next_z(seq, 1.5)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(1.5),
                        bounce: 0.3,
                    },
                ));
            }
        }
        VfxEvent::Dust {
            kind,
            pos,
            vel,
            flip,
            bloody,
        } => {
            // Prefab `pixelDimensions`, `offset.y`, `frames`, and `frameRate`.
            let (image, side, offset_y, frames, frame_time) = match kind {
                DustKind::Foot => {
                    let idx = ((next_unit(rng) * 3.0) as usize).min(2);
                    (&sprites.foot_poofs[idx], 8.0, 0.0, 8, 0.0334)
                }
                DustKind::Jump => (&sprites.jump_poof, 16.0, 8.0, 8, 0.045),
                DustKind::Land => (&sprites.land_poof, 32.0, 16.0, 12, 0.033),
                DustKind::Dash => (&sprites.dash_poof, 32.0, 16.0, 12, 0.0334),
            };
            let rest = if bloody { 0.0 } else { DUST_TINT };
            commands.spawn((
                Sprite {
                    image: image.clone(),
                    rect: Some(Rect::new(0.0, 0.0, side, side)),
                    custom_size: Some(Vec2::splat(side)),
                    color: Color::srgba(DUST_TINT, rest, rest, DUST_ALPHA),
                    flip_x: flip,
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + offset_y, next_z(seq, Z_DUST - Z_VFX)),
                AnimatedVfx {
                    frame_w: side,
                    frame_h: side,
                    start_frame: 0,
                    frames,
                    frame_time,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel,
                },
                PuffDrag,
            ));
        }
        VfxEvent::AirDashPoof { pos, vel } => {
            let turn = if vel.y != 0.0 { FRAC_PI_2 } else { 0.0 };
            commands.spawn((
                Sprite {
                    image: sprites.air_dash_poof.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(32.0)),
                    color: Color::srgba(DUST_TINT, DUST_TINT, DUST_TINT, DUST_ALPHA),
                    flip_x: vel.x < 0.0,
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.6))
                    .with_rotation(Quat::from_rotation_z(turn)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 9,
                    frame_time: 0.0334,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel,
                },
                PuffDrag,
            ));
        }
        VfxEvent::Sweat { pos, vel } => {
            if active_debris >= MAX_DEBRIS {
                ctx.active_debris = active_debris;
                return true;
            }
            active_debris += 1;
            let mut unit = || next_unit(rng) * 2.0 - 1.0;
            // `Random.insideUnitCircle` and the 2 px radius of `CreateWaterDrip`.
            let r = Vec2::new(unit(), unit()).clamp_length_max(1.0);
            let start = pos + r * Vec2::new(4.0, 2.0) + 2.0 * Vec2::new(unit(), unit());
            let life = 1.0 + next_unit(rng);
            let size = 1.0 + 0.2 * next_unit(rng);
            commands.spawn((
                Sprite {
                    custom_size: Some(Vec2::splat(size)),
                    ..default()
                },
                Transform::from_xyz(start.x, start.y, next_z(seq, 1.5)),
                DebrisParticle {
                    vel: vel * 0.7 + Vec2::new(r.x * 60.0, 60.0 + r.y * 30.0),
                    spin: 0.0,
                    life,
                    max_life: life,
                    half: Vec2::splat(size * 0.5),
                    bounce: 0.35,
                },
                RightAngleShrapnel {
                    angle: 0.0,
                    gravity: SWEAT_GRAVITY,
                },
            ));
        }
        VfxEvent::ProjectilePop { pos, large } => {
            let (image, side, frames) = if large {
                (&sprites.puff_large, 32.0, 5)
            } else {
                (&sprites.puff, 16.0, 4)
            };
            commands.spawn((
                Sprite {
                    image: image.clone(),
                    rect: Some(Rect::new(0.0, 0.0, side, side)),
                    custom_size: Some(Vec2::splat(side)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.6)),
                AnimatedVfx {
                    frame_w: side,
                    frame_h: side,
                    start_frame: 0,
                    frames,
                    frame_time: 0.0334,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::WhitePop { pos } => {
            commands.spawn((
                Sprite {
                    image: sprites.muzzle_flash.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    color: Color::srgba(1.0, 1.0, 1.0, 0.95),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.6)),
                AnimatedVfx {
                    frame_w: 16.0,
                    frame_h: 16.0,
                    start_frame: 0,
                    frames: 4,
                    frame_time: 0.02,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::FlameWallPuff {
            pos,
            dir,
            delay,
            hellish,
        } => {
            let idx = ((next_unit(rng) * 3.0) as usize).min(2);
            let vis = if delay > 0.0 {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            commands.spawn((
                Sprite {
                    image: sprites.flame_wall_puffs[idx].clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(32.0)),
                    flip_x: dir < 0,
                    // `_TintColor` of 1, 0.35, 0.35 instead of 0.5.
                    color: if hellish {
                        Color::srgb(2.0, 0.69, 0.69)
                    } else {
                        Color::WHITE
                    },
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 6.0, next_z(seq, 1.9)),
                vis,
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 20,
                    frame_time: 0.0234,
                    delay,
                    elapsed: 0.0,
                    vel: Vec2::new(dir as f32 * 66.0, 0.0),
                },
            ));
        }
        VfxEvent::TazerSpark { pos } => {
            let way = Vec2::new(next_unit(rng), next_unit(rng)) * 2.0 - 1.0;
            let at = pos + way * 1.5;
            let color = Color::srgb(next_unit(rng), 1.0, 1.0);
            let size = 1.0 + 0.5 * next_unit(rng);
            let energy = 0.5 + 0.5 * next_unit(rng);
            commands.spawn((
                Sprite::from_color(color, Vec2::splat(size)),
                Transform::from_xyz(at.x, at.y, next_z(seq, 2.3)),
                AnimatedVfx {
                    frame_w: 1.0,
                    frame_h: 1.0,
                    start_frame: 0,
                    frames: 1,
                    frame_time: energy * (0.1 + 0.3 * next_unit(rng)),
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::ElectricShock { pos } => {
            let which = (next_unit(rng) * 3.0) as usize % 3;
            let shift = Vec2::new(next_unit(rng), next_unit(rng)) * 2.0 - 1.0;
            let at = pos + shift;
            commands.spawn((
                Sprite {
                    image: sprites.electric_shocks[which].clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    flip_x: next_unit(rng) < 0.5,
                    ..default()
                },
                Transform::from_xyz(at.x, at.y, next_z(seq, 1.9)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 16,
                    frame_time: 0.0225,
                    delay: next_unit(rng) * 0.02,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::WhiteFlash { pos } => {
            commands.spawn((
                Sprite {
                    image: sprites.white_flash.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 48.0, 48.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.65)),
                AnimatedVfx {
                    frame_w: 48.0,
                    frame_h: 48.0,
                    start_frame: 0,
                    frames: 10,
                    frame_time: 0.02223,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::TearGas { pos, in_front } => {
            let [light, dark] = &sprites.tear_gas;
            let is_light = in_front || next_unit(rng) < 0.5;
            let (lift, z, color) = if in_front {
                (14.0, 2.65, Color::srgb(0.657, 0.777, 0.941))
            } else {
                (8.0, Z_BACK_FLAME - Z_VFX, Color::srgb(0.292, 0.452, 0.64))
            };
            commands.spawn((
                Sprite {
                    image: if is_light { light } else { dark }.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    flip_x: next_unit(rng) < 0.5,
                    color,
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + lift, next_z(seq, z)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 27,
                    frame_time: 0.02,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::FreezeSpreadPuff { pos } => {
            commands.spawn((
                Sprite {
                    image: sprites.demolition_freeze_puff.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 8.0, next_z(seq, 1.9)),
                AnimatedVfx {
                    frame_w: 16.0,
                    frame_h: 16.0,
                    start_frame: 0,
                    frames: 8,
                    frame_time: 0.045,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::TargettingWavePuff {
            pos,
            dir_col,
            dir_row,
        } => {
            let angle = if dir_row < 0 {
                std::f32::consts::PI
            } else if dir_col > 0 {
                -std::f32::consts::FRAC_PI_2
            } else if dir_col < 0 {
                std::f32::consts::FRAC_PI_2
            } else {
                0.0
            };
            commands.spawn((
                Sprite {
                    image: sprites.targetting_wave.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 64.0)),
                    custom_size: Some(Vec2::new(16.0, 64.0)),
                    // `ExplosionTargettingWave` material uses `_TintColor = (0.5, 0.5, 0.5, 0.08235)`
                    // with Unity's 2× Particles shader -> effective alpha `~0.165`.
                    color: Color::srgba(1.0, 1.0, 1.0, 0.165),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.9))
                    .with_rotation(Quat::from_rotation_z(angle)),
                AnimatedVfx {
                    frame_w: 16.0,
                    frame_h: 64.0,
                    start_frame: 0,
                    frames: 32,
                    frame_time: 0.011,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::Plumes { pos, count, speed } => {
            let n = count.max(1) as usize;
            for i in 0..n {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let frac = (i as f32 + 0.5) / n as f32;
                let ang = std::f32::consts::PI * (0.14 + frac * 0.72)
                    + (next_unit(rng) * 2.0 - 1.0) * 0.14;
                let spd = speed * (0.85 + next_unit(rng) * 0.30);
                let life = 0.45 + next_unit(rng) * 0.30;
                commands.spawn((
                    Sprite {
                        image: sprites.spark_fire_1.clone(),
                        custom_size: Some(Vec2::splat(3.5)),
                        color: Color::srgb(1.0, 0.85, 0.25),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.1)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(2.0),
                        bounce: 0.3,
                    },
                    PlumeTrail {
                        timer: 0.0,
                        interval: 0.024,
                    },
                ));
            }
        }
        VfxEvent::ElectricSparks { pos } => {
            for i in 0..8 {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ang = next_unit(rng) * std::f32::consts::TAU;
                let spd = 85.0 + next_unit(rng) * 110.0;
                let img = if i % 2 == 0 {
                    sprites.spark_blue_1.clone()
                } else {
                    sprites.spark_blue_2.clone()
                };
                let life = 0.22 + next_unit(rng) * 0.25;
                commands.spawn((
                    Sprite {
                        image: img,
                        custom_size: Some(Vec2::splat(3.5)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.6)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd + 35.0),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(1.5),
                        bounce: 0.45,
                    },
                ));
            }
        }
        VfxEvent::Explosion { pos, radius } => {
            let scale = (radius / 36.0).clamp(0.65, 1.85);
            if let Some(s) = shake.as_deref_mut() {
                s.add((radius / 48.0).clamp(0.35, 0.95));
            }
            if radius >= 44.0
                && let Some(dist) = distortion.as_deref_mut()
            {
                dist.spawn_blast_wobble(pos);
            }
            // Central large fireball (`ExplosionBallLarge`: frames 1..32, starting
            // on the bright white flash rather than the black silhouette f0).
            commands.spawn((
                Sprite {
                    image: sprites.explosion_large.clone(),
                    rect: Some(Rect::new(64.0, 0.0, 128.0, 64.0)),
                    custom_size: Some(Vec2::splat(64.0 * scale)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.0)),
                AnimatedVfx {
                    frame_w: 64.0,
                    frame_h: 64.0,
                    start_frame: 1,
                    frames: 31,
                    frame_time: 0.017,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
            // Orbiting secondary fireballs (`ExplosionSmallBall`: frames 1..20).
            let puff_count = if radius >= 44.0 { 6 } else { 3 };
            for i in 0..puff_count {
                let ang =
                    (i as f32 / puff_count as f32) * std::f32::consts::TAU + next_unit(rng) * 0.9;
                let dist = radius * (0.25 + next_unit(rng) * 0.42);
                let off = Vec2::new(ang.cos(), ang.sin()) * dist;
                let delay = 0.02 + next_unit(rng) * 0.09;
                commands.spawn((
                    Sprite {
                        image: sprites.explosion_small.clone(),
                        rect: Some(Rect::new(32.0, 0.0, 64.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0 * scale.min(1.35))),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + off.x, pos.y + off.y, next_z(seq, 2.2)),
                    Visibility::Hidden,
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 1,
                        frames: 19,
                        frame_time: 0.02,
                        delay,
                        elapsed: 0.0,
                        vel: Vec2::new(off.x * 0.6, 18.0),
                    },
                ));
            }
            // Rising dark smoke puffs (`smoke1`: 13 frames of 32x32).
            let smoke_count = if radius >= 44.0 { 5 } else { 3 };
            for _ in 0..smoke_count {
                let ox = (next_unit(rng) * 2.0 - 1.0) * radius * 0.5;
                let oy = (next_unit(rng) * 2.0 - 1.0) * radius * 0.35;
                let delay = 0.05 + next_unit(rng) * 0.12;
                commands.spawn((
                    Sprite {
                        image: sprites.smoke.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(28.0 + next_unit(rng) * 16.0)),
                        color: Color::srgba(1.0, 1.0, 1.0, 0.85),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(seq, 0.8)),
                    Visibility::Hidden,
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 13,
                        frame_time: 0.038,
                        delay,
                        elapsed: 0.0,
                        vel: Vec2::new(ox * 0.5, 30.0 + next_unit(rng) * 25.0),
                    },
                ));
            }
            // `EffectsController.CreateSparkShower` (`BarrelBlock.Explode`: 45..70
            // hot yellow→orange→red sparks bursting from the blast core).
            let spark_count = if radius >= 44.0 { 55 } else { 28 };
            for i in 0..spark_count {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ang = next_unit(rng) * std::f32::consts::TAU;
                let spd = 70.0 + next_unit(rng) * 210.0;
                let red_t = (1.0 - next_unit(rng)) * 0.6;
                let col = Color::srgb(1.0, 1.0 - red_t * 0.82, 0.30 * (1.0 - red_t));
                let img = if i % 2 == 0 {
                    sprites.spark_fire_1.clone()
                } else {
                    sprites.spark_fire_2.clone()
                };
                let life = 0.28 + next_unit(rng) * 0.55;
                let ox = (next_unit(rng) * 2.0 - 1.0) * 6.0;
                let oy = (next_unit(rng) * 2.0 - 1.0) * 6.0;
                commands.spawn((
                    Sprite {
                        image: img,
                        custom_size: Some(Vec2::splat(2.5 + next_unit(rng) * 1.2)),
                        color: col,
                        ..default()
                    },
                    Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(seq, 2.35)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd + 115.0),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(1.2),
                        bounce: 0.55,
                    },
                ));
            }
            // `EffectsController.CreatePlumes` (`BarrelBlock.Explode`: 3 fast arcing
            // smoke-plume trails flung upward leaving `PlumePuffAnim` fire→smoke clouds).
            let plume_count = if radius >= 44.0 { 3 } else { 2 };
            for i in 0..plume_count {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let frac = (i as f32 + 0.5) / plume_count as f32;
                let ang = std::f32::consts::PI * (0.18 + frac * 0.64)
                    + (next_unit(rng) * 2.0 - 1.0) * 0.14;
                let spd = (if radius >= 44.0 { 260.0 } else { 200.0 }) + next_unit(rng) * 70.0;
                let life = 0.42 + next_unit(rng) * 0.28;
                commands.spawn((
                    Sprite {
                        image: sprites.spark_fire_1.clone(),
                        custom_size: Some(Vec2::splat(3.5)),
                        color: Color::srgb(1.0, 0.85, 0.25),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.1)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(2.0),
                        bounce: 0.3,
                    },
                    PlumeTrail {
                        timer: 0.0,
                        interval: 0.026,
                    },
                ));
            }
            // Baseline flying dirt & grass chunks (even for mid-air blasts; carved
            // tiles also emit per-tile `BlockDestroyed` showers of 24-25 particles).
            let chunks = if radius >= 44.0 { 14 } else { 8 };
            for i in 0..chunks {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ang = std::f32::consts::PI * (0.08 + next_unit(rng) * 0.84);
                let spd = 95.0 + next_unit(rng) * 200.0;
                let (img, rect, sz) = if i % 4 == 0 {
                    (sprites.grass_shrapnel.clone(), None, Vec2::new(8.0, 4.0))
                } else if i % 2 == 0 {
                    let col = ((next_unit(rng) * 4.0) as usize).min(3) as f32;
                    let row = if next_unit(rng) < 0.65 { 0.0 } else { 1.0 };
                    (
                        sprites.dirt_bit_1.clone(),
                        Some(Rect::new(
                            col * 4.0,
                            row * 4.0,
                            (col + 1.0) * 4.0,
                            (row + 1.0) * 4.0,
                        )),
                        Vec2::splat(4.5),
                    )
                } else {
                    (sprites.dirt_shrapnel.clone(), None, Vec2::splat(4.5))
                };
                let life = 0.55 + next_unit(rng) * 0.70;
                commands.spawn((
                    Sprite {
                        image: img,
                        rect,
                        custom_size: Some(sz),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.4)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                        spin: (next_unit(rng) * 2.0 - 1.0) * 18.0,
                        life,
                        max_life: life,
                        half: sz * 0.4,
                        bounce: 0.4,
                    },
                ));
            }
        }
        _ => return false,
    }
    ctx.active_debris = active_debris;
    true
}
