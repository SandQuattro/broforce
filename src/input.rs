//! Unified player input handling (keyboard + Bevy gamepad).
//!
//! Matches original Broforce P1 defaults (Arrow keys + Z fire + C/Space jump)
//! while also accepting modern WASD + J/Mouse fire + W/Space jump, plus
//! standard gamepad sticks/D-pad/face buttons and `R` respawn.

use bevy::prelude::*;
use platformer_core::input::{
    CoopInputs, GamepadSample, InputDevice, LocalInputSlots, MAX_LOCAL_PLAYERS, STICK_DEADZONE,
    axis_pair, sample_gamepad,
};

use crate::save::{ControlAction, GameSettings, KeyBindings};

/// Aggregated per-frame player input state read by gameplay systems.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct PlayerInput {
    /// Horizontal movement intent: `-1.0` (left), `0.0` (neutral), `+1.0` (right).
    pub move_x: f32,
    /// Vertical intent (ladders, ducking): `-1.0` (down), `0.0` (neutral), `+1.0` (up).
    pub move_y: f32,
    /// Jump button pressed this frame (includes Up/W, the default Jump keys of the original).
    pub jump_just_pressed: bool,
    /// Explicit jump key pressed this frame (`Space`/`C`/`K`/Gamepad South,
    /// excluding `Up`/`W` so climb-up never conflicts with a ladder jump).
    pub jump_button_just_pressed: bool,
    /// Jump button currently held (variable jump height & wall-climb hold).
    pub jump_held: bool,
    /// Primary fire held (auto-fire M60).
    pub fire_held: bool,
    /// Primary fire pressed this frame.
    pub fire_just_pressed: bool,
    /// Restart / respawn at level start (`R` or gamepad Select).
    pub respawn_just_pressed: bool,
    /// Cycle to the next playable bro (`Tab`) for roster debugging.
    pub cycle_bro_just_pressed: bool,
    /// Special attack pressed (`X`/`L`, gamepad East).
    pub special_just_pressed: bool,
    /// Special attack currently held (e.g., Brolander's Quickening channel).
    pub special_held: bool,
    /// Knife / custom melee attack pressed (`V`/`F`/`U`/RMB, gamepad North/R1).
    pub melee_just_pressed: bool,
    /// Melee attack currently held (e.g., Bro Dredd's continuous stun baton).
    pub melee_held: bool,
    /// Dash button held (Left Shift, gamepad L1): the bro sprints.
    pub dash_held: bool,
    /// Flex button (`G`, gamepad L2): the bro shows his muscles.
    pub flex_held: bool,
    pub flex_just_pressed: bool,
}

#[derive(Default)]
pub struct AutoInputState {
    fire_frames: u32,
    fire_elapsed: f32,
    fire_was_held: bool,
    special_elapsed: f32,
    special_done: bool,
    melee_elapsed: f32,
    melee_done: bool,
}

