//! Unified player input handling (keyboard + Bevy gamepad).
//!
//! Matches original Broforce P1 defaults (Arrow keys + Z fire + C/Space jump)
//! while also accepting modern WASD + J/Mouse fire + W/Space jump, plus
//! standard gamepad sticks/D-pad/face buttons and `R` respawn.

use bevy::prelude::*;

/// Aggregated per-frame player input state read by gameplay systems.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct PlayerInput {
    /// Horizontal movement intent: `-1.0` (left), `0.0` (neutral), `+1.0` (right).
    pub move_x: f32,
    /// Vertical intent (ladders, ducking): `-1.0` (down), `0.0` (neutral), `+1.0` (up).
    pub move_y: f32,
    /// Jump button pressed this frame (includes Up/W convenience ground jump).
    pub jump_just_pressed: bool,
    /// Explicit jump key pressed this frame (`Space`/`C`/`K`/Gamepad South,
    /// excluding `Up`/`W` so climb-up never conflicts with ladder/wall jump).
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
    mut out: ResMut<PlayerInput>,
    mut auto_state: Local<AutoInputState>,
) {
    *out = sample_input(&keys, &mouse, gamepads.iter());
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
    if std::env::var_os("BF_AUTO_MELEE").is_some() && !auto_state.melee_done {
        auto_state.melee_elapsed += dt;
        if auto_state.melee_elapsed >= 1.05 {
            auto_state.melee_done = true;
            out.melee_just_pressed = true;
            out.melee_held = true;
        }
    }
}

/// Pure input sampling helper (kept decoupled from Bevy `Res` for unit tests).
pub fn sample_input<'a>(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    gamepads: impl IntoIterator<Item = &'a Gamepad>,
) -> PlayerInput {
    let mut left = keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyA);
    let mut right = keys.pressed(KeyCode::ArrowRight) || keys.pressed(KeyCode::KeyD);
    let mut up = keys.pressed(KeyCode::ArrowUp) || keys.pressed(KeyCode::KeyW);
    let mut down = keys.pressed(KeyCode::ArrowDown) || keys.pressed(KeyCode::KeyS);

    let mut jump_button_just_pressed = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::KeyC)
        || keys.just_pressed(KeyCode::KeyK);
    let mut jump_just_pressed = jump_button_just_pressed
        || keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::KeyW);
    let mut jump_held = keys.pressed(KeyCode::Space)
        || keys.pressed(KeyCode::ArrowUp)
        || keys.pressed(KeyCode::KeyW)
        || keys.pressed(KeyCode::KeyC)
        || keys.pressed(KeyCode::KeyK);

    let mut fire_held = keys.pressed(KeyCode::KeyZ)
        || keys.pressed(KeyCode::KeyJ)
        || mouse.pressed(MouseButton::Left);
    let mut fire_just_pressed = keys.just_pressed(KeyCode::KeyZ)
        || keys.just_pressed(KeyCode::KeyJ)
        || mouse.just_pressed(MouseButton::Left);

    let mut respawn_just_pressed = keys.just_pressed(KeyCode::KeyR);
    let cycle_bro_just_pressed = keys.just_pressed(KeyCode::Tab);
    let mut special_just_pressed =
        keys.just_pressed(KeyCode::KeyX) || keys.just_pressed(KeyCode::KeyL);
    let mut special_held = keys.pressed(KeyCode::KeyX) || keys.pressed(KeyCode::KeyL);
    let mut melee_just_pressed = keys.just_pressed(KeyCode::KeyV)
        || keys.just_pressed(KeyCode::KeyF)
        || keys.just_pressed(KeyCode::KeyU)
        || mouse.just_pressed(MouseButton::Right);
    let mut melee_held = keys.pressed(KeyCode::KeyV)
        || keys.pressed(KeyCode::KeyF)
        || keys.pressed(KeyCode::KeyU)
        || mouse.pressed(MouseButton::Right);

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
}
