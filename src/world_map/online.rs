//! The map of the host on the screen of a client: the same globe with the same news, the
//! same helicopter, camera, and seagulls.

use std::collections::VecDeque;

use bevy::prelude::*;
use platformer_core::net::{WireReader, WireWriter};

use super::Globe;
use super::gulls::Gull;
use super::helicopter::{Helicopter, Watcher};
use super::progress::{State, States};
use crate::assets::world_map::TERRITORIES;
use crate::net::mirror::show::Mirror;
use crate::net::{NetMsg, NetSession};

const TICK: f32 = 1.0 / 60.0;

/// What the map looks like when it opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// The territory with the helicopter.
    pub start: Option<usize>,
    /// What the player has seen, and what there is now.
    pub seen: States,
    pub now: States,
    pub turn: u32,
    pub seed: u32,
}

/// Parts of a unit in the height of a seagull.
const FINE: f32 = 4096.0;

/// A seagull that lives, by its number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bird {
    pub number: u8,
    pub place: Vec3,
    pub ahead: Vec3,
}

/// What the host shows in one tick.
#[derive(Clone, Debug, PartialEq)]
pub struct MapView {
    pub plan: Plan,
    /// How many news are left.
    pub news: u8,
    pub helicopter: Helicopter,
    pub watcher: Watcher,
    /// The share of the black over the picture.
    pub black: f32,
    pub birds: Vec<Bird>,
}

pub fn write_point(out: &mut WireWriter, point: Vec3) {
    for value in point.to_array() {
        out.write_f32(value);
    }
}

pub fn read_point(from: &mut WireReader) -> Option<Vec3> {
    Some(Vec3::new(
        from.read_f32()?,
        from.read_f32()?,
        from.read_f32()?,
    ))
}

fn write_states(out: &mut WireWriter, states: &States) {
    for state in states {
        out.write_u8(*state as u8);
    }
}

fn read_states(from: &mut WireReader) -> Option<States> {
    const ALL: [State; 6] = [
        State::Empty,
        State::Terrorists,
        State::Burning,
        State::Infested,
        State::Hell,
        State::Liberated,
    ];
    let mut states = [State::Empty; TERRITORIES.len()];
    for state in &mut states {
        *state = *ALL.get(usize::from(from.read_u8()?))?;
    }
    Some(states)
}

impl MapView {
    pub fn write(&self, out: &mut WireWriter) {
        out.write_u8(self.plan.start.map_or(u8::MAX, |start| start as u8));
        write_states(out, &self.plan.seen);
        write_states(out, &self.plan.now);
        out.write_u32(self.plan.turn);
        out.write_u32(self.plan.seed);
        out.write_u8(self.news);
        self.helicopter.write(out);
        self.watcher.write(out);
        out.write_f32(self.black);
        for bird in &self.birds {
            out.write_u8(bird.number);
            let length = bird.place.length();
            out.write_u16((length * FINE).round() as u16);
            for value in (bird.place / length).to_array() {
                out.write_i16((value * 32767.0).round() as i16);
            }
            for value in bird.ahead.to_array() {
                out.write_i8((value * 127.0).round() as i8);
            }
        }
    }

    pub fn read(from: &mut WireReader) -> Option<Self> {
        let start = Some(usize::from(from.read_u8()?));
        let mut view = Self {
            plan: Plan {
                start: start.filter(|&start| start < TERRITORIES.len()),
                seen: read_states(from)?,
                now: read_states(from)?,
                turn: from.read_u32()?,
                seed: from.read_u32()?,
            },
            news: from.read_u8()?,
            helicopter: Helicopter::read(from)?,
            watcher: Watcher::read(from)?,
            black: from.read_f32()?,
            birds: vec![],
        };
        while from.remaining() > 0 {
            let (number, length) = (from.read_u8()?, f32::from(from.read_u16()?) / FINE);
            let mut part = || Some(f32::from(from.read_i16()?) / 32767.0);
            let place = Vec3::new(part()?, part()?, part()?) * length;
            let mut part = || Some(f32::from(from.read_i8()?) / 127.0);
            let ahead = Vec3::new(part()?, part()?, part()?);
            view.birds.push(Bird {
                number,
                place,
                ahead,
            });
        }
        Some(view)
    }

    pub fn bird(&self, number: u8) -> Option<&Bird> {
        self.birds.iter().find(|bird| bird.number == number)
    }

