//! Rambro (BroType 0) — the first playable unit, reconstructed from the
//! original `Rambo` prefab and `TestVanDammeAnim` / `BroBase` / `Rambro` code.
//!
//! Frame sheets are the original `RAMBO_anim` (32x32 grid) and
//! `RAMBRO_gun_anim` textures; row/column rules come from
//! `AnimateActualIdleFrames`, `AnimateActualNewRunningFrames`,
//! `AnimateActualJumpingFrames` and `SetGunSprite` / `RunGun`.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::assets::RambroSprites;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::terrain::{TerrainGrid, collides_solid, move_and_collide, standing_on_solid};

// Original `Rambo` prefab + `TestVanDammeAnim` constants.
const BODY_SIZE: f32 = 32.0;
const SPRITE_OFFSET_Y: f32 = 15.0;
const COLLIDER_HALF: Vec2 = Vec2::new(5.0, 9.5); // size (10, 19), centre (0, 9.5)
const RUN_SPEED: f32 = 110.0;
const RUN_ACCEL: f32 = 220.0; // speed * 2
const RUN_REVERSE_ACCEL: f32 = 286.0; // speed * 2.6
const GROUND_FRICTION: f32 = 25.0;
const GRAVITY: f32 = 1100.0;
const MAX_FALL_SPEED: f32 = -400.0;
const JUMP_FORCE: f32 = 260.0;
const JUMP_GRACE: f32 = 0.123; // JUMP_TIME
const FIRE_RATE: f32 = 0.1; // Rambro prefab fireRate
const GUN_ANIM_STEP: f32 = 0.0334; // TestVanDammeAnim.RunGun
const BULLET_SPEED: f32 = 400.0;
const BULLET_LIFE: f32 = 0.45; // BulletRambro.life
const BULLET_SPREAD: f32 = 20.0; // UseFire Random.Range(-20, 20)
const IDLE_FRAME_RATE: f32 = 0.0667;
const RUN_FRAME_RATE: f32 = 0.025; // runningFrameRate
const AIR_FRAME_RATE: f32 = 0.0667;
const MAX_DT: f32 = 0.0334; // TestVanDammeAnim.SetDeltaTime

pub const Z_PLAYER: f32 = -90.0;
pub const Z_BULLET: f32 = -85.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Idle,
    Run,
    Air,
}

#[derive(Component)]
pub struct Player {
    pub vel: Vec2,
    pub facing: f32,
    pub grounded: bool,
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
}

/// Small deterministic PRNG for the original's `Random.Range(-20, 20)` spread.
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

