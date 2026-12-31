//! Authentic Broforce co-op lobby (`JoinScreen.cs` + `JoinScreenPlayerEntry.cs`).
//!
//! Flow:
//! - Opening `PLAY CAMPAIGN` from `MainMenu` enters [`GameScreen::Join`].
//! - Up to 4 local players join by pressing Fire/Confirm on their device:
//!   - P1 keyboard: `Z` / `J` / `Enter` / `Space`
//!   - P2 split-keyboard: `T` / `F2`
//!   - P3 / P4 quick keyboard slots: `F3` / `F4`
//!   - Any gamepad: `South` (`A`), `West` (`X`), or `Start`
//! - Pressing Cancel (`X` / `Backspace` / Gamepad `East`) unjoins that device's
//!   slot; pressing `Esc` (or Cancel when 0 players are joined) returns to
//!   [`GameScreen::MainMenu`] (`JoinScreen.GoBackToMainMenu`).
//! - In `Ironbro` (`GameModeController.IsHardcoreMode`), only slot `P1` is active
//!   and `P2..P4` cards are hidden (`JoinScreen.cs:119-126`).
//! - Once >= 1 player is joined, `gameStartDelay` (`5.8 s`) ticks down at `1.5×`
//!   (`JoinScreen.StartGameRoutine`). Pressing Fire on an already-joined device
//!   calls `ReduceDelayTime()` (`-0.5 s`). Crossing `5 / 4 / 3 / 2 s` displays
//!   `"3"`, `"2"`, `"1"`, `"GO!"` with the original announcer clips; reaching
//!   `<= 1.0 s` commits `LocalInputSlots` + `CoopRoster` and enters
//!   [`GameScreen::Map`].

use bevy::prelude::*;
use bevy::text::FontSize;
use platformer_core::coop::DEFAULT_COOP_COLORS;

use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopArt, CoopRoster, LocalInputSlots, MAX_LOCAL_PLAYERS};
use crate::parallax::ParallaxCamera;
use crate::player::CoopBuffs;
use crate::save::GameSettings;
use crate::versus::VersusState;

use super::{GameScreen, MenuAssets, SHADOW_TILE_W, WORLD_H, WORLD_W};

/// Starting delay when nobody has joined (`JoinScreen.ResetDelay`).
pub const JOIN_RESET_DELAY: f32 = 5.8;
/// Countdown tick rate (`JoinScreen.StartGameRoutine`: `Time.deltaTime * 1.5f`).
const COUNTDOWN_RATE: f32 = 1.5;
/// Fast-forward amount per Fire press (`JoinScreen.ReduceDelayTime`).
const REDUCE_STEP: f32 = 0.5;
/// Horizontal centers for the four player cards (`P1..P4`).
const CARD_XS: [f32; MAX_LOCAL_PLAYERS] = [-150.0, -50.0, 50.0, 150.0];
const CARD_Y: f32 = 6.0;
const CARD_W: f32 = 88.0;
const CARD_H: f32 = 96.0;

/// Device bound to a lobby slot before committing into [`LocalInputSlots`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinDevice {
    Keyboard(u8),
    Gamepad(Entity),
}

impl JoinDevice {
    fn label(self) -> &'static str {
        match self {
            Self::Keyboard(0) => "KEYBOARD 1",
            Self::Keyboard(1) => "KEYBOARD 2",
            Self::Keyboard(2) => "KEYBOARD 3",
            Self::Keyboard(_) => "KEYBOARD 4",
            Self::Gamepad(_) => "GAMEPAD",
        }
    }
}

/// Runtime state for [`GameScreen::Join`].
#[derive(Resource, Debug)]
pub struct JoinLobbyState {
    pub slots: [Option<JoinDevice>; MAX_LOCAL_PLAYERS],
    pub delay: f32,
    pub last_step: u8,
    pub anim_time: f32,
    pub card_t: [f32; MAX_LOCAL_PLAYERS],
    pub spawned: bool,
    /// Suppresses input on the exact frame we transition from MainMenu into Join
    /// so the `Enter`/`Z`/`Space` press that clicked `PLAY CAMPAIGN` doesn't
    /// immediately double-trigger `ReduceDelayTime`.
    pub ignore_first_frame: bool,
}

