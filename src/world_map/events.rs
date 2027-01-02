//! `WorldMapController`: what is new on the map. The camera flies to a
//! territory, which is liberated, occupied, burnt, or infested before the eyes
//! of the player.

use std::collections::VecDeque;

use bevy::prelude::*;

use super::art::{Art, MapMaterial};
use super::helicopter::Watcher;
use super::meter::{Kind, Meter};
use super::online::HostMap;
use super::panel::curve;
use super::particles::{Cloud, sources, spawn_cloud};
use super::portal::spawn_portal;
use super::progress::{State, States};
use super::{Globe, Speaker, any_direction, spawn_flag, spawn_icon};
use crate::assets::world_map::{Emitter, FIREWORKS, LANDING, SPARKS, TERRITORIES};
use crate::flow::LONGEST_STEP;

/// Seconds of a change of the land.
const CHANGE_TIME: f32 = 2.0;
/// Length of the clip `flagDrop`, and the pause before the fireworks.
const FALL_TIME: f32 = 0.333;
const FIREWORKS_TIME: f32 = 0.35;
/// How hard it hits the ground.
const JOLT: f32 = 1.2;

/// `actionQueue` and `queueCounter`.
#[derive(Debug, Clone, PartialEq)]
pub struct News {
    queue: VecDeque<(usize, State)>,
    wait: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Turn {
    Wait,
    /// The territory gets this state.
    Tell(usize, State),
    Over,
}

impl From<(usize, State)> for Turn {
    fn from((territory, state): (usize, State)) -> Self {
        Self::Tell(territory, state)
    }
}

impl News {
    /// `CheckProgressDiscrepancies` and `RunTurn`: first what is liberated.
    /// The gate to Hell opens every time.
    pub fn new(seen: &States, now: &States) -> Self {
        let all = || now.iter().copied().enumerate();
        let is_new = |&(index, state): &(usize, State)| seen[index] != state;
        let is_free = |&(_, state): &(usize, State)| state == State::Liberated;
        let is_taken =
            |news: &(usize, State)| news.1.is_open() && (is_new(news) || news.1 == State::Hell);
        let freed = all().filter(|news| is_free(news) && is_new(news));
        Self {
            queue: freed.chain(all().filter(is_taken)).collect(),
            wait: 0.0,
        }
    }

    /// How many are left.
    pub fn left(&self) -> u8 {
        self.queue.len() as u8
    }

    /// The next one, if another machine with the same news has told it already.
    fn follow(&mut self, left: u8) -> Turn {
        match self.queue.len() > usize::from(left) {
            true => self.queue.pop_front().map_or(Turn::Wait, Turn::from),
            false => Turn::Wait,
        }
    }

    /// `ProcessNextAction`.
    fn step(&mut self, dt: f32) -> Turn {
        self.wait -= dt;
        if self.wait > 0.0 {
            return Turn::Wait;
        }
        let Some((territory, state)) = self.queue.pop_front() else {
            return Turn::Over;
        };
        self.wait = match state {
            State::Liberated => 2.0,
            State::Hell => 5.2,
            _ if TERRITORIES[territory].is_secret => 0.0,
            _ => 1.6,
        };
        Turn::Tell(territory, state)
    }
}

/// How the map looks before the news.
pub fn shown_before(seen: &States, now: &States) -> States {
    std::array::from_fn(|index| match now[index] {
        state if state.is_open() && state != seen[index] => State::Empty,
        state => state,
    })
}

/// The name of the land and of the buildings that a state brings.
pub fn kind(state: State) -> &'static str {
    match state {
        State::Infested => "alien",
        State::Burning => "burning",
        _ => "normal",
    }
}

/// `matTicker`: the land turns into that of the aliens or of the fire, or back.
pub struct Change {
    territory: usize,
    kind: &'static str,
    returns: bool,
    left: f32,
    land: Handle<MapMaterial>,
}

