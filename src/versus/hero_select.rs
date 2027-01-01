//! Versus **Hero Select** screen (`HeroSelectController.cs` + `NewHeroSelectController.cs`):
//! displays 6 randomized bro portraits with names and lets every joined player
//! cycle (`Left`/`Right`) and lock in (`Fire`/`Jump`) their bro for the next
//! Deathmatch round while showing each player's round-win tally.

use bevy::prelude::*;
use bevy::text::FontSize;
use platformer_core::coop::DEFAULT_COOP_COLORS;

use crate::assets::bro_defs;
use crate::assets::{local_assets_dir, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopRoster, InputDevice, LocalInputSlots, MAX_LOCAL_PLAYERS};
use crate::flow::MissionFail;
use crate::menu::{GameScreen, MenuAssets};
use crate::parallax::ParallaxCamera;

use super::{VersusKind, VersusState};

const POOL_SIZE: usize = 6;
const SHADOW_TILE_W: f32 = 512.0;
const WORLD_W: f32 = 454.0;
const WORLD_H: f32 = 260.0;
const CARD_XS: [f32; POOL_SIZE] = [-165.0, -99.0, -33.0, 33.0, 99.0, 165.0];
const CARD_Y: f32 = 26.0;
const PLAYER_XS: [f32; MAX_LOCAL_PLAYERS] = [-150.0, -50.0, 50.0, 150.0];
const PLAYER_Y: f32 = -60.0;

#[derive(Resource, Debug)]
pub struct HeroSelectState {
    pub pool: [usize; POOL_SIZE],
    pub cursor: [usize; MAX_LOCAL_PLAYERS],
    pub locked: [bool; MAX_LOCAL_PLAYERS],
    pub spawned: bool,
    pub anim_time: f32,
    pub ignore_first_frame: bool,
    pub rng: u32,
}

impl Default for HeroSelectState {
    fn default() -> Self {
        Self {
            pool: [0, 1, 2, 3, 4, 5],
            cursor: [0, 1, 2, 3],
            locked: [false; MAX_LOCAL_PLAYERS],
            spawned: false,
            anim_time: 0.0,
            ignore_first_frame: false,
            rng: 0xB40F_05CE,
        }
    }
}

impl HeroSelectState {
    /// Rolls 6 distinct playable bros from the 48-bro roster (`HeroSelectController`).
    pub fn roll_pool(&mut self, seed_bump: usize) {
        self.rng = self
            .rng
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223 ^ (seed_bump as u32).wrapping_mul(2654435761));
        let mut chosen: Vec<usize> = Vec::with_capacity(POOL_SIZE);
        let total = bro_defs::BROS.len();
        while chosen.len() < POOL_SIZE {
            self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let id = ((self.rng >> 16) as usize) % total;
            if !chosen.contains(&id) {
                chosen.push(id);
            }
        }
        for (i, &id) in chosen.iter().enumerate() {
            self.pool[i] = id;
        }
        self.cursor = [0, 1, 2, 3];
        self.locked = [false; MAX_LOCAL_PLAYERS];
        self.ignore_first_frame = true;
    }

    pub fn selected_bro_id(&self, slot: usize) -> usize {
        let idx = self.cursor[slot % MAX_LOCAL_PLAYERS] % POOL_SIZE;
        self.pool[idx]
    }
}

#[derive(Component)]
pub struct HeroSelectOverlay;

#[derive(Component, Clone, Copy)]
pub enum HeroSelectVisual {
    FlagShadow(usize),
    PoolBorder(usize),
    PlayerCardBorder(usize),
    PlayerChoice(usize),
    PlayerStatus(usize),
}

fn load_avatar(images: &mut Assets<Image>, bro_id: usize) -> Handle<Image> {
    let path = local_assets_dir().join(format!("props/avatar_{bro_id}.rgba"));
    match read_rgba_file(&path) {
        Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
        Err(_) => images.add(rgba_to_image(2, 2, [80, 90, 120, 255].repeat(4), false)),
    }
}

