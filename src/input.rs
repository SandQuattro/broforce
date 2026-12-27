//! Unified player input handling (keyboard + Bevy gamepad).
//!
//! Matches original Broforce P1 defaults (Arrow keys + Z fire + C/Space jump)
//! while also accepting modern WASD + J/Mouse fire + W/Space jump, plus
//! standard gamepad sticks/D-pad/face buttons and `R` respawn.

use bevy::prelude::*;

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

const STICK_DEADZONE: f32 = 0.28;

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

/// Merges keyboard, mouse, and connected gamepad state into [`PlayerInput`].
pub fn read_player_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    gamepads: Query<&Gamepad>,
    settings: Option<Res<GameSettings>>,
    mut out: ResMut<PlayerInput>,
    mut auto_state: Local<AutoInputState>,
) {
    let bindings = settings.as_deref().map(|s| s.keys).unwrap_or_default();
    *out = sample_input_with_bindings(&keys, &mouse, gamepads.iter(), &bindings);
    let dt = time.delta_secs();
    if let Ok(mode) = std::env::var("BF_AUTO_FIRE") {
        if mode == "tap" {
            auto_state.fire_elapsed += dt;
            let held =
                auto_state.fire_elapsed >= 1.5 && ((auto_state.fire_elapsed - 1.5) % 0.60) < 0.25;
            if held {
                out.fire_held = true;
                if !auto_state.fire_was_held {
                    out.fire_just_pressed = true;
                }
            }
            auto_state.fire_was_held = held;
        } else {
            auto_state.fire_frames += 1;
            out.fire_held = true;
            if auto_state.fire_frames == 1 {
                out.fire_just_pressed = true;
            }
        }
    }
    if std::env::var_os("BF_AUTO_SPECIAL").is_some() && !auto_state.special_done {
        auto_state.special_elapsed += dt;
        if auto_state.special_elapsed >= 1.05 {
            auto_state.special_done = true;
            out.special_just_pressed = true;
            out.special_held = true;
        }
    }
    if let Ok(mode) = std::env::var("BF_AUTO_MELEE") {
        out.melee_held |= auto_state.melee_done && mode == "hold";
        auto_state.melee_elapsed += dt;
        // A number is the time of the press.
        if !auto_state.melee_done && auto_state.melee_elapsed >= mode.parse().unwrap_or(1.05) {
            auto_state.melee_done = true;
            out.melee_just_pressed = true;
            out.melee_held = true;
        }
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

    for pad in gamepads {
        let sx = pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0);
        let sy = pad.get(GamepadAxis::LeftStickY).unwrap_or(0.0);
        if sx < -STICK_DEADZONE || pad.pressed(GamepadButton::DPadLeft) {
            left = true;
        }
        if sx > STICK_DEADZONE || pad.pressed(GamepadButton::DPadRight) {
            right = true;
        }
        if sy > STICK_DEADZONE || pad.pressed(GamepadButton::DPadUp) {
            up = true;
        }
        if sy < -STICK_DEADZONE || pad.pressed(GamepadButton::DPadDown) {
            down = true;
        }

        if pad.just_pressed(GamepadButton::South) {
            jump_just_pressed = true;
            jump_button_just_pressed = true;
        }
        if pad.pressed(GamepadButton::South) {
            jump_held = true;
        }
        if pad.pressed(GamepadButton::West) || pad.pressed(GamepadButton::RightTrigger2) {
            fire_held = true;
        }
        if pad.just_pressed(GamepadButton::West) || pad.just_pressed(GamepadButton::RightTrigger2) {
            fire_just_pressed = true;
        }
        if pad.just_pressed(GamepadButton::Select) {
            respawn_just_pressed = true;
        }
        if pad.just_pressed(GamepadButton::East) {
            special_just_pressed = true;
        }
        if pad.pressed(GamepadButton::East) {
            special_held = true;
        }
        if pad.just_pressed(GamepadButton::North) || pad.just_pressed(GamepadButton::RightTrigger) {
            melee_just_pressed = true;
        }
        if pad.pressed(GamepadButton::North) || pad.pressed(GamepadButton::RightTrigger) {
            melee_held = true;
        }
        if pad.pressed(GamepadButton::LeftTrigger) {
            dash_held = true;
        }
        flex_held |= pad.pressed(GamepadButton::LeftTrigger2);
        flex_just_pressed |= pad.just_pressed(GamepadButton::LeftTrigger2);
    }

    let move_x = match (left, right) {
        (true, false) => -1.0,
        (false, true) => 1.0,
        _ => 0.0,
    };
    let move_y = match (down, up) {
        (true, false) => -1.0,
        (false, true) => 1.0,
        _ => 0.0,
    };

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
}
