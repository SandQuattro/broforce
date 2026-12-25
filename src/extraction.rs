//! End-of-mission extraction helicopter, fortress demolition chain, and
//! original `"AREA LIBERATED"` victory screen.
//!
//! Prefab layout reversed from `Helicopter` (`path_id = 4156422247645084611`):
//! - Body: `Helicopter_spin` (96x64 frames, `offset = (0, 34)`). Frame 5 faces
//!   left (inbound), frames 5..=11 spin to face right with the US flag visible.
//! - Top rotor: `Helicopter_Rotor_Spin` (96x16, 4 frames @ 0.0167 s), local `(0, 41)`.
//! - Tail rotor: `Mookcopter_SideBlade` (32x32, `ObjectRotate.speed = 3000 deg/s`),
//!   local `(+34, 29.76)` when facing left / `(-34, 29.76)` when facing right.
//! - Rope ladder: 7 rungs of `helicopter_ropeladder` (8x8) at local `(8, -0.95 - i*8)`.

use std::path::Path;

use bevy::prelude::*;

use crate::assets::{HudSprites, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Explosion, GunVisual, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;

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
const BANNER_DELAY: f32 = 1.15;
const VICTORY_AUTO_RESTART: f32 = 4.5;
const VICTORY_SKIP_DELAY: f32 = 2.0;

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
}

impl ExtractionState {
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

    pub fn is_boarded(&self) -> bool {
        self.phase == ExtractionPhase::Leaving
    }

    pub fn heli_active(&self) -> bool {
        self.phase != ExtractionPhase::Inactive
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
pub struct VictoryBanner;

fn heli_body_rect(frame: usize) -> Rect {
    let f = frame.min(11) as f32;
    Rect::new(
        f * HELI_FRAME_W,
        0.0,
        (f + 1.0) * HELI_FRAME_W,
        HELI_FRAME_H,
    )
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
                    Transform::from_xyz(LADDER_X, LADDER_TOP_Y - i as f32 * LADDER_STEP_Y, -0.1),
                    Visibility::Hidden,
                    ExtractionLadder,
                ));
            }
        });
}

