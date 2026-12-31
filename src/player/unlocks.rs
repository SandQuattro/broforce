//! Campaign hero unlock thresholds (`HERO_UNLOCK_INTERVALS`) and `BroUnlocks`
//! roster / randomizer matching `HeroUnlockController.cs`.

use bevy::prelude::*;

use crate::assets::bro_defs::{self, BroDef};

/// Campaign bro unlock thresholds from `HeroUnlockController.heroUnlockIntervals`
/// (`HeroUnlockController.cs:76-120`): `(freed_bros_required, bro_id)`.
pub const HERO_UNLOCK_INTERVALS: &[(u32, usize)] = &[
    (0, 0),    // Rambro
    (1, 1),    // Brommando
    (3, 2),    // B.A. Broracus
    (5, 3),    // Brodell Walker
    (8, 4),    // Bro Hard
    (11, 5),   // MacBrover
    (15, 6),   // Brade
    (20, 7),   // Bro Dredd
    (25, 8),   // Bro in Black (Brononymous)
    (31, 32),  // Dirty Brory (DirtyHarry)
    (37, 10),  // Brominator
    (46, 11),  // Brobocop
    (56, 12),  // Indiana Brones
    (65, 13),  // Ash Brolliams
    (75, 14),  // Mr. Anderbro (Nebro)
    (87, 15),  // Boondock Bros
    (99, 16),  // Brochete
    (115, 17), // Bronan the Brobarian
    (132, 18), // Ellen Ripbro
    (145, 27), // The Brocketeer
    (160, 19), // Time Bro
    (175, 20), // Broniversal Soldier
    (193, 21), // Col. James Broddock
    (222, 22), // Cherry Broling
    (249, 23), // BroMax
    (274, 24), // TheBrode
    (300, 25), // Double Bro Seven
    (326, 26), // Brodator (Predabro)
    (350, 28), // Broheart (BroveHeart)
    (374, 29), // The Brofessional
    (400, 30), // Broden
    (420, 31), // The Brolander
    (440, 9),  // Snake Broskin
    (460, 33), // Tank Bro
    (480, 34), // BroLee
    (500, 40), // Desperabro
    (520, 35), // Xebro
    (540, 36), // Demolition Bro
    (560, 39), // Broffy
    (580, 38), // Seth Brondle (BrondleFly)
    (600, 37), // Burt Brommer (BroGummer)
];

/// Campaign bro progression matching `PlayerProgress` + `HeroUnlockController` +
/// `HeroController.GetHeroType` (`HeroUnlockController.cs`, `HeroController.cs:1626-1748`).
///
/// Rescuing caged bros increments `freed_bros` and unlocks new bros at
/// `HERO_UNLOCK_INTERVALS` thresholds into `yet_to_be_played` (playing their
/// `BroIntroRoot` cutscene on first rescue swap). Death respawn selects strictly
/// from already-unlocked bros (`ignoreYetToBeSeenHeroes = true`) and never
/// reveals locked bros or triggers intro cutscenes. `Tab` (`cycle_bro`) stays an
/// unrestricted 48-bro debug switcher.
#[derive(Resource, Debug, Clone)]
pub struct BroUnlocks {
    pub freed_bros: u32,
    pub unlocked: Vec<usize>,
    pub yet_to_be_played: Vec<usize>,
    pub recently_chosen: Vec<usize>,
    /// Bros permanently lost during the current Ironbro run.
    pub dead_ironbros: Vec<usize>,
    rng: u32,
}

impl Default for BroUnlocks {
    fn default() -> Self {
        Self::new_with_starting(0)
    }
}

impl BroUnlocks {
    /// Initializes campaign progression with Rambro (`0`) plus an optional
    /// user-chosen starting bro (`BF_BRO` / Main Menu selector).
    pub fn new_with_starting(start_id: usize) -> Self {
        let mut s = Self {
            freed_bros: 0,
            unlocked: vec![0],
            yet_to_be_played: Vec::new(),
            recently_chosen: vec![start_id],
            dead_ironbros: Vec::new(),
            rng: 0xB40F_04CE,
        };
        s.ensure_unlocked(start_id);
        s
    }

    /// Reconstructs progression from a persisted disk save while ensuring
    /// Rambro (`0`) and `start_id` remain unlocked.
    pub fn from_save(
        freed_bros: u32,
        mut unlocked: Vec<usize>,
        yet_to_be_played: Vec<usize>,
        start_id: usize,
    ) -> Self {
        if !unlocked.contains(&0) {
            unlocked.insert(0, 0);
        }
        let mut s = Self {
            freed_bros,
            unlocked,
            yet_to_be_played,
            recently_chosen: vec![start_id],
            dead_ironbros: Vec::new(),
            rng: 0xB40F_04CE,
        };
        s.ensure_unlocked(start_id);
        s
    }

    pub fn reset_ironbro(&mut self) {
        self.dead_ironbros.clear();
    }

    pub fn mark_ironbro_dead(&mut self, id: usize) {
        if !self.dead_ironbros.contains(&id) {
            self.dead_ironbros.push(id);
        }
    }

    pub fn has_alive_ironbro(&self) -> bool {
        self.unlocked
            .iter()
            .any(|id| !self.dead_ironbros.contains(id))
    }

