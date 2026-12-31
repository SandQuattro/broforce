use bevy::{
    prelude::*,
    window::{MonitorSelection, PrimaryWindow, WindowMode},
};

fn parse_fullscreen_flag(value: Option<&str>, screenshot_set: bool) -> WindowMode {
    if screenshot_set {
        return WindowMode::Windowed;
    }
    match value.map(str::trim) {
        Some(v)
            if v == "1"
                || v.eq_ignore_ascii_case("true")
                || v.eq_ignore_ascii_case("yes")
                || v.eq_ignore_ascii_case("on") =>
        {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        }
        _ => WindowMode::Windowed,
    }
}

pub(super) fn initial_window_mode() -> WindowMode {
    let val = std::env::var("BF_FULLSCREEN").ok();
    let screenshot_set = std::env::var_os("BF_SCREENSHOT").is_some();
    parse_fullscreen_flag(val.as_deref(), screenshot_set)
}

/// Toggle borderless fullscreen on `Alt+Enter`, `Cmd+F`, or `F11`.
pub(super) fn toggle_fullscreen(
    keys: Res<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let cmd = keys.any_pressed([KeyCode::SuperLeft, KeyCode::SuperRight]);
    let triggered = keys.just_pressed(KeyCode::F11)
        || (alt && keys.just_pressed(KeyCode::Enter))
        || (cmd && keys.just_pressed(KeyCode::KeyF));
    if !triggered {
        return;
    }
    if let Ok(mut window) = windows.single_mut() {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}

/// The original opens windowed and maximized: full screen width with a title bar.
pub(super) fn maximize_window(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    if let Ok(mut window) = windows.single_mut()
        && window.mode == WindowMode::Windowed
    {
        window.set_maximized(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_fullscreen_flag_respects_env_and_screenshot_override() {
        assert_eq!(parse_fullscreen_flag(None, false), WindowMode::Windowed);
        assert_eq!(
            parse_fullscreen_flag(Some("0"), false),
            WindowMode::Windowed
        );
        assert_eq!(
            parse_fullscreen_flag(Some("1"), false),
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        );
        assert_eq!(
            parse_fullscreen_flag(Some("true"), false),
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        );
        assert_eq!(parse_fullscreen_flag(Some("1"), true), WindowMode::Windowed);
    }

    #[test]
    fn toggle_fullscreen_responds_only_to_fullscreen_shortcuts() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>();
        app.add_systems(Update, toggle_fullscreen);
        let win = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();

        // Plain Enter and plain F must not toggle fullscreen.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::Windowed
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyF);
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::Windowed
        );

        // Alt+Enter toggles to BorderlessFullscreen.
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::AltLeft);
            keys.press(KeyCode::Enter);
        }
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        );

        // Cmd+F toggles back to Windowed.
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::SuperLeft);
            keys.press(KeyCode::KeyF);
        }
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::Windowed
        );

        // F11 toggles to BorderlessFullscreen.
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::F11);
        }
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        );
    }
}