fn spawn_victory_overlay(
    commands: &mut Commands,
    cam: Entity,
    sprites: &ExtractionSprites,
    white: Handle<Image>,
    stats_line: String,
) {
    const WORLD_W: f32 = 454.0;
    const BAR_H: f32 = 160.0;
    commands.entity(cam).with_children(|p| {
        // Subtle dark scrim so the white 3D title pops against bright sky/explosions.
        p.spawn((
            Sprite {
                image: white.clone(),
                color: Color::srgba(0.0, 0.0, 0.0, 0.36),
                custom_size: Some(Vec2::new(800.0, 600.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 602.0),
            VictoryOverlay,
        ));
        // Top & bottom cinematic letterboxing bars.
        for y in [88.0 + BAR_H * 0.5, -(88.0 + BAR_H * 0.5)] {
            p.spawn((
                Sprite {
                    image: white.clone(),
                    color: Color::BLACK,
                    custom_size: Some(Vec2::new(WORLD_W + 64.0, BAR_H)),
                    ..default()
                },
                Transform::from_xyz(0.0, y, 603.0),
                VictoryOverlay,
            ));
        }
        // Original `areaLiberated` 1024x256 banner (4:1 aspect).
        p.spawn((
            Sprite {
                image: sprites.area_liberated.clone(),
                custom_size: Some(Vec2::new(340.0, 85.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 22.0, 604.0).with_scale(Vec3::splat(1.5)),
            VictoryOverlay,
            VictoryBanner,
        ));
        // Mission summary panel (`TIME`, `KILLS`, `BROS RESCUED`) + action prompts.
        p.spawn((
            Sprite {
                image: white,
                color: Color::srgba(0.02, 0.05, 0.14, 0.86),
                custom_size: Some(Vec2::new(330.0, 44.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -48.0, 604.0),
            VictoryOverlay,
        ));
        p.spawn((
            Text2d::new(stats_line),
            TextFont {
                font_size: bevy::text::FontSize::Px(20.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.90, 0.28)),
            Transform::from_xyz(0.0, -40.0, 605.0).with_scale(Vec3::splat(0.54)),
            VictoryOverlay,
        ));
        p.spawn((
            Text2d::new("[ENTER / SPACE / Z] NEXT MISSION    |    [ESC] MAIN MENU"),
            TextFont {
                font_size: bevy::text::FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::srgb(0.86, 0.92, 1.0)),
            Transform::from_xyz(0.0, -58.0, 605.0).with_scale(Vec3::splat(0.46)),
            VictoryOverlay,
        ));
    });
}

/// Optional offscreen verification hook: `BF_EXTRACT=1` calls the helicopter
/// immediately above the final checkpoint; `BF_EXTRACT=2` boards immediately
/// to test the getaway demolition and `AREA LIBERATED` overlay.
pub fn debug_trigger_extraction(
    grid: Res<TerrainGrid>,
    mut extraction: ResMut<ExtractionState>,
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
    if mode.trim() == "2" {
        extraction.phase = ExtractionPhase::Leaving;
        extraction.timer = 0.0;
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct ExtractionMenu<'w> {
    pub stats: Option<Res<'w, crate::menu::MissionStats>>,
    pub screen: Option<ResMut<'w, crate::menu::GameScreen>>,
    pub campaign: Option<ResMut<'w, crate::level::CampaignState>>,
    pub menu_state: Option<ResMut<'w, crate::menu::MenuState>>,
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
                Option<&PlayerLife>,
            ),
            Without<ExtractionHeli>,
        >,
        Query<&mut Visibility, With<GunVisual>>,
        Query<&mut Transform, With<VictoryBanner>>,
    )>,
) {
    if extraction.phase == ExtractionPhase::Inactive || fail.active {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    extraction.rotor_time += dt;

    if !extraction.heli_spawned {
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
                });
                extraction.booms_fired += 1;
                extraction.next_boom += 0.15;
            }

            // Spawn the `"AREA LIBERATED"` banner after the getaway starts.
            if !extraction.overlay_spawned && extraction.timer >= BANNER_DELAY {
                extraction.overlay_spawned = true;
                emit_sfx(&mut sfx, Sfx::AnnouncerCelebration);
                if let (Some(sprites), Ok(cam)) = (sprites.as_deref(), cam_q.single()) {
                    let white = hud.as_deref().map(|h| h.white.clone()).unwrap_or_else(|| {
                        images
                            .as_deref_mut()
                            .map(|imgs| {
                                imgs.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false))
                            })
                            .unwrap_or_default()
                    });
                    let summary = menu
                        .stats
                        .as_deref()
                        .map(crate::menu::MissionStats::format_summary)
                        .unwrap_or_else(|| "MISSION COMPLETE!".to_string());
                    spawn_victory_overlay(&mut commands, cam, sprites, white, summary);
                }
            }

            // Smooth slam-in scale for the `"AREA LIBERATED"` title.
            if extraction.overlay_spawned {
                let t = ((extraction.timer - BANNER_DELAY) / 0.22).clamp(0.0, 1.0);
                let scale = 1.5 - 0.5 * (1.0 - (1.0 - t) * (1.0 - t));
                for mut btf in &mut set.p7() {
                    btf.scale = Vec3::splat(scale);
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
                if let Some(camp) = menu.campaign.as_deref_mut() {
                    camp.advance();
                    if let Some(ms) = menu.menu_state.as_deref_mut() {
                        ms.selected_mission = camp.index;
                        ms.keep_bro_on_restart = true;
                    }
                }
                fail.restart = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn extraction_approaches_hovers_boards_explodes_base_and_finishes() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ExtractionState::default());
        app.insert_resource(MissionFail::default());
        app.insert_resource(ExtractionSprites {
            body: Handle::default(),
            rotor: Handle::default(),
            tail_blade: Handle::default(),
            ladder_rung: Handle::default(),
            area_liberated: Handle::default(),
        });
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

        // Fly away, detonate base, display AREA LIBERATED, then trigger restart.
        let mut total_booms = 0usize;
        for _ in 0..290 {
            app.update();
            total_booms += app
                .world_mut()
                .resource_mut::<Messages<Explosion>>()
                .drain()
                .count();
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
            app.world().resource::<MissionFail>().restart,
            "level resets after victory screen"
        );
    }
}
