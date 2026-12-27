//! Spikes on the ground (`Spikes`, `TestVanDammeAnim.CheckForTraps`).

use super::hanging::{furnish, hall, stab};
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, spawn_mook_corpse, update_mook_corpses,
};
use crate::enemies::{LandMine, spawn_world_hazards_and_bosses};
use crate::hanging::Strung;
use crate::level::{Doodad, LevelData};
use crate::spikes::{Impaled, Spikes, impale};
use crate::undead::raise_undead;

const SHORT: i32 = 0;
const HELL: i32 = 5;
/// The top of the floor.
const FLOOR: f32 = 8.0;
/// Where the feet of a body rest: on the short ones, and on the swords of Hell.
const ON_SWORDS: f32 = FLOOR + 20.0;
const COL: i32 = 7;
const X: f32 = COL as f32 * TILE;

/// A hero in a hall with spikes in cell (7, 1).
fn trap(variation: i32) -> App {
    trap_for(hall(0, None), variation)
}

/// What [`update_player_life`] needs.
pub(super) fn count_lives(app: &mut App) {
    app.insert_resource(PlayerLives(3));
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(crate::flow::MissionFail::default());
    app.insert_resource(crate::assets::HudSprites {
        avatar: Handle::default(),
        fire_avatar_1: Handle::default(),
        fire_avatar_2: Handle::default(),
        dead_avatar: Handle::default(),
        alt_avatar: None,
        grenade: Handle::default(),
        rescue_circle: Handle::default(),
        rescue_plus1: Handle::default(),
        rescue_arrow: Handle::default(),
        lives: Vec::new(),
        white: Handle::default(),
    });
}

