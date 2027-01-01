//! Post-campaign scrolling credits (`BuildPlayer-Polaroid`, `CreditsCutscene.cs`,
//! `CreditTextSetter.cs`, and `LoadNextCutscene.cs`).
//!
//! Plays after the White House ending cutscene (`FinalCutscene_Normal` /
//! `KilledPresident`):
//! - Slowly pans the full-bleed bro group photo (`bros.rgba`) behind a dark
//!   sepia scrim while the rich-text `credits` roll upward to `1 - Strident -
//!   Broforce Theme Song`.
//! - Supports `CreditsCutscene` interactive scrolling: holding `Up`/`Down`
//!   scrubs the clip at `±4x` with a `0.5 s` pause on release before resuming
//!   `1x` playback.
//! - At `t = 59.183 s`, triggers the camera white flash and swaps to the framed
//!   Polaroid (`polaroid.rgba`), zooming out and tilting onto the grey backdrop.
//! - Freezes at `FreezeTime = 63.0 s` showing `"Press fire to skip rad music"`
//!   until Fire/Jump/Enter/Space is pressed, then fades to black and returns to
//!   [`GameScreen::MainMenu`].
//! - Pressing `Esc` (or gamepad cancel) skips straight to [`GameScreen::MainMenu`].

use bevy::audio::{AudioPlayer, AudioSource, PlaybackSettings, Volume};
use bevy::image::ImageSampler;
use bevy::prelude::*;

