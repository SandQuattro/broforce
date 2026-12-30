//! The end of a mission: the call of the helicopter ([`crate::helicopter`]), the
//! explosions behind the hero, and the original `"AREA LIBERATED"` victory screen
//! (`LevelOverScreen.cs` + `UnlockDisplay.cs` + `End level screen` prefab).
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
use crate::hanging::cell_of;
use crate::helicopter::Helicopter;
use crate::input::PlayerInput;
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{BroUnlocks, Explosion, Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::save::CampaignProgress;
use crate::terrain::TerrainGrid;
use crate::triggers::{HIDDEN_EXPLOSIVES, LevelCue, view_half};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};
use crate::world_map::progress::{Journey, next_mission};

pub const Z_HELI: f32 = -70.0;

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

#[derive(Resource, Clone, Default)]
pub struct ExtractionSprites {
    pub body: Handle<Image>,
    pub rotor: Handle<Image>,
    pub rotor_bloody: Handle<Image>,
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
            rotor_bloody: load("props/heli_rotor_bloody.rgba", images),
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
    /// A helicopter flies to the last checkpoint or waits there.
    Called,
    /// The hero hangs on a fake extraction helicopter (`onlyTriggersCanWinLevel`),
    /// ascending without ending the level or triggering explosions/victory UI.
    FakeRide,
    /// The hero hangs on its ladder.
    Leaving,
    /// The level is over without a helicopter.
    Won,
}

/// `Helicopter.Enter`: where a helicopter is called to, and when it sets out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeliOrder {
    pub pickup: Vec2,
    pub delay: f32,
    /// `HelicopterFake`: summoned by `LevelEventActionType.CallFakeHelicopter (20)`.
    pub fake: bool,
}

/// What the camera looks at when the hero has left, also beyond the level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlightView {
    /// `HeroController.GetGetFollowPosition`.
    Follows(Vec2),
    /// `CameraFollowMode.PanUpward`.
    Rises,
}

#[derive(Resource, Default)]
pub struct ExtractionState {
    pub phase: ExtractionPhase,
    pub timer: f32,
    pub overlay_spawned: bool,
    /// The next helicopter.
    pub order: Option<HeliOrder>,
    /// `Map.helicopterCallCount`.
    pub flights: u32,
    pub view: Option<FlightView>,
    /// `Map.StartLevelEndExplosions`.
    blows_up: bool,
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

    /// `CheckPoint` of the last one.
    pub fn call(&mut self, checkpoint: Vec2) {
        self.call_at(checkpoint - Vec2::X * 10.0);
    }

    /// `LevelEventActionType.CallHelicopter`: summons the extraction helicopter
    /// directly over `point` (`Map.GetBlockCenter(pos)`).
    pub fn call_at(&mut self, point: Vec2) {
        if self.phase == ExtractionPhase::Inactive {
            self.phase = ExtractionPhase::Called;
            self.order = Some(HeliOrder {
                pickup: point,
                delay: 0.0,
                fake: false,
            });
        }
    }

    /// `LevelEventActionType.CallFakeHelicopter (20)`: `Map.CallFakeHelicopter`
    /// summons `HelicopterFake` over `point` (does not respawn if shot down and
    /// does not finish the level on board).
    pub fn call_fake_at(&mut self, point: Vec2) {
        if self.phase == ExtractionPhase::Inactive {
            self.phase = ExtractionPhase::Called;
        }
        self.order = Some(HeliOrder {
            pickup: point,
            delay: 0.0,
            fake: true,
        });
    }

    /// `HeroController.AttachHeroToHelicopter` and `LevelFinish`.
    pub fn fly_away(&mut self, feet: Vec2) {
        self.phase = ExtractionPhase::Leaving;
        self.timer = 0.0;
        self.blows_up = true;
        self.view = Some(FlightView::Follows(feet));
        self.protect(f32::INFINITY);
    }

    /// `HeroController.AttachHeroToHelicopter` when `onlyTriggersCanWinLevel`:
    /// rides the helicopter upward without finishing the level or starting explosions.
    pub fn fly_away_fake(&mut self, feet: Vec2) {
        self.phase = ExtractionPhase::FakeRide;
        self.timer = 0.0;
        self.view = Some(FlightView::Follows(feet));
        self.protect(f32::INFINITY);
    }