impl Change {
    /// `TransitionNormalToAlien` and the others.
    pub fn new(territory: usize, from: State, to: State, art: &mut Art) -> Option<Self> {
        let returns = kind(to) == "normal";
        let kind = if returns { kind(from) } else { kind(to) };
        (kind != "normal").then(|| Self {
            territory,
            kind,
            returns,
            left: CHANGE_TIME,
            land: art.changing_land(kind),
        })
    }

    /// `_Progress`: the share of the new land.
    fn progress(&self) -> f32 {
        let left = (self.left / CHANGE_TIME).max(0.0);
        if self.returns { left } else { 1.0 - left }
    }

    /// The buildings grow out of the globe, or sink into it.
    fn scale(&self) -> f32 {
        let hidden = 1.0 - self.progress();
        0.85f32.lerp(1.0, 1.0 - hidden * hidden)
    }
}

/// The land of a territory.
#[derive(Component)]
pub struct Land(pub usize);

/// The trees or the buildings of a territory in one of its states.
#[derive(Component)]
pub struct Props(pub usize, pub &'static str);

/// `WorldMapFlagPole`: the flag falls from the sky.
#[derive(Component)]
pub struct FallingFlag {
    territory: usize,
    age: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn tell_news(
    time: Res<Time>,
    host: Res<HostMap>,
    mut commands: Commands,
    mut globe: ResMut<Globe>,
    mut art: Art,
    mut speaker: Speaker,
    mut watcher: Single<&mut Watcher>,
    mut meter: Single<&mut Meter>,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    let turn = match &host.shown {
        Some(view) => globe.news.follow(view.news),
        None => globe.news.step(dt),
    };
    let (index, state) = match turn {
        Turn::Wait => return,
        Turn::Over => return watcher.return_to_helicopter(),
        Turn::Tell(index, state) => (index, state),
    };
    let def = &TERRITORIES[index];
    let seen = globe.seen[index];
    globe.states[index] = state;
    match state {
        State::Terrorists if def.is_secret => {}
        State::Terrorists => watcher.go_to(def.centre.into()),
        _ => watcher.focus_on(def.centre.into()),
    }
    if state == State::Liberated {
        let from = Vec3::from(def.fall[0]);
        let flag = spawn_flag(&mut commands, &mut art, def, from);
        commands.entity(flag).insert(FallingFlag {
            territory: index,
            age: 0.0,
        });
        speaker.play("flag_drop", 1.0);
    } else {
        if !def.is_secret {
            spawn_icon(&mut commands, &mut art, index);
        }
        if seen != state {
            meter.add(def.terror);
        }
    }
    if state == State::Hell {
        meter.turn_into(Kind::Doom);
        spawn_portal(&mut commands, &mut art, globe.plan.seed);
    }
    globe.change_land(index, seen, state, &mut art, &mut speaker);
}

impl Globe {
    /// With the sting of the new owner.
    pub fn change_land(
        &mut self,
        territory: usize,
        from: State,
        to: State,
        art: &mut Art,
        speaker: &mut Speaker,
    ) {
        let sting = match to {
            State::Infested => Some("infested"),
            State::Burning => Some("set_on_fire"),
            _ => None,
        };
        if let Some(sting) = sting {
            speaker.play(sting, 1.0);
        }
        self.changes.extend(Change::new(territory, from, to, art));
    }
}

/// `WorldTerritory3D.Update`.
pub fn change_lands(
    time: Res<Time>,
    mut globe: ResMut<Globe>,
    mut art: Art,
    mut lands: Query<(&Land, &mut MeshMaterial2d<MapMaterial>)>,
    mut props: Query<(&Props, &mut Transform, &mut Visibility)>,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    for change in &mut globe.changes {
        change.left -= dt;
        if let Some(mut land) = art.materials.get_mut(&change.land) {
            land.look.tiles.w = change.progress();
        }
    }
    globe.changes.retain(|change| change.left > 0.0);
    let change_of = |index: usize| globe.changes.iter().find(|c| c.territory == index);
    for (&Land(index), mut material) in &mut lands {
        let land = match change_of(index) {
            Some(change) => change.land.clone(),
            None => art.material(&format!("continents{}", kind(globe.states[index]))),
        };
        if material.0 != land {
            material.0 = land;
        }
    }
    for (&Props(index, name), mut place, mut visibility) in &mut props {
        if name == "secret" {
            visibility.set_if_neq(match globe.states[index].is_open() {
                true => Visibility::Inherited,
                false => Visibility::Hidden,
            });
            continue;
        }
        let change = change_of(index);
        let is_there = match change {
            Some(change) => name == "normal" || name == change.kind,
            None => name == kind(globe.states[index]),
        };
        // The trees are a static batch, which no scale changes.
        let scale = match change {
            Some(change) if name == change.kind => change.scale(),
            _ => 1.0,
        };
        place.set_if_neq(Transform::from_scale(Vec3::splat(scale)));
        visibility.set_if_neq(match is_there {
            true => Visibility::Inherited,
            false => Visibility::Hidden,
        });
    }
}

/// The clip `flagDrop` and `FlagFX`.
#[allow(clippy::too_many_arguments)]
pub fn drop_flags(
    time: Res<Time>,
    mut commands: Commands,
    mut art: Art,
    mut speaker: Speaker,
    mut watcher: Single<&mut Watcher>,
    mut flags: Query<(Entity, &mut FallingFlag, &mut Transform)>,
    mut seed: Local<u32>,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    for (entity, mut flag, mut place) in &mut flags {
        let before = flag.age;
        flag.age += dt;
        let passes = |moment: f32| before < moment && flag.age >= moment;
        let [from, to] = TERRITORIES[flag.territory].fall.map(Vec3::from);
        let height = curve(flag.age, FALL_TIME, (1.0, 0.0), (0.0, -6.442));
        place.translation = to.lerp(from, height);
        let mut burst = |kind: &'static Emitter, sparks: Option<&'static Emitter>| {
            for source in sources(kind, place.with_scale(Vec3::ONE)) {
                let mut cloud = Cloud::new(kind, source);
                cloud.sparks = sparks;
                spawn_cloud(&mut commands, &mut art, cloud);
            }
        };
        if passes(FALL_TIME) {
            burst(&LANDING, None);
            watcher.shake(any_direction(&mut seed), JOLT);
        }
        if passes(FIREWORKS_TIME) {
            burst(&FIREWORKS, Some(&SPARKS));
            speaker.play("fireworks", 1.0);
            commands.entity(entity).remove::<FallingFlag>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: States = [State::Empty; TERRITORIES.len()];

    fn with(changes: &[(usize, State)]) -> States {
        let mut states = EMPTY;
        for &(index, state) in changes {
            states[index] = state;
        }
        states
    }

    #[test]
    fn liberation_comes_before_the_new_enemies() {
        use State::*;
        let seen = with(&[(0, Liberated), (1, Terrorists), (2, Terrorists)]);
        let now = with(&[
            (0, Liberated),
            (1, Terrorists),
            (2, Liberated),
            (3, Terrorists),
            (4, Burning),
        ]);
        let before = shown_before(&seen, &now);
        let expected = with(&[(0, Liberated), (1, Terrorists), (2, Liberated)]);
        assert_eq!(before, expected);

        let mut news = News::new(&seen, &now);
        assert_eq!(news.step(0.1), Turn::Tell(2, Liberated));
        assert_eq!(news.step(1.95), Turn::Wait);
        assert_eq!(news.step(0.1), Turn::Tell(3, Terrorists));
        assert_eq!(news.step(1.55), Turn::Wait);
        assert_eq!(news.step(0.1), Turn::Tell(4, Burning));
        assert_eq!(news.step(1.55), Turn::Wait);
        assert_eq!(news.step(0.1), Turn::Over);
        assert_eq!(news.step(0.1), Turn::Over);
    }

    #[test]
    fn the_gate_to_hell_opens_every_time() {
        let hell = with(&[(10, State::Hell), (1, State::Infested)]);
        let mut news = News::new(&hell, &hell);
        assert_eq!(news.step(0.0), Turn::Tell(10, State::Hell));
        assert_eq!(news.step(5.1), Turn::Wait);
        assert_eq!(news.step(0.2), Turn::Over);
        assert_eq!(shown_before(&hell, &hell), hell);
    }
}
