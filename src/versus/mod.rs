//! Local 2–4 player Versus modes: **Deathmatch** (`DefaultDeathmatch`, 15
//! arenas) and **BroDown** sudden-death tie-breaker (`DefaultBrodown`), ported
//! from `GameModeController.cs`, `CollapsingDeathmatchLevel.cs`,
//! `HeroSelectController.cs`, and `ScoreScreen.cs`.

pub mod combat;
pub mod hero_select;
pub mod score_screen;
#[cfg(test)]
mod tests;

use bevy::prelude::*;

use crate::coop::MAX_LOCAL_PLAYERS;
use crate::level::VERSUS_ARENAS;

#[cfg(test)]
pub use combat::AttackOwner;
pub use combat::{
    resolve_versus_pvp_hits, tag_attack_owners, update_versus_collapse, update_versus_round,
};
pub use hero_select::{HeroSelectState, update_hero_select};
pub use score_screen::update_versus_score_screen;

/// Default lives per player in Deathmatch (`GameModeController.deathMatchLives = 5`).
pub const DEATHMATCH_LIVES: i32 = 5;
/// Lives per player in a BroDown tie-breaker round.
pub const BRODOWN_LIVES: i32 = 1;
/// Seconds between top-down arena collapses (`CollapsingDeathmatchLevel.fallInterval`).
pub const DEFAULT_COLLAPSE_INTERVAL: f32 = 3.0;
/// Minimum row preserved by `Map.CollapseTop()` (`Map.cs:8329`).
pub const MIN_COLLAPSE_ROW: usize = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VersusKind {
    #[default]
    Off,
    Deathmatch,
    BroDown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoundOutcome {
    Winner(u8),
    Tie(Vec<u8>),
    NoWinner,
}

/// Runtime state of `CollapsingDeathmatchLevel.cs`.
#[derive(Debug, Clone)]
pub struct CollapseState {
    pub initialized: bool,
    pub highest_solid_row: usize,
    pub last_fall_time: f32,
    pub elapsed: f32,
    pub tracked_lives: i32,
    pub collapsing: bool,
    pub collapse_timer: f32,
    pub rows_remaining: u8,
}

impl Default for CollapseState {
    fn default() -> Self {
        Self {
            initialized: false,
            highest_solid_row: 0,
            last_fall_time: 0.0,
            elapsed: 0.0,
            tracked_lives: 0,
            collapsing: false,
            collapse_timer: 0.0,
            rows_remaining: 0,
        }
    }
}

/// Persistent match & current-round state for Versus (Deathmatch + BroDown).
#[derive(Resource, Debug, Clone)]
pub struct VersusState {
    pub kind: VersusKind,
    pub arena_index: usize,
    pub kills: [u32; MAX_LOCAL_PLAYERS],
    pub suicides: [u32; MAX_LOCAL_PLAYERS],
    pub round_wins: [u32; MAX_LOCAL_PLAYERS],
    pub selected_bros: [usize; MAX_LOCAL_PLAYERS],
    pub participants: [bool; MAX_LOCAL_PLAYERS],
    pub round_over: bool,
    pub round_timer: f32,
    pub winner: Option<u8>,
    pub is_draw: bool,
    pub brodown_tied: [bool; MAX_LOCAL_PLAYERS],
    pub collapse: CollapseState,
    pub score_spawned: bool,
    /// Tracks whether each slot was already dead on the previous frame so
    /// uncredited deaths (e.g. pit falls or self-explosions) count as suicides.
    pub prev_dead: [bool; MAX_LOCAL_PLAYERS],
    /// Slots credited with an opponent kill on the current frame.
    pub killed_by_opponent: [bool; MAX_LOCAL_PLAYERS],
}

impl Default for VersusState {
    fn default() -> Self {
        Self {
            kind: VersusKind::Off,
            arena_index: 0,
            kills: [0; MAX_LOCAL_PLAYERS],
            suicides: [0; MAX_LOCAL_PLAYERS],
            round_wins: [0; MAX_LOCAL_PLAYERS],
            selected_bros: [0, 1, 2, 3],
            participants: [true, true, false, false],
            round_over: false,
            round_timer: 0.0,
            winner: None,
            is_draw: false,
            brodown_tied: [false; MAX_LOCAL_PLAYERS],
            collapse: CollapseState::default(),
            score_spawned: false,
            prev_dead: [false; MAX_LOCAL_PLAYERS],
            killed_by_opponent: [false; MAX_LOCAL_PLAYERS],
        }
    }
}

impl VersusState {
    pub fn is_active(&self) -> bool {
        !matches!(self.kind, VersusKind::Off)
    }

    pub fn starting_lives(&self) -> i32 {
        match self.kind {
            VersusKind::BroDown => BRODOWN_LIVES,
            VersusKind::Deathmatch | VersusKind::Off => DEATHMATCH_LIVES,
        }
    }

    /// Resets match-wide counters when starting a fresh Versus session.
    pub fn start_session(&mut self, arena_index: usize) {
        *self = Self {
            kind: VersusKind::Deathmatch,
            arena_index: arena_index % VERSUS_ARENAS.len(),
            ..Default::default()
        };
    }

    /// Resets per-round counters when entering a new arena or BroDown tie-breaker.
    pub fn reset_round(&mut self, kind: VersusKind, participants: [bool; MAX_LOCAL_PLAYERS]) {
        self.kind = kind;
        self.participants = participants;
        self.kills = [0; MAX_LOCAL_PLAYERS];
        self.suicides = [0; MAX_LOCAL_PLAYERS];
        self.round_over = false;
        self.round_timer = 0.0;
        self.winner = None;
        self.is_draw = false;
        self.collapse = CollapseState::default();
        self.score_spawned = false;
        self.prev_dead = [false; MAX_LOCAL_PLAYERS];
        self.killed_by_opponent = [false; MAX_LOCAL_PLAYERS];
    }

    /// Exits Versus mode cleanly back to standard Campaign state.
    pub fn stop(&mut self) {
        *self = Self::default();
    }

    /// `GameModeController.cs:808`: net Deathmatch score = `kills - suicides`.
    pub fn net_score(&self, slot: usize) -> i32 {
        self.kills[slot] as i32 - self.suicides[slot] as i32
    }

    /// Evaluates Deathmatch round winner (`GameModeController.cs:781-826`).
    pub fn evaluate_deathmatch_outcome(&self) -> RoundOutcome {
        let mut best_score = i32::MIN;
        let mut leaders: Vec<u8> = Vec::new();
        for slot in 0..MAX_LOCAL_PLAYERS {
            if !self.participants[slot] {
                continue;
            }
            let score = self.net_score(slot);
            if score > best_score {
                best_score = score;
                leaders.clear();
                leaders.push(slot as u8);
            } else if score == best_score {
                leaders.push(slot as u8);
            }
        }
        match leaders.as_slice() {
            [] => RoundOutcome::NoWinner,
            &[only] => RoundOutcome::Winner(only),
            _ => RoundOutcome::Tie(leaders),
        }
    }

    pub fn color_name(slot: u8) -> &'static str {
        match slot {
            0 => "BLUE (P1)",
            1 => "RED (P2)",
            2 => "ORANGE (P3)",
            _ => "PURPLE (P4)",
        }
    }
}

/// Startup [`VersusState`] from `BF_VERSUS=<arena_idx>` (defaults to `Off`).
pub fn initial_versus_state() -> VersusState {
    if let Ok(val) = std::env::var("BF_VERSUS") {
        let low = val.trim().to_ascii_lowercase();
        let idx = low
            .parse::<usize>()
            .map(|n| n % VERSUS_ARENAS.len())
            .ok()
            .or_else(|| VERSUS_ARENAS.iter().position(|a| a.id == low))
            .unwrap_or(0);
        let mut vs = VersusState::default();
        vs.start_session(idx);
        return vs;
    }
    if std::env::var_os("BF_HERO_SELECT").is_some() {
        let mut vs = VersusState::default();
        vs.start_session(0);
        return vs;
    }
    VersusState::default()
}
