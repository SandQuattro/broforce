use bevy::prelude::*;

use crate::doodads::{DoodadSprites, frame_rect};
use crate::flame_worm::{PIECES, WormPart, Z_WORM};

use super::{BoneWorm, local};

/// The worm waits under the `ground`.
pub fn bury_bone_worm(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    ground: Vec2,
    behind: bool,
) -> Entity {
    let mut worm = BoneWorm::new(ground, behind);
    let root = commands.spawn((Transform::default(), Visibility::default()));
    let root = root.id();
    for (part, &(at, angle)) in worm.pose().iter().enumerate() {
        // `SetupSpriteOffsets`: the balls lie behind all the shells.
        let is_ball = part % 2 == 1;
        let depth = match part {
            0 => 0.0,
            _ => 0.1 + 0.01 * part as f32 + if is_ball { 0.4 } else { 0.0 },
        };
        let (left, top) = match part {
            1..=4 => (
                48.0 * (2 - part % 2) as f32 + 48.0,
                64.0 * ((part - 1) / 2) as f32,
            ),
            31 | 32 => (48.0 * (1 - part % 2) as f32, 0.0),
            PIECES => (0.0, 112.0),
            _ => (48.0 * (1 - part % 2) as f32, 64.0),
        };
        let (image, rect) = match part {
            0 => (&sprites.bone_worm_head, frame_rect(0, 1, 64.0)),
            _ => {
                let rect = Rect::new(left, top, left + 48.0, top + 48.0);
                (&sprites.bone_worm[0], rect)
            }
        };
        let sprite = Sprite {
            image: image.clone(),
            rect: Some(rect),
            flip_y: !behind,
            ..default()
        };
        let tf = Transform::from_translation(at.extend(Z_WORM - depth))
            .with_rotation(Quat::from_rotation_z(angle));
        let id = commands.spawn((WormPart, sprite, tf, ChildOf(root)));
        worm.parts.push(id.id());
    }
    commands.entity(root).insert(worm);
    root
}

/// Puts the sprites where the worm is.
#[allow(clippy::type_complexity)]
pub fn draw_bone_worms(
    mut commands: Commands,
    sprites: Option<Res<DoodadSprites>>,
    worms: Query<&BoneWorm>,
    mut parts: Query<(&mut Transform, &mut Sprite), With<WormPart>>,
) {
    let Some(sprites) = sprites else {
        return;
    };
    for worm in &worms {
        let pose = worm.pose();
        for (part, &entity) in worm.parts.iter().enumerate() {
            let Ok((mut tf, mut sprite)) = parts.get_mut(entity) else {
                continue;
            };
            if part == 0 && worm.is_headless {
                commands.entity(entity).try_despawn();
                continue;
            }
            let (mut at, angle) = pose[part];
            if part == 0 {
                at = local(pose[0], worm.head_offset());
                let (col, row) = worm.cell();
                sprite.rect = Some(frame_rect(col, row, 64.0));
            } else {
                // Only the first four balls have a broken look.
                let is_broken = part <= worm.ruptured && part % 2 == 1 && part < 8;
                let look = match worm.heat[part].0 {
                    _ if is_broken => 4,
                    0.0 => 0,
                    ..=0.4 => 1,
                    ..=0.7 => 2,
                    _ => 3,
                };
                sprite.image = sprites.bone_worm[look].clone();
                let height = 48.0 * (1.0 + 0.2 * worm.swelling(part));
                sprite.custom_size = Some(Vec2::new(48.0, height));
            }
            sprite.color = if worm.pain > 0.0 {
                Color::srgb(1.0, 0.0, 0.0)
            } else {
                Color::WHITE
            };
            (tf.translation.x, tf.translation.y) = (at.x, at.y);
            tf.rotation = Quat::from_rotation_z(angle);
        }
    }
}