fn spawn_hero_select_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    images: &mut Assets<Image>,
    hs: &HeroSelectState,
    versus: &VersusState,
    roster: Option<&CoopRoster>,
) {
    let arena_name = versus.current_arena_name();
    let arena_prefix = if versus.kind == VersusKind::Race {
        "NEXT COURSE"
    } else {
        "NEXT ARENA"
    };
    commands.entity(cam).with_children(|p| {
        p.spawn((
            Sprite {
                image: assets.flag.clone(),
                custom_size: Some(Vec2::new(WORLD_W * 1.12, WORLD_H * 1.12)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 700.0),
            HeroSelectOverlay,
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
                HeroSelectOverlay,
                HeroSelectVisual::FlagShadow(idx),
            ));
        }
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.03, 0.08, 0.68),
                custom_size: Some(Vec2::new(WORLD_W + 120.0, WORLD_H + 120.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            HeroSelectOverlay,
        ));

        p.spawn((
            Text2d::new("SELECT YOUR BRO"),
            TextFont {
                font_size: FontSize::Px(30.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.22)),
            Transform::from_xyz(0.0, 102.0, 706.0).with_scale(Vec3::splat(0.56)),
            HeroSelectOverlay,
        ));
        p.spawn((
            Text2d::new(format!("{arena_prefix}: {arena_name}")),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::srgb(0.84, 0.90, 0.98)),
            Transform::from_xyz(0.0, 82.0, 706.2).with_scale(Vec3::splat(0.45)),
            HeroSelectOverlay,
        ));

        // 6 randomized bro portrait tiles.
        for (i, &cx) in CARD_XS.iter().enumerate() {
            let bro_id = hs.pool[i];
            let name = bro_defs::by_id(bro_id)
                .map(|b| b.name.to_uppercase())
                .unwrap_or_else(|| "BRO".to_string());
            let avatar = load_avatar(images, bro_id);
            p.spawn((
                Sprite {
                    image: assets.white.clone(),
                    color: Color::srgb(0.55, 0.58, 0.66),
                    custom_size: Some(Vec2::new(58.0, 68.0)),
                    ..default()
                },
                Transform::from_xyz(cx, CARD_Y, 706.8),
                HeroSelectOverlay,
                HeroSelectVisual::PoolBorder(i),
            ));
            p.spawn((
                Sprite {
                    image: assets.white.clone(),
                    color: Color::srgba(0.04, 0.06, 0.14, 0.94),
                    custom_size: Some(Vec2::new(54.0, 64.0)),
                    ..default()
                },
                Transform::from_xyz(cx, CARD_Y, 706.9),
                HeroSelectOverlay,
            ));
            p.spawn((
                Sprite {
                    image: avatar,
                    custom_size: Some(Vec2::splat(42.0)),
                    ..default()
                },
                Transform::from_xyz(cx, CARD_Y + 7.0, 707.2),
                HeroSelectOverlay,
            ));
            p.spawn((
                Text2d::new(name),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.96, 1.0)),
                Transform::from_xyz(cx, CARD_Y - 22.0, 707.5).with_scale(Vec3::splat(0.32)),
                HeroSelectOverlay,
            ));
        }

        // 4 player selection cards along the bottom (`P1..P4`).
        for (slot, &px) in PLAYER_XS.iter().enumerate() {
            let joined = roster.map_or(slot < 2, |r| r.is_joined(slot as u8));
            let col = if joined {
                DEFAULT_COOP_COLORS[slot]
            } else {
                Color::srgb(0.32, 0.34, 0.40)
            };
            p.spawn((
                Sprite {
                    image: assets.white.clone(),
                    color: col,
                    custom_size: Some(Vec2::new(88.0, 58.0)),
                    ..default()
                },
                Transform::from_xyz(px, PLAYER_Y, 707.0),
                HeroSelectOverlay,
                HeroSelectVisual::PlayerCardBorder(slot),
            ));
            p.spawn((
                Sprite {
                    image: assets.white.clone(),
                    color: Color::srgba(0.03, 0.05, 0.12, 0.94),
                    custom_size: Some(Vec2::new(84.0, 54.0)),
                    ..default()
                },
                Transform::from_xyz(px, PLAYER_Y, 707.1),
                HeroSelectOverlay,
            ));
            let wins = versus.round_wins[slot];
            p.spawn((
                Text2d::new(format!("P{}  WINS: {}", slot + 1, wins)),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(col),
                Transform::from_xyz(px, PLAYER_Y + 17.0, 707.4).with_scale(Vec3::splat(0.42)),
                HeroSelectOverlay,
            ));
            let choice = if joined {
                bro_defs::by_id(hs.selected_bro_id(slot))
                    .map(|b| b.name.to_uppercase())
                    .unwrap_or_else(|| "BRO".to_string())
            } else {
                "---".to_string()
            };
            p.spawn((
                Text2d::new(choice),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.96, 1.0)),
                Transform::from_xyz(px, PLAYER_Y - 1.0, 707.5).with_scale(Vec3::splat(0.38)),
                HeroSelectOverlay,
                HeroSelectVisual::PlayerChoice(slot),
            ));
            p.spawn((
                Text2d::new(if joined { "PICKING..." } else { "INACTIVE" }),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.75, 0.80, 0.88)),
                Transform::from_xyz(px, PLAYER_Y - 17.0, 707.6).with_scale(Vec3::splat(0.38)),
                HeroSelectOverlay,
                HeroSelectVisual::PlayerStatus(slot),
            ));
        }

        p.spawn((
            Text2d::new(
                "P1: ARROWS + Z/ENTER   |   P2: A/D + T   |   PADS: DPAD + A/X   |   [ESC] MENU",
            ),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.76, 0.82, 0.92)),
            Transform::from_xyz(0.0, -112.0, 711.0).with_scale(Vec3::splat(0.36)),
            HeroSelectOverlay,
        ));
    });
}