fn trap_for(mut app: App, variation: i32) -> App {
    count_lives(&mut app);
    app.add_systems(
        Update,
        (impale, raise_undead, update_player_life)
            .chain()
            .after(update_mook_corpses),
    );
    let trap = Doodad {
        x: COL,
        y: 1,
        dtype: 21,
        variation,
    };
    furnish(&mut app, 4, trap);
    let world = app.world_mut();
    world.resource_scope(|world, level: Mut<LevelData>| {
        world.resource_scope(|world, grid: Mut<TerrainGrid>| {
            let sprites = DoodadSprites::default();
            let commands = &mut world.commands();
            spawn_world_hazards_and_bosses(commands, &sprites, None, None, &grid, &level);
        });
    });
    world.flush();
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

/// Puts the hero at `feet` with a falling speed.
fn put_hero(app: &mut App, feet: Vec2, fall: f32) {
    let world = app.world_mut();
    let mut heroes = world.query::<(&mut Player, &mut Transform)>();
    let (mut player, mut tf) = heroes.single_mut(world).unwrap();
    player.vel = Vec2::new(0.0, -fall);
    player.grounded = false;
    tf.translation = (feet + Vec2::new(0.0, SPRITE_OFFSET_Y)).extend(tf.translation.z);
}

fn hero_is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn cell(sprite: &Sprite) -> (usize, usize) {
    let corner = sprite.rect.unwrap().min / BODY_SIZE;
    (corner.x as usize, corner.y as usize)
}

/// The feet and the cell of the only dead enemy, and whether spikes hold him.
fn body(app: &mut App) -> (Vec2, (usize, usize), bool) {
    let world = app.world_mut();
    let mut bodies = world.query::<(&MookCorpse, &Transform, &Sprite, Has<Impaled>)>();
    let (_, tf, sprite, held) = bodies.single(world).unwrap();
    let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    (feet, cell(sprite), held)
}

/// A dead enemy who falls at `x` from a height of 60 px.
fn drop_body(app: &mut App, x: f32, kind: MookKind) -> Entity {
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    let commands = &mut world.commands();
    let at = Vec2::new(x, FLOOR + 60.0);
    let body = spawn_mook_corpse(commands, Some(&sprites), at, Vec2::ZERO, 1.0, kind, Some(0));
    world.flush();
    body.unwrap()
}

fn blades(app: &mut App) -> Vec<(Vec2, Rect)> {
    let world = app.world_mut();
    let mut blades =
        world.query_filtered::<(&Transform, &Sprite), (Without<Player>, Without<MookCorpse>)>();
    blades
        .iter(world)
        .filter(|(tf, _)| tf.translation.x == X)
        .map(|(tf, sprite)| (tf.translation.truncate(), sprite.rect.unwrap()))
        .collect()
}

/// `ThemeHolder.trapDoodads`; `SetLowerLeftBasedOnCollumn` picks one of three.
#[test]
fn the_levels_have_spikes_where_they_had_mines() {
    for (variation, at, rect) in [
        (SHORT, Vec2::new(X, 16.0), Rect::new(0.0, 0.0, 16.0, 16.0)),
        (HELL, Vec2::new(X, 24.0), Rect::new(16.0, 0.0, 32.0, 32.0)),
    ] {
        let mut app = trap(variation);
        assert_eq!(count::<Spikes>(&mut app), 1);
        assert_eq!(count::<LandMine>(&mut app), 0);
        // One sprite behind the units and one in front of them.
        assert_eq!(blades(&mut app), [(at, rect); 2]);
    }
}

/// `CheckForTraps`: faster than 150 px/s.
#[test]
fn a_hero_who_falls_on_spikes_dies_and_stays_there() {
    // `SnapUnitToPosition` moves him to the middle of the swords.
    for (variation, x, heights) in [
        (SHORT, X + 4.0, FLOOR + 2.0..=FLOOR + 3.0),
        (HELL, X, ON_SWORDS..=ON_SWORDS),
    ] {
        let mut app = trap(variation);
        put_hero(&mut app, Vec2::new(X + 4.0, FLOOR + 40.0), 100.0);
        wait(&mut app, 0.4);
        assert!(hero_is_dead(&mut app), "{variation}");
        for _ in 0..30 {
            step_app(&mut app, PlayerInput::default());
            let feet = player_state(&mut app).0;
            assert!(heights.contains(&feet.y), "{variation}: {feet}");
            assert_eq!(feet.x, x);
        }
        let world = app.world_mut();
        let mut heroes = world.query_filtered::<&Sprite, With<Player>>();
        assert_eq!(cell(heroes.single(world).unwrap()), (5, 0));
        // The blood on both sprites.
        for (_, rect) in blades(&mut app) {
            assert_eq!(rect.min.y, rect.height());
        }
    }
}

#[test]
fn the_next_life_begins_free_of_the_spikes() {
    let mut app = trap(HELL);
    put_hero(&mut app, Vec2::new(X, FLOOR + 40.0), 100.0);
    wait(&mut app, 0.5);
    assert!(hero_is_dead(&mut app));
    wait(&mut app, 2.0);
    assert!(!hero_is_dead(&mut app));
    let start = player_state(&mut app).0;
    let right = PlayerInput {
        move_x: 1.0,
        ..Default::default()
    };
    run_for(&mut app, 0.2, right);
    assert!(player_state(&mut app).0.x > start.x + 5.0);
}

#[test]
fn spikes_do_no_harm_to_those_who_walk_or_hop() {
    for variation in [SHORT, HELL] {
        let mut app = trap(variation);
        let right = PlayerInput {
            move_x: 1.0,
            ..Default::default()
        };
        run_for(&mut app, 1.5, right);
        assert!(player_state(&mut app).0.x > X + 24.0);
        // From 8 px he lands at 130 px/s.
        put_hero(&mut app, Vec2::new(X, FLOOR + 8.0), 0.0);
        wait(&mut app, 0.5);
        assert!(!hero_is_dead(&mut app), "{variation}");
        let mook = spawn_mook(&mut app, Vec2::new(X, FLOOR), 3);
        wait(&mut app, 0.5);
        assert!(app.world().get::<Mook>(mook).is_some());
    }
}

#[test]
fn an_enemy_who_falls_on_spikes_dies_and_stays_there() {
    let mut app = trap(HELL);
    let mook = spawn_mook(&mut app, Vec2::new(X - 9.0, FLOOR + 60.0), 40);
    let mut mook = app.world_mut().entity_mut(mook);
    mook.get_mut::<Mook>().unwrap().grounded = false;
    mook.get_mut::<MookExtra>().unwrap().kind = MookKind::BigGuy;
    wait(&mut app, 20.0);
    assert_eq!(body(&mut app), (Vec2::new(X, ON_SWORDS), (5, 0), true));
    assert_eq!(count::<Mook>(&mut app), 0);
}

#[test]
fn a_body_that_falls_on_spikes_stays_there() {
    let mut app = trap(HELL);
    drop_body(&mut app, X, MookKind::Regular);
    wait(&mut app, 20.0);
    assert_eq!(body(&mut app), (Vec2::new(X, ON_SWORDS), (5, 0), true));
}

/// `TestVanDammeAnim.Knock`.
#[test]
fn a_blow_throws_a_body_off_the_spikes() {
    let mut app = trap(HELL);
    let victim = drop_body(&mut app, X, MookKind::Regular);
    wait(&mut app, 1.0);
    assert!(body(&mut app).2);
    app.world_mut().get_mut::<MookCorpse>(victim).unwrap().vel = Vec2::new(150.0, 150.0);
    wait(&mut app, 1.0);
    let (feet, _, held) = body(&mut app);
    assert!(!held && feet.x > X + 20.0 && feet.y == FLOOR, "{feet}");
}

/// `Block.Collapse`.
#[test]
fn spikes_go_with_the_block_under_them_and_the_body_falls() {
    let mut app = trap(HELL);
    drop_body(&mut app, X, MookKind::Regular);
    wait(&mut app, 1.0);
    assert!(body(&mut app).2);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][COL as usize] = 0;
    wait(&mut app, 0.1);
    assert_eq!(count::<Spikes>(&mut app), 0);
    assert_eq!(blades(&mut app).len(), 0);
    let (feet, _, held) = body(&mut app);
    assert!(!held && feet.y < ON_SWORDS);
}

