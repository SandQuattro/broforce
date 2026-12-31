use bevy::prelude::*;

use crate::bosses::InteractiveSprites;
use crate::doodads::frame_rect;
use crate::flame_worm::Z_WORM;
use crate::pathing::Cell;
use crate::scenes::Role;
use crate::terrain::TerrainGrid;

use super::{
    BODY_SIZE, BroodWorm, BroodWormPart, HEAD_CELL, RECT_BALL, RECT_BUM, RECT_SHELL, WORM_BALLS,
    local,
};

/// Spawns a buried Brood Worm (`var 1` front or `var 2` behind) with
/// `Role(cell)` so `ExecuteFunction("Activate")` can force-awaken it.
pub(in crate::bosses) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    cell: Cell,
    pos: Vec2,
    behind: bool,
    order: u32,
) -> Entity {
    let mut worm = BroodWorm::new(grid, pos, behind);
    let z_base = Z_WORM - 0.8 - (order as f32) * 0.08;
    let root = commands
        .spawn((Role(cell), Transform::default(), Visibility::default()))
        .id();
    for (part, &(at, angle)) in worm.pose().iter().enumerate() {
        // Shells (`part` even > 0) draw in front of balls (`part` odd), matching
        // `offz = 2` vs `offz = 3` in the Unity prefab.
        let is_ball = part % 2 == 1;
        let depth = match part {
            0 => 0.0,
            _ => 0.005 + 0.0005 * part as f32 + if is_ball { 0.035 } else { 0.0 },
        };
        let (image, rect, size) = match part {
            0 => (
                sprites.brood_worm_head.clone(),
                frame_rect(0, 1, HEAD_CELL),
                Vec2::splat(HEAD_CELL),
            ),
            WORM_BALLS => (
                sprites.brood_worm_body.clone(),
                RECT_BUM,
                Vec2::splat(BODY_SIZE),
            ),
            _ if is_ball => (
                sprites.brood_worm_body.clone(),
                RECT_BALL,
                Vec2::splat(BODY_SIZE),
            ),
            _ => (
                sprites.brood_worm_body.clone(),
                RECT_SHELL,
                Vec2::splat(BODY_SIZE),
            ),
        };
        let sprite = Sprite {
            image,
            rect: Some(rect),
            custom_size: Some(size),
            flip_y: !behind,
            ..default()
        };
        let tf = Transform::from_translation(at.extend(z_base - depth))
            .with_rotation(Quat::from_rotation_z(angle));
        let id = commands
            .spawn((BroodWormPart, sprite, tf, ChildOf(root)))
            .id();
        worm.parts.push(id);
    }
    commands.entity(root).insert(worm);
    root
}

/// Syncs head and body segment sprites to the worm's articulated pose.
pub fn draw_brood_worms(
    mut commands: Commands,
    sprites: Option<Res<InteractiveSprites>>,
    worms: Query<&BroodWorm>,
    mut parts: Query<(&mut Transform, &mut Sprite), With<BroodWormPart>>,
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
                let (col, row) = worm.head_cell();
                sprite.rect = Some(frame_rect(col, row, HEAD_CELL));
            } else {
                let is_ruptured = part <= worm.ruptured;
                sprite.image = if is_ruptured {
                    sprites.brood_worm_destroyed.clone()
                } else {
                    sprites.brood_worm_body.clone()
                };
                let height = BODY_SIZE * (1.0 + 0.33 * worm.swelling(part));
                sprite.custom_size = Some(Vec2::new(BODY_SIZE, height));
            }
            sprite.color = if worm.pain > 0.0 {
                Color::srgb(1.0, 0.0, 0.0)
            } else {
                Color::WHITE
            };
            tf.translation.x = at.x;
            tf.translation.y = at.y;
            tf.rotation = Quat::from_rotation_z(angle);
        }
    }
}