fn slot_nav(
    slot: usize,
    keys: &ButtonInput<KeyCode>,
    gamepads: &Query<(Entity, &Gamepad)>,
    input_slots: Option<&LocalInputSlots>,
) -> (bool, bool, bool, bool) {
    let dev = input_slots.and_then(|s| s.device_for(slot));
    match dev {
        Some(InputDevice::Gamepad(ent)) => {
            if let Ok((_, pad)) = gamepads.get(ent) {
                let left = pad.just_pressed(GamepadButton::DPadLeft);
                let right = pad.just_pressed(GamepadButton::DPadRight);
                let confirm =
                    pad.just_pressed(GamepadButton::South) || pad.just_pressed(GamepadButton::West);
                let cancel = pad.just_pressed(GamepadButton::East);
                return (left, right, confirm, cancel);
            }
            (false, false, false, false)
        }
        Some(InputDevice::Keyboard(1)) => (
            keys.just_pressed(KeyCode::KeyA),
            keys.just_pressed(KeyCode::KeyD),
            keys.just_pressed(KeyCode::KeyT) || keys.just_pressed(KeyCode::KeyY),
            keys.just_pressed(KeyCode::KeyU),
        ),
        Some(InputDevice::Keyboard(2)) => (
            keys.just_pressed(KeyCode::KeyJ),
            keys.just_pressed(KeyCode::KeyL),
            keys.just_pressed(KeyCode::F3),
            false,
        ),
        Some(InputDevice::Keyboard(3)) => (
            keys.just_pressed(KeyCode::BracketLeft),
            keys.just_pressed(KeyCode::BracketRight),
            keys.just_pressed(KeyCode::F4),
            false,
        ),
        _ => {
            if slot == 0 {
                let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
                (
                    keys.just_pressed(KeyCode::ArrowLeft),
                    keys.just_pressed(KeyCode::ArrowRight),
                    (!alt && keys.just_pressed(KeyCode::Enter))
                        || keys.just_pressed(KeyCode::KeyZ)
                        || keys.just_pressed(KeyCode::Space),
                    keys.just_pressed(KeyCode::KeyX),
                )
            } else if slot == 1 {
                (
                    keys.just_pressed(KeyCode::KeyA),
                    keys.just_pressed(KeyCode::KeyD),
                    keys.just_pressed(KeyCode::KeyT) || keys.just_pressed(KeyCode::KeyY),
                    keys.just_pressed(KeyCode::KeyU),
                )
            } else {
                (false, false, false, false)
            }
        }
    }
}

