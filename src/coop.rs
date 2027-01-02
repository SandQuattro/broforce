//! Broforce 2–4 player local co-op integration on top of `platformer_core::coop`
//! and `platformer_core::input::LocalInputSlots`.
//!
//! - Slot 0 (P1): Blue, bottom-left HUD, Arrows + Z/X/C/V (plus WASD/J/K/L/F/U
//!   and any gamepad while playing solo).
//! - Slot 1 (P2): Red, bottom-right HUD (mirrored), split-keyboard (`WASD` +
//!   `T` fire / `Y` special / `U` melee / `E` jump / `I` flex / `RShift` sprint)
//!   or 2nd gamepad. Press `T` or `F2` (or Start/A on a gamepad) to drop in.
//! - Slots 2–3 (P3/P4): Orange top-left / Purple top-right HUD, gamepads (or
//!   `F3`/`F4` / `BF_PLAYERS=3..4` for keyboard/automated testing).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
pub use platformer_core::coop::{
    CoopLeashConfig, CoopRoster, OffscreenAction, PlayerSlot, coop_camera_focus, corner_for_slot,
    step_offscreen_leash,
};
pub use platformer_core::input::{CoopInputs, InputDevice, LocalInputSlots, MAX_LOCAL_PLAYERS};

use crate::assets::bro_defs::{self, BroDef};
use crate::assets::{HudSprites, PlayerSprites, local_assets_dir};
use crate::audio::{Sfx, Voices, emit_sfx, emit_voice};
use crate::cutscene::CutsceneState;
use crate::flow::MissionFail;
use crate::hud::{HudPanel, spawn_player_hud};
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    ActiveBroDef, ActiveSpecialBuffs, BroUnlocks, CoopBuffs, GunVisual, IndianaWhipVisual, Player,
    PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, TimeSlow, spawn_player_for_slot, starting_ammo,
};
use crate::vfx::{VfxEvent, emit_vfx};

/// Distinct default bro IDs for P1..P4 when `BF_BROS` is unset:
/// Rambro (0), Brominator (1), Bro Hard (2), MacBrover (3).
const DEFAULT_COOP_BRO_IDS: [usize; MAX_LOCAL_PLAYERS] = [0, 1, 2, 3];

/// Loaded per-slot bro definition and visual assets for players 1..4.
pub struct SlotArt {
    pub def: BroDef,
    pub sprites: PlayerSprites,
    pub hud: HudSprites,
}

/// Resource storing per-slot bro art for local co-op players (`0..4`).
///
/// Slot 0 mirrors `ActiveBroDef` / `PlayerSprites` / `HudSprites`; slots `1..4`
/// carry their own independent bro sheets and HUD portraits.
#[derive(Resource, Default)]
pub struct CoopArt {
    pub slots: [Option<SlotArt>; MAX_LOCAL_PLAYERS],
}

impl CoopArt {
    pub fn set_slot(&mut self, slot: u8, def: BroDef, sprites: PlayerSprites, hud: HudSprites) {
        if let Some(entry) = self.slots.get_mut(slot as usize) {
            *entry = Some(SlotArt { def, sprites, hud });
        }
    }

    pub fn clear_slot(&mut self, slot: u8) {
        if let Some(entry) = self.slots.get_mut(slot as usize) {
            *entry = None;
        }
    }

    pub fn def(&self, slot: u8) -> Option<BroDef> {
        self.slots
            .get(slot as usize)
            .and_then(|s| s.as_ref().map(|a| a.def))
    }

    pub fn sprites(&self, slot: u8) -> Option<&PlayerSprites> {
        self.slots
            .get(slot as usize)
            .and_then(|s| s.as_ref().map(|a| &a.sprites))
    }

    pub fn hud(&self, slot: u8) -> Option<&HudSprites> {
        self.slots
            .get(slot as usize)
            .and_then(|s| s.as_ref().map(|a| &a.hud))
    }
}

/// Whom each player plays, with his pictures.
#[derive(SystemParam)]
pub struct Bros<'w> {
    active: Option<Res<'w, ActiveBroDef>>,
    sprites: Option<Res<'w, PlayerSprites>>,
    art: Option<Res<'w, CoopArt>>,
}

impl Bros<'_> {
    pub fn def(&self, slot: PlayerSlot) -> Option<BroDef> {
        if slot == PlayerSlot::P1 {
            self.active.as_deref().map(|active| active.0)
        } else {
            self.art.as_deref()?.def(slot.0)
        }
    }

    pub fn sprites(&self, slot: PlayerSlot) -> Option<&PlayerSprites> {
        if slot == PlayerSlot::P1 {
            self.sprites.as_deref()
        } else {
            self.art.as_deref()?.sprites(slot.0)
        }
    }

    /// True if the player `slot` plays the bro `id`.
    pub fn plays(&self, slot: PlayerSlot, id: usize) -> bool {
        self.def(slot).is_some_and(|def| def.id == id)
    }
}

