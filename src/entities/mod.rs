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

fn active_gameplay(state: Res<State<GameState>>) -> bool {
    matches!(state.get(), GameState::Playing | GameState::VictorySequence)
}

impl Plugin for EntitiesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            props::spin_rotor.after(Simulation).run_if(active_gameplay),
        );
        let playing = (
            bro::update_player,
            combat::apply_original_projectile_sprites,
            combat::update_projectiles,
            combat::update_holograms,
            combat::update_melee_slashes,
            props::sync_turret_power,
            enemy::update_enemies,
            combat::apply_original_projectile_sprites,
            boss::update_boss,
            props::update_pure_evil,
            props::update_barrels,
            props::ignite_nearby_barrels,
            props::update_destructible_props,
            combat::apply_actor_explosions,
            props::update_checkpoints,
            bro::sync_crew_sprite,
        )
            .chain()
            .run_if(in_state(GameState::Playing));
        app.add_systems(
            Update,
            (playing, props::update_helicopter.run_if(active_gameplay))
                .chain()
                .in_set(Simulation),
        );
    }
}