/// Merges keyboard, mouse, and connected gamepad state into [`PlayerInput`]
/// (slot 0) and [`CoopInputs<PlayerInput>`] (all 1–4 local player slots).
#[allow(clippy::too_many_arguments)]
pub fn read_player_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    gamepads: Query<(Entity, &Gamepad)>,
    settings: Option<Res<GameSettings>>,
    slots: Option<Res<LocalInputSlots>>,
    mut coop_out: Option<ResMut<CoopInputs<PlayerInput>>>,
    mut out: ResMut<PlayerInput>,
    mut auto_state: Local<AutoInputState>,
) {
    let bindings = settings.as_deref().map(|s| s.keys).unwrap_or_default();
    let active_slots = slots
        .as_deref()
        .cloned()
        .unwrap_or_else(LocalInputSlots::single_player);
    let mut per_slot = [PlayerInput::default(); MAX_LOCAL_PLAYERS];
    for (idx, slot_out) in per_slot.iter_mut().enumerate() {
        *slot_out = match active_slots.device_for(idx) {
            Some(InputDevice::KeyboardAndAnyGamepad) => sample_input_with_bindings(
                &keys,
                &mouse,
                gamepads.iter().map(|(_, pad)| pad),
                &bindings,
            ),
            Some(InputDevice::Keyboard(0)) => sample_p1_keyboard_only(&keys, &mouse, &bindings),
            Some(InputDevice::Keyboard(1)) => sample_p2_keyboard(&keys),
            Some(InputDevice::Keyboard(_)) => PlayerInput::default(),
            Some(InputDevice::Gamepad(entity)) => gamepads
                .get(entity)
                .map(|(_, pad)| sample_single_gamepad(pad))
                .unwrap_or_default(),
            None => PlayerInput::default(),
        };
    }

    let dt = time.delta_secs();
    let p1 = &mut per_slot[0];
    if let Ok(mode) = std::env::var("BF_AUTO_FIRE") {
        if mode == "tap" {
            auto_state.fire_elapsed += dt;
            let held =
                auto_state.fire_elapsed >= 1.5 && ((auto_state.fire_elapsed - 1.5) % 0.60) < 0.25;
            if held {
                p1.fire_held = true;
                if !auto_state.fire_was_held {
                    p1.fire_just_pressed = true;
                }
            }
            auto_state.fire_was_held = held;
        } else {
            auto_state.fire_frames += 1;
            p1.fire_held = true;
            if auto_state.fire_frames == 1 {
                p1.fire_just_pressed = true;
            }
        }
    }
    if std::env::var_os("BF_AUTO_SPECIAL").is_some() && !auto_state.special_done {
        auto_state.special_elapsed += dt;
        if auto_state.special_elapsed >= 1.05 {
            auto_state.special_done = true;
            p1.special_just_pressed = true;
            p1.special_held = true;
        }
    }
    if let Ok(mode) = std::env::var("BF_AUTO_MELEE") {
        p1.melee_held |= auto_state.melee_done && mode == "hold";
        auto_state.melee_elapsed += dt;
        // A number is the time of the press.
        if !auto_state.melee_done && auto_state.melee_elapsed >= mode.parse().unwrap_or(1.05) {
            auto_state.melee_done = true;
            p1.melee_just_pressed = true;
            p1.melee_held = true;
        }
    }

    *out = per_slot[0];
    if let Some(coop) = coop_out.as_deref_mut() {
        coop.slots = per_slot;
    }
}

/// Strict P1 keyboard + mouse sampler used during split-keyboard co-op so
/// P2's `WASD` / `T` / `Y` / `U` / `I` keys never trigger P1 actions.
pub fn sample_p1_keyboard_only(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    bindings: &KeyBindings,
) -> PlayerInput {
    let left = keys.pressed(bindings.left);
    let right = keys.pressed(bindings.right);
    let up = keys.pressed(bindings.up);
    let down = keys.pressed(bindings.down);
    let up_just_pressed = keys.just_pressed(bindings.up);
    let jump_button_just_pressed = keys.just_pressed(bindings.jump)
        || (bindings.is_default(ControlAction::Jump)
            && !bindings.is_primary_bound(KeyCode::KeyC)
            && keys.just_pressed(KeyCode::KeyC));
    let jump_just_pressed = jump_button_just_pressed || up_just_pressed;
    let jump_held = keys.pressed(bindings.jump)
        || up
        || (bindings.is_default(ControlAction::Jump)
            && !bindings.is_primary_bound(KeyCode::KeyC)
            && keys.pressed(KeyCode::KeyC));
    let fire_held = keys.pressed(bindings.fire) || mouse.pressed(MouseButton::Left);
    let fire_just_pressed =
        keys.just_pressed(bindings.fire) || mouse.just_pressed(MouseButton::Left);
    let melee_held = keys.pressed(bindings.melee) || mouse.pressed(MouseButton::Right);
    let melee_just_pressed =
        keys.just_pressed(bindings.melee) || mouse.just_pressed(MouseButton::Right);
    let dash_held =
        keys.pressed(KeyCode::ShiftLeft) && !bindings.is_primary_bound(KeyCode::ShiftLeft);
    let flex_free = !bindings.is_primary_bound(KeyCode::KeyG);
    PlayerInput {
        move_x: axis_pair(left, right),
        move_y: axis_pair(down, up),
        jump_just_pressed,
        jump_button_just_pressed,
        jump_held,
        fire_held,
        fire_just_pressed,
        respawn_just_pressed: keys.just_pressed(bindings.respawn),
        cycle_bro_just_pressed: keys.just_pressed(KeyCode::Tab),
        special_just_pressed: keys.just_pressed(bindings.special),
        special_held: keys.pressed(bindings.special),
        melee_just_pressed,
        melee_held,
        dash_held,
        flex_held: flex_free && keys.pressed(KeyCode::KeyG),
        flex_just_pressed: flex_free && keys.just_pressed(KeyCode::KeyG),
    }
}