/// The keys of each player.
#[derive(SystemParam)]
pub struct Inputs<'w> {
    p1: Option<Res<'w, PlayerInput>>,
    coop: Option<Res<'w, CoopInputs<PlayerInput>>>,
}

impl Inputs<'_> {
    pub fn of(&self, slot: PlayerSlot) -> PlayerInput {
        if slot == PlayerSlot::P1 {
            self.p1.as_deref().copied().unwrap_or_default()
        } else {
            (self.coop.as_deref()).map_or_else(default, |coop| *coop.get(slot.0))
        }
    }
}

/// The keys of each player, for those who take a press away from him.
#[derive(SystemParam)]
pub struct InputsMut<'w> {
    p1: Option<ResMut<'w, PlayerInput>>,
    coop: Option<ResMut<'w, CoopInputs<PlayerInput>>>,
}

impl InputsMut<'_> {
    pub fn of(&mut self, slot: PlayerSlot) -> Option<&mut PlayerInput> {
        if slot == PlayerSlot::P1 {
            self.p1.as_deref_mut()
        } else {
            self.coop.as_deref_mut().map(|coop| coop.get_mut(slot.0))
        }
    }

    pub fn all(&self) -> impl Iterator<Item = &PlayerInput> {
        let coop = self
            .coop
            .as_deref()
            .map_or(&[][..], |coop| &coop.slots[1..]);
        self.p1.as_deref().into_iter().chain(coop)
    }

    /// The heroes get these keys instead of those that their players press.
    pub fn set_all(&mut self, input: PlayerInput) {
        for slot in all_slots() {
            if let Some(keys) = self.of(slot) {
                *keys = input;
            }
        }
    }
}

/// The component `PlayerSlot` of an entity, which those of P1 may lack.
pub fn slot_of(slot: Option<&PlayerSlot>) -> PlayerSlot {
    slot.copied().unwrap_or_default()
}

/// All players, whether they play or not.
pub fn all_slots() -> impl Iterator<Item = PlayerSlot> {
    (0..MAX_LOCAL_PLAYERS as u8).map(PlayerSlot)
}

/// Queued per-slot bro switches (`(BroDef, reset_to_spawn)`) for slots `0..4`.
#[derive(Resource, Default)]
pub struct CoopPendingSwitches {
    pub slots: [Option<(BroDef, bool)>; MAX_LOCAL_PLAYERS],
}

impl CoopPendingSwitches {
    pub fn queue(&mut self, slot: u8, def: BroDef, at_spawn: bool) {
        if let Some(entry) = self.slots.get_mut(slot as usize) {
            *entry = Some((def, at_spawn));
        }
    }

    pub fn take(&mut self, slot: u8) -> Option<(BroDef, bool)> {
        self.slots.get_mut(slot as usize).and_then(Option::take)
    }
}

/// Dead teammates waiting to be revived at a rescued captive's world feet.
#[derive(Resource, Default)]
pub struct CoopReviveQueue {
    pub pending: Vec<(u8, Vec2, BroDef)>,
}

/// Bundled optional co-op resources for systems that stay under Bevy's 16-param cap.
#[derive(SystemParam)]
pub struct CoopState<'w> {
    pub roster: Option<ResMut<'w, CoopRoster>>,
    pub art: Option<Res<'w, CoopArt>>,
    pub pending: Option<ResMut<'w, CoopPendingSwitches>>,
    pub revive_queue: Option<ResMut<'w, CoopReviveQueue>>,
    pub buffs: Option<ResMut<'w, CoopBuffs>>,
}

/// Initial local player count from `BF_PLAYERS` (`1..=4`, default `1`).
pub fn initial_player_count() -> usize {
    std::env::var("BF_PLAYERS")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, MAX_LOCAL_PLAYERS)
}

/// Picks the initial `BroDef` for `slot` (`0..4`), honoring `BF_BROS="a,b,c,d"`
/// if set, or choosing distinct bros so teammates don't duplicate P1.
pub fn initial_bro_for_slot(slot: u8, p1_id: usize) -> BroDef {
    if let Ok(spec) = std::env::var("BF_BROS") {
        let ids: Vec<usize> = spec
            .split(',')
            .filter_map(|p| p.trim().parse::<usize>().ok())
            .collect();
        if let Some(&id) = ids.get(slot as usize)
            && let Some(def) = bro_defs::by_id(id)
        {
            return *def;
        }
    }
    if slot == 0 {
        return *bro_defs::by_id(p1_id).unwrap_or(&bro_defs::BROS[0]);
    }
    let mut candidate = DEFAULT_COOP_BRO_IDS[(slot as usize).min(MAX_LOCAL_PLAYERS - 1)];
    if candidate == p1_id {
        candidate = (p1_id + slot as usize) % bro_defs::BROS.len();
    }
    *bro_defs::by_id(candidate).unwrap_or(&bro_defs::BROS[0])
}