impl Default for JoinLobbyState {
    fn default() -> Self {
        Self {
            slots: [None; MAX_LOCAL_PLAYERS],
            delay: JOIN_RESET_DELAY,
            last_step: 0,
            anim_time: 0.0,
            card_t: [0.0; MAX_LOCAL_PLAYERS],
            spawned: false,
            ignore_first_frame: false,
        }
    }
}

impl JoinLobbyState {
    pub fn reset(&mut self) {
        self.slots = [None; MAX_LOCAL_PLAYERS];
        self.delay = JOIN_RESET_DELAY;
        self.last_step = 0;
        self.card_t = [0.0; MAX_LOCAL_PLAYERS];
        self.ignore_first_frame = true;
    }

    pub fn joined_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    pub fn slot_for(&self, dev: JoinDevice) -> Option<usize> {
        self.slots.iter().position(|s| *s == Some(dev))
    }

    pub fn join_device(&mut self, dev: JoinDevice, ironbro: bool) -> Option<usize> {
        if self.slot_for(dev).is_some() {
            return None;
        }
        let max_slots = if ironbro { 1 } else { MAX_LOCAL_PLAYERS };
        for (i, slot) in self.slots.iter_mut().enumerate().take(max_slots) {
            if slot.is_none() {
                *slot = Some(dev);
                return Some(i);
            }
        }
        None
    }

    pub fn unjoin_device(&mut self, dev: JoinDevice) -> Option<usize> {
        let idx = self.slot_for(dev)?;
        self.slots[idx] = None;
        if self.joined_count() == 0 {
            self.delay = JOIN_RESET_DELAY;
            self.last_step = 0;
        }
        Some(idx)
    }

    /// Commits the joined lobby slots into [`LocalInputSlots`] and [`CoopRoster`].
    pub fn commit_to_coop(
        &self,
        input_slots: &mut LocalInputSlots,
        roster: &mut CoopRoster,
        art: Option<&mut CoopArt>,
        buffs: Option<&mut CoopBuffs>,
    ) {
        let joined: Vec<(usize, JoinDevice)> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.map(|d| (i, d)))
            .collect();
        if joined.is_empty() {
            *input_slots = LocalInputSlots::single_player();
            *roster = CoopRoster::single_player(1);
            return;
        }

        // Single local keyboard player gets full solo input (`KeyboardAndAnyGamepad`).
        if joined.len() == 1 && matches!(joined[0].1, JoinDevice::Keyboard(0)) {
            *input_slots = LocalInputSlots::single_player();
            *roster = CoopRoster::single_player(1);
            if let Some(a) = art {
                for s in 1..MAX_LOCAL_PLAYERS {
                    a.clear_slot(s as u8);
                }
            }
            if let Some(b) = buffs {
                for s in 1..MAX_LOCAL_PLAYERS {
                    b.clear_slot(s as u8);
                }
            }
            return;
        }

        let mut next_slots = LocalInputSlots::single_player();
        // Reset slot 0 first by assigning all joined devices in compact order
        // `0..joined.len()` so P1 is always active and HUD corners fill P1->P2->P3->P4.
        let mut next_roster = CoopRoster::with_players(joined.len(), 1);
        for (compact_idx, &(_, dev)) in joined.iter().enumerate() {
            match dev {
                JoinDevice::Keyboard(scheme) => {
                    if compact_idx == 0 {
                        // Force split-keyboard P1 scheme if 2+ players or scheme != 0.
                        next_slots.leave_slot(0);
                    }
                    let _ = next_slots.join_keyboard(scheme);
                }
                JoinDevice::Gamepad(pad) => {
                    if compact_idx == 0 {
                        next_slots.leave_slot(0);
                    }
                    let _ = next_slots.join_gamepad(pad);
                }
            }
            let _ = next_roster.join(compact_idx as u8, 1);
        }
        *input_slots = next_slots;
        *roster = next_roster;
        if let Some(a) = art {
            for s in joined.len()..MAX_LOCAL_PLAYERS {
                a.clear_slot(s as u8);
            }
        }
        if let Some(b) = buffs {
            for s in 1..MAX_LOCAL_PLAYERS {
                b.clear_slot(s as u8);
            }
        }
    }
}

