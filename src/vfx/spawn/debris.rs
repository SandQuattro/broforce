use bevy::prelude::*;

use super::SpawnCtx;
use crate::assets::decor_prefabs::Bits;
use crate::gore::RED;
use crate::vfx::{
    AnimatedVfx, BeamFade, DebrisParticle, MAX_DEBRIS, METAL_SHARDS, VfxEvent, next_unit, next_z,
    throw_bit,
};

pub(super) fn handle(ctx: &mut SpawnCtx, ev: VfxEvent) {
    let commands = &mut ctx.commands;
    let sprites = ctx.sprites;
    let shake = &mut ctx.shake;
    let mut active_debris = ctx.active_debris;
    let rng = &mut *ctx.rng;
    let seq = &mut *ctx.seq;
    match ev {
        VfxEvent::BloodBurst { pos, count, big } => {
            if let Some(s) = shake.as_deref_mut() {
                s.add(if big { 0.38 } else { 0.16 });
            }
            let scale = if big { 1.35 } else { 1.0 };
            // Original `BloodSprayExplode1`: 8 frames of 32x32.
            commands.spawn((
                Sprite {
                    image: sprites.blood_explode.clone(),
                    color: RED,
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(32.0 * scale)),
                    flip_x: next_unit(rng) > 0.5,
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.6)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 8,
                    frame_time: 0.032,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
            let gibs = if big { 7 } else { 4 };
            for i in 0..(count as usize + gibs) {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ang = std::f32::consts::PI * (0.08 + next_unit(rng) * 0.84);
                let spd = 80.0 + next_unit(rng) * 185.0;
                let is_gib = i < gibs;
                // `FleshBitSmall1/2` (16x16 = 4x4 of 4x4), `FleshBitMedium1`
                // (32x32 = 4x4 of 8x8), and `FleshBitSmall3` (8x8 = 4x4 of 2x2)
                // are 4x4 gore animation sheets; slice one flying chunk cell
                // from rows 0..2 instead of rendering the whole 16-cell sheet.
                let col = ((next_unit(rng) * 4.0) as usize).min(3) as f32;
                let row = if next_unit(rng) < 0.65 { 0.0 } else { 1.0 };
                let (img, rect, sz) = if is_gib {
                    match i % 4 {
                        0 => (
                            sprites.flesh_bit_1.clone(),
                            Some(Rect::new(
                                col * 4.0,
                                row * 4.0,
                                (col + 1.0) * 4.0,
                                (row + 1.0) * 4.0,
                            )),
                            Vec2::splat(5.0),
                        ),
                        1 => (
                            sprites.flesh_bit_2.clone(),
                            Some(Rect::new(
                                col * 4.0,
                                row * 4.0,
                                (col + 1.0) * 4.0,
                                (row + 1.0) * 4.0,
                            )),
                            Vec2::splat(5.0),
                        ),
                        2 if big => (
                            sprites.flesh_bit_med.clone(),
                            Some(Rect::new(
                                col * 8.0,
                                row * 8.0,
                                (col + 1.0) * 8.0,
                                (row + 1.0) * 8.0,
                            )),
                            Vec2::splat(8.0),
                        ),
                        _ => (
                            sprites.flesh_bit.clone(),
                            Some(Rect::new(
                                col * 2.0,
                                row * 2.0,
                                (col + 1.0) * 2.0,
                                (row + 1.0) * 2.0,
                            )),
                            Vec2::splat(3.5),
                        ),
                    }
                } else {
                    (sprites.blood_drop.clone(), None, Vec2::splat(3.5))
                };
                let life = 0.65 + next_unit(rng) * 0.7;
                commands.spawn((
                    Sprite {
                        image: img,
                        rect,
                        custom_size: Some(sz),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.2)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                        spin: if is_gib {
                            (next_unit(rng) * 2.0 - 1.0) * 16.0
                        } else {
                            0.0
                        },
                        life,
                        max_life: life,
                        half: Vec2::splat(2.0),
                        bounce: if is_gib { 0.35 } else { 0.15 },
                    },
                ));
            }
        }
        VfxEvent::GibSplat { pos, vel } => {
            // `TestVanDammeAnim.CreateGibEffects`: blood burst + flying spinning
            // flesh chunks (`FleshBitSmall1/2/3`, `FleshBitMedium1`) + blood fountain.
            if let Some(s) = shake.as_deref_mut() {
                s.add(0.24);
            }
            commands.spawn((
                Sprite {
                    image: sprites.blood_explode.clone(),
                    color: RED,
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(38.0)),
                    flip_x: next_unit(rng) > 0.5,
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.65)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 8,
                    frame_time: 0.032,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
            let gibs = 8usize;
            let drops = 18usize;
            for i in 0..(gibs + drops) {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let is_gib = i < gibs;
                let ang = std::f32::consts::PI * (0.06 + next_unit(rng) * 0.88);
                let spd = if is_gib {
                    110.0 + next_unit(rng) * 160.0
                } else {
                    90.0 + next_unit(rng) * 170.0
                };
                let col = ((next_unit(rng) * 4.0) as usize).min(3) as f32;
                let row = if next_unit(rng) < 0.65 { 0.0 } else { 1.0 };
                let (img, rect, sz) = if is_gib {
                    match i % 4 {
                        0 => (
                            sprites.flesh_bit_1.clone(),
                            Some(Rect::new(
                                col * 4.0,
                                row * 4.0,
                                (col + 1.0) * 4.0,
                                (row + 1.0) * 4.0,
                            )),
                            Vec2::splat(5.0),
                        ),
                        1 => (
                            sprites.flesh_bit_2.clone(),
                            Some(Rect::new(
                                col * 4.0,
                                row * 4.0,
                                (col + 1.0) * 4.0,
                                (row + 1.0) * 4.0,
                            )),
                            Vec2::splat(5.0),
                        ),
                        2 => (
                            sprites.flesh_bit_med.clone(),
                            Some(Rect::new(
                                col * 8.0,
                                row * 8.0,
                                (col + 1.0) * 8.0,
                                (row + 1.0) * 8.0,
                            )),
                            Vec2::splat(8.0),
                        ),
                        _ => (
                            sprites.flesh_bit.clone(),
                            Some(Rect::new(
                                col * 2.0,
                                row * 2.0,
                                (col + 1.0) * 2.0,
                                (row + 1.0) * 2.0,
                            )),
                            Vec2::splat(3.5),
                        ),
                    }
                } else {
                    (sprites.blood_drop.clone(), None, Vec2::splat(3.8))
                };
                let life = if is_gib {
                    1.2 + next_unit(rng) * 1.0
                } else {
                    0.7 + next_unit(rng) * 0.7
                };
                commands.spawn((
                    Sprite {
                        image: img,
                        rect,
                        custom_size: Some(sz),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.25)),
                    DebrisParticle {
                        vel: Vec2::new(
                            ang.cos() * spd + vel.x * 0.35,
                            ang.sin() * spd + vel.y.abs() * 0.12,
                        ),
                        spin: if is_gib {
                            (next_unit(rng) * 2.0 - 1.0) * 18.0
                        } else {
                            0.0
                        },
                        life,
                        max_life: life,
                        half: if is_gib {
                            Vec2::splat(2.5)
                        } else {
                            Vec2::splat(1.8)
                        },
                        bounce: if is_gib { 0.38 } else { 0.18 },
                    },
                ));
            }
        }
        VfxEvent::BloodDrop { pos, vel } => {
            if active_debris < MAX_DEBRIS {
                active_debris += 1;
                let life = 0.35 + next_unit(rng) * 0.3;
                commands.spawn((
                    Sprite {
                        image: sprites.blood_drop.clone(),
                        custom_size: Some(Vec2::splat(3.5)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.15)),
                    DebrisParticle {
                        vel: vel
                            + Vec2::new(
                                (next_unit(rng) * 2.0 - 1.0) * 30.0,
                                10.0 + next_unit(rng) * 25.0,
                            ),
                        spin: 0.0,
                        life,
                        max_life: life,
                        half: Vec2::splat(1.5),
                        bounce: 0.15,
                    },
                ));
            }
        }
        VfxEvent::WoodDebris { pos } => {
            // `BridgeBlock.EffectsCollapse`: `CreateWoodParticles(X, Y, 24, 9f, 20f, ...)`.
            for _ in 0..20 {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ox = (next_unit(rng) * 2.0 - 1.0) * 9.0;
                let oy = (next_unit(rng) * 2.0 - 1.0) * 6.0;
                let ang = std::f32::consts::PI * (0.10 + next_unit(rng) * 0.80);
                let spd = 65.0 + next_unit(rng) * 135.0;
                let life = 0.6 + next_unit(rng) * 0.55;
                commands.spawn((
                    Sprite {
                        image: sprites.wood_shrapnel.clone(),
                        custom_size: Some(Vec2::new(6.5 + next_unit(rng) * 2.5, 4.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(seq, 1.3)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                        spin: (next_unit(rng) * 2.0 - 1.0) * 16.0,
                        life,
                        max_life: life,
                        half: Vec2::new(3.0, 2.0),
                        bounce: 0.4,
                    },
                ));
            }
        }
        VfxEvent::Scrap { pos } => {
            for i in 0..14.min(MAX_DEBRIS.saturating_sub(active_debris)) {
                active_debris += 1;
                let (x0, x1, w) = METAL_SHARDS[i % METAL_SHARDS.len()];
                let way = Vec2::new(next_unit(rng), next_unit(rng)) * 2.0 - 1.0;
                let at = pos + way * 8.0;
                let life = 0.65 + next_unit(rng) * 0.55;
                commands.spawn((
                    Sprite {
                        image: sprites.metal_shrapnel.clone(),
                        rect: Some(Rect::new(x0, 0.0, x1, 4.0)),
                        custom_size: Some(Vec2::new(w, 4.0)),
                        ..default()
                    },
                    Transform::from_xyz(at.x, at.y, next_z(seq, 1.3)),
                    DebrisParticle {
                        vel: way * 65.0 + Vec2::new(0.0, 50.0),
                        spin: way.x * 16.0,
                        life,
                        max_life: life,
                        half: Vec2::new(2.5, 2.0),
                        bounce: 0.45,
                    },
                ));
            }
        }
        VfxEvent::CageDebris { pos } => {
            // `Cage` (`BigBlock.EffectsDestroyed`): bursts iron bar/plate
            // shards sliced from `Metal Shapnel.png` (32x4 strip) plus a
            // few `WoodShrpnell.png` (8x4) splinters from the wooden base.
            for i in 0..11 {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ang = std::f32::consts::PI * (0.08 + next_unit(rng) * 0.84);
                let spd = 75.0 + next_unit(rng) * 145.0;
                let life = 0.65 + next_unit(rng) * 0.55;
                let off = Vec2::new(
                    (next_unit(rng) * 2.0 - 1.0) * 12.0,
                    (next_unit(rng) * 2.0 - 1.0) * 10.0,
                );
                if i < 8 {
                    let (x0, x1, w) = METAL_SHARDS[i % METAL_SHARDS.len()];
                    commands.spawn((
                        Sprite {
                            image: sprites.metal_shrapnel.clone(),
                            rect: Some(Rect::new(x0, 0.0, x1, 4.0)),
                            custom_size: Some(Vec2::new(w, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + off.x, pos.y + off.y, next_z(seq, 1.3)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd, ang.sin() * spd + 20.0),
                            spin: (next_unit(rng) * 2.0 - 1.0) * 16.0,
                            life,
                            max_life: life,
                            half: Vec2::new(2.5, 2.0),
                            bounce: 0.45,
                        },
                    ));
                } else {
                    commands.spawn((
                        Sprite {
                            image: sprites.wood_shrapnel.clone(),
                            custom_size: Some(Vec2::new(8.0, 4.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + off.x, pos.y - 10.0, next_z(seq, 1.3)),
                        DebrisParticle {
                            vel: Vec2::new(ang.cos() * spd * 0.85, ang.sin() * spd * 0.85),
                            spin: (next_unit(rng) * 2.0 - 1.0) * 14.0,
                            life,
                            max_life: life,
                            half: Vec2::new(3.0, 2.0),
                            bounce: 0.35,
                        },
                    ));
                }
            }
        }
        VfxEvent::Bits {
            bits,
            pos,
            spread,
            force,
            vel,
        } => {
            for (i, bit) in bits.cells().iter().enumerate() {
                let count = match (bits, i) {
                    (Bits::Leaf, 0) => 3,
                    (Bits::Leaf | Bits::Rubble | Bits::HellRubble, _) => 4,
                    (Bits::Trash, _) => 3,
                    (Bits::Web, _) => 19,
                    (Bits::Metal, _) => 12,
                    (Bits::AlienDirt, _) => 6,
                    (Bits::Flesh | Bits::AlienCage | Bits::Grass | Bits::DryGrass, _) => 1,
                    (Bits::GrassLeaf | Bits::DryGrassLeaf, i) => i + 1,
                    // `SkullsBlock.GetSkullSpawnNumber`.
                    (Bits::Skull, _) => {
                        let (fewest, kinds) = match active_debris {
                            0..=64 => (2, 3.0),
                            65..=128 => (1, 3.0),
                            _ => (0, 2.0),
                        };
                        fewest + (next_unit(rng) * kinds) as usize
                    }
                    _ => 7,
                };
                for _ in 0..count {
                    if active_debris >= MAX_DEBRIS {
                        break;
                    }
                    active_debris += 1;
                    let mut unit = || next_unit(rng);
                    // `Random.insideUnitSphere`.
                    let aside = Vec3::new(unit(), unit(), unit()) * 2.0 - 1.0;
                    let aside = aside.clamp_length_max(1.0).truncate();
                    let vel = vel + aside * force;
                    let at = (pos + aside * spread).extend(next_z(seq, 1.3));
                    throw_bit(commands, &sprites.bits, (bits, bit), at, vel, rng);
                }
            }
        }
        VfxEvent::Bit {
            bits,
            kind,
            pos,
            vel,
        } => {
            if active_debris < MAX_DEBRIS {
                active_debris += 1;
                let look = (bits, &bits.cells()[kind]);
                let at = pos.extend(next_z(seq, 1.3));
                throw_bit(commands, &sprites.bits, look, at, vel, rng);
            }
        }
        VfxEvent::TileChip { pos, wood, count } => {
            // `count >= 5` marks a full tile break (`Block.EffectsDestroyed` -> 20-24
            // particles); `count <= 4` marks bullet/melee chipping (`CreateDirtParticles`).
            let burst = if count >= 5 {
                20usize
            } else {
                (count as usize).max(3)
            };
            for i in 0..burst {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let ox = (next_unit(rng) * 2.0 - 1.0) * 5.0;
                let oy = (next_unit(rng) * 2.0 - 1.0) * 5.0;
                let ang = std::f32::consts::PI * (0.08 + next_unit(rng) * 0.84);
                let spd = 55.0 + next_unit(rng) * 135.0;
                let life = 0.35 + next_unit(rng) * 0.45;
                let (img, rect, sz) = if wood {
                    (sprites.wood_shrapnel.clone(), None, Vec2::new(7.0, 3.5))
                } else if i % 3 == 0 {
                    (sprites.dirt_bit_dot.clone(), None, Vec2::splat(2.5))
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
                        Vec2::splat(4.2),
                    )
                };
                commands.spawn((
                    Sprite {
                        image: img,
                        rect,
                        custom_size: Some(sz),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(seq, 1.35)),
                    DebrisParticle {
                        vel: Vec2::new(ang.cos() * spd, ang.sin() * spd),
                        spin: (next_unit(rng) * 2.0 - 1.0) * 16.0,
                        life,
                        max_life: life,
                        half: sz * 0.4,
                        bounce: 0.35,
                    },
                ));
            }
        }
        VfxEvent::MuzzleFlash { pos, facing } => {
            if let Some(s) = shake.as_deref_mut() {
                s.add(0.045);
            }
            commands.spawn((
                Sprite {
                    image: sprites.muzzle_flash.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    flip_x: facing < 0.0,
                    ..default()
                },
                Transform::from_xyz(pos.x + facing * 3.0, pos.y, next_z(seq, 2.5)),
                AnimatedVfx {
                    frame_w: 16.0,
                    frame_h: 16.0,
                    start_frame: 0,
                    frames: 4,
                    frame_time: 0.018,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::AlertBubble { pos } => {
            // Original `ExclamationMark2`: 17 frames of 32x32 rising above head.
            commands.spawn((
                Sprite {
                    image: sprites.exclamation.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(28.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 2.8)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 17,
                    frame_time: 0.036,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::new(0.0, 10.0),
                },
            ));
        }
        VfxEvent::QuestionBubble { whom, over } => {
            // `QuestionMark2`: it appears, rests on frame 8, and disappears.
            const FRAME: f32 = 0.0334;
            const RISE: f32 = 9.0 * FRAME;
            const REST: f32 = 0.5;
            if commands.get_entity(whom).is_err() {
                ctx.active_debris = active_debris;
                return;
            }
            for (start_frame, frames, frame_time, delay) in [
                (0, 9, FRAME, 0.0),
                (8, 1, REST, RISE),
                (9, 6, FRAME, RISE + REST),
            ] {
                commands.spawn((
                    ChildOf(whom),
                    Sprite {
                        image: sprites.question.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, over, 2.0),
                    if delay > 0.0 {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    },
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame,
                        frames,
                        frame_time,
                        delay,
                        elapsed: 0.0,
                        vel: Vec2::ZERO,
                    },
                ));
            }
        }
        VfxEvent::BodyFlame { pos } => {
            // `FlickerFader`: `Flame3`, `Flame2` or `Flame1`.
            let kind = ((next_unit(rng) * 3.0) as usize).min(2);
            let frames = if kind == 0 { 9 } else { 10 };
            commands.spawn((
                Sprite {
                    image: sprites.body_flames[kind].clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(32.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 8.0, next_z(seq, 2.1)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames,
                    frame_time: 0.0334,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::FlamePuff { pos } => {
            // Original `FlamePuff1`: 16 frames of 16x16 rising flame.
            commands.spawn((
                Sprite {
                    image: sprites.flame_puff.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    flip_x: next_unit(rng) > 0.5,
                    ..default()
                },
                Transform::from_xyz(
                    pos.x + (next_unit(rng) * 2.0 - 1.0) * 4.0,
                    pos.y,
                    next_z(seq, 2.1),
                ),
                AnimatedVfx {
                    frame_w: 16.0,
                    frame_h: 16.0,
                    start_frame: 0,
                    frames: 16,
                    frame_time: 0.024,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::new((next_unit(rng) * 2.0 - 1.0) * 14.0, 34.0),
                },
            ));
        }
        VfxEvent::BarrelSparks { pos } => {
            // Fizzing sparks + warning smoke on ignited/damaged barrels.
            commands.spawn((
                Sprite {
                    image: sprites.spark_particle.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(14.0)),
                    ..default()
                },
                Transform::from_xyz(
                    pos.x + (next_unit(rng) * 2.0 - 1.0) * 5.0,
                    pos.y + 6.0,
                    next_z(seq, 2.3),
                ),
                AnimatedVfx {
                    frame_w: 16.0,
                    frame_h: 16.0,
                    start_frame: 0,
                    frames: 4,
                    frame_time: 0.035,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::new((next_unit(rng) * 2.0 - 1.0) * 35.0, 52.0),
                },
            ));
            commands.spawn((
                Sprite {
                    image: sprites.smoke.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    color: Color::srgba(1.0, 0.9, 0.75, 0.75),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y + 8.0, next_z(seq, 1.0)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 13,
                    frame_time: 0.03,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::new((next_unit(rng) * 2.0 - 1.0) * 10.0, 28.0),
                },
            ));
        }
        VfxEvent::CeilingDebris { pos, stone } => {
            // Falling rock/dirt chunks + dust puff when an overhead block crumbles.
            commands.spawn((
                Sprite {
                    image: sprites.smoke.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                    custom_size: Some(Vec2::splat(20.0)),
                    color: Color::srgba(0.8, 0.75, 0.65, 0.65),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y - 4.0, next_z(seq, 0.9)),
                AnimatedVfx {
                    frame_w: 32.0,
                    frame_h: 32.0,
                    start_frame: 0,
                    frames: 13,
                    frame_time: 0.032,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::new(0.0, -14.0),
                },
            ));
            // `Block.EffectsCollapse`: `CreateDirtParticles(X, Y, 20, 5f, 50f, 0f, 0f)` ->
            // 8 dust dots + 9 4x4 dirt clods + 3 heavy boulder chunks per crumbling tile!
            for i in 0..20 {
                if active_debris >= MAX_DEBRIS {
                    break;
                }
                active_debris += 1;
                let is_heavy = i < 3;
                let is_dot = i >= 12;
                let (img, rect, sz) = if is_heavy {
                    let cell = ((next_unit(rng) * 16.0) as usize).min(15);
                    let gx = (cell % 4) as f32 * 8.0;
                    let gy = (cell / 4) as f32 * 8.0;
                    (
                        sprites.boulder_gibs.clone(),
                        Some(Rect::new(gx, gy, gx + 8.0, gy + 8.0)),
                        Vec2::splat(if stone { 7.5 } else { 6.0 }),
                    )
                } else if is_dot {
                    (sprites.dirt_bit_dot.clone(), None, Vec2::splat(2.5))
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
                    )
                };
                let life = if is_dot {
                    0.45 + next_unit(rng) * 0.40
                } else {
                    0.60 + next_unit(rng) * 0.55
                };
                commands.spawn((
                    Sprite {
                        image: img,
                        rect,
                        custom_size: Some(sz),
                        color: if stone && !is_heavy {
                            Color::srgb(0.68, 0.70, 0.74)
                        } else {
                            Color::WHITE
                        },
                        ..default()
                    },
                    Transform::from_xyz(
                        pos.x + (next_unit(rng) * 2.0 - 1.0) * 6.0,
                        pos.y + (next_unit(rng) * 2.0 - 1.0) * 5.0 - 2.0,
                        next_z(seq, 1.45),
                    ),
                    DebrisParticle {
                        vel: Vec2::new(
                            (next_unit(rng) * 2.0 - 1.0) * if is_dot { 70.0 } else { 55.0 },
                            -10.0 - next_unit(rng) * 65.0,
                        ),
                        spin: if is_dot {
                            0.0
                        } else {
                            (next_unit(rng) * 2.0 - 1.0) * 15.0
                        },
                        life,
                        max_life: life,
                        half: sz * 0.4,
                        bounce: 0.35,
                    },
                ));
            }
        }
        VfxEvent::PinkPlumes { pos } => {
            // `GrenadeAirstrike.MakeEffects` (`callInTank = true`): rising pink signal smoke.
            for _ in 0..18 {
                let ox = (next_unit(rng) * 2.0 - 1.0) * 6.0;
                let oy = next_unit(rng) * 5.0;
                let vy = 18.0 + next_unit(rng) * 28.0;
                let vx = (next_unit(rng) * 2.0 - 1.0) * 16.0;
                let sz = 12.0 + next_unit(rng) * 12.0;
                commands.spawn((
                    Sprite {
                        image: sprites.smoke.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(sz)),
                        color: Color::srgba(1.0, 0.42, 0.78, 0.85),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + ox, pos.y + oy, next_z(seq, 1.35)),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 13,
                        frame_time: 0.04,
                        delay: next_unit(rng) * 0.12,
                        elapsed: 0.0,
                        vel: Vec2::new(vx, vy),
                    },
                ));
            }
        }
        VfxEvent::ExplosionRangePop { pos, radius } => {
            let diam = (radius * 1.4).max(32.0);
            commands.spawn((
                Sprite {
                    image: sprites.explosion_large.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                    custom_size: Some(Vec2::splat(diam)),
                    color: Color::srgba(1.0, 0.85, 0.55, 0.82),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, next_z(seq, 1.6)),
                AnimatedVfx {
                    frame_w: 64.0,
                    frame_h: 64.0,
                    start_frame: 0,
                    frames: 14,
                    frame_time: 0.018,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
            ));
        }
        VfxEvent::LaserBeam {
            start,
            end,
            width,
            color,
        } => {
            let delta = end - start;
            let len = delta.length();
            if len > 0.5 && width > 0.05 {
                let mid = (start + end) * 0.5;
                let angle = delta.y.atan2(delta.x);
                let rot = Quat::from_rotation_z(angle);
                commands.spawn((
                    Sprite {
                        color,
                        custom_size: Some(Vec2::new(len, width)),
                        ..default()
                    },
                    Transform {
                        translation: Vec3::new(mid.x, mid.y, next_z(seq, 2.1)),
                        rotation: rot,
                        ..default()
                    },
                    BeamFade {
                        life: 0.045,
                        max_life: 0.045,
                    },
                ));
                commands.spawn((
                    Sprite {
                        color: Color::srgba(1.0, 0.85, 0.85, color.alpha()),
                        custom_size: Some(Vec2::new(len, (width * 0.4).max(1.0))),
                        ..default()
                    },
                    Transform {
                        translation: Vec3::new(mid.x, mid.y, next_z(seq, 2.12)),
                        rotation: rot,
                        ..default()
                    },
                    BeamFade {
                        life: 0.045,
                        max_life: 0.045,
                    },
                ));
            }
        }
        VfxEvent::EvilSpunk { pos, count } => {
            // `Satan.ShootOffEvilSpunk` + `EvilParticle`: rising dark
            // demonic smoke wisps & glowing crimson embers.
            for _ in 0..count {
                commands.spawn((
                    Sprite {
                        image: sprites.smoke.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(18.0 + next_unit(rng) * 8.0)),
                        color: Color::srgba(0.16, 0.03, 0.12, 0.85),
                        flip_x: next_unit(rng) > 0.5,
                        ..default()
                    },
                    Transform::from_xyz(
                        pos.x + (next_unit(rng) * 2.0 - 1.0) * 10.0,
                        pos.y + next_unit(rng) * 8.0,
                        next_z(seq, 1.8),
                    ),
                    AnimatedVfx {
                        frame_w: 32.0,
                        frame_h: 32.0,
                        start_frame: 0,
                        frames: 13,
                        frame_time: 0.042,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new(
                            (next_unit(rng) * 2.0 - 1.0) * 28.0,
                            36.0 + next_unit(rng) * 44.0,
                        ),
                    },
                ));
                if active_debris < MAX_DEBRIS {
                    active_debris += 1;
                    let life = 0.45 + next_unit(rng) * 0.4;
                    commands.spawn((
                        Sprite {
                            image: sprites.blood_drop.clone(),
                            custom_size: Some(Vec2::splat(3.5)),
                            color: Color::srgb(0.85, 0.08, 0.25),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y + 4.0, next_z(seq, 1.85)),
                        DebrisParticle {
                            vel: Vec2::new(
                                (next_unit(rng) * 2.0 - 1.0) * 75.0,
                                55.0 + next_unit(rng) * 85.0,
                            ),
                            spin: 0.0,
                            life,
                            max_life: life,
                            half: Vec2::splat(1.5),
                            bounce: 0.2,
                        },
                    ));
                }
            }
        }
        _ => {}
    }
    ctx.active_debris = active_debris;
}
