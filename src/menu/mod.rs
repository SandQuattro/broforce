//! Main Menu, Pause Menu (`Esc`), and Mission Statistics (`MissionStats`).
//!
//! - On a normal launch (`make run`), the game opens on [`GameScreen::MainMenu`]
//!   with the waving US flag backdrop (`flagUSSprite` + scrolling `flagShadows`),
//!   the official animated **BROFORCE** logo (`MenuLogoAnimation`), looping
//!   `music_menu.wav`, and keyboard/gamepad navigation (`PLAY CAMPAIGN` on the
//!   [`crate::world_map`], `MODE`, `VOLUME`, `CONTROLS`, `RESET PROGRESS`,
//!   `QUIT`).
//! - During gameplay, `Esc` (or Gamepad `Start`) opens [`GameScreen::Paused`]
//!   (`RESUME`, `VOLUME`, `CONTROLS`, `RESTART MISSION`, `RETURN TO MAP` in the
//!   missions from the map, `MAIN MENU`) freezing all simulation systems.
//! - Headless tests and offscreen capture runs (`BF_SCREENSHOT`, `BF_BRO`, etc.)
//!   default straight to [`GameScreen::Playing`] unless `BF_MENU=1` or `BF_PAUSE=1`.

pub(crate) mod join;
mod systems;
#[cfg(test)]
mod tests;
mod ui;

pub use join::{JoinLobbyState, update_join_screen};
pub use systems::update_menu_and_pause;

use std::path::Path;

use bevy::prelude::*;

use crate::assets::{read_rgba_file, rgba_to_image};
use crate::cutscene::CutsceneState;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;

const WORLD_W: f32 = 454.0;
const WORLD_H: f32 = 260.0;
const SHADOW_TILE_W: f32 = 512.0;
const MAIN_MENU_ITEMS: usize = 12;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameScreen {
    MainMenu,
    /// Online Multiplayer (LAN / Direct-IP UDP) host & browser screen.
    Online,
    /// Extra modes launcher (Explosion Run, Suicide Horde, Film Mode).
    ExtraModes,
    /// Custom Campaigns & ProcGen browser (`MainMenu.TransitionToCustomCampaign`).
    CustomCampaigns,
    /// Built-in visual Level Editor (`LevelEditorGUI.cs`).
    Editor,
    /// Local 1–4 player co-op / versus join lobby (`JoinScreen.cs`).
    Join,
    /// Local 2–4 player Versus bro selection (`HeroSelectController.cs`).
    HeroSelect,
    #[default]
    Playing,
    Paused,
    /// The helicopter on its way to a territory: [`crate::flight`].
    Flight,
    /// The globe with the territories.
    Map,
    /// Post-campaign scrolling credits: [`crate::credits`].
    Credits,
}

/// Returns the startup screen: `MainMenu` for normal interactive launches,
/// `Playing` when automation/capture env vars are set (unless `BF_MENU=1`/`BF_PAUSE=1`).
pub fn initial_game_screen() -> GameScreen {
    if std::env::var_os("BF_MAP").is_some() {
        return GameScreen::Map;
    }
    if std::env::var_os("BF_ONLINE").is_some()
        || std::env::var_os("BF_NET_JOIN").is_some()
        || crate::net::wasm_query_param("join").is_some()
        || crate::net::wasm_query_param("code").is_some()
        || crate::net::wasm_query_param("host").is_some()
        || crate::net::wasm_query_param("online").is_some()
    {
        return GameScreen::Online;
    }
    if std::env::var_os("BF_EXTRA_MODES").is_some() {
        return GameScreen::ExtraModes;
    }
    if std::env::var_os("BF_CUSTOM").is_some() {
        return GameScreen::CustomCampaigns;
    }
    if std::env::var_os("BF_EDITOR").is_some() {
        return GameScreen::Editor;
    }
    if std::env::var_os("BF_JOIN").is_some() {
        return GameScreen::Join;
    }
    if std::env::var_os("BF_HERO_SELECT").is_some() {
        return GameScreen::HeroSelect;
    }
    if std::env::var_os("BF_MENU").is_some() || std::env::var_os("BF_CONTROLS").is_some() {
        return GameScreen::MainMenu;
    }
    if std::env::var_os("BF_PAUSE").is_some() {
        return GameScreen::Paused;
    }
    let automated = [
        "BF_SCREENSHOT",
        "BF_BRO",
        "BF_LEVEL",
        "BF_ARCADE",
        "BF_BOSS_RUSH",
        "BF_VERSUS",
        "BF_RACE",
        "BF_EXPLOSION_RUN",
        "BF_SUICIDE_HORDE",
        "BF_FILM",
        "BF_PROCGEN",
        "BF_NET_HOST",
        "BF_CLOUD_HOST",
        "BF_CAM",
        "BF_BLAST",
        "BF_KILL_AT",
        "BF_AUTO_FIRE",
        "BF_AUTO_SPECIAL",
        "BF_CUTSCENE",
        "BF_EXTRACT",
        "BF_FLIGHT",
        "BF_CREDITS",
        "BF_CREDITS_AT",
    ]
    .iter()
    .any(|k| std::env::var_os(k).is_some());
    if automated {
        GameScreen::Playing
    } else {
        GameScreen::MainMenu
    }
}

