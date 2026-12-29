//! `WorldMapProgressController`: who holds a territory follows from the
//! completed missions alone.

use bevy::prelude::Resource;

use crate::assets::world_map::{MISSING_TURNS, TERRITORIES, TerritoryDef};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, Territory};
use crate::save::CampaignProgress;

/// `threatLevel` above which Hell opens.
const HELL_THREAT: u32 = 9000;

/// `TerritoryState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Empty,
    Terrorists,
    Burning,
    Infested,
    Hell,
    Liberated,
}

impl State {
    /// Whether the helicopter may land there.
    pub fn is_open(self) -> bool {
        !matches!(self, Self::Empty | Self::Liberated)
    }
}

/// The way of the campaign over the map.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Journey {
    /// The mission began on the map, and the map is where it leads to.
    pub is_on: bool,
    /// `lastSafeTerritory`, liberated since the start of the game.
    pub freed: Option<Territory>,
}

/// `GetStartingTerritory`: the last liberated one. The save does not tell the
/// order, so after a start of the game it is the one with the latest turn.
pub fn start(journey: Journey, progress: &CampaignProgress) -> Option<&'static TerritoryDef> {
    let is_free = |def: &&TerritoryDef| state(def, progress) == State::Liberated;
    let known = |def: &&TerritoryDef| journey.freed == Some(def.territory);
    let free = || TERRITORIES.iter().filter(is_free);
    free().find(known).or(free().max_by_key(|def| def.turn))
}

/// The first mission of the territory that is not completed.
pub fn next_mission(territory: Territory, progress: &CampaignProgress) -> Option<usize> {
    let mut missions = CAMPAIGN_MISSIONS.iter().enumerate();
    missions
        .find(|&(index, m)| m.territory == territory && !progress.is_completed(index))
        .map(|(index, _)| index)
}

/// `TurnCount`: the liberated territories. Those that the port lacks count as
/// soon as their turn comes, or the later ones would stay closed.
fn turn(progress: &CampaignProgress) -> u32 {
    let is_free = |def: &&TerritoryDef| next_mission(def.territory, progress).is_none();
    let mut turn = TERRITORIES.iter().filter(is_free).count() as u32;
    for missing in MISSING_TURNS {
        if turn >= missing {
            turn += 1;
        }
    }
    turn
}

/// `RunTurn`.
pub fn state(def: &TerritoryDef, progress: &CampaignProgress) -> State {
    if next_mission(def.territory, progress).is_none() {
        State::Liberated
    } else if turn(progress) < def.turn {
        State::Empty
    } else if def.is_burning {
        State::Burning
    } else if def.terror > HELL_THREAT {
        State::Hell
    } else if def.is_infested {
        State::Infested
    } else {
        State::Terrorists
    }
}

/// `WorldMapMusic`: the layer over a territory.
pub fn music(state: State, theme: BiomeTheme) -> &'static str {
    match state {
        State::Empty | State::Liberated => "worldmap",
        State::Burning => "burning",
        State::Infested => "alien",
        State::Hell => "hell",
        State::Terrorists => match theme {
            BiomeTheme::Jungle => "jungle",
            _ => "city",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(territory: Territory) -> &'static TerritoryDef {
        let mut all = TERRITORIES.iter();
        all.find(|def| def.territory == territory).unwrap()
    }

    fn liberated(territories: &[Territory]) -> CampaignProgress {
        let mut progress = CampaignProgress::default();
        for (index, mission) in CAMPAIGN_MISSIONS.iter().enumerate() {
            if territories.contains(&mission.territory) {
                progress.mark_completed(index);
            }
        }
        progress
    }

    fn open(progress: &CampaignProgress) -> Vec<Territory> {
        let mut open: Vec<&TerritoryDef> = TERRITORIES
            .iter()
            .filter(|def| state(def, progress).is_open())
            .collect();
        open.sort_by_key(|def| def.turn);
        open.iter().map(|def| def.territory).collect()
    }

    #[test]
    fn territories_open_by_turns() {
        use Territory::*;
        let steps: [(&[Territory], &[Territory]); 9] = [
            (&[], &[Vietnam]),
            (&[Vietnam], &[Cambodia, Indonesia]),
            (&[Cambodia], &[Indonesia]),
            (&[Indonesia], &[HongKong, India]),
            (&[HongKong, India], &[SouthKorea]),
            (&[SouthKorea], &[Ukraine]),
            (&[Ukraine], &[Panama]),
            (&[Panama], &[Congo]),
            (&[Congo], &[Amazon]),
        ];
        let mut free = Vec::new();
        for (next, expected) in steps {
            free.extend(next);
            assert_eq!(open(&liberated(&free)), expected, "after {free:?}");
        }
        free.push(Amazon);
        assert_eq!(open(&liberated(&free)), [America]);
        free.push(America);
        assert_eq!(open(&liberated(&free)), []);
    }

    #[test]
    fn a_territory_is_free_after_its_last_mission() {
        let mut progress = CampaignProgress::default();
        let cambodia = def(Territory::Cambodia);
        assert_eq!(state(cambodia, &progress), State::Empty);
        for index in 0..4 {
            assert_eq!(next_mission(Territory::Vietnam, &progress), Some(index));
            progress.mark_completed(index);
        }
        assert_eq!(next_mission(Territory::Vietnam, &progress), None);
        assert_eq!(state(def(Territory::Vietnam), &progress), State::Liberated);
        assert_eq!(state(cambodia, &progress), State::Terrorists);
        progress.mark_completed(5);
        assert_eq!(next_mission(Territory::Cambodia, &progress), Some(4));
    }

    #[test]
    fn burning_infested_and_hellish_territories_differ() {
        use Territory::*;
        let all_but = |left: Territory| {
            let free: Vec<Territory> = TERRITORIES.iter().map(|def| def.territory).collect();
            let free: Vec<Territory> = free.into_iter().filter(|&t| t != left).collect();
            state(def(left), &liberated(&free))
        };
        assert_eq!(all_but(India), State::Burning);
        assert_eq!(all_but(Congo), State::Infested);
        assert_eq!(all_but(America), State::Hell);
        assert_eq!(all_but(Panama), State::Terrorists);
    }

    #[test]
    fn the_music_follows_the_holder() {
        let jungle = BiomeTheme::Jungle;
        assert_eq!(music(State::Empty, jungle), "worldmap");
        assert_eq!(music(State::Terrorists, jungle), "jungle");
        assert_eq!(music(State::Terrorists, BiomeTheme::City), "city");
        assert_eq!(music(State::Liberated, jungle), "worldmap");
        assert_eq!(music(State::Infested, jungle), "alien");
    }

    #[test]
    fn the_helicopter_starts_above_the_last_liberated_territory() {
        use Territory::*;
        let on_the_way = |freed| Journey { is_on: true, freed };
        let place = |freed, progress: &CampaignProgress| {
            start(on_the_way(freed), progress).map(|def| def.territory)
        };
        assert_eq!(place(None, &CampaignProgress::default()), None);
        let progress = liberated(&[Vietnam, Cambodia, Indonesia]);
        assert_eq!(place(Some(Cambodia), &progress), Some(Cambodia));
        assert_eq!(place(Some(Congo), &liberated(&[Vietnam])), Some(Vietnam));
        assert_eq!(
            place(None, &liberated(&[Vietnam, HongKong])),
            Some(HongKong)
        );
    }

    #[test]
    fn every_mission_lies_on_the_map() {
        for mission in CAMPAIGN_MISSIONS {
            assert_eq!(def(mission.territory).territory, mission.territory);
        }
    }
}