/// Builds initial [`LocalInputSlots`] for `player_count` (`1..=4`).
///
/// - `1`: P1 uses `KeyboardAndAnyGamepad`.
/// - `2+`: P1 uses `Keyboard(0)` (Arrows), P2 uses `Keyboard(1)` (WASD + T/Y/U),
///   and P3/P4 start as empty keyboard schemes ready to be claimed by gamepads.
pub fn initial_input_slots(player_count: usize) -> LocalInputSlots {
    let mut slots = LocalInputSlots::single_player();
    if player_count >= 2 {
        slots.join_keyboard(1);
    }
    if player_count >= 3 {
        slots.join_keyboard(2);
    }
    if player_count >= 4 {
        slots.join_keyboard(3);
    }
    slots
}

/// Live drop-in / drop-out handler during gameplay:
/// - Press `F2` or `T` (P2 Fire) to join P2 on split-keyboard (`WASD + T/Y/U/E`).
/// - Press `Start` / `South` / `West` on any unassigned gamepad to join P2..P4.
/// - Press `F3`/`F4` to join P3/P4 for quick keyboard testing.
/// - Press `Shift+F2`/`F3`/`F4` to drop out slot 1/2/3.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn handle_coop_drop_in(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<(Entity, &Gamepad)>,
    (cutscene, fail, level, active_p1): (
        Option<Res<CutsceneState>>,
        Option<Res<MissionFail>>,
        Option<Res<LevelData>>,
        Option<Res<ActiveBroDef>>,
    ),
    mut unlocks: Option<ResMut<BroUnlocks>>,
    mut images: ResMut<Assets<Image>>,
    (mut input_slots, mut roster, mut art, mut coop_buffs): (
        ResMut<LocalInputSlots>,
        ResMut<CoopRoster>,
        ResMut<CoopArt>,
        Option<ResMut<CoopBuffs>>,
    ),
    net: Option<Res<crate::net::NetSession>>,
    (mut sfx, mut voices): (Option<ResMut<Messages<Sfx>>>, Option<ResMut<Voices>>),
    cam_q: Query<Entity, With<ParallaxCamera>>,
    players: Query<
        (
            Entity,
            Option<&PlayerSlot>,
            &Transform,
            Option<&PlayerLife>,
            Option<&PlayerIntro>,
        ),
        With<Player>,
    >,
    guns: Query<(Entity, Option<&PlayerSlot>), With<GunVisual>>,
    whips: Query<(Entity, Option<&PlayerSlot>), With<IndianaWhipVisual>>,
    huds: Query<(Entity, &HudPanel)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let Some(level) = level else {
        return;
    };
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let is_online = net.as_deref().is_some_and(|n| n.is_online());

    // 1. Clean up disconnected gamepads (offline only).
    let mut dropped_slots: Vec<u8> = Vec::new();
    if !is_online {
        let live_pads: Vec<Entity> = gamepads.iter().map(|(e, _)| e).collect();
        for slot in 1..MAX_LOCAL_PLAYERS {
            if let Some(InputDevice::Gamepad(pad)) = input_slots.device_for(slot)
                && !live_pads.contains(&pad)
            {
                input_slots.remove_gamepad(pad);
                dropped_slots.push(slot as u8);
            }
        }

        // 2. Explicit drop-out (`Shift + F2/F3/F4`).
        if shift {
            for (key, slot) in [(KeyCode::F2, 1u8), (KeyCode::F3, 2u8), (KeyCode::F4, 3u8)] {
                if keys.just_pressed(key) && roster.is_joined(slot) {
                    input_slots.leave_slot(slot as usize);
                    dropped_slots.push(slot);
                }
            }
        }
    }
    for slot in dropped_slots {
        if roster.leave(slot) {
            art.clear_slot(slot);
            if let Some(cb) = coop_buffs.as_deref_mut() {
                cb.clear_slot(slot);
            }
            despawn_slot_entities(&mut commands, slot, &players, &guns, &whips, &huds);
        }
    }
    // Also clean up any slot removed externally (e.g. a disconnected online client).
    for slot in 1..MAX_LOCAL_PLAYERS as u8 {
        let has_entity = players
            .iter()
            .any(|(_, s, ..)| s.copied().unwrap_or(PlayerSlot::P1).0 == slot);
        if !roster.is_joined(slot) && has_entity {
            art.clear_slot(slot);
            if let Some(cb) = coop_buffs.as_deref_mut() {
                cb.clear_slot(slot);
            }
            despawn_slot_entities(&mut commands, slot, &players, &guns, &whips, &huds);
        }
    }

    // 3. Drop-in triggers (local drop-in disabled during online sessions so
    // keyboard/gamepad slots cannot collide with network peer slots).
    let mut newly_joined: Vec<u8> = Vec::new();
    if !shift && !is_online {
        // P2 split-keyboard drop-in (`F2` or original P2 Fire `T`).
        let p2_kb_trigger = keys.just_pressed(KeyCode::F2)
            || (keys.just_pressed(KeyCode::KeyT) && input_slots.slot_for_keyboard(1).is_none());
        if p2_kb_trigger
            && let Some(slot) = input_slots.join_keyboard(1)
            && roster.join(slot as u8, 1)
        {
            newly_joined.push(slot as u8);
        }
        // Quick P3/P4 drop-in (`F3`/`F4`).
        for (key, scheme) in [(KeyCode::F3, 2u8), (KeyCode::F4, 3u8)] {
            if keys.just_pressed(key)
                && let Some(slot) = input_slots.join_keyboard(scheme)
                && roster.join(slot as u8, 1)
            {
                newly_joined.push(slot as u8);
            }
        }
    }
    // Unassigned gamepad drop-in (`Start`, `South`, or `West`).
    if !is_online {
        for (pad_entity, pad) in &gamepads {
            if input_slots.slot_for_gamepad(pad_entity).is_some() {
                continue;
            }
            let pressed = pad.just_pressed(GamepadButton::Start)
                || pad.just_pressed(GamepadButton::South)
                || pad.just_pressed(GamepadButton::West);
            if pressed
                && let Some(slot) = input_slots.join_gamepad(pad_entity)
                && roster.join(slot as u8, 1)
            {
                newly_joined.push(slot as u8);
            }
        }
    }
    // Also spawn any slot joined externally (e.g. a late-joining online client).
    for slot in 1..MAX_LOCAL_PLAYERS as u8 {
        let has_entity = players
            .iter()
            .any(|(_, s, ..)| s.copied().unwrap_or(PlayerSlot::P1).0 == slot);
        if roster.is_joined(slot) && !has_entity && !newly_joined.contains(&slot) {
            newly_joined.push(slot);
        }
    }

    if newly_joined.is_empty() {
        return;
    }

    // Spawn each newly joined player next to the lead alive teammate (or level spawn).
    let anchor = players
        .iter()
        .filter(|(_, _, _, life, intro)| {
            !life.is_some_and(|l| l.dead) && !intro.is_some_and(|i| i.pending)
        })
        .max_by(|a, b| a.2.translation.x.total_cmp(&b.2.translation.x))
        .map(|(_, _, tf, _, _)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
        .unwrap_or_else(|| {
            Vec2::new(
                level.spawn_tile.0 as f32 * TILE,
                level.spawn_tile.1 as f32 * TILE,
            )
        });
    let intro_pending = players
        .iter()
        .any(|(_, _, _, _, intro)| intro.is_some_and(|i| i.pending));
    let p1_id = active_p1.as_deref().map_or(0, |a| a.0.id);
    let root = local_assets_dir();
    let cam_entity = cam_q.single().ok();

    for slot in newly_joined {
        if let Some(cb) = coop_buffs.as_deref_mut() {
            cb.clear_slot(slot);
        }
        let def = if let Some(u) = unlocks.as_deref_mut() {
            let avoid = art.def(slot.saturating_sub(1)).map_or(p1_id, |d| d.id);
            u.select_next_bro_for_mode(avoid, false, false).0
        } else {
            initial_bro_for_slot(slot, p1_id)
        };
        let sprites = PlayerSprites::load_for_slot(&root, &mut images, &def, slot);
        let hud_sprites = HudSprites::load(&root, &mut images, &def);
        let color = roster.color(slot);
        let spawn_at = anchor + Vec2::new(slot as f32 * 8.0, 12.0);
        spawn_player_for_slot(
            &mut commands,
            &sprites,
            &level,
            &def,
            PlayerSlot(slot),
            if intro_pending { None } else { Some(spawn_at) },
            intro_pending,
        );
        if let Some(cam) = cam_entity {
            spawn_player_hud(
                &mut commands,
                cam,
                &hud_sprites,
                PlayerSlot(slot),
                color,
                starting_ammo(&def) as usize,
                roster.lives(slot) as usize,
            );
        }
        art.set_slot(slot, def, sprites, hud_sprites);
        emit_voice(&mut sfx, &mut voices, PlayerSlot(slot), Sfx::Rescue);
    }
}

