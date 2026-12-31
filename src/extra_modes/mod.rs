//! Extra non-campaign game modes ported from original Broforce (`Assembly-CSharp.dll`):
//! - **Explosion Run** (`ExplodingWorld.cs` + `SortOfFollow.cs` forced horizontal scroll).
//! - **Suicide Horde** (`GameMode.SuicideHorde`, escalating suicide-bomber survival waves).
//! - **Film Mode** (`MainMenu.FilmMode`, cinematic free-cam, zoom, slow-mo, letterbox, HUD toggle).

pub mod explosion_run;
pub mod film;
pub mod suicide_horde;
pub mod ui;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

pub use explosion_run::update_explosion_run;
pub use film::update_film_mode;
pub use suicide_horde::update_suicide_horde;
pub use ui::{update_extra_mode_hud, update_extra_modes_menu};

use crate::level::{RACE_COURSES, VERSUS_ARENAS};

/// Active non-campaign extra mode (`GameMode.ExplosionRun` / `GameMode.SuicideHorde`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExtraModeKind {
    #[default]
    Off,
    ExplosionRun,
    SuicideHorde,
}

/// Runtime state for Explosion Run, Suicide Horde, and the `GameScreen::ExtraModes` menu.
#[derive(Resource, Debug, Clone)]
pub struct ExtraModeState {
    pub kind: ExtraModeKind,
    pub course_index: usize,
    // --- Explosion Run (`ExplodingWorld.cs`) ---
    pub explosion_counter: f32,
    pub explosion_index: usize,
    pub blast_count: usize,
    pub forced_cam_x: f32,
    pub forced_cam_init: bool,
    pub wins_in_a_row: u32,
    pub total_attempts: u32,
    pub total_fails: u32,
    // --- Suicide Horde (`GameMode.SuicideHorde`) ---
    pub wave: u32,
    pub wave_to_spawn: u32,
    pub spawn_timer: f32,
    pub between_waves_timer: f32,
    pub horde_kills: u32,
    pub horde_time: f32,
    pub best_wave: u32,
    pub horde_over: bool,
    pub horde_over_timer: f32,
    pub prev_alive_mooks: usize,
    // --- Shared RNG & Extra Modes menu ---
    pub rng: u32,
    pub menu_selected: usize,
    pub menu_anim_time: f32,
    pub explosion_pick: usize,
    pub horde_pick: usize,
}

impl Default for ExtraModeState {
    fn default() -> Self {
        Self {
            kind: ExtraModeKind::Off,
            course_index: 0,
            explosion_counter: -explosion_run::EXPLOSION_START_DELAY,
            explosion_index: 0,
            blast_count: 0,
            forced_cam_x: 0.0,
            forced_cam_init: false,
            wins_in_a_row: 0,
            total_attempts: 0,
            total_fails: 0,
            wave: 0,
            wave_to_spawn: 0,
            spawn_timer: 0.0,
            between_waves_timer: 1.5,
            horde_kills: 0,
            horde_time: 0.0,
            best_wave: 0,
            horde_over: false,
            horde_over_timer: 0.0,
            prev_alive_mooks: 0,
            rng: 0xB40F_04CE,
            menu_selected: 0,
            menu_anim_time: 0.0,
            explosion_pick: 0,
            horde_pick: 0,
        }
    }
}

impl ExtraModeState {
    pub fn is_active(&self) -> bool {
        self.kind != ExtraModeKind::Off
    }

    pub fn is_explosion_run(&self) -> bool {
        self.kind == ExtraModeKind::ExplosionRun
    }

    pub fn is_suicide_horde(&self) -> bool {
        self.kind == ExtraModeKind::SuicideHorde
    }

    pub fn stop(&mut self) {
        self.kind = ExtraModeKind::Off;
        self.reset_level_runtime();
    }

    pub fn start_explosion_run(&mut self, course: usize) {
        self.kind = ExtraModeKind::ExplosionRun;
        self.course_index = course % RACE_COURSES.len().max(1);
        self.wins_in_a_row = 0;
        self.total_attempts = 0;
        self.total_fails = 0;
        self.reset_level_runtime();
    }