/// Drives [`GameScreen::HeroSelect`] (`HeroSelectController.cs`): each joined
/// player chooses from 6 randomized bros, then launches the Deathmatch arena!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_hero_select(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<(Entity, &Gamepad)>,
    mut screen: ResMut<GameScreen>,
    mut hs: ResMut<HeroSelectState>,
    mut versus: ResMut<VersusState>,
    mut fail: ResMut<MissionFail>,
    (assets, mut images): (Option<Res<MenuAssets>>, ResMut<Assets<Image>>),
    (input_slots, mut roster): (Option<Res<LocalInputSlots>>, Option<ResMut<CoopRoster>>),
    (mut net, coop_inputs): (
        Option<ResMut<crate::net::NetSession>>,
        Option<Res<crate::coop::CoopInputs<crate::input::PlayerInput>>>,
    ),
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut prev_remote_dir: Local<[i8; MAX_LOCAL_PLAYERS]>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    overlays: Query<Entity, With<HeroSelectOverlay>>,
    mut visuals: Query<(
        &HeroSelectVisual,
        &mut Transform,
        Option<&mut Sprite>,
        Option<&mut Text2d>,
        Option<&mut TextColor>,
    )>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    if *screen != GameScreen::HeroSelect {
        if hs.spawned {
            for e in &overlays {
                commands.entity(e).try_despawn();
            }
            hs.spawned = false;
        }
        return;
    }

    if !hs.spawned {
        hs.roll_pool(versus.arena_index + versus.round_wins.iter().sum::<u32>() as usize);
        if let (Some(assets), Ok(cam)) = (assets.as_deref(), cam_q.single()) {
            spawn_hero_select_ui(
                &mut commands,
                cam,
                assets,
                &mut images,
                &hs,
                &versus,
                roster.as_deref(),
            );
        }
        emit_sfx(&mut sfx, Sfx::AnnouncerChooseBro);
        hs.spawned = true;
    }

    hs.anim_time += dt;
    if std::mem::take(&mut hs.ignore_first_frame) {
        return;
    }

    let is_client = net.as_deref().is_some_and(|n| n.is_client());
    let is_host = net.as_deref().is_some_and(|n| n.is_host());

    if is_client
        && let Some(n) = net.as_deref_mut()
        && let Some((pool, cursor, locked_mask)) = n.pending_hero_select.take()
    {
        let mut pool_changed = false;
        for (i, &b) in pool.iter().enumerate() {
            if hs.pool[i] != b as usize {
                hs.pool[i] = b as usize;
                pool_changed = true;
            }
        }
        for i in 0..MAX_LOCAL_PLAYERS {
            hs.cursor[i] = (cursor[i] as usize) % POOL_SIZE;
            hs.locked[i] = (locked_mask & (1 << i)) != 0;
        }
        if pool_changed && hs.spawned {
            for e in &overlays {
                commands.entity(e).try_despawn();
            }
            if let (Some(assets), Ok(cam)) = (assets.as_deref(), cam_q.single()) {
                spawn_hero_select_ui(
                    &mut commands,
                    cam,
                    assets,
                    &mut images,
                    &hs,
                    &versus,
                    roster.as_deref(),
                );
            }
        }
    }

    if keys.just_pressed(KeyCode::Escape) {
        if let Some(n) = net.as_deref_mut()
            && n.is_online()
        {
            n.stop();
        }
        versus.stop();
        emit_sfx(&mut sfx, Sfx::TargetBeep);
        *screen = GameScreen::MainMenu;
        return;
    }

    let mut joined_mask = [false; MAX_LOCAL_PLAYERS];
    for (slot, m) in joined_mask.iter_mut().enumerate() {
        *m = roster
            .as_deref()
            .map_or(slot < 2, |r| r.is_joined(slot as u8));
    }

    if !is_client {
        for (slot, &is_joined) in joined_mask.iter().enumerate() {
            if !is_joined {
                continue;
            }
            let (left, right, confirm, cancel) = if is_host && slot > 0 {
                // Drive remote online slots from networked `CoopInputs` so 2-4P
                // Online Versus never softlocks on Round 2+ HeroSelect!
                coop_inputs
                    .as_deref()
                    .map_or((false, false, false, false), |c| {
                        let ci = c.get(slot as u8);
                        let dir = if ci.move_x < -0.5 {
                            -1
                        } else if ci.move_x > 0.5 {
                            1
                        } else {
                            0
                        };
                        let prev = prev_remote_dir[slot];
                        prev_remote_dir[slot] = dir;
                        (
                            dir == -1 && prev != -1,
                            dir == 1 && prev != 1,
                            ci.fire_just_pressed || ci.jump_button_just_pressed,
                            ci.special_just_pressed,
                        )
                    })
            } else {
                slot_nav(slot, &keys, &gamepads, input_slots.as_deref())
            };
            if hs.locked[slot] {
                if cancel {
                    hs.locked[slot] = false;
                    emit_sfx(&mut sfx, Sfx::TargetBeep);
                }
                continue;
            }
            if left {
                hs.cursor[slot] = (hs.cursor[slot] + POOL_SIZE - 1) % POOL_SIZE;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if right {
                hs.cursor[slot] = (hs.cursor[slot] + 1) % POOL_SIZE;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }
            if confirm {
                hs.locked[slot] = true;
                emit_sfx(&mut sfx, Sfx::TargetLock);
            }
        }
    }

    // Host reliably broadcasts `HeroSelectSync` whenever pool/cursor/locked state changes
    // so remote Clients see the exact same 6 bro portraits, live cursors, and READY badges!
    if is_host && let Some(n) = net.as_deref_mut() {
        let mut pool = [0u8; POOL_SIZE];
        for (i, dst) in pool.iter_mut().enumerate() {
            *dst = hs.pool[i] as u8;
        }
        let mut cursor = [0u8; MAX_LOCAL_PLAYERS];
        let mut locked_mask = 0u8;
        for (i, dst) in cursor.iter_mut().enumerate() {
            *dst = hs.cursor[i] as u8;
            if hs.locked[i] {
                locked_mask |= 1 << i;
            }
        }
        let sig = (pool, cursor, locked_mask);
        if n.last_hero_select_sig != Some(sig) {
            n.last_hero_select_sig = Some(sig);
            let now = n.clock;
            let bytes = crate::net::NetMsg::HeroSelectSync {
                pool,
                cursor,
                locked_mask,
            }
            .encode();
            if let Some(ref mut peer) = n.peer {
                peer.broadcast_reliable(&bytes, false, now);
            }
        }
    }

    let all_locked = joined_mask
        .iter()
        .enumerate()
        .filter(|(_, j)| **j)
        .all(|(i, _)| hs.locked[i]);
    let any_joined = joined_mask.iter().any(|&j| j);
    if !is_client && any_joined && all_locked {
        for (slot, dst) in versus.selected_bros.iter_mut().enumerate() {
            *dst = hs.selected_bro_id(slot);
        }
        let target_kind = if versus.kind == VersusKind::Race {
            VersusKind::Race
        } else {
            VersusKind::Deathmatch
        };
        versus.reset_round(target_kind, joined_mask);
        if let Some(r) = roster.as_deref_mut() {
            for (slot, &j) in joined_mask.iter().enumerate() {
                if j {
                    r.set_lives(slot as u8, versus.starting_lives());
                    r.mark_alive(slot as u8);
                }
            }
        }
        fail.restart = true;
        *screen = GameScreen::Playing;
        return;
    }

    // Animate backdrop & highlight selected pool tiles + player cards.
    let scroll = (hs.anim_time * 180.0).rem_euclid(SHADOW_TILE_W);
    for (vis, mut tf, sprite, text, color) in &mut visuals {
        match *vis {
            HeroSelectVisual::FlagShadow(idx) => {
                tf.translation.x = scroll - SHADOW_TILE_W + idx as f32 * SHADOW_TILE_W;
            }
            HeroSelectVisual::PoolBorder(i) => {
                let picker = joined_mask
                    .iter()
                    .enumerate()
                    .find(|(s, j)| **j && hs.cursor[*s] == i)
                    .map(|(s, _)| s);
                if let Some(mut sp) = sprite {
                    sp.color = picker
                        .map(|s| DEFAULT_COOP_COLORS[s])
                        .unwrap_or(Color::srgb(0.45, 0.48, 0.56));
                }
            }
            HeroSelectVisual::PlayerCardBorder(slot) => {
                if let Some(mut sp) = sprite {
                    if !joined_mask[slot] {
                        sp.color = Color::srgb(0.28, 0.30, 0.36);
                    } else if hs.locked[slot] {
                        sp.color = Color::srgb(1.0, 0.88, 0.22);
                    } else {
                        sp.color = DEFAULT_COOP_COLORS[slot];
                    }
                }
            }
            HeroSelectVisual::PlayerChoice(slot) => {
                if let Some(mut t) = text {
                    t.0 = if joined_mask[slot] {
                        bro_defs::by_id(hs.selected_bro_id(slot))
                            .map(|b| b.name.to_uppercase())
                            .unwrap_or_else(|| "BRO".to_string())
                    } else {
                        "---".to_string()
                    };
                }
            }
            HeroSelectVisual::PlayerStatus(slot) => {
                if let Some(mut t) = text {
                    t.0 = if !joined_mask[slot] {
                        "INACTIVE"
                    } else if hs.locked[slot] {
                        "READY!"
                    } else {
                        "PICKING..."
                    }
                    .to_string();
                }
                if let Some(mut c) = color {
                    c.0 = if hs.locked[slot] {
                        Color::srgb(1.0, 0.90, 0.22)
                    } else {
                        Color::srgb(0.75, 0.80, 0.88)
                    };
                }
            }
        }
    }
}