/// Original Broforce P2 split-keyboard layout (`PlayerOptions.ResetToDefault`):
/// `WASD` move, `W`/`E` jump, `T` fire, `Y` special, `U` melee, `I` flex, `RShift` sprint.
pub fn sample_p2_keyboard(keys: &ButtonInput<KeyCode>) -> PlayerInput {
    let left = keys.pressed(KeyCode::KeyA);
    let right = keys.pressed(KeyCode::KeyD);
    let up = keys.pressed(KeyCode::KeyW);
    let down = keys.pressed(KeyCode::KeyS);
    let jump_button_just_pressed = keys.just_pressed(KeyCode::KeyE);
    let jump_just_pressed = jump_button_just_pressed || keys.just_pressed(KeyCode::KeyW);
    let jump_held = up || keys.pressed(KeyCode::KeyE);
    PlayerInput {
        move_x: axis_pair(left, right),
        move_y: axis_pair(down, up),
        jump_just_pressed,
        jump_button_just_pressed,
        jump_held,
        fire_held: keys.pressed(KeyCode::KeyT),
        fire_just_pressed: keys.just_pressed(KeyCode::KeyT),
        respawn_just_pressed: false,
        cycle_bro_just_pressed: false,
        special_just_pressed: keys.just_pressed(KeyCode::KeyY),
        special_held: keys.pressed(KeyCode::KeyY),
        melee_just_pressed: keys.just_pressed(KeyCode::KeyU),
        melee_held: keys.pressed(KeyCode::KeyU),
        dash_held: keys.pressed(KeyCode::ShiftRight),
        flex_held: keys.pressed(KeyCode::KeyI),
        flex_just_pressed: keys.just_pressed(KeyCode::KeyI),
    }
}

/// Samples a single dedicated gamepad for one co-op slot.
pub fn sample_single_gamepad(pad: &Gamepad) -> PlayerInput {
    let sample = sample_gamepad(pad, STICK_DEADZONE);
    PlayerInput {
        move_x: axis_pair(sample.left, sample.right),
        move_y: axis_pair(sample.down, sample.up),
        jump_just_pressed: sample.south.just_pressed,
        jump_button_just_pressed: sample.south.just_pressed,
        jump_held: sample.south.held,
        fire_held: sample.west.held || sample.r2.held,
        fire_just_pressed: sample.west.just_pressed || sample.r2.just_pressed,
        respawn_just_pressed: sample.select.just_pressed,
        cycle_bro_just_pressed: false,
        special_just_pressed: sample.east.just_pressed,
        special_held: sample.east.held,
        melee_just_pressed: sample.north.just_pressed || sample.r1.just_pressed,
        melee_held: sample.north.held || sample.r1.held,
        dash_held: sample.l1.held,
        flex_held: sample.l2.held,
        flex_just_pressed: sample.l2.just_pressed,
    }
}

/// Pure input sampling helper using default key bindings.
#[cfg(test)]
pub fn sample_input<'a>(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    gamepads: impl IntoIterator<Item = &'a Gamepad>,
) -> PlayerInput {
    sample_input_with_bindings(keys, mouse, gamepads, &KeyBindings::default())
}

