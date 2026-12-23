//! Rambro (BroType 0) — playable hero reconstructed from the original `Rambo`
//! prefab and `TestVanDammeAnim` / `BroBase` / `Rambro` movement rules.
//!
//! Frame sheets are the original `RAMBO_anim` (32×32 grid) and
//! `RAMBRO_gun_anim` textures; row/column rules follow
//! `AnimateActualIdleFrames`, `AnimateActualNewRunningFrames`,
//! `AnimateActualJumpingFrames`, `AnimateActualIdleDuckingFrames`,
//! `AnimateActualDuckingRunning`, `AnimateClimbingLadder`,
//! `AnimateWallDrag`/`AnimateWallClimb`, and `SetGunSprite` / `RunGun`.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::assets::RambroSprites;
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid, sweep_solid_centered};

// Original `Rambo` prefab + `TestVanDammeAnim` constants.
const BODY_SIZE: f32 = 32.0;
const SPRITE_OFFSET_Y: f32 = 15.0;
const COLLIDER_HALF: Vec2 = Vec2::new(5.0, 9.5); // size (10, 19), centre (0, 9.5)
const DUCK_COLLIDER_HALF: Vec2 = Vec2::new(5.0, 6.0);
const RUN_SPEED: f32 = 110.0;
const DUCK_RUN_SPEED: f32 = 60.5; // AnimateActualDuckingRunning
const RUN_ACCEL: f32 = 220.0; // speed * 2
const RUN_REVERSE_ACCEL: f32 = 286.0; // speed * 2.6
const AIR_ACCEL: f32 = 340.0;
const AIR_DRAG: f32 = 3.5;
const GROUND_FRICTION: f32 = 25.0;
const GRAVITY: f32 = 1100.0;
const FALL_GRAVITY_MULT: f32 = 1.15;
const MAX_FALL_SPEED: f32 = -400.0;
const JUMP_FORCE: f32 = 260.0;
const JUMP_RELEASE_CUT: f32 = 0.52;
const JUMP_GRACE: f32 = 0.123; // JUMP_TIME
const LADDER_CLIMB_SPEED: f32 = 100.0;
const LADDER_SLIDE_SPEED: f32 = 160.0;
const WALL_DRAG_MAX_FALL: f32 = -40.0; // ClampWallDragYI
const WALL_CLIMB_SPEED: f32 = 130.0; // ApplyWallClimbingGravity / AnimateWallClimb
const WALL_JUMP_X: f32 = 125.0;
const WALL_JUMP_Y: f32 = 255.0;
const FIRE_RATE: f32 = 0.1; // Rambro prefab fireRate
const GUN_ANIM_STEP: f32 = 0.0334; // TestVanDammeAnim.RunGun
const BULLET_SPEED: f32 = 400.0;
const BULLET_LIFE: f32 = 0.45; // BulletRambro.life
const BULLET_SPREAD: f32 = 20.0; // UseFire Random.Range(-20, 20)
const BULLET_ANIM_RATE: f32 = 0.04;
const BULLET_HALF: Vec2 = Vec2::new(3.0, 2.5);
const IDLE_FRAME_RATE: f32 = 0.0667;
const RUN_FRAME_RATE: f32 = 0.025; // runningFrameRate
const DUCK_RUN_FRAME_RATE: f32 = 0.033;
const AIR_FRAME_RATE: f32 = 0.0667;
const CLIMB_FRAME_RATE: f32 = 0.0445; // AnimateClimbingLadder
const WALL_CLIMB_FRAME_RATE: f32 = 0.033;
const MAX_DT: f32 = 0.0334; // TestVanDammeAnim.SetDeltaTime

pub const Z_PLAYER: f32 = -90.0;
pub const Z_BULLET: f32 = -85.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Idle,
    Run,
    Air,
    DuckIdle,
    DuckRun,
    Ladder,
    WallDrag,
    WallClimb,
}

