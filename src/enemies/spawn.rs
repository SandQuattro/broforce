//! Level spawner for world hazards, spikes, mines, saw blades, doors,
//! reinforcement bunkers, vehicles, and the Terrorcopter miniboss.

use std::collections::HashSet;

use bevy::prelude::*;

use crate::decor::is_wire;
use crate::doodads::DoodadSprites;
use crate::doors::hang_door;
use crate::extraction::ExtractionSprites;
use crate::land_mine::lay_mine;
use crate::level::{LevelData, TriggerKind};
use crate::mook_doors::{spawn_alien_door, spawn_mook_door};
use crate::parallax::{Lcg, TILE};
use crate::saw_blade::mount_blade;
use crate::scenes::Role;
use crate::soul_turret::sink_soul_turret;
use crate::spikes::{SHORT, SWORDS, WIRE, plant_spikes};
use crate::terrain::TerrainGrid;
use crate::vehicles::artillery::spawn_artillery_truck;
use crate::vehicles::blimp::spawn_blimp;
use crate::vehicles::drill_carrier::{Z_DRILL_CARRIER, spawn_drill_carrier};
use crate::vehicles::dump_truck::spawn_dump_truck;
use crate::vehicles::motorbike::spawn_motorbike;
use crate::vehicles::tanks::{MookTank, TankKind, spawn_tank};
use crate::vehicles::trucks::{Z_TRUCK, spawn_truck};

use super::*;

