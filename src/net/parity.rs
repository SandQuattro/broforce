//! Two whole games in one process: what the host shows, the client must show too.

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use crate::app::headless;
use crate::coop::CoopRoster;
use crate::flow::MissionFail;
use crate::level::CampaignState;
use crate::menu::GameScreen;
use crate::player::Player;

use super::NetSession;

struct Pair {
    host: App,
    client: App,
}

impl Pair {
    fn on_level(index: usize) -> Self {
        let mut host = headless();
        let mut client = headless();
        for app in [&mut host, &mut client] {
            let tick = Duration::from_secs_f64(1.0 / 60.0);
            app.insert_resource(TimeUpdateStrategy::ManualDuration(tick));
            app.insert_resource(GameScreen::Online);
        }
        let mut net = host.world_mut().resource_mut::<NetSession>();
        net.tailscale_probed = true;
        let port = net.start_host(0).expect("a free port").port();
        let mut net = client.world_mut().resource_mut::<NetSession>();
        net.start_client(&format!("127.0.0.1:{port}"))
            .expect("a client");
        let mut pair = Self { host, client };
        pair.run(40);
        assert_eq!(pair.host.world().resource::<NetSession>().joined_mask(), 3);
        let world = pair.host.world_mut();
        world.resource_mut::<CampaignState>().index = index;
        let mut roster = CoopRoster::single_player(1);
        roster.join(1, 1);
        world.insert_resource(roster);
        world.resource_mut::<MissionFail>().restart = true;
        world.insert_resource(GameScreen::Playing);
        pair
    }

    fn step(&mut self) {
        self.client.update();
        self.host.update();
    }

    fn run(&mut self, steps: usize) {
        for _ in 0..steps {
            self.step();
        }
    }
}

#[test]
fn both_games_play_the_level_of_the_host() {
    let mut pair = Pair::on_level(0);
    pair.run(400);
    for app in [&mut pair.host, &mut pair.client] {
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Playing);
        let world = app.world_mut();
        assert_eq!(world.query::<&Player>().iter(world).count(), 2);
    }
}