#[derive(Component)]
pub struct Player {
    pub spawn: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub grounded: bool,
    pub ducking: bool,
    pub on_ladder: bool,
    /// `-1` clinging to left wall, `+1` clinging to right wall, `0` none.
    pub wall_dir: i32,
    pub action: Action,
    pub frame: i32,
    pub frame_counter: f32,
    pub frame_rate: f32,
    pub coyote: f32,
    pub jump_buffer: f32,
    pub fire_counter: f32,
    pub was_fire: bool,
    pub gun_frame: i32,
    pub gun_counter: f32,
}

#[derive(Component)]
pub struct GunVisual;

#[derive(Component)]
pub struct Bullet {
    pub vel: Vec2,
    pub life: f32,
    pub anim_time: f32,
}

/// Deterministic PRNG for the original's `Random.Range(-20, 20)` spread.
fn spread_next(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let unit = ((*state >> 8) as f32) / ((1u32 << 24) as f32);
    (unit * 2.0 - 1.0) * BULLET_SPREAD
}

fn frame_rect(col: usize, row: usize) -> Rect {
    Rect::new(
        col as f32 * BODY_SIZE,
        row as f32 * BODY_SIZE,
        (col + 1) as f32 * BODY_SIZE,
        (row + 1) as f32 * BODY_SIZE,
    )
}

/// Body frame `(column, row)` in `RAMBO_anim` for the current action/velocity.
///
/// Row 0 col 0 is the single standing idle frame (`AnimateActualIdleFrames` uses
/// `frame % 1`, whereas col 1 is a jump/stride pose); row 0 col 6 is the single
/// crouching idle frame (`AnimateActualIdleDuckingFrames` uses `6 + frame % 1`).
fn body_frame(action: Action, frame: i32, vel: Vec2) -> (usize, usize) {
    let f = frame.max(0);
    match action {
        Action::Idle => (0, 0),
        Action::Run => ((f % 8) as usize, 1),
        Action::DuckIdle => (6, 0),
        Action::DuckRun => (8 + (f % 8) as usize, 1),
        Action::Ladder => {
            if vel.y.abs() > 5.0 {
                ((f % 8) as usize, 5)
            } else {
                (8, 5)
            }
        }
        Action::WallDrag => (11, 5),
        Action::WallClimb => (11 + (f % 3) as usize, 5),
        Action::Air => {
            if vel.y < -55.0 {
                (2, 0)
            } else if vel.y > 20.0 {
                if vel.x.abs() > 50.0 {
                    ((f % 3) as usize, 2)
                } else {
                    (6 + (f % 3) as usize, 2)
                }
            } else if vel.x.abs() > 50.0 {
                (3 + (f % 3) as usize, 2)
            } else {
                (9 + (f % 3) as usize, 2)
            }
        }
    }
}

fn apply_ground_friction(vel_x: f32, t: f32) -> f32 {
    vel_x * (1.0 - GROUND_FRICTION * t).max(0.0)
}

fn accel_right(vel_x: f32, max_speed: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x < 25.0 {
        x = 25.0;
    }
    x += RUN_ACCEL * t;
    if x > max_speed {
        x = max_speed;
    } else if x > -50.0 {
        x += RUN_REVERSE_ACCEL * t;
        x = x.min(max_speed);
    }
    x
}

fn accel_left(vel_x: f32, max_speed: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x > -25.0 {
        x = -25.0;
    }
    x -= RUN_ACCEL * t;
    if x < -max_speed {
        x = -max_speed;
    } else if x < 50.0 {
        x -= RUN_REVERSE_ACCEL * t;
        x = x.max(-max_speed);
    }
    x
}

fn accel_air(vel_x: f32, move_x: f32, t: f32) -> f32 {
    if move_x > 0.0 {
        (vel_x + AIR_ACCEL * t).min(RUN_SPEED)
    } else if move_x < 0.0 {
        (vel_x - AIR_ACCEL * t).max(-RUN_SPEED)
    } else {
        vel_x * (1.0 - AIR_DRAG * t).max(0.0)
    }
}

