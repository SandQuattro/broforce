//! Victory screen (`AREA LIBERATED`) overlay components, layout spawner,
//! and per-frame animation system (`animate_victory_overlay`).

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::assets::bro_defs;
use crate::player::BroUnlocks;

use super::*;

#[derive(Component)]
pub struct VictoryOverlay;

#[derive(Component)]
pub struct VictoryBoard;

#[derive(Component)]
pub struct VictoryBanner;

#[derive(Component)]
pub struct VictoryFlagShadow(pub usize);

#[derive(Component)]
pub struct VictoryTimeText {
    pub target_secs: f32,
}

#[derive(Component)]
pub struct VictoryKillIcon {
    pub reveal_at: f32,
}

#[derive(Component)]
pub struct VictoryPrompt {
    pub unlock_msg: String,
}

#[derive(Component)]
pub struct VictoryPixelFlag {
    pub slot: u8,
    pub coop_gated: bool,
}

pub(super) fn format_clock(secs: f32) -> String {
    let total = secs.max(0.0);
    let mins = (total / 60.0).floor() as u32;
    let rem = total - mins as f32 * 60.0;
    format!("{mins}:{rem:05.2}")
}

/// Smooth Red -> White -> Blue -> White patriotic cycle (`LevelOverScreen.cs:367-420`).
pub(crate) fn patriotic_cycle_color(elapsed: f32) -> Color {
    const RED: Vec3 = Vec3::new(0.95, 0.10, 0.12);
    const WHITE: Vec3 = Vec3::new(1.0, 1.0, 1.0);
    const BLUE: Vec3 = Vec3::new(0.16, 0.61, 1.0);
    let phase = (elapsed * 2.0).rem_euclid(4.0);
    let rgb = if phase < 1.0 {
        RED.lerp(WHITE, phase)
    } else if phase < 2.0 {
        WHITE.lerp(BLUE, phase - 1.0)
    } else if phase < 3.0 {
        BLUE.lerp(WHITE, phase - 2.0)
    } else {
        WHITE.lerp(RED, phase - 3.0)
    };
    Color::srgb(rgb.x, rgb.y, rgb.z)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_victory_overlay(
    commands: &mut Commands,
    cam: Entity,
    sprites: &ExtractionSprites,
    white: Handle<Image>,
    next_avatar: Option<Handle<Image>>,
    stats: crate::menu::MissionStats,
    unlocks: Option<&BroUnlocks>,
    joined_mask: [bool; crate::coop::MAX_LOCAL_PLAYERS],
) {
    const WORLD_W: f32 = 468.0;
    let next_info = unlocks.and_then(BroUnlocks::next_unlock_progress);
    let (unlock_header, unlock_prompt, bar_fill) =
        if let Some((bro_id, prev, next, left)) = next_info {
            let name = bro_defs::by_id(bro_id)
                .map(|b| b.name.to_uppercase())
                .unwrap_or_else(|| "NEXT BRO".to_string());
            let span = (next.saturating_sub(prev)).max(1) as f32;
            let done = unlocks
                .map(|u| u.freed_bros.saturating_sub(prev))
                .unwrap_or(0);
            let fill = (done as f32 / span).clamp(0.0, 1.0);
            let plural = if left == 1 { "RESCUE" } else { "RESCUES" };
            (
                format!("NEXT: {name}  ({done}/{})", next.saturating_sub(prev)),
                format!("{left} MORE {plural} TO NEXT UNLOCK"),
                fill,
            )
        } else {
            (
                "ALL CAMPAIGN BROS UNLOCKED!".to_string(),
                "FREEDOM DELIVERED!".to_string(),
                1.0,
            )
        };

    commands.entity(cam).with_children(|p| {
        // Subtle scrim keeping the fleeing chopper & fortress explosions visible.
        p.spawn((
            Sprite {
                image: white.clone(),
                color: Color::srgba(0.0, 0.0, 0.0, 0.24),
                custom_size: Some(Vec2::new(800.0, 600.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 602.0),
            VictoryOverlay,
        ));
        // Waving bright US flag strip across the top header behind "AREA LIBERATED".
        p.spawn((
            Sprite {
                image: sprites.flag_bright.clone(),
                color: Color::srgba(1.0, 1.0, 1.0, 0.42),
                custom_size: Some(Vec2::new(WORLD_W + 16.0, 68.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 74.0, 602.4),
            VictoryOverlay,
        ));
        for idx in 0..2 {
            p.spawn((
                Sprite {
                    image: sprites.flag_shadows.clone(),
                    color: Color::srgba(1.0, 1.0, 1.0, 0.22),
                    custom_size: Some(Vec2::new(SHADOW_TILE_W, 72.0)),
                    ..default()
                },
                Transform::from_xyz(idx as f32 * SHADOW_TILE_W, 74.0, 602.6 + idx as f32 * 0.05),
                VictoryOverlay,
                VictoryFlagShadow(idx),
            ));
        }

        // Original torn comic paper borders (`VictoryScreenTearTop` / `Bottom`).
        p.spawn((
            Sprite {
                image: sprites.tear_top.clone(),
                custom_size: Some(Vec2::new(WORLD_W, 50.5)),
                ..default()
            },
            Transform::from_xyz(0.0, 108.0, 603.0),
            VictoryOverlay,
        ));
        p.spawn((
            Sprite {
                image: white.clone(),
                color: Color::BLACK,
                custom_size: Some(Vec2::new(WORLD_W + 80.0, 120.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 192.0, 603.1),
            VictoryOverlay,
        ));
        p.spawn((
            Sprite {
                image: sprites.tear_bottom.clone(),
                custom_size: Some(Vec2::new(WORLD_W, 58.7)),
                ..default()
            },
            Transform::from_xyz(0.0, -104.0, 603.2),
            VictoryOverlay,
        ));
        p.spawn((
            Sprite {
                image: white.clone(),
                color: Color::BLACK,
                custom_size: Some(Vec2::new(WORLD_W + 80.0, 120.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -192.0, 603.3),
            VictoryOverlay,
        ));

        // Sliding `VictoryHolder` (`LevelOverScreen.VictoryHolder`, slides in from right).
        p.spawn((
            Transform::from_xyz(280.0, 0.0, 0.0),
            Visibility::Inherited,
            VictoryOverlay,
            VictoryBoard,
        ))
        .with_children(|board| {
            // Flag-masked 3D "AREA LIBERATED" heading (1024x256, 4:1 aspect).
            board.spawn((
                Sprite {
                    image: sprites.area_liberated.clone(),
                    custom_size: Some(Vec2::new(304.0, 76.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, 66.0, 606.0).with_scale(Vec3::splat(1.45)),
                VictoryBanner,
            ));

            // Right-hand comic stats column (`DeathsPanel`, `TimePanel`, `UnlocksPanel`).
            let col_x = 92.0;
            let panel_slice = SpriteImageMode::Sliced(TextureSlicer {
                border: BorderRect::all(20.0),
                center_scale_mode: SliceScaleMode::Stretch,
                sides_scale_mode: SliceScaleMode::Stretch,
                ..default()
            });

            // 1) `DeathsPanel` (`MenuSelectBarWhiteFilled`): fallen Mook icons + count.
            board.spawn((
                Sprite {
                    image: white.clone(),
                    color: Color::srgba(0.95, 0.96, 0.99, 0.95),
                    custom_size: Some(Vec2::new(196.0, 38.0)),
                    ..default()
                },
                Transform::from_xyz(col_x, 12.0, 606.9),
            ));
            board.spawn((
                Sprite {
                    image: sprites.panel.clone(),
                    image_mode: panel_slice.clone(),
                    custom_size: Some(Vec2::new(206.0, 46.0)),
                    ..default()
                },
                Transform::from_xyz(col_x, 12.0, 607.0),
            ));
            let kill_label = if stats.satan_killed {
                format!("MOOKS KILLED: {}  + SATAN!", stats.kills)
            } else {
                format!("MOOKS KILLED: {}", stats.kills)
            };
            board.spawn((
                Text2d::new(kill_label),
                TextFont {
                    font_size: FontSize::Px(17.0),
                    ..default()
                },
                TextColor(Color::srgb(0.08, 0.10, 0.16)),
                Transform::from_xyz(col_x, 25.0, 607.4).with_scale(Vec3::splat(0.46)),
            ));
            let mook_icons = (stats.kills as usize).min(MAX_KILL_ICONS);
            for i in 0..mook_icons {
                let row = i / 10;
                let col = i % 10;
                let ix = col_x - 76.0 + col as f32 * 16.5;
                let iy = 10.0 - row as f32 * 12.5;
                let is_satan = stats.satan_killed && i + 1 == mook_icons;
                let (img, rect, sz) = if is_satan {
                    (
                        sprites.satan_body.clone(),
                        Rect::new(5.0 * 32.0, 0.0, 6.0 * 32.0, 32.0),
                        Vec2::splat(18.0),
                    )
                } else {
                    (
                        sprites.mook_body.clone(),
                        Rect::new(5.0 * 32.0, 0.0, 6.0 * 32.0, 32.0),
                        Vec2::splat(16.0),
                    )
                };
                board.spawn((
                    Sprite {
                        image: img,
                        rect: Some(rect),
                        custom_size: Some(sz),
                        ..default()
                    },
                    Transform::from_xyz(ix, iy, 608.0 + i as f32 * 0.02)
                        .with_scale(Vec3::splat(0.001)),
                    VictoryKillIcon {
                        reveal_at: 0.18 + i as f32 * 0.055,
                    },
                ));
            }
            if stats.kills as usize > MAX_KILL_ICONS {
                board.spawn((
                    Text2d::new(format!("+{}", stats.kills as usize - MAX_KILL_ICONS)),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.85, 0.05, 0.08)),
                    Transform::from_xyz(col_x + 84.0, -2.0, 608.8).with_scale(Vec3::splat(0.45)),
                ));
            }

            // 2) `TimePanel`: mission clock in original crimson red.
            board.spawn((
                Sprite {
                    image: white.clone(),
                    color: Color::srgba(0.95, 0.96, 0.99, 0.95),
                    custom_size: Some(Vec2::new(196.0, 20.0)),
                    ..default()
                },
                Transform::from_xyz(col_x, -26.0, 608.9),
            ));
            board.spawn((
                Sprite {
                    image: sprites.panel.clone(),
                    image_mode: panel_slice.clone(),
                    custom_size: Some(Vec2::new(206.0, 26.0)),
                    ..default()
                },
                Transform::from_xyz(col_x, -26.0, 609.0),
            ));
            board.spawn((
                Text2d::new("TIME"),
                TextFont {
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(Color::srgb(0.10, 0.12, 0.20)),
                Transform::from_xyz(col_x - 62.0, -26.0, 609.3).with_scale(Vec3::splat(0.50)),
            ));
            board.spawn((
                Text2d::new(format_clock(0.0)),
                TextFont {
                    font_size: FontSize::Px(22.0),
                    ..default()
                },
                TextColor(Color::srgb(0.904, 0.007, 0.100)),
                Transform::from_xyz(col_x + 28.0, -26.0, 609.6).with_scale(Vec3::splat(0.58)),
                VictoryTimeText {
                    target_secs: stats.elapsed,
                },
            ));

            // 3) `UnlocksPanel` (`UnlockDisplay` portrait + progress bar + patriotic prompt).
            board.spawn((
                Sprite {
                    image: white.clone(),
                    color: Color::srgba(0.95, 0.96, 0.99, 0.95),
                    custom_size: Some(Vec2::new(196.0, 38.0)),
                    ..default()
                },
                Transform::from_xyz(col_x, -64.0, 609.9),
            ));
            board.spawn((
                Sprite {
                    image: sprites.panel.clone(),
                    image_mode: panel_slice,
                    custom_size: Some(Vec2::new(206.0, 44.0)),
                    ..default()
                },
                Transform::from_xyz(col_x, -64.0, 610.0),
            ));
            if let Some(avatar) = next_avatar {
                board.spawn((
                    Sprite {
                        image: avatar,
                        custom_size: Some(Vec2::splat(24.0)),
                        ..default()
                    },
                    Transform::from_xyz(col_x - 80.0, -64.0, 610.4),
                ));
            }
            board.spawn((
                Text2d::new(unlock_header),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(0.08, 0.11, 0.18)),
                Transform::from_xyz(col_x + 12.0, -51.0, 610.6).with_scale(Vec3::splat(0.42)),
            ));
            // Progress bar track + patriotic fill.
            let bar_w = 148.0;
            let bar_x = col_x + 12.0;
            board.spawn((
                Sprite {
                    image: white.clone(),
                    color: Color::srgb(0.10, 0.12, 0.20),
                    custom_size: Some(Vec2::new(bar_w, 7.0)),
                    ..default()
                },
                Transform::from_xyz(bar_x, -61.0, 610.8),
            ));
            let fill_w = (bar_w - 2.0) * bar_fill;
            if fill_w > 0.5 {
                board.spawn((
                    Sprite {
                        image: white.clone(),
                        color: Color::srgb(0.157, 0.608, 0.996),
                        custom_size: Some(Vec2::new(fill_w, 5.0)),
                        ..default()
                    },
                    Transform::from_xyz(bar_x - (bar_w - 2.0) * 0.5 + fill_w * 0.5, -61.0, 611.0),
                ));
            }
            // Dark comic pill under the alternating Red/White/Blue prompt.
            board.spawn((
                Sprite {
                    image: white,
                    color: Color::srgba(0.04, 0.06, 0.14, 0.94),
                    custom_size: Some(Vec2::new(156.0, 12.0)),
                    ..default()
                },
                Transform::from_xyz(col_x + 12.0, -75.0, 611.2),
            ));
            board.spawn((
                Text2d::new(unlock_prompt.clone()),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.10, 0.12)),
                Transform::from_xyz(col_x + 12.0, -75.0, 611.5).with_scale(Vec3::splat(0.39)),
                VictoryPrompt {
                    unlock_msg: unlock_prompt,
                },
            ));

            // 4) Bottom-left `ReadyPlayersPanel` (`LevelOverScreen.PlayerReadyFlag[0..4]`):
            // Solo keeps the single blue `P1` + waving `pixelFlag`; co-op (2..4P) shows
            // all four slots (`P1..P4`) in player colors (dimmed if unjoined), revealing
            // each player's waving `pixelFlag` as they press Fire to ready up.
            let joined_count = joined_mask.iter().filter(|&&j| j).count();
            if joined_count <= 1 {
                board.spawn((
                    Sprite {
                        image: sprites.pixel_flag.clone(),
                        custom_size: Some(Vec2::new(36.0, 31.5)),
                        ..default()
                    },
                    Transform::from_xyz(-154.0, -44.0, 612.0),
                    VictoryPixelFlag {
                        slot: 0,
                        coop_gated: false,
                    },
                ));
                board.spawn((
                    Text2d::new("P1"),
                    TextFont {
                        font_size: FontSize::Px(26.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.0, 0.42, 1.0)),
                    Transform::from_xyz(-154.0, -68.0, 612.3).with_scale(Vec3::splat(0.62)),
                ));
                board.spawn((
                    Text2d::new("RESCUES"),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.85, 0.90, 0.98)),
                    Transform::from_xyz(-96.0, -48.0, 612.5).with_scale(Vec3::splat(0.42)),
                ));
                board.spawn((
                    Text2d::new(format!("{}", stats.rescues)),
                    TextFont {
                        font_size: FontSize::Px(24.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.88, 0.22)),
                    Transform::from_xyz(-96.0, -65.0, 612.7).with_scale(Vec3::splat(0.60)),
                ));
            } else {
                const READY_XS: [f32; 4] = [-176.0, -142.0, -108.0, -74.0];
                for (i, &rx) in READY_XS.iter().enumerate() {
                    let joined = joined_mask[i];
                    let color = if joined {
                        platformer_core::coop::DEFAULT_COOP_COLORS[i]
                    } else {
                        Color::srgb(0.32, 0.34, 0.40)
                    };
                    if joined {
                        board.spawn((
                            Sprite {
                                image: sprites.pixel_flag.clone(),
                                custom_size: Some(Vec2::new(26.0, 22.8)),
                                ..default()
                            },
                            Transform::from_xyz(rx, -44.0, 612.0 + i as f32 * 0.05),
                            Visibility::Hidden,
                            VictoryPixelFlag {
                                slot: i as u8,
                                coop_gated: true,
                            },
                        ));
                    }
                    board.spawn((
                        Text2d::new(format!("P{}", i + 1)),
                        TextFont {
                            font_size: FontSize::Px(24.0),
                            ..default()
                        },
                        TextColor(color),
                        Transform::from_xyz(rx, -66.0, 612.3 + i as f32 * 0.05)
                            .with_scale(Vec3::splat(0.56)),
                    ));
                }
                board.spawn((
                    Text2d::new(format!("RESCUES: {}", stats.rescues)),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.88, 0.22)),
                    Transform::from_xyz(-125.0, -84.0, 612.7).with_scale(Vec3::splat(0.45)),
                ));
            }
            board.spawn((
                Text2d::new("[FIRE / ENTER] CONTINUE   |   [ESC] MENU"),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.82, 0.88, 0.98)),
                Transform::from_xyz(0.0, -114.0, 613.0).with_scale(Vec3::splat(0.42)),
            ));
        });
    });
}

/// Animates the `"AREA LIBERATED"` victory screen: right-to-center slide-in,
/// title slam, scrolling US flag shadows, staggered Mook kill pops, crimson
/// clock count-up, waving `pixelFlag`, and Red/White/Blue alternating prompt.
#[allow(clippy::type_complexity)]
pub fn animate_victory_overlay(
    time: Res<Time>,
    extraction: Res<ExtractionState>,
    mut set: ParamSet<(
        Query<&mut Transform, With<VictoryBoard>>,
        Query<&mut Transform, With<VictoryBanner>>,
        Query<(&VictoryFlagShadow, &mut Transform)>,
        Query<(&VictoryTimeText, &mut Text2d)>,
        Query<(&VictoryKillIcon, &mut Transform)>,
        Query<(&VictoryPrompt, &mut Text2d, &mut TextColor)>,
        Query<(&VictoryPixelFlag, &mut Transform, &mut Visibility)>,
    )>,
) {
    if !extraction.is_over() || !extraction.overlay_spawned {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let shown = (extraction.timer - BANNER_DELAY).max(0.0);

    // 1) Slide `VictoryHolder` in from the right (`LevelOverScreen.cs:357`).
    for mut tf in &mut set.p0() {
        tf.translation.x = tf.translation.x.lerp(0.0, (dt * 10.0).min(1.0));
    }
    // 2) Slam-in scale for the flag-filled 3D `"AREA LIBERATED"` title.
    let slam = (shown / 0.22).clamp(0.0, 1.0);
    let title_scale = 1.45 - 0.45 * (1.0 - (1.0 - slam) * (1.0 - slam));
    for mut tf in &mut set.p1() {
        tf.scale = Vec3::splat(title_scale);
    }
    // 3) Waving flag shadow scroll.
    let scroll = (shown * 190.0).rem_euclid(SHADOW_TILE_W);
    for (shadow, mut tf) in &mut set.p2() {
        tf.translation.x = scroll - SHADOW_TILE_W + shadow.0 as f32 * SHADOW_TILE_W;
    }
    // 4) Counting-up mission clock.
    let clock_frac = (shown / 0.85).clamp(0.0, 1.0);
    for (vt, mut text) in &mut set.p3() {
        text.0 = format_clock(vt.target_secs * clock_frac);
    }
    // 5) Staggered Mook death icon pops.
    for (icon, mut tf) in &mut set.p4() {
        if shown < icon.reveal_at {
            tf.scale = Vec3::splat(0.001);
        } else {
            let p = ((shown - icon.reveal_at) / 0.14).clamp(0.0, 1.0);
            let pop = 1.0 + (1.0 - p) * 0.45;
            tf.scale = Vec3::splat(pop);
        }
    }
    // 6) Alternating unlock/continue text with Red -> White -> Blue -> White cycle.
    let show_continue = ((shown / 2.0).floor() as u32) % 2 == 1;
    let color = patriotic_cycle_color(shown);
    for (prompt, mut text, mut col) in &mut set.p5() {
        text.0 = if show_continue {
            "PRESS FIRE TO CONTINUE".to_string()
        } else {
            prompt.unlock_msg.clone()
        };
        col.0 = color;
    }
    // 7) Subtle patriotic wave & per-player co-op ready flag visibility.
    for (flag, mut tf, mut vis) in &mut set.p6() {
        tf.rotation = Quat::from_rotation_z((shown * 4.5).sin() * 0.08);
        if flag.coop_gated {
            let ready = extraction
                .ready_players
                .get(flag.slot as usize)
                .copied()
                .unwrap_or(false);
            vis.set_if_neq(if ready {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}
