//! End-of-mission extraction helicopter, fortress demolition chain, and
//! original `"AREA LIBERATED"` victory screen (`LevelOverScreen.cs` +
//! `UnlockDisplay.cs` + `End level screen` prefab).
//!
//! Prefab layout reversed from `Helicopter` (`path_id = 4156422247645084611`):
//! - Body: `Helicopter_spin` (96x64 frames, `offset = (0, 34)`). Frame 5 faces
//!   left (inbound), frames 5..=11 spin to face right with the US flag visible.
//! - Top rotor: `Helicopter_Rotor_Spin` (96x16, 4 frames @ 0.0167 s), local `(0, 41)`.
//! - Tail rotor: `Mookcopter_SideBlade` (32x32, `ObjectRotate.speed = 3000 deg/s`),
//!   local `(+34, 29.76)` when facing left / `(-34, 29.76)` when facing right.
//! - Rope ladder: 7 rungs of `helicopter_ropeladder` (8x8) at local `(8, -0.95 - i*8)`.
//!
//! Victory screen layout reversed from `End level screen` (`LevelOverScreen.cs`):
//! - `TopTear` (`VictoryScreenTearTop`) & `BottomTear` (`VictoryScreenTearBottom`)
//!   black torn comic borders framing the live getaway & fortress explosions.
//! - Waving bright US flag (`flagUSBright` + scrolling `flagShadows`) behind
//!   the US-flag-filled 3D `"AREA LIBERATED"` title (`areaLiberated` +
//!   `areaLiberatedMask` + `flagUSBright`).
//! - Right-hand sliding `VictoryHolder` (`Lerp(..., dt * 10)`) with three white
//!   comic cards (`MenuSelectBarWhiteFilled`):
//!   1. `DeathsPanel`: fallen Mook corpses slamming in rows + kill tally.
//!   2. `TimePanel`: counting-up mission timer in crimson red (`rgb(0.904, 0.007, 0.100)`).
//!   3. `UnlocksPanel`: `UnlockDisplay` upcoming bro portrait + rescue progress
//!      bar + alternating `"N MORE RESCUES TO NEXT UNLOCK"` / `"PRESS FIRE TO CONTINUE"`
//!      cycling Red -> White -> Blue -> White.
//! - Bottom-left `ReadyPlayersPanel`: blue `P1` (`rgb(0.0, 0.42, 1.0)`) with
//!   waving `pixelFlag`.

use std::path::Path;

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::assets::{HudSprites, bro_defs, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::flight::Flight;
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    BroUnlocks, Explosion, GunVisual, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y,
};
use crate::save::CampaignProgress;
use crate::terrain::TerrainGrid;
use crate::triggers::{HIDDEN_EXPLOSIVES, LevelCue};
use crate::world_map::progress::{Journey, next_mission};

pub const Z_HELI: f32 = -70.0;

const HELI_FRAME_W: f32 = 96.0;
const HELI_FRAME_H: f32 = 64.0;
const ROTOR_FRAME_W: f32 = 96.0;
const ROTOR_FRAME_H: f32 = 16.0;
const ROTOR_FRAMES: usize = 4;
const ROTOR_FRAME_TIME: f32 = 0.0167;
const TAIL_ROTATE_RAD_PER_SEC: f32 = 3000.0_f32.to_radians();
const LADDER_RUNGS: usize = 7;
const LADDER_X: f32 = 8.0;
const LADDER_TOP_Y: f32 = -0.95;
const LADDER_STEP_Y: f32 = 8.0;
const LEAVE_MOVEMENT_M: f32 = 1.5;
/// `winTimer`.
const BANNER_DELAY: f32 = 2.0;
const VICTORY_AUTO_RESTART: f32 = 14.0;
const VICTORY_SKIP_DELAY: f32 = BANNER_DELAY + 0.85;
/// `MinibossEndCheck`: how long the 15 blasts take, and how long nothing hurts
/// the hero.
const MINIBOSS_BLASTS: f32 = 3.1;
const MINIBOSS_SHIELD: f32 = 30.0;
/// How fast the camera leaves the wreck.
const WRECK_VIEW_SPEED: f32 = 60.0;
const SHADOW_TILE_W: f32 = 512.0;
const MAX_KILL_ICONS: usize = 20;

/// Deterministic offsets around the Satan fortress for the getaway demolition.
const BASE_BLASTS: [(f32, f32, f32); 12] = [
    (-24.0, 4.0, 42.0),
    (20.0, 12.0, 46.0),
    (-56.0, -8.0, 44.0),
    (48.0, 0.0, 48.0),
    (-8.0, -16.0, 50.0),
    (-84.0, 8.0, 40.0),
    (68.0, -12.0, 44.0),
    (-40.0, 24.0, 42.0),
    (12.0, -24.0, 52.0),
    (-72.0, -20.0, 44.0),
    (36.0, 20.0, 46.0),
    (0.0, 6.0, 56.0),
];

