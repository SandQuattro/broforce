//! `WorldMapProgressController`: who holds a territory follows from the
//! completed missions alone.

use bevy::prelude::Resource;

use crate::assets::hero_type_to_bro_id;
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

/// The states of [`TERRITORIES`], in their order.
pub type States = [State; TERRITORIES.len()];

/// The way of the campaign over the map.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Journey {
    /// The mission began on the map, and the map is where it leads to.
    pub is_on: bool,
    /// `lastSafeTerritory`, liberated since the start of the game.
    pub freed: Option<Territory>,
    /// `previousProgress`: what the player has seen on the map.
    pub seen: Option<States>,
}

/// `GetStartingTerritory`: the last liberated one. The save does not tell the
/// order, so after a start of the game it is the one with the latest turn.
#[cfg(test)]
pub fn start(journey: Journey, progress: &CampaignProgress) -> Option<&'static TerritoryDef> {
    start_with(journey, progress, None, false)
}

pub fn start_with(
    journey: Journey,
    progress: &CampaignProgress,
    unlocked_bros: Option<&[usize]>,
    ironbro: bool,
) -> Option<&'static TerritoryDef> {
    let is_free =
        |def: &&TerritoryDef| state_with(def, progress, unlocked_bros, ironbro) == State::Liberated;
    let known = |def: &&TerritoryDef| journey.freed == Some(def.territory);
    let free = || TERRITORIES.iter().filter(is_free);
    free().find(known).or(free().max_by_key(|def| def.turn))
}

/// Whether `def` is a Covert Mission or secret Muscle Temple territory (unlocks a
/// supply-drop/flex pickup and is excluded from `WorldMapProgress.CalculateTurnCount`).
pub fn is_covert(def: &TerritoryDef) -> bool {
    def.unlocked_pickup != 0 || def.is_secret
}

fn has_missions(territory: Territory) -> bool {
    CAMPAIGN_MISSIONS.iter().any(|m| m.territory == territory)
}

fn is_liberated(territory: Territory, progress: &CampaignProgress) -> bool {
    has_missions(territory) && next_mission(territory, progress).is_none()
}

/// `PlayerProgress.IsPickupUnlocked`: pickup `0` (`PickupType.None`) is always
/// unlocked; supply-drop pickups (`1..`) unlock as soon as their corresponding
/// Covert Mission territory is liberated (`WorldMapProgressController.cs:170`).
pub fn is_pickup_unlocked(pickup: u8, progress: &CampaignProgress) -> bool {
    pickup == 0
        || TERRITORIES
            .iter()
            .any(|def| def.unlocked_pickup == pickup && is_liberated(def.territory, progress))
}

/// The first mission of the territory that is not completed.
pub fn next_mission(territory: Territory, progress: &CampaignProgress) -> Option<usize> {
    CAMPAIGN_MISSIONS
        .iter()
        .enumerate()
        .filter(|&(index, m)| m.territory == territory && !progress.is_completed(index))
        .min_by_key(|&(_, m)| m.stage)
        .map(|(index, _)| index)
}

/// `TurnCount`: the liberated story territories. Covert/challenge territories
/// do not advance `TurnCount` (`WorldMapProgress.CalculateTurnCount`).
fn turn_after(liberated: u32) -> u32 {
    let skip = |turn, missing| turn + u32::from(turn >= missing);
    MISSING_TURNS.into_iter().fold(liberated, skip)
}

fn liberated(progress: &CampaignProgress) -> u32 {
    let is_free = |def: &&TerritoryDef| !is_covert(def) && is_liberated(def.territory, progress);
    TERRITORIES.iter().filter(is_free).count() as u32
}

pub fn turn(progress: &CampaignProgress) -> u32 {
    turn_after(liberated(progress))
}