#[derive(Component)]
pub struct JoinOverlay;

#[derive(Component, Clone, Copy)]
pub enum JoinVisual {
    FlagShadow(usize),
    Prompt,
    Countdown,
    CardRoot(usize),
    CardBorder(usize),
    CardTitle(usize),
    CardStatus(usize),
    CardDevice(usize),
}

fn idle_hint(slot: usize) -> &'static str {
    match slot {
        0 => "Z / ENTER",
        1 => "T / F2",
        2 => "PAD / F3",
        _ => "PAD / F4",
    }
}

fn spawn_join_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    ironbro: bool,
    versus_kind: crate::versus::VersusKind,
    campaign_kind: crate::level::CampaignKind,
) {
    let is_versus = !matches!(versus_kind, crate::versus::VersusKind::Off);
    commands.entity(cam).with_children(|p| {
        // Waving US flag backdrop + dark cinema scrim.
        p.spawn((
            Sprite {
                image: assets.flag.clone(),
                custom_size: Some(Vec2::new(WORLD_W * 1.12, WORLD_H * 1.12)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 700.0),
            JoinOverlay,
        ));
        for idx in 0..2 {
            p.spawn((
                Sprite {
                    image: assets.flag_shadows.clone(),
                    color: Color::srgba(1.0, 1.0, 1.0, 0.22),
                    custom_size: Some(Vec2::new(SHADOW_TILE_W, WORLD_H * 1.16)),
                    ..default()
                },
                Transform::from_xyz(idx as f32 * SHADOW_TILE_W, 0.0, 701.0 + idx as f32 * 0.1),
                JoinOverlay,
                JoinVisual::FlagShadow(idx),
            ));
        }
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.03, 0.08, 0.62),
                custom_size: Some(Vec2::new(WORLD_W + 120.0, WORLD_H + 120.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            JoinOverlay,
        ));

        // Title & "PRESS FIRE TO JOIN" banner.
        p.spawn((
            Text2d::new(match versus_kind {
                crate::versus::VersusKind::Race => "VERSUS RACE",
                crate::versus::VersusKind::Deathmatch | crate::versus::VersusKind::BroDown => {
                    "VERSUS DEATHMATCH"
                }
                crate::versus::VersusKind::Off
                    if campaign_kind == crate::level::CampaignKind::Arcade && ironbro =>
                {
                    "ARCADE MODE (IRONBRO)"
                }
                crate::versus::VersusKind::Off
                    if campaign_kind == crate::level::CampaignKind::Arcade =>
                {
                    "ARCADE MODE"
                }
                crate::versus::VersusKind::Off
                    if campaign_kind == crate::level::CampaignKind::BossRush && ironbro =>
                {
                    "BOSS RUSH (IRONBRO)"
                }
                crate::versus::VersusKind::Off
                    if campaign_kind == crate::level::CampaignKind::BossRush =>
                {
                    "BOSS RUSH"
                }
                crate::versus::VersusKind::Off if ironbro => "IRONBRO CAMPAIGN",
                crate::versus::VersusKind::Off => "JOIN GAME",
            }),
            TextFont {
                font_size: FontSize::Px(32.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.22)),
            Transform::from_xyz(0.0, 96.0, 706.0).with_scale(Vec3::splat(0.58)),
            JoinOverlay,
        ));
        p.spawn((
            Text2d::new(if is_versus {
                "PRESS FIRE TO JOIN (2-4 PLAYERS)"
            } else {
                "PRESS FIRE TO JOIN"
            }),
            TextFont {
                font_size: FontSize::Px(20.0),
                ..default()
            },
            TextColor(Color::srgb(0.95, 0.96, 1.0)),
            Transform::from_xyz(0.0, 72.0, 706.5).with_scale(Vec3::splat(0.48)),
            JoinOverlay,
            JoinVisual::Prompt,
        ));

        // 4 player cards (`JoinScreenPlayerEntry`: P1..P4).
        for (slot, &cx) in CARD_XS.iter().enumerate() {
            let visible = if ironbro && slot > 0 {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            let card_x = if ironbro && slot == 0 { 0.0 } else { cx };
            p.spawn((
                Transform::from_xyz(card_x, CARD_Y, 707.0),
                visible,
                JoinOverlay,
                JoinVisual::CardRoot(slot),
            ))
            .with_children(|card| {
                card.spawn((
                    Sprite {
                        image: assets.white.clone(),
                        color: Color::srgb(0.75, 0.78, 0.85),
                        custom_size: Some(Vec2::new(CARD_W, CARD_H)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 0.0),
                    JoinVisual::CardBorder(slot),
                ));
                card.spawn((
                    Sprite {
                        image: assets.white.clone(),
                        color: Color::srgba(0.03, 0.05, 0.12, 0.92),
                        custom_size: Some(Vec2::new(CARD_W - 6.0, CARD_H - 6.0)),
                        ..default()
                    },
                    Transform::from_xyz(0.0, 0.0, 0.1),
                ));
                card.spawn((
                    Text2d::new(format!("P{}", slot + 1)),
                    TextFont {
                        font_size: FontSize::Px(34.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.85, 0.88, 0.94)),
                    Transform::from_xyz(0.0, 22.0, 0.3).with_scale(Vec3::splat(0.62)),
                    JoinVisual::CardTitle(slot),
                ));
                card.spawn((
                    Text2d::new("OPEN"),
                    TextFont {
                        font_size: FontSize::Px(18.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.70, 0.74, 0.82)),
                    Transform::from_xyz(0.0, -6.0, 0.35).with_scale(Vec3::splat(0.46)),
                    JoinVisual::CardStatus(slot),
                ));
                card.spawn((
                    Text2d::new(idle_hint(slot)),
                    TextFont {
                        font_size: FontSize::Px(15.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.62, 0.68, 0.78)),
                    Transform::from_xyz(0.0, -28.0, 0.4).with_scale(Vec3::splat(0.40)),
                    JoinVisual::CardDevice(slot),
                ));
            });
        }

        // Countdown banner (`Go123`: "3", "2", "1", "GO!").
        p.spawn((
            Text2d::new(""),
            TextFont {
                font_size: FontSize::Px(46.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.90, 0.18)),
            Transform::from_xyz(0.0, -72.0, 712.0).with_scale(Vec3::splat(0.72)),
            JoinOverlay,
            JoinVisual::Countdown,
        ));

        // Controls footer.
        p.spawn((
            Text2d::new(
                "[Z/ENTER] P1   [T/F2] P2   [PAD A/X/START] JOIN   [FIRE] FASTER   [X/BKSP] LEAVE   [ESC] BACK",
            ),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.76, 0.82, 0.92)),
            Transform::from_xyz(0.0, -112.0, 711.0).with_scale(Vec3::splat(0.36)),
            JoinOverlay,
        ));
    });
}

