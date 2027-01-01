use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

use crate::player::{Explosion, PlayerLife, UnitBlast};

/// Debug hook: `BF_BLAST="x,y,r"` triggers one explosion on startup to
/// capture terrain-carving and background-wall visuals offscreen.
pub(super) fn debug_demo_blast(mut done: Local<bool>, mut booms: MessageWriter<Explosion>) {
    if *done {
        return;
    }
    *done = true;
    let Ok(spec) = std::env::var("BF_BLAST") else {
        return;
    };
    let parts: Vec<f32> = spec
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    if parts.len() == 3 {
        booms.write(Explosion {
            pos: Vec2::new(parts[0], parts[1]),
            radius: parts[2],
            damage: 25,
            units: UnitBlast::new(parts[2] * 1.2, parts[2], 200.0, 300.0),
            ..default()
        });
    }
}

/// Debug hook: `BF_KILL_AT=<sec>` kills the hero once after N seconds to test
/// the death/fail/restart flow offscreen.
pub(super) fn debug_kill_player(
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut done: Local<bool>,
    mut q: Query<&mut PlayerLife>,
) {
    if *done {
        return;
    }
    let Ok(at) = std::env::var("BF_KILL_AT")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .ok_or(())
    else {
        return;
    };
    *elapsed += time.delta_secs();
    if *elapsed < at {
        return;
    }
    *done = true;
    for mut life in &mut q {
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
}

/// Offscreen render target used when `BF_SCREENSHOT` is set: lets visual
/// parity checks work even while the macOS session screen is locked.
#[derive(Resource)]
pub(super) struct OffscreenShot {
    pub handle: Handle<Image>,
    pub path: String,
}

fn exit_after_screenshot(_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>) {
    exit.write(AppExit::Success);
}

pub(super) fn auto_screenshot(
    mut commands: Commands,
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut frames: Local<u32>,
    mut shot_taken: Local<bool>,
    offscreen: Option<Res<OffscreenShot>>,
) {
    if *shot_taken {
        return;
    }
    *frames += 1;
    *elapsed += time.delta_secs();
    let delay = std::env::var("BF_SHOT_DELAY")
        .ok()
        .and_then(|v| v.parse::<f32>().ok());
    if let Some(delay) = delay {
        if *elapsed < delay {
            return;
        }
    } else {
        let target = std::env::var("BF_SHOT_FRAME")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(30);
        if *frames != target {
            return;
        }
    }
    *shot_taken = true;
    if let Some(off) = offscreen {
        commands
            .spawn(Screenshot::image(off.handle.clone()))
            .observe(save_to_disk(off.path.clone()))
            .observe(exit_after_screenshot);
    } else if let Ok(path) = std::env::var("BF_SCREENSHOT") {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(exit_after_screenshot);
    }
}

/// Debug hook: `BF_BOOTSTRAP_SHOT=<png>` captures the active asset-setup or
/// download-progress UI frame from the primary window and exits.
pub(super) fn bootstrap_screenshot(
    mut commands: Commands,
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut shot_taken: Local<bool>,
) {
    if *shot_taken {
        return;
    }
    let Ok(path) = std::env::var("BF_BOOTSTRAP_SHOT") else {
        return;
    };
    let delay = std::env::var("BF_SHOT_DELAY")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .unwrap_or(2.0);
    *elapsed += time.delta_secs();
    if *elapsed < delay {
        return;
    }
    *shot_taken = true;
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(exit_after_screenshot);
}
