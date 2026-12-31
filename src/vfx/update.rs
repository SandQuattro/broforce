use bevy::prelude::*;

use super::{
    AnimatedVfx, BeamFade, DEBRIS_GRAVITY, DebrisParticle, GridSheet, Leaf, MAX_DT, PUFF_DRAG,
    PlumeTrail, PuffDrag, RightAngleShrapnel, VfxSprites, next_z,
};
use crate::cutscene::CutsceneState;
use crate::flow::MissionFail;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::terrain::{TerrainGrid, collides_solid_centered};

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_vfx(
    mut commands: Commands,
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    sprites: Option<Res<VfxSprites>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    mut anims: Query<(
        Entity,
        &mut AnimatedVfx,
        &mut Sprite,
        &mut Transform,
        &mut Visibility,
        Option<&GridSheet>,
        Has<PuffDrag>,
    )>,
    mut debris: Query<
        (
            Entity,
            &mut DebrisParticle,
            &mut Sprite,
            &mut Transform,
            Option<&mut RightAngleShrapnel>,
            Option<&mut PlumeTrail>,
            Option<&mut Leaf>,
        ),
        (Without<AnimatedVfx>, Without<BeamFade>),
    >,
    mut beams: Query<(Entity, &mut BeamFade, &mut Sprite), Without<AnimatedVfx>>,
    mut seq: Local<u32>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);

    for (entity, mut beam, mut sprite) in &mut beams {
        beam.life -= dt;
        if beam.life <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        let a = (beam.life / beam.max_life).clamp(0.0, 1.0);
        sprite.color = sprite.color.with_alpha(a);
    }

    for (entity, mut vfx, mut sprite, mut tf, mut vis, grid_sheet, drag) in &mut anims {
        if vfx.delay > 0.0 {
            vfx.delay -= dt;
            if vfx.delay <= 0.0 {
                *vis = Visibility::Inherited;
            }
            continue;
        }
        *vis = Visibility::Inherited;
        vfx.elapsed += dt;
        tf.translation.x += vfx.vel.x * dt;
        tf.translation.y += vfx.vel.y * dt;
        if drag {
            vfx.vel *= 1.0 - PUFF_DRAG * dt;
        }
        let frame = (vfx.elapsed / vfx.frame_time) as usize;
        if frame >= vfx.frames {
            commands.entity(entity).try_despawn();
            continue;
        }
        let idx = vfx.start_frame + frame;
        let (col, row) = if let Some(gs) = grid_sheet
            && gs.cols > 0
        {
            ((idx % gs.cols) as f32, (idx / gs.cols) as f32)
        } else {
            (idx as f32, 0.0)
        };
        sprite.rect = Some(Rect::new(
            col * vfx.frame_w,
            row * vfx.frame_h,
            (col + 1.0) * vfx.frame_w,
            (row + 1.0) * vfx.frame_h,
        ));
    }

    for (entity, mut p, mut sprite, mut tf, mut shrapnel, mut plume, leaf) in &mut debris {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        let gravity = shrapnel
            .as_deref()
            .map(|s| s.gravity)
            .unwrap_or(DEBRIS_GRAVITY);
        p.vel.y -= gravity * dt;
        let is_leaf = leaf.is_some();
        if let Some(mut leaf) = leaf {
            leaf.sway(&mut p.vel, dt);
        }
        let prev = tf.translation.truncate();
        let mut next = prev + p.vel * dt;
        if let Some(grid) = grid.as_deref() {
            if is_leaf && collides_solid_centered(grid, next, p.half) {
                commands.entity(entity).try_despawn();
                continue;
            }
            if collides_solid_centered(grid, Vec2::new(next.x, prev.y), p.half) {
                p.vel.x = -p.vel.x * p.bounce;
                next.x = prev.x;
            }
            if collides_solid_centered(grid, Vec2::new(next.x, next.y), p.half) {
                p.vel.y = -p.vel.y * p.bounce;
                p.vel.x *= 0.65;
                if p.vel.y.abs() < 24.0 {
                    p.vel.y = 0.0;
                    p.spin = 0.0;
                }
                next.y = prev.y;
            }
        }
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        if let Some(pl) = plume.as_deref_mut() {
            pl.timer -= dt;
            if pl.timer <= 0.0
                && let Some(sp) = sprites.as_deref()
            {
                pl.timer = pl.interval;
                commands.spawn((
                    Sprite {
                        image: sp.plume_puff.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
                        custom_size: Some(Vec2::splat(11.0)),
                        ..default()
                    },
                    Transform::from_xyz(next.x, next.y, next_z(&mut seq, 1.95)),
                    AnimatedVfx {
                        frame_w: 8.0,
                        frame_h: 8.0,
                        start_frame: 0,
                        frames: 16,
                        frame_time: 0.025,
                        delay: 0.0,
                        elapsed: 0.0,
                        vel: Vec2::new(0.0, 14.0),
                    },
                    GridSheet { cols: 4 },
                ));
            }
        }
        if let Some(s) = shrapnel.as_deref_mut() {
            s.angle += p.spin * dt;
            let snapped =
                (s.angle / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2;
            tf.rotation = Quat::from_rotation_z(snapped);
        } else if p.spin != 0.0 {
            tf.rotate_z(p.spin * dt);
        }
        let fade = (p.life / (p.max_life * 0.35)).clamp(0.0, 1.0);
        sprite.color.set_alpha(fade);
    }
}

/// Drifting bioluminescent hive spores in Alien missions. Fire and smoke come
/// from the doodads of the level (`hell_air`).
#[allow(clippy::too_many_arguments)]
pub fn update_biome_ambience(
    mut commands: Commands,
    time: Res<Time>,
    level: Option<Res<crate::level::LevelData>>,
    sprites: Option<Res<VfxSprites>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    cam_q: Query<&Transform, With<ParallaxCamera>>,
    mut timer: Local<f32>,
    mut rng: Local<u64>,
    mut seq: Local<u32>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let (Some(level), Some(sprites)) = (level, sprites) else {
        return;
    };
    if level.biome_theme() == crate::level::BiomeTheme::Hell || !level.has_alien_content() {
        return;
    }
    let Ok(cam) = cam_q.single() else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    *timer -= dt;
    if *timer > 0.0 {
        return;
    }
    *timer = 0.18;
    if *rng == 0 {
        *rng = 0xB10E_E4B3_9F11_7733;
    }
    let mut unit = || -> f32 {
        *rng = rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((*rng >> 40) as f32) / ((1u32 << 24) as f32)
    };
    let cx = cam.translation.x;
    let cy = cam.translation.y;
    let x = cx + (unit() * 2.0 - 1.0) * VIEW_HALF_WIDTH * cam.scale.x;
    let y = cy + (unit() * 220.0 - 125.0) * cam.scale.y;
    let color = Color::srgba(0.45, 1.0, 0.38, 0.72);
    let size = 2.0 + unit() * 1.8;
    let vel = Vec2::new((unit() - 0.5) * 18.0, 10.0 + unit() * 14.0);
    let life = 1.8 + unit() * 1.2;
    commands.spawn((
        Sprite {
            image: sprites.spark_particle.clone(),
            color,
            custom_size: Some(Vec2::splat(size)),
            ..default()
        },
        Transform::from_xyz(x, y, next_z(&mut seq, 2.4)),
        AnimatedVfx {
            frame_w: 8.0,
            frame_h: 8.0,
            start_frame: 0,
            frames: 1,
            frame_time: life,
            delay: 0.0,
            elapsed: 0.0,
            vel,
        },
    ));
}