/// Drives [`GameScreen::Join`] (`JoinScreen.cs`): device join/unjoin, Ironbro
/// single-slot gating, `3-2-1-GO!` countdown with `ReduceDelayTime`, and commit
/// to [`LocalInputSlots`] + [`CoopRoster`] -> [`GameScreen::Map`].
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_join_screen(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<(Entity, &Gamepad)>,
    mut screen: ResMut<GameScreen>,
    mut lobby: ResMut<JoinLobbyState>,
    assets: Option<Res<MenuAssets>>,
    (settings, mut versus, mut campaign_kind, mut fail): (
        Option<Res<GameSettings>>,
        Option<ResMut<VersusState>>,
        Option<ResMut<crate::level::CampaignKind>>,
        Option<ResMut<crate::flow::MissionFail>>,
    ),
    (mut input_slots, mut roster, mut coop_art, mut coop_buffs): (
        Option<ResMut<LocalInputSlots>>,
        Option<ResMut<CoopRoster>>,
        Option<ResMut<CoopArt>>,
        Option<ResMut<CoopBuffs>>,
    ),
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    overlays: Query<Entity, With<JoinOverlay>>,
    mut visuals: Query<(
        &JoinVisual,
        &mut Transform,
        Option<&mut Sprite>,
        Option<&mut Text2d>,
        Option<&mut TextColor>,
        Option<&mut Visibility>,
    )>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    if *screen != GameScreen::Join {
        if lobby.spawned {
            for e in &overlays {
                commands.entity(e).try_despawn();
            }
            lobby.spawned = false;
        }
        return;
    }

    let versus_kind = versus
        .as_deref()
        .map_or(crate::versus::VersusKind::Off, |v| v.kind);
    let camp_kind = campaign_kind
        .as_deref()
        .copied()
        .unwrap_or(crate::level::CampaignKind::WorldMap);
    let is_versus = !matches!(versus_kind, crate::versus::VersusKind::Off);
    let ironbro = !is_versus && settings.as_deref().is_some_and(|s| s.mode.is_ironbro());
    if !lobby.spawned {
        if let (Some(assets), Ok(cam)) = (assets.as_deref(), cam_q.single()) {
            spawn_join_ui(&mut commands, cam, assets, ironbro, versus_kind, camp_kind);
        }
        lobby.spawned = true;
    }

    lobby.anim_time += dt;
    if std::mem::take(&mut lobby.ignore_first_frame) {
        return;
    }

    let alt_held = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let esc = keys.just_pressed(KeyCode::Escape);

    // Collect join/fire and cancel presses per local device (`JoinScreen.Update`).
    let p1_fire = (!alt_held && keys.just_pressed(KeyCode::Enter))
        || keys.just_pressed(KeyCode::KeyZ)
        || keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::KeyJ);
    let p2_fire = keys.just_pressed(KeyCode::KeyT) || keys.just_pressed(KeyCode::F2);
    let p3_fire = keys.just_pressed(KeyCode::F3);
    let p4_fire = keys.just_pressed(KeyCode::F4);
    let p1_cancel = keys.just_pressed(KeyCode::KeyX) || keys.just_pressed(KeyCode::Backspace);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);

    let mut reduce_delay = 0.0f32;
    let mut any_cancel_when_empty = false;

    // 1. Keyboard join / fast-forward / cancel.
    for (pressed, scheme) in [
        (p1_fire, 0u8),
        (p2_fire && !shift, 1u8),
        (p3_fire && !shift, 2u8),
        (p4_fire && !shift, 3u8),
    ] {
        if !pressed {
            continue;
        }
        let dev = JoinDevice::Keyboard(scheme);
        if lobby.slot_for(dev).is_some() {
            reduce_delay += REDUCE_STEP;
            emit_sfx(&mut sfx, Sfx::TargetBeep);
        } else if lobby.join_device(dev, ironbro).is_some() {
            emit_sfx(&mut sfx, Sfx::TargetLock);
        }
    }

    if shift {
        for (key, scheme) in [(KeyCode::F2, 1u8), (KeyCode::F3, 2u8), (KeyCode::F4, 3u8)] {
            if keys.just_pressed(key) && lobby.unjoin_device(JoinDevice::Keyboard(scheme)).is_some()
            {
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }
        }
    }
    if p1_cancel {
        if lobby.unjoin_device(JoinDevice::Keyboard(0)).is_some() {
            emit_sfx(&mut sfx, Sfx::TargetBeep);
        } else if lobby.joined_count() == 0 {
            any_cancel_when_empty = true;
        }
    }

    // 2. Gamepad join / fast-forward / cancel.
    for (pad_entity, pad) in &gamepads {
        let dev = JoinDevice::Gamepad(pad_entity);
        let pad_join = pad.just_pressed(GamepadButton::South)
            || pad.just_pressed(GamepadButton::West)
            || pad.just_pressed(GamepadButton::Start);
        let pad_cancel = pad.just_pressed(GamepadButton::East);
        if pad_join {
            if lobby.slot_for(dev).is_some() {
                reduce_delay += REDUCE_STEP;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if lobby.join_device(dev, ironbro).is_some() {
                emit_sfx(&mut sfx, Sfx::TargetLock);
            }
        } else if pad_cancel {
            if lobby.unjoin_device(dev).is_some() {
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if lobby.joined_count() == 0 {
                any_cancel_when_empty = true;
            }
        }
    }

    // 3. Back to Main Menu (`Esc` or Cancel with 0 joined players).
    if esc || any_cancel_when_empty {
        emit_sfx(&mut sfx, Sfx::TargetBeep);
        if let Some(v) = versus.as_deref_mut() {
            v.stop();
        }
        if let Some(ck) = campaign_kind.as_deref_mut() {
            *ck = crate::level::CampaignKind::WorldMap;
        }
        lobby.reset();
        *screen = GameScreen::MainMenu;
        return;
    }

    // 4. Countdown routine (`JoinScreen.StartGameRoutine`, `JoinScreen.cs:284-408`).
    // Deathmatch/Versus requires >= 2 players before countdown begins (`JoinScreen.cs:284`).
    let min_players = if is_versus { 2 } else { 1 };
    if lobby.joined_count() < min_players {
        lobby.delay = JOIN_RESET_DELAY;
        lobby.last_step = 0;
    } else {
        let prev = lobby.delay;
        lobby.delay -= dt * COUNTDOWN_RATE + reduce_delay;
        if lobby.delay <= 5.0 && prev > 5.0 && lobby.last_step < 1 {
            lobby.last_step = 1;
            emit_sfx(&mut sfx, Sfx::AnnouncerThree);
        }
        if lobby.delay <= 4.0 && prev > 4.0 && lobby.last_step < 2 {
            lobby.last_step = 2;
            emit_sfx(&mut sfx, Sfx::AnnouncerTwo);
        }
        if lobby.delay <= 3.0 && prev > 3.0 && lobby.last_step < 3 {
            lobby.last_step = 3;
            emit_sfx(&mut sfx, Sfx::AnnouncerOne);
        }
        if lobby.delay <= 2.0 && prev > 2.0 && lobby.last_step < 4 {
            lobby.last_step = 4;
            emit_sfx(&mut sfx, Sfx::AnnouncerGo);
        }
        if lobby.delay <= 1.0 {
            if let (Some(slots), Some(r)) = (input_slots.as_deref_mut(), roster.as_deref_mut()) {
                lobby.commit_to_coop(slots, r, coop_art.as_deref_mut(), coop_buffs.as_deref_mut());
            }
            if is_versus {
                *screen = GameScreen::HeroSelect;
            } else if camp_kind != crate::level::CampaignKind::WorldMap {
                if let Some(f) = fail.as_deref_mut() {
                    f.restart = true;
                }
                *screen = GameScreen::Playing;
            } else {
                *screen = GameScreen::Map;
            }
            return;
        }
    }

    // 5. Animate waving backdrop, player cards (`JoinScreenPlayerEntry`), and 3-2-1-GO!.
    let scroll = (lobby.anim_time * 180.0).rem_euclid(SHADOW_TILE_W);
    for slot in 0..MAX_LOCAL_PLAYERS {
        let target = if lobby.slots[slot].is_some() {
            1.0
        } else {
            0.0
        };
        let card_t = &mut lobby.card_t[slot];
        *card_t = (*card_t + (target - *card_t) * (dt * 12.0).min(1.0)).clamp(0.0, 1.0);
    }

    let countdown_str = if lobby.joined_count() == 0 || lobby.delay > 5.0 {
        ""
    } else if lobby.delay > 4.0 {
        "3"
    } else if lobby.delay > 3.0 {
        "2"
    } else if lobby.delay > 2.0 {
        "1"
    } else {
        "GO!"
    };
    let pulse = 1.0 + (lobby.anim_time * 6.0).sin() * 0.06;

    for (vis, mut tf, sprite, text, color, visibility) in &mut visuals {
        match *vis {
            JoinVisual::FlagShadow(idx) => {
                tf.translation.x = scroll - SHADOW_TILE_W + idx as f32 * SHADOW_TILE_W;
            }
            JoinVisual::Prompt => {
                if let Some(mut v) = visibility {
                    let hide = ironbro && lobby.joined_count() > 0;
                    *v = if hide {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    };
                }
                tf.scale = Vec3::splat(0.48 * pulse);
            }
            JoinVisual::Countdown => {
                if let Some(mut t) = text {
                    t.0 = countdown_str.to_string();
                }
                let frac = lobby.delay.fract().clamp(0.0, 1.0);
                let pop = 0.72 + frac * 0.25;
                tf.scale = Vec3::splat(pop);
            }
            JoinVisual::CardRoot(slot) => {
                let s = 1.0 + lobby.card_t[slot] * 0.10;
                tf.scale = Vec3::splat(s);
            }
            JoinVisual::CardBorder(slot) => {
                if let Some(mut sp) = sprite {
                    sp.color = if lobby.slots[slot].is_some() {
                        DEFAULT_COOP_COLORS[slot]
                    } else {
                        Color::srgb(0.55, 0.58, 0.66)
                    };
                }
            }
            JoinVisual::CardTitle(slot) => {
                if let Some(mut c) = color {
                    c.0 = if lobby.slots[slot].is_some() {
                        DEFAULT_COOP_COLORS[slot]
                    } else {
                        Color::srgb(0.75, 0.78, 0.85)
                    };
                }
            }
            JoinVisual::CardStatus(slot) => {
                let joined = lobby.slots[slot].is_some();
                if let Some(mut t) = text {
                    t.0 = if joined { "READY!" } else { "OPEN" }.to_string();
                }
                if let Some(mut c) = color {
                    c.0 = if joined {
                        Color::srgb(1.0, 0.90, 0.22)
                    } else {
                        Color::srgb(0.62, 0.66, 0.74)
                    };
                }
            }
            JoinVisual::CardDevice(slot) => {
                if let Some(mut t) = text {
                    t.0 = lobby.slots[slot]
                        .map(JoinDevice::label)
                        .unwrap_or_else(|| idle_hint(slot))
                        .to_string();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn step(app: &mut App, key: Option<KeyCode>, dt_ms: u64) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(dt_ms));
        if let Some(k) = key {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(k);
        }
        app.update();
        if let Some(k) = key {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .release(k);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .clear_just_pressed(k);
        }
    }

    #[test]
    fn join_screen_joins_two_keyboard_players_counts_down_and_commits_coop() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(GameScreen::Join);
        app.insert_resource(JoinLobbyState::default());
        app.insert_resource(LocalInputSlots::single_player());
        app.insert_resource(CoopRoster::single_player(1));
        app.add_message::<Sfx>();
        app.add_systems(Update, update_join_screen);

        // P1 joins with Z, P2 joins with T.
        step(&mut app, Some(KeyCode::KeyZ), 16);
        step(&mut app, Some(KeyCode::KeyT), 16);
        assert_eq!(app.world().resource::<JoinLobbyState>().joined_count(), 2);

        // Fast-forward countdown by pressing Z repeatedly + stepping time until GameScreen::Map.
        for _ in 0..12 {
            if *app.world().resource::<GameScreen>() == GameScreen::Map {
                break;
            }
            step(&mut app, Some(KeyCode::KeyZ), 50);
        }
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Map);
        assert_eq!(app.world().resource::<CoopRoster>().joined_count(), 2);
        assert!(
            app.world()
                .resource::<LocalInputSlots>()
                .slot_for_keyboard(1)
                .is_some()
        );
    }

    #[test]
    fn join_screen_unjoin_and_esc_returns_to_main_menu() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(GameScreen::Join);
        app.insert_resource(JoinLobbyState::default());
        app.add_message::<Sfx>();
        app.add_systems(Update, update_join_screen);

        step(&mut app, Some(KeyCode::KeyZ), 16);
        assert_eq!(app.world().resource::<JoinLobbyState>().joined_count(), 1);
        // X unjoins P1 cleanly instead of exiting immediately.
        step(&mut app, Some(KeyCode::KeyX), 16);
        assert_eq!(app.world().resource::<JoinLobbyState>().joined_count(), 0);
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Join);
        // X again when 0 players are joined returns to MainMenu.
        step(&mut app, Some(KeyCode::KeyX), 16);
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::MainMenu);
    }

    #[test]
    fn join_screen_ironbro_caps_lobby_to_single_player() {
        let mut lobby = JoinLobbyState::default();
        assert_eq!(lobby.join_device(JoinDevice::Keyboard(0), true), Some(0));
        assert_eq!(lobby.join_device(JoinDevice::Keyboard(1), true), None);
        assert_eq!(lobby.joined_count(), 1);
    }
}