    /// On the way to the next tick.
    fn towards(&self, next: &Self, share: f32) -> Self {
        let mut view = self.clone();
        view.helicopter = self.helicopter.towards(&next.helicopter, share);
        view.watcher = self.watcher.towards(&next.watcher, share);
        view.black = self.black.lerp(next.black, share);
        for bird in &mut view.birds {
            if let Some(next) = next.bird(bird.number) {
                bird.place = bird.place.lerp(next.place, share);
                bird.ahead = bird.ahead.lerp(next.ahead, share);
            }
        }
        view
    }
}

/// What the client knows of the map of the host.
#[derive(Resource, Default)]
pub struct HostMap {
    coming: VecDeque<(f64, MapView)>,
    last: Option<(f64, MapView)>,
    /// What to show now; nothing on a machine with a map of its own.
    pub shown: Option<MapView>,
}

impl HostMap {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The view of this time of the host has come.
    pub fn take(&mut self, time: f64, view: MapView) {
        if self.last.as_ref().is_some_and(|last| time <= last.0) {
            return;
        }
        let at = self.coming.partition_point(|other| other.0 < time);
        self.coming.insert(at, (time, view));
    }

    fn run(&mut self, time: f64) {
        while let Some(view) = self.coming.pop_front_if(|view| view.0 <= time) {
            self.last = Some(view);
        }
        let Some((from, last)) = &self.last else {
            return;
        };
        self.shown = Some(match self.coming.front() {
            Some((to, next)) => last.towards(next, ((time - from) / (to - from)) as f32),
            None => last.clone(),
        });
    }
}

/// Runs first on a client.
pub fn watch_host(
    net: Option<Res<NetSession>>,
    mirror: Option<ResMut<Mirror>>,
    mut host: ResMut<HostMap>,
) {
    if let (Some(net), Some(mut mirror)) = (net, mirror)
        && net.is_client()
    {
        host.run(mirror.time(net.clock));
    }
}

/// A client opens the map of the host, and not his own.
pub fn knows_the_map(net: Option<Res<NetSession>>, host: Res<HostMap>) -> bool {
    host.shown.is_some() || !net.is_some_and(|net| net.is_client())
}

