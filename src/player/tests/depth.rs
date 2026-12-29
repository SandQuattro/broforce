//! What covers what in a level: the depths of the prefabs of the original.

use bevy::ecs::world::CommandQueue;

use super::*;
use crate::assets::{L1Piece, L1TerrainSprites, local_assets_dir};
use crate::doodads::{DoodadSprites, Z_ENEMY, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::level::load_mission_level;
use crate::terrain::{Z_TERRAIN, spawn_terrain};
use crate::vehicles::trucks::MookTruck;

/// The blocks and the doodads of a level.
fn place(index: usize) -> (World, L1TerrainSprites) {
    let root = local_assets_dir();
    let mut images = Assets::<Image>::default();
    let art = L1TerrainSprites::load(&root, &mut images);
    let sprites = DoodadSprites::load(&root, &mut images);
    let level = load_mission_level(&root, index);
    let grid = TerrainGrid::from_level(&level);
    let mut world = World::new();
    let mut queue = CommandQueue::default();
    let mut commands = Commands::new(&mut queue, &world);
    spawn_terrain(&mut commands, &art, &grid, &level);
    spawn_doodads(&mut commands, &sprites, &art, &grid, &level);
    spawn_world_hazards_and_bosses(&mut commands, &sprites, None, &grid, &level);
    queue.apply(&mut world);
    (world, art)
}

/// `Railing` -2, `Dirt_Grass` 1.8, `WoodBlock` and `Barrel` 4, the wide crate 6,
/// the edges of earth 6.8, `FlagPole` 8, `Flag` 9, and `CageBig` -10.
#[test]
fn a_level_is_drawn_in_the_depths_of_the_original() {
    for index in 0..5 {
        let (mut world, art) = place(index);
        let mut sprites = world.query::<(&Sprite, &Transform)>();
        let shown: Vec<_> = sprites
            .iter(&world)
            .map(|(sprite, at)| (sprite.image.id(), at.translation.z))
            .collect();
        // The farthest and the nearest of the sprites with these pictures.
        let depth = |pieces: &mut dyn Iterator<Item = &L1Piece>| {
            let images: Vec<_> = pieces.map(|piece| piece.image.id()).collect();
            let found = shown.iter().filter(|(image, _)| images.contains(image));
            found.fold((f32::MAX, f32::MIN), |(far, near), &(_, z)| {
                (far.min(z), near.max(z))
            })
        };
        let earth = &art.sets.earth_fg;
        let blades = earth.top_edges_open.iter().chain(&earth.top_decorations);
        let ends = earth.left_edges_open.iter().chain(&earth.right_edges_open);
        let loose = art.sets.wood.iter().chain(&art.sets.barrels);
        // From the nearest to the farthest.
        let rows = [
            ("cage", depth(&mut art.cage_broken.iter())),
            ("railing", depth(&mut art.rope_bridge.railing.iter())),
            ("hero", (Z_PLAYER, Z_PLAYER)),
            ("enemy", (Z_ENEMY, Z_ENEMY)),
            ("grass", depth(&mut blades.chain(ends))),
            ("crates and barrels", depth(&mut { loose })),
            ("wide crates", depth(&mut art.crate_doodads.iter())),
            ("flagpole", depth(&mut art.flagpole.iter())),
            ("flag", depth(&mut art.flag_sheet.iter())),
            ("edges of earth", depth(&mut earth.left_edges.iter())),
        ];
        // Level 4 has no bridges.
        let rows: Vec<_> = rows
            .iter()
            .filter(|(_, (far, _))| *far != f32::MAX)
            .collect();
        assert!(rows.len() >= 9, "{index}: {rows:?}");
        for pair in rows.windows(2) {
            let ((near, (z, _)), (far, (_, behind))) = (pair[0], pair[1]);
            assert!(
                z > behind,
                "level {index}: {far} {behind} covers {near} {z}"
            );
        }
    }
}

/// `MookTruck` stands at the depth 10, behind the earth.
#[test]
fn the_ground_covers_a_truck_of_the_enemies() {
    let (mut world, _) = place(4);
    let mut trucks = world.query_filtered::<&Transform, With<MookTruck>>();
    let z = trucks.single(&world).unwrap().translation.z;
    assert!(z < Z_TERRAIN, "{z}");
}