fn reset_to_spawn(player: &mut Player, transform: &mut Transform) {
    player.vel = Vec2::ZERO;
    player.facing = 1.0;
    player.grounded = false;
    player.ducking = false;
    player.on_ladder = false;
    player.wall_dir = 0;
    player.action = Action::Idle;
    player.frame = 0;
    player.frame_counter = 0.0;
    player.frame_rate = IDLE_FRAME_RATE;
    player.coyote = 0.0;
    player.jump_buffer = 0.0;
    player.gun_frame = 0;
    player.gun_counter = 0.0;
    transform.translation.x = player.spawn.x;
    transform.translation.y = player.spawn.y + SPRITE_OFFSET_Y;
}

pub fn spawn_player(commands: &mut Commands, sprites: &RambroSprites, level: &LevelData) -> Entity {
    let spawn = Vec2::new(
        level.spawn_tile.0 as f32 * TILE,
        level.spawn_tile.1 as f32 * TILE,
    );
    let body = commands
        .spawn((
            Sprite {
                image: sprites.body.clone(),
                rect: Some(frame_rect(0, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                ..default()
            },
            Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER),
            Player {
                spawn,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: false,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: IDLE_FRAME_RATE,
                coyote: 0.0,
                jump_buffer: 0.0,
                fire_counter: 0.07,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
            },
        ))
        .id();
    commands.spawn((
        GunVisual,
        Sprite {
            image: sprites.gun.clone(),
            rect: Some(frame_rect(0, 0)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            ..default()
        },
        Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER + 0.1),
    ));
    body
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    sprites: Res<RambroSprites>,
    grid: Res<TerrainGrid>,
    mut rng: Local<u32>,
    mut player_q: Query<(&mut Player, &mut Transform, &mut Sprite)>,
    mut gun_q: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<GunVisual>, Without<Player>),
    >,
) {
    let Ok((mut player, mut transform, mut body_sprite)) = player_q.single_mut() else {
        return;
    };
    let t = time.delta_secs().clamp(0.0, MAX_DT);

    // Quick respawn on `R` or after falling into a bottomless chasm.
    let mut pos = transform.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    if input.respawn_just_pressed || pos.y < -TILE * 3.0 {
        reset_to_spawn(&mut player, &mut transform);
        pos = player.spawn;
    }

    // --- Frame counter (TestVanDammeAnim.Update). ---
    player.frame_counter += t;
    while player.frame_counter > player.frame_rate {
        player.frame_counter -= player.frame_rate;
        player.frame += 1;
    }

    // --- Facing. ---
    if input.move_x < 0.0 {
        player.facing = -1.0;
    } else if input.move_x > 0.0 {
        player.facing = 1.0;
    }

    // --- Ladder engagement (climb up/down onto ladders, jump off cleanly). ---
    let torso_pos = pos + Vec2::new(0.0, COLLIDER_HALF.y);
    let ladder_col = grid.ladder_at(torso_pos, input.move_y < 0.0);
    if !player.on_ladder {
        if let Some(col) = ladder_col
            && input.move_y != 0.0
            && !(input.move_y < 0.0
                && player.grounded
                && !grid.is_ladder(col, ((pos.y - 4.0 + TILE * 0.5) / TILE).floor() as i32))
        {
            player.on_ladder = true;
            player.grounded = false;
            player.ducking = false;
            player.wall_dir = 0;
            player.vel = Vec2::ZERO;
            pos.x = col as f32 * TILE;
        }
    } else if ladder_col.is_none() {
        player.on_ladder = false;
    }

    let mut new_pos = pos;
    if player.on_ladder {
        if let Some(col) = ladder_col {
            let target_x = col as f32 * TILE;
            new_pos.x += (target_x - new_pos.x) * (12.0 * t).min(1.0);
        }
        player.vel.x = input.move_x * 48.0;
        player.vel.y = if input.move_y > 0.0 {
            LADDER_CLIMB_SPEED
        } else if input.move_y < 0.0 {
            -LADDER_SLIDE_SPEED
        } else {
            0.0
        };
        // Side-jump or Space jumps cleanly off the ladder.
        if input.jump_just_pressed && input.move_y <= 0.0 {
            player.on_ladder = false;
            player.vel.y = JUMP_FORCE * 0.92;
            player.vel.x = input.move_x * RUN_SPEED;
        } else {
            let (moved, _, hit_y) = move_and_collide(&grid, new_pos, COLLIDER_HALF, player.vel * t);
            new_pos = moved;
            if hit_y && player.vel.y < 0.0 {
                player.on_ladder = false;
                player.grounded = true;
                player.vel.y = 0.0;
            } else if grid
                .ladder_at(new_pos + Vec2::new(0.0, COLLIDER_HALF.y), false)
                .is_none()
            {
                player.on_ladder = false;
                if player.vel.y > 0.0 {
                    // Small hop onto the ledge at the top of a ladder.
                    player.vel.y = 95.0;
                }
            }
        }
    } else {
        // --- Ducking when grounded and holding Down. ---
        player.ducking = player.grounded && input.move_y < 0.0;
        let max_run = if player.ducking {
            DUCK_RUN_SPEED
        } else {
            RUN_SPEED
        };

        // --- Horizontal velocity (AddSpeedLeft/Right/RunGroundFriction). ---
        if player.grounded {
            if input.move_x < 0.0 {
                player.vel.x = accel_left(player.vel.x, max_run, t);
            } else if input.move_x > 0.0 {
                player.vel.x = accel_right(player.vel.x, max_run, t);
            } else {
                player.vel.x = apply_ground_friction(player.vel.x, t);
            }
        } else {
            player.vel.x = accel_air(player.vel.x, input.move_x, t);
        }

        // --- Wall-slide / wall-climb probe (essential Broforce mechanic). ---
        player.wall_dir = 0;
        if !player.grounded {
            let push_dir = if input.move_x > 0.0 {
                1
            } else if input.move_x < 0.0 {
                -1
            } else {
                0
            };
            if push_dir != 0 && grid.wall_touching(new_pos, COLLIDER_HALF, push_dir) {
                player.wall_dir = push_dir;
            }
        }

        // --- Coyote time & jump buffering (0.123 s). ---
        if player.grounded {
            player.coyote = JUMP_GRACE;
        } else {
            player.coyote = (player.coyote - t).max(0.0);
        }
        if input.jump_just_pressed {
            player.jump_buffer = JUMP_GRACE;
        } else {
            player.jump_buffer = (player.jump_buffer - t).max(0.0);
        }

        // --- Jump execution (ground/coyote jump OR wall-jump). ---
        if player.jump_buffer > 0.0 && (player.grounded || player.coyote > 0.0) {
            player.vel.y = JUMP_FORCE;
            player.grounded = false;
            player.ducking = false;
            player.coyote = 0.0;
            player.jump_buffer = 0.0;
            player.frame = 0;
            player.frame_counter = 0.0;
        } else if player.jump_buffer > 0.0 && player.wall_dir != 0 {
            // Broforce wall-kick: launch up & away from the cliff face.
            let away = -(player.wall_dir as f32);
            player.vel.x = away * WALL_JUMP_X;
            player.vel.y = WALL_JUMP_Y;
            player.facing = away;
            player.wall_dir = 0;
            player.jump_buffer = 0.0;
            player.frame = 0;
            player.frame_counter = 0.0;
        }

        // --- Variable jump height: releasing jump early trims upward velocity. ---
        if !player.grounded && !input.jump_held && player.vel.y > 90.0 {
            player.vel.y *= JUMP_RELEASE_CUT;
        }

        // --- Gravity / wall-drag / wall-climb. ---
        if !player.grounded {
            if player.wall_dir != 0 {
                if input.move_y > 0.0 || input.jump_held {
                    player.vel.y = WALL_CLIMB_SPEED;
                } else {
                    player.vel.y = (player.vel.y - GRAVITY * 0.55 * t).max(WALL_DRAG_MAX_FALL);
                }
            } else {
                let g = if player.vel.y < 0.0 {
                    GRAVITY * FALL_GRAVITY_MULT
                } else {
                    GRAVITY
                };
                player.vel.y = (player.vel.y - g * t).max(MAX_FALL_SPEED);
            }
        }

        // --- Swept AABB move & collide against terrain grid. ---
        let active_half = if player.ducking {
            DUCK_COLLIDER_HALF
        } else {
            COLLIDER_HALF
        };
        let (moved, hit_x, hit_y) = move_and_collide(&grid, new_pos, active_half, player.vel * t);
        new_pos = moved;
        if hit_x {
            player.vel.x = 0.0;
        }
        if hit_y && player.vel.y > 0.0 {
            // Head bonk on ceiling stops upward velocity immediately.
            player.vel.y = 0.0;
        }

        let was_grounded = player.grounded;
        let grounded = standing_on_solid(&grid, new_pos, active_half.x) && player.vel.y <= 0.0;
        if grounded && !was_grounded {
            player.vel.y = 0.0;
            player.frame = 0;
            player.frame_counter = 0.0;
        } else if grounded {
            player.vel.y = 0.0;
        }
        player.grounded = grounded;
        if grounded {
            player.wall_dir = 0;
        }
    }

    // Clamp horizontally within level bounds so the player can never leave the map.
    let world_w = grid.world_size().x;
    new_pos.x = new_pos.x.clamp(COLLIDER_HALF.x, world_w - COLLIDER_HALF.x);

    // --- Action state & animation cadence. ---
    let (new_action, new_rate) = if player.on_ladder {
        (Action::Ladder, CLIMB_FRAME_RATE)
    } else if player.wall_dir != 0 {
        if player.vel.y > 10.0 {
            (Action::WallClimb, WALL_CLIMB_FRAME_RATE)
        } else {
            (Action::WallDrag, IDLE_FRAME_RATE)
        }
    } else if !player.grounded {
        (Action::Air, AIR_FRAME_RATE)
    } else if player.ducking {
        if player.vel.x.abs() > 5.0 {
            (Action::DuckRun, DUCK_RUN_FRAME_RATE)
        } else {
            (Action::DuckIdle, IDLE_FRAME_RATE)
        }
    } else if player.vel.x.abs() > 5.0 {
        (Action::Run, RUN_FRAME_RATE)
    } else {
        (Action::Idle, IDLE_FRAME_RATE)
    };
    if new_action != player.action {
        player.action = new_action;
        player.frame_rate = new_rate;
        player.frame = 0;
        player.frame_counter = 0.0;
    }

    // --- Firing (BroBase.Update order: RunGun, then RunFiring). ---
    player.gun_counter += t;
    while player.gun_counter > GUN_ANIM_STEP {
        player.gun_counter -= GUN_ANIM_STEP;
        if player.gun_frame > 0 {
            player.gun_frame -= 1;
        }
    }
    let can_fire = !player.on_ladder && player.wall_dir == 0;
    let fire = can_fire && input.fire_held;
    if fire && (!player.was_fire || input.fire_just_pressed) {
        player.fire_counter = FIRE_RATE - GUN_ANIM_STEP;
    }
    if fire {
        player.fire_counter += t;
        while player.fire_counter >= FIRE_RATE {
            player.fire_counter -= FIRE_RATE;
            player.gun_frame = 3; // FireWeapon: gunFrame = 3, SetGunSprite(3, 0)
            player.gun_counter = 0.0;
            let muzzle_y = if player.ducking { 6.0 } else { 8.0 };
            let origin = new_pos + Vec2::new(player.facing * 10.0, muzzle_y);
            let bullet_vel = Vec2::new(player.facing * BULLET_SPEED, spread_next(&mut rng));
            commands.spawn((
                Bullet {
                    vel: bullet_vel,
                    life: BULLET_LIFE,
                    anim_time: 0.0,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    flip_x: player.facing < 0.0,
                    ..default()
                },
                Transform::from_xyz(origin.x, origin.y, Z_BULLET),
            ));
        }
    }
    player.was_fire = fire;

    // --- Apply transforms and sprite frames. ---
    transform.translation.x = new_pos.x;
    transform.translation.y = new_pos.y + SPRITE_OFFSET_Y;
    body_sprite.flip_x = player.facing < 0.0;
    let (body_col, body_row) = body_frame(player.action, player.frame, player.vel);
    body_sprite.rect = Some(frame_rect(body_col, body_row));

    if let Ok((mut gun_tf, mut gun_sprite, mut gun_vis)) = gun_q.single_mut() {
        if !can_fire {
            *gun_vis = Visibility::Hidden;
        } else {
            *gun_vis = Visibility::Inherited;
            let duck_y = if player.ducking { -2.0 } else { 0.0 };
            gun_tf.translation.x = new_pos.x;
            gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + duck_y;
            gun_sprite.flip_x = player.facing < 0.0;
            let (gun_col, gun_row) = if player.gun_frame > 0 {
                (player.gun_frame as usize, 0)
            } else if matches!(player.action, Action::Run | Action::DuckRun) {
                ((player.frame.max(0) % 8) as usize, 1)
            } else {
                (0, 0)
            };
            gun_sprite.rect = Some(frame_rect(gun_col, gun_row));
        }
    }
}