    /// `HeroController.DetachHeroFromHelicopter` from a fake extraction helicopter:
    /// drops the hero back into live play without winning the level.
    pub fn fall_off_fake(&mut self) {
        self.phase = ExtractionPhase::Called;
        self.view = None;
    }

    /// `HeroController.DetachHeroFromHelicopter`: the level stays won.
    pub fn fall_off(&mut self) {
        self.phase = ExtractionPhase::Won;
    }

    /// `HeroController.GetGetFollowPosition` with a hero on a helicopter.
    pub fn look_after(&mut self, hero: Vec2, dt: f32) {
        let speed = if self.timer < 2.0 { 2.0 } else { 15.0 };
        if let Some(FlightView::Follows(view)) = &mut self.view {
            if self.timer < 0.5 {
                view.y += 12.0 * dt;
            } else {
                *view = view.lerp(hero + Vec2::new(192.0, 32.0), dt * speed);
            }
        }
    }

    /// `SuckIntoPortal` and `LevelFinish`.
    pub fn leave_through_portal(&mut self) {
        self.phase = ExtractionPhase::Won;
        self.timer = 0.0;
        self.in_portal = true;
        self.blows_up = true;
        self.protect(f32::INFINITY);
    }

    /// The hero hangs on the ladder or spins in the portal.
    pub fn is_boarded(&self) -> bool {
        matches!(
            self.phase,
            ExtractionPhase::Leaving | ExtractionPhase::FakeRide
        ) || self.in_portal
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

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

/// Optional offscreen verification hook: `BF_EXTRACT=1` calls the helicopter to the
/// last checkpoint of the first level; `BF_EXTRACT=2` holds the hero at its ladder until
/// he takes it; `BF_EXTRACT=demo` also seeds representative kill/rescue/time stats.
pub fn debug_trigger_extraction(
    mut extraction: ResMut<ExtractionState>,
    mut stats: Option<ResMut<crate::menu::MissionStats>>,
    helicopters: Query<&Transform, (With<Helicopter>, Without<Player>)>,
    mut heroes: Query<&mut Transform, With<Player>>,
    mut done: Local<bool>,
) {
    let Ok(mode) = std::env::var("BF_EXTRACT") else {
        return;
    };
    let mode = mode.trim();
    if !std::mem::replace(&mut *done, true) {
        extraction.call(Vec2::new(49.0 * TILE, 27.0 * TILE));
        if mode == "demo"
            && let Some(st) = stats.as_deref_mut()
        {
            st.kills = 14;
            st.satan_killed = true;
            st.rescues = 2;
            st.elapsed = 83.47;
        }
    }
    if mode != "1"
        && extraction.phase == ExtractionPhase::Called
        && let (Some(heli), Ok(mut hero)) = (helicopters.iter().next(), heroes.single_mut())
    {
        let feet = heli.translation.truncate() - Vec2::Y * 40.0;
        hero.translation.x = feet.x;
        hero.translation.y = feet.y + SPRITE_OFFSET_Y;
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
    pub credits: Option<ResMut<'w, crate::credits::Credits>>,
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

/// `Map.DoLevelEndExplosions` with its `HiddenExplosives`.
#[allow(clippy::too_many_arguments)]
pub fn blow_up_level(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    end: Res<ExtractionState>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut booms: MessageWriter<Explosion>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut wait: Local<f32>,
    mut rng: Local<u32>,
) {
    let Some(view) = cameras.iter().next().filter(|_| end.blows_up) else {
        return;
    };
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = 0.1 + 0.3 * next_unit(&mut rng);
    let mut any = || {
        let share = Vec2::new(next_unit(&mut rng), next_unit(&mut rng)) * 2.8 - 1.4;
        view.translation.truncate() + share * view_half(view)
    };
    let burns = |at: &Vec2| {
        let (col, row) = (cell_of(at.x), cell_of(at.y));
        let is_inside = grid.cells.get(row as usize).is_some_and(|cells| {
            // A negative number becomes a great one.
            (col as usize) < cells.len()
        });
        is_inside
            && (grid.is_solid(col, row)
                || grid.is_solid(col, row - 2)
                || grid.is_ladder(col, row)
                || grid.back_raw(col, row) != 0)
    };
    if let Some(pos) = (0..50).map(|_| any()).find(burns) {
        booms.write(Explosion {
            pos,
            radius: 58.0,
            damage: 20,
            units: HIDDEN_EXPLOSIVES,
            ..default()
        });
        let plumes = VfxEvent::Plumes {
            pos,
            count: 3 + (next_unit(&mut rng) * 2.0) as u8,
            speed: 450.0,
        };
        emit_vfx(&mut vfx, plumes);
    }
}

/// The end of a level and its `"AREA LIBERATED"` victory screen.
#[allow(clippy::too_many_arguments)]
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
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut lives: Query<&mut PlayerLife>,
) {
    if fail.active {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    if extraction.shield > 0.0
        && let Ok(mut life) = lives.single_mut()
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
    if !extraction.is_over() {
        return;
    }
    extraction.timer += dt;
    if let Some(wreck) = &mut extraction.wreck {
        wreck.y += WRECK_VIEW_SPEED * dt;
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

/// `Fader`: black screen overlay progress (`alpha`) and current mode.
#[derive(Component)]
pub struct LevelFade {
    alpha: f32,
    mode: FadeMode,
}

#[derive(Clone, Copy, PartialEq)]
enum FadeMode {
    /// `Fader.FadeSolid(2f)`: fades to black at 2.0/s, then exits silently.
    Leave,
    /// `Fader.FadeToBlack(duration)`: fades 0 -> 1 over `duration` s and holds black.
    ToBlack { duration: f32 },
    /// `Fader.FadeFromBlack(duration)`: fades 1 -> 0 over `duration` s and despawns.
    FromBlack { duration: f32 },
}

fn finish_level_silently(menu: &mut ExtractionMenu, fail: &mut MissionFail) {
    let is_white_house = menu
        .campaign
        .as_deref()
        .is_some_and(|c| c.territory() == crate::level::Territory::WhiteHouse);
    if let (Some(progress), Some(campaign)) =
        (menu.progress.as_deref_mut(), menu.campaign.as_deref())
    {
        progress.mark_completed(campaign.index);
        if is_white_house
            && let Some(journey) = menu.journey.as_deref_mut()
            && journey.is_on
        {
            journey.freed = Some(campaign.territory());
        }
    }
    fail.active = false;
    if is_white_house && let Some(credits) = menu.credits.as_deref_mut() {
        credits.is_due = true;
        return;
    }
    menu.go_on(fail);
}

/// `LevelEventActionType.GoToLevelSilent (6)`, `LevelEndSuccessSilent (7)`,
/// `FadeFromBlack (26)`, and `FadeToBlack (27)`.
pub fn leave_level(
    time: Res<Time>,
    mut commands: Commands,
    mut cues: MessageReader<LevelCue>,
    mut menu: ExtractionMenu,
    mut fail: ResMut<MissionFail>,
    camera: Query<Entity, With<ParallaxCamera>>,
    mut fades: Query<(Entity, &mut LevelFade, &mut Sprite)>,
) {
    let mut next_mode: Option<(FadeMode, Option<f32>)> = None;
    let mut finish_now = false;
    for cue in cues.read() {
        match cue.kind {
            // `GoToLevelSilent`: fade solid at 2.0/s and advance silently.
            6 => next_mode = Some((FadeMode::Leave, None)),
            // `LevelEndSuccessSilent`: instant completion when `transitionInstantly`
            // is set (`arg != 0`), otherwise fade solid at 2.0/s and advance silently.
            7 => {
                if cue.arg != 0 {
                    finish_now = true;
                } else {
                    next_mode = Some((FadeMode::Leave, None));
                }
            }
            // `FadeFromBlack`: `arg` is duration in ms (`info.value1 * 1000`).
            26 => {
                let duration = (cue.arg.max(0) as f32) / 1000.0;
                next_mode = Some((FadeMode::FromBlack { duration }, Some(1.0)));
            }
            // `FadeToBlack`: `arg` is duration in ms (`info.value1 * 1000`).
            27 => {
                let duration = (cue.arg.max(0) as f32) / 1000.0;
                let start = if duration <= 0.0 { 1.0 } else { 0.0 };
                next_mode = Some((FadeMode::ToBlack { duration }, Some(start)));
            }
            // `SilentlyFinishWorldMapCampaign (28)`: `WorldMapProgressController.FinishCampaign`
            // marks the current campaign mission/territory liberated without leaving the scene
            // (so the White House ending cutscene can play first).
            28 => {
                if let (Some(progress), Some(campaign)) =
                    (menu.progress.as_deref_mut(), menu.campaign.as_deref())
                {
                    progress.mark_completed(campaign.index);
                    if let Some(journey) = menu.journey.as_deref_mut()
                        && journey.is_on
                    {
                        journey.freed = Some(campaign.territory());
                    }
                }
            }
            _ => {}
        }
    }
    if finish_now {
        finish_level_silently(&mut menu, &mut fail);
        return;
    }

    let Ok((entity, mut fade, mut black)) = fades.single_mut() else {
        if let Some((mode, start_alpha)) = next_mode
            && let Ok(camera) = camera.single()
        {
            let alpha = start_alpha.unwrap_or(0.0);
            commands.spawn((
                LevelFade { alpha, mode },
                Sprite::from_color(Color::BLACK.with_alpha(alpha), Vec2::new(800.0, 600.0)),
                // Above world/HUD/letterbox (560.0) and below cutscenes (573.9).
                Transform::from_xyz(0.0, 0.0, 565.0),
                ChildOf(camera),
            ));
        }
        return;
    };
    if let Some((mode, start_alpha)) = next_mode {
        fade.mode = mode;
        if let Some(alpha) = start_alpha {
            fade.alpha = alpha;
        }
    }

    let dt = time.delta_secs();
    match fade.mode {
        FadeMode::Leave => {
            // `Fader.FadeSolid(2f)`.
            fade.alpha += 2.0 * dt;
            black.color = Color::BLACK.with_alpha(fade.alpha.min(1.0));
            if fade.alpha >= 1.0 {
                finish_level_silently(&mut menu, &mut fail);
            }
        }
        FadeMode::ToBlack { duration } => {
            if duration > 0.0 {
                fade.alpha = (fade.alpha + dt / duration).min(1.0);
            } else {
                fade.alpha = 1.0;
            }
            black.color = Color::BLACK.with_alpha(fade.alpha);
        }
        FadeMode::FromBlack { duration } => {
            if duration > 0.0 {
                fade.alpha = (fade.alpha - dt / duration).max(0.0);
            } else {
                fade.alpha = 0.0;
            }
            black.color = Color::BLACK.with_alpha(fade.alpha);
            if fade.alpha <= 0.0 {
                commands.entity(entity).despawn();
            }
        }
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

    #[test]
    fn a_flight_ends_with_the_victory_screen_and_the_next_mission() {
        let mut app = App::new();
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
        app.init_resource::<ExtractionSprites>();
        app.world_mut()
            .resource_mut::<ExtractionState>()
            .fly_away(Vec2::ZERO);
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

        for _ in 0..180 {
            app.update();
        }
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
    fn fade_to_black_from_black_and_silent_success_match_original_fader() {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_secs_f32(0.1));
        app.insert_resource(time);
        app.insert_resource(MissionFail::default());
        app.insert_resource(CampaignProgress::default());
        app.insert_resource(crate::level::CampaignState { index: 0 });
        app.insert_resource(crate::menu::MenuState::default());
        app.insert_resource(Flight::default());
        app.insert_resource(Journey::default());
        app.add_message::<LevelCue>();
        app.add_systems(Update, leave_level);
        app.world_mut().spawn(ParallaxCamera);

        let alpha = |app: &mut App| {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Sprite, With<LevelFade>>();
            q.iter(world).next().map(|s| s.color.alpha())
        };

        // FadeToBlack(500ms): fades 0 -> 1 over 0.5s and holds black without leaving.
        app.world_mut()
            .write_message(LevelCue { kind: 27, arg: 500 });
        app.update();
        assert_eq!(alpha(&mut app), Some(0.0));
        for _ in 0..3 {
            app.update();
        }
        assert!((alpha(&mut app).unwrap() - 0.6).abs() < 0.01);
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(alpha(&mut app), Some(1.0));
        assert!(!app.world().resource::<MissionFail>().restart);

        // FadeFromBlack(200ms): fades 1 -> 0 over 0.2s and despawns overlay.
        app.world_mut()
            .write_message(LevelCue { kind: 26, arg: 200 });
        app.update();
        assert!((alpha(&mut app).unwrap() - 0.5).abs() < 0.01);
        app.update();
        assert_eq!(alpha(&mut app), None);

        // LevelEndSuccessSilent(instant=1): completes & advances immediately.
        app.world_mut().write_message(LevelCue { kind: 7, arg: 1 });
        app.update();
        assert!(app.world().resource::<MissionFail>().restart);
        assert!(app.world().resource::<CampaignProgress>().is_completed(0));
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