/// `WorldMapProgressController.RunTurn` / `CanBeTerroristBase`.
pub fn state_with(
    def: &TerritoryDef,
    progress: &CampaignProgress,
    unlocked_bros: Option<&[usize]>,
    ironbro: bool,
) -> State {
    if !has_missions(def.territory) {
        return State::Empty;
    }
    let locked_hero = def.required_hero.is_some_and(|hero_type| {
        !unlocked_bros.is_some_and(|bros| {
            hero_type_to_bro_id(hero_type).is_some_and(|bro_id| bros.contains(&bro_id))
        })
    });
    let locked_pickup =
        def.required_pickup != 0 && !is_pickup_unlocked(def.required_pickup, progress);
    let hidden_ironbro = def.unlocked_pickup != 0 && ironbro;

    if next_mission(def.territory, progress).is_none() {
        State::Liberated
    } else if def.is_white_house {
        // `WorldMapProgressController.RunTurn`: `usaTerrain` opens ONLY when
        // `hellTerrain` (`Territory::America`) is `Liberated`.
        if is_liberated(Territory::America, progress) {
            State::Terrorists
        } else {
            State::Empty
        }
    } else if turn(progress) < def.turn || locked_hero || locked_pickup || hidden_ironbro {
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

/// `RunTurn` for story territories (without hero unlock state).
#[cfg(test)]
pub fn state(def: &TerritoryDef, progress: &CampaignProgress) -> State {
    state_with(def, progress, None, false)
}

#[cfg(test)]
pub fn states(progress: &CampaignProgress) -> States {
    states_with(progress, None, false)
}

pub fn states_with(
    progress: &CampaignProgress,
    unlocked_bros: Option<&[usize]>,
    ironbro: bool,
) -> States {
    std::array::from_fn(|index| state_with(&TERRITORIES[index], progress, unlocked_bros, ironbro))
}

/// What the player saw before the start of the game, which the save does not
/// tell. The original keeps it since the last landing: the territories of the
/// newest turn are news until a mission is done there.
#[cfg(test)]
pub fn seen_before(progress: &CampaignProgress) -> States {
    seen_before_with(progress, None, false)
}

pub fn seen_before_with(
    progress: &CampaignProgress,
    unlocked_bros: Option<&[usize]>,
    ironbro: bool,
) -> States {
    let mut seen = states_with(progress, unlocked_bros, ironbro);
    let is_begun = |&index: &usize| {
        let mission = CAMPAIGN_MISSIONS.get(index);
        mission.is_some_and(|m| next_mission(m.territory, progress).is_some())
    };
    if progress.completed_missions.iter().any(is_begun) {
        return seen;
    }
    let before = liberated(progress).checked_sub(1).map(turn_after);
    for (state, def) in seen.iter_mut().zip(TERRITORIES) {
        if state.is_open() && before.is_none_or(|turn| turn < def.turn) {
            *state = State::Empty;
        }
    }
    seen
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
            BiomeTheme::Desert => "desert",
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

    fn liberated_ones(territories: &[Territory]) -> CampaignProgress {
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
        let steps: [(&[Territory], &[Territory]); 13] = [
            (&[], &[Vietnam]),
            (&[Vietnam], &[Cambodia, Indonesia]),
            (&[Cambodia], &[Indonesia]),
            (&[Indonesia], &[HongKong, India]),
            (&[HongKong, India], &[Philippines]),
            (&[Philippines], &[SouthKorea, NewGuinea]),
            (&[SouthKorea], &[NewGuinea]),
            (&[NewGuinea], &[Kazakhstan, Ukraine]),
            (&[Kazakhstan], &[Ukraine]),
            (&[Ukraine], &[Panama]),
            (&[Panama], &[Congo, Hawaii]),
            (&[Congo], &[Hawaii]),
            (&[Hawaii], &[Amazon]),
        ];
        let mut free = Vec::new();
        for (next, expected) in steps {
            free.extend(next);
            assert_eq!(open(&liberated_ones(&free)), expected, "after {free:?}");
        }
        free.push(Amazon);
        assert_eq!(open(&liberated_ones(&free)), [America]);
        free.push(America);
        assert_eq!(open(&liberated_ones(&free)), [WhiteHouse]);
        free.push(WhiteHouse);
        assert_eq!(open(&liberated_ones(&free)), []);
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
            state(def(left), &liberated_ones(&free))
        };
        assert_eq!(all_but(India), State::Burning);
        assert_eq!(all_but(NewGuinea), State::Burning);
        assert_eq!(all_but(Congo), State::Infested);
        assert_eq!(all_but(Hawaii), State::Infested);
        assert_eq!(all_but(America), State::Hell);
        assert_eq!(all_but(Philippines), State::Terrorists);
        assert_eq!(all_but(Kazakhstan), State::Terrorists);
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
        let on_the_way = |freed| Journey {
            is_on: true,
            freed,
            seen: None,
        };
        let place = |freed, progress: &CampaignProgress| {
            start(on_the_way(freed), progress).map(|def| def.territory)
        };
        assert_eq!(place(None, &CampaignProgress::default()), None);
        let progress = liberated_ones(&[Vietnam, Cambodia, Indonesia]);
        assert_eq!(place(Some(Cambodia), &progress), Some(Cambodia));
        assert_eq!(
            place(Some(Congo), &liberated_ones(&[Vietnam])),
            Some(Vietnam)
        );
        assert_eq!(
            place(None, &liberated_ones(&[Vietnam, HongKong])),
            Some(HongKong)
        );
    }

    #[test]
    fn the_territories_of_the_newest_turn_are_news_after_a_start() {
        use Territory::*;
        let news = |progress: &CampaignProgress| -> Vec<Territory> {
            let states = states(progress).into_iter().zip(seen_before(progress));
            let news = states
                .zip(TERRITORIES)
                .filter(|((now, seen), _)| now != seen);
            news.map(|((_, seen), def)| {
                assert_eq!(seen, State::Empty);
                def.territory
            })
            .collect()
        };
        assert_eq!(news(&CampaignProgress::default()), [Vietnam]);
        let mut progress = liberated_ones(&[Vietnam]);
        assert_eq!(news(&progress), [Cambodia, Indonesia]);
        // A mission of Indonesia: the player has landed there.
        let mission = next_mission(Indonesia, &progress).unwrap();
        progress.mark_completed(mission);
        assert_eq!(news(&progress), []);
        // Indonesia has been open for longer.
        assert_eq!(news(&liberated_ones(&[Vietnam, Cambodia])), []);
        let progress = liberated_ones(&[Vietnam, Cambodia, Indonesia]);
        assert_eq!(news(&progress), [HongKong, India]);
        let progress = liberated_ones(&[Vietnam, Cambodia, Indonesia, HongKong, India]);
        assert_eq!(news(&progress), [Philippines]);
        let progress =
            liberated_ones(&[Vietnam, Cambodia, Indonesia, HongKong, India, Philippines]);
        assert_eq!(news(&progress), [SouthKorea, NewGuinea]);
        let progress = liberated_ones(&[
            Vietnam,
            Cambodia,
            Indonesia,
            HongKong,
            India,
            Philippines,
            SouthKorea,
            NewGuinea,
        ]);
        assert_eq!(news(&progress), [Kazakhstan, Ukraine]);
    }

    #[test]
    fn every_mission_lies_on_the_map() {
        for mission in CAMPAIGN_MISSIONS {
            assert_eq!(def(mission.territory).territory, mission.territory);
        }
    }
}