    pub fn start_suicide_horde(&mut self, arena: usize) {
        self.kind = ExtraModeKind::SuicideHorde;
        self.course_index = arena % VERSUS_ARENAS.len().max(1);
        self.reset_level_runtime();
    }

    /// Resets per-run counters when restarting or advancing to the next course/arena.
    pub fn reset_level_runtime(&mut self) {
        self.explosion_counter = -explosion_run::EXPLOSION_START_DELAY;
        self.explosion_index = 0;
        self.blast_count = 0;
        self.forced_cam_x = 0.0;
        self.forced_cam_init = false;
        self.wave = 0;
        self.wave_to_spawn = 0;
        self.spawn_timer = 0.0;
        self.between_waves_timer = 1.6;
        self.horde_kills = 0;
        self.horde_time = 0.0;
        self.horde_over = false;
        self.horde_over_timer = 0.0;
        self.prev_alive_mooks = 0;
    }

    /// Adaptive fail ratio `GameModeController.GetExplosionRunFailM` (`0.0..=1.0`).
    pub fn explosion_run_fail_m(&self) -> f32 {
        if self.total_attempts == 0 {
            0.0
        } else {
            (self.total_fails as f32 / self.total_attempts as f32).clamp(0.0, 1.0)
        }
    }

    pub fn next_rand(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.rng >> 8) as f32) / ((1u32 << 24) as f32)
    }
}

/// Cinematic Film Mode state (`MainMenu.FilmMode` / `F9` toggle).
#[derive(Resource, Debug, Clone)]
pub struct FilmModeState {
    pub active: bool,
    pub free_cam: bool,
    /// Orthographic zoom multiplier (`1.0` = default, `< 1.0` = zoom in, `> 1.0` = wide).
    pub zoom: f32,
    /// `0` = freeze (`0.0x`), `1` = `0.25x`, `2` = `0.5x`, `3` = `1.0x`.
    pub speed_index: u8,
    pub show_letterbox: bool,
    pub hide_hud: bool,
    pub hint_timer: f32,
    pub cam_vel: Vec2,
    pub free_cam_pos: Option<Vec2>,
    pub prev_base_scale: Option<f32>,
}

impl Default for FilmModeState {
    fn default() -> Self {
        Self {
            active: false,
            free_cam: false,
            zoom: 1.0,
            speed_index: 3,
            show_letterbox: true,
            hide_hud: true,
            hint_timer: 0.0,
            cam_vel: Vec2::ZERO,
            free_cam_pos: None,
            prev_base_scale: None,
        }
    }
}

impl FilmModeState {
    pub fn enter(&mut self) {
        self.active = true;
        self.free_cam = false;
        self.zoom = 1.0;
        self.speed_index = 3;
        self.show_letterbox = true;
        self.hide_hud = true;
        self.hint_timer = 5.0;
        self.cam_vel = Vec2::ZERO;
        self.free_cam_pos = None;
    }

    pub fn exit(&mut self) {
        self.active = false;
        self.free_cam = false;
        self.zoom = 1.0;
        self.speed_index = 3;
        self.cam_vel = Vec2::ZERO;
        self.free_cam_pos = None;
    }

    pub fn speed_scale(&self) -> f32 {
        match self.speed_index {
            0 => 0.0,
            1 => 0.25,
            2 => 0.5,
            _ => 1.0,
        }
    }
}

/// Initializes [`ExtraModeState`] from `BF_EXPLOSION_RUN=<0..4>` or `BF_SUICIDE_HORDE=<0..14>`.
pub fn initial_extra_mode() -> ExtraModeState {
    let mut state = ExtraModeState::default();
    if let Ok(raw) = std::env::var("BF_EXPLOSION_RUN") {
        let idx = raw.trim().parse::<usize>().unwrap_or(0);
        state.start_explosion_run(idx);
    } else if let Ok(raw) = std::env::var("BF_SUICIDE_HORDE") {
        let idx = raw.trim().parse::<usize>().unwrap_or(0);
        state.start_suicide_horde(idx);
    }
    state
}

/// Initializes [`FilmModeState`] from `BF_FILM=1`.
pub fn initial_film_mode() -> FilmModeState {
    let mut film = FilmModeState::default();
    if std::env::var_os("BF_FILM").is_some() {
        film.enter();
    }
    film
}
