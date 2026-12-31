//! Spawning level-start hero transports (truck, drop-off helicopter, portal, instant).

use bevy::prelude::*;

use crate::assets::L1TerrainSprites;
use crate::enter_portal::EnterPortal;
use crate::extraction::{ExtractionSprites, Z_HELI};
use crate::level::LevelData;
use crate::terrain::{OneWayPlatforms, TerrainGrid};
use crate::vehicles::hero_truck::spawn_hero_truck;

use super::{
    AtOnce, HELI_FRAME_H, HELI_FRAME_W, HELI_ROTOR_H, HELI_ROTOR_W, HeliDropPhase, IntroHeli,
    IntroHeliLadder, IntroHeliTailRotor, IntroHeliTopRotor, IntroMode, arrival,
};

/// Spawns the level-start transport matching `HeroSpawnMode` (`Truck`,
/// `Helicopter` drop-off, `Portal` of Hell, or `Instant` spawn point).
pub fn spawn_intro_for_level(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    heli_art: Option<&ExtractionSprites>,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let (mode, destination) = arrival(level, grid);
    match mode {
        IntroMode::Truck => spawn_truck_intro(commands, art, destination),
        IntroMode::Helicopter => {
            if let Some(ha) = heli_art {
                spawn_heli_intro(commands, ha, destination);
            } else {
                spawn_truck_intro(commands, art, destination);
            }
        }
        IntroMode::Portal => {
            commands.insert_resource(OneWayPlatforms(Vec::new()));
            commands.spawn(EnterPortal::at(destination));
        }
        IntroMode::Instant => {
            commands.insert_resource(OneWayPlatforms(Vec::new()));
            commands.spawn(AtOnce(destination));
        }
    }
}

fn spawn_truck_intro(commands: &mut Commands, art: &L1TerrainSprites, destination: Vec2) {
    if let Some(truck) = &art.truck {
        spawn_hero_truck(commands, truck.image.clone(), destination);
    }
}

fn spawn_heli_intro(commands: &mut Commands, ha: &ExtractionSprites, destination: Vec2) {
    let target = Vec2::new(destination.x, destination.y + 70.0);
    let start = target + Vec2::new(-185.0, 128.0);
    let root = commands
        .spawn((
            Sprite {
                image: ha.body.clone(),
                rect: Some(Rect::new(0.0, 0.0, HELI_FRAME_W, HELI_FRAME_H)),
                custom_size: Some(Vec2::new(HELI_FRAME_W, HELI_FRAME_H)),
                ..default()
            },
            Transform::from_xyz(start.x, start.y + 34.0, Z_HELI),
            IntroHeli {
                pos: start,
                vel: Vec2::new(190.0, -120.0),
                target,
                phase: HeliDropPhase::Approaching,
                health: 3,
                timer: 0.0,
                rotor_time: 0.0,
                smoke: 0.0,
                spin_frame: 0,
                frame_time: 0.0,
                released: false,
                fx_spawned: false,
            },
        ))
        .id();
    commands.entity(root).with_children(|p| {
        p.spawn((
            Sprite {
                image: ha.rotor.clone(),
                rect: Some(Rect::new(0.0, 0.0, HELI_ROTOR_W, HELI_ROTOR_H)),
                custom_size: Some(Vec2::new(HELI_ROTOR_W, HELI_ROTOR_H)),
                ..default()
            },
            Transform::from_xyz(0.0, 7.0, 0.2),
            IntroHeliTopRotor,
        ));
        p.spawn((
            Sprite {
                image: ha.tail_blade.clone(),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            Transform::from_xyz(-34.0, -4.24, 0.1),
            IntroHeliTailRotor,
        ));
        for i in 0..7 {
            p.spawn((
                Sprite {
                    image: ha.ladder_rung.clone(),
                    custom_size: Some(Vec2::splat(8.0)),
                    ..default()
                },
                Transform::from_xyz(8.0, -34.95 - (i as f32) * 8.0, -0.1 - (i as f32) * 1e-3),
                IntroHeliLadder,
            ));
        }
    });
    commands.insert_resource(OneWayPlatforms(Vec::new()));
}