/// Pure input sampling helper honoring custom [`KeyBindings`] while preserving
/// convenient secondary keys (WASD / J / K / L / F / U) whenever that action
/// remains at its default primary binding and no other action claimed the key.
pub fn sample_input_with_bindings<'a>(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    gamepads: impl IntoIterator<Item = &'a Gamepad>,
    bindings: &KeyBindings,
) -> PlayerInput {
    let alt_pressed = |action: ControlAction, alts: &[KeyCode]| -> bool {
        bindings.is_default(action)
            && alts
                .iter()
                .any(|&k| !bindings.is_primary_bound(k) && keys.pressed(k))
    };
    let alt_just_pressed = |action: ControlAction, alts: &[KeyCode]| -> bool {
        bindings.is_default(action)
            && alts
                .iter()
                .any(|&k| !bindings.is_primary_bound(k) && keys.just_pressed(k))
    };

    let mut left =
        keys.pressed(bindings.left) || alt_pressed(ControlAction::Left, &[KeyCode::KeyA]);
    let mut right =
        keys.pressed(bindings.right) || alt_pressed(ControlAction::Right, &[KeyCode::KeyD]);
    let mut up = keys.pressed(bindings.up) || alt_pressed(ControlAction::Up, &[KeyCode::KeyW]);
    let mut down =
        keys.pressed(bindings.down) || alt_pressed(ControlAction::Down, &[KeyCode::KeyS]);

    let up_just_pressed =
        keys.just_pressed(bindings.up) || alt_just_pressed(ControlAction::Up, &[KeyCode::KeyW]);
    let mut jump_button_just_pressed = keys.just_pressed(bindings.jump)
        || alt_just_pressed(ControlAction::Jump, &[KeyCode::KeyC, KeyCode::KeyK]);
    let mut jump_just_pressed = jump_button_just_pressed || up_just_pressed;
    let mut jump_held = keys.pressed(bindings.jump)
        || up
        || alt_pressed(ControlAction::Jump, &[KeyCode::KeyC, KeyCode::KeyK]);

    let mut fire_held = keys.pressed(bindings.fire)
        || alt_pressed(ControlAction::Fire, &[KeyCode::KeyJ])
        || mouse.pressed(MouseButton::Left);
    let mut fire_just_pressed = keys.just_pressed(bindings.fire)
        || alt_just_pressed(ControlAction::Fire, &[KeyCode::KeyJ])
        || mouse.just_pressed(MouseButton::Left);

    let mut respawn_just_pressed = keys.just_pressed(bindings.respawn);
    let cycle_bro_just_pressed = keys.just_pressed(KeyCode::Tab);
    let mut special_just_pressed = keys.just_pressed(bindings.special)
        || alt_just_pressed(ControlAction::Special, &[KeyCode::KeyL]);
    let mut special_held =
        keys.pressed(bindings.special) || alt_pressed(ControlAction::Special, &[KeyCode::KeyL]);
    let mut melee_just_pressed = keys.just_pressed(bindings.melee)
        || alt_just_pressed(ControlAction::Melee, &[KeyCode::KeyF, KeyCode::KeyU])
        || mouse.just_pressed(MouseButton::Right);
    let mut melee_held = keys.pressed(bindings.melee)
        || alt_pressed(ControlAction::Melee, &[KeyCode::KeyF, KeyCode::KeyU])
        || mouse.pressed(MouseButton::Right);
    let mut dash_held =
        keys.pressed(KeyCode::ShiftLeft) && !bindings.is_primary_bound(KeyCode::ShiftLeft);

    let flex_free = !bindings.is_primary_bound(KeyCode::KeyG);
    let mut flex_held = flex_free && keys.pressed(KeyCode::KeyG);
    let mut flex_just_pressed = flex_free && keys.just_pressed(KeyCode::KeyG);

    let mut pads = GamepadSample::default();
    for pad in gamepads {
        pads.merge(sample_gamepad(pad, STICK_DEADZONE));
    }
    left |= pads.left;
    right |= pads.right;
    up |= pads.up;
    down |= pads.down;
    jump_just_pressed |= pads.south.just_pressed;
    jump_button_just_pressed |= pads.south.just_pressed;
    jump_held |= pads.south.held;
    fire_held |= pads.west.held || pads.r2.held;
    fire_just_pressed |= pads.west.just_pressed || pads.r2.just_pressed;
    respawn_just_pressed |= pads.select.just_pressed;
    special_just_pressed |= pads.east.just_pressed;
    special_held |= pads.east.held;
    melee_just_pressed |= pads.north.just_pressed || pads.r1.just_pressed;
    melee_held |= pads.north.held || pads.r1.held;
    dash_held |= pads.l1.held;
    flex_held |= pads.l2.held;
    flex_just_pressed |= pads.l2.just_pressed;

    let move_x = axis_pair(left, right);
    let move_y = axis_pair(down, up);

    PlayerInput {
        move_x,
        move_y,
        jump_just_pressed,
        jump_button_just_pressed,
        jump_held,
        fire_held,
        fire_just_pressed,
        respawn_just_pressed,
        cycle_bro_just_pressed,
        special_just_pressed,
        special_held,
        melee_just_pressed,
        melee_held,
        dash_held,
        flex_held,
        flex_just_pressed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposite_horizontal_keys_cancel_out() {
        let mut keys = ButtonInput::<KeyCode>::default();
        let mouse = ButtonInput::<MouseButton>::default();
        keys.press(KeyCode::ArrowLeft);
        keys.press(KeyCode::ArrowRight);
        let inp = sample_input(&keys, &mouse, std::iter::empty());
        assert_eq!(inp.move_x, 0.0);
    }

    #[test]
    fn supports_both_broforce_arrows_and_wasd_controls() {
        let mut keys = ButtonInput::<KeyCode>::default();
        let mouse = ButtonInput::<MouseButton>::default();
        keys.press(KeyCode::KeyD);
        keys.press(KeyCode::KeyJ);
        keys.press(KeyCode::Space);
        let inp = sample_input(&keys, &mouse, std::iter::empty());
        assert_eq!(inp.move_x, 1.0);
        assert!(inp.fire_held);
        assert!(inp.fire_just_pressed);
        assert!(inp.jump_held);
        assert!(inp.jump_just_pressed);

        keys.reset_all();
        keys.press(KeyCode::ArrowLeft);
        keys.press(KeyCode::KeyZ);
        keys.press(KeyCode::KeyR);
        let inp2 = sample_input(&keys, &mouse, std::iter::empty());
        assert_eq!(inp2.move_x, -1.0);
        assert!(inp2.fire_held);
        assert!(inp2.respawn_just_pressed);
    }

    #[test]
    fn custom_key_bindings_override_defaults_without_alt_conflicts() {
        let mut kb = KeyBindings::default();
        // Rebind FIRE to F (which is normally a MELEE alt key).
        kb.set(ControlAction::Fire, KeyCode::KeyF);
        let mut keys = ButtonInput::<KeyCode>::default();
        let mouse = ButtonInput::<MouseButton>::default();

        // Pressing F fires and must NOT trigger melee!
        keys.press(KeyCode::KeyF);
        let inp = sample_input_with_bindings(&keys, &mouse, std::iter::empty(), &kb);
        assert!(inp.fire_held);
        assert!(inp.fire_just_pressed);
        assert!(!inp.melee_held);
        assert!(!inp.melee_just_pressed);

        // Old default Z no longer fires once FIRE was customized.
        keys.reset_all();
        keys.press(KeyCode::KeyZ);
        let inp_old = sample_input_with_bindings(&keys, &mouse, std::iter::empty(), &kb);
        assert!(!inp_old.fire_held);
    }

    #[test]
    fn left_shift_and_the_left_bumper_hold_the_dash() {
        // `PlayerOptions.keyPlayer1Sprint` and the `Dash` action of the pad.
        let mouse = ButtonInput::<MouseButton>::default();
        let mut keys = ButtonInput::<KeyCode>::default();
        assert!(!sample_input(&keys, &mouse, std::iter::empty()).dash_held);
        keys.press(KeyCode::ShiftLeft);
        assert!(sample_input(&keys, &mouse, std::iter::empty()).dash_held);

        // A key that the player gave to another action no longer dashes.
        let mut kb = KeyBindings::default();
        kb.set(ControlAction::Jump, KeyCode::ShiftLeft);
        assert!(!sample_input_with_bindings(&keys, &mouse, std::iter::empty(), &kb).dash_held);

        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::LeftTrigger);
        keys.reset_all();
        assert!(sample_input(&keys, &mouse, [&pad]).dash_held);
    }

    #[test]
    fn g_and_the_left_trigger_flex() {
        let mouse = ButtonInput::<MouseButton>::default();
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyG);
        let input = sample_input(&keys, &mouse, std::iter::empty());
        assert!(input.flex_held && input.flex_just_pressed);
        keys.clear_just_pressed(KeyCode::KeyG);
        let input = sample_input(&keys, &mouse, std::iter::empty());
        assert!(input.flex_held && !input.flex_just_pressed);

        let mut kb = KeyBindings::default();
        kb.set(ControlAction::Jump, KeyCode::KeyG);
        assert!(!sample_input_with_bindings(&keys, &mouse, std::iter::empty(), &kb).flex_held);

        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::LeftTrigger2);
        keys.reset_all();
        assert!(sample_input(&keys, &mouse, [&pad]).flex_just_pressed);
    }

    #[test]
    fn split_keyboard_isolates_p1_and_p2_inputs() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(PlayerInput::default());
        app.insert_resource(CoopInputs::<PlayerInput>::default());
        let mut slots = LocalInputSlots::single_player();
        assert_eq!(slots.join_keyboard(1), Some(1));
        app.insert_resource(slots);
        app.add_systems(Update, read_player_input);

        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::ArrowLeft);
            keys.press(KeyCode::KeyZ);
            keys.press(KeyCode::KeyD);
            keys.press(KeyCode::KeyT);
        }
        app.update();

        let coop = app.world().resource::<CoopInputs<PlayerInput>>();
        assert_eq!(coop.get(0).move_x, -1.0, "P1 moves left on ArrowLeft only");
        assert!(coop.get(0).fire_held, "P1 fires on Z");
        assert_eq!(coop.get(1).move_x, 1.0, "P2 moves right on D");
        assert!(coop.get(1).fire_held, "P2 fires on T");
        assert_eq!(
            *app.world().resource::<PlayerInput>(),
            *coop.primary(),
            "legacy PlayerInput mirrors slot 0"
        );
    }
}
