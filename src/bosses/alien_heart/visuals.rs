use bevy::prelude::*;

use super::specs::STACK_SPECS;
use super::{AlienHeartBoss, HEART_SPRITE_OFFSET, heart_frame_rect};
use crate::enemies::BossHpBarFill;
use crate::parallax::ParallaxCamera;
use crate::player::Player;

#[allow(clippy::type_complexity)]
pub(super) fn sync_visuals(
    boss: &AlienHeartBoss,
    cx: f32,
    visuals: &mut Query<
        (&mut Transform, &mut Sprite),
        (
            Without<Player>,
            Without<ParallaxCamera>,
            Without<BossHpBarFill>,
        ),
    >,
) {
    for s in &boss.stacks {
        let spec = &STACK_SPECS[s.spec_idx];
        let base_y = s.y + s.open_offset;
        if let Ok((mut tf, mut sp)) = visuals.get_mut(s.tendon_sprite) {
            tf.translation.x = cx + spec.tendon_sprite_off.x;
            tf.translation.y = s.y + spec.tendon_sprite_off.y;
            sp.color = if s.motor_hurt > 0.0 {
                Color::srgb(1.0, 0.35, 0.35)
            } else {
                Color::WHITE
            };
        }
        if s.motor_alive
            && let Ok((mut tf, mut sp)) = visuals.get_mut(s.motor_sprite)
        {
            tf.translation.x = cx + spec.motor_sprite_off.x;
            tf.translation.y = base_y + spec.motor_sprite_off.y;
            sp.color = if s.motor_hurt > 0.0 {
                Color::srgb(1.0, 0.35, 0.35)
            } else {
                Color::WHITE
            };
        }
        // Articulated `WormLeg` animation on `Stack 2..=7`.
        for leg in &s.legs {
            let root = Vec2::new(cx + leg.side * 26.0, base_y + 22.0);
            let a0 = (boss.leg_clock * 3.2 + leg.phase).sin() * 0.35 - 0.15;
            let a1 = a0 + (boss.leg_clock * 3.2 + leg.phase - 0.9).sin() * 0.45 - 0.25;
            let a2 = a1 + (boss.leg_clock * 3.2 + leg.phase - 1.8).sin() * 0.40 - 0.20;
            let p0 = root;
            let p1 = p0 + Vec2::new(leg.side * 16.5 * a0.cos(), 16.5 * a0.sin());
            let p2 = p1 + Vec2::new(leg.side * 10.2 * a1.cos(), 10.2 * a1.sin());
            let poses = [
                (
                    p0 + Vec2::new(leg.side * 8.0 * a0.cos(), 8.0 * a0.sin()),
                    leg.side * a0,
                ),
                (
                    p1 + Vec2::new(leg.side * 4.0 * a1.cos(), 4.0 * a1.sin()),
                    leg.side * a1,
                ),
                (
                    p2 + Vec2::new(leg.side * 4.0 * a2.cos(), 4.0 * a2.sin()),
                    leg.side * a2,
                ),
            ];
            for (j, &(pos, ang)) in poses.iter().enumerate() {
                if let Ok((mut tf, _)) = visuals.get_mut(leg.segs[j]) {
                    tf.translation.x = pos.x;
                    tf.translation.y = pos.y;
                    tf.rotation = Quat::from_rotation_z(ang);
                }
            }
        }
        for r in &s.rubble {
            if let Ok((mut tf, mut sp)) = visuals.get_mut(r.sprite) {
                tf.translation.x = cx + r.local_pos.x;
                tf.translation.y = base_y + r.local_pos.y;
                sp.color = if r.hurt > 0.0 {
                    Color::srgb(1.0, 0.35, 0.35)
                } else {
                    Color::WHITE
                };
            }
        }
    }

    for t in &boss.teeth {
        if let Ok((mut tf, mut sp)) = visuals.get_mut(t.sprite) {
            tf.translation.x = cx + t.local_x;
            tf.translation.y = boss.crown_y + 14.0;
            sp.color = if t.hurt > 0.0 {
                Color::srgb(1.0, 0.35, 0.35)
            } else {
                Color::WHITE
            };
        }
    }

    if let Ok((mut tf, mut sp)) = visuals.get_mut(boss.heart_sprite) {
        let hp = boss.heart_world_pos() + HEART_SPRITE_OFFSET;
        tf.translation.x = hp.x;
        tf.translation.y = hp.y;
        if !boss.dead {
            sp.rect = Some(heart_frame_rect(boss.heart_frame));
            sp.color = if boss.heart_hurt > 0.0 {
                Color::srgb(1.0, 0.35, 0.35)
            } else {
                Color::WHITE
            };
        }
    }
    if let Some(pipes) = boss.pipes_sprite
        && let Ok((mut tf, _)) = visuals.get_mut(pipes)
    {
        tf.translation.x = cx + 1.0;
        tf.translation.y = boss.crown_y + 42.0;
    }
}