/// Body frame (column, row) for the current action/velocity.
fn body_frame(action: Action, frame: i32, vel: Vec2) -> (usize, usize) {
    let f = frame.max(0);
    match action {
        Action::Idle => ((f % 2) as usize, 0),
        Action::Run => ((f % 8) as usize, 1),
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

fn accel_right(vel_x: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x < 25.0 {
        x = 25.0;
    }
    x += RUN_ACCEL * t;
    if x > RUN_SPEED {
        x = RUN_SPEED;
    } else if x > -50.0 {
        x += RUN_REVERSE_ACCEL * t;
        x = x.min(RUN_SPEED);
    }
    x
}

fn accel_left(vel_x: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x > -25.0 {
        x = -25.0;
    }
    x -= RUN_ACCEL * t;
    if x < -RUN_SPEED {
        x = -RUN_SPEED;
    } else if x < 50.0 {
        x -= RUN_REVERSE_ACCEL * t;
        x = x.max(-RUN_SPEED);
    }
    x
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
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: false,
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
    keys: Res<ButtonInput<KeyCode>>,
    sprites: Res<RambroSprites>,
    grid: Res<TerrainGrid>,
    mut rng: Local<u32>,
    mut player_q: Query<(&mut Player, &mut Transform, &mut Sprite)>,
    mut gun_q: Query<(&mut Transform, &mut Sprite), (With<GunVisual>, Without<Player>)>,
) {
    let Ok((mut player, mut transform, mut body_sprite)) = player_q.single_mut() else {
        return;
    };
    let t = time.delta_secs().clamp(0.0, MAX_DT);

    // --- Input (Player 1 defaults: arrows, Z fire; also accept WASD/Space/J). ---
    let left = keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyA);
    let right = keys.pressed(KeyCode::ArrowRight) || keys.pressed(KeyCode::KeyD);
    let jump_pressed = keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::KeyW)
        || keys.just_pressed(KeyCode::Space);
    let fire = keys.pressed(KeyCode::KeyZ) || keys.pressed(KeyCode::KeyJ);

    // --- Frame counter (TestVanDammeAnim.Update). ---
    player.frame_counter += t;
    while player.frame_counter > player.frame_rate {
        player.frame_counter -= player.frame_rate;
        player.frame += 1;
    }

    // --- Facing. ---
    if left && !right {
        player.facing = -1.0;
    } else if right && !left {
        player.facing = 1.0;
    }

    // --- Horizontal velocity (AddSpeedLeft/Right/RunGroundFriction). ---
    if left && !right {
        player.vel.x = accel_left(player.vel.x, t);
    } else if right && !left {
        player.vel.x = accel_right(player.vel.x, t);
    } else if player.grounded {
        player.vel.x = apply_ground_friction(player.vel.x, t);
    }

    // --- Jump: 0.123 s coyote grace and buffered press. ---
    if player.grounded {
        player.coyote = JUMP_GRACE;
    } else {
        player.coyote = (player.coyote - t).max(0.0);
    }
    if jump_pressed {
        player.jump_buffer = JUMP_GRACE;
    } else {
        player.jump_buffer = (player.jump_buffer - t).max(0.0);
    }
    if player.jump_buffer > 0.0 && (player.grounded || player.coyote > 0.0) {
        player.vel.y = JUMP_FORCE;
        player.grounded = false;
        player.coyote = 0.0;
        player.jump_buffer = 0.0;
        player.action = Action::Air;
        player.frame = 0;
        player.frame_counter = 0.0;
    }

    // --- Gravity (TestVanDammeAnim.ApplyNormalGravity). ---
    if !player.grounded {
        player.vel.y = (player.vel.y - GRAVITY * t).max(MAX_FALL_SPEED);
    }

    // --- Move & collide with level tiles. ---
    let pos = transform.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let delta = player.vel * t;
    let (new_pos, hit_x, _hit_y) = move_and_collide(&grid, pos, COLLIDER_HALF, delta);
    if hit_x {
        player.vel.x = 0.0;
    }
    let was_grounded = player.grounded;
    let grounded = standing_on_solid(&grid, new_pos, COLLIDER_HALF.x) && player.vel.y <= 0.0;
    if grounded && !was_grounded {
        player.vel.y = 0.0;
        player.frame = 0;
        player.frame_counter = 0.0;
    } else if grounded {
        player.vel.y = 0.0;
    }
    player.grounded = grounded;

    // --- Action state (ChangeFrame: Idle / Running / Jumping). ---
    let new_action = if !player.grounded {
        Action::Air
    } else if player.vel.x.abs() > 5.0 {
        Action::Run
    } else {
        Action::Idle
    };
    let new_rate = match new_action {
        Action::Idle => IDLE_FRAME_RATE,
        Action::Run => RUN_FRAME_RATE,
        Action::Air => AIR_FRAME_RATE,
    };
    if new_action != player.action {
        player.action = new_action;
        player.frame_rate = new_rate;
    }

    // --- Firing (BroBase.Update order: RunGun, then RunFiring). ---
    player.gun_counter += t;
    while player.gun_counter > GUN_ANIM_STEP {
        player.gun_counter -= GUN_ANIM_STEP;
        if player.gun_frame > 0 {
            player.gun_frame -= 1;
        }
    }
    if fire && !player.was_fire {
        // StartFiring: first shot comes almost immediately (as original 0.1 s cadence).
        player.fire_counter = FIRE_RATE - GUN_ANIM_STEP;
    }
    if fire {
        player.fire_counter += t;
        while player.fire_counter >= FIRE_RATE {
            player.fire_counter -= FIRE_RATE;
            player.gun_frame = 3; // FireWeapon: gunFrame = 3, SetGunSprite(3, 0)
            player.gun_counter = 0.0;
            let origin = new_pos + Vec2::new(player.facing * 10.0, 8.0);
            let bullet_vel = Vec2::new(player.facing * BULLET_SPEED, spread_next(&mut rng));
            commands.spawn((
                Bullet {
                    vel: bullet_vel,
                    life: BULLET_LIFE,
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

    if let Ok((mut gun_tf, mut gun_sprite)) = gun_q.single_mut() {
        gun_tf.translation.x = new_pos.x;
        gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y;
        gun_sprite.flip_x = player.facing < 0.0;
        let (gun_col, gun_row) = if player.gun_frame > 0 {
            (player.gun_frame as usize, 0)
        } else if player.action == Action::Run {
            ((player.frame.max(0) % 8) as usize, 1)
        } else {
            (0, 0)
        };
        gun_sprite.rect = Some(frame_rect(gun_col, gun_row));
    }
}

pub fn update_bullets(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut bullets: Query<(Entity, &mut Bullet, &mut Transform)>,
) {
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut bullet, mut transform) in &mut bullets {
        bullet.life -= dt;
        let pos = transform.translation.truncate() + bullet.vel * dt;
        transform.translation.x = pos.x;
        transform.translation.y = pos.y;
        let out_of_bounds = pos.x < 0.0
            || pos.y < 0.0
            || pos.x > grid.world_size().x
            || pos.y > grid.world_size().y;
        if bullet.life <= 0.0 || out_of_bounds || collides_solid(&grid, pos, Vec2::new(3.0, 3.0)) {
            commands.entity(entity).despawn();
        }
    }
}

/// Camera follow matching the original view bounds (`SortOfFollow` subset):
/// horizontal lead/clamp at the fixed 454-unit width and vertical follow with
/// the bottom of the level clamped to the view.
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
    let world_w = grid.world_size().x;
    let feet = player_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let lead = player.facing * (VIEW_HALF_WIDTH * 0.2).min(48.0);
    let target = Vec2::new(
        (feet.x + lead).clamp(
            VIEW_HALF_WIDTH,
            (world_w - VIEW_HALF_WIDTH).max(VIEW_HALF_WIDTH),
        ),
        feet.y.max(half_height),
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
    fn idle_blinks_between_first_two_frames() {
        assert_eq!(body_frame(Action::Idle, 0, Vec2::ZERO), (0, 0));
        assert_eq!(body_frame(Action::Idle, 1, Vec2::ZERO), (1, 0));
        assert_eq!(body_frame(Action::Idle, 2, Vec2::ZERO), (0, 0));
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
            x = accel_right(x, 1.0 / 60.0);
            assert!(x <= RUN_SPEED);
        }
        assert!((x - RUN_SPEED).abs() < 0.01);
        let mut left = 0.0;
        for _ in 0..120 {
            left = accel_left(left, 1.0 / 60.0);
        }
        assert!((left + RUN_SPEED).abs() < 0.01);
    }

    #[test]
    fn solid_half_extents_match_original_box_collider() {
        assert_eq!(COLLIDER_HALF.x, 5.0);
        assert_eq!(COLLIDER_HALF.y, 9.5);
    }
}