#[allow(clippy::type_complexity)]
fn despawn_slot_entities(
    commands: &mut Commands,
    slot: u8,
    players: &Query<
        (
            Entity,
            Option<&PlayerSlot>,
            &Transform,
            Option<&PlayerLife>,
            Option<&PlayerIntro>,
        ),
        With<Player>,
    >,
    guns: &Query<(Entity, Option<&PlayerSlot>), With<GunVisual>>,
    whips: &Query<(Entity, Option<&PlayerSlot>), With<IndianaWhipVisual>>,
    huds: &Query<(Entity, &HudPanel)>,
) {
    let target = PlayerSlot(slot);
    for (e, ps, ..) in players {
        if ps.copied().unwrap_or(PlayerSlot::P1) == target {
            commands.entity(e).try_despawn();
        }
    }
    for (e, ps) in guns {
        if ps.copied().unwrap_or(PlayerSlot::P1) == target {
            commands.entity(e).try_despawn();
        }
    }
    for (e, ps) in whips {
        if ps.copied().unwrap_or(PlayerSlot::P1) == target {
            commands.entity(e).try_despawn();
        }
    }
    for (e, panel) in huds {
        if panel.0 == target {
            commands.entity(e).try_despawn();
        }
    }
}

/// `TestVanDammeAnim.CheckHighFive` + `Map.CheckHighFive` + `HeroController.HighFiveBoost`
/// (`TestVanDammeAnim.cs:3612-3674`, `Map.cs:3597-3620`, `HeroController.cs:2123-2128`):
///
/// When two facing teammates within `16 px` horizontally (measured between their
/// forward hands `x + facing * 8`) and `8 px` vertically flex together, they
/// connect a High-Five:
/// - Both players receive `high_five_boost_time = 3.7 s` (`1.4×` delta speed
///   while world slow-mo runs).
/// - Global `TimeSlow` activates for `3.7 s`.
/// - Emits `Sfx::BassDrop`, `VfxEvent::DistortionRing`, and `VfxEvent::WhitePop`
///   at the midpoint `(mid_x, feet_y + 17)`.
pub const HIGH_FIVE_BOOST_DURATION: f32 = 3.7;
const HIGH_FIVE_COOLDOWN: f32 = 0.5;
const HIGH_FIVE_X_RANGE: f32 = 16.0;
const HIGH_FIVE_Y_RANGE: f32 = 8.0;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn check_coop_high_five(
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut coop_buffs: Option<ResMut<CoopBuffs>>,
    mut time_slow: Option<ResMut<TimeSlow>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    players: Query<(
        Option<&PlayerSlot>,
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let Some(p1_buffs) = buffs.as_deref_mut() else {
        return;
    };
    let flexing: Vec<(u8, Vec2, f32)> = players
        .iter()
        .filter_map(|(slot_opt, player, tf, intro, life)| {
            if intro.is_some_and(|i| i.pending) || life.is_some_and(|l| l.dead) {
                return None;
            }
            let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
            let b = CoopBuffs::get(slot, p1_buffs, coop_buffs.as_deref());
            if !b.flex.is_on() || b.high_five_boost_time > 0.0 || b.high_five_cooldown > 0.0 {
                return None;
            }
            let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            Some((slot, feet, player.facing.signum()))
        })
        .collect();

    if flexing.len() < 2 {
        return;
    }

    let mut matched = [false; MAX_LOCAL_PLAYERS];
    for i in 0..flexing.len() {
        let (slot_a, feet_a, dir_a) = flexing[i];
        if matched[slot_a as usize] {
            continue;
        }
        let hand_a = feet_a.x + dir_a * 8.0;
        for &(slot_b, feet_b, dir_b) in &flexing[(i + 1)..] {
            if matched[slot_b as usize] || dir_a == dir_b {
                continue;
            }
            let hand_b = feet_b.x + dir_b * 8.0;
            let dx = hand_b - hand_a;
            let dy = feet_b.y - feet_a.y;
            if dx.abs() < HIGH_FIVE_X_RANGE && dy.abs() < HIGH_FIVE_Y_RANGE {
                matched[slot_a as usize] = true;
                matched[slot_b as usize] = true;
                for slot in [slot_a, slot_b] {
                    let b = CoopBuffs::get_mut(slot, p1_buffs, coop_buffs.as_deref_mut());
                    b.high_five_boost_time = HIGH_FIVE_BOOST_DURATION;
                    b.high_five_cooldown = HIGH_FIVE_COOLDOWN;
                }
                if let Some(ts) = time_slow.as_deref_mut() {
                    ts.timer = ts.timer.max(HIGH_FIVE_BOOST_DURATION);
                }
                let mid = Vec2::new((hand_a + hand_b) * 0.5, feet_a.y + 17.0);
                emit_sfx(&mut sfx, Sfx::BassDrop);
                emit_vfx(&mut vfx, VfxEvent::DistortionRing { pos: mid });
                emit_vfx(&mut vfx, VfxEvent::WhitePop { pos: mid });
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_input_slots_split_keyboard_for_two_or_more_players() {
        let solo = initial_input_slots(1);
        assert_eq!(solo.active_count(), 1);
        assert_eq!(solo.device_for(0), Some(InputDevice::KeyboardAndAnyGamepad));

        let duo = initial_input_slots(2);
        assert_eq!(duo.active_count(), 2);
        assert_eq!(duo.device_for(0), Some(InputDevice::Keyboard(0)));
        assert_eq!(duo.device_for(1), Some(InputDevice::Keyboard(1)));

        let quad = initial_input_slots(4);
        assert_eq!(quad.active_count(), 4);
    }

    #[test]
    fn initial_bro_for_slot_avoids_duplicating_p1() {
        let p1 = initial_bro_for_slot(0, 1);
        let p2 = initial_bro_for_slot(1, 1);
        assert_eq!(p1.id, 1);
        assert_ne!(p2.id, p1.id);
    }

    #[test]
    fn coop_mission_fail_waits_for_all_joined_players_to_die() {
        use crate::assets::HudSprites;
        use crate::player::{
            PendingBroSwitch, PlayerLife, PlayerLives, parachute::Parachute, update_player_life,
        };
        use std::time::Duration;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(PlayerLives(1));
        app.insert_resource(CoopRoster::with_players(2, 1));
        app.insert_resource(PendingBroSwitch::default());
        app.insert_resource(CoopPendingSwitches::default());
        app.insert_resource(CoopReviveQueue::default());
        app.insert_resource(MissionFail::default());
        app.insert_resource(HudSprites {
            avatar: Handle::default(),
            fire_avatar_1: Handle::default(),
            fire_avatar_2: Handle::default(),
            dead_avatar: Handle::default(),
            alt_avatar: None,
            grenade: Handle::default(),
            rescue_circle: Handle::default(),
            rescue_plus1: Handle::default(),
            lives: Vec::new(),
            white: Handle::default(),
        });
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| time.advance_by(Duration::from_millis(50)),
                update_player_life,
            )
                .chain(),
        );

        let p1 = app
            .world_mut()
            .spawn((
                PlayerSlot::P1,
                Player::standing(Vec2::new(100.0, 64.0)),
                PlayerLife {
                    dead: true,
                    timer: 0.05,
                    invuln: 0.0,
                    hit_applied: false,
                },
                Parachute::default(),
                Sprite::default(),
                Transform::from_xyz(100.0, 64.0 + SPRITE_OFFSET_Y, 0.0),
                Visibility::Inherited,
            ))
            .id();
        let p2 = app
            .world_mut()
            .spawn((
                PlayerSlot::P2,
                Player::standing(Vec2::new(140.0, 64.0)),
                PlayerLife::default(),
                Parachute::default(),
                Sprite::default(),
                Transform::from_xyz(140.0, 64.0 + SPRITE_OFFSET_Y, 0.0),
                Visibility::Inherited,
            ))
            .id();

        for _ in 0..4 {
            app.update();
        }
        assert!(
            !app.world().resource::<MissionFail>().active,
            "P2 is still alive, so P1 dying with 0 lives must NOT trigger MissionFail"
        );
        assert!(app.world().get::<PlayerLife>(p1).unwrap().dead);

        // Now kill P2 as well.
        {
            let mut l2 = app.world_mut().get_mut::<PlayerLife>(p2).unwrap();
            l2.dead = true;
            l2.timer = 0.05;
        }
        for _ in 0..4 {
            app.update();
        }
        assert!(
            app.world().resource::<MissionFail>().active,
            "Once both P1 and P2 are dead with 0 lives, MissionFail must activate"
        );
    }

    #[test]
    fn p2_activates_checkpoint_and_updates_squad_spawn() {
        use crate::doodads::{Checkpoint, update_checkpoints};
        use crate::player::parachute::Parachute;
        use std::time::Duration;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| time.advance_by(Duration::from_millis(16)),
                update_checkpoints,
            )
                .chain(),
        );

        let p1 = app
            .world_mut()
            .spawn((
                PlayerSlot::P1,
                Player::standing(Vec2::new(40.0, 64.0)),
                PlayerLife::default(),
                Parachute::default(),
                Transform::from_xyz(40.0, 64.0 + SPRITE_OFFSET_Y, 0.0),
            ))
            .id();
        app.world_mut().spawn((
            PlayerSlot::P2,
            Player::standing(Vec2::new(200.0, 64.0)),
            PlayerLife::default(),
            Parachute::default(),
            Transform::from_xyz(200.0, 64.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        let cp = app
            .world_mut()
            .spawn(Checkpoint {
                cell: Vec2::new(200.0, 64.0),
                is_final: false,
                is_super: false,
                drop: None,
                activated: false,
                rise: 0.0,
                anim_time: 0.0,
                flag: Entity::PLACEHOLDER,
            })
            .id();

        app.update();

        assert!(
            app.world().get::<Checkpoint>(cp).unwrap().activated,
            "P2 walking onto a checkpoint must activate it"
        );
        assert_eq!(
            app.world().get::<Player>(p1).unwrap().spawn,
            Vec2::new(208.0, 80.0),
            "Activating a checkpoint updates P1's respawn point as well"
        );
    }

    #[test]
    fn enemy_bullet_kills_only_the_struck_coop_player() {
        use crate::doodads::{EnemyBullet, update_enemy_bullets};
        use crate::player::{EnemyExplosion, parachute::Parachute};
        use crate::terrain::TerrainGrid;
        use std::time::Duration;

        let root = local_assets_dir();
        if !root.join("levels/level1a.full").exists() {
            return;
        }
        let level = crate::level::load_mission_level(&root, 0);
        let grid = TerrainGrid::from_level(&level);
        let p1_feet = Vec2::new(
            level.spawn_tile.0 as f32 * TILE,
            level.spawn_tile.1 as f32 * TILE,
        );
        let p2_feet = p1_feet + Vec2::new(48.0, 0.0);
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.add_message::<EnemyExplosion>();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| time.advance_by(Duration::from_millis(16)),
                update_enemy_bullets,
            )
                .chain(),
        );

        let p1 = app
            .world_mut()
            .spawn((
                PlayerSlot::P1,
                Player::standing(p1_feet),
                PlayerLife::default(),
                Parachute::default(),
                Transform::from_xyz(p1_feet.x, p1_feet.y + SPRITE_OFFSET_Y, 0.0),
            ))
            .id();
        let p2 = app
            .world_mut()
            .spawn((
                PlayerSlot::P2,
                Player::standing(p2_feet),
                PlayerLife::default(),
                Parachute::default(),
                Transform::from_xyz(p2_feet.x, p2_feet.y + SPRITE_OFFSET_Y, 0.0),
            ))
            .id();
        app.world_mut().spawn((
            EnemyBullet {
                vel: Vec2::new(-200.0, 0.0),
                life: 1.0,
            },
            Transform::from_xyz(p2_feet.x + 2.0, p2_feet.y + 8.0, 0.0),
        ));

        app.update();

        assert!(
            !app.world().get::<PlayerLife>(p1).unwrap().dead,
            "P1 standing away from the bullet stays alive"
        );
        assert!(
            app.world().get::<PlayerLife>(p2).unwrap().dead,
            "P2 struck by the enemy bullet dies"
        );
    }

    #[test]
    fn coop_buffs_isolate_per_player_flex_and_special_modes() {
        use crate::ammo_box::SupplyDrop;
        use crate::player::flex::FlexPower;
        use crate::player::{ActiveSpecialBuffs, CoopBuffs};

        let mut p1 = ActiveSpecialBuffs::default();
        let mut coop = CoopBuffs::default();

        p1.flex.power = Some(FlexPower::GoldenLight);
        p1.metal_timer = 4.0;

        {
            let p2 = CoopBuffs::get_mut(1, &mut p1, Some(&mut coop));
            p2.flex.power = Some(FlexPower::AirJump);
            p2.flex.air_jumps_left = 1;
            p2.pocketed_specials.push(SupplyDrop::MechDrop);
        }

        // Swap slot 1 into primary slot and verify isolation, then swap back.
        CoopBuffs::swap_with(1, &mut p1, &mut coop);
        assert_eq!(p1.flex.power, Some(FlexPower::AirJump));
        assert_eq!(p1.metal_timer, 0.0);
        assert_eq!(p1.pocketed_specials, vec![SupplyDrop::MechDrop]);
        CoopBuffs::swap_with(1, &mut p1, &mut coop);

        assert_eq!(p1.flex.power, Some(FlexPower::GoldenLight));
        assert_eq!(p1.metal_timer, 4.0);
        assert!(p1.pocketed_specials.is_empty());
        assert_eq!(
            CoopBuffs::get(1, &p1, Some(&coop)).flex.power,
            Some(FlexPower::AirJump)
        );
        assert_eq!(
            CoopBuffs::get(1, &p1, Some(&coop)).pocketed_specials,
            vec![SupplyDrop::MechDrop]
        );

        coop.clear_slot(1);
        assert_eq!(CoopBuffs::get(1, &p1, Some(&coop)).flex.power, None);
        assert!(
            CoopBuffs::get(1, &p1, Some(&coop))
                .pocketed_specials
                .is_empty()
        );
    }

    #[test]
    fn coop_high_five_connects_facing_flexing_teammates_with_slowmo_and_boost() {
        use crate::input::PlayerInput;
        use crate::player::{ActiveSpecialBuffs, CoopBuffs, TimeSlow};

        let mut app = App::new();
        app.insert_resource(ActiveSpecialBuffs::default());
        app.insert_resource(CoopBuffs::default());
        app.insert_resource(TimeSlow::default());
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.add_systems(Update, check_coop_high_five);

        // Two teammates facing each other 16 px apart (hands touch at midpoint).
        let mut p1 = Player::standing(Vec2::new(100.0, 40.0));
        p1.facing = 1.0;
        let mut p2 = Player::standing(Vec2::new(116.0, 40.0));
        p2.facing = -1.0;

        app.world_mut().spawn((
            PlayerSlot::P1,
            p1,
            PlayerLife::default(),
            Transform::from_xyz(100.0, 40.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.world_mut().spawn((
            PlayerSlot::P2,
            p2,
            PlayerLife::default(),
            Transform::from_xyz(116.0, 40.0 + SPRITE_OFFSET_Y, 0.0),
        ));

        // Start flexing on both players (`flex_just_pressed`).
        let flex_input = PlayerInput {
            flex_just_pressed: true,
            ..default()
        };
        let p_dummy = Player::standing(Vec2::ZERO);
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .flex
            .step_for_test(&p_dummy, &flex_input, 0.016);
        app.world_mut().resource_mut::<CoopBuffs>().slots[0]
            .flex
            .step_for_test(&p_dummy, &flex_input, 0.016);

        app.update();

        assert!(
            (app.world()
                .resource::<ActiveSpecialBuffs>()
                .high_five_boost_time
                - HIGH_FIVE_BOOST_DURATION)
                .abs()
                < 1e-4,
            "P1 must receive 3.7s High-Five boost"
        );
        assert!(
            (app.world().resource::<CoopBuffs>().slots[0].high_five_boost_time
                - HIGH_FIVE_BOOST_DURATION)
                .abs()
                < 1e-4,
            "P2 must receive 3.7s High-Five boost"
        );
        assert!(
            (app.world().resource::<TimeSlow>().timer - HIGH_FIVE_BOOST_DURATION).abs() < 1e-4,
            "High-Five must trigger 3.7s global slow-mo"
        );
        let sfx: Vec<Sfx> = app
            .world_mut()
            .resource_mut::<Messages<Sfx>>()
            .drain()
            .collect();
        assert!(sfx.contains(&Sfx::BassDrop), "High-Five must play BassDrop");
    }

    #[test]
    fn broheart_and_time_bro_boost_all_coop_slots() {
        use crate::player::{ActiveSpecialBuffs, CoopBuffs};

        let mut p1 = ActiveSpecialBuffs::default();
        let mut coop = CoopBuffs::default();

        CoopBuffs::boost_all_high_five(&mut p1, Some(&mut coop), 5.0);
        assert_eq!(p1.high_five_boost_time, 5.0);
        for s in &coop.slots {
            assert_eq!(s.high_five_boost_time, 5.0);
        }

        CoopBuffs::boost_all_time_bro(&mut p1, Some(&mut coop), 2.3);
        assert_eq!(p1.time_bro.boost_time, 2.3);
        for s in &coop.slots {
            assert_eq!(s.time_bro.boost_time, 2.3);
        }
    }

    #[test]
    fn broniversal_revive_blast_revives_dead_coop_teammate() {
        use std::time::Duration;

        use crate::assets::bro_defs;
        use crate::player::bros::broniversal::{ReviveBlast, update_revived_allies};
        use crate::player::{ActiveBroDef, ActiveSpecialBuffs, CoopBuffs};
        use crate::terrain::TerrainGrid;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(TerrainGrid::from_level(&LevelData::default()));
        app.insert_resource(ActiveBroDef(*bro_defs::by_id(20).unwrap()));
        app.insert_resource(ActiveSpecialBuffs::default());
        app.insert_resource(CoopBuffs::default());
        app.insert_resource(CoopRoster::with_players(2, 1));
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| time.advance_by(Duration::from_millis(16)),
                update_revived_allies,
            )
                .chain(),
        );

        let p1_feet = Vec2::new(100.0, 40.0);
        let p2_feet = Vec2::new(112.0, 40.0);
        app.world_mut().spawn((
            PlayerSlot::P1,
            Player::standing(p1_feet),
            PlayerLife::default(),
            Visibility::Inherited,
            Transform::from_xyz(p1_feet.x, p1_feet.y + SPRITE_OFFSET_Y, 0.0),
        ));
        let p2 = app
            .world_mut()
            .spawn((
                PlayerSlot::P2,
                Player::standing(p2_feet),
                PlayerLife {
                    dead: true,
                    timer: 1.5,
                    invuln: 0.0,
                    hit_applied: true,
                },
                Visibility::Hidden,
                Transform::from_xyz(p2_feet.x, p2_feet.y + SPRITE_OFFSET_Y, 0.0),
            ))
            .id();
        app.world_mut().resource_mut::<CoopRoster>().record_death(1);
        app.world_mut().spawn((
            ReviveBlast {
                origin: p1_feet + Vec2::new(0.0, 8.0),
                range: 20.0,
                life: 0.36,
                tick: 0.0,
                life_start: 0.36,
                pause: 0.0,
                revive_count: 0,
                initial_try_done: false,
            },
            Sprite::default(),
            Transform::from_xyz(p1_feet.x, p1_feet.y + 8.0, 0.0),
        ));

        app.update();

        let p2_life = app.world().get::<PlayerLife>(p2).unwrap();
        assert!(!p2_life.dead, "ReviveBlast must revive dead P2 inside ring");
        assert!(
            p2_life.invuln >= 1.0,
            "Revived P2 gets brief invulnerability"
        );
        assert!(
            app.world().resource::<CoopRoster>().is_alive(1),
            "CoopRoster must mark revived P2 alive again"
        );
    }
}
