//! What the cages of the aliens (`AlienCage`) have beyond the others: they quiver under those
//! who step on them, and leave an open bubble behind.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::DoodadSprites;
use super::cages::ground_top;
use crate::assets::decor_prefabs::{ALIEN_CAGE as OPEN, Bits};
use crate::decor::layer;
use crate::flame_worm::enemy_step;
use crate::player::PlayerFeedback;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

/// `DoodadType.AlienCage`.
pub const ALIEN_CAGE: u16 = 69;

/// How far the middle of its picture is above that of the cage.
const RISE: f32 = 8.0;

/// `AlienCage.Jiggle`.
#[derive(Default)]
pub struct Quiver {
    phase: f32,
    height: f32,
}

impl Quiver {
    pub fn start(&mut self) {
        if self.phase <= 0.0 || self.phase > 2.0 {
            (self.phase, self.height) = (0.0, 0.1);
        }
    }

    /// Its height beside that at rest, one frame after the other.
    pub fn stretch(&mut self, dt: f32) -> f32 {
        let stretch = 1.0 - self.phase.sin() * self.height;
        self.phase += dt * 8.0;
        self.height -= dt * 0.12;
        if self.height <= 0.0 {
            *self = Self::default();
        }
        stretch
    }
}

/// The picture of an alien cage around its middle.
pub(super) fn shut_cage(sprites: &DoodadSprites) -> (Sprite, Anchor) {
    let [left, top, width, height] = OPEN.cell.rect;
    let sprite = Sprite {
        image: sprites.decor(OPEN.sheet),
        rect: Some(Rect::new(left, top, left + width, top + height)),
        ..default()
    };
    (sprite, Anchor(Vec2::new(0.0, -RISE / height)))
}

/// `openedAlienCage`, a `DoodadDestroyable` that nothing but a fall destroys.
#[derive(Component)]
pub struct Remains {
    speed: f32,
    clock: f32,
}

/// `AlienCage.SetCollapsedVisuals`: a cage has been here with its middle at `pos`.
pub(super) fn leave_remains(commands: &mut Commands, sprites: Option<&DoodadSprites>, pos: Vec2) {
    let remains = Remains {
        speed: 0.0,
        clock: 0.0,
    };
    let place = Transform::from_translation(pos.extend(layer(OPEN.depth)));
    let look = sprites.map(shut_cage).unwrap_or_default();
    commands.spawn((remains, look, place));
}

/// `AnimatedTexture`, and `DoodadDestroyable.Update`.
pub fn update_remains(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut remains: Query<(Entity, &mut Remains, &mut Sprite, &mut Transform)>,
) {
    const GRAVITY: f32 = 800.0;

    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut remains, mut sprite, mut tf) in &mut remains {
        remains.clock += dt;
        let frame = (remains.clock / OPEN.frame_time) as usize;
        let [left, top, width, height] = OPEN.cell.rect;
        let left = left + frame.min(OPEN.frames - 1) as f32 * width;
        sprite.rect = Some(Rect::new(left, top, left + width, top + height));

        let foot = tf.translation.y - super::CAGE_HALF.y;
        let middle = tf.translation.x;
        if remains.speed == 0.0 && ground_top(&grid, middle, foot, foot).is_some() {
            continue;
        }
        remains.speed += GRAVITY * dt;
        let way = remains.speed * dt;
        if let Some(ground) = ground_top(&grid, middle, foot, foot - way) {
            let bits = VfxEvent::Bits {
                bits: Bits::AlienCage,
                pos: Vec2::new(middle, ground + 9.0),
                spread: 10.0,
                force: 50.0,
                vel: Vec2::new(0.0, -40.0),
            };
            emit_vfx(&mut fb.vfx, bits);
            if let Some(shake) = fb.shake.as_deref_mut() {
                shake.add(0.3);
            }
            commands.entity(entity).try_despawn();
        } else if foot < -64.0 {
            commands.entity(entity).try_despawn();
        }
        tf.translation.y -= way;
    }
}
