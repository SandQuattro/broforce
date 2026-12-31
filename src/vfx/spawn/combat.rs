use bevy::prelude::*;

use super::SpawnCtx;
use crate::vfx::{
    AnimatedVfx, BlockDebrisKind, DebrisParticle, GridSheet, MAX_DEBRIS, RightAngleShrapnel,
    VfxEvent, Z_BACK_FLAME, Z_VFX, next_unit, next_z,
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
        VfxEvent::BlockDestroyed {
            pos,
            kind,
            blast_origin,
        } => {
            // Exact `Block.EffectsDestroyed` (`25` dirt/stone particles: dust dots +
            // 4x4 dirt/boulder chunks) and `BridgeBlock.EffectsDestroyed` (`24` wood
            // splinters) per carved tile!
            let away = (pos - blast_origin).normalize_or_zero();
            match kind {
                BlockDebrisKind::Wood => {
                    for _ in 0..24 {
                        if active_debris >= MAX_DEBRIS {
                            break;
                        }
                        active_debris += 1;
                        let ox = (next_unit(rng) * 2.0 - 1.0) * 9.0;
                        let oy = (next_unit(rng) * 2.0 - 1.0) * 9.0;
                        let ang = std::f32::consts::PI * (0.08 + next_unit(rng) * 0.84);
                        let spd = 85.0 + next_unit(rng) * 170.0;
                        let life = 0.55 + next_unit(rng) * 0.65;
                        let w = 6.0 + next_unit(rng) * 3.0;
                        commands.spawn((
                            Sprite {
                                image: sprites.wood_shrapnel.clone(),
                                custom_size: Some(Vec2::new(w, 4.0)),
                                ..default()
                            },
                            Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(seq, 1.35)),
                            DebrisParticle {
                                vel: Vec2::new(
                                    ang.cos() * spd + away.x * 75.0,
                                    ang.sin() * spd + away.y * 45.0 + 35.0,
                                ),
                                spin: (next_unit(rng) * 2.0 - 1.0) * 22.0,
                                life,
                                max_life: life,
                                half: Vec2::new(3.0, 2.0),
                                bounce: 0.42,
                            },
                        ));
                    }
                }
                BlockDebrisKind::Dirt | BlockDebrisKind::Stone => {
                    let stone = kind == BlockDebrisKind::Stone;
                    for i in 0..25 {
                        if active_debris >= MAX_DEBRIS {
                            break;
                        }
                        active_debris += 1;
                        let ox = (next_unit(rng) * 2.0 - 1.0) * 6.0;
                        let oy = (next_unit(rng) * 2.0 - 1.0) * 6.0;
                        let ang = next_unit(rng) * std::f32::consts::TAU;
                        let is_dot = i < 10;
                        let spd = if is_dot {
                            105.0 + next_unit(rng) * 185.0
                        } else {
                            75.0 + next_unit(rng) * 155.0
                        };
                        let (img, rect, sz, tint) = if is_dot {
                            (
                                sprites.dirt_bit_dot.clone(),
                                None,
                                Vec2::splat(2.5),
                                if stone {
                                    Color::srgb(0.68, 0.70, 0.74)
                                } else {
                                    Color::WHITE
                                },
                            )
                        } else if i < 13 && stone {
                            let cell = ((next_unit(rng) * 16.0) as usize).min(15);
                            let gx = (cell % 4) as f32 * 8.0;
                            let gy = (cell / 4) as f32 * 8.0;
                            (
                                sprites.boulder_gibs.clone(),
                                Some(Rect::new(gx, gy, gx + 8.0, gy + 8.0)),
                                Vec2::splat(6.5),
                                Color::WHITE,
                            )
                        } else if i < 13 {
                            (
                                sprites.grass_shrapnel.clone(),
                                None,
                                Vec2::new(7.0, 3.5),
                                Color::WHITE,
                            )
                        } else {
                            let col = ((next_unit(rng) * 4.0) as usize).min(3) as f32;
                            let row = if next_unit(rng) < 0.65 { 0.0 } else { 1.0 };
                            let sheet = if i % 2 == 0 {
                                sprites.dirt_bit_1.clone()
                            } else {
                                sprites.dirt_bit_2.clone()
                            };
                            (
                                sheet,
                                Some(Rect::new(
                                    col * 4.0,
                                    row * 4.0,
                                    (col + 1.0) * 4.0,
                                    (row + 1.0) * 4.0,
                                )),
                                Vec2::splat(4.5),
                                if stone {
                                    Color::srgb(0.66, 0.68, 0.72)
                                } else {
                                    Color::WHITE
                                },
                            )
                        };
                        let life = if is_dot {
                            0.40 + next_unit(rng) * 0.45
                        } else {
                            0.65 + next_unit(rng) * 0.75
                        };
                        commands.spawn((
                            Sprite {
                                image: img,
                                rect,
                                custom_size: Some(sz),
                                color: tint,
                                ..default()
                            },
                            Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(seq, 1.4)),
                            DebrisParticle {
                                vel: Vec2::new(
                                    ang.cos() * spd + away.x * 85.0,
                                    ang.sin().abs() * spd * 0.85 + away.y * 50.0 + 40.0,
                                ),
                                spin: if is_dot {
                                    0.0
                                } else {
                                    (next_unit(rng) * 2.0 - 1.0) * 18.0
                                },
                                life,
                                max_life: life,
                                half: sz * 0.4,
                                bounce: if is_dot { 0.25 } else { 0.40 },
                            },
                        ));
                    }
                }
            }
        }
        VfxEvent::NoisyBeamSegment { pos, frame_time } => {
            // `NoisyCricket.RunBeam` (`Noisy Cricket Beam`: 16x8, 9 frames vibrating
            // cyan sine-wave beam) + `RunCricketEffects` blue electric sparks.
            commands.spawn((
                Sprite {
                    image: sprites.noisy_beam.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 8.0)),
                    custom_size: Some(Vec2::new(16.0, 10.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.35)),
                AnimatedVfx {
                    frame_w: 16.0,
                    frame_h: 8.0,
                    start_frame: 0,
                    frames: 9,
                    frame_time: frame_time.clamp(0.018, 0.055),
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
            for i in 0..2 {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ang = next_unit(rng) * std::f32::consts::TAU;
                let spd = 35.0 + next_unit(rng) * 75.0;
                let img = if i % 2 == 0 {
                    sprites.spark_blue_1.clone()
                } else {
                    sprites.spark_blue_2.clone()
                };
                let life = 0.16 + next_unit(rng) * 0.22;
                commands.spawn((
                    Sprite {
                        image: img,
                        custom_size: Some(Vec2::splat(3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.4)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(1.2),
                        bounce: 0.4,
                    },
                ));
            }
        }
        VfxEvent::NoisyMuzzleKick { pos, facing } => {
            // `Brononymous.FireWeapon`: rumbleAmountPerShot = 0.80 + crisp cyan
            // plasma discharge pop at the tiny silver pistol barrel.
            if let Some(s) = shake.as_deref_mut() {
                s.add(0.42);
            }
            commands.spawn((
                Sprite {
                    image: sprites.noisy_ball.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(22.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 2.0, pos.y, next_z(seq, 2.55)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 7,
                    frame_time: 0.02,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
            for i in 0..5 {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let spread = (next_unit(rng) * 2.0 - 1.0) * 1.1;
                let spd = 90.0 + next_unit(rng) * 130.0;
                let img = if i % 2 == 0 {
                    sprites.spark_blue_1.clone()
                } else {
                    sprites.spark_blue_2.clone()
                };
                let life = 0.18 + next_unit(rng) * 0.22;
                commands.spawn((
                    Sprite {
                        image: img,
                        custom_size: Some(Vec2::splat(3.2)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.5)),
                    DebrisParticle {
                        vel: Vec2::new(facing * spread.cos() * spd, spread.sin() * spd + 30.0),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(1.2),
                        bounce: 0.45,
                    },
                ));
            }
        }
        VfxEvent::NoisyExplosion { pos, radius } => {
            // `NoisyCricket.MakeEffects`: huge camera shake (`0.9`), expanding
            // `Noisy Cricket Ball` plasma ring + outer distortion shockwave +
            // 6x `flame_blue` electric blue plasma fireballs + smoke + blue sparks!
            if let Some(s) = shake.as_deref_mut() {
                s.add(0.88);
            }
            if let Some(dist) = distortion.as_deref_mut() {
                dist.spawn_noisy_wobble(pos);
            }
            let scale = (radius / 28.0).clamp(0.85, 1.6);
            // Core blinding white-to-cyan expanding shockwave orb (`Noisy Cricket Ball`).
            commands.spawn((
                Sprite {
                    image: sprites.noisy_ball.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(44.0 * scale)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.3)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 7,
                    frame_time: 0.0333,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
            // Outer sonic shockwave ring (`Quick Distortion Wobble` / `CreateExplosionRangePop`).
            commands.spawn((
                Sprite {
                    image: sprites.noisy_ball.clone(),
                    rect: Some(Rect::new(64.0, 0.0, 96.0, 32.0)),
                    custom_size: Some(Vec2::splat(68.0 * scale)),
                    color: Color::srgba(0.65, 0.95, 1.0, 0.78),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.25)),
                Visibility::Hidden,
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 2,
                    frames: 5,
                    frame_time: 0.034,
                    delay: 0.035,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
            // 6x `flame_blue` electric blue plasma fireballs (`fire1`/`fire2`/`fire3` x2).
            for i in 0..6 {
                let ang = (i as f32 / 6.0) * std::f32::consts::TAU + next_unit(rng) * 0.65;
                let dist = radius * (0.2 + next_unit(rng) * 0.35);
                let off = Vec2::new(ang.cos(), ang.sin()) * dist;
                let delay = 0.03 + next_unit(rng) * 0.14;
                commands.spawn((
                    Sprite {
                        image: sprites.flame_blue.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat((28.0 + next_unit(rng) * 10.0) * scale)),
                        flip_x: next_unit(rng) > 0.5,
                        ..default()
                    },
                    Transform::from_xyz(pos.x + off.x, pos.y + off.y, next_z(seq, 2.15)),
                    Visibility::Hidden,
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 10,
                        frame_time: 0.0334,
                        delay,
                        elapsed: 0.0,
                        vel: Vec2::new(off.x * 1.4, 24.0 + off.y * 1.1),
                    },
                ));
            }
            // Rising smoke puffs (`smoke1` / `smoke2`).
            for _ in 0..3 {
                let ox = (next_unit(rng) * 2.0 - 1.0) * radius * 0.35;
                let oy = (next_unit(rng) * 2.0 - 1.0) * radius * 0.25;
                let delay = 0.05 + next_unit(rng) * 0.1;
                commands.spawn((
                    Sprite {
                        image: sprites.smoke.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(26.0 + next_unit(rng) * 10.0)),
                        color: Color::srgba(0.85, 0.95, 1.0, 0.78),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(seq, 0.85)),
                    Visibility::Hidden,
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 13,
                        frame_time: 0.035,
                        delay,
                        elapsed: 0.0,
                        vel: Vec2::new(ox * 1.1, 34.0 + next_unit(rng) * 22.0),
                    },
                ));
            }
            // 14x electric blue sparks (`SparkBitBlueFire` / `SparkBitBlueFire 2`)
            // + terrain debris chunks.
            for i in 0..14 {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ang = next_unit(rng) * std::f32::consts::TAU;
                let spd = 120.0 + next_unit(rng) * 140.0;
                let img = if i % 2 == 0 {
                    sprites.spark_blue_1.clone()
                } else {
                    sprites.spark_blue_2.clone()
                };
                let life = 0.35 + next_unit(rng) * 0.45;
                commands.spawn((
                    Sprite {
                        image: img,
                        custom_size: Some(Vec2::splat(3.5)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.5)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd + 55.0),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(1.5),
                        bounce: 0.5,
                    },
                ));
            }
        }
        VfxEvent::ShellCasing { pos, facing } => {
            // `Brominator.FireWeapon`: ejected spinning brass minigun shells.
            if active_debris < MAX_DEBRIS {
                active_debris += 1;
                let life = 0.55 + next_unit(rng) * 0.45;
                commands.spawn((
                    Sprite {
                        image: sprites.shell_casing.clone(),
                        custom_size: Some(Vec2::new(4.0, 2.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.3)),
                    DebrisParticle {
                        vel: Vec2::new(
                            -facing * (35.0 + next_unit(rng) * 45.0),
                            60.0 + next_unit(rng) * 55.0,
                        ),
                        spin: (next_unit(rng) * 2.0 - 1.0) * 24.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(1.2),
                        bounce: 0.45,
                    },
                ));
            }
        }
        VfxEvent::RambroShellCasing { pos, facing } => {
            // Exact `Rambro.FireWeapon` + `MachineGunShell` (`Shrapnel.cs`):
            // CreateShrapnel(bulletShell, x - 15*dir, y + 3, 1, 30, 1, -80*dir, 170)
            // -> gravity 500 px/s², life 2.0..3.0 s, bounceM 0.4, 90° snap spin.
            if active_debris < MAX_DEBRIS {
                active_debris += 1;
                let life = 2.0 + next_unit(rng);
                let ang = next_unit(rng) * std::f32::consts::TAU;
                let ox = ang.cos();
                let oy = ang.sin();
                let vx = -facing * 80.0 + ox * 30.0;
                let vy = 170.0 + oy * 30.0;
                let spin_deg = -vx.signum() * (200.0 + next_unit(rng) * 300.0);
                commands.spawn((
                    Sprite {
                        image: sprites.shell_casing.clone(),
                        custom_size: Some(Vec2::new(3.0, 1.5)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(seq, 1.3)),
                    DebrisParticle {
                        vel: Vec2::new(vx, vy),
                        spin: spin_deg.to_radians(),
                        life,
                        max_life: life,
                        half: Vec2::splat(1.0),
                        bounce: 0.4,
                    },
                    RightAngleShrapnel {
                        angle: 0.0,
                        gravity: 500.0,
                    },
                ));
            }
        }
        VfxEvent::RedWarningPulse { pos } => {
            // `Puff Warning Puff`: `puff_WarningRed Bigger` 32×32, 6 frames @ 0.025 s.
            commands.spawn((
                Sprite {
                    image: sprites.red_warning.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(32.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.7)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 6,
                    frame_time: 0.025,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::RedWarningDiamond { pos, vel } => {
            let size = Vec2::splat(64.0);
            commands.spawn((
                Sprite {
                    image: sprites.red_warning_diamond.clone(),
                    rect: Some(Rect::from_corners(Vec2::ZERO, size)),
                    custom_size: Some(size),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.7)),
                AnimatedVfx {
                    frame_w: size.x,
                    frame_h: size.y,
                    start_frame: 0,
                    frames: 7,
                    frame_time: 0.025,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel,
                },
            ));
        }
        VfxEvent::UndeadRise { pos } => {
            // `Undead Revive Warning Puff`: 32×64, 19 frames.
            let size = Vec2::new(32.0, 64.0);
            commands.spawn((
                Sprite {
                    image: sprites.undead_puff.clone(),
                    rect: Some(Rect::from_corners(Vec2::ZERO, size)),
                    custom_size: Some(size),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 30.0, next_z(seq, 2.65)),
                AnimatedVfx {
                    frame_w: size.x,
                    frame_h: size.y,
                    start_frame: 0,
                    frames: 19,
                    frame_time: 0.0334,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::Magic { pos, vel } => {
            // `SummonMagicParticles`: 8×8, 16 frames in the life of the particle.
            let life = 0.5 + 0.2 * next_unit(rng);
            commands.spawn((
                Sprite {
                    image: sprites.magic.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.3)),
                AnimatedVfx {
                    frame_w: 8.0,
                    frame_h: 8.0,
                    start_frame: 0,
                    frames: 16,
                    frame_time: life / 16.0,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel,
                },
                GridSheet { cols: 8 },
            ));
        }
        VfxEvent::SlimeTrail { pos } => {
            // `SlimeTrailParticles1` and `2`: 8×8, 16 frames in the life of the
            // particle.
            let look = usize::from(next_unit(rng) > 0.5);
            let life = (0.4 + 0.1 * next_unit(rng)) * 0.7;
            commands.spawn((
                Sprite {
                    image: sprites.slime_trail[look].clone(),
                    rect: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.15)),
                AnimatedVfx {
                    frame_w: 8.0,
                    frame_h: 8.0,
                    start_frame: 0,
                    frames: 16,
                    frame_time: life / 16.0,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
                GridSheet { cols: 4 },
            ));
        }
        VfxEvent::BackFlame { pos } | VfxEvent::ThroatFlame { pos } => {
            // `FlameBGParticles1` to `4`: 16×16, 16 frames in the life of the
            // particle, which rises from rest at 35 px/s².
            let look = ((next_unit(rng) * 4.0) as usize).min(3);
            let life = 0.5 + 0.2 * next_unit(rng);
            let z = match ev {
                VfxEvent::ThroatFlame { .. } => crate::flame_worm::Z_WORM + 0.2,
                _ => Z_BACK_FLAME,
            };
            commands.spawn((
                Sprite {
                    image: sprites.back_flames[look].clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, z - Z_VFX)),
                AnimatedVfx {
                    frame_w: 16.0,
                    frame_h: 16.0,
                    start_frame: 0,
                    frames: 16,
                    frame_time: life / 16.0,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::new(0.0, 35.0 * life / 2.0),
                },
                GridSheet { cols: 4 },
            ));
        }
        VfxEvent::SlimePop { pos } => {
            // `ExplosionSlime Small`.
            commands.spawn((
                Sprite {
                    image: sprites.slime_pop.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.3)),
                AnimatedVfx {
                    frame_w: 16.0,
                    frame_h: 16.0,
                    start_frame: 0,
                    frames: 14,
                    frame_time: 0.0333,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::SlimeBlast { pos } => {
            // `ExplosionSlime`.
            commands.spawn((
                Sprite {
                    image: sprites.slime_blast.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                    custom_size: Some(Vec2::splat(48.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 16.0, next_z(seq, 2.3)),
                AnimatedVfx {
                    frame_w: 64.0,
                    frame_h: 64.0,
                    start_frame: 0,
                    frames: 14,
                    frame_time: 0.0333,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::PuffRing { pos } | VfxEvent::PuffDisappear { pos } => {
            // Image, side, frames, and delay.
            let ring = |delay| (&sprites.puff_ring, 32.0, 8, delay);
            let puffs = if matches!(ev, VfxEvent::PuffRing { .. }) {
                vec![ring(0.0)]
            } else {
                vec![(&sprites.puff_disappear, 16.0, 14, 0.0), ring(0.25)]
            };
            for (image, side, frames, delay) in puffs {
                commands.spawn((
                    Sprite {
                        image: image.clone(),
                        rect: Some(Rect::new(0.0, 0.0, side, side)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.3)),
                    if delay > 0.0 {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    },
                    AnimatedVfx {
                        frame_w: side,
                        frame_h: side,
                        start_frame: 0,
                        frames,
                        frame_time: 0.0334,
                        delay,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
        }
        VfxEvent::Dots {
            color,
            pos,
            spread,
            force,
            vel,
            count,
        } => {
            for _ in 0..usize::from(count).min(MAX_DEBRIS.saturating_sub(active_debris)) {
                active_debris += 1;
                let way = Vec2::new(next_unit(rng), next_unit(rng)) * 2.0 - 1.0;
                let at = pos + way * spread;
                let life = 0.5 + 0.5 * next_unit(rng);
                let size = 1.0 + 0.5 * next_unit(rng);
                commands.spawn((
                    Sprite::from_color(color, Vec2::splat(size)),
                    Transform::from_xyz(at.x, at.y, next_z(seq, 1.15)),
                    DebrisParticle {
                        vel: vel + way * force,
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(0.5),
                        bounce: 0.35,
                    },
                ));
            }
        }
        VfxEvent::FlashBangPuff { pos } => {
            // `ExplosionPuffWhite` (`WhiteBallsExplosion`, 40×64, 21 frames @ 0.02223 s).
            commands.spawn((
                Sprite {
                    image: sprites.flashbang_puff.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 40.0, 64.0)),
                    custom_size: Some(Vec2::new(40.0, 64.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 8.0, next_z(seq, 2.65)),
                AnimatedVfx {
                    frame_w: 40.0,
                    frame_h: 64.0,
                    start_frame: 0,
                    frames: 21,
                    frame_time: 0.02223,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::PlasmaTrail { pos } => {
            // Ellen Ripbro (`PlasmaBullet`, `MeshRenderer.m_Enabled = False`):
            // crisp cyan pulse-rifle tracer bolt + spark.
            if active_debris < MAX_DEBRIS {
                active_debris += 1;
                let life = 0.1 + next_unit(rng) * 0.08;
                commands.spawn((
                    Sprite {
                        image: sprites.spark_blue_1.clone(),
                        custom_size: Some(Vec2::new(8.0, 3.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.3)),
                    DebrisParticle {
                        vel: Vec2::new(0.0, (next_unit(rng) - 0.5) * 18.0),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(1.0),
                        bounce: 0.1,
                    },
                ));
            }
        }
        VfxEvent::RocketSmoke { pos } => {
            // `Rocket.RunSmokeTrail`: billowing smoke puffs behind RPG / DrunkRocket / RemoteRocket.
            commands.spawn((
                Sprite {
                    image: sprites.smoke.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(13.0 + next_unit(rng) * 5.0)),
                    color: Color::srgba(0.95, 0.92, 0.85, 0.72),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 0.75)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 13,
                    frame_time: 0.028,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::new((next_unit(rng) * 2.0 - 1.0) * 14.0, 14.0),
                },
            ));
        }
        _ => return false,
    }
    ctx.active_debris = active_debris;
    true
}