/// Runs last on the host.
pub(super) fn show_clients(
    time: Res<Time>,
    net: Option<ResMut<NetSession>>,
    globe: Res<Globe>,
    (watcher, helicopter): (Single<&Watcher>, Single<&Helicopter>),
    gulls: Query<&Gull>,
    mut waited: Local<f32>,
) {
    let Some(mut net) = net.filter(|net| net.is_host() && net.client_mask() != 0) else {
        return;
    };
    // The frames of a fast screen come more often, those of an uneven one a bit early.
    *waited += time.delta_secs();
    if *waited < 0.75 * TICK {
        return;
    }
    *waited = (*waited - TICK).min(TICK);
    let view = MapView {
        plan: globe.plan,
        news: globe.news.left(),
        helicopter: helicopter.clone(),
        watcher: watcher.clone(),
        black: globe.black,
        birds: gulls.iter().map(Gull::bird).collect(),
    };
    let bytes = NetMsg::Map(net.clock, Box::new(view)).encode();
    if let Some(peer) = &mut net.peer {
        peer.broadcast_unreliable(&bytes, false);
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::ButtonState;

    use super::super::helicopter::Phase;
    use super::super::panel::{General, Icon};
    use super::super::progress::{self, Journey};
    use super::*;
    use crate::level::{CAMPAIGN_MISSIONS, Territory};
    use crate::menu::GameScreen;
    use crate::net::parity::{Pair, press};
    use crate::save::CampaignProgress;

    #[track_caller]
    fn of<T: Component + Clone>(app: &mut App) -> T {
        let world = app.world_mut();
        world.query::<&T>().single(world).unwrap().clone()
    }

    fn birds(app: &mut App) -> Vec<Bird> {
        let world = app.world_mut();
        let mut birds: Vec<_> = world.query::<&Gull>().iter(world).map(Gull::bird).collect();
        birds.sort_by_key(|bird| bird.number);
        birds
    }

    fn icons(app: &mut App) -> Vec<usize> {
        let world = app.world_mut();
        let mut icons = world.query::<&Icon>();
        let mut icons: Vec<_> = icons.iter(world).map(|icon| icon.territory).collect();
        icons.sort_unstable();
        icons
    }

    const DELAY: usize = 4;

    /// The client shows the last tick of the host before the host goes on.
    #[track_caller]
    fn compare(pair: &mut Pair) {
        for _ in 0..DELAY {
            pair.step_client();
        }
        let (host, client) = (&mut pair.host, &mut pair.client);
        let (one, other) = (of::<Helicopter>(host), of::<Helicopter>(client));
        assert!(one.place.distance(other.place) < 1e-4, "{one:?} {other:?}");
        assert!(one.rotation().angle_between(other.rotation()) < 1e-3);
        assert!(one.banking().angle_between(other.banking()) < 1e-3);
        let (one, other) = (of::<Watcher>(host), of::<Watcher>(client));
        assert!(
            one.place().distance(other.place()) < 1e-3,
            "{one:?} {other:?}"
        );
        assert!((one.field_of_view() - other.field_of_view()).abs() < 1e-3);
        let (one, other) = (of::<General>(host), of::<General>(client));
        assert_eq!(one.about, other.about);
        assert_eq!(icons(host), icons(client));
        let (one, other) = (birds(host), birds(client));
        assert!(!one.is_empty() && one.len() == other.len());
        for (one, other) in one.iter().zip(&other) {
            assert!(one.place.distance(other.place) < 1e-3, "{one:?} {other:?}");
        }
        let [one, other] = [host, client].map(|app| app.world().resource::<Globe>());
        assert_eq!(one.states, other.states);
        assert_eq!(one.below, other.below);
        assert!((one.black - other.black).abs() < 1e-3);
        for _ in 0..DELAY {
            pair.step_host();
        }
    }

    #[test]
    fn a_view_of_the_map_survives_the_way() {
        let far = Vec3::new(0.0, 7.5, 0.0);
        let mut watcher = Watcher::new(far);
        watcher.go_to(Vec3::X);
        let mut helicopter = Helicopter::over(None);
        helicopter.land_at(Vec3::new(0.0, 5.0, 1.0));
        let states = [State::Burning; TERRITORIES.len()];
        let view = MapView {
            plan: Plan {
                start: None,
                seen: [State::Empty; TERRITORIES.len()],
                now: states,
                turn: 7,
                seed: 9,
            },
            news: 3,
            helicopter,
            watcher,
            black: 0.25,
            birds: (0..70)
                .map(|number| Bird {
                    number,
                    place: far,
                    ahead: Vec3::NEG_Z,
                })
                .collect(),
        };
        let message = NetMsg::Map(12.5, Box::new(view));
        let bytes = message.encode();
        assert!(bytes.len() < 1150, "{} bytes", bytes.len());
        assert_eq!(NetMsg::decode(&bytes), Some(message));
    }

    #[test]
    fn the_client_flies_over_the_map_of_the_host() {
        let mut pair = Pair::new();
        let world = pair.host.world_mut();
        let of_vietnam = (0..CAMPAIGN_MISSIONS.len())
            .filter(|&index| CAMPAIGN_MISSIONS[index].territory == Territory::Vietnam);
        world.insert_resource(Journey {
            is_on: true,
            freed: Some(Territory::Vietnam),
            seen: Some(progress::states(&CampaignProgress::default())),
        });
        world.insert_resource(CampaignProgress {
            completed_missions: of_vietnam.collect(),
            ..default()
        });
        world.insert_resource(GameScreen::Map);
        for _ in 0..8 {
            pair.run(50);
            compare(&mut pair);
        }
        let host = pair.host.world().resource::<Globe>();
        assert_eq!(
            host.news.left(),
            0,
            "a flag has fallen, and two lands are taken"
        );
        for key in [KeyCode::ArrowRight, KeyCode::ArrowDown] {
            press(&mut pair.host, key, ButtonState::Pressed);
            pair.run(30);
            compare(&mut pair);
            press(&mut pair.host, key, ButtonState::Released);
            pair.run(30);
            compare(&mut pair);
        }
        let world = pair.host.world_mut();
        let landing = TERRITORIES[0].landing.into();
        let mut helicopter = world.query::<&mut Helicopter>().single_mut(world).unwrap();
        helicopter.land_at(landing);
        for _ in 0..4 {
            pair.run(30);
            compare(&mut pair);
        }
        assert_ne!(of::<Helicopter>(&mut pair.client).phase, Phase::Flying);
        for _ in 0..DELAY {
            pair.step_client();
        }
        assert_eq!(pair.unheard(), None);
        let own = pair.client.world().resource::<CampaignProgress>();
        assert!(own.completed_missions.is_empty(), "his own progress stays");
    }
}