/// Spawns the doors (`26`), ammo crate sensors (`46`), reinforcement
/// `MookDoor`s (`10`), `Spikes`/`MineFieldSign` traps (`21`), `MookTruck`s
/// (`7`), and the `Mookopter` Terrorcopter miniboss (`9`).
pub fn spawn_world_hazards_and_bosses(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    heli_sprites: Option<&ExtractionSprites>,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let mut mined = HashSet::new();
    let mut luck = Lcg::from_clock();
    let mut seq = 0u32;
    let next_z = |base: f32, s: &mut u32| -> f32 {
        let z = base + (*s as f32) * 0.005;
        *s += 1;
        z
    };

    for d in &level.doodads {
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        match d.dtype {
            26 => {
                hang_door(commands, sprites, grid, level.biome_theme(), d);
            }
            10 => spawn_mook_door(commands, sprites, grid, level.biome_theme(), d),
            68 => spawn_alien_door(commands, sprites, d),
            // `Trap` (`dtype == 21`): `var == 0` -> `Spikes`, `var == 4` -> `Spikes Long`,
            // `var == 5` -> `Spikes Hell`, `var == 1` -> `MineFieldSign` + `LandMine`,
            // `var == 13 | 14` -> `RollingBoulder Left | Right`.
            21 if matches!(d.variation, 0 | 4 | 5) => {
                let blades = if matches!(d.variation, 4 | 5) {
                    &SWORDS
                } else {
                    &SHORT
                };
                plant_spikes(commands, sprites, grid, (d.x, d.y), blades);
            }
            _ if is_wire(
                d,
                grid.is_city && grid.theme != crate::level::BiomeTheme::America,
            ) =>
            {
                plant_spikes(commands, sprites, grid, (d.x, d.y), &WIRE);
            }
            // `var == 2` -> `SawBlade`, `var == 3` -> `SawBladeReversed`.
            21 if matches!(d.variation, 2 | 3) => {
                let side = if d.variation == 2 { 1.0 } else { -1.0 };
                let z = next_z(Z_HAZARD, &mut seq);
                mount_blade(commands, sprites, grid, (d.x, d.y), side, z);
            }
            // `var == 13` -> `RollingBoulder Left`, `var == 14` -> `RollingBoulder Right`.
            21 if matches!(d.variation, 13 | 14) => {
                let z = next_z(Z_HAZARD + 0.05, &mut seq);
                crate::rolling_boulder::spawn_rolling_boulder(
                    commands,
                    Some(sprites),
                    (d.x, d.y),
                    d.variation == 14,
                    z,
                );
            }
            21 if d.variation <= 1 => {
                let (cell, z) = ((d.x, d.y), next_z(Z_HAZARD - 0.1, &mut seq));
                lay_mine(commands, sprites, grid, cell, z, &mut mined, luck.unit());
            }
            // `Hell Turret - Single Up - Lost Soul`.
            84 if d.variation == 0 => sink_soul_turret(commands, sprites, d),
            // `Vehicle` (`dtype == 7`): `0` = Rocket Tank, `1` = Mook Launcher Tank, `2` = MookTruck,
            // `4` = DrillCarrier, `5` = ArtilleryTruck, `7` = Blimp, `9` = Motorbike, `11` = DumpTruck.
            7 => {
                let vehicle = match d.variation {
                    4 => {
                        let z = next_z(Z_DRILL_CARRIER, &mut seq);
                        let ground = Vec2::new(pos.x, ground_top_at(grid, pos));
                        spawn_drill_carrier(commands, sprites, grid, ground, z)
                    }
                    5 => {
                        let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                        spawn_artillery_truck(commands, sprites, feet, next_z(Z_TRUCK, &mut seq))
                    }
                    7 => spawn_blimp(commands, sprites, pos, next_z(Z_VEHICLE, &mut seq)),
                    9 => {
                        let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                        spawn_motorbike(commands, sprites, feet, next_z(Z_VEHICLE, &mut seq))
                    }
                    11 => {
                        let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                        spawn_dump_truck(commands, sprites, feet, next_z(Z_TRUCK, &mut seq))
                    }
                    _ => {
                        let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                        let kind = match d.variation {
                            0 => Some(TankKind::Rocket),
                            1 => Some(TankKind::MookLauncher),
                            8 => Some(TankKind::Cannon),
                            _ => None,
                        };
                        if let Some(kind) = kind {
                            let mut tank = MookTank::new(kind, (d.x, d.y), feet);
                            // Only the triggers know which doodad has the tag `Boss`.
                            tank.is_boss = level.triggers.iter().any(|trigger| {
                                matches!(&trigger.kind, TriggerKind::Entity(cells) if cells.contains(&tank.cell))
                            });
                            spawn_tank(commands, sprites, tank, next_z(Z_VEHICLE, &mut seq))
                        } else {
                            spawn_truck(commands, sprites, feet, next_z(Z_TRUCK, &mut seq))
                        }
                    }
                };
                commands.entity(vehicle).insert(Role((d.x, d.y)));
            }
            // `Miniboss` (`dtype == 9`): `var == 0` -> `MammothTankBoss`,
            // `var == 1` -> `Mookopter` Terrorcopter, `var == 2` -> `DolphLundrenSoldier`,
            // `var == 3` -> `MammothKopterBoss`, `var == 4` -> `GoliathMechBoss`.
            9 if d.variation == 1 => {
                let z = next_z(Z_BOSS, &mut seq);
                let rotor_img = heli_sprites.map(|h| h.rotor.clone()).unwrap_or_default();
                let tail_img = heli_sprites
                    .map(|h| h.tail_blade.clone())
                    .unwrap_or_default();
                let start = Vec2::new(pos.x, pos.y.max(ground_top_at(grid, pos) + 72.0));
                commands
                    .spawn((
                        Sprite {
                            image: sprites.mook_kopter.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 80.0, 64.0)),
                            custom_size: Some(Vec2::new(80.0, 64.0)),
                            ..default()
                        },
                        Transform::from_xyz(start.x, start.y, z),
                    ))
                    .with_children(|p| {
                        p.spawn((
                            Sprite {
                                image: rotor_img,
                                rect: Some(Rect::new(0.0, 0.0, 96.0, 16.0)),
                                custom_size: Some(Vec2::new(96.0, 16.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 21.0, 0.2),
                            TerrorcopterMainRotor,
                        ));
                        p.spawn((
                            Sprite {
                                image: tail_img,
                                custom_size: Some(Vec2::splat(26.0)),
                                ..default()
                            },
                            Transform::from_xyz(34.0, 11.0, 0.25),
                            TerrorcopterTailRotor,
                        ));
                    })
                    .insert(Terrorcopter {
                        hp: 100,
                        max_hp: 100,
                        dead: false,
                        crashed: false,
                        alerted: false,
                        vel: Vec2::ZERO,
                        target: start,
                        home: start,
                        facing: -1.0,
                        phase: KopterPhase::Hovering,
                        phase_timer: 0.6,
                        fire_timer: 0.5,
                        burst_left: 0,
                        bomb_timer: 0.45,
                        rotor_time: 0.0,
                        smoke_timer: 0.0,
                        death_blasts_left: 15,
                        death_blast_timer: 0.0,
                        hp_bar_spawned: false,
                        damage_cooldown: 0.0,
                        coop_scaled: false,
                    });
            }
            _ => {}
        }
    }
}