#[derive(Resource, Clone)]
pub struct ExtractionSprites {
    pub body: Handle<Image>,
    pub rotor: Handle<Image>,
    pub tail_blade: Handle<Image>,
    pub ladder_rung: Handle<Image>,
    pub area_liberated: Handle<Image>,
    pub tear_top: Handle<Image>,
    pub tear_bottom: Handle<Image>,
    pub panel: Handle<Image>,
    pub flag_bright: Handle<Image>,
    pub flag_shadows: Handle<Image>,
    pub pixel_flag: Handle<Image>,
    pub mook_body: Handle<Image>,
    pub satan_body: Handle<Image>,
}

impl ExtractionSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let load = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(err) => {
                    error!(%err);
                    images.add(rgba_to_image(2, 2, [255, 0, 255, 255].repeat(4), false))
                }
            }
        };
        Self {
            body: load("props/heli_spin_sheet.rgba", images),
            rotor: load("props/heli_rotor_sheet.rgba", images),
            tail_blade: load("props/heli_tail_blade.rgba", images),
            ladder_rung: load("props/heli_ladder_rung.rgba", images),
            area_liberated: load("props/area_liberated.rgba", images),
            tear_top: load("props/victory_tear_top.rgba", images),
            tear_bottom: load("props/victory_tear_bottom.rgba", images),
            panel: load("props/victory_panel.rgba", images),
            flag_bright: load("props/victory_flag_bright.rgba", images),
            flag_shadows: load("cutscenes/flag_shadows.rgba", images),
            pixel_flag: load("props/pixel_flag.rgba", images),
            mook_body: load("enemies/mook_body.rgba", images),
            satan_body: load("enemies/satan_body.rgba", images),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExtractionPhase {
    #[default]
    Inactive,
    Approaching,
    Hovering,
    Leaving,
    /// The level is over without a helicopter.
    Won,
}

#[derive(Resource, Default)]
pub struct ExtractionState {
    pub phase: ExtractionPhase,
    pub checkpoint: Vec2,
    pub hover_pos: Vec2,
    pub timer: f32,
    pub rotor_time: f32,
    pub turn_frame: f32,
    pub next_boom: f32,
    pub booms_fired: usize,
    pub overlay_spawned: bool,
    pub heli_spawned: bool,
    /// Seconds until the level is over.
    ends_in: Option<f32>,
    /// `SetAllHeroesInvulnerable`, which the hero has not got yet.
    shield: f32,
    /// The camera looks at the end of a miniboss.
    pub wreck: Option<Vec2>,
    in_portal: bool,
}

impl ExtractionState {
    /// `GameModeController.LevelFinish` in `delay` seconds.
    pub fn finish_in(&mut self, delay: f32) {
        self.ends_in.get_or_insert(delay);
    }

    /// `MinibossEndCheck`, for as long as the dead miniboss falls and blows up.
    pub fn finish_miniboss(&mut self, wreck: Vec2) {
        if self.wreck.is_none() {
            self.finish_in(MINIBOSS_BLASTS);
            self.protect(MINIBOSS_SHIELD);
        }
        if !self.is_over() {
            self.wreck = Some(wreck + Vec2::new(0.0, 24.0));
        }
    }

    /// `HeroController.SetAllHeroesInvulnerable`.
    pub fn protect(&mut self, seconds: f32) {
        self.shield = seconds;
    }

    /// `IsLevelFinished`.
    pub fn is_over(&self) -> bool {
        matches!(self.phase, ExtractionPhase::Leaving | ExtractionPhase::Won)
    }

    pub fn call(&mut self, checkpoint: Vec2, world_size: Vec2) {
        if self.phase != ExtractionPhase::Inactive {
            return;
        }
        self.phase = ExtractionPhase::Approaching;
        self.checkpoint = checkpoint;
        // Hover just above the final checkpoint so the 56 px rope ladder
        // dangles ~15 px off the platform surface and is easy to jump onto.
        let hover_x = (checkpoint.x + 24.0).clamp(64.0, (world_size.x - 64.0).max(64.0));
        let hover_y = (checkpoint.y + 56.0).min((world_size.y - 72.0).max(checkpoint.y + 40.0));
        self.hover_pos = Vec2::new(hover_x, hover_y);
        self.timer = 0.0;
        self.rotor_time = 0.0;
        self.turn_frame = 5.0;
        self.next_boom = 0.12;
        self.booms_fired = 0;
        self.overlay_spawned = false;
        self.heli_spawned = false;
    }

    /// `SuckIntoPortal` and `LevelFinish`.
    pub fn leave_through_portal(&mut self) {
        self.phase = ExtractionPhase::Won;
        self.timer = 0.0;
        self.in_portal = true;
        self.protect(f32::INFINITY);
    }

    pub fn is_in_portal(&self) -> bool {
        self.in_portal
    }

    /// The hero hangs on the ladder or spins in the portal.
    pub fn is_boarded(&self) -> bool {
        self.phase == ExtractionPhase::Leaving || self.in_portal
    }

    pub fn heli_active(&self) -> bool {
        !matches!(self.phase, ExtractionPhase::Inactive | ExtractionPhase::Won)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Component)]
pub struct ExtractionHeli;

#[derive(Component)]
pub struct ExtractionHeliBody;

#[derive(Component)]
pub struct ExtractionRotor;

#[derive(Component)]
pub struct ExtractionTailBlade;

#[derive(Component)]
pub struct ExtractionLadder;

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
pub struct VictoryPixelFlag;

fn heli_body_rect(frame: usize) -> Rect {
    let f = frame.min(11) as f32;
    Rect::new(
        f * HELI_FRAME_W,
        0.0,
        (f + 1.0) * HELI_FRAME_W,
        HELI_FRAME_H,
    )
}

fn format_clock(secs: f32) -> String {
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

fn spawn_helicopter(commands: &mut Commands, sprites: &ExtractionSprites, start: Vec2) {
    commands
        .spawn((
            Transform::from_xyz(start.x, start.y, Z_HELI),
            Visibility::Inherited,
            ExtractionHeli,
        ))
        .with_children(|p| {
            // Body (`offset = (0, 34)`).
            p.spawn((
                Sprite {
                    image: sprites.body.clone(),
                    rect: Some(heli_body_rect(5)),
                    custom_size: Some(Vec2::new(HELI_FRAME_W, HELI_FRAME_H)),
                    ..default()
                },
                Transform::from_xyz(0.0, 34.0, 0.0),
                ExtractionHeliBody,
            ));
            // Main top rotor (`local = (0, 44)` sits cleanly atop the mast).
            p.spawn((
                Sprite {
                    image: sprites.rotor.clone(),
                    rect: Some(Rect::new(0.0, 0.0, ROTOR_FRAME_W, ROTOR_FRAME_H)),
                    custom_size: Some(Vec2::new(ROTOR_FRAME_W, ROTOR_FRAME_H)),
                    flip_x: true,
                    ..default()
                },
                Transform::from_xyz(0.0, 44.0, 0.2),
                ExtractionRotor,
            ));
            // Tail rotor (`local = (34, 29.76)` when facing left; `offset.z = -42`
            // draws in front of body `-40`).
            p.spawn((
                Sprite {
                    image: sprites.tail_blade.clone(),
                    custom_size: Some(Vec2::splat(32.0)),
                    ..default()
                },
                Transform::from_xyz(34.0, 29.76, 0.25),
                ExtractionTailBlade,
            ));
            // 7-rung rope ladder (`local = (8, -0.95 - i*8)`), hidden while inbound.
            for i in 0..LADDER_RUNGS {
                p.spawn((
                    Sprite {
                        image: sprites.ladder_rung.clone(),
                        custom_size: Some(Vec2::splat(8.0)),
                        ..default()
                    },
                    Transform::from_xyz(
                        LADDER_X,
                        LADDER_TOP_Y - i as f32 * LADDER_STEP_Y,
                        -0.1 - i as f32 * 0.005,
                    ),
                    Visibility::Hidden,
                    ExtractionLadder,
                ));
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn spawn_victory_overlay(
    commands: &mut Commands,
    cam: Entity,
    sprites: &ExtractionSprites,
    white: Handle<Image>,
    next_avatar: Option<Handle<Image>>,
    stats: crate::menu::MissionStats,
    unlocks: Option<&BroUnlocks>,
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

            // 4) Bottom-left `ReadyPlayersPanel`: blue `P1` + waving `pixelFlag`.
            board.spawn((
                Sprite {
                    image: sprites.pixel_flag.clone(),
                    custom_size: Some(Vec2::new(36.0, 31.5)),
                    ..default()
                },
                Transform::from_xyz(-154.0, -44.0, 612.0),
                VictoryPixelFlag,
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

/// Optional offscreen verification hook: `BF_EXTRACT=1` calls the helicopter
/// immediately above the final checkpoint; `BF_EXTRACT=2` boards immediately
/// to test the getaway demolition and `AREA LIBERATED` overlay; `BF_EXTRACT=demo`
/// also seeds representative kill/rescue/time stats for full visual verification.
pub fn debug_trigger_extraction(
    grid: Res<TerrainGrid>,
    mut extraction: ResMut<ExtractionState>,
    mut stats: Option<ResMut<crate::menu::MissionStats>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let Ok(mode) = std::env::var("BF_EXTRACT") else {
        return;
    };
    *done = true;
    let cp = Vec2::new(49.0 * TILE, 27.0 * TILE);
    extraction.call(cp, grid.world_size());
    let m = mode.trim();
    if m == "2" || m == "demo" {
        extraction.phase = ExtractionPhase::Leaving;
        extraction.timer = 0.0;
        if m == "demo"
            && let Some(st) = stats.as_deref_mut()
        {
            st.kills = 14;
            st.satan_killed = true;
            st.rescues = 2;
            st.elapsed = 83.47;
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct ExtractionMenu<'w> {
    pub stats: Option<Res<'w, crate::menu::MissionStats>>,
    pub screen: Option<ResMut<'w, crate::menu::GameScreen>>,
    pub campaign: Option<ResMut<'w, crate::level::CampaignState>>,
    pub menu_state: Option<ResMut<'w, crate::menu::MenuState>>,
    pub unlocks: Option<Res<'w, BroUnlocks>>,
    pub progress: Option<ResMut<'w, CampaignProgress>>,
    pub flight: Option<ResMut<'w, Flight>>,
    pub journey: Option<ResMut<'w, Journey>>,
}

impl ExtractionMenu<'_> {
    /// The next mission with the same bro, after a flight if it is elsewhere.
    /// The missions from the map lead back to it from a liberated territory.
    fn go_on(&mut self, fail: &mut MissionFail) {
        let Some(camp) = self.campaign.as_deref_mut() else {
            fail.restart = true;
            return;
        };
        if let Some(ms) = self.menu_state.as_deref_mut() {
            ms.keep_bro_on_restart = true;
        }
        let old = camp.territory();
        if let (Some(journey), Some(progress)) =
            (self.journey.as_deref_mut(), self.progress.as_deref())
            && journey.is_on
        {
            let Some(mission) = next_mission(old, progress) else {
                journey.freed = Some(old);
                if let Some(screen) = self.screen.as_deref_mut() {
                    *screen = GameScreen::Map;
                }
                return;
            };
            camp.index = mission;
        } else {
            camp.advance();
        }
        if let Some(flight) = self.flight.as_deref_mut() {
            flight.is_due = camp.territory() != old;
        }
        if let Some(ms) = self.menu_state.as_deref_mut() {
            ms.selected_mission = camp.index;
        }
        fail.restart = true;
    }
}

/// Drives the extraction helicopter approach, rope-ladder boarding, getaway
/// spin/ascent, base demolition chain, and `"AREA LIBERATED"` victory flow.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_extraction(
    mut commands: Commands,
    time: Res<Time>,
    input: Option<Res<PlayerInput>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut menu: ExtractionMenu,
    sprites: Option<Res<ExtractionSprites>>,
    hud: Option<Res<HudSprites>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut extraction: ResMut<ExtractionState>,
    mut fail: ResMut<MissionFail>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut booms: MessageWriter<Explosion>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut set: ParamSet<(
        Query<&mut Transform, With<ExtractionHeli>>,
        Query<&mut Sprite, With<ExtractionHeliBody>>,
        Query<&mut Sprite, With<ExtractionRotor>>,
        Query<&mut Transform, With<ExtractionTailBlade>>,
        Query<&mut Visibility, With<ExtractionLadder>>,
        Query<
            (
                &mut Player,
                &mut Transform,
                &mut Sprite,
                Option<&PlayerIntro>,
                Option<&mut PlayerLife>,
            ),
            Without<ExtractionHeli>,
        >,
        Query<&mut Visibility, With<GunVisual>>,
    )>,
) {
    if fail.active {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    if extraction.shield > 0.0
        && let Ok((.., Some(mut life))) = set.p5().single_mut()
    {
        life.invuln = life.invuln.max(extraction.shield);
        extraction.shield = 0.0;
    }
    if let Some(left) = &mut extraction.ends_in {
        *left -= dt;
        if *left <= 0.0 && !extraction.is_over() {
            extraction.phase = ExtractionPhase::Won;
            extraction.timer = 0.0;
        }
    }
    if extraction.phase == ExtractionPhase::Inactive {
        return;
    }
    extraction.rotor_time += dt;

    if extraction.heli_active() && !extraction.heli_spawned {
        extraction.heli_spawned = true;
        if let Some(sprites) = sprites.as_deref() {
            let start = if extraction.phase == ExtractionPhase::Leaving {
                extraction.hover_pos
            } else {
                extraction.hover_pos + Vec2::new(260.0, 96.0)
            };
            spawn_helicopter(&mut commands, sprites, start);
        }
        return;
    }

    // Spin top & tail rotors whenever the helicopter is active.
    let rotor_idx = ((extraction.rotor_time / ROTOR_FRAME_TIME) as usize) % ROTOR_FRAMES;
    for mut r in &mut set.p2() {
        r.rect = Some(Rect::new(
            rotor_idx as f32 * ROTOR_FRAME_W,
            0.0,
            (rotor_idx + 1) as f32 * ROTOR_FRAME_W,
            ROTOR_FRAME_H,
        ));
    }
    for mut tail in &mut set.p3() {
        tail.rotate_z(TAIL_ROTATE_RAD_PER_SEC * dt);
    }

    match extraction.phase {
        ExtractionPhase::Inactive => {}
        ExtractionPhase::Won => {
            extraction.timer += dt;
            if let Some(wreck) = &mut extraction.wreck {
                wreck.y += WRECK_VIEW_SPEED * dt;
            }
        }
        ExtractionPhase::Approaching => {
            let target = extraction.hover_pos;
            let mut arrived = false;
            if let Ok(mut htf) = set.p0().single_mut() {
                let pos = htf.translation.truncate();
                let diff = target - pos;
                let dist = diff.length();
                let step = (150.0 * dt).min(dist);
                if dist <= 3.0 {
                    htf.translation.x = target.x;
                    htf.translation.y = target.y;
                    arrived = true;
                } else {
                    let next = pos + diff / dist * step;
                    htf.translation.x = next.x;
                    htf.translation.y = next.y;
                }
            }
            if arrived {
                extraction.phase = ExtractionPhase::Hovering;
                extraction.timer = 0.0;
                for mut vis in &mut set.p4() {
                    *vis = Visibility::Inherited;
                }
            }
        }
        ExtractionPhase::Hovering => {
            extraction.timer += dt;
            let bob = (extraction.timer * 3.0).sin() * 3.0;
            let heli_pos = extraction.hover_pos + Vec2::new(0.0, bob);
            if let Ok(mut htf) = set.p0().single_mut() {
                htf.translation.x = heli_pos.x;
                htf.translation.y = heli_pos.y;
            }
            for mut vis in &mut set.p4() {
                *vis = Visibility::Inherited;
            }
            // Check if the living hero touches the dangling rope ladder.
            let ladder_x = heli_pos.x + LADDER_X;
            let ladder_top = heli_pos.y + LADDER_TOP_Y + 8.0;
            let ladder_bot = heli_pos.y + LADDER_TOP_Y - (LADDER_RUNGS as f32) * LADDER_STEP_Y;
            let boarded = set
                .p5()
                .single()
                .ok()
                .is_some_and(|(_, ptf, _, intro, life)| {
                    if intro.is_some_and(|i| i.pending) || life.is_some_and(|l| l.dead) {
                        return false;
                    }
                    let feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                    (feet.x - ladder_x).abs() <= 14.0
                        && feet.y + 19.0 >= ladder_bot
                        && feet.y <= ladder_top
                });
            if boarded {
                extraction.phase = ExtractionPhase::Leaving;
                extraction.timer = 0.0;
                extraction.turn_frame = 5.0;
                extraction.next_boom = 0.12;
                extraction.booms_fired = 0;
                for mut gv in &mut set.p6() {
                    *gv = Visibility::Hidden;
                }
            }
        }
        ExtractionPhase::Leaving => {
            extraction.timer += dt;
            for mut vis in &mut set.p4() {
                *vis = Visibility::Inherited;
            }
            // Spin from left-facing frame 5 to right-facing frame 11 (US flag).
            if extraction.turn_frame < 11.0 {
                extraction.turn_frame = (extraction.turn_frame + dt * 15.0).min(11.0);
                let frame = extraction.turn_frame.round() as usize;
                for mut body in &mut set.p1() {
                    body.rect = Some(heli_body_rect(frame));
                }
                if frame >= 8 {
                    for mut tail in &mut set.p3() {
                        tail.translation.x = -34.0;
                    }
                }
            }

            // Ascend and fly away to the right (`leaveMovementM = 1.5`).
            let mut heli_pos = extraction.hover_pos;
            if let Ok(mut htf) = set.p0().single_mut() {
                let ramp = (extraction.timer / 0.5).min(1.0);
                htf.translation.x += 80.0 * LEAVE_MOVEMENT_M * ramp * dt;
                htf.translation.y += 26.0 * LEAVE_MOVEMENT_M * ramp * dt;
                heli_pos = htf.translation.truncate();
            }

            // Attach the hero to the rope ladder (hanging/climbing frame).
            if let Ok((mut player, mut ptf, mut psprite, _, _)) = set.p5().single_mut() {
                player.vel = Vec2::ZERO;
                player.facing = 1.0;
                ptf.translation.x = heli_pos.x + LADDER_X;
                ptf.translation.y = heli_pos.y - 36.0 + SPRITE_OFFSET_Y;
                psprite.flip_x = false;
                psprite.rect = Some(Rect::new(0.0, 5.0 * 32.0, 32.0, 6.0 * 32.0));
            }
            for mut gv in &mut set.p6() {
                *gv = Visibility::Hidden;
            }

            // Chain-reaction demolition across the Satan fortress below.
            if extraction.booms_fired < BASE_BLASTS.len()
                && extraction.timer >= extraction.next_boom
            {
                let (dx, dy, radius) = BASE_BLASTS[extraction.booms_fired];
                booms.write(Explosion {
                    pos: extraction.checkpoint + Vec2::new(dx, dy),
                    radius,
                    damage: 25,
                    units: HIDDEN_EXPLOSIVES,
                    ..default()
                });
                extraction.booms_fired += 1;
                extraction.next_boom += 0.15;
            }
        }
    }
    if !extraction.is_over() {
        return;
    }

    // Spawn the `"AREA LIBERATED"` victory screen.
    if !extraction.overlay_spawned && extraction.timer >= BANNER_DELAY {
        extraction.overlay_spawned = true;
        emit_sfx(&mut sfx, Sfx::AnnouncerCelebration);
        if let (Some(prog), Some(camp)) = (menu.progress.as_deref_mut(), menu.campaign.as_deref()) {
            prog.mark_completed(camp.index);
        }
        if let (Some(sprites), Ok(cam)) = (sprites.as_deref(), cam_q.single()) {
            let white = hud.as_deref().map(|h| h.white.clone()).unwrap_or_else(|| {
                images
                    .as_deref_mut()
                    .map(|imgs| imgs.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false)))
                    .unwrap_or_default()
            });
            let next_avatar = menu
                .unlocks
                .as_deref()
                .and_then(BroUnlocks::next_unlock_progress)
                .and_then(|(bro_id, _, _, _)| {
                    let path = local_assets_dir().join(format!("props/avatar_{bro_id}.rgba"));
                    let (w, h, px) = read_rgba_file(&path).ok()?;
                    images
                        .as_deref_mut()
                        .map(|imgs| imgs.add(rgba_to_image(w, h, px, false)))
                })
                .or_else(|| hud.as_deref().map(|h| h.avatar.clone()));
            let stats = menu.stats.as_deref().copied().unwrap_or_default();
            spawn_victory_overlay(
                &mut commands,
                cam,
                sprites,
                white,
                next_avatar,
                stats,
                menu.unlocks.as_deref(),
            );
        }
    }

    let to_menu = extraction.timer >= VICTORY_SKIP_DELAY
        && keys
            .as_deref()
            .is_some_and(|k| k.just_pressed(KeyCode::Escape));
    let skip = extraction.timer >= VICTORY_SKIP_DELAY
        && (input.as_deref().is_some_and(|i| {
            i.jump_button_just_pressed || i.fire_just_pressed || i.respawn_just_pressed
        }) || keys
            .as_deref()
            .is_some_and(|k| k.just_pressed(KeyCode::Enter)));
    if to_menu {
        if let Some(sc) = menu.screen.as_deref_mut() {
            *sc = crate::menu::GameScreen::MainMenu;
        }
        fail.restart = true;
    } else if extraction.timer >= VICTORY_AUTO_RESTART || skip {
        menu.go_on(&mut fail);
    }
}

/// `Fader`: the share of the black picture.
#[derive(Component)]
pub struct LevelFade(f32);

/// `LevelEventActionType.GoToLevelSilent`: the next level without a victory.
pub fn leave_level(
    time: Res<Time>,
    mut commands: Commands,
    mut cues: MessageReader<LevelCue>,
    mut menu: ExtractionMenu,
    mut fail: ResMut<MissionFail>,
    camera: Query<Entity, With<ParallaxCamera>>,
    mut fades: Query<(&mut LevelFade, &mut Sprite)>,
) {
    let is_called = cues.read().filter(|cue| cue.kind == 6).count() > 0;
    let Ok((mut fade, mut black)) = fades.single_mut() else {
        if is_called && let Ok(camera) = camera.single() {
            commands.spawn((
                LevelFade(0.0),
                Sprite::from_color(Color::NONE, Vec2::new(800.0, 600.0)),
                Transform::from_xyz(0.0, 0.0, 600.0),
                ChildOf(camera),
            ));
        }
        return;
    };
    // `Fader.FadeSolid(2f)`.
    fade.0 += 2.0 * time.delta_secs();
    black.color = Color::BLACK.with_alpha(fade.0.min(1.0));
    if fade.0 >= 1.0 {
        if let (Some(progress), Some(campaign)) =
            (menu.progress.as_deref_mut(), menu.campaign.as_deref())
        {
            progress.mark_completed(campaign.index);
        }
        fail.active = false;
        menu.go_on(&mut fail);
    }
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
        Query<&mut Transform, With<VictoryPixelFlag>>,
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
    // 7) Subtle patriotic wave on the bottom-left `pixelFlag`.
    for mut tf in &mut set.p6() {
        tf.rotation = Quat::from_rotation_z((shown * 4.5).sin() * 0.08);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn test_sprites() -> ExtractionSprites {
        ExtractionSprites {
            body: Handle::default(),
            rotor: Handle::default(),
            tail_blade: Handle::default(),
            ladder_rung: Handle::default(),
            area_liberated: Handle::default(),
            tear_top: Handle::default(),
            tear_bottom: Handle::default(),
            panel: Handle::default(),
            flag_bright: Handle::default(),
            flag_shadows: Handle::default(),
            pixel_flag: Handle::default(),
            mook_body: Handle::default(),
            satan_body: Handle::default(),
        }
    }

    #[test]
    fn extraction_approaches_hovers_boards_explodes_base_and_finishes() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ExtractionState::default());
        app.insert_resource(MissionFail::default());
        app.insert_resource(PlayerInput::default());
        app.insert_resource(crate::menu::MissionStats {
            elapsed: 42.5,
            kills: 6,
            satan_killed: true,
            rescues: 1,
        });
        app.insert_resource(BroUnlocks::default());
        app.insert_resource(CampaignProgress::default());
        app.insert_resource(crate::level::CampaignState::default());
        app.insert_resource(test_sprites());
        let cp = Vec2::new(49.0 * TILE, 27.0 * TILE);
        app.world_mut()
            .resource_mut::<ExtractionState>()
            .call(cp, Vec2::new(76.0 * TILE, 38.0 * TILE));

        let hover = app.world().resource::<ExtractionState>().hover_pos;
        // Spawn hero right under the helicopter's rope ladder.
        let player_e = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(hover.x + LADDER_X, hover.y - 36.0 + SPRITE_OFFSET_Y, 0.0),
                Player {
                    spawn: cp,
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 0,
                    action: crate::player::Action::Idle,
                    frame: 0,
                    frame_counter: 0.0,
                    frame_rate: 0.0667,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    jump_hold: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 6,
                    using_special: false,
                    special_thrown: false,
                },
            ))
            .id();
        app.world_mut()
            .spawn((ParallaxCamera, Transform::default()));
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_extraction,
                animate_victory_overlay,
            )
                .chain(),
        );

        // Helicopter spawns, flies in to hover, and hero boards the ladder.
        for _ in 0..160 {
            app.update();
            if app.world().resource::<ExtractionState>().phase == ExtractionPhase::Leaving {
                break;
            }
        }
        assert_eq!(
            app.world().resource::<ExtractionState>().phase,
            ExtractionPhase::Leaving,
            "hero boarded hovering helicopter"
        );
        let start_x = app
            .world()
            .get::<Transform>(player_e)
            .unwrap()
            .translation
            .x;

        // Fly away, detonate base, display AREA LIBERATED + animate panels.
        let mut total_booms = 0usize;
        for _ in 0..180 {
            app.update();
            for boom in app
                .world_mut()
                .resource_mut::<Messages<Explosion>>()
                .drain()
            {
                assert_eq!(boom.units, HIDDEN_EXPLOSIVES);
                total_booms += 1;
            }
        }
        let end_x = app
            .world()
            .get::<Transform>(player_e)
            .unwrap()
            .translation
            .x;
        assert!(end_x > start_x + 100.0, "helicopter carried hero away");
        assert_eq!(
            total_booms,
            BASE_BLASTS.len(),
            "all base demolition blasts fired"
        );
        assert!(
            app.world().resource::<ExtractionState>().overlay_spawned,
            "AREA LIBERATED overlay spawned"
        );
        assert!(
            app.world().resource::<CampaignProgress>().is_completed(0),
            "mission marked liberated in CampaignProgress"
        );
        // Verify victory screen animated the sliding board & kill icons & timer.
        let board_x = app
            .world_mut()
            .query_filtered::<&Transform, With<VictoryBoard>>()
            .single(app.world())
            .unwrap()
            .translation
            .x;
        assert!(
            board_x.abs() < 5.0,
            "victory board slid into place: {board_x}"
        );
        let kill_count = app
            .world_mut()
            .query::<&VictoryKillIcon>()
            .iter(app.world())
            .count();
        assert_eq!(kill_count, 6, "spawned 6 Mook/Satan kill icons");

        // Pressing Fire after skip delay advances to next mission.
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        app.update();
        assert!(
            app.world().resource::<MissionFail>().restart,
            "pressing Fire advances to next mission"
        );
        assert_eq!(
            app.world().resource::<crate::level::CampaignState>().index,
            1,
            "campaign advanced to Mission 2"
        );
    }

    /// `GoToLevelSilent`: `Fader.FadeSolid(2f)` takes half a second.
    #[test]
    fn the_level_event_goes_to_the_next_level_without_a_victory() {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(0.1));
        app.insert_resource(time);
        app.insert_resource(MissionFail::default());
        app.insert_resource(CampaignProgress::default());
        app.insert_resource(crate::level::CampaignState { index: 3 });
        app.insert_resource(crate::menu::MenuState::default());
        app.insert_resource(Flight::default());
        app.insert_resource(Journey::default());
        app.add_message::<LevelCue>();
        app.add_systems(Update, leave_level);
        app.world_mut().spawn(ParallaxCamera);
        let dark = |app: &mut App, frames: usize| {
            for _ in 0..frames {
                app.update();
            }
            let world = app.world_mut();
            let mut fades = world.query_filtered::<&Sprite, With<LevelFade>>();
            fades.iter(world).next().map(|fade| fade.color.alpha())
        };
        assert_eq!(dark(&mut app, 2), None);
        let cue = LevelCue { kind: 6, arg: 0 };
        app.world_mut().write_message(cue);
        let half = dark(&mut app, 4).unwrap();
        assert!((half - 0.6).abs() < 0.01, "{half}");
        assert!(!app.world().resource::<MissionFail>().restart);

        dark(&mut app, 2);
        let world = app.world();
        assert!(world.resource::<MissionFail>().restart);
        assert!(world.resource::<CampaignProgress>().is_completed(3));
        assert_eq!(world.resource::<crate::level::CampaignState>().index, 4);
        let menu = world.resource::<crate::menu::MenuState>();
        assert!(menu.keep_bro_on_restart && menu.selected_mission == 4);
        assert!(
            world.resource::<Flight>().is_due,
            "from Vietnam to Cambodia"
        );

        // The next level is in Cambodia too.
        let world = app.world_mut();
        let mut fades = world.query_filtered::<Entity, With<LevelFade>>();
        let fade = fades.single(world).unwrap();
        world.despawn(fade);
        world.write_message(cue);
        dark(&mut app, 6);
        let world = app.world();
        assert_eq!(world.resource::<crate::level::CampaignState>().index, 5);
        assert!(!world.resource::<Flight>().is_due);
    }

    /// The end of a mission that began on the map, after the missions `done`.
    fn end_of_a_journey_mission(index: usize, done: &[usize]) -> App {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_secs_f32(0.1));
        app.insert_resource(time);
        app.insert_resource(MissionFail {
            active: true,
            ..default()
        });
        app.insert_resource(CampaignProgress {
            completed_missions: done.to_vec(),
            ..default()
        });
        app.insert_resource(crate::level::CampaignState { index });
        app.insert_resource(crate::menu::MenuState::default());
        app.insert_resource(Flight::default());
        app.insert_resource(GameScreen::Playing);
        app.insert_resource(Journey {
            is_on: true,
            ..default()
        });
        app.add_message::<LevelCue>();
        app.add_systems(Update, leave_level);
        app.world_mut().spawn(ParallaxCamera);
        app.world_mut().write_message(LevelCue { kind: 6, arg: 0 });
        // The fader appears, and it is black after half a second.
        for _ in 0..6 {
            app.update();
        }
        app
    }

    #[test]
    fn a_territory_leads_from_mission_to_mission() {
        // The second mission was won before.
        let app = end_of_a_journey_mission(0, &[1]);
        let world = app.world();
        assert_eq!(world.resource::<crate::level::CampaignState>().index, 2);
        assert!(world.resource::<MissionFail>().restart);
        assert!(!world.resource::<Flight>().is_due);
        assert_eq!(*world.resource::<GameScreen>(), GameScreen::Playing);
        assert_eq!(world.resource::<Journey>().freed, None);
        let menu = world.resource::<crate::menu::MenuState>();
        assert!(menu.keep_bro_on_restart && menu.selected_mission == 2);
    }

    #[test]
    fn a_liberated_territory_leads_back_to_the_map() {
        let app = end_of_a_journey_mission(1, &[0, 2, 3]);
        let world = app.world();
        assert_eq!(*world.resource::<GameScreen>(), GameScreen::Map);
        let freed = Some(crate::level::Territory::Vietnam);
        assert_eq!(world.resource::<Journey>().freed, freed);
        assert!(!world.resource::<MissionFail>().restart);
        assert!(
            world
                .resource::<crate::menu::MenuState>()
                .keep_bro_on_restart
        );
    }

    #[test]
    fn patriotic_color_cycle_hits_red_white_and_blue() {
        let r = patriotic_cycle_color(0.0).to_srgba();
        let w = patriotic_cycle_color(0.5).to_srgba();
        let b = patriotic_cycle_color(1.0).to_srgba();
        assert!(r.red > 0.9 && r.blue < 0.2);
        assert!(w.red > 0.95 && w.green > 0.95 && w.blue > 0.95);
        assert!(b.blue > 0.9 && b.red < 0.25);
    }
}
