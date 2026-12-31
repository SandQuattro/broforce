//! Cinematic Film Mode (`MainMenu.FilmMode` / `F9` toggle):
//! - Smooth orthographic zoom (`[` / `]` or `-` / `=`, `0.45x..=2.0x`)
//! - Free-camera roaming (`C` + Arrows/WASD) with damped cinema inertia
//! - Live time-scale controls (`0` freeze-frame, `1` `0.25x`, `2` `0.5x`, `3` `1.0x`)
//! - Toggleable 2.39:1 cinema letterbox bars (`L`) and HUD hiding (`H`).

use bevy::prelude::*;

use crate::assets::rgba_to_image;
use crate::hud::HudPanel;
use crate::menu::GameScreen;
use crate::parallax::ParallaxCamera;

use super::FilmModeState;

/// Tag for the top and bottom 2.39:1 cinematic letterbox bars in Film Mode.
#[derive(Component)]
pub struct FilmLetterbox;

const FREE_CAM_SPEED: f32 = 220.0;
const MIN_ZOOM: f32 = 0.45;
const MAX_ZOOM: f32 = 2.0;

/// Handles `F9` toggle, cinematic camera zoom/pan, slow-mo/freeze time scale,
/// HUD visibility, and 2.39:1 letterbox bars.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_film_mode(
    mut commands: Commands,
    real_time: Res<Time<Real>>,
    mut virtual_time: Option<ResMut<Time<Virtual>>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    screen: Res<GameScreen>,
    mut film: ResMut<FilmModeState>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut cam_q: Query<(Entity, &mut Transform, &mut Projection), With<ParallaxCamera>>,
    bars: Query<Entity, With<FilmLetterbox>>,
    mut huds: Query<&mut Visibility, With<HudPanel>>,
) {
    let dt = real_time.delta_secs().clamp(0.0, 0.05);

    if *screen != GameScreen::Playing {
        if film.active {
            film.exit();
            restore_camera_and_time(&mut film, &mut virtual_time, &mut cam_q);
            despawn_bars(&mut commands, &bars);
            for mut vis in &mut huds {
                *vis = Visibility::Inherited;
            }
        }
        return;
    }

    if let Some(k) = keys.as_deref()
        && k.just_pressed(KeyCode::F9)
    {
        if film.active {
            film.exit();
            restore_camera_and_time(&mut film, &mut virtual_time, &mut cam_q);
            despawn_bars(&mut commands, &bars);
            for mut vis in &mut huds {
                *vis = Visibility::Inherited;
            }
            return;
        } else {
            film.enter();
        }
    }

    if !film.active {
        if !bars.is_empty() {
            despawn_bars(&mut commands, &bars);
        }
        return;
    }

    film.hint_timer = (film.hint_timer - dt).max(0.0);

    if let Some(k) = keys.as_deref() {
        if k.just_pressed(KeyCode::KeyC) {
            film.free_cam = !film.free_cam;
            film.hint_timer = 4.0;
        }
        if k.just_pressed(KeyCode::KeyH) {
            film.hide_hud = !film.hide_hud;
            film.hint_timer = 4.0;
        }
        if k.just_pressed(KeyCode::KeyL) {
            film.show_letterbox = !film.show_letterbox;
            film.hint_timer = 4.0;
        }
        if k.just_pressed(KeyCode::Digit0) {
            film.speed_index = 0;
            film.hint_timer = 4.0;
        } else if k.just_pressed(KeyCode::Digit1) {
            film.speed_index = 1;
            film.hint_timer = 4.0;
        } else if k.just_pressed(KeyCode::Digit2) {
            film.speed_index = 2;
            film.hint_timer = 4.0;
        } else if k.just_pressed(KeyCode::Digit3) {
            film.speed_index = 3;
            film.hint_timer = 4.0;
        }
        let zoom_in = k.pressed(KeyCode::BracketRight) || k.pressed(KeyCode::Equal);
        let zoom_out = k.pressed(KeyCode::BracketLeft) || k.pressed(KeyCode::Minus);
        if zoom_in {
            film.zoom = (film.zoom - 0.85 * dt).clamp(MIN_ZOOM, MAX_ZOOM);
            film.hint_timer = 3.0;
        } else if zoom_out {
            film.zoom = (film.zoom + 0.85 * dt).clamp(MIN_ZOOM, MAX_ZOOM);
            film.hint_timer = 3.0;
        }
        if film.free_cam {
            let mut dir = Vec2::ZERO;
            if k.pressed(KeyCode::ArrowLeft) || k.pressed(KeyCode::KeyA) {
                dir.x -= 1.0;
            }
            if k.pressed(KeyCode::ArrowRight) || k.pressed(KeyCode::KeyD) {
                dir.x += 1.0;
            }
            if k.pressed(KeyCode::ArrowUp) || k.pressed(KeyCode::KeyW) {
                dir.y += 1.0;
            }
            if k.pressed(KeyCode::ArrowDown) || k.pressed(KeyCode::KeyS) {
                dir.y -= 1.0;
            }
            let target_vel = dir.normalize_or_zero() * FREE_CAM_SPEED * film.zoom;
            let k_lerp = 1.0 - (-10.0 * dt).exp();
            film.cam_vel = film.cam_vel.lerp(target_vel, k_lerp);
        } else {
            film.cam_vel = Vec2::ZERO;
        }
    }

    // Apply virtual time scale (freeze / 0.25x / 0.5x / 1.0x).
    if let Some(vt) = virtual_time.as_deref_mut() {
        vt.set_relative_speed(film.speed_scale());
    }

    // Apply camera zoom & free-cam pan, plus spawn/despawn 2.39:1 letterbox bars.
    if let Ok((cam_e, mut cam_tf, mut proj)) = cam_q.single_mut() {
        if film.free_cam {
            let vel = film.cam_vel;
            let pos = film
                .free_cam_pos
                .get_or_insert_with(|| cam_tf.translation.truncate());
            *pos += vel * dt;
            cam_tf.translation.x = pos.x;
            cam_tf.translation.y = pos.y;
        } else {
            film.free_cam_pos = None;
        }
        if let Projection::Orthographic(ref mut ortho) = *proj {
            let base = *film.prev_base_scale.get_or_insert(ortho.scale);
            let target = base * film.zoom;
            let k = 1.0 - (-12.0 * dt).exp();
            ortho.scale = ortho.scale + (target - ortho.scale) * k;
        }
        if film.show_letterbox && bars.is_empty() {
            if let Some(imgs) = images.as_deref_mut() {
                let black = imgs.add(rgba_to_image(1, 1, vec![0, 0, 0, 255], false));
                commands.entity(cam_e).with_children(|p| {
                    p.spawn((
                        Sprite {
                            image: black.clone(),
                            custom_size: Some(Vec2::new(1400.0, 52.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, 126.0, 620.0),
                        FilmLetterbox,
                    ));
                    p.spawn((
                        Sprite {
                            image: black,
                            custom_size: Some(Vec2::new(1400.0, 52.0)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, -126.0, 620.0),
                        FilmLetterbox,
                    ));
                });
            }
        } else if !film.show_letterbox && !bars.is_empty() {
            despawn_bars(&mut commands, &bars);
        }
    }

    // Hide/show gameplay HUD panels cleanly.
    let target_vis = if film.hide_hud {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut vis in &mut huds {
        *vis = target_vis;
    }
}

fn despawn_bars(commands: &mut Commands, bars: &Query<Entity, With<FilmLetterbox>>) {
    for e in bars {
        commands.entity(e).try_despawn();
    }
}

fn restore_camera_and_time(
    film: &mut FilmModeState,
    virtual_time: &mut Option<ResMut<Time<Virtual>>>,
    cam_q: &mut Query<(Entity, &mut Transform, &mut Projection), With<ParallaxCamera>>,
) {
    if let Some(vt) = virtual_time.as_deref_mut() {
        vt.set_relative_speed(1.0);
    }
    if let Some(base) = film.prev_base_scale.take()
        && let Ok((_, _, mut proj)) = cam_q.single_mut()
        && let Projection::Orthographic(ref mut ortho) = *proj
    {
        ortho.scale = base;
    }
}
