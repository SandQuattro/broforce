//! Per-bro `BroIntroRoot` cutscene shown the first time a rescued bro joins.
//!
//! Disassembled from `CutsceneIntroRoot`, `CLIP: rambro` (`3.50 s` @ 60 fps),
//! and `flagShadowScroll` (`flagShadows` 512x256 scrolled over `flagUSSprite`):
//! - `0.00..0.167 s`: waving US flag slams in from the right + letterbox bars close.
//! - `0.00..0.383 s`: comic bro figure rockets up from bottom with bounce overshoot.
//! - `0.567..0.767 s`: red 3D bro name slams in from right + announcer bark plays.
//! - `0.850..1.050 s`: blue `"JOINS THE BATTLE!"` subtitle slams in from right.
//! - `1.333..1.467 s`: heroic camera zoom-punch & vertical impact shake.
//! - `0.00..3.550 s`: `flagShadows` continuously billows across the US flag!
//! - `3.000..3.550 s`: dramatic zoom-in + fade-to-black back into gameplay
//!   (skippable after `0.45 s` with Fire / Jump / Special / Enter / Esc).

use bevy::audio::{AudioPlayer, AudioSource, PlaybackSettings};
use bevy::prelude::*;
use platformer_core::curve::sample_curve;

use crate::assets::{
    HudSprites, bro_intros, load_local_audio, local_assets_dir, read_rgba_file, rgba_to_image,
};
use crate::coop::{Inputs, all_slots};
use crate::parallax::ParallaxCamera;

pub const CUTSCENE_TIME: f32 = 3.55;
const CUTSCENE_SKIP_LOCK: f32 = 0.45;
const WORLD_W: f32 = 454.0;
const WORLD_H: f32 = 260.0;
const SHADOW_TILE_W: f32 = 512.0;
const SHADOW_SCROLL_SPEED: f32 = 290.0;

#[derive(Resource, Default)]
pub struct CutsceneQueue(pub Option<usize>);

#[derive(Resource, Default)]
pub struct CutsceneState {
    pub active: bool,
    pub timer: f32,
    pub bark_played: bool,
    pub bark_path: Option<&'static str>,
    pub bro_id: usize,
}

#[derive(Resource)]
pub struct SeenIntros(pub [bool; 48]);

impl Default for SeenIntros {
    fn default() -> Self {
        Self([false; 48])
    }
}

#[derive(Component)]
pub struct CutsceneOverlay;

/// Identifies each animated layer in `BroIntroRoot` so `update_cutscene` can
/// evaluate the exact keyframe curves from `CLIP: rambro`.
#[derive(Component, Clone, Copy, Debug)]
pub enum CutscenePart {
    CamShakeRoot,
    FlagBase,
    FlagShadow(usize),
    Figure,
    Title { shadow: bool },
    Subtitle { shadow: bool },
    LetterboxTop,
    LetterboxBottom,
    BlackFade,
}

fn load_image(path: &std::path::Path, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    let (w, h, px) = read_rgba_file(path).ok()?;
    Some(images.add(rgba_to_image(w, h, px, false)))
}

/// Evaluates `camShake` scale & vertical shake at time `t` (`CLIP: rambro`).
pub fn eval_cam_shake(t: f32) -> (f32, f32, f32) {
    let scale = sample_curve(
        &[
            (0.0, 1.12),
            (1.333, 1.038),
            (1.383, 1.105),
            (1.467, 1.048),
            (1.717, 1.02),
            (3.0, 1.02),
            (3.55, 2.2),
        ],
        t,
    );
    let shake_y = sample_curve(
        &[
            (0.0, 0.0),
            (1.333, 0.0),
            (1.350, 3.2),
            (1.367, 4.8),
            (1.383, 0.8),
            (1.400, -3.2),
            (1.433, 3.2),
            (1.467, 0.0),
        ],
        t,
    );
    // Subtle heroic Dutch tilt (`+1.3 deg` -> `0 deg` over `0..3.0 s`).
    let rot_z = sample_curve(&[(0.0, 0.022), (3.0, 0.0)], t);
    (scale, shake_y, rot_z)
}