use crate::assets::credits_data::{
    BG_SIZE, BLACK_FADE_ALPHA, BLACK_FADE_START, BROS_POS, BROS_SCALE, BROS_SIZE, CAM_POS_Y,
    CAM_ROT_Z, CAM_SCALE, CANVAS_HEIGHT, CANVAS_WIDTH, CLIP_END, CONTROLLED_SCROLL_SPEED,
    DELAY_BEFORE_SKIPPABLE, FLASH_START, FREEZE_TIME, MUSIC_VOLUME, PANEL_ALPHA, PANEL_COLOR,
    POLAROID_LOCAL_POS, POLAROID_SIZE, POLAROID_SWAP, PRESS_FIRE_ANCHOR_OFFSET_PX,
    PRESS_FIRE_SIZE_PX, TEXT_ANCHORED_Y, TEXT_HEIGHT_PX, TEXT_LEFT_PX, TEXT_WIDTH_PX,
    WHITE_FLASH_ALPHA,
};
use crate::assets::{load_local_audio, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::audio::MusicPlayer;
use crate::flow::{LONGEST_STEP, Remains, Reveal};
use crate::input::sample_input_with_bindings;
use crate::layers::Layer;
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::save::GameSettings;

/// Orthographic Unity cutscene camera is 1.6 units wide, mapped onto `VIEW_HALF_WIDTH * 2`.
const STAGE_WIDTH: f32 = 1.6;
const PX_PER_UNIT: f32 = VIEW_HALF_WIDTH * 2.0 / STAGE_WIDTH;
const VIEW_HALF_HEIGHT: f32 = VIEW_HALF_WIDTH * (CANVAS_HEIGHT / CANVAS_WIDTH);
const CANVAS_PX_TO_WORLD: f32 = (VIEW_HALF_WIDTH * 2.0) / CANVAS_WIDTH;

/// `CreditsCutscene.keepGoing` pause duration on releasing Up/Down scroll input.
const SCROLL_HOLD_SECS: f32 = 0.5;

/// Overlay depths (`>= Z_OVERLAY = 500.0`), above gameplay and below [`Reveal`] (`720.0`),
/// matching [`crate::boss_cutscene`] so weather/heat-haze/distortion shaders never tint credits.
const Z_BACKDROP: f32 = 560.0;
const Z_BG: f32 = 565.0;
const Z_BROS: f32 = 570.0;
const Z_POLAROID: f32 = 575.0;
const Z_PANEL: f32 = 580.0;
const Z_TEXT: f32 = 590.0;
const Z_PRESS_FIRE: f32 = 600.0;
const Z_WHITE_FLASH: f32 = 610.0;
const Z_BLACK_FADE: f32 = 620.0;

/// Signals that the post-campaign scrolling credits sequence should start.
#[derive(Resource, Default)]
pub struct Credits {
    pub is_due: bool,
    /// Optional starting clip time in seconds (used by `BF_CREDITS_AT` and tests).
    pub start_at: Option<f32>,
}

impl Credits {
    /// Debug hook: `BF_CREDITS=1` boots straight into the scrolling credits screen,
    /// optionally at `BF_CREDITS_AT=<seconds>`.
    pub fn at_start() -> Self {
        let start_at = std::env::var("BF_CREDITS_AT")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .map(|t| t.clamp(0.0, CLIP_END));
        Self {
            is_due: std::env::var_os("BF_CREDITS").is_some() || start_at.is_some(),
            start_at,
        }
    }
}

pub fn is_credits(screen: Option<Res<GameScreen>>) -> bool {
    screen.is_some_and(|s| *s == GameScreen::Credits)
}

/// Live playback state matching `CreditsCutscene.cs` + `LoadNextCutscene.cs`.
#[derive(Component, Debug, Clone)]
pub struct CreditsPlayback {
    pub clip_time: f32,
    pub elapsed: f32,
    pub speed: f32,
    pub continue_pressed: bool,
    pub keep_going: f32,
    pub can_scroll: bool,
}

impl CreditsPlayback {
    pub fn new(start_at: f32) -> Self {
        let clip_time = start_at.clamp(0.0, CLIP_END);
        Self {
            clip_time,
            elapsed: 0.0,
            speed: 1.0,
            continue_pressed: false,
            keep_going: 0.0,
            can_scroll: true,
        }
    }

    /// Advances playback by `dt` seconds following `CreditsCutscene.Update` +
    /// `LoadNextCutscene.Update`. Returns `true` when the credits sequence is over.
    pub fn step(
        &mut self,
        dt: f32,
        up: bool,
        down: bool,
        skip_pressed: bool,
        cancel_pressed: bool,
    ) -> bool {
        if cancel_pressed {
            return true;
        }
        self.elapsed += dt;

        // `CreditsCutscene.Update` freeze/resume gate at `FreezeTime = 63.0`.
        if self.clip_time >= FREEZE_TIME && !self.continue_pressed {
            self.clip_time = FREEZE_TIME;
            self.speed = 0.0;
            if skip_pressed {
                self.speed = 1.0;
                self.continue_pressed = true;
                self.can_scroll = false;
            }
        } else if self.clip_time < FREEZE_TIME && self.continue_pressed && !skip_pressed {
            self.continue_pressed = false;
            self.can_scroll = true;
        }

        // `CreditsCutscene.PerformInputScrolling`.
        if self.can_scroll {
            if up && !down {
                self.speed = -CONTROLLED_SCROLL_SPEED;
                self.keep_going = SCROLL_HOLD_SECS;
            } else if !up && down && self.clip_time < FREEZE_TIME {
                self.speed = CONTROLLED_SCROLL_SPEED;
                self.keep_going = SCROLL_HOLD_SECS;
            } else if self.keep_going > 0.0 {
                self.speed = 0.0;
            }
            self.keep_going -= dt;
            if self.keep_going < 0.0 && self.clip_time != FREEZE_TIME {
                self.speed = 1.0;
            }
        }

        self.clip_time = (self.clip_time + self.speed * dt).clamp(0.0, CLIP_END);
        // Clamp at `FreezeTime` when scrolling forward before the user confirms continue.
        if !self.continue_pressed && self.clip_time > FREEZE_TIME {
            self.clip_time = FREEZE_TIME;
            self.speed = 0.0;
        }

        // `LoadNextCutscene.Update`: finish once clip reaches end after `delayBeforeSkippable`.
        self.continue_pressed && self.clip_time >= CLIP_END && self.elapsed > DELAY_BEFORE_SKIPPABLE
    }

    pub fn show_press_fire(&self) -> bool {
        self.clip_time >= FREEZE_TIME && !self.continue_pressed
    }
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum CreditsPart {
    Bros,
    Polaroid,
    Panel,
    Text,
    PressFire,
    WhiteFlash,
    BlackFade,
}

pub fn sample_curve(keys: &[(f32, f32)], t: f32) -> f32 {
    let next = keys.partition_point(|k| k.0 <= t);
    match (
        next.checked_sub(1).map(|i| keys[i]),
        keys.get(next).copied(),
    ) {
        (None, None) => 0.0,
        (Some((_, v)), None) | (None, Some((_, v))) => v,
        (Some((t0, a)), Some((t1, b))) => {
            if (t1 - t0).abs() < 1e-6 {
                b
            } else {
                let f = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
                a + (b - a) * f
            }
        }
    }
}

fn load_credits_sprite(
    images: &mut Assets<Image>,
    rel: &str,
    sampler: ImageSampler,
) -> Handle<Image> {
    let path = local_assets_dir().join(rel);
    match read_rgba_file(&path) {
        Ok((w, h, px)) => {
            let mut img = rgba_to_image(w, h, px, false);
            img.sampler = sampler;
            images.add(img)
        }
        Err(err) => {
            error!(%err, "missing credits sprite {rel}");
            images.add(rgba_to_image(2, 2, [0, 0, 0, 0].repeat(4), false))
        }
    }
}

fn pose_part(
    part: CreditsPart,
    playback: &CreditsPlayback,
    tf: &mut Transform,
    vis: &mut Visibility,
    sprite: &mut Sprite,
) {
    let t = playback.clip_time;
    let cam_y = sample_curve(CAM_POS_Y, t);
    let cam_s = sample_curve(CAM_SCALE, t);
    let cam_rot = sample_curve(CAM_ROT_Z, t);
    let rot_q = Quat::from_rotation_z(cam_rot);

    match part {
        CreditsPart::Bros => {
            let active = t < POLAROID_SWAP;
            *vis = if active {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            let local = Vec2::from(BROS_POS);
            let world = (Vec2::new(0.0, cam_y) + (rot_q * (local * cam_s).extend(0.0)).truncate())
                * PX_PER_UNIT;
            tf.translation = world.extend(Z_BROS);
            tf.rotation = rot_q;
            tf.scale = Vec3::new(cam_s, cam_s, 1.0);
        }
        CreditsPart::Polaroid => {
            let active = (POLAROID_SWAP..CLIP_END).contains(&t);
            *vis = if active {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            let local = Vec2::from(BROS_POS) + Vec2::from(POLAROID_LOCAL_POS) * BROS_SCALE;
            let world = (Vec2::new(0.0, cam_y) + (rot_q * (local * cam_s).extend(0.0)).truncate())
                * PX_PER_UNIT;
            tf.translation = world.extend(Z_POLAROID);
            tf.rotation = rot_q;
            tf.scale = Vec3::new(cam_s, cam_s, 1.0);
        }
        CreditsPart::Panel => {
            let alpha = sample_curve(PANEL_ALPHA, t).clamp(0.0, 1.0);
            *vis = if alpha > 0.001 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            sprite.color = Color::srgba(
                PANEL_COLOR[0],
                PANEL_COLOR[1],
                PANEL_COLOR[2],
                PANEL_COLOR[3] * alpha,
            );
        }
        CreditsPart::Text => {
            let anchored_y = sample_curve(TEXT_ANCHORED_Y, t);
            let text_h_world = TEXT_HEIGHT_PX * CANVAS_PX_TO_WORLD;
            let center_x =
                -VIEW_HALF_WIDTH + (TEXT_LEFT_PX + TEXT_WIDTH_PX * 0.5) * CANVAS_PX_TO_WORLD;
            let top_y = VIEW_HALF_HEIGHT + anchored_y * CANVAS_PX_TO_WORLD;
            tf.translation = Vec3::new(center_x, top_y - text_h_world * 0.5, Z_TEXT);
            *vis = Visibility::Inherited;
        }
        CreditsPart::PressFire => {
            let show = playback.show_press_fire();
            *vis = if show {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if show {
                let pulse = 0.72 + 0.28 * (playback.elapsed * 4.5).sin().abs();
                sprite.color = Color::srgba(1.0, 1.0, 1.0, pulse);
            }
        }
        CreditsPart::WhiteFlash => {
            let alpha = if t >= FLASH_START {
                sample_curve(WHITE_FLASH_ALPHA, t).clamp(0.0, 1.0)
            } else {
                0.0
            };
            *vis = if alpha > 0.001 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            sprite.color = Color::srgba(1.0, 1.0, 1.0, alpha);
        }
        CreditsPart::BlackFade => {
            let alpha = if t >= BLACK_FADE_START {
                sample_curve(BLACK_FADE_ALPHA, t).clamp(0.0, 1.0)
            } else {
                0.0
            };
            *vis = if alpha > 0.001 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            sprite.color = Color::srgba(0.0, 0.0, 0.0, alpha);
        }
    }
}

/// Clears the active stage and enters [`GameScreen::Credits`] when [`Credits::is_due`] is set.
#[allow(clippy::too_many_arguments)]
pub fn enter_credits(
    mut commands: Commands,
    mut credits: ResMut<Credits>,
    mut screen: ResMut<GameScreen>,
    mut images: ResMut<Assets<Image>>,
    asset_server: Option<Res<AssetServer>>,
    settings: Option<Res<GameSettings>>,
    mut remains: Remains,
    mut cameras: Query<(Entity, &mut Transform), With<ParallaxCamera>>,
) {
    if !std::mem::take(&mut credits.is_due) {
        return;
    }
    let Ok((camera, mut view)) = cameras.single_mut() else {
        return;
    };
    let start_at = credits.start_at.take();
    *screen = GameScreen::Credits;
    remains.clear(&mut commands);
    *view = Transform::from_translation(Vec2::ZERO.extend(view.translation.z));

    let playback = CreditsPlayback::new(start_at.unwrap_or(0.0));
    let bg_img = load_credits_sprite(&mut images, "credits/bg.rgba", ImageSampler::nearest());
    let bros_img = load_credits_sprite(&mut images, "credits/bros.rgba", ImageSampler::nearest());
    let polaroid_img = load_credits_sprite(
        &mut images,
        "credits/polaroid.rgba",
        ImageSampler::nearest(),
    );
    let text_img = load_credits_sprite(
        &mut images,
        "credits/credits_text.rgba",
        ImageSampler::linear(),
    );
    let press_fire_img = load_credits_sprite(
        &mut images,
        "credits/press_fire.rgba",
        ImageSampler::linear(),
    );
    let white_img = images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false));

    let overlay = Layer::Overlay.mask();
    let bg_color = Color::srgb(0.466, 0.466, 0.466);
    commands.spawn((
        Sprite::from_color(bg_color, Vec2::new(800.0, 600.0)),
        Transform::from_xyz(0.0, 0.0, Z_BACKDROP),
        overlay.clone(),
    ));
    commands.spawn((
        Sprite {
            image: bg_img,
            custom_size: Some(Vec2::from(BG_SIZE) * PX_PER_UNIT),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, Z_BG),
        overlay.clone(),
    ));

    let mut spawn_part = |part: CreditsPart, mut sprite: Sprite, mut tf: Transform| {
        let mut vis = Visibility::Inherited;
        pose_part(part, &playback, &mut tf, &mut vis, &mut sprite);
        commands.spawn((sprite, tf, vis, part, overlay.clone()));
    };

    spawn_part(
        CreditsPart::Bros,
        Sprite {
            image: bros_img,
            custom_size: Some(Vec2::from(BROS_SIZE) * BROS_SCALE * PX_PER_UNIT),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, Z_BROS),
    );
    spawn_part(
        CreditsPart::Polaroid,
        Sprite {
            image: polaroid_img,
            custom_size: Some(Vec2::from(POLAROID_SIZE) * BROS_SCALE * PX_PER_UNIT),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, Z_POLAROID),
    );
    spawn_part(
        CreditsPart::Panel,
        Sprite {
            image: white_img.clone(),
            color: Color::srgba(
                PANEL_COLOR[0],
                PANEL_COLOR[1],
                PANEL_COLOR[2],
                PANEL_COLOR[3],
            ),
            custom_size: Some(Vec2::new(800.0, 600.0)),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, Z_PANEL),
    );
    spawn_part(
        CreditsPart::Text,
        Sprite {
            image: text_img,
            custom_size: Some(Vec2::new(
                TEXT_WIDTH_PX * CANVAS_PX_TO_WORLD,
                TEXT_HEIGHT_PX * CANVAS_PX_TO_WORLD,
            )),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, Z_TEXT),
    );
    let pf_pos = Vec2::new(
        VIEW_HALF_WIDTH + PRESS_FIRE_ANCHOR_OFFSET_PX[0] * CANVAS_PX_TO_WORLD,
        -VIEW_HALF_HEIGHT + PRESS_FIRE_ANCHOR_OFFSET_PX[1] * CANVAS_PX_TO_WORLD,
    );
    spawn_part(
        CreditsPart::PressFire,
        Sprite {
            image: press_fire_img,
            custom_size: Some(Vec2::from(PRESS_FIRE_SIZE_PX) * CANVAS_PX_TO_WORLD),
            ..default()
        },
        Transform::from_xyz(pf_pos.x, pf_pos.y, Z_PRESS_FIRE),
    );
    spawn_part(
        CreditsPart::WhiteFlash,
        Sprite {
            image: white_img.clone(),
            color: Color::srgba(1.0, 1.0, 1.0, 0.0),
            custom_size: Some(Vec2::new(800.0, 600.0)),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, Z_WHITE_FLASH),
    );
    spawn_part(
        CreditsPart::BlackFade,
        Sprite {
            image: white_img,
            color: Color::srgba(0.0, 0.0, 0.0, 0.0),
            custom_size: Some(Vec2::new(800.0, 600.0)),
            ..default()
        },
        Transform::from_xyz(0.0, 0.0, Z_BLACK_FADE),
    );

    commands.spawn((playback, Transform::default()));

    // Play `1 - Strident - Broforce Theme Song` (vol = 0.667, non-looping).
    if let Some(server) = asset_server.as_deref() {
        let vol = MUSIC_VOLUME * settings.as_deref().map_or(1.0, |s| s.volume_scale());
        let handle: Handle<AudioSource> = load_local_audio(server, "credits/music.wav");
        commands.spawn((
            AudioPlayer::new(handle),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(vol)),
            MusicPlayer,
        ));
    }

    if start_at.is_none() {
        Reveal::spawn(&mut commands, camera);
    }
}

/// Runs the scrolling credits animation, Up/Down scrubbing, `FreezeTime = 63.0` hold,
/// and returns cleanly to [`GameScreen::MainMenu`] on finish or `Esc`.
#[allow(clippy::too_many_arguments)]
pub fn run_credits(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    settings: Option<Res<GameSettings>>,
    mut screen: ResMut<GameScreen>,
    mut net: Option<ResMut<crate::net::NetSession>>,
    mut remains: Remains,
    mut cameras: Query<(Entity, &mut Transform), With<ParallaxCamera>>,
    mut playback_q: Query<&mut CreditsPlayback>,
    mut parts: Query<
        (&CreditsPart, &mut Transform, &mut Visibility, &mut Sprite),
        Without<ParallaxCamera>,
    >,
) {
    let Ok(mut playback) = playback_q.single_mut() else {
        return;
    };
    let dt = time.delta_secs().min(LONGEST_STEP);
    let bindings = settings.as_deref().map(|s| s.keys).unwrap_or_default();
    let sampled = sample_input_with_bindings(&keys, &mouse, pads, &bindings);
    let up = sampled.move_y > 0.25 || keys.pressed(KeyCode::ArrowUp) || keys.pressed(KeyCode::KeyW);
    let down =
        sampled.move_y < -0.25 || keys.pressed(KeyCode::ArrowDown) || keys.pressed(KeyCode::KeyS);
    let pad_skip = pads
        .iter()
        .any(|p| p.just_pressed(GamepadButton::South) || p.just_pressed(GamepadButton::Start));
    let pad_cancel = pads.iter().any(|p| p.just_pressed(GamepadButton::East));
    let skip_pressed = sampled.fire_just_pressed
        || sampled.jump_button_just_pressed
        || keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
        || pad_skip;
    let cancel_pressed = keys.just_pressed(KeyCode::Escape) || pad_cancel;

    let is_client = net.as_deref().is_some_and(|n| n.is_client());
    let done = if is_client {
        // Clients follow Host out of Credits unless they explicitly press Escape to disconnect.
        if cancel_pressed {
            if let Some(n) = net.as_deref_mut() {
                n.stop();
            }
            true
        } else {
            let _ = playback.step(dt, up, down, false, false);
            false
        }
    } else {
        playback.step(dt, up, down, skip_pressed, cancel_pressed)
    };
    if done {
        if let Some(n) = net.as_deref_mut()
            && n.is_online()
        {
            n.stop();
        }
        remains.clear(&mut commands);
        if let Ok((camera, mut view)) = cameras.single_mut() {
            *view = Transform::from_translation(Vec2::ZERO.extend(view.translation.z));
            Reveal::spawn(&mut commands, camera);
        }
        *screen = GameScreen::MainMenu;
        return;
    }

    for (&part, mut tf, mut vis, mut sprite) in &mut parts {
        pose_part(part, &playback, &mut tf, &mut vis, &mut sprite);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn credits_assets_and_curves_match_original_polaroid_scene() {
        assert!((FREEZE_TIME - 63.0).abs() < 0.01);
        const { assert!(CLIP_END > 67.0) };
        assert!((FLASH_START - 59.1833).abs() < 0.01);
        assert!((POLAROID_SWAP - 59.2667).abs() < 0.01);
        assert!((CONTROLLED_SCROLL_SPEED - 4.0).abs() < 0.01);
        assert!(sample_curve(CAM_POS_Y, 0.0) < -0.6);
        assert!(sample_curve(CAM_POS_Y, 60.0) > 0.04);
        assert!((sample_curve(CAM_SCALE, 0.0) - 1.0).abs() < 0.01);
        assert!(sample_curve(CAM_SCALE, FREEZE_TIME) < 0.56);
        assert!(sample_curve(CAM_ROT_Z, FREEZE_TIME) > 0.10);
        assert!(sample_curve(TEXT_ANCHORED_Y, 0.0) < -1000.0);
        assert!(sample_curve(TEXT_ANCHORED_Y, 62.0) > 6900.0);
        assert!((sample_curve(PANEL_ALPHA, 10.0) - 1.0).abs() < 0.01);
        assert!(sample_curve(PANEL_ALPHA, 58.0) < 0.01);

        let root = local_assets_dir();
        if root.join("credits").exists() {
            for rel in [
                "credits/bg.rgba",
                "credits/bros.rgba",
                "credits/polaroid.rgba",
                "credits/credits_text.rgba",
                "credits/press_fire.rgba",
            ] {
                let (w, h, px) = read_rgba_file(&root.join(rel)).expect(rel);
                assert!(w > 0 && h > 0 && !px.is_empty(), "empty sprite {rel}");
            }
            let wav = root.join("credits/music.wav");
            assert!(
                wav.exists() && wav.metadata().unwrap().len() > 1_000_000,
                "missing or empty credits music.wav"
            );
        }
    }

    #[test]
    fn credits_playback_freezes_at_63s_and_resumes_on_fire_to_finish() {
        let mut p = CreditsPlayback::new(62.5);
        assert!(!p.show_press_fire());

        // Advance past FreezeTime without pressing skip -> clamps at 63.0s and shows prompt.
        for _ in 0..60 {
            assert!(!p.step(1.0 / 60.0, false, false, false, false));
        }
        assert!((p.clip_time - FREEZE_TIME).abs() < 1e-4);
        assert_eq!(p.speed, 0.0);
        assert!(p.show_press_fire());

        // Pressing fire resumes 1x playback and hides prompt.
        assert!(!p.step(1.0 / 60.0, false, false, true, false));
        assert!(p.continue_pressed);
        assert!(!p.can_scroll);
        assert!(!p.show_press_fire());

        // Advances past black fade to CLIP_END and finishes cleanly.
        let mut finished = false;
        for _ in 0..360 {
            if p.step(1.0 / 60.0, false, false, false, false) {
                finished = true;
                break;
            }
        }
        assert!(finished, "credits should finish after CLIP_END");
        assert!(p.clip_time >= CLIP_END - 1e-3);
    }

    #[test]
    fn credits_up_down_scroll_scrubs_at_4x_and_pauses_half_second_on_release() {
        let mut p = CreditsPlayback::new(10.0);
        // Hold Down -> +4x speed
        p.step(0.1, false, true, false, false);
        assert!((p.clip_time - 10.4).abs() < 0.02);

        // Release -> paused for 0.5s (`keepGoing`)
        let paused_at = p.clip_time;
        p.step(0.2, false, false, false, false);
        assert!((p.clip_time - paused_at).abs() < 1e-4);

        // After keepGoing expires (> 0.5s total) -> resumes +1x speed
        p.step(0.35, false, false, false, false);
        assert!(p.clip_time > paused_at + 0.05);

        // Hold Up -> -4x speed, clamped at 0.0
        let before_up = p.clip_time;
        p.step(0.5, true, false, false, false);
        assert!((p.clip_time - (before_up - 2.0)).abs() < 0.05);

        let mut p0 = CreditsPlayback::new(0.2);
        p0.step(0.5, true, false, false, false);
        assert_eq!(p0.clip_time, 0.0);
    }

    #[test]
    fn credits_escape_returns_immediately_to_main_menu() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<Assets<Image>>();
        app.init_resource::<ButtonInput<KeyCode>>();
        app.init_resource::<ButtonInput<MouseButton>>();
        app.insert_resource(GameScreen::Playing);
        app.insert_resource(Credits {
            is_due: true,
            start_at: Some(20.0),
        });
        app.init_resource::<crate::flow::MissionFail>();
        app.init_resource::<crate::extraction::ExtractionState>();
        app.init_resource::<crate::audio::MusicState>();
        app.insert_resource(crate::weather::Weather::new(
            crate::level::BiomeTheme::Jungle,
            &crate::level::LevelMeta::default(),
        ));
        app.init_resource::<crate::parallax::ParallaxXOffset>();
        app.init_resource::<crate::vfx::DistortionWaves>();
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(120.0, 40.0, 0.0)));
        app.add_systems(
            Update,
            (enter_credits, run_credits.run_if(is_credits)).chain(),
        );

        // Frame 1: enter_credits switches to GameScreen::Credits and spawns all 7 parts.
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Credits);
        assert_eq!(
            app.world_mut()
                .query::<&CreditsPart>()
                .iter(app.world())
                .count(),
            7
        );

        // Frame 2: press Escape -> clears credits and returns to GameScreen::MainMenu.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::MainMenu);
        assert_eq!(
            app.world_mut()
                .query::<&CreditsPart>()
                .iter(app.world())
                .count(),
            0
        );
    }

    #[test]
    fn credits_visual_phases_swap_bros_to_polaroid_with_flash_and_show_press_fire_at_freeze() {
        let mut p = CreditsPlayback::new(10.0);
        let mut tf = Transform::default();
        let mut vis = Visibility::Inherited;
        let mut sprite = Sprite::default();

        // Mid-scroll (t = 10s): Bros visible, Polaroid hidden, Panel opaque, WhiteFlash hidden.
        pose_part(CreditsPart::Bros, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Inherited);
        pose_part(CreditsPart::Polaroid, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Hidden);
        pose_part(CreditsPart::WhiteFlash, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Hidden);
        pose_part(CreditsPart::PressFire, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Hidden);

        // Camera flash peak (t = 59.30s): WhiteFlash visible, Bros hidden, Polaroid visible.
        p.clip_time = 59.30;
        pose_part(CreditsPart::WhiteFlash, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Inherited);
        assert!(sprite.color.alpha() > 0.9);
        pose_part(CreditsPart::Bros, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Hidden);
        pose_part(CreditsPart::Polaroid, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Inherited);

        // Frozen Polaroid (t = 63.0s): Polaroid zoomed out & tilted, PressFire visible, BlackFade hidden.
        p.clip_time = FREEZE_TIME;
        pose_part(CreditsPart::Polaroid, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Inherited);
        assert!(tf.scale.x < 0.56);
        assert!(tf.rotation.to_euler(EulerRot::ZYX).0 > 0.10);
        pose_part(CreditsPart::PressFire, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Inherited);
        pose_part(CreditsPart::BlackFade, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Hidden);

        // Post-confirm fade out (t = 65.88s): BlackFade reaches full opacity.
        p.continue_pressed = true;
        p.clip_time = 65.8833;
        pose_part(CreditsPart::BlackFade, &p, &mut tf, &mut vis, &mut sprite);
        assert_eq!(vis, Visibility::Inherited);
        assert!(sprite.color.alpha() > 0.99);
    }

    #[test]
    fn white_house_ending_cutscene_transitions_into_credits_and_saves_completion() {
        let wh_index = crate::level::CAMPAIGN_MISSIONS
            .iter()
            .position(|m| m.id == "level_whitehouse")
            .expect("level_whitehouse must exist");
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<Assets<Image>>();
        app.init_resource::<ButtonInput<KeyCode>>();
        app.init_resource::<ButtonInput<MouseButton>>();
        app.insert_resource(GameScreen::Playing);
        app.insert_resource(crate::level::CampaignState { index: wh_index });
        app.insert_resource(crate::save::CampaignProgress::default());
        app.insert_resource(crate::world_map::progress::Journey {
            is_on: true,
            freed: None,
            seen: None,
        });
        app.insert_resource(Credits::default());
        app.init_resource::<crate::flow::MissionFail>();
        app.init_resource::<crate::extraction::ExtractionState>();
        app.init_resource::<crate::audio::MusicState>();
        app.insert_resource(crate::weather::Weather::new(
            crate::level::BiomeTheme::America,
            &crate::level::LevelMeta::default(),
        ));
        app.init_resource::<crate::parallax::ParallaxXOffset>();
        app.init_resource::<crate::vfx::DistortionWaves>();
        app.add_message::<crate::triggers::LevelCue>();
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(0.0, 0.0, 0.0)));
        app.add_systems(
            Update,
            (
                crate::extraction::leave_level,
                enter_credits,
                run_credits.run_if(is_credits),
            )
                .chain(),
        );

        // Simulate `FinalCutscene_Normal` (301) / `KilledPresident` (302) finishing:
        // `update_boss_cutscene` emits `LevelCue { kind: 7, arg: 1 }`.
        app.world_mut()
            .resource_mut::<Messages<crate::triggers::LevelCue>>()
            .write(crate::triggers::LevelCue { kind: 7, arg: 1 });
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();

        assert_eq!(
            *app.world().resource::<GameScreen>(),
            GameScreen::Credits,
            "White House finale should launch scrolling credits"
        );
        assert!(
            app.world()
                .resource::<crate::save::CampaignProgress>()
                .completed_missions
                .contains(&wh_index),
            "White House completion must be recorded before credits"
        );
        assert_eq!(
            app.world()
                .resource::<crate::world_map::progress::Journey>()
                .freed,
            Some(crate::level::Territory::WhiteHouse)
        );
    }
}