pub fn update_bullets(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut bullets: Query<(Entity, &mut Bullet, &mut Transform, &mut Sprite)>,
) {
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world_size = grid.world_size();
    for (entity, mut bullet, mut transform, mut sprite) in &mut bullets {
        bullet.life -= dt;
        bullet.anim_time += dt;
        let prev = transform.translation.truncate();
        let next = prev + bullet.vel * dt;
        transform.translation.x = next.x;
        transform.translation.y = next.y;

        // Animate through the 5 original frames of `Bullet Friendly` (128x16).
        let frame_idx = ((bullet.anim_time / BULLET_ANIM_RATE) as usize) % 5;
        sprite.rect = Some(Rect::new(
            frame_idx as f32 * 16.0,
            0.0,
            (frame_idx + 1) as f32 * 16.0,
            16.0,
        ));

        let out_of_bounds =
            next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y;
        if bullet.life <= 0.0
            || out_of_bounds
            || sweep_solid_centered(&grid, prev, next, BULLET_HALF)
        {
            commands.entity(entity).despawn();
        }
    }
}

/// Camera follow matching the original view bounds (`SortOfFollow` subset):
/// horizontal lead/clamp at the fixed 454-unit width and vertical clamp within
/// the level height so the camera never shows empty void beyond map edges.
pub fn follow_camera(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    windows: Query<&Window, With<PrimaryWindow>>,
    player_q: Query<(&Player, &Transform), Without<ParallaxCamera>>,
    mut cam_q: Query<&mut Transform, With<ParallaxCamera>>,
) {
    let Ok(mut cam) = cam_q.single_mut() else {
        return;
    };
    // Optional static camera override for visual parity captures: BF_CAM="x,y".
    if let Ok(spec) = std::env::var("BF_CAM")
        && let Some((x, y)) = spec.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>())
    {
        cam.translation.x = x;
        cam.translation.y = y;
        return;
    }
    let Ok((player, player_tf)) = player_q.single() else {
        return;
    };
    let aspect = windows
        .single()
        .map(|w| w.width() / w.height().max(1.0))
        .unwrap_or(16.0 / 9.0);
    let half_height = VIEW_HALF_WIDTH / aspect.max(0.1);
    let world = grid.world_size();
    let feet = player_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let lead = player.facing * (VIEW_HALF_WIDTH * 0.2).min(48.0);
    let max_x = (world.x - VIEW_HALF_WIDTH).max(VIEW_HALF_WIDTH);
    let max_y = (world.y - half_height).max(half_height);
    let target = Vec2::new(
        (feet.x + lead).clamp(VIEW_HALF_WIDTH, max_x),
        (feet.y + 18.0).clamp(half_height, max_y),
    );
    let dt = time.delta_secs().min(0.05);
    let alpha = 1.0 - (-10.0 * dt).exp();
    let next = cam.translation.truncate().lerp(target, alpha);
    cam.translation.x = next.x;
    cam.translation.y = next.y;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_uses_row_one_and_eight_frames() {
        assert_eq!(body_frame(Action::Run, 0, Vec2::ZERO), (0, 1));
        assert_eq!(body_frame(Action::Run, 7, Vec2::ZERO), (7, 1));
        assert_eq!(body_frame(Action::Run, 8, Vec2::ZERO), (0, 1));
    }

    #[test]
    fn idle_and_duck_idle_stay_planted_on_single_frame() {
        for f in 0..8 {
            assert_eq!(body_frame(Action::Idle, f, Vec2::ZERO), (0, 0));
            assert_eq!(body_frame(Action::DuckIdle, f, Vec2::ZERO), (6, 0));
        }
    }

    #[test]
    fn duck_and_climb_use_original_sheet_rows() {
        assert_eq!(body_frame(Action::DuckIdle, 0, Vec2::ZERO), (6, 0));
        assert_eq!(body_frame(Action::DuckRun, 0, Vec2::ZERO), (8, 1));
        assert_eq!(body_frame(Action::Ladder, 0, Vec2::ZERO), (8, 5));
        assert_eq!(body_frame(Action::Ladder, 3, Vec2::new(0.0, 90.0)), (3, 5));
        assert_eq!(body_frame(Action::WallDrag, 0, Vec2::ZERO), (11, 5));
        assert_eq!(body_frame(Action::WallClimb, 2, Vec2::ZERO), (13, 5));
    }

    #[test]
    fn jump_frames_follow_original_velocity_branches() {
        // Rising fast, moving horizontally.
        assert_eq!(body_frame(Action::Air, 1, Vec2::new(80.0, 40.0)), (1, 2));
        // Fast fall uses idle row static falling frame.
        assert_eq!(body_frame(Action::Air, 5, Vec2::new(80.0, -100.0)), (2, 0));
    }

    #[test]
    fn horizontal_acceleration_reaches_run_speed() {
        let mut x = 0.0;
        for _ in 0..120 {
            x = accel_right(x, RUN_SPEED, 1.0 / 60.0);
            assert!(x <= RUN_SPEED);
        }
        assert!((x - RUN_SPEED).abs() < 0.01);
        let mut left = 0.0;
        for _ in 0..120 {
            left = accel_left(left, RUN_SPEED, 1.0 / 60.0);
        }
        assert!((left + RUN_SPEED).abs() < 0.01);
    }

    #[test]
    fn air_control_accelerates_and_drags_smoothly() {
        let mut x = 0.0;
        for _ in 0..30 {
            x = accel_air(x, 1.0, 1.0 / 60.0);
        }
        assert!(x > 90.0 && x <= RUN_SPEED);
        let before = x;
        let after = accel_air(before, 0.0, 1.0 / 60.0);
        assert!(after < before && after > 0.0);
    }

    #[test]
    fn solid_half_extents_match_original_box_collider() {
        assert_eq!(COLLIDER_HALF.x, 5.0);
        assert_eq!(COLLIDER_HALF.y, 9.5);
    }
}