    /// Returns `(next_bro_id, prev_threshold, next_threshold, rescues_left)`
    /// matching `UnlockDisplay.cs` progress bar calculation, or `None` once
    /// every campaign interval has been unlocked.
    pub fn next_unlock_progress(&self) -> Option<(usize, u32, u32, u32)> {
        let mut prev = 0u32;
        for &(threshold, id) in HERO_UNLOCK_INTERVALS {
            if self.freed_bros < threshold {
                let left = threshold.saturating_sub(self.freed_bros);
                return Some((id, prev, threshold, left));
            }
            prev = threshold;
        }
        None
    }

    /// Ensures `id` is in the unlocked pool (`Player.SpawnHero`, `Player.cs:695`).
    pub fn ensure_unlocked(&mut self, id: usize) {
        if !self.unlocked.contains(&id) {
            self.unlocked.push(id);
        }
    }

    /// Records a cage rescue (`HeroUnlockController.FreeBro` +
    /// `CheckFreedBrosUnlocks(announce: true)`).
    pub fn free_bro(&mut self) {
        self.freed_bros = self.freed_bros.saturating_add(1);
        for &(threshold, id) in HERO_UNLOCK_INTERVALS {
            if self.freed_bros >= threshold
                && !self.unlocked.contains(&id)
                && !self.yet_to_be_played.contains(&id)
            {
                self.yet_to_be_played.push(id);
            }
        }
    }

    /// Selects the next bro (`HeroController.GetHeroType` + `Player.SpawnHero`).
    ///
    /// - `swapping_bro = true` (cage rescue): prioritizes newly unlocked bros in
    ///   `yet_to_be_played`, moving the chosen bro into `unlocked` and returning
    ///   `play_intro = true`.
    /// - `swapping_bro = false` (death respawn / mission restart): ignores
    ///   `yet_to_be_played`, picks strictly from `unlocked` while avoiding
    ///   repeats via `recently_chosen`, and returns `play_intro = false`.
    #[cfg(test)]
    pub fn select_next_bro(&mut self, current_id: usize, swapping_bro: bool) -> (BroDef, bool) {
        self.select_next_bro_for_mode(current_id, swapping_bro, false)
    }

    /// Selects the next bro with optional `ironbro` permadeath filtering.
    pub fn select_next_bro_for_mode(
        &mut self,
        current_id: usize,
        swapping_bro: bool,
        ironbro: bool,
    ) -> (BroDef, bool) {
        if swapping_bro
            && let Some(pos) = self
                .yet_to_be_played
                .iter()
                .position(|&id| id != current_id)
                .or_else(|| (!self.yet_to_be_played.is_empty()).then_some(0))
        {
            let id = self.yet_to_be_played.remove(pos);
            self.dead_ironbros.retain(|&d| d != id);
            self.ensure_unlocked(id);
            self.record_chosen(id);
            let def = *bro_defs::by_id(id).unwrap_or(&bro_defs::BROS[0]);
            return (def, true);
        }
        // In Ironbro mode, rescuing a bro revives one fallen comrade if no
        // brand-new bro was unlocked on this cage.
        if swapping_bro && ironbro && !self.dead_ironbros.is_empty() {
            let revived = self.dead_ironbros.remove(0);
            self.ensure_unlocked(revived);
            self.record_chosen(revived);
            let def = *bro_defs::by_id(revived).unwrap_or(&bro_defs::BROS[0]);
            return (def, false);
        }

        let mut candidates: Vec<usize> = self
            .unlocked
            .iter()
            .copied()
            .filter(|id| !self.yet_to_be_played.contains(id))
            .filter(|id| !ironbro || !self.dead_ironbros.contains(id))
            .collect();
        if candidates.is_empty() {
            candidates.push(current_id);
        }
        // `HeroController.GetHeroType` (`HeroController.cs:1702-1725`):
        // single-player count = 1, avoid repeating the active bro when >1 unlocked.
        if candidates.len() > 1 {
            candidates.retain(|&id| id != current_id);
        }
        if candidates.len() > self.recently_chosen.len() {
            candidates.retain(|id| !self.recently_chosen.contains(id));
        } else {
            let mut idx = self.recently_chosen.len();
            while candidates.len() > 1 && idx > 1 {
                idx -= 1;
                let recent = self.recently_chosen[idx];
                candidates.retain(|&id| id != recent);
            }
        }
        if candidates.is_empty() {
            candidates.push(current_id);
        }
        let chosen = if candidates.len() == 1 {
            candidates[0]
        } else {
            self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let pick = ((self.rng >> 16) as usize) % candidates.len();
            candidates[pick]
        };
        self.record_chosen(chosen);
        let def = *bro_defs::by_id(chosen).unwrap_or(&bro_defs::BROS[0]);
        (def, false)
    }

    /// Mirrors `HeroController.AddHeroToAlreadyChosenHeroes` (`HeroController.cs:1730-1748`).
    fn record_chosen(&mut self, id: usize) {
        let count = self.unlocked.len();
        if count > 2 {
            let num = (count - 1) as f32;
            if !self.recently_chosen.is_empty()
                && (self.recently_chosen.len() + 1) as f32 >= num * 0.8
            {
                self.recently_chosen.remove(0);
            }
        } else if !self.recently_chosen.is_empty() {
            self.recently_chosen.remove(0);
        }
        self.recently_chosen.push(id);
    }
}
