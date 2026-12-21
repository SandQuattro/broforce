pub mod boss;
pub mod bro;
pub mod combat;
pub mod enemy;
pub mod props;

use crate::game_state::GameState;
use bevy::prelude::*;

pub struct EntitiesPlugin;

#[derive(SystemSet, Debug, Clone, Copy, Hash, Eq, PartialEq)]
pub struct Simulation;

impl Plugin for EntitiesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, props::spin_rotor.after(Simulation));
        let playing = (
            bro::update_player,
            combat::update_projectiles,
            combat::update_holograms,
            combat::update_melee_slashes,
            enemy::update_enemies,
            boss::update_boss,
            props::update_barrels,
            props::ignite_nearby_barrels,
            combat::apply_actor_explosions,
            props::update_checkpoints,
            bro::sync_crew_sprite,
        )
            .chain()
            .run_if(in_state(GameState::Playing));
        app.add_systems(
            Update,
            (playing, props::update_helicopter)
                .chain()
                .in_set(Simulation),
        );
    }
}