/// `InputReader.SkipPressed`.
pub fn skip_pressed(inputs: &Inputs, keys: Option<&ButtonInput<KeyCode>>) -> bool {
    all_slots()
        .map(|slot| inputs.of(slot))
        .any(|i| i.fire_just_pressed || i.jump_button_just_pressed || i.special_just_pressed)
        || keys.is_some_and(|k| k.just_pressed(KeyCode::Enter) || k.just_pressed(KeyCode::Escape))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn start_cutscene(
    mut commands: Commands,
    mut queue: ResMut<CutsceneQueue>,
    mut state: ResMut<CutsceneState>,
    mut images: ResMut<Assets<Image>>,
    hud: Option<Res<HudSprites>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    existing: Query<Entity, With<CutsceneOverlay>>,
) {
    let Some(id) = queue.0.take() else {
        return;
    };
    let Some(intro) = bro_intros::by_id(id) else {
        return;
    };
    let Ok(cam) = cam_q.single() else {
        return;
    };
    let root = local_assets_dir();
    let (Some(figure), Some(title)) = (
        load_image(&root.join(intro.figure), &mut images),
        load_image(&root.join(intro.title), &mut images),
    ) else {
        return;
    };
    for e in &existing {
        commands.entity(e).try_despawn();
    }
    let flag = bro_intros::CUTSCENE_FLAG
        .and_then(|p| load_image(&root.join(p), &mut images))
        .or_else(|| load_image(&root.join("props/menu_flag.rgba"), &mut images));
    let flag_shadows = load_image(&root.join("cutscenes/flag_shadows.rgba"), &mut images);
    let letterbox_img = load_image(&root.join("cutscenes/letterbox.rgba"), &mut images);
    let subtitle =
        bro_intros::CUTSCENE_SUBTITLE.and_then(|p| load_image(&root.join(p), &mut images));
    let white = hud
        .map(|h| h.white.clone())
        .unwrap_or_else(|| images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false)));

    commands.entity(cam).with_children(|p| {
        // 1) Waving US flag backdrop (`00_background`) + scrolling `flagShadows`
        //    (`flagShadowScroll` material from `BroIntroRoot`).
        if let Some(flag_img) = flag.clone() {
            p.spawn((
                Sprite {
                    image: flag_img,
                    custom_size: Some(Vec2::new(WORLD_W * 1.14, WORLD_H * 1.14)),
                    ..default()
                },
                Transform::from_xyz(480.0, 0.0, 574.0),
                CutsceneOverlay,
                CutscenePart::FlagBase,
            ));
        }
        if let Some(sh_img) = flag_shadows {
            for idx in 0..2 {
                p.spawn((
                    Sprite {
                        image: sh_img.clone(),
                        color: Color::srgba(1.0, 1.0, 1.0, 0.24),
                        custom_size: Some(Vec2::new(SHADOW_TILE_W, WORLD_H * 1.16)),
                        ..default()
                    },
                    Transform::from_xyz(idx as f32 * SHADOW_TILE_W, 0.0, 575.0 + idx as f32 * 0.1),
                    CutsceneOverlay,
                    CutscenePart::FlagShadow(idx),
                ));
            }
        }

        // 2) `camShake` animated container holding figure, red title, and blue subtitle.
        p.spawn((
            Transform::from_xyz(0.0, 0.0, 576.0).with_scale(Vec3::splat(1.12)),
            Visibility::Inherited,
            CutsceneOverlay,
            CutscenePart::CamShakeRoot,
        ))
        .with_children(|cs| {
            // Huge comic bro figure on the left (rockets up from bottom).
            cs.spawn((
                Sprite {
                    image: figure,
                    custom_size: Some(Vec2::splat(220.0)),
                    ..default()
                },
                Transform::from_xyz(-96.0, -260.0, 1.0),
                CutscenePart::Figure,
            ));
            // Red 3D title + black drop shadow (slams in from right at 0.567 s).
            let title_w = 196.0;
            cs.spawn((
                Sprite {
                    image: title.clone(),
                    color: Color::srgb(0.0, 0.0, 0.0),
                    custom_size: Some(Vec2::new(title_w, 50.0)),
                    ..default()
                },
                Transform::from_xyz(420.0, 27.0, 2.0),
                CutscenePart::Title { shadow: true },
            ));
            cs.spawn((
                Sprite {
                    image: title,
                    color: Color::srgba(0.94, 0.04, 0.09, 1.0),
                    custom_size: Some(Vec2::new(title_w, 50.0)),
                    ..default()
                },
                Transform::from_xyz(423.0, 30.0, 3.0),
                CutscenePart::Title { shadow: false },
            ));
            // Blue `"JOINS THE BATTLE!"` subtitle (slams in from right at 0.850 s).
            if let Some(sub) = subtitle {
                cs.spawn((
                    Sprite {
                        image: sub.clone(),
                        color: Color::srgb(0.0, 0.0, 0.0),
                        custom_size: Some(Vec2::new(192.0, 28.0)),
                        ..default()
                    },
                    Transform::from_xyz(440.0, -10.0, 2.0),
                    CutscenePart::Subtitle { shadow: true },
                ));
                cs.spawn((
                    Sprite {
                        image: sub,
                        color: Color::srgb(0.16, 0.44, 0.98),
                        custom_size: Some(Vec2::new(192.0, 28.0)),
                        ..default()
                    },
                    Transform::from_xyz(443.0, -7.0, 3.0),
                    CutscenePart::Subtitle { shadow: false },
                ));
            }
        });

        // 3) Cinema letterbox bars (`letterboxing 1` & `letterboxing 2`, slam in 0..0.15 s)
        //    using the authentic torn comic `letterbox.rgba` border!
        let bar_h = 160.0;
        let lb_img = letterbox_img.unwrap_or_else(|| white.clone());
        p.spawn((
            Sprite {
                image: lb_img.clone(),
                color: Color::srgb(0.0, 0.0, 0.0),
                custom_size: Some(Vec2::new(WORLD_W + 80.0, bar_h)),
                flip_y: true,
                ..default()
            },
            Transform::from_xyz(0.0, 260.0, 588.0),
            CutsceneOverlay,
            CutscenePart::LetterboxTop,
        ));
        p.spawn((
            Sprite {
                image: lb_img,
                color: Color::srgb(0.0, 0.0, 0.0),
                custom_size: Some(Vec2::new(WORLD_W + 80.0, bar_h)),
                ..default()
            },
            Transform::from_xyz(0.0, -260.0, 588.0),
            CutsceneOverlay,
            CutscenePart::LetterboxBottom,
        ));

        // 4) `blackFade` transition veil (fades out at 3.00..3.55 s).
        p.spawn((
            Sprite {
                image: white,
                color: Color::srgba(0.0, 0.0, 0.0, 0.0),
                custom_size: Some(Vec2::new(WORLD_W + 120.0, WORLD_H + 220.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 592.0),
            CutsceneOverlay,
            CutscenePart::BlackFade,
        ));
    });

    state.active = true;
    state.timer = 0.0;
    state.bark_played = false;
    state.bark_path = intro.bark;
    state.bro_id = id;
}

#[allow(clippy::too_many_arguments)]
pub fn update_cutscene(
    time: Res<Time>,
    mut commands: Commands,
    mut state: ResMut<CutsceneState>,
    inputs: Inputs,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    net: Option<Res<crate::net::NetSession>>,
    asset_server: Option<Res<AssetServer>>,
    bank: Option<Res<crate::audio::SoundBank>>,
    overlays: Query<Entity, With<CutsceneOverlay>>,
    mut parts: Query<(&CutscenePart, &mut Transform, Option<&mut Sprite>)>,
) {
    if !state.active {
        return;
    }
    let is_client = net.as_deref().is_some_and(|n| n.is_client());
    state.timer += time.delta_secs().clamp(0.0, 0.05);
    let t = state.timer;

    // Play the announcer's bro-name bark right as the red title slams onto screen.
    if !state.bark_played && t >= 0.42 {
        let seed = (time.elapsed_secs() * 1000.0) as u32;
        let handle: Option<Handle<AudioSource>> = bank
            .as_deref()
            .and_then(|b| b.announcer_clip_for_bro(state.bro_id, seed))
            .or_else(|| {
                let (bark, assets) = (state.bark_path?, asset_server.as_deref()?);
                Some(load_local_audio(assets, bark))
            });
        if let Some(handle) = handle {
            state.bark_played = true;
            commands.spawn((AudioPlayer::new(handle), PlaybackSettings::DESPAWN));
        }
    }

    // Allow player skip after a short 0.45 s lock so accidental taps never eat it.
    // Online Clients stay strictly synchronized to Host's `CutsceneSync`.
    let skipped = !is_client && t >= CUTSCENE_SKIP_LOCK && skip_pressed(&inputs, keys.as_deref());

    if (!is_client && t >= CUTSCENE_TIME) || skipped {
        state.active = false;
        state.timer = 0.0;
        state.bark_played = false;
        state.bark_path = None;
        for e in &overlays {
            commands.entity(e).try_despawn();
        }
        return;
    }

    let flag_x = sample_curve(&[(0.0, 480.0), (0.167, 0.0)], t);
    let flag_wave_y = (t * 7.2).sin() * 2.6;
    let flag_wave_rot = (t * 4.4).sin() * 0.014;
    let shadow_scroll = (t * SHADOW_SCROLL_SPEED).rem_euclid(SHADOW_TILE_W);

    let (cam_scale, cam_shake_y, cam_rot) = eval_cam_shake(t);
    let fig_y = sample_curve(
        &[
            (0.0, -260.0),
            (0.25, 16.0),
            (0.317, 6.0),
            (0.383, 14.0),
            (3.55, 14.0),
        ],
        t,
    );
    let fig_scale = 1.0 + (t * 3.2).sin() * 0.012;
    let title_x = sample_curve(
        &[
            (0.0, 420.0),
            (0.567, 420.0),
            (0.667, 78.0),
            (0.700, 96.0),
            (0.733, 84.0),
            (0.767, 88.0),
            (3.55, 88.0),
        ],
        t,
    );
    let sub_x = sample_curve(
        &[
            (0.0, 440.0),
            (0.850, 440.0),
            (0.983, 82.0),
            (1.017, 98.0),
            (1.050, 92.0),
            (3.55, 92.0),
        ],
        t,
    );

    let bar_h = 160.0;
    let top_target = WORLD_H * 0.5 - 26.0 + bar_h * 0.5;
    let bot_target = -WORLD_H * 0.5 + 38.0 - bar_h * 0.5;
    let top_y = sample_curve(&[(0.0, top_target + 76.0), (0.13, top_target)], t);
    let bot_y = sample_curve(&[(0.0, bot_target - 76.0), (0.15, bot_target)], t);
    let fade_alpha = sample_curve(&[(0.0, 0.0), (3.0, 0.0), (3.32, 1.0), (3.55, 0.0)], t);

    for (part, mut tf, sprite) in &mut parts {
        match *part {
            CutscenePart::CamShakeRoot => {
                tf.translation.y = cam_shake_y;
                tf.scale = Vec3::splat(cam_scale);
                tf.rotation = Quat::from_rotation_z(cam_rot);
            }
            CutscenePart::FlagBase => {
                tf.translation.x = flag_x;
                tf.translation.y = flag_wave_y;
                tf.rotation = Quat::from_rotation_z(flag_wave_rot);
            }
            CutscenePart::FlagShadow(idx) => {
                // Two seamless tiles scrolling right across the flag (`flagShadowScroll`).
                let base_x = flag_x + shadow_scroll - SHADOW_TILE_W + idx as f32 * SHADOW_TILE_W;
                tf.translation.x = base_x;
                tf.translation.y = flag_wave_y;
            }
            CutscenePart::Figure => {
                tf.translation.y = fig_y;
                tf.scale = Vec3::splat(fig_scale);
            }
            CutscenePart::Title { shadow } => {
                tf.translation.x = if shadow { title_x - 3.0 } else { title_x };
            }
            CutscenePart::Subtitle { shadow } => {
                tf.translation.x = if shadow { sub_x - 3.0 } else { sub_x };
            }
            CutscenePart::LetterboxTop => {
                tf.translation.y = top_y;
            }
            CutscenePart::LetterboxBottom => {
                tf.translation.y = bot_y;
            }
            CutscenePart::BlackFade => {
                if let Some(mut sp) = sprite {
                    sp.color = Color::srgba(0.0, 0.0, 0.0, fade_alpha);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use platformer_core::input::CoopInputs;

    use super::*;
    use crate::coop::InputsMut;
    use crate::input::PlayerInput;

    #[test]
    fn every_player_can_skip_a_card() {
        let is_skipped = |inputs: Inputs| skip_pressed(&inputs, None);
        for slot in all_slots() {
            let mut world = World::new();
            world.init_resource::<PlayerInput>();
            world.init_resource::<CoopInputs<PlayerInput>>();
            assert!(!world.run_system_once(is_skipped).unwrap());
            let press = move |mut inputs: InputsMut| {
                inputs.of(slot).unwrap().fire_just_pressed = true;
            };
            world.run_system_once(press).unwrap();
            assert!(world.run_system_once(is_skipped).unwrap(), "{slot:?}");
        }
    }

    #[test]
    fn cutscene_keyframe_curves_match_original_timing_and_skip() {
        assert!((CUTSCENE_TIME - 3.55).abs() < 0.01);
        let (s0, _y0, r0) = eval_cam_shake(0.0);
        let (s_punch, y_punch, _) = eval_cam_shake(1.375);
        let (s_end, _, r_end) = eval_cam_shake(3.0);
        assert!(s0 > 1.1 && r0 > 0.01, "starts zoomed with heroic tilt");
        assert!(
            s_punch > 1.08 && y_punch.abs() > 1.0,
            "impact zoom-punch and shake around 1.37 s ({s_punch}, {y_punch})"
        );
        assert!((s_end - 1.02).abs() < 0.01 && r_end.abs() < 0.001);

        // Verify `update_cutscene` holds past 1.0 s (not the old 1 s flash) and
        // responds to skip input after the lock window.
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(CutsceneState {
            active: true,
            timer: 0.0,
            bark_played: false,
            bark_path: None,
            bro_id: 0,
        });
        app.insert_resource(PlayerInput::default());
        app.add_systems(Update, update_cutscene);
        for _ in 0..30 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(0.05));
            app.update();
        }
        assert!(
            app.world().resource::<CutsceneState>().active,
            "cutscene stays active at 1.5 s with waving flag"
        );
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.016));
        app.update();
        assert!(
            !app.world().resource::<CutsceneState>().active,
            "pressing Fire skips cutscene cleanly after lock window"
        );
    }
}
