//! `Elevator`: `CityElevator` and `GiantElevator`, which carry the hero.

use bevy::prelude::*;

use super::{BossIo, InteractiveSprites, ground_top_at};
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::EnemyClock;
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::player::{Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;

#[derive(Component, Debug, Clone)]
pub struct ElevatorEntity {
    pub x: f32,
    pub y: f32,
    pub half_w: f32,
    pub floor_y: f32,
    pub ceiling_y: f32,
    pub target_y: f32,
    pub moving: bool,
    pub sprite_offset_y: f32,
}

pub(super) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    (col, row): (i32, i32),
    giant: bool,
    z: f32,
) {
    let pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
    let half_w = if giant { 68.0 } else { 28.0 };
    let sprite_offset_y = if giant { 22.0 } else { 28.0 };
    let floor_y = ground_top_at(grid, Vec2::new(pos.x, pos.y + 8.0));
    // Scan upward for ceiling tile (`Elevator.CheckPosition`).
    let col = col.clamp(0, (grid.width as i32) - 1);
    let mut ceiling_y = (grid.height as f32 - 3.0) * TILE;
    for above in (row + 3)..(grid.height as i32) {
        if grid.is_solid(col, above) {
            ceiling_y = (above as f32 - 2.0) * TILE;
            break;
        }
    }
    let start_y = pos.y.clamp(floor_y, ceiling_y.max(floor_y));
    let (img, rect, size) = if giant {
        (
            sprites.giant_elevator.clone(),
            Rect::new(0.0, 0.0, 160.0, 96.0),
            Vec2::new(144.0, 86.0),
        )
    } else {
        (
            sprites.city_elevator.clone(),
            Rect::new(0.0, 0.0, 64.0, 92.0),
            Vec2::new(64.0, 92.0),
        )
    };
    let cable_h = (ceiling_y - start_y + 48.0).clamp(32.0, 260.0);
    commands
        .spawn((
            Sprite {
                image: img,
                rect: Some(rect),
                custom_size: Some(size),
                ..default()
            },
            Transform::from_xyz(pos.x, start_y + sprite_offset_y, z),
            ElevatorEntity {
                x: pos.x,
                y: start_y,
                half_w,
                floor_y,
                ceiling_y: ceiling_y.max(floor_y + 16.0),
                target_y: start_y,
                moving: false,
                sprite_offset_y,
            },
        ))
        .with_children(|p| {
            p.spawn((
                Sprite {
                    image: sprites.elevator_wires.clone(),
                    custom_size: Some(Vec2::new(16.0, cable_h)),
                    ..default()
                },
                Transform::from_xyz(0.0, size.y * 0.5 + cable_h * 0.5 - 6.0, -0.05),
            ));
        });
}

/// Up and down send an elevator away with the hero who stands on it.
#[allow(clippy::type_complexity)]
pub fn update_elevators(
    time: Res<Time>,
    clock: EnemyClock,
    input: Option<Res<PlayerInput>>,
    mut io: BossIo,
    mut player_q: Query<
        (
            &mut Player,
            &mut Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        Without<ElevatorEntity>,
    >,
    mut elevators: Query<(&mut ElevatorEntity, &mut Transform)>,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    if let Ok((mut p, mut ptf, intro, life)) = player_q.single_mut()
        && !intro.is_some_and(|i| i.pending)
        && !life.is_some_and(|l| l.dead)
    {
        let mut feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let move_y = input.as_deref().map(|i| i.move_y).unwrap_or(0.0);
        for (mut elev, mut etf) in &mut elevators {
            let on_x = (feet.x - elev.x).abs() <= elev.half_w;
            let on_y = feet.y >= elev.y - 6.0 && feet.y <= elev.y + 8.0 && p.vel.y <= 20.0;
            if on_x && on_y && !elev.moving {
                if move_y > 0.5 && elev.y + 16.0 <= elev.ceiling_y {
                    elev.target_y = (elev.y + 96.0).min(elev.ceiling_y);
                    elev.moving = true;
                    emit_sfx(&mut io.sfx, Sfx::Checkpoint);
                } else if move_y < -0.5 && elev.y - 16.0 >= elev.floor_y {
                    elev.target_y = (elev.y - 96.0).max(elev.floor_y);
                    elev.moving = true;
                    emit_sfx(&mut io.sfx, Sfx::Checkpoint);
                }
            }
            let prev_y = elev.y;
            if elev.moving {
                let step = 120.0 * dt;
                if (elev.target_y - elev.y).abs() <= step {
                    elev.y = elev.target_y;
                    elev.moving = false;
                } else {
                    elev.y += (elev.target_y - elev.y).signum() * step;
                }
                etf.translation.y = elev.y + elev.sprite_offset_y;
            }
            if on_x && (feet.y >= prev_y - 6.0 && feet.y <= prev_y + 10.0) && p.vel.y <= 140.0 {
                feet.y = elev.y;
                p.vel.y = 0.0;
                p.grounded = true;
                ptf.translation.y = feet.y + SPRITE_OFFSET_Y;
            }
        }
    } else {
        for (mut elev, mut etf) in &mut elevators {
            if elev.moving {
                let step = 120.0 * dt;
                if (elev.target_y - elev.y).abs() <= step {
                    elev.y = elev.target_y;
                    elev.moving = false;
                } else {
                    elev.y += (elev.target_y - elev.y).signum() * step;
                }
                etf.translation.y = elev.y + elev.sprite_offset_y;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{flat_grid, test_player};
    use super::*;
    use crate::player::Explosion;
    use std::time::Duration;

    #[test]
    fn elevator_rides_up_and_carries_hero_smoothly() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(PlayerInput {
            move_y: 1.0,
            ..Default::default()
        });
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_elevators,
            )
                .chain(),
        );
        let elev = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(120.0, 68.0, 0.0),
                ElevatorEntity {
                    x: 120.0,
                    y: 40.0,
                    half_w: 28.0,
                    floor_y: 40.0,
                    ceiling_y: 220.0,
                    target_y: 40.0,
                    moving: false,
                    sprite_offset_y: 28.0,
                },
            ))
            .id();
        let player = app
            .world_mut()
            .spawn(test_player(Vec2::new(120.0, 40.0)))
            .id();
        for _ in 0..60 {
            app.update();
        }
        let ey = app.world().entity(elev).get::<ElevatorEntity>().unwrap().y;
        let py = app
            .world()
            .entity(player)
            .get::<Transform>()
            .unwrap()
            .translation
            .y
            - SPRITE_OFFSET_Y;
        assert!(ey > 120.0, "elevator should climb upward, got {ey}");
        assert!(
            (py - ey).abs() < 1.5,
            "hero should ride smoothly with elevator"
        );
    }
}