/// `UndeadTrooper.Update` asks for `IsOnGround`.
#[test]
fn an_undead_does_not_rise_from_the_swords() {
    let mut app = trap(HELL);
    drop_body(&mut app, X, MookKind::Undead);
    put_hero(&mut app, Vec2::new(X - 40.0, FLOOR), 0.0);
    wait(&mut app, 4.0);
    assert_eq!(body(&mut app), (Vec2::new(X, ON_SWORDS), (5, 0), true));
}

/// `Mook.Start` finds the ground within 26 px of the middle of the cell. The
/// undead of `level_hell1` begin higher, over swords.
#[test]
fn an_undead_who_starts_high_over_swords_ends_on_them() {
    for (row, falls) in [(2, false), (3, true)] {
        let mut app = trap(HELL);
        let undead = Doodad {
            x: COL,
            y: row,
            dtype: 74,
            variation: 1,
        };
        furnish(&mut app, 4, undead);
        wait(&mut app, 0.5);
        assert_eq!(count::<Mook>(&mut app), usize::from(!falls), "{row}");
        assert_eq!(count::<Impaled>(&mut app), usize::from(falls), "{row}");
    }
}

#[test]
fn the_rope_of_brodator_pulls_a_body_off_the_spikes() {
    let mut app = trap_for(hall(26, Some(7)), SHORT);
    drop_body(&mut app, X, MookKind::Regular);
    put_hero(&mut app, Vec2::new(X - 12.0, FLOOR), 0.0);
    wait(&mut app, 1.0);
    assert_eq!(count::<Impaled>(&mut app), 1);
    stab(&mut app);
    assert_eq!(count::<Strung>(&mut app), 1);
    assert_eq!(count::<Impaled>(&mut app), 0);
}
