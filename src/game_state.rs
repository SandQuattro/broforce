use bevy::prelude::*;

use crate::entities::bro::BroType;

/// High-level game state machine.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GameState {
    MainMenu,
    #[default]
    Playing,
    Paused,
    /// Player grabbed the helicopter rope ladder: chopper flies off while explosions erupt!
    VictorySequence,
    /// Victory screen showing stats & option for next level or replay.
    Victory,
    /// Out of lives screen with instant restart.
    GameOver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuScreen {
    #[default]
    Top,
    MissionSelect,
    Settings,
}

/// Interactive menu navigation state shared by Main Menu and Pause overlay.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct MenuState {
    pub screen: MenuScreen,
    pub cursor: usize,
}

/// Marker inserted by `main()` so the initial background stage load stays on `GameState::MainMenu`.
#[derive(Resource, Debug, Default)]
pub struct StartInMainMenu;

/// Marker for all entities belonging to the currently loaded level (despawned on restart/level change).
#[derive(Component)]
pub struct LevelEntity;

/// Persistent run & level progress tracked across respawns and levels.
#[derive(Resource, Debug, Clone)]
pub struct GameProgress {
    pub current_level: usize,
    pub total_levels: usize,
    pub lives: i32,
    pub score: u32,
    pub kills: u32,
    pub bros_rescued: u32,
    pub current_bro: BroType,
    pub special_charges: i32,
    pub spawn_pos: Vec2,
    pub checkpoint_pos: Vec2,
    pub checkpoint_reached: bool,
    pub boss_defeated: bool,
    pub banner_text: String,
    pub banner_subtext: String,
    pub banner_timer: f32,
    pub banner_color: Color,
    pub rng_state: u64,
}

impl Default for GameProgress {
    fn default() -> Self {
        Self {
            current_level: 0,
            total_levels: crate::world::levels::level_count(),
            lives: 3,
            score: 0,
            kills: 0,
            bros_rescued: 0,
            current_bro: BroType::Rambro,
            special_charges: 3,
            spawn_pos: Vec2::new(64.0, 96.0),
            checkpoint_pos: Vec2::new(64.0, 96.0),
            checkpoint_reached: false,
            boss_defeated: false,
            banner_text: String::new(),
            banner_subtext: String::new(),
            banner_timer: 0.0,
            banner_color: Color::srgb(1.0, 0.85, 0.25),
            rng_state: 0xB80F_08CE_CAFE_BABEu64,
        }
    }
}

impl GameProgress {
    /// Deterministic fast PRNG (xorshift64*) so gameplay needs no extra crate dependency.
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D)) >> 32) as u32
    }

    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32) / (u32::MAX as f32)
    }

    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + self.next_f32() * (max - min)
    }

    /// Pick a different random bro than `current_bro`, uniform over the rest of the roster.
    pub fn switch_bro(&mut self) -> BroType {
        let roster = BroType::ALL;
        let pos = roster
            .iter()
            .position(|&b| b == self.current_bro)
            .unwrap_or(0);
        let step = 1 + (self.next_u32() as usize) % (roster.len() - 1);
        self.current_bro = roster[(pos + step) % roster.len()];
        self.special_charges = self.current_bro.max_specials();
        self.current_bro
    }

    pub fn show_banner(&mut self, title: impl Into<String>, sub: impl Into<String>, color: Color) {
        self.banner_text = title.into();
        self.banner_subtext = sub.into();
        self.banner_timer = 2.0;
        self.banner_color = color;
    }

    pub fn reset_for_level(&mut self, level_idx: usize, keep_lives: bool) {
        self.current_level = level_idx;
        if !keep_lives {
            self.lives = 3;
            self.score = 0;
            self.kills = 0;
            self.bros_rescued = 0;
            self.current_bro = BroType::Rambro;
        }
        self.special_charges = self.current_bro.max_specials();
        self.checkpoint_reached = false;
        self.boss_defeated = false;
        let bro = self.current_bro;
        self.show_banner(
            "LET'S GO!",
            format!("{}  |  {}", bro.name(), bro.subtitle()),
            Color::srgb(0.96, 0.22, 0.18),
        );
    }
}

/// Active Time Bro slow-field: enemies and their fire crawl while it lasts.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct TimeSlow {
    pub timer: f32,
}

/// Message requesting a level load / reload.
#[derive(Message, Debug, Clone, Copy)]
pub struct LoadLevelRequest {
    pub level_index: usize,
    pub keep_lives: bool,
}

/// Message emitted whenever an explosion occurs in world space.
#[derive(Message, Debug, Clone, Copy)]
pub struct ExplosionEvent {
    pub center: Vec2,
    pub radius: f32,
    pub damage: i32,
    /// True if caused by player/barrel (can hurt enemies & player); false if pure decorative.
    pub damages_actors: bool,
    /// Seconds enemies caught in the blast stay stunned (flashbangs); 0 = no stun.
    pub stun: f32,
    pub shake_intensity: f32,
}
