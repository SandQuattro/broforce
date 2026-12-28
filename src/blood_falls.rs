//! `BloodWaterfallSource` and `BloodWaterfall`: the blood that runs out of a window of
//! Hell.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::assets::decor_prefabs::BLOOD_FALL;
use crate::decor::{STONE_WINDOW, center, layer};
use crate::doodads::DoodadSprites;
use crate::hanging::cell_of;
use crate::level::Doodad;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

/// `Window2by2_Blood`.
const BLOODY: i32 = 2;
/// The `apex`: its picture has four rows for a pixel.
const APEX: Vec2 = Vec2::new(TILE, 48.0);
/// The picture of the stream repeats after so many rows.
const REPEATS: f32 = 128.0;

/// `BloodWaterfall`: a piece of the stream, 16 px high. Its place is its upper edge.
#[derive(Component)]
pub struct Stream {
    /// The cell below it stops it.
    cell: (i32, i32),
    /// `originalLowerY`: its row of the picture.
    from: f32,
    /// `lerp`: how much of it is there.
    length: f32,
    /// `waterBelow` is missing.
    is_last: bool,
}

impl Stream {
    /// `IsBlockBelowEmpty`.
    fn flows_on(&self, grid: &TerrainGrid) -> bool {
        !grid.is_solid(self.cell.0, self.cell.1 - 1)
    }

    /// `Map.JiggleDoodads` in `BloodWaterfall.Update`: where it splashes.
    pub fn foot(&self, tf: &Transform, grid: &TerrainGrid) -> Option<Vec2> {
        let foot = tf.translation.truncate() - Vec2::Y * 3.0;
        (!self.flows_on(grid)).then_some(foot)
    }
}

fn piece(image: Handle<Image>, top: Vec3, from: f32, length: f32, is_last: bool) -> impl Bundle {
    // `Mathf.RoundToInt`: the stream runs between two columns.
    let cell = (top.x / TILE, (top.y - 8.0) / TILE);
    let stream = Stream {
        cell: (
            cell.0.round_ties_even() as i32,
            cell.1.round_ties_even() as i32,
        ),
        from,
        length,
        is_last,
    };
    let sprite = Sprite {
        rect: Some(Rect::new(0.0, from % REPEATS, TILE, from % REPEATS + TILE)),
        image,
        ..default()
    };
    let place = Transform::from_translation(top).with_scale(Vec3::new(1.0, length, 1.0));
    (stream, sprite, Anchor::TOP_CENTER, place)
}

/// `BloodWaterfallSource.Start`.
pub fn pour_blood(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    doodads: &[Doodad],
) {
    let image = sprites.decor(BLOOD_FALL.sheet);
    let is_bloody = |d: &&Doodad| (d.dtype, d.variation) == (STONE_WINDOW, BLOODY);
    for window in doodads.iter().filter(is_bloody).filter(|_| grid.is_hell) {
        let apex = center((window.x, window.y)) + Vec2::from(BLOOD_FALL.cell.at);
        let [x, y, w, h] = BLOOD_FALL.cell.rect;
        let sprite = Sprite {
            image: image.clone(),
            rect: Some(Rect::new(x, y, x + w, y + h)),
            custom_size: Some(APEX),
            ..default()
        };
        let z = layer(BLOOD_FALL.depth);
        commands.spawn((sprite, Transform::from_translation(apex.extend(z))));

        let tops = (0..).map(|n| apex - Vec2::Y * (APEX.y * 0.5 + n as f32 * TILE));
        let is_free = |top: &Vec2| top.y > 0.0 && !grid.is_solid(cell_of(top.x), cell_of(top.y));
        let tops: Vec<Vec2> = tops.take_while(is_free).collect();
        for (n, top) in tops.iter().enumerate() {
            let is_last = n + 1 == tops.len();
            let from = n as f32 * TILE;
            commands.spawn(piece(image.clone(), top.extend(z), from, 1.0, is_last));
        }
    }
}

/// `BloodWaterfall.Update`.
pub fn flow_blood(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut streams: Query<(&mut Stream, &mut Sprite, &mut Transform)>,
) {
    /// `fallSpeed`, px/s.
    const SPEED: f32 = 150.0;
    /// Pieces that come out in a second.
    const GROWTH: f32 = 20.0;

    for (mut stream, mut sprite, mut tf) in &mut streams {
        if stream.length < 1.0 {
            stream.length = (stream.length + GROWTH * time.delta_secs()).min(1.0);
            tf.scale.y = stream.length;
        }
        let is_low = tf.translation.y <= -TILE;
        if stream.length == 1.0 && stream.is_last && !is_low && stream.flows_on(&grid) {
            stream.is_last = false;
            let top = tf.translation - Vec3::Y * TILE;
            let from = stream.from + TILE;
            commands.spawn(piece(sprite.image.clone(), top, from, 0.0, true));
        }
        let row = (stream.from - SPEED * time.elapsed_secs()).rem_euclid(REPEATS);
        sprite.rect = Some(Rect::new(0.0, row, TILE, row + TILE));
    }
}