pub fn is_playing(screen: Option<Res<GameScreen>>) -> bool {
    screen.is_none_or(|s| *s == GameScreen::Playing)
}

/// Per-mission runtime counters displayed on the `"AREA LIBERATED"` summary.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct MissionStats {
    pub elapsed: f32,
    pub kills: u32,
    pub satan_killed: bool,
    pub rescues: u32,
}

impl MissionStats {
    #[cfg(test)]
    pub fn format_summary(&self) -> String {
        let total = self.elapsed.max(0.0);
        let mins = (total / 60.0).floor() as u32;
        let secs = total - mins as f32 * 60.0;
        format!(
            "TIME {:02}:{:04.1}   |   KILLS {}   |   BROS RESCUED {}",
            mins, secs, self.kills, self.rescues
        )
    }
}

/// `LevelStats.elapsedTime`. [`crate::brotality::run_brotality`] counts the rest.
pub fn tick_mission_stats(
    time: Res<Time>,
    mut stats: ResMut<MissionStats>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    extraction: Option<Res<ExtractionState>>,
) {
    if cutscene.is_some_and(|c| c.active)
        || fail.is_some_and(|f| f.active)
        || extraction.is_some_and(|e| e.is_over())
    {
        return;
    }
    stats.elapsed += time.delta_secs().clamp(0.0, 0.05);
}

#[derive(Resource, Clone)]
pub struct MenuAssets {
    pub logo: Handle<Image>,
    pub flag: Handle<Image>,
    pub flag_shadows: Handle<Image>,
    pub white: Handle<Image>,
}

impl MenuAssets {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let load = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            match read_rgba_file(&root.join(rel)) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => images.add(rgba_to_image(2, 2, [20, 30, 60, 255].repeat(4), false)),
            }
        };
        Self {
            logo: load("props/menu_logo.rgba", images),
            flag: load("props/menu_flag.rgba", images),
            flag_shadows: load("cutscenes/flag_shadows.rgba", images),
            white: images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnedMenu {
    Main,
    Paused,
    Controls(GameScreen),
}

#[derive(Resource, Debug)]
pub struct MenuState {
    pub selected: usize,
    pub prev_selected: usize,
    pub selected_mission: usize,
    pub controls_open: bool,
    /// RESET PROGRESS waits for a second press.
    pub asks_to_reset: bool,
    pub rebinding: Option<usize>,
    pub spawned_for: Option<SpawnedMenu>,
    pub anim_time: f32,
    pub keep_bro_on_restart: bool,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            selected: 0,
            prev_selected: 0,
            selected_mission: 0,
            controls_open: std::env::var_os("BF_CONTROLS").is_some(),
            asks_to_reset: false,
            rebinding: None,
            spawned_for: None,
            anim_time: 0.0,
            keep_bro_on_restart: false,
        }
    }
}

#[derive(Component)]
#[require(crate::net::mirror::Private)]
pub struct MenuOverlay;

#[derive(Component, Clone, Copy)]
pub enum MenuVisual {
    FlagShadow(usize),
    Logo,
    Item(usize),
}
